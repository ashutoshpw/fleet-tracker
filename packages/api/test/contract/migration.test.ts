import { afterAll, beforeAll, describe, expect, test } from 'bun:test';
import { Contract, contractEnabled } from './harness';

/** Someone who moves from Traccar keeps passwords and tokens. */
describe.skipIf(!contractEnabled)('data that comes from Traccar', () => {
  let api: Contract;

  beforeAll(async () => {
    api = await Contract.start();
    const body = JSON.stringify({ name: 'Old', email: 'old@fleet.test', password: 'old-password' });
    await fetch(`${process.env.TRACCAR_URL}/api/users`, {
      method: 'POST', headers: { 'Content-Type': 'application/json' }, body,
    });
    // Traccar makes its signing key when it first needs one.
    await fetch(`${process.env.TRACCAR_URL}/api/session/token`, {
      method: 'POST', headers: { Authorization: `Basic ${btoa('old@fleet.test:old-password')}` }, body: new URLSearchParams(),
    });
    await api.copyFromStock('tc_keystore', ['id', 'publickey', 'privatekey']);
    await api.copyFromStock('tc_users', [
      'id', 'name', 'email', 'hashedpassword', 'salt', 'administrator', 'disabled', 'readonly',
    ]);
  });
  afterAll(() => api?.stop());

  test('passwords and tokens work on both sides', async () => {
    const as = 'old@fleet.test:old-password';
    await api.same('GET', '/users', { as });
    const { stock, fleet } = await api.same('POST', '/session/token', { as, form: {} });
    for (const { text } of [stock, fleet]) {
      const answers = await api.same('GET', '/users', { headers: { Authorization: `Bearer ${text}` } });
      expect(answers.fleet.status).toBe(200);
    }
  });
});
