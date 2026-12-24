// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2016 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: ReportUtilsTest rewritten in TypeScript as tables.
import { describe, expect, test } from 'bun:test';
import { Config } from '../../src/config/index';
import { create, Device, Event, Position } from '../../src/model/index';
import { spentFuel, travelled } from '../../src/reports/calculations';
import type { ReportSource } from '../../src/reports/source';
import { detectStops, detectTrips } from '../../src/reports/trips';
import { ServerClient } from '../../src/server-client';

/** Minute, speed and total distance. */
type Row = readonly [minute: number, speed: number, totalDistance: number];

const START = Date.parse('2016-01-01T00:00:00Z');
const minute = (value: number) => new Date(START + value * 60_000);

const positionsOf = (rows: readonly Row[], ignition: Record<number, boolean> = {}) =>
  rows.map(([time, speed, totalDistance], index) => create(Position, {
    id: index + 1, fixTime: minute(time), deviceTime: minute(time), valid: true, speed,
    attributes: { motion: speed > 0, totalDistance, ...(index in ignition ? { ignition: ignition[index] } : {}) },
  }));

const deviceWith = (
  minimalTripDistance: number, minimalTripDuration: number, minimalParkingDuration: number, useIgnition = false,
) => create(Device, {
  attributes: {
    'report.trip.minimalTripDistance': minimalTripDistance, 'report.trip.minimalTripDuration': minimalTripDuration,
    'report.trip.minimalParkingDuration': minimalParkingDuration, 'report.trip.minimalNoDataDuration': 900,
    'report.trip.useIgnition': useIgnition,
  },
});

/** A source that has the given positions and nothing else. */
const sourceOf = (positions: Position[], newLogic = false): ReportSource => ({
  storage: { getPositions: async () => positions, getObjects: async () => [], getObject: async () => null },
  config: new Config({ REPORT_TRIP_NEW_LOGIC: String(newLogic) }),
  server: new ServerClient(null, null),
} as unknown as ReportSource);

const SIMPLE: Row[] = [[0, 0, 0], [1, 0, 0], [2, 10, 0], [3, 10, 1000], [4, 10, 2000], [5, 0, 3000], [15, 0, 3000], [25, 0, 3000]];
const FLUCTUATION: Row[] = [[0, 0, 0], [1, 0, 0], [2, 10, 0], [3, 10, 1000], [4, 10, 2000], [5, 10, 3000], [6, 10, 4000],
  [7, 0, 5000], [8, 10, 6000], [9, 0, 7000], [19, 0, 7000], [29, 0, 7000]];
const GAP: Row[] = [[0, 7, 100], [1, 7, 300], [2, 5, 500], [3, 5, 600], [4, 3, 700], [23, 2, 700], [24, 5, 800], [25, 5, 900]];

const times = (items: readonly { startTime: Date | null; endTime: Date | null }[]) =>
  items.map(({ startTime, endTime }) => [startTime, endTime].map((time) => (time!.getTime() - START) / 60_000));

describe('trips by motion', () => {
  const trips = (rows: Row[], device: Device, ignition?: Record<number, boolean>) =>
    detectTrips(sourceOf(positionsOf(rows, ignition)), device, minute(0), minute(60));

  test.each([
    ['simple', SIMPLE, deviceWith(500, 300, 180), undefined, [2, 5], 32.4, 10, 3000],
    ['with ignition', SIMPLE, deviceWith(500, 300, 180, true), { 5: false }, [2, 5], 32.4, 10, 3000],
    ['with short stops', FLUCTUATION, deviceWith(500, 300, 180), undefined, [2, 9], 32.4, 10, 7000],
    ['ended by a gap', GAP, deviceWith(500, 200, 200), undefined, [0, 4], 4.86, 7, 600],
  ] as const)('%s', async (_, rows, device, ignition, period, averageSpeed, maxSpeed, distance) => {
    const [trip] = await trips([...rows], device, ignition);
    expect(times([trip!])).toEqual([[...period]]);
    expect(trip!.duration).toBe((period[1] - period[0]) * 60_000);
    expect(trip!.averageSpeed).toBeCloseTo(averageSpeed, 1);
    expect(trip!.maxSpeed).toBe(maxSpeed);
    expect(trip!.distance).toBe(distance);
  });
});

describe('stops by motion', () => {
  const flat = (...speeds: number[]): Row[] => speeds.map((speed, index) => [index, speed, 0]);

  test.each([
    ['simple', SIMPLE, deviceWith(500, 300, 180), undefined, [[0, 2], [5, 25]]],
    ['with ignition', SIMPLE, deviceWith(500, 300, 180, true), { 5: false }, [[0, 2], [5, 25]]],
    ['with fluctuation', FLUCTUATION, deviceWith(500, 300, 180), undefined, [[0, 2], [9, 29]]],
    ['stops only', flat(0, 0, 1, 0, 1, 0), deviceWith(500, 300, 200), undefined, [[0, 5]]],
    ['a trip that is cut off', flat(0, 0, 0, 0, 1, 2), deviceWith(500, 300, 200), undefined, [[0, 5]]],
    ['after a trip', [[0, 2, 0], [1, 1, 0], [2, 0, 0], [12, 0, 0], [22, 0, 0], [32, 0, 0]] as Row[], deviceWith(500, 300, 200),
      undefined, [[2, 32]]],
    ['always moving', flat(5, 5, 3, 5, 5, 5), deviceWith(500, 300, 200), undefined, []],
    ['by a gap', GAP, deviceWith(500, 200, 200), undefined, [[4, 25]]],
  ])('%s', async (_, rows, device, ignition, expected) => {
    const source = sourceOf(positionsOf(rows, ignition));
    expect(times(await detectStops(source, device, minute(0), minute(60)))).toEqual(expected);
  });
});

test('trips by distance follow the ignition when the device is set up for it', async () => {
  const positions = positionsOf([[0, 0, 0], [1, 0, 0], [2, 0, 0]], { 0: true, 1: true, 2: false });
  const trips = await detectTrips(sourceOf(positions, true), deviceWith(500, 300, 180, true), minute(0), minute(60));
  expect(times(trips)).toEqual([[0, 2]]);
});

describe('distance and fuel', () => {
  const at = (time: number, attributes: Record<string, number>) => create(Position, { fixTime: minute(time), attributes });

  test('the odometer wins unless it is ignored', () => {
    const [first, last] = [at(0, { totalDistance: 500, odometer: 50_000 }), at(1, { totalDistance: 700, odometer: 51_000 })];
    expect(travelled(first, last, false)).toBe(1000);
    expect(travelled(first, last, true)).toBe(200);
    expect(travelled(at(0, { totalDistance: 500 }), last, false)).toBe(200);
  });

  test.each([
    [{}, {}, {}, 0],
    [{ fuel: 0.7 }, { fuel: 0.5 }, {}, 0.2],
    [{ fuelUsed: 10 }, { fuelUsed: 15 }, {}, 5],
    [{ fuelLevel: 80 }, { fuelLevel: 60 }, { fuelCapacity: 100 }, 20],
    [{ fuelLevel: 80 }, { fuelLevel: 60 }, {}, 0],
  ] as [Record<string, number>, Record<string, number>, Record<string, number>, number][])(
    'from %p to %p', (first, last, attributes, expected) => {
      expect(spentFuel(at(0, first), at(1, last), create(Device, { attributes }), [])).toBeCloseTo(expected, 9);
    });

  test('filling up and theft do not count as used', () => {
    const change = (type: string, time: number, before: number, after: number) =>
      create(Event, { type, eventTime: minute(time), attributes: { before, after } });
    const events = [
      change('deviceFuelDrop', 20, 50, 30), change('deviceFuelIncrease', 40, 30, 55), change('deviceFuelIncrease', 90, 0, 500),
    ];
    expect(spentFuel(at(0, { fuel: 50 }), at(60, { fuel: 50 }), create(Device), events)).toBe(5);
  });
});
