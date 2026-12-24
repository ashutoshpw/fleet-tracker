// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2019 - 2020 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

use crate::jt808::Jt808FrameDecoder;

pub fn protocol() -> Protocol {
    Protocol::new("solarpowered").tcp(|pipeline, _config| {
        pipeline.frame(Jt808FrameDecoder).decoder(SolarPoweredDecoder);
    })
}

const MSG_ACTIVE_REPORTING: i32 = 0x11;

struct SolarPoweredDecoder;

impl ProtocolDecoder for SolarPoweredDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;

        buf.read_unsigned_byte()?; // start marker

        let id = buf.read_hex(8)?;
        let imei = java::substring(&id, 0, 15)?;
        let Some(session) = ctx.device_session(&[imei])? else { return Ok(None) };

        let kind = buf.read_unsigned_byte()?;
        buf.read_unsigned_short()?; // attributes

        if kind != MSG_ACTIVE_REPORTING {
            return Ok(None);
        }

        let mut position = ctx.new_position(&session);

        while buf.readable_bytes() > 2 {
            let tag = buf.read_unsigned_byte()?;
            let length = buf.read_unsigned_byte()?;
            match tag {
                0x81 => decode_location(&mut position, &mut buf)?,
                0x82 => decode_alarm(&mut position, &mut buf)?,
                0x83 => {
                    buf.read_unsigned_int()?; // uptime
                    buf.read_unsigned_int()?; // gps count
                    buf.read_unsigned_int()?; // gsm count
                    buf.read_unsigned_byte()?; // positioning time
                    buf.read_unsigned_byte()?; // registration time
                    buf.read_unsigned_byte()?; // connection time
                    position.set(Position::KEY_RSSI, buf.read_unsigned_byte()?);
                }
                _ => buf.skip_bytes(length)?,
            }
        }

        Ok(Some(vec![position]))
    }
}

fn decode_location(position: &mut Position, buf: &mut ByteBuf) -> Result<()> {
    let status = buf.read_unsigned_byte()?;
    let builder = DateBuilder::new()
        .set_date(buf.read_unsigned_byte()?, buf.read_unsigned_byte()?, buf.read_unsigned_byte()?)
        .set_time(buf.read_unsigned_byte()?, buf.read_unsigned_byte()?, buf.read_unsigned_byte()?);
    position.set_time(builder.get_date());

    let latitude = buf.read_unsigned_int()? as f64 / 1000000.0;
    position.set_latitude(if bits::check(status, 3) { -latitude } else { latitude })?;
    let longitude = buf.read_unsigned_int()? as f64 / 1000000.0;
    position.set_longitude(if bits::check(status, 2) { -longitude } else { longitude })?;
    position.set_speed(units::knots_from_kph(buf.read_unsigned_byte()? as f64));

    let temperature = buf.read_unsigned_byte()?;
    let degrees = bits::to(temperature, 7);
    position.set(Position::KEY_DEVICE_TEMP, if bits::check(temperature, 7) { -degrees } else { degrees });
    position.set(Position::KEY_BATTERY, buf.read_unsigned_byte()? as f64 / 50.0);
    position.set_course(buf.read_unsigned_byte()? as f64);
    Ok(())
}

fn decode_alarm(position: &mut Position, buf: &mut ByteBuf) -> Result<()> {
    let mask = buf.read_unsigned_byte()?;
    let alarm = buf.read_unsigned_byte()?;
    let alarms = [Position::ALARM_TAMPERING, Position::ALARM_LOW_POWER, Position::ALARM_SOS, Position::ALARM_FALL_DOWN];
    for (index, name) in (0..).zip(alarms) {
        if bits::check(mask & alarm, index) {
            position.add_alarm(name);
        }
    }
    if bits::check(mask, 4) {
        position.set(Position::KEY_MOTION, bits::check(alarm, 4));
    }
    Ok(())
}

fleet_core::protocol_test!("solarpowered", |pipeline, class, _args| match class {
    "SolarPoweredProtocolDecoder" => {
        pipeline.decoder(SolarPoweredDecoder);
    }
    other => panic!("{other}"),
});
