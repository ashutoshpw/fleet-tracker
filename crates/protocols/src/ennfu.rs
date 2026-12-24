// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2021 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("ennfu").tcp(|pipeline, _config| {
        pipeline
            .frame(CharacterDelimiterFrameDecoder::new(MAX_FRAME_LENGTH, &["$"]))
            .string_encoder()
            .string_decoder()
            .decoder(EnnfuDecoder);
    })
}

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("Ennfu:")
        .number("(d+),") // imei
        .number("(dd)(dd)(dd).dd,") // time (hhmmss)
        .expression("([AV]),") // validity
        .number("(dd)(dd.d+),") // latitude
        .expression("([NS]),")
        .number("(ddd)(dd.d+),") // longitude
        .expression("([EW]),")
        .number("(d+.d+)?,") // speed
        .number("(d+.d+)?,") // course
        .number("(dd)(dd)(dd),") // date (ddmmyy)
        .number("(d+),") // rssi
        .number("(d+.d+),") // battery
        .number("(d+.d+),") // battery level
        .number("(Vd.dd)") // firmware version
        .compile()
});

struct EnnfuDecoder;

impl ProtocolDecoder for EnnfuDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let sentence = message.into_text()?;
        let mut parser = Parser::new(&PATTERN, &sentence);
        if !parser.matches() {
            return Ok(None);
        }

        let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };
        let mut position = ctx.new_position(&session);

        let date_builder =
            DateBuilder::new().set_time(parser.next_int_or(0)?, parser.next_int_or(0)?, parser.next_int_or(0)?);

        position.set_valid(parser.next() == Some("A"));
        position.set_latitude(parser.next_coordinate()?)?;
        position.set_longitude(parser.next_coordinate()?)?;
        position.set_speed(parser.next_double_or(0.0)?);
        position.set_course(parser.next_double_or(0.0)?);

        let date_builder =
            date_builder.set_date_reverse(parser.next_int_or(0)?, parser.next_int_or(0)?, parser.next_int_or(0)?);
        position.set_time(date_builder.get_date());

        position.set(Position::KEY_RSSI, parser.next_int()?);
        position.set(Position::KEY_BATTERY, parser.next_double()?);
        position.set(Position::KEY_BATTERY_LEVEL, parser.next_double()?);
        position.set(Position::KEY_VERSION_FW, parser.next());

        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("ennfu", |pipeline, class, _args| match class {
    "EnnfuProtocolDecoder" => {
        pipeline.decoder(EnnfuDecoder);
    }
    other => panic!("{other}"),
});
