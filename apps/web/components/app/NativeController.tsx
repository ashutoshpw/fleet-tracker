// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { useEffect, useState } from 'react';
import { api } from '@/lib/api';
import { useAsyncTask } from '@/lib/hooks';
import { notificationTokenChannel } from '@/lib/native-interface';
import { sessionActions, useSessionStore } from '@/store';

/** Adds a phone's push token to those of the account and keeps the last three. */
export const mergeNotificationTokens = (current: string | undefined, token: string): string => {
  let tokens = current?.split(',') ?? [];
  // Tokens of 22 characters come from another push service, and only that kind can be used then.
  if (token.length === 22) {
    tokens = tokens.filter((it) => it.length === 22);
  }
  if (!tokens.includes(token)) {
    tokens = [...tokens.slice(-2), token];
  }
  return tokens.join(',');
};

/** Saves the push token that a phone app hands to the page. */
export function NativeController() {
  const user = useSessionStore((state) => state.user);
  const [token, setToken] = useState<string | null>(null);

  useEffect(() => notificationTokenChannel.subscribe(setToken), []);

  useAsyncTask(
    async ({ signal }) => {
      if (user && token) {
        window.localStorage.setItem('notificationToken', token);
        const notificationTokens = mergeNotificationTokens(
          user.attributes.notificationTokens,
          token,
        );
        if (notificationTokens !== user.attributes.notificationTokens) {
          const attributes = { ...user.attributes, notificationTokens };
          sessionActions.updateUser(await api.update('users', { ...user, attributes }, signal));
        }
        setToken(null);
      }
    },
    [user, token],
  );

  return null;
}
