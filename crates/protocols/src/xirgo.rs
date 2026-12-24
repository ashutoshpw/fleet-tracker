// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2015 - 2020 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("xirgo")
        .data_commands(&[Command::TYPE_OUTPUT_CONTROL])
        .tcp(|pipeline, config| {
            pipeline
                .frame(CharacterDelimiterFrameDecoder::new(MAX_FRAME_LENGTH, &["##"]))
                .string_encoder()
                .string_decoder()
                .encoder(XirgoEncoder)
                .decoder(XirgoDecoder::new(config));
        })
        .udp(|pipeline, config| {
            pipeline.string_encoder().string_decoder().encoder(XirgoEncoder).decoder(XirgoDecoder::new(config));
        })
}

static PATTERN_OLD: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("$$")
        .number("(d+),") // imei
        .number("(d+),") // event
        .number("(dddd)/(dd)/(dd),") // date (yyyy/mm/dd)
        .number("(dd):(dd):(dd),") // time (hh:mm:ss)
        .number("(-?d+.?d*),") // latitude
        .number("(-?d+.?d*),") // longitude
        .number("(-?d+.?d*),") // altitude
        .number("(d+.?d*),") // speed
        .number("(d+.?d*),") // course
        .number("(d+),") // satellites
        .number("(d+.?d*),") // hdop
        .number("(d+.d+),") // battery
        .number("(d+),") // gsm
        .number("(d+.?d*),") // odometer
        .number("(d+),") // gps
        .any()
        .compile()
});

static PATTERN_NEW: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("$$")
        .number("(d+),") // imei
        .number("(d+),") // event
        .number("(dddd)/(dd)/(dd),") // date (yyyy/mm/dd)
        .number("(dd):(dd):(dd),") // time (hh:mm:ss)
        .number("(-?d+.?d*),") // latitude
        .number("(-?d+.?d*),") // longitude
        .number("(-?d+.?d*),") // altitude
        .number("(d+.?d*),") // speed
        .number("d+.?d*,") // acceleration
        .number("d+.?d*,") // deceleration
        .number("d+,")
        .number("(d+.?d*),") // course
        .number("(d+),") // satellites
        .number("(d+.?d*),") // hdop
        .number("(d+.?d*),") // odometer
        .number("(d+.?d*),") // fuel consumption
        .number("(d+.d+),") // battery
        .number("(d+),") // gsm
        .number("(d+),") // gps
        .group_begin()
        .number("d,") // reset mode
        .expression("([01])") // input 1
        .expression("([01])") // input 2
        .expression("([01])") // input 3
        .expression("([01]),") // output 1
        .number("(d+.?d*),") // adc 1
        .number("(d+.?d*),") // fuel level
        .number("d+,") // engine load
        .number("(d+),") // engine hours
        .number("(d+),") // oil pressure
        .number("(d+),") // oil level
        .number("(-?d+),") // oil temperature
        .number("(d+),") // coolant pressure
        .number("(d+),") // coolant level
        .number("(-?d+)") // coolant temperature
        .group_end_with("?")
        .any()
        .compile()
});

static PATTERN_ACK: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(r"\$\$\d+,(\d+),.*,(\d+)##"));

fn decode_event(position: &mut Position, event: i32) {
    position.set(Position::KEY_EVENT, event);

    match event {
        4001 | 4003 | 6011 | 6013 => position.set(Position::KEY_IGNITION, true),
        4002 | 4004 | 6012 | 6014 => position.set(Position::KEY_IGNITION, false),
        4005 => position.set(Position::KEY_CHARGE, false),
        6002 => position.add_alarm(Position::ALARM_OVERSPEED),
        6006 => position.add_alarm(Position::ALARM_ACCELERATION),
        6007 => position.add_alarm(Position::ALARM_BRAKING),
        6008 => position.add_alarm(Position::ALARM_LOW_POWER),
        6009 => position.add_alarm(Position::ALARM_POWER_CUT),
        6010 => position.add_alarm(Position::ALARM_POWER_RESTORED),
        6016 => position.add_alarm(Position::ALARM_IDLE),
        6017 => position.add_alarm(Position::ALARM_TOW),
        6030 | 6071 => position.set(Position::KEY_MOTION, true),
        6031 => position.set(Position::KEY_MOTION, false),
        6032 => position.add_alarm(Position::ALARM_PARKING),
        6090 => position.add_alarm(Position::ALARM_REMOVING),
        6091 => position.add_alarm(Position::ALARM_LOW_BATTERY),
        _ => {}
    }
}

struct XirgoDecoder {
    new_format: Option<bool>,
    form: Option<String>,
}

impl XirgoDecoder {
    fn new(config: &Config) -> Self {
        Self { new_format: None, form: config.get_string(&keys::PROTOCOL_FORM.with_prefix("xirgo")) }
    }

    fn decode_fixed(&mut self, ctx: &mut Context, sentence: &str) -> Decoded {
        let mut parser =
            Parser::new(if self.new_format == Some(false) { &PATTERN_OLD } else { &PATTERN_NEW }, sentence);
        let mut matches = parser.matches();
        let new_format = match self.new_format {
            Some(new_format) => new_format,
            None if matches => true,
            None => {
                parser = Parser::new(&PATTERN_OLD, sentence);
                matches = parser.matches();
                false
            }
        };
        if !matches {
            return Ok(None);
        }
        self.new_format = Some(new_format);

        let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };
        let mut position = ctx.new_position(&session);

        decode_event(&mut position, parser.next_int_or(0)?);

        position.set_time(parser.next_date_time()?);

        position.set_latitude(parser.next_double_or(0.0)?)?;
        position.set_longitude(parser.next_double_or(0.0)?)?;
        position.set_altitude(parser.next_double_or(0.0)?);
        position.set_speed(units::knots_from_mph(parser.next_double_or(0.0)?));
        position.set_course(parser.next_double_or(0.0)?);

        position.set(Position::KEY_SATELLITES, parser.next_int()?);
        position.set(Position::KEY_HDOP, parser.next_double()?);

        if new_format {
            position.set(Position::KEY_ODOMETER, units::meters_from_miles(parser.next_double_or(0.0)?));
            position.set(Position::KEY_FUEL_CONSUMPTION, parser.next());
        }

        position.set(Position::KEY_BATTERY, parser.next_double_or(0.0)?);
        position.set(Position::KEY_RSSI, parser.next_double()?);

        if !new_format {
            position.set(Position::KEY_ODOMETER, units::meters_from_miles(parser.next_double_or(0.0)?));
        }

        position.set_valid(parser.next_int_or(0)? == 1);

        if new_format && parser.has_next_n(13) {
            position.set(format!("{}1", Position::PREFIX_IN), parser.next_int()?);
            position.set(format!("{}2", Position::PREFIX_IN), parser.next_int()?);
            position.set(format!("{}3", Position::PREFIX_IN), parser.next_int()?);
            position.set(format!("{}1", Position::PREFIX_OUT), parser.next_int()?);
            position.set(format!("{}1", Position::PREFIX_ADC), parser.next_double()?);
            position.set(Position::KEY_FUEL, parser.next_double()?);
            position.set(Position::KEY_HOURS, units::ms_from_hours(parser.next_int_or(0)? as i64));
            position.set("oilPressure", parser.next_int()?);
            position.set("oilLevel", parser.next_int()?);
            position.set("oilTemp", parser.next_int()?);
            position.set("coolantPressure", parser.next_int()?);
            position.set("coolantLevel", parser.next_int()?);
            position.set("coolantTemp", parser.next_int()?);
        }

        Ok(Some(vec![position]))
    }
}

/// Reads a message whose fields are listed in the configuration, such as `UID,EV,D,T,LT,LN`.
fn decode_custom(ctx: &mut Context, form: &str, sentence: &str) -> Decoded {
    let keys = java::split(form, ",");
    let content = sentence.replace("$$", "").replace("##", "");
    let values = java::split(&content, ",");

    if values.len() < keys.len() {
        return Ok(None);
    }

    let mut position = Position::new(ctx.protocol());
    let mut date_builder = DateBuilder::new();

    for (key, value) in keys.into_iter().zip(values) {
        match key {
            "UID" | "IM" => {
                if let Some(session) = ctx.device_session(&[value])? {
                    position.set_device_id(session.device_id);
                }
            }
            "EV" => decode_event(&mut position, java::parse_int(value)?),
            "D" => {
                let date = java::split(value, "/");
                date_builder = date_builder
                    .set_month(java::parse_int(java::at(&date, 0)?)?)
                    .set_day(java::parse_int(java::at(&date, 1)?)?)
                    .set_year(java::parse_int(java::at(&date, 2)?)?);
            }
            "T" => {
                let time = java::split(value, ":");
                date_builder = date_builder
                    .set_hour(java::parse_int(java::at(&time, 0)?)?)
                    .set_minute(java::parse_int(java::at(&time, 1)?)?)
                    .set_second(java::parse_int(java::at(&time, 2)?)?);
            }
            "LT" => position.set_latitude(java::parse_double(value)?)?,
            "LN" => position.set_longitude(java::parse_double(value)?)?,
            "AL" => position.set_altitude(java::parse_int(value)? as f64),
            "GSPT" => position.set_speed(units::knots_from_kph(java::parse_double(value)?)),
            "HD" => position.set_course(if value.contains('.') {
                java::parse_double(value)?
            } else {
                java::parse_int(value)? as f64 / 10.0
            }),
            "SV" => position.set(Position::KEY_SATELLITES, java::parse_int(value)?),
            "BV" => position.set(Position::KEY_BATTERY, java::parse_double(value)?),
            "CQ" => position.set(Position::KEY_RSSI, java::parse_int(value)?),
            "MI" => position.set(Position::KEY_ODOMETER, java::parse_int(value)?),
            "GS" => position.set_valid(java::parse_int(value)? == 3),
            "SI" => position.set(Position::KEY_ICCID, value),
            "IG" => {
                let ignition = java::parse_int(value)?;
                if ignition > 0 {
                    position.set(Position::KEY_IGNITION, ignition == 1);
                }
            }
            "OT" => position.set(Position::KEY_OUTPUT, java::parse_int(value)?),
            _ => {}
        }
    }

    position.set_time(date_builder.get_date());

    Ok((position.device_id > 0).then(|| vec![position]))
}

impl ProtocolDecoder for XirgoDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let sentence = message.into_text()?;

        if ctx.channel().is_some_and(|channel| channel.datagram) {
            let mut parser = Parser::new(&PATTERN_ACK, &sentence);
            if parser.matches() {
                ctx.write(format!("!UDP_ACK,{},{}", parser.next_str()?, parser.next_str()?));
            }
        }

        match &self.form {
            Some(form) => decode_custom(ctx, form, &sentence),
            None => self.decode_fixed(ctx, &sentence),
        }
    }

    fn configure(&mut self, setting: &str, value: &Value) -> Result<()> {
        match setting {
            "setForm" => self.form = value.as_str().map(str::to_owned),
            _ => bail!("no setting {setting}"),
        }
        Ok(())
    }
}

struct XirgoEncoder;

impl ProtocolEncoder for XirgoEncoder {
    fn encode(&mut self, _ctx: &mut Context, command: &mut Command) -> Result<Option<Message>> {
        Ok(match command.kind.as_str() {
            Command::TYPE_OUTPUT_CONTROL => {
                let output = command.get_i32(Command::KEY_DATA)?.wrapping_add(1);
                Some(format!("+XT:7005,{output},1").into())
            }
            _ => None,
        })
    }
}

fleet_core::protocol_test!("xirgo", |pipeline, class, _args| match class {
    "XirgoProtocolDecoder" => {
        pipeline.decoder(XirgoDecoder::new(&Config::new()));
    }
    "XirgoProtocolEncoder" => {
        pipeline.encoder(XirgoEncoder);
    }
    other => panic!("{other}"),
});
