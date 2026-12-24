import type { SocketMessage } from './types';

/** Close code that Traccar's web app uses when the user signs out. */
const logoutCode = 4000;

/** Waits between attempts. The last one repeats. */
const retryDelays = [2_000, 5_000, 15_000, 30_000, 60_000];

/** A connection that lasted this long was a good one, so the waits start over. */
const stableAfter = 30_000;

export interface SocketTarget {
  url: string;
  /** Milliseconds until a new connection has to replace this one, because its token runs out. */
  renewAfter?: number;
}

export interface LiveSocketHandlers {
  resolveTarget: () => Promise<SocketTarget>;
  onOpen: () => void;
  onMessage: (message: SocketMessage) => void;
  /** The connection was lost or could not be made. A new attempt follows on its own. */
  onLost: () => void;
}

/**
 * The connection for live updates. It reconnects with growing waits and replaces a connection
 * before its token runs out. The old one is only closed once the new one is open, so nothing is
 * missed in between.
 */
export class LiveSocket {
  private socket: WebSocket | null = null;
  private timer: ReturnType<typeof setTimeout> | undefined;
  private attempt = 0;
  private failures = 0;
  private stopped = false;
  private includeLogs = false;

  constructor(
    private readonly handlers: LiveSocketHandlers,
    private readonly delays: readonly number[] = retryDelays,
  ) {}

  connect(): void {
    clearTimeout(this.timer);
    this.attempt += 1;
    const attempt = this.attempt;
    this.handlers.resolveTarget().then(
      (target) => {
        if (!this.stopped && attempt === this.attempt) {
          this.open(target);
        }
      },
      () => {
        if (!this.stopped && attempt === this.attempt) {
          this.lost();
        }
      },
    );
  }

  /** Ends the connection for good. */
  stop(): void {
    this.stopped = true;
    clearTimeout(this.timer);
    this.socket?.close(logoutCode);
    this.socket = null;
  }

  /** Asks the server for raw device messages, or to stop sending them. */
  setIncludeLogs(includeLogs: boolean): void {
    this.includeLogs = includeLogs;
    if (this.socket?.readyState === WebSocket.OPEN) {
      this.socket.send(JSON.stringify({ logs: includeLogs }));
    }
  }

  /** For when the page comes back into view or online: reconnects at once if that is needed. */
  check(): void {
    if (this.stopped) {
      return;
    }
    if (!this.socket || this.socket.readyState === WebSocket.CLOSED) {
      this.connect();
    } else if (this.socket.readyState === WebSocket.OPEN) {
      // Sending makes the browser notice a connection that died while the device slept.
      this.socket.send('{}');
    }
  }

  private open({ url, renewAfter }: SocketTarget): void {
    const previous = this.socket;
    const socket = new WebSocket(url);
    this.socket = socket;
    let openedAt: number | null = null;

    socket.onopen = () => {
      if (this.socket !== socket) {
        return;
      }
      openedAt = Date.now();
      previous?.close(logoutCode);
      if (renewAfter !== undefined) {
        this.timer = setTimeout(() => this.connect(), renewAfter);
      }
      socket.send(JSON.stringify({ logs: this.includeLogs }));
      this.handlers.onOpen();
    };
    socket.onmessage = (event: MessageEvent<string>) => {
      this.handlers.onMessage(JSON.parse(event.data) as SocketMessage);
    };
    socket.onclose = () => {
      if (this.socket !== socket || this.stopped) {
        return;
      }
      previous?.close(logoutCode);
      this.socket = null;
      if (openedAt !== null && Date.now() - openedAt >= stableAfter) {
        this.failures = 0;
      }
      this.lost();
    };
  }

  private lost(): void {
    clearTimeout(this.timer);
    const delay = this.delays[Math.min(this.failures, this.delays.length - 1)] ?? 0;
    this.failures += 1;
    this.timer = setTimeout(() => this.connect(), delay);
    this.handlers.onLost();
  }
}
