import {
  bigint, date, index, integer, jsonb, pgTable, primaryKey, text, timestamp, varchar,
} from 'drizzle-orm/pg-core';
import { attributesColumn, bytea, id, tenantId, tenantIdPlain } from './columns';
import { tenants } from './tenants';
import { users } from './traccar';

export { tenants } from './tenants';

export interface SessionAttributes {
  /** Origin header of the login request; later requests from another origin are refused. */
  origin?: string;
  /** ISO time from the token that opened the session. */
  expiration?: string;
  /** 63-bit token id as a decimal string. */
  tokenId?: string;
  openidState?: string;
  /** Signed in with the service account token, which has no user row. */
  serviceAccount?: boolean;
}

/** Web sessions. A row without a user only carries OpenID state. */
export const sessions = pgTable('fleet_sessions', {
  /** SHA-256 of the JSESSIONID cookie value, in hex. */
  idHash: varchar('idhash', { length: 64 }).primaryKey(),
  userId: bigint('userid', { mode: 'number' }).references(() => users.id, { onDelete: 'cascade' }),
  tenantId: bigint('tenantid', { mode: 'number' }).references(() => tenants.id, { onDelete: 'cascade' }),
  createdAt: timestamp('createdat', { withTimezone: true }).notNull().defaultNow(),
  expiresAt: timestamp('expiresat', { withTimezone: true }).notNull(),
  remoteAddress: varchar('remoteaddress', { length: 48 }),
  attributes: jsonb('attributes').$type<SessionAttributes>().notNull().default({}),
}, (t) => [
  index('fleet_sessions_expiresat_idx').on(t.expiresAt),
  index('fleet_sessions_userid_idx').on(t.userId),
]);

/** Positions decoded by the Rust server and not processed yet. */
export const positionInbox = pgTable('fleet_position_inbox', {
  id: id(),
  tenantId: tenantIdPlain(),
  deviceId: bigint('deviceid', { mode: 'number' }).notNull(),
  protocol: varchar('protocol', { length: 128 }),
  payload: jsonb('payload').notNull(),
  createdAt: timestamp('createdat', { withTimezone: true }).notNull().defaultNow(),
}, (t) => [
  index('fleet_position_inbox_deviceid_id_idx').on(t.deviceId, t.id),
]);

/** Messages for Inngest, removed once accepted. */
export const outbox = pgTable('fleet_outbox', {
  id: id(),
  tenantId: tenantIdPlain(),
  name: varchar('name', { length: 128 }).notNull(),
  payload: jsonb('payload').notNull(),
  createdAt: timestamp('createdat', { withTimezone: true }).notNull().defaultNow(),
  attempts: integer('attempts').notNull().default(0),
  nextAttemptAt: timestamp('nextattemptat', { withTimezone: true }).notNull().defaultNow(),
  lastError: text('lasterror'),
}, (t) => [
  index('fleet_outbox_nextattemptat_idx').on(t.nextAttemptAt, t.id),
]);

/** Authorization codes of the built-in OpenID provider. Traccar keeps them in memory. */
export const oidcCodes = pgTable('fleet_oidc_codes', {
  codeHash: varchar('codehash', { length: 64 }).primaryKey(),
  tenantId: tenantId(),
  userId: bigint('userid', { mode: 'number' }).notNull().references(() => users.id, { onDelete: 'cascade' }),
  attributes: attributesColumn(),
  expiresAt: timestamp('expiresat', { withTimezone: true }).notNull(),
});

/** Fixed-window counters shared by all API instances. */
export const rateLimits = pgTable('fleet_rate_limits', {
  key: varchar('key', { length: 160 }).primaryKey(),
  windowEnd: timestamp('windowend', { withTimezone: true }).notNull(),
  count: integer('count').notNull().default(0),
}, (t) => [
  index('fleet_rate_limits_windowend_idx').on(t.windowEnd),
]);

/** API requests per user and day, the source of tc_statistics.requests and activeusers. */
export const requestCounts = pgTable('fleet_request_counts', {
  tenantId: tenantId(),
  /** Zero for the service account. */
  userId: bigint('userid', { mode: 'number' }).notNull(),
  day: date('day').notNull(),
  requests: integer('requests').notNull().default(0),
}, (t) => [
  primaryKey({ name: 'fleet_request_counts_pkey', columns: [t.tenantId, t.userId, t.day] }),
]);

/** Files that an administrator uploads to change the web app. Traccar keeps them in its web folder. */
export const files = pgTable('fleet_files', {
  tenantId: tenantId(),
  path: varchar('path', { length: 256 }).notNull(),
  contentType: varchar('contenttype', { length: 128 }),
  content: bytea('content').notNull(),
  updatedAt: timestamp('updatedat', { withTimezone: true }).notNull().defaultNow(),
}, (t) => [
  primaryKey({ name: 'fleet_files_pkey', columns: [t.tenantId, t.path] }),
]);
