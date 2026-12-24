import { afterAll, beforeAll, describe, expect, test } from 'bun:test';
import { totpCode } from '../../src/auth/totp';
import { Contract, contractEnabled, idOf, Jar } from './harness';

const ADMIN = 'admin@fleet.test:admin';
const USER = 'user@fleet.test:user';

describe.skipIf(!contractEnabled)('sessions', () => {
  let api: Contract;
  let user: number;

  beforeAll(async () => {
    api = await Contract.start();
    await api.same('POST', '/users', { json: { name: 'Admin', email: 'admin@fleet.test', password: 'admin' } });
    user = idOf(await api.same('POST', '/users', {
      as: ADMIN, json: { name: 'User', email: 'user@fleet.test', login: 'driver', password: 'user', deviceLimit: -1 },
    }));
  }, 30_000);

  afterAll(() => api?.stop());

  test('signing in, using the cookie and signing out', async () => {
    const jar = new Jar();
    await api.same('GET', '/session', { jar });
    await api.same('POST', '/session', { jar, form: { email: 'USER@fleet.test ', password: 'user' } });
    await api.same('GET', '/session', { jar });
    await api.same('GET', '/devices', { jar });
    await api.same('POST', '/devices', { jar, json: { name: 'c', uniqueId: 'c' } });
    await api.same('DELETE', '/session', { jar });
    await api.same('GET', '/session', { jar });
    await api.same('GET', '/devices', { jar });
    await api.same('DELETE', '/session', { jar });
  });

  test('sign-ins that fail', async () => {
    for (const form of [
      { email: 'user@fleet.test', password: 'wrong' }, { email: 'nobody@fleet.test', password: 'user' }, { email: 'user@fleet.test' },
      { password: 'user' }, {}, { email: 'driver', password: 'user' }, { email: '', password: '' },
      { email: 'user@fleet.test', password: 'user', code: '1' }, { email: 'user@fleet.test', password: 'user', code: 'x' },
    ] as Record<string, string>[]) {
      await api.same('POST', '/session', { form });
    }
    await api.same('POST', '/session', { json: { email: 'user@fleet.test', password: 'user' } });
    await api.same('POST', '/session');
  });

  test('authorization headers', async () => {
    const basic = (text: string) => `Basic ${Buffer.from(text).toString('base64')}`;
    for (const value of [
      basic('user@fleet.test:user'), basic('driver:user'), basic('user@fleet.test:wrong'), basic('user@fleet.test'), basic(':'),
      'Basic', 'Basic !!!', 'Bearer', 'Bearer x', 'Bearer abc.def', 'bearer x', 'Digest x', 'x', `basic ${basic(USER).slice(6)}`,
    ]) {
      await api.same('GET', '/devices', { headers: { Authorization: value } });
      await api.same('GET', '/session', { headers: { Authorization: value } });
    }
    await api.same('GET', '/devices', { headers: { 'X-Requested-With': 'XMLHttpRequest' } });
    await api.same('GET', '/devices', { as: 'user@fleet.test:no', headers: { 'X-Requested-With': 'XMLHttpRequest' } });
    await api.same('GET', '/devices', { headers: { Cookie: 'JSESSIONID=unknown' } });
  });

  test('cookies work only from their own origin', async () => {
    for (const origin of [null, 'http://localhost:18082', 'https://elsewhere.example']) {
      const jar = new Jar();
      const headers = (value: string | null): Record<string, string> => (value === null ? {} : { Origin: value });
      await api.same('POST', '/session', {
        jar, form: { email: 'user@fleet.test', password: 'user' }, headers: headers(origin),
      });
      for (const other of [null, 'http://localhost:18082', 'http://localhost:3000', 'https://elsewhere.example', 'null']) {
        await api.same('GET', '/devices', { jar, headers: { ...headers(other), Host: 'localhost:18082' } });
        await api.same('GET', '/session', { jar, headers: { ...headers(other), Host: 'localhost:18082' } });
      }
    }
  }, 30_000);

  test('preflight and unknown paths', async () => {
    for (const path of ['/session', '/devices', '/nothing']) {
      await api.same('OPTIONS', path, {
        headers: { Origin: 'http://localhost:3000', 'Access-Control-Request-Method': 'POST' }, ignoreBody: true,
      });
    }
    for (const path of ['/nothing', '/devices/1/nothing', '/session/a/b']) {
      await api.same('GET', path, { as: USER, ignoreBody: true });
    }
    await api.same('PATCH', '/devices', { as: USER, ignoreBody: true });
    await api.same('POST', '/devices/1', { as: USER, ignoreBody: true });
    await api.same('HEAD', '/devices', { as: USER });
    await api.same('GET', '/devices', { as: USER, headers: { Accept: 'image/png' }, ignoreBody: true });
  });

  test('tokens', async () => {
    const issue = async (form: Record<string, string>, as = USER) => {
      const { stock, fleet } = await api.same('POST', '/session/token', { as, form });
      return { stock: stock.text, fleet: fleet.text };
    };
    const token = await issue({});
    const limited = await issue({ expiration: '2050-01-01T00:00:00Z' });
    const spent = await issue({ expiration: '2020-01-01T00:00:00Z' });
    await issue({ expiration: 'x' });

    // Each side signs with its own key, so the calls differ and only the answers are compared.
    const both = async (method: string, path: string, make: (own: string) => RequestInit, tokens = token) => {
      const answer = async (response: Response) => {
        const text = (await response.text()).replace(/\n\tat [\s\S]*/, '').trim();
        return { status: response.status, cookie: response.headers.has('Set-Cookie'), text: normalize(text) };
      };
      const normalize = (text: string) => (/^[\w-]{40,}$/.test(text) ? '<token>' : text);
      const stock = await answer(await fetch(`${process.env.TRACCAR_URL}/api${path}`.replace('TOKEN', tokens.stock),
        { method, ...make(tokens.stock) }));
      const fleet = await answer(await api.fleet.request(`/api${path}`.replace('TOKEN', tokens.fleet),
        { method, ...make(tokens.fleet) }));
      if (stock.status === 200 && stock.text.startsWith('{')) {
        expect(JSON.parse(fleet.text).id).toBe(JSON.parse(stock.text).id);
        expect({ ...fleet, text: '' }).toEqual({ ...stock, text: '' });
      } else {
        expect(fleet).toEqual(stock);
      }
    };
    const bearer = (own: string) => ({ headers: { Authorization: `Bearer ${own}` } });
    for (const tokens of [token, limited, spent]) {
      await both('GET', '/devices', bearer, tokens);
      await both('GET', '/session', bearer, tokens);
      await both('GET', '/session?token=TOKEN', () => ({}), tokens);
      await both('GET', '/devices?token=TOKEN', () => ({}), tokens);
      await both('GET', '/devices', (own) => ({ headers: { Authorization: `Basic ${btoa(`${own}:`)}` } }), tokens);
    }
    await api.same('GET', '/session?token=x');
    await api.same('GET', '/session?token=');

    const form = (own: string) => ({
      headers: { ...bearer(own).headers, 'Content-Type': 'application/x-www-form-urlencoded' },
      body: new URLSearchParams({ token: own }),
    });
    await both('POST', '/session/token', form, limited);
    await both('POST', '/session/token/revoke', form);
    await both('GET', '/devices', bearer);
    await both('GET', '/session?token=TOKEN', () => ({}));
    await both('GET', '/devices', bearer, limited);
    await api.same('POST', '/session/token/revoke', { as: USER, form: { token: 'x' } });
    await api.same('POST', '/session/token/revoke', { as: USER, form: {} });
  }, 30_000);

  test('administrators look through the eyes of a user', async () => {
    const jar = new Jar();
    await api.same('POST', '/session', { jar, form: { email: 'admin@fleet.test', password: 'admin' } });
    // Not tested: an unknown id, where Traccar signs the administrator out before it fails.
    await api.same('GET', `/session/${user}`, { jar });
    await api.same('GET', '/session', { jar });
    await api.same('GET', '/users', { jar });
    await api.same('GET', '/session/1', { as: USER });
  });

  test('users that may not sign in', async () => {
    for (const limits of [{ disabled: true }, { expirationTime: '2020-01-01T00:00:00Z' }]) {
      const jar = new Jar();
      await api.same('POST', '/session', { jar, form: { email: 'user@fleet.test', password: 'user' } });
      const json = { id: user, name: 'User', email: 'user@fleet.test', login: 'driver', deviceLimit: -1 };
      await api.same('PUT', `/users/${user}`, { as: ADMIN, json: { ...json, ...limits } });
      await api.same('POST', '/session', { form: { email: 'user@fleet.test', password: 'user' } });
      await api.same('GET', '/devices', { as: USER });
      await api.same('GET', '/devices', { jar });
      await api.same('GET', '/session', { jar });
      await api.same('PUT', `/users/${user}`, { as: ADMIN, json });
      await api.same('GET', '/devices', { as: USER });
    }
  });

  test('one-time codes', async () => {
    await api.same('POST', '/users/totp', { as: USER });
    await api.same('PUT', '/server', { as: ADMIN, json: { id: 1, attributes: { totpEnable: true } } });
    const { fleet } = await api.same('POST', '/users/totp', { as: USER, normalize: () => 'key' });
    expect(fleet.text).toMatch(/^[A-Z2-7]{16,}$/);
    const totpKey = 'JBSWY3DPEHPK3PXP';
    await api.same('PUT', `/users/${user}`, {
      as: ADMIN, json: { id: user, name: 'User', email: 'user@fleet.test', login: 'driver', deviceLimit: -1, totpKey },
    });
    const sign = (more: Record<string, string>) =>
      api.same('POST', '/session', { form: { email: 'user@fleet.test', password: 'user', ...more } });
    await sign({});
    await sign({ code: '000000' });
    await sign({ code: String(totpCode(totpKey, Date.now())).padStart(6, '0') });
    await sign({ code: '1', password: 'wrong' });
    await api.same('GET', '/devices', { as: USER });
    await api.same('PUT', `/users/${user}`, {
      as: ADMIN, json: { id: user, name: 'User', email: 'user@fleet.test', login: 'driver', deviceLimit: -1 },
    });
    await api.same('GET', '/devices', { as: USER });
  });

  test('passwords', async () => {
    await api.same('POST', '/password/reset', { form: { email: 'nobody@fleet.test' } });
    await api.same('POST', '/password/reset', { form: {} });
    await api.same('POST', '/password/update', { form: { token: 'x', password: 'new' } });
    await api.same('POST', '/password/update', { form: { password: 'new' } });
    // A sign-in token is not a password token.
    const { fleet, stock } = await api.same('POST', '/session/token', { as: USER, form: {} });
    const update = (token: string) => ({ method: 'POST', body: new URLSearchParams({ token, password: 'new' }) });
    const answers = [
      await fetch(`${process.env.TRACCAR_URL}/api/password/update`, update(stock.text)),
      await api.fleet.request('/api/password/update', update(fleet.text)),
    ];
    expect(answers[1]!.status).toBe(answers[0]!.status);
  });

  test('sign-in through other servers is off', async () => {
    await api.same('GET', '/session/openid/auth');
    await api.same('GET', '/session/openid/callback');
    await api.same('GET', '/session/openid/callback?code=1&state=2');
  });
});
