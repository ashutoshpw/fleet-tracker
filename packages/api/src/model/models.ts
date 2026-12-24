// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2012 - 2026 Anton Tananaev (anton@traccar.org),
// Copyright 2016 - 2017 Andrey Kunitsyn (andrey@traccar.org), Apache License 2.0.
// Modified: rewritten in TypeScript as field descriptions.
import { BodyException, IllegalArgumentException, NullPointerException } from '../errors';
import {
  attributes, bigLong, boolean, bytes, date, defineModel, double, type EntityOf, hidden, integer, json, long, readOnly,
  string, transient,
} from './define';
import { checkCalendar } from './ical';

const trimmed = (value: string | null) => value?.trim() ?? null;

function required(call: string, variable: string, convert: (value: string) => string) {
  return (value: string | null) => {
    if (value === null) {
      throw new NullPointerException(call, variable);
    }
    return convert(value);
  };
}

const INVALID_UNIQUE_ID = /[/\\]|^\.{0,2}$/;

function acceptUniqueId(value: string): string {
  const uniqueId = value.trim();
  if (INVALID_UNIQUE_ID.test(uniqueId)) {
    throw new IllegalArgumentException('Invalid device identifier');
  }
  return uniqueId;
}

const extended = { id: long(), attributes: attributes() };

export const Server = defineModel('Server', 'tc_servers', {
  ...extended,
  registration: boolean(),
  readonly: boolean(),
  deviceReadonly: boolean(),
  map: string(),
  bingKey: string(),
  mapUrl: string(),
  overlayUrl: string(),
  latitude: double(),
  longitude: double(),
  zoom: integer(),
  forceSettings: boolean(),
  coordinateFormat: string(),
  limitCommands: boolean(),
  disableReports: boolean(),
  fixedEmail: boolean(),
  poiLayer: string(),
  announcement: string(),
  emailEnabled: boolean(transient),
  geocoderEnabled: boolean(transient),
  textEnabled: boolean(transient),
  storageSpace: json<number[]>(transient),
  newServer: boolean(transient),
  openIdEnabled: boolean(transient),
  openIdForce: boolean(transient),
  version: string(transient),
}, { ignoreUnknown: true });
export type Server = EntityOf<typeof Server>;

export const User = defineModel('User', 'tc_users', {
  ...extended,
  name: string(),
  login: string({ accept: (value) => value?.toLowerCase() ?? null }),
  email: string({ accept: required('String.trim()', 'email', (value) => value.trim().toLowerCase()) }),
  phone: string({ accept: trimmed }),
  readonly: boolean(),
  administrator: boolean(),
  map: string(),
  latitude: double(),
  longitude: double(),
  zoom: integer(),
  coordinateFormat: string(),
  disabled: boolean(),
  expirationTime: date(),
  deviceLimit: integer(),
  userLimit: integer(),
  deviceReadonly: boolean(),
  limitCommands: boolean(),
  disableReports: boolean(),
  fixedEmail: boolean(),
  poiLayer: string(),
  totpKey: string(),
  temporary: boolean(),
  /** Only in request bodies: Traccar always answers null. */
  password: string(transient),
  hashedPassword: string({ ...readOnly, ...hidden }),
  salt: string({ ...readOnly, ...hidden }),
  /** Fleet columns, never shown or accepted by Traccar's endpoints. */
  tenantId: long({ ...readOnly, ...hidden }),
  platformAdmin: boolean({ ...readOnly, ...hidden }),
  emailVerified: boolean({ ...readOnly, ...hidden }),
}, { ignored: ['hashedPassword', 'salt', 'manager'] });
export type User = EntityOf<typeof User>;

export const Group = defineModel('Group', 'tc_groups', {
  ...extended,
  groupId: long(),
  name: string(),
});
export type Group = EntityOf<typeof Group>;

export const Calendar = defineModel('Calendar', 'tc_calendars', {
  ...extended,
  name: string(),
  data: bytes({
    accept(value) {
      if (!value) {
        throw new BodyException('Cannot read the array length because "<parameter1>" is null');
      }
      checkCalendar(value);
      return value;
    },
  }),
}, { ignored: ['calendar'] });
export type Calendar = EntityOf<typeof Calendar>;

const liveState = { ...readOnly, ...hidden };

export const Device = defineModel('Device', 'tc_devices', {
  ...extended,
  groupId: long(),
  calendarId: long(),
  name: string(),
  uniqueId: string({ accept: required('String.trim()', 'uniqueId', acceptUniqueId) }),
  /** Unknown to the database until the device connects; Traccar then answers offline. */
  status: string({ ...readOnly, initial: () => 'offline', accept: (value) => value?.trim() ?? 'offline' }),
  lastUpdate: date(readOnly),
  positionId: long(readOnly),
  phone: string({ accept: trimmed }),
  model: string(),
  contact: string(),
  category: string(),
  disabled: boolean(),
  expirationTime: date(),
  motionStreak: boolean(liveState),
  motionState: boolean(liveState),
  motionPositionId: long(liveState),
  motionTime: date(liveState),
  motionDistance: double(liveState),
  motionLatitude: double(liveState),
  motionLongitude: double(liveState),
  overspeedState: boolean(liveState),
  overspeedTime: date(liveState),
  overspeedGeofenceId: long(liveState),
  positionTime: date(liveState),
}, {
  ignored: [
    'motionStreak', 'motionState', 'motionPositionId', 'motionTime', 'motionDistance', 'motionLatitude',
    'motionLongitude', 'overspeedState', 'overspeedTime', 'overspeedGeofenceId',
  ],
});
export type Device = EntityOf<typeof Device>;

export const Geofence = defineModel('Geofence', 'tc_geofences', {
  ...extended,
  calendarId: long(),
  name: string(),
  description: string(),
  area: string(),
}, { ignored: ['geometry'] });
export type Geofence = EntityOf<typeof Geofence>;

export const Driver = defineModel('Driver', 'tc_drivers', {
  ...extended,
  name: string(),
  uniqueId: string({ accept: required('String.trim()', 'uniqueId', (value) => value.trim()) }),
});
export type Driver = EntityOf<typeof Driver>;

export const Maintenance = defineModel('Maintenance', 'tc_maintenances', {
  ...extended,
  name: string(),
  type: string(),
  start: double(),
  period: double(),
});
export type Maintenance = EntityOf<typeof Maintenance>;

export const Command = defineModel('Command', 'tc_commands', {
  ...extended,
  deviceId: long(transient),
  type: string(),
  textChannel: boolean(),
  description: string(),
}, { ignoreUnknown: true });
export type Command = EntityOf<typeof Command>;

export const QueuedCommand = defineModel('QueuedCommand', 'tc_commands_queue', {
  ...extended,
  deviceId: long(),
  type: string(),
  textChannel: boolean(),
}, { ignoreUnknown: true });
export type QueuedCommand = EntityOf<typeof QueuedCommand>;

export const Attribute = defineModel('Attribute', 'tc_attributes', {
  id: long(),
  description: string(),
  attribute: string(),
  expression: string(),
  type: string(),
  priority: integer(),
});
export type Attribute = EntityOf<typeof Attribute>;

export const Notification = defineModel('Notification', 'tc_notifications', {
  ...extended,
  description: string(),
  calendarId: long(),
  always: boolean(),
  type: string(),
  commandId: long(),
  notificators: string(),
}, { ignored: ['notificatorsTypes'] });
export type Notification = EntityOf<typeof Notification>;

export const Order = defineModel('Order', 'tc_orders', {
  ...extended,
  uniqueId: string(),
  description: string(),
  fromAddress: string(),
  toAddress: string(),
});
export type Order = EntityOf<typeof Order>;

export const Point = defineModel('Point', 'tc_points', {
  ...extended,
  name: string(),
  description: string(),
  latitude: double(),
  longitude: double(),
});
export type Point = EntityOf<typeof Point>;

export const Report = defineModel('Report', 'tc_reports', {
  ...extended,
  calendarId: long(),
  type: string(),
  description: string(),
});
export type Report = EntityOf<typeof Report>;

export const Position = defineModel('Position', 'tc_positions', {
  ...extended,
  deviceId: long(),
  protocol: string(),
  serverTime: date({ initial: () => new Date() }),
  deviceTime: date(),
  fixTime: date(),
  valid: boolean(),
  latitude: double(),
  longitude: double(),
  altitude: double(),
  speed: double(),
  course: double(),
  address: string(),
  accuracy: double(),
  network: json<Record<string, unknown>>(),
  geofenceIds: json<number[]>(),
});
export type Position = EntityOf<typeof Position>;

export const Event = defineModel('Event', 'tc_events', {
  ...extended,
  deviceId: long(),
  type: string(),
  eventTime: date(),
  positionId: long(),
  geofenceId: long(),
  maintenanceId: long(),
});
export type Event = EntityOf<typeof Event>;

export const Action = defineModel('Action', 'tc_actions', {
  ...extended,
  actionTime: date({ initial: () => new Date() }),
  address: string(),
  userId: long(),
  actionType: string(),
  objectType: string(),
  objectId: bigLong(),
  userEmail: string(transient),
});
export type Action = EntityOf<typeof Action>;

export const Statistics = defineModel('Statistics', 'tc_statistics', {
  ...extended,
  captureTime: date(),
  activeUsers: integer(),
  activeDevices: integer(),
  requests: integer(),
  messagesReceived: integer(),
  messagesStored: integer(),
  mailSent: integer(),
  smsSent: integer(),
  geocoderRequests: integer(),
  geolocationRequests: integer(),
  protocols: json<Record<string, number>>(),
});
export type Statistics = EntityOf<typeof Statistics>;

export const ProtocolSettings = defineModel('ProtocolSettings', 'tc_protocols', {
  id: long(),
  protocol: string(),
  port: integer(),
  transport: string({ javaType: 'org.traccar.model.ProtocolSettings$Transport' }),
});
export type ProtocolSettings = EntityOf<typeof ProtocolSettings>;

export const RevokedToken = defineModel('RevokedToken', 'tc_revoked_tokens', { id: bigLong() });
export type RevokedToken = EntityOf<typeof RevokedToken>;

export const DeviceAccumulators = defineModel('DeviceAccumulators', '', {
  deviceId: long(),
  totalDistance: json<number>({ javaType: 'java.lang.Double' }),
  hours: json<number>({ javaType: 'java.lang.Long' }),
});
export type DeviceAccumulators = EntityOf<typeof DeviceAccumulators>;

/** A user linked to a manager. The same rows as User, but another name in permissions. */
export const ManagedUser = { ...User, name: 'ManagedUser', javaClass: 'org.traccar.model.ManagedUser' };
/** A device linked to another device. */
export const LinkedDevice = { ...Device, name: 'LinkedDevice', javaClass: 'org.traccar.model.LinkedDevice' };
