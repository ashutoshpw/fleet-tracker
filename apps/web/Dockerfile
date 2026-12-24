# syntax=docker/dockerfile:1
# Fleet web, its API and its jobs, for an installation without Vercel.
# Build from the root of the repository: docker build -f apps/web/Dockerfile -t fleet-web .
FROM oven/bun:1.4.5-slim AS build
WORKDIR /src
COPY package.json bun.lock ./
COPY apps/web/package.json apps/web/
COPY packages/api/package.json packages/api/
COPY packages/db/package.json packages/db/
COPY packages/jobs/package.json packages/jobs/
RUN bun install --frozen-lockfile
COPY packages packages
COPY apps/web apps/web
ENV FLEET_STANDALONE=1 NEXT_TELEMETRY_DISABLED=1
RUN bun run --filter @fleet/web build \
    && bun build packages/db/src/migrate.ts --target=node --outfile=/db/bin/migrate.mjs \
    && cp -r packages/db/migrations /db/migrations

FROM node:24-slim
WORKDIR /app
ENV NODE_ENV=production PORT=3000 HOSTNAME=0.0.0.0
COPY --from=build /src/apps/web/.next/standalone ./
COPY --from=build /src/apps/web/.next/static apps/web/.next/static
COPY --from=build /src/apps/web/public apps/web/public
COPY --from=build /db db
USER node
EXPOSE 3000
HEALTHCHECK --interval=30s --timeout=5s --start-period=20s \
    CMD ["node", "-e", "fetch('http://localhost:3000/login').then((r) => process.exit(r.ok ? 0 : 1), () => process.exit(1))"]
CMD ["node", "apps/web/server.js"]
