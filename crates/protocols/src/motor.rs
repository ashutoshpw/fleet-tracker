// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2019 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("motor").tcp(|pipeline, _config| {
        pipeline.frame(LineBasedFrameDecoder::new(MAX_FRAME_LENGTH)).string_decoder().decoder(MotorDecoder);
    })
}

struct MotorDecoder;

impl ProtocolDecoder for MotorDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let sentence = message.into_text()?;
        let mut buf = ByteBuf::from(data::parse_hex(&sentence)?);

        let id = format!("{:08x}", buf.read_unsigned_int_le()?);
        let Some(session) = ctx.device_session(&[&id])? else { return Ok(None) };
        let mut position = ctx.new_position(&session);

        buf.skip_bytes(2)?; // divider

        position.set(Position::KEY_STATUS, buf.read_unsigned_short_le()?);

        buf.skip_bytes(2)?; // divider
        buf.read_unsigned_medium_le()?; // command

        let flags = buf.read_unsigned_byte()?;
        position.set_valid(bits::check(flags, 7));
        if bits::check(flags, 0) {
            position.add_alarm(Position::ALARM_GENERAL);
        }

        let mut read = |digits| bcd::read_integer(&mut buf, digits);

        position.set_latitude(read(2)? as f64 + read(6)? as f64 / 10000.0 / 60.0)?;
        position.set_longitude(read(4)? as f64 + read(6)? as f64 / 10000.0 / 60.0)?;
        position.set_speed(read(4)? as f64 / 10.0);
        position.set_course(read(4)? as f64 / 10.0);

        let date = DateBuilder::new()
            .set_year(read(2)?)
            .set_month(read(2)?)
            .set_day(read(2)?)
            .set_hour(read(2)?)
            .set_minute(read(2)?)
            .set_second(read(2)?);
        position.set_time(date.get_date());

        position.set(Position::KEY_RSSI, read(2)?);

        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("motor", |pipeline, class, _args| match class {
    "MotorProtocolDecoder" => {
        pipeline.decoder(MotorDecoder);
    }
    other => panic!("{other}"),
});
