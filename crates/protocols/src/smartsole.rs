// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2018 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("smartsole").tcp(|pipeline, _config| {
        pipeline
            .frame(CharacterDelimiterFrameDecoder::new(MAX_FRAME_LENGTH, &["$"]))
            .string_encoder()
            .string_decoder()
            .decoder(SmartSoleDecoder);
    })
}

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("#GTXRP=")
        .number("(d+),") // imei
        .number("d+,") // report type
        .number("(dd)(dd)(dd)") // date (yymmdd)
        .number("(dd)(dd)(dd),") // time (hhmmss)
        .number("(-?d+.d+),") // latitude
        .number("(-?d+.d+),") // longitude
        .number("(-?d+),") // altitude
        .number("(d+),") // speed
        .number("([01]),") // valid
        .number("(d+),") // satellites
        .number("(d+.d+),") // hdop
        .number("(dd)(dd)(dd)") // date (yymmdd)
        .number("(dd)(dd)(dd),") // time (hhmmss)
        .number("(d+.d+),") // battery
        .number("(d+)") // status
        .compile()
});

struct SmartSoleDecoder;

impl ProtocolDecoder for SmartSoleDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let sentence = message.into_text()?;
        let mut parser = Parser::new(&PATTERN, &sentence);
        if !parser.matches() {
            return Ok(None);
        }

        let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };
        let mut position = ctx.new_position(&session);

        position.set_fix_time(parser.next_date_time()?);

        position.set_latitude(parser.next_double_or(0.0)?)?;
        position.set_longitude(parser.next_double_or(0.0)?)?;
        position.set_altitude(parser.next_int_or(0)? as f64);
        position.set_speed(units::knots_from_kph(parser.next_int_or(0)? as f64));
        position.set_valid(parser.next_int_or(0)? == 1);

        position.set(Position::KEY_SATELLITES, parser.next_int()?);
        position.set(Position::KEY_HDOP, parser.next_double()?);

        position.set_device_time(parser.next_date_time()?);

        position.set(Position::KEY_BATTERY, parser.next_double()?);
        position.set(Position::KEY_STATUS, parser.next_int()?);

        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("smartsole", |pipeline, class, _args| match class {
    "SmartSoleProtocolDecoder" => {
        pipeline.decoder(SmartSoleDecoder);
    }
    other => panic!("{other}"),
});
