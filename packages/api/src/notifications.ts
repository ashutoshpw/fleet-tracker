// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2018 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in TypeScript.
import { type Config, Keys } from './config/index';
import { ApiException, RuntimeException, UnavailableException } from './errors';
import type { Mailer } from './mail/index';
import { create, Event, type User } from './model/index';
import type { ServerClient } from './server-client';
import type { Storage } from './storage/index';

/** Every channel that notifications can use. Configuration decides which ones are on. */
export const NOTIFICATORS = [
  'command', 'web', 'mail', 'sms', 'firebase', 'traccar', 'telegram', 'whatsapp', 'pushover',
] as const;
export type Notificator = (typeof NOTIFICATORS)[number];

export interface NotificationMessage {
  subject: string;
  /** Short text for channels without markup. */
  digest: string;
  /** HTML, for mail. */
  body: string;
  priority: boolean;
}

export interface NotificationRequest {
  notificator: Notificator;
  user: User;
  message: NotificationMessage;
  /** True for the test buttons, false for announcements that a manager writes. */
  test: boolean;
  storage: Storage;
  config: Config;
  mailer: Mailer;
  server: ServerClient;
}

/** Channels that carry events only, never a text that a manager writes. */
export const supportsAnnouncements = (notificator: Notificator): boolean =>
  notificator !== 'web' && notificator !== 'command';

/** Rejects with an ApiException when the message could not be delivered; clients show its text. */
export type NotificationSender = (request: NotificationRequest) => Promise<void>;

/** Channels that are switched on, in the order of the configuration. */
export const enabledNotificators = (config: Config): string[] =>
  [...new Set(config.string(Keys.NOTIFICATOR_TYPES).split(',').filter(Boolean))];

export function requireNotificator(config: Config, name: string): Notificator {
  const notificator = NOTIFICATORS.find((known) => known === name);
  if (!notificator || !enabledNotificators(config).includes(name)) {
    throw new RuntimeException(`Failed to get notificator ${name}`);
  }
  return notificator;
}

/** The channels that need no other service: mail, browsers and commands. */
export const sendBasicNotification: NotificationSender = async (request) => {
  const { notificator, user, message, mailer, server } = request;
  switch (notificator) {
    case 'mail':
      return mailer.send({ to: user.email ?? '', subject: message.subject, html: message.body, text: message.digest });
    case 'web':
      // Without a Fleet server no browser is connected, so there is nobody to show it to.
      return server.configured ? server.pushEvent([user.id], create(Event, {
        type: 'test', eventTime: new Date(), attributes: { message: message.digest },
      })) : undefined;
    case 'command':
      throw new ApiException('org.traccar.notification.MessageException', 'Saved command not provided');
    default:
      throw new UnavailableException(`Notificator ${notificator} is not set up`);
  }
};
