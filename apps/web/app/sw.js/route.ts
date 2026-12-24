export const dynamic = 'force-static';

/**
 * The service worker. This file is made at build time with the version in it, so that browsers
 * notice each new deployment. The code itself is in public/service-worker.js.
 */
export function GET() {
  const version =
    process.env.VERCEL_DEPLOYMENT_ID ??
    process.env.VERCEL_GIT_COMMIT_SHA ??
    new Date().toISOString();
  // The browser's cache may keep the imported file, so its address changes as well.
  const code = `/service-worker.js?v=${encodeURIComponent(version)}`;
  const source = `self.FLEET_VERSION = ${JSON.stringify(version)};\nimportScripts(${JSON.stringify(code)});\n`;
  return new Response(source, {
    headers: { 'Content-Type': 'text/javascript; charset=utf-8', 'Cache-Control': 'no-cache' },
  });
}
