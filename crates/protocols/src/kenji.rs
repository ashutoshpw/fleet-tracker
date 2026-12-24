// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2016 Carlos Alvarez (carlos.alvarez.rozas@gmail.com),
// 2016 - 2018 Anton Tananaev (anton@traccar.org), Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("kenji").tcp(|pipeline, _config| {
        pipeline
            .frame(LineBasedFrameDecoder::new(MAX_FRAME_LENGTH))
            .string_decoder()
            .string_encoder()
            .decoder(KenjiDecoder);
    })
}

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text(">")
        .number("C(d{6}),") // device id
        .number("M(x{6}),") // alarm
        .number("O(x{4}),") // output
        .number("I(x{4}),") // input
        .number("D(dd)(dd)(dd),") // time (hhmmss)
        .expression("([AV]),") // valid
        .number("([NS])(dd)(dd.d+),") // latitude
        .number("([EW])(ddd)(dd.d+),") // longitude
        .number("T(d+.d+),") // speed
        .number("H(d+.d+),") // course
        .number("Y(dd)(dd)(dd),") // date (ddmmyy)
        .number("G(d+)") // satellites
        .any()
        .compile()
});

fn decode_alarm(value: i32) -> Option<&'static str> {
    if bits::check(value, 2) {
        Some(Position::ALARM_SOS)
    } else if bits::check(value, 4) {
        Some(Position::ALARM_LOW_BATTERY)
    } else if bits::check(value, 6) {
        Some(Position::ALARM_MOVEMENT)
    } else if bits::check(value, 1) || bits::check(value, 10) || bits::check(value, 11) {
        Some(Position::ALARM_VIBRATION)
    } else {
        None
    }
}

struct KenjiDecoder;

impl ProtocolDecoder for KenjiDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let sentence = message.into_text()?;
        let mut parser = Parser::new(&PATTERN, &sentence);
        if !parser.matches() {
            return Ok(None);
        }

        let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };
        let mut position = ctx.new_position(&session);

        position.add_alarm(decode_alarm(parser.next_hex_int_or(0)?));
        position.set(Position::KEY_OUTPUT, parser.next_hex_int_or(0)?);
        position.set(Position::KEY_INPUT, parser.next_hex_int_or(0)?);

        let date = DateBuilder::new().set_time(parser.next_int_or(0)?, parser.next_int_or(0)?, parser.next_int_or(0)?);

        position.set_valid(parser.next() == Some("A"));

        position.set_latitude(parser.next_coordinate_as(CoordinateFormat::HemDegMin)?)?;
        position.set_longitude(parser.next_coordinate_as(CoordinateFormat::HemDegMin)?)?;
        position.set_speed(parser.next_double_or(0.0)?);
        position.set_course(parser.next_double_or(0.0)?);

        let date = date.set_date_reverse(parser.next_int_or(0)?, parser.next_int_or(0)?, parser.next_int_or(0)?);
        position.set_time(date.get_date());

        position.set(Position::KEY_SATELLITES, parser.next_int_or(0)?);

        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("kenji", |pipeline, class, _args| match class {
    "KenjiProtocolDecoder" => {
        pipeline.decoder(KenjiDecoder);
    }
    other => panic!("{other}"),
});
