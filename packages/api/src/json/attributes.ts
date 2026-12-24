/** Free-form values of a Traccar object. */
export type Attributes = Record<string, unknown>;

/**
 * Java keeps 5 and 5.0 apart and writes them back that way; JavaScript does not. Members that were
 * written as a floating point number are remembered here, per containing object or array.
 */
const doubleMembers = new WeakMap<object, Set<string>>();

export function markDouble(container: object, key: string): void {
  let members = doubleMembers.get(container);
  if (!members) {
    members = new Set();
    doubleMembers.set(container, members);
  }
  members.add(key);
}

export function isDouble(container: object, key: string): boolean {
  return doubleMembers.get(container)?.has(key) ?? false;
}

export function setDouble(attributes: Attributes, key: string, value: number): void {
  attributes[key] = value;
  markDouble(attributes, key);
}

/** A copy that keeps the difference between 5 and 5.0. */
export function copyAttributes(source: Attributes): Attributes {
  const copy = { ...source };
  const members = doubleMembers.get(source);
  if (members) {
    doubleMembers.set(copy, new Set(members));
  }
  return copy;
}

export function getString(attributes: Attributes, key: string): string | null {
  const value = attributes[key];
  return value == null ? null : String(value);
}

export function getNumber(attributes: Attributes, key: string, fallback = 0): number {
  const value = attributes[key];
  if (value == null) {
    return fallback;
  }
  const number = Number(value);
  return Number.isNaN(number) ? fallback : number;
}

export function getBoolean(attributes: Attributes, key: string): boolean {
  const value = attributes[key];
  return typeof value === 'boolean' ? value : value != null && String(value).toLowerCase() === 'true';
}
