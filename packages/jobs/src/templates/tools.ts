import { formatDouble, getString, isDouble, TimeZone } from '@fleet/api/jobs';
import type { Fields, Model } from '@fleet/api/models';
import entities from './html-entities.json';
import { Double } from './velocity';

const ENTITIES: Record<string, string> = entities;

/** HTML entities of Velocity's EscapeTool, which writes `ë` as `&euml;` but leaves an apostrophe. */
export const escapeHtml = (text: string): string =>
  text.replace(/["&<>\u00a0-\uffff]/g, (char) => ENTITIES[char] ?? char);

const pad = (value: number, length = 2) => String(value).padStart(length, '0');

/** Java's SimpleDateFormat for patterns of numbers. */
export function formatDate(pattern: string, date: Date, zone: TimeZone): string {
  const local = new Date(zone.toLocal(date.getTime()));
  const fields: Record<string, string> = {
    yyyy: pad(local.getUTCFullYear(), 4),
    MM: pad(local.getUTCMonth() + 1),
    dd: pad(local.getUTCDate()),
    HH: pad(local.getUTCHours()),
    mm: pad(local.getUTCMinutes()),
    ss: pad(local.getUTCSeconds()),
  };
  return pattern.replace(/[A-Za-z]+/g, (field) => {
    const value = fields[field];
    if (value === undefined) throw new Error(`Template: unknown date field ${field}`);
    return value;
  });
}

/** Java's DecimalFormat with one decimal: rounds a tie to the even neighbour. */
export function formatDecimal(value: number): string {
  // Only odd quarters lie exactly between two results, and toFixed() rounds those up.
  const tie = Number.isInteger(value * 4) && Math.abs(value * 4) % 2 === 1;
  return (tie ? (2 * Math.round(value * 5)) / 10 : value).toFixed(1);
}

const double = (value: number) => new Double(value, formatDouble);

/** An object as templates see it: its fields, and Java's getters for its attributes. */
export function subject<F extends Fields>(model: Model<F>, object: Record<string, unknown> | null): object | null {
  if (!object) return null;
  const fields = Object.fromEntries(Object.entries(object).map(([name, value]) =>
    [name, model.fields[name]?.kind === 'double' ? double(value as number) : value]));
  const attributes = (object.attributes ?? {}) as Record<string, unknown>;
  return {
    ...fields,
    attributes: Object.fromEntries(Object.entries(attributes).map(([name, value]) =>
      [name, typeof value === 'number' && (isDouble(attributes, name) || !Number.isSafeInteger(value)) ? double(value) : value])),
    getString: (name: string) => getString(attributes, name),
    getLong: (name: string) => Math.trunc(Number(attributes[name] ?? 0)),
  };
}

class ChangeableDate {
  value = new Date();

  setTime(millis: number): void {
    this.value = new Date(millis);
  }
}

export const dateTool = {
  getDate: () => new ChangeableDate(),
  format(pattern: string, date: Date | ChangeableDate | null, _locale: unknown, zone: TimeZone): string | null {
    const value = date instanceof ChangeableDate ? date.value : date;
    return value && formatDate(pattern, value, zone);
  },
};

export const numberTool = {
  /** Patterns are `0.0` and a unit. */
  format: (pattern: string, value: Double | null) => value && pattern.replace('0.0', formatDecimal(value.value)),
};

export const escapeTool = {
  html: (value: unknown) => (value == null ? null : escapeHtml(String(value))),
};
