import { isDouble } from '../../json/attributes';
import { formatDouble, writeDate } from '../../json/writer';
import type { TimeZone } from '../time-zone';

/**
 * Java's `%.1f` and `%f`: rounds the shortest decimal text of a number half up. toFixed() rounds the
 * exact binary value, so 0.25 agrees but 0.15 does not.
 */
export function formatFixed(value: number, digits: number): string {
  if (!Number.isFinite(value)) return formatDouble(value);
  const sign = value < 0 || Object.is(value, -0) ? '-' : '';
  const [mantissa, exponent = '0'] = String(Math.abs(value)).split('e');
  const [whole, fraction = ''] = mantissa!.split('.');
  // The value is `all` times ten to the power of -scale.
  const all = BigInt(whole + fraction);
  const scale = fraction.length - Number(exponent);
  let scaled: bigint;
  if (scale <= digits) {
    scaled = all * 10n ** BigInt(digits - scale);
  } else {
    const divisor = 10n ** BigInt(scale - digits);
    scaled = (all + divisor / 2n) / divisor;
  }
  const text = scaled.toString().padStart(digits + 1, '0');
  return sign + (digits > 0 ? `${text.slice(0, -digits)}.${text.slice(-digits)}` : text);
}

const DAY = 86_400_000;
const pad = (value: number, length = 2) => String(value).padStart(length, '0');

/**
 * Traccar's templates write years as `YYYY`, which is the year of the week. The last days of December
 * can so show the next year. Weeks start on Sunday and the first one contains January 1.
 */
function weekYear(local: Date): number {
  const saturday = new Date(local.getTime() + (6 - local.getUTCDay()) * DAY);
  return saturday.getUTCFullYear();
}

export function formatDay(date: Date | null, zone: TimeZone): string | null {
  if (!date) return null;
  const local = new Date(zone.toLocal(date.getTime()));
  return `${pad(weekYear(local), 4)}-${pad(local.getUTCMonth() + 1)}-${pad(local.getUTCDate())}`;
}

export function formatTime(date: Date | null, zone: TimeZone): string | null {
  if (!date) return null;
  const local = new Date(zone.toLocal(date.getTime()));
  return `${formatDay(date, zone)} ${pad(local.getUTCHours())}:${pad(local.getUTCMinutes())}:${pad(local.getUTCSeconds())}`;
}

/** A value as Java's toString() writes it. */
export function javaText(value: unknown, asDouble = false): string {
  if (value == null) return 'null';
  if (typeof value === 'number') {
    return asDouble || !Number.isSafeInteger(value) ? formatDouble(value) : String(value);
  }
  if (value instanceof Date) return writeDate(value);
  if (Array.isArray(value)) {
    return `[${value.map((item, index) => javaText(item, isDouble(value, String(index)))).join(', ')}]`;
  }
  if (typeof value === 'object') {
    return `{${Object.entries(value).map(([key, item]) => `${key}=${javaText(item, isDouble(value, key))}`).join(', ')}}`;
  }
  return String(value);
}
