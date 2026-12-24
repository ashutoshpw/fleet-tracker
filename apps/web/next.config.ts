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
    // Stops `next dev` from writing instructions for AI agents into the repository.
    agentRules: false,
    experimental: { agentUpgrade: false },
    rewrites: async () => ({
      beforeFiles: proxy ? [{ source: '/api/:path*', destination: `${proxy}/api/:path*` }] : [],
      afterFiles: [],
      fallback: [],
    }),
  };
}
