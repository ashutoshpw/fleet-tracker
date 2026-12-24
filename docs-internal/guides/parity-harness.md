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

When an endpoint moves from Traccar to Fleet, it is done once this suite passes against Fleet for that endpoint.
