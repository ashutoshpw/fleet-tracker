// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2016 - 2018 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("cguard").tcp(|pipeline, _config| {
        pipeline
            .frame(LineBasedFrameDecoder::new(MAX_FRAME_LENGTH))
            .string_decoder()
            .string_encoder()
            .decoder(CguardDecoder);
    })
}

static PATTERN_NV: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("NV:")
        .number("(dd)(dd)(dd) ") // date (yymmdd)
        .number("(dd)(dd)(dd)") // time (hhmmss)
        .number(":(-?d+.d+)") // longitude
        .number(":(-?d+.d+)") // latitude
        .number(":(d+.?d*)") // speed
        .number(":(?:NAN|(d+.?d*))") // accuracy
        .number(":(?:NAN|(d+.?d*))") // course
        .number(":(?:NAN|(d+.?d*))")
        .optional() // altitude
        .compile()
});

static PATTERN_BC: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("BC:")
        .number("(dd)(dd)(dd) ") // date (yymmdd)
        .number("(dd)(dd)(dd):") // time (hhmmss)
        .expression("(.+)") // data
        .compile()
});

fn decode_position(ctx: &Context, session: &DeviceSession, sentence: &str) -> Decoded {
    let mut parser = Parser::new(&PATTERN_NV, sentence);
    if !parser.matches() {
        return Ok(None);
    }

    let mut position = ctx.new_position(session);

    position.set_time(parser.next_date_time()?);

    position.set_valid(true);
    position.set_latitude(parser.next_double_or(0.0)?)?;
    position.set_longitude(parser.next_double_or(0.0)?)?;
    position.set_speed(units::knots_from_kph(parser.next_double_or(0.0)?));

    position.set_accuracy(parser.next_double_or(0.0)?);

    position.set_course(parser.next_double_or(0.0)?);
    position.set_altitude(parser.next_double_or(0.0)?);

    Ok(Some(vec![position]))
}

fn decode_status(ctx: &Context, session: &DeviceSession, sentence: &str) -> Decoded {
    let mut parser = Parser::new(&PATTERN_BC, sentence);
    if !parser.matches() {
        return Ok(None);
    }

    let mut position = ctx.new_position(session);

    ctx.last_location(&mut position, parser.next_date_time()?);

    for pair in java::split(parser.next_str()?, ":").chunks_exact(2) {
        let (key, value) = (java::at(pair, 0)?, java::at(pair, 1)?);
        match key {
            "CSQ1" => position.set(Position::KEY_RSSI, java::parse_int(value)?),
            "NSQ1" => position.set(Position::KEY_SATELLITES, java::parse_int(value)?),
            "BAT1" if value.contains('.') => position.set(Position::KEY_BATTERY, java::parse_double(value)?),
            "BAT1" => position.set(Position::KEY_BATTERY_LEVEL, java::parse_int(value)?),
            "PWR1" => position.set(Position::KEY_POWER, java::parse_double(value)?),
            _ => position.set(key.to_lowercase(), value),
        }
    }

    Ok(Some(vec![position]))
}

struct CguardDecoder;

impl ProtocolDecoder for CguardDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let sentence = message.into_text()?;

        if let Some(id) = sentence.strip_prefix("ID:").or_else(|| sentence.strip_prefix("IDRO:")) {
            ctx.device_session(&[id])?;
            return Ok(None);
        }

        let Some(session) = ctx.existing_session()? else { return Ok(None) };

        if sentence.starts_with("NV:") {
            decode_position(ctx, &session, &sentence)
        } else if sentence.starts_with("BC:") {
            decode_status(ctx, &session, &sentence)
        } else {
            Ok(None)
        }
    }
}

fleet_core::protocol_test!("cguard", |pipeline, class, _args| match class {
    "CguardProtocolDecoder" => {
        pipeline.decoder(CguardDecoder);
    }
    other => panic!("{other}"),
});
