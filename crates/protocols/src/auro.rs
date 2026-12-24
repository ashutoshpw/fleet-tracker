// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2015 - 2018 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("auro").tcp(|pipeline, _config| {
        pipeline
            .frame(LineBasedFrameDecoder::new(MAX_FRAME_LENGTH))
            .string_decoder()
            .string_encoder()
            .decoder(AuroDecoder);
    })
}

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .number("M(dddd)") // index
        .number("Td+") // phone
        .number("I(d+)") // imei
        .number("Ed+W")
        .text("*****")
        .number("d{8}d{4}") // local time
        .expression(".{8}#.{8}")
        .number("d{10}") // status
        .number("([-+])(ddd)(dd)(dddd)") // longitude
        .number("([-+])(ddd)(dd)(dddd)") // latitude
        .number("(dd)(dd)(dddd)") // date (ddmmyyyy)
        .number("(dd)(dd)(dd)") // time (hhmmss)
        .number("(ddd)") // course
        .number("d{6}")
        .number("(ddd)") // speed
        .number("d")
        .number("(dd)") // battery
        .expression("([01])") // charging
        .compile()
});

struct AuroDecoder;

impl ProtocolDecoder for AuroDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let sentence = message.into_text()?;
        let mut parser = Parser::new(&PATTERN, &sentence);
        if !parser.matches() {
            return Ok(None);
        }

        let index = parser.next_int_or(0)?;

        let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };
        let mut position = ctx.new_position(&session);
        position.set(Position::KEY_INDEX, index);

        position.set_valid(true);
        position.set_longitude(parser.next_coordinate_as(CoordinateFormat::HemDegMinMin)?)?;
        position.set_latitude(parser.next_coordinate_as(CoordinateFormat::HemDegMinMin)?)?;

        position.set_time(parser.next_date_time_as(DateTimeFormat::DmyHms)?);

        position.set_course(parser.next_double_or(0.0)?);
        position.set_speed(units::knots_from_kph(parser.next_double_or(0.0)?));

        position.set(Position::KEY_BATTERY, parser.next_int_or(0)?);
        position.set(Position::KEY_CHARGE, parser.next_int_or(0)? == 1);

        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("auro", |pipeline, class, _args| match class {
    "AuroProtocolDecoder" => {
        pipeline.decoder(AuroDecoder);
    }
    other => panic!("{other}"),
});
