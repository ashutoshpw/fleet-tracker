# Contract tests

These tests define what "keeps Traccar's REST and WebSocket contract" means for Fleet. They run against stock Traccar 6.18.1 in CI, and the same suite runs against Fleet's API once it exists.

Each check looks at three things:

1. **Behaviour:** status codes, who can see what, and values that must round-trip (a device you create comes back the same from `GET /devices/{id}`, and an update is stored, not just echoed).
2. **Shape:** the keys and JSON types of each response, compared with the shape recorded from stock Traccar in `snapshots/`. Values like ids and names are ignored.
3. **Spec mismatches:** Traccar's `openapi.yaml` doesn't always match what Traccar returns. Those mismatches are recorded in `snapshots/_spec-deviations.json`, and another server has to mismatch the spec in exactly the same places. A null where the spec wants another type is not counted: the spec doesn't mark nullable fields, and whether a field is null depends on the data. With that rule, stock Traccar 6.18.1 has no other mismatches, so the file is `{}` today.

## The contract doesn't depend on the data

A server with settings, an admin with a phone number, or extra attributes must still pass. So the shape rules are:

- **Nulls:** a recorded `"null"` matches any type, and a null matches any recorded type. The key being there is the contract; a value that isn't null must have the recorded type.
- **Attributes:** `attributes` maps are free-form (recorded as `"object"`, keys not compared), except on positions. A position's attributes carry the decoded readings (`batteryLevel`, `motion`, `distance` and so on), so their keys are compared, including positions inside reports and socket messages.
- **Arrays:** the recorded shape merges every element (all keys, and for each key the first type that isn't null), and every element of the server's array is checked against it. If stock Traccar returned items and the server returns `[]`, that fails. An array recorded as `[]` (such as `/statistics` on a fresh server) accepts anything.
- **Times:** strings in Traccar's time format, like `2026-12-24T13:48:07.000+00:00`, are recorded as `"string:datetime"`. A server that writes `Z` or drops the milliseconds fails.
- **Sessions:** the `POST /session` check signs in as a user it creates, not as the admin, so the admin's own settings don't matter.

The Traccar compose file turns the reverse geocoder off (`GEOCODER_ENABLE=false`), so recorded addresses are null.

`test/00-shape.test.ts` checks these rules without a server.

## Run it

```sh
bun install
./reset.sh                      # fresh, empty stock Traccar from deploy/traccar (needs Docker)
bun run test                    # compare with the recorded contract
```

`reset.sh` runs its own compose project, `fleet-contract`, and deletes that project's data each time. It never touches the `fleet-traccar` project of a real install, and it refuses to run where `deploy/traccar/.env` exists, since that marks a real install. Set `FORCE=1` to run it there anyway. Its web port is 8082, so stop anything else on that port first.

Against another server:

```sh
CONTRACT_API_URL=https://fleet-api.example.com \
CONTRACT_OSMAND_URL=https://fleet-osmand.example.com \
CONTRACT_EMAIL=admin@example.com CONTRACT_PASSWORD=... \
CONTRACT_TARGET=fleet bun run test
```

Without `CONTRACT_EMAIL`, the run creates the first user on an empty server, which becomes its admin. On a server that already has users, pass an admin login. The run creates and deletes its own devices, users and other items, named with a `ct…` prefix.

In GitHub Actions, run the `Contract tests` workflow by hand with `api_url` and `osmand_url`. The admin login comes from the repository secrets `CONTRACT_EMAIL` and `CONTRACT_PASSWORD`, which are only sent when `api_url` is set. The workflow refuses an `api_url` that doesn't start with `https://`, and an `api_url` without an `osmand_url`.

## Record the contract again

After moving to a new Traccar version, or adding checks:

```sh
./reset.sh && bun run test:record    # writes snapshots/ from stock Traccar
./reset.sh && bun run test           # confirms the recording is stable
```

Review the snapshot diff before committing it: it is the contract.

## Coverage

Each run writes `reports/coverage-<target>.json` with every spec operation and the statuses the run saw. The suite covers 82 of the spec's 131 operations, including CRUD for devices, groups, geofences, notifications, drivers, maintenance, calendars, computed attributes, saved commands, points, orders and users; permissions; positions and their CSV, GPX and KML exports; route, events, summary, trips, stops and combined reports; statistics; and live updates over `/api/socket`.

Not covered yet: sharing links, tokens, OpenID, TOTP, password reset, device images and icons, accumulators, sending commands to a device, notification tests, server admin endpoints (`gc`, `cache`, `reboot`, `file`), geocode, audit and video streams.

## Settings

| Variable | Default | Meaning |
| --- | --- | --- |
| `CONTRACT_API_URL` | `http://127.0.0.1:8082` | Server base URL, without `/api` |
| `CONTRACT_OSMAND_URL` | `http://127.0.0.1:5055` | OsmAnd endpoint used to feed positions |
| `CONTRACT_EMAIL`, `CONTRACT_PASSWORD` | unset | Admin login on a server that already has users |
| `CONTRACT_TARGET` | `traccar` | Label for the report; only `a-z`, `0-9` and `-` are kept in the file name |
| `CONTRACT_UPDATE_SNAPSHOTS` | unset | `1` records shapes and spec mismatches instead of comparing |
