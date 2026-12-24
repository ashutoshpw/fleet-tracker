// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2014 - 2019 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("box").tcp(|pipeline, _config| {
        pipeline
            .frame(CharacterDelimiterFrameDecoder::new(MAX_FRAME_LENGTH, &["\r"]))
            .string_encoder()
            .string_decoder()
            .decoder(BoxDecoder);
    })
}

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("L,")
        .number("(dd)(dd)(dd)") // date (yymmdd)
        .number("(dd)(dd)(dd),") // time (hhmmss)
        .text("G,")
        .number("(-?d+.d+),") // latitude
        .number("(-?d+.d+),") // longitude
        .number("(d+.?d*),") // speed
        .number("(d+.?d*),") // course
        .number("(d+.?d*),") // distance
        .number("(d+),") // event
        .number("(d+)") // status
        .group_begin()
        .text(";")
        .expression("(.+)")
        .group_end_with("?")
        .compile()
});

struct BoxDecoder;

impl ProtocolDecoder for BoxDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let sentence = message.into_text()?;

        if let Some(rest) = sentence.strip_prefix("H,") {
            // With no second comma, Java starts again from the beginning of the message.
            let rest = rest.split_once(',').map_or(sentence.as_str(), |(_, rest)| rest);
            let (id, _) = rest.split_once(',').context("login without a device ID")?;
            ctx.device_session(&[id])?;
        } else if let Some(rest) = sentence.strip_prefix("E,") {
            ctx.write(format!("A,{rest}\r"));
        } else if sentence.starts_with("L,") {
            return decode_location(ctx, &sentence);
        }

        Ok(None)
    }
}

fn decode_location(ctx: &mut Context, sentence: &str) -> Decoded {
    let Some(session) = ctx.existing_session()? else { return Ok(None) };

    let mut parser = Parser::new(&PATTERN, sentence);
    if !parser.matches() {
        return Ok(None);
    }

    let mut position = ctx.new_position(&session);

    position.set_time(parser.next_date_time()?);

    position.set_latitude(parser.next_double_or(0.0)?)?;
    position.set_longitude(parser.next_double_or(0.0)?)?;
    position.set_speed(units::knots_from_kph(parser.next_double_or(0.0)?));
    position.set_course(parser.next_double_or(0.0)?);

    position.set(Position::KEY_ODOMETER_TRIP, parser.next_double_or(0.0)? * 1000.0);
    position.set(Position::KEY_EVENT, parser.next());

    let status = parser.next_int_or(0)?;
    position.set(Position::KEY_IGNITION, bits::check(status, 0));
    position.set(Position::KEY_MOTION, bits::check(status, 1));
    position.set_valid(!bits::check(status, 2));
    position.set(Position::KEY_STATUS, status);

    if parser.has_next() {
        for item in java::split(parser.next_str()?, ";") {
            let (key, value) = item.split_once(',').context("item without a value")?;
            position.set(key.to_lowercase(), value);
        }
    }

    Ok(Some(vec![position]))
}

fleet_core::protocol_test!("box", |pipeline, class, _args| match class {
    "BoxProtocolDecoder" => {
        pipeline.decoder(BoxDecoder);
    }
    other => panic!("{other}"),
});
