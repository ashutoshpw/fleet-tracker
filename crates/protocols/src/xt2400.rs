// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2017 - 2020 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use std::collections::HashMap;

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("xt2400").udp(|pipeline, config| {
        let mut decoder = Xt2400Decoder::default();
        if let Some(config) = config.get_string(&keys::PROTOCOL_CONFIG.with_prefix("xt2400"))
            && let Err(error) = decoder.set_config(&config)
        {
            tracing::error!(%error, "invalid configuration of xt2400");
        }
        pipeline.decoder(decoder);
    })
}

static PATTERN_CONFIG: LazyLock<Pattern> =
    LazyLock::new(|| Pattern::new(":wycfg pcr\\[\\d+\\] ([0-9a-fA-F]{2})[0-9a-fA-F]{2}([0-9a-fA-F]+)"));

fn get_tag_length(tag: i32) -> Result<i32> {
    Ok(match tag {
        0x01 | 0x02 | 0x04 | 0x0b..=0x0d | 0x12 | 0x13 | 0x16 | 0x17 | 0x1c | 0x1f | 0x23 | 0x2c | 0x2d => 1,
        0x30..=0x3e | 0x40 | 0x41 | 0x53 | 0x66 | 0x69 | 0x6a | 0x93 | 0x94 | 0x96 => 1,
        0x05 | 0x09 | 0x0a | 0x14 | 0x15 | 0x1d | 0x1e | 0x24 | 0x26 | 0x42..=0x49 => 2,
        0x57..=0x5a | 0x6b | 0x6f | 0x7a..=0x86 | 0xc8 => 2,
        0x03 | 0x06..=0x08 | 0x0e..=0x11 | 0x18..=0x1b | 0x20..=0x22 | 0x2e | 0x2f | 0x4a..=0x52 => 4,
        0x54..=0x56 | 0x5b..=0x62 | 0x68 | 0x6e | 0x71 | 0x72 | 0x74..=0x79 | 0x87..=0x8d => 4,
        0x95 => 24,
        0xd0 => 21,
        _ => bail!("Unknown tag: 0x{tag:02X}"),
    })
}

#[derive(Default)]
struct Xt2400Decoder {
    /// Tags of each message type.
    formats: HashMap<i32, Vec<u8>>,
}

impl Xt2400Decoder {
    fn set_config(&mut self, config: &str) -> Result<()> {
        let mut parser = Parser::new(&PATTERN_CONFIG, config);
        while parser.find() {
            let kind = java::parse_int_radix(parser.next_str()?, 16)?;
            self.formats.insert(kind, data::parse_hex(parser.next_str()?)?);
        }
        Ok(())
    }
}

impl ProtocolDecoder for Xt2400Decoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;

        let format = if self.formats.len() > 1 {
            self.formats.get(&buf.get_unsigned_byte(buf.reader_index())?)
        } else {
            self.formats.values().next()
        };
        let Some(format) = format else { return Ok(None) };

        let mut position = Position::new(ctx.protocol());

        for tag in format {
            match *tag as i32 {
                0x03 => {
                    let id = buf.read_unsigned_int()?.to_string();
                    let Some(session) = ctx.device_session(&[&id])? else { return Ok(None) };
                    position.set_device_id(session.device_id);
                }
                0x04 => position.set(Position::KEY_EVENT, buf.read_unsigned_byte()?),
                0x05 => position.set(Position::KEY_INDEX, buf.read_unsigned_short()?),
                0x06 => position.set_time(Date::from_seconds(buf.read_unsigned_int()?)),
                0x07 => position.set_latitude(buf.read_int()? as f64 / 1000000.0)?,
                0x08 => position.set_longitude(buf.read_int()? as f64 / 1000000.0)?,
                0x09 => position.set_altitude(buf.read_short()? as f64 / 10.0),
                0x0a => position.set_course(buf.read_short()? as f64 / 10.0),
                0x0b => position.set_speed(units::knots_from_kph(buf.read_unsigned_byte()? as f64)),
                0x10 => position.set(Position::KEY_ODOMETER_TRIP, buf.read_unsigned_int()?),
                0x12 => position.set(Position::KEY_HDOP, buf.read_unsigned_byte()? as f64 / 10.0),
                0x13 => position.set(Position::KEY_SATELLITES, buf.read_unsigned_byte()?),
                0x14 => position.set(Position::KEY_RSSI, buf.read_short()?),
                0x16 => position.set(Position::KEY_BATTERY, buf.read_unsigned_byte()? as f64 / 10.0),
                0x17 => position.set(Position::KEY_POWER, buf.read_unsigned_byte()? as f64 / 10.0),
                0x57 => position.set(Position::KEY_OBD_SPEED, buf.read_unsigned_short()?),
                0x65 => position.set(Position::KEY_VIN, buf.read_string(17)?),
                0x6C => {
                    buf.read_unsigned_byte()?; // mil
                    let ecu_count = buf.read_unsigned_byte()?;
                    for _ in 0..ecu_count {
                        buf.read_unsigned_byte()?; // ecu id
                        let count = buf.read_unsigned_byte()?;
                        buf.skip_bytes(count * 6)?;
                    }
                }
                // Java `trim()` also removes control characters.
                0x73 => position.set(Position::KEY_VERSION_FW, buf.read_string(16)?.trim_matches(|c: char| c <= ' ')),
                tag => buf.skip_bytes(get_tag_length(tag)?)?,
            }
        }

        if position.latitude != 0.0 && position.longitude != 0.0 {
            position.set_valid(true);
        } else {
            let time = position.device_time;
            ctx.last_location(&mut position, time);
        }

        Ok(Some(vec![position]))
    }

    fn configure(&mut self, setting: &str, value: &Value) -> Result<()> {
        match setting {
            "setConfig" => self.set_config(value.as_str().unwrap_or_default()),
            _ => bail!("no setting {setting}"),
        }
    }
}

fleet_core::protocol_test!("xt2400", |pipeline, class, _args| match class {
    "Xt2400ProtocolDecoder" => {
        pipeline.decoder(Xt2400Decoder::default());
    }
    other => panic!("{other}"),
});
