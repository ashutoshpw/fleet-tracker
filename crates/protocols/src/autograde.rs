// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2016 - 2018 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("autograde").tcp(|pipeline, _config| {
        pipeline
            .frame(CharacterDelimiterFrameDecoder::new(MAX_FRAME_LENGTH, &[")"]))
            .string_decoder()
            .string_encoder()
            .decoder(AutoGradeDecoder);
    })
}

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("(")
        .number("d{12}") // index
        .number("(d{15})") // imei
        .number("(dd)(dd)(dd)") // date (ddmmyy)
        .expression("([AV])") // validity
        .number("(d+)(dd.d+)([NS])") // latitude
        .number("(d+)(dd.d+)([EW])") // longitude
        .number("([d.]{5})") // speed
        .number("(dd)(dd)(dd)") // time (hhmmss)
        .number("([d.]{6})") // course
        .expression("(.)") // status
        .number("A(xxxx)")
        .number("B(xxxx)")
        .number("C(xxxx)")
        .number("D(xxxx)")
        .number("E(xxxx)")
        .number("K(xxxx)")
        .number("L(xxxx)")
        .number("M(xxxx)")
        .number("N(xxxx)")
        .number("O(xxxx)")
        .any()
        .compile()
});

struct AutoGradeDecoder;

impl ProtocolDecoder for AutoGradeDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let sentence = message.into_text()?;
        let mut parser = Parser::new(&PATTERN, &sentence);
        if !parser.matches() {
            return Ok(None);
        }

        let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };
        let mut position = ctx.new_position(&session);

        let date_builder =
            DateBuilder::new().set_date_reverse(parser.next_int_or(0)?, parser.next_int_or(0)?, parser.next_int_or(0)?);

        position.set_valid(parser.next_str()? == "A");
        position.set_latitude(parser.next_coordinate()?)?;
        position.set_longitude(parser.next_coordinate()?)?;
        position.set_speed(parser.next_double_or(0.0)?);

        let date_builder =
            date_builder.set_time(parser.next_int_or(0)?, parser.next_int_or(0)?, parser.next_int_or(0)?);
        position.set_time(date_builder.get_date());

        position.set_course(parser.next_double_or(0.0)?);

        // A Java `char` is a UTF-16 unit.
        let status = parser.next_str()?.encode_utf16().next().context("missing status")? as i32;
        position.set(Position::KEY_STATUS, status);
        position.set(Position::KEY_IGNITION, bits::check(status, 0));

        for i in 1..=5 {
            position.set(format!("{}{i}", Position::PREFIX_ADC), parser.next());
        }

        for i in 1..=5 {
            position.set(format!("can{i}"), parser.next());
        }

        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("autograde", |pipeline, class, _args| match class {
    "AutoGradeProtocolDecoder" => {
        pipeline.decoder(AutoGradeDecoder);
    }
    other => panic!("{other}"),
});
