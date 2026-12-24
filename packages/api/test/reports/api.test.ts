import { afterAll, beforeAll, describe, expect, test } from 'bun:test';
import { ServerClient } from '../../src/server-client';
import { databaseAvailable, startApi, stubServer, type TestApi } from '../support';
import { readWorkbook } from './read-workbook';

const ANNA = 'anna@fleet.test:secret';
const PERIOD = 'from=2026-01-05T00:00:00Z&to=2026-01-05T06:00:00Z';
const EXCEL = 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet';

describe.skipIf(!databaseAvailable)('reports', () => {
  let api: TestApi;
  let excel: Pick<TestApi, 'request' | 'json'>;

  beforeAll(async () => {
    api = await startApi();
    excel = api.variant({ REPORT_EXCEL_ENABLED: 'true' });
    for (const name of ['anna', 'boris']) {
      await api.json('POST', '/users', { json: { name, email: `${name}@fleet.test`, password: 'secret' } });
    }
    const names = ['Car', 'car', 'A name that is much longer than Excel allows, one', 'A name that is much longer than Excel allows, two'];
    for (const [index, name] of names.entries()) {
      const { id } = await api.json<{ id: number }>('POST', '/devices', { as: ANNA, json: { name, uniqueId: `d${index}` } });
      await api.pool.query(`INSERT INTO tc_positions (tenantid, deviceid, protocol, servertime, devicetime, fixtime, valid, latitude,
          longitude, altitude, speed, course, accuracy, attributes)
        SELECT tenantid, id, 'osmand', t, t, t, true, 28.5 + minute * 0.01, 77, 0, 20, 0, 0,
          jsonb_build_object('motion', true, 'totalDistance', minute * 1000.0)
        FROM tc_devices, generate_series(0, 20) AS minute,
          LATERAL (SELECT '2026-01-05T01:00:00Z'::timestamptz + minute * interval '1 minute' AS t) AS times WHERE id = $1`, [id]);
    }
  }, 30_000);
  afterAll(() => api?.stop());

  test('Excel is off until the configuration allows it', async () => {
    const response = await api.request('GET', `/reports/trips/xlsx?${PERIOD}`, { as: ANNA });
    expect([response.status, await response.text()])
      .toEqual([400, 'java.lang.SecurityException: Excel reports are disabled']);
  });

  test('devices with equal or long names get sheets of their own', async () => {
    for (const report of ['trips', 'route', 'events']) {
      const response = await excel.request('GET', `/reports/${report}/xlsx?${PERIOD}`, { as: ANNA });
      const sheets = await readWorkbook(await response.bytes(), 1);
      expect(sheets.map(({ name }) => name)).toEqual(
        ['Car', 'car-2', 'A name that is much longer than', 'A name that is much longer th-2']);
    }
  });

  test('a report without devices still opens', async () => {
    const response = await excel.request('GET', `/reports/stops/xlsx?deviceId=999&${PERIOD}`, { as: ANNA });
    const [sheet] = await readWorkbook(await response.bytes(), 7);
    expect(sheet!.name).toBe('Report');
  });

  test('other tenants stay out of sight', async () => {
    const ids = (await api.json<{ id: number }[]>('GET', '/devices', { as: ANNA })).map(({ id }) => `deviceId=${id}`).join('&');
    for (const report of ['trips', 'stops', 'summary', 'route', 'events', 'combined']) {
      expect(await api.json<unknown[]>('GET', `/reports/${report}?${ids}&${PERIOD}`, { as: 'boris@fleet.test:secret' })).toEqual([]);
      expect((await api.json<unknown[]>('GET', `/reports/${report}?${ids}&${PERIOD}`, { as: ANNA })).length > 0)
        .toBe(!['stops', 'events'].includes(report));
    }
  });

  test('mail leaves an event in the outbox', async () => {
    const sent = await excel.request('GET', `/reports/events/mail?type=alarm&alarm=sos&deviceId=1&${PERIOD}`, { as: ANNA });
    expect(sent.status).toBe(204);
    const other = await excel.request('GET', `/reports/summary?mail=true&daily=true&${PERIOD}`, { as: ANNA, headers: { Accept: EXCEL } });
    expect(other.status).toBe(204);
    const { rows } = await api.pool.query('SELECT tenantid::int, name, payload FROM fleet_outbox ORDER BY id');
    const common = { groupIds: [], from: '2026-01-05T00:00:00.000Z', to: '2026-01-05T06:00:00.000Z' };
    expect(rows).toEqual([
      expect.objectContaining({
        name: 'fleet/report.mail.requested',
        payload: { ...common, type: 'events', types: ['alarm'], alarms: ['sos'], deviceIds: [1], daily: false,
          userId: rows[0].payload.userId, tenantId: rows[0].tenantid },
      }),
      expect.objectContaining({ payload: expect.objectContaining({ ...common, type: 'summary', daily: true }) }),
    ]);
  });

  test('missing addresses come from the Fleet server, up to the limit', async () => {
    const server = stubServer((request) => (new URL(request.url).searchParams.get('latitude') === '28.5'
      ? Response.json({ address: 'Connaught Place' }) : new Response('{"error":"down"}', { status: 500 })));
    try {
      const client = new ServerClient(server.url, 'secret');
      const read = (environment: Record<string, string>) => api.variant(environment, { server: client })
        .json<{ startAddress: string | null; endAddress: string | null }[]>('GET', `/reports/trips?${PERIOD}`, { as: ANNA });
      const [trip] = await read({});
      expect([trip!.startAddress, trip!.endAddress]).toEqual(['Connaught Place', null]);
      const calls = server.calls.length;
      expect((await read({ REPORT_GEOCODER_LIMIT: '1' }))[0]!.startAddress).toBeNull();
      expect((await read({ GEOCODER_ON_REQUEST: 'false' }))[0]!.startAddress).toBeNull();
      expect(server.calls).toHaveLength(calls);
    } finally {
      server.stop();
    }
  });
});
