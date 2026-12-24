// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2013 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("taip")
        .tcp(|pipeline, config| {
            pipeline.frame(CharacterDelimiterFrameDecoder::new(MAX_FRAME_LENGTH, &["<"]));
            add_handlers(pipeline, config);
        })
        .udp(add_handlers)
}

fn add_handlers(pipeline: &mut Pipeline, config: &Config) {
    if config.get_bool(&keys::PROTOCOL_PREFIX.with_prefix("taip")) {
        pipeline.frame_encoder(TaipPrefixEncoder);
    }
    pipeline.string_decoder().string_encoder().decoder(TaipDecoder);
}

struct TaipPrefixEncoder;

impl FrameEncoder for TaipPrefixEncoder {
    fn encode(&mut self, _ctx: &mut Context, message: ByteBuf) -> Result<ByteBuf> {
        let mut buf = ByteBuf::from([0x20, 0x20, 0x06, 0x00]);
        buf.write_buf(&message);
        Ok(buf)
    }
}

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .group_begin()
        .expression("R[EP]V") // type
        .group_begin()
        .number("(dd)") // event
        .number("(dddd)") // week
        .number("(d)") // day
        .group_end_with("?")
        .number("(d{5})") // seconds
        .or()
        .expression("(?:RGP|RCQ|RCV|RBR|RUS00|RPI|RUV[0-9]{2}),?") // type
        .number("(d+)?") // event
        .expression(",?")
        .expression("(?:[A-Z][A-Z0-9]*,)?") // protocol
        .number("(dd)(dd)(dd)") // date (ddmmyy)
        .number("(dd)(dd)(dd)") // time (hhmmss)
        .group_end()
        .group_begin()
        .group_begin()
        .number("([-+]dd)(d{5})") // latitude
        .number("([-+]ddd)(d{5})") // longitude
        .or()
        .number("([-+])(dd)(dd.dddd)") // latitude
        .number("([-+])(ddd)(dd.dddd)") // longitude
        .group_end()
        .number("(ddd)") // speed
        .number("(ddd)") // course
        .group_begin()
        .number("(d)") // fix mode
        .number("xx") // data age
        .number("(xx)") // input
        .group_begin()
        .number(",d+") // flow meter
        .number(",(d+)") // odometer
        .number(",(d{4})(d{4})") // power / battery
        .number(",(d+)") // rpm
        .group_begin()
        .number(",([-+]?d+.?d*)") // temperature 1
        .number(",([-+]?d+.?d*)") // temperature 2
        .group_end_with("?")
        .number(",(xx)") // alarm
        .or()
        .number("(dd)") // event
        .number("(dd)") // hdop
        .group_end()
        .or()
        .group_begin()
        .number("(xx)") // input
        .number("xx") // satellites / outputs
        .number("(ddd)") // battery
        .number("(x{8})") // odometer
        .number("[01]") // gps power
        .group_begin()
        .number("([023])") // fix mode
        .number("(dd)") // pdop
        .number("dd") // satellites
        .number("xxxx") // data age
        .number("[01]") // modem power
        .number("[0-5]") // gsm status
        .number("(dd)") // rssi
        .group_begin()
        .number("([-+]dddd)") // temperature 1
        .number("xx") // seconds from last
        .number("([-+]dddd)") // temperature 2
        .number("xx") // seconds from last
        .group_end_with("?")
        .group_end_with("?")
        .group_end_with("?")
        .group_end()
        .group_end_with("?")
        .any()
        .compile()
});

fn gps_time(week: i64, day: i64, seconds: i64) -> Date {
    let millis = ((week * 7 + day) * 24 * 60 * 60 + seconds) * 1000;
    DateBuilder::new().set_date(1980, 1, 6).add_millis(millis).get_date()
}

fn time_of_day(seconds: i64) -> Date {
    let midnight = DateBuilder::from_date(Date::now()).set_time_millis(0, 0, 0, 0);
    midnight.add_millis(seconds * 1000).get_date().correct_day()
}

fn decode_alarm(value: i32) -> Option<&'static str> {
    match value {
        0x01 => Some(Position::ALARM_SOS),
        0x02 => Some(Position::ALARM_POWER_CUT),
        _ => None,
    }
}

fn decode_alarm_2(value: i32) -> Option<&'static str> {
    match value {
        22 => Some(Position::ALARM_ACCELERATION),
        23 => Some(Position::ALARM_BRAKING),
        24 => Some(Position::ALARM_ACCIDENT),
        26 | 28 => Some(Position::ALARM_CORNERING),
        _ => None,
    }
}

fn decode_alarm_akroz(event: i32) -> Option<&'static str> {
    match event {
        104 | 106 => Some(Position::ALARM_OVERSPEED),
        109 => Some(Position::ALARM_HIGH_RPM),
        111 => Some(Position::ALARM_IDLE),
        119 => Some(Position::ALARM_TEMPERATURE),
        120 => Some(Position::ALARM_ACCELERATION),
        121 => Some(Position::ALARM_BRAKING),
        122 => Some(Position::ALARM_CORNERING),
        127 => Some(Position::ALARM_POWER_CUT),
        128 => Some(Position::ALARM_POWER_RESTORED),
        129 => Some(Position::ALARM_LOW_BATTERY),
        _ => None,
    }
}

struct TaipDecoder;

impl ProtocolDecoder for TaipDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let message = message.into_text()?;
        let sentence = message.split_once('>').map_or(message.as_str(), |(_, rest)| rest);

        let mut parser = Parser::new(&PATTERN, sentence);
        if !parser.matches() {
            return Ok(None);
        }

        let akroz = sentence.starts_with("RUV");
        let rinho = ["RCQ", "RCV", "RBR"].iter().any(|kind| sentence.starts_with(kind));

        let mut position = Position::new(ctx.protocol());

        let mut valid = None;
        let mut event = None;

        if parser.has_next_n(3) {
            event = parser.next_int()?;
            position.set_time(gps_time(
                parser.next_int_or(0)? as i64,
                parser.next_int_or(0)? as i64,
                parser.next_int_or(0)? as i64,
            ));
        } else if parser.has_next() {
            position.set_time(time_of_day(parser.next_int_or(0)? as i64));
        }

        if parser.has_next() {
            event = parser.next_int()?;
        }

        if parser.has_next_n(6) {
            position.set_time(parser.next_date_time_as(DateTimeFormat::DmyHms)?);
        }

        let mut located = false;
        if parser.has_next_n(4) {
            position.set_latitude(parser.next_coordinate_as(CoordinateFormat::DegDeg)?)?;
            position.set_longitude(parser.next_coordinate_as(CoordinateFormat::DegDeg)?)?;
            located = true;
        }
        if parser.has_next_n(6) {
            position.set_latitude(parser.next_coordinate_as(CoordinateFormat::HemDegMin)?)?;
            position.set_longitude(parser.next_coordinate_as(CoordinateFormat::HemDegMin)?)?;
            located = true;
        }

        let speed_units = if akroz || rinho { "kmh" } else { "mph" };
        position.set_speed(ctx.convert_speed(parser.next_double_or(0.0)?, speed_units));
        position.set_course(parser.next_double_or(0.0)?);

        if parser.has_next_n(2) {
            let fix_mode = next_int(&mut parser)?;
            valid = Some(if akroz { (2..8).contains(&fix_mode) } else { fix_mode > 0 });
            let input = parser.next_hex_int()?.context("missing input")?;
            position.set(Position::KEY_IGNITION, bits::check(input, 7));
            if akroz {
                position.set(Position::KEY_CHARGE, bits::check(input, 6));
            }
            position.set(Position::KEY_INPUT, input);
        }

        if parser.has_next_n(7) {
            position.set(Position::KEY_ODOMETER, parser.next_int()?);
            position.set(Position::KEY_POWER, next_int(&mut parser)? as f64 / 100.0);
            position.set(Position::KEY_BATTERY, next_int(&mut parser)? as f64 / 100.0);
            position.set(Position::KEY_RPM, parser.next_int()?);
            position.set(format!("{}1", Position::PREFIX_TEMP), parser.next_double()?);
            position.set(format!("{}2", Position::PREFIX_TEMP), parser.next_double()?);
            event = parser.next_hex_int()?;
        }

        if parser.has_next_n(2) {
            let value = parser.next_int()?;
            if !akroz {
                event = value;
            }
            position.set(Position::KEY_HDOP, parser.next_int()?);
        }

        if parser.has_next_n(3) {
            position.set(Position::KEY_INPUT, parser.next_hex_int_or(0)?);
            position.set(Position::KEY_BATTERY, parser.next_int_or(0)?);
            position.set(Position::KEY_ODOMETER, parser.next_long_radix_or(16, 0)?);
        }

        if parser.has_next_n(3) {
            valid = Some(next_int(&mut parser)? > 0);
            position.set(Position::KEY_PDOP, parser.next_int()?);
            position.set(Position::KEY_RSSI, parser.next_int()?);
        }
        if parser.has_next_n(2) {
            position.set(format!("{}1", Position::PREFIX_TEMP), next_int(&mut parser)? as f64 / 100.0);
            position.set(format!("{}2", Position::PREFIX_TEMP), next_int(&mut parser)? as f64 / 100.0);
        }

        position.set_valid(valid.unwrap_or(true));

        if akroz {
            decode_akroz(&mut position, sentence)?;
        }

        if let Some(event) = event {
            position.set(Position::KEY_EVENT, event);
            position.add_alarm(if akroz {
                decode_alarm_akroz(event)
            } else if java::char_at(sentence, 5)? == ',' {
                decode_alarm_2(event)
            } else {
                decode_alarm(event)
            });
        }

        let attributes = sentence.find(';').map(|begin| {
            let attributes = &sentence[begin..];
            attributes.split_once('<').map_or(attributes, |(before, _)| before)
        });

        let identified = decode_attributes(ctx, &mut position, attributes.unwrap_or(""))?;
        if !identified {
            return Ok(None);
        }
        if !located {
            let time = position.device_time;
            ctx.last_location(&mut position, time);
        }
        Ok(Some(vec![position]))
    }
}

fn next_int(parser: &mut Parser) -> Result<i32> {
    parser.next_int()?.context("missing number")
}

/// Values of an Akroz report, read one after another.
struct Values<'a> {
    values: Vec<&'a str>,
    index: i32,
}

impl<'a> Values<'a> {
    fn text(&mut self) -> Result<&'a str> {
        self.index += 1;
        java::at(&self.values, self.index - 1)
    }

    fn int(&mut self) -> Result<i32> {
        java::parse_int(self.text()?)
    }

    fn long(&mut self) -> Result<i64> {
        java::parse_long(self.text()?)
    }

    fn skip(&mut self, count: i32) {
        self.index += count;
    }
}

fn decode_akroz(position: &mut Position, sentence: &str) -> Result<()> {
    let (report, _) = sentence.split_once(';').context("missing attributes")?;
    let mut values = Values { values: report.split(',').collect(), index: 3 };

    let kind = java::parse_int(java::substring(sentence, 3, 5)?)?;
    match kind {
        0 | 1 => {
            let voltage = values.text()?;
            let battery = java::parse_int(java::substring(voltage, 0, 4)?)?;
            position.set(Position::KEY_BATTERY, battery as f64 * 0.01);
            let power = java::parse_int(java::substring_from(voltage, 4)?)?;
            position.set(Position::KEY_POWER, power as f64 * 0.01);
            if kind == 0 {
                position.set("serial", values.text()?);
                position.set(Position::KEY_VERSION_FW, values.text()?);
                position.set(Position::KEY_VERSION_HW, values.text()?);
                values.skip(5);
                position.set(Position::KEY_ICCID, values.text()?);
            } else {
                values.skip(3);
                position.set(Position::KEY_HOURS, values.long()?.wrapping_mul(60_000));
                position.set(Position::KEY_ODOMETER, values.long()?);
                position.set(Position::KEY_RPM, values.int()?);
                position.set(Position::KEY_COOLANT_TEMP, values.int()?);
                position.set("oilPressure", values.int()?);
                position.set(Position::KEY_FUEL_LEVEL, values.int()?);
                values.skip(3);
                position.set(Position::KEY_DRIVER_UNIQUE_ID, values.text()?);
            }
        }
        2 => {
            values.skip(8);
            position.set("tripTime", values.int()?);
            position.set("tripDistance", values.long()?);
            position.set(Position::KEY_FUEL_USED, values.long()? as f64 / 10.0);
        }
        _ => {
            position.set(Position::KEY_THROTTLE, values.int()?);
            position.set(Position::KEY_HOURS, values.long()?.wrapping_mul(60_000));
            position.set(Position::KEY_ODOMETER, values.long()?);
            position.set(Position::KEY_RPM, values.int()?);
            position.set(Position::KEY_COOLANT_TEMP, values.int()?);
            position.set("oilPressure", values.int()?);
            position.set(Position::KEY_FUEL_LEVEL, values.int()?);
            position.set(Position::KEY_FUEL_USED, values.long()? as f64 / 10.0);
            values.skip(1);
            position.set(Position::KEY_OBD_SPEED, values.int()?);
            position.set("engineTorque", values.int()?);
            values.skip(1);
            position.set("engineBrake", values.int()?);
            values.skip(3);
            position.set("cruiseControl", bits::check(values.int()?, 0));
            position.set("clutchState", bits::check(values.int()?, 6));
            position.set("parkingBrake", bits::check(values.int()?, 2));
            position.set("serviceBrake", bits::check(values.int()?, 3));
        }
    }

    Ok(())
}

/// Reads the `;KEY=value` part and confirms the message. Returns whether it named a known device.
fn decode_attributes(ctx: &mut Context, position: &mut Position, attributes: &str) -> Result<bool> {
    let mut unique_id = "";
    let mut session = None;
    let mut message_index = None;
    let mut index_first = true;

    for attribute in java::split(attributes, ";") {
        if let Some((key, value)) = attribute.split_once('=') {
            let digit = |index| java::char_at(value, index).map(|digit| digit as i32 - '0' as i32);
            match key.to_lowercase().as_str() {
                "id" => {
                    unique_id = value;
                    session = ctx.device_session(&[value])?;
                    if let Some(session) = &session {
                        position.set_device_id(session.device_id);
                    }
                    if message_index.is_none() {
                        index_first = false;
                    }
                }
                "io" => {
                    position.set(Position::KEY_IGNITION, bits::check(digit(0)?, 0));
                    position.set(Position::KEY_CHARGE, bits::check(digit(0)?, 1));
                    position.set(Position::KEY_OUTPUT, digit(1)?);
                    position.set(Position::KEY_INPUT, digit(2)?);
                }
                "ix" => position.set(format!("{}1", Position::PREFIX_IO), value),
                "ad" => position.set(format!("{}1", Position::PREFIX_ADC), java::parse_int(value)?),
                "sv" => position.set(Position::KEY_SATELLITES, java::parse_int(value)?),
                "bl" => position.set(Position::KEY_BATTERY, java::parse_int(value)? as f64 / 1000.0),
                "vo" => position.set(Position::KEY_ODOMETER, java::parse_long(value)?),
                key => position.set(key, value),
            }
        } else if attribute.starts_with('#') {
            message_index = Some(attribute);
        }
    }

    let Some(session) = session else { return Ok(false) };

    let response = match message_index {
        None => unique_id.to_owned(),
        Some(index) if index.starts_with("#IP") => format!(">SAK;ID={unique_id};{index}<"),
        Some(index) => {
            let response = if index_first {
                format!(">ACK;{index};ID={unique_id};")
            } else {
                format!(">ACK;ID={unique_id};{index};")
            };
            let model = ctx.session_model(&session);
            let lantrix = model.is_some_and(|model| model.to_uppercase().starts_with("LANTRIX"));
            let mut checked = ByteBuf::from(response.as_str());
            if !lantrix {
                checked.write_string("*");
            }
            format!("{response}*{:02X}<", checksum::xor(checked.as_slice()))
        }
    };
    ctx.write(response);

    Ok(true)
}

fleet_core::protocol_test!("taip", |pipeline, class, _args| match class {
    "TaipProtocolDecoder" => {
        pipeline.decoder(TaipDecoder);
    }
    other => panic!("{other}"),
});
