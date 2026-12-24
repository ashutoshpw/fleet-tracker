import type { Transaction } from '@fleet/db';
import { sql } from 'drizzle-orm';
import type { Config } from './config/index';
import { SecurityException } from './errors';
import { User } from './model/index';
import type { Storage } from './storage/index';

/** The tenant of visitors without an account; it always exists and cannot be deleted. */
export async function firstTenantId(tx: Transaction): Promise<number> {
  const { rows } = await tx.execute<{ id: string | null }>(sql`SELECT min(id) AS id FROM fleet_tenants`);
  if (!rows[0]?.id) {
    throw new Error('The database has no tenant. Run the migrations.');
  }
  return Number(rows[0].id);
}

/** Adds a tenant with its own server settings. Needs system mode. */
export async function createTenant(storage: Storage, name: string): Promise<number> {
  const [tenant] = await storage.execute<{ id: string }>(
    sql`INSERT INTO fleet_tenants (name) VALUES (${name.slice(0, 128)}) RETURNING id`);
  const id = Number(tenant!.id);
  await storage.execute(sql`INSERT INTO tc_servers (tenantid) VALUES (${id})`);
  return id;
}

/** Whether nobody has registered yet. Needs system mode to look across tenants. */
export async function hasNoUsers(storage: Storage): Promise<boolean> {
  const users = await storage.getObjects(User, { columns: { include: ['id'] }, order: { column: 'id', limit: 1 } });
  return users.length === 0;
}

/** Whether anyone may open an account, which in saas mode comes with a new tenant. */
export const signupOpen = (config: Config): boolean =>
  config.mode === 'saas' && config.env('FLEET_SIGNUP')?.toLowerCase() !== 'false';

/**
 * Stores someone who has no account yet, in the tenant where they belong: the very first user in the
 * first tenant, and in saas mode every later one as administrator of a new tenant. The first user also
 * looks after the tenants, so FLEET_OWNER_EMAIL can say whose email it has to be. Needs system mode; the user's tenant becomes the default for new rows.
 */
export async function placeNewUser(storage: Storage, config: Config, user: User, firstTenant: number): Promise<User> {
  const first = await hasNoUsers(storage);
  const owner = config.env('FLEET_OWNER_EMAIL')?.trim().toLowerCase();
  if (first && owner && user.email?.trim().toLowerCase() !== owner) {
    throw new SecurityException('The first account belongs to the owner of this server');
  }
  const ownTenant = !first && config.mode === 'saas';
  const tenantId = ownTenant ? await createTenant(storage, user.name ?? user.email ?? 'Fleet') : firstTenant;
  if (first || ownTenant) {
    user.administrator = true;
  }
  await storage.execute(sql`SELECT set_config('fleet.tenant_id', ${String(tenantId)}, true)`);
  user.id = await storage.addObject(User, user);
  user.tenantId = tenantId;
  if (first) {
    await storage.execute(sql`UPDATE tc_users SET platformadmin = true WHERE id = ${user.id}`);
    user.platformAdmin = true;
  }
  return user;
}
