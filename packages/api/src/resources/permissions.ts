// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2017 - 2026 Anton Tananaev (anton@traccar.org),
// Copyright 2017 Andrey Kunitsyn (andrey@traccar.org), Apache License 2.0. Modified: rewritten in TypeScript.
import type { RequestContext } from '../context';
import {
  ApiException, BodyException, HttpException, IllegalArgumentException, NullPointerException, NumberFormatException,
} from '../errors';
import { parseBody } from '../json/parser';
import { cannotConstruct, describe } from '../json/reader';
import type { Model } from '../model/define';
import {
  Attribute, Calendar, Command, Device, Driver, Geofence, Group, LinkedDevice, Maintenance, ManagedUser, Notification,
  Order, Point, Report, RevokedToken, Server, User,
} from '../model/index';
import { jsonText, noContent } from '../reply';
import type { Route } from '../route';
import { type Link, linkKey } from '../storage/index';

const MODELS = new Map<string, Model>([
  Attribute, Calendar, Command, Device, Driver, Geofence, Group, LinkedDevice, Maintenance, ManagedUser, Notification,
  Order, Point, Report, RevokedToken, Server, User,
].map((model) => [model.name.toLowerCase(), model as Model]));

/** Kinds of links that have a table. Other pairs fail with the database error that Traccar gives, position included. */
const LINKS: Record<string, readonly string[]> = {
  User: [
    'Attribute', 'Calendar', 'Command', 'Device', 'Driver', 'Geofence', 'Group', 'Maintenance', 'ManagedUser',
    'Notification', 'Order', 'Point', 'Report', 'User',
  ],
  Group: ['Attribute', 'Command', 'Driver', 'Geofence', 'Maintenance', 'Notification', 'Order', 'Report'],
  Device: [
    'Attribute', 'Command', 'Driver', 'Geofence', 'LinkedDevice', 'Maintenance', 'Notification', 'Order', 'Report',
  ],
};

function keyModel(key: string): Model | null {
  if (key.length < 2) {
    throw new ApiException('java.lang.StringIndexOutOfBoundsException',
      `Range [0, ${key.length - 2}) out of bounds for length ${key.length}`);
  }
  return MODELS.get(key.slice(0, -2).toLowerCase()) ?? null;
}

function toLink(owner: Model | null, ownerId: number, property: Model | null, propertyId: number, position: number): Link {
  if (!owner || !property) {
    throw new NullPointerException('java.lang.Class.getSimpleName()', owner ? 'propertyClass' : 'ownerClass');
  }
  if (!LINKS[owner.name]?.includes(property.name)) {
    const table = `tc_${linkKey(owner).slice(0, -2)}_${linkKey(property).slice(0, -2)}`.toLowerCase()
      .replace(/_(managed|linked)/, '_');
    throw new ApiException('org.traccar.storage.StorageException',
      `org.postgresql.util.PSQLException: ERROR: relation "${table}" does not exist\n  Position: ${position}`);
  }
  return { owner, ownerId, property, propertyId };
}

type Members = [string, number | null][];

const LINK_TYPE = 'java.util.LinkedHashMap<java.lang.String,java.lang.Long>';

const cannotDeserialize = (type: string, value: unknown): string =>
  `Cannot deserialize value of type \`${type}\` from ${describe(value)}`;

/** Reads one or more links from the body. The first member is the owner, so their order matters. */
async function readLinks(context: RequestContext, bulk: boolean): Promise<Members[]> {
  const { value, source, offsets } = parseBody(await context.request.text() || 'null');
  if (value === null) {
    throw new NullPointerException(bulk ? 'java.util.List.iterator()' : 'java.util.LinkedHashMap.keySet()',
      bulk ? 'entities' : 'entity');
  }
  const start = source.location(source.text.search(/\S/));
  if (bulk && !Array.isArray(value)) {
    throw new BodyException(cannotDeserialize(`java.util.ArrayList<${LINK_TYPE}>`, value) + start);
  }
  if (!bulk && typeof value === 'string') {
    throw new BodyException(cannotConstruct('java.util.LinkedHashMap', value) + start);
  }
  return (bulk ? value as unknown[] : [value]).map((item, index) => {
    const place = bulk ? `java.util.ArrayList[${index}]` : '';
    if (item === null) {
      throw new NullPointerException('java.util.LinkedHashMap.keySet()', 'entity');
    }
    if (typeof item !== 'object' || Array.isArray(item)) {
      const location = bulk
        ? `${source.location(offsets.get(value as object)!.get(String(index))!)} (through reference chain: ${place})`
        : start;
      throw new BodyException(cannotDeserialize(LINK_TYPE, item) + location);
    }
    return Object.entries(item).map(([key, id]): [string, number | null] => {
      if (id === null || (typeof id === 'string' && id.trim() === '')) return [key, null];
      if (typeof id === 'number') return [key, Math.trunc(id)];
      if (typeof id === 'string' && /^\s*[+-]?\d+\s*$/.test(id)) return [key, Number(id)];
      const problem = typeof id === 'string'
        ? `Cannot deserialize value of type \`java.lang.Long\` from String ${JSON.stringify(id)}: `
          + 'not a valid `java.lang.Long` value'
        : cannotDeserialize('java.lang.Long', id);
      throw new BodyException(`${problem}${source.location(offsets.get(item)!.get(key)!)} (through reference chain: `
        + `${place}${bulk ? '->' : ''}java.util.LinkedHashMap["${key}"])`);
    });
  });
}

function parseLinks(entries: Members[]): Link[] {
  const keysOf = (members: Members) => members.map(([key]) => key).sort().join();
  if (entries.some((members) => keysOf(members) !== keysOf(entries[0]!))) {
    throw new HttpException(400);
  }
  return entries.map((members) => {
    if (members.length !== 2) {
      throw new IllegalArgumentException('Invalid permission');
    }
    const [[ownerKey, ownerId], [propertyKey, propertyId]] = members as [Members[0], Members[0]];
    const [owner, property] = [keyModel(ownerKey), keyModel(propertyKey)];
    if (ownerId === null || propertyId === null) {
      throw new NullPointerException('java.lang.Long.longValue()', 'java.util.Map$Entry.getValue()', true);
    }
    return toLink(owner, ownerId, property, propertyId, 'INSERT INTO '.length + 1);
  });
}

async function checkLink({ permissions, userId }: RequestContext, link: Link): Promise<void> {
  if (await permissions.notAdmin(userId)) {
    await permissions.checkPermission(link.owner, userId, link.ownerId);
    await permissions.checkPermission(link.property, userId, link.propertyId);
  }
}

/** Refuses a link between devices that would close a circle. */
async function checkDeviceHierarchy({ storage }: RequestContext, link: Link): Promise<void> {
  const links = await storage.getLinks({ ...link, ownerId: 0, propertyId: 0 });
  const pending = [link.propertyId];
  const visited = new Set<number>();
  for (let current = pending.pop(); current !== undefined; current = pending.pop()) {
    if (current === link.ownerId) {
      throw new IllegalArgumentException('Device link cycle detected');
    }
    if (!visited.has(current)) {
      visited.add(current);
      pending.push(...links.filter(({ ownerId }) => ownerId === current).map(({ propertyId }) => propertyId));
    }
  }
}

async function addLinks(context: RequestContext, bulk: boolean): Promise<Response> {
  const { userId, storage, permissions, audit } = context;
  const entries = await readLinks(context, bulk);
  await permissions.checkRestriction(userId, 'readonly');
  for (const link of parseLinks(entries)) {
    await checkLink(context, link);
    if (link.owner.name === 'Device' && link.property.name === 'LinkedDevice') {
      await checkDeviceHierarchy(context, link);
    }
    await storage.addLink(link);
    await audit.link(userId, link.owner, link.ownerId, link.property, link.propertyId);
  }
  return noContent();
}

async function removeLinks(context: RequestContext, bulk: boolean): Promise<Response> {
  const { userId, storage, permissions, audit } = context;
  const entries = await readLinks(context, bulk);
  await permissions.checkRestriction(userId, 'readonly');
  for (const link of parseLinks(entries)) {
    await checkLink(context, link);
    await storage.removeLink(link);
    await audit.unlink(userId, link.owner, link.ownerId, link.property, link.propertyId);
  }
  return noContent();
}

async function listLinks(context: RequestContext): Promise<Response> {
  await context.permissions.checkAdmin(context.userId);
  const search = decodeURIComponent(context.url.search.slice(1));
  if (!search) {
    throw new NullPointerException('String.split(String)', 'java.net.URI.getQuery()', true);
  }
  const parameters = search.split('&').map((part) => part.split('='));
  if (parameters.length < 2) {
    throw new ApiException('java.lang.ArrayIndexOutOfBoundsException', 'Index 1 out of bounds for length 1');
  }
  const [[ownerKey = '', ownerText = ''], [propertyKey = '', propertyText = '']] = parameters as [string[], string[]];
  const toId = (text: string) => {
    if (!/^[+-]?\d+$/.test(text)) throw new NumberFormatException(text);
    return Number(text);
  };
  const owner = keyModel(ownerKey);
  const ownerId = toId(ownerText);
  const property = keyModel(propertyKey);
  const propertyId = toId(propertyText);
  if (!owner || !property) {
    throw new NullPointerException('java.lang.Class.getSimpleName()', 'clazz');
  }
  const links = await context.storage.getLinks(
    toLink(owner, ownerId, property, propertyId, 'SELECT 0, p.* FROM '.length + 1));
  return jsonText(`[${links.map((link) =>
    `{"${linkKey(link.owner)}":${link.ownerId},"${linkKey(link.property)}":${link.propertyId}}`).join(',')}]`);
}

export const permissionRoutes: Route[] = [
  { method: 'GET', path: '/permissions', handle: listLinks },
  { method: 'POST', path: '/permissions', handle: (context) => addLinks(context, false) },
  { method: 'DELETE', path: '/permissions', handle: (context) => removeLinks(context, false) },
  { method: 'POST', path: '/permissions/bulk', handle: (context) => addLinks(context, true) },
  { method: 'DELETE', path: '/permissions/bulk', handle: (context) => removeLinks(context, true) },
];
