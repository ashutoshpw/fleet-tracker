// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2017 - 2018 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("gt30").tcp(|pipeline, _config| {
        pipeline
            .frame(LineBasedFrameDecoder::new(MAX_FRAME_LENGTH))
            .string_encoder()
            .string_decoder()
            .decoder(Gt30Decoder);
    })
}

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("$$")
        .number("x{4}") // length
        .expression("(.{14})") // device id
        .number("x{4}") // type
        .expression("(.)?") // alarm
        .number("(dd)(dd)(dd).(ddd),") // time (hhmmss.sss)
        .expression("([AV]),") // validity
        .number("(d+)(dd.d+),") // latitude
        .expression("([NS]),")
        .number("(d+)(dd.d+),") // longitude
        .expression("([EW]),")
        .number("(d+.d+)?,") // speed
        .number("(d+.d+)?,") // course
        .number("(dd)(dd)(dd)") // date (ddmmyy)
        .expression("[^\\|]*")
        .number("|(d+.d+)") // hdop
        .number("|(-?d+)") // altitude
        .number("x{4}") // checksum
        .compile()
});

struct Gt30Decoder;

fn decode_alarm(value: char) -> Option<&'static str> {
    match value as u32 {
        0x01..=0x03 => Some(Position::ALARM_SOS),
        0x10 => Some(Position::ALARM_LOW_BATTERY),
        0x11 => Some(Position::ALARM_OVERSPEED),
        0x12 => Some(Position::ALARM_GEOFENCE),
        _ => None,
    }
}

impl ProtocolDecoder for Gt30Decoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let sentence = message.into_text()?;
        let mut parser = Parser::new(&PATTERN, &sentence);
        if !parser.matches() {
            return Ok(None);
        }

        // Java's trim removes control characters too.
        let id = parser.next_str()?.trim_matches(|c: char| c <= ' ');
        let Some(session) = ctx.device_session(&[id])? else { return Ok(None) };
        let mut position = ctx.new_position(&session);

        if parser.has_next() {
            position.add_alarm(decode_alarm(java::char_at(parser.next_str()?, 0)?));
        }

        let builder = DateBuilder::new().set_time_millis(
            parser.next_int_or(0)?,
            parser.next_int_or(0)?,
            parser.next_int_or(0)?,
            parser.next_int_or(0)?,
        );

        position.set_valid(parser.next_str()? == "A");
        position.set_latitude(parser.next_coordinate()?)?;
        position.set_longitude(parser.next_coordinate()?)?;
        position.set_speed(parser.next_double_or(0.0)?);
        position.set_course(parser.next_double_or(0.0)?);

        let builder = builder.set_date_reverse(parser.next_int_or(0)?, parser.next_int_or(0)?, parser.next_int_or(0)?);
        position.set_time(builder.get_date());

        position.set(Position::KEY_HDOP, parser.next_double()?);

        position.set_altitude(parser.next_double_or(0.0)?);

        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("gt30", |pipeline, class, _args| match class {
    "Gt30ProtocolDecoder" => {
        pipeline.decoder(Gt30Decoder);
    }
    other => panic!("{other}"),
});
