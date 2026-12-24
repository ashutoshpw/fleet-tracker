# Traffic recorder

Records real device conversations in front of a tracking server, then replays them against another server and compares the answers. It is how Fleet's decoders get tested on traffic from your own devices, not only on Traccar's test samples.

## Record

The recorder is a transparent proxy for each route you give it:

- **tcp:** keeps every message a device sends and the bytes the server answers with.
- **udp:** the same per device address. The upstream name is looked up at startup, every 30 seconds and after a failed send, because Bun's UDP sockets send only to IP addresses.
- **http:** for HTTP protocols such as OsmAnd from the Fleet phone apps. It keeps the method, path, body and status. It drops every header that starts with `cf-` (Cloudflare's, including Cloudflare Access tokens) or `x-forwarded-`, and `forwarded`, `true-client-ip`, `x-real-ip`, `via`, `cdn-loop`, `cookie`, `authorization`, `proxy-authorization`, `host`, `connection`, `content-length` and `accept-encoding`. When the server can't be reached, the device gets a plain `502 Bad Gateway`, and the recording has the same answer.

```sh
RECORDER_ROUTES="osmand=http:5055->traccar:5055,gt06=tcp:5023->traccar:5023" \
RECORDER_DIR=./recordings bun src/cli.ts record
```

Recordings are JSON Lines, one file per route and UTC day: `recordings/<route>/<date>.jsonl`. Bytes are lowercase hex.

`RECORDER_RETENTION_DAYS` (default 14) deletes day files older than that many days, at startup and once a day; today's file and the 14 days before it are kept. Set it to 0 to keep everything.

On the VM, run it with `deploy/traccar/compose.recorder.yaml` and point the tunnel's OsmAnd hostname at `http://recorder:5055`. Recordings contain real locations, so they stay on the VM and are never committed.

A hardware tracker that speaks raw TCP or UDP has to reach the recorder, not Traccar. Add a route for it, publish its port on the `recorder` service in `compose.recorder.yaml`, and take that port off Traccar: leave it out of `DEVICE_PORTS`, and don't publish it with `compose.public-ports.yaml` at the same time. Docker can't publish one port on two services, and a tracker that reaches Traccar directly isn't recorded.

## Replay

```sh
bun src/cli.ts replay recordings/ --host 127.0.0.1 --port osmand=5055 --port gt06=5023
bun src/cli.ts replay recordings/osmand --http osmand=https://fleet-osmand.example.com --json
```

Each conversation is sent again in order. For TCP and UDP, every device message must get exactly the answer bytes it got when it was recorded. When a message had no answer, replay still waits `--quiet-ms` (default 300) so a late answer counts against that message, not the next one. For HTTP, the status must match. A conversation that can't be sent, such as a refused connection, is reported as a mismatch and the rest still run. The command exits with 1 when any conversation differs.

The devices in a recording have to exist on the target server, with the same identifiers.

## Limits

- A TCP direction that buffers more than 4 MiB for a peer that isn't reading drops the connection.
- Answers are compared byte for byte. Protocols whose acknowledgements carry the server's clock will show differences until a per-protocol rule ignores those bytes.
- Replay doesn't keep the original timing between messages, so time-based logic such as motion or inactivity is not replayed realistically yet.

## Tests

`bun test` runs stand-in TCP, UDP and HTTP servers, records traffic through the proxies and replays it. It also covers a UDP upstream given by name, a burst of datagrams from a new address, an HTTP upstream that is down, header stripping, a device that hangs up straight after sending, retention, and replay against a refused port, a late answer and a message too large for one write. The recorder was also checked by hand against stock Traccar 6.18.1 with an OsmAnd reading and a GT06 login, and both replayed with matching answers.
