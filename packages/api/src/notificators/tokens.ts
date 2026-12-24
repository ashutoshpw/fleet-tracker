// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2012 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in TypeScript.
import { getString } from '../json/attributes';
import { User } from '../model/index';
import { equals } from '../storage/index';
import type { Delivery } from './delivery';

const KEY = 'notificationTokens';

/** Tokens of the user's phones and browsers. */
export const pushTokens = (user: User): string[] =>
  (getString(user.attributes, KEY)?.split(/[, ]/) ?? []).filter((token) => token !== '');

/** Forgets tokens of apps that are gone. Reads the user again, since a new token may have come meanwhile. */
export async function removePushTokens({ user, inTenant }: Delivery, failed: readonly string[]): Promise<void> {
  if (failed.length === 0) return;
  await inTenant(async (storage) => {
    const current = await storage.getById(User, user.id);
    if (!current) return;
    const tokens = pushTokens(current).filter((token) => !failed.includes(token));
    if (tokens.length > 0) current.attributes[KEY] = tokens.join(',');
    else delete current.attributes[KEY];
    await storage.updateObject(User, current, { columns: { include: ['attributes'] }, condition: equals('id', user.id) });
  });
}
