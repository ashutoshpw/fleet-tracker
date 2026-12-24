// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2016 - 2018 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use std::collections::HashMap;

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("ais").tcp(|pipeline, _config| {
        pipeline.string_decoder().decoder(AisDecoder);
    })
}

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("!AIVDM,")
        .number("(d+),") // count
        .number("(d+),") // index
        .number("(d+)?,") // id
        .expression(".,") // radio channel
        .expression("([^,]+),") // payload
        .any()
        .compile()
});

struct AisDecoder;

fn decode_payload(ctx: &mut Context, buf: &mut BitBuffer) -> Result<Option<Position>> {
    let kind = buf.read_unsigned(6)?;
    if !matches!(kind, 1 | 2 | 3 | 18) {
        return Ok(None);
    }

    buf.read_unsigned(2)?;
    let mmsi = buf.read_unsigned(30)?;

    let Some(session) = ctx.device_session(&[&mmsi.to_string()])? else { return Ok(None) };
    let mut position = ctx.new_position(&session);

    position.set_time(Date::now());

    if kind == 18 {
        buf.read_unsigned(8)?; // reserved
    } else {
        position.set(Position::KEY_STATUS, buf.read_unsigned(4)?);
        position.set("turn", buf.read_signed(8)?);
    }

    position.set_speed(buf.read_unsigned(10)? as f64 / 10.0);
    position.set_valid(buf.read_unsigned(1)? != 0);
    position.set_longitude(buf.read_signed(28)? as f64 / 10000.0 / 60.0)?;
    position.set_latitude(buf.read_signed(27)? as f64 / 10000.0 / 60.0)?;
    position.set_course(buf.read_unsigned(12)? as f64 / 10.0);

    position.set("heading", buf.read_unsigned(9)?);

    Ok(Some(position))
}

impl ProtocolDecoder for AisDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let message = message.into_text()?;

        let mut positions = Vec::new();
        let mut buffers: HashMap<i32, BitBuffer> = HashMap::new();

        for sentence in java::split(&message, "\r\n") {
            let mut parser = Parser::new(&PATTERN, sentence);
            if !parser.matches() {
                continue;
            }

            let count = parser.next_int_or(0)?;
            let index = parser.next_int_or(0)?;
            let id = parser.next_int_or(0)?;
            let payload: Vec<u8> =
                parser.next_str()?.chars().map(|c| if c.is_ascii() { c as u8 } else { b'?' }).collect();

            let position = if count == 1 {
                let mut bits = BitBuffer::default();
                bits.write_encoded(&payload);
                decode_payload(ctx, &mut bits)?
            } else {
                let bits = buffers.entry(id).or_default();
                bits.write_encoded(&payload);
                if count == index {
                    let position = decode_payload(ctx, bits)?;
                    buffers.remove(&id);
                    position
                } else {
                    None
                }
            };
            positions.extend(position);
        }

        Ok(Some(positions))
    }
}

fleet_core::protocol_test!("ais", |pipeline, class, _args| match class {
    "AisProtocolDecoder" => {
        pipeline.decoder(AisDecoder);
    }
    other => panic!("{other}"),
});
