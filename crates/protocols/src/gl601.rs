// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2025 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("gl601").tcp(|pipeline, _config| {
        pipeline
            .frame(LengthFieldBasedFrameDecoder::with_adjustment(MAX_FRAME_LENGTH, 2, 2, -4, 0))
            .decoder(Gl601Decoder);
    })
}

/// One byte, or two if the first has its upper bit set. As in Java, that bit stays in the result.
fn read_variable_int(buf: &mut ByteBuf) -> Result<i32> {
    if bits::check(buf.get_unsigned_byte(buf.reader_index())?, 7) {
        buf.read_unsigned_short()
    } else {
        buf.read_unsigned_byte()
    }
}

struct Gl601Decoder;

impl ProtocolDecoder for Gl601Decoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;

        buf.read_unsigned_byte()?; // header
        buf.read_unsigned_byte()?; // reserved
        buf.read_unsigned_short()?; // length

        let flags = buf.read_unsigned_byte()?;
        let count = if bits::check(flags, 7) { buf.read_unsigned_short()? } else { 1 };

        let imei = buf.read_hex(8)?;
        let Some(session) = ctx.device_session(&[java::substring_from(&imei, 1)?])? else { return Ok(None) };

        buf.read_unsigned_short()?; // device type
        buf.read_unsigned_short()?; // protocol version
        buf.read_unsigned_byte()?; // custom version

        let reserved = buf.read_unsigned_byte()?;
        buf.skip_bytes(reserved)?;

        let mut positions = Vec::new();
        for _ in 0..count {
            let mut position = ctx.new_position(&session);

            let record_end_index = buf.reader_index() + read_variable_int(&mut buf)?;

            position.set_device_time(Date::from_seconds(buf.read_unsigned_int()?));

            buf.read_unsigned_short()?; // record index
            buf.read_unsigned_byte()?; // record id
            position.set(Position::KEY_EVENT, buf.read_unsigned_byte()?);

            while buf.reader_index() < record_end_index {
                let data_id = read_variable_int(&mut buf)?;
                let data_end_index = read_variable_int(&mut buf)? + buf.reader_index();
                decode_data(&mut position, &mut buf, data_id)?;
                buf.set_reader_index(data_end_index)?;
            }

            if position.fix_time.is_none() {
                let device_time = position.device_time;
                ctx.last_location(&mut position, device_time);
            }

            positions.push(position);
        }

        Ok((!positions.is_empty()).then_some(positions))
    }
}

fn decode_data(position: &mut Position, buf: &mut ByteBuf, data_id: i32) -> Result<()> {
    match data_id {
        81 | 82 => {
            let state = buf.read_unsigned_byte()?;
            position.set_valid(bits::between(state, 2, 4) == 0b10);
            position.set_longitude(buf.read_int()? as f64 / 1000000.0)?;
            position.set_latitude(buf.read_int()? as f64 / 1000000.0)?;
            position.set_fix_time(Date::from_seconds(buf.read_unsigned_int()?));
            position.set_speed(units::knots_from_kph(buf.read_unsigned_short()? as f64 / 10.0));
            if data_id == 82 {
                position.set(Position::KEY_HDOP, buf.read_unsigned_byte()? as f64 / 10.0);
                position.set_course(buf.read_unsigned_short()? as f64);
                position.set_altitude(buf.read_medium()? as f64 / 10.0);
                position.set(Position::KEY_SATELLITES, buf.read_unsigned_byte()?);
            }
        }
        97 => {
            buf.read_unsigned_byte()?; // battery status
            position.set(Position::KEY_BATTERY, buf.read_unsigned_short()? as f64 / 1000.0);
            position.set(Position::KEY_BATTERY_LEVEL, buf.read_unsigned_byte()?);
            buf.read_unsigned_byte()?; // charging
        }
        _ => {}
    }
    Ok(())
}

fleet_core::protocol_test!("gl601", |pipeline, class, _args| match class {
    "Gl601ProtocolDecoder" => {
        pipeline.decoder(Gl601Decoder);
    }
    other => panic!("{other}"),
});
