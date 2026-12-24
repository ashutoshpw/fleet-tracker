/**
 * One line of a recording (JSON Lines). "in" is device to server, "out" is
 * server to device. Bytes are lowercase hex, so binary protocols survive.
 */
export type RecordedEvent =
  | { t: "open"; ts: number; conn: string; route: string; transport: "tcp" | "udp" }
  | { t: "data"; ts: number; conn: string; route: string; dir: "in" | "out"; hex: string }
  | { t: "close"; ts: number; conn: string; route: string; by: "device" | "server" }
  | {
      t: "http";
      ts: number;
      conn: string;
      route: string;
      method: string;
      path: string;
      headers: Record<string, string>;
      bodyHex: string;
      status: number;
      responseHex: string;
      ms: number;
    };

export const toHex = (bytes: Uint8Array): string => Buffer.from(bytes).toString("hex");
export const fromHex = (hex: string): Uint8Array<ArrayBuffer> => new Uint8Array(Buffer.from(hex, "hex"));

/** Headers that change between servers, or carry secrets or the device's IP, and say nothing about the protocol. */
export const DROPPED_HEADERS = new Set([
  "host",
  "connection",
  "content-length",
  "accept-encoding",
  "cdn-loop",
  "forwarded",
  "true-client-ip",
  "x-real-ip",
  "via",
  "cookie",
  "authorization",
  "proxy-authorization",
]);

/** Header name prefixes that are dropped too: everything Cloudflare adds (cf-ray, cf-access-jwt-assertion, ...) and proxy headers. */
export const DROPPED_HEADER_PREFIXES = ["cf-", "x-forwarded-"];

export function isDroppedHeader(name: string): boolean {
  const key = name.toLowerCase();
  return DROPPED_HEADERS.has(key) || DROPPED_HEADER_PREFIXES.some((p) => key.startsWith(p));
}

export function keepHeaders(headers: Headers): Record<string, string> {
  const out: Record<string, string> = {};
  headers.forEach((value, key) => {
    if (!isDroppedHeader(key)) out[key.toLowerCase()] = value;
  });
  return Object.fromEntries(Object.entries(out).sort(([a], [b]) => a.localeCompare(b)));
}
