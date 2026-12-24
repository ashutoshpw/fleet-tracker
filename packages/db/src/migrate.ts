import { drizzle } from 'drizzle-orm/node-postgres';
import { migrate } from 'drizzle-orm/node-postgres/migrator';
import { fileURLToPath } from 'node:url';
import { Client } from 'pg';

const MIGRATION_LOCK = 7_233_801;

/** Applies pending migrations in order and prepares position partitions. Safe to run again. */
export async function migrateDatabase(url: string): Promise<void> {
  const client = new Client({ connectionString: url });
  await client.connect();
  try {
    await client.query('SELECT pg_advisory_lock($1)', [MIGRATION_LOCK]);
    await migrate(drizzle(client), {
      migrationsFolder: fileURLToPath(new URL('../migrations', import.meta.url)),
    });
    await client.query('SELECT fleet_ensure_position_partitions(7, 31)');
  } finally {
    // Ending the session also releases the lock.
    await client.end();
  }
}

if (import.meta.main) {
  // Migrations need a session of their own, which a transaction pooler doesn't give.
  const url = process.env.DATABASE_URL_DIRECT || process.env.DATABASE_URL;
  if (!url) {
    console.error('DATABASE_URL is not set.');
    process.exit(1);
  }
  await migrateDatabase(url);
  console.log('Database is up to date.');
}
