// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2013 - 2019 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("laipac")
        .data_commands(&[Command::TYPE_CUSTOM, Command::TYPE_POSITION_SINGLE, Command::TYPE_REBOOT_DEVICE])
        .tcp(|pipeline, _config| {
            pipeline
                .frame(LineBasedFrameDecoder::new(MAX_FRAME_LENGTH))
                .string_encoder()
                .string_decoder()
                .encoder(LaipacEncoder)
                .decoder(LaipacDecoder);
        })
}

const DEFAULT_DEVICE_PASSWORD: &str = "00000000";

static PATTERN_EAVSYS: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("$EAVSYS,")
        .expression("([^,]+),") // identifier
        .expression("([0-9]+),") // iccid
        .expression("(\\+?[0-9]+)?,") // sim phone number
        .expression("(?:[^,]*),") // owner name
        .expression("([^,]*)?") // firmware version
        .text("*")
        .number("(xx)") // checksum
        .compile()
});

static PATTERN_AVRMC: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("$AVRMC,")
        .expression("([^,]+),") // identifier
        .number("(dd)(dd)(dd),") // time (hhmmss)
        .expression("([AVRPavrp]),") // validity
        .number("(dd)(dd.d+),") // latitude
        .expression("([NS]),") // latitude hemisphere
        .number("(ddd)(dd.d+),") // longitude
        .number("([EW]),") // longitude hemisphere
        .number("(d+.d+),") // speed
        .number("(d+.d+),") // course
        .number("(dd)(dd)(dd),") // date (ddmmyy)
        .expression("([0-9A-Za-z]),") // event code
        .expression("([\\d.]+),") // battery voltage
        .number("(d+),") // current mileage
        .number("(d),") // gps status
        .number("(d+),") // adc1
        .number("(d+)") // adc2
        .number(",(xxxx|x)") // lac | lac+cid = 0
        .number("(xxxx),") // cid | nothing
        .number("(ddd|d)") // mcc | mcc+mnc = 0
        .number("(ddd)") // mnc | nothing
        .optional_n(4)
        .expression(",([^*]*)") // anything remaining (be forward compatible)
        .optional()
        .text("*")
        .number("(xx)") // checksum
        .compile()
});

/// Appends the checksum of everything after the `$`, and the line ending.
fn finish_sentence(sentence: String) -> Result<String> {
    // The checksum is that of the ASCII form, where other characters are `?`.
    let content = ByteBuf::from(java::substring_from(&sentence, 1)?).to_ascii();
    Ok(format!("{sentence}{}\r\n", checksum::nmea(&content)))
}

fn decode_alarm(event: &str) -> Option<&'static str> {
    Some(match event {
        "Z" => Position::ALARM_LOW_BATTERY,
        "Y" => Position::ALARM_TOW,
        "X" => Position::ALARM_GEOFENCE_ENTER,
        "T" => Position::ALARM_TAMPERING,
        "H" => Position::ALARM_POWER_OFF,
        "8" => Position::ALARM_VIBRATION,
        "7" | "4" => Position::ALARM_GEOFENCE_EXIT,
        "6" => Position::ALARM_OVERSPEED,
        "5" => Position::ALARM_POWER_CUT,
        "3" => Position::ALARM_SOS,
        _ => return None,
    })
}

/// Reads input states from the event code, or returns the code if it holds none.
fn decode_event<'a>(event: &'a str, position: &mut Position, model: Option<&str>) -> Option<&'a str> {
    let (inputs, input3) = match event.as_bytes() {
        [code @ b'A'..=b'D'] => (code - b'A', false),
        [code @ b'O'..=b'R'] => (code - b'O', true),
        _ => return Some(event),
    };
    position.set(format!("{}1", Position::PREFIX_IN), bits::check(inputs, 0));
    position.set(format!("{}2", Position::PREFIX_IN), bits::check(inputs, 1));
    if model == Some("SF-Lite") {
        position.set(format!("{}3", Position::PREFIX_IN), input3);
    }
    None
}

fn send_event_response(ctx: &mut Context, event: &str, device_password: &str) -> Result<()> {
    let response_code = match event {
        "3" => "d",
        "M" => "m",
        "S" | "T" => "t",
        "X" | "4" => "x",
        "Y" => "y",
        "Z" => "z",
        _ => return Ok(()),
    };
    ctx.write(finish_sentence(format!("$AVCFG,{device_password},{response_code}"))?);
    Ok(())
}

fn send_acknowledge(ctx: &mut Context, status: &str, event: &str, checksum: &str) -> Result<()> {
    if status.starts_with(|c: char| c.is_ascii_lowercase()) {
        ctx.write(finish_sentence(format!("$EAVACK,{event},{checksum}"))?);
    }
    Ok(())
}

struct LaipacDecoder;

fn decode_eavsys(ctx: &mut Context, sentence: &str) -> Decoded {
    let mut parser = Parser::new(&PATTERN_EAVSYS, sentence);
    if !parser.matches() {
        return Ok(None);
    }

    let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };
    let mut position = ctx.new_position(&session);

    ctx.last_location(&mut position, None);

    position.set(Position::KEY_ICCID, parser.next());
    position.set(Position::KEY_PHONE, parser.next());
    position.set(Position::KEY_VERSION_FW, parser.next());

    Ok(Some(vec![position]))
}

fn decode_avrmc(ctx: &mut Context, sentence: &str) -> Decoded {
    let mut parser = Parser::new(&PATTERN_AVRMC, sentence);
    if !parser.matches() {
        return Ok(None);
    }

    let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };
    let model = ctx.session_model(&session);
    let mut position = ctx.new_position(&session);

    let date_builder =
        DateBuilder::new().set_time(parser.next_int_or(0)?, parser.next_int_or(0)?, parser.next_int_or(0)?);

    let status = parser.next_str()?;
    position.set_valid(matches!(status.to_uppercase().as_str(), "A" | "R" | "P"));
    position.set(Position::KEY_STATUS, status);

    position.set_latitude(parser.next_coordinate()?)?;
    position.set_longitude(parser.next_coordinate()?)?;
    position.set_speed(parser.next_double_or(0.0)?);
    position.set_course(parser.next_double_or(0.0)?);

    let date_builder =
        date_builder.set_date_reverse(parser.next_int_or(0)?, parser.next_int_or(0)?, parser.next_int_or(0)?);
    position.set_time(date_builder.get_date());

    let event = parser.next_str()?;
    position.add_alarm(decode_alarm(event));
    let event_code = decode_event(event, &mut position, model.as_deref());
    position.set(Position::KEY_EVENT, event_code);
    position.set(Position::KEY_BATTERY, java::parse_double(&parser.next_str()?.replace('.', ""))? / 1000.0);
    position.set(Position::KEY_ODOMETER, parser.next_double_or(0.0)? * 1000.0);
    position.set(Position::KEY_GPS, parser.next_int()?);
    position.set(format!("{}1", Position::PREFIX_ADC), parser.next_double_or(0.0)? / 1000.0);

    if matches!(model.as_deref(), Some("AVL110" | "AVL120")) {
        position.set(format!("{}2", Position::PREFIX_ADC), parser.next_double_or(0.0)? / 1000.0);
    } else {
        parser.next();
    }

    let lac = parser.next_hex_int()?;
    let cid = parser.next_hex_int()?;
    let mcc = parser.next_int()?;
    let mnc = parser.next_int()?;
    if let (Some(lac), Some(cid), Some(mcc), Some(mnc)) = (lac, cid, mcc, mnc) {
        position.set_network(Network::from(CellTower::new(mcc, mnc, lac, cid as i64)));
    }

    parser.next(); // unused

    let checksum = parser.next_str()?;

    if ctx.has_channel() {
        send_acknowledge(ctx, status, event, checksum)?;

        let device_password = ctx.device_password(session.device_id, Some(DEFAULT_DEVICE_PASSWORD));
        send_event_response(ctx, event, device_password.as_deref().unwrap_or(DEFAULT_DEVICE_PASSWORD))?;
    }

    Ok(Some(vec![position]))
}

impl ProtocolDecoder for LaipacDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let sentence = message.into_text()?;

        if sentence.starts_with("$ECHK") {
            ctx.write(sentence + "\r\n");
            Ok(None)
        } else if sentence.starts_with("$EAVSYS") {
            decode_eavsys(ctx, &sentence)
        } else if sentence.starts_with("$AVRMC") {
            decode_avrmc(ctx, &sentence)
        } else {
            Ok(None)
        }
    }
}

struct LaipacEncoder;

impl ProtocolEncoder for LaipacEncoder {
    fn encode(&mut self, ctx: &mut Context, command: &mut Command) -> Result<Option<Message>> {
        ctx.init_device_password(command, DEFAULT_DEVICE_PASSWORD);

        let password = command.text(Command::KEY_DEVICE_PASSWORD);
        let sentence = match command.kind.as_str() {
            Command::TYPE_CUSTOM => format!("${}", command.text(Command::KEY_DATA)),
            Command::TYPE_POSITION_SINGLE => format!("$AVREQ,{password},1"),
            Command::TYPE_REBOOT_DEVICE => format!("$AVRESET,{},{password}", ctx.unique_id(command.device_id)?),
            _ => return Ok(None),
        };
        Ok(Some(finish_sentence(sentence)?.into()))
    }
}

fleet_core::protocol_test!("laipac", |pipeline, class, _args| match class {
    "LaipacProtocolDecoder" => {
        pipeline.decoder(LaipacDecoder);
    }
    "LaipacProtocolEncoder" => {
        pipeline.encoder(LaipacEncoder);
    }
    other => panic!("{other}"),
});
