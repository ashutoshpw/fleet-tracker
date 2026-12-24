// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2023 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("ramac").tcp(|pipeline, _config| {
        pipeline.http(MAX_HTTP_LENGTH).decoder(RamacDecoder);
    })
}

/// Java uses the server's own time zone, which is UTC here.
static DATE_FORMAT: LazyLock<DateFormat> =
    LazyLock::new(|| DateFormat::new("yyyy-MM-dd HH:mm:ss").with_zone(TimeZone::UTC));

struct RamacDecoder;

impl ProtocolDecoder for RamacDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let request = message.into_request()?;
        let json = json::parse(&request.body_text())?;

        let Some(session) = ctx.device_session(&[json.string("DeviceId")?])? else {
            ctx.send_response(400);
            return Ok(None);
        };
        let mut position = ctx.new_position(&session);

        position.set(Position::KEY_TYPE, json.i32("PacketType")?);
        position.set(Position::KEY_INDEX, json.i32("SeqNumber")?);
        position.set_device_time(DATE_FORMAT.parse(json.string("UpdateDate")?)?);

        let alert = json.i32("Alert")?;
        if alert > 0 {
            position.set("alert", alert);
            position.set("alertMessage", json.string("AlertMessage")?);
        }

        if json.has("GpsEvent") {
            position.set("gpsEvent", json.i32("GpsEvent")?);
            if json.has("GpsEventText") {
                position.set("gpsEventText", json.string("GpsEventText")?);
            }
        }

        if json.has("Event") {
            position.set(Position::KEY_EVENT, json.i32("Event")?);
        }
        if json.has("BatteryPercentage") {
            position.set(Position::KEY_BATTERY_LEVEL, json.i32("BatteryPercentage")?);
        }
        if json.has("Battery") {
            position.set(Position::KEY_BATTERY, json.f64("Battery")?);
        }

        position.set("deviceType", json.string("DeviceTypeText")?);

        if json.has("Latitude") && json.has("Longitude") {
            position.set_valid(true);
            if json.has("LocationDateTime") {
                position.set_fix_time(DATE_FORMAT.parse(json.string("LocationDateTime")?)?);
            } else {
                position.set_fix_time(position.device_time);
            }
            position.set_latitude(json.f64("Latitude")?)?;
            position.set_longitude(json.f64("Longitude")?)?;
        } else {
            let time = position.device_time;
            ctx.last_location(&mut position, time);
        }

        ctx.send_response_body(200, "{\"CaseID\":1,\"EventID\":1}");
        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("ramac", |pipeline, class, _args| match class {
    "RamacProtocolDecoder" => {
        pipeline.decoder(RamacDecoder);
    }
    other => panic!("{other}"),
});
