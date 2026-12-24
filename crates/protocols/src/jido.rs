// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2021 - 2022 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("jido").tcp(|pipeline, _config| {
        pipeline
            .frame(CharacterDelimiterFrameDecoder::new(MAX_FRAME_LENGTH, &["#"]))
            .string_encoder()
            .string_decoder()
            .decoder(JidoDecoder);
    })
}

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("*")
        .number("(d+),") // imei
        .number("(d+),") // command
        .expression("([AV]),")
        .optional() // validity
        .number("(dd)(dd)(dd),") // date (ddmmyy)
        .number("(dd)(dd)(dd),") // time (hhmmss)
        .number("(d+)(dd.d+),") // latitude
        .expression("([NS]),")
        .number("(d+)(dd.d+),") // longitude
        .expression("([EW]),")
        .group_begin()
        .number("(d+),") // speed
        .number("(d+),") // odometer
        .number("(d+),") // course
        .number("(-?d+),") // altitude
        .number("(d+),") // satellites
        .number("d+,") // gsm 1
        .number("d+,") // gsm 2
        .number("([01]),") // charging
        .number("(d+),") // battery level
        .expression("([YKN]),") // mode
        .number("([01]),") // lock
        .number("[^,]+,") // accelerometer x
        .number("[^,]+,") // accelerometer y
        .number("[^,]+,") // accelerometer z
        .or()
        .expression("[^,]*,") // data
        .group_end()
        .number("xx") // checksum
        .compile()
});

fn decode_alarm(kind: i32) -> Option<&'static str> {
    match kind {
        3 => Some(Position::ALARM_LOW_BATTERY),
        4 => Some(Position::ALARM_TAMPERING),
        _ => None,
    }
}

struct JidoDecoder;

impl ProtocolDecoder for JidoDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let sentence = message.into_text()?;
        let mut parser = Parser::new(&PATTERN, &sentence);
        if !parser.matches() {
            return Ok(None);
        }

        let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };
        let mut position = ctx.new_position(&session);

        position.add_alarm(decode_alarm(parser.next_int_or(0)?));

        position.set_valid(parser.next().is_none_or(|validity| validity == "A"));
        position.set_time(parser.next_date_time_as(DateTimeFormat::DmyHms)?);
        position.set_latitude(parser.next_coordinate()?)?;
        position.set_longitude(parser.next_coordinate()?)?;

        if parser.has_next_n(9) {
            position.set_speed(units::knots_from_kph(parser.next_int_or(0)? as f64));
            position.set(Position::KEY_ODOMETER, parser.next_int()?);
            position.set_course(parser.next_int_or(0)? as f64);
            position.set_altitude(parser.next_int_or(0)? as f64);
            position.set(Position::KEY_SATELLITES, parser.next_int()?);
            position.set(Position::KEY_CHARGE, parser.next_int_or(0)? > 0);
            position.set(Position::KEY_BATTERY_LEVEL, parser.next_int()?);
            position.set("mode", parser.next());
            position.set(Position::KEY_BLOCKED, parser.next_int_or(0)? > 0);
        }

        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("jido", |pipeline, class, _args| match class {
    "JidoProtocolDecoder" => {
        pipeline.decoder(JidoDecoder);
    }
    other => panic!("{other}"),
});
