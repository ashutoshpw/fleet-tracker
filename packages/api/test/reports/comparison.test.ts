import { afterAll, beforeAll, describe, expect, test } from 'bun:test';
import { ADMIN, RESTRICTED, seed, USER } from './fixture';
import { Comparison, comparisonEnabled, type Settings } from './harness';

const EXCEL = 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet';

const period = (from: string, to: string) => `from=${encodeURIComponent(from)}&to=${encodeURIComponent(to)}`;

const PERIODS = {
  'half a day': period('2025-12-28T00:00:00Z', '2025-12-28T12:00:00Z'),
  'a whole day': period('2025-12-31T00:00:00Z', '2026-01-01T00:00:00Z'),
  'a day in another offset': period('2026-03-08T00:00:00-05:00', '2026-03-09T00:00:00-04:00'),
  'a week, from stored events': period('2025-12-26T00:00:00Z', '2026-01-02T00:00:00Z'),
  'nothing': period('2020-01-01T00:00:00Z', '2020-01-02T00:00:00Z'),
  'backwards': period('2025-12-29T00:00:00Z', '2025-12-28T00:00:00Z'),
};
const SELECTIONS = ['', 'deviceId=1', 'deviceId=1&deviceId=2&deviceId=3&deviceId=4', 'groupId=1', 'groupId=2&deviceId=3',
  'deviceId=5', 'groupId=99'];

describe.skipIf(!comparisonEnabled)('reports against stock Traccar', () => {
  let api: Comparison;

  beforeAll(async () => {
    api = await Comparison.start();
    await seed(api);
  }, 120_000);
  afterAll(() => api?.stop());

  for (const settings of ['standard', 'variant'] satisfies Settings[]) {
    describe(`${settings} settings`, () => {
      for (const [name, dates] of Object.entries(PERIODS)) {
        test(name, async () => {
          for (const selection of SELECTIONS) {
            for (const report of ['trips', 'stops', 'summary', 'route', 'events', 'combined']) {
              await api.same(`/reports/${report}?${selection}&${dates}`, USER, settings);
            }
            await api.same(`/reports/geofences?${selection}&geofenceId=1&geofenceId=3&${dates}`, USER, settings);
          }
          await api.same(`/reports/trips?${dates}`, ADMIN, settings);
          await api.same(`/reports/stops?${dates}`, ADMIN, settings);
          await api.same(`/reports/events?${dates}`, ADMIN, settings);
        }, 60_000);
      }
    });
  }

  test('there is something to compare', async () => {
    const count = async (report: string, settings: Settings = 'standard') =>
      (JSON.parse(await api.same(`/reports/${report}`, USER, settings)) as unknown[]).length;
    const [day, week] = [PERIODS['a whole day'], PERIODS['a week, from stored events']];
    for (const settings of ['standard', 'variant'] satisfies Settings[]) {
      expect(await count(`trips?${day}`, settings)).toBeGreaterThan(9);
      expect(await count(`stops?${day}`, settings)).toBeGreaterThan(9);
      expect(await count(`trips?${week}`, settings)).toBeGreaterThan(9);
    }
    expect(await count(`geofences?geofenceId=1&${week}`)).toBeGreaterThan(5);
  });

  test('event types and alarms', async () => {
    const dates = PERIODS['a week, from stored events'];
    for (const query of ['type=alarm', 'type=alarm&alarm=sos', 'type=allEvents&alarm=sos', 'type=deviceMoving&type=geofenceEnter',
      'type=alarm&type=maintenance&alarm=sos&alarm=lowBattery', 'type=unknown', 'alarm=sos', 'type=']) {
      await api.same(`/reports/events?${query}&${dates}`, USER);
    }
  });

  test('daily summaries in several time zones', async () => {
    try {
      for (const zone of ['UTC', 'Asia/Kolkata', 'America/New_York', 'Europe/London', 'Pacific/Auckland', 'Africa/Cairo', 'Asia/Beirut']) {
        await api.sql('UPDATE tc_users SET attributes = $1 WHERE id = 2', [JSON.stringify({ timezone: zone })]);
        for (const dates of [
          period('2025-12-26T05:00:00Z', '2026-01-01T03:00:00Z'), period('2026-03-07T18:00:00Z', '2026-03-09T09:30:00Z'),
          period('2026-03-28T02:30:00Z', '2026-03-30T02:30:00Z'), PERIODS['half a day'], PERIODS.backwards,
        ]) {
          await api.same(`/reports/summary?daily=true&${dates}`, USER);
          await api.same(`/reports/summary?daily=true&${dates}`, USER, 'variant');
        }
      }
    } finally {
      await api.sql(`UPDATE tc_users SET attributes = '{}' WHERE id = 2`);
    }
  }, 60_000);

  test('errors, limits and restrictions', async () => {
    const dates = PERIODS['half a day'];
    for (const report of ['combined', 'route', 'events', 'geofences', 'summary', 'trips', 'stops']) {
      await api.same(`/reports/${report}?${dates}`, RESTRICTED);
      await api.same(`/reports/${report}?deviceId=1`, USER);
      await api.same(`/reports/${report}?from=2025-12-28T00:00:00Z`, USER);
      await api.same(`/reports/${report}?from=yesterday&to=today`, USER);
      await api.same(`/reports/${report}?deviceId=x&${dates}`, USER);
      await api.same(`/reports/${report}?${dates}`, 'nobody@fleet.test:x');
      await api.same(`/reports/${report}?${period('2025-12-01T00:00:00Z', '2025-12-12T00:00:00Z')}`, USER, 'variant');
      for (const Accept of ['text/html', EXCEL.replace('sheet', 'other'), 'application/json, */*',
        `${EXCEL};q=0.5, application/json;q=0.6`]) {
        await api.same(`/reports/${report}?deviceId=4&${dates}`, USER, 'standard', { headers: { Accept } });
      }
    }
    for (const type of ['route', 'events', 'summary', 'trips', 'stops', 'devices']) {
      await api.same(`/reports/${type}/xlsx?${dates}`, RESTRICTED, 'standard', { headers: { Accept: EXCEL } });
      await api.same(`/reports/${type}/xlsx?${dates}`, USER, 'standard', { headers: { Accept: 'application/json' } });
      await api.same(`/reports/${type}/mail?${dates}`, USER, 'standard', { headers: { Accept: '*/*' } });
      await api.same(`/reports/${type}/pdf?${dates}`, USER);
      if (type === 'devices') continue;
      await api.same(`/reports/${type}/xlsx?deviceId=1`, USER, 'standard', { headers: { Accept: '*/*' } });
      await api.same(`/reports/${type}?mail=true&${dates}`, USER, 'standard', { headers: { Accept: EXCEL } });
      if (type === 'route') continue;
      await api.same(`/reports/${type}/xlsx?${period('2025-12-01T00:00:00Z', '2025-12-12T00:00:00Z')}`, USER, 'variant',
        { headers: { Accept: '*/*' } });
    }
    await api.same('/reports/devices', USER);
    await api.same('/reports/other', USER);
    await api.same(`/reports/combined/xlsx?${dates}`, USER);
  }, 60_000);

  test('the log of actions', async () => {
    await api.sql('DELETE FROM tc_actions');
    const dates = PERIODS['half a day'];
    await api.same(`/reports/trips?deviceId=1&deviceId=2&groupId=1&${dates}`, USER);
    await api.same(`/reports/combined?${dates}`, USER);
    await api.same(`/reports/trips?${period('2025-12-01T00:00:00Z', '2025-12-12T00:00:00Z')}`, USER, 'variant');
    await api.request(`/reports/stops/xlsx?${dates}`, USER, 'standard', { headers: { Accept: '*/*' } });
    const read = `SELECT userid::int, actiontype, attributes::jsonb AS attributes FROM tc_actions WHERE actiontype = 'report' ORDER BY id`;
    const [stock, fleet] = [await api.stock.query(read), await api.fleet.query(read)];
    expect(fleet.rows).toHaveLength(4);
    expect(fleet.rows).toEqual(stock.rows);
  });

  test('saved reports', async () => {
    const send = (method: string, path: string, body?: object) => api.same(path, USER, 'standard', {
      method, headers: { 'Content-Type': 'application/json' }, body: body && JSON.stringify(body),
    });
    await send('POST', '/reports', { type: 'trips', description: 'Weekly', calendarId: 0, attributes: { daily: true } });
    await send('POST', '/reports', { type: 'route', description: 'A route', calendarId: 7 });
    await send('GET', '/reports');
    await send('GET', '/reports?keyword=week');
    await send('GET', '/reports/1');
    await send('GET', '/reports/77');
    await send('PUT', '/reports/1', { id: 1, type: 'stops', description: 'Changed', attributes: {} });
    await send('DELETE', '/reports/1');
    await send('GET', '/reports');
  });
});
