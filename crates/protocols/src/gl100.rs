// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2012 - 2018 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("gl100")
        .tcp(|pipeline, _config| {
            pipeline
                .frame(CharacterDelimiterFrameDecoder::new(MAX_FRAME_LENGTH, &["\0"]))
                .string_encoder()
                .string_decoder()
                .decoder(Gl100Decoder);
        })
        .udp(|pipeline, _config| {
            pipeline.string_encoder().string_decoder().decoder(Gl100Decoder);
        })
}

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("+RESP:")
        .expression("GT...,")
        .number("(d{15}),") // imei
        .group_begin()
        .number("d+,") // number
        .number("d,") // reserved / geofence id
        .number("d+") // reserved / geofence alert // battery
        .or()
        .number("[^,]*") // calling number
        .group_end_with(",")
        .expression("([01]),") // gps fix
        .number("(d+.d),") // speed
        .number("(d+),") // course
        .number("(-?d+.d),") // altitude
        .number("d*,") // gps accuracy
        .number("(-?d+.d+),") // longitude
        .number("(-?d+.d+),") // latitude
        .number("(dddd)(dd)(dd)") // date (yyyymmdd)
        .number("(dd)(dd)(dd),") // time (hhmmss)
        .any()
        .compile()
});

struct Gl100Decoder;

impl ProtocolDecoder for Gl100Decoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let sentence = message.into_text()?;

        if sentence.contains("AT+GTHBD=") && ctx.has_channel() {
            let (content, _) = sentence.rsplit_once(',').context("incomplete heartbeat")?;
            let content = java::substring_from(content, 9)?;
            ctx.write(format!("+RESP:GTHBD,GPRS ACTIVE,{content}\0")); // heartbeat response
        }

        let mut parser = Parser::new(&PATTERN, &sentence);
        if !parser.matches() {
            return Ok(None);
        }

        let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };
        let mut position = ctx.new_position(&session);

        position.set_valid(parser.next_int_or(0)? == 0);
        position.set_speed(parser.next_double_or(0.0)?);
        position.set_course(parser.next_double_or(0.0)?);
        position.set_altitude(parser.next_double_or(0.0)?);
        position.set_longitude(parser.next_double_or(0.0)?)?;
        position.set_latitude(parser.next_double_or(0.0)?)?;

        position.set_time(parser.next_date_time()?);

        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("gl100", |pipeline, class, _args| match class {
    "Gl100ProtocolDecoder" => {
        pipeline.decoder(Gl100Decoder);
    }
    other => panic!("{other}"),
});
