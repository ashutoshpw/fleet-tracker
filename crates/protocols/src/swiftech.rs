// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2020 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("swiftech").tcp(|pipeline, _config| {
        pipeline
            .frame(CharacterDelimiterFrameDecoder::new(MAX_FRAME_LENGTH, &["#"]))
            .string_encoder()
            .string_decoder()
            .decoder(SwiftechDecoder);
    })
}

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("@@")
        .number("(d+),") // imei
        .expression("[^,]*,")
        .expression("[^,]*,")
        .number("(dd)(dd)(dd),") // time (hhmmss)
        .number("(dd)(dd.d+),") // latitude
        .expression("([NS]),")
        .number("(d{2,3})(dd.d+),") // longitude
        .expression("([EW]),")
        .number("(d+.d+),") // speed
        .number("(dd)(dd)(dd),") // date (ddmmyy)
        .expression("([AV]),") // validity
        .number("(d{4}),") // status
        .number("([01]),") // charge
        .number("d+,") // reserved
        .number("(d+),") // adc1
        .number("(d+),") // adc2
        .any()
        .compile()
});

struct SwiftechDecoder;

impl ProtocolDecoder for SwiftechDecoder {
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

        position.set_latitude(parser.next_coordinate()?)?;
        position.set_longitude(parser.next_coordinate()?)?;
        position.set_speed(parser.next_double_or(0.0)?);

        let builder = builder.set_date_reverse(parser.next_int_or(0)?, parser.next_int_or(0)?, parser.next_int_or(0)?);
        position.set_time(builder.get_date());

        position.set_valid(parser.next_str()? == "A");

        position.set(Position::KEY_STATUS, parser.next_int()?);

        position.set(Position::KEY_CHARGE, parser.next_int_or(0)? > 0);

        position.set(format!("{}1", Position::PREFIX_ADC), parser.next_int_or(0)? as f64 / 1000.0);
        position.set(format!("{}2", Position::PREFIX_ADC), parser.next_int_or(0)? as f64 / 1000.0);

        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("swiftech", |pipeline, class, _args| match class {
    "SwiftechProtocolDecoder" => {
        pipeline.decoder(SwiftechDecoder);
    }
    other => panic!("{other}"),
});
