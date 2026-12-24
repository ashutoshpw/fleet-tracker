import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { config } from "./config";

/**
 * The shape of a JSON value: object keys and JSON types, with values left out.
 * Two servers that keep the same contract give the same shape for the same
 * request, even though ids, times and names differ.
 *
 * - Scalars are "string", "string:datetime" (a time in Traccar's format),
 *   "integer|number", "number", "boolean" or "null".
 * - "object" is a free-form map whose keys aren't part of the contract: the
 *   `attributes` of everything except positions.
 * - An array is [] when it was empty, or [shape] with the merged shape of all
 *   its elements.
 */
export type Shape = string | Shape[] | { [key: string]: Shape };

/**
 * How Traccar writes times: 2026-12-24T13:48:07.000+00:00, always with
 * milliseconds and a numeric offset. A server that writes Z or drops the
 * milliseconds breaks clients that parse the exact format.
 */
export const DATETIME = /^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}\.\d{3}[+-]\d{2}:\d{2}$/;

type JsonObject = Record<string, unknown>;

function isObject(value: unknown): value is JsonObject {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

/**
 * A Traccar Position, wherever it appears (GET /positions, route and combined
 * reports, socket messages). Its attributes carry the decoded readings, so
 * their keys are part of the contract.
 */
function isPosition(value: JsonObject): boolean {
  return "fixTime" in value && "deviceTime" in value && "protocol" in value;
}

/** Whether `parent[key]` is a free-form map whose keys aren't compared. */
function isFreeForm(parent: JsonObject, key: string): boolean {
  return key === "attributes" && !isPosition(parent);
}

function scalarShape(value: unknown): string {
  if (value === null) return "null";
  if (typeof value === "number") return Number.isInteger(value) ? "integer|number" : "number";
  if (typeof value === "string") return DATETIME.test(value) ? "string:datetime" : "string";
  return typeof value;
}

/** Combines two shapes seen at the same place: the union of keys, and the first non-null type. */
export function mergeShapes(a: Shape, b: Shape): Shape {
  if (a === "null") return b;
  if (b === "null") return a;
  if (Array.isArray(a) && Array.isArray(b)) {
    if (a.length === 0) return b;
    if (b.length === 0) return a;
    return [mergeShapes(a[0]!, b[0]!)];
  }
  if (isObject(a) && isObject(b)) {
    const out: Record<string, Shape> = {};
    for (const key of [...new Set([...Object.keys(a), ...Object.keys(b)])].sort()) {
      const left = a[key] as Shape | undefined;
      const right = b[key] as Shape | undefined;
      out[key] = left !== undefined && right !== undefined ? mergeShapes(left, right) : (left ?? right)!;
    }
    return out;
  }
  return a;
}

export function shapeOf(value: unknown): Shape {
  if (Array.isArray(value)) {
    if (value.length === 0) return [];
    return [value.map(shapeOf).reduce(mergeShapes)];
  }
  if (isObject(value)) {
    const out: Record<string, Shape> = {};
    for (const key of Object.keys(value).sort()) {
      const child = value[key];
      out[key] = isFreeForm(value, key) && isObject(child) ? "object" : shapeOf(child);
    }
    return out;
  }
  return scalarShape(value);
}

const NUMERIC = new Set(["integer|number", "number"]);

function kindOf(value: unknown): string {
  if (Array.isArray(value)) return "array";
  if (isObject(value)) return "object";
  return JSON.stringify(scalarShape(value));
}

/**
 * Lists the places where a value doesn't fit a recorded shape. A null on
 * either side matches any type: Traccar returns null for any field that isn't
 * set, so the key being there is the contract, while a non-null value must
 * have the recorded type. Every element of an array is checked.
 */
export function diffShape(expected: Shape, actual: unknown, path = "$"): string[] {
  if (expected === "null" || actual === null) return [];

  if (expected === "object") {
    return isObject(actual) ? [] : [`${path}: expected a free-form object, got ${kindOf(actual)}`];
  }

  if (typeof expected === "string") {
    if (Array.isArray(actual) || isObject(actual)) return [`${path}: expected ${JSON.stringify(expected)}, got ${kindOf(actual)}`];
    const got = scalarShape(actual);
    if (got === expected) return [];
    // A whole number from one server and a fraction from another are both numbers.
    if (NUMERIC.has(expected) && NUMERIC.has(got)) return [];
    if (expected === "string:datetime" && got === "string") {
      return [`${path}: expected a time written like 2026-12-24T13:48:07.000+00:00, got ${JSON.stringify(actual)}`];
    }
    return [`${path}: expected ${JSON.stringify(expected)}, got ${JSON.stringify(got)}`];
  }

  if (Array.isArray(expected)) {
    if (!Array.isArray(actual)) return [`${path}: expected array, got ${kindOf(actual)}`];
    // Stock Traccar returned nothing here, so there is no element shape to compare with.
    if (expected.length === 0) return [];
    if (actual.length === 0) return [`${path}: stock Traccar returned items here, this server returned []`];
    return actual.flatMap((item, i) => diffShape(expected[0]!, item, `${path}[${i}]`));
  }

  if (!isObject(actual)) return [`${path}: expected object, got ${kindOf(actual)}`];
  const problems: string[] = [];
  for (const key of Object.keys(expected)) {
    if (!(key in actual)) problems.push(`${path}.${key}: missing`);
    else problems.push(...diffShape(expected[key]!, actual[key], `${path}.${key}`));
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
  if (config.updateSnapshots) {
    mkdirSync(SNAPSHOT_DIR, { recursive: true });
    writeFileSync(file, `${JSON.stringify(shapeOf(value), null, 2)}\n`);
    return [];
  }
  if (!existsSync(file)) return [`no recorded shape for ${name}; record one against stock Traccar`];
  const expected = JSON.parse(readFileSync(file, "utf8")) as Shape;
  return diffShape(expected, value);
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
 * Traccar's openapi.yaml doesn't always match what Traccar returns. The
 * contract is what stock Traccar does, so its schema mismatches are recorded
 * per check, and another server must mismatch the spec in exactly the same
 * places. A null where the spec wants another type is left out before this
 * (see spec.ts): the spec doesn't mark nullable fields, and whether a field
 * is null depends on the data, not on the server.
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
