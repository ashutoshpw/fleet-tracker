// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2020 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;
use roxmltree::{Document, Node};

pub fn protocol() -> Protocol {
    Protocol::new("moovbox").tcp(|pipeline, _config| {
        pipeline.http(MAX_HTTP_LENGTH).decoder(MoovboxDecoder);
    })
}

/// Java `xPath.evaluate(name, node)`: all text inside the first child with this name, or `""`.
fn child_text(node: Node, name: &str) -> String {
    let child = node.children().find(|child| child.tag_name().name() == name);
    let texts = child.into_iter().flat_map(|child| child.descendants());
    texts.filter(Node::is_text).filter_map(|text| text.text()).collect()
}

/// Nodes of the XPath `//gps/coordinates/coordinate`.
fn is_coordinate(node: &Node) -> bool {
    let parent = node.parent().filter(|parent| parent.tag_name().name() == "coordinates");
    let grandparent = parent.and_then(|parent| parent.parent());
    node.tag_name().name() == "coordinate" && grandparent.is_some_and(|node| node.tag_name().name() == "gps")
}

struct MoovboxDecoder;

impl ProtocolDecoder for MoovboxDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let request = message.into_request()?;
        let body = request.body_text();
        let document = Document::parse(&body).context("invalid XML")?;

        let id = document.root_element().attribute("id").unwrap_or("");
        let Some(session) = ctx.device_session(&[id])? else { return Ok(None) };

        let mut positions = Vec::new();
        for node in document.descendants().filter(is_coordinate) {
            let mut position = ctx.new_position(&session);

            position.set_valid(true);
            position.set_time(Date::from_seconds(java::parse_long(&child_text(node, "time"))?));
            // The device swaps the two.
            position.set_latitude(java::parse_double(&child_text(node, "longitude"))?)?;
            position.set_longitude(java::parse_double(&child_text(node, "latitude"))?)?;
            position.set_altitude(java::parse_double(&child_text(node, "altitude"))?);
            position.set_speed(java::parse_double(&child_text(node, "speed"))?);

            position.set(Position::KEY_SATELLITES, java::parse_int(&child_text(node, "satellites"))?);

            positions.push(position);
        }

        ctx.send_response(200);
        Ok(Some(positions))
    }
}

fleet_core::protocol_test!("moovbox", |pipeline, class, _args| match class {
    "MoovboxProtocolDecoder" => {
        pipeline.decoder(MoovboxDecoder);
    }
    other => panic!("{other}"),
});
