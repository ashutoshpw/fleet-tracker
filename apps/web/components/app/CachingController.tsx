// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { api } from '@/lib/api';
import { useAsyncTask } from '@/lib/hooks';
import {
  calendarsActions,
  driversActions,
  geofencesActions,
  groupsActions,
  maintenancesActions,
} from '@/store';

/** Loads the lists that many screens need, once after sign-in. */
export function CachingController() {
  useAsyncTask(
    async ({ signal }) => geofencesActions.refresh(await api.list('geofences', undefined, signal)),
    [],
  );
  useAsyncTask(
    async ({ signal }) => groupsActions.refresh(await api.list('groups', undefined, signal)),
    [],
  );
  useAsyncTask(
    async ({ signal }) => driversActions.refresh(await api.list('drivers', undefined, signal)),
    [],
  );
  useAsyncTask(
    async ({ signal }) =>
      maintenancesActions.refresh(await api.list('maintenance', undefined, signal)),
    [],
  );
  useAsyncTask(
    async ({ signal }) => calendarsActions.refresh(await api.list('calendars', undefined, signal)),
    [],
  );
  return null;
}
