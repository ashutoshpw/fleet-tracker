// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2013 - 2018 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("carscop").tcp(|pipeline, _config| {
        pipeline
            .frame(CharacterDelimiterFrameDecoder::new(MAX_FRAME_LENGTH, &["^"]))
            .string_encoder()
            .string_decoder()
            .decoder(CarscopDecoder);
    })
}

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("*")
        .any()
        .number("(dd)(dd)(dd)") // time (hhmmss)
        .expression("([AV])") // validity
        .number("(dd)(dd.dddd)") // latitude
        .expression("([NS])")
        .number("(ddd)(dd.dddd)") // longitude
        .expression("([EW])")
        .number("(ddd.d)") // speed
        .number("(dd)(dd)(dd)") // date (yymmdd)
        .number("(ddd.dd)") // course
        .group_begin()
        .number("(d{8})") // state
        .number("L(d{6})") // odometer
        .group_end_with("?")
        .compile()
});

struct CarscopDecoder;

impl ProtocolDecoder for CarscopDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let sentence = message.into_text()?;

        let session = match sentence.split_once("UB05") {
            Some((_, rest)) => ctx.device_session(&[java::substring(rest, 0, 15)?])?,
            None => ctx.existing_session()?,
        };
        let Some(session) = session else { return Ok(None) };

        let mut parser = Parser::new(&PATTERN, &sentence);
        if !parser.matches() {
            return Ok(None);
        }

        let mut position = ctx.new_position(&session);

        let builder =
            DateBuilder::new().set_time(parser.next_int_or(0)?, parser.next_int_or(0)?, parser.next_int_or(0)?);

        position.set_valid(parser.next() == Some("A"));
        position.set_latitude(parser.next_coordinate()?)?;
        position.set_longitude(parser.next_coordinate()?)?;
        position.set_speed(parser.next_double_or(0.0)?);

        let builder = builder.set_date(parser.next_int_or(0)?, parser.next_int_or(0)?, parser.next_int_or(0)?);
        position.set_time(builder.get_date());

        position.set_course(parser.next_double_or(0.0)?);

        if parser.has_next_n(2) {
            position.set(Position::KEY_STATUS, parser.next());
            position.set(Position::KEY_ODOMETER, parser.next_int_or(0)?);
        }

        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("carscop", |pipeline, class, _args| match class {
    "CarscopProtocolDecoder" => {
        pipeline.decoder(CarscopDecoder);
    }
    other => panic!("{other}"),
});
