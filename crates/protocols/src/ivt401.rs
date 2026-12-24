// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2017 - 2018 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("ivt401").tcp(|pipeline, _config| {
        pipeline
            .frame(CharacterDelimiterFrameDecoder::new(MAX_FRAME_LENGTH, &[";"]))
            .string_decoder()
            .decoder(Ivt401Decoder);
    })
}

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("(")
        .expression("TL[ABLN],") // header
        .number("(d+),") // imei
        .number("(dd)(dd)(dd),") // date (ddmmyy)
        .number("(dd)(dd)(dd),") // time (hhmmss)
        .number("([-+]d+.d+),") // latitude
        .number("([-+]d+.d+),") // longitude
        .number("(d+),") // speed
        .number("(d+),") // course
        .number("(-?d+.?d*),") // altitude
        .number("d+,") // satellites or battery status
        .number("(d),") // gps status
        .number("(d+),") // rssi
        .number("(d+),") // input
        .number("(d+),") // output
        .number("(d+.d+),") // adc
        .number("(d+.d+),") // power
        .number("(d+.d+),") // battery
        .number("(-?d+.?d*),") // pcb temp
        .expression("([^,]+),") // temp
        .number("(d+),") // movement
        .number("(d+.d+),") // acceleration
        .number("(-?d+),") // tilt
        .number("(d+),") // trip
        .number("(d+),") // odometer
        .group_begin()
        .number("([01]),") // overspeed
        .number("[01],") // input 2 misuse
        .number("[01],") // immobilizer
        .number("[01],") // temperature alert
        .number("[0-2]+,") // geofence
        .number("([0-3]),") // harsh driving
        .number("[01],") // reconnect
        .number("([01]),") // low battery
        .number("([01]),") // power disconnected
        .number("[01],") // gps failure
        .number("([01]),") // towing
        .number("[01],") // server unreachable
        .number("[128],") // sleep mode
        .expression("([^,]+)?,") // driver id
        .number("d+,") // sms count
        .group_end_with("?")
        .any()
        .compile()
});

/// Several sensors come as `M+24.5-10.2`, one as a plain number.
fn decode_temperatures(position: &mut Position, temp: &str) -> Result<()> {
    if !temp.starts_with('M') {
        position.set(format!("{}1", Position::PREFIX_TEMP), java::parse_double(temp)?);
        return Ok(());
    }
    let mut index = 1;
    let mut start = 1;
    while start < temp.len() {
        // Traccar looks for the next minus first, even when a plus comes before it.
        let rest = temp.get(start + 1..).unwrap_or("");
        let end = rest.find('-').or_else(|| rest.find('+')).map_or(temp.len(), |found| start + 1 + found);
        let value = java::parse_double(temp.get(start..end).context("invalid temperature")?)?;
        position.set(format!("{}{index}", Position::PREFIX_TEMP), value);
        index += 1;
        start = end;
    }
    Ok(())
}

struct Ivt401Decoder;

impl ProtocolDecoder for Ivt401Decoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let sentence = message.into_text()?;
        let mut parser = Parser::new(&PATTERN, &sentence);
        if !parser.matches() {
            return Ok(None);
        }

        let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };
        let mut position = ctx.new_position(&session);

        position.set_time(parser.next_date_time_as(DateTimeFormat::DmyHms)?);

        position.set_latitude(parser.next_double_or(0.0)?)?;
        position.set_longitude(parser.next_double_or(0.0)?)?;
        position.set_speed(units::knots_from_kph(parser.next_int_or(0)? as f64));
        position.set_course(parser.next_int_or(0)? as f64);
        position.set_altitude(parser.next_double_or(0.0)?);
        position.set_valid(parser.next_int_or(0)? > 0);

        position.set(Position::KEY_RSSI, parser.next_int()?);

        for (index, value) in parser.next_str()?.chars().enumerate() {
            if matches!(value, '0' | '1') {
                position.set(format!("{}{}", Position::PREFIX_IN, index + 1), value > '0');
            }
        }

        for (index, value) in parser.next_str()?.chars().enumerate() {
            position.set(format!("{}{}", Position::PREFIX_OUT, index + 1), value > '0');
        }

        position.set(format!("{}1", Position::PREFIX_ADC), parser.next_double()?);
        position.set(Position::KEY_POWER, parser.next_double()?);
        position.set(Position::KEY_BATTERY, parser.next_double()?);
        position.set(Position::KEY_DEVICE_TEMP, parser.next_double()?);

        decode_temperatures(&mut position, parser.next_str()?)?;

        position.set(Position::KEY_MOTION, parser.next_int_or(0)? > 0);
        position.set(Position::KEY_ACCELERATION, parser.next_double()?);

        parser.next_int()?; // tilt
        parser.next_int()?; // trip state

        position.set(Position::KEY_ODOMETER, parser.next_long()?);

        if parser.has_next_n(6) {
            if parser.next_int()? == Some(1) {
                position.add_alarm(Position::ALARM_OVERSPEED);
            }
            match parser.next_int_or(0)? {
                1 => position.add_alarm(Position::ALARM_ACCELERATION),
                2 => position.add_alarm(Position::ALARM_BRAKING),
                3 => position.add_alarm(Position::ALARM_CORNERING),
                _ => {}
            }
            for alarm in [Position::ALARM_LOW_BATTERY, Position::ALARM_POWER_CUT, Position::ALARM_TOW] {
                if parser.next_int()? == Some(1) {
                    position.add_alarm(alarm);
                }
            }
            position.set(Position::KEY_DRIVER_UNIQUE_ID, parser.next());
        }

        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("ivt401", |pipeline, class, _args| match class {
    "Ivt401ProtocolDecoder" => {
        pipeline.decoder(Ivt401Decoder);
    }
    other => panic!("{other}"),
});
