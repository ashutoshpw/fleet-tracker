// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2014 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("tramigo").tcp(|pipeline, _config| {
        pipeline.frame(TramigoFrameDecoder).decoder(TramigoDecoder);
    })
}

struct TramigoFrameDecoder;

impl FrameDecoder for TramigoFrameDecoder {
    fn decode(&mut self, _ctx: &mut Context, buf: &mut ByteBuf) -> Result<Option<ByteBuf>> {
        if buf.readable_bytes() < 20 {
            return Ok(None);
        }

        let start = buf.reader_index();
        let length = match buf.get_unsigned_byte(start)? {
            0x80 => buf.get_unsigned_short_le(start + 6)?,
            0x02 | 0x04 => buf.get_unsigned_short_le(start + 1)?,
            _ => buf.get_unsigned_short(start + 6)?,
        };

        if length <= buf.readable_bytes() { buf.read_slice(length).map(Some) } else { Ok(None) }
    }
}

static DATE_FORMAT_WITH_SECONDS: LazyLock<DateFormat> =
    LazyLock::new(|| DateFormat::new("HH:mm:ss MMM d yyyy").with_zone(TimeZone::UTC));
static DATE_FORMAT_NO_SECONDS: LazyLock<DateFormat> =
    LazyLock::new(|| DateFormat::new("HH:mm MMM d yyyy").with_zone(TimeZone::UTC));
static YEAR_FORMAT: LazyLock<DateFormat> = LazyLock::new(|| DateFormat::new("yyyy").with_zone(TimeZone::UTC));

const DIRECTIONS: [&str; 8] = ["N", "NE", "E", "SE", "S", "SW", "W", "NW"];

static PATTERN_COORDINATES: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(r"(-?\d+\.\d+), (-?\d+\.\d+)"));
static PATTERN_DIRECTION: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(r"([NSWE]{1,2}) with speed (\d+) km/h"));
static PATTERN_TIME: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(r"(\d{1,2}:\d{2}(:\d{2})? \w{3} \d{1,2})"));

struct TramigoDecoder;

impl ProtocolDecoder for TramigoDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let buf = &mut message.into_binary()?;
        let position = match buf.read_unsigned_byte()? {
            0x01 => decode_01(ctx, buf)?,
            0x04 => decode_04(ctx, buf)?,
            0x80 => decode_80(ctx, buf)?,
            _ => None,
        };
        Ok(position.map(|position| vec![position]))
    }
}

fn decode_01(ctx: &mut Context, buf: &mut ByteBuf) -> Result<Option<Position>> {
    buf.read_unsigned_byte()?; // version id
    let index = buf.read_unsigned_short_le()?;
    let kind = buf.read_unsigned_short_le()?;

    if kind != 0x0100 && kind != 0x00FE {
        return Ok(None);
    }

    buf.read_unsigned_short()?; // length
    buf.read_unsigned_short()?; // mask
    buf.read_unsigned_short()?; // checksum
    let id = buf.read_unsigned_int_le()?;
    buf.read_unsigned_int()?; // time

    let Some(session) = ctx.device_session(&[&id.to_string()])? else { return Ok(None) };
    let mut position = ctx.new_position(&session);
    position.set(Position::KEY_INDEX, index);

    buf.read_unsigned_short_le()?; // report trigger
    buf.read_unsigned_short_le()?; // state flag

    position.set_valid(true);
    position.set_latitude(buf.read_unsigned_int_le()? as f64 / 10000000.0)?;
    position.set_longitude(buf.read_unsigned_int_le()? as f64 / 10000000.0)?;

    position.set(Position::KEY_RSSI, buf.read_unsigned_short_le()?);
    position.set(Position::KEY_SATELLITES, buf.read_unsigned_short_le()?);
    position.set(Position::KEY_SATELLITES_VISIBLE, buf.read_unsigned_short_le()?);
    position.set("gpsAntennaStatus", buf.read_unsigned_short_le()?);

    position.set_speed(buf.read_unsigned_short_le()? as f64 * 0.194384);
    position.set_course(buf.read_unsigned_short_le()? as f64);

    position.set(Position::KEY_ODOMETER, buf.read_unsigned_int_le()?);

    position.set(Position::KEY_BATTERY, buf.read_unsigned_short_le()?);

    position.set(Position::KEY_CHARGE, buf.read_unsigned_short_le()?);

    position.set_time(Date::from_seconds(buf.read_unsigned_int_le()?));

    Ok(Some(position))
}

fn decode_04(ctx: &mut Context, buf: &mut ByteBuf) -> Result<Option<Position>> {
    buf.read_unsigned_short_le()?; // length
    buf.read_unsigned_short_le()?; // checksum
    let index = buf.read_unsigned_short_le()?;
    let id1 = buf.read_unsigned_int_le()?;
    let id2 = buf.read_unsigned_int_le()?;
    let time = buf.read_unsigned_int_le()?;

    let Some(session) = ctx.device_session(&[&format!("{id1:08}{id2:07}")])? else { return Ok(None) };

    if ctx.has_channel() {
        let mut response = ByteBuf::new();
        response
            .write_byte(0x04) // protocol
            .write_short_le(24) // length
            .write_short_le(0) // checksum
            .write_short_le(index)
            .write_int_le(id1 as i32)
            .write_int_le(id2 as i32)
            .write_int_le(time as i32)
            .write_byte(0xff) // acknowledgement
            .write_short_le(index)
            .write_short_le(0); // success
        response.set_short_le(3, checksum::crc16(checksum::CRC16_CCITT_FALSE, response.as_slice()))?;
        ctx.write(response);
    }

    let mut position = ctx.new_position(&session);
    position.set(Position::KEY_INDEX, index);

    position.set_device_time(Date::from_seconds(time));

    while buf.is_readable() {
        match buf.read_unsigned_byte()? {
            0 => decode_status(&mut position, buf)?,
            // landmark, console
            1 | 50 => {
                let length = buf.read_unsigned_short_le()?;
                buf.skip_bytes(length - 3)?;
            }
            4 => buf.skip_bytes(53)?,  // trip
            20 => buf.skip_bytes(32)?, // extended
            22 => {
                buf.read_unsigned_byte()?; // zone flag
                let length = buf.read_unsigned_short_le()?;
                buf.skip_bytes(length)?; // zone name
            }
            30 => buf.skip_bytes(79)?, // system status
            40 => buf.skip_bytes(40)?, // analog
            255 => buf.skip_bytes(4)?, // acknowledgement
            kind => bail!("Unknown type {kind}"),
        }
    }

    Ok(position.valid.then_some(position))
}

fn decode_status(position: &mut Position, buf: &mut ByteBuf) -> Result<()> {
    position.set(Position::KEY_EVENT, buf.read_unsigned_short_le()?);
    buf.read_unsigned_int_le()?; // event data

    let status = buf.read_unsigned_short_le()?;
    position.set(Position::KEY_IGNITION, bits::check(status, 5));
    position.set(Position::KEY_STATUS, status);

    position.set_valid(true);
    position.set_latitude(buf.read_int_le()? as f64 / 100000.0)?;
    position.set_longitude(buf.read_int_le()? as f64 / 100000.0)?;
    position.set_speed(units::knots_from_kph(buf.read_unsigned_short_le()? as f64));
    position.set_course(buf.read_unsigned_short_le()? as f64);

    position.set(Position::KEY_RSSI, buf.read_unsigned_byte()?);
    position.set(Position::KEY_GPS, buf.read_unsigned_byte()?);
    position.set(Position::KEY_BATTERY_LEVEL, buf.read_unsigned_byte()?);
    position.set(Position::KEY_ODOMETER_TRIP, buf.read_unsigned_short_le()?);
    position.set("maxAcceleration", buf.read_unsigned_short_le()? as f64 / 1000.0);
    position.set("maxDeceleration", buf.read_unsigned_short_le()? as f64 / 1000.0);
    buf.read_unsigned_short_le()?; // bearing to landmark
    buf.read_unsigned_int_le()?; // distance to landmark

    position.set_fix_time(Date::from_seconds(buf.read_unsigned_int_le()?));

    buf.read_unsigned_byte()?; // reserved
    Ok(())
}

fn decode_80(ctx: &mut Context, buf: &mut ByteBuf) -> Result<Option<Position>> {
    buf.read_unsigned_byte()?; // version id
    let index = buf.read_unsigned_short()?;
    buf.read_unsigned_short()?; // type

    buf.read_unsigned_short()?; // length
    buf.read_unsigned_short()?; // mask
    buf.read_unsigned_short()?; // checksum
    let id = buf.read_unsigned_int()?;
    buf.read_unsigned_int()?; // time

    let Some(session) = ctx.device_session(&[&id.to_string()])? else { return Ok(None) };
    let mut position = ctx.new_position(&session);
    position.set(Position::KEY_INDEX, index);

    ctx.write(ByteBuf::from(format!("gprs,ack,{index}").as_str()));

    let sentence = buf.to_ascii();

    let mut parser = Parser::new(&PATTERN_COORDINATES, &sentence);
    if !parser.find() {
        return Ok(None);
    }
    position.set_latitude(parser.next_double_or(0.0)?)?;
    position.set_longitude(parser.next_double_or(0.0)?)?;
    position.set_valid(true);

    let mut parser = Parser::new(&PATTERN_DIRECTION, &sentence);
    if parser.find() {
        let direction = parser.next_str()?;
        if let Some(index) = DIRECTIONS.iter().position(|name| *name == direction) {
            position.set_course(index as f64 * 45.0);
        }
        position.set_speed(units::knots_from_kph(parser.next_double_or(0.0)?));
    }

    let mut parser = Parser::new(&PATTERN_TIME, &sentence);
    if !parser.find() {
        return Ok(None);
    }
    let time = parser.next_str()?;
    let date_format = if parser.next().is_some() { &DATE_FORMAT_WITH_SECONDS } else { &DATE_FORMAT_NO_SECONDS };
    let date = date_format.parse(&format!("{time} {}", YEAR_FORMAT.format(Date::now())))?;
    position.set_time(date.correct_year());

    if sentence.contains("Ignition on detected") {
        position.set(Position::KEY_IGNITION, true);
    } else if sentence.contains("Ignition off detected") {
        position.set(Position::KEY_IGNITION, false);
    }

    Ok(Some(position))
}

fleet_core::protocol_test!("tramigo", |pipeline, class, _args| match class {
    "TramigoFrameDecoder" => {
        pipeline.frame(TramigoFrameDecoder);
    }
    "TramigoProtocolDecoder" => {
        pipeline.decoder(TramigoDecoder);
    }
    other => panic!("{other}"),
});
