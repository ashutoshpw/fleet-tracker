// Table layout follows Traccar 6.18.1 (https://github.com/traccar/traccar), Apache License 2.0.
// Modified: Postgres only, with tenants, bigint ids, timestamptz and jsonb.
import { bigint, foreignKey, index, pgTable } from 'drizzle-orm/pg-core';
import { tenantId } from './columns';
import {
  attributes, calendars, commands, devices, drivers, geofences, groups, maintenances, notifications, orders, points,
  reports, users,
} from './traccar';

export const deviceAttribute = pgTable('tc_device_attribute', {
  tenantId: tenantId(),
  deviceId: bigint('deviceid', { mode: 'number' }).notNull(),
  attributeId: bigint('attributeid', { mode: 'number' }).notNull(),
}, (t) => [
  foreignKey({ name: 'fk_user_device_attribute_attributeid', columns: [t.attributeId], foreignColumns: [attributes.id] }).onDelete('cascade'),
  foreignKey({ name: 'fk_user_device_attribute_deviceid', columns: [t.deviceId], foreignColumns: [devices.id] }).onDelete('cascade'),
  index('tc_device_attribute_deviceid_idx').on(t.deviceId),
  index('tc_device_attribute_attributeid_idx').on(t.attributeId),
]);

export const deviceCommand = pgTable('tc_device_command', {
  tenantId: tenantId(),
  deviceId: bigint('deviceid', { mode: 'number' }).notNull(),
  commandId: bigint('commandid', { mode: 'number' }).notNull(),
}, (t) => [
  foreignKey({ name: 'fk_device_command_commandid', columns: [t.commandId], foreignColumns: [commands.id] }).onDelete('cascade'),
  foreignKey({ name: 'fk_device_command_deviceid', columns: [t.deviceId], foreignColumns: [devices.id] }).onDelete('cascade'),
  index('tc_device_command_deviceid_idx').on(t.deviceId),
  index('tc_device_command_commandid_idx').on(t.commandId),
]);

export const deviceDevice = pgTable('tc_device_device', {
  tenantId: tenantId(),
  deviceId: bigint('deviceid', { mode: 'number' }).notNull(),
  linkedDeviceId: bigint('linkeddeviceid', { mode: 'number' }).notNull(),
}, (t) => [
  foreignKey({ name: 'fk_device_device_deviceid', columns: [t.deviceId], foreignColumns: [devices.id] }).onDelete('cascade'),
  foreignKey({ name: 'fk_device_device_linkeddeviceid', columns: [t.linkedDeviceId], foreignColumns: [devices.id] }).onDelete('cascade'),
  index('tc_device_device_deviceid_idx').on(t.deviceId),
  index('tc_device_device_linkeddeviceid_idx').on(t.linkedDeviceId),
]);

export const deviceDriver = pgTable('tc_device_driver', {
  tenantId: tenantId(),
  deviceId: bigint('deviceid', { mode: 'number' }).notNull(),
  driverId: bigint('driverid', { mode: 'number' }).notNull(),
}, (t) => [
  foreignKey({ name: 'fk_device_driver_deviceid', columns: [t.deviceId], foreignColumns: [devices.id] }).onDelete('cascade'),
  foreignKey({ name: 'fk_device_driver_driverid', columns: [t.driverId], foreignColumns: [drivers.id] }).onDelete('cascade'),
  index('tc_device_driver_deviceid_idx').on(t.deviceId),
  index('tc_device_driver_driverid_idx').on(t.driverId),
]);

export const deviceGeofence = pgTable('tc_device_geofence', {
  tenantId: tenantId(),
  deviceId: bigint('deviceid', { mode: 'number' }).notNull(),
  geofenceId: bigint('geofenceid', { mode: 'number' }).notNull(),
}, (t) => [
  foreignKey({ name: 'fk_device_geofence_deviceid', columns: [t.deviceId], foreignColumns: [devices.id] }).onDelete('cascade'),
  foreignKey({ name: 'fk_device_geofence_geofenceid', columns: [t.geofenceId], foreignColumns: [geofences.id] }).onDelete('cascade'),
  index('tc_device_geofence_deviceid_idx').on(t.deviceId),
  index('tc_device_geofence_geofenceid_idx').on(t.geofenceId),
]);

export const deviceMaintenance = pgTable('tc_device_maintenance', {
  tenantId: tenantId(),
  deviceId: bigint('deviceid', { mode: 'number' }).notNull(),
  maintenanceId: bigint('maintenanceid', { mode: 'number' }).notNull(),
}, (t) => [
  foreignKey({ name: 'fk_device_maintenance_deviceid', columns: [t.deviceId], foreignColumns: [devices.id] }).onDelete('cascade'),
  foreignKey({ name: 'fk_device_maintenance_maintenanceid', columns: [t.maintenanceId], foreignColumns: [maintenances.id] }).onDelete('cascade'),
  index('tc_device_maintenance_deviceid_idx').on(t.deviceId),
  index('tc_device_maintenance_maintenanceid_idx').on(t.maintenanceId),
]);

export const deviceNotification = pgTable('tc_device_notification', {
  tenantId: tenantId(),
  deviceId: bigint('deviceid', { mode: 'number' }).notNull(),
  notificationId: bigint('notificationid', { mode: 'number' }).notNull(),
}, (t) => [
  foreignKey({ name: 'fk_device_notification_deviceid', columns: [t.deviceId], foreignColumns: [devices.id] }).onDelete('cascade'),
  foreignKey({ name: 'fk_device_notification_notificationid', columns: [t.notificationId], foreignColumns: [notifications.id] }).onDelete('cascade'),
  index('tc_device_notification_deviceid_idx').on(t.deviceId),
  index('tc_device_notification_notificationid_idx').on(t.notificationId),
]);

export const deviceOrder = pgTable('tc_device_order', {
  tenantId: tenantId(),
  deviceId: bigint('deviceid', { mode: 'number' }).notNull(),
  orderId: bigint('orderid', { mode: 'number' }).notNull(),
}, (t) => [
  foreignKey({ name: 'fk_device_order_deviceid', columns: [t.deviceId], foreignColumns: [devices.id] }).onDelete('cascade'),
  foreignKey({ name: 'fk_device_order_orderid', columns: [t.orderId], foreignColumns: [orders.id] }).onDelete('cascade'),
  index('tc_device_order_deviceid_idx').on(t.deviceId),
  index('tc_device_order_orderid_idx').on(t.orderId),
]);

export const deviceReport = pgTable('tc_device_report', {
  tenantId: tenantId(),
  deviceId: bigint('deviceid', { mode: 'number' }).notNull(),
  reportId: bigint('reportid', { mode: 'number' }).notNull(),
}, (t) => [
  foreignKey({ name: 'fk_device_report_deviceid', columns: [t.deviceId], foreignColumns: [devices.id] }).onDelete('cascade'),
  foreignKey({ name: 'fk_device_report_reportid', columns: [t.reportId], foreignColumns: [reports.id] }).onDelete('cascade'),
  index('tc_device_report_deviceid_idx').on(t.deviceId),
  index('tc_device_report_reportid_idx').on(t.reportId),
]);

export const groupAttribute = pgTable('tc_group_attribute', {
  tenantId: tenantId(),
  groupId: bigint('groupid', { mode: 'number' }).notNull(),
  attributeId: bigint('attributeid', { mode: 'number' }).notNull(),
}, (t) => [
  foreignKey({ name: 'fk_group_attribute_attributeid', columns: [t.attributeId], foreignColumns: [attributes.id] }).onDelete('cascade'),
  foreignKey({ name: 'fk_group_attribute_groupid', columns: [t.groupId], foreignColumns: [groups.id] }).onDelete('cascade'),
  index('tc_group_attribute_groupid_idx').on(t.groupId),
  index('tc_group_attribute_attributeid_idx').on(t.attributeId),
]);

export const groupCommand = pgTable('tc_group_command', {
  tenantId: tenantId(),
  groupId: bigint('groupid', { mode: 'number' }).notNull(),
  commandId: bigint('commandid', { mode: 'number' }).notNull(),
}, (t) => [
  foreignKey({ name: 'fk_group_command_commandid', columns: [t.commandId], foreignColumns: [commands.id] }).onDelete('cascade'),
  foreignKey({ name: 'fk_group_command_groupid', columns: [t.groupId], foreignColumns: [groups.id] }).onDelete('cascade'),
  index('tc_group_command_groupid_idx').on(t.groupId),
  index('tc_group_command_commandid_idx').on(t.commandId),
]);

export const groupDriver = pgTable('tc_group_driver', {
  tenantId: tenantId(),
  groupId: bigint('groupid', { mode: 'number' }).notNull(),
  driverId: bigint('driverid', { mode: 'number' }).notNull(),
}, (t) => [
  foreignKey({ name: 'fk_group_driver_driverid', columns: [t.driverId], foreignColumns: [drivers.id] }).onDelete('cascade'),
  foreignKey({ name: 'fk_group_driver_groupid', columns: [t.groupId], foreignColumns: [groups.id] }).onDelete('cascade'),
  index('tc_group_driver_groupid_idx').on(t.groupId),
  index('tc_group_driver_driverid_idx').on(t.driverId),
]);

export const groupGeofence = pgTable('tc_group_geofence', {
  tenantId: tenantId(),
  groupId: bigint('groupid', { mode: 'number' }).notNull(),
  geofenceId: bigint('geofenceid', { mode: 'number' }).notNull(),
}, (t) => [
  foreignKey({ name: 'fk_group_geofence_geofenceid', columns: [t.geofenceId], foreignColumns: [geofences.id] }).onDelete('cascade'),
  foreignKey({ name: 'fk_group_geofence_groupid', columns: [t.groupId], foreignColumns: [groups.id] }).onDelete('cascade'),
  index('tc_group_geofence_groupid_idx').on(t.groupId),
  index('tc_group_geofence_geofenceid_idx').on(t.geofenceId),
]);

export const groupMaintenance = pgTable('tc_group_maintenance', {
  tenantId: tenantId(),
  groupId: bigint('groupid', { mode: 'number' }).notNull(),
  maintenanceId: bigint('maintenanceid', { mode: 'number' }).notNull(),
}, (t) => [
  foreignKey({ name: 'fk_group_maintenance_groupid', columns: [t.groupId], foreignColumns: [groups.id] }).onDelete('cascade'),
  foreignKey({ name: 'fk_group_maintenance_maintenanceid', columns: [t.maintenanceId], foreignColumns: [maintenances.id] }).onDelete('cascade'),
  index('tc_group_maintenance_groupid_idx').on(t.groupId),
  index('tc_group_maintenance_maintenanceid_idx').on(t.maintenanceId),
]);

export const groupNotification = pgTable('tc_group_notification', {
  tenantId: tenantId(),
  groupId: bigint('groupid', { mode: 'number' }).notNull(),
  notificationId: bigint('notificationid', { mode: 'number' }).notNull(),
}, (t) => [
  foreignKey({ name: 'fk_group_notification_groupid', columns: [t.groupId], foreignColumns: [groups.id] }).onDelete('cascade'),
  foreignKey({ name: 'fk_group_notification_notificationid', columns: [t.notificationId], foreignColumns: [notifications.id] }).onDelete('cascade'),
  index('tc_group_notification_groupid_idx').on(t.groupId),
  index('tc_group_notification_notificationid_idx').on(t.notificationId),
]);

export const groupOrder = pgTable('tc_group_order', {
  tenantId: tenantId(),
  groupId: bigint('groupid', { mode: 'number' }).notNull(),
  orderId: bigint('orderid', { mode: 'number' }).notNull(),
}, (t) => [
  foreignKey({ name: 'fk_group_order_groupid', columns: [t.groupId], foreignColumns: [groups.id] }).onDelete('cascade'),
  foreignKey({ name: 'fk_group_order_orderid', columns: [t.orderId], foreignColumns: [orders.id] }).onDelete('cascade'),
  index('tc_group_order_groupid_idx').on(t.groupId),
  index('tc_group_order_orderid_idx').on(t.orderId),
]);

export const groupReport = pgTable('tc_group_report', {
  tenantId: tenantId(),
  groupId: bigint('groupid', { mode: 'number' }).notNull(),
  reportId: bigint('reportid', { mode: 'number' }).notNull(),
}, (t) => [
  foreignKey({ name: 'fk_group_report_groupid', columns: [t.groupId], foreignColumns: [groups.id] }).onDelete('cascade'),
  foreignKey({ name: 'fk_group_report_reportid', columns: [t.reportId], foreignColumns: [reports.id] }).onDelete('cascade'),
  index('tc_group_report_groupid_idx').on(t.groupId),
  index('tc_group_report_reportid_idx').on(t.reportId),
]);

export const userAttribute = pgTable('tc_user_attribute', {
  tenantId: tenantId(),
  userId: bigint('userid', { mode: 'number' }).notNull(),
  attributeId: bigint('attributeid', { mode: 'number' }).notNull(),
}, (t) => [
  foreignKey({ name: 'fk_user_attribute_attributeid', columns: [t.attributeId], foreignColumns: [attributes.id] }).onDelete('cascade'),
  foreignKey({ name: 'fk_user_attribute_userid', columns: [t.userId], foreignColumns: [users.id] }).onDelete('cascade'),
  index('tc_user_attribute_userid_idx').on(t.userId),
  index('tc_user_attribute_attributeid_idx').on(t.attributeId),
]);

export const userCalendar = pgTable('tc_user_calendar', {
  tenantId: tenantId(),
  userId: bigint('userid', { mode: 'number' }).notNull(),
  calendarId: bigint('calendarid', { mode: 'number' }).notNull(),
}, (t) => [
  foreignKey({ name: 'fk_user_calendar_calendarid', columns: [t.calendarId], foreignColumns: [calendars.id] }).onDelete('cascade'),
  foreignKey({ name: 'fk_user_calendar_userid', columns: [t.userId], foreignColumns: [users.id] }).onDelete('cascade'),
  index('tc_user_calendar_userid_idx').on(t.userId),
  index('tc_user_calendar_calendarid_idx').on(t.calendarId),
]);

export const userCommand = pgTable('tc_user_command', {
  tenantId: tenantId(),
  userId: bigint('userid', { mode: 'number' }).notNull(),
  commandId: bigint('commandid', { mode: 'number' }).notNull(),
}, (t) => [
  foreignKey({ name: 'fk_user_command_commandid', columns: [t.commandId], foreignColumns: [commands.id] }).onDelete('cascade'),
  foreignKey({ name: 'fk_user_command_userid', columns: [t.userId], foreignColumns: [users.id] }).onDelete('cascade'),
  index('tc_user_command_userid_idx').on(t.userId),
  index('tc_user_command_commandid_idx').on(t.commandId),
]);

export const userDevice = pgTable('tc_user_device', {
  tenantId: tenantId(),
  userId: bigint('userid', { mode: 'number' }).notNull(),
  deviceId: bigint('deviceid', { mode: 'number' }).notNull(),
}, (t) => [
  foreignKey({ name: 'fk_user_device_deviceid', columns: [t.deviceId], foreignColumns: [devices.id] }).onDelete('cascade'),
  foreignKey({ name: 'fk_user_device_userid', columns: [t.userId], foreignColumns: [users.id] }).onDelete('cascade'),
  index('user_device_user_id').on(t.userId),
  index('tc_user_device_deviceid_idx').on(t.deviceId),
]);

export const userDriver = pgTable('tc_user_driver', {
  tenantId: tenantId(),
  userId: bigint('userid', { mode: 'number' }).notNull(),
  driverId: bigint('driverid', { mode: 'number' }).notNull(),
}, (t) => [
  foreignKey({ name: 'fk_user_driver_driverid', columns: [t.driverId], foreignColumns: [drivers.id] }).onDelete('cascade'),
  foreignKey({ name: 'fk_user_driver_userid', columns: [t.userId], foreignColumns: [users.id] }).onDelete('cascade'),
  index('tc_user_driver_userid_idx').on(t.userId),
  index('tc_user_driver_driverid_idx').on(t.driverId),
]);

export const userGeofence = pgTable('tc_user_geofence', {
  tenantId: tenantId(),
  userId: bigint('userid', { mode: 'number' }).notNull(),
  geofenceId: bigint('geofenceid', { mode: 'number' }).notNull(),
}, (t) => [
  foreignKey({ name: 'fk_user_geofence_geofenceid', columns: [t.geofenceId], foreignColumns: [geofences.id] }).onDelete('cascade'),
  foreignKey({ name: 'fk_user_geofence_userid', columns: [t.userId], foreignColumns: [users.id] }).onDelete('cascade'),
  index('tc_user_geofence_userid_idx').on(t.userId),
  index('tc_user_geofence_geofenceid_idx').on(t.geofenceId),
]);

export const userGroup = pgTable('tc_user_group', {
  tenantId: tenantId(),
  userId: bigint('userid', { mode: 'number' }).notNull(),
  groupId: bigint('groupid', { mode: 'number' }).notNull(),
}, (t) => [
  foreignKey({ name: 'fk_user_group_groupid', columns: [t.groupId], foreignColumns: [groups.id] }).onDelete('cascade'),
  foreignKey({ name: 'fk_user_group_userid', columns: [t.userId], foreignColumns: [users.id] }).onDelete('cascade'),
  index('tc_user_group_userid_idx').on(t.userId),
  index('tc_user_group_groupid_idx').on(t.groupId),
]);

export const userMaintenance = pgTable('tc_user_maintenance', {
  tenantId: tenantId(),
  userId: bigint('userid', { mode: 'number' }).notNull(),
  maintenanceId: bigint('maintenanceid', { mode: 'number' }).notNull(),
}, (t) => [
  foreignKey({ name: 'fk_user_maintenance_maintenanceid', columns: [t.maintenanceId], foreignColumns: [maintenances.id] }).onDelete('cascade'),
  foreignKey({ name: 'fk_user_maintenance_userid', columns: [t.userId], foreignColumns: [users.id] }).onDelete('cascade'),
  index('tc_user_maintenance_userid_idx').on(t.userId),
  index('tc_user_maintenance_maintenanceid_idx').on(t.maintenanceId),
]);

export const userNotification = pgTable('tc_user_notification', {
  tenantId: tenantId(),
  userId: bigint('userid', { mode: 'number' }).notNull(),
  notificationId: bigint('notificationid', { mode: 'number' }).notNull(),
}, (t) => [
  foreignKey({ name: 'fk_user_notification_notificationid', columns: [t.notificationId], foreignColumns: [notifications.id] }).onDelete('cascade'),
  foreignKey({ name: 'fk_user_notification_userid', columns: [t.userId], foreignColumns: [users.id] }).onDelete('cascade'),
  index('tc_user_notification_userid_idx').on(t.userId),
  index('tc_user_notification_notificationid_idx').on(t.notificationId),
]);

export const userOrder = pgTable('tc_user_order', {
  tenantId: tenantId(),
  userId: bigint('userid', { mode: 'number' }).notNull(),
  orderId: bigint('orderid', { mode: 'number' }).notNull(),
}, (t) => [
  foreignKey({ name: 'fk_user_order_orderid', columns: [t.orderId], foreignColumns: [orders.id] }).onDelete('cascade'),
  foreignKey({ name: 'fk_user_order_userid', columns: [t.userId], foreignColumns: [users.id] }).onDelete('cascade'),
  index('tc_user_order_userid_idx').on(t.userId),
  index('tc_user_order_orderid_idx').on(t.orderId),
]);

export const userPoint = pgTable('tc_user_point', {
  tenantId: tenantId(),
  userId: bigint('userid', { mode: 'number' }).notNull(),
  pointId: bigint('pointid', { mode: 'number' }).notNull(),
}, (t) => [
  foreignKey({ name: 'fk_user_point_pointid', columns: [t.pointId], foreignColumns: [points.id] }).onDelete('cascade'),
  foreignKey({ name: 'fk_user_point_userid', columns: [t.userId], foreignColumns: [users.id] }).onDelete('cascade'),
  index('tc_user_point_userid_idx').on(t.userId),
  index('tc_user_point_pointid_idx').on(t.pointId),
]);

export const userReport = pgTable('tc_user_report', {
  tenantId: tenantId(),
  userId: bigint('userid', { mode: 'number' }).notNull(),
  reportId: bigint('reportid', { mode: 'number' }).notNull(),
}, (t) => [
  foreignKey({ name: 'fk_user_report_reportid', columns: [t.reportId], foreignColumns: [reports.id] }).onDelete('cascade'),
  foreignKey({ name: 'fk_user_report_userid', columns: [t.userId], foreignColumns: [users.id] }).onDelete('cascade'),
  index('tc_user_report_userid_idx').on(t.userId),
  index('tc_user_report_reportid_idx').on(t.reportId),
]);

export const userUser = pgTable('tc_user_user', {
  tenantId: tenantId(),
  userId: bigint('userid', { mode: 'number' }).notNull(),
  managedUserId: bigint('manageduserid', { mode: 'number' }).notNull(),
}, (t) => [
  foreignKey({ name: 'fk_user_user_manageduserid', columns: [t.managedUserId], foreignColumns: [users.id] }).onDelete('cascade'),
  foreignKey({ name: 'fk_user_user_userid', columns: [t.userId], foreignColumns: [users.id] }).onDelete('cascade'),
  index('tc_user_user_userid_idx').on(t.userId),
  index('tc_user_user_manageduserid_idx').on(t.managedUserId),
]);
