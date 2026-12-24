// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2019 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("sanul").tcp(|pipeline, _config| {
        pipeline.frame(LengthFieldBasedFrameDecoder::new(MAX_FRAME_LENGTH, 3, 2).little_endian()).decoder(SanulDecoder);
    })
}

const MSG_LOGIN: i32 = 0;
const MSG_LOCATION: i32 = 1;
const MSG_RESPONSE: i32 = 5;

struct SanulDecoder;

fn send_response(ctx: &mut Context, kind: i32) {
    let mut response = ByteBuf::new();
    response
        .write_byte(0xaa) // header
        .write_short_le(0x85da) // reserved
        .write_short_le(15) // length
        .write_byte(1) // edition
        .write_short_le(MSG_RESPONSE)
        .write_short_le(kind)
        .write_int_le(0) // command id
        .write_byte(0) // status
        .write_byte(0) // result length
        .write_int_le(0x20000); // result data ?
    ctx.write(response);
}

impl ProtocolDecoder for SanulDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;

        buf.read_unsigned_byte()?; // header
        buf.read_unsigned_short_le()?; // reserved
        buf.read_unsigned_short_le()?; // length
        buf.read_unsigned_byte()?; // edition

        let kind = buf.read_unsigned_short_le()?;

        buf.read_unsigned_int_le()?; // command id

        send_response(ctx, kind);

        match kind {
            MSG_LOGIN => {
                ctx.device_session(&[buf.to_ascii().trim_matches(|c: char| c <= ' ')])?;
                Ok(None)
            }
            MSG_LOCATION => {
                let Some(session) = ctx.existing_session()? else { return Ok(None) };
                let mut position = ctx.new_position(&session);
                ctx.last_location(&mut position, None);
                Ok(Some(vec![position]))
            }
            _ => Ok(None),
        }
    }
}

fleet_core::protocol_test!("sanul", |pipeline, class, _args| match class {
    "SanulProtocolDecoder" => {
        pipeline.decoder(SanulDecoder);
    }
    other => panic!("{other}"),
});
