import { closeDb, createDb } from '@fleet/db';
import { createTestDatabase } from '@fleet/db/testing';
import { afterAll, beforeAll, describe, expect, spyOn, test } from 'bun:test';
import { Config } from '../src/config/index';
import { createLogger } from '../src/logger';
import { ZsendMailer } from '../src/mail/index';
import { ServerClient } from '../src/server-client';
import { UsageCounter } from '../src/usage';
import { databaseAvailable, silentLogger, startApi, stubServer, type TestApi } from './support';

const ADMIN = 'admin@fleet.test:admin';

describe.skipIf(!databaseAvailable)('with a Fleet server', () => {
  let api: TestApi;
  let connected = true;

  const server = stubServer((request) => {
    const { pathname } = new URL(request.url);
    if (request.headers.get('Authorization') !== 'Bearer internal') return new Response(null, { status: 401 });
    switch (pathname) {
      case '/internal/commands/send':
        return connected ? Response.json({ queued: false })
          : Response.json({ queued: true, command: { id: 9, deviceId: 1, type: 'custom', textChannel: false, attributes: { data: 'x' } } });
      case '/internal/commands/types': return Response.json([{ type: 'custom' }, { type: 'engineStop' }]);
      case '/internal/protocols':
        return Response.json([{ name: 'osmand', port: 5055, dataCommands: ['engineStop'], textCommands: ['custom'] }]);
      case '/internal/attributes/test': return new Response('{"result":2.0}');
      case '/internal/geocode': return Response.json({ address: 'Main road' });
      case '/internal/media/car/photo.jpg': return new Response('jpeg', { headers: { 'Content-Type': 'image/jpeg' } });
      case '/internal/stream/1/2/live.m3u8': return new Response('#EXTM3U');
      case '/internal/users/2/disconnect': return new Response('{}');
      default:
        if (pathname === '/internal/devices/1/accumulators') return Response.json({ error: 'Device is busy' }, { status: 400 });
        return pathname.startsWith('/internal/media/') && request.method === 'PUT' || pathname === '/internal/socket/events'
          ? new Response('{}') : new Response(null, { status: 404 });
    }
  });
  const last = () => server.calls.at(-1)!;

  beforeAll(async () => {
    api = await startApi({ FLEET_MODE: 'single' }, { server: new ServerClient(server.url, 'internal') });
    await api.json('POST', '/users', { json: { name: 'Admin', email: 'admin@fleet.test', password: 'admin' } });
    await api.json('POST', '/devices', { as: ADMIN, json: { name: 'Car', uniqueId: 'car' } });
  });
  afterAll(async () => {
    server.stop();
    await api?.stop();
  });

  test('commands go to the device, or are stored by the server', async () => {
    const send = () => api.request('POST', '/commands/send', {
      as: ADMIN, json: { deviceId: 1, type: 'custom', attributes: { data: 'to {uniqueId}' } },
    });
    expect((await send()).status).toBe(200);
    expect(JSON.parse(last().body)).toMatchObject({ deviceId: 1, type: 'custom', attributes: { data: 'to car' } });
    connected = false;
    const queued = await send();
    expect(queued.status).toBe(202);
    expect(await queued.json()).toMatchObject({ id: 9, type: 'custom' });
    expect(await api.json<object[]>('GET', '/commands/types?deviceId=1', { as: ADMIN })).toEqual([{ type: 'custom' }, { type: 'engineStop' }]);
  });

  test('saved commands are limited to what the protocol understands', async () => {
    await api.pool.query(`INSERT INTO tc_positions
        (id, tenantid, protocol, deviceid, servertime, devicetime, fixtime, valid, latitude, longitude, altitude, speed, course)
      VALUES (1, 1, 'osmand', 1, now(), now(), now(), true, 1, 2, 0, 0, 0)`);
    await api.pool.query('UPDATE tc_devices SET positionid = 1');
    for (const type of ['engineStop', 'engineResume']) {
      const { id } = await api.json('POST', '/commands', { as: ADMIN, json: { type, description: type } });
      await api.request('POST', '/permissions', { as: ADMIN, json: { deviceId: 1, commandId: id } });
    }
    expect(await api.json<object[]>('GET', '/commands/send?deviceId=1', { as: ADMIN })).toMatchObject([{ type: 'engineStop' }]);
  });

  test('computed attributes, addresses and protocols', async () => {
    const run = (type: string) => api.request('POST', '/attributes/computed/test?deviceId=1', {
      as: ADMIN, json: { attribute: 'a', expression: '1 + 1', type },
    });
    expect(await (await run('number')).text()).toBe('2.0');
    expect(await (await api.request('GET', '/server/geocode?latitude=1&longitude=2', { as: ADMIN })).text()).toBe('Main road');
    expect(last().path).toBe('/internal/geocode?latitude=1&longitude=2');
  });

  test('images, media and live video', async () => {
    const upload = await api.request('POST', '/devices/1/image', { as: ADMIN, body: 'png', headers: { 'Content-Type': 'image/png' } });
    expect(await upload.text()).toBe('device.png');
    expect(last()).toMatchObject({ method: 'PUT', path: '/internal/media/car/device.png', body: 'png' });

    const photo = await api.request('GET', '/media/car/photo.jpg', { as: ADMIN });
    expect([photo.status, photo.headers.get('Content-Type'), photo.headers.get('Content-Security-Policy'), await photo.text()])
      .toEqual([200, 'image/jpeg', 'sandbox', 'jpeg']);
    expect((await api.request('GET', '/media/car/none.jpg', { as: ADMIN })).status).toBe(404);
    expect((await api.request('GET', '/media/other/photo.jpg', { as: ADMIN })).status).toBe(403);
    expect((await api.request('GET', '/media/car/photo.jpg')).status).toBe(401);

    const playlist = await api.request('GET', '/stream/1/2/live.m3u8', { as: ADMIN });
    expect(playlist.headers.get('Content-Type')).toBe('application/vnd.apple.mpegurl');
    expect((await api.request('GET', '/stream/1/2/7.ts', { as: ADMIN })).status).toBe(404);
  });

  test('the server is not asked about a device of another tenant', async () => {
    const saas = api.variant({ FLEET_MODE: 'saas' });
    await saas.json('POST', '/users', { json: { name: 'Next', email: 'next@fleet.test', password: 'next' } });
    const calls = server.calls.length;
    for (const path of ['/stream/1/2/live.m3u8', '/stream/1/2/0.ts', '/commands/types?deviceId=1']) {
      expect((await saas.request('GET', path, { as: 'next@fleet.test:next' })).status).toBe(400);
    }
    expect(server.calls).toHaveLength(calls);
  });

  test('errors of the server reach the client', async () => {
    const values = { deviceId: 1, totalDistance: 5 };
    const busy = await api.request('PUT', '/devices/1/accumulators', { as: ADMIN, json: values });
    expect([busy.status, await busy.text()]).toEqual([400, 'java.lang.RuntimeException: Device is busy']);
    for (const [url, secret, message] of [
      [server.url, 'wrong', 'Fleet server refused FLEET_INTERNAL_SECRET'], ['http://127.0.0.1:9', 'internal', 'Fleet server is not reachable'],
      [null, null, 'Fleet server is not configured (FLEET_SERVER_URL)'],
    ] as const) {
      const response = await api.variant({}, { server: new ServerClient(url, secret) })
        .request('GET', '/commands/types?deviceId=1', { as: ADMIN });
      expect([response.status, await response.text()]).toEqual([503, `java.lang.IllegalStateException: ${message}`]);
    }
  });
});

test('mail goes to zsend', async () => {
  let status = 200;
  const zsend = stubServer(() => new Response('{}', { status }));
  const mailer = new ZsendMailer({ apiKey: 'key', from: 'Fleet <fleet@x.example>', url: zsend.url });
  const message = { to: 'a@x.example', subject: 's', html: '<b>h</b>', attachments: [{ filename: 'a.txt', content: new Uint8Array([104, 105]) }] };
  await mailer.send(message);
  expect(zsend.calls[0]!.headers.get('Authorization')).toBe('Bearer key');
  expect(JSON.parse(zsend.calls[0]!.body)).toEqual({
    from: 'Fleet <fleet@x.example>', to: 'a@x.example', subject: 's', html: '<b>h</b>', attachments: [{ filename: 'a.txt', content: 'aGk=' }],
  });
  status = 500;
  expect(mailer.send(message)).rejects.toThrow('Mail service answered 500');
  zsend.stop();
});

test('log lines go to stdout and to Axiom', async () => {
  const axiom = stubServer(() => new Response('{}'));
  const output = spyOn(console, 'log').mockImplementation(() => {});
  try {
    const logger = createLogger(new Config({ AXIOM_TOKEN: 't', AXIOM_DATASET: 'fleet', AXIOM_URL: axiom.url }));
    logger.warn('Something', { userId: 5 });
    await logger.flush();
    await logger.flush();
    expect(JSON.parse(output.mock.calls[0]![0] as string)).toMatchObject({ level: 'warn', message: 'Something', userId: 5 });
  } finally {
    output.mockRestore();
    axiom.stop();
  }
  expect(axiom.calls).toHaveLength(1);
  expect(axiom.calls[0]).toMatchObject({ method: 'POST', path: '/v1/datasets/fleet/ingest' });
  expect(JSON.parse(axiom.calls[0]!.body)).toMatchObject([{ message: 'Something', service: 'fleet-api' }]);
});

test.skipIf(!databaseAvailable)('requests are counted per user and day', async () => {
  const database = await createTestDatabase('fleet_api');
  const db = createDb(database.url);
  try {
    const usage = new UsageCounter(db, silentLogger);
    expect(usage.due).toBe(false);
    for (let count = 0; count < 100; count += 1) usage.register(1, 7);
    expect(usage.due).toBe(true);
    await usage.flush();
    usage.register(1, 7);
    usage.register(99, 7);
    await usage.flush();
    const { rows } = await db.transaction(async (tx) => {
      await tx.execute("SELECT set_config('fleet.system', 'on', true)");
      return tx.execute('SELECT tenantid, userid, requests FROM fleet_request_counts');
    });
    expect(rows.map(({ tenantid, userid, requests }) => [tenantid, userid, requests].map(Number))).toEqual([[1, 7, 101]]);
  } finally {
    await closeDb(db);
    await database.drop();
  }
});
