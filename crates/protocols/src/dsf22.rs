// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2021 - 2022 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("dsf22")
        .tcp(|pipeline, _config| {
            pipeline.frame(Dsf22FrameDecoder).decoder(Dsf22Decoder);
        })
        .udp(|pipeline, _config| {
            pipeline.decoder(Dsf22Decoder);
        })
}

struct Dsf22FrameDecoder;

impl FrameDecoder for Dsf22FrameDecoder {
    fn decode(&mut self, _ctx: &mut Context, buf: &mut ByteBuf) -> Result<Option<ByteBuf>> {
        if buf.readable_bytes() < 21 {
            return Ok(None);
        }

        let count = buf.get_unsigned_byte(buf.reader_index() + 4)?;
        let length = 2 + 2 + 1 + count * (4 + 4 + 4 + 1 + 2 + 1);

        if buf.readable_bytes() >= length { buf.read_slice(length).map(Some) } else { Ok(None) }
    }
}

struct Dsf22Decoder;

impl ProtocolDecoder for Dsf22Decoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;

        buf.skip_bytes(2)?; // header

        let id = buf.read_unsigned_short_le()?.to_string();
        let Some(session) = ctx.device_session(&[&id])? else { return Ok(None) };

        let mut positions = Vec::new();
        let count = buf.read_unsigned_byte()?;

        for _ in 0..count {
            let mut position = ctx.new_position(&session);

            position.set_valid(true);
            position.set_latitude(buf.read_int_le()? as f64 / 10000000.0)?;
            position.set_longitude(buf.read_int_le()? as f64 / 10000000.0)?;
            position.set_time(Date::from_seconds(buf.read_unsigned_int_le()?));
            position.set_speed(units::knots_from_kph(buf.read_unsigned_byte()? as f64));

            position.set(Position::KEY_FUEL, buf.read_unsigned_short_le()? as f64 / 1000.0);

            let status = buf.read_unsigned_byte()?;
            position.set(Position::KEY_IGNITION, bits::check(status, 0));
            position.set(format!("{}1", Position::PREFIX_IN), bits::check(status, 1));
            position.set(format!("{}1", Position::PREFIX_OUT), bits::check(status, 4));
            if bits::check(status, 6) {
                position.add_alarm(Position::ALARM_JAMMING);
            }
            position.set(Position::KEY_STATUS, status);

            positions.push(position);
        }

        ctx.write(ByteBuf::from([0x01]));

        Ok(Some(positions))
    }
}

fleet_core::protocol_test!("dsf22", |pipeline, class, _args| match class {
    "Dsf22FrameDecoder" => {
        pipeline.frame(Dsf22FrameDecoder);
    }
    "Dsf22ProtocolDecoder" => {
        pipeline.decoder(Dsf22Decoder);
    }
    other => panic!("{other}"),
});
