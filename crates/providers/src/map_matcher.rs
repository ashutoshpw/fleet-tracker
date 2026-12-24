// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

//! Moves a coordinate to the nearest road.

use std::sync::Arc;

use anyhow::{Context as _, Result, bail};
use async_trait::async_trait;
use fleet_core::config::Config;
use fleet_core::json::JsonExt;
use fleet_core::{java, keys};
use url::Url;

use crate::http::Http;

#[async_trait]
pub trait MapMatcher: Send + Sync {
    /// Latitude and longitude on the road.
    async fn match_point(&self, latitude: f64, longitude: f64) -> Result<(f64, f64)>;
}

/// The provider of the `mapMatcher.*` settings.
pub fn from_config(config: &Config) -> Option<Arc<dyn MapMatcher>> {
    if !config.get_bool(&keys::MAP_MATCHER_ENABLE) {
        return None;
    }
    build(config, Http::new(config)?).map(|provider| Arc::new(provider) as Arc<dyn MapMatcher>)
}

fn build(config: &Config, http: Http) -> Option<TraccarMapMatcher> {
    let kind = config.get_string(&keys::MAP_MATCHER_TYPE).unwrap_or_default();
    if kind != "traccar" {
        tracing::error!("unknown map matcher {kind}, map matching is off");
        return None;
    }
    let url = config.get_string_or(&keys::MAP_MATCHER_URL, "https://geocoder.traccar.org/snap");
    match Url::parse(&url) {
        Ok(url) => Some(TraccarMapMatcher { http, url, key: config.get_string(&keys::MAP_MATCHER_KEY) }),
        Err(error) => {
            tracing::error!("mapMatcher.url is not an address: {error}, map matching is off");
            None
        }
    }
}

struct TraccarMapMatcher {
    http: Http,
    url: Url,
    key: Option<String>,
}

#[async_trait]
impl MapMatcher for TraccarMapMatcher {
    async fn match_point(&self, latitude: f64, longitude: f64) -> Result<(f64, f64)> {
        let mut url = self.url.clone();
        url.query_pairs_mut()
            .append_pair("lat", &java::double_to_string(latitude))
            .append_pair("lon", &java::double_to_string(longitude))
            .extend_pairs(self.key.as_ref().map(|key| ("key", key)));
        let json = self.http.json(self.http.get(url.as_str())).await?;
        if !json.has("lat") || !json.has("lon") {
            bail!("Empty map matcher response");
        }
        Ok((json.f64("lat").context("latitude")?, json.f64("lon").context("longitude")?))
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::testing::{Stub, cases, config, error_text, number};

    #[tokio::test]
    async fn matches_traccar() {
        for case in cases("mapMatchers") {
            let stub = Stub::start(&case).await;
            let config = config(&case);
            let provider = build(&config, stub.http(&config)).unwrap();
            match provider.match_point(number(&case, "latitude"), number(&case, "longitude")).await {
                Ok((latitude, longitude)) => {
                    assert_eq!(json!([latitude, longitude]), case["expected"]["point"], "{}", case["name"]);
                }
                Err(error) => assert_eq!(error.to_string(), error_text(&case), "{}", case["name"]),
            }
            stub.assert_request(&case);
        }
    }

    #[test]
    fn stays_off_unless_enabled() {
        let mut config = Config::new();
        assert!(from_config(&config).is_none());
        config.set("mapMatcher.enable", "true");
        assert!(from_config(&config).is_some());
        config.set("mapMatcher.type", "other");
        assert!(from_config(&config).is_none());
    }
}
