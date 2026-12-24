// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2013 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

const NAME: &str = "teltonika";

pub fn protocol() -> Protocol {
    Protocol::new(NAME)
        .data_commands(&[Command::TYPE_CUSTOM, Command::TYPE_ENGINE_STOP, Command::TYPE_ENGINE_RESUME])
        .tcp(|pipeline, config| {
            pipeline
                .frame(TeltonikaFrameDecoder)
                .encoder(TeltonikaEncoder)
                .decoder(TeltonikaDecoder::new(false, is_extended(config)));
        })
        .udp(|pipeline, config| {
            pipeline.encoder(TeltonikaEncoder).decoder(TeltonikaDecoder::new(true, is_extended(config)));
        })
}

fn is_extended(config: &Config) -> bool {
    config.get_bool(&keys::PROTOCOL_EXTENDED.with_prefix(NAME))
}

const MESSAGE_MINIMUM_LENGTH: i32 = 12;

struct TeltonikaFrameDecoder;

impl FrameDecoder for TeltonikaFrameDecoder {
    fn decode(&mut self, _ctx: &mut Context, buf: &mut ByteBuf) -> Result<Option<ByteBuf>> {
        if buf.is_readable() && buf.get_unsigned_byte(buf.reader_index())? == 0xff {
            return buf.read_slice(1).map(Some);
        }

        if buf.readable_bytes() < MESSAGE_MINIMUM_LENGTH {
            return Ok(None);
        }

        let length = buf.get_unsigned_short(buf.reader_index())?;
        let frame_length = if length > 0 { length + 2 } else { buf.get_int(buf.reader_index() + 4)?.wrapping_add(12) };
        if buf.readable_bytes() >= frame_length { buf.read_slice(frame_length).map(Some) } else { Ok(None) }
    }

    fn max_frame_length(&self) -> i32 {
        MAX_FRAME_LENGTH_LARGE
    }
}

const IMAGE_PACKET_MAX: i32 = 2048;

const CODEC_GH3000: i32 = 0x07;
const CODEC_8: i32 = 0x08;
const CODEC_8_EXT: i32 = 0x8E;
const CODEC_12: i32 = 0x0C;
const CODEC_13: i32 = 0x0D;
const CODEC_16: i32 = 0x10;

struct TeltonikaDecoder {
    connectionless: bool,
    extended: bool,
    /// Size that the device announced for the photo in progress. The buffer can't grow beyond it.
    photo_size: i32,
}

/// Model families that give a parameter its meaning.
struct Model<'a> {
    name: Option<&'a str>,
    fmb: bool,
    fmb6: bool,
    tat: bool,
    ft: bool,
}

impl<'a> Model<'a> {
    fn new(name: Option<&'a str>) -> Self {
        let bytes = name.unwrap_or("").as_bytes();
        Self {
            name,
            fmb: matches!(bytes, [b'F', b'M', b'B'..=b'Z', _, _, _] | b"MTB100" | b"MSP500"),
            fmb6: matches!(bytes, [b'F', b'M', _, b'6', _, _]),
            tat: matches!(bytes, [b'T', _, b'T', _, _, _]),
            ft: matches!(
                bytes,
                [b'F', b'T', b'A'..=b'Z', b'0'..=b'9', b'0'..=b'9', b'0'..=b'9']
                    | [b'A', b'T', b'C' | b'M', b'0'..=b'9', b'0'..=b'9', b'0'..=b'9']
            ),
        }
    }
}

fn send_image_request(ctx: &mut Context, id: i64, offset: i32, size: i32) -> Result<()> {
    let mut response = ByteBuf::new();
    response
        .write_int(0)
        .write_short(0)
        .write_short(19) // length
        .write_byte(CODEC_12)
        .write_byte(1) // nod
        .write_byte(0x0D) // camera
        .write_int(11) // payload length
        .write_byte(2) // command
        .write_int(id as i32)
        .write_int(offset)
        .write_short(size)
        .write_byte(1) // nod
        .write_short(0);
    let checksum = checksum::crc16(checksum::CRC16_IBM, response.bytes(8, response.readable_bytes() - 10)?);
    response.write_short(checksum);
    ctx.write(response);
    Ok(())
}

fn read_value(buf: &mut ByteBuf, length: i32) -> Result<i64> {
    Ok(match length {
        1 => buf.read_unsigned_byte()? as i64,
        2 => buf.read_unsigned_short()? as i64,
        4 => buf.read_unsigned_int()?,
        _ => buf.read_long()?,
    })
}

/// Reads a parameter whose meaning is known for the model. `false` if it has none.
fn decode_known_parameter(position: &mut Position, id: i32, buf: &mut ByteBuf, model: &Model) -> Result<bool> {
    let Model { fmb, fmb6, tat, ft, .. } = *model;
    let fmb_only = fmb && !fmb6;
    match id {
        1..=4 => position.set(format!("{}{id}", Position::PREFIX_IN), buf.read_unsigned_byte()? > 0),
        9 | 10 if fmb => {
            position.set(format!("{}{}", Position::PREFIX_ADC, id - 8), buf.read_unsigned_short()? as f64 / 1000.0)
        }
        11 if fmb => position.set(Position::KEY_ICCID, buf.read_long()?.to_string()),
        12 if fmb => position.set(Position::KEY_FUEL_USED, buf.read_unsigned_int()? as f64 / 1000.0),
        13 if fmb => position.set(Position::KEY_FUEL_CONSUMPTION, buf.read_unsigned_short()? as f64 / 100.0),
        16 => position.set(Position::KEY_ODOMETER, buf.read_unsigned_int()?),
        17 => position.set("axisX", buf.read_short()?),
        18 => position.set("axisY", buf.read_short()?),
        19 => position.set("axisZ", buf.read_short()?),
        21 => position.set(Position::KEY_RSSI, buf.read_unsigned_byte()?),
        24 if fmb => position.set_speed(units::knots_from_kph(buf.read_unsigned_short()? as f64)),
        25..=28 => position.set(format!("bleTemp{}", id - 24), buf.read_short()? as f64 / 100.0),
        30 if fmb => position.set("faultCount", buf.read_unsigned_byte()?),
        31 if fmb => position.set(Position::KEY_ENGINE_LOAD, buf.read_unsigned_byte()?),
        32 if fmb => position.set(Position::KEY_COOLANT_TEMP, buf.read_byte()?),
        36 if fmb => position.set(Position::KEY_RPM, buf.read_unsigned_short()?),
        43 if fmb => position.set("milDistance", buf.read_unsigned_short()?),
        57 if fmb => position.set("hybridBatteryLevel", buf.read_byte()?),
        66 => position.set(Position::KEY_POWER, buf.read_unsigned_short()? as f64 / 1000.0),
        67 => position.set(Position::KEY_BATTERY, buf.read_unsigned_short()? as f64 / 1000.0),
        68 if fmb || ft => position.set("batteryCurrent", buf.read_unsigned_short()? as f64 / 1000.0),
        70 if ft => position.set(Position::KEY_DEVICE_TEMP, buf.read_short()? as f64 / 10.0),
        72..=75 if fmb => position.set(format!("{}{}", Position::PREFIX_TEMP, id - 71), buf.read_int()? as f64 / 10.0),
        78 => {
            let driver_unique_id = buf.read_long_le()?;
            if driver_unique_id != 0 {
                position.set(Position::KEY_DRIVER_UNIQUE_ID, format!("{driver_unique_id:016X}"));
            }
        }
        80 if fmb_only || ft => position.set("dataMode", buf.read_unsigned_byte()?),
        81 if fmb_only => position.set(Position::KEY_OBD_SPEED, buf.read_unsigned_byte()?),
        82 if fmb_only => position.set(Position::KEY_THROTTLE, buf.read_unsigned_byte()?),
        83 if fmb_only => position.set(Position::KEY_FUEL_USED, buf.read_unsigned_int()? as f64 / 10.0),
        84 if fmb_only => position.set(Position::KEY_FUEL, buf.read_unsigned_short()? as f64 / 10.0),
        85 if fmb_only => position.set(Position::KEY_RPM, buf.read_unsigned_short()?),
        87 if fmb_only => position.set(Position::KEY_OBD_ODOMETER, buf.read_unsigned_int()?),
        89 if fmb_only => position.set(Position::KEY_FUEL_LEVEL, buf.read_unsigned_byte()?),
        107 if fmb => position.set(Position::KEY_FUEL_USED, buf.read_unsigned_int()? as f64 / 10.0),
        110 if fmb => position.set(Position::KEY_FUEL_CONSUMPTION, buf.read_unsigned_short()? as f64 / 10.0),
        113 if fmb || ft => position.set(Position::KEY_BATTERY_LEVEL, buf.read_unsigned_byte()?),
        115 if fmb => position.set(Position::KEY_ENGINE_TEMP, buf.read_short()? as f64 / 10.0),
        152 if fmb_only || ft => position.set(Position::KEY_ENERGY_LEVEL, buf.read_unsigned_byte()?),
        175 if fmb || ft => position.add_alarm(if buf.read_unsigned_byte()? > 0 {
            Position::ALARM_GEOFENCE_ENTER
        } else {
            Position::ALARM_GEOFENCE_EXIT
        }),
        179 | 180 => position.set(format!("{}{}", Position::PREFIX_OUT, id - 178), buf.read_unsigned_byte()? > 0),
        181 => position.set(Position::KEY_PDOP, buf.read_unsigned_short()? as f64 / 10.0),
        182 => position.set(Position::KEY_HDOP, buf.read_unsigned_short()? as f64 / 10.0),
        199 => position.set(Position::KEY_ODOMETER_TRIP, buf.read_unsigned_int()?),
        200 if fmb || ft => position.set("sleepMode", buf.read_unsigned_byte()?),
        205 if fmb || tat => position.set("cid2g", buf.read_unsigned_short()?),
        206 if fmb || tat => position.set("lac", buf.read_unsigned_short()?),
        236 => position.add_alarm((buf.read_unsigned_byte()? > 0).then_some(Position::ALARM_GENERAL)),
        239 => position.set(Position::KEY_IGNITION, buf.read_unsigned_byte()? > 0),
        240 => position.set(Position::KEY_MOTION, buf.read_unsigned_byte()? > 0),
        241 => position.set(Position::KEY_OPERATOR, buf.read_unsigned_int()?),
        246 if fmb || ft => position.add_alarm((buf.read_unsigned_byte()? > 0).then_some(Position::ALARM_TOW)),
        247 if fmb => position.add_alarm((buf.read_unsigned_byte()? > 0).then_some(Position::ALARM_ACCIDENT)),
        249 if fmb || ft => position.add_alarm((buf.read_unsigned_byte()? > 0).then_some(Position::ALARM_JAMMING)),
        251 if fmb || ft => position.add_alarm((buf.read_unsigned_byte()? > 0).then_some(Position::ALARM_IDLE)),
        252 if fmb || ft => position.add_alarm((buf.read_unsigned_byte()? > 0).then_some(Position::ALARM_POWER_CUT)),
        253 => match buf.read_unsigned_byte()? {
            1 => position.add_alarm(Position::ALARM_ACCELERATION),
            2 => position.add_alarm(Position::ALARM_BRAKING),
            3 => position.add_alarm(Position::ALARM_CORNERING),
            _ => {}
        },
        389 if model.name == Some("FMB003") => {
            position.set(Position::KEY_OBD_ODOMETER, buf.read_unsigned_int()? * 1000)
        }
        411 if fmb => position.set(Position::KEY_ENERGY_LEVEL, buf.read_unsigned_byte()?),
        636 if fmb || tat => position.set("cid4g", buf.read_unsigned_int()?),
        662 if fmb => position.set(Position::KEY_DOOR, buf.read_unsigned_byte()? > 0),
        701..=704 if fmb6 => position.set(format!("bleTemp{}", id - 700), buf.read_short()? as f64 / 10.0),
        800 if ft => position.set(Position::KEY_POWER, buf.read_unsigned_int()? as f64 / 1000.0),
        1383 if fmb => position.set(Position::KEY_ENERGY, buf.read_unsigned_short()? as f64 / 100.0),
        10644..=10649 if fmb => position.set(format!("tempProbe{}", id - 10643), buf.read_short()? as f64 / 100.0),
        10800..=10803 if fmb => position.set(format!("eyeTemp{}", id - 10799), buf.read_short()? as f64 / 100.0),
        10832..=10835 if fmb => position.set(format!("eyeRoll{}", id - 10831), buf.read_short()?),
        _ => return Ok(false),
    }
    Ok(true)
}

fn decode_gh3000_parameter(position: &mut Position, id: i32, buf: &mut ByteBuf, length: i32) -> Result<()> {
    let value = read_value(buf, length)?;
    match id {
        1 => position.set(Position::KEY_BATTERY_LEVEL, value),
        2 => position.set("usbConnected", value == 1),
        5 => position.set("uptime", value),
        20 => position.set(Position::KEY_HDOP, value as f64 / 10.0),
        21 => position.set(Position::KEY_VDOP, value as f64 / 10.0),
        22 => position.set(Position::KEY_PDOP, value as f64 / 10.0),
        67 => position.set(Position::KEY_BATTERY, value as f64 / 1000.0),
        221 => position.set("button", value),
        222 => position.add_alarm((value == 1).then_some(Position::ALARM_SOS)),
        240 => position.set(Position::KEY_MOTION, value == 1),
        244 => position.set(Position::KEY_ROAMING, value == 1),
        _ => position.set(format!("{}{id}", Position::PREFIX_IO), value),
    }
    Ok(())
}

fn decode_parameter(
    position: &mut Position,
    id: i32,
    buf: &mut ByteBuf,
    length: i32,
    codec: i32,
    model: &Model,
) -> Result<()> {
    if codec == CODEC_GH3000 {
        return decode_gh3000_parameter(position, id, buf, length);
    }
    let index = buf.reader_index();
    if decode_known_parameter(position, id, buf, model)? {
        buf.set_reader_index(index + length)
    } else {
        position.set(format!("{}{id}", Position::PREFIX_IO), read_value(buf, length)?);
        Ok(())
    }
}

/// Java `position.removeInteger(key)` and `removeLong(key)`.
fn remove_long(position: &mut Position, key: &str) -> Result<Option<i64>> {
    match position.remove_attribute(key) {
        Some(Value::String(text)) => java::parse_long(&text).map(Some),
        value => Ok(value.and_then(|value| value.as_i64())),
    }
}

fn decode_cell(ctx: &Context, position: &mut Position, network: &mut Network, keys: [&str; 4]) -> Result<()> {
    let [mnc_key, lac_key, cid_key, rssi_key] = keys;
    if position.has_attribute(mnc_key) && position.has_attribute(lac_key) && position.has_attribute(cid_key) {
        let mnc = remove_long(position, mnc_key)?.unwrap_or(0) as i32;
        let lac = remove_long(position, lac_key)?.unwrap_or(0) as i32;
        let cid = remove_long(position, cid_key)?.unwrap_or(0);
        let mut tower = CellTower::new(ctx.config().get_i32(&keys::GEOLOCATION_MCC), mnc, lac, cid);
        tower.set_signal_strength(remove_long(position, rssi_key)?.map(|value| value as i32));
        network.add_cell_tower(tower);
    }
    Ok(())
}

/// Java `CellTower.fromLacCid`.
fn tower_from_lac_cid(ctx: &Context, lac: i32, cid: i64) -> CellTower {
    let config = ctx.config();
    CellTower::new(config.get_i32(&keys::GEOLOCATION_MCC), config.get_i32(&keys::GEOLOCATION_MNC), lac, cid)
}

fn decode_network(ctx: &Context, position: &mut Position, model: &Model) -> Result<()> {
    if model.name == Some("TAT100") {
        let mut network = Network::new();
        decode_cell(ctx, position, &mut network, ["io1200", "io287", "io288", "io289"])?;
        decode_cell(ctx, position, &mut network, ["io1201", "io290", "io291", "io292"])?;
        decode_cell(ctx, position, &mut network, ["io1202", "io293", "io294", "io295"])?;
        decode_cell(ctx, position, &mut network, ["io1203", "io296", "io297", "io298"])?;
        if network.cell_towers.is_some() {
            position.set_network(network);
        }
    } else {
        let cid2g = remove_long(position, "cid2g")?;
        let cid4g = remove_long(position, "cid4g")?;
        let lac = remove_long(position, "lac")?;
        if let (Some(lac), Some(cid)) = (lac, cid2g.or(cid4g)) {
            let mut tower = tower_from_lac_cid(ctx, lac as i32, cid);
            let operator = position.get_i32(Position::KEY_OPERATOR) as i64;
            if operator >= 1000 {
                tower.set_operator(operator)?;
            }
            // Traccar marks a 4G network as "lte", but then stores a new one without the mark.
            position.set_network(Network::from(tower));
        }
    }
    Ok(())
}

fn read_ext_byte(buf: &mut ByteBuf, codec: i32, codecs: &[i32]) -> Result<i32> {
    if codecs.contains(&codec) { buf.read_unsigned_short() } else { buf.read_unsigned_byte() }
}

fn decode_gh3000_location(ctx: &Context, position: &mut Position, buf: &mut ByteBuf) -> Result<i32> {
    let mut time = buf.read_unsigned_int()? & 0x3fffffff;
    time += 1167609600; // 2007-01-01 00:00:00

    let global_mask = buf.read_unsigned_byte()?;
    if !bits::check(global_mask, 0) {
        ctx.last_location(position, Date::from_seconds(time));
        return Ok(global_mask);
    }

    position.set_time(Date::from_seconds(time));

    let location_mask = buf.read_unsigned_byte()?;

    if bits::check(location_mask, 0) {
        position.set_latitude(buf.read_float()? as f64)?;
        position.set_longitude(buf.read_float()? as f64)?;
    }
    if bits::check(location_mask, 1) {
        position.set_altitude(buf.read_unsigned_short()? as f64);
    }
    if bits::check(location_mask, 2) {
        position.set_course(buf.read_unsigned_byte()? as f64 * 360.0 / 256.0);
    }
    if bits::check(location_mask, 3) {
        position.set_speed(units::knots_from_kph(buf.read_unsigned_byte()? as f64));
    }
    if bits::check(location_mask, 4) {
        position.set(Position::KEY_SATELLITES, buf.read_unsigned_byte()?);
    }

    if bits::check(location_mask, 5) {
        let (lac, cid) = (buf.read_unsigned_short()?, buf.read_unsigned_short()?);
        let mut tower = tower_from_lac_cid(ctx, lac, cid as i64);
        if bits::check(location_mask, 6) {
            tower.set_signal_strength(buf.read_unsigned_byte()?);
        }
        if bits::check(location_mask, 7) {
            tower.set_operator(buf.read_unsigned_int()?)?;
        }
        position.set_network(Network::from(tower));
    } else {
        if bits::check(location_mask, 6) {
            position.set(Position::KEY_RSSI, buf.read_unsigned_byte()?);
        }
        if bits::check(location_mask, 7) {
            position.set(Position::KEY_OPERATOR, buf.read_unsigned_int()?);
        }
    }

    Ok(global_mask)
}

fn decode_standard_location(ctx: &Context, position: &mut Position, buf: &mut ByteBuf, codec: i32) -> Result<()> {
    position.set_time(Date::new(buf.read_long()?));

    position.set("priority", buf.read_unsigned_byte()?);

    let longitude = buf.read_int()?;
    let latitude = buf.read_int()?;
    let altitude = buf.read_short()?;
    let course = buf.read_unsigned_short()?;
    let satellites = buf.read_unsigned_byte()?;
    let speed = buf.read_unsigned_short()?;

    position.set(Position::KEY_SATELLITES, satellites);

    if latitude != i32::MAX {
        position.set_longitude(longitude as f64 / 10000000.0)?;
        position.set_latitude(latitude as f64 / 10000000.0)?;
        position.set_altitude(altitude as f64);
        position.set_course(course as f64);
        position.set_valid(satellites != 0);
        position.set_speed(units::knots_from_kph(speed as f64));
    } else {
        let time = position.device_time;
        ctx.last_location(position, time);
    }

    position.set(Position::KEY_EVENT, read_ext_byte(buf, codec, &[CODEC_8_EXT, CODEC_16])?);
    if codec == CODEC_16 {
        buf.read_unsigned_byte()?; // generation type
    }

    read_ext_byte(buf, codec, &[CODEC_8_EXT])?; // total IO data records
    Ok(())
}

fn decode_beacons(position: &mut Position, data: &mut ByteBuf) -> Result<()> {
    data.read_unsigned_byte()?; // data part
    let mut index = 1;
    while data.is_readable() {
        let flags = data.read_unsigned_byte()?;
        let ibeacon = bits::from(flags, 4) > 0;
        let length = if ibeacon { 20 } else { 16 }
            + 1
            + if bits::check(flags, 1) { 2 } else { 0 }
            + if bits::check(flags, 2) { 2 } else { 0 };
        if data.is_readable_n(length) {
            if ibeacon {
                position.set(format!("beacon{index}Uuid"), data.read_hex(16)?);
                position.set(format!("beacon{index}Major"), data.read_unsigned_short()?);
                position.set(format!("beacon{index}Minor"), data.read_unsigned_short()?);
            } else {
                position.set(format!("beacon{index}Namespace"), data.read_hex(10)?);
                position.set(format!("beacon{index}Instance"), data.read_hex(6)?);
            }
            position.set(format!("beacon{index}Rssi"), data.read_byte()?);
            if bits::check(flags, 1) {
                position.set(format!("beacon{index}Battery"), data.read_unsigned_short()? as f64 / 100.0);
            }
            if bits::check(flags, 2) {
                position.set(format!("beacon{index}Temp"), data.read_unsigned_short()?);
            }
        }
        index += 1;
    }
    Ok(())
}

fn decode_tags(position: &mut Position, data: &mut ByteBuf) -> Result<()> {
    data.read_unsigned_byte()?; // header
    let mut index = 1;
    while data.is_readable() {
        let beacon_length = data.read_unsigned_byte()?;
        let mut beacon = data.read_slice(beacon_length)?;
        while beacon.is_readable() {
            let id = beacon.read_unsigned_byte()?;
            let length = beacon.read_unsigned_byte()?;
            match id {
                0 => position.set(format!("tag{index}Rssi"), beacon.read_byte()?),
                1 => position.set(format!("tag{index}Id"), beacon.read_hex(length)?),
                2 => {
                    let mut beacon_data = beacon.read_slice(length)?;
                    let flag = beacon_data.read_unsigned_byte()?;
                    if bits::check(flag, 6) {
                        position.set(format!("tag{index}LowBattery"), true);
                    }
                    if bits::check(flag, 7) {
                        position.set(format!("tag{index}Voltage"), beacon_data.read_unsigned_byte()? * 10 + 2000);
                    }
                }
                5 => position.set(format!("tag{index}Name"), beacon.read_utf8(length)?),
                6 => position.set(format!("tag{index}Temp"), beacon.read_short()?),
                7 => position.set(format!("tag{index}Humidity"), beacon.read_unsigned_byte()?),
                8 => position.set(format!("tag{index}Magnet"), beacon.read_unsigned_byte()? > 0),
                9 => position.set(format!("tag{index}Motion"), beacon.read_unsigned_byte()? > 0),
                10 => position.set(format!("tag{index}MotionCount"), beacon.read_unsigned_short()?),
                11 => position.set(format!("tag{index}Pitch"), beacon.read_byte()?),
                12 => position.set(format!("tag{index}AngleRoll"), beacon.read_short()?),
                13 => position.set(format!("tag{index}LowBattery"), beacon.read_unsigned_byte()?),
                14 => position.set(format!("tag{index}Battery"), beacon.read_unsigned_short()?),
                15 => position.set(format!("tag{index}Mac"), beacon.read_hex(6)?),
                _ => beacon.skip_bytes(length)?,
            }
        }
        index += 1;
    }
    Ok(())
}

/// Reads parameters that carry their own length.
fn decode_variable_parameters(position: &mut Position, buf: &mut ByteBuf) -> Result<()> {
    let count = buf.read_unsigned_short()?;
    for _ in 0..count {
        let id = buf.read_unsigned_short()?;
        let length = buf.read_unsigned_short()?;
        match id {
            256 | 325 => position.set(Position::KEY_VIN, buf.read_string(length)?),
            281 => position.set(Position::KEY_DTCS, buf.read_string(length)?.replace(',', " ")),
            385 => decode_beacons(position, &mut buf.read_slice(length)?)?,
            548 | 10828 | 10829 | 10831 | 11317 => decode_tags(position, &mut buf.read_slice(length)?)?,
            _ => position.set(format!("{}{id}", Position::PREFIX_IO), buf.read_hex(length)?),
        }
    }
    Ok(())
}

/// A driver ID half, which has to be a number, as in Java's cast.
fn driver_part(position: &Position, key: &str) -> Result<Option<i64>> {
    match position.attributes.get(key) {
        None => Ok(None),
        Some(Value::Long(value)) => Ok(Some(*value)),
        Some(other) => bail!("{key} is not a number: {other}"),
    }
}

impl TeltonikaDecoder {
    fn new(connectionless: bool, extended: bool) -> Self {
        Self { connectionless, extended, photo_size: 0 }
    }

    fn parse_identification(&self, ctx: &mut Context, buf: &mut ByteBuf) -> Result<()> {
        let length = buf.read_unsigned_short()?;
        let imei = buf.get_string(buf.reader_index(), length)?;
        let session = ctx.device_session(&[&imei])?;

        let mut response = ByteBuf::new();
        response.write_byte(if session.is_some() { 1 } else { 0 });
        ctx.write(response);
        Ok(())
    }

    fn decode_serial(
        &mut self,
        ctx: &mut Context,
        session: &SessionRef,
        position: &mut Position,
        buf: &mut ByteBuf,
    ) -> Result<()> {
        ctx.last_location(position, None);

        let kind = buf.read_unsigned_byte()?;
        if kind == 0x0D {
            buf.read_int()?; // length
            let subtype = buf.read_unsigned_byte()?;
            if subtype == 0x01 {
                let photo_id = buf.read_unsigned_int()?;
                let size = buf.read_int()?;
                self.photo_size = 0; // a photo that is refused also ends the one before it
                ctx.new_media_buffer_sized(size)?;
                self.photo_size = size;
                send_image_request(ctx, photo_id, 0, IMAGE_PACKET_MAX.min(size))?;
            } else if subtype == 0x02 {
                let photo_id = buf.read_unsigned_int()?;
                buf.read_int()?; // offset
                let length = buf.read_unsigned_short()?;
                let data = buf.read_bytes(length)?;
                let photo = ctx.media_buffer().context("no photo in progress")?;
                if photo.writer_index() + length > self.photo_size {
                    bail!("photo exceeds {} bytes", self.photo_size);
                }
                photo.write_bytes(&data);
                let offset = photo.writer_index();
                let remaining = self.photo_size - offset;
                if remaining > 0 {
                    send_image_request(ctx, photo_id, offset, IMAGE_PACKET_MAX.min(remaining))?;
                } else {
                    position.set(Position::KEY_IMAGE, ctx.write_media_buffer(&session.unique_id, "jpg")?);
                }
            }
        } else {
            position.set(Position::KEY_TYPE, kind);

            let length = buf.read_int()?;
            if buf.is_printable(length)? {
                let text = buf.read_string(length)?;
                let data = text.trim_matches(|c: char| c <= ' ');
                if data.starts_with("UUUUww") && data.ends_with("SSS") {
                    let values = java::split(java::substring(data, 6, java::len(data) - 4)?, ";");
                    let value = |index| java::parse_double(java::at(&values, index)?);
                    for i in 0..8 {
                        position.set(format!("axle{}", i + 1), value(i)?);
                    }
                    position.set("loadTruck", value(8)?);
                    position.set("loadTrailer", value(9)?);
                    position.set("totalTruck", value(10)?);
                    position.set("totalTrailer", value(11)?);
                } else {
                    position.set(Position::KEY_RESULT, data);
                }
            } else {
                position.set(Position::KEY_RESULT, buf.read_hex(length)?);
            }
        }
        Ok(())
    }

    fn decode_location(
        &self,
        ctx: &Context,
        position: &mut Position,
        buf: &mut ByteBuf,
        codec: i32,
        model: Option<&str>,
    ) -> Result<()> {
        let model = Model::new(model);

        let global_mask = if codec == CODEC_GH3000 {
            decode_gh3000_location(ctx, position, buf)?
        } else {
            decode_standard_location(ctx, position, buf, codec)?;
            0x0f
        };

        let has_long_values = matches!(codec, CODEC_8 | CODEC_8_EXT | CODEC_16);
        for (present, length) in [
            (bits::check(global_mask, 1), 1),
            (bits::check(global_mask, 2), 2),
            (bits::check(global_mask, 3), 4),
            (has_long_values, 8),
        ] {
            if present {
                let count = read_ext_byte(buf, codec, &[CODEC_8_EXT])?;
                for _ in 0..count {
                    let id = read_ext_byte(buf, codec, &[CODEC_8_EXT, CODEC_16])?;
                    decode_parameter(position, id, buf, length, codec, &model)?;
                }
            }
        }

        // Read 16 byte data
        if self.extended {
            let count = read_ext_byte(buf, codec, &[CODEC_8_EXT])?;
            for _ in 0..count {
                let id = read_ext_byte(buf, codec, &[CODEC_8_EXT, CODEC_16])?;
                position.set(format!("{}{id}", Position::PREFIX_IO), buf.read_hex(16)?);
            }
        }

        // Read X byte data
        if codec == CODEC_8_EXT {
            decode_variable_parameters(position, buf)?;
        }

        decode_network(ctx, position, &model)?;

        if model.fmb6 {
            let msb = driver_part(position, "io195")?;
            let lsb = driver_part(position, "io196")?;
            if let (Some(msb), Some(lsb)) = (msb, lsb) {
                let mut driver = ByteBuf::new();
                driver.write_long(msb).write_long(lsb);
                position.set(Position::KEY_DRIVER_UNIQUE_ID, driver.to_utf8());
            }
        }
        Ok(())
    }

    fn parse_data(&mut self, ctx: &mut Context, buf: &mut ByteBuf, location_packet_id: i32, imei: &[&str]) -> Decoded {
        let mut positions = Vec::new();

        if !self.connectionless {
            buf.read_unsigned_int()?; // data length
        }

        let codec = buf.read_unsigned_byte()?;
        let count = buf.read_unsigned_byte()?;

        let Some(session) = ctx.device_session(imei)? else { return Ok(None) };

        for _ in 0..count {
            let mut position = ctx.new_position(&session);
            position.set_valid(true);

            match codec {
                CODEC_13 => {
                    buf.read_unsigned_byte()?; // type
                    let length = buf.read_int()?.wrapping_sub(4);
                    ctx.last_location(&mut position, Date::from_seconds(buf.read_unsigned_int()?));
                    if buf.is_printable(length)? {
                        let text = buf.read_string(length)?;
                        let data = text.trim_matches(|c: char| c <= ' ');
                        if data.starts_with("GTSL") {
                            position.set(Position::KEY_DRIVER_UNIQUE_ID, java::at(&java::split(data, "|"), 4)?);
                        } else {
                            position.set(Position::KEY_RESULT, data);
                        }
                    } else {
                        position.set(Position::KEY_RESULT, buf.read_hex(length)?);
                    }
                }
                CODEC_12 => self.decode_serial(ctx, &session, &mut position, buf)?,
                _ => {
                    let model = ctx.session_model(&session);
                    self.decode_location(ctx, &mut position, buf, codec, model.as_deref())?;
                }
            }

            if !position.outdated || !position.attributes.is_empty() {
                positions.push(position);
            }
        }

        if codec != CODEC_12 && codec != CODEC_13 {
            let mut response = ByteBuf::new();
            if self.connectionless {
                response
                    .write_short(5)
                    .write_short(0)
                    .write_byte(0x01)
                    .write_byte(location_packet_id)
                    .write_byte(count);
            } else {
                response.write_int(count);
            }
            ctx.write(response);
        }

        Ok((!positions.is_empty()).then_some(positions))
    }

    fn decode_tcp(&mut self, ctx: &mut Context, buf: &mut ByteBuf) -> Decoded {
        if buf.get_unsigned_short(0)? > 0 {
            self.parse_identification(ctx, buf)?;
            Ok(None)
        } else {
            buf.skip_bytes(4)?;
            self.parse_data(ctx, buf, 0, &[])
        }
    }

    fn decode_udp(&mut self, ctx: &mut Context, buf: &mut ByteBuf) -> Decoded {
        if buf.get_int(buf.reader_index())? == 0 {
            buf.skip_bytes(4)?; // preamble
            buf.read_unsigned_int()?; // data length
            return self.parse_data(ctx, buf, 0, &[]);
        }

        buf.read_unsigned_short()?; // length
        buf.read_unsigned_short()?; // packet id
        buf.read_unsigned_byte()?; // packet type
        let location_packet_id = buf.read_unsigned_byte()?;
        let imei_length = buf.read_unsigned_short()?;
        let imei = buf.read_string(imei_length)?;

        self.parse_data(ctx, buf, location_packet_id, &[&imei])
    }
}

impl ProtocolDecoder for TeltonikaDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;

        if buf.readable_bytes() == 1 && buf.get_unsigned_byte(buf.reader_index())? == 0xff {
            return Ok(None);
        }

        if self.connectionless { self.decode_udp(ctx, &mut buf) } else { self.decode_tcp(ctx, &mut buf) }
    }

    fn configure(&mut self, setting: &str, value: &Value) -> Result<()> {
        match setting {
            "setExtended" => self.extended = value.as_bool().unwrap_or(false),
            _ => bail!("no setting {setting}"),
        }
        Ok(())
    }
}

struct TeltonikaEncoder;

fn encode_content(content: &[u8]) -> Result<ByteBuf> {
    let mut buf = ByteBuf::new();
    buf.write_int(0)
        .write_int(content.len() as i32 + 8)
        .write_byte(CODEC_12)
        .write_byte(1) // quantity
        .write_byte(5) // type
        .write_int(content.len() as i32)
        .write_bytes(content)
        .write_byte(1); // quantity
    let checksum = checksum::crc16(checksum::CRC16_IBM, buf.bytes(8, buf.writer_index() - 8)?);
    buf.write_int(checksum);
    Ok(buf)
}

/// Java `text.matches("(\\p{XDigit}{2})+")`.
pub(crate) fn is_hex(text: &str) -> bool {
    !text.is_empty() && text.len().is_multiple_of(2) && text.bytes().all(|b| b.is_ascii_hexdigit())
}

impl ProtocolEncoder for TeltonikaEncoder {
    fn encode(&mut self, _ctx: &mut Context, command: &mut Command) -> Result<Option<Message>> {
        let content = match command.kind.as_str() {
            Command::TYPE_ENGINE_STOP => encode_content(b"setdigout 1")?,
            Command::TYPE_ENGINE_RESUME => encode_content(b"setdigout 0")?,
            Command::TYPE_CUSTOM => {
                let data = command.get_string(Command::KEY_DATA).context("command has no data")?;
                if is_hex(&data) {
                    encode_content(&data::parse_hex(&data)?)?
                } else {
                    encode_content(ByteBuf::from(data.as_str()).as_slice())?
                }
            }
            _ => return Ok(None),
        };
        Ok(Some(content.into()))
    }
}

fleet_core::protocol_test!("teltonika", |pipeline, class, args| match class {
    "TeltonikaFrameDecoder" => {
        pipeline.frame(TeltonikaFrameDecoder);
    }
    "TeltonikaProtocolDecoder" => {
        pipeline.decoder(TeltonikaDecoder::new(args.bool(0), false));
    }
    "TeltonikaProtocolEncoder" => {
        pipeline.encoder(TeltonikaEncoder);
    }
    other => panic!("{other}"),
});
