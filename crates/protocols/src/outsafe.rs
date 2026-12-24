// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2019 - 2020 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

use crate::snapper::read_json_object;

pub fn protocol() -> Protocol {
    Protocol::new("outsafe").tcp(|pipeline, _config| {
        pipeline.http(MAX_HTTP_LENGTH).decoder(OutsafeDecoder);
    })
}

struct OutsafeDecoder;

impl ProtocolDecoder for OutsafeDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let request = message.into_request()?;
        let json = read_json_object(&request.body_text())?;

        let Some(session) = ctx.device_session(&[json.string("device")?])? else {
            ctx.send_response(400);
            return Ok(None);
        };

        let mut position = ctx.new_position(&session);

        position.set_time(Date::now());
        position.set_valid(true);
        position.set_latitude(json.f64("latitude")?)?;
        position.set_longitude(json.f64("longitude")?)?;
        position.set_altitude(json.f64("altitude")?);
        position.set_course(json.i32("heading")? as f64);

        position.set(Position::KEY_RSSI, json.i32("rssi")?);
        position.set("origin", json.string("origin")?);

        for (key, value) in json.child("data")?.as_object().context("data is not an object")? {
            match value {
                Json::Number(number) => position.set(key, number.as_f64()),
                Json::String(text) => position.set(key, text),
                Json::Bool(flag) => position.set(key, *flag),
                _ => {}
            }
        }

        ctx.send_response(200);
        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("outsafe", |pipeline, class, _args| match class {
    "OutsafeProtocolDecoder" => {
        pipeline.decoder(OutsafeDecoder);
    }
    other => panic!("{other}"),
});
