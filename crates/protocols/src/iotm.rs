// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2020 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::mqtt::{self, MqttMessage};
use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("iotm").data_commands(&[Command::TYPE_OUTPUT_CONTROL]).tcp(|pipeline, _config| {
        pipeline.mqtt().encoder(IotmEncoder).decoder(IotmDecoder);
    })
}

const SENSOR_TRUE: i32 = 1;
const SENSOR_FLOAT: i32 = 12;
const SENSOR_LOCATION: i32 = 14;

struct IotmDecoder;

fn read_value(buf: &mut ByteBuf, sensor_type: i32) -> Result<Option<Value>> {
    Ok(Some(match sensor_type {
        0 => Value::Bool(false),
        SENSOR_TRUE => Value::Bool(true),
        3 => Value::Int(0),
        4 => Value::Int(buf.read_unsigned_byte()?),
        5 => Value::Int(buf.read_unsigned_short_le()?),
        6 => Value::Long(buf.read_unsigned_int_le()?),
        7 | 11 => Value::Long(buf.read_long_le()?),
        8 => Value::Int(buf.read_byte()?),
        9 => Value::Int(buf.read_short_le()?),
        10 => Value::Int(buf.read_int_le()?),
        SENSOR_FLOAT => Value::Double(widen(buf.read_float_le()?)),
        13 => Value::Double(buf.read_double_le()?),
        32 => {
            let length = buf.read_unsigned_byte()?;
            Value::String(buf.read_string(length)?)
        }
        33 => {
            let length = buf.read_unsigned_byte()?;
            Value::String(data::print_hex(&buf.read_bytes(length)?))
        }
        64 => {
            let length = buf.read_unsigned_short_le()?;
            Value::String(buf.read_string(length)?)
        }
        65 => {
            let length = buf.read_unsigned_short_le()?;
            Value::String(data::print_hex(&buf.read_bytes(length)?))
        }
        _ => return Ok(None),
    }))
}

/// Traccar keeps a `Float`, which prints with its own few digits: 0.1 and not 0.10000000149011612.
fn widen(value: f32) -> f64 {
    value.to_string().parse().unwrap_or(value as f64)
}

fn to_f64(value: &Value, sensor_type: i32) -> Result<f64> {
    match value {
        Value::Int(v) => Ok(*v as f64),
        Value::Long(v) => Ok(*v as f64),
        Value::Double(v) if sensor_type == SENSOR_FLOAT => Ok(*v as f32 as f64),
        Value::Double(v) => Ok(*v),
        other => bail!("{other:?} is not a number"),
    }
}

fn to_i64(value: &Value) -> Result<i64> {
    match value {
        Value::Int(v) => Ok(*v as i64),
        Value::Long(v) => Ok(*v),
        Value::Double(v) => Ok(*v as i64),
        other => bail!("{other:?} is not a number"),
    }
}

fn decode_sensor(position: &mut Position, record: &mut ByteBuf, sensor_type: i32, sensor_id: i32) -> Result<()> {
    let Some(value) = read_value(record, sensor_type)? else { return Ok(()) };
    let active = sensor_type == SENSOR_TRUE;
    // Unlike `set`, this also stores empty text.
    let mut put = |key: &str| {
        position.attributes.0.insert(key.to_owned(), value.clone());
    };
    match sensor_id {
        0x0002 => position.set(Position::KEY_MOTION, active),
        0x0008 | 0x009B => {
            if active {
                position.add_alarm(Position::ALARM_JAMMING);
            }
        }
        0x0010..=0x0015 => position.set(format!("{}{}", Position::PREFIX_IN, sensor_id - 0x0010 + 2), active),
        0x0062 => position.set("doorFL", active),
        0x0063 => position.set("doorFR", active),
        0x0064 => position.set("doorRL", active),
        0x0065 => position.set("doorRR", active),
        0x001E => position.set("buttonPresent", active),
        0x006D => position.set(Position::KEY_IGNITION, active),
        0x008B => position.set("handBrake", active),
        0x008C => position.set("footBrake", active),
        0x0094..=0x0096 => position.set(format!("{}{}", Position::PREFIX_OUT, sensor_id - 0x0094 + 1), active),
        0x009A => position.set(format!("{}4", Position::PREFIX_OUT), active),
        0x2000 => put(Position::KEY_OBD_SPEED),
        0x2001 => put(Position::KEY_SATELLITES),
        0x2006 => put(Position::KEY_THROTTLE),
        0x2007 => put(Position::KEY_FUEL),
        0x2008 => put(Position::KEY_COOLANT_TEMP),
        0x2009 => put("fuel2"),
        0x200A => put(Position::KEY_ENGINE_LOAD),
        0x2041 => put(Position::KEY_BATTERY_LEVEL),
        0x3000 => position.set(Position::KEY_POWER, to_f64(&value, sensor_type)? / 1000.0),
        0x3001..=0x3003 => {
            let key = format!("{}{}", Position::PREFIX_ADC, 0x3003 - sensor_id + 3);
            position.set(key, to_f64(&value, sensor_type)? / 1000.0);
        }
        0x3004 => position.set(Position::KEY_BATTERY, to_f64(&value, sensor_type)? / 1000.0),
        0x300C => put(Position::KEY_RPM),
        0x3021 => position.set(Position::KEY_FUEL_CONSUMPTION, to_f64(&value, sensor_type)? / 20.0),
        0x3037 => position.set("cargoWeight", to_i64(&value)?.wrapping_mul(2)),
        0x4001 => put(Position::KEY_FUEL_USED),
        0x4002 => put(Position::KEY_HOURS),
        0x4003 => position.set(Position::KEY_ODOMETER, to_i64(&value)?.wrapping_mul(5)),
        0x4063 => put(Position::KEY_AXLE_WEIGHT),
        0x5000 => position.set(Position::KEY_DRIVER_UNIQUE_ID, value.to_string()),
        0x5004..=0x5007 => put(&format!("{}{}", Position::PREFIX_TEMP, sensor_id - 0x5004 + 1)),
        0x500D => position.set("trailerId", value.to_string()),
        0xA000 => put(Position::KEY_DEVICE_TEMP),
        0xA001 => put(Position::KEY_ACCELERATION),
        0xA002 => put("cornering"),
        0xA017..=0xA01A => put(&format!("{}{}", Position::PREFIX_TEMP, sensor_id - 0xA017 + 1)),
        0xB002 => put(Position::KEY_OBD_ODOMETER),
        _ => put(&format!("{}{sensor_id}", Position::PREFIX_IO)),
    }
    Ok(())
}

fn decode_record(position: &mut Position, record: &mut ByteBuf) -> Result<()> {
    position.set_time(Date::from_seconds(record.read_unsigned_int_le()?));

    while record.is_readable() {
        let sensor_type = record.read_unsigned_byte()?;
        let sensor_id = record.read_unsigned_short_le()?;
        if sensor_type == SENSOR_LOCATION {
            position.set_valid(true);
            position.set_latitude(record.read_float_le()? as f64)?;
            position.set_longitude(record.read_float_le()? as f64)?;
            position.set_speed(units::knots_from_kph(record.read_unsigned_short_le()? as f64));

            position.set(Position::KEY_HDOP, record.read_unsigned_byte()? as f64 / 10.0);
            position.set(Position::KEY_SATELLITES, record.read_unsigned_byte()?);

            position.set_course(record.read_unsigned_short_le()? as f64);
            position.set_altitude(record.read_short_le()? as f64);
        } else {
            decode_sensor(position, record, sensor_type, sensor_id)?;
        }
    }
    Ok(())
}

fn decode_payload(ctx: &mut Context, session: &SessionRef, buf: &mut ByteBuf) -> Decoded {
    let mut positions = Vec::new();

    buf.read_unsigned_byte()?; // structure version

    while buf.readable_bytes() > 1 {
        let kind = buf.read_unsigned_byte()?;
        let length = buf.read_unsigned_short_le()?;
        let mut record = buf.read_slice(length)?;
        match kind {
            1 => {
                let mut position = ctx.new_position(session);
                decode_record(&mut position, &mut record)?;
                positions.push(position);
            }
            3 => {
                let mut position = ctx.new_position(session);
                ctx.last_location(&mut position, Date::from_seconds(record.read_unsigned_int_le()?));
                record.read_unsigned_byte()?; // function identifier
                position.set(Position::KEY_EVENT, record.read_unsigned_byte()?);
                positions.push(position);
            }
            _ => {}
        }
    }

    buf.read_unsigned_byte()?; // checksum

    Ok(Some(positions).filter(|positions| !positions.is_empty()))
}

impl ProtocolDecoder for IotmDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        mqtt::decode(ctx, message, |ctx, session, _topic, payload| decode_payload(ctx, session, payload))
    }
}

struct IotmEncoder;

impl ProtocolEncoder for IotmEncoder {
    fn encode(&mut self, ctx: &mut Context, command: &mut Command) -> Result<Option<Message>> {
        if command.kind != Command::TYPE_OUTPUT_CONTROL {
            return Ok(None);
        }

        let unique_id = ctx.unique_id(command.device_id)?;

        let mut buf = ByteBuf::new();
        buf.write_byte(2); // structure version

        buf.write_byte(2) // record type imei
            .write_short_le(8) // record length
            .write_long_le(java::parse_long(&unique_id)?);

        buf.write_byte(4) // record type output control
            .write_short_le(10) // record length
            .write_int_le(i32::MAX) // expiration
            .write_byte(command.get_i32(Command::KEY_INDEX)?.wrapping_sub(1)) // output id
            .write_byte(0) // output command index
            .write_byte(3) // length
            .write_byte(command.get_i32(Command::KEY_DATA)?)
            .write_byte(0xB0)
            .write_byte(0xB1);

        let checksum = checksum::sum(buf.as_slice());
        buf.write_byte(checksum);

        let message = MqttMessage::Publish { topic: format!("{unique_id}/OUTC"), packet_id: 0, qos: 1, payload: buf };
        Ok(Some(message.into()))
    }
}

fleet_core::protocol_test!("iotm", |pipeline, class, _args| match class {
    "IotmProtocolDecoder" => {
        pipeline.decoder(IotmDecoder);
    }
    other => panic!("{other}"),
});
