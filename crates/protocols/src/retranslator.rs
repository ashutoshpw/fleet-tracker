// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2018 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("retranslator").tcp(|pipeline, _config| {
        pipeline.frame(RetranslatorFrameDecoder).decoder(RetranslatorDecoder);
    })
}

struct RetranslatorFrameDecoder;

impl FrameDecoder for RetranslatorFrameDecoder {
    fn decode(&mut self, _ctx: &mut Context, buf: &mut ByteBuf) -> Result<Option<ByteBuf>> {
        let length = buf.get_int_le(buf.reader_index())?.wrapping_add(4);
        if buf.readable_bytes() >= length { buf.read_slice(length).map(Some) } else { Ok(None) }
    }

    fn max_frame_length(&self) -> i32 {
        MAX_FRAME_LENGTH_LARGE
    }
}

/// Text up to a zero byte, which is consumed too.
/// Netty decodes ASCII one byte per character, so bytes above 127 stay as they are.
fn read_terminated_string(buf: &mut ByteBuf) -> Result<String> {
    let length = buf.bytes_before(0);
    let text = text::decode_latin1(&buf.read_bytes(length)?);
    buf.read_byte()?;
    Ok(text)
}

struct RetranslatorDecoder;

impl ProtocolDecoder for RetranslatorDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        ctx.write(ByteBuf::from([0x11]));

        let mut buf = message.into_binary()?;

        buf.read_unsigned_int()?; // length

        let id = read_terminated_string(&mut buf)?;
        let Some(session) = ctx.device_session(&[&id])? else { return Ok(None) };
        let mut position = ctx.new_position(&session);
        position.set_time(Date::from_seconds(buf.read_unsigned_int()?));

        buf.read_unsigned_int()?; // bit flags

        while buf.is_readable() {
            buf.read_unsigned_short()?; // block type
            let block_length = buf.read_unsigned_int()?;
            let block_end = i32::try_from(block_length + buf.reader_index() as i64)?;
            buf.read_unsigned_byte()?; // security attribute
            let data_type = buf.read_unsigned_byte()?;

            let name = read_terminated_string(&mut buf)?;

            if name == "posinfo" {
                position.set_valid(true);
                position.set_longitude(buf.read_double_le()?)?;
                position.set_latitude(buf.read_double_le()?)?;
                position.set_altitude(buf.read_double_le()?);
                position.set_speed(units::knots_from_kph(buf.read_short()? as f64));
                position.set_course(buf.read_short()? as f64);
                position.set(Position::KEY_SATELLITES, buf.read_byte()?);
            } else {
                match data_type {
                    1 => position.set(name, read_terminated_string(&mut buf)?),
                    3 => position.set(name, buf.read_int()?),
                    4 => position.set(name, buf.read_double_le()?),
                    5 => position.set(name, buf.read_long()?),
                    _ => {}
                }
            }

            buf.set_reader_index(block_end)?;
        }

        if position.latitude == 0.0 && position.longitude == 0.0 {
            let time = position.device_time;
            ctx.last_location(&mut position, time);
        }

        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("retranslator", |pipeline, class, _args| match class {
    "RetranslatorFrameDecoder" => {
        pipeline.frame(RetranslatorFrameDecoder);
    }
    "RetranslatorProtocolDecoder" => {
        pipeline.decoder(RetranslatorDecoder);
    }
    other => panic!("{other}"),
});
