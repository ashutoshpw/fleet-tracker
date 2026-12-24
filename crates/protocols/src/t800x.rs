// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2015 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("t800x")
        .data_commands(&[Command::TYPE_CUSTOM])
        .tcp(|pipeline, _config| {
            pipeline
                .frame(LengthFieldBasedFrameDecoder::with_adjustment(MAX_FRAME_LENGTH, 3, 2, -5, 0))
                .encoder(T800xEncoder)
                .decoder(T800xDecoder);
        })
        .udp(|pipeline, _config| {
            pipeline.encoder(T800xEncoder).decoder(T800xDecoder);
        })
}

const DEFAULT_HEADER: i32 = 0x2323;

const MSG_LOGIN: i32 = 0x01;
const MSG_GPS: i32 = 0x02;
const MSG_ALARM: i32 = 0x04;
const MSG_NETWORK: i32 = 0x05; // 0x2727
const MSG_DRIVER_BEHAVIOR_1: i32 = 0x05; // 0x2626
const MSG_DRIVER_BEHAVIOR_2: i32 = 0x06; // 0x2626
const MSG_BLE: i32 = 0x10;
const MSG_NETWORK_2: i32 = 0x11;
const MSG_GPS_2: i32 = 0x13;
const MSG_ALARM_2: i32 = 0x14;
const MSG_COMMAND: i32 = 0x81;

const MODE_SETTING: i32 = 0x01;

/// Header of the last message, which commands to the device repeat.
struct Header(i32);

impl Default for Header {
    fn default() -> Self {
        Self(DEFAULT_HEADER)
    }
}

/// What a reply repeats from the message it answers.
struct Request {
    header: i32,
    kind: i32,
    index: i32,
    imei: ByteBuf,
}

impl Request {
    /// The first reply uses up the IMEI, so a second one goes out without it, as in Traccar.
    fn reply(&mut self, ctx: &mut Context, index: i32, alarm: i32) -> Result<()> {
        if ctx.has_channel() {
            let mut response = ByteBuf::new();
            response.write_short(self.header);
            response.write_byte(self.kind);
            response.write_short(if alarm > 0 { 16 } else { 15 }); // length
            response.write_short(index);
            response.write_bytes(&self.imei.read_bytes(self.imei.readable_bytes())?);
            if alarm > 0 {
                response.write_byte(alarm);
            }
            ctx.write(response);
        }
        Ok(())
    }

    fn default_index(&self) -> i32 {
        if self.header == 0x2323 { 1 } else { self.index }
    }
}

fn decode_alarm_1(value: i32) -> Option<&'static str> {
    match value {
        1 => Some(Position::ALARM_POWER_CUT),
        2 => Some(Position::ALARM_LOW_BATTERY),
        3 => Some(Position::ALARM_SOS),
        4 => Some(Position::ALARM_OVERSPEED),
        5 => Some(Position::ALARM_GEOFENCE_ENTER),
        6 => Some(Position::ALARM_GEOFENCE_EXIT),
        7 => Some(Position::ALARM_TOW),
        8 | 10 => Some(Position::ALARM_VIBRATION),
        21 => Some(Position::ALARM_JAMMING),
        23 => Some(Position::ALARM_POWER_RESTORED),
        24 => Some(Position::ALARM_LOW_POWER),
        _ => None,
    }
}

fn decode_alarm_2(value: i32) -> Option<&'static str> {
    match value {
        1 | 4 => Some(Position::ALARM_REMOVING),
        2 => Some(Position::ALARM_TAMPERING),
        3 => Some(Position::ALARM_SOS),
        5 => Some(Position::ALARM_FALL_DOWN),
        6 => Some(Position::ALARM_LOW_BATTERY),
        14 => Some(Position::ALARM_GEOFENCE_ENTER),
        15 => Some(Position::ALARM_GEOFENCE_EXIT),
        _ => None,
    }
}

fn read_date(buf: &mut ByteBuf) -> Result<Date> {
    Ok(DateBuilder::new()
        .set_year(bcd::read_integer(buf, 2)?)
        .set_month(bcd::read_integer(buf, 2)?)
        .set_day(bcd::read_integer(buf, 2)?)
        .set_hour(bcd::read_integer(buf, 2)?)
        .set_minute(bcd::read_integer(buf, 2)?)
        .set_second(bcd::read_integer(buf, 2)?)
        .get_date())
}

fn read_speed(buf: &mut ByteBuf) -> Result<f64> {
    Ok(units::knots_from_kph(bcd::read_integer(buf, 4)? as f64 / 10.0))
}

/// Text with its length in front.
fn read_text(buf: &mut ByteBuf) -> Result<String> {
    let length = buf.read_unsigned_byte()?;
    buf.read_string(length)
}

fn percent_or_full(battery: i32) -> i32 {
    if battery > 0 { battery } else { 100 }
}

struct T800xDecoder;

impl ProtocolDecoder for T800xDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;

        let header = buf.read_short()?;
        ctx.state::<Header>().0 = header;
        let kind = buf.read_unsigned_byte()?;
        buf.read_unsigned_short()?; // length
        let index = buf.read_unsigned_short()?;
        let imei = buf.read_slice(8)?;

        let Some(session) = ctx.device_session(&[java::substring_from(&imei.hex_dump(), 1)?])? else {
            return Ok(None);
        };
        let mut request = Request { header, kind, index, imei };

        if matches!(kind, MSG_GPS | MSG_GPS_2 | MSG_ALARM | MSG_ALARM_2) {
            return Ok(Some(vec![decode_position(ctx, &session, &mut buf, &mut request)?]));
        }

        let index = request.default_index();
        request.reply(ctx, index, 0)?;

        if kind == MSG_LOGIN && header == 0x2727 && buf.readable_bytes() >= 8 {
            let mut position = ctx.new_position(&session);
            ctx.last_location(&mut position, None);

            position.set("versionMcu", format!("{:x}", bits::to(buf.read_unsigned_short()?, 12)));
            buf.skip_bytes(3)?; // modem version
            position.set(Position::KEY_VERSION_FW, buf.read_hex(2)?);
            position.set(Position::KEY_VERSION_HW, format!("{:x}", bits::to(buf.read_unsigned_byte()?, 7)));

            Ok(Some(vec![position]))
        } else if kind == MSG_NETWORK && header == 0x2727 || kind == MSG_NETWORK_2 {
            let mut position = ctx.new_position(&session);
            ctx.last_location(&mut position, read_date(&mut buf)?);

            let length = buf.read_unsigned_byte()?;
            position.set(Position::KEY_OPERATOR, text::decode_utf16_le(&buf.read_bytes(length)?));
            position.set("networkTechnology", read_text(&mut buf)?);
            position.set("networkBand", read_text(&mut buf)?);
            read_text(&mut buf)?; // imsi
            position.set(Position::KEY_ICCID, read_text(&mut buf)?);

            Ok(Some(vec![position]))
        } else if kind == MSG_DRIVER_BEHAVIOR_1 && header == 0x2626 {
            decode_driver_behavior_1(ctx, &session, &mut buf)
        } else if kind == MSG_DRIVER_BEHAVIOR_2 && header == 0x2626 {
            decode_driver_behavior_2(ctx, &session, &mut buf)
        } else if kind == MSG_BLE {
            decode_ble(ctx, &session, &mut buf, &mut request)
        } else if kind == MSG_COMMAND {
            let mut position = ctx.new_position(&session);
            ctx.last_location(&mut position, None);

            buf.read_unsigned_byte()?; // protocol number
            position.set(Position::KEY_RESULT, text::decode_utf16_le(buf.as_slice()));

            Ok(Some(vec![position]))
        } else {
            Ok(None)
        }
    }
}

fn decode_driver_behavior_1(ctx: &Context, session: &DeviceSession, buf: &mut ByteBuf) -> Decoded {
    let alarm = match buf.read_unsigned_byte()? {
        0 | 2 | 4 => Some(Position::ALARM_BRAKING),
        1 | 3 | 5 => Some(Position::ALARM_ACCELERATION),
        _ => None,
    };

    let mut positions = Vec::new();
    while buf.readable_bytes() >= 24 {
        let mut position = ctx.new_position(session);

        let time = read_date(buf)?;

        if buf.get_int(buf.reader_index())? != -1 {
            position.set_valid(true);
            position.set_time(time);
            position.set_altitude(buf.read_float_le()? as f64);
            position.set_longitude(buf.read_float_le()? as f64)?;
            position.set_latitude(buf.read_float_le()? as f64)?;
        } else {
            buf.skip_bytes(12)?;
            ctx.last_location(&mut position, time);
        }

        position.set_speed(read_speed(buf)?);

        let course = buf.read_unsigned_short()?;
        if course != 0xffff {
            position.set_course(course as f64 / 10.0);
        }

        let rpm = buf.read_unsigned_short()?;
        if rpm != 0xffff {
            position.set(Position::KEY_RPM, rpm);
        }

        positions.push(position);
    }

    positions.last_mut().context("no positions")?.add_alarm(alarm);

    Ok(Some(positions))
}

fn decode_driver_behavior_2(ctx: &Context, session: &DeviceSession, buf: &mut ByteBuf) -> Decoded {
    let mut position = ctx.new_position(session);

    match buf.read_unsigned_byte()? {
        0 => position.add_alarm(Position::ALARM_BRAKING),
        1 => position.add_alarm(Position::ALARM_ACCELERATION),
        2 => position.add_alarm(Position::ALARM_CORNERING),
        _ => {}
    }

    position.set_time(read_date(buf)?);

    let status = buf.read_unsigned_byte()?;
    position.set_valid(!bits::check(status, 7));
    buf.skip_bytes(5)?; // acceleration

    position.set_altitude(buf.read_float_le()? as f64);
    position.set_longitude(buf.read_float_le()? as f64)?;
    position.set_latitude(buf.read_float_le()? as f64)?;
    position.set_speed(read_speed(buf)?);
    position.set_course(buf.read_unsigned_short()? as f64 / 10.0);

    position.set(Position::KEY_RPM, buf.read_unsigned_short()?);

    Ok(Some(vec![position]))
}

fn decode_ble_temp(buf: &mut ByteBuf) -> Result<f64> {
    let value = buf.read_unsigned_short()?;
    let magnitude = bits::to(value, 15);
    Ok((if bits::check(value, 15) { -magnitude } else { magnitude }) as f64 / 100.0)
}

fn decode_ble(ctx: &mut Context, session: &DeviceSession, buf: &mut ByteBuf, request: &mut Request) -> Decoded {
    let mut position = ctx.new_position(session);

    ctx.last_location(&mut position, read_date(buf)?);

    position.set(Position::KEY_IGNITION, buf.read_unsigned_byte()? > 0);

    let mut i = 1;
    while buf.is_readable() {
        match buf.read_unsigned_short()? {
            0x01 => {
                position.set(format!("tag{i}Id"), buf.read_hex(6)?);
                position.set(format!("tag{i}Battery"), buf.read_unsigned_byte()? as f64 / 100.0 + 1.22);
                position.set(format!("tag{i}TirePressure"), buf.read_unsigned_byte()? as f64 * 1.527 * 2.0);
                position.set(format!("tag{i}TireTemp"), buf.read_unsigned_byte()? - 55);
                position.set(format!("tag{i}TireStatus"), buf.read_unsigned_byte()?);
            }
            0x02 => {
                position.set(format!("tag{i}Id"), buf.read_hex(6)?);
                position.set(format!("tag{i}Battery"), bcd::read_integer(buf, 2)? as f64 / 10.0);
                match buf.read_unsigned_byte()? {
                    0 => position.add_alarm(Position::ALARM_SOS),
                    1 => position.add_alarm(Position::ALARM_LOW_BATTERY),
                    _ => {}
                }
                buf.read_unsigned_byte()?; // status
                buf.skip_bytes(16)?; // location
            }
            0x03 => {
                position.set(Position::KEY_DRIVER_UNIQUE_ID, buf.read_hex(6)?);
                position.set(format!("tag{i}Battery"), bcd::read_integer(buf, 2)? as f64 / 10.0);
                if buf.read_unsigned_byte()? == 1 {
                    position.add_alarm(Position::ALARM_LOW_BATTERY);
                }
                buf.read_unsigned_byte()?; // status
                buf.skip_bytes(16)?; // location
            }
            0x04 => {
                position.set(format!("tag{i}Id"), buf.read_hex(6)?);
                position.set(format!("tag{i}Battery"), buf.read_unsigned_byte()? as f64 / 100.0 + 2.0);
                buf.read_unsigned_byte()?; // battery level
                position.set(format!("tag{i}Temp"), decode_ble_temp(buf)?);
                position.set(format!("tag{i}Humidity"), buf.read_unsigned_short()? as f64 / 100.0);
                position.set(format!("tag{i}LightSensor"), buf.read_unsigned_short()?);
                position.set(format!("tag{i}Rssi"), buf.read_unsigned_byte()? - 128);
            }
            0x05 => {
                position.set(format!("tag{i}Id"), buf.read_hex(6)?);
                position.set(format!("tag{i}Battery"), buf.read_unsigned_byte()? as f64 / 100.0 + 2.0);
                buf.read_unsigned_byte()?; // battery level
                position.set(format!("tag{i}Temp"), decode_ble_temp(buf)?);
                position.set(format!("tag{i}Door"), buf.read_unsigned_byte()? > 0);
                position.set(format!("tag{i}Rssi"), buf.read_unsigned_byte()? - 128);
            }
            0x06 => {
                position.set(format!("tag{i}Id"), buf.read_hex(6)?);
                position.set(format!("tag{i}Battery"), buf.read_unsigned_byte()? as f64 / 100.0 + 2.0);
                position.set(format!("tag{i}Output"), buf.read_unsigned_byte()? > 0);
                position.set(format!("tag{i}Rssi"), buf.read_unsigned_byte()? - 128);
            }
            _ => {}
        }
        i += 1;
    }

    let index = request.index;
    request.reply(ctx, index, 0)?;

    Ok(Some(vec![position]))
}

fn decode_position(
    ctx: &mut Context,
    session: &DeviceSession,
    buf: &mut ByteBuf,
    request: &mut Request,
) -> Result<Position> {
    let (header, kind) = (request.header, request.kind);
    let second_version = matches!(kind, MSG_GPS_2 | MSG_ALARM_2);

    let mut position = ctx.new_position(session);

    position.set(Position::KEY_INDEX, request.index);

    if header != 0x2727 {
        buf.read_unsigned_short()?; // acc on interval
        buf.read_unsigned_short()?; // acc off interval
        buf.read_unsigned_byte()?; // angle compensation
        buf.read_unsigned_short()?; // distance compensation

        position.set(Position::KEY_RSSI, bits::to(buf.read_unsigned_short()?, 7));
    }

    let status = buf.read_unsigned_byte()?;
    position.set(Position::KEY_SATELLITES, bits::to(status, 5));

    if header != 0x2727 {
        buf.read_unsigned_byte()?; // gsensor manager status
        buf.read_unsigned_byte()?; // other flags
        buf.read_unsigned_byte()?; // heartbeat
        buf.read_unsigned_byte()?; // relay status
        buf.read_unsigned_short()?; // drag alarm setting

        let io = buf.read_unsigned_short()?;
        position.set(Position::KEY_IGNITION, bits::check(io, 14));
        position.set("ac", bits::check(io, 13));
        position.set(format!("{}3", Position::PREFIX_IN), bits::check(io, 12));
        position.set(format!("{}4", Position::PREFIX_IN), bits::check(io, 11));

        if second_version {
            position.set(Position::KEY_OUTPUT, buf.read_unsigned_byte()?);
            buf.read_unsigned_byte()?; // reserved
        } else {
            position.set(format!("{}1", Position::PREFIX_OUT), bits::check(io, 7));
            position.set(format!("{}2", Position::PREFIX_OUT), bits::check(io, 8));
            position.set(format!("{}3", Position::PREFIX_OUT), bits::check(io, 9));
        }

        if header != 0x2626 {
            let adc_count = if second_version { 5 } else { 2 };
            for i in 1..=adc_count {
                let value = buf.read_unsigned_short()?;
                if value != 0xffff {
                    position.set(format!("{}{i}", Position::PREFIX_ADC), value as f64 / 100.0);
                }
            }
        }
    }

    let alarm = buf.read_unsigned_byte()?;
    position.add_alarm(if header != 0x2727 { decode_alarm_1(alarm) } else { decode_alarm_2(alarm) });
    position.set("alarmCode", alarm);

    if header != 0x2727 {
        buf.read_unsigned_byte()?; // reserved

        position.set(Position::KEY_ODOMETER, buf.read_unsigned_int()?);
        position.set(Position::KEY_BATTERY_LEVEL, percent_or_full(bcd::read_integer(buf, 2)?));
    }

    if bits::check(status, 6) {
        position.set_valid(true);
        position.set_time(read_date(buf)?);
        position.set_altitude(buf.read_float_le()? as f64);
        position.set_longitude(buf.read_float_le()? as f64)?;
        position.set_latitude(buf.read_float_le()? as f64)?;
        if header == 0x2626 {
            buf.read_unsigned_short()?; // reserved or hdop
        } else {
            position.set_speed(read_speed(buf)?);
        }
        position.set_course(buf.read_unsigned_short()? as f64);
    } else {
        ctx.last_location(&mut position, read_date(buf)?);
        decode_network(&mut position, buf, header)?;
    }

    if header == 0x2727 {
        decode_solar_status(&mut position, buf)?;
    } else {
        decode_vehicle_status(&mut position, buf, ctx.session_model(session), second_version)?;
    }

    let acknowledgement = ctx.lookup_bool(&keys::PROTOCOL_ACK.with_prefix(ctx.protocol()), session.device_id);
    if acknowledgement || kind == MSG_ALARM || kind == MSG_ALARM_2 {
        let index = request.default_index();
        request.reply(ctx, index, alarm)?;
    }

    Ok(position)
}

fn decode_network(position: &mut Position, buf: &mut ByteBuf, header: i32) -> Result<()> {
    let read = if header == 0x2727 { ByteBuf::read_unsigned_short } else { ByteBuf::read_unsigned_short_le };

    let mcc = read(buf)?;
    let mnc = read(buf)?;

    if mcc != 0xffff && mnc != 0xffff {
        let mut network = Network::new();
        if header == 0x2727 && bits::check(mcc, 15) {
            let cid = buf.read_unsigned_int()?;
            let tac = buf.read_unsigned_short()?;
            buf.skip_bytes(6)?; // physical cell ids
            network.radio_type = "lte".to_owned();
            network.add_cell_tower(CellTower::new(bits::to(mcc, 15), mnc, tac, cid));
        } else {
            for _ in 0..3 {
                let lac = read(buf)?;
                let cid = read(buf)?;
                network.add_cell_tower(CellTower::new(mcc, mnc, lac, cid as i64));
            }
        }
        position.set_network(network);
    } else if header == 0x2626 || header == 0x2727 {
        buf.skip_bytes(12)?; // cell towers
    }
    Ok(())
}

/// The rest of a location message with the header 0x2727.
fn decode_solar_status(position: &mut Position, buf: &mut ByteBuf) -> Result<()> {
    let acceleration = (buf.read_byte()? as i64) << 32 | buf.read_unsigned_int()?;
    let axis = |whole: i64, tenth: i64, positive: i32| {
        let value = whole as f64 + tenth as f64 / 10.0;
        java::double_to_string(if bits::check(acceleration, positive) { value } else { -value })
    };
    let z = axis(bits::between_long(acceleration, 8, 15), bits::between_long(acceleration, 4, 8), 15);
    let y = axis(bits::between_long(acceleration, 20, 27), bits::between_long(acceleration, 16, 20), 27);
    let x = axis(bits::between_long(acceleration, 28, 32), bits::between_long(acceleration, 32, 39), 39);
    position.set(Position::KEY_G_SENSOR, format!("[{x},{y},{z}]"));

    position.set(Position::KEY_BATTERY_LEVEL, percent_or_full(bcd::read_integer(buf, 2)?));
    position.set(Position::KEY_DEVICE_TEMP, buf.read_byte()?);
    position.set("lightSensor", bcd::read_integer(buf, 2)? as f64 / 10.0);
    position.set(Position::KEY_BATTERY, bcd::read_integer(buf, 2)? as f64 / 10.0);
    position.set("solarPanel", bcd::read_integer(buf, 2)? as f64 / 10.0);
    position.set(Position::KEY_ODOMETER, buf.read_unsigned_int()?);

    let input_status = buf.read_unsigned_short()?;
    position.set(Position::KEY_IGNITION, bits::check(input_status, 2));
    position.set(Position::KEY_RSSI, bits::between(input_status, 4, 11));
    position.set(Position::KEY_INPUT, input_status);

    buf.read_unsigned_short()?; // ignition on upload interval
    buf.read_unsigned_int()?; // ignition off upload interval
    buf.read_unsigned_byte()?; // angle upload interval
    buf.read_unsigned_short()?; // distance upload interval
    buf.read_unsigned_byte()?; // heartbeat
    Ok(())
}

/// The rest of a location message with any other header.
fn decode_vehicle_status(
    position: &mut Position,
    buf: &mut ByteBuf,
    model: Option<String>,
    second_version: bool,
) -> Result<()> {
    if model.as_deref() == Some("TLW2-2BL") || second_version {
        position.set(Position::KEY_BATTERY, bcd::read_integer(buf, 4)? as f64 / 100.0);
    }
    if buf.readable_bytes() >= 2 {
        position.set(Position::KEY_POWER, bcd::read_integer(buf, 4)? as f64 / 100.0);
    }
    if buf.readable_bytes() >= 19 {
        position.set_speed(read_speed(buf)?);
        let fuel_used = buf.read_unsigned_int()?;
        if fuel_used != 0xffffffff {
            position.set(Position::KEY_FUEL_USED, fuel_used as f64 / 1000.0);
        }
        let fuel_consumption = buf.read_unsigned_int()?;
        if fuel_consumption != 0xffffffff {
            position.set(Position::KEY_FUEL_CONSUMPTION, fuel_consumption as f64 / 1000.0);
        }
        let rpm = buf.read_unsigned_short()?;
        if rpm != 0xffff {
            position.set(Position::KEY_RPM, rpm);
        }
        let mut read = || buf.read_unsigned_byte().map(|value| (value != 0xff).then_some(value));
        position.set("airInput", read()?);
        position.set("airPressure", read()?);
        position.set(Position::KEY_COOLANT_TEMP, read()?.map(|value| value - 40));
        position.set("airTemp", read()?.map(|value| value - 40));
        position.set(Position::KEY_ENGINE_LOAD, read()?);
        position.set(Position::KEY_THROTTLE, read()?);
        if let Some(value) = read()? {
            if bits::check(value, 7) {
                position.set(Position::KEY_FUEL, bits::to(value, 7));
            } else {
                position.set(Position::KEY_FUEL_LEVEL, value);
            }
        }
    }
    Ok(())
}

struct T800xEncoder;

impl ProtocolEncoder for T800xEncoder {
    fn encode(&mut self, ctx: &mut Context, command: &mut Command) -> Result<Option<Message>> {
        if command.kind != Command::TYPE_CUSTOM {
            return Ok(None);
        }
        let content = command.get_string(Command::KEY_DATA).context("command has no data")?;

        let mut buf = ByteBuf::new();
        buf.write_short(ctx.state::<Header>().0);
        buf.write_byte(MSG_COMMAND);
        buf.write_short(7 + 8 + 1 + java::len(&content));
        buf.write_short(1); // serial number
        buf.write_bytes(&data::parse_hex(&format!("0{}", ctx.unique_id(command.device_id)?))?);
        buf.write_byte(MODE_SETTING);
        buf.write_string(&content);
        Ok(Some(buf.into()))
    }
}

fleet_core::protocol_test!("t800x", |pipeline, class, _args| match class {
    "T800xProtocolDecoder" => {
        pipeline.decoder(T800xDecoder);
    }
    "T800xProtocolEncoder" => {
        pipeline.encoder(T800xEncoder);
    }
    other => panic!("{other}"),
});
