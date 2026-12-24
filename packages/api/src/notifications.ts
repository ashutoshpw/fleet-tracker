// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2018 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in TypeScript.
import { type Config, Keys } from './config/index';
import { RuntimeException } from './errors';
import type { Mailer } from './mail/index';
import type { User } from './model/index';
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
