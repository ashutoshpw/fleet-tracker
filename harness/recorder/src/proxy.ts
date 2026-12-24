import type { Socket, TCPSocketListener, udp } from "bun";
import { isIP } from "node:net";
import { keepHeaders, toHex } from "./format";
import { HostResolver } from "./resolve";
import type { Route } from "./routes";
import type { RecordingWriter } from "./writer";

type UDPSocket = udp.Socket<"buffer">;

let counter = 0;
const newConn = (route: Route) => `${route.name}-${Date.now().toString(36)}-${(counter++).toString(36)}`;

/** Most a pipe holds for a peer that isn't reading, before the connection is dropped. */
export const PIPE_LIMIT_BYTES = 4 * 1024 * 1024;

/** Buffers writes until the other side is connected and can take them, and ends it once everything is sent. */
export class Pipe {
  private pending: Uint8Array[] = [];
  private pendingBytes = 0;
  private ending = false;
  private dead = false;
  target: Socket<unknown> | undefined;

  constructor(
    private readonly onOverflow: () => void = () => {},
    private readonly limit = PIPE_LIMIT_BYTES,
  ) {}

  write(data: Uint8Array) {
    if (this.dead || this.ending) return;
    if (!this.target || this.pending.length) {
      this.queue(data.slice());
      return;
    }
    const n = this.target.write(data);
    if (n < 0) return this.kill();
    if (n < data.length) this.queue(data.slice(n));
  }

  flush() {
    while (!this.dead && this.target && this.pending.length) {
      const chunk = this.pending[0]!;
      const n = this.target.write(chunk);
      if (n < 0) return this.kill();
      this.pendingBytes -= n;
      if (n < chunk.length) {
        this.pending[0] = chunk.slice(n);
        return;
      }
      this.pending.shift();
    }
    if (this.ending && !this.pending.length) this.target?.end();
  }

  /** Ends the target after whatever is still queued has been written. */
  end() {
    if (this.ending) return;
    this.ending = true;
    if (this.target && !this.pending.length) this.target.end();
  }

  private queue(chunk: Uint8Array) {
    this.pending.push(chunk);
    this.pendingBytes += chunk.length;
    if (this.pendingBytes > this.limit) {
      this.kill();
      this.onOverflow();
    }
  }

  /** The target is closed or shutting down: what's queued can't be delivered. */
  private kill() {
    this.dead = true;
    this.pending = [];
    this.pendingBytes = 0;
  }
}

interface TcpState {
  conn: string;
  toUpstream: Pipe;
  toDevice: Pipe;
  upstream?: Socket<unknown>;
  closed: boolean;
}

export function proxyTcp(route: Route, writer: RecordingWriter, hostname = "0.0.0.0"): TCPSocketListener<TcpState> {
  const closeOnce = (state: TcpState, by: "device" | "server") => {
    if (state.closed) return;
    state.closed = true;
    writer.write({ t: "close", ts: Date.now(), conn: state.conn, route: route.name, by });
  };
  return Bun.listen<TcpState>({
    hostname,
    port: route.listenPort,
    socket: {
      open(device) {
        const abort = () => {
          device.terminate();
          state.upstream?.terminate();
        };
        const state: TcpState = {
          conn: newConn(route),
          toUpstream: new Pipe(abort),
          toDevice: new Pipe(abort),
          closed: false,
        };
        device.data = state;
        state.toDevice.target = device as unknown as Socket<unknown>;
        writer.write({ t: "open", ts: Date.now(), conn: state.conn, route: route.name, transport: "tcp" });
        Bun.connect({
          hostname: route.upstreamHost,
          port: route.upstreamPort,
          socket: {
            open(up) {
              state.upstream = up as unknown as Socket<unknown>;
              state.toUpstream.target = state.upstream;
              // Sends what the device managed to send, and ends at once if it has already hung up.
              state.toUpstream.flush();
            },
            data(_up, data) {
              writer.write({ t: "data", ts: Date.now(), conn: state.conn, route: route.name, dir: "out", hex: toHex(data) });
              state.toDevice.write(data);
            },
            drain() {
              state.toUpstream.flush();
            },
            close() {
              closeOnce(state, "server");
              state.toDevice.end();
            },
            error() {
              state.toDevice.end();
            },
          },
        }).catch(() => {
          closeOnce(state, "server");
          device.end();
        });
      },
      data(device, data) {
        const state = device.data;
        writer.write({ t: "data", ts: Date.now(), conn: state.conn, route: route.name, dir: "in", hex: toHex(data) });
        state.toUpstream.write(data);
      },
      drain(device) {
        device.data.toDevice.flush();
      },
      close(device) {
        const state = device.data;
        closeOnce(state, "device");
        state.toUpstream.end();
      },
      error(device) {
        device.data?.toUpstream.end();
      },
    },
  });
}

interface Flow {
  conn: string;
  /** Set synchronously on the first datagram, so a burst from a new address shares one upstream socket. */
  upstream: Promise<UDPSocket>;
  lastSeen: number;
}

/** Proxies UDP, with one upstream socket per device address so replies find their way back. */
export async function proxyUdp(
  route: Route,
  writer: RecordingWriter,
  hostname = "0.0.0.0",
  idleMs = 120_000,
  resolveEveryMs = 30_000,
) {
  const flows = new Map<string, Flow>();
  // Bun's UDP send() needs an IP address, not a name such as "traccar".
  const upstreamIp = new HostResolver(route.upstreamHost, resolveEveryMs);
  await upstreamIp.start();
  const forward = (upstream: UDPSocket, buf: Uint8Array) => {
    const ip = upstreamIp.address;
    if (!ip) {
      void upstreamIp.refresh();
      console.warn(`${route.name}: dropped a datagram, ${route.upstreamHost} has no address yet`);
      return;
    }
    try {
      upstream.send(buf, route.upstreamPort, ip);
    } catch (err) {
      console.warn(`${route.name}: send to ${ip} failed: ${err instanceof Error ? err.message : String(err)}`);
      void upstreamIp.refresh();
    }
  };
  const listener = await Bun.udpSocket({
    hostname,
    port: route.listenPort,
    socket: {
      data(sock, buf, port, address) {
        const key = `${address}:${port}`;
        let flow = flows.get(key);
        if (!flow) {
          const conn = newConn(route);
          writer.write({ t: "open", ts: Date.now(), conn, route: route.name, transport: "udp" });
          const upstream = Bun.udpSocket({
            hostname: isIP(upstreamIp.address ?? "") === 6 ? "::" : "0.0.0.0",
            socket: {
              data(_u, reply) {
                writer.write({ t: "data", ts: Date.now(), conn, route: route.name, dir: "out", hex: toHex(reply) });
                sock.send(reply, port, address);
              },
            },
          });
          flow = { conn, upstream, lastSeen: Date.now() };
          flows.set(key, flow);
          upstream.catch((err: unknown) => {
            console.warn(`${route.name}: can't open an upstream socket: ${err instanceof Error ? err.message : String(err)}`);
            if (flows.get(key) === flow) flows.delete(key);
          });
        }
        flow.lastSeen = Date.now();
        writer.write({ t: "data", ts: Date.now(), conn: flow.conn, route: route.name, dir: "in", hex: toHex(buf) });
        const copy = buf.slice();
        // Promise callbacks run in the order they were added, so datagrams keep their order.
        flow.upstream.then((u) => forward(u, copy), () => {});
      },
    },
  });
  const sweep = setInterval(() => {
    const now = Date.now();
    for (const [key, flow] of flows) {
      if (now - flow.lastSeen > idleMs) {
        writer.write({ t: "close", ts: now, conn: flow.conn, route: route.name, by: "device" });
        flow.upstream.then((u) => u.close(), () => {});
        flows.delete(key);
      }
    }
  }, Math.min(idleMs, 10_000));
  return {
    port: listener.port,
    close() {
      clearInterval(sweep);
      upstreamIp.stop();
      for (const flow of flows.values()) flow.upstream.then((u) => u.close(), () => {});
      listener.close();
    },
  };
}

/** What a device gets when the upstream can't be reached. The recording keeps the same answer. */
const BAD_GATEWAY = new TextEncoder().encode("Bad Gateway\n");

/** Proxies HTTP device protocols such as OsmAnd, recording each request and its answer. */
export function proxyHttp(route: Route, writer: RecordingWriter, hostname = "0.0.0.0") {
  return Bun.serve({
    hostname,
    port: route.listenPort,
    // Never Bun's development error page: it would show the device a stack trace.
    development: false,
    async fetch(req) {
      const url = new URL(req.url);
      const started = Date.now();
      let body = new Uint8Array();
      let status = 502;
      let response: Uint8Array<ArrayBuffer> = BAD_GATEWAY;
      let responseHeaders = new Headers({ "content-type": "text/plain; charset=utf-8" });
      try {
        body = new Uint8Array(await req.arrayBuffer());
        const headers = new Headers(req.headers);
        headers.delete("host");
        const res = await fetch(`http://${route.upstreamHost}:${route.upstreamPort}${url.pathname}${url.search}`, {
          method: req.method,
          headers,
          body: body.length && req.method !== "GET" && req.method !== "HEAD" ? body : undefined,
          redirect: "manual",
        });
        const answer = new Uint8Array(await res.arrayBuffer());
        status = res.status;
        response = answer;
        responseHeaders = new Headers(res.headers);
        responseHeaders.delete("content-length");
        responseHeaders.delete("content-encoding");
      } catch (err) {
        console.warn(`${route.name}: upstream failed: ${err instanceof Error ? err.message : String(err)}`);
        status = 502;
        response = BAD_GATEWAY;
        responseHeaders = new Headers({ "content-type": "text/plain; charset=utf-8" });
      }
      writer.write({
        t: "http",
        ts: started,
        conn: newConn(route),
        route: route.name,
        method: req.method,
        path: `${url.pathname}${url.search}`,
        headers: keepHeaders(req.headers),
        bodyHex: toHex(body),
        status,
        responseHex: toHex(response),
        ms: Date.now() - started,
      });
      return new Response(response, { status, headers: responseHeaders });
    },
    // Only reached if the recorder itself fails, for example when the recordings disk is full.
    error() {
      return new Response("Internal Server Error\n", { status: 500, headers: { "content-type": "text/plain; charset=utf-8" } });
    },
  });
}
