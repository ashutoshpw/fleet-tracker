/** A tracker with one connection that stays open, so that stock Traccar handles its messages on one thread. */

import type { Request } from './scenarios';

const ANSWER_MILLIS = 5_000;

export class Device {
  private socket: Promise<import('bun').Socket> | null = null;
  private buffer = '';
  private answered: ((status: number) => void) | null = null;

  constructor(private readonly url: string, private readonly uniqueId: string) {}

  private finish(status: number): void {
    const answered = this.answered;
    this.answered = null;
    this.buffer = '';
    answered?.(status);
  }

  private connect(): Promise<import('bun').Socket> {
    const { hostname, port } = new URL(this.url);
    const lost = (): void => {
      this.socket = null;
      this.finish(0);
    };
    return Bun.connect({
      hostname, port: Number(port),
      socket: {
        data: (_, data) => {
          this.buffer += data.toString('latin1');
          const end = this.buffer.indexOf('\r\n\r\n');
          const length = Number(/content-length: *(\d+)/i.exec(this.buffer)?.[1] ?? 0);
          if (end >= 0 && this.buffer.length >= end + 4 + length) this.finish(Number(this.buffer.split(' ')[1]));
        },
        close: lost, error: lost, connectError: lost,
      },
    });
  }

  private encode(request: Request): string {
    if (request.json) {
      const body = JSON.stringify({ device_id: this.uniqueId, ...(request.json as object) });
      return `POST / HTTP/1.1\r\nHost: fleet\r\nContent-Type: application/json\r\nContent-Length: ${body.length}\r\n\r\n${body}`;
    }
    const query = new URLSearchParams({ id: this.uniqueId });
    for (const [key, value] of Object.entries(request.query ?? {})) {
      for (const item of Array.isArray(value) ? value : [value]) query.append(key, String(item));
    }
    return `GET /?${query} HTTP/1.1\r\nHost: fleet\r\n\r\n`;
  }

  /** Returns the status of the answer. Zero when there is none, because a decoder can't read the message. */
  async send(request: Request): Promise<number> {
    const socket = await (this.socket ??= this.connect());
    const status = new Promise<number>((resolve) => {
      this.answered = resolve;
    });
    socket.write(this.encode(request));
    const timer = setTimeout(() => socket.end(), ANSWER_MILLIS);
    try {
      return await status;
    } finally {
      clearTimeout(timer);
    }
  }

  async close(): Promise<void> {
    (await this.socket)?.end();
  }
}
