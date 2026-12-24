// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2019 - 2022 Anton Tananaev (anton@traccar.org),
// 2020 Roeland Boeters (roeland@geodelta.com), Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    fn build(pipeline: &mut Pipeline, _config: &Config) {
        pipeline.string_encoder().string_decoder().decoder(MictrackDecoder);
    }
    Protocol::new("mictrack").tcp(build).udp(build)
}

static DATE_FORMAT: LazyLock<DateFormat> = LazyLock::new(|| DateFormat::new("yyMMddHHmmss").with_zone(TimeZone::UTC));

static PATTERN_LOW_ALTITUDE: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .number("(dd)(dd)(dd).d+,") // time (hhmmss.sss)
        .expression("([AV]),") // validity
        .number("(d+)(dd.d+),") // latitude
        .expression("([NS]),")
        .number("(d+)(dd.d+),") // longitude
        .expression("([EW]),")
        .number("(d+.?d*)?,") // speed
        .number("(d+.?d*)?,") // course
        .number("(-?d+.?d*)?,") // altitude
        .number("(dd)(dd)(dd)") // date (ddmmyy)
        .compile()
});

/// Java `matches("\\d{15} .+")`, where the dot stands for anything but a line break.
static PATTERN_RESULT: LazyLock<Pattern> = LazyLock::new(|| Pattern::new("\\d{15} [^\\n\\r\u{85}\u{2028}\u{2029}]+"));

struct MictrackDecoder;

fn decode_alarm(event: i32) -> Option<&'static str> {
    Some(match event {
        0 => Position::ALARM_POWER_ON,
        5 => Position::ALARM_SOS,
        8 => Position::ALARM_LOW_BATTERY,
        9 => Position::ALARM_GEOFENCE_ENTER,
        10 => Position::ALARM_GEOFENCE_EXIT,
        12 => Position::ALARM_POWER_OFF,
        _ => return None,
    })
}

/// Event and battery, which end every report.
fn decode_event(position: &mut Position, values: &[&str], index: i32) -> Result<()> {
    let event = java::parse_int(java::at(values, index)?)?;
    position.add_alarm(decode_alarm(event));
    position.set(Position::KEY_EVENT, event);
    position.set(Position::KEY_BATTERY, java::parse_int(java::at(values, index + 1)?)? as f64 / 1000.0);
    Ok(())
}

fn decode_location(position: &mut Position, data: &str) -> Result<()> {
    let values = java::split(data, "+");

    position.set(Position::KEY_SATELLITES, java::parse_int(java::at(&values, 0)?)?);

    position.set_valid(true);
    position.set_time(DATE_FORMAT.parse(java::at(&values, 1)?)?);
    position.set_latitude(java::parse_double(java::at(&values, 2)?)?)?;
    position.set_longitude(java::parse_double(java::at(&values, 3)?)?)?;
    position.set_speed(units::knots_from_kph(java::parse_double(java::at(&values, 4)?)?));
    position.set_course(java::parse_int(java::at(&values, 5)?)? as f64);

    decode_event(position, &values, 6)
}

fn decode_cell(network: &mut Network, data: &str) -> Result<()> {
    let values = java::split(data, ",");
    let length = if values.len().is_multiple_of(5) { 5 } else { 4 };
    for cell in values.chunks_exact(length) {
        let number = |index| java::parse_int(java::at(cell, index)?);
        let (mnc, cid, lac, mcc) = (number(0)?, number(1)?, number(2)?, number(3)?);
        network.add_cell_tower(CellTower::new(mcc, mnc, lac, cid as i64));
    }
    Ok(())
}

fn decode_wifi(network: &mut Network, data: &str, has_ssid: bool) -> Result<()> {
    let values = java::split(data, ",");
    let (step, offset) = if has_ssid { (3, 1) } else { (2, 0) };
    for point in values.chunks_exact(step) {
        let signal = java::parse_int(java::at(point, offset + 1)?)?;
        network.add_wifi_access_point(WifiAccessPoint::new(java::at(point, offset)?, signal));
    }
    Ok(())
}

fn decode_network(
    ctx: &Context,
    position: &mut Position,
    data: &str,
    has_wifi: bool,
    has_ssid: bool,
    has_cell: bool,
) -> Result<()> {
    let values = java::split(data, "+");

    ctx.last_location(position, DATE_FORMAT.parse(java::at(&values, 0)?)?);

    let mut index = 1;
    let mut network = Network::new();

    if has_wifi {
        decode_wifi(&mut network, java::at(&values, index)?, has_ssid)?;
        index += 1;
    }

    if has_cell {
        decode_cell(&mut network, java::at(&values, index)?)?;
        index += 1;
    }

    position.set_network(network);

    decode_event(position, &values, index)
}

fn decode_status(ctx: &Context, position: &mut Position, data: &str) -> Result<()> {
    let values = java::split(data, "+");

    position.set(Position::KEY_SATELLITES, java::parse_int(java::at(&values, 0)?)?);

    ctx.last_location(position, DATE_FORMAT.parse(java::at(&values, 1)?)?);

    decode_event(position, &values, 6) // after four fix values
}

impl ProtocolDecoder for MictrackDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let text = message.into_text()?;
        let sentence = text.trim_matches(|c: char| c <= ' ');

        if sentence.starts_with("MT") {
            decode_standard(ctx, sentence)
        } else if let Some((device_id, reports)) = sentence.split_once('$') {
            decode_low_altitude(ctx, device_id, reports)
        } else {
            decode_result(ctx, sentence)
        }
    }
}

fn decode_result(ctx: &mut Context, sentence: &str) -> Decoded {
    let (session, start) = if PATTERN_RESULT.is_match(sentence) {
        (ctx.device_session(&[java::substring(sentence, 0, 15)?])?, 16)
    } else {
        (ctx.existing_session()?, 0)
    };
    let Some(session) = session else { return Ok(None) };
    let mut position = ctx.new_position(&session);

    ctx.last_location(&mut position, None);

    position.set(Position::KEY_RESULT, java::substring(sentence, start, java::len(sentence) - 1)?);

    Ok(Some(vec![position]))
}

fn decode_standard(ctx: &mut Context, sentence: &str) -> Decoded {
    let fragments = java::split(sentence, ";");

    let Some(session) = ctx.device_session(&[java::at(&fragments, 2)?])? else { return Ok(None) };
    let mut position = ctx.new_position(&session);
    position.set(Position::KEY_TYPE, java::parse_int(java::at(&fragments, 1)?)?);

    let kind = java::at(&fragments, 3)?;
    let data = || java::at(&fragments, 4);
    match kind {
        "R0" => decode_location(&mut position, data()?)?,
        "R1" => decode_network(ctx, &mut position, data()?, true, false, false)?,
        "R2" | "R3" => decode_network(ctx, &mut position, data()?, false, false, true)?,
        "R12" | "R13" => decode_network(ctx, &mut position, data()?, true, false, true)?,
        "RH" => decode_status(ctx, &mut position, data()?)?,
        "Y1" => decode_network(ctx, &mut position, data()?, true, true, false)?,
        _ => return Ok(None),
    }

    Ok(Some(vec![position]))
}

fn decode_low_altitude(ctx: &mut Context, device_id: &str, reports: &str) -> Decoded {
    let Some(session) = ctx.device_session(&[device_id])? else { return Ok(None) };

    let mut positions = Vec::new();

    for message in reports.split('$') {
        let mut parser = Parser::new(&PATTERN_LOW_ALTITUDE, message);
        if !parser.matches() {
            continue;
        }

        let mut position = ctx.new_position(&session);

        let date_builder =
            DateBuilder::new().set_time(parser.next_int_or(0)?, parser.next_int_or(0)?, parser.next_int_or(0)?);

        position.set_valid(parser.next_str()? == "A");
        position.set_latitude(parser.next_coordinate()?)?;
        position.set_longitude(parser.next_coordinate()?)?;

        position.set_speed(parser.next_double_or(0.0)?);
        position.set_course(parser.next_double_or(0.0)?);
        position.set_altitude(parser.next_double_or(0.0)?);

        let date_builder =
            date_builder.set_date_reverse(parser.next_int_or(0)?, parser.next_int_or(0)?, parser.next_int_or(0)?);
        position.set_time(date_builder.get_date());

        positions.push(position);
    }

    Ok(Some(positions))
}

fleet_core::protocol_test!("mictrack", |pipeline, class, _args| match class {
    "MictrackProtocolDecoder" => {
        pipeline.decoder(MictrackDecoder);
    }
    other => panic!("{other}"),
});
