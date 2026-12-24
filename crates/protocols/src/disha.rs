// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2015 - 2018 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("disha").tcp(|pipeline, _config| {
        pipeline
            .frame(LineBasedFrameDecoder::new(MAX_FRAME_LENGTH))
            .string_decoder()
            .string_encoder()
            .decoder(DishaDecoder);
    })
}

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("$A#A#")
        .number("(d+)#") // imei
        .expression("([AVMX])#") // validity
        .number("(dd)(dd)(dd)#") // time (hhmmss)
        .number("(dd)(dd)(dd)#") // date (ddmmyy)
        .number("(dd)(dd.d+)#") // latitude
        .expression("([NS])#")
        .number("(ddd)(dd.d+)#") // longitude
        .expression("([EW])#")
        .number("(d+.d+)#") // speed
        .number("(d+.d+)#") // course
        .number("(d+)#") // satellites
        .number("(d+.d+)#") // hdop
        .number("(d+)#") // gsm
        .expression("([012])#") // power mode
        .number("(d+)#") // battery
        .number("(d+)#") // adc 1
        .number("(d+)#") // adc 2
        .number("d+.d+#") // day distance
        .number("(d+.d+)#") // odometer
        .expression("([01]+)") // digital inputs
        .text("*")
        .compile()
});

struct DishaDecoder;

impl ProtocolDecoder for DishaDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let sentence = message.into_text()?;
        let mut parser = Parser::new(&PATTERN, &sentence);
        if !parser.matches() {
            return Ok(None);
        }

        let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };
        let mut position = ctx.new_position(&session);

        position.set_valid(parser.next() == Some("A"));

        position.set_time(parser.next_date_time_as(DateTimeFormat::HmsDmy)?);

        position.set_latitude(parser.next_coordinate()?)?;
        position.set_longitude(parser.next_coordinate()?)?;

        position.set_speed(parser.next_double_or(0.0)?);
        position.set_course(parser.next_double_or(0.0)?);

        position.set(Position::KEY_SATELLITES, parser.next_int()?);
        position.set(Position::KEY_HDOP, parser.next_double()?);
        position.set(Position::KEY_RSSI, parser.next_double()?);
        position.set(Position::KEY_CHARGE, parser.next_int_or(0)? == 2);
        position.set(Position::KEY_BATTERY_LEVEL, parser.next_int_or(0)?);

        position.set(format!("{}1", Position::PREFIX_ADC), parser.next_int_or(0)?);
        position.set(format!("{}2", Position::PREFIX_ADC), parser.next_int_or(0)?);

        position.set(Position::KEY_ODOMETER, parser.next_double_or(0.0)? * 1000.0);
        position.set(Position::KEY_INPUT, parser.next());

        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("disha", |pipeline, class, _args| match class {
    "DishaProtocolDecoder" => {
        pipeline.decoder(DishaDecoder);
    }
    other => panic!("{other}"),
});
