// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2015 - 2018 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("xt013").tcp(|pipeline, _config| {
        pipeline
            .frame(LineBasedFrameDecoder::new(MAX_FRAME_LENGTH))
            .string_decoder()
            .string_encoder()
            .decoder(Xt013Decoder);
    })
}

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .number("HI,d+")
        .optional()
        .text("TK,")
        .number("(d+),") // imei
        .number("(dd)(dd)(dd)") // date (yymmdd)
        .number("(dd)(dd)(dd),") // time (hhmmss)
        .number("([+-]d+.d+),") // latitude
        .number("([+-]d+.d+),") // longitude
        .number("(d+),") // speed
        .number("(d+),") // course
        .number("d+,")
        .number("(d+),") // altitude
        .expression("([FL]),") // gps fix
        .number("d+,")
        .number("(d+),") // gps level
        .number("x+,")
        .number("x+,")
        .number("(d+),") // gsm level
        .expression("[^,]*,")
        .number("(d+.d+),") // battery
        .number("(d),") // charging
        .any()
        .compile()
});

struct Xt013Decoder;

impl ProtocolDecoder for Xt013Decoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let sentence = message.into_text()?;
        let mut parser = Parser::new(&PATTERN, &sentence);
        if !parser.matches() {
            return Ok(None);
        }

        let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };
        let mut position = ctx.new_position(&session);

        position.set_time(parser.next_date_time()?);

        position.set_latitude(parser.next_double_or(0.0)?)?;
        position.set_longitude(parser.next_double_or(0.0)?)?;
        position.set_speed(units::knots_from_kph(parser.next_double_or(0.0)?));
        position.set_course(parser.next_double_or(0.0)?);
        position.set_altitude(parser.next_double_or(0.0)?);
        position.set_valid(parser.next_str()? == "F");

        position.set(Position::KEY_SATELLITES, parser.next_int()?);
        position.set(Position::KEY_RSSI, parser.next_double()?);
        position.set(Position::KEY_BATTERY, parser.next_double_or(0.0)?);
        position.set(Position::KEY_CHARGE, parser.next_str()? == "1");

        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("xt013", |pipeline, class, _args| match class {
    "Xt013ProtocolDecoder" => {
        pipeline.decoder(Xt013Decoder);
    }
    other => panic!("{other}"),
});
