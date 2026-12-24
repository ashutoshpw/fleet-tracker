// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2012 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("gl200")
        .data_commands(&[
            Command::TYPE_POSITION_SINGLE,
            Command::TYPE_ENGINE_STOP,
            Command::TYPE_ENGINE_RESUME,
            Command::TYPE_IDENTIFICATION,
            Command::TYPE_REBOOT_DEVICE,
        ])
        .tcp(|pipeline, config| {
            pipeline
                .frame(Gl200FrameDecoder)
                .string_encoder()
                .encoder(Gl200Encoder)
                .decoder(Gl200Decoder { text: Gl200TextDecoder::new(config) });
        })
        .udp(|pipeline, config| {
            pipeline
                .string_encoder()
                .encoder(Gl200Encoder)
                .decoder(Gl200Decoder { text: Gl200TextDecoder::new(config) });
        })
}

// ---- frames ----

const MINIMUM_LENGTH: i32 = 11;
const HEADER_LENGTH: i32 = 4;

struct Gl200FrameDecoder;

fn is_binary(buf: &ByteBuf) -> Result<bool> {
    let start = buf.reader_index();
    if buf.get_byte(start + 1)? == 0 {
        return Ok(true);
    }
    match buf.bytes(start, HEADER_LENGTH)? {
        b"+ACK" => Ok(buf.get_byte(start + HEADER_LENGTH)? != b':' as i32),
        b"+RSP" | b"+BSP" | b"+EVT" | b"+BVT" | b"+INF" | b"+BNF" | b"+HBD" | b"+CRD" | b"+BRD" | b"+LGN" => Ok(true),
        _ => Ok(false),
    }
}

impl FrameDecoder for Gl200FrameDecoder {
    fn decode(&mut self, _ctx: &mut Context, buf: &mut ByteBuf) -> Result<Option<ByteBuf>> {
        if buf.readable_bytes() < MINIMUM_LENGTH {
            return Ok(None);
        }

        let start = buf.reader_index();
        if is_binary(buf)? {
            let length = if buf.get_byte(start + 1)? == 0 {
                buf.get_unsigned_short(start + 2)?
            } else {
                match buf.bytes(start, HEADER_LENGTH)? {
                    b"+ACK" => buf.get_unsigned_byte(start + 6)?,
                    b"+INF" | b"+BNF" => buf.get_unsigned_short(start + 7)?,
                    b"+HBD" => buf.get_unsigned_byte(start + 5)?,
                    b"+CRD" | b"+BRD" | b"+LGN" => buf.get_unsigned_short(start + 6)?,
                    _ => buf.get_unsigned_short(start + 9)?,
                }
            };
            if length < HEADER_LENGTH {
                bail!("invalid frame length {length}");
            }
            if buf.readable_bytes() >= length {
                return buf.read_slice(length).map(Some);
            }
        } else {
            let mut end = buf.index_of(start, buf.writer_index(), b'$');
            if end < 0 {
                end = buf.index_of(start, buf.writer_index(), 0);
            }
            if end > 0 {
                let frame = buf.read_slice(end - start)?;
                buf.read_byte()?; // delimiter
                return Ok(Some(frame));
            }
        }

        Ok(None)
    }

    fn max_frame_length(&self) -> i32 {
        MAX_FRAME_LENGTH_LARGE
    }
}

struct Gl200Decoder {
    text: Gl200TextDecoder,
}

impl ProtocolDecoder for Gl200Decoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let buf = message.into_binary()?;
        if is_binary(&buf)? { decode_binary_message(ctx, buf) } else { self.text.decode_message(ctx, &buf) }
    }
}

// ---- binary format ----

const MSG_RSP_LCB: i32 = 3;
const MSG_RSP_GEO: i32 = 8;
const MSG_RSP_COMPRESSED: i32 = 100;

const MSG_EVT_BPL: i32 = 6;
const MSG_EVT_VGN: i32 = 45;
const MSG_EVT_VGF: i32 = 46;
const MSG_EVT_UPD: i32 = 15;
const MSG_EVT_IDF: i32 = 17;
const MSG_EVT_GSS: i32 = 21;
const MSG_EVT_GES: i32 = 26;
const MSG_EVT_GPJ: i32 = 31;
const MSG_EVT_RMD: i32 = 35;
const MSG_EVT_JDS: i32 = 33;
const MSG_EVT_CRA: i32 = 23;
const MSG_EVT_UPC: i32 = 34;

const MSG_INF_CSQ: i32 = 5;
const MSG_INF_VER: i32 = 6;
const MSG_INF_BAT: i32 = 7;
const MSG_INF_GIR: i32 = 10;

/// Only Traccar's tests use this decoder alone.
#[cfg(test)]
struct Gl200BinaryDecoder;

#[cfg(test)]
impl ProtocolDecoder for Gl200BinaryDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        decode_binary_message(ctx, message.into_binary()?)
    }
}

fn decode_binary_message(ctx: &mut Context, mut buf: ByteBuf) -> Decoded {
    if buf.get_unsigned_byte(buf.reader_index() + 1)? == 0 {
        return decode_binary_records(ctx, &mut buf);
    }
    match buf.read_string(HEADER_LENGTH)?.as_str() {
        "+RSP" => decode_binary_location(ctx, &mut buf),
        "+INF" => decode_binary_information(ctx, &mut buf),
        "+EVT" => decode_binary_event(ctx, &mut buf),
        _ => Ok(None),
    }
}

fn read_time(buf: &mut ByteBuf) -> Result<Date> {
    let builder = DateBuilder::new()
        .set_date(buf.read_unsigned_short()?, buf.read_unsigned_byte()?, buf.read_unsigned_byte()?)
        .set_time(buf.read_unsigned_byte()?, buf.read_unsigned_byte()?, buf.read_unsigned_byte()?);
    Ok(builder.get_date())
}

fn read_session(ctx: &mut Context, buf: &mut ByteBuf) -> Result<Option<SessionRef>> {
    ctx.device_session(&[&format!("{:015}", buf.read_long()?)])
}

fn read_cell_tower(buf: &mut ByteBuf) -> Result<Network> {
    let tower = CellTower::new(
        buf.read_unsigned_short()?,
        buf.read_unsigned_short()?,
        buf.read_unsigned_short()?,
        buf.read_unsigned_short()? as i64,
    );
    Ok(Network::from(tower))
}

/// Reads the location block that reports and events share, from the accuracy to the reserved byte at the end.
fn read_binary_location(buf: &mut ByteBuf, position: &mut Position) -> Result<()> {
    let hdop = buf.read_unsigned_byte()?;
    position.set_valid(hdop > 0);
    position.set(Position::KEY_HDOP, hdop);

    position.set_speed(units::knots_from_kph(buf.read_unsigned_medium()? as f64 / 10.0));
    position.set_course(buf.read_unsigned_short()? as f64);
    position.set_altitude(buf.read_short()? as f64);
    position.set_longitude(buf.read_int()? as f64 / 1000000.0)?;
    position.set_latitude(buf.read_int()? as f64 / 1000000.0)?;

    position.set_time(read_time(buf)?);

    position.set_network(read_cell_tower(buf)?);

    buf.read_unsigned_byte()?; // reserved
    Ok(())
}

fn decode_binary_location(ctx: &mut Context, buf: &mut ByteBuf) -> Decoded {
    let kind = buf.read_unsigned_byte()?;

    buf.read_unsigned_int()?; // mask
    buf.read_unsigned_short()?; // length
    buf.read_unsigned_byte()?; // device type
    buf.read_unsigned_short()?; // protocol version
    buf.read_unsigned_short()?; // firmware version

    let Some(session) = read_session(ctx, buf)? else { return Ok(None) };

    let battery = buf.read_unsigned_byte()?;
    let power = buf.read_unsigned_short()?;

    if kind == MSG_RSP_GEO {
        buf.read_unsigned_byte()?; // reserved
        buf.read_unsigned_byte()?; // reserved
    }

    buf.read_unsigned_byte()?; // motion status
    let satellites = buf.read_unsigned_byte()?;

    if kind != MSG_RSP_COMPRESSED {
        buf.read_unsigned_byte()?; // index
    }

    if kind == MSG_RSP_LCB {
        buf.read_unsigned_byte()?; // phone length
        loop {
            let b = buf.read_unsigned_byte()?;
            if b & 0xf == 0xf || b & 0xf0 == 0xf0 {
                break;
            }
        }
    }

    if kind == MSG_RSP_COMPRESSED {
        return decode_compressed(ctx, &session, buf).map(Some);
    }

    let mut positions = Vec::new();
    for _ in 0..buf.read_unsigned_byte()? {
        let mut position = ctx.new_position(&session);

        position.set(Position::KEY_BATTERY_LEVEL, battery);
        position.set(Position::KEY_POWER, power);
        position.set(Position::KEY_SATELLITES, satellites);

        read_binary_location(buf, &mut position)?;

        positions.push(position);
    }
    Ok(Some(positions))
}

/// One point per second, most of them stored as the difference from the point before.
fn decode_compressed(ctx: &Context, session: &DeviceSession, buf: &mut ByteBuf) -> Result<Vec<Position>> {
    let mut positions = Vec::new();

    let mut speed = 0;
    let mut heading = 0;
    let mut latitude = 0;
    let mut longitude = 0;
    let mut time = 0;

    for _ in 0..buf.read_unsigned_short()? {
        if time > 0 {
            time += 1;
        }

        match bits::from(buf.get_unsigned_byte(buf.reader_index())?, 8 - 2) {
            1 => {
                let mut bits = BitBuffer::new(buf.read_slice(3)?);
                bits.read_unsigned(2)?; // point attribute
                bits.read_unsigned(1)?; // fix type
                speed = bits.read_unsigned(12)?;
                heading = bits.read_unsigned(9)?;
                longitude = buf.read_int()?;
                latitude = buf.read_int()?;
                if time == 0 {
                    time = buf.read_unsigned_int()?;
                }
            }
            2 => {
                let mut bits = BitBuffer::new(buf.read_slice(5)?);
                bits.read_unsigned(2)?; // point attribute
                bits.read_unsigned(1)?; // fix type
                speed += bits.read_signed(7)?;
                heading += bits.read_signed(7)?;
                longitude += bits.read_signed(12)?;
                latitude += bits.read_signed(11)?;
            }
            _ => {
                buf.read_unsigned_byte()?; // invalid or same
                continue;
            }
        }

        let mut position = ctx.new_position(session);
        position.set_valid(true);
        position.set_time(Date::from_seconds(time));
        position.set_speed(units::knots_from_kph(speed as f64 / 10.0));
        position.set_course(heading as f64);
        position.set_longitude(longitude as f64 / 1000000.0)?;
        position.set_latitude(latitude as f64 / 1000000.0)?;

        positions.push(position);
    }

    Ok(positions)
}

fn decode_binary_event(ctx: &mut Context, buf: &mut ByteBuf) -> Decoded {
    let kind = buf.read_unsigned_byte()?;

    buf.read_unsigned_int()?; // mask
    buf.read_unsigned_short()?; // length
    buf.read_unsigned_byte()?; // device type
    buf.read_unsigned_short()?; // protocol version

    let firmware = buf.read_unsigned_short()?;

    let Some(session) = read_session(ctx, buf)? else { return Ok(None) };
    let mut position = ctx.new_position(&session);
    position.set(Position::KEY_VERSION_FW, firmware.to_string());

    position.set(Position::KEY_BATTERY_LEVEL, buf.read_unsigned_byte()?);
    position.set(Position::KEY_POWER, buf.read_unsigned_short()?);

    buf.read_unsigned_byte()?; // motion status

    position.set(Position::KEY_SATELLITES, buf.read_unsigned_byte()?);

    buf.skip_bytes(match kind {
        MSG_EVT_BPL => 2,               // backup battery voltage
        MSG_EVT_VGN | MSG_EVT_VGF => 7, // reserved, report type, ignition duration
        MSG_EVT_UPD => 3,               // code, retry
        MSG_EVT_IDF => 4,               // idling duration
        MSG_EVT_GSS => 5,               // gps signal status, reserved
        MSG_EVT_GES => 12,              // geofence id, enable, trigger mode, radius, check interval
        MSG_EVT_GPJ => 2,               // cw jamming value, gps jamming state
        MSG_EVT_RMD | MSG_EVT_JDS => 1, // roaming state or jamming state
        MSG_EVT_CRA => 1,               // crash counter
        MSG_EVT_UPC => 3,               // command id, result
        _ => 0,
    })?;

    buf.read_unsigned_byte()?; // count

    read_binary_location(buf, &mut position)?;

    Ok(Some(vec![position]))
}

fn decode_binary_information(ctx: &mut Context, buf: &mut ByteBuf) -> Decoded {
    let kind = buf.read_unsigned_byte()?;

    buf.read_unsigned_int()?; // mask
    buf.read_unsigned_short()?; // length

    let Some(session) = read_session(ctx, buf)? else { return Ok(None) };
    let mut position = ctx.new_position(&session);

    buf.read_unsigned_byte()?; // device type
    buf.read_unsigned_short()?; // protocol version

    position.set(Position::KEY_VERSION_FW, buf.read_unsigned_short()?.to_string());

    if kind == MSG_INF_VER {
        buf.read_unsigned_short()?; // hardware version
        buf.read_unsigned_short()?; // mcu version
        buf.read_unsigned_short()?; // reserved
    }

    buf.read_unsigned_byte()?; // motion status
    buf.read_unsigned_byte()?; // reserved

    position.set(Position::KEY_SATELLITES, buf.read_unsigned_byte()?);

    buf.read_unsigned_byte()?; // mode
    buf.skip_bytes(7)?; // last fix time
    buf.read_unsigned_byte()?; // reserved
    buf.read_unsigned_byte()?;
    buf.read_unsigned_short()?; // response report mask
    buf.read_unsigned_short()?; // ign interval
    buf.read_unsigned_short()?; // igf interval
    buf.read_unsigned_int()?; // reserved
    buf.read_unsigned_byte()?; // reserved

    if kind == MSG_INF_BAT {
        position.set(Position::KEY_CHARGE, buf.read_unsigned_byte()? != 0);
        position.set(Position::KEY_POWER, buf.read_unsigned_short()? as f64 / 1000.0);
        position.set(Position::KEY_BATTERY, buf.read_unsigned_short()? as f64 / 1000.0);
        position.set(Position::KEY_BATTERY_LEVEL, buf.read_unsigned_byte()?);
    }

    buf.skip_bytes(10)?; // iccid

    if kind == MSG_INF_CSQ {
        position.set(Position::KEY_RSSI, buf.read_unsigned_byte()?);
        buf.read_unsigned_byte()?;
    }

    buf.read_unsigned_byte()?; // time zone flags
    buf.read_unsigned_short()?; // time zone offset

    if kind == MSG_INF_GIR {
        buf.read_unsigned_byte()?; // gir trigger
        buf.read_unsigned_byte()?; // cell number
        position.set_network(read_cell_tower(buf)?);
        buf.read_unsigned_byte()?; // ta
        buf.read_unsigned_byte()?; // rx level
    }

    let time = read_time(buf)?;
    ctx.last_location(&mut position, time);

    Ok(Some(vec![position]))
}

fn read_variable_length(buf: &mut ByteBuf) -> Result<i32> {
    let value = buf.read_unsigned_byte()?;
    Ok(if bits::check(value, 7) { bits::to(value, 7) << 8 | buf.read_unsigned_byte()? } else { value })
}

fn decode_binary_records(ctx: &mut Context, buf: &mut ByteBuf) -> Decoded {
    let frame_start = buf.reader_index();

    buf.read_unsigned_byte()?; // header
    buf.read_unsigned_byte()?; // identifier
    let frame_length = buf.read_unsigned_short()?;

    if bits::check(buf.read_unsigned_byte()?, 7) {
        buf.read_unsigned_short()?; // frame count and frame number
    }

    let id = buf.read_hex(8)?;
    let Some(session) = ctx.device_session(&[java::substring_from(&id, 1)?])? else { return Ok(None) };

    buf.read_unsigned_short()?; // device type
    buf.read_unsigned_short()?; // protocol version
    buf.read_unsigned_byte()?; // custom version

    let reserved = buf.read_unsigned_byte()?;
    buf.skip_bytes(reserved)?;

    let mut positions = Vec::new();

    let records_end = frame_start + frame_length - 4; // count number, check byte and tail

    while buf.reader_index() < records_end {
        let record_start = buf.reader_index();
        let record_end = record_start + read_variable_length(buf)?.max(9);

        buf.read_unsigned_int()?; // generated time
        buf.read_unsigned_short()?; // record count number
        buf.read_unsigned_byte()?; // record id
        buf.read_unsigned_byte()?; // event code

        while buf.reader_index() < record_end {
            let data_id = read_variable_length(buf)?;
            let data_end = read_variable_length(buf)? + buf.reader_index();

            if data_id == 0x52 {
                let mut position = ctx.new_position(&session);

                position.set_valid(bits::between(buf.read_unsigned_byte()?, 2, 4) == 0b10);
                position.set_longitude(buf.read_int()? as f64 / 1000000.0)?;
                position.set_latitude(buf.read_int()? as f64 / 1000000.0)?;
                position.set_time(Date::from_seconds(buf.read_unsigned_int()?));
                position.set_speed(units::knots_from_kph(buf.read_unsigned_short()? as f64 / 10.0));

                position.set(Position::KEY_HDOP, buf.read_unsigned_byte()? as f64 / 10.0);
                position.set_course(buf.read_unsigned_short()? as f64);
                position.set_altitude(buf.read_unsigned_medium()? as f64 / 10.0);
                position.set(Position::KEY_SATELLITES, buf.read_unsigned_byte()?);

                positions.push(position);
            }

            buf.set_reader_index(data_end)?;
        }

        buf.set_reader_index(record_end)?;
    }

    Ok(Some(positions))
}

// ---- text format ----

static DATE_FORMAT: LazyLock<DateFormat> = LazyLock::new(|| DateFormat::new("yyyyMMddHHmmss").with_zone(TimeZone::UTC));

/// Java `MODELS_NO_LOCATION_EXTRAS`.
fn has_no_location_extras(model: &str) -> bool {
    matches!(model, "GL320M" | "GT500MA" | "GT501" | "ATWG7" | "ATPLUS")
}

/// Java `GV35.CEU`.
fn is_gv35x_ceu(model: &str) -> bool {
    model.starts_with("GV35") && model.ends_with("CEU") && java::len(model) == 8
}

/// Java `PROTOCOL_MODELS`, by the start of the protocol version.
fn protocol_model(prefix: &str) -> &'static str {
    match prefix {
        "02" => "GL200",
        "04" => "GV200",
        "06" => "GV300",
        "07" => "GT500",
        "08" => "GMT100",
        "09" => "GV50P",
        "0F" => "GV55",
        "10" => "GV55 LITE",
        "11" => "GL500",
        "12" => "ATPLUS",
        "1A" => "GL300",
        "1F" => "GV500",
        "21" => "GL200",
        "25" => "GV300",
        "27" => "GV300W",
        "28" => "GL300VC",
        "2C" => "GL300W",
        "2D" => "GV500VC",
        "2E" => "GL53MG",
        "2F" => "GV55",
        "4F" => "GV56",
        "30" => "GL300",
        "31" => "GV65",
        "35" => "GV200",
        "36" => "GV500",
        "3F" => "GMT100",
        "40" => "GL500",
        "41" => "GV75W",
        "42" => "GT501",
        "44" => "GL530",
        "45" => "GB100",
        "50" => "GV55W",
        "52" => "GL50",
        "55" => "GL50B",
        "5E" => "GV500MAP",
        "6E" => "GV310LAU",
        "74" => "GV350CEU",
        "BD" => "CV200",
        "C2" => "GV600M",
        "C3" => "GL320M",
        "DC" => "GV600MG",
        "DE" => "GL500M",
        "DF" => "CV100LG",
        "F1" => "GV350M",
        "F8" => "GV800W",
        "FC" => "GV600W",
        "FE" => "GV50M",
        "802004" => "GV58LAU",
        "802005" => "GV355CEU",
        "80201E" => "GV30CEU",
        "802021" => "GV30CAU",
        _ => "",
    }
}

/// The configured model of the device, or the one its protocol version stands for.
fn device_model(ctx: &Context, session: &DeviceSession, protocol_version: &str) -> Result<String> {
    if let Some(declared) = ctx.session_model(session).filter(|model| !model.is_empty()) {
        return Ok(declared.to_uppercase());
    }
    let length = if java::len(protocol_version) > 6 { 6 } else { 2 };
    Ok(protocol_model(java::substring(protocol_version, 0, length)?).to_owned())
}

/// Values of a message, read one after another. Every `v[index++]` of the Java code is a call of `next`,
/// so a message that ends too early is an error at the same place.
struct Fields<'a> {
    values: &'a [&'a str],
    index: i32,
}

impl<'a> Fields<'a> {
    fn new(values: &'a [&'a str], index: i32) -> Self {
        Self { values, index }
    }

    fn len(&self) -> i32 {
        self.values.len() as i32
    }

    fn at(&self, index: i32) -> Result<&'a str> {
        java::at(self.values, index)
    }

    /// The value `offset` places after the next one, which stays unread.
    fn peek(&self, offset: i32) -> Result<&'a str> {
        self.at(self.index.wrapping_add(offset))
    }

    fn skip(&mut self, count: i32) {
        self.index = self.index.wrapping_add(count);
    }

    fn next(&mut self) -> Result<&'a str> {
        let value = self.peek(0)?;
        self.index += 1;
        Ok(value)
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

    /// The next value, or `None` if it's empty.
    fn filled(&mut self) -> Result<Option<&'a str>> {
        Ok(Some(self.next()?).filter(|value| !value.is_empty()))
    }

    /// A value that is only there if a bit of the mask is set. `None` if it's absent or empty.
    fn flagged(&mut self, mask: i64, bit: i32) -> Result<Option<&'a str>> {
        if bits::check(mask, bit) { self.filled() } else { Ok(None) }
    }

    fn skip_flagged(&mut self, mask: i64, bit: i32) {
        if bits::check(mask, bit) {
            self.skip(1);
        }
    }

    /// The time the message was sent, which is the last value but one.
    fn send_time(&self) -> Result<Date> {
        DATE_FORMAT.parse(self.at(self.len() - 2)?)
    }
}

fn int(value: Option<&str>) -> Result<Option<i32>> {
    value.map(java::parse_int).transpose()
}

fn hex(value: Option<&str>) -> Result<Option<i32>> {
    value.map(|value| java::parse_int_radix(value, 16)).transpose()
}

fn hex_long(value: Option<&str>) -> Result<Option<i64>> {
    value.map(|value| java::parse_long_radix(value, 16)).transpose()
}

fn double(value: Option<&str>) -> Result<Option<f64>> {
    value.map(java::parse_double).transpose()
}

fn is_digits(text: &str, length: std::ops::RangeInclusive<usize>) -> bool {
    length.contains(&text.len()) && text.bytes().all(|b| b.is_ascii_digit())
}

fn is_hex_digits(text: &str, length: std::ops::RangeInclusive<usize>) -> bool {
    length.contains(&text.len()) && text.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Java `-?\d{1,3}\.\d{6}`.
fn is_coordinate(text: &str) -> bool {
    let digits = text.strip_prefix('-').unwrap_or(text);
    digits.split_once('.').is_some_and(|(whole, fraction)| is_digits(whole, 1..=3) && is_digits(fraction, 6..=6))
}

/// `aabbcc` as `aa:bb:cc`. Java `replaceAll("(..)", "$1:")` without the last character.
fn format_mac(value: &str) -> Result<String> {
    let mut mac = String::new();
    for (index, c) in value.chars().enumerate() {
        mac.push(c);
        if index % 2 == 1 {
            mac.push(':');
        }
    }
    mac.pop().context("empty MAC address")?;
    Ok(mac)
}

fn parse_hours(value: &str) -> Result<Option<i64>> {
    if value.is_empty() {
        return Ok(None);
    }
    let hours = java::split(value, ":");
    let part = |index: i32| if index < hours.len() as i32 { java::parse_int(hours[index as usize]) } else { Ok(0) };
    let seconds = java::parse_int(java::at(&hours, 0)?)? as i64 * 3600 + part(1)? as i64 * 60 + part(2)? as i64;
    Ok(Some(seconds * 1000))
}

fn decode_analog(position: &mut Position, index: i32, value: &str) -> Result<()> {
    if let Some(fuel) = value.strip_prefix('F') {
        position.set(format!("fuel{index}"), java::parse_int(fuel)?);
    } else {
        position.set(format!("{}{index}", Position::PREFIX_ADC), java::parse_int(value)? as f64 / 1000.0);
    }
    Ok(())
}

fn decode_status(position: &mut Position, status: &str) -> Result<()> {
    let value = java::parse_long_radix(status, 16)?;
    let length = java::len(status);
    let ignition = if length == 2 { value } else { bits::between_long(value, 2 * 8, 3 * 8) };
    if bits::check(ignition, 4) {
        position.set(Position::KEY_IGNITION, false);
    } else if bits::check(ignition, 5) {
        position.set(Position::KEY_IGNITION, true);
    }
    if length > 2 {
        let input = bits::between_long(value, 8, 2 * 8);
        let output = bits::to_long(value, 8);
        position.set(Position::KEY_INPUT, input);
        position.set(format!("{}1", Position::PREFIX_IN), bits::check(input, 1));
        position.set(format!("{}2", Position::PREFIX_IN), bits::check(input, 2));
        position.set(Position::KEY_OUTPUT, output);
        position.set(format!("{}1", Position::PREFIX_OUT), bits::check(output, 0));
        position.set(format!("{}2", Position::PREFIX_OUT), bits::check(output, 1));
    }
    Ok(())
}

// ---- patterns ----

/// Protocol version and IMEI, which follow the message type.
fn device(builder: PatternBuilder) -> PatternBuilder {
    builder
        .expression("(?:.{6}|.{10})?,") // protocol version
        .number("(d{15}|x{14}),") // imei
}

/// Java `PATTERN_LOCATION`, read by `decode_pattern_location`.
fn location(builder: PatternBuilder) -> PatternBuilder {
    builder
        .number("(d{1,2}.?d?)?,") // hdop
        .number("(d{1,3}.d)?,") // speed
        .number("(d{1,3}.?d?)?,") // course
        .number("(-?d{1,5}.d)?,") // altitude
        .number("(-?d{1,3}.d{6})?,") // longitude
        .number("(-?d{1,2}.d{6})?,") // latitude
        .number("(dddd)(dd)(dd)") // date (yyyymmdd)
        .number("(dd)(dd)(dd)")
        .optional_n(2) // time (hhmmss)
        .group_begin()
        .number(",d+") // wifi count
        .number("((?:,x{12},-d+,,,)+)") // wifi
        .group_end_with("?")
        .text(",")
        .number("(d+)?,") // mcc
        .number("(d+)?,") // mnc
        .group_begin()
        .number("(d+),") // lac
        .number("(d+),") // cid
        .or()
        .number("(x+)?,") // lac
        .number("(x+)?,") // cid
        .group_end()
        .number("(?:d+|(d+.d))?,") // rssi / odometer
}

/// Optional send time, read by `decode_device_time`, and the count number.
fn send_time(builder: PatternBuilder) -> PatternBuilder {
    builder
        .number("(dddd)(dd)(dd)") // date (yyyymmdd)
        .number("(dd)(dd)(dd)")
        .optional_n(2) // time (hhmmss)
        .text(",")
        .number("(xxxx)") // count number
        .text("$")
        .optional()
}

static PATTERN_VER: LazyLock<Pattern> = LazyLock::new(|| {
    device(PatternBuilder::new().text("+").expression("(?:RESP|BUFF):GTVER,"))
        .expression("[^,]*,") // device name
        .expression("([^,]*),") // device type
        .number("(xxxx),") // firmware version
        .number("(xxxx),") // hardware version
        .number("(dddd)(dd)(dd)") // date (yyyymmdd)
        .number("(dd)(dd)(dd),") // time (hhmmss)
        .number("(xxxx)") // counter
        .text("$")
        .optional()
        .compile()
});

static PATTERN_OBD: LazyLock<Pattern> = LazyLock::new(|| {
    let builder = device(PatternBuilder::new().text("+RESP:GTOBD,"))
        .expression("(?:[0-9A-Z]{17})?,") // vin
        .expression("[^,]{0,20},") // device name
        .expression("[01],") // report type
        .number("x{1,8},") // report mask
        .expression("(?:[0-9A-Z]{17})?,") // vin
        .number("[01],") // obd connect
        .number("(?:d{1,5})?,") // obd voltage
        .number("(?:x{8})?,") // support pids
        .number("(d{1,5})?,") // engine rpm
        .number("(d{1,3})?,") // speed
        .number("(-?d{1,3})?,") // coolant temp
        .number("(d+.?d*|Inf|NaN)?,") // fuel consumption
        .number("(d{1,5})?,") // dtcs cleared distance
        .number("(?:d{1,5})?,")
        .expression("([01])?,") // obd connect
        .number("(d{1,3})?,") // number of dtcs
        .number("(x*),") // dtcs
        .number("(d{1,3})?,") // throttle
        .number("(?:d{1,3})?,") // engine load
        .number("(d{1,3})?,") // fuel level
        .expression("(?:[0-9A],)?") // obd protocol
        .number("(d+),"); // odometer
    send_time(location(builder).number("(d{1,7}.d)?,")).compile() // odometer
});

static PATTERN_LSW: LazyLock<Pattern> = LazyLock::new(|| {
    let builder = device(PatternBuilder::new().text("+RESP:").expression("GT[LT]SW,"))
        .expression("[^,]*,") // device name
        .number("[01],") // type
        .number("([01]),"); // state
    send_time(location(builder)).compile()
});

static PATTERN_IDA: LazyLock<Pattern> = LazyLock::new(|| {
    let builder = device(PatternBuilder::new().text("+RESP:GTIDA,"))
        .expression("[^,]*,,") // device name
        .number("([^,]+),") // rfid
        .expression("[01],") // report type
        .number("1,"); // count
    let builder = location(builder)
        .number("(d+.d),") // odometer
        .text(",,,,");
    send_time(builder).compile()
});

static PATTERN_WIF: LazyLock<Pattern> = LazyLock::new(|| {
    let builder = device(PatternBuilder::new().text("+RESP:GTWIF,"))
        .expression("[^,]*,") // device name
        .number("(d+),") // count
        .number("((?:x{12},-?d+,,,,)+),,,,") // wifi
        .number("(d{1,3}),"); // battery
    send_time(builder).compile()
});

static PATTERN_WIFI: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(r"([0-9a-fA-F]{12}),(-?\d+),,,,"));

static PATTERN_GSM: LazyLock<Pattern> = LazyLock::new(|| {
    let builder = device(PatternBuilder::new().text("+RESP:GTGSM,"))
        .expression("(?:STR|CTN|NMR|RTL),") // fix type
        .expression("(.*)"); // cells
    send_time(builder).compile()
});

static PATTERN_PNA: LazyLock<Pattern> = LazyLock::new(|| {
    let builder = device(PatternBuilder::new().text("+RESP:GT").expression("P[NF]A,")).expression("[^,]*,"); // device name
    send_time(builder).compile()
});

static PATTERN_DAR: LazyLock<Pattern> = LazyLock::new(|| {
    let builder = device(PatternBuilder::new().text("+RESP:GTDAR,"))
        .expression("[^,]*,") // device name
        .number("(d),") // warning type
        .number("(d{1,2}),,,"); // fatigue degree
    send_time(location(builder).any()).compile()
});

static PATTERN_DTT: LazyLock<Pattern> = LazyLock::new(|| {
    let builder = device(PatternBuilder::new().text("+RESP:GTDTT,"))
        .expression("[^,]*,,,") // device name
        .number("d,") // data type
        .number("d+,") // data length
        .number("(x+),"); // data
    send_time(builder).compile()
});

static PATTERN_BAA: LazyLock<Pattern> = LazyLock::new(|| {
    let builder = device(PatternBuilder::new().text("+RESP:GTBAA,"))
        .expression("[^,]*,") // device name
        .number("x+,") // index
        .number("d,") // accessory type
        .number("d,") // accessory model
        .number("x+,") // alarm type
        .number("(x{4}),") // append mask
        .expression("((?:[^,]+,){0,6})"); // accessory optionals
    send_time(location(builder).any()).compile()
});

static PATTERN_BID: LazyLock<Pattern> = LazyLock::new(|| {
    let builder = device(PatternBuilder::new().text("+RESP:GTBID,"))
        .expression("[^,]*,") // device name
        .number("d,") // count
        .number("d,") // accessory model
        .number("(x{4}),") // append mask
        .expression("((?:[^,]+,){0,2})"); // accessory optionals
    send_time(location(builder).any()).compile()
});

static PATTERN_LSA: LazyLock<Pattern> = LazyLock::new(|| {
    let builder = device(PatternBuilder::new().text("+RESP:GTLSA,"))
        .expression("[^,]*,") // device name
        .number("d,") // event state 1
        .number("d,") // event state 2
        .number("d+,"); // number
    let builder = location(builder)
        .number("d+,") // bit error rate
        .number("(d),") // light level
        .number("(d+),") // battery level
        .number("[01],") // mode selection
        .number("[01]?,") // movement status
        .number("(-?d+.d)?,"); // temperature
    send_time(builder).compile()
});

/// Starts a position if the whole sentence matches and the device is known.
fn init_position(ctx: &mut Context, parser: &mut Parser) -> Result<Option<Position>> {
    if !parser.matches() {
        return Ok(None);
    }
    let session = ctx.device_session(&[parser.next_str()?])?;
    Ok(session.map(|session| ctx.new_position(&session)))
}

fn decode_pattern_location(ctx: &Context, position: &mut Position, parser: &mut Parser) -> Result<()> {
    let hdop = parser.next_double()?;
    position.set_valid(hdop.is_none_or(|hdop| hdop > 0.0));
    position.set(Position::KEY_HDOP, hdop);

    position.set_speed(units::knots_from_kph(parser.next_double_or(0.0)?));
    position.set_course(parser.next_double_or(0.0)?);
    position.set_altitude(parser.next_double_or(0.0)?);

    if parser.has_next_n(8) {
        position.set_valid(true);
        position.set_longitude(parser.next_double_or(0.0)?)?;
        position.set_latitude(parser.next_double_or(0.0)?)?;
        position.set_time(parser.next_date_time()?);
    } else {
        ctx.last_location(position, None);
    }

    let mut network = Network::new();

    if parser.has_next() {
        let values = java::split(parser.next_str()?, ",");
        for i in (0..values.len() as i32).step_by(5) {
            let mac = format_mac(java::at(&values, i + 1)?)?;
            network.add_wifi_access_point(WifiAccessPoint::new(mac, java::parse_int(java::at(&values, i + 2)?)?));
        }
    }

    // All six values are never there at once, so Traccar skips the cell here. Kept as it is.
    if parser.has_next_n(6) {
        let mcc = parser.next_int_or(0)?;
        let mnc = parser.next_int_or(0)?;
        if parser.has_next_n(2) {
            let tower = CellTower::new(mcc, mnc, parser.next_int_or(0)?, parser.next_int_or(0)? as i64);
            network.add_cell_tower(tower);
        }
        if parser.has_next_n(2) {
            let tower = CellTower::new(mcc, mnc, parser.next_hex_int_or(0)?, parser.next_hex_int_or(0)? as i64);
            network.add_cell_tower(tower);
        }
    }

    set_network(position, network);

    if parser.has_next() {
        position.set(Position::KEY_ODOMETER, parser.next_double_or(0.0)? * 1000.0);
    }
    Ok(())
}

/// Sets the network unless nothing was added to it.
fn set_network(position: &mut Position, network: Network) {
    if network.wifi_access_points.is_some() || network.cell_towers.is_some() {
        position.set_network(network);
    }
}

fn decode_location(ctx: &Context, position: &mut Position, model: &str, v: &mut Fields) -> Result<()> {
    position.set(Position::KEY_HDOP, double(v.filled()?)?);

    position.set_speed(units::knots_from_kph(double(v.filled()?)?.unwrap_or(0.0)));
    position.set_course(double(v.filled()?)?.unwrap_or(0.0));
    position.set_altitude(double(v.filled()?)?.unwrap_or(0.0));

    if !v.peek(0)?.is_empty() && !v.peek(1)?.is_empty() && !v.peek(2)?.is_empty() {
        position.set_valid(true);
        position.set_longitude(v.next_double()?)?;
        position.set_latitude(v.next_double()?)?;
        position.set_time(DATE_FORMAT.parse(v.next()?)?);
    } else {
        v.skip(3);
        ctx.last_location(position, None);
    }

    let mut network = Network::new();

    if java::len(v.peek(1)?) == 12 {
        for _ in 0..v.next_int()? {
            let mac = format_mac(v.next()?)?;
            network.add_wifi_access_point(WifiAccessPoint::new(mac, v.next_int()?));
            v.skip(3); // reserved
        }
    }

    if !v.peek(0)?.is_empty() {
        network.add_cell_tower(CellTower::new(
            v.next_int()?,
            v.next_int()?,
            v.next_hex()?,
            java::parse_long_radix(v.next()?, 16)?,
        ));
    } else {
        v.skip(4);
    }

    if model == "GT500" {
        let mac = v.peek(0)?;
        if !mac.is_empty() {
            network.add_wifi_access_point(WifiAccessPoint::new(format_mac(mac)?, java::parse_int(v.peek(1)?)?));
        }
        v.skip(2); // mac and rssi
    }

    set_network(position, network);

    let gl5 = model.starts_with("GL5");
    if gl5 || matches!(model, "GT500MA" | "GT501" | "ATWG7" | "ATPLUS") {
        let rssi = v.filled()?;
        if model != "ATPLUS" {
            position.set(Position::KEY_RSSI, int(rssi)?);
        }
        if gl5 {
            v.skip(1); // csq ber
        }
    }

    if model == "GL53MG" {
        position.set(Position::KEY_SATELLITES, int(v.filled()?)?);
    } else if !has_no_location_extras(model) {
        decode_location_extras(position, v)?;
    }
    Ok(())
}

fn decode_location_extras(position: &mut Position, v: &mut Fields) -> Result<()> {
    let Some(value) = v.filled()? else { return Ok(()) };
    if value.contains('.') {
        position.set(Position::KEY_ODOMETER, java::parse_double(value)? * 1000.0);
    } else {
        let append_mask = java::parse_int_radix(value, 16)? as i64;
        if bits::check(append_mask, 0) {
            position.set(Position::KEY_SATELLITES, v.next_int()?);
        }
        v.skip_flagged(append_mask, 1); // trigger type
        v.skip_flagged(append_mask, 4); // gnss jamming state
    }
    Ok(())
}

/// A number after an optional unit letter. `None` for the units in `ignored`.
fn unit_value(value: Option<&str>, prefixes: &[char], ignored: Option<char>) -> Result<Option<f64>> {
    let value = value.filter(|value| ignored.is_none_or(|unit| !value.starts_with(unit)));
    double(value.map(|value| value.strip_prefix(prefixes).unwrap_or(value)))
}

fn decode_can_fields(position: &mut Position, model: &str, v: &mut Fields) -> Result<()> {
    let mask = java::parse_long_radix(v.next()?, 16)?;

    position.set(Position::KEY_VIN, v.flagged(mask, 0)?);
    position.set(Position::KEY_IGNITION, int(v.flagged(mask, 1)?)?.map(|value| value > 0));
    if let Some(value) = v.flagged(mask, 2)?.and_then(|value| value.strip_prefix('H')) {
        position.set(Position::KEY_OBD_ODOMETER, java::parse_long(value)? * 100);
    }
    position.set(Position::KEY_FUEL_USED, unit_value(v.flagged(mask, 3)?, &['L'], Some('K'))?);
    position.set(Position::KEY_RPM, int(v.flagged(mask, 5)?)?);
    position.set(Position::KEY_OBD_SPEED, int(v.flagged(mask, 4)?)?);
    position.set(Position::KEY_COOLANT_TEMP, int(v.flagged(mask, 6)?)?);
    let consumption = v.flagged(mask, 7)?.and_then(|value| value.strip_prefix("L/H"));
    position.set(Position::KEY_FUEL_CONSUMPTION, double(consumption)?);
    if let Some(value) = v.flagged(mask, 8)? {
        position.set(Position::KEY_FUEL, java::parse_double(java::substring_from(value, 1)?)?);
    }
    if let Some(value) = v.flagged(mask, 9)? {
        position.set("range", java::parse_long(value)? * 100);
    }
    position.set(Position::KEY_THROTTLE, int(v.flagged(mask, 10)?)?);
    position.set(Position::KEY_HOURS, double(v.flagged(mask, 11)?)?.map(units::ms_from_hours_f64));
    position.set(Position::KEY_DRIVING_TIME, double(v.flagged(mask, 12)?)?);
    position.set("idleHours", double(v.flagged(mask, 13)?)?);
    position.set("idleFuelConsumption", unit_value(v.flagged(mask, 14)?, &['L'], Some('K'))?);
    position.set(Position::KEY_AXLE_WEIGHT, int(v.flagged(mask, 15)?)?);
    position.set("tachographInfo", hex(v.flagged(mask, 16)?)?);
    position.set("indicators", hex(v.flagged(mask, 17)?)?);
    position.set("lights", hex(v.flagged(mask, 18)?)?);
    position.set("doors", hex(v.flagged(mask, 19)?)?);
    position.set("vehicleOverspeed", double(v.flagged(mask, 20)?)?);
    position.set("engineOverspeed", double(v.flagged(mask, 21)?)?);
    if model == "GV350M" {
        v.skip_flagged(mask, 22); // impulse distance
        v.skip_flagged(mask, 23); // gross vehicle weight
        v.skip_flagged(mask, 24); // catalyst liquid level
    } else if is_gv35x_ceu(model) {
        v.skip_flagged(mask, 23); // engine cold starts
        v.skip_flagged(mask, 24); // engine all starts
        v.skip_flagged(mask, 25); // engine starts by ignition
        v.skip_flagged(mask, 26); // total engine cold running time
        v.skip_flagged(mask, 27); // handbrake applies during ride
    }

    let ext = hex_long(v.flagged(mask, 29)?)?.unwrap_or(0);
    position.set("adBlueLevel", unit_value(v.flagged(ext, 0)?, &['L', 'P'], None)?);
    position.set("axleWeight1", int(v.flagged(ext, 1)?)?);
    position.set("axleWeight3", int(v.flagged(ext, 2)?)?);
    position.set("axleWeight4", int(v.flagged(ext, 3)?)?);
    v.skip_flagged(ext, 4); // tachograph overspeed
    v.skip_flagged(ext, 5); // tachograph motion
    v.skip_flagged(ext, 6); // tachograph direction
    let analog = int(v.flagged(ext, 7)?)?;
    position.set(format!("{}1", Position::PREFIX_ADC), analog.map(|value| value as f64 / 1000.0));
    position.set("pedalBraking", int(v.flagged(ext, 8)?)?);
    position.set("engineBraking", int(v.flagged(ext, 9)?)?);
    position.set("kickDowns", int(v.flagged(ext, 10)?)?);
    position.set("engineSpeedTime", double(v.flagged(ext, 11)?)?);
    position.set("cruiseTime", double(v.flagged(ext, 12)?)?);
    position.set("kickDownTime", double(v.flagged(ext, 13)?)?);
    position.set("brakeCount", int(v.flagged(ext, 14)?)?);
    position.set("driver1Card", v.flagged(ext, 15)?);
    position.set("driver2Card", v.flagged(ext, 16)?);
    position.set("driver1Name", v.flagged(ext, 17)?);
    position.set("driver2Name", v.flagged(ext, 18)?);
    position.set("registration", v.flagged(ext, 19)?);
    position.set("expansionInfo", hex(v.flagged(ext, 20)?)?);
    position.set("rapidBrakings", int(v.flagged(ext, 21)?)?);
    position.set("rapidAccelerations", int(v.flagged(ext, 22)?)?);
    position.set("engineTorque", double(v.flagged(ext, 23)?)?);
    position.set("serviceDistance", double(v.flagged(ext, 24)?)?);
    v.skip_flagged(ext, 25); // ambient temperature
    if !is_gv35x_ceu(model) {
        v.skip_flagged(ext, 26); // tachograph driver1 working time mask
        v.skip_flagged(ext, 27); // tachograph driver2 working time mask
    }
    if bits::check(ext, 28) {
        let count = v.filled()?.filter(|_| is_gv35x_ceu(model));
        let count = int(count)?.unwrap_or(0);
        if count > 0 {
            position.set(Position::KEY_DTCS, decode_dtcs(v, count)?);
        }
        v.skip(count); // dtc codes
    }
    v.skip_flagged(ext, 29); // gaseous fuel level
    v.skip_flagged(ext, 30); // tachograph information expand

    let can = hex_long(v.flagged(ext, 31)?)?.unwrap_or(0);
    v.skip_flagged(can, 0); // retarder usage
    v.skip_flagged(can, 1); // power mode
    if model != "GV350CEU" {
        v.skip_flagged(can, 2); // tachograph timestamp
    }
    if is_gv35x_ceu(model) {
        for bit in 4..=12 {
            v.skip_flagged(can, bit);
        }
        v.skip_flagged(can, 14); // gross vehicle weight
        if bits::check(can, 15) {
            let count = int(v.filled()?)?.unwrap_or(0);
            v.skip(count.wrapping_mul(5)); // axle, wheel, pressure, temperature, status
        }
        for bit in 16..=19 {
            v.skip_flagged(can, bit);
        }
        if bits::check(can, 3) {
            skip_masked(v)?; // e-genset data
        }
        if bits::check(mask, 28) {
            skip_masked(v)?; // electric vehicle data
        }
    }
    if model == "GV355CEU" {
        for bit in 26..=27 {
            if bits::check(ext, bit) {
                skip_masked(v)?; // tachograph working time
            }
        }
    }
    Ok(())
}

/// Skips a mask and one value for each of its bits.
fn skip_masked(v: &mut Fields) -> Result<()> {
    let mask = hex_long(v.filled()?)?.unwrap_or(0);
    v.skip(mask.count_ones() as i32);
    Ok(())
}

/// Joins the next values without reading past them. As in Java, missing ones become `null`.
fn decode_dtcs(v: &Fields, count: i32) -> Result<String> {
    if count > MAX_FRAME_LENGTH_LARGE || v.index > v.len() {
        bail!("{count} codes exceed the message");
    }
    let codes: Vec<&str> = (0..count).map(|offset| v.peek(offset).unwrap_or("null")).collect();
    Ok(codes.join(" "))
}

/// What the values after the locations of a fixed report depend on.
struct FixedReport<'a> {
    model: &'a str,
    extended: bool,
    mask: i64,
    power: Option<f64>,
    report_type: Option<i32>,
}

fn decode_fixed_report_details(position: &mut Position, report: &FixedReport, v: &mut Fields) -> Result<()> {
    let &FixedReport { model, extended, mask, power, report_type } = report;

    let short_format =
        matches!(model, "GL200" | "GL300" | "GL300W" | "GL300VC" | "GT500" | "GT501" | "ATWG7" | "ATPLUS");
    if !extended && short_format {
        if let Some(report_type) = report_type.filter(|_| model == "ATWG7") {
            position.set(Position::KEY_MOTION, bits::check(report_type, 0));
            position.set(Position::KEY_CHARGE, bits::check(report_type, 1));
        }
        if model == "GT501" || model == "ATWG7" {
            v.skip(1); // location mode / network
        }
        if let Some(value) = v.filled()? {
            if value.contains('.') {
                position.set(Position::KEY_ODOMETER, java::parse_double(value)? * 1000.0);
            } else {
                position.set(Position::KEY_BATTERY_LEVEL, java::parse_int(value)?);
            }
        }
        return Ok(());
    }

    position.set(Position::KEY_POWER, power.filter(|&power| power > 0.0));

    let gl5 = model.starts_with("GL5");
    let gv50m = model.starts_with("GV50M");
    let gv600m = model.starts_with("GV600M");

    if !gl5 {
        position.set(Position::KEY_ODOMETER, double(v.filled()?)?.map(|value| value * 1000.0));
    }
    if v.index == v.len() - 2 {
        return Ok(());
    }
    if !gl5 && model != "GL320M" {
        position.set(Position::KEY_HOURS, parse_hours(v.next()?)?);
        if !gv50m && let Some(value) = v.filled()? {
            decode_analog(position, 1, value)?;
        }
        if model != "GV350M"
            && !gv600m
            && !gv50m
            && (!extended || model.starts_with("GV") && !model.starts_with("GV6"))
            && let Some(value) = v.filled()?
        {
            decode_analog(position, 2, value)?;
        }
    }
    if matches!(model, "GV200" | "GV310LAU" | "GV350CEU") {
        if let Some(value) = v.filled()? {
            decode_analog(position, 3, value)?;
        }
    } else if model.starts_with("GV3") && model.ends_with("CEU") || gv600m || matches!(model, "GV58LAU" | "GV30CAU") {
        v.skip(1); // reserved
    }

    if gl5 {
        position.set(Position::KEY_BATTERY_LEVEL, int(v.filled()?)?);
        v.skip(1); // mode selection
        position.set(Position::KEY_MOTION, int(v.filled()?)?.map(|value| value > 0));
        if !extended {
            if model == "GL53MG" {
                v.skip(2); // radio access technology and band
            } else {
                position.set(format!("{}1", Position::PREFIX_TEMP), double(v.filled()?)?);
            }
        }
    } else if model == "GV200" {
        position.set(Position::KEY_INPUT, hex(v.filled()?)?);
        position.set(Position::KEY_OUTPUT, hex(v.filled()?)?);
        v.skip(1); // uart device type
    } else if model == "GL320M" {
        position.set(Position::KEY_BATTERY_LEVEL, int(v.filled()?)?);
        position.set("externalBattery", int(v.flagged(mask, 7)?)?);
    } else {
        position.set(Position::KEY_BATTERY_LEVEL, int(v.filled()?)?);
        if let Some(status) = v.filled()? {
            decode_status(position, status)?;
        }
        if extended {
            v.skip(1); // reserved / uart device type / external power 2
        } else if model != "GV350M" && !gv600m && !gv50m {
            position.set(Position::KEY_RPM, int(v.filled()?)?);
            v.skip(1); // fuel consumption
            position.set(Position::KEY_FUEL, int(v.filled()?)?);
        }
    }

    decode_accessories(position, model, mask, v)
}

/// The parts of an extended report, each present if its bit of the mask is set.
fn decode_accessories(position: &mut Position, model: &str, mask: i64, v: &mut Fields) -> Result<()> {
    let gv350m = model == "GV350M";

    if !gv350m {
        position.set(Position::KEY_FUEL, hex(v.flagged(mask, 0)?)?);
    }

    if bits::check(mask, 29) {
        v.skip(2); // reserved
        let data_mask = v.next_hex()? as i64;
        position.set(Position::KEY_FUEL, hex_long(v.flagged(data_mask, 0)?)?);
        v.skip_flagged(data_mask, 1); // fuel height
    }

    if bits::check(mask, 1) {
        for i in 1..=v.next_int()? {
            v.skip(1); // id
            v.skip(1); // type
            let temperature = hex(v.filled()?)?.map(|value| value as i16 as f64 * 0.0625);
            position.set(format!("{}{i}", Position::PREFIX_TEMP), temperature);
        }
    }

    if bits::check(mask, 2) {
        v.skip(1); // can bus state
        decode_can_fields(position, model, v)?;
    }

    if (bits::check(mask, 3) || bits::check(mask, 4) || bits::check(mask, 0) && gv350m) && v.index < v.len() - 2 {
        // Every turn moves on by at least one value, so more turns than values change nothing.
        for _ in 0..v.next_int()?.min(v.len() + 1) {
            v.skip(1); // type
            if gv350m {
                v.skip(1); // uart id
                if bits::check(mask, 0) {
                    position.set(Position::KEY_FUEL, v.next_hex()?);
                }
            }
            if bits::check(mask, 3) {
                position.set(Position::KEY_FUEL, v.next_double()?);
            }
            v.skip_flagged(mask, 4); // volume
            v.skip_flagged(mask, 10); // fuel temperature
        }
    }

    if bits::check(mask, 7) && model != "GL320M" {
        for _ in 0..v.next_int()? {
            v.skip(1); // serial number
            let kind = v.next_int()?;
            v.skip(1); // temperature
            if kind == 2 {
                v.skip(1); // humidity
            }
        }
    }

    if bits::check(mask, 8) && model != "GL320M" {
        for i in 1..=v.next_int()? {
            decode_tag(position, model, i, v)?;
        }
    }
    Ok(())
}

/// A Bluetooth accessory.
fn decode_tag(position: &mut Position, model: &str, i: i32, v: &mut Fields) -> Result<()> {
    v.skip(1); // index
    v.skip(1); // type
    v.skip(1); // model
    if model.starts_with("GV600M") {
        v.skip(1); // raw data length
    }
    v.skip(1); // raw data
    let mask = v.next_hex()? as i64;
    v.skip_flagged(mask, 0); // name
    position.set(format!("tag{i}Id"), v.flagged(mask, 1)?);
    v.skip_flagged(mask, 2); // status
    v.skip_flagged(mask, 3); // battery level
    position.set(format!("tag{i}Temp"), double(v.flagged(mask, 4)?)?);
    position.set(format!("tag{i}Humidity"), int(v.flagged(mask, 5)?)?);
    v.skip_flagged(mask, 7); // input / output
    v.skip_flagged(mask, 8); // event notification
    v.skip_flagged(mask, 9); // tire pressure
    v.skip_flagged(mask, 10); // timestamp
    v.skip_flagged(mask, 11); // enhanced temperature
    v.skip_flagged(mask, 12); // magnet
    position.set(format!("tag{i}Battery"), int(v.flagged(mask, 13)?)?);
    v.skip_flagged(mask, 14); // relay
    Ok(())
}

fn decode_ack(ctx: &mut Context, values: &[&str]) -> Decoded {
    let v = Fields::new(values, 0);
    let Some(session) = ctx.device_session(&[v.at(2)?])? else { return Ok(None) };
    if v.at(0)? == "+ACK:GTHBD" {
        ctx.write(format!("+SACK:GTHBD,{},{}$", v.at(1)?, v.at(v.len() - 1)?));
        return Ok(None);
    }
    let mut position = ctx.new_position(&session);
    ctx.last_location(&mut position, v.send_time()?);
    position.set_valid(false);
    position.set(Position::KEY_RESULT, v.at(0)?);
    Ok(Some(vec![position]))
}

fn decode_ver(ctx: &mut Context, sentence: &str) -> Decoded {
    let mut parser = Parser::new(&PATTERN_VER, sentence);
    let Some(mut position) = init_position(ctx, &mut parser)? else { return Ok(None) };

    position.set("deviceType", parser.next());
    position.set(Position::KEY_VERSION_FW, parser.next_hex_int()?);
    position.set(Position::KEY_VERSION_HW, parser.next_hex_int()?);

    let time = parser.next_date_time()?;
    ctx.last_location(&mut position, time);

    Ok(Some(vec![position]))
}

fn decode_wif(ctx: &mut Context, sentence: &str) -> Decoded {
    let mut parser = Parser::new(&PATTERN_WIF, sentence);
    let Some(mut position) = init_position(ctx, &mut parser)? else { return Ok(None) };

    ctx.last_location(&mut position, None);

    let mut network = Network::new();

    parser.next_int()?; // count
    let mut wifi = Parser::new(&PATTERN_WIFI, parser.next_str()?);
    while wifi.find() {
        let mac = format_mac(wifi.next_str()?)?;
        network.add_wifi_access_point(WifiAccessPoint::new(mac, java::parse_int(wifi.next_str()?)?));
    }

    position.set_network(network);

    position.set(Position::KEY_BATTERY_LEVEL, parser.next_int()?);

    Ok(Some(vec![position]))
}

fn decode_gsm(ctx: &mut Context, sentence: &str) -> Decoded {
    let mut parser = Parser::new(&PATTERN_GSM, sentence);
    let Some(mut position) = init_position(ctx, &mut parser)? else { return Ok(None) };

    ctx.last_location(&mut position, None);

    let mut network = Network::new();

    let data = java::split(parser.next_str()?, ",");
    for i in 0..6 {
        let mut cell = Fields::new(&data, i * 6);
        if !cell.peek(0)?.is_empty() {
            network.add_cell_tower(read_text_cell_tower(&mut cell)?);
        }
    }

    position.set_network(network);

    Ok(Some(vec![position]))
}

/// Country, network, area, cell and signal strength.
fn read_text_cell_tower(v: &mut Fields) -> Result<CellTower> {
    Ok(CellTower::with_signal(v.next_int()?, v.next_int()?, v.next_hex()?, v.next_hex()? as i64, v.next_int()?))
}

fn decode_pna(ctx: &mut Context, sentence: &str) -> Decoded {
    let mut parser = Parser::new(&PATTERN_PNA, sentence);
    let Some(mut position) = init_position(ctx, &mut parser)? else { return Ok(None) };

    ctx.last_location(&mut position, None);

    position.add_alarm(if sentence.contains("PNA") { Position::ALARM_POWER_ON } else { Position::ALARM_POWER_OFF });

    Ok(Some(vec![position]))
}

fn decode_lbs(ctx: &mut Context, values: &[&str]) -> Decoded {
    let mut v = Fields::new(values, 2); // header, protocol version
    let Some(session) = ctx.device_session(&[v.next()?])? else { return Ok(None) };
    let mut position = ctx.new_position(&session);

    v.skip(1); // device name
    v.skip(1); // trigger type
    v.skip(1); // report type
    position.set(Position::KEY_BATTERY_LEVEL, v.next_int()?);
    v.skip(1); // reserved
    v.skip(1); // motion status
    v.skip(1); // reserved
    v.skip(1); // reserved
    v.skip(1); // component expansion mask

    let mut network = Network::new();
    for _ in 0..=6 {
        if !v.peek(1)?.is_empty() {
            network.add_cell_tower(read_text_cell_tower(&mut v)?);
        } else {
            v.skip(5); // empty
        }
        v.skip(1); // reserved
    }
    position.set_network(network);

    ctx.last_location(&mut position, v.send_time()?);

    Ok(Some(vec![position]))
}

/// Alarm that a message type stands for by itself.
fn type_alarm(kind: &str) -> Option<&'static str> {
    match kind {
        "SOS" => Some(Position::ALARM_SOS),
        "SPD" => Some(Position::ALARM_OVERSPEED),
        "TOW" => Some(Position::ALARM_TOW),
        "IDL" => Some(Position::ALARM_IDLE),
        "PNA" => Some(Position::ALARM_POWER_ON),
        "PFA" => Some(Position::ALARM_POWER_OFF),
        "EPN" | "MPN" => Some(Position::ALARM_POWER_RESTORED),
        "EPF" | "MPF" => Some(Position::ALARM_POWER_CUT),
        "BPL" => Some(Position::ALARM_LOW_BATTERY),
        "STT" => Some(Position::ALARM_MOVEMENT),
        "SWG" => Some(Position::ALARM_GEOFENCE),
        "TMP" | "TEM" => Some(Position::ALARM_TEMPERATURE),
        "JDR" | "JDS" => Some(Position::ALARM_JAMMING),
        _ => None,
    }
}

/// The report type of a basic message, whose meaning depends on the message type.
fn decode_report_type(position: &mut Position, model: &str, kind: &str, v: &Fields) -> Result<()> {
    let value = v.peek(2)?;
    if !is_hex_digits(value, 1..=2) {
        return Ok(());
    }
    let report_type = java::parse_int_radix(value, 16)?;
    match kind {
        "STR" | "CTN" => {
            let battery = v.peek(5)?;
            if matches!(model, "GL500" | "GL530") && !battery.is_empty() {
                position.set(Position::KEY_BATTERY_LEVEL, java::parse_int(battery)?);
            }
        }
        "NMR" => position.set(Position::KEY_MOTION, report_type == 1),
        "DIS" => position.set(format!("{}{}", Position::PREFIX_IN, report_type / 0x10), report_type % 0x10 == 1),
        "IGL" => {
            let on_is_zero = model.starts_with("GV50M")
                || matches!(model, "GV300" | "GV300N" | "GV350M" | "GV600MG" | "GV350CEU" | "GV355CEU");
            let ignition_on = if on_is_zero { 0 } else { 1 };
            position.set(Position::KEY_IGNITION, report_type % 0x10 == ignition_on);
        }
        "HBM" => match report_type % 0x10 {
            0 | 3 => position.add_alarm(Position::ALARM_BRAKING),
            1 | 4 => position.add_alarm(Position::ALARM_ACCELERATION),
            2 => position.add_alarm(Position::ALARM_CORNERING),
            _ => {}
        },
        _ => {}
    }
    Ok(())
}

/// Finds a location by the form of its coordinates. Leaves `v` behind it and returns its end, if there is one.
fn find_location(position: &mut Position, v: &mut Fields) -> Result<Option<i32>> {
    while v.index + 2 < v.len() {
        if is_coordinate(v.peek(0)?) && is_coordinate(v.peek(1)?) {
            v.skip(-4);
            position.set_valid(true);
            position.set(Position::KEY_HDOP, v.next_int()?);
            position.set_speed(units::knots_from_kph(v.next_double()?));
            position.set_course(v.next_int()? as f64);
            position.set_altitude(v.next_double()?);
            position.set_longitude(v.next_double()?)?;
            position.set_latitude(v.next_double()?)?;
            position.set_time(DATE_FORMAT.parse(v.next()?)?);
            return Ok(Some(v.index));
        }
        v.skip(1);
    }
    Ok(None)
}

fn find_cell_tower(position: &mut Position, v: &mut Fields) -> Result<()> {
    while v.index + 3 < v.len() {
        if is_digits(v.peek(0)?, 4..=4)
            && is_digits(v.peek(1)?, 4..=4)
            && is_hex_digits(v.peek(2)?, 4..=4)
            && is_hex_digits(v.peek(3)?, 4..=8)
        {
            let tower =
                CellTower::new(v.next_int()?, v.next_int()?, v.next_hex()?, java::parse_long_radix(v.next()?, 16)?);
            position.set_network(Network::from(tower));
            break;
        }
        v.skip(1);
    }
    Ok(())
}

/// Removes a `$` from the end. Like Java's `\$$`, this also finds one before a final line break, and keeps the break.
fn remove_last_dollar(mut sentence: String) -> String {
    let line = ["\r\n", "\n", "\r", "\u{85}"].iter().find_map(|end| sentence.strip_suffix(end)).unwrap_or(&sentence);
    let index = line.len();
    if sentence.ends_with('$') {
        sentence.pop();
    } else if line.ends_with('$') {
        sentence.remove(index - 1);
    }
    sentence
}

struct Gl200TextDecoder {
    ignore_fix_time: bool,
}

impl Gl200TextDecoder {
    fn new(config: &Config) -> Self {
        Self { ignore_fix_time: config.get_bool(&keys::PROTOCOL_IGNORE_FIX_TIME.with_prefix("gl200")) }
    }

    fn set_send_time(&self, position: &mut Position, time: Date) {
        if self.ignore_fix_time {
            position.set_time(time);
        } else {
            position.set_device_time(time);
        }
    }

    fn decode_device_time(&self, position: &mut Position, parser: &mut Parser) -> Result<()> {
        if parser.has_next_n(6) {
            self.set_send_time(position, parser.next_date_time()?);
        }
        Ok(())
    }

    /// Reads the location and the send time that end most messages with a pattern.
    fn finish(&self, ctx: &Context, mut position: Position, parser: &mut Parser) -> Decoded {
        decode_pattern_location(ctx, &mut position, parser)?;
        self.decode_device_time(&mut position, parser)?;
        Ok(Some(vec![position]))
    }

    fn decode_inf(&self, ctx: &mut Context, values: &[&str]) -> Decoded {
        let mut v = Fields::new(values, 1); // header
        let protocol_version = v.next()?;
        if java::len(protocol_version) > 10 {
            return Ok(None); // gt300 protocol
        }

        let Some(session) = ctx.device_session(&[v.next()?])? else { return Ok(None) };
        let mut position = ctx.new_position(&session);

        let model = device_model(ctx, &session, protocol_version)?;
        v.skip(1); // device name

        let (ignition, motion) = match hex(v.filled()?)? {
            Some(0x16 | 0x1A | 0x12) => (Some(false), Some(true)),
            Some(0x11) => (Some(false), Some(false)),
            Some(0x21) => (Some(true), Some(false)),
            Some(0x22) => (Some(true), Some(true)),
            Some(0x41) => (None, Some(false)),
            Some(0x42) => (None, Some(true)),
            _ => (None, None),
        };
        position.set(Position::KEY_IGNITION, ignition);
        position.set(Position::KEY_MOTION, motion);

        position.set(Position::KEY_ICCID, v.next()?);
        position.set(Position::KEY_RSSI, int(v.filled()?)?);
        v.skip(1); // signal quality
        v.skip(1); // external power supply

        if java::len(v.peek(1)?) >= 12 {
            v.skip(1); // ble sensor mac
            position.set(Position::KEY_DEVICE_TEMP, v.next_int()?);
            position.set(Position::KEY_HUMIDITY, v.next_int()?);
        }

        if let Some(value) = v.filled()? {
            if value.contains('.') {
                position.set(Position::KEY_ODOMETER, java::parse_double(value)? * 1000.0);
            } else {
                position.set(Position::KEY_POWER, java::parse_int(value)? as f64 / 1000.0);
            }
        }
        if model == "GV350M" || model == "GV310LAU" {
            v.skip(1); // expand mask or network type
        } else if model != "GV500VC" {
            position.set("power2", int(v.filled()?)?.map(|value| value as f64 / 1000.0));
        }

        position.set(Position::KEY_BATTERY, double(v.filled()?)?);
        position.set(Position::KEY_CHARGE, int(v.filled()?)?.filter(|&value| value == 1).map(|_| true));

        if model == "GV310LAU" {
            v.skip(1); // led state
            v.skip(1); // power saving mode
            v.skip(1); // external antenna
            v.skip(1); // last fix time
            v.skip(1); // pin mask
            for i in 1..=3 {
                position.set(format!("{}{i}", Position::PREFIX_ADC), v.next_int()?);
            }
        }

        self.set_send_time(&mut position, v.send_time()?);

        let time = position.device_time;
        ctx.last_location(&mut position, time);

        Ok(Some(vec![position]))
    }

    fn decode_obd(&self, ctx: &mut Context, sentence: &str) -> Decoded {
        let mut parser = Parser::new(&PATTERN_OBD, sentence);
        let Some(mut position) = init_position(ctx, &mut parser)? else { return Ok(None) };

        position.set(Position::KEY_RPM, parser.next_int()?);
        position.set(Position::KEY_OBD_SPEED, parser.next_int()?);
        position.set(format!("{}1", Position::PREFIX_TEMP), parser.next_int()?);
        position.set(Position::KEY_FUEL_CONSUMPTION, parser.next());
        position.set("dtcsClearedDistance", parser.next_int()?);
        position.set("odbConnect", parser.next_int()?.map(|value| value == 1));
        position.set("dtcsNumber", parser.next_int()?);
        position.set("dtcsCodes", parser.next());
        position.set(Position::KEY_THROTTLE, parser.next_int()?);
        position.set(Position::KEY_FUEL, parser.next_int()?);
        position.set(Position::KEY_OBD_ODOMETER, parser.next_int()?.map(|value| value.wrapping_mul(1000)));

        decode_pattern_location(ctx, &mut position, &mut parser)?;

        position.set(Position::KEY_OBD_ODOMETER, parser.next_double()?.map(|value| (value * 1000.0) as i32));

        self.decode_device_time(&mut position, &mut parser)?;

        Ok(Some(vec![position]))
    }

    fn decode_can(&self, ctx: &mut Context, values: &[&str]) -> Decoded {
        let mut v = Fields::new(values, 1); // header
        let protocol_version = v.next()?;
        let Some(session) = ctx.device_session(&[v.next()?])? else { return Ok(None) };
        let mut position = ctx.new_position(&session);

        let model = device_model(ctx, &session, protocol_version)?;
        v.skip(1); // device name
        v.skip(1); // report type
        v.skip(1); // can bus state
        let report_mask = java::parse_long_radix(v.peek(0)?, 16)?;
        decode_can_fields(&mut position, &model, &mut v)?;

        if model != "GV355CEU" && bits::check(report_mask, 30) {
            while v.peek(0)?.is_empty() {
                v.skip(1);
            }
            position.set_valid(v.next_int()? > 0);
            if !v.peek(0)?.is_empty() {
                position.set_speed(units::knots_from_kph(v.next_double()?));
                position.set_course(v.next_int()? as f64);
                position.set_altitude(v.next_double()?);
                position.set_longitude(v.next_double()?)?;
                position.set_latitude(v.next_double()?)?;
                position.set_time(DATE_FORMAT.parse(v.next()?)?);
            } else {
                ctx.last_location(&mut position, None);
            }
        } else {
            ctx.last_location(&mut position, None);
        }

        self.set_send_time(&mut position, v.send_time()?);

        Ok(Some(vec![position]))
    }

    fn decode_fri(&self, ctx: &mut Context, values: &[&str]) -> Decoded {
        let mut v = Fields::new(values, 0);
        let extended = v.next()?.ends_with("ERI");
        let protocol_version = v.next()?;
        let Some(session) = ctx.device_session(&[v.next()?])? else { return Ok(None) };

        let mut model = device_model(ctx, &session, protocol_version)?;
        let vin = if model.starts_with("GV500") { Some(v.next()?) } else { None };
        v.skip(1); // device name
        let mask = if extended { java::parse_long_radix(v.next()?, 16)? } else { 0 };
        if !v.peek(0)?.bytes().all(|b| b.is_ascii_digit()) {
            return Ok(None); // non-standard format, handled by basic decoder
        }
        let power = int(v.filled()?)?.map(|value| value as f64 / 1000.0);
        let report_type = int(v.filled()?)?;

        if model == "GT501" && v.len() > v.index + 9 && is_digits(v.peek(9)?, 14..=14) {
            model = "ATWG7".to_owned();
        }

        if model == "ATWG7" {
            v.skip(1); // motion state
            v.skip(1); // wms working mode
        }

        let count = v.next_int()?;
        let mut positions = Vec::new();
        let mut position = loop {
            let mut position = ctx.new_position(&session);
            position.set(Position::KEY_VIN, vin);
            if count > 0 {
                if model == "GT501" {
                    position.set(Position::KEY_SATELLITES, v.next_int()?);
                }
                decode_location(ctx, &mut position, &model, &mut v)?;
            } else {
                ctx.last_location(&mut position, None);
            }
            if positions.len() as i32 + 1 >= count {
                break position;
            }
            positions.push(position);
        };

        if !v.at(v.len() - 2)?.is_empty() {
            self.set_send_time(&mut position, v.send_time()?);
            if self.ignore_fix_time {
                positions.clear();
            }
        }

        let report = FixedReport { model: &model, extended, mask, power, report_type };
        decode_fixed_report_details(&mut position, &report, &mut v)?;

        positions.push(position);
        Ok(Some(positions))
    }

    fn decode_ign(&self, ctx: &mut Context, values: &[&str], kind: &str) -> Decoded {
        let mut v = Fields::new(values, 1); // header
        let protocol_version = v.next()?;
        let Some(session) = ctx.device_session(&[v.next()?])? else { return Ok(None) };
        let mut position = ctx.new_position(&session);

        let model = device_model(ctx, &session, protocol_version)?;
        if model.starts_with("GV500") {
            v.skip(1); // vin
        }
        v.skip(1); // device name
        let is_virtual = kind.starts_with('V');
        if model == "CV200" || is_virtual && matches!(model.as_str(), "GV500MAP" | "GV55W" | "GV350CEU" | "GV355CEU") {
            v.skip(1); // reserved
            v.skip(1); // report type
        } else if is_virtual && model == "GV50M" {
            v.skip(1); // virtual ignition mode
        }
        v.skip(1); // duration of ignition on/off

        decode_location(ctx, &mut position, &model, &mut v)?;

        position.set(Position::KEY_IGNITION, kind.contains("GN"));
        position.set(Position::KEY_HOURS, parse_hours(v.next()?)?);
        position.set(Position::KEY_ODOMETER, double(v.filled()?)?.map(|value| value * 1000.0));

        self.set_send_time(&mut position, v.send_time()?);

        Ok(Some(vec![position]))
    }

    fn decode_lsw(&self, ctx: &mut Context, sentence: &str) -> Decoded {
        let mut parser = Parser::new(&PATTERN_LSW, sentence);
        let Some(mut position) = init_position(ctx, &mut parser)? else { return Ok(None) };

        let input = if sentence.contains("LSW") { 1 } else { 2 };
        position.set(format!("{}{input}", Position::PREFIX_IN), parser.next_int_or(0)? == 1);

        self.finish(ctx, position, &mut parser)
    }

    fn decode_ida(&self, ctx: &mut Context, sentence: &str) -> Decoded {
        let mut parser = Parser::new(&PATTERN_IDA, sentence);
        let Some(mut position) = init_position(ctx, &mut parser)? else { return Ok(None) };

        position.set(Position::KEY_DRIVER_UNIQUE_ID, parser.next());

        decode_pattern_location(ctx, &mut position, &mut parser)?;

        position.set(Position::KEY_ODOMETER, parser.next_double_or(0.0)? * 1000.0);

        self.decode_device_time(&mut position, &mut parser)?;

        Ok(Some(vec![position]))
    }

    fn decode_dar(&self, ctx: &mut Context, sentence: &str) -> Decoded {
        let mut parser = Parser::new(&PATTERN_DAR, sentence);
        let Some(mut position) = init_position(ctx, &mut parser)? else { return Ok(None) };

        let warning_type = parser.next_int_or(0)?;
        let fatigue_degree = parser.next_int_or(0)?;
        if warning_type == 1 {
            position.add_alarm(Position::ALARM_FATIGUE_DRIVING);
            position.set("fatigueDegree", fatigue_degree);
        } else {
            position.set("warningType", warning_type);
        }

        self.finish(ctx, position, &mut parser)
    }

    fn decode_dtt(&self, ctx: &mut Context, sentence: &str) -> Decoded {
        let mut parser = Parser::new(&PATTERN_DTT, sentence);
        let Some(mut position) = init_position(ctx, &mut parser)? else { return Ok(None) };

        ctx.last_location(&mut position, None);

        let content = text::decode_latin1(&data::parse_hex(parser.next_str()?)?);
        if content.contains("COMB") {
            position.set(Position::KEY_FUEL, java::parse_double(java::at(&java::split(&content, ","), 2)?)?);
        } else {
            position.set(Position::KEY_RESULT, content);
        }

        self.decode_device_time(&mut position, &mut parser)?;

        Ok(Some(vec![position]))
    }

    fn decode_baa(&self, ctx: &mut Context, sentence: &str) -> Decoded {
        let mut parser = Parser::new(&PATTERN_BAA, sentence);
        let Some(mut position) = init_position(ctx, &mut parser)? else { return Ok(None) };

        let mask = parser.next_hex_int_or(0)?;
        let values = java::split(parser.next_str()?, ",");
        let mut v = Fields::new(&values, 0);
        if bits::check(mask, 0) {
            position.set("accessoryName", v.next()?);
        }
        if bits::check(mask, 1) {
            position.set("accessoryMac", v.next()?);
        }
        if bits::check(mask, 2) {
            position.set("accessoryStatus", v.next_int()?);
        }
        if bits::check(mask, 3) {
            position.set("accessoryVoltage", v.next_int()? as f64 / 1000.0);
        }
        if bits::check(mask, 4) {
            position.set("accessoryTemp", v.next_int()?);
        }
        if bits::check(mask, 5) {
            position.set("accessoryHumidity", v.next_int()?);
        }

        self.finish(ctx, position, &mut parser)
    }

    fn decode_bid(&self, ctx: &mut Context, sentence: &str) -> Decoded {
        let mut parser = Parser::new(&PATTERN_BID, sentence);
        let Some(mut position) = init_position(ctx, &mut parser)? else { return Ok(None) };

        let mask = parser.next_hex_int_or(0)?;
        let values = java::split(parser.next_str()?, ",");
        let mut v = Fields::new(&values, 0);
        if bits::check(mask, 1) {
            position.set("accessoryMac", v.next()?);
        }
        if bits::check(mask, 3) {
            position.set("accessoryVoltage", v.next_int()? as f64 / 1000.0);
        }

        self.finish(ctx, position, &mut parser)
    }

    fn decode_lsa(&self, ctx: &mut Context, sentence: &str) -> Decoded {
        let mut parser = Parser::new(&PATTERN_LSA, sentence);
        let Some(mut position) = init_position(ctx, &mut parser)? else { return Ok(None) };

        decode_pattern_location(ctx, &mut position, &mut parser)?;

        position.set("lightLevel", parser.next_int()?);
        position.set(Position::KEY_BATTERY_LEVEL, parser.next_int()?);
        position.set(format!("{}1", Position::PREFIX_TEMP), parser.next_double()?);

        self.decode_device_time(&mut position, &mut parser)?;

        Ok(Some(vec![position]))
    }

    fn decode_dat(&self, ctx: &mut Context, values: &[&str]) -> Decoded {
        let mut v = Fields::new(values, 1); // header
        let protocol_version = v.next()?;
        let Some(session) = ctx.device_session(&[v.next()?])? else { return Ok(None) };

        let model = device_model(ctx, &session, protocol_version)?;

        let mut position = ctx.new_position(&session);

        let short_format = v.len() == 7;
        v.skip(1); // device name
        if !short_format {
            v.skip(1); // report type
            v.skip(1); // reserved
            v.skip(1); // reserved
        }

        position.set("data", v.next()?);

        let time = v.send_time()?;
        if short_format {
            ctx.last_location(&mut position, time);
        } else {
            decode_location(ctx, &mut position, &model, &mut v)?;
            self.set_send_time(&mut position, time);
        }

        Ok(Some(vec![position]))
    }

    /// Any other message: looks for a location, a cell and a battery level by their form.
    fn decode_basic(&self, ctx: &mut Context, values: &[&str], kind: &str) -> Decoded {
        let mut v = Fields::new(values, 1); // header
        let protocol_version = v.next()?;

        let Some(session) = ctx.device_session(&[v.next()?])? else { return Ok(None) };
        let mut position = ctx.new_position(&session);

        let model = device_model(ctx, &session, protocol_version)?;

        decode_report_type(&mut position, &model, kind, &v)?;

        let location_end = find_location(&mut position, &mut v)?;
        if location_end.is_none() {
            ctx.last_location(&mut position, None);
            v.index = 2;
        }

        find_cell_tower(&mut position, &mut v)?;

        let time_index = v.len() - 2;
        if java::len(v.at(time_index)?) == 14 {
            self.set_send_time(&mut position, v.send_time()?);

            let mut decode_battery = true;
            if let Some(end) = location_end.filter(|end| kind == "STT" && end + 4 < time_index) {
                if model == "GV55W" {
                    decode_battery = false; // event info mask
                } else if !has_no_location_extras(&model) {
                    decode_location_extras(&mut position, &mut Fields::new(values, end + 4))?;
                    decode_battery = false;
                }
            }
            if decode_battery && location_end.is_some() {
                let value = v.at(time_index - 1)?;
                if is_digits(value, 1..=3) {
                    position.set(Position::KEY_BATTERY_LEVEL, java::parse_int(value)?);
                }
            }
        }

        position.add_alarm(type_alarm(kind));

        let has_data = !position.attributes.is_empty() || position.network.is_some();
        Ok(has_data.then(|| vec![position]))
    }

    fn decode_message(&self, ctx: &mut Context, buf: &ByteBuf) -> Decoded {
        // Netty's ASCII decoder keeps bytes above 127 as ISO 8859-1.
        let sentence = remove_last_dollar(text::decode_latin1(buf.as_slice()));

        let Some((_, after_type)) = sentence.split_once(":GT") else { return Ok(None) };

        let values = java::split(&sentence, ",");

        let kind = java::substring(after_type, 0, 3)?;
        let result = if sentence.starts_with("+ACK") {
            decode_ack(ctx, &values)?
        } else {
            let mut result = match kind {
                "INF" => self.decode_inf(ctx, &values)?,
                "OBD" => self.decode_obd(ctx, &sentence)?,
                "CAN" => self.decode_can(ctx, &values)?,
                "FRI" | "ERI" | "GEO" | "RTL" | "DOG" => self.decode_fri(ctx, &values)?,
                "IGN" | "IGF" | "VGN" | "VGF" => self.decode_ign(ctx, &values, kind)?,
                "LSW" | "TSW" => self.decode_lsw(ctx, &sentence)?,
                "IDA" => self.decode_ida(ctx, &sentence)?,
                "WIF" => decode_wif(ctx, &sentence)?,
                "GSM" => decode_gsm(ctx, &sentence)?,
                "VER" => decode_ver(ctx, &sentence)?,
                "PNA" | "PFA" => decode_pna(ctx, &sentence)?,
                "DAR" => self.decode_dar(ctx, &sentence)?,
                "DTT" => self.decode_dtt(ctx, &sentence)?,
                "BAA" => self.decode_baa(ctx, &sentence)?,
                "BID" => self.decode_bid(ctx, &sentence)?,
                "LSA" => self.decode_lsa(ctx, &sentence)?,
                "LBS" => decode_lbs(ctx, &values)?,
                "DAT" => self.decode_dat(ctx, &values)?,
                _ => None,
            };

            if result.is_none() {
                result = self.decode_basic(ctx, &values, kind)?;
            }

            for position in result.iter_mut().flatten() {
                position.set(Position::KEY_TYPE, kind);
            }
            result
        };

        if ctx.has_channel() && ctx.protocol_bool(&keys::PROTOCOL_ACK) {
            ctx.write(format!("+SACK:{}$", java::at(&values, values.len() as i32 - 1)?));
        }

        Ok(result)
    }
}

impl ProtocolDecoder for Gl200TextDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        self.decode_message(ctx, &message.into_binary()?)
    }
}

// ---- commands ----

struct Gl200Encoder;

impl ProtocolEncoder for Gl200Encoder {
    fn encode(&mut self, ctx: &mut Context, command: &mut Command) -> Result<Option<Message>> {
        ctx.init_device_password(command, "");
        let password = command.text(Command::KEY_DEVICE_PASSWORD);

        let content = match command.kind.as_str() {
            Command::TYPE_POSITION_SINGLE => format!("AT+GTRTO={password},1,,,,,,FFFF$"),
            Command::TYPE_ENGINE_STOP => format!("AT+GTOUT={password},1,,,0,0,0,0,0,0,0,,,,,,,FFFF$"),
            Command::TYPE_ENGINE_RESUME => format!("AT+GTOUT={password},0,,,0,0,0,0,0,0,0,,,,,,,FFFF$"),
            Command::TYPE_IDENTIFICATION => format!("AT+GTRTO={password},8,,,,,,FFFF$"),
            Command::TYPE_REBOOT_DEVICE => format!("AT+GTRTO={password},3,,,,,,FFFF$"),
            _ => return Ok(None),
        };
        Ok(Some(content.into()))
    }
}

fleet_core::protocol_test!("gl200", |pipeline, class, _args| match class {
    "Gl200FrameDecoder" => {
        pipeline.frame(Gl200FrameDecoder);
    }
    "Gl200BinaryProtocolDecoder" => {
        pipeline.decoder(Gl200BinaryDecoder);
    }
    "Gl200TextProtocolDecoder" => {
        pipeline.decoder(Gl200TextDecoder::new(&Config::new()));
    }
    other => panic!("{other}"),
});
