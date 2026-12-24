// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2013 - 2018 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("aplicom").tcp(|pipeline, _config| {
        pipeline.frame(AplicomFrameDecoder).decoder(AplicomDecoder);
    })
}

struct AplicomFrameDecoder;

impl FrameDecoder for AplicomFrameDecoder {
    fn decode(&mut self, _ctx: &mut Context, buf: &mut ByteBuf) -> Result<Option<ByteBuf>> {
        // Skip alive messages
        while buf.is_readable() && (buf.get_unsigned_byte(buf.reader_index())? as u8).is_ascii_digit() {
            buf.read_byte()?;
        }

        if buf.readable_bytes() < 11 {
            return Ok(None);
        }

        let version = buf.get_unsigned_byte(buf.reader_index() + 1)?;
        let mut offset = 1 + 1 + 3;
        if version & 0x80 != 0 {
            offset += 4;
        }

        let mut length = buf.get_unsigned_short(buf.reader_index() + offset)?;
        offset += 2;
        if version & 0x40 != 0 {
            offset += 3;
        }
        length += offset; // add header

        if buf.readable_bytes() >= length { buf.read_slice(length).map(Some) } else { Ok(None) }
    }
}

const IMEI_BASE_TC65_V20: i64 = 0x1437207000000;
const IMEI_BASE_TC65_V28: i64 = 358244010000000;
const IMEI_BASE_TC65I_V11: i64 = 0x14143B4000000;

const DEFAULT_SELECTOR_D: i32 = 0x0002fc;
const DEFAULT_SELECTOR_E: i32 = 0x007ffc;
const DEFAULT_SELECTOR_F: i32 = 0x0007fd;

const EVENT_DATA: i32 = 119;

fn imei_from_unit_id(unit_id: i64) -> i64 {
    if unit_id == 0 {
        return 0;
    }
    let candidates = [
        IMEI_BASE_TC65I_V11 + unit_id,
        IMEI_BASE_TC65_V28 + ((unit_id + 0xA8180) & 0xFFFFFF),
        IMEI_BASE_TC65_V20 + unit_id,
    ];
    candidates.into_iter().find(|imei| checksum::luhn(imei / 10) == imei % 10).unwrap_or(unit_id)
}

/// Text field with padding removed. Java `trim()` also drops control characters.
fn read_trimmed(buf: &mut ByteBuf, length: i32) -> Result<String> {
    Ok(buf.read_string(length)?.trim_matches(|c: char| c <= ' ').to_owned())
}

struct AplicomDecoder;

impl ProtocolDecoder for AplicomDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;

        let protocol = buf.read_unsigned_byte()? as u8;
        let version = buf.read_unsigned_byte()?;

        let imei = if version & 0x80 != 0 {
            (buf.read_unsigned_int()? << (3 * 8)) | buf.read_unsigned_medium()? as i64
        } else {
            imei_from_unit_id(buf.read_unsigned_medium()? as i64)
        };

        buf.read_unsigned_short()?; // length

        let mut selector = match protocol {
            b'E' => DEFAULT_SELECTOR_E,
            b'F' => DEFAULT_SELECTOR_F,
            _ => DEFAULT_SELECTOR_D,
        };
        if version & 0x40 != 0 {
            selector = buf.read_unsigned_medium()?;
        }

        let Some(session) = ctx.device_session(&[&imei.to_string()])? else { return Ok(None) };
        let mut position = ctx.new_position(&session);

        let event = buf.read_unsigned_byte()?;
        position.set(Position::KEY_EVENT, event);
        position.set("eventInfo", buf.read_unsigned_byte()?);

        match protocol {
            b'D' => decode_d(ctx, &mut position, &mut buf, selector, event)?,
            b'E' => decode_e(ctx, &mut position, &mut buf, selector)?,
            b'H' => decode_h(ctx, &mut position, &mut buf, selector)?,
            b'F' => decode_f(ctx, &mut position, &mut buf, selector)?,
            _ => return Ok(None),
        }

        Ok(Some(vec![position]))
    }
}

fn decode_event_data(position: &mut Position, buf: &mut ByteBuf, event: i32) -> Result<()> {
    match event {
        2 | 40 => {
            buf.read_unsigned_byte()?;
        }
        9 => {
            buf.read_unsigned_medium()?;
        }
        31 | 32 => {
            buf.read_unsigned_short()?;
        }
        38 => buf.skip_bytes(4 * 9)?,
        113 => {
            buf.read_unsigned_int()?;
            buf.read_unsigned_byte()?;
        }
        119 => {
            position.set("eventData", buf.hex_dump_range(buf.reader_index(), buf.readable_bytes().min(1024))?);
        }
        121 | 142 => {
            buf.read_long()?;
        }
        130 => {
            buf.read_unsigned_int()?; // incorrect
        }
        188 => decode_eb(position, buf)?,
        _ => {}
    }
    Ok(())
}

fn decode_can_data(buf: &mut ByteBuf, position: &mut Position) -> Result<()> {
    buf.read_unsigned_medium()?; // packet identifier
    position.set(Position::KEY_VERSION_FW, buf.read_unsigned_byte()?);
    let count = buf.read_unsigned_byte()?;
    buf.read_unsigned_byte()?; // batch count
    buf.read_unsigned_short()?; // selector bit
    buf.read_unsigned_int()?; // timestamp

    buf.skip_bytes(8)?;

    let mut values = Vec::new();
    for _ in 0..count {
        values.push(buf.read_slice(8)?);
    }

    for mut value in values {
        match buf.read_int()? {
            0x20D => {
                position.set(Position::KEY_RPM, value.read_short_le()?);
                position.set("dieselTemperature", value.read_short_le()? as f64 / 10.0);
                position.set("batteryVoltage", value.read_short_le()? as f64 / 100.0);
                position.set("supplyAirTempDep1", value.read_short_le()? as f64 / 10.0);
            }
            0x30D => position.set("activeAlarm", value.hex_dump()),
            0x40C => {
                position.set("airTempDep1", value.read_short_le()? as f64 / 10.0);
                position.set("airTempDep2", value.read_short_le()? as f64 / 10.0);
            }
            0x40D => position.set("coldUnitState", value.hex_dump()),
            0x50C => {
                position.set("defrostTempDep1", value.read_short_le()? as f64 / 10.0);
                position.set("defrostTempDep2", value.read_short_le()? as f64 / 10.0);
            }
            0x50D => {
                position.set("condenserPressure", value.read_short_le()? as f64 / 10.0);
                position.set("suctionPressure", value.read_short_le()? as f64 / 10.0);
            }
            0x58C => {
                value.read_byte()?;
                value.read_short()?; // index
                match value.read_byte()? {
                    0x01 => position.set("setpointZone1", value.read_int_le()? as f64 / 10.0),
                    0x02 => position.set("setpointZone2", value.read_int_le()? as f64 / 10.0),
                    0x05 => position.set("unitType", value.read_int_le()?),
                    0x13 => position.set("dieselHours", value.read_int_le()? / 60 / 60),
                    0x14 => position.set("electricHours", value.read_int_le()? / 60 / 60),
                    0x17 => position.set("serviceIndicator", value.read_int_le()?),
                    0x18 => position.set("softwareVersion", value.read_int_le()? as f64 / 100.0),
                    _ => {}
                }
            }
            identifier => tracing::warn!(identifier, "Aplicom CAN decoding error"),
        }
    }
    Ok(())
}

fn decode_d(ctx: &Context, position: &mut Position, buf: &mut ByteBuf, selector: i32, event: i32) -> Result<()> {
    if selector & 0x0008 != 0 {
        position.set_valid(buf.read_unsigned_byte()? & 0x40 != 0);
    } else {
        ctx.last_location(position, None);
    }

    if selector & 0x0004 != 0 {
        position.set_device_time(Date::from_seconds(buf.read_unsigned_int()?));
    }

    if selector & 0x0008 != 0 {
        position.set_fix_time(Date::from_seconds(buf.read_unsigned_int()?));
        if position.device_time.is_none() {
            position.set_device_time(position.fix_time);
        }
        position.set_latitude(buf.read_int()? as f64 / 1000000.0)?;
        position.set_longitude(buf.read_int()? as f64 / 1000000.0)?;
        position.set(Position::KEY_SATELLITES_VISIBLE, buf.read_unsigned_byte()?);
    }

    if selector & 0x0010 != 0 {
        position.set_speed(units::knots_from_kph(buf.read_unsigned_byte()? as f64));
        position.set("maximumSpeed", buf.read_unsigned_byte()?);
        position.set_course(buf.read_unsigned_byte()? as f64 * 2.0);
    }

    if selector & 0x0040 != 0 {
        position.set(Position::KEY_INPUT, buf.read_unsigned_byte()?);
    }

    if selector & 0x0020 != 0 {
        for i in 1..=4 {
            position.set(format!("{}{i}", Position::PREFIX_ADC), buf.read_unsigned_short()?);
        }
    }

    if selector & 0x8000 != 0 {
        position.set(Position::KEY_POWER, buf.read_unsigned_short()? as f64 / 1000.0);
        position.set(Position::KEY_BATTERY, buf.read_unsigned_short()? as f64 / 1000.0);
    }

    // Pulse rate 1
    if selector & 0x10000 != 0 {
        buf.read_unsigned_short()?;
        buf.read_unsigned_int()?;
    }

    // Pulse rate 2
    if selector & 0x20000 != 0 {
        buf.read_unsigned_short()?;
        buf.read_unsigned_int()?;
    }

    if selector & 0x0080 != 0 {
        position.set("trip1", buf.read_unsigned_int()?);
    }

    if selector & 0x0100 != 0 {
        position.set("trip2", buf.read_unsigned_int()?);
    }

    if selector & 0x0040 != 0 {
        position.set(Position::KEY_OUTPUT, buf.read_unsigned_byte()?);
    }

    if selector & 0x0200 != 0 {
        // Traccar joins the two numbers as text
        let high = (buf.read_unsigned_short()? as i64) << 32;
        position.set(Position::KEY_DRIVER_UNIQUE_ID, format!("{high}{}", buf.read_unsigned_int()?));
    }

    if selector & 0x0400 != 0 {
        buf.read_unsigned_byte()?; // keypad
    }

    if selector & 0x0800 != 0 {
        position.set_altitude(buf.read_short()? as f64);
    }

    if selector & 0x2000 != 0 {
        buf.read_unsigned_short()?; // snapshot counter
    }

    if selector & 0x4000 != 0 {
        buf.skip_bytes(8)?; // state flags
    }

    if selector & 0x80000 != 0 {
        buf.skip_bytes(11)?; // cell info
    }

    if selector & 0x1000 != 0 {
        decode_event_data(position, buf, event)?;
    }

    if ctx.protocol_bool(&keys::PROTOCOL_CAN) && buf.is_readable() && selector & 0x1000 != 0 && event == EVENT_DATA {
        decode_can_data(buf, position)?;
    }
    Ok(())
}

fn decode_e(ctx: &Context, position: &mut Position, buf: &mut ByteBuf, selector: i32) -> Result<()> {
    if selector & 0x0008 != 0 {
        position.set("tachographEvent", buf.read_unsigned_short()?);
    }

    if selector & 0x0004 != 0 {
        ctx.last_location(position, Date::from_seconds(buf.read_unsigned_int()?));
    } else {
        ctx.last_location(position, None);
    }

    if selector & 0x0010 != 0 {
        let mut time = String::new();
        for unit in ["s ", "m ", "h ", "M ", "D ", "Y "] {
            time.push_str(&format!("{}{unit}", buf.read_unsigned_byte()?));
        }
        time.push_str(&format!("{}m ", buf.read_byte()?));
        time.push_str(&format!("{}h", buf.read_byte()?));
        position.set("tachographTime", time);
    }

    position.set("workState", buf.read_unsigned_byte()?);
    position.set("driver1State", buf.read_unsigned_byte()?);
    position.set("driver2State", buf.read_unsigned_byte()?);

    if selector & 0x0020 != 0 {
        position.set("tachographStatus", buf.read_unsigned_byte()?);
    }

    if selector & 0x0040 != 0 {
        position.set(Position::KEY_OBD_SPEED, buf.read_unsigned_short()? as f64 / 256.0);
    }

    if selector & 0x0080 != 0 {
        position.set(Position::KEY_OBD_ODOMETER, buf.read_unsigned_int()? * 5);
    }

    if selector & 0x0100 != 0 {
        position.set(Position::KEY_ODOMETER_TRIP, buf.read_unsigned_int()? * 5);
    }

    if selector & 0x8000 != 0 {
        let factor = buf.read_unsigned_short()? as f64 / 1000.0;
        position.set("kFactor", format!("{} pulses/m", java::double_to_string(factor)));
    }

    if selector & 0x0200 != 0 {
        position.set(Position::KEY_RPM, buf.read_unsigned_short()? as f64 * 0.125);
    }

    if selector & 0x0400 != 0 {
        position.set("extraInfo", buf.read_unsigned_short()?);
    }

    if selector & 0x0800 != 0 {
        position.set(Position::KEY_VIN, read_trimmed(buf, 18)?);
    }

    for (flag, key) in [(0x2000, "card1"), (0x4000, "card2")] {
        if selector & flag != 0 {
            buf.read_unsigned_byte()?; // card type
            buf.read_unsigned_byte()?; // card country code
            position.set(key, read_trimmed(buf, 20)?);
        }
    }

    if selector & 0x10000 != 0 {
        let count = buf.read_unsigned_byte()?;
        for i in 1..=count {
            position.set(format!("driver{i}"), read_trimmed(buf, 22)?);
            position.set(format!("driverTime{i}"), buf.read_unsigned_int()?);
        }
    }
    Ok(())
}

/// Limits between the columns or rows of a histogram, `size` bytes each.
fn read_limits(buf: &mut ByteBuf, count: i32, size: i32) -> Result<String> {
    let mut limits = Vec::new();
    for _ in 1..count {
        match size {
            1 => limits.push(buf.read_byte()?.to_string()),
            2 => limits.push(buf.read_short()?.to_string()),
            _ => {}
        }
    }
    Ok(limits.join(" "))
}

fn decode_h(ctx: &Context, position: &mut Position, buf: &mut ByteBuf, selector: i32) -> Result<()> {
    if selector & 0x0004 != 0 {
        ctx.last_location(position, Date::from_seconds(buf.read_unsigned_int()?));
    } else {
        ctx.last_location(position, None);
    }

    if selector & 0x0040 != 0 {
        buf.read_unsigned_int()?; // reset time
    }

    if selector & 0x2000 != 0 {
        buf.read_unsigned_short()?; // snapshot counter
    }

    let mut index = 1;
    while buf.readable_bytes() > 0 {
        position.set(format!("h{index}Index"), buf.read_unsigned_byte()?);

        buf.read_unsigned_short()?; // length

        let n = buf.read_unsigned_byte()?;
        let m = buf.read_unsigned_byte()?;

        position.set(format!("h{index}XLength"), n);
        position.set(format!("h{index}YLength"), m);

        if selector & 0x0008 != 0 {
            position.set(format!("h{index}XType"), buf.read_unsigned_byte()?);
            position.set(format!("h{index}YType"), buf.read_unsigned_byte()?);
            position.set(format!("h{index}Parameters"), buf.read_unsigned_byte()?);
        }

        let percentage_format = selector & 0x0020 != 0;

        let mut values = Vec::new();
        for _ in 0..n * m {
            values.push(if percentage_format {
                format!("{}%", java::double_to_string(buf.read_unsigned_byte()? as f64 * 0.5))
            } else {
                buf.read_unsigned_short()?.to_string()
            });
        }
        position.set(format!("h{index}Data"), values.join(" "));

        position.set(format!("h{index}Total"), buf.read_unsigned_int()?);

        if selector & 0x0010 != 0 {
            let k = buf.read_unsigned_byte()?;
            position.set(format!("h{index}XLimits"), read_limits(buf, n, k)?);
            position.set(format!("h{index}YLimits"), read_limits(buf, m, k)?);
        }

        index += 1;
    }
    Ok(())
}

fn decode_eb(position: &mut Position, buf: &mut ByteBuf) -> Result<()> {
    if buf.read_byte()? != b'E' as i32 || buf.read_byte()? != b'B' as i32 {
        return Ok(());
    }

    position.set(Position::KEY_VERSION_FW, buf.read_unsigned_byte()?);
    position.set(Position::KEY_EVENT, buf.read_unsigned_short()?);
    position.set("dataValidity", buf.read_unsigned_byte()?);
    position.set("towed", buf.read_unsigned_byte()?);
    buf.read_unsigned_short()?; // length

    while buf.readable_bytes() > 0 {
        buf.read_unsigned_byte()?; // towed position
        let kind = buf.read_unsigned_byte()?;
        let length = buf.read_unsigned_byte()?;
        let end = buf.reader_index() + length;

        match kind {
            0x01 => position.set("brakeFlags", buf.read_hex(length)?),
            0x02 => {
                position.set("wheelSpeed", buf.read_unsigned_short()? as f64 / 256.0);
                position.set("wheelSpeedDifference", buf.read_unsigned_short()? as f64 / 256.0 - 125.0);
                position.set("lateralAcceleration", buf.read_unsigned_byte()? as f64 / 10.0 - 12.5);
                position.set("vehicleSpeed", buf.read_unsigned_short()? as f64 / 256.0);
            }
            0x03 => position.set(Position::KEY_AXLE_WEIGHT, buf.read_unsigned_short()? * 2),
            0x04 => {
                position.set("tirePressure", buf.read_unsigned_byte()? * 10);
                position.set("pneumaticPressure", buf.read_unsigned_byte()? * 5);
            }
            0x05 => {
                position.set("brakeLining", buf.read_unsigned_byte()? as f64 * 0.4);
                position.set("brakeTemperature", buf.read_unsigned_byte()? * 10);
            }
            0x06 => {
                position.set(Position::KEY_ODOMETER, buf.read_unsigned_int()? * 5);
                position.set(Position::KEY_ODOMETER_TRIP, buf.read_unsigned_int()? * 5);
                position.set(Position::KEY_ODOMETER_SERVICE, (buf.read_unsigned_int()? - 2105540607) * 5);
            }
            0x0A => {
                position.set("absStatusCounter", buf.read_unsigned_short()?);
                position.set("atvbStatusCounter", buf.read_unsigned_short()?);
                position.set("vdcActiveCounter", buf.read_unsigned_short()?);
            }
            0x0B => position.set("brakeMinMaxData", buf.read_hex(length)?),
            0x0C => position.set("missingPgn", buf.read_hex(length)?),
            0x0D => {
                buf.read_unsigned_byte()?;
                position.set("towedDetectionStatus", buf.read_unsigned_int()?);
                buf.skip_bytes(17)?; // vin
            }
            _ => {}
        }

        buf.set_reader_index(end)?;
    }
    Ok(())
}

fn decode_f(ctx: &Context, position: &mut Position, buf: &mut ByteBuf, selector: i32) -> Result<()> {
    let mut device_time = None;
    if selector & 0x0004 != 0 {
        device_time = Some(Date::from_seconds(buf.read_unsigned_int()?));
    }

    ctx.last_location(position, device_time);

    buf.read_unsigned_byte()?; // data validity

    if selector & 0x0008 != 0 {
        position.set(Position::KEY_RPM, buf.read_unsigned_short()?);
        position.set("rpmMax", buf.read_unsigned_short()?);
        position.set("rpmMin", buf.read_unsigned_short()?);
    }

    if selector & 0x0010 != 0 {
        position.set(Position::KEY_ENGINE_TEMP, buf.read_short()?);
        position.set("engineTempMax", buf.read_short()?);
        position.set("engineTempMin", buf.read_short()?);
    }

    if selector & 0x0020 != 0 {
        position.set(Position::KEY_HOURS, units::ms_from_hours(buf.read_unsigned_int()?));
        position.set("serviceDistance", buf.read_int()?);
        position.set("driverActivity", buf.read_unsigned_byte()?);
        position.set(Position::KEY_THROTTLE, buf.read_unsigned_byte()?);
        position.set(Position::KEY_FUEL, buf.read_unsigned_byte()?);
    }

    if selector & 0x0040 != 0 {
        position.set(Position::KEY_FUEL_USED, buf.read_unsigned_int()?);
    }

    if selector & 0x0080 != 0 {
        position.set(Position::KEY_ODOMETER, buf.read_unsigned_int()?);
    }

    if selector & 0x0100 != 0 {
        position.set(Position::KEY_OBD_SPEED, buf.read_unsigned_byte()?);
        position.set("speedMax", buf.read_unsigned_byte()?);
        position.set("speedMin", buf.read_unsigned_byte()?);
        position.set("hardBraking", buf.read_unsigned_byte()?);
    }

    if selector & 0x0200 != 0 {
        position.set("tachographSpeed", buf.read_unsigned_byte()?);
        position.set("driver1State", buf.read_unsigned_byte()?);
        position.set("driver2State", buf.read_unsigned_byte()?);
        position.set("tachographStatus", buf.read_unsigned_byte()?);
        position.set("overspeedCount", buf.read_unsigned_byte()?);
    }

    if selector & 0x0800 != 0 {
        position.set(Position::KEY_HOURS, buf.read_unsigned_int()? as f64 / 20.0);
        position.set(Position::KEY_RPM, buf.read_unsigned_short()? as f64 * 0.125);
        position.set(Position::KEY_OBD_SPEED, buf.read_unsigned_short()? as f64 / 256.0);
        position.set(Position::KEY_FUEL_USED, buf.read_unsigned_int()? as f64 * 0.5);
        position.set(Position::KEY_FUEL, buf.read_unsigned_byte()? as f64 * 0.4);
    }

    if selector & 0x1000 != 0 {
        position.set("ambientTemperature", buf.read_unsigned_short()? as f64 * 0.03125 - 273.0);
        buf.read_unsigned_short()?; // fuel rate
        position.set("fuelEconomy", buf.read_unsigned_short()? as f64 / 512.0);
        position.set(Position::KEY_FUEL_CONSUMPTION, buf.read_unsigned_int()? as f64 / 1000.0);
        buf.read_unsigned_byte()?; // pto drive engagement
    }

    if selector & 0x2000 != 0 {
        let length = buf.read_unsigned_byte()?;
        buf.skip_bytes(length)?; // driver identification
    }

    if selector & 0x4000 != 0 {
        position.set("torque", buf.read_unsigned_byte()?);
        position.set("brakePressure1", buf.read_unsigned_byte()? * 8);
        position.set("brakePressure2", buf.read_unsigned_byte()? * 8);
        position.set("grossWeight", buf.read_unsigned_short()? * 10);
        position.set("exhaustFluid", buf.read_unsigned_byte()? as f64 * 0.4);
        buf.read_unsigned_byte()?; // retarder torque mode
        position.set("retarderTorque", buf.read_unsigned_byte()?);
        position.set("retarderSelection", buf.read_unsigned_byte()? as f64 * 0.4);
        buf.skip_bytes(4 * 8)?; // tell tale status blocks 1 to 4
    }

    if selector & 0x8000 != 0 {
        position.set("parkingBrakeStatus", buf.read_unsigned_byte()?);
        position.set("doorStatus", buf.read_unsigned_byte()?);
        buf.skip_bytes(8)?; // status per door
        position.set("alternatorStatus", buf.read_unsigned_byte()?);
        position.set("selectedGear", buf.read_unsigned_byte()?);
        position.set("currentGear", buf.read_unsigned_byte()?);
        buf.skip_bytes(4 * 2)?; // air suspension pressure
    }

    if selector & 0x0400 != 0 {
        let count = buf.read_unsigned_byte()?;
        for i in 0..count {
            position.set(format!("axle{i}"), buf.read_unsigned_short()?);
        }
    }
    Ok(())
}

fleet_core::protocol_test!("aplicom", |pipeline, class, _args| match class {
    "AplicomFrameDecoder" => {
        pipeline.frame(AplicomFrameDecoder);
    }
    "AplicomProtocolDecoder" => {
        pipeline.decoder(AplicomDecoder);
    }
    other => panic!("{other}"),
});
