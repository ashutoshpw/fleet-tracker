import type {
  Calendar,
  Command,
  ComputedAttribute,
  Device,
  Driver,
  FleetAccount,
  FleetEvent,
  Geofence,
  Group,
  Maintenance,
  Notification,
  Order,
  Permission,
  Point,
  Position,
  ScheduledReport,
  Server,
  ShareLink,
  Tenant,
  User,
} from './types';

export type QueryValue = string | number | boolean | null | undefined;
export type Query = Record<string, QueryValue | readonly QueryValue[]> | URLSearchParams;

export interface RequestOptions {
  method?: 'GET' | 'POST' | 'PUT' | 'DELETE';
  query?: Query;
  /** Sent as JSON. */
  json?: unknown;
  /** Sent as an HTML form. */
  form?: Record<string, string>;
  /** Sent as it is, for file uploads. */
  body?: BodyInit;
  headers?: Record<string, string>;
  signal?: AbortSignal;
}

/** The server answered with an error status. `message` is the body, which Traccar sends as text. */
export class ApiError extends Error {
  override readonly name = 'ApiError';

  constructor(
    message: string,
    readonly status: number,
    readonly headers: Headers,
  ) {
    super(message);
  }
}

/** Objects with the usual list, read, add, change and remove calls. */
export interface Resources {
  'attributes/computed': ComputedAttribute;
  calendars: Calendar;
  commands: Command;
  devices: Device;
  drivers: Driver;
  'fleet/tenants': Tenant;
  geofences: Geofence;
  groups: Group;
  maintenance: Maintenance;
  notifications: Notification;
  orders: Order;
  points: Point;
  reports: ScheduledReport;
  users: User;
}
export type ResourceName = keyof Resources;

export const buildQuery = (query: Query): string => {
  if (query instanceof URLSearchParams) {
    return query.toString();
  }
  const params = new URLSearchParams();
  Object.entries(query).forEach(([key, value]) => {
    const values: readonly QueryValue[] = Array.isArray(value) ? value : [value as QueryValue];
    values.forEach((it) => {
      if (it !== undefined && it !== null) {
        params.append(key, String(it));
      }
    });
  });
  return params.toString();
};

export const apiUrl = (path: string, query?: Query): string => {
  const search = query ? buildQuery(query) : '';
  return `/api/${path}${search && `?${search}`}`;
};

/** Sends a request and returns the raw response. Throws `ApiError` for an error status. */
const send = async (path: string, options: RequestOptions = {}): Promise<Response> => {
  const { method, query, json, form, body, headers, signal } = options;
  const init: RequestInit = { method: method ?? 'GET', signal, headers: { ...headers } };
  if (json !== undefined) {
    init.body = JSON.stringify(json);
    init.headers = { 'Content-Type': 'application/json', ...headers };
  } else if (form) {
    init.body = new URLSearchParams(form);
  } else if (body !== undefined) {
    init.body = body;
  }
  const response = await fetch(apiUrl(path, query), init);
  if (!response.ok) {
    const message = (await response.text()) || response.statusText || `HTTP ${response.status}`;
    throw new ApiError(message, response.status, response.headers);
  }
  return response;
};

const json = async <T>(path: string, options?: RequestOptions): Promise<T> =>
  (await (await send(path, options)).json()) as T;

const text = async (path: string, options?: RequestOptions): Promise<string> =>
  (await send(path, options)).text();

const statusIs = (error: unknown, ...statuses: number[]): boolean =>
  error instanceof ApiError && statuses.includes(error.status);

export type LoginOutcome = { user: User } | { failed: 'credentials' | 'code' };

export type ShareType = 'device' | 'group';

export interface AccountLookup {
  exists: boolean;
  methods: string[];
}

export const api = {
  send,
  json,
  text,

  list: <K extends ResourceName>(name: K, query?: Query, signal?: AbortSignal) =>
    json<Resources[K][]>(name, { query, signal }),
  get: <K extends ResourceName>(name: K, id: number | string, signal?: AbortSignal) =>
    json<Resources[K]>(`${name}/${id}`, { signal }),
  create: <K extends ResourceName>(name: K, item: Partial<Resources[K]>) =>
    json<Resources[K]>(name, { method: 'POST', json: item }),
  update: <K extends ResourceName>(name: K, item: Resources[K], signal?: AbortSignal) =>
    json<Resources[K]>(`${name}/${item.id}`, { method: 'PUT', json: item, signal }),
  remove: (name: string, id: number | string) => send(`${name}/${id}`, { method: 'DELETE' }),

  positions: (query?: Query, signal?: AbortSignal) =>
    json<Position[]>('positions', { query, signal }),
  event: (id: number | string, signal?: AbortSignal) =>
    json<FleetEvent>(`events/${id}`, { signal }),
  /** Reports answer with a spreadsheet unless JSON is asked for. */
  report: <T>(type: string, query: Query, signal?: AbortSignal) =>
    json<T[]>(`reports/${type}`, { query, signal, headers: { Accept: 'application/json' } }),
  geocode: (latitude: number, longitude: number) =>
    text('server/geocode', { query: { latitude, longitude } }),

  commands: {
    /** Tells whether the command was sent at once, or waits until the device connects. */
    send: async (command: Partial<Command>, query?: Query): Promise<'sent' | 'queued'> => {
      const response = await send('commands/send', { method: 'POST', query, json: command });
      return response.status === 202 ? 'queued' : 'sent';
    },
  },

  permissions: {
    add: (permission: Permission) => send('permissions', { method: 'POST', json: permission }),
    remove: (permission: Permission) => send('permissions', { method: 'DELETE', json: permission }),
    addAll: (permissions: Permission[]) =>
      send('permissions/bulk', { method: 'POST', json: permissions }),
  },

  share: {
    /** The current link of a device or group, or null. */
    get: async (type: ShareType, id: string, signal?: AbortSignal): Promise<ShareLink | null> => {
      try {
        return await json<ShareLink>(`share/${type}`, { query: { [`${type}Id`]: id }, signal });
      } catch (error) {
        if (statusIs(error, 404)) {
          return null;
        }
        throw error;
      }
    },
    create: (type: ShareType, id: string, expiration: Date) =>
      json<ShareLink>(`share/${type}`, {
        method: 'POST',
        form: { [`${type}Id`]: id, expiration: expiration.toISOString() },
      }),
  },

  server: (signal?: AbortSignal) => json<Server>('server', { signal }),

  session: {
    /** The signed-in user, or null. */
    current: async (signal?: AbortSignal): Promise<User | null> => {
      try {
        return await json<User>('session', { signal });
      } catch (error) {
        if (statusIs(error, 401, 404)) {
          return null;
        }
        throw error;
      }
    },
    login: async (email: string, password: string, code?: string): Promise<LoginOutcome> => {
      try {
        const form = { email, password, ...(code ? { code } : {}) };
        return { user: await json<User>('session', { method: 'POST', form }) };
      } catch (error) {
        if (error instanceof ApiError && error.status === 401) {
          const codeNeeded = error.headers.get('WWW-Authenticate') === 'TOTP';
          return { failed: codeNeeded ? 'code' : 'credentials' };
        }
        throw error;
      }
    },
    /** Signs in with a token. Returns null when the token is not accepted. */
    loginWithToken: async (token: string, signal?: AbortSignal): Promise<User | null> => {
      try {
        return await json<User>('session', { query: { token }, signal });
      } catch (error) {
        if (statusIs(error, 401, 404)) {
          return null;
        }
        throw error;
      }
    },
    logout: () => send('session', { method: 'DELETE' }),
    token: (expiration: Date) =>
      text('session/token', { method: 'POST', form: { expiration: expiration.toISOString() } }),
    revokeToken: (token: string) =>
      send('session/token/revoke', { method: 'POST', form: { token } }),
    /** Continues as another user. Reload the app afterwards. */
    loginAs: (userId: number) => json<User>(`session/${userId}`),
  },

  /**
   * Tells whether an account exists. It is a Fleet addition, so a stock Traccar server answers with
   * an error. The result is null then, and the caller has to offer both ways on.
   */
  lookupAccount: async (email: string): Promise<AccountLookup | null> => {
    try {
      return await json<AccountLookup>('fleet/lookup', { method: 'POST', json: { email } });
    } catch (error) {
      if (error instanceof ApiError && error.status !== 429) {
        return null;
      }
      throw error;
    }
  },
  /** Null on a stock Traccar server, which has no tenants. */
  fleetAccount: async (signal?: AbortSignal): Promise<FleetAccount | null> => {
    try {
      return await json<FleetAccount>('fleet/account', { signal });
    } catch (error) {
      if (statusIs(error, 404)) {
        return null;
      }
      throw error;
    }
  },
  register: (user: { name: string; email: string; password: string; totpKey: string | null }) =>
    json<User>('users', { method: 'POST', json: user }),
  totpKey: (signal?: AbortSignal) => text('users/totp', { method: 'POST', signal }),
  password: {
    reset: (email: string) => send('password/reset', { method: 'POST', form: { email } }),
    update: (token: string, password: string) =>
      send('password/update', { method: 'POST', form: { token, password } }),
  },
};
