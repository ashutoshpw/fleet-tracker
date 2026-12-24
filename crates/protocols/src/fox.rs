// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2016 - 2018 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("fox").tcp(|pipeline, _config| {
        pipeline
            .frame(CharacterDelimiterFrameDecoder::new(MAX_FRAME_LENGTH, &["</fox>"]))
            .string_decoder()
            .string_encoder()
            .decoder(FoxDecoder);
    })
}

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .number("(d+),") // status id
        .expression("([AV]),") // validity
        .number("(dd)(dd)(dd),") // date (ddmmyy)
        .number("(dd)(dd)(dd),") // time (hhmmss)
        .number("(dd)(dd.d+),") // latitude
        .expression("([NS]),")
        .number("(ddd)(dd.d+),") // longitude
        .expression("([EW]),")
        .number("(d+.?d*)?,") // speed
        .number("(d+.?d*)?,") // course
        .expression("[^,]*,") // cell info
        .number("([01]+) ") // input
        .number("(d+) ") // power
        .number("(d+) ") // temperature
        .number("(d+) ") // rpm
        .number("(d+) ") // fuel
        .number("(d+) ") // adc 1
        .number("(d+) ") // adc 2
        .number("([01]+) ") // output
        .number("(d+),") // odometer
        .expression("(.+)") // status info
        .compile()
});

fn attribute<'a>(xml: &'a str, key: &str) -> Option<&'a str> {
    let (_, rest) = xml.split_once(&format!("{key}=\""))?;
    rest.split_once('"').map(|(value, _)| value)
}

struct FoxDecoder;

impl ProtocolDecoder for FoxDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let xml = message.into_text()?;
        let (Some(id), Some(data)) = (attribute(&xml, "id"), attribute(&xml, "data")) else { return Ok(None) };

        let Some(session) = ctx.device_session(&[id])? else { return Ok(None) };

        let mut parser = Parser::new(&PATTERN, data);
        if !parser.matches() {
            return Ok(None);
        }

        let mut position = ctx.new_position(&session);

        position.set(Position::KEY_STATUS, parser.next_int_or(0)?);

        position.set_valid(parser.next() == Some("A"));

        position.set_time(parser.next_date_time_as(DateTimeFormat::DmyHms)?);
        position.set_latitude(parser.next_coordinate()?)?;
        position.set_longitude(parser.next_coordinate()?)?;
        position.set_speed(units::knots_from_kph(parser.next_double_or(0.0)?));
        position.set_course(parser.next_double_or(0.0)?);

        position.set(Position::KEY_INPUT, parser.next_bin_int_or(0)?);
        position.set(Position::KEY_POWER, parser.next_double_or(0.0)? / 10.0);
        position.set(format!("{}1", Position::PREFIX_TEMP), parser.next_int_or(0)?);
        position.set(Position::KEY_RPM, parser.next_int_or(0)?);
        position.set(Position::KEY_FUEL, parser.next_int_or(0)?);
        position.set(format!("{}1", Position::PREFIX_ADC), parser.next_int_or(0)?);
        position.set(format!("{}2", Position::PREFIX_ADC), parser.next_int_or(0)?);
        position.set(Position::KEY_OUTPUT, parser.next_bin_int_or(0)?);
        position.set(Position::KEY_ODOMETER, parser.next_int_or(0)?);

        position.set("statusData", parser.next());

        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("fox", |pipeline, class, _args| match class {
    "FoxProtocolDecoder" => {
        pipeline.decoder(FoxDecoder);
    }
    other => panic!("{other}"),
});
