// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2019 - 2025 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;
use roxmltree::{Document, Node};

pub fn protocol() -> Protocol {
    Protocol::new("globalstar").tcp(|pipeline, _config| {
        pipeline.http(MAX_HTTP_LENGTH).decoder(GlobalstarDecoder);
    })
}

static DATE_FORMAT: LazyLock<DateFormat> =
    LazyLock::new(|| DateFormat::new("dd/MM/yyyy hh:mm:ss 'UTC'").with_zone(TimeZone::UTC));

struct GlobalstarDecoder;

/// Escapes an attribute value as Java's XML transformer does.
fn escape_attribute(value: &str) -> String {
    let mut out = String::new();
    for c in value.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\t' | '\n' | '\r' | '\u{10000}'.. => out.push_str(&format!("&#{};", c as u32)),
            _ => out.push(c),
        }
    }
    out
}

fn send_xml_response(ctx: &mut Context, message_id: &str) {
    let content = format!(
        concat!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="no"?>"#,
            r#"<stuResponseMsg xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" correlationID="{}""#,
            r#" deliveryTimeStamp="{}" messageID="00000000000000000000000000000000""#,
            r#" xsi:noNamespaceSchemaLocation="http://cody.glpconnect.com/XSD/StuResponse_Rev1_0.xsd">"#,
            "<state>pass</state><stateMessage>Store OK</stateMessage></stuResponseMsg>",
        ),
        escape_attribute(message_id),
        DATE_FORMAT.format(Date::now()),
    );
    ctx.write(HttpResponse::new(200, content.into_bytes().into()).with_header("content-type", "text/xml"));
}

/// Compares the name without its prefix and namespace, as Java's XPath does here.
fn is_named(node: &Node, name: &str) -> bool {
    node.is_element() && node.tag_name().name() == name
}

/// Text of the first child element with this name, or `""`. Java `xPath.evaluate(name, node)`.
fn child_text(node: Node, name: &str) -> String {
    node.children()
        .find(|child| is_named(child, name))
        .map(|child| child.descendants().filter(Node::is_text).filter_map(|text| text.text()).collect())
        .unwrap_or_default()
}

fn decode_message(ctx: &mut Context, node: Node) -> Result<Option<Position>> {
    let Some(session) = ctx.device_session(&[&child_text(node, "esn")])? else { return Ok(None) };

    let atlas = ctx.session_model(&session).is_some_and(|model| model.eq_ignore_ascii_case("AtlasTrax"));
    let mut position = ctx.new_position(&session);

    position.set_time(Date::from_seconds(java::parse_long(&child_text(node, "unixTime"))?));

    let payload = child_text(node, "payload");
    let mut buf = ByteBuf::from(data::parse_hex(java::substring_from(&payload, 2)?)?);

    let flags = buf.read_unsigned_byte()?;
    let kind = if atlas {
        position.set_valid(true);
        position.set(format!("{}1", Position::PREFIX_IN), !bits::check(flags, 1));
        position.set(format!("{}2", Position::PREFIX_IN), !bits::check(flags, 2));
        position.set(Position::KEY_CHARGE, !bits::check(flags, 3));
        if bits::check(flags, 4) {
            position.add_alarm(Position::ALARM_VIBRATION);
        }
        position.set_course((bits::from(flags, 5) * 45) as f64);
        bits::to(flags, 1)
    } else {
        if bits::check(flags, 2) {
            position.set("batteryReplace", true);
        }
        position.set_valid(!bits::check(flags, 3));
        bits::to(flags, 2)
    };

    let latitude = buf.read_unsigned_medium()? as f64 * 90.0 / (1 << 23) as f64;
    position.set_latitude(if latitude > 90.0 { latitude - 180.0 } else { latitude })?;

    let longitude = buf.read_unsigned_medium()? as f64 * 180.0 / (1 << 23) as f64;
    position.set_longitude(if longitude > 180.0 { longitude - 360.0 } else { longitude })?;

    if atlas {
        let speed = buf.read_unsigned_byte()?;
        position.set_speed(units::knots_from_kph(speed as f64));
        position.set("batteryReplace", bits::check(buf.read_unsigned_byte()?, 7));
        if speed == 0xff {
            return Ok(None);
        }
    } else if kind == 0 {
        position.set(Position::KEY_INPUT, bits::to(buf.read_unsigned_byte()?, 4));
        let other = buf.read_unsigned_byte()?;
        if bits::check(other, 4) {
            position.add_alarm(Position::ALARM_VIBRATION);
        }
        position.set(Position::KEY_MOTION, bits::check(other, 6));
    }

    Ok(Some(position))
}

fn decode_xml(ctx: &mut Context, request: &HttpRequest) -> Decoded {
    let text = request.body_text();
    let document = Document::parse(&text)?;

    let mut positions = Vec::new();

    // Java `//stuMessages/stuMessage`
    let messages = document.descendants().filter(|node| {
        is_named(node, "stuMessage") && node.parent().is_some_and(|parent| is_named(&parent, "stuMessages"))
    });
    for node in messages {
        positions.extend(decode_message(ctx, node)?);
    }

    let first = document.root().first_child().context("empty document")?;
    let message_id = first.attributes().find(|attribute| attribute.name() == "messageID");
    send_xml_response(ctx, message_id.context("missing message ID")?.value());

    Ok((!positions.is_empty()).then_some(positions))
}

fn decode_json(ctx: &mut Context, request: &HttpRequest) -> Decoded {
    let root = json::parse(&request.body_text())?;
    let devices = root.child("entry")?.child("devices")?.as_array().context("devices is not an array")?;

    let mut positions = Vec::new();

    for data in devices {
        let device_identify = data.child("deviceIdentify")?;
        let Some(session) = ctx.device_session(&[device_identify.string("esn")?])? else { continue };
        let mut position = ctx.new_position(&session);

        position.set_time(Date::from_seconds(device_identify.i64("unixTime")?));

        let gps_coordinate = data.child("gpsCoordinate")?;
        let device_info = data.child("deviceInfo")?;

        let latitude = gps_coordinate.string("latitude")?;
        let longitude = gps_coordinate.string("longitude")?;
        if !latitude.is_empty() && !longitude.is_empty() {
            position.set_valid(device_info.string("gpsDataValid")? == "Valid");
            position.set_latitude(java::parse_double(latitude)?)?;
            position.set_longitude(java::parse_double(longitude)?)?;
        } else {
            let time = position.device_time;
            ctx.last_location(&mut position, time);
        }

        if device_info.string("batteryStatus")? == "Low" {
            position.set(Position::KEY_ALARM, Position::ALARM_LOW_BATTERY);
        }

        positions.push(position);
    }

    ctx.send_response_body(200, "{\"status\":\"ok\"}");

    Ok((!positions.is_empty()).then_some(positions))
}

impl ProtocolDecoder for GlobalstarDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let request = message.into_request()?;
        if request.header("content-type") == Some("application/json") {
            decode_json(ctx, &request)
        } else {
            decode_xml(ctx, &request)
        }
    }
}

fleet_core::protocol_test!("globalstar", |pipeline, class, _args| match class {
    "GlobalstarProtocolDecoder" => {
        pipeline.decoder(GlobalstarDecoder);
    }
    other => panic!("{other}"),
});
