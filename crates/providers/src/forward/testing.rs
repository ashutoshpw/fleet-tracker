use std::sync::Arc;

use serde::de::DeserializeOwned;
use serde_json::Value;

use super::{EventData, PositionData};

fn part<T: DeserializeOwned>(case: &Value, name: &str) -> Option<Arc<T>> {
    case.get(name).map(|value| Arc::new(serde_json::from_value(value.clone()).unwrap()))
}

pub fn position_data(case: &Value) -> PositionData {
    PositionData { position: part(case, "position").unwrap(), device: part(case, "device").unwrap(), url: None }
}

pub fn event_data(case: &Value) -> EventData {
    EventData {
        event: part(case, "event").unwrap(),
        position: part(case, "position"),
        device: part(case, "device"),
        geofence: part(case, "geofence"),
        maintenance: part(case, "maintenance"),
    }
}
