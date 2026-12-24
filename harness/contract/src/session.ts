import { expect } from "bun:test";
import { Client, type ApiResponse } from "./client";
import { config, runId } from "./config";
import { matchDeviations, matchSnapshot } from "./shape";
import { validateComponent } from "./spec";

export interface Admin {
  client: Client;
  email: string;
  password: string;
  user: Record<string, unknown>;
}

let admin: Promise<Admin> | undefined;

/**
 * Signs in as an admin. Uses CONTRACT_EMAIL and CONTRACT_PASSWORD when set;
 * otherwise creates the first user on an empty server, which becomes its admin.
 */
export function getAdmin(): Promise<Admin> {
  admin ??= (async () => {
    const client = new Client();
    let email = config.email;
    let password = config.password;
    if (!email || !password) {
      email = `${runId}-admin@example.test`;
      password = `${runId}-${crypto.randomUUID()}`;
      const created = await client.post("/users", { json: { name: `${runId} admin`, email, password } });
      if (created.status !== 200) {
        throw new Error(
          `Couldn't create the first user (HTTP ${created.status}). Point the run at an empty server, ` +
            "or set CONTRACT_EMAIL and CONTRACT_PASSWORD for an existing admin.",
        );
      }
    }
    const session = await client.post("/session", { form: { email, password } });
    if (session.status !== 200) throw new Error(`Sign-in failed with HTTP ${session.status}`);
    const user = session.json as Record<string, unknown>;
    if (user.administrator !== true) throw new Error("The contract run needs an admin account");
    return { client, email, password, user };
  })();
  return admin;
}

/** Asserts the status, showing the start of the body when it differs. */
export function expectOk(res: ApiResponse, status = 200) {
  expect({ status: res.status, body: status === res.status ? undefined : res.text.slice(0, 300) }).toEqual({
    status,
    body: undefined,
  });
}

/**
 * Asserts the contract for one response: the same JSON shape as stock Traccar,
 * and the same places where it departs from the OpenAPI schema (none, ideally).
 * Pass the response to check it against the operation's schema, and a
 * component name to check each item against that schema too.
 */
export function expectContract(snapshot: string, value: unknown, component?: string, res?: ApiResponse) {
  const problems = [...(res?.schemaErrors ?? [])];
  if (component) {
    const items = Array.isArray(value) ? value : [value];
    for (const item of items) problems.push(...validateComponent(component, item).map((e) => `${component}${e}`));
  }
  expect(matchDeviations(snapshot, problems)).toEqual([]);
  expect(matchSnapshot(snapshot, value)).toEqual([]);
}

/** Sends one OsmAnd reading, the way the Fleet phone apps do. */
export async function sendOsmAnd(uniqueId: string, fields: Record<string, string | number | boolean>) {
  const query = new URLSearchParams({ id: uniqueId, ...Object.fromEntries(Object.entries(fields).map(([k, v]) => [k, String(v)])) });
  const res = await fetch(`${config.osmandUrl}/?${query}`, { method: "POST" });
  return res.status;
}

export async function waitFor<T>(what: string, probe: () => Promise<T | undefined>, timeoutMs = 15000): Promise<T> {
  const until = Date.now() + timeoutMs;
  while (Date.now() < until) {
    const value = await probe();
    if (value !== undefined) return value;
    await Bun.sleep(300);
  }
  throw new Error(`Timed out waiting for ${what}`);
}
