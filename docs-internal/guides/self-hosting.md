---
type: Guide
title: Self-hosting
description: All of Fleet on one machine with Docker Compose.
---

# Self-hosting

One machine can run everything: Postgres, the web app, the jobs and the server, for one organization.

```sh
cd deploy/fleet
cp .env.example .env
# Set POSTGRES_PASSWORD, FLEET_INTERNAL_SECRET, INNGEST_EVENT_KEY and INNGEST_SIGNING_KEY, each with: openssl rand -hex 32
# Set WEB_URL to the address that people will use. Leave DATABASE_URL empty. Without a tunnel, empty COMPOSE_PROFILES.
docker compose -f compose.yaml -f compose.self-host.yaml up -d
```

Port 8082 of the server carries the web app, the API and live updates, so one host name is enough. It listens on `127.0.0.1` only. Put a reverse proxy with HTTPS that passes WebSockets in front of it, or a tunnel. Port 5055 takes positions from phones.

The first person to register becomes the administrator.

`smoke-test.sh` runs the same installation as a throwaway project. CI does that for every change.
