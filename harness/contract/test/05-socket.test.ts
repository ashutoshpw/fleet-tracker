import { describe, expect, test } from "bun:test";
import { config, runId } from "../src/config";
import { expectContract, expectOk, getAdmin, sendOsmAnd } from "../src/session";

type Message = { devices?: unknown[]; positions?: { deviceId: number; latitude: number }[]; events?: unknown[] };

describe("WebSocket /api/socket", () => {
  test("pushes the device and its new position after a reading arrives", async () => {
    const { client } = await getAdmin();
    const uniqueId = `${runId}-ws`;
    const created = await client.post("/devices", { json: { name: `${runId} live`, uniqueId } });
    expectOk(created);
    const deviceId = (created.json as { id: number }).id;

    const url = `${config.apiUrl.replace(/^http/, "ws")}/api/socket`;
    const ws = new WebSocket(url, { headers: { Cookie: client.cookie ?? "" } } as unknown as string[]);
    const messages: Message[] = [];
    const opened = new Promise<void>((resolve, reject) => {
      ws.onopen = () => resolve();
      ws.onerror = () => reject(new Error("socket error"));
    });
    ws.onmessage = (event) => {
      const data = String(event.data);
      if (data !== "{}") messages.push(JSON.parse(data) as Message);
    };
    await opened;

    const lat = 12.9716;
    expect(await sendOsmAnd(uniqueId, { lat, lon: 77.5946, timestamp: Math.floor(Date.now() / 1000), speed: 5, batt: 50 })).toBe(200);

    const until = Date.now() + 15000;
    let position: Message["positions"] extends (infer T)[] | undefined ? T : never;
    position = undefined as never;
    while (Date.now() < until && !position) {
      position = messages.flatMap((m) => m.positions ?? []).find((p) => p.deviceId === deviceId) as typeof position;
      if (!position) await Bun.sleep(200);
    }
    ws.close();

    expect(position).toBeDefined();
    expect(position!.latitude).toBeCloseTo(lat, 6);
    expectContract("socket-position", position, "Position");

    const device = messages.flatMap((m) => (m.devices ?? []) as { id: number }[]).find((d) => d.id === deviceId);
    expect(device).toBeDefined();
    expectContract("socket-device", device, "Device");

    await client.delete(`/devices/${deviceId}`);
  });

  test("refuses a connection without a session", async () => {
    const url = `${config.apiUrl.replace(/^http/, "ws")}/api/socket`;
    const ws = new WebSocket(url);
    const outcome = await new Promise<string>((resolve) => {
      ws.onopen = () => resolve("open");
      ws.onerror = () => resolve("error");
      ws.onclose = () => resolve("closed");
      setTimeout(() => resolve("timeout"), 5000);
    });
    ws.close();
    expect(outcome).not.toBe("open");
  });
});
