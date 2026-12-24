// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2016 - 2018 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("nvs").tcp(|pipeline, _config| {
        pipeline.frame(NvsFrameDecoder).decoder(NvsDecoder);
    })
}

struct NvsFrameDecoder;

impl FrameDecoder for NvsFrameDecoder {
    fn decode(&mut self, _ctx: &mut Context, buf: &mut ByteBuf) -> Result<Option<ByteBuf>> {
        if buf.readable_bytes() < 4 + 2 {
            return Ok(None);
        }

        let length = if buf.get_unsigned_byte(buf.reader_index())? == 0 {
            2 + buf.get_unsigned_short(buf.reader_index())?
        } else {
            4 + 2 + buf.get_unsigned_short(buf.reader_index() + 4)? + 2
        };

        if buf.readable_bytes() >= length { buf.read_slice(length).map(Some) } else { Ok(None) }
    }
}

struct NvsDecoder;

fn decode_position(mut position: Position, buf: &mut ByteBuf) -> Result<Position> {
    position.set_time(Date::from_seconds(buf.read_unsigned_int()?));

    position.set("reason", buf.read_unsigned_byte()?);

    position.set_longitude(buf.read_int()? as f64 / 10000000.0)?;
    position.set_latitude(buf.read_int()? as f64 / 10000000.0)?;
    position.set_altitude(buf.read_short()? as f64);
    position.set_course(buf.read_unsigned_short()? as f64);

    position.set(Position::KEY_SATELLITES, buf.read_unsigned_byte()?);

    position.set_speed(units::knots_from_kph(buf.read_unsigned_short()? as f64));
    position.set_valid(buf.read_unsigned_byte()? != 0);

    buf.read_unsigned_byte()?; // used systems

    buf.read_unsigned_byte()?; // cause element id

    // Read 1 byte data
    for _ in 0..buf.read_unsigned_byte()? {
        position.set(format!("{}{}", Position::PREFIX_IO, buf.read_unsigned_byte()?), buf.read_unsigned_byte()?);
    }

    // Read 2 byte data
    for _ in 0..buf.read_unsigned_byte()? {
        position.set(format!("{}{}", Position::PREFIX_IO, buf.read_unsigned_byte()?), buf.read_unsigned_short()?);
    }

    // Read 4 byte data
    for _ in 0..buf.read_unsigned_byte()? {
        position.set(format!("{}{}", Position::PREFIX_IO, buf.read_unsigned_byte()?), buf.read_unsigned_int()?);
    }

    // Read 8 byte data
    for _ in 0..buf.read_unsigned_byte()? {
        position.set(format!("{}{}", Position::PREFIX_IO, buf.read_unsigned_byte()?), buf.read_long()?);
    }

    Ok(position)
}

impl ProtocolDecoder for NvsDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;

        if buf.get_unsigned_byte(buf.reader_index())? == 0 {
            buf.read_unsigned_short()?; // length

            let imei = buf.get_string(buf.reader_index(), 15)?;

            let response = if ctx.device_session(&[&imei])?.is_some() { "OK" } else { "NO01" };
            ctx.write(ByteBuf::from(response));

            return Ok(None);
        }

        let Some(session) = ctx.existing_session()? else { return Ok(None) };

        buf.skip_bytes(4)?; // marker
        buf.read_unsigned_short()?; // length
        buf.read_long()?; // imei
        buf.read_unsigned_byte()?; // codec
        let count = buf.read_unsigned_byte()?;

        let mut positions = Vec::new();
        for _ in 0..count {
            positions.push(decode_position(ctx.new_position(&session), &mut buf)?);
        }
        Ok(Some(positions))
    }
}

fleet_core::protocol_test!("nvs", |pipeline, class, _args| match class {
    "NvsFrameDecoder" => {
        pipeline.frame(NvsFrameDecoder);
    }
    "NvsProtocolDecoder" => {
        pipeline.decoder(NvsDecoder);
    }
    other => panic!("{other}"),
});
