import { handler } from './index';

/** Runs the jobs alone, for development and self-hosting. PORT defaults to 8084. */
const server = Bun.serve({
  port: Number(process.env.PORT ?? 8084),
  fetch: (request) => (new URL(request.url).pathname === '/api/inngest' ? handler(request) : new Response(null, { status: 404 })),
});

console.log(`Jobs are at http://localhost:${server.port}/api/inngest`);
