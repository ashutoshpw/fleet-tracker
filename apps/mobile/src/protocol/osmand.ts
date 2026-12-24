// OsmAnd protocol, as decoded by Traccar's OsmAndProtocolDecoder.
// Pure TypeScript: no React Native imports, so `bun test` can run it directly.

/** One location fix, in the units the platform gives us. */
export interface Fix {
  latitude: number;
  longitude: number;
  /** Unix time in milliseconds. */
  timestamp: number;
  /** Metres per second; null or negative when unknown. */
  speed: number | null;
  /** Degrees 0-360; null or negative when unknown. */
  bearing: number | null;
  /** Metres above sea level. */
  altitude: number | null;
  /** Horizontal accuracy radius in metres. */
  accuracy: number | null;
  /** Battery percent 0-100. */
  battery: number | null;
  charging: boolean | null;
}

export const MPS_TO_KNOTS = 1.943844;

const known = (value: number | null | undefined): value is number =>
  typeof value === 'number' && Number.isFinite(value) && value >= 0;

const round = (value: number, digits: number): string => {
  const fixed = value.toFixed(digits);
  // Drop trailing zeros so "12.300000" becomes "12.3".
  return fixed.includes('.') ? fixed.replace(/\.?0+$/, '') : fixed;
};

/**
 * Builds the ordered OsmAnd parameter list for one fix.
 * Unknown optional values are left out rather than sent as 0.
 */
export function buildOsmandParams(deviceId: string, fix: Fix): [string, string][] {
  const params: [string, string][] = [
    ['id', deviceId],
    ['lat', round(fix.latitude, 7)],
    ['lon', round(fix.longitude, 7)],
    ['timestamp', String(Math.floor(fix.timestamp / 1000))],
  ];
  if (known(fix.speed)) params.push(['speed', round(fix.speed * MPS_TO_KNOTS, 2)]);
  if (known(fix.bearing)) params.push(['bearing', round(fix.bearing % 360, 1)]);
  if (typeof fix.altitude === 'number' && Number.isFinite(fix.altitude)) {
    params.push(['altitude', round(fix.altitude, 1)]);
  }
  if (known(fix.accuracy)) params.push(['accuracy', round(fix.accuracy, 1)]);
  if (known(fix.battery)) {
    params.push(['batt', String(Math.round(Math.min(100, fix.battery)))]);
  }
  if (typeof fix.charging === 'boolean') params.push(['charge', String(fix.charging)]);
  return params;
}

/** Encodes parameters as an application/x-www-form-urlencoded string. */
export function encodeParams(params: [string, string][]): string {
  return params
    .map(([key, value]) => `${encodeURIComponent(key)}=${encodeURIComponent(value)}`)
    .join('&');
}

/**
 * Normalises what the user typed as the server address.
 * "example.com:5055" becomes "http://example.com:5055/". Returns null when it is not usable.
 */
export function normalizeServerUrl(input: string): string | null {
  let value = input.trim();
  if (!value) return null;
  if (!/^[a-z][a-z0-9+.-]*:\/\//i.test(value)) value = `http://${value}`;
  const match = /^(https?):\/\/([^/?#\s]+)([^?#\s]*)$/i.exec(value);
  if (!match) return null;
  const [, scheme, host, path] = match;
  if (!host || host.startsWith(':') || host.endsWith(':')) return null;
  return `${scheme.toLowerCase()}://${host}${path || '/'}`;
}

/** Full request URL: the server URL with the OsmAnd query string appended. */
export function buildOsmandUrl(serverUrl: string, deviceId: string, fix: Fix): string {
  return `${serverUrl}?${encodeParams(buildOsmandParams(deviceId, fix))}`;
}

export type SendOutcome =
  | { kind: 'ok' }
  /** Traccar answers 400 when the device id is not registered. Keep the point. */
  | { kind: 'unknown-device'; status: number }
  | { kind: 'http-error'; status: number }
  | { kind: 'network-error'; message: string };

export function classifyStatus(status: number): SendOutcome {
  if (status >= 200 && status < 300) return { kind: 'ok' };
  if (status === 400) return { kind: 'unknown-device', status };
  return { kind: 'http-error', status };
}

export function describeOutcome(outcome: SendOutcome): string {
  switch (outcome.kind) {
    case 'ok':
      return 'Sent';
    case 'unknown-device':
      return 'Server does not know this device ID (HTTP 400). Add it on the server.';
    case 'http-error':
      return `Server error (HTTP ${outcome.status})`;
    case 'network-error':
      return `Network error: ${outcome.message}`;
  }
}
