// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

use hmac::{Hmac, Mac};
use sha2::Sha256;

pub fn protocol() -> Protocol {
    Protocol::new("smartcar").tcp(|pipeline, _config| {
        pipeline.http(MAX_HTTP_LENGTH).decoder(SmartcarDecoder);
    })
}

struct SmartcarDecoder;

impl ProtocolDecoder for SmartcarDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let request = message.into_request()?;
        let root = json::parse(&request.body_text())?;

        match root.string("eventType")? {
            "VERIFY" => {
                let body = answer_challenge(ctx, root.child("data")?.string("challenge")?)?;
                ctx.send_response_body(200, body.into_bytes());
                Ok(None)
            }
            "VEHICLE_STATE" => decode_state(ctx, &root),
            _ => {
                ctx.send_response(200);
                Ok(None)
            }
        }
    }
}

/// Signs the text that Smartcar sends to check that this server holds the management token.
fn answer_challenge(ctx: &Context, challenge: &str) -> Result<String> {
    let token = ctx.config().get_string(&keys::SMARTCAR_MANAGEMENT_TOKEN).context("no Smartcar management token")?;
    let mut mac = Hmac::<Sha256>::new_from_slice(token.as_bytes())?;
    mac.update(challenge.as_bytes());
    let signed = data::print_hex(&mac.finalize().into_bytes());
    Ok(serde_json::json!({ "challenge": signed }).to_string())
}

fn decode_state(ctx: &mut Context, root: &Json) -> Decoded {
    let Some(session) = ctx.device_session(&[root.string("vehicleId")?])? else {
        ctx.send_response(400);
        return Ok(None);
    };

    let mut position = ctx.new_position(&session);
    position.set_time(Date::new(root.child("meta")?.i64("deliveredAt")?));

    let signals = root.child("data")?.child("signals")?.as_array().context("signals are not a list")?;
    for signal in signals {
        decode_signal(&mut position, signal)?;
    }

    if !position.valid {
        let time = position.device_time;
        ctx.last_location(&mut position, time);
    }

    ctx.send_response(200);
    Ok(Some(vec![position]))
}

fn decode_signal(position: &mut Position, signal: &Json) -> Result<()> {
    let body = signal.child("body")?;
    let code = signal.string("code")?;
    let value = body.get("value");
    let number = value.and_then(Json::as_f64);
    let flag = value.and_then(Json::as_bool);
    let has_unit = |unit: &str| body.get("unit").and_then(Json::as_str).is_some_and(|u| u.eq_ignore_ascii_case(unit));

    match code {
        "location-preciselocation" => {
            position.set_valid(true);
            position.set_latitude(body.f64("latitude")?)?;
            position.set_longitude(body.f64("longitude")?)?;
            let meta = signal.child("meta")?;
            position.set_fix_time(Date::new(meta.i64("oemUpdatedAt")?));
            position.set_device_time(Date::new(meta.i64("fetchedAt")?));
        }
        "tractionbattery-stateofcharge" => position.set(Position::KEY_ENERGY_LEVEL, number),
        "charge-ischarging" => position.set(Position::KEY_CHARGE, flag),
        "charge-voltage" => position.set(Position::KEY_POWER, number),
        "odometer" => {
            let meters = if has_unit("miles") { 1609.344 } else { 1000.0 };
            position.set(Position::KEY_ODOMETER, number.map(|value| value * meters));
        }
        "speed" => {
            if let Some(value) = number {
                let miles = has_unit("miles_per_hour");
                position.set_speed(if miles { units::knots_from_mph(value) } else { units::knots_from_kph(value) });
            }
        }
        _ => {
            position.set(code, number);
            position.set(code, flag);
        }
    }
    Ok(())
}

fleet_core::protocol_test!("smartcar", |pipeline, class, _args| match class {
    "SmartcarProtocolDecoder" => {
        pipeline.decoder(SmartcarDecoder);
    }
    other => panic!("{other}"),
});
