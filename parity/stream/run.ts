/** Compares Fleet with stock Traccar. See README.md. */

import { differences, largestError } from './compare';
import { Device } from './device';
import { scenario } from './scenarios';
import { devicesQuery, eventsQuery, openFleet, openStock, positionsQuery, type Row, type Target } from './targets';
import { DEVICES } from './world';

/** Longer than both servers wait for positions that come late. */
const PAUSE_MILLIS = 3_600;
const COUNT = Number(process.env.RANDOM_POSITIONS ?? 150);

interface Stored {
  positions: Row[];
  events: Row[];
  devices: Row[];
  messages: { positions: Row[]; events: Row[] };
}

function listen(target: Target): Promise<{ messages: Stored['messages']; close(): void }> {
  const messages: Stored['messages'] = { positions: [], events: [] };
  const socket = new WebSocket(target.socketUrl, { headers: { cookie: target.cookie } } as never);
  let first = true;
  return new Promise((resolve, reject) => {
    socket.onerror = () => reject(new Error(`Cannot open ${target.socketUrl}`));
    socket.onmessage = ({ data }) => {
      const message = JSON.parse(String(data)) as { positions?: Row[]; events?: Row[] };
      if (first) {
        first = false;
        resolve({ messages, close: () => socket.close() });
        return;
      }
      messages.positions.push(...(message.positions ?? []));
      messages.events.push(...(message.events ?? []));
    };
  });
}

const parse = (value: unknown): unknown => (typeof value === 'string' && value !== '' ? JSON.parse(value) : null);
const instant = (value: unknown): string | null =>
  value ? new Date(/Z|[+-]\d\d:?\d\d$/.test(String(value)) ? String(value) : `${value}Z`).toISOString() : null;

/** Replaces ids by names and puts times into one form. */
function normalize(target: Target, stored: Stored): Map<string, Stored> {
  const name = (kind: string, id: unknown): unknown => (id ? (target.names.get(`${kind}/${id}`) ?? `unknown ${kind}`) : null);
  // Positions have no name, so each one gets the number at which its device sent it.
  const numbers = new Map<unknown, number>();
  const byDevice = new Map<string, Stored>(
    DEVICES.map((device) => [device.name, { positions: [], events: [], devices: [], messages: { positions: [], events: [] } }]));
  const of = (id: unknown): Stored | undefined => byDevice.get(String(name('devices', id)));
  const position = (id: unknown): number | null => (id ? (numbers.get(id) ?? -1) : null);

  for (const { id, deviceid, attributes, network, geofenceids, ...row } of stored.positions) {
    const list = of(deviceid)?.positions ?? [];
    numbers.set(id, list.length + 1);
    list.push({
      ...row, fixtime: instant(row.fixtime), devicetime: instant(row.devicetime), attributes: parse(attributes),
      network: parse(network),
      geofenceids: (parse(geofenceids) as number[] | null)?.map((geofence) => name('geofences', geofence)).sort() ?? null,
    });
  }
  for (const { deviceid, positionid, geofenceid, maintenanceid, attributes, ...row } of stored.events) {
    of(deviceid)?.events.push({
      ...row, eventtime: instant(row.eventtime), position: position(positionid), geofence: name('geofences', geofenceid),
      maintenance: name('maintenance', maintenanceid), attributes: parse(attributes),
    });
  }
  for (const { deviceid, positionid, motionpositionid, overspeedgeofenceid, attributes, ...row } of stored.devices) {
    of(deviceid)?.devices.push({
      ...row, motiontime: instant(row.motiontime), overspeedtime: instant(row.overspeedtime), position: position(positionid),
      motionposition: position(motionpositionid), geofence: name('geofences', overspeedgeofenceid), attributes: parse(attributes),
    });
  }
  // Messages as they come, with the order of their keys. Only what must differ is replaced.
  for (const { id, deviceId, serverTime, geofenceIds, ...row } of stored.messages.positions) {
    const geofences = (geofenceIds as number[] | null)?.map((geofence) => name('geofences', geofence)).sort() ?? null;
    of(deviceId)?.messages.positions.push({ position: position(id), hasServerTime: Boolean(serverTime), geofences, ...row });
  }
  for (const { id, deviceId, positionId, geofenceId, maintenanceId, ...row } of stored.messages.events) {
    of(deviceId)?.messages.events.push({
      hasId: Number(id) > 0, position: position(positionId), geofence: name('geofences', geofenceId),
      maintenance: name('maintenance', maintenanceId), ...row,
    });
  }
  // Java enters several geofences in the order of its hash table, which says nothing.
  for (const { events } of byDevice.values()) {
    events.sort((a, b) =>
      a.position === b.position && a.type === b.type ? String(a.geofence).localeCompare(String(b.geofence)) : 0);
  }
  return byDevice;
}

function compare(device: string, what: string, stock: Row[], fleet: Row[]): number {
  let count = 0;
  const report = (text: string): void => {
    if (count++ < 8) console.log(`  ${device} ${what} ${text}`);
  };
  if (stock.length !== fleet.length) report(`count: stock ${stock.length}, Fleet ${fleet.length}`);
  for (let index = 0; index < Math.min(stock.length, fleet.length); index++) {
    for (const text of differences(stock[index], fleet[index])) report(`#${index + 1} ${text}`);
  }
  if (count > 8) console.log(`  ${device} ${what} and ${count - 8} more`);
  return count;
}

async function readAll(target: Target, messages: Stored['messages']): Promise<Stored> {
  const ids = [...target.names.keys()].filter((key) => key.startsWith('devices/')).map((key) => key.split('/')[1]).join(',');
  // Both servers are done when nothing was added for a while.
  let last = '';
  for (let quiet = 0; quiet < 4;) {
    const counts = JSON.stringify(await target.query(
      `SELECT (SELECT count(*) FROM tc_positions WHERE deviceid IN (${ids})) AS p,
       (SELECT count(*) FROM tc_events WHERE deviceid IN (${ids})) AS e`));
    quiet = counts === last ? quiet + 1 : 0;
    last = counts;
    await Bun.sleep(500);
  }
  return {
    positions: await target.query(positionsQuery(ids)), events: await target.query(eventsQuery(ids)),
    devices: await target.query(devicesQuery(ids)), messages,
  };
}

const prefix = `parity-${process.pid}-`;
const targets: Target[] = [];
let failures = 0;
try {
  const stock = await openStock(prefix);
  targets.push(stock);
  const fleet = await openFleet(prefix);
  targets.push(fleet);
  const sockets = [await listen(stock), await listen(fleet)] as const;

  const now = Math.floor(Date.now() / 1000);
  let sent = 0;
  await Promise.all(DEVICES.map(async ({ name }) => {
    const devices = [stock, fleet].map((target) => new Device(target.deviceUrl, `${prefix}${name}`)) as [Device, Device];
    for (const burst of scenario(name, now, COUNT)) {
      for (const request of burst) {
        const [first, second] = await Promise.all([devices[0].send(request), devices[1].send(request)]);
        sent++;
        if (first !== second) {
          failures++;
          console.log(`  ${name} answer to ${JSON.stringify(request)}: stock ${first}, Fleet ${second}`);
        }
        // The next connection may get another thread.
        if (first === 0) await Bun.sleep(PAUSE_MILLIS);
      }
      await Bun.sleep(PAUSE_MILLIS);
    }
    await Promise.all(devices.map((device) => device.close()));
  }));

  const [left, right] = [
    normalize(stock, await readAll(stock, sockets[0].messages)), normalize(fleet, await readAll(fleet, sockets[1].messages)),
  ];
  sockets.forEach((socket) => socket.close());
  const totals = { positions: 0, events: 0, positionMessages: 0, eventMessages: 0 };
  for (const [device, expected] of left) {
    const actual = right.get(device) as Stored;
    failures += compare(device, 'position', expected.positions, actual.positions);
    failures += compare(device, 'event', expected.events, actual.events);
    failures += compare(device, 'device', expected.devices, actual.devices);
    failures += compare(device, 'position message', expected.messages.positions, actual.messages.positions);
    failures += compare(device, 'event message', expected.messages.events, actual.messages.events);
    const kinds = new Set(expected.events.map(({ type }) => type));
    console.log(`${device}: ${expected.positions.length} positions, ${expected.events.length} events (${[...kinds].join(', ')})`);
    totals.positions += expected.positions.length;
    totals.events += expected.events.length;
    totals.positionMessages += expected.messages.positions.length;
    totals.eventMessages += expected.messages.events.length;
  }
  console.log(`Sent ${sent} messages. Stock Traccar has ${totals.positions} positions and ${totals.events} events, and sent `
    + `${totals.positionMessages} positions and ${totals.eventMessages} events to browsers.`);
  console.log(`Largest relative error of a number: ${largestError().toExponential(1)}`);
  console.log(failures ? `${failures} differences` : 'No differences');
} finally {
  for (const target of targets.reverse()) await target.close();
}
process.exit(failures ? 1 : 0);
