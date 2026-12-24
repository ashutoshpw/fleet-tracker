import { schema, type Transaction } from '@fleet/db';
import { and, eq, gte, lt, sql } from 'drizzle-orm';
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

const keyOf = ({ scope, subject }: Limit) => `${scope}:${hashSecret(subject)}`;

function tooMany(windowEnd: Date): HttpException {
  const seconds = Math.max(1, Math.ceil((windowEnd.getTime() - Date.now()) / 1000));
  return new HttpException(429, { 'Retry-After': String(seconds) });
}

/** Answers 429 when a limit is used up, without counting. For limits on failures, which count afterwards. */
export async function checkLimit(tx: Transaction, limit: Limit): Promise<void> {
  const { rateLimits } = schema;
  const [row] = await tx.select().from(rateLimits)
    .where(and(eq(rateLimits.key, keyOf(limit)), gte(rateLimits.windowEnd, new Date())));
  if (row && row.count >= limit.max) throw tooMany(row.windowEnd);
}

/** Counts a request against a limit shared by all instances, and answers 429 when it is used up. */
export async function enforceLimit({ tx }: { tx: Transaction }, limit: Limit): Promise<void> {
  const key = keyOf(limit);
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
    throw tooMany(row!.windowEnd);
  }
  if (Math.random() < 0.01) {
    await tx.delete(rateLimits).where(lt(rateLimits.windowEnd, new Date()));
  }
}
