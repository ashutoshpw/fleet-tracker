// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2017 - 2021 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("dmthttp").tcp(|pipeline, _config| {
        pipeline.http(MAX_HTTP_LENGTH).decoder(DmtHttpDecoder);
    })
}

static DATE_FORMAT: LazyLock<DateFormat> =
    LazyLock::new(|| DateFormat::new("yyyy-MM-dd HH:mm:ss").with_zone(TimeZone::UTC));

struct DmtHttpDecoder;

impl ProtocolDecoder for DmtHttpDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let request = message.into_request()?;
        let root = json::parse(&request.body.to_ascii())?;

        let result = if root.has("device") { decode_edge(ctx, &root)? } else { decode_traditional(ctx, &root)? };

        ctx.send_response(if result.is_some() { 200 } else { 400 });
        Ok(result)
    }
}

fn decode_field(position: &mut Position, field: &Json) -> Result<()> {
    match field.i32("FType")? {
        0 => {
            position.set_fix_time(DATE_FORMAT.parse(field.string("GpsUTC")?)?);
            position.set_latitude(field.f64("Lat")?)?;
            position.set_longitude(field.f64("Long")?)?;
            position.set_altitude(field.i32("Alt")? as f64);
            position.set_speed(units::knots_from_cps(field.i32("Spd")? as f64));
            position.set_course(field.i32("Head")? as f64);
            position.set_accuracy(field.i32("PosAcc")? as f64);
            position.set_valid(field.i32("GpsStat")? > 0);
        }
        2 => {
            let input = field.i32("DIn")?;
            let output = field.i32("DOut")?;

            position.set(Position::KEY_IGNITION, bits::check(input, 0));

            position.set(Position::KEY_INPUT, input);
            position.set(Position::KEY_OUTPUT, output);
            position.set(Position::KEY_STATUS, field.i32("DevStat")?);
        }
        6 => {
            let adc = field.child("AnalogueData")?;
            if adc.has("1") {
                position.set(Position::KEY_BATTERY, adc.i32("1")? as f64 / 1000.0);
            }
            if adc.has("2") {
                position.set(Position::KEY_POWER, adc.i32("2")? as f64 / 100.0);
            }
            if adc.has("3") {
                position.set(Position::KEY_DEVICE_TEMP, adc.i32("3")? as f64 / 100.0);
            }
            if adc.has("4") {
                position.set(Position::KEY_RSSI, adc.i32("4")?);
            }
            if adc.has("5") {
                position.set("solarPower", adc.i32("5")? as f64 / 1000.0);
            }
        }
        _ => {}
    }
    Ok(())
}

fn decode_traditional(ctx: &mut Context, root: &Json) -> Decoded {
    let Some(session) = ctx.device_session(&[root.string("IMEI")?])? else { return Ok(None) };

    let mut positions = Vec::new();

    for record in root.child("Records")?.items() {
        let mut position = ctx.new_position(&session);

        position.set(Position::KEY_INDEX, record.i32("SeqNo")?);
        position.set(Position::KEY_EVENT, record.i32("Reason")?);

        position.set_device_time(DATE_FORMAT.parse(record.string("DateUTC")?)?);

        for field in record.child("Fields")?.items() {
            decode_field(&mut position, field)?;
        }

        positions.push(position);
    }

    Ok(Some(positions))
}

fn decode_edge(ctx: &mut Context, root: &Json) -> Decoded {
    let device = root.child("device")?;

    let Some(session) = ctx.device_session(&[device.string("imei")?])? else { return Ok(None) };
    let mut position = ctx.new_position(&session);

    let time = Date::parse_iso(root.string("date")?)?;

    if root.has("lat") && root.has("lng") {
        position.set_valid(true);
        position.set_time(time);
        position.set_latitude(root.f64("lat")?)?;
        position.set_longitude(root.f64("lng")?)?;
        position.set_accuracy(root.f64("posAcc")?);
    } else {
        ctx.last_location(&mut position, time);
    }

    position.set(Position::KEY_INDEX, root.i32("sqn")?);
    position.set(Position::KEY_EVENT, root.i32("reason")?);

    if root.has("analogues") {
        for adc in root.child("analogues")?.items() {
            position.set(format!("{}{}", Position::PREFIX_ADC, adc.i32("id")?), adc.i32("val")?);
        }
    }

    if root.has("inputs") {
        let input = root.i32("inputs")?;
        position.set(Position::KEY_IGNITION, bits::check(input, 0));
        position.set(Position::KEY_INPUT, input);
    }
    if root.has("outputs") {
        position.set(Position::KEY_OUTPUT, root.i32("outputs")?);
    }
    if root.has("status") {
        position.set(Position::KEY_STATUS, root.i32("status")?);
    }

    if root.has("counters") {
        for counter in root.child("counters")?.items() {
            match counter.i32("id")? {
                0 => position.set(Position::KEY_BATTERY, counter.i32("val")? as f64 / 1000.0),
                1 => position.set(Position::KEY_BATTERY_LEVEL, counter.i32("val")? as f64 / 100.0),
                id => position.set(format!("counter{id}"), counter.i32("val")?),
            }
        }
    }

    Ok(Some(vec![position]))
}

fleet_core::protocol_test!("dmthttp", |pipeline, class, _args| match class {
    "DmtHttpProtocolDecoder" => {
        pipeline.decoder(DmtHttpDecoder);
    }
    other => panic!("{other}"),
});
