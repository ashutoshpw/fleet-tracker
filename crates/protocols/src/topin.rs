// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2015 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

use crate::gt06::{GpsFormat, Gt06FrameDecoder, decode_gps, utc_fields};

pub fn protocol() -> Protocol {
    Protocol::new("topin").data_commands(&[Command::TYPE_SOS_NUMBER]).tcp(|pipeline, _config| {
        pipeline.frame(Gt06FrameDecoder).encoder(TopinEncoder).decoder(TopinDecoder);
    })
}

const MSG_LOGIN: i32 = 0x01;
const MSG_GPS_2: i32 = 0x08;
const MSG_GPS_OFFLINE_2: i32 = 0x09;
const MSG_GPS: i32 = 0x10;
const MSG_GPS_OFFLINE: i32 = 0x11;
const MSG_STATUS: i32 = 0x13;
const MSG_WIFI_OFFLINE: i32 = 0x17;
const MSG_LBS_WIFI: i32 = 0x18;
const MSG_LBS_WIFI_OFFLINE: i32 = 0x19;
const MSG_LBS_WIFI_2: i32 = 0x1A;
const MSG_TIME_UPDATE: i32 = 0x30;
const MSG_SOS_NUMBER: i32 = 0x41;
const MSG_WIFI: i32 = 0x69;
const MSG_VIBRATION: i32 = 0x94;
const MSG_SOS_ALARM: i32 = 0x99;

struct TopinDecoder;

fn send_response(ctx: &mut Context, length: i32, kind: i32, content: &[u8]) {
    let mut response = ByteBuf::new();
    response.write_short(0x7878).write_byte(length).write_byte(kind).write_bytes(content).write_string("\r\n");
    ctx.write(response);
}

fn update_time(ctx: &mut Context, kind: i32) -> Result<()> {
    let [year, month, day, hour, minute, second] = utc_fields(Date::now())?;
    let mut content = ByteBuf::new();
    content.write_short(year).write_byte(month).write_byte(day).write_byte(hour).write_byte(minute).write_byte(second);
    send_response(ctx, content.readable_bytes(), kind, content.as_slice());
    Ok(())
}

fn read_coordinate(buf: &mut ByteBuf) -> Result<f64> {
    let degrees = buf.read_unsigned_byte()?;
    let negative = buf.get_unsigned_byte(buf.reader_index())? & 0xf0 > 0;
    let decimal = buf.read_unsigned_medium()? & 0x0fffff;
    let result = degrees as f64 + decimal as f64 / 1000000.0;
    Ok(if negative { -result } else { result })
}

fn decode_alarm(alarms: i32) -> Option<&'static str> {
    if bits::check(alarms, 0) {
        Some(Position::ALARM_VIBRATION)
    } else if bits::check(alarms, 1) {
        Some(Position::ALARM_OVERSPEED)
    } else if bits::check(alarms, 4) {
        Some(Position::ALARM_LOW_POWER)
    } else {
        None
    }
}

impl ProtocolDecoder for TopinDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;

        buf.skip_bytes(2)?; // header
        let length = buf.read_unsigned_byte()?;
        let kind = buf.read_unsigned_byte()?;

        if kind == MSG_LOGIN {
            let id = data::print_hex(&buf.read_bytes(8)?);
            let known = ctx.device_session(&[java::substring_from(&id, 1)?])?.is_some();
            send_response(ctx, length, kind, &[if known { 0x01 } else { 0x44 }]);
            update_time(ctx, MSG_TIME_UPDATE)?;
            return Ok(None);
        }

        let Some(session) = ctx.existing_session()? else { return Ok(None) };
        let mut position = ctx.new_position(&session);

        match kind {
            MSG_GPS_2 | MSG_GPS_OFFLINE_2 => {
                if buf.readable_bytes() <= 2 {
                    return Ok(None);
                }
                decode_gps_2(&mut position, &mut buf)?;
                position.set_valid(kind == MSG_GPS_2);
            }
            MSG_GPS | MSG_GPS_OFFLINE => {
                let time = buf.bytes(buf.reader_index(), 6)?.to_vec();
                decode_gps(&mut position, &mut buf, GpsFormat::default(), TimeZone::UTC)?;
                if buf.readable_bytes() >= 5 {
                    position.set_altitude(buf.read_short()? as f64);
                    position.add_alarm(decode_alarm(buf.read_unsigned_byte()?));
                }
                send_response(ctx, length, kind, &time);
            }
            MSG_TIME_UPDATE => {
                update_time(ctx, kind)?;
                return Ok(None);
            }
            MSG_STATUS => {
                ctx.last_location(&mut position, None);
                let content = buf.bytes(buf.reader_index(), buf.readable_bytes() - 2)?.to_vec();
                decode_status(&mut position, &mut buf)?;
                send_response(ctx, length, kind, &content);
            }
            MSG_WIFI | MSG_WIFI_OFFLINE | MSG_LBS_WIFI | MSG_LBS_WIFI_2 | MSG_LBS_WIFI_OFFLINE => {
                let time = buf.read_bytes(6)?;
                decode_network(ctx, &mut position, &mut buf, &time, kind, length)?;
                send_response(ctx, length, kind, &time);
            }
            MSG_VIBRATION => {
                ctx.last_location(&mut position, None);
                position.add_alarm(Position::ALARM_VIBRATION);
            }
            MSG_SOS_ALARM => {
                ctx.last_location(&mut position, None);
                position.add_alarm(Position::ALARM_SOS);
            }
            _ => return Ok(None),
        }

        Ok(Some(vec![position]))
    }
}

fn decode_gps_2(position: &mut Position, buf: &mut ByteBuf) -> Result<()> {
    let date = DateBuilder::new()
        .set_date(buf.read_unsigned_byte()?, buf.read_unsigned_byte()?, buf.read_unsigned_byte()?)
        .set_time(buf.read_unsigned_byte()?, buf.read_unsigned_byte()?, buf.read_unsigned_byte()?);
    position.set_time(date.get_date());

    position.set_latitude(read_coordinate(buf)?)?;
    position.set_longitude(read_coordinate(buf)?)?;

    buf.skip_bytes(4 + 4)?; // second coordinates

    position.set_speed(units::knots_from_kph(buf.read_unsigned_byte()? as f64));
    position.set_course((buf.read_unsigned_byte()? * 2) as f64);
    position.set(Position::KEY_SATELLITES, buf.read_unsigned_byte()?);
    Ok(())
}

fn decode_status(position: &mut Position, buf: &mut ByteBuf) -> Result<()> {
    position.set(Position::KEY_BATTERY_LEVEL, buf.read_unsigned_byte()?);
    position.set(Position::KEY_VERSION_FW, buf.read_unsigned_byte()?);
    buf.read_unsigned_byte()?; // timezone
    buf.read_unsigned_byte()?; // interval
    if buf.readable_bytes() > 2 {
        position.set(Position::KEY_RSSI, buf.read_unsigned_byte()?);
    }
    if buf.readable_bytes() >= 3 + 2 {
        buf.skip_bytes(3)?; // temperature
    }
    if buf.readable_bytes() > 2 {
        position.set(Position::KEY_CHARGE, buf.read_unsigned_byte()? > 0);
    }
    if buf.readable_bytes() > 2 {
        position.set(Position::KEY_HEART_RATE, buf.read_unsigned_byte()?);
    }
    Ok(())
}

fn decode_network(
    ctx: &Context,
    position: &mut Position,
    buf: &mut ByteBuf,
    time: &[u8],
    kind: i32,
    wifi_count: i32,
) -> Result<()> {
    let mut time = ByteBuf::from(time);
    let date = DateBuilder::new()
        .set_year(bcd::read_integer(&mut time, 2)?)
        .set_month(bcd::read_integer(&mut time, 2)?)
        .set_day(bcd::read_integer(&mut time, 2)?)
        .set_hour(bcd::read_integer(&mut time, 2)?)
        .set_minute(bcd::read_integer(&mut time, 2)?)
        .set_second(bcd::read_integer(&mut time, 2)?);
    ctx.last_location(position, date.get_date());

    let mut network = Network::new();
    for _ in 0..wifi_count {
        let mac = crate::gt06::read_mac(buf)?;
        network.add_wifi_access_point(WifiAccessPoint::new(mac, buf.read_unsigned_byte()?));
    }

    let cell_count = buf.read_unsigned_byte()?;
    let mcc = buf.read_unsigned_short()?;
    let mnc = buf.read_unsigned_byte()?;
    for _ in 0..cell_count {
        let (lac, cid) = if kind == MSG_LBS_WIFI_2 {
            (buf.read_int()?, buf.read_unsigned_int()?)
        } else {
            (buf.read_unsigned_short()?, buf.read_unsigned_short()? as i64)
        };
        network.add_cell_tower(CellTower::with_signal(mcc, mnc, lac, cid, buf.read_unsigned_byte()?));
    }

    if buf.readable_bytes() > 2 {
        position.add_alarm(decode_alarm(buf.read_unsigned_byte()?));
    }

    position.set_network(network);
    Ok(())
}

struct TopinEncoder;

fn encode_content(kind: i32, content: &ByteBuf) -> ByteBuf {
    let mut buf = ByteBuf::new();
    buf.write_short(0x7878)
        .write_byte(1 + content.readable_bytes()) // message length
        .write_byte(kind)
        .write_buf(content)
        .write_string("\r\n");
    buf
}

impl ProtocolEncoder for TopinEncoder {
    fn encode(&mut self, ctx: &mut Context, command: &mut Command) -> Result<Option<Message>> {
        // Traccar doesn't offer the commands at all with this setting.
        if ctx.protocol_bool(&keys::PROTOCOL_DISABLE_COMMANDS) {
            bail!("Commands are disabled for protocol {}", ctx.protocol());
        }
        match command.kind.as_str() {
            Command::TYPE_SOS_NUMBER => {
                let phone = command.get_string(Command::KEY_PHONE).context("command has no phone")?;
                Ok(Some(encode_content(MSG_SOS_NUMBER, &ByteBuf::from(phone.as_str())).into()))
            }
            _ => Ok(None),
        }
    }
}

fleet_core::protocol_test!("topin", |pipeline, class, _args| match class {
    "TopinProtocolDecoder" => {
        pipeline.decoder(TopinDecoder);
    }
    "TopinProtocolEncoder" => {
        pipeline.encoder(TopinEncoder);
    }
    other => panic!("{other}"),
});
