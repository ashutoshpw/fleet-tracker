// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2015 - 2019 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("pretrace").data_commands(&[Command::TYPE_CUSTOM, Command::TYPE_POSITION_PERIODIC]).tcp(
        |pipeline, _config| {
            pipeline
                .frame(CharacterDelimiterFrameDecoder::new(MAX_FRAME_LENGTH, &[")"]))
                .string_encoder()
                .string_decoder()
                .encoder(PretraceEncoder)
                .decoder(PretraceDecoder);
        },
    )
}

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("(")
        .number("(d{15})") // imei
        .number("Uddd") // type
        .number("d") // gps type
        .expression("([AV])") // validity
        .number("(dd)(dd)(dd)") // date (yymmdd)
        .number("(dd)(dd)(dd)") // time (hhmmss)
        .number("(dd)(dd.dddd)") // latitude
        .expression("([NS])")
        .number("(ddd)(dd.dddd)") // longitude
        .expression("([EW])")
        .number("(ddd)") // speed
        .number("(ddd)") // course
        .number("(xxx)") // altitude
        .number("(x{8})") // odometer
        .number("(x)") // satellites
        .number("(dd)") // hdop
        .number("(dd)") // gsm
        .expression("(.{8}),&") // state
        .expression("(.+)?") // optional data
        .text("^")
        .number("xx") // checksum
        .compile()
});

struct PretraceDecoder;

impl ProtocolDecoder for PretraceDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let sentence = message.into_text()?;
        let mut parser = Parser::new(&PATTERN, &sentence);
        if !parser.matches() {
            return Ok(None);
        }

        let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };
        let mut position = ctx.new_position(&session);

        position.set_valid(parser.next_str()? == "A");

        position.set_time(parser.next_date_time()?);

        position.set_latitude(parser.next_coordinate()?)?;
        position.set_longitude(parser.next_coordinate()?)?;
        position.set_speed(units::knots_from_kph(parser.next_int_or(0)? as f64));
        position.set_course(parser.next_int_or(0)? as f64);
        position.set_altitude(parser.next_hex_int_or(0)? as f64);

        position.set(Position::KEY_ODOMETER, parser.next_hex_int_or(0)?);
        position.set(Position::KEY_SATELLITES, parser.next_hex_int_or(0)?);
        position.set(Position::KEY_HDOP, parser.next_int_or(0)?);
        position.set(Position::KEY_RSSI, parser.next_int_or(0)?);

        parser.next(); // state

        if parser.has_next() {
            for value in java::split(parser.next_str()?, ",") {
                decode_value(&mut position, value)?;
            }
        }

        Ok(Some(vec![position]))
    }
}

fn decode_value(position: &mut Position, value: &str) -> Result<()> {
    let hex = || java::parse_int_radix(java::substring_from(value, 2)?, 16).map(f64::from);
    let index = || java::char_at(value, 1);
    match java::char_at(value, 0)? {
        'P' if index()? != '1' => position.set(Position::KEY_POWER, hex()? / 100.0),
        'P' if java::char_at(value, 4)? == '%' => {
            position.set(Position::KEY_BATTERY_LEVEL, java::parse_int(java::substring(value, 2, 4)?)?);
        }
        'P' => position.set(Position::KEY_BATTERY, hex()? / 100.0),
        'T' => {
            let temperature = hex()? * 0.25;
            match index()? {
                '1' => position.set(Position::KEY_DEVICE_TEMP, temperature),
                digit => {
                    position.set(format!("{}{}", Position::PREFIX_TEMP, digit as i32 - '0' as i32), temperature);
                }
            }
        }
        'F' => position.set(format!("fuel{}", index()? as i32 - '0' as i32), hex()? / 100.0),
        'R' => position.set(Position::KEY_DRIVER_UNIQUE_ID, java::substring_from(value, 3)?),
        _ => {}
    }
    Ok(())
}

struct PretraceEncoder;

fn format_command(unique_id: &str, data: &str) -> Message {
    let content = format!("{unique_id}{data}");
    let checksum = checksum::xor(ByteBuf::from(content.as_str()).as_slice());
    format!("({content}^{checksum:02X})").into()
}

impl ProtocolEncoder for PretraceEncoder {
    fn encode(&mut self, ctx: &mut Context, command: &mut Command) -> Result<Option<Message>> {
        let unique_id = ctx.unique_id(command.device_id)?;

        Ok(match command.kind.as_str() {
            // Java prints a missing value as "null".
            Command::TYPE_CUSTOM => Some(format_command(&unique_id, &command.get_string_or(Command::KEY_DATA, "null"))),
            Command::TYPE_POSITION_PERIODIC => {
                let frequency = command.get_i32(Command::KEY_FREQUENCY)?;
                Some(format_command(&unique_id, &format!("D221{frequency},{frequency},,")))
            }
            _ => None,
        })
    }
}

fleet_core::protocol_test!("pretrace", |pipeline, class, _args| match class {
    "PretraceProtocolDecoder" => {
        pipeline.decoder(PretraceDecoder);
    }
    "PretraceProtocolEncoder" => {
        pipeline.encoder(PretraceEncoder);
    }
    other => panic!("{other}"),
});
