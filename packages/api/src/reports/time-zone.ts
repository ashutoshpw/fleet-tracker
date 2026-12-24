const HOUR = 3_600_000;
const DAY = 24 * HOUR;
/** Offsets change only at quarters of an hour. */
const BUCKET = HOUR / 4;

/** Calendar arithmetic in a time zone, with the rules of Java's ZonedDateTime. Local times are epoch milliseconds read as UTC. */
export class TimeZone {
  private readonly format: Intl.DateTimeFormat;
  private readonly offsets = new Map<number, number>();

  constructor(readonly name: string) {
    this.format = new Intl.DateTimeFormat('en-US', {
      timeZone: name, hourCycle: 'h23', era: 'short', year: 'numeric', month: 'numeric', day: 'numeric', hour: 'numeric',
      minute: 'numeric', second: 'numeric',
    });
  }

  private offset(time: number): number {
    const bucket = Math.floor(time / BUCKET) * BUCKET;
    let offset = this.offsets.get(bucket);
    if (offset === undefined) {
      const parts = Object.fromEntries(this.format.formatToParts(bucket).map(({ type, value }) => [type, value]));
      const year = parts.era === 'BC' ? 1 - Number(parts.year) : Number(parts.year);
      const local = new Date(0);
      local.setUTCFullYear(year, Number(parts.month) - 1, Number(parts.day));
      local.setUTCHours(Number(parts.hour), Number(parts.minute), Number(parts.second));
      offset = local.getTime() - bucket;
      this.offsets.set(bucket, offset);
    }
    return offset;
  }

  toLocal(time: number): number {
    return time + this.offset(time);
  }

  /** A local time that happens twice is the one with the preferred offset; one that is skipped moves forward. */
  fromLocal(local: number, preferredOffset?: number): number {
    const before = this.offset(local - DAY);
    const after = this.offset(local + DAY);
    const fits = (offset: number) => this.offset(local - offset) === offset;
    if (preferredOffset !== undefined && fits(preferredOffset)) return local - preferredOffset;
    if (before === after || fits(before) || !fits(after)) return local - before;
    return local - after;
  }

  startOfDay(time: number): number {
    return this.fromLocal(Math.floor(this.toLocal(time) / DAY) * DAY, this.offset(time));
  }

  /** The same local time on a later day. */
  addDays(time: number, days: number): number {
    return this.fromLocal(this.toLocal(time) + days * DAY, this.offset(time));
  }
}
