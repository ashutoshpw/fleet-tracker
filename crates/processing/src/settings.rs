// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2012 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

//! Settings that a device, its groups, the server or the configuration may define.

use std::sync::Arc;

use anyhow::{Context as _, Result, bail};
use fleet_core::config::{Config, Key, scope};
use fleet_core::java;
use fleet_core::keys;
use fleet_core::model::Value;

use crate::directory::Directory;
use crate::model::{Device, Server};

/// Java `Storage.MAX_GROUP_DEPTH`.
pub const MAX_GROUP_DEPTH: usize = 3;

/// Java `AttributeUtil.lookup`: the device first, then its groups upwards, the server and the configuration.
/// A value of the wrong type is an error, where Java throws.
pub struct Settings<'a> {
    directory: &'a dyn Directory,
    device: Arc<Device>,
    server: Option<Arc<Server>>,
}

impl<'a> Settings<'a> {
    pub fn of(directory: &'a dyn Directory, device_id: i64) -> Result<Self> {
        let device = directory.device(device_id).with_context(|| format!("device {device_id} is not in the cache"))?;
        Ok(Self { directory, device, server: directory.server(device_id) })
    }

    /// The configured value without the key's default.
    fn find(&self, key: &Key) -> Option<Value> {
        let name = &*key.name;
        if let Some(value) = self.device.attribute(name) {
            return Some(value.clone());
        }
        let mut group_id = self.device.group_id;
        for _ in 0..MAX_GROUP_DEPTH {
            let Some(group) = Some(group_id).filter(|id| *id > 0).and_then(|id| self.directory.group(id)) else {
                break;
            };
            if let Some(value) = group.attribute(name) {
                return Some(value.clone());
            }
            group_id = group.group_id;
        }
        if key.has_scope(scope::SERVER)
            && let Some(value) = self.server.as_ref().and_then(|server| server.attribute(name))
        {
            return Some(value.clone());
        }
        if key.has_scope(scope::CONFIG) {
            return self.directory.config().raw(name).map(|value| Value::String(value.to_owned()));
        }
        None
    }

    pub fn string(&self, key: &Key) -> Result<Option<String>> {
        match self.find(key) {
            Some(Value::String(value)) => Ok(Some(value)),
            Some(other) => bail!("setting {} is not text: {other}", key.name),
            None => Ok(key.default.map(str::to_owned)),
        }
    }

    pub fn bool(&self, key: &Key) -> Result<bool> {
        match self.find(key) {
            Some(Value::Bool(value)) => Ok(value),
            Some(Value::String(value)) => Ok(value.eq_ignore_ascii_case("true")),
            Some(other) => bail!("setting {} is not true or false: {other}", key.name),
            None => Ok(key.default.is_some_and(|value| value.eq_ignore_ascii_case("true"))),
        }
    }

    /// `None` when neither a value nor a default exists.
    pub fn whole(&self, key: &Key) -> Result<Option<i64>> {
        match self.find(key) {
            Some(Value::String(value)) => java::parse_long(&value).map(Some),
            Some(value) if value.is_number() => Ok(value.as_i64()),
            Some(other) => bail!("setting {} is not a number: {other}", key.name),
            None => key.default.map(java::parse_long).transpose(),
        }
    }

    pub fn double(&self, key: &Key) -> Result<f64> {
        match self.find(key) {
            Some(Value::String(value)) => java::parse_double(&value),
            Some(value) if value.is_number() => Ok(value.as_f64().unwrap_or_default()),
            Some(other) => bail!("setting {} is not a number: {other}", key.name),
            None => key.default.map_or(Ok(0.0), java::parse_double),
        }
    }
}

/// Java `AttributeUtil.getDevicePassword`: the device's own, then the protocol's, then `default`.
pub fn device_password(
    directory: &dyn Directory,
    device_id: i64,
    protocol: Option<&str>,
    default: Option<&str>,
) -> Result<Option<String>> {
    if let Some(password) = Settings::of(directory, device_id)?.string(&keys::DEVICE_PASSWORD)? {
        return Ok(Some(password));
    }
    let config: &Config = directory.config();
    let password =
        protocol.and_then(|protocol| config.get_string(&keys::PROTOCOL_DEVICE_PASSWORD.with_prefix(protocol)));
    Ok(password.or_else(|| default.map(str::to_owned)))
}
