// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2021 Chipeng Li (chplee@gmail.com),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("mavlink2").udp(|pipeline, _config| {
        pipeline
            .frame(LengthFieldBasedFrameDecoder::with_adjustment(MAX_FRAME_LENGTH, 1, 1, 10, 0))
            .decoder(Mavlink2Decoder);
    })
}

const MSG_GLOBAL_POSITION: i32 = 33;

struct Mavlink2Decoder;

impl ProtocolDecoder for Mavlink2Decoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;
        if buf.read_unsigned_byte()? != 0xFD {
            return Ok(None);
        }

        buf.read_unsigned_byte()?; // length
        buf.read_unsigned_byte()?; // incompatibility flags
        buf.read_unsigned_byte()?; // compatibility flags
        buf.read_unsigned_byte()?; // index

        let sender_system_id = buf.read_unsigned_byte()?;
        buf.read_unsigned_byte()?; // component id
        let Some(session) = ctx.device_session(&[&sender_system_id.to_string()])? else { return Ok(None) };

        if buf.read_unsigned_medium_le()? != MSG_GLOBAL_POSITION {
            return Ok(None);
        }

        let mut position = ctx.new_position(&session);

        position.set("timeBoot", buf.read_unsigned_int_le()?); // time since system boot

        position.set_valid(true);
        position.set_time(Date::now());
        position.set_latitude(buf.read_int_le()? as f64 / 10000000.0)?;
        position.set_longitude(buf.read_int_le()? as f64 / 10000000.0)?;
        position.set_altitude(buf.read_int_le()? as f64 / 1000.0);
        position.set("relativeAltitude", buf.read_int_le()? as f64 / 1000.0);

        let ground_speed_x = buf.read_short_le()? as i64;
        let ground_speed_y = buf.read_short_le()? as i64;
        buf.read_short_le()?; // ground speed z
        let speed = ((ground_speed_x * ground_speed_x + ground_speed_y * ground_speed_y) as f64).sqrt();
        position.set_speed(units::knots_from_cps(speed));

        position.set_course(buf.read_unsigned_short_le()? as f64 / 100.0);

        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("mavlink2", |pipeline, class, _args| match class {
    "Mavlink2ProtocolDecoder" => {
        pipeline.decoder(Mavlink2Decoder);
    }
    other => panic!("{other}"),
});
