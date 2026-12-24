// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2022 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("g1rus").tcp(|pipeline, _config| {
        pipeline.frame(G1rusFrameDecoder).string_encoder().decoder(G1rusDecoder);
    })
}

/// Takes everything received so far as one frame and removes the escaping.
struct G1rusFrameDecoder;

impl FrameDecoder for G1rusFrameDecoder {
    fn decode(&mut self, _ctx: &mut Context, buf: &mut ByteBuf) -> Result<Option<ByteBuf>> {
        let mut result = ByteBuf::new();
        while buf.is_readable() {
            let b = buf.read_unsigned_byte()?;
            if b == 0x1B {
                let extension = buf.read_unsigned_byte()?;
                result.write_byte(if extension == 0x00 { 0x1B } else { 0xF8 });
            } else {
                result.write_byte(b);
            }
        }
        Ok(Some(result))
    }
}

const MSG_REGULAR: i32 = 1;
const MSG_MIXED: i32 = 4;

fn read_string(buf: &mut ByteBuf) -> Result<String> {
    let length = buf.read_unsigned_byte()? & 0xF;
    buf.read_string(length)
}

fn skip_block(buf: &mut ByteBuf) -> Result<()> {
    let length = buf.read_unsigned_byte()?;
    buf.skip_bytes(length)
}

fn read_analog(buf: &mut ByteBuf) -> Result<i32> {
    Ok(buf.read_unsigned_short()? * 110 / 4096 - 10)
}

fn decode_regular(ctx: &Context, session: &DeviceSession, buf: &mut ByteBuf, kind: i32) -> Result<Position> {
    let mut position = ctx.new_position(session);
    position.set_time(Date::from_seconds(buf.read_unsigned_int_le()? + 946684800));

    if bits::check(kind, 6) {
        position.set(Position::KEY_EVENT, buf.read_unsigned_byte()?);
    }

    let data_mask = buf.read_unsigned_short()?;

    if bits::check(data_mask, 0) {
        buf.read_unsigned_byte()?; // length
        read_string(buf)?; // device name
        position.set(Position::KEY_VERSION_FW, read_string(buf)?);
        position.set(Position::KEY_VERSION_HW, read_string(buf)?);
    }

    if bits::check(data_mask, 1) {
        buf.read_unsigned_byte()?; // length
        let location_mask = buf.read_unsigned_short()?;
        if bits::check(location_mask, 0) {
            let validity = buf.read_unsigned_byte()?;
            position.set(Position::KEY_SATELLITES, bits::to(validity, 5));
            position.set_valid(bits::between(validity, 5, 7) == 2);
        }
        if bits::check(location_mask, 1) {
            position.set_latitude(buf.read_int()? as f64 / 1000000.0)?;
            position.set_longitude(buf.read_int()? as f64 / 1000000.0)?;
        }
        if bits::check(location_mask, 2) {
            position.set_speed(buf.read_unsigned_short()? as f64);
        }
        if bits::check(location_mask, 3) {
            position.set_course(buf.read_unsigned_short()? as f64);
        }
        if bits::check(location_mask, 4) {
            position.set_altitude(buf.read_short()? as f64);
        }
        if bits::check(location_mask, 5) {
            position.set(Position::KEY_HDOP, buf.read_unsigned_short()?);
        }
        if bits::check(location_mask, 6) {
            position.set(Position::KEY_VDOP, buf.read_unsigned_short()?);
        }
    }

    if bits::check(data_mask, 2) {
        skip_block(buf)?;
    }

    if bits::check(data_mask, 3) {
        skip_block(buf)?;
    }

    if bits::check(data_mask, 4) {
        buf.read_unsigned_byte()?; // length
        position.set(Position::KEY_POWER, read_analog(buf)?);
        position.set(Position::KEY_BATTERY, read_analog(buf)?);
        position.set(Position::KEY_DEVICE_TEMP, read_analog(buf)?);
    }

    if bits::check(data_mask, 5) {
        skip_block(buf)?;
    }

    if bits::check(data_mask, 7) {
        skip_block(buf)?;
    }

    Ok(position)
}

struct G1rusDecoder;

impl ProtocolDecoder for G1rusDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;

        buf.read_unsigned_byte()?; // header
        buf.read_unsigned_byte()?; // version

        let kind = buf.read_unsigned_byte()?;
        let imei = buf.read_long()?.to_string();
        buf.set_reader_index(buf.reader_index() - 1)?;
        let Some(session) = ctx.device_session(&[&imei])? else { return Ok(None) };

        match bits::to(kind, 6) {
            MSG_REGULAR => Ok(Some(vec![decode_regular(ctx, &session, &mut buf, kind)?])),
            MSG_MIXED => {
                let mut positions = Vec::new();
                while buf.readable_bytes() > 5 {
                    let length = buf.read_unsigned_short()?;
                    let subtype = buf.read_unsigned_byte()?;
                    if bits::to(subtype, 6) == MSG_REGULAR {
                        positions.push(decode_regular(ctx, &session, &mut buf, subtype)?);
                    } else {
                        buf.skip_bytes(length - 1)?;
                    }
                }
                Ok((!positions.is_empty()).then_some(positions))
            }
            _ => Ok(None),
        }
    }
}

fleet_core::protocol_test!("g1rus", |pipeline, class, _args| match class {
    "G1rusFrameDecoder" => {
        pipeline.frame(G1rusFrameDecoder);
    }
    "G1rusProtocolDecoder" => {
        pipeline.decoder(G1rusDecoder);
    }
    other => panic!("{other}"),
});
