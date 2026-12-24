// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2013 - 2024 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

use crate::h02::java_trim;

pub fn protocol() -> Protocol {
    Protocol::new("tlt2h")
        .tcp(|pipeline, _config| {
            pipeline
                .frame(CharacterDelimiterFrameDecoder::new(MAX_FRAME_LENGTH_LARGE, &["##\r\n"]))
                .string_decoder()
                .string_encoder()
                .decoder(Tlt2hDecoder);
        })
        .udp(|pipeline, _config| {
            pipeline.string_decoder().string_encoder().decoder(Tlt2hDecoder);
        })
}

static PATTERN_HEADER: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .number("#(d+)") // imei
        .expression("#[^#]*") // user
        .number("#d*") // password
        .group_begin()
        .number("#([01])") // door
        .number("#(d+)") // fuel voltage
        .number("#(d+)") // power
        .number("#(d+)") // battery
        .number("#(d+)") // temperature
        .group_end_with("?")
        .expression("#([^#]+)") // status
        .number("#d+") // number of records
        .compile()
});

static PATTERN_POSITION: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("#")
        .number("(?:(dd|dddd)|x*)") // cell or voltage
        .group_begin()
        .text("#")
        .group_begin()
        .number("(d+),") // mcc
        .number("(d+),") // mnc
        .number("(x+),") // lac
        .number("(x+)") // cell id
        .group_end_with("?")
        .group_end_with("?")
        .text("$GPRMC,")
        .number("(?:(dd)(dd)(dd).d+)?,") // time (hhmmss.sss)
        .expression("([AVL]),") // validity
        .group_begin()
        .number("(d+)(dd.d+),") // latitude
        .expression("([NS]),")
        .number("(d+)(dd.d+),") // longitude
        .number("([EW]),")
        .number("(d+.?d*)?,") // speed
        .number("(d+.?d*)?,") // course
        .number("(dd)(dd)(dd)") // date (ddmmyy)
        .group_end_with("?")
        .any()
        .compile()
});

static PATTERN_WIFI: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("#")
        .number("(?:(dd|dddd)|x+)") // cell or voltage
        .expression("#?")
        .group_begin()
        .number("(d+),") // mcc
        .number("(d+),") // mnc
        .number("(x+),") // lac
        .number("(x+)") // cell id
        .group_end_with("?")
        .text("$WIFI,")
        .number("(dd)(dd)(dd).d+,") // time (hhmmss.sss)
        .expression("[AVL],") // validity
        .expression("(.*)") // access points
        .number("(dd)(dd)(dd)") // date (ddmmyy)
        .text("*")
        .number("xx") // checksum
        .compile()
});

struct Tlt2hDecoder;

/// Values of the header that belong to every position.
#[derive(Default)]
struct Telemetry {
    door: Option<bool>,
    adc: Option<f64>,
    power: Option<f64>,
    battery: Option<f64>,
    temperature: Option<f64>,
}

impl ProtocolDecoder for Tlt2hDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let text = message.into_text()?;
        let sentence = java_trim(&text);

        let (header, _) = sentence.split_once('\r').context("message without a header")?;
        let mut parser = Parser::new(&PATTERN_HEADER, header);
        if !parser.matches() {
            return Ok(None);
        }

        let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };

        let mut telemetry = Telemetry::default();
        if parser.has_next_n(5) {
            telemetry = Telemetry {
                door: Some(parser.next_int_or(0)? == 1),
                adc: Some(parser.next_int_or(0)? as f64 / 10.0),
                power: Some(parser.next_int_or(0)? as f64 / 10.0),
                battery: Some(parser.next_int_or(0)? as f64 / 10.0),
                temperature: Some(parser.next_int_or(0)? as f64 / 10.0),
            };
        }

        let status = parser.next_str()?;

        let mut body = sentence.split_once('\n').map_or(sentence, |(_, body)| body);
        if sentence.ends_with("##") {
            body = java::substring(body, 0, java::len(body) - 4)?;
        }

        let mut positions = Vec::new();
        for message in java::split(body, "\r\n") {
            let mut position = ctx.new_position(&session);

            let decoded = if message.contains("$GPRMC") {
                decode_location(ctx, &mut position, message)?
            } else if message.contains("$WIFI") {
                decode_wifi(ctx, &mut position, message)?
            } else {
                ctx.last_location(&mut position, None);
                true
            };
            if !decoded {
                continue;
            }

            position.set(Position::KEY_DOOR, telemetry.door);
            position.set(format!("{}1", Position::PREFIX_ADC), telemetry.adc);
            position.set(Position::KEY_POWER, telemetry.power);
            position.set(Position::KEY_BATTERY, telemetry.battery);
            position.set(format!("{}1", Position::PREFIX_TEMP), telemetry.temperature);
            decode_status(&mut position, status);

            positions.push(position);
        }

        Ok((!positions.is_empty()).then_some(positions))
    }
}

fn decode_status(position: &mut Position, status: &str) {
    match status {
        "AUTOSTART" | "AUTO" => position.set(Position::KEY_IGNITION, true),
        "AUTOSTOP" | "AUTOLOW" => position.set(Position::KEY_IGNITION, false),
        "TOWED" => position.add_alarm(Position::ALARM_TOW),
        "SHAKE" => position.add_alarm(Position::ALARM_VIBRATION),
        "SOS" => position.add_alarm(Position::ALARM_SOS),
        "DEF" => position.add_alarm(Position::ALARM_POWER_CUT),
        "BLP" => position.add_alarm(Position::ALARM_LOW_BATTERY),
        "CLP" => position.add_alarm(Position::ALARM_LOW_POWER),
        "OS" => position.add_alarm(Position::ALARM_GEOFENCE_EXIT),
        "RS" => position.add_alarm(Position::ALARM_GEOFENCE_ENTER),
        "OVERSPEED" => position.add_alarm(Position::ALARM_OVERSPEED),
        _ => {}
    }
}

fn decode_voltage(position: &mut Position, parser: &mut Parser) -> Result<()> {
    if let Some(voltage) = parser.next_int()? {
        let voltage = if voltage > 100 { voltage as f64 / 1000.0 } else { voltage as f64 / 10.0 };
        position.set(Position::KEY_BATTERY, voltage);
    }
    Ok(())
}

fn decode_cell(network: &mut Network, parser: &mut Parser) -> Result<()> {
    network.add_cell_tower(CellTower::new(
        parser.next_int_or(0)?,
        parser.next_int_or(0)?,
        parser.next_hex_int_or(0)?,
        parser.next_hex_int_or(0)? as i64,
    ));
    Ok(())
}

/// Returns false when the message has another format.
fn decode_location(ctx: &Context, position: &mut Position, message: &str) -> Result<bool> {
    let mut parser = Parser::new(&PATTERN_POSITION, message);
    if !parser.matches() {
        return Ok(false);
    }

    decode_voltage(position, &mut parser)?;

    if parser.has_next_n(4) {
        let mut network = Network::new();
        decode_cell(&mut network, &mut parser)?;
        position.set_network(network);
    }

    let mut builder = DateBuilder::new();
    if parser.has_next_n(3) {
        builder = builder.set_time(parser.next_int_or(0)?, parser.next_int_or(0)?, parser.next_int_or(0)?);
    }

    position.set_valid(parser.next() == Some("A"));

    if parser.has_next() {
        position.set_latitude(parser.next_coordinate()?)?;
        position.set_longitude(parser.next_coordinate()?)?;
        position.set_speed(parser.next_double_or(0.0)?);
        position.set_course(parser.next_double_or(0.0)?);

        builder = builder.set_date_reverse(parser.next_int_or(0)?, parser.next_int_or(0)?, parser.next_int_or(0)?);
        position.set_time(builder.get_date());
    } else {
        ctx.last_location(position, None);
    }

    Ok(true)
}

/// Returns false when the message has another format.
fn decode_wifi(ctx: &Context, position: &mut Position, message: &str) -> Result<bool> {
    let mut parser = Parser::new(&PATTERN_WIFI, message);
    if !parser.matches() {
        return Ok(false);
    }

    decode_voltage(position, &mut parser)?;

    let mut network = Network::new();
    if parser.has_next_n(4) {
        decode_cell(&mut network, &mut parser)?;
    }

    let builder = DateBuilder::new().set_time(parser.next_int_or(0)?, parser.next_int_or(0)?, parser.next_int_or(0)?);

    for point in java::split(parser.next_str()?, ",").chunks_exact(2) {
        let mac = format_mac(java::at(point, 1)?)?;
        network.add_wifi_access_point(WifiAccessPoint::new(mac, java::parse_int(java::at(point, 0)?)?));
    }
    position.set_network(network);

    let builder = builder.set_date_reverse(parser.next_int_or(0)?, parser.next_int_or(0)?, parser.next_int_or(0)?);
    ctx.last_location(position, builder.get_date());

    Ok(true)
}

/// Java `value.replaceAll("(..)", "$1:").substring(0, 17)`.
fn format_mac(value: &str) -> Result<String> {
    let mut spaced = String::new();
    for (i, c) in value.chars().enumerate() {
        spaced.push(c);
        if i % 2 != 0 {
            spaced.push(':');
        }
    }
    java::substring(&spaced, 0, 17).map(str::to_owned)
}

fleet_core::protocol_test!("tlt2h", |pipeline, class, _args| match class {
    "Tlt2hProtocolDecoder" => {
        pipeline.decoder(Tlt2hDecoder);
    }
    other => panic!("{other}"),
});
