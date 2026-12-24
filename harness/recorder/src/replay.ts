import { readFileSync } from "node:fs";
import { fromHex, toHex, type RecordedEvent } from "./format";

export interface ReplayTarget {
  host: string;
  /** Maps a recorded route name to the port to send it to. Unlisted routes go to defaultPort. */
  ports: Record<string, number>;
  defaultPort?: number;
  /** For HTTP routes: base URL such as https://fleet-osmand.example.com. Overrides host and port. */
  httpBase?: Record<string, string>;
  /** How long to wait for the server's answer to each device message. */
  replyTimeoutMs?: number;
}

export interface ConnResult {
  conn: string;
  route: string;
  transport: "tcp" | "udp" | "http";
  match: boolean;
  /** What differed from the recording, if anything. */
  detail?: string;
}

export function readRecording(files: string[]): RecordedEvent[] {
  const events: RecordedEvent[] = [];
  for (const file of files) {
    for (const line of readFileSync(file, "utf8").split("\n")) {
      if (line.trim()) events.push(JSON.parse(line) as RecordedEvent);
    }
  }
  return events.sort((a, b) => a.ts - b.ts);
}

/** Splits a recording into conversations, each with its device messages and the answers that followed. */
export function conversations(events: RecordedEvent[]) {
  const byConn = new Map<string, RecordedEvent[]>();
  for (const e of events) {
    const list = byConn.get(e.conn) ?? [];
    list.push(e);
    byConn.set(e.conn, list);
  }
  return [...byConn.values()];
}

/** Device messages in order, each paired with the server bytes that came back before the next one. */
export function exchanges(events: RecordedEvent[]): { send: string; expect: string }[] {
  const out: { send: string; expect: string }[] = [];
  for (const e of events) {
    if (e.t !== "data") continue;
    if (e.dir === "in") out.push({ send: e.hex, expect: "" });
    else if (out.length) out[out.length - 1]!.expect += e.hex;
  }
  return out;
}

function portFor(route: string, target: ReplayTarget): number {
  const port = target.ports[route] ?? target.defaultPort;
  if (!port) throw new Error(`No target port for route ${route}; pass --port ${route}=<port>`);
  return port;
}

async function replayTcp(events: RecordedEvent[], route: string, target: ReplayTarget): Promise<string | undefined> {
  const steps = exchanges(events);
  let received = "";
  let notify: (() => void) | undefined;
  const socket = await Bun.connect({
    hostname: target.host,
    port: portFor(route, target),
    socket: {
      data(_s, data) {
        received += toHex(data);
        notify?.();
      },
    },
  });
  try {
    for (const [i, step] of steps.entries()) {
      received = "";
      socket.write(fromHex(step.send));
      const deadline = Date.now() + (target.replyTimeoutMs ?? 2000);
      // Wait for as many answer bytes as the recording has, or a quiet moment if it had none.
      while (received.length < step.expect.length && Date.now() < deadline) {
        await new Promise<void>((r) => {
          notify = r;
          setTimeout(r, 50);
        });
      }
      if (!step.expect) await Bun.sleep(100);
      if (received !== step.expect) {
        return `message ${i + 1}: expected answer ${step.expect || "(none)"}, got ${received || "(none)"}`;
      }
    }
  } finally {
    socket.end();
  }
  return undefined;
}

async function replayUdp(events: RecordedEvent[], route: string, target: ReplayTarget): Promise<string | undefined> {
  const steps = exchanges(events);
  let received = "";
  const socket = await Bun.udpSocket({
    socket: {
      data(_s, data) {
        received += toHex(data);
      },
    },
  });
  try {
    for (const [i, step] of steps.entries()) {
      received = "";
      socket.send(fromHex(step.send), portFor(route, target), target.host);
      const deadline = Date.now() + (target.replyTimeoutMs ?? 2000);
      while (received.length < step.expect.length && Date.now() < deadline) await Bun.sleep(20);
      if (!step.expect) await Bun.sleep(100);
      if (received !== step.expect) {
        return `datagram ${i + 1}: expected answer ${step.expect || "(none)"}, got ${received || "(none)"}`;
      }
    }
  } finally {
    socket.close();
  }
  return undefined;
}

async function replayHttp(e: Extract<RecordedEvent, { t: "http" }>, target: ReplayTarget): Promise<string | undefined> {
  const base = target.httpBase?.[e.route] ?? `http://${target.host}:${portFor(e.route, target)}`;
  const body = fromHex(e.bodyHex);
  const res = await fetch(`${base.replace(/\/+$/, "")}${e.path}`, {
    method: e.method,
    headers: e.headers,
    body: body.length && e.method !== "GET" && e.method !== "HEAD" ? body : undefined,
    redirect: "manual",
  });
  await res.arrayBuffer();
  return res.status === e.status ? undefined : `expected HTTP ${e.status}, got ${res.status}`;
}

/** Sends a recording to another server and compares its answers with the recorded ones. */
export async function replay(events: RecordedEvent[], target: ReplayTarget): Promise<ConnResult[]> {
  const results: ConnResult[] = [];
  for (const conv of conversations(events)) {
    const first = conv[0]!;
    if (first.t === "http") {
      for (const e of conv) {
        if (e.t !== "http") continue;
        const detail = await replayHttp(e, target);
        results.push({ conn: e.conn, route: e.route, transport: "http", match: !detail, detail });
      }
      continue;
    }
    const open = conv.find((e) => e.t === "open");
    const transport = open?.t === "open" ? open.transport : "tcp";
    const detail =
      transport === "udp" ? await replayUdp(conv, first.route, target) : await replayTcp(conv, first.route, target);
    results.push({ conn: first.conn, route: first.route, transport, match: !detail, detail });
  }
  return results;
}
