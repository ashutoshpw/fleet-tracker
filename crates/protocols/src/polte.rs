// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2020 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("polte").tcp(|pipeline, _config| {
        pipeline.http(MAX_HTTP_LENGTH).decoder(PolteDecoder);
    })
}

struct PolteDecoder;

impl ProtocolDecoder for PolteDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let root = json::parse(&message.into_request()?.body_text())?;

        let Some(session) = ctx.device_session(&[root.string("ueToken")?])? else {
            ctx.send_response(400);
            return Ok(None);
        };

        if !root.has("location") {
            ctx.send_response(200);
            return Ok(None);
        }

        // Traccar sends no response to a message with a location.
        let mut position = ctx.new_position(&session);

        let location = root.child("location")?;

        position.set_valid(true);
        position.set_time(Date::from_seconds(location.i32("detected_at")? as i64));
        position.set_latitude(location.f64("latitude")?)?;
        position.set_longitude(location.f64("longitude")?)?;
        position.set_altitude(location.f64("altitude")?);

        if root.has("report") {
            let report = root.child("report")?;
            position.set(Position::KEY_EVENT, report.i32("event")?);
            if report.has("battery") {
                let battery = report.child("battery")?;
                position.set(Position::KEY_BATTERY_LEVEL, battery.i32("level")?);
                position.set(Position::KEY_BATTERY, battery.f64("voltage")?);
            }
        }

        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("polte", |pipeline, class, _args| match class {
    "PolteProtocolDecoder" => {
        pipeline.decoder(PolteDecoder);
    }
    other => panic!("{other}"),
});
