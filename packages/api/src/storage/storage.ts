// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2022 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in TypeScript on top of Drizzle, Postgres only.
import type { Transaction } from '@fleet/db';
import { type SQL, sql } from 'drizzle-orm';
import { StorageException } from '../errors';
import type { Attributes } from '../json/attributes';
import { parseJson } from '../json/parser';
import { writeValue } from '../json/writer';
import { create, type Entity, type Field, type Fields, type Model } from '../model/define';
import { Device, Position } from '../model/models';
import {
  type Columns, type Condition, formatCondition, formatOrder, linkKey, linkTable, name, type Order, ownedBy,
  permissionQuery, type Query, type Value, parameter, equals, between, merge,
} from './query';

/** A link between two objects, one row of a table like tc_user_device. */
export interface Link {
  owner: Model;
  ownerId: number;
  property: Model;
  propertyId: number;
}

interface PostgresError {
  code?: string;
  severity?: string;
  message: string;
  detail?: string;
  hint?: string;
  position?: string;
}

/** Turns a database error into the text that the Postgres driver of Traccar gives. */
function storageException(error: unknown): Error {
  const cause = ((error as Error).cause ?? error) as PostgresError;
  if (!cause.code || !cause.severity) {
    return error as Error;
  }
  let message = `org.postgresql.util.PSQLException: ${cause.severity}: ${cause.message}`;
  // The detail of a missing value prints the whole row, which has columns that clients should not see.
  if (cause.detail && cause.code !== '23502') {
    message += `\n  Detail: ${cause.detail.replace('Key (tenantid, ', 'Key (').replace(/=\(\d+, /, '=(')}`;
  }
  if (cause.hint) message += `\n  Hint: ${cause.hint}`;
  if (cause.position) message += `\n  Position: ${cause.position}`;
  return new StorageException(message, { cause: error });
}

const selected = (columns: Columns | undefined, field: string) =>
  !columns || ('include' in columns ? columns.include.includes(field) : !columns.exclude.includes(field));

/** Dates as epoch milliseconds and JSON as text, so that no value loses precision in the driver. */
function selectField(field: string, definition: Field<unknown>): SQL {
  const column = name(field);
  switch (definition.kind) {
    case 'date':
      return sql`(extract(epoch FROM ${column}) * 1000)::float8 AS ${column}`;
    case 'attributes':
    case 'json':
      return sql`${column}::text AS ${column}`;
    default:
      return column;
  }
}

function decode(definition: Field<unknown>, value: unknown): unknown {
  if (value == null) {
    return definition.initial();
  }
  switch (definition.kind) {
    case 'long': {
      const number = Number(value);
      return Number.isSafeInteger(number) ? number : BigInt(value as string);
    }
    case 'date':
      return new Date(Math.round(Number(value)));
    case 'attributes':
      return parseJson(value as string) as Attributes;
    case 'json':
      return parseJson(value as string);
    case 'bytes':
      return new Uint8Array(value as Buffer);
    case 'string':
      return String(value);
    default:
      return value;
  }
}

/** JSON text for a jsonb column, without the characters that Postgres cannot keep there. */
function jsonColumn(value: unknown): SQL {
  const text = writeValue(value)
    .replace(/(?<!\\)((?:\\\\)*)\\u0000/g, '$1')
    // Written only for half of a surrogate pair.
    .replace(/(?<!\\)((?:\\\\)*)\\ud[89a-f][0-9a-f]{2}/g, '$1\ufffd');
  return sql`${text}::jsonb`;
}

function encode(field: string, definition: Field<unknown>, value: unknown): SQL {
  switch (definition.kind) {
    case 'long':
      // Traccar stores a missing reference as null, but shows it as zero.
      return sql`${field.endsWith('Id') && !value ? null : parameter(value as Value)}`;
    case 'attributes':
      return jsonColumn(value ?? {});
    case 'json':
      return value == null ? sql`NULL` : jsonColumn(value);
    case 'bytes':
      return sql`${value == null ? null : Buffer.from(value as Uint8Array)}`;
    default:
      return sql`${parameter(value as Value)}`;
  }
}

/**
 * Reads and writes Traccar objects inside the transaction of a request. Which tenant it sees is
 * decided by the transaction, never by a query here.
 */
export class Storage {
  constructor(private readonly tx: Transaction) {}

  async execute<T extends Record<string, unknown> = Record<string, unknown>>(query: SQL): Promise<T[]> {
    try {
      return (await this.tx.execute(query)).rows as T[];
    } catch (error) {
      throw storageException(error);
    }
  }

  async getObjects<F extends Fields>(model: Model<F>, query: Query = {}): Promise<Entity<F>[]> {
    const fields = Object.entries(model.fields)
      .filter(([field, definition]) => definition.read && selected(query.columns, field));
    const rows = await this.execute(sql`SELECT ${
      sql.join(fields.map(([field, definition]) => selectField(field, definition)), sql`, `)
    } FROM ${name(model.table)}${
      query.condition ? sql` WHERE ${formatCondition(query.condition)}` : sql``
    }${query.order ? formatOrder(model.table, query.order) : sql``}`);
    return rows.map((row) => this.toEntity(model, fields, row));
  }

  async getObject<F extends Fields>(model: Model<F>, query: Query = {}): Promise<Entity<F> | null> {
    const order: Order | undefined = query.order && { ...query.order, limit: query.order.limit ?? 1 };
    return (await this.getObjects(model, { ...query, order }))[0] ?? null;
  }

  getById<F extends Fields>(model: Model<F>, id: number | bigint): Promise<Entity<F> | null> {
    return this.getObject(model, { condition: equals('id', id) });
  }

  private toEntity<F extends Fields>(
    model: Model<F>, fields: [string, Field<unknown>][], row: Record<string, unknown>,
  ): Entity<F> {
    const entity: Record<string, unknown> = create(model);
    for (const [field, definition] of fields) {
      entity[field] = decode(definition, row[field.toLowerCase()]);
    }
    return entity as Entity<F>;
  }

  private assignments<F extends Fields>(
    model: Model<F>, entity: Entity<F>, columns: Columns | undefined,
  ): { column: SQL; value: SQL }[] {
    const included = columns && 'include' in columns ? columns.include : null;
    return Object.entries(model.fields)
      .filter(([field, definition]) => (included
        ? included.includes(field)
        : definition.write && field !== 'id' && selected(columns, field)))
      .map(([field, definition]) => ({ column: name(field), value: encode(field, definition, entity[field]) }));
  }

  /** Stores a new object and returns its id. */
  async addObject<F extends Fields>(model: Model<F>, entity: Entity<F>, columns?: Columns): Promise<number> {
    const values = this.assignments(model, entity, columns);
    const rows = await this.execute<{ id: string }>(sql`INSERT INTO ${name(model.table)} (${
      sql.join(values.map(({ column }) => column), sql`, `)
    }) VALUES (${sql.join(values.map(({ value }) => value), sql`, `)}) RETURNING id`);
    return Number(rows[0]!.id);
  }

  async updateObject<F extends Fields>(
    model: Model<F>, entity: Entity<F>, query: { columns?: Columns; condition: Condition },
  ): Promise<void> {
    const values = this.assignments(model, entity, query.columns)
      .map(({ column, value }) => sql`${column} = ${value}`);
    await this.execute(sql`UPDATE ${name(model.table)} SET ${sql.join(values, sql`, `)} WHERE ${
      formatCondition(query.condition)}`);
  }

  async removeObjects(model: Model, condition: Condition): Promise<void> {
    await this.execute(sql`DELETE FROM ${name(model.table)} WHERE ${formatCondition(condition)}`);
  }

  /** Links between two kinds of objects. An id of zero matches every object. */
  async getLinks(filter: Link): Promise<Link[]> {
    const ownerKey = linkKey(filter.owner);
    const propertyKey = linkKey(filter.property);
    const conditions: Condition[] = [];
    if (filter.ownerId > 0) conditions.push(equals(ownerKey, filter.ownerId));
    if (filter.propertyId > 0) conditions.push(equals(propertyKey, filter.propertyId));
    const condition = merge(conditions);
    const rows = await this.execute<{ owner: string; property: string }>(sql`SELECT ${name(ownerKey)} AS owner, ${
      name(propertyKey)} AS property FROM ${name(linkTable(filter.owner, filter.property))}${
      condition ? sql` WHERE ${formatCondition(condition)}` : sql``}`);
    return rows.map((row) => ({ ...filter, ownerId: Number(row.owner), propertyId: Number(row.property) }));
  }

  async addLink(link: Link): Promise<void> {
    await this.execute(sql`INSERT INTO ${name(linkTable(link.owner, link.property))} (${
      name(linkKey(link.owner))}, ${name(linkKey(link.property))}) VALUES (${link.ownerId}, ${link.propertyId})`);
  }

  async removeLink(link: Link): Promise<void> {
    await this.execute(sql`DELETE FROM ${name(linkTable(link.owner, link.property))} WHERE ${
      name(linkKey(link.owner))} = ${link.ownerId} AND ${name(linkKey(link.property))} = ${link.propertyId}`);
  }

  private positionColumns(): SQL {
    return sql.join(Object.entries(Position.fields).map(([field, definition]) => selectField(field, definition)),
      sql`, `);
  }

  private latestPositionsWhere(condition: SQL): SQL {
    // OFFSET 0 keeps the subquery separate, so each device reads only the partition of its fix time.
    return sql`SELECT latest.* FROM tc_devices AS device CROSS JOIN LATERAL (
      SELECT ${this.positionColumns()} FROM tc_positions
      WHERE id = device.positionid AND deviceid = device.id AND fixtime = device.positiontime OFFSET 0
    ) AS latest WHERE ${condition}`;
  }

  /** The latest position of one device, or null when it has not reported yet. */
  async getLatestPosition(deviceId: number): Promise<Position | null> {
    const rows = await this.execute(this.latestPositionsWhere(sql`device.id = ${deviceId}`));
    return rows[0] ? this.toEntity(Position, Object.entries(Position.fields), rows[0]) : null;
  }

  /** The latest position of every device that a user can see. `periodSeconds` leaves out older ones. */
  async getLatestPositions(user: Model, userId: number, periodSeconds = 0): Promise<Position[]> {
    const permission = ownedBy(user, userId, Device);
    if (permission.kind !== 'permission') return [];
    const recent = periodSeconds > 0
      ? sql`device.positiontime > ${new Date(Date.now() - periodSeconds * 1000).toISOString()} AND ` : sql``;
    const rows = await this.execute(
      this.latestPositionsWhere(sql`${recent}device.id IN (${permissionQuery(permission)})`));
    return rows.map((row) => this.toEntity(Position, Object.entries(Position.fields), row));
  }

  /** Positions of a device in a period, oldest first. */
  getPositions(deviceId: number, from: Date, to: Date, limit = 0, offset = 0): Promise<Position[]> {
    return this.getObjects(Position, {
      condition: merge([equals('deviceId', deviceId), between('fixTime', from, to)]),
      order: { column: 'fixTime', limit, offset },
    });
  }
}
