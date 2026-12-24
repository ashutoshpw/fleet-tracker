// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2018 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("opengts").tcp(|pipeline, _config| {
        pipeline.http(MAX_HTTP_LENGTH).decoder(OpenGtsDecoder);
    })
}

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("$GPRMC,")
        .number("(dd)(dd)(dd)(?:.d+)?,") // time (hhmmss)
        .expression("([AV]),") // validity
        .number("(d+)(dd.d+),") // latitude
        .expression("([NS]),")
        .number("(d+)(dd.d+),") // longitude
        .expression("([EW]),")
        .number("(d+.d+),") // speed
        .number("(d+.d+)?,") // course
        .number("(dd)(dd)(dd),") // date (ddmmyy)
        .any()
        .compile()
});

struct OpenGtsDecoder;

impl ProtocolDecoder for OpenGtsDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let request = message.into_request()?;

        let mut position = Position::new(ctx.protocol());

        for (key, values) in request.query() {
            let value = values.first().context("parameter without a value")?;
            match key.as_str() {
                "id" => {
                    let Some(session) = ctx.device_session(&[value])? else {
                        ctx.send_response(400);
                        return Ok(None);
                    };
                    position.set_device_id(session.device_id);
                }
                "gprmc" => {
                    let mut parser = Parser::new(&PATTERN, value);
                    if !parser.matches() {
                        ctx.send_response(400);
                        return Ok(None);
                    }
                    decode_sentence(&mut position, &mut parser)?;
                }
                "alt" => position.set_altitude(java::parse_double(value)?),
                "batt" => position.set(Position::KEY_BATTERY_LEVEL, java::parse_double(value)?),
                _ => {}
            }
        }

        if position.device_id != 0 {
            ctx.send_response(200);
            Ok(Some(vec![position]))
        } else {
            ctx.send_response(400);
            Ok(None)
        }
    }
}

fn decode_sentence(position: &mut Position, parser: &mut Parser<'_>) -> Result<()> {
    let builder = DateBuilder::new().set_time(parser.next_int_or(0)?, parser.next_int_or(0)?, parser.next_int_or(0)?);

    position.set_valid(parser.next_str()? == "A");
    position.set_latitude(parser.next_coordinate()?)?;
    position.set_longitude(parser.next_coordinate()?)?;
    position.set_speed(parser.next_double_or(0.0)?);
    position.set_course(parser.next_double_or(0.0)?);

    let builder = builder.set_date_reverse(parser.next_int_or(0)?, parser.next_int_or(0)?, parser.next_int_or(0)?);
    position.set_time(builder.get_date());
    Ok(())
}

fleet_core::protocol_test!("opengts", |pipeline, class, _args| match class {
    "OpenGtsProtocolDecoder" => {
        pipeline.decoder(OpenGtsDecoder);
    }
    other => panic!("{other}"),
});
