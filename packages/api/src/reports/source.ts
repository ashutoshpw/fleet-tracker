// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2016 - 2026 Anton Tananaev (anton@traccar.org),
// Copyright 2016 - 2017 Andrey Kunitsyn (andrey@traccar.org), Apache License 2.0. Modified: rewritten in TypeScript.
import { type Config, Keys } from '../config/index';
import { IllegalArgumentException } from '../errors';
import { Event, Position } from '../model/index';
import type { PermissionsService } from '../permissions';
import type { ServerClient } from '../server-client';
import { and, between, type Condition, equals, merge, or, type Storage } from '../storage/index';

/** What reports read from. A RequestContext fits, and jobs build their own. */
export interface ReportSource {
  storage: Storage;
  permissions: PermissionsService;
  config: Config;
  server: ServerClient;
}

export interface ReportFilter {
  userId: number;
  deviceIds: readonly number[];
  groupIds: readonly number[];
  from: Date;
  to: Date;
}

export function checkPeriodLimit(config: Config, from: Date, to: Date): void {
  const limit = config.number(Keys.REPORT_PERIOD_LIMIT) * 1000;
  if (limit > 0 && to.getTime() - from.getTime() > limit) {
    throw new IllegalArgumentException('Time period exceeds the limit');
  }
}

/** Events of a device in a period, oldest first, of some types when any are given. */
export function readEvents(
  storage: Storage, deviceId: number, from: Date, to: Date, types: readonly string[] = [],
): Promise<Event[]> {
  const conditions: Condition[] = [equals('deviceId', deviceId), between('eventTime', from, to)];
  if (types.length > 0) conditions.push(types.map((type) => equals('type', type)).reduce(or));
  return storage.getObjects(Event, { condition: merge(conditions), order: { column: 'eventTime' } });
}

/** The first or the last position of a period. */
export function edgePosition(
  storage: Storage, deviceId: number, from: Date, to: Date, last: boolean,
): Promise<Position | null> {
  return storage.getObject(Position, {
    condition: and(equals('deviceId', deviceId), between('fixTime', from, to)),
    order: { column: 'fixTime', descending: last, limit: 1 },
  });
}

const DAY = 86_400_000;
const CHUNK = 200;

/**
 * Positions of a device by id. Most were recorded around the period, and looking there first keeps
 * the database from searching every partition.
 */
export async function positionsById(
  storage: Storage, deviceId: number, ids: Iterable<number>, from: Date, to: Date,
): Promise<Map<number, Position>> {
  const found = new Map<number, Position>();
  const read = async (wanted: number[], period: Condition[]) => {
    for (let start = 0; start < wanted.length; start += CHUNK) {
      const positions = await storage.getObjects(Position, {
        condition: merge([
          equals('deviceId', deviceId), ...period,
          wanted.slice(start, start + CHUNK).map((id) => equals('id', id)).reduce(or),
        ]),
      });
      for (const position of positions) found.set(position.id, position);
    }
  };
  const wanted = [...new Set(ids)].filter((id) => id > 0);
  await read(wanted, [between('fixTime', new Date(from.getTime() - DAY), new Date(to.getTime() + DAY))]);
  await read(wanted.filter((id) => !found.has(id)), []);
  return found;
}
