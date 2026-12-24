// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("r16h").tcp(|pipeline, _config| {
        pipeline
            .frame(CharacterDelimiterFrameDecoder::new(MAX_FRAME_LENGTH, &["$"]))
            .string_encoder()
            .string_decoder()
            .decoder(R16hDecoder);
    })
}

static PATTERN_GPSD: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("@GPSD,")
        .number("(d+),") // imei
        .expression("([RS]),") // real time / history
        .number("(dddd)(dd)(dd),") // date
        .number("(dd)(dd)(dd),") // time
        .number("(d+.d+),") // latitude
        .expression("([NS]),")
        .number("(d+.d+),") // longitude
        .expression("([EW]),")
        .number("(d+),") // speed
        .number("(d+),") // course
        .number("(-?d+),") // altitude
        .number("(d+),") // battery
        .expression("([LR]),") // strap locking status
        .expression("(\\w*)") // alarm flag
        .compile()
});

static PATTERN_LBSD: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("@LBSD,")
        .number("(d+),") // imei
        .expression("([RS]),") // real time / history
        .number("(dddd)(dd)(dd),") // date
        .number("(dd)(dd)(dd),") // time
        .number("(d+)-") // mcc
        .number("(d+)-") // mnc
        .number("(x+)-") // lac
        .number("(x+):") // cid
        .number("(-?d+),,,") // rssi
        .number("(d+),") // battery
        .expression("([LR]),") // strap locking status
        .expression("(\\w*)") // alarm flag
        .compile()
});

struct R16hDecoder;

impl ProtocolDecoder for R16hDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let text = message.into_text()?;
        let sentence = text.trim_matches(|c: char| c <= ' ');

        let position = if let Some(id) = sentence.strip_prefix("@LINK,") {
            ctx.device_session(&[id])?;
            None
        } else if sentence.starts_with("@LBSD,") {
            decode_lbsd(ctx, sentence)?
        } else {
            decode_gpsd(ctx, sentence)?
        };
        Ok(position.map(|position| vec![position]))
    }
}

fn decode_gpsd(ctx: &mut Context, sentence: &str) -> Result<Option<Position>> {
    let mut parser = Parser::new(&PATTERN_GPSD, sentence);
    if !parser.matches() {
        return Ok(None);
    }

    let Some(mut position) = init_position(ctx, &mut parser)? else { return Ok(None) };

    position.set_time(parser.next_date_time()?);
    position.set_valid(true);
    position.set_latitude(parser.next_coordinate_as(CoordinateFormat::DegHem)?)?;
    position.set_longitude(parser.next_coordinate_as(CoordinateFormat::DegHem)?)?;
    position.set_speed(units::knots_from_kph(parser.next_int_or(0)? as f64));
    position.set_course(parser.next_int_or(0)? as f64);
    position.set_altitude(parser.next_int_or(0)? as f64);

    decode_status(&mut position, &mut parser)?;

    Ok(Some(position))
}

fn decode_lbsd(ctx: &mut Context, sentence: &str) -> Result<Option<Position>> {
    let mut parser = Parser::new(&PATTERN_LBSD, sentence);
    if !parser.matches() {
        return Ok(None);
    }

    let Some(mut position) = init_position(ctx, &mut parser)? else { return Ok(None) };

    ctx.last_location(&mut position, parser.next_date_time()?);

    position.set_network(Network::from(CellTower::with_signal(
        parser.next_int_or(0)?,
        parser.next_int_or(0)?,
        parser.next_hex_int_or(0)?,
        parser.next_hex_int_or(0)? as i64,
        parser.next_int_or(0)?,
    )));

    decode_status(&mut position, &mut parser)?;

    Ok(Some(position))
}

fn init_position(ctx: &mut Context, parser: &mut Parser<'_>) -> Result<Option<Position>> {
    let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };

    let mut position = ctx.new_position(&session);

    if parser.next_str()? == "S" {
        position.set(Position::KEY_ARCHIVE, true);
    }

    Ok(Some(position))
}

fn decode_status(position: &mut Position, parser: &mut Parser<'_>) -> Result<()> {
    position.set(Position::KEY_BATTERY_LEVEL, parser.next_int()?);
    position.set("strapLocked", parser.next_str()? == "L");

    match parser.next_str()? {
        "SOS" => position.add_alarm(Position::ALARM_SOS),
        "LBT" => position.add_alarm(Position::ALARM_LOW_BATTERY),
        "ULK" => position.add_alarm(Position::ALARM_REMOVING),
        _ => {}
    }
    Ok(())
}

fleet_core::protocol_test!("r16h", |pipeline, class, _args| match class {
    "R16hProtocolDecoder" => {
        pipeline.decoder(R16hDecoder);
    }
    other => panic!("{other}"),
});
