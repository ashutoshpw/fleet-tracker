// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2018 - 2022 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("austinnb").udp(|pipeline, _config| {
        pipeline.string_encoder().string_decoder().decoder(AustinNbDecoder);
    })
}

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .number("(d+);") // imei
        .number("(dddd)-(dd)-(dd) ") // date
        .number("(dd):(dd):(dd);") // time
        .number("(-?d+,d+);") // latitude
        .number("(-?d+,d+);") // longitude
        .number("(d+);") // azimuth
        .number("(d+);") // angle
        .number("(d+);") // range
        .number("(d+);") // out of range
        .expression("(.*)") // operator
        .any()
        .compile()
});

struct AustinNbDecoder;

impl ProtocolDecoder for AustinNbDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let sentence = message.into_text()?;
        let mut parser = Parser::new(&PATTERN, &sentence);
        if !parser.matches() {
            return Ok(None);
        }

        let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };
        let mut position = ctx.new_position(&session);

        position.set_time(parser.next_date_time()?);

        position.set_valid(true);
        position.set_latitude(java::parse_double(&parser.next_str()?.replace(',', "."))?)?;
        position.set_longitude(java::parse_double(&parser.next_str()?.replace(',', "."))?)?;
        position.set_course(parser.next_int()?.context("missing course")? as f64);
        position.set("angle", parser.next_int()?);
        position.set("range", parser.next_int()?);
        position.set("outOfRange", parser.next_int()?);
        position.set("carrier", parser.next());

        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("austinnb", |pipeline, class, _args| match class {
    "AustinNbProtocolDecoder" => {
        pipeline.decoder(AustinNbDecoder);
    }
    other => panic!("{other}"),
});
