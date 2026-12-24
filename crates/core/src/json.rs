//! Reading JSON the way `jakarta.json` does: a missing or mistyped field is an error.

use anyhow::{Context as _, Result};
pub use serde_json::Value as Json;

/// Reads the first value and ignores anything after it, as `Json.createReader(..).readObject()` does.
pub fn parse(text: &str) -> Result<Json> {
    let mut values = serde_json::Deserializer::from_str(text).into_iter::<Json>();
    values.next().context("empty JSON")?.context("invalid JSON")
}

pub trait JsonExt {
    /// Java `containsKey(key)`.
    fn has(&self, key: &str) -> bool;
    /// Java `getJsonObject(key)` or `getJsonArray(key)`.
    fn child(&self, key: &str) -> Result<&Json>;
    /// Java `getString(key)`.
    fn string(&self, key: &str) -> Result<&str>;
    /// Java `getJsonNumber(key).doubleValue()`.
    fn f64(&self, key: &str) -> Result<f64>;
    /// Java `getInt(key)`: a fraction is cut off.
    fn i32(&self, key: &str) -> Result<i32>;
    /// Java `getJsonNumber(key).longValue()`.
    fn i64(&self, key: &str) -> Result<i64>;
    fn boolean(&self, key: &str) -> Result<bool>;
    /// The elements of an array, or nothing for any other value.
    fn items(&self) -> &[Json];
}

fn whole(number: &serde_json::Number) -> i64 {
    number.as_i64().unwrap_or_else(|| number.as_f64().unwrap_or_default() as i64)
}

impl JsonExt for Json {
    fn has(&self, key: &str) -> bool {
        self.get(key).is_some()
    }

    fn child(&self, key: &str) -> Result<&Json> {
        self.get(key).with_context(|| format!("missing field {key}"))
    }

    fn string(&self, key: &str) -> Result<&str> {
        self.child(key)?.as_str().with_context(|| format!("field {key} is not text"))
    }

    fn f64(&self, key: &str) -> Result<f64> {
        self.child(key)?.as_f64().with_context(|| format!("field {key} is not a number"))
    }

    fn i32(&self, key: &str) -> Result<i32> {
        self.i64(key).map(|value| value as i32)
    }

    fn i64(&self, key: &str) -> Result<i64> {
        self.child(key)?.as_number().map(whole).with_context(|| format!("field {key} is not a number"))
    }

    fn boolean(&self, key: &str) -> Result<bool> {
        self.child(key)?.as_bool().with_context(|| format!("field {key} is not true or false"))
    }

    fn items(&self) -> &[Json] {
        self.as_array().map_or(&[], Vec::as_slice)
    }
}
