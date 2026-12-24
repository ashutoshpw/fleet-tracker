import { parseBoolean } from './config/config';
import { ApiException, HttpException } from './errors';

type ParamKind = 'PathParam' | 'QueryParam' | 'FormParam';

/** Jersey answers 404 for a path or query value that does not convert, and 400 for a form value. */
function conversionError(kind: ParamKind): HttpException {
  return new HttpException(kind === 'FormParam' ? 400 : 404, {}, `org.glassfish.jersey.server.ParamException$${kind}Exception`);
}

const ISO_ZONED = /^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}(:\d{2}(\.\d{0,9})?)?(Z|[+-]\d{2}:\d{2}(:\d{2})?)(\[[^\]]+\])?$/;

/** Traccar's date format for parameters: ISO 8601 with a time zone. Null when it does not fit. */
export function parseDate(value: string): Date | null {
  if (!ISO_ZONED.test(value)) return null;
  const text = value
    .replace(/\[.*$/, '')
    .replace(/T(\d{2}:\d{2})(?=Z|[+-])/, 'T$1:00')
    .replace(/\.(?=Z|[+-])/, '')
    .replace(/(\.\d{3})\d+/, '$1');
  const date = new Date(text);
  return Number.isNaN(date.getTime()) ? null : date;
}

function toInteger(value: string, bits: 32 | 64): number | null {
  if (!/^[+-]?\d+$/.test(value)) return null;
  const limit = 2n ** BigInt(bits - 1);
  const exact = BigInt(value.replace('+', ''));
  return exact >= limit || exact < -limit ? null : Number(exact);
}

/** Typed access to parameters with Jersey's defaults: zero, false or null when missing. */
export class Params {
  constructor(private readonly kind: ParamKind, private readonly values: URLSearchParams) {}

  has(name: string): boolean {
    return this.values.has(name);
  }

  string(name: string): string | null {
    return this.values.get(name);
  }

  strings(name: string): string[] {
    return this.values.getAll(name);
  }

  boolean(name: string): boolean {
    return parseBoolean(this.values.get(name) ?? '');
  }

  private integer(name: string, bits: 32 | 64): number | null {
    const value = this.values.get(name);
    if (value === null || value.trim() === '') return null;
    const result = toInteger(value, bits);
    if (result === null) throw conversionError(this.kind);
    return result;
  }

  long(name: string): number {
    return this.integer(name, 64) ?? 0;
  }

  int(name: string): number {
    return this.integer(name, 32) ?? 0;
  }

  optionalInt(name: string): number | null {
    return this.integer(name, 32);
  }

  double(name: string): number {
    const value = this.values.get(name)?.trim();
    if (!value) return 0;
    const result = Number(value);
    if (Number.isNaN(result)) throw conversionError(this.kind);
    return result;
  }

  longs(name: string): number[] {
    return this.values.getAll(name).map((value) => {
      const result = toInteger(value, 64);
      if (result === null) throw conversionError(this.kind);
      return result;
    });
  }

  date(name: string): Date | null {
    const value = this.values.get(name);
    if (value === null) return null;
    const result = parseDate(value);
    if (!result) throw conversionError(this.kind);
    return result;
  }
}

export class FormTypeException extends ApiException {
  constructor() {
    super('java.lang.IllegalStateException', 'The @FormParam is utilized when the content type of the request entity is '
      + 'not application/x-www-form-urlencoded');
  }
}
