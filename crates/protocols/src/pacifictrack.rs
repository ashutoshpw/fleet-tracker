// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2019 - 2021 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("pacifictrack").udp(|pipeline, _config| {
        pipeline.decoder(PacificTrackDecoder);
    })
}

struct PacificTrackDecoder;

/// Reads a number in groups of seven bits. The highest bit marks the last group.
fn read_bit_ext(buf: &mut ByteBuf) -> Result<i32> {
    let mut result = 0i32;
    while buf.is_readable() {
        let b = buf.read_unsigned_byte()?;
        result = (result << 7).wrapping_add(bits::to(b, 7));
        if bits::check(b, 7) {
            break;
        }
    }
    Ok(result)
}

impl ProtocolDecoder for PacificTrackDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;

        buf.read_byte()?; // frame start
        read_bit_ext(&mut buf)?; // frame control
        read_bit_ext(&mut buf)?; // frame length

        let mut session = None;
        let mut position = Position::new(ctx.protocol());

        while buf.is_readable() {
            let segment_id = read_bit_ext(&mut buf)?;
            let segment_length = read_bit_ext(&mut buf)?.max(0);
            let segment_end = segment_length.wrapping_add(buf.reader_index());

            match segment_id {
                0x01 => position.set(Position::KEY_EVENT, read_bit_ext(&mut buf)?),
                0x10 => decode_location(&mut position, &mut buf)?,
                0x20 => {
                    let voltage = buf.read_unsigned_medium()?;
                    position.set(Position::KEY_BATTERY, bits::between(voltage, 0, 12) as f64 / 100.0);
                    position.set(Position::KEY_POWER, bits::between(voltage, 12, 24) as f64 / 100.0);
                }
                0x92 => {
                    while buf.reader_index() < segment_end {
                        decode_vehicle_field(&mut position, &mut buf)?;
                    }
                }
                0x100 => {
                    let id = data::print_hex(&buf.read_bytes(8)?);
                    session = ctx.device_session(&[java::substring(&id, 0, 15)?])?;
                }
                _ => buf.set_reader_index(segment_end)?,
            }
        }

        if session.is_none() {
            session = ctx.existing_session()?;
        }

        let Some(session) = session else { return Ok(None) };
        position.set_device_id(session.device_id);
        if position.fix_time.is_none() {
            ctx.last_location(&mut position, None);
        }
        Ok(Some(vec![position]))
    }
}

fn decode_location(position: &mut Position, buf: &mut ByteBuf) -> Result<()> {
    position.set_valid(bits::check(buf.read_unsigned_byte()?, 4));
    let date = buf.read_unsigned_byte()?;
    let date = DateBuilder::new()
        .set_date(2020 + bits::from(date, 4), bits::to(date, 4), buf.read_unsigned_byte()?)
        .set_time(buf.read_unsigned_byte()?, buf.read_unsigned_byte()?, buf.read_unsigned_byte()?);
    position.set_time(date.get_date());
    position.set_latitude(buf.read_unsigned_int()? as f64 / 1000000.0 - 90.0)?;
    position.set_longitude(buf.read_unsigned_int()? as f64 / 1000000.0 - 180.0)?;
    let speed_and_course = buf.read_unsigned_medium()?;
    position.set_course(bits::from(speed_and_course, 12) as f64);
    position.set_speed(units::knots_from_kph(bits::to(speed_and_course, 12) as f64 / 10.0));
    position.set(Position::KEY_INDEX, buf.read_unsigned_short()?);
    Ok(())
}

/// One field of the vehicle bus segment. The top three bits give the size of its value.
fn decode_vehicle_field(position: &mut Position, buf: &mut ByteBuf) -> Result<()> {
    let field = buf.read_unsigned_byte()?;
    let id = bits::to(field, 5);
    match bits::from(field, 5) {
        0b000..=0b011 => match bits::between(field, 2, 5) {
            0b000 => position.set("bus", bits::to(field, 2)),
            0b001 => position.set("currentGear", bits::to(field, 2)),
            _ => {}
        },
        0b100 => {
            let value = buf.read_unsigned_byte()?;
            match id {
                0b00000 => position.set(Position::KEY_OBD_SPEED, value),
                0b00001 => position.set(Position::KEY_RPM, value * 32),
                0b00011 => position.set("oilPressure", value * 4),
                0b00100 => position.set("oilLevel", value as f64 * 0.4),
                0b00101 => position.set("oilTemp", value - 40),
                0b00110 => position.set("coolantLevel", value as f64 * 0.4),
                0b00111 => position.set(Position::KEY_COOLANT_TEMP, value - 40),
                0b01000 => position.set(Position::KEY_FUEL, value as f64 * 0.4),
                0b01001 => position.set("defLevel", value as f64 * 0.4),
                0b01010 => position.set(Position::KEY_ENGINE_LOAD, value),
                0b01011 => position.set("barometer", value as f64 * 0.5),
                0b01100 => position.set("intakeManifoldTemp", value - 40),
                0b01101 => position.set("fuelTankTemp", value - 40),
                0b01110 => position.set("intercoolerTemp", value - 40),
                0b01111 => position.set("turboOilTemp", value - 40),
                0b10000 => position.set("transOilTemp", value - 40),
                _ => {}
            }
        }
        0b101 => {
            let value = buf.read_unsigned_short()? as f64;
            match id {
                0b00010 => position.set(Position::KEY_FUEL_CONSUMPTION, value / 512.0),
                0b00011 => position.set(format!("{}1", Position::PREFIX_TEMP), value * 0.03125 - 273.0),
                _ => {}
            }
        }
        0b110 => {
            let value = buf.read_unsigned_int()?;
            match id {
                0b00000 => position.set(Position::KEY_ODOMETER, value * 100),
                0b00001 => position.set(Position::KEY_HOURS, value * 180),
                0b00010 => position.set("idleHours", value * 180),
                0b00100 => position.set(Position::KEY_FUEL_USED, value as f64 * 0.5),
                0b00101 => position.set("fuelUsedIdle", value as f64 * 0.5),
                _ => {}
            }
        }
        _ => {
            let length = buf.read_unsigned_byte()?;
            buf.skip_bytes(length)?;
        }
    }
    Ok(())
}

fleet_core::protocol_test!("pacifictrack", |pipeline, class, _args| match class {
    "PacificTrackProtocolDecoder" => {
        pipeline.decoder(PacificTrackDecoder);
    }
    other => panic!("{other}"),
});
