// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2021 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

use crate::fifotrack::format_mac_address;

pub fn protocol() -> Protocol {
    Protocol::new("b2316").udp(|pipeline, _config| {
        pipeline.string_encoder().string_decoder().decoder(B2316Decoder);
    })
}

fn decode_alarm(value: i32) -> Option<&'static str> {
    match value {
        1 => Some(Position::ALARM_LOW_BATTERY),
        2 => Some(Position::ALARM_SOS),
        3 => Some(Position::ALARM_POWER_OFF),
        4 => Some(Position::ALARM_REMOVING),
        _ => None,
    }
}

fn decode_battery(value: i32) -> Option<i32> {
    match value {
        0 => Some(10),
        1 => Some(30),
        2 => Some(60),
        3 => Some(80),
        4 => Some(100),
        _ => None,
    }
}

struct B2316Decoder;

fn decode_item(ctx: &Context, session: &DeviceSession, item: &Json) -> Result<Position> {
    let mut position = ctx.new_position(session);

    let mut network = Network::new();

    let time = Date::from_seconds(item.i64("tm")?);

    if item.has("gp") {
        let coordinates = java::split(item.string("gp")?, ",");
        position.set_longitude(java::parse_double(java::at(&coordinates, 0)?)?)?;
        position.set_latitude(java::parse_double(java::at(&coordinates, 1)?)?)?;
        position.set_valid(true);
        position.set_time(time);
    } else {
        ctx.last_location(&mut position, time);
    }

    if item.has("ci") {
        let cell = java::split(item.string("ci")?, ",");
        let number = |index| java::parse_int(java::at(&cell, index)?);
        network.add_cell_tower(CellTower::with_signal(
            number(0)?,
            number(1)?,
            number(2)?,
            number(3)? as i64,
            number(4)?,
        ));
    }

    if item.has("wi") {
        for point in java::split(item.string("wi")?, ";") {
            let values = java::split(point, ",");
            network.add_wifi_access_point(WifiAccessPoint::new(
                format_mac_address(java::at(&values, 0)?)?,
                java::parse_int(java::at(&values, 1)?)?,
            ));
        }
    }

    if item.has("wn") {
        position.add_alarm(decode_alarm(item.i32("wn")?));
    }
    if item.has("ic") {
        position.set(Position::KEY_ICCID, item.string("ic")?);
    }
    if item.has("ve") {
        position.set(Position::KEY_VERSION_FW, item.string("ve")?);
    }
    if item.has("te") {
        for (index, temperature) in java::split(item.string("te")?, ",").into_iter().enumerate() {
            let temperature = java::parse_int(temperature)? as f64 / 10.0;
            position.set(format!("{}{}", Position::PREFIX_TEMP, index + 1), temperature);
        }
    }
    if item.has("st") {
        position.set(Position::KEY_STEPS, item.i32("st")?);
    }
    if item.has("ba") {
        position.set(Position::KEY_BATTERY_LEVEL, decode_battery(item.i32("ba")?));
    }
    if item.has("sn") {
        position.set(Position::KEY_RSSI, item.i32("sn")?);
    }
    if item.has("hr") {
        position.set(Position::KEY_HEART_RATE, item.i32("hr")?);
    }

    if network.cell_towers.is_some() || network.wifi_access_points.is_some() {
        position.set_network(network);
    }

    Ok(position)
}

impl ProtocolDecoder for B2316Decoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let root = json::parse(&message.into_text()?)?;

        let Some(session) = ctx.device_session(&[root.string("imei")?])? else { return Ok(None) };

        let data = root.child("data")?.as_array().context("data is not an array")?;
        let positions = data.iter().map(|item| decode_item(ctx, &session, item)).collect::<Result<Vec<_>>>()?;

        Ok((!positions.is_empty()).then_some(positions))
    }
}

fleet_core::protocol_test!("b2316", |pipeline, class, _args| match class {
    "B2316ProtocolDecoder" => {
        pipeline.decoder(B2316Decoder);
    }
    other => panic!("{other}"),
});
