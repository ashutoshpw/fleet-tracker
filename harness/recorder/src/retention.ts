import { readdirSync, rmSync, statSync } from "node:fs";
import { join } from "node:path";

const DAY_MS = 86_400_000;
const DAY_FILE = /^(\d{4}-\d{2}-\d{2})\.jsonl$/;

/**
 * Deletes <dir>/<route>/<UTC date>.jsonl files more than `days` days old, so
 * recordings of real locations don't pile up on the VM. Today's file and the
 * `days` days before it are kept. `days` of 0 or less keeps everything.
 * Returns the files it deleted.
 */
export function pruneRecordings(dir: string, days: number, now = Date.now()): string[] {
  if (!(days > 0)) return [];
  const cutoff = new Date(now - days * DAY_MS).toISOString().slice(0, 10);
  const deleted: string[] = [];
  let routes: string[];
  try {
    routes = readdirSync(dir);
  } catch {
    return deleted;
  }
  for (const route of routes) {
    const folder = join(dir, route);
    if (!statSync(folder, { throwIfNoEntry: false })?.isDirectory()) continue;
    for (const name of readdirSync(folder)) {
      const day = DAY_FILE.exec(name)?.[1];
      if (!day || day >= cutoff) continue;
      rmSync(join(folder, name), { force: true });
      deleted.push(join(folder, name));
    }
  }
  return deleted;
}

/** Reads RECORDER_RETENTION_DAYS: a whole number of days, 14 when unset, 0 to keep everything. */
export function retentionDays(value: string | undefined): number {
  if (value === undefined || value.trim() === "") return 14;
  const days = Number(value);
  if (!Number.isInteger(days) || days < 0) {
    throw new Error(`RECORDER_RETENTION_DAYS must be a whole number of days, got "${value}"`);
  }
  return days;
}

/** Prunes now and then once a day. */
export function keepPruning(dir: string, days: number, log: (msg: string) => void = console.log) {
  const run = () => {
    try {
      const deleted = pruneRecordings(dir, days);
      if (deleted.length) log(`retention: deleted ${deleted.length} recording file(s) older than ${days} days`);
    } catch (err) {
      log(`retention: ${err instanceof Error ? err.message : String(err)}`);
    }
  };
  run();
  const timer = setInterval(run, DAY_MS);
  return () => clearInterval(timer);
}
