// Decides which incoming fixes are worth recording. Pure TypeScript.
import type { Fix } from '../protocol/osmand';

/**
 * Android may deliver fixes faster than asked (another app can request more often),
 * so we keep at most one fix per interval. A little slack absorbs timer jitter.
 */
export function shouldRecord(
  lastRecordedAt: number | null,
  fix: Fix,
  intervalSeconds: number,
): boolean {
  if (lastRecordedAt === null) return true;
  if (fix.timestamp <= lastRecordedAt) return false;
  return fix.timestamp - lastRecordedAt >= intervalSeconds * 1000 * 0.8;
}
