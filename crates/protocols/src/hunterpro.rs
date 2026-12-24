// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2016 - 2018 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("hunterpro").tcp(|pipeline, _config| {
        pipeline
            .frame(CharacterDelimiterFrameDecoder::new(MAX_FRAME_LENGTH, &["\r"]))
            .string_encoder()
            .string_decoder()
            .decoder(HunterProDecoder);
    })
}

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .number(">(d+)<") // identifier
        .text("$GPRMC,")
        .number("(dd)(dd)(dd).?d*,") // time (hhmmss)
        .expression("([AV]),") // validity
        .number("(dd)(dd.d+),") // latitude
        .expression("([NS]),")
        .number("(ddd)(dd.d+),") // longitude
        .expression("([EW]),")
        .number("(d+.?d*)?,") // speed
        .number("(d+.?d*)?,") // course
        .number("(dd)(dd)(dd)") // date (ddmmyy)
        .any()
        .compile()
});

struct HunterProDecoder;

impl ProtocolDecoder for HunterProDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let sentence = message.into_text()?;
        let mut parser = Parser::new(&PATTERN, &sentence);
        if !parser.matches() {
            return Ok(None);
        }

        let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };
        let mut position = ctx.new_position(&session);

        let date = DateBuilder::new().set_time(parser.next_int_or(0)?, parser.next_int_or(0)?, parser.next_int_or(0)?);

        position.set_valid(parser.next() == Some("A"));
        position.set_latitude(parser.next_coordinate()?)?;
        position.set_longitude(parser.next_coordinate()?)?;
        position.set_speed(parser.next_double_or(0.0)?);
        position.set_course(parser.next_double_or(0.0)?);

        let date = date.set_date_reverse(parser.next_int_or(0)?, parser.next_int_or(0)?, parser.next_int_or(0)?);
        position.set_time(date.get_date());

        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("hunterpro", |pipeline, class, _args| match class {
    "HunterProProtocolDecoder" => {
        pipeline.decoder(HunterProDecoder);
    }
    other => panic!("{other}"),
});
