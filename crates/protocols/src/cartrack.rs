// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2014 - 2018 Anton Tananaev (anton@traccar.org),
// Copyright 2014 Rohit, Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("cartrack").tcp(|pipeline, _config| {
        pipeline
            .frame(CharacterDelimiterFrameDecoder::new(MAX_FRAME_LENGTH, &["##"]))
            .string_decoder()
            .string_encoder()
            .decoder(CarTrackDecoder);
    })
}

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("$$") // header
        .number("(d+)") // device id
        .text("?")
        .expression("*")
        .text("&A")
        .number("(dddd)") // command
        .text("&B")
        .number("(dd)(dd)(dd).(ddd),") // time (hhmmss.sss)
        .expression("([AV]),") // validity
        .number("(dd)(dd.dddd),") // latitude
        .expression("([NS]),")
        .number("(ddd)(dd.dddd),") // longitude
        .expression("([EW]),")
        .number("(d+.d*)?,") // speed
        .number("(d+.d*)?,") // course
        .number("(dd)(dd)(dd)") // date (ddmmyy)
        .any()
        .expression("&C([^&]*)") // io
        .expression("&D([^&]*)") // odometer
        .expression("&E([^&]*)") // alarm
        .expression("&Y([^&]*)")
        .optional() // adc
        .compile()
});

struct CarTrackDecoder;

impl ProtocolDecoder for CarTrackDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let sentence = message.into_text()?;
        let mut parser = Parser::new(&PATTERN, &sentence);
        if !parser.matches() {
            return Ok(None);
        }

        let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };
        let mut position = ctx.new_position(&session);

        position.set(Position::KEY_COMMAND, parser.next());

        let builder = DateBuilder::new().set_time_millis(
            parser.next_int_or(0)?,
            parser.next_int_or(0)?,
            parser.next_int_or(0)?,
            parser.next_int_or(0)?,
        );

        position.set_valid(parser.next() == Some("A"));
        position.set_latitude(parser.next_coordinate()?)?;
        position.set_longitude(parser.next_coordinate()?)?;
        position.set_speed(parser.next_double_or(0.0)?);
        position.set_course(parser.next_double_or(0.0)?);

        let builder = builder.set_date_reverse(parser.next_int_or(0)?, parser.next_int_or(0)?, parser.next_int_or(0)?);
        position.set_time(builder.get_date());

        position.set(format!("{}1", Position::PREFIX_IO), parser.next());

        // The device writes the hex digits A to F as the characters that follow 9 in ASCII.
        let odometer: String = parser
            .next_str()?
            .chars()
            .map(|c| match c {
                ':' => 'A',
                ';' => 'B',
                '<' => 'C',
                '=' => 'D',
                '>' => 'E',
                '?' => 'F',
                other => other,
            })
            .collect();
        position.set(Position::KEY_ODOMETER, java::parse_int_radix(&odometer, 16)?);

        parser.next(); // there is no meaningful alarms
        position.set(format!("{}1", Position::PREFIX_ADC), parser.next());

        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("cartrack", |pipeline, class, _args| match class {
    "CarTrackProtocolDecoder" => {
        pipeline.decoder(CarTrackDecoder);
    }
    other => panic!("{other}"),
});
