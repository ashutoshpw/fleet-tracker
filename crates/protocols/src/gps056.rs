// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2017 - 2018 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("gps056").tcp(|pipeline, _config| {
        pipeline.frame(Gps056FrameDecoder).decoder(Gps056Decoder);
    })
}

const MESSAGE_HEADER: i32 = 4;

struct Gps056FrameDecoder;

impl FrameDecoder for Gps056FrameDecoder {
    fn decode(&mut self, _ctx: &mut Context, buf: &mut ByteBuf) -> Result<Option<ByteBuf>> {
        if buf.readable_bytes() < MESSAGE_HEADER {
            return Ok(None);
        }
        // Traccar uses an absolute index here.
        let length = java::parse_int(&buf.get_string(2, 2)?)? + 5;
        if buf.readable_bytes() < length {
            return Ok(None);
        }
        let frame = buf.read_slice(length)?;
        while buf.is_readable() && buf.get_unsigned_byte(buf.reader_index())? != b'$' as i32 {
            buf.read_byte()?;
        }
        Ok(Some(frame))
    }
}

fn send_response(ctx: &mut Context, kind: &str, imei: &str, content: &[u8]) {
    let mut response = ByteBuf::new();
    response.write_string("*").write_string(kind).write_string(imei).write_bytes(content).write_string("#");
    ctx.write(response);
}

fn decode_coordinate(buf: &mut ByteBuf) -> Result<f64> {
    let value = buf.read_unsigned_short()?;
    let minutes = (value % 100) as f64 + buf.read_unsigned_short()? as f64 / 10000.0;
    let degrees = (value / 100) as f64 + minutes / 60.0;
    let hemisphere = buf.read_unsigned_byte()? as u8;
    Ok(if matches!(hemisphere, b'S' | b'W') { -degrees } else { degrees })
}

fn decode_status(buf: &mut ByteBuf, position: &mut Position) -> Result<()> {
    position.set(Position::KEY_INPUT, buf.read_unsigned_byte()?);
    position.set(Position::KEY_OUTPUT, buf.read_unsigned_byte()?);

    position.set(format!("{}1", Position::PREFIX_ADC), buf.read_short_le()? as f64 * 5.06); // mV

    position.set(Position::KEY_SATELLITES, buf.read_unsigned_byte()?);
    position.set(Position::KEY_RSSI, buf.read_unsigned_byte()?);
    Ok(())
}

struct Gps056Decoder;

impl ProtocolDecoder for Gps056Decoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;

        buf.skip_bytes(2)?; // header
        buf.skip_bytes(2)?; // length

        let kind = buf.read_string(7)?;
        let imei = buf.read_string(15)?;

        let Some(session) = ctx.device_session(&[&imei])? else { return Ok(None) };

        let suffix = java::substring_from(&kind, 4)?;
        if kind.starts_with("LOGN") {
            send_response(ctx, &format!("LGSA{suffix}"), &imei, b"1");
        } else if kind.starts_with("GPSL") {
            let mut position = ctx.new_position(&session);

            let date_builder = DateBuilder::new()
                .set_date_reverse(buf.read_unsigned_byte()?, buf.read_unsigned_byte()?, buf.read_unsigned_byte()?)
                .set_time(buf.read_unsigned_byte()?, buf.read_unsigned_byte()?, buf.read_unsigned_byte()?);

            position.set_valid(true);
            position.set_time(date_builder.get_date());
            position.set_latitude(decode_coordinate(&mut buf)?)?;
            position.set_longitude(decode_coordinate(&mut buf)?)?;
            position.set_speed(units::knots_from_kph(buf.read_unsigned_byte()? as f64));
            position.set_course(buf.read_unsigned_short()? as f64);

            decode_status(&mut buf, &mut position)?;

            send_response(ctx, &format!("GPSA{suffix}"), &imei, &buf.read_bytes(2)?);

            return Ok(Some(vec![position]));
        } else if kind.starts_with("SYNC") {
            let mut position = ctx.new_position(&session);

            ctx.last_location(&mut position, None);

            decode_status(&mut buf, &mut position)?;

            send_response(ctx, &format!("SYSA{suffix}"), &imei, &[]);

            return Ok(Some(vec![position]));
        }

        Ok(None)
    }
}

fleet_core::protocol_test!("gps056", |pipeline, class, _args| match class {
    "Gps056FrameDecoder" => {
        pipeline.frame(Gps056FrameDecoder);
    }
    "Gps056ProtocolDecoder" => {
        pipeline.decoder(Gps056Decoder);
    }
    other => panic!("{other}"),
});
