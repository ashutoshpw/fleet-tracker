// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2016 - 2018 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("maestro").tcp(|pipeline, _config| {
        pipeline.frame(FixedLengthFrameDecoder::new(160)).string_encoder().string_decoder().decoder(MaestroDecoder);
    })
}

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("@")
        .number("(d+),") // imei
        .number("d+,") // index
        .expression("[^,]+,") // profile
        .expression("([01]),") // validity
        .number("(d+.d+),") // battery
        .number("(d+),") // gsm
        .expression("([01]),") // starter
        .expression("([01]),") // ignition
        .number("(dd)/(dd)/(dd),") // date (yy/mm/dd)
        .number("(dd):(dd):(dd),") // time (hh:mm:ss)
        .number("(-?d+.d+),") // longitude
        .number("(-?d+.d+),") // latitude
        .number("(d+.?d*),") // altitude
        .number("(d+.?d*),") // speed
        .number("(d+.?d*),") // course
        .number("(d+),") // satellites
        .number("(d+.?d*),") // hdop
        .number("(d+.?d*)") // odometer
        .number(",(d+)")
        .optional() // adc
        .any()
        .compile()
});

struct MaestroDecoder;

impl ProtocolDecoder for MaestroDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let sentence = message.into_text()?;
        let mut parser = Parser::new(&PATTERN, &sentence);
        if !parser.matches() {
            return Ok(None);
        }

        let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };

        let mut position = ctx.new_position(&session);

        position.set_valid(parser.next_int_or(0)? == 1);

        position.set(Position::KEY_BATTERY, parser.next_double_or(0.0)?);
        position.set(Position::KEY_RSSI, parser.next_int_or(0)?);
        position.set(Position::KEY_CHARGE, parser.next_int_or(0)? == 1);
        position.set(Position::KEY_IGNITION, parser.next_int_or(0)? == 1);

        position.set_time(parser.next_date_time()?);

        position.set_latitude(parser.next_double_or(0.0)?)?;
        position.set_longitude(parser.next_double_or(0.0)?)?;
        position.set_altitude(parser.next_double_or(0.0)?);
        position.set_speed(units::knots_from_mph(parser.next_double_or(0.0)?));
        position.set_course(parser.next_double_or(0.0)?);

        position.set(Position::KEY_SATELLITES, parser.next_int_or(0)?);
        position.set(Position::KEY_HDOP, parser.next_double_or(0.0)?);
        position.set(Position::KEY_ODOMETER, parser.next_double_or(0.0)? * 1609.34);

        if parser.has_next() {
            position.set(format!("{}1", Position::PREFIX_ADC), parser.next_int_or(0)?);
        }

        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("maestro", |pipeline, class, _args| match class {
    "MaestroProtocolDecoder" => {
        pipeline.decoder(MaestroDecoder);
    }
    other => panic!("{other}"),
});
