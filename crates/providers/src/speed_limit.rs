// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2020 - 2023 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

//! Speed limits of roads, from OpenStreetMap through an Overpass server.

use std::sync::Arc;

use anyhow::{Context as _, Result};
use async_trait::async_trait;
use fleet_core::config::Config;
use fleet_core::json::JsonExt;
use fleet_core::util::units;
use fleet_core::{java, keys};

use crate::http::Http;
use crate::java::format_coordinates;

#[async_trait]
pub trait SpeedLimit: Send + Sync {
    /// In knots.
    async fn speed_limit(&self, latitude: f64, longitude: f64) -> Result<f64>;
}

/// The provider of the `speedLimit.*` settings.
pub fn from_config(config: &Config) -> Option<Arc<dyn SpeedLimit>> {
    if !config.get_bool(&keys::SPEED_LIMIT_ENABLE) {
        return None;
    }
    build(config, Http::new(config)?).map(|provider| Arc::new(provider) as Arc<dyn SpeedLimit>)
}

fn build(config: &Config, http: Http) -> Option<Overpass> {
    let kind = config.get_string_or(&keys::SPEED_LIMIT_TYPE, "overpass");
    if kind != "overpass" {
        tracing::error!("unknown speed limit provider {kind}, speed limits are off");
        return None;
    }
    let Some(url) = config.get_string(&keys::SPEED_LIMIT_URL) else {
        tracing::warn!("speedLimit.url is not set, speed limits are off");
        return None;
    };
    let radius = config.get_i32(&keys::SPEED_LIMIT_ACCURACY);
    let query = format!("[out:json];way[highway][maxspeed](around:{radius},%f,%f);out%%20tags;");
    Some(Overpass { http, template: format!("{url}?data={query}") })
}

struct Overpass {
    http: Http,
    template: String,
}

#[async_trait]
impl SpeedLimit for Overpass {
    async fn speed_limit(&self, latitude: f64, longitude: f64) -> Result<f64> {
        let url = format_coordinates(&self.template, latitude, longitude);
        let json = self.http.json(self.http.get(&url)).await?;
        let way = json.child("elements")?.items().first().context("Not found")?;
        parse_speed(way.child("tags")?.string("maxspeed")?)
    }
}

fn parse_speed(value: &str) -> Result<f64> {
    if let Some(value) = value.strip_suffix(" mph") {
        Ok(units::knots_from_mph(java::parse_double(value)?))
    } else if let Some(value) = value.strip_suffix(" knots") {
        java::parse_double(value)
    } else {
        let digits = !value.is_empty() && value.bytes().all(|b| b.is_ascii_digit());
        let value = digits.then_some(value).context("Parsing failed")?;
        Ok(units::knots_from_kph(java::parse_double(value)?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{Stub, cases, config, error_text, number};

    #[tokio::test]
    async fn matches_traccar() {
        for case in cases("speedLimits") {
            let stub = Stub::start(&case).await;
            let config = config(&case);
            let provider = build(&config, stub.http(&config)).unwrap();
            match provider.speed_limit(number(&case, "latitude"), number(&case, "longitude")).await {
                Ok(limit) => assert_eq!(Some(limit), case["expected"]["speedLimit"].as_f64(), "{}", case["name"]),
                Err(error) => assert_eq!(error.to_string(), error_text(&case), "{}", case["name"]),
            }
            stub.assert_request(&case);
        }
    }

    #[test]
    fn stays_off_without_what_it_needs() {
        let mut config = Config::new();
        assert!(from_config(&config).is_none());
        config.set("speedLimit.enable", "true");
        assert!(from_config(&config).is_none());
        config.set("speedLimit.url", "http://localhost/api/interpreter");
        assert!(from_config(&config).is_some());
        config.set("speedLimit.type", "other");
        assert!(from_config(&config).is_none());
    }
}
