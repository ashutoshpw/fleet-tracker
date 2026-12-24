---
type: Reference
title: Parity with Traccar
description: What has been compared with stock Traccar 6.18.1, with which result, and what has not.
---

# Parity with Traccar

Fleet is compared with stock Traccar 6.18.1. This page says what the tests show, and what nothing has shown yet.

## Compared

| Part | How | Result |
| --- | --- | --- |
| REST and WebSocket contract | `harness/contract` against a running Fleet: 46 tests, 82 of the 131 operations in Traccar's `openapi.yaml` | all pass |
| Every REST resource | The same requests to both servers; status, headers and body compared (`packages/api/test/contract`) | all pass |
| Reports | The same data in both; every report as JSON, and Excel files cell by cell (`packages/api/test/reports`) | all pass |
| Device protocols | 3,600 recorded messages of Traccar's own tests: positions, types, replies, commands (`crates/protocols/vectors`) | 268 of 269 protocols match; `mta6` has nothing to compare with |
| Positions, events and live updates | 752 messages through both servers; every column and every WebSocket message (`parity/stream/run.ts`) | no differences |
| Position handlers | 24,000 positions of 600 random tracks through Traccar's classes (`crates/processing/tests`) | no differences |
| Computed attributes | 12,513 expressions through Traccar's JEXL | no differences |
| Calendars | 9,168 checks of 618 calendars | no differences |
| Notification texts | 1,388 texts from Traccar's templates | no differences |
| Web app | Every page in Chromium, light, dark and on a phone: 48 tests, with checks of contrast, labels and layout (`apps/web/tests/e2e`) | all pass |
| Geocoders, SMS and forwarders | 125 requests, compared with those of Traccar's classes | no differences |

CI repeats these on every change, except the longest random runs. `parity/stream/wire.ts` also sends all recorded messages to the ports of both servers. It is run by hand, because stock Traccar's own outcome partly depends on chance.

## Different on purpose

- `packages/api/README.md`, `crates/server/README.md` and `crates/providers/README.md` list the differences of each part.
- Mail goes through zsend instead of SMTP. Only Postgres is supported.
- Organizations share one installation, so device identifiers and emails are unique across all of them.
- Traccar's bugs in decoders are kept, except that `atrack` and `techtocruz` read a second message in the same packet.
- Restarting the server from the web app, its disk space and its cache dump are not available, because the API runs on Vercel.

## Not shown yet

- **Real accounts:** zsend, Firebase, Telegram, WhatsApp, Pushover, SNS, Inngest Cloud, Axiom and auth.w3dev.app were stubs in all tests. The addresses of auth.w3dev.app come from its public pages.
- **How the web app looks to a person:** the browser checks are automatic. Their screenshots are in the `browser-results` artifact of each CI run.
- **Real devices:** no hardware tracker and no camera has been connected. Live video was checked for its files, not in a player.
- **The 49 operations** that `harness/contract` doesn't call. Most are in `packages/api/test/contract`.
- **Push commands** through Firebase, Traccar and FindHub were checked for their format only.
- **PDF export** uses a font without Hindi, Arabic, Chinese and Japanese letters, as Traccar does. Excel is not affected.
- **Translations:** the texts that Fleet added were translated without a native speaker.
- **Existing Traccar data:** the tables have Traccar's names and columns, but there is no import script.
