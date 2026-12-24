// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2015 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in TypeScript, with tenants.
import { sql } from 'drizzle-orm';
import { createHash } from '../auth/hashing';
import { setUserDefaults } from '../auth/login';
import { createTotpKey } from '../auth/totp';
import type { RequestContext } from '../context';
import { NullPointerException, SecurityException } from '../errors';
import { enforceLimit } from '../fleet/rate-limit';
import { getBoolean } from '../json/attributes';
import { writeValue } from '../json/writer';
import { create, Device, ManagedUser, User } from '../model/index';
import { entities, entity, jsonText } from '../reply';
import type { Route } from '../route';
import { type Condition, equals, ownedBy, ownersOf, type Storage } from '../storage/index';
import { hasNoUsers, placeNewUser, signupOpen } from '../tenants';
import { getSingle, listQuery, removeObject, updateObject } from './objects';

/** Turns the plain password of a request into its hash and forgets it. */
export async function applyPassword(user: User): Promise<void> {
  if (user.password) {
    const { hash, salt } = await createHash(user.password);
    user.hashedPassword = hash;
    user.salt = salt;
  }
  user.password = null;
}

export function savePassword(storage: Storage, user: User): Promise<void> {
  return storage.updateObject(User, user, {
    columns: { include: ['hashedPassword', 'salt'] }, condition: equals('id', user.id),
  });
}

async function listUsers(context: RequestContext): Promise<Response> {
  const { userId, storage, permissions, query } = context;
  const requested = query.long('userId');
  const deviceId = query.long('deviceId');
  const conditions: Condition[] = [];
  if (requested > 0) {
    await permissions.checkUser(userId, requested);
    conditions.push(ownedBy(User, requested, ManagedUser, { excludeGroups: true }));
  } else if (await permissions.notAdmin(userId)) {
    conditions.push(ownedBy(User, userId, ManagedUser, { excludeGroups: true }));
  }
  if (deviceId > 0) {
    await permissions.checkManager(userId);
    await permissions.checkPermission(Device, userId, deviceId);
    conditions.push(ownersOf(User, Device, deviceId, { excludeGroups: true }));
  }
  return entities(User, await storage.getObjects(
    User, listQuery(context, conditions, ['name', 'email'], 'name')));
}

async function checkManagerLimit({ storage, userId }: RequestContext, limit: number): Promise<void> {
  if (limit <= 0) return;
  const users = await storage.getObjects(User, {
    columns: { include: ['id'] }, condition: ownedBy(User, userId, ManagedUser, { excludeGroups: true }),
  });
  if (users.length >= limit) {
    throw new SecurityException('Manager user limit reached');
  }
}

/** Checks a registration: nobody is signed in, or a user who does not manage others. */
async function checkRegistration(context: RequestContext, user: User, anonymous: boolean): Promise<void> {
  const { permissions, config } = context;
  if (anonymous && config.mode === 'saas' && context.address) {
    await enforceLimit(context, { scope: 'signup:ip', subject: context.address, max: 20, windowSeconds: 86_400 });
  }
  const first = await context.system(() => hasNoUsers(context.storage));
  const server = await permissions.getServer();
  if (first) {
    user.administrator = true;
  } else if (!server.registration && !(anonymous && signupOpen(config))) {
    throw new SecurityException('Registration disabled');
  }
  if (getBoolean(server.attributes, 'totpForce') && user.totpKey === null) {
    throw new SecurityException('One-time password key is required');
  }
  setUserDefaults(user, config);
}

async function addUser(context: RequestContext): Promise<Response> {
  const { userId, storage, permissions, audit, config } = context;
  const user = await context.body(User);
  const current = userId > 0 ? await permissions.getUser(userId) : null;
  const manages = current !== null && current.userLimit !== 0;
  if (!current?.administrator) {
    await permissions.checkUserUpdate(userId, create(User), user);
    if (manages) {
      await checkManagerLimit(context, current.userLimit);
    } else {
      await checkRegistration(context, user, current === null);
    }
  }
  await applyPassword(user);

  if (current) {
    user.id = await storage.addObject(User, user);
  } else {
    await context.system(() => placeNewUser(storage, config, user, context.firstTenantId));
    await context.actAs(null, user.tenantId);
  }
  await savePassword(storage, user);

  await audit.create(userId, User, user.id);
  if (manages) {
    await storage.addLink({ owner: User, ownerId: userId, property: ManagedUser, propertyId: user.id });
    await audit.link(userId, User, userId, ManagedUser, user.id);
  }
  return entity(User, user);
}

/** Notification tokens and accepted terms are the only things that a read-only user may change. */
function changesOnlyFreeAttributes(before: User, after: User): boolean {
  const comparable = (user: User) => {
    const attributes = { ...user.attributes };
    delete attributes.notificationTokens;
    delete attributes.termsAccepted;
    const members = Object.keys(attributes).sort()
      .map((key) => `${key}:${writeValue({ value: attributes[key] })}`);
    const { attributes: _, hashedPassword: _hash, salt: _salt, password: _password, tenantId: _tenant,
      platformAdmin: _admin, emailVerified: _verified, ...rest } = user;
    return JSON.stringify([rest, members]);
  };
  return comparable(before) === comparable(after);
}

function updateUser(context: RequestContext): Promise<Response> {
  const { userId, storage, permissions, config } = context;
  return updateObject(context, User, async (after) => {
    const before = await storage.getById(User, after.id);
    if (!before) {
      throw new NullPointerException('org.traccar.model.User.getAdministrator()', 'before');
    }
    if (config.mode === 'saas') await permissions.checkPlatformAdmin(userId, before);
    await permissions.checkUserUpdate(userId, before, after);
    await applyPassword(after);
    if (before.emailVerified && before.email !== after.email) {
      await storage.execute(sql`UPDATE tc_users SET emailverified = false WHERE id = ${before.id}`);
    }
    return changesOnlyFreeAttributes((await permissions.getUser(userId))!, after);
  });
}

async function removeUser(context: RequestContext): Promise<Response> {
  const { userId, storage, permissions, config } = context;
  const id = context.path.long('id');
  const user = config.mode === 'saas' ? await storage.getById(User, id) : null;
  if (user) await permissions.checkPlatformAdmin(userId, user);
  const response = await removeObject(context, User);
  if (id === userId) {
    await context.system(() => context.sessions.invalidate());
  }
  return response;
}

async function generateTotpKey({ permissions }: RequestContext): Promise<Response> {
  if (!getBoolean((await permissions.getServer()).attributes, 'totpEnable')) {
    throw new SecurityException('One-time password is disabled');
  }
  return jsonText(createTotpKey());
}

export const userRoutes: Route[] = [
  { method: 'GET', path: '/users', handle: listUsers },
  { method: 'POST', path: '/users', public: true, handle: addUser },
  { method: 'POST', path: '/users/totp', public: true, handle: generateTotpKey },
  { method: 'GET', path: '/users/:id', handle: (context) => getSingle(context, User) },
  { method: 'PUT', path: '/users/:id', handle: updateUser },
  { method: 'DELETE', path: '/users/:id', handle: removeUser },
];
