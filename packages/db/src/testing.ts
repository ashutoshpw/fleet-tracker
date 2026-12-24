import { Client } from 'pg';
import { migrateDatabase } from './migrate';

/** Admin connection for tests, by default the development Postgres. Needs the right to create databases and roles. */
export const TEST_DATABASE_URL =
  process.env.TEST_DATABASE_URL ?? 'postgres://fleet_super:fleet@localhost:5433/postgres';

export interface TestDatabase {
  /** Connects as an ordinary role that owns the database, like on a managed Postgres. */
  url: string;
  /** Connects as the admin role, which skips row-level security. */
  adminUrl: string;
  drop(): Promise<void>;
}

async function admin<T>(fn: (client: Client) => Promise<T>): Promise<T> {
  const client = new Client({ connectionString: TEST_DATABASE_URL, connectionTimeoutMillis: 5_000 });
  await client.connect();
  try {
    return await fn(client);
  } finally {
    await client.end();
  }
}

export async function testDatabaseAvailable(): Promise<boolean> {
  try {
    await admin((client) => client.query('SELECT 1'));
    return true;
  } catch (error) {
    if (process.env.TEST_DATABASE_URL) {
      throw error;
    }
    console.warn('Database tests are skipped: no Postgres at the default address. Set TEST_DATABASE_URL to run them.');
    return false;
  }
}

/** Creates and migrates a database of its own, owned by a role that is not a superuser. */
export async function createTestDatabase(prefix = 'fleet_test'): Promise<TestDatabase> {
  const name = `${prefix}_${process.pid}_${crypto.randomUUID().slice(0, 8)}`;
  await admin(async (client) => {
    await client.query(`CREATE ROLE ${name} LOGIN PASSWORD 'test' NOSUPERUSER NOCREATEROLE NOBYPASSRLS`);
    await client.query(`CREATE DATABASE ${name} OWNER ${name}`);
  });
  const adminUrl = new URL(TEST_DATABASE_URL);
  adminUrl.pathname = `/${name}`;
  const url = new URL(adminUrl);
  url.username = name;
  url.password = 'test';
  await migrateDatabase(url.href);
  return {
    url: url.href,
    adminUrl: adminUrl.href,
    drop: () => admin(async (client) => {
      await client.query(`DROP DATABASE IF EXISTS ${name} WITH (FORCE)`);
      await client.query(`DROP ROLE IF EXISTS ${name}`);
    }),
  };
}
