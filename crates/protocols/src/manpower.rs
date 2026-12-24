// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2013 - 2018 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("manpower").tcp(|pipeline, _config| {
        pipeline
            .frame(CharacterDelimiterFrameDecoder::new(MAX_FRAME_LENGTH, &[";"]))
            .string_encoder()
            .string_decoder()
            .decoder(ManPowerDecoder);
    })
}

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("simei:")
        .number("(d+),") // imei
        .expression("[^,]*,[^,]*,")
        .expression("([^,]*),") // status
        .number("d+,d+,d+.?d*,")
        .number("(dd)(dd)(dd)") // date (yymmdd)
        .number("(dd)(dd)(dd),") // time (hhmmss)
        .expression("([AV]),") // validity
        .number("(dd)(dd.dddd),") // latitude
        .expression("([NS]),")
        .number("(ddd)(dd.dddd),") // longitude
        .expression("([EW])?,")
        .number("(d+.?d*),") // speed
        .any()
        .compile()
});

struct ManPowerDecoder;

impl ProtocolDecoder for ManPowerDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let sentence = message.into_text()?;
        let mut parser = Parser::new(&PATTERN, &sentence);
        if !parser.matches() {
            return Ok(None);
        }

        let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };
        let mut position = ctx.new_position(&session);

        position.set(Position::KEY_STATUS, parser.next());

        position.set_time(parser.next_date_time()?);

        position.set_valid(parser.next_str()? == "A");
        position.set_latitude(parser.next_coordinate()?)?;
        position.set_longitude(parser.next_coordinate()?)?;
        position.set_speed(parser.next_double_or(0.0)?);

        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("manpower", |pipeline, class, _args| match class {
    "ManPowerProtocolDecoder" => {
        pipeline.decoder(ManPowerDecoder);
    }
    other => panic!("{other}"),
});
