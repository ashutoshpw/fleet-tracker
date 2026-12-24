// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2016 - 2018 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("cradlepoint").tcp(|pipeline, _config| {
        pipeline
            .frame(LineBasedFrameDecoder::new(MAX_FRAME_LENGTH))
            .string_decoder()
            .string_encoder()
            .decoder(CradlepointDecoder);
    })
}

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .expression("([^,]+),") // id
        .number("(d{1,6}),") // time (hhmmss)
        .number("(d+)(dd.d+),") // latitude
        .expression("([NS]),")
        .number("(d+)(dd.d+),") // longitude
        .expression("([EW]),")
        .number("(d+.d+)?,") // speed
        .number("(d+.d+)?,") // course
        .expression("([^,]+)?,") // carrier
        .expression("([^,]+)?,") // serdis
        .number("(-?d+)?,") // rsrp
        .number("(-?d+)?,") // rssi
        .number("(-?d+)?,") // rsrq
        .expression("([^,]+)?,") // ecio
        .expression("([^,]+)?") // wan ip
        .compile()
});

struct CradlepointDecoder;

impl ProtocolDecoder for CradlepointDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let sentence = message.into_text()?;
        let mut parser = Parser::new(&PATTERN, &sentence);
        if !parser.matches() {
            return Ok(None);
        }

        let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };
        let mut position = ctx.new_position(&session);

        let time = parser.next_int_or(0)?;
        let date_builder = DateBuilder::from_date(Date::now()).set_time(time / 100 / 100, time / 100 % 100, time % 100);
        position.set_time(date_builder.get_date());

        position.set_valid(true);
        position.set_latitude(parser.next_coordinate()?)?;
        position.set_longitude(parser.next_coordinate()?)?;
        position.set_speed(parser.next_double_or(0.0)?);
        position.set_course(parser.next_double_or(0.0)?);

        position.set("carrid", parser.next());
        position.set("serdis", parser.next());
        position.set("rsrp", parser.next_int()?);
        position.set(Position::KEY_RSSI, parser.next_int()?);
        position.set("rsrq", parser.next_int()?);
        position.set("ecio", parser.next());

        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("cradlepoint", |pipeline, class, _args| match class {
    "CradlepointProtocolDecoder" => {
        pipeline.decoder(CradlepointDecoder);
    }
    other => panic!("{other}"),
});
