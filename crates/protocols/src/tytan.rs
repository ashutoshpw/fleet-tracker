// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2015 - 2018 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("tytan").udp(|pipeline, _config| {
        pipeline.decoder(TytanDecoder);
    })
}

struct TytanDecoder;

impl ProtocolDecoder for TytanDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;

        buf.read_unsigned_byte()?; // protocol
        buf.read_unsigned_short()?; // length
        let index = buf.read_unsigned_byte()? >> 3;

        ctx.write(ByteBuf::from(format!("^{index}").as_str()));

        let id = buf.read_unsigned_int()?.to_string();
        let Some(session) = ctx.device_session(&[&id])? else { return Ok(None) };

        let mut positions = Vec::new();

        while buf.readable_bytes() > 2 {
            let mut position = ctx.new_position(&session);

            let end = buf.reader_index() + buf.read_unsigned_byte()?;

            position.set_time(Date::from_seconds(buf.read_unsigned_int()?));

            let flags = buf.read_unsigned_byte()?;
            position.set(Position::KEY_SATELLITES, bits::from(flags, 2));
            position.set_valid(bits::to(flags, 2) > 0);

            position.set_latitude(buf.read_unsigned_medium()? as f64 * -180.0 / 16777216.0 + 90.0)?;
            position.set_longitude(buf.read_unsigned_medium()? as f64 * 360.0 / 16777216.0 - 180.0)?;

            let status = buf.read_unsigned_byte()?;
            position.set(Position::KEY_IGNITION, bits::check(status, 0));
            position.set(Position::KEY_RSSI, bits::between(status, 2, 5));
            position.set_course(((bits::from(status, 5) * 45 + 180) % 360) as f64);

            let speed = buf.read_unsigned_byte()?;
            if speed < 250 {
                position.set_speed(units::knots_from_kph(speed as f64));
            }

            decode_extra_data(&mut position, &mut buf, end)?;

            positions.push(position);
        }

        Ok(Some(positions))
    }
}

fn decode_extra_data(position: &mut Position, buf: &mut ByteBuf, end: i32) -> Result<()> {
    while buf.reader_index() < end {
        let kind = buf.read_unsigned_byte()?;
        let mut length = buf.read_unsigned_byte()?;
        if length == 255 {
            length += buf.read_unsigned_byte()?;
        }

        match kind {
            2 => position.set(Position::KEY_ODOMETER_TRIP, buf.read_unsigned_medium()?),
            5 => position.set(Position::KEY_INPUT, buf.read_unsigned_byte()?),
            6 => {
                let n = buf.read_unsigned_byte()? >> 4;
                let key = if n < 2 { format!("{}{n}", Position::PREFIX_ADC) } else { format!("di{}", n - 2) };
                position.set(key, buf.read_float()?);
            }
            7 => {
                let alarm = buf.read_unsigned_byte()?;
                buf.read_unsigned_byte()?;
                if bits::check(alarm, 5) {
                    position.add_alarm(Position::ALARM_GENERAL);
                }
            }
            8 => position.set("antihijack", buf.read_unsigned_byte()?),
            9 => position.set("unauthorized", buf.read_hex(8)?),
            10 => position.set("authorized", buf.read_hex(8)?),
            24 => {
                for _ in 0..length / 2 {
                    let key = format!("{}{}", Position::PREFIX_TEMP, buf.read_unsigned_byte()?);
                    position.set(key, buf.read_byte()?);
                }
            }
            28 => {
                position.set(Position::KEY_AXLE_WEIGHT, buf.read_unsigned_short()?);
                buf.read_unsigned_byte()?;
            }
            90 => position.set(Position::KEY_POWER, buf.read_float()?),
            101 => position.set(Position::KEY_OBD_SPEED, buf.read_unsigned_byte()?),
            102 => position.set(Position::KEY_RPM, buf.read_unsigned_byte()? * 50),
            107 => {
                let fuel = buf.read_unsigned_short()?;
                let value = (fuel & 0x3fff) as f64;
                match fuel >> 14 {
                    1 => position.set("fuelValue", java::double_to_string(value * 0.4) + "%"),
                    2 => position.set("fuelValue", java::double_to_string(value * 0.5) + " l"),
                    3 => position.set("fuelValue", java::double_to_string(value * -0.5) + " l"),
                    _ => {}
                }
            }
            108 => position.set(Position::KEY_OBD_ODOMETER, buf.read_unsigned_int()? * 5),
            150 => position.set(Position::KEY_DOOR, buf.read_unsigned_byte()?),
            _ => buf.skip_bytes(length)?,
        }
    }
    Ok(())
}

fleet_core::protocol_test!("tytan", |pipeline, class, _args| match class {
    "TytanProtocolDecoder" => {
        pipeline.decoder(TytanDecoder);
    }
    other => panic!("{other}"),
});
