// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2015 - 2018 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::http;
use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("pathaway").tcp(|pipeline, _config| {
        pipeline.http(MAX_HTTP_LENGTH).decoder(PathAwayDecoder);
    })
}

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("$PWS,")
        .number("d+,") // version
        .expression("[^,]*,") // name
        .expression("[^,]*,") // icon
        .expression("[^,]*,") // color
        .number("(dd)(dd)(dd),") // date (ddmmyy)
        .number("(dd)(dd)(dd),") // time (hhmmss)
        .number("(-?d+.d+),") // latitude
        .number("(-?d+.d+),") // longitude
        .number("(-?d+.?d*),") // altitude
        .number("(-?d+.?d*),") // speed
        .number("(-?d+.?d*),") // course
        .any()
        .compile()
});

struct PathAwayDecoder;

impl ProtocolDecoder for PathAwayDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let params = message.into_request()?.query();

        let name = http::first(&params, "UserName").context("missing user name")?;
        let Some(session) = ctx.device_session(&[name])? else { return Ok(None) };

        let mut parser = Parser::new(&PATTERN, http::first(&params, "LOC").context("missing location")?);
        if !parser.matches() {
            return Ok(None);
        }

        let mut position = ctx.new_position(&session);

        position.set_time(parser.next_date_time_as(DateTimeFormat::DmyHms)?);

        position.set_valid(true);
        position.set_latitude(parser.next_double_or(0.0)?)?;
        position.set_longitude(parser.next_double_or(0.0)?)?;
        position.set_altitude(parser.next_double_or(0.0)?);
        position.set_speed(parser.next_double_or(0.0)?);
        position.set_course(parser.next_double_or(0.0)?);

        if ctx.has_channel() {
            // Without a length, the end of the connection ends the response.
            ctx.write(HttpResponse { status: 200, headers: Vec::new(), body: ByteBuf::new() });
            ctx.close();
        }

        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("pathaway", |pipeline, class, _args| match class {
    "PathAwayProtocolDecoder" => {
        pipeline.decoder(PathAwayDecoder);
    }
    other => panic!("{other}"),
});
