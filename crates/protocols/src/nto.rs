// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2023 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("nto").tcp(|pipeline, _config| {
        pipeline
            .frame(CharacterDelimiterFrameDecoder::new(MAX_FRAME_LENGTH, &["&"]))
            .string_encoder()
            .string_decoder()
            .decoder(NtoDecoder);
    })
}

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("^NB,") // manufacturer
        .number("(d+),") // imei
        .expression("(...),") // type
        .number("(dd)(dd)(dd),") // date (ddmmyy)
        .number("(dd)(dd)(dd),") // time (hhmmss)
        .expression("([AVM]),") // validity
        .number("([NS]),(dd)(dd.d+),") // latitude
        .number("([EW]),(ddd)(dd.d+),") // longitude
        .number("(d+.?d*),") // speed
        .number("(d+),") // course
        .number("(x+),") // status
        .any()
        .compile()
});

const ALARMS: [(i32, &str); 8] = [
    (1, Position::ALARM_JAMMING),
    (3 * 8 + 1, Position::ALARM_POWER_CUT),
    (3 * 8 + 2, Position::ALARM_OVERSPEED),
    (3 * 8 + 3, Position::ALARM_VIBRATION),
    (3 * 8 + 4, Position::ALARM_GEOFENCE_ENTER),
    (3 * 8 + 5, Position::ALARM_GEOFENCE_EXIT),
    (4 * 8, Position::ALARM_LOW_BATTERY),
    (4 * 8 + 4, Position::ALARM_DOOR),
];

struct NtoDecoder;

impl ProtocolDecoder for NtoDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let sentence = message.into_text()?;
        let mut parser = Parser::new(&PATTERN, &sentence);
        if !parser.matches() {
            return Ok(None);
        }

        let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };
        let mut position = ctx.new_position(&session);

        position.set(Position::KEY_TYPE, parser.next());

        position.set_time(parser.next_date_time_as(DateTimeFormat::DmyHms)?);

        position.set_valid(parser.next() == Some("A"));
        position.set_latitude(parser.next_coordinate_as(CoordinateFormat::HemDegMin)?)?;
        position.set_longitude(parser.next_coordinate_as(CoordinateFormat::HemDegMin)?)?;
        position.set_speed(parser.next_double_or(0.0)?);
        position.set_course(parser.next_int_or(0)? as f64);

        let status = parser.next_hex_long()?.context("missing status")?;
        position.set(Position::KEY_STATUS, status);
        for (bit, alarm) in ALARMS {
            if bits::check(status, bit) {
                position.add_alarm(alarm);
            }
        }

        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("nto", |pipeline, class, _args| match class {
    "NtoProtocolDecoder" => {
        pipeline.decoder(NtoDecoder);
    }
    other => panic!("{other}"),
});
