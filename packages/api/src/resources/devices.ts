// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2015 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in TypeScript.
import type { RequestContext } from '../context';
import { IllegalArgumentException, NullPointerException, SilentException } from '../errors';
import { setDouble } from '../json/attributes';
import { Device, DeviceAccumulators, LinkedDevice, Position, User } from '../model/index';
import { empty, entities, jsonText, noContent } from '../reply';
import type { Route } from '../route';
import { and, equals, ownedBy } from '../storage/index';
import { addObject, listQuery, singleRoutes, visibleObjects } from './objects';

const IMAGE_SIZE_LIMIT = 500_000;

const IMAGE_EXTENSIONS: Record<string, string> = {
  'image/jpeg': 'jpg',
  'image/png': 'png',
  'image/gif': 'gif',
  'image/webp': 'webp',
};

async function listDevices(context: RequestContext): Promise<Response> {
  const { userId, storage, permissions, query } = context;
  const uniqueIds = query.strings('uniqueId');
  const ids = query.longs('id');
  const columns = query.boolean('excludeAttributes') ? { exclude: ['attributes'] } : undefined;

  if (uniqueIds.length > 0 || ids.length > 0) {
    const devices: Device[] = [];
    const visible = ownedBy(User, userId, Device);
    for (const uniqueId of uniqueIds) {
      devices.push(...await storage.getObjects(Device, {
        columns, condition: and(equals('uniqueId', uniqueId), visible),
      }));
    }
    for (const id of ids) {
      devices.push(...await storage.getObjects(Device, { columns, condition: and(equals('id', id), visible) }));
    }
    return entities(Device, devices);
  }

  const conditions = await visibleObjects(context, Device, true);
  const linkedFrom = query.long('deviceId');
  if (linkedFrom > 0) {
    await permissions.checkPermission(Device, userId, linkedFrom);
    conditions.push(ownedBy(Device, linkedFrom, LinkedDevice, { excludeGroups: true }));
  }
  return entities(Device, await storage.getObjects(
    Device, listQuery(context, conditions, ['name', 'uniqueId', 'phone', 'model', 'contact'], 'name')));
}

/** Without a Fleet server there is no live state, so a copied position with the new values is enough. */
async function storeAccumulators({ storage }: RequestContext, position: Position, values: DeviceAccumulators) {
  if (values.totalDistance !== null) setDouble(position.attributes, 'totalDistance', values.totalDistance);
  if (values.hours !== null) position.attributes.hours = values.hours;
  position.serverTime = new Date();
  const positionId = await storage.addObject(Position, position);
  const device = { ...(await storage.getById(Device, position.deviceId))!, positionId, positionTime: position.fixTime };
  await storage.updateObject(Device, device, {
    columns: { include: ['positionId', 'positionTime'] }, condition: equals('id', device.id),
  });
}

async function updateAccumulators(context: RequestContext): Promise<Response> {
  const { userId, storage, permissions, server } = context;
  const values = await context.optionalBody(DeviceAccumulators);
  if (!values) {
    throw new NullPointerException('org.traccar.model.DeviceAccumulators.getDeviceId()', 'entity');
  }
  await permissions.checkPermission(Device, userId, values.deviceId);
  await permissions.checkEditModel(userId, Device, false, false);

  const position = await storage.getLatestPosition(values.deviceId);
  if (!position) {
    throw new SilentException('java.lang.IllegalArgumentException');
  }
  if (server.configured) {
    await server.setAccumulators(values);
  } else {
    await storeAccumulators(context, position, values);
  }
  await context.audit.resetAccumulators(userId, values.deviceId);
  return noContent();
}

async function uploadImage(context: RequestContext): Promise<Response> {
  const { userId, storage, permissions, path, request } = context;
  const id = path.long('id');
  await permissions.checkEditModel(userId, Device, false, false);
  const device = await storage.getObject(Device, {
    condition: and(equals('id', id), ownedBy(User, userId, Device)),
  });
  if (!device) return empty(404);

  const kind = path.string('type')!;
  const type = request.headers.get('Content-Type')?.split(';')[0]?.trim().toLowerCase() ?? '';
  const extension = IMAGE_EXTENSIONS[type];
  if (!extension) {
    throw new IllegalArgumentException('Unsupported image type');
  }
  const content = new Uint8Array(await request.arrayBuffer());
  if (content.length > IMAGE_SIZE_LIMIT) {
    throw new IllegalArgumentException('Image size limit exceeded');
  }
  const file = `${kind === 'image' ? 'device' : kind}.${extension}`;
  await context.server.putMedia(device.uniqueId!, file, content, type);
  return jsonText(file);
}

export const deviceRoutes: Route[] = [
  { method: 'GET', path: '/devices', handle: listDevices },
  { method: 'POST', path: '/devices', handle: (context) => addObject(context, Device) },
  { method: 'PUT', path: '/devices/:id/accumulators', handle: updateAccumulators },
  { method: 'POST', path: '/devices/:id/:type{image|icon}', consumes: ['image/*'], handle: uploadImage },
  ...singleRoutes('/devices', Device),
];
