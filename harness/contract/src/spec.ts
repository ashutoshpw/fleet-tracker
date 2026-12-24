import Ajv2020, { type ErrorObject, type ValidateFunction } from "ajv/dist/2020";
import addFormats from "ajv-formats";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { parse } from "yaml";

export const SPEC_VERSION = "6.18.1";
const SPEC_ID = "traccar-openapi";

type Json = Record<string, unknown>;

export interface Operation {
  method: string;
  path: string; // as written in the spec, e.g. /devices/{id}
  operationId?: string;
  responses: Record<string, Json>;
}

const spec = parse(
  readFileSync(join(import.meta.dir, "..", "spec", `traccar-openapi-${SPEC_VERSION}.yaml`), "utf8"),
) as Json;

export function getSpec(): Json {
  return spec;
}

const ajv = new Ajv2020({ strict: false, allErrors: true });
addFormats(ajv);
for (const f of ["int64", "int32", "password", "binary", "byte", "double", "float"]) ajv.addFormat(f, true);
ajv.addSchema(spec as object, SPEC_ID);

const cache = new Map<string, ValidateFunction>();

function compileRef(pointer: string): ValidateFunction {
  let fn = cache.get(pointer);
  if (!fn) {
    fn = ajv.compile({ $ref: `${SPEC_ID}#${pointer}` });
    cache.set(pointer, fn);
  }
  return fn;
}

export function componentNames(): string[] {
  const components = (spec.components as Json | undefined)?.schemas as Json | undefined;
  return Object.keys(components ?? {}).sort();
}

/** The value at a JSON pointer such as /0/address, or undefined. */
function valueAt(data: unknown, pointer: string): unknown {
  let value = data;
  for (const raw of pointer.split("/").slice(1)) {
    if (value === null || typeof value !== "object") return undefined;
    const key = raw.replace(/~1/g, "/").replace(/~0/g, "~");
    value = (value as Record<string, unknown>)[key];
  }
  return value;
}

/**
 * Turns schema errors into messages. A null where the schema wants another
 * type is not reported: Traccar's spec doesn't mark nullable fields, and
 * whether a field is null depends on the data, not on the server. The shape
 * check still requires the key.
 */
function describeErrors(errors: ErrorObject[] | null | undefined, data: unknown): string[] {
  return (errors ?? [])
    .filter((e) => !(e.keyword === "type" && valueAt(data, e.instancePath) === null))
    .map((e) => `${e.instancePath || "/"} ${e.message ?? ""}`);
}

/** Validates a value against a named component schema, such as Device. */
export function validateComponent(name: string, value: unknown): string[] {
  const fn = compileRef(`/components/schemas/${name}`);
  return fn(value) ? [] : describeErrors(fn.errors, value);
}

export function operations(): Operation[] {
  const result: Operation[] = [];
  const paths = spec.paths as Record<string, Json>;
  for (const [path, item] of Object.entries(paths)) {
    for (const method of ["get", "post", "put", "delete", "patch"]) {
      const op = item[method] as Json | undefined;
      if (!op) continue;
      result.push({
        method: method.toUpperCase(),
        path,
        operationId: op.operationId as string | undefined,
        responses: (op.responses as Record<string, Json>) ?? {},
      });
    }
  }
  return result;
}

const compiledPaths = operations().map((op) => ({
  op,
  regex: new RegExp(`^${op.path.replace(/[.*+?^$()|[\]\\]/g, "\\$&").replace(/\\?\{[^}]+\\?\}/g, "[^/]+")}$`),
  // Fixed segments win over parameters, e.g. /devices/{id} vs /devices/image.
  weight: op.path.split("/").filter((s) => s && !s.startsWith("{")).length,
}));

/** Finds the spec operation for a request path below /api, e.g. GET /devices/12. */
export function matchOperation(method: string, apiPath: string): Operation | undefined {
  const candidates = compiledPaths
    .filter((c) => c.op.method === method && c.regex.test(apiPath))
    .sort((a, b) => b.weight - a.weight);
  return candidates[0]?.op;
}

/**
 * Validates a JSON response body against the schema the spec gives for that
 * operation and status. Returns problems; an empty list means it conforms.
 */
export function validateResponse(op: Operation, status: number, body: unknown): string[] {
  const response = op.responses[String(status)] ?? op.responses.default;
  if (!response) return [`status ${status} is not documented for ${op.method} ${op.path}`];
  const content = response.content as Record<string, Json> | undefined;
  const schema = content?.["application/json"]?.schema;
  if (!schema) return [];
  const key = `${op.method} ${op.path} ${status}`;
  let fn = cache.get(key);
  if (!fn) {
    const pointer = `/paths/${op.path.replace(/~/g, "~0").replace(/\//g, "~1")}/${op.method.toLowerCase()}/responses/${status}/content/application~1json/schema`;
    fn = compileRef(pointer);
    cache.set(key, fn);
  }
  return fn(body) ? [] : describeErrors(fn.errors, body);
}
