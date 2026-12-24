// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2021 - 2022 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("hoopo").tcp(|pipeline, _config| {
        pipeline.frame(JsonFrameDecoder).string_encoder().string_decoder().decoder(HoopoDecoder);
    })
}

struct HoopoDecoder;

impl ProtocolDecoder for HoopoDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let root = json::parse(&message.into_text()?)?;

        let Some(session) = ctx.device_session(&[root.string("deviceId")?])? else { return Ok(None) };

        if !root.has("eventData") {
            return Ok(None);
        }
        let event = root.child("eventData")?;

        let mut position = ctx.new_position(&session);

        position.set_time(Date::parse_iso(root.string("eventTime")?)?);

        position.set_valid(true);
        position.set_latitude(event.f64("latitude")?)?;
        position.set_longitude(event.f64("longitude")?)?;

        position.set(Position::KEY_EVENT, event.string("eventType")?);
        position.set(Position::KEY_BATTERY_LEVEL, event.i32("batteryLevel")?);

        if root.has("movement") {
            position.set_speed(root.child("movement")?.i32("Speed")? as f64);
        }

        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("hoopo", |pipeline, class, _args| match class {
    "JsonFrameDecoder" => {
        pipeline.frame(JsonFrameDecoder);
    }
    "HoopoProtocolDecoder" => {
        pipeline.decoder(HoopoDecoder);
    }
    other => panic!("{other}"),
});
