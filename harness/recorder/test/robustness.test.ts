import { afterAll, describe, expect, test } from "bun:test";
import { existsSync, mkdirSync, mkdtempSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import type { Socket } from "bun";
import { fromHex, keepHeaders, toHex, type RecordedEvent } from "../src/format";
import { Pipe, proxyHttp, proxyTcp, proxyUdp } from "../src/proxy";
import { readRecording, replay } from "../src/replay";
import { pruneRecordings, retentionDays } from "../src/retention";
import { parseRoutes } from "../src/routes";
import { RecordingWriter } from "../src/writer";

const dirs: string[] = [];
const tempDir = () => {
  const d = mkdtempSync(join(tmpdir(), "fleet-recorder-"));
  dirs.push(d);
  return d;
};
afterAll(() => {
  for (const d of dirs) rmSync(d, { recursive: true, force: true });
});

const recorded = (dir: string) =>
  readRecording(
    readdirSync(dir, { recursive: true })
      .map(String)
      .filter((f) => f.endsWith(".jsonl"))
      .map((f) => join(dir, f)),
  );

const waitFor = async (check: () => boolean, ms = 2000) => {
  const deadline = Date.now() + ms;
  while (!check() && Date.now() < deadline) await Bun.sleep(10);
  return check();
};

/** A port that nothing listens on: listen, note the port, stop. */
const freePort = () => {
  const l = Bun.listen({ hostname: "127.0.0.1", port: 0, socket: { data() {} } });
  const port = l.port;
  l.stop(true);
  return port;
};

describe("UDP", () => {
  test("forwards to an upstream given by name, such as localhost", async () => {
    const dir = tempDir();
    const writer = new RecordingWriter(dir);
    const server = await Bun.udpSocket({
      hostname: "127.0.0.1",
      socket: { data: (s, d, port, addr) => void s.send(d, port, addr) },
    });
    const proxy = await proxyUdp(parseRoutes(`h02=udp:0->localhost:${server.port}`)[0]!, writer, "127.0.0.1");
    let echoed = "";
    const device = await Bun.udpSocket({ socket: { data: (_s, d) => void (echoed += toHex(d)) } });
    try {
      device.send(fromHex("2a48512c"), proxy.port, "127.0.0.1");
      expect(await waitFor(() => echoed === "2a48512c")).toBe(true);
    } finally {
      device.close();
      proxy.close();
      server.close();
      writer.close();
    }
  });

  test("a burst from a new device address shares one upstream socket", async () => {
    const dir = tempDir();
    const writer = new RecordingWriter(dir);
    const sources = new Set<string>();
    let got = 0;
    const server = await Bun.udpSocket({
      hostname: "127.0.0.1",
      socket: {
        data: (s, d, port, addr) => {
          sources.add(`${addr}:${port}`);
          got++;
          s.send(d, port, addr);
        },
      },
    });
    const proxy = await proxyUdp(parseRoutes(`burst=udp:0->127.0.0.1:${server.port}`)[0]!, writer, "127.0.0.1");
    let answers = 0;
    const device = await Bun.udpSocket({ socket: { data: () => void answers++ } });
    try {
      for (let i = 0; i < 5; i++) device.send(new Uint8Array([i]), proxy.port, "127.0.0.1");
      expect(await waitFor(() => answers === 5)).toBe(true);
      expect(got).toBe(5);
      expect(sources.size).toBe(1);
      expect(recorded(dir).filter((e) => e.t === "open")).toHaveLength(1);
    } finally {
      device.close();
      proxy.close();
      server.close();
      writer.close();
    }
  });
});

describe("HTTP", () => {
  test("answers a plain 502 when the upstream is down, and records the same answer", async () => {
    const dir = tempDir();
    const writer = new RecordingWriter(dir);
    const proxy = proxyHttp(parseRoutes(`osmand=http:0->127.0.0.1:${freePort()}`)[0]!, writer, "127.0.0.1");
    try {
      const res = await fetch(`http://127.0.0.1:${proxy.port}/?id=123&lat=1&lon=2`, { method: "POST" });
      const text = await res.text();
      expect(res.status).toBe(502);
      expect(text).toBe("Bad Gateway\n");
      expect(text).not.toContain(" at ");
      expect(res.headers.get("content-type")).toStartWith("text/plain");
      const [e] = recorded(dir);
      expect(e?.t).toBe("http");
      if (e?.t === "http") {
        expect(e.status).toBe(502);
        expect(e.responseHex).toBe(toHex(new TextEncoder().encode(text)));
      }
    } finally {
      proxy.stop(true);
      writer.close();
    }
  });

  test("drops tunnel, proxy and auth headers", () => {
    const kept = keepHeaders(
      new Headers({
        "User-Agent": "Fleet/1.0",
        "Content-Type": "application/x-www-form-urlencoded",
        "CF-Connecting-IP": "203.0.113.9",
        "CF-Access-Jwt-Assertion": "secret",
        "Cf-Access-Client-Id": "secret",
        "cf-worker": "w3dev.app",
        "X-Forwarded-For": "203.0.113.9",
        "X-Forwarded-Host": "fleet-osmand.w3dev.app",
        Forwarded: "for=203.0.113.9",
        "True-Client-IP": "203.0.113.9",
        Authorization: "Basic secret",
        Cookie: "CF_Authorization=secret",
      }),
    );
    expect(kept).toEqual({ "content-type": "application/x-www-form-urlencoded", "user-agent": "Fleet/1.0" });
  });
});

describe("TCP", () => {
  test("a message sent just before the device hangs up still reaches the server", async () => {
    const dir = tempDir();
    const writer = new RecordingWriter(dir);
    let got = "";
    let serverClosed = false;
    const server = Bun.listen({
      hostname: "127.0.0.1",
      port: 0,
      socket: { data: (_s, d) => void (got += toHex(d)), close: () => void (serverClosed = true) },
    });
    const proxy = proxyTcp(parseRoutes(`gt06=tcp:0->127.0.0.1:${server.port}`)[0]!, writer, "127.0.0.1");
    try {
      const device = await Bun.connect({ hostname: "127.0.0.1", port: proxy.port, socket: { data() {} } });
      device.write(fromHex("78780d01"));
      device.end();
      expect(await waitFor(() => got === "78780d01" && serverClosed)).toBe(true);
    } finally {
      proxy.stop(true);
      server.stop(true);
      writer.close();
    }
  });

  test("Pipe drops what a closed socket can't take, and gives up on a peer that never reads", () => {
    let writes = 0;
    const closed = { write: () => (writes++, -1), end() {} } as unknown as Socket<unknown>;
    const pipe = new Pipe();
    pipe.target = closed;
    pipe.write(new Uint8Array([1, 2, 3]));
    pipe.write(new Uint8Array([4]));
    pipe.flush();
    // The first write saw -1; nothing was queued or retried after it.
    expect(writes).toBe(1);

    let overflowed = false;
    const stuck = { write: () => 0, end() {} } as unknown as Socket<unknown>;
    const capped = new Pipe(() => void (overflowed = true), 8);
    capped.target = stuck;
    capped.write(new Uint8Array(4));
    expect(overflowed).toBe(false);
    capped.write(new Uint8Array(5));
    expect(overflowed).toBe(true);
  });
});

describe("retention", () => {
  test("deletes day files older than the retention period and keeps the rest", () => {
    const dir = tempDir();
    const now = Date.parse("2026-12-24T12:00:00Z");
    const names = ["2026-12-24.jsonl", "2026-12-10.jsonl", "2026-12-09.jsonl", "2026-01-01.jsonl", "notes.txt"];
    for (const route of ["osmand", "gt06"]) {
      mkdirSync(join(dir, route));
      for (const n of names) writeFileSync(join(dir, route, n), "");
    }
    const deleted = pruneRecordings(dir, 14, now);
    expect(deleted).toHaveLength(4);
    for (const route of ["osmand", "gt06"]) {
      expect(readdirSync(join(dir, route)).sort()).toEqual(["2026-12-10.jsonl", "2026-12-24.jsonl", "notes.txt"]);
    }
    expect(pruneRecordings(dir, 0, now)).toEqual([]);
    expect(existsSync(join(dir, "gt06", "2026-12-10.jsonl"))).toBe(true);
    expect(pruneRecordings(join(dir, "missing"), 14, now)).toEqual([]);
  });

  test("reads RECORDER_RETENTION_DAYS", () => {
    expect(retentionDays(undefined)).toBe(14);
    expect(retentionDays("")).toBe(14);
    expect(retentionDays("30")).toBe(30);
    expect(retentionDays("0")).toBe(0);
    expect(() => retentionDays("two weeks")).toThrow();
    expect(() => retentionDays("-1")).toThrow();
  });
});

describe("replay", () => {
  const tcpConversation = (conn: string, steps: [string, string][]): RecordedEvent[] => {
    const events: RecordedEvent[] = [{ t: "open", ts: 1, conn, route: "gt06", transport: "tcp" }];
    for (const [send, answer] of steps) {
      events.push({ t: "data", ts: 2, conn, route: "gt06", dir: "in", hex: send });
      if (answer) events.push({ t: "data", ts: 3, conn, route: "gt06", dir: "out", hex: answer });
    }
    return events;
  };

  test("a refused connection is a mismatch, and the other conversations still run", async () => {
    const port = freePort();
    const results = await replay(
      [
        ...tcpConversation("a", [["01", "02"]]),
        { t: "http", ts: 5, conn: "b", route: "osmand", method: "POST", path: "/?id=1", headers: {}, bodyHex: "", status: 200, responseHex: "", ms: 1 },
      ],
      { host: "127.0.0.1", ports: { gt06: port, osmand: port }, replyTimeoutMs: 200 },
    );
    expect(results).toHaveLength(2);
    expect(results.every((r) => !r.match)).toBe(true);
    expect(results.every((r) => r.detail?.startsWith("couldn't replay"))).toBe(true);
  });

  test("a late answer to a message that had none counts against that message", async () => {
    // Answers only the first message, 150 ms late.
    const server = Bun.listen({
      hostname: "127.0.0.1",
      port: 0,
      socket: {
        data(s, d) {
          if (d[0] === 0x01) setTimeout(() => s.write(new Uint8Array([0xaa])), 150);
          else if (d[0] === 0x02) s.write(new Uint8Array([0xbb]));
        },
      },
    });
    try {
      const results = await replay(tcpConversation("c", [["01", ""], ["02", "bb"]]), {
        host: "127.0.0.1",
        ports: { gt06: server.port },
        quietMs: 300,
      });
      expect(results[0]!.match).toBe(false);
      expect(results[0]!.detail).toBe("message 1: expected answer (none), got aa");
    } finally {
      server.stop(true);
    }
  });

  test("sends a large message whole", async () => {
    let got = 0;
    const big = "ab".repeat(4 * 1024 * 1024);
    const server = Bun.listen({
      hostname: "127.0.0.1",
      port: 0,
      socket: {
        data(s, d) {
          got += d.length;
          if (got === big.length / 2) s.write(new Uint8Array([0x01]));
        },
      },
    });
    try {
      const results = await replay(tcpConversation("d", [[big, "01"]]), {
        host: "127.0.0.1",
        ports: { gt06: server.port },
        replyTimeoutMs: 5000,
      });
      expect(results[0]!.detail).toBeUndefined();
      expect(got).toBe(big.length / 2);
    } finally {
      server.stop(true);
    }
  });
});
