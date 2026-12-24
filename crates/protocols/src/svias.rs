// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2018 - 2019 Anton Tananaev (anton@traccar.org),
// Copyright 2018 Andrey Kunitsyn (andrey@traccar.org), Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("svias")
        .data_commands(&[
            Command::TYPE_CUSTOM,
            Command::TYPE_POSITION_SINGLE,
            Command::TYPE_SET_ODOMETER,
            Command::TYPE_ENGINE_STOP,
            Command::TYPE_ENGINE_RESUME,
            Command::TYPE_ALARM_ARM,
            Command::TYPE_ALARM_DISARM,
            Command::TYPE_ALARM_REMOVE,
        ])
        .tcp(|pipeline, _config| {
            pipeline
                .frame(CharacterDelimiterFrameDecoder::new(MAX_FRAME_LENGTH, &["]"]))
                .string_encoder()
                .string_decoder()
                .encoder(SviasEncoder)
                .decoder(SviasDecoder);
        })
}

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("[") // delimiter
        .number("d{4},") // hardware version
        .number("d{4},") // software version
        .number("d+,") // index
        .number("(d+),") // imei
        .number("d+,") // hour meter
        .number("(d+)(dd)(dd),") // date (dmmyy)
        .number("(d+)(dd)(dd),") // time (hmmss)
        .number("(-?)(d+)(dd)(d{5}),") // latitude
        .number("(-?)(d+)(dd)(d{5}),") // longitude
        .number("(d+),") // speed
        .number("(d+),") // course
        .number("(d+),") // odometer
        .number("(d+),") // input
        .number("(d+),") // output / status
        .number("(d),")
        .number("(d),")
        .number("(d+),") // power
        .number("(d+),") // battery level
        .number("(d+),") // rssi
        .any()
        .compile()
});

struct SviasDecoder;

impl ProtocolDecoder for SviasDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        ctx.write("@");

        let sentence = message.into_text()?;
        let mut parser = Parser::new(&PATTERN, &sentence);
        if !parser.matches() {
            return Ok(None);
        }

        let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };

        let mut position = ctx.new_position(&session);

        position.set_time(parser.next_date_time_as(DateTimeFormat::DmyHms)?);
        position.set_latitude(parser.next_coordinate_as(CoordinateFormat::HemDegMinMin)?)?;
        position.set_longitude(parser.next_coordinate_as(CoordinateFormat::HemDegMinMin)?)?;
        position.set_speed(units::knots_from_kph(parser.next_double_or(0.0)? / 100.0));
        position.set_course(parser.next_double_or(0.0)? / 100.0);

        position.set(Position::KEY_ODOMETER, parser.next_int_or(0)? * 100);

        let input = parser.next_int_or(0)?;
        let output = parser.next_int_or(0)?;

        position.add_alarm(bits::check(input, 0).then_some(Position::ALARM_SOS));
        position.set(Position::KEY_IGNITION, bits::check(input, 4));
        position.set_valid(bits::check(output, 0));

        // Traccar doesn't skip the two single digits, so they shift the next three values.
        position.set(Position::KEY_POWER, parser.next_int_or(0)? as f64 / 1000.0);
        position.set(Position::KEY_BATTERY_LEVEL, parser.next_int()?);
        position.set(Position::KEY_RSSI, parser.next_int()?);

        Ok(Some(vec![position]))
    }
}

struct SviasEncoder;

impl ProtocolEncoder for SviasEncoder {
    fn encode(&mut self, _ctx: &mut Context, command: &mut Command) -> Result<Option<Message>> {
        let text = match command.kind.as_str() {
            Command::TYPE_CUSTOM => command.text(Command::KEY_DATA),
            Command::TYPE_POSITION_SINGLE => "AT+STR=1*".to_owned(),
            Command::TYPE_SET_ODOMETER => format!("AT+ODT={}*", command.text(Command::KEY_DATA)),
            Command::TYPE_ENGINE_STOP => "AT+OUT=1,1*".to_owned(),
            Command::TYPE_ENGINE_RESUME => "AT+OUT=1,0*".to_owned(),
            Command::TYPE_ALARM_ARM => "AT+OUT=2,1*".to_owned(),
            Command::TYPE_ALARM_DISARM => "AT+OUT=2,0*".to_owned(),
            Command::TYPE_ALARM_REMOVE => "AT+PNC=600*".to_owned(),
            _ => return Ok(None),
        };
        Ok(Some(text.into()))
    }
}

fleet_core::protocol_test!("svias", |pipeline, class, _args| match class {
    "SviasProtocolDecoder" => {
        pipeline.decoder(SviasDecoder);
    }
    other => panic!("{other}"),
});
