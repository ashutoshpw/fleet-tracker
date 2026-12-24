import { closeDb, createDb, type Database } from '@fleet/db';
import { createTestDatabase, type TestDatabase } from '@fleet/db/testing';
import { expect } from 'bun:test';
import type { Hono } from 'hono';
import { Pool } from 'pg';
import { createApp } from '../../src/app';
import { Config, type Environment } from '../../src/config/index';
import { parseJson } from '../../src/json/parser';
import { writeValue } from '../../src/json/writer';
import { ServerClient } from '../../src/server-client';
import { silentLogger } from '../support';

export const TRACCAR_URL = process.env.TRACCAR_URL?.replace(/\/$/, '');
const TRACCAR_DATABASE_URL = process.env.TRACCAR_DATABASE_URL;

export const contractEnabled = Boolean(TRACCAR_URL && TRACCAR_DATABASE_URL);
if (!contractEnabled) {
  console.warn('Contract tests are skipped: set TRACCAR_URL and TRACCAR_DATABASE_URL to a disposable stock Traccar. '
    + 'Its data is erased.');
}

export interface Call {
  /** `email:password`, sent as basic authentication. */
  as?: string;
  /** JSON body. A string is sent as it is. */
  json?: unknown;
  form?: Record<string, string>;
  headers?: Record<string, string>;
  body?: string;
  type?: string;
  /** Cookie jar shared by several calls. */
  jar?: Jar;
  /** Only the status and headers have to match. */
  ignoreBody?: boolean;
  /** Changes the text of both answers before they are compared. */
  normalize?: (text: string) => string;
}

/** Separate cookies for each side. */
export class Jar {
  cookies: { stock: string | null; fleet: string | null } = { stock: null, fleet: null };
}

export interface Answer {
  status: number;
  headers: Headers;
  text: string;
}

const COMPARED_HEADERS = [
  'content-disposition', 'www-authenticate', 'access-control-allow-origin', 'access-control-allow-headers',
  'access-control-allow-credentials', 'access-control-allow-methods',
];

/** Members of free-form objects have no meaningful order: Fleet keeps them as jsonb. */
function sortFreeForm(value: unknown, freeForm = false): unknown {
  if (Array.isArray(value)) {
    value.forEach((item, index) => {
      value[index] = sortFreeForm(item, freeForm);
    });
    return value;
  }
  if (typeof value !== 'object' || value === null) return value;
  const object = value as Record<string, unknown>;
  for (const key of Object.keys(object)) {
    object[key] = sortFreeForm(object[key], freeForm || ['attributes', 'network', 'protocols'].includes(key));
  }
  if (freeForm) {
    for (const key of Object.keys(object).sort()) {
      const member = object[key];
      delete object[key];
      object[key] = member;
    }
  }
  return object;
}

/** Brings an answer into a form that is equal when the contract is. */
export function canonical(text: string): string {
  if (/^\s*[[{]/.test(text)) {
    try {
      // The parser remembers which numbers were written as doubles, so 5 and 5.0 stay different.
      return writeValue(sortFreeForm(parseJson(text)));
    } catch {
      return text;
    }
  }
  return text
    // Stack frames and causes, which Fleet leaves out on purpose.
    .replace(/\n(\tat |Caused by: |\t\.\.\. )[\s\S]*$/, '')
    // Details of rows are left out on purpose too, except for missing references.
    .replace(/\n {2}Detail: (?!Key .* is not present)[\s\S]*$/, '')
    .replace(/known properties: ([^)]*)\)/, (_, list: string) => `known properties: ${list.split(', ').sort().join(', ')})`)
    .replace(/<html>[\s\S]*<\/html>\s*/, '');
}

const time = /"\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d(\.\d+)?\+00:00"/g;

/** Replaces times of the last minutes, which differ between the two sides. */
export function hideRecentTimes(text: string): string {
  return text.replace(time, (match) =>
    (Math.abs(Date.now() - new Date(match.slice(1, -1)).getTime()) < 600_000 ? '"<now>"' : match));
}

/** For lists of texts whose order changes with every start of Traccar. */
export const sortTexts = (text: string): string =>
  (text.startsWith('["') ? JSON.stringify((JSON.parse(text) as string[]).sort()) : text);

export const hideTokens = (text: string): string =>
  text.replace(/"token":"[\w-]+"/g, '"token":"<token>"').replace(/^[\w-]{100,}$/, '<token>');

export class Contract {
  private constructor(
    readonly fleet: Hono, private readonly database: TestDatabase, private readonly db: Database,
    private readonly fleetPool: Pool, private readonly stockPool: Pool,
  ) {}

  /** Empties the stock Traccar and starts Fleet on a new database, so that ids are the same on both sides. */
  static async start(environment: Environment = {}, server = new ServerClient(null, null)): Promise<Contract> {
    const stockPool = new Pool({ connectionString: TRACCAR_DATABASE_URL, max: 1 });
    const { rows } = await stockPool.query<{ tablename: string }>(`SELECT tablename FROM pg_tables
      WHERE tablename LIKE 'tc\\_%' AND tablename NOT IN ('tc_servers', 'tc_protocols', 'tc_keystore')`);
    await stockPool.query(`TRUNCATE ${rows.map(({ tablename }) => tablename).join(', ')} RESTART IDENTITY CASCADE`);
    await stockPool.query('DELETE FROM tc_servers');
    await stockPool.query('INSERT INTO tc_servers (id) VALUES (1)');

    const database = await createTestDatabase('fleet_contract');
    const db = createDb(database.url);
    const config = new Config({ FLEET_MODE: 'single', WEB_URL: TRACCAR_URL, ...environment });
    const app = createApp({ db, config, server, logger: silentLogger, connectionAddress: () => '127.0.0.1' });
    const fleetPool = new Pool({ connectionString: database.url, max: 1 });
    await fleetPool.query("SET fleet.system = 'on'");
    await fleetPool.query("SET fleet.tenant_id = '1'");
    return new Contract(app, database, db, fleetPool, stockPool);
  }

  async stop(): Promise<void> {
    await this.stockPool.end();
    await this.fleetPool.end();
    await closeDb(this.db);
    await this.database.drop();
  }

  /** Runs the same statement on both databases, for rows that only devices create. */
  async sql(text: string, values: unknown[] = []): Promise<void> {
    await this.stockPool.query(text, values);
    await this.fleetPool.query(text, values);
  }

  /** Copies rows as they are, like someone who moves from Traccar to Fleet. */
  async copyFromStock(table: string, columns: readonly string[]): Promise<void> {
    const names = columns.join(', ');
    const places = columns.map((_, index) => `$${index + 1}`).join(', ');
    const { rows } = await this.stockPool.query<Record<string, unknown>>(`SELECT ${names} FROM ${table}`);
    for (const row of rows) {
      await this.fleetPool.query(
        `INSERT INTO ${table} (${names}) VALUES (${places})`, columns.map((column) => row[column]));
    }
  }

  private request(base: string, method: string, path: string, call: Call, cookie: string | null | undefined): Request {
    const headers = new Headers({ Accept: '*/*', ...call.headers });
    if (call.as) headers.set('Authorization', `Basic ${Buffer.from(call.as).toString('base64')}`);
    if (cookie) headers.set('Cookie', cookie);
    let { body } = call;
    if (call.type) headers.set('Content-Type', call.type);
    if (call.json !== undefined) {
      body = typeof call.json === 'string' ? call.json : JSON.stringify(call.json);
      headers.set('Content-Type', 'application/json');
    }
    if (call.form) {
      body = new URLSearchParams(call.form).toString();
      headers.set('Content-Type', 'application/x-www-form-urlencoded');
    }
    return new Request(`${base}/api${path}`, { method, headers, body, redirect: 'manual' });
  }

  private async send(
    side: 'stock' | 'fleet', method: string, path: string, call: Call,
  ): Promise<Answer> {
    const request = this.request(TRACCAR_URL!, method, path, call, call.jar?.cookies[side]);
    const response = side === 'stock' ? await fetch(request) : await this.fleet.fetch(request);
    const cookie = response.headers.get('Set-Cookie')?.split(';')[0];
    if (cookie && call.jar) call.jar.cookies[side] = cookie;
    return { status: response.status, headers: response.headers, text: await response.text() };
  }

  /** Sends one request to both sides, expects the same answer, and returns both. */
  async same(method: string, path: string, call: Call = {}): Promise<{ stock: Answer; fleet: Answer }> {
    const stock = await this.send('stock', method, path, call);
    const fleet = await this.send('fleet', method, path, call);
    const describe = ({ status, headers, text }: Answer) => {
      const normalized = hideTokens(hideRecentTimes((call.normalize ?? String)(canonical(text))));
      return {
        request: `${method} ${path}`,
        status,
        // Jetty describes empty answers with a page of its own; without text the type says nothing.
        type: normalized.trim() === '' || status === 404 || status === 405 || status === 406 || status === 415
          ? null : headers.get('Content-Type')?.split(';')[0],
        cookie: headers.has('Set-Cookie'),
        ...Object.fromEntries(COMPARED_HEADERS.map((name) => [name, headers.get(name)])),
        body: call.ignoreBody ? null : normalized.trim(),
      };
    };
    expect(describe(fleet)).toEqual(describe(stock));
    return { stock, fleet };
  }
}

/** The id that both sides gave a new object. */
export const idOf = ({ fleet }: { fleet: Answer }): number => (JSON.parse(fleet.text) as { id: number }).id;
