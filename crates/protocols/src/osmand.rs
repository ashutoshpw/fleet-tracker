// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2013 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::http;
use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("osmand").tcp(|pipeline, _config| {
        pipeline.http(MAX_HTTP_LENGTH).decoder(OsmAndDecoder);
    })
}

static DATE_FORMAT: LazyLock<DateFormat> =
    LazyLock::new(|| DateFormat::new("yyyy-MM-dd HH:mm:ss").with_zone(TimeZone::UTC));

struct OsmAndDecoder;

impl ProtocolDecoder for OsmAndDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let request = message.into_request()?;
        if request.header("content-type").is_some_and(|value| value.starts_with("application/json")) {
            decode_json(ctx, &request)
        } else {
            decode_query(ctx, &request)
        }
    }

    fn sends_queued_commands(&self) -> bool {
        true
    }
}

fn parse_time(value: &str) -> Result<Date> {
    if let Ok(timestamp) = java::parse_long(value) {
        let seconds = timestamp < i32::MAX as i64;
        return Ok(Date::new(if seconds { timestamp.wrapping_mul(1000) } else { timestamp }));
    }
    if value.contains('T') { Date::parse_iso(value) } else { DATE_FORMAT.parse(value) }
}

fn decode_query(ctx: &mut Context, request: &HttpRequest) -> Decoded {
    let mut params = request.query();
    if params.is_empty() {
        params = http::parse_query(&request.body.to_ascii());
    }

    let mut position = Position::new(ctx.protocol());
    position.set_valid(true);

    let mut network = Network::new();
    let mut latitude = None;
    let mut longitude = None;

    for (key, value) in params.iter().flat_map(|(key, values)| values.iter().map(move |value| (key.as_str(), value))) {
        match key {
            "id" | "deviceid" => {
                let Some(session) = ctx.device_session(&[value])? else {
                    ctx.send_response(400);
                    return Ok(None);
                };
                position.set_device_id(session.device_id);
            }
            "notificationToken" => {
                if position.device_id > 0 {
                    ctx.update_notification_token(position.device_id, value)?;
                }
            }
            "valid" => position.set_valid(value.eq_ignore_ascii_case("true") || value == "1"),
            "timestamp" => position.set_time(parse_time(value)?),
            "lat" => latitude = Some(java::parse_double(value)?),
            "lon" => longitude = Some(java::parse_double(value)?),
            "location" => {
                let parts = java::split(value, ",");
                latitude = Some(java::parse_double(java::at(&parts, 0)?)?);
                longitude = Some(java::parse_double(java::at(&parts, 1)?)?);
            }
            "cell" => {
                let parts = java::split(value, ",");
                let number = |index| java::parse_int(java::at(&parts, index)?);
                let mut tower = CellTower::new(number(0)?, number(1)?, number(2)?, number(3)? as i64);
                if parts.len() > 4 {
                    tower.set_signal_strength(number(4)?);
                }
                network.add_cell_tower(tower);
            }
            "wifi" => {
                let parts = java::split(value, ",");
                let mac = java::at(&parts, 0)?.replace('-', ":");
                network.add_wifi_access_point(WifiAccessPoint::new(mac, java::parse_int(java::at(&parts, 1)?)?));
            }
            "speed" => position.set_speed(ctx.convert_speed(java::parse_double(value)?, "kn")),
            "bearing" | "heading" => position.set_course(java::parse_double(value)?),
            "altitude" => position.set_altitude(java::parse_double(value)?),
            "accuracy" => position.set_accuracy(java::parse_double(value)?),
            "hdop" => position.set(Position::KEY_HDOP, java::parse_double(value)?),
            "batt" => position.set(Position::KEY_BATTERY_LEVEL, java::parse_double(value)?),
            "driverUniqueId" => position.set(Position::KEY_DRIVER_UNIQUE_ID, value),
            "charge" => position.set(Position::KEY_CHARGE, value.eq_ignore_ascii_case("true")),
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

    if network.cell_towers.is_some() || network.wifi_access_points.is_some() {
        position.set_network(network);
    }

    if let (Some(latitude), Some(longitude)) = (latitude, longitude) {
        position.set_latitude(latitude)?;
        position.set_longitude(longitude)?;
    } else {
        let time = position.device_time;
        ctx.last_location(&mut position, time);
    }

    if position.device_id == 0 {
        ctx.send_response(400);
        return Ok(None);
    }

    match ctx.read_queued_commands(position.device_id, 1)?.pop() {
        Some(command) => ctx.send_response_body(200, command.text(Command::KEY_DATA).into_bytes()),
        None => ctx.send_response(200),
    }
    Ok(Some(vec![position]))
}

fn decode_json(ctx: &mut Context, request: &HttpRequest) -> Decoded {
    let root = json::parse(&request.body_text())?;

    let Some(session) = ctx.device_session(&[root.string("device_id")?])? else {
        ctx.send_response(404);
        return Ok(None);
    };
    let mut position = ctx.new_position(&session);

    let location = root.child("location")?;
    position.set_time(Date::parse_iso(location.string("timestamp")?)?);

    if location.has("coords") {
        let coordinates = location.child("coords")?;
        position.set_valid(true);
        position.set_latitude(coordinates.f64("latitude")?)?;
        position.set_longitude(coordinates.f64("longitude")?)?;
        let speed = coordinates.f64("speed")?;
        if speed >= 0.0 {
            position.set_speed(units::knots_from_mps(speed));
        }
        let heading = coordinates.f64("heading")?;
        if heading >= 0.0 {
            position.set_course(heading);
        }
        let accuracy = coordinates.f64("accuracy")?;
        if accuracy >= ctx.config().get_f64(&keys::OSMAND_MIN_ACCURACY) {
            position.set_accuracy(accuracy);
        }
        position.set_altitude(coordinates.f64("altitude")?);
    } else {
        ctx.last_location(&mut position, None);
    }

    if location.has("event") {
        position.set(Position::KEY_EVENT, location.string("event")?);
    }
    if location.has("is_moving") {
        position.set(Position::KEY_MOTION, location.boolean("is_moving")?);
    }
    if location.has("odometer") {
        position.set(Position::KEY_ODOMETER, location.i32("odometer")?);
    }
    if location.has("mock") {
        position.set("mock", location.boolean("mock")?);
    }
    if location.has("activity") {
        position.set("activity", location.child("activity")?.string("type")?);
    }
    if location.has("battery") {
        let battery = location.child("battery")?;
        let level = battery.f64("level")?;
        if level >= 0.0 {
            position.set(Position::KEY_BATTERY_LEVEL, (level * 100.0) as i32);
        }
        if battery.boolean("is_charging")? {
            position.set(Position::KEY_CHARGE, true);
        }
    }
    if location.has("alarm") {
        position.set(Position::KEY_ALARM, location.string("alarm")?);
    }
    if location.has("extras") {
        for (key, value) in location.child("extras")?.as_object().into_iter().flatten() {
            if key == "alarm" && location.has("alarm") {
                continue;
            }
            match value {
                Json::Number(number) => match number.as_i64() {
                    Some(whole) => position.set(key, whole),
                    None => position.set(key, number.as_f64()),
                },
                Json::Bool(flag) => position.set(key, *flag),
                Json::String(text) => position.set(key, text),
                _ => {}
            }
        }
    }

    ctx.send_response(200);
    Ok(Some(vec![position]))
}

fleet_core::protocol_test!("osmand", |pipeline, class, _args| match class {
    "OsmAndProtocolDecoder" => {
        pipeline.decoder(OsmAndDecoder);
    }
    other => panic!("{other}"),
});
