/**
 * The part of Apache Velocity 2 that Traccar's templates use: references with properties and method
 * calls, `#set`, `#if`, `#elseif`, `#else`, texts with references inside, `==` and `*`.
 */

/** A Java double, which prints as `5.0` where an integer prints as `5`. */
export class Double {
  constructor(readonly value: number, private readonly text: (value: number) => string) {}

  toString(): string {
    return this.text(this.value);
  }

  times(factor: number): Double {
    return new Double(this.value * factor, this.text);
  }
}

export type Context = Record<string, unknown>;

type Step = { name: string; args: Expression[] | null };

type Expression =
  | { kind: 'reference'; name: string; steps: Step[]; source: string }
  | { kind: 'text'; value: string }
  | { kind: 'template'; nodes: Node[] }
  | { kind: 'number'; value: number }
  | { kind: 'equals' | 'product'; left: Expression; right: Expression };

type Node =
  | { kind: 'literal'; text: string }
  | { kind: 'print'; reference: Expression & { kind: 'reference' } }
  | { kind: 'set'; name: string; value: Expression }
  | { kind: 'if'; branches: { condition: Expression | null; nodes: Node[] }[] };

const IDENTIFIER = /[A-Za-z_]\w*/y;
const DIRECTIVE = /#(?:\{(set|if|elseif|else|end)\}|(set|if|elseif|else|end)\b)/y;
/** A line that holds only a directive disappears together with its line break. */
const DIRECTIVE_LINE = /^[ \t]*(#(?:else|end)|#(?:set|if|elseif)\(.*\))[ \t]*\r?\n/gm;

class Parser {
  private position = 0;

  constructor(private readonly source: string) {}

  private fail(message: string): never {
    throw new Error(`Template: ${message} at ${this.position}: ${this.source.slice(this.position, this.position + 30)}`);
  }

  private match(pattern: RegExp): RegExpExecArray | null {
    pattern.lastIndex = this.position;
    const match = pattern.exec(this.source);
    if (match) this.position += match[0].length;
    return match;
  }

  private take(text: string): boolean {
    if (!this.source.startsWith(text, this.position)) return false;
    this.position += text.length;
    return true;
  }

  private expect(text: string): void {
    if (!this.take(text)) this.fail(`expected ${text}`);
  }

  private space(): void {
    this.match(/\s*/y);
  }

  parse(): Node[] {
    const { nodes, end } = this.nodes();
    if (end !== null) this.fail(`unexpected #${end}`);
    return nodes;
  }

  /** Reads until the end or a directive that closes a branch. */
  private nodes(): { nodes: Node[]; end: string | null } {
    const nodes: Node[] = [];
    const literal = (text: string) => {
      const last = nodes.at(-1);
      if (last?.kind === 'literal') last.text += text;
      else nodes.push({ kind: 'literal', text });
    };
    while (this.position < this.source.length) {
      const directive = this.match(DIRECTIVE);
      if (directive) {
        const name = directive[1] ?? directive[2]!;
        if (name === 'else' || name === 'elseif' || name === 'end') {
          return { nodes, end: name };
        }
        nodes.push(name === 'set' ? this.set() : this.condition());
      } else if (this.source[this.position] === '$') {
        const reference = this.reference();
        if (reference) nodes.push({ kind: 'print', reference });
        else {
          literal('$');
          this.position += 1;
        }
      } else {
        literal(this.source[this.position]!);
        this.position += 1;
      }
    }
    return { nodes, end: null };
  }

  private set(): Node {
    this.expect('(');
    this.space();
    this.expect('$');
    const name = this.match(IDENTIFIER)?.[0] ?? this.fail('expected a name');
    this.space();
    this.expect('=');
    const value = this.expression();
    this.expect(')');
    return { kind: 'set', name, value };
  }

  private condition(): Node {
    const branches: { condition: Expression | null; nodes: Node[] }[] = [];
    let end: string | null = 'if';
    while (end !== 'end') {
      if (end === null) this.fail('missing #end');
      let condition: Expression | null = null;
      if (end !== 'else') {
        this.expect('(');
        condition = this.expression();
        this.expect(')');
      }
      const branch = this.nodes();
      branches.push({ condition, nodes: branch.nodes });
      ({ end } = branch);
    }
    return { kind: 'if', branches };
  }

  private expression(): Expression {
    this.space();
    const left = this.operand();
    this.space();
    if (this.take('==')) return { kind: 'equals', left, right: this.expression() };
    if (this.take('*')) return { kind: 'product', left, right: this.expression() };
    return left;
  }

  private operand(): Expression {
    const char = this.source[this.position];
    if (char === '$') return this.reference() ?? this.fail('expected a reference');
    if (char === "'" || char === '"') return this.text(char);
    const number = this.match(/\d+(?:\.\d+)?/y);
    if (number) return { kind: 'number', value: Number(number[0]) };
    return this.fail('expected a value');
  }

  private text(quote: string): Expression {
    const end = this.source.indexOf(quote, this.position + 1);
    if (end < 0) this.fail('text without an end');
    const value = this.source.slice(this.position + 1, end);
    this.position = end + 1;
    return quote === '"' && /[$#]/.test(value) ? { kind: 'template', nodes: new Parser(value).parse() } : { kind: 'text', value };
  }

  /** Null when a dollar sign is just a dollar sign. */
  private reference(): (Expression & { kind: 'reference' }) | null {
    const start = this.position;
    this.expect('$');
    const braces = this.take('{');
    const name = this.match(IDENTIFIER)?.[0];
    if (!name) {
      this.position = start;
      return null;
    }
    const steps: Step[] = [];
    while (this.match(/\.(?=[A-Za-z_])/y)) {
      const step: Step = { name: this.match(IDENTIFIER)![0], args: null };
      if (this.take('(')) {
        step.args = [];
        this.space();
        while (!this.take(')')) {
          step.args.push(this.expression());
          this.take(',');
          this.space();
        }
      }
      steps.push(step);
    }
    if (braces) this.expect('}');
    return { kind: 'reference', name, steps, source: this.source.slice(start, this.position) };
  }
}

function resolve(reference: Expression & { kind: 'reference' }, context: Context): unknown {
  let value = context[reference.name];
  for (const { name, args } of reference.steps) {
    if (value == null) return null;
    const member = (value as Record<string, unknown>)[name];
    if (args) {
      if (typeof member !== 'function') return null;
      value = member.apply(value, args.map((argument) => evaluate(argument, context)));
    } else {
      value = typeof member === 'function' ? null : member;
    }
  }
  return value ?? null;
}

function evaluate(expression: Expression, context: Context): unknown {
  switch (expression.kind) {
    case 'reference': return resolve(expression, context);
    case 'text':
    case 'number': return expression.value;
    case 'template': return renderNodes(expression.nodes, context);
    case 'equals': return evaluate(expression.left, context) === evaluate(expression.right, context);
    case 'product': {
      const [left, right] = [evaluate(expression.left, context), evaluate(expression.right, context)];
      return left instanceof Double && typeof right === 'number' ? left.times(right) : null;
    }
  }
}

function isTrue(value: unknown): boolean {
  return value instanceof Double ? value.value !== 0 : Boolean(value);
}

function renderNodes(nodes: readonly Node[], context: Context): string {
  let output = '';
  for (const node of nodes) {
    switch (node.kind) {
      case 'literal':
        output += node.text;
        break;
      case 'print':
        // What cannot be resolved is printed as it is written.
        output += String(resolve(node.reference, context) ?? node.reference.source);
        break;
      case 'set':
        context[node.name] = evaluate(node.value, context);
        break;
      case 'if': {
        const branch = node.branches.find(({ condition }) => !condition || isTrue(evaluate(condition, context)));
        if (branch) output += renderNodes(branch.nodes, context);
      }
    }
  }
  return output;
}

const parsed = new Map<string, Node[]>();

/** Renders a template. `#set` leaves its values in the context. */
export function render(source: string, context: Context): string {
  let nodes = parsed.get(source);
  if (!nodes) {
    nodes = new Parser(source.replace(DIRECTIVE_LINE, '$1')).parse();
    parsed.set(source, nodes);
  }
  return renderNodes(nodes, context);
}
