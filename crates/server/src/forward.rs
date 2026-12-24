//! Copies of positions, events and raw data for other systems. The forwarders are in `fleet-providers`.

use std::sync::Arc;

use async_trait::async_trait;
use fleet_core::config::Config;
use fleet_core::model::{Network, Position};
use fleet_processing::model::{Device, Event};
use fleet_processing::{Available, Location, Lookups};
use fleet_providers::Providers;
use fleet_providers::forward::{
    EventData, EventForwarder, NetworkForwarder, PositionData, PositionForwarding, events_from_config,
};

use crate::app::Core;
use crate::stats::Statistics;

#[derive(Default)]
pub struct Forwarders {
    pub positions: Option<PositionForwarding>,
    pub events: Option<Arc<dyn EventForwarder>>,
    pub network: Option<NetworkForwarder>,
}

impl Forwarders {
    pub fn from_config(config: &Config) -> Self {
        Self {
            positions: PositionForwarding::from_config(config),
            events: events_from_config(config),
            network: NetworkForwarder::from_config(config),
        }
    }
}

impl Core {
    pub fn forwards_events(&self) -> bool {
        self.forwarders.events.is_some()
    }

    pub fn forward_position(&self, position: &Position, device: &Device) {
        let Some(forwarding) = &self.forwarders.positions else { return };
        match PositionData::new(Arc::new(position.clone()), &*self.cache) {
            Ok(data) => forwarding.send(Arc::new(data)),
            Err(error) => tracing::warn!(device_id = device.id, "position was not forwarded: {error:#}"),
        }
    }

    pub fn forward_event(&self, event: &Event, position: Option<Arc<Position>>) {
        let Some(forwarder) = &self.forwarders.events else { return };
        let delivery = forwarder.forward(EventData::new(Arc::new(event.clone()), position, &*self.cache));
        tokio::spawn(async move {
            if let Err(error) = delivery.await {
                tracing::warn!("event forwarding failed: {error:#}");
            }
        });
    }
}

/// Counts requests for `tc_statistics`. The geocoder counts its own, because it knows which answers were cached.
pub struct CountedLookups {
    pub providers: Providers,
    pub statistics: Arc<Statistics>,
}

#[async_trait]
impl Lookups for CountedLookups {
    fn available(&self) -> Available {
        self.providers.available()
    }

    async fn address(&self, latitude: f64, longitude: f64) -> anyhow::Result<String> {
        self.providers.address(latitude, longitude).await
    }

    async fn locate(&self, network: &Network) -> anyhow::Result<Location> {
        self.statistics.geolocation_request();
        self.providers.locate(network).await
    }

    async fn speed_limit(&self, latitude: f64, longitude: f64) -> anyhow::Result<f64> {
        self.providers.speed_limit(latitude, longitude).await
    }

    async fn match_point(&self, latitude: f64, longitude: f64) -> anyhow::Result<(f64, f64)> {
        self.providers.match_point(latitude, longitude).await
    }
}
