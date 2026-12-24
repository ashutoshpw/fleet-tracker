// Collects `static final` constants from Traccar's main sources and
// evaluates them on demand, so tests' Position.KEY_*, ALARM_*, PREFIX_*,
// Command.TYPE_* and decoder constants resolve to their actual values.

import { readFileSync } from "node:fs";
import { join } from "node:path";
import { type JValue, Unevaluable, evaluate } from "./evaluate";
import type { CompilationUnit, Expr } from "./parser";

interface ConstDecl {
  cls: string;
  name: string;
  init: Expr;
  file: string;
}

export class ConstantTable {
  private decls = new Map<string, ConstDecl>(); // "Class.NAME"
  private cache = new Map<string, JValue | null>();
  private evaluating = new Set<string>();
  /** Simple class names declared in more than one file; references to them are ambiguous. */
  readonly ambiguous = new Set<string>();
  private classFile = new Map<string, string>();

  add(unit: CompilationUnit, file: string): void {
    for (const cls of unit.classes) {
      const prev = this.classFile.get(cls.name);
      if (prev && prev !== file) {
        this.ambiguous.add(cls.name);
        continue;
      }
      this.classFile.set(cls.name, file);
      for (const m of cls.members) {
        if (m.kind !== "field" || !m.init) continue;
        const isConst = m.modifiers.includes("static") && m.modifiers.includes("final");
        if (!isConst) continue;
        this.decls.set(`${cls.name}.${m.name}`, { cls: cls.name, name: m.name, init: m.init, file });
      }
    }
  }

  has(qualified: string): boolean {
    return this.decls.has(qualified);
  }

  /** Resolve "Class.NAME". Returns undefined when unknown or not a compile-time constant we can evaluate. */
  get(qualified: string): JValue | undefined {
    const cls = qualified.split(".")[0];
    if (this.ambiguous.has(cls)) return undefined;
    if (this.cache.has(qualified)) return this.cache.get(qualified) ?? undefined;
    const decl = this.decls.get(qualified);
    if (!decl) return undefined;
    if (this.evaluating.has(qualified)) return undefined;
    this.evaluating.add(qualified);
    let value: JValue | null = null;
    try {
      value = evaluate(decl.init, {
        resolve: (n) => (n.includes(".") ? this.get(n) : this.get(`${decl.cls}.${n}`)),
      });
    } catch (e) {
      if (!(e instanceof Unevaluable)) throw e;
      value = null;
    } finally {
      this.evaluating.delete(qualified);
    }
    this.cache.set(qualified, value);
    return value ?? undefined;
  }
}

export function loadConstants(root: string, files: string[], parse: (src: string) => CompilationUnit): ConstantTable {
  const table = new ConstantTable();
  for (const f of files) {
    const unit = parse(readFileSync(join(root, f), "utf8"));
    table.add(unit, f);
  }
  return table;
}
