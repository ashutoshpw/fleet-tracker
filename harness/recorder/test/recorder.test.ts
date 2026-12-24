import { afterAll, beforeAll, describe, expect, test } from "bun:test";
import { mkdtempSync, readdirSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fromHex, toHex } from "../src/format";
import { proxyHttp, proxyTcp, proxyUdp } from "../src/proxy";
import { exchanges, readRecording, replay } from "../src/replay";
import { parseRoutes } from "../src/routes";
import { RecordingWriter } from "../src/writer";

const dir = mkdtempSync(join(tmpdir(), "fleet-recorder-"));
const writer = new RecordingWriter(dir);

// Stand-in device servers: the TCP one answers each message with "ack" + its first byte,
// the UDP one echoes, and the HTTP one acts like Traccar's OsmAnd endpoint.
const tcpServer = Bun.listen({
  hostname: "127.0.0.1",
  port: 0,
  socket: { data: (s, d) => void s.write(new Uint8Array([0x61, 0x63, 0x6b, d[0]!])) },
});
const udpServer = await Bun.udpSocket({
  hostname: "127.0.0.1",
  socket: { data: (s, d, port, addr) => void s.send(d, port, addr) },
});
const httpServer = Bun.serve({
  hostname: "127.0.0.1",
  port: 0,
  fetch: (req) => new Response(null, { status: new URL(req.url).searchParams.get("id") === "123" ? 200 : 400 }),
});

const [tcpRoute, udpRoute, httpRoute] = parseRoutes(
  `gt06=tcp:0->127.0.0.1:${tcpServer.port},h02=udp:0->127.0.0.1:${udpServer.port},osmand=http:0->127.0.0.1:${httpServer.port}`,
);
const tcpProxy = proxyTcp(tcpRoute!, writer, "127.0.0.1");
const udpProxy = await proxyUdp(udpRoute!, writer, "127.0.0.1");
const httpProxy = proxyHttp(httpRoute!, writer, "127.0.0.1");

afterAll(() => {
  tcpProxy.stop(true);
  udpProxy.close();
  httpProxy.stop(true);
  tcpServer.stop(true);
  udpServer.close();
  httpServer.stop(true);
  writer.close();
  rmSync(dir, { recursive: true, force: true });
});

const files = () =>
  readdirSync(dir, { recursive: true })
    .map(String)
    .filter((f) => f.endsWith(".jsonl"))
    .map((f) => join(dir, f));

describe("routes", () => {
  test("parses names, transports and targets", () => {
    expect(parseRoutes("osmand=http:5055->traccar:5055, tcp:5023->traccar:5023")).toEqual([
      { name: "osmand", transport: "http", listenPort: 5055, upstreamHost: "traccar", upstreamPort: 5055 },
      { name: "tcp-5023", transport: "tcp", listenPort: 5023, upstreamHost: "traccar", upstreamPort: 5023 },
    ]);
    expect(() => parseRoutes("tcp:5023")).toThrow();
  });
});

describe("record and replay", () => {
  beforeAll(async () => {
    // A TCP device sends two messages and waits for each answer.
    let answers = "";
    const device = await Bun.connect({
      hostname: "127.0.0.1",
      port: tcpProxy.port,
      socket: { data: (_s, d) => void (answers += toHex(d)) },
    });
    for (const msg of ["78780d01", "7878ff02"]) {
      const before = answers.length;
      device.write(fromHex(msg));
      while (answers.length === before) await Bun.sleep(10);
    }
    device.end();
    expect(answers).toBe("61636b7861636b78");

    // A UDP device sends one datagram.
    let echoed = "";
    const udpDevice = await Bun.udpSocket({ socket: { data: (_s, d) => void (echoed += toHex(d)) } });
    udpDevice.send(fromHex("2a48512c"), udpProxy.port, "127.0.0.1");
    while (!echoed) await Bun.sleep(10);
    udpDevice.close();
    expect(echoed).toBe("2a48512c");

    // A phone app posts OsmAnd readings, one for a known device and one for an unknown one.
    expect((await fetch(`http://127.0.0.1:${httpProxy.port}/?id=123&lat=1&lon=2`, { method: "POST" })).status).toBe(200);
    expect((await fetch(`http://127.0.0.1:${httpProxy.port}/?id=999&lat=1&lon=2`, { method: "POST" })).status).toBe(400);
    await Bun.sleep(150);
  });

  test("writes one file per route and day", () => {
    const names = files().map((f) => f.slice(dir.length + 1).split("/")[0]).sort();
    expect(names).toEqual(["gt06", "h02", "osmand"]);
  });

  test("keeps each TCP message with the answer that followed it", () => {
    const tcp = readRecording(files()).filter((e) => e.route === "gt06");
    expect(exchanges(tcp)).toEqual([
      { send: "78780d01", expect: "61636b78" },
      { send: "7878ff02", expect: "61636b78" },
    ]);
    expect(tcp.filter((e) => e.t === "close")).toHaveLength(1);
  });

  test("records HTTP requests without tunnel or proxy headers", () => {
    const http = readRecording(files()).filter((e) => e.t === "http");
    expect(http.map((e) => (e.t === "http" ? [e.path, e.status] : []))).toEqual([
      ["/?id=123&lat=1&lon=2", 200],
      ["/?id=999&lat=1&lon=2", 400],
    ]);
    for (const e of http) if (e.t === "http") expect(e.headers.host).toBeUndefined();
  });

  test("replays everything against the same servers and matches", async () => {
    const results = await replay(readRecording(files()), {
      host: "127.0.0.1",
      ports: { gt06: tcpServer.port, h02: udpServer.port!, osmand: httpServer.port! },
      replyTimeoutMs: 1000,
    });
    expect(results.filter((r) => !r.match)).toEqual([]);
    expect(results.map((r) => r.transport).sort()).toEqual(["http", "http", "tcp", "udp"]);
  });

  test("reports a server that answers differently", async () => {
    const other = Bun.listen({ hostname: "127.0.0.1", port: 0, socket: { data: (s) => void s.write(new Uint8Array([0x6e, 0x6f])) } });
    try {
      const results = await replay(readRecording(files()).filter((e) => e.route === "gt06"), {
        host: "127.0.0.1",
        ports: { gt06: other.port },
        replyTimeoutMs: 300,
      });
      expect(results).toHaveLength(1);
      expect(results[0]!.match).toBe(false);
      expect(results[0]!.detail).toContain("expected answer 61636b78");
    } finally {
      other.stop(true);
    }
  });
});
