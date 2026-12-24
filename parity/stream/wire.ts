/**
 * Sends the recorded messages of every protocol to the ports of both servers, over TCP and UDP, and compares the
 * bytes that come back and the positions that are stored. See README.md.
 */

import dgram from 'node:dgram';
import { readdirSync, readFileSync } from 'node:fs';
import { openFleet, openStock, positionsQuery, type Row, type Target } from './targets';
import { differences } from './compare';

const FIXTURES = new URL('../../harness/fixtures/protocols/', import.meta.url).pathname;
const ONLY = process.env.PROTOCOLS?.split(',');
/** Fleet's ports, away from the ones of stock Traccar on the same machine. */
const PORT_OFFSET = 20_000;
/** How long a server may take to answer. */
const ANSWER_MILLIS = 80;
const PARALLEL = 10;

interface Protocol {
  name: string;
  port: number;
  messages: Buffer[];
}

interface Input {
  type: string;
  hex?: string;
  text?: string;
  method?: string;
  url?: string;
  headers?: Record<string, string> | { name: string; value: string }[];
  body?: { hex?: string; text?: string } | string | null;
}

/** The bytes of a recorded message. Most decoders got it without the end of its line or frame, so add one. */
function bytesOf(input: Input): Buffer[] {
  if (input.method && input.url) {
    const body = typeof input.body === 'string'
      ? Buffer.from(input.body)
      : input.body?.hex !== undefined ? Buffer.from(input.body.hex, 'hex') : Buffer.from(input.body?.text ?? '');
    const headers = Array.isArray(input.headers)
      ? input.headers.map(({ name, value }) => [name, value]) : Object.entries(input.headers ?? {});
    const lines = headers.filter(([name]) => !/^(content-length|host)$/i.test(name ?? '')).map(([name, value]) => `${name}: ${value}\r\n`);
    const head = `${input.method} ${input.url} HTTP/1.1\r\nHost: fleet\r\n${lines.join('')}Content-Length: ${body.length}\r\n\r\n`;
    return [Buffer.concat([Buffer.from(head), body])];
  }
  if (input.hex !== undefined && input.type !== 'text') return [Buffer.from(input.hex, 'hex')];
  if (input.text !== undefined) return [Buffer.from(`${input.text}\r\n`), Buffer.from(input.text)];
  return [];
}

function readProtocols(ports: Map<string, number>): Protocol[] {
  return readdirSync(FIXTURES).map((file) => file.replace('.json', '')).flatMap((name) => {
    const port = ports.get(name);
    if (!port || (ONLY && !ONLY.includes(name))) return [];
    const { cases } = JSON.parse(readFileSync(`${FIXTURES}${name}.json`, 'utf8')) as { cases: { kind: string; input: Input }[] };
    const messages = cases.filter(({ kind }) => kind === 'decoder' || kind === 'frame').flatMap(({ input }) => bytesOf(input));
    return messages.length > 0 ? [{ name, port, messages }] : [];
  });
}

/** Sends one message over a connection of its own and collects what comes back. */
async function overTcp(port: number, message: Buffer): Promise<string> {
  const received: Buffer[] = [];
  const closed = Promise.withResolvers<void>();
  const socket = await Bun.connect({
    hostname: '127.0.0.1', port,
    socket: { data: (_, data) => void received.push(Buffer.from(data)), close: () => closed.resolve(), error: () => closed.resolve() },
  }).catch(() => null);
  // A port of a protocol that only speaks UDP. The one of stock Traccar in Docker accepts, and says nothing.
  if (!socket) return '';
  socket.write(message);
  socket.flush();
  await Promise.race([closed.promise, Bun.sleep(ANSWER_MILLIS)]);
  socket.end();
  return Buffer.concat(received).toString('hex');
}

async function overUdp(port: number, message: Buffer): Promise<string> {
  const received: Buffer[] = [];
  const socket = dgram.createSocket('udp4');
  socket.on('message', (data) => received.push(data));
  socket.on('error', () => {});
  socket.send(message.subarray(0, 60_000), port, '127.0.0.1', () => {});
  await Bun.sleep(ANSWER_MILLIS);
  socket.close();
  return Buffer.concat(received).toString('hex');
}

async function inParallel<T>(items: T[], work: (item: T) => Promise<void>): Promise<void> {
  const queue = [...items];
  await Promise.all(Array.from({ length: PARALLEL }, async () => {
    for (let item = queue.shift(); item !== undefined; item = queue.shift()) await work(item);
  }));
}

/** Positions by protocol and device, without what depends on the device's messages in other protocols. */
async function readPositions(target: Target): Promise<Map<string, Row[]>> {
  const ids = [...target.names.keys()].filter((key) => key.startsWith('devices/')).map((key) => key.split('/')[1]);
  const lists = new Map<string, Row[]>();
  if (ids.length === 0) return lists;
  const recent = (value: unknown): unknown => {
    const time = new Date(/Z|[+-]\d\d:?\d\d$/.test(String(value)) ? String(value) : `${value}Z`);
    return Math.abs(time.getTime() - Date.now()) < 900_000 ? 'now' : time.toISOString();
  };
  for (const { id: _, deviceid, attributes, network, geofenceids: __, ...row } of await target.query(positionsQuery(ids.join(',')))) {
    const { distance: ___, totalDistance: ____, hours: _____, ...rest } = JSON.parse(String(attributes)) as Row;
    const key = `${row.protocol} ${target.names.get(`devices/${deviceid}`)}`;
    lists.set(key, [...(lists.get(key) ?? []), {
      ...row, fixtime: recent(row.fixtime), devicetime: recent(row.devicetime), attributes: rest,
      network: network ? JSON.parse(String(network)) : null,
    }]);
  }
  // Stock Traccar handles each connection on some thread, so the order of positions from several is chance.
  for (const list of lists.values()) {
    const key = (row: Row): string => `${row.fixtime} ${row.devicetime} ${JSON.stringify(row)}`;
    list.sort((a, b) => (key(a) < key(b) ? -1 : 1));
  }
  return lists;
}

const stockPorts = async (): Promise<Map<string, number>> => {
  const stock = await openStock('', { plainDevices: [] });
  const response = await fetch(`${process.env.STOCK_URL ?? 'http://localhost:8082'}/api/protocols`, { headers: { cookie: stock.cookie } });
  const rows = (await response.json()) as { protocol?: string; name?: string; port: number }[];
  return new Map(rows.map((row) => [String(row.protocol ?? row.name), row.port]));
};

const ports = await stockPorts();
const environment: Record<string, string> = { FLEET_DEVICE_PORTS: 'all' };
for (const [name, port] of ports) environment[`${name.toUpperCase()}_PORT`] = String(port + PORT_OFFSET);
const protocols = readProtocols(ports);
console.log(`${protocols.length} protocols, ${protocols.reduce((sum, { messages }) => sum + messages.length, 0)} messages`);

// Finds out which devices the messages come from.
const finder = await openFleet('', { plainDevices: [], environment: { ...environment, DATABASE_REGISTER_UNKNOWN: 'true' } });
let devices: string[];
try {
  await inParallel(protocols, async ({ port, messages }) => {
    for (const message of messages) await Promise.all([overTcp(port + PORT_OFFSET, message), overUdp(port + PORT_OFFSET, message)]);
  });
  devices = (await finder.query('SELECT uniqueid FROM tc_devices ORDER BY id')).map(({ uniqueid }) => String(uniqueid));
} finally {
  await finder.close();
}
console.log(`${devices.length} devices`);

const targets: Target[] = [];
let [replies, answered, positions, failures] = [0, 0, 0, 0];
const failed = new Map<string, string[]>();
const fail = (name: string, text: string): void => {
  failures++;
  failed.set(name, [...(failed.get(name) ?? []), text]);
};
try {
  const stock = await openStock('', { plainDevices: devices });
  targets.push(stock);
  const fleet = await openFleet('', { plainDevices: devices, environment });
  targets.push(fleet);
  await inParallel(protocols, async ({ name, port, messages }) => {
    for (const message of messages) {
      for (const [transport, send] of [['TCP', overTcp], ['UDP', overUdp]] as const) {
        const [expected, actual] = await Promise.all([send(port, message), send(port + PORT_OFFSET, message)]);
        replies++;
        if (expected) answered++;
        if (expected !== actual) fail(name, `${transport} answer to ${message.toString('hex').slice(0, 160)}: stock ${expected || 'none'}, Fleet ${actual || 'none'}`);
      }
    }
  });
  await Bun.sleep(8_000);
  const [left, right] = [await readPositions(stock), await readPositions(fleet)];
  for (const key of new Set([...left.keys(), ...right.keys()])) {
    const [expected, actual] = [left.get(key) ?? [], [...(right.get(key) ?? [])]];
    const name = key.split(' ')[0] ?? '';
    positions += expected.length;
    // Pairs up equal positions first. Then those that are left tell most about what is wrong.
    const missing = expected.filter((row) => {
      const index = actual.findIndex((other) => differences(row, other).length === 0);
      if (index >= 0) actual.splice(index, 1);
      return index < 0;
    });
    if (missing.length !== actual.length) {
      fail(name, `${key}: ${missing.length} positions only in stock, ${actual.length} only in Fleet: ${JSON.stringify(actual[0] ?? missing[0])}`);
    } else {
      missing.forEach((row, index) => fail(name, `${key} ${differences(row, actual[index]).join('; ')}`));
    }
  }
  for (const [name, texts] of [...failed].sort()) {
    console.log(`${name}: ${texts.length} differences`);
    texts.slice(0, 4).forEach((text) => console.log(`  ${text}`));
  }
  console.log(`Sent ${replies} messages, stock answered ${answered}, and stored ${positions} positions.`);
  console.log(failures ? `${failures} differences in ${failed.size} protocols` : 'No differences');
} finally {
  for (const target of targets.reverse()) await target.close();
}
process.exit(failures ? 1 : 0);
