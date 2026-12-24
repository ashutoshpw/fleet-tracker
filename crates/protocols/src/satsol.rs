// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2019 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("satsol").tcp(|pipeline, _config| {
        pipeline
            .frame(LengthFieldBasedFrameDecoder::new(MAX_FRAME_LENGTH_LARGE, 8, 2).little_endian())
            .decoder(SatsolDecoder);
    })
}

struct SatsolDecoder;

impl ProtocolDecoder for SatsolDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;

        buf.read_unsigned_short_le()?; // checksum
        buf.read_unsigned_short_le()?; // preamble
        let id = buf.read_unsigned_int_le()?;
        buf.read_unsigned_short_le()?; // length

        let Some(session) = ctx.device_session(&[&id.to_string()])? else { return Ok(None) };

        let mut positions = Vec::new();

        while buf.is_readable() {
            buf.read_unsigned_short_le()?; // checksum
            buf.read_unsigned_short_le()?; // checksum
            buf.read_unsigned_short_le()?; // type
            let length = buf.read_unsigned_short_le()?;

            let mut position = ctx.new_position(&session);

            position.set_time(Date::from_seconds(buf.read_unsigned_int_le()?));
            position.set_latitude(buf.read_unsigned_int_le()? as f64 / 1000000.0)?;
            position.set_longitude(buf.read_unsigned_int_le()? as f64 / 1000000.0)?;
            position.set_speed(units::knots_from_kph(buf.read_unsigned_short_le()? as f64 / 100.0));
            position.set_altitude(buf.read_short_le()? as f64);
            position.set_course(buf.read_unsigned_short_le()? as f64);
            position.set_valid(buf.read_unsigned_byte()? > 0);

            position.set(Position::KEY_SATELLITES, buf.read_unsigned_byte()?);
            position.set(Position::KEY_EVENT, buf.read_unsigned_byte()?);

            if bits::check(buf.read_unsigned_byte()?, 0) {
                position.set(Position::KEY_ARCHIVE, true);
            }

            positions.push(position);

            buf.skip_bytes(length)?;
        }

        let mut content = ByteBuf::new();
        content
            .write_short_le(0x4CBF) // preamble
            .write_int_le(id as i32)
            .write_short_le(0);
        let mut response = ByteBuf::new();
        response.write_short_le(checksum::crc16(checksum::CRC16_CCITT_FALSE, content.as_slice())).write_buf(&content);
        ctx.write(response);

        Ok(Some(positions))
    }
}

fleet_core::protocol_test!("satsol", |pipeline, class, _args| match class {
    "SatsolProtocolDecoder" => {
        pipeline.decoder(SatsolDecoder);
    }
    other => panic!("{other}"),
});
