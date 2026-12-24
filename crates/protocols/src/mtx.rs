// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2015 - 2018 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("mtx").tcp(|pipeline, _config| {
        pipeline
            .frame(LineBasedFrameDecoder::new(MAX_FRAME_LENGTH))
            .string_encoder()
            .string_decoder()
            .decoder(MtxDecoder);
    })
}

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("#MTX,")
        .number("(d+),") // imei
        .number("(dddd)(dd)(dd),") // date (yyyymmdd)
        .number("(dd)(dd)(dd),") // time (hhmmss)
        .number("(-?d+.d+),") // latitude
        .number("(-?d+.d+),") // longitude
        .number("(d+.?d*),") // speed
        .number("(d+),") // course
        .number("(d+.?d*),") // odometer
        .group_begin()
        .number("d+")
        .or()
        .text("X")
        .group_end()
        .text(",")
        .expression("(?:[01]|X),")
        .expression("([01]+),") // input
        .expression("([01]+),") // output
        .number("(d+),") // adc1
        .number("(d+)") // adc2
        .any()
        .compile()
});

struct MtxDecoder;

impl ProtocolDecoder for MtxDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        ctx.write("#ACK");

        let sentence = message.into_text()?;
        let mut parser = Parser::new(&PATTERN, &sentence);
        if !parser.matches() {
            return Ok(None);
        }

        let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };
        let mut position = ctx.new_position(&session);

        position.set_time(parser.next_date_time()?);

        position.set_valid(true);
        position.set_latitude(parser.next_double_or(0.0)?)?;
        position.set_longitude(parser.next_double_or(0.0)?)?;
        position.set_speed(parser.next_double_or(0.0)?);
        position.set_course(parser.next_double_or(0.0)?);

        position.set(Position::KEY_ODOMETER, parser.next_double_or(0.0)? * 1000.0);
        position.set(Position::KEY_INPUT, parser.next());
        position.set(Position::KEY_OUTPUT, parser.next());
        position.set(format!("{}1", Position::PREFIX_ADC), parser.next());
        position.set(format!("{}2", Position::PREFIX_ADC), parser.next());

        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("mtx", |pipeline, class, _args| match class {
    "MtxProtocolDecoder" => {
        pipeline.decoder(MtxDecoder);
    }
    other => panic!("{other}"),
});
