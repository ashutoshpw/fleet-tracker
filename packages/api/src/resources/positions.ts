// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2015 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in TypeScript.
import { strToU8, zipSync } from 'fflate';
import { Keys } from '../config/index';
import type { RequestContext } from '../context';
import { HttpException, NullPointerException, SilentException } from '../errors';
import { positionsCsv } from '../export/csv';
import { positionsGpx } from '../export/gpx';
import { positionsKml } from '../export/kml';
import { positionFilter } from '../geofence/geometry';
import { Device, Event, Geofence, Position, User } from '../model/index';
import { empty, entities, entity, file, noContent } from '../reply';
import type { Route } from '../route';
import { and, between, equals, ownedBy } from '../storage/index';
import { userTimeZone } from '../user-settings';

async function loadPosition(context: RequestContext, id: number): Promise<Position> {
  const position = await context.storage.getById(Position, id);
  if (!position) {
    throw new NullPointerException('org.traccar.model.Position.getDeviceId()', 'position');
  }
  await context.permissions.checkPermission(Device, context.userId, position.deviceId);
  return position;
}

/** Positions of a period, only those inside the geofence of the request if it names one. */
async function readPositions(
  context: RequestContext, deviceId: number, from: Date, to: Date, limit: number, offset = 0,
): Promise<Position[]> {
  const { storage, userId, query } = context;
  const geofenceId = query.long('geofenceId');
  const geofence = geofenceId === 0 ? null : await storage.getObject(Geofence, {
    condition: and(equals('id', geofenceId), ownedBy(User, userId, Geofence)),
  });
  const positions = await storage.getPositions(deviceId, from, to, limit, offset);
  return geofence ? positions.filter(positionFilter(geofence)) : positions;
}

async function listPositions(context: RequestContext): Promise<Response> {
  const { userId, storage, permissions, query, config } = context;
  const ids = query.longs('id');
  const deviceId = query.long('deviceId');
  const [from, to] = [query.date('from'), query.date('to')];
  const [limit, offset] = [query.int('limit'), query.int('offset')];

  if (ids.length > 0) {
    await permissions.checkRestriction(userId, 'disableReports');
    const positions: Position[] = [];
    for (const id of ids) {
      positions.push(await loadPosition(context, id));
    }
    return entities(Position, positions);
  }
  if (deviceId > 0) {
    await permissions.checkPermission(Device, userId, deviceId);
    if (from && to) {
      await permissions.checkRestriction(userId, 'disableReports');
      return entities(Position, await readPositions(
        context, deviceId, from, to, limit > 0 ? limit : config.number(Keys.REPORT_MAX_POSITIONS), offset));
    }
    const latest = await storage.getLatestPosition(deviceId);
    return entities(Position, latest ? [latest] : []);
  }
  return entities(Position, await storage.getLatestPositions(
    User, userId, config.number(Keys.DATABASE_POSITION_PERIOD)));
}

async function updateBusiness(context: RequestContext): Promise<Response> {
  const { userId, storage, permissions, path, query } = context;
  await permissions.checkRestriction(userId, 'readonly');
  const position = await loadPosition(context, path.long('id'));
  if (query.boolean('business')) {
    position.attributes.business = true;
  } else {
    delete position.attributes.business;
  }
  await storage.updateObject(Position, position, {
    columns: { include: ['attributes'] },
    condition: and(equals('id', position.id), equals('fixTime', position.fixTime)),
  });
  return noContent();
}

async function removePosition(context: RequestContext): Promise<Response> {
  const { userId, storage, permissions, path } = context;
  await permissions.checkRestriction(userId, 'readonly');
  const position = await storage.getById(Position, path.long('id'));
  if (!position) return empty(404);
  await permissions.checkPermission(Device, userId, position.deviceId);
  await storage.removeObjects(Position, and(equals('id', position.id), equals('fixTime', position.fixTime)));
  return noContent();
}

async function removePositions(context: RequestContext): Promise<Response> {
  const { userId, storage, permissions, query } = context;
  const deviceId = query.long('deviceId');
  const [from, to] = [query.date('from'), query.date('to')];
  await permissions.checkPermission(Device, userId, deviceId);
  await permissions.checkRestriction(userId, 'readonly');
  await storage.removeObjects(Position, and(equals('deviceId', deviceId), between('fixTime', from, to)));
  return noContent();
}

interface ExportSource {
  positions: Position[];
  deviceName: string;
  from: Date;
  to: Date;
}

/** Checks access and reads what an export needs. */
async function exportSource(context: RequestContext, missingFrom: () => Error): Promise<ExportSource> {
  const { userId, storage, permissions, query, config } = context;
  const deviceId = query.long('deviceId');
  const [from, to] = [query.date('from'), query.date('to')];
  await permissions.checkPermission(Device, userId, deviceId);
  await permissions.checkRestriction(userId, 'disableReports');
  if (!from || !to) throw missingFrom();
  const device = await storage.getById(Device, deviceId);
  if (!device) {
    throw new NullPointerException('org.traccar.model.Device.getName()', 'device');
  }
  const positions = await readPositions(context, deviceId, from, to, config.number(Keys.REPORT_MAX_POSITIONS));
  return { positions, deviceName: device.name ?? '', from, to };
}

const missingPeriod = () => new SilentException('java.lang.NullPointerException');

async function exportKml(context: RequestContext): Promise<Response> {
  const extension = context.path.string('extension')!;
  const { positions, deviceName, from, to } = await exportSource(context, () => new NullPointerException(
    'java.util.Date.toInstant()', context.query.has('from') ? 'to' : 'from'));
  const kml = positionsKml(deviceName, positions, from, to);
  return extension === 'kmz'
    ? file(zipSync({ 'doc.kml': strToU8(kml) }), 'application/vnd.google-earth.kmz', 'positions.kmz')
    : file(kml, 'application/vnd.google-earth.kml+xml', 'positions.kml');
}

async function exportCsv(context: RequestContext): Promise<Response> {
  const { positions } = await exportSource(context, missingPeriod);
  const server = await context.permissions.getServer();
  const user = await context.permissions.getUser(context.userId);
  return file(positionsCsv(positions, userTimeZone(server, user!)), 'text/csv', 'positions.csv');
}

async function exportGpx(context: RequestContext): Promise<Response> {
  const { positions, deviceName } = await exportSource(context, missingPeriod);
  return file(positionsGpx(deviceName, positions), 'application/gpx+xml', 'positions.gpx');
}

async function getEvent({ storage, permissions, path, userId }: RequestContext): Promise<Response> {
  const event = await storage.getById(Event, path.long('id'));
  if (!event) {
    throw new HttpException(404);
  }
  await permissions.checkPermission(Device, userId, event.deviceId);
  return entity(Event, event);
}

export const positionRoutes: Route[] = [
  { method: 'GET', path: '/positions', handle: listPositions },
  { method: 'DELETE', path: '/positions', handle: removePositions },
  // Traccar declares JSON for the whole resource and answers KML all the same.
  { method: 'GET', path: '/positions/:extension{kml|kmz}', produces: null, handle: exportKml },
  { method: 'GET', path: '/positions/csv', produces: 'text/csv', handle: exportCsv },
  { method: 'GET', path: '/positions/gpx', produces: 'application/gpx+xml', handle: exportGpx },
  { method: 'PUT', path: '/positions/:id/business', handle: updateBusiness },
  { method: 'DELETE', path: '/positions/:id', handle: removePosition },
  { method: 'GET', path: '/events/:id', handle: getEvent },
];
