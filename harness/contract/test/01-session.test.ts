import { describe, expect, test } from "bun:test";
import { Client } from "../src/client";
import { runId } from "../src/config";
import { expectContract, expectOk, getAdmin } from "../src/session";

describe("session and server", () => {
  test("GET /server works without signing in", async () => {
    const res = await new Client().get("/server");
    expectOk(res);
    expectContract("server", res.json, "Server", res);
  });

  test("GET /session without a cookie is 404", async () => {
    const res = await new Client().get("/session");
    expect(res.status).toBe(404);
  });

  test("POST /session with a wrong password is 401", async () => {
    const { email } = await getAdmin();
    const res = await new Client().post("/session", { form: { email, password: "wrong-password" } });
    expect(res.status).toBe(401);
  });

  test("POST /session signs in and returns the user", async () => {
    // A user made for this check, so the recorded shape doesn't depend on how
    // the server's admin account happens to be set up.
    const { client: admin } = await getAdmin();
    const email = `${runId}-session@example.test`;
    const password = crypto.randomUUID();
    const created = await admin.post("/users", { json: { name: `${runId} session`, email, password } });
    expectOk(created);
    const userId = (created.json as { id: number }).id;
    try {
      const client = new Client();
      const res = await client.post("/session", { form: { email, password } });
      expectOk(res);
      expectContract("session-user", res.json, "User", res);
      expect((res.json as { id: number }).id).toBe(userId);
      expect(client.cookie).toBeDefined();

      const again = await client.get("/session");
      expectOk(again);
      expect((again.json as { email: string }).email).toBe(email);

      const out = await client.delete("/session");
      expect(out.status).toBe(204);
      expect((await client.get("/session")).status).toBe(404);
    } finally {
      await admin.delete(`/users/${userId}`);
    }
  });

  test("protected resources refuse anonymous callers", async () => {
    const res = await new Client().get("/devices");
    expect(res.status).toBe(401);
  });

  test("GET /server/timezones lists time zones", async () => {
    const { client } = await getAdmin();
    const res = await client.get("/server/timezones");
    expectOk(res);
    expect(res.json as string[]).toContain("UTC");
  });

  test("GET /notifications/types and /commands/types", async () => {
    const { client } = await getAdmin();
    const types = await client.get("/notifications/types");
    expectOk(types);
    expectContract("notification-types", types.json, "NotificationType", types);
    expect((types.json as { type: string }[]).map((t) => t.type)).toContain("deviceOnline");

    const notificators = await client.get("/notifications/notificators");
    expectOk(notificators);
    expectContract("notificators", notificators.json, undefined, notificators);

    const commands = await client.get("/commands/types");
    expectOk(commands);
    expectContract("command-types", commands.json, "CommandType", commands);
  });
});
