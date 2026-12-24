// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2016 - 2026 Anton Tananaev (anton@traccar.org),
// Copyright 2016 - 2017 Andrey Kunitsyn (andrey@traccar.org), Apache License 2.0. Modified: rewritten in TypeScript.
import { distance } from '../geofence/distance';
import { getBoolean, getNumber } from '../json/attributes';
import type { Position } from '../model/index';

/** Start or end of a movement, at a position. */
export interface MotionEvent {
  moving: boolean;
  positionId: number;
}

const time = (position: Position): number => position.fixTime!.getTime();

export interface TripSettings {
  minimalTripDistance: number;
  /** Durations are milliseconds. */
  minimalTripDuration: number;
  minimalParkingDuration: number;
  minimalNoDataDuration: number;
  useIgnition: boolean;
  ignoreOdometer: boolean;
}

/** Movement by the motion attribute: the logic behind `report.trip.newLogic` = false. */
export class MotionDetector {
  private streak: boolean;
  private moving: boolean;
  private pending: { positionId: number; time: number; distance: number } | null = null;

  constructor(first: Position, private readonly settings: TripSettings) {
    this.streak = getBoolean(first.attributes, 'motion');
    this.moving = this.streak;
  }

  update(last: Position | null, position: Position): MotionEvent[] {
    const { settings } = this;
    if (last && time(position) - time(last) >= settings.minimalNoDataDuration && this.streak) {
      this.streak = false;
      this.moving = false;
      this.pending = null;
      return [{ moving: false, positionId: last.id }];
    }

    const moving = getBoolean(position.attributes, 'motion');
    const totalDistance = getNumber(position.attributes, 'totalDistance');
    if (this.moving !== moving) {
      this.moving = moving;
      this.pending = this.streak === moving
        ? null : { positionId: position.id, time: time(position), distance: totalDistance };
      return [];
    }
    if (!this.pending) return [];

    const duration = time(position) - this.pending.time;
    const ignitionOff = settings.useIgnition && 'ignition' in position.attributes
      && !getBoolean(position.attributes, 'ignition');
    const confirmed = moving
      ? duration >= settings.minimalTripDuration
        || totalDistance - this.pending.distance >= settings.minimalTripDistance
      : duration >= settings.minimalParkingDuration || ignitionOff;
    if (!confirmed) return [];
    const { positionId } = this.pending;
    this.streak = moving;
    this.pending = null;
    return [{ moving, positionId }];
  }
}

const MIN_LEG_DURATION = 1000;

export interface DistanceSettings {
  minDistance: number;
  /** Durations are milliseconds. */
  minDuration: number;
  stopGap: number;
  useIgnition: boolean;
}

const between = (a: Position, b: Position) => distance(a.latitude, a.longitude, b.latitude, b.longitude);

/** Movement by the distance between positions, or by ignition when the device is set up for it. */
export class DistanceMotionDetector {
  private readonly recent: Position[] = [];
  private moving: boolean;
  /** Position of the last event. */
  private anchor: Position;

  constructor(first: Position, private readonly settings: DistanceSettings) {
    this.moving = DistanceMotionDetector.initial(first, settings.useIgnition);
    this.anchor = first;
  }

  static initial({ attributes }: Position, useIgnition: boolean): boolean {
    return getBoolean(attributes, useIgnition && 'ignition' in attributes ? 'ignition' : 'motion');
  }

  update(position: Position): MotionEvent[] {
    const events = this.detect(position);
    this.recent.push(position);
    while (this.recent.length > 1 && time(position) - time(this.recent[1]!) >= this.settings.minDuration) {
      this.recent.shift();
    }
    return events;
  }

  private event(moving: boolean, position: Position): MotionEvent {
    this.anchor = position;
    return { moving, positionId: position.id };
  }

  private detect(position: Position): MotionEvent[] {
    const { minDistance, minDuration, stopGap, useIgnition } = this.settings;
    const { recent } = this;

    if (useIgnition && 'ignition' in position.attributes) {
      const ignition = getBoolean(position.attributes, 'ignition');
      if (this.moving === ignition) return [];
      this.moving = ignition;
      return [this.event(ignition, position)];
    }

    const last = recent.at(-1);
    if (!last) return [];
    const minAverageSpeed = minDistance / minDuration;

    const gap = time(position) - time(last);
    const gapDistance = getNumber(position.attributes, 'distance');
    if (gap > stopGap && gapDistance >= minDistance && gap > 0 && gapDistance / gap > minAverageSpeed) {
      const events = this.moving ? [this.event(false, last)] : [];
      events.push(this.event(true, last), this.event(false, position));
      this.moving = false;
      return events;
    }

    if (this.moving) {
      if (recent.some((candidate) => between(candidate, position) >= minDistance)
        || time(position) - time(recent[0]!) < minDuration) return [];
    } else if (between(this.anchor, position) < minDistance) {
      return [];
    }

    this.moving = !this.moving;
    return [this.event(this.moving, this.turningPoint(position, minAverageSpeed))];
  }

  /** Goes back from the position that confirmed a change to the one where it began. */
  private turningPoint(position: Position, minAverageSpeed: number): Position {
    let next = position;
    for (let index = this.recent.length - 1; index >= 0; index -= 1) {
      const candidate = this.recent[index]!;
      if (time(candidate) <= time(this.anchor)) break;
      const duration = time(next) - time(candidate);
      if (duration < MIN_LEG_DURATION) continue;
      const firstStartLeg = this.moving && index === this.recent.length - 1;
      if (!firstStartLeg && (between(candidate, next) / duration > minAverageSpeed) !== this.moving) break;
      next = candidate;
    }
    return next;
  }
}
