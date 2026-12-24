// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2017 - 2018 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("t57").tcp(|pipeline, _config| {
        pipeline.frame(T57FrameDecoder).string_encoder().string_decoder().decoder(T57Decoder);
    })
}

struct T57FrameDecoder;

impl FrameDecoder for T57FrameDecoder {
    fn decode(&mut self, _ctx: &mut Context, buf: &mut ByteBuf) -> Result<Option<ByteBuf>> {
        if buf.readable_bytes() < 10 {
            return Ok(None);
        }

        let start = buf.reader_index();
        let mut count = if buf.get_string(start + 5, 2)? == "F3" { 12 } else { 14 };

        let mut index = start;
        while index >= 0 && count > 0 {
            index = buf.index_of(index + 1, buf.writer_index(), b'#');
            if index > 0 {
                count -= 1;
            }
        }

        if index > 0 { buf.read_slice(index + 1 - start).map(Some) } else { Ok(None) }
    }
}

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("*T57#")
        .number("Fd#") // type
        .number("([^#]+)#") // device id
        .number("(dd)(dd)(dd)#") // date (ddmmyy)
        .number("(dd)(dd)(dd)#") // time (hhmmss)
        .number("(dd)(dd.d+)#") // latitude
        .expression("([NS])#")
        .number("(ddd)(dd.d+)#") // longitude
        .expression("([EW])#")
        .expression("[^#]+#")
        .number("(d+.d+)#") // speed
        .number("(d+.d+)#") // altitude
        .expression("([AV])") // valid
        .number("d#") // fix type
        .number("(d+.d+)#") // battery
        .compile()
});

struct T57Decoder;

impl ProtocolDecoder for T57Decoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let sentence = message.into_text()?;
        let mut parser = Parser::new(&PATTERN, &sentence);
        if !parser.matches() {
            return Ok(None);
        }

        let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };
        let mut position = ctx.new_position(&session);

        position.set_time(parser.next_date_time_as(DateTimeFormat::DmyHms)?);

        position.set_latitude(parser.next_coordinate()?)?;
        position.set_longitude(parser.next_coordinate()?)?;
        position.set_speed(parser.next_double_or(0.0)?);
        position.set_altitude(parser.next_double_or(0.0)?);

        position.set_valid(parser.next_str()? == "A");

        position.set(Position::KEY_BATTERY, parser.next_double()?);

        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("t57", |pipeline, class, _args| match class {
    "T57FrameDecoder" => {
        pipeline.frame(T57FrameDecoder);
    }
    "T57ProtocolDecoder" => {
        pipeline.decoder(T57Decoder);
    }
    other => panic!("{other}"),
});
