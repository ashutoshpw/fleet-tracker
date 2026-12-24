// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("xexun3")
        .data_commands(&[
            Command::TYPE_CUSTOM,
            Command::TYPE_POSITION_PERIODIC,
            Command::TYPE_POWER_OFF,
            Command::TYPE_REBOOT_DEVICE,
        ])
        .tcp(|pipeline, _config| {
            pipeline
                .frame(LengthFieldBasedFrameDecoder::with_adjustment(MAX_FRAME_LENGTH, 1, 2, 3, 0))
                .decoder(Xexun3Decoder)
                .encoder(Xexun3Encoder);
        })
}

const MSG_DATA: i32 = 0x20;
const MSG_COMMAND: i32 = 0x21;

fn encode_content(kind: i32, index: i32, imei: &ByteBuf, content: &ByteBuf) -> Result<ByteBuf> {
    let length = 11 + content.readable_bytes();
    let mut buf = ByteBuf::new();
    buf.write_byte(0xFC) // start
        .write_short(length)
        .write_byte(0x03) // version
        .write_byte(kind)
        .write_byte(index)
        .write_bytes(imei.bytes(imei.reader_index(), 8)?)
        .write_buf(content);
    let checksum = checksum::crc16(checksum::CRC16_CCITT_FALSE, buf.bytes(3, length)?);
    buf.write_short(checksum).write_byte(0xCF); // end
    Ok(buf)
}

fn send_response(ctx: &mut Context, kind: i32, index: i32, imei: &ByteBuf) -> Result<()> {
    if ctx.has_channel() {
        let mut content = ByteBuf::new();
        content
            .write_byte(0) // result
            .write_int((Date::now().millis() / 1000) as i32);
        ctx.write(encode_content(kind, index, imei, &content)?);
    }
    Ok(())
}

fn decode_alarm(value: i32) -> Option<&'static str> {
    Some(match value {
        1 => Position::ALARM_SOS,
        2 => Position::ALARM_LOW_BATTERY,
        4 => Position::ALARM_REMOVING,
        5 => Position::ALARM_MOVEMENT,
        7 => Position::ALARM_FALL_DOWN,
        8 => Position::ALARM_ACCIDENT,
        11 => Position::ALARM_POWER_RESTORED,
        12 => Position::ALARM_POWER_CUT,
        13 => Position::ALARM_POWER_ON,
        14 => Position::ALARM_POWER_OFF,
        15 | 16 => Position::ALARM_DOOR,
        _ => return None,
    })
}

struct Xexun3Decoder;

impl ProtocolDecoder for Xexun3Decoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;

        buf.read_unsigned_byte()?; // header
        let length = buf.read_unsigned_short()?;
        buf.read_unsigned_byte()?; // version
        let kind = buf.read_unsigned_byte()?;
        let index = buf.read_unsigned_byte()?;
        let imei = buf.read_slice(8)?;

        let unique_id = imei.hex_dump();
        let Some(session) = ctx.device_session(&[java::substring_from(&unique_id, 1)?])? else { return Ok(None) };

        if kind == MSG_COMMAND {
            let mut position = ctx.new_position(&session);
            ctx.last_location(&mut position, None);
            position.set(Position::KEY_RESULT, buf.read_utf8(length - 11)?);
            return Ok(Some(vec![position]));
        }

        send_response(ctx, kind, index, &imei)?;
        if kind == MSG_DATA { decode_data(ctx, &session, &mut buf, length) } else { Ok(None) }
    }
}

fn read_date(buf: &mut ByteBuf) -> Result<Date> {
    Ok(Date::from_seconds(buf.read_unsigned_int()?))
}

/// Reads a location block. Returns whether it has coordinates.
fn decode_location(position: &mut Position, buf: &mut ByteBuf, end: i32) -> Result<bool> {
    position.set_time(read_date(buf)?);
    let latitude = buf.read_double()?;
    let longitude = buf.read_double()?;
    let has_location = latitude.is_finite() && longitude.is_finite();
    if has_location {
        position.set_valid(true);
        position.set_latitude(latitude)?;
        position.set_longitude(longitude)?;
    }
    position.set_altitude(buf.read_float()? as f64);
    buf.read_unsigned_byte()?; // ephemeris
    position.set(Position::KEY_SATELLITES, buf.read_unsigned_byte()?);
    buf.read_unsigned_byte()?; // signal
    position.set_speed(units::knots_from_kph(buf.read_unsigned_short()? as f64 / 10.0));
    position.set_course(buf.read_unsigned_short()? as f64 / 10.0);
    if end - buf.reader_index() >= 2 {
        let precision = buf.read_unsigned_short()?;
        if precision != 0xFFFF {
            position.set_accuracy(precision as f64 / 10.0);
        }
    }
    if end - buf.reader_index() >= 1 {
        let tracking_duration = buf.read_unsigned_byte()?;
        if tracking_duration != 0xFF {
            position.set("trackingDuration", tracking_duration);
        }
    }
    Ok(has_location)
}

fn decode_status(position: &mut Position, buf: &mut ByteBuf, end: i32) -> Result<()> {
    position.set(Position::KEY_BATTERY_LEVEL, buf.read_unsigned_byte()?);
    buf.read_unsigned_short()?; // network duration
    position.set(Position::KEY_RSSI, buf.read_unsigned_byte()?);
    buf.read_unsigned_byte()?; // track sequence
    position.set(Position::KEY_MOTION, buf.read_unsigned_byte()? > 0);
    position.set(Position::KEY_CHARGE, buf.read_unsigned_byte()? > 0);
    let steps = buf.read_unsigned_short()?;
    if steps != 0xFFFF {
        position.set(Position::KEY_STEPS, steps);
    }
    let temperature = buf.read_byte()?;
    if temperature != -1 {
        position.set("temperature", temperature);
    }
    buf.read_unsigned_byte()?; // respiratory rate
    let heart_rate = buf.read_unsigned_byte()?;
    if heart_rate != 0xFF {
        position.set(Position::KEY_HEART_RATE, heart_rate);
    }
    buf.read_unsigned_byte()?; // blood pressure systolic
    buf.read_unsigned_byte()?; // blood pressure diastolic
    buf.read_unsigned_byte()?; // blood oxygen
    let fuel = buf.read_unsigned_byte()?;
    if fuel != 0xFF {
        position.set(Position::KEY_FUEL_LEVEL, fuel);
    }
    if end - buf.reader_index() >= 4 {
        let device_time = buf.read_unsigned_int()?;
        if device_time != 0xFFFF_FFFF {
            position.set_device_time(Date::from_seconds(device_time));
        }
    }
    Ok(())
}

fn decode_data(ctx: &mut Context, session: &DeviceSession, buf: &mut ByteBuf, length: i32) -> Decoded {
    let mut position = ctx.new_position(session);

    let mut network = Network::new();
    let mut has_location = false;

    let body_end = buf.reader_index() + length - 11;
    while buf.reader_index() < body_end {
        let sub_type = buf.read_unsigned_byte()?;
        let sub_length = buf.read_unsigned_byte()?;
        let sub_end = buf.reader_index() + sub_length;

        match sub_type {
            0x64 => has_location |= decode_location(&mut position, buf, sub_end)?,
            0x65 => {
                position.set_device_time(read_date(buf)?);
                let count = buf.read_unsigned_byte()?;
                for _ in 0..count {
                    let mac: Vec<String> = buf.read_bytes(6)?.iter().map(|byte| format!("{byte:02x}")).collect();
                    network.add_wifi_access_point(WifiAccessPoint::new(mac.join(":"), buf.read_byte()?));
                }
            }
            0x66 => {
                position.set_device_time(read_date(buf)?);
                network.add_cell_tower(CellTower::with_signal(
                    buf.read_unsigned_short()?,
                    buf.read_unsigned_short()?,
                    buf.read_int()?,
                    buf.read_unsigned_int()?,
                    buf.read_unsigned_byte()?,
                ));
            }
            0x69 => {
                position.set_device_time(read_date(buf)?);
                let alarm_id = buf.read_unsigned_byte()?;
                let data_length = buf.read_unsigned_byte()?;
                position.add_alarm(decode_alarm(alarm_id));
                if alarm_id == 17 && data_length > 0 {
                    position.set(Position::KEY_ICCID, buf.read_hex(data_length)?);
                }
            }
            0x6A => decode_status(&mut position, buf, sub_end)?,
            _ => {}
        }

        buf.set_reader_index(sub_end)?;
    }

    if network.cell_towers.is_some() || network.wifi_access_points.is_some() {
        position.set_network(network);
    }

    if position.device_time.is_none() {
        return Ok(None);
    }

    if !has_location {
        let time = position.device_time;
        ctx.last_location(&mut position, time);
    }

    Ok(Some(vec![position]))
}

struct Xexun3Encoder;

impl ProtocolEncoder for Xexun3Encoder {
    fn encode(&mut self, ctx: &mut Context, command: &mut Command) -> Result<Option<Message>> {
        let unique_id = ctx.unique_id(command.device_id)?;
        let content = match command.kind.as_str() {
            Command::TYPE_CUSTOM => command.get_string(Command::KEY_DATA).context("command has no data")?,
            Command::TYPE_POSITION_PERIODIC => {
                let frequency = command.get_i32(Command::KEY_FREQUENCY)?;
                format!("tk=2,{frequency},0,{frequency},1")
            }
            Command::TYPE_POWER_OFF => "of=1".to_owned(),
            Command::TYPE_REBOOT_DEVICE => "rt=1".to_owned(),
            _ => return Ok(None),
        };
        let imei = ByteBuf::from_hex(&format!("0{unique_id}"))?;
        Ok(Some(encode_content(MSG_COMMAND, 1, &imei, &ByteBuf::from(content.as_str()))?.into()))
    }
}

fleet_core::protocol_test!("xexun3", |pipeline, class, _args| match class {
    "Xexun3ProtocolDecoder" => {
        pipeline.decoder(Xexun3Decoder);
    }
    "Xexun3ProtocolEncoder" => {
        pipeline.encoder(Xexun3Encoder);
    }
    other => panic!("{other}"),
});
