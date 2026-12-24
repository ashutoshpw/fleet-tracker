// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2022 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("thuraya").tcp(|pipeline, _config| {
        pipeline
            .frame(LengthFieldBasedFrameDecoder::with_adjustment(MAX_FRAME_LENGTH, 2, 2, -4, 0))
            .decoder(ThurayaDecoder);
    })
}

const MSG_EVENT: i32 = 0x5101;
const MSG_PERIODIC_REPORT: i32 = 0x7101;
const MSG_ACK: i32 = 0x9901;

/// Two's complement of the sum of signed bytes.
fn checksum(bytes: &[u8]) -> i32 {
    -bytes.iter().map(|&byte| byte as i8 as i32).sum::<i32>()
}

fn send_response(ctx: &mut Context, id: i64, kind: i32) {
    let mut response = ByteBuf::from("#T");
    response
        .write_short(15) // length
        .write_short(MSG_ACK)
        .write_int(id as i32)
        .write_short(kind)
        .write_short(1); // server ok
    response.write_short(checksum(response.as_slice()));
    ctx.write(response);
}

fn decode_location(buf: &mut ByteBuf, position: &mut Position) -> Result<()> {
    position.set_valid(true);

    let date = buf.read_int()?;
    let time = buf.read_int()?;
    let date_builder = DateBuilder::new().set_date(date / 100 / 100, date / 100 % 100, date % 100).set_time(
        time / 100 / 100,
        time / 100 % 100,
        time % 100,
    );
    position.set_time(date_builder.get_date());

    position.set_longitude(buf.read_int()? as f64 / 1000000.0)?;
    position.set_latitude(buf.read_int()? as f64 / 1000000.0)?;

    let data = buf.read_unsigned_short()?;
    match bits::from(data, 12) {
        1 => position.set(Position::KEY_IGNITION, true),
        2 => position.set(Position::KEY_IGNITION, false),
        _ => {}
    }

    position.set_course(bits::to(data, 12) as f64);
    position.set_speed(buf.read_short()? as f64);

    position.set(Position::KEY_RPM, buf.read_short()?);

    position.set("data", read_string(buf)?);
    Ok(())
}

fn decode_alarm(event: i32) -> Option<&'static str> {
    Some(match event {
        10 => Position::ALARM_VIBRATION,
        11 => Position::ALARM_OVERSPEED,
        12 => Position::ALARM_POWER_CUT,
        13 => Position::ALARM_LOW_BATTERY,
        18 => Position::ALARM_GPS_ANTENNA_CUT,
        20 => Position::ALARM_ACCELERATION,
        21 => Position::ALARM_BRAKING,
        _ => return None,
    })
}

/// Text that ends with a zero byte.
fn read_string(buf: &mut ByteBuf) -> Result<String> {
    let value = buf.read_string(buf.bytes_before(0))?;
    buf.read_unsigned_byte()?; // delimiter
    Ok(value)
}

struct ThurayaDecoder;

impl ProtocolDecoder for ThurayaDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;

        buf.skip_bytes(2)?; // service
        buf.read_unsigned_short()?; // length
        let kind = buf.read_unsigned_short()?;
        let id = buf.read_unsigned_int()?;

        send_response(ctx, id, kind);

        let Some(session) = ctx.device_session(&[&id.to_string()])? else { return Ok(None) };

        match kind {
            MSG_EVENT => {
                let mut position = ctx.new_position(&session);
                decode_location(&mut buf, &mut position)?;

                let event = buf.read_unsigned_byte()?;
                position.add_alarm(decode_alarm(event));
                position.set(Position::KEY_EVENT, event);
                position.set("eventData", read_string(&mut buf)?);

                Ok(Some(vec![position]))
            }
            MSG_PERIODIC_REPORT => {
                let mut positions = Vec::new();
                let count = buf.read_unsigned_byte()?;
                for _ in 0..count {
                    let mut position = ctx.new_position(&session);
                    decode_location(&mut buf, &mut position)?;
                    positions.push(position);
                }
                Ok(Some(positions))
            }
            _ => Ok(None),
        }
    }
}

fleet_core::protocol_test!("thuraya", |pipeline, class, _args| match class {
    "ThurayaProtocolDecoder" => {
        pipeline.decoder(ThurayaDecoder);
    }
    other => panic!("{other}"),
});
