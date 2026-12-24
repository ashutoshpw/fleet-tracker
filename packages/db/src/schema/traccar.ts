// Table layout follows Traccar 6.18.1 (https://github.com/traccar/traccar), Apache License 2.0.
// Modified: Postgres only, with tenants, bigint ids, timestamptz and jsonb.
import {
  bigint, boolean, doublePrecision, foreignKey, index, integer, jsonb, pgTable, primaryKey, timestamp, unique, varchar,
} from 'drizzle-orm/pg-core';
import { attributesColumn, bytea, id, tenantId, tenantIdPlain } from './columns';

export const servers = pgTable('tc_servers', {
  id: id(),
  tenantId: tenantId(),
  registration: boolean('registration').notNull().default(false),
  latitude: doublePrecision('latitude').notNull().default(0),
  longitude: doublePrecision('longitude').notNull().default(0),
  zoom: integer('zoom').notNull().default(0),
  map: varchar('map', { length: 128 }),
  bingKey: varchar('bingkey', { length: 128 }),
  mapUrl: varchar('mapurl', { length: 512 }),
  readonly: boolean('readonly').notNull().default(false),
  attributes: attributesColumn(),
  forceSettings: boolean('forcesettings').notNull().default(false),
  coordinateFormat: varchar('coordinateformat', { length: 128 }),
  deviceReadonly: boolean('devicereadonly').default(false),
  limitCommands: boolean('limitcommands').default(false),
  poiLayer: varchar('poilayer', { length: 512 }),
  announcement: varchar('announcement', { length: 4000 }),
  disableReports: boolean('disablereports').default(false),
  overlayUrl: varchar('overlayurl', { length: 512 }),
  fixedEmail: boolean('fixedemail').default(false),
}, (t) => [
  index('tc_servers_tenantid_idx').on(t.tenantId),
]);

export const users = pgTable('tc_users', {
  id: id(),
  tenantId: tenantId(),
  name: varchar('name', { length: 128 }).notNull(),
  email: varchar('email', { length: 128 }).notNull(),
  hashedPassword: varchar('hashedpassword', { length: 128 }),
  salt: varchar('salt', { length: 128 }),
  readonly: boolean('readonly').notNull().default(false),
  administrator: boolean('administrator'),
  map: varchar('map', { length: 128 }),
  latitude: doublePrecision('latitude').notNull().default(0),
  longitude: doublePrecision('longitude').notNull().default(0),
  zoom: integer('zoom').notNull().default(0),
  attributes: attributesColumn(),
  coordinateFormat: varchar('coordinateformat', { length: 128 }),
  disabled: boolean('disabled').default(false),
  expirationTime: timestamp('expirationtime', { withTimezone: true }),
  deviceLimit: integer('devicelimit').default(-1),
  userLimit: integer('userlimit').default(0),
  deviceReadonly: boolean('devicereadonly').default(false),
  phone: varchar('phone', { length: 128 }),
  limitCommands: boolean('limitcommands').default(false),
  login: varchar('login', { length: 128 }),
  poiLayer: varchar('poilayer', { length: 512 }),
  disableReports: boolean('disablereports').default(false),
  fixedEmail: boolean('fixedemail').default(false),
  totpKey: varchar('totpkey', { length: 64 }),
  temporary: boolean('temporary').default(false),
  /** Fleet: may manage tenants through /api/fleet/tenants. */
  platformAdmin: boolean('platformadmin').notNull().default(false),
  /** Fleet: the person has proved that the email is theirs, by a mailed link or through an identity provider. */
  emailVerified: boolean('emailverified').notNull().default(false),
}, (t) => [
  unique('tc_users_email_key').on(t.email),
  index('idx_users_login').on(t.login),
  index('tc_users_tenantid_idx').on(t.tenantId),
]);

export const groups = pgTable('tc_groups', {
  id: id(),
  tenantId: tenantId(),
  name: varchar('name', { length: 128 }).notNull(),
  groupId: bigint('groupid', { mode: 'number' }),
  attributes: attributesColumn(),
}, (t) => [
  foreignKey({ name: 'fk_groups_groupid', columns: [t.groupId], foreignColumns: [t.id] }).onUpdate('restrict').onDelete('set null'),
  index('tc_groups_tenantid_idx').on(t.tenantId),
]);

export const calendars = pgTable('tc_calendars', {
  id: id(),
  tenantId: tenantId(),
  name: varchar('name', { length: 128 }).notNull(),
  data: bytea('data').notNull(),
  attributes: attributesColumn(),
}, (t) => [
  index('tc_calendars_tenantid_idx').on(t.tenantId),
]);

export const devices = pgTable('tc_devices', {
  id: id(),
  tenantId: tenantId(),
  name: varchar('name', { length: 128 }).notNull(),
  uniqueId: varchar('uniqueid', { length: 128 }).notNull(),
  lastUpdate: timestamp('lastupdate', { withTimezone: true }),
  positionId: bigint('positionid', { mode: 'number' }),
  groupId: bigint('groupid', { mode: 'number' }),
  attributes: attributesColumn(),
  phone: varchar('phone', { length: 128 }),
  model: varchar('model', { length: 128 }),
  contact: varchar('contact', { length: 512 }),
  category: varchar('category', { length: 128 }),
  disabled: boolean('disabled').default(false),
  status: varchar('status', { length: 8 }),
  expirationTime: timestamp('expirationtime', { withTimezone: true }),
  motionState: boolean('motionstate').default(false),
  motionTime: timestamp('motiontime', { withTimezone: true }),
  motionDistance: doublePrecision('motiondistance').default(0),
  overspeedState: boolean('overspeedstate').default(false),
  overspeedTime: timestamp('overspeedtime', { withTimezone: true }),
  overspeedGeofenceId: bigint('overspeedgeofenceid', { mode: 'number' }),
  motionStreak: boolean('motionstreak').default(false),
  calendarId: bigint('calendarid', { mode: 'number' }),
  motionPositionId: bigint('motionpositionid', { mode: 'number' }),
  motionLatitude: doublePrecision('motionlatitude').default(0),
  motionLongitude: doublePrecision('motionlongitude').default(0),
  /** Fleet: fix time of the position in positionid, so reading it touches one partition. */
  positionTime: timestamp('positiontime', { withTimezone: true }),
}, (t) => [
  unique('tc_devices_uniqueid_key').on(t.uniqueId),
  foreignKey({ name: 'fk_devices_calendarid', columns: [t.calendarId], foreignColumns: [calendars.id] }).onUpdate('restrict').onDelete('set null'),
  foreignKey({ name: 'fk_devices_groupid', columns: [t.groupId], foreignColumns: [groups.id] }).onDelete('set null'),
  index('tc_devices_groupid_idx').on(t.groupId),
  index('tc_devices_tenantid_idx').on(t.tenantId),
]);

export const geofences = pgTable('tc_geofences', {
  id: id(),
  tenantId: tenantId(),
  name: varchar('name', { length: 128 }).notNull(),
  description: varchar('description', { length: 128 }),
  area: varchar('area', { length: 4096 }).notNull(),
  attributes: attributesColumn(),
  calendarId: bigint('calendarid', { mode: 'number' }),
}, (t) => [
  foreignKey({ name: 'fk_geofence_calendar_calendarid', columns: [t.calendarId], foreignColumns: [calendars.id] }).onDelete('set null'),
  index('tc_geofences_tenantid_idx').on(t.tenantId),
]);

export const drivers = pgTable('tc_drivers', {
  id: id(),
  tenantId: tenantId(),
  name: varchar('name', { length: 128 }).notNull(),
  uniqueId: varchar('uniqueid', { length: 128 }).notNull(),
  attributes: attributesColumn(),
}, (t) => [
  unique('tc_drivers_uniqueid_key').on(t.tenantId, t.uniqueId),
  index('idx_drivers_uniqueid').on(t.uniqueId),
  index('tc_drivers_tenantid_idx').on(t.tenantId),
]);

export const maintenances = pgTable('tc_maintenances', {
  id: id(),
  tenantId: tenantId(),
  name: varchar('name', { length: 4000 }).notNull(),
  type: varchar('type', { length: 128 }).notNull(),
  start: doublePrecision('start').notNull().default(0),
  period: doublePrecision('period').notNull().default(0),
  attributes: attributesColumn(),
}, (t) => [
  index('tc_maintenances_tenantid_idx').on(t.tenantId),
]);

export const commands = pgTable('tc_commands', {
  id: id(),
  tenantId: tenantId(),
  description: varchar('description', { length: 4000 }).notNull(),
  type: varchar('type', { length: 128 }).notNull(),
  textChannel: boolean('textchannel').notNull().default(false),
  attributes: attributesColumn(),
}, (t) => [
  index('tc_commands_tenantid_idx').on(t.tenantId),
]);

export const commandsQueue = pgTable('tc_commands_queue', {
  id: id(),
  tenantId: tenantId(),
  deviceId: bigint('deviceid', { mode: 'number' }).notNull(),
  type: varchar('type', { length: 128 }).notNull(),
  textChannel: boolean('textchannel').notNull().default(false),
  attributes: attributesColumn(),
}, (t) => [
  foreignKey({ name: 'fk_commands_queue_deviceid', columns: [t.deviceId], foreignColumns: [devices.id] }).onDelete('cascade'),
  index('idx_commands_queue_deviceid').on(t.deviceId),
  index('tc_commands_queue_tenantid_idx').on(t.tenantId),
]);

export const attributes = pgTable('tc_attributes', {
  id: id(),
  tenantId: tenantId(),
  description: varchar('description', { length: 4000 }).notNull(),
  type: varchar('type', { length: 128 }).notNull(),
  attribute: varchar('attribute', { length: 128 }).notNull(),
  expression: varchar('expression', { length: 4000 }).notNull(),
  priority: integer('priority').notNull().default(0),
}, (t) => [
  index('tc_attributes_tenantid_idx').on(t.tenantId),
]);

export const notifications = pgTable('tc_notifications', {
  id: id(),
  tenantId: tenantId(),
  type: varchar('type', { length: 128 }).notNull(),
  attributes: attributesColumn(),
  always: boolean('always').notNull().default(false),
  calendarId: bigint('calendarid', { mode: 'number' }),
  notificators: varchar('notificators', { length: 128 }),
  commandId: bigint('commandid', { mode: 'number' }),
  description: varchar('description', { length: 4000 }),
}, (t) => [
  foreignKey({ name: 'fk_notification_calendar_calendarid', columns: [t.calendarId], foreignColumns: [calendars.id] }).onUpdate('restrict').onDelete('set null'),
  foreignKey({ name: 'fk_notifications_commandid', columns: [t.commandId], foreignColumns: [commands.id] }).onDelete('cascade'),
  index('tc_notifications_tenantid_idx').on(t.tenantId),
]);

export const orders = pgTable('tc_orders', {
  id: id(),
  tenantId: tenantId(),
  uniqueId: varchar('uniqueid', { length: 128 }).notNull(),
  description: varchar('description', { length: 512 }),
  fromAddress: varchar('fromaddress', { length: 512 }),
  toAddress: varchar('toaddress', { length: 512 }),
  attributes: attributesColumn(),
}, (t) => [
  index('tc_orders_tenantid_idx').on(t.tenantId),
]);

export const points = pgTable('tc_points', {
  id: id(),
  tenantId: tenantId(),
  name: varchar('name', { length: 128 }).notNull(),
  description: varchar('description', { length: 4000 }),
  latitude: doublePrecision('latitude').notNull(),
  longitude: doublePrecision('longitude').notNull(),
  attributes: attributesColumn(),
}, (t) => [
  index('tc_points_tenantid_idx').on(t.tenantId),
]);

export const reports = pgTable('tc_reports', {
  id: id(),
  tenantId: tenantId(),
  type: varchar('type', { length: 32 }).notNull(),
  description: varchar('description', { length: 128 }).notNull(),
  calendarId: bigint('calendarid', { mode: 'number' }).notNull(),
  attributes: attributesColumn(),
}, (t) => [
  foreignKey({ name: 'fk_reports_calendarid', columns: [t.calendarId], foreignColumns: [calendars.id] }).onDelete('cascade'),
  index('tc_reports_tenantid_idx').on(t.tenantId),
]);

export const positions = pgTable('tc_positions', {
  id: bigint('id', { mode: 'number' }).notNull().generatedByDefaultAsIdentity(),
  tenantId: tenantIdPlain(),
  protocol: varchar('protocol', { length: 128 }),
  deviceId: bigint('deviceid', { mode: 'number' }).notNull(),
  serverTime: timestamp('servertime', { withTimezone: true }).notNull().defaultNow(),
  deviceTime: timestamp('devicetime', { withTimezone: true }).notNull(),
  fixTime: timestamp('fixtime', { withTimezone: true }).notNull(),
  valid: boolean('valid').notNull(),
  latitude: doublePrecision('latitude').notNull(),
  longitude: doublePrecision('longitude').notNull(),
  altitude: doublePrecision('altitude').notNull(),
  speed: doublePrecision('speed').notNull(),
  course: doublePrecision('course').notNull(),
  address: varchar('address', { length: 512 }),
  attributes: attributesColumn(),
  accuracy: doublePrecision('accuracy').notNull().default(0),
  network: jsonb('network'),
  geofenceIds: jsonb('geofenceids'),
}, (t) => [
  primaryKey({ name: 'tc_positions_pkey', columns: [t.id, t.fixTime] }),
  index('position_deviceid_fixtime').on(t.deviceId, t.fixTime),
]);

export const events = pgTable('tc_events', {
  id: id(),
  tenantId: tenantIdPlain(),
  type: varchar('type', { length: 128 }).notNull(),
  eventTime: timestamp('eventtime', { withTimezone: true }).notNull(),
  deviceId: bigint('deviceid', { mode: 'number' }),
  positionId: bigint('positionid', { mode: 'number' }),
  geofenceId: bigint('geofenceid', { mode: 'number' }),
  attributes: attributesColumn(),
  maintenanceId: bigint('maintenanceid', { mode: 'number' }),
}, (t) => [
  index('event_deviceid_servertime').on(t.deviceId, t.eventTime),
  index('tc_events_tenantid_idx').on(t.tenantId),
]);

export const actions = pgTable('tc_actions', {
  id: id(),
  tenantId: tenantId(),
  actionTime: timestamp('actiontime', { withTimezone: true }).notNull(),
  address: varchar('address', { length: 48 }),
  userId: bigint('userid', { mode: 'number' }),
  actionType: varchar('actiontype', { length: 32 }).notNull(),
  objectType: varchar('objecttype', { length: 32 }),
  objectId: bigint('objectid', { mode: 'bigint' }),
  attributes: attributesColumn(),
}, (t) => [
  index('tc_actions_actiontime_idx').on(t.actionTime),
  index('tc_actions_tenantid_idx').on(t.tenantId),
]);

export const statistics = pgTable('tc_statistics', {
  id: id(),
  tenantId: tenantId(),
  captureTime: timestamp('capturetime', { withTimezone: true }).notNull(),
  activeUsers: integer('activeusers').notNull().default(0),
  activeDevices: integer('activedevices').notNull().default(0),
  requests: integer('requests').notNull().default(0),
  messagesReceived: integer('messagesreceived').notNull().default(0),
  messagesStored: integer('messagesstored').notNull().default(0),
  attributes: attributesColumn(),
  mailSent: integer('mailsent').notNull().default(0),
  smsSent: integer('smssent').notNull().default(0),
  geocoderRequests: integer('geocoderrequests').notNull().default(0),
  geolocationRequests: integer('geolocationrequests').notNull().default(0),
  protocols: jsonb('protocols'),
}, (t) => [
  index('tc_statistics_tenantid_idx').on(t.tenantId),
]);

export const protocols = pgTable('tc_protocols', {
  id: id(),
  tenantId: tenantId(),
  protocol: varchar('protocol', { length: 128 }).notNull(),
  port: integer('port').notNull(),
  transport: varchar('transport', { length: 16 }).notNull(),
}, (t) => [
  unique('tc_protocols_protocol_key').on(t.protocol),
  index('tc_protocols_tenantid_idx').on(t.tenantId),
]);

export const revokedTokens = pgTable('tc_revoked_tokens', {
  id: bigint('id', { mode: 'bigint' }).primaryKey(),
  tenantId: tenantId(),
}, (t) => [
  index('tc_revoked_tokens_tenantid_idx').on(t.tenantId),
]);

export const keystore = pgTable('tc_keystore', {
  id: id(),
  publicKey: bytea('publickey').notNull(),
  privateKey: bytea('privatekey').notNull(),
});
