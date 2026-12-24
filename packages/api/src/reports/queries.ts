// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2016 - 2026 Anton Tananaev (anton@traccar.org),
// Copyright 2016 - 2017 Andrey Kunitsyn (andrey@traccar.org), Apache License 2.0. Modified: rewritten in TypeScript.
import { Keys } from '../config/index';
import { getAccessibleDevices } from '../devices';
import { getString } from '../json/attributes';
import {
  create, Device, type Event, Geofence, Maintenance, Position, User,
} from '../model/index';
import type { Model } from '../model/define';
import { and, between, equals, ownedBy } from '../storage/index';
import { userTimeZone } from '../user-settings';
import { averageSpeed, FUEL_EVENTS, has, longOf, odometers, spentFuel, travelled } from './calculations';
import { type CombinedItem, GeofenceItem, type StopItem, SummaryItem, type TripItem } from './items';
import {
  checkPeriodLimit, edgePosition, positionsById, readEvents, type ReportFilter, type ReportSource,
} from './source';
import { TimeZone } from './time-zone';
import { detectStops, detectTrips, geocode, tripSettings } from './trips';

export const accessibleDevices = ({ storage }: ReportSource, { userId, deviceIds, groupIds }: ReportFilter) =>
  getAccessibleDevices(storage, userId, deviceIds, groupIds);

export async function combinedReport(source: ReportSource, filter: ReportFilter): Promise<CombinedItem[]> {
  const { storage, config } = source;
  const { from, to } = filter;
  checkPeriodLimit(config, from, to);
  const items: CombinedItem[] = [];
  for (const device of await accessibleDevices(source, filter)) {
    const events = await readEvents(storage, device.id, from, to);
    // Attributes make up most of a position and are needed for few of them.
    const track = await storage.getObjects(Position, {
      columns: { include: ['id', 'latitude', 'longitude'] },
      condition: and(equals('deviceId', device.id), between('fixTime', from, to)),
      order: { column: 'fixTime' },
    });
    const withEvents = new Set(events.map(({ positionId }) => positionId));
    const matched = track.filter(({ id }) => withEvents.has(id)).map(({ id }) => id);
    const positions = await positionsById(storage, device.id, matched, from, to);
    items.push({
      deviceId: device.id,
      route: track.map(({ longitude, latitude }) => [longitude, latitude]),
      events: events.filter(({ positionId, type }) => positionId > 0 && type !== 'deviceMoving'),
      positions: matched.flatMap((id) => positions.get(id) ?? []),
    });
  }
  return items;
}

export const devicePositions = ({ storage, config }: ReportSource, device: Device, { from, to }: ReportFilter) =>
  storage.getPositions(device.id, from, to, config.number(Keys.REPORT_MAX_POSITIONS));

export async function routeReport(source: ReportSource, filter: ReportFilter): Promise<Position[]> {
  const positions: Position[][] = [];
  for (const device of await accessibleDevices(source, filter)) {
    positions.push(await devicePositions(source, device, filter));
  }
  return positions.flat();
}

/** Looks up geofences or maintenances of a user, each once. */
export class VisibleObjects {
  private readonly found = new Map<number, { name: string | null } | null>();

  constructor(
    private readonly source: ReportSource, private readonly userId: number,
    private readonly model: typeof Geofence | typeof Maintenance,
  ) {}

  /** Null when the user cannot see the object. */
  async find(id: number): Promise<{ name: string | null } | null> {
    if (!this.found.has(id)) {
      const model = this.model as Model;
      const [object] = await this.source.storage.getObjects(model, {
        columns: { include: ['id', 'name'] }, condition: and(equals('id', id), ownedBy(User, this.userId, model)),
      });
      this.found.set(id, object ? { name: object.name as string | null } : null);
    }
    return this.found.get(id)!;
  }
}

/** Selects events by type, and alarms by their kind. */
export function eventFilter(types: readonly string[], alarms: readonly string[]): (event: Event) => boolean {
  if (types.length === 0 || types.includes('allEvents')) return () => true;
  return (event) => types.includes(event.type!)
    && (event.type !== 'alarm' || alarms.length === 0 || alarms.includes(getString(event.attributes, 'alarm') ?? ''));
}

export async function eventsReport(
  source: ReportSource, filter: ReportFilter, types: readonly string[], alarms: readonly string[],
): Promise<Event[]> {
  checkPeriodLimit(source.config, filter.from, filter.to);
  const geofences = new VisibleObjects(source, filter.userId, Geofence);
  const maintenances = new VisibleObjects(source, filter.userId, Maintenance);
  const selected = eventFilter(types, alarms);
  const result: Event[] = [];
  for (const device of await accessibleDevices(source, filter)) {
    for (const event of await readEvents(source.storage, device.id, filter.from, filter.to)) {
      if (!selected(event)) continue;
      if (event.geofenceId > 0 && !await geofences.find(event.geofenceId)) continue;
      if (event.maintenanceId > 0 && !await maintenances.find(event.maintenanceId)) continue;
      result.push(event);
    }
  }
  return result;
}

export async function geofencesReport(
  source: ReportSource, filter: ReportFilter, geofenceIds: readonly number[],
): Promise<GeofenceItem[]> {
  const { from, to } = filter;
  checkPeriodLimit(source.config, from, to);
  const wanted = new Set(geofenceIds);
  const items: GeofenceItem[] = [];
  for (const device of await accessibleDevices(source, filter)) {
    const entered = new Map<number, Date>();
    for (const event of await readEvents(source.storage, device.id, from, to, ['geofenceEnter', 'geofenceExit'])) {
      const { geofenceId } = event;
      if (!wanted.has(geofenceId)) continue;
      if (event.type === 'geofenceEnter') {
        entered.set(geofenceId, event.eventTime!);
        continue;
      }
      const startTime = entered.get(geofenceId);
      entered.delete(geofenceId);
      if (startTime) {
        items.push(create(GeofenceItem, {
          deviceId: device.id, deviceName: device.name, geofenceId, startTime, endTime: event.eventTime,
        }));
      }
    }
  }
  return items.sort((a, b) => a.startTime!.getTime() - b.startTime!.getTime());
}

/** One row for a device and a period, or null without positions. Only short periods have a top speed. */
async function summarize(
  source: ReportSource, device: Device, from: Date, to: Date, fast: boolean,
): Promise<SummaryItem | null> {
  const { storage } = source;
  let first: Position | null;
  let last: Position | null;
  let maxSpeed = 0;
  if (fast) {
    first = await edgePosition(storage, device.id, from, to, false);
    last = first && await edgePosition(storage, device.id, from, to, true);
  } else {
    const positions = await storage.getPositions(device.id, from, to);
    first = positions[0] ?? null;
    last = positions.at(-1) ?? null;
    for (const { speed } of positions) maxSpeed = Math.max(maxSpeed, speed);
  }
  if (!first || !last) return null;

  const { ignoreOdometer } = await tripSettings(source, device);
  const distance = travelled(first, last, ignoreOdometer);
  const hours = has(first, 'hours') && has(last, 'hours')
    ? { startHours: longOf(first, 'hours'), endHours: longOf(last, 'hours') } : { startHours: 0, endHours: 0 };
  const engineHours = hours.endHours - hours.startHours;
  return create(SummaryItem, {
    deviceId: device.id,
    deviceName: device.name,
    distance,
    maxSpeed,
    averageSpeed: engineHours > 0 ? averageSpeed(distance, engineHours) : 0,
    spentFuel: spentFuel(first, last, device, await readEvents(storage, device.id, from, to, FUEL_EVENTS)),
    startTime: first.fixTime,
    endTime: last.fixTime,
    engineHours,
    ...hours,
    ...odometers(first, last, ignoreOdometer),
  });
}

/** The days of a period in a time zone. A day ends in the first moment of the next one, as in Traccar. */
export function* dailyPeriods(zone: TimeZone, from: Date, to: Date): Generator<[Date, Date]> {
  let start = from.getTime();
  const lastDay = zone.startOfDay(to.getTime());
  for (let day = zone.startOfDay(start); day < lastDay; day = zone.startOfDay(start)) {
    const next = zone.addDays(day, 1);
    yield [new Date(start), new Date(next)];
    start = next;
  }
  yield [new Date(start), to];
}

export async function summaryReport(
  source: ReportSource, filter: ReportFilter, daily: boolean,
): Promise<SummaryItem[]> {
  const { permissions, config } = source;
  const { userId, from, to } = filter;
  checkPeriodLimit(config, from, to);
  const zone = new TimeZone(userTimeZone(await permissions.getServer(), (await permissions.getUser(userId))!));
  const fast = Math.floor((to.getTime() - from.getTime()) / 1000) > config.number(Keys.REPORT_FAST_THRESHOLD);
  const periods: [Date, Date][] = daily ? [...dailyPeriods(zone, from, to)] : [[from, to]];

  const items: SummaryItem[] = [];
  for (const device of await accessibleDevices(source, filter)) {
    for (const [start, end] of periods) {
      const item = await summarize(source, device, start, end, fast);
      if (item) items.push(item);
    }
  }
  return items;
}

export async function tripsReport(source: ReportSource, filter: ReportFilter): Promise<TripItem[]> {
  checkPeriodLimit(source.config, filter.from, filter.to);
  const items: TripItem[] = [];
  for (const device of await accessibleDevices(source, filter)) {
    items.push(...await detectTrips(source, device, filter.from, filter.to));
  }
  await geocode(source, items);
  return items;
}

export async function stopsReport(source: ReportSource, filter: ReportFilter): Promise<StopItem[]> {
  checkPeriodLimit(source.config, filter.from, filter.to);
  const items: StopItem[] = [];
  for (const device of await accessibleDevices(source, filter)) {
    items.push(...await detectStops(source, device, filter.from, filter.to));
  }
  await geocode(source, [], items);
  return items;
}
