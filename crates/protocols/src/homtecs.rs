// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2016 - 2018 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("homtecs").udp(|pipeline, _config| {
        pipeline.string_decoder().string_encoder().decoder(HomtecsDecoder);
    })
}

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .expression("([^_]+)") // id
        .text("_R")
        .number("(x{8}),") // mac ending
        .number("(dd)(dd)(dd),") // date (yymmdd)
        .number("(dd)(dd)(dd).d+,") // time (hhmmss)
        .number("(d+),") // satellites
        .number("(dd)(dd.d+),") // latitude
        .expression("([NS]),")
        .number("(ddd)(dd.d+),") // longitude
        .expression("([EW]),")
        .number("(d+.?d*)?,") // speed
        .number("(d+.?d*)?,") // course
        .number("(d),") // fix status
        .number("(d+.?d*)?,") // hdop
        .number("(d+.?d*)?") // altitude
        .compile()
});

struct HomtecsDecoder;

impl ProtocolDecoder for HomtecsDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let sentence = message.into_text()?;
        let mut parser = Parser::new(&PATTERN, &sentence);
        if !parser.matches() {
            return Ok(None);
        }

        let id = parser.next_str()?;
        let mac = parser.next_str()?;

        let Some(session) = ctx.device_session(&[id, &format!("{id}_R{mac}")])? else { return Ok(None) };
        let mut position = ctx.new_position(&session);

        position.set_time(parser.next_date_time()?);

        position.set(Position::KEY_SATELLITES, parser.next_int_or(0)?);

        position.set_latitude(parser.next_coordinate()?)?;
        position.set_longitude(parser.next_coordinate()?)?;
        position.set_speed(parser.next_double_or(0.0)?);
        position.set_course(parser.next_double_or(0.0)?);

        position.set_valid(parser.next_int_or(0)? > 0);

        position.set(Position::KEY_HDOP, parser.next_double_or(0.0)?);

        position.set_altitude(parser.next_double_or(0.0)?);

        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("homtecs", |pipeline, class, _args| match class {
    "HomtecsProtocolDecoder" => {
        pipeline.decoder(HomtecsDecoder);
    }
    other => panic!("{other}"),
});
