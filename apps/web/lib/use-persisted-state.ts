// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
import { useCallback, useSyncExternalStore } from 'react';

const listeners = new Map<string, Set<() => void>>();
const parsed = new Map<string, { raw: string; value: unknown }>();

const notify = (key: string): void => {
  listeners.get(key)?.forEach((listener) => listener());
};

const subscribe = (key: string, listener: () => void) => {
  const set = listeners.get(key) ?? new Set();
  listeners.set(key, set);
  set.add(listener);
  const onStorage = (event: StorageEvent) => {
    if (event.key === key) {
      listener();
    }
  };
  window.addEventListener('storage', onStorage);
  return () => {
    set.delete(listener);
    window.removeEventListener('storage', onStorage);
  };
};

/** Reads a stored value. The same stored text always gives the same object. */
const read = (key: string): unknown => {
  const raw = window.localStorage.getItem(key);
  if (raw === null) {
    return undefined;
  }
  const known = parsed.get(key);
  if (known?.raw === raw) {
    return known.value;
  }
  try {
    const value: unknown = JSON.parse(raw);
    parsed.set(key, { raw, value });
    return value;
  } catch {
    return undefined;
  }
};

export const savePersistedState = (key: string, value: unknown): void => {
  if (value === undefined) {
    window.localStorage.removeItem(key);
  } else {
    window.localStorage.setItem(key, JSON.stringify(value));
  }
  notify(key);
};

/**
 * State that stays in the browser's local storage. Every component that uses the same key sees the
 * same value, in other tabs too. Until something is saved, the value is `defaultValue`.
 */
export const usePersistedState = <T>(
  key: string,
  defaultValue: T,
): [T, (next: T | ((previous: T) => T)) => void] => {
  const stored = useSyncExternalStore(
    useCallback((listener: () => void) => subscribe(key, listener), [key]),
    () => read(key) as T | undefined,
    () => undefined,
  );
  const value = stored ?? defaultValue;

  const setValue = useCallback(
    (next: T | ((previous: T) => T)) => {
      const previous = (read(key) as T | undefined) ?? defaultValue;
      savePersistedState(key, next instanceof Function ? next(previous) : next);
    },
    [key, defaultValue],
  );
  return [value, setValue];
};
