// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2017 - 2020 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("oko").tcp(|pipeline, _config| {
        pipeline
            .frame(CharacterDelimiterFrameDecoder::new(MAX_FRAME_LENGTH, &["}"]))
            .string_decoder()
            .decoder(OkoDecoder);
    })
}

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("{")
        .number("(d{15}),")
        .optional() // imei
        .number("(dd)(dd)(dd)(?:.d+)?,") // time
        .expression("([AV]),") // validity
        .number("(dd)(dd.d+),") // latitude
        .expression("([NS]),")
        .number("(ddd)(dd.d+),") // longitude
        .expression("([EW]),")
        .number("(d+.?d*)?,") // speed
        .number("(d+.?d*)?,") // course
        .number("(dd)(dd)(dd),") // date (ddmmyy)
        .number("(d+),") // satellites
        .number("(d+.d+|xx),") // adc
        .number("(xx),") // event
        .number("(d+.d+|xx),") // power
        .number("d") // memory status
        .number(",(xx)")
        .optional() // io
        .any()
        .compile()
});

struct OkoDecoder;

fn decode_voltage(value: &str) -> Result<f64> {
    if value.contains('.') { java::parse_double(value) } else { Ok(java::parse_int_radix(value, 16)? as f64 / 10.0) }
}

impl ProtocolDecoder for OkoDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let sentence = message.into_text()?;
        let mut parser = Parser::new(&PATTERN, &sentence);
        if !parser.matches() {
            return Ok(None);
        }

        let session =
            if parser.has_next() { ctx.device_session(&[parser.next_str()?])? } else { ctx.existing_session()? };
        let Some(session) = session else { return Ok(None) };
        let mut position = ctx.new_position(&session);

        let date = DateBuilder::new().set_time(parser.next_int_or(0)?, parser.next_int_or(0)?, parser.next_int_or(0)?);

        position.set_valid(parser.next_str()? == "A");
        position.set_latitude(parser.next_coordinate()?)?;
        position.set_longitude(parser.next_coordinate()?)?;
        position.set_speed(parser.next_double_or(0.0)?);
        position.set_course(parser.next_double_or(0.0)?);

        let date = date.set_date_reverse(parser.next_int_or(0)?, parser.next_int_or(0)?, parser.next_int_or(0)?);
        position.set_time(date.get_date());

        position.set(Position::KEY_SATELLITES, parser.next_int()?);
        position.set(format!("{}1", Position::PREFIX_ADC), decode_voltage(parser.next_str()?)?);
        position.set(Position::KEY_EVENT, parser.next());
        position.set(Position::KEY_POWER, decode_voltage(parser.next_str()?)?);
        position.set(Position::KEY_INPUT, parser.next_hex_int()?);

        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("oko", |pipeline, class, _args| match class {
    "OkoProtocolDecoder" => {
        pipeline.decoder(OkoDecoder);
    }
    other => panic!("{other}"),
});
