// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2014 - 2018 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("haicom").tcp(|pipeline, _config| {
        pipeline
            .frame(CharacterDelimiterFrameDecoder::new(MAX_FRAME_LENGTH, &["*"]))
            .string_decoder()
            .string_encoder()
            .decoder(HaicomDecoder);
    })
}

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("$GPRS")
        .number("(d+),") // imei
        .expression("([^,]+),") // version
        .number("(dd)(dd)(dd),") // date (yymmdd)
        .number("(dd)(dd)(dd),") // time (hhmmss)
        .number("(d)") // flags
        .number("(dd)(d{5})") // latitude
        .number("(ddd)(d{5}),") // longitude
        .number("(d+),") // speed
        .number("(d+),") // course
        .number("(d+),") // status
        .number("(d+)?,") // gprs counting value
        .number("(d+)?,") // gps power saving counting value
        .number("(d+),") // switch status
        .number("(d+)") // relay status
        .expression("(?:[LH]{2})?") // power status
        .number("#V(d+)") // battery
        .any()
        .compile()
});

struct HaicomDecoder;

impl ProtocolDecoder for HaicomDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let sentence = message.into_text()?;
        let mut parser = Parser::new(&PATTERN, &sentence);
        if !parser.matches() {
            return Ok(None);
        }

        let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };
        let mut position = ctx.new_position(&session);

        position.set(Position::KEY_VERSION_FW, parser.next());

        position.set_time(parser.next_date_time()?);

        let flags = parser.next_int_or(0)?;

        position.set_valid(bits::check(flags, 0));

        let latitude = parser.next_double_or(0.0)? + parser.next_double_or(0.0)? / 60000.0;
        position.set_latitude(if bits::check(flags, 2) { latitude } else { -latitude })?;

        let longitude = parser.next_double_or(0.0)? + parser.next_double_or(0.0)? / 60000.0;
        position.set_longitude(if bits::check(flags, 1) { longitude } else { -longitude })?;

        position.set_speed(parser.next_double_or(0.0)? / 10.0);
        position.set_course(parser.next_double_or(0.0)? / 10.0);

        position.set(Position::KEY_STATUS, parser.next());
        position.set("gprsCount", parser.next());
        position.set("powersaveCountdown", parser.next());
        position.set(Position::KEY_INPUT, parser.next());
        position.set(Position::KEY_OUTPUT, parser.next());
        position.set(Position::KEY_BATTERY, parser.next_double_or(0.0)? / 10.0);

        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("haicom", |pipeline, class, _args| match class {
    "HaicomProtocolDecoder" => {
        pipeline.decoder(HaicomDecoder);
    }
    other => panic!("{other}"),
});
