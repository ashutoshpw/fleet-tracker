// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2016 - 2020 Anton Tananaev (anton@traccar.org),
// 2017 - 2018 Andrey Kunitsyn (andrey@traccar.org), Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("granit")
        .data_commands(&[Command::TYPE_IDENTIFICATION, Command::TYPE_REBOOT_DEVICE, Command::TYPE_POSITION_SINGLE])
        .text_encoder(|| GranitSmsEncoder)
        .text_commands(&[Command::TYPE_REBOOT_DEVICE, Command::TYPE_POSITION_PERIODIC])
        .tcp(|pipeline, _config| {
            pipeline.frame(GranitFrameDecoder).encoder(GranitEncoder).decoder(GranitDecoder);
        })
}

const HEADER_LENGTH: i32 = 6;

struct GranitFrameDecoder;

impl FrameDecoder for GranitFrameDecoder {
    fn decode(&mut self, _ctx: &mut Context, buf: &mut ByteBuf) -> Result<Option<ByteBuf>> {
        let (start, limit) = (buf.reader_index(), buf.writer_index());
        let mut end = buf.index_of_bytes(b"\r\n", start, limit);
        if end == -1 {
            return Ok(None);
        }
        let tilde = buf.index_of(start, limit, b'~');
        if tilde != -1 && tilde < end {
            let search_start = tilde + 2 + buf.get_unsigned_short_le(tilde + 1)?;
            if search_start > limit {
                bail!("binary data exceeds the received bytes"); // an exception in Java too
            }
            end = buf.index_of_bytes(b"\r\n", search_start, limit);
            if end == -1 {
                return Ok(None);
            }
        }
        let frame = buf.read_slice(end - start)?;
        buf.skip_bytes(2)?;
        Ok(Some(frame))
    }
}

/// Ends a message with the checksum of everything written so far.
fn append_checksum(buffer: &mut ByteBuf) {
    let checksum = checksum::xor(buffer.as_slice()) & 0xFF;
    buffer.write_string(&format!("*{checksum:02X}\r\n"));
}

fn send_response_current(ctx: &mut Context, device_id: i32, time: i64) {
    let mut response = ByteBuf::from("BB+UGRC~");
    response
        .write_short_le(6) // length
        .write_int_le(time as i32)
        .write_short_le(device_id);
    append_checksum(&mut response);
    ctx.write(response);
}

fn send_response_archive(ctx: &mut Context, device_id: i32, pack_number: i32) {
    let mut response = ByteBuf::from("BB+ARCF~");
    response
        .write_short_le(4) // length
        .write_short_le(pack_number)
        .write_short_le(device_id);
    append_checksum(&mut response);
    ctx.write(response);
}

fn decode_structure(buf: &mut ByteBuf, position: &mut Position) -> Result<()> {
    let flags = buf.read_unsigned_byte()?;
    position.set_valid(bits::check(flags, 7));
    if bits::check(flags, 1) {
        position.add_alarm(Position::ALARM_GENERAL);
    }

    let sat_del = buf.read_unsigned_byte()?;
    position.set(Position::KEY_SATELLITES, bits::from(sat_del, 4));
    position.set(Position::KEY_PDOP, bits::to(sat_del, 4));

    let lon_degrees = buf.read_unsigned_byte()?;
    let lat_degrees = buf.read_unsigned_byte()?;
    let lon_minutes = buf.read_unsigned_short_le()?;
    let lat_minutes = buf.read_unsigned_short_le()?;

    let mut latitude = lat_degrees as f64 + lat_minutes as f64 / 60000.0;
    let mut longitude = lon_degrees as f64 + lon_minutes as f64 / 60000.0;

    if position.valid {
        if !bits::check(flags, 4) {
            latitude = -latitude;
        }
        if !bits::check(flags, 5) {
            longitude = -longitude;
        }
    }

    position.set_longitude(longitude)?;
    position.set_latitude(latitude)?;

    position.set_speed(buf.read_unsigned_byte()? as f64);

    let mut course = buf.read_unsigned_byte()?;
    if bits::check(flags, 6) {
        course |= 0x100;
    }
    position.set_course(course as f64);

    position.set(Position::KEY_DISTANCE, buf.read_short_le()?);

    let analog =
        [buf.read_unsigned_byte()?, buf.read_unsigned_byte()?, buf.read_unsigned_byte()?, buf.read_unsigned_byte()?];
    let analog_high = buf.read_unsigned_byte()?;
    for (i, low) in analog.into_iter().enumerate() {
        let value = analog_high << (8 - 2 * i) & 0x300 | low;
        position.set(format!("{}{}", Position::PREFIX_ADC, i + 1), value);
    }

    position.set_altitude((buf.read_unsigned_byte()? * 10) as f64);

    let output = buf.read_unsigned_byte()?;
    for i in 0..8 {
        position.set(format!("{}{}", Position::PREFIX_IO, i + 1), bits::check(output, i));
    }
    buf.read_unsigned_byte()?; // status message buffer
    Ok(())
}

struct GranitDecoder;

impl ProtocolDecoder for GranitDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;

        let tilde = buf.index_of(buf.reader_index(), buf.writer_index(), b'~');

        if let Some(session) = ctx.existing_session()?
            && tilde == -1
        {
            let mut position = ctx.new_position(&session);
            position.set_time(Date::now());
            ctx.last_location(&mut position, Date::now());
            position.set_valid(false);
            // Netty decodes ASCII one byte per character, so bytes above 127 stay as they are.
            position.set(Position::KEY_RESULT, text::decode_latin1(buf.as_slice()));
            return Ok(Some(vec![position]));
        }

        if buf.readable_bytes() < HEADER_LENGTH {
            return Ok(None);
        }

        match buf.read_string(HEADER_LENGTH)?.as_str() {
            "+RRCB~" => decode_current(ctx, &mut buf),
            "+DDAT~" => decode_archive(ctx, &mut buf),
            _ => Ok(None),
        }
    }
}

fn decode_current(ctx: &mut Context, buf: &mut ByteBuf) -> Decoded {
    buf.skip_bytes(2)?; // binary length 26
    let device_id = buf.read_unsigned_short_le()?;
    let Some(session) = ctx.device_session(&[&device_id.to_string()])? else { return Ok(None) };
    let unix_time = buf.read_unsigned_int_le()?;
    send_response_current(ctx, device_id, unix_time);

    let mut position = ctx.new_position(&session);
    position.set_time(Date::from_seconds(unix_time));
    decode_structure(buf, &mut position)?;
    Ok(Some(vec![position]))
}

fn decode_archive(ctx: &mut Context, buf: &mut ByteBuf) -> Decoded {
    buf.skip_bytes(2)?; // binary length
    let device_id = buf.read_unsigned_short_le()?;
    let Some(session) = ctx.device_session(&[&device_id.to_string()])? else { return Ok(None) };
    let format = buf.read_byte()?;
    if format != 4 {
        return Ok(None);
    }
    let block_count = buf.read_byte()?;
    let pack_number = buf.read_unsigned_short_le()?;
    send_response_archive(ctx, device_id, pack_number);

    let mut positions = Vec::new();
    for _ in 0..block_count {
        let unix_time = buf.read_unsigned_int_le()?;
        let time_increment = buf.get_unsigned_short_le(buf.reader_index() + 120)?;
        for i in 0..6 {
            if buf.get_unsigned_byte(buf.reader_index())? != 0xFE {
                let mut position = ctx.new_position(&session);
                position.set_time(Date::from_seconds(unix_time + (i * time_increment) as i64));
                decode_structure(buf, &mut position)?;
                position.set(Position::KEY_ARCHIVE, true);
                positions.push(position);
            } else {
                buf.skip_bytes(20)?; // skip filled 0xFE structure
            }
        }
        buf.skip_bytes(2)?; // increment
    }
    Ok(Some(positions))
}

struct GranitEncoder;

impl ProtocolEncoder for GranitEncoder {
    fn encode(&mut self, _ctx: &mut Context, command: &mut Command) -> Result<Option<Message>> {
        let content = match command.kind.as_str() {
            Command::TYPE_IDENTIFICATION => "BB+IDNT",
            Command::TYPE_REBOOT_DEVICE => "BB+RESET",
            Command::TYPE_POSITION_SINGLE => "BB+RRCD",
            _ => return Ok(None),
        };
        let mut buffer = ByteBuf::from(content);
        append_checksum(&mut buffer);
        Ok(Some(buffer.into()))
    }
}

struct GranitSmsEncoder;

impl ProtocolEncoder for GranitSmsEncoder {
    fn encode(&mut self, _ctx: &mut Context, command: &mut Command) -> Result<Option<Message>> {
        Ok(match command.kind.as_str() {
            Command::TYPE_REBOOT_DEVICE => Some("BB+RESET".into()),
            Command::TYPE_POSITION_PERIODIC => Some(format!("BB+BBMD={}", command.text(Command::KEY_FREQUENCY)).into()),
            _ => None,
        })
    }
}

fleet_core::protocol_test!("granit", |pipeline, class, _args| match class {
    "GranitFrameDecoder" => {
        pipeline.frame(GranitFrameDecoder);
    }
    "GranitProtocolDecoder" => {
        pipeline.decoder(GranitDecoder);
    }
    other => panic!("{other}"),
});
