// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2017 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("flespi").tcp(|pipeline, _config| {
        pipeline.http(MAX_HTTP_LENGTH_LARGE).decoder(FlespiDecoder);
    })
}

struct FlespiDecoder;

impl ProtocolDecoder for FlespiDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let root = json::parse(&message.into_request()?.body_text())?;

        let mut positions = Vec::new();
        for message in root.as_array().context("expected a list of messages")? {
            let message = message.as_object().context("message is not an object")?;
            let Some(identifier) = message.get("ident") else { continue };
            let Some(session) = ctx.device_session(&[text(identifier)?])? else { continue };
            let mut position = ctx.new_position(&session);
            position.set_valid(true);
            for (key, value) in message {
                let (name, index) = match key.contains('#') {
                    true => {
                        let parts = java::split(key, "#");
                        (java::at(&parts, 0)?, java::parse_int(java::at(&parts, 1)?)?)
                    }
                    false => (key.as_str(), -1),
                };
                if !decode_param(&mut position, name, index, value)? {
                    decode_unknown_param(&mut position, key, value);
                }
            }
            if position.latitude == 0.0 && position.longitude == 0.0 {
                let time = position.device_time;
                ctx.last_location(&mut position, time);
            }
            positions.push(position);
        }

        ctx.send_response(200);
        Ok(Some(positions))
    }
}

fn text(value: &Json) -> Result<&str> {
    value.as_str().context("value is not text")
}

fn double(value: &Json) -> Result<f64> {
    value.as_f64().context("value is not a number")
}

fn long(value: &Json) -> Result<i64> {
    let number = value.as_number().context("value is not a number")?;
    let whole = number.as_i64().or_else(|| number.as_u64().map(|value| value as i64));
    Ok(whole.unwrap_or_else(|| number.as_f64().unwrap_or_default() as i64))
}

fn int(value: &Json) -> Result<i32> {
    long(value).map(|value| value as i32)
}

/// Stores a known parameter. Returns `false` for any other.
fn decode_param(position: &mut Position, name: &str, index: i32, value: &Json) -> Result<bool> {
    let active = *value == Json::Bool(true);
    let alarm = match name {
        "alarm.event.trigger" => Position::ALARM_GENERAL,
        "towing.event.trigger" | "towing.alarm.status" => Position::ALARM_TOW,
        "geofence.event.enter" => Position::ALARM_GEOFENCE_ENTER,
        "geofence.event.exit" => Position::ALARM_GEOFENCE_EXIT,
        "shock.event.trigger" => Position::ALARM_VIBRATION,
        "overspeeding.event.trigger" => Position::ALARM_OVERSPEED,
        "harsh.acceleration.event.trigger" => Position::ALARM_ACCELERATION,
        "harsh.braking.event.trigger" => Position::ALARM_BRAKING,
        "harsh.cornering.event.trigger" => Position::ALARM_CORNERING,
        "gnss.antenna.cut.status" => Position::ALARM_GPS_ANTENNA_CUT,
        "gsm.jamming.event.trigger" => Position::ALARM_JAMMING,
        "hood.open.status" => Position::ALARM_BONNET,
        _ => return decode_value(position, name, index, value, active),
    };
    if active {
        position.add_alarm(alarm);
    }
    Ok(true)
}

fn decode_value(position: &mut Position, name: &str, index: i32, value: &Json, active: bool) -> Result<bool> {
    match name {
        "timestamp" => position.set_time(Date::from_seconds(long(value)?)),
        "position.latitude" => position.set_latitude(double(value)?)?,
        "position.longitude" => position.set_longitude(double(value)?)?,
        "position.speed" => position.set_speed(units::knots_from_kph(double(value)?)),
        "position.direction" => position.set_course(double(value)?),
        "position.altitude" => position.set_altitude(double(value)?),
        "position.satellites" => position.set(Position::KEY_SATELLITES, int(value)?),
        "position.valid" => position.set_valid(active),
        "position.hdop" => position.set(Position::KEY_HDOP, double(value)?),
        "position.pdop" => position.set(Position::KEY_PDOP, double(value)?),
        "din" => position.set(Position::KEY_INPUT, int(value)?),
        "dout" => position.set(Position::KEY_OUTPUT, int(value)?),
        "report.reason" => position.set(Position::KEY_EVENT, int(value)?),
        "gps.vehicle.mileage" => position.set(Position::KEY_ODOMETER, double(value)?),
        "external.powersource.voltage" => position.set(Position::KEY_POWER, double(value)?),
        "battery.voltage" => position.set(Position::KEY_BATTERY, double(value)?),
        "battery.level" => position.set(Position::KEY_BATTERY_LEVEL, int(value)?),
        "fuel.level" | "can.fuel.level" => position.set(Position::KEY_FUEL, double(value)?),
        "engine.rpm" | "can.engine.rpm" => position.set(Position::KEY_RPM, double(value)?),
        "can.engine.temperature" => {
            position.set(format!("{}{}", Position::PREFIX_TEMP, index.max(0)), double(value)?);
        }
        "engine.ignition.status" => position.set(Position::KEY_IGNITION, active),
        "movement.status" => position.set(Position::KEY_MOTION, active),
        "device.temperature" => position.set(Position::KEY_DEVICE_TEMP, double(value)?),
        "ibutton.code" => position.set(Position::KEY_DRIVER_UNIQUE_ID, text(value)?),
        "vehicle.vin" => position.set(Position::KEY_VIN, text(value)?),
        "external.powersource.status" => position.set(Position::KEY_CHARGE, active.then_some(true)),
        "custom.wln_accel_max" => position.set("maxAcceleration", double(value)?),
        "custom.wln_brk_max" => position.set("maxBraking", double(value)?),
        "custom.wln_crn_max" => position.set("maxCornering", double(value)?),
        _ => return Ok(false),
    }
    Ok(true)
}

fn decode_unknown_param(position: &mut Position, name: &str, value: &Json) {
    match value {
        Json::Number(number) if number.is_f64() => position.set(name, number.as_f64()),
        Json::Number(_) => position.set(name, long(value).ok()),
        Json::String(text) => position.set(name, text),
        Json::Bool(flag) => position.set(name, *flag),
        _ => {}
    }
}

fleet_core::protocol_test!("flespi", |pipeline, class, _args| match class {
    "FlespiProtocolDecoder" => {
        pipeline.decoder(FlespiDecoder);
    }
    other => panic!("{other}"),
});
