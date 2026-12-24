import { schema } from '@fleet/db';
import { lt, sql } from 'drizzle-orm';
import type { RequestContext } from '../context';
import { HttpException } from '../errors';
import { hashSecret } from '../auth/sessions';

export interface Limit {
  /** What is counted, for example `lookup:ip`. */
  scope: string;
  /** Address, email or another identity; only its hash is stored. */
  subject: string;
  max: number;
  windowSeconds: number;
}

/** Counts a request against a limit shared by all instances, and answers 429 when it is used up. */
export async function enforceLimit({ tx }: RequestContext, limit: Limit): Promise<void> {
  const key = `${limit.scope}:${hashSecret(limit.subject)}`;
  const windowEnd = sql`now() + make_interval(secs => ${limit.windowSeconds})`;
  const { rateLimits } = schema;
  const [row] = await tx.insert(rateLimits).values({ key, windowEnd, count: 1 })
    .onConflictDoUpdate({
      target: rateLimits.key,
      set: {
        count: sql`CASE WHEN ${rateLimits.windowEnd} < now() THEN 1 ELSE ${rateLimits.count} + 1 END`,
        windowEnd: sql`CASE WHEN ${rateLimits.windowEnd} < now() THEN excluded.windowend ELSE ${rateLimits.windowEnd} END`,
      },
    }).returning();
  if (row!.count > limit.max) {
    const seconds = Math.max(1, Math.ceil((row!.windowEnd.getTime() - Date.now()) / 1000));
    throw new HttpException(429, { 'Retry-After': String(seconds) });
  }
  if (Math.random() < 0.01) {
    await tx.delete(rateLimits).where(lt(rateLimits.windowEnd, new Date()));
  }
}
