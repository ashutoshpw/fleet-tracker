// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2020 - 2024 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in TypeScript, and extended for the tables of Fleet.
import type { Config } from '@fleet/api/config';
import { deleteExpiredSessions } from '@fleet/api/jobs';
import { User } from '@fleet/api/models';
import { and, compare, equals } from '@fleet/api/storage';
import { withSystem } from '@fleet/db';
import { sql } from 'drizzle-orm';
import { cron, NonRetriableError } from 'inngest';
import { inngest } from '../client';
import { DAY } from '../schedule';
import { inSystem, type Services } from '../services';

const EVENTS_AT_ONCE = 10_000;

/** Traccar's TaskDeleteTemporary: accounts that were made for a shared device. */
export const deleteTemporaryUsers = (services: () => Services) => inngest.createFunction({
  id: 'delete-temporary-users',
  name: 'Delete temporary users that have expired',
  triggers: [cron('0 * * * *')],
  retries: 3,
}, async ({ step }) => {
  await step.run('delete', () => inSystem(services(), (storage) =>
    storage.removeObjects(User, and(equals('temporary', true), compare('expirationTime', '<', new Date())))));
});

/** Days of positions and events to keep, or null to keep everything, which is the default as in Traccar. */
export function historyDays(config: Config): number | null {
  const text = config.env('FLEET_HISTORY_DAYS')?.trim();
  if (!text) return null;
  const days = Number(text);
  // Nothing is deleted on a guess.
  if (!Number.isInteger(days) || days < 1) throw new NonRetriableError('FLEET_HISTORY_DAYS has to be a whole number from 1');
  return days;
}

/** Makes room for new positions, and removes old ones when that is wanted. */
export const maintainHistory = (services: () => Services) => inngest.createFunction({
  id: 'maintain-history',
  name: 'Create position partitions and delete old history',
  triggers: [cron('20 0 * * *')],
  // Two at a time would wait for each other's locks.
  concurrency: 1,
  retries: 5,
}, async ({ step }) => {
  await step.run('create-partitions', () => inSystem(services(), async (storage) => {
    await storage.execute(sql`SELECT fleet_ensure_position_partitions()`);
  }));
  const before = await step.run('find-end', () => {
    const days = historyDays(services().config);
    return days === null ? null : { days, day: new Date(Math.floor(Date.now() / DAY - days) * DAY).toISOString() };
  });
  if (before === null) return { partitions: 0, events: 0 };

  const partitions = await step.run('drop-partitions', () => inSystem(services(), async (storage) => {
    const [row] = await storage.execute<{ dropped: number }>(sql`SELECT fleet_drop_position_partitions(${before.days}) AS dropped`);
    return row?.dropped ?? 0;
  }));
  let events = 0;
  for (let batch = 1, deleted = EVENTS_AT_ONCE; deleted === EVENTS_AT_ONCE; batch += 1) {
    deleted = await step.run(`delete-events-${batch}`, () => inSystem(services(), async (storage) => {
      const rows = await storage.execute(sql`DELETE FROM tc_events WHERE id IN (
        SELECT id FROM tc_events WHERE eventtime < ${before.day} LIMIT ${EVENTS_AT_ONCE}) RETURNING id`);
      return rows.length;
    }));
    events += deleted;
  }
  return { partitions, events };
});

/** Sessions, codes and counters whose time is over. */
export const deleteExpired = (services: () => Services) => inngest.createFunction({
  id: 'delete-expired',
  name: 'Delete expired sessions and codes',
  triggers: [cron('40 * * * *')],
  retries: 3,
}, async ({ step }) => {
  await step.run('sessions', () => withSystem(services().db, deleteExpiredSessions));
  await step.run('codes', () => inSystem(services(), async (storage) => {
    await storage.execute(sql`DELETE FROM fleet_oidc_codes WHERE expiresat < now()`);
    await storage.execute(sql`DELETE FROM fleet_rate_limits WHERE windowend < now()`);
  }));
});
