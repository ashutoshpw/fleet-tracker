// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2016 - 2026 Anton Tananaev (anton@traccar.org),
// Copyright 2017 - 2018 Andrey Kunitsyn (andrey@traccar.org), Apache License 2.0. Modified: rewritten in TypeScript.
import { type Notificator, readEntity } from '@fleet/api/jobs';
import {
  Command, Device, Driver, type Entity, Event, type Fields, Geofence, Maintenance, type Model, Notification, Position, type Server, User,
} from '@fleet/api/models';
import { deliver, DeliveryException } from '@fleet/api/notificators';
import { and, equals, ownedBy, type Storage } from '@fleet/api/storage';
import { inngest } from '../client';
import { type NotificationRequested, notificationRequested } from '../events';
import { attempt } from '../failure';
import { recipientOf } from '../recipient';
import { inTenant, type Services, tenantServer } from '../services';
import { driverUniqueId, type EventDetails, formatEvent } from '../templates/formatter';

/** Reads the JSON of an object, without members that the model does not have. */
function fromJson<F extends Fields>(model: Model<F>, json: Record<string, unknown>): Entity<F> | null {
  const known = Object.entries(json).filter(([key]) => key in model.fields);
  return readEntity(model, JSON.stringify(Object.fromEntries(known)));
}

interface Subject extends EventDetails {
  server: Server;
  user: User;
}

/** Everything that a message mentions, or null when something of it is gone by now. */
async function findSubject(storage: Storage, data: NotificationRequested, userId: number): Promise<Subject | null> {
  const user = await storage.getById(User, userId);
  // The stored event tells 60.0 from 60, which JSON on its way through Inngest does not.
  const event = await storage.getById(Event, data.eventId) ?? fromJson(Event, data.event);
  const device = event && await storage.getById(Device, event.deviceId);
  const notification = await storage.getById(Notification, data.notificationId);
  if (!user || !event || !device || !notification) return null;

  const position = data.position && fromJson(Position, data.position);
  const driverId = driverUniqueId({ event, position });
  return {
    server: await tenantServer(storage), user, event, position, device, notification,
    geofence: event.geofenceId > 0 ? await storage.getById(Geofence, event.geofenceId) : null,
    maintenance: event.maintenanceId > 0 ? await storage.getById(Maintenance, event.maintenanceId) : null,
    driver: driverId === null ? null : await storage.getObject(Driver, {
      condition: and(equals('uniqueId', driverId), ownedBy(Device, device.id, Driver)),
    }),
  };
}

/** Port of NotificatorCommand. */
async function sendSavedCommand(services: Services, data: NotificationRequested, { notification, device }: Subject): Promise<void> {
  const id = notification?.commandId ?? 0;
  const command = id > 0 ? await inTenant(services, data.tenantId, (storage) => storage.getById(Command, id)) : null;
  if (!command) throw new DeliveryException('Saved command not provided', false);
  await services.server.sendCommand({ ...command, deviceId: device.id });
}

async function notify(services: Services, data: NotificationRequested, userId: number, notificator: Notificator): Promise<void> {
  const subject = await inTenant(services, data.tenantId, (storage) => findSubject(storage, data, userId));
  if (subject === null) return;
  if (notificator === 'command') return sendSavedCommand(services, data, subject);
  const { server, user, event, position } = subject;
  await deliver({
    notificator, user, event, position, config: services.config, mailer: services.mailer, server: services.server,
    message: formatEvent(await recipientOf(services, server, user), subject),
    inTenant: (work) => inTenant(services, data.tenantId, work),
  });
}

/** Sends the messages of one event and one notification, each in a step that is tried again on its own. */
export const deliverNotification = (services: () => Services) => inngest.createFunction({
  id: 'deliver-notification',
  name: 'Deliver a notification',
  triggers: [notificationRequested],
  idempotency: 'string(event.data.eventId) + "-" + string(event.data.notificationId)',
  // One busy tenant must not keep the others waiting.
  concurrency: { key: 'string(event.data.tenantId)', limit: 5 },
  retries: 5,
}, async ({ event: { data }, step }) => {
  const messages = data.userIds.flatMap((userId) => data.notificators.map((name) => ({ userId, name })));
  const results = await Promise.allSettled(messages.map(({ userId, name }) => step.run(`${name}-to-${userId}`, () => {
    const { logger } = services();
    const fields = { tenantId: data.tenantId, eventId: data.eventId, notificationId: data.notificationId, userId, notificator: name };
    return attempt(logger, 'Notification failed', fields, () => notify(services(), data, userId, name as Notificator));
  })));
  const failed = results.filter(({ status }) => status === 'rejected').length;
  return { sent: results.length - failed, failed };
});
