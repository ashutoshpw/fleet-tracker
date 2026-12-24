// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("teltonikairidium").tcp(|pipeline, _config| {
        pipeline.frame(LengthFieldBasedFrameDecoder::new(MAX_FRAME_LENGTH, 1, 2)).decoder(TeltonikaIridiumDecoder);
    })
}

struct TeltonikaIridiumDecoder;

fn decode_position(mut position: Position, data: &mut ByteBuf) -> Result<Position> {
    position.set_time(Date::from_seconds(data.read_unsigned_int()?));
    position.set_longitude(data.read_unsigned_medium()? as f64 * 360.0 / 0xffffff as f64 - 180.0)?;
    position.set_latitude(data.read_unsigned_medium()? as f64 * 180.0 / 0xffffff as f64 - 90.0)?;

    let event = data.read_unsigned_byte()?;
    position.set(Position::KEY_EVENT, event);
    if event == 247 {
        position.add_alarm(Position::ALARM_ACCIDENT);
    }

    let io = data.read_unsigned_byte()?;
    for i in 1..=4 {
        position.set(format!("{}{i}", Position::PREFIX_IN), bits::check(io, 8 - i));
        position.set(format!("{}{i}", Position::PREFIX_OUT), bits::check(io, 4 - i));
    }
    data.read_unsigned_byte()?; // reserved

    let speed = data.read_unsigned_byte()?;
    if speed != 0xff {
        position.set_valid(true);
        position.set_speed(units::knots_from_kph(speed as f64));
    }

    Ok(position)
}

impl ProtocolDecoder for TeltonikaIridiumDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;

        buf.read_unsigned_byte()?; // protocol revision
        buf.read_unsigned_short()?; // length

        let mut session = None;
        let mut positions = Vec::new();

        while buf.is_readable() {
            let kind = buf.read_unsigned_byte()?;
            let length = buf.read_unsigned_short()?;
            let mut data = buf.read_slice(length)?;

            if kind == 0x01 {
                data.read_unsigned_int()?; // reference
                let imei = data.read_string(15)?;
                session = ctx.device_session(&[&imei])?;
                if session.is_none() {
                    return Ok(None);
                }
            } else if kind == 0x02 {
                while data.is_readable() {
                    let session = session.as_ref().context("positions before device id")?;
                    positions.push(decode_position(ctx.new_position(session), &mut data)?);
                }
            }
        }

        Ok((!positions.is_empty()).then_some(positions))
    }
}

fleet_core::protocol_test!("teltonikairidium", |pipeline, class, _args| match class {
    "TeltonikaIridiumProtocolDecoder" => {
        pipeline.decoder(TeltonikaIridiumDecoder);
    }
    other => panic!("{other}"),
});
