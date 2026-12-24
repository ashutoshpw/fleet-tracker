// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2019 - 2024 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("rst").udp(|pipeline, _config| {
        pipeline.string_encoder().string_decoder().decoder(RstDecoder);
    })
}

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("RST;")
        .expression("([AL]);") // archive
        .expression("([^;]+);") // model
        .expression("([^;]+);") // firmware
        .number("(d{9});") // serial number
        .number("(d+);") // index
        .number("(d+);") // type
        .group_begin()
        .number("(dd)-(dd)-(dddd) ") // event date
        .number("(dd):(dd):(dd);") // event time
        .number("(dd)-(dd)-(dddd) ") // fix date
        .number("(dd):(dd):(dd);") // fix time
        .number("(-?d+.d+);") // latitude
        .number("(-?d+.d+);") // longitude
        .number("(d+);") // speed
        .number("(d+);") // course
        .number("(-?d+);") // altitude
        .number("([01]);") // valid
        .number("(d+);") // satellites
        .number("(d+);") // hdop
        .number("(xx);") // inputs 1
        .number("(xx);") // inputs 2
        .number("(xx);") // inputs 3
        .number("(xx);") // outputs 1
        .number("(xx);") // outputs 2
        .number("(d+.d+);") // power
        .number("(d+.d+);") // battery
        .number("(d+);") // odometer
        .number("(d+);") // rssi
        .number("(xx);") // temperature
        .number("x{4};") // sensors
        .number("(xx);") // status 1
        .number("(xx);") // status 2
        .expression("(.*)") // additional data
        .group_end_with("?")
        .any()
        .text("FIM;")
        .compile()
});

struct RstDecoder;

impl ProtocolDecoder for RstDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let sentence = message.into_text()?;
        let mut parser = Parser::new(&PATTERN, &sentence);
        if !parser.matches() {
            return Ok(None);
        }

        parser.next(); // archive
        let model = parser.next_str()?;
        let firmware = parser.next_str()?;
        let serial = parser.next_str()?;
        let index = parser.next_int_or(0)?;
        let kind = parser.next_int_or(0)?;

        ctx.write(format!("RST;A;{model};{firmware};{serial};{index};6;FIM;"));

        let Some(session) = ctx.device_session(&[serial])? else { return Ok(None) };
        let mut position = ctx.new_position(&session);

        if parser.has_next() {
            decode_location(&mut position, &mut parser, kind)?;
        } else if kind == 134 {
            ctx.last_location(&mut position, None);
            position.set(Position::KEY_RESULT, kind.to_string());
        } else {
            return Ok(None);
        }

        Ok(Some(vec![position]))
    }
}

fn decode_location(position: &mut Position, parser: &mut Parser, kind: i32) -> Result<()> {
    position.set_device_time(parser.next_date_time_as(DateTimeFormat::DmyHms)?);
    position.set_fix_time(parser.next_date_time_as(DateTimeFormat::DmyHms)?);
    position.set_latitude(parser.next_double_or(0.0)?)?;
    position.set_longitude(parser.next_double_or(0.0)?)?;
    position.set_speed(units::knots_from_kph(parser.next_int_or(0)? as f64));
    position.set_course(parser.next_int_or(0)? as f64);
    position.set_altitude(parser.next_int_or(0)? as f64);
    position.set_valid(parser.next_int_or(0)? > 0);

    position.set(Position::KEY_SATELLITES, parser.next_int()?);
    position.set(Position::KEY_HDOP, parser.next_int()?);

    let inputs1 = parser.next_hex_int_or(0)?;
    let inputs2 = parser.next_hex_int_or(0)?;
    let inputs3 = parser.next_hex_int_or(0)?;
    position.set(format!("{}1", Position::PREFIX_IN), inputs1);
    position.set(format!("{}2", Position::PREFIX_IN), inputs2);
    position.set(format!("{}3", Position::PREFIX_IN), inputs3);

    position.set(Position::KEY_IGNITION, bits::check(inputs2, 7));

    position.set(format!("{}1", Position::PREFIX_OUT), parser.next_hex_int()?);
    position.set(format!("{}2", Position::PREFIX_OUT), parser.next_hex_int()?);
    position.set(Position::KEY_POWER, parser.next_double()?);
    position.set(Position::KEY_BATTERY, parser.next_double()?);
    position.set(Position::KEY_ODOMETER, parser.next_int()?);
    position.set(Position::KEY_RSSI, parser.next_int()?);
    position.set(format!("{}1", Position::PREFIX_TEMP), parser.next_hex_int_or(0)? as i8);
    position.set(Position::KEY_STATUS, (parser.next_hex_int_or(0)? << 8) + parser.next_hex_int_or(0)?);

    let values = java::split(parser.next_str()?, ";");
    if kind == 55 {
        position.set(Position::KEY_DRIVER_UNIQUE_ID, java::at(&values, 0)?);
    }

    Ok(())
}

fleet_core::protocol_test!("rst", |pipeline, class, _args| match class {
    "RstProtocolDecoder" => {
        pipeline.decoder(RstDecoder);
    }
    other => panic!("{other}"),
});
