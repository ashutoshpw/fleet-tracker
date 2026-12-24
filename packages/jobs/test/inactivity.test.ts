import { create, Device, Group } from '@fleet/api/models';
import { afterAll, beforeAll, describe, expect, test } from 'bun:test';
import { inactivityCheck } from '../src/events';
import { checkInactivity, findInactivity, isInactive } from '../src/functions/inactivity';
import { HOUR, MINUTE } from '../src/schedule';
import { databaseAvailable, startJobs, type TestJobs } from './support';

const lastUpdate = new Date('2026-07-01T00:00:00Z');

describe('inactivity', () => {
  /** Quarters of an hour after the last update in which a reminder is due. */
  function dueAt(device: Device, groups: Group[] = []): number[] {
    const byId = new Map(groups.map((group) => [group.id, group]));
    return Array.from({ length: 40 }, (_, index) => index).filter((index) => {
      const until = new Date(lastUpdate.getTime() + index * 15 * MINUTE);
      return isInactive(device, byId, { after: new Date(until.getTime() - 15 * MINUTE), until });
    });
  }

  test('is reported once without a period', () => {
    const attributes = { deviceInactivityStart: 2 * HOUR };
    expect(dueAt(create(Device, { lastUpdate, attributes }))).toEqual([8]);
    expect(dueAt(create(Device, { attributes }))).toEqual([]);
    expect(dueAt(create(Device, { lastUpdate }))).toEqual([]);
  });

  test('is reported again after each period', () => {
    const attributes = { deviceInactivityStart: 2 * HOUR, deviceInactivityPeriod: 3 * HOUR };
    expect(dueAt(create(Device, { lastUpdate, attributes }))).toEqual([8, 20, 32]);
  });

  test('takes settings from up to three groups', () => {
    const groups = [1, 2, 3, 4].map((id) => create(Group, {
      id, groupId: id < 4 ? id + 1 : 0, attributes: id >= 3 ? { deviceInactivityStart: id * HOUR } : {},
    }));
    expect(dueAt(create(Device, { lastUpdate, groupId: 1 }), groups)).toEqual([12]);
    groups[2]!.attributes = {};
    expect(dueAt(create(Device, { lastUpdate, groupId: 1 }), groups)).toEqual([]);
    expect(dueAt(create(Device, { lastUpdate, groupId: 2 }), groups)).toEqual([16]);
  });
});

describe.skipIf(!databaseAvailable)('inactivity notifications', () => {
  const at = '2026-07-01T02:00:00.000Z';
  let jobs: TestJobs;
  const ids = { ann: 0, ben: 0, device: 0, always: 0, linked: 0 };

  beforeAll(async () => {
    jobs = await startJobs({ NOTIFICATOR_TYPES: 'web,mail,command,telegram', NOTIFICATION_BLOCK_USERS: '3' });
    const user = (name: string, more: object = {}) =>
      jobs.insert('tc_users', { tenantid: 1, name, email: `${name}@example.com`, attributes: {}, ...more });
    ids.ann = await user('ann');
    ids.ben = await user('ben');
    const blocked = await user('blocked');
    const disabled = await user('disabled', { disabled: true });
    const stranger = await user('stranger');
    expect(blocked).toBe(3);
    ids.device = await jobs.insert('tc_devices', {
      tenantid: 1, name: 'Van', uniqueid: 'van-1', lastupdate: lastUpdate, attributes: { deviceInactivityStart: 2 * HOUR },
    });
    const notification = (more: object) =>
      jobs.insert('tc_notifications', { tenantid: 1, type: 'deviceInactive', always: true, notificators: 'mail', attributes: {}, ...more });
    ids.always = await notification({ notificators: 'mail, telegram,sms' });
    ids.linked = await notification({ always: false });
    const calendar = await jobs.insert('tc_calendars', {
      tenantid: 1, name: 'Later',
      data: Buffer.from('BEGIN:VCALENDAR\nBEGIN:VEVENT\nDTSTART:20260701T030000Z\nDTEND:20260701T040000Z\nEND:VEVENT\nEND:VCALENDAR'),
    });
    const others = [
      await notification({ always: false }),
      await notification({ type: 'deviceOnline' }),
      await notification({ calendarid: calendar }),
      await notification({ attributes: { geofenceIds: '1' } }),
    ];
    for (const id of [ids.ann, ids.ben, blocked, disabled]) {
      await jobs.insert('tc_user_device', { userid: id, deviceid: ids.device });
    }
    for (const id of [ids.ann, ids.ben, blocked, disabled, stranger]) {
      await jobs.insert('tc_user_notification', { userid: id, notificationid: ids.always });
    }
    for (const id of [ids.linked, ...others]) await jobs.insert('tc_user_notification', { userid: ids.ann, notificationid: id });
    await jobs.insert('tc_device_notification', { deviceid: ids.device, notificationid: ids.linked });
  });

  afterAll(() => jobs.stop());

  test('start in the tenants that use them', async () => {
    await jobs.pool.query("INSERT INTO fleet_tenants (name) VALUES ('Other')");
    const { sent } = await jobs.run(findInactivity, at);
    expect(sent).toMatchObject([{ name: 'fleet/inactivity.check', id: `inactivity-1-${at}`, data: { tenantId: 1, time: at } }]);
  });

  test('reach the same users as in Traccar, also when a step is repeated', async () => {
    const first = await jobs.run(checkInactivity, inactivityCheck.create({ tenantId: 1, time: at }));
    const second = await jobs.run(checkInactivity, inactivityCheck.create({ tenantId: 1, time: at }));
    const { rows } = await jobs.pool.query('SELECT id, eventtime, attributes FROM tc_events');
    expect(rows).toEqual([{ id: expect.any(String), eventtime: new Date(at), attributes: { lastUpdate: lastUpdate.getTime() } }]);
    const eventId = Number(rows[0].id);
    const byId = (items: typeof first.sent) =>
      items.map(({ data }) => data).sort((a, b) => Number(a.notificationId) - Number(b.notificationId));
    expect(byId(first.sent)).toMatchObject([
      {
        eventId, notificationId: ids.always, userIds: [ids.ann, ids.ben], notificators: ['mail', 'telegram'], position: null,
        event: { id: eventId, type: 'deviceInactive', deviceId: ids.device, attributes: { lastUpdate: lastUpdate.getTime() } },
      },
      { eventId, notificationId: ids.linked, userIds: [ids.ann], notificators: ['mail'] },
    ]);
    expect(second.sent.map(({ id }) => id)).toEqual(first.sent.map(({ id }) => id));
  });
});
