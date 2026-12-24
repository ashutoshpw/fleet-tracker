import 'server-only';
import { after } from 'next/server';
import { Config, createApp } from '@fleet/api';
import { createDb } from '@fleet/db';

export const config = new Config();

type Handler = (request: Request) => Response | Promise<Response>;

let handler: Handler | undefined;

function createHandler(url: string): Handler {
  const app = createApp({
    db: createDb(url, { max: Number(process.env.DATABASE_POOL_SIZE ?? 5) }),
    config,
    // Work after the answer, such as logs and mail. Vercel keeps the function alive for it.
    waitUntil: (promise) => after(() => promise.catch(() => {})),
  });
  return (request) => app.fetch(request);
}

/** Traccar's API and Fleet's additions. Created at the first request, so that a build needs no database. */
export function handleApi(request: Request): Response | Promise<Response> {
  const url = process.env.DATABASE_URL;
  if (!url) {
    console.error('DATABASE_URL is not set, so the API cannot answer.');
    return new Response('The server is not set up yet: DATABASE_URL is missing.', { status: 503 });
  }
  handler ??= createHandler(url);
  return handler(request);
}
