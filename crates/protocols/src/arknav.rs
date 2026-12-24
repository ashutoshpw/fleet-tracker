// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2016 - 2022 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("arknav")
        .tcp(|pipeline, _config| {
            pipeline
                .frame(CharacterDelimiterFrameDecoder::new(MAX_FRAME_LENGTH, &["\r"]))
                .string_decoder()
                .string_encoder()
                .decoder(ArknavDecoder);
        })
        .udp(|pipeline, _config| {
            pipeline.string_decoder().string_encoder().decoder(ArknavDecoder);
        })
}

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .number("(d+),") // imei
        .expression(".{6},") // id code
        .number("ddd,") // status
        .number("Lddd,") // version
        .expression("([AV]),") // validity
        .number("(dd)(dd.d+),") // latitude
        .expression("([NS]),")
        .number("(ddd)(dd.d+),") // longitude
        .expression("([EW]),")
        .number("(d+.?d*),") // speed
        .number("(d+.?d*),") // course
        .number("(d+.?d*),") // hdop
        .number("(dd):(dd):(dd) ") // time (hh:mm:ss)
        .number("(dd)-(dd)-(dd),") // date (dd-mm-yy)
        .any()
        .compile()
});

struct ArknavDecoder;

impl ProtocolDecoder for ArknavDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let sentence = message.into_text()?;
        let mut parser = Parser::new(&PATTERN, &sentence);
        if !parser.matches() {
            return Ok(None);
        }

        let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };
        let mut position = ctx.new_position(&session);

        position.set_valid(parser.next() == Some("A"));
        position.set_latitude(parser.next_coordinate()?)?;
        position.set_longitude(parser.next_coordinate()?)?;
        position.set_speed(parser.next_double_or(0.0)?);
        position.set_course(parser.next_double_or(0.0)?);

        position.set(Position::KEY_HDOP, parser.next_double_or(0.0)?);

        position.set_time(parser.next_date_time_as(DateTimeFormat::HmsDmy)?);

        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("arknav", |pipeline, class, _args| match class {
    "ArknavProtocolDecoder" => {
        pipeline.decoder(ArknavDecoder);
    }
    other => panic!("{other}"),
});
