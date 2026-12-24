import { bigint, boolean, jsonb, pgTable, timestamp, varchar } from 'drizzle-orm/pg-core';

export const tenants = pgTable('fleet_tenants', {
  id: bigint('id', { mode: 'number' }).primaryKey().generatedByDefaultAsIdentity(),
  name: varchar('name', { length: 128 }).notNull(),
  disabled: boolean('disabled').notNull().default(false),
  attributes: jsonb('attributes').$type<Record<string, unknown>>().notNull().default({}),
  createdAt: timestamp('createdat', { withTimezone: true }).notNull().defaultNow(),
});
