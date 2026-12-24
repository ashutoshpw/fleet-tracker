// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2015 - 2025 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("trv").tcp(|pipeline, _config| {
        pipeline
            .frame(CharacterDelimiterFrameDecoder::new(MAX_FRAME_LENGTH, &["#"]))
            .string_encoder()
            .string_decoder()
            .decoder(TrvDecoder);
    })
}

static DATE_FORMAT: LazyLock<DateFormat> = LazyLock::new(|| DateFormat::new("yyyyMMddHHmmss").with_zone(TimeZone::UTC));

const IGNORE_RESPONSE: [&str; 11] =
    ["AP12", "AP14", "AP33", "AP34", "AP40", "AP76", "AP77", "AP84", "AP85", "AP86", "AP87"];

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .expression("[A-Z]{2,3}")
        .expression("[A-Z]P")
        .number("dd")
        .number("(dd)(dd)(dd)") // date (yymmdd)
        .expression("([AV])") // validity
        .number("(dd)(dd.d+)") // latitude
        .expression("([NS])")
        .number("(ddd)(dd.d+)") // longitude
        .expression("([EW])")
        .number("(ddd.d)") // speed
        .number("(dd)(dd)(dd)") // time (hhmmss)
        .number("([d.]{6})") // course
        .number("(ddd)") // gsm
        .number("(ddd)") // satellites
        .number("(ddd)") // battery
        .number("(d)") // acc
        .number("(dd)") // arm status
        .number("(dd)") // working mode
        .number("(?:d{3,5})?,")
        .number("(d+),") // mcc
        .number("(d+),") // mnc
        .number("(d+),") // lac
        .number("(d+)") // cell
        .number(",(dd)")
        .optional() // alarm
        .group_begin()
        .text(",")
        .expression("(")
        .group_begin()
        .expression("[^\\|]+") // name
        .number("|xx-xx-xx-xx-xx-xx") // mac
        .number("|d+&?") // signal
        .group_end_with("+")
        .expression(")")
        .group_end_with("?")
        .any()
        .compile()
});

static PATTERN_CP01: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .expression("[A-Z]{2,3}")
        .text("CP01,")
        .number("(ddd)") // gsm
        .number("(ddd)") // gps
        .number("(ddd)") // battery
        .number("(d)") // acc
        .number("(dd)") // arm status
        .number("(dd)") // working mode
        .group_begin()
        .number("(ddd)") // interval
        .number("d") // vibration alarm
        .number("ddd") // vibration sensitivity
        .number("d") // automatic arm
        .number("dddd") // automatic arm time
        .number("(d)") // blocked
        .number("(d)") // power status
        .number("(d)") // movement status
        .group_end_with("?")
        .any()
        .compile()
});

static PATTERN_AP02: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .expression("[A-Z]{2,3}")
        .text("AP02,")
        .expression("[^,]+,") // language
        .number("[01],") // reply
        .number("d+,") // cell count
        .number("(d+),") // mcc
        .number("(d+),") // mnc
        .expression("(")
        .group_begin()
        .number("d+|") // lac
        .number("d+|") // cid
        .number("d+,") // rssi
        .group_end_with("+")
        .expression(")")
        .number("d+,") // wifi count
        .expression("(.*)") // wifi
        .compile()
});

static PATTERN_AP03: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .expression("[A-Z]{2,3}")
        .text("AP03,")
        .number("(ddd)") // rssi
        .number("(ddd)") // satellites
        .number("(ddd)") // battery level
        .number("d") // space
        .number("xx") // fortification state
        .number("dd,") // working mode
        .number("(d+),") // steps
        .number("d+") // rolls frequency
        .compile()
});

fn next_int(parser: &mut Parser) -> Result<i32> {
    parser.next_int()?.context("missing value")
}

fn decode_optional_value(parser: &mut Parser, active_value: i32) -> Result<Option<bool>> {
    let value = next_int(parser)?;
    Ok((value != 0).then_some(value == active_value))
}

fn decode_common(position: &mut Position, parser: &mut Parser) -> Result<()> {
    position.set(Position::KEY_RSSI, parser.next_int()?);
    position.set(Position::KEY_SATELLITES, parser.next_int()?);
    position.set(Position::KEY_BATTERY, parser.next_int()?);
    position.set(Position::KEY_IGNITION, decode_optional_value(parser, 1)?);
    position.set(Position::KEY_ARMED, decode_optional_value(parser, 1)?);

    let mode = next_int(parser)?;
    if mode != 0 {
        position.set("mode", mode);
    }
    Ok(())
}

fn decode_wifi(network: &mut Network, data: &str) -> Result<()> {
    for wifi in java::split(data, "&") {
        if !wifi.is_empty() {
            let values = java::split(wifi, "|");
            network.add_wifi_access_point(WifiAccessPoint::new(
                java::at(&values, 1)?.replace('-', ":"),
                java::parse_int(java::at(&values, 2)?)?,
            ));
        }
    }
    Ok(())
}

fn respond(ctx: &mut Context, id: &str, kind: &str, sentence: &str) -> Result<()> {
    let first = char::from_u32(java::char_at(kind, 0)? as u32 + 1).context("invalid message type")?;
    let response_header = format!("{id}{first}{}", java::substring_from(kind, 1)?);
    if kind == "AP00" && id == "IW" {
        ctx.write(format!("{response_header},{},0#", DATE_FORMAT.format(Date::now())));
    } else if kind == "AP14" && id != "IW" {
        ctx.write(format!("{response_header},0.000,0.000#"));
    } else if !IGNORE_RESPONSE.contains(&kind) {
        let content = java::substring_from(sentence, java::len(&response_header) + 1)?;
        if content.len() != 6 || !content.bytes().all(|b| b.is_ascii_digit()) {
            ctx.write(format!("{response_header}#"));
        }
    }
    Ok(())
}

struct TrvDecoder;

impl ProtocolDecoder for TrvDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let sentence = message.into_text()?;

        let id = java::substring(&sentence, 0, if sentence.starts_with("TRV") { 3 } else { 2 })?;
        let id_length = java::len(id);
        let kind = java::substring(&sentence, id_length, id_length + 4)?;

        if ctx.has_channel() {
            respond(ctx, id, kind, &sentence)?;
        }

        if kind == "AP00" {
            let imei = java::substring_from(java::at(&java::split(&sentence, ","), 0)?, id_length + 4)?;
            ctx.device_session(&[imei])?;
            return Ok(None);
        }

        let Some(session) = ctx.existing_session()? else { return Ok(None) };

        match kind {
            "CP01" => decode_status(ctx, &session, &sentence),
            "AP01" | "AP10" | "YP03" | "YP14" => decode_location(ctx, &session, &sentence),
            "AP02" => decode_network(ctx, &session, &sentence),
            "AP03" => decode_heartbeat(ctx, &session, &sentence),
            "AP49" | "APHT" | "APHP" | "AP50" => decode_health(ctx, &session, kind, &sentence),
            _ => Ok(None),
        }
    }
}

fn decode_status(ctx: &Context, session: &DeviceSession, sentence: &str) -> Decoded {
    let mut parser = Parser::new(&PATTERN_CP01, sentence);
    if !parser.matches() {
        return Ok(None);
    }

    let mut position = ctx.new_position(session);
    ctx.last_location(&mut position, None);

    decode_common(&mut position, &mut parser)?;

    // Traccar reads the interval as the first of these, so each value comes from the field before it
    if parser.has_next_n(3) {
        position.set(Position::KEY_BLOCKED, decode_optional_value(&mut parser, 2)?);
        position.set(Position::KEY_CHARGE, decode_optional_value(&mut parser, 1)?);
        position.set(Position::KEY_MOTION, decode_optional_value(&mut parser, 1)?);
    }

    Ok(Some(vec![position]))
}

fn decode_location(ctx: &Context, session: &DeviceSession, sentence: &str) -> Decoded {
    let mut parser = Parser::new(&PATTERN, sentence);
    if !parser.matches() {
        return Ok(None);
    }

    let mut position = ctx.new_position(session);

    let date = DateBuilder::new().set_date(next_int(&mut parser)?, next_int(&mut parser)?, next_int(&mut parser)?);

    position.set_valid(parser.next_str()? == "A");
    position.set_latitude(parser.next_coordinate()?)?;
    position.set_longitude(parser.next_coordinate()?)?;
    position.set_speed(units::knots_from_kph(parser.next_double()?.context("missing speed")?));

    let date = date.set_time(next_int(&mut parser)?, next_int(&mut parser)?, next_int(&mut parser)?);
    position.set_time(date.get_date());

    position.set_course(parser.next_double()?.context("missing course")?);

    decode_common(&mut position, &mut parser)?;

    let mut network = Network::new();

    network.add_cell_tower(CellTower::new(
        next_int(&mut parser)?,
        next_int(&mut parser)?,
        next_int(&mut parser)?,
        next_int(&mut parser)? as i64,
    ));

    if parser.has_next() {
        match next_int(&mut parser)? {
            1 => position.add_alarm(Position::ALARM_SOS),
            5 | 6 => position.add_alarm(Position::ALARM_FALL_DOWN),
            _ => {}
        }
    }

    if parser.has_next() {
        decode_wifi(&mut network, parser.next_str()?)?;
    }

    position.set_network(network);

    Ok(Some(vec![position]))
}

fn decode_network(ctx: &Context, session: &DeviceSession, sentence: &str) -> Decoded {
    let mut parser = Parser::new(&PATTERN_AP02, sentence);
    if !parser.matches() {
        return Ok(None);
    }

    let mut position = ctx.new_position(session);
    ctx.last_location(&mut position, None);

    let mcc = next_int(&mut parser)?;
    let mnc = next_int(&mut parser)?;

    let mut network = Network::new();

    for cell in java::split(parser.next_str()?, ",") {
        if !cell.is_empty() {
            let values = java::split(cell, "|");
            let number = |index| java::parse_int(java::at(&values, index)?);
            network.add_cell_tower(CellTower::with_signal(mcc, mnc, number(0)?, number(1)? as i64, number(2)?));
        }
    }

    decode_wifi(&mut network, parser.next_str()?)?;

    position.set_network(network);

    Ok(Some(vec![position]))
}

fn decode_heartbeat(ctx: &Context, session: &DeviceSession, sentence: &str) -> Decoded {
    let mut parser = Parser::new(&PATTERN_AP03, sentence);
    if !parser.matches() {
        return Ok(None);
    }

    let mut position = ctx.new_position(session);
    ctx.last_location(&mut position, None);

    position.set(Position::KEY_RSSI, parser.next_int()?);
    position.set(Position::KEY_SATELLITES, parser.next_int()?);
    position.set(Position::KEY_BATTERY_LEVEL, parser.next_int()?);
    position.set(Position::KEY_STEPS, parser.next_int()?);

    Ok(Some(vec![position]))
}

fn decode_health(ctx: &Context, session: &DeviceSession, kind: &str, sentence: &str) -> Decoded {
    let mut position = ctx.new_position(session);
    ctx.last_location(&mut position, None);

    let values = java::split(sentence, ",");
    let int = |index| java::parse_int(java::at(&values, index)?);
    let double = |index| java::parse_double(java::at(&values, index)?);

    if kind == "AP50" {
        position.set("temperature", double(1)?);
        position.set(Position::KEY_BATTERY_LEVEL, int(2)?);
    } else {
        position.set(Position::KEY_HEART_RATE, int(1)?);
        if kind != "AP49" {
            position.set("pressureSystolic", int(2)?);
            position.set("pressureDiastolic", int(3)?);
        }
        if kind == "APHP" {
            position.set("spo2", int(4)?);
            position.set("bloodSugar", double(5)?);
            position.set("temperature", double(6)?);
        }
    }

    Ok(Some(vec![position]))
}

fleet_core::protocol_test!("trv", |pipeline, class, _args| match class {
    "TrvProtocolDecoder" => {
        pipeline.decoder(TrvDecoder);
    }
    other => panic!("{other}"),
});
