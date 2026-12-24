# Fleet

Fleet is a GPS tracking platform, a rewrite of the open-source Traccar server in Rust and TypeScript. It runs as a multi-tenant SaaS at fleet.w3dev.app.

## Layout

- `apps/web`: Fleet web, with the API and the background jobs inside.
- `packages/db`, `packages/api`, `packages/jobs`: database, Traccar-compatible API, Inngest jobs.
- `crates`: the Rust server and Traccar's device protocols.
- `deploy/fleet`: the server on a VM behind Cloudflare Tunnel, or everything on one machine.
- `parity`: comparisons with stock Traccar.
- `apps/android`: Fleet tracker app for Android, in Kotlin.
- `apps/mobile`: Fleet Expo, the same tracker built with Expo.
- `deploy/traccar`: stock Traccar on Postgres with Docker Compose, the baseline Fleet is checked against.
- `docs-internal`: developer notes.

## Deploy

[docs-internal/guides/deploy.md](docs-internal/guides/deploy.md) has the steps, and [docs-internal/reference/settings.md](docs-internal/reference/settings.md) every variable and secret.

## Develop

```sh
bun install
bun run typecheck && bun run test      # needs Postgres, see TEST_DATABASE_URL
cargo test --workspace
parity/stack/start.sh                  # runs all of Fleet on this machine
```

## Install the phone apps

Open the latest release on this repository's Releases page from the phone and install `fleet-android-*.apk`, `fleet-expo-*.apk` or both.

Work happens on branches and lands through pull requests.

Fleet contains work derived from Traccar and others, see [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
