// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.

import type { Device } from '../types';

export type DeviceMap = Record<string, Device>;

/**
 * Compares two device maps by some fields only. Used as an equality function, so that a component
 * that shows names does not render again each time a device reports.
 */
export const deviceEquality =
  (fields: readonly (keyof Device)[]) =>
  (previous: DeviceMap = {}, next: DeviceMap = {}): boolean => {
    if (previous === next) {
      return true;
    }
    const previousIds = Object.keys(previous);
    if (previousIds.length !== Object.keys(next).length) {
      return false;
    }
    return previousIds.every((id) => {
      const before = previous[id];
      const after = next[id];
      return before && after && fields.every((field) => before[field] === after[field]);
    });
  };
