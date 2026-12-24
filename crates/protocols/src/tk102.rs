// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2013 - 2018 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("tk102").tcp(|pipeline, _config| {
        pipeline
            .frame(LengthFieldBasedFrameDecoder::with_adjustment(MAX_FRAME_LENGTH, 1 + 1 + 10, 1, 1, 0))
            .decoder(Tk102Decoder);
    })
}

const MSG_LOGIN_REQUEST: i32 = 0x80;
const MSG_LOGIN_REQUEST_2: i32 = 0x21;
const MSG_LOGIN_RESPONSE: i32 = 0x00;
const MSG_HEARTBEAT_REQUEST: i32 = 0xF0;
const MSG_HEARTBEAT_RESPONSE: i32 = 0xFF;

const MODE_GPRS: i32 = 0x30;

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("(")
        .expression("[A-Z]+")
        .number("(dd)(dd)(dd)") // time (hhmmss)
        .expression("([AV])") // validity
        .number("(dd)(dd.dddd)([NS])") // latitude
        .number("(ddd)(dd.dddd)([EW])") // longitude
        .number("(ddd.ddd)") // speed
        .number("(dd)(dd)(dd)") // date (ddmmyy)
        .any()
        .text(")")
        .compile()
});

fn send_response(ctx: &mut Context, kind: i32, data_sequence: &ByteBuf, content: &ByteBuf) {
    let mut response = ByteBuf::new();
    response
        .write_byte(b'[' as i32)
        .write_byte(kind)
        .write_buf(data_sequence)
        .write_byte(content.readable_bytes())
        .write_buf(content)
        .write_byte(b']' as i32);
    ctx.write(response);
}

struct Tk102Decoder;

impl ProtocolDecoder for Tk102Decoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;

        buf.skip_bytes(1)?; // header
        let kind = buf.read_unsigned_byte()?;
        let data_sequence = buf.read_slice(10)?;
        let length = buf.read_unsigned_byte()?;

        match kind {
            MSG_LOGIN_REQUEST | MSG_LOGIN_REQUEST_2 => {
                let data = buf.read_slice(length)?;
                let id = if kind == MSG_LOGIN_REQUEST { data.to_ascii() } else { data.get_string(1, 15)? };

                if ctx.device_session(&[&id])?.is_some() {
                    let mut response = ByteBuf::new();
                    response.write_byte(MODE_GPRS).write_buf(&data);
                    send_response(ctx, MSG_LOGIN_RESPONSE, &data_sequence, &response);
                }
                Ok(None)
            }
            MSG_HEARTBEAT_REQUEST => {
                send_response(ctx, MSG_HEARTBEAT_RESPONSE, &data_sequence, &buf.read_slice(length)?);
                Ok(None)
            }
            _ => decode_location(ctx, &mut buf, length),
        }
    }
}

fn decode_location(ctx: &mut Context, buf: &mut ByteBuf, length: i32) -> Decoded {
    let Some(session) = ctx.existing_session()? else { return Ok(None) };

    let sentence = buf.read_string(length)?;
    let mut parser = Parser::new(&PATTERN, &sentence);
    if !parser.matches() {
        return Ok(None);
    }

    let mut position = ctx.new_position(&session);

    let time = DateBuilder::new().set_time(parser.next_int_or(0)?, parser.next_int_or(0)?, parser.next_int_or(0)?);

    position.set_valid(parser.next_str()? == "A");
    position.set_latitude(parser.next_coordinate()?)?;
    position.set_longitude(parser.next_coordinate()?)?;
    position.set_speed(parser.next_double_or(0.0)?);

    let date = time.set_date_reverse(parser.next_int_or(0)?, parser.next_int_or(0)?, parser.next_int_or(0)?);
    position.set_time(date.get_date());

    Ok(Some(vec![position]))
}

fleet_core::protocol_test!("tk102", |pipeline, class, _args| match class {
    "Tk102ProtocolDecoder" => {
        pipeline.decoder(Tk102Decoder);
    }
    other => panic!("{other}"),
});
