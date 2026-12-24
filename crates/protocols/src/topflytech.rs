// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2013 - 2018 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("topflytech").tcp(|pipeline, _config| {
        pipeline
            .frame(CharacterDelimiterFrameDecoder::new(MAX_FRAME_LENGTH, &[")"]))
            .string_decoder()
            .string_encoder()
            .decoder(TopflytechDecoder);
    })
}

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("(")
        .number("(d+)") // imei
        .any()
        .number("(dd)(dd)(dd)") // date (yymmdd)
        .number("(dd)(dd)(dd)") // time (hhmmss)
        .expression("([AV])")
        .number("(dd)(dd.dddd)([NS])") // latitude
        .number("(ddd)(dd.dddd)([EW])") // longitude
        .number("(ddd.d)") // speed
        .number("(d+.d+)") // course
        .compile()
});

struct TopflytechDecoder;

impl ProtocolDecoder for TopflytechDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let sentence = message.into_text()?;
        let mut parser = Parser::new(&PATTERN, &sentence);
        if !parser.matches() {
            return Ok(None);
        }

        let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };
        let mut position = ctx.new_position(&session);

        position.set_time(parser.next_date_time()?);

        position.set_valid(parser.next() == Some("A"));
        position.set_latitude(parser.next_coordinate()?)?;
        position.set_longitude(parser.next_coordinate()?)?;
        position.set_speed(parser.next_double_or(0.0)?);
        position.set_course(parser.next_double_or(0.0)?);

        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("topflytech", |pipeline, class, _args| match class {
    "TopflytechProtocolDecoder" => {
        pipeline.decoder(TopflytechDecoder);
    }
    other => panic!("{other}"),
});
