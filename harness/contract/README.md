# Contract tests

These tests define what "keeps Traccar's REST and WebSocket contract" means for Fleet. They run against stock Traccar 6.18.1 in CI, and the same suite runs against Fleet's API once it exists.

Each check looks at three things:

1. **Behaviour:** status codes, who can see what, and values that must round-trip (a device you create comes back the same from `GET /devices/{id}`).
2. **Shape:** the keys and JSON types of each response, compared with the shape recorded from stock Traccar in `snapshots/`. Values like ids and times are ignored.
3. **Spec mismatches:** Traccar's `openapi.yaml` doesn't always match what Traccar returns (it types nullable fields as plain strings, for example). Those mismatches are recorded in `snapshots/_spec-deviations.json`, and another server has to mismatch the spec in exactly the same places.

## Run it

```sh
bun install
./reset.sh                      # fresh, empty stock Traccar from deploy/traccar (needs Docker)
bun run test                    # compare with the recorded contract
```

Against another server:

```sh
CONTRACT_API_URL=https://fleet-api.example.com \
CONTRACT_OSMAND_URL=https://fleet-osmand.example.com \
CONTRACT_EMAIL=admin@example.com CONTRACT_PASSWORD=... \
CONTRACT_TARGET=fleet bun run test
```

Without `CONTRACT_EMAIL`, the run creates the first user on an empty server, which becomes its admin. On a server that already has users, pass an admin login.

## Record the contract again

After moving to a new Traccar version, or adding checks:

```sh
./reset.sh && bun run test:record    # writes snapshots/ from stock Traccar
./reset.sh && bun run test           # confirms the recording is stable
```

Review the snapshot diff before committing it: it is the contract.

## Coverage

Each run writes `reports/coverage-<target>.json` with every spec operation and the statuses the run saw. The first version covers 81 of the spec's 131 operations, including CRUD for devices, groups, geofences, notifications, drivers, maintenance, calendars, computed attributes, saved commands, points, orders and users; permissions; positions and their CSV, GPX and KML exports; route, events, summary, trips, stops and combined reports; statistics; and live updates over `/api/socket`.

Not covered yet: sharing links, tokens, OpenID, TOTP, password reset, device images and icons, accumulators, sending commands to a device, notification tests, server admin endpoints (`gc`, `cache`, `reboot`, `file`), geocode, audit and video streams.

## Settings

| Variable | Default | Meaning |
| --- | --- | --- |
| `CONTRACT_API_URL` | `http://127.0.0.1:8082` | Server base URL, without `/api` |
| `CONTRACT_OSMAND_URL` | `http://127.0.0.1:5055` | OsmAnd endpoint used to feed positions |
| `CONTRACT_EMAIL`, `CONTRACT_PASSWORD` | unset | Admin login on a server that already has users |
| `CONTRACT_TARGET` | `traccar` | Label for the report |
| `CONTRACT_UPDATE_SNAPSHOTS` | unset | `1` records shapes and spec mismatches instead of comparing |
