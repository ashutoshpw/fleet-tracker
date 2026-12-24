// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("radshid").tcp(|pipeline, _config| {
        pipeline
            .frame(LengthFieldBasedFrameDecoder::new(MAX_FRAME_LENGTH_LARGE, 0, 4).little_endian())
            .decoder(RadshidDecoder);
    })
}

fn send_response(ctx: &mut Context, packet_tag: i32, length: i32) {
    let mut response = ByteBuf::new();
    response.write_int_le(0x07).write_byte(0x82).write_byte(packet_tag).write_int(length).write_byte(0x01);
    ctx.write(response);
}

fn decode_alarm(event: i32, firmware: i32) -> Option<&'static str> {
    match event {
        0xD7 | 0xF9 => Some(Position::ALARM_JAMMING),
        0xE2 => Some(Position::ALARM_POWER_CUT),
        0xE3 => Some(Position::ALARM_POWER_RESTORED),
        0xE4 | 0xF2 => Some(Position::ALARM_GPS_ANTENNA_CUT),
        0xE5 => Some(Position::ALARM_VIBRATION),
        0xE7 => Some(Position::ALARM_FATIGUE_DRIVING),
        0xEB if firmware >= 81 => Some(Position::ALARM_SOS),
        0xEE | 0xEF => Some(Position::ALARM_OVERSPEED),
        0xF0 => Some(Position::ALARM_LOW_BATTERY),
        0xF1 if firmware < 81 => Some(Position::ALARM_GPS_ANTENNA_CUT),
        0xF7 if firmware < 81 => Some(Position::ALARM_FATIGUE_DRIVING),
        _ => None,
    }
}

struct RadshidDecoder;

impl ProtocolDecoder for RadshidDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;
        let payload_length = buf.read_unsigned_int_le()? as i32;

        let packet_tag = buf.read_unsigned_byte()?;
        let serial_number = buf.read_unsigned_int()?;
        let event_count = buf.read_unsigned_byte()?;

        let Some(session) = ctx.device_session(&[&serial_number.to_string()])? else { return Ok(None) };

        send_response(ctx, packet_tag, payload_length);

        let mut positions = Vec::new();
        for _ in 0..event_count {
            let mut position = ctx.new_position(&session);
            decode_event(&mut position, &mut buf)?;
            positions.push(position);
        }

        Ok((!positions.is_empty()).then_some(positions))
    }
}

fn decode_event(position: &mut Position, buf: &mut ByteBuf) -> Result<()> {
    buf.read_unsigned_byte()?; // event version

    let event_code = buf.read_unsigned_byte()?;
    position.set(Position::KEY_EVENT, event_code);

    let driver_id = buf.read_unsigned_int()? << 8 | buf.read_unsigned_byte()? as i64;
    if driver_id != 0 {
        position.set(Position::KEY_DRIVER_UNIQUE_ID, driver_id.to_string());
    }

    position.set(Position::KEY_HOURS, buf.read_unsigned_short()? as i64 * 60_000);
    position.set_time(Date::from_seconds(buf.read_unsigned_int()?));
    position.set_speed(units::knots_from_kph(buf.read_unsigned_byte()? as f64));
    position.set(Position::KEY_OBD_SPEED, buf.read_unsigned_byte()?);
    buf.read_unsigned_byte()?; // max gps speed
    buf.read_unsigned_byte()?; // max sensor speed
    position.set(Position::KEY_RPM, buf.read_unsigned_short()?);
    let distance = buf.read_unsigned_int()?;
    if bits::check(distance, 31) {
        position.set(Position::KEY_DISTANCE, bits::to_long(distance, 31));
    } else {
        position.set(Position::KEY_ODOMETER, distance);
    }
    buf.read_unsigned_int()?; // sensor odometer

    let io_status = buf.read_unsigned_byte()?;
    position.set(Position::KEY_CHARGE, bits::check(io_status, 7));
    position.set(Position::KEY_IGNITION, bits::check(io_status, 6));
    position.set(Position::KEY_INPUT, bits::to(io_status, 4));

    position.set_valid(buf.read_unsigned_byte()? != 0x01);
    position.set_latitude(buf.read_int()? as f64 / 10000000.0)?;
    position.set_longitude(buf.read_int()? as f64 / 10000000.0)?;
    position.set_altitude(buf.read_short()? as f64);
    position.set_course(buf.read_unsigned_short()? as f64);
    position.set(Position::KEY_SATELLITES, buf.read_unsigned_byte()?);
    position.set(Position::KEY_PDOP, buf.read_unsigned_byte()? as f64 / 10.0);

    let extra_length = buf.read_unsigned_byte()?;
    let extra_end = buf.reader_index() + extra_length;
    let extra_version = if extra_length > 0 { buf.read_unsigned_byte()? } else { 0 };
    let extra_supported = matches!((extra_version, extra_length), (7, 36 | 37) | (8, 37) | (10, 45) | (11 | 13, 73));
    let version = if extra_supported { decode_extra(position, buf, extra_length)? } else { 0 };
    buf.set_reader_index(extra_end)?;

    position.add_alarm(decode_alarm(event_code, version));
    Ok(())
}

/// Returns the firmware version.
fn decode_extra(position: &mut Position, buf: &mut ByteBuf, extra_length: i32) -> Result<i32> {
    let version = buf.read_unsigned_short_le()?;
    position.set(Position::KEY_VERSION_FW, version);
    buf.read_unsigned_int_le()?; // point counter
    buf.read_unsigned_int_le()?; // system live time
    buf.read_unsigned_short_le()?; // reset number
    buf.read_unsigned_short_le()?; // flash stored points
    buf.read_unsigned_short_le()?; // sim charge
    buf.read_unsigned_short_le()?; // pause time
    buf.read_unsigned_short_le()?; // off time
    position.set(Position::KEY_RSSI, buf.read_unsigned_byte()?);
    if bits::check(buf.read_unsigned_byte()?, 6) {
        position.set(Position::KEY_ARCHIVE, true);
    }
    position.set(Position::KEY_POWER, buf.read_unsigned_byte()? as f64 / 10.0);
    position.set(Position::KEY_BATTERY_LEVEL, buf.read_unsigned_byte()?);
    buf.read_unsigned_byte()?; // saved pictures
    buf.read_unsigned_byte()?; // reset source
    let temperature = buf.read_float_le()?;
    if temperature != -57.0 && temperature != -60.0 {
        position.set(format!("{}1", Position::PREFIX_TEMP), temperature);
    }
    let humidity = buf.read_float_le()?;
    if humidity >= 0.0 {
        position.set(Position::KEY_HUMIDITY, humidity);
    }
    if extra_length == 73 {
        buf.skip_bytes(10)?; // reserved, last known flag, iccid
        let mcc = buf.read_int_le()?;
        let mut cell_tower = CellTower::new(mcc, buf.read_int_le()?, buf.read_int_le()?, buf.read_unsigned_int_le()?);
        buf.skip_bytes(8)?; // bcch, bsic
        cell_tower.set_signal_strength(buf.read_int_le()?);
        if mcc > 0 {
            position.set_network(Network::from(cell_tower));
        }
    }
    Ok(version)
}

fleet_core::protocol_test!("radshid", |pipeline, class, _args| match class {
    "RadshidProtocolDecoder" => {
        pipeline.decoder(RadshidDecoder);
    }
    other => panic!("{other}"),
});
