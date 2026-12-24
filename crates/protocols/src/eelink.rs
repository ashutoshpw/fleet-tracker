// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2014 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use std::collections::HashMap;

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("eelink")
        .data_commands(&[
            Command::TYPE_CUSTOM,
            Command::TYPE_POSITION_SINGLE,
            Command::TYPE_ENGINE_STOP,
            Command::TYPE_ENGINE_RESUME,
            Command::TYPE_REBOOT_DEVICE,
            Command::TYPE_GET_VERSION,
            Command::TYPE_GET_DEVICE_STATUS,
            Command::TYPE_IDENTIFICATION,
            Command::TYPE_CONFIGURATION,
        ])
        .tcp(|pipeline, _config| {
            pipeline
                .frame(LengthFieldBasedFrameDecoder::new(MAX_FRAME_LENGTH, 3, 2))
                .encoder(EelinkEncoder::new(false))
                .decoder(EelinkDecoder);
        })
        .udp(|pipeline, _config| {
            pipeline.encoder(EelinkEncoder::new(true)).decoder(EelinkDecoder);
        })
}

const HEADER_ITER: i32 = 0x2828;

const MSG_LOGIN: i32 = 0x01;
const MSG_GPS: i32 = 0x02;
const MSG_HEARTBEAT: i32 = 0x03;
const MSG_ALARM: i32 = 0x04;
const MSG_STATE: i32 = 0x05;
const MSG_SMS: i32 = 0x06;
const MSG_OBD: i32 = 0x07;
const MSG_DOWNLINK: i32 = 0x80;
const MSG_DATA: i32 = 0x81;

const MSG_NORMAL: i32 = 0x12;
const MSG_WARNING: i32 = 0x14;
const MSG_REPORT: i32 = 0x15;
const MSG_OBD_CODE: i32 = 0x19;
const MSG_PARAM_SET: i32 = 0x1B;
const MSG_IDLE_TIME: i32 = 0x3B;

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("Lat:")
        .number("([NS])(d+.d+)") // latitude
        .any()
        .text("Lon:")
        .number("([EW])(d+.d+)") // longitude
        .any()
        .text("Course:")
        .number("(d+.d+)") // course
        .any()
        .text("Speed:")
        .number("(d+.d+)") // speed
        .any()
        .expression("Date ?Time:")
        .number("(dddd)-(dd)-(dd) ") // date
        .number("(dd):(dd):(dd)") // time
        .compile()
});

/// Header of the last message from each device, which decides the form of its commands.
#[derive(Default)]
struct Headers(HashMap<i64, i32>);

struct EelinkDecoder;

impl ProtocolDecoder for EelinkDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;

        let mut unique_id = None;
        let session = if buf.get_byte(0)? == b'E' as i32 && buf.get_byte(1)? == b'L' as i32 {
            buf.skip_bytes(2 + 2 + 2)?; // udp header
            let id = read_id(&mut buf)?;
            let session = ctx.device_session(&[&id])?;
            unique_id = Some(id);
            session
        } else {
            ctx.existing_session()?
        };

        let mut positions = Vec::new();
        while buf.is_readable() {
            positions.extend(decode_package(ctx, &mut buf, unique_id.as_deref(), session.clone())?);
        }
        Ok((!positions.is_empty()).then_some(positions))
    }
}

fn read_id(buf: &mut ByteBuf) -> Result<String> {
    Ok(buf.read_hex(8)?.split_off(1))
}

/// Six bytes as a MAC address with colons.
pub(crate) fn read_mac(buf: &mut ByteBuf) -> Result<String> {
    let bytes = buf.read_bytes(6)?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(":"))
}

fn decode_package(
    ctx: &mut Context,
    buf: &mut ByteBuf,
    unique_id: Option<&str>,
    session: Option<SessionRef>,
) -> Result<Option<Position>> {
    let header = buf.read_unsigned_short()?;
    let kind = buf.read_unsigned_byte()?;
    let length = buf.read_unsigned_short()?;
    let mut buf = buf.read_slice(length)?;
    let index = buf.read_unsigned_short()?;

    let session = match session {
        None if kind == MSG_LOGIN => ctx.device_session(&[&read_id(&mut buf)?])?,
        session => session,
    };

    if let Some(session) = &session {
        ctx.state::<Headers>().0.insert(session.device_id, header);
    }

    if ctx.has_channel() && kind != MSG_GPS && kind != MSG_DATA {
        let mut content = ByteBuf::new();
        if kind == MSG_LOGIN {
            content
                .write_int((Date::now().millis() / 1000) as i32)
                .write_short(1) // protocol version
                .write_byte(0); // action mask
        } else if header == HEADER_ITER && kind == MSG_PARAM_SET {
            content.write_byte(0); // next
        }
        let datagram = ctx.channel().is_some_and(|channel| channel.datagram);
        let response = encode_content(datagram, header, unique_id, kind, index, &content)?;
        ctx.write(response);
    }

    if kind == MSG_LOGIN {
        return Ok(None);
    }
    let Some(session) = session else { return Ok(None) };
    let mut position = ctx.new_position(&session);

    match kind {
        MSG_GPS | MSG_ALARM | MSG_STATE | MSG_SMS => decode_old(&mut position, &mut buf, kind, index)?,
        MSG_NORMAL..=MSG_OBD_CODE | MSG_IDLE_TIME => {
            decode_new(ctx, &mut position, &mut buf, header == HEADER_ITER, kind, index)?;
        }
        _ if kind == MSG_HEARTBEAT && buf.readable_bytes() >= 2 || kind == MSG_OBD && buf.readable_bytes() == 4 => {
            ctx.last_location(&mut position, None);
            decode_status(&mut position, buf.read_unsigned_short()?);
        }
        MSG_OBD => decode_obd(ctx, &mut position, &mut buf)?,
        MSG_DOWNLINK => decode_result(ctx, &mut position, &mut buf, header == HEADER_ITER, index)?,
        _ => return Ok(None),
    }
    Ok(Some(position))
}

fn decode_alarm(value: i32) -> Option<&'static str> {
    Some(match value {
        0x01 => Position::ALARM_POWER_OFF,
        0x02 => Position::ALARM_SOS,
        0x03 => Position::ALARM_LOW_BATTERY,
        0x04 => Position::ALARM_VIBRATION,
        0x05 => Position::ALARM_MOVEMENT,
        0x08 | 0x09 => Position::ALARM_GPS_ANTENNA_CUT,
        0x24 => Position::ALARM_POWER_RESTORED,
        0x25 => Position::ALARM_REMOVING,
        0x81 => Position::ALARM_LOW_SPEED,
        0x80 | 0x82 => Position::ALARM_OVERSPEED,
        0x83 => Position::ALARM_GEOFENCE_ENTER,
        0x84 => Position::ALARM_GEOFENCE_EXIT,
        0x85 => Position::ALARM_ACCIDENT,
        0x86 => Position::ALARM_FALL_DOWN,
        0x87 => Position::ALARM_LOW_POWER,
        _ => return None,
    })
}

fn decode_status(position: &mut Position, status: i32) {
    if bits::check(status, 1) {
        position.set(Position::KEY_IGNITION, bits::check(status, 2));
    }
    if bits::check(status, 3) {
        position.set(Position::KEY_ARMED, bits::check(status, 4));
    }
    if bits::check(status, 5) {
        position.set(Position::KEY_BLOCKED, !bits::check(status, 6));
    }
    if bits::check(status, 7) {
        position.set(Position::KEY_CHARGE, bits::check(status, 8));
    }
    position.set(Position::KEY_STATUS, status);
}

fn decode_old(position: &mut Position, buf: &mut ByteBuf, kind: i32, index: i32) -> Result<()> {
    position.set(Position::KEY_INDEX, index);

    position.set_time(Date::from_seconds(buf.read_unsigned_int()?));
    position.set_latitude(buf.read_int()? as f64 / 1800000.0)?;
    position.set_longitude(buf.read_int()? as f64 / 1800000.0)?;
    position.set_speed(units::knots_from_kph(buf.read_unsigned_byte()? as f64));
    position.set_course(buf.read_unsigned_short()? as f64);

    position.set_network(Network::from(CellTower::new(
        buf.read_unsigned_short()?,
        buf.read_unsigned_short()?,
        buf.read_unsigned_short()?,
        buf.read_unsigned_medium()? as i64,
    )));

    position.set_valid(buf.read_unsigned_byte()? & 0x01 != 0);

    match kind {
        MSG_GPS => {
            if buf.readable_bytes() >= 2 {
                decode_status(position, buf.read_unsigned_short()?);
            }
            if buf.readable_bytes() >= 2 * 4 {
                position.set(Position::KEY_BATTERY, buf.read_unsigned_short()? as f64 / 1000.0);
                position.set(Position::KEY_RSSI, buf.read_unsigned_short()?);
                position.set(format!("{}1", Position::PREFIX_ADC), buf.read_unsigned_short()?);
                position.set(format!("{}2", Position::PREFIX_ADC), buf.read_unsigned_short()?);
            }
        }
        MSG_ALARM => position.add_alarm(decode_alarm(buf.read_unsigned_byte()?)),
        MSG_STATE => {
            let status_type = buf.read_unsigned_byte()?;
            position.set(Position::KEY_EVENT, status_type);
            if matches!(status_type, 0x01..=0x03) {
                buf.read_unsigned_int()?; // device time
                if buf.readable_bytes() >= 2 {
                    decode_status(position, buf.read_unsigned_short()?);
                }
            }
        }
        _ => {}
    }
    Ok(())
}

fn decode_network(buf: &mut ByteBuf, flags: i32, iter: bool) -> Result<Network> {
    fn read_tower(buf: &mut ByteBuf, mcc: i32, mnc: i32) -> Result<CellTower> {
        let lac = buf.read_unsigned_short()?;
        let cid = buf.read_unsigned_int()?;
        Ok(CellTower::with_signal(mcc, mnc, lac, cid, buf.read_unsigned_byte()?))
    }
    fn read_access_point(buf: &mut ByteBuf) -> Result<WifiAccessPoint> {
        let mac = read_mac(buf)?;
        Ok(WifiAccessPoint::new(mac, buf.read_byte()?))
    }

    let mut network = Network::new();
    let (mut mcc, mut mnc) = (0, 0);

    if bits::check(flags, 1) {
        mcc = buf.read_unsigned_short()?;
        mnc = buf.read_unsigned_short()?;
        network.add_cell_tower(read_tower(buf, mcc, mnc)?);
    }
    if bits::check(flags, 2) {
        network.add_cell_tower(read_tower(buf, mcc, mnc)?);
    }
    if bits::check(flags, 3) {
        network.add_cell_tower(read_tower(buf, mcc, mnc)?);
    }
    if bits::check(flags, 4) {
        if iter {
            network.add_cell_tower(read_tower(buf, mcc, mnc)?);
        } else {
            network.add_wifi_access_point(read_access_point(buf)?);
        }
    }
    if bits::check(flags, 5) {
        network.add_wifi_access_point(read_access_point(buf)?);
    }
    if bits::check(flags, 6) {
        network.add_wifi_access_point(read_access_point(buf)?);
    }
    if bits::check(flags, 7) {
        buf.read_unsigned_byte()?; // radio access technology
        let count = buf.read_unsigned_byte()?;
        let cell_count = bits::to(count, 3);
        if cell_count > 0 {
            let mcc = buf.read_unsigned_short()?;
            let mnc = buf.read_unsigned_short()?;
            let lac = buf.read_unsigned_short()?;
            buf.read_unsigned_short()?; // tac
            let cid = buf.read_unsigned_int()?;
            buf.read_unsigned_short()?; // ta
            buf.read_unsigned_short()?; // physical cid
            buf.read_unsigned_short()?; // e-arfcn
            network.add_cell_tower(CellTower::with_signal(mcc, mnc, lac, cid, buf.read_byte()?));
            buf.skip_bytes((cell_count - 1) * 5)?;
        }
        for _ in 0..bits::between(count, 3, 7) {
            network.add_wifi_access_point(read_access_point(buf)?);
        }
    }
    Ok(network)
}

fn decode_new(
    ctx: &Context,
    position: &mut Position,
    buf: &mut ByteBuf,
    iter: bool,
    kind: i32,
    index: i32,
) -> Result<()> {
    position.set(Position::KEY_INDEX, index);

    position.set_time(Date::from_seconds(buf.read_unsigned_int()?));

    let flags = buf.read_unsigned_byte()?;

    if bits::check(flags, 0) {
        position.set_latitude(buf.read_int()? as f64 / 1800000.0)?;
        position.set_longitude(buf.read_int()? as f64 / 1800000.0)?;
        position.set_altitude(buf.read_short()? as f64);
        position.set_speed(units::knots_from_kph(buf.read_unsigned_short()? as f64));
        position.set_course(buf.read_unsigned_short()? as f64);
        position.set(Position::KEY_SATELLITES, buf.read_unsigned_byte()?);
    } else {
        let time = position.device_time;
        ctx.last_location(position, time);
    }

    let network = decode_network(buf, flags, iter)?;
    if network.cell_towers.is_some() || network.wifi_access_points.is_some() {
        position.set_network(network);
    }

    let mut report_type = -1;
    if kind == MSG_WARNING {
        position.add_alarm(decode_alarm(buf.read_unsigned_byte()?));
    } else if kind == MSG_REPORT {
        report_type = buf.read_unsigned_byte()?;
    }

    if matches!(kind, MSG_NORMAL | MSG_WARNING | MSG_REPORT | MSG_IDLE_TIME) {
        let status = buf.read_unsigned_short()?;
        position.set_valid(bits::check(status, 0));
        if bits::check(status, 1) {
            position.set(Position::KEY_IGNITION, bits::check(status, 2));
        }
        if bits::check(status, 3) {
            position.set(Position::KEY_ARMED, bits::check(status, 4));
            position.set(Position::KEY_MOTION, bits::check(status, 9));
        }
        if bits::check(status, 5) {
            position.set(Position::KEY_BLOCKED, bits::check(status, 6) != iter);
        }
        if bits::check(status, 7) {
            position.set(Position::KEY_CHARGE, bits::check(status, 8));
        }
        position.set(Position::KEY_GPS, bits::check(status, 10));
        position.set(Position::KEY_STATUS, status);
    }

    if iter {
        decode_iter_values(position, buf, kind, report_type)
    } else if kind == MSG_NORMAL {
        decode_normal_values(position, buf)
    } else {
        Ok(())
    }
}

fn decode_iter_values(position: &mut Position, buf: &mut ByteBuf, kind: i32, report_type: i32) -> Result<()> {
    if kind == MSG_REPORT {
        if report_type == 1 || report_type == 2 {
            position.set(Position::KEY_IGNITION, report_type == 1);
        }
        position.set(Position::KEY_EVENT, report_type);
    }
    if kind == MSG_WARNING || kind == MSG_REPORT {
        position.set(Position::KEY_ODOMETER, buf.read_unsigned_int()?);
        position.set(Position::KEY_HOURS, buf.read_unsigned_int()? * 1000);
    }
    position.set(Position::KEY_BATTERY, buf.read_unsigned_short()? as f64 / 1000.0);
    position.set(format!("{}1", Position::PREFIX_ADC), buf.read_unsigned_short()? as f64 / 100.0);
    position.set(format!("{}2", Position::PREFIX_ADC), buf.read_unsigned_short()? as f64 / 100.0);
    if kind == MSG_NORMAL {
        position.set(Position::KEY_ODOMETER, buf.read_unsigned_int()?);
        buf.skip_bytes(20)?; // counters and reserved
        position.set(Position::KEY_HOURS, buf.read_unsigned_int()? * 1000);
    } else if kind == MSG_IDLE_TIME {
        position.set("idleTime", buf.read_unsigned_short()?);
    }
    Ok(())
}

fn decode_normal_values(position: &mut Position, buf: &mut ByteBuf) -> Result<()> {
    if buf.readable_bytes() >= 2 {
        position.set(Position::KEY_BATTERY, buf.read_unsigned_short()? as f64 / 1000.0);
    }

    if buf.readable_bytes() >= 4 {
        position.set(format!("{}0", Position::PREFIX_ADC), buf.read_unsigned_short()?);
        position.set(format!("{}1", Position::PREFIX_ADC), buf.read_unsigned_short()?);
    }

    if buf.readable_bytes() >= 4 {
        position.set(Position::KEY_ODOMETER, buf.read_unsigned_int()?);
    }

    if buf.readable_bytes() >= 4 {
        buf.read_unsigned_short()?; // gsm counter
        buf.read_unsigned_short()?; // gps counter
    }

    if buf.readable_bytes() >= 4 {
        position.set(Position::KEY_STEPS, buf.read_unsigned_short()?);
        buf.read_unsigned_short()?; // walking time
    }

    if buf.readable_bytes() >= 12 {
        position.set(format!("{}1", Position::PREFIX_TEMP), buf.read_short()? as f64 / 256.0);
        position.set(Position::KEY_HUMIDITY, buf.read_unsigned_short()? as f64 / 10.0);
        position.set("illuminance", buf.read_unsigned_int()? as f64 / 256.0);
        position.set("co2", buf.read_unsigned_int()?);
    }

    if buf.readable_bytes() >= 2 {
        position.set(format!("{}2", Position::PREFIX_TEMP), buf.read_short()? as f64 / 16.0);
    }

    if buf.readable_bytes() >= 2 {
        let count = buf.read_unsigned_byte()?;
        buf.read_unsigned_byte()?; // id
        for i in 1..=count {
            position.set(format!("tag{i}Id"), buf.read_hex(6)?);
            buf.read_unsigned_byte()?; // signal level
            buf.read_unsigned_byte()?; // reserved
            buf.read_unsigned_byte()?; // model
            buf.read_unsigned_byte()?; // version
            position.set(format!("tag{i}Battery"), buf.read_unsigned_short()? as f64 / 1000.0);
            position.set(format!("tag{i}Temp"), buf.read_short()? as f64 / 256.0);
            position.set(format!("tag{i}Data"), buf.read_unsigned_short()?);
        }
    }
    Ok(())
}

fn decode_result(ctx: &Context, position: &mut Position, buf: &mut ByteBuf, iter: bool, index: i32) -> Result<()> {
    buf.read_unsigned_byte()?; // type
    let uid = buf.read_unsigned_int()?;
    position.set(Position::KEY_INDEX, if iter { uid } else { index as i64 });

    let sentence = buf.to_utf8();

    let mut parser = Parser::new(&PATTERN, &sentence);
    if parser.matches() {
        position.set_valid(true);
        position.set_latitude(parser.next_coordinate_as(CoordinateFormat::HemDeg)?)?;
        position.set_longitude(parser.next_coordinate_as(CoordinateFormat::HemDeg)?)?;
        position.set_course(parser.next_double_or(0.0)?);
        position.set_speed(units::knots_from_kph(parser.next_double_or(0.0)?));
        position.set_time(parser.next_date_time()?);
    } else {
        ctx.last_location(position, None);
        position.set(Position::KEY_RESULT, sentence);
    }
    Ok(())
}

fn decode_obd(ctx: &Context, position: &mut Position, buf: &mut ByteBuf) -> Result<()> {
    ctx.last_location(position, Date::from_seconds(buf.read_unsigned_int()?));

    while buf.readable_bytes() > 0 {
        let pid = buf.read_unsigned_byte()?;
        let value = buf.read_int()?;
        match pid {
            0x89 => position.set(Position::KEY_FUEL_CONSUMPTION, value),
            0x8a => position.set(Position::KEY_ODOMETER, value as i64 * 1000),
            0x8b => position.set(Position::KEY_FUEL, value / 10),
            _ => {}
        }
    }
    Ok(())
}

struct EelinkEncoder {
    connectionless: bool,
    command_id: i32,
}

impl EelinkEncoder {
    fn new(connectionless: bool) -> Self {
        Self { connectionless, command_id: 0 }
    }
}

fn checksum(bytes: &[u8]) -> i32 {
    bytes.iter().fold(0, |sum, &b| (((sum << 1) | (sum >> 15)) + b as i32) & 0xFFFF)
}

fn encode_content(
    connectionless: bool,
    header: i32,
    unique_id: Option<&str>,
    kind: i32,
    index: i32,
    content: &ByteBuf,
) -> Result<ByteBuf> {
    let mut buf = ByteBuf::new();
    if connectionless {
        let unique_id = unique_id.context("message without a device ID")?;
        buf.write_bytes(&data::parse_hex(&format!("0{unique_id}"))?);
    }
    buf.write_short(header)
        .write_byte(kind)
        .write_short(2 + content.readable_bytes()) // length
        .write_short(index)
        .write_buf(content);

    if !connectionless {
        return Ok(buf);
    }
    let mut result = ByteBuf::new();
    result
        .write_string("EL")
        .write_short(2 + buf.readable_bytes()) // length
        .write_short(checksum(buf.as_slice()))
        .write_buf(&buf);
    Ok(result)
}

impl ProtocolEncoder for EelinkEncoder {
    fn encode(&mut self, ctx: &mut Context, command: &mut Command) -> Result<Option<Message>> {
        let text = match command.kind.as_str() {
            Command::TYPE_CUSTOM | Command::TYPE_CONFIGURATION => {
                command.get_string(Command::KEY_DATA).context("command has no data")?
            }
            Command::TYPE_POSITION_SINGLE => "WHERE#".to_owned(),
            Command::TYPE_ENGINE_STOP => "RELAY,1#".to_owned(),
            Command::TYPE_ENGINE_RESUME => "RELAY,0#".to_owned(),
            Command::TYPE_REBOOT_DEVICE => "RESET#".to_owned(),
            Command::TYPE_GET_VERSION => "VERSION?".to_owned(),
            Command::TYPE_GET_DEVICE_STATUS => "STATUS?".to_owned(),
            Command::TYPE_IDENTIFICATION => "PARAM?".to_owned(),
            _ => return Ok(None),
        };

        let header = ctx.state::<Headers>().0.get(&command.device_id).copied();
        let header = header.context("no message from the device yet")?;
        let iter = header == HEADER_ITER;
        if iter {
            self.command_id = self.command_id.wrapping_add(1);
        }

        let mut content = ByteBuf::new();
        content
            .write_byte(0x01) // command
            .write_int(if iter { self.command_id } else { 0 }) // command id or server id
            .write_bytes(text.as_bytes());

        let unique_id = ctx.unique_id(command.device_id)?;
        let index = if iter { 1 } else { 0 };
        encode_content(self.connectionless, header, Some(&unique_id), MSG_DOWNLINK, index, &content)
            .map(|buf| Some(buf.into()))
    }
}

fleet_core::protocol_test!(
    "eelink",
    |pipeline, class, args| match class {
        "EelinkProtocolDecoder" => {
            pipeline.decoder(EelinkDecoder);
        }
        "EelinkProtocolEncoder" => {
            pipeline.encoder(EelinkEncoder::new(args.bool(0)));
        }
        other => panic!("{other}"),
    },
    |ctx, name, value| match name {
        "getHeader" => {
            ctx.state::<Headers>().0.insert(1, value.as_i32().unwrap_or_default());
        }
        other => panic!("{other}"),
    }
);
