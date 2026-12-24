// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2018 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("continental").tcp(|pipeline, _config| {
        pipeline
            .frame(LengthFieldBasedFrameDecoder::with_adjustment(MAX_FRAME_LENGTH, 2, 2, -4, 0))
            .decoder(ContinentalDecoder);
    })
}

const MSG_STATUS: i32 = 0x02;

fn read_coordinate(buf: &mut ByteBuf, extended: bool) -> Result<f64> {
    let (sign, fill, divisor) =
        if extended { (0x08000000, 0xF0000000u32, 360000.0) } else { (0x00800000, 0xFF000000, 3600.0) };
    let mut value = buf.read_int()?;
    if value & sign != 0 {
        value |= fill as i32;
    }
    Ok(value as f64 / divisor)
}

struct ContinentalDecoder;

impl ProtocolDecoder for ContinentalDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;

        buf.skip_bytes(2)?; // header
        buf.read_unsigned_short()?; // length
        buf.read_unsigned_byte()?; // software version

        let serial_number = buf.read_unsigned_int()?;
        let Some(session) = ctx.device_session(&[&serial_number.to_string()])? else { return Ok(None) };

        buf.read_unsigned_byte()?; // product

        let kind = buf.read_unsigned_byte()?;
        if kind != MSG_STATUS {
            return Ok(None);
        }

        let mut position = ctx.new_position(&session);

        position.set_fix_time(Date::from_seconds(buf.read_unsigned_int()?));

        let extended = buf.get_unsigned_byte(buf.reader_index())? != 0;
        position.set_latitude(read_coordinate(&mut buf, extended)?)?;
        position.set_longitude(read_coordinate(&mut buf, extended)?)?;

        position.set_course(buf.read_unsigned_short()? as f64);
        position.set_speed(units::knots_from_kph(buf.read_unsigned_short()? as f64));

        position.set_valid(buf.read_unsigned_byte()? > 0);

        position.set_device_time(Date::from_seconds(buf.read_unsigned_int()?));

        position.set(Position::KEY_EVENT, buf.read_unsigned_short()?);

        let input = buf.read_unsigned_short()?;
        position.set(Position::KEY_IGNITION, bits::check(input, 0));
        position.set(Position::KEY_INPUT, input);

        position.set(Position::KEY_OUTPUT, buf.read_unsigned_short()?);
        position.set(Position::KEY_BATTERY, buf.read_unsigned_byte()?);
        position.set(Position::KEY_DEVICE_TEMP, buf.read_byte()?);

        buf.read_unsigned_short()?; // reserved

        if buf.readable_bytes() > 4 {
            position.set(Position::KEY_ODOMETER, buf.read_unsigned_int()?);
        }

        if buf.readable_bytes() > 4 {
            position.set(Position::KEY_HOURS, units::ms_from_hours(buf.read_unsigned_int()?));
        }

        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("continental", |pipeline, class, _args| match class {
    "ContinentalProtocolDecoder" => {
        pipeline.decoder(ContinentalDecoder);
    }
    other => panic!("{other}"),
});
