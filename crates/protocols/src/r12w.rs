// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2021 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("r12w").tcp(|pipeline, _config| {
        pipeline
            .frame(LineBasedFrameDecoder::new(MAX_FRAME_LENGTH))
            .string_encoder()
            .string_decoder()
            .decoder(R12wDecoder);
    })
}

struct R12wDecoder;

fn send_response(ctx: &mut Context, kind: &str, id: &str, data: &str) {
    let sentence = format!("$HX,{kind},{id},{data},#");
    // Java's checksum counts a character outside ASCII as `?`.
    let checksum = checksum::xor(ByteBuf::from(sentence.as_str()).as_slice());
    ctx.write(format!("{sentence},{checksum:02x},\r\n"));
}

impl ProtocolDecoder for R12wDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let sentence = message.into_text()?;
        let values = java::split(&sentence, ",");
        let kind = java::at(&values, 1)?;
        let id = java::at(&values, 2)?;

        if ctx.device_session(&[id])?.is_none() {
            return Ok(None);
        }

        if kind == "0001" {
            send_response(ctx, "1001", id, &format!("{},OK", java::at(&values, 3)?));
        }

        Ok(None)
    }
}

fleet_core::protocol_test!("r12w", |pipeline, class, _args| match class {
    "R12wProtocolDecoder" => {
        pipeline.decoder(R12wDecoder);
    }
    other => panic!("{other}"),
});
