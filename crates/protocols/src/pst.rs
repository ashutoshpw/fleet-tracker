// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2019 - 2020 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("pst")
        .data_commands(&[Command::TYPE_ENGINE_STOP, Command::TYPE_ENGINE_RESUME])
        .udp(|pipeline, _config| {
            pipeline.encoder(PstEncoder).decoder(PstDecoder);
        })
        .tcp(|pipeline, _config| {
            pipeline.frame_encoder(PstFrameEncoder).frame(PstFrameDecoder).encoder(PstEncoder).decoder(PstDecoder);
        })
}

const MSG_ACK: i32 = 0x00;
const MSG_STATUS: i32 = 0x05;
const MSG_COMMAND: i32 = 0x06;

struct PstFrameDecoder;

impl FrameDecoder for PstFrameDecoder {
    fn decode(&mut self, _ctx: &mut Context, buf: &mut ByteBuf) -> Result<Option<ByteBuf>> {
        while buf.is_readable() && buf.get_byte(buf.reader_index())? == 0x28 {
            buf.skip_bytes(1)?;
        }

        let end = buf.index_of(buf.reader_index(), buf.writer_index(), 0x29);
        if end <= 0 {
            return Ok(None);
        }

        let mut result = ByteBuf::new();
        while buf.reader_index() < end {
            let mut b = buf.read_unsigned_byte()?;
            if b == 0x27 {
                b = buf.read_unsigned_byte()? ^ 0x40;
            }
            result.write_byte(b);
        }
        buf.skip_bytes(1)?;
        Ok(Some(result))
    }
}

struct PstFrameEncoder;

impl FrameEncoder for PstFrameEncoder {
    fn encode(&mut self, _ctx: &mut Context, message: ByteBuf) -> Result<ByteBuf> {
        let mut out = ByteBuf::new();
        out.write_byte(b'(' as i32);
        for &b in message.as_slice() {
            if matches!(b, 0x27..=0x29) {
                out.write_byte(0x27).write_byte((b ^ 0x40) as i32);
            } else {
                out.write_byte(b as i32);
            }
        }
        out.write_byte(b')' as i32);
        Ok(out)
    }
}

fn read_date(buf: &mut ByteBuf) -> Result<Date> {
    let value = buf.read_unsigned_int()?;
    let field = |from, to| bits::between_long(value, from, to) as i32;
    Ok(DateBuilder::new()
        .set_date(field(26, 32), field(22, 26), field(17, 22))
        .set_time(field(12, 17), field(6, 12), field(0, 6))
        .get_date())
}

fn read_coordinate(buf: &mut ByteBuf) -> Result<f64> {
    let value = buf.read_unsigned_int()?;
    let sign = if bits::check(value, 31) { -1.0 } else { 1.0 };
    let value = bits::to_long(value, 31);
    Ok(sign * (bits::from_long(value, 16) as f64 + bits::to_long(value, 16) as f64 / 10000.0) / 60.0)
}

struct PstDecoder;

impl ProtocolDecoder for PstDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;

        let id = buf.read_unsigned_int()?;
        let Some(session) = ctx.device_session(&[&id.to_string()])? else { return Ok(None) };

        let version = buf.read_unsigned_byte()?;
        let index = buf.read_unsigned_int()?;

        let kind = buf.read_unsigned_byte()?;

        let mut response = ByteBuf::new();
        response.write_int(id as i32).write_byte(version).write_int(index as i32).write_byte(MSG_ACK).write_byte(kind);
        response.write_short(checksum::crc16(checksum::CRC16_XMODEM, response.as_slice()));
        ctx.write(response);

        if kind != MSG_STATUS {
            return Ok(None);
        }

        let mut position = ctx.new_position(&session);

        position.set_device_time(read_date(&mut buf)?);

        let status = buf.read_unsigned_byte()?;
        position.set(Position::KEY_BLOCKED, bits::check(status, 4));
        position.set(Position::KEY_IGNITION, bits::check(status, 7));
        position.set(Position::KEY_STATUS, status);

        let count = buf.read_unsigned_byte()?;
        for _ in 0..count {
            let tag = buf.read_unsigned_byte()?;
            let length = buf.read_unsigned_byte()?;

            match tag {
                0x09 => {
                    buf.read_unsigned_byte()?; // sensor count
                    buf.read_unsigned_byte()?; // sensor logic
                    buf.read_unsigned_byte()?; // sensor status
                }
                0x0D => {
                    let battery = buf.read_unsigned_byte()?;
                    if battery <= 20 {
                        position.set(Position::KEY_BATTERY_LEVEL, battery * 5);
                    }
                }
                0x10 => {
                    position.set_valid(true);
                    position.set_fix_time(read_date(&mut buf)?);
                    position.set_latitude(read_coordinate(&mut buf)?)?;
                    position.set_longitude(read_coordinate(&mut buf)?)?;
                    position.set_speed(buf.read_unsigned_byte()? as f64);
                    position.set_course((buf.read_unsigned_byte()? * 2) as f64);
                    position.set_altitude(buf.read_short()? as f64);
                    buf.read_unsigned_int()?; // gps condition
                }
                _ => buf.skip_bytes(length)?,
            }
        }

        Ok(position.fix_time.is_some().then(|| vec![position]))
    }
}

struct PstEncoder;

fn encode_content(unique_id: &str, kind: i32, data1: i32, data2: i32) -> Result<ByteBuf> {
    let mut buf = ByteBuf::new();
    buf.write_int(java::parse_long(unique_id)? as i32)
        .write_byte(0x06) // version
        .write_int(1) // index
        .write_byte(MSG_COMMAND)
        .write_short(kind)
        .write_short(data1)
        .write_short(data2);
    buf.write_short(checksum::crc16(checksum::CRC16_XMODEM, buf.as_slice()));
    Ok(buf)
}

impl ProtocolEncoder for PstEncoder {
    fn encode(&mut self, ctx: &mut Context, command: &mut Command) -> Result<Option<Message>> {
        let kind = match command.kind.as_str() {
            Command::TYPE_ENGINE_STOP => 0x0002,
            Command::TYPE_ENGINE_RESUME => 0x0001,
            _ => return Ok(None),
        };
        Ok(Some(encode_content(&ctx.unique_id(command.device_id)?, kind, 0xffff, 0xffff)?.into()))
    }
}

fleet_core::protocol_test!("pst", |pipeline, class, _args| match class {
    "PstFrameDecoder" => {
        pipeline.frame(PstFrameDecoder);
    }
    "PstFrameEncoder" => {
        pipeline.frame_encoder(PstFrameEncoder);
    }
    "PstProtocolDecoder" => {
        pipeline.decoder(PstDecoder);
    }
    "PstProtocolEncoder" => {
        pipeline.encoder(PstEncoder);
    }
    other => panic!("{other}"),
});
