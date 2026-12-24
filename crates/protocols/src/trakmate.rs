// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2016 - 2018 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("trakmate").tcp(|pipeline, _config| {
        pipeline
            .frame(CharacterDelimiterFrameDecoder::new(MAX_FRAME_LENGTH, &["#"]))
            .string_encoder()
            .string_decoder()
            .decoder(TrakMateDecoder);
    })
}

static PATTERN_SRT: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("^TMSRT|")
        .expression("([^ ]+)|") // uid
        .number("(d+.d+)|") // latitude
        .number("(d+.d+)|") // longitude
        .number("(dd)(dd)(dd)|") // time (hhmmss)
        .number("(dd)(dd)(dd)|") // date (ddmmyy)
        .number("(d+.d+)|") // software ver
        .number("(d+.d+)|") // Hardware ver
        .any()
        .compile()
});

static PATTERN_PER: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("^TM")
        .expression("...|") // type
        .expression("([^ ]+)|") // uid
        .number("(d+)|") // seq
        .number("(d+.d+)|") // latitude
        .number("(d+.d+)|") // longitude
        .number("(dd)(dd)(dd)|") // time (hhmmss)
        .number("(dd)(dd)(dd)|") // date (ddmmyy)
        .number("(d+.d+)|") // speed
        .number("(d+.d+)|") // heading
        .number("(d+)|")
        .optional() // satellites
        .number("([01])|") // ignition
        .group_begin()
        .number("(d+)|") // dop1
        .number("(d+)|") // dop2
        .number("(d+.d+)|") // analog
        .number("(d+.d+)|") // internal battery
        .or()
        .number("-?d+ -?d+ -?d+|") // accelerometer
        .number("([01])|") // movement
        .group_end()
        .number("(d+.d+)|") // vehicle battery
        .number("(d+.d+)|") // gps odometer
        .number("(d+.d+)|")
        .optional() // pulse odometer
        .number("([01])|") // main power status
        .number("([01])|") // gps data validity
        .number("([01])|") // live or cache
        .any()
        .compile()
});

static PATTERN_ALT: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("^TMALT|")
        .expression("([^ ]+)|") // uid
        .number("(d+)|") // seq
        .number("(d+)|") // Alert type
        .number("(d+)|") // Alert status
        .number("(d+.d+)|") // latitude
        .number("(d+.d+)|") // longitude
        .number("(dd)(dd)(dd)|") // time (hhmmss)
        .number("(dd)(dd)(dd)|") // date (ddmmyy)
        .number("(d+.d+)|") // speed
        .number("(d+.d+)|") // heading
        .any()
        .compile()
});

fn decode_alarm(value: i32) -> Option<&'static str> {
    match value {
        1 => Some(Position::ALARM_SOS),
        3 => Some(Position::ALARM_GEOFENCE),
        4 => Some(Position::ALARM_POWER_CUT),
        _ => None,
    }
}

fn decode_srt(ctx: &mut Context, sentence: &str) -> Decoded {
    let mut parser = Parser::new(&PATTERN_SRT, sentence);
    if !parser.matches() {
        return Ok(None);
    }

    let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };
    let mut position = ctx.new_position(&session);

    position.set_latitude(parser.next_double_or(0.0)?)?;
    position.set_longitude(parser.next_double_or(0.0)?)?;

    position.set_time(parser.next_date_time_as(DateTimeFormat::HmsDmy)?);

    position.set(Position::KEY_VERSION_FW, parser.next());
    position.set(Position::KEY_VERSION_HW, parser.next());

    Ok(Some(vec![position]))
}

fn decode_alt(ctx: &mut Context, sentence: &str) -> Decoded {
    let mut parser = Parser::new(&PATTERN_ALT, sentence);
    if !parser.matches() {
        return Ok(None);
    }

    let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };
    let mut position = ctx.new_position(&session);

    parser.next(); // seq
    position.add_alarm(decode_alarm(parser.next_int_or(0)?));
    parser.next(); // alert status or data

    position.set_latitude(parser.next_double_or(0.0)?)?;
    position.set_longitude(parser.next_double_or(0.0)?)?;

    position.set_time(parser.next_date_time_as(DateTimeFormat::HmsDmy)?);

    position.set_speed(parser.next_double_or(0.0)?);
    position.set_course(parser.next_double_or(0.0)?);

    Ok(Some(vec![position]))
}

fn decode_per(ctx: &mut Context, sentence: &str) -> Decoded {
    let mut parser = Parser::new(&PATTERN_PER, sentence);
    if !parser.matches() {
        return Ok(None);
    }

    let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };
    let mut position = ctx.new_position(&session);

    parser.next(); // seq

    position.set_latitude(parser.next_double_or(0.0)?)?;
    position.set_longitude(parser.next_double_or(0.0)?)?;

    position.set_time(parser.next_date_time_as(DateTimeFormat::HmsDmy)?);

    position.set_speed(parser.next_double_or(0.0)?);
    position.set_course(parser.next_double_or(0.0)?);

    position.set(Position::KEY_SATELLITES, parser.next_int()?);
    position.set(Position::KEY_IGNITION, parser.next_int_or(0)? > 0);

    if parser.has_next_n(4) {
        position.set("dop1", parser.next_int()?);
        position.set("dop2", parser.next_int()?);
        position.set(format!("{}1", Position::PREFIX_ADC), parser.next_double()?);
        position.set(Position::KEY_BATTERY, parser.next_double()?);
    }

    if parser.has_next() {
        position.set(Position::KEY_MOTION, parser.next_int_or(0)? > 0);
    }

    position.set(Position::KEY_POWER, parser.next_double()?);
    position.set(Position::KEY_ODOMETER, parser.next_double()?);
    position.set("pulseOdometer", parser.next_double()?);
    position.set(Position::KEY_STATUS, parser.next_int()?);

    position.set_valid(parser.next_int_or(0)? > 0);

    position.set(Position::KEY_ARCHIVE, parser.next_int_or(0)? > 0);

    Ok(Some(vec![position]))
}

struct TrakMateDecoder;

impl ProtocolDecoder for TrakMateDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let sentence = message.into_text()?;
        let Some((_, content)) = sentence.split_once("^TM") else { return Ok(None) };

        match java::substring(content, 0, 3)? {
            "ALT" => decode_alt(ctx, &sentence),
            "SRT" => decode_srt(ctx, &sentence),
            _ => decode_per(ctx, &sentence),
        }
    }
}

fleet_core::protocol_test!("trakmate", |pipeline, class, _args| match class {
    "TrakMateProtocolDecoder" => {
        pipeline.decoder(TrakMateDecoder);
    }
    other => panic!("{other}"),
});
