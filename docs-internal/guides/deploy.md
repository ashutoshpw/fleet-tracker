---
type: Guide
title: Deploy Fleet
description: From an empty Vercel project, database and VM to a running fleet.w3dev.app.
tags: [deploy, vercel, cloudflare, docker]
---

# Deploy Fleet

Fleet runs in two places that share one Postgres database:

- **Vercel** serves the web app, the API and the background jobs at `fleet.w3dev.app`.
- **The VM** runs the Rust server, which talks to devices and browsers. Cloudflare Tunnel leads to it, so no port of the VM is open.

[Settings and secrets](../reference/settings.md) has every value that these steps ask for.

## 1. Database

Create a Postgres 17 database close to the VM. Take two addresses from the provider: the pooled one and the direct one.

The server on the VM keeps connections open all day. On a provider that bills by active time, this database never sleeps, so check that the plan allows for it.

## 2. Vercel

1. Import the repository and set **Root Directory** to `apps/web`. `apps/web/vercel.json` has the build command.
2. Set the function region next to the database.
3. Add the variables of the "Vercel" columns, for the Production environment.
4. Add the domain `fleet.w3dev.app`.
5. Deploy. The production build creates the tables and applies later migrations by itself.

## 3. Inngest

Connect the Inngest integration to the Vercel project. It sets both keys and finds the jobs at `/api/inngest` after each deploy. Without the integration, sync `https://fleet.w3dev.app/api/inngest` by hand once.

## 4. Cloudflare Tunnel

Create a remotely managed tunnel and give it two public hostnames. The free certificate covers one level below `w3dev.app`.

| Hostname | Service | Who uses it |
| --- | --- | --- |
| `fleet-api.w3dev.app` | `http://server:8082` | Live updates, Traccar's own apps and API clients, Vercel |
| `fleet-track.w3dev.app` | `http://server:5055` | The phone apps, and any tracker that sends OsmAnd requests over HTTPS |

If the zone has bot protection or challenges turned on, add a rule that skips them for these two names. Devices and servers can't solve a challenge.

## 5. The VM

Docker with the compose plugin is all it needs.

```sh
git clone https://github.com/ashutoshpw/fleet-tracker && cd fleet-tracker/deploy/fleet
cp .env.example .env       # fill in the "VM" values
docker compose up -d
docker compose ps          # both services run, and server is healthy
```

The image comes from the `Fleet` workflow, which publishes it on every push to `main`. GitHub keeps a new package private: make `fleet-server` public in the package settings, or run `docker login ghcr.io` on the VM. `docker compose build` builds it from the checkout instead, which takes a few minutes and about 4 GB of memory.

If stock Traccar already runs on this VM, both use ports 8082 and 5055 on `127.0.0.1`. Set `FLEET_WEB_PORT` and `FLEET_OSMAND_PORT` to others. The tunnel doesn't use these ports.

## 6. First account

Open `https://fleet.w3dev.app` and register with the address in `FLEET_OWNER_EMAIL`. This account looks after all organizations. Everyone who registers later gets an organization of their own. To launch without open sign-up, set `FLEET_SIGNUP=false` and add organizations in Settings.

## 7. Check it

1. `curl https://fleet-api.w3dev.app/healthz` answers `OK`.
2. Add a device in the web app. Set the server address `https://fleet-track.w3dev.app` and the device's identifier in the Fleet phone app. The device moves on the map without a reload.
3. Settings, Notifications: send a test mail.
4. Reports, Trips: open the last day.
5. Run the `Contract tests` workflow by hand with `api_url` `https://fleet-api.w3dev.app` and `osmand_url` `https://fleet-track.w3dev.app`. It compares the live system with Traccar's contract, and removes what it creates.

## Hardware trackers

Trackers that open a raw TCP or UDP connection can't pass through the tunnel on Cloudflare's free plan. They need a machine with a public address:

```sh
# in .env
PROTOCOLS_ENABLE=gt06,teltonika
DEVICE_PORTS=5000-5030

docker compose -f compose.yaml -f compose.devices.yaml up -d
```

Settings, Protocols in the web app lists the port of each protocol. Open the same ports in the firewall. This machine can be the only server, or replace the first one: run one server for each database, never two. The tunnel keeps working beside it.

## Update

Merge to `main`. Vercel deploys and migrates. On the VM:

```sh
git pull && docker compose pull && docker compose up -d
```

The server finishes the positions under way, and devices connect again by themselves. To go back, set `FLEET_VERSION` in `.env` to the commit of an earlier image.

## Backup

The database holds everything except photos and videos of devices, which are in the Docker volume `fleet_media`. Use the backups of the Postgres provider, and copy the volume if you need the media.
