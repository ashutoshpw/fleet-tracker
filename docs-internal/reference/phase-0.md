---
type: Reference
title: Phase 0 overview
description: The repository layout after phase 0 and the decisions it rests on.
tags: [phase-0, layout]
status: draft
---

# What phase 0 contains

| Path | What it is |
| --- | --- |
| `apps/android` | Fleet, the default tracker app, in Kotlin. Package `app.w3dev.fleet`. |
| `apps/mobile` | Fleet Expo, the second tracker app, in TypeScript with Expo. Package `app.w3dev.fleet.expo`. |
| `deploy/traccar` | Docker Compose for stock Traccar on Postgres, with an optional Cloudflare Tunnel, and a smoke test. |
| `.github/workflows` | CI on pull requests, and a release with both APKs on every push to `main`. |
| `docs-internal` | These notes. Repo-only, validated with the Mintlify CLI, never published. |

## Decisions this follows

- Keep Traccar's REST API and WebSocket contract exactly. Stock Traccar is the reference that later phases are tested against.
- Both phone apps speak Traccar's OsmAnd protocol over HTTP, so they work with stock Traccar now and with Fleet later.
- Cloudflare free plan only, and Cloudflare Tunnel only by default. The phone apps and the web UI go through the tunnel. Hardware trackers that need raw TCP or UDP are opt-in, on a public IP.
- Sized for 1,000 devices reporting every 30 seconds.
- Package manager is bun. Docs follow the team layout (`docs-internal`, later `docs-public`).

## Not in phase 0 yet

- The parity harness: Traccar's decoder tests as fixtures, API contract tests from `openapi.yaml` run against both backends, and a traffic recorder for replay.
- Any Rust or TypeScript server code. That starts in phase 1.
