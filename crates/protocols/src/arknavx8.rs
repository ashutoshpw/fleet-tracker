// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2016 - 2018 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("arknavx8").tcp(|pipeline, _config| {
        pipeline
            .frame(CharacterDelimiterFrameDecoder::new(MAX_FRAME_LENGTH, &[";"]))
            .string_encoder()
            .string_decoder()
            .decoder(ArknavX8Decoder);
    })
}

static PATTERN_1G: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .expression("(..),") // type
        .number("(dd)(dd)(dd)") // date (yymmdd)
        .number("(dd)(dd)(dd),") // time (hhmmss)
        .expression("([AV]),") // validity
        .number("(d+)(dd.d+)([NS]),") // latitude
        .number("(d+)(dd.d+)([EW]),") // longitude
        .number("(d+.d+),") // speed
        .number("(d+),") // course
        .number("(d+.d+),") // hdop
        .number("(d+)") // status
        .compile()
});

static PATTERN_2G: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .expression("..,") // type
        .number("(dd)(dd)(dd)") // date (yymmdd)
        .number("(dd)(dd)(dd),") // time (hhmmss)
        .number("(d+),") // satellites
        .number("(d+.d+),") // altitude
        .number("(d+.d+),") // power
        .number("(d+.d+),") // battery
        .number("(d+.d+)") // odometer
        .compile()
});

struct ArknavX8Decoder;

impl ProtocolDecoder for ArknavX8Decoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let sentence = message.into_text()?;

        if java::char_at(&sentence, 2)? != ',' {
            ctx.device_session(&[java::substring(&sentence, 0, 15)?])?;
            return Ok(None);
        }

        match java::substring(&sentence, 0, 2)? {
            "1G" | "1R" | "1M" => decode_1g(ctx, &sentence),
            "2G" => decode_2g(ctx, &sentence),
            _ => Ok(None),
        }
    }
}

fn decode_1g(ctx: &mut Context, sentence: &str) -> Decoded {
    let mut parser = Parser::new(&PATTERN_1G, sentence);
    if !parser.matches() {
        return Ok(None);
    }

    let Some(session) = ctx.existing_session()? else { return Ok(None) };
    let mut position = ctx.new_position(&session);

    position.set(Position::KEY_TYPE, parser.next());

    position.set_time(parser.next_date_time()?);

    position.set_valid(parser.next() == Some("A"));
    position.set_latitude(parser.next_coordinate()?)?;
    position.set_longitude(parser.next_coordinate()?)?;
    position.set_speed(parser.next_double_or(0.0)?);
    position.set_course(parser.next_double_or(0.0)?);

    position.set(Position::KEY_HDOP, parser.next_double_or(0.0)?);
    position.set(Position::KEY_STATUS, parser.next());

    Ok(Some(vec![position]))
}

fn decode_2g(ctx: &mut Context, sentence: &str) -> Decoded {
    let mut parser = Parser::new(&PATTERN_2G, sentence);
    if !parser.matches() {
        return Ok(None);
    }

    let Some(session) = ctx.existing_session()? else { return Ok(None) };
    let mut position = ctx.new_position(&session);

    ctx.last_location(&mut position, parser.next_date_time()?);

    position.set(Position::KEY_SATELLITES, parser.next_int()?);
    position.set_altitude(parser.next_double_or(0.0)?);
    position.set(Position::KEY_POWER, parser.next_double()?);
    position.set(Position::KEY_BATTERY, parser.next_double()?);
    position.set(Position::KEY_ODOMETER, parser.next_double_or(0.0)? * 1852.0 / 3600.0);

    Ok(Some(vec![position]))
}

fleet_core::protocol_test!("arknavx8", |pipeline, class, _args| match class {
    "ArknavX8ProtocolDecoder" => {
        pipeline.decoder(ArknavX8Decoder);
    }
    other => panic!("{other}"),
});
