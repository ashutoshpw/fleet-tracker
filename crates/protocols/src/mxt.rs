// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2015 - 2025 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("mxt").tcp(|pipeline, _config| {
        pipeline.frame(MxtFrameDecoder).decoder(MxtDecoder);
    })
}

const MSG_ACK: i32 = 0x02;
const MSG_POSITION: i32 = 0x31;

struct MxtFrameDecoder;

impl FrameDecoder for MxtFrameDecoder {
    fn decode(&mut self, _ctx: &mut Context, buf: &mut ByteBuf) -> Result<Option<ByteBuf>> {
        if buf.readable_bytes() < 2 {
            return Ok(None);
        }

        let index = buf.index_of(buf.reader_index() + 1, buf.writer_index(), 0x04);
        if index == -1 {
            return Ok(None);
        }

        let mut result = ByteBuf::new();
        while buf.reader_index() <= index {
            let b = buf.read_unsigned_byte()?;
            result.write_byte(if b == 0x10 { buf.read_unsigned_byte()? - 0x20 } else { b });
        }
        Ok(Some(result))
    }
}

fn send_response(ctx: &mut Context, device: i32, id: i64, crc: i32) {
    let mut response = ByteBuf::new();
    response.write_byte(device).write_byte(MSG_ACK).write_int_le(id as i32).write_short_le(crc);
    let checksum = checksum::crc16(checksum::CRC16_XMODEM, response.as_slice());
    response.write_short_le(checksum);

    let mut encoded = ByteBuf::new();
    encoded.write_byte(0x01); // header
    for &b in response.as_slice() {
        if matches!(b, 0x01 | 0x04 | 0x10 | 0x11 | 0x13) {
            encoded.write_byte(0x10).write_byte(b as i32 + 0x20);
        } else {
            encoded.write_byte(b as i32);
        }
    }
    encoded.write_byte(0x04); // ending
    ctx.write(encoded);
}

struct MxtDecoder;

impl ProtocolDecoder for MxtDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;

        buf.read_unsigned_byte()?; // start
        let device = buf.read_unsigned_byte()?; // device descriptor
        let kind = buf.read_unsigned_byte()?;

        let id = buf.read_unsigned_int_le()?;
        let Some(session) = ctx.device_session(&[&id.to_string()])? else { return Ok(None) };

        if kind != MSG_POSITION {
            return Ok(None);
        }

        let mut position = ctx.new_position(&session);

        buf.read_unsigned_byte()?; // protocol
        let info_groups = buf.read_unsigned_byte()?;

        position.set(Position::KEY_INDEX, buf.read_unsigned_short_le()?);

        let date = buf.read_unsigned_int_le()?;

        let days = bits::from_long(date, 6 + 6 + 5);
        let hours = bits::between_long(date, 6 + 6, 6 + 6 + 5);
        let minutes = bits::between_long(date, 6, 6 + 6);
        let seconds = bits::to_long(date, 6);

        let date_builder = DateBuilder::new()
            .set_date(2000, 1, 1)
            .add_millis((((days * 24 + hours) * 60 + minutes) * 60 + seconds) * 1000);
        position.set_time(date_builder.get_date());

        position.set_valid(true);
        position.set_latitude(buf.read_int_le()? as f64 / 1000000.0)?;
        position.set_longitude(buf.read_int_le()? as f64 / 1000000.0)?;

        let flags = buf.read_unsigned_int_le()?;
        position.set(Position::KEY_IGNITION, bits::check(flags, 0));
        if bits::check(flags, 1) {
            position.add_alarm(Position::ALARM_GENERAL);
        }
        position.set(Position::KEY_INPUT, bits::between_long(flags, 2, 7));
        position.set(Position::KEY_OUTPUT, bits::between_long(flags, 7, 10));
        position.set_course((bits::between_long(flags, 10, 13) * 45) as f64);
        position.set(Position::KEY_CHARGE, bits::check(flags, 20));

        position.set_speed(units::knots_from_kph(buf.read_unsigned_byte()? as f64));

        buf.read_unsigned_byte()?; // input mask

        if bits::check(info_groups, 0) {
            buf.skip_bytes(8)?; // waypoints
        }

        if bits::check(info_groups, 1) {
            buf.skip_bytes(8)?; // wireless accessory
        }

        if bits::check(info_groups, 2) {
            position.set(Position::KEY_SATELLITES, buf.read_unsigned_byte()?);
            position.set(Position::KEY_HDOP, buf.read_unsigned_byte()?);
            position.set_accuracy(buf.read_unsigned_byte()? as f64);
            position.set(Position::KEY_RSSI, buf.read_unsigned_byte()?);
            buf.read_unsigned_short_le()?; // time since boot
            position.set(Position::KEY_POWER, buf.read_unsigned_byte()?);
            position.set(format!("{}1", Position::PREFIX_TEMP), buf.read_byte()?);
        }

        if bits::check(info_groups, 3) {
            position.set(Position::KEY_ODOMETER, buf.read_unsigned_int_le()?);
        }

        if bits::check(info_groups, 4) {
            position.set(Position::KEY_HOURS, units::ms_from_minutes(buf.read_unsigned_int_le()?));
        }

        if bits::check(info_groups, 5) {
            buf.read_unsigned_int_le()?; // reason
        }

        if bits::check(info_groups, 6) {
            position.set(Position::KEY_POWER, buf.read_unsigned_short_le()? as f64 / 1000.0);
            position.set(Position::KEY_BATTERY, buf.read_unsigned_short_le()?);
        }

        if bits::check(info_groups, 7) {
            position.set(Position::KEY_DRIVER_UNIQUE_ID, buf.read_unsigned_int_le()?.to_string());
        }

        buf.set_reader_index(buf.writer_index() - 3)?;
        send_response(ctx, device, id, buf.read_unsigned_short_le()?);

        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("mxt", |pipeline, class, _args| match class {
    "MxtFrameDecoder" => {
        pipeline.frame(MxtFrameDecoder);
    }
    "MxtProtocolDecoder" => {
        pipeline.decoder(MxtDecoder);
    }
    other => panic!("{other}"),
});
