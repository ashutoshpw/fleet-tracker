// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2015 - 2018 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("tr900")
        .tcp(|pipeline, _config| {
            pipeline
                .frame(LineBasedFrameDecoder::new(MAX_FRAME_LENGTH))
                .string_encoder()
                .string_decoder()
                .decoder(Tr900Decoder);
        })
        .udp(|pipeline, _config| {
            pipeline.string_encoder().string_decoder().decoder(Tr900Decoder);
        })
}

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .number(">(d+),") // id
        .number("d+,") // period
        .number("(d),") // fix
        .number("(dd)(dd)(dd),") // date (yymmdd)
        .number("(dd)(dd)(dd),") // time (hhmmss)
        .expression("([EW])")
        .number("(ddd)(dd.d+),") // longitude
        .expression("([NS])")
        .number("(dd)(dd.d+),") // latitude
        .expression("[^,]*,") // command
        .number("(d+.?d*),") // speed
        .number("(d+.?d*),") // course
        .number("(d+),") // gsm
        .number("(d+),") // event
        .number("(d+)-") // adc
        .number("(d+),") // battery
        .number("d+,") // impulses
        .number("(d+),") // input
        .number("(d+)") // status
        .any()
        .compile()
});

struct Tr900Decoder;

impl ProtocolDecoder for Tr900Decoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let sentence = message.into_text()?;
        let mut parser = Parser::new(&PATTERN, &sentence);
        if !parser.matches() {
            return Ok(None);
        }

        let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };
        let mut position = ctx.new_position(&session);

        position.set_valid(parser.next_int_or(0)? == 1);

        position.set_time(parser.next_date_time()?);

        position.set_longitude(parser.next_coordinate_as(CoordinateFormat::HemDegMin)?)?;
        position.set_latitude(parser.next_coordinate_as(CoordinateFormat::HemDegMin)?)?;
        position.set_speed(parser.next_double_or(0.0)?);
        position.set_course(parser.next_double_or(0.0)?);

        position.set(Position::KEY_RSSI, parser.next_double()?);
        position.set(Position::KEY_EVENT, parser.next_int_or(0)?);
        position.set(format!("{}1", Position::PREFIX_ADC), parser.next_int_or(0)?);
        position.set(Position::KEY_BATTERY, parser.next_int_or(0)?);
        position.set(Position::KEY_INPUT, parser.next());
        position.set(Position::KEY_STATUS, parser.next());

        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("tr900", |pipeline, class, _args| match class {
    "Tr900ProtocolDecoder" => {
        pipeline.decoder(Tr900Decoder);
    }
    other => panic!("{other}"),
});
