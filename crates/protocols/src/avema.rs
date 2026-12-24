// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2018 - 2019 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("avema").tcp(|pipeline, _config| {
        pipeline
            .frame(LineBasedFrameDecoder::new(MAX_FRAME_LENGTH))
            .string_encoder()
            .string_decoder()
            .decoder(AvemaDecoder);
    })
}

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .number("(d+),") // device id
        .number("(dddd)(dd)(dd)") // date (yyyymmdd)
        .number("(dd)(dd)(dd),") // time (hhmmss)
        .number("(-?d+.d+),") // longitude
        .number("(-?d+.d+),") // latitude
        .number("(d+),") // speed
        .number("(d+),") // course
        .number("(-?d+),") // altitude
        .number("(d+),") // satellites
        .number("(d+),") // event
        .number("(d+.d+),") // odometer
        .number("(d+),") // input
        .number("(d+.d+)V?,") // adc 1
        .number("(d+.d+)V?,") // adc 2
        .number("(d+),") // output
        .number("(d),") // roaming
        .number("(d+),") // rssi
        .number("d,") // communication system
        .number("(ddd)-?") // mcc
        .number("(d+),") // mnc
        .number("(x+),") // lac
        .number("(x+),") // cid
        .number("(d+.d+),")
        .optional() // battery
        .number("([^,]+)?") // rfid
        .any()
        .compile()
});

struct AvemaDecoder;

impl ProtocolDecoder for AvemaDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let sentence = message.into_text()?;
        let mut parser = Parser::new(&PATTERN, &sentence);
        if !parser.matches() {
            return Ok(None);
        }

        let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };
        let mut position = ctx.new_position(&session);

        position.set_valid(true);
        position.set_time(parser.next_date_time()?);
        position.set_longitude(parser.next_double_or(0.0)?)?;
        position.set_latitude(parser.next_double_or(0.0)?)?;
        position.set_speed(units::knots_from_kph(parser.next_int_or(0)? as f64));
        position.set_course(parser.next_int_or(0)? as f64);
        position.set_altitude(parser.next_int_or(0)? as f64);

        position.set(Position::KEY_SATELLITES, parser.next_int()?);
        position.set(Position::KEY_EVENT, parser.next_int()?);
        position.set(Position::KEY_ODOMETER, parser.next_double_or(0.0)? * 1000.0);
        position.set(Position::KEY_INPUT, parser.next_int()?);
        position.set(format!("{}1", Position::PREFIX_ADC), parser.next_double()?);
        position.set(format!("{}2", Position::PREFIX_ADC), parser.next_double()?);
        position.set(Position::KEY_OUTPUT, parser.next_int()?);
        position.set(Position::KEY_ROAMING, parser.next_int_or(0)? == 1);

        let rssi = parser.next_int_or(0)?;
        position.set_network(Network::from(CellTower::with_signal(
            parser.next_int_or(0)?,
            parser.next_int_or(0)?,
            parser.next_hex_int_or(0)?,
            parser.next_hex_int_or(0)? as i64,
            rssi,
        )));

        position.set(Position::KEY_BATTERY, parser.next_double()?);
        position.set(Position::KEY_DRIVER_UNIQUE_ID, parser.next());

        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("avema", |pipeline, class, _args| match class {
    "AvemaProtocolDecoder" => {
        pipeline.decoder(AvemaDecoder);
    }
    other => panic!("{other}"),
});
