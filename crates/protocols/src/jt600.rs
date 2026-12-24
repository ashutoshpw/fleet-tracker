// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2012 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("jt600")
        .data_commands(&[
            Command::TYPE_ENGINE_RESUME,
            Command::TYPE_ENGINE_STOP,
            Command::TYPE_SET_TIMEZONE,
            Command::TYPE_REBOOT_DEVICE,
        ])
        .tcp(|pipeline, _config| {
            pipeline.frame(Jt600FrameDecoder).string_encoder().encoder(Jt600Encoder).decoder(Jt600Decoder);
        })
}

struct Jt600FrameDecoder;

impl FrameDecoder for Jt600FrameDecoder {
    fn decode(&mut self, _ctx: &mut Context, buf: &mut ByteBuf) -> Result<Option<ByteBuf>> {
        if buf.readable_bytes() < 10 {
            return Ok(None);
        }

        match buf.get_unsigned_byte(buf.reader_index())? as u8 {
            b'$' => {
                let offset = if is_long_format(buf)? { 8 } else { 7 };
                let length = buf.get_unsigned_short(buf.reader_index() + offset)? + 10;
                if length <= buf.readable_bytes() {
                    return buf.read_slice(length).map(Some);
                }
            }
            b'(' => {
                let end_index = buf.index_of(buf.reader_index(), buf.writer_index(), b')');
                if end_index >= 0 {
                    return unescape(buf, end_index).map(Some);
                }
            }
            _ => bail!("unknown message"),
        }

        Ok(None)
    }
}

fn unescape(buf: &mut ByteBuf, end_index: i32) -> Result<ByteBuf> {
    let mut result = ByteBuf::new();
    while buf.reader_index() <= end_index {
        let b = buf.read_unsigned_byte()?;
        if b != 0x3d {
            result.write_byte(b);
            continue;
        }
        match buf.read_unsigned_byte()? {
            0x15 => result.write_byte(0x28),
            0x14 => result.write_byte(0x29),
            0x11 => result.write_byte(0x2c),
            0x00 => result.write_byte(0x3d),
            _ => &mut result,
        };
    }
    Ok(result)
}

fn is_long_format(buf: &ByteBuf) -> Result<bool> {
    Ok(buf.get_unsigned_byte(buf.reader_index() + 8)? == 0)
}

fn convert_coordinate(raw: i32) -> f64 {
    let degrees = raw / 1000000;
    let minutes = (raw % 1000000) as f64 / 10000.0;
    degrees as f64 + minutes / 60.0
}

/// Java `CellTower.fromCidLac`: country and network come from the configuration.
pub(crate) fn cell_tower(config: &Config, cid: i64, lac: i32) -> CellTower {
    CellTower::new(config.get_i32(&keys::GEOLOCATION_MCC), config.get_i32(&keys::GEOLOCATION_MNC), lac, cid)
}

pub(crate) fn decode_binary_location(buf: &mut ByteBuf, position: &mut Position, protocol_version: i32) -> Result<()> {
    let builder = DateBuilder::new()
        .set_day(bcd::read_integer(buf, 2)?)
        .set_month(bcd::read_integer(buf, 2)?)
        .set_year(bcd::read_integer(buf, 2)?)
        .set_hour(bcd::read_integer(buf, 2)?)
        .set_minute(bcd::read_integer(buf, 2)?)
        .set_second(bcd::read_integer(buf, 2)?);
    position.set_time(builder.get_date());

    let latitude = convert_coordinate(bcd::read_integer(buf, 8)?);
    let longitude = convert_coordinate(bcd::read_integer(buf, 9)?);

    // The last digit of the longitude shares its byte with the flags.
    let flags = buf.read_byte()?;
    position.set_valid(bits::check(flags, 0));
    position.set_latitude(if bits::check(flags, 1) { latitude } else { -latitude })?;
    position.set_longitude(if bits::check(flags, 2) { longitude } else { -longitude })?;

    let speed = if protocol_version == 0x19 { buf.read_unsigned_byte()? } else { bcd::read_integer(buf, 2)? };
    position.set_speed(speed as f64);
    position.set_course(buf.read_unsigned_byte()? as f64 * 2.0);
    Ok(())
}

fn decode_status(position: &mut Position, buf: &mut ByteBuf) -> Result<()> {
    let value = buf.read_unsigned_byte()?;

    position.set(Position::KEY_IGNITION, bits::check(value, 0));
    position.set(Position::KEY_DOOR, bits::check(value, 6));

    let value = buf.read_unsigned_byte()?;

    position.set(Position::KEY_CHARGE, bits::check(value, 0));
    position.set(Position::KEY_BLOCKED, bits::check(value, 1));

    if bits::check(value, 2) {
        position.add_alarm(Position::ALARM_SOS);
    }
    if bits::check(value, 3) || bits::check(value, 4) {
        position.add_alarm(Position::ALARM_GPS_ANTENNA_CUT);
    }
    if bits::check(value, 4) {
        position.add_alarm(Position::ALARM_OVERSPEED);
    }

    let value = buf.read_unsigned_byte()?;

    if bits::check(value, 2) {
        position.add_alarm(Position::ALARM_FATIGUE_DRIVING);
    }
    if bits::check(value, 3) {
        position.add_alarm(Position::ALARM_TOW);
    }

    buf.read_unsigned_byte()?; // reserved
    Ok(())
}

struct Jt600Decoder;

impl ProtocolDecoder for Jt600Decoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let buf = message.into_binary()?;
        match buf.get_unsigned_byte(0)? as u8 {
            b'$' => decode_binary(ctx, buf),
            b'(' if buf.index_of_bytes(b"WLNET,5,", buf.reader_index(), buf.writer_index()) > 0 => {
                decode_peripherals(ctx, buf)
            }
            b'(' => decode_text(ctx, &text::decode_latin1(buf.as_slice())),
            _ => Ok(None),
        }
    }
}

fn acknowledge(ctx: &mut Context, index: i32) {
    ctx.write(format!("(P69,0,{index})"));
}

fn decode_binary(ctx: &mut Context, mut buf: ByteBuf) -> Decoded {
    let mut positions = Vec::new();

    let long_format = is_long_format(&buf)?;

    buf.read_byte()?; // header

    let raw_id = buf.read_hex(5)?;
    let Some(session) = ctx.device_session(&[text::strip_leading('0', &raw_id)])? else { return Ok(None) };

    let protocol_version = if long_format { buf.read_unsigned_byte()? } else { 0 };

    let version = bits::from(buf.read_unsigned_byte()?, 4);
    buf.read_unsigned_short()?; // length

    let mut response_required = false;

    while buf.readable_bytes() >= 17 {
        let mut position = ctx.new_position(&session);

        decode_binary_location(&mut buf, &mut position, protocol_version)?;

        if long_format {
            response_required |= decode_long(ctx.config(), &mut position, &mut buf, protocol_version)?;
        } else {
            decode_short(ctx.config(), &mut position, &mut buf, version)?;
        }

        positions.push(position);
    }

    let index = buf.read_unsigned_byte()?;

    if response_required {
        if protocol_version < 0x19 {
            ctx.write("(P35)");
        } else {
            acknowledge(ctx, index);
        }
    }

    Ok(Some(positions))
}

/// Returns whether the device waits for a reply.
fn decode_long(config: &Config, position: &mut Position, buf: &mut ByteBuf, protocol_version: i32) -> Result<bool> {
    let mut response_required = false;

    position.set(Position::KEY_ODOMETER, buf.read_unsigned_int()? * 1000);
    position.set(Position::KEY_SATELLITES, buf.read_unsigned_byte()?);

    buf.read_unsigned_int()?; // vehicle id combined

    let status = buf.read_unsigned_short()?;
    position.add_alarm(bits::check(status, 1).then_some(Position::ALARM_GEOFENCE_ENTER));
    position.add_alarm(bits::check(status, 2).then_some(Position::ALARM_GEOFENCE_EXIT));
    if protocol_version != 0x19 && bits::check(status, 3) {
        position.add_alarm(Position::ALARM_POWER_CUT);
    }
    position.add_alarm(bits::check(status, 4).then_some(Position::ALARM_VIBRATION));
    if bits::check(status, 5) {
        response_required = true;
    }
    position.set(Position::KEY_BLOCKED, bits::check(status, 7));
    position.add_alarm(bits::check(status, 8 + 3).then_some(Position::ALARM_LOW_BATTERY));
    position.add_alarm(bits::check(status, 8 + 6).then_some(Position::ALARM_FAULT));
    position.set(Position::KEY_STATUS, status);

    let mut tampering = false;
    if protocol_version == 0x19 {
        response_required = true;
        position.set("lockRope", bits::check(status, 6));
        position.set(Position::KEY_LOCK, bits::check(status, 7));
        position.set("coverClosed", bits::check(status, 13));
        tampering = bits::check(status, 3) || bits::check(status, 12);
    }

    let battery = buf.read_unsigned_byte()?;
    if battery == 0xff {
        position.set(Position::KEY_CHARGE, true);
    } else {
        position.set(Position::KEY_BATTERY_LEVEL, battery);
    }

    let cid_low = buf.read_unsigned_short()? as i64;
    let mut tower = cell_tower(config, cid_low, buf.read_unsigned_short()?);
    tower.set_signal_strength(buf.read_unsigned_byte()?);

    if protocol_version == 0x19 && buf.readable_bytes() >= 18 {
        position.set("geofence", buf.read_unsigned_byte()?);
        position.set("wakeup", bits::to(buf.read_unsigned_byte()?, 4));

        let mut mnc_high = buf.read_unsigned_byte()?;
        if mnc_high == 0x0f {
            mnc_high = 0; // reserved in older firmware
        }

        let extended_status = buf.read_unsigned_byte()?;
        position.set("extendedStatus", extended_status);
        if bits::check(extended_status, 0) {
            position.set(Position::KEY_CHARGE, true);
        }
        position.set("upperCoverClosed", bits::check(extended_status, 3));
        position.set("lowerCoverClosed", bits::check(extended_status, 5));
        tampering |= bits::check(extended_status, 2) || bits::check(extended_status, 4);

        buf.skip_bytes(8)?; // imei

        let cid_high = buf.read_unsigned_short()? as i64;
        tower.cell_id = Some(cid_high << 16 | cid_low);
        tower.mobile_country_code = Some(buf.read_unsigned_short()?);
        let mnc_low = buf.read_unsigned_byte()?;
        tower.mobile_network_code = Some(mnc_high << 8 | mnc_low);

        buf.skip_bytes(buf.readable_bytes() - 1)?;
    } else if protocol_version == 0x17 || protocol_version == 0x19 {
        buf.read_unsigned_byte()?; // geofence id
        buf.skip_bytes(3)?; // reserved
        buf.skip_bytes(buf.readable_bytes() - 1)?;
    }
    position.set_network(Network::from(tower));
    position.add_alarm(tampering.then_some(Position::ALARM_TAMPERING));

    Ok(response_required)
}

fn decode_short(config: &Config, position: &mut Position, buf: &mut ByteBuf, version: i32) -> Result<()> {
    match version {
        1 => {
            position.set(Position::KEY_SATELLITES, buf.read_unsigned_byte()?);
            position.set(Position::KEY_POWER, buf.read_unsigned_byte()?);

            buf.read_byte()?; // other flags and sensors

            position.set_altitude(buf.read_unsigned_short()? as f64);

            let cid = buf.read_unsigned_short()?;
            let lac = buf.read_unsigned_short()?;
            let rssi = buf.read_unsigned_byte()?;

            if cid != 0 && lac != 0 {
                let mut tower = cell_tower(config, cid as i64, lac);
                tower.set_signal_strength(rssi);
                position.set_network(Network::from(tower));
            } else {
                position.set(Position::KEY_RSSI, rssi);
            }
        }
        2 => {
            let fuel_high = buf.read_unsigned_byte()? << 8;

            decode_status(position, buf)?;
            position.set(Position::KEY_ODOMETER, buf.read_unsigned_int()? * 1000);

            position.set(Position::KEY_FUEL, fuel_high + buf.read_unsigned_byte()?);
        }
        3 => {
            let mut fields = BitBuffer::new(buf.read_slice(10)?);

            position.set("fuel1", fields.read_unsigned(12)?);
            position.set("fuel2", fields.read_unsigned(12)?);
            position.set("fuel3", fields.read_unsigned(12)?);
            position.set(Position::KEY_ODOMETER, fields.read_unsigned(20)? * 1000);

            let status = fields.read_unsigned(24)?;
            position.set(Position::KEY_IGNITION, bits::check(status, 0));
            position.set(Position::KEY_STATUS, status);
        }
        _ => {}
    }
    Ok(())
}

fn decode_peripherals(ctx: &mut Context, mut buf: ByteBuf) -> Decoded {
    let device_id = text::decode_latin1(buf.bytes(1, 10)?);
    let Some(session) = ctx.device_session(&[&device_id])? else { return Ok(None) };
    let mut position = ctx.new_position(&session);

    let mut start_index = 0;
    for _ in 0..6 {
        start_index = buf.index_of(start_index + 1, buf.writer_index(), b',');
    }
    buf.set_reader_index(start_index + 1)?;

    decode_binary_location(&mut buf, &mut position, 0)?;

    buf.skip_bytes(6)?; // sensor time
    buf.skip_bytes(5)?; // sensor id
    let index = buf.read_unsigned_byte()?;
    position.set("sensorBattery", buf.read_unsigned_short()? as f64 / 100.0);
    position.set("sensorBatteryLevel", buf.read_unsigned_byte()?);
    position.set("sensorRssi", -buf.read_unsigned_byte()?);

    let kind = buf.read_unsigned_byte()?;

    if kind == 1 {
        let temperature = buf.read_unsigned_short()?;
        if temperature != 0xffff {
            let value = temperature & 0xfff;
            let value = if temperature & 0xf000 > 0 { -value } else { value };
            position.set(format!("{}1", Position::PREFIX_TEMP), value as f64 / 10.0);
        }

        position.set(Position::KEY_HUMIDITY, buf.read_unsigned_byte()?);
        buf.read_unsigned_short()?; // data count
        buf.read_unsigned_byte()?; // status
    }

    acknowledge(ctx, index);

    Ok(Some(vec![position]))
}

static TIME_FORMAT: LazyLock<DateFormat> = LazyLock::new(|| DateFormat::new("ddMMyyHHmmss").with_zone(TimeZone::UTC));

/// Java matches this one without the flag that lets `.` cover line breaks.
static PATTERN_U01_HEADER: LazyLock<Pattern> =
    LazyLock::new(|| Pattern::new(r"\(\d+,U\d{2},[^\n\r\u0085\u2028\u2029]*"));

fn decode_text(ctx: &mut Context, sentence: &str) -> Decoded {
    if sentence.contains("W01") {
        return decode_w01(ctx, sentence);
    }
    if sentence.contains("P45") {
        return decode_p45(ctx, sentence);
    }
    if PATTERN_U01_HEADER.is_match(sentence) {
        return decode_u01(ctx, sentence);
    }

    let content = java::substring(sentence, 1, java::len(sentence) - 1)?;
    match java::split(content, ",")[..] {
        [_, "P22", "2"] => {
            let time = TIME_FORMAT.format(Date::now());
            ctx.write(format!("(P22,{time})"));
        }
        [_, "P52", "2", value] => ctx.write(format!("(P52,2,{value})")),
        _ => {}
    }
    Ok(None)
}

static PATTERN_W01: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("(")
        .number("(d+),") // id
        .text("W01,") // type
        .number("(ddd)(dd.dddd),") // longitude
        .expression("([EW]),")
        .number("(dd)(dd.dddd),") // latitude
        .expression("([NS]),")
        .expression("([AV]),") // validity
        .number("(dd)(dd)(dd),") // date (ddmmyy)
        .number("(dd)(dd)(dd),") // time (hhmmss)
        .number("(d+),") // speed
        .number("(d+),") // course
        .number("(d+),") // power
        .number("(d+),") // gps signal
        .number("(d+),") // gsm signal
        .number("(d+),") // alert type
        .any()
        .compile()
});

fn decode_w01(ctx: &mut Context, sentence: &str) -> Decoded {
    let mut parser = Parser::new(&PATTERN_W01, sentence);
    if !parser.matches() {
        return Ok(None);
    }

    let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };
    let mut position = ctx.new_position(&session);

    position.set_longitude(parser.next_coordinate()?)?;
    position.set_latitude(parser.next_coordinate()?)?;
    position.set_valid(parser.next() == Some("A"));

    position.set_time(parser.next_date_time_as(DateTimeFormat::DmyHms)?);

    position.set_speed(units::knots_from_kph(parser.next_double_or(0.0)?));
    position.set_course(parser.next_double_or(0.0)?);

    position.set(Position::KEY_POWER, parser.next_double_or(0.0)?);
    position.set(Position::KEY_GPS, parser.next_int_or(0)?);
    position.set(Position::KEY_RSSI, parser.next_int_or(0)?);
    position.set("alertType", parser.next_int_or(0)?);

    Ok(Some(vec![position]))
}

static PATTERN_U01: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("(")
        .number("(d+),") // id
        .number("(Udd),") // type
        .number("d+,")
        .optional() // alarm
        .number("(dd)(dd)(dd),") // date (ddmmyy)
        .number("(dd)(dd)(dd),") // time (hhmmss)
        .expression("([TF]),") // validity
        .number("(d+.d+),([NS]),") // latitude
        .number("(d+.d+),([EW]),") // longitude
        .number("(d+.?d*),") // speed
        .number("(d+),") // course
        .number("(d+),") // satellites
        .number("(d+)%,") // battery
        .expression("([01]+),") // status
        .number("(d+),") // cid
        .number("(d+),") // lac
        .number("(d+),") // gsm signal
        .number("(d+),") // odometer
        .number("(d+)") // serial number
        .number(",(xx)")
        .optional() // checksum
        .any()
        .compile()
});

fn decode_u01(ctx: &mut Context, sentence: &str) -> Decoded {
    let mut parser = Parser::new(&PATTERN_U01, sentence);
    if !parser.matches() {
        return Ok(None);
    }

    let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };

    let kind = parser.next_str()?;

    let mut position = ctx.new_position(&session);

    position.set_time(parser.next_date_time_as(DateTimeFormat::DmyHms)?);

    position.set_valid(parser.next() == Some("T"));
    position.set_latitude(parser.next_coordinate_as(CoordinateFormat::DegHem)?)?;
    position.set_longitude(parser.next_coordinate_as(CoordinateFormat::DegHem)?)?;

    position.set_speed(units::knots_from_mph(parser.next_double_or(0.0)?));
    position.set_course(parser.next_double_or(0.0)?);

    position.set(Position::KEY_SATELLITES, parser.next_int_or(0)?);
    position.set(Position::KEY_BATTERY_LEVEL, parser.next_int_or(0)?);
    position.set(Position::KEY_STATUS, parser.next_bin_int_or(0)?);

    let mut tower = cell_tower(ctx.config(), parser.next_int_or(0)? as i64, parser.next_int_or(0)?);
    tower.set_signal_strength(parser.next_int_or(0)?);
    position.set_network(Network::from(tower));

    position.set(Position::KEY_ODOMETER, parser.next_long_or(0)?.wrapping_mul(1000));
    position.set(Position::KEY_INDEX, parser.next_int_or(0)?);

    match kind {
        "U01" | "U02" | "U03" => ctx.write("(S39)"),
        "U06" => ctx.write("(S20)"),
        _ => {}
    }

    Ok(Some(vec![position]))
}

static PATTERN_P45: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("(")
        .number("(d+),") // id
        .text("P45,") // type
        .number("(dd)(dd)(dd),") // date (ddmmyy)
        .number("(dd)(dd)(dd),") // time (hhmmss)
        .number("(d+.d+),([NS]),") // latitude
        .number("(d+.d+),([EW]),") // longitude
        .expression("([AV]),") // validity
        .number("(d+),") // speed
        .number("(d+),") // course
        .number("(d+),") // event source
        .number("(d+),") // unlock verification
        .number("(d+),") // rfid
        .number("(d+),") // password verification
        .number("(d+),") // incorrect password count
        .number("(d+)") // index
        .any()
        .compile()
});

fn decode_p45(ctx: &mut Context, sentence: &str) -> Decoded {
    let mut parser = Parser::new(&PATTERN_P45, sentence);
    if !parser.matches() {
        return Ok(None);
    }

    let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };
    let mut position = ctx.new_position(&session);

    position.set_time(parser.next_date_time_as(DateTimeFormat::DmyHms)?);

    position.set_latitude(parser.next_coordinate_as(CoordinateFormat::DegHem)?)?;
    position.set_longitude(parser.next_coordinate_as(CoordinateFormat::DegHem)?)?;
    position.set_valid(parser.next() == Some("A"));

    position.set_speed(units::knots_from_kph(parser.next_double_or(0.0)?));
    position.set_course(parser.next_double_or(0.0)?);

    position.set("eventSource", parser.next_int()?);
    position.set("unlockVerification", parser.next_int()?);

    let rfid = parser.next_str()?;
    if rfid != "0000000000" {
        position.set(Position::KEY_DRIVER_UNIQUE_ID, rfid);
    }

    position.set("passwordVerification", parser.next_int()?);
    position.set("incorrectPasswords", parser.next_int()?);

    let index = parser.next_int_or(0)?;

    // Newer devices add more fields: 17 is the odometer, 18 the IMEI, 19 the geofence and 20 the cell.
    let content = java::substring(sentence, 1, java::len(sentence) - 1)?;
    let values: Vec<&str> = content.split(',').collect();
    let value = |index: usize| values.get(index).copied().filter(|value| !value.is_empty());
    if let Some(odometer) = value(17) {
        position.set(Position::KEY_ODOMETER, java::parse_long(odometer)?.wrapping_mul(1000));
    }
    if let Some(geofence) = value(19) {
        position.set("geofence", java::parse_int(geofence)?);
    }
    if let Some(cell) = value(20)
        && let [mcc, mnc, lac, cid] = java::split(cell, ":")[..]
    {
        position.set_network(Network::from(CellTower::new(
            java::parse_int(mcc)?,
            java::parse_int(mnc)?,
            java::parse_int(lac)?,
            java::parse_long(cid)?,
        )));
    }

    acknowledge(ctx, index);

    Ok(Some(vec![position]))
}

struct Jt600Encoder;

impl ProtocolEncoder for Jt600Encoder {
    fn encode(&mut self, _ctx: &mut Context, command: &mut Command) -> Result<Option<Message>> {
        Ok(match command.kind.as_str() {
            Command::TYPE_ENGINE_STOP => Some("(S07,0)".into()),
            Command::TYPE_ENGINE_RESUME => Some("(S07,1)".into()),
            Command::TYPE_SET_TIMEZONE => {
                let name = command.get_string(Command::KEY_TIMEZONE).context("command has no time zone")?;
                let offset = TimeZone::get(&name).raw_offset() / 60000;
                Some(format!("(S09,1,{offset})").into())
            }
            Command::TYPE_REBOOT_DEVICE => Some("(S17)".into()),
            _ => None,
        })
    }
}

fleet_core::protocol_test!("jt600", |pipeline, class, _args| match class {
    "Jt600FrameDecoder" => {
        pipeline.frame(Jt600FrameDecoder);
    }
    "Jt600ProtocolDecoder" => {
        pipeline.decoder(Jt600Decoder);
    }
    "Jt600ProtocolEncoder" => {
        pipeline.encoder(Jt600Encoder);
    }
    other => panic!("{other}"),
});
