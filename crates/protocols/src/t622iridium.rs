// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2023 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("t622iridium").tcp(|pipeline, _config| {
        pipeline
            .frame(LengthFieldBasedFrameDecoder::new(MAX_FRAME_LENGTH, 1, 2))
            .decoder(T622IridiumDecoder::default());
    })
}

/// Seconds from 1970-01-01 to 2000-01-01.
const TIME_OFFSET: i64 = 946684800;

#[derive(Default)]
struct T622IridiumDecoder {
    format: Option<String>,
}

impl T622IridiumDecoder {
    /// Which values the device sends, in order. The device or the configuration must say so.
    fn parameters(&self, ctx: &Context, device_id: i64) -> Result<Vec<i32>> {
        let format = ctx
            .lookup_string(&keys::PROTOCOL_FORMAT.with_prefix(ctx.protocol()), device_id)
            .or_else(|| self.format.clone())
            .context("no message format configured")?;
        java::split(&format, ",").into_iter().map(|parameter| java::parse_int_radix(parameter, 16)).collect()
    }
}

impl ProtocolDecoder for T622IridiumDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;

        buf.read_unsigned_byte()?; // protocol revision
        buf.read_unsigned_short()?; // length
        buf.read_unsigned_byte()?; // header indicator
        buf.read_unsigned_short()?; // header length
        buf.read_unsigned_int()?; // reference

        let Some(session) = ctx.device_session(&[&buf.read_string(15)?])? else { return Ok(None) };

        buf.read_unsigned_byte()?; // session status
        buf.read_unsigned_short()?; // originator index
        buf.read_unsigned_short()?; // transfer index
        buf.read_unsigned_int()?; // session time
        buf.read_unsigned_byte()?; // payload indicator
        buf.read_unsigned_short()?; // payload length

        let mut position = ctx.new_position(&session);

        for parameter in self.parameters(ctx, session.device_id)? {
            decode_parameter(&mut position, &mut buf, parameter)?;
        }

        Ok(Some(vec![position]))
    }

    fn configure(&mut self, setting: &str, value: &Value) -> Result<()> {
        match setting {
            "setFormat" => self.format = Some(value.to_string()),
            _ => bail!("no setting {setting}"),
        }
        Ok(())
    }
}

fn decode_parameter(position: &mut Position, buf: &mut ByteBuf, parameter: i32) -> Result<()> {
    match parameter {
        0x01 => position.set(Position::KEY_EVENT, buf.read_unsigned_byte()?),
        0x02 => position.set_latitude(buf.read_int_le()? as f64 / 1000000.0)?,
        0x03 => position.set_longitude(buf.read_int_le()? as f64 / 1000000.0)?,
        0x04 => position.set_time(Date::from_seconds(buf.read_unsigned_int_le()? + TIME_OFFSET)),
        0x05 => position.set_valid(buf.read_unsigned_byte()? > 0),
        0x06 => position.set(Position::KEY_SATELLITES, buf.read_unsigned_byte()?),
        0x07 => position.set(Position::KEY_RSSI, buf.read_unsigned_byte()?),
        0x08 => position.set_speed(units::knots_from_kph(buf.read_unsigned_short_le()? as f64)),
        0x09 => position.set_course(buf.read_unsigned_short_le()? as f64),
        0x0A => position.set(Position::KEY_HDOP, buf.read_unsigned_byte()? as f64 / 10.0),
        0x0B => position.set_altitude(buf.read_short_le()? as f64),
        0x0C => position.set(Position::KEY_ODOMETER, buf.read_unsigned_int_le()?),
        0x0D => position.set(Position::KEY_HOURS, buf.read_unsigned_int_le()? * 1000),
        0x14 => position.set(Position::KEY_OUTPUT, buf.read_unsigned_byte()?),
        0x15 => position.set(Position::KEY_INPUT, buf.read_unsigned_byte()?),
        0x19 => position.set(Position::KEY_BATTERY, buf.read_unsigned_short_le()? as f64 / 100.0),
        0x1A => position.set(Position::KEY_POWER, buf.read_unsigned_short_le()? as f64 / 100.0),
        0x1B => {
            buf.read_unsigned_byte()?; // geofence
        }
        _ => {}
    }
    Ok(())
}

fleet_core::protocol_test!("t622iridium", |pipeline, class, _args| match class {
    "T622IridiumProtocolDecoder" => {
        pipeline.decoder(T622IridiumDecoder::default());
    }
    other => panic!("{other}"),
});
