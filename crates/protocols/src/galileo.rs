// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2013 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use std::collections::HashSet;

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("galileo").data_commands(&[Command::TYPE_CUSTOM, Command::TYPE_OUTPUT_CONTROL]).tcp(
        |pipeline, _config| {
            pipeline.frame(GalileoFrameDecoder).encoder(GalileoEncoder).decoder(GalileoDecoder::default());
        },
    )
}

const MESSAGE_MINIMUM_LENGTH: i32 = 6;
const IRIDIUM_HEADER: i32 = 0x01001c;

pub(crate) struct GalileoFrameDecoder;

impl FrameDecoder for GalileoFrameDecoder {
    fn decode(&mut self, _ctx: &mut Context, buf: &mut ByteBuf) -> Result<Option<ByteBuf>> {
        if buf.readable_bytes() < MESSAGE_MINIMUM_LENGTH {
            return Ok(None);
        }
        let start = buf.reader_index();
        let length = if buf.get_byte(start)? == 0x01 && buf.get_unsigned_medium(start + 3)? == IRIDIUM_HEADER {
            3 + buf.get_unsigned_short(start + 1)?
        } else {
            5 + (buf.get_unsigned_short_le(start + 1)? & 0x7fff)
        };
        if buf.readable_bytes() >= length { buf.read_slice(length).map(Some) } else { Ok(None) }
    }

    fn max_frame_length(&self) -> i32 {
        MAX_FRAME_LENGTH_LARGE
    }
}

#[derive(Default)]
struct GalileoDecoder {
    compressed: bool,
}

impl ProtocolDecoder for GalileoDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;
        match buf.read_unsigned_byte()? {
            0x01 if buf.get_unsigned_medium(buf.reader_index() + 2)? == IRIDIUM_HEADER => {
                self.decode_iridium_position(ctx, &mut buf)
            }
            0x01 => decode_positions(ctx, &mut buf),
            0x07 => decode_photo(ctx, &mut buf),
            0x08 => decode_compressed_positions(ctx, &mut buf),
            _ => Ok(None),
        }
    }

    fn configure(&mut self, setting: &str, value: &Value) -> Result<()> {
        match setting {
            "setCompressed" => self.compressed = value.as_bool().unwrap_or_default(),
            _ => bail!("no setting {setting}"),
        }
        Ok(())
    }
}

impl GalileoDecoder {
    fn is_compressed(&self, ctx: &Context, device_id: i64) -> bool {
        ctx.lookup(&keys::PROTOCOL_EXTENDED.with_prefix(ctx.protocol()), device_id)
            .and_then(|value| value.as_bool())
            .unwrap_or(self.compressed)
    }

    fn decode_iridium_position(&self, ctx: &mut Context, buf: &mut ByteBuf) -> Decoded {
        buf.read_unsigned_short()?; // length

        buf.skip_bytes(3)?; // identification header
        buf.read_unsigned_int()?; // index

        let Some(session) = ctx.device_session(&[&buf.read_string(15)?])? else { return Ok(None) };
        let mut position = ctx.new_position(&session);

        buf.read_unsigned_byte()?; // session status
        buf.skip_bytes(4)?; // reserved
        position.set_time(Date::from_seconds(buf.read_unsigned_int()?));

        buf.skip_bytes(3)?; // coordinates header
        let flags = buf.read_unsigned_byte()?;
        let latitude = buf.read_unsigned_byte()? as f64 + buf.read_unsigned_short()? as f64 / 60000.0;
        let longitude = buf.read_unsigned_byte()? as f64 + buf.read_unsigned_short()? as f64 / 60000.0;
        position.set_latitude(if bits::check(flags, 1) { -latitude } else { latitude })?;
        position.set_longitude(if bits::check(flags, 0) { -longitude } else { longitude })?;
        buf.read_unsigned_int()?; // accuracy

        buf.read_unsigned_byte()?; // data tag header
        let length = buf.read_unsigned_short()?;
        let mut data = buf.read_slice(length)?;
        if self.is_compressed(ctx, session.device_id) {
            decode_compressed_record(&mut position, &mut data)?;
        } else {
            while data.is_readable() {
                match data.read_unsigned_byte()? {
                    0x30 => read_location(&mut position, &mut data)?,
                    tag => decode_tag(&mut position, &mut data, tag)?,
                }
            }
        }

        Ok(Some(vec![position]))
    }
}

pub(crate) fn send_response(ctx: &mut Context, header: i32, checksum: i32) {
    let mut reply = ByteBuf::new();
    reply.write_byte(header).write_short_le(checksum);
    ctx.write(reply);
}

pub(crate) fn read_location(position: &mut Position, buf: &mut ByteBuf) -> Result<()> {
    position.set_valid((buf.read_unsigned_byte()? & 0xf0) == 0x00);
    position.set_latitude(buf.read_int_le()? as f64 / 1000000.0)?;
    position.set_longitude(buf.read_int_le()? as f64 / 1000000.0)
}

fn tag_length(tag: i32) -> Result<i32> {
    Ok(match tag {
        0x01 | 0x02 | 0x35 | 0x43 | 0x88..=0x8c | 0xa0..=0xaf | 0xc4..=0xd2 | 0xd5 => 1,
        0x04 | 0x10 | 0x34 | 0x40..=0x42 | 0x45 | 0x46 | 0x54..=0x59 | 0x60..=0x62 | 0x70..=0x77 => 2,
        0xb0..=0xb9 | 0xd6..=0xda => 2,
        0x5d | 0x63..=0x6f | 0x80..=0x87 | 0xfa => 3,
        0x20 | 0x33 | 0x44 | 0x47 | 0x5a | 0x90 | 0xc0 | 0xc2 | 0xc3 | 0xd3 | 0xd4 | 0xdb..=0xdf => 4,
        0xe2 | 0xe9 | 0xf0..=0xf9 => 4,
        0x5b => 7, // variable length
        0x5c => 68,
        0xfd => 8,
        _ => bail!("Unknown tag: 0x{tag:02x}"),
    })
}

fn decode_tag(position: &mut Position, buf: &mut ByteBuf, tag: i32) -> Result<()> {
    match tag {
        0x50..=0x57 => {
            position.set(format!("{}{}", Position::PREFIX_ADC, tag - 0x50), buf.read_unsigned_short_le()?);
        }
        0x60..=0x62 => position.set(format!("fuel{}", tag - 0x60), buf.read_unsigned_short_le()?),
        0xa0..=0xaf => position.set(format!("can8BitR{}", tag - 0xa0 + 15), buf.read_unsigned_byte()?),
        0xb0..=0xb9 => position.set(format!("can16BitR{}", tag - 0xb0 + 5), buf.read_unsigned_short_le()?),
        0xc4..=0xd2 => position.set(format!("can8BitR{}", tag - 0xc4), buf.read_unsigned_byte()?),
        0xd6..=0xda => position.set(format!("can16BitR{}", tag - 0xd6), buf.read_unsigned_short_le()?),
        0xdb..=0xdf => position.set(format!("can32BitR{}", tag - 0xdb), buf.read_unsigned_int_le()?),
        0xe2..=0xe9 => position.set(format!("userData{}", tag - 0xe2), buf.read_unsigned_int_le()?),
        0xf0..=0xf9 => position.set(format!("can32BitR{}", tag - 0xf0 + 5), buf.read_unsigned_int_le()?),
        _ => return decode_tag_other(position, buf, tag),
    }
    Ok(())
}

fn decode_tag_other(position: &mut Position, buf: &mut ByteBuf, tag: i32) -> Result<()> {
    match tag {
        0x01 => position.set(Position::KEY_VERSION_HW, buf.read_unsigned_byte()?),
        0x02 => position.set(Position::KEY_VERSION_FW, buf.read_unsigned_byte()?),
        0x04 => position.set("deviceId", buf.read_unsigned_short_le()?),
        0x10 => position.set(Position::KEY_INDEX, buf.read_unsigned_short_le()?),
        0x20 => position.set_time(Date::from_seconds(buf.read_unsigned_int_le()?)),
        0x33 => {
            position.set_speed(units::knots_from_kph(buf.read_unsigned_short_le()? as f64 / 10.0));
            position.set_course(buf.read_unsigned_short_le()? as f64 / 10.0);
        }
        0x34 => position.set_altitude(buf.read_short_le()? as f64),
        0x35 => position.set(Position::KEY_HDOP, buf.read_unsigned_byte()? as f64 / 10.0),
        0x40 => position.set(Position::KEY_STATUS, buf.read_unsigned_short_le()?),
        0x41 => position.set(Position::KEY_POWER, buf.read_unsigned_short_le()? as f64 / 1000.0),
        0x42 => position.set(Position::KEY_BATTERY, buf.read_unsigned_short_le()? as f64 / 1000.0),
        0x43 => position.set(Position::KEY_DEVICE_TEMP, buf.read_byte()?),
        0x44 => position.set(Position::KEY_ACCELERATION, buf.read_unsigned_int_le()?),
        0x45 => position.set(Position::KEY_OUTPUT, buf.read_unsigned_short_le()?),
        0x46 => position.set(Position::KEY_INPUT, buf.read_unsigned_short_le()?),
        0x48 => position.set("statusExtended", buf.read_unsigned_short_le()?),
        0x58 => position.set("rs2320", buf.read_unsigned_short_le()?),
        0x59 => position.set("rs2321", buf.read_unsigned_short_le()?),
        0x90 => position.set(Position::KEY_DRIVER_UNIQUE_ID, buf.read_unsigned_int_le()?.to_string()),
        0xc0 => position.set("fuelTotal", buf.read_unsigned_int_le()? as f64 * 0.5),
        0xc1 => {
            position.set(Position::KEY_FUEL, buf.read_unsigned_byte()? as f64 * 0.4);
            position.set(format!("{}1", Position::PREFIX_TEMP), buf.read_unsigned_byte()? - 40);
            position.set(Position::KEY_RPM, buf.read_unsigned_short_le()? as f64 * 0.125);
        }
        0xc2 => position.set("canB0", buf.read_unsigned_int_le()?),
        0xc3 => position.set("canB1", buf.read_unsigned_int_le()?),
        0xd4 => position.set(Position::KEY_ODOMETER, buf.read_unsigned_int_le()?),
        0xe0 => position.set(Position::KEY_INDEX, buf.read_unsigned_int_le()?),
        0xe1 => {
            let length = buf.read_unsigned_byte()?;
            position.set(Position::KEY_RESULT, buf.read_string(length)?);
        }
        0xea => {
            let length = buf.read_unsigned_byte()?;
            position.set("userDataArray", buf.read_hex(length)?);
        }
        0xfe => {
            let length = buf.read_unsigned_short_le()?;
            buf.skip_bytes(length)?;
        }
        _ => buf.skip_bytes(tag_length(tag)?)?,
    }
    Ok(())
}

fn decode_minimal_data_set(position: &mut Position, buf: &mut ByteBuf) -> Result<()> {
    let mut bits = BitBuffer::new(buf.read_slice(10)?);
    bits.read_unsigned(1)?;

    // seconds since the start of the current year
    let year_start = DateBuilder::new().set_current_date().set_month(1).set_day(1);
    position.set_time(year_start.add_seconds(bits.read_unsigned(25)? as i64).get_date());

    position.set_valid(bits.read_unsigned(1)? == 0);
    position.set_longitude((360 * bits.read_unsigned(22)?) as f64 / 4194304.0 - 180.0)?;
    position.set_latitude((180 * bits.read_unsigned(21)?) as f64 / 2097152.0 - 90.0)?;
    if bits.read_unsigned(1)? > 0 {
        position.add_alarm(Position::ALARM_GENERAL);
    }
    Ok(())
}

/// A minimal data set, followed by a list of tags and then their values.
fn decode_compressed_record(position: &mut Position, buf: &mut ByteBuf) -> Result<()> {
    decode_minimal_data_set(position, buf)?;
    let count = buf.read_unsigned_byte()?;
    for tag in buf.read_bytes(count)? {
        decode_tag(position, buf, tag as i32)?;
    }
    Ok(())
}

fn decode_positions(ctx: &mut Context, buf: &mut ByteBuf) -> Decoded {
    let end_index = (buf.read_unsigned_short_le()? & 0x7fff) + buf.reader_index();

    let mut positions = Vec::new();
    let mut tags = HashSet::new();
    let mut has_location = false;

    let mut session = None;
    let mut position = Position::new(ctx.protocol());

    while buf.reader_index() < end_index {
        let tag = buf.read_unsigned_byte()?;
        if tags.contains(&tag) {
            // a repeated tag starts a new position
            let finished = std::mem::replace(&mut position, Position::new(ctx.protocol()));
            if has_location && finished.fix_time.is_some() {
                positions.push(finished);
            }
            tags.clear();
            has_location = false;
        }
        tags.insert(tag);

        match tag {
            0x03 => session = ctx.device_session(&[&buf.read_string(15)?])?,
            0x30 => {
                has_location = true;
                read_location(&mut position, buf)?;
            }
            _ => decode_tag(&mut position, buf, tag)?,
        }
    }

    if session.is_none() {
        session = ctx.existing_session()?;
    }
    let Some(session) = session else { return Ok(None) };

    if has_location && position.fix_time.is_some() {
        positions.push(position);
    } else if position.has_attribute(Position::KEY_RESULT) {
        position.set_device_id(session.device_id);
        ctx.last_location(&mut position, None);
        positions.push(position);
    }

    send_response(ctx, 0x02, buf.read_unsigned_short_le()?);

    for position in &mut positions {
        position.set_device_id(session.device_id);
    }

    Ok((!positions.is_empty()).then_some(positions))
}

fn decode_photo(ctx: &mut Context, buf: &mut ByteBuf) -> Decoded {
    let length = buf.read_unsigned_short_le()?;

    if ctx.media_buffer().is_none() {
        ctx.new_media_buffer();
    }

    buf.read_unsigned_byte()?; // part number

    let mut positions = None;
    if length > 1 {
        ctx.append_media(&buf.read_bytes(length - 1)?)?;
    } else {
        let session = ctx.existing_session()?.context("photo from an unknown device")?;
        let mut position = ctx.new_position(&session);
        ctx.last_location(&mut position, None);
        position.set(Position::KEY_IMAGE, ctx.write_media_buffer(&session.unique_id, "jpg")?);
        positions = Some(vec![position]);
    }

    send_response(ctx, 0x07, buf.read_unsigned_short_le()?);

    Ok(positions)
}

fn decode_compressed_positions(ctx: &mut Context, buf: &mut ByteBuf) -> Decoded {
    buf.read_unsigned_short_le()?; // length

    let Some(session) = ctx.existing_session()? else { return Ok(None) };

    let mut positions = Vec::new();
    while buf.readable_bytes() > 2 {
        let mut position = ctx.new_position(&session);
        decode_compressed_record(&mut position, buf)?;
        positions.push(position);
    }

    send_response(ctx, 0x02, buf.read_unsigned_short_le()?);

    Ok((!positions.is_empty()).then_some(positions))
}

struct GalileoEncoder;

fn encode_text(unique_id: &str, text: &str) -> ByteBuf {
    let mut buf = ByteBuf::new();
    buf.write_byte(0x01)
        .write_short_le(java::len(unique_id) + java::len(text) + 11)
        .write_byte(0x03) // imei tag
        .write_string(unique_id)
        .write_byte(0x04) // device id tag
        .write_short_le(0) // not needed if imei provided
        .write_byte(0xE0) // index tag
        .write_int_le(0) // index
        .write_byte(0xE1) // command text tag
        .write_byte(java::len(text))
        .write_string(text);
    let checksum = checksum::crc16(checksum::CRC16_MODBUS, buf.as_slice());
    buf.write_short_le(checksum);
    buf
}

impl ProtocolEncoder for GalileoEncoder {
    fn encode(&mut self, ctx: &mut Context, command: &mut Command) -> Result<Option<Message>> {
        let text = match command.kind.as_str() {
            Command::TYPE_CUSTOM => command.get_string(Command::KEY_DATA).context("command has no data")?,
            Command::TYPE_OUTPUT_CONTROL => {
                let data = command.get_string_or(Command::KEY_DATA, "null");
                format!("Out {},{data}", command.get_i32(Command::KEY_INDEX)?)
            }
            _ => return Ok(None),
        };
        Ok(Some(encode_text(&ctx.unique_id(command.device_id)?, &text).into()))
    }
}

fleet_core::protocol_test!("galileo", |pipeline, class, _args| match class {
    "GalileoFrameDecoder" => {
        pipeline.frame(GalileoFrameDecoder);
    }
    "GalileoProtocolDecoder" => {
        pipeline.decoder(GalileoDecoder::default());
    }
    "GalileoProtocolEncoder" => {
        pipeline.encoder(GalileoEncoder);
    }
    other => panic!("{other}"),
});
