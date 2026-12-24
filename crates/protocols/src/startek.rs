// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2021 - 2024 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("startek")
        .data_commands(&[
            Command::TYPE_CUSTOM,
            Command::TYPE_OUTPUT_CONTROL,
            Command::TYPE_ENGINE_STOP,
            Command::TYPE_ENGINE_RESUME,
        ])
        .tcp(|pipeline, _config| {
            pipeline
                .frame(StartekFrameDecoder)
                .string_encoder()
                .string_decoder()
                .encoder(StartekEncoder)
                .decoder(StartekDecoder);
        })
}

struct StartekFrameDecoder;

impl FrameDecoder for StartekFrameDecoder {
    fn decode(&mut self, _ctx: &mut Context, buf: &mut ByteBuf) -> Result<Option<ByteBuf>> {
        if buf.readable_bytes() < 10 {
            return Ok(None);
        }

        let length_index = buf.reader_index() + 3;
        let divider_index = buf.index_of(length_index, buf.writer_index(), b',');
        if divider_index > 0 {
            let length_offset = divider_index - buf.reader_index() + 4;
            let text = buf.get_string(length_index, divider_index - length_index)?;
            let length = length_offset.wrapping_add(java::parse_int(&text)?);
            if buf.readable_bytes() >= length {
                return buf.read_slice(length).map(Some);
            }
        }

        Ok(None)
    }
}

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("&&")
        .expression(".") // index
        .number("d+,") // length
        .number("(d+),") // imei
        .number("(xxx),") // type
        .expression("(.+)") // content
        .number("xx") // checksum
        .text("\r\n")
        .compile()
});

static PATTERN_POSITION: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .number("(d+),") // event
        .expression("([^,]+)?,") // event data
        .number("(dd)(dd)(dd)") // date (yyymmdd)
        .number("(dd)(dd)(dd),") // time (hhmmss)
        .expression("([AV]),") // valid
        .number("(-?d+.d+),") // longitude
        .number("(-?d+.d+),") // latitude
        .number("(d+),") // satellites
        .number("(d+.d+),") // hdop
        .number("(d+),") // speed
        .number("(d+),") // course
        .number("(-?d+),") // altitude
        .number("(d+),") // odometer
        .number("(d+)|") // mcc
        .number("(d+)|") // mnc
        .number("(x+)|") // lac
        .number("(x+),") // cid
        .number("(d+),") // rssi
        .number("(x+),") // status
        .number("(x+),") // inputs
        .number("(x+),") // outputs
        .number("(x+)|") // power
        .number("(x+)") // battery
        .expression("([^,]+)?") // adc
        .group_begin()
        .number(",d+") // extended
        .expression(",([^,]+)?") // fuel
        .group_begin()
        .expression(",([^,]+)?") // temperature
        .group_begin()
        .text(",")
        .group_begin()
        .number("(d+)?|") // rpm
        .number("(d+)?|") // engine load
        .number("(d+)?|") // maf flow
        .number("(d+)?|") // intake pressure
        .number("(d+)?|") // intake temperature
        .number("(d+)?|") // throttle
        .number("(d+)?|") // coolant temperature
        .number("(d+)?|") // instant fuel
        .number("(d+)[%L]") // fuel level
        .optional()
        .group_end_with("?")
        .expression(",([^,]{20,})") // driver id
        .optional()
        .number(",(d+)") // hours
        .optional()
        .group_end_with("?")
        .group_end_with("?")
        .group_end_with("?")
        .any()
        .compile()
});

fn decode_alarm(value: i32) -> Option<&'static str> {
    Some(match value {
        1 => Position::ALARM_SOS,
        5 | 6 => Position::ALARM_DOOR,
        17 => Position::ALARM_LOW_POWER,
        18 => Position::ALARM_POWER_CUT,
        19 => Position::ALARM_POWER_RESTORED,
        39 => Position::ALARM_ACCELERATION,
        40 => Position::ALARM_BRAKING,
        41 => Position::ALARM_CORNERING,
        _ => return None,
    })
}

struct StartekDecoder;

impl ProtocolDecoder for StartekDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let sentence = message.into_text()?;
        let mut parser = Parser::new(&PATTERN, &sentence);
        if !parser.matches() {
            return Ok(None);
        }

        let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };

        let kind = parser.next_str()?;
        let content = parser.next_str()?;
        match kind {
            "000" => decode_position(ctx, &session, content),
            "710" => decode_serial(ctx, &session, content),
            _ => {
                let mut position = ctx.new_position(&session);
                ctx.last_location(&mut position, None);
                position.set(Position::KEY_TYPE, kind);
                position.set(Position::KEY_RESULT, content);
                Ok(Some(vec![position]))
            }
        }
    }
}

/// Splits an indexed value such as `01F2` into a decimal index and a hexadecimal number.
fn parse_indexed(text: &str) -> Result<(i32, i32)> {
    let index = java::parse_int(java::substring(text, 0, 2)?)?;
    Ok((index, java::parse_int_radix(java::substring_from(text, 2)?, 16)?))
}

fn decode_position(ctx: &mut Context, session: &DeviceSession, content: &str) -> Decoded {
    let mut parser = Parser::new(&PATTERN_POSITION, content);
    if !parser.matches() {
        return Ok(None);
    }

    let mut position = ctx.new_position(session);

    let event = parser.next_int_or(0)?;
    let event_data = parser.next();
    position.set(Position::KEY_EVENT, event);
    if event == 53 {
        position.set(Position::KEY_DRIVER_UNIQUE_ID, event_data);
    } else {
        position.add_alarm(decode_alarm(event));
    }

    position.set_time(parser.next_date_time()?);
    position.set_valid(parser.next() == Some("A"));
    position.set_latitude(parser.next_double_or(0.0)?)?;
    position.set_longitude(parser.next_double_or(0.0)?)?;

    position.set(Position::KEY_SATELLITES, parser.next_int()?);
    position.set(Position::KEY_HDOP, parser.next_double()?);

    position.set_speed(units::knots_from_kph(parser.next_int_or(0)? as f64));
    position.set_course(parser.next_int_or(0)? as f64);
    position.set_altitude(parser.next_int_or(0)? as f64);

    position.set(Position::KEY_ODOMETER, parser.next_long()?);

    position.set_network(Network::from(CellTower::with_signal(
        parser.next_int_or(0)?,
        parser.next_int_or(0)?,
        parser.next_hex_int_or(0)?,
        parser.next_hex_int_or(0)? as i64,
        parser.next_int_or(0)?,
    )));

    position.set(Position::KEY_STATUS, parser.next_hex_int()?);

    let input = parser.next_hex_int_or(0)?;
    let output = parser.next_hex_int_or(0)?;
    position.set(Position::KEY_IGNITION, bits::check(input, 1));
    position.set(Position::KEY_DOOR, bits::check(input, 2));
    position.set(Position::KEY_INPUT, input);
    position.set(Position::KEY_OUTPUT, output);

    position.set(Position::KEY_POWER, parser.next_hex_int_or(0)? as f64 / 100.0);
    position.set(Position::KEY_BATTERY, parser.next_hex_int_or(0)? as f64 / 100.0);

    if parser.has_next() {
        let values = java::split(parser.next_str()?, "|");
        for (i, value) in values.iter().enumerate().skip(1) {
            let value = java::parse_int_radix(value, 16)?;
            position.set(format!("{}{}", Position::PREFIX_ADC, i + 1), value as f64 / 100.0);
        }
    }

    if parser.has_next() {
        for fuel in java::split(parser.next_str()?, "|") {
            let (index, value) = parse_indexed(fuel)?;
            position.set(format!("fuel{index}"), value as f64 / 10.0);
        }
    }

    if parser.has_next() {
        for temperature in java::split(parser.next_str()?, "|") {
            let (index, value) = parse_indexed(temperature)?;
            let mut converted = bits::to(value, 15) as f64;
            if bits::check(value, 15) {
                converted = -converted;
            }
            position.set(format!("{}{index}", Position::PREFIX_TEMP), converted / 10.0);
        }
    }

    if parser.has_next_any(9) {
        position.set(Position::KEY_RPM, parser.next_int()?);
        position.set(Position::KEY_ENGINE_LOAD, parser.next_int()?);
        position.set("airFlow", parser.next_int()?);
        position.set("airPressure", parser.next_int()?);
        position.set("airTemp", parser.next_int()?.map(|value| value.wrapping_sub(40)));
        position.set(Position::KEY_THROTTLE, parser.next_int()?);
        position.set(Position::KEY_COOLANT_TEMP, parser.next_int()?.map(|value| value.wrapping_sub(40)));
        position.set(Position::KEY_FUEL_CONSUMPTION, parser.next_int()?.map(|value| value as f64 / 10.0));
        position.set(Position::KEY_FUEL, parser.next_int()?);
    }

    if parser.has_next() {
        position.set(Position::KEY_DRIVER_UNIQUE_ID, parser.next());
    }

    position.set(Position::KEY_HOURS, parser.next_int()?.map(|value| value as i64 * 1000));

    Ok(Some(vec![position]))
}

fn decode_serial(ctx: &mut Context, session: &DeviceSession, content: &str) -> Decoded {
    let mut position = ctx.new_position(session);

    ctx.last_location(&mut position, None);

    for frame in java::split(content, "\r\n") {
        let values = java::split(frame, ",");
        let int = |index| java::parse_int(java::at(&values, index)?);
        let double = |index| java::parse_double(java::at(&values, index)?);
        match java::at(&values, 0)? {
            // Not read: 1 speed, 3 fuel consumption, 5 to 8 axle weights, 9 turbo pressure, 11 accelerator pedal,
            // 13 firmware version, 15 coolant level, 17 oil level, 19 air inlet pressure, 20 secondary fuel tank,
            // 21 current gear, 22 seatbelt, 24 wet tank air pressure, 25 pto state, 27 brake pedal, 29 fuel type
            "T1" => {
                position.set(Position::KEY_RPM, double(2)?);
                position.set(Position::KEY_FUEL, double(4)?);
                position.set(Position::KEY_COOLANT_TEMP, int(10)?);
                position.set("torque", int(12)?);
                position.set(Position::KEY_POWER, double(14)?);
                position.set("oilTemp", double(16)?);
                position.set(Position::KEY_THROTTLE, double(18)?);
                position.set("oilPressure", int(23)?);
                let ignition = int(26)?;
                if ignition < 2 {
                    position.set(Position::KEY_IGNITION, ignition > 0);
                }
                position.set("catalystLevel", double(28)?);
            }
            // Not read: 2 total fuel, 3 fuel used cruise, 4 fuel used drive, 7 total idle time, 8 total time pto,
            // 9 time cruise, 15 brake applications, 16 clutch applications, 18 time torque,
            // 20 total cruise control distance, 22 total drive time
            "T2" => {
                position.set(Position::KEY_ODOMETER, double(1)? * 1000.0);
                position.set(Position::KEY_HOURS, int(17)?);
                position.set(Position::KEY_FUEL_CONSUMPTION, double(19)?);
                position.set(Position::KEY_FUEL_USED, double(21)?);
            }
            _ => {}
        }
    }

    Ok(Some(vec![position]))
}

struct StartekEncoder;

impl ProtocolEncoder for StartekEncoder {
    fn encode(&mut self, ctx: &mut Context, command: &mut Command) -> Result<Option<Message>> {
        let payload = match command.kind.as_str() {
            Command::TYPE_CUSTOM => command.text(Command::KEY_DATA),
            Command::TYPE_OUTPUT_CONTROL => {
                format!("900,{},{}", command.text(Command::KEY_INDEX), command.text(Command::KEY_DATA))
            }
            Command::TYPE_ENGINE_STOP => "900,1,1".to_owned(),
            Command::TYPE_ENGINE_RESUME => "900,1,0".to_owned(),
            _ => return Ok(None),
        };
        let unique_id = ctx.unique_id(command.device_id)?;
        let length = 1 + java::len(&unique_id) + 1 + java::len(&payload);
        let sentence = format!("$$:{length},{unique_id},{payload}");
        let checksum = checksum::modulo256(ByteBuf::from(sentence.as_str()).as_slice());
        Ok(Some(format!("{sentence}{checksum:02X}\r\n").into()))
    }
}

fleet_core::protocol_test!("startek", |pipeline, class, _args| match class {
    "StartekFrameDecoder" => {
        pipeline.frame(StartekFrameDecoder);
    }
    "StartekProtocolDecoder" => {
        pipeline.decoder(StartekDecoder);
    }
    "StartekProtocolEncoder" => {
        pipeline.encoder(StartekEncoder);
    }
    other => panic!("{other}"),
});
