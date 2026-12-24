# Traffic recorder

Records real device conversations in front of a tracking server, then replays them against another server and compares the answers. It is how Fleet's decoders get tested on traffic from your own devices, not only on Traccar's test samples.

## Record

The recorder is a transparent proxy for each route you give it:

- **tcp:** keeps every message a device sends and the bytes the server answers with.
- **udp:** the same per device address.
- **http:** for HTTP protocols such as OsmAnd from the Fleet phone apps. It keeps the method, path, body and status, and drops tunnel, proxy and auth headers.

```sh
RECORDER_ROUTES="osmand=http:5055->traccar:5055,gt06=tcp:5023->traccar:5023" \
RECORDER_DIR=./recordings bun src/cli.ts record
```

Recordings are JSON Lines, one file per route and UTC day: `recordings/<route>/<date>.jsonl`. Bytes are lowercase hex.

On the VM, run it with `deploy/traccar/compose.recorder.yaml` and point the tunnel's OsmAnd hostname at `http://recorder:5055`. Recordings contain real locations, so they stay on the VM and are never committed.

## Replay

```sh
bun src/cli.ts replay recordings/ --host 127.0.0.1 --port osmand=5055 --port gt06=5023
bun src/cli.ts replay recordings/osmand --http osmand=https://fleet-osmand.example.com --json
```

Each conversation is sent again in order. For TCP and UDP, every device message must get exactly the answer bytes it got when it was recorded. For HTTP, the status must match. The command exits with 1 when any conversation differs.

The devices in a recording have to exist on the target server, with the same identifiers.

## Limits

- Answers are compared byte for byte. Protocols whose acknowledgements carry the server's clock will show differences until a per-protocol rule ignores those bytes.
- Replay doesn't keep the original timing between messages, so time-based logic such as motion or inactivity is not replayed realistically yet.

## Tests

`bun test` runs stand-in TCP, UDP and HTTP servers, records traffic through the proxies and replays it. The recorder was also checked by hand against stock Traccar 6.18.1 with an OsmAnd reading and a GT06 login, and both replayed with matching answers.
