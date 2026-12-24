// Ported from ical4j (https://github.com/ical4j/ical4j), Copyright (c) 2012 Ben Fortuna, BSD 3-Clause License.
// Modified: rewritten in TypeScript.
import { daysInMonth, Moment, type Unit } from './moment';
import { parseMoment } from './text';

/** Repetitions without a match after which a rule counts as finished. */
const MAX_EMPTY_REPETITIONS = 1000;
/** Dates that all rules of a calendar may produce for one question. */
const MAX_DATES = 200_000;
const DAY = 86_400;

/**
 * Bounds the work for rules such as `FREQ=SECONDLY;COUNT=1000000000`, or one that names every second of a year. The jobs
 * work for all tenants, so nobody's calendar may keep them busy.
 */
export class Budget {
  private left = MAX_DATES;

  spend(count: number): void {
    this.left -= count;
    if (this.left < 0) throw new Error('Recurrence rule has too many repetitions');
  }
}

/** Like flatMap, within a budget. */
function expand(dates: Moment[], budget: Budget, into: (date: Moment) => Moment[]): Moment[] {
  return dates.flatMap((date) => {
    const expanded = into(date);
    budget.spend(expanded.length);
    return expanded;
  });
}

/** From the shortest to the longest. */
const FREQUENCIES = ['SECONDLY', 'MINUTELY', 'HOURLY', 'DAILY', 'WEEKLY', 'MONTHLY', 'YEARLY'] as const;
type Frequency = (typeof FREQUENCIES)[number];
const UNITS: Record<Frequency, Unit> = {
  SECONDLY: 'seconds', MINUTELY: 'minutes', HOURLY: 'hours', DAILY: 'days', WEEKLY: 'weeks', MONTHLY: 'months', YEARLY: 'years',
};
const SKIPS = ['OMIT', 'BACKWARD', 'FORWARD'] as const;
/** Numbered as in JavaScript. */
const WEEKDAYS = ['SU', 'MO', 'TU', 'WE', 'TH', 'FR', 'SA'];

/** A weekday, with its position such as 2 in `2MO` or -1 in `-1FR`, or 0. */
interface DayRule {
  weekday: number;
  position: number;
}

function parseInteger(text: string): number {
  if (!/^[+-]?\d{1,10}$/.test(text)) throw new Error(`Invalid number ${text}`);
  return Number(text);
}

function parseWeekday(text: string): number {
  const weekday = WEEKDAYS.indexOf(text);
  if (weekday < 0) throw new Error(`Invalid weekday ${text}`);
  return weekday;
}

function parseDay(text: string): DayRule {
  const day = text.trim();
  const position = day.slice(0, -2);
  return { weekday: parseWeekday(day.slice(-2)), position: position === '' ? 0 : parseInteger(position) };
}

function parseNumbers(text: string, minimum: number, maximum: number, negative = false): number[] {
  return text.split(',').map((item) => {
    const number = parseInteger(item.trim());
    if (Math.abs(number) < minimum || Math.abs(number) > maximum || (number < 0 && !negative)) {
      throw new Error(`Value not in range: ${number}`);
    }
    return number;
  });
}

function parseChoice<T extends string>(name: string, value: string, choices: readonly T[]): T {
  const choice = choices.find((item) => item === value);
  if (choice === undefined) throw new Error(`Invalid value ${value} for ${name}`);
  return choice;
}

const startOfYear = (date: Date): number => Date.UTC(date.getUTCFullYear(), 0, 1);
/** From 1. */
const dayOfYear = (date: Date): number => Math.floor((date.getTime() - startOfYear(date)) / (DAY * 1000)) + 1;
const daysInYear = (date: Date): number => dayOfYear(new Date(Date.UTC(date.getUTCFullYear(), 11, 31)));

/** Day of the week from 0, counted from the first day of the week. */
const dayIndex = (date: Date, weekStart: number): number => (date.getUTCDay() - weekStart + 7) % 7;

/** Week number and number of weeks in its year. Week 1 is the first with at least four days in the year. */
function weekOfYear(date: Date, weekStart: number): { week: number; weeks: number } {
  const middleOf = (day: Date) => new Date(day.getTime() + (3 - dayIndex(day, weekStart)) * DAY * 1000);
  const weekOf = (day: Date) => Math.floor((dayOfYear(middleOf(day)) - 1) / 7) + 1;
  return { week: weekOf(date), weeks: weekOf(new Date(Date.UTC(middleOf(date).getUTCFullYear(), 11, 28))) };
}

function distinct(dates: Moment[]): Moment[] {
  return [...new Map(dates.toReversed().map((date) => [date.key, date])).values()].toReversed();
}

const byInstant = (a: Moment, b: Moment): number => a.instant - b.instant;

/** Position 1 is the first and -1 the last. */
const atPosition = <T>(items: T[], position: number): T[] => {
  const item = items.at(position > 0 ? position - 1 : position);
  return item === undefined ? [] : [item];
};

/** A recurrence rule (`RRULE`). */
export class Rule {
  private frequency: Frequency = 'DAILY';
  private skip: (typeof SKIPS)[number] = 'OMIT';
  private until: Moment | null = null;
  private count: number | null = null;
  private interval = 1;
  private seconds: number[] = [];
  private minutes: number[] = [];
  private hours: number[] = [];
  private days: DayRule[] = [];
  private monthDays: number[] = [];
  private yearDays: number[] = [];
  private weeks: number[] = [];
  private months: number[] = [];
  private positions: number[] = [];
  private weekStart = 1;

  constructor(text: string) {
    let hasFrequency = false;
    const tokens = text.trimEnd().replace(/;+$/, '').split(/[;=]/);
    for (let index = 0; index < tokens.length; index += 2) {
      const name = tokens[index]!.toUpperCase();
      const value = tokens[index + 1];
      if (value === undefined) throw new Error(`Missing value of ${name}`);
      hasFrequency ||= name === 'FREQ';
      this.set(name, value);
    }
    if (!hasFrequency) throw new Error('A recurrence rule MUST contain a FREQ rule part.');
  }

  private set(name: string, value: string): void {
    switch (name) {
      case 'FREQ': this.frequency = parseChoice(name, value, FREQUENCIES); break;
      case 'SKIP': this.skip = parseChoice(name, value, SKIPS); break;
      case 'RSCALE': parseChoice(name, value.toUpperCase(), ['GREGORIAN']); break;
      case 'UNTIL': this.until = parseMoment(value); break;
      // Zero and below mean no limit.
      case 'COUNT': this.count = parseInteger(value) > 0 ? parseInteger(value) : null; break;
      case 'INTERVAL': this.interval = Math.max(parseInteger(value), 1); break;
      case 'BYSECOND': this.seconds = parseNumbers(value, 0, 59); break;
      case 'BYMINUTE': this.minutes = parseNumbers(value, 0, 59); break;
      case 'BYHOUR': this.hours = parseNumbers(value, 0, 23); break;
      case 'BYDAY': this.days = value.split(',').map(parseDay); break;
      case 'BYMONTHDAY': this.monthDays = parseNumbers(value, 1, 31, true); break;
      case 'BYYEARDAY': this.yearDays = parseNumbers(value, 1, 366, true); break;
      case 'BYWEEKNO': this.weeks = parseNumbers(value, 1, 53, true); break;
      case 'BYMONTH': this.months = parseNumbers(value, 1, 12); break;
      case 'BYSETPOS': this.positions = parseNumbers(value, 1, 366, true); break;
      case 'WKST': this.weekStart = parseWeekday(value); break;
      default: throw new Error(`Invalid recurrence rule part: ${name}=${value}`);
    }
  }

  private step(seed: Moment, count: number): Moment {
    return seed.plus(this.interval * count, UNITS[this.frequency]);
  }

  /** Occurrences from `first` to `last`, both included, for an event that begins at `seed`. */
  dates(seed: Moment, first: Moment, last: Moment, budget: Budget): Moment[] {
    const [start, end, until] = [first.instant, last.instant, this.until?.instant ?? Infinity];
    const pastEnd = (instant: number) => instant > end || instant > until;
    let { date, next } = this.count === null ? this.seek(seed, first) : { date: seed, next: 1 };
    const dates: Moment[] = [];
    const outside = new Set<string>();
    let empty = 0;
    for (;;) {
      budget.spend(1);
      const candidates = this.candidates(seed, date, budget);
      if (candidates.length > 0) empty = 0;
      else {
        empty += 1;
        if (empty > MAX_EMPTY_REPETITIONS || pastEnd(date.instant)) return dates;
      }
      for (const candidate of candidates) {
        const { instant } = candidate;
        if (instant >= seed.instant) {
          if (instant < start || instant > end) outside.add(candidate.key);
          else if (!pastEnd(instant)) dates.push(candidate);
        }
        if (pastEnd(instant) || (this.count !== null && dates.length + outside.size >= this.count)) return dates;
      }
      date = this.step(seed, next);
      next += 1;
    }
  }

  /** Jumps close to the start of the period, first by doubling and then by halving. */
  private seek(seed: Moment, first: Moment): { date: Moment; next: number } {
    const limit = first.plus(-this.interval, UNITS[this.frequency]).instant;
    let date = seed;
    let high = 1;
    for (let next = this.step(seed, high); next.instant < limit; next = this.step(seed, high)) {
      date = next;
      high *= 2;
    }
    let low = Math.max(Math.floor(high / 2), 1);
    while (low < high) {
      const middle = Math.floor((low + high) / 2);
      const next = this.step(seed, middle);
      if (next.instant < limit) {
        date = next;
        low = middle + 1;
      } else {
        high = middle;
      }
    }
    return { date, next: low };
  }

  private isShorterThan(frequency: Frequency): boolean {
    return FREQUENCIES.indexOf(this.frequency) < FREQUENCIES.indexOf(frequency);
  }

  private candidates(seed: Moment, date: Moment, budget: Budget): Moment[] {
    const { frequency, days, weeks, yearDays, monthDays } = this;
    const yearly = frequency === 'YEARLY' && yearDays.length === 0;
    let dates = [date];
    if (this.months.length > 0) dates = expand(dates, budget, (item) => this.byMonth(item));
    if (weeks.length > 0) dates = expand(dates, budget, (item) => this.byWeek(item));
    if (yearDays.length > 0) dates = expand(dates, budget, (item) => this.byYearDay(item));
    if (monthDays.length > 0) {
      dates = expand(dates, budget, (item) => this.byMonthDay(item, monthDays));
    } else if (days.length === 0 && (frequency === 'MONTHLY' || (yearly && weeks.length === 0))) {
      dates = expand(dates, budget, (item) => this.byMonthDay(item, [seed.date.getUTCDate()]));
    }
    if (days.length > 0) {
      dates = expand(dates, budget, (item) => this.byDay(item, days));
    } else if (frequency === 'WEEKLY' || (yearly && weeks.length > 0 && monthDays.length === 0)) {
      dates = expand(dates, budget, (item) => this.byDay(item, [{ weekday: seed.date.getUTCDay(), position: 0 }]));
    }
    dates = this.byTime(dates, budget, this.hours, 'DAILY', 3600, 24);
    dates = this.byTime(dates, budget, this.minutes, 'HOURLY', 60, 60);
    dates = this.byTime(dates, budget, this.seconds, 'MINUTELY', 1, 60);
    dates = distinct(dates);
    if (this.positions.length > 0) {
      dates.sort(byInstant);
      dates = distinct(this.positions.flatMap((position) => atPosition(dates, position)));
    }
    return dates.map((item) => item.withEarlierOffset()).sort(byInstant);
  }

  private byMonth(date: Moment): Moment[] {
    const current = date.date.getUTCMonth() + 1;
    if (this.frequency !== 'YEARLY') return this.months.includes(current) ? [date] : [];
    // The day moves back to the last one of a shorter month.
    return this.months.map((month) => date.plus(month - current, 'months'));
  }

  private byWeek(date: Moment): Moment[] {
    const { week, weeks } = weekOfYear(date.date, this.weekStart);
    return this.weeks.filter((wanted) => Math.abs(wanted) <= weeks)
      .map((wanted) => date.plus((wanted > 0 ? wanted : weeks + 1 + wanted) - week, 'weeks'));
  }

  private byYearDay(date: Moment): Moment[] {
    const current = dayOfYear(date.date);
    if (this.frequency !== 'YEARLY') return this.yearDays.includes(current) ? [date] : [];
    const length = daysInYear(date.date);
    return this.yearDays.filter((wanted) => Math.abs(wanted) <= length)
      .map((wanted) => date.plus((wanted > 0 ? wanted : length + 1 + wanted) - current, 'days'));
  }

  private byMonthDay(date: Moment, days: number[]): Moment[] {
    const length = daysInMonth(date.date);
    const current = date.date.getUTCDate();
    if (this.isShorterThan('MONTHLY')) {
      return days.includes(current) || days.includes(current - length - 1) ? [date] : [];
    }
    const set = (item: Moment, day: number) => item.plus(day - item.date.getUTCDate(), 'days');
    const longest = date.date.getUTCMonth() === 1 ? 29 : length;
    return days.filter((day) => Math.abs(day) <= longest).flatMap((day) => {
      if (Math.abs(day) <= length) return [set(date, day > 0 ? day : length + 1 + day)];
      if (this.skip === 'OMIT') return [];
      if (day > 0) return [this.skip === 'BACKWARD' ? set(date, length) : set(date.plus(1, 'months'), 1)];
      if (this.skip === 'FORWARD') throw new Error(`Invalid value for DayOfMonth: ${-length}`);
      const previous = date.plus(-1, 'months');
      return [set(previous, daysInMonth(previous.date))];
    });
  }

  /** The days that the weekdays are picked from, as distances from the date. Nothing for the date alone. */
  private dayRange(date: Date): { first: number; length: number } | null {
    const { frequency } = this;
    if (frequency === 'DAILY' || this.yearDays.length > 0 || this.monthDays.length > 0) return null;
    if (frequency === 'WEEKLY' || this.weeks.length > 0) return { first: -dayIndex(date, this.weekStart), length: 7 };
    if (frequency === 'MONTHLY' || this.months.length > 0) return { first: 1 - date.getUTCDate(), length: daysInMonth(date) };
    return frequency === 'YEARLY' ? { first: 1 - dayOfYear(date), length: daysInYear(date) } : null;
  }

  private byDay(date: Moment, days: DayRule[]): Moment[] {
    const range = this.dayRange(date.date);
    if (range === null) {
      return days.some(({ weekday, position }) => weekday === date.date.getUTCDay() && position === 0) ? [date] : [];
    }
    const dates = Array.from({ length: range.length }, (_, index) => date.plus(range.first + index, 'days'));
    return days.flatMap(({ weekday, position }) => {
      const same = dates.filter((item) => item.date.getUTCDay() === weekday);
      return position === 0 ? same : atPosition(same, position);
    });
  }

  /** `BYHOUR`, `BYMINUTE` and `BYSECOND`: sets the field, or keeps only times that have it when the rule repeats more often. */
  private byTime(
    dates: Moment[], budget: Budget, values: number[], expandFrom: Frequency, size: number, limit: number,
  ): Moment[] {
    if (values.length === 0) return dates;
    if (dates.some(({ precision }) => precision === 'day')) throw new Error('Invalid temporal type for this rule');
    const fieldOf = ({ local }: Moment) => ((Math.floor(local / size) % limit) + limit) % limit;
    if (this.isShorterThan(expandFrom)) return dates.filter((date) => values.includes(fieldOf(date)));
    return expand(dates, budget, (date) => values.map((value) => date.withLocal(date.local + (value - fieldOf(date)) * size)));
  }
}
