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

The default is tunnel only: nothing is open on the VM's public IP.

| Port | Who uses it | How it is reached |
| --- | --- | --- |
| 8082 | Web UI and REST API | Cloudflare Tunnel, at `http://traccar:8082` on the compose network. Also `127.0.0.1:8082` on the VM. |
| 5055 | OsmAnd, the two phone apps | Cloudflare Tunnel, at `http://traccar:5055`. Also `127.0.0.1:5055` on the VM. |
| 5000 to 5500 | Hardware trackers that speak raw TCP or UDP | Off by default. Add `compose.public-ports.yaml` to publish them on the VM's public IP. |

Cloudflare Tunnel on the free plan carries web traffic only, so hardware trackers that open raw TCP or UDP sockets can't use it. The phone apps and other HTTP trackers can. When the first hardware tracker arrives, either publish its port with the override file or move ingest to a VM with a public IP:

```sh
docker compose -f compose.yaml -f compose.public-ports.yaml --profile tunnel up -d
```

Set `DEVICE_PORTS` in `.env` to just the ports of the trackers you use, since each published port starts a docker-proxy process.

## Tunnel hostnames

Create a remotely managed tunnel in Cloudflare and put its token in `TUNNEL_TOKEN`. Then add public hostnames, one level under `w3dev.app` so the free certificate covers them, for example:

- `fleet-traccar.w3dev.app` to `http://traccar:8082`
- `fleet-osmand.w3dev.app` to `http://traccar:5055`

These names are suggestions. In the phone apps, set the server address to the OsmAnd hostname, for example `https://fleet-osmand.w3dev.app`.

## Configuration

Traccar reads settings from environment variables because `CONFIG_USE_ENVIRONMENT_VARIABLES` is set: a key such as `database.url` becomes `DATABASE_URL`. Add other Traccar keys to the `traccar` service the same way.
