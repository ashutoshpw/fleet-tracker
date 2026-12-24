// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("accent").tcp(|pipeline, _config| {
        pipeline
            .frame(LineBasedFrameDecoder::new(MAX_FRAME_LENGTH))
            .string_decoder()
            .string_encoder()
            .decoder(AccentDecoder);
    })
}

static PATTERN_CONNECT: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("AA00")
        .group_begin()
        .any()
        .text("ICC:")
        .expression("([^,]*)") // iccid
        .text(", IMEI:")
        .expression("([^,]*)") // imei
        .group_end_with("?")
        .any()
        .compile()
});

static PATTERN_INFO: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("AA01")
        .expression("([^,]*), ICC:") // firmware version
        .expression("([^,]*), IMEI:") // iccid
        .number("(d+)") // imei
        .any()
        .compile()
});

static PATTERN_DATA: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("AA")
        .number("d") // type
        .number("(x)") // version
        .number("(x{6})") // time of day
        .number("(x{8})") // latitude
        .number("(x{8})") // longitude
        .number("(x{4})") // speed
        .number("(xx)") // course
        .number("(xx)") // power
        .number("(xx)") // fuel
        .number("(xx)") // accelerometer x
        .number("(xx)") // accelerometer y
        .number("(xx)") // accelerometer z
        .number("(xx)") // flags
        .number("(x{4})") // temperature
        .number("(x{8})") // odometer
        .number("(xx)") // event
        .number("(x{8})") // added info
        .number("(x{4})") // date
        .group_begin()
        .number("(xx)") // CAN fuel
        .number("(xx)") // coolant
        .number("(x{8})") // accumulated odometer
        .number("xx") // FMS speed
        .number("(xxxx)") // rpm
        .number("(xxxx)") // consumption
        .number("(x{8})") // fuel used
        .group_end_with("?")
        .number("(xx)")
        .optional() // satellites
        .number("(xx)")
        .optional() // rssi
        .any()
        .compile()
});

fn decode_coordinate(parser: &mut Parser) -> Result<f64> {
    let value = parser.next_long_radix_or(16, 0)? as f64 / 10000.0;
    let degrees = value as i32 / 100;
    Ok(degrees as f64 + (value - (degrees * 100) as f64) / 60.0)
}

struct AccentDecoder;

impl ProtocolDecoder for AccentDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let text = message.into_text()?;
        let mut sentence = text.as_str();
        if sentence.is_empty() {
            return Ok(None);
        }

        let mut unique_id = None;
        if !sentence.starts_with("AA")
            && let Some((id, rest)) = sentence.split_once(' ')
            && !id.is_empty()
        {
            unique_id = Some(id);
            sentence = rest;
        }

        if sentence == "AAAA" {
            ctx.write("AA06\r\n");
            return Ok(None);
        }

        match java::substring(sentence, 2, 4)? {
            "00" => decode_connect(ctx, sentence, unique_id),
            "01" => decode_info(ctx, sentence, unique_id),
            _ => decode_data(ctx, sentence, unique_id),
        }
    }
}

fn decode_connect(ctx: &mut Context, sentence: &str, unique_id: Option<&str>) -> Decoded {
    let mut parser = Parser::new(&PATTERN_CONNECT, sentence);
    if !parser.matches() {
        return Ok(None);
    }

    let iccid = parser.next();
    let imei = parser.next();

    let (Some(id), Some(iccid)) = (unique_id.or(imei), iccid) else { return Ok(None) };
    let Some(session) = ctx.device_session(&[id])? else { return Ok(None) };
    let mut position = ctx.new_position(&session);

    ctx.last_location(&mut position, None);

    position.set(Position::KEY_ICCID, iccid);

    Ok(Some(vec![position]))
}

fn decode_info(ctx: &mut Context, sentence: &str, unique_id: Option<&str>) -> Decoded {
    let mut parser = Parser::new(&PATTERN_INFO, sentence);
    if !parser.matches() {
        return Ok(None);
    }

    let firmware = parser.next();
    let iccid = parser.next();
    let imei = parser.next_str()?;
    let Some(session) = ctx.device_session(&[unique_id.unwrap_or(imei)])? else { return Ok(None) };
    let mut position = ctx.new_position(&session);

    ctx.last_location(&mut position, None);

    position.add_alarm(Position::ALARM_POWER_ON);
    position.set(Position::KEY_VERSION_FW, firmware);
    position.set(Position::KEY_ICCID, iccid);

    Ok(Some(vec![position]))
}

fn decode_data(ctx: &mut Context, sentence: &str, unique_id: Option<&str>) -> Decoded {
    let mut parser = Parser::new(&PATTERN_DATA, sentence);
    if !parser.matches() {
        return Ok(None);
    }

    let session = match unique_id {
        Some(id) => ctx.device_session(&[id])?,
        None => ctx.existing_session()?,
    };
    let Some(session) = session else { return Ok(None) };
    let mut position = ctx.new_position(&session);

    let version = parser.next_hex_int_or(0)?;
    let seconds = parser.next_hex_int_or(0)?;

    let latitude = decode_coordinate(&mut parser)?;
    let longitude = decode_coordinate(&mut parser)?;

    position.set_speed(units::knots_from_kph(parser.next_hex_int_or(0)? as f64 / 10.0));

    let course = parser.next_hex_int_or(0)?;
    position.set_course(if version == 3 { course * 8 } else { course } as f64);

    let power = parser.next_hex_int_or(0)?;
    position.set(Position::KEY_BATTERY, bits::to(power, 7) as f64 / 10.0);
    if !bits::check(power, 7) {
        position.set(Position::KEY_CHARGE, true);
    }

    position.set(format!("{}1", Position::PREFIX_ADC), parser.next_hex_int()?);
    let [x, y, z] = [parser.next_hex_int_or(0)?, parser.next_hex_int_or(0)?, parser.next_hex_int_or(0)?];
    position.set(Position::KEY_G_SENSOR, format!("[{x},{y},{z}]"));

    let flags = parser.next_hex_int_or(0)?;
    position.set_valid(bits::check(flags, 6));
    position.set_latitude(if bits::check(flags, 0) { latitude } else { -latitude })?;
    position.set_longitude(if bits::check(flags, 1) { longitude } else { -longitude })?;
    position.set(Position::KEY_IGNITION, bits::check(flags, 2));
    position.set(format!("{}1", Position::PREFIX_IN), bits::check(flags, 2));
    position.set(format!("{}2", Position::PREFIX_IN), bits::check(flags, 3));
    position.set(format!("{}3", Position::PREFIX_IN), bits::check(flags, 4));
    position.set(format!("{}1", Position::PREFIX_OUT), bits::check(flags, 5));
    if !bits::check(flags, 7) {
        position.set(Position::KEY_ARCHIVE, true);
    }

    let temperature = parser.next_hex_int_or(0)?;
    if temperature & 0xFF00 == 0x8000 {
        position.set(format!("{}2", Position::PREFIX_ADC), temperature & 0xFF);
    } else {
        position.set(format!("{}1", Position::PREFIX_TEMP), temperature as i16 as f64 / 16.0);
    }

    position.set(Position::KEY_ODOMETER, parser.next_long_radix_or(16, 0)? * 1000);
    position.set(Position::KEY_EVENT, parser.next_hex_int()?);
    position.set("addedInfo", parser.next_hex_long()?);

    let packed_date = parser.next_hex_int_or(0)?;
    position.set_time(
        DateBuilder::new()
            .set_date(packed_date / (31 * 12), packed_date / 31 % 12 + 1, packed_date % 31 + 1)
            .add_seconds(seconds as i64)
            .get_date(),
    );

    if parser.has_next_n(6) {
        position.set(Position::KEY_FUEL_LEVEL, parser.next_hex_int()?);
        position.set(Position::KEY_COOLANT_TEMP, parser.next_hex_int_or(0)? - 40);
        position.set(Position::KEY_ODOMETER, parser.next_long_radix_or(16, 0)? * 1000);
        position.set(Position::KEY_RPM, parser.next_hex_int()?);
        position.set(Position::KEY_FUEL_CONSUMPTION, parser.next_hex_int()?);
        position.set(Position::KEY_FUEL_USED, parser.next_long_radix_or(16, 0)? as f64 / 2.0);
    }

    position.set(Position::KEY_SATELLITES, parser.next_hex_int()?);
    position.set(Position::KEY_RSSI, parser.next_hex_int()?);

    Ok(Some(vec![position]))
}

fleet_core::protocol_test!("accent", |pipeline, class, _args| match class {
    "AccentProtocolDecoder" => {
        pipeline.decoder(AccentDecoder);
    }
    other => panic!("{other}"),
});
