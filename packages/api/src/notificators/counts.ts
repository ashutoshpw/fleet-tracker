import { sql } from 'drizzle-orm';
import type { Storage } from '../storage/index';
import type { Delivery } from './delivery';

/** Messages that `tc_statistics` counts. */
export type SentKind = 'mailSent' | 'smsSent';

const PREFIX = 'statistics';

/** Counts a message for the statistics of the day. The numbers wait in the table of fixed-window counters. */
export async function countSent({ user, inTenant }: Pick<Delivery, 'user' | 'inTenant'>, kind: SentKind): Promise<void> {
  const key = `${PREFIX}:${kind}:${user.tenantId}:${new Date().toISOString().slice(0, 10)}`;
  await inTenant((storage) => storage.execute(sql`INSERT INTO fleet_rate_limits (key, windowend, count)
    VALUES (${key}, now() + interval '7 days', 1)
    ON CONFLICT (key) DO UPDATE SET count = fleet_rate_limits.count + 1`));
}

/** Takes the counts of finished days, each once. */
export async function takeSentCounts(storage: Storage, before: string): Promise<{ tenantId: number; kind: SentKind; count: number }[]> {
  const rows = await storage.execute<{ key: string; count: number }>(sql`DELETE FROM fleet_rate_limits
    WHERE key LIKE ${`${PREFIX}:%`} AND split_part(key, ':', 4) < ${before} RETURNING key, count`);
  return rows.map(({ key, count }) => {
    const [, kind, tenantId] = key.split(':');
    return { tenantId: Number(tenantId), kind: kind as SentKind, count };
  });
}
