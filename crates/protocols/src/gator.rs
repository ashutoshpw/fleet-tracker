// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2013 - 2025 Anton Tananaev (anton@traccar.org),
// 2023 Hossain Mohammad Seym (seym45@gmail.com), Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("gator")
        .data_commands(&[
            Command::TYPE_POSITION_SINGLE,
            Command::TYPE_ENGINE_RESUME,
            Command::TYPE_ENGINE_STOP,
            Command::TYPE_SET_SPEED_LIMIT,
            Command::TYPE_SET_ODOMETER,
        ])
        .tcp(|pipeline, _config| {
            pipeline
                .frame(LengthFieldBasedFrameDecoder::new(MAX_FRAME_LENGTH, 3, 2))
                .encoder(GatorEncoder)
                .decoder(GatorDecoder);
        })
        .udp(|pipeline, _config| {
            pipeline.decoder(GatorDecoder);
        })
}

const MSG_HEARTBEAT: i32 = 0x21;
const MSG_POSITION_REQUEST: i32 = 0x30;
const MSG_OVERSPEED_ALARM: i32 = 0x3F;
const MSG_RESET_MILEAGE: i32 = 0x6B;
const MSG_RESTORE_OIL_DUCT: i32 = 0x38;
const MSG_CLOSE_OIL_DUCT: i32 = 0x39;
const MSG_POSITION_DATA: i32 = 0x80;
const MSG_ROLLCALL_RESPONSE: i32 = 0x81;
const MSG_ALARM_DATA: i32 = 0x82;
const MSG_BLIND_AREA: i32 = 0x8E;

fn decode_id(b1: i32, b2: i32, b3: i32, b4: i32) -> String {
    let d1 = 30 + ((b1 >> 7) << 3) + ((b2 >> 7) << 2) + ((b3 >> 7) << 1) + (b4 >> 7);
    format!("{d1:02}{:02}{:02}{:02}{:02}", b1 & 0x7f, b2 & 0x7f, b3 & 0x7f, b4 & 0x7f)
}

/// The IMEI at the start of the data, if its check digit is right. Only the M588 sends one.
fn peek_imei(buf: &ByteBuf) -> Result<Option<String>> {
    if buf.readable_bytes() <= 8 {
        return Ok(None);
    }
    let mut imei = buf.hex_dump_range(buf.reader_index(), 8)?;
    imei.truncate(15);
    if !imei.bytes().all(|b| b.is_ascii_digit()) {
        return Ok(None);
    }
    let number = java::parse_long(java::substring(&imei, 0, 14)?)?;
    let valid = checksum::luhn(number) == java::parse_long(java::substring_from(&imei, 14)?)?;
    Ok(valid.then_some(imei))
}

fn encode_response(kind: i32, checksum: i32) -> ByteBuf {
    let mut response = ByteBuf::new();
    response
        .write_short(0x2424) // header
        .write_byte(MSG_HEARTBEAT)
        .write_short(5) // length
        .write_byte(checksum)
        .write_byte(kind)
        .write_byte(0); // subtype
    let xor = checksum::xor(&response.as_slice()[2..]);
    response.write_byte(xor).write_byte(0x0D);
    response
}

struct GatorDecoder;

impl ProtocolDecoder for GatorDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;

        buf.skip_bytes(2)?; // header
        let kind = buf.read_unsigned_byte()?;
        buf.read_unsigned_short()?; // length

        let imei = peek_imei(&buf)?;
        let model_m588 = imei.is_some();
        let ids = match imei {
            Some(imei) => {
                buf.skip_bytes(8)?;
                vec![imei]
            }
            None => {
                let id = decode_id(
                    buf.read_unsigned_byte()?,
                    buf.read_unsigned_byte()?,
                    buf.read_unsigned_byte()?,
                    buf.read_unsigned_byte()?,
                );
                vec![format!("1{id}"), id]
            }
        };

        let checksum = buf.get_byte(buf.writer_index() - 2)?;
        ctx.write(encode_response(kind, checksum));

        if !matches!(kind, MSG_POSITION_DATA | MSG_ROLLCALL_RESPONSE | MSG_ALARM_DATA | MSG_BLIND_AREA) {
            return Ok(None);
        }

        let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
        let Some(session) = ctx.device_session(&ids)? else { return Ok(None) };
        let mut position = ctx.new_position(&session);

        let date = DateBuilder::new()
            .set_year(bcd::read_integer(&mut buf, 2)?)
            .set_month(bcd::read_integer(&mut buf, 2)?)
            .set_day(bcd::read_integer(&mut buf, 2)?)
            .set_hour(bcd::read_integer(&mut buf, 2)?)
            .set_minute(bcd::read_integer(&mut buf, 2)?)
            .set_second(bcd::read_integer(&mut buf, 2)?);
        position.set_time(date.get_date());

        position.set_latitude(bcd::read_coordinate(&mut buf)?)?;
        position.set_longitude(bcd::read_coordinate(&mut buf)?)?;
        position.set_speed(units::knots_from_kph(bcd::read_integer(&mut buf, 4)? as f64));
        position.set_course(bcd::read_integer(&mut buf, 4)? as f64);

        let flags = buf.read_unsigned_byte()?;
        position.set_valid(flags & 0x80 != 0);
        position.set(Position::KEY_SATELLITES, flags & 0x0f);

        position.set(Position::KEY_STATUS, buf.read_unsigned_byte()?);
        position.set("key", buf.read_unsigned_byte()?);

        for i in 1..=2 {
            let value = buf.read_unsigned_byte()? as f64 + buf.read_unsigned_byte()? as f64 / 100.0;
            position.set(format!("{}{i}", Position::PREFIX_ADC), value);
        }

        position.set(Position::KEY_ODOMETER, buf.read_unsigned_int()?);

        if model_m588 && buf.readable_bytes() >= 5 + 2 {
            buf.read_unsigned_short()?;
            buf.read_unsigned_short()?;
            let alarm = buf.read_unsigned_byte()?;
            add_alarm(&mut position, alarm, 0, Position::ALARM_ACCELERATION);
            add_alarm(&mut position, alarm, 1, Position::ALARM_BRAKING);
            add_alarm(&mut position, alarm, 2, Position::ALARM_CORNERING);
        }

        if kind == MSG_ALARM_DATA {
            let alarm1 = buf.read_unsigned_byte()?;
            add_alarm(&mut position, alarm1, 0, Position::ALARM_BRAKING);
            add_alarm(&mut position, alarm1, 5, Position::ALARM_ACCELERATION);

            let alarm2 = buf.read_unsigned_byte()?;
            add_alarm(&mut position, alarm2, 1, Position::ALARM_OVERSPEED);
            add_alarm(&mut position, alarm2, 4, Position::ALARM_CORNERING);
        }

        Ok(Some(vec![position]))
    }
}

fn add_alarm(position: &mut Position, flags: i32, bit: i32, alarm: &str) {
    if bits::check(flags, bit) {
        position.add_alarm(alarm);
    }
}

struct GatorEncoder;

fn encode_id(unique_id: &str) -> Result<ByteBuf> {
    let number = |from, to| java::parse_int(java::substring(unique_id, from, to)?);
    let first = number(1, 3)? - 30;
    let last = java::parse_int(java::substring_from(unique_id, 9)?)?;

    let mut buf = ByteBuf::new();
    buf.write_byte(number(3, 5)? | (((first >> 3) & 1) << 7))
        .write_byte(number(5, 7)? | (((first >> 2) & 1) << 7))
        .write_byte(number(7, 9)? | (((first >> 1) & 1) << 7))
        .write_byte(last | ((first & 1) << 7));
    Ok(buf)
}

fn encode_content(unique_id: &str, kind: i32, content: &ByteBuf) -> Result<ByteBuf> {
    let mut buf = ByteBuf::new();
    buf.write_byte(0x24)
        .write_byte(0x24)
        .write_byte(kind)
        .write_byte(0x00)
        .write_byte(4 + 1 + content.readable_bytes() + 1) // length
        .write_buf(&encode_id(unique_id)?)
        .write_buf(content);
    let xor = checksum::xor(buf.as_slice());
    buf.write_byte(xor).write_byte(0x0D);
    Ok(buf)
}

impl ProtocolEncoder for GatorEncoder {
    fn encode(&mut self, ctx: &mut Context, command: &mut Command) -> Result<Option<Message>> {
        let mut content = ByteBuf::new();
        // Traccar uses each other's message type for the last two commands.
        let kind = match command.kind.as_str() {
            Command::TYPE_POSITION_SINGLE => MSG_POSITION_REQUEST,
            Command::TYPE_ENGINE_STOP => MSG_CLOSE_OIL_DUCT,
            Command::TYPE_ENGINE_RESUME => MSG_RESTORE_OIL_DUCT,
            Command::TYPE_SET_SPEED_LIMIT => {
                content.write_byte(command.get_i32(Command::KEY_DATA)?);
                MSG_RESET_MILEAGE
            }
            Command::TYPE_SET_ODOMETER => {
                content.write_short(command.get_i32(Command::KEY_DATA)?);
                MSG_OVERSPEED_ALARM
            }
            _ => return Ok(None),
        };
        let unique_id = ctx.unique_id(command.device_id)?;
        Ok(Some(encode_content(&unique_id, kind, &content)?.into()))
    }
}

fleet_core::protocol_test!("gator", |pipeline, class, _args| match class {
    "GatorProtocolDecoder" => {
        pipeline.decoder(GatorDecoder);
    }
    "GatorProtocolEncoder" => {
        pipeline.encoder(GatorEncoder);
    }
    other => panic!("{other}"),
});
