// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2021 - 2022 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("flexapi").tcp(|pipeline, _config| {
        pipeline
            .frame(LineBasedFrameDecoder::new(MAX_FRAME_LENGTH_LARGE))
            .string_decoder_with(Charset::Ascii)
            .decoder(FlexApiDecoder);
    })
}

struct FlexApiDecoder;

impl ProtocolDecoder for FlexApiDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let message = message.into_text()?;
        let root = json::parse(java::substring(&message, 1, java::len(&message) - 2)?)?;

        let topic = root.string("topic")?;
        let client_id = java::substring_from(topic, 3)?.split_once('/').context("no client ID")?.0;
        let Some(session) = ctx.device_session(&[client_id])? else { return Ok(None) };

        let mut position = ctx.new_position(&session);

        let payload = root.get("payload").unwrap_or(&Json::Null);

        if topic.contains("/gnss/") {
            decode_gnss(&mut position, payload)?;
        } else if topic.contains("/cellular1/") {
            ctx.last_location(&mut position, read_time(payload, "modem1.ts")?);
            decode_cellular(&mut position, payload)?;
        } else if topic.contains("/obd/") {
            ctx.last_location(&mut position, read_time(payload, "obd.ts")?);
            decode_obd(&mut position, payload)?;
        } else if topic.contains("/motion/") {
            ctx.last_location(&mut position, read_time(payload, "motion.ts")?);
            for key in ["ax", "ay", "az", "gx", "gy", "gz"] {
                position.set(key, payload.f64(&format!("motion.{key}"))?);
            }
        } else if topic.contains("/io/") {
            ctx.last_location(&mut position, read_time(payload, "io.ts")?);
            decode_io(&mut position, payload)?;
        } else if topic.contains("/sysinfo/") {
            ctx.last_location(&mut position, read_time(payload, "sysinfo.ts")?);
            position.set("serial", payload.string("sysinfo.serial_number")?);
            position.set(Position::KEY_VERSION_FW, payload.string("sysinfo.firmware_version")?);
        } else {
            return Ok(None);
        }

        Ok(Some(vec![position]))
    }
}

fn read_time(payload: &Json, key: &str) -> Result<Date> {
    Ok(Date::from_seconds(payload.i32(key)? as i64))
}

fn decode_gnss(position: &mut Position, payload: &Json) -> Result<()> {
    let (time, latitude, longitude) =
        if payload.has("time") { ("time", "lat", "log") } else { ("gnss.ts", "gnss.latitude", "gnss.longitude") };
    position.set_time(read_time(payload, time)?);
    position.set_latitude(payload.f64(latitude)?)?;
    position.set_longitude(payload.f64(longitude)?)?;

    position.set_valid(payload.i32("gnss.fix")? > 0);
    position.set_altitude(payload.f64("gnss.altitude")?);
    position.set_speed(payload.f64("gnss.speed")?);
    position.set_course(payload.f64("gnss.heading")?);

    position.set(Position::KEY_SATELLITES, payload.i32("gnss.num_sv")?);
    position.set(Position::KEY_HDOP, payload.f64("gnss.hdop")?);
    Ok(())
}

fn decode_cellular(position: &mut Position, payload: &Json) -> Result<()> {
    position.set("imei", payload.string("modem1.imei")?);
    position.set("imsi", payload.string("modem1.imsi")?);
    position.set(Position::KEY_ICCID, payload.string("modem1.iccid")?);

    let operator = payload.string("modem1.operator")?;
    if !operator.is_empty() {
        let mut tower = CellTower::with_signal(
            java::parse_int(java::substring(operator, 0, 3)?)?,
            java::parse_int(java::substring_from(operator, 3)?)?,
            java::parse_int_radix(payload.string("modem1.lac")?, 16)?,
            java::parse_int_radix(payload.string("modem1.cell_id")?, 16)? as i64,
            payload.i32("modem1.rssi")?,
        );
        tower.radio_type = match payload.i32("modem1.network")? {
            1 => Some("gsm".to_owned()),
            2 => Some("wcdma".to_owned()),
            3 => Some("lte".to_owned()),
            _ => None,
        };
        position.set_network(Network::from(tower));
    }
    Ok(())
}

fn decode_obd(position: &mut Position, payload: &Json) -> Result<()> {
    if payload.has("obd.speed") {
        position.set(Position::KEY_OBD_SPEED, payload.f64("obd.speed")?);
    }
    if payload.has("obd.odo") {
        position.set(Position::KEY_OBD_ODOMETER, payload.i32("obd.odo")?);
    }
    if payload.has("obd.rpm") {
        position.set(Position::KEY_RPM, payload.i32("obd.rpm")?);
    }
    if payload.has("obd.vin") {
        position.set(Position::KEY_VIN, payload.string("obd.vin")?);
    }
    Ok(())
}

fn decode_io(position: &mut Position, payload: &Json) -> Result<()> {
    if payload.has("io.IGT") {
        position.set(Position::KEY_IGNITION, payload.i32("io.IGT")? > 0);
    }

    for key in payload.as_object().into_iter().flat_map(|object| object.keys()) {
        if let Some(index) = key.strip_prefix("io.AI") {
            position.set(format!("{}{index}", Position::PREFIX_ADC), payload.f64(key)?);
        } else if let Some(index) = key.strip_prefix("io.DI").filter(|index| !index.ends_with("_pullup")) {
            position.set(format!("{}{index}", Position::PREFIX_IN), payload.i32(key)? > 0);
        } else if let Some(index) = key.strip_prefix("io.DO") {
            position.set(format!("{}{index}", Position::PREFIX_OUT), payload.i32(key)? > 0);
        }
    }
    Ok(())
}

fleet_core::protocol_test!("flexapi", |pipeline, class, _args| match class {
    "FlexApiProtocolDecoder" => {
        pipeline.decoder(FlexApiDecoder);
    }
    other => panic!("{other}"),
});
