import { createDb } from '@fleet/db';
import { createApp } from './app';
import { Config } from './config/index';
import { createLogger } from './logger';
import { wellKnown } from './well-known';

/** Runs the API alone, for development, tests and self-hosting. PORT defaults to 8083. */
const url = process.env.DATABASE_URL;
if (!url) {
  console.error('DATABASE_URL is not set.');
  process.exit(1);
}

const config = new Config();
const logger = createLogger(config);
const db = createDb(url);

const server = Bun.serve({
  port: Number(process.env.PORT ?? 8083),
  fetch(request): Response | Promise<Response> {
    const { pathname } = new URL(request.url);
    if (pathname.startsWith('/.well-known/')) {
      return wellKnown(pathname, config) ?? new Response(null, { status: 404 });
    }
    return app.fetch(request);
  },
});

const app = createApp({
  db, config, logger, connectionAddress: (request) => server.requestIP(request)?.address ?? null,
});

logger.info('API is listening', { port: server.port ?? 0, mode: config.mode });
