// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
import { create } from 'zustand';
import type { FleetEvent } from '@/lib/types';

const maxEvents = 50;

export const useEventsStore = create<{ items: FleetEvent[] }>()(() => ({ items: [] }));

export const eventsActions = {
  /** Newest first. Only the latest ones are kept. */
  add: (events: readonly FleetEvent[]) =>
    useEventsStore.setState((state) => ({
      items: [...events, ...state.items].slice(0, maxEvents),
    })),
  delete: (event: Pick<FleetEvent, 'id'>) =>
    useEventsStore.setState((state) => ({ items: state.items.filter((it) => it.id !== event.id) })),
  deleteAll: () => useEventsStore.setState({ items: [] }),
};
