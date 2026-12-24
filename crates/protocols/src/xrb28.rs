// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2018 - 2024 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("xrb28")
        .data_commands(&[
            Command::TYPE_CUSTOM,
            Command::TYPE_POSITION_SINGLE,
            Command::TYPE_POSITION_PERIODIC,
            Command::TYPE_ALARM_ARM,
            Command::TYPE_ALARM_DISARM,
        ])
        .tcp(|pipeline, _config| {
            pipeline
                .frame(LineBasedFrameDecoder::new(MAX_FRAME_LENGTH))
                .string_encoder_with(Charset::Latin1)
                .string_decoder()
                .encoder(Xrb28Encoder)
                .decoder(Xrb28Decoder);
        })
}

/// Type of the last command that the device must confirm with a key exchange.
#[derive(Default)]
struct PendingCommand(Option<String>);

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("*")
        .expression("....,")
        .expression("..,") // vendor
        .number("d{15},") // imei
        .number("d{12},")
        .optional() // time
        .expression("..,") // type
        .number("[01],") // reserved
        .number("(dd)(dd)(dd).d+,") // time (hhmmss)
        .expression("([AV]),") // validity
        .number("(dd)(dd.d+),") // latitude
        .expression("([NS]),")
        .number("(d{2,3})(dd.d+),") // longitude
        .expression("([EW]),")
        .number("(d+),") // satellites
        .number("(d+.d+),") // hdop
        .number("(dd)(dd)(dd),") // date (ddmmyy)
        .number("(-?d+.?d*),") // altitude
        .expression(".,") // height unit
        .expression(".#") // mode
        .compile()
});

struct Xrb28Decoder;

impl ProtocolDecoder for Xrb28Decoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let sentence = message.into_text()?;
        let values = java::split(sentence.strip_suffix('#').unwrap_or(&sentence), ",");

        let header = java::at(&values, 0)?;
        let vendor = java::at(&values, 1)?;
        let imei = java::at(&values, 2)?;
        let Some(session) = ctx.device_session(&[imei])? else { return Ok(None) };

        let mut index = 3;
        let time = Some(java::at(&values, index)?).filter(|time| java::len(time) == 12);
        if time.is_some() {
            index += 1;
        }

        let kind = java::at(&values, index)?;
        let remaining = values.get(index as usize + 1..).unwrap_or_default();

        if ctx.has_channel() {
            let content = match kind {
                "L0" | "L1" | "W0" | "E1" => Some(kind.to_owned()),
                "R0" => ctx.state::<PendingCommand>().0.take().map(|pending| {
                    let command = if pending == Command::TYPE_ALARM_ARM { "L1" } else { "L0" };
                    // Java puts no comma between the command and the values.
                    format!("{command}{}", remaining.join(","))
                }),
                _ => None,
            };
            if let Some(content) = content {
                let header = match header.strip_suffix('R') {
                    Some(prefix) => format!("{prefix}S"),
                    None => header.to_owned(),
                };
                let time = time.map(|time| format!("{time},")).unwrap_or_default();
                ctx.write(format!("\u{ff}\u{ff}{header},{vendor},{imei},{time}{content}#\n"));
            }
        }

        let position = if kind.starts_with('D') {
            decode_position(ctx, &session, &sentence)?
        } else {
            decode_event(ctx, &session, kind, remaining)?
        };
        Ok(position.map(|position| vec![position]))
    }
}

fn decode_event(ctx: &Context, session: &DeviceSession, kind: &str, values: &[&str]) -> Result<Option<Position>> {
    let mut position = ctx.new_position(session);

    ctx.last_location(&mut position, None);

    let number = |index| java::parse_int(java::at(values, index)?);
    match kind {
        "Q0" => {
            position.set(Position::KEY_BATTERY, number(0)? as f64 / 100.0);
            position.set(Position::KEY_BATTERY_LEVEL, number(1)?);
            position.set(Position::KEY_RSSI, number(2)?);
        }
        "H0" => {
            position.set(Position::KEY_BLOCKED, number(0)? > 0);
            position.set(Position::KEY_BATTERY, number(1)? as f64 / 100.0);
            position.set(Position::KEY_RSSI, number(2)?);
            position.set(Position::KEY_BATTERY_LEVEL, number(3)?);
        }
        "W0" => match number(0)? {
            1 => position.add_alarm(Position::ALARM_MOVEMENT),
            2 => position.add_alarm(Position::ALARM_FALL_DOWN),
            3 => position.add_alarm(Position::ALARM_LOW_BATTERY),
            _ => {}
        },
        "E0" => {
            position.add_alarm(Position::ALARM_FAULT);
            position.set("error", number(0)?);
        }
        "S1" => position.set(Position::KEY_EVENT, number(0)?),
        "R0" | "L0" | "L1" | "S4" | "S5" | "S6" | "S7" | "V0" | "G0" | "K0" | "I0" | "M0" => {
            position.set(Position::KEY_RESULT, values.join(","));
        }
        _ => {}
    }

    Ok((!position.attributes.is_empty()).then_some(position))
}

fn decode_position(ctx: &Context, session: &DeviceSession, sentence: &str) -> Result<Option<Position>> {
    let mut parser = Parser::new(&PATTERN, sentence);
    if !parser.matches() {
        return Ok(None);
    }

    let mut position = ctx.new_position(session);

    let time = DateBuilder::new().set_time(parser.next_int_or(0)?, parser.next_int_or(0)?, parser.next_int_or(0)?);

    position.set_valid(parser.next_str()? == "A");
    position.set_latitude(parser.next_coordinate()?)?;
    position.set_longitude(parser.next_coordinate()?)?;

    position.set(Position::KEY_SATELLITES, parser.next_int()?);
    position.set(Position::KEY_HDOP, parser.next_double()?);

    let time = time.set_date_reverse(parser.next_int_or(0)?, parser.next_int_or(0)?, parser.next_int_or(0)?);
    position.set_time(time.get_date());

    position.set_altitude(parser.next_double_or(0.0)?);

    Ok(Some(position))
}

struct Xrb28Encoder;

impl ProtocolEncoder for Xrb28Encoder {
    fn encode(&mut self, ctx: &mut Context, command: &mut Command) -> Result<Option<Message>> {
        let content = match command.kind.as_str() {
            Command::TYPE_CUSTOM => command.get_string_or(Command::KEY_DATA, "null"),
            Command::TYPE_POSITION_SINGLE => "D0".to_owned(),
            Command::TYPE_POSITION_PERIODIC => format!("D1,{}", command.get_i32(Command::KEY_FREQUENCY)?),
            // Java answers engine stop and alarm disarm here, though the protocol offers alarm arm and disarm.
            Command::TYPE_ENGINE_STOP | Command::TYPE_ALARM_DISARM => {
                if ctx.has_channel() {
                    ctx.state::<PendingCommand>().0 = Some(command.kind.clone());
                }
                format!("R0,0,20,1234,{}", Date::now().millis() / 1000)
            }
            _ => return Ok(None),
        };
        let unique_id = ctx.unique_id(command.device_id)?;
        Ok(Some(format!("\u{ff}\u{ff}*SCOS,OM,{unique_id},{content}#\n").into()))
    }
}

fleet_core::protocol_test!("xrb28", |pipeline, class, _args| match class {
    "Xrb28ProtocolDecoder" => {
        pipeline.decoder(Xrb28Decoder);
    }
    "Xrb28ProtocolEncoder" => {
        pipeline.encoder(Xrb28Encoder);
    }
    other => panic!("{other}"),
});
