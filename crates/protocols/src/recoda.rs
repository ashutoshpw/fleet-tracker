// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2017 - 2018 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("recoda").tcp(|pipeline, _config| {
        pipeline
            .frame(LengthFieldBasedFrameDecoder::with_adjustment(MAX_FRAME_LENGTH, 4, 4, -8, 0).little_endian())
            .decoder(RecodaDecoder);
    })
}

const MSG_HEARTBEAT: i32 = 0x00001001;
const MSG_SIGNAL_LINK_REGISTRATION: i32 = 0x20001001;
const MSG_GPS_DATA: i32 = 0x20001011;

fn decode_gps(ctx: &mut Context, buf: &mut ByteBuf) -> Decoded {
    let Some(session) = ctx.existing_session()? else { return Ok(None) };
    let mut position = ctx.new_position(&session);

    position.set_time(Date::new(buf.read_long_le()?));

    let flags = buf.read_unsigned_byte()?;
    if bits::check(flags, 0) {
        buf.read_unsigned_short_le()?; // declination

        position.set_speed(units::knots_from_kph(buf.read_unsigned_short_le()? as f64));

        position.set_longitude(buf.read_unsigned_byte()? as f64 + buf.read_unsigned_byte()? as f64 / 60.0)?;
        position.set_latitude(buf.read_unsigned_byte()? as f64 + buf.read_unsigned_byte()? as f64 / 60.0)?;

        position.set_longitude(position.longitude + buf.read_unsigned_int_le()? as f64 / 3600.0)?;
        position.set_latitude(position.latitude + buf.read_unsigned_int_le()? as f64 / 3600.0)?;

        let status = buf.read_unsigned_byte()?;

        position.set_valid(bits::check(status, 0));
        if bits::check(status, 1) {
            position.set_longitude(-position.longitude)?;
        }
        if !bits::check(status, 2) {
            position.set_latitude(-position.latitude)?;
        }
    } else {
        let time = position.device_time;
        ctx.last_location(&mut position, time);
    }

    Ok(Some(vec![position]))
}

struct RecodaDecoder;

impl ProtocolDecoder for RecodaDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;

        let kind = buf.read_int_le()?;
        buf.read_unsigned_int_le()?; // length

        if kind != MSG_HEARTBEAT {
            buf.read_unsigned_short_le()?; // version
            buf.read_unsigned_short_le()?; // index
        }

        match kind {
            MSG_SIGNAL_LINK_REGISTRATION => {
                ctx.device_session(&[&buf.read_string(12)?])?;
                Ok(None)
            }
            MSG_GPS_DATA => decode_gps(ctx, &mut buf),
            _ => Ok(None),
        }
    }
}

fleet_core::protocol_test!("recoda", |pipeline, class, _args| match class {
    "RecodaProtocolDecoder" => {
        pipeline.decoder(RecodaDecoder);
    }
    other => panic!("{other}"),
});
