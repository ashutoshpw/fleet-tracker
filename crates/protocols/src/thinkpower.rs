// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2021 - 2022 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("thinkpower").tcp(|pipeline, _config| {
        pipeline
            .frame(LengthFieldBasedFrameDecoder::with_adjustment(MAX_FRAME_LENGTH, 2, 2, 2, 0))
            .decoder(ThinkPowerDecoder);
    })
}

const MSG_LOGIN_REQUEST: i32 = 0x01;
const MSG_LOGIN_RESPONSE: i32 = 0x02;
const MSG_HEARTBEAT_REQUEST: i32 = 0x03;
const MSG_HEARTBEAT_RESPONSE: i32 = 0x04;
const MSG_RECORD_REPORT: i32 = 0x05;
const MSG_RECORD_RESPONSE: i32 = 0x06;

struct ThinkPowerDecoder;

fn send_response(ctx: &mut Context, kind: i32, index: i32, content: &[u8]) {
    let mut response = ByteBuf::new();
    response.write_byte(kind).write_byte(index).write_short(content.len() as i32).write_bytes(content);
    let checksum = checksum::crc16(checksum::CRC16_CCITT_FALSE, response.as_slice());
    response.write_short(checksum);
    ctx.write(response);
}

fn decode_value(position: &mut Position, kind: i32, buf: &mut ByteBuf) -> Result<()> {
    match kind {
        0x01 => {
            position.set_valid(true);
            position.set_latitude(buf.read_signed_magnitude_int()? as f64 / 10000000.0)?;
            position.set_longitude(buf.read_signed_magnitude_int()? as f64 / 10000000.0)?;
            position.set_speed(units::knots_from_kph(buf.read_unsigned_short()? as f64 / 10.0));
            position.set_course(buf.read_unsigned_short()? as f64 / 100.0);
        }
        0x02 => position.set_valid(buf.read_unsigned_byte()? > 0),
        0x03 => buf.skip_bytes(3)?,        // geofence
        0x06..=0x08 => buf.skip_bytes(2)?, // g-sensor x/y/z
        0x09 | 0x0A => buf.skip_bytes(1)?, // collision alarm, drop alarm
        0x16 | 0x18 => buf.skip_bytes(2)?, // temperature, high temperature
        0x17 | 0x19 => buf.skip_bytes(1)?, // humidity, high humidity
        0x12 => position.set(Position::KEY_BATTERY, buf.read_unsigned_short()? as f64 / 10.0),
        0x10 | 0x13 | 0x50 | 0x51 => {
            let alarm = match kind {
                0x10 => Position::ALARM_SOS,
                0x13 => Position::ALARM_LOW_BATTERY,
                0x50 => Position::ALARM_REMOVING,
                _ => Position::ALARM_TAMPERING,
            };
            let active = buf.read_unsigned_byte()? > 0;
            position.add_alarm(active.then_some(alarm));
        }
        _ => {}
    }
    Ok(())
}

impl ProtocolDecoder for ThinkPowerDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;

        let kind = buf.read_unsigned_byte()?;
        let index = buf.read_unsigned_byte()?;
        buf.read_unsigned_short()?; // length

        match kind {
            MSG_LOGIN_REQUEST => {
                buf.read_unsigned_byte()?; // protocol major version
                buf.read_unsigned_byte()?; // protocol minor version

                let length = buf.read_unsigned_byte()?;
                let id = text::decode_latin1(&buf.read_bytes(length)?);
                let known = ctx.device_session(&[&id])?.is_some();

                send_response(ctx, MSG_LOGIN_RESPONSE, index, &[if known { 0 } else { 4 }]);
            }
            MSG_HEARTBEAT_REQUEST => send_response(ctx, MSG_HEARTBEAT_RESPONSE, index, &[]),
            MSG_RECORD_REPORT => {
                let Some(session) = ctx.existing_session()? else { return Ok(None) };

                buf.read_unsigned_byte()?; // count

                let mut position = ctx.new_position(&session);

                position.set_time(Date::from_seconds(buf.read_unsigned_int()?));

                while buf.readable_bytes() > 2 {
                    let kind = buf.read_unsigned_byte()?;
                    decode_value(&mut position, kind, &mut buf)?;
                }

                send_response(ctx, MSG_RECORD_RESPONSE, index, &[]);

                return Ok(Some(vec![position]));
            }
            _ => {}
        }

        Ok(None)
    }
}

fleet_core::protocol_test!("thinkpower", |pipeline, class, _args| match class {
    "ThinkPowerProtocolDecoder" => {
        pipeline.decoder(ThinkPowerDecoder);
    }
    other => panic!("{other}"),
});
