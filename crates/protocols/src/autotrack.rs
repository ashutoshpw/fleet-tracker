// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2018 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("autotrack").tcp(|pipeline, _config| {
        pipeline
            .frame(LengthFieldBasedFrameDecoder::with_adjustment(MAX_FRAME_LENGTH, 5, 2, 2, 0).little_endian())
            .decoder(AutoTrackDecoder);
    })
}

const MSG_LOGIN_REQUEST: i32 = 51;
const MSG_LOGIN_CONFIRM: i32 = 101;
const MSG_TELEMETRY_1: i32 = 52;
const MSG_TELEMETRY_2: i32 = 66;
const MSG_TELEMETRY_3: i32 = 67;
const MSG_TELEMETRY_CONFIRM: i32 = 123;

const SYNC: i32 = 0xF1F1F1F1_u32 as i32;

/// Device time counts from 2002-01-01.
const EPOCH_MILLIS: i64 = 1009843200000;

struct AutoTrackDecoder;

impl ProtocolDecoder for AutoTrackDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;

        buf.skip_bytes(4)?; // sync
        let kind = buf.read_unsigned_byte()?;
        buf.read_unsigned_short_le()?; // length

        match kind {
            MSG_LOGIN_REQUEST => {
                let imei = buf.read_slice(8)?;
                if ctx.device_session(&[&imei.hex_dump()])?.is_none() {
                    return Ok(None);
                }
                let fuel_const = buf.read_unsigned_short_le()?;
                let trip_const = buf.read_unsigned_short_le()?;
                let mut response = ByteBuf::new();
                response
                    .write_int(SYNC)
                    .write_byte(MSG_LOGIN_CONFIRM)
                    .write_short_le(12) // length
                    .write_buf(&imei)
                    .write_short_le(fuel_const)
                    .write_short_le(trip_const);
                send_with_checksum(ctx, response);
                Ok(None)
            }
            MSG_TELEMETRY_1 | MSG_TELEMETRY_2 | MSG_TELEMETRY_3 => {
                let Some(session) = ctx.existing_session()? else { return Ok(None) };
                decode_telemetry(ctx, &session, &mut buf).map(|position| Some(vec![position]))
            }
            _ => Ok(None),
        }
    }
}

fn send_with_checksum(ctx: &mut Context, mut response: ByteBuf) {
    let crc = checksum::crc16(checksum::CRC16_XMODEM, response.as_slice());
    response.write_short(crc);
    ctx.write(response);
}

fn decode_telemetry(ctx: &mut Context, session: &DeviceSession, buf: &mut ByteBuf) -> Result<Position> {
    let mut position = ctx.new_position(session);

    position.set_time(Date::new(EPOCH_MILLIS + buf.read_unsigned_int_le()? * 1000));
    position.set_latitude(buf.read_int_le()? as f64 / 10000000.0)?;
    position.set_longitude(buf.read_int_le()? as f64 / 10000000.0)?;

    position.set(Position::KEY_ODOMETER, buf.read_unsigned_int_le()?);
    position.set(Position::KEY_FUEL_USED, buf.read_unsigned_int_le()?);

    position.set_speed(units::knots_from_kph(buf.read_unsigned_short_le()? as f64));
    buf.read_unsigned_short_le()?; // max speed

    position.set(Position::KEY_INPUT, buf.read_unsigned_short_le()?);
    buf.read_unsigned_int_le()?; // di 3 count
    buf.read_unsigned_int_le()?; // di 4 count

    for i in 1..=5 {
        position.set(format!("{}{i}", Position::PREFIX_ADC), buf.read_unsigned_short_le()?);
    }

    position.set_course(buf.read_unsigned_short_le()? as f64);

    position.set(Position::KEY_STATUS, buf.read_unsigned_short_le()?);
    position.set(Position::KEY_EVENT, buf.read_unsigned_short_le()?);
    position.set(Position::KEY_DRIVER_UNIQUE_ID, buf.read_long_le()?);

    let index = buf.read_unsigned_short_le()?;

    buf.read_unsigned_short_le()?; // checksum

    let mut response = ByteBuf::new();
    response
        .write_int(SYNC)
        .write_byte(MSG_TELEMETRY_CONFIRM)
        .write_short_le(2) // length
        .write_short_le(index);
    send_with_checksum(ctx, response);

    Ok(position)
}

fleet_core::protocol_test!("autotrack", |pipeline, class, _args| match class {
    "AutoTrackProtocolDecoder" => {
        pipeline.decoder(AutoTrackDecoder);
    }
    other => panic!("{other}"),
});
