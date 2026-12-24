// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2016 - 2026 Anton Tananaev (anton@traccar.org),
// Copyright 2016 - 2017 Andrey Kunitsyn (andrey@traccar.org), Apache License 2.0. Modified: rewritten in TypeScript.
import { boolean, date, defineModel, double, type EntityOf, long, string } from '../model/define';
import type { Event, Position } from '../model/index';

/** Members in the order in which Traccar writes them. */
const base = {
  deviceId: long(),
  deviceName: string(),
  distance: double(),
  averageSpeed: double(),
  maxSpeed: double(),
  spentFuel: double(),
  startOdometer: double(),
  endOdometer: double(),
  startTime: date(),
  endTime: date(),
};

export const TripItem = defineModel('TripReportItem', '', {
  ...base,
  business: boolean(),
  startPositionId: long(),
  endPositionId: long(),
  startLat: double(),
  startLon: double(),
  endLat: double(),
  endLon: double(),
  startAddress: string(),
  endAddress: string(),
  duration: long(),
  driverUniqueId: string(),
  driverName: string(),
});
export type TripItem = EntityOf<typeof TripItem>;

export const StopItem = defineModel('StopReportItem', '', {
  ...base,
  positionId: long(),
  latitude: double(),
  longitude: double(),
  address: string(),
  duration: long(),
  engineHours: long(),
});
export type StopItem = EntityOf<typeof StopItem>;

export const SummaryItem = defineModel('SummaryReportItem', '', {
  ...base,
  startHours: long(),
  endHours: long(),
  engineHours: long(),
});
export type SummaryItem = EntityOf<typeof SummaryItem>;

export const GeofenceItem = defineModel('GeofenceReportItem', '', { ...base, geofenceId: long() });
export type GeofenceItem = EntityOf<typeof GeofenceItem>;

export interface CombinedItem {
  deviceId: number;
  /** Longitude and latitude of every position. */
  route: [number, number][];
  events: Event[];
  positions: Position[];
}
