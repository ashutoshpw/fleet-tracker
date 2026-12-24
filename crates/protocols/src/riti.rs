// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2014 - 2018 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("riti").tcp(|pipeline, _config| {
        pipeline
            .frame(LengthFieldBasedFrameDecoder::with_adjustment(MAX_FRAME_LENGTH, 105, 2, 3, 0).little_endian())
            .decoder(RitiDecoder);
    })
}

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("$GPRMC,")
        .number("(dd)(dd)(dd).?d*,") // time (hhmmss)
        .expression("([AV]),") // validity
        .number("(dd)(dd.d+),") // latitude
        .expression("([NS]),")
        .number("(ddd)(dd.d+),") // longitude
        .expression("([EW]),")
        .number("(d+.?d*)?,") // speed
        .number("(d+.?d*)?,") // course
        .number("(dd)(dd)(dd)") // date (ddmmyy)
        .any()
        .compile()
});

struct RitiDecoder;

impl ProtocolDecoder for RitiDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;

        buf.skip_bytes(2)?; // header

        let id = buf.read_unsigned_short()?.to_string();
        let Some(session) = ctx.device_session(&[&id])? else { return Ok(None) };
        let mut position = ctx.new_position(&session);

        position.set("mode", buf.read_unsigned_byte()?);
        position.set(Position::KEY_COMMAND, buf.read_unsigned_byte()?);
        position.set(Position::KEY_POWER, buf.read_unsigned_short_le()? as f64 / 1000.0);

        buf.skip_bytes(5)?; // status
        buf.read_unsigned_short_le()?; // idleCount
        buf.read_unsigned_short_le()?; // idleTime in seconds

        position.set(Position::KEY_DISTANCE, buf.read_unsigned_int_le()?);
        position.set(Position::KEY_ODOMETER_TRIP, buf.read_unsigned_int_le()?);

        // Parse GPRMC
        let start = buf.reader_index();
        let end = buf.index_of(start, buf.writer_index(), b'*');
        let sentence = buf.read_string(end - start)?;
        let mut parser = Parser::new(&PATTERN, &sentence);
        if !parser.matches() {
            return Ok(None);
        }

        let date = DateBuilder::new().set_time(parser.next_int_or(0)?, parser.next_int_or(0)?, parser.next_int_or(0)?);

        position.set_valid(parser.next_str()? == "A");
        position.set_latitude(parser.next_coordinate()?)?;
        position.set_longitude(parser.next_coordinate()?)?;
        position.set_speed(parser.next_double_or(0.0)?);
        position.set_course(parser.next_double_or(0.0)?);

        let date = date.set_date_reverse(parser.next_int_or(0)?, parser.next_int_or(0)?, parser.next_int_or(0)?);
        position.set_time(date.get_date());

        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("riti", |pipeline, class, _args| match class {
    "RitiProtocolDecoder" => {
        pipeline.decoder(RitiDecoder);
    }
    other => panic!("{other}"),
});
