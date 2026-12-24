import { afterAll, beforeAll, beforeEach, describe, expect, test } from 'bun:test';
import { type NotificationRequested, notificationRequested } from '../src/events';
import { deliverNotification } from '../src/functions/notification';
import { databaseAvailable, startJobs, stubServer, type TestJobs } from './support';

const time = '2026-07-01T10:00:00.000Z';
let jobs: TestJobs;
let server: ReturnType<typeof stubServer>;
let sms: ReturnType<typeof stubServer>;
const ids = { ann: 0, ben: 0, device: 0, geofence: 0, notification: 0, event: 0, command: 0 };

const request = (values: Partial<NotificationRequested> = {}) => notificationRequested.create({
  tenantId: 1, eventId: ids.event, event: { id: ids.event, type: 'geofenceEnter', deviceId: ids.device, eventTime: time },
  position: null, notificationId: ids.notification, userIds: [ids.ann, ids.ben], notificators: ['mail'], ...values,
});

describe.skipIf(!databaseAvailable)('notifications', () => {
  beforeAll(async () => {
    server = stubServer();
    sms = stubServer();
    jobs = await startJobs({
      SMS_HTTP_URL: `${sms.url}/send`, SMS_HTTP_TEMPLATE: '{"to":"{phone}","text":"{message}"}',
    }, server.url);
    ids.ann = await jobs.insert('tc_users', {
      tenantid: 1, name: 'Ann', email: 'ann@example.com', phone: '+100', attributes: { language: 'de', timezone: 'Europe/Berlin' },
    });
    ids.ben = await jobs.insert('tc_users', { tenantid: 1, name: 'Ben', email: 'ben@example.com', phone: '+200', attributes: {} });
    ids.device = await jobs.insert('tc_devices', { tenantid: 1, name: 'Van', uniqueid: 'van-1' });
    ids.geofence = await jobs.insert('tc_geofences', { tenantid: 1, name: 'Depot', area: 'CIRCLE (1 2, 3)' });
    ids.command = await jobs.insert('tc_commands', { tenantid: 1, description: 'Stop', type: 'engineStop', textchannel: false });
    ids.notification = await jobs.insert('tc_notifications', {
      tenantid: 1, type: 'geofenceEnter', notificators: 'mail', always: true, commandid: ids.command,
    });
    ids.event = await jobs.insert('tc_events', {
      tenantid: 1, type: 'geofenceEnter', eventtime: time, deviceid: ids.device, geofenceid: ids.geofence, attributes: {},
    });
  });

  beforeEach(() => {
    jobs.mailer.take();
    jobs.mailer.failures.clear();
    jobs.warnings.length = 0;
  });

  afterAll(async () => {
    await jobs.stop();
    server.stop();
    sms.stop();
  });

  test('writes to every user in their language and time zone', async () => {
    const { result } = await jobs.run(deliverNotification, request());
    expect(result).toEqual({ sent: 2, failed: 0 });
    const [ann, ben] = jobs.mailer.take();
    expect(ann).toMatchObject({ to: 'ann@example.com', subject: expect.stringContaining('Van') });
    expect(ann!.html).toContain('Depot');
    expect(ann!.html).toContain('12:00:00');
    expect(ben!.html).toContain('10:00:00');
    expect(ben!.subject).toBe('Van: has entered geofence');
    expect(ann!.subject).not.toBe(ben!.subject);
    expect(ben!.html).toMatch(/https:\/\/fleet\.example\/unsubscribe\?token=[\w-]{20,}/);
  });

  test('tries again when that can help, and only for the message that failed', async () => {
    jobs.mailer.failures.set('ann@example.com', 503);
    const { result, attempts } = await jobs.run(deliverNotification, request());
    expect(result).toEqual({ sent: 1, failed: 1 });
    expect(attempts).toEqual({ [`mail-to-${ids.ann}`]: 3, [`mail-to-${ids.ben}`]: 1 });
    expect(jobs.mailer.take().map(({ to }) => to)).toEqual(['ben@example.com']);
    expect(jobs.warnings).toHaveLength(3);
    expect(jobs.warnings[0]).toEqual({
      message: 'Notification failed',
      fields: {
        tenantId: 1, eventId: ids.event, notificationId: ids.notification, userId: ids.ann, notificator: 'mail', permanent: false,
        error: 'jakarta.mail.MessagingException: Mail service answered 503',
      },
    });
  });

  test('gives up at once when another try cannot help', async () => {
    jobs.mailer.failures.set('ann@example.com', 422);
    const { attempts } = await jobs.run(deliverNotification, request({ userIds: [ids.ann], notificators: ['mail', 'telegram'] }));
    expect(attempts).toEqual({ [`mail-to-${ids.ann}`]: 1, [`telegram-to-${ids.ann}`]: 1 });
    expect(jobs.warnings.map(({ fields }) => fields?.permanent)).toEqual([true, true]);
  });

  test('uses the other channels', async () => {
    const { result } = await jobs.run(
      deliverNotification, request({ userIds: [ids.ben], notificators: ['sms', 'web', 'command'] }));
    expect(result).toEqual({ sent: 3, failed: 0 });
    expect(sms.calls).toHaveLength(1);
    expect(JSON.parse(sms.calls[0]!.body)).toEqual({ to: '+200', text: expect.stringContaining('Van') });
    const calls = new Map(server.calls.map(({ path, body }) => [path, JSON.parse(body) as Record<string, any>]));
    expect(calls.get('/internal/commands/send')).toMatchObject({ id: ids.command, type: 'engineStop', deviceId: ids.device });
    expect(calls.get('/internal/socket/events')).toMatchObject({
      userIds: [ids.ben], event: { id: ids.event, attributes: { message: expect.stringContaining('Van') } },
    });
  });

  test('sees nothing of another tenant', async () => {
    const { rows } = await jobs.pool.query<{ id: string }>("INSERT INTO fleet_tenants (name) VALUES ('Other') RETURNING id");
    await jobs.insert('tc_servers', { tenantid: Number(rows[0]!.id) });
    const { result } = await jobs.run(deliverNotification, request({ tenantId: Number(rows[0]!.id) }));
    expect(result).toEqual({ sent: 2, failed: 0 });
    expect(jobs.mailer.take()).toEqual([]);
  });

  test('takes the event and the position from the message when the event is not stored', async () => {
    const position = { id: 5, deviceId: ids.device, fixTime: time, latitude: 1.5, longitude: 2.5, speed: 10, unknown: 1, attributes: {} };
    await jobs.run(deliverNotification, request({
      eventId: 987654, userIds: [ids.ben], position,
      event: { id: 987654, type: 'deviceOverspeed', deviceId: ids.device, eventTime: time, attributes: { speed: 60, speedLimit: 50 } },
    }));
    const [mail] = jobs.mailer.take();
    expect(mail!.subject).toContain('Van');
    expect(jobs.warnings).toEqual([]);
  });
});
