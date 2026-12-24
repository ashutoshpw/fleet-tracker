import type { Attributes } from '../json/attributes';
import { writeDate, writeDouble, writeValue } from '../json/writer';

export type FieldKind =
  | 'long' | 'integer' | 'double' | 'boolean' | 'string' | 'date' | 'bytes' | 'attributes' | 'json';

export interface Field<T> {
  readonly kind: FieldKind;
  /** Java type in messages about values that do not fit. */
  readonly javaType?: string;
  readonly initial: () => T;
  /** Applied to values from a request body; the setter in Traccar. */
  accept?(value: T): T;
  /** Read from the database. */
  readonly read: boolean;
  /** Written to the database by add and update. */
  readonly write: boolean;
  /** Present in responses. */
  readonly output: boolean;
}

export type Fields = Record<string, Field<unknown>>;
export type Entity<F extends Fields> = { -readonly [K in keyof F]: F[K] extends Field<infer T> ? T : never };

export interface Model<F extends Fields = Fields> {
  /** Simple name of the Java class, used in permission names and messages. */
  readonly name: string;
  readonly javaClass: string;
  readonly table: string;
  /** In the order in which Jackson writes them. */
  readonly fields: F;
  /** Accepts members it does not know. */
  readonly ignoreUnknown: boolean;
  /** Members that are skipped in request bodies without an error. */
  readonly ignored: readonly string[];
}

export type EntityOf<M extends Model> = Entity<M['fields']>;

type Options<T> = Partial<Omit<Field<T>, 'kind'>>;

function field<T>(kind: FieldKind, initial: () => T, options: Options<T> = {}): Field<T> {
  return { kind, initial, read: true, write: true, output: true, ...options };
}

export const long = (options?: Options<number>) => field<number>('long', () => 0, options);
/** A 63-bit value that does not fit a JavaScript number, like a token id. */
export const bigLong = (options?: Options<number | bigint>) => field<number | bigint>('long', () => 0, options);
export const integer = (options?: Options<number>) => field<number>('integer', () => 0, options);
export const double = (options?: Options<number>) => field<number>('double', () => 0, options);
export const boolean = (options?: Options<boolean>) => field<boolean>('boolean', () => false, options);
export const string = (options?: Options<string | null>) => field<string | null>('string', () => null, options);
export const date = (options?: Options<Date | null>) => field<Date | null>('date', () => null, options);
export const bytes = (options?: Options<Uint8Array | null>) => field<Uint8Array | null>('bytes', () => null, options);
export const attributes = (options?: Options<Attributes>) => field<Attributes>('attributes', () => ({}), options);
export const json = <T>(options?: Options<T | null>) => field<T | null>('json', () => null, options);

/** Not a column. */
export const transient = { read: false, write: false } as const;
/** Read from the database but never written by add or update. */
export const readOnly = { write: false } as const;
/** Kept out of responses. */
export const hidden = { output: false } as const;

export function defineModel<F extends Fields>(
  name: string,
  table: string,
  fields: F,
  options: Partial<Pick<Model, 'ignoreUnknown' | 'ignored'>> = {},
): Model<F> {
  return {
    name, table, fields, javaClass: `org.traccar.model.${name}`, ignoreUnknown: false, ignored: [], ...options,
  };
}

/** A new object with Java's default values. */
export function create<F extends Fields>(model: Model<F>, values: Partial<Entity<F>> = {}): Entity<F> {
  const entity: Record<string, unknown> = {};
  for (const [name, definition] of Object.entries(model.fields)) {
    entity[name] = definition.initial();
  }
  return Object.assign(entity, values) as Entity<F>;
}

function writeField(kind: FieldKind, value: unknown): string {
  if (value == null) return 'null';
  if (kind === 'double') return writeDouble(value as number);
  if (kind === 'date') return writeDate(value as Date);
  return writeValue(value);
}

export function writeEntity<F extends Fields>(model: Model<F>, entity: Entity<F>): string {
  const members: string[] = [];
  for (const [name, definition] of Object.entries(model.fields)) {
    if (definition.output) {
      members.push(`"${name}":${writeField(definition.kind, entity[name])}`);
    }
  }
  return `{${members.join(',')}}`;
}

export function writeEntities<F extends Fields>(model: Model<F>, entities: readonly Entity<F>[]): string {
  return `[${entities.map((entity) => writeEntity(model, entity)).join(',')}]`;
}
