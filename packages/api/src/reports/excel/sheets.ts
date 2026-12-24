// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2016 - 2026 Anton Tananaev (anton@traccar.org),
// Copyright 2016 - 2017 Andrey Kunitsyn (andrey@traccar.org), Apache License 2.0.
// Modified: report providers and the expressions of templates/export/*.xlsx, rewritten in TypeScript.
import type { Attributes } from '../../json/attributes';
import { Device, Geofence, Group, Maintenance, User } from '../../model/index';
import { ownedBy } from '../../storage/index';
import { userSetting, userTimeZone } from '../../user-settings';
import type { StopItem, SummaryItem, TripItem } from '../items';
import {
  accessibleDevices, devicePositions, eventFilter, summaryReport, VisibleObjects,
} from '../queries';
import { checkPeriodLimit, positionsById, readEvents, type ReportFilter, type ReportSource } from '../source';
import { TimeZone } from '../time-zone';
import { detectStops, detectTrips, geocode } from '../trips';
import { formatDay, formatFixed, formatTime, javaText } from './format';
import layouts from './layouts.json';
import { type CellValue, type Layout, type Link, type Sheet, writeWorkbook } from './workbook';

type Row = Record<string, CellValue>;
type Workbook = Uint8Array<ArrayBuffer>;

const DAY = 86_400_000;

/** How the user wants to read values. */
class Texts {
  private constructor(
    readonly zone: TimeZone, private readonly distanceUnit: string, private readonly speedUnit: string,
    private readonly volumeUnit: string,
  ) {}

  static async load({ permissions }: ReportSource, userId: number): Promise<Texts> {
    const server = await permissions.getServer();
    const user = (await permissions.getUser(userId))!;
    return new Texts(
      new TimeZone(userTimeZone(server, user)), userSetting(server, user, 'distanceUnit') ?? 'km',
      userSetting(server, user, 'speedUnit') ?? 'kn', userSetting(server, user, 'volumeUnit') ?? 'ltr');
  }

  time = (date: Date | null) => formatTime(date, this.zone);
  day = (date: Date | null) => formatDay(date, this.zone);

  period = (from: Date, to: Date) => `${this.time(from)} - ${this.time(to)}`;

  distance(metres: number): string {
    if (this.distanceUnit === 'mi') return `${formatFixed(metres * 0.000621371, 1)} mi`;
    if (this.distanceUnit === 'nmi') return `${formatFixed(metres * 0.000539957, 1)} nmi`;
    return `${formatFixed(metres * 0.001, 1)} km`;
  }

  speed(knots: number): string {
    if (this.speedUnit === 'kmh') return `${formatFixed(knots * 1.852, 1)} km/h`;
    if (this.speedUnit === 'mph') return `${formatFixed(knots * 1.15078, 1)} mph`;
    return `${formatFixed(knots, 1)} kn`;
  }

  speedIfAny = (knots: number) => (knots > 0 ? this.speed(knots) : '');

  volumeIfAny(litres: number): string {
    if (!(litres > 0)) return '';
    if (this.volumeUnit === 'impGal') return `${formatFixed(litres / 4.546, 1)} Imp. Gal`;
    if (this.volumeUnit === 'usGal') return `${formatFixed(litres / 3.785, 1)} U.S. Gal`;
    return `${formatFixed(litres, 1)} l`;
  }
}

/** Excel shows a fraction of a day as a duration. */
const durationIfAny = (millis: number) => (millis > 0 ? millis / DAY : '');

function place(latitude: number, longitude: number, address: string | null): Link {
  const [lat, lon] = [formatFixed(latitude, 6), formatFixed(longitude, 6)];
  return {
    url: `https://www.openstreetmap.org/?mlat=${lat}&mlon=${lon}#map=16/${lat}/${lon}`,
    text: address ?? `${lat}°, ${lon}°`,
  };
}

const attributesText = (attributes: Attributes) =>
  javaText(attributes).replaceAll(',', ' ').replace(/[{}"]/g, '');

const MAX_SHEET_NAME = 31;

/** Apache POI's rule for names that Excel accepts. */
function safeSheetName(name: string | null): string {
  if (name === null) return 'null';
  if (name === '') return 'empty';
  const text = name.slice(0, MAX_SHEET_NAME).replace(/[\u0000\u0003:\\*?/[\]]/g, ' ');
  return text.replace(/^'|'$/g, ' ');
}

/**
 * Names for the sheets of devices. Traccar numbers equal names in the route report only; elsewhere it
 * writes devices of the same name over each other. Fleet keeps them apart everywhere.
 */
class SheetNames {
  private readonly counts = new Map<string, number>();
  private readonly used = new Set<string>();

  next(deviceName: string | null): string {
    const key = deviceName ?? 'null';
    const count = (this.counts.get(key) ?? 0) + 1;
    this.counts.set(key, count);
    let name = safeSheetName(count > 1 ? `${key}-${count}` : deviceName);
    for (let suffix = 2; this.used.has(name.toLowerCase()); suffix += 1) {
      const end = `-${suffix}`;
      name = safeSheetName(key).slice(0, MAX_SHEET_NAME - end.length) + end;
    }
    this.used.add(name.toLowerCase());
    return name;
  }
}

/** A workbook with one sheet for each device. */
async function deviceSheets(
  source: ReportSource, devices: readonly Device[], { from, to }: ReportFilter, layout: Layout, texts: Texts,
  rows: (device: Device) => Promise<Iterable<Row>>,
): Promise<Workbook> {
  const names = new SheetNames();
  const groups = new Map<number, string | null>();
  const period = texts.period(from, to);
  const sheets: Sheet[] = [];
  for (const device of devices) {
    const { groupId } = device;
    if (groupId > 0 && !groups.has(groupId)) {
      const group = await source.storage.getById(Group, groupId);
      groups.set(groupId, group ? group.name : '');
    }
    sheets.push({
      name: names.next(device.name),
      header: { B4: device.name, B5: groupId > 0 ? groups.get(groupId)! : '', B6: period },
      items: await rows(device),
    });
  }
  // Traccar then writes a file without sheets, which no program opens.
  if (sheets.length === 0) sheets.push({ name: 'Report', header: { B6: period }, items: [] });
  return writeWorkbook(layout, sheets);
}

export async function routeWorkbook(source: ReportSource, filter: ReportFilter): Promise<Workbook> {
  const texts = await Texts.load(source, filter.userId);
  return deviceSheets(source, await accessibleDevices(source, filter), filter, layouts.route, texts, async (device) =>
    (await devicePositions(source, device, filter)).map((position) => ({
      A: position.valid,
      B: texts.time(position.fixTime),
      C: position.latitude,
      D: position.longitude,
      E: position.altitude,
      F: texts.speed(position.speed),
      G: place(position.latitude, position.longitude, position.address),
      H: attributesText(position.attributes),
    })));
}

export async function eventsWorkbook(
  source: ReportSource, filter: ReportFilter, types: readonly string[], alarms: readonly string[],
): Promise<Workbook> {
  const { from, to, userId } = filter;
  checkPeriodLimit(source.config, from, to);
  const texts = await Texts.load(source, userId);
  const geofences = new VisibleObjects(source, userId, Geofence);
  const maintenances = new VisibleObjects(source, userId, Maintenance);
  const selected = eventFilter(types, alarms);
  return deviceSheets(source, await accessibleDevices(source, filter), filter, layouts.events, texts, async (device) => {
    const events = (await readEvents(source.storage, device.id, from, to)).filter(selected);
    const positions = await positionsById(source.storage, device.id, events.map(({ positionId }) => positionId), from, to);
    const rows: Row[] = [];
    for (const event of events) {
      const geofence = event.geofenceId ? await geofences.find(event.geofenceId) : undefined;
      const maintenance = !event.geofenceId && event.maintenanceId ? await maintenances.find(event.maintenanceId) : undefined;
      if (geofence === null || maintenance === null) continue;
      const position = positions.get(event.positionId);
      rows.push({
        A: texts.time(event.eventTime),
        B: event.type,
        C: geofence?.name ?? null,
        D: maintenance?.name ?? null,
        E: position ? place(position.latitude, position.longitude, position.address) : '',
        F: attributesText(event.attributes),
      });
    }
    return rows;
  });
}

export async function tripsWorkbook(source: ReportSource, filter: ReportFilter): Promise<Workbook> {
  const { from, to } = filter;
  checkPeriodLimit(source.config, from, to);
  const texts = await Texts.load(source, filter.userId);
  const all: TripItem[] = [];
  const byDevice = new Map<number, TripItem[]>();
  const devices = await accessibleDevices(source, filter);
  for (const device of devices) {
    const trips = await detectTrips(source, device, from, to);
    byDevice.set(device.id, trips);
    all.push(...trips);
  }
  await geocode(source, all);
  return deviceSheets(source, devices, filter, layouts.trips, texts, async (device) => byDevice.get(device.id)!.map((trip) => ({
    A: texts.time(trip.startTime),
    B: place(trip.startLat, trip.startLon, trip.startAddress),
    // The space stands in Traccar's template.
    C: `${texts.distance(trip.startOdometer)} `,
    D: texts.time(trip.endTime),
    E: place(trip.endLat, trip.endLon, trip.endAddress),
    F: texts.distance(trip.endOdometer),
    G: trip.duration / DAY,
    H: texts.distance(trip.distance),
    I: texts.speedIfAny(trip.maxSpeed),
    J: texts.speed(trip.averageSpeed),
    K: texts.volumeIfAny(trip.spentFuel),
    L: trip.driverName && trip.driverName !== 'false' ? trip.driverName : trip.driverUniqueId,
  })));
}

export async function stopsWorkbook(source: ReportSource, filter: ReportFilter): Promise<Workbook> {
  const { from, to } = filter;
  checkPeriodLimit(source.config, from, to);
  const texts = await Texts.load(source, filter.userId);
  const all: StopItem[] = [];
  const byDevice = new Map<number, StopItem[]>();
  const devices = await accessibleDevices(source, filter);
  for (const device of devices) {
    const stops = await detectStops(source, device, from, to);
    byDevice.set(device.id, stops);
    all.push(...stops);
  }
  await geocode(source, [], all);
  return deviceSheets(source, devices, filter, layouts.stops, texts, async (device) => byDevice.get(device.id)!.map((stop) => ({
    A: texts.time(stop.startTime),
    B: place(stop.latitude, stop.longitude, stop.address),
    C: texts.distance(stop.startOdometer),
    D: texts.time(stop.endTime),
    E: stop.duration / DAY,
    F: durationIfAny(stop.engineHours),
    G: texts.volumeIfAny(stop.spentFuel),
  })));
}

export async function summaryWorkbook(source: ReportSource, filter: ReportFilter, daily: boolean): Promise<Workbook> {
  const items = await summaryReport(source, filter, daily);
  const texts = await Texts.load(source, filter.userId);
  const row = (item: SummaryItem): Row => ({
    A: item.deviceName,
    C: texts.day(item.startTime),
    D: texts.distance(item.distance),
    E: texts.distance(item.startOdometer),
    F: texts.distance(item.endOdometer),
    G: texts.speedIfAny(item.maxSpeed),
    H: texts.speedIfAny(item.averageSpeed),
    I: durationIfAny(item.engineHours),
    J: texts.volumeIfAny(item.spentFuel),
  });
  return writeWorkbook(layouts.summary, [{
    name: 'Summary', header: { B4: texts.period(filter.from, filter.to) }, items: items.map(row),
  }]);
}

export async function devicesWorkbook(source: ReportSource, userId: number): Promise<Workbook> {
  const { storage } = source;
  const texts = await Texts.load(source, userId);
  const addresses = new Map((await storage.getLatestPositions(User, userId))
    .map(({ deviceId, address }) => [deviceId, address]));
  const devices = await storage.getObjects(Device, { condition: ownedBy(User, userId, Device) });
  return writeWorkbook(layouts.devices, [{
    // The name of the sheet in Traccar's file.
    name: 'template',
    header: {},
    items: devices.map((device) => ({
      A: device.name,
      B: device.uniqueId,
      C: device.phone,
      D: device.model,
      E: device.contact,
      F: device.status,
      G: texts.time(device.lastUpdate),
      H: addresses.get(device.id) ?? null,
    })),
  }]);
}
