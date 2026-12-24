// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2012 - 2021 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("gps103")
        .data_commands(&[
            Command::TYPE_CUSTOM,
            Command::TYPE_POSITION_SINGLE,
            Command::TYPE_POSITION_PERIODIC,
            Command::TYPE_POSITION_STOP,
            Command::TYPE_ENGINE_STOP,
            Command::TYPE_ENGINE_RESUME,
            Command::TYPE_ALARM_ARM,
            Command::TYPE_ALARM_DISARM,
            Command::TYPE_REQUEST_PHOTO,
        ])
        .tcp(|pipeline, _config| {
            let delimiters = ["\r\n", "\n", ";", "*"];
            pipeline
                .frame(CharacterDelimiterFrameDecoder::new(MAX_FRAME_LENGTH_LARGE, &delimiters).keep_delimiter())
                .string_encoder()
                .string_decoder()
                .encoder(Gps103Encoder)
                .decoder(Gps103Decoder::default());
        })
        .udp(|pipeline, _config| {
            pipeline.string_encoder().string_decoder().encoder(Gps103Encoder).decoder(Gps103Decoder::default());
        })
}

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("imei:")
        .number("(d+),") // imei
        .expression("([^,]*),") // alarm
        .group_begin()
        .number("(dd)/?(dd)/?(dd) ?") // local date (yymmdd)
        .number("(dd):?(dd)(?:dd)?,") // local time (hhmmss)
        .or()
        .number("d*,")
        .group_end()
        .expression("([^,]+)?,") // rfid
        .group_begin()
        .text("L,")
        .group_begin()
        .text(",,")
        .number("(x+),,") // lac
        .number("(x+),,,") // cid
        .group_end_with("?")
        .or()
        .text("F,")
        .group_begin()
        .number("(dd)(dd)(dd)(?:.d+)?") // time utc (hhmmss)
        .or()
        .number("(?:d{1,5}.d+)?")
        .group_end()
        .text(",")
        .expression("([AV]),") // validity
        .expression("([NS]),")
        .optional()
        .number("(d+)(dd.d+),") // latitude (ddmm.mmmm)
        .expression("([NS]),")
        .optional()
        .expression("([EW]),")
        .optional()
        .number("(d+)(dd.d+),") // longitude (dddmm.mmmm)
        .expression("([EW])?,")
        .optional()
        .number("(d+.?d*)?")
        .optional() // speed
        .number(",(d+.?d*)?")
        .optional() // course
        .number(",(-?d+.?d*)?")
        .optional() // altitude
        .number(",([01])?")
        .optional() // ignition
        .number(",([01])?")
        .optional() // door
        .group_begin()
        .number(",(?:(d+.d+)%)?") // fuel 1
        .number(",(?:(d+.d+)%|d+)?") // fuel 2
        .group_end_with("?")
        .number(",([-+]?d+)?")
        .optional() // temperature
        .group_end()
        .any()
        .compile()
});

static PATTERN_OBD: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("imei:")
        .number("(d+),") // imei
        .expression("OBD,") // type
        .number("(dd)(dd)(dd)") // date (yymmdd)
        .number("(dd)(dd)(dd),") // time (hhmmss)
        .number("(d+)?,") // odometer
        .number("(d+.d+)?,") // fuel instant
        .number("(d+.d+)?,") // fuel average
        .number("(d+)?,") // hours
        .number("(d+),") // speed
        .number("(d+.?d*%),") // power load
        .number("(?:([-+]?d+)|[-+]?),") // temperature
        .number("(d+.?d*%),") // throttle
        .number("(d+),") // rpm
        .number("(d+.d+),") // battery
        .number("([^;]*)") // dtcs
        .any()
        .compile()
});

static PATTERN_ALT: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("imei:")
        .number("(d+),") // imei
        .expression("[^,]+,")
        .expression("(?:-+|(.+)),") // event
        .expression("(?:-+|(.+)),") // sensor id
        .expression("(?:-+|(.+)),") // sensor voltage
        .number("(dd)(dd)(dd),") // time (hhmmss)
        .number("(dd)(dd)(dd),") // date (ddmmyy)
        .number("(d+),") // rssi
        .number("(d),") // gps status
        .number("(-?d+.d+),") // latitude
        .number("(-?d+.d+),") // longitude
        .number("(d+),") // speed
        .number("(d+),") // course
        .number("(-?d+),") // altitude
        .number("(d+.d+),") // hdop
        .number("(d+),") // satellites
        .number("([01]),") // ignition
        .number("([01]),") // charge
        .expression("(?:-+|(.+))") // error
        .any()
        .compile()
});

static PATTERN_HANDSHAKE: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(r"imei:(\d+),"));

fn decode_alarm(value: &str) -> Option<&'static str> {
    if value.starts_with("T:") {
        return Some(Position::ALARM_TEMPERATURE);
    } else if value.starts_with("oil") {
        return Some(Position::ALARM_FUEL_LEAK);
    }
    Some(match value {
        "help me" => Position::ALARM_SOS,
        "low battery" => Position::ALARM_LOW_BATTERY,
        "stockade" => Position::ALARM_GEOFENCE,
        "move" => Position::ALARM_MOVEMENT,
        "speed" => Position::ALARM_OVERSPEED,
        "door alarm" => Position::ALARM_DOOR,
        "ac alarm" => Position::ALARM_POWER_CUT,
        "accident alarm" => Position::ALARM_ACCIDENT,
        "sensor alarm" => Position::ALARM_VIBRATION,
        "bonnet alarm" => Position::ALARM_BONNET,
        "footbrake alarm" => Position::ALARM_FOOT_BRAKE,
        "DTC" => Position::ALARM_FAULT,
        _ => return None,
    })
}

/// Minutes to subtract from local time to get UTC, between -12 and 12 hours.
fn local_offset(local_hours: i32, local_minutes: i32, utc_hours: &str, utc_minutes: &str) -> Result<i32> {
    let delta = (local_hours - java::parse_int(utc_hours)?) * 60 + local_minutes - java::parse_int(utc_minutes)?;
    Ok(if delta <= -12 * 60 {
        delta + 24 * 60
    } else if delta > 12 * 60 {
        delta - 24 * 60
    } else {
        delta
    })
}

#[derive(Default)]
struct Gps103Decoder {
    photo_packets: i32,
}

impl Gps103Decoder {
    fn decode_regular(&mut self, ctx: &mut Context, sentence: &str) -> Decoded {
        let mut parser = Parser::new(&PATTERN, sentence);
        if !parser.matches() {
            return Ok(None);
        }

        let imei = parser.next_str()?;
        let Some(session) = ctx.device_session(&[imei])? else { return Ok(None) };
        let mut position = ctx.new_position(&session);

        let alarm = parser.next_str()?;
        position.add_alarm(decode_alarm(alarm));
        if alarm == "help me" {
            ctx.write(format!("**,imei:{imei},E;"));
        } else if let Some(count) = alarm.strip_prefix("vt") {
            self.photo_packets = java::parse_int(count)?;
            ctx.new_media_buffer();
        } else if alarm == "acc on" {
            position.set(Position::KEY_IGNITION, true);
        } else if alarm == "acc off" {
            position.set(Position::KEY_IGNITION, false);
        } else if let Some(temperature) = alarm.strip_prefix("T:") {
            position.set(format!("{}1", Position::PREFIX_TEMP), java::parse_double(temperature)?);
        } else if let Some(fuel) = alarm.strip_prefix("oil ") {
            position.set(Position::KEY_FUEL, java::parse_double(fuel)?);
        } else if !position.has_attribute(Position::KEY_ALARM) && alarm != "tracker" {
            position.set(Position::KEY_EVENT, alarm);
        }

        let mut date_builder =
            DateBuilder::new().set_date(parser.next_int_or(0)?, parser.next_int_or(0)?, parser.next_int_or(0)?);

        let local_hours = parser.next_int_or(0)?;
        let local_minutes = parser.next_int_or(0)?;

        let rfid = parser.next();
        if alarm == "rfid" {
            position.set(Position::KEY_DRIVER_UNIQUE_ID, rfid);
        }

        if parser.has_next_n(2) {
            let config = ctx.config();
            position.set_network(Network::from(CellTower::new(
                config.get_i32(&keys::GEOLOCATION_MCC),
                config.get_i32(&keys::GEOLOCATION_MNC),
                parser.next_hex_int_or(0)?,
                parser.next_hex_int_or(0)? as i64,
            )));
        }

        if parser.has_next_any(20) {
            let utc_hours = parser.next();
            let utc_minutes = parser.next();

            date_builder = date_builder.set_time(local_hours, local_minutes, parser.next_int_or(0)?);

            if let (Some(utc_hours), Some(utc_minutes)) = (utc_hours, utc_minutes) {
                let delta_minutes = local_offset(local_hours, local_minutes, utc_hours, utc_minutes)?;
                date_builder = date_builder.add_minute(-delta_minutes);
            }

            position.set_time(date_builder.get_date());
            position.set_valid(parser.next_str()? == "A");
            position.set_latitude(parser.next_coordinate_as(CoordinateFormat::HemDegMinHem)?)?;
            position.set_longitude(parser.next_coordinate_as(CoordinateFormat::HemDegMinHem)?)?;
            position.set_speed(parser.next_double_or(0.0)?);
            position.set_course(parser.next_double_or(0.0)?);
            position.set_altitude(parser.next_double_or(0.0)?);

            position.set(Position::KEY_IGNITION, parser.next_int()?.map(|value| value == 1));
            position.set(Position::KEY_DOOR, parser.next_int()?.map(|value| value == 1));

            position.set("fuel1", parser.next_double()?);
            position.set("fuel2", parser.next_double()?);
            position.set(format!("{}1", Position::PREFIX_TEMP), parser.next_int()?);
        } else {
            ctx.last_location(&mut position, None);
        }

        Ok(Some(vec![position]))
    }

    fn decode_photo(&mut self, ctx: &mut Context, sentence: &str) -> Decoded {
        let imei = java::substring(sentence, 5, 5 + 15)?;
        let Some(session) = ctx.device_session(&[imei])? else { return Ok(None) };

        let end = java::len(sentence) - if sentence.ends_with(';') { 1 } else { 0 };
        let mut buf = ByteBuf::from(data::parse_hex(java::substring(sentence, 24, end)?)?);
        let index = buf.read_unsigned_short_le()?;
        buf.skip_bytes(2)?;
        let content = buf.read_bytes(buf.readable_bytes() - 2)?;
        ctx.append_media(&content)?;

        if index + 1 < self.photo_packets {
            return Ok(None);
        }

        let mut position = ctx.new_position(&session);
        ctx.last_location(&mut position, None);
        self.photo_packets = 0;
        position.set(Position::KEY_IMAGE, ctx.write_media_buffer(imei, "jpg")?);
        Ok(Some(vec![position]))
    }
}

fn decode_obd(ctx: &mut Context, sentence: &str) -> Decoded {
    let mut parser = Parser::new(&PATTERN_OBD, sentence);
    if !parser.matches() {
        return Ok(None);
    }

    let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };
    let mut position = ctx.new_position(&session);

    ctx.last_location(&mut position, parser.next_date_time()?);

    position.set(Position::KEY_ODOMETER, parser.next_int_or(0)?);
    parser.next_double_or(0.0)?; // instant fuel consumption
    position.set(Position::KEY_FUEL_CONSUMPTION, parser.next_double_or(0.0)?);
    position.set(Position::KEY_HOURS, parser.next_int()?.map(|hours| units::ms_from_hours(hours as i64)));
    position.set(Position::KEY_OBD_SPEED, parser.next_int_or(0)?);
    position.set(Position::KEY_ENGINE_LOAD, parser.next());
    position.set(Position::KEY_COOLANT_TEMP, parser.next_int()?);
    position.set(Position::KEY_THROTTLE, parser.next());
    position.set(Position::KEY_RPM, parser.next_int_or(0)?);
    position.set(Position::KEY_BATTERY, parser.next_double_or(0.0)?);
    position.set(Position::KEY_DTCS, parser.next_str()?.replace(',', " ").trim_matches(|c: char| c <= ' '));

    Ok(Some(vec![position]))
}

fn decode_alternative(ctx: &mut Context, sentence: &str) -> Decoded {
    let mut parser = Parser::new(&PATTERN_ALT, sentence);
    if !parser.matches() {
        return Ok(None);
    }

    let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };
    let mut position = ctx.new_position(&session);

    position.set(Position::KEY_EVENT, parser.next());
    position.set("sensorId", parser.next());
    position.set("sensorVoltage", parser.next_double()?);

    position.set_time(parser.next_date_time_as(DateTimeFormat::HmsDmy)?);

    position.set(Position::KEY_RSSI, parser.next_int()?);

    position.set_valid(parser.next_int_or(0)? > 0);
    position.set_latitude(parser.next_double_or(0.0)?)?;
    position.set_longitude(parser.next_double_or(0.0)?)?;
    position.set_speed(units::knots_from_kph(parser.next_int_or(0)? as f64));
    position.set_course(parser.next_int_or(0)? as f64);
    position.set_altitude(parser.next_int_or(0)? as f64);

    position.set(Position::KEY_HDOP, parser.next_double()?);
    position.set(Position::KEY_SATELLITES, parser.next_int()?);
    position.set(Position::KEY_IGNITION, parser.next_int_or(0)? > 0);
    position.set(Position::KEY_CHARGE, parser.next_int_or(0)? > 0);
    position.set("error", parser.next());

    Ok(Some(vec![position]))
}

impl ProtocolDecoder for Gps103Decoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let text = message.into_text()?;
        let mut sentence = text.as_str();

        if sentence.contains("imei:") && java::len(sentence) <= 30 {
            if ctx.has_channel() {
                ctx.write("LOAD");
                let mut parser = Parser::new(&PATTERN_HANDSHAKE, sentence);
                if parser.find() {
                    ctx.device_session(&[parser.next_str()?])?;
                }
            }
            return Ok(None);
        }

        if sentence.starts_with(|c: char| c.is_ascii_digit()) {
            ctx.write("ON");
            let Some(start) = sentence.find("imei:") else { return Ok(None) };
            sentence = sentence.split_at(start).1;
        }

        let content = java::substring_from(sentence, 21).unwrap_or_default();
        if content.starts_with("vr") {
            self.decode_photo(ctx, sentence)
        } else if content.starts_with("OBD") {
            decode_obd(ctx, sentence)
        } else if sentence.ends_with('*') {
            decode_alternative(ctx, sentence)
        } else {
            self.decode_regular(ctx, sentence)
        }
    }
}

struct Gps103Encoder;

fn format_frequency(frequency: i64) -> String {
    if frequency / 60 / 60 > 0 {
        format!("{:02}h", frequency / 60 / 60)
    } else if frequency / 60 > 0 {
        format!("{:02}m", frequency / 60)
    } else {
        format!("{frequency:02}s")
    }
}

impl ProtocolEncoder for Gps103Encoder {
    fn encode(&mut self, ctx: &mut Context, command: &mut Command) -> Result<Option<Message>> {
        let content = match command.kind.as_str() {
            Command::TYPE_CUSTOM => command.text(Command::KEY_DATA),
            Command::TYPE_POSITION_STOP => "D".to_owned(),
            Command::TYPE_POSITION_SINGLE => "B".to_owned(),
            Command::TYPE_POSITION_PERIODIC => {
                let frequency = command.attributes.get(Command::KEY_FREQUENCY).filter(|value| value.is_number());
                let frequency = frequency.and_then(Value::as_i64).context("command has no frequency")?;
                format!("C,{}", format_frequency(frequency))
            }
            Command::TYPE_ENGINE_STOP => "J".to_owned(),
            Command::TYPE_ENGINE_RESUME => "K".to_owned(),
            Command::TYPE_ALARM_ARM => "L".to_owned(),
            Command::TYPE_ALARM_DISARM => "M".to_owned(),
            Command::TYPE_REQUEST_PHOTO => "160".to_owned(),
            _ => return Ok(None),
        };
        Ok(Some(format!("**,imei:{},{content}", ctx.unique_id(command.device_id)?).into()))
    }
}

fleet_core::protocol_test!("gps103", |pipeline, class, _args| match class {
    "Gps103ProtocolDecoder" => {
        pipeline.decoder(Gps103Decoder::default());
    }
    "Gps103ProtocolEncoder" => {
        pipeline.encoder(Gps103Encoder);
    }
    other => panic!("{other}"),
});
