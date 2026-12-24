// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2020 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("dingtek").tcp(|pipeline, _config| {
        pipeline.frame(DingtekFrameDecoder).string_decoder().string_encoder().decoder(DingtekDecoder);
    })
}

/// Messages are hex text. Characters 8 and 9 hold the length in bytes.
struct DingtekFrameDecoder;

impl FrameDecoder for DingtekFrameDecoder {
    fn decode(&mut self, _ctx: &mut Context, buf: &mut ByteBuf) -> Result<Option<ByteBuf>> {
        if buf.readable_bytes() < 10 {
            return Ok(None);
        }
        // Traccar uses an absolute index here.
        let length = java::parse_int_radix(&buf.get_string(8, 2)?, 16)? * 2;
        if buf.readable_bytes() >= length { buf.read_slice(length).map(Some) } else { Ok(None) }
    }
}

struct DingtekDecoder;

impl ProtocolDecoder for DingtekDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let sentence = message.into_text()?;

        let kind = java::parse_int_radix(java::substring(&sentence, 6, 8)?, 16)?;
        if !matches!(kind, 0x01 | 0x02 | 0x04) {
            return Ok(None);
        }

        let mut buf = ByteBuf::from(data::parse_hex(&sentence)?);

        buf.read_unsigned_byte()?; // header
        buf.read_unsigned_byte()?; // forced
        buf.read_unsigned_byte()?; // device type
        buf.read_unsigned_byte()?; // type
        buf.read_unsigned_byte()?; // length

        let imei = buf.hex_dump_range(buf.writer_index() - 9, 8)?;
        let Some(session) = ctx.device_session(&[java::substring_from(&imei, 1)?])? else { return Ok(None) };
        let mut position = ctx.new_position(&session);

        position.set_time(Date::now());

        position.set("height", buf.read_unsigned_short()?);

        position.set_valid(buf.read_unsigned_byte()? > 0);
        position.set_longitude(buf.read_float()? as f64)?;
        position.set_latitude(buf.read_float()? as f64)?;

        position.set(format!("{}1", Position::PREFIX_TEMP), buf.read_unsigned_byte()?);
        position.set(Position::KEY_STATUS, buf.read_unsigned_int()?);
        position.set(Position::KEY_BATTERY, buf.read_unsigned_short()? as f64 / 1000.0);
        position.set(Position::KEY_RSSI, buf.read_float()?);
        position.set(Position::KEY_INDEX, buf.read_unsigned_short()?);

        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("dingtek", |pipeline, class, _args| match class {
    "DingtekFrameDecoder" => {
        pipeline.frame(DingtekFrameDecoder);
    }
    "DingtekProtocolDecoder" => {
        pipeline.decoder(DingtekDecoder);
    }
    other => panic!("{other}"),
});
