// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2019 - 2020 Anton Tananaev (anton@traccar.org),
// Copyright 2019 Jesse Hills (jesserockz@gmail.com), Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::http;
use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("leafspy").tcp(|pipeline, _config| {
        pipeline.http(MAX_HTTP_LENGTH).decoder(LeafSpyDecoder);
    })
}

struct LeafSpyDecoder;

impl ProtocolDecoder for LeafSpyDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let request = message.into_request()?;
        let mut params = request.query();
        if params.is_empty() {
            params = http::parse_query(&request.body.to_ascii());
        }

        let mut position = Position::new(ctx.protocol());
        position.set_valid(true);

        let pairs = params.iter().flat_map(|(key, values)| values.iter().map(move |value| (key.as_str(), value)));
        for (key, value) in pairs {
            match key {
                "pass" => {
                    let Some(session) = ctx.device_session(&[value])? else {
                        ctx.send_response(400);
                        return Ok(None);
                    };
                    position.set_device_id(session.device_id);
                }
                "Lat" => position.set_latitude(java::parse_double(value)?)?,
                "Long" => position.set_longitude(java::parse_double(value)?)?,
                "RPM" => {
                    position.set(Position::KEY_RPM, java::parse_int(value)?);
                    position.set_speed(ctx.convert_speed(java::parse_double(value)? / 63.0, "kmh"));
                }
                "Elv" => position.set_altitude(java::parse_double(value)?),
                "SOC" => position.set(Position::KEY_ENERGY_LEVEL, java::parse_double(value)?),
                "user" => position.set(Position::KEY_DRIVER_UNIQUE_ID, value),
                "ChrgMode" => position.set(Position::KEY_CHARGE, java::parse_int(value)? != 0),
                "Odo" => position.set(Position::KEY_OBD_ODOMETER, java::parse_int(value)? * 1000),
                _ => match (java::parse_double(value), value.as_str()) {
                    (Ok(number), _) => position.set(key, number),
                    (_, "true") => position.set(key, true),
                    (_, "false") => position.set(key, false),
                    _ => position.set(key, value),
                },
            }
        }

        if position.fix_time.is_none() {
            position.set_time(Date::now());
        }

        if position.latitude == 0.0 && position.longitude == 0.0 {
            let time = position.device_time;
            ctx.last_location(&mut position, time);
        }

        if position.device_id != 0 {
            ctx.send_response_body(200, "\"status\":\"0\"");
            Ok(Some(vec![position]))
        } else {
            ctx.send_response(400);
            Ok(None)
        }
    }
}

fleet_core::protocol_test!("leafspy", |pipeline, class, _args| match class {
    "LeafSpyProtocolDecoder" => {
        pipeline.decoder(LeafSpyDecoder);
    }
    other => panic!("{other}"),
});
