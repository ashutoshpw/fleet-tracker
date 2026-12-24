// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2024 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("snapper").tcp(|pipeline, _config| {
        pipeline.frame(SnapperFrameDecoder).decoder(SnapperDecoder);
    })
}

struct SnapperFrameDecoder;

impl FrameDecoder for SnapperFrameDecoder {
    fn decode(&mut self, _ctx: &mut Context, buf: &mut ByteBuf) -> Result<Option<ByteBuf>> {
        let length = if buf.get_byte(buf.reader_index())? == b'P' as i32 {
            2
        } else if buf.readable_bytes() >= 16 {
            buf.get_int_le(buf.reader_index() + 12)?.wrapping_add(12 + 4 + 9)
        } else {
            return Ok(None);
        };
        if buf.readable_bytes() >= length { buf.read_slice(length).map(Some) } else { Ok(None) }
    }
}

static DATE_FORMAT: LazyLock<DateFormat> = LazyLock::new(|| DateFormat::new("ddMMyyHHmmss").with_zone(TimeZone::UTC));

const MSG_HELLO: i32 = 0x01;
const MSG_SEND_EVENTS: i32 = 0x21;
const MSG_SEND_TECH_INFO: i32 = 0x23;
const MSG_SEND_GPS_DATA: i32 = 0x32;
const MSG_SEND_CONCATENATED_PACKET: i32 = 0x37;

/// Reads a JSON object.
pub(crate) fn read_json_object(text: &str) -> Result<Json> {
    let value = json::parse(text)?;
    if !value.is_object() {
        bail!("not a JSON object");
    }
    Ok(value)
}

fn send_response(ctx: &mut Context, index: i32, kind: i32, answer: &str) {
    let mut response = ByteBuf::new();
    response
        .write_string("K")
        .write_byte(3) // protocol version
        .write_long_le(0) // reserved
        .write_short_le(0) // encryption
        .write_int_le(answer.len() as i32)
        .write_int_le(0) // reserved
        .write_short_le(index)
        .write_byte(checksum::sum(answer.as_bytes()))
        .write_short_le(kind)
        .write_string(answer);
    ctx.write(response);
}

fn decode_events(position: &mut Position, buf: &mut ByteBuf) -> Result<()> {
    position.set(Position::KEY_EVENT, buf.read_unsigned_byte()?);
    buf.read_unsigned_byte()?; // info 1
    buf.read_unsigned_byte()?; // info 2
    buf.read_unsigned_int_le()?; // timestamp
    buf.read_unsigned_byte()?; // timezone
    Ok(())
}

fn decode_tech_info(position: &mut Position, buf: &mut ByteBuf) -> Result<()> {
    for _ in 0..5 {
        buf.read_unsigned_byte()?; // index
        match buf.read_unsigned_byte()? {
            0x00 => {
                position.set(Position::KEY_POWER, buf.read_unsigned_byte()? as f64 / 10.0);
                position.set(Position::KEY_DEVICE_TEMP, buf.read_byte()?);
                position.set(Position::KEY_RSSI, buf.read_unsigned_byte()?);
            }
            0x01 => {
                position.set("interiorTemp", buf.read_byte()?);
                position.set(Position::KEY_ENGINE_TEMP, buf.read_byte()?);
                buf.read_unsigned_byte()?; // reserved
            }
            _ => buf.skip_bytes(3)?,
        }
    }
    Ok(())
}

/// Degrees and minutes without a separator.
fn parse_coordinate(value: &str, degree_digits: i32) -> Result<f64> {
    let degrees = java::parse_int(java::substring(value, 0, degree_digits)?)?;
    Ok(degrees as f64 + java::parse_double(java::substring_from(value, degree_digits)?)? / 60.0)
}

fn decode_gps_data(position: &mut Position, buf: &ByteBuf) -> Result<()> {
    let json = read_json_object(&buf.to_ascii())?;

    let flags = java::parse_int_radix(json.string("f")?, 16)?;
    if !bits::check(flags, 3) {
        return Ok(());
    }

    position.set_valid(bits::check(flags, 1));
    // Traccar applies the hemisphere before it sets the coordinates, so these two lines change nothing it reports.
    if !bits::check(flags, 6) {
        position.set_latitude(-position.latitude)?;
    }
    if !bits::check(flags, 7) {
        position.set_longitude(-position.longitude)?;
    }

    let time = java::split(json.string("t")?, ".");
    position.set_time(DATE_FORMAT.parse(&format!("{}{}", json.string("d")?, java::at(&time, 0)?))?);

    position.set_latitude(parse_coordinate(json.string("la")?, 2)?)?;
    position.set_longitude(parse_coordinate(json.string("lo")?, 3)?)?;

    position.set_altitude(java::parse_double(json.string("a")?)?);
    position.set_speed(java::parse_double(json.string("s")?)?);
    position.set_course(java::parse_double(json.string("c")?)?);

    position.set(Position::KEY_SATELLITES, java::parse_int(json.string("sv")?)?);
    Ok(())
}

struct SnapperDecoder;

impl ProtocolDecoder for SnapperDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;

        if buf.read_byte()? == b'P' as i32 {
            ctx.write(ByteBuf::from([0x50, 0x4f]));
            return Ok(None);
        }

        buf.read_unsigned_byte()?; // protocol version
        buf.read_unsigned_int_le()?; // system bonus identifier

        let serial_number = buf.read_unsigned_int_le()?.to_string();
        let Some(session) = ctx.device_session(&[&serial_number])? else { return Ok(None) };

        buf.read_unsigned_short_le()?; // encryption
        let length = buf.read_int_le()?;
        buf.read_unsigned_byte()?; // flags
        buf.read_unsigned_medium_le()?; // reserved
        let index = buf.read_unsigned_short_le()?;
        buf.read_unsigned_byte()?; // checksum
        let kind = buf.read_unsigned_short_le()?;

        send_response(ctx, index, kind, if kind == MSG_HELLO { "hello" } else { "OK" });

        let mut position = ctx.new_position(&session);

        match kind {
            MSG_SEND_EVENTS => {
                decode_events(&mut position, &mut buf)?;
                ctx.last_location(&mut position, None); // Traccar doesn't read the timestamp yet
            }
            MSG_SEND_TECH_INFO => {
                decode_tech_info(&mut position, &mut buf)?;
                ctx.last_location(&mut position, None);
            }
            MSG_SEND_GPS_DATA => decode_gps_data(&mut position, &buf.read_slice(length)?)?,
            MSG_SEND_CONCATENATED_PACKET => {
                for _ in 0..buf.read_unsigned_short_le()? {
                    let part_type = buf.read_unsigned_short_le()?;
                    let part_length = buf.read_unsigned_short_le()?;
                    match part_type {
                        MSG_SEND_EVENTS => decode_events(&mut position, &mut buf)?,
                        MSG_SEND_TECH_INFO => decode_tech_info(&mut position, &mut buf)?,
                        MSG_SEND_GPS_DATA => decode_gps_data(&mut position, &buf.read_slice(part_length)?)?,
                        _ => buf.skip_bytes(part_length)?,
                    }
                }
                if position.fix_time.is_none() {
                    ctx.last_location(&mut position, None);
                }
            }
            _ => return Ok(None),
        }

        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("snapper", |pipeline, class, _args| match class {
    "SnapperFrameDecoder" => {
        pipeline.frame(SnapperFrameDecoder);
    }
    "SnapperProtocolDecoder" => {
        pipeline.decoder(SnapperDecoder);
    }
    other => panic!("{other}"),
});
