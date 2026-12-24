// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2015 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

use crate::jt600;

pub fn protocol() -> Protocol {
    Protocol::new("jt808")
        .data_commands(&[
            Command::TYPE_CUSTOM,
            Command::TYPE_CONFIGURATION,
            Command::TYPE_REBOOT_DEVICE,
            Command::TYPE_POSITION_PERIODIC,
            Command::TYPE_POSITION_SINGLE,
            Command::TYPE_POSITION_STOP,
            Command::TYPE_ALARM_ARM,
            Command::TYPE_ALARM_DISARM,
            Command::TYPE_ALARM_DISMISS,
            Command::TYPE_ENGINE_STOP,
            Command::TYPE_ENGINE_RESUME,
            Command::TYPE_SET_CONNECTION,
            Command::TYPE_POWER_OFF,
            Command::TYPE_FACTORY_RESET,
            Command::TYPE_MESSAGE,
            Command::TYPE_VOICE_MESSAGE,
            Command::TYPE_REQUEST_PHOTO,
            Command::TYPE_SET_SPEED_LIMIT,
            Command::TYPE_OUTPUT_CONTROL,
            Command::TYPE_VIDEO_START,
            Command::TYPE_VIDEO_STOP,
        ])
        .tcp(|pipeline, _config| {
            pipeline
                .frame_encoder(Jt808FrameEncoder)
                .frame(Jt808FrameDecoder)
                .encoder(Jt808Encoder::default())
                .decoder(Jt808Decoder);
        })
}

pub(crate) struct Jt808FrameDecoder;

impl FrameDecoder for Jt808FrameDecoder {
    fn decode(&mut self, _ctx: &mut Context, buf: &mut ByteBuf) -> Result<Option<ByteBuf>> {
        while buf.is_readable() {
            let b = buf.get_unsigned_byte(buf.reader_index())?;
            if b == '(' as i32 || b == 0x7e || b == 0xe7 {
                break;
            }
            buf.skip_bytes(1)?;
        }

        if buf.readable_bytes() < 2 {
            return Ok(None);
        }

        let first = buf.get_unsigned_byte(buf.reader_index())?;

        if first == '(' as i32 {
            let index = buf.index_of(buf.reader_index() + 1, buf.writer_index(), b')');
            if index >= 0 {
                // Traccar takes the index as a length, which is right only for the first frame of a buffer.
                return buf.read_slice(index + 1).map(Some);
            }
            return Ok(None);
        }

        let index = buf.index_of(buf.reader_index() + 1, buf.writer_index(), first as u8);
        if index < 0 {
            return Ok(None);
        }
        let alternative = first == 0xe7;
        let mut result = ByteBuf::new();
        while buf.reader_index() <= index {
            let b = buf.read_unsigned_byte()?;
            if alternative && (b == 0xe6 || b == 0x3e) {
                match (b, buf.read_unsigned_byte()?) {
                    (0xe6, 0x01) => result.write_byte(0xe6),
                    (0xe6, 0x02) => result.write_byte(0xe7),
                    (0x3e, 0x01) => result.write_byte(0x3e),
                    (0x3e, 0x02) => result.write_byte(0x3d),
                    _ => &mut result,
                };
            } else if !alternative && b == 0x7d {
                match buf.read_unsigned_byte()? {
                    0x01 => result.write_byte(0x7d),
                    0x02 => result.write_byte(0x7e),
                    _ => &mut result,
                };
            } else {
                result.write_byte(b);
            }
        }
        Ok(Some(result))
    }

    fn max_frame_length(&self) -> i32 {
        MAX_FRAME_LENGTH_LARGE
    }
}

struct Jt808FrameEncoder;

impl FrameEncoder for Jt808FrameEncoder {
    fn encode(&mut self, _ctx: &mut Context, message: ByteBuf) -> Result<ByteBuf> {
        let bytes = message.as_slice();
        let alternative = message.get_unsigned_byte(message.reader_index())? == 0xe7;
        let last = bytes.len() - 1;

        let mut out = ByteBuf::new();
        for (index, &b) in bytes.iter().enumerate() {
            let inside = index != 0 && index != last;
            match (alternative, b) {
                (true, 0xe6) => out.write_bytes(&[0xe6, 0x01]),
                (true, 0x3d) => out.write_bytes(&[0x3e, 0x02]),
                (true, 0x3e) => out.write_bytes(&[0x3e, 0x01]),
                (true, 0xe7) if inside => out.write_bytes(&[0xe6, 0x02]),
                (false, 0x7d) => out.write_bytes(&[0x7d, 0x01]),
                (false, 0x7e) if inside => out.write_bytes(&[0x7d, 0x02]),
                _ => out.write_bytes(&[b]),
            };
        }
        Ok(out)
    }
}

const MSG_GENERAL_RESPONSE: i32 = 0x8001;
const MSG_GENERAL_RESPONSE_2: i32 = 0x4401;
const MSG_HEARTBEAT: i32 = 0x0002;
const MSG_TERMINAL_LOGOUT: i32 = 0x0003;
const MSG_HEARTBEAT_2: i32 = 0x0506;
const MSG_TERMINAL_REGISTER: i32 = 0x0100;
const MSG_TERMINAL_REGISTER_RESPONSE: i32 = 0x8100;
const MSG_TERMINAL_CONTROL: i32 = 0x8105;
const MSG_TERMINAL_AUTH: i32 = 0x0102;
const MSG_TERMINAL_ATTRIBUTES: i32 = 0x0107;
const MSG_LOCATION_REPORT: i32 = 0x0200;
const MSG_LOCATION_QUERY_RESPONSE: i32 = 0x0201;
const MSG_LOCATION_BATCH_2: i32 = 0x0210;
const MSG_ACCELERATION: i32 = 0x2070;
const MSG_LOCATION_REPORT_2: i32 = 0x5501;
const MSG_LOCATION_REPORT_BLIND: i32 = 0x5502;
const MSG_LOCATION_BATCH: i32 = 0x0704;
const MSG_OIL_CONTROL: i32 = 0xA006;
const MSG_TIME_SYNC_REQUEST: i32 = 0x0109;
const MSG_TIME_SYNC_RESPONSE: i32 = 0x8109;
const MSG_TIMEZONE_SYNC: i32 = 0x1007;
const MSG_PHOTO: i32 = 0x8888;
const MSG_TRANSPARENT: i32 = 0x0900;
const MSG_TRANSPARENT_DOWNLINK: i32 = 0x8900;
const MSG_PARAMETER_SETTING: i32 = 0x0310;
const MSG_SEND_TEXT_MESSAGE: i32 = 0x8300;
const MSG_REPORT_TEXT_MESSAGE: i32 = 0x6006;
const MSG_CONFIGURATION_PARAMETERS: i32 = 0x8103;
const MSG_COMMAND_RESPONSE: i32 = 0x0701;
const MSG_TEXT_MESSAGE_RESPONSE: i32 = 0x1300;
const MSG_DRIVER_IDENTITY: i32 = 0x0702;
const MSG_VIDEO_REQUEST: i32 = 0x9101;
const MSG_VIDEO_CONTROL: i32 = 0x9102;
const MSG_PARAMETER_QUERY_RESPONSE: i32 = 0x0104;
const MSG_PARAMETER_QUERY_ALL: i32 = 0x8104;
const MSG_LOCATION_QUERY: i32 = 0x8201;
const MSG_TEMPORARY_TRACKING: i32 = 0x8202;
const MSG_ALARM_ACK: i32 = 0x8203;
const MSG_VEHICLE_CONTROL: i32 = 0x8500;
const MSG_TAKE_PHOTO: i32 = 0x8801;

const RESULT_SUCCESS: i32 = 0;

static DATE_FORMAT: LazyLock<DateFormat> = LazyLock::new(|| DateFormat::new("yyyyMMddHHmmss").with_zone(TimeZone::UTC));

fn is_padlock(model: Option<&str>) -> bool {
    matches!(model, Some("G-360P" | "G-508P"))
}

fn is_aovx(model: Option<&str>) -> bool {
    matches!(model, Some("AL300" | "GL100"))
}

fn is_jc_with_extended_status(model: Option<&str>) -> bool {
    matches!(model, Some("JC371" | "JC181" | "JC182" | "JC450" | "JC451"))
}

/// How the device frames its messages. The encoder uses what the decoder last saw.
#[derive(Clone, Copy)]
struct Format {
    delimiter: i32,
    protocol_version: Option<i32>,
}

impl Default for Format {
    fn default() -> Self {
        Self { delimiter: 0x7e, protocol_version: None }
    }
}

impl Format {
    fn message(self, kind: i32, id: &[u8], short_index: bool, data: &ByteBuf) -> ByteBuf {
        let mut buf = ByteBuf::new();
        buf.write_byte(self.delimiter);
        buf.write_short(kind);
        let mut attribute = data.readable_bytes();
        if self.protocol_version.is_some() {
            attribute |= 0x4000;
        }
        buf.write_short(attribute);
        if let Some(version) = self.protocol_version {
            buf.write_byte(version);
        }
        buf.write_bytes(id);
        if short_index {
            buf.write_byte(1);
        } else {
            buf.write_short(0);
        }
        buf.write_buf(data);
        let sum = checksum::xor(buf.as_slice().get(1..).unwrap_or_default());
        buf.write_byte(sum);
        buf.write_byte(self.delimiter);
        buf
    }
}

fn send_message(ctx: &mut Context, kind: i32, id: &ByteBuf, data: &ByteBuf) {
    let message = ctx.state::<Format>().message(kind, id.as_slice(), false, data);
    ctx.write(message);
}

fn send_general_response(ctx: &mut Context, id: &ByteBuf, kind: i32, index: i32) {
    let mut response = ByteBuf::new();
    response.write_short(index).write_short(kind).write_byte(RESULT_SUCCESS);
    send_message(ctx, MSG_GENERAL_RESPONSE, id, &response);
}

fn send_general_response_2(ctx: &mut Context, id: &ByteBuf, kind: i32) {
    let mut response = ByteBuf::new();
    response.write_short(kind).write_byte(RESULT_SUCCESS);
    let message = ctx.state::<Format>().message(MSG_GENERAL_RESPONSE_2, id.as_slice(), true, &response);
    ctx.write(message);
}

/// Asks a camera to upload the pictures and videos of an alarm to the `jimiphoto` protocol.
fn request_attachments(ctx: &mut Context, id: &ByteBuf, position: &Position) {
    let Some(label) = position.get_string("alarmLabel") else { return };
    let Some(web_url) = ctx.config().get_string(&keys::WEB_URL) else { return };
    let upload_port = ctx.config().protocol_port("jimiphoto");
    if upload_port <= 0 {
        return;
    }
    let host = url_host(&web_url).unwrap_or("null");
    let mut data = ByteBuf::new();
    data.write_byte(0xF0);
    data.write_string(&format!("VIDEOUPLOAD,{host},{upload_port},{label},1-2-3,2"));
    send_message(ctx, MSG_TRANSPARENT_DOWNLINK, id, &data);
}

/// Java `URI.create(url).getHost()`.
fn url_host(url: &str) -> Option<&str> {
    let (_, rest) = url.split_once("://")?;
    let authority = rest.split(['/', '?', '#']).next()?;
    let address = authority.rsplit_once('@').map_or(authority, |(_, address)| address);
    let host = match address.find(']') {
        Some(end) => address.get(..=end)?,
        None => address.split(':').next()?,
    };
    Some(host).filter(|host| !host.is_empty())
}

fn read_ascii(buf: &mut ByteBuf, length: i32) -> Result<String> {
    Ok(text::decode_latin1(&buf.read_bytes(length)?))
}

/// Java `String.trim()`, which also removes control characters.
fn trim(value: &str) -> &str {
    value.trim_matches(|c: char| c <= ' ')
}

/// Unsigned short divided by a scale.
fn read_scaled_short(buf: &mut ByteBuf, divisor: f64) -> Result<f64> {
    Ok(buf.read_unsigned_short()? as f64 / divisor)
}

/// Unsigned integer divided by a scale.
fn read_scaled_int(buf: &mut ByteBuf, divisor: f64) -> Result<f64> {
    Ok(buf.read_unsigned_int()? as f64 / divisor)
}

fn read_signed_word(buf: &mut ByteBuf) -> Result<i32> {
    let value = buf.read_unsigned_short()?;
    let magnitude = bits::to(value, 15);
    Ok(if bits::check(value, 15) { -magnitude } else { magnitude })
}

fn read_date(buf: &mut ByteBuf, session: &DeviceSession) -> Result<Date> {
    let zone = session.get(DeviceSession::KEY_TIMEZONE).unwrap_or(TimeZone::UTC);
    let builder = DateBuilder::with_zone(zone)
        .set_year(bcd::read_integer(buf, 2)?)
        .set_month(bcd::read_integer(buf, 2)?)
        .set_day(bcd::read_integer(buf, 2)?)
        .set_hour(bcd::read_integer(buf, 2)?)
        .set_minute(bcd::read_integer(buf, 2)?)
        .set_second(bcd::read_integer(buf, 2)?);
    Ok(builder.get_date())
}

/// The ID is either decimal digits or the first 14 digits of an IMEI as a number.
pub(crate) fn decode_id(id: &ByteBuf) -> Result<String> {
    let serial = id.hex_dump();
    if !text::contains_hex(&serial) {
        return Ok(serial);
    }
    let imei = ((id.get_unsigned_short(0)? as i64) << 32) + id.get_unsigned_int(2)?;
    Ok(format!("{imei}{}", checksum::luhn(imei)))
}

fn encode_id(unique_id: &str, length: i32) -> Result<Vec<u8>> {
    if length == 10 {
        return data::parse_hex(&format!("{unique_id:>20}").replace(' ', "0"));
    }
    let digits = java::len(unique_id);
    if digits % 2 == 0 {
        return data::parse_hex(unique_id);
    }
    let imei = java::parse_long(java::substring(unique_id, 0, digits - 1)?)?;
    let mut buf = ByteBuf::new();
    buf.write_short((imei >> 32) as i32).write_int(imei as i32);
    Ok(buf.as_slice().to_vec())
}

fn decode_alarm(position: &mut Position, model: Option<&str>, value: i64) {
    let any = |indexes: &[i32]| indexes.iter().any(|&index| bits::check(value, index));
    if is_padlock(model) {
        position.add_alarm(any(&[0, 4]).then_some(Position::ALARM_REMOVING));
        position.add_alarm(any(&[1]).then_some(Position::ALARM_TAMPERING));
    } else if is_aovx(model) {
        position.add_alarm(any(&[16]).then_some(Position::ALARM_MOVEMENT));
    } else {
        position.add_alarm(any(&[0]).then_some(Position::ALARM_SOS));
        position.add_alarm(any(&[1]).then_some(Position::ALARM_OVERSPEED));
        position.add_alarm(any(&[2]).then_some(Position::ALARM_FATIGUE_DRIVING));
        position.add_alarm(any(&[5, 6]).then_some(Position::ALARM_GPS_ANTENNA_CUT));
        position.add_alarm(any(&[4, 9, 10, 11]).then_some(Position::ALARM_FAULT));
        position.add_alarm(any(&[7, 18]).then_some(Position::ALARM_LOW_BATTERY));
        position.add_alarm(any(&[8]).then_some(Position::ALARM_POWER_OFF));
        position.add_alarm(any(&[15]).then_some(Position::ALARM_VIBRATION));
        position.add_alarm(any(&[16, 17]).then_some(Position::ALARM_TAMPERING));
        position.add_alarm(any(&[19]).then_some(Position::ALARM_PARKING));
        position.add_alarm(any(&[20]).then_some(Position::ALARM_GEOFENCE));
        position.add_alarm(any(&[26]).then_some(Position::ALARM_GENERAL));
        position.add_alarm(any(&[28]).then_some(Position::ALARM_MOVEMENT));
        position.add_alarm((any(&[29, 30]) && model != Some("VL300")).then_some(Position::ALARM_ACCIDENT));
    }
}

fn decode_obd_rt(position: &mut Position, data: &str) -> Result<()> {
    const KEYS: [&str; 12] = [
        Position::KEY_POWER,
        Position::KEY_RPM,
        Position::KEY_OBD_SPEED,
        Position::KEY_THROTTLE,
        Position::KEY_ENGINE_LOAD,
        Position::KEY_COOLANT_TEMP,
        Position::KEY_FUEL_CONSUMPTION, // instant
        Position::KEY_FUEL_CONSUMPTION, // average
        Position::KEY_ODOMETER_TRIP,
        Position::KEY_OBD_ODOMETER,
        "tripFuelUsed",
        Position::KEY_FUEL_USED,
    ];
    let values = java::split(data, ",");
    for (index, key) in (1..).zip(KEYS) {
        let value = java::at(&values, index)?;
        if value.is_empty() {
            continue;
        }
        if key == Position::KEY_COOLANT_TEMP {
            position.set(key, java::parse_int(value)?);
        } else {
            position.set(key, java::parse_double(value)?);
        }
    }
    Ok(())
}

struct Jt808Decoder;

impl ProtocolDecoder for Jt808Decoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;

        if buf.get_unsigned_byte(buf.reader_index())? == '(' as i32 {
            let sentence = text::decode_latin1(buf.as_slice());
            if sentence.contains("BASE,2") {
                let response = sentence.replace("TIME", &DATE_FORMAT.format(Date::now()));
                ctx.write(ByteBuf::from(response.as_str()));
                return Ok(None);
            }
            return decode_result(ctx, sentence);
        }

        let delimiter = buf.read_unsigned_byte()?;
        ctx.state::<Format>().delimiter = delimiter;
        let kind = buf.read_unsigned_short()?;
        let attribute = buf.read_unsigned_short()?;

        let body_length = bits::to(attribute, 10);

        let protocol_version = if bits::check(attribute, 14) { Some(buf.read_unsigned_byte()?) } else { None };
        ctx.state::<Format>().protocol_version = protocol_version;
        let id = buf.read_slice(match (protocol_version, delimiter) {
            (Some(_), _) => 10,
            (None, 0xe7) => 7,
            (None, _) => 6,
        })?;

        let index = if matches!(kind, MSG_LOCATION_REPORT_2 | MSG_LOCATION_REPORT_BLIND) {
            buf.read_unsigned_byte()?
        } else {
            buf.read_unsigned_short()?
        };

        let unique_id = decode_id(&id)?;
        let stripped_id = text::strip_leading('0', &unique_id);
        let session = if unique_id == stripped_id {
            ctx.device_session(&[&unique_id])?
        } else {
            ctx.device_session(&[stripped_id, &unique_id])?
        };
        let Some(session) = session else { return Ok(None) };

        if !session.contains(DeviceSession::KEY_TIMEZONE) {
            session.set(DeviceSession::KEY_TIMEZONE, ctx.time_zone_or(session.device_id, "GMT+8"));
        }

        let position = match kind {
            MSG_TERMINAL_REGISTER => {
                let mut response = ByteBuf::new();
                response.write_short(index).write_byte(RESULT_SUCCESS).write_string(&unique_id);
                send_message(ctx, MSG_TERMINAL_REGISTER_RESPONSE, &id, &response);
                None
            }
            MSG_REPORT_TEXT_MESSAGE => {
                send_general_response(ctx, &id, kind, index);

                let mut position = position_without_location(ctx, &session);

                buf.read_unsigned_byte()?; // encoding

                let result = buf.read_bytes(buf.readable_bytes() - 2)?;
                position.set(Position::KEY_RESULT, text::decode_gbk(&result));
                Some(position)
            }
            MSG_TEXT_MESSAGE_RESPONSE => {
                let mut position = position_without_location(ctx, &session);

                buf.read_unsigned_short()?; // response serial number

                let result = text::decode_utf16_be(&buf.read_bytes(body_length - 2)?);
                position.set(Position::KEY_RESULT, trim(&result));
                Some(position)
            }
            MSG_HEARTBEAT => {
                send_general_response(ctx, &id, kind, index);

                if buf.readable_bytes() > 3 {
                    let mut position = position_without_location(ctx, &session);
                    position.set(Position::KEY_BATTERY_LEVEL, buf.read_unsigned_byte()?);
                    position.set(Position::KEY_RSSI, buf.read_unsigned_byte()?);
                    position.set(Position::KEY_STATUS, buf.read_unsigned_byte()?);
                    Some(position)
                } else {
                    None
                }
            }
            MSG_TERMINAL_AUTH | MSG_HEARTBEAT_2 | MSG_PHOTO | MSG_TERMINAL_LOGOUT | MSG_TIMEZONE_SYNC => {
                send_general_response(ctx, &id, kind, index);
                None
            }
            MSG_TERMINAL_ATTRIBUTES => {
                send_general_response(ctx, &id, kind, index);

                let mut position = position_without_location(ctx, &session);

                buf.read_unsigned_short()?; // terminal type
                buf.skip_bytes(5)?; // manufacturer id
                buf.skip_bytes(20)?; // terminal model
                buf.skip_bytes(7)?; // terminal id

                position.set(Position::KEY_ICCID, buf.read_hex(10)?);
                Some(position)
            }
            MSG_LOCATION_REPORT => {
                send_general_response(ctx, &id, kind, index);

                let position = decode_location(ctx, &session, &mut buf)?;
                request_attachments(ctx, &id, &position);
                Some(position)
            }
            MSG_LOCATION_QUERY_RESPONSE => {
                buf.read_unsigned_short()?; // response serial number

                Some(decode_location(ctx, &session, &mut buf)?)
            }
            MSG_LOCATION_REPORT_2 | MSG_LOCATION_REPORT_BLIND => {
                if bits::check(attribute, 15) {
                    send_general_response_2(ctx, &id, kind);
                }

                Some(decode_location_2(ctx, &session, &mut buf, kind)?)
            }
            MSG_LOCATION_BATCH_2 if body_length == 7 => {
                send_general_response(ctx, &id, kind, index);

                let mut position = ctx.new_position(&session);
                position.set(Position::KEY_BATTERY_LEVEL, buf.read_unsigned_byte()?);
                let time = read_date(&mut buf, &session)?;
                ctx.last_location(&mut position, time);
                Some(position)
            }
            MSG_LOCATION_BATCH | MSG_LOCATION_BATCH_2 => {
                send_general_response(ctx, &id, kind, index);

                return decode_location_batch(ctx, &session, &mut buf, kind).map(Some);
            }
            MSG_TIME_SYNC_REQUEST => {
                let now = DATE_FORMAT.format(Date::now());
                let field = |from, to| java::parse_int(java::substring(&now, from, to)?);
                let mut response = ByteBuf::new();
                response
                    .write_short(field(0, 4)?)
                    .write_byte(field(4, 6)?)
                    .write_byte(field(6, 8)?)
                    .write_byte(field(8, 10)?)
                    .write_byte(field(10, 12)?)
                    .write_byte(field(12, 14)?)
                    .write_byte(RESULT_SUCCESS);
                send_message(ctx, MSG_TIME_SYNC_RESPONSE, &id, &response);
                None
            }
            MSG_ACCELERATION => {
                let mut position = position_without_location(ctx, &session);

                let mut samples = Vec::new();
                while buf.readable_bytes() > 2 {
                    buf.skip_bytes(6)?; // time
                    let (x, y) = (read_signed_word(&mut buf)?, read_signed_word(&mut buf)?);
                    samples.push(format!("[{x},{y},{}]", read_signed_word(&mut buf)?));
                }
                position.set(Position::KEY_G_SENSOR, format!("[{}]", samples.join(",")));
                Some(position)
            }
            MSG_TRANSPARENT => {
                send_general_response(ctx, &id, kind, index);

                decode_transparent(ctx, &session, &mut buf)?
            }
            MSG_COMMAND_RESPONSE => {
                let mut position = position_without_location(ctx, &session);

                let length = buf.read_int()?;
                position.set(Position::KEY_RESULT, read_ascii(&mut buf, length)?);
                Some(position)
            }
            MSG_DRIVER_IDENTITY => Some(decode_driver_identity(ctx, &session, &mut buf)?),
            MSG_PARAMETER_QUERY_RESPONSE => Some(decode_parameters(ctx, &session, &mut buf)?),
            _ => None,
        };
        Ok(position.map(|position| vec![position]))
    }
}

fn position_without_location(ctx: &Context, session: &DeviceSession) -> Position {
    let mut position = ctx.new_position(session);
    ctx.last_location(&mut position, None);
    position
}

fn decode_result(ctx: &mut Context, sentence: String) -> Decoded {
    let Some(session) = ctx.existing_session()? else { return Ok(None) };
    let mut position = position_without_location(ctx, &session);
    position.set(Position::KEY_RESULT, sentence);
    Ok(Some(vec![position]))
}

fn decode_driver_identity(ctx: &Context, session: &DeviceSession, buf: &mut ByteBuf) -> Result<Position> {
    let mut position = position_without_location(ctx, session);

    position.set("cardStatus", buf.read_unsigned_byte()?);

    position.set_device_time(read_date(buf, session)?);

    position.set("cardResult", buf.read_unsigned_byte()?);
    let length = buf.read_unsigned_byte()?;
    position.set("driver", read_ascii(buf, length)?);
    position.set("cardCode", trim(&read_ascii(buf, 20)?));
    let length = buf.read_unsigned_byte()?;
    position.set("cardAgency", read_ascii(buf, length)?);
    position.set("cardValidity", buf.read_hex(4)?);

    Ok(position)
}

fn decode_parameters(ctx: &Context, session: &DeviceSession, buf: &mut ByteBuf) -> Result<Position> {
    let mut position = position_without_location(ctx, session);

    buf.read_unsigned_short()?; // response serial number
    buf.read_unsigned_byte()?; // parameter count

    while buf.readable_bytes() - 2 >= 5 {
        let subtype = buf.read_int()?;
        let length = buf.read_unsigned_byte()?;
        let end_index = buf.reader_index() + length;
        if end_index > buf.writer_index() - 2 {
            break;
        }
        match subtype {
            0x0001 => position.set("heartbeatInterval", buf.read_unsigned_int()?),
            0x0010 => position.set("apn", text::decode_gbk(&buf.read_bytes(length)?)),
            0x0013 => position.set("server", text::decode_gbk(&buf.read_bytes(length)?)),
            0x0018 => position.set("port", buf.read_unsigned_int()?),
            0x0027 => position.set("sleepReportInterval", buf.read_unsigned_int()?),
            0x0028 => position.set("emergencyReportInterval", buf.read_unsigned_int()?),
            0x0029 => position.set("defaultReportInterval", buf.read_unsigned_int()?),
            0x0055 => position.set("overspeedThreshold", buf.read_unsigned_int()?),
            0x0056 => position.set("speedLimitDuration", buf.read_unsigned_int()?),
            0x0080 => position.set(Position::KEY_ODOMETER, buf.read_unsigned_int()? * 100),
            0x0083 => position.set("plateNumber", trim(&text::decode_gbk(&buf.read_bytes(length)?))),
            _ => {}
        }
        buf.set_reader_index(end_index)?;
    }

    Ok(position)
}

fn decode_extension(position: &mut Position, buf: &mut ByteBuf, end_index: i32) -> Result<()> {
    while buf.reader_index() < end_index {
        let kind = buf.read_unsigned_byte()?;
        let length = buf.read_unsigned_byte()?;
        match kind {
            0x01 => position.set(Position::KEY_ODOMETER, buf.read_unsigned_int()? * 100),
            0x02 => position.set(Position::KEY_FUEL, read_scaled_short(buf, 10.0)?),
            0x03 => position.set(Position::KEY_OBD_SPEED, read_scaled_short(buf, 10.0)?),
            0x56 => {
                buf.read_unsigned_byte()?; // power level
                position.set(Position::KEY_BATTERY_LEVEL, buf.read_unsigned_byte()?);
            }
            0x61 => position.set(Position::KEY_POWER, read_scaled_short(buf, 100.0)?),
            0x69 => position.set(Position::KEY_BATTERY, read_scaled_short(buf, 100.0)?),
            0x80 => position.set(Position::KEY_OBD_SPEED, buf.read_unsigned_byte()?),
            0x81 => position.set(Position::KEY_RPM, buf.read_unsigned_short()?),
            0x82 => position.set(Position::KEY_POWER, read_scaled_short(buf, 10.0)?),
            0x83 => position.set(Position::KEY_ENGINE_LOAD, buf.read_unsigned_byte()?),
            0x84 => position.set(Position::KEY_COOLANT_TEMP, buf.read_unsigned_byte()? - 40),
            0x85 => position.set(Position::KEY_FUEL_CONSUMPTION, buf.read_unsigned_short()?),
            0x86 => position.set("intakeTemp", buf.read_unsigned_byte()? - 40),
            0x87 => position.set("intakeFlow", buf.read_unsigned_short()?),
            0x88 => position.set("intakePressure", buf.read_unsigned_byte()?),
            0x89 => position.set(Position::KEY_THROTTLE, buf.read_unsigned_byte()?),
            0x8B => position.set(Position::KEY_VIN, read_ascii(buf, 17)?),
            0x8C => position.set(Position::KEY_OBD_ODOMETER, buf.read_unsigned_int()? * 100),
            0x8D => position.set(Position::KEY_ODOMETER_TRIP, buf.read_unsigned_short()? as i64 * 1000),
            0x8E => position.set(Position::KEY_FUEL, buf.read_unsigned_byte()?),
            0xA0 => position.set(Position::KEY_DTCS, read_ascii(buf, length)?.replace(',', " ")),
            0xCC => position.set(Position::KEY_ICCID, read_ascii(buf, 20)?),
            _ => buf.skip_bytes(length)?,
        }
    }
    Ok(())
}

fn decode_coordinates(position: &mut Position, model: Option<&str>, buf: &mut ByteBuf) -> Result<()> {
    let status = buf.read_int()?;

    position.set(Position::KEY_IGNITION, bits::check(status, 0));
    if model == Some("G1C Pro") {
        position.set(Position::KEY_MOTION, bits::check(status, 4));
    }
    if model == Some("MV710G") {
        position.set(Position::KEY_ARMED, bits::check(status, 6));
    }
    position.set(Position::KEY_BLOCKED, bits::check(status, 10));
    if matches!(model, Some("MV810G" | "MV710G")) {
        position.set(Position::KEY_DOOR, bits::check(status, 16));
    }
    position.set(Position::KEY_CHARGE, bits::check(status, 26));

    position.set_valid(bits::check(status, 1));

    let latitude = read_scaled_int(buf, 1000000.0)?;
    let longitude = read_scaled_int(buf, 1000000.0)?;
    position.set_latitude(if bits::check(status, 2) { -latitude } else { latitude })?;
    position.set_longitude(if bits::check(status, 3) { -longitude } else { longitude })?;
    Ok(())
}

/// Altitude, speed, course and time, which follow the coordinates.
fn decode_motion(position: &mut Position, session: &DeviceSession, buf: &mut ByteBuf) -> Result<()> {
    position.set_altitude(buf.read_short()? as f64);
    position.set_speed(units::knots_from_kph(read_scaled_short(buf, 10.0)?));
    position.set_course(buf.read_unsigned_short()? as f64);
    position.set_time(read_date(buf, session)?);
    Ok(())
}

fn read_custom_double(buf: &mut ByteBuf) -> Result<f64> {
    let whole = buf.read_byte()?;
    let fraction = buf.read_unsigned_byte()? as f64 / 255.0;
    let sign = if whole < 0 { -1.0 } else { 1.0 };
    Ok(sign * (whole.abs() as f64 + fraction))
}

fn decode_location(ctx: &Context, session: &DeviceSession, buf: &mut ByteBuf) -> Result<Position> {
    let mut position = ctx.new_position(session);

    let model = ctx.session_model(session);
    let model = model.as_deref();

    decode_alarm(&mut position, model, buf.read_unsigned_int()?);

    decode_coordinates(&mut position, model, buf)?;
    decode_motion(&mut position, session, buf)?;

    if buf.readable_bytes() == 20 {
        buf.skip_bytes(4)?; // remaining battery and mileage
        position.set(Position::KEY_ODOMETER, buf.read_unsigned_int()? * 1000);
        position.set(Position::KEY_BATTERY, read_scaled_short(buf, 10.0)?);
        buf.read_unsigned_int()?; // area id
        position.set(Position::KEY_RSSI, buf.read_unsigned_byte()?);
        buf.skip_bytes(3)?; // reserved

        return Ok(position);
    }

    let mut network = Network::new();

    while buf.readable_bytes() > 2 {
        let subtype = buf.read_unsigned_byte()?;
        let length = buf.read_unsigned_byte()?;
        let mut end_index = buf.reader_index() + length;
        if end_index > buf.writer_index() {
            break;
        }
        if subtype == 0x80 {
            // This one takes the rest of the message, whatever its length says.
            buf.read_unsigned_byte()?; // content
            end_index = buf.writer_index() - 2;
            decode_extension(&mut position, buf, end_index)?;
        } else {
            let item = Item { subtype, length, end_index, model };
            item.decode(&mut position, &mut network, buf)?;
        }
        buf.set_reader_index(end_index)?;
    }

    if network.cell_towers.is_some() || network.wifi_access_points.is_some() {
        position.set_network(network);
    }
    Ok(position)
}

/// An additional information item of a location report.
#[derive(Clone, Copy)]
struct Item<'a> {
    subtype: i32,
    length: i32,
    end_index: i32,
    model: Option<&'a str>,
}

impl Item<'_> {
    fn decode(self, position: &mut Position, network: &mut Network, buf: &mut ByteBuf) -> Result<()> {
        let Item { subtype, length, end_index, model } = self;
        match subtype {
            0x01 => position.set(Position::KEY_ODOMETER, buf.read_unsigned_int()? * 100),
            0x02 => {
                let fuel = buf.read_unsigned_short()?;
                if bits::check(fuel, 15) {
                    position.set(Position::KEY_FUEL, bits::to(fuel, 15));
                } else {
                    position.set(Position::KEY_FUEL, fuel as f64 / 10.0);
                }
            }
            0x06 => position.set(Position::KEY_BATTERY_LEVEL, buf.read_unsigned_byte()?),
            0x0B => decode_lock(position, buf, length)?,
            0x14 => position.set("videoAlarm", buf.read_unsigned_int()?),
            0x25 => position.set(Position::KEY_INPUT, buf.read_unsigned_int()?),
            0x2B | 0xA7 => {
                position.set(format!("{}1", Position::PREFIX_ADC), read_scaled_short(buf, 100.0)?);
                position.set(format!("{}2", Position::PREFIX_ADC), read_scaled_short(buf, 100.0)?);
            }
            0x30 => position.set(Position::KEY_RSSI, buf.read_unsigned_byte()?),
            0x31 => position.set(Position::KEY_SATELLITES, buf.read_unsigned_byte()?),
            0x33 if length == 1 => position.set("mode", buf.read_unsigned_byte()?),
            0x33 => {
                let value = read_ascii(buf, length)?;
                if value.starts_with("*M00") {
                    let lock_status = java::substring(&value, 8, 8 + 7)?;
                    let battery = java::parse_int(java::substring(lock_status, 2, 5)?)?;
                    position.set(Position::KEY_BATTERY, battery as f64 / 100.0);
                }
            }
            0x51 if length == 2 || length == 16 => {
                for i in 1..=length / 2 {
                    let value = buf.read_unsigned_short()?;
                    if value != 0xffff {
                        let value = if bits::check(value, 15) { -bits::to(value, 15) } else { value };
                        position.set(format!("{}{i}", Position::PREFIX_TEMP), value as f64 / 10.0);
                    }
                }
            }
            0x56 => {
                position.set(Position::KEY_BATTERY_LEVEL, buf.read_unsigned_byte()? * 10);
                buf.read_unsigned_byte()?; // reserved
            }
            0x57 => {
                let alarm = buf.read_unsigned_short()?;
                position.add_alarm(bits::check(alarm, 8).then_some(Position::ALARM_ACCELERATION));
                position.add_alarm(bits::check(alarm, 9).then_some(Position::ALARM_BRAKING));
                position.add_alarm(bits::check(alarm, 10).then_some(Position::ALARM_CORNERING));
                buf.read_unsigned_short()?; // external switch state
                let alarm = buf.read_unsigned_int()?;
                if matches!(model, Some("MV810G" | "MV710G")) {
                    position.add_alarm(bits::check(alarm, 16).then_some(Position::ALARM_DOOR));
                }
            }
            0x60 => {
                let event = buf.read_unsigned_short()?;
                position.set(Position::KEY_EVENT, event);
                if (0x0061..=0x0066).contains(&event) {
                    buf.skip_bytes(6)?; // lock id
                    position.set(Position::KEY_DRIVER_UNIQUE_ID, read_ascii(buf, 8)?);
                }
            }
            0x63 => {
                for i in 1..=length / 11 {
                    position.set(format!("lock{i}Id"), buf.read_hex(6)?);
                    position.set(format!("lock{i}Battery"), read_scaled_short(buf, 1000.0)?);
                    position.set(format!("lock{i}Seal"), buf.read_unsigned_byte()? == 0x31);
                    buf.read_unsigned_byte()?; // physical state
                    buf.read_unsigned_byte()?; // rssi
                }
            }
            0x64 | 0x65 => {
                buf.read_unsigned_int()?; // alarm serial number
                buf.read_unsigned_byte()?; // alarm status
                position.set(if subtype == 0x64 { "adasAlarm" } else { "dmsAlarm" }, buf.read_unsigned_byte()?);
                if length >= 47 {
                    buf.set_reader_index(end_index - 16)?;
                    position.set("alarmLabel", buf.read_hex(16)?);
                }
            }
            0x67 => position.set("password", read_ascii(buf, 8)?),
            0x70 => {
                buf.read_unsigned_int()?; // alarm serial number
                buf.read_unsigned_byte()?; // alarm status
                position.add_alarm(match buf.read_unsigned_byte()? {
                    0x01 => Some(Position::ALARM_ACCELERATION),
                    0x02 => Some(Position::ALARM_BRAKING),
                    0x03 => Some(Position::ALARM_CORNERING),
                    0x16 => Some(Position::ALARM_ACCIDENT),
                    _ => None,
                });
            }
            0x68 => position.set(Position::KEY_BATTERY_LEVEL, read_scaled_short(buf, 100.0)?),
            0x69 => position.set(Position::KEY_BATTERY, read_scaled_short(buf, 100.0)?),
            0x77 => {
                while buf.reader_index() < end_index {
                    let tire = buf.read_unsigned_byte()?;
                    position.set(format!("tire{tire}SensorId"), buf.read_hex(3)?);
                    let pressure = bits::to(buf.read_unsigned_short()?, 10);
                    position.set(format!("tire{tire}Pressure"), pressure as f64 / 40.0);
                    position.set(format!("tire{tire}Temp"), buf.read_unsigned_byte()? - 50);
                    position.set(format!("tire{tire}Status"), buf.read_unsigned_byte()?);
                }
            }
            0x82 => position.set(Position::KEY_POWER, read_scaled_short(buf, 10.0)?),
            0x91 => {
                position.set(Position::KEY_BATTERY, read_scaled_short(buf, 10.0)?);
                position.set(Position::KEY_RPM, buf.read_unsigned_short()?);
                position.set(Position::KEY_OBD_SPEED, buf.read_unsigned_byte()?);
                position.set(Position::KEY_THROTTLE, buf.read_unsigned_byte()? * 100 / 255);
                position.set(Position::KEY_ENGINE_LOAD, buf.read_unsigned_byte()? * 100 / 255);
                position.set(Position::KEY_COOLANT_TEMP, buf.read_unsigned_byte()? - 40);
                buf.read_unsigned_short()?;
                position.set(Position::KEY_FUEL_CONSUMPTION, read_scaled_short(buf, 100.0)?);
                buf.read_unsigned_short()?;
                buf.read_unsigned_int()?;
                buf.read_unsigned_short()?;
                position.set(Position::KEY_FUEL_USED, read_scaled_short(buf, 100.0)?);
            }
            0x94 => {
                if length > 0 {
                    position.set(Position::KEY_VIN, read_ascii(buf, length)?);
                }
            }
            0xAC => position.set(Position::KEY_ODOMETER, buf.read_unsigned_int()?),
            0xBC => position.set("driver", trim(&read_ascii(buf, length)?)),
            0xBD => position.set(Position::KEY_DRIVER_UNIQUE_ID, read_ascii(buf, length)?),
            0xD0 => {
                let user_status = buf.read_unsigned_int()?;
                position.add_alarm(bits::check(user_status, 3).then_some(Position::ALARM_VIBRATION));
            }
            0xD3 => position.set(Position::KEY_POWER, read_scaled_short(buf, 10.0)?),
            0xD4 | 0xE1 | 0xE9 => self.decode_battery_or_cells(position, network, buf)?,
            0xD5 if length == 2 => position.set(Position::KEY_BATTERY, read_scaled_short(buf, 100.0)?),
            0xD5 => {
                let count = buf.read_unsigned_byte()?;
                for i in 1..=count {
                    position.set(format!("lock{i}Id"), buf.read_hex(5)?);
                    position.set(format!("lock{i}Card"), buf.read_hex(5)?);
                    position.set(format!("lock{i}Battery"), buf.read_unsigned_byte()?);
                    position.set(format!("lock{i}Status"), buf.read_unsigned_short()?);
                }
            }
            0xDA => {
                if length >= 3 {
                    buf.read_unsigned_short()?; // string cut count
                    let device_status = buf.read_unsigned_byte()?;
                    position.set("string", bits::check(device_status, 0));
                    position.set(Position::KEY_MOTION, bits::check(device_status, 2));
                    position.set("cover", bits::check(device_status, 3));
                }
            }
            0xE2 => {
                if model != Some("DT800") {
                    position.set(Position::KEY_FUEL, read_scaled_int(buf, 10.0)?);
                }
            }
            0xE3 => {
                if length >= 4 {
                    buf.read_unsigned_byte()?; // reserved
                    position.set(Position::KEY_BATTERY_LEVEL, buf.read_unsigned_byte()?);
                    position.set(Position::KEY_BATTERY, read_scaled_short(buf, 100.0)?);
                } else if length == 1 && buf.read_unsigned_byte()? == 1 {
                    position.add_alarm(Position::ALARM_LOW_BATTERY);
                }
            }
            0xE4 => {
                if buf.read_unsigned_byte()? == 0 {
                    position.set(Position::KEY_CHARGE, true);
                }
                position.set(Position::KEY_BATTERY_LEVEL, buf.read_unsigned_byte()?);
            }
            0xE5 => {
                if length == 1 {
                    position.set(Position::KEY_MOTION, buf.read_unsigned_byte()? == 1);
                }
            }
            0xE6 => {
                if length >= 7 && buf.bytes(buf.reader_index(), 7)? == b"$OBD-RT" {
                    decode_obd_rt(position, &buf.read_utf8(length)?)?;
                } else if length >= 11 && length % 11 == 0 {
                    while buf.reader_index() < end_index {
                        let sensor = buf.read_unsigned_byte()?;
                        buf.skip_bytes(6)?; // mac
                        position.set(format!("{}{sensor}", Position::PREFIX_TEMP), read_custom_double(buf)?);
                        position.set(format!("humidity{sensor}"), read_custom_double(buf)?);
                    }
                }
            }
            0xE7 => {
                if length == 8 {
                    let alarm = buf.read_unsigned_short()?;
                    position.add_alarm(bits::check(alarm, 0).then_some(Position::ALARM_VIBRATION));
                    position.add_alarm((bits::between(alarm, 1, 4) != 0).then_some(Position::ALARM_SOS));
                }
            }
            0xE8 if is_jc_with_extended_status(model) => decode_jc_status(position, buf, end_index)?,
            0xE8 => position.set("lockStatus", buf.read_unsigned_medium()?),
            0xEA => {
                if length > 2 {
                    decode_external_sensors(position, buf, end_index)?;
                }
            }
            0xEB => self.decode_mixed(position, network, buf)?,
            0xED => position.set(Position::KEY_CARD, trim(&read_ascii(buf, length)?)),
            0xEE => {
                if length == 6 {
                    position.set(Position::KEY_RSSI, buf.read_unsigned_byte()?);
                    position.set(Position::KEY_POWER, read_scaled_short(buf, 1000.0)?);
                    position.set(Position::KEY_BATTERY, read_scaled_short(buf, 1000.0)?);
                    position.set(Position::KEY_SATELLITES, buf.read_unsigned_byte()?);
                }
            }
            0xF0 => {
                while end_index - buf.reader_index() >= 13 {
                    let mcc = buf.read_unsigned_short()?;
                    let mnc = buf.read_unsigned_short()?;
                    let cid = buf.read_unsigned_int()?;
                    let lac = buf.read_int()?;
                    network.add_cell_tower(CellTower::with_signal(mcc, mnc, lac, cid, buf.read_unsigned_byte()?));
                }
            }
            0xF1 => position.set(Position::KEY_POWER, read_scaled_int(buf, 1000.0)?),
            0xF2 => position.set(Position::KEY_VERSION_FW, read_ascii(buf, length)?),
            0xF3 if is_aovx(model) => decode_aovx_tags(position, buf, end_index)?,
            0xF3 => decode_obd_items(position, buf, end_index)?,
            0xEC | 0xF4 => {
                if length % 7 == 0 {
                    while buf.reader_index() < end_index {
                        let mac: Vec<String> = buf.read_bytes(6)?.iter().map(|b| format!("{b:02x}")).collect();
                        network.add_wifi_access_point(WifiAccessPoint::new(mac.join(":"), buf.read_byte()?));
                    }
                }
            }
            0xF5 => {
                if length == 2 {
                    position.set("illuminance", buf.read_unsigned_short()?);
                }
            }
            0xF6 if !is_aovx(model) && length == 2 => position.set("airPressure", buf.read_unsigned_short()?),
            0xF6 if !is_aovx(model) && length == 8 => {
                position.set("imei", java::substring_from(&buf.read_hex(length)?, 1)?);
            }
            0xF6 => decode_sensor_event(position, buf)?,
            0xF7 => {
                if length == 2 {
                    position.set(Position::KEY_HUMIDITY, read_scaled_short(buf, 10.0)?);
                } else if length >= 9 {
                    buf.skip_bytes(length)?; // apn information
                } else {
                    position.set(Position::KEY_BATTERY, read_scaled_int(buf, 1000.0)?);
                    if length >= 5 && matches!(buf.read_unsigned_byte()?, 2 | 3) {
                        position.set(Position::KEY_CHARGE, true);
                    }
                    if length >= 6 {
                        position.set(Position::KEY_BATTERY_LEVEL, buf.read_unsigned_byte()?);
                    }
                }
            }
            0xF8 if is_aovx(model) => {
                buf.read_unsigned_byte()?; // working mode
                buf.skip_bytes(8)?; // imei
                position.set(Position::KEY_ICCID, buf.read_hex(10)?);
            }
            0xF8 if matches!(model, Some("C5" | "C5L")) => {
                position.set(Position::KEY_STEPS, buf.read_unsigned_short()?);
            }
            0xF8 => position.set(format!("{}2", Position::PREFIX_TEMP), read_scaled_short(buf, 10.0)? - 50.0),
            0xF9 => decode_masked_values(position, buf)?,
            0xFB => position.set("container", read_ascii(buf, length)?),
            0xFC => position.set(Position::KEY_GEOFENCE, buf.read_unsigned_byte()?),
            0xFE => match length {
                1 => position.set(Position::KEY_BATTERY_LEVEL, buf.read_unsigned_byte()?),
                2 => position.set(Position::KEY_POWER, read_scaled_short(buf, 10.0)?),
                4 => position.set(Position::KEY_ODOMETER, buf.read_unsigned_int()?),
                _ => decode_behavior(position, buf, end_index)?,
            },
            _ => {}
        }
        Ok(())
    }

    fn decode_battery_or_cells(self, position: &mut Position, network: &mut Network, buf: &mut ByteBuf) -> Result<()> {
        let Item { subtype, length, end_index, .. } = self;
        if length == 1 {
            let battery_level = buf.read_unsigned_byte()?;
            if battery_level == 0xff {
                position.set(Position::KEY_CHARGE, true);
            } else {
                position.set(Position::KEY_BATTERY_LEVEL, battery_level);
            }
        } else if subtype == 0xE1 && length >= 12 && (length - 4) % 8 == 0 {
            let mcc = buf.read_unsigned_short()?;
            let mnc = buf.read_unsigned_short()?;
            while buf.reader_index() < end_index {
                let lac = buf.read_unsigned_medium()?;
                let cid = buf.read_unsigned_int()?;
                let rssi = buf.read_unsigned_byte()?;
                if lac > 0 && lac <= 0xffff && cid <= 0xfffffff {
                    network.add_cell_tower(CellTower::with_signal(mcc, mnc, lac, cid, rssi));
                }
            }
        } else if subtype == 0xE1 && length == 2 {
            position.set(Position::KEY_POWER, read_scaled_short(buf, 10.0)?);
        } else {
            position.set(Position::KEY_DRIVER_UNIQUE_ID, buf.read_unsigned_int()?.to_string());
        }
        Ok(())
    }

    /// Item 0xEB: cell towers, a time zone, or a list of items of its own.
    fn decode_mixed(self, position: &mut Position, network: &mut Network, buf: &mut ByteBuf) -> Result<()> {
        let Item { length, end_index, .. } = self;
        if buf.get_unsigned_short(buf.reader_index())? > 200 && (length - 3) % 5 == 0 {
            let mcc = buf.read_unsigned_short()?;
            let mnc = buf.read_unsigned_byte()?;
            while buf.reader_index() < end_index {
                let lac = buf.read_unsigned_short()?;
                let cid = buf.read_unsigned_short()? as i64;
                network.add_cell_tower(CellTower::with_signal(mcc, mnc, lac, cid, buf.read_unsigned_byte()?));
            }
        } else if buf.is_printable(length)? {
            position.set("timezone", buf.read_utf8(length)?);
        } else {
            while buf.reader_index() < end_index {
                let extended_length = buf.read_unsigned_short()?;
                let extended_end_index = buf.reader_index() + extended_length;
                let extended_type = buf.read_unsigned_short()?;
                decode_mixed_item(position, network, buf, extended_type, extended_length)?;
                buf.set_reader_index(extended_end_index)?;
            }
        }
        Ok(())
    }
}

fn decode_mixed_item(
    position: &mut Position,
    network: &mut Network,
    buf: &mut ByteBuf,
    kind: i32,
    length: i32,
) -> Result<()> {
    match kind {
        0x0001 => {
            position.set("fuel1", read_scaled_short(buf, 10.0)?);
            buf.read_unsigned_byte()?; // unused
        }
        0x0023 => position.set("fuel2", java::parse_double(&read_ascii(buf, 6)?)?),
        0x002D if length == 6 => position.set(Position::KEY_POWER, read_scaled_int(buf, 1000.0)?),
        0x002D => position.set(Position::KEY_BATTERY, read_scaled_short(buf, 1000.0)?),
        0x0089 => {
            let alarm = buf.read_unsigned_int()?;
            position.add_alarm((!bits::check(alarm, 0)).then_some(Position::ALARM_POWER_OFF));
            position.add_alarm((!bits::check(alarm, 12)).then_some(Position::ALARM_REMOVING));
        }
        0x00B2 => position.set(Position::KEY_ICCID, text::strip_trailing('f', &buf.read_hex(10)?)),
        0x00B9 => {
            buf.read_unsigned_byte()?; // count
            let wifi = read_ascii(buf, length - 3)?;
            for pair in java::split(&wifi, ",").chunks_exact(2) {
                if let [mac, signal] = pair {
                    network.add_wifi_access_point(WifiAccessPoint::new(*mac, java::parse_int(signal)?));
                }
            }
        }
        0x00C5 => {
            let alarm = buf.read_unsigned_int()?;
            position.add_alarm((!bits::check(alarm, 6)).then_some(Position::ALARM_VIBRATION));
            match bits::between_long(alarm, 23, 25) {
                0 => position.set(Position::KEY_MOTION, true),
                1 => position.set(Position::KEY_MOTION, false),
                _ => {}
            }
        }
        0x00C6 => {
            let battery_alarm = buf.read_unsigned_byte()?;
            if battery_alarm == 0x03 || battery_alarm == 0x04 {
                position.set(Position::KEY_ALARM, Position::ALARM_LOW_BATTERY);
            }
            position.set("batteryAlarm", battery_alarm);
        }
        0x00CE => position.set(Position::KEY_POWER, read_scaled_short(buf, 100.0)?),
        0x00D8 => network.add_cell_tower(CellTower::new(
            buf.read_unsigned_short()?,
            buf.read_unsigned_byte()?,
            buf.read_unsigned_short()?,
            buf.read_unsigned_int()?,
        )),
        0x00A8 | 0x00E1 => position.set(Position::KEY_BATTERY_LEVEL, buf.read_unsigned_byte()?),
        _ => {}
    }
    Ok(())
}

fn decode_lock(position: &mut Position, buf: &mut ByteBuf, length: i32) -> Result<()> {
    position.set("lockCommand", buf.read_unsigned_byte()?);
    if (5..=6).contains(&length) {
        position.set("lockCard", buf.read_unsigned_int()?);
    } else if length >= 7 {
        position.set("lockPassword", read_ascii(buf, 6)?);
    }
    if length % 2 == 0 {
        position.set("unlockResult", buf.read_unsigned_byte()?);
    }
    Ok(())
}

/// Item 0xE8 of Jimi cameras.
fn decode_jc_status(position: &mut Position, buf: &mut ByteBuf, end_index: i32) -> Result<()> {
    let alarm = match buf.read_unsigned_short()? {
        0x2002 => {
            buf.read_unsigned_byte()?; // packet length
            position.set("uploadMode", buf.read_unsigned_byte()?);
            position.set("buffered", buf.read_unsigned_byte()? == 1);
            None
        }
        0x2003 => {
            buf.read_unsigned_byte()?; // packet length
            position.set(Position::KEY_CHARGE, buf.read_unsigned_byte()? == 1);
            let battery_status = buf.read_unsigned_byte()?;
            if (1..=6).contains(&battery_status) {
                position.set(Position::KEY_BATTERY_LEVEL, battery_status * 100 / 6);
            }
            position.set(Position::KEY_BATTERY, read_scaled_short(buf, 100.0)?);
            position.set(Position::KEY_RSSI, buf.read_unsigned_byte()?);
            position.set(Position::KEY_POWER, read_scaled_short(buf, 100.0)?);
            None
        }
        0x2005 => {
            buf.read_unsigned_byte()?; // packet length
            while buf.reader_index() < end_index {
                let status_id = buf.read_unsigned_short()?;
                let status_length = buf.read_unsigned_byte()?;
                let status_end_index = buf.reader_index() + status_length;
                match status_id {
                    0x0001 => position.set(Position::KEY_BATTERY, read_scaled_short(buf, 100.0)?),
                    0x0002 => position.set("dataUsage", buf.read_unsigned_int()?),
                    0x0003 => position.set(Position::KEY_BATTERY_LEVEL, buf.read_unsigned_byte()?),
                    0x0004 => position.set(Position::KEY_CHARGE, buf.read_unsigned_byte()? == 0),
                    0x0005 => position.set(Position::KEY_ICCID, java::substring(&buf.read_hex(10)?, 0, 19)?),
                    0x0007 => position.set(Position::KEY_HDOP, read_scaled_short(buf, 10.0)?),
                    0x2001 => position.set(Position::KEY_POWER, read_scaled_short(buf, 10.0)?),
                    _ => {}
                }
                buf.set_reader_index(status_end_index)?;
            }
            None
        }
        0x0001 => Some(Position::ALARM_FAULT),
        0x0400 | 0x0412 => Some(Position::ALARM_ACCELERATION),
        0x0401 | 0x0413 => Some(Position::ALARM_BRAKING),
        0x0402 | 0x0414 => Some(Position::ALARM_CORNERING),
        0x0403 => Some(Position::ALARM_OVERSPEED),
        0x0405 | 0x0416 | 0x0417 => Some(Position::ALARM_ACCIDENT),
        0x0406 => Some(Position::ALARM_VIBRATION),
        0x0407 => Some(Position::ALARM_TOW),
        0x0408 => Some(Position::ALARM_GEOFENCE_ENTER),
        0x0409 => Some(Position::ALARM_GEOFENCE_EXIT),
        0x040C => Some(Position::ALARM_DOOR),
        0x0415 => Some(Position::ALARM_LANE_CHANGE),
        0x0C01 => Some(Position::ALARM_SOS),
        0x0C02 => Some(Position::ALARM_LOW_POWER),
        0x0C03 => {
            position.set(Position::KEY_IGNITION, true);
            None
        }
        0x0C04 => {
            position.set(Position::KEY_IGNITION, false);
            None
        }
        0x0C05 => Some(Position::ALARM_GENERAL),
        0x0C0E => Some(Position::ALARM_POWER_CUT),
        0x0C0F => Some(Position::ALARM_LOW_BATTERY),
        0x0C10 => Some(Position::ALARM_POWER_OFF),
        0x0C12 => Some(Position::ALARM_TAMPERING),
        _ => None,
    };
    position.add_alarm(alarm);
    Ok(())
}

fn decode_external_sensors(position: &mut Position, buf: &mut ByteBuf, end_index: i32) -> Result<()> {
    buf.read_unsigned_byte()?; // extended info type
    while buf.reader_index() + 2 <= end_index {
        let kind = buf.read_unsigned_byte()?;
        let length = buf.read_unsigned_byte()?;
        if buf.reader_index() + length > end_index {
            break;
        }
        let next_index = buf.reader_index() + length;
        match kind {
            0x11 => {
                position.set("externalAlarms", buf.read_unsigned_short()?);
                position.set("alarmThresholdType", buf.read_unsigned_byte()?);
                buf.read_unsigned_int()?; // upper threshold
                buf.read_unsigned_int()?; // current value
                buf.read_unsigned_int()?; // lower threshold
            }
            0x13 => position.set("externalIlluminance", buf.read_unsigned_short()?),
            0x14 => position.set("externalAirPressure", buf.read_unsigned_short()?),
            0x15 => position.set("externalHumidity", read_scaled_short(buf, 10.0)?),
            0x16 => position.set("externalTemp", read_scaled_short(buf, 10.0)? - 50.0),
            _ => {}
        }
        buf.set_reader_index(next_index)?;
    }
    Ok(())
}

fn decode_aovx_tags(position: &mut Position, buf: &mut ByteBuf, end_index: i32) -> Result<()> {
    let mask = buf.read_unsigned_byte()?;
    let mut index = 0;
    while buf.reader_index() < end_index {
        index += 1;
        position.set(format!("tag{index}Mac"), buf.read_hex(6)?);
        position.set(format!("tag{index}Rssi"), buf.read_byte()?);
        if bits::check(mask, 0) {
            position.set(format!("tag{index}Name"), trim(&read_ascii(buf, 10)?));
        }
        if bits::check(mask, 1) {
            buf.skip_bytes(2)?; // firmware version
        }
        if bits::check(mask, 2) {
            position.set(format!("tag{index}Battery"), read_scaled_short(buf, 1000.0)?);
        }
        if bits::check(mask, 3) {
            position.set(format!("tag{index}Temp"), buf.read_short()? as f64 / 10.0);
        }
        if bits::check(mask, 4) {
            position.set(format!("tag{index}Humidity"), buf.read_short()? as f64 / 10.0);
        }
        if bits::check(mask, 5) {
            buf.skip_bytes(6)?; // accelerometer
        }
        if bits::check(mask, 6) {
            buf.skip_bytes(2)?; // reserved
        }
        if bits::check(mask, 7) {
            buf.skip_bytes(2)?; // reserved
        }
    }
    Ok(())
}

fn decode_obd_items(position: &mut Position, buf: &mut ByteBuf, end_index: i32) -> Result<()> {
    while buf.reader_index() < end_index {
        let kind = buf.read_unsigned_short()?;
        let length = buf.read_unsigned_byte()?;
        match kind {
            0x0002 => position.set(Position::KEY_OBD_SPEED, read_scaled_short(buf, 10.0)?),
            0x0003 => position.set(Position::KEY_RPM, buf.read_unsigned_short()?),
            0x0004 => position.set(Position::KEY_POWER, read_scaled_short(buf, 1000.0)?),
            0x0005 => position.set(Position::KEY_OBD_ODOMETER, buf.read_unsigned_int()? * 100),
            0x0007 => position.set(Position::KEY_FUEL_CONSUMPTION, read_scaled_short(buf, 10.0)?),
            0x0008 => position.set(Position::KEY_ENGINE_LOAD, read_scaled_short(buf, 10.0)?),
            0x0009 => position.set(Position::KEY_COOLANT_TEMP, buf.read_unsigned_short()? - 40),
            0x000B => position.set("intakePressure", buf.read_unsigned_short()?),
            0x000C => position.set("intakeTemp", buf.read_unsigned_short()? - 40),
            0x000D => position.set("intakeFlow", buf.read_unsigned_short()?),
            0x000E => position.set(Position::KEY_THROTTLE, buf.read_unsigned_short()? * 100 / 255),
            0x0050 => position.set(Position::KEY_VIN, read_ascii(buf, 17)?),
            0x0051 => position.set("cvn", buf.read_hex(length)?),
            0x0052 => position.set("calid", read_ascii(buf, length)?),
            0x0100 => position.set(Position::KEY_ODOMETER_TRIP, read_scaled_short(buf, 10.0)?),
            0x0102 => position.set("tripFuel", read_scaled_short(buf, 10.0)?),
            0x0112 => position.set("hardAccelerationCount", buf.read_unsigned_short()?),
            0x0113 => position.set("hardDecelerationCount", buf.read_unsigned_short()?),
            0x0114 => position.set("hardCorneringCount", buf.read_unsigned_short()?),
            _ => buf.skip_bytes(length)?,
        }
    }
    Ok(())
}

fn decode_sensor_event(position: &mut Position, buf: &mut ByteBuf) -> Result<()> {
    let event = buf.read_unsigned_byte()?;
    position.set(Position::KEY_EVENT, event);
    if event == 2 {
        position.set(Position::KEY_MOTION, true);
    }
    let mask = buf.read_unsigned_byte()?;
    if bits::check(mask, 0) {
        position.set("lightSensor", buf.read_unsigned_short()?);
    }
    if bits::check(mask, 1) {
        position.set(format!("{}1", Position::PREFIX_TEMP), buf.read_short()? as f64 / 10.0);
    }
    if bits::check(mask, 2) {
        position.set(Position::KEY_HUMIDITY, buf.read_short()? as f64 / 10.0);
    }
    if bits::check(mask, 3) {
        let (x, y, z) = (buf.read_short()?, buf.read_short()?, buf.read_short()?);
        position.set(Position::KEY_G_SENSOR, format!("[{x},{y},{z}]"));
    }
    if bits::check(mask, 4) {
        buf.skip_bytes(10)?; // threshold configuration
    }
    if bits::check(mask, 5) {
        position.set("airPressure", buf.read_unsigned_short()?);
    }
    Ok(())
}

/// Item 0xF9: a mask, then the values it announces.
fn decode_masked_values(position: &mut Position, buf: &mut ByteBuf) -> Result<()> {
    let mask = buf.read_unsigned_short()?;
    if bits::check(mask, 0) {
        buf.skip_bytes(4)?; // gnss age
    }
    if bits::check(mask, 1) {
        buf.skip_bytes(4)?; // acc on time
    }
    if bits::check(mask, 2) {
        position.set(Position::KEY_HDOP, read_scaled_short(buf, 10.0)?);
    }
    if bits::check(mask, 3) {
        buf.skip_bytes(6)?; // gnss time
    }
    if bits::check(mask, 5) {
        buf.skip_bytes(8)?; // sampling and report interval
    }
    if bits::check(mask, 6) {
        position.set(format!("{}3", Position::PREFIX_TEMP), buf.read_short()? as f64 / 10.0);
        buf.skip_bytes(4)?; // external temperature thresholds
    }
    Ok(())
}

/// Item 0xFE when it holds driving behavior and the battery level.
fn decode_behavior(position: &mut Position, buf: &mut ByteBuf, end_index: i32) -> Result<()> {
    let mark = buf.read_unsigned_byte()?;
    if mark == 0x7C {
        while buf.reader_index() < end_index {
            let kind = buf.read_unsigned_byte()?;
            let length = buf.read_unsigned_byte()?;
            if kind == 0x01 {
                let alarms = buf.read_unsigned_int()?;
                position.add_alarm(bits::check(alarms, 0).then_some(Position::ALARM_ACCELERATION));
                position.add_alarm(bits::check(alarms, 1).then_some(Position::ALARM_BRAKING));
                position.add_alarm(bits::check(alarms, 2).then_some(Position::ALARM_CORNERING));
                position.add_alarm(bits::check(alarms, 3).then_some(Position::ALARM_ACCIDENT));
                position.add_alarm(bits::check(alarms, 4).then_some(Position::ALARM_TAMPERING));
            } else {
                buf.skip_bytes(length)?;
            }
        }
    }
    position.set(Position::KEY_BATTERY_LEVEL, buf.read_unsigned_byte()?);
    Ok(())
}

fn decode_location_2(ctx: &Context, session: &DeviceSession, buf: &mut ByteBuf, kind: i32) -> Result<Position> {
    let mut position = ctx.new_position(session);

    jt600::decode_binary_location(buf, &mut position, 0)?;
    position.set_valid(kind != MSG_LOCATION_REPORT_BLIND);

    position.set(Position::KEY_RSSI, buf.read_unsigned_byte()?);
    position.set(Position::KEY_SATELLITES, buf.read_unsigned_byte()?);
    position.set(Position::KEY_ODOMETER, buf.read_unsigned_int()? * 1000);

    let battery = buf.read_unsigned_byte()?;
    if battery <= 100 {
        position.set(Position::KEY_BATTERY_LEVEL, battery);
    } else if battery == 0xAA || battery == 0xAB {
        position.set(Position::KEY_CHARGE, true);
    }

    let cid = buf.read_unsigned_int()?;
    let lac = buf.read_unsigned_short()?;
    if cid > 0 && lac > 0 {
        position.set_network(Network::from(jt600::cell_tower(ctx.config(), cid, lac)));
    }

    let product = buf.read_unsigned_byte()?;
    let status = buf.read_unsigned_short()?;
    let alarm = buf.read_unsigned_short()?;

    if product == 1 || product == 2 {
        position.add_alarm(bits::check(alarm, 0).then_some(Position::ALARM_LOW_POWER));
    } else if product == 3 {
        position.set(Position::KEY_BLOCKED, bits::check(status, 5));
        position.add_alarm(bits::check(alarm, 0).then_some(Position::ALARM_OVERSPEED));
        position.add_alarm(bits::check(alarm, 1).then_some(Position::ALARM_LOW_POWER));
        position.add_alarm(bits::check(alarm, 2).then_some(Position::ALARM_VIBRATION));
        position.add_alarm(bits::check(alarm, 3).then_some(Position::ALARM_LOW_BATTERY));
        position.add_alarm(bits::check(alarm, 5).then_some(Position::ALARM_GEOFENCE_ENTER));
        position.add_alarm(bits::check(alarm, 6).then_some(Position::ALARM_GEOFENCE_EXIT));
    }

    position.set(Position::KEY_STATUS, status);

    while buf.readable_bytes() > 2 {
        let id = buf.read_unsigned_byte()?;
        let length = buf.read_unsigned_byte()?;
        match id {
            0x02 => position.set_altitude(buf.read_short()? as f64),
            0x10 => position.set("wakeSource", buf.read_unsigned_byte()?),
            0x0A if length == 3 => {
                buf.read_unsigned_short()?; // mcc
                buf.read_unsigned_byte()?; // mnc
            }
            0x0B => decode_lock(&mut position, buf, length)?,
            0x0C => {
                let mut axis = || -> Result<i32> {
                    let value = buf.read_unsigned_short()?;
                    Ok(if value > 0x8000 { value - 0x10000 } else { value })
                };
                let (x, y, z) = (axis()?, axis()?, axis()?);
                position.set("tilt", format!("[{x},{y},{z}]"));
            }
            0xFC => position.set(Position::KEY_GEOFENCE, buf.read_unsigned_byte()?),
            _ => buf.skip_bytes(length)?,
        }
    }

    Ok(position)
}

fn decode_location_batch(
    ctx: &Context,
    session: &DeviceSession,
    buf: &mut ByteBuf,
    kind: i32,
) -> Result<Vec<Position>> {
    let mut positions = Vec::new();

    let mut location_type = 0;
    if kind == MSG_LOCATION_BATCH {
        buf.read_unsigned_short()?; // count
        location_type = buf.read_unsigned_byte()?;
    }

    while buf.readable_bytes() > 2 {
        let length = if kind == MSG_LOCATION_BATCH_2 { buf.read_unsigned_byte()? } else { buf.read_unsigned_short()? };
        let mut fragment = buf.read_slice(length)?;
        let mut position = decode_location(ctx, session, &mut fragment)?;
        if location_type > 0 {
            position.set(Position::KEY_ARCHIVE, true);
        }
        positions.push(position);
    }

    Ok(positions)
}

fn decode_transparent(ctx: &Context, session: &DeviceSession, buf: &mut ByteBuf) -> Result<Option<Position>> {
    let kind = buf.read_unsigned_byte()?;
    let mut position = ctx.new_position(session);

    match kind {
        0x01 | 0x04 => {
            let length = buf.readable_bytes() - 2;
            if !buf.is_printable(length)? {
                return Ok(None);
            }
            ctx.last_location(&mut position, None);
            position.set(Position::KEY_RESULT, read_ascii(buf, length)?);
        }
        0x40 => {
            ctx.last_location(&mut position, None);
            let content = read_ascii(buf, buf.readable_bytes())?;
            let content = trim(&content);
            if content.starts_with("GTSL") {
                position.set(Position::KEY_DRIVER_UNIQUE_ID, java::split(content, "|").get(4).copied());
            } else {
                position.set("data", content);
            }
            if position.attributes.is_empty() {
                return Ok(None);
            }
        }
        0x41 => {
            ctx.last_location(&mut position, None);
            let content = read_ascii(buf, buf.readable_bytes() - 2)?;
            decode_obd_rt(&mut position, trim(&content))?;
        }
        0xF0 => {
            let model = ctx.session_model(session);
            let model = model.as_deref();
            if model.is_some_and(|model| model.starts_with("JC")) {
                ctx.last_location(&mut position, None);
                position.set(Position::KEY_RESULT, read_ascii(buf, buf.readable_bytes() - 2)?);
            } else {
                return decode_vehicle_data(ctx, session, position, model, buf);
            }
        }
        0xFF => {
            position.set_valid(true);
            position.set_time(read_date(buf, session)?);
            position.set_latitude(buf.read_int()? as f64 / 1000000.0)?;
            position.set_longitude(buf.read_int()? as f64 / 1000000.0)?;
            position.set_altitude(buf.read_short()? as f64);
            position.set_speed(units::knots_from_kph(read_scaled_short(buf, 10.0)?));
            position.set_course(buf.read_unsigned_short()? as f64);
        }
        0xF3 => {
            while buf.readable_bytes() > 4 {
                let subtype = buf.read_unsigned_short()?;
                let length = buf.read_unsigned_short()?;
                let end_index = buf.reader_index() + length;
                match subtype {
                    0x0002 => position.set("collision", read_scaled_short(buf, 256.0)? / 100.0),
                    0x0006 => position.set_device_time(read_date(buf, session)?),
                    _ => {}
                }
                buf.set_reader_index(end_index)?;
            }
            let time = position.device_time;
            ctx.last_location(&mut position, time);
        }
        0x53 | 0x54 => {
            decode_coordinates(&mut position, ctx.session_model(session).as_deref(), buf)?;
            decode_motion(&mut position, session, buf)?;
            if kind == 0x53 {
                decode_node_tags(&mut position, buf)?;
            } else {
                decode_samples(&mut position, buf)?;
            }
        }
        _ => return Ok(None),
    }

    Ok(Some(position))
}

fn decode_node_tags(position: &mut Position, buf: &mut ByteBuf) -> Result<()> {
    buf.read_unsigned_byte()?; // total node count across all subcontracted packets
    while buf.readable_bytes() > 2 {
        let index = buf.read_unsigned_byte()? + 1;
        position.set(format!("tag{index}Mac"), buf.read_hex(6)?);
        position.set(format!("tag{index}Rssi"), buf.read_byte()?);
        let length = buf.read_unsigned_byte()?;
        position.set(format!("tag{index}Data"), buf.read_hex(length)?);
    }
    Ok(())
}

fn decode_samples(position: &mut Position, buf: &mut ByteBuf) -> Result<()> {
    while buf.readable_bytes() > 2 {
        let mask = buf.read_unsigned_short()?;
        buf.skip_bytes(6)?; // sample time
        if bits::check(mask, 0) {
            position.set("lightSensor", buf.read_unsigned_short()?);
        }
        if bits::check(mask, 1) {
            position.set(Position::KEY_DEVICE_TEMP, buf.read_short()? as f64 / 10.0);
            position.set(Position::KEY_HUMIDITY, buf.read_short()? as f64 / 10.0);
        }
        if bits::check(mask, 2) {
            position.set(format!("{}3", Position::PREFIX_TEMP), buf.read_short()? as f64 / 10.0);
        }
        if bits::check(mask, 3) {
            buf.skip_bytes(6)?; // acceleration
        }
        if bits::check(mask, 4) {
            position.set("airPressure", buf.read_unsigned_short()?);
        }
    }
    Ok(())
}

/// Transparent message 0xF0: data from the vehicle, trouble codes, alarms and trips.
fn decode_vehicle_data(
    ctx: &Context,
    session: &DeviceSession,
    mut position: Position,
    model: Option<&str>,
    buf: &mut ByteBuf,
) -> Result<Option<Position>> {
    let time = read_date(buf, session)?;

    if buf.read_unsigned_byte()? > 0 {
        position.set(Position::KEY_ARCHIVE, true);
    }

    buf.read_unsigned_byte()?; // vehicle type

    let subtype = buf.read_unsigned_byte()?;
    match subtype {
        0x01 => decode_vehicle_items(&mut position, buf)?,
        0x02 => {
            let mut codes = Vec::new();
            let count = buf.read_unsigned_short()?;
            for _ in 0..count {
                buf.read_unsigned_int()?; // system id
                let code_count = buf.read_unsigned_short()?;
                for _ in 0..code_count {
                    buf.read_unsigned_int()?; // dtc
                    buf.read_unsigned_int()?; // status
                    let length = buf.read_unsigned_short()?;
                    codes.push(trim(&read_ascii(buf, length)?).to_owned());
                }
            }
            position.set(Position::KEY_DTCS, codes.join(" "));
        }
        0x03 => {
            let count = buf.read_unsigned_byte()?;
            for _ in 0..count {
                let id = buf.read_unsigned_byte()?;
                let length = buf.read_unsigned_byte()?;
                position.add_alarm(match id {
                    0x01 => Some(Position::ALARM_POWER_RESTORED),
                    0x02 => Some(Position::ALARM_POWER_CUT),
                    0x0E => Some(Position::ALARM_IDLE),
                    0x1A => Some(Position::ALARM_ACCELERATION),
                    0x1B => Some(Position::ALARM_BRAKING),
                    0x1C => Some(Position::ALARM_CORNERING),
                    0x1D..=0x1F => Some(Position::ALARM_LANE_CHANGE),
                    0x23 => Some(Position::ALARM_FATIGUE_DRIVING),
                    0x25 => Some(Position::ALARM_OVERSPEED),
                    0x26..=0x28 => Some(Position::ALARM_ACCIDENT),
                    0x31 | 0x32 => Some(Position::ALARM_DOOR),
                    _ => None,
                });
                buf.skip_bytes(length)?;
            }
        }
        0x04 => {
            let trip_property = buf.read_unsigned_byte()?;
            position.set("tripNumber", buf.read_unsigned_int()?);
            buf.skip_bytes(6)?; // start time
            if trip_property == 0x02 {
                buf.skip_bytes(6)?; // end time
                buf.skip_bytes(8)?; // start location
                buf.skip_bytes(8)?; // end location
                buf.skip_bytes(1)?; // location flags
                position.set("idlingCount", buf.read_unsigned_short()?);
                position.set("idlingTime", buf.read_unsigned_short()?);
                position.set(Position::KEY_ODOMETER_TRIP, buf.read_unsigned_short()? as i64 * 100);
                position.set("tripFuel", read_scaled_short(buf, 100.0)?);
            }
        }
        0x0B => {
            if buf.read_unsigned_byte()? > 0 {
                position.set(Position::KEY_VIN, read_ascii(buf, 17)?);
            }
        }
        0x15 => match buf.read_int()? {
            51 => position.add_alarm(Position::ALARM_ACCELERATION),
            52 => position.add_alarm(Position::ALARM_BRAKING),
            53 => position.add_alarm(Position::ALARM_CORNERING),
            54 => position.add_alarm(Position::ALARM_LANE_CHANGE),
            56 => position.add_alarm(Position::ALARM_ACCIDENT),
            event => position.set(Position::KEY_EVENT, event),
        },
        _ => return Ok(None),
    }

    ctx.last_location(&mut position, time);
    if matches!(subtype, 0x01..=0x03) {
        decode_coordinates(&mut position, model, buf)?;
        position.set_time(time);
    }

    Ok(Some(position))
}

fn decode_vehicle_items(position: &mut Position, buf: &mut ByteBuf) -> Result<()> {
    let count = buf.read_unsigned_byte()?;
    for _ in 0..count {
        let id = buf.read_unsigned_short()?;
        let length = buf.read_unsigned_byte()?;
        match id {
            0x0102 | 0x0528 | 0x0546 => position.set(Position::KEY_ODOMETER, buf.read_unsigned_int()? * 100),
            0x0103 => position.set(Position::KEY_FUEL, read_scaled_int(buf, 100.0)?),
            0x0111 => position.set("fuelTemp", buf.read_unsigned_byte()? - 40),
            0x012E => position.set("oilLevel", read_scaled_short(buf, 10.0)?),
            0x052A => position.set(Position::KEY_FUEL, read_scaled_short(buf, 100.0)?),
            0x0105 | 0x052C => position.set(Position::KEY_FUEL_USED, read_scaled_int(buf, 100.0)?),
            0x014A | 0x0537 | 0x0538 | 0x0539 => {
                position.set(Position::KEY_FUEL_CONSUMPTION, read_scaled_short(buf, 100.0)?);
            }
            0x052B => position.set(Position::KEY_FUEL, buf.read_unsigned_byte()?),
            0x052D => position.set(Position::KEY_COOLANT_TEMP, buf.read_unsigned_byte()? - 40),
            0x052E => position.set("airTemp", buf.read_unsigned_byte()? - 40),
            0x0530 => position.set(Position::KEY_POWER, read_scaled_short(buf, 1000.0)?),
            0x0535 => position.set(Position::KEY_OBD_SPEED, read_scaled_short(buf, 10.0)?),
            0x0536 => position.set(Position::KEY_RPM, buf.read_unsigned_short()?),
            0x053D => position.set("intakePressure", read_scaled_short(buf, 10.0)?),
            0x0544 => position.set("liquidLevel", buf.read_unsigned_byte()?),
            0x0547 | 0x0548 => position.set(Position::KEY_THROTTLE, buf.read_unsigned_byte()?),
            0xFEEC => position.set(Position::KEY_VIN, read_ascii(buf, length)?),
            _ => {
                let key = format!("{}{id}", Position::PREFIX_IO);
                match length {
                    1 => position.set(key, buf.read_unsigned_byte()?),
                    2 => position.set(key, buf.read_unsigned_short()?),
                    4 => position.set(key, buf.read_unsigned_int()?),
                    _ => buf.skip_bytes(length)?,
                }
            }
        }
    }
    Ok(())
}

static COMMAND_DATE_FORMAT: LazyLock<DateFormat> =
    LazyLock::new(|| DateFormat::new("yyMMddHHmmss").with_zone(TimeZone::UTC));

#[derive(Default)]
struct Jt808Encoder {
    /// Set by Traccar's tests, which call the setter of the decoder.
    protocol_version: Option<i32>,
}

impl ProtocolEncoder for Jt808Encoder {
    fn encode(&mut self, ctx: &mut Context, command: &mut Command) -> Result<Option<Message>> {
        if self.protocol_version.is_some() {
            ctx.state::<Format>().protocol_version = self.protocol_version;
        }
        let format = *ctx.state::<Format>();

        let alternative = ctx.lookup_bool(&keys::PROTOCOL_ALTERNATIVE.with_prefix(ctx.protocol()), command.device_id);

        let id_length = if format.protocol_version.is_some() { 10 } else { 6 };
        let id = encode_id(&ctx.unique_id(command.device_id)?, id_length)?;
        let model = ctx.device_model(command.device_id);
        let model = model.as_deref();

        let mut data = ByteBuf::new();
        let kind = match command.kind.as_str() {
            Command::TYPE_CUSTOM => {
                let content = required(command, Command::KEY_DATA)?;
                match model {
                    Some("AL300" | "GL100" | "VL300") => {
                        data.write_byte(1); // number of parameters
                        data.write_int(0xF030); // AT command transparent transmission
                        data.write_byte(java::len(&content));
                        data.write_string(&content);
                        MSG_CONFIGURATION_PARAMETERS
                    }
                    Some("BSJ" | "C5" | "C5L") => {
                        data.write_byte(1); // flag
                        data.write_bytes(&text::encode_gbk(&content));
                        MSG_SEND_TEXT_MESSAGE
                    }
                    Some(model) if model.starts_with("JC") => {
                        data.write_byte(0xF0); // online command
                        data.write_string(&content);
                        MSG_TRANSPARENT_DOWNLINK
                    }
                    _ => return Ok(Some(data::parse_hex(&content)?.into())),
                }
            }
            Command::TYPE_REBOOT_DEVICE => {
                data.write_byte(1); // number of parameters
                data.write_byte(0x23); // parameter id
                data.write_byte(1); // parameter value length
                data.write_byte(0x03); // restart
                MSG_PARAMETER_SETTING
            }
            Command::TYPE_POSITION_PERIODIC => {
                data.write_byte(1); // number of parameters
                data.write_byte(0x06); // parameter id
                data.write_byte(4); // parameter value length
                data.write_int(command.get_i32(Command::KEY_FREQUENCY)?);
                MSG_PARAMETER_SETTING
            }
            Command::TYPE_POSITION_SINGLE => MSG_LOCATION_QUERY,
            Command::TYPE_POSITION_STOP => {
                data.write_short(0);
                data.write_int(0);
                MSG_TEMPORARY_TRACKING
            }
            Command::TYPE_ALARM_ARM | Command::TYPE_ALARM_DISARM => {
                let username = "user";
                data.write_byte(1); // number of parameters
                data.write_byte(0x24); // parameter id
                data.write_byte(1 + java::len(username)); // parameter value length
                data.write_byte((command.kind == Command::TYPE_ALARM_ARM) as i32);
                data.write_string(username);
                MSG_PARAMETER_SETTING
            }
            Command::TYPE_ALARM_DISMISS => {
                data.write_short(0);
                data.write_int(0);
                MSG_ALARM_ACK
            }
            Command::TYPE_ENGINE_STOP | Command::TYPE_ENGINE_RESUME => {
                let stop = command.kind == Command::TYPE_ENGINE_STOP;
                if alternative {
                    data.write_byte(stop as i32);
                    data.write_bytes(&data::parse_hex(&COMMAND_DATE_FORMAT.format(Date::now()))?);
                    MSG_OIL_CONTROL
                } else {
                    match model {
                        Some("VL300") => data.write_string(if stop { "#0;1" } else { "#0;0" }),
                        Some("W15L") => data.write_byte(if stop { 0x64 } else { 0x65 }),
                        _ => data.write_byte(if stop { 0xf0 } else { 0xf1 }),
                    };
                    MSG_TERMINAL_CONTROL
                }
            }
            Command::TYPE_SET_CONNECTION => {
                let server = required(command, Command::KEY_SERVER)?;
                data.write_byte(2); // number of parameters
                data.write_int(0x13); // server address
                data.write_byte(java::len(&server));
                data.write_string(&server);
                data.write_int(0x18); // server tcp port
                data.write_byte(4);
                data.write_int(command.get_i32(Command::KEY_PORT)?);
                MSG_CONFIGURATION_PARAMETERS
            }
            Command::TYPE_POWER_OFF => {
                data.write_byte(0x02); // power off
                MSG_TERMINAL_CONTROL
            }
            Command::TYPE_FACTORY_RESET => {
                data.write_byte(0x03); // factory reset
                MSG_TERMINAL_CONTROL
            }
            Command::TYPE_MESSAGE => {
                data.write_byte(0x04); // display on terminal
                data.write_bytes(&text::encode_gbk(&required(command, Command::KEY_MESSAGE)?));
                MSG_SEND_TEXT_MESSAGE
            }
            Command::TYPE_VOICE_MESSAGE => {
                data.write_byte(0x08); // tts voice broadcast
                data.write_bytes(&text::encode_gbk(&required(command, Command::KEY_MESSAGE)?));
                MSG_SEND_TEXT_MESSAGE
            }
            Command::TYPE_REQUEST_PHOTO => {
                data.write_byte(command.get_i32(Command::KEY_INDEX)?); // channel
                data.write_short(1); // take one photo
                data.write_zero(9); // photo interval and image parameters
                MSG_TAKE_PHOTO
            }
            Command::TYPE_SET_SPEED_LIMIT => {
                let has_duration = command.has_attribute(Command::KEY_DURATION);
                data.write_byte(if has_duration { 2 } else { 1 }); // number of parameters
                data.write_int(0x0055); // overspeed threshold
                data.write_byte(4);
                data.write_int(command.get_i32(Command::KEY_DATA)?);
                if has_duration {
                    data.write_int(0x0056); // overspeed duration
                    data.write_byte(4);
                    data.write_int(command.get_i32(Command::KEY_DURATION)?);
                }
                MSG_CONFIGURATION_PARAMETERS
            }
            Command::TYPE_OUTPUT_CONTROL => {
                data.write_byte(command.get_i32(Command::KEY_INDEX)?); // control flag
                MSG_VEHICLE_CONTROL
            }
            Command::TYPE_CONFIGURATION => MSG_PARAMETER_QUERY_ALL,
            Command::TYPE_VIDEO_START => {
                let web_url = ctx.config().get_string(&keys::WEB_URL).context("web.url is not set")?;
                let host = url_host(&web_url).context("web.url has no host")?;
                data.write_byte(java::len(host));
                data.write_string(host);
                data.write_short(ctx.config().protocol_port("jt1078")); // tcp port
                data.write_short(0); // udp port
                data.write_byte(video_channel(command)?);
                data.write_byte(1); // video only
                data.write_byte(0); // main stream
                MSG_VIDEO_REQUEST
            }
            Command::TYPE_VIDEO_STOP => {
                data.write_byte(video_channel(command)?);
                data.write_byte(0); // close audio/video transmission
                data.write_byte(0); // close both audio and video
                data.write_byte(0); // main stream
                MSG_VIDEO_CONTROL
            }
            _ => return Ok(None),
        };
        Ok(Some(format.message(kind, &id, false, &data).into()))
    }

    fn configure(&mut self, setting: &str, value: &Value) -> Result<()> {
        match setting {
            "setProtocolVersion" => self.protocol_version = value.as_i32(),
            _ => bail!("no setting {setting}"),
        }
        Ok(())
    }
}

/// An attribute that the command can't be sent without.
fn required(command: &Command, key: &str) -> Result<String> {
    command.get_string(key).with_context(|| format!("command has no {key}"))
}

fn video_channel(command: &Command) -> Result<i32> {
    if command.has_attribute(Command::KEY_INDEX) { command.get_i32(Command::KEY_INDEX) } else { Ok(1) }
}

fleet_core::protocol_test!("jt808", |pipeline, class, _args| match class {
    "Jt808FrameDecoder" => {
        pipeline.frame(Jt808FrameDecoder);
    }
    "Jt808FrameEncoder" => {
        pipeline.frame_encoder(Jt808FrameEncoder);
    }
    "Jt808ProtocolDecoder" => {
        pipeline.decoder(Jt808Decoder);
    }
    "Jt808ProtocolEncoder" => {
        pipeline.encoder(Jt808Encoder::default());
    }
    other => panic!("{other}"),
});
