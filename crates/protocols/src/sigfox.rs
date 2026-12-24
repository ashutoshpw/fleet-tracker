// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2017 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::http;
use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("sigfox").tcp(|pipeline, _config| {
        pipeline.http(MAX_HTTP_LENGTH).decoder(SigfoxDecoder);
    })
}

struct SigfoxDecoder;

/// Whether a field is there and isn't the text `null`.
fn contains(json: &Json, key: &str) -> bool {
    json.get(key).is_some_and(|value| value.as_str() != Some("null"))
}

fn get_boolean(json: &Json, key: &str) -> bool {
    match json.get(key) {
        Some(Json::String(value)) => value.eq_ignore_ascii_case("true"),
        Some(value) => *value == Json::Bool(true),
        None => false,
    }
}

fn get_int(json: &Json, key: &str) -> Result<i32> {
    match json.get(key) {
        Some(Json::Number(_)) => json.i32(key),
        Some(Json::String(value)) => java::parse_int(value),
        _ => Ok(0),
    }
}

fn get_double(json: &Json, key: &str) -> Result<f64> {
    match json.get(key) {
        Some(Json::Number(_)) => json.f64(key),
        Some(Json::String(value)) => java::parse_double(value),
        _ => Ok(0.0),
    }
}

fn get_date(json: &Json, key: &str) -> Result<Date> {
    Ok(Date::from_seconds(get_int(json, key)? as i64))
}

/// Java `BufferUtil.readSignedMagnitudeInt`.
fn read_signed_magnitude_int(buf: &mut ByteBuf) -> Result<i32> {
    let value = buf.read_unsigned_int()?;
    let result = bits::to_long(value, 31) as i32;
    Ok(if bits::check(value, 31) { -result } else { result })
}

/// Reads the `data` field. False when the message holds nothing to report.
fn decode_data(position: &mut Position, buf: &mut ByteBuf, model: Option<&str>) -> Result<bool> {
    let header = buf.read_unsigned_byte()?;
    if model == Some("Amber") {
        let flags = buf.read_unsigned_byte()?;
        position.set(Position::KEY_MOTION, bits::check(flags, 1));

        position.set(Position::KEY_BATTERY, buf.read_unsigned_byte()? as f64 / 50.0);
        position.set(format!("{}1", Position::PREFIX_TEMP), buf.read_byte()?);

        position.set_valid(true);
        position.set_latitude(buf.read_int()? as f64 / 60000.0)?;
        position.set_longitude(buf.read_int()? as f64 / 60000.0)?;
    } else if header == 0x0f || header == 0x1f {
        position.set_valid(header >> 4 > 0);
        position.set_latitude(read_signed_magnitude_int(buf)? as f64 / 1000000.0)?;
        position.set_longitude(read_signed_magnitude_int(buf)? as f64 / 1000000.0)?;

        position.set(Position::KEY_BATTERY, buf.read_unsigned_byte()?);
    } else if header >> 4 <= 3 && buf.writer_index() == 12 {
        if bits::to(header, 4) != 0 {
            return Ok(false);
        }
        position.set_valid(true);
        position.set_latitude(buf.read_int_le()? as f64 / 10000000.0)?;
        position.set_longitude(buf.read_int_le()? as f64 / 10000000.0)?;
        position.set_course((buf.read_unsigned_byte()? * 2) as f64);
        position.set_speed(units::knots_from_kph(buf.read_unsigned_byte()? as f64));

        position.set(Position::KEY_BATTERY, buf.read_unsigned_byte()? as f64 / 40.0);
    }
    Ok(true)
}

fn decode_payload(position: &mut Position, buf: &mut ByteBuf) -> Result<()> {
    let event = buf.read_unsigned_byte()?;
    position.set(Position::KEY_EVENT, event);
    if event == 0x22 || event == 0x62 {
        position.add_alarm(Position::ALARM_SOS);
    }

    while buf.is_readable() {
        match buf.read_unsigned_byte()? {
            0x01 => {
                position.set_valid(true);
                position.set_latitude(buf.read_medium()? as f64)?;
                position.set_longitude(buf.read_medium()? as f64)?;
            }
            0x02 => {
                position.set_valid(true);
                position.set_latitude(buf.read_float()? as f64)?;
                position.set_longitude(buf.read_float()? as f64)?;
            }
            0x03 => position.set(format!("{}1", Position::PREFIX_TEMP), buf.read_byte()? as f64 * 0.5),
            0x04 => position.set(Position::KEY_BATTERY, buf.read_unsigned_byte()? as f64 / 10.0),
            0x05 => position.set(Position::KEY_BATTERY_LEVEL, buf.read_unsigned_byte()?),
            0x06 => {
                let mac: Vec<String> = buf.read_bytes(6)?.iter().map(|byte| format!("{byte:02x}")).collect();
                let point = WifiAccessPoint::new(mac.join(":"), buf.read_unsigned_byte()?);
                position.set_network(Network::from(point));
            }
            0x07 => buf.skip_bytes(10)?, // wifi extended
            0x08 => buf.skip_bytes(6)?,  // accelerometer
            0x09 => position.set_speed(units::knots_from_kph(buf.read_unsigned_byte()? as f64)),
            _ => {
                buf.read_unsigned_byte()?; // fence number
            }
        }
    }
    Ok(())
}

impl ProtocolDecoder for SigfoxDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let request = message.into_request()?;
        let mut content = request.body_text();
        if !content.starts_with('{') {
            content = http::percent_decode(java::at(&java::split(&content, "="), 0)?, true);
        }
        let json = json::parse(&content)?;

        let device_id = json.string(if json.has("device") { "device" } else { "deviceId" })?;

        let Some(session) = ctx.device_session(&[device_id])? else {
            ctx.send_response(400);
            return Ok(None);
        };
        let mut position = ctx.new_position(&session);

        if contains(&json, "time") {
            position.set_time(get_date(&json, "time")?);
        } else if contains(&json, "positionTime") {
            position.set_time(get_date(&json, "positionTime")?);
        } else {
            position.set_time(Date::now());
        }

        if contains(&json, "lastSeen") {
            position.set_device_time(get_date(&json, "lastSeen")?);
        }

        let has_data = contains(&json, "data");
        if contains(&json, "location")
            || contains(&json, "lat") && contains(&json, "lng") && !has_data
            || contains(&json, "latitude") && contains(&json, "longitude") && !has_data
        {
            let location = if contains(&json, "location") { json.child("location")? } else { &json };

            position.set_valid(true);
            let key = if contains(location, "lat") { "lat" } else { "latitude" };
            position.set_latitude(get_double(location, key)?)?;
            let key = if contains(location, "lng") { "lng" } else { "longitude" };
            position.set_longitude(get_double(location, key)?)?;
        } else if has_data {
            let mut buf = ByteBuf::from(data::parse_hex(json.string("data")?)?);
            let model = ctx.session_model(&session);
            if !decode_data(&mut position, &mut buf, model.as_deref())? {
                return Ok(None);
            }
        } else if contains(&json, "payload") {
            let mut buf = ByteBuf::from(data::parse_hex(json.string("payload")?)?);
            decode_payload(&mut position, &mut buf)?;
        }

        if position.latitude == 0.0 && position.longitude == 0.0 {
            let time = position.device_time;
            ctx.last_location(&mut position, time);
        }

        if contains(&json, "moving") {
            position.set(Position::KEY_MOTION, get_boolean(&json, "moving"));
        }
        if contains(&json, "magStatus") {
            position.set(Position::KEY_BLOCKED, get_boolean(&json, "magStatus"));
        }
        if contains(&json, "temperature") {
            position.set(Position::KEY_DEVICE_TEMP, get_double(&json, "temperature")?);
        }
        if contains(&json, "rssi") {
            position.set(Position::KEY_RSSI, get_double(&json, "rssi")?);
        }
        if contains(&json, "seqNumber") {
            position.set(Position::KEY_INDEX, get_int(&json, "seqNumber")?);
        }

        ctx.send_response(200);
        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("sigfox", |pipeline, class, _args| match class {
    "SigfoxProtocolDecoder" => {
        pipeline.decoder(SigfoxDecoder);
    }
    other => panic!("{other}"),
});
