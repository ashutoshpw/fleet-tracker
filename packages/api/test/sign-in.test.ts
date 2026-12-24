import { afterAll, beforeAll, describe, expect, test } from 'bun:test';
import { totpCode } from '../src/auth/totp';
import { cookieOf, databaseAvailable, startApi, stubServer, type TestApi } from './support';

const ADMIN = 'admin@fleet.test:admin';

describe.skipIf(!databaseAvailable)('sign-in through other services', () => {
  let api: TestApi;

  beforeAll(async () => {
    api = await startApi();
    await api.json('POST', '/users', { json: { name: 'Admin', email: 'admin@fleet.test', password: 'admin' } });
  });
  afterAll(() => api?.stop());

  describe('w3dev', () => {
    let person: Record<string, unknown> = { email: 'New@person.example', name: 'New Person' };
    const auth = stubServer((_, body) => {
      const { auth_code: code, client_id: client } = JSON.parse(body) as Record<string, string>;
      return code === 'good' && client === 'fleet-app' ? Response.json({ user: person }) : new Response(null, { status: 400 });
    });
    afterAll(() => auth.stop());
    const start = (more = {}) => api.variant({ W3DEV_AUTH_CLIENT_ID: 'fleet-app', W3DEV_AUTH_URL: auth.url, ...more });

    async function begin(app: ReturnType<typeof start>) {
      const response = await app.request('GET', '/fleet/w3dev/login');
      const target = new URL(response.headers.get('Location')!);
      const returnUrl = new URL(target.searchParams.get('returnUrl')!);
      return { target, returnUrl, Cookie: cookieOf(response, 'fleet_w3dev_state'), state: returnUrl.searchParams.get('state')! };
    }
    const finish = (app: ReturnType<typeof start>, query: Record<string, string>, Cookie: string) =>
      app.request('GET', `/fleet/w3dev/callback?${new URLSearchParams(query)}`, { headers: { Cookie } });

    test('a new person gets a tenant and a session', async () => {
      const app = start();
      const { target, returnUrl, Cookie, state } = await begin(app);
      expect(target.origin + target.pathname).toBe(`${auth.url}/login`);
      expect(target.searchParams.get('client_id')).toBe('fleet-app');
      expect(returnUrl.origin + returnUrl.pathname).toBe('https://fleet.example/api/fleet/w3dev/callback');

      const done = await finish(app, { state, auth_code: 'good', client_id: 'fleet-app' }, Cookie);
      expect(done.headers.get('Location')).toBe('https://fleet.example/');
      expect(auth.calls.at(-1)!.headers.get('Origin')).toBe('https://fleet.example');
      const session = { headers: { Cookie: cookieOf(done, 'JSESSIONID') } };
      expect(await app.json('GET', '/session', session)).toMatchObject({
        email: 'new@person.example', name: 'New Person', administrator: true, fixedEmail: true,
      });
      expect(await app.json('GET', '/fleet/account', session)).toMatchObject({ platformAdmin: false, tenant: { id: 2 } });

      const second = await begin(app);
      await finish(app, { state: second.state, auth_code: 'good' }, second.Cookie);
      expect(await app.json<object[]>('GET', '/fleet/tenants', { as: ADMIN })).toHaveLength(2);
    });

    test('the state has to come from the same browser', async () => {
      const app = start();
      const { Cookie, state } = await begin(app);
      const calls = auth.calls.length;
      for (const [query, cookie] of [
        [{ state, auth_code: 'good' }, ''], [{ state: 'other', auth_code: 'good' }, Cookie], [{ auth_code: 'good' }, Cookie],
        [{ state, auth_code: 'good', client_id: 'other-app' }, Cookie],
      ] as [Record<string, string>, string][]) {
        const response = await finish(app, query, cookie);
        expect(response.headers.get('Location')).toBe('https://fleet.example/login?error=w3dev_state');
        expect(cookieOf(response, 'JSESSIONID')).toBe('');
      }
      expect(auth.calls).toHaveLength(calls);
    });

    test('an account with an unproved email is not handed over', async () => {
      const sent: string[] = [];
      const app = api.variant({ W3DEV_AUTH_CLIENT_ID: 'fleet-app', W3DEV_AUTH_URL: auth.url }, {
        mailer: { enabled: true, send: async ({ text }) => void sent.push(text!) },
      });
      const signIn = async () => {
        const { Cookie, state } = await begin(app);
        return finish(app, { state, auth_code: 'good' }, Cookie);
      };
      const stranger = await app.request('POST', '/session', {
        form: { email: 'victim@person.example', password: 'trap' },
      });
      expect(stranger.status).toBe(401);
      await app.json('POST', '/users', { json: { name: 'Trap', email: 'victim@person.example', password: 'trap' } });
      const held = await app.request('POST', '/session', { form: { email: 'victim@person.example', password: 'trap' } });
      const Cookie = cookieOf(held, 'JSESSIONID');
      expect((await app.request('GET', '/session', { headers: { Cookie } })).status).toBe(200);

      person = { email: 'victim@person.example' };
      expect((await signIn()).headers.get('Location')).toEndWith('error=w3dev_unverified');

      await app.request('POST', '/password/reset', { form: { email: 'victim@person.example' } });
      const token = /token=([\w-]+)/.exec(sent[0]!)![1]!;
      expect((await app.request('POST', '/password/update', { form: { token, password: 'mine' } })).status).toBe(200);
      expect((await app.request('GET', '/session', { headers: { Cookie } })).status).toBe(404);
      expect((await signIn()).headers.get('Location')).toBe('https://fleet.example/');
    });

    test('only the mailed link proves an email, and only the one it went to', async () => {
      const sent: string[] = [];
      const app = api.variant({ W3DEV_AUTH_CLIENT_ID: 'fleet-app', W3DEV_AUTH_URL: auth.url }, {
        mailer: { enabled: true, send: async ({ text }) => void sent.push(text!) },
      });
      const signIn = async () => {
        const { Cookie, state } = await begin(app);
        return (await finish(app, { state, auth_code: 'good' }, Cookie)).headers.get('Location');
      };
      const as = 'trap@person.example:trap';
      const user = await app.json('POST', '/users', { json: { name: 'Trap', email: 'trap@person.example', password: 'trap' } });
      await app.request('POST', '/password/reset', { form: { email: 'trap@person.example' } });
      const mailed = /token=([\w-]+)/.exec(sent[0]!)![1]!;
      const access = await (await app.request('POST', '/session/token', { as, form: {} })).text();

      person = { email: 'target@person.example' };
      expect((await app.request('PUT', `/users/${String(user.id)}`, { as, json: { ...user, email: 'target@person.example' } })).status).toBe(200);
      for (const token of [access, mailed]) {
        expect((await app.request('POST', '/password/update', { form: { token, password: 'trap' } })).status).toBe(200);
        expect(await signIn()).toEndWith('error=w3dev_unverified');
      }
    });

    test('refusals', async () => {
      const attempt = async (app: ReturnType<typeof start>, code: string) => {
        const { Cookie, state } = await begin(app);
        return (await finish(app, { state, auth_code: code }, Cookie)).headers.get('Location');
      };
      expect(await attempt(start(), 'bad')).toEndWith('error=w3dev_exchange');
      person = { email: 'unverified@person.example', emailVerified: false };
      expect(await attempt(start(), 'good')).toEndWith('error=w3dev_exchange');
      person = { email: 'late@person.example' };
      expect(await attempt(start({ FLEET_SIGNUP: 'false' }), 'good')).toEndWith('error=w3dev_refused');
      const off = await api.request('GET', '/fleet/w3dev/login');
      expect(off.headers.get('Location')).toEndWith('error=w3dev_disabled');
      const { methods } = await start().json<{ methods: string[] }>('GET', '/fleet/info');
      expect(methods).toEqual(['password', 'w3dev']);
    });
  });

  describe('OpenID Connect', () => {
    let claims: Record<string, unknown> = {};
    const provider = stubServer((request) => {
      const { pathname } = new URL(request.url);
      if (pathname === '/.well-known/openid-configuration') {
        return Response.json({
          authorization_endpoint: `${provider.url}/auth`, token_endpoint: `${provider.url}/token`,
          userinfo_endpoint: `${provider.url}/userinfo`,
        });
      }
      if (pathname === '/token') return Response.json({ access_token: 'at' });
      return request.headers.get('Authorization') === 'Bearer at' ? Response.json(claims) : new Response(null, { status: 401 });
    });
    afterAll(() => provider.stop());
    const start = (more = {}) => api.variant({
      OPENID_CLIENT_ID: 'fleet', OPENID_CLIENT_SECRET: 's', OPENID_ISSUER_URL: provider.url, ...more,
    });

    async function signIn(app: ReturnType<typeof start>, change: (query: Record<string, string>) => Record<string, string> = (q) => q) {
      const first = await app.request('GET', '/session/openid/auth');
      const url = new URL(first.headers.get('Location')!);
      const state = url.searchParams.get('state')!;
      const response = await app.request('GET', `/session/openid/callback?${new URLSearchParams(change({ state, code: 'c' }))}`, {
        headers: { Cookie: cookieOf(first, 'JSESSIONID') },
      });
      return { url, response, session: { headers: { Cookie: cookieOf(response, 'JSESSIONID') } } };
    }

    test('a person signs in and gets the role of their group', async () => {
      claims = { email: 'oidc@person.example', name: 'Oidc', groups: ['admins'] };
      const app = start({ FLEET_MODE: 'single', OPENID_ADMIN_GROUP: 'admins' });
      await api.pool.query('UPDATE tc_servers SET registration = true WHERE tenantid = 1');
      const { url, response, session } = await signIn(app);
      expect(url.pathname).toBe('/auth');
      expect(url.searchParams.get('scope')).toBe('openid profile email groups');
      expect(response.headers.get('Location')).toBe('https://fleet.example/?openid=success');
      expect(await app.json('GET', '/session', session)).toMatchObject({ administrator: true, email: 'oidc@person.example' });

      claims = { email: 'oidc@person.example', name: 'Renamed', groups: [] };
      const again = await signIn(app);
      expect(await app.json('GET', '/session', again.session)).toMatchObject({ administrator: false, name: 'Renamed' });
    });

    test('refusals', async () => {
      claims = { email: 'x@person.example', email_verified: false };
      expect((await signIn(start())).response.status).toBe(400);
      claims = { email: 'x@person.example', groups: ['others'] };
      expect((await signIn(start({ OPENID_ALLOW_GROUP: 'drivers' }))).response.status).toBe(400);
      expect((await signIn(start(), (query) => ({ ...query, state: 'other' }))).response.status).toBe(400);
      expect((await signIn(start(), (query) => ({ ...query, redirect_uri: 'https://evil.example' }))).response.status).toBe(400);
      expect((await signIn(start(), ({ state }) => ({ state: state!, error: 'denied' }))).response.status).toBe(400);
    });

    test('passwords are off when OpenID is forced', async () => {
      const app = start({ OPENID_FORCE: 'true' });
      expect((await app.request('GET', '/devices', { as: ADMIN })).status).toBe(401);
      expect(await app.json('GET', '/server')).toMatchObject({ openIdEnabled: true, openIdForce: true });
      expect(await app.json('POST', '/fleet/lookup', { json: { email: 'admin@fleet.test' } })).toEqual({ exists: true, methods: ['openid'] });
    });
  });

  test('sign-ups are limited by the address that the Rust server vouches for', async () => {
    const app = api.variant({ FLEET_INTERNAL_SECRET: 'inside' });
    const register = async (index: number, secret: string) => (await app.request('POST', '/users', {
      headers: { 'X-Fleet-Client-Address': '203.0.113.9', 'X-Fleet-Client-Secret': secret },
      json: { name: 'Bulk', email: `bulk${index}@person.example`, password: 'x' },
    })).status;
    const statuses = [];
    for (let index = 0; index < 21; index++) statuses.push(await register(index, 'inside'));
    expect(statuses.filter((status) => status === 200)).toHaveLength(20);
    expect(statuses.at(-1)).toBe(429);
    // With a wrong secret the headers mean nothing.
    expect(await register(30, 'guess')).toBe(200);
  });

  test('an organization can send only so many announcements', async () => {
    const sent: unknown[] = [];
    const app = api.variant({ FLEET_ANNOUNCEMENTS_PER_DAY: '1' }, {
      mailer: { enabled: true, send: async (message) => void sent.push(message) },
    });
    const { id } = await app.json<{ id: number }>('GET', '/session', { as: ADMIN }).catch(async () =>
      (await app.json<{ id: number; email: string }[]>('GET', '/users', { as: ADMIN })).find(({ email }) => email === 'admin@fleet.test')!);
    const announce = async () => (await app.request('POST', `/notifications/send/mail?userId=${id}`, {
      as: ADMIN, json: { subject: 's', body: 'b' },
    })).status;
    expect([await announce(), await announce()]).toEqual([204, 429]);
    expect(sent).toHaveLength(1);
  });

  test('the service account has a token instead of a password', async () => {
    const app = api.variant({ WEB_SERVICE_ACCOUNT_TOKEN: 'service-secret' });
    const headers = { Authorization: 'Bearer service-secret' };
    expect(await app.json<object[]>('GET', '/users', { headers })).not.toBeEmpty();
    expect((await app.request('GET', '/users', { headers: { Authorization: 'Bearer other' } })).status).toBe(400);
  });

  test('guessing passwords and codes ends after some failures', async () => {
    const totpKey = 'JBSWY3DPEHPK3PXP';
    await api.json('POST', '/users', { as: ADMIN, json: { name: 'Code', email: 'code@fleet.test', password: 'code', totpKey } });
    const from = (address: string) => ({ headers: { 'X-Forwarded-For': address } });
    const guess = (form: Record<string, string>, address = '192.0.2.1') =>
      api.request('POST', '/session', { form: { email: 'code@fleet.test', ...form }, ...from(address) });

    for (let count = 0; count < 10; count += 1) {
      expect((await guess({ password: 'wrong' })).status).toBe(401);
      // An error, which takes back everything else that the request wrote.
      expect((await guess({ password: 'code', code: '1234567' })).status).toBe(400);
    }
    const refused = await guess({ password: 'code', code: totpCode(totpKey) });
    expect(refused.status).toBe(429);
    expect(Number(refused.headers.get('Retry-After'))).toBeGreaterThan(0);
    expect((await api.request('GET', '/devices', { as: 'code@fleet.test:code', ...from('192.0.2.1') })).status).toBe(429);
    // Neither the owner of the account elsewhere nor the others at this address are locked out.
    expect((await guess({ password: 'code', code: totpCode(totpKey) }, '192.0.2.2')).status).toBe(200);
    expect((await api.request('GET', '/devices', { as: ADMIN, ...from('192.0.2.1') })).status).toBe(200);
  });

  test('nobody can flood a mailbox with reset links', async () => {
    const sent: string[] = [];
    const app = api.variant({}, { mailer: { enabled: true, send: async ({ to }) => void sent.push(to) } });
    await api.json('POST', '/users', { as: ADMIN, json: { name: 'Mail', email: 'mail@fleet.test', password: 'mail' } });
    const statuses: number[] = [];
    for (let count = 0; count < 6; count += 1) {
      statuses.push((await app.request('POST', '/password/reset', { form: { email: 'mail@fleet.test' } })).status);
    }
    expect(statuses).toEqual([200, 200, 200, 200, 200, 429]);
    expect(sent).toHaveLength(5);
  });

  test('a password is reset with the link from the mail', async () => {
    const sent: { to: string; html: string; text?: string }[] = [];
    const app = api.variant({}, { mailer: { enabled: true, send: async (message) => void sent.push(message) } });
    expect((await app.request('POST', '/password/reset', { form: { email: 'ADMIN@fleet.test' } })).status).toBe(200);
    expect((await app.request('POST', '/password/reset', { form: { email: 'nobody@fleet.test' } })).status).toBe(200);
    expect(sent.map(({ to }) => to)).toEqual(['admin@fleet.test']);
    const token = /https:\/\/fleet\.example\/reset-password\?token=([\w-]+)/.exec(sent[0]!.text!)![1]!;
    // The token is good for this one purpose.
    expect((await app.request('GET', '/devices', { headers: { Authorization: `Bearer ${token}` } })).status).toBe(401);
    expect((await app.request('POST', '/password/update', { form: { token, password: 'changed' } })).status).toBe(200);
    expect((await app.request('GET', '/devices', { as: ADMIN })).status).toBe(401);
    expect((await app.request('GET', '/devices', { as: 'admin@fleet.test:changed' })).status).toBe(200);
    await app.request('POST', '/password/update', { form: { token, password: 'admin' } });
  });
});
