//! Configuration with Traccar's keys: an XML file, environment variables, or both.

use std::borrow::Cow;
use std::collections::HashMap;

use anyhow::{Context as _, Result};

use crate::keys;

/// Where a key may be overridden.
pub mod scope {
    pub const CONFIG: u8 = 1;
    pub const SERVER: u8 = 2;
    pub const USER: u8 = 4;
    pub const DEVICE: u8 = 8;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    String,
    Bool,
    Int,
    Long,
    Double,
}

/// A configuration key. Names that start with a dot need a protocol name in front.
#[derive(Clone, Debug)]
pub struct Key {
    pub name: Cow<'static, str>,
    pub kind: Kind,
    pub scope: u8,
    pub default: Option<&'static str>,
}

impl Key {
    pub const fn new(name: &'static str, kind: Kind, scope: u8, default: Option<&'static str>) -> Self {
        Self { name: Cow::Borrowed(name), kind, scope, default }
    }

    pub fn with_prefix(&self, prefix: &str) -> Key {
        Key { name: Cow::Owned(format!("{prefix}{}", self.name)), ..self.clone() }
    }

    pub fn has_scope(&self, scope: u8) -> bool {
        self.scope & scope != 0
    }
}

#[derive(Clone, Debug, Default)]
pub struct Config {
    values: HashMap<String, String>,
    environment: HashMap<String, String>,
}

impl Config {
    pub fn new() -> Self {
        Self::default()
    }

    /// Reads a Traccar XML file (Java properties format).
    pub fn from_xml(text: &str) -> Result<Self> {
        let options = roxmltree::ParsingOptions { allow_dtd: true, ..Default::default() };
        let document = roxmltree::Document::parse_with_options(text, options)
            .context("configuration file is not a valid XML document")?;
        let values = document
            .descendants()
            .filter(|node| node.has_tag_name("entry"))
            .filter_map(|node| Some((node.attribute("key")?.to_owned(), node.text().unwrap_or("").to_owned())))
            .collect();
        Ok(Self { values, environment: HashMap::new() })
    }

    /// Environment variables win over the file, as in Traccar.
    pub fn with_environment(mut self, variables: impl IntoIterator<Item = (String, String)>) -> Self {
        self.environment = variables.into_iter().collect();
        self
    }

    pub fn set(&mut self, key: &str, value: impl Into<String>) {
        self.values.insert(key.to_owned(), value.into());
    }

    pub fn has(&self, key: &Key) -> bool {
        self.environment.contains_key(&environment_name(&key.name)) || self.values.contains_key(&*key.name)
    }

    /// The configured value, without the key's default.
    pub fn raw(&self, name: &str) -> Option<&str> {
        match self.environment.get(&environment_name(name)) {
            Some(value) if !value.is_empty() => Some(value),
            _ => self.values.get(name).map(String::as_str),
        }
    }

    pub fn get_string(&self, key: &Key) -> Option<String> {
        self.raw(&key.name).or(key.default).map(str::to_owned)
    }

    pub fn get_string_or(&self, key: &Key, default: &str) -> String {
        self.raw(&key.name).unwrap_or(default).to_owned()
    }

    pub fn get_bool(&self, key: &Key) -> bool {
        self.raw(&key.name).or(key.default).is_some_and(|value| value.eq_ignore_ascii_case("true"))
    }

    pub fn get_i32(&self, key: &Key) -> i32 {
        self.number(key, 0)
    }

    pub fn get_i32_or(&self, key: &Key, default: i32) -> i32 {
        self.raw(&key.name).and_then(|value| value.trim().parse().ok()).unwrap_or(default)
    }

    pub fn get_i64(&self, key: &Key) -> i64 {
        self.number(key, 0)
    }

    pub fn get_f64(&self, key: &Key) -> f64 {
        self.number(key, 0.0)
    }

    /// Listening port of a protocol: its own setting, or Traccar's default port.
    pub fn protocol_port(&self, protocol: &str) -> i32 {
        let key = keys::PROTOCOL_PORT.with_prefix(protocol);
        let default = keys::PROTOCOL_PORTS.iter().find(|(name, _)| *name == protocol).map_or(0, |(_, port)| *port);
        self.get_i32_or(&key, default as i32)
    }

    fn number<T: std::str::FromStr>(&self, key: &Key, zero: T) -> T {
        let Some(value) = self.raw(&key.name).or(key.default) else { return zero };
        match value.trim().parse() {
            Ok(number) => number,
            Err(_) => {
                tracing::error!(key = %key.name, value, "configuration value is not a number, using the default");
                key.default.and_then(|value| value.parse().ok()).unwrap_or(zero)
            }
        }
    }
}

/// Traccar's rule: `geocoder.onRequest` becomes `GEOCODER_ON_REQUEST`.
pub fn environment_name(key: &str) -> String {
    let mut out = String::with_capacity(key.len() + 4);
    for c in key.chars() {
        if c == '.' {
            out.push('_');
        } else {
            if c.is_uppercase() {
                out.push('_');
            }
            out.extend(c.to_uppercase());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn environment_overrides_the_file() {
        let xml = r#"<?xml version='1.0' encoding='UTF-8'?>
            <!DOCTYPE properties SYSTEM 'http://java.sun.com/dtd/properties.dtd'>
            <properties><entry key='geocoder.onRequest'>false</entry><entry key='osmand.port'>7000</entry></properties>"#;
        let config = Config::from_xml(xml).unwrap();
        assert_eq!(config.protocol_port("osmand"), 7000);
        assert_eq!(config.protocol_port("gt06"), 5023);
        assert!(!config.get_bool(&keys::GEOCODER_ON_REQUEST));
        let config = config.with_environment([("GEOCODER_ON_REQUEST".to_owned(), "true".to_owned())]);
        assert!(config.get_bool(&keys::GEOCODER_ON_REQUEST));
    }
}
