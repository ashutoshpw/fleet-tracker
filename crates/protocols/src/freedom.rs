// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2015 - 2018 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("freedom").tcp(|pipeline, _config| {
        pipeline
            .frame(LineBasedFrameDecoder::new(MAX_FRAME_LENGTH))
            .string_decoder()
            .string_encoder()
            .decoder(FreedomDecoder);
    })
}

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("IMEI,")
        .number("(d+),") // imei
        .number("(dddd)/(dd)/(dd), ") // date (yyyy/dd/mm)
        .number("(dd):(dd):(dd), ") // time (hh:mm:ss)
        .expression("([NS]), ")
        .number("Lat:(dd)(d+.d+), ") // latitude
        .expression("([EW]), ")
        .number("Lon:(ddd)(d+.d+), ") // longitude
        .text("Spd:")
        .number("(d+.d+)") // speed
        .any()
        .compile()
});

struct FreedomDecoder;

impl ProtocolDecoder for FreedomDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let sentence = message.into_text()?;
        let mut parser = Parser::new(&PATTERN, &sentence);
        if !parser.matches() {
            return Ok(None);
        }

        let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };
        let mut position = ctx.new_position(&session);

        position.set_valid(true);
        position.set_time(parser.next_date_time()?);
        position.set_latitude(parser.next_coordinate_as(CoordinateFormat::HemDegMin)?)?;
        position.set_longitude(parser.next_coordinate_as(CoordinateFormat::HemDegMin)?)?;
        position.set_speed(parser.next_double_or(0.0)?);

        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("freedom", |pipeline, class, _args| match class {
    "FreedomProtocolDecoder" => {
        pipeline.decoder(FreedomDecoder);
    }
    other => panic!("{other}"),
});
