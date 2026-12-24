// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2015 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("gosafe")
        .tcp(|pipeline, _config| {
            pipeline.frame(GoSafeFrameDecoder).decoder(GoSafeDecoder);
        })
        .udp(|pipeline, _config| {
            pipeline.decoder(GoSafeDecoder);
        })
}

struct GoSafeFrameDecoder;

impl FrameDecoder for GoSafeFrameDecoder {
    fn decode(&mut self, _ctx: &mut Context, buf: &mut ByteBuf) -> Result<Option<ByteBuf>> {
        let start = buf.reader_index();

        if buf.get_byte(start)? == b'*' as i32 {
            let index = buf.index_of(start, buf.writer_index(), b'#');
            return if index == -1 { Ok(None) } else { buf.read_slice(index + 1 - start).map(Some) };
        }

        let index = buf.index_of(start + 1, buf.writer_index(), 0xf8);
        if index < 0 {
            return Ok(None);
        }
        let mut result = ByteBuf::new();
        while buf.reader_index() <= index {
            let b = buf.read_unsigned_byte()?;
            if b == 0x1b {
                match buf.read_unsigned_byte()? {
                    0x00 => result.write_byte(0x1b),
                    0xe3 => result.write_byte(0xf8),
                    _ => continue,
                };
            } else {
                result.write_byte(b);
            }
        }
        Ok(Some(result))
    }
}

static DATE_FORMAT: LazyLock<DateFormat> = LazyLock::new(|| DateFormat::new("HHmmssddMMyy").with_zone(TimeZone::UTC));

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("*GS") // header
        .number("d+,") // protocol version
        .number("(d+),") // imei
        .expression("([^#]*)#?") // data
        .compile()
});

static PATTERN_OLD: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("*GS") // header
        .number("d+,") // protocol version
        .number("(d+),") // imei
        .text("GPS:")
        .number("(dd)(dd)(dd);") // time (hhmmss)
        .number("d;")
        .optional() // fix type
        .expression("([AV]);") // validity
        .number("([NS])(d+.d+);") // latitude
        .number("([EW])(d+.d+);") // longitude
        .number("(d+)?;") // speed
        .number("(d+);") // course
        .number("(d+.?d*)")
        .optional() // hdop
        .number("(dd)(dd)(dd)") // date (ddmmyy)
        .any()
        .compile()
});

static PATTERN_TIME: LazyLock<Pattern> = LazyLock::new(|| Pattern::new("\\d{10}[1-9]\\d"));

/// Values of a fragment, read from left to right.
struct Values<'a> {
    items: Vec<&'a str>,
    index: usize,
}

impl<'a> Values<'a> {
    fn has_next(&self) -> bool {
        self.index < self.items.len()
    }

    fn next(&mut self) -> Result<&'a str> {
        self.index += 1;
        java::at(&self.items, self.index as i32 - 1)
    }

    fn next_int(&mut self) -> Result<i32> {
        java::parse_int(self.next()?)
    }

    fn next_hex(&mut self) -> Result<i32> {
        java::parse_int_radix(self.next()?, 16)
    }

    fn next_double(&mut self) -> Result<f64> {
        java::parse_double(self.next()?)
    }

    /// The next value, if there is one and it isn't empty.
    fn next_filled(&mut self) -> Option<&'a str> {
        self.next().ok().filter(|value| !value.is_empty())
    }

    /// A hemisphere letter followed by degrees.
    fn next_coordinate(&mut self, negative: &str) -> Result<f64> {
        let value = self.next()?;
        let coordinate = java::parse_double(java::substring_from(value, 1)?)?;
        Ok(if value.starts_with(negative) { -coordinate } else { coordinate })
    }
}

fn decode_text_fragment(position: &mut Position, fragment: &str) -> Result<()> {
    let (name, data) = fragment.split_once(':').context("fragment without a name")?;
    let items = if data.is_empty() { Vec::new() } else { java::split(data, ";") };
    let mut values = Values { items, index: 0 };

    match name {
        "GPS" => {
            position.set_valid(values.next()? == "A");
            position.set(Position::KEY_SATELLITES, values.next_int()?);
            position.set_latitude(values.next_coordinate("S")?)?;
            position.set_longitude(values.next_coordinate("W")?)?;
            let speed = values.next()?;
            if !speed.is_empty() {
                position.set_speed(units::knots_from_kph(java::parse_int(speed)? as f64));
            }
            position.set_course(values.next_int()? as f64);
            if let Some(altitude) = values.next_filled() {
                position.set_altitude(java::parse_int(altitude)? as f64);
            }
            if let Some(hdop) = values.next_filled() {
                position.set(Position::KEY_HDOP, java::parse_double(hdop)?);
            }
            if let Some(vdop) = values.next_filled() {
                position.set(Position::KEY_VDOP, java::parse_double(vdop)?);
            }
        }
        "GSM" => {
            values.index += 2; // registration status, signal strength
            position.set_network(Network::from(CellTower::with_signal(
                values.next_int()?,
                values.next_int()?,
                values.next_hex()?,
                values.next_hex()? as i64,
                values.next_int()?,
            )));
        }
        "COT" => {
            if values.has_next() {
                position.set(Position::KEY_ODOMETER, java::parse_long(values.next()?)?);
            }
            if values.has_next() {
                let parts = java::split(values.next()?, "-");
                let hours = java::parse_int(java::at(&parts, 0)?)?;
                let minutes = parts.get(1).map_or(Ok(0), |part| java::parse_int(part))?;
                let seconds = parts.get(2).map_or(Ok(0), |part| java::parse_int(part))?;
                position.set(Position::KEY_HOURS, (hours * 3600 + minutes * 60 + seconds) * 1000);
            }
        }
        "ADC" => {
            position.set(Position::KEY_POWER, values.next_double()?);
            if values.has_next() {
                position.set(Position::KEY_BATTERY, values.next_double()?);
            }
            if values.has_next() {
                position.set(format!("{}1", Position::PREFIX_ADC), values.next_double()?);
            }
            if values.has_next() {
                position.set(format!("{}2", Position::PREFIX_ADC), values.next_double()?);
            }
        }
        "DTT" => {
            position.set(Position::KEY_STATUS, values.next_hex()?);
            let io = values.next()?;
            if !io.is_empty() {
                let io = java::parse_int_radix(io, 16)?;
                position.set(Position::KEY_IGNITION, bits::check(io, 0));
                for i in 1..=4 {
                    position.set(format!("{}{i}", Position::PREFIX_IN), bits::check(io, i));
                }
                for i in 1..=3 {
                    position.set(format!("{}{i}", Position::PREFIX_OUT), bits::check(io, 4 + i));
                }
            }
            position.set(Position::KEY_GEOFENCE, format!("{}{}", values.next()?, values.next()?));
            position.set("eventStatus", values.next()?);
            if values.has_next() {
                position.set("packetType", values.next()?);
            }
        }
        "ETD" => position.set("eventData", values.next()?),
        "OBD" => position.set("obd", values.next()?),
        "TAG" => position.set("tagData", values.next()?),
        "IWD" => {
            while values.has_next() {
                let sensor = values.next_int()?;
                match values.next_int()? {
                    0 => position.set(Position::KEY_DRIVER_UNIQUE_ID, values.next()?),
                    1 => {
                        values.index += 1; // temperature sensor serial number
                        position.set(format!("{}{sensor}", Position::PREFIX_TEMP), values.next_double()?);
                    }
                    _ => {}
                }
            }
        }
        _ => {}
    }
    Ok(())
}

fn decode_text_position(ctx: &Context, session: &DeviceSession, sentence: &str) -> Result<Position> {
    let mut position = ctx.new_position(session);

    let fragments = java::split(sentence, ",");
    let first = java::at(&fragments, 0)?;

    if PATTERN_TIME.is_match(first) {
        position.set_time(DATE_FORMAT.parse(first)?);
    } else {
        ctx.last_location(&mut position, None);
        position.set(Position::KEY_RESULT, first);
    }

    for fragment in fragments.into_iter().skip(1).filter(|fragment| !fragment.is_empty()) {
        if fragment.bytes().all(|b| b.is_ascii_hexdigit()) {
            position.set(Position::KEY_EVENT, java::parse_int_radix(fragment, 16)?);
        } else {
            decode_text_fragment(&mut position, fragment)?;
        }
    }

    Ok(position)
}

fn decode_text(ctx: &mut Context, sentence: &str) -> Decoded {
    let old = sentence.starts_with("*GS02");

    let mut parser = Parser::new(if old { &PATTERN_OLD } else { &PATTERN }, sentence);
    if !parser.matches() {
        return Ok(None);
    }

    let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };

    if !old {
        let items = java::split(parser.next_str()?, "$");
        let positions = items.into_iter().map(|item| decode_text_position(ctx, &session, item));
        return positions.collect::<Result<_>>().map(Some);
    }

    let mut position = ctx.new_position(&session);

    let builder = DateBuilder::new().set_time(parser.next_int_or(0)?, parser.next_int_or(0)?, parser.next_int_or(0)?);

    position.set_valid(parser.next_str()? == "A");
    position.set_latitude(parser.next_coordinate_as(CoordinateFormat::HemDeg)?)?;
    position.set_longitude(parser.next_coordinate_as(CoordinateFormat::HemDeg)?)?;
    position.set_speed(units::knots_from_kph(parser.next_double_or(0.0)?));
    position.set_course(parser.next_double_or(0.0)?);

    position.set(Position::KEY_HDOP, parser.next());

    let builder = builder.set_date_reverse(parser.next_int_or(0)?, parser.next_int_or(0)?, parser.next_int_or(0)?);
    position.set_time(builder.get_date());

    Ok(Some(vec![position]))
}

/// Skips a block that starts with its length.
fn skip_block(buf: &mut ByteBuf) -> Result<()> {
    let length = buf.read_unsigned_byte()?;
    buf.skip_bytes(length)
}

fn decode_binary(ctx: &mut Context, buf: &mut ByteBuf) -> Decoded {
    buf.read_unsigned_byte()?; // header
    buf.read_unsigned_byte()?; // protocol version
    let kind = buf.read_unsigned_byte()?;

    let imei = (buf.read_unsigned_int()? << (3 * 8)) | buf.read_unsigned_medium()? as i64;
    let Some(session) = ctx.device_session(&[&imei.to_string()])? else { return Ok(None) };

    let mut position = ctx.new_position(&session);

    let seconds = buf.read_unsigned_int()? + 946684800; // from 2000-01-01
    position.set_time(Date::from_seconds(seconds));

    if kind == 0x41 {
        buf.read_unsigned_byte()?; // event id
    }

    let mask = buf.read_unsigned_short()?;

    if bits::check(mask, 0) {
        skip_block(buf)?; // SYS
    }

    if bits::check(mask, 1) {
        buf.read_unsigned_byte()?; // length
        let fragment_mask = buf.read_unsigned_short()?;

        if bits::check(fragment_mask, 0) {
            let flags = buf.read_unsigned_byte()?;
            position.set_valid(bits::between(flags, 5, 7) > 0);
            position.set(Position::KEY_SATELLITES, bits::to(flags, 5));
        }

        if bits::check(fragment_mask, 1) {
            position.set_latitude(buf.read_int()? as f64 / 1000000.0)?;
            position.set_longitude(buf.read_int()? as f64 / 1000000.0)?;
        }

        if bits::check(fragment_mask, 2) {
            position.set_speed(units::knots_from_kph(buf.read_short()? as f64));
        }

        if bits::check(fragment_mask, 3) {
            position.set_course(buf.read_unsigned_short()? as f64);
        }

        if bits::check(fragment_mask, 4) {
            position.set_altitude(buf.read_short()? as f64);
        }

        if bits::check(fragment_mask, 5) {
            position.set(Position::KEY_HDOP, buf.read_unsigned_short()? as f64 / 100.0);
        }

        if bits::check(fragment_mask, 6) {
            position.set(Position::KEY_VDOP, buf.read_unsigned_short()? as f64 / 100.0);
        }
    } else {
        let time = position.device_time;
        ctx.last_location(&mut position, time);
    }

    // GSM, COT, ADC, DTT, IWD, ETD
    for index in 2..=7 {
        if bits::check(mask, index) {
            skip_block(buf)?;
        }
    }

    Ok(Some(vec![position]))
}

struct GoSafeDecoder;

impl ProtocolDecoder for GoSafeDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        ctx.write(ByteBuf::from("1234"));

        let mut buf = message.into_binary()?;
        if buf.get_byte(buf.reader_index())? == b'*' as i32 {
            decode_text(ctx, &buf.to_ascii())
        } else {
            decode_binary(ctx, &mut buf)
        }
    }
}

fleet_core::protocol_test!("gosafe", |pipeline, class, _args| match class {
    "GoSafeFrameDecoder" => {
        pipeline.frame(GoSafeFrameDecoder);
    }
    "GoSafeProtocolDecoder" => {
        pipeline.decoder(GoSafeDecoder);
    }
    other => panic!("{other}"),
});
