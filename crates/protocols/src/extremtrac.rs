// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2016 - 2018 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("extremtrac").tcp(|pipeline, _config| {
        pipeline
            .frame(LineBasedFrameDecoder::new(MAX_FRAME_LENGTH))
            .string_decoder()
            .string_encoder()
            .decoder(ExtremTracDecoder);
    })
}

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("$GPRMC,")
        .number("(d+),") // device id
        .number("(dd)(dd)(dd).(ddd),") // time (hhmmss.sss)
        .expression("([AV]),") // validity
        .number("(d+)(dd.d+),") // latitude
        .expression("([NS]),")
        .number("(d+)(dd.d+),") // longitude
        .expression("([EW]),")
        .number("(d+.?d*),") // speed
        .number("(d+.?d*),") // course
        .number("(dd)(dd)(dd),") // date (ddmmyy)
        .any()
        .compile()
});

struct ExtremTracDecoder;

impl ProtocolDecoder for ExtremTracDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let sentence = message.into_text()?;
        let mut parser = Parser::new(&PATTERN, &sentence);
        if !parser.matches() {
            return Ok(None);
        }

        let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };
        let mut position = ctx.new_position(&session);

        let builder = DateBuilder::new().set_time_millis(
            parser.next_int_or(0)?,
            parser.next_int_or(0)?,
            parser.next_int_or(0)?,
            parser.next_int_or(0)?,
        );

        position.set_valid(parser.next() == Some("A"));
        position.set_latitude(parser.next_coordinate()?)?;
        position.set_longitude(parser.next_coordinate()?)?;
        position.set_speed(parser.next_double_or(0.0)?);
        position.set_course(parser.next_double_or(0.0)?);

        let builder = builder.set_date_reverse(parser.next_int_or(0)?, parser.next_int_or(0)?, parser.next_int_or(0)?);
        position.set_time(builder.get_date());

        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("extremtrac", |pipeline, class, _args| match class {
    "ExtremTracProtocolDecoder" => {
        pipeline.decoder(ExtremTracDecoder);
    }
    other => panic!("{other}"),
});
