// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2017 Jan-Piet Mens (jpmens@gmail.com),
// Copyright 2017 - 2024 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("owntracks").tcp(|pipeline, _config| {
        pipeline.http(MAX_HTTP_LENGTH).decoder(OwnTracksDecoder);
    })
}

struct OwnTracksDecoder;

fn decode_alarm(position: &mut Position, event: &str, report_type: i32) {
    match event {
        "9" => position.add_alarm(Position::ALARM_LOW_BATTERY),
        "1" => position.add_alarm(Position::ALARM_POWER_ON),
        "i" => position.set(Position::KEY_IGNITION, true),
        "I" => position.set(Position::KEY_IGNITION, false),
        "E" => position.add_alarm(Position::ALARM_POWER_RESTORED),
        "e" => position.add_alarm(Position::ALARM_POWER_CUT),
        "!" => position.add_alarm(Position::ALARM_TOW),
        "s" => position.add_alarm(Position::ALARM_OVERSPEED),
        "h" => match report_type {
            0 | 3 => position.add_alarm(Position::ALARM_BRAKING),
            1 | 4 => position.add_alarm(Position::ALARM_ACCELERATION),
            2 | 5 => position.add_alarm(Position::ALARM_CORNERING),
            _ => {}
        },
        _ => {}
    }
}

/// Number at the end of a key such as `adda-02`. Traccar counts up to `anum` and looks for each key;
/// going through the keys gives the same result without a loop of a length the device chooses.
fn input_index(key: &str, prefix: &str) -> Option<i32> {
    let suffix = key.strip_prefix(prefix)?;
    let index = suffix.parse().ok()?;
    (index >= 0 && format!("{index:02}") == suffix).then_some(index)
}

impl ProtocolDecoder for OwnTracksDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let request = message.into_request()?;
        // Traccar reads the body as ASCII, which Netty decodes as ISO 8859-1.
        let root = json::parse(&text::decode_latin1(request.body.as_slice()))?;

        if root.string("_type")? != "location" {
            ctx.send_response(200);
            return Ok(None);
        }

        let unique_id = if root.has("topic") {
            Some(root.string("topic")?)
        } else if root.has("tid") {
            Some(root.string("tid")?)
        } else {
            None
        };
        let unique_id = unique_id.map(|id| id.replace('/', "-"));

        let session = match &unique_id {
            Some(id) => ctx.device_session(&[id])?,
            None => ctx.existing_session()?,
        };
        let Some(session) = session else {
            ctx.send_response(400);
            return Ok(None);
        };

        let mut position = ctx.new_position(&session);

        position.set_time(Date::from_seconds(root.i64("tst")?));
        if root.has("sent") {
            position.set_device_time(Date::from_seconds(root.i64("sent")?));
        }

        position.set_valid(true);

        position.set_latitude(root.f64("lat")?)?;
        position.set_longitude(root.f64("lon")?)?;

        if root.has("vel") {
            position.set_speed(units::knots_from_kph(root.i32("vel")? as f64));
        }
        if root.has("alt") {
            position.set_altitude(root.i32("alt")? as f64);
        }
        if root.has("cog") {
            position.set_course(root.i32("cog")? as f64);
        }
        if root.has("acc") {
            position.set_accuracy(root.i32("acc")? as f64);
        }
        if root.has("t") {
            let event = root.string("t")?;
            decode_alarm(&mut position, event, root.i32("rty").unwrap_or(-1));
            position.set(Position::KEY_EVENT, event);
        }
        if root.has("batt") {
            position.set(Position::KEY_BATTERY_LEVEL, root.i32("batt")?);
        }
        if root.has("uext") {
            position.set(Position::KEY_POWER, root.f64("uext")?);
        }
        if root.has("ubatt") {
            position.set(Position::KEY_BATTERY, root.f64("ubatt")?);
        }
        if root.has("vin") {
            position.set(Position::KEY_VIN, root.string("vin")?);
        }
        if root.has("name") {
            position.set(Position::KEY_VIN, root.string("name")?);
        }
        if root.has("rpm") {
            position.set(Position::KEY_RPM, root.i32("rpm")?);
        }
        if root.has("ign") {
            position.set(Position::KEY_IGNITION, root.boolean("ign")?);
        }
        if root.has("motion") {
            position.set(Position::KEY_MOTION, root.boolean("motion")?);
        }
        if root.has("odometer") {
            position.set(Position::KEY_ODOMETER, root.f64("odometer")? * 1000.0);
        }
        if root.has("hmc") {
            position.set(Position::KEY_HOURS, root.f64("hmc")? / 3600.0);
        }

        if root.has("anum") {
            let count = root.i32("anum")?;
            for (key, _) in root.as_object().into_iter().flatten() {
                if let Some(index) = input_index(key, "adda-").filter(|&index| index < count) {
                    position.set(format!("{}{}", Position::PREFIX_ADC, index + 1), root.string(key)?);
                }
                if let Some(index) = input_index(key, "temp_c-").filter(|&index| index < count) {
                    position.set(format!("{}{}", Position::PREFIX_TEMP, index + 1), root.f64(key)?);
                }
            }
        }

        ctx.send_response(200);
        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("owntracks", |pipeline, class, _args| match class {
    "OwnTracksProtocolDecoder" => {
        pipeline.decoder(OwnTracksDecoder);
    }
    other => panic!("{other}"),
});
