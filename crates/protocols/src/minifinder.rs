// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2014 - 2022 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::model::Value as AttributeValue;
use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("minifinder")
        .data_commands(&[
            Command::TYPE_SET_TIMEZONE,
            Command::TYPE_VOICE_MONITORING,
            Command::TYPE_ALARM_SPEED,
            Command::TYPE_ALARM_GEOFENCE,
            Command::TYPE_ALARM_VIBRATION,
            Command::TYPE_SET_AGPS,
            Command::TYPE_ALARM_FALL,
            Command::TYPE_MODE_POWER_SAVING,
            Command::TYPE_MODE_DEEP_SLEEP,
            Command::TYPE_SOS_NUMBER,
            Command::TYPE_SET_INDICATOR,
        ])
        .tcp(|pipeline, _config| {
            pipeline
                .frame(CharacterDelimiterFrameDecoder::new(MAX_FRAME_LENGTH, &[";\0", ";"]))
                .string_encoder()
                .string_decoder()
                .encoder(MiniFinderEncoder)
                .decoder(MiniFinderDecoder);
        })
}

fn add_fix(builder: PatternBuilder) -> PatternBuilder {
    builder
        .number("(d+)/(d+)/(d+),") // date (dd/mm/yy)
        .number("(d+):(d+):(d+),") // time (hh:mm:ss)
        .number("(-?d+.d+),") // latitude
        .number("(-?d+.d+),") // longitude
}

fn add_state(builder: PatternBuilder) -> PatternBuilder {
    builder
        .number("(d+.?d*),") // speed (km/h)
        .number("(d+.?d*),") // course
        .number("(x+),") // flags
        .number("(-?d+.d+),") // altitude (meters)
        .number("(d+),") // battery (percentage)
}

static PATTERN_A: LazyLock<Pattern> = LazyLock::new(|| {
    add_fix(PatternBuilder::new().text("!A,")).any().compile() // unknown 3 fields
});

static PATTERN_C: LazyLock<Pattern> = LazyLock::new(|| {
    add_state(add_fix(PatternBuilder::new().text("!C,"))).any().compile() // unknown 3 fields
});

static PATTERN_BD: LazyLock<Pattern> = LazyLock::new(|| {
    add_state(add_fix(PatternBuilder::new().expression("![BD],"))) // B - buffered, D - live
        .number("(d+),") // satellites in use
        .number("(d+),") // satellites in view
        .number("(d+.?d*)") // hdop
        .compile()
});

/// Java `sentence.matches("![345A-D],.*")`, where the dot stops at line breaks.
fn is_report(sentence: &str) -> bool {
    matches!(sentence.as_bytes(), [b'!', b'3'..=b'5' | b'A'..=b'D', b',', ..])
        && !sentence.contains(['\n', '\r', '\u{85}', '\u{2028}', '\u{2029}'])
}

fn decode_fix(position: &mut Position, parser: &mut Parser) -> Result<()> {
    position.set_time(parser.next_date_time_as(DateTimeFormat::DmyHms)?);
    position.set_latitude(parser.next_double_or(0.0)?)?;
    position.set_longitude(parser.next_double_or(0.0)?)
}

fn decode_flags(position: &mut Position, flags: i32) {
    position.set_valid(bits::to(flags, 2) > 0);
    if bits::check(flags, 1) {
        position.set(Position::KEY_APPROXIMATE, true);
    }

    if bits::check(flags, 2) {
        position.add_alarm(Position::ALARM_FAULT);
    }
    if bits::check(flags, 6) {
        position.add_alarm(Position::ALARM_SOS);
    }
    if bits::check(flags, 7) {
        position.add_alarm(Position::ALARM_OVERSPEED);
    }
    if bits::check(flags, 8) {
        position.add_alarm(Position::ALARM_FALL_DOWN);
    }
    if bits::check(flags, 9) || bits::check(flags, 10) || bits::check(flags, 11) {
        position.add_alarm(Position::ALARM_GEOFENCE);
    }
    if bits::check(flags, 12) {
        position.add_alarm(Position::ALARM_LOW_BATTERY);
    }
    if bits::check(flags, 15) || bits::check(flags, 14) {
        position.add_alarm(Position::ALARM_MOVEMENT);
    }

    position.set(Position::KEY_RSSI, bits::between(flags, 16, 21));
    position.set(Position::KEY_CHARGE, bits::check(flags, 22));
}

fn decode_state(position: &mut Position, parser: &mut Parser) -> Result<()> {
    position.set_speed(units::knots_from_kph(parser.next_double_or(0.0)?));

    let course = parser.next_double_or(0.0)?;
    position.set_course(if course > 360.0 { 0.0 } else { course });

    decode_flags(position, parser.next_hex_int_or(0)?);

    position.set_altitude(parser.next_double_or(0.0)?);

    position.set(Position::KEY_BATTERY_LEVEL, parser.next_int_or(0)?);
    Ok(())
}

struct MiniFinderDecoder;

impl ProtocolDecoder for MiniFinderDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let sentence = message.into_text()?;

        if let Some(rest) = sentence.strip_prefix("!1,") {
            let id = rest.split_once(',').map_or(rest, |(id, _)| id);
            ctx.device_session(&[id])?;
            return Ok(None);
        }

        let Some(session) = ctx.existing_session()? else { return Ok(None) };
        if !is_report(&sentence) {
            return Ok(None);
        }

        let mut position = ctx.new_position(&session);

        let kind = java::substring(&sentence, 1, 2)?;
        position.set(Position::KEY_TYPE, kind);

        match kind {
            "3" => {
                ctx.last_location(&mut position, None);

                position.set(Position::KEY_RESULT, java::substring_from(&sentence, 3)?);
            }
            "4" => {
                let values = java::split(&sentence, ",");

                ctx.last_location(&mut position, None);

                for i in 1..=3 {
                    position.set(format!("phone{i}"), java::at(&values, i + 1)?);
                }
            }
            "5" => {
                let values = java::split(&sentence, ",");

                ctx.last_location(&mut position, None);

                position.set(Position::KEY_RSSI, java::parse_int(java::at(&values, 1)?)?);
                if values.len() >= 4 {
                    position.set(Position::KEY_BATTERY_LEVEL, java::parse_int(java::at(&values, 3)?)?);
                }
            }
            "B" | "D" => {
                let mut parser = Parser::new(&PATTERN_BD, &sentence);
                if !parser.matches() {
                    return Ok(None);
                }

                decode_fix(&mut position, &mut parser)?;
                decode_state(&mut position, &mut parser)?;

                position.set(Position::KEY_SATELLITES, parser.next_int_or(0)?);
                position.set(Position::KEY_SATELLITES_VISIBLE, parser.next_int_or(0)?);
                position.set(Position::KEY_HDOP, parser.next_double_or(0.0)?);
            }
            "C" => {
                let mut parser = Parser::new(&PATTERN_C, &sentence);
                if !parser.matches() {
                    return Ok(None);
                }

                decode_fix(&mut position, &mut parser)?;
                decode_state(&mut position, &mut parser)?;
            }
            "A" => {
                let mut parser = Parser::new(&PATTERN_A, &sentence);
                if !parser.matches() {
                    return Ok(None);
                }

                decode_fix(&mut position, &mut parser)?;
            }
            _ => return Ok(None),
        }

        Ok(Some(vec![position]))
    }
}

struct MiniFinderEncoder;

fn enable_flag(command: &Command) -> Result<&'static str> {
    match command.attributes.get(Command::KEY_ENABLE) {
        Some(AttributeValue::Bool(true)) => Ok("1"),
        Some(AttributeValue::Bool(false)) => Ok("0"),
        _ => bail!("{} is not true or false", Command::KEY_ENABLE),
    }
}

fn timezone_hours(command: &Command) -> Result<String> {
    let zone = command.attributes.get(Command::KEY_TIMEZONE).and_then(AttributeValue::as_str);
    let hours = TimeZone::get(zone.context("missing time zone")?).raw_offset() / 3600000;
    Ok(format!("{hours:+03}"))
}

fn contact_letter(command: &Command) -> Result<String> {
    let index = command.attributes.get(Command::KEY_INDEX).filter(|index| index.is_number());
    let index = index.context("missing index")?;
    Ok(match index.as_i32() {
        Some(0) => "A".to_owned(),
        Some(1) => "B".to_owned(),
        Some(2) => "C".to_owned(),
        _ => index.to_string(),
    })
}

impl ProtocolEncoder for MiniFinderEncoder {
    fn encode(&mut self, ctx: &mut Context, command: &mut Command) -> Result<Option<Message>> {
        ctx.init_device_password(command, "123456");
        let password = command.text(Command::KEY_DEVICE_PASSWORD);

        let content = match command.kind.as_str() {
            Command::TYPE_SET_TIMEZONE => format!("L{}", timezone_hours(command)?),
            Command::TYPE_VOICE_MONITORING => format!("P{}", enable_flag(command)?),
            Command::TYPE_ALARM_SPEED => format!("J1{}", command.text(Command::KEY_DATA)),
            Command::TYPE_ALARM_GEOFENCE => format!("R1{}", command.text(Command::KEY_RADIUS)),
            Command::TYPE_ALARM_VIBRATION => format!("W1,{}", command.text(Command::KEY_DATA)),
            Command::TYPE_SET_AGPS => format!("AGPS{}", enable_flag(command)?),
            Command::TYPE_ALARM_FALL => format!("F{}", enable_flag(command)?),
            Command::TYPE_MODE_POWER_SAVING => format!("SP{}", enable_flag(command)?),
            Command::TYPE_MODE_DEEP_SLEEP => format!("DS{}", enable_flag(command)?),
            Command::TYPE_SOS_NUMBER => {
                format!("{}1,{}", contact_letter(command)?, command.text(Command::KEY_PHONE))
            }
            Command::TYPE_SET_INDICATOR => format!("LED{}", command.text(Command::KEY_DATA)),
            _ => return Ok(None),
        };
        Ok(Some(format!("{password}{content}").into()))
    }
}

fleet_core::protocol_test!("minifinder", |pipeline, class, _args| match class {
    "MiniFinderProtocolDecoder" => {
        pipeline.decoder(MiniFinderDecoder);
    }
    "MiniFinderProtocolEncoder" => {
        pipeline.encoder(MiniFinderEncoder);
    }
    other => panic!("{other}"),
});
