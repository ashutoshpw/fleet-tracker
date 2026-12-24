// Small status record shared by the background task and the screen.
import { kvGet, kvSet } from '../storage/db';

export interface Status {
  /** Time of the newest fix the OS delivered (ms). */
  lastFixAt: number | null;
  /** Time of the newest fix we queued (ms); used to throttle. */
  lastRecordedAt: number | null;
  lastSendAt: number | null;
  lastResult: string | null;
  lastResultOk: boolean | null;
}

const KEY = 'status';

const EMPTY: Status = {
  lastFixAt: null,
  lastRecordedAt: null,
  lastSendAt: null,
  lastResult: null,
  lastResultOk: null,
};

export async function getStatus(): Promise<Status> {
  return { ...EMPTY, ...((await kvGet<Partial<Status>>(KEY)) ?? {}) };
}

export async function updateStatus(patch: Partial<Status>): Promise<Status> {
  const next = { ...(await getStatus()), ...patch };
  await kvSet(KEY, next);
  return next;
}
