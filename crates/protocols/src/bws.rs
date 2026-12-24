// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2025 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("bws").data_commands(&[Command::TYPE_ENGINE_STOP, Command::TYPE_ENGINE_RESUME]).udp(
        |pipeline, _config| {
            pipeline.encoder(BwsEncoder).decoder(BwsDecoder);
        },
    )
}

const MSG_ACK: i32 = 0x40;
const MSG_NACK: i32 = 0x41;
const MSG_ACTION: i32 = 0x42;

fn encode_message(device_type: i32, id: &[u8], kind: i32, index: i32, content: &[u8]) -> ByteBuf {
    let mut buf = ByteBuf::new();
    buf.write_byte(device_type).write_bytes(id).write_byte(kind).write_byte(index).write_bytes(content);
    let checksum = checksum::crc8(checksum::CRC8_DALLAS, buf.as_slice());
    buf.write_byte(checksum);
    buf
}

fn decode_alarm(value: i32) -> Option<&'static str> {
    Some(match value {
        0x09 => Position::ALARM_MOVEMENT,
        0x28 => Position::ALARM_ACCELERATION,
        0x29 => Position::ALARM_BRAKING,
        0x30 => Position::ALARM_CORNERING,
        0x34 => Position::ALARM_REMOVING,
        0x36 => Position::ALARM_IDLE,
        _ => return None,
    })
}

struct BwsDecoder;

impl ProtocolDecoder for BwsDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;

        let device_type = buf.read_unsigned_byte()?;
        let id = buf.read_bytes(4)?;
        let message_type = buf.read_unsigned_byte()?;
        let index = buf.read_unsigned_byte()?;

        let session = ctx.device_session(&[&data::print_hex(&id)])?;
        let status = if session.is_some() { MSG_ACK } else { MSG_NACK };
        ctx.write(encode_message(device_type, &id, status, index, &[]));
        let Some(session) = session else { return Ok(None) };

        let mut position = ctx.new_position(&session);

        position.set(Position::KEY_EVENT, message_type);
        position.add_alarm(decode_alarm(message_type));

        position.set_time(Date::from_seconds(buf.read_unsigned_int()?));
        position.set_latitude(buf.read_int()? as f64 / 360000.0)?;
        position.set_longitude(buf.read_int()? as f64 / 360000.0)?;

        let flags = buf.read_unsigned_byte()?;
        position.set_valid(bits::check(flags, 7));
        position.set(Position::KEY_SATELLITES, bits::to(flags, 7));

        position.set_speed(units::knots_from_kph(buf.read_unsigned_byte()? as f64));
        position.set_course(buf.read_unsigned_short()? as f64 / 10.0);

        position.set(Position::KEY_POWER, buf.read_unsigned_short()? as f64 / 10.0);
        position.set(Position::KEY_BATTERY, buf.read_unsigned_byte()? as f64 / 10.0);
        position.set(format!("{}1", Position::PREFIX_IO), buf.read_unsigned_short()?);
        position.set(Position::KEY_ODOMETER, buf.read_unsigned_medium()? * 100);
        position.set(Position::KEY_HOURS, buf.read_unsigned_medium()? as i64 * 60000);
        position.set(Position::KEY_DEVICE_TEMP, buf.read_unsigned_byte()?);
        position.set(Position::KEY_RSSI, buf.read_unsigned_byte()?);

        buf.read_unsigned_byte()?; // checksum

        Ok(Some(vec![position]))
    }
}

struct BwsEncoder;

impl ProtocolEncoder for BwsEncoder {
    fn encode(&mut self, ctx: &mut Context, command: &mut Command) -> Result<Option<Message>> {
        let value = match command.kind.as_str() {
            Command::TYPE_ENGINE_STOP => 0,
            Command::TYPE_ENGINE_RESUME => 1,
            _ => return Ok(None),
        };
        let unique_id = ctx.unique_id(command.device_id)?;
        let id = data::parse_hex(java::substring(&unique_id, 0, 8)?)?;
        Ok(Some(encode_message(0x00, &id, MSG_ACTION, 0, &[value]).into()))
    }
}

fleet_core::protocol_test!("bws", |pipeline, class, _args| match class {
    "BwsProtocolDecoder" => {
        pipeline.decoder(BwsDecoder);
    }
    "BwsProtocolEncoder" => {
        pipeline.encoder(BwsEncoder);
    }
    other => panic!("{other}"),
});
