// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2013 - 2025 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use std::collections::HashMap;

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("atrack")
        .data_commands(&[Command::TYPE_CUSTOM])
        .tcp(|pipeline, config| {
            pipeline.frame(AtrackFrameDecoder).encoder(AtrackEncoder).decoder(AtrackDecoder::new(config, "atrack"));
        })
        .udp(|pipeline, config| {
            pipeline.encoder(AtrackEncoder).decoder(AtrackDecoder::new(config, "atrack"));
        })
}

const MSG_KEEPALIVE: i32 = 0xfe02;
const KEEPALIVE_LENGTH: i32 = 12;
const MIN_DATA_LENGTH: i32 = 40;

struct AtrackFrameDecoder;

impl FrameDecoder for AtrackFrameDecoder {
    fn decode(&mut self, _ctx: &mut Context, buf: &mut ByteBuf) -> Result<Option<ByteBuf>> {
        if buf.readable_bytes() < 2 {
            return Ok(None);
        }
        let start = buf.reader_index();

        if buf.get_unsigned_short(start)? == MSG_KEEPALIVE {
            if buf.readable_bytes() >= KEEPALIVE_LENGTH {
                return buf.read_slice(KEEPALIVE_LENGTH).map(Some);
            }
        // The third byte may not have arrived yet. Java then reads spare capacity, which is no comma.
        } else if buf.get_unsigned_byte(start)? == 0x40 && buf.get_byte(start + 2).ok() != Some(b',' as i32) {
            if buf.readable_bytes() > 6 {
                let length = buf.get_unsigned_short(start + 4)? + 4 + 2;
                if buf.readable_bytes() >= length {
                    return buf.read_slice(length).map(Some);
                }
            }
        } else {
            let length_start = buf.index_of(start + 3, buf.writer_index(), b',') + 1;
            if length_start > 0 {
                let length_end = buf.index_of(length_start, buf.writer_index(), b',');
                if length_end > 0 {
                    let text = buf.get_string(length_start, length_end - length_start)?;
                    // Java leaves out `- start`, so there a second message in the same packet gets stuck.
                    let mut length = (length_end - start).wrapping_add(java::parse_int(&text)?);
                    if buf.readable_bytes() > length && buf.get_byte(start.wrapping_add(length))? == b'\n' as i32 {
                        length += 1;
                    }
                    if buf.readable_bytes() >= length {
                        return buf.read_slice(length).map(Some);
                    }
                }
            } else {
                let end = buf.index_of_bytes(b"\r\n", start, buf.writer_index());
                if end > 0 {
                    return buf.read_slice(end - start + 2).map(Some);
                }
            }
        }

        Ok(None)
    }

    fn max_frame_length(&self) -> i32 {
        MAX_FRAME_LENGTH_LARGE
    }
}

struct AtrackEncoder;

impl ProtocolEncoder for AtrackEncoder {
    fn encode(&mut self, _ctx: &mut Context, command: &mut Command) -> Result<Option<Message>> {
        if command.kind != Command::TYPE_CUSTOM {
            return Ok(None);
        }
        let mut buf = ByteBuf::new();
        buf.write_string(&command.get_string_or(Command::KEY_DATA, "null")).write_string("\r\n");
        Ok(Some(buf.into()))
    }
}

static DATE_FORMAT: LazyLock<DateFormat> = LazyLock::new(|| DateFormat::new("yyyyMMddHHmmss").with_zone(TimeZone::UTC));

static PATTERN_INFO: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("$INFO=")
        .number("(d+),") // unit id
        .expression("([^,]+),") // model
        .expression("([^,]+),") // firmware version
        .number("d+,") // imei
        .number("d+,") // imsi
        .number("d+,") // sim card id
        .number("(d+),") // power
        .number("(d+),") // battery
        .number("(d+),") // satellites
        .number("d+,") // gsm status
        .number("(d+),") // rssi
        .number("d+,") // connection status
        .number("d+") // antenna status
        .any()
        .compile()
});

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .number("(d+),") // date and time
        .number("d+,") // rtc date and time
        .number("d+,") // device date and time
        .number("(-?d+),") // longitude
        .number("(-?d+),") // latitude
        .number("(d+),") // course
        .number("(d+),") // report id
        .number("(d+.?d*),") // odometer
        .number("(d+),") // hdop
        .number("(d+),") // inputs
        .number("(d+),") // speed
        .number("(d+),") // outputs
        .number("(d+),") // adc
        .number("([^,]+)?,") // driver
        .number("(d+),") // temp1
        .number("(d+),") // temp2
        .expression("[^,]*,") // text message
        .expression("(.*)") // custom data
        .optional_n(2)
        .compile()
});

static PATTERN_FULS: LazyLock<Pattern> =
    LazyLock::new(|| Pattern::new("FULS:F=([0-9a-fA-F]+) t=([0-9a-fA-F]+) N=([0-9a-fA-F]+)"));

#[derive(Default)]
struct AtrackDecoder {
    long_date: bool,
    decimal_fuel: bool,
    custom: bool,
    frame_mask: i32,
    form: Option<String>,
    alarm_map: HashMap<i32, String>,
}

impl AtrackDecoder {
    fn new(config: &Config, protocol: &str) -> Self {
        let form = config.get_string(&keys::PROTOCOL_FORM.with_prefix(protocol));
        let alarms = config.get_string(&keys::PROTOCOL_ALARM_MAP.with_prefix(protocol)).unwrap_or_default();
        Self {
            long_date: config.get_bool(&keys::PROTOCOL_LONG_DATE.with_prefix(protocol)),
            decimal_fuel: config.get_bool(&keys::PROTOCOL_DECIMAL_FUEL.with_prefix(protocol)),
            custom: form.is_some() || config.get_bool(&keys::PROTOCOL_CUSTOM.with_prefix(protocol)),
            frame_mask: config.get_i32(&keys::PROTOCOL_FRAME_MASK.with_prefix(protocol)),
            form,
            alarm_map: parse_alarm_map(&alarms),
        }
    }
}

fn parse_alarm_map(text: &str) -> HashMap<i32, String> {
    let mut alarms = HashMap::new();
    for pair in text.split(',').filter(|pair| !pair.is_empty()) {
        match pair.split_once('=').and_then(|(id, alarm)| Some((id.parse().ok()?, alarm.to_owned()))) {
            Some((id, alarm)) => {
                alarms.insert(id, alarm);
            }
            None => tracing::warn!(pair, "invalid entry in the alarm map of atrack"),
        }
    }
    alarms
}

fn send_response(ctx: &mut Context, raw_id: i64, index: i32) {
    let mut response = ByteBuf::new();
    response.write_short(MSG_KEEPALIVE).write_long(raw_id).write_short(index);
    ctx.write(response);
}

/// Java `trim()`, which also removes control characters.
fn trim(text: &str) -> &str {
    text.trim_matches(|c: char| c <= ' ')
}

/// Text that ends with a zero byte. `None` when it's empty.
fn read_string(buf: &mut ByteBuf) -> Result<Option<String>> {
    let mut result = None;
    let index = buf.index_of(buf.reader_index(), buf.writer_index(), 0);
    if index > buf.reader_index() {
        result = Some(buf.read_string(index - buf.reader_index())?);
    }
    buf.read_byte()?;
    Ok(result)
}

fn decode_beacon_data(position: &mut Position, mode: i32, mask: i32, data: &mut ByteBuf) -> Result<()> {
    let mut i = 1;
    while data.is_readable() {
        let start_index = data.reader_index();
        if bits::check(mask, 7) {
            position.set(format!("tag{i}Id"), data.read_slice(6)?.hex_dump());
        }
        match mode {
            1 => {
                if bits::check(mask, 6) {
                    data.read_unsigned_short()?; // major
                }
                if bits::check(mask, 5) {
                    data.read_unsigned_short()?; // minor
                }
                if bits::check(mask, 4) {
                    data.read_unsigned_byte()?; // tx power
                }
                if bits::check(mask, 3) {
                    position.set(format!("tag{i}Rssi"), data.read_unsigned_byte()?);
                }
            }
            2 => {
                if bits::check(mask, 6) {
                    data.read_unsigned_short()?; // battery voltage
                }
                if bits::check(mask, 5) {
                    position.set(format!("tag{i}Temp"), data.read_unsigned_short()?);
                }
                if bits::check(mask, 4) {
                    data.read_unsigned_byte()?; // tx power
                }
                if bits::check(mask, 3) {
                    position.set(format!("tag{i}Rssi"), data.read_unsigned_byte()?);
                }
            }
            3 => {
                if bits::check(mask, 6) {
                    position.set(format!("tag{i}Humidity"), data.read_unsigned_short()?);
                }
                if bits::check(mask, 5) {
                    position.set(format!("tag{i}Temp"), data.read_unsigned_short()?);
                }
                if bits::check(mask, 3) {
                    position.set(format!("tag{i}Rssi"), data.read_unsigned_byte()?);
                }
                if bits::check(mask, 2) {
                    data.read_unsigned_short()?;
                }
            }
            4 => {
                if bits::check(mask, 6) {
                    let hardware_id = data.read_unsigned_byte()?;
                    if bits::check(mask, 5) {
                        match hardware_id {
                            1 | 4 => data.skip_bytes(11)?, // fuel
                            2 => data.skip_bytes(2)?,      // temperature
                            3 => data.skip_bytes(6)?,      // temperature and luminosity
                            5 => data.skip_bytes(10)?,     // temperature, humidity, luminosity and pressure
                            _ => {}
                        }
                    }
                }
                if bits::check(mask, 4) {
                    data.skip_bytes(9)?; // name
                }
            }
            _ => {}
        }
        if data.reader_index() == start_index {
            break;
        }
        i += 1;
    }
    Ok(())
}

/// Length-prefixed beacon records, used with frame mask 1.
fn decode_beacon_frames(position: &mut Position, mut buf: ByteBuf) -> Result<()> {
    let mut index = 1;
    while buf.is_readable() {
        let length = buf.read_unsigned_byte()?;
        let id = buf.read_unsigned_byte()?;
        buf.skip_bytes(6)?; // mac
        if id == 0xE0 {
            position.set(format!("tag{index}Temp"), buf.read_short()? as f64 / 100.0);
            buf.skip_bytes(length - 1 - 6 - 2)?;
        } else {
            buf.skip_bytes(length - 1 - 6)?;
        }
        index += 1;
    }
    Ok(())
}

fn set_network(position: &mut Position, tower: CellTower, known_cell: bool) {
    let complete = tower.mobile_country_code.is_some()
        && tower.mobile_network_code.is_some()
        && known_cell
        && tower.location_area_code.is_some();
    if complete {
        position.set_network(Network::from(tower));
    } else {
        position.set(Position::KEY_RSSI, tower.signal_strength);
    }
}

fn read_text_custom_data(position: &mut Position, data: &str, form: &str, frame_mask: i32) -> Result<()> {
    let mut tower = CellTower::default();
    let keys = java::split(java::substring_from(form, 1)?, "%");
    let data = data.replace("\r\n", ",");
    let values = java::split(&data, ",");
    for (key, value) in keys.into_iter().zip(values) {
        let number = || java::parse_int(value);
        match key {
            "SA" => position.set(Position::KEY_SATELLITES, number()?),
            "MV" => position.set(Position::KEY_POWER, number()? as f64 / 10.0),
            "BV" => position.set(Position::KEY_BATTERY, number()? as f64 / 10.0),
            "GQ" => tower.set_signal_strength(number()?),
            "CE" => tower.cell_id = Some(java::parse_long(value)?),
            "LC" => tower.location_area_code = Some(number()?),
            "CN" => {
                if java::len(value) > 3 {
                    tower.mobile_country_code = Some(java::parse_int(java::substring(value, 0, 3)?)?);
                    tower.mobile_network_code = Some(java::parse_int(java::substring_from(value, 3)?)?);
                }
            }
            "PC" => position.set(format!("{}1", Position::PREFIX_COUNT), number()?),
            "AT" => position.set_altitude(number()? as f64),
            "RP" => position.set(Position::KEY_RPM, number()?),
            "GS" => position.set(Position::KEY_RSSI, number()?),
            "DT" => position.set(Position::KEY_ARCHIVE, number()? == 1),
            "VN" => position.set(Position::KEY_VIN, value),
            "TR" => position.set(Position::KEY_THROTTLE, number()?),
            "ET" => position.set(Position::KEY_COOLANT_TEMP, number()?),
            "FL" => position.set(Position::KEY_FUEL, number()?),
            "FC" => position.set(Position::KEY_FUEL_CONSUMPTION, number()?),
            "AV1" => position.set(format!("{}1", Position::PREFIX_ADC), number()?),
            "CD" => position.set(Position::KEY_ICCID, value),
            "EH" => position.set(Position::KEY_HOURS, units::ms_from_hours_f64(number()? as f64 / 10.0)),
            "IA" => position.set("intakeTemp", number()?),
            "EL" => position.set(Position::KEY_ENGINE_LOAD, number()?),
            "HA" => position.add_alarm((number()? > 0).then_some(Position::ALARM_ACCELERATION)),
            "HB" => position.add_alarm((number()? > 0).then_some(Position::ALARM_BRAKING)),
            "HC" => position.add_alarm((number()? > 0).then_some(Position::ALARM_CORNERING)),
            "MT" => position.set(Position::KEY_MOTION, number()? > 0),
            "BC" => {
                if frame_mask == 1 {
                    decode_beacon_frames(position, ByteBuf::from(data::parse_hex(value)?))?;
                } else {
                    let parts = java::split(value, ":");
                    let mode = java::parse_int(java::at(&parts, 0)?)?;
                    let mask = java::parse_int(java::at(&parts, 1)?)?;
                    let mut beacons = ByteBuf::from(data::parse_hex(java::at(&parts, 2)?)?);
                    decode_beacon_data(position, mode, mask, &mut beacons)?;
                }
            }
            _ => {}
        }
    }

    let known_cell = tower.cell_id.is_some();
    set_network(position, tower, known_cell);
    Ok(())
}

fn read_binary_custom_data(position: &mut Position, buf: &mut ByteBuf, form: &str) -> Result<()> {
    let mut tower = CellTower::default();
    for key in java::split(java::substring_from(form, 1)?, "%") {
        match key {
            "SA" => position.set(Position::KEY_SATELLITES, buf.read_unsigned_byte()?),
            "MT" => position.set(Position::KEY_MOTION, buf.read_unsigned_byte()? > 0),
            "MV" => position.set(Position::KEY_POWER, buf.read_unsigned_short()? as f64 / 10.0),
            "BV" => position.set(Position::KEY_BATTERY, buf.read_unsigned_short()? as f64 / 10.0),
            "GQ" => tower.set_signal_strength(buf.read_unsigned_byte()?),
            "CE" => tower.cell_id = Some(buf.read_unsigned_int()?),
            "LC" => tower.location_area_code = Some(buf.read_unsigned_short()?),
            "CN" => {
                let combined = (buf.read_unsigned_int()? % 100000) as i32; // cccnn
                tower.mobile_country_code = Some(combined / 100);
                tower.mobile_network_code = Some(combined % 100);
            }
            "PC" => position.set(format!("{}1", Position::PREFIX_COUNT), buf.read_unsigned_int()?),
            "AT" => position.set_altitude(buf.read_unsigned_int()? as f64),
            "RP" => position.set(Position::KEY_RPM, buf.read_unsigned_short()?),
            "GS" => position.set(Position::KEY_RSSI, buf.read_unsigned_byte()?),
            "DT" => position.set(Position::KEY_ARCHIVE, buf.read_unsigned_byte()? == 1),
            "VN" => position.set(Position::KEY_VIN, read_string(buf)?),
            "TR" => position.set(Position::KEY_THROTTLE, buf.read_unsigned_byte()?),
            "ET" => position.set(format!("{}1", Position::PREFIX_TEMP), buf.read_unsigned_short()?),
            "FL" => position.set(Position::KEY_FUEL, buf.read_unsigned_byte()?),
            "FC" => position.set(Position::KEY_FUEL_CONSUMPTION, buf.read_unsigned_int()?),
            "AV1" => position.set(format!("{}1", Position::PREFIX_ADC), buf.read_unsigned_short()?),
            "CD" => position.set(Position::KEY_ICCID, read_string(buf)?),
            "EO" => position.set(Position::KEY_ODOMETER, units::meters_from_miles(buf.read_unsigned_int()? as f64)),
            "EH" => position.set(Position::KEY_HOURS, buf.read_unsigned_int()? * 360000),
            "ZO4" => position.set(Position::KEY_THROTTLE, buf.read_unsigned_byte()? as f64 * 0.4),
            "ZO6" => position.set(Position::KEY_OBD_SPEED, buf.read_unsigned_byte()? as f64 * 0.805),
            "ZO9" => position.set(Position::KEY_ENGINE_LOAD, buf.read_unsigned_byte()? as f64 * 0.5),
            "ZO10" => position.set(Position::KEY_FUEL, buf.read_unsigned_byte()? as f64 * 0.5),
            "ZO14" => position.set(Position::KEY_COOLANT_TEMP, buf.read_unsigned_byte()?),
            "ZH2" => {
                let value = buf.read_unsigned_short()? as f64 * 16.428 / 3600.0;
                position.set(Position::KEY_FUEL_CONSUMPTION, value);
            }
            "ZH3" => position.set(Position::KEY_RPM, buf.read_unsigned_short()? as f64 * 0.25),
            "ZL2" => position.set(Position::KEY_ODOMETER, buf.read_unsigned_int()? * 161),
            "ZL4" | "JL2" => position.set(Position::KEY_HOURS, buf.read_unsigned_int()? * 5 * 36000),
            "ZS1" | "JS1" => position.set(Position::KEY_VIN, read_string(buf)?),
            "JO4" => position.set(Position::KEY_ENGINE_LOAD, buf.read_unsigned_byte()?),
            "JO5" => position.set(Position::KEY_FUEL, buf.read_unsigned_byte()? as f64 * 0.4),
            "JO11" => position.set(Position::KEY_COOLANT_TEMP, buf.read_unsigned_byte()? - 40),
            "JH1" => position.set(Position::KEY_OBD_SPEED, buf.read_unsigned_short()? as f64 / 256.0),
            "JH2" => position.set(Position::KEY_RPM, buf.read_unsigned_short()? as f64 * 0.125),
            "JH3" | "JH4" | "JH5" | "JH6" | "JH7" => {
                let index = java::parse_int(java::substring_from(key, 2)?)? - 2;
                position.set(format!("axleWeight{index}"), buf.read_unsigned_short()? as f64 * 0.5);
            }
            "JH8" => position.set(Position::KEY_ODOMETER_SERVICE, buf.read_unsigned_short()? * 5),
            "JH11" => position.set(Position::KEY_FUEL_CONSUMPTION, buf.read_unsigned_short()? as f64 / 20.0),
            "JL1" => position.set(Position::KEY_FUEL_USED, buf.read_unsigned_int()? as f64 * 0.5),
            "JL3" => position.set(Position::KEY_ODOMETER, buf.read_unsigned_int()? * 1000),
            "JL4" => position.set(Position::KEY_FUEL_USED, buf.read_unsigned_int()? as f64 / 1000.0),
            "JS3" => position.set("driver1", read_string(buf)?),
            "JS4" => position.set("driver2", read_string(buf)?),
            "IN0" => position.set(Position::KEY_IGNITION, buf.read_unsigned_byte()? > 0),
            "IN1" | "IN2" | "IN3" => {
                let index = java::char_at(key, 2)?;
                position.set(format!("{}{index}", Position::PREFIX_IN), buf.read_unsigned_byte()? > 0);
            }
            "HA" => position.add_alarm((buf.read_unsigned_byte()? > 0).then_some(Position::ALARM_ACCELERATION)),
            "HB" => position.add_alarm((buf.read_unsigned_byte()? > 0).then_some(Position::ALARM_BRAKING)),
            "HC" => position.add_alarm((buf.read_unsigned_byte()? > 0).then_some(Position::ALARM_CORNERING)),
            // rxlev, engine load, mil status, pending code status, intake air temperature,
            // manifold absolute pressure
            "RL" | "EL" | "ML" | "PD" | "IA" | "MP" => buf.skip_bytes(1)?,
            // brake stroke, warning indicator, abs control, parking brake and cruise control status,
            // accelerator pedal position, engine oil and boost pressure, intake temperature,
            // brake application, primary and secondary pressure
            "ZO1" | "ZO2" | "ZO3" | "ZO5" | "ZO7" | "ZO8" | "ZO11" | "ZO12" | "ZO13" | "ZO15" | "ZO16" | "ZO17" => {
                buf.skip_bytes(1)?;
            }
            // pedals, power takeoff device, accelerator pedal position, fms vehicle interface,
            // driver 2, driver 1, drivers, system information, pto engaged
            "JO1" | "JO2" | "JO3" | "JO6" | "JO7" | "JO8" | "JO9" | "JO10" | "JO12" => buf.skip_bytes(1)?,
            // mass air flow rate, max speed between reports, cargo weight, tachograph speed,
            // ambient air temperature, fuel economy
            "MF" | "SM" | "ZH1" | "JH9" | "JH10" | "JH12" => buf.skip_bytes(2)?,
            // fuel used (natural gas), vehicle hours, cruise control distance, excessive idling time and fuel,
            // pto time and fuel
            "ZL1" | "ZL3" | "JN1" | "JN2" | "JN3" | "JN4" | "JN5" => buf.skip_bytes(4)?,
            "CM" | "ME" => buf.skip_bytes(8)?, // imsi, imei
            "GN" => buf.skip_bytes(60)?,       // g sensor data
            "GV" => buf.skip_bytes(6)?,        // maximum g force
            // format string, gsm neighbor cell info, google link, mac address, fms version supported
            "CI" | "NC" | "GL" | "MA" | "JS2" => {
                read_string(buf)?;
            }
            _ => {}
        }
    }

    let known_cell = tower.cell_id.is_some_and(|id| id != 0);
    set_network(position, tower, known_cell);
    Ok(())
}

fn decode_info(ctx: &mut Context, sentence: &str) -> Decoded {
    let mut position = Position::new(ctx.protocol());
    // No device is set yet, so this has no effect, as in Java.
    ctx.last_location(&mut position, None);

    let session = if sentence.starts_with("$INFO") {
        let mut parser = Parser::new(&PATTERN_INFO, sentence);
        if !parser.matches() {
            return Ok(None);
        }

        let session = ctx.device_session(&[parser.next_str()?])?;

        position.set("model", parser.next());
        position.set(Position::KEY_VERSION_FW, parser.next());
        position.set(Position::KEY_POWER, parser.next_int_or(0)? as f64 / 10.0);
        position.set(Position::KEY_BATTERY, parser.next_int_or(0)? as f64 / 10.0);
        position.set(Position::KEY_SATELLITES, parser.next_int()?);
        position.set(Position::KEY_RSSI, parser.next_int()?);

        session
    } else {
        let session = ctx.existing_session()?;
        position.set(Position::KEY_RESULT, sentence);
        session
    };

    let Some(session) = session else { return Ok(None) };
    position.set_device_id(session.device_id);
    Ok(Some(vec![position]))
}

fn decode_photo(ctx: &mut Context, session: &DeviceSession, buf: &mut ByteBuf, id: i64) -> Decoded {
    let time = buf.read_unsigned_int()?;
    let index = buf.read_unsigned_byte()?;
    let count = buf.read_unsigned_byte()?;

    if ctx.media_buffer().is_none() {
        ctx.new_media_buffer();
    }
    let length = buf.read_unsigned_short()?;
    ctx.append_media(&buf.read_bytes(length)?)?;

    if index != count - 1 {
        return Ok(None);
    }

    let mut position = ctx.new_position(session);
    ctx.last_location(&mut position, Date::from_seconds(time));
    position.set(Position::KEY_IMAGE, ctx.write_media_buffer(&id.to_string(), "jpg")?);
    Ok(Some(vec![position]))
}

impl AtrackDecoder {
    fn decode_text(&self, ctx: &mut Context, sentence: &str) -> Decoded {
        let mut position_index = None;
        for _ in 0..5 {
            let start = position_index.map_or(0, |index: usize| index + 1);
            position_index = sentence[start..].find(',').map(|offset| start + offset);
        }
        let position_index = position_index.context("missing header")?;

        let headers = java::split(&sentence[..position_index], ",");
        let id = java::parse_long(java::at(&headers, 2)?)?;
        let index = java::parse_int(java::at(&headers, 3)?)?;

        let Some(session) = ctx.device_session(&[java::at(&headers, 4)?])? else { return Ok(None) };

        send_response(ctx, id, index);

        let mut positions = Vec::new();
        for line in java::split(&sentence[position_index + 1..], "\r\n") {
            positions.extend(self.decode_text_line(ctx, &session, line)?);
        }
        Ok(Some(positions))
    }

    fn decode_text_line(&self, ctx: &Context, session: &DeviceSession, sentence: &str) -> Result<Option<Position>> {
        let mut parser = Parser::new(&PATTERN, sentence);
        if !parser.matches() {
            return Ok(None);
        }

        let mut position = ctx.new_position(session);
        position.set_valid(true);

        let time = parser.next_str()?;
        if time.len() >= 14 {
            position.set_time(DATE_FORMAT.parse(time)?);
        } else {
            position.set_time(Date::from_seconds(java::parse_long(time)?));
        }

        position.set_longitude(parser.next_int_or(0)? as f64 / 1000000.0)?;
        position.set_latitude(parser.next_int_or(0)? as f64 / 1000000.0)?;
        position.set_course(parser.next_int_or(0)? as f64);

        position.set(Position::KEY_EVENT, parser.next_int()?);
        position.set(Position::KEY_ODOMETER, parser.next_double_or(0.0)? * 100.0);
        position.set(Position::KEY_HDOP, parser.next_int_or(0)? as f64 / 10.0);
        position.set(Position::KEY_INPUT, parser.next_int()?);

        position.set_speed(units::knots_from_kph(parser.next_int_or(0)? as f64));

        position.set(Position::KEY_OUTPUT, parser.next_int()?);
        position.set(format!("{}1", Position::PREFIX_ADC), parser.next_int()?);

        if parser.has_next() {
            position.set(Position::KEY_DRIVER_UNIQUE_ID, parser.next());
        }

        position.set(format!("{}1", Position::PREFIX_TEMP), parser.next_int()?);
        position.set(format!("{}2", Position::PREFIX_TEMP), parser.next_int()?);

        if self.custom {
            let mut data = parser.next_str()?;
            let form = match &self.form {
                Some(form) => form,
                None => {
                    let (form, rest) = data.split_once(',').context("missing format string")?;
                    data = rest;
                    java::substring_from(form, 3)? // %CI
                }
            };
            read_text_custom_data(&mut position, data, form, self.frame_mask)?;
        }

        Ok(Some(position))
    }

    fn decode_binary(&self, ctx: &Context, session: &DeviceSession, buf: &mut ByteBuf) -> Decoded {
        let mut positions = Vec::new();

        while buf.readable_bytes() >= MIN_DATA_LENGTH {
            let mut position = ctx.new_position(session);

            if self.long_date {
                let builder = DateBuilder::new()
                    .set_date(buf.read_unsigned_short()?, buf.read_unsigned_byte()?, buf.read_unsigned_byte()?)
                    .set_time(buf.read_unsigned_byte()?, buf.read_unsigned_byte()?, buf.read_unsigned_byte()?);
                position.set_time(builder.get_date());
                buf.skip_bytes(7 + 7)?;
            } else {
                position.set_fix_time(Date::from_seconds(buf.read_unsigned_int()?));
                position.set_device_time(Date::from_seconds(buf.read_unsigned_int()?));
                buf.read_unsigned_int()?; // send time
            }

            position.set_valid(true);
            position.set_longitude(buf.read_int()? as f64 / 1000000.0)?;
            position.set_latitude(buf.read_int()? as f64 / 1000000.0)?;
            position.set_course(buf.read_unsigned_short()? as f64);

            let kind = buf.read_unsigned_byte()?;
            position.set(Position::KEY_TYPE, kind);
            position.add_alarm(self.alarm_map.get(&kind).map(String::as_str));

            position.set(Position::KEY_ODOMETER, buf.read_unsigned_int()? * 100);
            position.set(Position::KEY_HDOP, buf.read_unsigned_short()? as f64 / 10.0);
            position.set(Position::KEY_INPUT, buf.read_unsigned_byte()?);

            position.set_speed(units::knots_from_kph(buf.read_unsigned_short()? as f64));

            position.set(Position::KEY_OUTPUT, buf.read_unsigned_byte()?);
            position.set(format!("{}1", Position::PREFIX_ADC), buf.read_unsigned_short()? as f64 / 1000.0);

            position.set(Position::KEY_DRIVER_UNIQUE_ID, read_string(buf)?);

            position.set(format!("{}1", Position::PREFIX_TEMP), buf.read_short()? as f64 / 10.0);
            position.set(format!("{}2", Position::PREFIX_TEMP), buf.read_short()? as f64 / 10.0);

            if let Some(message) = read_string(buf)? {
                let mut parser = Parser::new(&PATTERN_FULS, &message);
                if parser.find() {
                    parser.skip(2);
                    let radix = if self.decimal_fuel { 10 } else { 16 };
                    let value = java::parse_int_radix(parser.next_str()?, radix)?;
                    position.set(Position::KEY_FUEL, value as f64 / 10.0);
                } else {
                    position.set("message", message);
                }
            }

            if self.custom {
                match &self.form {
                    Some(form) => read_binary_custom_data(&mut position, buf, form)?,
                    None => {
                        let form = read_string(buf)?.context("missing format string")?;
                        let form = java::substring_from(trim(&form), 3)?; // %CI
                        read_binary_custom_data(&mut position, buf, form)?;
                    }
                }
            }

            positions.push(position);
        }

        Ok(Some(positions))
    }
}

impl ProtocolDecoder for AtrackDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;
        let start = buf.reader_index();

        if buf.get_unsigned_short(start)? == MSG_KEEPALIVE {
            ctx.write(buf); // keep-alive message
            return Ok(None);
        }
        if buf.get_byte(start)? == b'$' as i32 {
            return decode_info(ctx, trim(&buf.to_ascii()));
        }
        if buf.get_byte(start + 2)? == b',' as i32 {
            return self.decode_text(ctx, trim(&buf.to_ascii()));
        }

        let prefix = buf.read_string(2)?;
        buf.read_unsigned_short()?; // checksum
        buf.read_unsigned_short()?; // length
        let index = buf.read_unsigned_short()?;

        let id = buf.read_long()?;
        let Some(session) = ctx.device_session(&[&id.to_string()])? else { return Ok(None) };

        send_response(ctx, id, index);

        if prefix == "@R" {
            decode_photo(ctx, &session, &mut buf, id)
        } else {
            self.decode_binary(ctx, &session, &mut buf)
        }
    }

    fn configure(&mut self, setting: &str, value: &Value) -> Result<()> {
        match setting {
            "setLongDate" => self.long_date = value.as_bool().unwrap_or_default(),
            "setCustom" => self.custom = value.as_bool().unwrap_or_default(),
            "setFrameMask" => self.frame_mask = value.as_i32().unwrap_or_default(),
            "setForm" => self.form = value.as_str().map(str::to_owned),
            _ => bail!("no setting {setting}"),
        }
        Ok(())
    }
}

fleet_core::protocol_test!("atrack", |pipeline, class, _args| match class {
    "AtrackFrameDecoder" => {
        pipeline.frame(AtrackFrameDecoder);
    }
    "AtrackProtocolEncoder" => {
        pipeline.encoder(AtrackEncoder);
    }
    "AtrackProtocolDecoder" => {
        pipeline.decoder(AtrackDecoder::default());
    }
    other => panic!("{other}"),
});
