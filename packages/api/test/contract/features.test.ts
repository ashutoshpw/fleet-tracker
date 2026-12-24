import { afterAll, beforeAll, describe, expect, test } from 'bun:test';
import { type Answer, Contract, contractEnabled, idOf } from './harness';

const ADMIN = 'admin@fleet.test:admin';
const USER = 'user@fleet.test:user';
const MANAGER = 'manager@fleet.test:manager';

describe.skipIf(!contractEnabled)('commands, notifications, server and sharing', () => {
  let api: Contract;
  let user: number;
  let car: number;
  let group: number;

  beforeAll(async () => {
    api = await Contract.start({ OPENID_CLIENTS: '' });
    await api.same('POST', '/users', { json: { name: 'Admin', email: 'admin@fleet.test', password: 'admin' } });
    const add = async (name: string, more: object) => idOf(await api.same('POST', '/users', {
      as: ADMIN, json: { name, email: `${name}@fleet.test`, password: name, deviceLimit: -1, ...more },
    }));
    user = await add('user', { attributes: { 'openid.clients': 'app:secret:https://app.example/cb|https://app.example/cb2?x=1' } });
    await add('manager', { userLimit: 5 });
    group = idOf(await api.same('POST', '/groups', { as: USER, json: { name: 'Cars' } }));
    car = idOf(await api.same('POST', '/devices', { as: USER, json: { name: 'Car', uniqueId: 'car', groupId: group } }));
    await api.same('POST', '/devices', { as: USER, json: { name: 'Van', uniqueId: 'van', groupId: group } });
  }, 30_000);

  afterAll(() => api?.stop());

  test('sending commands', async () => {
    const send = (json: unknown, as = USER, query = '') => api.same('POST', `/commands/send${query}`, { as, json });
    await send({ deviceId: car, type: 'custom', attributes: { data: 'at {uniqueId}' } });
    await send({ deviceId: car, type: 'engineStop' });
    await send({ deviceId: car, type: 'engineStop', attributes: { noQueue: true } });
    await send({ deviceId: car, type: 'custom', textChannel: true, attributes: { data: 'x' } });
    await send({ deviceId: 999, type: 'custom' });
    await send({ deviceId: 999, type: 'custom' }, ADMIN);
    await send({ type: 'custom' });
    await send({ deviceId: car, type: 'custom' }, MANAGER);
    await send('');
    // Traccar goes through the devices in no fixed order.
    const sorted = (text: string) => JSON.stringify((JSON.parse(text) as { deviceId: number }[]).map(({ deviceId }) => deviceId).sort());
    await api.same('POST', `/commands/send?groupId=${group}`, {
      as: USER, json: { type: 'custom', attributes: { data: 'all' } }, normalize: sorted,
    });
    await send({ type: 'custom' }, USER, '?groupId=999');
    await send({ type: 'custom' }, MANAGER, `?groupId=${group}`);

    const saved = idOf(await api.same('POST', '/commands', {
      as: USER, json: { type: 'custom', description: 'Saved', attributes: { data: 'saved' } },
    }));
    await send({ id: saved, deviceId: car });
    await send({ id: saved, deviceId: car }, MANAGER);
    await send({ id: 999, deviceId: car });
    await send({ id: 999, deviceId: car }, ADMIN);
    await api.same('GET', `/commands/send?deviceId=${car}`, { as: USER });
    await api.same('POST', '/permissions', { as: USER, json: { deviceId: car, commandId: saved } });
    await api.same('GET', `/commands/send?deviceId=${car}`, { as: USER });
    await api.same('GET', `/commands/send?deviceId=${car}`, { as: MANAGER });
    await api.same('GET', '/commands/send', { as: USER });
    for (const query of ['', `?deviceId=${car}`, '?deviceId=999', '?textChannel=true', '?deviceId=x']) {
      await api.same('GET', `/commands/types${query}`, { as: USER });
    }
    await api.same('POST', `/attributes/computed/test?deviceId=${car}`, {
      as: USER, json: { attribute: 'a', expression: '1', type: 'number' },
    });
    await api.same('POST', `/attributes/computed/test?deviceId=${car}`, {
      as: ADMIN, json: { attribute: 'a', expression: '1', type: 'number' },
    });
  }, 30_000);

  test('notifications', async () => {
    await api.same('GET', '/notifications/types', { as: USER });
    // The order changes with every start of Traccar.
    const sorted = (text: string) => (text.match(/\{[^}]*\}/g) ?? []).sort().join();
    await api.same('GET', '/notifications/notificators', { as: USER, normalize: sorted });
    await api.same('GET', '/notifications/notificators?announcement=true', { as: USER, normalize: sorted });
    // Mail and commands both fail here, and the first one gives the text.
    await api.same('POST', '/notifications/test', { as: USER, json: '', ignoreBody: true });
    await api.same('POST', '/notifications/test/web', { as: USER, json: '' });
    await api.same('POST', '/notifications/test/nothing', { as: USER, json: '' });
    const message = { subject: 's', digest: 'd', body: 'b', priority: true };
    for (const as of [USER, MANAGER, ADMIN]) {
      await api.same('POST', '/notifications/send/web', { as, json: message });
      await api.same('POST', `/notifications/send/web?userId=${user}`, { as, json: message });
      await api.same('POST', '/notifications/send/nothing', { as, json: message });
      await api.same('POST', '/notifications/send/web?userId=999', { as, json: message });
    }
    await api.same('POST', '/notifications/send/web', { as: ADMIN, json: '' });
    await api.same('POST', '/notifications/send/web', { as: ADMIN, json: { foo: 1 } });
    for (const json of [
      { type: 'alarm', notificators: 'web,mail', always: true, attributes: { alarms: 'sos' } }, { type: null }, { notificators: null },
      { type: 'alarm', commandId: 0, calendarId: 0, description: 'd' },
    ]) {
      await api.same('POST', '/notifications', { as: USER, json });
    }
    await api.same('GET', '/notifications', { as: USER });
  }, 30_000);

  test('server settings', async () => {
    const disks = (text: string) => text.replace(/"storageSpace":(\[[^\]]*\]|null)/, '"storageSpace":0');
    const settings = {
      id: 1, registration: false, readonly: false, deviceReadonly: false, map: 'osm', bingKey: 'b', mapUrl: 'u', overlayUrl: 'o',
      latitude: 28.5, longitude: 77, zoom: 9, forceSettings: true, coordinateFormat: 'dms', limitCommands: false, disableReports: false,
      fixedEmail: true, poiLayer: 'p', announcement: 'Hello', attributes: { speedUnit: 'kmh', timezone: 'Asia/Kolkata' },
    };
    await api.same('PUT', '/server', { as: ADMIN, json: settings, normalize: disks });
    await api.same('GET', '/server');
    await api.same('GET', '/server', { as: USER });
    await api.same('GET', '/server', { as: ADMIN, normalize: disks });
    await api.same('PUT', '/server', { as: ADMIN, json: { ...settings, foo: 1 }, normalize: disks });
    await api.same('PUT', '/server', { as: ADMIN, json: '' });
    await api.same('PUT', '/server', { as: USER, json: settings });
    await api.same('PUT', '/server', { json: settings });
    // The time zone of the server decides the times in files.
    await api.same('PUT', '/server', { as: ADMIN, json: { id: 1 }, normalize: disks });

    await api.same('GET', '/server/geocode?latitude=1&longitude=2');
    await api.same('GET', '/server/gc', { as: ADMIN });
    await api.same('GET', '/server/gc', { as: USER });
    await api.same('GET', '/server/cache', { as: ADMIN, ignoreBody: true });
    await api.same('GET', '/server/cache', { as: USER });
    await api.same('POST', '/server/reboot', { as: USER, json: '' });
    await api.same('GET', '/health');
    // Fleet asks its own server for the protocols.
    await api.same('GET', '/protocols', { as: USER, ignoreBody: true });
    await api.same('GET', '/protocols', { ignoreBody: true });
    await api.same('GET', '/audit?from=2020-01-01T00:00:00Z&to=2020-01-02T00:00:00Z', { as: ADMIN });
    await api.same('GET', '/audit', { as: ADMIN });
  });

  test('statistics', async () => {
    await api.sql(`INSERT INTO tc_statistics (capturetime, activeusers, activedevices, requests, messagesreceived, messagesstored,
        attributes, mailsent, smssent, geocoderrequests, geolocationrequests, protocols)
      VALUES ('2024-01-01 00:00:00', 1, 2, 3, 4, 5, '{}', 6, 7, 8, 9, '{"osmand":2}'),
        ('2024-01-02 00:00:00', 1, 2, 3, 4, 5, '{}', 6, 7, 8, 9, NULL)`);
    for (const as of [ADMIN, USER]) {
      await api.same('GET', '/statistics?from=2023-12-31T00:00:00Z&to=2024-01-03T00:00:00Z', { as });
      await api.same('GET', '/statistics?from=2024-01-01T12:00:00Z&to=2024-01-03T00:00:00Z', { as });
      await api.same('GET', '/statistics', { as });
      await api.same('GET', '/statistics/devices', { as });
      await api.same('GET', '/statistics/devices?from=2023-12-31T00:00:00Z&to=2024-01-03T00:00:00Z', { as });
    }
  });

  test('sharing', async () => {
    const share = (method: string, path: string, form?: Record<string, string>, as = USER) =>
      api.same(method, `/share/${path}`, { as, form });
    await share('GET', `device?deviceId=${car}`);
    await share('POST', 'device', { deviceId: String(car), expiration: '2050-01-01T00:00:00Z' });
    await share('POST', 'device', { deviceId: String(car), expiration: '2050-01-01T00:00:00Z' });
    await share('GET', `device?deviceId=${car}`);
    await share('POST', 'device', { deviceId: String(car), expiration: '2050-01-01T00:00:00Z' }, MANAGER);
    await share('POST', 'device', { deviceId: '999' });
    await share('POST', 'device', {});
    await api.same('GET', '/users', { as: ADMIN });
    await share('POST', 'group', { groupId: String(group), expiration: '2050-01-01T00:00:00Z' });
    await share('GET', `group?groupId=${group}`);
    await share('DELETE', `group/${group}`);
    await share('DELETE', `group/${group}`);
    await share('DELETE', `device/${car}`);
    await share('GET', `device?deviceId=${car}`);
    await share('GET', `device?deviceId=${car}`, undefined, '');
    await api.same('PUT', '/server', { as: ADMIN, json: { id: 1, attributes: { 'web.disableShare': true } } });
    await share('POST', 'device', { deviceId: String(car), expiration: '2050-01-01T00:00:00Z' });
    await api.same('PUT', '/server', { as: ADMIN, json: { id: 1 } });
  });

  test('unsubscribe', async () => {
    await api.same('GET', '/unsubscribe');
    await api.same('GET', '/unsubscribe?token=x');
    await api.same('DELETE', '/unsubscribe/1?token=x');
    await api.same('DELETE', '/unsubscribe/1');
  });

  test('sign-in for other applications', async () => {
    const authorize = (query: string, as = USER) => api.same('GET', `/oidc/authorize?${query}`, { as });
    const cb = encodeURIComponent('https://app.example/cb');
    await authorize('');
    await authorize(`client_id=app&redirect_uri=${cb}`, ADMIN);
    await authorize('client_id=app&redirect_uri=https://evil.example');
    await authorize(`client_id=other&redirect_uri=${cb}`);
    await api.same('GET', '/oidc/userinfo', { as: USER });
    await api.same('GET', '/oidc/userinfo');
    await api.same('GET', '/oidc/jwks', { ignoreBody: true });
    await api.same('POST', '/oidc/token', { form: { grant_type: 'authorization_code', code: 'x' } });
    await api.same('POST', '/oidc/token', { form: {} });

    const code = ({ headers }: Answer) => new URL(headers.get('Location')!).searchParams.get('code')!;
    const query = `client_id=app&redirect_uri=${cb}&state=a%20b&nonce=n&scope=openid&response_type=code`;
    const { stock, fleet } = await authorize(query);
    const hide = (answer: Answer) => answer.headers.get('Location')!.replace(code(answer), '');
    expect(hide(fleet)).toBe(hide(stock));

    const exchange = async (send: (request: Request) => Promise<Response>, own: string, secret: string) => {
      const response = await send(new Request(`${process.env.TRACCAR_URL}/api/oidc/token`, {
        method: 'POST',
        body: new URLSearchParams({
          grant_type: 'authorization_code', code: own, redirect_uri: 'https://app.example/cb', client_id: 'app', client_secret: secret,
        }),
      }));
      const text = await response.text();
      if (response.status !== 200) return { status: response.status };
      const { access_token: _, id_token: idToken, expires_in: expiresIn, ...rest } = JSON.parse(text);
      const [header, claims] = (idToken as string).split('.').slice(0, 2)
        .map((part) => JSON.parse(Buffer.from(part, 'base64url').toString()));
      const { iat, exp, ...known } = claims;
      return {
        status: 200, rest, order: Object.keys(JSON.parse(text)), algorithm: header.alg, headerKeys: Object.keys(header).sort(),
        claims: known, days: Math.round((exp - iat) / 86_400), expires: Math.round(expiresIn / 86_400),
      };
    };
    const app = (request: Request) => Promise.resolve(api.fleet.fetch(request));
    expect(await exchange(app, code(fleet), 'secret')).toEqual(await exchange(fetch, code(stock), 'secret'));
    // A code works once.
    expect(await exchange(app, code(fleet), 'secret')).toEqual(await exchange(fetch, code(stock), 'secret'));
    const again = await authorize(query);
    expect(await exchange(app, code(again.fleet), 'wrong')).toEqual(await exchange(fetch, code(again.stock), 'wrong'));
  });

  test('media and streams need access', async () => {
    // With access the answer comes from the Fleet server, see server.test.ts.
    for (const as of [MANAGER, undefined]) {
      await api.same('GET', '/stream/1/1/live.m3u8', { as, ignoreBody: true });
    }
  });

  test('device images', async () => {
    const upload = (as: string, type: string, id = car, kind = 'image') =>
      api.same('POST', `/devices/${id}/${kind}`, { as, body: 'x', type, ignoreBody: true });
    await upload(MANAGER, 'image/png');
    await upload(USER, 'text/plain');
    await upload(USER, 'image/png', 999);
  });
});
