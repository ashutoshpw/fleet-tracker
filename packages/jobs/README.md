# @fleet/jobs

Background work of Fleet as [Inngest](https://www.inngest.com) functions (SDK v4). It runs in the web app; `src/dev.ts` runs it alone.

```ts
// apps/web/app/api/inngest/route.ts
export { GET, POST, PUT } from '@fleet/jobs/next';
export const maxDuration = 300;
```

`handler` from `@fleet/jobs` does the same for hosts that take a `Request` and return a `Response`. `functions` and
`inngest` are there for other setups. Nothing connects to the database before the first job runs.

## Functions

| Function | Starts | Does |
| --- | --- | --- |
| `deliver-notification` | `fleet/notification.requested` | one step for each user and channel; each is tried again on its own |
| `mail-report` | `fleet/report.mail.requested` | creates a workbook and mails it |
| `find-scheduled-reports`, `send-scheduled-report` | every 15 minutes, `fleet/report.due` | mails a link when the calendar event of a saved report ends |
| `find-inactive-devices`, `check-inactive-devices` | every 15 minutes, `fleet/inactivity.check` | `deviceInactive` events, one run for each tenant |
| `find-expirations`, `send-expiration` | hourly, `fleet/expiration.reached` | mails about users and devices that expire |
| `delete-temporary-users` | hourly | |
| `delete-expired` | hourly | sessions, sign-in codes and rate limits |
| `maintain-history` | daily | creates position partitions; with `FLEET_HISTORY_DAYS` deletes older positions and events |
| `collect-statistics` | daily | one row of `tc_statistics` for each active tenant |

Schedules are in UTC. A schedule only looks for work and sends an event for each piece of it. Every run covers a fixed
window of time, so a late start neither misses nor repeats anything, but a run that never starts is not made up for.

Requests reach Inngest through `fleet_outbox`, which the Rust server empties. An error that another try cannot mend, such as
a wrong token or a missing setting, ends the step. Each failure is logged as `Notification failed`, as in Traccar.

## Inngest

- Cloud: set `INNGEST_EVENT_KEY` and `INNGEST_SIGNING_KEY`.
- Self-hosted: the same keys as the server, and its address in `INNGEST_BASE_URL`.
- Development: `INNGEST_DEV=1`, then `bun run dev` and `bunx inngest-cli dev -u http://localhost:8084/api/inngest`.

## Templates and calendars

`src/templates/templates.json` has Traccar's templates in every language, made by `src/templates/build.ts`. `velocity.ts`
reads the part of the Velocity language that they use. `src/calendar/` finds the periods of iCalendar files as ical4j does,
like `crates/processing/src/calendar` in Rust.

## Tests

```sh
bun test                                                  # needs Postgres (TEST_DATABASE_URL)
INNGEST_CLI=/path/to/inngest-cli bun test test/dev-server.test.ts   # real runs through the Inngest dev server
```

`test/templates/expected.json.gz` holds what Traccar's classes made of `cases.json` with each template, recorded by
`Render.java`. The calendars are checked with `crates/processing/tests/vectors/calendars.jsonl`.
