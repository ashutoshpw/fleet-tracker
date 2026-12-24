---
okf_version: "0.3"
type: Index
title: Fleet internal docs
description: Developer notes for the Fleet repository. Repo-only, never published.
---

# Developer notes

Fleet is a rewrite of the Traccar GPS tracking server in Rust and TypeScript, built as a multi-tenant SaaS at fleet.w3dev.app. The web app, API and jobs run on Vercel, and the Rust server runs on a VM behind Cloudflare Tunnel.

- [Deploy Fleet](guides/deploy.md): the steps to a running fleet.w3dev.app.
- [Settings and secrets](reference/settings.md): every value to fill in, and where to get it.
- [Architecture](reference/architecture.md): how the parts fit together.
- [Parity with Traccar](reference/parity.md): what is proven, and what is not.
- [Self-hosting](guides/self-hosting.md): everything on one machine.
- [Port a protocol](guides/port-a-protocol.md): how a device protocol is written and checked.
- [Phase 0 overview](reference/phase-0.md): what is in the repo now and what comes next.
- [Phone apps](guides/phone-apps.md): the Kotlin and Expo tracker apps, how they report and how they build.
- [Stock Traccar on the VM](guides/traccar-vm.md): running the baseline with Docker Compose and Cloudflare Tunnel.
- [CI and releases](guides/ci-and-releases.md): what runs on pull requests and on main, and the signing secrets.
- [Parity harness](guides/parity-harness.md): the tests that prove Fleet behaves like Traccar.
