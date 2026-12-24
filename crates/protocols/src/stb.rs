// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2021 - 2022 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("stb").tcp(|pipeline, _config| {
        pipeline.frame(JsonFrameDecoder).string_encoder().string_decoder().decoder(StbDecoder);
    })
}

const MSG_PROPERTY: i32 = 310;
const MSG_ALARM: i32 = 410;

struct StbDecoder;

impl ProtocolDecoder for StbDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let root = json::parse(&message.into_text()?)?;
        let kind = root.i32("msgType")?;
        let device_id = root.string("devId")?;

        let Some(session) = ctx.device_session(&[device_id])? else { return Ok(None) };

        ctx.write(format!(
            "{{ \"msgType\": {}, \"devId\": \"{device_id}\", \"result\": 1, \"txnNo\": \"{}\" }}",
            kind.wrapping_add(1),
            root.string("txnNo")?
        ));

        if kind != MSG_PROPERTY && kind != MSG_ALARM {
            return Ok(None);
        }

        let mut position = ctx.new_position(&session);
        if kind == MSG_PROPERTY {
            decode_properties(ctx, &mut position, &root)?;
        }
        Ok(Some(vec![position]))
    }
}

fn decode_properties(ctx: &Context, position: &mut Position, root: &Json) -> Result<()> {
    let mut location_type = 0;
    for property in root.child("attrList")?.as_array().context("attrList is not a list")? {
        let id = property.string("id")?;
        let value = property.string("value");
        match id {
            "01101001" => location_type = java::parse_int(value?)?,
            "01102001" => position.set_longitude(java::parse_double(value?)?)?,
            "01103001" => position.set_latitude(java::parse_double(value?)?)?,
            "01118001" => position.set(Position::KEY_DEVICE_TEMP, java::parse_double(value?)?),
            "01122001" => position.set("batteryControl", java::parse_int(value?)?),
            "02301001" => position.set("switchCabinetCommand", java::parse_int(value?)?),
            _ => {
                let mut key = format!("id{id}");
                if property.has("doorId") {
                    key += "Door";
                    key += property.string("doorId")?;
                }
                position.set(key, value?);
            }
        }
    }

    if location_type > 0 {
        position.set_time(Date::now());
        position.set_valid(location_type != 5);
        if location_type == 2 || location_type == 4 {
            position.set_longitude(-position.longitude)?;
        }
        if location_type == 3 || location_type == 4 {
            position.set_latitude(-position.latitude)?;
        }
    } else {
        ctx.last_location(position, None);
    }
    Ok(())
}

fleet_core::protocol_test!("stb", |pipeline, class, _args| match class {
    "StbProtocolDecoder" => {
        pipeline.decoder(StbDecoder);
    }
    other => panic!("{other}"),
});
