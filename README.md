# Fleet

Fleet is a GPS tracking platform, a rewrite of the open-source Traccar server in Rust and TypeScript. It runs as a multi-tenant SaaS at fleet.w3dev.app.

## Layout

- `apps/android`: Fleet tracker app for Android, in Kotlin.
- `apps/mobile`: Fleet Expo, the same tracker built with Expo.
- `deploy/traccar`: stock Traccar on Postgres with Docker Compose, the baseline Fleet is checked against.
- `docs-internal`: developer notes.

## Install the phone apps

Open the latest release on this repository's Releases page from the phone and install `fleet-android-*.apk`, `fleet-expo-*.apk` or both.

Work happens on branches and lands through pull requests.
