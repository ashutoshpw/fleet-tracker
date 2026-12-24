// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2012 - 2021 Anton Tananaev (anton@traccar.org),
// 2017 Anatoliy Golubev (darth.naihil@gmail.com), Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("adm").data_commands(&[Command::TYPE_GET_DEVICE_STATUS, Command::TYPE_CUSTOM]).tcp(
        |pipeline, _config| {
            pipeline.frame(AdmFrameDecoder).string_encoder().encoder(AdmEncoder).decoder(AdmDecoder);
        },
    )
}

/// Whether the message starts with a digit, which means that an IMEI comes before it.
fn starts_with_digit(buf: &ByteBuf) -> Result<bool> {
    Ok((b'0' as i32..=b'9' as i32).contains(&buf.get_unsigned_byte(buf.reader_index())?))
}

struct AdmFrameDecoder;

impl FrameDecoder for AdmFrameDecoder {
    fn decode(&mut self, _ctx: &mut Context, buf: &mut ByteBuf) -> Result<Option<ByteBuf>> {
        if buf.readable_bytes() < 15 + 3 {
            return Ok(None);
        }

        let length = if starts_with_digit(buf)? {
            15 + buf.get_unsigned_byte(buf.reader_index() + 15 + 2)?
        } else {
            buf.get_unsigned_byte(buf.reader_index() + 2)?
        };

        if buf.readable_bytes() >= length { buf.read_slice(length).map(Some) } else { Ok(None) }
    }

    fn max_frame_length(&self) -> i32 {
        MAX_FRAME_LENGTH_LARGE
    }
}

struct AdmEncoder;

impl ProtocolEncoder for AdmEncoder {
    fn encode(&mut self, _ctx: &mut Context, command: &mut Command) -> Result<Option<Message>> {
        Ok(match command.kind.as_str() {
            Command::TYPE_GET_DEVICE_STATUS => Some("STATUS\r\n".into()),
            Command::TYPE_CUSTOM => Some(format!("{}\r\n", command.text(Command::KEY_DATA)).into()),
            _ => None,
        })
    }
}

const CMD_RESPONSE_SIZE: i32 = 0x84;
const MSG_IMEI: i32 = 0x03;

struct AdmDecoder;

fn decode_data(ctx: &mut Context, buf: &mut ByteBuf, kind: i32) -> Decoded {
    let Some(session) = ctx.existing_session()? else { return Ok(None) };

    if bits::to(kind, 2) != 0 {
        return Ok(None);
    }

    let mut position = ctx.new_position(&session);

    position.set(Position::KEY_VERSION_FW, buf.read_unsigned_byte()?);
    position.set(Position::KEY_INDEX, buf.read_unsigned_short_le()?);

    let status = buf.read_unsigned_short_le()?;
    position.set(Position::KEY_STATUS, status);
    position.set_valid(!bits::check(status, 5));
    position.set_latitude(buf.read_float_le()? as f64)?;
    position.set_longitude(buf.read_float_le()? as f64)?;
    position.set_course(buf.read_unsigned_short_le()? as f64 / 10.0);
    position.set_speed(units::knots_from_kph(buf.read_unsigned_short_le()? as f64 / 10.0));

    position.set(Position::KEY_ACCELERATION, buf.read_unsigned_byte()? as f64 / 10.0);
    position.set_altitude(buf.read_short_le()? as f64);
    position.set(Position::KEY_HDOP, buf.read_unsigned_byte()? as f64 / 10.0);
    position.set(Position::KEY_SATELLITES, buf.read_unsigned_byte()? & 0x0f);

    position.set_time(Date::from_seconds(buf.read_unsigned_int_le()?));

    position.set(Position::KEY_POWER, buf.read_unsigned_short_le()? as f64 / 1000.0);
    position.set(Position::KEY_BATTERY, buf.read_unsigned_short_le()? as f64 / 1000.0);

    if bits::check(kind, 2) {
        buf.read_unsigned_byte()?; // vib
        buf.read_unsigned_byte()?; // vib_count

        let out = buf.read_unsigned_byte()?;
        for i in 0..=3 {
            position.set(format!("{}{}", Position::PREFIX_OUT, i + 1), bits::check(out, i) as i32);
        }

        buf.read_unsigned_byte()?; // in_alarm
    }

    if bits::check(kind, 3) {
        for i in 1..=6 {
            position.set(format!("{}{i}", Position::PREFIX_ADC), buf.read_unsigned_short_le()? as f64 / 1000.0);
        }
    }

    if bits::check(kind, 4) {
        for i in 1..=2 {
            position.set(format!("{}{i}", Position::PREFIX_COUNT), buf.read_unsigned_int_le()?);
        }
    }

    if bits::check(kind, 5) {
        for i in 1..=3 {
            position.set(format!("fuel{i}"), buf.read_unsigned_short_le()?);
        }
        for i in 1..=3 {
            position.set(format!("{}{i}", Position::PREFIX_TEMP), buf.read_unsigned_byte()?);
        }
    }

    if bits::check(kind, 6) {
        // The length counts its own byte.
        let end_index = buf.reader_index() + buf.read_unsigned_byte()?;
        while buf.reader_index() < end_index {
            let mask = buf.read_unsigned_byte()?;
            let value = match bits::from(mask, 6) {
                3 => buf.read_long_le()?,
                2 => buf.read_unsigned_int_le()?,
                1 => buf.read_unsigned_short_le()? as i64,
                _ => buf.read_unsigned_byte()? as i64,
            };
            match bits::to(mask, 6) {
                1 => position.set(format!("{}1", Position::PREFIX_TEMP), value),
                2 => position.set(Position::KEY_HUMIDITY, value),
                3 => position.set("illumination", value),
                4 => position.set(Position::KEY_BATTERY, value),
                index => position.set(format!("can{index}"), value),
            }
        }
    }

    if bits::check(kind, 7) {
        position.set(Position::KEY_ODOMETER, buf.read_unsigned_int_le()?);
    }

    Ok(Some(vec![position]))
}

fn parse_command_response(ctx: &mut Context, buf: &mut ByteBuf) -> Decoded {
    let Some(session) = ctx.existing_session()? else { return Ok(None) };
    let mut position = ctx.new_position(&session);

    ctx.last_location(&mut position, None);

    let length = match buf.bytes_before(0) {
        -1 => CMD_RESPONSE_SIZE - 3,
        length => length,
    };
    position.set(Position::KEY_RESULT, buf.read_utf8(length)?);

    Ok(Some(vec![position]))
}

impl ProtocolDecoder for AdmDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;

        if starts_with_digit(&buf)? {
            ctx.device_session(&[&buf.read_utf8(15)?])?;
        }

        buf.read_unsigned_short_le()?; // device id

        if buf.read_unsigned_byte()? == CMD_RESPONSE_SIZE {
            return parse_command_response(ctx, &mut buf);
        }

        let kind = buf.read_unsigned_byte()?;
        if kind == MSG_IMEI {
            ctx.device_session(&[&buf.read_utf8(15)?])?;
            return Ok(None);
        }
        decode_data(ctx, &mut buf, kind)
    }
}

fleet_core::protocol_test!("adm", |pipeline, class, _args| match class {
    "AdmFrameDecoder" => {
        pipeline.frame(AdmFrameDecoder);
    }
    "AdmProtocolDecoder" => {
        pipeline.decoder(AdmDecoder);
    }
    "AdmProtocolEncoder" => {
        pipeline.encoder(AdmEncoder);
    }
    other => panic!("{other}"),
});
