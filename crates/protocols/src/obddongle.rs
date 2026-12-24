// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2016 - 2018 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("obddongle").tcp(|pipeline, _config| {
        pipeline
            .frame(LengthFieldBasedFrameDecoder::with_adjustment(MAX_FRAME_LENGTH_LARGE, 20, 2, 3, 0))
            .decoder(ObdDongleDecoder);
    })
}

const MSG_TYPE_CONNECT: i32 = 0x01;
const MSG_TYPE_CONNACK: i32 = 0x02;
const MSG_TYPE_PUBLISH: i32 = 0x03;
const MSG_TYPE_PUBACK: i32 = 0x04;

fn send_response(ctx: &mut Context, kind: i32, index: i32, imei: &str, content: &ByteBuf) {
    let mut response = ByteBuf::new();
    response
        .write_short(0x5555) // header
        .write_short(index)
        .write_string(imei)
        .write_byte(kind)
        .write_short(content.readable_bytes())
        .write_buf(content)
        .write_byte(0) // checksum
        .write_short(0xAAAA);
    ctx.write(response);
}

struct ObdDongleDecoder;

impl ProtocolDecoder for ObdDongleDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;

        buf.skip_bytes(2)?; // header
        let index = buf.read_unsigned_short()?;

        let imei = buf.read_string(15)?;
        let Some(session) = ctx.device_session(&[&imei])? else { return Ok(None) };

        let kind = buf.read_unsigned_byte()?;

        buf.read_unsigned_short()?; // data length

        if kind == MSG_TYPE_CONNECT {
            let mut response = ByteBuf::new();
            response.write_byte(1).write_short(0).write_int(0);
            send_response(ctx, MSG_TYPE_CONNACK, index, &imei, &response);
        } else if kind == MSG_TYPE_PUBLISH {
            let type_major = buf.read_unsigned_byte()?;
            let type_minor = buf.read_unsigned_byte()?;

            buf.read_unsigned_byte()?; // event id

            let mut position = ctx.new_position(&session);

            position.set_time(Date::from_seconds(buf.read_unsigned_int()?));

            let flags = buf.read_unsigned_byte()?;

            position.set_valid(!bits::check(flags, 6));

            position.set(Position::KEY_SATELLITES, bits::to(flags, 4));

            let longitude_high = bits::to(buf.read_unsigned_short()?, 1) << 24;
            let longitude = (longitude_high + buf.read_unsigned_medium()?) as f64 / 100000.0;
            position.set_longitude(if bits::check(flags, 5) { longitude } else { -longitude })?;

            let latitude = buf.read_unsigned_medium()? as f64 / 100000.0;
            position.set_latitude(if bits::check(flags, 4) { latitude } else { -latitude })?;

            let speed_course = buf.read_unsigned_medium()?;
            position.set_speed(units::knots_from_mph(bits::from(speed_course, 10) as f64 / 10.0));
            position.set_course(bits::to(speed_course, 10) as f64);

            let mut response = ByteBuf::new();
            response.write_byte(type_major).write_byte(type_minor);
            send_response(ctx, MSG_TYPE_PUBACK, index, &imei, &response);

            return Ok(Some(vec![position]));
        }

        Ok(None)
    }
}

fleet_core::protocol_test!("obddongle", |pipeline, class, _args| match class {
    "ObdDongleProtocolDecoder" => {
        pipeline.decoder(ObdDongleDecoder);
    }
    other => panic!("{other}"),
});
