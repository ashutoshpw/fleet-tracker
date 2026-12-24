import { describe, expect, test } from "bun:test";
import { config, runId } from "../src/config";
import { expectContract, expectOk, getAdmin, sendOsmAnd } from "../src/session";

type Message = { devices?: { id: number }[]; positions?: { deviceId: number; latitude: number }[]; events?: unknown[] };

const socketUrl = () => `${config.apiUrl.replace(/^http/, "ws")}/api/socket`;

describe("WebSocket /api/socket", () => {
  test("pushes the device and its new position after a reading arrives", async () => {
    const { client } = await getAdmin();
    const uniqueId = `${runId}-ws`;
    const created = await client.post("/devices", { json: { name: `${runId} live`, uniqueId } });
    expectOk(created);
    const deviceId = (created.json as { id: number }).id;

    const ws = new WebSocket(socketUrl(), { headers: { Cookie: client.cookie ?? "" } } as unknown as string[]);
    try {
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

      // Wait for both the position and the device update; they can come in either order.
      const findPosition = () => messages.flatMap((m) => m.positions ?? []).find((p) => p.deviceId === deviceId);
      const findDevice = () => messages.flatMap((m) => m.devices ?? []).find((d) => d.id === deviceId);
      const until = Date.now() + 15000;
      while (Date.now() < until && !(findPosition() && findDevice())) await Bun.sleep(200);

      const position = findPosition();
      expect(position).toBeDefined();
      expect(position!.latitude).toBeCloseTo(lat, 6);
      expectContract("socket-position", position, "Position");

      const device = findDevice();
      expect(device).toBeDefined();
      expectContract("socket-device", device, "Device");
    } finally {
      ws.close();
      await client.delete(`/devices/${deviceId}`);
    }
  });

  test("refuses a connection without a session", async () => {
    const ws = new WebSocket(socketUrl());
    const outcome = await new Promise<string>((resolve) => {
      ws.onopen = () => resolve("open");
      ws.onerror = () => resolve("error");
      ws.onclose = () => resolve("closed");
      setTimeout(() => resolve("timeout"), 5000);
    });
    ws.close();
    expect(["error", "closed"]).toContain(outcome);
  });
});
