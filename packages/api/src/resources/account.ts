// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2021 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in TypeScript, with tenants.
import { sql } from 'drizzle-orm';
import { Keys } from '../config/index';
import type { RequestContext } from '../context';
import { ApiException, HttpException, NullPointerException, SecurityException } from '../errors';
import { enforceLimit } from '../fleet/rate-limit';
import { getBoolean } from '../json/attributes';
import { writeDate } from '../json/writer';
import { passwordResetMail } from '../mail/index';
import { create, Device, Group, Notification, User } from '../model/index';
import { empty, entities, jsonText, noContent } from '../reply';
import { FORM_TYPE, type Route } from '../route';
import { and, equals, ownedBy } from '../storage/index';
import { userLanguage } from '../user-settings';
import { markVerified } from '../auth/login';
import { hashSecret } from '../auth/sessions';
import { applyPassword, savePassword } from './users';

const FORM = [FORM_TYPE];

async function resetPassword(context: RequestContext): Promise<Response> {
  const { storage, permissions, tokens, mailer, config } = context;
  const email = (await context.form()).string('email');
  if (email === null) {
    throw new NullPointerException('String.toLowerCase(java.util.Locale)', 'email');
  }
  await enforceLimit(context, { scope: 'reset:email', subject: email.toLowerCase(), max: 5, windowSeconds: 900 });
  const user = await context.system(() =>
    storage.getObject(User, { condition: equals('email', email.toLowerCase()) }));
  if (user) {
    await context.actAs(user);
    const server = await permissions.getServer();
    await mailer.send(passwordResetMail({
      to: user.email!,
      language: userLanguage(server, user),
      webUrl: config.webUrl,
      token: await tokens.generate(user.id, null, 'password', user.email),
    }));
  }
  return empty();
}

async function updatePassword(context: RequestContext): Promise<Response> {
  const { storage, tokens } = context;
  const form = await context.form();
  return context.system(async () => {
    const { userId, emailHash } = await tokens.verify(storage, form.string('token'), 'password');
    const user = await storage.getById(User, userId);
    if (!user) return empty(404);
    user.password = form.string('password');
    await applyPassword(user);
    await savePassword(storage, user);
    // The link came by mail, unless this is some other token of the account or the address has changed since.
    if (emailHash !== null && emailHash === hashSecret(user.email ?? '')) {
      await markVerified(storage, user.id);
    }
    // Whoever used the account until now has to sign in again.
    await storage.execute(sql`DELETE FROM fleet_sessions WHERE userid = ${user.id}`);
    return empty();
  });
}

type Shared = typeof Device | typeof Group;

/** The temporary user behind a share link, found or created. */
async function shareUser(
  context: RequestContext, model: Shared, id: number, expiration: Date | null, add: boolean,
): Promise<User> {
  const { storage, permissions, config, userId } = context;
  const user = (await permissions.getUser(userId))!;
  if (getBoolean((await permissions.getServer()).attributes, Keys.DEVICE_SHARE_DISABLE.key)) {
    throw new SecurityException('Sharing is disabled');
  }
  if (user.temporary) {
    throw new SecurityException('Temporary user');
  }

  const isDevice = model.name === 'Device';
  const object = await storage.getObject(isDevice ? Device : Group, {
    condition: and(equals('id', id), ownedBy(User, user.id, model)),
  }) as Device | Group | null;
  if (!object) {
    throw new NullPointerException(
      isDevice ? 'org.traccar.model.Device.getUniqueId()' : 'org.traccar.model.BaseModel.getId()', 'object');
  }
  const suffix = isDevice ? (object as Device).uniqueId : `group:${object.id}`;
  const email = `${user.email}:${suffix}`.toLowerCase();

  const existing = await storage.getObject(User, { condition: equals('email', email) });
  if (existing) {
    if (add) throw new HttpException(409);
    return existing;
  }
  if (!add) {
    throw new HttpException(404);
  }
  const limit = user.expirationTime;
  const share = create(User, {
    name: object.name,
    email,
    expirationTime: !limit || (expiration && expiration <= limit) ? expiration : limit,
    temporary: true,
    readonly: true,
    limitCommands: user.limitCommands || !config.boolean(Keys.WEB_SHARE_DEVICE_COMMANDS),
    disableReports: user.disableReports || !config.boolean(Keys.WEB_SHARE_DEVICE_REPORTS),
  });
  share.id = await storage.addObject(User, share);
  await storage.addLink({ owner: User, ownerId: share.id, property: model, propertyId: id });
  return share;
}

async function shareLink({ tokens }: RequestContext, share: User): Promise<Response> {
  const token = await tokens.generate(share.id, share.expirationTime, 'access');
  return jsonText(`{"token":"${token}","expiration":${share.expirationTime ? writeDate(share.expirationTime) : 'null'}}`);
}

function shareRoutes(path: string, model: Shared, parameter: string): Route[] {
  return [
    {
      method: 'GET', path,
      handle: async (context) =>
        shareLink(context, await shareUser(context, model, context.query.long(parameter), null, false)),
    },
    {
      method: 'POST', path, consumes: FORM,
      async handle(context) {
        const form = await context.form();
        return shareLink(context, await shareUser(context, model, form.long(parameter), form.date('expiration'), true));
      },
    },
    {
      method: 'DELETE', path: `${path}/:id`,
      async handle(context) {
        const share = await shareUser(context, model, context.path.long('id'), null, false);
        await context.storage.removeObjects(User, equals('id', share.id));
        return noContent();
      },
    },
  ];
}

/** Continues the request in the tenant of the user that an unsubscribe link belongs to. */
async function notificationUser(context: RequestContext): Promise<number> {
  const token = context.query.string('token');
  if (token === null) {
    throw new ApiException(
      'java.lang.NullPointerException', 'Cannot load from byte/boolean array because "data" is null');
  }
  const user = await context.system(async () => {
    const { userId } = await context.tokens.verify(context.storage, token, 'notifications');
    return context.storage.getById(User, userId);
  });
  if (user) await context.actAs(user);
  return user?.id ?? 0;
}

async function listSubscriptions(context: RequestContext): Promise<Response> {
  const userId = await notificationUser(context);
  return entities(Notification, userId === 0 ? [] : await context.storage.getObjects(Notification, {
    columns: { include: ['id', 'description', 'type', 'notificators'] },
    condition: ownedBy(User, userId, Notification),
  }));
}

async function unsubscribe(context: RequestContext): Promise<Response> {
  const userId = await notificationUser(context);
  const id = context.path.long('id');
  if (userId > 0) {
    await context.storage.removeObjects(
      Notification, and(equals('id', id), ownedBy(User, userId, Notification)));
    await context.audit.remove(userId, Notification, id);
  }
  return noContent();
}

export const accountRoutes: Route[] = [
  { method: 'POST', path: '/password/reset', public: true, consumes: FORM, handle: resetPassword },
  { method: 'POST', path: '/password/update', public: true, consumes: FORM, handle: updatePassword },
  ...shareRoutes('/share/device', Device, 'deviceId'),
  ...shareRoutes('/share/group', Group, 'groupId'),
  { method: 'GET', path: '/unsubscribe', public: true, handle: listSubscriptions },
  { method: 'DELETE', path: '/unsubscribe/:id', public: true, handle: unsubscribe },
];
