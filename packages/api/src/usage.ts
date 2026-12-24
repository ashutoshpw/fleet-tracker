import { type Database, withSystem } from '@fleet/db';
import { sql } from 'drizzle-orm';
import { errorText, type Logger } from './logger';
import { SERVICE_ACCOUNT_ID } from './permissions';

const FLUSH_COUNT = 100;
const FLUSH_MILLIS = 30_000;

/**
 * Counts API requests per user and day for the statistics. Counts are collected in memory and
 * written after a response, so that requests of the same user don't wait for each other.
 */
export class UsageCounter {
  private counts = new Map<string, { tenantId: number; userId: number; day: string; requests: number }>();
  private pending = 0;
  private lastFlush = Date.now();

  constructor(private readonly db: Database, private readonly logger: Logger) {}

  register(tenantId: number, userId: number): void {
    const user = userId === SERVICE_ACCOUNT_ID ? 0 : userId;
    const day = new Date().toISOString().slice(0, 10);
    const key = `${tenantId}:${user}:${day}`;
    const entry = this.counts.get(key) ?? { tenantId, userId: user, day, requests: 0 };
    entry.requests += 1;
    this.counts.set(key, entry);
    this.pending += 1;
  }

  get due(): boolean {
    return this.pending >= FLUSH_COUNT || (this.pending > 0 && Date.now() - this.lastFlush >= FLUSH_MILLIS);
  }

  async flush(): Promise<void> {
    const entries = [...this.counts.values()];
    this.counts = new Map();
    this.pending = 0;
    this.lastFlush = Date.now();
    if (entries.length === 0) return;
    try {
      await withSystem(this.db, async (tx) => {
        // In a fixed order, so that two instances cannot block each other.
        for (const entry of entries.sort((a, b) => a.tenantId - b.tenantId || a.userId - b.userId)) {
          await tx.execute(sql`INSERT INTO fleet_request_counts (tenantid, userid, day, requests)
            SELECT ${entry.tenantId}, ${entry.userId}, ${entry.day}::date, ${entry.requests}
            WHERE EXISTS (SELECT 1 FROM fleet_tenants WHERE id = ${entry.tenantId})
            ON CONFLICT (tenantid, userid, day)
            DO UPDATE SET requests = fleet_request_counts.requests + excluded.requests`);
        }
      });
    } catch (error) {
      this.logger.warn('Request counts were not saved', { error: errorText(error) });
    }
  }
}
