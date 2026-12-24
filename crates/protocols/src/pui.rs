// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2023 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::mqtt;
use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("pui").tcp(|pipeline, _config| {
        pipeline.mqtt().decoder(PuiDecoder);
    })
}

static DATE_FORMAT: LazyLock<DateFormat> =
    LazyLock::new(|| DateFormat::new("yyyy-MM-dd'T'HH:mm:ss.SSS'Z'").with_zone(TimeZone::UTC));

struct PuiDecoder;

fn decode_report(ctx: &Context, session: &SessionRef, payload: &ByteBuf) -> Decoded {
    let json = json::parse(&payload.to_utf8())?;

    if !matches!(json.string("rpt")?, "hf" | "loc") {
        return Ok(None);
    }

    let mut position = ctx.new_position(session);

    position.set_valid(true);

    position.set_time(DATE_FORMAT.parse(json.string("ts")?)?);

    let location = json.child("location")?;
    position.set_latitude(location.f64("lat")?)?;
    position.set_longitude(location.f64("lon")?)?;

    position.set_course(json.i32("bear")? as f64);
    position.set_speed(units::knots_from_cps(json.i32("spd")? as f64));

    position.set(Position::KEY_IGNITION, json.string("ign")? == "on");

    Ok(Some(vec![position]))
}

impl ProtocolDecoder for PuiDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        mqtt::decode(ctx, message, |ctx, session, _topic, payload| decode_report(ctx, session, payload))
    }
}

fleet_core::protocol_test!("pui", |pipeline, class, _args| match class {
    "PuiProtocolDecoder" => {
        pipeline.decoder(PuiDecoder);
    }
    other => panic!("{other}"),
});
