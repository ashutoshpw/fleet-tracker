// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2022 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("teratrack").tcp(|pipeline, _config| {
        pipeline.frame(JsonFrameDecoder).string_encoder().string_decoder().decoder(TeraTrackDecoder);
    })
}

static DATE_FORMAT: LazyLock<DateFormat> =
    LazyLock::new(|| DateFormat::new("yyyy-MM-dd HH:mm:ss").with_zone(TimeZone::UTC));

struct TeraTrackDecoder;

impl ProtocolDecoder for TeraTrackDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let json = json::parse(&message.into_text()?)?;
        let int = |key| java::parse_int(json.string(key)?);

        let device_id = json.string("MDeviceID")?;
        let imei = json.string("IMEI")?;
        let Some(session) = ctx.device_session(&[device_id, imei])? else { return Ok(None) };

        let mut position = ctx.new_position(&session);

        position.set_time(DATE_FORMAT.parse(json.string("DateTime")?)?);

        position.set_valid(true);
        position.set_latitude(java::parse_double(json.string("Latitude")?)?)?;
        position.set_longitude(java::parse_double(json.string("Longitude")?)?)?;
        position.set_speed(units::knots_from_kph(int("Speed")? as f64));

        position.set(Position::KEY_ODOMETER, int("Mileage")?);
        position.set(Position::KEY_LOCK, json.string("LockOpen")? == "0");
        position.set(Position::KEY_DRIVER_UNIQUE_ID, json.string("CardNo")?);
        if json.string("LowPower")? == "1" {
            position.add_alarm(Position::ALARM_LOW_POWER);
        }
        position.set(Position::KEY_BATTERY_LEVEL, int("Power")?);
        position.set(Position::KEY_RSSI, int("GSM")?);

        if ctx.has_channel() && json.string("MessageAck")? == "1" {
            ctx.write("{01}");
        }

        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("teratrack", |pipeline, class, _args| match class {
    "TeraTrackProtocolDecoder" => {
        pipeline.decoder(TeraTrackDecoder);
    }
    other => panic!("{other}"),
});
