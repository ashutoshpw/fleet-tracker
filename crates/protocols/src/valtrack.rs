// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2024 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("valtrack").tcp(|pipeline, _config| {
        pipeline.http(MAX_HTTP_LENGTH).decoder(ValtrackDecoder);
    })
}

struct ValtrackDecoder;

impl ProtocolDecoder for ValtrackDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let request = message.into_request()?;
        let root = json::parse(&request.body_text())?;
        let messages = root.child("resource")?.as_array().context("resource is not a list")?;

        let mut positions = Vec::new();
        for message in messages {
            let Some(session) = ctx.device_session(&[message.string("devid")?])? else { continue };
            let mut position = ctx.new_position(&session);

            position.set_valid(true);
            position.set_time(Date::now());
            position.set_latitude(java::parse_double(message.string("lat")?)?)?;
            position.set_longitude(java::parse_double(message.string("lon")?)?)?;
            let speed = message.string("speed")?;
            if !speed.is_empty() {
                position.set_speed(java::parse_double(speed)?);
            }

            position.set(Position::KEY_BATTERY, java::parse_double(message.string("vbat")?)?);

            positions.push(position);
        }

        ctx.send_response(200);
        Ok(Some(positions))
    }
}

fleet_core::protocol_test!("valtrack", |pipeline, class, _args| match class {
    "ValtrackProtocolDecoder" => {
        pipeline.decoder(ValtrackDecoder);
    }
    other => panic!("{other}"),
});
