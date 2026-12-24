// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
import { create } from 'zustand';
import type { LogRecord, Position, Server, User } from '@/lib/types';

/** Longitude, latitude. */
export type Coordinate = [number, number];

export interface SessionState {
  server: Server | null;
  user: User | null;
  /** Null before the first connection, then whether the live socket is open. */
  socket: boolean | null;
  includeLogs: boolean;
  logs: LogRecord[];
  /** The latest position of each device, by device ID. */
  positions: Record<string, Position>;
  /** The tail that is drawn behind each device, by device ID. */
  history: Record<string, Coordinate[]>;
}

const userState = {
  user: null,
  socket: null,
  includeLogs: false,
  logs: [],
  positions: {},
  history: {},
} satisfies Omit<SessionState, 'server'>;

export const useSessionStore = create<SessionState>()(() => ({ server: null, ...userState }));

const defaultRouteLength = 10;

const extendHistory = (state: SessionState, positions: readonly Position[]) => {
  const attribute = (key: string) =>
    state.user?.attributes[key] || state.server?.attributes[key] || undefined;
  if ((attribute('mapLiveRoutes') ?? 'none') === 'none') {
    return Object.keys(state.history).length ? {} : state.history;
  }
  const limit = Number(attribute('web.liveRouteLength') ?? defaultRouteLength);
  const history = { ...state.history };
  positions.forEach(({ deviceId, longitude, latitude }) => {
    const route = history[deviceId] ?? [];
    const last = route.at(-1);
    if (!last || last[0] !== longitude || last[1] !== latitude) {
      // slice(-0) would keep everything, so a limit of one is handled on its own.
      const kept = limit > 1 ? route.slice(1 - limit) : [];
      history[deviceId] = [...kept, [longitude, latitude]];
    }
  });
  return history;
};

export const sessionActions = {
  updateServer: (server: Server) => useSessionStore.setState({ server }),
  updateUser: (user: User) => useSessionStore.setState({ user }),
  updateSocket: (socket: boolean) => useSessionStore.setState({ socket }),
  enableLogs: (includeLogs: boolean) =>
    useSessionStore.setState((state) => ({ includeLogs, logs: includeLogs ? state.logs : [] })),
  updateLogs: (logs: readonly LogRecord[]) =>
    useSessionStore.setState((state) => ({ logs: [...state.logs, ...logs] })),
  updatePositions: (positions: readonly Position[]) =>
    useSessionStore.setState((state) => ({
      positions: {
        ...state.positions,
        ...Object.fromEntries(positions.map((position) => [position.deviceId, position])),
      },
      history: extendHistory(state, positions),
    })),
  /** Forgets the user. Use `clearSession` from the store index, which clears the other stores too. */
  clearUser: () => useSessionStore.setState(userState),
};
