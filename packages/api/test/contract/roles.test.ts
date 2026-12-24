import { afterAll, beforeAll, describe, test } from 'bun:test';
import { Contract, contractEnabled, idOf, Jar, sortTexts } from './harness';

const ADMIN = 'admin@fleet.test:admin';
const ROLES = {
  manager: { userLimit: 2, deviceLimit: -1 },
  user: { deviceLimit: -1 },
  readonly: { deviceLimit: -1, readonly: true },
  deviceReadonly: { deviceLimit: -1, deviceReadonly: true },
  noDevices: { deviceLimit: 0 },
  twoDevices: { deviceLimit: 2 },
  limitCommands: { deviceLimit: -1, limitCommands: true },
  disableReports: { deviceLimit: -1, disableReports: true },
  fixedEmail: { deviceLimit: -1, fixedEmail: true },
  disabled: { deviceLimit: -1, disabled: true },
  expired: { deviceLimit: -1, expirationTime: '2020-01-01T00:00:00Z' },
  expiring: { deviceLimit: -1, userLimit: 5, expirationTime: '2050-01-01T00:00:00Z' },
} as const;
type Role = keyof typeof ROLES;

const login = (role: string) => `${role.toLowerCase()}@fleet.test:${role}`;

describe.skipIf(!contractEnabled)('roles', () => {
  let api: Contract;
  const ids = {} as Record<Role, number>;

  beforeAll(async () => {
    api = await Contract.start();
    await api.same('POST', '/users', { json: { name: 'Admin', email: 'admin@fleet.test', password: 'admin' } });
    for (const [role, limits] of Object.entries(ROLES)) {
      ids[role as Role] = idOf(await api.same('POST', '/users', {
        as: ADMIN, json: { name: role, email: `${role}@fleet.test`, password: role, ...limits },
      }));
    }
  }, 60_000);

  afterAll(() => api?.stop());

  test('every role adds and changes the main objects', async () => {
    for (const role of Object.keys(ROLES)) {
      const as = login(role);
      for (const [path, json] of [
        ['devices', { name: role, uniqueId: role }],
        ['devices', { name: `${role} 2`, uniqueId: `${role}-2` }],
        ['devices', { name: `${role} 3`, uniqueId: `${role}-3` }],
        ['groups', { name: role }],
        ['geofences', { name: role, area: 'CIRCLE (0 0, 5)' }],
        ['commands', { type: 'custom', description: role }],
        ['notifications', { type: 'alarm', notificators: 'web' }],
        ['attributes/computed', { description: role, attribute: 'a', expression: '1', type: 'number' }],
      ] as const) {
        const { fleet } = await api.same('POST', `/${path}`, { as, json });
        if (fleet.status !== 200) continue;
        const { id } = JSON.parse(fleet.text) as { id: number };
        await api.same('PUT', `/${path}/${id}`, { as, json: { ...json, id, attributes: { x: 1 } } });
        await api.same('GET', `/${path}`, { as });
      }
      for (const path of [
        '/users', '/server', '/session', '/statistics?from=2024-01-01T00:00:00Z&to=2024-01-02T00:00:00Z', '/audit',
        '/permissions?userId=1&deviceId=0', '/server/timezones', '/server/gc', '/protocols', '/devices?all=true',
        '/users?userId=1', `/users/${ids.manager}`, '/users/1', '/positions', '/server/file', '/oidc/userinfo',
      ]) {
        await api.same('GET', path, {
          as, normalize: (text) => (path === '/server' ? text.replace(/"storageSpace":\[[^\]]*\]/, '')
            : path === '/server/timezones' ? sortTexts(text) : text),
          // The API has no files of its own, and stock Traccar has no protocols that Fleet does not get from its server.
          ignoreBody: path === '/server/file' || path === '/protocols',
        });
      }
      await api.same('PUT', '/server', { as, json: { id: 1, registration: false } });
    }
  }, 120_000);

  test('restrictions of the server apply to everyone but administrators', async () => {
    for (const flag of ['readonly', 'deviceReadonly', 'limitCommands', 'disableReports']) {
      await api.same('PUT', '/server', { as: ADMIN, json: { id: 1, [flag]: true } });
      for (const as of [login('user'), ADMIN]) {
        const suffix = `${flag}-${as === ADMIN}`;
        await api.same('POST', '/devices', { as, json: { name: suffix, uniqueId: suffix } });
        await api.same('POST', '/groups', { as, json: { name: suffix } });
        await api.same('POST', '/commands', { as, json: { type: 'custom', description: suffix } });
        await api.same('GET', '/positions?deviceId=5&from=2024-01-01T00:00:00Z&to=2024-01-02T00:00:00Z', { as });
      }
    }
    await api.same('PUT', '/server', { as: ADMIN, json: { id: 1 } });
  }, 30_000);

  test('users change themselves within limits', async () => {
    for (const role of ['user', 'manager', 'readonly', 'fixedEmail', 'expiring'] as const) {
      const as = login(role);
      const id = ids[role];
      const { fleet } = await api.same('GET', `/users/${id}`, { as });
      const user = JSON.parse(fleet.text) as Record<string, unknown>;
      for (const change of [
        {}, { name: 'New name' }, { attributes: { termsAccepted: true, notificationTokens: 'abc' } },
        { attributes: { speedUnit: 'kmh' } }, { administrator: true }, { deviceLimit: 5 }, { userLimit: 5 },
        { login: 'x' }, { readonly: !user.readonly }, { disabled: true }, { limitCommands: true }, { fixedEmail: !user.fixedEmail },
        { expirationTime: null }, { expirationTime: '2030-01-01T00:00:00Z' }, { expirationTime: '2060-01-01T00:00:00Z' },
        { email: `${role}@fleet.test` }, { email: 'admin@fleet.test' }, { password: role },
      ]) {
        await api.same('PUT', `/users/${id}`, { as, json: { ...user, ...change } });
      }
      await api.same('GET', `/users/${id}`, { as: ADMIN });
      await api.same('PUT', `/users/${id}`, { as: ADMIN, json: user });
    }
    await api.same('PUT', '/users/999', { as: ADMIN, json: { id: 999, name: 'x', email: 'x' } });
    await api.same('GET', '/users/999', { as: ADMIN });
  }, 60_000);

  test('managers look after their own users', async () => {
    const as = login('manager');
    const add = (name: string, more = {}) =>
      api.same('POST', '/users', { as, json: { name, email: `${name}@fleet.test`, password: name, ...more } });
    const first = idOf(await add('m1'));
    await add('m2', { readonly: true, disabled: true, deviceLimit: 0 });
    await add('m3', { administrator: true });
    await add('m4', { deviceLimit: 3 });
    await add('m5');
    await api.same('GET', '/users', { as });
    await api.same('GET', `/users?userId=${ids.manager}`, { as });
    await api.same('GET', '/users?keyword=M1', { as });
    await api.same('GET', '/users?limit=1&offset=1&excludeAttributes=true', { as: ADMIN });
    await api.same('GET', '/users?deviceId=1', { as: ADMIN });
    await api.same('GET', '/users?deviceId=1', { as });
    await api.same('GET', '/users?deviceId=1', { as: login('user') });
    await api.same('GET', `/users/${first}`, { as });
    await api.same('PUT', `/users/${first}`, { as, json: { id: first, name: 'm1', email: 'm1@fleet.test', readonly: true } });
    await api.same('PUT', `/users/${ids.user}`, { as, json: { id: ids.user, name: 'x', email: 'user@fleet.test' } });
    await api.same('GET', `/devices?userId=${first}`, { as });
    await api.same('GET', `/session/${first}`, { as });
    await api.same('GET', `/session/${ids.user}`, { as });
    await api.same('DELETE', `/users/${ids.user}`, { as });
    await api.same('DELETE', `/users/${first}`, { as });
    // An expiring manager cannot hand out more time than they have.
    const expiring = login('expiring');
    await api.same('POST', '/users', { as: expiring, json: { name: 'e1', email: 'e1@fleet.test' } });
    await api.same('POST', '/users', {
      as: expiring, json: { name: 'e2', email: 'e2@fleet.test', expirationTime: '2040-01-01T00:00:00Z' },
    });
  }, 30_000);

  test('visitors register only when it is open', async () => {
    const visitor = { name: 'v', email: 'visitor@fleet.test', password: 'v' };
    await api.same('POST', '/users', { json: visitor });
    await api.same('POST', '/users', { as: login('user'), json: visitor });
    await api.same('PUT', '/server', { as: ADMIN, json: { id: 1, registration: true, attributes: { totpForce: true } } });
    await api.same('POST', '/users', { json: visitor });
    await api.same('PUT', '/server', { as: ADMIN, json: { id: 1, registration: true } });
    await api.same('POST', '/users', { json: { ...visitor, administrator: true } });
    await api.same('POST', '/users', { json: { ...visitor, readonly: true } });
    await api.same('POST', '/users', { json: { ...visitor, email: undefined } });
    await api.same('POST', '/users', { json: visitor });
    await api.same('POST', '/users', { json: visitor });
    await api.same('GET', '/session', { as: 'visitor@fleet.test:v' });
    await api.same('GET', '/devices', { as: 'visitor@fleet.test:v' });
    await api.same('PUT', '/server', { as: ADMIN, json: { id: 1 } });
  });

  test('links between objects', async () => {
    const as = login('user');
    const { fleet } = await api.same('GET', '/devices', { as });
    const device = (JSON.parse(fleet.text) as { id: number }[])[0]!.id;
    const other = idOf(await api.same('POST', '/devices', { as: ADMIN, json: { name: 'other', uniqueId: 'other' } }));
    const group = idOf(await api.same('POST', '/groups', { as: ADMIN, json: { name: 'linked' } }));
    const zone = idOf(await api.same('POST', '/geofences', { as: ADMIN, json: { name: 'linked', area: 'x' } }));

    const link = (method: string, json: unknown, user = ADMIN) => api.same(method, '/permissions', { as: user, json });
    await link('POST', { userId: ids.user, deviceId: other }, as);
    await link('POST', { userId: ids.user, geofenceId: zone }, as);
    await link('POST', { userId: ids.user, geofenceId: zone });
    await link('POST', { userId: ids.user, geofenceId: zone });
    await link('POST', { groupId: group, geofenceId: zone });
    await link('POST', { deviceId: device, geofenceId: zone }, as);
    await link('POST', { deviceId: device, geofenceId: zone }, login('readonly'));
    for (const query of [
      `userId=${ids.user}&geofenceId=${zone}`, `userId=${ids.user}&geofenceId=0`, `userId=0&geofenceId=${zone}`,
      'userId=0&managedUserId=0', 'userId=1', '', 'a=1&b=2', 'fooId=1&barId=2', 'userId=x&deviceId=1', 'deviceId=1&userId=1',
    ]) {
      await api.same('GET', `/permissions?${query}`, { as: ADMIN });
    }
    await api.same('GET', `/geofences?deviceId=${device}`, { as });
    await api.same('GET', `/geofences?groupId=${group}`, { as: ADMIN });
    await api.same('GET', `/geofences?groupId=${group}`, { as });

    // Devices of a linked group become visible, also through a parent group.
    await api.same('PUT', `/devices/${other}`, { as: ADMIN, json: { id: other, name: 'other', uniqueId: 'other', groupId: group } });
    const parent = idOf(await api.same('POST', '/groups', { as: ADMIN, json: { name: 'parent' } }));
    await api.same('PUT', `/groups/${group}`, { as: ADMIN, json: { id: group, name: 'linked', groupId: parent } });
    await api.same('GET', '/devices', { as });
    await link('POST', { userId: ids.user, groupId: parent });
    await api.same('GET', '/devices', { as });
    await api.same('GET', '/groups', { as });
    await api.same('GET', `/devices?userId=${ids.user}`, { as: ADMIN });
    await api.same('GET', `/devices?uniqueId=other&id=${device}&id=999`, { as });
    await api.same('GET', `/devices/${other}`, { as });

    await link('POST', { deviceId: device, linkedDeviceId: other });
    await link('POST', { deviceId: other, linkedDeviceId: device });
    await link('POST', { deviceId: device, linkedDeviceId: device });
    await api.same('GET', `/devices?deviceId=${device}`, { as });

    for (const json of [
      {}, { userId: 1 }, { userId: 1, fooId: 1 }, { deviceId: 1, userId: 1 }, { userId: 999, deviceId: 1 },
      { userId: 1, deviceId: 999 }, { userId: null, deviceId: 1 }, { userId: 'x', deviceId: 1 }, { userId: '1', deviceId: device },
      { userId: 1, deviceId: 1, groupId: 1 }, [], { USERID: 1, groupid: group },
      5, 'x', [5], { userId: {}, deviceId: 1 }, { userId: true, deviceId: 1 }, { userId: '', deviceId: 1 },
    ]) {
      await link('POST', JSON.stringify(json));
    }
    for (const json of [
      '', {}, 5, '"x"', [5], [[1]], [null], [{}], [{ userId: 'x', deviceId: 1 }], [{ userId: 1 }], [{ userId: [], deviceId: 1 }],
    ]) {
      await api.same('POST', '/permissions/bulk', { as: ADMIN, json });
      await api.same('DELETE', '/permissions/bulk', { as: ADMIN, json });
    }
    await api.same('POST', '/permissions/bulk', {
      as: ADMIN, json: [{ userId: ids.manager, deviceId: device }, { userId: ids.manager, deviceId: other }],
    });
    await api.same('POST', '/permissions/bulk', {
      as: ADMIN, json: [{ userId: ids.manager, deviceId: device }, { userId: ids.manager, groupId: group }],
    });
    await api.same('POST', '/permissions/bulk', { as: ADMIN, json: [] });
    await api.same('DELETE', '/permissions/bulk', {
      as: ADMIN, json: [{ userId: ids.manager, deviceId: device }, { userId: ids.manager, deviceId: other }],
    });
    await link('DELETE', { userId: ids.user, geofenceId: zone });
    await link('DELETE', { userId: ids.user, geofenceId: zone });
    await api.same('GET', '/geofences', { as });
    await api.same('GET', `/permissions?userId=${ids.manager}&deviceId=0`, { as: ADMIN });
  }, 60_000);

  test('references need access to the other object', async () => {
    const as = login('user');
    const group = idOf(await api.same('POST', '/groups', { as: ADMIN, json: { name: 'foreign' } }));
    const command = idOf(await api.same('POST', '/commands', { as: ADMIN, json: { type: 'custom', description: 'f' } }));
    await api.same('POST', '/devices', { as, json: { name: 'r', uniqueId: 'r', groupId: group } });
    await api.same('POST', '/geofences', { as, json: { name: 'r', area: 'x', calendarId: 5 } });
    await api.same('POST', '/notifications', { as, json: { type: 'alarm', commandId: command } });
    await api.same('POST', '/groups', { as, json: { name: 'r', groupId: group } });
  });

  test('audit log', async () => {
    await api.same('GET', '/audit?from=2020-01-01T00:00:00Z&to=2090-01-01T00:00:00Z', {
      as: ADMIN,
      // Addresses differ, and so do the numbers of entries that failed requests used up.
      normalize: (text) => text.replace(/"address":"[^"]*"/g, '"address":""').replace(/"id":\d+,"attributes"/g, '"attributes"'),
    });
  });

  test('a deleted user is signed out', async () => {
    const jar = new Jar();
    await api.same('POST', '/session', { jar, form: { email: 'nodevices@fleet.test', password: 'noDevices' } });
    await api.same('GET', '/devices', { jar });
    await api.same('DELETE', `/users/${ids.noDevices}`, { jar });
    await api.same('GET', '/devices', { jar });
    await api.same('GET', '/session', { jar });
    await api.same('GET', '/devices', { as: login('noDevices') });
  });
});
