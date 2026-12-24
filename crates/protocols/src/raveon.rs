// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2015 - 2018 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("raveon").tcp(|pipeline, _config| {
        pipeline
            .frame(LineBasedFrameDecoder::new(MAX_FRAME_LENGTH))
            .string_decoder()
            .string_encoder()
            .decoder(RaveonDecoder);
    })
}

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("$PRAVE,")
        .number("(d+),") // id
        .number("d+,")
        .number("(-?)(d+)(dd.d+),") // latitude
        .number("(-?)(d+)(dd.d+),") // longitude
        .number("(dd)(dd)(dd),") // time (hhmmss)
        .number("(d),") // validity
        .number("(d+),") // satellites
        .number("(-?d+),") // altitude
        .number("(-?d+),") // temperature
        .number("(d+.d+),") // power
        .number("(d+),") // inputs
        .number("(-?d+),") // gsm
        .number("(d+),") // speed
        .number("(d+),") // course
        .expression("([PMACIVSX])?,") // status
        .any()
        .compile()
});

struct RaveonDecoder;

impl ProtocolDecoder for RaveonDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let sentence = message.into_text()?;
        let mut parser = Parser::new(&PATTERN, &sentence);
        if !parser.matches() {
            return Ok(None);
        }

        let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };
        let mut position = ctx.new_position(&session);

        position.set_latitude(parser.next_coordinate_as(CoordinateFormat::HemDegMin)?)?;
        position.set_longitude(parser.next_coordinate_as(CoordinateFormat::HemDegMin)?)?;

        position.set_time(parser.next_date_time_as(DateTimeFormat::Hms)?);

        position.set_valid(parser.next_int_or(0)? != 0);

        position.set(Position::KEY_SATELLITES, parser.next_int_or(0)?);

        position.set_altitude(parser.next_int_or(0)? as f64);

        position.set(format!("{}1", Position::PREFIX_TEMP), parser.next_int_or(0)?);
        position.set(Position::KEY_POWER, parser.next_double_or(0.0)?);
        position.set(Position::KEY_INPUT, parser.next_int_or(0)?);
        position.set(Position::KEY_RSSI, parser.next_int_or(0)?);

        position.set_speed(units::knots_from_kph(parser.next_int_or(0)? as f64));
        position.set_course(parser.next_int_or(0)? as f64);

        // Traccar stores the status letter itself as the alarm.
        position.add_alarm(parser.next());

        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("raveon", |pipeline, class, _args| match class {
    "RaveonProtocolDecoder" => {
        pipeline.decoder(RaveonDecoder);
    }
    other => panic!("{other}"),
});
