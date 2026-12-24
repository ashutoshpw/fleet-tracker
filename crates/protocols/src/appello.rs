// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2016 - 2018 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("appello").tcp(|pipeline, _config| {
        pipeline
            .frame(LineBasedFrameDecoder::new(MAX_FRAME_LENGTH))
            .string_decoder()
            .string_encoder()
            .decoder(AppelloDecoder);
    })
}

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("FOLLOWIT,") // brand
        .number("(d+),") // imei
        .group_begin()
        .number("(dd)(dd)(dd)") // date (yymmdd)
        .number("(dd)(dd)(dd).?d*,") // time (hhmmss)
        .or()
        .text("UTCTIME,")
        .group_end()
        .number("(-?d+.d+),") // latitude
        .number("(-?d+.d+),") // longitude
        .number("(d+),") // speed
        .number("(d+),") // course
        .number("(d+),") // satellites
        .number("(-?d+),") // altitude
        .expression("([FL]),") // gps state
        .any()
        .compile()
});

struct AppelloDecoder;

impl ProtocolDecoder for AppelloDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let sentence = message.into_text()?;
        let mut parser = Parser::new(&PATTERN, &sentence);
        if !parser.matches() {
            return Ok(None);
        }

        let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };
        let mut position = ctx.new_position(&session);

        if parser.has_next_n(6) {
            position.set_time(parser.next_date_time()?);
        } else {
            ctx.last_location(&mut position, None);
        }

        position.set_latitude(parser.next_double_or(0.0)?)?;
        position.set_longitude(parser.next_double_or(0.0)?)?;
        position.set_speed(parser.next_double_or(0.0)?);
        position.set_course(parser.next_double_or(0.0)?);

        position.set(Position::KEY_SATELLITES, parser.next_int_or(0)?);

        position.set_altitude(parser.next_double_or(0.0)?);

        position.set_valid(parser.next_str()? == "F");

        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("appello", |pipeline, class, _args| match class {
    "AppelloProtocolDecoder" => {
        pipeline.decoder(AppelloDecoder);
    }
    other => panic!("{other}"),
});
