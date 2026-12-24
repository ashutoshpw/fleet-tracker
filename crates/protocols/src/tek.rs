// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2018 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("tek").tcp(|pipeline, _config| {
        pipeline.frame(TekFrameDecoder).decoder(TekDecoder);
    })
}

struct TekFrameDecoder;

impl FrameDecoder for TekFrameDecoder {
    fn decode(&mut self, _ctx: &mut Context, buf: &mut ByteBuf) -> Result<Option<ByteBuf>> {
        if buf.readable_bytes() < 17 {
            return Ok(None);
        }

        // Traccar reads the length from the start of the buffer, not from the reader index, so a message
        // that arrives together with an earlier one gets the earlier one's length.
        let length = 17 + buf.get_unsigned_byte(16)? + (bits::from(buf.get_unsigned_byte(15)?, 6) << 6);
        if buf.readable_bytes() < length {
            return Ok(None);
        }
        let frame = buf.read_slice(length)?;
        Ok(Some(frame))
    }
}

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .number(",d+,")
        .number("(dd)(dd)(dd).d,") // time (hhmmss)
        .number("(dd)(dd.d+)") // latitude
        .expression("([NS]),")
        .number("(ddd)(dd.d+)") // longitude
        .expression("([EW]),")
        .number("(d+.d+),") // hdop
        .number("(d+.d+),") // altitude
        .number("(d+),") // fix mode
        .number("(d+.d+),") // course
        .number("d+.d+,") // speed km
        .number("(d+.d+),") // speed kn
        .number("(dd)(dd)(dd),") // date (ddmmyy)
        .number("(d+),") // satellites
        .any()
        .compile()
});

fn decode_levels(mut position: Position, buf: &mut ByteBuf) -> Decoded {
    let count = buf.read_unsigned_short()?;
    buf.read_unsigned_byte()?; // hours / tickets
    buf.read_unsigned_byte()?; // error code
    buf.read_unsigned_byte()?; // reserved
    buf.read_unsigned_byte()?; // logger speed
    buf.read_unsigned_byte()?; // login time
    buf.read_unsigned_byte()?; // minutes

    for i in 1..=count {
        position.set(format!("rssi{i}"), buf.read_unsigned_byte()?);
        position.set(format!("temp{i}"), buf.read_unsigned_byte()? - 30);
        let data = buf.read_unsigned_short()?;
        position.set(format!("src{i}"), bits::from(data, 10));
        position.set(format!("ullage{i}"), bits::to(data, 10));
    }

    Ok(Some(vec![position]))
}

fn decode_location(mut position: Position, sentence: &str) -> Decoded {
    let mut parser = Parser::new(&PATTERN, sentence);
    if !parser.matches() {
        return Ok(None);
    }

    let date_builder =
        DateBuilder::new().set_time(parser.next_int_or(0)?, parser.next_int_or(0)?, parser.next_int_or(0)?);

    position.set_latitude(parser.next_coordinate()?)?;
    position.set_longitude(parser.next_coordinate()?)?;

    position.set(Position::KEY_HDOP, parser.next_double()?);

    position.set_altitude(parser.next_double_or(0.0)?);
    position.set_valid(parser.next_int_or(0)? > 0);
    position.set_course(parser.next_double_or(0.0)?);
    position.set_speed(parser.next_double_or(0.0)?);

    let date_builder =
        date_builder.set_date_reverse(parser.next_int_or(0)?, parser.next_int_or(0)?, parser.next_int_or(0)?);
    position.set_time(date_builder.get_date());

    Ok(Some(vec![position]))
}

struct TekDecoder;

impl ProtocolDecoder for TekDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;

        buf.read_unsigned_byte()?; // product type
        buf.read_unsigned_byte()?; // hardware version
        buf.read_unsigned_byte()?; // firmware version
        buf.read_unsigned_byte()?; // contact reason
        buf.read_unsigned_byte()?; // alarm / status
        buf.read_unsigned_byte()?; // rssi
        buf.read_unsigned_byte()?; // battery / status

        let imei = buf.read_hex(8)?;
        let Some(session) = ctx.device_session(&[java::substring_from(&imei, 1)?])? else { return Ok(None) };

        let kind = bits::to(buf.read_unsigned_byte()?, 6);
        buf.read_unsigned_byte()?; // length

        match kind {
            4 | 8 => decode_levels(ctx.new_position(&session), &mut buf),
            17 => decode_location(ctx.new_position(&session), &buf.to_ascii()),
            _ => Ok(None),
        }
    }
}

fleet_core::protocol_test!("tek", |pipeline, class, _args| match class {
    "TekFrameDecoder" => {
        pipeline.frame(TekFrameDecoder);
    }
    "TekProtocolDecoder" => {
        pipeline.decoder(TekDecoder);
    }
    other => panic!("{other}"),
});
