// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2022 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use std::sync::Arc;

use anyhow::{Context as _, Result};
use fleet_core::keys;
use fleet_core::model::Position;
use fleet_processing::Directory;
use fleet_processing::model::{Device, Event, Geofence, Maintenance};
use fleet_processing::settings::Settings;
use serde::{Serialize, Serializer, ser::SerializeStruct};

use crate::java::to_json;

#[derive(Clone, Debug)]
pub struct PositionData {
    pub position: Arc<Position>,
    pub device: Arc<Device>,
    /// `forward.url` of the device or its groups. `None` means the configured one. Only the `json` type uses it.
    pub url: Option<String>,
}

impl PositionData {
    pub fn new(position: Arc<Position>, directory: &dyn Directory) -> Result<Self> {
        let url = Settings::of(directory, position.device_id)?.string(&keys::FORWARD_URL)?;
        let device = directory.device(position.device_id).context("the device is not in the cache")?;
        Ok(Self { position, device, url })
    }

    pub(super) fn to_json(&self) -> Result<String> {
        to_json(self)
    }
}

impl Serialize for PositionData {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut out = serializer.serialize_struct("PositionData", 2)?;
        out.serialize_field("position", &*self.position)?;
        out.serialize_field("device", &*self.device)?;
        out.end()
    }
}

/// An event with everything it mentions.
#[derive(Clone, Debug)]
pub struct EventData {
    pub event: Arc<Event>,
    pub position: Option<Arc<Position>>,
    pub device: Option<Arc<Device>>,
    pub geofence: Option<Arc<Geofence>>,
    pub maintenance: Option<Arc<Maintenance>>,
}

impl EventData {
    /// Java `NotificationManager.forwardEvent`.
    pub fn new(event: Arc<Event>, position: Option<Arc<Position>>, directory: &dyn Directory) -> Self {
        let maintenances = directory.device_maintenances(event.device_id);
        Self {
            device: directory.device(event.device_id),
            geofence: Some(event.geofence_id).filter(|id| *id != 0).and_then(|id| directory.geofence(id)),
            maintenance: maintenances.into_iter().find(|maintenance| maintenance.id == event.maintenance_id),
            event,
            position,
        }
    }

    pub(super) fn to_json(&self) -> Result<String> {
        to_json(self)
    }
}

/// Absent parts are left out, as in Traccar.
impl Serialize for EventData {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut out = serializer.serialize_struct("EventData", 5)?;
        out.serialize_field("event", &*self.event)?;
        if let Some(position) = &self.position {
            out.serialize_field("position", &**position)?;
        }
        if let Some(device) = &self.device {
            out.serialize_field("device", &**device)?;
        }
        if let Some(geofence) = &self.geofence {
            out.serialize_field("geofence", &**geofence)?;
        }
        if let Some(maintenance) = &self.maintenance {
            out.serialize_field("maintenance", &**maintenance)?;
        }
        out.end()
    }
}
