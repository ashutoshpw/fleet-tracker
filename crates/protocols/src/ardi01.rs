// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2015 - 2018 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("ardi01").tcp(|pipeline, _config| {
        pipeline
            .frame(LineBasedFrameDecoder::new(MAX_FRAME_LENGTH))
            .string_encoder()
            .string_decoder()
            .decoder(Ardi01Decoder);
    })
}

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .number("(d+),") // imei
        .number("(dddd)(dd)(dd)") // date (yyyymmdd)
        .number("(dd)(dd)(dd),") // time (hhmmss)
        .number("(-?d+.d+),") // longitude
        .number("(-?d+.d+),") // latitude
        .number("(d+.?d*),") // speed
        .number("(d+.?d*),") // course
        .number("(-?d+.?d*),") // altitude
        .number("(d+),") // satellites
        .number("(d+),") // event
        .number("(d+),") // battery
        .number("(-?d+)") // temperature
        .compile()
});

struct Ardi01Decoder;

impl ProtocolDecoder for Ardi01Decoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let sentence = message.into_text()?;
        let mut parser = Parser::new(&PATTERN, &sentence);
        if !parser.matches() {
            return Ok(None);
        }

        let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };
        let mut position = ctx.new_position(&session);

        position.set_time(parser.next_date_time()?);

        position.set_longitude(parser.next_double_or(0.0)?)?;
        position.set_latitude(parser.next_double_or(0.0)?)?;
        position.set_speed(units::knots_from_kph(parser.next_double_or(0.0)?));
        position.set_course(parser.next_double_or(0.0)?);
        position.set_altitude(parser.next_double_or(0.0)?);

        let satellites = parser.next_int_or(0)?;
        position.set_valid(satellites >= 3);
        position.set(Position::KEY_SATELLITES, satellites);

        position.set(Position::KEY_EVENT, parser.next());
        position.set(Position::KEY_BATTERY_LEVEL, parser.next_int_or(0)?);
        position.set(format!("{}1", Position::PREFIX_TEMP), parser.next());

        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("ardi01", |pipeline, class, _args| match class {
    "Ardi01ProtocolDecoder" => {
        pipeline.decoder(Ardi01Decoder);
    }
    other => panic!("{other}"),
});
