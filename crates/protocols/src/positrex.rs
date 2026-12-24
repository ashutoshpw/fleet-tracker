// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2023 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("positrex").udp(|pipeline, _config| {
        pipeline.decoder(PositrexDecoder);
    })
}

const MSG_PING: i32 = 0x2E;

struct PositrexDecoder;

fn read_time(buf: &mut ByteBuf) -> Result<Date> {
    let mut time = buf.read_unsigned_int()?;
    let mut take = |range: i64| {
        let value = time % range;
        time /= range;
        value as i32
    };
    let (second, minute, hour, day, month) = (take(60), take(60), take(24), take(32), take(13));
    let year = 2000 + time as i32;
    Ok(DateBuilder::new().set_date(year, month, day).set_time(hour, minute, second).get_date())
}

fn read_device_id(buf: &mut ByteBuf) -> Result<i64> {
    let first = buf.get_unsigned_byte(buf.reader_index())?;
    Ok(if bits::check(first, 7) {
        if bits::check(first, 6) {
            73000000 + bits::to_long(buf.read_unsigned_int()?, 30)
        } else if !bits::check(first, 5) && !bits::check(first, 4) {
            7590000 + bits::to(buf.read_unsigned_medium()?, 20) as i64
        } else {
            70000000 + bits::to(buf.read_unsigned_medium()?, 20) as i64
        }
    } else {
        7560000 + buf.read_unsigned_short()? as i64
    })
}

impl ProtocolDecoder for PositrexDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;

        let device_id = read_device_id(&mut buf)?;
        let Some(session) = ctx.device_session(&[&device_id.to_string()])? else { return Ok(None) };

        let service = buf.read_unsigned_byte()?;
        if service != MSG_PING {
            return Ok(None);
        }

        let mut position = ctx.new_position(&session);

        position.set_time(read_time(&mut buf)?);

        let latitude = buf.read_medium()?;
        let longitude = buf.read_medium()?;

        position.set_valid(bits::check(latitude, 23));
        position.set_latitude(bits::to(latitude, 23) as f64 / 40000.0)?;
        position.set_longitude(longitude as f64 / 40000.0)?;

        position.set_speed(units::knots_from_kph(buf.read_unsigned_byte()? as f64));
        position.set_course((buf.read_unsigned_byte()? * 2) as f64);

        position.set(Position::PREFIX_IO, buf.read_unsigned_byte()?);
        position.set(Position::KEY_ODOMETER, buf.read_unsigned_int()?);
        buf.read_unsigned_int()?; // report begin
        buf.read_unsigned_int()?; // report end
        buf.read_unsigned_int()?; // number of records

        if buf.is_readable() {
            position.set(Position::KEY_POWER, buf.read_unsigned_short()? as f64 / 100.0);
            position.set(Position::KEY_BATTERY, buf.read_unsigned_short()? as f64 / 100.0);
        }

        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("positrex", |pipeline, class, _args| match class {
    "PositrexProtocolDecoder" => {
        pipeline.decoder(PositrexDecoder);
    }
    other => panic!("{other}"),
});
