// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2016 - 2026 Anton Tananaev (anton@traccar.org),
// Copyright 2017 - 2018 Andrey Kunitsyn (andrey@traccar.org), Apache License 2.0. Modified: rewritten in TypeScript.
import { getBoolean, getString, type NotificationMessage, TimeZone, userLanguage, userSetting, userTimeZone } from '@fleet/api/jobs';
import {
  Device, Driver, Event, Geofence, Maintenance, type Notification, Position, type Server, type User,
} from '@fleet/api/models';
import alarms from './alarms.json';
import templates from './templates.json';
import { dateTool, escapeTool, numberTool, subject } from './tools';
import { type Context, render } from './velocity';

const DEFAULT_LANGUAGE = 'en';
const TEMPLATES: Record<string, Record<string, string>> = templates;
const ALARMS: Record<string, Record<string, string>> = alarms;

/** Who gets the message, and what is the same in every message. */
export interface Recipient {
  server: Server;
  user: User;
  /** Address of the web app, without a slash at the end. */
  webUrl: string;
  /** Signs the user in for the link that ends notifications. */
  token: string;
}

/** The template in a language, in English when there is none, or null for an unknown name. */
function findTemplate(language: string | null, name: string): string | null {
  return (language && TEMPLATES[language]?.[name]) || TEMPLATES[DEFAULT_LANGUAGE]![name] || null;
}

/** Port of TextTemplateFormatter. */
export function formatMessage(
  { server, user, webUrl, token }: Recipient, name: string, values: Context = {}, priority = false,
): NotificationMessage {
  const language = userLanguage(server, user);
  const template = findTemplate(language, name);
  if (template === null) {
    return { subject: name, digest: name, body: name, priority };
  }
  const context: Context = {
    webUrl, token, language, dateTool, numberTool,
    esc: escapeTool, locale: 'en', timezone: new TimeZone(userTimeZone(server, user)), ...values,
  };
  const body = render(template, context);
  const text = (value: unknown) => (value == null ? '' : String(value));
  return { subject: text(context.subject), digest: text(context.digest ?? body), body, priority };
}

/** What an event is about. The caller looks these up. */
export interface EventDetails {
  notification: Notification | null;
  event: Event;
  position: Position | null;
  device: Device;
  geofence: Geofence | null;
  maintenance: Maintenance | null;
  driver: Driver | null;
}

/** The driver that an event or its position names. */
export const driverUniqueId = ({ event, position }: Pick<EventDetails, 'event' | 'position'>): string | null =>
  getString(event.attributes, 'driverUniqueId') ?? (position && getString(position.attributes, 'driverUniqueId'));

/** Port of NotificationFormatter. */
export function formatEvent(recipient: Recipient, details: EventDetails): NotificationMessage {
  const { server, user } = recipient;
  const { notification, event, position, device, geofence, maintenance, driver } = details;
  const names = ALARMS[userLanguage(server, user) ?? DEFAULT_LANGUAGE] ?? ALARMS[DEFAULT_LANGUAGE]!;
  return formatMessage(recipient, event.type!, {
    device: subject(Device, device),
    event: subject(Event, event),
    translations: { get: (key: string) => names[key] ?? null },
    position: subject(Position, position),
    speedUnit: position && (userSetting(server, user, 'speedUnit') ?? 'kn'),
    geofence: subject(Geofence, geofence),
    maintenance: subject(Maintenance, maintenance),
    driver: subject(Driver, driver),
  }, notification !== null && getBoolean(notification.attributes, 'priority'));
}
