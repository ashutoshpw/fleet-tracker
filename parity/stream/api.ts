/** Checks that packages/api and the Rust server understand each other: tokens, sessions and /internal calls. */

import assert from 'node:assert/strict';
import { closeDb, createDb, withSystem } from '../../packages/db/src/index';
import { createTestDatabase } from '../../packages/db/src/testing';
import { CryptoManager } from '../../packages/api/src/auth/crypto';
import { TokenManager } from '../../packages/api/src/auth/tokens';
import { readEntity } from '../../packages/api/src/json/reader';
import { Attribute, Command, DeviceAccumulators, Event } from '../../packages/api/src/model/index';
import { ServerClient } from '../../packages/api/src/server-client';
import { sql } from '../../packages/db/node_modules/drizzle-orm';

const [webPort, devicePort] = [Number(process.env.FLEET_WEB_PORT ?? 18082), Number(process.env.FLEET_DEVICE_PORT ?? 15055)];
const base = `http://127.0.0.1:${webPort}`;
const database = await createTestDatabase('fleet_parity_api');
const db = createDb(database.url);
await withSystem(db, async (tx) => {
  await tx.execute(sql`SELECT set_config('fleet.tenant_id', '1', true)`);
  await tx.execute(sql`INSERT INTO tc_users (id, name, email) VALUES (1, 'Ann', 'ann@fleet.test')`);
  await tx.execute(sql`INSERT INTO tc_devices (id, name, uniqueid) VALUES (1, 'Van', 'van 1ü')`);
  await tx.execute(sql`INSERT INTO tc_user_device (userid, deviceid) VALUES (1, 1)`);
});
const server = Bun.spawn([process.env.FLEET_SERVER ?? '../../target/release/fleet-server'], {
  env: {
    PATH: process.env.PATH, DATABASE_URL: database.url, WEB_PORT: String(webPort), OSMAND_PORT: String(devicePort),
    WEB_ADDRESS: '127.0.0.1', FLEET_INTERNAL_SECRET: 'secret', RUST_LOG: 'error', MEDIA_PATH: `/tmp/fleet-parity-${process.pid}`,
    SERVER_BUFFERING_THRESHOLD: '0',
  },
  stdout: 'inherit', stderr: 'inherit',
});

const entity = <F extends Parameters<typeof readEntity>[0]>(model: F, value: object) =>
  readEntity(model, JSON.stringify(value)) as never;

function socket(token: string): { opened: Promise<boolean>; next(key: string): Promise<any>; closed: Promise<void> } {
  const messages: any[] = [];
  const live = new WebSocket(`${base.replace('http', 'ws')}/api/socket?token=${token}`);
  live.onmessage = ({ data }) => messages.push(JSON.parse(String(data)));
  return {
    opened: new Promise((resolve) => {
      live.onopen = () => resolve(true);
      live.onerror = () => resolve(false);
    }),
    closed: new Promise((resolve) => {
      live.onclose = () => resolve();
    }),
    async next(key) {
      for (let tries = 0; tries < 100; tries++) {
        const index = messages.findIndex((message) => key in message);
        if (index >= 0) return messages.splice(index, 1)[0][key];
        await Bun.sleep(50);
      }
      throw new Error(`No message with ${key}`);
    },
  };
}

try {
  for (let tries = 0; tries < 100 && !(await fetch(`${base}/healthz`).then(({ ok }) => ok, () => false)); tries++) await Bun.sleep(100);
  const client = new ServerClient(base, 'secret');
  await client.health();
  await assert.rejects(new ServerClient(base, 'wrong').health(), /refused FLEET_INTERNAL_SECRET/);

  const tokens = new TokenManager(new CryptoManager(db));
  await tokens.ready();
  const later = new Date(Date.now() + 3_600_000);
  const browser = socket(encodeURIComponent(await tokens.generate(1, later, 'access')));
  assert.equal(await browser.opened, true);
  assert.deepEqual(await browser.next('positions'), []);
  assert.equal(await socket(await tokens.generate(1, later, 'password')).opened, false, 'a token for something else');
  assert.equal(await socket(await tokens.generate(2, later, 'access')).opened, false, 'a token of nobody');

  await fetch(`http://127.0.0.1:${devicePort}/?${new URLSearchParams({ id: 'van 1ü', lat: '1.5', lon: '2' })}`);
  assert.equal((await browser.next('positions'))[0].latitude, 1.5);

  const queued = await client.sendCommand(entity(Command, { deviceId: 1, type: 'custom', attributes: { data: 'x' } }));
  assert.equal(queued?.deviceId, 1);
  assert.deepEqual(await client.commandTypes(1, false), ['custom']);
  assert.equal((await client.protocols()).some(({ name, port }) => name === 'osmand' && port === devicePort), true);
  const attribute = (expression: string) => entity(Attribute, { attribute: 'x', type: 'number', expression });
  assert.equal(await client.testAttribute(1, attribute('latitude * 2')), '3.0');
  await assert.rejects(client.testAttribute(1, attribute('(')));
  await assert.rejects(client.geocode(1, 2), /not enabled/);
  await client.setAccumulators(entity(DeviceAccumulators, { deviceId: 1, totalDistance: 1000, hours: 5 }));
  assert.equal((await browser.next('positions'))[0].attributes.totalDistance, 1000);
  await client.putMedia('van 1ü', 'a b.jpg', new Uint8Array([1, 2, 3]), 'image/jpeg');
  assert.equal((await (await client.getMedia('van 1ü', 'a b.jpg'))?.arrayBuffer())?.byteLength, 3);
  assert.equal(await client.getMedia('van 1ü', 'none.jpg'), null);
  assert.equal((await client.getStream(1, 0, 'live.m3u8'))?.ok, true);
  await client.pushEvent([1], entity(Event, { id: 7, type: 'test', deviceId: 1, attributes: { message: 'hi' } }));
  assert.equal((await browser.next('events'))[0].attributes.message, 'hi');
  assert.equal(((await client.statistics()).tenants as { messagesStored: number }[])[0]?.messagesStored, 2);
  await client.disconnectUser(1);
  await browser.closed;
  console.log('packages/api and the server understand each other');
} finally {
  server.kill('SIGTERM');
  await server.exited;
  await closeDb(db);
  await database.drop();
}
