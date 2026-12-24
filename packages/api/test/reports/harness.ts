import { closeDb, createDb, type Database } from '@fleet/db';
import { createTestDatabase, type TestDatabase } from '@fleet/db/testing';
import { expect } from 'bun:test';
import type { Hono } from 'hono';
import { Pool } from 'pg';
import { createApp } from '../../src/app';
import { Config, type Environment } from '../../src/config/index';
import { ServerClient } from '../../src/server-client';
import { canonical } from '../contract/harness';
import { silentLogger } from '../support';

/** Settings of the second stock Traccar, see README.md. */
export const VARIANT: Environment = {
  REPORT_TRIP_NEW_LOGIC: 'false', REPORT_PERIOD_LIMIT: '864000', REPORT_FAST_THRESHOLD: '172800', REPORT_MAX_POSITIONS: '25',
};

const URLS = { standard: process.env.REPORTS_TRACCAR_URL, variant: process.env.REPORTS_TRACCAR_VARIANT_URL };
const STOCK_DATABASE_URL = process.env.REPORTS_TRACCAR_DATABASE_URL;
export type Settings = keyof typeof URLS;

export const comparisonEnabled = Boolean(URLS.standard && URLS.variant && STOCK_DATABASE_URL);
if (!comparisonEnabled) {
  console.warn('Report comparisons are skipped: see test/reports/README.md for the two disposable Traccar servers.');
}

export interface Answer {
  status: number;
  headers: Headers;
  body: Uint8Array;
}

export const textOf = (answer: Answer): string => new TextDecoder().decode(answer.body);

/** Traccar goes through chosen devices in no fixed order, so answers are ordered by device. */
function byDevice(text: string): string {
  const { items } = JSON.parse(`{"items":${text}}`) as { items: unknown };
  if (!Array.isArray(items)) return text;
  const parts = splitItems(text);
  return `[${parts.map((part, index) => ({ part, index, id: (items[index] as { deviceId?: number }).deviceId ?? 0 }))
    .sort((a, b) => a.id - b.id || a.index - b.index).map(({ part }) => part).join(',')}]`;
}

/** The members of a JSON list as text, which keeps 5 and 5.0 apart. */
function splitItems(text: string): string[] {
  const parts: string[] = [];
  let depth = 0;
  let start = 1;
  let quoted = false;
  for (let i = 0; i < text.length; i += 1) {
    const char = text[i];
    if (quoted) {
      if (char === '\\') i += 1;
      else if (char === '"') quoted = false;
    } else if (char === '"') quoted = true;
    else if (char === '[' || char === '{') depth += 1;
    else if (char === ']' || char === '}') {
      depth -= 1;
      if (depth === 0 && i > start) parts.push(text.slice(start, i));
    } else if (char === ',' && depth === 1) {
      parts.push(text.slice(start, i));
      start = i + 1;
    }
  }
  return parts;
}

/** The same rows behind two stock Traccar servers and two Fleet apps with the same settings. */
export class Comparison {
  private constructor(
    private readonly apps: Record<Settings, Hono>, private readonly database: TestDatabase,
    private readonly db: Database, readonly fleet: Pool, readonly stock: Pool,
  ) {}

  static async start(): Promise<Comparison> {
    const stock = new Pool({ connectionString: STOCK_DATABASE_URL, max: 1 });
    const { rows } = await stock.query<{ tablename: string }>(`SELECT tablename FROM pg_tables
      WHERE tablename LIKE 'tc\\_%' AND tablename NOT IN ('tc_servers', 'tc_protocols', 'tc_keystore')`);
    await stock.query(`TRUNCATE ${rows.map(({ tablename }) => tablename).join(', ')} RESTART IDENTITY CASCADE`);
    await stock.query(`UPDATE tc_servers SET attributes = '{}', forcesettings = false, disablereports = false`);

    const database = await createTestDatabase('fleet_reports');
    const db = createDb(database.url);
    const app = (environment: Environment) => createApp({
      db, logger: silentLogger, server: new ServerClient(null, null),
      config: new Config({
        FLEET_MODE: 'single', WEB_URL: 'http://localhost:18083', REPORT_EXCEL_ENABLED: 'true', ...environment,
      }),
    });
    // The settings below belong to the connection, so it has to stay open.
    const fleet = new Pool({ connectionString: database.url, max: 1, idleTimeoutMillis: 0 });
    await fleet.query("SET fleet.system = 'on'");
    await fleet.query("SET fleet.tenant_id = '1'");
    return new Comparison({ standard: app({}), variant: app(VARIANT) }, database, db, fleet, stock);
  }

  async stop(): Promise<void> {
    await this.stock.end();
    await this.fleet.end();
    await closeDb(this.db);
    await this.database.drop();
  }

  async sql(text: string, values: unknown[] = []): Promise<void> {
    await this.stock.query(text, values);
    await this.fleet.query(text, values);
  }

  async request(
    path: string, as: string, settings: Settings = 'standard', init: RequestInit = {},
  ): Promise<{ stock: Answer; fleet: Answer }> {
    const send = async (side: 'stock' | 'fleet'): Promise<Answer> => {
      const base = side === 'stock' ? URLS[settings]! : 'http://localhost:18083';
      const headers = new Headers({ Accept: 'application/json', ...init.headers as Record<string, string> });
      headers.set('Authorization', `Basic ${btoa(as)}`);
      const request = new Request(`${base}/api${path}`, { ...init, headers });
      const response = side === 'stock' ? await fetch(request) : await this.apps[settings].fetch(request);
      return { status: response.status, headers: response.headers, body: new Uint8Array(await response.arrayBuffer()) };
    };
    return { stock: await send('stock'), fleet: await send('fleet') };
  }

  /** Expects the same JSON or error from both sides and returns Fleet's text. */
  async same(path: string, as: string, settings: Settings = 'standard', init: RequestInit = {}): Promise<string> {
    const { stock, fleet } = await this.request(path, as, settings, init);
    const view = (answer: Answer) => {
      const text = canonical(textOf(answer));
      return {
        path, status: answer.status, type: text.trim() ? answer.headers.get('Content-Type')?.split(';')[0] : null,
        disposition: answer.headers.get('Content-Disposition'),
        body: text.startsWith('[') ? splitItems(byDevice(text)) : text.trim(),
      };
    };
    expect(view(fleet)).toEqual(view(stock));
    return textOf(fleet);
  }
}
