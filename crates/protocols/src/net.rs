// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2020 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("net").tcp(|pipeline, _config| {
        pipeline
            .frame(CharacterDelimiterFrameDecoder::new(MAX_FRAME_LENGTH, &["!"]))
            .string_encoder()
            .string_decoder()
            .decoder(NetDecoder);
    })
}

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("@L")
        .number("ddd")
        .number("(d{15})") // imei
        .number("xx")
        .number("(dd)(dd)(dd)") // date (ddmmyy)
        .number("(dd)(dd)(dd)") // time (hhmmss)
        .number("(x)") // flags
        .number("(dd)(dd)(dddd)") // latitude
        .number("(ddd)(dd)(dddd)") // longitude
        .number("(x{8})") // status
        .number("(x{4})") // speed
        .number("(x{6})") // odometer
        .number("(xxx)") // course
        .number("(xxx)") // alarm
        .any()
        .compile()
});

struct NetDecoder;

impl ProtocolDecoder for NetDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let sentence = message.into_text()?;
        let mut parser = Parser::new(&PATTERN, &sentence);
        if !parser.matches() {
            return Ok(None);
        }

        let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };
        let mut position = ctx.new_position(&session);

        position.set_time(parser.next_date_time_as(DateTimeFormat::DmyHms)?);

        let flags = parser.next_hex_int_or(0)?;

        position.set_valid(bits::check(flags, 3));
        let hemisphere_latitude = if bits::check(flags, 1) { -1.0 } else { 1.0 };
        let hemisphere_longitude = if bits::check(flags, 0) { -1.0 } else { 1.0 };

        position.set_latitude(parser.next_coordinate_as(CoordinateFormat::DegMinMin)? * hemisphere_latitude)?;
        position.set_longitude(parser.next_coordinate_as(CoordinateFormat::DegMinMin)? * hemisphere_longitude)?;

        position.set(Position::KEY_STATUS, parser.next_hex_long()?);
        position.set_speed(parser.next_hex_int_or(0)? as f64 / 100.0);
        position.set(Position::KEY_ODOMETER, parser.next_hex_int_or(0)? as f64 * 1852.0 / 16.0);
        position.set_course(parser.next_hex_int_or(0)? as f64);

        // The last group is an alarm code, which Traccar doesn't use.

        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("net", |pipeline, class, _args| match class {
    "NetProtocolDecoder" => {
        pipeline.decoder(NetDecoder);
    }
    other => panic!("{other}"),
});
