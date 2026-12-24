import path from 'node:path';
import type { NextConfig } from 'next';
import { PHASE_DEVELOPMENT_SERVER } from 'next/constants';

/**
 * `FLEET_API_PROXY` sends /api to another server while developing, for example a stock Traccar on
 * http://localhost:8082. It is ignored in a production build, where /api is served by this app.
 */
export default function config(phase: string): NextConfig {
  const proxy =
    phase === PHASE_DEVELOPMENT_SERVER
      ? process.env.FLEET_API_PROXY?.replace(/\/+$/, '')
      : undefined;

  return {
    reactStrictMode: true,
    poweredByHeader: false,
    // The Docker image runs this; Vercel ignores it.
    output: process.env.FLEET_STANDALONE ? 'standalone' : undefined,
    outputFileTracingRoot: path.join(import.meta.dirname, '../..'),
    transpilePackages: ['@fleet/api', '@fleet/db', '@fleet/jobs'],
    // Stops `next dev` from writing instructions for AI agents into the repository.
    agentRules: false,
    experimental: { agentUpgrade: false },
    rewrites: async () => ({
      beforeFiles: proxy ? [{ source: '/api/:path*', destination: `${proxy}/api/:path*` }] : [],
      // Files that an administrator uploaded in Settings, at Traccar's address for them.
      afterFiles: [{ source: '/override/:file', destination: '/api/fleet/files/:file' }],
      fallback: [],
    }),
  };
}
