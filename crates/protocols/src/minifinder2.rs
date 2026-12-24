// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2019 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use std::collections::HashSet;

use fleet_core::prelude::*;

use crate::eelink::read_mac;

pub fn protocol() -> Protocol {
    Protocol::new("minifinder2").data_commands(&[Command::TYPE_FIRMWARE_UPDATE, Command::TYPE_CONFIGURATION]).tcp(
        |pipeline, _config| {
            pipeline.frame(Minifinder2FrameDecoder).encoder(Minifinder2Encoder).decoder(Minifinder2Decoder);
        },
    )
}

const MSG_DATA: i32 = 0x01;
const MSG_CONFIGURATION: i32 = 0x02;
const MSG_SERVICES: i32 = 0x03;
const MSG_SYSTEM_CONTROL: i32 = 0x04;
const MSG_RESPONSE: i32 = 0x7F;

struct Minifinder2FrameDecoder;

impl FrameDecoder for Minifinder2FrameDecoder {
    fn decode(&mut self, _ctx: &mut Context, buf: &mut ByteBuf) -> Result<Option<ByteBuf>> {
        while buf.is_readable() && buf.get_unsigned_byte(buf.reader_index())? != 0xAB {
            buf.skip_bytes(1)?;
        }

        if buf.readable_bytes() < 4 {
            return Ok(None);
        }

        let length = buf.get_unsigned_short_le(buf.reader_index() + 2)? + 8;
        if buf.readable_bytes() >= length {
            return buf.read_slice(length).map(Some);
        }
        Ok(None)
    }

    fn max_frame_length(&self) -> i32 {
        MAX_FRAME_LENGTH_LARGE
    }
}

fn encode_frame(properties: i32, index: i32, content: &ByteBuf) -> ByteBuf {
    let mut buf = ByteBuf::new();
    buf.write_byte(0xAB) // header
        .write_byte(properties)
        .write_short_le(content.readable_bytes())
        .write_short_le(checksum::crc16(checksum::CRC16_XMODEM, content.as_slice()))
        .write_short_le(index)
        .write_buf(content);
    buf
}

struct Minifinder2Decoder;

impl ProtocolDecoder for Minifinder2Decoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;

        buf.read_unsigned_byte()?; // header
        let flags = buf.read_unsigned_byte()?;
        buf.read_unsigned_short_le()?; // length
        buf.read_unsigned_short_le()?; // checksum
        let index = buf.read_unsigned_short_le()?;
        let kind = buf.read_unsigned_byte()?;

        if bits::check(flags, 4) && ctx.has_channel() {
            let response = encode_response(index, kind, ByteBuf::from(buf.as_slice()))?;
            ctx.write(response);
        }

        match kind {
            MSG_DATA | MSG_SERVICES => decode_data(ctx, &mut buf),
            MSG_CONFIGURATION | MSG_SYSTEM_CONTROL | MSG_RESPONSE => {
                let Some(session) = ctx.existing_session()? else { return Ok(None) };
                let mut position = ctx.new_position(&session);
                ctx.last_location(&mut position, None);
                match kind {
                    MSG_CONFIGURATION => decode_configuration(&mut position, &mut buf)?,
                    MSG_SYSTEM_CONTROL => decode_system_control(&mut position, &mut buf)?,
                    _ => {
                        buf.read_unsigned_byte()?; // length
                        position.set(Position::KEY_RESULT, buf.read_unsigned_byte()?.to_string());
                    }
                }
                Ok(Some(vec![position]))
            }
            _ => Ok(None),
        }
    }
}

fn encode_response(index: i32, kind: i32, mut buf: ByteBuf) -> Result<ByteBuf> {
    let mut body = ByteBuf::new();
    if kind == MSG_SERVICES {
        while buf.is_readable() {
            let end_index = buf.read_unsigned_byte()? + buf.reader_index();
            let key = buf.read_unsigned_byte()?;
            match key {
                0x11 => {
                    body.write_byte(9 + 1) // length
                        .write_byte(key)
                        .write_int_le(0) // latitude
                        .write_int_le(0) // longitude
                        .write_byte(0); // address
                }
                0x12 => {
                    body.write_byte(5) // length
                        .write_byte(key)
                        .write_int_le((Date::now().millis() / 1000) as i32);
                }
                _ => {}
            }
            buf.set_reader_index(end_index)?;
        }
    }

    let mut content = ByteBuf::new();
    if body.is_readable() {
        content.write_byte(MSG_SERVICES);
    } else {
        content.write_byte(MSG_RESPONSE);
        body.write_byte(1) // key length
            .write_byte(0); // success
    }
    content.write_buf(&body);

    Ok(encode_frame(0x00, index, &content))
}

fn read_tag_id(buf: &mut ByteBuf) -> Result<String> {
    let mut bytes = buf.read_bytes(6)?;
    bytes.reverse();
    Ok(data::print_hex(&bytes))
}

fn read_location(position: &mut Position, buf: &mut ByteBuf) -> Result<()> {
    position.set_latitude(buf.read_int_le()? as f64 / 10000000.0)?;
    position.set_longitude(buf.read_int_le()? as f64 / 10000000.0)
}

fn read_remaining(buf: &mut ByteBuf, end_index: i32) -> Result<String> {
    buf.read_string(end_index - buf.reader_index())
}

fn decode_data(ctx: &mut Context, buf: &mut ByteBuf) -> Decoded {
    let mut positions = Vec::new();
    let mut keys = HashSet::new();
    let mut position = Position::new(ctx.protocol());
    let mut session = None;

    while buf.is_readable() {
        let length = buf.read_unsigned_byte()?;
        let end_index = buf.reader_index() + length;
        let key = buf.read_unsigned_byte()?;

        if key != 0x28 && key != 0x2c && keys.contains(&key) {
            positions.push(std::mem::replace(&mut position, Position::new(ctx.protocol())));
            keys.clear();
        }
        keys.insert(key);

        if key == 0x01 {
            session = ctx.device_session(&[&buf.read_string(15)?])?;
            if session.is_none() {
                return Ok(None);
            }
        } else {
            decode_value(&mut position, buf, key, length, end_index)?;
        }
        buf.set_reader_index(end_index)?;
    }

    positions.push(position);

    let Some(session) = session else { return Ok(None) };
    for position in &mut positions {
        position.set_device_id(session.device_id);
        if !position.valid && !position.has_attribute(Position::KEY_HDOP) {
            ctx.last_location(position, None);
        }
    }
    Ok(Some(positions))
}

fn decode_value(position: &mut Position, buf: &mut ByteBuf, key: i32, length: i32, end_index: i32) -> Result<()> {
    match key {
        0x02 => {
            let alarm = buf.read_unsigned_int_le()?;
            decode_alarms(position, alarm);
            if length >= 9 {
                position.set_device_time(Date::from_seconds(buf.read_unsigned_int_le()?));
            }
            position.set(Position::KEY_EVENT, alarm);
        }
        0x14 => {
            position.set(Position::KEY_BATTERY_LEVEL, buf.read_unsigned_byte()?);
            position.set(Position::KEY_BATTERY, buf.read_unsigned_short_le()? as f64 / 1000.0);
        }
        0x20 => {
            read_location(position, buf)?;
            position.set_speed(units::knots_from_kph(buf.read_unsigned_short_le()? as f64));
            position.set_course(buf.read_unsigned_short_le()? as f64);
            position.set_altitude(buf.read_short_le()? as f64);
            let hdop = buf.read_unsigned_short_le()?;
            position.set_valid(hdop > 0);
            position.set(Position::KEY_HDOP, hdop as f64 / 10.0);
            position.set(Position::KEY_ODOMETER, buf.read_unsigned_int_le()?);
            position.set(Position::KEY_SATELLITES, buf.read_unsigned_byte()?);
        }
        0x21 | 0x29 | 0x2B => {
            let mcc = buf.read_unsigned_short_le()?;
            let mnc = if key == 0x2B { buf.read_unsigned_short_le()? } else { buf.read_unsigned_byte()? };
            let network = position.network.get_or_insert_default();
            while buf.reader_index() < end_index {
                let rssi = buf.read_byte()?;
                let lac = buf.read_unsigned_short_le()?;
                let cid = if key == 0x21 { buf.read_unsigned_short_le()? } else { buf.read_int_le()? };
                network.add_cell_tower(CellTower::with_signal(mcc, mnc, lac, cid as i64, rssi));
            }
        }
        0x19 | 0x22 => {
            let network = position.network.get_or_insert_default();
            while buf.reader_index() < end_index {
                let rssi = buf.read_byte()?;
                network.add_wifi_access_point(WifiAccessPoint::new(read_mac(buf)?, rssi));
                if key == 0x19 {
                    let name_length = buf.read_unsigned_byte()?;
                    buf.skip_bytes(name_length)?;
                }
            }
        }
        0x23 | 0x26 => {
            if length >= 7 {
                position.set("tagId", read_tag_id(buf)?);
            }
            if length >= 15 {
                read_location(position, buf)?;
                position.set_valid(true);
            }
            if key == 0x26 {
                position.set(Position::KEY_HDOP, buf.read_unsigned_short_le()? as f64 / 10.0);
                position.set_altitude(buf.read_short_le()? as f64);
            } else if buf.reader_index() < end_index {
                position.set("description", read_remaining(buf, end_index)?);
            }
        }
        0x24 => {
            position.set_time(Date::from_seconds(buf.read_unsigned_int_le()?));
            let status = buf.read_unsigned_int_le()?;
            if bits::check(status, 4) {
                position.set(Position::KEY_CHARGE, true);
            }
            if bits::check(status, 7) {
                position.set(Position::KEY_ARCHIVE, true);
            }
            position.set(Position::KEY_MOTION, bits::check(status, 9));
            position.set(Position::KEY_RSSI, bits::between_long(status, 19, 24));
            position.set(Position::KEY_BATTERY_LEVEL, bits::from_long(status, 24));
            position.set(Position::KEY_STATUS, status);
        }
        0x25 => {
            position.set_time(Date::from_seconds(buf.read_unsigned_int_le()?));
            position.set("callStatus", buf.read_unsigned_byte()?);
            position.set("callDuration", buf.read_unsigned_short_le()?);
            position.set("callResult", buf.read_unsigned_byte()?);
            position.set(Position::KEY_PHONE, read_remaining(buf, end_index)?);
        }
        0x27 => {
            read_location(position, buf)?;
            position.set_valid(true);
            position.set(Position::KEY_HDOP, buf.read_unsigned_short_le()? as f64 / 10.0);
            position.set_altitude(buf.read_short_le()? as f64);
        }
        0x28 | 0x2c => decode_beacon(position, buf, key, end_index)?,
        0x2A => {
            let flags = buf.read_unsigned_byte()?;
            buf.skip_bytes(6)?; // mac
            buf.read_unsigned_byte()?; // rssi
            if bits::check(flags, 7) {
                read_location(position, buf)?;
                position.set_valid(true);
            }
            if bits::check(flags, 6) && end_index > buf.reader_index() {
                position.set("description", read_remaining(buf, end_index)?);
            }
        }
        0x30 => {
            buf.read_unsigned_int_le()?; // timestamp
            position.set(Position::KEY_STEPS, buf.read_unsigned_int_le()?);
        }
        0x31 => {
            let mut i = 1;
            while buf.reader_index() < end_index {
                position.set(format!("activity{i}Time"), buf.read_unsigned_int_le()?);
                position.set(format!("activity{i}"), buf.read_unsigned_int_le()?);
                i += 1;
            }
        }
        0x37 => {
            buf.read_unsigned_int_le()?; // timestamp
            let barking = buf.read_unsigned_int_le()?;
            if bits::check(barking, 31) {
                position.set("barkStop", true);
            }
            position.set("barkCount", bits::to_long(barking, 31));
        }
        0x40 => {
            buf.read_unsigned_int_le()?; // timestamp
            let heart_rate = buf.read_unsigned_byte()?;
            if heart_rate > 1 {
                position.set(Position::KEY_HEART_RATE, heart_rate);
            }
        }
        0x41 => {
            buf.read_unsigned_int_le()?; // timestamp
            let sp_o2 = buf.read_unsigned_byte()?;
            if sp_o2 > 1 {
                position.set("spO2", sp_o2);
            }
        }
        _ => {}
    }
    Ok(())
}

fn decode_alarms(position: &mut Position, alarm: i64) {
    if bits::check(alarm, 0) {
        position.add_alarm(Position::ALARM_LOW_BATTERY);
    }
    if bits::check(alarm, 1) {
        position.add_alarm(Position::ALARM_OVERSPEED);
    }
    if bits::check(alarm, 2) {
        position.add_alarm(Position::ALARM_FALL_DOWN);
    }
    for i in 0..4 {
        if bits::check(alarm, i + 4) {
            position.add_alarm(if bits::check(alarm, i + 26) {
                Position::ALARM_GEOFENCE_ENTER
            } else {
                Position::ALARM_GEOFENCE_EXIT
            });
            position.set(Position::KEY_GEOFENCE, i + 1);
        }
    }
    if bits::check(alarm, 8) {
        position.add_alarm(Position::ALARM_POWER_OFF);
    }
    if bits::check(alarm, 9) {
        position.add_alarm(Position::ALARM_POWER_ON);
    }
    if bits::check(alarm, 10) {
        position.add_alarm(Position::ALARM_MOVEMENT);
    }
    if bits::check(alarm, 12) {
        position.add_alarm(Position::ALARM_SOS);
    }
    if bits::check(alarm, 13) {
        position.set("button1", true);
    }
    if bits::check(alarm, 14) {
        position.set("button2", true);
    }
    if bits::check(alarm, 31) {
        position.set("bark", true);
    }
}

fn decode_beacon(position: &mut Position, buf: &mut ByteBuf, key: i32, end_index: i32) -> Result<()> {
    let flags = buf.read_unsigned_byte()?;
    let index = bits::to(flags, 4) + 1;
    position.set(format!("tagId{index}"), read_tag_id(buf)?);
    position.set(format!("tagRssi{index}"), buf.read_byte()?);
    position.set(format!("tag1mRssi{index}"), buf.read_byte()?);
    if key == 0x2c {
        position.set(format!("tagBattery{index}"), buf.read_unsigned_byte()?);
    }
    if bits::check(flags, 7) {
        read_location(position, buf)?;
        position.set_valid(true);
    }
    if bits::check(flags, 6) {
        let length = if key == 0x2c { buf.read_unsigned_byte()? } else { end_index - buf.reader_index() };
        position.set(format!("description{index}"), buf.read_string(length)?);
    }
    if key == 0x2c && buf.reader_index() < end_index {
        position.set(format!("tagTemp{index}"), buf.read_short()? as f64 / 10.0);
    }
    Ok(())
}

fn decode_configuration(position: &mut Position, buf: &mut ByteBuf) -> Result<()> {
    while buf.is_readable() {
        let length = buf.read_unsigned_byte()? - 1;
        let end_index = buf.reader_index() + length + 1;
        let key = buf.read_unsigned_byte()?;

        match key {
            0x01 => position.set("moduleNumber", buf.read_unsigned_int()?),
            0x02 => position.set(Position::KEY_VERSION_FW, buf.read_unsigned_int()?.to_string()),
            0x03 => position.set("imei", buf.read_string(length)?),
            0x04 => position.set(Position::KEY_ICCID, buf.read_string(length)?),
            0x05 => position.set("bleMac", buf.read_hex(length)?),
            0x06 => position.set("settingTime", buf.read_unsigned_int()?),
            0x07 => position.set("runTimes", buf.read_unsigned_int()?),
            0x0A => {
                position.set("interval", buf.read_unsigned_medium()?);
                position.set("petMode", buf.read_unsigned_byte()?);
            }
            0x0D => position.set("passwordProtect", buf.read_unsigned_int()?),
            0x0E => position.set("timeZone", buf.read_byte()?),
            0x0F => position.set("enableControl", buf.read_unsigned_int()?),
            0x13 => position.set("deviceName", buf.read_string(length)?),
            0x14 => {
                position.set(Position::KEY_BATTERY_LEVEL, buf.read_unsigned_byte()?);
                position.set(Position::KEY_BATTERY, buf.read_unsigned_short()? as f64 / 1000.0);
            }
            0x15 => {
                position.set("bleLatitude", buf.read_int_le()? as f64 / 10000000.0);
                position.set("bleLongitude", buf.read_int_le()? as f64 / 10000000.0);
                position.set("bleLocation", buf.read_string(length - 8)?);
            }
            0x17 => position.set("gpsUrl", buf.read_string(length)?),
            0x18 => position.set("lbsUrl", buf.read_string(length)?),
            0x1A => position.set("firmware", buf.read_string(length)?),
            0x1B => position.set("gsmModule", buf.read_string(length)?),
            0x1D => {
                position.set("agpsUpdate", buf.read_unsigned_byte()?);
                position.set("agpsLatitude", buf.read_int_le()? as f64 / 10000000.0);
                position.set("agpsLongitude", buf.read_int_le()? as f64 / 10000000.0);
            }
            0x30 => {
                let flag = buf.read_unsigned_byte()?;
                let number_index = bits::to(flag, 4);
                position.set(format!("number{number_index}Flag"), flag);
                position.set(format!("number{number_index}"), buf.read_string(length - 1)?);
            }
            0x31 => {
                position.set("prefixFlag", buf.read_unsigned_byte()?);
                position.set("prefix", buf.read_string(length - 1)?);
            }
            0x33 => position.set("phoneSwitches", buf.read_unsigned_byte()?),
            0x40 => position.set("apn", buf.read_string(length)?),
            0x41 => position.set("apnUser", buf.read_string(length)?),
            0x42 => position.set("apnPassword", buf.read_string(length)?),
            0x43 => {
                buf.read_unsigned_byte()?; // flag
                position.set("port", buf.read_unsigned_short()?);
                position.set("server", buf.read_string(length - 3)?);
            }
            0x44 => {
                position.set("heartbeatInterval", buf.read_unsigned_int()?);
                position.set("uploadInterval", buf.read_unsigned_int()?);
                position.set("uploadLazyInterval", buf.read_unsigned_int()?);
            }
            0x47 => position.set("deviceId", buf.read_string(length)?),
            0x4E => position.set("gsmBand", buf.read_unsigned_byte()?),
            0x50 => position.set("powerAlert", buf.read_unsigned_int()?),
            0x51 => position.set("geoAlert", buf.read_unsigned_int()?),
            0x53 => position.set("motionAlert", buf.read_unsigned_int()?),
            0x5C => {
                position.set("barkLevel", buf.read_unsigned_byte()?);
                position.set("barkInterval", buf.read_unsigned_int()?);
            }
            0x61 => position.set("msisdn", buf.read_string(length)?),
            0x62 => {
                position.set("wifiWhitelist", buf.read_unsigned_byte()?);
                position.set("wifiWhitelistMac", buf.read_hex(6)?);
            }
            0x64 => {
                position.set(Position::KEY_RSSI, buf.read_unsigned_byte()?);
                position.set("networkBand", buf.read_unsigned_int()?);
                position.set(Position::KEY_OPERATOR, buf.read_string(length - 5)?);
            }
            0x65 => {
                position.set(Position::KEY_RSSI, buf.read_unsigned_byte()?);
                position.set("networkStatus", buf.read_unsigned_byte()?);
                position.set("serverStatus", buf.read_unsigned_byte()?);
                position.set("networkPlmn", buf.read_hex(6)?);
                position.set("homePlmn", buf.read_hex(6)?);
            }
            0x66 => position.set("imsi", buf.read_string(length)?),
            0x75 => position.set("extraEnableControl", buf.read_unsigned_int()?),
            _ => {}
        }

        buf.set_reader_index(end_index)?;
    }
    Ok(())
}

fn decode_system_control(position: &mut Position, buf: &mut ByteBuf) -> Result<()> {
    while buf.is_readable() {
        let length = buf.read_unsigned_byte()?;
        let end_index = buf.reader_index() + length;
        let key = buf.read_unsigned_byte()?;

        if key == 0x1F {
            buf.read_unsigned_byte()?; // type
            position.set(Position::KEY_RESULT, buf.read_utf8(end_index - buf.reader_index())?);
        }

        buf.set_reader_index(end_index)?;
    }
    Ok(())
}

struct Minifinder2Encoder;

impl ProtocolEncoder for Minifinder2Encoder {
    fn encode(&mut self, ctx: &mut Context, command: &mut Command) -> Result<Option<Message>> {
        let mut content = ByteBuf::new();
        match command.kind.as_str() {
            Command::TYPE_CONFIGURATION => {
                content.write_byte(MSG_CONFIGURATION);
                if let Some(text) = command.get_string(Command::KEY_DATA) {
                    content.write_bytes(&data::parse_hex(&text)?);
                } else {
                    content
                        .write_byte(1) // length
                        .write_byte(0xF0); // type
                }
            }
            Command::TYPE_FIRMWARE_UPDATE
                if ctx.device_model(command.device_id).is_some_and(|model| model.eq_ignore_ascii_case("Nano")) =>
            {
                let url = command.get_string(Command::KEY_DATA).context("command has no data")?;
                content
                    .write_byte(MSG_SYSTEM_CONTROL)
                    .write_byte(1 + java::len(&url))
                    .write_byte(0x30) // type
                    .write_string(&url);
            }
            _ => return Ok(None),
        }
        Ok(Some(encode_frame(0x10, 1, &content).into())) // with acknowledgement
    }
}

fleet_core::protocol_test!("minifinder2", |pipeline, class, _args| match class {
    "Minifinder2FrameDecoder" => {
        pipeline.frame(Minifinder2FrameDecoder);
    }
    "Minifinder2ProtocolDecoder" => {
        pipeline.decoder(Minifinder2Decoder);
    }
    "Minifinder2ProtocolEncoder" => {
        pipeline.encoder(Minifinder2Encoder);
    }
    other => panic!("{other}"),
});
