// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2012 - 2018 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("gt02").tcp(|pipeline, _config| {
        pipeline
            .frame(LengthFieldBasedFrameDecoder::with_adjustment(MAX_FRAME_LENGTH, 2, 1, 2, 0))
            .decoder(Gt02Decoder);
    })
}

const MSG_DATA: i32 = 0x10;
const MSG_HEARTBEAT: i32 = 0x1A;
const MSG_RESPONSE: i32 = 0x1C;

struct Gt02Decoder;

impl ProtocolDecoder for Gt02Decoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;

        buf.skip_bytes(2)?; // header
        buf.read_byte()?; // size

        // Zero for location messages
        let power = buf.read_unsigned_byte()?;
        let gsm = buf.read_unsigned_byte()?;

        let id = data::print_hex(&buf.read_bytes(8)?);
        let Some(session) = ctx.device_session(&[java::substring_from(&id, 1)?])? else { return Ok(None) };
        let mut position = ctx.new_position(&session);

        position.set(Position::KEY_INDEX, buf.read_unsigned_short()?);

        match buf.read_unsigned_byte()? {
            MSG_HEARTBEAT => {
                ctx.last_location(&mut position, None);
                position.set(Position::KEY_POWER, power);
                position.set(Position::KEY_RSSI, gsm);
                ctx.write(vec![0x54, 0x68, 0x1A, 0x0D, 0x0A]);
            }
            MSG_DATA => decode_location(&mut position, &mut buf)?,
            MSG_RESPONSE => {
                ctx.last_location(&mut position, None);
                let length = buf.read_unsigned_byte()?;
                position.set(Position::KEY_RESULT, buf.read_string(length)?);
            }
            _ => return Ok(None),
        }

        Ok(Some(vec![position]))
    }
}

fn decode_location(position: &mut Position, buf: &mut ByteBuf) -> Result<()> {
    let date = DateBuilder::new()
        .set_date(buf.read_unsigned_byte()?, buf.read_unsigned_byte()?, buf.read_unsigned_byte()?)
        .set_time(buf.read_unsigned_byte()?, buf.read_unsigned_byte()?, buf.read_unsigned_byte()?);
    position.set_time(date.get_date());

    let mut latitude = buf.read_unsigned_int()? as f64 / (60.0 * 30000.0);
    let mut longitude = buf.read_unsigned_int()? as f64 / (60.0 * 30000.0);

    position.set_speed(units::knots_from_kph(buf.read_unsigned_byte()? as f64));
    position.set_course(buf.read_unsigned_short()? as f64);

    buf.skip_bytes(3)?; // reserved

    let flags = buf.read_unsigned_int()?;
    position.set_valid(bits::check(flags, 0));
    if !bits::check(flags, 1) {
        latitude = -latitude;
    }
    if !bits::check(flags, 2) {
        longitude = -longitude;
    }

    position.set_latitude(latitude)?;
    position.set_longitude(longitude)
}

fleet_core::protocol_test!("gt02", |pipeline, class, _args| match class {
    "Gt02ProtocolDecoder" => {
        pipeline.decoder(Gt02Decoder);
    }
    other => panic!("{other}"),
});
