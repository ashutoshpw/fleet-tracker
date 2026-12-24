import { sql } from 'drizzle-orm';
import { type AnyPgColumn, bigint, customType, jsonb } from 'drizzle-orm/pg-core';
import { tenants } from './tenants';

/** The tenant of the current transaction; null (and so rejected) when none is set. */
const currentTenant = sql`nullif(current_setting('fleet.tenant_id', true), '')::bigint`;

export const id = () => bigint('id', { mode: 'number' }).primaryKey().generatedByDefaultAsIdentity();

/** Tenant column for high-volume tables: no foreign key, so inserts don't lock the tenant row. */
export const tenantIdPlain = () => bigint('tenantid', { mode: 'number' }).notNull().default(currentTenant);

export const tenantId = () =>
  tenantIdPlain().references((): AnyPgColumn => tenants.id, { onDelete: 'cascade' });

export const attributesColumn = () =>
  jsonb('attributes').$type<Record<string, unknown>>().notNull().default({});

export const bytea = customType<{ data: Uint8Array; driverData: Buffer }>({
  dataType: () => 'bytea',
  toDriver: (value) => Buffer.from(value),
  fromDriver: (value) => new Uint8Array(value),
});
