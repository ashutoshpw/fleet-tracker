// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2012 - 2026 Anton Tananaev (anton@traccar.org),
// 2016 Gabor Somogyi (gabor.g.somogyi@gmail.com), Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("h02")
        .data_commands(&[
            Command::TYPE_ALARM_ARM,
            Command::TYPE_ALARM_DISARM,
            Command::TYPE_ENGINE_STOP,
            Command::TYPE_ENGINE_RESUME,
            Command::TYPE_POSITION_PERIODIC,
        ])
        .tcp(|pipeline, config| {
            let message_length = config.get_i32(&keys::PROTOCOL_MESSAGE_LENGTH.with_prefix("h02"));
            pipeline
                .frame(H02FrameDecoder { message_length })
                .string_encoder()
                .encoder(H02Encoder { time: None })
                .decoder(H02Decoder);
        })
        .udp(|pipeline, _config| {
            pipeline.string_encoder().encoder(H02Encoder { time: None }).decoder(H02Decoder);
        })
}

/// Java `String.trim()`, which also removes control characters.
pub(crate) fn java_trim(text: &str) -> &str {
    text.trim_matches(|c: char| c <= ' ')
}

/// Java `CellTower.fromLacCid`: the country and network come from the configuration.
pub(crate) fn tower_from_lac_cid(ctx: &Context, lac: i32, cid: i64) -> CellTower {
    let config = ctx.config();
    CellTower::new(config.get_i32(&keys::GEOLOCATION_MCC), config.get_i32(&keys::GEOLOCATION_MNC), lac, cid)
}

const MESSAGE_SHORT: i32 = 32;
const MESSAGE_LONG: i32 = 45;

struct H02FrameDecoder {
    /// Zero until the first binary message shows which length this device uses.
    message_length: i32,
}

impl FrameDecoder for H02FrameDecoder {
    fn decode(&mut self, _ctx: &mut Context, buf: &mut ByteBuf) -> Result<Option<ByteBuf>> {
        while buf.is_readable() && !matches!(buf.as_slice().first(), Some(b'*' | b'$' | b'X')) {
            buf.skip_bytes(1)?;
        }

        match buf.as_slice().first() {
            Some(b'*') => {
                let index = buf.index_of(buf.reader_index(), buf.writer_index(), b'#');
                if index != -1 {
                    let result = buf.read_slice(index + 1 - buf.reader_index())?;
                    while matches!(buf.as_slice().first(), Some(b'\r' | b'\n')) {
                        buf.skip_bytes(1)?;
                    }
                    return Ok(Some(result));
                }
            }
            Some(b'$') => {
                if self.message_length == 0 {
                    self.message_length =
                        if buf.readable_bytes() == MESSAGE_LONG { MESSAGE_LONG } else { MESSAGE_SHORT };
                }
                if buf.readable_bytes() >= self.message_length {
                    return buf.read_slice(self.message_length).map(Some);
                }
            }
            Some(b'X') if buf.readable_bytes() >= MESSAGE_SHORT => {
                return buf.read_slice(MESSAGE_SHORT).map(Some);
            }
            _ => {}
        }

        Ok(None)
    }
}

static TIME_FORMAT: LazyLock<DateFormat> = LazyLock::new(|| DateFormat::new("HHmmss").with_zone(TimeZone::UTC));
static DATE_FORMAT: LazyLock<DateFormat> = LazyLock::new(|| DateFormat::new("yyyyMMddHHmmss").with_zone(TimeZone::UTC));

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("*")
        .expression("..,") // manufacturer
        .number("(d+)?,") // imei
        .group_begin()
        .text("V4,")
        .expression("(.*),") // response
        .or()
        .expression("(V[^,]*),")
        .group_end()
        .number("(?:(dd)(dd)(dd))?,") // time (hhmmss)
        .group_begin()
        .expression("([ABV])?,") // validity
        .or()
        .number("(d+),") // coding scheme
        .group_end()
        .group_begin()
        .number("-(d+)-(d+.d+),([NS]),") // latitude
        .or()
        .number("(d*?)(d?d.d+),([NS]),") // latitude
        .or()
        .number("(d+)(dd)(d{4}),([NS]),") // latitude
        .group_end()
        .group_begin()
        .number("-(d+)-(d+.d+),([EW]),") // longitude
        .or()
        .number("(d*?)(d?d.d+),([EW]),") // longitude
        .or()
        .number("(d+)(dd)(d{4}),([EW]),") // longitude
        .group_end()
        .number(" *(d+.?d*),") // speed
        .number("(d+.?d*)?,") // course
        .number("(?:d+,)?") // battery
        .number("(?:(dd)(dd)(dd))?") // date (ddmmyy)
        .group_begin()
        .text(",,")
        .expression("[^,]*,") // phone or ip
        .number("(d+)") // iccid
        .expression("[^,]*") // padding
        .group_end_with("?")
        .group_begin()
        .number(",(x{8})")
        .group_begin()
        .number(",(d+),") // odometer
        .number("(-?d+),") // temperature
        .number("(d+.d+),") // fuel
        .number("(-?d+),") // altitude
        .number("(x+),") // lac
        .number("(x+)") // cid
        .or()
        .text(",")
        .expression("(.*)") // data
        .or()
        .group_end()
        .or()
        .group_end()
        .text("#")
        .compile()
});

static PATTERN_NBR: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("*")
        .expression("..,") // manufacturer
        .number("(d+),") // imei
        .text("NBR,")
        .number("(dd)(dd)(dd),") // time (hhmmss)
        .number("(d+),") // mcc
        .number("(d+),") // mnc
        .number("d+,") // gsm delay time
        .number("d+,") // count
        .number("((?:d+,d+,-?d+,)+)") // cells
        .number("(dd)(dd)(dd),") // date (ddmmyy)
        .number("(x{8})") // status
        .any()
        .compile()
});

static PATTERN_LINK: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("*")
        .expression("..,") // manufacturer
        .number("(d+),") // imei
        .text("LINK,")
        .number("(dd)(dd)(dd),") // time (hhmmss)
        .number("(d+),") // rssi
        .number("(d+),") // satellites
        .number("(d+),") // battery
        .number("(d+),") // steps
        .number("(d+),") // turnovers
        .number("(dd)(dd)(dd),") // date (ddmmyy)
        .number("(x{8})") // status
        .any()
        .compile()
});

static PATTERN_V3: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("*")
        .expression("..,") // manufacturer
        .number("(d+),") // imei
        .text("V3,")
        .number("(dd)(dd)(dd),") // time (hhmmss)
        .number("(ddd)") // mcc
        .number("(d+),") // mnc
        .number("(d+),") // count
        .expression("(.*),") // cell info
        .number("(x{4}),") // battery
        .number("d+,") // reboot info
        .text("X,")
        .number("(dd)(dd)(dd),") // date (ddmmyy)
        .number("(x{8})") // status
        .text("#")
        .optional()
        .compile()
});

static PATTERN_VP1: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("*hq,")
        .number("(d{15}),") // imei
        .text("VP1,")
        .group_begin()
        .text("V,")
        .number("(d+),") // mcc
        .number("(d+),") // mnc
        .expression("([^#]+)") // cells
        .or()
        .expression("[AB],") // validity
        .number("(d+)(dd.d+),") // latitude
        .expression("([NS]),")
        .number("(d+)(dd.d+),") // longitude
        .expression("([EW]),")
        .number("(d+.d+),") // speed
        .number("(d+.d+),") // course
        .number("(dd)(dd)(dd)") // date (ddmmyy)
        .group_end()
        .any()
        .compile()
});

static PATTERN_HTBT: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("*HQ,")
        .number("(d{15}),") // imei
        .text("HTBT,")
        .number("(d+)") // battery
        .any()
        .compile()
});

static PATTERN_SMS: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("*HQ,")
        .number("(d+),") // id
        .text("SMS,")
        .expression("(.+)")
        .text("#")
        .compile()
});

struct H02Decoder;

impl ProtocolDecoder for H02Decoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;
        let position = match buf.get_unsigned_byte(0)? as u8 {
            b'*' => decode_sentence(ctx, java_trim(&text::decode_latin1(buf.as_slice())))?,
            b'$' => decode_binary(ctx, &mut buf)?,
            _ => None,
        };
        Ok(position.map(|position| vec![position]))
    }
}

fn read_coordinate(buf: &mut ByteBuf, lon: bool) -> Result<f64> {
    let mut degrees = bcd::read_integer(buf, 2)?;
    if lon {
        degrees = degrees * 10 + (buf.get_unsigned_byte(buf.reader_index())? >> 4);
    }

    let mut result = 0.0;
    if lon {
        result = (buf.read_unsigned_byte()? & 0x0f) as f64;
    }

    let length = if lon { 5 } else { 6 };
    result = result * 10.0 + bcd::read_integer(buf, length)? as f64 / 10000.0;

    result /= 60.0;
    result += degrees as f64;

    Ok(result)
}

fn process_status(position: &mut Position, status: i64) {
    if !bits::check(status, 0) {
        position.add_alarm(Position::ALARM_VIBRATION);
    } else if !bits::check(status, 1) || !bits::check(status, 18) {
        position.add_alarm(Position::ALARM_SOS);
    } else if !bits::check(status, 2) {
        position.add_alarm(Position::ALARM_OVERSPEED);
    } else if !bits::check(status, 19) {
        position.add_alarm(Position::ALARM_POWER_CUT);
    }

    position.set(Position::KEY_IGNITION, bits::check(status, 10));
    position.set(Position::KEY_STATUS, status);
}

fn decode_battery(value: i32) -> Option<i32> {
    match value {
        1..=3 => Some((value - 1) * 10),
        4..=6 => Some((value - 1) * 20),
        7..=100 => Some(value),
        0xF1..=0xF6 => Some(value - 0xF0),
        _ => None,
    }
}

fn send_response(ctx: &mut Context, id: Option<&str>, kind: &str) {
    if let Some(id) = id {
        let now = Date::now();
        ctx.write(if kind == "R12" {
            format!("*HQ,{id},{kind},{}#", TIME_FORMAT.format(now))
        } else {
            format!("*HQ,{id},V4,{kind},{}#", DATE_FORMAT.format(now))
        });
    }
}

fn is_ack_enabled(ctx: &Context, device_id: i64) -> bool {
    ctx.lookup_bool(&keys::PROTOCOL_ACK.with_prefix(ctx.protocol()), device_id)
}

fn decode_binary(ctx: &mut Context, buf: &mut ByteBuf) -> Result<Option<Position>> {
    let long_id = buf.readable_bytes() == 42;

    buf.read_byte()?; // marker

    let id = if long_id { java::substring(&buf.read_hex(8)?, 0, 15)?.to_owned() } else { buf.read_hex(5)? };

    let Some(session) = ctx.device_session(&[&id])? else { return Ok(None) };
    let mut position = ctx.new_position(&session);

    let builder = DateBuilder::new()
        .set_hour(bcd::read_integer(buf, 2)?)
        .set_minute(bcd::read_integer(buf, 2)?)
        .set_second(bcd::read_integer(buf, 2)?)
        .set_day(bcd::read_integer(buf, 2)?)
        .set_month(bcd::read_integer(buf, 2)?)
        .set_year(bcd::read_integer(buf, 2)?);
    position.set_time(builder.get_date());

    let mut latitude = read_coordinate(buf, false)?;
    position.set(Position::KEY_BATTERY_LEVEL, decode_battery(buf.read_unsigned_byte()?));
    let mut longitude = read_coordinate(buf, true)?;

    let flags = buf.read_unsigned_byte()? & 0x0f;
    position.set_valid(flags & 0x02 != 0);
    if flags & 0x04 == 0 {
        latitude = -latitude;
    }
    if flags & 0x08 == 0 {
        longitude = -longitude;
    }

    position.set_latitude(latitude)?;
    position.set_longitude(longitude)?;

    position.set_speed(bcd::read_integer(buf, 3)? as f64);
    position.set_course((buf.read_unsigned_byte()? & 0x0f) as f64 * 100.0 + bcd::read_integer(buf, 2)? as f64);

    process_status(&mut position, buf.read_unsigned_int()?);

    if is_ack_enabled(ctx, session.device_id) {
        send_response(ctx, Some(&id), "R12");
    }

    Ok(Some(position))
}

/// Java `text.indexOf(c, from)` with byte offsets.
fn index_of(text: &str, c: char, from: usize) -> Option<usize> {
    text.get(from..)?.find(c).map(|index| from + index)
}

fn decode_sentence(ctx: &mut Context, sentence: &str) -> Result<Option<Position>> {
    let type_start = index_of(sentence, ',', sentence.find(',').map_or(0, |i| i + 1)).map_or(0, |i| i + 1);
    let type_end = index_of(sentence, ',', type_start).or_else(|| index_of(sentence, '#', type_start));
    let Some(type_end) = type_end.filter(|&end| end > 0) else { return Ok(None) };

    match sentence.get(type_start..type_end).unwrap_or_default() {
        "V0" | "HTBT" => {
            ctx.write(format!("{}#", sentence.get(..type_end).unwrap_or_default()));
            decode_heartbeat(ctx, sentence)
        }
        "NBR" => decode_lbs(ctx, sentence),
        "LINK" => decode_link(ctx, sentence),
        "V3" => decode_v3(ctx, sentence),
        "VP1" => decode_vp1(ctx, sentence),
        "SMS" => decode_sms(ctx, sentence),
        _ => decode_text(ctx, sentence),
    }
}

fn decode_text(ctx: &mut Context, sentence: &str) -> Result<Option<Position>> {
    let mut parser = Parser::new(&PATTERN, sentence);
    if !parser.matches() {
        return Ok(None);
    }

    let id = parser.next();
    let Some(session) = ctx.device_session(id.as_slice())? else { return Ok(None) };
    let mut position = ctx.new_position(&session);

    if parser.has_next() {
        position.set(Position::KEY_RESULT, parser.next());
    }

    if parser.has_next() && parser.next() == Some("V1") {
        send_response(ctx, id, "V1");
    } else if is_ack_enabled(ctx, session.device_id) {
        send_response(ctx, id, "R12");
    }

    let mut builder = DateBuilder::new();
    if parser.has_next_n(3) {
        builder = builder.set_time(parser.next_int_or(0)?, parser.next_int_or(0)?, parser.next_int_or(0)?);
    }

    if parser.has_next() {
        position.set_valid(parser.next() == Some("A"));
    }
    if parser.has_next() {
        parser.next_int()?; // coding scheme
        position.set_valid(true);
    }

    if parser.has_next_n(3) {
        position.set_latitude(parser.next_coordinate()?)?;
    }
    if parser.has_next_any(3) {
        position.set_latitude(parser.next_coordinate()?)?;
    }
    if parser.has_next_n(4) {
        position.set_latitude(parser.next_coordinate_as(CoordinateFormat::DegMinMinHem)?)?;
    }

    if parser.has_next_n(3) {
        position.set_longitude(parser.next_coordinate()?)?;
    }
    if parser.has_next_any(3) {
        position.set_longitude(parser.next_coordinate()?)?;
    }
    if parser.has_next_n(4) {
        position.set_longitude(parser.next_coordinate_as(CoordinateFormat::DegMinMinHem)?)?;
    }

    position.set_speed(parser.next_double_or(0.0)?);
    position.set_course(parser.next_double_or(0.0)?);

    if parser.has_next_n(3) {
        builder = builder.set_date_reverse(parser.next_int_or(0)?, parser.next_int_or(0)?, parser.next_int_or(0)?);
        position.set_time(builder.get_date());
    } else {
        position.set_time(Date::now());
    }

    if parser.has_next() {
        position.set(Position::KEY_ICCID, parser.next());
    }

    if parser.has_next() {
        process_status(&mut position, parser.next_long_radix_or(16, 0)?);
    }

    if parser.has_next_n(6) {
        position.set(Position::KEY_ODOMETER, parser.next_int_or(0)?);
        position.set(format!("{}1", Position::PREFIX_TEMP), parser.next_int_or(0)?);
        position.set(Position::KEY_FUEL, parser.next_double_or(0.0)?);

        position.set_altitude(parser.next_int_or(0)? as f64);

        let (lac, cid) = (parser.next_hex_int_or(0)?, parser.next_hex_int_or(0)?);
        position.set_network(Network::from(tower_from_lac_cid(ctx, lac, cid as i64)));
    }

    if parser.has_next() {
        for (i, value) in java::split(parser.next_str()?, ",").into_iter().enumerate() {
            position.set(format!("{}{}", Position::PREFIX_IO, i + 1), java_trim(value));
        }
    }

    Ok(Some(position))
}

fn next_time(parser: &mut Parser) -> Result<DateBuilder> {
    Ok(DateBuilder::new().set_time(parser.next_int_or(0)?, parser.next_int_or(0)?, parser.next_int_or(0)?))
}

fn next_date(parser: &mut Parser, builder: DateBuilder) -> Result<Date> {
    let builder = builder.set_date_reverse(parser.next_int_or(0)?, parser.next_int_or(0)?, parser.next_int_or(0)?);
    Ok(builder.get_date())
}

fn decode_lbs(ctx: &mut Context, sentence: &str) -> Result<Option<Position>> {
    let mut parser = Parser::new(&PATTERN_NBR, sentence);
    if !parser.matches() {
        return Ok(None);
    }

    let id = parser.next_str()?;
    let Some(session) = ctx.device_session(&[id])? else { return Ok(None) };

    send_response(ctx, Some(id), "NBR");

    let mut position = ctx.new_position(&session);

    let builder = next_time(&mut parser)?;

    let mut network = Network::new();
    let mcc = parser.next_int_or(0)?;
    let mnc = parser.next_int_or(0)?;

    for cell in java::split(parser.next_str()?, ",").chunks_exact(3) {
        network.add_cell_tower(CellTower::with_signal(
            mcc,
            mnc,
            java::parse_int(java::at(cell, 0)?)?,
            java::parse_int(java::at(cell, 1)?)? as i64,
            java::parse_int(java::at(cell, 2)?)?,
        ));
    }

    position.set_network(network);

    let time = next_date(&mut parser, builder)?;
    ctx.last_location(&mut position, time);

    process_status(&mut position, parser.next_long_radix_or(16, 0)?);

    Ok(Some(position))
}

fn decode_link(ctx: &mut Context, sentence: &str) -> Result<Option<Position>> {
    let mut parser = Parser::new(&PATTERN_LINK, sentence);
    if !parser.matches() {
        return Ok(None);
    }

    let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };
    let mut position = ctx.new_position(&session);

    let builder = next_time(&mut parser)?;

    position.set(Position::KEY_RSSI, parser.next_int()?);
    position.set(Position::KEY_SATELLITES, parser.next_int()?);
    position.set(Position::KEY_BATTERY_LEVEL, parser.next_int()?);
    position.set(Position::KEY_STEPS, parser.next_int()?);
    position.set("turnovers", parser.next_int()?);

    let time = next_date(&mut parser, builder)?;
    ctx.last_location(&mut position, time);

    process_status(&mut position, parser.next_long_radix_or(16, 0)?);

    Ok(Some(position))
}

fn decode_v3(ctx: &mut Context, sentence: &str) -> Result<Option<Position>> {
    let mut parser = Parser::new(&PATTERN_V3, sentence);
    if !parser.matches() {
        return Ok(None);
    }

    let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };
    let mut position = ctx.new_position(&session);

    let builder = next_time(&mut parser)?;

    let mcc = parser.next_int_or(0)?;
    let mnc = parser.next_int_or(0)?;

    let count = parser.next_int_or(0)?;
    let mut network = Network::new();
    let values = java::split(parser.next_str()?, ",");
    for i in 0..count {
        network.add_cell_tower(CellTower::new(
            mcc,
            mnc,
            java::parse_int(java::at(&values, i * 4)?)?,
            java::parse_int(java::at(&values, i * 4 + 1)?)? as i64,
        ));
    }
    position.set_network(network);

    position.set(Position::KEY_BATTERY, parser.next_hex_int()?);

    let time = next_date(&mut parser, builder)?;
    ctx.last_location(&mut position, time);

    process_status(&mut position, parser.next_long_radix_or(16, 0)?);

    Ok(Some(position))
}

fn decode_sms(ctx: &mut Context, sentence: &str) -> Result<Option<Position>> {
    let mut parser = Parser::new(&PATTERN_SMS, sentence);
    if !parser.matches() {
        return Ok(None);
    }

    let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };
    let mut position = ctx.new_position(&session);

    ctx.last_location(&mut position, None);

    position.set(Position::KEY_RESULT, parser.next());

    Ok(Some(position))
}

fn decode_vp1(ctx: &mut Context, sentence: &str) -> Result<Option<Position>> {
    let mut parser = Parser::new(&PATTERN_VP1, sentence);
    if !parser.matches() {
        return Ok(None);
    }

    let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };
    let mut position = ctx.new_position(&session);

    if parser.has_next_n(3) {
        ctx.last_location(&mut position, None);

        let mcc = parser.next_int_or(0)?;
        let mnc = parser.next_int_or(0)?;

        let mut network = Network::new();
        for cell in java::split(parser.next_str()?, "Y") {
            let values = java::split(cell, ",");
            network.add_cell_tower(CellTower::with_signal(
                mcc,
                mnc,
                java::parse_int(java::at(&values, 0)?)?,
                java::parse_int(java::at(&values, 1)?)? as i64,
                java::parse_int(java::at(&values, 2)?)?,
            ));
        }

        position.set_network(network);
    } else {
        position.set_valid(true);
        position.set_latitude(parser.next_coordinate()?)?;
        position.set_longitude(parser.next_coordinate()?)?;
        position.set_speed(parser.next_double_or(0.0)?);
        position.set_course(parser.next_double_or(0.0)?);

        position.set_time(next_date(&mut parser, DateBuilder::new())?);
    }

    Ok(Some(position))
}

fn decode_heartbeat(ctx: &mut Context, sentence: &str) -> Result<Option<Position>> {
    let mut parser = Parser::new(&PATTERN_HTBT, sentence);
    if !parser.matches() {
        return Ok(None);
    }

    let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };
    let mut position = ctx.new_position(&session);

    ctx.last_location(&mut position, None);

    position.set(Position::KEY_BATTERY_LEVEL, parser.next_int()?);

    Ok(Some(position))
}

const MARKER: &str = "HQ";

struct H02Encoder {
    /// Replaces the current time in tests.
    time: Option<Date>,
}

impl ProtocolEncoder for H02Encoder {
    fn encode(&mut self, ctx: &mut Context, command: &mut Command) -> Result<Option<Message>> {
        let time = TIME_FORMAT.format(self.time.unwrap_or_else(Date::now));
        let unique_id = ctx.unique_id(command.device_id)?;
        let format_command =
            |kind: &str, params: &str| Ok(Some(format!("*{MARKER},{unique_id},{kind},{time},{params}#").into()));

        match command.kind.as_str() {
            Command::TYPE_ALARM_ARM => format_command("SCF", "0,0"),
            Command::TYPE_ALARM_DISARM => format_command("SCF", "1,1"),
            Command::TYPE_ENGINE_STOP => format_command("S20", "1,1"),
            Command::TYPE_ENGINE_RESUME => format_command("S20", "1,0"),
            Command::TYPE_POSITION_PERIODIC => {
                let frequency = command.get_string(Command::KEY_FREQUENCY).context("command has no frequency")?;
                let alternative = keys::PROTOCOL_ALTERNATIVE.with_prefix(ctx.protocol());
                if ctx.lookup_bool(&alternative, command.device_id) {
                    format_command("D1", &frequency)
                } else {
                    format_command("S71", &format!("22,{frequency}"))
                }
            }
            _ => Ok(None),
        }
    }
}

fleet_core::protocol_test!("h02", |pipeline, class, args| match class {
    "H02FrameDecoder" => {
        pipeline.frame(H02FrameDecoder { message_length: args.int(0) });
    }
    "H02ProtocolDecoder" => {
        pipeline.decoder(H02Decoder);
    }
    "H02ProtocolEncoder" => {
        // Traccar's tests create the encoder with 01:02:03 of the current day.
        let time = DateBuilder::new().set_current_date().set_time(1, 2, 3).get_date();
        pipeline.encoder(H02Encoder { time: Some(time) });
    }
    other => panic!("{other}"),
});
