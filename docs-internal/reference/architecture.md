---
type: Reference
title: Fleet architecture
description: How the Fleet API, web app, jobs and Rust server fit together, and the rules every part follows.
---

# Fleet architecture

Fleet reproduces Traccar 6.18.1 feature for feature. Its REST and WebSocket contract stays exactly the same, so existing Traccar clients keep working. The Traccar source is the specification: when this page and the Traccar code disagree about behaviour, Traccar wins, except where a deviation is listed here.

## Parts

| Path | What it is | Runs on |
| --- | --- | --- |
| `packages/db` | Drizzle schema, SQL migrations, row-level security, change triggers | both |
| `packages/api` | Hono app with every Traccar REST resource, auth, permissions, reports | Vercel |
| `packages/jobs` | Inngest functions: notification delivery, scheduled reports, housekeeping | Vercel |
| `apps/web` | Next.js app: Fleet web, mounts `packages/api` at `/api` and `packages/jobs` at `/api/inngest` | Vercel |
| `crates/core` | Rust runtime for protocols: buffers, parsers, position model, config, pipeline | VM |
| `crates/protocols` | Every Traccar device protocol, one file each | VM |
| `crates/server` | Device listeners, position processing, events, commands, live updates, forwarding, geocoding | VM |
| `deploy/fleet` | Docker Compose for the VM, tunnel only by default | VM |
| `parity` | Fixtures and contract tests that compare Fleet with stock Traccar | CI |

`apps/android`, `apps/mobile` and `deploy/traccar` come from phase 0.

## Hosts

- `fleet.w3dev.app` is the Vercel project: web app, `/api/*` and `/api/inngest`.
- `fleet-api.w3dev.app` is the Cloudflare Tunnel to the Rust server's HTTP port (8082). It serves `/api/socket`, `/api/media/*` and `/internal/*`, and passes every other request on to `fleet.w3dev.app`. This host carries the complete Traccar contract, so point Traccar clients at it.
- `fleet-track.w3dev.app` is the tunnel to port 5055 (OsmAnd), used by the phone apps. Any other HTTP-based protocol can get a hostname in the same way.
- Raw TCP and UDP trackers cannot use the tunnel. Their listeners are built and tested. `deploy/fleet/compose.devices.yaml` opens them, on a machine with a public IP.

## Database

One Postgres database. `packages/db` owns the schema; the Rust server reads and writes the same tables with `sqlx`.

- Tables keep Traccar's names and lower-case column names (`tc_devices.uniqueid`), so data from a Traccar database can be copied in. `attributes` columns are `jsonb`.
- Tables that Traccar does not have start with `fleet_`.
- Every `tc_*` table except `tc_keystore` has `tenantid bigint not null`, filled by default from `current_setting('fleet.tenant_id')`.
- Row-level security is forced on all of them. A session sees the rows of `fleet.tenant_id`. `fleet.system = 'on'` lifts the filter and is used only by the Rust server, by jobs, by login lookups and by platform administration.
- The API runs each request in one transaction that starts with `set_config('fleet.tenant_id', ..., true)`.
- `tc_devices.uniqueid` and `tc_users.email` are unique across all tenants. A device reports only its ID, and a user signs in only with an email.
- `tc_positions` is partitioned by day on `fixtime`, with a default partition for clock errors. `fleet_ensure_position_partitions()` creates partitions ahead and `fleet_drop_position_partitions()` removes old ones.
- `tc_devices.positiontime` holds the fix time of the latest position, so a lookup of the latest positions touches one partition per row.
- Triggers on configuration tables call `pg_notify('fleet_changes', ...)`. The Rust server listens and refreshes its cache, so either side can write.

## Tenants

- `fleet_tenants` lists tenants. `tc_servers` has one row per tenant.
- Traccar's administrator, manager and user roles live inside a tenant. `tc_users.platformadmin` marks people who can manage tenants through `/api/fleet/tenants`.
- `FLEET_MODE=saas` (default): when an anonymous visitor registers, a new tenant is created with that person as its administrator. `FLEET_MODE=single`: Traccar's own behaviour, one tenant.
- Requests with no user use the first tenant's `tc_servers` row.

Endpoints that Traccar does not have live under `/api/fleet/`.

## Sign-in

- Password hashes, session tokens and TOTP use Traccar's formats, so accounts and tokens carry over. The signing key is in `tc_keystore`.
- Sessions are rows in `fleet_sessions`; the cookie keeps Traccar's name, `JSESSIONID`. The table stores a SHA-256 of the cookie value.
- Registration doesn't check the email. An identity provider therefore can't take over an account that has a password until a password reset has proved the address (`tc_users.emailverified`).
- The web app signs in email-first: email, then password or registration. `auth.w3dev.app` is an extra way in, enabled by `W3DEV_AUTH_CLIENT_ID`.
- The browser opens the WebSocket on `fleet-api.w3dev.app` with a short-lived token from `POST /api/session/token`, because its cookie belongs to another host.

## From device to browser

1. A listener in `crates/server` frames and decodes bytes with a protocol from `crates/protocols`.
2. Decoded positions are written to `fleet_position_inbox`, then handed to that device's worker, which keeps them in order. After a restart, workers first drain the inbox.
3. The worker runs Traccar's handler chain, then saves in one transaction: `tc_positions`, `tc_devices`, `tc_events`, `fleet_outbox`, and the removal of the inbox row.
4. The live hub sends `devices`, `positions` and `events` to connected browsers.
5. The server matches each event against notifications. It delivers `web` and `command` itself. For every other channel it writes a `fleet/notification.requested` message to `fleet_outbox`.
6. A sender loop posts outbox rows to Inngest and retries until accepted.

Photos and videos of devices are files under `media.path`, in one folder per organization: `<tenant id>/<unique id>/`. Files of a Traccar installation belong in `1/`.

Position and event forwarding (URL, JSON, Kafka, AMQP, MQTT, Redis, Wialon) run in the Rust server.

## Between the API and the Rust server

Requests that pass through the Rust server carry the client's address in `X-Fleet-Client-Address`. The API believes it only with the right `X-Fleet-Client-Secret`, which is `FLEET_INTERNAL_SECRET`.

The API calls the Rust server at `FLEET_SERVER_URL` with `Authorization: Bearer $FLEET_INTERNAL_SECRET`. Bodies are JSON with Traccar's field names. Failures return `{"error": "message"}` with a 4xx or 5xx status.

| Request | Result |
| --- | --- |
| `GET /internal/health` | `{"status":"ok","version":...}` |
| `POST /internal/commands/send` with a command | `{"queued": false}` when sent, `{"queued": true, "command": {...}}` when stored for later |
| `GET /internal/commands/types?deviceId=&textChannel=` | `[{"type": "custom"}]`, all known types when `deviceId` is absent |
| `GET /internal/protocols` | `[{"name", "port", "dataCommands", "textCommands"}]` for every protocol |
| `POST /internal/attributes/test?deviceId=` with a computed attribute | `{"result": value}` |
| `GET /internal/geocode?latitude=&longitude=` | `{"address": "..."}` |
| `POST /internal/devices/{id}/accumulators` with `{"deviceId","totalDistance","hours"}` | 204 |
| `PUT /internal/media/{uniqueId}/{file}` with bytes | 204 |
| `GET /internal/media/{uniqueId}/{file}` | the file |
| `GET /internal/stream/{deviceId}/{channel}/{live.m3u8 or N.ts}` | live video |
| `POST /internal/socket/events` with `{"userIds":[],"event":{...}}` | 204, shown in those users' browsers |
| `POST /internal/users/{id}/disconnect` | 204, closes that user's sockets |
| `GET /internal/statistics` | live counters since the last call for `tc_statistics` |

## Configuration

Both sides use Traccar's configuration keys. A key becomes an environment variable by Traccar's rule: `web.url` is `WEB_URL`, `geocoder.onRequest` is `GEOCODER_ON_REQUEST`. The Rust server also reads a Traccar XML file from `FLEET_CONFIG`. Keys that belong to Fleet start with `FLEET_`. Every variable is listed in [Settings and secrets](settings.md).

## Deviations from Traccar

| Traccar | Fleet | Why |
| --- | --- | --- |
| SMTP mail | zsend.dev | team standard |
| H2, MySQL, SQL Server | Postgres only | team standard |
| Multicast and Redis broadcast between nodes | Postgres notifications | one queue, no Redis |
| ScheduleManager threads | Inngest cron functions | team standard |

## Working rules

- Keep Traccar's names, order of checks and quirks where they show in output. Do not fix a Traccar bug silently; list it in the pull request.
- Files ported from Traccar start with its copyright lines and a note that the file was changed. Traccar is Apache 2.0.
- No secrets in the repository. A missing secret disables its feature with a clear log line, and never stops the app from starting.
- TypeScript: strict mode, bun, no `any` in exported types. Rust: no `unwrap` on input that comes from a device or a user.
- Every part has tests that run without the internet.
