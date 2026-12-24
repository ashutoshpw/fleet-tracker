import { sql } from 'drizzle-orm';
import { type Config, Keys } from '../config/index';
import type { RequestContext } from '../context';
import { HttpException, IllegalArgumentException, SecurityException } from '../errors';
import { parseBody } from '../json/parser';
import { create, User } from '../model/index';
import { defineModel, long } from '../model/define';
import { empty, json, noContent } from '../reply';
import { readUploadedFile } from '../resources/server';
import { applyPassword, savePassword } from '../resources/users';
import { setUserDefaults } from '../auth/login';
import type { Route } from '../route';
import { equals, type Storage } from '../storage/index';
import { createTenant, signupOpen } from '../tenants';
import { enforceLimit } from './rate-limit';
import { w3devClientId, w3devRoutes } from './w3dev';

/** Only for the audit log. */
const Tenant = defineModel('Tenant', 'fleet_tenants', { id: long() });

async function readObject({ request }: RequestContext): Promise<Record<string, unknown>> {
  const { value } = parseBody(await request.text() || 'null');
  if (typeof value !== 'object' || value === null || Array.isArray(value)) {
    throw new IllegalArgumentException('Expected a JSON object');
  }
  return value as Record<string, unknown>;
}

function text(object: Record<string, unknown>, key: string, maximum = 128): string | null {
  const value = object[key];
  if (value == null) return null;
  if (typeof value !== 'string' || value.trim() === '' || value.length > maximum) {
    throw new IllegalArgumentException(`Invalid ${key}`);
  }
  return value.trim();
}

/** Ways to sign in that work for everyone. */
function sharedMethods(config: Config): string[] {
  return [
    ...(w3devClientId(config) ? ['w3dev'] : []),
    ...(config.has(Keys.OPENID_CLIENT_ID) ? ['openid'] : []),
  ];
}

/** Tells the sign-in page whether to ask for a password or to offer registration. */
async function lookup(context: RequestContext): Promise<Response> {
  const { storage, config } = context;
  const email = text(await readObject(context), 'email')?.toLowerCase();
  if (!email) {
    throw new IllegalArgumentException('Invalid email');
  }
  await enforceLimit(context, {
    scope: 'lookup:ip', subject: context.address ?? 'unknown', max: 30, windowSeconds: 60,
  });
  await enforceLimit(context, { scope: 'lookup:email', subject: email, max: 10, windowSeconds: 300 });

  const passwordAllowed = !config.boolean(Keys.OPENID_FORCE);
  const ldap = config.has(Keys.LDAP_URL);
  const user = await context.system(async () =>
    await storage.getObject(User, { condition: equals('email', email) })
    ?? await storage.getObject(User, { condition: equals('login', email), order: { column: 'id' } }));
  // Share links have temporary users that nobody signs in as.
  const exists = user !== null && !user.temporary;
  const password = passwordAllowed && (ldap || (exists && user.hashedPassword !== null));
  return json({ exists, methods: [...(password ? ['password'] : []), ...sharedMethods(config)] });
}

/** What a visitor can do here, for the sign-in page. */
async function info({ config }: RequestContext): Promise<Response> {
  return json({
    mode: config.mode,
    signup: signupOpen(config),
    methods: [...(config.boolean(Keys.OPENID_FORCE) ? [] : ['password']), ...sharedMethods(config)],
  });
}

async function account(context: RequestContext): Promise<Response> {
  const { storage, permissions, userId, tenantId, config } = context;
  const [tenant] = await storage.execute<{ name: string }>(
    sql`SELECT name FROM fleet_tenants WHERE id = ${tenantId}`);
  const user = await permissions.getUser(userId);
  return json({
    mode: config.mode, platformAdmin: user?.platformAdmin ?? false, tenant: { id: tenantId, name: tenant?.name ?? null },
  });
}

async function checkPlatformAdmin({ permissions, userId }: RequestContext): Promise<void> {
  if (!(await permissions.getUser(userId))?.platformAdmin) {
    throw new SecurityException('Platform administrator access required');
  }
}

interface TenantRow extends Record<string, unknown> {
  id: string;
  name: string;
  disabled: boolean;
  createdat: string;
  users: string;
  devices: string;
}

async function readTenants(storage: Storage, id?: number) {
  const rows = await storage.execute<TenantRow>(sql`
    SELECT id, name, disabled, createdat,
      (SELECT count(*) FROM tc_users WHERE tenantid = tenant.id AND NOT coalesce(temporary, false)) AS users,
      (SELECT count(*) FROM tc_devices WHERE tenantid = tenant.id) AS devices
    FROM fleet_tenants AS tenant ${id === undefined ? sql`` : sql`WHERE id = ${id}`} ORDER BY id`);
  return rows.map((row) => ({
    id: Number(row.id), name: row.name, disabled: row.disabled, createdAt: new Date(row.createdat),
    users: Number(row.users), devices: Number(row.devices),
  }));
}

/** Runs a tenant operation for a platform administrator, across tenants. */
const platform = (action: (context: RequestContext) => Promise<Response>) => async (context: RequestContext) => {
  await checkPlatformAdmin(context);
  return context.system(() => action(context));
};

async function getTenant(context: RequestContext, id = context.path.long('id')): Promise<Response> {
  const [tenant] = await readTenants(context.storage, id);
  return tenant ? json(tenant) : empty(404);
}

/** Adds a tenant, with its first administrator when the body has an email. */
async function addTenant(context: RequestContext): Promise<Response> {
  const { storage, audit, userId, config } = context;
  const body = await readObject(context);
  const name = text(body, 'name');
  if (!name) {
    throw new IllegalArgumentException('Invalid name');
  }
  const email = text(body, 'email');
  const id = await createTenant(storage, name);
  await audit.create(userId, Tenant, id);
  if (email) {
    const user = create(User, { name: text(body, 'userName') ?? email, email: email.toLowerCase() });
    setUserDefaults(user, config);
    user.administrator = true;
    user.password = typeof body.password === 'string' && body.password ? body.password : null;
    await applyPassword(user);
    await storage.execute(sql`SELECT set_config('fleet.tenant_id', ${String(id)}, true)`);
    user.id = await storage.addObject(User, user);
    await savePassword(storage, user);
  }
  return getTenant(context, id);
}

async function updateTenant(context: RequestContext): Promise<Response> {
  const { storage, audit, userId, path, firstTenantId } = context;
  const id = path.long('id');
  const body = await readObject(context);
  const name = text(body, 'name');
  const disabled = typeof body.disabled === 'boolean' ? body.disabled : null;
  if (disabled && (id === firstTenantId || id === context.tenantId)) {
    throw new IllegalArgumentException('This tenant cannot be disabled');
  }
  await storage.execute(sql`UPDATE fleet_tenants
    SET name = coalesce(${name}, name), disabled = coalesce(${disabled}, disabled) WHERE id = ${id}`);
  await audit.edit(userId, Tenant, id);
  return getTenant(context, id);
}

async function removeTenant(context: RequestContext): Promise<Response> {
  const { storage, audit, userId, path, firstTenantId } = context;
  const id = path.long('id');
  if (id === firstTenantId || id === context.tenantId) {
    throw new IllegalArgumentException('This tenant cannot be removed');
  }
  if ((await readTenants(storage, id)).length === 0) {
    throw new HttpException(404);
  }
  await storage.execute(sql`SELECT fleet_delete_tenant(${id})`);
  await audit.remove(userId, Tenant, id);
  return noContent();
}

/** Endpoints that Traccar does not have. */
export const fleetRoutes: Route[] = [
  { method: 'POST', path: '/fleet/lookup', public: true, handle: lookup },
  { method: 'GET', path: '/fleet/info', public: true, handle: info },
  { method: 'GET', path: '/fleet/account', handle: account },
  {
    method: 'GET', path: '/fleet/files/:path', public: true, produces: null,
    handle: (context) => readUploadedFile(context, context.path.string('path')!),
  },
  {
    method: 'GET', path: '/fleet/tenants',
    handle: platform(async ({ storage }) => json(await readTenants(storage))),
  },
  { method: 'POST', path: '/fleet/tenants', handle: platform(addTenant) },
  { method: 'GET', path: '/fleet/tenants/:id', handle: platform((context) => getTenant(context)) },
  { method: 'PUT', path: '/fleet/tenants/:id', handle: platform(updateTenant) },
  { method: 'DELETE', path: '/fleet/tenants/:id', handle: platform(removeTenant) },
  ...w3devRoutes,
];
