// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2012 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

//! Computed attributes: expressions over a position.

use anyhow::{Context as _, Result};
use fleet_core::config::Config;
use fleet_core::keys;
use fleet_core::model::Position;
use fleet_expressions::{Engine, Object, Options, Variables};

use crate::directory::Directory;
use crate::java_order;
use crate::model::Attribute;

/// Java's `ComputedAttributesProvider`. Keep one, because it caches parsed expressions.
pub struct ComputedAttributes {
    engine: Engine,
    device_attributes: bool,
    last_attributes: bool,
}

impl ComputedAttributes {
    pub fn new(config: &Config) -> Self {
        let options = Options {
            local_variables: config.get_bool(&keys::PROCESSING_COMPUTED_ATTRIBUTES_LOCAL_VARIABLES),
            loops: config.get_bool(&keys::PROCESSING_COMPUTED_ATTRIBUTES_LOOPS),
            new_instance: config.get_bool(&keys::PROCESSING_COMPUTED_ATTRIBUTES_NEW_INSTANCE_CREATION),
            cache_size: usize::try_from(config.get_i32(&keys::PROCESSING_COMPUTED_ATTRIBUTES_CACHE_SIZE)).unwrap_or(0),
            cache_threshold: usize::try_from(config.get_i32(&keys::PROCESSING_COMPUTED_ATTRIBUTES_CACHE_THRESHOLD))
                .unwrap_or(0),
            ..Options::default()
        };
        Self {
            engine: Engine::new(options),
            device_attributes: config.get_bool(&keys::PROCESSING_COMPUTED_ATTRIBUTES_DEVICE_ATTRIBUTES),
            last_attributes: config.get_bool(&keys::PROCESSING_COMPUTED_ATTRIBUTES_LAST_ATTRIBUTES),
        }
    }

    /// The outer error is one that Traccar does not catch per attribute (no expression at all).
    pub fn compute(
        &self,
        attribute: &Attribute,
        position: &Position,
        directory: &dyn Directory,
    ) -> Result<Result<Object, fleet_expressions::Error>> {
        let expression = attribute.expression.as_deref().context("computed attribute has no expression")?;
        Ok(self.engine.evaluate(expression, self.variables(position, directory)))
    }

    /// Answer of `POST /api/attributes/computed/test`. `None` means 204, no content.
    pub fn test(
        &self,
        attribute: &Attribute,
        position: &Position,
        directory: &dyn Directory,
    ) -> Result<Option<serde_json::Value>> {
        let result = self.compute(attribute, position, directory)??;
        Ok(match (&result, attribute.kind.as_deref()) {
            (Object::Null, _) => None,
            (result, Some("number" | "boolean")) => Some(result.to_json()),
            (result, _) => Some(serde_json::Value::String(result.to_string())),
        })
    }

    /// Java `prepareContext`: device attributes, then the position's own fields and attributes, and
    /// `last...` values of the position before. Later names win, in the order of a Java `HashMap`.
    fn variables(&self, position: &Position, directory: &dyn Directory) -> Variables {
        let mut variables = Variables::default();
        if self.device_attributes
            && let Some(device) = directory.device(position.device_id)
        {
            for (name, value) in &device.attributes.0 {
                variables.set(name, value);
            }
        }
        let last = self.last_attributes.then(|| directory.last_position(position.device_id)).flatten();
        for name in java_order::grown_string_set(FIELDS) {
            if name == ATTRIBUTES {
                for (name, value) in &position.attributes.0 {
                    variables.set(name, value);
                }
                for (name, value) in last.iter().flat_map(|last| &last.attributes.0) {
                    variables.set(&with_last(name), value);
                }
            } else {
                variables.set(name, field(position, name));
                if let Some(last) = &last {
                    variables.set(&with_last(name), field(last, name));
                }
            }
        }
        variables
    }
}

const ATTRIBUTES: &str = "attributes";

/// Every getter of Java's `Position`.
const FIELDS: [&str; 19] = [
    "id",
    ATTRIBUTES,
    "deviceId",
    "type",
    "protocol",
    "serverTime",
    "deviceTime",
    "fixTime",
    "outdated",
    "valid",
    "latitude",
    "longitude",
    "altitude",
    "speed",
    "course",
    "address",
    "accuracy",
    "network",
    "geofenceIds",
];

fn field(position: &Position, name: &str) -> Object {
    match name {
        "id" => Object::Long(position.id),
        "deviceId" => Object::Long(position.device_id),
        "protocol" => position.protocol.as_deref().into(),
        "serverTime" => position.server_time.into(),
        "deviceTime" => position.device_time.into(),
        "fixTime" => position.fix_time.into(),
        "outdated" => Object::Bool(position.outdated),
        "valid" => Object::Bool(position.valid),
        "latitude" => Object::Double(position.latitude),
        "longitude" => Object::Double(position.longitude),
        "altitude" => Object::Double(position.altitude),
        "speed" => Object::Double(position.speed),
        "course" => Object::Double(position.course),
        "address" => position.address.as_deref().into(),
        "accuracy" => Object::Double(position.accuracy),
        "network" => position.network.as_ref().map_or(Object::Null, |_| Object::opaque("org.traccar.model.Network")),
        "geofenceIds" => position
            .geofence_ids
            .as_ref()
            .map_or(Object::Null, |ids| Object::list(ids.iter().map(|id| Object::Long(*id)).collect())),
        _ => Object::Null,
    }
}

/// `speed` becomes `lastSpeed`.
fn with_last(name: &str) -> String {
    let mut chars = name.chars();
    chars.next().map_or_else(|| "last".to_owned(), |first| format!("last{}{}", first.to_uppercase(), chars.as_str()))
}
