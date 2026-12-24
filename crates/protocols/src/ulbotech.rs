// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2014 - 2021 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("ulbotech").data_commands(&[Command::TYPE_CUSTOM]).tcp(|pipeline, _config| {
        pipeline.frame(UlbotechFrameDecoder).encoder(UlbotechEncoder).decoder(UlbotechDecoder);
    })
}

const FLAG: u8 = 0xF8;
const ESCAPE: i32 = 0xF7;

struct UlbotechFrameDecoder;

impl FrameDecoder for UlbotechFrameDecoder {
    fn decode(&mut self, _ctx: &mut Context, buf: &mut ByteBuf) -> Result<Option<ByteBuf>> {
        if buf.readable_bytes() < 2 {
            return Ok(None);
        }

        let start = buf.reader_index();
        if buf.get_unsigned_byte(start)? != FLAG as i32 {
            let index = buf.index_of(start, buf.writer_index(), b'#');
            return if index != -1 { buf.read_slice(index + 1 - start).map(Some) } else { Ok(None) };
        }

        let index = buf.index_of(start + 1, buf.writer_index(), FLAG);
        if index == -1 {
            return Ok(None);
        }

        let mut result = ByteBuf::new();
        while buf.reader_index() <= index {
            let b = buf.read_unsigned_byte()?;
            if b == ESCAPE {
                match buf.read_unsigned_byte()? {
                    0x00 => {
                        result.write_byte(0xF7);
                    }
                    0x0F => {
                        result.write_byte(0xF8);
                    }
                    _ => {}
                }
            } else {
                result.write_byte(b);
            }
        }
        Ok(Some(result))
    }
}

const DATA_GPS: i32 = 0x01;
const DATA_LBS: i32 = 0x02;
const DATA_STATUS: i32 = 0x03;
const DATA_ODOMETER: i32 = 0x04;
const DATA_ADC: i32 = 0x05;
const DATA_GEOFENCE: i32 = 0x06;
const DATA_OBD2: i32 = 0x07;
const DATA_FUEL: i32 = 0x08;
const DATA_OBD2_ALARM: i32 = 0x09;
const DATA_HARSH_DRIVER: i32 = 0x0A;
const DATA_CANBUS: i32 = 0x0B;
const DATA_J1708: i32 = 0x0C;
const DATA_VIN: i32 = 0x0D;
const DATA_RFID: i32 = 0x0E;
const DATA_EVENT: i32 = 0x10;

/// 2000-01-01 00:00 in seconds.
const EPOCH: i64 = 946684800;

fn decode_obd(position: &mut Position, buf: &mut ByteBuf, length: i32) -> Result<()> {
    let end = buf.reader_index() + length;

    while buf.reader_index() < end {
        let header = buf.read_unsigned_byte()?;
        let parameter_length = header >> 4;
        let mode = header & 0x0F;
        position.add(obd::decode(mode, &buf.read_hex(parameter_length - 1)?)?);
    }
    Ok(())
}

fn decode_j1708(position: &mut Position, buf: &mut ByteBuf, length: i32) -> Result<()> {
    let end = buf.reader_index() + length;

    while buf.reader_index() < end {
        let mark = buf.read_unsigned_byte()?;
        let len = bits::between(mark, 0, 6);
        let kind = bits::between(mark, 6, 8);
        let mut id = buf.read_unsigned_byte()?;
        if kind == 3 {
            id += 256;
        }
        let value = buf.read_hex(len - 1)?;
        if kind == 2 || kind == 3 {
            position.set(format!("pid{id}"), value);
        }
    }
    Ok(())
}

const DRIVER_BEHAVIOR: [&str; 8] = [
    "rapidAcceleration",
    "roughBraking",
    "harshCourse",
    "noWarmUp",
    "longIdle",
    "fatigueDriving",
    "roughTerrain",
    "highRpm",
];

fn decode_driver_behavior(position: &mut Position, buf: &mut ByteBuf) -> Result<()> {
    let value = buf.read_unsigned_byte()?;
    for (bit, key) in (0..).zip(DRIVER_BEHAVIOR) {
        if bits::check(value, bit) {
            position.set(key, true);
        }
    }
    Ok(())
}

fn decode_alarm(alarm: i32) -> Option<&'static str> {
    let alarms = [
        (0, Position::ALARM_POWER_OFF),
        (1, Position::ALARM_MOVEMENT),
        (2, Position::ALARM_OVERSPEED),
        (4, Position::ALARM_GEOFENCE),
        (10, Position::ALARM_SOS),
    ];
    alarms.into_iter().find(|(bit, _)| bits::check(alarm, *bit)).map(|(_, name)| name)
}

fn decode_adc(position: &mut Position, buf: &mut ByteBuf, length: i32) -> Result<()> {
    for _ in 0..length / 2 {
        let raw = buf.read_unsigned_short()?;
        let id = bits::from(raw, 12);
        let value = bits::to(raw, 12);
        let volts = (value * (100 + 10)) as f64 / 4096.0 - 10.0;
        match id {
            0 => position.set(Position::KEY_POWER, volts),
            1 => position.set(format!("{}1", Position::PREFIX_TEMP), (value * (125 + 55)) as f64 / 4096.0 - 55.0),
            2 => position.set(Position::KEY_BATTERY, volts),
            3 => position.set(format!("{}1", Position::PREFIX_ADC), volts),
            5..=9 => position.set(format!("fuel{}", id - 4), (value * 2000) as f64 / 4096.0),
            _ => position.set(format!("{}{id}", Position::PREFIX_IO), value),
        }
    }
    Ok(())
}

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("*TS")
        .number("dd,") // protocol version
        .number("(d{15}),") // device id
        .number("(dd)(dd)(dd)") // time
        .number("(dd)(dd)(dd),") // date
        .expression("([^#]+)") // command
        .text("#")
        .compile()
});

struct UlbotechDecoder;

impl ProtocolDecoder for UlbotechDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;

        if buf.get_unsigned_byte(buf.reader_index())? == FLAG as i32 {
            if ctx.has_channel() {
                let mut response = ByteBuf::new();
                response.write_byte(0xF8).write_byte(DATA_GPS).write_byte(0xFE);
                // Traccar takes the index from the reply, so this is the start of the message.
                response.write_short(buf.get_short(response.writer_index() - 1 - 2)?);
                let crc = checksum::crc16(checksum::CRC16_XMODEM, response.bytes(1, 4)?);
                response.write_short(crc).write_byte(0xF8);
                ctx.write(response);
            }

            decode_binary(ctx, &mut buf)
        } else {
            if ctx.has_channel() {
                let crc = checksum::crc16(checksum::CRC16_XMODEM, buf.bytes(1, buf.writer_index() - 2)?);
                ctx.write(ByteBuf::from(format!("*TS01,ACK:{crc:04X}#").as_str()));
            }

            decode_text(ctx, &buf.to_ascii())
        }
    }
}

fn decode_text(ctx: &mut Context, sentence: &str) -> Decoded {
    let mut parser = Parser::new(&PATTERN, sentence);
    if !parser.matches() {
        return Ok(None);
    }

    let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };
    let mut position = ctx.new_position(&session);

    let time = parser.next_date_time_as(DateTimeFormat::HmsDmy)?;
    ctx.last_location(&mut position, time);

    position.set(Position::KEY_RESULT, parser.next());

    Ok(Some(vec![position]))
}

fn decode_binary(ctx: &mut Context, buf: &mut ByteBuf) -> Decoded {
    buf.read_unsigned_byte()?; // header
    buf.read_unsigned_byte()?; // version
    buf.read_unsigned_byte()?; // type

    let imei = buf.read_hex(8)?;

    let Some(session) = ctx.device_session(&[java::substring_from(&imei, 1)?])? else { return Ok(None) };

    let time_zone = session.get::<TimeZone>(DeviceSession::KEY_TIMEZONE).unwrap_or_else(|| {
        let time_zone = ctx.time_zone(session.device_id);
        session.set(DeviceSession::KEY_TIMEZONE, time_zone);
        time_zone
    });

    let mut position = ctx.new_position(&session);

    let seconds = (buf.read_unsigned_int()? & 0x7fffffff) + EPOCH - (time_zone.raw_offset() / 1000) as i64;
    let time = Date::from_seconds(seconds);

    let mut has_location = false;

    while buf.readable_bytes() > 3 {
        let kind = buf.read_unsigned_byte()?;
        let length = if kind == DATA_CANBUS { buf.read_unsigned_short()? } else { buf.read_unsigned_byte()? };

        match kind {
            DATA_GPS => {
                has_location = true;
                position.set_latitude(buf.read_int()? as f64 / 1000000.0)?;
                position.set_longitude(buf.read_int()? as f64 / 1000000.0)?;
                position.set_speed(units::knots_from_kph(buf.read_unsigned_short()? as f64));
                position.set_course(buf.read_unsigned_short()? as f64);
                let hdop = buf.read_unsigned_short()?;
                position.set_valid(hdop < 9999);
                position.set(Position::KEY_HDOP, hdop as f64 / 100.0);
            }
            DATA_LBS => {
                let mcc = buf.read_unsigned_short()?;
                let mnc = buf.read_unsigned_short()?;
                let lac = buf.read_unsigned_short()?;
                let cid = if length == 11 { buf.read_unsigned_int()? } else { buf.read_unsigned_short()? as i64 };
                let tower = CellTower::with_signal(mcc, mnc, lac, cid, -buf.read_unsigned_byte()?);
                position.set_network(Network::from(tower));
                if length > 9 && length != 11 {
                    buf.skip_bytes(length - 9)?;
                }
            }
            DATA_STATUS => {
                let status = buf.read_unsigned_short()?;
                position.set(Position::KEY_IGNITION, bits::check(status, 9));
                position.set(Position::KEY_STATUS, status);
                position.add_alarm(decode_alarm(buf.read_unsigned_short()?));
            }
            DATA_ODOMETER => position.set(Position::KEY_ODOMETER, buf.read_unsigned_int()?),
            DATA_ADC => decode_adc(&mut position, buf, length)?,
            DATA_GEOFENCE => {
                position.set("geofenceIn", buf.read_unsigned_int()?);
                position.set("geofenceAlarm", buf.read_unsigned_int()?);
            }
            DATA_OBD2 | DATA_OBD2_ALARM => decode_obd(&mut position, buf, length)?,
            DATA_FUEL => position.set(Position::KEY_FUEL_CONSUMPTION, buf.read_unsigned_int()? as f64 / 10000.0),
            DATA_HARSH_DRIVER => decode_driver_behavior(&mut position, buf)?,
            DATA_CANBUS => position.set("can", buf.read_hex(length)?),
            DATA_J1708 => decode_j1708(&mut position, buf, length)?,
            DATA_VIN => position.set(Position::KEY_VIN, buf.read_string(length)?),
            DATA_RFID => {
                position.set(Position::KEY_DRIVER_UNIQUE_ID, buf.read_string(length - 1)?);
                position.set("authorized", buf.read_unsigned_byte()? != 0);
            }
            DATA_EVENT => {
                position.set(Position::KEY_EVENT, buf.read_unsigned_byte()?);
                if length > 1 {
                    position.set("eventMask", buf.read_unsigned_int()?);
                }
            }
            _ => buf.skip_bytes(length)?,
        }
    }

    if has_location {
        position.set_time(time);
    } else {
        ctx.last_location(&mut position, time);
    }

    Ok(Some(vec![position]))
}

struct UlbotechEncoder;

impl ProtocolEncoder for UlbotechEncoder {
    fn encode(&mut self, _ctx: &mut Context, command: &mut Command) -> Result<Option<Message>> {
        Ok(match command.kind.as_str() {
            Command::TYPE_CUSTOM => {
                let data = command.get_string_or(Command::KEY_DATA, "null");
                Some(ByteBuf::from(format!("*TS01,{data}#").as_str()).into())
            }
            _ => None,
        })
    }
}

fleet_core::protocol_test!("ulbotech", |pipeline, class, _args| match class {
    "UlbotechFrameDecoder" => {
        pipeline.frame(UlbotechFrameDecoder);
    }
    "UlbotechProtocolDecoder" => {
        pipeline.decoder(UlbotechDecoder);
    }
    "UlbotechProtocolEncoder" => {
        pipeline.encoder(UlbotechEncoder);
    }
    other => panic!("{other}"),
});
