// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2019 - 2023 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in TypeScript.

/** Where a value may be set, besides the default. */
export type KeyType = 'CONFIG' | 'SERVER' | 'USER' | 'DEVICE';

export type ValueKind = 'string' | 'boolean' | 'integer' | 'long' | 'double';

export interface ConfigKey<T, D extends T | undefined = T | undefined> {
  readonly key: string;
  readonly kind: ValueKind;
  readonly types: readonly KeyType[];
  readonly defaultValue: D;
}

/** A key that exists once for each protocol, for example `osmand.port`. */
export interface ConfigSuffix<T, D extends T | undefined = T | undefined> {
  withPrefix(prefix: string): ConfigKey<T, D>;
}

function keyFactory<T>(kind: ValueKind) {
  function create(key: string, types: readonly KeyType[]): ConfigKey<T, undefined>;
  function create(key: string, types: readonly KeyType[], defaultValue: T): ConfigKey<T, T>;
  function create(key: string, types: readonly KeyType[], defaultValue?: T): ConfigKey<T> {
    return { key, kind, types, defaultValue };
  }
  return create;
}

function suffixFactory<T>(kind: ValueKind) {
  function create(suffix: string, types: readonly KeyType[]): ConfigSuffix<T, undefined>;
  function create(suffix: string, types: readonly KeyType[], defaultValue: T): ConfigSuffix<T, T>;
  function create(suffix: string, types: readonly KeyType[], defaultValue?: T): ConfigSuffix<T> {
    return { withPrefix: (prefix) => ({ key: prefix + suffix, kind, types, defaultValue }) };
  }
  return create;
}

export const stringKey = keyFactory<string>('string');
export const booleanKey = keyFactory<boolean>('boolean');
export const integerKey = keyFactory<number>('integer');
export const longKey = keyFactory<number>('long');
export const doubleKey = keyFactory<number>('double');

export const stringSuffix = suffixFactory<string>('string');
export const booleanSuffix = suffixFactory<boolean>('boolean');
export const integerSuffix = suffixFactory<number>('integer');
export const longSuffix = suffixFactory<number>('long');
