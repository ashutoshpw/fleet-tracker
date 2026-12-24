// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2017 - 2018 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("pricol")
        .tcp(|pipeline, _config| {
            pipeline.frame(FixedLengthFrameDecoder::new(64)).decoder(PricolDecoder);
        })
        .udp(|pipeline, _config| {
            pipeline.decoder(PricolDecoder);
        })
}

struct PricolDecoder;

/// `value` holds degrees and whole minutes, and `fraction` ten-thousandths of a minute.
fn coordinate(value: i32, fraction: i32) -> f64 {
    (value / 100) as f64 + (value % 100 * 10000 + fraction) as f64 / 600000.0
}

impl ProtocolDecoder for PricolDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;

        buf.read_unsigned_byte()?; // header

        // Netty's ASCII decoder keeps bytes above 127 as ISO 8859-1.
        let id = text::decode_latin1(&buf.read_bytes(7)?);
        let Some(session) = ctx.device_session(&[&id])? else { return Ok(None) };
        let mut position = ctx.new_position(&session);

        position.set("eventType", buf.read_unsigned_byte()?);
        position.set("packetVersion", buf.read_unsigned_byte()?);
        position.set(Position::KEY_STATUS, buf.read_unsigned_byte()?);
        position.set(Position::KEY_RSSI, buf.read_unsigned_byte()?);
        position.set(Position::KEY_GPS, buf.read_unsigned_byte()?);

        let builder = DateBuilder::new()
            .set_date_reverse(buf.read_unsigned_byte()?, buf.read_unsigned_byte()?, buf.read_unsigned_byte()?)
            .set_time(buf.read_unsigned_byte()?, buf.read_unsigned_byte()?, buf.read_unsigned_byte()?);
        position.set_time(builder.get_date());

        position.set_valid(true);

        let latitude = coordinate(buf.read_unsigned_short()?, buf.read_unsigned_short()?);
        let south = buf.read_unsigned_byte()? == b'S' as i32;
        position.set_latitude(if south { -latitude } else { latitude })?;

        let longitude = coordinate(buf.read_unsigned_medium()?, buf.read_unsigned_short()?);
        let west = buf.read_unsigned_byte()? == b'W' as i32;
        position.set_longitude(if west { -longitude } else { longitude })?;

        position.set_speed(units::knots_from_kph(buf.read_unsigned_byte()? as f64));

        position.set(Position::KEY_INPUT, buf.read_unsigned_short()?);
        position.set(Position::KEY_OUTPUT, buf.read_unsigned_byte()?);

        position.set("analogAlerts", buf.read_unsigned_byte()?);
        position.set("customAlertTypes", buf.read_unsigned_short()?);

        for i in 1..=5 {
            position.set(format!("{}{i}", Position::PREFIX_ADC), buf.read_unsigned_short()?);
        }

        position.set(Position::KEY_ODOMETER, buf.read_unsigned_medium()?);
        position.set(Position::KEY_RPM, buf.read_unsigned_short()?);

        ctx.write(ByteBuf::from("ACK"));

        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("pricol", |pipeline, class, _args| match class {
    "PricolProtocolDecoder" => {
        pipeline.decoder(PricolDecoder);
    }
    other => panic!("{other}"),
});
