import {
  calendarsActions,
  driversActions,
  geofencesActions,
  groupsActions,
  maintenancesActions,
} from './collections';
import { devicesActions } from './devices';
import { eventsActions } from './events';
import { motionActions } from './motion';
import { sessionActions, useSessionStore } from './session';
import type { Server, User } from '@/lib/types';

export * from './collections';
export * from './devices';
export * from './events';
export * from './messages';
export * from './motion';
export * from './reports';
export * from './session';

/** Drops everything that belongs to the signed-in user, so that the next one never sees it. */
export const clearSession = (): void => {
  sessionActions.clearUser();
  devicesActions.reset();
  eventsActions.deleteAll();
  motionActions.clear();
  [calendarsActions, driversActions, geofencesActions, groupsActions, maintenancesActions].forEach(
    (actions) => actions.refresh([]),
  );
};

/** The server settings. Only for components under the providers, where they are always loaded. */
export const useServer = (): Server => {
  const server = useSessionStore((state) => state.server);
  if (!server) {
    throw new Error('Server settings are not loaded');
  }
  return server;
};

/** The signed-in user. Only for components inside the signed-in part of the app. */
export const useUser = (): User => {
  const user = useSessionStore((state) => state.user);
  if (!user) {
    throw new Error('Nobody is signed in');
  }
  return user;
};
