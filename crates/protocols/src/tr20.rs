// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2012 - 2022 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("tr20")
        .tcp(|pipeline, _config| {
            pipeline
                .frame(LineBasedFrameDecoder::new(MAX_FRAME_LENGTH))
                .string_encoder()
                .string_decoder()
                .decoder(Tr20Decoder);
        })
        .udp(|pipeline, _config| {
            pipeline.string_encoder().string_decoder().decoder(Tr20Decoder);
        })
}

static PATTERN_PING: LazyLock<Pattern> =
    LazyLock::new(|| PatternBuilder::new().text("%%").expression("[^,]+,").number("(d+)").compile());

static PATTERN_DATA: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("%%")
        .expression("([^,]+),") // id
        .expression("([AL]),") // validity
        .number("(dd)(dd)(dd)") // date (yymmdd)
        .number("(dd)(dd)(dd),") // time (hhmmss)
        .expression("([NS])")
        .number("(dd)(dd.d+)") // latitude
        .expression("([EW])")
        .number("(ddd)(dd.d+),") // longitude
        .number("(d+),") // speed
        .number("(d+),") // course
        .number("(?:NA|[BFC]?(-?d+)[^,]*),") // temperature
        .number("(x{8}),") // status
        .number("(d+)") // event
        .any()
        .compile()
});

struct Tr20Decoder;

impl ProtocolDecoder for Tr20Decoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let sentence = message.into_text()?;

        let mut parser = Parser::new(&PATTERN_PING, &sentence);
        if parser.matches() {
            ctx.write(format!("&&{}\r\n", parser.next_str()?)); // keep-alive response
            return Ok(None);
        }

        let mut parser = Parser::new(&PATTERN_DATA, &sentence);
        if !parser.matches() {
            return Ok(None);
        }

        let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };
        let mut position = ctx.new_position(&session);

        position.set_valid(parser.next_str()? == "A");

        position.set_time(parser.next_date_time()?);

        position.set_latitude(parser.next_coordinate_as(CoordinateFormat::HemDegMin)?)?;
        position.set_longitude(parser.next_coordinate_as(CoordinateFormat::HemDegMin)?)?;
        position.set_speed(units::knots_from_kph(parser.next_double_or(0.0)?));
        position.set_course(parser.next_double_or(0.0)?);

        position.set(format!("{}1", Position::PREFIX_TEMP), parser.next_int()?);
        position.set(Position::KEY_STATUS, parser.next_hex_long()?);
        position.set(Position::KEY_EVENT, parser.next_int()?);

        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("tr20", |pipeline, class, _args| match class {
    "Tr20ProtocolDecoder" => {
        pipeline.decoder(Tr20Decoder);
    }
    other => panic!("{other}"),
});
