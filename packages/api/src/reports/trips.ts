// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2016 - 2026 Anton Tananaev (anton@traccar.org),
// Copyright 2016 - 2017 Andrey Kunitsyn (andrey@traccar.org), Apache License 2.0. Modified: rewritten in TypeScript.
import { Keys, lookupAttribute, type LookupSource } from '../config/index';
import { getBoolean, getString } from '../json/attributes';
import { create, type Device, Driver, type Event, Group, type Position } from '../model/index';
import { equals } from '../storage/index';
import {
  averageSpeed, FUEL_EVENTS, has, longOf, odometers, spentFuel, travelled,
} from './calculations';
import { StopItem, TripItem } from './items';
import { DistanceMotionDetector, MotionDetector, type MotionEvent, type TripSettings } from './motion';
import { edgePosition, positionsById, readEvents, type ReportSource } from './source';

type Kind = 'trips' | 'stops';

/** The first and last position of a trip or a stop. */
interface Segment {
  first: Position;
  last: Position;
  maxSpeed: number;
}

function settingsOf({ storage, permissions, config }: ReportSource, device: Device): LookupSource {
  return {
    device,
    config,
    group: (id) => storage.getById(Group, id),
    server: () => permissions.getServer(),
  };
}

export async function tripSettings(source: ReportSource, device: Device): Promise<TripSettings> {
  const settings = settingsOf(source, device);
  return {
    minimalTripDistance: await lookupAttribute(settings, Keys.REPORT_TRIP_MINIMAL_TRIP_DISTANCE),
    minimalTripDuration: await lookupAttribute(settings, Keys.REPORT_TRIP_MINIMAL_TRIP_DURATION) * 1000,
    minimalParkingDuration: await lookupAttribute(settings, Keys.REPORT_TRIP_MINIMAL_PARKING_DURATION) * 1000,
    minimalNoDataDuration: await lookupAttribute(settings, Keys.REPORT_TRIP_MINIMAL_NO_DATA_DURATION) * 1000,
    useIgnition: await lookupAttribute(settings, Keys.REPORT_TRIP_USE_IGNITION),
    ignoreOdometer: await lookupAttribute(settings, Keys.REPORT_IGNORE_ODOMETER),
  };
}

/** Goes through every position of the period. */
async function detectFromPositions(
  source: ReportSource, device: Device, from: Date, to: Date, trips: boolean, settings: TripSettings,
): Promise<Segment[]> {
  const positions = await source.storage.getPositions(device.id, from, to);
  const [first] = positions;
  if (!first) return [];

  let initial: boolean;
  let update: (last: Position | null, position: Position) => MotionEvent[];
  if (source.config.boolean(Keys.REPORT_TRIP_NEW_LOGIC)) {
    const lookup = settingsOf(source, device);
    const { useIgnition } = settings;
    const detector = new DistanceMotionDetector(first, {
      minDistance: await lookupAttribute(lookup, Keys.REPORT_TRIP_MIN_DISTANCE),
      minDuration: await lookupAttribute(lookup, Keys.REPORT_TRIP_MIN_DURATION) * 1000,
      stopGap: await lookupAttribute(lookup, Keys.REPORT_TRIP_STOP_GAP) * 1000,
      useIgnition,
    });
    initial = DistanceMotionDetector.initial(first, useIgnition);
    update = (_, position) => detector.update(position);
  } else {
    const detector = new MotionDetector(first, settings);
    initial = getBoolean(first.attributes, 'motion');
    update = (last, position) => detector.update(last, position);
  }

  const events: (MotionEvent & { maxSpeed: number })[] = [];
  const byId = new Map<number, Position>();
  let maxSpeed = 0;
  let last: Position | null = null;
  for (const position of positions) {
    maxSpeed = Math.max(maxSpeed, position.speed);
    byId.set(position.id, position);
    const found = update(last, position);
    if (found.length > 0) {
      for (const event of found) events.push({ ...event, maxSpeed });
      maxSpeed = 0;
    }
    last = position;
  }

  const segments: Segment[] = [];
  let start = initial === trips ? first : null;
  for (const event of events) {
    const position = byId.get(event.positionId) ?? null;
    if (event.moving === trips) {
      start = position;
    } else if (start) {
      if (position) segments.push({ first: start, last: position, maxSpeed: event.maxSpeed });
      start = null;
    }
  }
  if (start) segments.push({ first: start, last: last!, maxSpeed });
  return segments;
}

/** Uses the stored events of movement, for long periods. There is no top speed then. */
async function detectFromEvents(
  source: ReportSource, device: Device, from: Date, to: Date, trips: boolean,
): Promise<Segment[]> {
  const { storage } = source;
  const events = await readEvents(storage, device.id, from, to, ['deviceMoving', 'deviceStopped']);
  const positions = await positionsById(storage, device.id, events.map(({ positionId }) => positionId), from, to);

  const segments: Segment[] = [];
  let start = await edgePosition(storage, device.id, from, to, false);
  if (start && getBoolean(start.attributes, 'motion') !== trips) start = null;
  for (const event of events) {
    const position = positions.get(event.positionId) ?? null;
    if ((event.type === 'deviceMoving') === trips) {
      start = position;
    } else if (start) {
      if (position) segments.push({ first: start, last: position, maxSpeed: 0 });
      start = null;
    }
  }
  if (start) {
    const last = await edgePosition(storage, device.id, from, to, true);
    if (last) segments.push({ first: start, last, maxSpeed: 0 });
  }
  return segments;
}

type DriverNames = Map<string, string | null>;

async function driverName({ storage }: ReportSource, uniqueId: string | null, names: DriverNames): Promise<string | null> {
  if (uniqueId === null) return null;
  if (!names.has(uniqueId)) {
    const driver = await storage.getObject(Driver, { condition: equals('uniqueId', uniqueId) });
    names.set(uniqueId, driver?.name ?? null);
  }
  return names.get(uniqueId)!;
}

async function toTrip(
  source: ReportSource, device: Device, { first, last, maxSpeed }: Segment, ignoreOdometer: boolean,
  fuelEvents: readonly Event[], names: DriverNames,
): Promise<TripItem> {
  const distance = travelled(first, last, ignoreOdometer);
  const duration = last.fixTime!.getTime() - first.fixTime!.getTime();
  const driver = [first, last].find((position) => has(position, 'driverUniqueId'));
  const driverUniqueId = driver ? getString(driver.attributes, 'driverUniqueId') : null;
  return create(TripItem, {
    deviceId: first.deviceId,
    deviceName: device.name,
    business: getBoolean(first.attributes, 'business'),
    startPositionId: first.id,
    startLat: first.latitude,
    startLon: first.longitude,
    startTime: first.fixTime,
    startAddress: first.address,
    endPositionId: last.id,
    endLat: last.latitude,
    endLon: last.longitude,
    endTime: last.fixTime,
    endAddress: last.address,
    distance,
    duration,
    averageSpeed: duration > 0 ? averageSpeed(distance, duration) : 0,
    maxSpeed,
    spentFuel: spentFuel(first, last, device, fuelEvents),
    driverUniqueId,
    driverName: await driverName(source, driverUniqueId, names),
    ...odometers(first, last, ignoreOdometer),
  });
}

function toStop(
  device: Device, { first, last }: Segment, ignoreOdometer: boolean, fuelEvents: readonly Event[],
): StopItem {
  return create(StopItem, {
    deviceId: first.deviceId,
    deviceName: device.name,
    positionId: first.id,
    latitude: first.latitude,
    longitude: first.longitude,
    startTime: first.fixTime,
    address: first.address,
    endTime: last.fixTime,
    duration: last.fixTime!.getTime() - first.fixTime!.getTime(),
    spentFuel: spentFuel(first, last, device, fuelEvents),
    engineHours: has(first, 'hours') && has(last, 'hours') ? longOf(last, 'hours') - longOf(first, 'hours') : 0,
    ...odometers(first, last, ignoreOdometer),
  });
}

async function detect(source: ReportSource, device: Device, from: Date, to: Date, kind: Kind) {
  const seconds = Math.floor((to.getTime() - from.getTime()) / 1000);
  const settings = await tripSettings(source, device);
  const segments = seconds > source.config.number(Keys.REPORT_FAST_THRESHOLD)
    ? await detectFromEvents(source, device, from, to, kind === 'trips')
    : await detectFromPositions(source, device, from, to, kind === 'trips', settings);
  const fuelEvents = segments.length > 0 ? await readEvents(source.storage, device.id, from, to, FUEL_EVENTS) : [];
  return { segments, fuelEvents, ignoreOdometer: settings.ignoreOdometer };
}

export async function detectTrips(source: ReportSource, device: Device, from: Date, to: Date): Promise<TripItem[]> {
  const { segments, fuelEvents, ignoreOdometer } = await detect(source, device, from, to, 'trips');
  const names: DriverNames = new Map();
  const trips: TripItem[] = [];
  for (const segment of segments) {
    trips.push(await toTrip(source, device, segment, ignoreOdometer, fuelEvents, names));
  }
  return trips;
}

export async function detectStops(source: ReportSource, device: Device, from: Date, to: Date): Promise<StopItem[]> {
  const { segments, fuelEvents, ignoreOdometer } = await detect(source, device, from, to, 'stops');
  return segments.map((segment) => toStop(device, segment, ignoreOdometer, fuelEvents));
}

/** Looks up missing addresses, unless the report is long or the server cannot do it. */
export async function geocode(
  { config, server }: ReportSource, trips: readonly TripItem[], stops: readonly StopItem[] = [],
): Promise<void> {
  if (!server.configured || !config.boolean(Keys.GEOCODER_ON_REQUEST)
    || trips.length + stops.length > config.number(Keys.REPORT_GEOCODER_LIMIT)) return;
  const find = (latitude: number, longitude: number) => server.geocode(latitude, longitude).catch(() => null);
  await Promise.all([
    ...trips.map(async (trip) => {
      trip.startAddress ??= await find(trip.startLat, trip.startLon);
      trip.endAddress ??= await find(trip.endLat, trip.endLon);
    }),
    ...stops.map(async (stop) => {
      stop.address ??= await find(stop.latitude, stop.longitude);
    }),
  ]);
}
