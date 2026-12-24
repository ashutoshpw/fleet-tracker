---
type: Guide
title: Port a protocol
description: How a Traccar protocol becomes one Rust file in crates/protocols, and how it is checked.
---

# Port a protocol

Each Traccar protocol is one file, `crates/protocols/src/<name>.rs`, where `<name>` is the Java class name without `Protocol`, in lower case. It holds the frame decoder, decoder and encoder of that protocol, and one public function, `protocol()`.

Start from three finished files: `freedom.rs` (text), `noran.rs` (binary, with commands) and `osmand.rs` (HTTP and JSON). They use `fleet_core::prelude::*`. The runtime in `crates/core/src` is short; read `buf.rs`, `pattern.rs`, `model.rs`, `context.rs`, `pipeline.rs`, `frame.rs`, `util.rs`, `date.rs` and `java.rs` before the first port.

## Rules

- Port line by line. Keep the order of reads, the order of checks and every quirk. Traccar's output is the specification, even where it looks wrong.
- Buffer reads return `Result`; add `?`. An error means the same as an exception in Java: the message is dropped. Where Java catches an exception and goes on, match on the `Result`.
- No `unwrap`, `expect`, slicing or indexing on data from a device. Use `java::at`, `java::substring`, `get`. Regular expressions in statics may panic, since tests compile them.
- Number types show in the output. Java `int`, `short` and `byte` become `i32`, `long` becomes `i64`, and `position.set(key, value)` keeps the difference: an `i32` is stored as an integer, an `i64` as a long, an `f64` as a double. Check the Java type of the expression, including `x * 0.1` (double), `int / int` (int) and casts.
- Arithmetic wraps, as in Java. Shifts by a variable use `wrapping_shl` and `wrapping_shr`. `>>>` on an `int` is a shift of the value cast to `u32`.
- `(short)`, `(byte)` and `(int)` casts are `as i16 as i32`, `as i8 as i32` and `as i32`. A Java cast from `double` to `int` saturates, and so does Rust's.
- `position.set` ignores `None` and `""`, as in Java. `position.add` takes an optional pair.
- `read_string` and `to_ascii` decode like Netty 4.2 does for ASCII: a byte above 127 becomes the Latin-1 character with the same number. Use `to_utf8` where Java names UTF-8, and `java::ascii_bytes` where Java calls `getBytes(US_ASCII)`.
- Java's `trim()` is `java::trim`. Rust's own `trim` keeps control characters.
- `String.format` becomes `format!`. A number joined to text prints as in Java; for an `f64` use `java::double_to_string`.
- `java.util.regex` patterns built with `Pattern.compile` use `Pattern::new`. `PatternBuilder` has the same methods in snake case. A Java `PatternBuilder` without `Parser` works the same way.
- The system time zone of the server is UTC.
- Decoder state that Java keeps in fields stays in fields of the Rust struct. State that an encoder or frame decoder reads from the decoder goes in `ctx.state::<T>()`.
- Values kept on Java's `DeviceSession` with `set` and `get` use the same methods on the session.
- `init()` in Java reads the configuration once. In Rust, pass `config` from the pipeline closure to the decoder's `new`.
- A setter that Traccar's tests call, such as `setFormat`, is applied in `configure(&mut self, setting, value)`.
- Use Rust names: `snake_case` functions, enums where they help, `match` instead of long `if` chains when the order of checks stays the same. Keep Java's constant names.
- Start the file with the copyright lines of all Java files it came from, merged into one line, as the examples do.

## Check it

`crates/protocols/vectors/<name>.json` holds every input from Traccar's own tests with the complete output Traccar 6.18.1 gave: positions with all fields, attribute types, frames, encoded commands, and replies to the device. `fleet_core::protocol_test!` at the end of each file runs them.

```sh
cargo test -p fleet-protocols gt06
```

A protocol is done when its test passes with no change to the vectors. Traccar has no tests for `apel`, `carcell` and `mta6`. The vectors of the first two were recorded from Traccar with made-up input; `mta6` has only its own unit tests.

The vectors come from `harness/fixtures` and a recording of Traccar's classes. `crates/protocols/tools/build-vectors.py` joins them.
