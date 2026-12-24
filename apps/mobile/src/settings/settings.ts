// Settings shape, defaults and validation. Pure TypeScript (no React Native imports).

export type AccuracyLevel = 'high' | 'balanced' | 'low';

export interface Settings {
  serverUrl: string;
  deviceId: string;
  /** Seconds between reports. */
  intervalSeconds: number;
  /** Minimum metres moved between reports; 0 turns the filter off. */
  distanceMeters: number;
  accuracy: AccuracyLevel;
}

export const DEFAULT_INTERVAL_SECONDS = 30;
export const DEFAULT_DISTANCE_METERS = 0;
export const MIN_INTERVAL_SECONDS = 5;
export const MAX_INTERVAL_SECONDS = 24 * 60 * 60;

/** A random numeric id of 10 digits that never starts with 0. */
export function generateDeviceId(random: () => number = Math.random): string {
  let id = String(1 + Math.floor(random() * 9));
  while (id.length < 10) id += String(Math.floor(random() * 10));
  return id;
}

export function defaultSettings(deviceId: string): Settings {
  return {
    serverUrl: '',
    deviceId,
    intervalSeconds: DEFAULT_INTERVAL_SECONDS,
    distanceMeters: DEFAULT_DISTANCE_METERS,
    accuracy: 'high',
  };
}

const isAccuracy = (value: unknown): value is AccuracyLevel =>
  value === 'high' || value === 'balanced' || value === 'low';

const clampInt = (value: unknown, min: number, max: number, fallback: number): number => {
  const n = typeof value === 'number' ? value : Number(value);
  if (!Number.isFinite(n)) return fallback;
  return Math.min(max, Math.max(min, Math.round(n)));
};

/** Merges a stored (possibly partial or old) object over the defaults. */
export function parseSettings(raw: unknown, fallbackDeviceId: string): Settings {
  const base = defaultSettings(fallbackDeviceId);
  if (!raw || typeof raw !== 'object') return base;
  const r = raw as Record<string, unknown>;
  return {
    serverUrl: typeof r.serverUrl === 'string' ? r.serverUrl : base.serverUrl,
    deviceId:
      typeof r.deviceId === 'string' && r.deviceId.trim() ? r.deviceId.trim() : base.deviceId,
    intervalSeconds: clampInt(
      r.intervalSeconds,
      MIN_INTERVAL_SECONDS,
      MAX_INTERVAL_SECONDS,
      base.intervalSeconds,
    ),
    distanceMeters: clampInt(r.distanceMeters, 0, 100_000, base.distanceMeters),
    accuracy: isAccuracy(r.accuracy) ? r.accuracy : base.accuracy,
  };
}

/** Returns a list of problems that stop tracking from starting; empty when fine. */
export function validateSettings(s: Settings): string[] {
  const problems: string[] = [];
  if (!s.serverUrl) problems.push('Enter the server URL.');
  if (!s.deviceId) problems.push('Enter a device ID.');
  else if (!/^[A-Za-z0-9._-]{1,64}$/.test(s.deviceId)) {
    problems.push('Device ID may only use letters, digits, ".", "_" and "-".');
  }
  return problems;
}
