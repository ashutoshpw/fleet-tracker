// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2019 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("neos").udp(|pipeline, _config| {
        pipeline.string_encoder().string_decoder().decoder(NeosDecoder);
    })
}

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text(">")
        .number("(d{8}),") // id
        .number("d+,") // status
        .number("([01]),") // valid
        .number("(dd)(dd)(dd),") // date (yymmdd)
        .number("(dd)(dd)(dd),") // time (hhmmss)
        .expression("([EW])")
        .number("(d+)(dd.d+),") // longitude
        .expression("([NS])")
        .number("(d+)(dd.d+),") // latitude
        .expression("[^,]*,") // response
        .number("(d+),") // speed
        .number("(d+),") // course
        .number("(d+),") // rssi
        .expression("[^,]*,") // event data
        .number("(d+)-") // adc
        .number("(d+),") // battery
        .number("0,")
        .number("d,")
        .number("([01]{8})") // input
        .text("*")
        .number("xx!")
        .any()
        .compile()
});

struct NeosDecoder;

impl ProtocolDecoder for NeosDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        ctx.write("$OK!");

        let sentence = message.into_text()?;
        let mut parser = Parser::new(&PATTERN, &sentence);
        if !parser.matches() {
            return Ok(None);
        }

        let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };
        let mut position = ctx.new_position(&session);

        position.set_valid(parser.next_int()?.context("missing validity")? > 0);
        position.set_time(parser.next_date_time()?);
        position.set_longitude(parser.next_coordinate_as(CoordinateFormat::HemDegMin)?)?;
        position.set_latitude(parser.next_coordinate_as(CoordinateFormat::HemDegMin)?)?;
        position.set_speed(parser.next_int()?.context("missing speed")? as f64);
        position.set_course(parser.next_int()?.context("missing course")? as f64);

        position.set(Position::KEY_RSSI, parser.next_int()?);
        position.set(format!("{}1", Position::PREFIX_ADC), parser.next_int()?);
        position.set(Position::KEY_BATTERY_LEVEL, parser.next_int()?);
        position.set(Position::KEY_INPUT, parser.next_bin_int()?);

        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("neos", |pipeline, class, _args| match class {
    "NeosProtocolDecoder" => {
        pipeline.decoder(NeosDecoder);
    }
    other => panic!("{other}"),
});
