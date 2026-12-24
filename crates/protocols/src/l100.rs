// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2016 - 2019 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("l100").tcp(|pipeline, _config| {
        pipeline.frame(L100FrameDecoder).string_encoder().string_decoder().decoder(L100Decoder);
    })
}

struct L100FrameDecoder;

impl FrameDecoder for L100FrameDecoder {
    fn decode(&mut self, _ctx: &mut Context, buf: &mut ByteBuf) -> Result<Option<ByteBuf>> {
        if buf.readable_bytes() < 10 {
            return Ok(None);
        }
        if buf.bytes(buf.reader_index(), 4)? == b"ATL," { read_new_frame(buf) } else { read_old_frame(buf) }
    }
}

fn read_old_frame(buf: &mut ByteBuf) -> Result<Option<ByteBuf>> {
    let header = buf.get_unsigned_byte(buf.reader_index())? as u8;
    let obd = matches!(header, b'L' | b'H');

    let find = |value| buf.index_of(buf.reader_index(), buf.writer_index(), value);
    let mut index;
    if obd {
        // Traccar doesn't check for a missing end here, so a report that arrives in pieces is an error.
        index = find(b'*');
    } else {
        index = find(0x02);
        if index < 0 {
            index = find(0x04);
            if index < 0 {
                return Ok(None);
            }
        }
    }

    index += 2; // checksum

    if buf.writer_index() >= index {
        if !obd {
            buf.skip_bytes(2)?; // header
        }
        let frame = buf.read_slice(index - buf.reader_index() - 2)?;
        buf.skip_bytes(2)?; // footer
        return Ok(Some(frame));
    }

    Ok(None)
}

fn read_new_frame(buf: &mut ByteBuf) -> Result<Option<ByteBuf>> {
    let index = buf.index_of(buf.reader_index(), buf.writer_index(), b'@');
    if index < 0 {
        return Ok(None);
    }
    let frame = buf.read_slice(index - buf.reader_index())?;
    buf.skip_bytes(1)?; // delimiter
    Ok(Some(frame))
}

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("ATL")
        .expression(",[^,]+,")
        .optional()
        .number("(d{15}),") // imei
        .text("$GPRMC,")
        .number("(dd)(dd)(dd)") // time (hhmmss.sss)
        .number(".(ddd)")
        .optional()
        .expression(",([AV]),") // validity
        .number("(d+)(dd.d+),") // latitude
        .expression("([NS]),")
        .number("(d+)(dd.d+),") // longitude
        .expression("([EW]),")
        .number("(d+.?d*)?,") // speed
        .number("(d+.?d*)?,") // course
        .number("(dd)(dd)(dd),") // date (ddmmyy)
        .any()
        .text("#")
        .number("([01]+),") // io status
        .number("(d+.?d*|N.C),") // adc
        .expression("[^,]*,") // reserved
        .expression("[^,]*,") // reserved
        .number("(d+.?d*),") // odometer
        .number("(d+.?d*),") // temperature
        .number("(d+.?d*),") // battery
        .number("(d+),") // rssi
        .number("(d+),") // mcc
        .number("(d+),") // mnc
        .number("(x+),") // lac
        .number("(x+)") // cid
        .any()
        .text("ATL")
        .compile()
});

static PATTERN_OBD_LOCATION: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .expression("[LH],") // archive
        .text("ATL,")
        .number("(d{15}),") // imei
        .number("(d+),") // type
        .number("(d+),") // index
        .group_begin()
        .number("(dd)(dd)(dd),") // time (hhmmss)
        .number("(dd)(dd)(dd),") // date (ddmmyy)
        .expression("([AV]),") // validity
        .number("(d+.d+);([NS]),") // latitude
        .number("(d+.d+);([EW]),") // longitude
        .number("(d+),") // speed
        .number("(d+),") // course
        .number("(d+.d+),") // odometer
        .number("(d+.d+),") // battery
        .number("(d+),") // rssi
        .number("(d+),") // mcc
        .number("(d+),") // mnc
        .number("(d+),") // lac
        .number("(x+),") // cid
        .number("#(d)(d)(d)(d),") // status
        .number("(d),") // overspeed
        .text("ATL,")
        .group_end_with("?")
        .compile()
});

static PATTERN_OBD_DATA: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .expression("[LH],") // archive
        .text("ATLOBD,")
        .number("(d{15}),") // imei
        .number("d+,") // type
        .number("d+,") // index
        .number("(dd)(dd)(dd),") // time (hhmmss)
        .number("(dd)(dd)(dd),") // date (ddmmyy)
        .expression("[^,]+,") // obd protocol
        .expression("(.+)") // data
        .compile()
});

static PATTERN_NEW: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .group_begin()
        .text("ATL,")
        .expression("[LH],") // archive
        .number("(d{15}),") // imei
        .group_end_with("?")
        .expression("([NPT]),") // alarm
        .number("(dd)(dd)(dd),") // date (ddmmyy)
        .number("(dd)(dd)(dd),") // time (hhmmss)
        .expression("([AV]),") // validity
        .number("(d+.d+),([NS]),") // latitude
        .number("(d+.d+),([EW]),") // longitude
        .number("(d+.?d*),") // speed
        .expression("(?:GPS|GSM|INV),")
        .number("(d+),") // battery
        .number("(d+),") // mcc
        .number("(d+),") // mnc
        .number("(d+),") // lac
        .number("(d+)") // cid
        .compile()
});

struct L100Decoder;

impl ProtocolDecoder for L100Decoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let sentence = message.into_text()?;

        if sentence.starts_with(['L', 'H']) {
            if java::substring_from(&sentence, 2).is_ok_and(|rest| rest.starts_with("ATLOBD")) {
                decode_obd_data(ctx, &sentence)
            } else {
                decode_obd_location(ctx, &sentence)
            }
        } else if !sentence.contains("$GPRMC") {
            decode_new(ctx, &sentence)
        } else {
            decode_normal(ctx, &sentence)
        }
    }
}

fn decode_normal(ctx: &mut Context, sentence: &str) -> Decoded {
    let mut parser = Parser::new(&PATTERN, sentence);
    if !parser.matches() {
        return Ok(None);
    }

    let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };
    let mut position = ctx.new_position(&session);

    let date_builder = DateBuilder::new().set_time_millis(
        parser.next_int_or(0)?,
        parser.next_int_or(0)?,
        parser.next_int_or(0)?,
        parser.next_int_or(0)?,
    );

    position.set_valid(parser.next_str()? == "A");
    position.set_latitude(parser.next_coordinate()?)?;
    position.set_longitude(parser.next_coordinate()?)?;
    position.set_speed(parser.next_double_or(0.0)?);
    position.set_course(parser.next_double_or(0.0)?);

    let date_builder =
        date_builder.set_date_reverse(parser.next_int_or(0)?, parser.next_int_or(0)?, parser.next_int_or(0)?);
    position.set_time(date_builder.get_date());

    position.set(Position::KEY_STATUS, parser.next());
    position.set(format!("{}1", Position::PREFIX_ADC), parser.next());
    position.set(Position::KEY_ODOMETER, parser.next_double()?);
    position.set(format!("{}1", Position::PREFIX_TEMP), parser.next_double()?);
    position.set(Position::KEY_BATTERY, parser.next_double()?);

    let rssi = parser.next_int_or(0)?;
    if rssi > 0 {
        position.set_network(Network::from(CellTower::with_signal(
            parser.next_int_or(0)?,
            parser.next_int_or(0)?,
            parser.next_hex_int_or(0)?,
            parser.next_hex_int_or(0)? as i64,
            rssi,
        )));
    }

    ctx.write("\u{1}");

    Ok(Some(vec![position]))
}

fn decode_obd_location(ctx: &mut Context, sentence: &str) -> Decoded {
    let mut parser = Parser::new(&PATTERN_OBD_LOCATION, sentence);
    if !parser.matches() {
        return Ok(None);
    }

    let imei = parser.next_str()?;
    let Some(session) = ctx.device_session(&[imei])? else { return Ok(None) };

    let kind = parser.next_int_or(0)?;
    let index = parser.next_int_or(0)?;

    if kind == 1 {
        let mut response = format!("@{imei},00,{index},");
        let checksum = checksum::xor(response.as_bytes()) as u8;
        response.push('*');
        response.push(checksum as char);
        ctx.write(response);
        return Ok(None);
    }

    let mut position = ctx.new_position(&session);

    position.set_time(parser.next_date_time_as(DateTimeFormat::HmsDmy)?);
    position.set_valid(parser.next_str()? == "A");
    position.set_latitude(parser.next_coordinate_as(CoordinateFormat::DegHem)?)?;
    position.set_longitude(parser.next_coordinate_as(CoordinateFormat::DegHem)?)?;
    position.set_speed(parser.next_int_or(0)? as f64);
    position.set_course(parser.next_int_or(0)? as f64);

    position.set(Position::KEY_ODOMETER, parser.next_double_or(0.0)? * 1000.0);
    position.set(Position::KEY_BATTERY, parser.next_double()?);

    let rssi = parser.next_int_or(0)?;
    position.set_network(Network::from(CellTower::with_signal(
        parser.next_int_or(0)?,
        parser.next_int_or(0)?,
        parser.next_int_or(0)?,
        parser.next_hex_int_or(0)? as i64,
        rssi,
    )));

    position.set(Position::KEY_IGNITION, parser.next_int_or(0)? == 1);
    parser.next(); // reserved

    match parser.next_int_or(0)? {
        0 => position.add_alarm(Position::ALARM_BRAKING),
        2 => position.add_alarm(Position::ALARM_ACCELERATION),
        1 => position.add_alarm(Position::ALARM_GENERAL),
        _ => {}
    }

    position.set(Position::KEY_CHARGE, parser.next_int_or(0)? == 1);

    if parser.next_int_or(0)? == 1 {
        position.add_alarm(Position::ALARM_OVERSPEED);
    }

    Ok(Some(vec![position]))
}

fn decode_obd_data(ctx: &mut Context, sentence: &str) -> Decoded {
    let mut parser = Parser::new(&PATTERN_OBD_DATA, sentence);
    if !parser.matches() {
        return Ok(None);
    }

    let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };
    let mut position = ctx.new_position(&session);

    ctx.last_location(&mut position, parser.next_date_time_as(DateTimeFormat::HmsDmy)?);

    for entry in java::split(parser.next_str()?, ",") {
        if let [key, value] = java::split(entry, ":")[..]
            && !value.starts_with('X')
        {
            let pid = java::parse_int_radix(java::substring_from(key, 2)?, 16)?;
            position.add(obd::decode_data(pid, java::parse_int_radix(value, 16)? as i64, true));
        }
    }

    Ok(Some(vec![position]))
}

fn decode_new(ctx: &mut Context, sentence: &str) -> Decoded {
    let mut parser = Parser::new(&PATTERN_NEW, sentence);
    if !parser.matches() {
        return Ok(None);
    }

    let session = match parser.next() {
        Some(imei) => ctx.device_session(&[imei])?,
        None => ctx.existing_session()?,
    };
    let Some(session) = session else { return Ok(None) };
    let mut position = ctx.new_position(&session);

    match parser.next_str()? {
        "P" => position.add_alarm(Position::ALARM_SOS),
        "T" => position.add_alarm(Position::ALARM_TAMPERING),
        _ => {}
    }

    position.set_time(parser.next_date_time_as(DateTimeFormat::DmyHms)?);
    position.set_valid(parser.next_str()? == "A");
    position.set_latitude(parser.next_coordinate_as(CoordinateFormat::DegHem)?)?;
    position.set_longitude(parser.next_coordinate_as(CoordinateFormat::DegHem)?)?;
    position.set_speed(parser.next_double_or(0.0)?);

    position.set(Position::KEY_BATTERY, parser.next_int_or(0)? as f64 / 1000.0);

    position.set_network(Network::from(CellTower::new(
        parser.next_int_or(0)?,
        parser.next_int_or(0)?,
        parser.next_int_or(0)?,
        parser.next_hex_int_or(0)? as i64,
    )));

    Ok(Some(vec![position]))
}

fleet_core::protocol_test!("l100", |pipeline, class, _args| match class {
    "L100FrameDecoder" => {
        pipeline.frame(L100FrameDecoder);
    }
    "L100ProtocolDecoder" => {
        pipeline.decoder(L100Decoder);
    }
    other => panic!("{other}"),
});
