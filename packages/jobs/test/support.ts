import { Config, type Environment } from '@fleet/api/config';
import { type Logger, ServerClient } from '@fleet/api/jobs';
import { MailException, type Mailer, type MailMessage } from '@fleet/api/mail';
import { closeDb, createDb } from '@fleet/db';
import { createTestDatabase, testDatabaseAvailable } from '@fleet/db/testing';
import { InngestTestEngine } from '@inngest/test';
import { type Context, type InngestFunction, NonRetriableError } from 'inngest';
import { Pool } from 'pg';
import { createServices, type Services } from '../src/services';

export const databaseAvailable = await testDatabaseAvailable();

/** Keeps the mail instead of sending it. */
export class TestMailer implements Mailer {
  readonly enabled = true;
  readonly sent: MailMessage[] = [];
  /** HTTP status that the mail service answers for an address. */
  readonly failures = new Map<string, number>();

  async send(message: MailMessage): Promise<void> {
    const failure = this.failures.get(message.to);
    if (failure !== undefined) throw new MailException(`Mail service answered ${failure}`, failure);
    this.sent.push(message);
  }

  /** The messages so far, by recipient. Forgets them. */
  take(): MailMessage[] {
    return this.sent.splice(0).sort((a, b) => a.to.localeCompare(b.to));
  }
}

/** A small HTTP server that stands in for another service and remembers what it was asked. */
export function stubServer(answer: (path: string, body: string) => unknown = () => ({})) {
  const calls: { path: string; body: string }[] = [];
  const server = Bun.serve({
    port: 0,
    hostname: '127.0.0.1',
    async fetch(request) {
      const url = new URL(request.url);
      const body = await request.text();
      calls.push({ path: url.pathname + url.search, body });
      return Response.json(answer(url.pathname, body) ?? {});
    },
  });
  return { url: `http://127.0.0.1:${server.port}`, calls, stop: () => server.stop(true) };
}

export interface SentEvent {
  id?: string;
  name: string;
  data: Record<string, unknown>;
}

export interface TestJobs {
  services: Services;
  mailer: TestMailer;
  warnings: { message: string; fields?: Record<string, unknown> }[];
  /** Sees every tenant. */
  pool: Pool;
  /** Adds a row and returns its id. Objects are stored as JSON. */
  insert(table: string, row: Record<string, unknown>): Promise<number>;
  /** Runs a job for an event, or for its schedule at a time, and returns its result and the events that it sent. */
  run(
    job: (services: () => Services) => InngestFunction.Any, event: { name: string; data?: object } | string,
  ): Promise<{ result: unknown; error: unknown; sent: SentEvent[]; attempts: Record<string, number> }>;
  stop(): Promise<void>;
}

const TRIES = 3;

/** Stands in for the steps of Inngest: keeps results as JSON and tries again, which its test engine does not. */
function createSteps(sent: SentEvent[], attempts: Record<string, number>) {
  return {
    async run(id: string, work: () => unknown): Promise<unknown> {
      for (;;) {
        attempts[id] = (attempts[id] ?? 0) + 1;
        try {
          return JSON.parse(JSON.stringify((await work()) ?? null));
        } catch (error) {
          if (error instanceof NonRetriableError || attempts[id] === TRIES) throw error;
        }
      }
    },
    async sendEvent(_id: string, events: SentEvent | SentEvent[]): Promise<void> {
      sent.push(...[events].flat());
    },
  };
}

function toParameter(value: unknown): unknown {
  const isJson = value !== null && typeof value === 'object' && !(value instanceof Date) && !(value instanceof Uint8Array);
  return isJson ? JSON.stringify(value) : value;
}

export async function startJobs(environment: Environment = {}, serverUrl: string | null = null): Promise<TestJobs> {
  const database = await createTestDatabase('fleet_jobs');
  const db = createDb(database.url);
  const pool = new Pool({ connectionString: database.adminUrl, max: 2, options: '-c fleet.system=on -c fleet.tenant_id=1' });
  const mailer = new TestMailer();
  const warnings: TestJobs['warnings'] = [];
  const logger: Logger = {
    info: () => {}, error: () => {}, flush: async () => {}, warn: (message, fields) => warnings.push({ message, fields }),
  };
  const services = createServices({
    db, logger, mailer, server: new ServerClient(serverUrl, 'secret'),
    config: new Config({ FLEET_MODE: 'saas', WEB_URL: 'https://fleet.example', ...environment }),
  });

  return {
    services,
    mailer,
    warnings,
    pool,
    async insert(table, row) {
      const names = Object.keys(row);
      const places = names.map((_, index) => `$${index + 1}`);
      const hasId = !/^tc_[a-z]+_[a-z]+$/.test(table);
      const { rows } = await pool.query<{ id: string }>(
        `INSERT INTO ${table} (${names.join(', ')}) VALUES (${places.join(', ')}) ${hasId ? 'RETURNING id' : ''}`,
        Object.values(row).map(toParameter));
      return Number(rows[0]?.id ?? 0);
    },
    async run(job, event) {
      const sent: SentEvent[] = [];
      const attempts: Record<string, number> = {};
      const engine = new InngestTestEngine({
        function: job(() => services),
        events: [typeof event === 'string'
          ? { name: 'inngest/scheduled.timer', data: {}, ts: Date.parse(event) } : { name: event.name, data: event.data }],
        transformCtx: (context) =>
          ({ ...context, step: { ...context.step, ...createSteps(sent, attempts) } }) as unknown as Context.Any,
      });
      const { result, error } = await engine.execute();
      return { result, error, sent, attempts };
    },
    async stop() {
      await pool.end();
      await closeDb(db);
      await database.drop();
    },
  };
}
