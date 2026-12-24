// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2014 - 2018 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("visiontek").tcp(|pipeline, _config| {
        pipeline
            .frame(CharacterDelimiterFrameDecoder::new(MAX_FRAME_LENGTH, &["#"]))
            .string_decoder()
            .string_encoder()
            .decoder(VisiontekDecoder);
    })
}

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("$1,")
        .expression("([^,]+),") // identifier
        .number("(d+),")
        .optional() // imei
        .number("(dd),(dd),(dd),") // date (dd,mm,yy)
        .number("(dd),(dd),(dd),") // time (hh,mm,ss)
        .group_begin()
        .number("(dd)(dd).?(d+)([NS]),") // latitude
        .number("(ddd)(dd).?(d+)([EW]),") // longitude
        .or()
        .number("(dd.d+)([NS]),") // latitude
        .number("(ddd.d+)([EW]),") // longitude
        .group_end()
        .number("(d+.?d+),") // speed
        .number("(d+),") // course
        .group_begin()
        .number("(d+),") // altitude
        .number("(d+),") // satellites
        .number("(d+),") // odometer
        .number("([01]),") // ignition
        .number("([01]),") // input 1
        .number("([01]),") // input 2
        .number("([01]),") // immobilizer
        .number("([01]),") // external battery status
        .number("(d+),") // gsm
        .or()
        .number("(d+.d),") // hdop
        .number("(d+),") // altitude
        .number("(d+),") // odometer
        .number("([01],[01],[01],[01]),") // input
        .number("([01],[01],[01],[01]),") // output
        .number("(d+.?d*),") // adc 1
        .number("(d+.?d*),") // adc 2
        .group_end_with("?")
        .any()
        .expression("([AV])") // validity
        .number(",(d{10})")
        .optional() // rfid
        .any()
        .compile()
});

struct VisiontekDecoder;

impl ProtocolDecoder for VisiontekDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let sentence = message.into_text()?;
        let mut parser = Parser::new(&PATTERN, &sentence);
        if !parser.matches() {
            return Ok(None);
        }

        let ids: Vec<&str> = [parser.next(), parser.next()].into_iter().flatten().collect();
        let Some(session) = ctx.device_session(&ids)? else { return Ok(None) };
        let mut position = ctx.new_position(&session);

        position.set_time(parser.next_date_time_as(DateTimeFormat::DmyHms)?);

        if parser.has_next_n(8) {
            position.set_latitude(parser.next_coordinate_as(CoordinateFormat::DegMinMinHem)?)?;
            position.set_longitude(parser.next_coordinate_as(CoordinateFormat::DegMinMinHem)?)?;
        }
        if parser.has_next_n(4) {
            position.set_latitude(parser.next_coordinate_as(CoordinateFormat::DegHem)?)?;
            position.set_longitude(parser.next_coordinate_as(CoordinateFormat::DegHem)?)?;
        }

        let speed = java::parse_double(&parser.next_str()?.replace('.', ""))?;
        position.set_speed(units::knots_from_kph(speed / 10.0));

        position.set_course(parser.next_double_or(0.0)?);

        if parser.has_next_n(9) {
            position.set_altitude(parser.next_double_or(0.0)?);
            position.set(Position::KEY_SATELLITES, parser.next_int()?);
            position.set(Position::KEY_ODOMETER, parser.next_int_or(0)?.wrapping_mul(1000));
            position.set(Position::KEY_IGNITION, parser.next_str()? == "1");
            position.set(format!("{}1", Position::PREFIX_IO), parser.next());
            position.set(format!("{}2", Position::PREFIX_IO), parser.next());
            position.set("immobilizer", parser.next());
            position.set(Position::KEY_CHARGE, parser.next_str()? == "1");
            position.set(Position::KEY_RSSI, parser.next_double()?);
        }

        if parser.has_next_n(7) {
            position.set(Position::KEY_HDOP, parser.next_double()?);
            position.set_altitude(parser.next_double_or(0.0)?);
            position.set(Position::KEY_ODOMETER, parser.next_int_or(0)?.wrapping_mul(1000));
            position.set(Position::KEY_INPUT, parser.next());
            position.set(Position::KEY_OUTPUT, parser.next());
            position.set(format!("{}1", Position::PREFIX_ADC), parser.next());
            position.set(format!("{}2", Position::PREFIX_ADC), parser.next());
        }

        position.set_valid(parser.next_str()? == "A");

        position.set(Position::KEY_DRIVER_UNIQUE_ID, parser.next());

        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("visiontek", |pipeline, class, _args| match class {
    "VisiontekProtocolDecoder" => {
        pipeline.decoder(VisiontekDecoder);
    }
    other => panic!("{other}"),
});
