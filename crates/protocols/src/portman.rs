// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2020 - 2023 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("portman").data_commands(&[Command::TYPE_ENGINE_STOP, Command::TYPE_ENGINE_RESUME]).tcp(
        |pipeline, _config| {
            pipeline
                .frame(LineBasedFrameDecoder::new(MAX_FRAME_LENGTH))
                .string_encoder()
                .string_decoder()
                .encoder(PortmanEncoder)
                .decoder(PortmanDecoder);
        },
    )
}

static PATTERN_STANDARD: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .group_begin()
        .text("$PTMLA,") // header
        .or()
        .text("%%") // header
        .group_end()
        .expression("([^,]+),") // id
        .expression("([ABCL]),") // validity
        .number("(dd)(dd)(dd)") // date (yymmdd)
        .number("(dd)(dd)(dd),") // time (hhmmss)
        .expression("([NS])")
        .number("(dd)(dd.d+)") // latitude
        .expression("([EW])")
        .number("(d{2,3})(dd.d+),") // longitude
        .number("(d+),") // speed
        .number("(d+),") // course
        .number("(?:NA|C(-?d+)),") // temperature
        .number("(x{8}),") // status
        .group_begin()
        .text("NA")
        .or()
        .number("F(d+)") // fuel
        .or()
        .number("(d+)") // card id
        .group_end_with(",")
        .number("(d+),") // event
        .number("(d+),") // satellites
        .number("(d+.d+),") // odometer
        .number("(d+)") // rssi
        .number(",G(d+)")
        .optional() // fuel
        .any()
        .compile()
});

static PATTERN_EXTENDED: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("$EXT,") // header
        .expression("([^,]+),") // id
        .expression("([ABCL]),") // validity
        .number("(dd)(dd)(dd)") // date (yymmdd)
        .number("(dd)(dd)(dd),") // time (hhmmss)
        .expression("([NS])")
        .number("(dd)(dd.d+)") // latitude
        .expression("([EW])")
        .number("(d{2,3})(dd.d+),") // longitude
        .number("(d+),") // speed
        .number("(d+),") // course
        .number("(?:NA|C(-?d+)),") // temperature
        .number("(?:NA|F(d+)),") // fuel
        .number("(d+),") // satellites
        .number("(d+),") // rssi
        .number("(d+.d+),") // odometer
        .number("(?:NA|(d+)),") // card id
        .number("(x{8}),") // status
        .number("(d+)") // event
        .any()
        .compile()
});

struct PortmanDecoder;

/// Reads the fields that both formats start with.
fn decode_common(ctx: &mut Context, parser: &mut Parser) -> Result<Option<Position>> {
    let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };
    let mut position = ctx.new_position(&session);

    position.set_valid(parser.next_str()? != "L");
    position.set_time(parser.next_date_time()?);
    position.set_latitude(parser.next_coordinate_as(CoordinateFormat::HemDegMin)?)?;
    position.set_longitude(parser.next_coordinate_as(CoordinateFormat::HemDegMin)?)?;
    position.set_speed(units::knots_from_kph(parser.next_int_or(0)? as f64));
    position.set_course(parser.next_int_or(0)? as f64);

    position.set(format!("{}1", Position::PREFIX_TEMP), parser.next());
    Ok(Some(position))
}

fn decode_standard(ctx: &mut Context, sentence: &str) -> Decoded {
    let mut parser = Parser::new(&PATTERN_STANDARD, sentence);
    if !parser.matches() {
        return Ok(None);
    }
    let Some(mut position) = decode_common(ctx, &mut parser)? else { return Ok(None) };

    position.set(Position::KEY_STATUS, parser.next_hex_long()?);
    if parser.has_next() {
        position.set(Position::KEY_FUEL, parser.next_int_or(0)? as f64 / 10.0);
    }
    position.set(Position::KEY_DRIVER_UNIQUE_ID, parser.next());

    let event = parser.next_int_or(0)?;
    position.set(Position::KEY_EVENT, event);
    match event {
        253 => position.set(Position::KEY_IGNITION, true),
        254 => position.set(Position::KEY_IGNITION, false),
        _ => {}
    }

    position.set(Position::KEY_SATELLITES, parser.next_int()?);
    position.set(Position::KEY_ODOMETER, parser.next_double_or(0.0)? * 1000.0);
    position.set(Position::KEY_RSSI, parser.next_int()?);
    position.set(Position::KEY_FUEL, parser.next_int()?);

    Ok(Some(vec![position]))
}

fn decode_extended(ctx: &mut Context, sentence: &str) -> Decoded {
    let mut parser = Parser::new(&PATTERN_EXTENDED, sentence);
    if !parser.matches() {
        return Ok(None);
    }
    let Some(mut position) = decode_common(ctx, &mut parser)? else { return Ok(None) };

    position.set(Position::KEY_FUEL, parser.next_int()?);
    position.set(Position::KEY_SATELLITES, parser.next_int()?);
    position.set(Position::KEY_RSSI, parser.next_int()?);
    position.set(Position::KEY_ODOMETER, parser.next_double_or(0.0)? * 1000.0);
    position.set(Position::KEY_DRIVER_UNIQUE_ID, parser.next());
    position.set(Position::KEY_STATUS, parser.next_hex_long()?);
    position.set(Position::KEY_EVENT, parser.next_int()?);

    Ok(Some(vec![position]))
}

impl ProtocolDecoder for PortmanDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let sentence = message.into_text()?;
        if sentence.starts_with("%%") || sentence.starts_with("$PTMLA") {
            decode_standard(ctx, &sentence)
        } else if sentence.starts_with("$EXT") {
            decode_extended(ctx, &sentence)
        } else {
            Ok(None)
        }
    }
}

struct PortmanEncoder;

impl ProtocolEncoder for PortmanEncoder {
    fn encode(&mut self, ctx: &mut Context, command: &mut Command) -> Result<Option<Message>> {
        let code = match command.kind.as_str() {
            Command::TYPE_ENGINE_STOP => "XA5",
            Command::TYPE_ENGINE_RESUME => "XA6",
            _ => return Ok(None),
        };
        Ok(Some(format!("&&{},{code}\r\n", ctx.unique_id(command.device_id)?).into()))
    }
}

fleet_core::protocol_test!("portman", |pipeline, class, _args| match class {
    "PortmanProtocolDecoder" => {
        pipeline.decoder(PortmanDecoder);
    }
    "PortmanProtocolEncoder" => {
        pipeline.encoder(PortmanEncoder);
    }
    other => panic!("{other}"),
});
