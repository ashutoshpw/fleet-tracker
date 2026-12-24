// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2017 - 2018 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("tlv").tcp(|pipeline, _config| {
        pipeline.frame(CharacterDelimiterFrameDecoder::new(MAX_FRAME_LENGTH, &["\0"])).decoder(TlvDecoder);
    })
}

fn send_response(ctx: &mut Context, kind: &str, arguments: &[&str]) {
    let mut response = ByteBuf::new();
    response.write_string(kind);
    for argument in arguments {
        response.write_byte(java::len(argument)).write_string(argument);
    }
    response.write_byte(0);
    ctx.write(response);
}

fn read_argument(buf: &mut ByteBuf) -> Result<String> {
    let length = buf.read_unsigned_byte()?;
    buf.read_string(length)
}

struct TlvDecoder;

impl ProtocolDecoder for TlvDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;

        let kind = buf.read_string(2)?;

        match kind.as_str() {
            "0A" | "0C" => send_response(ctx, &kind, &[]),
            "0B" => send_response(ctx, &kind, &["1482202689", "10", "20", "15"]),
            "0E" | "0F" => send_response(ctx, &kind, &["30", "Unknown"]),
            _ => {}
        }

        if kind != "0E" {
            return Ok(None);
        }

        let Some(session) = ctx.device_session(&[&read_argument(&mut buf)?])? else { return Ok(None) };
        let mut position = ctx.new_position(&session);

        position.set_valid(true);
        position.set_time(Date::from_seconds(java::parse_long(&read_argument(&mut buf)?)?));

        read_argument(&mut buf)?; // location identifier

        let mut number = || java::parse_double(&read_argument(&mut buf)?);
        position.set_longitude(number()?)?;
        position.set_latitude(number()?)?;
        position.set_speed(units::knots_from_kph(number()?));
        position.set_course(number()?);

        position.set(Position::KEY_SATELLITES, java::parse_int(&read_argument(&mut buf)?)?);

        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("tlv", |pipeline, class, _args| match class {
    "TlvProtocolDecoder" => {
        pipeline.decoder(TlvDecoder);
    }
    other => panic!("{other}"),
});
