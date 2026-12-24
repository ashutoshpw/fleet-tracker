// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2012 - 2020 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("xexun").data_commands(&[Command::TYPE_ENGINE_STOP, Command::TYPE_ENGINE_RESUME]).tcp(
        |pipeline, config| {
            let full = config.get_bool(&keys::PROTOCOL_EXTENDED.with_prefix("xexun"));
            if full {
                pipeline.frame(LineBasedFrameDecoder::new(MAX_FRAME_LENGTH)); // tracker bug \n\r
            } else {
                pipeline.frame(XexunFrameDecoder);
            }
            pipeline.string_encoder().string_decoder().encoder(XexunEncoder).decoder(XexunDecoder { full });
        },
    )
}

struct XexunFrameDecoder;

impl FrameDecoder for XexunFrameDecoder {
    fn decode(&mut self, _ctx: &mut Context, buf: &mut ByteBuf) -> Result<Option<ByteBuf>> {
        if buf.readable_bytes() < 80 {
            return Ok(None);
        }

        let (start, end) = (buf.reader_index(), buf.writer_index());
        let mut begin_index = buf.index_of_bytes(b"GPRMC", start, end);
        if begin_index == -1 {
            begin_index = buf.index_of_bytes(b"GNRMC", start, end);
            if begin_index == -1 {
                return Ok(None);
            }
        }

        let identifier_index = buf.index_of_bytes(b"imei:", begin_index, end);
        if identifier_index == -1 {
            return Ok(None);
        }

        let end_index = buf.index_of(identifier_index, end, b',');
        if end_index == -1 {
            return Ok(None);
        }

        buf.skip_bytes(begin_index - start)?;
        buf.read_slice(end_index - begin_index + 1).map(Some)
    }
}

fn basic_pattern(builder: PatternBuilder) -> PatternBuilder {
    builder
        .expression("G[PN]RMC,")
        .number("(?:(dd)(dd)(dd))?.?d*,") // time (hhmmss)
        .expression("([AV]),") // validity
        .number("(d*?)(d?d.d+),([NS]),") // latitude
        .number("(d*?)(d?d.d+),([EW])?,") // longitude
        .number("(d+.?d*),") // speed
        .number("(d+.?d*)?,") // course
        .number("(?:(dd)(dd)(dd))?,") // date (ddmmyy)
        .expression("[^*]*")
        .text("*")
        .number("xx") // checksum
        .expression(r"\r\n")
        .optional()
        .expression(",([FL]),") // signal
        .expression("([^,]*),")
        .optional() // alarm
        .any()
        .number("imei:(d+),") // imei
}

static PATTERN_BASIC: LazyLock<Pattern> = LazyLock::new(|| basic_pattern(PatternBuilder::new()).compile());

static PATTERN_FULL: LazyLock<Pattern> = LazyLock::new(|| {
    let builder = PatternBuilder::new()
        .any()
        .number("(d+),") // serial
        .expression("([^,]+)?,"); // phone number
    basic_pattern(builder)
        .number("(d+),") // satellites
        .number("(-?d+.d+)?,") // altitude
        .number("[FL]:(d+.d+)V") // power
        .any()
        .compile()
});

struct XexunDecoder {
    full: bool,
}

fn decode_status(position: &mut Position, value: &str) {
    match value.to_lowercase().as_str() {
        "acc on" | "accstart" => position.set(Position::KEY_IGNITION, true),
        "acc off" | "accstop" => position.set(Position::KEY_IGNITION, false),
        "help me!" | "help me" => position.add_alarm(Position::ALARM_SOS),
        "low battery" => position.add_alarm(Position::ALARM_LOW_BATTERY),
        "move!" | "moved!" => position.add_alarm(Position::ALARM_MOVEMENT),
        _ => {}
    }
}

impl ProtocolDecoder for XexunDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let sentence = message.into_text()?;
        let mut parser = Parser::new(if self.full { &PATTERN_FULL } else { &PATTERN_BASIC }, &sentence);
        if !parser.matches() {
            return Ok(None);
        }

        let mut position = Position::new(ctx.protocol());

        if self.full {
            position.set("serial", parser.next());
            position.set("number", parser.next());
        }

        let date = DateBuilder::new().set_time(parser.next_int_or(0)?, parser.next_int_or(0)?, parser.next_int_or(0)?);

        position.set_valid(parser.next_str()? == "A");
        position.set_latitude(parser.next_coordinate()?)?;
        position.set_longitude(parser.next_coordinate()?)?;

        position.set_speed(ctx.convert_speed(parser.next_double_or(0.0)?, "kn"));

        position.set_course(parser.next_double_or(0.0)?);

        let date = date.set_date_reverse(parser.next_int_or(0)?, parser.next_int_or(0)?, parser.next_int_or(0)?);
        position.set_time(date.get_date());

        position.set("signal", parser.next());

        if let Some(status) = parser.next() {
            decode_status(&mut position, status);
        }

        let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };
        position.set_device_id(session.device_id);

        if self.full {
            position.set(Position::KEY_SATELLITES, parser.next_int()?);

            position.set_altitude(parser.next_double_or(0.0)?);

            position.set(Position::KEY_POWER, parser.next_double_or(0.0)?);
        }

        Ok(Some(vec![position]))
    }
}

struct XexunEncoder;

impl ProtocolEncoder for XexunEncoder {
    fn encode(&mut self, ctx: &mut Context, command: &mut Command) -> Result<Option<Message>> {
        ctx.init_device_password(command, "123456");
        let password = command.text(Command::KEY_DEVICE_PASSWORD);

        Ok(match command.kind.as_str() {
            Command::TYPE_ENGINE_STOP => Some(format!("powercar{password} 11").into()),
            Command::TYPE_ENGINE_RESUME => Some(format!("powercar{password} 00").into()),
            _ => None,
        })
    }
}

fleet_core::protocol_test!("xexun", |pipeline, class, args| match class {
    "XexunFrameDecoder" => {
        pipeline.frame(XexunFrameDecoder);
    }
    "XexunProtocolDecoder" => {
        pipeline.decoder(XexunDecoder { full: args.bool(0) });
    }
    other => panic!("{other}"),
});
