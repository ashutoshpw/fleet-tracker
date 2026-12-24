// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
import { create } from 'zustand';

export interface CollectionState<T> {
  items: Record<string, T>;
}

/** A store of objects that are loaded once and replaced after a change. */
export const createCollection = <T>(keyOf: (item: T) => string | number) => {
  const useStore = create<CollectionState<T>>()(() => ({ items: {} }));
  const toMap = (items: readonly T[]): Record<string, T> =>
    Object.fromEntries(items.map((item) => [keyOf(item), item]));

  const actions = {
    /** Replaces everything. */
    refresh: (items: readonly T[]) => useStore.setState({ items: toMap(items) }),
    /** Adds or replaces the given objects and keeps the others. */
    update: (items: readonly T[]) =>
      useStore.setState((state) => ({ items: { ...state.items, ...toMap(items) } })),
  };
  return { useStore, actions };
};
