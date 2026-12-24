// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2016 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

use crate::tk103::integer;

pub fn protocol() -> Protocol {
    Protocol::new("huasheng")
        .data_commands(&[
            Command::TYPE_POSITION_PERIODIC,
            Command::TYPE_OUTPUT_CONTROL,
            Command::TYPE_ALARM_ARM,
            Command::TYPE_ALARM_DISARM,
            Command::TYPE_SET_SPEED_LIMIT,
        ])
        .tcp(|pipeline, _config| {
            pipeline.frame(HuaShengFrameDecoder).encoder(HuaShengEncoder).decoder(HuaShengDecoder);
        })
}

const MSG_POSITION: i32 = 0xAA00;
const MSG_POSITION_RSP: i32 = 0xFF01;
const MSG_LOGIN: i32 = 0xAA02;
const MSG_LOGIN_RSP: i32 = 0xFF03;
const MSG_UPFAULT: i32 = 0xAA12;
const MSG_HSO_REQ: i32 = 0x0002;
const MSG_HSO_RSP: i32 = 0x0003;
const MSG_SET_REQ: i32 = 0xAA04;
const MSG_CTRL_REQ: i32 = 0xAA16;

struct HuaShengFrameDecoder;

impl FrameDecoder for HuaShengFrameDecoder {
    fn decode(&mut self, _ctx: &mut Context, buf: &mut ByteBuf) -> Result<Option<ByteBuf>> {
        if buf.readable_bytes() < 2 {
            return Ok(None);
        }

        let index = buf.index_of(buf.reader_index() + 1, buf.writer_index(), 0xC0);
        if index == -1 {
            return Ok(None);
        }

        let mut result = ByteBuf::new();
        while buf.reader_index() <= index {
            match buf.read_unsigned_byte()? {
                0xDB => match buf.read_unsigned_byte()? {
                    0xDC => {
                        result.write_byte(0xC0);
                    }
                    0xDD => {
                        result.write_byte(0xDB);
                    }
                    _ => {}
                },
                b => {
                    result.write_byte(b);
                }
            }
        }
        Ok(Some(result))
    }
}

/// A message with the header that both directions share.
fn encode_message(flags: i32, kind: i32, index: i32, content: &ByteBuf) -> ByteBuf {
    let mut buf = ByteBuf::new();
    buf.write_byte(0xC0)
        .write_short(flags) // flag and version
        .write_short(12 + content.readable_bytes())
        .write_short(kind)
        .write_short(0) // checksum
        .write_int(index)
        .write_buf(content)
        .write_byte(0xC0);
    buf
}

fn send_response(ctx: &mut Context, kind: i32, index: i32, content: &ByteBuf) {
    ctx.write(encode_message(0x0100, kind, index, content));
}

fn decode_alarm(event: i32) -> Option<&'static str> {
    match event {
        4 => Some(Position::ALARM_FATIGUE_DRIVING),
        6 => Some(Position::ALARM_SOS),
        7 => Some(Position::ALARM_BRAKING),
        8 => Some(Position::ALARM_ACCELERATION),
        9 => Some(Position::ALARM_CORNERING),
        10 => Some(Position::ALARM_ACCIDENT),
        16 => Some(Position::ALARM_REMOVING),
        _ => None,
    }
}

struct HuaShengDecoder;

impl ProtocolDecoder for HuaShengDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;

        buf.skip_bytes(1)?; // start marker
        buf.read_unsigned_byte()?; // flag
        buf.read_unsigned_byte()?; // reserved
        buf.read_unsigned_short()?; // length

        let kind = buf.read_unsigned_short()?;

        buf.read_unsigned_short()?; // checksum
        let index = buf.read_int()?;

        match kind {
            MSG_LOGIN => {
                decode_login(ctx, &mut buf, index)?;
                Ok(None)
            }
            MSG_HSO_REQ => {
                send_response(ctx, MSG_HSO_RSP, index, &ByteBuf::new());
                Ok(None)
            }
            MSG_UPFAULT => decode_fault_codes(ctx, &mut buf),
            MSG_POSITION => decode_position(ctx, &mut buf, index),
            _ => Ok(None),
        }
    }
}

fn decode_login(ctx: &mut Context, buf: &mut ByteBuf, index: i32) -> Result<()> {
    while buf.readable_bytes() > 4 {
        let subtype = buf.read_unsigned_short()?;
        let length = buf.read_unsigned_short()? - 4;
        if subtype == 0x0003 {
            let imei = buf.read_string(length)?;
            if ctx.device_session(&[&imei])?.is_some() {
                let success = ByteBuf::from([0]);
                send_response(ctx, MSG_LOGIN_RSP, index, &success);
            }
        } else {
            buf.skip_bytes(length)?;
        }
    }
    Ok(())
}

fn decode_fault_codes(ctx: &mut Context, buf: &mut ByteBuf) -> Decoded {
    let Some(session) = ctx.existing_session()? else { return Ok(None) };
    let mut position = ctx.new_position(&session);

    ctx.last_location(&mut position, None);

    buf.read_unsigned_short()?; // type
    buf.read_unsigned_short()?; // length

    let mut codes = String::new();
    while buf.readable_bytes() > 2 {
        let value = buf.read_unsigned_short()?;
        let digit = value >> 12;
        let prefix = match digit >> 2 {
            1 => 'C',
            2 => 'B',
            3 => 'U',
            _ => 'P',
        };
        codes.push_str(&format!("{prefix}{}{:03x}", digit % 4, value & 0xfff));
        if buf.readable_bytes() > 2 {
            codes.push(' ');
        }
    }

    position.set(Position::KEY_DTCS, codes);

    Ok(Some(vec![position]))
}

fn decode_position(ctx: &mut Context, buf: &mut ByteBuf, index: i32) -> Decoded {
    let Some(session) = ctx.existing_session()? else { return Ok(None) };
    let mut position = ctx.new_position(&session);

    let status = buf.read_unsigned_short()?;

    position.set_valid(bits::check(status, 15));

    position.set(Position::KEY_STATUS, status);
    position.set(Position::KEY_IGNITION, bits::check(status, 14));

    let event = buf.read_unsigned_short()?;
    position.add_alarm(decode_alarm(event));
    position.set(Position::KEY_EVENT, event);

    let time = buf.read_string(12)?;
    let field = |index: i32| java::parse_int(java::substring(&time, index * 2, index * 2 + 2)?);
    let date_builder =
        DateBuilder::new().set_date(field(0)?, field(1)?, field(2)?).set_time(field(3)?, field(4)?, field(5)?);
    position.set_time(date_builder.get_date());

    position.set_longitude(buf.read_int()? as f64 / 100000.0)?;
    position.set_latitude(buf.read_int()? as f64 / 100000.0)?;

    position.set_speed(units::knots_from_kph(buf.read_unsigned_short()? as f64));
    position.set_course(buf.read_unsigned_short()? as f64);
    position.set_altitude(buf.read_unsigned_short()? as f64);

    buf.read_unsigned_short()?; // odometer speed

    let mut network = Network::new();

    while buf.readable_bytes() > 4 {
        let subtype = buf.read_unsigned_short()?;
        let length = (buf.read_unsigned_short()? - 4).max(0);
        let end_index = buf.reader_index() + length;
        match subtype {
            0x0001 => {
                position.set(Position::KEY_COOLANT_TEMP, buf.read_unsigned_byte()? - 40);
                position.set(Position::KEY_RPM, buf.read_unsigned_short()?);
                position.set("averageSpeed", buf.read_unsigned_byte()?);
                buf.read_unsigned_short()?; // interval fuel consumption
                position.set(Position::KEY_FUEL_CONSUMPTION, buf.read_unsigned_short()? as f64 / 100.0);
                position.set(Position::KEY_ODOMETER_TRIP, buf.read_unsigned_short()?);
                position.set(Position::KEY_POWER, buf.read_unsigned_short()? as f64 / 100.0);
                position.set(Position::KEY_FUEL, buf.read_unsigned_byte()? as f64 * 0.4);
                if end_index - buf.reader_index() >= 7 {
                    position.set("fuelLevel2", buf.read_unsigned_short()?);
                }
                buf.read_unsigned_int()?; // trip id
                if buf.reader_index() < end_index {
                    position.set("adBlueLevel", buf.read_unsigned_byte()? as f64 * 0.4);
                }
            }
            0x0005 => {
                position.set(Position::KEY_RSSI, buf.read_unsigned_byte()?);
                position.set(Position::KEY_HDOP, buf.read_unsigned_byte()?);
                buf.read_unsigned_int()?; // run time
            }
            0x0009 => position.set(Position::KEY_VIN, buf.read_string(length)?),
            0x0010 => {
                position.set(Position::KEY_ODOMETER, java::parse_double(&buf.read_string(length)?)? * 1000.0);
            }
            0x0011 => position.set(Position::KEY_HOURS, buf.read_unsigned_int()? as f64 / 20.0),
            0x0014 => {
                buf.read_unsigned_byte()?; // valid flag
                position.set(Position::KEY_ENGINE_LOAD, buf.read_unsigned_byte()? as f64 / 255.0);
                position.set("timingAdvance", buf.read_unsigned_byte()? as f64 * 0.5);
                position.set("airTemp", buf.read_unsigned_byte()? - 40);
                position.set("airFlow", buf.read_unsigned_short()? as f64 / 100.0);
                position.set(Position::KEY_THROTTLE, buf.read_unsigned_byte()? as f64 / 255.0);
            }
            0x0020 => {
                for cell in java::split(&buf.read_string(length)?, "+") {
                    let values = java::split(cell, "@");
                    network.add_cell_tower(CellTower::new(
                        java::parse_int(java::at(&values, 0)?)?,
                        java::parse_int(java::at(&values, 1)?)?,
                        java::parse_int_radix(java::at(&values, 2)?, 16)?,
                        java::parse_long_radix(java::at(&values, 3)?, 16)?,
                    ));
                }
            }
            0x0021 => {
                for point in java::split(&buf.read_string(length)?, "+") {
                    let values = java::split(point, "@");
                    let signal = java::parse_int(java::at(&values, 1)?)?;
                    network.add_wifi_access_point(WifiAccessPoint::new(java::at(&values, 0)?, signal));
                }
            }
            _ => buf.skip_bytes(length)?,
        }
        buf.set_reader_index(end_index)?;
    }

    if network.cell_towers.is_some() || network.wifi_access_points.is_some() {
        position.set_network(network);
    }

    send_response(ctx, MSG_POSITION_RSP, index, &ByteBuf::new());

    Ok(Some(vec![position]))
}

struct HuaShengEncoder;

impl ProtocolEncoder for HuaShengEncoder {
    fn encode(&mut self, _ctx: &mut Context, command: &mut Command) -> Result<Option<Message>> {
        let mut content = ByteBuf::new();
        let kind = match command.kind.as_str() {
            Command::TYPE_POSITION_PERIODIC => {
                content
                    .write_short(0x0002)
                    .write_short(6) // length
                    .write_short(integer(command, Command::KEY_FREQUENCY)?);
                MSG_SET_REQ
            }
            Command::TYPE_OUTPUT_CONTROL => {
                let index = integer(command, Command::KEY_INDEX)?;
                let data = integer(command, Command::KEY_DATA)?;
                content.write_byte(index.wrapping_sub(1).wrapping_mul(2).wrapping_add(2i32.wrapping_sub(data)));
                MSG_CTRL_REQ
            }
            Command::TYPE_ALARM_ARM | Command::TYPE_ALARM_DISARM => {
                content
                    .write_short(0x0001)
                    .write_short(5) // length
                    .write_byte(i32::from(command.kind == Command::TYPE_ALARM_ARM));
                MSG_SET_REQ
            }
            Command::TYPE_SET_SPEED_LIMIT => {
                content
                    .write_short(0x0004)
                    .write_short(6) // length
                    .write_short(integer(command, Command::KEY_DATA)?);
                MSG_SET_REQ
            }
            _ => return Ok(None),
        };
        Ok(Some(encode_message(0x0000, kind, 1, &content).into()))
    }
}

fleet_core::protocol_test!("huasheng", |pipeline, class, _args| match class {
    "HuaShengFrameDecoder" => {
        pipeline.frame(HuaShengFrameDecoder);
    }
    "HuaShengProtocolDecoder" => {
        pipeline.decoder(HuaShengDecoder);
    }
    "HuaShengProtocolEncoder" => {
        pipeline.encoder(HuaShengEncoder);
    }
    other => panic!("{other}"),
});
