// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2023 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("dragino").tcp(|pipeline, _config| {
        pipeline.http(MAX_HTTP_LENGTH).decoder(DraginoDecoder);
    })
}

struct DraginoDecoder;

impl ProtocolDecoder for DraginoDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let request = message.into_request()?;
        let root = json::parse(&request.body_text())?;

        let Some(session) = ctx.device_session(&[root.child("end_device_ids")?.string("device_id")?])? else {
            ctx.send_response(400);
            return Ok(None);
        };

        let message = root.child("uplink_message")?;
        let decoded = message.child("decoded_payload")?;

        let mut position = ctx.new_position(&session);

        position.set_time(Date::parse_iso(message.string("received_at")?)?);

        position.set_valid(true);
        position.set_latitude(decoded.f64("Latitude")?)?;
        position.set_longitude(decoded.f64("Longitude")?)?;

        position.set(Position::KEY_HUMIDITY, decoded.f64("Hum")?);
        position.set(Position::KEY_BATTERY, decoded.f64("BatV")?);
        position.set(format!("{}1", Position::PREFIX_TEMP), decoded.f64("Tem")?);

        if decoded.string("ALARM_status")?.eq_ignore_ascii_case("true") {
            position.add_alarm(Position::ALARM_SOS);
        }

        ctx.send_response(200);
        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("dragino", |pipeline, class, _args| match class {
    "DraginoProtocolDecoder" => {
        pipeline.decoder(DraginoDecoder);
    }
    other => panic!("{other}"),
});
