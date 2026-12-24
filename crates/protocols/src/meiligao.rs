// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2012 - 2022 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("meiligao")
        .data_commands(&[
            Command::TYPE_POSITION_SINGLE,
            Command::TYPE_POSITION_PERIODIC,
            Command::TYPE_OUTPUT_CONTROL,
            Command::TYPE_ENGINE_STOP,
            Command::TYPE_ENGINE_RESUME,
            Command::TYPE_ALARM_GEOFENCE,
            Command::TYPE_SET_TIMEZONE,
            Command::TYPE_REQUEST_PHOTO,
            Command::TYPE_REBOOT_DEVICE,
        ])
        .tcp(|pipeline, _config| {
            pipeline.frame(MeiligaoFrameDecoder).encoder(MeiligaoEncoder).decoder(MeiligaoDecoder);
        })
        .udp(|pipeline, _config| {
            pipeline.encoder(MeiligaoEncoder).decoder(MeiligaoDecoder);
        })
}

const MESSAGE_HEADER: i32 = 4;

struct MeiligaoFrameDecoder;

impl FrameDecoder for MeiligaoFrameDecoder {
    fn decode(&mut self, _ctx: &mut Context, buf: &mut ByteBuf) -> Result<Option<ByteBuf>> {
        // Strip bytes other than '$' from the beginning
        while buf.is_readable() && buf.get_unsigned_byte(buf.reader_index())? != 0x24 {
            buf.read_byte()?;
        }

        // Check length and return buffer
        if buf.readable_bytes() >= MESSAGE_HEADER {
            let length = buf.get_unsigned_short(buf.reader_index() + 2)?;
            if buf.readable_bytes() >= length {
                return buf.read_slice(length).map(Some);
            }
        }

        Ok(None)
    }

    fn max_frame_length(&self) -> i32 {
        MAX_FRAME_LENGTH_LARGE
    }
}

/// A server message: header, length, seven bytes of ID, type, content, checksum and line ending.
fn encode_message(id: &[u8], kind: i32, content: &[u8]) -> ByteBuf {
    let mut buf = ByteBuf::new();
    buf.write_string("@@")
        .write_short(2 + 2 + id.len() as i32 + 2 + content.len() as i32 + 2 + 2)
        .write_bytes(id)
        .write_short(kind)
        .write_bytes(content);
    let checksum = checksum::crc16(checksum::CRC16_CCITT_FALSE, buf.as_slice());
    buf.write_short(checksum).write_string("\r\n");
    buf
}

struct MeiligaoEncoder;

fn encode_content(ctx: &Context, device_id: i64, kind: i32, content: &[u8]) -> Result<ByteBuf> {
    let id = ctx.unique_id(device_id)? + "FFFFFFFFFFFFFF";
    Ok(encode_message(&data::parse_hex(java::substring(&id, 0, 14)?)?, kind, content))
}

fn encode_output_command(ctx: &Context, device_id: i64, index: i32, value: i32) -> Result<ByteBuf> {
    let model = ctx.device_model(device_id);

    let (count, kind) = if matches!(model.as_deref(), Some("TK510" | "GT08" | "TK208" | "TK228" | "MT05")) {
        (5, MSG_OUTPUT_CONTROL_1)
    } else if ctx.lookup_bool(&keys::PROTOCOL_ALTERNATIVE.with_prefix(ctx.protocol()), device_id) {
        (1, MSG_OUTPUT_CONTROL_1)
    } else {
        (1, MSG_OUTPUT_CONTROL_2)
    };

    let content: Vec<u8> = (1..=count).map(|i| if i == index { value as u8 } else { 2 }).collect();

    encode_content(ctx, device_id, kind, &content)
}

impl ProtocolEncoder for MeiligaoEncoder {
    fn encode(&mut self, ctx: &mut Context, command: &mut Command) -> Result<Option<Message>> {
        let device_id = command.device_id;
        let short = |value: i32| (value as u16).to_be_bytes();

        let message = match command.kind.as_str() {
            Command::TYPE_POSITION_SINGLE => encode_content(ctx, device_id, MSG_TRACK_ON_DEMAND, &[]),
            Command::TYPE_POSITION_PERIODIC => {
                let interval = command.get_i32(Command::KEY_FREQUENCY)? / 10;
                encode_content(ctx, device_id, MSG_TRACK_BY_INTERVAL, &short(interval))
            }
            Command::TYPE_OUTPUT_CONTROL => {
                let index = command.get_i32(Command::KEY_INDEX)?.wrapping_sub(1);
                encode_output_command(ctx, device_id, index, command.get_i32(Command::KEY_DATA)?)
            }
            Command::TYPE_ENGINE_STOP => encode_output_command(ctx, device_id, 1, 1),
            Command::TYPE_ENGINE_RESUME => encode_output_command(ctx, device_id, 1, 0),
            Command::TYPE_ALARM_GEOFENCE => {
                let radius = command.get_i32(Command::KEY_RADIUS)?;
                encode_content(ctx, device_id, MSG_MOVEMENT_ALARM, &short(radius))
            }
            Command::TYPE_SET_TIMEZONE => {
                let zone = command.get_string(Command::KEY_TIMEZONE).context("command has no time zone")?;
                let offset = TimeZone::get(&zone).raw_offset() / 60000;
                encode_content(ctx, device_id, MSG_TIME_ZONE, offset.to_string().as_bytes())
            }
            Command::TYPE_REQUEST_PHOTO => encode_content(ctx, device_id, MSG_TAKE_PHOTO, &[]),
            Command::TYPE_REBOOT_DEVICE => encode_content(ctx, device_id, MSG_REBOOT_GPS, &[]),
            _ => return Ok(None),
        };
        Ok(Some(message?.into()))
    }
}

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .number("(d+)(dd)(dd).?d*,") // time (hhmmss)
        .expression("([AV]),") // validity
        .number("(d+)(dd.d+),") // latitude
        .expression("([NS]),")
        .number("(d+)(dd.d+),") // longitude
        .expression("([EW]),")
        .number("(d+.?d*)?,") // speed
        .number("(d+.?d*)?,") // course
        .number("(dd)(dd)(dd)") // date (ddmmyy)
        .expression(r"[^\|]*")
        .group_begin()
        .number("|(d+.d+)?") // hdop
        .number("|(-?d+.?d*)?") // altitude
        .number("|(xxxx)?") // state
        .group_begin()
        .number("|(xxxx),(xxxx)") // adc
        .number(",(xxxx)")
        .optional()
        .number(",(xxxx)")
        .optional()
        .number(",(xxxx)")
        .optional()
        .number(",(xxxx)")
        .optional()
        .number(",(xxxx)")
        .optional()
        .number(",(xxxx)")
        .optional()
        .group_begin()
        .number("|x{16,20}") // cell
        .number("|(xx)") // rssi
        .number("|(x{8})") // odometer
        .group_begin()
        .number("|(xx)") // satellites
        .group_begin()
        .text("|")
        .expression("(.*)") // driver
        .group_end_with("?")
        .group_end_with("?")
        .or()
        .number("|(d{1,9})") // odometer
        .group_begin()
        .number("|(x{5,})") // rfid
        .group_end_with("?")
        .group_end_with("?")
        .group_end_with("?")
        .group_end_with("?")
        .any()
        .compile()
});

static PATTERN_RFID: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .number("|(dd)(dd)(dd),") // time (hhmmss)
        .number("(dd)(dd)(dd),") // date (ddmmyy)
        .number("(d+)(dd.d+),") // latitude
        .expression("([NS]),")
        .number("(d+)(dd.d+),") // longitude
        .expression("([EW])")
        .compile()
});

static PATTERN_OBD: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .number("(d+.d+),") // battery
        .number("(d+),") // rpm
        .number("(d+),") // speed
        .number("(d+.d+),") // throttle
        .number("(d+.d+),") // engine load
        .number("(-?d+),") // coolant temp
        .number("(d+.d+),") // instantaneous fuel
        .number("(d+.d+),") // average fuel
        .number("(d+.d+),") // driving range
        .number("(d+.?d*),") // odometer
        .number("(d+.d+),") // single fuel consumption
        .number("(d+.d+),") // total fuel consumption
        .number("(d+),") // error code count
        .number("(d+),") // hard acceleration count
        .number("(d+)") // hard brake count
        .compile()
});

static PATTERN_OBDA: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .number("(d+),") // total ignition
        .number("(d+.d+),") // total driving time
        .number("(d+.d+),") // total idling time
        .number("(d+),") // average hot start time
        .number("(d+),") // average speed
        .number("(d+),") // history highest speed
        .number("(d+),") // history highest rpm
        .number("(d+),") // total hard acceleration
        .number("(d+)") // total hard brake
        .compile()
});

const MSG_HEARTBEAT: i32 = 0x0001;
const MSG_SERVER: i32 = 0x0002;
const MSG_LOGIN: i32 = 0x5000;
const MSG_LOGIN_RESPONSE: i32 = 0x4000;
const MSG_POSITION: i32 = 0x9955;
const MSG_POSITION_LOGGED: i32 = 0x9016;
const MSG_ALARM: i32 = 0x9999;
const MSG_RFID: i32 = 0x9966;
const MSG_RETRANSMISSION: i32 = 0x6688;

const MSG_OBD_RT: i32 = 0x9901;
const MSG_OBD_RTA: i32 = 0x9902;
const MSG_DTC: i32 = 0x9903;

const MSG_TRACK_ON_DEMAND: i32 = 0x4101;
const MSG_TRACK_BY_INTERVAL: i32 = 0x4102;
const MSG_MOVEMENT_ALARM: i32 = 0x4106;
const MSG_OUTPUT_CONTROL_1: i32 = 0x4114;
const MSG_OUTPUT_CONTROL_2: i32 = 0x4115;
const MSG_TIME_ZONE: i32 = 0x4132;
const MSG_TAKE_PHOTO: i32 = 0x4151;
const MSG_UPLOAD_PHOTO: i32 = 0x0800;
const MSG_UPLOAD_PHOTO_RESPONSE: i32 = 0x8801;
const MSG_DATA_PHOTO: i32 = 0x9988;
const MSG_POSITION_IMAGE: i32 = 0x9977;
const MSG_UPLOAD_COMPLETE: i32 = 0x0f80;
const MSG_REBOOT_GPS: i32 = 0x4902;

struct MeiligaoDecoder;

fn identify(ctx: &mut Context, buf: &ByteBuf) -> Result<Option<SessionRef>> {
    let mut id = String::new();
    for digit in buf.as_slice().iter().flat_map(|b| [b >> 4, b & 0x0f]) {
        if digit == 0xf {
            break;
        }
        id.push_str(&digit.to_string());
    }

    if id.len() == 14 {
        let full = format!("{id}{}", checksum::luhn(java::parse_long(&id)?));
        ctx.device_session(&[&id, &full])
    } else {
        ctx.device_session(&[&id])
    }
}

fn decode_alarm(model: Option<&str>, value: i32) -> Option<&'static str> {
    Some(if model == Some("TK218") {
        match value {
            0x01 => Position::ALARM_SOS,
            0x10 => Position::ALARM_LOW_BATTERY,
            0x11 => Position::ALARM_OVERSPEED,
            0x12 => Position::ALARM_MOVEMENT,
            0x13 => Position::ALARM_GEOFENCE,
            0x60 => Position::ALARM_FATIGUE_DRIVING,
            0x71 => Position::ALARM_BRAKING,
            0x72 => Position::ALARM_ACCELERATION,
            0x73 => Position::ALARM_ACCIDENT,
            0x74 => Position::ALARM_IDLE,
            _ => return None,
        }
    } else {
        match value {
            0x01 => Position::ALARM_SOS,
            0x10 => Position::ALARM_LOW_BATTERY,
            0x11 => Position::ALARM_OVERSPEED,
            0x12 => Position::ALARM_MOVEMENT,
            0x13 => Position::ALARM_GEOFENCE_ENTER,
            0x14 => Position::ALARM_ACCIDENT,
            0x50 => Position::ALARM_POWER_OFF,
            0x53 => Position::ALARM_GPS_ANTENNA_CUT,
            0x72 => Position::ALARM_BRAKING,
            0x73 => Position::ALARM_ACCELERATION,
            _ => return None,
        }
    })
}

fn decode_regular(mut position: Position, sentence: &str) -> Result<Option<Position>> {
    let mut parser = Parser::new(&PATTERN, sentence);
    if !parser.matches() {
        return Ok(None);
    }

    let date_builder =
        DateBuilder::new().set_time(parser.next_int_or(0)?, parser.next_int_or(0)?, parser.next_int_or(0)?);

    position.set_valid(parser.next_str()? == "A");
    position.set_latitude(parser.next_coordinate()?)?;
    position.set_longitude(parser.next_coordinate()?)?;

    if parser.has_next() {
        position.set_speed(parser.next_double_or(0.0)?);
    }

    if parser.has_next() {
        position.set_course(parser.next_double_or(0.0)?);
    }

    let date_builder =
        date_builder.set_date_reverse(parser.next_int_or(0)?, parser.next_int_or(0)?, parser.next_int_or(0)?);
    position.set_time(date_builder.get_date());

    position.set(Position::KEY_HDOP, parser.next_double()?);

    if parser.has_next() {
        position.set_altitude(parser.next_double_or(0.0)?);
    }

    if parser.has_next() {
        let status = parser.next_hex_int_or(0)?;
        for i in 1..=5 {
            position.set(format!("{}{i}", Position::PREFIX_OUT), bits::check(status, i - 1));
        }
        for i in 1..=5 {
            position.set(format!("{}{i}", Position::PREFIX_IN), bits::check(status, i - 1 + 8));
        }
    }

    for i in 1..=8 {
        position.set(format!("{}{i}", Position::PREFIX_ADC), parser.next_hex_int()?);
    }

    position.set(Position::KEY_RSSI, parser.next_hex_int()?);
    position.set(Position::KEY_ODOMETER, parser.next_hex_long()?);
    position.set(Position::KEY_SATELLITES, parser.next_hex_int()?);
    position.set(Position::KEY_CARD, parser.next());
    position.set(Position::KEY_ODOMETER, parser.next_long()?);
    position.set(Position::KEY_DRIVER_UNIQUE_ID, parser.next());

    Ok(Some(position))
}

fn decode_rfid(mut position: Position, sentence: &str) -> Result<Option<Position>> {
    let mut parser = Parser::new(&PATTERN_RFID, sentence);
    if !parser.matches() {
        return Ok(None);
    }

    position.set_time(parser.next_date_time_as(DateTimeFormat::HmsDmy)?);

    position.set_valid(true);
    position.set_latitude(parser.next_coordinate()?)?;
    position.set_longitude(parser.next_coordinate()?)?;

    Ok(Some(position))
}

fn decode_obd(ctx: &Context, mut position: Position, sentence: &str) -> Result<Option<Position>> {
    let mut parser = Parser::new(&PATTERN_OBD, sentence);
    if !parser.matches() {
        return Ok(None);
    }

    ctx.last_location(&mut position, None);

    position.set(Position::KEY_BATTERY, parser.next_double()?);
    position.set(Position::KEY_RPM, parser.next_int()?);
    position.set(Position::KEY_OBD_SPEED, parser.next_int()?);
    position.set(Position::KEY_THROTTLE, parser.next_double()?);
    position.set(Position::KEY_ENGINE_LOAD, parser.next_double()?);
    position.set(Position::KEY_COOLANT_TEMP, parser.next_int()?);
    position.set(Position::KEY_FUEL_CONSUMPTION, parser.next_double()?);
    position.set("averageFuelConsumption", parser.next_double()?);
    position.set("drivingRange", parser.next_double()?);
    position.set(Position::KEY_ODOMETER, parser.next_double()?);
    position.set("singleFuelConsumption", parser.next_double()?);
    position.set(Position::KEY_FUEL_USED, parser.next_double()?);
    position.set(Position::KEY_DTCS, parser.next_int()?);
    position.set("hardAccelerationCount", parser.next_int()?);
    position.set("hardBrakingCount", parser.next_int()?);

    Ok(Some(position))
}

fn decode_obd_a(ctx: &Context, mut position: Position, sentence: &str) -> Result<Option<Position>> {
    let mut parser = Parser::new(&PATTERN_OBDA, sentence);
    if !parser.matches() {
        return Ok(None);
    }

    ctx.last_location(&mut position, None);

    position.set("totalIgnitionNo", parser.next_int_or(0)?);
    position.set("totalDrivingTime", parser.next_double_or(0.0)?);
    position.set("totalIdlingTime", parser.next_double_or(0.0)?);
    position.set("averageHotStartTime", parser.next_int_or(0)?);
    position.set("averageSpeed", parser.next_int_or(0)?);
    position.set("historyHighestSpeed", parser.next_int_or(0)?);
    position.set("historyHighestRpm", parser.next_int_or(0)?);
    position.set("totalHarshAccerleration", parser.next_int_or(0)?);
    position.set("totalHarshBrake", parser.next_int_or(0)?);

    Ok(Some(position))
}

fn decode_dtc(ctx: &Context, mut position: Position, sentence: &str) -> Position {
    ctx.last_location(&mut position, None);
    position.set(Position::KEY_DTCS, sentence.replace(',', " "));
    position
}

fn decode_retransmission(ctx: &Context, buf: &mut ByteBuf, session: &DeviceSession) -> Decoded {
    let mut positions = Vec::new();

    for _ in 0..buf.read_unsigned_byte()? {
        buf.read_unsigned_byte()?; // alarm

        let mut end_index = buf.index_of(buf.reader_index(), buf.writer_index(), b'\\');
        if end_index < 0 {
            end_index = buf.writer_index() - 4;
        }

        let sentence = buf.read_string(end_index - buf.reader_index())?;

        positions.extend(decode_regular(ctx.new_position(session), &sentence)?);

        if buf.readable_bytes() > 4 {
            buf.read_unsigned_byte()?; // delimiter
        }
    }

    Ok(Some(positions))
}

impl ProtocolDecoder for MeiligaoDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;
        buf.skip_bytes(2)?; // header
        buf.read_short()?; // length
        let id = buf.read_slice(7)?;
        let command = buf.read_unsigned_short()?;

        let response = match command {
            MSG_LOGIN => Some((MSG_LOGIN_RESPONSE, vec![0x01])),
            MSG_HEARTBEAT => Some((MSG_HEARTBEAT, vec![0x01])),
            MSG_SERVER => {
                let server = ctx.server(':').context("no server address")?;
                Some((MSG_SERVER, server.into_bytes()))
            }
            MSG_UPLOAD_PHOTO => {
                let image_index = buf.read_byte()? as u8;
                ctx.new_media_buffer();
                Some((MSG_UPLOAD_PHOTO_RESPONSE, vec![image_index]))
            }
            MSG_UPLOAD_COMPLETE => Some((MSG_RETRANSMISSION, vec![buf.read_byte()? as u8, 0, 0])),
            _ => None,
        };
        if let Some((kind, content)) = response {
            ctx.write(encode_message(id.as_slice(), kind, &content));
            return Ok(None);
        }

        let Some(session) = identify(ctx, &id)? else { return Ok(None) };

        if command == MSG_DATA_PHOTO {
            buf.read_byte()?; // image index
            buf.read_unsigned_short()?; // image footage
            buf.read_unsigned_byte()?; // total packets
            buf.read_unsigned_byte()?; // packet index

            let data = buf.read_bytes(buf.readable_bytes() - 2 - 2)?;
            ctx.append_media(&data)?;

            return Ok(None);
        }

        if command == MSG_RETRANSMISSION {
            return decode_retransmission(ctx, &mut buf, &session);
        }

        let mut position = ctx.new_position(&session);

        match command {
            MSG_ALARM => {
                let alarm_code = buf.read_unsigned_byte()?;
                position.add_alarm(decode_alarm(ctx.session_model(&session).as_deref(), alarm_code));
                match alarm_code {
                    0x02..=0x05 => position.set(format!("{}{alarm_code}", Position::PREFIX_IN), 1),
                    0x32..=0x35 => position.set(format!("{}{}", Position::PREFIX_IN, alarm_code - 0x30), 0),
                    _ => {}
                }
            }
            MSG_POSITION_LOGGED => buf.skip_bytes(6)?,
            MSG_RFID => {
                for i in 1..=15 {
                    let rfid = buf.read_unsigned_int()?;
                    if rfid != 0 {
                        let card = format!("{rfid:010}");
                        position.set(format!("card{i}"), &card);
                        position.set(Position::KEY_DRIVER_UNIQUE_ID, card);
                    }
                }
            }
            MSG_POSITION_IMAGE => {
                buf.read_byte()?; // image index
                buf.read_unsigned_byte()?; // image upload type
                position.set(Position::KEY_IMAGE, ctx.write_media_buffer(&session.unique_id, "jpg")?);
            }
            _ => {}
        }

        let sentence = buf.get_string(buf.reader_index(), buf.readable_bytes() - 4)?;

        let position = match command {
            MSG_POSITION | MSG_POSITION_LOGGED | MSG_ALARM | MSG_POSITION_IMAGE => decode_regular(position, &sentence)?,
            MSG_RFID => decode_rfid(position, &sentence)?,
            MSG_OBD_RT => decode_obd(ctx, position, &sentence)?,
            MSG_OBD_RTA => decode_obd_a(ctx, position, &sentence)?,
            MSG_DTC => Some(decode_dtc(ctx, position, &sentence)),
            _ => None,
        };
        Ok(position.map(|position| vec![position]))
    }
}

fleet_core::protocol_test!("meiligao", |pipeline, class, _args| match class {
    "MeiligaoFrameDecoder" => {
        pipeline.frame(MeiligaoFrameDecoder);
    }
    "MeiligaoProtocolDecoder" => {
        pipeline.decoder(MeiligaoDecoder);
    }
    "MeiligaoProtocolEncoder" => {
        pipeline.encoder(MeiligaoEncoder);
    }
    other => panic!("{other}"),
});
