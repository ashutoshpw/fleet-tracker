// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2016 Nyash (nyashh@gmail.com),
// 2016 - 2022 Anton Tananaev (anton@traccar.org), Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("jpkorjar").tcp(|pipeline, _config| {
        pipeline.frame(JpKorjarFrameDecoder).string_decoder().decoder(JpKorjarDecoder);
    })
}

struct JpKorjarFrameDecoder;

impl FrameDecoder for JpKorjarFrameDecoder {
    fn decode(&mut self, _ctx: &mut Context, buf: &mut ByteBuf) -> Result<Option<ByteBuf>> {
        if buf.readable_bytes() < 80 {
            return Ok(None);
        }

        let space_index = buf.index_of(buf.reader_index(), buf.writer_index(), b' ');
        if space_index == -1 {
            return Ok(None);
        }

        let end_index = buf.index_of(space_index, buf.writer_index(), b',');
        if end_index == -1 {
            return Ok(None);
        }

        // As in Traccar, this is an index and not a length, so it is only right for the first frame in the buffer.
        buf.read_slice(end_index + 1).map(Some)
    }
}

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("KORJAR.PL,")
        .number("(d+),") // imei
        .number("(dd)(dd)(dd)") // date (yymmdd)
        .number("(dd)(dd)(dd),") // time (hhmmss)
        .number("(d+.d+)([NS]),") // latitude
        .number("(d+.d+)([EW]),") // longitude
        .number("(d+.d+),") // speed
        .number("(d+),") // course
        .number("[FL]:(d+.d+)V,") // battery
        .number("([01]) ") // valid
        .number("(d+) ") // mcc
        .number("(d+) ") // mnc
        .number("(x+) ") // lac
        .number("(x+),") // cid
        .compile()
});

struct JpKorjarDecoder;

impl ProtocolDecoder for JpKorjarDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let sentence = message.into_text()?;
        let mut parser = Parser::new(&PATTERN, &sentence);
        if !parser.matches() {
            return Ok(None);
        }

        let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };
        let mut position = ctx.new_position(&session);

        position.set_time(parser.next_date_time()?);

        position.set_latitude(parser.next_coordinate_as(CoordinateFormat::DegHem)?)?;
        position.set_longitude(parser.next_coordinate_as(CoordinateFormat::DegHem)?)?;
        position.set_speed(parser.next_double_or(0.0)?);
        position.set_course(parser.next_double_or(0.0)?);

        position.set(Position::KEY_BATTERY, parser.next_double_or(0.0)?);

        position.set_valid(parser.next_int_or(0)? == 1);

        position.set_network(Network::from(CellTower::new(
            parser.next_int_or(0)?,
            parser.next_int_or(0)?,
            parser.next_hex_int_or(0)?,
            parser.next_hex_int_or(0)? as i64,
        )));

        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("jpkorjar", |pipeline, class, _args| match class {
    "JpKorjarFrameDecoder" => {
        pipeline.frame(JpKorjarFrameDecoder);
    }
    "JpKorjarProtocolDecoder" => {
        pipeline.decoder(JpKorjarDecoder);
    }
    other => panic!("{other}"),
});
