// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2019 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("starcom").udp(|pipeline, _config| {
        pipeline.string_encoder().string_decoder().decoder(StarcomDecoder);
    })
}

static DATE_FORMAT: LazyLock<DateFormat> =
    LazyLock::new(|| DateFormat::new("yyyy/MM/dd HH:mm:ss").with_zone(TimeZone::UTC));

struct StarcomDecoder;

impl ProtocolDecoder for StarcomDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let sentence = message.into_text()?;
        let start = sentence.find('|').context("no delimiter")? + 1;
        let end = sentence.rfind('|').context("no delimiter")?;
        let content = sentence.get(start..end).context("only one delimiter")?;

        let mut position = Position::new(ctx.protocol());

        for entry in java::split(content, ",") {
            let (key, value) = entry.split_once('=').context("entry without a value")?;
            match key {
                "unit" => {
                    if let Some(session) = ctx.device_session(&[value])? {
                        position.set_device_id(session.device_id);
                    }
                }
                "gps_valid" => position.set_valid(java::parse_int(value)? != 0),
                "datetime_actual" => position.set_time(DATE_FORMAT.parse(value)?),
                "latitude" => position.set_latitude(java::parse_double(value)?)?,
                "longitude" => position.set_longitude(java::parse_double(value)?)?,
                "altitude" => position.set_altitude(java::parse_double(value)?),
                "velocity" => position.set_speed(units::knots_from_kph(java::parse_int(value)? as f64)),
                "heading" => position.set_course(java::parse_int(value)? as f64),
                "eventid" => position.set(Position::KEY_EVENT, java::parse_int(value)?),
                "odometer" => position.set(Position::KEY_ODOMETER, (java::parse_double(value)? * 1000.0) as i64),
                "satellites" => position.set(Position::KEY_SATELLITES, java::parse_int(value)?),
                "ignition" => position.set(Position::KEY_IGNITION, java::parse_int(value)? != 0),
                "door" => position.set(Position::KEY_DOOR, java::parse_int(value)? != 0),
                "arm" => position.set(Position::KEY_ARMED, java::parse_int(value)? != 0),
                "fuel" => position.set(Position::KEY_FUEL, java::parse_int(value)?),
                "rpm" => position.set(Position::KEY_RPM, java::parse_int(value)?),
                "main_voltage" => position.set(Position::KEY_POWER, java::parse_double(value)?),
                "backup_voltage" => position.set(Position::KEY_BATTERY, java::parse_double(value)?),
                "analog1" | "analog2" | "analog3" => {
                    let index = key.trim_start_matches("analog");
                    position.set(format!("{}{index}", Position::PREFIX_ADC), java::parse_double(value)?);
                }
                _ => position.set(key, value),
            }
        }

        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("starcom", |pipeline, class, _args| match class {
    "StarcomProtocolDecoder" => {
        pipeline.decoder(StarcomDecoder);
    }
    other => panic!("{other}"),
});
