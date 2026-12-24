import { afterAll, beforeAll, describe, expect, test } from 'bun:test';
import { cookieOf, databaseAvailable, startApi, type TestApi } from './support';

const OWNER = 'owner@one.example:one';
const OTHER = 'owner@two.example:two';

interface Item { id: number }

describe.skipIf(!databaseAvailable)('tenants', () => {
  let api: TestApi;
  let device: number;

  const register = (as: string) => {
    const [email, password] = as.split(':') as [string, string];
    return api.json<Item & { administrator: boolean }>('POST', '/users', { json: { name: email, email, password } });
  };

  beforeAll(async () => {
    api = await startApi();
  });
  afterAll(() => api?.stop());

  test('everyone who registers gets a tenant of their own', async () => {
    expect(await api.json('GET', '/server')).toMatchObject({ newServer: true, registration: true });
    expect((await register(OWNER)).administrator).toBe(true);
    expect((await register(OTHER)).administrator).toBe(true);
    expect(await api.json('GET', '/fleet/account', { as: OWNER })).toMatchObject({ platformAdmin: true, tenant: { id: 1 } });
    expect(await api.json('GET', '/fleet/account', { as: OTHER })).toMatchObject({ platformAdmin: false, tenant: { id: 2 } });
  });

  test('a visitor cannot choose their role or limits', async () => {
    const response = await api.request('POST', '/users', {
      json: { name: 'x', email: 'x@x.example', password: 'x', deviceLimit: 5 },
    });
    expect(response.status).toBe(400);
  });

  test('an administrator sees and changes only their own tenant', async () => {
    device = (await api.json<Item>('POST', '/devices', { as: OWNER, json: { name: 'Car', uniqueId: 'car' } })).id;
    const group = (await api.json<Item>('POST', '/groups', { as: OWNER, json: { name: 'Cars' } })).id;
    expect(await api.json<Item[]>('GET', '/devices?all=true', { as: OTHER })).toEqual([]);
    expect(await api.json<Item[]>('GET', '/users', { as: OTHER })).toHaveLength(1);
    expect((await api.request('GET', `/devices/${device}`, { as: OTHER })).status).toBe(404);
    expect((await api.request('GET', '/users/1', { as: OTHER })).status).toBe(404);
    expect((await api.request('GET', '/session/1', { as: OTHER })).status).toBe(400);

    await api.request('PUT', `/devices/${device}`, { as: OTHER, json: { id: device, name: 'Stolen', uniqueId: 'car' } });
    await api.request('DELETE', `/devices/${device}`, { as: OTHER });
    expect(await api.json<object[]>('GET', '/devices', { as: OWNER })).toMatchObject([{ id: device, name: 'Car' }]);

    for (const json of [{ userId: 2, deviceId: device }, { userId: 1, deviceId: device }, { userId: 2, groupId: group }]) {
      expect((await api.request('POST', '/permissions', { as: OTHER, json })).status).toBe(400);
    }
    const foreignGroup = { name: 'Mine', uniqueId: 'mine', groupId: group };
    expect((await api.request('POST', '/devices', { as: OTHER, json: foreignGroup })).status).toBe(400);
  });

  test('server settings belong to a tenant', async () => {
    await api.json('PUT', '/server', { as: OTHER, json: { id: 2, map: 'two' } });
    await api.request('PUT', '/server', { as: OTHER, json: { id: 1, map: 'two' } });
    expect((await api.json('GET', '/server', { as: OTHER })).map).toBe('two');
    expect((await api.json('GET', '/server', { as: OWNER })).map).toBeNull();
  });

  test('positions and events stay inside the tenant', async () => {
    await api.pool.query(`INSERT INTO tc_positions
        (tenantid, deviceid, servertime, devicetime, fixtime, valid, latitude, longitude, altitude, speed, course)
      VALUES (1, $1, now(), now(), now(), true, 1, 2, 0, 0, 0)`, [device]);
    await api.pool.query(`INSERT INTO tc_events (tenantid, type, eventtime, deviceid) VALUES (1, 'alarm', now(), $1)`, [device]);
    const { rows: [position] } = await api.pool.query<{ id: string }>('SELECT id FROM tc_positions');
    expect(await api.json<Item[]>('GET', `/positions?id=${position!.id}`, { as: OWNER })).toHaveLength(1);
    expect((await api.request('GET', `/positions?id=${position!.id}`, { as: OTHER })).status).not.toBe(200);
    expect((await api.request('GET', '/events/1', { as: OWNER })).status).toBe(200);
    expect((await api.request('GET', '/events/1', { as: OTHER })).status).toBe(404);
  });

  test('only platform administrators manage tenants', async () => {
    expect((await api.request('GET', '/fleet/tenants', { as: OTHER })).status).toBe(400);
    expect((await api.request('GET', '/fleet/tenants')).status).toBe(401);
    const tenants = await api.json<Item[]>('GET', '/fleet/tenants', { as: OWNER });
    expect(tenants).toMatchObject([{ id: 1, users: 1, devices: 1 }, { id: 2, users: 1, devices: 0 }]);

    const added = await api.json<Item>('POST', '/fleet/tenants', {
      as: OWNER, json: { name: 'Three', email: 'Boss@three.example', password: 'three' },
    });
    expect(added).toMatchObject({ name: 'Three', users: 1, devices: 0, disabled: false });
    expect(await api.json('GET', '/session', { as: 'nobody:x' }).catch(() => 'refused')).toBe('refused');
    expect(await api.json('GET', '/fleet/account', { as: 'boss@three.example:three' }))
      .toMatchObject({ tenant: { id: added.id, name: 'Three' } });

    const path = `/fleet/tenants/${added.id}`;
    expect(await api.json('PUT', path, { as: OWNER, json: { disabled: true } })).toMatchObject({ disabled: true, name: 'Three' });
    expect((await api.request('GET', '/devices', { as: 'boss@three.example:three' })).status).toBe(401);
    expect((await api.request('DELETE', path, { as: OTHER })).status).toBe(400);
    expect((await api.request('DELETE', path, { as: OWNER })).status).toBe(204);
    expect((await api.request('GET', path, { as: OWNER })).status).toBe(404);
    expect((await api.request('DELETE', '/fleet/tenants/1', { as: OWNER })).status).toBe(400);
    expect((await api.request('PUT', '/fleet/tenants/1', { as: OWNER, json: { disabled: true } })).status).toBe(400);
  });

  test('nobody can make themselves a platform administrator', async () => {
    const response = await api.request('PUT', '/users/2', {
      as: OTHER, json: { id: 2, name: 'x', email: 'owner@two.example', administrator: true, platformAdmin: true },
    });
    expect(response.status).toBe(400);
    expect((await api.request('GET', '/fleet/tenants', { as: OTHER })).status).toBe(400);
  });

  test('administrators of the first tenant cannot take over a platform administrator', async () => {
    const as = 'helper@one.example:helper';
    const helper = await api.json<Item>('POST', '/users', {
      as: OWNER, json: { name: 'Helper', email: 'helper@one.example', password: 'helper', administrator: true },
    });
    const owner = await api.json('GET', '/users/1', { as });
    expect((await api.request('GET', '/session/1', { as })).status).toBe(400);
    expect((await api.request('PUT', '/users/1', { as, json: { ...owner, password: 'mine' } })).status).toBe(400);
    expect((await api.request('DELETE', '/users/1', { as })).status).toBe(400);
    expect((await api.request('PUT', '/users/1', { as: OWNER, json: owner })).status).toBe(200);
    expect((await api.request('GET', `/session/${helper.id}`, { as: OWNER })).status).toBe(200);
    expect((await api.request('DELETE', `/users/${helper.id}`, { as: OWNER })).status).toBe(204);
  });

  test('sign-up can be closed', async () => {
    const closed = api.variant({ FLEET_SIGNUP: 'false' });
    expect(await closed.json('GET', '/server')).toMatchObject({ registration: false });
    expect((await closed.request('POST', '/users', { json: { name: 'x', email: 'late@x.example', password: 'x' } })).status).toBe(400);
  });

  test('uploaded files belong to a tenant and are served without running', async () => {
    const upload = (as: string, body: string) =>
      api.request('POST', '/server/file/logo.svg', { as, body, headers: { 'Content-Type': 'image/svg+xml' } });
    expect((await upload(OWNER, '<svg/>')).status).toBe(200);
    expect((await upload(OTHER, '<svg id="2"/>')).status).toBe(200);
    expect(await api.json<string[]>('GET', '/server/file', { as: OWNER })).toEqual(['logo.svg']);
    const file = await api.request('GET', '/fleet/files/logo.svg');
    expect(await file.text()).toBe('<svg/>');
    expect(file.headers.get('Content-Security-Policy')).toBe('sandbox');
    // The address is the same for every tenant, so a shared cache would mix them up.
    expect(file.headers.get('Cache-Control')).toStartWith('private');
    expect((await api.request('DELETE', '/server/file/logo.svg', { as: OWNER })).status).toBe(204);
    expect((await api.request('GET', '/fleet/files/logo.svg')).status).toBe(404);
  });

  test('the sign-in page learns which methods an address has', async () => {
    const lookup = (email: string) => api.json('POST', '/fleet/lookup', { json: { email } });
    expect(await lookup('OWNER@one.example')).toEqual({ exists: true, methods: ['password'] });
    expect(await lookup('nobody@one.example')).toEqual({ exists: false, methods: [] });
    expect((await api.request('POST', '/fleet/lookup', { json: {} })).status).toBe(400);
    expect(await api.json('GET', '/fleet/info')).toEqual({ mode: 'saas', signup: true, methods: ['password'] });
  });

  test('lookups are limited per address', async () => {
    const statuses: number[] = [];
    for (let count = 0; count < 11; count += 1) {
      statuses.push((await api.request('POST', '/fleet/lookup', { json: { email: 'often@x.example' } })).status);
    }
    expect(statuses.slice(0, 10).every((status) => status === 200)).toBe(true);
    const refused = await api.request('POST', '/fleet/lookup', { json: { email: 'often@x.example' } });
    expect(refused.status).toBe(429);
    expect(Number(refused.headers.get('Retry-After'))).toBeGreaterThan(0);
  });

  test('sessions are stored hashed and stay inside their tenant', async () => {
    const response = await api.request('POST', '/session', { form: { email: 'owner@two.example', password: 'two' } });
    const Cookie = cookieOf(response, 'JSESSIONID');
    expect(response.headers.get('Set-Cookie')).toContain('Secure');
    expect(await api.json<Item[]>('GET', '/devices', { headers: { Cookie } })).toEqual([]);
    const { rows } = await api.pool.query<{ idhash: string }>('SELECT idhash FROM fleet_sessions');
    expect(rows.some(({ idhash }) => Cookie.includes(idhash))).toBe(false);
  });
});
