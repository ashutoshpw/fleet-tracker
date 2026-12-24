import { TimeZone } from '@fleet/api/jobs';
import windowsZones from './windows-zones.json';

// Local times and time zones with the rules of java.time.ZonedDateTime. The same code in Rust is in
// crates/processing/src/calendar/zone.rs. Local times are seconds since 1970 read as UTC.

const DAY = 86_400;

/** Java has no zones of these names, although the tz database does. */
const NOT_IN_JAVA = ['EST', 'MST', 'HST', 'ROC'];

/** A clock change. The first one also gives the offset of all earlier times. */
export interface Transition {
  /** Local time by the old offset. */
  local: number;
  before: number;
  after: number;
}

/** Gives the seconds east of UTC at a moment. */
export interface Zone {
  offsetAt(instant: number): number;
}

export const fixedZone = (offset: number): Zone => ({ offsetAt: () => offset });

const regions = new Map<string, Zone | null>();

function loadRegion(name: string): Zone | null {
  if (NOT_IN_JAVA.includes(name) || !/^[A-Za-z]/.test(name)) return null;
  try {
    const known = new Intl.DateTimeFormat('en-US', { timeZone: name }).resolvedOptions().timeZone;
    // JavaScript ignores the case of the name and Java does not.
    if (known !== name && known.toLowerCase() === name.toLowerCase()) return null;
  } catch {
    return null;
  }
  const zone = new TimeZone(name);
  return { offsetAt: (instant) => (zone.toLocal(instant * 1000) - instant * 1000) / 1000 };
}

/** A zone by its tz database name. */
export function regionZone(name: string): Zone | null {
  let zone = regions.get(name);
  if (zone === undefined) {
    zone = loadRegion(name);
    regions.set(name, zone);
  }
  return zone;
}

/** Names such as `W. Europe Standard Time` that Outlook writes, from Unicode CLDR. */
export function windowsZone(name: string): Zone | null {
  const region = (windowsZones as Record<string, string>)[name];
  return region === undefined ? null : regionZone(region);
}

/** A zone that a `VTIMEZONE` defines. The transitions are sorted. */
export function customZone(transitions: Transition[]): Zone {
  return {
    offsetAt(instant) {
      const last = transitions.findLast((transition) => transition.local - transition.before <= instant);
      return last?.after ?? transitions[0]!.before;
    },
  };
}

/** Java LocalDate, LocalDateTime (taken as UTC), OffsetDateTime and ZonedDateTime. */
export type Precision = 'day' | 'floating' | 'offset' | 'zoned';
export type Unit = 'seconds' | 'minutes' | 'hours' | 'days' | 'weeks' | 'months' | 'years';

/** Java TemporalAmount: a Period of calendar days or a Duration of seconds. */
export type Amount = { months: number; days: number } | { seconds: number };

const UTC = fixedZone(0);

function addMonths(local: number, count: number): number {
  const date = new Date(local * 1000);
  const day = date.getUTCDate();
  date.setUTCDate(1);
  date.setUTCMonth(date.getUTCMonth() + count);
  date.setUTCDate(Math.min(day, daysInMonth(date)));
  return date.getTime() / 1000;
}

export const daysInMonth = (date: Date): number =>
  new Date(Date.UTC(date.getUTCFullYear(), date.getUTCMonth() + 1, 0)).getUTCDate();

/** A date, or a local time with its zone. */
export class Moment {
  private constructor(
    readonly precision: Precision,
    readonly local: number,
    readonly offset: number,
    readonly zone: Zone,
  ) {
    if (Number.isNaN(new Date(local * 1000).getTime())) throw new RangeError('Date out of range');
  }

  static day(local: number): Moment {
    return new Moment('day', local, 0, UTC);
  }

  static floating(local: number): Moment {
    return new Moment('floating', local, 0, UTC);
  }

  static withOffset(local: number, offset: number): Moment {
    return new Moment('offset', local, offset, fixedZone(offset));
  }

  /** In a clock change, a skipped time moves forward and a repeated one means the first. */
  static zoned(local: number, zone: Zone): Moment {
    return new Moment('zoned', local, 0, zone).withLocal(local, null);
  }

  /** The local time as a Date whose UTC fields hold it. */
  get date(): Date {
    return new Date(this.local * 1000);
  }

  /** Seconds since 1970. */
  get instant(): number {
    return this.local - this.offset;
  }

  /** Equal for equal local times with equal offsets. */
  get key(): string {
    return `${this.local}/${this.offset}`;
  }

  /** The given time in the form of this one, to look it up in a schedule. */
  at(instant: number): Moment {
    const offset = this.zone.offsetAt(instant);
    const local = instant + offset;
    return new Moment(this.precision, this.precision === 'day' ? Math.floor(local / DAY) * DAY : local, offset, this.zone);
  }

  /** Changes the local time. Of a time that occurs twice it is the one with the preferred offset, or the first. */
  withLocal(local: number, preferred: number | null = this.offset): Moment {
    const { precision, zone } = this;
    const before = zone.offsetAt(local - DAY);
    const after = zone.offsetAt(local + DAY);
    const guesses = [before, zone.offsetAt(local), after];
    const found = guesses.filter((offset) => zone.offsetAt(local - offset) === offset);
    if (found.length === 0) return new Moment(precision, local + after - before, after, zone);
    const offset = preferred !== null && found.includes(preferred) ? preferred : Math.max(...found);
    return new Moment(precision, local, offset, zone);
  }

  /** The first of two equal local times. */
  withEarlierOffset(): Moment {
    return this.precision === 'zoned' ? this.withLocal(this.local, null) : this;
  }

  plus(count: number, unit: Unit): Moment {
    switch (unit) {
      case 'seconds': return this.plusSeconds(count);
      case 'minutes': return this.plusSeconds(count * 60);
      case 'hours': return this.plusSeconds(count * 3600);
      case 'days': return this.withLocal(this.local + count * DAY);
      case 'weeks': return this.withLocal(this.local + count * 7 * DAY);
      case 'months': return this.withLocal(addMonths(this.local, count));
      case 'years': return this.withLocal(addMonths(this.local, count * 12));
    }
  }

  private plusSeconds(seconds: number): Moment {
    if (this.precision === 'day') throw new RangeError('A date without a time has no seconds');
    return this.at(this.instant + seconds);
  }

  plusAmount(amount: Amount): Moment {
    if ('seconds' in amount) return amount.seconds === 0 ? this : this.plusSeconds(amount.seconds);
    return this.plus(amount.months, 'months').plus(amount.days, 'days');
  }

  minusAmount(amount: Amount): Moment {
    if (!('seconds' in amount)) return this.plusAmount({ months: -amount.months, days: -amount.days });
    // A date cannot go back by hours, so it goes back by whole days.
    if (this.precision === 'day') return this.plus(-(Math.floor(amount.seconds / DAY) + 1), 'days');
    return this.plusAmount({ seconds: -amount.seconds });
  }

  /** The time from this moment to another. */
  until(end: Moment): Amount {
    if (this.precision === 'day' && end.precision === 'day') return this.periodUntil(end);
    if (this.precision === 'floating' && end.precision !== 'day') return { seconds: end.local - this.local };
    const hasInstant = ({ precision }: Moment) => precision === 'offset' || precision === 'zoned';
    if (hasInstant(this) && hasInstant(end)) return { seconds: end.instant - this.instant };
    throw new Error('Start and end of the event are of different types');
  }

  /** Java Period.between. */
  private periodUntil(end: Moment): Amount {
    const monthOf = (date: Date) => date.getUTCFullYear() * 12 + date.getUTCMonth();
    let months = monthOf(end.date) - monthOf(this.date);
    let days = end.date.getUTCDate() - this.date.getUTCDate();
    if (months > 0 && days < 0) {
      months -= 1;
      days = Math.trunc((end.local - addMonths(this.local, months)) / DAY);
    } else if (months < 0 && days > 0) {
      months += 1;
      days -= daysInMonth(end.date);
    }
    return { months, days };
  }
}
