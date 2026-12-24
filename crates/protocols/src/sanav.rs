// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2013 - 2018 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("sanav").tcp(build).udp(build)
}

fn build(pipeline: &mut Pipeline, _config: &Config) {
    pipeline.string_decoder().string_encoder().decoder(SanavDecoder);
}

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .expression("imei[:=]")
        .number("(d+)") // imei
        .expression("&?rmc[:=]")
        .text("$GPRMC,")
        .number("(dd)(dd)(dd).d+,") // time (hhmmss.sss)
        .expression("([AV]),") // validity
        .number("(d+)(dd.d+),") // latitude
        .expression("([NS]),")
        .number("(d+)(dd.d+),") // longitude
        .expression("([EW]),")
        .number("(d+.d+),") // speed
        .number("(d+.d+)?,") // course
        .number("(dd)(dd)(dd),") // date (ddmmyy)
        .group_begin()
        .expression("[^*]*")
        .text("*")
        .number("xx,")
        .expression("[^,]+,") // status
        .number("(d+),") // io
        .group_end_with("?")
        .any()
        .compile()
});

struct SanavDecoder;

impl ProtocolDecoder for SanavDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let sentence = message.into_text()?;
        let mut parser = Parser::new(&PATTERN, &sentence);
        if !parser.matches() {
            return Ok(None);
        }

        let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };
        let mut position = ctx.new_position(&session);

        let builder =
            DateBuilder::new().set_time(parser.next_int_or(0)?, parser.next_int_or(0)?, parser.next_int_or(0)?);

        position.set_valid(parser.next() == Some("A"));
        position.set_latitude(parser.next_coordinate()?)?;
        position.set_longitude(parser.next_coordinate()?)?;
        position.set_speed(parser.next_double_or(0.0)?);
        position.set_course(parser.next_double_or(0.0)?);

        let builder = builder.set_date_reverse(parser.next_int_or(0)?, parser.next_int_or(0)?, parser.next_int_or(0)?);
        position.set_time(builder.get_date());

        if let Some(io) = parser.next_hex_int()? {
            for i in 0..5 {
                position.set(format!("{}{}", Position::PREFIX_IN, i + 1), bits::check(io, i));
            }
            position.set(Position::KEY_IGNITION, bits::check(io, 5));
            position.set(format!("{}1", Position::PREFIX_OUT), bits::check(io, 6));
            position.set(format!("{}2", Position::PREFIX_OUT), bits::check(io, 7));
            position.set(Position::KEY_CHARGE, bits::check(io, 8));
            if !bits::check(io, 9) {
                position.add_alarm(Position::ALARM_LOW_BATTERY);
            }
        }

        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("sanav", |pipeline, class, _args| match class {
    "SanavProtocolDecoder" => {
        pipeline.decoder(SanavDecoder);
    }
    other => panic!("{other}"),
});
