---
type: Reference
title: Settings and secrets
description: Every variable Fleet needs, what it is for, where to get it and which part reads it.
---

# Settings and secrets

This is the single list of values to fill in before a deploy. "Vercel" means the project's environment variables, and "VM" means `deploy/fleet/.env`. Nothing here belongs in the repository.

## Fill these in

Fleet needs all of these for the full product.

| Name | What it is for | Where to get it | Vercel | VM |
| --- | --- | --- | --- | --- |
| `DATABASE_URL` | Postgres 17, shared by both sides. The pooled address is fine here. | Your Postgres provider | yes | yes |
| `DATABASE_URL_DIRECT` | The same database without a connection pooler, for migrations and live changes | Your Postgres provider. The same as `DATABASE_URL` if there is no pooler. | yes | yes |
| `FLEET_INTERNAL_SECRET` | Lets the API call the server on the VM | `openssl rand -hex 32`. The same value on both sides. | yes | yes |
| `TUNNEL_TOKEN` | Connects the VM to Cloudflare Tunnel | Cloudflare dashboard, Zero Trust, Networks, Tunnels | | yes |
| `INNGEST_EVENT_KEY` | Sends events to the background jobs | Inngest dashboard. Its Vercel integration fills in both keys there. | yes | yes |
| `INNGEST_SIGNING_KEY` | Checks that calls to `/api/inngest` come from Inngest | Inngest dashboard | yes | |
| `ZSEND_API_KEY` | Mail: password resets, notifications, reports | zsend.dev | yes | |
| `MAIL_SMTP_FROM` | Sender address of all mail | An address on a domain that is verified in zsend | yes | |
| `W3DEV_AUTH_CLIENT_ID` | "Continue with Google" | A client in auth.w3dev.app with the return address `https://fleet.w3dev.app/api/fleet/w3dev/callback` | yes | |
| `FLEET_OWNER_EMAIL` | Your email. Only this address can open the first account, which looks after all organizations. | You | yes | |

## Fixed values for fleet.w3dev.app

| Name | Value | Vercel | VM |
| --- | --- | --- | --- |
| `WEB_URL` | `https://fleet.w3dev.app` | yes | yes |
| `FLEET_SERVER_URL` | `https://fleet-api.w3dev.app` | yes | |
| `FLEET_WEB_ORIGIN` | `https://fleet.w3dev.app` | | yes |
| `NEXT_PUBLIC_FLEET_SOCKET_URL` | `wss://fleet-api.w3dev.app/api/socket` | yes, read at build time | |
| `NEXT_PUBLIC_FLEET_TRACKER_URL` | `https://fleet-track.w3dev.app` | yes, read at build time | |
| `GEOCODER_ENABLE` | `false` until a geocoder is chosen | yes | yes |
| `NOTIFICATOR_TYPES` | `web,mail,command`, plus the channels you set up below | yes | yes |
| `REPORT_EXCEL_ENABLED` | `true` for Excel reports, which Traccar leaves off | yes | |
| `COMPOSE_PROFILES` | `tunnel` | | yes |

## Optional services

| Name | What it is for | Where to get it | Vercel | VM |
| --- | --- | --- | --- | --- |
| `AXIOM_TOKEN`, `AXIOM_DATASET` | Logs in Axiom | Axiom, an API token that may ingest | yes | yes |
| `GEOCODER_ENABLE=true`, `GEOCODER_TYPE`, `GEOCODER_KEY`, `GEOCODER_URL` | Street addresses. The provider receives every position. | One of the 24 providers in `crates/providers/README.md` | yes | yes |
| `SMS_HTTP_URL`, `SMS_HTTP_TEMPLATE`, `SMS_HTTP_AUTHORIZATION`, `SMS_HTTP_USER`, `SMS_HTTP_PASSWORD` | SMS through any HTTP service. Add `sms` to `NOTIFICATOR_TYPES`. | SMS provider | yes | yes |
| `SMS_AWS_ACCESS`, `SMS_AWS_SECRET`, `SMS_AWS_REGION` | SMS through Amazon SNS instead | AWS IAM | yes | yes |
| `NOTIFICATOR_TELEGRAM_KEY`, `NOTIFICATOR_TELEGRAM_CHAT_ID` | Telegram. Add `telegram`. | BotFather | yes | |
| `NOTIFICATOR_WHATSAPP_TOKEN`, `NOTIFICATOR_WHATSAPP_PHONE_NUMBER_ID`, `NOTIFICATOR_WHATSAPP_TEMPLATE_NAME`, `NOTIFICATOR_WHATSAPP_TEMPLATE_LANGUAGE` | WhatsApp. Add `whatsapp`. | Meta for Developers | yes | |
| `NOTIFICATOR_FIREBASE_SERVICE_ACCOUNT` | Push to phones. Add `firebase`. | Firebase console, service account as JSON | yes | yes |
| `NOTIFICATOR_TRACCAR_KEY` | Push through Traccar's own apps. Add `traccar`. | traccar.org account | yes | yes |
| `NOTIFICATOR_PUSHOVER_TOKEN`, `NOTIFICATOR_PUSHOVER_USER` | Pushover. Add `pushover`. | pushover.net | yes | |
| `OPENID_CLIENT_ID`, `OPENID_CLIENT_SECRET`, `OPENID_ISSUER_URL` | Sign-in through an OpenID provider that checks the email addresses of its users | The provider | yes | |
| `LDAP_URL` and the other `LDAP_*` keys of Traccar | Sign-in through LDAP | Your directory | yes | |

## Choices

Each has a sensible default.

| Name | Default | What it does | Read by |
| --- | --- | --- | --- |
| `FLEET_MODE` | `saas` | `single` runs one organization, as Traccar does | Vercel |
| `FLEET_SIGNUP` | `true` | `false` stops new organizations from registering | Vercel |
| `FLEET_ANNOUNCEMENTS_PER_DAY` | `200` | Mails and other messages that one organization may send by hand in a day | Vercel |
| `WEB_MCP_ENABLE` | `false` | `true` adds the read-only MCP server at `/api/mcp` for AI assistants | Vercel |
| `USERS_DEFAULT_DEVICE_LIMIT` | `-1` | Devices that a new account may add, `-1` for no limit | Vercel |
| `USERS_DEFAULT_EXPIRATION_DAYS` | none | Days after which a new account expires | Vercel |
| `FLEET_HISTORY_DAYS` | keep all | Deletes older positions and events | Vercel |
| `REPORT_PERIOD_LIMIT`, `REPORT_MAX_POSITIONS` | Traccar's | Limits for reports | Vercel |
| `NOTIFICATION_EXPIRATION_USER`, `NOTIFICATION_EXPIRATION_DEVICE` | `false` | Mail before an account or device expires | Vercel |
| `DATABASE_POOL_SIZE` | `5` | Connections of one Vercel instance | Vercel |
| `SERVER_DELAY_ACKNOWLEDGEMENT` | `true` in compose | A device gets its answer only when its position is stored | VM |
| `STATUS_TIMEOUT` | `600` | Seconds until a silent device counts as unknown | VM |
| `PROTOCOLS_ENABLE`, `DEVICE_PORTS` | none | Hardware trackers, see [Deploy Fleet](../guides/deploy.md#hardware-trackers) | VM |
| `FLEET_TLS_CERT`, `FLEET_TLS_KEY` | none | Certificate for protocols with `<PROTOCOL>_SSL=true` | VM |
| `FLEET_MAX_CONNECTIONS` | `20000` | Limit of open device connections | VM |
| `RUST_LOG`, `FLEET_LOG_FORMAT` | `info`, `json` in compose | What the server logs | VM |
| `INNGEST_BASE_URL`, `INNGEST_EVENT_URL` | Inngest Cloud | A self-hosted Inngest server | both |

Every other Traccar setting works too. A key becomes a variable by Traccar's rule: `report.trip.minimalTripDistance` is `REPORT_TRIP_MINIMAL_TRIP_DISTANCE`. Set a key that both sides use, such as `STATUS_TIMEOUT` or `GEOCODER_ON_REQUEST`, on both.

## Repository

The workflow `Contract tests` can check a live Fleet. It reads the repository secrets `CONTRACT_EMAIL` and `CONTRACT_PASSWORD`. The signing secrets of the phone apps are in [CI and releases](../guides/ci-and-releases.md).
