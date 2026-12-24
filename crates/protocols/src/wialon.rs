// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2013 - 2026 Anton Tananaev (anton@traccar.org),
// 2016 Andrey Kunitsyn (andrey@traccar.org), Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

/// Traccar's `wialon.utf8` setting changes nothing, because its default character set is UTF-8 too.
pub fn protocol() -> Protocol {
    Protocol::new("wialon")
        .data_commands(&[
            Command::TYPE_REBOOT_DEVICE,
            Command::TYPE_SEND_USSD,
            Command::TYPE_IDENTIFICATION,
            Command::TYPE_OUTPUT_CONTROL,
        ])
        .tcp(|pipeline, _config| {
            pipeline
                .frame(LineBasedFrameDecoder::new(MAX_FRAME_LENGTH_LARGE))
                .string_encoder()
                .string_decoder()
                .encoder(WialonEncoder)
                .decoder(WialonDecoder);
        })
        .udp(|pipeline, _config| {
            pipeline.string_encoder().string_decoder().encoder(WialonEncoder).decoder(WialonDecoder);
        })
}

static PATTERN_ANY: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .number("d.d;")
        .optional()
        .expression("([^#]+)?") // imei
        .text("#") // start byte
        .expression("([^#]+)") // type
        .text("#") // separator
        .expression("(.*)") // message
        .compile()
});

/// Java compiles this one without `DOTALL`, so parameters with a line break are left out.
static PATTERN_PARAM: LazyLock<Pattern> =
    LazyLock::new(|| Pattern::new("([^\n\r\u{85}\u{2028}\u{2029}]*):[1-3]:([^\n\r\u{85}\u{2028}\u{2029}]*)"));

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .number("(?:NA|(dd)(dd)(dd));") // date (ddmmyy)
        .number("(?:NA|(dd)(dd)(dd));") // time (hhmmss)
        .number("(?:NA|(d+)(dd.d+));") // latitude
        .expression("(?:NA|([NS]));")
        .number("(?:NA|(d+)(dd.d+));") // longitude
        .expression("(?:NA|([EW]));")
        .number("(?:NA|(d+.?d*))?;") // speed
        .number("(?:NA|(d+.?d*))?;") // course
        .number("(?:NA|(-?d+.?d*));") // altitude
        .number("(?:NA|(d+))") // satellites
        .group_begin()
        .text(";")
        .number("(?:NA|(d+.?d*));") // hdop
        .number("(?:NA|(d+));") // inputs
        .number("(?:NA|(d+));") // outputs
        .expression("(?:NA|([^;]*));") // adc
        .expression("(?:NA|([^;]*));") // ibutton
        .expression("(?:NA|([^;]*))") // params
        .group_end_with("?")
        .any()
        .compile()
});

fn send_response(ctx: &mut Context, kind: &str, number: Option<usize>) {
    let number = number.map(|number| number.to_string()).unwrap_or_default();
    ctx.write(format!("#A{kind}#{number}\r\n"));
}

/// Java `getDeviceSession` skips an ID that is `null`.
fn find_session(ctx: &mut Context, id: Option<&str>) -> Result<Option<SessionRef>> {
    ctx.device_session(id.as_slice())
}

fn decode_position(ctx: &mut Context, id: Option<&str>, substring: &str) -> Result<Option<Position>> {
    let Some(session) = find_session(ctx, id)? else { return Ok(None) };

    let mut parser = Parser::new(&PATTERN, substring);
    if !parser.matches() {
        return Ok(None);
    }

    let mut position = ctx.new_position(&session);

    if parser.has_next_n(6) {
        position.set_time(parser.next_date_time_as(DateTimeFormat::DmyHms)?);
    } else {
        position.set_time(Date::now());
    }

    if parser.has_next_any(9) {
        position.set_latitude(parser.next_coordinate()?)?;
        position.set_longitude(parser.next_coordinate()?)?;
        position.set_speed(units::knots_from_kph(parser.next_double_or(0.0)?));
        position.set_course(parser.next_double_or(0.0)?);
        position.set_altitude(parser.next_double_or(0.0)?);
    } else {
        let time = position.device_time;
        ctx.last_location(&mut position, time);
    }

    if parser.has_next() {
        let satellites = parser.next_int_or(0)?;
        position.set_valid(satellites >= 3);
        position.set(Position::KEY_SATELLITES, satellites);
    }

    position.set(Position::KEY_HDOP, parser.next_double()?);
    position.set(Position::KEY_INPUT, parser.next());
    position.set(Position::KEY_OUTPUT, parser.next());

    if parser.has_next() {
        for (i, value) in java::split(parser.next_str()?, ",").into_iter().enumerate() {
            position.set(format!("{}{}", Position::PREFIX_ADC, i + 1), java::parse_double(value)?);
        }
    }

    position.set(Position::KEY_DRIVER_UNIQUE_ID, parser.next());

    if parser.has_next() {
        decode_params(&mut position, parser.next_str()?)?;
    }

    Ok(Some(position))
}

fn decode_params(position: &mut Position, params: &str) -> Result<()> {
    for param in java::split(params, ",") {
        let mut parser = Parser::new(&PATTERN_PARAM, param);
        if parser.matches() {
            let key = parser.next_str()?.to_lowercase();
            let value = parser.next_str()?;
            if let Ok(number) = java::parse_double(value) {
                position.set(key, number);
            } else if value.eq_ignore_ascii_case("true") {
                position.set(key, true);
            } else if value.eq_ignore_ascii_case("false") {
                position.set(key, false);
            } else {
                position.set(key, value);
            }
        }
    }

    if let Some(accuracy) = position.remove_attribute("accuracy") {
        position.set_accuracy(accuracy.as_f64().context("accuracy is not a number")?);
    }

    if position.has_attribute("bat") {
        let level = remove_integer(position, "bat")?;
        position.set(Position::KEY_BATTERY_LEVEL, level);
    }

    if position.has_attribute("temp") {
        let temperature = remove_integer(position, "temp")?;
        position.set(Position::KEY_DEVICE_TEMP, temperature);
    }

    let mut network = Network::new();
    decode_cell_data(position, &mut network, "")?;
    for i in 1..=9 {
        if !decode_cell_data(position, &mut network, &i.to_string())? {
            break;
        }
    }

    if network.cell_towers.is_some() {
        position.set_network(network);
    }
    Ok(())
}

/// Java `removeInteger`: fails on text that isn't a number.
fn remove_integer(position: &mut Position, key: &str) -> Result<i32> {
    let value = position.remove_attribute(key).filter(Value::is_number);
    value.and_then(|value| value.as_i32()).with_context(|| format!("{key} is not a number"))
}

fn decode_cell_data(position: &mut Position, network: &mut Network, suffix: &str) -> Result<bool> {
    let [mcc, mnc, lac, cell_id] = ["mcc", "mnc", "lac", "cell_id"].map(|name| format!("{name}{suffix}"));
    if ![&mcc, &mnc, &lac, &cell_id].into_iter().all(|key| position.has_attribute(key)) {
        return Ok(false);
    }
    let (mcc, mnc, lac) =
        (remove_integer(position, &mcc)?, remove_integer(position, &mnc)?, remove_integer(position, &lac)?);
    let cell_id = position.attributes.get(&cell_id).filter(|value| value.is_number()).and_then(Value::as_i64);
    network.add_cell_tower(CellTower::new(mcc, mnc, lac, cell_id.context("cell id is not a number")?));
    Ok(true)
}

struct WialonDecoder;

impl ProtocolDecoder for WialonDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let sentence = message.into_text()?;

        let mut parser = Parser::new(&PATTERN_ANY, &sentence);
        if !parser.matches() {
            return Ok(None);
        }

        let id = parser.next();
        let kind = parser.next_str()?;
        let data = parser.next_str()?;

        match kind {
            "L" => {
                let values = java::split(data, ";");
                let first = java::at(&values, 0)?;
                let imei = if first.contains('.') { java::at(&values, 1)? } else { first };
                if ctx.device_session(&[imei])?.is_some() {
                    send_response(ctx, kind, Some(1));
                }
            }
            "P" => send_response(ctx, kind, None), // heartbeat
            "D" | "SD" => {
                if let Some(position) = decode_position(ctx, id, data)? {
                    send_response(ctx, "D", Some(1));
                    return Ok(Some(vec![position]));
                }
            }
            "B" => {
                let messages = java::split(data, "|");
                let mut positions = Vec::new();
                for message in &messages {
                    if let Some(mut position) = decode_position(ctx, id, message)? {
                        position.set(Position::KEY_ARCHIVE, true);
                        positions.push(position);
                    }
                }

                send_response(ctx, kind, Some(messages.len()));
                if !positions.is_empty() {
                    return Ok(Some(positions));
                }
            }
            "M" => {
                if let Some(session) = find_session(ctx, id)? {
                    let mut position = ctx.new_position(&session);
                    ctx.last_location(&mut position, Date::now());
                    position.set_valid(false);
                    position.set(Position::KEY_RESULT, data);
                    send_response(ctx, kind, Some(1));
                    return Ok(Some(vec![position]));
                }
            }
            _ => {}
        }

        Ok(None)
    }
}

struct WialonEncoder;

impl ProtocolEncoder for WialonEncoder {
    fn encode(&mut self, _ctx: &mut Context, command: &mut Command) -> Result<Option<Message>> {
        let text = match command.kind.as_str() {
            Command::TYPE_REBOOT_DEVICE => "reboot\r\n".to_owned(),
            Command::TYPE_SEND_USSD => format!("USSD:{}\r\n", command.text(Command::KEY_PHONE)),
            Command::TYPE_IDENTIFICATION => "VER?\r\n".to_owned(),
            Command::TYPE_OUTPUT_CONTROL => {
                format!("L{}={}\r\n", command.text(Command::KEY_INDEX), command.text(Command::KEY_DATA))
            }
            _ => return Ok(None),
        };
        Ok(Some(text.into()))
    }
}

/// Traccar's tests count a missing ID as an ID, so the device is known from the first message on.
/// The real server uses the device of the connection instead, as the decoder does.
#[cfg(test)]
struct KnownDeviceDecoder(WialonDecoder);

#[cfg(test)]
impl ProtocolDecoder for KnownDeviceDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        ctx.device_session(&["test"])?;
        self.0.decode(ctx, message)
    }
}

fleet_core::protocol_test!("wialon", |pipeline, class, _args| match class {
    "WialonProtocolDecoder" => {
        pipeline.decoder(KnownDeviceDecoder(WialonDecoder));
    }
    "WialonProtocolEncoder" => {
        pipeline.encoder(WialonEncoder);
    }
    other => panic!("{other}"),
});
