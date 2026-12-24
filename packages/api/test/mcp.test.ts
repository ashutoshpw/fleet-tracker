import { afterAll, beforeAll, describe, expect, test } from 'bun:test';
import { databaseAvailable, startApi, type TestApi } from './support';

const ADMIN = 'admin@fleet.test:admin';

describe.skipIf(!databaseAvailable)('MCP server', () => {
  let api: TestApi;
  let token: string;

  beforeAll(async () => {
    api = await startApi({ WEB_MCP_ENABLE: 'true' });
    await api.json('POST', '/users', { json: { name: 'Admin', email: 'admin@fleet.test', password: 'admin' } });
    await api.json('POST', '/devices', { as: ADMIN, json: { name: 'Van', uniqueId: 'van' } });
    token = await (await api.request('POST', '/session/token', { as: ADMIN, form: {} })).text();
  });
  afterAll(() => api.stop());

  const send = (method: string, params?: object, headers: Record<string, string> = { Authorization: `Bearer ${token}` }) =>
    api.request('POST', '/mcp', { headers, json: { jsonrpc: '2.0', id: 1, method, params } });
  const result = async (method: string, params?: object) => (await (await send(method, params)).json() as { result: any }).result; // eslint-disable-line @typescript-eslint/no-explicit-any

  test('introduces itself and lists its tools', async () => {
    expect(await result('initialize', { protocolVersion: '2025-06-18' })).toMatchObject({
      protocolVersion: '2025-06-18', serverInfo: { name: 'traccar-mcp' },
    });
    const { tools } = await result('tools/list');
    expect(tools).toHaveLength(20);
    expect(tools.find(({ name }: { name: string }) => name === 'getReportsTrips').inputSchema.required).toEqual(['from', 'to']);
    expect((await api.request('POST', '/mcp', {
      headers: { Authorization: `Bearer ${token}` }, json: { jsonrpc: '2.0', method: 'notifications/initialized' },
    })).status).toBe(202);
  });

  test('a tool answers with what the user may see', async () => {
    const { content, isError } = await result('tools/call', { name: 'getDevices', arguments: { uniqueId: ['van'] } });
    expect(isError).toBe(false);
    expect(JSON.parse(content[0].text)).toMatchObject([{ name: 'Van', uniqueId: 'van' }]);
    expect(await result('tools/call', { name: 'getReportsTrips', arguments: { from: 'x' } })).toMatchObject({ isError: true });
    expect(await (await send('tools/call', { name: 'removeDevices' })).json()).toMatchObject({ error: { code: -32602 } });
  });

  test('needs a bearer token and the setting', async () => {
    for (const headers of [{}, { Authorization: `Basic ${btoa(ADMIN)}` }, { Authorization: 'Bearer wrong' }]) {
      const response = await send('ping', {}, headers as Record<string, string>);
      expect(response.status).toBe(401);
      expect(response.headers.get('WWW-Authenticate')).toBe('Bearer error="invalid_token"');
    }
    const off = api.variant({ WEB_MCP_ENABLE: 'false' });
    expect((await off.request('POST', '/mcp', { json: {} })).status).toBe(404);
  });
});
