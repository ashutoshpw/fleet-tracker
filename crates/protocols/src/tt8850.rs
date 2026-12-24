// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2016 - 2018 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("tt8850").tcp(|pipeline, _config| {
        pipeline
            .frame(CharacterDelimiterFrameDecoder::new(MAX_FRAME_LENGTH, &["$"]))
            .string_decoder()
            .string_encoder()
            .decoder(Tt8850Decoder);
    })
}

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .binary("0004,")
        .number("xxxx,")
        .expression("[01],")
        .expression("GT...,")
        .number("(?:[0-9A-Z]{2}xxxx)?,") // protocol version
        .expression("([^,]+),") // imei
        .any()
        .number("(d{1,2})?,") // gps accuracy
        .number("(d{1,3}.d)?,") // speed
        .number("(d{1,3})?,") // course
        .number("(-?d{1,5}.d)?,") // altitude
        .number("(-?d{1,3}.d{6}),") // longitude
        .number("(-?d{1,2}.d{6}),") // latitude
        .number("(dddd)(dd)(dd)") // date (yyyymmdd)
        .number("(dd)(dd)(dd),") // time (hhmmss)
        .number("(0ddd)?,") // mcc
        .number("(0ddd)?,") // mnc
        .number("(xxxx)?,") // lac
        .number("(xxxx)?,") // cell
        .any()
        .number("(dddd)(dd)(dd)") // date (yyyymmdd)
        .number("(dd)(dd)(dd),") // time (hhmmss)
        .number("(xxxx)")
        .compile()
});

struct Tt8850Decoder;

impl ProtocolDecoder for Tt8850Decoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let sentence = message.into_text()?;
        let mut parser = Parser::new(&PATTERN, &sentence);
        if !parser.matches() {
            return Ok(None);
        }

        let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };
        let mut position = ctx.new_position(&session);

        position.set_valid(true);
        position.set_accuracy(parser.next_int_or(0)? as f64);
        position.set_speed(units::knots_from_kph(parser.next_double_or(0.0)?));
        position.set_course(parser.next_double_or(0.0)?);
        position.set_altitude(parser.next_double_or(0.0)?);
        position.set_longitude(parser.next_double_or(0.0)?)?;
        position.set_latitude(parser.next_double_or(0.0)?)?;

        position.set_time(parser.next_date_time()?);

        if parser.has_next_n(4) {
            position.set_network(Network::from(CellTower::new(
                parser.next_int_or(0)?,
                parser.next_int_or(0)?,
                parser.next_hex_int_or(0)?,
                parser.next_hex_int_or(0)? as i64,
            )));
        }

        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("tt8850", |pipeline, class, _args| match class {
    "Tt8850ProtocolDecoder" => {
        pipeline.decoder(Tt8850Decoder);
    }
    other => panic!("{other}"),
});
