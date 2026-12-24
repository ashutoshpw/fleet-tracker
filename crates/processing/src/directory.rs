//! What the processing chain asks of the rest of the server.

use std::sync::Arc;

use anyhow::Result;
use async_trait::async_trait;
use fleet_core::config::Config;
use fleet_core::model::{Network, Position};

use crate::model::{
    Attribute, Calendar, CompactPosition, Device, Driver, Geofence, Group, Maintenance, Notification, Server, User,
};

/// Read access to configuration objects and last positions. Every call must be cheap: no database, no waiting.
///
/// "Linked to a device" means Java's `CacheManager.getDeviceObjects`: linked to the device itself or to any group
/// above it. The order of returned lists does not matter, because the chain sorts by ID where order shows.
pub trait Directory: Send + Sync {
    fn config(&self) -> &Config;

    /// The `tc_servers` row of the device's tenant.
    fn server(&self, device_id: i64) -> Option<Arc<Server>>;

    /// The device with its current motion and overspeed state, so with every earlier `DeviceChanges` applied.
    fn device(&self, id: i64) -> Option<Arc<Device>>;
    fn group(&self, id: i64) -> Option<Arc<Group>>;
    fn geofence(&self, id: i64) -> Option<Arc<Geofence>>;
    fn calendar(&self, id: i64) -> Option<Arc<Calendar>>;

    /// The latest position by fix time. During `process` this is the position before the new one.
    fn last_position(&self, device_id: i64) -> Option<Arc<Position>>;

    /// The recent track, oldest first. See [`crate::history::PositionHistory`], which keeps it.
    fn recent_positions(&self, device_id: i64) -> Vec<CompactPosition>;

    fn device_geofences(&self, device_id: i64) -> Vec<Arc<Geofence>>;
    fn device_drivers(&self, device_id: i64) -> Vec<Arc<Driver>>;
    fn device_maintenances(&self, device_id: i64) -> Vec<Arc<Maintenance>>;
    fn device_attributes(&self, device_id: i64) -> Vec<Arc<Attribute>>;

    /// Devices linked to this one for proximity events (`tc_device_device`).
    fn linked_devices(&self, device_id: i64) -> Vec<Arc<Device>>;

    /// Java `CacheManager.getDeviceNotifications`: linked to the device or its groups, or marked `always` and
    /// linked to a user who can see the device.
    fn device_notifications(&self, device_id: i64) -> Vec<Arc<Notification>>;

    /// Java `CacheManager.getNotificationUsers`: users who own the notification and can see the device.
    fn notification_users(&self, notification_id: i64, device_id: i64) -> Vec<Arc<User>>;

    /// Positions stored today, for the daily limit filters. `None` counts all devices.
    fn stored_today(&self, device_id: Option<i64>) -> i64;
}

/// Which lookups are switched on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Available {
    pub geocoder: bool,
    pub geolocation: bool,
    pub speed_limit: bool,
    pub map_matcher: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Location {
    pub latitude: f64,
    pub longitude: f64,
    pub accuracy: f64,
}

/// Questions to services on the network. A method is called only when `available` says so.
/// An error is logged, and the position goes on without the answer.
#[async_trait]
pub trait Lookups: Send + Sync {
    fn available(&self) -> Available {
        Available::default()
    }

    async fn address(&self, _latitude: f64, _longitude: f64) -> Result<String> {
        anyhow::bail!("no geocoder")
    }

    async fn locate(&self, _network: &Network) -> Result<Location> {
        anyhow::bail!("no geolocation provider")
    }

    /// In knots.
    async fn speed_limit(&self, _latitude: f64, _longitude: f64) -> Result<f64> {
        anyhow::bail!("no speed limit provider")
    }

    /// The nearest point on a road, as latitude and longitude.
    async fn match_point(&self, _latitude: f64, _longitude: f64) -> Result<(f64, f64)> {
        anyhow::bail!("no map matcher")
    }
}

/// No lookups at all.
pub struct NoLookups;

impl Lookups for NoLookups {}
