import { ApiException, BodyException, NullPointerException } from '../errors';
import type { Entity, Field, Fields, Model } from '../model/define';
import { create } from '../model/define';
import type { Attributes } from './attributes';
import { JsonSource, JsonSyntaxException, type ParsedJson, parseBody } from './parser';

const JAVA_TYPES: Record<string, string> = {
  long: 'long',
  integer: 'int',
  double: 'double',
  boolean: 'boolean',
  string: 'java.lang.String',
  date: 'java.util.Date',
  bytes: 'byte[]',
  attributes: 'org.traccar.model.AttributeMap',
};

/** Signals that a value does not fit; the caller adds where. */
class Mismatch extends Error {
  constructor(message: string, /** Whether Jackson points behind the value. */ readonly after = false) {
    super(message);
  }
}

/** How Jackson names the kind of a value. */
export function describe(value: unknown): string {
  if (Array.isArray(value)) return 'Array value (token `JsonToken.START_ARRAY`)';
  if (typeof value === 'object' && value !== null) return 'Object value (token `JsonToken.START_OBJECT`)';
  if (typeof value === 'boolean') return `Boolean value (token \`JsonToken.VALUE_${String(value).toUpperCase()}\`)`;
  if (typeof value === 'number' && !Number.isInteger(value)) {
    return 'Floating-point value (token `JsonToken.VALUE_NUMBER_FLOAT`)';
  }
  if (typeof value === 'number' || typeof value === 'bigint') {
    return 'Integer value (token `JsonToken.VALUE_NUMBER_INT`)';
  }
  return 'String value (token `JsonToken.VALUE_STRING`)';
}

function mismatch(javaType: string, value: unknown, problem?: string): never {
  const from = typeof value === 'string' ? `String ${JSON.stringify(value)}: ${problem}` : describe(value);
  throw new Mismatch(`Cannot deserialize value of type \`${javaType}\` from ${from}`);
}

/** Message for a scalar where an object belongs. */
export function cannotConstruct(javaClass: string, value: unknown): string {
  const [argument, source] = typeof value === 'string' ? ['String', `String value ('${value}')`]
    : typeof value === 'boolean' ? ['boolean/Boolean', `boolean value (${value})`]
      : Number.isInteger(Number(value)) ? ['int/Int', `Number value (${String(value)})`]
        : ['double/Double', `Number value (${String(value)})`];
  return `Cannot construct instance of \`${javaClass}\` (although at least one Creator exists): `
    + `no ${argument}-argument constructor/factory method to deserialize from ${source}`;
}

const ISO_DATE = /^\d{4}-\d{2}-\d{2}(T\d{2}:\d{2}(:\d{2}(\.\d{1,9})?)?)?(Z|[+-]\d{2}(:?\d{2})?)?$/;
const DATE_FORMS = `"yyyy-MM-dd'T'HH:mm:ss.SSSX", "yyyy-MM-dd'T'HH:mm:ss.SSS", "EEE, dd MMM yyyy HH:mm:ss zzz", `
  + '"yyyy-MM-dd"';

export function parseBodyDate(text: string): Date | null {
  if (/^-?\d{6,}$/.test(text)) return new Date(Number(text));
  if (ISO_DATE.test(text)) {
    let iso = text.replace(/([+-]\d{2})$/, '$1:00').replace(/([+-]\d{2})(\d{2})$/, '$1:$2');
    if (text.includes('T')) {
      if (!/(Z|[+-]\d{2}:\d{2})$/.test(iso)) iso += 'Z';
      iso = iso.replace(/T(\d{2}:\d{2})(?=Z|[+-])/, 'T$1:00').replace(/(\.\d{3})\d+/, '$1');
    } else {
      iso = `${iso.slice(0, 10)}T00:00:00Z`;
    }
    const date = new Date(iso);
    return Number.isNaN(date.getTime()) ? null : date;
  }
  if (/^[A-Z][a-z]{2}, \d{2} [A-Z][a-z]{2} \d{4} \d{2}:\d{2}:\d{2} \w+/.test(text)) {
    const date = new Date(text);
    return Number.isNaN(date.getTime()) ? null : date;
  }
  return null;
}

function readNumber(kind: 'long' | 'integer' | 'double', value: unknown): number | bigint {
  const javaType = JAVA_TYPES[kind]!;
  let result: number | bigint;
  if (typeof value === 'number' || typeof value === 'bigint') {
    result = value;
  } else if (typeof value === 'string') {
    const text = value.trim();
    if (text === '') return 0;
    if (!(kind === 'double' ? /^[+-]?(\d+\.?\d*|\.\d+)([eE][+-]?\d+)?$/ : /^[+-]?\d+$/).test(text)) {
      mismatch(javaType, value, kind === 'double'
        ? 'not a valid `double` value (as String to convert)'
        : `not a valid \`${javaType}\` value`);
    }
    result = Number(text);
  } else {
    mismatch(javaType, value);
  }
  if (kind === 'double') return Number(result);
  if (typeof result === 'number') result = Math.trunc(result);
  const limit = kind === 'integer' ? 2n ** 31n : 2n ** 63n;
  const exact = BigInt(result);
  if (exact >= limit || exact < -limit) {
    throw new Mismatch(`Numeric value (${exact}) out of range of ${JAVA_TYPES[kind]} `
      + `(${-limit} - ${limit - 1n})`, true);
  }
  return result;
}

function readBytes(value: unknown): Uint8Array {
  if (typeof value !== 'string') {
    mismatch('byte[]', value);
  }
  const invalid = /[^A-Za-z0-9+/=\s]/.exec(value)?.[0];
  if (invalid) {
    const code = invalid.charCodeAt(0).toString(16);
    mismatch('byte[]', invalid, 'Failed to decode VALUE_STRING as base64 (MIME-NO-LINEFEEDS): '
      + `Illegal character '${invalid}' (code 0x${code}) in base64 content`);
  }
  return new Uint8Array(Buffer.from(value, 'base64'));
}

function readValue(definition: Field<unknown>, value: unknown, literal: string): unknown {
  const { kind } = definition;
  if (value === null) {
    return definition.kind === 'attributes' ? {} : definition.kind === 'json' ? null : emptyValue(kind);
  }
  switch (kind) {
    case 'long':
    case 'integer':
    case 'double':
      return readNumber(kind, value);
    case 'boolean':
      if (typeof value === 'boolean') return value;
      if (typeof value === 'number' && Number.isInteger(value)) return value !== 0;
      if (typeof value === 'string') {
        const text = value.trim();
        if (/^(true|True|TRUE)$/.test(text)) return true;
        if (/^(false|False|FALSE|)$/.test(text)) return false;
        return mismatch('boolean', value, 'only "true"/"True"/"TRUE" or "false"/"False"/"FALSE" recognized');
      }
      return mismatch('boolean', value);
    case 'string':
      if (typeof value === 'object') return mismatch('java.lang.String', value);
      return typeof value === 'number' || typeof value === 'bigint' ? literal : String(value);
    case 'date': {
      if (typeof value === 'number') return new Date(value);
      if (typeof value !== 'string') return mismatch('java.util.Date', value);
      if (value.trim() === '') return null;
      return parseBodyDate(value.trim()) ?? mismatch('java.util.Date', value,
        `not a valid representation (error: Failed to parse Date value '${value}': Cannot parse date "${value}": `
        + `not compatible with any of standard forms (${DATE_FORMS}))`);
    }
    case 'bytes':
      return readBytes(value);
    case 'attributes':
      if (typeof value !== 'object') throw new Mismatch(cannotConstruct(JAVA_TYPES.attributes!, value));
      if (Array.isArray(value)) return mismatch(JAVA_TYPES.attributes!, value);
      return value as Attributes;
    case 'json':
      if (definition.javaType === 'java.lang.Double') return readNumber('double', value);
      if (definition.javaType === 'java.lang.Long') return readNumber('long', value);
      return value;
  }
}

function emptyValue(kind: Field<unknown>['kind']): unknown {
  if (kind === 'boolean') return false;
  return kind === 'long' || kind === 'integer' || kind === 'double' ? 0 : null;
}

const referenceChain = (model: Model, name: string): string =>
  ` (through reference chain: ${model.javaClass}["${name}"])`;

/** Builds a model object from a request body, with Jackson's conversions and messages. */
export function readEntity<F extends Fields>(model: Model<F>, text: string): Entity<F> | null {
  if (/^\s*\[/.test(text)) {
    // Refused at the first token, whatever follows it.
    throw new BodyException(`Cannot deserialize value of type \`${model.javaClass}\` from ${describe([])}`
      + new JsonSource(text).location(text.indexOf('[')));
  }
  try {
    return readParsedEntity(model, parseBody(text.trim() === '' ? 'null' : text));
  } catch (error) {
    if (error instanceof JsonSyntaxException && error.member !== null) {
      throw new BodyException(`${error.message}${referenceChain(model, error.member)}`);
    }
    throw error;
  }
}

function readParsedEntity<F extends Fields>(model: Model<F>, parsed: ParsedJson): Entity<F> | null {
  const { value, source, offsets } = parsed;
  if (value === null) return null;
  if (typeof value !== 'object') {
    throw new BodyException(cannotConstruct(model.javaClass, value) + source.location(source.text.search(/\S/)));
  }

  const entity = create(model);
  const target = entity as Record<string, unknown>;
  for (const [name, member] of Object.entries(value)) {
    const offset = offsets.get(value)?.get(name) ?? 0;
    const chain = referenceChain(model, name);
    if (model.ignored.includes(name)) continue;
    const definition = model.fields[name];
    if (!definition?.output) {
      if (model.ignoreUnknown) continue;
      const known = Object.keys(model.fields).filter((key) => model.fields[key]!.output);
      throw new BodyException(`Unrecognized field "${name}" (class ${model.javaClass}), not marked as ignorable `
        + `(${known.length} known properties: ${known.map((key) => `"${key}"`).join(', ')})`
        + source.location(offset + 1) + chain);
    }
    const literal = /^[-+.\deE]*/.exec(source.text.slice(offset, offset + 400))![0];
    let converted: unknown;
    try {
      converted = readValue(definition, member, literal);
    } catch (error) {
      if (error instanceof Mismatch) {
        throw new BodyException(
          error.message + source.location(error.after ? offset + literal.length : offset) + chain);
      }
      throw error;
    }
    try {
      target[name] = definition.accept ? definition.accept(converted) : converted;
    } catch (error) {
      if (error instanceof BodyException) {
        throw new BodyException(error.message + chain);
      }
      if (error instanceof ApiException) {
        // Jackson adds the place only to unexpected errors in a setter.
        const place = error instanceof NullPointerException ? source.location(offset) : '';
        throw new BodyException(error.message + place + chain);
      }
      throw error;
    }
  }
  return entity;
}
