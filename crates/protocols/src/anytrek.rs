// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2018 - 2021 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("anytrek").tcp(|pipeline, _config| {
        pipeline
            .frame(LengthFieldBasedFrameDecoder::with_adjustment(MAX_FRAME_LENGTH, 2, 2, 2, 0).little_endian())
            .decoder(AnytrekDecoder);
    })
}

fn send_response(ctx: &mut Context, kind: i32) {
    let mut response = ByteBuf::new();
    response
        .write_short(0x7878)
        .write_short_le(1 + 1 + 2 + 1 + 2) // length
        .write_byte(kind)
        .write_byte(0) // error
        .write_short_le(0) // report interval
        .write_byte(0) // clear alarm
        .write_short_le(0) // checksum
        .write_string("\r\n");
    ctx.write(response);
}

struct AnytrekDecoder;

impl ProtocolDecoder for AnytrekDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;

        buf.skip_bytes(2)?; // header
        buf.read_unsigned_short_le()?; // size
        let kind = buf.read_unsigned_byte()?;

        let imei = buf.read_hex(8)?;
        let Some(session) = ctx.device_session(&[java::substring_from(&imei, 2)?])? else { return Ok(None) };
        let mut position = ctx.new_position(&session);

        position.set(Position::KEY_VERSION_FW, buf.read_unsigned_short_le()?);
        position.set(Position::KEY_BATTERY, buf.read_unsigned_short_le()? as f64 / 100.0);
        position.set(Position::KEY_RSSI, buf.read_unsigned_byte()?);

        let date = DateBuilder::new()
            .set_date(buf.read_unsigned_byte()?, buf.read_unsigned_byte()?, buf.read_unsigned_byte()?)
            .set_time(buf.read_unsigned_byte()?, buf.read_unsigned_byte()?, buf.read_unsigned_byte()?);
        position.set_time(date.get_date());

        position.set(Position::KEY_SATELLITES, bits::to(buf.read_unsigned_byte()?, 4));

        let mut latitude = buf.read_unsigned_int_le()? as f64 / 1800000.0;
        let mut longitude = buf.read_unsigned_int_le()? as f64 / 1800000.0;
        position.set_speed(units::knots_from_kph(buf.read_unsigned_byte()? as f64));

        let flags = buf.read_unsigned_short_le()?;
        position.set_course(bits::to(flags, 10) as f64);
        position.set_valid(bits::check(flags, 12));

        if !bits::check(flags, 10) {
            latitude = -latitude;
        }
        if bits::check(flags, 11) {
            longitude = -longitude;
        }

        position.set_latitude(latitude)?;
        position.set_longitude(longitude)?;

        buf.read_unsigned_int_le()?; // info index
        buf.read_unsigned_int_le()?; // setting index

        let flags = buf.read_unsigned_byte()?;
        position.set(Position::KEY_CHARGE, bits::check(flags, 0));
        position.set(Position::KEY_IGNITION, bits::check(flags, 1));
        if bits::check(flags, 4) {
            position.add_alarm(Position::ALARM_GENERAL);
        }

        buf.read_unsigned_short_le()?; // charge current

        position.set(Position::KEY_ODOMETER, buf.read_unsigned_int_le()?);

        send_response(ctx, kind);

        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("anytrek", |pipeline, class, args| match class {
    "AnytrekProtocolDecoder" => {
        pipeline.decoder(AnytrekDecoder);
    }
    // Frame tests of other protocols that use the same decoder class. An absent size in front is
    // Java's byte order argument, recorded as null.
    "LengthFieldBasedFrameDecoder" => {
        let first = usize::from(args.int(0) == 0);
        let int = |index: usize| args.int(first + index);
        let decoder = LengthFieldBasedFrameDecoder::with_adjustment(int(0), int(1), int(2), int(3), int(4));
        pipeline.frame(if first == 1 { decoder.little_endian() } else { decoder });
    }
    other => panic!("{other}"),
});
