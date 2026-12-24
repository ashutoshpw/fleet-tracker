import type { Socket, TCPSocketListener, udp } from "bun";

type UDPSocket = udp.Socket<"buffer">;
import { keepHeaders, toHex } from "./format";
import type { Route } from "./routes";
import type { RecordingWriter } from "./writer";

let counter = 0;
const newConn = (route: Route) => `${route.name}-${Date.now().toString(36)}-${(counter++).toString(36)}`;

/** Buffers writes until the other side is connected and can take them. */
class Pipe {
  private pending: Uint8Array[] = [];
  target: Socket<unknown> | undefined;

  write(data: Uint8Array) {
    if (!this.target || this.pending.length) {
      this.pending.push(data.slice());
      return;
    }
    const n = this.target.write(data);
    if (n < data.length) this.pending.push(data.slice(n));
  }

  flush() {
    while (this.target && this.pending.length) {
      const chunk = this.pending[0]!;
      const n = this.target.write(chunk);
      if (n < chunk.length) {
        this.pending[0] = chunk.slice(n);
        return;
      }
      this.pending.shift();
    }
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
  return Bun.listen<TcpState>({
    hostname,
    port: route.listenPort,
    socket: {
      open(device) {
        const state: TcpState = { conn: newConn(route), toUpstream: new Pipe(), toDevice: new Pipe(), closed: false };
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
              if (!state.closed) {
                state.closed = true;
                writer.write({ t: "close", ts: Date.now(), conn: state.conn, route: route.name, by: "server" });
              }
              device.end();
            },
            error() {
              device.end();
            },
          },
        }).catch(() => device.end());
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
        if (!state.closed) {
          state.closed = true;
          writer.write({ t: "close", ts: Date.now(), conn: state.conn, route: route.name, by: "device" });
        }
        state.upstream?.end();
      },
      error(device) {
        device.data?.upstream?.end();
      },
    },
  });
}

interface Flow {
  conn: string;
  upstream: UDPSocket;
  lastSeen: number;
}

/** Proxies UDP, with one upstream socket per device address so replies find their way back. */
export async function proxyUdp(route: Route, writer: RecordingWriter, hostname = "0.0.0.0", idleMs = 120_000) {
  const flows = new Map<string, Flow>();
  const listener = await Bun.udpSocket({
    hostname,
    port: route.listenPort,
    socket: {
      async data(sock, buf, port, address) {
        const key = `${address}:${port}`;
        let flow = flows.get(key);
        if (!flow) {
          const conn = newConn(route);
          writer.write({ t: "open", ts: Date.now(), conn, route: route.name, transport: "udp" });
          const upstream = await Bun.udpSocket({
            socket: {
              data(_u, reply) {
                writer.write({ t: "data", ts: Date.now(), conn, route: route.name, dir: "out", hex: toHex(reply) });
                sock.send(reply, port, address);
              },
            },
          });
          flow = { conn, upstream, lastSeen: Date.now() };
          flows.set(key, flow);
        }
        flow.lastSeen = Date.now();
        writer.write({ t: "data", ts: Date.now(), conn: flow.conn, route: route.name, dir: "in", hex: toHex(buf) });
        flow.upstream.send(buf, route.upstreamPort, route.upstreamHost);
      },
    },
  });
  const sweep = setInterval(() => {
    const now = Date.now();
    for (const [key, flow] of flows) {
      if (now - flow.lastSeen > idleMs) {
        writer.write({ t: "close", ts: now, conn: flow.conn, route: route.name, by: "device" });
        flow.upstream.close();
        flows.delete(key);
      }
    }
  }, Math.min(idleMs, 10_000));
  return {
    port: listener.port,
    close() {
      clearInterval(sweep);
      for (const flow of flows.values()) flow.upstream.close();
      listener.close();
    },
  };
}

/** Proxies HTTP device protocols such as OsmAnd, recording each request and its answer. */
export function proxyHttp(route: Route, writer: RecordingWriter, hostname = "0.0.0.0") {
  return Bun.serve({
    hostname,
    port: route.listenPort,
    async fetch(req) {
      const url = new URL(req.url);
      const body = new Uint8Array(await req.arrayBuffer());
      const headers = new Headers(req.headers);
      headers.delete("host");
      const started = Date.now();
      let status = 502;
      let response = new Uint8Array();
      let responseHeaders = new Headers();
      try {
        const res = await fetch(`http://${route.upstreamHost}:${route.upstreamPort}${url.pathname}${url.search}`, {
          method: req.method,
          headers,
          body: body.length && req.method !== "GET" && req.method !== "HEAD" ? body : undefined,
          redirect: "manual",
        });
        status = res.status;
        response = new Uint8Array(await res.arrayBuffer());
        responseHeaders = new Headers(res.headers);
        responseHeaders.delete("content-length");
        responseHeaders.delete("content-encoding");
      } finally {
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
      }
      return new Response(response, { status, headers: responseHeaders });
    },
  });
}
