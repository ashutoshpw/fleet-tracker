# @fleet/api

Traccar's REST API as a [Hono](https://hono.dev) app. The contract is Traccar 6.18.1; its Java source decides what is right.

The context, permissions, configuration and storage modules are ready to build on.

## Use it

```ts
import { createApp } from '@fleet/api';
import { createDb } from '@fleet/db';

const app = createApp({ db: createDb(process.env.DATABASE_URL!) });
export const GET = (request: Request) => app.fetch(request); // and the other methods
```

Everything else is optional: `config`, `logger`, `mailer`, `server` (client for the Rust server), `sendNotification`, `waitUntil` (pass the one from `@vercel/functions`) and `connectionAddress`.

The app answers below `/api`. Two things live outside of it, so the host has to route them:

- `/.well-known/*` to `wellKnown(pathname)`, for the built-in OpenID provider
- `/override/{file}` to `/api/fleet/files/{file}`, for files an administrator uploaded

`bun run dev` serves the API alone on port 8083 (`PORT`), with `DATABASE_URL` set and migrated.

## How a request runs

`src/dispatch.ts` checks the media types, opens one transaction, finds the user, limits the transaction to the user's tenant, and calls the route. An `HttpException` is a planned answer, so the transaction is still committed. Any other error rolls it back.

## Add a route

A route is a plain object (`src/route.ts`). `src/routes.ts` lists them all; the first match wins, so fixed paths stand before `/:id`.

```ts
import type { Route } from '../route';
import { entities } from '../reply';

export const reportsRoutes: Route[] = [{
  method: 'GET',
  path: '/reports/route',
  async handle({ userId, permissions, storage, query }) {
    await permissions.checkRestriction(userId, 'disableReports');
    const positions = await storage.getPositions(query.long('deviceId'), query.date('from')!, query.date('to')!);
    return entities(Position, positions);
  },
}];
```

`RequestContext` (`src/context.ts`) has everything a handler needs:

| Member | What it is |
| --- | --- |
| `userId`, `principal`, `tenantId` | who is asking; `userId` is 0 for visitors |
| `permissions` | port of `PermissionsService`: `getUser`, `getServer`, `checkPermission`, `checkRestriction`, ... |
| `storage` | port of `Storage`: `getObjects(Model, { columns, condition, order })`, `addObject`, `getLatestPositions`, `getPositions`, links |
| `tx` | the Drizzle transaction, for queries that `storage` does not cover |
| `query`, `path`, `form()`, `body(Model)` | typed parameters with Jersey's defaults and errors |
| `config` | `config.number(Keys.REPORT_MAX_POSITIONS)`; `lookupAttribute()` searches device, groups, server, configuration |
| `audit` | port of `LogAction`, including `report()` |
| `mailer`, `server`, `logger`, `defer()` | mail, the Rust server, logs, work after the commit |
| `system(fn)` | looks across tenants while `fn` runs; only for sign-in and platform administration |

Helpers that reports need too: `getAccessibleDevices` (`src/devices.ts`), `positionFilter` (`src/geofence/geometry.ts`), `distance` (`src/geofence/distance.ts`), `userTimeZone` and `userSetting` (`src/user-settings.ts`).

Models are field lists (`src/model/`). They fix the order of JSON members and which numbers are Java doubles: `defineModel()` describes a report item, and `entities()` writes it the way Jackson does (`0.0`, not `0`). `attributes` remember which numbers were written as doubles; set one with `setDouble()`.

Throw the errors in `src/errors.ts`. Clients see the Java class name in front of the message, as with Traccar.

## Notifications

`src/notificators/` delivers one message to one user: mail, browsers, SMS (HTTP or AWS SNS), Firebase, Traccar's push
service, Telegram, WhatsApp and Pushover. The endpoints that test a channel and send announcements use it through
`sendNotification`, which `createApp()` can replace. `packages/jobs` uses `deliver()` for events.

A `DeliveryException` says with `temporary` whether another try can help. Unlike Traccar, a refusal by Telegram or
Pushover is an error too.

## Reports

`src/reports/` holds every report as JSON and as an Excel file. `excel/layouts.json` has the look of Traccar's templates;
`excel/build-layouts.ts` makes it. `REPORT_EXCEL_ENABLED=true` switches Excel on, as in Traccar. A report by mail becomes a
`fleet/report.mail.requested` event in `fleet_outbox`, which `packages/jobs` answers.

## Fleet endpoints

| Request | Who | What |
| --- | --- | --- |
| `GET /api/fleet/info` | anyone | `{mode, signup, methods}` for the sign-in page |
| `POST /api/fleet/lookup` `{email}` | anyone, limited | `{exists, methods}` |
| `GET /api/fleet/account` | users | `{mode, platformAdmin, tenant: {id, name}}` |
| `GET /api/fleet/files/{file}` | anyone | a file uploaded through `/api/server/file` |
| `/api/fleet/tenants`, `/{id}` | platform administrators | list, read, add `{name, email?, userName?, password?}`, change `{name?, disabled?}`, remove |
| `GET /api/fleet/w3dev/login`, `/callback` | anyone | sign-in through auth.w3dev.app; errors return to `/login?error=w3dev_...` |

`WEB_MCP_ENABLE=true` adds Traccar's MCP server at `/api/mcp`, with the same 20 read-only tools. It answers each request on its own, without the session that Traccar's server keeps.

`methods` holds `password`, `w3dev` and `openid`.

The first person to register becomes administrator of the first tenant and platform administrator.

## Known differences from Traccar

- Errors have the first line of Java's stack trace, not the frames. `WEB_SHOW_STACK_TRACES=false` leaves only the message.
- Database errors leave out the `Detail` of duplicates and missing values, which could show rows of another tenant.
- A 404 without a message has an empty body instead of Jetty's HTML page.
- A failed bulk request changes nothing. Traccar keeps the part before the error.
- `storageSpace` is an empty list, `server/cache` is empty, `server/reboot` answers 501.
- Without a mail service, `password/reset` answers 200 and logs that no mail was sent. Traccar answers 400.
- Sessions end after 30 days without use when `WEB_SESSION_TIMEOUT` is not set.
- A password for a user who has none (OpenID, w3dev, LDAP) is refused with 401. Traccar answers 400 with a
  NullPointerException.
- `GET /session/{id}` for an unknown user keeps the session. Traccar signs the caller out before it fails.
- Orders that change with every start of Traccar are fixed here: attribute columns of the CSV export, notificators and
  the short names at the end of `server/timezones`.
- Excel reports give every device a sheet of its own. Traccar writes devices with the same name over each other, except in the
  route report. Without any device Fleet writes one empty sheet; Traccar's file then cannot be opened.
- With a wildcard in `Accept`, reports are JSON. Traccar picks JSON or Excel at each start.
- Years in Excel files are those of the week, as in Traccar's templates: December 28, 2025 reads `2026-12-28`.
- A calendar's data is only checked for the outline of an iCalendar file.

## Tests

```sh
bun test                       # unit and API tests, need Postgres (TEST_DATABASE_URL)
TRACCAR_URL=... TRACCAR_DATABASE_URL=... bun test test/contract
```

See `test/contract/README.md` for the comparison with stock Traccar.
