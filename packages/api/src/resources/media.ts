// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2018 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in TypeScript, content comes from the Rust server.
import type { RequestContext } from '../context';
import { Device } from '../model/index';
import { empty } from '../reply';
import { type Route, TEXT_TYPE } from '../route';
import { equals } from '../storage/index';

/** Passes a file on after its access check, with only the headers that matter. */
function passOn(source: Response, type: string | null): Response {
  const response = new Response(source.body, { headers: { 'Cache-Control': 'private, max-age=60' } });
  const contentType = type ?? source.headers.get('Content-Type');
  if (contentType) response.headers.set('Content-Type', contentType);
  return response;
}

async function getMedia(context: RequestContext): Promise<Response> {
  const { userId, storage, permissions, server, path } = context;
  const uniqueId = path.string('uniqueId')!;
  const device = await storage.getObject(Device, { condition: equals('uniqueId', uniqueId) });
  let response = empty(403);
  if (device) {
    await permissions.checkPermission(Device, userId, device.id);
    const source = await server.getMedia(uniqueId, path.string('file')!);
    response = source ? passOn(source, null) : empty(404);
  }
  // Devices send these files, so a browser must not run anything inside them.
  response.headers.set('Content-Security-Policy', 'sandbox');
  return response;
}

async function getStream(context: RequestContext, file: string, type: string): Promise<Response> {
  const { userId, permissions, server, path } = context;
  const deviceId = path.long('deviceId');
  await permissions.checkPermission(Device, userId, deviceId);
  const source = await server.getStream(deviceId, path.int('channel'), file);
  const response = source ? passOn(source, type) : empty(404);
  response.headers.set('Cache-Control', 'no-store');
  return response;
}

export const mediaRoutes: Route[] = [
  { method: 'GET', path: '/media/:uniqueId/:file', produces: null, handle: getMedia },
  {
    method: 'GET', path: '/stream/:deviceId/:channel/live.m3u8', produces: null, errorType: TEXT_TYPE,
    handle: (context) => getStream(context, 'live.m3u8', 'application/vnd.apple.mpegurl'),
  },
  {
    method: 'GET', path: '/stream/:deviceId/:channel/:segment{[0-9]+\\.ts}', produces: null, errorType: TEXT_TYPE,
    handle: (context) => getStream(context, context.path.string('segment')!, 'video/mp2t'),
  },
];
