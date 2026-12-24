// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2016 - 2019 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

//! Traccar has no tests for this protocol. The vectors were recorded from Traccar with made-up input.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("carcell").data_commands(&[Command::TYPE_ENGINE_STOP, Command::TYPE_ENGINE_RESUME]).tcp(
        |pipeline, _config| {
            pipeline
                .frame(CharacterDelimiterFrameDecoder::new(MAX_FRAME_LENGTH, &["\r"]))
                .string_encoder()
                .string_decoder()
                .encoder(CarcellEncoder)
                .decoder(CarcellDecoder);
        },
    )
}

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .expression("([$%])") // memory flag
        .number("(d+),") // imei
        .group_begin()
        .number("([NS])(dd)(dd).(dddd),") // latitude
        .number("([EW])(ddd)(dd).(dddd),") // longitude
        .or()
        .text("CEL,")
        .number("([NS])(d+.d+),") // latitude
        .number("([EW])(d+.d+),") // longitude
        .group_end()
        .number("(d+),") // speed
        .number("(d+),") // course
        .group_begin()
        .number("([-+]ddd)([-+]ddd)([-+]ddd),") // x,y,z
        .or()
        .number("(d+),") // accel
        .group_end()
        .number("(d+),") // battery
        .number("(d+),") // csq
        .number("(d),") // jamming
        .number("(d+),") // hdop
        .expression("([CG]),?") // clock type
        .number("(dd)(dd)(dd),") // date (ddmmyy)
        .number("(dd)(dd)(dd),") // time (hhmmss)
        .number("(d),") // block
        .number("(d),") // ignition
        .group_begin()
        .number("(d),") // cloned
        .expression("([AF])") // panic
        .number("(d),") // painel
        .number("(d+),") // battery voltage
        .or()
        .number("(dd),") // time until delivery
        .expression("([AF])") // panic
        .number("(d),") // aux
        .number("(d{2,4}),") // battery voltage
        .number("(d{20}),") // ccid
        .group_end()
        .number("(xx)") // crc
        .any() // full format
        .compile()
});

struct CarcellDecoder;

fn decode_fields(parser: &mut Parser<'_>, position: &mut Position) -> Result<()> {
    if parser.has_next_n(8) {
        position.set_latitude(parser.next_coordinate_as(CoordinateFormat::HemDegMinMin)?)?;
        position.set_longitude(parser.next_coordinate_as(CoordinateFormat::HemDegMinMin)?)?;
    }

    if parser.has_next_n(4) {
        position.set_latitude(parser.next_coordinate_as(CoordinateFormat::HemDeg)?)?;
        position.set_longitude(parser.next_coordinate_as(CoordinateFormat::HemDeg)?)?;
    }

    position.set_speed(units::knots_from_kph(parser.next_int_or(0)? as f64));
    position.set_course(parser.next_int_or(0)? as f64);

    if parser.has_next_n(3) {
        position.set("x", parser.next_int_or(0)?);
        position.set("y", parser.next_int_or(0)?);
        position.set("z", parser.next_int_or(0)?);
    }

    if parser.has_next() {
        position.set(Position::KEY_ACCELERATION, parser.next_int_or(0)?);
    }

    position.set(Position::KEY_BATTERY, (parser.next_double_or(0.0)? + 100.0) * 0.0294);
    position.set(Position::KEY_RSSI, parser.next_int_or(0)?);
    position.set("jamming", parser.next_str()? == "1");
    position.set(Position::KEY_GPS, parser.next_int_or(0)?);

    position.set("clockType", parser.next());

    position.set_time(parser.next_date_time_as(DateTimeFormat::DmyHms)?);

    position.set("blocked", parser.next_str()? == "1");
    position.set(Position::KEY_IGNITION, parser.next_str()? == "1");

    if parser.has_next_n(4) {
        position.set("cloned", parser.next_str()? == "1");

        parser.skip(1); // panic button status

        let panel_status = parser.next_str()?;
        if panel_status == "1" {
            position.add_alarm(Position::ALARM_GENERAL);
        }
        position.set("painel", panel_status == "2");

        position.set(Position::KEY_POWER, parser.next_double_or(0.0)? / 100.0);
    }

    if parser.has_next_n(5) {
        position.set("timeUntilDelivery", parser.next_int_or(0)?);
        parser.skip(1); // panic button status
        position.set(Position::KEY_INPUT, parser.next());

        position.set(Position::KEY_POWER, parser.next_double_or(0.0)? / 100.0);

        position.set(Position::KEY_ICCID, parser.next());
    }
    Ok(())
}

impl ProtocolDecoder for CarcellDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let sentence = message.into_text()?;
        let mut parser = Parser::new(&PATTERN, &sentence);
        if !parser.matches() {
            return Ok(None);
        }

        let archive = parser.next_str()? == "%";

        let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };
        let mut position = ctx.new_position(&session);
        position.set(Position::KEY_ARCHIVE, archive);
        position.set_valid(true);

        decode_fields(&mut parser, &mut position)?;
        Ok(Some(vec![position]))
    }
}

struct CarcellEncoder;

impl ProtocolEncoder for CarcellEncoder {
    fn encode(&mut self, ctx: &mut Context, command: &mut Command) -> Result<Option<Message>> {
        let action = match command.kind.as_str() {
            Command::TYPE_ENGINE_STOP => "BA",
            Command::TYPE_ENGINE_RESUME => "BD",
            _ => return Ok(None),
        };
        Ok(Some(format!("$SRVCMD,{},{action}#\r\n", ctx.unique_id(command.device_id)?).into()))
    }
}

fleet_core::protocol_test!("carcell", |pipeline, class, _args| match class {
    "CarcellProtocolDecoder" => {
        pipeline.decoder(CarcellDecoder);
    }
    "CarcellProtocolEncoder" => {
        pipeline.encoder(CarcellEncoder);
    }
    other => panic!("{other}"),
});
