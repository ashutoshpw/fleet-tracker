use std::sync::Arc;

use anyhow::{Context as _, Result};
use async_trait::async_trait;
use fleet_core::config::Config;
use fleet_core::model::Network;
use fleet_processing::{Available, Location, Lookups};

use crate::geocoder::{self, Geocoder, RequestCounter};
use crate::geolocation::{self, Geolocation};
use crate::map_matcher::{self, MapMatcher};
use crate::speed_limit::{self, SpeedLimit};

/// Everything that position processing may ask, as configured.
#[derive(Clone, Default)]
pub struct Providers {
    pub geocoder: Option<Arc<dyn Geocoder>>,
    pub geolocation: Option<Arc<dyn Geolocation>>,
    pub speed_limit: Option<Arc<dyn SpeedLimit>>,
    pub map_matcher: Option<Arc<dyn MapMatcher>>,
}

impl Providers {
    pub fn from_config(config: &Config, on_geocoder_request: Option<RequestCounter>) -> Self {
        Self {
            geocoder: geocoder::from_config(config, on_geocoder_request),
            geolocation: geolocation::from_config(config),
            speed_limit: speed_limit::from_config(config),
            map_matcher: map_matcher::from_config(config),
        }
    }
}

#[async_trait]
impl Lookups for Providers {
    fn available(&self) -> Available {
        Available {
            geocoder: self.geocoder.is_some(),
            geolocation: self.geolocation.is_some(),
            speed_limit: self.speed_limit.is_some(),
            map_matcher: self.map_matcher.is_some(),
        }
    }

    async fn address(&self, latitude: f64, longitude: f64) -> Result<String> {
        self.geocoder.as_ref().context("no geocoder")?.address(latitude, longitude).await
    }

    async fn locate(&self, network: &Network) -> Result<Location> {
        self.geolocation.as_ref().context("no geolocation provider")?.locate(network).await
    }

    async fn speed_limit(&self, latitude: f64, longitude: f64) -> Result<f64> {
        self.speed_limit.as_ref().context("no speed limit provider")?.speed_limit(latitude, longitude).await
    }

    async fn match_point(&self, latitude: f64, longitude: f64) -> Result<(f64, f64)> {
        self.map_matcher.as_ref().context("no map matcher")?.match_point(latitude, longitude).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn offers_what_is_configured() {
        let mut config = Config::new();
        assert_eq!(Providers::from_config(&config, None).available(), Available::default());
        config.set("geocoder.type", "pluscodes");
        config.set("mapMatcher.enable", "true");
        let providers = Providers::from_config(&config, None);
        let expected = Available { geocoder: true, map_matcher: true, ..Available::default() };
        assert_eq!(providers.available(), expected);
        assert_eq!(providers.address(40.7337807, -73.9974401).await.unwrap(), "87G8P2M3+G2");
        assert!(providers.speed_limit(1.0, 2.0).await.is_err());
    }
}
