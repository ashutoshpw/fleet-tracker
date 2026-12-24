// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2025 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

const COMMANDS: [&str; 11] = [
    Command::TYPE_ENGINE_STOP,
    Command::TYPE_ENGINE_RESUME,
    Command::TYPE_OUTPUT_CONTROL,
    Command::TYPE_POSITION_PERIODIC,
    Command::TYPE_SET_ODOMETER,
    Command::TYPE_SET_CONNECTION,
    Command::TYPE_REBOOT_DEVICE,
    Command::TYPE_SET_SPEED_LIMIT,
    Command::TYPE_ALARM_BATTERY,
    Command::TYPE_ALARM_REMOVE,
    Command::TYPE_ALARM_VIBRATION,
];

pub fn protocol() -> Protocol {
    Protocol::new("jmak")
        .data_commands(&COMMANDS)
        .text_encoder(|| JmakEncoder { text_channel: true })
        .text_commands(&COMMANDS)
        .tcp(|pipeline, _config| {
            pipeline
                .frame(JmakFrameDecoder::default())
                .string_encoder()
                .encoder(JmakEncoder { text_channel: false })
                .decoder(JmakDecoder);
        })
        .udp(|pipeline, _config| {
            pipeline.string_encoder().encoder(JmakEncoder { text_channel: false }).decoder(JmakDecoder);
        })
}

const FIELD_LENGTHS: [i32; 38] = [
    11, 8, 4, 10, 8, 4, 4, 3, 1, 3, 1, 1, 2, 3, 1, 1, 5, 5, 1, 1, 8, 2, 2, 4, 1, 8, 1, 1, 8, 1, 0, 8, 8, 8, 2, 8, 8, 4,
];

const CAN_LENGTHS: [i32; 39] = [
    5, 5, 3, 3, 2, 0, 1, 1, 1, 0, 3, 1, 2, 5, 1, 2, 1, 1, 2, 1, 1, 1, 1, 1, 1, 2, 1, 1, 1, 1, 1, 1, 1, 2, 1, 2, 2, 1, 2,
];

#[derive(Default)]
struct JmakFrameDecoder {
    json: JsonFrameDecoder,
}

impl FrameDecoder for JmakFrameDecoder {
    fn decode(&mut self, ctx: &mut Context, buf: &mut ByteBuf) -> Result<Option<ByteBuf>> {
        if !buf.is_readable() {
            return Ok(None);
        }
        let start = buf.reader_index();
        let delimiter = match buf.get_unsigned_byte(start)? as u8 {
            b'{' => return self.json.decode(ctx, buf),
            b'^' => return decode_binary_frame(buf),
            b'~' | b'*' => b'$',
            b'$' => b'#',
            _ => return Ok(None),
        };
        let index = buf.index_of(start, buf.writer_index(), delimiter);
        if index > 0 { buf.read_slice(index - start + 1).map(Some) } else { Ok(None) }
    }
}

fn decode_binary_frame(buf: &mut ByteBuf) -> Result<Option<ByteBuf>> {
    let start = buf.reader_index();
    let end = buf.writer_index();

    let mut index = start + 1;
    if end < index + 8 {
        return Ok(None);
    }
    let mask = buf.get_long(index)?;
    index += 8;

    let mut message_length = 0;
    for (i, length) in (0..).zip(FIELD_LENGTHS) {
        if bits::check(mask, i) {
            if i == 29 && index < end {
                message_length = buf.get_unsigned_byte(index)?;
            }
            index += if i == 30 { message_length } else { length };
        }
    }

    if end >= index + 8 && buf.get_byte(index)? != b'$' as i32 {
        let can_mask = buf.get_long(index)?;
        index += 8;
        for (i, length) in (0..).zip(CAN_LENGTHS) {
            if bits::check(can_mask, i) {
                index += length;
            }
        }
    }

    if index < end && buf.get_byte(index)? == b'$' as i32 {
        return buf.read_slice(index + 1 - start).map(Some);
    }

    Ok(None)
}

/// Values separated by `;`. The first one is a bit mask of those that follow.
struct Fields<'a> {
    values: Vec<&'a str>,
    mask: i64,
    index: i32,
}

impl<'a> Fields<'a> {
    fn new(text: &'a str) -> Result<Self> {
        let values = java::split(text, ";");
        let mask = java::parse_long_radix(java::at(&values, 0)?, 16)?;
        Ok(Self { values, mask, index: 1 })
    }

    /// The next value, if the mask has this bit.
    fn text(&mut self, bit: i32) -> Result<Option<&'a str>> {
        if !bits::check(self.mask, bit) {
            return Ok(None);
        }
        self.index += 1;
        java::at(&self.values, self.index - 1).map(Some)
    }

    fn double(&mut self, bit: i32) -> Result<Option<f64>> {
        self.text(bit)?.map(java::parse_double).transpose()
    }

    fn int(&mut self, bit: i32) -> Result<Option<i32>> {
        self.text(bit)?.map(java::parse_int).transpose()
    }

    fn long(&mut self, bit: i32) -> Result<Option<i64>> {
        self.text(bit)?.map(java::parse_long).transpose()
    }

    fn skip(&mut self, bit: i32) {
        if bits::check(self.mask, bit) {
            self.index += 1;
        }
    }
}

/// How a value of the vehicle bus is stored in a binary message.
#[derive(Clone, Copy)]
enum Raw {
    /// Factor and offset.
    Byte(i32, i32),
    /// Offset.
    Short(i32),
    /// Divisor.
    Fraction(f64),
}

struct CanField {
    key: &'static str,
    /// Whether text and JSON messages hold a whole number.
    whole: bool,
    raw: Raw,
}

const fn can(key: &'static str, raw: Raw) -> CanField {
    CanField { key, whole: false, raw }
}

const fn can_whole(key: &'static str, raw: Raw) -> CanField {
    CanField { key, whole: true, raw }
}

const CAN_FIELDS_START: i32 = 14;

/// Fields of the vehicle bus from bit 14 on.
const CAN_FIELDS: [CanField; 25] = [
    can(Position::KEY_COOLANT_TEMP, Raw::Byte(1, -40)),
    can("tripFuelUsed", Raw::Fraction(100.0)),
    can("engineTorque", Raw::Byte(1, 0)),
    can(Position::KEY_ENGINE_LOAD, Raw::Byte(1, 0)),
    can("fuelEconomy", Raw::Fraction(100.0)),
    can("oilPressure", Raw::Byte(4, 0)),
    can("brakePressure1", Raw::Byte(4, 0)),
    can("brakePressure2", Raw::Byte(4, 0)),
    can_whole("pto", Raw::Byte(1, 0)),
    can_whole("gear", Raw::Byte(1, -125)),
    can("engineBrake", Raw::Byte(1, -125)),
    can("transmissionOilTemp", Raw::Short(-273)),
    can("transmissionOilPressure", Raw::Byte(16, 0)),
    can("boostPressure", Raw::Byte(2, 0)),
    can("intakeTemp", Raw::Byte(1, -40)),
    can("fuelTemp", Raw::Byte(1, -40)),
    can("adBlueLevel", Raw::Byte(1, 0)),
    can("adBlueTemp", Raw::Byte(1, -40)),
    can("scrPressure", Raw::Byte(8, 0)),
    can("dpfPressure", Raw::Fraction(10.0)),
    can_whole("dpfRegeneration", Raw::Byte(1, 0)),
    can("ambientTemperature", Raw::Short(-273)),
    can("batteryVoltage", Raw::Fraction(20.0)),
    can_whole("wiper", Raw::Byte(1, 0)),
    can(KEY_INSTANT_FUEL_CONSUMPTION, Raw::Fraction(100.0)),
];

const KEY_INSTANT_FUEL_CONSUMPTION: &str = "instantFuelConsumption";

fn fuel_key(liters: bool) -> &'static str {
    if liters { Position::KEY_FUEL } else { Position::KEY_FUEL_LEVEL }
}

fn consumption_key(distance: bool) -> &'static str {
    if distance { KEY_INSTANT_FUEL_CONSUMPTION } else { Position::KEY_FUEL_CONSUMPTION }
}

struct JmakDecoder;

impl ProtocolDecoder for JmakDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;
        let position = match buf.get_unsigned_byte(buf.reader_index())? as u8 {
            b'^' => decode_binary(ctx, &mut buf)?,
            b'{' => decode_json(ctx, &buf.to_utf8())?,
            b'*' => decode_summary(ctx, &buf.to_ascii())?,
            b'$' => decode_result(ctx, &buf.to_ascii())?,
            _ => decode_text(ctx, &buf.to_ascii())?,
        };
        Ok(position.map(|position| vec![position]))
    }
}

fn send_response(ctx: &mut Context) {
    ctx.write(ByteBuf::from("ACK"));
}

fn decode_text(ctx: &mut Context, sentence: &str) -> Result<Option<Position>> {
    let Some(content) = sentence.strip_prefix('~').and_then(|rest| rest.strip_suffix('$')) else { return Ok(None) };

    let parts = java::split(content, "|");

    let fields = Fields::new(java::at(&parts, 0)?)?;
    let serial = bits::check(fields.mask, 0);
    let id = java::at(&fields.values, if serial { 2 } else { 1 })?;
    let Some(session) = ctx.device_session(&[id])? else { return Ok(None) };

    let mut position = ctx.new_position(&session);

    decode_event(&mut position, fields)?;

    if let Some(can) = parts.get(1) {
        decode_can(&mut position, Fields::new(can)?)?;
    }

    send_response(ctx);

    Ok(Some(position))
}

fn decode_event(position: &mut Position, mut fields: Fields) -> Result<()> {
    fields.skip(0); // serial number
    fields.skip(1); // imei
    position.set(Position::KEY_INDEX, fields.long(2)?);
    position.set("nickname", fields.text(3)?.filter(|name| *name != "NULL"));
    if let Some(time) = fields.long(4)? {
        position.set_time(Date::new(time));
    }
    if let Some(latitude) = fields.double(5)? {
        position.set_latitude(latitude)?;
    }
    if let Some(longitude) = fields.double(6)? {
        position.set_longitude(longitude)?;
    }
    if let Some(altitude) = fields.double(7)? {
        position.set_altitude(altitude);
    }
    fields.skip(8);
    if let Some(speed) = fields.double(9)? {
        position.set_speed(units::knots_from_kph(speed));
    }
    position.set(Position::KEY_SATELLITES, fields.int(10)?);
    position.set(Position::KEY_RSSI, fields.int(11)?);
    position.set(Position::KEY_HDOP, fields.double(12)?);
    if let Some(course) = fields.double(13)? {
        position.set_course(course);
    }
    position.set(Position::KEY_IGNITION, fields.int(14)?.map(|value| value == 1));
    position.set(Position::KEY_ARCHIVE, fields.int(15)?.map(|value| value == 1));
    position.set(Position::KEY_HOURS, fields.double(16)?.map(|value| value * 3600000.0));
    position.set(Position::KEY_ODOMETER, fields.double(17)?.map(|value| value * 1000.0));

    let event = fields.int(18)?;
    let status = fields.int(19)?;
    set_event(position, event, status);
    if let Some(data) = fields.text(20)? {
        set_event_data(position, event, status, parse_unsigned_long(data)?);
    }

    position.set(Position::KEY_POWER, fields.int(21)?.map(|value| value as f64 / 1000.0));
    position.set(Position::KEY_BATTERY, fields.int(22)?.map(|value| value as f64 / 1000.0));
    position.set(Position::KEY_OPERATOR, fields.text(23)?);
    fields.skip(24); // cellular technology
    if let Some(time) = fields.long(25)? {
        position.set_device_time(Date::new(time));
    }
    if let Some(fix) = fields.int(26)? {
        position.set_valid(fix >= 1);
    }
    position.set(Position::PREFIX_IO, fields.int(27)?);
    position.set(Position::KEY_DRIVER_UNIQUE_ID, fields.text(28)?.filter(|tag| *tag != "0"));
    fields.skip(29); // transparent message length
    position.set("message", fields.text(30)?);
    fields.skip(31);
    fields.skip(32);
    fields.skip(33);
    position.set(format!("{}1", Position::PREFIX_ADC), fields.double(34)?);
    if let Some(version) = fields.text(35)? {
        position.set(Position::KEY_VERSION_FW, decode_version(&mut data::parse_hex(version)?.into())?);
    }
    position.set("model", fields.text(36)?);
    position.set("tripId", fields.long(37)?);
    Ok(())
}

fn decode_can(position: &mut Position, mut fields: Fields) -> Result<()> {
    position.set(Position::KEY_OBD_ODOMETER, fields.double(0)?.map(|value| value * 1000.0));
    position.set(Position::KEY_HOURS, fields.double(1)?.map(|value| value * 3600000.0));
    position.set(Position::KEY_OBD_SPEED, fields.double(2)?);
    position.set(Position::KEY_RPM, fields.double(3)?);
    position.set("canStatus", fields.int(4)?);
    fields.skip(5);
    position.set(Position::KEY_THROTTLE, fields.double(6)?);
    let fuel_unit = fields.text(7)?;
    position.set(fuel_key(matches!(fuel_unit, None | Some("L"))), fields.double(8)?);
    fields.skip(9);
    position.set("autonomy", fields.double(10)?);
    let consumption_unit = fields.text(11)?;
    position.set(consumption_key(consumption_unit == Some("K")), fields.double(12)?);
    position.set(Position::KEY_FUEL_USED, fields.double(13)?);
    for (bit, field) in (CAN_FIELDS_START..).zip(&CAN_FIELDS) {
        if field.whole {
            position.set(field.key, fields.int(bit)?);
        } else {
            position.set(field.key, fields.double(bit)?);
        }
    }
    Ok(())
}

fn set_event(position: &mut Position, event: Option<i32>, status: Option<i32>) {
    position.set(Position::KEY_EVENT, event);
    position.set(Position::KEY_STATUS, status);
    if let Some(status) = status {
        position.set(Position::KEY_ALARM, decode_alarm(event.unwrap_or(0), status));
    }
}

fn set_event_data(position: &mut Position, event: Option<i32>, status: Option<i32>, data: i64) {
    if event == Some(126) && matches!(status, Some(1 | 8)) {
        position.set(Position::KEY_DRIVER_UNIQUE_ID, unsigned_text(data));
    } else {
        position.set("eventData", data);
    }
}

/// Java `Long.parseUnsignedLong(text)`.
fn parse_unsigned_long(text: &str) -> Result<i64> {
    text.parse::<u64>().map(|value| value as i64).with_context(|| format!("not a number: {text:?}"))
}

/// Java `Long.toUnsignedString(value)`.
fn unsigned_text(value: i64) -> String {
    (value as u64).to_string()
}

fn decode_alarm(event: i32, status: i32) -> Option<&'static str> {
    match event {
        111 | 133 => (status > 0).then_some(Position::ALARM_OVERSPEED),
        112 => (status > 0).then_some(Position::ALARM_HIGH_RPM),
        115 => Some(Position::ALARM_BRAKING),
        116 => Some(Position::ALARM_ACCELERATION),
        117 => Some(Position::ALARM_CORNERING),
        120 if status > 0 => Some(Position::ALARM_GEOFENCE_ENTER),
        120 => Some(Position::ALARM_GEOFENCE_EXIT),
        124 if status > 0 => Some(Position::ALARM_POWER_CUT),
        124 => Some(Position::ALARM_POWER_RESTORED),
        125 => Some(Position::ALARM_LOW_BATTERY),
        127 => Some(Position::ALARM_MOVEMENT),
        _ => None,
    }
}

/// Text of a fixed length without the padding. Java `trim()` also removes control characters.
fn read_padded(buf: &mut ByteBuf, length: i32) -> Result<String> {
    Ok(buf.read_string(length)?.trim_matches(|c: char| c <= ' ').to_owned())
}

fn decode_version(buf: &mut ByteBuf) -> Result<String> {
    let mut version = buf.read_bytes(4)?.iter().map(u8::to_string).collect::<Vec<_>>().join(".");
    let build = read_padded(buf, 4)?;
    if !build.is_empty() {
        version.push('-');
        version.push_str(&build);
    }
    Ok(version)
}

fn read_unsigned_40(buf: &mut ByteBuf) -> Result<i64> {
    Ok((buf.read_unsigned_byte()? as i64) << 32 | buf.read_unsigned_int()?)
}

fn decode_binary(ctx: &mut Context, buf: &mut ByteBuf) -> Result<Option<Position>> {
    buf.read_unsigned_byte()?; // header
    let mask = buf.read_long()?;
    let has = |bit| bits::check(mask, bit);

    if has(0) {
        buf.skip_bytes(11)?; // serial number
    }

    let Some(session) = ctx.device_session(&[&buf.read_long()?.to_string()])? else { return Ok(None) };

    let mut position = ctx.new_position(&session);

    if has(2) {
        position.set(Position::KEY_INDEX, buf.read_unsigned_int()?);
    }
    if has(3) {
        position.set("nickname", read_padded(buf, 10)?);
    }
    if has(4) {
        position.set_time(Date::new(buf.read_long()?));
    }
    if has(5) {
        position.set_latitude(buf.read_unsigned_int()? as f64 / 100000.0)?;
    }
    if has(6) {
        position.set_longitude(buf.read_unsigned_int()? as f64 / 100000.0)?;
    }
    if has(7) {
        position.set_altitude(buf.read_unsigned_medium()? as f64 / 100.0);
    }
    if has(8) {
        let flags = buf.read_unsigned_byte()?;
        if bits::check(flags, 0) {
            position.set_latitude(-position.latitude)?;
        }
        if bits::check(flags, 1) {
            position.set_longitude(-position.longitude)?;
        }
        if bits::check(flags, 2) {
            position.set_altitude(-position.altitude);
        }
    }
    if has(9) {
        position.set_speed(units::knots_from_kph(buf.read_unsigned_medium()? as f64 / 100.0));
    }
    if has(10) {
        position.set(Position::KEY_SATELLITES, buf.read_unsigned_byte()?);
    }
    if has(11) {
        position.set(Position::KEY_RSSI, buf.read_unsigned_byte()?);
    }
    if has(12) {
        position.set(Position::KEY_HDOP, buf.read_unsigned_short()? as f64 / 100.0);
    }
    if has(13) {
        position.set_course(buf.read_unsigned_medium()? as f64 / 100.0);
    }
    if has(14) {
        position.set(Position::KEY_IGNITION, buf.read_unsigned_byte()? > 0);
    }
    if has(15) {
        position.set(Position::KEY_ARCHIVE, buf.read_unsigned_byte()? > 0);
    }
    if has(16) {
        position.set(Position::KEY_HOURS, units::ms_from_hours_f64(read_unsigned_40(buf)? as f64 / 100.0));
    }
    if has(17) {
        position.set(Position::KEY_ODOMETER, read_unsigned_40(buf)? * 10);
    }

    let event = if has(18) { Some(buf.read_unsigned_byte()?) } else { None };
    let status = if has(19) { Some(buf.read_unsigned_byte()?) } else { None };
    set_event(&mut position, event, status);
    if has(20) {
        set_event_data(&mut position, event, status, buf.read_long()?);
    }

    if has(21) {
        position.set(Position::KEY_POWER, buf.read_unsigned_short()? as f64 / 1000.0);
    }
    if has(22) {
        position.set(Position::KEY_BATTERY, buf.read_unsigned_short()? as f64 / 1000.0);
    }
    if has(23) {
        position.set(Position::KEY_OPERATOR, read_padded(buf, 4)?);
    }
    if has(24) {
        buf.read_unsigned_byte()?; // cellular technology
    }
    if has(25) {
        position.set_device_time(Date::new(buf.read_long()?));
    }
    if has(26) {
        position.set_valid(buf.read_unsigned_byte()? >= 1);
    }
    if has(27) {
        position.set(Position::PREFIX_IO, buf.read_unsigned_byte()?);
    }
    if has(28) {
        let tag = buf.read_long()?;
        if tag != 0 {
            position.set(Position::KEY_DRIVER_UNIQUE_ID, unsigned_text(tag));
        }
    }
    let message_length = if has(29) { buf.read_unsigned_byte()? } else { 0 };
    if has(30) && message_length > 0 {
        position.set("message", buf.read_hex(message_length)?);
    }
    // custom event id, start and end
    for bit in 31..=33 {
        if has(bit) {
            buf.read_long()?;
        }
    }
    if has(34) {
        position.set(format!("{}1", Position::PREFIX_ADC), buf.read_unsigned_short()? as f64 / 100.0);
    }
    if has(35) {
        position.set(Position::KEY_VERSION_FW, decode_version(buf)?);
    }
    if has(36) {
        position.set("model", read_padded(buf, 8)?);
    }
    if has(37) {
        position.set("tripId", buf.read_unsigned_int()?);
    }

    if buf.readable_bytes() > 1 {
        decode_binary_can(&mut position, buf)?;
    }

    send_response(ctx);

    Ok(Some(position))
}

fn decode_binary_can(position: &mut Position, buf: &mut ByteBuf) -> Result<()> {
    let mask = buf.read_long()?;
    let has = |bit| bits::check(mask, bit);

    if has(0) {
        position.set(Position::KEY_OBD_ODOMETER, read_unsigned_40(buf)? as f64 * 10.0);
    }
    if has(1) {
        position.set(Position::KEY_HOURS, units::ms_from_hours_f64(read_unsigned_40(buf)? as f64 / 100.0));
    }
    if has(2) {
        position.set(Position::KEY_OBD_SPEED, buf.read_unsigned_medium()? as f64 / 100.0);
    }
    if has(3) {
        position.set(Position::KEY_RPM, buf.read_unsigned_medium()? as f64 / 100.0);
    }
    if has(4) {
        position.set("canStatus", buf.read_unsigned_short()?);
    }
    if has(6) {
        position.set(Position::KEY_THROTTLE, buf.read_unsigned_byte()?);
    }
    let fuel_unit = if has(7) { buf.read_unsigned_byte()? } else { 0 };
    if has(8) {
        position.set(fuel_key(fuel_unit == 0 || fuel_unit == 'L' as i32), buf.read_unsigned_byte()?);
    }
    if has(10) {
        position.set("autonomy", buf.read_unsigned_medium()? as f64 / 100.0);
    }
    let consumption_unit = if has(11) { buf.read_unsigned_byte()? } else { 0 };
    if has(12) {
        position.set(consumption_key(consumption_unit == 'K' as i32), buf.read_unsigned_short()? as f64 / 100.0);
    }
    if has(13) {
        position.set(Position::KEY_FUEL_USED, read_unsigned_40(buf)? as f64 / 100.0);
    }
    for (bit, field) in (CAN_FIELDS_START..).zip(&CAN_FIELDS) {
        if has(bit) {
            match field.raw {
                Raw::Byte(factor, offset) => position.set(field.key, buf.read_unsigned_byte()? * factor + offset),
                Raw::Short(offset) => position.set(field.key, buf.read_unsigned_short()? + offset),
                Raw::Fraction(divisor) => position.set(field.key, buf.read_unsigned_short()? as f64 / divisor),
            }
        }
    }
    Ok(())
}

fn decode_json(ctx: &mut Context, text: &str) -> Result<Option<Position>> {
    let root = json::parse(text)?;
    // Java `getString(name, null)`.
    let optional = |name| root.get(name).and_then(Json::as_str);

    let imei = root.child("imei")?.as_number().context("imei is not a number")?.to_string();
    let Some(session) = ctx.device_session(&[&imei])? else { return Ok(None) };

    let mut position = ctx.new_position(&session);

    position.set(Position::KEY_INDEX, root.i64("cnt")?);
    position.set("nickname", optional("name"));

    position.set_valid(root.i32("fix")? >= 1);
    position.set_time(Date::new(root.i64("ts")?));
    position.set_device_time(Date::new(root.i64("ts_n")?));

    let coordinates = root.child("gps")?.items();
    let coordinate = |index| coordinates.get(index).and_then(Json::as_f64).context("missing coordinate");
    position.set_latitude(coordinate(0)?)?;
    position.set_longitude(coordinate(1)?)?;
    position.set_altitude(root.f64("alt")?);
    position.set_speed(units::knots_from_kph(root.f64("speed")?));
    position.set_course(root.f64("azi")?);

    position.set(Position::KEY_SATELLITES, root.i32("nsat")?);
    position.set(Position::KEY_RSSI, root.i32("rssi")?);
    position.set(Position::KEY_HDOP, root.f64("hdop")?);
    position.set(Position::KEY_IGNITION, root.i32("ive")? == 1);
    position.set(Position::KEY_ARCHIVE, root.i32("bckup")? == 1);
    position.set(Position::KEY_HOURS, root.f64("hourmt")? * 3600000.0);
    position.set(Position::KEY_ODOMETER, root.f64("odomt")? * 1000.0);
    position.set(Position::KEY_POWER, root.i32("vin")? as f64 / 1000.0);
    position.set(Position::KEY_BATTERY, root.i32("bat")? as f64 / 1000.0);
    position.set(Position::KEY_OPERATOR, root.string("ope")?);
    position.set(Position::PREFIX_IO, root.i32("ios")?);

    let event = root.child("evt")?;
    if event.has("id") {
        let id = Some(event.i32("id")?);
        let status = Some(event.i32("st")?);
        set_event(&mut position, id, status);
        if event.has("name") {
            set_event_data(&mut position, id, status, parse_unsigned_long(event.string("name")?)?);
        }
    }

    if root.has("tag") {
        let tag = root.i64("tag")?;
        if tag != 0 {
            position.set(Position::KEY_DRIVER_UNIQUE_ID, unsigned_text(tag));
        }
    }

    if root.has("anin") {
        position.set(format!("{}1", Position::PREFIX_ADC), root.f64("anin")?);
    }

    position.set("message", optional("trp"));

    position.set(Position::KEY_VERSION_FW, decode_version(&mut data::parse_hex(root.string("ver")?)?.into())?);
    position.set("model", root.string("mod")?);
    position.set("tripId", root.i64("trp_id")?);

    if root.has("can") {
        decode_json_can(&mut position, root.child("can")?)?;
    }

    send_response(ctx);

    Ok(Some(position))
}

fn decode_json_can(position: &mut Position, can: &Json) -> Result<()> {
    for (key, json) in can.as_object().context("can is not an object")? {
        let text = json.as_str().map_or_else(|| json.to_string(), str::to_owned);
        let first = java::char_at(&text, 0)?;
        let unit = (!first.is_ascii_digit() && first != '-').then_some(first);
        let number = java::parse_double(if unit.is_some() { java::substring_from(&text, 1)? } else { &text })?;
        let id = java::parse_int(key)?;
        match id {
            1 => position.set(Position::KEY_OBD_SPEED, number),
            2 => position.set(Position::KEY_RPM, number),
            3 => position.set(Position::KEY_OBD_ODOMETER, number * 1000.0),
            4 => position.set(fuel_key(matches!(unit, None | Some('L'))), number),
            5 => position.set(Position::KEY_COOLANT_TEMP, number),
            6 => position.set(Position::KEY_THROTTLE, number),
            7 => position.set("canStatus", number as i32),
            9 => position.set("autonomy", number),
            10 => position.set(consumption_key(unit == Some('K')), number),
            11 => position.set(Position::KEY_HOURS, number * 3600000.0),
            14 => position.set(Position::KEY_FUEL_USED, number),
            // The same fields as in the other formats, numbered one higher than their bits.
            16..=38 => {
                if let Some(field) = CAN_FIELDS.get((id - 1 - CAN_FIELDS_START) as usize) {
                    if field.whole {
                        position.set(field.key, number as i32);
                    } else {
                        position.set(field.key, number);
                    }
                }
            }
            40 => position.set(KEY_INSTANT_FUEL_CONSUMPTION, number),
            _ => {}
        }
    }
    Ok(())
}

fn decode_summary(ctx: &mut Context, sentence: &str) -> Result<Option<Position>> {
    let mut content = sentence.chars();
    if content.next().is_none() || content.next_back().is_none() {
        bail!("empty summary");
    }
    let values = java::split(content.as_str(), ";");

    let Some(session) = ctx.device_session(&[java::at(&values, 1)?])? else { return Ok(None) };

    let mut position = ctx.new_position(&session);

    let mut fields = Fields::new(content.as_str())?;

    fields.skip(0); // imei
    fields.skip(1); // serial number
    position.set("tripId", fields.long(2)?);
    if fields.text(3)? == Some("1") {
        position.set(Position::KEY_ARCHIVE, true);
    }
    position.set(Position::KEY_DRIVER_UNIQUE_ID, fields.text(4)?.filter(|driver| *driver != "0"));
    fields.skip(5); // start time
    if let Some(time) = fields.long(6)? {
        position.set_time(Date::new(time));
    }
    fields.skip(7); // start latitude
    if let Some(latitude) = fields.double(8)? {
        position.set_latitude(latitude)?;
    }
    fields.skip(9); // start longitude
    if let Some(longitude) = fields.double(10)? {
        position.set_longitude(longitude)?;
    }

    if position.latitude != 0.0 && position.longitude != 0.0 {
        position.set_valid(true);
    } else {
        let time = position.device_time;
        ctx.last_location(&mut position, time);
    }

    fields.skip(11); // coordinate signs
    fields.skip(12); // start odometer
    position.set(Position::KEY_ODOMETER, fields.double(13)?.map(|value| value * 1000.0));
    fields.skip(14); // start hours
    position.set(Position::KEY_HOURS, fields.double(15)?.map(|value| value * 3600000.0));
    fields.skip(16); // start fuel used
    fields.skip(17); // end fuel used
    fields.skip(18); // custom event count
    fields.skip(19); // custom events
    position.set("tripFuelUsed", fields.double(20)?);

    send_response(ctx);

    Ok(Some(position))
}

fn decode_result(ctx: &mut Context, sentence: &str) -> Result<Option<Position>> {
    let Some(session) = ctx.existing_session()? else { return Ok(None) };

    let mut position = ctx.new_position(&session);

    ctx.last_location(&mut position, None);

    let start = sentence.find(';').context("missing result")? + 1;
    let end = sentence.rfind(';').context("missing result")?;
    position.set(Position::KEY_RESULT, sentence.get(start..end).context("missing result")?);

    Ok(Some(position))
}

const PARAMETER_REPORT_INTERVAL: i32 = 2;
const PARAMETER_SERVER_PORT: i32 = 12;
const PARAMETER_SERVER_IP: i32 = 13;
const PARAMETER_OVERSPEED_EVENT: i32 = 16;
const PARAMETER_OVERSPEED_LIMIT: i32 = 17;
const PARAMETER_ODOMETER: i32 = 30;
const PARAMETER_OUTPUT_1: i32 = 34;
const PARAMETER_SERVER_DOMAIN: i32 = 43;
const PARAMETER_POWER_CUT_EVENT: i32 = 55;
const PARAMETER_LOW_BATTERY_EVENT: i32 = 57;
const PARAMETER_MOVEMENT_EVENT: i32 = 59;
const PARAMETER_REBOOT: i32 = 93;
const PARAMETER_OUTPUT_2: i32 = 94;
const PARAMETER_OUTPUT_3: i32 = 167;

struct JmakEncoder {
    /// Whether commands go by SMS.
    text_channel: bool,
}

impl JmakEncoder {
    /// Parameters are an action (`s` sets a value, `e` an event), a number and a value.
    fn format(&self, parameters: &[(char, i32, &str)]) -> String {
        let parameters = parameters.iter().map(|(action, parameter, value)| {
            if self.text_channel { format!("{action};{parameter};{value}") } else { format!("{parameter};{value};") }
        });
        let parameters: Vec<String> = parameters.collect();
        if self.text_channel {
            format!("JMAK#{}#", parameters.join("#"))
        } else {
            format!("${}#", parameters.join("|"))
        }
    }
}

impl ProtocolEncoder for JmakEncoder {
    fn encode(&mut self, _ctx: &mut Context, command: &mut Command) -> Result<Option<Message>> {
        // Java prints a missing value as null.
        let text = |key| command.get_string_or(key, "null");
        let enabled = || if command.get_bool(Command::KEY_ENABLE) { "1" } else { "0" };

        let content = match command.kind.as_str() {
            Command::TYPE_CUSTOM => match command.get_string(Command::KEY_DATA) {
                Some(data) => data,
                None => return Ok(None),
            },
            Command::TYPE_ENGINE_STOP => self.format(&[('s', PARAMETER_OUTPUT_1, "1")]),
            Command::TYPE_ENGINE_RESUME => self.format(&[('s', PARAMETER_OUTPUT_1, "0")]),
            Command::TYPE_OUTPUT_CONTROL => {
                let parameter = match command.get_i32(Command::KEY_INDEX)? {
                    2 => PARAMETER_OUTPUT_2,
                    3 => PARAMETER_OUTPUT_3,
                    _ => PARAMETER_OUTPUT_1,
                };
                self.format(&[('s', parameter, &text(Command::KEY_DATA))])
            }
            Command::TYPE_POSITION_PERIODIC => {
                self.format(&[('s', PARAMETER_REPORT_INTERVAL, &text(Command::KEY_FREQUENCY))])
            }
            Command::TYPE_SET_ODOMETER => self.format(&[('s', PARAMETER_ODOMETER, &text(Command::KEY_DATA))]),
            Command::TYPE_SET_CONNECTION => {
                let server = command.get_string(Command::KEY_SERVER).context("missing server")?;
                let is_address = !server.is_empty() && server.bytes().all(|b| b.is_ascii_digit() || b == b'.');
                let parameter = if is_address { PARAMETER_SERVER_IP } else { PARAMETER_SERVER_DOMAIN };
                self.format(&[('s', parameter, &server), ('s', PARAMETER_SERVER_PORT, &text(Command::KEY_PORT))])
            }
            Command::TYPE_REBOOT_DEVICE if self.text_channel => "JMAK#REBOOT#".to_owned(),
            Command::TYPE_REBOOT_DEVICE => self.format(&[('s', PARAMETER_REBOOT, "1")]),
            Command::TYPE_SET_SPEED_LIMIT => self.format(&[
                ('e', PARAMETER_OVERSPEED_EVENT, "1"),
                ('s', PARAMETER_OVERSPEED_LIMIT, &text(Command::KEY_DATA)),
            ]),
            Command::TYPE_ALARM_BATTERY => self.format(&[('e', PARAMETER_LOW_BATTERY_EVENT, enabled())]),
            Command::TYPE_ALARM_REMOVE => self.format(&[('e', PARAMETER_POWER_CUT_EVENT, enabled())]),
            Command::TYPE_ALARM_VIBRATION => self.format(&[('e', PARAMETER_MOVEMENT_EVENT, &text(Command::KEY_DATA))]),
            _ => return Ok(None),
        };
        Ok(Some(content.into()))
    }
}

fleet_core::protocol_test!("jmak", |pipeline, class, args| match class {
    "JmakFrameDecoder" => {
        pipeline.frame(JmakFrameDecoder::default());
    }
    "JmakProtocolDecoder" => {
        pipeline.decoder(JmakDecoder);
    }
    "JmakProtocolEncoder" => {
        pipeline.encoder(JmakEncoder { text_channel: args.bool(0) });
    }
    other => panic!("{other}"),
});
