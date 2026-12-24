// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2017 - 2024 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("dmt").tcp(|pipeline, _config| {
        pipeline.frame(LengthFieldBasedFrameDecoder::new(MAX_FRAME_LENGTH, 3, 2).little_endian()).decoder(DmtDecoder);
    })
}

const MSG_HELLO: i32 = 0x00;
const MSG_HELLO_RESPONSE: i32 = 0x01;
const MSG_DATA_RECORD: i32 = 0x04;
const MSG_COMMIT: i32 = 0x05;
const MSG_COMMIT_RESPONSE: i32 = 0x06;
const MSG_DATA_RECORD_64: i32 = 0x10;

const MSG_CANNED_REQUEST_1: i32 = 0x14;
const MSG_CANNED_RESPONSE_1: i32 = 0x15;
const MSG_CANNED_REQUEST_2: i32 = 0x22;
const MSG_CANNED_RESPONSE_2: i32 = 0x23;

/// 1 January 2013, in milliseconds.
const EPOCH: i64 = 1356998400000;

struct DmtDecoder;

fn send_response(ctx: &mut Context, kind: i32, content: &ByteBuf) {
    let mut response = ByteBuf::new();
    response
        .write_byte(0x02) // header
        .write_byte(0x55) // header
        .write_byte(kind)
        .write_short_le(content.readable_bytes())
        .write_buf(content);
    ctx.write(response);
}

fn decode_fixed_64(ctx: &mut Context, buf: &mut ByteBuf) -> Decoded {
    let Some(session) = ctx.existing_session()? else { return Ok(None) };

    let mut positions = Vec::new();

    while buf.readable_bytes() >= 64 {
        let mut position = ctx.new_position(&session);

        buf.read_byte()?; // type

        position.set(Position::KEY_INDEX, buf.read_unsigned_int_le()?);

        let time = buf.read_unsigned_int_le()?;
        let builder = DateBuilder::new()
            .set_year((2000 + (time & 0x3F)) as i32)
            .set_month((time >> 6) as i32 & 0xF)
            .set_day((time >> 10) as i32 & 0x1F)
            .set_hour((time >> 15) as i32 & 0x1F)
            .set_minute((time >> 20) as i32 & 0x3F)
            .set_second((time >> 26) as i32 & 0x3F);
        position.set_time(builder.get_date());

        position.set_longitude(buf.read_int_le()? as f64 / 10000000.0)?;
        position.set_latitude(buf.read_int_le()? as f64 / 10000000.0)?;
        position.set_speed(units::knots_from_cps(buf.read_unsigned_short_le()? as f64));
        position.set_course((buf.read_unsigned_byte()? * 2) as f64);
        position.set_altitude(buf.read_short_le()? as f64);

        buf.read_unsigned_short_le()?; // position accuracy
        buf.read_unsigned_byte()?; // speed accuracy

        position.set(Position::KEY_EVENT, buf.read_unsigned_byte()?);

        position.set_valid(bits::check(buf.read_byte()?, 0));

        position.set(Position::KEY_INPUT, buf.read_unsigned_int_le()?);
        position.set(Position::KEY_OUTPUT, buf.read_unsigned_short_le()?);

        for i in 1..=5 {
            position.set(format!("{}{i}", Position::PREFIX_ADC), buf.read_short_le()?);
        }

        position.set(Position::KEY_DEVICE_TEMP, buf.read_byte()?);

        buf.read_short_le()?; // accelerometer x
        buf.read_short_le()?; // accelerometer y
        buf.read_short_le()?; // accelerometer z

        buf.skip_bytes(8)?; // device id

        position.set(Position::KEY_PDOP, buf.read_unsigned_short_le()? as f64 / 100.0);

        buf.skip_bytes(2)?; // reserved

        buf.read_unsigned_short_le()?; // checksum

        positions.push(position);
    }

    Ok(Some(positions))
}

fn read_date(buf: &mut ByteBuf) -> Result<Date> {
    Ok(Date::new(EPOCH + buf.read_unsigned_int_le()? * 1000))
}

fn decode_field(position: &mut Position, buf: &mut ByteBuf, id: i32, length: i32, end: i32) -> Result<()> {
    match id {
        0 => {
            position.set_fix_time(read_date(buf)?);
            position.set_latitude(buf.read_int_le()? as f64 / 10000000.0)?;
            position.set_longitude(buf.read_int_le()? as f64 / 10000000.0)?;
            position.set_altitude(buf.read_short_le()? as f64);
            position.set_speed(units::knots_from_cps(buf.read_unsigned_short_le()? as f64));

            buf.read_unsigned_byte()?; // speed accuracy

            position.set_course((buf.read_unsigned_byte()? * 2) as f64);

            position.set(Position::KEY_PDOP, buf.read_unsigned_byte()? as f64 / 10.0);

            position.set_accuracy(buf.read_unsigned_byte()? as f64);
            position.set_valid(buf.read_unsigned_byte()? != 0);
        }
        2 => {
            let input = buf.read_int_le()?;
            let output = buf.read_unsigned_short_le()?;
            let status = buf.read_unsigned_short_le()?;

            position.set(Position::KEY_IGNITION, bits::check(input, 0));

            if !bits::check(status, 1) {
                position.add_alarm(Position::ALARM_LOW_BATTERY);
            } else if bits::check(status, 6) {
                position.add_alarm(Position::ALARM_TAMPERING);
            }

            position.set(Position::KEY_INPUT, input);
            position.set(Position::KEY_OUTPUT, output);
            position.set(Position::KEY_STATUS, status);
        }
        3 => {
            let driver_id = match buf.read_unsigned_byte()? {
                1 => Some(buf.read_slice(5)?.hex_dump()),
                2 => Some(buf.read_slice(6)?.hex_dump()),
                3 => Some(buf.read_string(4)?),
                4 => Some(buf.read_string(5)?),
                5 | 6 => Some(buf.read_string(length - 1)?),
                7 => Some(buf.read_slice(length - 1)?.hex_dump()),
                _ => None,
            };
            position.set(Position::KEY_DRIVER_UNIQUE_ID, driver_id);
        }
        6 => {
            while buf.reader_index() < end {
                match buf.read_unsigned_byte()? {
                    1 => position.set(Position::KEY_BATTERY, buf.read_unsigned_short_le()? as f64 / 1000.0),
                    2 => position.set(Position::KEY_POWER, buf.read_unsigned_short_le()? as f64 / 100.0),
                    3 => position.set(Position::KEY_DEVICE_TEMP, buf.read_short_le()? as f64 / 100.0),
                    4 => position.set(Position::KEY_RSSI, buf.read_unsigned_short_le()?),
                    5 => position.set("solarPower", buf.read_unsigned_short_le()? as f64 / 1000.0),
                    number => {
                        position.set(format!("{}{number}", Position::PREFIX_IO), buf.read_unsigned_short_le()?);
                    }
                }
            }
        }
        26 => {
            position.set(Position::KEY_ODOMETER_TRIP, buf.read_unsigned_int_le()?);
            position.set("tripHours", buf.read_unsigned_int_le()? * 1000);
        }
        27 => {
            position.set(Position::KEY_ODOMETER, buf.read_unsigned_int_le()?);
            position.set(Position::KEY_HOURS, buf.read_unsigned_int_le()? * 1000);
        }
        _ => {}
    }
    Ok(())
}

fn decode_standard(ctx: &mut Context, buf: &mut ByteBuf) -> Decoded {
    let Some(session) = ctx.existing_session()? else { return Ok(None) };

    let mut positions = Vec::new();

    while buf.is_readable() {
        let record_end = buf.reader_index() + buf.read_unsigned_short_le()?;

        let mut position = ctx.new_position(&session);

        position.set(Position::KEY_INDEX, buf.read_unsigned_int_le()?);

        position.set_device_time(read_date(buf)?);

        let event = buf.read_unsigned_byte()?;
        position.add_alarm(decode_alarm(event));
        position.set(Position::KEY_EVENT, event);

        while buf.reader_index() < record_end {
            let field_id = buf.read_unsigned_byte()?;
            let field_length = buf.read_unsigned_byte()?;
            // Java takes the reader index before it reads the long form of the length.
            let field_end =
                buf.reader_index() + if field_length == 255 { buf.read_unsigned_short_le()? } else { field_length };

            decode_field(&mut position, buf, field_id, field_length, field_end)?;

            buf.set_reader_index(field_end)?;
        }

        if position.fix_time.is_none() {
            let time = position.device_time;
            ctx.last_location(&mut position, time);
        }

        positions.push(position);
    }

    Ok(Some(positions))
}

fn decode_alarm(value: i32) -> Option<&'static str> {
    Some(match value {
        12 => Position::ALARM_BRAKING,
        13 => Position::ALARM_ACCELERATION,
        14 => Position::ALARM_CORNERING,
        18 => Position::ALARM_OVERSPEED,
        20 => Position::ALARM_TOW,
        23 => Position::ALARM_ACCIDENT,
        29 => Position::ALARM_TAMPERING,
        44 => Position::ALARM_GEOFENCE_ENTER,
        45 => Position::ALARM_GEOFENCE_EXIT,
        _ => return None,
    })
}

impl ProtocolDecoder for DmtDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;

        buf.skip_bytes(2)?; // header

        let kind = buf.read_unsigned_byte()?;
        let length = buf.read_unsigned_short_le()?;

        let mut response = ByteBuf::new();
        match kind {
            MSG_HELLO => {
                buf.read_unsigned_int_le()?; // device serial number

                let session = ctx.device_session(&[&buf.read_string(15)?])?;

                if length == 51 {
                    response.write_byte(0).write_int_le(0); // reserved
                } else {
                    response
                        .write_int_le(((Date::now().millis() - EPOCH) / 1000) as i32)
                        .write_int_le(if session.is_some() { 0 } else { 1 }); // flags
                }

                send_response(ctx, MSG_HELLO_RESPONSE, &response);
            }
            MSG_COMMIT => {
                response.write_byte(1); // flags (success)
                send_response(ctx, MSG_COMMIT_RESPONSE, &response);
            }
            MSG_CANNED_REQUEST_1 => {
                response.write_zero(12);
                send_response(ctx, MSG_CANNED_RESPONSE_1, &response);
            }
            MSG_CANNED_REQUEST_2 => send_response(ctx, MSG_CANNED_RESPONSE_2, &response),
            MSG_DATA_RECORD_64 => return decode_fixed_64(ctx, &mut buf),
            MSG_DATA_RECORD => return decode_standard(ctx, &mut buf),
            _ => {}
        }

        Ok(None)
    }
}

fleet_core::protocol_test!("dmt", |pipeline, class, _args| match class {
    "DmtProtocolDecoder" => {
        pipeline.decoder(DmtDecoder);
    }
    other => panic!("{other}"),
});
