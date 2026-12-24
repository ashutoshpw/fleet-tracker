// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2017 - 2018 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("dway").tcp(|pipeline, _config| {
        pipeline
            .frame(LineBasedFrameDecoder::new(MAX_FRAME_LENGTH))
            .string_encoder()
            .string_decoder()
            .decoder(DwayDecoder);
    })
}

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("AA55,")
        .number("d+,") // index
        .number("(d+),") // imei
        .number("d+,") // type
        .number("(dd)(dd)(dd),") // date (yymmdd)
        .number("(dd)(dd)(dd),") // time (hhmmss)
        .number("(-?d+.d+),") // latitude
        .number("(-?d+.d+),") // longitude
        .number("(-?d+),") // altitude
        .number(" ?(d+.d+),") // speed
        .number("(d+),") // course
        .number("([01]{4}),") // input
        .number("([01]{4}),") // output
        .number("([01]+),") // flags
        .number("(d+),") // battery
        .number("(d+),") // adc1
        .number("(d+),") // adc2
        .number("(d+)") // driver
        .any()
        .compile()
});

struct DwayDecoder;

impl ProtocolDecoder for DwayDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let sentence = message.into_text()?;
        if sentence == "AA55,HB" {
            ctx.write("55AA,HB,OK\r\n");
            return Ok(None);
        }

        let mut parser = Parser::new(&PATTERN, &sentence);
        if !parser.matches() {
            return Ok(None);
        }

        let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };
        let mut position = ctx.new_position(&session);

        position.set_valid(true);
        position.set_time(parser.next_date_time()?);
        position.set_latitude(parser.next_double()?.context("missing latitude")?)?;
        position.set_longitude(parser.next_double()?.context("missing longitude")?)?;
        position.set_altitude(parser.next_double_or(0.0)?);
        position.set_speed(units::knots_from_kph(parser.next_double_or(0.0)?));
        position.set_course(parser.next_double_or(0.0)?);

        position.set(Position::KEY_INPUT, parser.next_bin_int()?);
        position.set(Position::KEY_OUTPUT, parser.next_bin_int()?);

        // Traccar doesn't skip the flags, so they land in the battery and the later values shift by one.
        position.set(Position::KEY_BATTERY, parser.next_int()?.context("missing battery")? as f64 / 1000.0);
        for i in 1..=2 {
            let value = parser.next_int()?.context("missing voltage")?;
            position.set(format!("{}{i}", Position::PREFIX_ADC), value as f64 / 1000.0);
        }
        position.set(Position::KEY_DRIVER_UNIQUE_ID, parser.next());

        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("dway", |pipeline, class, _args| match class {
    "DwayProtocolDecoder" => {
        pipeline.decoder(DwayDecoder);
    }
    other => panic!("{other}"),
});
