// Recursive-descent parser for the subset of Java used by Traccar's test
// classes: class bodies, fields, methods, statements and full expressions.
// Statements we don't need to understand (if/for/try/...) are kept as raw
// source with their nested statements, so nothing is silently dropped.

import { type Token, tokenize } from "./lexer";

export interface Node {
  start: number;
  end: number;
  line: number;
}

export type Expr = Node & (
  | { k: "lit"; lit: "string" | "char" | "int" | "long" | "float" | "double" | "boolean" | "null"; raw: string; value?: string; textBlock?: boolean }
  | { k: "name"; name: string }
  | { k: "field"; target: Expr; name: string }
  | { k: "call"; target: Expr | null; name: string; args: Expr[] }
  | { k: "new"; type: string; args: Expr[]; hasBody: boolean }
  | { k: "newArray"; type: string; dims: (Expr | null)[]; init: Expr[] | null }
  | { k: "arrayInit"; items: Expr[] }
  | { k: "binary"; op: string; left: Expr; right: Expr }
  | { k: "unary"; op: string; operand: Expr }
  | { k: "postfix"; op: string; operand: Expr }
  | { k: "cast"; type: string; expr: Expr }
  | { k: "cond"; test: Expr; then: Expr; else: Expr }
  | { k: "assign"; op: string; target: Expr; value: Expr }
  | { k: "instanceof"; expr: Expr; type: string }
  | { k: "lambda" }
  | { k: "methodRef" }
  | { k: "classLit"; type: string }
  | { k: "index"; target: Expr; index: Expr }
  | { k: "this" }
  | { k: "switchExpr" }
);

export type Stmt = Node & (
  | { k: "local"; type: string; name: string; init: Expr | null }
  | { k: "expr"; expr: Expr }
  | { k: "block"; body: Stmt[] }
  | { k: "empty" }
  | { k: "other"; keyword: string; children: Stmt[] }
);

export interface Annotation { name: string; raw: string }

export interface FieldDecl extends Node {
  kind: "field";
  modifiers: string[];
  annotations: Annotation[];
  type: string;
  name: string;
  init: Expr | null;
}

export interface MethodDecl extends Node {
  kind: "method";
  modifiers: string[];
  annotations: Annotation[];
  returnType: string;
  name: string;
  params: { type: string; name: string }[];
  body: Stmt[] | null;
}

export interface ClassDecl extends Node {
  name: string;
  superclass: string | null;
  members: (FieldDecl | MethodDecl)[];
  nestedClasses: string[];
}

export interface CompilationUnit {
  pkg: string | null;
  imports: string[];
  classes: ClassDecl[];
  source: string;
}

export class ParseError extends Error {
  constructor(message: string, public line: number) {
    super(`line ${line}: ${message}`);
  }
}

const PRIMITIVES = new Set(["boolean", "byte", "char", "short", "int", "long", "float", "double", "void"]);
const MODIFIERS = new Set([
  "public", "protected", "private", "static", "final", "abstract", "native", "synchronized",
  "transient", "volatile", "strictfp", "default", "sealed", "non-sealed",
]);

const BINARY_PRECEDENCE: Record<string, number> = {
  "||": 1, "&&": 2, "|": 3, "^": 4, "&": 5,
  "==": 6, "!=": 6,
  "<": 7, ">": 7, "<=": 7, ">=": 7, instanceof: 7,
  "<<": 8, ">>": 8, ">>>": 8,
  "+": 9, "-": 9,
  "*": 10, "/": 10, "%": 10,
};

const ASSIGN_OPS = new Set(["=", "+=", "-=", "*=", "/=", "%=", "&=", "|=", "^=", "<<=", ">>=", ">>>="]);

export class Parser {
  private toks: Token[];
  private pos = 0;

  constructor(public readonly source: string) {
    this.toks = tokenize(source);
  }

  // ---------- token helpers ----------
  private peek(o = 0): Token { return this.toks[Math.min(this.pos + o, this.toks.length - 1)]; }
  private next(): Token { return this.toks[this.pos++]; }
  private is(text: string, o = 0): boolean {
    const t = this.peek(o);
    return (t.kind === "op" || t.kind === "keyword" || t.kind === "ident") && t.text === text;
  }
  private accept(text: string): boolean {
    if (this.is(text)) { this.pos++; return true; }
    return false;
  }
  private expect(text: string): Token {
    if (!this.is(text)) {
      const t = this.peek();
      throw new ParseError(`expected '${text}' but found '${t.text}'`, t.line);
    }
    return this.next();
  }
  private expectIdent(): Token {
    const t = this.peek();
    if (t.kind !== "ident") throw new ParseError(`expected identifier but found '${t.text}'`, t.line);
    return this.next();
  }
  private node(startTok: Token): Node {
    const last = this.toks[this.pos - 1];
    return { start: startTok.start, end: last.end, line: startTok.line };
  }
  raw(n: Node): string { return this.source.slice(n.start, n.end); }

  /** Splits a '>>' or '>>>' token so generic type arguments can close one level at a time. */
  private splitShift(): void {
    const t = this.peek();
    if (t.kind === "op" && (t.text === ">>" || t.text === ">>>" || t.text === ">=" || t.text === ">>=")) {
      const first: Token = { ...t, text: ">", end: t.start + 1 };
      const rest: Token = { ...t, text: t.text.slice(1), start: t.start + 1 };
      this.toks.splice(this.pos, 1, first, rest);
    }
  }

  /** Skip a balanced group starting at the current open token. */
  private skipBalanced(open: string, close: string): void {
    this.expect(open);
    let depth = 1;
    while (depth > 0) {
      const t = this.next();
      if (t.kind === "eof") throw new ParseError(`unbalanced '${open}'`, t.line);
      if (t.kind === "op" && t.text === open) depth++;
      else if (t.kind === "op" && t.text === close) depth--;
    }
  }

  // ---------- compilation unit ----------
  parseCompilationUnit(): CompilationUnit {
    let pkg: string | null = null;
    const imports: string[] = [];
    const classes: ClassDecl[] = [];
    while (this.peek().kind !== "eof") {
      if (this.is("package")) {
        this.next();
        pkg = this.qualifiedName();
        this.expect(";");
      } else if (this.is("import")) {
        this.next();
        let s = this.accept("static") ? "static " : "";
        s += this.qualifiedName();
        if (this.accept(".")) { this.expect("*"); s += ".*"; }
        imports.push(s);
        this.expect(";");
      } else if (this.accept(";")) {
        // stray
      } else {
        this.parseAnnotations();
        this.parseModifiers();
        if (this.is("class") || this.is("interface") || this.is("enum") || this.is("record") || (this.is("@") && this.is("interface", 1))) {
          classes.push(this.parseClass());
        } else {
          const t = this.peek();
          throw new ParseError(`unexpected top-level token '${t.text}'`, t.line);
        }
      }
    }
    return { pkg, imports, classes, source: this.source };
  }

  private qualifiedName(): string {
    let name = this.expectIdent().text;
    while (this.is(".") && this.peek(1).kind === "ident") {
      this.next();
      name += "." + this.next().text;
    }
    return name;
  }

  private parseAnnotations(): Annotation[] {
    const out: Annotation[] = [];
    while (this.is("@") && !this.is("interface", 1)) {
      const startTok = this.next();
      const name = this.qualifiedName();
      if (this.is("(")) this.skipBalanced("(", ")");
      out.push({ name, raw: this.raw(this.node(startTok)) });
    }
    return out;
  }

  private parseModifiers(): string[] {
    const out: string[] = [];
    while (true) {
      const t = this.peek();
      if ((t.kind === "keyword" || t.kind === "ident") && MODIFIERS.has(t.text)) {
        // "default" in an interface method; "sealed" contextual
        out.push(this.next().text);
      } else if (this.is("@") && !this.is("interface", 1)) {
        this.parseAnnotations();
      } else {
        return out;
      }
    }
  }

  private parseClass(): ClassDecl {
    const startTok = this.peek();
    if (this.is("@")) this.next();
    const isEnum = this.next().text === "enum"; // class/interface/enum/record
    const name = this.expectIdent().text;
    if (this.is("<")) this.parseTypeArgs();
    if (this.is("(")) this.skipBalanced("(", ")"); // record header
    let superclass: string | null = null;
    while (!this.is("{")) {
      if (this.accept("extends")) {
        superclass = this.parseType();
        while (this.accept(",")) this.parseType();
      } else if (this.accept("implements") || this.accept("permits")) {
        this.parseType();
        while (this.accept(",")) this.parseType();
      } else {
        const t = this.peek();
        throw new ParseError(`unexpected token in class header '${t.text}'`, t.line);
      }
    }
    const members: (FieldDecl | MethodDecl)[] = [];
    const nestedClasses: string[] = [];
    this.expect("{");
    if (isEnum) {
      // enum constants: NAME [(args)] [{body}] , ... [;]
      while (this.peek().kind === "ident" || this.is("@")) {
        this.parseAnnotations();
        this.expectIdent();
        if (this.is("(")) this.skipBalanced("(", ")");
        if (this.is("{")) this.skipBalanced("{", "}");
        if (!this.accept(",")) break;
      }
      this.accept(";");
    }
    while (!this.is("}")) {
      if (this.accept(";")) continue;
      const memberStart = this.peek();
      const annotations = this.parseAnnotations();
      const modifiers = this.parseModifiers();
      annotations.push(...this.parseAnnotations());
      if (this.is("class") || this.is("interface") || this.is("enum") || this.is("record")) {
        const nested = this.parseClass();
        nestedClasses.push(nested.name);
        continue;
      }
      if (this.is("{")) {
        // initializer block
        this.skipBalanced("{", "}");
        continue;
      }
      if (this.is("<")) this.parseTypeArgs(); // generic method
      // constructor?
      let returnType: string;
      let memberName: string;
      if (this.peek().kind === "ident" && this.peek().text === name && this.is("{", 1)) {
        this.next();
        const body = this.parseBlockBody();
        members.push({ kind: "method", modifiers, annotations, returnType: "", name, params: [], body, ...this.node(memberStart) });
        continue;
      }
      if (this.peek().kind === "ident" && this.peek().text === name && this.is("(", 1)) {
        returnType = "";
        memberName = this.next().text;
      } else {
        returnType = this.parseType();
        memberName = this.expectIdent().text;
      }
      if (this.is("(")) {
        const params = this.parseParams();
        while (this.is("[")) { this.next(); this.expect("]"); }
        if (this.accept("throws")) {
          this.parseType();
          while (this.accept(",")) this.parseType();
        }
        let body: Stmt[] | null = null;
        if (this.is("{")) body = this.parseBlockBody();
        else this.expect(";");
        members.push({ kind: "method", modifiers, annotations, returnType, name: memberName, params, body, ...this.node(memberStart) });
      } else {
        // field declarators
        let fname = memberName;
        let ftype = returnType;
        while (true) {
          while (this.is("[")) { this.next(); this.expect("]"); ftype += "[]"; }
          let init: Expr | null = null;
          if (this.accept("=")) init = this.is("{") ? this.parseArrayInit() : this.parseExpr();
          members.push({ kind: "field", modifiers, annotations, type: ftype, name: fname, init, ...this.node(memberStart) });
          if (this.accept(",")) {
            fname = this.expectIdent().text;
            ftype = returnType;
            continue;
          }
          break;
        }
        this.expect(";");
      }
    }
    this.expect("}");
    return { name, superclass, members, nestedClasses, ...this.node(startTok) };
  }

  private parseParams(): { type: string; name: string }[] {
    this.expect("(");
    const params: { type: string; name: string }[] = [];
    while (!this.is(")")) {
      this.parseAnnotations();
      this.accept("final");
      let type = this.parseType();
      if (this.accept("...")) type += "...";
      const name = this.expectIdent().text;
      params.push({ type, name });
      if (!this.accept(",")) break;
    }
    this.expect(")");
    return params;
  }

  // ---------- types ----------
  /** Parses a type and returns its source text (normalized without spaces). */
  parseType(): string {
    let s = "";
    const t = this.peek();
    if ((t.kind === "keyword" && PRIMITIVES.has(t.text)) || t.text === "var") {
      s = this.next().text;
    } else if (t.kind === "ident") {
      s = this.next().text;
      if (this.is("<")) s += this.parseTypeArgs();
      while (this.is(".") && this.peek(1).kind === "ident") {
        this.next();
        s += "." + this.next().text;
        if (this.is("<")) s += this.parseTypeArgs();
      }
    } else if (this.is("?")) {
      this.next();
      s = "?";
      if (this.accept("extends")) s += " extends " + this.parseType();
      else if (this.accept("super")) s += " super " + this.parseType();
      return s;
    } else {
      throw new ParseError(`expected type but found '${t.text}'`, t.line);
    }
    while (this.is("[") && this.is("]", 1)) {
      this.next(); this.next();
      s += "[]";
    }
    return s;
  }

  private parseTypeArgs(): string {
    this.expect("<");
    const parts: string[] = [];
    while (true) {
      this.splitShift();
      if (this.is(">")) break;
      let part = this.parseType();
      if (this.accept("extends")) {
        part += " extends " + this.parseType();
        while (this.accept("&")) part += "&" + this.parseType();
      }
      parts.push(part);
      this.splitShift();
      if (!this.accept(",")) break;
    }
    this.splitShift();
    this.expect(">");
    return "<" + parts.join(",") + ">";
  }

  /** Lookahead: does a local variable declaration start here? */
  private looksLikeLocalDecl(): boolean {
    const save = this.pos;
    try {
      while (this.is("final") || this.is("@")) {
        if (this.is("@")) this.parseAnnotations(); else this.next();
      }
      const t = this.peek();
      if (!(t.kind === "ident" || (t.kind === "keyword" && PRIMITIVES.has(t.text)))) return false;
      this.parseType();
      if (this.peek().kind !== "ident") return false;
      this.next();
      return this.is("=") || this.is(";") || this.is(",") || this.is("[") || this.is(":");
    } catch {
      return false;
    } finally {
      this.pos = save;
    }
  }

  // ---------- statements ----------
  parseBlockBody(): Stmt[] {
    this.expect("{");
    const out: Stmt[] = [];
    while (!this.is("}")) {
      if (this.peek().kind === "eof") throw new ParseError("unexpected end of file in block", this.peek().line);
      out.push(...this.parseStatement());
    }
    this.expect("}");
    return out;
  }

  private parseStatement(): Stmt[] {
    const startTok = this.peek();
    if (this.is("{")) {
      const body = this.parseBlockBody();
      return [{ k: "block", body, ...this.node(startTok) }];
    }
    if (this.accept(";")) return [{ k: "empty", ...this.node(startTok) }];
    const kw = startTok.kind === "keyword" ? startTok.text : "";
    if (kw === "if") {
      this.next();
      this.skipBalanced("(", ")");
      const children = this.parseStatement();
      if (this.accept("else")) children.push(...this.parseStatement());
      return [{ k: "other", keyword: kw, children, ...this.node(startTok) }];
    }
    if (kw === "for" || kw === "while" || kw === "synchronized") {
      this.next();
      this.skipBalanced("(", ")");
      const children = this.parseStatement();
      return [{ k: "other", keyword: kw, children, ...this.node(startTok) }];
    }
    if (kw === "do") {
      this.next();
      const children = this.parseStatement();
      this.expect("while");
      this.skipBalanced("(", ")");
      this.expect(";");
      return [{ k: "other", keyword: kw, children, ...this.node(startTok) }];
    }
    if (kw === "try") {
      this.next();
      if (this.is("(")) this.skipBalanced("(", ")");
      const children = this.parseBlockBody();
      while (this.accept("catch")) {
        this.skipBalanced("(", ")");
        children.push(...this.parseBlockBody());
      }
      if (this.accept("finally")) children.push(...this.parseBlockBody());
      return [{ k: "other", keyword: kw, children, ...this.node(startTok) }];
    }
    if (kw === "switch") {
      this.next();
      this.skipBalanced("(", ")");
      this.skipBalanced("{", "}");
      return [{ k: "other", keyword: kw, children: [], ...this.node(startTok) }];
    }
    if (kw === "return" || kw === "throw" || kw === "break" || kw === "continue" || kw === "assert") {
      this.next();
      if (!this.is(";")) this.parseExpr();
      if (kw === "assert" && this.accept(":")) this.parseExpr();
      this.expect(";");
      return [{ k: "other", keyword: kw, children: [], ...this.node(startTok) }];
    }
    if (kw === "class" || ((kw === "final" || kw === "abstract") && this.is("class", 1))) {
      this.parseModifiers();
      this.parseClass();
      return [{ k: "other", keyword: "class", children: [], ...this.node(startTok) }];
    }
    if (startTok.kind === "ident" && this.is(":", 1)) {
      this.next(); this.next();
      const children = this.parseStatement();
      return [{ k: "other", keyword: "label", children, ...this.node(startTok) }];
    }
    if (this.looksLikeLocalDecl()) {
      while (this.is("final") || this.is("@")) {
        if (this.is("@")) this.parseAnnotations(); else this.next();
      }
      const baseType = this.parseType();
      const out: Stmt[] = [];
      while (true) {
        const nameTok = this.expectIdent();
        let type = baseType;
        while (this.is("[")) { this.next(); this.expect("]"); type += "[]"; }
        let init: Expr | null = null;
        if (this.accept("=")) init = this.is("{") ? this.parseArrayInit() : this.parseExpr();
        out.push({ k: "local", type, name: nameTok.text, init, start: startTok.start, end: this.toks[this.pos - 1].end, line: nameTok.line });
        if (!this.accept(",")) break;
      }
      this.expect(";");
      // Widen each declarator to the full statement for raw text.
      const end = this.toks[this.pos - 1].end;
      for (const s of out) s.end = end;
      return out;
    }
    const expr = this.parseExpr();
    this.expect(";");
    return [{ k: "expr", expr, ...this.node(startTok) }];
  }

  // ---------- expressions ----------
  parseExpr(): Expr {
    return this.parseAssignment();
  }

  private parseAssignment(): Expr {
    const startTok = this.peek();
    const lambda = this.tryLambda();
    if (lambda) return lambda;
    const left = this.parseConditional();
    const t = this.peek();
    if (t.kind === "op" && ASSIGN_OPS.has(t.text)) {
      this.next();
      const value = this.parseAssignment();
      return { k: "assign", op: t.text, target: left, value, ...this.node(startTok) };
    }
    return left;
  }

  private tryLambda(): Expr | null {
    const startTok = this.peek();
    // x -> ...
    if (startTok.kind === "ident" && this.is("->", 1)) {
      this.next(); this.next();
      this.skipLambdaBody();
      return { k: "lambda", ...this.node(startTok) };
    }
    // (a, b) -> ...   or ()->
    if (this.is("(")) {
      const save = this.pos;
      try {
        this.skipBalanced("(", ")");
        if (this.is("->")) {
          this.next();
          this.skipLambdaBody();
          return { k: "lambda", ...this.node(startTok) };
        }
      } catch {
        // not a lambda
      }
      this.pos = save;
    }
    return null;
  }

  private skipLambdaBody(): void {
    if (this.is("{")) this.skipBalanced("{", "}");
    else this.parseExpr();
  }

  private parseConditional(): Expr {
    const startTok = this.peek();
    const test = this.parseBinary(1);
    if (this.accept("?")) {
      const then = this.parseAssignment();
      this.expect(":");
      const otherwise = this.parseAssignment();
      return { k: "cond", test, then, else: otherwise, ...this.node(startTok) };
    }
    return test;
  }

  private parseBinary(minPrec: number): Expr {
    const startTok = this.peek();
    let left = this.parseUnary();
    while (true) {
      const t = this.peek();
      const op = t.text;
      const prec = (t.kind === "op" || (t.kind === "keyword" && op === "instanceof")) ? BINARY_PRECEDENCE[op] : undefined;
      if (prec === undefined || prec < minPrec) return left;
      this.next();
      if (op === "instanceof") {
        this.accept("final");
        const type = this.parseType();
        if (this.peek().kind === "ident") this.next(); // pattern variable
        left = { k: "instanceof", expr: left, type, ...this.node(startTok) };
        continue;
      }
      const right = this.parseBinary(prec + 1);
      left = { k: "binary", op, left, right, ...this.node(startTok) };
    }
  }

  private looksLikeCast(): boolean {
    // at '('
    const save = this.pos;
    try {
      this.expect("(");
      const t = this.peek();
      const primitive = t.kind === "keyword" && PRIMITIVES.has(t.text);
      if (!(primitive || t.kind === "ident")) return false;
      const type = this.parseType();
      while (this.accept("&")) this.parseType();
      if (!this.accept(")")) return false;
      const n = this.peek();
      if (primitive) {
        // (int) -x is a cast; (int) + y as well
        return n.kind !== "op" || ["(", "-", "+", "~", "!"].includes(n.text);
      }
      // reference cast: followed by something that starts a unary-not-plus-minus expression
      if (!/^[A-Z]/.test(type.split(".").pop() ?? "")) return false;
      return n.kind === "ident" || n.kind === "string" || n.kind === "char" || n.kind === "number" ||
        (n.kind === "keyword" && ["new", "this", "super", "true", "false", "null"].includes(n.text)) ||
        (n.kind === "op" && ["(", "!", "~"].includes(n.text));
    } catch {
      return false;
    } finally {
      this.pos = save;
    }
  }

  private parseUnary(): Expr {
    const startTok = this.peek();
    const t = startTok;
    if (t.kind === "op" && ["+", "-", "!", "~", "++", "--"].includes(t.text)) {
      this.next();
      const operand = this.parseUnary();
      return { k: "unary", op: t.text, operand, ...this.node(startTok) };
    }
    if (this.is("(") && this.looksLikeCast()) {
      this.expect("(");
      let type = this.parseType();
      while (this.accept("&")) type += "&" + this.parseType();
      this.expect(")");
      const expr = this.parseUnary();
      return { k: "cast", type, expr, ...this.node(startTok) };
    }
    return this.parsePostfix(this.parsePrimary());
  }

  private parseArgs(): Expr[] {
    this.expect("(");
    const args: Expr[] = [];
    while (!this.is(")")) {
      args.push(this.parseExpr());
      if (!this.accept(",")) break;
    }
    this.expect(")");
    return args;
  }

  private parseArrayInit(): Expr {
    const startTok = this.expect("{");
    const items: Expr[] = [];
    while (!this.is("}")) {
      items.push(this.is("{") ? this.parseArrayInit() : this.parseExpr());
      if (!this.accept(",")) break;
    }
    this.expect("}");
    return { k: "arrayInit", items, ...this.node(startTok) };
  }

  private parsePrimary(): Expr {
    const t = this.peek();
    const startTok = t;
    if (t.kind === "string") {
      this.next();
      return { k: "lit", lit: "string", raw: t.text, value: t.value, textBlock: t.textBlock, ...this.node(startTok) };
    }
    if (t.kind === "char") {
      this.next();
      return { k: "lit", lit: "char", raw: t.text, value: t.value, ...this.node(startTok) };
    }
    if (t.kind === "number") {
      this.next();
      const raw = t.text;
      const isHex = /^0[xX]/.test(raw);
      let lit: "int" | "long" | "float" | "double";
      if (/[lL]$/.test(raw)) lit = "long";
      else if (!isHex && /[fF]$/.test(raw)) lit = "float";
      else if (!isHex && (/[dD]$/.test(raw) || /[.eE]/.test(raw))) lit = "double";
      else if (isHex && /[pP]/.test(raw)) lit = /[fF]$/.test(raw) ? "float" : "double";
      else lit = "int";
      return { k: "lit", lit, raw, ...this.node(startTok) };
    }
    if (t.kind === "keyword") {
      switch (t.text) {
        case "true": case "false":
          this.next();
          return { k: "lit", lit: "boolean", raw: t.text, ...this.node(startTok) };
        case "null":
          this.next();
          return { k: "lit", lit: "null", raw: t.text, ...this.node(startTok) };
        case "this":
          this.next();
          if (this.is("(")) { // this(...) constructor call
            const args = this.parseArgs();
            return { k: "call", target: null, name: "this", args, ...this.node(startTok) };
          }
          return { k: "this", ...this.node(startTok) };
        case "super": {
          this.next();
          if (this.is("(")) {
            const args = this.parseArgs();
            return { k: "call", target: null, name: "super", args, ...this.node(startTok) };
          }
          return { k: "name", name: "super", ...this.node(startTok) };
        }
        case "new":
          return this.parseNew();
        case "switch":
          this.next();
          this.skipBalanced("(", ")");
          this.skipBalanced("{", "}");
          return { k: "switchExpr", ...this.node(startTok) };
        default:
          if (PRIMITIVES.has(t.text)) {
            // int.class, int[].class
            const type = this.parseType();
            this.expect(".");
            this.expect("class");
            return { k: "classLit", type, ...this.node(startTok) };
          }
      }
    }
    if (this.is("(")) {
      this.next();
      const e = this.parseExpr();
      this.expect(")");
      // keep the parenthesized range so raw() shows the parens
      return { ...e, start: startTok.start, end: this.toks[this.pos - 1].end, line: startTok.line };
    }
    if (t.kind === "ident") {
      this.next();
      if (this.is("(")) {
        const args = this.parseArgs();
        return { k: "call", target: null, name: t.text, args, ...this.node(startTok) };
      }
      return { k: "name", name: t.text, ...this.node(startTok) };
    }
    if (this.is("{")) return this.parseArrayInit();
    throw new ParseError(`unexpected token '${t.text}' in expression`, t.line);
  }

  private parseNew(): Expr {
    const startTok = this.expect("new");
    let type: string;
    const t = this.peek();
    if (t.kind === "keyword" && PRIMITIVES.has(t.text)) {
      type = this.next().text;
    } else {
      type = this.expectIdent().text;
      if (this.is("<")) type += this.parseTypeArgsOrDiamond();
      while (this.is(".") && this.peek(1).kind === "ident") {
        this.next();
        type += "." + this.next().text;
        if (this.is("<")) type += this.parseTypeArgsOrDiamond();
      }
    }
    if (this.is("[")) {
      const dims: (Expr | null)[] = [];
      while (this.is("[")) {
        this.next();
        if (this.is("]")) dims.push(null);
        else dims.push(this.parseExpr());
        this.expect("]");
      }
      const init = this.is("{") ? (this.parseArrayInit() as Extract<Expr, { k: "arrayInit" }>).items : null;
      return { k: "newArray", type, dims, init, ...this.node(startTok) };
    }
    const args = this.parseArgs();
    let hasBody = false;
    if (this.is("{")) {
      this.skipBalanced("{", "}");
      hasBody = true;
    }
    return { k: "new", type, args, hasBody, ...this.node(startTok) };
  }

  private parseTypeArgsOrDiamond(): string {
    if (this.is("<") && this.is(">", 1)) { this.next(); this.next(); return "<>"; }
    return this.parseTypeArgs();
  }

  private parsePostfix(base: Expr): Expr {
    let e = base;
    while (true) {
      if (this.is(".")) {
        this.next();
        if (this.is("<")) this.parseTypeArgs(); // explicit generic method call
        if (this.accept("class")) {
          e = { k: "classLit", type: this.source.slice(e.start, e.end), start: e.start, end: this.toks[this.pos - 1].end, line: e.line };
          continue;
        }
        if (this.is("new")) {
          // inner class creation: outer.new Inner()
          const inner = this.parseNew();
          e = { ...inner, start: e.start, line: e.line };
          continue;
        }
        const name = this.peek().kind === "keyword" && this.peek().text === "this" ? this.next().text : this.expectIdent().text;
        if (this.is("(")) {
          const args = this.parseArgs();
          e = { k: "call", target: e, name, args, start: e.start, end: this.toks[this.pos - 1].end, line: e.line };
        } else {
          e = { k: "field", target: e, name, start: e.start, end: this.toks[this.pos - 1].end, line: e.line };
        }
        continue;
      }
      if (this.is("::")) {
        this.next();
        if (!this.accept("new")) this.expectIdent();
        e = { k: "methodRef", start: e.start, end: this.toks[this.pos - 1].end, line: e.line };
        continue;
      }
      if (this.is("[")) {
        // array type in class literal: byte[].class
        if (this.is("]", 1)) {
          let type = this.source.slice(e.start, e.end);
          while (this.is("[") && this.is("]", 1)) { this.next(); this.next(); type += "[]"; }
          if (this.accept("::")) {
            if (!this.accept("new")) this.expectIdent();
            e = { k: "methodRef", start: e.start, end: this.toks[this.pos - 1].end, line: e.line };
            continue;
          }
          this.expect(".");
          this.expect("class");
          e = { k: "classLit", type, start: e.start, end: this.toks[this.pos - 1].end, line: e.line };
          continue;
        }
        this.next();
        const index = this.parseExpr();
        this.expect("]");
        e = { k: "index", target: e, index, start: e.start, end: this.toks[this.pos - 1].end, line: e.line };
        continue;
      }
      if (this.is("++") || this.is("--")) {
        const op = this.next().text;
        e = { k: "postfix", op, operand: e, start: e.start, end: this.toks[this.pos - 1].end, line: e.line };
        continue;
      }
      return e;
    }
  }
}

export function parseJava(source: string): CompilationUnit {
  return new Parser(source).parseCompilationUnit();
}

/** Parse a single expression (used by tests). */
export function parseExpression(source: string): Expr {
  const p = new Parser(source);
  return p.parseExpr();
}
