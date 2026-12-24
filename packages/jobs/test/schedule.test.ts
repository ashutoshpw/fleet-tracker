import { afterAll, beforeAll, beforeEach, describe, expect, test } from 'bun:test';
import { expirationReached } from '../src/events';
import { deleteExpired, deleteTemporaryUsers, historyDays, maintainHistory } from '../src/functions/clean-up';
import { findExpired, sendExpiration } from '../src/functions/expirations';
import { collectStatistics } from '../src/functions/statistics';
import { Config } from '@fleet/api/config';
import { countSent } from '@fleet/api/notificators';
import { inTenant } from '../src/services';
import { DAY, HOUR, windowOf } from '../src/schedule';
import { databaseAvailable, startJobs, stubServer, type TestJobs } from './support';

test('windows of a schedule touch, also when Inngest is early or late', () => {
  const windows = ['2026-07-01T00:59:59Z', '2026-07-01T02:00:40Z', '2026-07-01T03:10:00Z']
    .map((time) => windowOf(Date.parse(time), HOUR));
  expect(windows.map(({ after, until }) => [after.toISOString().slice(11, 16), until.toISOString().slice(11, 16)]))
    .toEqual([['00:00', '01:00'], ['01:00', '02:00'], ['02:00', '03:00']]);
});

describe.skipIf(!databaseAvailable)('schedules', () => {
  let jobs: TestJobs;
  let server: ReturnType<typeof stubServer>;
  let analytics: ReturnType<typeof stubServer>;
  let answer: object = {};
  let other = 0;

  beforeAll(async () => {
    server = stubServer(() => answer);
    analytics = stubServer();
    jobs = await startJobs({
      NOTIFICATION_EXPIRATION_USER: 'true', NOTIFICATION_EXPIRATION_USER_REMINDER: String(DAY),
      NOTIFICATION_EXPIRATION_DEVICE: 'true', FLEET_HISTORY_DAYS: '30', SERVER_STATISTICS: analytics.url,
    }, server.url);
    const { rows } = await jobs.pool.query<{ id: string }>("INSERT INTO fleet_tenants (name) VALUES ('Other') RETURNING id");
    other = Number(rows[0]!.id);
    await jobs.insert('tc_servers', { tenantid: other });
  });

  beforeEach(() => {
    jobs.mailer.take();
  });

  afterAll(async () => {
    await jobs.stop();
    server.stop();
    analytics.stop();
  });

  test('announce expirations once', async () => {
    const user = (name: string, tenantid: number, expirationtime: string | null) =>
      jobs.insert('tc_users', { tenantid, name, email: `${name}@example.com`, attributes: {}, expirationtime });
    const now = await user('now', 1, '2026-07-01T10:00:00Z');
    const tomorrow = await user('tomorrow', other, '2026-07-02T09:30:00Z');
    await user('early', 1, '2026-07-01T09:00:00Z');
    const reader = await user('reader', 1, null);
    const device = await jobs.insert('tc_devices', { tenantid: 1, name: 'Van', uniqueid: 'van-1', expirationtime: '2026-07-01T09:59:00Z' });
    // Reminders for devices are off.
    await jobs.insert('tc_devices', { tenantid: 1, name: 'Car', uniqueid: 'car-1', expirationtime: '2026-07-02T09:59:00Z' });
    await jobs.insert('tc_user_device', { userid: reader, deviceid: device });

    const { sent } = await jobs.run(findExpired, '2026-07-01T10:00:01Z');
    expect(sent.map(({ data }) => data)).toEqual([
      { tenantId: 1, kind: 'user', id: now, reminder: false },
      { tenantId: other, kind: 'user', id: tomorrow, reminder: true },
      { tenantId: 1, kind: 'device', id: device, reminder: false },
    ]);
    for (const { data } of sent) await jobs.run(sendExpiration, expirationReached.create(data as never));
    expect(jobs.mailer.take().map(({ to, subject }) => [to, subject])).toEqual([
      ['now@example.com', 'Account expiration'],
      ['reader@example.com', 'Device expiration'],
      ['tomorrow@example.com', 'Account expiration reminder'],
    ]);
    expect((await jobs.run(findExpired, '2026-07-01T11:00:01Z')).sent.map(({ data }) => data.kind)).toEqual([]);
  });

  test('delete temporary users that have expired', async () => {
    const user = (name: string, temporary: boolean, millis: number) => jobs.insert('tc_users', {
      tenantid: other, name, email: `${name}@example.com`, temporary, expirationtime: new Date(Date.now() + millis),
    });
    await user('gone', true, -1000);
    await user('kept-temporary', true, HOUR);
    await user('kept-expired', false, -1000);
    await jobs.run(deleteTemporaryUsers, new Date().toISOString());
    const { rows } = await jobs.pool.query("SELECT name FROM tc_users WHERE name LIKE 'kept%' OR name = 'gone' ORDER BY name");
    expect(rows).toEqual([{ name: 'kept-expired' }, { name: 'kept-temporary' }]);
  });

  test('delete sessions and codes whose time is over', async () => {
    await jobs.pool.query(`INSERT INTO fleet_sessions (idhash, expiresat) VALUES
      ('old', now() - interval '1 minute'), ('new', now() + interval '1 minute')`);
    await jobs.pool.query(`INSERT INTO fleet_rate_limits (key, windowend, count) VALUES
      ('old', now() - interval '1 minute', 1), ('new', now() + interval '1 minute', 1)`);
    await jobs.run(deleteExpired, new Date().toISOString());
    expect((await jobs.pool.query('SELECT idhash FROM fleet_sessions')).rows).toEqual([{ idhash: 'new' }]);
    expect((await jobs.pool.query('SELECT key FROM fleet_rate_limits WHERE key NOT LIKE \'statistics:%\'')).rows).toEqual([{ key: 'new' }]);
  });

  test('keep the wanted days of history', async () => {
    const device = await jobs.insert('tc_devices', { tenantid: 1, name: 'Bus', uniqueid: 'bus-1' });
    for (const days of [40, 20]) {
      const time = new Date(Date.now() - days * DAY);
      await jobs.insert('tc_events', { tenantid: 1, type: 'deviceOnline', eventtime: time, deviceid: device });
      await jobs.pool.query('SELECT fleet_ensure_position_partitions(0, 50)');
      await jobs.insert('tc_positions', {
        tenantid: 1, deviceid: device, servertime: time, devicetime: time, fixtime: time, valid: true, latitude: 1, longitude: 2,
        altitude: 0, speed: 0, course: 0,
      });
    }
    const { result } = await jobs.run(maintainHistory, new Date().toISOString());
    expect(result).toEqual({ partitions: expect.any(Number), events: 1 });
    expect((await jobs.pool.query('SELECT count(*)::int AS n FROM tc_positions')).rows).toEqual([{ n: 1 }]);
    const tomorrow = new Date(Date.now() + DAY).toISOString().slice(0, 10).replaceAll('-', '');
    const { rows } = await jobs.pool.query("SELECT to_regclass($1) IS NOT NULL AS found", [`tc_positions_${tomorrow}`]);
    expect(rows).toEqual([{ found: true }]);
  });

  test('delete no history without a clear order', () => {
    expect(historyDays(new Config({}))).toBeNull();
    expect(historyDays(new Config({ FLEET_HISTORY_DAYS: '365' }))).toBe(365);
    for (const text of ['0', '-1', '1.5', 'a year']) expect(() => historyDays(new Config({ FLEET_HISTORY_DAYS: text }))).toThrow();
  });

  test('collect statistics for each tenant', async () => {
    await jobs.pool.query('DELETE FROM fleet_rate_limits');
    const day = (days: number) => new Date(Date.now() + days * DAY).toISOString().slice(0, 10);
    const count = (tenant: number, user: number, days: number, requests: number) => jobs.pool.query(
      'INSERT INTO fleet_request_counts (tenantid, userid, day, requests) VALUES ($1, $2, $3, $4)', [tenant, user, day(days), requests]);
    await count(1, 0, -1, 5);
    await count(1, 1, -1, 10);
    await count(1, 2, -1, 20);
    await count(1, 2, -2, 1);
    await count(1, 2, 0, 100);
    const inOther = { user: { tenantId: other } as never, inTenant: <T>(work: Parameters<typeof inTenant<T>>[2]) => inTenant(jobs.services, other, work) };
    await countSent(inOther, 'mailSent');
    await countSent(inOther, 'smsSent');
    await countSent(inOther, 'mailSent');
    await jobs.pool.query("UPDATE fleet_rate_limits SET key = replace(key, $1, $2) WHERE key LIKE 'statistics:%'", [day(0), day(-1)]);
    const quiet = Number((await jobs.pool.query("INSERT INTO fleet_tenants (name) VALUES ('Quiet') RETURNING id")).rows[0].id);
    answer = {
      messagesReceived: 57,
      tenants: [
        { tenantId: 0, activeUsers: 0, messagesReceived: 7, geocoderRequests: 3, protocols: {} },
        { tenantId: 1, activeUsers: 1, activeDevices: 3, requests: 2, messagesReceived: 40, messagesStored: 30, protocols: { osmand: 2, h02: 1 } },
        { tenantId: other, activeUsers: 1, activeDevices: 1, requests: 1, messagesReceived: 10, messagesStored: 9, protocols: { h02: 1 } },
      ],
    };

    const at = `${day(0)}T00:00:01.000Z`;
    await jobs.run(collectStatistics, at);
    // The same day again adds nothing.
    await jobs.run(collectStatistics, at);
    const { rows } = await jobs.pool.query(`SELECT tenantid::int, activeusers, activedevices, requests, messagesreceived, messagesstored,
      mailsent, smssent, geocoderrequests, protocols, capturetime FROM tc_statistics ORDER BY tenantid`);
    const capturetime = new Date(`${day(0)}T00:00:00Z`);
    expect(rows).toEqual([
      {
        tenantid: 1, activeusers: 2, activedevices: 3, requests: 38, messagesreceived: 47, messagesstored: 30, mailsent: 0, smssent: 0,
        geocoderrequests: 3, protocols: { osmand: 2, h02: 1 }, capturetime,
      },
      {
        tenantid: other, activeusers: 1, activedevices: 1, requests: 1, messagesreceived: 10, messagesstored: 9, mailsent: 2, smssent: 1,
        geocoderrequests: 0, protocols: { h02: 1 }, capturetime,
      },
    ]);
    expect(quiet).toBeGreaterThan(other);
    expect((await jobs.pool.query('SELECT requests FROM fleet_request_counts')).rows).toEqual([{ requests: 100 }]);
    const form = new URLSearchParams(analytics.calls[0]!.body);
    expect(Object.fromEntries(form)).toMatchObject({ messagesReceived: '57', mailSent: '2', protocols: '{"osmand":2,"h02":2}' });
  });
});
