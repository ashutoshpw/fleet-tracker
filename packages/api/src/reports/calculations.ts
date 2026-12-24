// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2016 - 2026 Anton Tananaev (anton@traccar.org),
// Copyright 2016 - 2017 Andrey Kunitsyn (andrey@traccar.org), Apache License 2.0. Modified: rewritten in TypeScript.
import { getNumber } from '../json/attributes';
import type { Device, Event, Position } from '../model/index';

const KNOTS_PER_MPS = 1.94384;

export const has = (item: Position | Device, key: string): boolean => key in item.attributes;
export const numberOf = (item: Position | Device | Event, key: string): number => getNumber(item.attributes, key);
export const longOf = (item: Position, key: string): number => Math.trunc(numberOf(item, key));

/** Whether both ends have an odometer value that may be used. */
const usesOdometer = (first: Position, last: Position, ignoreOdometer: boolean): boolean =>
  !ignoreOdometer && numberOf(first, 'odometer') !== 0 && numberOf(last, 'odometer') !== 0;

export function odometers(first: Position, last: Position, ignoreOdometer: boolean) {
  const key = usesOdometer(first, last, ignoreOdometer) ? 'odometer' : 'totalDistance';
  return { startOdometer: numberOf(first, key), endOdometer: numberOf(last, key) };
}

export function travelled(first: Position, last: Position, ignoreOdometer: boolean): number {
  const { startOdometer, endOdometer } = odometers(first, last, ignoreOdometer);
  return endOdometer - startOdometer;
}

/** Knots for metres and milliseconds. */
export const averageSpeed = (metres: number, millis: number): number => ((metres * 1000) / millis) * KNOTS_PER_MPS;

export const FUEL_EVENTS = ['deviceFuelIncrease', 'deviceFuelDrop'];

/** What was filled in or lost between two positions, so that it does not count as used. */
function refuelled(events: readonly Event[], first: Position, last: Position): number {
  let total = 0;
  for (const event of events) {
    const time = event.eventTime!.getTime();
    if (time >= first.fixTime!.getTime() && time <= last.fixTime!.getTime()) {
      total += numberOf(event, 'after') - numberOf(event, 'before');
    }
  }
  return total;
}

export function spentFuel(first: Position, last: Position, device: Device, fuelEvents: readonly Event[]): number {
  const both = (key: string) => has(first, key) && has(last, key);
  if (both('fuelUsed')) {
    return numberOf(last, 'fuelUsed') - numberOf(first, 'fuelUsed');
  }
  if (both('fuel')) {
    return numberOf(first, 'fuel') - numberOf(last, 'fuel') + refuelled(fuelEvents, first, last);
  }
  if (both('fuelLevel') && has(device, 'fuelCapacity')) {
    const litres = ((numberOf(first, 'fuelLevel') - numberOf(last, 'fuelLevel')) / 100) * numberOf(device, 'fuelCapacity');
    return litres + refuelled(fuelEvents, first, last);
  }
  return 0;
}
