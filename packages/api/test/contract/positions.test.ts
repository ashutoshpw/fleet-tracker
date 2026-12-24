import { afterAll, beforeAll, describe, expect, test } from 'bun:test';
import { unzipSync } from 'fflate';
import { Contract, contractEnabled, idOf } from './harness';

const ADMIN = 'admin@fleet.test:admin';
const USER = 'user@fleet.test:user';
const DAY = 'from=2024-05-01T00:00:00Z&to=2024-05-02T00:00:00Z';

/** Traccar writes the columns of attributes in an order that changes with every start. */
function sortColumns(text: string): string {
  const rows = text.trim().split('\n').map((line) => line.match(/("([^"]|"")*"|[^,]*)(,|$)/g)!.map((cell) => cell.replace(/,$/, '')));
  if (rows[0]?.[0] !== 'id') return text;
  const order = rows[0].map((name, index) => ({ name, index })).filter(({ name }) => name)
    .sort((a, b) => (a.name < b.name ? -1 : 1));
  return rows.map((row) => order.map(({ index }) => row[index] ?? '').join()).join('\n');
}

describe.skipIf(!contractEnabled)('positions and events', () => {
  let api: Contract;
  let car: number;
  let foreign: number;

  beforeAll(async () => {
    api = await Contract.start();
    await api.same('POST', '/users', { json: { name: 'Admin', email: 'admin@fleet.test', password: 'admin' } });
    await api.same('POST', '/users', {
      as: ADMIN, json: { name: 'User', email: 'user@fleet.test', password: 'user', deviceLimit: -1 },
    });
    car = idOf(await api.same('POST', '/devices', { as: USER, json: { name: 'Car <1> & "co"', uniqueId: 'car' } }));
    foreign = idOf(await api.same('POST', '/devices', { as: ADMIN, json: { name: 'Foreign', uniqueId: 'foreign' } }));
    const insert = (device: number, minute: number, latitude: number, longitude: number, more: Record<string, unknown> = {}) => {
      const time = `2024-05-01 10:${String(minute).padStart(2, '0')}:00`;
      const row = {
        protocol: 'osmand', deviceid: device, servertime: time, devicetime: time, fixtime: time, valid: true, latitude, longitude,
        altitude: 12, speed: 5.5, course: 90, address: null, attributes: '{}', accuracy: 0, network: null, ...more,
      };
      const keys = Object.keys(row);
      return api.sql(`INSERT INTO tc_positions (${keys.join(', ')}) VALUES (${keys.map((_, index) => `$${index + 1}`).join(', ')})`,
        Object.values(row));
    };
    await insert(car, 0, 28.6, 77.2, { attributes: '{"ignition":true,"distance":0.0,"totalDistance":1000.5,"batteryLevel":80}' });
    await insert(car, 1, 28.61, 77.21, { address: 'Main road, "7" & <8>', attributes: '{"motion":true,"sat":7,"io1":"x,y"}' });
    await insert(car, 2, 28.62, 77.22, { valid: false, altitude: 0, course: 0.1, accuracy: 3.5 });
    await insert(car, 3, -33.123456789, 151.000001, {
      network: '{"radioType":"gsm","considerIp":false,"cellTowers":[{"cellId":1,"locationAreaCode":2,'
        + '"mobileCountryCode":404,"mobileNetworkCode":10}]}',
    });
    await insert(car, 5, 28.63, 77.23, { speed: 0 });
    await insert(foreign, 4, 1, 2);
    await api.sql('UPDATE tc_devices SET positionid = $1, lastupdate = $3, status = $4 WHERE id = $2',
      [5, car, '2024-05-01 10:05:00', 'online']);
    await api.sql('UPDATE tc_devices SET positionid = $1 WHERE id = $2', [6, foreign]);
    await api.sql(`INSERT INTO tc_events (type, eventtime, deviceid, positionid, attributes)
      VALUES ('deviceOnline', '2024-05-01 10:00:00', $1, NULL, '{}'),
        ('alarm', '2024-05-01 10:01:00', $1, 2, '{"alarm":"sos"}'), ('deviceOnline', '2024-05-01 10:00:00', $2, 6, '{}')`,
    [car, foreign]);
  }, 30_000);

  afterAll(() => api?.stop());

  test('lists of positions', async () => {
    for (const as of [USER, ADMIN]) {
      for (const query of [
        '', '?id=1', '?id=1&id=3', '?id=6', '?id=999', '?id=x', `?deviceId=${car}`, `?deviceId=${foreign}`, '?deviceId=999',
        `?deviceId=${car}&${DAY}`, `?deviceId=${foreign}&${DAY}`, `?${DAY}`, `?deviceId=${car}&from=2024-05-01T00:00:00Z`,
        `?deviceId=${car}&from=2024-05-01T10:01:00Z&to=2024-05-01T10:02:00Z`, `?deviceId=${car}&from=x&to=y`,
        `?deviceId=${car}&from=2024-05-02T00:00:00Z&to=2024-05-01T00:00:00Z`, `?deviceId=x&${DAY}`,
        `?deviceId=${car}&from=2024-05-01&to=2024-05-02`, `?deviceId=${car}&from=2024-05-01T15:31:00%2B05:30&to=2024-05-02T00:00:00Z`,
      ]) {
        await api.same('GET', `/positions${query}`, { as });
      }
    }
    await api.same('GET', `/positions?deviceId=${car}&${DAY}`, { as: USER, headers: { Accept: 'text/csv' }, ignoreBody: true });
  }, 30_000);

  test('positions inside a geofence', async () => {
    const zone = idOf(await api.same('POST', '/geofences', {
      as: USER, json: { name: 'z', area: 'CIRCLE (28.61 77.21, 2000)' },
    }));
    const polygon = idOf(await api.same('POST', '/geofences', {
      as: USER, json: { name: 'p', area: 'POLYGON ((28.5 77.1, 28.5 77.215, 28.7 77.215, 28.7 77.1, 28.5 77.1))' },
    }));
    const line = idOf(await api.same('POST', '/geofences', {
      as: USER, json: { name: 'l', area: 'LINESTRING (28.6 77.2, 28.63 77.23)', attributes: { polylineDistance: 100 } },
    }));
    for (const id of [zone, polygon, line, 999]) {
      await api.same('GET', `/positions?deviceId=${car}&geofenceId=${id}&${DAY}`, { as: USER });
      await api.same('GET', `/positions/csv?deviceId=${car}&geofenceId=${id}&${DAY}`, { as: USER, normalize: sortColumns });
    }
  });

  test('exports', async () => {
    for (const path of ['kml', 'csv', 'gpx']) {
      for (const query of [`deviceId=${car}&${DAY}`, `deviceId=${foreign}&${DAY}`, `deviceId=${car}`, DAY,
        `deviceId=${car}&from=2030-01-01T00:00:00Z&to=2030-01-02T00:00:00Z`]) {
        await api.same('GET', `/positions/${path}?${query}`, { as: USER, normalize: path === 'csv' ? sortColumns : undefined });
      }
    }
    const request = `/positions/kmz?deviceId=${car}&${DAY}`;
    const headers = { Authorization: `Basic ${btoa(USER)}` };
    const unpack = async (response: Response) => {
      const files = unzipSync(new Uint8Array(await response.arrayBuffer()));
      return {
        type: response.headers.get('Content-Type'), disposition: response.headers.get('Content-Disposition'),
        files: Object.entries(files).map(([name, bytes]) => [name, new TextDecoder().decode(bytes)]),
      };
    };
    expect(await unpack(await api.fleet.request(`/api${request}`, { headers })))
      .toEqual(await unpack(await fetch(`${process.env.TRACCAR_URL}/api${request}`, { headers })));
  }, 30_000);

  test('events', async () => {
    for (const as of [USER, ADMIN]) {
      for (const id of ['1', '2', '3', '999', 'x']) {
        await api.same('GET', `/events/${id}`, { as });
      }
    }
  });

  test('devices show their latest state', async () => {
    await api.same('GET', '/devices', { as: USER });
    await api.same('GET', '/positions', { as: USER });
  });

  test('accumulators', async () => {
    const put = (id: number, json: unknown, as = ADMIN) => api.same('PUT', `/devices/${id}/accumulators`, { as, json });
    await put(car, { deviceId: car, totalDistance: 5000.0, hours: 3_600_000 }, USER);
    await put(car, { deviceId: car, totalDistance: 5000.0, hours: 3_600_000 });
    await api.same('GET', `/positions?deviceId=${car}`, { as: USER });
    await put(car, { deviceId: car, totalDistance: 7.25 });
    await put(car, { deviceId: car, foo: 1 });
    await put(999, { deviceId: 999, hours: 1 });
    await api.same('GET', '/positions', { as: USER });
  });

  test('marking trips as business or private', async () => {
    await api.same('PUT', '/positions/1/business', { as: USER, json: { business: true } });
    await api.same('PUT', '/positions/6/business', { as: USER, json: { business: true } });
    await api.same('PUT', '/positions/999/business', { as: USER, json: { business: true } });
    await api.same('PUT', '/positions/1/business?business=true', { as: USER });
    await api.same('GET', '/positions?id=1', { as: USER });
  });

  test('removing positions', async () => {
    await api.same('DELETE', '/positions/6', { as: USER });
    await api.same('DELETE', '/positions/999', { as: USER });
    await api.same('DELETE', '/positions/2', { as: USER });
    await api.same('DELETE', '/positions/x', { as: USER });
    await api.same('DELETE', '/positions/5', { as: USER });
    await api.same('DELETE', `/positions?deviceId=${foreign}&${DAY}`, { as: USER });
    await api.same('DELETE', `/positions?deviceId=${car}`, { as: USER });
    await api.same('GET', `/positions?deviceId=${car}&${DAY}`, { as: USER });
    await api.same('DELETE', `/positions?deviceId=${car}&${DAY}`, { as: USER });
    await api.same('GET', `/positions?deviceId=${car}&${DAY}`, { as: USER });
    await api.same('GET', '/positions', { as: USER });
  });
});
