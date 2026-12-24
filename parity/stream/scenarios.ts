/** What each device sends. The same seed gives the same positions, apart from the start time. */

import { DEVICES } from './world';

export interface Request {
  /** Query of a GET request, or the body of a JSON one. */
  query?: Record<string, string | number | boolean | (string | number)[]>;
  json?: unknown;
}

/** Positions that arrive together. Both servers sort what comes within three seconds, so a pause follows. */
export type Burst = Request[];

type Random = () => number;

function randomFrom(seed: number): Random {
  let state = seed >>> 0;
  return () => {
    state = (state + 0x6d2b79f5) >>> 0;
    let value = Math.imul(state ^ (state >>> 15), state | 1);
    value ^= value + Math.imul(value ^ (value >>> 7), value | 61);
    return ((value ^ (value >>> 14)) >>> 0) / 4294967296;
  };
}

const round = (value: number, digits: number): number => Number(value.toFixed(digits));

function chunks<T>(items: T[], size: number): T[][] {
  return Array.from({ length: Math.ceil(items.length / size) }, (_, index) => items.slice(index * size, (index + 1) * size));
}

/** Two trips with a stop, through the depot, with everything that causes an event. */
function drive(start: number): Request[] {
  const list: Request[] = [];
  let time = start;
  let latitude = 28.545;
  const add = (seconds: number, speed: number, more: Request['query'] = {}): void => {
    time += seconds;
    latitude += (speed * 0.514444 * seconds) / 111_195;
    list.push({ query: { timestamp: time, lat: round(latitude, 6), lon: 77.25, speed, bearing: speed ? 0 : 180, ...more } });
  };
  add(0, 0, { ignition: false, batt: 90, fuel: 50 });
  add(30, 0, { ignition: true, driverUniqueId: 'driver-a' });
  for (let index = 0; index < 25; index++) add(20, 12 + index, { ignition: true, batt: 90 - index, fuel: 50 - index * 0.1 });
  add(20, 45, { alarm: 'overspeed' });
  add(20, 45, { alarm: 'sos' });
  add(20, 20, { alarm: 'sos' });
  add(20, 0, { ignition: true, fuel: 30, driverUniqueId: 'driver-b' });
  for (let index = 0; index < 14; index++) add(40, 0, { ignition: index < 3, fuel: index < 7 ? 30 : 48, result: index === 5 ? 'done' : 'x' });
  for (let index = 0; index < 25; index++) add(60, 38 - index, { ignition: true, odometer: 100_000 + index * 500 });
  for (let index = 0; index < 8; index++) add(120, 0, { ignition: false });
  return list;
}

/** Runs through areas with speed limits of their own. */
function zones(start: number): Request[] {
  return Array.from({ length: 70 }, (_, index) => ({
    query: {
      timestamp: start + index * 15, lat: round(28.49 + index * 0.0018, 6), lon: 77.25,
      speed: index % 20 < 12 ? 12 + (index % 20) * 4 : 5, heading: 0, altitude: 200 + index, accuracy: index % 7,
    },
  }));
}

function noise(start: number): Burst[] {
  const at = (seconds: number, more: Request['query'] = {}): Request =>
    ({ query: { timestamp: start + seconds, lat: 28.7, lon: 77.1, ...more } });
  return [
    [at(0), at(10, { valid: false }), at(20, { valid: 'true', lat: 28.7001 }), at(20, { lat: 28.7001 }), at(30, { lat: 0, lon: 0 })],
    // Older than the latest one, also in the wrong order.
    [at(15, { lat: 28.69 }), at(5, { lat: 28.68 }), at(40, { lat: 28.701 }), at(35, { lat: 28.7005, speed: 10 })],
    [
      at(50, { hdop: 1.25, note: 'snow', rain: true, dry: false, count: 7, big: 12345678901, tiny: 0.000001 }),
      at(55, { city: 'Zürich \u{1F69A}', empty: '', quote: 'a"b\\c', tag: '<b>&', plus: '+5', hex: '0x1F', exp: '1e3', nan: 'NaN' }),
      at(60, { cell: '262,1,100,2000,-80' }),
      at(65, { cell: ['262,1,100,2000', '262,1,101,2001,-90'], wifi: ['aa-bb-cc-dd-ee-ff,-50', '11:22:33:44:55:66,-70'] }),
      // Without coordinates the last place is repeated.
      { query: { timestamp: start + 70, batt: 55.5 } },
      { query: { timestamp: start + 75, cell: '262,1,100,2000,-80' } },
      { query: { timestamp: String((start + 80) * 1000), location: '28.71,77.11', altitude: -12.5, accuracy: 3000 } },
      { query: { timestamp: new Date((start + 85) * 1000).toISOString(), lat: '28.711', lon: '77.111', bearing: 359.9 } },
      { query: { timestamp: '2024-02-29 12:30:45', lat: -28.7, lon: -77.1, charge: true, charging: 'yes' } },
      at(90, { lat: 91 }), at(91, { lat: 'x' }), at(92, { lon: -180 }), at(93, { lon: 180, lat: -90 }),
      at(95, { alarm: 'sos,lowBattery' }), at(96, { alarm: 'unknownAlarm' }), at(97, { alarm: '' }),
      at(98, { speed: -5 }), at(99, { speed: 1e6 }), at(100, { id2: 'x', io1: 5, in2: true, event: 21, archive: true }),
    ],
    [at(-86_400 * 40), at(86_400 * 3, { lat: 28.8 }), at(110, { lat: 28.7 }), at(120, { lat: 28.7002 })],
  ];
}

function filtered(start: number): Burst[] {
  const at = (seconds: number, more: Request['query'] = {}): Request =>
    ({ query: { timestamp: start + seconds, lat: 28.6, lon: 77, ...more } });
  return [
    [at(0), at(0), at(10, { lat: 0, lon: 0 }), at(20, { valid: false }), at(30, { lat: 28.601 })],
    [at(30, { lat: 28.601 }), at(30, { lat: 28.602 }), at(31, { lat: 29.9 }), at(60, { lat: 28.605, speed: 20 }), at(20, { lat: 28.6005 })],
  ];
}

function json(start: number): Request[] {
  return Array.from({ length: 40 }, (_, index) => {
    const moving = index % 13 > 2;
    return {
      json: {
        location: {
          timestamp: new Date((start + index * 45) * 1000).toISOString(),
          coords: {
            latitude: round(28.49 + index * 0.003, 6), longitude: 77.25, speed: moving ? 6.5 + index / 10 : -1,
            heading: index === 4 ? -1 : 12.5, accuracy: 5 + index, altitude: 210.4,
          },
          ...(index % 3 === 0 && { is_moving: moving, odometer: 1000 + index * 300 }),
          ...(index % 4 === 0 && { battery: { level: index === 8 ? -1 : 0.57, is_charging: index % 8 === 0 } }),
          ...(index % 5 === 0 && { event: 'motionchange', activity: { type: 'in_vehicle', confidence: 90 } }),
          ...(index === 7 && { alarm: 'sos', extras: { alarm: 'other', number: 5, share: 2.5, flag: true, text: 'hi' } }),
          ...(index === 9 && { mock: true }),
        },
      },
    };
  });
}

function random(start: number, seed: number, count: number): Burst[] {
  const next = randomFrom(seed);
  const pick = <T>(items: T[]): T => items[Math.floor(next() * items.length)] as T;
  let [time, latitude, longitude, speed, ignition, battery] = [start, 28.54, 77.24, 0, false, 100];
  const list: Request[] = [];
  while (list.length < count) {
    time += pick([1, 5, 10, 30, 60, 400]);
    if (next() < 0.15) speed = pick([0, 0, 5, 12, 22, 35, 60]);
    if (next() < 0.05) ignition = !ignition;
    const angle = next() * 2 * Math.PI;
    latitude += Math.cos(angle) * speed * 0.00005;
    longitude += Math.sin(angle) * speed * 0.00005;
    battery = Math.max(0, battery - next());
    const query: NonNullable<Request['query']> = {
      timestamp: time - (next() < 0.05 ? pick([0, 30, 5000]) : 0),
      lat: round(latitude, 6), lon: round(longitude, 6), speed: round(speed * (0.8 + next() * 0.4), 2),
    };
    if (next() < 0.5) query.ignition = ignition;
    if (next() < 0.4) query.batt = round(battery, 1);
    if (next() < 0.3) query.power = round(11 + next() * 3, 3);
    if (next() < 0.3) query.altitude = round(next() * 300, 1);
    if (next() < 0.05) query.valid = false;
    if (next() < 0.06) query.alarm = pick(['sos', 'lowBattery', 'vibration', 'sos,vibration']);
    if (next() < 0.1) query.motion = pick([true, false]);
    if (next() < 0.1) query.odometer = Math.round(next() * 1e6);
    if (next() < 0.05) query.hours = Math.round(next() * 1e7);
    if (next() < 0.05) query.driverUniqueId = pick(['driver-a', 'driver-b', 'driver-x']);
    if (next() < 0.05) {
      delete query.lat;
      delete query.lon;
    }
    list.push({ query });
    if (next() < 0.04) list.push({ query: { ...query } });
  }
  return chunks(list, 30);
}

function computed(start: number): Request[] {
  return Array.from({ length: 30 }, (_, index) => ({
    query: {
      timestamp: start + index * 20, lat: 28.4, lon: 77 + index / 1000, speed: index,
      ...(index % 2 === 0 && { batt: 50.5 + index }), ...(index % 3 === 0 && { power: 12.25 }),
    },
  }));
}

function copies(start: number): Request[] {
  return Array.from({ length: 8 }, (_, index) => ({
    query: { timestamp: start + index * 20, lat: 28.4, lon: 77, ...(index % 3 === 0 && { batt: 80 - index, note: `n${index}` }) },
  }));
}

/** Happens now, because old events notify nobody. */
function live(now: number): Request[] {
  return drive(now - 900).slice(0, 34).map((request, index) => ({ query: { ...request.query, timestamp: now - 900 + index * 15 } }));
}

export function scenario(device: string, now: number, count: number): Burst[] {
  const start = now - 86_400;
  switch (device) {
    case 'drive': return chunks(drive(start), 40);
    case 'zones': return chunks(zones(start), 35);
    case 'noise': return noise(start);
    case 'filtered': return filtered(start);
    case 'computed': return [computed(start)];
    case 'json': return [json(start)];
    case 'copies': return [copies(start)];
    case 'live': return [live(now)];
    default: {
      const seed = DEVICES.findIndex(({ name }) => name === device);
      return random(start, seed, count);
    }
  }
}
