export interface Route {
  name: string;
  transport: "tcp" | "udp" | "http";
  listenPort: number;
  upstreamHost: string;
  upstreamPort: number;
}

/**
 * Parses routes like "osmand=http:5055->traccar:5055,gt06=tcp:5023->traccar:5023".
 * The name before "=" is optional and defaults to transport-port.
 */
export function parseRoutes(spec: string): Route[] {
  return spec
    .split(",")
    .map((s) => s.trim())
    .filter(Boolean)
    .map((entry) => {
      const m = /^(?:([a-z0-9_-]+)=)?(tcp|udp|http):(\d+)->([^:\s]+):(\d+)$/i.exec(entry);
      if (!m) throw new Error(`Can't read route "${entry}". Use name=tcp:5023->traccar:5023`);
      const transport = m[2]!.toLowerCase() as Route["transport"];
      const listenPort = Number(m[3]);
      return {
        name: m[1] ?? `${transport}-${listenPort}`,
        transport,
        listenPort,
        upstreamHost: m[4]!,
        upstreamPort: Number(m[5]),
      };
    });
}
