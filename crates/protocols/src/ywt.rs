// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2013 - 2018 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("ywt").tcp(|pipeline, _config| {
        pipeline
            .frame(LineBasedFrameDecoder::new(MAX_FRAME_LENGTH))
            .string_encoder()
            .string_decoder()
            .decoder(YwtDecoder);
    })
}

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .expression("%(..),") // type
        .number("(d+):") // unit identifier
        .number("d+,") // subtype
        .number("(dd)(dd)(dd)") // date (yymmdd)
        .number("(dd)(dd)(dd),") // time (hhmmss)
        .expression("([EW])")
        .number("(ddd.d{6}),") // longitude
        .expression("([NS])")
        .number("(dd.d{6}),") // latitude
        .number("(d+)?,") // altitude
        .number("(d+),") // speed
        .number("(d+),") // course
        .number("(d+),") // satellite
        .expression("([^,]+),") // report identifier
        .expression("([-0-9a-fA-F]+)") // status
        .any()
        .compile()
});

struct YwtDecoder;

/// The part of a synchronization message from the first colon to the fourth comma after it.
/// When fewer commas follow, the search starts over from the beginning, as in Traccar.
fn synchronization(sentence: &str) -> Result<&str> {
    let start = sentence.find(':').context("synchronization message without a colon")?;
    let mut end = Some(start);
    for _ in 0..4 {
        let from = end.map_or(0, |end| end + 1);
        end = sentence.get(from..).and_then(|rest| rest.find(',')).map(|index| from + index);
    }
    sentence.get(start..end.unwrap_or(sentence.len())).context("invalid synchronization message")
}

impl ProtocolDecoder for YwtDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let sentence = message.into_text()?;

        if sentence.starts_with("%SN") && ctx.has_channel() {
            ctx.write(format!("%AT+SN={}", synchronization(&sentence)?));
            return Ok(None);
        }

        let mut parser = Parser::new(&PATTERN, &sentence);
        if !parser.matches() {
            return Ok(None);
        }

        let kind = parser.next_str()?;

        let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };
        let mut position = ctx.new_position(&session);

        position.set_time(parser.next_date_time()?);

        position.set_longitude(parser.next_coordinate_as(CoordinateFormat::HemDeg)?)?;
        position.set_latitude(parser.next_coordinate_as(CoordinateFormat::HemDeg)?)?;
        position.set_altitude(parser.next_double_or(0.0)?);
        position.set_speed(units::knots_from_kph(parser.next_double_or(0.0)?));
        position.set_course(parser.next_double_or(0.0)?);

        let satellites = parser.next_int_or(0)?;
        position.set_valid(satellites != 0);
        position.set(Position::KEY_SATELLITES, satellites);

        let report_id = parser.next_str()?;

        position.set(Position::KEY_STATUS, parser.next());

        if kind == "KP" || kind == "EP" {
            ctx.write(format!("%AT+{kind}={report_id}\r\n"));
        }

        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("ywt", |pipeline, class, _args| match class {
    "YwtProtocolDecoder" => {
        pipeline.decoder(YwtDecoder);
    }
    other => panic!("{other}"),
});
