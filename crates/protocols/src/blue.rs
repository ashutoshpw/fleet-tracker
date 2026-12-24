// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2019 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("blue").tcp(|pipeline, _config| {
        pipeline
            .frame(LengthFieldBasedFrameDecoder::with_adjustment(MAX_FRAME_LENGTH, 1, 2, -2, 0))
            .decoder(BlueDecoder);
    })
}

fn read_coordinate(buf: &mut ByteBuf, negative: bool) -> Result<f64> {
    let value = buf.read_unsigned_short()?;
    let degrees = value / 100;
    let minutes = (value % 100) as f64 + buf.read_unsigned_short()? as f64 / 10000.0;
    let coordinate = degrees as f64 + minutes / 60.0;
    Ok(if negative { -coordinate } else { coordinate })
}

fn send_response(ctx: &mut Context, device_index: i32) {
    let mut content = ByteBuf::new();
    content
        .write_short(2 + 1 + 1 + 6 + 1)
        .write_byte(0x86) // version
        .write_byte(0)
        .write_byte(6) // data length
        .write_byte(0xa4) // type
        .write_byte(0) // server index
        .write_byte(device_index)
        .write_byte(0)
        .write_byte(0);

    let mut response = ByteBuf::new();
    response.write_byte(0xaa).write_buf(&content).write_byte(checksum::xor(content.as_slice()));
    ctx.write(response);
}

fn decode_alarm(value: i32) -> Option<&'static str> {
    match value {
        1 => Some(Position::ALARM_SOS),
        8 => Some(Position::ALARM_OVERSPEED),
        19 => Some(Position::ALARM_LOW_POWER),
        _ => None,
    }
}

fn decode_location(buf: &mut ByteBuf, position: &mut Position) -> Result<()> {
    buf.read_unsigned_byte()?; // reserved
    let flags = buf.read_unsigned_byte()?;

    position.set_valid(bits::check(flags, 7));
    position.set_latitude(read_coordinate(buf, bits::check(flags, 6))?)?;
    position.set_longitude(read_coordinate(buf, bits::check(flags, 5))?)?;
    position.set_speed(buf.read_unsigned_short()? as f64 + buf.read_unsigned_short()? as f64 / 1000.0);
    position.set_course(buf.read_unsigned_short()? as f64 + buf.read_unsigned_byte()? as f64 / 100.0);

    let date_builder = DateBuilder::new()
        .set_date(buf.read_unsigned_byte()?, buf.read_unsigned_byte()?, buf.read_unsigned_byte()?)
        .set_time(buf.read_unsigned_byte()?, buf.read_unsigned_byte()?, buf.read_unsigned_byte()?);
    position.set_time(date_builder.get_date());

    buf.read_unsigned_short()?; // lac
    buf.read_unsigned_short()?; // cid
    Ok(())
}

fn decode_status(buf: &mut ByteBuf, position: &mut Position) -> Result<()> {
    let status = buf.read_unsigned_byte()?; // status 1
    if bits::check(status, 1) {
        position.add_alarm(Position::ALARM_VIBRATION);
    }

    buf.read_unsigned_byte()?; // status 2
    buf.read_unsigned_byte()?; // status 3

    let status = buf.read_unsigned_byte()?; // status 4
    match bits::between(status, 2, 4) {
        0b01 => position.set(Position::KEY_IGNITION, false),
        0b10 => position.set(Position::KEY_IGNITION, true),
        _ => {}
    }

    buf.read_unsigned_byte()?; // status 5
    buf.read_unsigned_byte()?; // status 6

    position.set(Position::KEY_STATUS, buf.read_unsigned_short()?);
    Ok(())
}

struct BlueDecoder;

impl ProtocolDecoder for BlueDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;

        buf.read_unsigned_byte()?; // header
        buf.read_unsigned_short()?; // length
        buf.read_unsigned_byte()?; // version
        buf.read_unsigned_byte()?;

        let id = buf.read_unsigned_int()?.to_string();
        let Some(session) = ctx.device_session(&[&id])? else { return Ok(None) };
        let mut position = ctx.new_position(&session);

        while buf.readable_bytes() > 1 {
            let length = buf.read_unsigned_byte()?;
            if length == 0 {
                return Ok(None);
            }
            let frame_end = buf.reader_index() - 1 + length;

            let kind = buf.read_unsigned_byte()?;
            let index = buf.read_unsigned_byte()?;
            buf.read_unsigned_byte()?;
            buf.read_unsigned_byte()?; // flags

            match kind {
                0x01 => decode_location(&mut buf, &mut position)?,
                0x12 => decode_status(&mut buf, &mut position)?,
                0x81 => position.add_alarm(decode_alarm(buf.read_unsigned_byte()?)),
                0x84 => send_response(ctx, index),
                _ => {}
            }

            buf.set_reader_index(frame_end)?;
        }

        Ok(position.fix_time.is_some().then(|| vec![position]))
    }
}

fleet_core::protocol_test!("blue", |pipeline, class, _args| match class {
    "BlueProtocolDecoder" => {
        pipeline.decoder(BlueDecoder);
    }
    other => panic!("{other}"),
});
