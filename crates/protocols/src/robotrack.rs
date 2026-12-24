// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2018 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("robotrack").tcp(|pipeline, _config| {
        pipeline.frame(RoboTrackFrameDecoder).decoder(RoboTrackDecoder);
    })
}

const MSG_ID: i32 = 0x00;
const MSG_ACK: i32 = 0x80;
const MSG_GPS: i32 = 0x03;
const MSG_GSM: i32 = 0x04;
const MSG_IMAGE_START: i32 = 0x06;
const MSG_IMAGE_DATA: i32 = 0x07;
const MSG_IMAGE_END: i32 = 0x08;

struct RoboTrackFrameDecoder;

impl FrameDecoder for RoboTrackFrameDecoder {
    fn decode(&mut self, _ctx: &mut Context, buf: &mut ByteBuf) -> Result<Option<ByteBuf>> {
        let length = match buf.get_unsigned_byte(buf.reader_index())? {
            MSG_ID => 69,
            MSG_ACK => 3,
            MSG_GPS | MSG_GSM | MSG_IMAGE_START => 24,
            MSG_IMAGE_DATA => 8 + buf.get_unsigned_short_le(buf.reader_index() + 1)?,
            MSG_IMAGE_END => 6,
            _ => i32::MAX,
        };
        if buf.readable_bytes() >= length { buf.read_slice(length).map(Some) } else { Ok(None) }
    }
}

struct RoboTrackDecoder;

impl ProtocolDecoder for RoboTrackDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;

        let kind = buf.read_unsigned_byte()?;

        if kind == MSG_ID {
            buf.skip_bytes(16)?; // name

            let imei = buf.read_string(15)?;

            if ctx.device_session(&[&imei])?.is_some() {
                let mut response = ByteBuf::new();
                response
                    .write_byte(MSG_ACK)
                    .write_byte(0x01) // success
                    .write_byte(0x66); // checksum
                ctx.write(response);
            }
            return Ok(None);
        }

        if !matches!(kind, MSG_GPS | MSG_GSM) {
            return Ok(None);
        }

        let Some(session) = ctx.existing_session()? else { return Ok(None) };
        let mut position = ctx.new_position(&session);

        let time = Date::from_seconds(buf.read_unsigned_int_le()?);
        position.set_device_time(time);

        if kind == MSG_GPS {
            position.set_valid(true);
            position.set_fix_time(time);
            position.set_latitude(buf.read_int_le()? as f64 / 1000000.0)?;
            position.set_longitude(buf.read_int_le()? as f64 / 1000000.0)?;
            position.set_speed(units::knots_from_kph(buf.read_byte()? as f64));
        } else {
            ctx.last_location(&mut position, time);

            position.set_network(Network::from(CellTower::new(
                buf.read_unsigned_short_le()?,
                buf.read_unsigned_short_le()?,
                buf.read_unsigned_short_le()?,
                buf.read_unsigned_short_le()? as i64,
            )));

            buf.read_unsigned_byte()?; // reserved
        }

        let value = buf.read_unsigned_byte()?;

        position.set(Position::KEY_SATELLITES, bits::to(value, 4));
        position.set(Position::KEY_RSSI, bits::between(value, 4, 7));
        position.set(Position::KEY_MOTION, bits::check(value, 7));

        let value = buf.read_unsigned_byte()?;

        position.set(Position::KEY_CHARGE, bits::check(value, 0));

        for i in 1..=4 {
            position.set(format!("{}{i}", Position::PREFIX_IN), bits::check(value, i));
        }

        position.set(Position::KEY_BATTERY_LEVEL, bits::from(value, 5) * 100 / 7);
        position.set(Position::KEY_DEVICE_TEMP, buf.read_byte()?);

        for i in 1..=3 {
            position.set(format!("{}{i}", Position::PREFIX_ADC), buf.read_unsigned_short_le()?);
        }

        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("robotrack", |pipeline, class, _args| match class {
    "RoboTrackFrameDecoder" => {
        pipeline.frame(RoboTrackFrameDecoder);
    }
    "RoboTrackProtocolDecoder" => {
        pipeline.decoder(RoboTrackDecoder);
    }
    other => panic!("{other}"),
});
