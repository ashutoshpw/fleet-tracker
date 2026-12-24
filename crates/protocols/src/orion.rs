// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2014 - 2018 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("orion").tcp(|pipeline, _config| {
        pipeline.frame(OrionFrameDecoder).decoder(OrionDecoder);
    })
}

const MSG_USERLOG: i32 = 0;
const MSG_SYSLOG: i32 = 3;

struct OrionFrameDecoder;

impl FrameDecoder for OrionFrameDecoder {
    fn decode(&mut self, _ctx: &mut Context, buf: &mut ByteBuf) -> Result<Option<ByteBuf>> {
        let mut length = 6;
        if buf.readable_bytes() < length {
            return Ok(None);
        }

        let start = buf.reader_index();
        let kind = buf.get_unsigned_byte(start + 2)? & 0x0f;

        if kind == MSG_USERLOG && buf.readable_bytes() >= length + 5 {
            let mut index = start + 3;
            let count = buf.get_unsigned_byte(index)? & 0x0f;
            index += 5;
            length += 5;

            for _ in 0..count {
                if buf.readable_bytes() < length {
                    return Ok(None);
                }
                let log_length = buf.get_unsigned_byte(index + 1)?;
                index += log_length;
                length += log_length;
            }
        } else if kind == MSG_SYSLOG && buf.readable_bytes() >= length + 12 {
            length += buf.get_unsigned_short_le(start + 8)?;
        } else {
            return Ok(None);
        }

        if buf.readable_bytes() >= length { buf.read_slice(length).map(Some) } else { Ok(None) }
    }
}

fn send_response(ctx: &mut Context, buf: &ByteBuf) -> Result<()> {
    let end = buf.writer_index();
    let mut response = ByteBuf::new();
    response
        .write_byte(b'*' as i32)
        .write_short(buf.get_unsigned_short(end - 2)?)
        .write_byte(buf.get_unsigned_byte(end - 3)?);
    ctx.write(response);
    Ok(())
}

fn convert_coordinate(raw: i32) -> f64 {
    let degrees = raw / 1000000;
    let minutes = (raw % 1000000) as f64 / 10000.0;
    degrees as f64 + minutes / 60.0
}

struct OrionDecoder;

impl ProtocolDecoder for OrionDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;

        buf.skip_bytes(2)?; // header
        let kind = buf.read_unsigned_byte()? & 0x0f;
        if kind != MSG_USERLOG {
            return Ok(None);
        }

        let header = buf.read_unsigned_byte()?;
        if header & 0x40 != 0 {
            send_response(ctx, &buf)?;
        }

        let id = buf.read_unsigned_int()?.to_string();
        let Some(session) = ctx.device_session(&[&id])? else { return Ok(None) };

        let mut positions = Vec::new();
        for _ in 0..header & 0x0f {
            let mut position = ctx.new_position(&session);

            position.set(Position::KEY_EVENT, buf.read_unsigned_byte()?);
            buf.read_unsigned_byte()?; // length
            position.set(Position::KEY_FLAGS, buf.read_unsigned_short_le()?);

            position.set_latitude(convert_coordinate(buf.read_int_le()?))?;
            position.set_longitude(convert_coordinate(buf.read_int_le()?))?;
            position.set_altitude(buf.read_short_le()? as f64 / 10.0);
            position.set_course(buf.read_unsigned_short_le()? as f64);
            position.set_speed(buf.read_unsigned_short_le()? as f64 * 0.0539957);

            let date = DateBuilder::new()
                .set_date(buf.read_unsigned_byte()?, buf.read_unsigned_byte()?, buf.read_unsigned_byte()?)
                .set_time(buf.read_unsigned_byte()?, buf.read_unsigned_byte()?, buf.read_unsigned_byte()?);
            position.set_time(date.get_date());

            let satellites = buf.read_unsigned_byte()?;
            position.set_valid(satellites >= 3);
            position.set(Position::KEY_SATELLITES, satellites);

            positions.push(position);
        }

        Ok(Some(positions))
    }
}

fleet_core::protocol_test!("orion", |pipeline, class, _args| match class {
    "OrionProtocolDecoder" => {
        pipeline.decoder(OrionDecoder);
    }
    other => panic!("{other}"),
});
