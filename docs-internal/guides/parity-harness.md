---
type: Guide
title: Parity harness
description: How Fleet is checked against stock Traccar - API and WebSocket contract tests, decoder fixtures and recorded device traffic.
tags: [parity, testing, contract]
status: draft
---

# Checking Fleet against Traccar

Full parity with Traccar is proven by tests that run against both servers, not by reading code.

## API and WebSocket contract

`harness/contract` is a bun test suite that talks to a server over HTTP and `/api/socket`. It records the behaviour of stock Traccar 6.18.1 (status codes, response shapes, and where Traccar departs from its own `openapi.yaml`) and fails when another server behaves differently. CI runs it against a fresh stock Traccar on every change to the harness or the Traccar compose files. To check Fleet, run the `Contract tests` workflow by hand with Fleet's API URL, or run it locally as its README shows.

The recorded contract doesn't depend on what is in the database, so a Fleet install with real settings and users can pass it:

- A null matches any type, since Traccar returns null for any field that isn't set. The key must still be there, and a value that isn't null must have the recorded type. The same rule applies to spec mismatches: a null where `openapi.yaml` wants another type isn't counted.
- `attributes` maps are free-form, except on positions (including positions in reports and socket messages), where the attribute keys are the decoded readings and are compared.
- Every element of an array is checked against the merged shape of all the elements Traccar returned, and an empty array fails where Traccar returned items.
- Times must be written the way Traccar writes them, like `2026-12-24T13:48:07.000+00:00`.
- The session check signs in as a user it creates, not as the admin.
- Stock Traccar runs with the reverse geocoder off, so recorded addresses are null.

The local reset script runs its own compose project (`fleet-contract`) and refuses to run next to a real install's `deploy/traccar/.env`, so it can't wipe the VM's Traccar.

To run it in GitHub Actions against Fleet, set the repository secrets `CONTRACT_EMAIL` and `CONTRACT_PASSWORD` to an admin login, then start the workflow with an `https://` API URL and the OsmAnd URL.

When an endpoint moves from Traccar to Fleet, it is done once this suite passes against Fleet for that endpoint.
