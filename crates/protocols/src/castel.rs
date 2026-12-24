// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2015 - 2024 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("castel")
        .data_commands(&[Command::TYPE_ENGINE_STOP, Command::TYPE_ENGINE_RESUME])
        .tcp(|pipeline, _config| {
            pipeline
                .frame(LengthFieldBasedFrameDecoder::with_adjustment(MAX_FRAME_LENGTH, 2, 2, -4, 0).little_endian())
                .encoder(CastelEncoder)
                .decoder(CastelDecoder);
        })
        .udp(|pipeline, _config| {
            pipeline.encoder(CastelEncoder).decoder(CastelDecoder);
        })
}

const MSG_SC_LOGIN: i32 = 0x1001;
const MSG_SC_LOGIN_RESPONSE: i32 = 0x9001;
const MSG_SC_LOGOUT: i32 = 0x1002;
const MSG_SC_HEARTBEAT: i32 = 0x1003;
const MSG_SC_HEARTBEAT_RESPONSE: i32 = 0x9003;
const MSG_SC_GPS: i32 = 0x4001;
const MSG_SC_PID_DATA: i32 = 0x4002;
const MSG_SC_G_SENSOR: i32 = 0x4003;
const MSG_SC_OBD_DATA: i32 = 0x4005;
const MSG_SC_DTCS_PASSENGER: i32 = 0x4006;
const MSG_SC_DTCS_COMMERCIAL: i32 = 0x400B;
const MSG_SC_ALARM: i32 = 0x4007;
const MSG_SC_ALARM_RESPONSE: i32 = 0xC007;
const MSG_SC_CELL: i32 = 0x4008;
const MSG_SC_GPS_SLEEP: i32 = 0x4009;
const MSG_SC_FUEL: i32 = 0x400E;
const MSG_SC_COMPREHENSIVE: i32 = 0x401F;
const MSG_SC_AGPS_REQUEST: i32 = 0x5101;
const MSG_SC_QUERY_RESPONSE: i32 = 0xA002;
const MSG_SC_CURRENT_LOCATION: i32 = 0xB001;

const MSG_CC_LOGIN: i32 = 0x4001;
const MSG_CC_LOGIN_RESPONSE: i32 = 0x8001;
const MSG_CC_HEARTBEAT: i32 = 0x4206;
const MSG_CC_PETROL_CONTROL: i32 = 0x4583;
const MSG_CC_HEARTBEAT_RESPONSE: i32 = 0x8206;

/// Fields of a message header that replies repeat.
struct Header {
    version: i32,
    id: ByteBuf,
    kind: i32,
}

struct CastelDecoder;

impl ProtocolDecoder for CastelDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;

        let prefix = buf.read_unsigned_short_le()?;
        buf.read_unsigned_short_le()?; // length

        let version = if prefix == 0x4040 { buf.read_unsigned_byte()? } else { -1 };
        let header = Header { version, id: buf.read_slice(20)?, kind: buf.read_unsigned_short()? };

        let id = header.id.to_ascii();
        let Some(session) = ctx.device_session(&[id.trim_matches(|c: char| c <= ' ')])? else { return Ok(None) };

        match version {
            -1 => decode_mpip(ctx, &mut buf, &header, &session),
            3 | 4 => decode_sc(ctx, &mut buf, &header, &session),
            _ => decode_cc(ctx, &mut buf, &header, &session),
        }
    }
}

fn pid_length(pid: i32) -> Option<i32> {
    Some(match pid {
        0x04..=0x09
        | 0x0b
        | 0x0d..=0x0f
        | 0x11..=0x13
        | 0x1c..=0x1e
        | 0x2c..=0x30
        | 0x33
        | 0x43
        | 0x45..=0x4c
        | 0x51
        | 0x52
        | 0x5a => 1,
        0x02
        | 0x03
        | 0x0a
        | 0x0c
        | 0x10
        | 0x14..=0x1b
        | 0x1f
        | 0x21..=0x23
        | 0x31
        | 0x32
        | 0x3c..=0x3f
        | 0x42
        | 0x44
        | 0x4d
        | 0x4e
        | 0x50
        | 0x53..=0x59
        | 0x9d => 2,
        0x00 | 0x01 | 0x20 | 0x24..=0x2b | 0x34..=0x3b | 0x40 | 0x41 | 0x4f | 0x67 | 0xa6 => 4,
        _ => return None,
    })
}

fn read_position(ctx: &Context, session: &DeviceSession, buf: &mut ByteBuf) -> Result<Position> {
    let mut position = ctx.new_position(session);

    let date = DateBuilder::new()
        .set_date_reverse(buf.read_unsigned_byte()?, buf.read_unsigned_byte()?, buf.read_unsigned_byte()?)
        .set_time(buf.read_unsigned_byte()?, buf.read_unsigned_byte()?, buf.read_unsigned_byte()?);
    position.set_time(date.get_date());

    let lat = buf.read_unsigned_int_le()? as f64 / 3600000.0;
    let lon = buf.read_unsigned_int_le()? as f64 / 3600000.0;
    position.set_speed(units::knots_from_cps(buf.read_unsigned_short_le()? as f64));
    position.set_course(buf.read_unsigned_short_le()? as f64 / 10.0);

    let flags = buf.read_unsigned_byte()?;
    position.set_latitude(if flags & 0x02 == 0 { -lat } else { lat })?;
    position.set_longitude(if flags & 0x01 == 0 { -lon } else { lon })?;
    position.set_valid(flags & 0x0C > 0);
    position.set(Position::KEY_SATELLITES, flags >> 4);

    Ok(position)
}

fn create_position(ctx: &Context, session: &DeviceSession) -> Position {
    let mut position = ctx.new_position(session);
    ctx.last_location(&mut position, None);
    position
}

fn read_cell(ctx: &Context, buf: &mut ByteBuf) -> Result<Network> {
    let config = ctx.config();
    let (mcc, mnc) = (config.get_i32(&keys::GEOLOCATION_MCC), config.get_i32(&keys::GEOLOCATION_MNC));
    let (lac, cid) = (buf.read_unsigned_short_le()?, buf.read_unsigned_short_le()?);
    Ok(CellTower::new(mcc, mnc, lac, cid as i64).into())
}

fn decode_obd(position: &mut Position, buf: &mut ByteBuf, groups: bool) -> Result<()> {
    let count = buf.read_unsigned_byte()?;

    let mut pids = Vec::new();
    for _ in 0..count {
        pids.push(buf.read_unsigned_short_le()? & 0xff);
    }

    if groups {
        buf.read_unsigned_byte()?; // group count
        buf.read_unsigned_byte()?; // group size
    }

    for pid in pids {
        let value = match pid_length(pid) {
            Some(1) => buf.read_unsigned_byte()?,
            Some(2) => buf.read_unsigned_short_le()?,
            Some(_) => buf.read_int_le()?,
            None => bail!("Unknown PID 0x{pid:02x}"),
        };
        position.add(obd::decode_data(pid, value as i64, false));
    }

    Ok(())
}

fn decode_stat(position: &mut Position, buf: &mut ByteBuf) -> Result<()> {
    buf.read_unsigned_int_le()?; // ACC ON time
    buf.read_unsigned_int_le()?; // UTC time
    position.set(Position::KEY_ODOMETER, buf.read_unsigned_int_le()?);
    position.set(Position::KEY_ODOMETER_TRIP, buf.read_unsigned_int_le()?);
    position.set(Position::KEY_FUEL_CONSUMPTION, buf.read_unsigned_int_le()?);
    buf.read_unsigned_short_le()?; // current fuel consumption

    let state = buf.read_unsigned_int_le()?;
    position.add_alarm(bits::check(state, 4).then_some(Position::ALARM_ACCELERATION));
    position.add_alarm(bits::check(state, 5).then_some(Position::ALARM_BRAKING));
    position.add_alarm(bits::check(state, 6).then_some(Position::ALARM_IDLE));
    position.set(Position::KEY_IGNITION, bits::check(state, 2 * 8 + 2));
    position.set(Position::KEY_STATUS, state);

    buf.skip_bytes(8)
}

/// Ends a message with its checksum and line break.
fn finish(mut message: ByteBuf) -> ByteBuf {
    let crc = checksum::crc16(checksum::CRC16_X25, message.as_slice());
    message.write_short_le(crc).write_byte(0x0D).write_byte(0x0A);
    message
}

fn send_response(ctx: &mut Context, header: &Header, kind: i32, content: &ByteBuf) {
    let length = 2 + 2 + 1 + header.id.readable_bytes() + 2 + 2 + 2 + content.readable_bytes();
    let mut response = ByteBuf::new();
    response
        .write_string("@@")
        .write_short_le(length)
        .write_byte(header.version)
        .write_buf(&header.id)
        .write_short(kind)
        .write_buf(content);
    ctx.write(finish(response));
}

fn send_mpip_response(ctx: &mut Context, header: &Header, kind: i32) {
    let length = 2 + 2 + header.id.readable_bytes() + 2 + 4 + 8 + 2 + 2;
    let mut response = ByteBuf::new();
    response
        .write_string("@@")
        .write_short_le(length)
        .write_buf(&header.id)
        .write_short(kind)
        .write_int_le(0)
        .write_bytes(&[0xff; 8]);
    ctx.write(finish(response));
}

fn decode_alarm(position: &mut Position, alarm: i32) {
    match alarm {
        0x01 => position.add_alarm(Position::ALARM_OVERSPEED),
        0x02 => position.add_alarm(Position::ALARM_LOW_POWER),
        0x03 => position.add_alarm(Position::ALARM_TEMPERATURE),
        0x04 => position.add_alarm(Position::ALARM_ACCELERATION),
        0x05 => position.add_alarm(Position::ALARM_BRAKING),
        0x06 => position.add_alarm(Position::ALARM_IDLE),
        0x07 => position.add_alarm(Position::ALARM_TOW),
        0x08 => position.add_alarm(Position::ALARM_HIGH_RPM),
        0x09 => position.add_alarm(Position::ALARM_POWER_ON),
        0x0B => position.add_alarm(Position::ALARM_LANE_CHANGE),
        0x0C => position.add_alarm(Position::ALARM_CORNERING),
        0x0D => position.add_alarm(Position::ALARM_FATIGUE_DRIVING),
        0x0E => position.add_alarm(Position::ALARM_POWER_OFF),
        0x11 => position.add_alarm(Position::ALARM_ACCIDENT),
        0x12 => position.add_alarm(Position::ALARM_TAMPERING),
        0x16 => position.set(Position::KEY_IGNITION, true),
        0x17 => position.set(Position::KEY_IGNITION, false),
        0x1C => position.add_alarm(Position::ALARM_VIBRATION),
        _ => {}
    }
}

fn decode_sc(ctx: &mut Context, buf: &mut ByteBuf, header: &Header, session: &DeviceSession) -> Decoded {
    let kind = header.kind;

    let position = match kind {
        MSG_SC_HEARTBEAT => {
            send_response(ctx, header, MSG_SC_HEARTBEAT_RESPONSE, &ByteBuf::new());
            return Ok(None);
        }
        MSG_SC_LOGIN
        | MSG_SC_LOGOUT
        | MSG_SC_GPS
        | MSG_SC_ALARM
        | MSG_SC_CURRENT_LOCATION
        | MSG_SC_FUEL
        | MSG_SC_COMPREHENSIVE => return decode_sc_locations(ctx, buf, header, session),
        MSG_SC_GPS_SLEEP => {
            buf.read_unsigned_int_le()?; // device time
            read_position(ctx, session, buf)?
        }
        MSG_SC_AGPS_REQUEST => read_position(ctx, session, buf)?,
        MSG_SC_PID_DATA => {
            let mut position = create_position(ctx, session);
            decode_stat(&mut position, buf)?;
            buf.read_unsigned_short_le()?; // sample rate
            decode_obd(&mut position, buf, true)?;
            position
        }
        MSG_SC_G_SENSOR => {
            let mut position = create_position(ctx, session);
            decode_stat(&mut position, buf)?;
            buf.read_unsigned_short_le()?; // sample rate

            let mut samples = Vec::new();
            for _ in 0..buf.read_unsigned_byte()? {
                let mut axes = Vec::new();
                for _ in 0..3 {
                    axes.push(java::double_to_string(buf.read_short_le()? as f64 * 0.015625));
                }
                samples.push(format!("[{}]", axes.join(",")));
            }
            position.set(Position::KEY_G_SENSOR, format!("[{}]", samples.join(",")));
            position
        }
        MSG_SC_DTCS_PASSENGER | MSG_SC_DTCS_COMMERCIAL => {
            let mut position = create_position(ctx, session);
            decode_stat(&mut position, buf)?;
            buf.read_unsigned_byte()?; // flag

            let mut codes = Vec::new();
            for _ in 0..buf.read_unsigned_byte()? {
                codes.push(obd::decode_code(buf.read_unsigned_short_le()?));
                if kind == MSG_SC_DTCS_COMMERCIAL {
                    buf.read_unsigned_byte()?; // attribute
                    buf.read_unsigned_byte()?; // occurrence
                }
            }
            position.set(Position::KEY_DTCS, codes.join(" "));
            position
        }
        MSG_SC_OBD_DATA => {
            let mut position = create_position(ctx, session);
            decode_stat(&mut position, buf)?;
            buf.read_unsigned_byte()?; // flag
            decode_obd(&mut position, buf, false)?;
            position
        }
        MSG_SC_CELL => {
            let mut position = create_position(ctx, session);
            decode_stat(&mut position, buf)?;
            position.set_network(read_cell(ctx, buf)?);
            position
        }
        MSG_SC_QUERY_RESPONSE => {
            let mut position = create_position(ctx, session);

            buf.read_unsigned_short_le()?; // index
            buf.read_unsigned_byte()?; // response count
            buf.read_unsigned_byte()?; // response index

            for _ in 0..buf.read_unsigned_byte()? {
                buf.read_unsigned_short_le()?; // tag of a failure
            }
            for _ in 0..buf.read_unsigned_byte()? {
                buf.read_unsigned_short_le()?; // tag
                let length = buf.read_unsigned_short_le()?;
                position.set(Position::KEY_RESULT, buf.read_string(length)?);
            }
            position
        }
        _ => return Ok(None),
    };

    Ok(Some(vec![position]))
}

fn decode_sc_locations(ctx: &mut Context, buf: &mut ByteBuf, header: &Header, session: &DeviceSession) -> Decoded {
    let kind = header.kind;

    match kind {
        MSG_SC_LOGIN => {
            let mut response = ByteBuf::new();
            response.write_int_le(-1).write_short_le(0).write_int_le((Date::now().millis() / 1000) as i32);
            send_response(ctx, header, MSG_SC_LOGIN_RESPONSE, &response);
        }
        MSG_SC_GPS => {
            buf.read_unsigned_byte()?; // historical
        }
        MSG_SC_COMPREHENSIVE => {
            buf.read_unsigned_byte()?; // historical
            buf.read_unsigned_int_le()?; // index
        }
        MSG_SC_ALARM => {
            let mut response = ByteBuf::new();
            response.write_int_le(buf.read_int_le()?); // alarm index
            send_response(ctx, header, MSG_SC_ALARM_RESPONSE, &response);
        }
        MSG_SC_CURRENT_LOCATION => {
            buf.read_unsigned_short_le()?;
        }
        _ => {}
    }

    buf.read_unsigned_int_le()?; // ACC ON time
    buf.read_unsigned_int_le()?; // UTC time
    let odometer = buf.read_unsigned_int_le()?;
    let trip_odometer = buf.read_unsigned_int_le()?;
    let fuel_consumption = buf.read_unsigned_int_le()?;
    buf.read_unsigned_short_le()?; // current fuel consumption
    let status = buf.read_unsigned_int_le()?;
    buf.skip_bytes(8)?;

    let mut positions = Vec::new();
    for _ in 0..buf.read_unsigned_byte()? {
        let mut position = read_position(ctx, session, buf)?;
        position.set(Position::KEY_ODOMETER, odometer);
        position.set(Position::KEY_ODOMETER_TRIP, trip_odometer);
        position.set(Position::KEY_FUEL_CONSUMPTION, fuel_consumption);
        position.set(Position::KEY_STATUS, status);
        positions.push(position);
    }

    match kind {
        MSG_SC_ALARM => {
            for _ in 0..buf.read_unsigned_byte()? {
                if buf.read_unsigned_byte()? != 0 {
                    let event = buf.read_unsigned_byte()?;
                    positions.iter_mut().for_each(|position| decode_alarm(position, event));
                    buf.read_unsigned_short_le()?; // description
                    buf.read_unsigned_short_le()?; // threshold
                }
            }
        }
        MSG_SC_FUEL => {
            for position in &mut positions {
                position.set(format!("{}1", Position::PREFIX_ADC), buf.read_unsigned_short_le()?);
            }
        }
        MSG_SC_COMPREHENSIVE => match positions.last_mut() {
            Some(position) => decode_comprehensive(position, buf)?,
            // Without a location Traccar reads the values but reports nothing.
            None => decode_comprehensive(&mut create_position(ctx, session), buf)?,
        },
        _ => {}
    }

    Ok((!positions.is_empty()).then_some(positions))
}

fn decode_comprehensive(position: &mut Position, buf: &mut ByteBuf) -> Result<()> {
    while buf.readable_bytes() > 4 {
        let tag = buf.read_unsigned_short_le()?;
        let length = buf.read_unsigned_short_le()?;
        match tag {
            0x0002 => {
                for _ in 0..buf.read_unsigned_byte()? {
                    let pid_tag = buf.read_unsigned_short_le()?;
                    let pid_length = buf.read_unsigned_short_le()?;
                    position.set(format!("pid{pid_tag}"), buf.read_hex(pid_length)?);
                }
            }
            0x0006 => {
                buf.read_unsigned_byte()?; // fault flag
                for i in 1..=buf.read_unsigned_byte()? {
                    position.set(format!("fault{i}"), buf.read_unsigned_short_le()?);
                }
            }
            0x0007 => {
                buf.read_unsigned_int_le()?; // alarm index
                for _ in 0..buf.read_unsigned_byte()? {
                    let alarm_flag = buf.read_unsigned_byte()?;
                    let event = buf.read_unsigned_byte()?;
                    if alarm_flag > 0 {
                        decode_alarm(position, event);
                    }
                    buf.read_unsigned_short_le()?; // description
                    buf.read_unsigned_short_le()?; // threshold
                }
            }
            0x000B => {
                buf.read_unsigned_byte()?; // fault flag
                for i in 1..=buf.read_unsigned_byte()? {
                    position.set(format!("fault{i}"), buf.read_unsigned_int_le()?);
                }
                buf.read_unsigned_short_le()?; // mil status
            }
            0x0010 => position.set(Position::KEY_DEVICE_TEMP, buf.read_short_le()? as f64 / 10.0),
            0x0011..=0x0014 => {
                let temperature = buf.read_short_le()? as f64 / 10.0;
                position.set(format!("{}{}", Position::PREFIX_TEMP, tag - 0x0010), temperature);
            }
            0x0020 => position.set(Position::KEY_POWER, buf.read_unsigned_short_le()? as f64 / 100.0),
            0x0021 => position.set(Position::KEY_BATTERY, buf.read_unsigned_short_le()? as f64 / 100.0),
            // 0x0004 lists the supported data streams, 0x0005 is a snapshot.
            _ => buf.skip_bytes(length)?,
        }
    }
    Ok(())
}

fn read_cc_position(ctx: &Context, buf: &mut ByteBuf, session: &DeviceSession) -> Result<Position> {
    let mut position = read_position(ctx, session, buf)?;

    position.set(Position::KEY_STATUS, buf.read_unsigned_int_le()?);
    position.set(Position::KEY_BATTERY, buf.read_unsigned_byte()?);
    position.set(Position::KEY_ODOMETER, buf.read_unsigned_int_le()?);

    buf.read_unsigned_byte()?; // geo-fencing id
    buf.read_unsigned_byte()?; // geo-fencing flags
    buf.read_unsigned_byte()?; // additional flags

    Ok(position)
}

fn decode_cc(ctx: &mut Context, buf: &mut ByteBuf, header: &Header, session: &DeviceSession) -> Decoded {
    match header.kind {
        MSG_CC_HEARTBEAT => {
            send_response(ctx, header, MSG_CC_HEARTBEAT_RESPONSE, &ByteBuf::new());

            buf.read_unsigned_byte()?; // 0x01 for history

            let mut positions = Vec::new();
            for _ in 0..buf.read_unsigned_byte()? {
                let mut position = read_cc_position(ctx, buf, session)?;
                position.set_network(read_cell(ctx, buf)?);
                positions.push(position);
            }
            Ok(Some(positions))
        }
        MSG_CC_LOGIN => {
            send_response(ctx, header, MSG_CC_LOGIN_RESPONSE, &ByteBuf::new());

            // The cell and two version strings that follow are not read.
            Ok(Some(vec![read_cc_position(ctx, buf, session)?]))
        }
        _ => Ok(None),
    }
}

fn decode_mpip(ctx: &mut Context, buf: &mut ByteBuf, header: &Header, session: &DeviceSession) -> Decoded {
    match header.kind {
        0x4001 => send_response(ctx, header, header.kind, &ByteBuf::new()),
        0x2001 => {
            send_mpip_response(ctx, header, 0x1001);

            buf.read_unsigned_int_le()?; // index
            buf.read_unsigned_int_le()?; // unix time
            buf.read_unsigned_byte()?;
        }
        0x4201 | 0x4202 | 0x4206 => {}
        0x4204 => {
            let mut positions = Vec::new();
            for _ in 0..8 {
                positions.push(read_position(ctx, session, buf)?);
                buf.skip_bytes(31)?;
            }
            return Ok(Some(positions));
        }
        _ => return Ok(None),
    }

    Ok(Some(vec![read_position(ctx, session, buf)?]))
}

struct CastelEncoder;

fn encode_content(unique_id: &str, kind: i32, content: &[u8]) -> Result<ByteBuf> {
    let padding = 20 - java::len(unique_id);
    if padding < 0 {
        bail!("device identifier is longer than 20 characters");
    }

    let mut buf = ByteBuf::new();
    buf.write_string("@@")
        .write_short_le(2 + 2 + 1 + 20 + 2 + content.len() as i32 + 2 + 2) // length
        .write_byte(1) // protocol version
        .write_string(unique_id)
        .write_zero(padding)
        .write_short(kind)
        .write_bytes(content);
    Ok(finish(buf))
}

impl ProtocolEncoder for CastelEncoder {
    fn encode(&mut self, ctx: &mut Context, command: &mut Command) -> Result<Option<Message>> {
        let state = match command.kind.as_str() {
            Command::TYPE_ENGINE_STOP => 1,
            Command::TYPE_ENGINE_RESUME => 0,
            _ => return Ok(None),
        };
        let unique_id = ctx.unique_id(command.device_id)?;
        Ok(Some(encode_content(&unique_id, MSG_CC_PETROL_CONTROL, &[state])?.into()))
    }
}

fleet_core::protocol_test!("castel", |pipeline, class, _args| match class {
    "CastelProtocolDecoder" => {
        pipeline.decoder(CastelDecoder);
    }
    "CastelProtocolEncoder" => {
        pipeline.encoder(CastelEncoder);
    }
    other => panic!("{other}"),
});
