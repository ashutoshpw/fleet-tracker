// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2017 - 2018 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("m2c").tcp(|pipeline, _config| {
        pipeline
            .frame(CharacterDelimiterFrameDecoder::new(MAX_FRAME_LENGTH_LARGE, &["]"]))
            .string_decoder()
            .string_encoder()
            .decoder(M2cDecoder);
    })
}

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("#M2C,")
        .expression("[^,]+,") // model
        .expression("[^,]+,") // firmware
        .number("d+,") // protocol
        .number("(d+),") // imei
        .number("(d+),") // index
        .expression("([LH]),") // archive
        .number("d+,") // priority
        .number("(d+),") // event
        .number("(dd)(dd)(dd),") // date (yymmdd)
        .number("(dd)(dd)(dd),") // time (hhmmss)
        .number("(-?d+.d+),") // latitude
        .number("(-?d+.d+),") // longitude
        .number("(-?d+),") // altitude
        .number("(d+),") // course
        .number("(d+.d+),") // speed
        .number("(d+),") // satellites
        .number("(d+),") // odometer
        .number("(d+),") // input
        .number("(d+),") // output
        .number("(d+),") // power
        .number("(d+),") // battery
        .number("(d+),") // adc 1
        .number("(d+),") // adc 2
        .number("(d+.?d*),") // temperature
        .any()
        .compile()
});

fn decode_position(ctx: &mut Context, line: &str) -> Result<Option<Position>> {
    let mut parser = Parser::new(&PATTERN, line);
    if !parser.matches() {
        return Ok(None);
    }

    let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };
    let mut position = ctx.new_position(&session);

    position.set(Position::KEY_INDEX, parser.next_int()?);

    if parser.next_str()? == "H" {
        position.set(Position::KEY_ARCHIVE, true);
    }

    position.set(Position::KEY_EVENT, parser.next_int()?);

    position.set_valid(true);
    position.set_time(parser.next_date_time()?);
    position.set_latitude(parser.next_double_or(0.0)?)?;
    position.set_longitude(parser.next_double_or(0.0)?)?;
    position.set_altitude(parser.next_int_or(0)? as f64);
    position.set_course(parser.next_int_or(0)? as f64);
    position.set_speed(units::knots_from_kph(parser.next_double_or(0.0)?));

    position.set(Position::KEY_SATELLITES, parser.next_int()?);
    position.set(Position::KEY_ODOMETER, parser.next_long()?);
    position.set(Position::KEY_INPUT, parser.next_int()?);
    position.set(Position::KEY_OUTPUT, parser.next_int()?);
    position.set(Position::KEY_POWER, parser.next_int_or(0)? as f64 / 1000.0);
    position.set(Position::KEY_BATTERY, parser.next_int_or(0)? as f64 / 1000.0);
    position.set(format!("{}1", Position::PREFIX_ADC), parser.next_int()?);
    position.set(format!("{}2", Position::PREFIX_ADC), parser.next_int()?);
    position.set(format!("{}1", Position::PREFIX_TEMP), parser.next_double()?);

    Ok(Some(position))
}

struct M2cDecoder;

impl ProtocolDecoder for M2cDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let sentence = message.into_text()?;
        let sentence = java::substring_from(&sentence, 1)?; // remove start symbol

        let mut positions = Vec::new();
        for line in java::split(sentence, "\r\n") {
            if !line.is_empty() {
                positions.extend(decode_position(ctx, line)?);
            }
        }
        Ok(Some(positions))
    }
}

fleet_core::protocol_test!("m2c", |pipeline, class, _args| match class {
    "M2cProtocolDecoder" => {
        pipeline.decoder(M2cDecoder);
    }
    other => panic!("{other}"),
});
