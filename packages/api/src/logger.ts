import type { Config } from './config/index';

export type LogFields = Record<string, string | number | boolean | null | undefined>;

/** Never pass secrets, tokens, passwords, one-time codes or whole requests as fields. */
export interface Logger {
  info(message: string, fields?: LogFields): void;
  warn(message: string, fields?: LogFields): void;
  error(message: string, fields?: LogFields): void;
  /** Sends buffered lines to Axiom. Await it before a serverless function stops. */
  flush(): Promise<void>;
}

const MAX_BUFFER = 1000;

/** Text for the log. Database errors carry query parameters in their message, so only their cause is used. */
export function errorText(error: unknown): string {
  if (!(error instanceof Error)) return String(error);
  const cause = error.cause instanceof Error ? error.cause : error;
  return `${cause.name}: ${cause.message}`.slice(0, 500);
}

/** JSON lines on stdout, and Axiom when AXIOM_TOKEN and AXIOM_DATASET are set. */
export function createLogger(config: Config, service = 'fleet-api'): Logger {
  const token = config.env('AXIOM_TOKEN');
  const dataset = config.env('AXIOM_DATASET');
  const url = config.env('AXIOM_URL') ?? 'https://api.axiom.co';
  let buffer: object[] = [];

  function write(level: string, message: string, fields: LogFields = {}) {
    const line = { _time: new Date().toISOString(), level, service, message, ...fields };
    console.log(JSON.stringify(line));
    if (token && dataset && buffer.length < MAX_BUFFER) {
      buffer.push(line);
    }
  }

  return {
    info: (message, fields) => write('info', message, fields),
    warn: (message, fields) => write('warn', message, fields),
    error: (message, fields) => write('error', message, fields),
    async flush() {
      if (!token || !dataset || buffer.length === 0) return;
      const lines = buffer;
      buffer = [];
      try {
        const response = await fetch(`${url}/v1/datasets/${encodeURIComponent(dataset)}/ingest`, {
          method: 'POST',
          headers: { Authorization: `Bearer ${token}`, 'Content-Type': 'application/json' },
          body: JSON.stringify(lines),
          signal: AbortSignal.timeout(5000),
        });
        if (!response.ok) {
          console.log(JSON.stringify({ level: 'warn', service, message: `Axiom answered ${response.status}` }));
        }
      } catch (error) {
        console.log(JSON.stringify({ level: 'warn', service, message: `Axiom: ${errorText(error)}` }));
      }
    },
  };
}
