// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2012 - 2018 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("v680")
        .tcp(|pipeline, _config| {
            pipeline
                .frame(CharacterDelimiterFrameDecoder::new(MAX_FRAME_LENGTH, &["##"]))
                .string_decoder()
                .string_encoder()
                .decoder(V680Decoder);
        })
        .udp(|pipeline, _config| {
            pipeline.string_decoder().string_encoder().decoder(V680Decoder);
        })
}

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .group_begin()
        .number("#(d+)#") // imei
        .expression("([^#]*)#") // user
        .group_end_with("?")
        .number("(d+)#") // fix
        .expression("([^#]+)#") // password
        .expression("([^#]+)#") // event
        .number("(d+)#") // packet number
        .expression("([^#]+)?#?") // gsm base station
        .expression("(?:[^#]+#)?")
        .number("(d+.d+),([EW]),") // longitude
        .number("(d+.d+),([NS]),") // latitude
        .number("(d+.d+),") // speed
        .number("(d+.?d*)?#") // course
        .number("(dd)(dd)(dd)#") // date (ddmmyy)
        .number("(dd)(dd)(dd)") // time (hhmmss)
        .any()
        .compile()
});

/// Turns degrees and minutes written as one number, such as 11402.5, into degrees.
fn degrees_from_minutes(value: f64) -> f64 {
    let degrees = (value / 100.0) as i32;
    (value - degrees.wrapping_mul(100) as f64) / 60.0 + degrees as f64
}

struct V680Decoder;

impl ProtocolDecoder for V680Decoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let text = message.into_text()?;
        let sentence = text.trim_matches(|c: char| c <= ' ');

        if java::len(sentence) == 16 {
            ctx.device_session(&[java::substring_from(sentence, 1)?])?;
            return Ok(None);
        }

        let mut parser = Parser::new(&PATTERN, sentence);
        if !parser.matches() {
            return Ok(None);
        }

        let session =
            if parser.has_next() { ctx.device_session(&[parser.next_str()?])? } else { ctx.existing_session()? };
        let Some(session) = session else { return Ok(None) };
        let mut position = ctx.new_position(&session);

        position.set("user", parser.next());
        position.set_valid(parser.next_int_or(0)? > 0);
        position.set("password", parser.next());
        position.set(Position::KEY_EVENT, parser.next());
        position.set("packet", parser.next());
        position.set("lbsData", parser.next());

        let mut lon = parser.next_double_or(0.0)?;
        let west = parser.next_str()? == "W";
        let mut lat = parser.next_double_or(0.0)?;
        let south = parser.next_str()? == "S";

        if lat > 90.0 || lon > 180.0 {
            lon = degrees_from_minutes(lon);
            lat = degrees_from_minutes(lat);
        }

        position.set_longitude(if west { -lon } else { lon })?;
        position.set_latitude(if south { -lat } else { lat })?;

        position.set_speed(parser.next_double_or(0.0)?);
        position.set_course(parser.next_double_or(0.0)?);

        let day = parser.next_int_or(0)?;
        let month = parser.next_int_or(0)?;
        if day == 0 && month == 0 {
            return Ok(None); // invalid date
        }

        let date_builder = DateBuilder::new().set_date(parser.next_int_or(0)?, month, day).set_time(
            parser.next_int_or(0)?,
            parser.next_int_or(0)?,
            parser.next_int_or(0)?,
        );
        position.set_time(date_builder.get_date());

        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("v680", |pipeline, class, _args| match class {
    "V680ProtocolDecoder" => {
        pipeline.decoder(V680Decoder);
    }
    other => panic!("{other}"),
});
