// Evaluates Java constant expressions with Java semantics: int/long
// overflow, integer division, numeric promotion, string concatenation with
// Java's number-to-string rules, casts, and a small set of pure library
// methods that Traccar's tests call inside expectations.

import type { Expr } from "./parser";

export type JType = "string" | "char" | "byte" | "short" | "int" | "long" | "float" | "double" | "boolean" | "null";

export interface JValue {
  t: JType;
  /** string for string/char, number for byte..int/float/double, bigint for long, boolean, null */
  v: string | number | bigint | boolean | null;
}

export class Unevaluable extends Error {}

export interface EvalScope {
  /** Resolve a simple or qualified name ("KEY_POWER", "Position.KEY_POWER", "time"). */
  resolve(name: string): JValue | undefined;
}

const INTEGRAL: JType[] = ["byte", "short", "char", "int", "long"];
const NUMERIC: JType[] = [...INTEGRAL, "float", "double"];

export function isNumeric(v: JValue): boolean {
  return NUMERIC.includes(v.t);
}

function toInt32(n: number): number { return n | 0; }
function toLong(n: bigint): bigint { return BigInt.asIntN(64, n); }

/** Parse a Java numeric literal. */
export function parseNumberLiteral(raw: string, lit: "int" | "long" | "float" | "double", negated = false): JValue {
  let s = raw.replace(/_/g, "");
  if (lit === "long" || lit === "int") {
    if (lit === "long") s = s.slice(0, -1);
    let big: bigint;
    let decimal = false;
    if (/^0[xX]/.test(s)) big = BigInt(s);
    else if (/^0[bB]/.test(s)) big = BigInt(s);
    else if (/^0[0-7]+$/.test(s)) big = BigInt("0o" + s.slice(1));
    else { big = BigInt(s); decimal = true; }
    if (negated) big = -big;
    if (lit === "int") {
      if (decimal) {
        if (big > 2147483647n || big < -2147483648n) throw new Unevaluable(`int literal out of range: ${raw}`);
      } else if (big > 0xffffffffn || big < -0xffffffffn) {
        throw new Unevaluable(`int literal out of range: ${raw}`);
      }
      return { t: "int", v: Number(BigInt.asIntN(32, big)) };
    }
    return { t: "long", v: toLong(big) };
  }
  if (/[fFdD]$/.test(s) && !/^0[xX]/.test(s)) s = s.slice(0, -1);
  let n: number;
  if (/^0[xX]/.test(s)) {
    // hex float: 0x1.8p1
    const m = s.match(/^0[xX]([0-9a-fA-F]*)\.?([0-9a-fA-F]*)[pP]([+-]?\d+)[fFdD]?$/);
    if (!m) throw new Unevaluable(`bad hex float ${raw}`);
    const mant = parseInt((m[1] || "0") + (m[2] || ""), 16) / Math.pow(16, (m[2] || "").length);
    n = mant * Math.pow(2, parseInt(m[3], 10));
  } else {
    n = parseFloat(s);
  }
  if (negated) n = -n;
  if (lit === "float") return { t: "float", v: Math.fround(n) };
  return { t: "double", v: n };
}

function shortestFloatDigits(f: number): string {
  for (let p = 1; p <= 9; p++) {
    const s = f.toPrecision(p);
    if (Math.fround(parseFloat(s)) === f) return s;
  }
  return f.toPrecision(9);
}

/** Java's Double.toString / Float.toString (JDK 19+ shortest-repr rules). */
export function javaFloatingToString(n: number, isFloat: boolean): string {
  if (Number.isNaN(n)) return "NaN";
  if (n === Infinity) return "Infinity";
  if (n === -Infinity) return "-Infinity";
  if (n === 0) return Object.is(n, -0) ? "-0.0" : "0.0";
  const abs = Math.abs(n);
  // Shortest decimal digits that round-trip at the value's own precision.
  const shortest = isFloat ? parseFloat(shortestFloatDigits(abs)) : abs;
  const [mant, ex] = shortest.toExponential().split("e");
  const digits = mant.replace(".", "");
  const exp = parseInt(ex, 10);
  const sign = n < 0 ? "-" : "";
  if (abs >= 1e-3 && abs < 1e7) {
    let s: string;
    if (exp >= 0) {
      const intPart = digits.slice(0, exp + 1).padEnd(exp + 1, "0");
      const frac = digits.slice(exp + 1) || "0";
      s = intPart + "." + frac;
    } else {
      s = "0." + "0".repeat(-exp - 1) + digits;
    }
    return sign + s;
  }
  return sign + digits[0] + "." + (digits.slice(1) || "0") + "E" + exp;
}

export function javaToString(v: JValue): string {
  switch (v.t) {
    case "string": case "char": return v.v as string;
    case "null": return "null";
    case "boolean": return String(v.v);
    case "long": return (v.v as bigint).toString();
    case "float": return javaFloatingToString(v.v as number, true);
    case "double": return javaFloatingToString(v.v as number, false);
    default: return String(v.v);
  }
}

function numberOf(v: JValue): number {
  if (v.t === "char") return (v.v as string).charCodeAt(0);
  if (v.t === "long") return Number(v.v as bigint);
  return v.v as number;
}

function bigOf(v: JValue): bigint {
  if (v.t === "long") return v.v as bigint;
  if (v.t === "char") return BigInt((v.v as string).charCodeAt(0));
  const n = v.v as number;
  if (!Number.isInteger(n)) return BigInt(Math.trunc(n));
  return BigInt(n);
}

function promote(a: JValue, b: JValue): JType {
  if (!isNumeric(a) || !isNumeric(b)) throw new Unevaluable(`non-numeric operands ${a.t}, ${b.t}`);
  if (a.t === "double" || b.t === "double") return "double";
  if (a.t === "float" || b.t === "float") return "float";
  if (a.t === "long" || b.t === "long") return "long";
  return "int";
}

/** Java narrowing/widening primitive conversion. */
export function castTo(type: string, v: JValue): JValue {
  switch (type) {
    case "String": case "Object": case "Integer": case "Long": case "Double": case "Float":
    case "Short": case "Byte": case "Boolean": case "Character": case "Number": {
      // Reference casts don't change values; boxing casts must match the primitive type.
      const boxed: Record<string, JType> = { Integer: "int", Long: "long", Double: "double", Float: "float", Short: "short", Byte: "byte", Boolean: "boolean", Character: "char" };
      if (boxed[type] && v.t !== boxed[type] && v.t !== "null") throw new Unevaluable(`cannot cast ${v.t} to ${type}`);
      return v;
    }
  }
  if (!isNumeric(v)) throw new Unevaluable(`cannot cast ${v.t} to ${type}`);
  const isFloating = v.t === "float" || v.t === "double";
  const asIntegral = (bits: number): bigint => {
    if (isFloating) {
      const n = v.v as number;
      if (Number.isNaN(n)) return 0n;
      // Java saturates float->int/long conversions
      const big = BigInt(Math.trunc(Math.max(Math.min(n, 9.2e18), -9.2e18)));
      if (bits === 64) return big;
      const max = (1n << 31n) - 1n;
      return big > max ? max : big < -max - 1n ? -max - 1n : big;
    }
    return bigOf(v);
  };
  switch (type) {
    case "byte": return { t: "byte", v: Number(BigInt.asIntN(8, asIntegral(32))) };
    case "short": return { t: "short", v: Number(BigInt.asIntN(16, asIntegral(32))) };
    case "char": return { t: "char", v: String.fromCharCode(Number(BigInt.asUintN(16, asIntegral(32)))) };
    case "int": return { t: "int", v: Number(BigInt.asIntN(32, asIntegral(32))) };
    case "long": return { t: "long", v: toLong(asIntegral(64)) };
    case "float": return { t: "float", v: Math.fround(numberOf(v)) };
    case "double": return { t: "double", v: numberOf(v) };
  }
  throw new Unevaluable(`unsupported cast to ${type}`);
}

function arith(op: string, a: JValue, b: JValue): JValue {
  const t = promote(a, b);
  if (t === "double" || t === "float") {
    const x = numberOf(a), y = numberOf(b);
    let r: number;
    switch (op) {
      case "+": r = x + y; break;
      case "-": r = x - y; break;
      case "*": r = x * y; break;
      case "/": r = x / y; break;
      case "%": r = x % y; break;
      default: throw new Unevaluable(`bad floating op ${op}`);
    }
    return t === "float" ? { t, v: Math.fround(r) } : { t, v: r };
  }
  const x = bigOf(a), y = bigOf(b);
  let r: bigint;
  switch (op) {
    case "+": r = x + y; break;
    case "-": r = x - y; break;
    case "*": r = x * y; break;
    case "/": if (y === 0n) throw new Unevaluable("division by zero"); r = x / y; break;
    case "%": if (y === 0n) throw new Unevaluable("division by zero"); r = x % y; break;
    case "&": r = x & y; break;
    case "|": r = x | y; break;
    case "^": r = x ^ y; break;
    default: throw new Unevaluable(`bad integral op ${op}`);
  }
  return t === "long" ? { t, v: toLong(r) } : { t, v: Number(BigInt.asIntN(32, r)) };
}

function shift(op: string, a: JValue, b: JValue): JValue {
  if (!INTEGRAL.includes(a.t) || !INTEGRAL.includes(b.t)) throw new Unevaluable("bad shift operands");
  const isLong = a.t === "long";
  const bits = isLong ? 64n : 32n;
  const count = BigInt.asUintN(64, bigOf(b)) & (bits - 1n);
  let x = bigOf(a);
  let r: bigint;
  if (op === "<<") r = x << count;
  else if (op === ">>") r = x >> count;
  else { x = BigInt.asUintN(Number(bits), x); r = x >> count; }
  return isLong ? { t: "long", v: toLong(r) } : { t: "int", v: Number(BigInt.asIntN(32, r)) };
}

function compare(op: string, a: JValue, b: JValue): JValue {
  let r: boolean;
  if (op === "==" || op === "!=") {
    let eq: boolean;
    if (isNumeric(a) && isNumeric(b)) eq = numberOf(a) === numberOf(b);
    else eq = a.t === b.t && a.v === b.v;
    r = op === "==" ? eq : !eq;
  } else {
    const x = numberOf(a), y = numberOf(b);
    r = op === "<" ? x < y : op === ">" ? x > y : op === "<=" ? x <= y : x >= y;
  }
  return { t: "boolean", v: r };
}

// Ratios copied from org.traccar.helper.UnitsConverter (v6.18.1).
const UNITS: Record<string, (x: number) => number> = {
  knotsFromKph: (x) => x * 0.539957,
  kphFromKnots: (x) => x / 0.539957,
  knotsFromMph: (x) => x * 0.868976,
  mphFromKnots: (x) => x / 0.868976,
  knotsFromMps: (x) => x * 1.94384,
  mpsFromKnots: (x) => x / 1.94384,
  knotsFromCps: (x) => x * 0.0194384449,
  feetFromMeters: (x) => x / 0.3048,
  metersFromFeet: (x) => x * 0.3048,
  milesFromMeters: (x) => x / 1609.34,
  metersFromMiles: (x) => x * 1609.34,
};

export function qualifiedName(e: Expr): string | null {
  if (e.k === "name") return e.name;
  if (e.k === "field") {
    const t = qualifiedName(e.target);
    return t === null ? null : t + "." + e.name;
  }
  return null;
}

export function evaluate(e: Expr, scope: EvalScope): JValue {
  switch (e.k) {
    case "lit":
      switch (e.lit) {
        case "string": return { t: "string", v: e.value! };
        case "char": return { t: "char", v: e.value! };
        case "boolean": return { t: "boolean", v: e.raw === "true" };
        case "null": return { t: "null", v: null };
        default: return parseNumberLiteral(e.raw, e.lit);
      }
    case "name": case "field": {
      const q = qualifiedName(e);
      if (q !== null) {
        const r = scope.resolve(q);
        if (r) return r;
        throw new Unevaluable(`unresolved name ${q}`);
      }
      throw new Unevaluable("unsupported field access");
    }
    case "unary": {
      if (e.op === "-" && e.operand.k === "lit" && (e.operand.lit === "int" || e.operand.lit === "long")) {
        // allows -2147483648 / Long.MIN_VALUE literals
        return parseNumberLiteral(e.operand.raw, e.operand.lit, true);
      }
      const v = evaluate(e.operand, scope);
      switch (e.op) {
        case "-": {
          if (v.t === "double" || v.t === "float") return { t: v.t, v: -(v.v as number) };
          return arith("-", v.t === "long" ? { t: "long", v: 0n } : { t: "int", v: 0 }, v);
        }
        case "+": if (!isNumeric(v)) throw new Unevaluable("unary + on non-number"); return v.t === "long" || v.t === "double" || v.t === "float" ? v : castTo("int", v);
        case "~": return arith("^", v, v.t === "long" ? { t: "long", v: -1n } : { t: "int", v: -1 });
        case "!": if (v.t !== "boolean") throw new Unevaluable("! on non-boolean"); return { t: "boolean", v: !v.v };
      }
      throw new Unevaluable(`unary ${e.op}`);
    }
    case "binary": {
      if (e.op === "&&" || e.op === "||") {
        const a = evaluate(e.left, scope);
        if (a.t !== "boolean") throw new Unevaluable("logical op on non-boolean");
        if (e.op === "&&" && !a.v) return a;
        if (e.op === "||" && a.v) return a;
        return evaluate(e.right, scope);
      }
      const a = evaluate(e.left, scope);
      const b = evaluate(e.right, scope);
      if (e.op === "+" && (a.t === "string" || b.t === "string")) {
        return { t: "string", v: javaToString(a) + javaToString(b) };
      }
      if (["<<", ">>", ">>>"].includes(e.op)) return shift(e.op, a, b);
      if (["==", "!=", "<", ">", "<=", ">="].includes(e.op)) return compare(e.op, a, b);
      if ((e.op === "&" || e.op === "|" || e.op === "^") && a.t === "boolean" && b.t === "boolean") {
        const x = a.v as boolean, y = b.v as boolean;
        return { t: "boolean", v: e.op === "&" ? x && y : e.op === "|" ? x || y : x !== y };
      }
      return arith(e.op, a, b);
    }
    case "cast":
      return castTo(e.type, evaluate(e.expr, scope));
    case "cond": {
      const t = evaluate(e.test, scope);
      if (t.t !== "boolean") throw new Unevaluable("ternary on non-boolean");
      return evaluate(t.v ? e.then : e.else, scope);
    }
    case "call": {
      const target = e.target ? qualifiedName(e.target) : null;
      const args = () => e.args.map((a) => evaluate(a, scope));
      if (target === "UnitsConverter" && UNITS[e.name] && e.args.length === 1) {
        const [x] = args();
        return { t: "double", v: UNITS[e.name](numberOf(castTo("double", x))) };
      }
      if ((target === "Integer" || target === "Long" || target === "Short" || target === "Byte" || target === "Double" || target === "Float" || target === "Boolean") && e.name === "valueOf" && e.args.length === 1) {
        const [x] = args();
        const prim: Record<string, string> = { Integer: "int", Long: "long", Short: "short", Byte: "byte", Double: "double", Float: "float", Boolean: "boolean" };
        if (x.t === "string") {
          if (prim[target] === "boolean") return { t: "boolean", v: (x.v as string).toLowerCase() === "true" };
          return parseNumberLiteral((x.v as string) + (prim[target] === "long" ? "L" : ""), prim[target] as "int");
        }
        return castTo(prim[target], x);
      }
      if ((target === "Integer" && e.name === "parseInt") || (target === "Long" && e.name === "parseLong")) {
        const [x, radix] = args();
        const r = radix ? numberOf(radix) : 10;
        const big = BigInt.asIntN(64, BigInt(parseInt(x.v as string, r)));
        return target === "Integer" ? { t: "int", v: Number(BigInt.asIntN(32, big)) } : { t: "long", v: big };
      }
      if (e.target && e.name === "replace" && e.args.length === 2) {
        const s = evaluate(e.target, scope);
        const [a, b] = args();
        if (s.t === "string" && (a.t === "string" || a.t === "char") && (b.t === "string" || b.t === "char")) {
          return { t: "string", v: (s.v as string).split(a.v as string).join(b.v as string) };
        }
      }
      if (e.target && e.name === "repeat" && e.args.length === 1) {
        const s = evaluate(e.target, scope);
        const [n] = args();
        if (s.t === "string") return { t: "string", v: (s.v as string).repeat(numberOf(n)) };
      }
      if (e.target && (e.name === "toUpperCase" || e.name === "toLowerCase") && e.args.length === 0) {
        const s = evaluate(e.target, scope);
        if (s.t === "string") return { t: "string", v: e.name === "toUpperCase" ? (s.v as string).toUpperCase() : (s.v as string).toLowerCase() };
      }
      if (target === "String" && e.name === "valueOf" && e.args.length === 1) {
        return { t: "string", v: javaToString(args()[0]) };
      }
      throw new Unevaluable(`unsupported call ${target ?? "?"}.${e.name}`);
    }
    default:
      throw new Unevaluable(`unsupported expression ${e.k}`);
  }
}

/** JSON form of a value: { type, value }. Longs outside the safe range become decimal strings. */
export function toJson(v: JValue): { type: JType; value: string | number | boolean | null } {
  switch (v.t) {
    case "long": {
      const b = v.v as bigint;
      const safe = b <= BigInt(Number.MAX_SAFE_INTEGER) && b >= BigInt(Number.MIN_SAFE_INTEGER);
      return { type: "long", value: safe ? Number(b) : b.toString() };
    }
    case "float": case "double": {
      const n = v.v as number;
      if (!Number.isFinite(n)) return { type: v.t, value: String(n) };
      // Floats are written as the shortest decimal that round-trips the float.
      return { type: v.t, value: v.t === "float" ? parseFloat(shortestFloatDigits(n)) : n };
    }
    default:
      return { type: v.t, value: v.v as string | number | boolean | null };
  }
}
