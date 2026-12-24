import { sql } from 'drizzle-orm';
import { drizzle, type NodePgDatabase } from 'drizzle-orm/node-postgres';
import { Pool, type PoolConfig } from 'pg';
import * as schema from './schema/index';

export type Database = NodePgDatabase<typeof schema> & { $client: Pool };
export type Transaction = Parameters<Parameters<Database['transaction']>[0]>[0];

/** Role that tenant work switches to when the login role itself bypasses row-level security. */
export const APP_ROLE = 'fleet_app';

export function createDb(url: string, options: Omit<PoolConfig, 'connectionString'> = {}): Database {
  const pool = new Pool({ connectionString: url, max: 10, idleTimeoutMillis: 10_000, ...options });
  // An idle connection that the server closes must not crash the process; the next query reconnects.
  pool.on('error', () => {});
  return drizzle(pool, { schema }) as Database;
}

export async function closeDb(db: Database): Promise<void> {
  await db.$client.end();
}

const tenantRoles = new WeakMap<Pool, Promise<string | null>>();

async function detectTenantRole(pool: Pool): Promise<string | null> {
  const { rows } = await pool.query<{ bypass: boolean; member: boolean }>(
    `SELECT (r.rolsuper OR r.rolbypassrls) AS bypass,
       EXISTS (SELECT 1 FROM pg_roles a WHERE a.rolname = $1 AND pg_has_role(current_user, a.oid, 'MEMBER')) AS member
     FROM pg_roles r WHERE r.rolname = current_user`,
    [APP_ROLE],
  );
  if (!rows[0]?.bypass) {
    return null;
  }
  if (!rows[0].member) {
    throw new Error(
      `The database user bypasses row-level security and cannot switch to role ${APP_ROLE}. `
      + 'Run the migrations as a user that may create roles, or connect as a user without BYPASSRLS.',
    );
  }
  return APP_ROLE;
}

/** The role for tenant work, or null when the login role already obeys row-level security. */
function tenantRole(db: Database): Promise<string | null> {
  const pool = db.$client;
  let role = tenantRoles.get(pool);
  if (!role) {
    role = detectTenantRole(pool);
    // A failed check (for example, the database is still starting) is tried again next time.
    role.catch(() => tenantRoles.delete(pool));
    tenantRoles.set(pool, role);
  }
  return role;
}

/** Limits the rest of the transaction to one tenant. */
export async function enterTenant(db: Database, tx: Transaction, tenantId: number): Promise<void> {
  const role = await tenantRole(db);
  await tx.execute(sql`SELECT
    set_config('fleet.tenant_id', ${String(tenantId)}, true),
    set_config('fleet.system', '', true)
    ${role ? sql`, set_config('role', ${role}, true)` : sql``}`);
}

/** Lifts the tenant filter for the rest of the transaction. New rows still belong to the tenant, if one is given. */
export async function enterSystem(tx: Transaction, tenantId?: number): Promise<void> {
  await tx.execute(sql`SELECT
    set_config('role', 'none', true),
    set_config('fleet.system', 'on', true)
    ${tenantId === undefined ? sql`` : sql`, set_config('fleet.tenant_id', ${String(tenantId)}, true)`}`);
}

/** Runs fn in a transaction that only sees and writes rows of one tenant. */
export async function withTenant<T>(
  db: Database, tenantId: number, fn: (tx: Transaction) => Promise<T>,
): Promise<T> {
  await tenantRole(db);
  return db.transaction(async (tx) => {
    await enterTenant(db, tx, tenantId);
    return fn(tx);
  });
}

/** Runs fn in a transaction that sees every tenant. Inserts must name their tenant, or pass tenantId here. */
export async function withSystem<T>(
  db: Database, fn: (tx: Transaction) => Promise<T>, tenantId?: number,
): Promise<T> {
  return db.transaction(async (tx) => {
    await enterSystem(tx, tenantId);
    return fn(tx);
  });
}
