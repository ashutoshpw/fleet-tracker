// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2015 - 2019 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("aquila").tcp(|pipeline, _config| {
        pipeline
            .frame(LineBasedFrameDecoder::new(MAX_FRAME_LENGTH))
            .string_decoder()
            .string_encoder()
            .decoder(AquilaDecoder);
    })
}

static PATTERN_A: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("$$")
        .expression("[^,]*,") // client
        .number("(d+),") // device serial number
        .number("(d+),") // event
        .number("(-?d+.d+),") // latitude
        .number("(-?d+.d+),") // longitude
        .number("(dd)(dd)(dd)") // date (yymmdd)
        .number("(dd)(dd)(dd),") // time (hhmmss)
        .expression("([AV]),") // validity
        .group_begin()
        .number("(d+),") // gsm
        .number("(d+),") // speed
        .number("(d+),") // distance
        .group_begin()
        .number("d+,") // driver code
        .number("(d+),") // fuel
        .number("([01]),") // io 1
        .number("[01],") // case open switch
        .number("[01],") // over speed start
        .number("[01],") // over speed end
        .number("(?:d+,){3}") // reserved
        .number("([01]),") // power status
        .number("([01]),") // io 2
        .number("d+,") // reserved
        .number("([01]),") // ignition
        .number("[01],") // ignition off event
        .number("(?:d+,){7}") // reserved
        .number("[01],") // corner packet
        .number("(?:d+,){8}") // reserved
        .number("([01]),") // course bit 0
        .number("([01]),") // course bit 1
        .number("([01]),") // course bit 2
        .number("([01]),") // course bit 3
        .or()
        .number("(d+),") // course
        .number("(?:d+,){3}") // reserved
        .number("[01],") // over speed start
        .number("[01],") // over speed end
        .number("(?:d+,){3}") // reserved
        .number("([01]),") // power status
        .number("(?:d+,){2}") // reserved
        .number("[01],") // ignition on event
        .number("([01]),") // ignition
        .number("[01],") // ignition off event
        .number("(?:d+,){5}") // reserved
        .number("[01],") // low battery
        .number("[01],") // corner packet
        .number("(?:d+,){6}") // reserved
        .number("[01],") // hard acceleration
        .number("[01],") // hard braking
        .number("[01],[01],[01],[01],") // course bits
        .number("(d+),") // external voltage
        .number("(d+),") // internal voltage
        .number("(?:d+,){6}") // reserved
        .expression("P([^,]+),") // obd
        .expression("D([^,]+),") // dtcs
        .number("-?d+,") // accelerometer x
        .number("-?d+,") // accelerometer y
        .number("-?d+,") // accelerometer z
        .number("d+,") // delta distance
        .or()
        .number("(d+),") // course
        .number("(d+),") // satellites
        .number("(d+.d+),") // hdop
        .number("(?:d+,){2}") // reserved
        .number("(d+),") // adc 1
        .number("([01]),") // di 1
        .number("[01],") // case open
        .number("[01],") // over speed start
        .number("[01],") // over speed end
        .number("(?:[01],){2}") // reserved
        .number("[01],") // immobilizer
        .number("([01]),") // power status
        .number("([01]),") // di 2
        .number("(?:[01],){2}") // reserved
        .number("([01]),") // ignition
        .number("(?:[01],){6}") // reserved
        .number("[01],") // low battery
        .number("[01],") // corner packet
        .number("(?:[01],){4}") // reserved
        .number("[01],") // do 1
        .number("[01],") // reserved
        .number("[01],") // hard acceleration
        .number("[01],") // hard braking
        .number("(?:[01],){4}") // reserved
        .number("(d+),") // external voltage
        .number("(d+),") // internal voltage
        .group_end()
        .or()
        .number("(d+),") // sensor id
        .expression("([^,]+),") // sensor data
        .group_end()
        .text("*")
        .number("xx") // checksum
        .compile()
});

/// Text without its first and last character.
fn unwrap_brackets(text: &str) -> Result<&str> {
    java::substring(text, 1, java::len(text) - 1)
}

struct AquilaDecoder;

impl ProtocolDecoder for AquilaDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let sentence = message.into_text()?;
        let mut parser = Parser::new(&PATTERN_A, &sentence);
        if !parser.matches() {
            return Ok(None);
        }

        let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };
        let mut position = ctx.new_position(&session);

        position.set(Position::KEY_EVENT, parser.next_int_or(0)?);

        position.set_latitude(parser.next_double_or(0.0)?)?;
        position.set_longitude(parser.next_double_or(0.0)?)?;

        position.set_time(parser.next_date_time()?);

        position.set_valid(parser.next_str()? == "A");

        if parser.has_next_n(3) {
            position.set(Position::KEY_RSSI, parser.next_int_or(0)?);
            position.set_speed(units::knots_from_kph(parser.next_double_or(0.0)?));
            position.set(Position::KEY_ODOMETER, parser.next_int_or(0)?);
        }

        let input = |index| format!("{}{index}", Position::PREFIX_IN);

        if parser.has_next_n(9) {
            position.set(Position::KEY_FUEL, parser.next_int()?);
            position.set(input(1), parser.next());
            position.set(Position::KEY_CHARGE, parser.next_str()? == "1");
            position.set(input(2), parser.next());

            position.set(Position::KEY_IGNITION, parser.next_int_or(0)? == 1);

            let mut course = 0;
            for _ in 0..4 {
                course = (course << 1) + parser.next_int_or(0)?;
            }
            if course > 0 && course <= 8 {
                position.set_course(((course - 1) * 45) as f64);
            }
        } else if parser.has_next_n(7) {
            position.set_course(parser.next_int_or(0)? as f64);

            position.set(Position::KEY_CHARGE, parser.next_str()? == "1");
            position.set(Position::KEY_IGNITION, parser.next_int_or(0)? == 1);
            position.set(Position::KEY_POWER, parser.next_int_or(0)?);
            position.set(Position::KEY_BATTERY, parser.next_int_or(0)?);

            position.set("obd", unwrap_brackets(parser.next_str()?)?);
            position.set(Position::KEY_DTCS, unwrap_brackets(parser.next_str()?)?.replace('|', " "));
        } else if parser.has_next_n(10) {
            position.set_course(parser.next_int_or(0)? as f64);

            position.set(Position::KEY_SATELLITES, parser.next_int_or(0)?);
            position.set(Position::KEY_HDOP, parser.next_double_or(0.0)?);
            position.set(format!("{}1", Position::PREFIX_ADC), parser.next_int_or(0)?);
            position.set(input(1), parser.next_int_or(0)?);
            position.set(Position::KEY_CHARGE, parser.next_str()? == "1");
            position.set(input(2), parser.next_int_or(0)?);
            position.set(Position::KEY_IGNITION, parser.next_int_or(0)? == 1);
            position.set(Position::KEY_POWER, parser.next_int_or(0)?);
            position.set(Position::KEY_BATTERY, parser.next_int_or(0)?);
        } else if parser.has_next_n(2) {
            position.set("sensorId", parser.next_int()?);
            position.set("sensorData", parser.next());
        }

        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("aquila", |pipeline, class, _args| match class {
    "AquilaProtocolDecoder" => {
        pipeline.decoder(AquilaDecoder);
    }
    other => panic!("{other}"),
});
