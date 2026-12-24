// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2024 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("fleetguide").udp(|pipeline, _config| {
        pipeline.decoder(FleetGuideDecoder);
    })
}

const MSG_EMPTY: i32 = 0;
const MSG_SYNC_REQ: i32 = 1;
const MSG_SYNC_ACK: i32 = 2;
const MSG_DATA_N_ACK: i32 = 4;
const MSG_REP_N_ACK: i32 = 6;

struct FleetGuideDecoder;

impl ProtocolDecoder for FleetGuideDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;

        buf.read_unsigned_byte()?; // signature
        let options = buf.read_unsigned_short_le()?;
        let length = bits::to(options, 11);

        let device_id = if bits::check(options, 11) { Some(buf.read_unsigned_int_le()?) } else { None };
        let session = match device_id {
            Some(id) => ctx.device_session(&[&id.to_string()])?,
            None => ctx.existing_session()?,
        };
        let Some(session) = session else { return Ok(None) };

        let (kind, index) = if bits::check(options, 12) {
            let value = buf.read_unsigned_byte()?;
            (bits::to(value, 4), Some(bits::from(value, 4)))
        } else {
            (MSG_EMPTY, None)
        };

        if kind != MSG_DATA_N_ACK && kind != MSG_REP_N_ACK {
            send_response(ctx, device_id, (kind == MSG_SYNC_REQ).then_some(MSG_SYNC_ACK), index);
        }

        if bits::check(options, 13) {
            buf.read_unsigned_short_le()?; // acknowledgement
        }

        let mut data = buf.read_slice(length)?;
        if bits::check(options, 14) {
            data = decompress(data)?;
        }

        let mut positions = Vec::new();
        let mut position = ctx.new_position(&session);

        while data.is_readable() {
            let record_header = data.read_unsigned_short_le()?;
            let record_length = bits::to(record_header, 10);
            let record_type = bits::from(record_header, 10);
            let record_end = data.reader_index() + record_length;

            if record_type == 0 && position.device_time.is_some() {
                let finished = std::mem::replace(&mut position, ctx.new_position(&session));
                process_position(ctx, &mut positions, finished);
            }

            decode_record(&mut position, &mut data, record_type, record_length)?;

            data.set_reader_index(record_end)?;
        }

        process_position(ctx, &mut positions, position);

        Ok((!positions.is_empty()).then_some(positions))
    }
}

fn decode_record(position: &mut Position, data: &mut ByteBuf, kind: i32, length: i32) -> Result<()> {
    match kind {
        0 => position.set_time(Date::from_seconds(data.read_unsigned_int_le()? + 1262304000)), // since 2010-01-01
        1 => {
            position.set_latitude(data.read_unsigned_int_le()? as f64 * 90.0 / 0xFFFF_FFFFu32 as f64)?;
            position.set_longitude(data.read_unsigned_int_le()? as f64 * 180.0 / 0xFFFF_FFFFu32 as f64)?;
            let speed = data.read_unsigned_short_le()?;
            position.set_speed(units::knots_from_kph(bits::to(speed, 14) as f64 / 10.0));
            if bits::check(speed, 14) {
                position.set_latitude(-position.latitude)?;
            }
            if bits::check(speed, 15) {
                position.set_longitude(-position.longitude)?;
            }
            let course = data.read_unsigned_short_le()?;
            // Traccar stores the course as the speed, which replaces the value above.
            position.set_speed(bits::to(course, 9) as f64);
            let motion = bits::between(course, 9, 11);
            if motion > 0 {
                position.set(Position::KEY_MOTION, motion == 1);
            }
            position.set(Position::KEY_SATELLITES, bits::from(course, 11));
            let altitude = data.read_unsigned_short_le()?;
            position.set_altitude(bits::to(altitude, 14) as f64);
            if bits::check(altitude, 14) {
                position.set_altitude(-position.altitude);
            }
        }
        3 => {
            let power_low = data.read_unsigned_byte()?;
            let power_flags = data.read_unsigned_byte()?;
            let battery_high = data.read_unsigned_byte()?;
            position.set(Position::KEY_POWER, (power_low + (bits::to(power_flags, 5) << 8)) as f64 / 100.0);
            position.set(Position::KEY_IGNITION, bits::check(power_flags, 5));
            position.set(Position::KEY_BATTERY, (bits::from(power_flags, 6) + (battery_high << 2)) as f64 / 100.0);
            if length >= 4 {
                let extra_flags = data.read_unsigned_byte()?;
                if bits::check(extra_flags, 0) {
                    position.add_alarm(Position::ALARM_LOW_POWER);
                }
                if bits::check(extra_flags, 1) {
                    position.add_alarm(Position::ALARM_LOW_BATTERY);
                }
            }
        }
        6 => position.set(Position::KEY_INPUT, data.read_unsigned_byte()?),
        7 => position.set(Position::KEY_OUTPUT, data.read_unsigned_byte()?),
        8 => {
            let mask = data.read_unsigned_byte()?;
            for i in (0..8).filter(|&i| bits::check(mask, i)) {
                position.set(format!("{}{}", Position::PREFIX_ADC, i + 1), data.read_unsigned_short_le()?);
            }
        }
        11 => {
            let mask = data.read_unsigned_byte()?;
            for i in (1..8).filter(|&i| bits::check(mask, i)) {
                position.set(format!("fuel{i}"), data.read_unsigned_short_le()?);
            }
        }
        12 => {
            let mask = data.read_unsigned_byte()?;
            for i in (1..8).filter(|&i| bits::check(mask, i)) {
                position.set(format!("fuelTemp{i}"), data.read_byte()?);
            }
        }
        13 => {
            let mask = data.read_unsigned_byte()?;
            for i in (0..8).filter(|&i| bits::check(mask, i)) {
                position.set(format!("{}{}", Position::PREFIX_TEMP, i + 1), data.read_short_le()? as f64 / 100.0);
            }
        }
        18 => {
            let key = format!("sensor{}", data.read_unsigned_byte()?);
            match length - 1 {
                1 => position.set(key, data.read_unsigned_byte()?),
                2 => position.set(key, data.read_unsigned_short_le()?),
                4 => position.set(key, data.read_unsigned_int_le()?),
                _ => {}
            }
        }
        _ => {}
    }
    Ok(())
}

fn process_position(ctx: &Context, positions: &mut Vec<Position>, mut position: Position) {
    if position.attributes.is_empty() {
        return;
    }
    if position.fix_time.is_none() {
        position.set_time(Date::now());
    }
    if !position.has_attribute(Position::KEY_SATELLITES) {
        ctx.last_location(&mut position, None);
    }
    positions.push(position);
}

fn send_response(ctx: &mut Context, device_id: Option<i64>, kind: Option<i32>, index: Option<i32>) {
    let mut options = 0;
    if device_id.is_some() {
        options |= 1 << 11;
    }
    if kind.is_some() {
        options |= 1 << 12;
    }
    if index.is_some() {
        options |= 1 << 13;
    }

    let mut content = ByteBuf::new();
    content.write_short_le(options);
    if let Some(device_id) = device_id {
        content.write_int_le(device_id as i32);
    }
    if let Some(kind) = kind {
        content.write_byte(kind);
    }
    if let Some(index) = index {
        content.write_short_le((1 << (index + 1)) - 1);
    }

    let mut response = ByteBuf::new();
    response
        .write_byte(0x53) // signature
        .write_buf(&content)
        .write_short_le(checksum::crc16(checksum::CRC16_CCITT_FALSE, content.as_slice()));
    ctx.write(response);
}

fn read_var_size(buf: &mut ByteBuf) -> Result<i32> {
    let mut value = 0;
    loop {
        let b = buf.read_unsigned_byte()?;
        value = (value << 7) | (b & 0x7f);
        if b & 0x80 == 0 {
            return Ok(value);
        }
    }
}

/// Unpacks data where a marker byte refers back to earlier output.
fn decompress(mut data: ByteBuf) -> Result<ByteBuf> {
    let mut out = ByteBuf::new();
    if !data.is_readable() {
        return Ok(out);
    }

    let marker = data.read_unsigned_byte()?;

    loop {
        if out.writer_index() >= MAX_FRAME_LENGTH_LARGE {
            bail!("decompressed data exceeds {MAX_FRAME_LENGTH_LARGE} bytes");
        }
        let symbol = data.read_unsigned_byte()?;
        if symbol != marker {
            out.write_byte(symbol);
        } else if data.get_unsigned_byte(data.reader_index())? == 0 {
            out.write_byte(marker);
            data.skip_bytes(1)?;
        } else {
            let length = read_var_size(&mut data)?;
            let offset = read_var_size(&mut data)?;
            if length > MAX_FRAME_LENGTH_LARGE - out.writer_index() {
                bail!("decompressed data exceeds {MAX_FRAME_LENGTH_LARGE} bytes");
            }
            for _ in 0..length {
                out.write_byte(out.get_unsigned_byte(out.writer_index().wrapping_sub(offset))?);
            }
        }
        if !data.is_readable() {
            return Ok(out);
        }
    }
}

fleet_core::protocol_test!("fleetguide", |pipeline, class, _args| match class {
    "FleetGuideProtocolDecoder" => {
        pipeline.decoder(FleetGuideDecoder);
    }
    other => panic!("{other}"),
});
