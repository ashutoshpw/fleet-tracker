// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2015 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in TypeScript, with tenants. Uploaded files are kept in the database.
import { schema } from '@fleet/db';
import { asc, eq, sql } from 'drizzle-orm';
import { smsEnabled } from '../commands';
import { Keys } from '../config/index';
import type { RequestContext } from '../context';
import {
  ApiException, BodyException, HttpException, NullPointerException, RuntimeException, SecurityException,
} from '../errors';
import {
  Action, Device, ProtocolSettings, Server, Statistics, User,
} from '../model/index';
import { empty, entities, entity, file, json, jsonText, noContent } from '../reply';
import { TEXT_TYPE, type Route } from '../route';
import { between, equals, ownedBy, permissionQuery } from '../storage/index';
import { hasNoUsers, signupOpen } from '../tenants';
import { TIME_ZONES } from './timezones';

/** Version of Traccar whose API this is. Clients compare it. */
export const TRACCAR_VERSION = '6.18.1';

const FILE_SIZE_LIMIT = 4_000_000;
const DAY_MILLIS = 86_400_000;

async function getServer(context: RequestContext): Promise<Response> {
  const { userId, storage, permissions, mailer, config } = context;
  const openId = config.has(Keys.OPENID_CLIENT_ID);
  const server = {
    ...await permissions.getServer(),
    emailEnabled: mailer.enabled,
    textEnabled: smsEnabled(context),
    geocoderEnabled: config.boolean(Keys.GEOCODER_ENABLE),
    openIdEnabled: openId,
    openIdForce: openId && config.boolean(Keys.OPENID_FORCE),
    version: TRACCAR_VERSION,
  };
  const user = await permissions.getUser(userId);
  if (user) {
    // Traccar lists the disks of its machine here. The API has none of its own.
    if (user.administrator) server.storageSpace = [];
  } else {
    server.newServer = await context.system(() => hasNoUsers(storage));
    server.registration ||= signupOpen(config);
  }
  return entity(Server, server);
}

async function updateServer(context: RequestContext): Promise<Response> {
  const { userId, storage, permissions, audit } = context;
  const server = await context.optionalBody(Server);
  await permissions.checkAdmin(userId);
  if (!server) {
    throw new NullPointerException('org.traccar.model.Server.getId()', 'server');
  }
  await storage.updateObject(Server, server, { condition: equals('id', server.id) });
  await audit.edit(userId, Server, server.id);
  return entity(Server, { ...server, version: TRACCAR_VERSION });
}

async function geocode({ query, config, server }: RequestContext): Promise<Response> {
  const [latitude, longitude] = [query.double('latitude'), query.double('longitude')];
  if (!config.boolean(Keys.GEOCODER_ENABLE)) {
    throw new RuntimeException('Reverse geocoding is not enabled');
  }
  const address = await server.geocode(latitude, longitude);
  return address === null ? noContent() : jsonText(address);
}

/** Uploaded files replace parts of the web app, like its logo. The host serves them below /override. */
export async function readUploadedFile(context: RequestContext, path: string): Promise<Response> {
  const [row] = await context.tx.select().from(schema.files).where(eq(schema.files.path, path));
  if (!row) return empty(404);
  const response = file(Buffer.from(row.content), row.contentType ?? 'application/octet-stream');
  response.headers.set('Content-Security-Policy', 'sandbox');
  // Each tenant has files of its own at the same address, so nothing between here and the browser may keep them.
  response.headers.set('Cache-Control', 'private, max-age=300');
  response.headers.set('Vary', 'Cookie, Authorization');
  return response;
}

function filePath({ path }: RequestContext): string | null {
  const value = path.string('path')!;
  return value.split('/').includes('..') || value.startsWith('/') || value.length > 256 ? null : value;
}

async function listFiles({ userId, permissions, tx }: RequestContext): Promise<Response> {
  await permissions.checkAdmin(userId);
  const rows = await tx.select({ path: schema.files.path }).from(schema.files).orderBy(asc(schema.files.path));
  return json(rows.map(({ path }) => path).filter((path) => !path.includes('/')));
}

async function uploadFile(context: RequestContext): Promise<Response> {
  const { userId, permissions, tx, request } = context;
  await permissions.checkAdmin(userId);
  const path = filePath(context);
  if (path === null) return empty(400);
  const content = new Uint8Array(await request.arrayBuffer());
  if (content.length > FILE_SIZE_LIMIT) {
    throw new HttpException(413);
  }
  const values = {
    path, content, contentType: request.headers.get('Content-Type')?.slice(0, 128) ?? null, updatedAt: new Date(),
  };
  await tx.insert(schema.files).values(values)
    .onConflictDoUpdate({ target: [schema.files.tenantId, schema.files.path], set: values });
  return empty();
}

async function deleteFile(context: RequestContext): Promise<Response> {
  const { userId, permissions, tx } = context;
  await permissions.checkAdmin(userId);
  const path = filePath(context);
  const deleted = path === null ? [] : await tx.delete(schema.files)
    .where(eq(schema.files.path, path)).returning({ path: schema.files.path });
  return deleted.length > 0 ? noContent() : empty(400);
}

async function adminOnly({ userId, permissions }: RequestContext, reply: () => Response): Promise<Response> {
  await permissions.checkAdmin(userId);
  return reply();
}

async function updateProtocol(context: RequestContext): Promise<Response> {
  const { userId, storage, permissions, config, path, audit } = context;
  const id = path.long('id');
  const change = await context.optionalBody(ProtocolSettings);
  await permissions.checkAdmin(userId);
  if (config.mode === 'saas' && !(await permissions.getUser(userId))?.platformAdmin) {
    // Ports belong to the installation, not to one tenant.
    throw new SecurityException('Administrator access required');
  }
  if (change?.transport != null && !['DISABLED', 'TCP', 'UDP', 'ALL'].includes(change.transport)) {
    throw new BodyException('Cannot deserialize value of type `org.traccar.model.ProtocolSettings$Transport` from '
      + `String "${change.transport}": not one of the values accepted for Enum class: [TCP, DISABLED, UDP, ALL]`);
  }
  const settings = await context.system(async () => {
    const stored = await storage.getById(ProtocolSettings, id);
    if (!stored) {
      throw new NullPointerException('org.traccar.model.ProtocolSettings.setPort(int)', 'settings');
    }
    if (!change) {
      throw new NullPointerException('org.traccar.model.ProtocolSettings.getPort()', 'entity');
    }
    const updated = { ...stored, port: change.port, transport: change.transport };
    await storage.updateObject(ProtocolSettings, updated, {
      columns: { include: ['port', 'transport'] }, condition: equals('protocol', stored.protocol),
    });
    return updated;
  });
  await audit.edit(userId, ProtocolSettings, settings.id);
  return entity(ProtocolSettings, settings);
}

async function listStatistics({ userId, storage, permissions, query }: RequestContext): Promise<Response> {
  const [from, to] = [query.date('from'), query.date('to')];
  await permissions.checkAdmin(userId);
  return entities(Statistics, await storage.getObjects(Statistics, {
    condition: between('captureTime', from, to), order: { column: 'captureTime' },
  }));
}

async function listDeviceStatistics({ userId, storage, permissions, query }: RequestContext): Promise<Response> {
  const [from, to] = [query.date('from'), query.date('to')];
  const selected = query.long('userId') || userId;
  await permissions.checkAdmin(userId);
  if (!to || !from) {
    throw new NullPointerException('java.util.Date.getTime()', to ? 'from' : 'to');
  }
  if (to.getTime() - from.getTime() > DAY_MILLIS) {
    throw new ApiException('java.lang.IllegalArgumentException', 'Time period must not exceed 24 hours');
  }
  const permission = ownedBy(User, selected, Device);
  if (permission.kind !== 'permission') return json([]);
  const rows = await storage.execute<{ id: string; name: string; messages: string }>(sql`
    SELECT device.id, device.name, count(position.id) AS messages FROM tc_devices AS device
    LEFT JOIN tc_positions AS position ON position.deviceid = device.id
      AND position.fixtime BETWEEN ${from.toISOString()} AND ${to.toISOString()}
    WHERE device.id IN (${permissionQuery(permission)}) GROUP BY device.id, device.name ORDER BY device.id`);
  return json(rows.map((row) => ({
    deviceId: Number(row.id), deviceName: row.name, messagesStored: Number(row.messages),
  })));
}

async function listActions({ userId, storage, permissions, query }: RequestContext): Promise<Response> {
  const [from, to] = [query.date('from'), query.date('to')];
  await permissions.checkAdmin(userId);
  const users = await storage.getObjects(User, { columns: { include: ['id', 'email'] } });
  const emails = new Map(users.map(({ id, email }) => [id, email]));
  const actions = await storage.getObjects(Action, {
    condition: between('actionTime', from, to), order: { column: 'actionTime' },
  });
  return entities(Action, actions.map((action) => ({ ...action, userEmail: emails.get(action.userId) ?? null })));
}

async function health(context: RequestContext): Promise<Response> {
  await context.storage.getObject(Server, { order: { column: 'id', limit: 1 } });
  return new Response('OK', { headers: { 'Content-Type': TEXT_TYPE } });
}

export const serverRoutes: Route[] = [
  { method: 'GET', path: '/server', public: true, handle: getServer },
  { method: 'PUT', path: '/server', handle: updateServer },
  { method: 'GET', path: '/server/geocode', handle: geocode },
  { method: 'GET', path: '/server/timezones', handle: async () => json(TIME_ZONES) },
  { method: 'GET', path: '/server/file', handle: listFiles },
  { method: 'POST', path: '/server/file/:path', consumes: ['*/*'], handle: uploadFile },
  { method: 'DELETE', path: '/server/file/:path', handle: deleteFile },
  { method: 'GET', path: '/server/gc', handle: (context) => adminOnly(context, () => empty()) },
  // The API keeps no objects in memory; the cache is in the Rust server.
  { method: 'GET', path: '/server/cache', handle: (context) => adminOnly(context, () => jsonText('')) },
  {
    method: 'POST', path: '/server/reboot',
    handle: (context) => adminOnly(context, () => {
      throw new HttpException(501);
    }),
  },
  {
    method: 'GET', path: '/protocols',
    handle: async ({ storage }) => entities(
      ProtocolSettings, await storage.getObjects(ProtocolSettings, { order: { column: 'protocol' } })),
  },
  { method: 'PUT', path: '/protocols/:id', handle: updateProtocol },
  { method: 'GET', path: '/statistics', handle: listStatistics },
  { method: 'GET', path: '/statistics/devices', handle: listDeviceStatistics },
  { method: 'GET', path: '/audit', handle: listActions },
  { method: 'GET', path: '/health', public: true, produces: TEXT_TYPE, handle: health },
];
