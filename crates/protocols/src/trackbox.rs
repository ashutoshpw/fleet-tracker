// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2014 - 2018 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("trackbox").tcp(|pipeline, _config| {
        pipeline
            .frame(LineBasedFrameDecoder::new(MAX_FRAME_LENGTH))
            .string_encoder()
            .string_decoder()
            .decoder(TrackboxDecoder);
    })
}

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .number("(dd)(dd)(dd).(ddd),") // time (hhmmss.sss)
        .number("(dd)(dd.dddd)([NS]),") // latitude
        .number("(ddd)(dd.dddd)([EW]),") // longitude
        .number("(d+.d),") // hdop
        .number("(-?d+.?d*),") // altitude
        .number("(d),") // fix type
        .number("(d+.d+),") // course
        .number("d+.d+,") // speed (kph)
        .number("(d+.d+),") // speed (knots)
        .number("(dd)(dd)(dd),") // date (ddmmyy)
        .number("(d+)") // satellites
        .compile()
});

const RESPONSE: &str = "=OK=\r\n";

struct TrackboxDecoder;

impl ProtocolDecoder for TrackboxDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let sentence = message.into_text()?;

        if sentence.starts_with("a=connect") {
            // Without "i=", Traccar takes everything after the first character.
            let id = match sentence.split_once("i=") {
                Some((_, id)) => id,
                None => java::substring_from(&sentence, 1)?,
            };
            if ctx.device_session(&[id])?.is_some() {
                ctx.write(RESPONSE);
            }
            return Ok(None);
        }

        let Some(session) = ctx.existing_session()? else { return Ok(None) };

        let mut parser = Parser::new(&PATTERN, &sentence);
        if !parser.matches() {
            return Ok(None);
        }
        ctx.write(RESPONSE);

        let mut position = ctx.new_position(&session);

        let date_builder = DateBuilder::new().set_time_millis(
            parser.next_int_or(0)?,
            parser.next_int_or(0)?,
            parser.next_int_or(0)?,
            parser.next_int_or(0)?,
        );

        position.set_latitude(parser.next_coordinate()?)?;
        position.set_longitude(parser.next_coordinate()?)?;

        position.set(Position::KEY_HDOP, parser.next_double()?);

        position.set_altitude(parser.next_double_or(0.0)?);

        let fix = parser.next_int_or(0)?;
        position.set(Position::KEY_GPS, fix);
        position.set_valid(fix > 0);

        position.set_course(parser.next_double_or(0.0)?);
        position.set_speed(parser.next_double_or(0.0)?);

        let date_builder =
            date_builder.set_date_reverse(parser.next_int_or(0)?, parser.next_int_or(0)?, parser.next_int_or(0)?);
        position.set_time(date_builder.get_date());

        position.set(Position::KEY_SATELLITES, parser.next_int()?);

        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("trackbox", |pipeline, class, _args| match class {
    "TrackboxProtocolDecoder" => {
        pipeline.decoder(TrackboxDecoder);
    }
    other => panic!("{other}"),
});
