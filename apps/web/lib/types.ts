/** Types for every model of the Traccar 6.18.1 API, with Traccar's field names. */

export type AttributeValue = string | number | boolean | null | undefined;
export type Attributes = Record<string, AttributeValue>;

export interface BaseModel {
  id: number;
}

export interface ExtendedModel extends BaseModel {
  attributes: Attributes;
}

export interface GroupedModel extends ExtendedModel {
  groupId: number;
}

export interface UserRestrictions {
  readonly: boolean;
  deviceReadonly: boolean;
  limitCommands: boolean;
  disableReports: boolean;
  fixedEmail: boolean;
}

export interface MapDefaults {
  map: string | null;
  latitude: number;
  longitude: number;
  zoom: number;
  coordinateFormat: string | null;
  poiLayer: string | null;
}

export type ServerAttributes = Attributes & {
  title?: string;
  description?: string;
  logo?: string;
  logoInverted?: string;
  colorPrimary?: string;
  colorSecondary?: string;
  language?: string;
  termsUrl?: string;
  privacyUrl?: string;
  support?: string;
  totpEnable?: boolean;
  totpForce?: boolean;
  disableChange?: boolean;
  disableShare?: boolean;
  serviceWorkerUpdateInterval?: number;
  'ui.disableLoginLanguage'?: boolean;
};

export interface Server extends ExtendedModel, UserRestrictions, MapDefaults {
  attributes: ServerAttributes;
  registration: boolean;
  bingKey: string | null;
  mapUrl: string | null;
  overlayUrl: string | null;
  forceSettings: boolean;
  announcement: string | null;
  emailEnabled: boolean;
  geocoderEnabled: boolean;
  textEnabled: boolean;
  storageSpace: number[] | null;
  newServer: boolean;
  openIdEnabled: boolean;
  openIdForce: boolean;
  version: string;
}

export type UserAttributes = Attributes & {
  language?: string;
  darkMode?: boolean;
  notificationTokens?: string;
  termsAccepted?: boolean;
  billingLink?: string;
};

export interface User extends ExtendedModel, UserRestrictions, MapDefaults {
  attributes: UserAttributes;
  name: string;
  login: string | null;
  email: string;
  phone: string | null;
  administrator: boolean;
  disabled: boolean;
  expirationTime: string | null;
  deviceLimit: number;
  userLimit: number;
  totpKey: string | null;
  temporary: boolean;
  /** Write only. The API never returns it. */
  password?: string | null;
}

export type DeviceStatus = 'online' | 'offline' | 'unknown';

export interface Device extends GroupedModel {
  calendarId: number;
  name: string;
  uniqueId: string;
  status: DeviceStatus;
  lastUpdate: string | null;
  positionId: number;
  phone: string | null;
  model: string | null;
  contact: string | null;
  category: string | null;
  disabled: boolean;
  expirationTime: string | null;
}

export interface CellTower {
  radioType: string | null;
  cellId: number | null;
  locationAreaCode: number | null;
  mobileCountryCode: number | null;
  mobileNetworkCode: number | null;
  signalStrength: number | null;
}

export interface WifiAccessPoint {
  macAddress: string;
  signalStrength: number | null;
  channel: number | null;
}

export interface Network {
  homeMobileCountryCode: number | null;
  homeMobileNetworkCode: number | null;
  radioType: string;
  carrier: string | null;
  considerIp: boolean;
  cellTowers?: CellTower[];
  wifiAccessPoints?: WifiAccessPoint[];
}

export interface Position extends ExtendedModel {
  deviceId: number;
  protocol: string;
  serverTime: string;
  deviceTime: string;
  fixTime: string;
  outdated: boolean;
  valid: boolean;
  latitude: number;
  longitude: number;
  /** Metres. */
  altitude: number;
  /** Knots. */
  speed: number;
  course: number;
  address: string | null;
  /** Metres. */
  accuracy: number;
  network: Network | null;
  geofenceIds: number[] | null;
}

export interface FleetEvent extends ExtendedModel {
  deviceId: number;
  type: string;
  eventTime: string;
  positionId: number;
  geofenceId: number;
  maintenanceId: number;
}

export interface Geofence extends ExtendedModel {
  calendarId: number;
  name: string;
  description: string | null;
  /** WKT with latitude first. */
  area: string;
}

/** A point of interest. */
export interface Point extends ExtendedModel {
  name: string;
  description: string | null;
  latitude: number;
  longitude: number;
}

export interface Group extends GroupedModel {
  name: string;
}

export interface Driver extends ExtendedModel {
  name: string;
  uniqueId: string;
}

export interface Maintenance extends ExtendedModel {
  name: string;
  type: string;
  start: number;
  period: number;
}

export interface Calendar extends ExtendedModel {
  name: string;
  /** iCalendar file, base64. */
  data: string;
}

export interface Command extends ExtendedModel {
  deviceId: number;
  type: string;
  textChannel: boolean;
  description: string | null;
}

export interface CommandType {
  type: string;
}

export interface Notification extends ExtendedModel {
  description: string | null;
  calendarId: number;
  always: boolean;
  type: string;
  commandId: number;
  /** Comma separated. */
  notificators: string | null;
}

export interface ComputedAttribute extends BaseModel {
  description: string;
  attribute: string;
  expression: string;
  type: string;
  priority: number;
}

export interface ScheduledReport extends ExtendedModel {
  calendarId: number;
  type: string;
  description: string;
}

export interface Order extends ExtendedModel {
  uniqueId: string;
  description: string | null;
  fromAddress: string | null;
  toAddress: string | null;
}

export interface Statistics extends ExtendedModel {
  captureTime: string;
  activeUsers: number;
  activeDevices: number;
  requests: number;
  messagesReceived: number;
  messagesStored: number;
  mailSent: number;
  smsSent: number;
  geocoderRequests: number;
  geolocationRequests: number;
  protocols: Record<string, number> | null;
}

/** How many messages of a device were stored in a period. */
export interface DeviceStatistics {
  deviceId: number;
  deviceName: string;
  messagesStored: number;
}

export interface AuditAction extends ExtendedModel {
  actionTime: string;
  address: string | null;
  userId: number;
  userEmail: string | null;
  actionType: string;
  objectType: string | null;
  objectId: number;
}

export interface LogRecord {
  protocol: string;
  uniqueId: string | null;
  deviceId: number;
  data: string;
}

export interface ProtocolSettings extends BaseModel {
  protocol: string;
  port: number;
  transport: 'DISABLED' | 'TCP' | 'UDP' | 'ALL';
}

export interface DeviceAccumulators {
  deviceId: number;
  totalDistance?: number;
  hours?: number;
}

/** A pair such as `{ deviceId: 1, geofenceId: 2 }`: the owner first, then what is linked to it. */
export type Permission = Record<string, number>;

export interface BaseReportItem {
  deviceId: number;
  deviceName: string;
  /** Metres. */
  distance: number;
  /** Knots. */
  averageSpeed: number;
  /** Knots. */
  maxSpeed: number;
  spentFuel: number;
  startOdometer: number;
  endOdometer: number;
  startTime: string;
  endTime: string;
}

export interface TripReportItem extends BaseReportItem {
  business: boolean;
  startPositionId: number;
  endPositionId: number;
  startLat: number;
  startLon: number;
  endLat: number;
  endLon: number;
  startAddress: string | null;
  endAddress: string | null;
  /** Milliseconds. */
  duration: number;
  driverUniqueId: string | null;
  driverName: string | null;
}

export interface StopReportItem extends BaseReportItem {
  positionId: number;
  latitude: number;
  longitude: number;
  address: string | null;
  duration: number;
  engineHours: number;
}

export interface SummaryReportItem extends BaseReportItem {
  startHours: number;
  endHours: number;
  engineHours: number;
}

export interface GeofenceReportItem extends BaseReportItem {
  geofenceId: number;
}

export interface CombinedReportItem {
  deviceId: number;
  /** Longitude, latitude. */
  route: [number, number][];
  events: FleetEvent[];
  positions: Position[];
}

export interface DeviceReportItem {
  device: Device;
  position: Position | null;
}

/** What the live socket sends. Every key is optional. An empty object is a keep-alive. */
export interface SocketMessage {
  devices?: Device[];
  positions?: Position[];
  events?: FleetEvent[];
  logs?: LogRecord[];
}

/** A link that lets anyone see one device or group until it expires. */
export interface ShareLink {
  token: string;
  expiration: string | null;
}

/** An organization with its own users and devices. Fleet only. */
export interface Tenant extends BaseModel {
  name: string;
  disabled: boolean;
  createdAt: string;
  users: number;
  devices: number;
  /** Write only, for the first administrator of a new tenant. */
  email?: string;
  userName?: string;
  password?: string;
}

/** What Fleet knows about the signed-in person beyond Traccar's user. */
export interface FleetAccount {
  mode: 'saas' | 'single';
  /** May manage the tenants. */
  platformAdmin: boolean;
  tenant: { id: number; name: string | null };
}
