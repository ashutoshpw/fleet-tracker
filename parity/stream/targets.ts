/** Sets up both servers, and reads back what they stored. */

import { SQL, type Subprocess } from 'bun';
import { COMPUTED, DEVICES, DRIVERS, GEOFENCES, GROUP, MAINTENANCES, NOTIFICATIONS } from './world';

export type Row = Record<string, unknown>;

export interface Target {
  /** Where devices send to. */
  deviceUrl: string;
  socketUrl: string;
  cookie: string;
  /** Names of rows by table and id, to compare references. */
  names: Map<string, string>;
  query(sql: string): Promise<Row[]>;
  close(): Promise<void>;
}

const POSITION_COLUMNS = `id, protocol, devicetime, fixtime, valid, latitude, longitude, altitude, speed, course, address, accuracy`;

export const positionsQuery = (ids: string): string =>
  `SELECT deviceid, ${POSITION_COLUMNS}, attributes::text, network::text, geofenceids::text FROM tc_positions
   WHERE deviceid IN (${ids}) ORDER BY id`;
export const eventsQuery = (ids: string): string =>
  `SELECT deviceid, type, eventtime, positionid, geofenceid, maintenanceid, attributes::text FROM tc_events
   WHERE deviceid IN (${ids}) ORDER BY id`;
export const devicesQuery = (ids: string): string =>
  `SELECT id AS deviceid, positionid, motionstate, motionstreak, motiontime, motiondistance, motionpositionid,
   overspeedstate, overspeedtime, overspeedgeofenceid, attributes::text FROM tc_devices WHERE id IN (${ids}) ORDER BY id`;

/** Every link between a device and something else, as [property, name]. */
function links(device: (typeof DEVICES)[number]): [string, string][] {
  return [
    ...(device.geofences ?? []).map((name): [string, string] => ['geofence', name]),
    ...(device.maintenances ?? []).map((name): [string, string] => ['maintenance', name]),
    ...(device.computed ?? []).map((name): [string, string] => ['attribute', name]),
    ...(device.drivers ?? []).map((name): [string, string] => ['driver', name]),
  ];
}

/** What to add to both servers. */
export interface World {
  /** Unique ids of devices without anything else, in place of the ones in `world.ts`. */
  plainDevices?: string[];
  /** Settings of the Fleet server. */
  environment?: Record<string, string>;
}

export async function openStock(prefix: string, { plainDevices }: World = {}): Promise<Target> {
  const base = process.env.STOCK_URL ?? 'http://localhost:8082';
  const psql = (process.env.STOCK_PSQL ?? 'docker exec traccar-ref-postgres-1 psql -U traccar traccar').split(' ');
  const session = await fetch(`${base}/api/session`, {
    method: 'POST',
    body: new URLSearchParams({
      email: process.env.STOCK_USER ?? 'admin@fleet.test', password: process.env.STOCK_PASSWORD ?? 'admin',
    }),
  });
  if (!session.ok) throw new Error(`Cannot sign in to stock Traccar: ${session.status}`);
  const cookie = (session.headers.get('set-cookie') ?? '').split(';')[0] ?? '';
  await session.arrayBuffer();

  const created: string[] = [];
  const names = new Map<string, string>();
  const send = async (method: string, path: string, body?: unknown): Promise<Row> => {
    const response = await fetch(`${base}/api/${path}`, {
      method, headers: { cookie, 'content-type': 'application/json' }, ...(body ? { body: JSON.stringify(body) } : {}),
    });
    if (!response.ok) throw new Error(`${method} ${path}: ${response.status} ${await response.text()}`);
    return response.status === 204 ? {} : ((await response.json()) as Row);
  };
  const create = async (path: string, name: string, body: Row): Promise<number> => {
    const { id } = await send('POST', path, body);
    created.unshift(`${path}/${id}`);
    names.set(`${path}/${id}`, name);
    return Number(id);
  };
  const run = async (sql: string): Promise<string> => {
    const child = Bun.spawn([...psql, '-qAt', '-c', sql], { stderr: 'inherit' });
    const text = await new Response(child.stdout).text();
    if ((await child.exited) !== 0) throw new Error('psql failed, see STOCK_PSQL');
    return text;
  };
  const close = async (): Promise<void> => {
    for (const path of created) await send('DELETE', path).catch((error) => console.warn(String(error)));
    // Traccar keeps these when a device is removed.
    const devices = created.filter((path) => path.startsWith('devices/')).map((path) => Number(path.split('/')[1]));
    if (devices.length === 0) return;
    for (const table of ['tc_events', 'tc_positions']) await run(`DELETE FROM ${table} WHERE deviceid IN (${devices.join(',')})`);
  };

  const target = (): Target => ({
    deviceUrl: process.env.STOCK_DEVICE_URL ?? 'http://localhost:5055',
    socketUrl: `${base.replace('http', 'ws')}/api/socket`,
    cookie, names, close,
    query: async (sql) => {
      const text = await run(`SELECT to_json(row) FROM (${sql}) AS row`);
      return text.split('\n').filter(Boolean).map((line) => JSON.parse(line) as Row);
    },
  });

  try {
    for (const uniqueId of plainDevices ?? []) await create('devices', uniqueId, { name: uniqueId, uniqueId });
    if (plainDevices) return target();
    const ids = new Map<string, number>();
    const group = await create('groups', GROUP.name, { ...GROUP, name: `${prefix}${GROUP.name}` });
    for (const item of GEOFENCES) ids.set(`geofence ${item.name}`, await create('geofences', item.name, item));
    for (const item of DRIVERS) {
      ids.set(`driver ${item.name}`, await create('drivers', item.name, item));
    }
    for (const item of MAINTENANCES) ids.set(`maintenance ${item.name}`, await create('maintenance', item.name, item));
    for (const item of COMPUTED) ids.set(`attribute ${item.description}`, await create('attributes/computed', item.description, item));
    for (const item of NOTIFICATIONS) {
      // Links the notification to the user too.
      await create('notifications', item.type, { ...item, always: true, notificators: 'web' });
    }
    for (const device of DEVICES) {
      const deviceId = await create('devices', device.name, {
        name: device.name, uniqueId: `${prefix}${device.name}`, groupId: device.group ? group : 0,
        attributes: device.attributes ?? {},
      });
      for (const [property, name] of links(device)) {
        await send('POST', 'permissions', { deviceId, [`${property}Id`]: ids.get(`${property} ${name}`) });
      }
    }
  } catch (error) {
    await close();
    throw error;
  }
  return target();
}

async function waitUntil(what: string, check: () => Promise<boolean>): Promise<void> {
  for (let tries = 0; tries < 300; tries++) {
    if (await check().catch(() => false)) return;
    await Bun.sleep(100);
  }
  throw new Error(`Timed out waiting for ${what}`);
}

export async function openFleet(prefix: string, { plainDevices, environment }: World = {}): Promise<Target> {
  const adminUrl = process.env.TEST_DATABASE_URL ?? 'postgres://fleet_super:fleet@localhost:5433/postgres';
  const binary = process.env.FLEET_SERVER ?? '../../target/release/fleet-server';
  const [webPort, devicePort] = [Number(process.env.FLEET_WEB_PORT ?? 18082), Number(process.env.FLEET_DEVICE_PORT ?? 15055)];
  const name = `fleet_parity_${process.pid}`;
  const admin = new SQL(adminUrl, { max: 1 });
  await admin.unsafe(`CREATE DATABASE ${name}`);
  const url = Object.assign(new URL(adminUrl), { pathname: `/${name}` }).href;
  let server: Subprocess | undefined;
  let database: SQL | undefined;
  const close = async (): Promise<void> => {
    server?.kill('SIGTERM');
    await server?.exited;
    await database?.close();
    await admin.unsafe(`DROP DATABASE ${name} WITH (FORCE)`);
    await admin.close();
  };

  try {
    const migration = Bun.spawn(['bun', 'run', '--filter', '@fleet/db', 'migrate'], {
      cwd: new URL('../..', import.meta.url).pathname, env: { ...process.env, DATABASE_URL: url }, stdout: 'ignore', stderr: 'inherit',
    });
    if ((await migration.exited) !== 0) throw new Error('The migration failed');

    const sql = (database = new SQL(url, { max: 1 }));
    await sql`SELECT set_config('fleet.system', 'on', false), set_config('fleet.tenant_id', '1', false)`;
    const names = new Map<string, string>();
    const ids = new Map<string, number>();
    // Ids that differ from the ones of stock Traccar, so that none is compared by accident.
    const insert = async (table: string, kind: string, itemName: string, row: Row): Promise<number> => {
      const keys = Object.keys(row);
      const values = keys.map((key) => (typeof row[key] === 'object' ? JSON.stringify(row[key]) : row[key]));
      const casts = keys.map((key, index) => (typeof row[key] === 'object' ? `$${index + 1}::text::jsonb` : `$${index + 1}`));
      const text = `INSERT INTO ${table} (${keys.map((key) => key.toLowerCase()).join(', ')}) VALUES (${casts.join(', ')}) RETURNING id`;
      const [{ id }] = (await sql.unsafe(text, values)) as [{ id: string }];
      names.set(`${kind}/${id}`, itemName);
      return Number(id);
    };
    const [{ id: user }] = await sql`INSERT INTO tc_users (name, email, administrator) VALUES ('Admin', 'admin@fleet.test', true) RETURNING id`;
    const link = async (table: string, first: string, firstId: number, second: string, secondId: number): Promise<void> => {
      await sql.unsafe(`INSERT INTO ${table} (${first}, ${second}) VALUES ($1, $2)`, [firstId, secondId]);
    };
    for (const uniqueId of plainDevices ?? []) await insert('tc_devices', 'devices', uniqueId, { name: uniqueId, uniqueId });
    const group = await insert('tc_groups', 'groups', GROUP.name, GROUP);
    for (const item of GEOFENCES) ids.set(`geofence ${item.name}`, await insert('tc_geofences', 'geofences', item.name, item));
    for (const item of DRIVERS) ids.set(`driver ${item.name}`, await insert('tc_drivers', 'drivers', item.name, item));
    for (const item of MAINTENANCES) ids.set(`maintenance ${item.name}`, await insert('tc_maintenances', 'maintenance', item.name, item));
    for (const item of COMPUTED) {
      ids.set(`attribute ${item.description}`, await insert('tc_attributes', 'attributes/computed', item.description, item));
    }
    for (const item of NOTIFICATIONS) {
      const id = await insert('tc_notifications', 'notifications', item.type, { ...item, always: true, notificators: 'web' });
      await link('tc_user_notification', 'userid', Number(user), 'notificationid', id);
    }
    for (const device of plainDevices ? [] : DEVICES) {
      const deviceId = await insert('tc_devices', 'devices', device.name, {
        name: device.name, uniqueId: `${prefix}${device.name}`, attributes: device.attributes ?? {},
        ...(device.group && { groupId: group }),
      });
      await link('tc_user_device', 'userid', Number(user), 'deviceid', deviceId);
      for (const [property, linked] of links(device)) {
        await link(`tc_device_${property}`, 'deviceid', deviceId, `${property}id`, ids.get(`${property} ${linked}`) as number);
      }
    }
    const session = crypto.randomUUID();
    const hash = new Bun.CryptoHasher('sha256').update(session).digest('hex');
    await sql`INSERT INTO fleet_sessions (idhash, userid, tenantid, expiresat) VALUES (${hash}, ${user}, 1, now() + interval '1 hour')`;

    server = Bun.spawn([binary], {
      env: {
        PATH: process.env.PATH, DATABASE_URL: url, WEB_PORT: String(webPort), OSMAND_PORT: String(devicePort),
        WEB_ADDRESS: '127.0.0.1', RUST_LOG: process.env.RUST_LOG ?? 'error', MEDIA_PATH: `/tmp/${name}`,
        ...environment,
      },
      stdout: 'inherit', stderr: 'inherit',
    });
    await waitUntil('Fleet', async () => (await fetch(`http://127.0.0.1:${webPort}/healthz`)).ok);
    return {
      deviceUrl: `http://127.0.0.1:${devicePort}`,
      socketUrl: `ws://127.0.0.1:${webPort}/api/socket`,
      cookie: `JSESSIONID=${session}`, names, close,
      query: async (text) => {
        const rows = (await sql.unsafe(`SELECT to_json(row)::text AS row FROM (${text}) AS row`)) as { row: string }[];
        return rows.map(({ row }) => JSON.parse(row) as Row);
      },
    };
  } catch (error) {
    await close();
    throw error;
  }
}
