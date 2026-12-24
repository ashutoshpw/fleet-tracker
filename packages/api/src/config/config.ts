// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2015 - 2024 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in TypeScript, reads environment variables only.
import { NumberFormatException } from '../errors';
import type { ConfigKey } from './key';

export type Environment = Record<string, string | undefined>;

/** Traccar's rule: `web.url` is WEB_URL and `geocoder.onRequest` is GEOCODER_ON_REQUEST. */
export function environmentName(key: string): string {
  return key.replaceAll('.', '_').replace(/(\p{Lu})/gu, '_$1').toUpperCase();
}

export function parseBoolean(value: string): boolean {
  return value.toLowerCase() === 'true';
}

export function parseInteger(value: string): number {
  if (!/^[+-]?\d+$/.test(value)) {
    throw new NumberFormatException(value);
  }
  return Number(value);
}

export function parseDouble(value: string): number {
  const text = value.trim();
  const number = Number(text);
  if (text === '' || (Number.isNaN(number) && text !== 'NaN')) {
    throw new NumberFormatException(value);
  }
  return number;
}

export class Config {
  constructor(private readonly environment: Environment = process.env) {}

  /** Value of a key as written, or undefined when it is missing or empty. */
  raw(key: string): string | undefined {
    return this.environment[environmentName(key)] || undefined;
  }

  /** A variable that is not a Traccar key, like FLEET_MODE or ZSEND_API_KEY. */
  env(name: string): string | undefined {
    return this.environment[name] || undefined;
  }

  has(key: ConfigKey<unknown>): boolean {
    return this.raw(key.key) !== undefined;
  }

  string<D extends string | undefined>(key: ConfigKey<string, D>): string | D {
    return this.raw(key.key) ?? key.defaultValue;
  }

  boolean(key: ConfigKey<boolean>): boolean {
    const value = this.raw(key.key);
    return value !== undefined ? parseBoolean(value) : key.defaultValue ?? false;
  }

  /** Integer, long and double keys. Zero when there is neither a value nor a default. */
  number(key: ConfigKey<number>): number {
    const value = this.raw(key.key);
    if (value === undefined) {
      return key.defaultValue ?? 0;
    }
    return key.kind === 'double' ? parseDouble(value) : parseInteger(value);
  }

  get mode(): 'saas' | 'single' {
    return this.env('FLEET_MODE') === 'single' ? 'single' : 'saas';
  }

  /** Public address of this installation without a trailing slash. */
  get webUrl(): string {
    const url = this.raw('web.url');
    return url ? url.replace(/\/$/, '') : `http://localhost:${this.number({
      key: 'web.port', kind: 'integer', types: ['CONFIG'], defaultValue: 8082,
    })}`;
  }
}
