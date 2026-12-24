// Offline buffer logic. Pure TypeScript: the storage behind it is injected,
// so tests run it against an in-memory queue and the app against SQLite.
import { buildOsmandUrl, classifyStatus, type Fix, type SendOutcome } from '../protocol/osmand';

export const MAX_QUEUED_FIXES = 10_000;
export const MAX_SENDS_PER_FLUSH = 500;
export const SEND_TIMEOUT_MS = 15_000;

export interface QueuedFix {
  id: number;
  fix: Fix;
}

export interface FixQueue {
  push(fix: Fix): Promise<void>;
  /** Oldest first. */
  oldest(limit: number): Promise<QueuedFix[]>;
  remove(id: number): Promise<void>;
  count(): Promise<number>;
  /** Drops the oldest entries above `max`; returns how many were dropped. */
  trim(max: number): Promise<number>;
}

type FetchLike = (url: string, init: { method: string; signal: AbortSignal }) => Promise<{ status: number }>;

export async function sendFix(
  fetchImpl: FetchLike,
  url: string,
  timeoutMs: number = SEND_TIMEOUT_MS,
): Promise<SendOutcome> {
  const controller = new AbortController();
  const timer = setTimeout(() => controller.abort(), timeoutMs);
  try {
    const response = await fetchImpl(url, { method: 'POST', signal: controller.signal });
    return classifyStatus(response.status);
  } catch (error) {
    const message = controller.signal.aborted
      ? 'timed out'
      : error instanceof Error
        ? error.message
        : String(error);
    return { kind: 'network-error', message };
  } finally {
    clearTimeout(timer);
  }
}

export interface FlushOptions {
  serverUrl: string;
  deviceId: string;
  fetch: FetchLike;
  timeoutMs?: number;
  maxSends?: number;
}

export interface FlushResult {
  sent: number;
  /** Outcome of the last request made, or null when the queue was empty. */
  outcome: SendOutcome | null;
}

/**
 * Sends queued fixes oldest first, one request each (OsmAnd carries one point per request).
 * Stops at the first failure and leaves that fix and everything after it queued.
 */
export async function flushQueue(queue: FixQueue, options: FlushOptions): Promise<FlushResult> {
  const maxSends = options.maxSends ?? MAX_SENDS_PER_FLUSH;
  let sent = 0;
  let outcome: SendOutcome | null = null;
  while (sent < maxSends) {
    const batch = await queue.oldest(Math.min(50, maxSends - sent));
    if (batch.length === 0) break;
    for (const item of batch) {
      const url = buildOsmandUrl(options.serverUrl, options.deviceId, item.fix);
      outcome = await sendFix(options.fetch, url, options.timeoutMs);
      if (outcome.kind !== 'ok') return { sent, outcome };
      await queue.remove(item.id);
      sent += 1;
    }
  }
  return { sent, outcome };
}

let inFlight: Promise<FlushResult> | null = null;

/** Like flushQueue, but concurrent callers (task and UI timer) share one run. */
export function flushOnce(queue: FixQueue, options: FlushOptions): Promise<FlushResult> {
  if (!inFlight) {
    inFlight = flushQueue(queue, options).finally(() => {
      inFlight = null;
    });
  }
  return inFlight;
}
