// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2012 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in TypeScript.
import type { Config } from '../config/index';
import { ApiException } from '../errors';
import type { Mailer } from '../mail/index';
import type { Event, Position, User } from '../model/index';
import type { NotificationMessage, Notificator } from '../notifications';
import type { ServerClient } from '../server-client';
import type { Storage } from '../storage/index';

/** One message for one user over one channel. */
export interface Delivery {
  notificator: Notificator;
  user: User;
  message: NotificationMessage;
  /** Nothing for a text that a manager writes. The test buttons have an event without an id. */
  event: Event | null;
  position: Position | null;
  config: Config;
  mailer: Mailer;
  server: ServerClient;
  /** Runs work in a transaction of the user's tenant. */
  inTenant<T>(work: (storage: Storage) => Promise<T>): Promise<T>;
}

/** A message that was not delivered. Clients of the test button see the text. */
export class DeliveryException extends ApiException {
  constructor(
    message: string,
    /** Whether the same message can go through later. */
    readonly temporary: boolean,
    javaClass = 'org.traccar.notification.MessageException',
  ) {
    super(javaClass, message);
  }
}

export const notConfigured = (what: string): DeliveryException => new DeliveryException(`Missing ${what} configuration`, false);
