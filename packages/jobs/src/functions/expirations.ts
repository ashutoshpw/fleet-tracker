// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2023 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in TypeScript.
import { type Config, Keys } from '@fleet/api/config';
import { Device, User } from '@fleet/api/models';
import { sendMail } from '@fleet/api/notificators';
import { ownersOf } from '@fleet/api/storage';
import { sql } from 'drizzle-orm';
import { cron } from 'inngest';
import { inngest } from '../client';
import { type Expiration, expirationReached } from '../events';
import { attempt } from '../failure';
import { recipientOf } from '../recipient';
import { chunk, HOUR, type Window, windowOf } from '../schedule';
import { inSystem, inTenant, type Services, tenantServer } from '../services';
import { formatMessage } from '../templates/formatter';

const TABLES = { user: sql`tc_users`, device: sql`tc_devices` };

function settingsOf(config: Config, kind: Expiration['kind']): { enabled: boolean; reminder: number } {
  return kind === 'user' ? {
    enabled: config.boolean(Keys.NOTIFICATION_EXPIRATION_USER),
    reminder: config.number(Keys.NOTIFICATION_EXPIRATION_USER_REMINDER),
  } : {
    enabled: config.boolean(Keys.NOTIFICATION_EXPIRATION_DEVICE),
    reminder: config.number(Keys.NOTIFICATION_EXPIRATION_DEVICE_REMINDER),
  };
}

/** What expires in the window, or `notification.expiration.*.reminder` milliseconds after it. */
async function findExpirations(services: Services, kind: Expiration['kind'], { after, until }: Window): Promise<Expiration[]> {
  const { enabled, reminder } = settingsOf(services.config, kind);
  if (!enabled) return [];
  const within = (offset: number) => sql`(o.expirationtime > ${new Date(after.getTime() + offset).toISOString()}
    AND o.expirationtime <= ${new Date(until.getTime() + offset).toISOString()})`;
  const rows = await inSystem(services, (storage) => storage.execute<{ id: string; tenantid: string; expired: boolean }>(sql`
    SELECT o.id, o.tenantid, ${within(0)} AS expired FROM ${TABLES[kind]} o INNER JOIN fleet_tenants t ON t.id = o.tenantid
    WHERE NOT t.disabled AND (${within(0)} ${reminder > 0 ? sql`OR ${within(reminder)}` : sql``}) ORDER BY o.id`));
  return rows.map(({ id, tenantid, expired }) => ({ tenantId: Number(tenantid), kind, id: Number(id), reminder: !expired }));
}

export const findExpired = (services: () => Services) => inngest.createFunction({
  id: 'find-expirations',
  name: 'Find expiring users and devices',
  triggers: [cron('0 * * * *')],
  retries: 3,
}, async ({ event, step }) => {
  const window = windowOf(event.ts, HOUR);
  const found = await step.run('find', async () => [
    ...await findExpirations(services(), 'user', window),
    ...await findExpirations(services(), 'device', window),
  ]);
  for (const [index, items] of chunk(found).entries()) {
    await step.sendEvent(`send-${index}`, items.map((item) =>
      expirationReached.create(item, { id: `expiration-${item.kind}-${item.id}-${item.reminder}-${window.until.getTime()}` })));
  }
  return { expirations: found.length };
});

async function mailExpiration(services: Services, { tenantId, kind, id, reminder }: Expiration, userId: number): Promise<void> {
  const { config, mailer } = services;
  const { server, user, device } = await inTenant(services, tenantId, async (storage) => ({
    server: await tenantServer(storage),
    user: await storage.getById(User, userId),
    device: kind === 'device' ? await storage.getById(Device, id) : null,
  }));
  const expiration = (kind === 'device' ? device : user)?.expirationTime;
  if (!user || !expiration) return;
  const message = formatMessage(
    await recipientOf(services, server, user), `${kind}Expiration${reminder ? 'Reminder' : ''}`, { expiration, device });
  await sendMail({ user, message, config, mailer, inTenant: (work) => inTenant(services, tenantId, work) }, { system: true });
}

/** Tells a user, or every user of a device, about an expiration. */
export const sendExpiration = (services: () => Services) => inngest.createFunction({
  id: 'send-expiration',
  name: 'Send an expiration notice',
  triggers: [expirationReached],
  retries: 5,
}, async ({ event: { data }, step }) => {
  const userIds = data.kind === 'user' ? [data.id] : await step.run('find-users', () =>
    inTenant(services(), data.tenantId, async (storage) => {
      const users = await storage.getObjects(User, { columns: { include: ['id'] }, condition: ownersOf(User, Device, data.id) });
      return users.map(({ id }) => id);
    }));
  const results = await Promise.allSettled(userIds.map((userId) => step.run(`mail-to-${userId}`, () =>
    attempt(services().logger, 'Failed to send an expiration notice', { ...data, reminder: String(data.reminder), userId },
      () => mailExpiration(services(), data, userId)))));
  const failed = results.filter(({ status }) => status === 'rejected').length;
  return { sent: results.length - failed, failed };
});
