// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2013 - 2024 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("gotop").tcp(|pipeline, _config| {
        pipeline
            .frame(CharacterDelimiterFrameDecoder::new(MAX_FRAME_LENGTH, &["#"]))
            .string_decoder()
            .string_encoder()
            .decoder(GotopDecoder);
    })
}

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .number("(d+),") // imei
        .expression("([^,]+),") // type
        .expression("([AV]),") // validity
        .text("DATE:")
        .optional()
        .number("(dd)(dd)(dd),") // date (yyddmm)
        .text("TIME:")
        .optional()
        .number("(dd)(dd)(dd),") // time (hhmmss)
        .text("LAT:")
        .optional()
        .number("(d+.d+)([NS]),") // latitude
        .expression("LO[NT]:")
        .optional()
        .number("(d+.d+)([EW]),") // longitude
        .text("Speed:")
        .number("(d+.d+),") // speed
        .group_begin()
        .number("(d+)-") // battery
        .number("(d+),") // rssi
        .group_begin()
        .number("(d+.d),") // altitude
        .number("(d+.dd)") // hdop
        .group_end_with("?")
        .group_end_with("?")
        .any()
        .compile()
});

struct GotopDecoder;

fn decode_alarm(kind: &str) -> Result<Option<&'static str>> {
    if kind == "CMD-KEY" {
        return Ok(Some(Position::ALARM_SOS));
    }
    if !kind.starts_with("ALM-B") {
        return Ok(None);
    }
    // Java `Character.getNumericValue`: letters count on from 10, other characters are negative.
    let number = java::char_at(kind, 5)?.to_digit(36).unwrap_or(0);
    Ok(Some(if number % 2 > 0 { Position::ALARM_GEOFENCE_ENTER } else { Position::ALARM_GEOFENCE_EXIT }))
}

impl ProtocolDecoder for GotopDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let sentence = message.into_text()?;
        let mut parser = Parser::new(&PATTERN, &sentence);
        if !parser.matches() {
            return Ok(None);
        }

        let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };
        let mut position = ctx.new_position(&session);

        position.add_alarm(decode_alarm(parser.next_str()?)?);

        position.set_valid(parser.next() == Some("A"));

        position.set_time(parser.next_date_time()?);

        position.set_latitude(parser.next_coordinate_as(CoordinateFormat::DegHem)?)?;
        position.set_longitude(parser.next_coordinate_as(CoordinateFormat::DegHem)?)?;
        position.set_speed(units::knots_from_kph(parser.next_double_or(0.0)?));

        position.set(Position::KEY_BATTERY_LEVEL, parser.next_int()?);
        position.set(Position::KEY_RSSI, parser.next_int()?);
        position.set_altitude(parser.next_double_or(0.0)?);
        position.set(Position::KEY_HDOP, parser.next_double()?);

        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("gotop", |pipeline, class, _args| match class {
    "GotopProtocolDecoder" => {
        pipeline.decoder(GotopDecoder);
    }
    other => panic!("{other}"),
});
