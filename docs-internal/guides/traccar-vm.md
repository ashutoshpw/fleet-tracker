---
type: Guide
title: Stock Traccar on the VM
description: Run stock Traccar on Postgres on the Linux VM with Docker Compose and Cloudflare Tunnel.
tags: [traccar, docker, cloudflare]
status: draft
---

# Run the baseline

`deploy/traccar/compose.yaml` runs three services: Postgres 17, Traccar 6.18.1 and, with the `tunnel` profile, cloudflared.

```sh
cd deploy/traccar
cp .env.example .env    # set POSTGRES_PASSWORD, and TUNNEL_TOKEN for the tunnel
docker compose --profile tunnel up -d --wait
./smoke-test.sh         # only on a fresh, empty Traccar: it makes the first user
```

The smoke test creates the first user on an empty server, which becomes the admin. On the real VM, create your own admin in the web UI instead and skip the smoke test, or run it first and delete its user and device afterwards.

## Ports

| Port | Who uses it | How it is reached |
| --- | --- | --- |
| 8082 | Web UI and REST API | Bound to `127.0.0.1` only. The tunnel reaches it over the compose network at `http://traccar:8082`. |
| 5055 | OsmAnd, the two phone apps | Through the tunnel at `http://traccar:5055`, or the VM's public IP. |
| 5000 to 5500 | Socket trackers, TCP and UDP | The VM's public IP only. Cloudflare's free plan doesn't carry raw TCP or UDP. |

Publishing 1,000 ports starts many docker-proxy processes. Set `DEVICE_PORTS` in `.env` to a smaller range, such as the ports of the trackers you actually use.

## Tunnel hostnames

Create a remotely managed tunnel in Cloudflare and put its token in `TUNNEL_TOKEN`. Then add public hostnames, one level under `w3dev.app` so the free certificate covers them, for example:

- `fleet-traccar.w3dev.app` to `http://traccar:8082`
- `fleet-osmand.w3dev.app` to `http://traccar:5055`

These names are suggestions. Socket trackers need a DNS-only record that points at the VM's public IP.

## Configuration

Traccar reads settings from environment variables because `CONFIG_USE_ENVIRONMENT_VARIABLES` is set: a key such as `database.url` becomes `DATABASE_URL`. Add other Traccar keys to the `traccar` service the same way.

## Recording real traffic

To keep real device conversations for replaying against Fleet, add the recorder:

```sh
docker compose -f compose.yaml -f compose.recorder.yaml --profile tunnel up -d
```

Then point the tunnel's OsmAnd hostname at `http://recorder:5055`. Recordings stay on the VM in the `recordings` volume, and day files older than `RECORDER_RETENTION_DAYS` (default 14) are deleted.

To record a hardware tracker, add its route to `RECORDER_ROUTES` and publish its port on the `recorder` service instead of on Traccar: take it out of `DEVICE_PORTS`, and don't publish it with `compose.public-ports.yaml` at the same time. See `harness/recorder/README.md` for routes and for replaying.
