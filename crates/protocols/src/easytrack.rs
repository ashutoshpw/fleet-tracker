// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2013 - 2025 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("easytrack")
        .data_commands(&[
            Command::TYPE_CUSTOM,
            Command::TYPE_ENGINE_STOP,
            Command::TYPE_ENGINE_RESUME,
            Command::TYPE_ALARM_ARM,
            Command::TYPE_ALARM_DISARM,
        ])
        .tcp(|pipeline, _config| {
            pipeline
                .frame(CharacterDelimiterFrameDecoder::new(MAX_FRAME_LENGTH, &["#\r\n", "#", "\r\n"]))
                .string_decoder()
                .string_encoder()
                .encoder(EasyTrackEncoder)
                .decoder(EasyTrackDecoder);
        })
}

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("*")
        .expression("..,") // manufacturer
        .number("d+,") // imei
        .expression("([^,]{2}),") // command
        .expression("([AV]),") // validity
        .number("(xx)(xx)(xx),") // date (yymmdd)
        .number("(xx)(xx)(xx),") // time (hhmmss)
        .number("(x)(x{7}),") // latitude
        .number("(x)(x{7}),") // longitude
        .number("(x{4}),") // speed
        .number("(x{4}),") // course
        .number("(x{8}),") // status
        .number("(x+),") // signal
        .number("(d+),") // power
        .number("(x+),") // fuel / index
        .number("(x+)") // odometer
        .group_begin()
        .number(",(x+)") // altitude
        .group_begin()
        .number(",d+") // gps data
        .number(",(x*)") // rfid
        .number(",(x+)") // temperature
        .number(",(d+.d+)") // adc
        .number(",(d+)") // satellites
        .group_end_with("?")
        .group_end_with("?")
        .any()
        .compile()
});

static PATTERN_CELL: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("*")
        .expression("..,") // manufacturer
        .number("d+,") // imei
        .text("JZ,") // command
        .number("[01],") // result
        .number("(d+),") // cid
        .number("(d+),") // lac
        .number("(d+),") // mcc
        .number("(d+)") // mnc
        .any()
        .compile()
});

static PATTERN_OBD: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("*")
        .expression("..,") // manufacturer
        .number("d+,") // imei
        .text("OB,") // command
        .text("BD$")
        .number("V(d+.d);") // battery
        .number("R(d+);") // rpm
        .number("S(d+);") // speed
        .number("P(d+.d);") // throttle
        .number("O(d+.d);") // engine load
        .number("C(d+);") // coolant temperature
        .number("L(d+.d);") // fuel level
        .number("[XY][MH]d+.d+;")
        .number("Md+.?d*;") // mileage
        .number("F(d+.d+);") // fuel consumption
        .number("T(d+);") // engine time
        .any()
        .compile()
});

const MODEL_E3_4G: &str = "E3+4G";

struct EasyTrackDecoder;

impl ProtocolDecoder for EasyTrackDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let sentence = message.into_text()?;
        let (imei, body) = java::substring_from(&sentence, 4)?.split_once(',').context("message without a command")?;
        let kind = java::substring(body, 0, 2)?;

        let Some(session) = ctx.device_session(&[imei])? else { return Ok(None) };
        let e3 = ctx.session_model(&session).as_deref() == Some(MODEL_E3_4G);

        if ctx.has_channel() {
            if kind == "TX" || kind == "MQ" {
                ctx.write(format!("{sentence}#"));
            } else if e3 && matches!(kind, "HB" | "CC" | "AM" | "DW" | "JZ") {
                let head = java::substring(&sentence, 0, 4 + java::len(imei) + 1 + 3)?;
                ctx.write(format!("{head}ACK#"));
            }
        }

        let mut position = ctx.new_position(&session);
        let matched = match kind {
            "OB" => decode_obd(ctx, &mut position, &sentence)?,
            "JZ" => {
                if ctx.has_channel() && java::parse_int(java::substring(body, 3, 4)?)? > 0 {
                    ctx.write(format!("*ET,{imei},JZ,undefined#"));
                }
                decode_cell(ctx, &mut position, &sentence)?
            }
            _ => decode_location(&mut position, &sentence, e3)?,
        };
        Ok(matched.then(|| vec![position]))
    }
}

fn decode_alarm(position: &mut Position, status: i64, e3: bool) {
    if status & 0x02000000 != 0 {
        position.add_alarm(Position::ALARM_GEOFENCE_ENTER);
    }
    if status & 0x04000000 != 0 {
        position.add_alarm(Position::ALARM_GEOFENCE_EXIT);
    }
    if status & 0x08000000 != 0 {
        position.add_alarm(Position::ALARM_LOW_BATTERY);
    }
    if status & 0x10000000 != 0 || status & 0x00000008 != 0 {
        position.add_alarm(Position::ALARM_JAMMING);
    }
    if status & 0x20000000 != 0 {
        position.add_alarm(Position::ALARM_VIBRATION);
    }
    if status & 0x80000000 != 0 {
        position.add_alarm(Position::ALARM_OVERSPEED);
    }
    if status & 0x00010000 != 0 || status & 0x00000400 != 0 {
        position.add_alarm(Position::ALARM_SOS);
    }
    if status & 0x00040000 != 0 {
        position.add_alarm(if e3 { Position::ALARM_TAMPERING } else { Position::ALARM_POWER_CUT });
        // Traccar checks this bit twice, so the power cut alarm always follows.
        position.add_alarm(Position::ALARM_POWER_CUT);
    }
    if status & 0x00004000 != 0 {
        position.add_alarm(Position::ALARM_LOW_POWER);
    }
    if status & 0x00008000 != 0 {
        position.add_alarm(Position::ALARM_TEMPERATURE);
    }
    if status & 0x00000100 != 0 {
        position.add_alarm(Position::ALARM_REMOVING);
    }
    if status & 0x00000001 != 0 {
        position.add_alarm(Position::ALARM_BRAKING);
    }
    if status & 0x00000002 != 0 {
        position.add_alarm(Position::ALARM_ACCELERATION);
    }
}

fn next_coordinate(parser: &mut Parser) -> Result<f64> {
    let negative = bits::check(parser.next_hex_int_or(0)?, 3);
    let value = parser.next_hex_int_or(0)?;
    Ok(if negative { -value } else { value } as f64 / 600000.0)
}

fn decode_location(position: &mut Position, sentence: &str, e3: bool) -> Result<bool> {
    let mut parser = Parser::new(&PATTERN, sentence);
    if !parser.matches() {
        return Ok(false);
    }

    position.set(Position::KEY_COMMAND, parser.next());

    position.set_valid(parser.next() == Some("A"));

    let date = DateBuilder::new()
        .set_date(parser.next_hex_int_or(0)?, parser.next_hex_int_or(0)?, parser.next_hex_int_or(0)?)
        .set_time(parser.next_hex_int_or(0)?, parser.next_hex_int_or(0)?, parser.next_hex_int_or(0)?);
    position.set_time(date.get_date());

    position.set_latitude(next_coordinate(&mut parser)?)?;
    position.set_longitude(next_coordinate(&mut parser)?)?;

    position.set_speed(units::knots_from_kph(parser.next_hex_int_or(0)? as f64 / 100.0));
    let course = parser.next_hex_int_or(0)? as f64 / 100.0;
    if course < 360.0 {
        position.set_course(course);
    }

    let status = parser.next_long_radix_or(16, 0)?;
    decode_alarm(position, status, e3);
    position.set(Position::KEY_BLOCKED, status & 0x00080000 > 0);
    position.set(Position::KEY_IGNITION, status & 0x00800000 > 0);
    position.set(Position::KEY_STATUS, status);

    position.set(Position::KEY_RSSI, parser.next_hex_int()?);
    position.set(Position::KEY_POWER, parser.next_double()?);

    position.set(if e3 { Position::KEY_INDEX } else { Position::KEY_FUEL }, parser.next_hex_int()?);

    position.set(Position::KEY_ODOMETER, parser.next_hex_int_or(0)?.wrapping_mul(100));

    position.set_altitude(parser.next_double_or(0.0)?);

    if parser.has_next_n(4) {
        if e3 {
            position.set(Position::KEY_HOURS, parser.next_long_radix_or(16, 0)?.wrapping_mul(60000));
        } else {
            position.set(Position::KEY_DRIVER_UNIQUE_ID, parser.next());
        }

        position.set(format!("{}1", Position::PREFIX_TEMP), parser.next_hex_int_or(0)? as f64 / 100.0);
        position.set(format!("{}1", Position::PREFIX_ADC), parser.next_double()?);
        position.set(Position::KEY_SATELLITES, parser.next_int()?);
    }
    Ok(true)
}

fn decode_cell(ctx: &Context, position: &mut Position, sentence: &str) -> Result<bool> {
    let mut parser = Parser::new(&PATTERN_CELL, sentence);
    if !parser.matches() {
        return Ok(false);
    }

    ctx.last_location(position, None);

    let cid = parser.next_int_or(0)?;
    let lac = parser.next_int_or(0)?;
    let mcc = parser.next_int_or(0)?;
    let mnc = parser.next_int_or(0)?;
    position.set_network(Network::from(CellTower::new(mcc, mnc, lac, cid as i64)));
    Ok(true)
}

fn decode_obd(ctx: &Context, position: &mut Position, sentence: &str) -> Result<bool> {
    let mut parser = Parser::new(&PATTERN_OBD, sentence);
    if !parser.matches() {
        return Ok(false);
    }

    ctx.last_location(position, None);

    position.set(Position::KEY_BATTERY, parser.next_double()?);
    position.set(Position::KEY_RPM, parser.next_int()?);
    position.set(Position::KEY_OBD_SPEED, parser.next_int()?);
    position.set(Position::KEY_THROTTLE, parser.next_double()?);
    position.set(Position::KEY_ENGINE_LOAD, parser.next_double()?);
    position.set(Position::KEY_COOLANT_TEMP, parser.next_int()?);
    position.set(Position::KEY_FUEL, parser.next_double()?);
    position.set(Position::KEY_FUEL_CONSUMPTION, parser.next_double()?);
    position.set(Position::KEY_HOURS, parser.next_int()?);
    Ok(true)
}

struct EasyTrackEncoder;

impl ProtocolEncoder for EasyTrackEncoder {
    fn encode(&mut self, ctx: &mut Context, command: &mut Command) -> Result<Option<Message>> {
        let content = match command.kind.as_str() {
            Command::TYPE_CUSTOM => format!("KS,{}", command.text(Command::KEY_DATA)),
            Command::TYPE_ENGINE_STOP => "FD,Y1".to_owned(),
            Command::TYPE_ENGINE_RESUME => "FD,Y2".to_owned(),
            Command::TYPE_ALARM_ARM => "FD,F1".to_owned(),
            Command::TYPE_ALARM_DISARM => "FD,F2".to_owned(),
            _ => return Ok(None),
        };
        let unique_id = ctx.unique_id(command.device_id)?;
        Ok(Some(format!("*ET,{unique_id},{content}#").into()))
    }
}

fleet_core::protocol_test!("easytrack", |pipeline, class, _args| match class {
    "EasyTrackProtocolDecoder" => {
        pipeline.decoder(EasyTrackDecoder);
    }
    "EasyTrackProtocolEncoder" => {
        pipeline.encoder(EasyTrackEncoder);
    }
    other => panic!("{other}"),
});
