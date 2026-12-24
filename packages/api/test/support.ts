import { closeDb, createDb } from '@fleet/db';
import { createTestDatabase, testDatabaseAvailable } from '@fleet/db/testing';
import type { Hono } from 'hono';
import { Pool } from 'pg';
import { type AppDependencies, createApp } from '../src/app';
import { Config, type Environment } from '../src/config/index';
import type { Logger } from '../src/logger';

/** Set DEBUG_TESTS to see what the API logs. */
export const silentLogger: Logger = {
  info: () => {},
  warn: (message, fields) => {
    if (process.env.DEBUG_TESTS) console.warn(message, fields);
  },
  error: (message, fields) => console.error(message, fields),
  flush: async () => {},
};

export const databaseAvailable = await testDatabaseAvailable();

export interface RequestOptions {
  /** `email:password`, sent as basic authentication. */
  as?: string;
  json?: unknown;
  form?: Record<string, string>;
  headers?: Record<string, string>;
  body?: string;
}

export interface TestApi {
  app: Hono;
  /** Skips row-level security. */
  pool: Pool;
  request(method: string, path: string, options?: RequestOptions): Promise<Response>;
  /** Sends a request that has to succeed and returns its JSON. */
  json<T = Record<string, unknown>>(method: string, path: string, options?: RequestOptions): Promise<T>;
  /** The same database behind an app with other settings. */
  variant(environment: Environment, dependencies?: Partial<AppDependencies>): Pick<TestApi, 'app' | 'request' | 'json'>;
  stop(): Promise<void>;
}

/** Starts the API on a new database, by default in saas mode. */
export async function startApi(environment: Environment = {}, dependencies: Partial<AppDependencies> = {}): Promise<TestApi> {
  const database = await createTestDatabase('fleet_api');
  const db = createDb(database.url);
  const pool = new Pool({ connectionString: database.adminUrl, max: 2 });

  function variant(more: Environment, others: Partial<AppDependencies> = {}) {
    const config = new Config({ FLEET_MODE: 'saas', WEB_URL: 'https://fleet.example', ...environment, ...more });
    const app = createApp({ db, config, logger: silentLogger, ...dependencies, ...others });
    const request: TestApi['request'] = async (method, path, options = {}) => {
      const headers = new Headers(options.headers);
      if (options.as) headers.set('Authorization', `Basic ${btoa(options.as)}`);
      let body: string | URLSearchParams | undefined = options.body;
      if (options.json !== undefined) {
        headers.set('Content-Type', 'application/json');
        body = JSON.stringify(options.json);
      }
      if (options.form) body = new URLSearchParams(options.form);
      return app.request(`https://fleet.example/api${path}`, { method, headers, body });
    };
    const json: TestApi['json'] = async <T>(method: string, path: string, options?: RequestOptions) => {
      const response = await request(method, path, options);
      const text = await response.text();
      if (!response.ok) throw new Error(`${method} ${path}: ${response.status} ${text}`);
      return JSON.parse(text) as T;
    };
    return { app, request, json };
  }

  return {
    ...variant({}),
    pool,
    variant,
    async stop() {
      await pool.end();
      await closeDb(db);
      await database.drop();
    },
  };
}

/** The part of a Set-Cookie header that a browser sends back. */
export const cookieOf = (response: Response, name: string): string =>
  response.headers.getSetCookie().find((cookie) => cookie.startsWith(`${name}=`))?.split(';')[0] ?? '';

/** A small HTTP server that stands in for another service and remembers what it was asked. */
export function stubServer(answer: (request: Request, body: string) => Response | Promise<Response>) {
  const calls: { method: string; path: string; headers: Headers; body: string }[] = [];
  const server = Bun.serve({
    port: 0,
    hostname: '127.0.0.1',
    async fetch(request) {
      const url = new URL(request.url);
      const body = await request.text();
      calls.push({ method: request.method, path: url.pathname + url.search, headers: request.headers, body });
      return answer(request, body);
    },
  });
  return { url: `http://127.0.0.1:${server.port}`, calls, stop: () => server.stop(true) };
}
