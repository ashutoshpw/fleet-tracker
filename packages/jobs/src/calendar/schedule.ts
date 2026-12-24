// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2016 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0, and from ical4j (https://github.com/ical4j/ical4j), Copyright (c) 2012 Ben Fortuna,
// BSD 3-Clause License. Modified: rewritten in TypeScript.
import { type Amount, customZone, Moment, regionZone, type Transition, windowsZone, type Zone } from './moment';
import { Budget, Rule } from './rule';
import { type Component, parseAmount, parseCalendar, parseLocal, parseMoment, parseOffset, type Property } from './text';

/** One occurrence of an event. */
export interface Period {
  start: Date;
  end: Date;
}

interface Span {
  start: Moment;
  end: Moment;
}

const END_OF_ZONES = Moment.floating(Date.UTC(2100, 0, 1) / 1000);

/** The clock changes of a `VTIMEZONE`, up to 2100. */
function parseZone(component: Component, budget: Budget): Zone {
  const transitions = component.childrenOf('STANDARD', 'DAYLIGHT').flatMap((observance): Transition[] => {
    const required = (name: string) => {
      const value = observance.first(name)?.value;
      if (value === undefined) throw new Error(`Time zone has no ${name}`);
      return value;
    };
    const change = { before: parseOffset(required('TZOFFSETFROM')), after: parseOffset(required('TZOFFSETTO')) };
    const start = parseMoment(required('DTSTART'));
    const onsets = [
      start,
      ...observance.all('RRULE').flatMap(({ value }) => new Rule(value).dates(start, start, END_OF_ZONES, budget)),
      ...observance.all('RDATE').flatMap(({ value }) => value.split(',').map(parseMoment)),
    ];
    return onsets.map(({ local }) => ({ local, ...change }));
  });
  if (transitions.length === 0) throw new Error('Time zone has no rules');
  return customZone(transitions.sort((a, b) => a.local - b.local));
}

/** Time zones by `TZID`. */
class Zones {
  /** Only those that are not in the tz database. */
  private readonly custom = new Map<string, Zone>();

  constructor(calendar: Component) {
    const budget = new Budget();
    for (const component of calendar.childrenOf('VTIMEZONE')) {
      const id = component.first('TZID')?.value ?? '';
      if (regionZone(id) === null) this.custom.set(id, parseZone(component, budget));
    }
  }

  private get(id: string): Zone {
    const zone = this.custom.get(id) ?? regionZone(id) ?? windowsZone(id);
    if (zone === null) throw new Error(`Unknown time-zone ID: ${id}`);
    return zone;
  }

  moment({ parameters }: Property, value: string): Moment {
    const id = parameters.get('TZID');
    return id === undefined ? parseMoment(value) : Moment.zoned(parseLocal(value), this.get(id));
  }
}

class ScheduledEvent {
  private readonly start: Moment;
  private readonly length: Amount;
  private readonly rules: Rule[];
  private readonly exceptionRules: Rule[];
  private readonly extra: Span[];
  private readonly exceptions: ReadonlySet<number>;
  /** The start names a zone that Java knows. */
  private readonly inRegion: boolean;

  constructor(component: Component, zones: Zones) {
    const start = component.first('DTSTART');
    if (start === undefined) throw new Error('Event has no start');
    this.start = zones.moment(start, start.value);
    this.inRegion = regionZone(start.parameters.get('TZID') ?? '') !== null;
    this.length = this.readLength(component, zones);
    const rules = (name: string) => component.all(name).map(({ value }) => new Rule(value));
    this.rules = rules('RRULE');
    this.exceptionRules = rules('EXRULE');
    const values = (name: string) => component.all(name)
      .flatMap((property) => property.value.split(',').map((value) => ({ property, value })));
    this.extra = values('RDATE').map(({ property, value }) => this.readExtra(property, value, zones));
    this.exceptions = new Set(values('EXDATE').map(({ property, value }) => zones.moment(property, value).instant));
  }

  private readLength(component: Component, zones: Zones): Amount {
    const duration = component.first('DURATION');
    if (duration !== undefined) return parseAmount(duration.value);
    const end = component.first('DTEND');
    if (end !== undefined) return this.start.until(zones.moment(end, end.value));
    return this.start.precision === 'day' ? { months: 0, days: 1 } : { seconds: 0 };
  }

  private readExtra(property: Property, value: string, zones: Zones): Span {
    const [from = '', to] = value.split('/', 2);
    const start = zones.moment(property, from);
    if (to === undefined) return { start, end: start.plusAmount(this.length) };
    return { start, end: /^[P+-]/.test(to) ? start.plusAmount(parseAmount(to)) : zones.moment(property, to) };
  }

  /** Occurrences that contain the moment, or start at it, in seconds since 1970. */
  periodsAt(instant: number, budget: Budget): [number, number][] {
    const now = this.start.at(instant);
    const from = now.minusAmount(this.length);
    const spanFrom = (start: Moment): Span => ({ start, end: start.plusAmount(this.length) });
    const repeat = (rule: Rule) => rule.dates(this.start, from, now, budget).map(spanFrom);
    const isCurrent = ({ start, end }: Span) =>
      start.instant === now.instant || (start.instant < now.instant && now.instant < end.instant);

    const regular = this.rules.length === 0 ? [spanFrom(this.start)] : this.rules.flatMap(repeat);
    const excluded = new Set(this.exceptionRules.flatMap(repeat).map(({ start }) => start.key));
    return [...this.extra, ...regular]
      .filter((span) => isCurrent(span) && !this.exceptions.has(span.start.instant) && !excluded.has(span.start.key))
      .map(({ start, end }) => [this.toInstant(start), this.toInstant(end)]);
  }

  /** Traccar reads local times again, so of a repeated hour it always means the first. */
  private toInstant(moment: Moment): number {
    if (!this.inRegion || moment.precision !== 'zoned') return moment.instant;
    return Moment.zoned(moment.local, this.start.zone).instant;
  }
}

/**
 * The events of an iCalendar file. Times without a zone are UTC, as on a Traccar server that runs in UTC. The same code
 * in Rust is in crates/processing/src/calendar.
 */
export class Schedule {
  private readonly events: ScheduledEvent[];

  constructor(data: Uint8Array | string) {
    const calendar = parseCalendar(typeof data === 'string' ? data : new TextDecoder().decode(data));
    const zones = new Zones(calendar);
    this.events = calendar.childrenOf('VEVENT').map((event) => new ScheduledEvent(event, zones));
  }

  /** Occurrences that contain the moment, or start at it, sorted by start. */
  findPeriods(date: Date): Period[] {
    const instant = Math.floor(date.getTime() / 1000);
    const budget = new Budget();
    const periods = new Map(this.events.flatMap((event) => event.periodsAt(instant, budget)).map((period) => [period.join(), period]));
    return [...periods.values()]
      .sort(([startA, endA], [startB, endB]) => startA - startB || endA - endB)
      .map(([start, end]) => ({ start: new Date(start * 1000), end: new Date(end * 1000) }));
  }

  checkMoment(date: Date): boolean {
    return this.findPeriods(date).length > 0;
  }
}
