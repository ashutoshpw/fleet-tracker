/** The same devices, geofences and rules for both servers. Names stand in for ids, which differ. */

export interface DeviceSpec {
  name: string;
  group?: boolean;
  attributes?: Record<string, unknown>;
  geofences?: string[];
  maintenances?: string[];
  computed?: string[];
  drivers?: string[];
}

const CITY = 'POLYGON((28.50 77.20, 28.50 77.30, 28.60 77.30, 28.60 77.20, 28.50 77.20))';

export const GEOFENCES = [
  { name: 'city', area: CITY },
  { name: 'depot', area: 'CIRCLE (28.55 77.25, 400)' },
  { name: 'slow zone', area: 'CIRCLE (28.56 77.25, 1500)', attributes: { speedLimit: 15 } },
  { name: 'road', area: 'LINESTRING (28.50 77.25, 28.55 77.25, 28.60 77.27)', attributes: { polylineDistance: 100 } },
];

export const DRIVERS = [
  { name: 'Asha', uniqueId: 'driver-a' },
  { name: 'Ben', uniqueId: 'driver-b' },
];

export const MAINTENANCES = [
  { name: 'oil', type: 'totalDistance', start: 3000, period: 5000 },
  { name: 'hours', type: 'hours', start: 600_000, period: 1_200_000 },
];

export const COMPUTED = [
  { description: 'kmh', attribute: 'kmh', type: 'number', expression: 'speed * 1.852', priority: 0 },
  { description: 'fast', attribute: 'fast', type: 'boolean', expression: 'speed > 20', priority: 0 },
  {
    description: 'label', attribute: 'label', type: 'string', priority: 0,
    expression: 'batteryLevel != null ? "battery " + batteryLevel : null',
  },
  {
    description: 'early', attribute: 'power2', type: 'number', priority: 1,
    expression: 'power != null ? power * 2 : null',
  },
];

/** Shown in browsers. Their texts are compared as well. */
export const NOTIFICATIONS = [
  { type: 'alarm', attributes: { alarms: 'sos,lowBattery' } },
  ...[
    'deviceMoving', 'deviceStopped', 'deviceOverspeed', 'geofenceEnter', 'geofenceExit', 'ignitionOn', 'ignitionOff',
    'driverChanged', 'maintenance', 'deviceFuelDrop', 'deviceFuelIncrease', 'commandResult',
  ].map((type) => ({ type, attributes: {} })),
];

export const GROUP = { name: 'fleet', attributes: { speedLimit: 40 } };

export const DEVICES: DeviceSpec[] = [
  {
    name: 'drive', geofences: ['city', 'depot'], drivers: ['Asha', 'Ben'], maintenances: ['oil', 'hours'],
    attributes: { speedLimit: 30, fuelDropThreshold: 5, fuelIncreaseThreshold: 10 },
  },
  { name: 'zones', group: true, geofences: ['city', 'slow zone', 'road'] },
  { name: 'noise' },
  { name: 'filtered', attributes: { 'filter.duplicate': true, 'filter.zero': true, 'filter.invalid': true, 'filter.maxSpeed': 200 } },
  { name: 'computed', computed: ['kmh', 'fast', 'label', 'early'] },
  { name: 'json', geofences: ['city'] },
  { name: 'copies', attributes: { 'processing.copyAttributes': 'batteryLevel,note' } },
  { name: 'random-1', group: true, geofences: ['city', 'depot', 'slow zone'], maintenances: ['oil'], computed: ['fast'] },
  { name: 'random-2', geofences: ['city', 'road'], attributes: { speedLimit: 25, 'report.ignoreOdometer': true } },
  { name: 'random-3', attributes: { speedLimit: 10 } },
  { name: 'live', geofences: ['depot'], drivers: ['Asha'], attributes: { speedLimit: 30 } },
];
