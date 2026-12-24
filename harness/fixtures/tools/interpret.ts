// Walks the statements of Traccar test methods and turns each
// verifyDecode / verifyEncode call into a structured fixture case, tracking
// decoder/channel/command variables, decoder settings and stateful sessions.
// Anything we can't model is recorded verbatim under `unparsed`.

import { type JValue, Unevaluable, evaluate, qualifiedName, toJson } from "./evaluate";
import type { ClassDecl, Expr, FieldDecl, MethodDecl, Stmt } from "./parser";
import type { ConstantTable } from "./constants";

// ---------------------------------------------------------------- output types

export type JsonValue = ReturnType<typeof toJson>;
export interface RawArg { raw: string }
export interface MockArg { mock: string }
/**
 * A java.util.Date built from a local date-time in the JVM's default zone,
 * e.g. Date.from(LocalDateTime.of(LocalDate.now(), LocalTime.of(1, 2, 3)).atZone(ZoneOffset.systemDefault()).toInstant()).
 * date is "YYYY-MM-DD" or "today".
 */
export interface LocalDateArg { localDateTime: { date: string; time: string; zone: "systemDefault" } }
/** A static enum/object constant from the JDK or Netty, e.g. ByteOrder.LITTLE_ENDIAN. */
export interface ConstantArg { constant: string }
export type ArgJson = JsonValue | RawArg | MockArg | LocalDateArg | ConstantArg;

/** A Mockito stub: when(<target>.<method>(<args>)).thenReturn(<returns>). */
export interface Stub {
  target: string;
  method: string;
  args: (ArgJson | { matcher: string })[];
  returns: ArgJson;
}

export interface Unparsed { what: string; raw: string; line: number; reason?: string }

export type Input =
  | { type: "binary"; hex: string; parts?: Input[] }
  | { type: "text"; text: string }
  | { type: "buffer"; text: string; hex: string }
  | { type: "http"; method: string; url: string; headers: [string, string][]; body: Input | null }
  | { type: "httpResponse"; status: number; body: Input | null }
  | { type: "mqtt"; message: string; fields: Record<string, unknown> }
  | { type: "command"; command: CommandJson }
  | { type: "unparsed"; raw: string };

export interface CommandJson {
  deviceId?: JsonValue;
  type?: JsonValue;
  attributes: { key: string; keyRef?: string; value: JsonValue }[];
  other?: { method: string; args: ArgJson[] }[];
}

export interface AttributeCheck { key: string; keyRef?: string; value: JsonValue["value"]; type: JsonValue["type"] }

export interface CellCheck { mcc?: number; mnc?: number; lac?: number; cid?: number; signal?: number }
export interface WifiCheck { mac?: string; signal?: number }
export interface NetworkCheck { mode: "match" | "equals"; cells: CellCheck[]; wifi: WifiCheck[] }

export interface PositionCheck {
  checks: "all" | "attributes" | "none";
  location?: { fixTime: string; fixTimeMs: number; valid: boolean; latitude: number; longitude: number };
  deviceTime?: { time: string; timeMs: number };
  outdated?: boolean;
  speed?: number;
  course?: number;
  altitude?: number;
  accuracy?: number;
  attributes?: AttributeCheck[];
  network?: NetworkCheck;
}

export interface HandlerJson {
  class: string;
  args: ArgJson[];
  injected: boolean;
  mock?: boolean;
}

export interface FixtureCase {
  index?: number;
  kind: "decoder" | "frame" | "encoder" | "frameEncoder";
  verify: "null" | "position" | "positions" | "frame" | "encode" | "frameEncode";
  test: { class: string; method: string; disabled?: boolean; assumptions?: string[] };
  handler: HandlerJson & { session: string; step: number };
  pipeline?: HandlerJson[];
  /** Setter calls on the handler(s) so far, in call order; `handler` names the pipeline handler called. */
  config?: { method: string; args: ArgJson[]; handler?: string }[];
  stubs?: Stub[];
  input: Input;
  expect: {
    count: number;
    positions?: PositionCheck[];
    frames?: Input[];
    messages?: Input[];
  };
  unparsed?: Unparsed[];
  source: { file: string; line: number };
}

export interface MethodReport {
  class: string;
  method: string;
  cases: number;
  disabled: boolean;
  skipped?: string;
  statements: Unparsed[];
}

// ---------------------------------------------------------------- runtime values

interface ConfigCall { method: string; args: ArgJson[]; seq: number }

interface Handler {
  cls: string;
  args: ArgJson[];
  injected: boolean;
  mock: boolean;
  session: string;
  steps: number;
  config: ConfigCall[];
  notes: Unparsed[];
}

interface Channel { handlers: Handler[]; session: string; steps: number; notes: Unparsed[] }
interface CommandObj { json: CommandJson; unparsed: Unparsed[] }

type Val =
  | { kind: "const"; v: JValue }
  | { kind: "handler"; h: Handler }
  | { kind: "channel"; c: Channel }
  | { kind: "command"; cmd: CommandObj }
  | { kind: "input"; input: Input; unparsed: Unparsed[] }
  | { kind: "checks"; mode: PositionCheck["checks"] }
  | { kind: "expect"; e: PositionCheck; unparsed: Unparsed[] }
  | { kind: "expectArray"; items: Extract<Val, { kind: "expect" }>[] }
  | { kind: "deviceRef" }
  | { kind: "cacheManager" }
  | { kind: "localDate"; arg: LocalDateArg }
  | { kind: "network"; n: NetworkCheck; unparsed: Unparsed[] }
  | { kind: "cell"; c: CellCheck; unparsed: Unparsed[] }
  | { kind: "wifi"; w: WifiCheck; unparsed: Unparsed[] }
  | { kind: "headers"; headers: [string, string][] }
  | { kind: "mqttBuilder"; message: string; fields: Record<string, unknown>; unparsed: Unparsed[] }
  | { kind: "mock"; cls: string }
  | { kind: "classRef"; cls: string }
  | { kind: "unknown"; raw: string; reason: string };

const clone = <T>(x: T): T => structuredClone(x);

function isHandlerClass(cls: string): boolean {
  return /(Decoder|Encoder|Handler)$/.test(cls);
}

function latin1Hex(s: string): string {
  // Unpooled.copiedBuffer(CharSequence, ISO_8859_1): unmappable code points become '?'
  let out = "";
  for (const ch of s) {
    const cp = ch.codePointAt(0)!;
    out += (cp <= 0xff ? cp : 0x3f).toString(16).padStart(2, "0");
  }
  return out;
}

function inputHex(i: Input): string | null {
  if (i.type === "binary" || i.type === "buffer") return i.hex;
  return null;
}

// ---------------------------------------------------------------- interpreter

export class TestInterpreter {
  private env = new Map<string, Val | undefined>();
  private sessionCounter = 0;
  private notes: Unparsed[] = [];
  private assumptions: string[] = [];
  private stubs: Stub[] = [];
  private configSeq = 0;
  readonly cases: FixtureCase[] = [];
  readonly statements: Unparsed[] = [];

  constructor(
    private readonly source: string,
    private readonly file: string,
    private readonly cls: ClassDecl,
    private readonly method: MethodDecl,
    private readonly constants: ConstantTable,
    private readonly disabled: boolean,
  ) {}

  private raw(n: { start: number; end: number }): string {
    return this.source.slice(n.start, n.end);
  }

  private unparsed(what: string, n: Expr | Stmt, reason?: string): Unparsed {
    const u: Unparsed = { what, raw: this.raw(n), line: n.line };
    if (reason) u.reason = reason;
    return u;
  }

  private newSession(): string {
    this.sessionCounter++;
    return `${this.cls.name}.${this.method.name}#${this.sessionCounter}`;
  }

  // --- name resolution for constant evaluation
  private resolveConst(name: string): JValue | undefined {
    const local = this.env.get(name);
    if (local && local.kind === "const") return local.v;
    if (!name.includes(".")) {
      const field = this.classField(name);
      if (field && field.kind === "const") return field.v;
      return undefined;
    }
    const enumLike = name.match(/^(HttpMethod|MqttQoS|HttpVersion|ByteOrder|Checks)\.([A-Z_0-9]+)$/);
    if (enumLike) return { t: "string", v: enumLike[2] };
    return this.constants.get(name) ?? this.constants.get(name.split(".").slice(-2).join("."));
  }

  private fieldCache = new Map<string, Val | undefined>();
  private classField(name: string): Val | undefined {
    if (this.fieldCache.has(name)) return this.fieldCache.get(name);
    const f = this.cls.members.find((m): m is FieldDecl => m.kind === "field" && m.name === name);
    let v: Val | undefined;
    if (f && f.init) {
      this.fieldCache.set(name, undefined); // cycle guard
      v = this.evalVal(f.init);
    }
    this.fieldCache.set(name, v);
    return v;
  }

  private constOf(e: Expr): JValue {
    return evaluate(e, { resolve: (n) => this.resolveConst(n) });
  }

  private tryConst(e: Expr): JValue | null {
    try {
      return this.constOf(e);
    } catch (err) {
      if (err instanceof Unevaluable) return null;
      throw err;
    }
  }

  private argJson(e: Expr): ArgJson {
    const q = qualifiedName(e);
    if (q && /^(ByteOrder|HttpMethod|HttpVersion|MqttQoS|StandardCharsets|TimeUnit)\.[A-Z_0-9]+$/.test(q)) return { constant: q };
    const v = this.tryConst(e);
    if (v) return toJson(v);
    const val = this.evalVal(e);
    if (val.kind === "localDate") return val.arg;
    if (val.kind === "mock") return { mock: val.cls };
    return { raw: this.raw(e) };
  }

  private constString(e: Expr): string | null {
    const v = this.tryConst(e);
    if (!v) return null;
    if (v.t === "string" || v.t === "char") return v.v as string;
    return null;
  }

  // --- generic expression evaluation to runtime values
  evalVal(e: Expr): Val {
    switch (e.k) {
      case "name": {
        if (this.env.has(e.name)) {
          const v = this.env.get(e.name);
          if (v === undefined) return { kind: "unknown", raw: e.name, reason: "variable used before assignment" };
          return v;
        }
        const field = this.classField(e.name);
        if (field) return field;
        break;
      }
      case "field": {
        const q = qualifiedName(e);
        const m = q?.match(/^Checks\.(ALL|ATTRIBUTES|NONE)$/);
        if (m) return { kind: "checks", mode: m[1].toLowerCase() as PositionCheck["checks"] };
        break;
      }
      case "classLit":
        return { kind: "classRef", cls: e.type };
      case "index": {
        const arr = this.evalVal(e.target);
        const i = this.tryConst(e.index);
        if (arr.kind === "expectArray" && i && i.t === "int" && arr.items[i.v as number]) return arr.items[i.v as number];
        break;
      }
      case "cast": {
        const inner = this.evalVal(e.expr);
        if (inner.kind !== "const" && inner.kind !== "unknown") return inner;
        break;
      }
      case "new":
        return this.evalNew(e);
      case "call": {
        const d = this.localDate(e);
        if (d) return d;
        const r = this.evalCall(e);
        if (r) return r;
        break;
      }
    }
    const c = this.tryConst(e);
    if (c) return { kind: "const", v: c };
    return { kind: "unknown", raw: this.raw(e), reason: `cannot evaluate ${e.k}` };
  }

  private localDate(e: Expr): Val | null {
    const compact = this.raw(e).replace(/\s+/g, "");
    const m = compact.match(/^Date\.from\(LocalDateTime\.of\(LocalDate\.(?:now\(\)|of\((\d+),(\d+),(\d+)\)),LocalTime\.of\((\d+),(\d+)(?:,(\d+))?\)\)\.atZone\((?:ZoneOffset|ZoneId)\.systemDefault\(\)\)\.toInstant\(\)\)$/);
    if (!m) return null;
    const pad = (x: string | undefined, n = 2) => (x ?? "0").padStart(n, "0");
    const date = m[1] ? `${pad(m[1], 4)}-${pad(m[2])}-${pad(m[3])}` : "today";
    return { kind: "localDate", arg: { localDateTime: { date, time: `${pad(m[4])}:${pad(m[5])}:${pad(m[6])}`, zone: "systemDefault" } } };
  }

  private evalNew(e: Extract<Expr, { k: "new" }>): Val {
    const type = e.type.replace(/<.*>$/, "");
    if (e.hasBody) return { kind: "unknown", raw: this.raw(e), reason: "anonymous class" };
    if (type === "Command") {
      if (e.args.length) return { kind: "unknown", raw: this.raw(e), reason: "Command constructor arguments" };
      return { kind: "command", cmd: { json: { attributes: [] }, unparsed: [] } };
    }
    if (type === "ReadOnlyHttpHeaders" || type === "DefaultHttpHeaders") {
      const args = type === "ReadOnlyHttpHeaders" ? e.args.slice(1) : e.args.length ? null : [];
      if (args === null) return { kind: "unknown", raw: this.raw(e), reason: "headers constructor" };
      const strs = args.map((a) => this.constString(a));
      if (strs.some((s) => s === null) || strs.length % 2) return { kind: "unknown", raw: this.raw(e), reason: "headers" };
      const headers: [string, string][] = [];
      for (let i = 0; i < strs.length; i += 2) headers.push([strs[i]!, strs[i + 1]!]);
      return { kind: "headers", headers };
    }
    if (type === "Network") {
      const n: NetworkCheck = { mode: "equals", cells: [], wifi: [] };
      const unparsed: Unparsed[] = [];
      for (const a of e.args) {
        const v = this.evalVal(a);
        if (v.kind === "cell") { n.cells.push(v.c); unparsed.push(...v.unparsed); }
        else if (v.kind === "wifi") { n.wifi.push(v.w); unparsed.push(...v.unparsed); }
        else unparsed.push(this.unparsed("network", a, "unsupported Network constructor argument"));
      }
      return { kind: "network", n, unparsed };
    }
    if (isHandlerClass(type)) {
      const h: Handler = {
        cls: type, args: e.args.map((a) => this.argJson(a)), injected: false, mock: false,
        session: this.newSession(), steps: 0, config: [], notes: [],
      };
      e.args.forEach((a, i) => {
        if ("raw" in h.args[i]) h.notes.push(this.unparsed("handler", a, `non-constant constructor argument of ${type}`));
      });
      return { kind: "handler", h };
    }
    return { kind: "unknown", raw: this.raw(e), reason: `new ${type}` };
  }

  private stringArgs(args: Expr[]): { s: string; unparsed: Unparsed[] } | null {
    let s = "";
    for (const a of args) {
      const v = this.constString(a);
      if (v === null) return null;
      s += v;
    }
    return { s, unparsed: [] };
  }

  private toInput(v: Val, e: Expr): { input: Input; unparsed: Unparsed[] } {
    if (v.kind === "input") return { input: v.input, unparsed: v.unparsed };
    if (v.kind === "const" && v.v.t === "string") return { input: { type: "text", text: v.v.v as string }, unparsed: [] };
    if (v.kind === "mqttBuilder") {
      return { input: { type: "mqtt", message: v.message, fields: v.fields }, unparsed: v.unparsed };
    }
    if (v.kind === "command") {
      const j = v.cmd.json;
      const command: CommandJson = {} as CommandJson;
      if (j.deviceId) command.deviceId = j.deviceId;
      if (j.type) command.type = j.type;
      command.attributes = j.attributes;
      if (j.other) command.other = j.other;
      return { input: { type: "command", command: clone(command) }, unparsed: clone(v.cmd.unparsed) };
    }
    return { input: { type: "unparsed", raw: this.raw(e) }, unparsed: [this.unparsed("input", e, v.kind === "unknown" ? v.reason : `unsupported input ${v.kind}`)] };
  }

  private evalCall(e: Extract<Expr, { k: "call" }>): Val | null {
    const name = e.name;
    if (e.target === null) {
      switch (name) {
        case "inject": {
          if (e.args.length !== 1) return null;
          const v = this.evalVal(e.args[0]);
          if (v.kind === "handler") v.h.injected = true;
          return v;
        }
        case "channel": {
          const handlers: Handler[] = [];
          const notes: Unparsed[] = [];
          for (const a of e.args) {
            const v = this.evalVal(a);
            if (v.kind === "handler") handlers.push(v.h);
            else if (v.kind === "mock") handlers.push({ cls: v.cls, args: [], injected: false, mock: true, session: "", steps: 0, config: [], notes: [] });
            else notes.push(this.unparsed("pipeline", a, "unsupported channel handler"));
          }
          return { kind: "channel", c: { handlers, session: this.newSession(), steps: 0, notes } };
        }
        case "binary": {
          const r = this.stringArgs(e.args);
          if (!r) return { kind: "unknown", raw: this.raw(e), reason: "binary() argument not a constant string" };
          const hex = r.s;
          if (hex.length % 2 !== 0 || !/^[0-9a-fA-F]*$/.test(hex)) {
            return { kind: "input", input: { type: "binary", hex: hex.toLowerCase() }, unparsed: [this.unparsed("input", e, "invalid hex (DataConverter.parseHex would throw)")] };
          }
          return { kind: "input", input: { type: "binary", hex: hex.toLowerCase() }, unparsed: [] };
        }
        case "text": {
          const r = this.stringArgs(e.args);
          if (!r) return { kind: "unknown", raw: this.raw(e), reason: "text() argument not a constant string" };
          return { kind: "const", v: { t: "string", v: r.s } };
        }
        case "buffer": {
          const r = this.stringArgs(e.args);
          if (!r) return { kind: "unknown", raw: this.raw(e), reason: "buffer() argument not a constant string" };
          return { kind: "input", input: { type: "buffer", text: r.s, hex: latin1Hex(r.s) }, unparsed: [] };
        }
        case "concatenateBuffers": {
          const parts: Input[] = [];
          const unparsed: Unparsed[] = [];
          let hex = "";
          for (const a of e.args) {
            const { input, unparsed: u } = this.toInput(this.evalVal(a), a);
            parts.push(input);
            unparsed.push(...u);
            const h = inputHex(input);
            if (h === null) unparsed.push(this.unparsed("input", a, "concatenateBuffers part is not a buffer"));
            else hex += h;
          }
          return { kind: "input", input: { type: "binary", hex, parts }, unparsed };
        }
        case "request": {
          // request(url) | request(method, url) | request(method, url, data) | request(method, url, headers[, data])
          const unparsed: Unparsed[] = [];
          let method = "GET";
          let urlExpr: Expr;
          let rest: Expr[];
          if (e.args.length === 1) { urlExpr = e.args[0]; rest = []; }
          else {
            const m = this.constString(e.args[0]);
            if (m === null) unparsed.push(this.unparsed("input", e.args[0], "HTTP method"));
            else method = m;
            urlExpr = e.args[1];
            rest = e.args.slice(2);
          }
          const url = this.constString(urlExpr);
          if (url === null) unparsed.push(this.unparsed("input", urlExpr, "HTTP url"));
          let headers: [string, string][] = [];
          let body: Input | null = null;
          for (const a of rest) {
            const v = this.evalVal(a);
            if (v.kind === "headers") headers = v.headers;
            else {
              const r = this.toInput(v, a);
              body = r.input;
              unparsed.push(...r.unparsed);
            }
          }
          return { kind: "input", input: { type: "http", method, url: url ?? "", headers, body }, unparsed };
        }
        case "response": {
          if (e.args.length !== 1) return null;
          const r = this.toInput(this.evalVal(e.args[0]), e.args[0]);
          return { kind: "input", input: { type: "httpResponse", status: 200, body: r.input }, unparsed: r.unparsed };
        }
        case "position": {
          if (e.args.length > 1) return { kind: "unknown", raw: this.raw(e), reason: "position() takes at most one argument" };
          let mode: PositionCheck["checks"] = "all";
          if (e.args.length === 1) {
            const v = this.evalVal(e.args[0]);
            if (v.kind !== "checks") return { kind: "unknown", raw: this.raw(e), reason: "position() mode" };
            mode = v.mode;
          }
          return { kind: "expect", e: { checks: mode }, unparsed: [] };
        }
        case "positions": {
          if (e.args.length < 1 || e.args.length > 2) return { kind: "unknown", raw: this.raw(e), reason: "positions() arity" };
          const count = this.tryConst(e.args[0]);
          if (!count || count.t !== "int") return { kind: "unknown", raw: this.raw(e), reason: "positions() count" };
          let mode: PositionCheck["checks"] = "all";
          if (e.args.length === 2) {
            const v = this.evalVal(e.args[1]);
            if (v.kind !== "checks") return { kind: "unknown", raw: this.raw(e), reason: "positions() mode" };
            mode = v.mode;
          }
          return { kind: "expectArray", items: Array.from({ length: count.v as number }, () => ({ kind: "expect" as const, e: { checks: mode }, unparsed: [] as Unparsed[] })) };
        }
        case "network":
          if (e.args.length) return null;
          return { kind: "network", n: { mode: "match", cells: [], wifi: [] }, unparsed: [] };
        case "cell":
          if (e.args.length) return null;
          return { kind: "cell", c: {}, unparsed: [] };
        case "wifi":
          if (e.args.length) return null;
          return { kind: "wifi", w: {}, unparsed: [] };
        case "mock": {
          const v = e.args[0] ? this.evalVal(e.args[0]) : null;
          if (v && v.kind === "classRef") return { kind: "mock", cls: v.cls.replace(/\.class$/, "") };
          return null;
        }
      }
      return null;
    }

    // calls with a receiver
    const targetName = qualifiedName(e.target);
    if (targetName === "MqttMessageBuilders" && (name === "connect" || name === "publish" || name === "subscribe" || name === "unsubscribe" || name === "disconnect")) {
      return { kind: "mqttBuilder", message: name, fields: {}, unparsed: [] };
    }
    if (targetName === "CellTower" && name === "from") {
      const vals = e.args.map((a) => this.tryConst(a));
      if (vals.some((v) => !v)) return { kind: "cell", c: {}, unparsed: [this.unparsed("network", e, "CellTower.from arguments")] };
      const n = vals.map((v) => Number(v!.v));
      const c: CellCheck = { mcc: n[0], mnc: n[1], lac: n[2], cid: n[3] };
      if (n.length > 4) c.signal = n[4];
      return { kind: "cell", c, unparsed: [] };
    }
    if (targetName === "Mockito" && name === "mock") {
      return this.evalCall({ ...e, target: null });
    }
    if (name === "getCacheManager" && e.args.length === 0) {
      const r = this.evalVal(e.target);
      if (r.kind === "handler") return { kind: "cacheManager" };
    }
    if (name === "getObject" && e.args.length === 2) {
      const r = this.evalVal(e.target);
      const c = this.evalVal(e.args[0]);
      if (r.kind === "cacheManager" && c.kind === "classRef" && c.cls === "Device") return { kind: "deviceRef" };
    }

    // Don't evaluate a receiver that is a plain class name or unknown variable as a value.
    const recv = this.evalVal(e.target);
    switch (recv.kind) {
      case "expect": return this.applyExpect(recv, e);
      case "network": return this.applyNetwork(recv, e);
      case "cell": return this.applyCell(recv, e);
      case "wifi": return this.applyWifi(recv, e);
      case "mqttBuilder": {
        const next = recv;
        if (name === "build") return next;
        const fieldName = name;
        const a = e.args[0];
        if (e.args.length !== 1) { next.unparsed.push(this.unparsed("input", e, `mqtt builder ${name}`)); return next; }
        const v = this.evalVal(a);
        if (v.kind === "input") { next.fields[fieldName] = v.input; next.unparsed.push(...v.unparsed); }
        else if (v.kind === "const") next.fields[fieldName] = toJson(v.v);
        else next.unparsed.push(this.unparsed("input", a, `mqtt builder ${name}`));
        return next;
      }
    }
    return null;
  }

  private numArg(e: Expr, unparsed: Unparsed[], what: string): number | undefined {
    const v = this.tryConst(e);
    if (!v || !["byte", "short", "char", "int", "long", "float", "double"].includes(v.t)) {
      unparsed.push(this.unparsed(what, e, "not a numeric constant"));
      return undefined;
    }
    return v.t === "char" ? (v.v as string).charCodeAt(0) : Number(v.v);
  }

  private applyExpect(recv: Extract<Val, { kind: "expect" }>, e: Extract<Expr, { k: "call" }>): Val {
    // Java builders mutate and return `this`.
    const next = recv;
    const p = next.e;
    const u = next.unparsed;
    const a = e.args;
    switch (e.name) {
      case "location": {
        const time = a[0] ? this.constString(a[0]) : null;
        const valid = a[1] ? this.tryConst(a[1]) : null;
        const lat = a[2] ? this.numArg(a[2], u, "expect") : undefined;
        const lon = a[3] ? this.numArg(a[3], u, "expect") : undefined;
        if (a.length !== 4 || time === null || !valid || valid.t !== "boolean" || lat === undefined || lon === undefined) {
          u.push(this.unparsed("expect", e, "location()"));
          return next;
        }
        const ms = Date.parse(time);
        if (Number.isNaN(ms)) u.push(this.unparsed("expect", a[0], "unparseable instant"));
        p.location = { fixTime: time, fixTimeMs: ms, valid: valid.v as boolean, latitude: lat, longitude: lon };
        return next;
      }
      case "deviceTime": {
        const time = a[0] ? this.constString(a[0]) : null;
        if (a.length !== 1 || time === null) { u.push(this.unparsed("expect", e, "deviceTime()")); return next; }
        p.deviceTime = { time, timeMs: Date.parse(time) };
        return next;
      }
      case "outdated": {
        const v = a.length === 1 ? this.tryConst(a[0]) : null;
        if (!v || v.t !== "boolean") { u.push(this.unparsed("expect", e, "outdated()")); return next; }
        p.outdated = v.v as boolean;
        return next;
      }
      case "speed": case "course": case "altitude": case "accuracy": {
        if (a.length !== 1) { u.push(this.unparsed("expect", e, `${e.name}()`)); return next; }
        const n = this.numArg(a[0], u, "expect");
        if (n !== undefined) p[e.name] = n;
        return next;
      }
      case "attribute": {
        if (a.length !== 2) { u.push(this.unparsed("expect", e, "attribute()")); return next; }
        const key = this.constString(a[0]);
        const value = this.tryConst(a[1]);
        if (key === null || !value) { u.push(this.unparsed("expect", e, key === null ? "attribute key" : "attribute value")); return next; }
        const j = toJson(value);
        const check: AttributeCheck = a[0].k !== "lit"
          ? { key, keyRef: this.raw(a[0]).replace(/\s+/g, " "), value: j.value, type: j.type }
          : { key, value: j.value, type: j.type };
        (p.attributes ??= []).push(check);
        return next;
      }
      case "network": {
        if (a.length !== 1) { u.push(this.unparsed("expect", e, "network()")); return next; }
        const v = this.evalVal(a[0]);
        if (v.kind !== "network") { u.push(this.unparsed("expect", a[0], "network() argument")); return next; }
        p.network = v.n;
        u.push(...v.unparsed);
        return next;
      }
    }
    u.push(this.unparsed("expect", e, `unknown expectation method ${e.name}`));
    return next;
  }

  private applyNetwork(recv: Extract<Val, { kind: "network" }>, e: Extract<Expr, { k: "call" }>): Val {
    // Java builders mutate and return `this`.
    const next = recv;
    const v = e.args.length === 1 ? this.evalVal(e.args[0]) : null;
    if (e.name === "cell" && v?.kind === "cell") { next.n.cells.push(v.c); next.unparsed.push(...v.unparsed); return next; }
    if (e.name === "wifi" && v?.kind === "wifi") { next.n.wifi.push(v.w); next.unparsed.push(...v.unparsed); return next; }
    next.unparsed.push(this.unparsed("network", e, `network().${e.name}`));
    return next;
  }

  private applyCell(recv: Extract<Val, { kind: "cell" }>, e: Extract<Expr, { k: "call" }>): Val {
    // Java builders mutate and return `this`.
    const next = recv;
    if (["mcc", "mnc", "lac", "cid", "signal"].includes(e.name) && e.args.length === 1) {
      const n = this.numArg(e.args[0], next.unparsed, "network");
      if (n !== undefined) (next.c as Record<string, number>)[e.name] = n;
      return next;
    }
    next.unparsed.push(this.unparsed("network", e, `cell().${e.name}`));
    return next;
  }

  private applyWifi(recv: Extract<Val, { kind: "wifi" }>, e: Extract<Expr, { k: "call" }>): Val {
    // Java builders mutate and return `this`.
    const next = recv;
    if (e.name === "mac" && e.args.length === 1) {
      const s = this.constString(e.args[0]);
      if (s === null) next.unparsed.push(this.unparsed("network", e, "wifi mac"));
      else next.w.mac = s;
      return next;
    }
    if (e.name === "signal" && e.args.length === 1) {
      const n = this.numArg(e.args[0], next.unparsed, "network");
      if (n !== undefined) next.w.signal = n;
      return next;
    }
    next.unparsed.push(this.unparsed("network", e, `wifi().${e.name}`));
    return next;
  }

  // --- statements
  run(): void {
    if (!this.method.body) return;
    this.runBlock(this.method.body);
  }

  private runBlock(stmts: Stmt[]): void {
    for (const s of stmts) this.runStmt(s);
  }

  private containsVerify(s: Stmt): boolean {
    return /\bverify(Decode|Encode)\s*\(/.test(this.raw(s));
  }

  private runStmt(s: Stmt): void {
    switch (s.k) {
      case "empty": return;
      case "block": this.runBlock(s.body); return;
      case "local":
        this.env.set(s.name, s.init ? this.evalVal(s.init) : undefined);
        return;
      case "other": {
        const u = this.unparsed("statement", s, `control flow '${s.keyword}'`);
        this.statements.push(u);
        if (this.containsVerify(s)) this.notes.push({ ...u, reason: `verify call inside '${s.keyword}' not extracted` });
        return;
      }
      case "expr": this.runExprStmt(s, s.expr); return;
    }
  }

  private runExprStmt(s: Stmt, e: Expr): void {
    if (e.k === "assign" && e.op === "=" && e.target.k === "name") {
      this.env.set(e.target.name, this.evalVal(e.value));
      return;
    }
    if (e.k === "call" && e.target === null && (e.name === "verifyDecode" || e.name === "verifyEncode")) {
      this.verify(e);
      return;
    }
    if (e.k === "call" && e.target === null && (e.name === "assumeTrue" || e.name === "assumeFalse")) {
      this.assumptions.push(this.raw(e));
      this.statements.push(this.unparsed("assumption", s));
      return;
    }
    if (e.k === "call") {
      const stub = this.parseStub(e);
      if (stub) {
        this.stubs.push(stub);
        return;
      }
    }
    if (e.k === "call" && e.target) {
      const recv = e.target.k === "name" ? this.env.get(e.target.name) : undefined;
      if (recv?.kind === "handler") {
        const args = e.args.map((a): ArgJson => {
          const v = this.evalVal(a);
          if (v.kind === "const") return toJson(v.v);
          if (v.kind === "mock") return { mock: v.cls };
          recv.h.notes.push(this.unparsed("config", a, `non-constant argument to ${e.name}`));
          return { raw: this.raw(a) };
        });
        recv.h.config.push({ method: e.name, args, seq: ++this.configSeq });
        return;
      }
      if (recv?.kind === "command") {
        this.applyCommand(recv.cmd, e);
        return;
      }
      // Builder calls on expectation variables mutate them (e.g. expected[0].attribute(...)).
      const v = this.evalVal(e);
      if (v.kind === "expect" || v.kind === "network" || v.kind === "cell" || v.kind === "wifi") return;
    }
    // Something else (mock setup, assertions on helper methods, ...).
    const u = this.unparsed("statement", s);
    this.statements.push(u);
    if (/\b(when|doReturn|doAnswer|set[A-Z]\w*)\s*\(/.test(u.raw)) {
      // Mock wiring changes decoder behaviour for the following calls.
      this.notes.push({ ...u, what: "setup" });
    }
  }

  private parseStub(e: Extract<Expr, { k: "call" }>): Stub | null {
    if (e.name !== "thenReturn" || e.args.length !== 1 || !e.target || e.target.k !== "call") return null;
    const w = e.target;
    const isWhen = w.name === "when" && (w.target === null || qualifiedName(w.target) === "Mockito");
    if (!isWhen || w.args.length !== 1 || w.args[0].k !== "call" || !w.args[0].target) return null;
    const call = w.args[0];
    const recv = this.evalVal(call.target!);
    let target: string;
    if (recv.kind === "mock") target = `mock:${recv.cls}`;
    else if (recv.kind === "deviceRef") target = "device";
    else return null;
    const args: Stub["args"] = [];
    for (const a of call.args) {
      if (a.k === "call" && a.target === null && /^any[A-Z]?\w*$/.test(a.name) && a.args.length === 0) { args.push({ matcher: a.name }); continue; }
      const v = this.tryConst(a);
      if (!v) return null;
      args.push(toJson(v));
    }
    const ret = this.tryConst(e.args[0]);
    if (!ret) return null;
    return { target, method: call.name, args, returns: toJson(ret) };
  }

  private applyCommand(cmd: CommandObj, e: Extract<Expr, { k: "call" }>): void {
    const a = e.args;
    if ((e.name === "setDeviceId" || e.name === "setType") && a.length === 1) {
      const v = this.tryConst(a[0]);
      if (!v) { cmd.unparsed.push(this.unparsed("command", e)); return; }
      if (e.name === "setDeviceId") cmd.json.deviceId = toJson(v);
      else cmd.json.type = toJson(v);
      return;
    }
    if (e.name === "set" && a.length === 2) {
      const key = this.constString(a[0]);
      const v = this.tryConst(a[1]);
      if (key === null || !v) { cmd.unparsed.push(this.unparsed("command", e)); return; }
      const entry: CommandJson["attributes"][number] = a[0].k !== "lit"
        ? { key, keyRef: this.raw(a[0]).replace(/\s+/g, " "), value: toJson(v) }
        : { key, value: toJson(v) };
      // ExtendedModel attributes are a map: a second set() of a key replaces the value in place.
      const existing = cmd.json.attributes.findIndex((x) => x.key === key);
      if (existing >= 0) cmd.json.attributes[existing] = entry;
      else cmd.json.attributes.push(entry);
      return;
    }
    const args = a.map((x) => this.argJson(x));
    (cmd.json.other ??= []).push({ method: e.name, args });
    if (args.some((x) => "raw" in x)) cmd.unparsed.push(this.unparsed("command", e));
  }

  private handlerJson(h: Handler): HandlerJson {
    const j: HandlerJson = { class: h.cls, args: clone(h.args), injected: h.injected };
    if (h.mock) j.mock = true;
    return j;
  }

  private collectExpectations(args: Expr[], unparsed: Unparsed[]): PositionCheck[] {
    const out: PositionCheck[] = [];
    for (const a of args) {
      const v = this.evalVal(a);
      if (v.kind === "expect") { out.push(clone(v.e)); unparsed.push(...clone(v.unparsed)); }
      else if (v.kind === "expectArray") for (const it of v.items) { out.push(clone(it.e)); unparsed.push(...clone(it.unparsed)); }
      else {
        unparsed.push(this.unparsed("expect", a, v.kind === "unknown" ? v.reason : `unsupported expectation ${v.kind}`));
        out.push({ checks: "none" });
      }
    }
    return out;
  }

  private verify(e: Extract<Expr, { k: "call" }>): void {
    const unparsed: Unparsed[] = [...this.notes.map((n) => clone(n))];
    const [first, second, ...rest] = e.args;
    if (!first || !second) {
      this.statements.push(this.unparsed("statement", e, "verify call with too few arguments"));
      return;
    }
    const target = this.evalVal(first);
    const { input, unparsed: inputUnparsed } = this.toInput(this.evalVal(second), second);
    unparsed.push(...inputUnparsed);
    const base = {
      test: { class: this.cls.name, method: this.method.name } as FixtureCase["test"],
      source: { file: this.file, line: e.line },
    };
    if (this.disabled) base.test.disabled = true;
    if (this.assumptions.length) base.test.assumptions = [...this.assumptions];

    if (e.name === "verifyDecode" && target.kind === "handler") {
      const h = target.h;
      unparsed.push(...h.notes.map((n) => clone(n)));
      const positions = this.collectExpectations(rest, unparsed);
      const c: FixtureCase = {
        kind: "decoder",
        verify: positions.length === 0 ? "null" : positions.length === 1 ? "position" : "positions",
        ...base,
        handler: { ...this.handlerJson(h), session: h.session, step: ++h.steps },
        input,
        expect: { count: positions.length, positions },
        source: base.source,
      };
      if (h.config.length) c.config = h.config.map((x) => ({ method: x.method, args: clone(x.args) }));
      if (this.stubs.length) c.stubs = clone(this.stubs);
      if (unparsed.length) c.unparsed = unparsed;
      this.cases.push(this.ordered(c));
      return;
    }
    if (target.kind === "channel") {
      const ch = target.c;
      unparsed.push(...ch.notes.map((n) => clone(n)));
      for (const h of ch.handlers) unparsed.push(...h.notes.map((n) => clone(n)));
      const isEncode = e.name === "verifyEncode";
      let kind: FixtureCase["kind"];
      let verify: FixtureCase["verify"];
      let main: Handler | undefined;
      if (!isEncode) {
        kind = "frame"; verify = "frame";
        main = ch.handlers.find((h) => !h.mock && /Decoder$/.test(h.cls)) ?? ch.handlers[0];
      } else if (input.type === "command") {
        kind = "encoder"; verify = "encode";
        main = ch.handlers.find((h) => !h.mock && /ProtocolEncoder$/.test(h.cls)) ?? ch.handlers.find((h) => !h.mock && /Encoder$/.test(h.cls));
      } else {
        kind = "frameEncoder"; verify = "frameEncode";
        main = ch.handlers.find((h) => !h.mock && /Encoder$/.test(h.cls));
      }
      if (!main) {
        this.statements.push(this.unparsed("statement", e, "no handler under test in channel"));
        return;
      }
      const expected: Input[] = [];
      for (const a of rest) {
        const r = this.toInput(this.evalVal(a), a);
        expected.push(r.input);
        unparsed.push(...r.unparsed);
      }
      const c: FixtureCase = {
        kind, verify, ...base,
        handler: { ...this.handlerJson(main), session: ch.session, step: ++ch.steps },
        input,
        expect: kind === "encoder" ? { count: expected.length, messages: expected } : { count: expected.length, frames: expected },
        source: base.source,
      };
      if (ch.handlers.length > 1) c.pipeline = ch.handlers.map((h) => this.handlerJson(h));
      const config = ch.handlers
        .flatMap((h) => h.config.map((x) => ({ x, h })))
        .sort((a, b) => a.x.seq - b.x.seq)
        .map(({ x, h }) => (ch.handlers.length > 1 ? { method: x.method, args: clone(x.args), handler: h.cls } : { method: x.method, args: clone(x.args) }));
      if (config.length) c.config = config;
      if (this.stubs.length) c.stubs = clone(this.stubs);
      if (unparsed.length) c.unparsed = unparsed;
      this.cases.push(this.ordered(c));
      return;
    }
    this.statements.push(this.unparsed("statement", e, `verify target is ${target.kind}`));
  }

  /** Stable key order for output. */
  private ordered(c: FixtureCase): FixtureCase {
    const o: FixtureCase = {
      kind: c.kind, verify: c.verify, test: c.test, handler: c.handler,
    } as FixtureCase;
    if (c.pipeline) o.pipeline = c.pipeline;
    if (c.config) o.config = c.config;
    if (c.stubs) o.stubs = c.stubs;
    o.input = c.input;
    o.expect = c.expect;
    if (c.unparsed) o.unparsed = c.unparsed;
    o.source = c.source;
    return o;
  }
}

export function interpretClass(
  source: string, file: string, cls: ClassDecl, constants: ConstantTable,
): { cases: FixtureCase[]; methods: MethodReport[] } {
  const cases: FixtureCase[] = [];
  const methods: MethodReport[] = [];
  for (const m of cls.members) {
    if (m.kind !== "method") continue;
    const isTest = m.annotations.some((a) => a.name === "Test");
    if (!isTest) continue;
    const disabled = m.annotations.some((a) => a.name === "Disabled");
    const it = new TestInterpreter(source, file, cls, m, constants, disabled);
    it.run();
    cases.push(...it.cases);
    const report: MethodReport = { class: cls.name, method: m.name, cases: it.cases.length, disabled, statements: it.statements };
    if (it.cases.length === 0) report.skipped = "no verifyDecode/verifyEncode calls (unit test of a helper)";
    methods.push(report);
  }
  return { cases, methods };
}
