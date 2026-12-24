import { type Amount, Moment } from './moment';

/** A content line, such as `DTSTART;TZID=Asia/Dubai:20250809T120000`. */
export interface Property {
  name: string;
  parameters: Map<string, string>;
  value: string;
}

export class Component {
  readonly properties: Property[] = [];
  readonly children: Component[] = [];

  constructor(readonly name: string) {}

  all(name: string): Property[] {
    return this.properties.filter((property) => property.name === name);
  }

  first(name: string): Property | undefined {
    return this.properties.find((property) => property.name === name);
  }

  childrenOf(...names: string[]): Component[] {
    return this.children.filter((child) => names.includes(child.name));
  }
}

function parseProperty(line: string): Property {
  // Separators inside double quotes belong to a parameter.
  const [head = ''] = /^(?:"[^"]*"?|[^":])*/.exec(line) ?? [];
  const [name = '', ...parts] = head.match(/(?:"[^"]*"?|[^";])+/g) ?? [];
  const parameters = new Map<string, string>();
  for (const part of parts) {
    const at = part.indexOf('=');
    const key = part.slice(0, at).toUpperCase();
    if (at >= 0 && !parameters.has(key)) parameters.set(key, part.slice(at + 1).replace(/^"+|"+$/g, ''));
  }
  return { name: name.trimEnd().toUpperCase(), parameters, value: line.slice(head.length + 1).trimEnd() };
}

/** Joins lines that were folded: a line that starts with a space or a tab continues the one before. */
const unfold = (text: string): string[] => text.replace(/\r*\n[ \t]/g, '').split(/\r*\n/);

/** Reads the `VCALENDAR` of an iCalendar file. */
export function parseCalendar(text: string): Component {
  const lines = unfold(text).map(parseProperty).filter(({ name }) => name !== '');
  const [root, ...rest] = lines;
  if (!root?.name.endsWith('BEGIN') || root.value.toUpperCase() !== 'VCALENDAR') throw new Error('Not an iCalendar file');
  const open = [new Component('VCALENDAR')];
  for (const property of rest) {
    const current = open.at(-1)!;
    if (property.name === 'BEGIN') {
      open.push(new Component(property.value.toUpperCase()));
    } else if (property.name === 'END') {
      if (property.value.toUpperCase() !== current.name) throw new Error(`Unexpected end of ${property.value}`);
      open.pop();
      const parent = open.at(-1);
      if (parent === undefined) return current;
      parent.children.push(current);
    } else {
      current.properties.push(property);
    }
  }
  throw new Error('Unexpected end of file');
}

/** `20250131T100000`, or `20250131` where a time is not needed. */
export function parseLocal(text: string, timeRequired = true): number {
  const match = /^(\d{4})(\d\d)(\d\d)(?:T(\d\d)(\d\d)(\d\d))?$/.exec(text);
  const [year, month, day, hour, minute, second] = (match ?? []).slice(1).map((part) => Number(part ?? 0));
  if (match === null || (timeRequired && match[4] === undefined)) throw new Error(`Invalid date ${text}`);
  const date = new Date(Date.UTC(year!, month! - 1, day, hour, minute, second));
  const written = date.toISOString().replace(/[-:]|\.\d+Z/g, '');
  if (written.slice(0, text.length) !== text) throw new Error(`Invalid date ${text}`);
  return date.getTime() / 1000;
}

/** `Z`, `+02`, `+0530` or `-050000`, in seconds. */
export function parseOffset(text: string): number {
  if (text === 'Z') return 0;
  const match = /^([+-])(\d\d)(\d\d)?(\d\d)?$/.exec(text);
  if (match === null) throw new Error(`Invalid offset ${text}`);
  const [, sign, hours, minutes = 0, seconds = 0] = match;
  return (sign === '-' ? -1 : 1) * (Number(hours) * 3600 + Number(minutes) * 60 + Number(seconds));
}

/** `20250131`, `20250131T100000`, `20250131T100000Z` or `20250131T100000+0530`. */
export function parseMoment(text: string): Moment {
  if (/^\d{8}$/.test(text)) return Moment.day(parseLocal(text, false));
  const local = parseLocal(text.slice(0, 15));
  const zone = text.slice(15);
  return zone === '' ? Moment.floating(local) : Moment.withOffset(local, parseOffset(zone));
}

/** `P1W` and `P2D` count calendar days. Anything with a time counts seconds, 86400 for a day. */
export function parseAmount(text: string): Amount {
  const match = /^([+-])?P((?:\d+[A-Z])*)(T(?:\d+[A-Z])*)?$/.exec(text);
  const [, sign, date = '', time] = match ?? [];
  if (match === null || (date === '' && (time ?? 'T') === 'T')) throw new Error(`Invalid duration ${text}`);
  const read = (part: string, units: Record<string, number>) => {
    let total = 0;
    for (const [, count, unit] of part.matchAll(/(\d+)([A-Z])/g)) {
      const size = units[unit!];
      if (size === undefined) throw new Error(`Invalid duration ${text}`);
      total += Number(count) * size;
    }
    return total === 0 ? 0 : total * (sign === '-' ? -1 : 1);
  };
  if (time === undefined) return { months: 0, days: read(date, { W: 7, D: 1 }) };
  return { seconds: read(date, { D: 86_400 }) + read(time.slice(1), { H: 3600, M: 60, S: 1 }) };
}
