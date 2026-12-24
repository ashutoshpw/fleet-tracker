// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2013 - 2022 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use std::f64::consts::PI;

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("cellocator")
        .data_commands(&[Command::TYPE_OUTPUT_CONTROL])
        .tcp(|pipeline, _config| {
            pipeline.frame(CellocatorFrameDecoder).encoder(CellocatorEncoder).decoder(CellocatorDecoder);
        })
        .udp(|pipeline, _config| {
            pipeline.encoder(CellocatorEncoder).decoder(CellocatorDecoder);
        })
}

const MSG_CLIENT_STATUS: i32 = 0;
const MSG_CLIENT_PROGRAMMING: i32 = 3;
const MSG_CLIENT_SERIAL_LOG: i32 = 7;
const MSG_CLIENT_SERIAL: i32 = 8;
const MSG_CLIENT_MODULAR: i32 = 9;
const MSG_CLIENT_MODULAR_EXT: i32 = 11;

const MSG_SERVER_ACKNOWLEDGE: i32 = 4;

const MESSAGE_MINIMUM_LENGTH: i32 = 15;

struct CellocatorFrameDecoder;

impl FrameDecoder for CellocatorFrameDecoder {
    fn decode(&mut self, _ctx: &mut Context, buf: &mut ByteBuf) -> Result<Option<ByteBuf>> {
        if buf.readable_bytes() < MESSAGE_MINIMUM_LENGTH {
            return Ok(None);
        }

        // Traccar reads the type at a fixed index, not relative to the reader index.
        let length = match buf.get_unsigned_byte(4)? {
            MSG_CLIENT_STATUS => 70,
            MSG_CLIENT_PROGRAMMING => 31,
            MSG_CLIENT_SERIAL_LOG => 70,
            MSG_CLIENT_SERIAL if buf.readable_bytes() >= 19 => {
                19 + buf.get_unsigned_short_le(buf.reader_index() + 16)?
            }
            MSG_CLIENT_MODULAR => 15 + buf.get_unsigned_byte(buf.reader_index() + 13)?,
            MSG_CLIENT_MODULAR_EXT => 16 + buf.get_unsigned_short_le(buf.reader_index() + 13)?,
            _ => 0,
        };

        if length > 0 && buf.readable_bytes() >= length {
            return buf.read_slice(length).map(Some);
        }

        Ok(None)
    }
}

fn encode_content(kind: i32, unique_id: i32, packet_number: i32, content: &ByteBuf) -> Result<ByteBuf> {
    let mut buf = ByteBuf::new();
    buf.write_string("MCGP")
        .write_byte(kind)
        .write_int_le(unique_id)
        .write_byte(packet_number)
        .write_int_le(0) // authentication code
        .write_buf(content);
    let checksum = checksum::sum(buf.bytes(4, buf.writer_index() - 4)?);
    buf.write_byte(checksum);
    Ok(buf)
}

fn send_response(ctx: &mut Context, device_id: i64, packet_number: i32) -> Result<()> {
    let mut content = ByteBuf::new();
    content.write_byte(0).write_byte(packet_number).write_zero(11);
    ctx.write(encode_content(MSG_SERVER_ACKNOWLEDGE, device_id as i32, 0, &content)?);
    Ok(())
}

fn send_module_response(ctx: &mut Context, device_id: i64, packet_number: i32) -> Result<()> {
    let mut content = ByteBuf::new();
    content
        .write_byte(0x80)
        .write_short_le(10) // modules length
        .write_int_le(0) // reserved
        .write_byte(9) // ack module type
        .write_short_le(3) // module length
        .write_byte(0) // ack
        .write_short_le(0); // reserved
    ctx.write(encode_content(MSG_CLIENT_MODULAR_EXT, device_id as i32, packet_number, &content)?);
    Ok(())
}

fn decode_alarm(reason: i32) -> Option<&'static str> {
    match reason {
        70 => Some(Position::ALARM_SOS),
        80 => Some(Position::ALARM_POWER_CUT),
        81 => Some(Position::ALARM_LOW_POWER),
        _ => None,
    }
}

/// Hundred-millionths of a radian to degrees.
fn degrees(value: i32) -> f64 {
    value as f64 / PI * 180.0 / 100000000.0
}

struct CellocatorDecoder;

impl ProtocolDecoder for CellocatorDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;

        let alternative = buf.get_byte(buf.reader_index() + 3)? != b'P' as i32;

        buf.skip_bytes(4)?; // system code
        let kind = buf.read_unsigned_byte()?;

        let unique_id = buf.read_unsigned_int_le()?;
        let Some(session) = ctx.device_session(&[&unique_id.to_string()])? else { return Ok(None) };

        if kind != MSG_CLIENT_SERIAL {
            buf.read_unsigned_short_le()?; // communication control
        }
        let packet_number = buf.read_byte()?;

        if kind == MSG_CLIENT_MODULAR_EXT {
            send_module_response(ctx, unique_id, packet_number)?;
        } else {
            send_response(ctx, unique_id, packet_number)?;
        }

        let mut position = ctx.new_position(&session);
        match kind {
            MSG_CLIENT_STATUS => decode_status(&mut position, &mut buf, alternative)?,
            MSG_CLIENT_MODULAR_EXT => decode_modular(&mut position, &mut buf)?,
            _ => return Ok(None),
        }
        Ok(Some(vec![position]))
    }
}

fn decode_status(position: &mut Position, buf: &mut ByteBuf, alternative: bool) -> Result<()> {
    position.set(Position::KEY_VERSION_HW, buf.read_unsigned_byte()?);
    position.set(Position::KEY_VERSION_FW, buf.read_unsigned_byte()?);
    buf.read_unsigned_byte()?; // protocol version

    position.set(Position::KEY_STATUS, buf.read_unsigned_byte()? & 0x0f);

    buf.read_unsigned_byte()?; // operator / configuration flags
    buf.read_unsigned_byte()?; // reason data
    let event = buf.read_unsigned_byte()?;
    position.add_alarm(decode_alarm(event));
    position.set(Position::KEY_EVENT, event);

    position.set("mode", buf.read_unsigned_byte()?);

    let input = buf.read_unsigned_int()?;
    position.set(Position::KEY_IGNITION, bits::check(input, 3 * 8 + 5));
    position.set(Position::KEY_DOOR, bits::check(input, 3 * 8));
    position.set(Position::KEY_CHARGE, bits::check(input, 7));
    position.set(Position::KEY_INPUT, input);

    if alternative {
        buf.read_unsigned_byte()?; // input
        for i in 1..=2 {
            position.set(format!("{}{i}", Position::PREFIX_ADC), buf.read_unsigned_short_le()?);
        }
    } else {
        buf.read_unsigned_byte()?; // operator
        for i in 1..=4 {
            position.set(format!("{}{i}", Position::PREFIX_ADC), buf.read_unsigned_byte()?);
        }
    }

    position.set(Position::KEY_ODOMETER, buf.read_unsigned_medium_le()?);
    position.set(Position::KEY_DRIVER_UNIQUE_ID, buf.read_hex(6)?);

    buf.read_unsigned_short_le()?; // fix time
    buf.read_unsigned_byte()?; // location status
    buf.read_unsigned_byte()?; // mode 1
    buf.read_unsigned_byte()?; // mode 2

    position.set(Position::KEY_SATELLITES, buf.read_unsigned_byte()?);

    position.set_valid(true);

    if alternative {
        position.set_longitude(buf.read_int_le()? as f64 / 10000000.0)?;
        position.set_latitude(buf.read_int_le()? as f64 / 10000000.0)?;
    } else {
        position.set_longitude(degrees(buf.read_int_le()?))?;
        position.set_latitude(degrees(buf.read_int_le()?))?;
    }

    position.set_altitude(buf.read_int_le()? as f64 / 100.0);

    if alternative {
        position.set_speed(units::knots_from_kph(buf.read_unsigned_int_le()? as f64));
        position.set_course(buf.read_unsigned_short_le()? as f64 / 1000.0);
    } else {
        position.set_speed(units::knots_from_mps(buf.read_unsigned_int_le()? as f64 / 100.0));
        position.set_course(buf.read_unsigned_short_le()? as f64 / PI * 180.0 / 1000.0);
    }

    let builder = DateBuilder::new()
        .set_time_reverse(buf.read_unsigned_byte()?, buf.read_unsigned_byte()?, buf.read_unsigned_byte()?)
        .set_date_reverse(buf.read_unsigned_byte()?, buf.read_unsigned_byte()?, buf.read_unsigned_short_le()?);
    position.set_time(builder.get_date());

    Ok(())
}

fn decode_modular(position: &mut Position, buf: &mut ByteBuf) -> Result<()> {
    buf.read_unsigned_byte()?; // packet control
    buf.read_unsigned_short_le()?; // length
    buf.read_unsigned_short_le()?; // reserved
    buf.read_unsigned_short_le()?; // reserved

    while buf.readable_bytes() > 3 {
        let module_type = buf.read_unsigned_byte()?;
        let end_index = buf.read_unsigned_short_le()? + buf.reader_index();

        match module_type {
            2 => {
                buf.read_unsigned_short_le()?; // operator id
                buf.read_unsigned_int_le()?; // pl signature
                let count = buf.read_unsigned_byte()?;
                for _ in 0..count {
                    let id = buf.read_unsigned_short_le()?;
                    buf.read_unsigned_byte()?; // variable length
                    position.set(format!("{}{id}", Position::PREFIX_IO), buf.read_unsigned_int_le()?);
                }
            }
            6 => {
                buf.read_unsigned_byte()?; // hdop
                buf.read_unsigned_byte()?; // mode 1
                buf.read_unsigned_byte()?; // mode 2
                buf.read_unsigned_byte()?; // satellites
                position.set_longitude(degrees(buf.read_int_le()?))?;
                position.set_latitude(degrees(buf.read_int_le()?))?;
                position.set_altitude(buf.read_int_le()? as f64 / 100.0);
                position.set_speed(units::knots_from_mps(buf.read_unsigned_byte()? as f64 / 100.0));
                position.set_course(buf.read_unsigned_short_le()? as f64 / PI * 180.0 / 1000.0);
            }
            7 => {
                buf.read_unsigned_byte()?; // valid
                let builder = DateBuilder::new()
                    .set_time_reverse(buf.read_unsigned_byte()?, buf.read_unsigned_byte()?, buf.read_unsigned_byte()?)
                    .set_date_reverse(buf.read_unsigned_byte()?, buf.read_unsigned_byte()?, buf.read_unsigned_byte()?);
                position.set_time(builder.get_date());
            }
            _ => {}
        }

        buf.set_reader_index(end_index)?;
    }

    Ok(())
}

struct CellocatorEncoder;

fn encode_command(ctx: &Context, device_id: i64, command: i32, data1: i32, data2: i32) -> Result<ByteBuf> {
    let mut content = ByteBuf::new();
    content
        .write_byte(command)
        .write_byte(command)
        .write_byte(data1)
        .write_byte(data1)
        .write_byte(data2)
        .write_byte(data2)
        .write_int_le(0); // command specific data
    encode_content(0, java::parse_int(&ctx.unique_id(device_id)?)?, 0, &content)
}

impl ProtocolEncoder for CellocatorEncoder {
    fn encode(&mut self, ctx: &mut Context, command: &mut Command) -> Result<Option<Message>> {
        if command.kind != Command::TYPE_OUTPUT_CONTROL {
            return Ok(None);
        }
        let output = java::parse_int(&command.text(Command::KEY_DATA))?;
        let data = (output << 4).wrapping_add(command.get_i32(Command::KEY_INDEX)?);
        Ok(Some(encode_command(ctx, command.device_id, 0x03, data, 0)?.into()))
    }
}

fleet_core::protocol_test!("cellocator", |pipeline, class, _args| match class {
    "CellocatorFrameDecoder" => {
        pipeline.frame(CellocatorFrameDecoder);
    }
    "CellocatorProtocolDecoder" => {
        pipeline.decoder(CellocatorDecoder);
    }
    other => panic!("{other}"),
});
