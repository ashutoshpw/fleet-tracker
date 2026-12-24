// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2018 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("cautela").tcp(|pipeline, _config| {
        pipeline
            .frame(LineBasedFrameDecoder::new(MAX_FRAME_LENGTH))
            .string_encoder()
            .string_decoder()
            .decoder(CautelaDecoder);
    })
}

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .number("(d+),") // type
        .number("(d+),") // imei
        .number("(dd),(dd),(dd),") // date (ddmmyy)
        .number("(-?d+.d+),") // latitude
        .number("(-?d+.d+),") // longitude
        .number("(dd)(dd),") // time (hhmm)
        .any()
        .compile()
});

struct CautelaDecoder;

impl ProtocolDecoder for CautelaDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let sentence = message.into_text()?;
        let mut parser = Parser::new(&PATTERN, &sentence);
        if !parser.matches() {
            return Ok(None);
        }

        parser.next(); // type

        let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };
        let mut position = ctx.new_position(&session);

        let builder =
            DateBuilder::new().set_date_reverse(parser.next_int_or(0)?, parser.next_int_or(0)?, parser.next_int_or(0)?);

        position.set_valid(true);
        position.set_latitude(parser.next_double_or(0.0)?)?;
        position.set_longitude(parser.next_double_or(0.0)?)?;

        let builder = builder.set_hour(parser.next_int_or(0)?).set_minute(parser.next_int_or(0)?);
        position.set_time(builder.get_date());

        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("cautela", |pipeline, class, _args| match class {
    "CautelaProtocolDecoder" => {
        pipeline.decoder(CautelaDecoder);
    }
    other => panic!("{other}"),
});
