// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
import { create } from 'zustand';

/** A stretch of the last 24 hours, for the bar that shows when a device moved. */
export interface MotionSegment {
  type: 'moving' | 'stopped';
  /** Milliseconds. */
  value: number;
}

/** Oldest first, by device ID. */
export type MotionMap = Record<string, MotionSegment[]>;

export const useMotionStore = create<{ items: MotionMap }>()(() => ({ items: {} }));

export const motionActions = {
  set: (items: MotionMap) => useMotionStore.setState({ items }),
  clear: () => useMotionStore.setState({ items: {} }),
};
