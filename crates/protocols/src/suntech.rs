// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2013 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::config::Key;
use fleet_core::frame::MAX_FRAME_LENGTH_LARGE;
use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("suntech")
        .data_commands(&[
            Command::TYPE_OUTPUT_CONTROL,
            Command::TYPE_REBOOT_DEVICE,
            Command::TYPE_POSITION_SINGLE,
            Command::TYPE_ENGINE_STOP,
            Command::TYPE_ENGINE_RESUME,
            Command::TYPE_ALARM_ARM,
            Command::TYPE_ALARM_DISARM,
        ])
        .tcp(|pipeline, _config| {
            pipeline
                .frame(SuntechFrameDecoder)
                .string_encoder()
                .encoder(SuntechEncoder)
                .decoder(SuntechDecoder::default());
        })
}

struct SuntechFrameDecoder;

impl FrameDecoder for SuntechFrameDecoder {
    fn decode(&mut self, _ctx: &mut Context, buf: &mut ByteBuf) -> Result<Option<ByteBuf>> {
        let start = buf.reader_index();
        if buf.get_byte(start)? == 0x02 {
            let length = 1 + 2 + buf.get_short(start + 1)? + 1;
            if buf.readable_bytes() >= length {
                return buf.read_slice(length).map(Some);
            }
        } else if buf.get_byte(start + 1)? == 0 {
            let length = 1 + 2 + buf.get_short(start + 1)?;
            if buf.readable_bytes() >= length {
                return buf.read_slice(length).map(Some);
            }
        } else {
            // A carriage return ends the message, unless a line feed follows it.
            let mut delimiter = buf.index_of(start, buf.writer_index(), b'\r');
            while delimiter > 0 {
                if delimiter + 1 < buf.writer_index() && buf.get_byte(delimiter + 1)? == b'\n' as i32 {
                    delimiter = buf.index_of(delimiter + 1, buf.writer_index(), b'\r');
                } else {
                    let frame = buf.read_slice(delimiter - start)?;
                    buf.skip_bytes(1)?; // delimiter
                    return Ok(Some(frame));
                }
            }
        }
        Ok(None)
    }
}

static DATE_FORMAT: LazyLock<DateFormat> =
    LazyLock::new(|| DateFormat::new("yyyyMMddHH:mm:ss").with_zone(TimeZone::UTC));

/// What the encoder needs to know about the device's messages.
#[derive(Default)]
struct DeviceFormat {
    universal: bool,
    prefix: Option<String>,
}

#[derive(Default)]
struct SuntechDecoder {
    protocol_type: i32,
    hbm: i32,
    include_adc: bool,
    include_rpm: bool,
    include_temp: bool,
    crash: Option<ByteBuf>,
}

/// The fields of a text message, read in order.
struct Fields<'a> {
    values: Vec<&'a str>,
    index: i32,
}

impl<'a> Fields<'a> {
    fn new(text: &'a str) -> Self {
        Self { values: text.split(';').collect(), index: 0 }
    }

    fn peek(&self) -> Result<&'a str> {
        java::at(&self.values, self.index)
    }

    fn next(&mut self) -> Result<&'a str> {
        let value = self.peek()?;
        self.index += 1;
        Ok(value)
    }

    fn skip(&mut self, count: i32) {
        self.index += count;
    }

    fn next_int(&mut self) -> Result<i32> {
        java::parse_int(self.next()?)
    }

    fn next_hex(&mut self) -> Result<i32> {
        java::parse_int_radix(self.next()?, 16)
    }

    fn next_double(&mut self) -> Result<f64> {
        java::parse_double(self.next()?)
    }

    /// Date and time in two fields.
    fn next_time(&mut self) -> Result<Date> {
        let date = self.next()?;
        DATE_FORMAT.parse(&format!("{date}{}", self.next()?))
    }

    /// Negative after skipping past the end.
    fn remaining(&self) -> i32 {
        self.values.len() as i32 - self.index
    }

    /// Everything that is left, with its separators.
    fn rest(&self) -> Result<String> {
        Ok(self.values.get(self.index as usize..).context("no fields left")?.join(";"))
    }
}

fn decode_emergency(value: i32) -> Option<&'static str> {
    match value {
        1 => Some(Position::ALARM_SOS),
        2 => Some(Position::ALARM_PARKING),
        3 => Some(Position::ALARM_POWER_CUT),
        5 | 6 => Some(Position::ALARM_DOOR),
        7 => Some(Position::ALARM_MOVEMENT),
        8 => Some(Position::ALARM_VIBRATION),
        _ => None,
    }
}

fn decode_alert(value: i32) -> Option<&'static str> {
    match value {
        1 => Some(Position::ALARM_OVERSPEED),
        5 => Some(Position::ALARM_GEOFENCE_EXIT),
        6 => Some(Position::ALARM_GEOFENCE_ENTER),
        14 => Some(Position::ALARM_LOW_BATTERY),
        15 => Some(Position::ALARM_VIBRATION),
        16 => Some(Position::ALARM_ACCIDENT),
        40 => Some(Position::ALARM_POWER_RESTORED),
        41 => Some(Position::ALARM_POWER_CUT),
        42 => Some(Position::ALARM_SOS),
        46 => Some(Position::ALARM_ACCELERATION),
        47 => Some(Position::ALARM_BRAKING),
        50 => Some(Position::ALARM_JAMMING),
        132 => Some(Position::ALARM_DOOR),
        _ => None,
    }
}

/// Java `trim()`: removes control characters too.
fn trim(text: &str) -> &str {
    text.trim_matches(|c: char| c <= ' ')
}

fn decode_serial_data(position: &mut Position, fields: &mut Fields<'_>) -> Result<()> {
    let mut remaining = fields.next_int()?;
    let mut total_fuel = 0.0;
    while remaining > 0 {
        let attribute = fields.next()?;
        if attribute.starts_with("CabAVL") {
            let data = java::split(attribute, ",");
            for (index, key) in [(2, "fuel1"), (3, "fuel2")] {
                let fuel = java::parse_double(java::at(&data, index)?)?;
                if fuel > 0.0 {
                    total_fuel += fuel;
                    position.set(key, fuel);
                }
            }
        } else if attribute.starts_with("GTSL") {
            position.set(Position::KEY_DRIVER_UNIQUE_ID, java::at(&java::split(attribute, "|"), 4)?);
        } else if attribute.contains('=') {
            let pair = java::split(attribute, "=");
            if let [name, value, ..] = pair[..] {
                let value = trim(value);
                let value = value.split_once('.').map_or(value, |(whole, _)| whole);
                match java::char_at(name, 0)? {
                    't' => {
                        let key = format!("{}{}", Position::PREFIX_TEMP, java::char_at(name, 2)?);
                        position.set(key, java::parse_int_radix(value, 16)?);
                    }
                    'N' => {
                        let fuel = java::parse_int_radix(value, 16)?;
                        total_fuel += fuel as f64;
                        position.set(format!("fuel{}", java::char_at(name, 2)?), fuel);
                    }
                    'Q' => position.set("drivingQuality", java::parse_int_radix(value, 16)?),
                    _ => {}
                }
            }
        } else {
            position.set("serial", trim(attribute));
        }
        remaining -= java::len(attribute) + 1;
    }
    if total_fuel > 0.0 {
        position.set(Position::KEY_FUEL, total_fuel);
    }
    fields.skip(1); // checksum
    Ok(())
}

fn decode_4(ctx: &mut Context, mut fields: Fields<'_>) -> Decoded {
    let kind = java::substring_from(fields.next()?, 5)?;

    if !matches!(kind, "STT" | "ALT") {
        return Ok(None);
    }

    let Some(session) = ctx.device_session(&[fields.next()?])? else { return Ok(None) };
    let mut position = ctx.new_position(&session);
    position.set(Position::KEY_TYPE, kind);

    position.set(Position::KEY_VERSION_FW, fields.next()?);
    let model = fields.next_int()?;
    if model == 41 {
        fields.skip(1); // variant
    }

    let mut network = Network::new();

    for i in 0..7 {
        let cid = fields.next_int()?;
        let mcc = fields.next_int()?;
        let mnc = fields.next_int()?;
        let (first, second) = (fields.next_int()?, fields.next_int()?);
        let (lac, rssi) = if i == 0 { (second, first) } else { (first, second) };
        fields.skip(1); // timing advance
        if cid > 0 {
            network.add_cell_tower(CellTower::with_signal(mcc, mnc, lac, cid as i64, rssi));
        }
    }

    position.set_network(network);

    position.set(Position::KEY_BATTERY, fields.next_double()?);
    position.set(Position::KEY_ARCHIVE, (fields.next()? == "0").then_some(true));
    position.set(Position::KEY_INDEX, fields.next_int()?);
    position.set(Position::KEY_STATUS, fields.next_int()?);

    if java::len(fields.peek()?) == 3 {
        fields.skip(1); // collaborative network
    }

    if model == 41 {
        fields.skip(1); // collaborative network
        fields.skip(1); // temperature
        position.set(Position::KEY_MOTION, fields.next_int()? == 2);
    }

    if fields.peek()?.is_empty() {
        ctx.last_location(&mut position, None);
    } else {
        position.set_time(fields.next_time()?);

        position.set_latitude(fields.next_double()?)?;
        position.set_longitude(fields.next_double()?)?;
        position.set_speed(units::knots_from_kph(fields.next_double()?));
        position.set_course(fields.next_double()?);

        position.set(Position::KEY_SATELLITES, fields.next_int()?);

        position.set_valid(fields.next()? == "1");
    }

    Ok(Some(vec![position]))
}

fn decode_universal(ctx: &mut Context, mut fields: Fields<'_>) -> Decoded {
    let kind = fields.next()?;

    if !matches!(kind, "STT" | "ALT" | "BLE" | "RES" | "UEX") {
        return Ok(None);
    }

    let Some(session) = ctx.device_session(&[fields.next()?])? else { return Ok(None) };
    let mut position = ctx.new_position(&session);
    position.set(Position::KEY_TYPE, kind);

    if kind == "RES" {
        ctx.last_location(&mut position, None);
        position.set(Position::KEY_RESULT, fields.rest()?);
        return Ok(Some(vec![position]));
    }

    let mask = if kind == "BLE" { 0b1100000110110 } else { fields.next_hex()? };

    if bits::check(mask, 1) {
        fields.skip(1); // model
    }

    if bits::check(mask, 2) {
        position.set(Position::KEY_VERSION_FW, fields.next()?);
    }

    if bits::check(mask, 3) && fields.next()? == "0" {
        position.set(Position::KEY_ARCHIVE, true);
    }

    if bits::check(mask, 4) && bits::check(mask, 5) {
        position.set_time(fields.next_time()?);
    }

    let mut cell_tower = CellTower::default();
    if bits::check(mask, 6) {
        cell_tower.cell_id = Some(java::parse_long_radix(fields.next()?, 16)?);
    }
    if bits::check(mask, 7) {
        cell_tower.mobile_country_code = Some(fields.next_int()?);
    }
    if bits::check(mask, 8) {
        cell_tower.mobile_network_code = Some(fields.next_int()?);
    }
    if bits::check(mask, 9) {
        cell_tower.location_area_code = Some(fields.next_hex()?);
    }
    if cell_tower.cell_id.is_some() {
        position.set_network(Network::from(cell_tower));
    }

    if bits::check(mask, 10) {
        position.set(Position::KEY_RSSI, fields.next_int()?);
    }

    if bits::check(mask, 11) {
        position.set_latitude(fields.next_double()?)?;
    }

    if bits::check(mask, 12) {
        position.set_longitude(fields.next_double()?)?;
    }

    if kind == "BLE" {
        decode_tags(&mut position, &mut fields)?;
    } else {
        decode_universal_status(&mut position, kind, mask, &mut fields)?;
    }

    Ok(Some(vec![position]))
}

fn decode_tags(position: &mut Position, fields: &mut Fields<'_>) -> Result<()> {
    position.set_valid(true);

    let count = fields.next_int()?;
    for i in 1..=count {
        position.set(format!("tag{i}Rssi"), fields.next_int()?);
        fields.skip(1); // rssi min
        fields.skip(1); // rssi max
        position.set(format!("tag{i}Id"), fields.next()?);
        position.set(format!("tag{i}Samples"), fields.next_int()?);
        position.set(format!("tag{i}Major"), fields.next_int()?);
        position.set(format!("tag{i}Minor"), fields.next_int()?);
    }
    Ok(())
}

fn decode_universal_status(position: &mut Position, kind: &str, mask: i32, fields: &mut Fields<'_>) -> Result<()> {
    if bits::check(mask, 13) {
        position.set_speed(units::knots_from_kph(fields.next_double()?));
    }

    if bits::check(mask, 14) {
        position.set_course(fields.next_double()?);
    }

    if bits::check(mask, 15) {
        position.set(Position::KEY_SATELLITES, fields.next_int()?);
    }

    if bits::check(mask, 16) {
        position.set_valid(fields.next()? == "1");
    }

    if bits::check(mask, 17) {
        let input = fields.next_int()?;
        position.set(Position::KEY_IGNITION, bits::check(input, 0));
        position.set(Position::KEY_INPUT, input);
    }

    if bits::check(mask, 18) {
        position.set(Position::KEY_OUTPUT, fields.next_int()?);
    }

    match kind {
        "ALT" => {
            if bits::check(mask, 19) {
                position.add_alarm(decode_alert(fields.next_int()?));
            }
            if bits::check(mask, 20) {
                position.set("alertModifier", fields.next()?);
            }
            if bits::check(mask, 21) {
                position.set("alertData", fields.next()?);
            }
        }
        "UEX" => decode_serial_data(position, fields)?,
        _ => {
            if bits::check(mask, 19) {
                position.set("mode", fields.next_int()?);
            }
            if bits::check(mask, 20) {
                position.set("reason", fields.next_int()?);
            }
            if bits::check(mask, 21) {
                position.set(Position::KEY_INDEX, fields.next_int()?);
            }
        }
    }

    if bits::check(mask, 22) {
        fields.skip(1); // reserved
    }

    if bits::check(mask, 23) && kind != "UEX" {
        let assign_mask = fields.next_hex()?;
        for i in 0..=30 {
            if bits::check(assign_mask, i) {
                position.set(format!("{}{}", Position::PREFIX_IO, i + 1), fields.next()?);
            }
        }
    }

    let mut assign_index = 1;
    while fields.remaining() > 0 {
        position.set(format!("assign{assign_index}"), fields.next()?);
        assign_index += 1;
    }
    Ok(())
}

/// Year, month, day, hour, minute and second in one byte each.
fn read_time(buf: &mut ByteBuf) -> Result<Date> {
    let mut read = || buf.read_unsigned_byte();
    Ok(DateBuilder::new().set_date(read()?, read()?, read()?).set_time(read()?, read()?, read()?).get_date())
}

fn decode_binary(ctx: &mut Context, buf: &mut ByteBuf) -> Decoded {
    let kind = buf.read_unsigned_byte()?;
    buf.read_unsigned_short()?; // length

    let Some(session) = ctx.device_session(&[&buf.read_hex(5)?])? else { return Ok(None) };
    let mut position = ctx.new_position(&session);

    let mask = buf.read_unsigned_medium()?;

    if bits::check(mask, 1) {
        buf.read_unsigned_byte()?; // model
    }

    if bits::check(mask, 2) {
        let [major, minor, patch] = [buf.read_unsigned_byte()?, buf.read_unsigned_byte()?, buf.read_unsigned_byte()?];
        position.set(Position::KEY_VERSION_FW, format!("{major}.{minor}.{patch}"));
    }

    if bits::check(mask, 3) && buf.read_unsigned_byte()? == 0 {
        position.set(Position::KEY_ARCHIVE, true);
    }

    if bits::check(mask, 4) && bits::check(mask, 5) {
        position.set_time(read_time(buf)?);
    }

    if bits::check(mask, 6) {
        buf.read_unsigned_int()?; // cell
    }

    if bits::check(mask, 7) {
        buf.read_unsigned_short()?; // mcc
    }

    if bits::check(mask, 8) {
        buf.read_unsigned_short()?; // mnc
    }

    if bits::check(mask, 9) {
        buf.read_unsigned_short()?; // lac
    }

    if bits::check(mask, 10) {
        position.set(Position::KEY_RSSI, buf.read_unsigned_byte()?);
    }

    if bits::check(mask, 11) {
        position.set_latitude(buf.read_signed_magnitude_int()? as f64 / 1000000.0)?;
    }

    if bits::check(mask, 12) {
        position.set_longitude(buf.read_signed_magnitude_int()? as f64 / 1000000.0)?;
    }

    if bits::check(mask, 13) {
        position.set_speed(units::knots_from_kph(buf.read_unsigned_short()? as f64 / 100.0));
    }

    if bits::check(mask, 14) {
        position.set_course(buf.read_unsigned_short()? as f64 / 100.0);
    }

    if bits::check(mask, 15) {
        position.set(Position::KEY_SATELLITES, buf.read_unsigned_byte()?);
    }

    if bits::check(mask, 16) {
        position.set_valid(buf.read_unsigned_byte()? > 0);
    }

    if bits::check(mask, 17) {
        let input = buf.read_unsigned_byte()?;
        position.set(Position::KEY_IGNITION, bits::check(input, 0));
        position.set(Position::KEY_INPUT, input);
    }

    if bits::check(mask, 18) {
        position.set(Position::KEY_OUTPUT, buf.read_unsigned_byte()?);
    }

    let mut alert_id = 0;
    if bits::check(mask, 19) {
        alert_id = buf.read_unsigned_byte()?;
        if kind == 0x82 {
            position.add_alarm(decode_alert(alert_id));
        }
    }

    if bits::check(mask, 20) {
        buf.read_unsigned_short()?; // alert modifier
    }

    if bits::check(mask, 21) && alert_id == 59 {
        position.set(Position::KEY_DRIVER_UNIQUE_ID, buf.read_hex(8)?);
    }

    Ok(Some(vec![position]))
}

fn decode_travel_report(ctx: &mut Context, fields: Fields<'_>) -> Decoded {
    let Some(session) = ctx.device_session(&[java::at(&fields.values, 1)?])? else { return Ok(None) };
    let mut position = ctx.new_position(&session);

    ctx.last_location(&mut position, None);

    position.set(Position::KEY_DRIVER_UNIQUE_ID, fields.values.last().copied());

    Ok(Some(vec![position]))
}

/// The four seconds around a crash, with 100 acceleration samples each.
fn decode_crash(ctx: &Context, session: &DeviceSession, crash: &mut ByteBuf) -> Result<Vec<Position>> {
    let crash_time = read_time(crash)?;

    let mut positions = Vec::new();
    for offset in [-3000, -2000, -1000, 1000] {
        let mut position = ctx.new_position(session);

        position.set_valid(true);
        position.set_time(crash_time.plus_millis(offset));
        position.set_latitude(crash.read_int_le()? as f64 / 10000000.0)?;
        position.set_longitude(crash.read_int_le()? as f64 / 10000000.0)?;
        position.set_speed(units::knots_from_kph(crash.read_unsigned_short()? as f64 / 100.0));
        position.set_course(crash.read_unsigned_short()? as f64 / 100.0);

        let mut samples = Vec::with_capacity(100);
        for _ in 0..100 {
            let [x, y, z] = [crash.read_short_le()?, crash.read_short_le()?, crash.read_short_le()?];
            samples.push(format!("[{x},{y},{z}]"));
        }
        position.set(Position::KEY_G_SENSOR, format!("[{}]", samples.join(",")));

        positions.push(position);
    }
    Ok(positions)
}

impl SuntechDecoder {
    fn protocol_type(&self, ctx: &Context, device_id: i64) -> Result<i32> {
        int_setting(ctx, &keys::PROTOCOL_TYPE, device_id, self.protocol_type)
    }

    fn hbm(&self, ctx: &Context, device_id: i64) -> Result<i32> {
        int_setting(ctx, &keys::PROTOCOL_HBM, device_id, self.hbm)
    }

    fn decode_9(&self, ctx: &mut Context, mut fields: Fields<'_>) -> Decoded {
        fields.skip(1);

        let kind = fields.next()?;

        if !matches!(kind, "Location" | "Emergency" | "Alert") {
            return Ok(None);
        }

        let Some(session) = ctx.device_session(&[fields.next()?])? else { return Ok(None) };
        let mut position = ctx.new_position(&session);
        let protocol_type = self.protocol_type(ctx, session.device_id)?;

        if matches!(kind, "Emergency" | "Alert") {
            position.add_alarm(Position::ALARM_GENERAL);
        }

        if kind != "Alert" || protocol_type == 0 {
            position.set(Position::KEY_VERSION_FW, fields.next()?);
        }

        position.set_time(fields.next_time()?);

        if protocol_type == 1 {
            fields.skip(1); // cell
        }

        position.set_latitude(fields.next_double()?)?;
        position.set_longitude(fields.next_double()?)?;
        position.set_speed(units::knots_from_kph(fields.next_double()?));
        position.set_course(fields.next_double()?);

        position.set_valid(fields.next()? == "1");

        if protocol_type == 1 {
            position.set(Position::KEY_ODOMETER, fields.next_int()?);
        }

        Ok(Some(vec![position]))
    }

    fn decode_2356(&self, ctx: &mut Context, protocol: &str, mut fields: Fields<'_>) -> Decoded {
        let kind = java::substring_from(fields.next()?, 5)?;

        let result = fields.peek()? == "Res";
        if result {
            fields.skip(1);
        }

        let Some(session) = ctx.device_session(&[fields.next()?])? else { return Ok(None) };
        let mut position = ctx.new_position(&session);
        position.set(Position::KEY_TYPE, kind);

        if result {
            ctx.last_location(&mut position, None);
            position.set(Position::KEY_RESULT, fields.rest()?);
            return Ok(Some(vec![position]));
        }

        if !matches!(kind, "STT" | "EMG" | "EVT" | "ALT" | "UEX") {
            return Ok(None);
        }

        if protocol.starts_with("ST3") || protocol == "ST500" || protocol == "ST600" {
            fields.skip(1); // model
        }

        position.set(Position::KEY_VERSION_FW, fields.next()?);

        position.set_time(fields.next_time()?);

        if protocol != "ST500" {
            let cid = java::parse_long_radix(fields.next()?, 16)?;
            if protocol == "ST600" {
                position.set_network(Network::from(CellTower::with_signal(
                    fields.next_int()?,
                    fields.next_int()?,
                    fields.next_hex()?,
                    cid,
                    fields.next_int()?,
                )));
            }
        }

        position.set_latitude(fields.next_double()?)?;
        position.set_longitude(fields.next_double()?)?;
        position.set_speed(units::knots_from_kph(fields.next_double()?));
        position.set_course(fields.next_double()?);

        position.set(Position::KEY_SATELLITES, fields.next_int()?);

        position.set_valid(fields.next()? == "1");

        position.set(Position::KEY_ODOMETER, fields.next_int()?);
        position.set(Position::KEY_POWER, fields.next_double()?);

        let io: Vec<bool> = fields.next()?.chars().map(|c| c == '1').collect();
        if let [ignition, in1, in2, in3, out1, out2, ..] = io[..] {
            position.set(Position::KEY_IGNITION, ignition);
            position.set(format!("{}1", Position::PREFIX_IN), in1);
            position.set(format!("{}2", Position::PREFIX_IN), in2);
            position.set(format!("{}3", Position::PREFIX_IN), in3);
            position.set(format!("{}1", Position::PREFIX_OUT), out1);
            position.set(format!("{}2", Position::PREFIX_OUT), out2);
        }

        match kind {
            "STT" => {
                position.set(Position::KEY_STATUS, fields.next_int()?);
                position.set(Position::KEY_INDEX, fields.next_int()?);
            }
            "EMG" => position.add_alarm(decode_emergency(fields.next_int()?)),
            "EVT" => position.set(Position::KEY_EVENT, fields.next_int()?),
            "ALT" => position.add_alarm(decode_alert(fields.next_int()?)),
            _ => decode_serial_data(&mut position, &mut fields)?, // UEX
        }

        let hbm = self.hbm(ctx, session.device_id)?;
        if hbm >= 1 {
            self.decode_hbm(ctx, hbm, &mut position, &mut fields)?;
        }

        Ok(Some(vec![position]))
    }

    /// Optional fields at the end of a message.
    fn decode_hbm(&self, ctx: &Context, hbm: i32, position: &mut Position, fields: &mut Fields<'_>) -> Result<()> {
        let device_id = position.device_id;

        if fields.remaining() > 0 {
            position.set(Position::KEY_HOURS, units::ms_from_minutes(fields.next_int()? as i64));
        }

        if fields.remaining() > 0 {
            position.set(Position::KEY_BATTERY, fields.next_double()?);
        }

        if fields.remaining() > 0 && fields.next()? == "0" {
            position.set(Position::KEY_ARCHIVE, true);
        }

        if bool_setting(ctx, &keys::PROTOCOL_INCLUDE_ADC, device_id, self.include_adc) {
            for i in 1..=3 {
                if fields.remaining() > 0 {
                    let value = fields.next()?;
                    if !value.is_empty() {
                        position.set(format!("{}{i}", Position::PREFIX_ADC), java::parse_double(value)?);
                    }
                }
            }
        }

        if bool_setting(ctx, &keys::PROTOCOL_INCLUDE_RPM, device_id, self.include_rpm) && fields.remaining() > 0 {
            position.set(Position::KEY_RPM, fields.next_int()?);
        }

        if fields.remaining() >= if hbm == 1 { 2 } else { 7 } {
            position.set(Position::KEY_DRIVER_UNIQUE_ID, fields.next()?);
            fields.skip(1); // registered
        }

        if bool_setting(ctx, &keys::PROTOCOL_INCLUDE_TEMPERATURE, device_id, self.include_temp) {
            for i in 1..=3 {
                let temperature = fields.next()?;
                let value = temperature.split_once(':').map_or(temperature, |(_, value)| value);
                if !value.is_empty() {
                    position.set(format!("{}{i}", Position::PREFIX_TEMP), java::parse_double(value)?);
                }
            }
        }

        if hbm >= 2 && fields.remaining() >= 5 {
            let cid = fields.next_int()?;
            let mcc = fields.next_int()?;
            let mnc = fields.next_int()?;
            let rssi = fields.next_int()?;
            let lac = fields.next_int()?;
            position.set_network(Network::from(CellTower::with_signal(mcc, mnc, lac, cid as i64, rssi)));
        }
        Ok(())
    }

    fn decode_zip(&self, ctx: &mut Context, buf: &mut ByteBuf) -> Decoded {
        buf.read_unsigned_byte()?; // header
        buf.read_unsigned_short()?; // length

        let kind = buf.read_unsigned_byte()?;
        if kind != 0x10 {
            return Ok(None);
        }

        let id = buf.read_hex(5)?;
        let Some(session) = ctx.device_session(&[java::substring(&id, 0, 9)?])? else { return Ok(None) };

        buf.read_unsigned_byte()?; // model
        buf.read_unsigned_short()?; // software version

        let mut position = ctx.new_position(&session);

        position.set_time(read_time(buf)?);

        buf.read_unsigned_short()?; // lac
        buf.read_unsigned_byte()?; // cid

        position.set_latitude(buf.read_unsigned_byte()? as f64 + bcd::read_integer(buf, 6)? as f64 / 1000000.0)?;
        position.set_longitude(buf.read_unsigned_byte()? as f64 + bcd::read_integer(buf, 6)? as f64 / 1000000.0)?;
        position.set_speed(buf.read_unsigned_short()? as f64 + bcd::read_integer(buf, 2)? as f64 / 100.0);
        position.set_course(buf.read_unsigned_short()? as f64 + bcd::read_integer(buf, 2)? as f64 / 100.0);

        let flags = buf.read_unsigned_byte()?;
        position.set_valid(bits::check(flags, 7));
        if bits::check(flags, 6) {
            position.set_latitude(-position.latitude)?;
        }
        if bits::check(flags, 5) {
            position.set_longitude(-position.longitude)?;
        }

        position.set(Position::KEY_ODOMETER, buf.read_unsigned_int()?);
        position.set(Position::KEY_POWER, buf.read_unsigned_byte()? as f64 + bcd::read_integer(buf, 2)? as f64 / 100.0);

        let io = buf.read_unsigned_byte()?;
        position.set(Position::KEY_IGNITION, bits::check(io, 0));
        for i in 1..=3 {
            position.set(format!("{}{i}", Position::PREFIX_IN), bits::check(io, i));
        }
        for i in 1..=2 {
            position.set(format!("{}{i}", Position::PREFIX_OUT), bits::check(io, i + 3));
        }

        position.set(Position::KEY_EVENT, buf.read_unsigned_byte()?);

        let hbm = self.hbm(ctx, session.device_id)?;

        if hbm == 1 {
            position.set(Position::KEY_HOURS, buf.read_unsigned_int()?);
            position.set(Position::KEY_BATTERY, buf.read_unsigned_short()?);
            position.set(Position::KEY_ARCHIVE, (buf.read_unsigned_byte()? == 0).then_some(true));
        }

        if hbm == 2 {
            let cid = buf.read_unsigned_short()?;
            let mcc = buf.read_unsigned_short()?;
            let mnc = buf.read_unsigned_byte()?;
            let rssi = buf.read_unsigned_short()?;
            let lac = buf.read_unsigned_short()?;
            position.set_network(Network::from(CellTower::with_signal(mcc, mnc, lac, cid as i64, rssi)));
            buf.read_unsigned_byte()?; // timing advance
        }

        buf.read_unsigned_byte()?; // footer

        Ok(Some(vec![position]))
    }

    fn decode_crash_report(&mut self, ctx: &mut Context, buf: &mut ByteBuf) -> Decoded {
        if buf.get_byte(buf.reader_index() + 3)? != b';' as i32 {
            return Ok(None);
        }

        let header = text::decode_latin1(&buf.read_bytes(23)?);
        let values = java::split(&header, ";");

        let Some(session) = ctx.device_session(&[java::at(&values, 1)?])? else { return Ok(None) };

        let current_index = java::parse_int(java::at(&values, 2)?)?;
        let total_index = java::parse_int(java::at(&values, 3)?)?;

        let part = buf.read_bytes(buf.readable_bytes() - 3)?;
        let crash = self.crash.get_or_insert_default();
        // A whole report is a tenth of this. A device that never sends the last part must not fill the memory.
        if crash.readable_bytes() + part.len() as i32 > MAX_FRAME_LENGTH_LARGE {
            bail!("crash report is too long");
        }
        crash.write_bytes(&part);

        if current_index != total_index {
            return Ok(None);
        }

        let positions = decode_crash(ctx, &session, crash)?;
        self.crash = None;
        Ok(Some(positions))
    }
}

fn int_setting(ctx: &Context, key: &Key, device_id: i64, default: i32) -> Result<i32> {
    match ctx.lookup(key, device_id) {
        Some(value) => value.as_i32().with_context(|| format!("invalid setting {}", key.name)),
        None => Ok(default),
    }
}

/// A setting whose name starts with the protocol's name.
fn bool_setting(ctx: &Context, key: &Key, device_id: i64, default: bool) -> bool {
    ctx.lookup(&key.with_prefix(ctx.protocol()), device_id).and_then(|value| value.as_bool()).unwrap_or(default)
}

impl ProtocolDecoder for SuntechDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;
        if buf.get_byte(buf.reader_index())? == 0x02 {
            return self.decode_zip(ctx, &mut buf);
        }
        if buf.get_byte(buf.reader_index() + 1)? == 0 {
            ctx.state::<DeviceFormat>().universal = true;
            return decode_binary(ctx, &mut buf);
        }

        // Netty decodes ASCII one byte per character, so bytes above 127 stay as they are.
        let text = text::decode_latin1(buf.as_slice());
        let fields = Fields::new(&text);
        let prefix = fields.peek()?;
        ctx.state::<DeviceFormat>().prefix = Some(prefix.to_owned());

        if prefix == "CRR" {
            self.decode_crash_report(ctx, &mut buf)
        } else if java::len(prefix) < 5 {
            ctx.state::<DeviceFormat>().universal = true;
            decode_universal(ctx, fields)
        } else if prefix.ends_with("HTE") {
            decode_travel_report(ctx, fields)
        } else if prefix.starts_with("ST9") {
            self.decode_9(ctx, fields)
        } else if prefix.starts_with("ST4") {
            decode_4(ctx, fields)
        } else if prefix.starts_with('S') {
            self.decode_2356(ctx, java::substring(prefix, 0, 5)?, fields)
        } else {
            Ok(None)
        }
    }

    fn configure(&mut self, setting: &str, value: &Value) -> Result<()> {
        match setting {
            "setProtocolType" => self.protocol_type = value.as_i32().context("not a number")?,
            "setHbm" => self.hbm = value.as_i32().context("not a number")?,
            "setIncludeAdc" => self.include_adc = value.as_bool().context("not true or false")?,
            "setIncludeRpm" => self.include_rpm = value.as_bool().context("not true or false")?,
            "setIncludeTemp" => self.include_temp = value.as_bool().context("not true or false")?,
            other => bail!("no setting {other}"),
        }
        Ok(())
    }
}

struct SuntechEncoder;

/// Whether an output command switches the output on. Its absence is an error, as in Java.
fn is_output_enabled(command: &Command) -> Result<bool> {
    let data = command.attributes.get(Command::KEY_DATA).context("command has no data")?;
    Ok(data.as_str() == Some("1"))
}

fn encode_universal_command(command: &Command, unique_id: &str) -> Result<Option<String>> {
    let action = match command.kind.as_str() {
        Command::TYPE_REBOOT_DEVICE => "03;03",
        Command::TYPE_POSITION_SINGLE => "03;01",
        Command::TYPE_OUTPUT_CONTROL => match (is_output_enabled(command)?, command.get_i32(Command::KEY_INDEX)?) {
            (true, 1) => "04;01",
            (true, 2) => "04;03",
            (true, 3) => "04;09",
            (false, 1) => "04;02",
            (false, 2) => "04;04",
            (false, 3) => "04;10",
            _ => return Ok(None),
        },
        Command::TYPE_ENGINE_STOP => "04;01",
        Command::TYPE_ENGINE_RESUME => "04;02",
        Command::TYPE_ALARM_ARM => "04;03",
        Command::TYPE_ALARM_DISARM => "04;04",
        _ => return Ok(None),
    };
    Ok(Some(format!("CMD;{unique_id};{action}\r")))
}

fn encode_legacy_command(prefix: &str, command: &Command, unique_id: &str) -> Result<Option<String>> {
    let action = match command.kind.as_str() {
        Command::TYPE_REBOOT_DEVICE => "Reboot".to_owned(),
        Command::TYPE_POSITION_SINGLE => "StatusReq".to_owned(),
        Command::TYPE_OUTPUT_CONTROL => {
            let action = if is_output_enabled(command)? { "Enable" } else { "Disable" };
            format!("{action}{}", command.text(Command::KEY_INDEX))
        }
        Command::TYPE_ENGINE_STOP => "Enable1".to_owned(),
        Command::TYPE_ENGINE_RESUME => "Disable1".to_owned(),
        Command::TYPE_ALARM_ARM => "Enable2".to_owned(),
        Command::TYPE_ALARM_DISARM => "Disable2".to_owned(),
        _ => return Ok(None),
    };
    Ok(Some(format!("{prefix}CMD;{unique_id};02;{action}\r")))
}

impl ProtocolEncoder for SuntechEncoder {
    fn encode(&mut self, ctx: &mut Context, command: &mut Command) -> Result<Option<Message>> {
        let unique_id = ctx.unique_id(command.device_id)?;
        let format = ctx.state::<DeviceFormat>();
        let text = if format.universal {
            encode_universal_command(command, &unique_id)?
        } else {
            let prefix = match &format.prefix {
                Some(prefix) if java::len(prefix) > 5 => java::substring(prefix, 0, java::len(prefix) - 3)?,
                _ => "SA200",
            };
            encode_legacy_command(prefix, command, &unique_id)?
        };
        Ok(text.map(Message::from))
    }
}

fleet_core::protocol_test!("suntech", |pipeline, class, _args| match class {
    "SuntechFrameDecoder" => {
        pipeline.frame(SuntechFrameDecoder);
    }
    "SuntechProtocolDecoder" => {
        pipeline.decoder(SuntechDecoder::default());
    }
    "SuntechProtocolEncoder" => {
        pipeline.encoder(SuntechEncoder);
    }
    other => panic!("{other}"),
});
