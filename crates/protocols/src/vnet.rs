// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2019 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("vnet").tcp(|pipeline, _config| {
        pipeline
            .frame(LengthFieldBasedFrameDecoder::with_adjustment(MAX_FRAME_LENGTH_LARGE, 4, 2, 12, 0).little_endian())
            .decoder(VnetDecoder);
    })
}

const MSG_LOGIN: i32 = 0x0000;
const MSG_GPS: i32 = 0x33;

struct VnetDecoder;

impl ProtocolDecoder for VnetDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;

        buf.skip_bytes(2)?; // header
        let kind = bits::to(buf.read_unsigned_short_le()?, 15);
        buf.read_unsigned_short_le()?; // length

        let mut digits = || bcd::read_integer(&mut buf, 2);
        let date = DateBuilder::new().set_date_reverse(digits()?, digits()?, digits()?).set_time(
            digits()?,
            digits()?,
            digits()?,
        );

        match kind {
            MSG_LOGIN => {
                let id = buf.read_hex(8)?;
                ctx.device_session(&[java::substring(&id, 0, 15)?])?;
                ctx.write(buf.as_full_slice().to_vec());
                Ok(None)
            }
            MSG_GPS => decode_location(ctx, &mut buf, date.get_date()),
            _ => Ok(None),
        }
    }
}

fn decode_location(ctx: &mut Context, buf: &mut ByteBuf, time: Date) -> Decoded {
    let Some(session) = ctx.existing_session()? else { return Ok(None) };
    let mut position = ctx.new_position(&session);
    position.set_time(time);

    let value = bcd::read_integer(buf, 8)?;
    let lat = (value / 1000000) as f64 + (value % 1000000) as f64 / 10000.0 / 60.0;

    let value = bcd::read_integer(buf, 10)?;
    let lon = (value / 10000000) as f64 + (value % 10000000) as f64 / 100000.0 / 60.0;

    let flags = buf.read_unsigned_byte()?;
    position.set_valid(bits::check(flags, 0));
    position.set_latitude(if bits::check(flags, 1) { lat } else { -lat })?;
    position.set_longitude(if bits::check(flags, 2) { lon } else { -lon })?;

    position.set(Position::KEY_SATELLITES, buf.read_unsigned_byte()?);
    position.set_speed(units::knots_from_kph(buf.read_unsigned_byte()? as f64));
    position.set(Position::KEY_ODOMETER, buf.read_unsigned_int_le()?);
    position.set_course((buf.read_unsigned_byte()? * 2) as f64);

    Ok(Some(vec![position]))
}

fleet_core::protocol_test!("vnet", |pipeline, class, _args| match class {
    "VnetProtocolDecoder" => {
        pipeline.decoder(VnetDecoder);
    }
    other => panic!("{other}"),
});
