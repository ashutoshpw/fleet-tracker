// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2017 - 2018 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("vt200").tcp(|pipeline, _config| {
        pipeline.frame(Vt200FrameDecoder).decoder(Vt200Decoder);
    })
}

struct Vt200FrameDecoder;

impl FrameDecoder for Vt200FrameDecoder {
    fn decode(&mut self, _ctx: &mut Context, buf: &mut ByteBuf) -> Result<Option<ByteBuf>> {
        let end_index = buf.index_of(buf.reader_index(), buf.writer_index(), b')') + 1;
        if end_index <= 0 {
            return Ok(None);
        }

        let mut frame = ByteBuf::new();
        while buf.reader_index() < end_index {
            let b = buf.read_byte()?;
            if b == b'=' as i32 {
                frame.write_byte(buf.read_byte()? ^ b'=' as i32);
            } else {
                frame.write_byte(b);
            }
        }
        Ok(Some(frame))
    }
}

fn decode_coordinate(value: i32) -> f64 {
    let degrees = value / 1000000;
    let minutes = value % 1000000;
    degrees as f64 + minutes as f64 / 10000.0 / 60.0
}

fn decode_date(buf: &mut ByteBuf) -> Result<Date> {
    let builder = DateBuilder::new()
        .set_date_reverse(bcd::read_integer(buf, 2)?, bcd::read_integer(buf, 2)?, bcd::read_integer(buf, 2)?)
        .set_time(bcd::read_integer(buf, 2)?, bcd::read_integer(buf, 2)?, bcd::read_integer(buf, 2)?);
    Ok(builder.get_date())
}

struct Vt200Decoder;

impl ProtocolDecoder for Vt200Decoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;

        buf.skip_bytes(1)?; // header

        let id = buf.read_hex(6)?;
        let Some(session) = ctx.device_session(&[&id])? else { return Ok(None) };

        let kind = buf.read_unsigned_short()?;
        buf.read_unsigned_short()?; // length

        let mut position = ctx.new_position(&session);
        match kind {
            0x2086 | 0x2084 | 0x2082 | 0x3089 => decode_location(&mut position, &mut buf, kind)?,
            0x3088 => {
                ctx.last_location(&mut position, None);
                decode_trip(&mut position, &mut buf)?;
            }
            _ => return Ok(None),
        }
        Ok(Some(vec![position]))
    }
}

fn decode_location(position: &mut Position, buf: &mut ByteBuf, kind: i32) -> Result<()> {
    if kind == 0x3089 {
        position.set(Position::KEY_IGNITION, buf.read_unsigned_byte()? == 1);
    } else {
        buf.read_unsigned_byte()?; // data type
    }

    buf.read_unsigned_short()?; // trip id

    position.set_time(decode_date(buf)?);

    if buf.readable_bytes() > 2 {
        position.set_latitude(decode_coordinate(bcd::read_integer(buf, 8)?))?;
        position.set_longitude(decode_coordinate(bcd::read_integer(buf, 9)?))?;

        let flags = buf.read_unsigned_byte()?;
        position.set_valid(bits::check(flags, 0));
        if !bits::check(flags, 1) {
            position.set_latitude(-position.latitude)?;
        }
        if !bits::check(flags, 2) {
            position.set_longitude(-position.longitude)?;
        }
    }

    if kind != 0x3089 {
        position.set_speed(units::knots_from_kph(buf.read_unsigned_byte()? as f64));
        position.set_course((buf.read_unsigned_byte()? * 2) as f64);

        position.set(Position::KEY_SATELLITES, buf.read_unsigned_byte()?);
        position.set(Position::KEY_RSSI, buf.read_unsigned_byte()?);
        position.set(Position::KEY_ODOMETER, buf.read_unsigned_int()? * 1000);
        position.set(Position::KEY_STATUS, buf.read_unsigned_int()?);

        // additional data
    }

    Ok(())
}

fn decode_trip(position: &mut Position, buf: &mut ByteBuf) -> Result<()> {
    buf.read_unsigned_short()?; // trip id
    buf.skip_bytes(8)?; // imei
    buf.skip_bytes(8)?; // imsi

    position.set("tripStart", decode_date(buf)?.millis());
    position.set("tripEnd", decode_date(buf)?.millis());
    position.set(Position::KEY_DRIVING_TIME, buf.read_unsigned_short()?);

    position.set(Position::KEY_FUEL_CONSUMPTION, buf.read_unsigned_int()?);
    position.set(Position::KEY_ODOMETER_TRIP, buf.read_unsigned_int()?);

    position.set("maxSpeed", units::knots_from_kph(buf.read_unsigned_byte()? as f64));
    position.set("maxRpm", buf.read_unsigned_short()?);
    position.set("maxTemp", buf.read_unsigned_byte()? - 40);
    position.set("hardAccelerationCount", buf.read_unsigned_byte()?);
    position.set("hardBrakingCount", buf.read_unsigned_byte()?);

    for speed_type in ["over", "high", "normal", "low"] {
        position.set(format!("{speed_type}SpeedTime"), buf.read_unsigned_short()?);
        position.set(format!("{speed_type}SpeedDistance"), buf.read_unsigned_int()?);
        position.set(format!("{speed_type}SpeedFuel"), buf.read_unsigned_int()?);
    }

    position.set("idleTime", buf.read_unsigned_short()?);
    position.set("idleFuel", buf.read_unsigned_int()?);

    position.set("hardCorneringCount", buf.read_unsigned_byte()?);
    position.set("overspeedCount", buf.read_unsigned_byte()?);
    position.set("overheatCount", buf.read_unsigned_short()?);
    position.set("laneChangeCount", buf.read_unsigned_byte()?);
    position.set("emergencyRefueling", buf.read_unsigned_byte()?);

    Ok(())
}

fleet_core::protocol_test!("vt200", |pipeline, class, _args| match class {
    "Vt200FrameDecoder" => {
        pipeline.frame(Vt200FrameDecoder);
    }
    "Vt200ProtocolDecoder" => {
        pipeline.decoder(Vt200Decoder);
    }
    other => panic!("{other}"),
});
