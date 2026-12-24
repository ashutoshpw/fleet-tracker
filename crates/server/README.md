# fleet-server

Listens to devices, processes and stores their positions, and shows them to browsers. `docs-internal/reference/architecture.md` has the overall picture.

| Module | What it does |
| --- | --- |
| `app` | Starts and stops the parts, device status |
| `settings` | Configuration file and environment |
| `gateway` | Device ports: TCP, TLS, UDP, and connections to servers that some protocols poll |
| `sessions`, `services` | Which device a connection belongs to, and what else decoders may ask for |
| `ingest` | The way of a position: inbox, handlers, transaction |
| `cache` | All devices, users, geofences and rules in memory, kept current through `LISTEN fleet_changes` |
| `notify` | Who hears about an event, the texts for browsers, and the outbox for the jobs |
| `commands` | Sends commands over a connection, as SMS or as a push message, or queues them |
| `live` | `/api/socket` |
| `http` | The HTTP port: socket, media, video, `/internal/*`, and the way to the web app for the rest |
| `db` | Every table that is written, and the types that are read |

## Positions

A position is written to `fleet_position_inbox` before anything else happens to it, with `server.delayAcknowledgement` also before the device gets its answer. The transaction that stores the finished position with its events, outbox messages and device columns also deletes the inbox row. So a crash repeats no position and loses none that is in the inbox, and the next start continues with what is left. Positions of one device are processed one at a time, in the order in which Traccar would.

Rows are written in batches of what has come in since the last batch, up to 500. When a batch fails because of one row, it is halved until that row is alone.

Run one server for each database. A second one waits up to 30 seconds for the first to stop.

## Device ports

`tc_protocols` decides which ports are open, and changes apply at once. The table is filled in from the configuration at the first start and whenever the configuration of ports changes: `osmand`, the protocols in `PROTOCOLS_ENABLE`, and those with a `<PROTOCOL>_PORT` of their own. `FLEET_DEVICE_PORTS=all` opens every port, as Traccar does.

Protocols with `<PROTOCOL>_SSL=true` use the certificate of `FLEET_TLS_CERT` and `FLEET_TLS_KEY`.

## Development

```sh
cargo test -p fleet-server            # needs a Postgres, see below
cargo run -p fleet-server             # needs DATABASE_URL
cargo run --release -p fleet-server --example load -- --devices 1000 --rate 500 --seconds 60
```

The integration tests create databases on `TEST_DATABASE_URL`, by default `postgres://fleet_super:fleet@localhost:5433/postgres`, and are skipped without one at the default address. `RUST_LOG=fleet_server=debug` shows what a server does, and `fleet::traffic=debug` the messages of devices. `parity/stream` compares the results with stock Traccar.

## Differences from Traccar

- `/api/socket` answers 401 to a missing or bad login. Traccar answers an empty 200, or 500.
- Traffic of devices is logged at `debug` in the target `fleet::traffic`, not at `info`.
- Only people of the first tenant see traffic of unknown devices (`web.showUnknownDevices`).
- Unknown devices are looked up again as soon as devices change. Traccar waits longer after each try.
- Statuses are written for many devices at once, so `database.deviceUpdateInterval` has no effect. Neither have the keys for batches of positions.
- Clients of polled servers always connect again, after `<protocol>.interval` or a minute.
- A queued command that can't be encoded is logged, and the connection stays open.
- The server fills in `web` notifications only in the ten languages that Traccar has templates for, as Traccar does, and leaves every other channel except `command` to `packages/jobs`.
