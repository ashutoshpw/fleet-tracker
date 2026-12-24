// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2022 - 2025 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in TypeScript.
import { getString } from './json/attributes';
import type { Server, User } from './model/index';

/** A preference such as `speedUnit` or `timezone`: the user's own, or the server's when it is forced or alone. */
export function userSetting(server: Server, user: User, key: string): string | null {
  const own = getString(user.attributes, key);
  const shared = getString(server.attributes, key);
  return server.forceSettings ? shared ?? own : own ?? shared;
}

export const userLanguage = (server: Server, user: User): string | null => userSetting(server, user, 'language');

/** IANA name of the user's time zone; UTC when there is none or it is unknown. */
export function userTimeZone(server: Server, user: User): string {
  const zone = userSetting(server, user, 'timezone');
  if (!zone) return 'UTC';
  try {
    new Intl.DateTimeFormat('en', { timeZone: zone });
    return zone;
  } catch {
    return 'UTC';
  }
}

/** Formats dates as yyyy-MM-dd HH:mm:ss in a time zone. */
export function dateTimeFormatter(timeZone: string): (date: Date) => string {
  const format = new Intl.DateTimeFormat('en-US', {
    timeZone, hourCycle: 'h23', year: 'numeric', month: '2-digit', day: '2-digit', hour: '2-digit', minute: '2-digit',
    second: '2-digit',
  });
  return (date) => {
    const parts = Object.fromEntries(format.formatToParts(date).map(({ type, value }) => [type, value]));
    return `${parts.year}-${parts.month}-${parts.day} ${parts.hour}:${parts.minute}:${parts.second}`;
  };
}
