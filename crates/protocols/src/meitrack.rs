// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2012 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("meitrack")
        .data_commands(&[
            Command::TYPE_CUSTOM,
            Command::TYPE_POSITION_SINGLE,
            Command::TYPE_ENGINE_STOP,
            Command::TYPE_ENGINE_RESUME,
            Command::TYPE_ALARM_ARM,
            Command::TYPE_ALARM_DISARM,
            Command::TYPE_REQUEST_PHOTO,
            Command::TYPE_SEND_SMS,
        ])
        .tcp(|pipeline, _config| {
            pipeline.frame(MeitrackFrameDecoder).string_encoder().encoder(MeitrackEncoder).decoder(MeitrackDecoder);
        })
        .udp(|pipeline, _config| {
            pipeline.string_encoder().encoder(MeitrackEncoder).decoder(MeitrackDecoder);
        })
}

struct MeitrackFrameDecoder;

impl FrameDecoder for MeitrackFrameDecoder {
    fn decode(&mut self, _ctx: &mut Context, buf: &mut ByteBuf) -> Result<Option<ByteBuf>> {
        if buf.readable_bytes() < 10 {
            return Ok(None);
        }

        let start = buf.reader_index();
        let index = buf.index_of(start, buf.writer_index(), b',');
        if index != -1 {
            let length = java::parse_int(&buf.get_string(start + 3, index - start - 3)?)?;
            let length = (index - start).wrapping_add(length);
            if buf.readable_bytes() >= length {
                return buf.read_slice(length).map(Some);
            }
        }

        Ok(None)
    }

    fn max_frame_length(&self) -> i32 {
        MAX_FRAME_LENGTH_LARGE
    }
}

/// Appends the checksum and line ending that close a server message.
fn finish(text: String) -> String {
    let checksum = checksum::modulo256(ByteBuf::from(text.as_str()).as_slice());
    format!("{text}{checksum:02X}\r\n")
}

fn format_message(flag: char, imei: &str, content: &str) -> String {
    let length = 1 + java::len(imei) + 1 + java::len(content) + 5;
    finish(format!("@@{flag}{length:02},{imei},{content}*"))
}

struct MeitrackEncoder;

impl ProtocolEncoder for MeitrackEncoder {
    fn encode(&mut self, ctx: &mut Context, command: &mut Command) -> Result<Option<Message>> {
        let alternative = ctx.lookup_bool(&keys::PROTOCOL_ALTERNATIVE.with_prefix(ctx.protocol()), command.device_id);

        let content = match command.kind.as_str() {
            Command::TYPE_CUSTOM => command.get_string(Command::KEY_DATA).context("command has no data")?,
            Command::TYPE_POSITION_SINGLE => "A10".to_owned(),
            Command::TYPE_ENGINE_STOP => "C01,0,12222".to_owned(),
            Command::TYPE_ENGINE_RESUME => "C01,0,02222".to_owned(),
            Command::TYPE_ALARM_ARM => if alternative { "B21,1" } else { "C01,0,22122" }.to_owned(),
            Command::TYPE_ALARM_DISARM => if alternative { "B21,0" } else { "C01,0,22022" }.to_owned(),
            Command::TYPE_REQUEST_PHOTO => {
                let index = command.get_i32(Command::KEY_INDEX)?;
                format!("D03,{},camera_picture.jpg", if index > 0 { index } else { 1 })
            }
            Command::TYPE_SEND_SMS => {
                // Java joins an absent value as "null".
                let phone = command.get_string_or(Command::KEY_PHONE, "null");
                let message = command.get_string_or(Command::KEY_MESSAGE, "null");
                format!("C02,0,{phone},{message}")
            }
            _ => return Ok(None),
        };
        Ok(Some(format_message('A', &ctx.unique_id(command.device_id)?, &content).into()))
    }
}

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("$$")
        .expression(".") // flag
        .number("d+,") // length
        .number("(d+),") // imei
        .number("xxx,") // command
        .number("d+,")
        .optional()
        .number("(d+),") // event
        .number("(-?d+.d+),") // latitude
        .number("(-?d+.d+),") // longitude
        .number("(dd)(dd)(dd)") // date (yymmdd)
        .number("(dd)(dd)(dd),") // time (hhmmss)
        .number("([AV]),") // validity
        .number("(d+),") // satellites
        .number("(d+),") // rssi
        .number("(d+.?d*),") // speed
        .number("(d+),") // course
        .number("(d+.?d*),") // hdop
        .number("(-?d+),") // altitude
        .number("(d+),") // odometer
        .number("(d+),") // runtime
        .number("(d+)|") // mcc
        .number("(d+)|") // mnc
        .number("(x+)?|") // lac
        .number("(x+)?,") // cid
        .number("(xx)") // input
        .number("(xx),") // output
        .group_begin()
        .number("(d+.d+)|") // battery
        .number("(d+.d+)|") // power
        .number("d+.d+|") // rtc voltage
        .number("d+.d+|") // mcu voltage
        .number("d+.d+,") // gps voltage
        .or()
        .number("(x+)?|") // adc1
        .number("(x+)?|") // adc2
        .number("(x+)?|") // adc3
        .number("(x+)|") // battery
        .number("(x+)?,") // power
        .group_end()
        .group_begin()
        .expression("([^,]+)?,")
        .optional() // event specific
        .expression("[^,]*,") // reserved
        .number("(d+)?,") // protocol
        .number("(x{4})?") // fuel
        .group_begin()
        .number(",(x{6}(?:|x{6})*)?") // temperature
        .group_begin()
        .number(",(d+)") // data count
        .expression(",([^*]*)") // data
        .group_end_with("?")
        .group_end_with("?")
        .or()
        .any()
        .group_end()
        .text("*")
        .number("xx")
        .text("\r\n")
        .optional()
        .compile()
});

/// Seconds from 1970 to 2000.
const EPOCH_2000: i64 = 946_684_800;

struct MeitrackDecoder;

fn decode_alarm(event: i32) -> Option<&'static str> {
    Some(match event {
        1 => Position::ALARM_SOS,
        17 => Position::ALARM_LOW_BATTERY,
        18 => Position::ALARM_LOW_POWER,
        19 => Position::ALARM_OVERSPEED,
        20 => Position::ALARM_GEOFENCE_ENTER,
        21 => Position::ALARM_GEOFENCE_EXIT,
        22 => Position::ALARM_POWER_RESTORED,
        23 => Position::ALARM_POWER_CUT,
        36 => Position::ALARM_TOW,
        44 => Position::ALARM_JAMMING,
        78 => Position::ALARM_ACCIDENT,
        90 | 91 => Position::ALARM_CORNERING,
        129 => Position::ALARM_BRAKING,
        130 => Position::ALARM_ACCELERATION,
        135 => Position::ALARM_FATIGUE_DRIVING,
        _ => return None,
    })
}

fn decode_regular(ctx: &mut Context, buf: &ByteBuf) -> Decoded {
    let sentence = buf.to_ascii();
    let mut parser = Parser::new(&PATTERN, &sentence);
    if !parser.matches() {
        return Ok(None);
    }

    let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };
    let mut position = ctx.new_position(&session);

    let event = parser.next_int()?.context("missing event")?;
    position.set(Position::KEY_EVENT, event);
    position.add_alarm(decode_alarm(event));

    position.set_latitude(parser.next_double()?.context("missing latitude")?)?;
    position.set_longitude(parser.next_double()?.context("missing longitude")?)?;

    position.set_time(parser.next_date_time()?);

    position.set_valid(parser.next_str()? == "A");

    position.set(Position::KEY_SATELLITES, parser.next_int()?);
    let rssi = parser.next_int()?.context("missing signal")?;

    position.set_speed(units::knots_from_kph(parser.next_double()?.context("missing speed")?));
    position.set_course(parser.next_double()?.context("missing course")?);

    position.set(Position::KEY_HDOP, parser.next_double()?);

    position.set_altitude(parser.next_double()?.context("missing altitude")?);

    position.set(Position::KEY_ODOMETER, parser.next_int()?);
    position.set("runtime", parser.next());

    let mcc = parser.next_int()?.context("missing mcc")?;
    let mnc = parser.next_int()?.context("missing mnc")?;
    let lac = parser.next_hex_int_or(0)?;
    let cid = parser.next_hex_int_or(0)?;
    if mcc != 0 && mnc != 0 {
        position.set_network(Network::from(CellTower::with_signal(mcc, mnc, lac, cid as i64, rssi)));
    }

    position.set(Position::KEY_INPUT, parser.next_hex_int()?);
    position.set(Position::KEY_OUTPUT, parser.next_hex_int()?);

    if parser.has_next_n(2) {
        position.set(Position::KEY_BATTERY, parser.next_double()?);
        position.set(Position::KEY_POWER, parser.next_double()?);
    } else {
        for i in 1..=3 {
            position.set(format!("{}{i}", Position::PREFIX_ADC), parser.next_hex_int()?);
        }

        let model = ctx.session_model(&session).unwrap_or_default().to_uppercase();
        let battery = parser.next_hex_int()?.context("missing battery")? as f64;
        let power = parser.next_hex_int_or(0)?;
        match model.as_str() {
            "MVT340" | "MVT380" => {
                position.set(Position::KEY_BATTERY, battery * 3.0 * 2.0 / 1024.0);
                position.set(Position::KEY_POWER, power as f64 * 3.0 * 16.0 / 1024.0);
            }
            "MT90" => {
                position.set(Position::KEY_BATTERY, battery * 3.3 * 2.0 / 4096.0);
                position.set(Position::KEY_POWER, power);
            }
            "MT90G" => {
                position.set(Position::KEY_BATTERY, battery * 3.0 * 2.0 / 4096.0);
                position.set(Position::KEY_POWER, power);
            }
            "T1" | "T3" | "MVT100" | "MVT600" | "MVT800" | "TC68" | "TC68S" => {
                position.set(Position::KEY_BATTERY, battery * 3.3 * 2.0 / 4096.0);
                position.set(Position::KEY_POWER, power as f64 * 3.3 * 16.0 / 4096.0);
            }
            _ => {
                position.set(Position::KEY_BATTERY, battery / 100.0);
                position.set(Position::KEY_POWER, power as f64 / 100.0);
            }
        }
    }

    // After the first voltage format this reads the empty groups of the second one, as Traccar does.
    if let Some(event_data) = parser.next() {
        position.set(if event == 37 { Position::KEY_DRIVER_UNIQUE_ID } else { "eventData" }, event_data);
    }

    let protocol = parser.next_int_or(0)?;

    if parser.has_next() {
        let fuel = parser.next_str()?;
        let whole = java::parse_int_radix(java::substring(fuel, 0, 2)?, 16)?;
        let fraction = java::parse_int_radix(java::substring_from(fuel, 2)?, 16)?;
        position.set(Position::KEY_FUEL, whole as f64 + fraction as f64 / 100.0);
    }

    if parser.has_next() {
        for temperature in java::split(parser.next_str()?, "|") {
            let index = java::parse_int_radix(java::substring(temperature, 0, 2)?, 16)?;
            let value = if protocol >= 3 {
                java::parse_int_radix(java::substring_from(temperature, 2)?, 16)? as i16 as f64 / 100.0
            } else {
                // Java parses a signed byte here, so 80 to FF is an error.
                let whole = java::parse_int_radix(java::substring(temperature, 2, 4)?, 16)?;
                let whole = i8::try_from(whole)? as f64;
                let fraction = java::parse_int_radix(java::substring_from(temperature, 4)?, 16)?;
                whole + (if whole < 0.0 { -0.01 } else { 0.01 }) * fraction as f64
            };
            position.set(format!("{}{index}", Position::PREFIX_TEMP), value);
        }
    }

    if parser.has_next_n(2) {
        parser.next_int()?; // count
        decode_data_fields(&mut position, &java::split(parser.next_str()?, ","))?;
    }

    Ok(Some(vec![position]))
}

fn decode_data_fields(position: &mut Position, values: &[&str]) -> Result<()> {
    if let Some(value) = values.get(1) {
        position.set("tempData", *value);
    }

    if let Some(value) = values.get(5).filter(|value| !value.is_empty()) {
        let data = java::split(value, "|");
        let started = java::char_at(java::at(&data, 0)?, 1)? == '0';
        position.set("taximeterOn", started);
        position.set("taximeterStart", java::at(&data, 1)?);
        if data.len() > 2 {
            position.set("taximeterEnd", java::at(&data, 2)?);
            position.set("taximeterDistance", java::parse_int(java::at(&data, 3)?)?);
            position.set("taximeterFare", java::parse_int(java::at(&data, 4)?)?);
            position.set("taximeterTrip", java::at(&data, 5)?);
            position.set("taximeterWait", java::at(&data, 6)?);
        }
    }

    Ok(())
}

fn decode_binary_c(ctx: &mut Context, buf: &mut ByteBuf) -> Decoded {
    let mut positions = Vec::new();

    let flag = buf.get_string(2, 1)?;
    let index = buf.index_of(buf.reader_index(), buf.writer_index(), b',');

    let imei = buf.get_string(index + 1, 15)?;
    let Some(session) = ctx.device_session(&[&imei])? else { return Ok(None) };

    buf.skip_bytes(index + 1 + 15 + 1 + 3 + 1 + 2 + 2 + 4)?;

    while buf.readable_bytes() >= 0x34 {
        let mut position = ctx.new_position(&session);

        position.set(Position::KEY_EVENT, buf.read_unsigned_byte()?);

        position.set_latitude(buf.read_int_le()? as f64 / 1000000.0)?;
        position.set_longitude(buf.read_int_le()? as f64 / 1000000.0)?;

        position.set_time(Date::from_seconds(EPOCH_2000 + buf.read_unsigned_int_le()?));

        position.set_valid(buf.read_unsigned_byte()? == 1);

        position.set(Position::KEY_SATELLITES, buf.read_unsigned_byte()?);
        let rssi = buf.read_unsigned_byte()?;

        position.set_speed(units::knots_from_kph(buf.read_unsigned_short_le()? as f64));
        position.set_course(buf.read_unsigned_short_le()? as f64);

        position.set(Position::KEY_HDOP, buf.read_unsigned_short_le()? as f64 / 10.0);

        position.set_altitude(buf.read_unsigned_short_le()? as f64);

        position.set(Position::KEY_ODOMETER, buf.read_unsigned_int_le()?);
        position.set("runtime", buf.read_unsigned_int_le()?);

        position.set_network(Network::from(CellTower::with_signal(
            buf.read_unsigned_short_le()?,
            buf.read_unsigned_short_le()?,
            buf.read_unsigned_short_le()?,
            buf.read_unsigned_short_le()? as i64,
            rssi,
        )));

        position.set(Position::KEY_STATUS, buf.read_unsigned_short_le()?);

        position.set(format!("{}1", Position::PREFIX_ADC), buf.read_unsigned_short_le()?);
        position.set(Position::KEY_BATTERY, buf.read_unsigned_short_le()? as f64 / 100.0);
        position.set(Position::KEY_POWER, buf.read_unsigned_short_le()?);

        buf.read_unsigned_int_le()?; // geo-fence

        positions.push(position);
    }

    let count = positions.len();
    ctx.write(finish(format!("@@{flag}{},{imei},CCC,{count}*", 27 + count / 10)));

    Ok(Some(positions))
}

/// A parameter ID: one byte, or two when the first is `FE`.
fn read_parameter_id(buf: &mut ByteBuf) -> Result<i32> {
    if buf.get_unsigned_byte(buf.reader_index())? == 0xFE {
        buf.read_unsigned_short()
    } else {
        buf.read_unsigned_byte()
    }
}

fn decode_byte_parameter(position: &mut Position, id: i32, value: i32) {
    match id {
        0x01 => position.set(Position::KEY_EVENT, value),
        0x05 => position.set_valid(value > 0),
        0x06 => position.set(Position::KEY_SATELLITES, value),
        0x07 => position.set(Position::KEY_RSSI, value),
        0x14 => position.set(Position::KEY_OUTPUT, value),
        0x15 => position.set(Position::KEY_INPUT, value),
        0x47 if value > 0 => position.set(Position::KEY_LOCK, value == 2),
        0x97 => position.set(Position::KEY_THROTTLE, value),
        0x9D => position.set(Position::KEY_FUEL, value),
        0xFE69 => position.set(Position::KEY_BATTERY_LEVEL, value),
        _ => {}
    }
}

fn decode_short_parameter(position: &mut Position, id: i32, value: i32) {
    match id {
        0x08 => position.set_speed(units::knots_from_kph(value as f64)),
        0x09 => position.set_course(value as f64),
        0x0A => position.set(Position::KEY_HDOP, value),
        0x0B => position.set_altitude(value as i16 as f64),
        0x16 => position.set(format!("{}1", Position::PREFIX_ADC), value as f64 / 100.0),
        0x17 => position.set(format!("{}2", Position::PREFIX_ADC), value as f64 / 100.0),
        0x19 => position.set(Position::KEY_BATTERY, value as f64 / 100.0),
        0x1A => position.set(Position::KEY_POWER, value as f64 / 100.0),
        0x29 => position.set(Position::KEY_FUEL, value as f64 / 100.0),
        0x40 => position.set(Position::KEY_EVENT, value),
        0x91 | 0x92 => position.set(Position::KEY_OBD_SPEED, value),
        0x98 => position.set(Position::KEY_FUEL_USED, value),
        0x99 => position.set(Position::KEY_RPM, value),
        0x9C => position.set(Position::KEY_COOLANT_TEMP, value),
        0x9F => position.set(format!("{}1", Position::PREFIX_TEMP), value),
        0xC9 => position.set(Position::KEY_FUEL_CONSUMPTION, value),
        _ => {}
    }
}

fn decode_int_parameter(position: &mut Position, id: i32, value: i64) -> Result<()> {
    match id {
        0x02 => position.set_latitude(value as i32 as f64 / 1000000.0)?,
        0x03 => position.set_longitude(value as i32 as f64 / 1000000.0)?,
        0x04 => position.set_time(Date::from_seconds(EPOCH_2000 + value)),
        0x0C => position.set(Position::KEY_ODOMETER, value),
        0x0D => position.set("runtime", value),
        0x25 => position.set(Position::KEY_DRIVER_UNIQUE_ID, value.to_string()),
        0x9B => position.set(Position::KEY_OBD_ODOMETER, value),
        0xA0 => position.set(Position::KEY_FUEL_USED, value as f64 / 1000.0),
        0xA2 => position.set(Position::KEY_FUEL_CONSUMPTION, value as f64 / 100.0),
        0xFEF4 => position.set(Position::KEY_HOURS, value * 60000),
        _ => {}
    }
    Ok(())
}

fn decode_long_parameter(position: &mut Position, network: &mut Network, buf: &mut ByteBuf, id: i32) -> Result<()> {
    let length = buf.read_unsigned_byte()?;
    match id {
        0x1D..=0x25 => {
            let mac: Vec<String> = buf.read_bytes(6)?.iter().map(|b| format!("{b:02x}")).collect();
            network.add_wifi_access_point(WifiAccessPoint::new(mac.join(":"), buf.read_short_le()?));
        }
        0x0E | 0x0F | 0x10 | 0x12 | 0x13 => {
            network.add_cell_tower(CellTower::with_signal(
                buf.read_unsigned_short_le()?,
                buf.read_unsigned_short_le()?,
                buf.read_unsigned_short_le()?,
                buf.read_unsigned_int_le()?,
                buf.read_short_le()?,
            ));
        }
        0x2A..=0x31 => {
            buf.read_unsigned_byte()?; // label
            position.set(format!("{}{}", Position::PREFIX_TEMP, id - 0x2A), buf.read_short_le()? as f64 / 100.0);
        }
        0xFE31 => {
            let alarm_protocol = buf.read_unsigned_byte()?;
            position.set("alarmType", buf.read_unsigned_byte()?);
            if alarm_protocol == 0x02 && length > 3 {
                let file = buf.read_string(length - 2)?;
                position.set(Position::KEY_IMAGE, format!("{}/{file}", image_folder(java::substring(&file, 0, 8)?)?));
            } else {
                buf.skip_bytes(length - 2)?;
            }
        }
        0xFE73 => {
            buf.read_unsigned_byte()?; // version
            let name_length = buf.read_unsigned_byte()?;
            position.set("tagName", buf.read_string(name_length)?);
            buf.skip_bytes(6)?; // mac
            position.set("tagBattery", buf.read_unsigned_byte()?);
            position.set("tagTemp", buf.read_short_le()? as f64 / 256.0);
            position.set("tagHumidity", buf.read_short_le()? as f64 / 256.0);
            buf.read_unsigned_short_le()?; // high temperature threshold
            buf.read_unsigned_short_le()?; // low temperature threshold
            buf.read_unsigned_short_le()?; // high humidity threshold
            buf.read_unsigned_short_le()?; // low humidity threshold
        }
        0xFEA8 => {
            for key in [Position::KEY_BATTERY_LEVEL, "battery2Level", "battery3Level"] {
                let present = buf.read_unsigned_byte()? > 0;
                let level = buf.read_unsigned_byte()?;
                if present {
                    position.set(key, level);
                }
            }
            buf.read_unsigned_byte()?; // battery alert
        }
        _ => buf.skip_bytes(length)?, // including 0x4B, network information
    }
    Ok(())
}

/// `20240131` becomes `2024-01-31`. Other text stays as it is.
fn image_folder(date: &str) -> Result<String> {
    if !date.bytes().all(|b| b.is_ascii_digit()) {
        return Ok(date.to_owned());
    }
    Ok(format!("{}-{}-{}", java::substring(date, 0, 4)?, java::substring(date, 4, 6)?, java::substring(date, 6, 8)?))
}

fn decode_binary_e(ctx: &mut Context, buf: &mut ByteBuf) -> Decoded {
    let mut positions = Vec::new();

    buf.set_reader_index(buf.index_of(buf.reader_index(), buf.writer_index(), b',') + 1)?;
    let imei = buf.read_string(15)?;
    buf.skip_bytes(1 + 3 + 1)?;

    let Some(session) = ctx.device_session(&[&imei])? else { return Ok(None) };

    buf.read_unsigned_int_le()?; // remaining cache
    let count = buf.read_unsigned_short_le()?;

    for _ in 0..count {
        let mut position = ctx.new_position(&session);

        let mut network = Network::new();

        let data_length = buf.read_unsigned_short_le()?;
        let data_end = buf.reader_index() + data_length;
        buf.read_unsigned_short_le()?; // index

        for _ in 0..buf.read_unsigned_byte()? {
            let id = read_parameter_id(buf)?;
            decode_byte_parameter(&mut position, id, buf.read_unsigned_byte()?);
        }
        for _ in 0..buf.read_unsigned_byte()? {
            let id = read_parameter_id(buf)?;
            decode_short_parameter(&mut position, id, buf.read_unsigned_short_le()?);
        }
        for _ in 0..buf.read_unsigned_byte()? {
            let id = read_parameter_id(buf)?;
            decode_int_parameter(&mut position, id, buf.read_unsigned_int_le()?)?;
        }
        for _ in 0..buf.read_unsigned_byte()? {
            let id = read_parameter_id(buf)?;
            decode_long_parameter(&mut position, &mut network, buf, id)?;
        }

        buf.set_reader_index(data_end)?;

        if network.cell_towers.is_some() || network.wifi_access_points.is_some() {
            position.set_network(network);
        }
        positions.push(position);
    }

    Ok(Some(positions))
}

fn request_photo_packet(ctx: &mut Context, imei: &str, file: &str, index: i32) {
    ctx.write(format_message('O', imei, &format!("D00,{file},{index}")));
}

fn decode_photo(ctx: &mut Context, buf: &mut ByteBuf, imei: &str, start: i32) -> Decoded {
    if ctx.media_buffer().is_none() {
        ctx.new_media_buffer();
    }

    let mut index = start;
    let mut next_field = || {
        let end = buf.index_of(index, buf.writer_index(), b',');
        let field = buf.get_string(index, end - index);
        index = end + 1;
        field
    };
    let file = next_field()?;
    let total = java::parse_int(&next_field()?)?;
    let current = java::parse_int(&next_field()?)?;

    buf.set_reader_index(index)?;
    let data = buf.read_bytes(buf.readable_bytes() - 1 - 2 - 2)?;
    ctx.append_media(&data)?;

    if current == total.wrapping_sub(1) {
        let mut position = position_without_location(ctx, imei)?;
        position.set(Position::KEY_IMAGE, ctx.write_media_buffer(imei, "jpg")?);
        Ok(Some(vec![position]))
    } else {
        let next = current.wrapping_add(1);
        if next % 8 == 0 {
            request_photo_packet(ctx, imei, &file, next);
        }
        Ok(None)
    }
}

/// A position without a location. An unknown device is an error here, as in Traccar.
fn position_without_location(ctx: &mut Context, imei: &str) -> Result<Position> {
    let session = ctx.device_session(&[imei])?.context("unknown device")?;
    let mut position = ctx.new_position(&session);
    ctx.last_location(&mut position, None);
    Ok(position)
}

impl ProtocolDecoder for MeitrackDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;

        let index = buf.index_of(buf.reader_index(), buf.writer_index(), b',');
        let imei = buf.get_string(index + 1, 15)?;
        let index = buf.index_of(index + 1, buf.writer_index(), b',');
        let kind = buf.get_string(index + 1, 3)?;

        match kind.as_str() {
            "AAC" => {
                ctx.write(finish(format!("@@z27,{imei},AAC,1*")));
                Ok(None)
            }
            "D00" => decode_photo(ctx, &mut buf, &imei, index + 1 + 3 + 1),
            "D03" => {
                ctx.new_media_buffer();
                request_photo_packet(ctx, &imei, "camera_picture.jpg", 0);
                Ok(None)
            }
            "D82" => {
                let mut position = position_without_location(ctx, &imei)?;
                position.set(Position::KEY_RESULT, buf.get_string(index + 1, buf.writer_index() - index - 4)?);
                Ok(Some(vec![position]))
            }
            "CCC" => decode_binary_c(ctx, &mut buf),
            "CCE" => decode_binary_e(ctx, &mut buf),
            _ => decode_regular(ctx, &buf),
        }
    }
}

fleet_core::protocol_test!("meitrack", |pipeline, class, _args| match class {
    "MeitrackFrameDecoder" => {
        pipeline.frame(MeitrackFrameDecoder);
    }
    "MeitrackProtocolDecoder" => {
        pipeline.decoder(MeitrackDecoder);
    }
    "MeitrackProtocolEncoder" => {
        pipeline.encoder(MeitrackEncoder);
    }
    other => panic!("{other}"),
});
