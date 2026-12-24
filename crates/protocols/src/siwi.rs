// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2017 - 2021 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("siwi").tcp(|pipeline, _config| {
        pipeline.frame(LineBasedFrameDecoder::new(MAX_FRAME_LENGTH)).string_decoder().decoder(SiwiDecoder);
    })
}

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("$")
        .expression("[A-Z]+,") // header
        .number("(d+),") // device id
        .number("d+,") // unit no
        .expression("([A-Z]),") // reason
        .number("d*,") // command code
        .number("[^,]*,") // command value
        .expression("([01]),") // ignition
        .expression("[01],") // power cut
        .number("d+,") // flags
        .number("[^,]+,")
        .number("(d+),") // odometer
        .number("(d+),") // speed
        .number("(d+),") // satellites
        .expression("([AV]),") // valid
        .number("(-?d+.d+),") // latitude
        .number("(-?d+.d+),") // longitude
        .number("(-?d+),") // altitude
        .number("(d+),") // course
        .number("(dd)(dd)(dd),") // time (hhmmss)
        .number("(dd)(dd)(dd),") // date (ddmmyy)
        .number("d+,") // signal strength
        .number("d+,") // gsm status
        .number("d+,") // error code
        .number("d+,") // internal status
        .number("(d+),") // battery
        .number("(d+),") // adc
        .number("(d+),") // digital inputs
        .number("(d+),") // sensor 1
        .number("(d+),") // sensor 2
        .number("(d+),") // sensor 3
        .number("(d+),") // sensor 4
        .expression("([^,]+),") // hw version
        .expression("([^,]+),") // sw version
        .any()
        .compile()
});

struct SiwiDecoder;

impl ProtocolDecoder for SiwiDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let sentence = message.into_text()?;
        let mut parser = Parser::new(&PATTERN, &sentence);
        if !parser.matches() {
            return Ok(None);
        }

        let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };
        let mut position = ctx.new_position(&session);

        position.set(Position::KEY_EVENT, parser.next());
        position.set(Position::KEY_IGNITION, parser.next() == Some("1"));
        position.set(Position::KEY_ODOMETER, parser.next_int_or(0)?);

        position.set_speed(units::knots_from_kph(parser.next_int_or(0)? as f64));

        position.set(Position::KEY_SATELLITES, parser.next_int_or(0)?);

        position.set_valid(parser.next() == Some("A"));
        position.set_latitude(parser.next_double_or(0.0)?)?;
        position.set_longitude(parser.next_double_or(0.0)?)?;
        position.set_altitude(parser.next_double_or(0.0)?);
        position.set_course(parser.next_int_or(0)? as f64);

        position.set_time(parser.next_date_time_in(DateTimeFormat::HmsDmy, TimeZone::get("Asia/Kolkata"))?);

        position.set(Position::KEY_BATTERY, parser.next_int_or(0)? as f64 / 1000.0);
        position.set(format!("{}1", Position::PREFIX_ADC), parser.next_int_or(0)? as f64 / 100.0);
        position.set(Position::KEY_INPUT, parser.next_int()?);

        for i in 1..=4 {
            let value = parser.next_int_or(0)?;
            if value != 0 {
                position.set(format!("{}{i}", Position::PREFIX_IO), value);
            }
        }

        position.set(Position::KEY_VERSION_HW, parser.next());
        position.set(Position::KEY_VERSION_FW, parser.next());

        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("siwi", |pipeline, class, _args| match class {
    "SiwiProtocolDecoder" => {
        pipeline.decoder(SiwiDecoder);
    }
    other => panic!("{other}"),
});
