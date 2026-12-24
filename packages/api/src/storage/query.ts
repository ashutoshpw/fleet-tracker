// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2022 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in TypeScript on top of Drizzle, Postgres only.
import { type SQL, sql } from 'drizzle-orm';
import { SilentException } from '../errors';
import type { Model } from '../model/define';

export const MAX_GROUP_DEPTH = 3;

export type Condition =
  | { kind: 'compare'; column: string; operator: '=' | '<' | '>' | '<=' | '>='; value: Value }
  | { kind: 'between'; column: string; from: Value; to: Value }
  | { kind: 'binary'; operator: 'AND' | 'OR'; first: Condition; second: Condition }
  | { kind: 'contains'; columns: readonly string[]; value: string }
  | PermissionCondition;

export interface PermissionCondition {
  kind: 'permission';
  owner: Model;
  ownerId: number;
  property: Model;
  propertyId: number;
  excludeGroups: boolean;
}

export type Value = string | number | bigint | boolean | Date | null | undefined;

export interface Order {
  column: string;
  descending?: boolean;
  limit?: number;
  offset?: number;
}

export type Columns = { include: readonly string[] } | { exclude: readonly string[] };

export interface Query {
  /** All columns when left out. */
  columns?: Columns;
  condition?: Condition | null;
  order?: Order;
}

export const equals = (column: string, value: Value): Condition => ({ kind: 'compare', column, operator: '=', value });

export const compare = (
  column: string, operator: '=' | '<' | '>' | '<=' | '>=', value: Value,
): Condition => ({ kind: 'compare', column, operator, value });

export const between = (column: string, from: Value, to: Value): Condition => ({ kind: 'between', column, from, to });

export const and = (first: Condition, second: Condition): Condition => ({
  kind: 'binary', operator: 'AND', first, second,
});

export const or = (first: Condition, second: Condition): Condition => ({
  kind: 'binary', operator: 'OR', first, second,
});

export const contains = (columns: readonly string[], value: string): Condition => ({
  kind: 'contains', columns, value,
});

/** All conditions together, or null when there are none. */
export function merge(conditions: readonly Condition[]): Condition | null {
  return conditions.length > 0 ? conditions.reduce(and) : null;
}

/** Objects of `property` that are linked to an owner, directly or through groups. */
export const ownedBy = (
  owner: Model, ownerId: number, property: Model, options: { excludeGroups?: boolean } = {},
): Condition => ({
  kind: 'permission', owner, ownerId, property, propertyId: 0, excludeGroups: options.excludeGroups ?? false,
});

/** Objects of `owner` that a property is linked to, directly or through groups. */
export const ownersOf = (
  owner: Model, property: Model, propertyId: number, options: { excludeGroups?: boolean } = {},
): Condition => ({
  kind: 'permission', owner, ownerId: 0, property, propertyId, excludeGroups: options.excludeGroups ?? false,
});

const decapitalize = (name: string) => name.charAt(0).toLowerCase() + name.slice(1);

/** Member name of a link, like deviceId or managedUserId. */
export const linkKey = (model: Model): string => `${decapitalize(model.name)}Id`;

export function linkTable(owner: Model, property: Model): string {
  const propertyName = property.name.replace(/^(Managed|Linked)/, '');
  return `tc_${decapitalize(owner.name)}_${decapitalize(propertyName)}`;
}

/** Names come from the models, never from requests; the check guards against mistakes. */
export function name(identifier: string): SQL {
  if (!/^[A-Za-z_][A-Za-z0-9_]*$/.test(identifier)) {
    throw new Error(`Invalid identifier ${identifier}`);
  }
  return sql`${sql.identifier(identifier.toLowerCase())}`;
}

export function parameter(value: Value): string | number | boolean | null {
  if (value == null) return null;
  if (value instanceof Date) return value.toISOString();
  return typeof value === 'bigint' ? value.toString() : value;
}

function required(value: Value): string | number | boolean {
  const result = parameter(value);
  if (result === null) {
    throw new SilentException('java.lang.NullPointerException');
  }
  return result;
}

const isGrouped = (model: Model) => ['Device', 'LinkedDevice', 'Group'].includes(model.name);
const isDevice = (model: Model) => ['Device', 'LinkedDevice'].includes(model.name);

/** Every group paired with itself, its parent and its grandparent. */
const ALL_GROUPS = sql`(
  SELECT id AS parentid, id AS groupid FROM tc_groups
  UNION SELECT groupid AS parentid, id AS groupid FROM tc_groups WHERE groupid IS NOT NULL
  UNION SELECT g2.groupid AS parentid, g1.id AS groupid FROM tc_groups AS g2
    INNER JOIN tc_groups AS g1 ON g2.id = g1.groupid WHERE g2.groupid IS NOT NULL
)`;

export function permissionQuery(condition: PermissionCondition): SQL {
  const { owner, ownerId, property, propertyId } = condition;
  const byOwner = ownerId > 0;
  const output = name(linkKey(byOwner ? property : owner));
  const key = name(linkKey(byOwner ? owner : property));
  const id = parameter(byOwner ? ownerId : propertyId);
  const table = name(linkTable(owner, property));

  const direct = sql`SELECT ${table}.${output} FROM ${table} WHERE ${key} = ${id}`;
  if (condition.excludeGroups || !(isGrouped(owner) || isGrouped(property))) {
    return direct;
  }

  const group = { ...owner, name: 'Group' };
  const groupTable = name(isGrouped(owner) ? linkTable(group, property) : linkTable(owner, group));
  const expandDevices = isGrouped(owner) ? isDevice(owner) : isDevice(property);
  // With devices expanded, each column exists in only one of the joined tables.
  const source = expandDevices ? sql`` : linkKey(byOwner ? property : owner) === 'groupId'
    ? sql`all_groups.` : sql`${groupTable}.`;
  const devices = sql`INNER JOIN (
    SELECT groupid AS parentid, id AS deviceid FROM tc_devices WHERE groupid IS NOT NULL
  ) AS devices ON all_groups.groupid = devices.parentid`;

  return sql`${direct} UNION SELECT DISTINCT ${source}${output} FROM ${groupTable}
    INNER JOIN ${ALL_GROUPS} AS all_groups ON ${groupTable}.groupid = all_groups.parentid
    ${expandDevices ? devices : sql``}
    WHERE ${key} = ${id}`;
}

export function formatCondition(condition: Condition): SQL {
  switch (condition.kind) {
    case 'compare':
      return sql`${name(condition.column)} ${sql.raw(condition.operator)} ${required(condition.value)}`;
    case 'between':
      return sql`${name(condition.column)} BETWEEN ${required(condition.from)} AND ${required(condition.to)}`;
    case 'binary': {
      const joined = sql`${formatCondition(condition.first)} ${sql.raw(condition.operator)} ${
        formatCondition(condition.second)}`;
      return condition.operator === 'OR' ? sql`(${joined})` : joined;
    }
    case 'contains': {
      const pattern = `%${condition.value.toLowerCase()}%`;
      const parts = condition.columns.map((column) => sql`LOWER(${name(column)}) LIKE ${pattern}`);
      return sql`(${sql.join(parts, sql` OR `)})`;
    }
    case 'permission':
      return sql`id IN (${permissionQuery(condition)})`;
  }
}

export function formatOrder(table: string, order: Order): SQL {
  // Qualified, because selected dates are expressions with the name of their column.
  const parts = [sql` ORDER BY ${name(table)}.${name(order.column)}`];
  if (order.descending) parts.push(sql` DESC`);
  if (order.limit && order.limit > 0) {
    parts.push(sql` LIMIT ${order.limit}`);
    if (order.offset && order.offset > 0) parts.push(sql` OFFSET ${order.offset}`);
  }
  return sql.join(parts);
}
