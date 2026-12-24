// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
import { useMemo } from 'react';
import { useSessionStore, type SessionState } from '@/store/session';
import type { AttributeUnits } from './util/attribute-units';
import type { Attributes, AttributeValue, MapDefaults } from './types';

/**
 * A user's own setting wins over the server's, unless the administrator forces the server's.
 * A value counts as set when it is there and not null.
 */
const choose = <T>(
  forced: boolean | undefined,
  user: T | null | undefined,
  server: T | null | undefined,
): T | undefined => (forced ? (server ?? user) : (user ?? server)) ?? undefined;

export const selectPreference =
  <K extends keyof MapDefaults>(key: K) =>
  ({ server, user }: SessionState): NonNullable<MapDefaults[K]> | undefined => {
    const serverDefaults: MapDefaults | null = server;
    const userDefaults: MapDefaults | null = user;
    return choose(server?.forceSettings, userDefaults?.[key], serverDefaults?.[key]) ?? undefined;
  };

export const selectAttributePreference =
  (key: string) =>
  ({ server, user }: SessionState): AttributeValue => {
    const serverAttributes: Attributes | undefined = server?.attributes;
    const userAttributes: Attributes | undefined = user?.attributes;
    return choose(server?.forceSettings, userAttributes?.[key], serverAttributes?.[key]);
  };

/** A setting that is a field of the user and the server, such as `map` or `coordinateFormat`. */
export function usePreference<K extends keyof MapDefaults>(
  key: K,
): NonNullable<MapDefaults[K]> | undefined;
export function usePreference<K extends keyof MapDefaults>(
  key: K,
  defaultValue: NonNullable<MapDefaults[K]>,
): NonNullable<MapDefaults[K]>;
export function usePreference<K extends keyof MapDefaults>(
  key: K,
  defaultValue?: NonNullable<MapDefaults[K]>,
) {
  return useSessionStore(selectPreference(key)) ?? defaultValue;
}

/** A setting that is kept in the attributes of the user and the server, such as `speedUnit`. */
export function useAttributePreference(key: string, defaultValue: string): string;
export function useAttributePreference(key: string, defaultValue: number): number;
export function useAttributePreference(key: string, defaultValue: boolean): boolean;
export function useAttributePreference<T extends AttributeValue = string>(
  key: string,
): T | undefined;
export function useAttributePreference(key: string, defaultValue?: AttributeValue) {
  return useSessionStore(selectAttributePreference(key)) ?? defaultValue;
}

export const useAttributeUnits = (): AttributeUnits => {
  const altitudeUnit = useAttributePreference('altitudeUnit');
  const distanceUnit = useAttributePreference('distanceUnit');
  const speedUnit = useAttributePreference('speedUnit');
  const volumeUnit = useAttributePreference('volumeUnit');
  return useMemo(
    () => ({ altitudeUnit, distanceUnit, speedUnit, volumeUnit }),
    [altitudeUnit, distanceUnit, speedUnit, volumeUnit],
  );
};
