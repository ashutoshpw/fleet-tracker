// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2015 - 2018 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("gpsmarker").tcp(|pipeline, _config| {
        pipeline
            .frame(CharacterDelimiterFrameDecoder::new(MAX_FRAME_LENGTH, &["\r"]))
            .string_decoder()
            .string_encoder()
            .decoder(GpsMarkerDecoder);
    })
}

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("$GM")
        .number("d") // type
        .number("(?:xx)?") // index
        .number("(d{15})") // imei
        .number("T(dd)(dd)(dd)") // date (ddmmyy)
        .number("(dd)(dd)(dd)?") // time (hhmmss)
        .expression("([NS])")
        .number("(dd)(dd)(dddd)") // latitude
        .expression("([EW])")
        .number("(ddd)(dd)(dddd)") // longitude
        .number("(ddd)") // speed
        .number("(ddd)") // course
        .number("(x)") // satellites
        .number("(dd)") // battery
        .number("(d)") // input
        .number("(d)") // output
        .number("(ddd)") // temperature
        .any()
        .compile()
});

struct GpsMarkerDecoder;

impl ProtocolDecoder for GpsMarkerDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let sentence = message.into_text()?;
        let mut parser = Parser::new(&PATTERN, &sentence);
        if !parser.matches() {
            return Ok(None);
        }

        let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };
        let mut position = ctx.new_position(&session);

        position.set_time(parser.next_date_time_as(DateTimeFormat::DmyHms)?);

        position.set_valid(true);
        position.set_latitude(parser.next_coordinate_as(CoordinateFormat::HemDegMinMin)?)?;
        position.set_longitude(parser.next_coordinate_as(CoordinateFormat::HemDegMinMin)?)?;
        position.set_speed(parser.next_double_or(0.0)?);
        position.set_course(parser.next_double_or(0.0)?);

        position.set(Position::KEY_SATELLITES, parser.next_hex_int_or(0)?);
        position.set(Position::KEY_BATTERY_LEVEL, parser.next_int_or(0)?);
        position.set(Position::KEY_INPUT, parser.next());
        position.set(Position::KEY_OUTPUT, parser.next());
        position.set(format!("{}1", Position::PREFIX_TEMP), parser.next());

        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("gpsmarker", |pipeline, class, _args| match class {
    "GpsMarkerProtocolDecoder" => {
        pipeline.decoder(GpsMarkerDecoder);
    }
    other => panic!("{other}"),
});
