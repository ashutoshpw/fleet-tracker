// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2013 - 2024 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("ruptela")
        .data_commands(&[
            Command::TYPE_CUSTOM,
            Command::TYPE_ENGINE_STOP,
            Command::TYPE_ENGINE_RESUME,
            Command::TYPE_REQUEST_PHOTO,
            Command::TYPE_CONFIGURATION,
            Command::TYPE_GET_VERSION,
            Command::TYPE_FIRMWARE_UPDATE,
            Command::TYPE_OUTPUT_CONTROL,
            Command::TYPE_SET_CONNECTION,
            Command::TYPE_SET_ODOMETER,
        ])
        .tcp(|pipeline, _config| {
            pipeline
                .frame(LengthFieldBasedFrameDecoder::with_adjustment(MAX_FRAME_LENGTH, 0, 2, 2, 0))
                .encoder(RuptelaEncoder)
                .decoder(RuptelaDecoder);
        })
}

const MSG_RECORDS: i32 = 1;
const MSG_DEVICE_CONFIGURATION: i32 = 2;
const MSG_DEVICE_VERSION: i32 = 3;
const MSG_FIRMWARE_UPDATE: i32 = 4;
const MSG_SET_CONNECTION: i32 = 5;
const MSG_SET_ODOMETER: i32 = 6;
const MSG_SMS_VIA_GPRS_RESPONSE: i32 = 7;
const MSG_SMS_VIA_GPRS: i32 = 8;
const MSG_DTCS: i32 = 9;
const MSG_IDENTIFICATION: i32 = 15;
const MSG_HEARTBEAT: i32 = 16;
const MSG_SET_IO: i32 = 17;
const MSG_FILES: i32 = 37;
const MSG_EXTENDED_RECORDS: i32 = 68;

struct RuptelaDecoder;

fn read_value(buf: &mut ByteBuf, length: i32, signed: bool) -> Result<i64> {
    Ok(match (length, signed) {
        (1, true) => buf.read_byte()? as i64,
        (1, false) => buf.read_unsigned_byte()? as i64,
        (2, true) => buf.read_short()? as i64,
        (2, false) => buf.read_unsigned_short()? as i64,
        (4, true) => buf.read_int()? as i64,
        (4, false) => buf.read_unsigned_int()?,
        _ => buf.read_long()?,
    })
}

/// Java `position.removeLong(key)`.
fn remove_long(position: &mut Position, key: &str) -> Option<i64> {
    position.remove_attribute(key).and_then(|value| value.as_i64())
}

fn decode_driver(position: &mut Position, key1: &str, key2: &str) {
    let part1 = remove_long(position, key1);
    let part2 = remove_long(position, key2);
    if let (Some(part1), Some(part2)) = (part1, part2) {
        let mut driver_id = ByteBuf::new();
        driver_id.write_long(part1).write_long(part2);
        position.set(Position::KEY_DRIVER_UNIQUE_ID, driver_id.to_ascii());
    }
}

fn decode_parameter(position: &mut Position, id: i32, buf: &mut ByteBuf, length: i32) -> Result<()> {
    if id == 34 {
        position.set(Position::KEY_DRIVER_UNIQUE_ID, buf.read_hex(length)?);
        return Ok(());
    }

    let signed = matches!(id, 32 | 74 | 78..=80);
    let value = read_value(buf, length, signed)?;
    match id {
        2..=5 => position.set(format!("{}{}", Position::PREFIX_IN, id - 1), value),
        13 | 173 => position.set(Position::KEY_MOTION, value > 0),
        20 => position.set(format!("{}3", Position::PREFIX_ADC), value),
        21 => position.set(format!("{}4", Position::PREFIX_ADC), value),
        22 => position.set(format!("{}1", Position::PREFIX_ADC), value),
        23 => position.set(format!("{}2", Position::PREFIX_ADC), value),
        29 => position.set(Position::KEY_POWER, value as f64 / 1000.0),
        30 => position.set(Position::KEY_BATTERY, value as f64 / 1000.0),
        32 => position.set(Position::KEY_DEVICE_TEMP, value),
        39 => position.set(Position::KEY_ENGINE_LOAD, value),
        65 => position.set(Position::KEY_ODOMETER, value),
        74 => position.set(format!("{}3", Position::PREFIX_TEMP), value as f64 / 10.0),
        78..=80 => position.set(format!("{}{}", Position::PREFIX_TEMP, id - 78), value as f64 / 10.0),
        88 => position.add_alarm((value > 0).then_some(Position::ALARM_JAMMING)),
        94 => position.set(Position::KEY_RPM, value as f64 * 0.25),
        95 => position.set(Position::KEY_OBD_SPEED, value),
        98 => position.set(Position::KEY_FUEL, value.wrapping_mul(100) as f64 / 255.0),
        100 => position.set(Position::KEY_FUEL_CONSUMPTION, value as f64 / 20.0),
        134 => position.add_alarm((value > 0).then_some(Position::ALARM_BRAKING)),
        136 => position.add_alarm((value > 0).then_some(Position::ALARM_ACCELERATION)),
        150 => position.set(Position::KEY_OPERATOR, value),
        163 => position.set(Position::KEY_ODOMETER, value.wrapping_mul(5)),
        164 => position.set(Position::KEY_ODOMETER_TRIP, value.wrapping_mul(5)),
        165 => position.set(Position::KEY_OBD_SPEED, value as f64 / 256.0),
        166 | 197 => position.set(Position::KEY_RPM, value as f64 * 0.125),
        170 => position.set(Position::KEY_CHARGE, value > 0),
        205 => position.set(Position::KEY_FUEL, value),
        207 => position.set(Position::KEY_FUEL_LEVEL, value as f64 * 0.4),
        208 => position.set(Position::KEY_FUEL_USED, value as f64 * 0.5),
        251 | 409 => position.set(Position::KEY_IGNITION, value > 0),
        410 => position.add_alarm((value > 0).then_some(Position::ALARM_TOW)),
        411 => position.add_alarm((value > 0).then_some(Position::ALARM_ACCIDENT)),
        415 => position.add_alarm((value == 0).then_some(Position::ALARM_GPS_ANTENNA_CUT)),
        645 => position.set(Position::KEY_OBD_ODOMETER, value.wrapping_mul(1000)),
        758 => position.add_alarm((value == 1).then_some(Position::ALARM_TAMPERING)),
        _ => position.set(format!("{}{id}", Position::PREFIX_IO), value),
    }
    Ok(())
}

fn decode_command_response(ctx: &Context, session: &SessionRef, kind: i32, buf: &mut ByteBuf) -> Decoded {
    let mut position = ctx.new_position(session);

    ctx.last_location(&mut position, None);

    position.set(Position::KEY_TYPE, kind);

    match kind {
        MSG_DEVICE_CONFIGURATION | MSG_DEVICE_VERSION | MSG_FIRMWARE_UPDATE | MSG_SMS_VIA_GPRS_RESPONSE => {
            let text = buf.get_string(buf.reader_index(), buf.readable_bytes() - 2)?;
            position.set(Position::KEY_RESULT, text.trim_matches(|c: char| c <= ' '));
        }
        MSG_SET_IO => position.set(Position::KEY_RESULT, buf.read_unsigned_byte()?.to_string()),
        _ => return Ok(None),
    }
    Ok(Some(vec![position]))
}

fn decode_records(ctx: &mut Context, session: &SessionRef, buf: &mut ByteBuf, extended: bool) -> Decoded {
    let mut positions: Vec<Position> = Vec::new();
    let read_id = |buf: &mut ByteBuf| if extended { buf.read_unsigned_short() } else { buf.read_unsigned_byte() };

    buf.read_unsigned_byte()?; // records left
    let count = buf.read_unsigned_byte()?;

    for _ in 0..count {
        let mut position = ctx.new_position(session);

        position.set_time(Date::from_seconds(buf.read_unsigned_int()?));
        buf.read_unsigned_byte()?; // timestamp extension

        if extended {
            let record_extension = buf.read_unsigned_byte()?;
            let merge_record_count = bits::from(record_extension, 4);
            let current_record = bits::to(record_extension, 4);

            if current_record > 0 && current_record <= merge_record_count {
                match positions.pop() {
                    Some(previous) => position = previous,
                    None => ctx.last_location(&mut position, None),
                }
            }
        }

        buf.read_unsigned_byte()?; // priority (reserved)

        let longitude = buf.read_int()?;
        let latitude = buf.read_int()?;
        if longitude > i32::MIN && latitude > i32::MIN {
            position.set_valid(true);
            position.set_longitude(longitude as f64 / 10000000.0)?;
            position.set_latitude(latitude as f64 / 10000000.0)?;
            position.set_altitude(buf.read_unsigned_short()? as f64 / 10.0);
            position.set_course(buf.read_unsigned_short()? as f64 / 100.0);
            position.set(Position::KEY_SATELLITES, buf.read_unsigned_byte()?);
            position.set_speed(units::knots_from_kph(buf.read_unsigned_short()? as f64));
            position.set(Position::KEY_HDOP, buf.read_unsigned_byte()? as f64 / 10.0);
        } else {
            buf.skip_bytes(8)?;
            ctx.last_location(&mut position, None);
        }

        position.set(Position::KEY_EVENT, read_id(buf)?);

        for length in [1, 2, 4, 8] {
            let value_count = buf.read_unsigned_byte()?;
            for _ in 0..value_count {
                let id = read_id(buf)?;
                decode_parameter(&mut position, id, buf, length)?;
            }
        }

        decode_driver(&mut position, "io126", "io127"); // can driver
        decode_driver(&mut position, "io155", "io156"); // tco driver

        let tag_id_part1 = remove_long(&mut position, "io760");
        let tag_id_part2 = remove_long(&mut position, "io761");
        if let (Some(part1), Some(part2)) = (tag_id_part1, tag_id_part2) {
            position.set("tagId", format!("{part1:x}{part2:x}"));
        }

        positions.push(position);
    }

    ctx.write(ByteBuf::from([0x00, 0x02, 0x64, 0x01, 0x13, 0xbc]));

    Ok(Some(positions))
}

fn decode_dtcs(ctx: &mut Context, session: &SessionRef, buf: &mut ByteBuf) -> Decoded {
    let mut positions = Vec::new();

    let count = buf.read_unsigned_byte()?;

    for _ in 0..count {
        let mut position = ctx.new_position(session);

        buf.read_unsigned_byte()?; // reserved

        position.set_time(Date::from_seconds(buf.read_unsigned_int()?));

        position.set_valid(true);
        position.set_longitude(buf.read_int()? as f64 / 10000000.0)?;
        position.set_latitude(buf.read_int()? as f64 / 10000000.0)?;

        if buf.read_unsigned_byte()? == 2 {
            position.set(Position::KEY_ARCHIVE, true);
        }

        position.set(Position::KEY_DTCS, buf.read_string(5)?);

        positions.push(position);
    }

    ctx.write(ByteBuf::from([0x00, 0x02, 0x6d, 0x01, 0xc4, 0xa4]));

    Ok(Some(positions))
}

fn decode_file(ctx: &mut Context, session: &SessionRef, imei: &str, buf: &mut ByteBuf) -> Decoded {
    let subtype = buf.read_unsigned_byte()?;
    let source = buf.read_unsigned_byte()?;

    if subtype != 2 {
        return Ok(None);
    }

    let filename = buf.read_slice(8)?;
    let total = buf.read_unsigned_short()?;
    let current = buf.read_unsigned_short()?;
    if ctx.media_buffer().is_none() {
        ctx.new_media_buffer();
    }
    let data = buf.read_bytes(buf.readable_bytes() - 2)?;
    ctx.append_media(&data)?;
    if current < total - 1 {
        let mut content = ByteBuf::new();
        content.write_byte(subtype).write_byte(source).write_buf(&filename).write_short(current + 1);
        ctx.write(encode_content(MSG_FILES, &content)?);
        Ok(None)
    } else {
        let mut position = ctx.new_position(session);
        ctx.last_location(&mut position, None);
        position.set(Position::KEY_IMAGE, ctx.write_media_buffer(imei, "jpg")?);
        Ok(Some(vec![position]))
    }
}

impl ProtocolDecoder for RuptelaDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;

        buf.read_unsigned_short()?; // data length

        let imei = format!("{:015}", buf.read_long()?);
        let Some(session) = ctx.device_session(&[&imei])? else { return Ok(None) };

        let kind = buf.read_unsigned_byte()?;

        match kind {
            MSG_RECORDS | MSG_EXTENDED_RECORDS => decode_records(ctx, &session, &mut buf, kind == MSG_EXTENDED_RECORDS),
            MSG_DTCS => decode_dtcs(ctx, &session, &mut buf),
            MSG_FILES => decode_file(ctx, &session, &imei, &mut buf),
            MSG_IDENTIFICATION | MSG_HEARTBEAT => {
                ctx.write(encode_content(kind, &ByteBuf::from([1]))?);
                Ok(None)
            }
            _ => decode_command_response(ctx, &session, kind, &mut buf),
        }
    }
}

struct RuptelaEncoder;

fn encode_content(kind: i32, content: &ByteBuf) -> Result<ByteBuf> {
    let mut buf = ByteBuf::new();
    buf.write_short(1 + content.readable_bytes()).write_byte(100 + kind).write_buf(content);
    let checksum = checksum::crc16(checksum::CRC16_KERMIT, buf.bytes(2, buf.writer_index() - 2)?);
    buf.write_short(checksum);
    Ok(buf)
}

impl ProtocolEncoder for RuptelaEncoder {
    fn encode(&mut self, _ctx: &mut Context, command: &mut Command) -> Result<Option<Message>> {
        let mut content = ByteBuf::new();
        let kind = match command.kind.as_str() {
            Command::TYPE_CUSTOM => {
                let data = command.get_string(Command::KEY_DATA).context("command has no data")?;
                if crate::teltonika::is_hex(&data) {
                    content.write_bytes(&data::parse_hex(&data)?);
                    return Ok(Some(content.into()));
                }
                content.write_string(&data);
                MSG_SMS_VIA_GPRS
            }
            Command::TYPE_ENGINE_STOP => {
                content.write_string("pass immobilizer 10");
                MSG_SMS_VIA_GPRS
            }
            Command::TYPE_ENGINE_RESUME => {
                content.write_string("pass resetimmob");
                MSG_SMS_VIA_GPRS
            }
            Command::TYPE_REQUEST_PHOTO => {
                content
                    .write_byte(1) // sub-command
                    .write_byte(0) // source
                    .write_int(0) // start timestamp
                    .write_int(i32::MAX); // end timestamp
                MSG_FILES
            }
            Command::TYPE_CONFIGURATION => {
                content.write_string(&command.get_string_or(Command::KEY_DATA, "null")).write_string("\r\n");
                MSG_DEVICE_CONFIGURATION
            }
            Command::TYPE_GET_VERSION => MSG_DEVICE_VERSION,
            Command::TYPE_FIRMWARE_UPDATE => {
                content.write_string("|FU_STRT*\r\n");
                MSG_FIRMWARE_UPDATE
            }
            Command::TYPE_OUTPUT_CONTROL => {
                content.write_int(command.get_i32(Command::KEY_INDEX)?).write_int(command.get_i32(Command::KEY_DATA)?);
                MSG_SET_IO
            }
            Command::TYPE_SET_CONNECTION => {
                let server = command.get_string_or(Command::KEY_SERVER, "null");
                content.write_string(&format!("{server},{},TCP", command.get_i32(Command::KEY_PORT)?));
                MSG_SET_CONNECTION
            }
            Command::TYPE_SET_ODOMETER => {
                content.write_int(command.get_i32(Command::KEY_DATA)?);
                MSG_SET_ODOMETER
            }
            _ => return Ok(None),
        };
        Ok(Some(encode_content(kind, &content)?.into()))
    }
}

fleet_core::protocol_test!("ruptela", |pipeline, class, _args| match class {
    "RuptelaProtocolDecoder" => {
        pipeline.decoder(RuptelaDecoder);
    }
    "RuptelaProtocolEncoder" => {
        pipeline.encoder(RuptelaEncoder);
    }
    other => panic!("{other}"),
});
