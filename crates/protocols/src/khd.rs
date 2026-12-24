// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2014 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("khd")
        .data_commands(&[
            Command::TYPE_CUSTOM,
            Command::TYPE_ENGINE_STOP,
            Command::TYPE_ENGINE_RESUME,
            Command::TYPE_GET_VERSION,
            Command::TYPE_FACTORY_RESET,
            Command::TYPE_SET_SPEED_LIMIT,
            Command::TYPE_SET_ODOMETER,
            Command::TYPE_POSITION_SINGLE,
            Command::TYPE_POSITION_PERIODIC,
            Command::TYPE_REBOOT_DEVICE,
        ])
        .tcp(|pipeline, _config| {
            pipeline
                .frame(LengthFieldBasedFrameDecoder::new(MAX_FRAME_LENGTH, 3, 2))
                .encoder(KhdEncoder)
                .decoder(KhdDecoder);
        })
        .udp(|pipeline, _config| {
            pipeline.encoder(KhdEncoder).decoder(KhdDecoder);
        })
}

static DATE_FORMAT: LazyLock<DateFormat> = LazyLock::new(|| DateFormat::new("yyMMddHHmmss").with_zone(TimeZone::UTC));

const MSG_LOGIN: i32 = 0xB1;
const MSG_CONFIRMATION: i32 = 0x21;
const MSG_ON_DEMAND: i32 = 0x81;
const MSG_POSITION_UPLOAD: i32 = 0x80;
const MSG_POSITION_REUPLOAD: i32 = 0x8E;
const MSG_ALARM: i32 = 0x82;
const MSG_ADMIN_NUMBER: i32 = 0x83;
const MSG_SEND_TEXT: i32 = 0x84;
const MSG_REPLY: i32 = 0x85;
const MSG_SMS_ALARM_SWITCH: i32 = 0x86;
const MSG_PERIPHERAL: i32 = 0xA3;
const MSG_TIME_APPLY: i32 = 0xD6;
const MSG_TIME_RESPONSE: i32 = 0xD7;
const MSG_PARAM_APPLY: i32 = 0xD8;

struct KhdDecoder;

fn read_identifiers(buf: &mut ByteBuf) -> Result<[String; 3]> {
    let raw = buf.slice(buf.reader_index(), 4)?.hex_dump();

    let b1 = buf.read_unsigned_byte()?;
    let b2 = buf.read_unsigned_byte()?;
    let b3 = buf.read_unsigned_byte()?;
    let b4 = buf.read_unsigned_byte()?;
    let address = format!("{b1:02}{:02}{:02}{b4:02}", b2 - 0x80, b3 - 0x80);

    let mask = ((b1 & 0x80) >> 4) | ((b2 & 0x80) >> 5) | ((b3 & 0x80) >> 6) | (b4 >> 7);
    let prefix = 130 + mask + if (10..=13).contains(&mask) { 16 } else { 0 };
    let phone = format!("{prefix:03}{:02}{:02}{:02}{:02}", b1 & 0x7F, b2 & 0x7F, b3 & 0x7F, b4 & 0x7F);

    Ok([raw, address, phone])
}

fn find_session(ctx: &mut Context, buf: &mut ByteBuf) -> Result<Option<SessionRef>> {
    let [raw, address, phone] = read_identifiers(buf)?;
    ctx.device_session(&[&raw, &address, &phone])
}

fn send_response(ctx: &mut Context, buf: &ByteBuf, kind: i32) -> Result<()> {
    let mut response = ByteBuf::new();
    response.write_byte(0x29).write_byte(0x29); // header
    if kind == MSG_TIME_APPLY {
        response
            .write_byte(MSG_TIME_RESPONSE)
            .write_short(13) // size
            .write_bytes(buf.bytes(buf.reader_index(), 4)?) // device address
            .write_bytes(&data::parse_hex(&DATE_FORMAT.format(Date::now()))?)
            .write_byte(0); // reserved
    } else {
        response
            .write_byte(MSG_CONFIRMATION)
            .write_short(5) // size
            .write_byte(buf.get_byte(buf.writer_index() - 2)?)
            .write_byte(kind)
            .write_byte(if buf.writer_index() > 9 { buf.get_byte(9)? } else { 0 }); // 10th byte
    }
    let checksum = checksum::xor(response.as_slice());
    response.write_byte(checksum).write_byte(0x0D); // ending
    ctx.write(response);
    Ok(())
}

/// The first alarm whose bit is set. Pairs are status byte and bit.
const ALARMS: [(usize, i32, &str); 17] = [
    (0, 4, Position::ALARM_LOW_POWER),
    (0, 6, Position::ALARM_GEOFENCE_EXIT),
    (0, 7, Position::ALARM_GEOFENCE_ENTER),
    (1, 0, Position::ALARM_SOS),
    (1, 1, Position::ALARM_OVERSPEED),
    (1, 3, Position::ALARM_POWER_CUT),
    (1, 6, Position::ALARM_TOW),
    (1, 7, Position::ALARM_DOOR),
    (2, 2, Position::ALARM_TEMPERATURE),
    (2, 4, Position::ALARM_TAMPERING),
    (2, 6, Position::ALARM_FATIGUE_DRIVING),
    (2, 7, Position::ALARM_IDLE),
    (6, 3, Position::ALARM_VIBRATION),
    (6, 4, Position::ALARM_BRAKING),
    (6, 5, Position::ALARM_ACCELERATION),
    (6, 6, Position::ALARM_CORNERING),
    (6, 7, Position::ALARM_ACCIDENT),
];

fn decode_alarm_status(status: &[u8]) -> Option<&'static str> {
    ALARMS
        .iter()
        .find(|(index, bit, _)| status.get(*index).is_some_and(|&value| bits::check(value, *bit)))
        .map(|(_, _, alarm)| *alarm)
}

fn decode_extended_data(position: &mut Position, buf: &mut ByteBuf) -> Result<()> {
    let end_index = buf.writer_index() - 2; // checksum and ending
    let mut network = Network::new();
    while buf.reader_index() < end_index {
        let length = buf.read_unsigned_short()?;
        let kind = buf.read_unsigned_short()?;
        let data_end = buf.reader_index() + length - 2;
        match kind {
            0x0004 => {
                position.set(format!("{}1", Position::PREFIX_ADC), bcd::read_integer(buf, 6)? as f64 / 100000.0);
            }
            0x0008 => position.set(Position::KEY_BATTERY_LEVEL, buf.read_unsigned_short()? * 100 / 1500),
            0x0024 => {
                let text = buf.read_string(length - 2)?;
                let values = java::split(&text, ";");
                network.add_cell_tower(CellTower::new(
                    java::parse_int(java::at(&values, 0)?)?,
                    java::parse_int(java::at(&values, 1)?)?,
                    java::parse_int(java::at(&values, 2)?)?,
                    java::parse_long(java::at(&values, 3)?)?,
                ));
            }
            0x0088 => position.set(Position::KEY_ODOMETER, buf.read_unsigned_int()?),
            0x0089 => {
                if !bits::check(buf.read_unsigned_int()?, 12) {
                    position.add_alarm(Position::ALARM_TAMPERING);
                }
            }
            0x00A3 => position.set("debug", trim(&buf.read_string(length - 2)?)),
            0x00A5 => position.set("model", format!("{:08X}", buf.read_unsigned_int()?)),
            0x00A8 => position.set(Position::KEY_BATTERY_LEVEL, buf.read_unsigned_byte()?),
            0x00A9 => {
                let mcc = buf.read_unsigned_short()?;
                let mnc = buf.read_unsigned_byte()?;
                let count = buf.read_unsigned_byte()?;
                for _ in 0..count {
                    network.add_cell_tower(CellTower::with_signal(
                        mcc,
                        mnc,
                        buf.read_unsigned_short()?,
                        buf.read_unsigned_short()? as i64,
                        buf.read_unsigned_byte()?,
                    ));
                }
            }
            0x00AA => {
                position.set(Position::KEY_IGNITION, buf.read_unsigned_byte()? == 1);
                position.set(Position::KEY_G_SENSOR, buf.read_unsigned_byte()? == 1);
                buf.skip_bytes(12)?; // reporting intervals and mode durations
                let text = buf.read_string(length - 16)?;
                let values = java::split(&text, ";");
                let mcc = java::parse_int(java::at(&values, 0)?)?;
                let mnc = java::parse_int(java::at(&values, 1)?)?;
                let count = java::parse_int(java::at(&values, 2)?)?;
                for i in 0..count {
                    network.add_cell_tower(CellTower::new(
                        mcc,
                        mnc,
                        java::parse_int(java::at(&values, 3 + i * 2)?)?,
                        java::parse_long(java::at(&values, 4 + i * 2)?)?,
                    ));
                }
            }
            0x00B3 => {
                let bluetooth = buf.read_unsigned_byte()? == 0;
                let alarm = buf.read_unsigned_short()?;
                buf.read_unsigned_short()?; // status
                if bluetooth && !bits::check(alarm, 1) {
                    position.add_alarm(Position::ALARM_TAMPERING);
                }
            }
            0x00B9 => {
                let count = buf.read_unsigned_byte()?;
                let text = buf.read_string(length - 3)?;
                let values = java::split(&text, ",");
                for i in 0..count {
                    network.add_wifi_access_point(WifiAccessPoint::new(
                        trim(java::at(&values, i * 2)?),
                        java::parse_int(trim(java::at(&values, i * 2 + 1)?))?,
                    ));
                }
            }
            _ => {}
        }
        buf.set_reader_index(data_end)?;
    }
    if network.cell_towers.is_some() || network.wifi_access_points.is_some() {
        position.set_network(network);
    }
    Ok(())
}

/// Java `trim()`, which also removes control characters.
fn trim(text: &str) -> &str {
    text.trim_matches(|c: char| c <= ' ')
}

fn decode_peripheral(position: &mut Position, buf: &mut ByteBuf) -> Result<()> {
    buf.read_unsigned_short()?; // data length

    let data_type = buf.read_unsigned_byte()?;
    let data_length = buf.read_unsigned_byte()?;

    match data_type {
        0x01 => position.set(Position::KEY_FUEL, buf.read_unsigned_byte()? * 100 + buf.read_unsigned_byte()?),
        0x02 => {
            let value = buf.read_unsigned_byte()? * 100 + buf.read_unsigned_byte()?;
            position.set(format!("{}1", Position::PREFIX_TEMP), value);
        }
        0x05 => {
            match buf.read_unsigned_byte()? {
                1 => position.set("sign", true),
                2 => position.set("sign", false),
                _ => {}
            }
            position.set(Position::KEY_DRIVER_UNIQUE_ID, buf.read_string(data_length - 1)?);
        }
        0x18 => {
            for i in 1..=4 {
                let value = buf.read_unsigned_short()?;
                if value > 0x0000 && value < 0xFFFF {
                    position.set(format!("fuel{i}"), value as f64 / 0xFFFE as f64);
                }
            }
        }
        0x20 => position.set(Position::KEY_BATTERY_LEVEL, buf.read_unsigned_byte()?),
        0x23 => {
            let mut network = Network::new();
            let count = buf.read_unsigned_byte()?;
            for _ in 0..count {
                network.add_cell_tower(CellTower::with_signal(
                    buf.read_unsigned_short()?,
                    buf.read_unsigned_byte()?,
                    buf.read_unsigned_short()?,
                    buf.read_unsigned_short()? as i64,
                    buf.read_unsigned_byte()?,
                ));
            }
            if count > 0 {
                position.set_network(network);
            }
        }
        _ => {}
    }
    Ok(())
}

impl ProtocolDecoder for KhdDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;

        buf.skip_bytes(2)?; // header
        let kind = buf.read_unsigned_byte()?;
        buf.read_unsigned_short()?; // size

        let datagram = ctx.channel().is_some_and(|channel| channel.datagram);
        match kind {
            MSG_LOGIN
            | MSG_ADMIN_NUMBER
            | MSG_SEND_TEXT
            | MSG_SMS_ALARM_SWITCH
            | MSG_POSITION_REUPLOAD
            | MSG_TIME_APPLY => send_response(ctx, &buf, kind)?,
            MSG_ON_DEMAND | MSG_POSITION_UPLOAD | MSG_ALARM | MSG_REPLY | MSG_PERIPHERAL if datagram => {
                send_response(ctx, &buf, kind)?;
            }
            _ => {}
        }

        if kind == MSG_PARAM_APPLY {
            find_session(ctx, &mut buf)?;
            return Ok(None);
        }

        if !matches!(
            kind,
            MSG_ON_DEMAND
                | MSG_POSITION_UPLOAD
                | MSG_POSITION_REUPLOAD
                | MSG_ALARM
                | MSG_REPLY
                | MSG_PERIPHERAL
                | MSG_TIME_APPLY
        ) {
            return Ok(None);
        }

        let Some(session) = find_session(ctx, &mut buf)? else { return Ok(None) };
        let mut position = ctx.new_position(&session);

        let builder = DateBuilder::new()
            .set_year(bcd::read_integer(&mut buf, 2)?)
            .set_month(bcd::read_integer(&mut buf, 2)?)
            .set_day(bcd::read_integer(&mut buf, 2)?)
            .set_hour(bcd::read_integer(&mut buf, 2)?)
            .set_minute(bcd::read_integer(&mut buf, 2)?)
            .set_second(bcd::read_integer(&mut buf, 2)?);
        position.set_time(builder.get_date());

        position.set_latitude(bcd::read_coordinate(&mut buf)?)?;
        position.set_longitude(bcd::read_coordinate(&mut buf)?)?;
        position.set_speed(units::knots_from_kph(bcd::read_integer(&mut buf, 4)? as f64));
        position.set_course(bcd::read_integer(&mut buf, 4)? as f64);
        position.set_valid(buf.read_unsigned_byte()? & 0x80 != 0);

        if kind != MSG_ALARM {
            let odometer = buf.read_unsigned_medium()?;
            if bits::to(odometer, 16) > 0 {
                position.set(Position::KEY_ODOMETER, odometer);
            } else if odometer > 0 {
                position.set(Position::KEY_FUEL, bits::from(odometer, 16));
            }

            let status = buf.read_unsigned_int()?;
            position.set(Position::KEY_IGNITION, !bits::check(status, 7 + 3 * 8));
            position.set(Position::KEY_STATUS, status);

            buf.read_unsigned_short()?;
            buf.read_unsigned_byte()?;
            buf.read_unsigned_byte()?;
            buf.read_unsigned_byte()?;
            buf.read_unsigned_byte()?;
            buf.read_unsigned_byte()?;

            let command = buf.read_unsigned_byte()?;
            if command != 0 && command != MSG_CONFIRMATION {
                position.set(Position::KEY_RESULT, command.to_string());
            }

            if kind == MSG_PERIPHERAL {
                decode_peripheral(&mut position, &mut buf)?;
            }
        } else {
            buf.read_unsigned_byte()?; // overloaded state
            buf.read_unsigned_byte()?; // logging status

            position.add_alarm(decode_alarm_status(&buf.read_bytes(8)?));
        }

        if matches!(kind, MSG_POSITION_UPLOAD | MSG_REPLY | MSG_TIME_APPLY) {
            decode_extended_data(&mut position, &mut buf)?;
        }

        Ok(Some(vec![position]))
    }
}

const MSG_ON_DEMAND_TRACK: i32 = 0x30;
const MSG_REBOOT: i32 = 0x32;
const MSG_CUT_OIL: i32 = 0x39;
const MSG_TEXT_COMMAND: i32 = 0x3A;
const MSG_RESUME_OIL: i32 = 0x38;
const MSG_CHECK_VERSION: i32 = 0x3D;
const MSG_FACTORY_RESET: i32 = 0xC3;
const MSG_SET_OVERSPEED: i32 = 0x3F;
const MSG_DELETE_MILEAGE: i32 = 0x66;
const MSG_PERIODIC_TRACK: i32 = 0x7B;

struct KhdEncoder;

fn encode_identifier(unique_id: &str) -> Result<[u8; 4]> {
    let mut mask = 0b0110;
    if java::len(unique_id) == 11 && unique_id.starts_with('1') {
        let prefix = java::parse_int(java::substring(unique_id, 0, 3)?)?;
        mask = prefix - 130 - if (156..=159).contains(&prefix) { 16 } else { 0 };
    }
    let padded = format!("00000000{unique_id}");
    let digits = java::substring_from(&padded, java::len(&padded) - 8)?;
    let mut identifier = [0; 4];
    for (i, byte) in (0..).zip(&mut identifier) {
        let value = java::parse_int(java::substring(digits, i * 2, i * 2 + 2)?)?;
        *byte = (value + if bits::check(mask, 3 - i) { 0x80 } else { 0 }) as u8;
    }
    Ok(identifier)
}

fn encode_command(command: i32, unique_id: &str, content: &[u8]) -> Result<ByteBuf> {
    let mut buf = ByteBuf::new();
    buf.write_byte(0x29)
        .write_byte(0x29)
        .write_byte(command)
        .write_short(6 + content.len() as i32)
        .write_bytes(&encode_identifier(unique_id)?)
        .write_bytes(content);
    let checksum = checksum::xor(buf.as_slice());
    buf.write_byte(checksum).write_byte(0x0D); // ending
    Ok(buf)
}

/// Text in GB2312, with `?` for characters outside of it, as in Java.
fn encode_gb2312(value: &str) -> Vec<u8> {
    let mut out = Vec::new();
    for c in value.chars() {
        if c.is_ascii() {
            out.push(c as u8);
            continue;
        }
        match text::encode_gbk(c.encode_utf8(&mut [0; 4]))[..] {
            [high @ 0xA1..=0xF7, low @ 0xA1..=0xFE] => out.extend([high, low]),
            _ => out.push(b'?'),
        }
    }
    out
}

impl ProtocolEncoder for KhdEncoder {
    fn encode(&mut self, ctx: &mut Context, command: &mut Command) -> Result<Option<Message>> {
        let unique_id = ctx.unique_id(command.device_id)?;

        let (kind, content) = match command.kind.as_str() {
            Command::TYPE_CUSTOM => {
                let text = command.get_string(Command::KEY_DATA).context("command has no data")?;
                (MSG_TEXT_COMMAND, encode_gb2312(&text))
            }
            Command::TYPE_ENGINE_STOP => (MSG_CUT_OIL, Vec::new()),
            Command::TYPE_ENGINE_RESUME => (MSG_RESUME_OIL, Vec::new()),
            Command::TYPE_GET_VERSION => (MSG_CHECK_VERSION, Vec::new()),
            Command::TYPE_FACTORY_RESET => (MSG_FACTORY_RESET, Vec::new()),
            Command::TYPE_SET_SPEED_LIMIT => (MSG_SET_OVERSPEED, vec![command.get_i32(Command::KEY_DATA)? as u8]),
            Command::TYPE_SET_ODOMETER => (MSG_DELETE_MILEAGE, Vec::new()),
            Command::TYPE_POSITION_SINGLE => (MSG_ON_DEMAND_TRACK, Vec::new()),
            Command::TYPE_POSITION_PERIODIC => {
                let mut content = ByteBuf::new();
                content.write_short(command.get_i32(Command::KEY_FREQUENCY)?).write_short(0xFFFF); // report count
                (MSG_PERIODIC_TRACK, content.as_slice().to_vec())
            }
            Command::TYPE_REBOOT_DEVICE => (MSG_REBOOT, Vec::new()),
            _ => return Ok(None),
        };
        Ok(Some(encode_command(kind, &unique_id, &content)?.into()))
    }
}

fleet_core::protocol_test!("khd", |pipeline, class, _args| match class {
    "KhdProtocolDecoder" => {
        pipeline.decoder(KhdDecoder);
    }
    "KhdProtocolEncoder" => {
        pipeline.encoder(KhdEncoder);
    }
    other => panic!("{other}"),
});
