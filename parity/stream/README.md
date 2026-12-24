# Stream parity

Sends the same positions to stock Traccar and to Fleet, then compares what both stored and showed.

```sh
cargo build --release -p fleet-server
cd parity/stream && bun run.ts
```

It needs a stock Traccar 6.18.1 (see `deploy/traccar`), a Postgres where it may create a database, and `bun install` in the root of the repository. It creates its own devices, geofences and rules on both sides and removes them at the end. It takes about a minute and exits with 1 when something differs.

| Variable | Default |
| --- | --- |
| `STOCK_URL`, `STOCK_USER`, `STOCK_PASSWORD` | `http://localhost:8082`, `admin@fleet.test`, `admin` |
| `STOCK_DEVICE_URL` | `http://localhost:5055`, the OsmAnd port |
| `STOCK_PSQL` | `docker exec traccar-ref-postgres-1 psql -U traccar traccar`, a command that takes `-c` |
| `TEST_DATABASE_URL` | `postgres://fleet_super:fleet@localhost:5433/postgres` |
| `FLEET_SERVER` | `../../target/release/fleet-server` |
| `FLEET_WEB_PORT`, `FLEET_DEVICE_PORT` | 18082, 15055 |
| `RANDOM_POSITIONS` | 150 for each of three devices that move at random |

## What is compared

- the status of every answer to a device
- `tc_positions` and `tc_events`, every column except ids and `servertime`, in the order of their ids
- the position, motion and overspeed columns and the attributes of `tc_devices`
- `positions` and `events` messages of `/api/socket`, with the texts of web notifications

References are compared by name. `scenarios.ts` has trips and stops, geofences, speed limits of devices, groups and geofences, ignition, alarms, fuel, maintenance, drivers, command results, computed attributes, filters, invalid, repeated, late and future positions, cell towers, odd values, and random mixtures of them.

Two things are left out because they carry no meaning: the order of geofences that a device enters with one position, and differences in the last digits of computed distances (Java and Rust round sines differently, below 1e-9).

Both servers sort positions that arrive within three seconds. The script pauses after each burst, so that the outcome doesn't depend on how fast a server is.

## The API and the server

`bun api.ts` starts the server on a fresh database and calls it with the client of `packages/api`: tokens, `/internal/*` and the messages in a browser.

## Every protocol over the wire

`bun wire.ts` sends the recorded messages of `harness/fixtures` to the ports of both servers, over TCP and UDP, and compares the bytes of the answers and the stored positions. It needs a server with all protocols and takes about three minutes. `PROTOCOLS=gt06,h02` picks some.

The script does not end without differences, because stock Traccar's outcome is partly chance or not wanted:

- Answers hold the current time, an address or a random session: `h02`, `globalstar`, `gpsgate`, `wristband`.
- Positions without a place repeat the last one of the device, which depends on what the server has processed by then. So does the number of equal positions that stock Traccar keeps of messages in quick succession.
- Zero characters are removed from texts, because `jsonb` can't hold them: `aplicom`, `astra`, `jt808`, `ruptela`.
- Stock Traccar never answers `t800x` devices, because it has no address for the answer. Fleet does.
- Stock Traccar refuses a frame beyond 1024 bytes when it hasn't arrived at once. Fleet reads more at a time, which lets a long `egts` message through.
