// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2025 Stephen Horvath (me@stevetech.au),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("ttnhttp").tcp(|pipeline, _config| {
        pipeline.http(MAX_HTTP_LENGTH).decoder(TtnHttpDecoder);
    })
}

struct TtnHttpDecoder;

/// Java `getJsonObject(key)`: `None` when the key is absent, an error for any other kind of value.
fn optional_object<'a>(json: &'a Json, key: &str) -> Result<Option<&'a Json>> {
    match json.get(key) {
        Some(value) if !value.is_object() => bail!("field {key} is not an object"),
        value => Ok(value),
    }
}

impl ProtocolDecoder for TtnHttpDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let request = message.into_request()?;
        if !request.header("content-type").is_some_and(|value| value.starts_with("application/json")) {
            ctx.send_response(400);
            return Ok(None);
        }

        let root = json::parse(&request.body_text())?;

        let Some(session) = ctx.device_session(&[root.child("end_device_ids")?.string("device_id")?])? else {
            ctx.send_response(404);
            return Ok(None);
        };
        let mut position = ctx.new_position(&session);

        let mut network = Network::new();

        let Some(message) = optional_object(&root, "uplink_message")? else {
            ctx.send_response(400);
            return Ok(None);
        };

        let Some(payload) = optional_object(message, "decoded_payload")? else {
            ctx.send_response(200);
            return Ok(None);
        };

        let metadata =
            message.child("rx_metadata")?.items().first().filter(|item| item.is_object()).context("no metadata")?;
        let time = if metadata.has("time") { metadata.string("time")? } else { message.string("received_at")? };
        position.set_time(Date::parse_iso(time)?);

        let mut has_location = false;

        for (key, value) in payload.as_object().into_iter().flatten() {
            match key.as_str() {
                key if key.starts_with("gps_") => {
                    position.set_latitude(value.f64("latitude")?)?;
                    position.set_longitude(value.f64("longitude")?)?;
                    position.set_altitude(value.f64("altitude")?);
                    has_location = true;
                }
                "latitude" => {
                    position.set_latitude(payload.f64(key)?)?;
                    has_location = true;
                }
                "longitude" => {
                    position.set_longitude(payload.f64(key)?)?;
                    has_location = true;
                }
                "altitude" => position.set_altitude(payload.f64(key)?),
                "accuracy" => position.set_accuracy(payload.f64(key)?),
                "sats" => position.set(Position::KEY_SATELLITES, payload.i32(key)?),
                "speed" => position.set_speed(ctx.convert_speed(payload.f64(key)?, "kn")),
                "heading" => position.set_course(payload.f64(key)?),
                "time" => position.set_time(Date::parse_iso(payload.string(key)?)?),
                "wifi" => {
                    let networks = value.as_object().context("wifi is not an object")?;
                    for (mac_address, item) in networks {
                        let mut point = WifiAccessPoint::new(mac_address, item.i32("rssi")?);
                        if item.has("channel") {
                            point.channel = Some(item.i32("channel")?);
                        }
                        network.add_wifi_access_point(point);
                    }
                }
                _ => match value {
                    Json::String(text) => position.set(key, text),
                    Json::Number(number) => position.set(key, number.as_f64()),
                    Json::Bool(flag) => position.set(key, *flag),
                    _ => {}
                },
            }
        }

        if has_location {
            position.set_valid(true);
        } else {
            ctx.last_location(&mut position, None);
        }

        if network.wifi_access_points.is_some() {
            position.set_network(network);
        }

        ctx.send_response(200);
        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("ttnhttp", |pipeline, class, _args| match class {
    "TtnHttpProtocolDecoder" => {
        pipeline.decoder(TtnHttpDecoder);
    }
    other => panic!("{other}"),
});
