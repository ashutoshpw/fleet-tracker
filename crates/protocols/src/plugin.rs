// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2019 - 2021 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("plugin").tcp(|pipeline, _config| {
        pipeline
            .frame(CharacterDelimiterFrameDecoder::new(MAX_FRAME_LENGTH, &["#"]))
            .string_encoder()
            .string_decoder()
            .decoder(PluginDecoder);
    })
}

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .expression("[^0-9,]*,?")
        .number("([^,]+),") // device id
        .number("(dddd)(dd)(dd)") // date (yyyymmdd)
        .number("(dd)(dd)(dd),") // time (hhmmss)
        .number("(-?d+.d+),") // longitude
        .number("(-?d+.d+),") // latitude
        .number("(d+.?d*),") // speed
        .number("(d+),") // course
        .number("(-?d+),") // altitude
        .number("(-?d+),") // satellites
        .number("d+,") // type
        .number("(d+.?d*),") // odometer
        .number("(d+),") // status
        .number("(d+.?d*),") // fuel
        .expression("[^,]*,")
        .text("0")
        .group_begin()
        .number(",(-?d+.?d*)") // temperature 1
        .number(",(-?d+.?d*)") // temperature 2
        .number(",d+") // oil level
        .number(",(d+)") // rpm
        .number(",(d+)") // obd speed
        .number(",d+") // people up
        .number(",d+") // people down
        .number(",d+") // obd status
        .number(",d+") // fuel intake air temperature
        .number(",(d+)") // throttle
        .number(",(d+)") // battery
        .group_end_with("?")
        .group_begin()
        .text(",+,")
        .number("(d+),") // event
        .group_end_with("?")
        .any()
        .compile()
});

struct PluginDecoder;

impl ProtocolDecoder for PluginDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        ctx.write("$$hb,1#");

        let sentence = message.into_text()?;
        let mut parser = Parser::new(&PATTERN, &sentence);
        if !parser.matches() {
            return Ok(None);
        }

        let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };
        let mut position = ctx.new_position(&session);

        position.set_time(parser.next_date_time()?);
        position.set_longitude(parser.next_double_or(0.0)?)?;
        position.set_latitude(parser.next_double_or(0.0)?)?;
        position.set_speed(units::knots_from_kph(parser.next_double_or(0.0)?));
        position.set_course(parser.next_int_or(0)? as f64);
        position.set_altitude(parser.next_int_or(0)? as f64);

        position.set(Position::KEY_SATELLITES, parser.next_int()?);
        position.set(Position::KEY_ODOMETER, (parser.next_double_or(0.0)? * 1000.0) as i64);

        let status = parser.next_long_or(0)?;
        position.set_valid(bits::check(status, 0));
        position.set(Position::KEY_IGNITION, bits::check(status, 1));
        for i in 0..4 {
            position.set(format!("{}{}", Position::PREFIX_IN, i + 1), bits::check(status, 20 + i));
        }
        position.set(Position::KEY_STATUS, status);

        position.set(Position::KEY_FUEL, parser.next_double()?);

        if parser.has_next_n(6) {
            position.set(format!("{}1", Position::PREFIX_TEMP), parser.next_double()?);
            position.set(format!("{}2", Position::PREFIX_TEMP), parser.next_double()?);
            position.set(Position::KEY_RPM, parser.next_int()?);
            position.set(Position::KEY_OBD_SPEED, parser.next_int()?);
            position.set(Position::KEY_THROTTLE, parser.next_int_or(0)? as f64 / 10.0);
            position.set(Position::KEY_POWER, parser.next_int_or(0)? as f64 / 10.0);
        }

        if let Some(event) = parser.next_int()? {
            match event {
                11317 => position.add_alarm(Position::ALARM_ACCELERATION),
                11319 => position.add_alarm(Position::ALARM_BRAKING),
                _ => {}
            }
            position.set(Position::KEY_EVENT, event);
        }

        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("plugin", |pipeline, class, _args| match class {
    "PluginProtocolDecoder" => {
        pipeline.decoder(PluginDecoder);
    }
    other => panic!("{other}"),
});
