// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2021 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("gs100").tcp(|pipeline, _config| {
        pipeline.decoder(Gs100Decoder);
    })
}

struct Gs100Decoder;

fn decode_login(ctx: &mut Context, buf: &mut ByteBuf) -> Decoded {
    buf.skip_bytes(1)?;
    let length = buf.read_unsigned_byte()?;
    let imei = buf.read_string(length)?;
    if ctx.device_session(&[&imei])?.is_some() {
        ctx.write(ByteBuf::from("GS100"));
    }
    Ok(None)
}

fn decode_location(position: &mut Position, buf: &mut ByteBuf) -> Result<()> {
    let date_builder = DateBuilder::new()
        .set_hour(bcd::read_integer(buf, 2)?)
        .set_minute(bcd::read_integer(buf, 2)?)
        .set_second(bcd::read_integer(buf, 2)?)
        .set_day(bcd::read_integer(buf, 2)?)
        .set_month(bcd::read_integer(buf, 2)?)
        .set_year(bcd::read_integer(buf, 2)?);
    position.set_time(date_builder.get_date());

    position.set_valid(true);

    let coordinates = buf.read_hex(9)?;
    let number = |from, to| java::parse_int(java::substring(&coordinates, from, to)?);
    position.set_longitude(number(0, 3)? as f64 + number(3, 9)? as f64 / 10000.0 / 60.0)?;
    position.set_latitude(number(10, 12)? as f64 + number(12, 18)? as f64 / 10000.0 / 60.0)?;
    let flags = java::parse_int_radix(java::substring(&coordinates, 9, 10)?, 16)?;
    if !bits::check(flags, 3) {
        position.set_longitude(-position.longitude)?;
    }
    if !bits::check(flags, 2) {
        position.set_latitude(-position.latitude)?;
    }

    let other = buf.read_hex(4)?;
    let speed = java::parse_int(java::substring(&other, 0, 5)?)?;
    position.set_speed(units::knots_from_kph(speed as f64 / 100.0));
    position.set_course(java::parse_int(java::substring(&other, 5, 8)?)? as f64);
    Ok(())
}

impl ProtocolDecoder for Gs100Decoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;

        if buf.read_string(2)? == "GL" {
            return decode_login(ctx, &mut buf);
        }

        let Some(session) = ctx.existing_session()? else { return Ok(None) };

        let mut positions = Vec::new();

        let count = buf.read_unsigned_byte()?;
        for _ in 0..count {
            let end_index = buf.read_unsigned_byte()? + buf.reader_index();

            let mut position = ctx.new_position(&session);

            let status = buf.read_unsigned_medium()?;
            position.set(Position::KEY_STATUS, status);

            if bits::check(status, 8 + 8 + 7) {
                decode_location(&mut position, &mut buf)?;
            } else {
                ctx.last_location(&mut position, None);
            }

            positions.push(position);

            buf.set_reader_index(end_index)?;
        }

        let mut response = ByteBuf::from("GS100");
        response.write_byte(count);
        ctx.write(response);

        Ok((!positions.is_empty()).then_some(positions))
    }
}

fleet_core::protocol_test!("gs100", |pipeline, class, _args| match class {
    "Gs100ProtocolDecoder" => {
        pipeline.decoder(Gs100Decoder);
    }
    other => panic!("{other}"),
});
