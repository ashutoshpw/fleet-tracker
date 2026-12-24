// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2017 - 2019 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;
use roxmltree::{Document, Node};

pub fn protocol() -> Protocol {
    Protocol::new("spot").tcp(|pipeline, _config| {
        pipeline.http(MAX_HTTP_LENGTH).decoder(SpotDecoder);
    })
}

struct SpotDecoder;

impl ProtocolDecoder for SpotDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let content = message.into_request()?.body_text();
        let document = Document::parse(&content)?;

        let mut positions = Vec::new();

        let messages = document.descendants().filter(|node| {
            is_element(node, "message") && node.parent().is_some_and(|parent| is_element(&parent, "messageList"))
        });
        for node in messages {
            let Some(session) = ctx.device_session(&[&child_text(node, "esnName")])? else { continue };
            let mut position = ctx.new_position(&session);

            position.set_valid(true);
            position.set_time(Date::parse_iso(&child_text(node, "timestamp"))?);
            position.set_latitude(java::parse_double(&child_text(node, "latitude"))?)?;
            position.set_longitude(java::parse_double(&child_text(node, "longitude"))?)?;

            position.set(Position::KEY_EVENT, child_text(node, "messageType"));

            positions.push(position);
        }

        ctx.send_response(200);
        Ok(Some(positions))
    }
}

fn is_element(node: &Node, name: &str) -> bool {
    node.is_element() && node.tag_name().name() == name
}

/// All text inside the first child with this name, or `""` without one, as XPath gives it.
fn child_text(node: Node, name: &str) -> String {
    let child = node.children().find(|child| is_element(child, name));
    let texts = child.into_iter().flat_map(|child| child.descendants()).filter(Node::is_text);
    texts.filter_map(|node| node.text()).collect()
}

fleet_core::protocol_test!("spot", |pipeline, class, _args| match class {
    "SpotProtocolDecoder" => {
        pipeline.decoder(SpotDecoder);
    }
    other => panic!("{other}"),
});
