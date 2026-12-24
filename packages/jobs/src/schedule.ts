export const MINUTE = 60_000;
export const HOUR = 60 * MINUTE;
export const DAY = 24 * HOUR;

/** Inngest may be a little early. */
const TOLERANCE = 30_000;

export interface Window {
  /** Not included. */
  after: Date;
  /** Included. */
  until: Date;
}

/** The time that one run of a schedule covers. The windows of runs that follow each other touch, whenever they start. */
export function windowOf(startedAt: number | undefined, period: number): Window {
  const until = Math.floor(((startedAt ?? Date.now()) + TOLERANCE) / period) * period;
  return { after: new Date(until - period), until: new Date(until) };
}

/** Inngest takes a limited number of events at once. */
export function chunk<T>(items: readonly T[], size = 500): T[][] {
  return Array.from({ length: Math.ceil(items.length / size) }, (_, index) => items.slice(index * size, (index + 1) * size));
}
