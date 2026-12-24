// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2018 - 2022 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("c2stek").tcp(|pipeline, _config| {
        pipeline
            .frame(CharacterDelimiterFrameDecoder::new(MAX_FRAME_LENGTH, &["$AP"]).keep_delimiter())
            .string_encoder()
            .string_decoder()
            .decoder(C2stekDecoder);
    })
}

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("PA$")
        .number("(d+)") // imei
        .text("$")
        .expression(".#") // data type
        .number("(dd)(dd)(dd)#") // date (yymmdd)
        .number("(dd)(dd)(dd)#") // time (hhmmss)
        .number("([01])#") // valid
        .number("([+-]?d+.d+)#") // latitude
        .number("([+-]?d+.d+)#") // longitude
        .number("(d+.d+)#") // speed
        .number("(d+.d+)#") // course
        .number("(-?d+.d+)#") // altitude
        .number("(d+)#") // battery
        .number("d+#") // geo area alarm
        .number("(x+)") // alarm
        .group_begin()
        .number("#([01])?") // armed
        .number("([01])") // door
        .number("([01])#") // ignition
        .group_end_with("?")
        .any()
        .text("$AP")
        .compile()
});

struct C2stekDecoder;

fn decode_alarm(alarm: i32) -> Option<&'static str> {
    match alarm {
        0x2 => Some(Position::ALARM_VIBRATION),
        0x3 => Some(Position::ALARM_POWER_CUT),
        0x4 => Some(Position::ALARM_OVERSPEED),
        0x5 => Some(Position::ALARM_SOS),
        0x6 => Some(Position::ALARM_DOOR),
        0xA => Some(Position::ALARM_LOW_BATTERY),
        0xB => Some(Position::ALARM_FAULT),
        _ => None,
    }
}

impl ProtocolDecoder for C2stekDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let sentence = message.into_text()?;
        if sentence.contains("$20$") {
            ctx.write(sentence.as_str());
        }

        let mut parser = Parser::new(&PATTERN, &sentence);
        if !parser.matches() {
            return Ok(None);
        }

        let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };
        let mut position = ctx.new_position(&session);

        position.set_time(parser.next_date_time()?);
        position.set_valid(parser.next_int_or(0)? > 0);
        position.set_latitude(parser.next_double_or(0.0)?)?;
        position.set_longitude(parser.next_double_or(0.0)?)?;
        position.set_speed(units::knots_from_kph(parser.next_double_or(0.0)?));
        position.set_course(parser.next_double_or(0.0)?);
        position.set_altitude(parser.next_double_or(0.0)?);

        position.set(Position::KEY_BATTERY, parser.next_int_or(0)? as f64 / 1000.0);
        position.add_alarm(decode_alarm(parser.next_hex_int_or(0)?));

        if parser.has_next() {
            position.set(Position::KEY_ARMED, parser.next_int_or(0)? > 0);
        }
        if parser.has_next_n(2) {
            position.set(Position::KEY_DOOR, parser.next_int_or(0)? > 0);
            position.set(Position::KEY_IGNITION, parser.next_int_or(0)? > 0);
        }

        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("c2stek", |pipeline, class, _args| match class {
    "C2stekProtocolDecoder" => {
        pipeline.decoder(C2stekDecoder);
    }
    other => panic!("{other}"),
});
