// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2020 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("niot").tcp(|pipeline, _config| {
        pipeline.frame(LengthFieldBasedFrameDecoder::new(MAX_FRAME_LENGTH, 3, 2)).decoder(NiotDecoder);
    })
}

const MSG_RESPONSE: i32 = 0x21;
const MSG_POSITION_DATA: i32 = 0x80;

struct NiotDecoder;

fn send_response(ctx: &mut Context, kind: i32, checksum: i32) -> Result<()> {
    if ctx.has_channel() {
        let mut response = ByteBuf::new();
        response
            .write_short(0x5858) // header
            .write_byte(MSG_RESPONSE)
            .write_short(5) // length
            .write_byte(checksum)
            .write_byte(kind)
            .write_byte(0); // subtype
        let sum = checksum::xor(response.bytes(2, response.writer_index() - 2)?);
        response.write_byte(sum).write_byte(0x0D);
        ctx.write(response);
    }
    Ok(())
}

fn decode_position(buf: &mut ByteBuf, position: &mut Position) -> Result<()> {
    let builder = DateBuilder::new()
        .set_year(bcd::read_integer(buf, 2)?)
        .set_month(bcd::read_integer(buf, 2)?)
        .set_day(bcd::read_integer(buf, 2)?)
        .set_hour(bcd::read_integer(buf, 2)?)
        .set_minute(bcd::read_integer(buf, 2)?)
        .set_second(bcd::read_integer(buf, 2)?);
    position.set_time(builder.get_date());

    position.set_latitude(buf.read_signed_magnitude_int()? as f64 / 1800000.0)?;
    position.set_longitude(buf.read_signed_magnitude_int()? as f64 / 1800000.0)?;
    bcd::read_integer(buf, 4)?; // reserved
    position.set_course(bcd::read_integer(buf, 4)? as f64);

    let status_x = buf.read_unsigned_byte()?;
    position.set_valid(bits::check(status_x, 7));
    match bits::between(status_x, 3, 5) {
        0b10 => position.add_alarm(Position::ALARM_POWER_CUT),
        0b01 => position.add_alarm(Position::ALARM_LOW_POWER),
        _ => {}
    }

    position.set(Position::KEY_ODOMETER, buf.read_unsigned_int()?);

    let status_a = buf.read_unsigned_byte()?;
    position.set(Position::KEY_IGNITION, !bits::check(status_a, 7));
    if !bits::check(status_a, 6) {
        position.add_alarm(Position::ALARM_OVERSPEED);
    }

    buf.read_unsigned_byte()?; // status b
    buf.read_unsigned_byte()?; // status c
    position.set(Position::KEY_SATELLITES, buf.read_unsigned_byte()?);
    position.set(Position::KEY_BATTERY, buf.read_unsigned_byte()? as f64 / 10.0);
    position.set(Position::KEY_POWER, buf.read_unsigned_short()? as f64 / 10.0);
    buf.read_unsigned_byte()?; // speed limit
    position.set_speed(units::knots_from_kph(buf.read_unsigned_byte()? as f64));
    buf.read_unsigned_byte()?; // sensor speed
    buf.read_unsigned_byte()?; // reserved
    buf.read_unsigned_byte()?; // reserved

    while buf.readable_bytes() > 4 {
        let extended_length = buf.read_unsigned_short()?;
        let extended_type = buf.read_unsigned_short()?;
        match extended_type {
            0x0001 => position.set(Position::KEY_ICCID, text::decode_latin1(&buf.read_bytes(20)?)),
            0x0002 => {
                let status_d = buf.read_unsigned_byte()?;
                position.add_alarm(bits::check(status_d, 5).then_some(Position::ALARM_REMOVING));
                position.add_alarm(bits::check(status_d, 4).then_some(Position::ALARM_TAMPERING));
                buf.read_unsigned_byte()?; // run mode
                buf.read_unsigned_byte()?; // reserved
            }
            _ => buf.skip_bytes(extended_length - 2)?,
        }
    }
    Ok(())
}

impl ProtocolDecoder for NiotDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;

        buf.skip_bytes(2)?; // header
        let kind = buf.read_unsigned_byte()?;
        buf.read_unsigned_short()?; // length

        let id = buf.read_hex(8)?;
        let imei = java::substring_from(&id, 1)?;

        let checksum = buf.get_byte(buf.writer_index() - 2)?;
        send_response(ctx, kind, checksum)?;

        if kind != MSG_POSITION_DATA {
            return Ok(None);
        }
        let Some(session) = ctx.device_session(&[imei])? else { return Ok(None) };
        let mut position = ctx.new_position(&session);
        decode_position(&mut buf, &mut position)?;
        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("niot", |pipeline, class, _args| match class {
    "NiotProtocolDecoder" => {
        pipeline.decoder(NiotDecoder);
    }
    other => panic!("{other}"),
});
