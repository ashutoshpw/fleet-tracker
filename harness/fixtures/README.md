# Decoder fixtures

Machine-readable test vectors for Fleet's protocol decoders, extracted from Traccar's own
protocol tests (Traccar v6.18.1, Apache-2.0; see [third_party/traccar](../../third_party/traccar/README.md)).
A Fleet decoder is at parity with Traccar for a protocol when it passes every case in
`protocols/<protocol>.json` the way Traccar's test passes it.

| | |
| --- | --- |
| Protocols | 266 files in `protocols/`, one per Traccar protocol name (`gt06.json`, `h02.json`, ...) |
| Test files read | 387 (`*ProtocolDecoderTest`, `*FrameDecoderTest`, `*ProtocolEncoderTest`, `*FrameEncoderTest`) |
| Cases | 3611: 3244 decoder, 230 frame decoder, 134 command encoder, 3 frame encoder |
| Fully structured | 3611 (100%); no case has an `unparsed` part at v6.18.1 |
| Inputs | 1516 binary, 1233 text, 644 buffer, 72 HTTP request, 3 HTTP response, 9 MQTT, 134 commands |

Every `verifyDecode` / `verifyEncode` call site in those test files is one case (checked in tests
against a token scan of the sources).

## Layout

```
harness/fixtures/
  protocols/<protocol>.json   fixtures, one file per protocol
  index.json                  counts per protocol, skipped test methods, statements not turned into cases
  schema/fixture.schema.json  JSON Schema (2020-12) for protocols/*.json
  tools/                      extractor (lexer, parser, evaluator, interpreter), validator
  test/                       bun tests for the extractor
  golden/java/                Java dumper that records what Traccar's decoders actually output (CI only)
```

## Commands

Bun only. Traccar's sources are read from `$TRACCAR_SRC`, `--traccar=<dir>`, or `harness/fixtures/.traccar`
(gitignored).

```sh
bun install
bun run fetch-traccar   # shallow clone of traccar v6.18.1 into .traccar
bun run extract         # regenerate protocols/*.json and index.json, prints totals
bun run check           # regenerate in memory, fail if any file differs or is stale (no git needed)
bun run validate        # schema + invariants (counts, ordering, sessions, index totals, formatting)
bun run test            # extractor tests; also re-checks the committed fixtures
```

Output is deterministic: files sorted by protocol, cases by test file then source line, fixed key
order, 2-space JSON with a trailing newline. The extractor refuses a Traccar checkout at another tag.

## How a decoder implementation consumes a fixture

Each file has a header (`source`, `protocol`, `protocolClass`, `testFiles`, `handlers`) and `cases`.
`handlers` maps each class under test to every protocol whose pipeline uses it, e.g.
`Gt06FrameDecoder: ["gt06", "topin"]`.

A case:

```json
{
  "index": 4,
  "kind": "decoder",
  "verify": "position",
  "test": { "class": "Gt06ProtocolDecoderTest", "method": "testDecode" },
  "handler": { "class": "Gt06ProtocolDecoder", "args": [{ "type": "null", "value": null }],
               "injected": true, "session": "Gt06ProtocolDecoderTest.testDecode#1", "step": 4 },
  "input": { "type": "binary", "hex": "79790010940a8996802200258125183f0005882f0d0a" },
  "expect": { "count": 1, "positions": [{ "checks": "attributes",
    "attributes": [{ "key": "iccid", "keyRef": "Position.KEY_ICCID", "value": "8996802200258125183", "type": "string" }] }] },
  "source": { "file": "src/test/java/org/traccar/protocol/Gt06ProtocolDecoderTest.java", "line": 25 }
}
```

**Sessions.** Decoders and channels are stateful (sessions, buffered partial frames, crypto keys).
Cases with the same `handler.session` must run on one handler instance in `step` order. A new
session starts whenever the test builds a new decoder or channel.

**Runtime context** (`handler.injected: true`, from `BaseTest.inject`): device id `1` and default
config. Device session lookups that pass a unique id always succeed; lookups without one return no
session until the decoder has made one lookup with an id (Traccar's test mock). For encoders, the
device's unique id is `123456789012345` unless a stub says otherwise. Decoders are called with no
channel and no remote address.

**Config.** `config` lists the setter calls made on the handler before this case
(`setModelOverride`, `setFormat`, `setConfig`, ...), cumulative and in order. Apply only the calls
added since the previous step of the same session. `stubs` lists Mockito stubs in effect
(`when(x.m(args)).thenReturn(v)`): `target` is `mock:<Class>` for a mock or `device` for the
encoder's device. Constructor arguments are `{type, value}`, `{mock}` or `{localDateTime}`
(a `java.util.Date` built from a local time in the JVM zone; `date: "today"` means the current date).

**Inputs.**

- `binary`: the hex bytes as a buffer. `parts` is present when the test concatenated buffers.
- `text`: passed to the decoder as a Java `String`, not bytes.
- `buffer`: bytes of `text` in ISO-8859-1 (`hex` has them; unmappable characters become `3f`).
- `http`: a full HTTP/1.1 request (`method`, `url`, `headers` as `[name, value]` pairs, `body`).
- `httpResponse`: a 200 response with `body`.
- `mqtt`: an MQTT message built with Netty's `MqttMessageBuilders.<message>()`, with each builder
  call in `fields` (`payload` is an input, `qos` the enum name).
- `command`: for encoders, `deviceId`, `type` and `attributes` of a `Command`.

**Expectations.**

- Decoder (`expect.positions`, `verify` = `null` / `position` / `positions`): the decoder must return
  exactly `count` positions (`null` means nothing or an empty list). Each position:
  - `checks` is the test's sanity mode. `all`: server time and fix time set, fix time after
    1999-01-01 and less than 25 h in the future, latitude within [-90, 90], longitude within
    [-180, 180], altitude within [-12262, 18000], speed within [0, 869] knots, course within
    [0, 360], protocol set, device id > 0, plus the `attributes` checks. `attributes`: the attribute
    map isn't empty, and known keys have the right types (`index`, `hdop`, `vdop`, `pdop`, `sat`,
    `satVisible`, `rssi`, `odometer`, `rpm`, `fuel`, `fuelUsed`, `power`, `battery`, `steps`,
    `hours` are numbers; `charge`, `ignition`, `motion`, `archive`, `roaming` booleans;
    `driverUniqueId` and `result` strings; `batteryLevel` 0-100), cell towers have mcc and mnc 0-999,
    lac 1-65535, cid 0-268435455, and Wi-Fi MACs look like `aa:bb:cc:dd:ee:ff`. `all` includes these
    attribute checks, without requiring a non-empty map. `none`: only the explicit checks.
  - `location`: `fixTime` (also as epoch ms), `valid`, `latitude`, `longitude`, latitude and longitude
    within 0.00001. `speed` (knots), `course`, `altitude`, `accuracy` within 0.00001.
    `deviceTime` and `outdated` exact.
  - `attributes`: `Objects.equals(expected, actual)`, so the Java type matters: `{"value": 1, "type":
    "int"}` doesn't match a decoded `1L` or `1.0`. Doubles compare exactly. `type: "null"` means the
    attribute must be absent. Longs beyond 2^53 are decimal strings.
  - `network`: `mode: "match"` checks the listed fields of each cell (`mcc`, `mnc`, `lac`, `cid`,
    `signal`) and Wi-Fi access point (`mac`, `signal`), in order, with the count equal when the
    list isn't empty; an empty list isn't checked. `mode: "equals"` is `Network.equals` against
    `new Network(cells...)`: the same set of towers (order-insensitive, tower `radioType` null and
    `signal` null unless given), Wi-Fi access points null, network `radioType` `"gsm"` (the model's
    default), home MCC/MNC and carrier null.
- Frame decoder (`expect.frames`): writing the input to the channel yields exactly these frames.
- Encoder (`expect.messages`): encoding the command yields these messages (`binary` hex or `text`).
- Frame encoder (`expect.frames`): writing the buffer outbound yields these frames.

**Other fields.** `test.disabled` marks cases from `@Disabled` tests (3 cases; their expectations
may be wrong). `test.assumptions` holds JUnit assumptions (`At2000ProtocolDecoderTest` runs only
when `CI=true`). `unparsed` holds the raw Java of anything that couldn't be structured, with the
line and a reason, so nothing is dropped silently; it's empty at v6.18.1.

## Known gaps

- Six `@Test` methods have no `verify*` call and yield no cases; they're listed in
  `index.json` under `skippedMethods`. Four test helper functions directly (Gator `decodeId`, Khd
  `readIdentifiers` and `encodeIdentifier`, PacificTrack `readBitExt`); `ApelProtocolDecoderTest`
  is commented out; `IotmProtocolEncoderTest` checks an MQTT payload from `encodeCommand()`
  with `assertEquals`, so its one encoder vector isn't a case.
- `index.json` `otherStatements` lists the rest that isn't a case: the At2000 assumption and
  `Mockito.verify(mediaManager).writeFile(...)` after the Watch voice-message case.
- The Watch voice-message case needs a media manager that returns `mock.amr`; the Gator encoder
  case needs device unique id `13332082112`; the Eelink encoder cases need the paired decoder's
  `getHeader(1)`. These are in `stubs`.
- `ItsProtocolEncoder` isn't wired into `ItsProtocol`'s pipeline in Traccar; its case is filed
  under `its` by the test class name (`index.json` `unmappedHandlers`).
- The fixtures hold what the tests assert, not everything a decoder outputs. Of 4080 expected
  positions, 3487 have no explicit field check, only the sanity checks of their `checks` mode
  (141 of them with `checks: "none"`, so only the position count is checked). The golden outputs
  below close that gap.

## Golden outputs (full Traccar output)

The strongest parity check is the complete `Position` Traccar produces for each input.
`golden/java/org/traccar/FleetGoldenDumpTest.java` replays every case through Traccar the way
`ProtocolTest` does: same handler class and constructor arguments, `BaseTest.inject`, config calls
and Mockito stubs applied between steps, `decoder.decode(null, null, msg)` for decoders and Netty's
`EmbeddedChannel` for frame decoders and encoders, one instance per session. It writes
`<protocol>.json` with, per case, the decoded positions serialized by Traccar's API `ObjectMapper`
(`MainModule.provideObjectMapper`, keys sorted, `serverTime` dropped, `outdated` added) plus
`attributeTypes` (the Java class of each attribute), or the frames and messages as hex or text, or
the exception Traccar threw. It runs everything twice, 1.5 s apart, and replaces values that differ
with `<volatile>` and ISO times within 36 h of the run with `<now-relative>` (decoders that fill in
the current time or date).

`bun run check-golden --golden=<dir>` checks golden output against the fixtures with the same
assertions as `ProtocolTest` (it's also a reference for checking a Fleet decoder's output).

`.github/workflows/fixtures.yml`, job `golden`: checks out traccar v6.18.1, copies the dumper into
its test sources, runs `./gradlew test --tests org.traccar.FleetGoldenDumpTest` with
`FLEET_FIXTURES_DIR`, `FLEET_GOLDEN_OUT` and `TZ=UTC`, runs `check-golden` on the result, uploads
`golden-out/` as the artifact `golden-v6.18.1`, and fails if committed `golden/*.json` files differ.
The job is advisory (`continue-on-error`) until the repository variable `FLEET_GOLDEN_REQUIRED` is
set to `true`.

No golden files are committed. Two local runs on the same day were byte-identical, but some
decoders derive dates from the clock (2026 dates in the output can be either real test data or
"this year"), so check that runs on different days match before committing the artifact to
`harness/fixtures/golden/`.

## Status

Run locally on 2026-12-24 against traccar v6.18.1 (JDK 21, the repository's Gradle wrapper 9.8.2):

- `bun run extract`, `check`, `validate`, `test`: pass (26 tests).
- Golden dump: 3611 cases, 2 Traccar exceptions, both in `@Disabled` tests
  (`CellocatorProtocolEncoderTest`, `SuntechProtocolDecoderTest.testDecodeCrash`).
- `check-golden` on that output: 3608 passed, 0 failed, 3 failing cases in `@Disabled` tests
  (ignored). Every expectation in the fixtures holds for what Traccar's own code produces.
- The GitHub Actions workflow itself hasn't run yet. Locally, Maven Central (`repo.maven.apache.org`)
  answered 429, so dependencies came from Google's Maven Central mirror through a Gradle init
  script that isn't part of this repository; the workflow uses Traccar's build unchanged.
