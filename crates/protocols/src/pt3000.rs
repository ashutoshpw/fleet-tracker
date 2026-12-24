// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2013 - 2018 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("pt3000").tcp(|pipeline, _config| {
        pipeline
            .frame(CharacterDelimiterFrameDecoder::new(MAX_FRAME_LENGTH, &["d"])) // probably wrong
            .string_encoder()
            .string_decoder()
            .decoder(Pt3000Decoder);
    })
}

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .number("%(d+),") // imei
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

struct Pt3000Decoder;

impl ProtocolDecoder for Pt3000Decoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let sentence = message.into_text()?;
        let mut parser = Parser::new(&PATTERN, &sentence);
        if !parser.matches() {
            return Ok(None);
        }

        let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };
        let mut position = ctx.new_position(&session);

        let builder =
            DateBuilder::new().set_time(parser.next_int_or(0)?, parser.next_int_or(0)?, parser.next_int_or(0)?);

        position.set_valid(parser.next_str()? == "A");
        position.set_latitude(parser.next_coordinate()?)?;
        position.set_longitude(parser.next_coordinate()?)?;
        position.set_speed(parser.next_double_or(0.0)?);
        position.set_course(parser.next_double_or(0.0)?);

        let builder = builder.set_date_reverse(parser.next_int_or(0)?, parser.next_int_or(0)?, parser.next_int_or(0)?);
        position.set_time(builder.get_date());

        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("pt3000", |pipeline, class, _args| match class {
    "Pt3000ProtocolDecoder" => {
        pipeline.decoder(Pt3000Decoder);
    }
    other => panic!("{other}"),
});
