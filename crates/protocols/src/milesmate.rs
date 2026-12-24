// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2018 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("milesmate").tcp(|pipeline, _config| {
        pipeline
            .frame(LineBasedFrameDecoder::new(MAX_FRAME_LENGTH))
            .string_encoder()
            .string_decoder()
            .decoder(MilesmateDecoder);
    })
}

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("ApiString={")
        .number("A:(d+),") // imei
        .number("B:(d+.d+),") // battery
        .number("C:(d+.d+),") // adc
        .number("D:(dd)(dd)(dd),") // time (hhmmss)
        .number("E:(dd)(dd.d+)([NS]),") // latitude
        .number("F:(ddd)(dd.d+)([EW]),") // longitude
        .number("G:(d+.d+),") // speed
        .number("H:(dd)(dd)(dd),") // date (ddmmyy)
        .expression("I:[GL],") // location source
        .number("J:(d{8}),") // flags
        .number("K:(d{7})") // flags
        .expression("([AV]),") // validity
        .number("L:d{4},") // pin
        .number("M:(d+.d+)") // course
        .text("}")
        .compile()
});

struct MilesmateDecoder;

impl ProtocolDecoder for MilesmateDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let sentence = message.into_text()?;
        let mut parser = Parser::new(&PATTERN, &sentence);
        if !parser.matches() {
            return Ok(None);
        }

        ctx.write("+##Received OK\n");

        let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };
        let mut position = ctx.new_position(&session);

        position.set(Position::KEY_BATTERY, parser.next_double()?);
        position.set(format!("{}1", Position::PREFIX_ADC), parser.next_double()?);

        let date_builder =
            DateBuilder::new().set_time(parser.next_int_or(0)?, parser.next_int_or(0)?, parser.next_int_or(0)?);

        position.set_latitude(parser.next_coordinate()?)?;
        position.set_longitude(parser.next_coordinate()?)?;
        position.set_speed(units::knots_from_kph(parser.next_double_or(0.0)?));

        let date_builder =
            date_builder.set_date_reverse(parser.next_int_or(0)?, parser.next_int_or(0)?, parser.next_int_or(0)?);
        position.set_time(date_builder.get_date());

        let flags = parser.next_str()?;
        position.set(Position::KEY_IGNITION, java::char_at(flags, 0)? == '1');
        if java::char_at(flags, 1)? == '1' {
            position.add_alarm(Position::ALARM_SOS);
        }
        position.set(Position::KEY_CHARGE, java::char_at(flags, 5)? == '1');
        if java::char_at(flags, 7)? == '1' {
            position.add_alarm(Position::ALARM_OVERSPEED);
        }

        let flags = parser.next_str()?;
        position.set(Position::KEY_BLOCKED, java::char_at(flags, 0)? == '1');
        if java::char_at(flags, 1)? == '1' {
            position.add_alarm(Position::ALARM_TOW);
        }

        position.set_valid(parser.next() == Some("A"));

        position.set_course(parser.next_double_or(0.0)?);

        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("milesmate", |pipeline, class, _args| match class {
    "MilesmateProtocolDecoder" => {
        pipeline.decoder(MilesmateDecoder);
    }
    other => panic!("{other}"),
});
