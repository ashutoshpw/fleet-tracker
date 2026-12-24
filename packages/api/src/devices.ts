// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2023 - 2024 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in TypeScript.
import { Device, Group, User } from './model/index';
import { MAX_GROUP_DEPTH, ownedBy, type Storage } from './storage/index';

/** Devices of a user, limited to some devices and groups (with their subgroups) when any are given. */
export async function getAccessibleDevices(
  storage: Storage, userId: number, deviceIds: readonly number[], groupIds: readonly number[],
): Promise<Device[]> {
  const devices = await storage.getObjects(Device, { condition: ownedBy(User, userId, Device) });
  if (deviceIds.length === 0 && groupIds.length === 0) {
    return devices;
  }
  const groups = await storage.getObjects(Group, { condition: ownedBy(User, userId, Group) });

  const selected = new Set(deviceIds);
  let level = [...groupIds];
  for (let depth = 0; depth < MAX_GROUP_DEPTH && level.length > 0; depth += 1) {
    const current = new Set(level);
    for (const device of devices) {
      if (device.groupId > 0 && current.has(device.groupId)) selected.add(device.id);
    }
    level = groups.filter(({ groupId }) => groupId > 0 && current.has(groupId)).map(({ id }) => id);
  }
  return devices.filter(({ id }) => selected.has(id));
}
