// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
import type { Calendar, Driver, Geofence, Group, Maintenance } from '@/lib/types';
import { createCollection } from './collection';

const byId = (item: { id: number }) => item.id;

export const { useStore: useGeofencesStore, actions: geofencesActions } =
  createCollection<Geofence>(byId);

export const { useStore: useGroupsStore, actions: groupsActions } = createCollection<Group>(byId);

/** Keyed by the driver's own identifier, because positions refer to drivers by it. */
export const { useStore: useDriversStore, actions: driversActions } = createCollection<Driver>(
  (driver) => driver.uniqueId,
);

export const { useStore: useMaintenancesStore, actions: maintenancesActions } =
  createCollection<Maintenance>(byId);

export const { useStore: useCalendarsStore, actions: calendarsActions } =
  createCollection<Calendar>(byId);
