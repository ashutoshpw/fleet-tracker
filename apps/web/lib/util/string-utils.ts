// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.

export const prefixString = (prefix: string, value: string): string =>
  prefix + value.charAt(0).toUpperCase() + value.slice(1);

export const unprefixString = (prefix: string, value: string): string =>
  value.charAt(prefix.length).toLowerCase() + value.slice(prefix.length + 1);

/** Lists are stored as text, separated by commas or, in old entries, by spaces. */
export const splitList = (value: unknown): string[] =>
  typeof value === 'string' ? value.split(/[, ]+/).filter(Boolean) : [];
