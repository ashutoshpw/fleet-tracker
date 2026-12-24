// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2025 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("hyn600").tcp(|pipeline, _config| {
        pipeline
            .frame(LengthFieldBasedFrameDecoder::with_adjustment(MAX_FRAME_LENGTH, 5, 2, -7, 0))
            .decoder(Hyn600Decoder);
    })
}

fn decode_alarm(kind: i32, state: i32) -> Option<&'static str> {
    match (kind, state) {
        (3, 1) => Some(Position::ALARM_LOW_BATTERY),
        (7, _) => Some(Position::ALARM_ACCIDENT),
        (14, 1) => Some(Position::ALARM_POWER_CUT),
        (14, 2) => Some(Position::ALARM_POWER_RESTORED),
        (14, 3) => Some(Position::ALARM_LOW_POWER),
        (15, _) => Some(Position::ALARM_TOW),
        (16 | 41, _) => Some(Position::ALARM_OVERSPEED),
        (19, 1) => Some(Position::ALARM_BRAKING),
        (19, 2) => Some(Position::ALARM_ACCELERATION),
        (19, 3) => Some(Position::ALARM_CORNERING),
        (21 | 40, _) if bits::check(state, 0) => Some(Position::ALARM_GEOFENCE_ENTER),
        (21 | 40, _) => Some(Position::ALARM_GEOFENCE_EXIT),
        (32, _) => Some(Position::ALARM_JAMMING),
        (33, _) => Some(Position::ALARM_TAMPERING),
        _ => None,
    }
}

fn read_date(buf: &mut ByteBuf) -> Result<Date> {
    Ok(DateBuilder::new()
        .set_year(buf.read_unsigned_short()?)
        .set_month(buf.read_unsigned_byte()?)
        .set_day(buf.read_unsigned_byte()?)
        .set_hour(buf.read_unsigned_byte()?)
        .set_minute(buf.read_unsigned_byte()?)
        .set_second(buf.read_unsigned_byte()?)
        .get_date())
}

/// Skips satellite counts of GPS, BeiDou, Galileo and GLONASS.
fn skip_satellites(buf: &mut ByteBuf) -> Result<()> {
    let satellite_mask = buf.read_unsigned_byte()?;
    for i in 0..4 {
        if bits::check(satellite_mask, i) {
            buf.read_unsigned_byte()?;
        }
    }
    Ok(())
}

fn decode_location(buf: &mut ByteBuf, location_mask: i32, position: &mut Position) -> Result<()> {
    if bits::check(location_mask, 0) {
        position.set_valid(buf.read_unsigned_byte()? > 0);
    }
    if bits::check(location_mask, 1) {
        position.set(Position::KEY_HDOP, buf.read_unsigned_byte()?);
    }
    if bits::check(location_mask, 2) {
        position.set_speed(units::knots_from_kph(buf.read_unsigned_short()? as f64));
    }
    if bits::check(location_mask, 3) {
        position.set_course(buf.read_unsigned_short()? as f64);
    }
    if bits::check(location_mask, 4) {
        position.set_altitude(buf.read_short()? as f64);
    }
    if bits::check(location_mask, 5) {
        position.set_latitude(buf.read_int()? as f64 / 1000000.0)?;
    }
    if bits::check(location_mask, 6) {
        position.set_longitude(buf.read_int()? as f64 / 1000000.0)?;
    }
    if bits::check(location_mask, 7) {
        position.set_time(read_date(buf)?);
    }
    if bits::check(location_mask, 8) {
        skip_satellites(buf)?;
    }
    Ok(())
}

fn decode_events(buf: &mut ByteBuf, position: &mut Position) -> Result<()> {
    let event_mask = buf.read_unsigned_int()?;
    if bits::check(event_mask, 0) {
        position.set(Position::KEY_POWER, buf.read_unsigned_short()? as f64 / 100.0);
    }
    if bits::check(event_mask, 1) {
        let adc_index = buf.read_unsigned_byte()?;
        let value = buf.read_unsigned_short()? as f64 / 1000.0;
        position.set(format!("{}{adc_index}", Position::PREFIX_ADC), value);
    }
    if bits::check(event_mask, 2) {
        let status = buf.read_unsigned_byte()?;
        position.set(Position::KEY_IGNITION, status >= 0x20);
        position.set(Position::KEY_MOTION, (status & 0xf) >= 0x2);
    }
    if bits::check(event_mask, 3) {
        position.set(Position::KEY_INPUT, buf.read_unsigned_byte()?);
    }
    if bits::check(event_mask, 4) {
        position.set(Position::KEY_OUTPUT, buf.read_unsigned_byte()?);
    }
    if bits::check(event_mask, 5) {
        position.set(Position::KEY_ODOMETER_TRIP, buf.read_unsigned_short()? * 100);
        position.set(Position::KEY_ODOMETER, buf.read_unsigned_int()? * 100);
    }
    if bits::check(event_mask, 6) {
        skip_satellites(buf)?;
    }
    if bits::check(event_mask, 7) {
        buf.read_unsigned_int()?; // all geo status
    }
    if bits::check(event_mask, 8) {
        let length = buf.read_unsigned_byte()?;
        buf.skip_bytes(length)?; // id data
    }
    if bits::check(event_mask, 9) {
        let sensor_count = buf.read_unsigned_byte()?;
        for _ in 0..sensor_count {
            buf.skip_bytes(8)?; // sensor id
            let data_mask = buf.read_unsigned_byte()?;
            if bits::check(data_mask, 0) {
                buf.read_unsigned_short()?; // temperature
            }
            if bits::check(data_mask, 1) {
                buf.read_unsigned_byte()?; // humidity
            }
        }
    }
    if bits::check(event_mask, 10) {
        buf.skip_bytes(3)?; // trip hours
        buf.skip_bytes(5)?; // total hours
    }
    if bits::check(event_mask, 11) {
        buf.skip_bytes(9)?;
    }
    if bits::check(event_mask, 12) {
        buf.skip_bytes(8)?;
    }
    Ok(())
}

fn skip_bluetooth(buf: &mut ByteBuf) -> Result<()> {
    let ble_mask = buf.read_unsigned_int()?;
    if bits::check(ble_mask, 0) {
        buf.read_unsigned_byte()?; // ble relay number
        buf.read_unsigned_byte()?; // ble relay id
        buf.read_unsigned_byte()?; // ble relay alarm type
        let relay_mask = buf.read_unsigned_byte()?;
        if bits::check(relay_mask, 0) {
            buf.skip_bytes(6)?; // ble relay mac
        }
        if bits::check(relay_mask, 1) {
            buf.read_unsigned_short()?; // ble relay rssi
        }
        if bits::check(relay_mask, 2) {
            buf.read_unsigned_byte()?; // reserved
        }
        if bits::check(relay_mask, 3) {
            buf.read_unsigned_byte()?; // ble relay status
        }
        if bits::check(relay_mask, 4) {
            buf.read_unsigned_byte()?; // ble relay error
        }
    }
    if bits::check(ble_mask, 1) {
        buf.read_unsigned_short()?; // ble beacon number
        buf.read_unsigned_byte()?; // ble beacon model
        let beacon_mask = buf.read_unsigned_byte()?;
        if bits::check(beacon_mask, 0) {
            buf.skip_bytes(6)?; // beacon mac
        }
        if bits::check(beacon_mask, 1) {
            buf.read_unsigned_short()?; // beacon rssi
        }
        if bits::check(beacon_mask, 2) {
            buf.read_unsigned_short()?; // beacon battery
        }
    }
    Ok(())
}

fn decode_report(ctx: &mut Context, session: &DeviceSession, buf: &mut ByteBuf) -> Decoded {
    buf.read_unsigned_short()?; // protocol version
    let alarm_type = buf.read_unsigned_byte()?;
    let alarm_state = buf.read_unsigned_byte()?;
    let mask = buf.read_unsigned_int()?;

    if bits::check(mask, 0) {
        buf.read_unsigned_byte()?; // frame count
        buf.read_unsigned_byte()?; // frame id
    }

    if bits::check(mask, 1) {
        buf.read_unsigned_byte()?; // network type
    }

    let mut battery = None;
    let mut battery_level = None;
    if bits::check(mask, 2) {
        battery = Some(buf.read_unsigned_short()? as f64 / 1000.0);
        battery_level = Some(buf.read_unsigned_byte()?);
    }

    let mut positions = Vec::new();

    if bits::check(mask, 3) {
        let location_mask = buf.read_unsigned_short()?;
        let count = buf.read_unsigned_byte()?;
        for _ in 0..count {
            let mut position = ctx.new_position(session);
            decode_location(buf, location_mask, &mut position)?;
            positions.push(position);
        }
    }

    // The rest of the report belongs to the last position.
    let mut position = positions.pop().unwrap_or_else(|| {
        let mut position = ctx.new_position(session);
        ctx.last_location(&mut position, None);
        position
    });
    position.add_alarm(decode_alarm(alarm_type, alarm_state));

    position.set(Position::KEY_BATTERY, battery);
    position.set(Position::KEY_BATTERY_LEVEL, battery_level);

    if bits::check(mask, 4) {
        position.set_network(Network::from(CellTower::with_signal(
            buf.read_unsigned_short()?,
            buf.read_unsigned_short()?,
            buf.read_unsigned_short()?,
            buf.read_unsigned_int()?,
            buf.read_unsigned_byte()?,
        )));
    }

    if bits::check(mask, 7) {
        buf.read_unsigned_byte()?; // upgrade code
        buf.read_unsigned_short()?; // reserved
    }

    if bits::check(mask, 8) {
        decode_events(buf, &mut position)?;
    }

    if bits::check(mask, 16) {
        skip_bluetooth(buf)?;
    }

    position.set_device_time(read_date(buf)?);

    buf.read_unsigned_short()?; // index
    buf.read_unsigned_byte()?; // tail

    positions.push(position);
    Ok(Some(positions))
}

struct Hyn600Decoder;

impl ProtocolDecoder for Hyn600Decoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;

        let header = buf.read_utf8(5)?;
        buf.read_unsigned_short()?; // length

        let imei = format!("{}{}", buf.read_decimal_digits(7)?, buf.read_unsigned_byte()?);
        let Some(session) = ctx.device_session(&[&imei])? else { return Ok(None) };

        buf.read_unsigned_byte()?; // device id

        if header.ends_with("RPT:") { decode_report(ctx, &session, &mut buf) } else { Ok(None) }
    }
}

fleet_core::protocol_test!("hyn600", |pipeline, class, _args| match class {
    "Hyn600ProtocolDecoder" => {
        pipeline.decoder(Hyn600Decoder);
    }
    other => panic!("{other}"),
});
