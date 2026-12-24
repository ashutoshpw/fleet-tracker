// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2013 - 2020 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("globalsat")
        .data_commands(&[Command::TYPE_CUSTOM, Command::TYPE_ALARM_DISMISS, Command::TYPE_OUTPUT_CONTROL])
        .tcp(|pipeline, config| {
            pipeline
                .frame(CharacterDelimiterFrameDecoder::new(MAX_FRAME_LENGTH, &["!\r\n", "!"]))
                .string_encoder()
                .string_decoder()
                .encoder(GlobalSatEncoder)
                .decoder(GlobalSatDecoder::new(config, "globalsat"));
        })
}

struct GlobalSatEncoder;

impl ProtocolEncoder for GlobalSatEncoder {
    fn encode(&mut self, ctx: &mut Context, command: &mut Command) -> Result<Option<Message>> {
        let content = match command.kind.as_str() {
            Command::TYPE_CUSTOM => command.text(Command::KEY_DATA),
            Command::TYPE_ALARM_DISMISS => "Na".to_owned(),
            Command::TYPE_OUTPUT_CONTROL => {
                format!("Lo({},{})", command.text(Command::KEY_INDEX), command.text(Command::KEY_DATA))
            }
            _ => return Ok(None),
        };
        let text = format!("GSC,{},{content}", ctx.unique_id(command.device_id)?);
        // Java's checksum counts a character outside ASCII as `?`.
        let checksum = checksum::xor(ByteBuf::from(text.as_str()).as_slice());
        Ok(Some(format!("{text}*{checksum:02X}!").into()))
    }
}

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("$")
        .number("(d+),") // imei
        .number("d+,") // mode
        .number("(d+),") // fix
        .number("(dd)(dd)(dd),") // date (ddmmyy)
        .number("(dd)(dd)(dd),") // time (hhmmss)
        .expression("([EW])")
        .number("(ddd)(dd.d+),") // longitude (dddmm.mmmm)
        .expression("([NS])")
        .number("(dd)(dd.d+),") // latitude (ddmm.mmmm)
        .number("(d+.?d*),") // altitude
        .number("(d+.?d*),") // speed
        .number("(d+.?d*)?,") // course
        .number("(d+)[,*]") // satellites
        .number("(d+.?d*)") // hdop
        .compile()
});

struct GlobalSatDecoder {
    format0: String,
    format1: String,
}

impl GlobalSatDecoder {
    fn new(config: &Config, protocol: &str) -> Self {
        let format = |key: &fleet_core::config::Key| config.get_string(&key.with_prefix(protocol)).unwrap_or_default();
        Self { format0: format(&keys::PROTOCOL_FORMAT_0), format1: format(&keys::PROTOCOL_FORMAT_1) }
    }

    fn decode_original(&self, ctx: &mut Context, sentence: &str) -> Decoded {
        ctx.write("ACK\r");

        let format = if sentence.starts_with("GSr") || sentence.starts_with("GSb") {
            &self.format0
        } else if sentence.starts_with("GSh") {
            &self.format1
        } else {
            return Ok(None);
        };

        // Check that message contains required parameters
        if !format.contains('B')
            || !format.contains('S')
            || !format.contains(['1', '2', '3'])
            || !format.contains(['6', '7', '8'])
        {
            return Ok(None);
        }

        let (format, sentence) = match format.split_once('*') {
            Some((format, _)) => (format, sentence.split_once('*').context("missing checksum")?.0),
            None => (format.as_str(), sentence),
        };
        let values = java::split(sentence, ",");

        let mut position = Position::new(ctx.protocol());

        let mut cell_tower = CellTower::default();

        let mut value_index = 1;
        for field in format.chars() {
            let Some(value) = values.get(value_index) else { break };
            let value = value.replace('"', "");
            let value = value.as_str();

            match field {
                'S' => {
                    let Some(session) = ctx.device_session(&[value])? else { return Ok(None) };
                    position.set_device_id(session.device_id);
                }
                'A' => position.set_valid(!value.is_empty() && java::parse_int(value)? != 1),
                'B' => {
                    let builder = DateBuilder::new()
                        .set_day(java::parse_int(java::substring(value, 0, 2)?)?)
                        .set_month(java::parse_int(java::substring(value, 2, 4)?)?)
                        .set_year(java::parse_int(java::substring_from(value, 4)?)?);
                    value_index += 1;
                    let value = values.get(value_index).context("missing time")?;
                    let builder = builder
                        .set_hour(java::parse_int(java::substring(value, 0, 2)?)?)
                        .set_minute(java::parse_int(java::substring(value, 2, 4)?)?)
                        .set_second(java::parse_int(java::substring_from(value, 4)?)?);
                    position.set_time(builder.get_date());
                }
                'C' => value_index += 1,
                '1' => {
                    let longitude = java::parse_double(java::substring_from(value, 1)?)?;
                    position.set_longitude(if value.starts_with('W') { -longitude } else { longitude })?;
                }
                '2' => {
                    let mut longitude = java::parse_double(java::substring_from(value, 4)?)? / 60.0;
                    longitude += java::parse_int(java::substring(value, 1, 4)?)? as f64;
                    position.set_longitude(if value.starts_with('W') { -longitude } else { longitude })?;
                }
                '3' => position.set_longitude(java::parse_double(value)? / 1000000.0)?,
                '6' => {
                    let latitude = java::parse_double(java::substring_from(value, 1)?)?;
                    position.set_latitude(if value.starts_with('S') { -latitude } else { latitude })?;
                }
                '7' => {
                    let mut latitude = java::parse_double(java::substring_from(value, 3)?)? / 60.0;
                    latitude += java::parse_int(java::substring(value, 1, 3)?)? as f64;
                    position.set_latitude(if value.starts_with('S') { -latitude } else { latitude })?;
                }
                '8' => position.set_latitude(java::parse_double(value)? / 1000000.0)?,
                'G' => position.set_altitude(java::parse_double(value)?),
                'H' => position.set_speed(java::parse_double(value)?),
                'I' => position.set_speed(units::knots_from_kph(java::parse_double(value)?)),
                'J' => position.set_speed(units::knots_from_mph(java::parse_double(value)?)),
                'K' => position.set_course(java::parse_double(value)?),
                'L' => position.set(Position::KEY_SATELLITES, java::parse_int(value)?),
                'P' => {
                    if java::len(value) == 4 {
                        position.add_alarm(decode_alarm(java::parse_int_radix(value, 16)?));
                    }
                }
                'Z' => position.set("geofence", value),
                'Y' => {
                    let io = java::parse_int_radix(value, 16)?;
                    position.set(format!("{}1", Position::PREFIX_IN), bits::check(io, 1));
                    position.set(Position::KEY_MOTION, bits::check(io, 7));
                    position.set(format!("{}1", Position::PREFIX_OUT), bits::check(io, 9));
                    position.set(Position::KEY_IGNITION, bits::check(io, 13));
                    position.set(Position::KEY_CHARGE, bits::check(io, 15));
                }
                'c' => cell_tower.set_signal_strength(java::parse_int(value)?),
                'm' => position.set(Position::KEY_POWER, decode_voltage(value)?),
                'n' | 'N' => position.set(Position::KEY_BATTERY, decode_voltage(value)?),
                't' => cell_tower.mobile_country_code = Some(java::parse_int(value)?),
                'u' => cell_tower.mobile_network_code = Some(java::parse_int(value)?),
                'v' => cell_tower.location_area_code = Some(java::parse_int_radix(value, 16)?),
                'w' => cell_tower.cell_id = Some(java::parse_long_radix(value, 16)?),
                _ => {} // Unsupported
            }

            value_index += 1;
        }

        if cell_tower.cell_id.is_some() {
            position.set_network(Network::from(cell_tower));
        }

        Ok(Some(vec![position]))
    }
}

fn decode_voltage(value: &str) -> Result<Option<f64>> {
    if let Some(number) = value.strip_suffix("mV") {
        Ok(Some(java::parse_int(number)? as f64 / 1000.0))
    } else if let Some(number) = value.strip_suffix('V') {
        java::parse_double(number).map(Some)
    } else {
        Ok(None)
    }
}

fn decode_alarm(value: i32) -> Option<&'static str> {
    if bits::check(value, 0) {
        return Some(Position::ALARM_SOS);
    }
    if bits::check(value, 3) || bits::check(value, 4) {
        return Some(Position::ALARM_GEOFENCE);
    }
    if bits::check(value, 5) {
        return Some(Position::ALARM_OVERSPEED);
    }
    if bits::check(value, 6) {
        return Some(Position::ALARM_POWER_CUT);
    }
    if bits::check(value, 7) {
        return Some(Position::ALARM_LOW_POWER);
    }
    None
}

fn decode_alternative(ctx: &mut Context, sentence: &str) -> Decoded {
    let mut parser = Parser::new(&PATTERN, sentence);
    if !parser.matches() {
        return Ok(None);
    }

    let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };
    let mut position = ctx.new_position(&session);

    position.set_valid(parser.next_str()? != "1");
    position.set_time(parser.next_date_time_as(DateTimeFormat::DmyHms)?);
    position.set_longitude(parser.next_coordinate_as(CoordinateFormat::HemDegMin)?)?;
    position.set_latitude(parser.next_coordinate_as(CoordinateFormat::HemDegMin)?)?;
    position.set_altitude(parser.next_double_or(0.0)?);
    position.set_speed(parser.next_double_or(0.0)?);
    position.set_course(parser.next_double_or(0.0)?);

    position.set(Position::KEY_SATELLITES, parser.next_int_or(0)?);
    position.set(Position::KEY_HDOP, parser.next_double()?);

    Ok(Some(vec![position]))
}

impl ProtocolDecoder for GlobalSatDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let sentence = message.into_text()?;

        if sentence.starts_with("GS") {
            self.decode_original(ctx, &sentence)
        } else if sentence.starts_with('$') {
            decode_alternative(ctx, &sentence)
        } else {
            Ok(None)
        }
    }

    fn configure(&mut self, setting: &str, value: &Value) -> Result<()> {
        let format = value.as_str().context("format is not text")?.to_owned();
        match setting {
            "setFormat0" => self.format0 = format,
            "setFormat1" => self.format1 = format,
            _ => bail!("no setting {setting}"),
        }
        Ok(())
    }
}

fleet_core::protocol_test!("globalsat", |pipeline, class, _args| match class {
    "GlobalSatProtocolDecoder" => {
        pipeline.decoder(GlobalSatDecoder::new(&Config::new(), "globalsat"));
    }
    "GlobalSatProtocolEncoder" => {
        pipeline.encoder(GlobalSatEncoder);
    }
    other => panic!("{other}"),
});
