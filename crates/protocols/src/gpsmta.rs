// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2015 - 2018 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("gpsmta").udp(|pipeline, _config| {
        pipeline.string_encoder().string_decoder().decoder(GpsmtaDecoder);
    })
}

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .expression("([^ ]+) ") // uid
        .number("(d+) ") // time (unix time)
        .number("(-?d+.d+) ") // latitude
        .number("(-?d+.d+) ") // longitude
        .number("(d+) ") // speed
        .number("(d+) ") // course
        .number("(d+) ") // accuracy
        .number("(d+) ") // altitude
        .number("(d+) ") // flags
        .number("(d+) ") // battery
        .number("(d+) ") // temperature
        .number("(d)") // charging status
        .any()
        .compile()
});

struct GpsmtaDecoder;

impl ProtocolDecoder for GpsmtaDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let sentence = message.into_text()?;
        let mut parser = Parser::new(&PATTERN, &sentence);
        if !parser.matches() {
            return Ok(None);
        }

        let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };
        let mut position = ctx.new_position(&session);

        let time = parser.next_str()?;
        position.set_time(Date::from_seconds(java::parse_long(time)?));

        position.set_latitude(parser.next_double_or(0.0)?)?;
        position.set_longitude(parser.next_double_or(0.0)?)?;
        position.set_speed(parser.next_int_or(0)? as f64);
        position.set_course(parser.next_int_or(0)? as f64);
        position.set_accuracy(parser.next_int_or(0)? as f64);
        position.set_altitude(parser.next_int_or(0)? as f64);

        position.set(Position::KEY_STATUS, parser.next_int()?);
        position.set(Position::KEY_BATTERY_LEVEL, parser.next_int()?);
        position.set(format!("{}1", Position::PREFIX_TEMP), parser.next_int()?);
        position.set(Position::KEY_CHARGE, parser.next_int_or(0)? == 1);

        ctx.write(time);

        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("gpsmta", |pipeline, class, _args| match class {
    "GpsmtaProtocolDecoder" => {
        pipeline.decoder(GpsmtaDecoder);
    }
    other => panic!("{other}"),
});
