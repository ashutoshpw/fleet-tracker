import { isDouble } from './attributes';

/** Formats a number like Java's Double.toString. */
export function formatDouble(value: number): string {
  if (Number.isNaN(value)) return 'NaN';
  if (!Number.isFinite(value)) return value > 0 ? 'Infinity' : '-Infinity';
  if (value === 0) return Object.is(value, -0) ? '-0.0' : '0.0';
  const size = Math.abs(value);
  if (size >= 1e-3 && size < 1e7) {
    const text = String(value);
    return text.includes('.') ? text : `${text}.0`;
  }
  const [mantissa, exponent] = value.toExponential().split('e') as [string, string];
  return `${mantissa.includes('.') ? mantissa : `${mantissa}.0`}E${exponent.replace('+', '')}`;
}

/** Jackson writes NaN and infinity as strings. */
export function writeDouble(value: number): string {
  return Number.isFinite(value) ? formatDouble(value) : `"${formatDouble(value)}"`;
}

export function writeDate(value: Date): string {
  return `"${value.toISOString().replace('Z', '+00:00')}"`;
}

/** Writes a value without a schema. A number is an integer unless it has a fraction or was read as a double. */
export function writeValue(value: unknown, asDouble = false): string {
  if (value == null) return 'null';
  switch (typeof value) {
    case 'string':
      return JSON.stringify(value);
    case 'boolean':
    case 'bigint':
      return String(value);
    case 'number':
      return asDouble || !Number.isSafeInteger(value) ? writeDouble(value) : String(value);
    case 'object':
      break;
    default:
      return 'null';
  }
  if (value instanceof Date) return writeDate(value);
  if (value instanceof Uint8Array) return `"${Buffer.from(value).toString('base64')}"`;
  if (Array.isArray(value)) {
    return `[${value.map((item, index) => writeValue(item, isDouble(value, String(index)))).join(',')}]`;
  }
  const members = Object.entries(value)
    .filter(([, member]) => member !== undefined)
    .map(([key, member]) => `${JSON.stringify(key)}:${writeValue(member, isDouble(value, key))}`);
  return `{${members.join(',')}}`;
}
