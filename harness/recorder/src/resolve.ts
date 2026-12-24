import { isIP } from "node:net";

/**
 * Keeps an IP address for a host name. Bun's UDP send() takes only an IP, and
 * in docker the upstream's address can change when its container is recreated,
 * so the name is looked up again every `refreshMs` and whenever a send fails.
 */
export class HostResolver {
  private ip: string | undefined;
  private pending: Promise<string | undefined> | undefined;
  private timer: ReturnType<typeof setInterval> | undefined;

  constructor(
    readonly host: string,
    private readonly refreshMs = 30_000,
    private readonly log: (msg: string) => void = (m) => console.warn(m),
  ) {
    if (isIP(host)) this.ip = host;
  }

  /** The last address found, if any. */
  get address(): string | undefined {
    return this.ip;
  }

  /** Looks the host up now (once at a time), keeping the previous address if the lookup fails. */
  refresh(): Promise<string | undefined> {
    if (isIP(this.host)) return Promise.resolve(this.ip);
    this.pending ??= lookup(this.host)
      .then((ip) => {
        this.ip = ip;
        return ip;
      })
      .catch((err: unknown) => {
        this.log(`can't resolve ${this.host}: ${err instanceof Error ? err.message : String(err)}`);
        return this.ip;
      })
      .finally(() => {
        this.pending = undefined;
      });
    return this.pending;
  }

  /** Resolves once at startup, then keeps the address fresh. */
  async start(): Promise<string | undefined> {
    if (isIP(this.host)) return this.ip;
    this.timer = setInterval(() => void this.refresh(), this.refreshMs);
    return this.refresh();
  }

  stop() {
    clearInterval(this.timer);
  }
}

/** An IPv4 address when the name has one, since that's what docker networks give; otherwise the first address. */
async function lookup(host: string): Promise<string> {
  const found = await Bun.dns.lookup(host);
  const pick = found.find((a) => a.family === 4) ?? found[0];
  if (!pick) throw new Error("no addresses");
  return pick.address;
}
