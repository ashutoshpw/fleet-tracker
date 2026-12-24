// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2022 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("bstpl").tcp(|pipeline, _config| {
        pipeline
            .frame(CharacterDelimiterFrameDecoder::new(MAX_FRAME_LENGTH, &["#"]))
            .string_encoder()
            .string_decoder()
            .decoder(BstplDecoder);
    })
}

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("BSTPL$") // header
        .number("(d),") // type
        .expression("([^,]+),") // device id
        .expression("([AV]),") // validity
        .number("(dd)(dd)(dd),") // date (ddmmyy)
        .number("(dd)(dd)(dd),") // time (hhmmss)
        .number("(d+.d+),([0NS]),") // latitude
        .number("(d+.d+),([0EW]),") // longitude
        .number("(d+),") // speed
        .number("(d+),") // odometer
        .number("(d+),") // course
        .number("(d+),") // satellites
        .group_begin()
        .number("([01]),") // box open
        .number("(d+),") // rssi
        .number("([01]),") // charge
        .number("([01]),") // ignition
        .number("([01]),") // engine
        .number("([01]),") // locked
        .number("(d+.d+),") // adc
        .number("d+,") // reserved
        .number("(d+.d+),") // battery
        .expression("([^,]+),") // firmware
        .number("([^,]+),") // iccid
        .number("(d+.d+)") // power
        .or()
        .number("(d+),") // rssi
        .number("([01]),") // box open
        .number("(d+.d+),") // battery
        .number("([01]),") // charge
        .number("([01]),") // ignition
        .number("(d+.d+),") // power
        .number("(d+),") // altitude
        .number("[01],") // reserved
        .expression("([^,]+),") // firmware
        .number("([^,]+),") // iccid
        .text("{")
        .number("(d+),") // rpm
        .number("(d+),") // can odometer
        .number("(d+),") // fuel
        .number("(d+),") // gear
        .number("(d+.d+),") // engine temperature
        .number("(d+.d+)") // coolant temperature
        .text("}")
        .group_end()
        .compile()
});

fn decode_alarm(value: i32) -> Option<&'static str> {
    match value {
        4 => Some(Position::ALARM_LOW_BATTERY),
        5 => Some(Position::ALARM_ACCELERATION),
        6 => Some(Position::ALARM_BRAKING),
        7 => Some(Position::ALARM_OVERSPEED),
        9 => Some(Position::ALARM_SOS),
        _ => None,
    }
}

struct BstplDecoder;

impl ProtocolDecoder for BstplDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let sentence = message.into_text()?;
        let mut parser = Parser::new(&PATTERN, &sentence);
        if !parser.matches() {
            return Ok(None);
        }

        let kind = parser.next_int_or(0)?;

        let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };
        let mut position = ctx.new_position(&session);

        position.add_alarm(decode_alarm(kind));

        position.set_valid(parser.next_str()? == "A");
        position.set_time(parser.next_date_time_as(DateTimeFormat::DmyHms)?);
        position.set_latitude(parser.next_coordinate_as(CoordinateFormat::DegHem)?)?;
        position.set_longitude(parser.next_coordinate_as(CoordinateFormat::DegHem)?)?;
        position.set_speed(units::knots_from_kph(parser.next_int_or(0)? as f64));

        position.set(Position::KEY_ODOMETER, parser.next_int_or(0)? as i64 * 1000);

        position.set_course(parser.next_int_or(0)? as f64);

        position.set(Position::KEY_SATELLITES, parser.next_int()?);

        if parser.has_next_n(11) {
            let box_open = parser.next_int_or(0)? > 0;
            if kind == 8 && box_open {
                position.add_alarm(Position::ALARM_TAMPERING);
            }
            position.set("boxOpen", box_open);

            position.set(Position::KEY_RSSI, parser.next_int()?);

            let charge = parser.next_int_or(0)? > 0;
            if kind == 3 {
                position.add_alarm(if charge { Position::ALARM_POWER_RESTORED } else { Position::ALARM_POWER_CUT });
            }
            position.set(Position::KEY_CHARGE, charge);

            position.set(Position::KEY_IGNITION, parser.next_int_or(0)? > 0);
            position.set("engine", parser.next_int_or(0)? > 0);
            position.set(Position::KEY_BLOCKED, parser.next_int_or(0)? > 0);
            position.set(format!("{}1", Position::PREFIX_ADC), parser.next_double()?);
            position.set(Position::KEY_BATTERY, parser.next_double()?);
            position.set(Position::KEY_VERSION_FW, parser.next());
            position.set(Position::KEY_ICCID, parser.next());
            position.set(Position::KEY_POWER, parser.next_double()?);
        } else {
            position.set(Position::KEY_RSSI, parser.next_int()?);
            position.set("boxOpen", parser.next_int_or(0)? > 0);
            position.set(Position::KEY_BATTERY, parser.next_double()?);
            position.set(Position::KEY_CHARGE, parser.next_int_or(0)? > 0);
            position.set(Position::KEY_IGNITION, parser.next_int_or(0)? > 0);
            position.set(Position::KEY_POWER, parser.next_double()?);
            position.set_altitude(parser.next_int_or(0)? as f64);
            position.set(Position::KEY_VERSION_FW, parser.next());
            position.set(Position::KEY_ICCID, parser.next());

            position.set(Position::KEY_RPM, parser.next_int()?);
            position.set(Position::KEY_OBD_ODOMETER, parser.next_int()?);
            position.set(Position::KEY_FUEL, parser.next_int()?);
            position.set("gear", parser.next_int()?);
            position.set(Position::KEY_ENGINE_TEMP, parser.next_double()?);
            position.set(Position::KEY_COOLANT_TEMP, parser.next_double()?);
        }

        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("bstpl", |pipeline, class, _args| match class {
    "BstplProtocolDecoder" => {
        pipeline.decoder(BstplDecoder);
    }
    other => panic!("{other}"),
});
