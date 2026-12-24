import { afterAll, beforeAll, describe, expect, test } from "bun:test";
import { runId } from "../src/config";
import { expectContract, expectOk, getAdmin, sendOsmAnd, waitFor } from "../src/session";

const uniqueId = `${runId}-pos`;
let deviceId = 0;
const start = new Date(Date.now() - 10 * 60_000);
const readings = [0, 1, 2, 3].map((i) => ({
  timestamp: Math.floor(start.getTime() / 1000) + i * 60,
  lat: 28.6139 + i * 0.001,
  lon: 77.209 + i * 0.001,
  speed: i === 0 ? 0 : 19.43844,
  bearing: 45,
  altitude: 216.5,
  accuracy: 4.5,
  batt: 81 - i,
  charge: false,
}));

const range = () => ({
  from: new Date(start.getTime() - 60_000).toISOString(),
  to: new Date(Date.now() + 60_000).toISOString(),
});

beforeAll(async () => {
  const { client } = await getAdmin();
  const device = await client.post("/devices", { json: { name: `${runId} phone`, uniqueId } });
  expectOk(device);
  deviceId = (device.json as { id: number }).id;
  for (const r of readings) expect(await sendOsmAnd(uniqueId, r)).toBe(200);
  await waitFor("positions to be stored", async () => {
    const res = await client.get("/positions", { query: { deviceId, ...range() } });
    return (res.json as unknown[] | undefined)?.length === readings.length ? true : undefined;
  });
});

afterAll(async () => {
  if (!deviceId) return;
  const { client } = await getAdmin();
  await client.delete(`/devices/${deviceId}`);
});

describe("positions and reports", () => {
  test("an unknown device gets 400 from the OsmAnd endpoint", async () => {
    expect(await sendOsmAnd(`${runId}-nobody`, { lat: 1, lon: 1, timestamp: Math.floor(Date.now() / 1000) })).toBe(400);
  });

  test("GET /positions returns the latest position", async () => {
    const { client } = await getAdmin();
    const res = await client.get("/positions", { query: { deviceId } });
    expectOk(res);
    expectContract("position-latest", res.json, "Position", res);
    const [latest] = res.json as { latitude: number; speed: number; protocol: string; attributes: Record<string, unknown> }[];
    expect(latest!.latitude).toBeCloseTo(readings[3]!.lat, 6);
    expect(latest!.speed).toBeCloseTo(19.43844, 4);
    expect(latest!.protocol).toBe("osmand");
    expect(latest!.attributes.batteryLevel).toBe(78);
  });

  test("GET /positions with a time range returns the history in order", async () => {
    const { client } = await getAdmin();
    const res = await client.get("/positions", { query: { deviceId, ...range() } });
    expectOk(res);
    const list = res.json as { fixTime: string }[];
    expect(list.map((p) => p.fixTime)).toEqual([...list.map((p) => p.fixTime)].sort());
  });

  test("the device shows its last position", async () => {
    const { client } = await getAdmin();
    const res = await client.get(`/devices/${deviceId}`);
    expectOk(res);
    expectContract("device-with-position", res.json, "Device", res);
    const device = res.json as { positionId: number | null; lastUpdate: string | null };
    expect(device.positionId).not.toBeNull();
    expect(device.lastUpdate).not.toBeNull();
  });

  for (const report of ["route", "events", "summary", "trips", "stops", "combined"] as const) {
    test(`GET /reports/${report} as JSON`, async () => {
      const { client } = await getAdmin();
      const res = await client.get(`/reports/${report}`, { query: { deviceId, ...range() } });
      expectOk(res);
      expectContract(`report-${report}`, res.json, undefined, res);
    });
  }

  // Stock Traccar ships with Excel reports switched off and answers 400 until they are turned on.
  test("GET /reports/route/xlsx is refused with the default config", async () => {
    const { client } = await getAdmin();
    const res = await client.get("/reports/route/xlsx", {
      query: { deviceId, ...range() },
      headers: { Accept: "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet" },
    });
    expect(res.status).toBe(400);
  });

  for (const format of ["csv", "gpx", "kml"] as const) {
    test(`GET /positions/${format}`, async () => {
      const { client } = await getAdmin();
      const res = await client.get(`/positions/${format}`, { query: { deviceId, ...range() }, headers: { Accept: "*/*" } });
      expect(res.status).toBe(200);
      expect(res.text.length).toBeGreaterThan(0);
    });
  }

  test("GET /statistics", async () => {
    const { client } = await getAdmin();
    const res = await client.get("/statistics", { query: range() });
    expectOk(res);
    expectContract("statistics", res.json, "Statistics", res);
  });
});
