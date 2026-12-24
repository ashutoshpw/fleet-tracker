// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2013 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("m2m").tcp(|pipeline, _config| {
        pipeline.frame(FixedLengthFrameDecoder::new(23)).decoder(M2mDecoder::default());
    })
}

#[derive(Default)]
struct M2mDecoder {
    identified: bool,
}

/// Whole minutes, hundredths and ten-thousandths, one byte each.
fn read_minutes(buf: &mut ByteBuf) -> Result<f64> {
    let mut minutes = buf.read_unsigned_byte()? as f64;
    minutes += buf.read_unsigned_byte()? as f64 / 100.0;
    minutes += buf.read_unsigned_byte()? as f64 / 10000.0;
    Ok(minutes)
}

impl ProtocolDecoder for M2mDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;

        // Remove offset
        for i in 0..buf.readable_bytes() {
            let b = buf.get_byte(i)?;
            if b != 0x0b {
                buf.set_byte(i, b - 0x20)?;
            }
        }

        if !self.identified {
            self.identified = true;
            let digits = buf.read_decimal_digits(8)?;
            ctx.device_session(&[java::substring_from(&digits, 1)?])?;
            return Ok(None);
        }

        let Some(session) = ctx.existing_session()? else { return Ok(None) };
        let mut position = ctx.new_position(&session);

        let date_builder = DateBuilder::new()
            .set_day(buf.read_unsigned_byte()? & 0x3f)
            .set_month(buf.read_unsigned_byte()? & 0x3f)
            .set_year(buf.read_unsigned_byte()?)
            .set_hour(buf.read_unsigned_byte()? & 0x3f)
            .set_minute(buf.read_unsigned_byte()? & 0x7f)
            .set_second(buf.read_unsigned_byte()? & 0x7f);
        position.set_time(date_builder.get_date());

        let degrees = buf.read_unsigned_byte()?;
        let mut latitude = read_minutes(&mut buf)? / 60.0 + degrees as f64;

        let b = buf.read_unsigned_byte()?;

        let degrees = (b & 0x7f) * 100 + buf.read_unsigned_byte()?;
        let mut longitude = read_minutes(&mut buf)? / 60.0 + degrees as f64;

        if b & 0x80 != 0 {
            longitude = -longitude;
        }
        if b & 0x40 != 0 {
            latitude = -latitude;
        }

        position.set_valid(true);
        position.set_latitude(latitude)?;
        position.set_longitude(longitude)?;
        position.set_speed(buf.read_unsigned_byte()? as f64);

        let satellites = buf.read_unsigned_byte()?;
        if satellites == 0 {
            return Ok(None); // cell information
        }
        position.set(Position::KEY_SATELLITES, satellites);

        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("m2m", |pipeline, class, _args| match class {
    "M2mProtocolDecoder" => {
        pipeline.decoder(M2mDecoder::default());
    }
    other => panic!("{other}"),
});
