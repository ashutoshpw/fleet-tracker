// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2013 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("megastek").tcp(|pipeline, _config| {
        pipeline.frame(MegastekFrameDecoder).string_encoder().string_decoder().decoder(MegastekDecoder);
    })
}

struct MegastekFrameDecoder;

impl FrameDecoder for MegastekFrameDecoder {
    fn decode(&mut self, _ctx: &mut Context, buf: &mut ByteBuf) -> Result<Option<ByteBuf>> {
        if buf.readable_bytes() < 10 {
            return Ok(None);
        }

        if buf.as_slice().first().is_some_and(u8::is_ascii_digit) {
            let length = java::parse_int(&buf.get_string(buf.reader_index(), 4)?)?.wrapping_add(4);
            if buf.readable_bytes() >= length {
                return buf.read_slice(length).map(Some);
            }
        } else {
            while buf.as_slice().first().is_some_and(|b| matches!(b, b'\r' | b'\n')) {
                buf.skip_bytes(1)?;
            }
            let (start, end) = (buf.reader_index(), buf.writer_index());
            let mut delimiter = buf.index_of_bytes(b"\r\n", start, end);
            if delimiter == -1 {
                delimiter = buf.index_of(start, end, b'!');
            }
            if delimiter == -1 {
                delimiter = buf.index_of(start, end, b'\n');
            }
            if delimiter != -1 {
                let result = buf.read_slice(delimiter - start)?;
                buf.skip_bytes(1)?;
                return Ok(Some(result));
            }
        }

        Ok(None)
    }
}

static PATTERN_GPRMC: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("$GPRMC,")
        .number("(dd)(dd)(dd).(ddd),") // time (hhmmss.sss)
        .expression("([AV]),") // validity
        .number("(d+)(dd.d+),([NS]),") // latitude
        .number("(d+)(dd.d+),([EW]),") // longitude
        .number("(d+.d+)?,") // speed
        .number("(d+.d+)?,") // course
        .number("(dd)(dd)(dd)") // date (ddmmyy)
        .any() // checksum
        .compile()
});

static PATTERN_SIMPLE: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .expression("[FL],") // flag
        .expression("([^,]*),") // alarm
        .number("imei:(d+),") // imei
        .number("(d+/?d*)?,") // satellites
        .number("(d+.d+)?,") // altitude
        .number("Battery=(d+)%,,?") // battery
        .number("(d)?,") // charger
        .number("(d+)?,") // mcc
        .number("(d+)?,") // mnc
        .number("(xxxx),") // lac
        .number("(xxxx);") // cid
        .any() // checksum
        .compile()
});

static PATTERN_ALTERNATIVE: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .number("(d+),") // mcc
        .number("(d+),") // mnc
        .number("(xxxx),") // lac
        .number("(xxxx),") // cid
        .number("(d+),") // gsm signal
        .number("(d+),") // battery
        .number("(d+),") // flags
        .number("(d+),") // inputs
        .number("(?:(d+),)?") // outputs
        .number("(d.?d*),") // adc 1
        .group_begin()
        .number("(d.dd),") // adc 2
        .number("(d.dd),") // adc 3
        .group_end_with("?")
        .expression("([^;]+);") // alarm
        .any() // checksum
        .compile()
});

static PATTERN_NEW: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .number("dddd")
        .optional()
        .text("$MGV")
        .number("ddd,")
        .number("(d+),") // imei
        .expression("[^,]*,") // name
        .expression("([RS]),")
        .number("(dd)(dd)(dd),") // date (ddmmyy)
        .number("(dd)(dd)(dd),") // time (hhmmss)
        .expression("([AV]),") // validity
        .number("(d+)(dd.d+),([NS]),") // latitude
        .number("(d+)(dd.d+),([EW]),") // longitude
        .number("dd,")
        .number("(dd),") // satellites
        .number("dd,")
        .number("(d+.d+)?,") // hdop
        .number("(d+.d+)?,") // speed
        .number("(d+.d+)?,") // course
        .number("(-?d+.d+)?,") // altitude
        .number("(d+.d+)?,") // odometer
        .number("(d+)?,") // mcc
        .number("(d+)?,") // mnc
        .number("(x+)?,") // lac
        .number("(x+)?,") // cid
        .number("(d+)?,") // gsm
        .group_begin()
        .number("(ddd),")
        .optional() // heart rate
        .expression("(?:([01]{4})|static|motion)?,") // input
        .number("([01]{4})?,") // output
        .number("(d+)?,") // adc1
        .number("(d+)?,") // adc2
        .number("(d+)?,") // adc3
        .or()
        .number("(d+),") // input
        .number("(d+),") // output
        .number("(d+),") // adc1
        .number("(d+),") // adc2
        .number("(d+),") // adc3
        .group_end()
        .group_begin()
        .number("(-?d+.?d*)") // temperature 1
        .or()
        .text(" ")
        .group_end_with("?")
        .text(",")
        .group_begin()
        .number("(-?d+.?d*)") // temperature 2
        .or()
        .text(" ")
        .group_end_with("?")
        .text(",")
        .group_begin()
        .number("(d+)?,") // rfid
        .group_begin()
        .number("([01])(d)?")
        .optional() // charge and belt status
        .expression("[^,]*,")
        .group_end_with("?")
        .number("(d+)?,") // battery
        .expression("([^,]*)[,;]") // alert
        .expression("([^,]*)[,;]")
        .optional() // wifi
        .group_end_with("?")
        .any()
        .compile()
});

struct MegastekDecoder;

/// Java `text.indexOf(c, from)`, counted in characters like `java::substring`.
fn index_of(text: &str, c: char, from: i32) -> i32 {
    let found = text.chars().enumerate().skip(from.max(0) as usize).find(|(_, other)| *other == c);
    found.map_or(-1, |(index, _)| index as i32)
}

fn parse_location(location: &str, position: &mut Position) -> Result<bool> {
    let mut parser = Parser::new(&PATTERN_GPRMC, location);
    if !parser.matches() {
        return Ok(false);
    }

    let date_builder = DateBuilder::new().set_time_millis(
        parser.next_int_or(0)?,
        parser.next_int_or(0)?,
        parser.next_int_or(0)?,
        parser.next_int_or(0)?,
    );

    position.set_valid(parser.next_str()? == "A");
    position.set_latitude(parser.next_coordinate()?)?;
    position.set_longitude(parser.next_coordinate()?)?;
    position.set_speed(parser.next_double_or(0.0)?);
    position.set_course(parser.next_double_or(0.0)?);

    let date_builder =
        date_builder.set_date_reverse(parser.next_int_or(0)?, parser.next_int_or(0)?, parser.next_int_or(0)?);
    position.set_time(date_builder.get_date());

    Ok(true)
}

fn decode_old(ctx: &mut Context, sentence: &str) -> Decoded {
    // Detect type
    let simple = java::char_at(sentence, 3)? == ',' || java::char_at(sentence, 6)? == ',';

    // Split message
    let id;
    let location;
    let status;
    if simple {
        let mut begin = index_of(sentence, ',', 0) + 1;
        let mut end = index_of(sentence, ',', begin);
        id = java::substring(sentence, begin, end)?;

        begin = end + 1;
        end = match index_of(sentence, '*', begin) {
            -1 => java::len(sentence),
            index => index + 3,
        };
        location = java::substring(sentence, begin, end)?;

        begin = end + 1;
        if begin > java::len(sentence) {
            begin = end;
        }
        status = java::substring_from(sentence, begin)?;
    } else {
        let mut begin = 3;
        let mut end = begin + 16;
        id = java::substring(sentence, begin, end)?.trim_matches(|c: char| c <= ' ');

        begin = end + 2;
        end = index_of(sentence, '*', begin) + 3;
        location = java::substring(sentence, begin, end)?;

        begin = end + 1;
        status = java::substring_from(sentence, begin)?;
    }

    let mut position = Position::new(ctx.protocol());
    if !parse_location(location, &mut position)? {
        return Ok(None);
    }

    if simple {
        let mut parser = Parser::new(&PATTERN_SIMPLE, status);
        if parser.matches() {
            position.add_alarm(decode_alarm(parser.next_str()?));

            let Some(session) = ctx.device_session(&[parser.next_str()?, id])? else { return Ok(None) };
            position.set_device_id(session.device_id);

            let satellites = parser.next_str()?;
            if satellites.contains('/') {
                let parts = java::split(satellites, "/");
                position.set(Position::KEY_SATELLITES, java::parse_int(java::at(&parts, 0)?)?);
                position.set(Position::KEY_SATELLITES_VISIBLE, java::parse_int(java::at(&parts, 1)?)?);
            } else {
                position.set(Position::KEY_SATELLITES, java::parse_int(satellites)?);
            }

            position.set_altitude(parser.next_double_or(0.0)?);

            position.set(Position::KEY_BATTERY_LEVEL, parser.next_double_or(0.0)?);

            if let Some(charger) = parser.next() {
                position.set(Position::KEY_CHARGE, java::parse_int(charger)? == 1);
            }

            if parser.has_next_n(4) {
                position.set_network(Network::from(CellTower::new(
                    parser.next_int_or(0)?,
                    parser.next_int_or(0)?,
                    parser.next_hex_int_or(0)?,
                    parser.next_hex_int_or(0)? as i64,
                )));
            }
        } else {
            let Some(session) = ctx.device_session(&[id])? else { return Ok(None) };
            position.set_device_id(session.device_id);
        }
    } else {
        // Traccar returns the position without a device if the status doesn't match.
        let mut parser = Parser::new(&PATTERN_ALTERNATIVE, status);
        if parser.matches() {
            let Some(session) = ctx.device_session(&[id])? else { return Ok(None) };
            position.set_device_id(session.device_id);

            position.set_network(Network::from(CellTower::with_signal(
                parser.next_int_or(0)?,
                parser.next_int_or(0)?,
                parser.next_hex_int_or(0)?,
                parser.next_hex_int_or(0)? as i64,
                parser.next_int_or(0)?,
            )));

            position.set(Position::KEY_BATTERY_LEVEL, parser.next_double()?);

            position.set(Position::KEY_FLAGS, parser.next());
            position.set(Position::KEY_INPUT, parser.next());
            position.set(Position::KEY_OUTPUT, parser.next());
            for i in 1..=3 {
                position.set(format!("{}{i}", Position::PREFIX_ADC), parser.next());
            }
            position.add_alarm(decode_alarm(parser.next_str()?));
        }
    }

    Ok(Some(vec![position]))
}

/// Adds a colon after every two characters and drops the last character, as Traccar does.
fn format_mac(value: &str) -> Result<String> {
    let mut mac = String::new();
    let characters: Vec<char> = value.chars().collect();
    for pair in characters.chunks(2) {
        mac.extend(pair);
        if pair.len() == 2 {
            mac.push(':');
        }
    }
    mac.pop().context("empty MAC address")?;
    Ok(mac)
}

fn decode_new(ctx: &mut Context, sentence: &str) -> Decoded {
    let mut parser = Parser::new(&PATTERN_NEW, sentence);
    if !parser.matches() {
        return Ok(None);
    }

    let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };
    let mut position = ctx.new_position(&session);

    if parser.next_str()? == "S" {
        position.set(Position::KEY_ARCHIVE, true);
    }

    position.set_time(parser.next_date_time_as(DateTimeFormat::DmyHms)?);

    position.set_valid(parser.next_str()? == "A");
    position.set_latitude(parser.next_coordinate()?)?;
    position.set_longitude(parser.next_coordinate()?)?;

    position.set(Position::KEY_SATELLITES, parser.next_int_or(0)?);
    position.set(Position::KEY_HDOP, parser.next_double_or(0.0)?);

    position.set_speed(parser.next_double_or(0.0)?);
    position.set_course(parser.next_double_or(0.0)?);
    position.set_altitude(parser.next_double_or(0.0)?);

    if parser.has_next() {
        position.set(Position::KEY_ODOMETER, parser.next_double_or(0.0)? * 1000.0);
    }

    let mut network = Network::new();
    if parser.has_next_n(5) {
        network.add_cell_tower(CellTower::with_signal(
            parser.next_int_or(0)?,
            parser.next_int_or(0)?,
            parser.next_hex_int_or(0)?,
            parser.next_hex_int_or(0)? as i64,
            parser.next_int_or(0)?,
        ));
    }

    if parser.has_next_n(6) {
        position.set(Position::KEY_HEART_RATE, parser.next_int()?);
        position.set(Position::KEY_INPUT, parser.next_bin_int_or(0)?);
        position.set(Position::KEY_OUTPUT, parser.next_bin_int_or(0)?);
        for i in 1..=3 {
            position.set(format!("{}{i}", Position::PREFIX_ADC), parser.next_int_or(0)?);
        }
    }

    if parser.has_next_n(5) {
        position.set(Position::KEY_HEART_RATE, parser.next_int()?);
        position.set(Position::KEY_STEPS, parser.next_int()?);
        position.set("activityTime", parser.next_int()?);
        position.set("lightSleepTime", parser.next_int()?);
        position.set("deepSleepTime", parser.next_int()?);
    }

    for i in 1..=2 {
        position.set(format!("{}{i}", Position::PREFIX_TEMP), parser.next_double()?);
    }

    position.set(Position::KEY_DRIVER_UNIQUE_ID, parser.next());

    if let Some(charge) = parser.next_int()? {
        position.set(Position::KEY_CHARGE, charge > 0);
    }
    position.set("belt", parser.next_int()?);

    position.set(Position::KEY_BATTERY_LEVEL, parser.next_int()?);

    if parser.has_next() {
        position.add_alarm(decode_alarm(parser.next_str()?));
    }

    if parser.has_next() {
        for point in java::split(parser.next_str()?, "|") {
            let wifi = java::split(point, ":");
            let mac = format_mac(java::at(&wifi, 0)?)?;
            network.add_wifi_access_point(WifiAccessPoint::new(mac, java::parse_int(java::at(&wifi, 1)?)?));
        }
    }

    if network.cell_towers.is_some() || network.wifi_access_points.is_some() {
        position.set_network(network);
    }

    Ok(Some(vec![position]))
}

fn decode_alarm(value: &str) -> Option<&'static str> {
    let value = value.to_lowercase();
    if value.starts_with("geo") {
        if value.ends_with("in") {
            return Some(Position::ALARM_GEOFENCE_ENTER);
        } else if value.ends_with("out") {
            return Some(Position::ALARM_GEOFENCE_EXIT);
        }
    }
    match value.as_str() {
        "pw on" | "poweron" => Some(Position::ALARM_POWER_ON),
        "poweroff" => Some(Position::ALARM_POWER_OFF),
        "sos" | "help" => Some(Position::ALARM_SOS),
        "over speed" | "overspeed" => Some(Position::ALARM_OVERSPEED),
        "lowspeed" => Some(Position::ALARM_LOW_SPEED),
        "low battery" | "lowbattery" => Some(Position::ALARM_LOW_BATTERY),
        "low extern voltage" => Some(Position::ALARM_LOW_POWER),
        "gps cut" => Some(Position::ALARM_GPS_ANTENNA_CUT),
        "vib" => Some(Position::ALARM_VIBRATION),
        "move in" => Some(Position::ALARM_GEOFENCE_ENTER),
        "move out" => Some(Position::ALARM_GEOFENCE_EXIT),
        "corner" => Some(Position::ALARM_CORNERING),
        "fatigue" => Some(Position::ALARM_FATIGUE_DRIVING),
        "psd" => Some(Position::ALARM_POWER_CUT),
        "psr" => Some(Position::ALARM_POWER_RESTORED),
        "hit" => Some(Position::ALARM_VIBRATION),
        "belt on" | "belton" => Some(Position::ALARM_LOCK),
        "belt off" | "beltoff" => Some(Position::ALARM_UNLOCK),
        "error" => Some(Position::ALARM_FAULT),
        _ => None,
    }
}

impl ProtocolDecoder for MegastekDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let sentence = message.into_text()?;
        if sentence.contains("$MG") { decode_new(ctx, &sentence) } else { decode_old(ctx, &sentence) }
    }
}

fleet_core::protocol_test!("megastek", |pipeline, class, _args| match class {
    "MegastekFrameDecoder" => {
        pipeline.frame(MegastekFrameDecoder);
    }
    "MegastekProtocolDecoder" => {
        pipeline.decoder(MegastekDecoder);
    }
    other => panic!("{other}"),
});
