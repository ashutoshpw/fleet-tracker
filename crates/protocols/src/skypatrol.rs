// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2012 - 2020 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("skypatrol").udp(|pipeline, config| {
        pipeline.decoder(SkypatrolDecoder::new(config));
    })
}

/// Coordinates are degrees and minutes. Values above the largest `int` are negative.
fn convert_coordinate(coordinate: i64) -> f64 {
    let (sign, coordinate) =
        if coordinate > 0x7fff_ffff { (-1.0, 0xffff_ffff - coordinate) } else { (1.0, coordinate) };
    let degrees = coordinate / 1000000;
    let minutes = (coordinate % 1000000) as f64 / 10000.0;
    sign * (degrees as f64 + minutes / 60.0)
}

struct SkypatrolDecoder {
    default_mask: i64,
}

impl SkypatrolDecoder {
    fn new(config: &Config) -> Self {
        Self { default_mask: config.get_i32(&keys::PROTOCOL_MASK.with_prefix("skypatrol")) as i64 }
    }
}

impl ProtocolDecoder for SkypatrolDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;

        let api_number = buf.read_unsigned_short()?;
        let command_type = buf.read_unsigned_byte()?;
        let message_type = bits::from(buf.read_unsigned_byte()?, 4);
        let mut mask = self.default_mask;
        if buf.read_unsigned_byte()? == 4 {
            mask = buf.read_unsigned_int()?;
        }

        // Only binary position reports are supported.
        if api_number != 5 || command_type != 2 || message_type != 1 || !bits::check(mask, 0) {
            return Ok(None);
        }

        let mut position = Position::new(ctx.protocol());

        if bits::check(mask, 1) {
            position.set(Position::KEY_STATUS, buf.read_unsigned_int()?);
        }

        let id = if bits::check(mask, 23) {
            buf.read_string(8)?
        } else if bits::check(mask, 2) {
            buf.read_string(22)?
        } else {
            tracing::warn!("No device id field");
            return Ok(None);
        };
        let Some(session) = ctx.device_session(&[id.trim_matches(|c: char| c <= ' ')])? else { return Ok(None) };
        position.set_device_id(session.device_id);

        if bits::check(mask, 3) {
            position.set(format!("{}1", Position::PREFIX_IO), buf.read_unsigned_short()?);
        }

        if bits::check(mask, 4) {
            position.set(format!("{}1", Position::PREFIX_ADC), buf.read_unsigned_short()?);
        }

        if bits::check(mask, 5) {
            position.set(format!("{}2", Position::PREFIX_ADC), buf.read_unsigned_short()?);
        }

        if bits::check(mask, 7) {
            buf.read_unsigned_byte()?; // function category
        }

        let mut date_builder = DateBuilder::new();

        if bits::check(mask, 8) {
            date_builder = date_builder.set_date_reverse(
                buf.read_unsigned_byte()?,
                buf.read_unsigned_byte()?,
                buf.read_unsigned_byte()?,
            );
        }

        if bits::check(mask, 9) {
            position.set_valid(buf.read_unsigned_byte()? == 1); // gps status
        }

        if bits::check(mask, 10) {
            position.set_latitude(convert_coordinate(buf.read_unsigned_int()?))?;
        }

        if bits::check(mask, 11) {
            position.set_longitude(convert_coordinate(buf.read_unsigned_int()?))?;
        }

        if bits::check(mask, 12) {
            position.set_speed(buf.read_unsigned_short()? as f64 / 10.0);
        }

        if bits::check(mask, 13) {
            position.set_course(buf.read_unsigned_short()? as f64 / 10.0);
        }

        if bits::check(mask, 14) {
            date_builder =
                date_builder.set_time(buf.read_unsigned_byte()?, buf.read_unsigned_byte()?, buf.read_unsigned_byte()?);
        }

        position.set_time(date_builder.get_date());

        if bits::check(mask, 15) {
            position.set_altitude(buf.read_medium()? as f64);
        }

        if bits::check(mask, 16) {
            position.set(Position::KEY_SATELLITES, buf.read_unsigned_byte()?);
        }

        if bits::check(mask, 17) {
            position.set(Position::KEY_BATTERY, buf.read_unsigned_short()?);
        }

        if bits::check(mask, 20) {
            position.set(Position::KEY_ODOMETER_TRIP, buf.read_unsigned_int()?);
        }

        if bits::check(mask, 21) {
            position.set(Position::KEY_ODOMETER, buf.read_unsigned_int()?);
        }

        if bits::check(mask, 22) {
            buf.skip_bytes(6)?; // time of message generation
        }

        if bits::check(mask, 24) {
            position.set(Position::KEY_POWER, buf.read_unsigned_short()? as f64 / 1000.0);
        }

        if bits::check(mask, 25) {
            buf.skip_bytes(18)?; // gps overspeed
        }

        if bits::check(mask, 26) {
            buf.skip_bytes(54)?; // cell information
        }

        if bits::check(mask, 28) {
            position.set(Position::KEY_INDEX, buf.read_unsigned_short()?);
        }

        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("skypatrol", |pipeline, class, _args| match class {
    "SkypatrolProtocolDecoder" => {
        pipeline.decoder(SkypatrolDecoder::new(&Config::new()));
    }
    other => panic!("{other}"),
});
