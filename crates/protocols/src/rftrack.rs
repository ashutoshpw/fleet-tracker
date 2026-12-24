// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2022 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::http;
use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("rftrack").tcp(|pipeline, _config| {
        pipeline.http(MAX_HTTP_LENGTH).decoder(RfTrackDecoder);
    })
}

struct RfTrackDecoder;

fn array(json: &Json) -> Result<&Vec<Json>> {
    json.as_array().context("not a JSON array")
}

fn decode_location(position: &mut Position, value: &str) -> Result<()> {
    let location = json::parse(value)?;
    position.set_valid(true);
    position.set_accuracy(location.f64("a")?);
    position.set_longitude(location.f64("x")?)?;
    position.set_latitude(location.f64("y")?)?;
    position.set_altitude(location.f64("z")?);
    position.set_fix_time(Date::new(location.i64("t")?));
    Ok(())
}

fn decode_cells(network: &mut Network, value: &str) -> Result<()> {
    let info = json::parse(value)?;
    let mcc = info.i32("c")?;
    let mnc = info.i32("n")?;
    for cell in array(info.child("b")?)? {
        network.add_cell_tower(CellTower::with_signal(mcc, mnc, cell.i32("l")?, cell.i32("c")? as i64, cell.i32("b")?));
    }
    Ok(())
}

fn decode_wifi(network: &mut Network, value: &str) -> Result<()> {
    for wifi in array(&json::parse(value)?)? {
        let mac = wifi.string("m")?.replace('-', ":");
        network.add_wifi_access_point(WifiAccessPoint::new(mac, wifi.i32("l")?));
    }
    Ok(())
}

impl ProtocolDecoder for RfTrackDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let request = message.into_request()?;
        let params = http::parse_query(&request.body.to_ascii());

        let mut position = Position::new(ctx.protocol());
        let mut network = Network::new();

        for (key, value) in params.iter().flat_map(|(key, values)| values.iter().map(move |v| (key.as_str(), v))) {
            match key {
                "i" => {
                    let Some(session) = ctx.device_session(&[value])? else {
                        ctx.send_response(400);
                        return Ok(None);
                    };
                    position.set_device_id(session.device_id);
                }
                "v" => position.set(Position::KEY_VERSION_FW, value),
                "t" => position.set_device_time(Date::new(java::parse_long(value)?)),
                "bat" => {
                    let battery = java::parse_int(value)?;
                    position.set(Position::KEY_BATTERY_LEVEL, battery & 0xff);
                    position.set("plugStatus", battery >> 8 & 0x0f);
                    position.set(Position::KEY_CHARGE, battery >> 12 & 0x0f == 1);
                }
                "id" => position.set("braceletId", value),
                "rc" => {
                    let bracelet_code = java::parse_int(value)?;
                    position.set("braceletCode", bracelet_code & 0xffff);
                    position.set("braceletStatus", bracelet_code >> 16);
                }
                "idt" => {
                    let bracelet_time = java::parse_long(value)?;
                    position.set("lastHeartbeat", (bracelet_time >> 45) * 10);
                    position.set("lastPaired", (bracelet_time >> 30 & 0xffff) * 10);
                    position.set("lastUnpaired", (bracelet_time >> 15 & 0xffff) * 10);
                }
                "mt" => {
                    let vibration_time = java::parse_int(value)?;
                    position.set("vibrationDevice", (vibration_time & 0x7fff) * 10);
                    position.set("vibrationBracelet", (vibration_time >> 15) * 10);
                }
                "gps" => decode_location(&mut position, value)?,
                "gsm" => decode_cells(&mut network, value)?,
                "dbm" => position.set(Position::KEY_RSSI, java::parse_int(value)?),
                "bar" => position.set("pressure", java::parse_double(value)?),
                "cob" => position.set("pressureChanges", value),
                "wifi" => decode_wifi(&mut network, value)?,
                "u_ids" => position.set("unpairedIds", value),
                _ => {}
            }
        }

        if position.fix_time.is_none() {
            let time = position.device_time;
            ctx.last_location(&mut position, time);
        }

        if network.cell_towers.is_some() || network.wifi_access_points.is_some() {
            position.set_network(network);
        }

        let response = match ctx.read_queued_commands(position.device_id, 1)?.pop() {
            Some(command) => command.get_string(Command::KEY_DATA).context("command has no data")?,
            None => "{}".to_owned(),
        };
        ctx.send_response_body(200, response.into_bytes());
        Ok((position.device_id != 0).then(|| vec![position]))
    }
}

fleet_core::protocol_test!("rftrack", |pipeline, class, _args| match class {
    "RfTrackProtocolDecoder" => {
        pipeline.decoder(RfTrackDecoder);
    }
    other => panic!("{other}"),
});
