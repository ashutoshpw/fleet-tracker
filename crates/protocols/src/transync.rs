// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2023 - 2025 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("transync").tcp(|pipeline, _config| {
        pipeline.frame(TranSyncFrameDecoder).decoder(TranSyncDecoder);
    })
}

struct TranSyncFrameDecoder;

impl FrameDecoder for TranSyncFrameDecoder {
    fn decode(&mut self, _ctx: &mut Context, buf: &mut ByteBuf) -> Result<Option<ByteBuf>> {
        if buf.readable_bytes() < 5 {
            return Ok(None);
        }

        let start = buf.reader_index();
        let mut index = 3 + buf.get_unsigned_byte(start + 2)? + start;
        while buf.writer_index() - index >= 5 {
            if buf.get_unsigned_byte(index)? == 0x23 {
                break;
            }
            index += 2 + buf.get_unsigned_byte(index + 1)?;
        }

        // Java reads past the received bytes here and finds no match. Here such a frame waits for the rest.
        if buf.writer_index() - index >= 2 && buf.get_unsigned_short(index)? == 0x2323 {
            return buf.read_slice(index + 2 - start).map(Some);
        }

        Ok(None)
    }
}

fn decode_alarm(value: i32) -> Option<&'static str> {
    match value {
        4 => Some(Position::ALARM_LOW_BATTERY),
        6 => Some(Position::ALARM_POWER_RESTORED),
        10 => Some(Position::ALARM_SOS),
        13 => Some(Position::ALARM_BRAKING),
        14 => Some(Position::ALARM_ACCELERATION),
        17 => Some(Position::ALARM_OVERSPEED),
        23 => Some(Position::ALARM_ACCIDENT),
        _ => None,
    }
}

struct TranSyncDecoder;

impl ProtocolDecoder for TranSyncDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;

        buf.read_unsigned_short()?; // header
        buf.read_byte()?; // length

        let lac = buf.read_unsigned_short()?;

        let device_id = buf.read_hex(8)?;
        let Some(session) = ctx.device_session(&[&device_id])? else { return Ok(None) };

        let mut position = ctx.new_position(&session);

        buf.read_unsigned_short()?; // index
        buf.read_unsigned_byte()?; // type

        let builder = DateBuilder::new()
            .set_date(buf.read_unsigned_byte()?, buf.read_unsigned_byte()?, buf.read_unsigned_byte()?)
            .set_time(buf.read_unsigned_byte()?, buf.read_unsigned_byte()?, buf.read_unsigned_byte()?);
        position.set_time(builder.get_date());

        let latitude = buf.read_unsigned_int()? as f64 / 1800000.0;
        let longitude = buf.read_unsigned_int()? as f64 / 1800000.0;

        position.set_speed(units::knots_from_kph(buf.read_unsigned_byte()? as f64));
        position.set_course(buf.read_unsigned_short()? as f64);

        let mnc = buf.read_unsigned_byte()?;
        let cid = buf.read_unsigned_short()?;
        let status0 = buf.read_unsigned_byte()?;

        position.set_valid(bits::check(status0, 0));
        position.set_latitude(if bits::check(status0, 1) { latitude } else { -latitude })?;
        position.set_longitude(if bits::check(status0, 2) { longitude } else { -longitude })?;

        position.set(format!("{}1", Position::PREFIX_OUT), bits::check(status0, 7));
        position.set(format!("{}2", Position::PREFIX_OUT), bits::check(status0, 6));
        position.set(format!("{}3", Position::PREFIX_IN), bits::check(status0, 5));
        if bits::check(status0, 4) {
            position.add_alarm(Position::ALARM_POWER_OFF);
        }
        position.set(Position::KEY_IGNITION, bits::check(status0, 3));

        buf.read_unsigned_byte()?; // reserved

        let event = buf.read_unsigned_byte()?;
        position.add_alarm(decode_alarm(event));
        position.set(Position::KEY_EVENT, event);

        let status3 = buf.read_unsigned_byte()?;
        if bits::check(status3, 7) {
            position.set(Position::KEY_ARCHIVE, true);
        }
        if bits::check(status3, 5) {
            position.add_alarm(Position::ALARM_GPS_ANTENNA_CUT);
        }

        let rssi = buf.read_unsigned_byte()?;
        let mcc = ctx.config().get_i32(&keys::GEOLOCATION_MCC);
        position.set_network(Network::from(CellTower::with_signal(mcc, mnc, lac, cid as i64, rssi)));

        position.set(Position::KEY_BATTERY, (buf.read_unsigned_byte()? / 10) as f64);
        position.set(Position::KEY_SATELLITES, buf.read_unsigned_byte()?);
        position.set(Position::KEY_HDOP, buf.read_unsigned_byte()?);
        position.set(format!("{}1", Position::PREFIX_ADC), buf.read_short()?);

        if buf.readable_bytes() > 5 {
            buf.read_unsigned_byte()?; // odometer id
            let length = buf.read_unsigned_byte()?;
            if length > 0 {
                position.set(Position::KEY_ODOMETER, buf.read_slice(length)?.read_int()?);
            }
        }
        if buf.readable_bytes() > 5 {
            buf.read_unsigned_byte()?; // rfid id
            let length = buf.read_unsigned_byte()?;
            if length > 0 {
                position.set(Position::KEY_DRIVER_UNIQUE_ID, buf.read_hex(length)?);
            }
        }
        if buf.readable_bytes() > 5 {
            buf.read_unsigned_byte()?; // adc2 id
            let length = buf.read_unsigned_byte()?;
            if length > 0 {
                position.set(format!("{}2", Position::PREFIX_ADC), buf.read_unsigned_short()?);
            }
        }
        if buf.readable_bytes() > 5 {
            buf.read_unsigned_byte()?; // adc3 id
            let length = buf.read_unsigned_byte()?;
            if length > 0 && length <= buf.readable_bytes() - 2 {
                position.set(format!("{}3", Position::PREFIX_ADC), buf.read_unsigned_short()?);
            }
        }

        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("transync", |pipeline, class, _args| match class {
    "TranSyncFrameDecoder" => {
        pipeline.frame(TranSyncFrameDecoder);
    }
    "TranSyncProtocolDecoder" => {
        pipeline.decoder(TranSyncDecoder);
    }
    other => panic!("{other}"),
});
