// FixQueue backed by the app's SQLite database.
import type { Fix } from '../protocol/osmand';
import { getDb } from '../storage/db';
import type { FixQueue, QueuedFix } from './queue';

export const sqliteQueue: FixQueue = {
  async push(fix: Fix) {
    const db = await getDb();
    await db.runAsync('INSERT INTO queue (payload) VALUES (?)', JSON.stringify(fix));
  },
  async oldest(limit: number): Promise<QueuedFix[]> {
    const db = await getDb();
    const rows = await db.getAllAsync<{ id: number; payload: string }>(
      'SELECT id, payload FROM queue ORDER BY id ASC LIMIT ?',
      limit,
    );
    const items: QueuedFix[] = [];
    for (const row of rows) {
      try {
        items.push({ id: row.id, fix: JSON.parse(row.payload) as Fix });
      } catch {
        // A row we cannot read would block the queue forever: drop it.
        await db.runAsync('DELETE FROM queue WHERE id = ?', row.id);
      }
    }
    return items;
  },
  async remove(id: number) {
    const db = await getDb();
    await db.runAsync('DELETE FROM queue WHERE id = ?', id);
  },
  async count() {
    const db = await getDb();
    const row = await db.getFirstAsync<{ n: number }>('SELECT COUNT(*) AS n FROM queue');
    return row?.n ?? 0;
  },
  async trim(max: number) {
    const db = await getDb();
    const result = await db.runAsync(
      'DELETE FROM queue WHERE id NOT IN (SELECT id FROM queue ORDER BY id DESC LIMIT ?)',
      max,
    );
    return result.changes;
  },
};
