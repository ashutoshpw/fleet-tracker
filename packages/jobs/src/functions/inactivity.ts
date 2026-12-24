// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2020 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in TypeScript.
import { type Config, Keys } from '@fleet/api/config';
import { enabledNotificators, errorText, getNumber, getString, writeValue } from '@fleet/api/jobs';
import { Calendar, create, Device, Event, Group, Notification, User, writeEntity } from '@fleet/api/models';
import { and, equals, ownedBy, ownersOf, type Storage } from '@fleet/api/storage';
import { sql } from 'drizzle-orm';
import { cron } from 'inngest';
import { Schedule } from '../calendar/schedule';
import { inngest } from '../client';
import { inactivityCheck, type NotificationRequested, notificationRequested } from '../events';
import { chunk, MINUTE, type Window, windowOf } from '../schedule';
import { inSystem, inTenant, type Services } from '../services';

const CHECK_PERIOD = 15 * MINUTE;
const START = 'deviceInactivityStart';
const PERIOD = 'deviceInactivityPeriod';
const MAX_GROUP_DEPTH = 3;
const TYPE = 'deviceInactive';

/** The setting of a device, or of the nearest group above it that has one. */
function findSetting(device: Device, groups: ReadonlyMap<number, Group>, key: string): number {
  const own = Math.trunc(getNumber(device.attributes, key));
  if (own > 0) return own;
  let { groupId } = device;
  for (let depth = 0; groupId > 0 && depth < MAX_GROUP_DEPTH; depth += 1) {
    const group = groups.get(groupId);
    if (!group) return 0;
    const value = Math.trunc(getNumber(group.attributes, key));
    if (value > 0) return value;
    ({ groupId } = group);
  }
  return 0;
}

/** Whether a reminder falls into the window: first after `deviceInactivityStart`, then each `deviceInactivityPeriod`. */
export function isInactive(device: Device, groups: ReadonlyMap<number, Group>, { after, until }: Window): boolean {
  const start = findSetting(device, groups, START);
  if (!device.lastUpdate || start === 0) return false;
  const now = until.getTime();
  const first = device.lastUpdate.getTime() + start;
  if (now < first) return false;
  if (after.getTime() < first) return true;
  const period = findSetting(device, groups, PERIOD);
  if (period === 0) return false;
  // Traccar loses a reminder that is due at the very moment of a check.
  return after.getTime() < first + Math.floor((now - first) / period) * period;
}

export const findInactivity = (services: () => Services) => inngest.createFunction({
  id: 'find-inactive-devices',
  name: 'Find inactive devices',
  triggers: [cron('*/15 * * * *')],
  retries: 3,
}, async ({ event, step }) => {
  const checks = await step.run('find-tenants', async () => {
    const time = windowOf(event.ts, CHECK_PERIOD).until.toISOString();
    const rows = await inSystem(services(), (storage) => storage.execute<{ id: string }>(sql`
      SELECT t.id FROM fleet_tenants t WHERE NOT t.disabled AND (
        EXISTS (SELECT 1 FROM tc_devices d WHERE d.tenantid = t.id AND d.attributes ? ${START})
        OR EXISTS (SELECT 1 FROM tc_groups g WHERE g.tenantid = t.id AND g.attributes ? ${START})
      ) ORDER BY t.id`));
    return rows.map(({ id }) => ({ tenantId: Number(id), time }));
  });
  for (const [index, tenants] of chunk(checks).entries()) {
    await step.sendEvent(`send-${index}`, tenants.map((check) =>
      inactivityCheck.create(check, { id: `inactivity-${check.tenantId}-${check.time}` })));
  }
  return { tenants: checks.length };
});

/** Stores the event, or finds the one that an earlier try has stored. */
async function storeEvent(storage: Storage, device: Device, time: Date): Promise<Event> {
  const existing = await storage.getObject(Event, {
    condition: and(equals('deviceId', device.id), and(equals('type', TYPE), equals('eventTime', time))),
  });
  if (existing) return existing;
  const event = create(Event, {
    type: TYPE, deviceId: device.id, eventTime: time, attributes: { lastUpdate: device.lastUpdate!.getTime() },
  });
  event.id = await storage.addObject(Event, event);
  return event;
}

async function isScheduled(storage: Storage, { calendarId }: Notification, time: Date): Promise<boolean> {
  const calendar = calendarId > 0 ? await storage.getById(Calendar, calendarId) : null;
  return !calendar?.data || new Schedule(calendar.data).checkMoment(time);
}

/** Who hears about an event that no position came with. Port of NotificationManager. */
async function findRequests(
  storage: Storage, { config, logger }: { config: Config } & Pick<Services, 'logger'>, tenantId: number, event: Event,
): Promise<NotificationRequested[]> {
  const blocked = config.string(Keys.NOTIFICATION_BLOCK_USERS)?.split(',').map(Number) ?? [];
  const enabled = enabledNotificators(config);
  const direct = await storage.getObjects(Notification, { condition: ownedBy(Device, event.deviceId, Notification) });
  const linked = new Map(direct.filter(({ type }) => type === TYPE).map((item) => [item.id, item]));
  const users = new Map<number, { notification: Notification; userIds: number[] }>();
  const readers = await storage.getObjects(User, { condition: ownersOf(User, Device, event.deviceId), order: { column: 'id' } });
  for (const user of readers.filter(({ id, disabled }) => !disabled && !blocked.includes(id))) {
    const own = await storage.getObjects(Notification, { condition: ownedBy(User, user.id, Notification) });
    for (const notification of own.filter(({ id, type, always }) => type === TYPE && (always || linked.has(id)))) {
      const entry = users.get(notification.id) ?? { notification, userIds: [] };
      entry.userIds.push(user.id);
      users.set(notification.id, entry);
    }
  }

  const requests: NotificationRequested[] = [];
  for (const { notification, userIds } of users.values()) {
    // This event has no geofence, so a list of geofences leaves it out.
    if (getString(notification.attributes, 'geofenceIds') !== null) continue;
    try {
      if (!(await isScheduled(storage, notification, event.eventTime!))) continue;
    } catch (error) {
      logger.warn('Notification rule is not readable', { tenantId, notificationId: notification.id, error: errorText(error) });
      continue;
    }
    const names = new Set((notification.notificators ?? '').split(',').map((name) => name.trim()));
    const notificators = [...names].filter((name) => enabled.includes(name));
    if (notificators.length === 0) continue;
    requests.push({
      tenantId, eventId: event.id, event: JSON.parse(writeEntity(Event, event)) as Record<string, unknown>, position: null,
      notificationId: notification.id, userIds, notificators,
    });
  }
  return requests;
}

/** Creates `deviceInactive` events for one tenant. */
export const checkInactivity = (services: () => Services) => inngest.createFunction({
  id: 'check-inactive-devices',
  name: 'Check inactive devices of a tenant',
  triggers: [inactivityCheck],
  retries: 3,
}, async ({ event: { data }, step }) => {
  const { events, requests } = await step.run('check', () => inTenant(services(), data.tenantId, async (storage) => {
    const until = new Date(data.time);
    const window = { after: new Date(until.getTime() - CHECK_PERIOD), until };
    const groups = new Map((await storage.getObjects(Group)).map((group) => [group.id, group]));
    const devices = (await storage.getObjects(Device)).filter((device) => isInactive(device, groups, window));
    const found: NotificationRequested[] = [];
    for (const device of devices) {
      const event = await storeEvent(storage, device, until);
      found.push(...await findRequests(storage, services(), data.tenantId, event));
    }
    return { events: devices.length, requests: found };
  }));
  for (const [index, items] of chunk(requests).entries()) {
    await step.sendEvent(`notify-${index}`, items.map((request) =>
      notificationRequested.create(request, { id: `inactivity-${request.eventId}-${request.notificationId}` })));
  }
  return { events, notifications: requests.length };
});
