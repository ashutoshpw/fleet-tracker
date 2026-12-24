// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
import type { Device, Position } from '@/lib/types';

/** Updates per second above which they are collected and applied together. */
const threshold = 3;
const minInterval = 1500;
const maxInterval = 30000;
/** The interval grows to this many times the time that applying the last batch took. */
const scaleFactor = 1000;

export interface ThrottleTarget {
  updateDevices: (devices: Device[]) => void;
  updatePositions: (positions: Position[]) => void;
}

export interface ThrottleClock {
  now: () => number;
  setTimeout: (callback: () => void, delay: number) => unknown;
  clearTimeout: (handle: unknown) => void;
}

const browserClock: ThrottleClock = {
  now: () => performance.now(),
  setTimeout: (callback, delay) => setTimeout(callback, delay),
  clearTimeout: (handle) => clearTimeout(handle as ReturnType<typeof setTimeout>),
};

/**
 * Live updates pass straight through while there are few of them. When many arrive, they are merged
 * per device and applied in batches, so that a large fleet does not keep the page busy.
 */
export class UpdateThrottle {
  private readonly devices = new Map<number, Device>();
  private readonly positions = new Map<number, Position>();
  private throttled = false;
  private counter = 0;
  private interval = minInterval;
  private timer: unknown = null;

  constructor(
    private readonly target: ThrottleTarget,
    private readonly clock: ThrottleClock = browserClock,
  ) {}

  start(): void {
    if (this.timer === null) {
      this.timer = this.clock.setTimeout(this.tick, this.interval);
    }
  }

  stop(): void {
    this.clock.clearTimeout(this.timer);
    this.timer = null;
    this.throttled = false;
    this.counter = 0;
    this.interval = minInterval;
    this.devices.clear();
    this.positions.clear();
  }

  updateDevices(devices: Device[]): void {
    if (this.admit()) {
      this.target.updateDevices(devices);
    } else {
      devices.forEach((device) => this.devices.set(device.id, device));
    }
  }

  updatePositions(positions: Position[]): void {
    if (this.admit()) {
      this.target.updatePositions(positions);
    } else {
      positions.forEach((position) => this.positions.set(position.deviceId, position));
    }
  }

  private isBusy(): boolean {
    return (this.counter * 1000) / this.interval > threshold;
  }

  private admit(): boolean {
    this.counter += 1;
    if (this.throttled) {
      return false;
    }
    this.throttled = this.isBusy();
    return true;
  }

  private flush(): void {
    const devices = [...this.devices.values()];
    const positions = [...this.positions.values()];
    this.devices.clear();
    this.positions.clear();
    if (devices.length) {
      this.target.updateDevices(devices);
    }
    if (positions.length) {
      this.target.updatePositions(positions);
    }
  }

  private readonly tick = (): void => {
    if (this.throttled) {
      const start = this.clock.now();
      this.flush();
      const elapsed = this.clock.now() - start;
      this.interval = Math.min(Math.max(elapsed * scaleFactor, minInterval), maxInterval);
    }
    this.throttled = this.isBusy();
    this.counter = 0;
    if (!this.throttled) {
      this.interval = minInterval;
    }
    this.timer = this.clock.setTimeout(this.tick, this.interval);
  };
}
