import { create } from 'zustand';
import { useUser } from '@/store';
import { api } from './api';
import { useAsyncTask } from './hooks';
import type { FleetAccount } from './types';

interface State {
  /** Whose account this is. Null until it was asked for. */
  userId: number | null;
  account: FleetAccount | null;
}

const useStore = create<State>()(() => ({ userId: null, account: null }));

/** The organization of the signed-in user. Null while it loads and on a stock Traccar server. */
export const useFleetAccount = (): FleetAccount | null => {
  const { id } = useUser();
  const { userId, account } = useStore();
  const known = userId === id;

  useAsyncTask(
    async ({ signal }) => {
      if (!known) {
        const loaded = await api.fleetAccount(signal);
        if (!signal.aborted) {
          useStore.setState({ userId: id, account: loaded });
        }
      }
    },
    [id, known],
  );
  return known ? account : null;
};
