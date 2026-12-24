import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { config } from "./config";

/**
 * The shape of a JSON value: object keys and JSON types, with values left out.
 * Two servers that keep the same contract give the same shape for the same
 * request, even though ids, times and names differ.
 */
export type Shape = string | Shape[] | { [key: string]: Shape };

export function shapeOf(value: unknown): Shape {
  if (value === null) return "null";
  if (Array.isArray(value)) return value.length === 0 ? [] : [shapeOf(value[0])];
  if (typeof value === "object") {
    const out: Record<string, Shape> = {};
    for (const key of Object.keys(value as object).sort()) {
      out[key] = shapeOf((value as Record<string, unknown>)[key]);
    }
    return out;
  }
  if (typeof value === "number") return Number.isInteger(value) ? "integer|number" : "number";
  return typeof value;
}

/** Lists the paths where two shapes differ. */
export function diffShapes(expected: Shape, actual: Shape, path = "$"): string[] {
  if (typeof expected === "string" || typeof actual === "string") {
    if (expected === actual) return [];
    // A whole number from one server and a fraction from another are both numbers.
    const numeric = new Set(["integer|number", "number"]);
    if (typeof expected === "string" && typeof actual === "string" && numeric.has(expected) && numeric.has(actual)) {
      return [];
    }
    return [`${path}: expected ${JSON.stringify(expected)}, got ${JSON.stringify(actual)}`];
  }
  if (Array.isArray(expected) || Array.isArray(actual)) {
    if (!Array.isArray(expected) || !Array.isArray(actual)) {
      return [`${path}: expected ${Array.isArray(expected) ? "array" : "object"}`];
    }
    if (expected.length === 0 || actual.length === 0) return [];
    return diffShapes(expected[0]!, actual[0]!, `${path}[0]`);
  }
  const problems: string[] = [];
  for (const key of Object.keys(expected)) {
    if (!(key in actual)) problems.push(`${path}.${key}: missing`);
    else problems.push(...diffShapes(expected[key]!, actual[key]!, `${path}.${key}`));
  }
  for (const key of Object.keys(actual)) {
    if (!(key in expected)) problems.push(`${path}.${key}: not in the recorded contract`);
  }
  return problems;
}

const SNAPSHOT_DIR = join(import.meta.dir, "..", "snapshots");

/**
 * Compares the shape of a response with the one recorded from stock Traccar.
 * With CONTRACT_UPDATE_SNAPSHOTS=1 it records instead. Returns the differences.
 */
export function matchSnapshot(name: string, value: unknown): string[] {
  const file = join(SNAPSHOT_DIR, `${name}.json`);
  const actual = shapeOf(value);
  if (config.updateSnapshots) {
    mkdirSync(SNAPSHOT_DIR, { recursive: true });
    writeFileSync(file, `${JSON.stringify(actual, null, 2)}\n`);
    return [];
  }
  if (!existsSync(file)) return [`no recorded shape for ${name}; record one against stock Traccar`];
  const expected = JSON.parse(readFileSync(file, "utf8")) as Shape;
  return diffShapes(expected, actual);
}

const DEVIATIONS_FILE = join(SNAPSHOT_DIR, "_spec-deviations.json");
let deviations: Record<string, string[]> | undefined;

function loadDeviations(): Record<string, string[]> {
  deviations ??= existsSync(DEVIATIONS_FILE)
    ? (JSON.parse(readFileSync(DEVIATIONS_FILE, "utf8")) as Record<string, string[]>)
    : {};
  return deviations;
}

/**
 * Traccar's openapi.yaml doesn't always match what Traccar returns (for
 * example, it types nullable fields as plain strings). The contract is what
 * stock Traccar does, so its schema mismatches are recorded per check, and
 * another server must mismatch the spec in exactly the same places.
 */
export function matchDeviations(name: string, problems: string[]): string[] {
  const actual = [...new Set(problems)].sort();
  const all = loadDeviations();
  if (config.updateSnapshots) {
    if (actual.length) all[name] = actual;
    else delete all[name];
    mkdirSync(SNAPSHOT_DIR, { recursive: true });
    const sorted = Object.fromEntries(Object.keys(all).sort().map((k) => [k, all[k]!]));
    writeFileSync(DEVIATIONS_FILE, `${JSON.stringify(sorted, null, 2)}\n`);
    return [];
  }
  const expected = all[name] ?? [];
  const missing = expected.filter((e) => !actual.includes(e)).map((e) => `stock Traccar has this spec mismatch, this server doesn't: ${e}`);
  const extra = actual.filter((e) => !expected.includes(e)).map((e) => `spec mismatch stock Traccar doesn't have: ${e}`);
  return [...missing, ...extra];
}
