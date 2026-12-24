# Traccar (third-party material)

Fleet is a rewrite of [Traccar](https://github.com/traccar/traccar), an open-source GPS tracking
server by Anton Tananaev and contributors, licensed under the Apache License 2.0. The full license
text is in [LICENSE.txt](LICENSE.txt), copied unchanged from Traccar's repository.

## What this repository takes from Traccar

| What | Where in Fleet | Taken from | Changes |
| --- | --- | --- | --- |
| Protocol decoder, frame decoder and encoder test inputs and expectations | `harness/fixtures/protocols/*.json`, `harness/fixtures/index.json` | `src/test/java/org/traccar/protocol/*Test.java` at tag **v6.18.1** (commit `2129b16ddc61affe39c923c2918a968ff0c11726`) | Transformed from Java test code into JSON by `harness/fixtures/tools/extract.ts`: hex lowercased, constants such as `Position.KEY_*` resolved to their string values from `src/main/java/org/traccar/model/Position.java` and other Traccar sources, helper calls turned into structured data. |
| Constant values (attribute keys, alarm names, command types) | inside the same JSON files | `src/main/java/org/traccar/**` at v6.18.1 | Only their values, as part of the transformed expectations. |

Each generated JSON file carries `"source": "traccar v6.18.1, Apache-2.0"`.

`harness/fixtures/golden/java/org/traccar/FleetGoldenDumpTest.java` is Fleet's own code. It is copied
into a Traccar checkout in CI and runs against Traccar's code there; no Traccar code is vendored for it.

Traccar's OpenAPI specification is vendored separately in `harness/contract/spec/`, with its own copy of the license.

Traccar's repository has no NOTICE file at v6.18.1.

Copyright 2012 - 2026 Anton Tananaev and Traccar contributors, including Anatoliy Golubev (named in `AdmProtocolEncoderTest.java`). Licensed under the Apache License, Version 2.0.
