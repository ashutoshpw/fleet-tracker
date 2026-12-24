// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2012 - 2019 Anton Tananaev (anton@traccar.org),
// Copyright 2017 Jose Castellanos, Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("enfora")
        .data_commands(&[Command::TYPE_CUSTOM, Command::TYPE_ENGINE_STOP, Command::TYPE_ENGINE_RESUME])
        .tcp(|pipeline, _config| {
            pipeline
                .frame(LengthFieldBasedFrameDecoder::with_adjustment(MAX_FRAME_LENGTH, 0, 2, -2, 2))
                .encoder(EnforaEncoder)
                .decoder(EnforaDecoder);
        })
        .udp(|pipeline, _config| {
            pipeline.encoder(EnforaEncoder).decoder(EnforaDecoder);
        })
}

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("GPRMC,")
        .number("(dd)(dd)(dd).?d*,") // time (hhmmss)
        .expression("([AV]),") // validity
        .number("(dd)(dd.d+),") // latitude
        .expression("([NS]),")
        .number("(ddd)(dd.d+),") // longitude
        .expression("([EW]),")
        .number("(d+.d+)?,") // speed
        .number("(d+.d+)?,") // course
        .number("(dd)(dd)(dd),") // date (ddmmyy)
        .any()
        .compile()
});

const IMEI_LENGTH: i32 = 15;

struct EnforaDecoder;

/// Finds 15 digits in a row. As in Traccar, a match at index 0 only counts if it is the only place to look.
fn find_imei(buf: &ByteBuf) -> Result<Option<i32>> {
    let mut index = -1;
    for i in buf.reader_index()..buf.writer_index() - IMEI_LENGTH {
        index = if buf.bytes(i, IMEI_LENGTH)?.iter().all(u8::is_ascii_digit) { i } else { -1 };
        if index > 0 {
            break;
        }
    }
    Ok((index != -1).then_some(index))
}

impl ProtocolDecoder for EnforaDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let buf = message.into_binary()?;

        let Some(index) = find_imei(&buf)? else { return Ok(None) };
        let imei = buf.get_string(index, IMEI_LENGTH)?;
        let Some(session) = ctx.device_session(&[&imei])? else { return Ok(None) };

        let start = buf.index_of_bytes(b"GPRMC", buf.reader_index(), buf.writer_index());
        if start == -1 {
            return Ok(None);
        }

        let sentence = buf.get_string(start, buf.readable_bytes() - start)?;
        let mut parser = Parser::new(&PATTERN, &sentence);
        if !parser.matches() {
            return Ok(None);
        }

        let mut position = ctx.new_position(&session);

        let builder =
            DateBuilder::new().set_time(parser.next_int_or(0)?, parser.next_int_or(0)?, parser.next_int_or(0)?);

        position.set_valid(parser.next_str()? == "A");
        position.set_latitude(parser.next_coordinate()?)?;
        position.set_longitude(parser.next_coordinate()?)?;
        position.set_speed(parser.next_double_or(0.0)?);
        position.set_course(parser.next_double_or(0.0)?);

        let builder = builder.set_date_reverse(parser.next_int_or(0)?, parser.next_int_or(0)?, parser.next_int_or(0)?);
        position.set_time(builder.get_date());

        Ok(Some(vec![position]))
    }
}

struct EnforaEncoder;

fn encode_content(content: &str) -> ByteBuf {
    let mut buf = ByteBuf::new();
    buf.write_short(java::len(content) + 6)
        .write_short(0) // index
        .write_byte(0x04) // command type
        .write_byte(0) // optional header
        .write_string(content);
    buf
}

impl ProtocolEncoder for EnforaEncoder {
    fn encode(&mut self, _ctx: &mut Context, command: &mut Command) -> Result<Option<Message>> {
        let content = match command.kind.as_str() {
            Command::TYPE_CUSTOM => command.get_string(Command::KEY_DATA).context("command has no data")?,
            Command::TYPE_ENGINE_STOP => "AT$IOGP3=1".to_owned(),
            Command::TYPE_ENGINE_RESUME => "AT$IOGP3=0".to_owned(),
            _ => return Ok(None),
        };
        Ok(Some(encode_content(&content).into()))
    }
}

fleet_core::protocol_test!("enfora", |pipeline, class, _args| match class {
    "EnforaProtocolDecoder" => {
        pipeline.decoder(EnforaDecoder);
    }
    "EnforaProtocolEncoder" => {
        pipeline.encoder(EnforaEncoder);
    }
    other => panic!("{other}"),
});
