import { afterAll, beforeAll, describe, expect, test } from 'bun:test';
import { Contract, contractEnabled, idOf } from './harness';

const ADMIN = 'admin@fleet.test:admin';
const MANAGER = 'manager@fleet.test:manager';
const USER = 'user@fleet.test:user';

const CALENDAR = Buffer.from([
  'BEGIN:VCALENDAR', 'VERSION:2.0', 'PRODID:-//Fleet//Test//EN', 'BEGIN:VEVENT', 'UID:1',
  'DTSTART;TZID=America/Los_Angeles:20230101T000000', 'DTEND;TZID=America/Los_Angeles:20230101T010000',
  'RRULE:FREQ=DAILY', 'SUMMARY:Event', 'END:VEVENT', 'END:VCALENDAR', '',
].join('\r\n')).toString('base64');

describe.skipIf(!contractEnabled)('objects', () => {
  let api: Contract;

  beforeAll(async () => {
    api = await Contract.start();
    await api.same('POST', '/users', { json: { name: 'Admin', email: 'Admin@Fleet.test ', password: 'admin' } });
    await api.same('POST', '/users', {
      as: ADMIN, json: { name: 'Manager', email: 'manager@fleet.test', password: 'manager', userLimit: 5, deviceLimit: -1 },
    });
    await api.same('POST', '/users', {
      as: MANAGER, json: { name: 'User', email: 'user@fleet.test', password: 'user' },
    });
  }, 60_000);

  afterAll(() => api?.stop());

  const kinds: [string, Record<string, unknown>, Record<string, unknown>][] = [
    ['groups', { name: 'Group' }, { name: 'Group 2', attributes: { speedLimit: 50.0 } }],
    ['devices', { name: 'Device', uniqueId: ' 1001 ', phone: ' 12 ' }, { name: 'B', uniqueId: '1001', category: 'car' }],
    ['geofences', { name: 'Zone', area: 'CIRCLE (55.75 37.61, 100)' }, { name: 'Zone', area: 'BAD', description: 'x' }],
    ['drivers', { name: 'Driver', uniqueId: ' d1 ' }, { name: 'Driver 2', uniqueId: 'd2' }],
    ['calendars', { name: 'Calendar', data: CALENDAR }, { name: 'Calendar 2', data: CALENDAR }],
    ['maintenance', { name: 'Service', type: 'totalDistance', start: 1, period: 2.5 },
      { name: 'Service', type: 'hours', start: 0, period: 1e10 }],
    ['notifications', { type: 'alarm', notificators: 'web', always: true },
      { type: 'geofenceExit', notificators: 'web,mail', attributes: { alarms: 'sos' } }],
    ['commands', { type: 'custom', description: 'Command', attributes: { data: 'x' }, unknown: 1 },
      { type: 'engineStop', description: 'Stop', textChannel: true }],
    ['attributes/computed', { description: 'Sum', attribute: 'sum', expression: '1 + 1', type: 'number' },
      { description: 'Sum', attribute: 'sum', expression: '2', type: 'string', priority: 3 }],
    ['orders', { uniqueId: 'o1', description: 'Order', fromAddress: 'a' }, { uniqueId: 'o2', toAddress: 'b' }],
    ['points', { name: 'Point', latitude: 1, longitude: 2.5, description: 'a <b> & c' },
      { name: 'Point', latitude: -1.25, longitude: 1e-5 }],
  ];

  for (const [path, first, second] of kinds) {
    test(`${path}: add, read, change, search and remove`, async () => {
      const id = idOf(await api.same('POST', `/${path}`, { as: ADMIN, json: first }));
      await api.same('GET', `/${path}/${id}`, { as: ADMIN });
      await api.same('GET', `/${path}/${id}`, { as: USER });
      await api.same('GET', `/${path}`, { as: ADMIN });
      await api.same('GET', `/${path}`, { as: USER });
      await api.same('GET', `/${path}?all=true`, { as: ADMIN });
      await api.same('GET', `/${path}?all=true&excludeAttributes=true`, { as: MANAGER });
      await api.same('PUT', `/${path}/${id}`, { as: ADMIN, json: { id, ...second } });
      await api.same('PUT', `/${path}/${id}`, { as: USER, json: { id, ...second } });
      await api.same('GET', `/${path}/${id}`, { as: ADMIN });
      for (const query of [
        'keyword=O', 'keyword=zzz', 'limit=1', 'limit=1&offset=1', 'offset=1', 'userId=2', 'userId=1', 'userId=99',
        'groupId=1', 'deviceId=1', 'excludeAttributes=true', 'keyword=', 'limit=', 'limit=x', 'userId=x',
        'userId=99999999999999999999', 'all=TRUE',
      ]) {
        await api.same('GET', `/${path}?${query}`, { as: ADMIN });
      }
      for (const query of ['userId=1', 'userId=3', 'groupId=1', 'deviceId=1']) {
        await api.same('GET', `/${path}?${query}`, { as: MANAGER });
      }
      // Traccar fails to bind a missing calendar file and says so; Fleet names the missing column.
      await api.same('POST', `/${path}`, { as: ADMIN, json: {}, ignoreBody: path === 'calendars' });
      await api.same('DELETE', `/${path}/${id}`, { as: USER });
      await api.same('DELETE', `/${path}/${id}`, { as: ADMIN });
      await api.same('GET', `/${path}/${id}`, { as: ADMIN });
      await api.same('DELETE', `/${path}/${id}`, { as: ADMIN });
      await api.same('GET', `/${path}/x`, { as: ADMIN });
      await api.same('GET', `/${path}/${id}`, { as: MANAGER });
      await api.same('GET', `/${path}`);
    }, 60_000);
  }

  test('attributes keep their number types and any shape', async () => {
    const attributes = '{"a":1.0,"b":5,"c":1e3,"d":null,"e":12345678901234567890,"f":[1.50,{"x":2.0}],"g":"ü\\t\\"x",'
      + '"h":-0.0001,"i":123456789.125,"j":true,"k":{}}';
    const id = idOf(await api.same('POST', '/groups', { as: ADMIN, json: `{"name":"n","attributes":${attributes}}` }));
    await api.same('GET', `/groups/${id}`, { as: ADMIN });
  });

  test('request bodies that do not fit', async () => {
    for (const json of [
      '{"name":"d1",', '{"name":"d1"', '[1]', '', 'null', '5', '1.5', 'true', '"x"', '{"name":d1}', '{name:"d1"}',
      '{"name":"d","uniqueId":"x"} x', '{"name":"d","foo":1}', '{"name":{},"uniqueId":"2"}', '{"name":"d","uniqueId":[1]}',
      '{"name":"d","groupId":"x"}', '{"groupId":true}', '{"groupId":9223372036854775808}', '{"disabled":"maybe"}',
      '{"disabled":1.5}', '{"expirationTime":"x"}', '{"expirationTime":{}}', '{"attributes":[]}', '{"attributes":"x"}',
      '{"uniqueId":"a/b"}', '{"uniqueId":".."}', '{"uniqueId":""}', '{"uniqueId":null}', '{"motionTime":1,"name":"q"}',
      '{"name":"a" "b"}', '{"name":"\\q"}', '{"name":"a\nb"}', '[', '{"attributes":{"a":[1,2}}',
      '{"name":"\\u12"}', '{"name":"\\u12zz"}', '{"name":"abc', '{"na', '{"attributes":{"a":["\\q"]}}', '{"n\\qame":"x"}',
      '{"attributes":{"a":x}}', '{"attributes":{"a":1]}',
    ]) {
      await api.same('POST', '/devices', { as: ADMIN, json });
    }
    await api.same('POST', '/devices', { as: ADMIN, body: 'x', type: 'text/plain' });
    await api.same('PUT', '/devices/1', { as: ADMIN, json: '' });
  }, 30_000);

  test('conversions of values', async () => {
    let number = 0;
    for (const members of [
      '"groupId":"0","disabled":"true"', '"groupId":null,"disabled":null,"attributes":null', '"groupId":0.9,"disabled":1',
      '"name":5', '"name":true', '"name":1.50', '"expirationTime":1700000000000', '"expirationTime":"2027-01-01"',
      '"expirationTime":"2027-01-01T10:00:00Z"', '"expirationTime":"2027-01-01T10:00:00+0530"',
      '"expirationTime":"2027-01-01T10:00:00.5+05:30"', '"expirationTime":"2027-01-01T10:00:00.123456Z"',
      '"expirationTime":"2027-01-01T10:00"', '"expirationTime":""', '"expirationTime":"1700000000000"',
      '"expirationTime":"Fri, 01 Jan 2027 10:00:00 GMT"', '"status":"online","lastUpdate":"2024-01-01T00:00:00Z","positionId":7',
      '"model":"a","model":"b"', '"phone":null,"contact":"c"',
    ]) {
      number += 1;
      await api.same('POST', '/devices', {
        as: ADMIN, json: `{"name":"v${number}","uniqueId":"v${number}",${members}}`,
      });
    }
    await api.same('GET', '/devices', { as: ADMIN });
  }, 30_000);

  test('database errors', async () => {
    await api.same('POST', '/devices', { as: ADMIN, json: { name: 'same', uniqueId: 'same' } });
    await api.same('POST', '/devices', { as: ADMIN, json: { name: 'same', uniqueId: 'same' } });
    await api.same('POST', '/devices', { as: ADMIN, json: { name: 'x', uniqueId: 'g', groupId: 999 } });
    await api.same('POST', '/devices', { as: ADMIN, json: { name: 'x', uniqueId: 'c', calendarId: 999 } });
    await api.same('POST', '/devices', { as: ADMIN, json: { id: 77, name: 'x', uniqueId: 'id' } });
    await api.same('PUT', '/devices/999', { as: ADMIN, json: { id: 999, name: 'x', uniqueId: 'nobody' } });
    await api.same('POST', '/notifications', { as: ADMIN, json: { type: 'alarm', commandId: 999 } });
    await api.same('POST', '/orders', { as: ADMIN, json: { uniqueId: 'x'.repeat(200) } });
  });

  test('group hierarchy has at most three levels', async () => {
    const add = async (json: object) => idOf(await api.same('POST', '/groups', { as: ADMIN, json }));
    const top = await add({ name: 'top' });
    const middle = await add({ name: 'middle', groupId: top });
    const bottom = await add({ name: 'bottom', groupId: middle });
    await api.same('POST', '/groups', { as: ADMIN, json: { name: 'below', groupId: bottom } });
    await api.same('PUT', `/groups/${top}`, { as: ADMIN, json: { id: top, name: 'top', groupId: bottom } });
    await api.same('PUT', `/groups/${top}`, { as: ADMIN, json: { id: top, name: 'top', groupId: top } });
  });

  test('calendar data', async () => {
    for (const data of ['QkVH', '!!', null, '']) {
      await api.same('POST', '/calendars', { as: ADMIN, json: { name: 'c', data } });
    }
  });

  test('points as KML', async () => {
    await api.same('POST', '/points', { as: ADMIN, json: { name: 'a & b', latitude: 1, longitude: 2, description: '<x>' } });
    await api.same('GET', '/points/kml', { as: ADMIN });
    await api.same('GET', '/points/kml', { as: USER });
  });

  test('paths, methods and media types', async () => {
    for (const [method, path] of [
      ['GET', '/nothing'], ['GET', '/devices/1/2/3'], ['PATCH', '/devices'], ['POST', '/devices/1'], ['GET', '/devices/'],
      ['DELETE', '/devices'], ['PUT', '/session'],
    ] as const) {
      await api.same(method, path, { as: ADMIN });
    }
    await api.same('GET', '/devices', { as: ADMIN, headers: { Accept: 'text/html' } });
    await api.same('GET', '/devices', { headers: { Accept: 'text/html, */*' } });
    await api.same('GET', '/devices', { as: ADMIN, headers: { Accept: 'application/*;q=0.5' } });
    await api.same('GET', '/devices', { as: ADMIN, headers: { Origin: 'https://other.test' } });
    const { stock, fleet } = await api.same('OPTIONS', '/devices', {
      headers: { Origin: 'https://other.test' }, normalize: () => '',
    });
    const allowed = (text: string) => text.split(/, ?/).sort();
    expect(allowed(fleet.headers.get('Allow')!)).toEqual(allowed(stock.headers.get('Allow')!));
  });
});
