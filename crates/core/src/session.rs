//! What the server knows about the device behind a connection.

use std::any::Any;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// A device's identity on one connection, with values that decoders remember between messages.
#[derive(Debug)]
pub struct DeviceSession {
    pub device_id: i64,
    pub unique_id: String,
    pub model: Option<String>,
    values: Mutex<HashMap<&'static str, Box<dyn Any + Send>>>,
}

pub type SessionRef = Arc<DeviceSession>;

impl DeviceSession {
    pub const KEY_TIMEZONE: &'static str = "timezone";

    pub fn new(device_id: i64, unique_id: impl Into<String>, model: Option<String>) -> Self {
        Self { device_id, unique_id: unique_id.into(), model, values: Mutex::default() }
    }

    pub fn contains(&self, key: &str) -> bool {
        self.lock().contains_key(key)
    }

    pub fn set<T: Any + Send>(&self, key: &'static str, value: T) {
        self.lock().insert(key, Box::new(value));
    }

    pub fn remove(&self, key: &str) {
        self.lock().remove(key);
    }

    /// The stored value, if it's there and has this type.
    pub fn get<T: Any + Clone>(&self, key: &str) -> Option<T> {
        self.lock().get(key).and_then(|value| value.downcast_ref::<T>()).cloned()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<&'static str, Box<dyn Any + Send>>> {
        self.values.lock().unwrap_or_else(|e| e.into_inner())
    }
}
