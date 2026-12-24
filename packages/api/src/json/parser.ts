import { BodyException } from '../errors';
import { markDouble } from './attributes';

/** Where Jackson says an error is. Kept because clients print the message as it is. */
export class JsonSource {
  constructor(readonly text: string) {}

  position(offset: number): string {
    const before = this.text.slice(0, offset);
    const line = before.split('\n').length;
    const column = offset - before.lastIndexOf('\n');
    return `[Source: REDACTED (\`StreamReadFeature.INCLUDE_SOURCE_IN_LOCATION\` disabled); `
      + `line: ${line}, column: ${column}]`;
  }

  location(offset: number): string {
    return `\n at ${this.position(offset)}`;
  }
}

/** The text is not valid JSON. */
export class JsonSyntaxException extends BodyException {
  /** Member of the outermost object whose value was being read, which Jackson then names. */
  constructor(message: string, readonly member: string | null) {
    super(message);
  }
}

const MAX_DEPTH = 1000;
const NUMBER = /-?(?:0|[1-9]\d*)(\.\d+)?([eE][+-]?\d+)?/y;
const WORD = /[A-Za-z0-9_$]+/y;

/**
 * JSON parser that keeps what JSON.parse loses: integers of any size (as bigint beyond 2^53) and
 * which numbers were written as floating point.
 */
class Parser {
  private offset = 0;
  private depth = 0;
  private member: string | null = null;
  /** Offsets where the members of an object or array begin, for error messages. */
  readonly offsets = new WeakMap<object, Map<string, number>>();

  constructor(private readonly text: string, private readonly source: JsonSource) {}

  parse(): unknown {
    const value = this.value();
    this.space();
    if (this.offset < this.text.length) {
      this.value();
      this.fail('Trailing token found after value');
    }
    return value;
  }

  private fail(message: string, offset = this.offset): never {
    throw new JsonSyntaxException(message + this.source.location(offset), this.member);
  }

  private space(): void {
    while (this.offset < this.text.length && ' \t\r\n'.includes(this.text[this.offset]!)) {
      this.offset += 1;
    }
  }

  private unexpected(expected: string): never {
    const char = this.text[this.offset];
    if (char === undefined) {
      this.fail('Unexpected end-of-input');
    }
    this.fail(`Unexpected character ('${char}' (code ${char.codePointAt(0)})): ${expected}`);
  }

  private unclosed(container: string, start: number): string {
    return `Unexpected end-of-input: expected close marker for ${container} `
      + `(start marker at ${this.source.position(start)})`;
  }

  private wrongClose(container: string, expected: string, start: number): never {
    this.fail(`Unexpected close marker '${this.text[this.offset]}': expected '${expected}' `
      + `(for ${container} starting at ${this.source.position(start)})`);
  }

  private value(): unknown {
    this.space();
    const char = this.text[this.offset];
    if (char === '{' || char === '[') {
      this.depth += 1;
      if (this.depth > MAX_DEPTH) {
        throw new JsonSyntaxException(`Document nesting depth (${this.depth}) exceeds the maximum allowed (${MAX_DEPTH}, `
          + 'from `StreamReadConstraints.getMaxNestingDepth()`)', this.member);
      }
      const result = char === '{' ? this.object() : this.array();
      this.depth -= 1;
      return result;
    }
    if (char === '"') return this.string();
    if (char !== undefined && (char === '-' || (char >= '0' && char <= '9'))) return this.number().value;
    WORD.lastIndex = this.offset;
    const word = WORD.exec(this.text)?.[0];
    if (word === 'true' || word === 'false' || word === 'null') {
      this.offset += word.length;
      return word === 'null' ? null : word === 'true';
    }
    if (word) {
      this.fail(`Unrecognized token '${word}': was expecting (JSON String, Number, Array, Object or token `
        + "'null', 'true' or 'false')");
    }
    return this.unexpected("expected a valid value (JSON String, Number, Array, Object or token 'null', 'true' or 'false')");
  }

  private number(): { value: number | bigint; double: boolean } {
    NUMBER.lastIndex = this.offset;
    const match = NUMBER.exec(this.text);
    if (!match) {
      this.offset += 1;
      return this.unexpected('expected digit (0-9) to follow minus sign, for valid numeric value');
    }
    this.offset += match[0].length;
    const double = match[1] !== undefined || match[2] !== undefined;
    const value = Number(match[0]);
    return { value: double || Number.isSafeInteger(value) ? value : BigInt(match[0]), double };
  }

  private string(kind = 'VALUE_STRING'): string {
    const start = this.offset;
    let end = start + 1;
    while (end < this.text.length && this.text[end] !== '"') {
      if (this.text[end]! < ' ') {
        this.fail(`Illegal unquoted character ((CTRL-CHAR, code ${this.text.charCodeAt(end)})): `
          + 'has to be escaped using backslash to be included in string value', end);
      }
      end += this.text[end] === '\\' ? 2 : 1;
    }
    if (end >= this.text.length) {
      this.fail(`Unexpected end-of-input in ${kind}`, this.text.length);
    }
    this.offset = end + 1;
    try {
      return JSON.parse(this.text.slice(start, end + 1)) as string;
    } catch {
      return this.badEscape(start + 1, end);
    }
  }

  private badEscape(from: number, to: number): never {
    for (let index = from; index < to; index += 1) {
      if (this.text[index] !== '\\') continue;
      index += 1;
      const char = this.text[index]!;
      if (char === 'u') {
        const digits = /^[\da-fA-F]{0,4}/.exec(this.text.slice(index + 1, index + 5))![0];
        if (digits.length < 4) {
          this.offset = index + 1 + digits.length;
          this.unexpected('expected a hex-digit for character escape sequence');
        }
      } else if (!'"\\/bfnrt'.includes(char)) {
        this.fail(`Unrecognized character escape '${char}' (code ${char.codePointAt(0)})`, index);
      }
    }
    return this.fail('Unrecognized character escape', to);
  }

  private item(container: object, key: string): unknown {
    this.space();
    const char = this.text[this.offset];
    if (char !== undefined && (char === '-' || (char >= '0' && char <= '9'))) {
      const { value, double } = this.number();
      if (double) markDouble(container, key);
      return value;
    }
    return this.value();
  }

  private array(): unknown[] {
    const result: unknown[] = [];
    const start = this.offset;
    const offsets = new Map<string, number>();
    this.offsets.set(result, offsets);
    this.offset += 1;
    this.space();
    if (this.text[this.offset] === ']') {
      this.offset += 1;
      return result;
    }
    for (;;) {
      this.space();
      const index = String(result.length);
      offsets.set(index, this.offset);
      result.push(this.item(result, index));
      this.space();
      const char = this.text[this.offset];
      if (char === undefined) {
        this.fail(this.unclosed('Array', start));
      }
      if (char === '}') {
        this.wrongClose('Array', ']', start);
      }
      if (char !== ',' && char !== ']') {
        this.unexpected('was expecting comma to separate Array entries');
      }
      this.offset += 1;
      if (char === ']') return result;
    }
  }

  private object(): Record<string, unknown> {
    // No prototype, so that a member called __proto__ is only a member.
    const result = Object.create(null) as Record<string, unknown>;
    const start = this.offset;
    const offsets = new Map<string, number>();
    this.offsets.set(result, offsets);
    this.offset += 1;
    this.space();
    if (this.text[this.offset] === '}') {
      this.offset += 1;
      return result;
    }
    for (;;) {
      this.space();
      const char = this.text[this.offset];
      if (char === undefined) {
        this.fail('Unexpected end-of-input within/between Object entries');
      }
      if (char !== '"') {
        this.unexpected('was expecting double-quote to start field name');
      }
      const key = this.string('field name');
      this.space();
      if (this.text[this.offset] !== ':') {
        this.unexpected('was expecting a colon to separate field name and value');
      }
      this.offset += 1;
      this.space();
      offsets.set(key, this.offset);
      // Jackson looks at the first token before it turns to the member.
      const outermost = this.depth === 1 && '"{['.includes(this.text[this.offset] ?? ' ');
      if (outermost) this.member = key;
      result[key] = this.item(result, key);
      if (outermost) this.member = null;
      this.space();
      const next = this.text[this.offset];
      if (next === undefined) {
        this.fail(this.unclosed('Object', start));
      }
      if (next === ']') {
        this.wrongClose('Object', '}', start);
      }
      if (next !== ',' && next !== '}') {
        this.unexpected('was expecting comma to separate Object entries');
      }
      this.offset += 1;
      if (next === '}') return result;
    }
  }
}

export interface ParsedJson {
  value: unknown;
  source: JsonSource;
  offsets: WeakMap<object, Map<string, number>>;
}

export function parseBody(text: string): ParsedJson {
  const source = new JsonSource(text);
  const parser = new Parser(text, source);
  return { value: parser.parse(), source, offsets: parser.offsets };
}

export function parseJson(text: string): unknown {
  return parseBody(text).value;
}
