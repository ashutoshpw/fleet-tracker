import { mkdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { operations, type Operation } from "./spec";

/** Keeps a free-form label (CONTRACT_TARGET) safe to use in a file name. */
export function safeLabel(label: string): string {
  return label.toLowerCase().replace(/[^a-z0-9-]+/g, "-").replace(/^-+|-+$/g, "") || "target";
}

/** Tracks which spec operations a run exercised, and with which statuses. */
class Coverage {
  private hits = new Map<string, Set<number>>();
  private unknown = new Set<string>();

  record(op: Operation | undefined, method: string, apiPath: string, status: number) {
    if (!op) {
      this.unknown.add(`${method} ${apiPath}`);
      return;
    }
    const key = `${op.method} ${op.path}`;
    const set = this.hits.get(key) ?? new Set<number>();
    set.add(status);
    this.hits.set(key, set);
  }

  report() {
    const all = operations().map((op) => `${op.method} ${op.path}`);
    const covered = all.filter((k) => this.hits.has(k));
    return {
      total: all.length,
      covered: covered.length,
      operations: Object.fromEntries(all.map((k) => [k, [...(this.hits.get(k) ?? [])].sort()])),
      unknownRequests: [...this.unknown].sort(),
    };
  }

  write(dir: string, target: string) {
    mkdirSync(dir, { recursive: true });
    const report = this.report();
    writeFileSync(join(dir, `coverage-${safeLabel(target)}.json`), `${JSON.stringify(report, null, 2)}\n`);
    return report;
  }
}

export const coverage = new Coverage();

