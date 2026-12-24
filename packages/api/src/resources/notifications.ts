// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2016 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in TypeScript.
import type { RequestContext } from '../context';
import { BodyException, NullPointerException, SilentException } from '../errors';
import { parseBody } from '../json/parser';
import { ManagedUser, Notification, User } from '../model/index';
import {
  enabledNotificators, type NotificationMessage, type Notificator, requireNotificator, supportsAnnouncements,
} from '../notifications';
import { enforceLimit } from '../fleet/rate-limit';
import { json, noContent } from '../reply';
import type { Route } from '../route';
import { type Condition, equals, merge, ownedBy } from '../storage/index';
import { objectRoutes } from './objects';

export const EVENT_TYPES = [
  'commandResult', 'deviceOnline', 'deviceUnknown', 'deviceOffline', 'deviceInactive', 'queuedCommandSent',
  'deviceMoving', 'deviceStopped', 'deviceOverspeed', 'deviceFuelDrop', 'deviceFuelIncrease', 'geofenceEnter',
  'geofenceExit', 'geofenceCrossed', 'proximityEnter', 'proximityExit', 'unaccompaniedMotion', 'alarm', 'ignitionOn',
  'ignitionOff', 'maintenance', 'driverChanged', 'media',
] as const;

const typed = (types: readonly string[]) => json(types.map((type) => ({ type })));

/** Traccar has no template for the event type "test" and then uses its name for every part. */
const TEST_MESSAGE: NotificationMessage = { subject: 'test', digest: 'test', body: 'test', priority: false };

function deliver(
  context: RequestContext, notificator: Notificator, user: User, message: NotificationMessage, test: boolean,
): Promise<void> {
  const { storage, config, mailer, server } = context;
  return context.services.sendNotification({ notificator, user, message, test, storage, config, mailer, server });
}

async function listNotificators({ config, query }: RequestContext): Promise<Response> {
  const types = enabledNotificators(config);
  return typed(query.boolean('announcement') ? types.filter((type) => type !== 'command' && type !== 'web') : types);
}

async function sendTest(context: RequestContext, names: readonly string[]): Promise<Response> {
  const user = (await context.permissions.getUser(context.userId))!;
  for (const name of names) {
    await deliver(context, requireNotificator(context.config, name), user, TEST_MESSAGE, true);
  }
  return noContent();
}

async function readMessage(context: RequestContext): Promise<NotificationMessage | null> {
  const { value, source } = parseBody(await context.request.text() || 'null');
  if (value === null) return null;
  if (typeof value !== 'object' || Array.isArray(value)) {
    throw new BodyException(`Cannot construct instance of \`org.traccar.notification.NotificationMessage\`${
      source.location(0)}`);
  }
  const known = ['subject', 'digest', 'body', 'priority'];
  for (const key of Object.keys(value)) {
    if (!known.includes(key)) {
      throw new BodyException(`Unrecognized field "${key}" (class org.traccar.notification.NotificationMessage), not `
        + `marked as ignorable (4 known properties: ${known.map((name) => `"${name}"`).join(', ')})`
        // A record is built after its last member, so that is where Jackson notices.
        + `${source.location(source.text.trimEnd().length)} `
        + `(through reference chain: org.traccar.notification.NotificationMessage["${key}"])`);
    }
  }
  const { subject, digest, body, priority } = value as Record<string, unknown>;
  const text = (part: unknown) => (part == null ? '' : String(part));
  return { subject: text(subject), digest: text(digest ?? body), body: text(body), priority: priority === true };
}

/** Anyone can open an organization, so nobody may use it to send bulk mail or SMS in Fleet's name. */
async function checkAnnouncement(context: RequestContext, notificator: Notificator): Promise<void> {
  if (context.config.mode !== 'saas' || notificator === 'web') return;
  const max = Number(context.config.env('FLEET_ANNOUNCEMENTS_PER_DAY') ?? 200);
  await enforceLimit(context, { scope: 'announce', subject: String(context.tenantId), max, windowSeconds: 86_400 });
}

async function announce(context: RequestContext): Promise<Response> {
  const { userId, storage, permissions, path, query, config } = context;
  const userIds = query.longs('userId');
  const message = await readMessage(context);
  await permissions.checkManager(userId);
  const restricted = await permissions.notAdmin(userId);
  const managed = ownedBy(User, userId, ManagedUser, { excludeGroups: true });

  let users: (User | null)[];
  if (userIds.length === 0) {
    users = await storage.getObjects(User, { condition: restricted ? managed : null });
  } else {
    users = [];
    for (const id of userIds) {
      const conditions: Condition[] = [equals('id', id), ...(restricted ? [managed] : [])];
      users.push(await storage.getObject(User, { condition: merge(conditions) }));
    }
  }
  for (const user of users) {
    if (!user) {
      throw new NullPointerException('org.traccar.model.User.getTemporary()', 'user');
    }
    if (user.temporary) continue;
    const notificator = requireNotificator(config, path.string('notificator')!);
    if (!supportsAnnouncements(notificator)) {
      throw new SilentException('java.lang.UnsupportedOperationException');
    }
    if (!message) {
      throw new NullPointerException('org.traccar.notification.NotificationMessage.subject()', 'message');
    }
    await checkAnnouncement(context, notificator);
    await deliver(context, notificator, user, message, false);
  }
  return noContent();
}

export const notificationRoutes: Route[] = [
  { method: 'GET', path: '/notifications/types', handle: async () => typed(EVENT_TYPES) },
  { method: 'GET', path: '/notifications/notificators', handle: listNotificators },
  {
    method: 'POST', path: '/notifications/test',
    handle: (context) => sendTest(context, enabledNotificators(context.config)),
  },
  {
    method: 'POST', path: '/notifications/test/:notificator',
    handle: (context) => sendTest(context, [context.path.string('notificator')!]),
  },
  { method: 'POST', path: '/notifications/send/:notificator', handle: announce },
  ...objectRoutes('/notifications', Notification, {
    extended: true, sortField: 'description', searchColumns: ['description'],
  }),
];
