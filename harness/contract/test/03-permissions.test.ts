import { describe, expect, test } from "bun:test";
import { Client } from "../src/client";
import { runId } from "../src/config";
import { expectOk, getAdmin } from "../src/session";

describe("permissions", () => {
  test("linking a device to a user gives that user access, unlinking takes it away", async () => {
    const { client } = await getAdmin();
    const password = crypto.randomUUID();
    const email = `${runId}-perm@example.test`;
    const user = (await client.post("/users", { json: { name: `${runId} perm`, email, password } })).json as { id: number };
    const device = (await client.post("/devices", { json: { name: `${runId} shared`, uniqueId: `${runId}-perm` } })).json as {
      id: number;
    };
    try {
      const asUser = new Client();
      expectOk(await asUser.post("/session", { form: { email, password } }));
      expect((await asUser.get("/devices")).json).toEqual([]);

      const link = await client.post("/permissions", { json: { userId: user.id, deviceId: device.id } });
      expect(link.status).toBe(204);
      const visible = await asUser.get("/devices");
      expectOk(visible);
      expect((visible.json as { id: number }[]).map((d) => d.id)).toEqual([device.id]);

      const own = await asUser.get(`/devices/${device.id}`);
      expectOk(own);

      const unlink = await client.delete("/permissions", { json: { userId: user.id, deviceId: device.id } });
      expect(unlink.status).toBe(204);
      expect((await asUser.get("/devices")).json).toEqual([]);

      // A user can't read a device they have no access to. Traccar answers 400 here, not 403 or 404.
      expect((await asUser.get(`/devices/${device.id}`)).status).toBe(400);
    } finally {
      await client.delete(`/devices/${device.id}`);
      await client.delete(`/users/${user.id}`);
    }
  });

  test("a standard user gets an empty user list", async () => {
    const { client } = await getAdmin();
    const password = crypto.randomUUID();
    const email = `${runId}-plain@example.test`;
    const user = (await client.post("/users", { json: { name: `${runId} plain`, email, password } })).json as { id: number };
    try {
      const asUser = new Client();
      expectOk(await asUser.post("/session", { form: { email, password } }));
      const res = await asUser.get("/users", { query: { all: true } });
      expectOk(res);
      expect(res.json).toEqual([]);
    } finally {
      await client.delete(`/users/${user.id}`);
    }
  });
});
