// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
import { useMemo } from 'react';
import { useSessionStore, type SessionState } from '@/store/session';
import type { Server, User, UserRestrictions } from './types';

export const useAdministrator = (): boolean =>
  useSessionStore((state) => Boolean(state.user?.administrator));

export const useManager = (): boolean =>
  useSessionStore((state) =>
    Boolean(state.user?.administrator || (state.user?.userLimit ?? 0) !== 0),
  );

const isRestricted = ({ server, user }: SessionState, key: keyof UserRestrictions): boolean =>
  !user?.administrator && Boolean(server?.[key] || user?.[key]);

/** Whether the server or the user's own account has a restriction. Never true for administrators. */
export const useRestriction = (key: keyof UserRestrictions): boolean =>
  useSessionStore((state) => isRestricted(state, key));

export const useDeviceReadonly = (): boolean =>
  useSessionStore(
    (state) => isRestricted(state, 'readonly') || isRestricted(state, 'deviceReadonly'),
  );

const isDisabled = (server: Server | null, user: User | null, key: string): boolean => {
  if (!server || !user || user.administrator) {
    return false;
  }
  return Boolean(server.attributes[key] || user.attributes[key]);
};

export const getFeatures = (server: Server | null, user: User | null) => {
  const disabled = (name: string) => isDisabled(server, user, `ui.${name}`);
  const disableVehicleFeatures = disabled('disableVehicleFeatures');
  return {
    disableStatusCard: disabled('disableStatusCard'),
    disableDeviceList: disabled('disableDeviceList'),
    disableTabs: disabled('disableTabs'),
    disableSavedCommands: disabled('disableSavedCommands'),
    disableAttributes: disabled('disableAttributes'),
    disableDrivers: disableVehicleFeatures || disabled('disableDrivers'),
    disableMaintenance: disableVehicleFeatures || disabled('disableMaintenance'),
    disableGroups: disabled('disableGroups'),
    disableEvents: disabled('disableEvents'),
    disableComputedAttributes: disabled('disableComputedAttributes'),
    disableCalendars: disabled('disableCalendars'),
  };
};

export type Features = ReturnType<typeof getFeatures>;

/** Parts of the interface that the administrator has switched off. Administrators see everything. */
export const useFeatures = (): Features => {
  const server = useSessionStore((state) => state.server);
  const user = useSessionStore((state) => state.user);
  return useMemo(() => getFeatures(server, user), [server, user]);
};
