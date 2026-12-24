// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
import type { Device, Group, Position } from '@/lib/types';

export interface DeviceFilter {
  statuses: string[];
  groups: number[];
  geofences: number[];
}

export type DeviceSort = '' | 'name' | 'lastUpdate';

export const emptyFilter: DeviceFilter = { statuses: [], groups: [], geofences: [] };

export const isFiltering = ({ statuses, groups, geofences }: DeviceFilter): boolean =>
  statuses.length + groups.length + geofences.length > 0;

/** The group of a device and every group above it. */
const groupsOf = (device: Device, groups: Readonly<Record<string, Group>>): number[] => {
  const ids: number[] = [];
  let { groupId } = device;
  while (groupId && !ids.includes(groupId)) {
    ids.push(groupId);
    groupId = groups[groupId]?.groupId ?? 0;
  }
  return ids;
};

const sorters: Record<Exclude<DeviceSort, ''>, (a: Device, b: Device) => number> = {
  name: (a, b) => a.name.localeCompare(b.name),
  lastUpdate: (a, b) =>
    (Date.parse(b.lastUpdate ?? '') || 0) - (Date.parse(a.lastUpdate ?? '') || 0),
};

interface Options {
  devices: Readonly<Record<string, Device>>;
  groups: Readonly<Record<string, Group>>;
  positions: Readonly<Record<string, Position>>;
  keyword: string;
  filter: DeviceFilter;
  sort: DeviceSort;
}

/** The devices that match the search text and every part of the filter. */
export const filterDevices = ({
  devices,
  groups,
  positions,
  keyword,
  filter,
  sort,
}: Options): Device[] => {
  const needle = keyword.toLowerCase();
  const matches = Object.values(devices).filter(
    (device) =>
      (!filter.statuses.length || filter.statuses.includes(device.status)) &&
      (!filter.groups.length ||
        groupsOf(device, groups).some((id) => filter.groups.includes(id))) &&
      (!filter.geofences.length ||
        positions[device.id]?.geofenceIds?.some((id) => filter.geofences.includes(id))) &&
      [device.name, device.uniqueId, device.phone, device.model, device.contact].some((text) =>
        text?.toLowerCase().includes(needle),
      ),
  );
  return sort ? matches.sort(sorters[sort]) : matches;
};
