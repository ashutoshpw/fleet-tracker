// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2019 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("pt215").tcp(|pipeline, _config| {
        pipeline
            .frame(LengthFieldBasedFrameDecoder::with_adjustment(MAX_FRAME_LENGTH, 2, 1, -1, 0))
            .decoder(Pt215Decoder);
    })
}

const MSG_LOGIN: i32 = 0x01;
const MSG_GPS_REALTIME: i32 = 0x10;
const MSG_GPS_OFFLINE: i32 = 0x11;

fn send_response(ctx: &mut Context, kind: i32, content: &[u8]) {
    let mut response = ByteBuf::new();
    response
        .write_string("XX")
        .write_byte(1 + content.len() as i32)
        .write_byte(kind)
        .write_bytes(content)
        .write_string("\r\n");
    ctx.write(response);
}

struct Pt215Decoder;

impl ProtocolDecoder for Pt215Decoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;

        buf.skip_bytes(2)?; // header
        buf.read_unsigned_byte()?; // length
        let kind = buf.read_unsigned_byte()?;

        match kind {
            MSG_LOGIN => {
                ctx.device_session(&[java::substring_from(&buf.read_hex(8)?, 1)?])?;
                send_response(ctx, kind, &[]);
                Ok(None)
            }
            MSG_GPS_OFFLINE | MSG_GPS_REALTIME => decode_location(ctx, &mut buf, kind),
            _ => Ok(None),
        }
    }
}

fn decode_location(ctx: &mut Context, buf: &mut ByteBuf, kind: i32) -> Decoded {
    let Some(session) = ctx.existing_session()? else { return Ok(None) };
    let mut position = ctx.new_position(&session);

    send_response(ctx, kind, buf.bytes(buf.reader_index(), 6)?);

    let date = DateBuilder::new()
        .set_date(buf.read_unsigned_byte()?, buf.read_unsigned_byte()?, buf.read_unsigned_byte()?)
        .set_time(buf.read_unsigned_byte()?, buf.read_unsigned_byte()?, buf.read_unsigned_byte()?);
    position.set_time(date.get_date());

    let latitude = buf.read_unsigned_int()? as f64 / 60.0 / 30000.0;
    let longitude = buf.read_unsigned_int()? as f64 / 60.0 / 30000.0;

    let flags = buf.read_unsigned_short()?;
    position.set_course(bits::to(flags, 10) as f64);
    position.set_valid(bits::check(flags, 12));

    position.set_latitude(if bits::check(flags, 10) { latitude } else { -latitude })?;
    position.set_longitude(if bits::check(flags, 11) { -longitude } else { longitude })?;

    Ok(Some(vec![position]))
}

fleet_core::protocol_test!("pt215", |pipeline, class, _args| match class {
    "Pt215ProtocolDecoder" => {
        pipeline.decoder(Pt215Decoder);
    }
    other => panic!("{other}"),
});
