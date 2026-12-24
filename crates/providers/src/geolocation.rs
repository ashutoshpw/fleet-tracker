// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2015 - 2022 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

//! A location from the cell towers and Wi-Fi networks a device sees.

use std::sync::Arc;

use anyhow::{Context as _, Result, bail};
use async_trait::async_trait;
use fleet_core::config::Config;
use fleet_core::json::JsonExt;
use fleet_core::keys;
use fleet_core::model::{CellTower, Network};
use fleet_processing::Location;
use serde_json::{Map, Value, json};

use crate::http::Http;
use crate::java::to_json;

#[async_trait]
pub trait Geolocation: Send + Sync {
    async fn locate(&self, network: &Network) -> Result<Location>;
}

/// The provider of the `geolocation.*` settings.
pub fn from_config(config: &Config) -> Option<Arc<dyn Geolocation>> {
    if !config.get_bool(&keys::GEOLOCATION_ENABLE) {
        return None;
    }
    build(config, Http::new(config)?).map(|provider| Arc::new(provider) as Arc<dyn Geolocation>)
}

fn build(config: &Config, http: Http) -> Option<Provider> {
    let kind = config.get_string_or(&keys::GEOLOCATION_TYPE, "google");
    let url = config.get_string(&keys::GEOLOCATION_URL);
    let Some(key) = config.get_string(&keys::GEOLOCATION_KEY) else {
        tracing::warn!("geolocation.key is not set, geolocation is off");
        return None;
    };
    let needed_url = |url: Option<String>| {
        if url.is_none() {
            tracing::warn!("geolocation.url is not set for provider {kind}, geolocation is off");
        }
        url
    };
    let service = match &*kind {
        "opencellid" => {
            let base = url.unwrap_or_else(|| "http://opencellid.org/cell/get".to_owned());
            Service::OpenCellId { base, key }
        }
        "unwired" => Service::Unwired { url: needed_url(url)?, key },
        "universal" => Service::Universal { url: format!("{}?key={key}", needed_url(url)?) },
        _ => Service::Universal { url: format!("https://www.googleapis.com/geolocation/v1/geolocate?key={key}") },
    };
    Some(Provider { http, service })
}

struct Provider {
    http: Http,
    service: Service,
}

enum Service {
    /// Google's interface, which several services copy.
    Universal {
        url: String,
    },
    OpenCellId {
        base: String,
        key: String,
    },
    Unwired {
        url: String,
        key: String,
    },
}

#[async_trait]
impl Geolocation for Provider {
    async fn locate(&self, network: &Network) -> Result<Location> {
        match &self.service {
            Service::Universal { url } => self.universal(url, network).await,
            Service::OpenCellId { base, key } => self.open_cell_id(base, key, network).await,
            Service::Unwired { url, key } => self.unwired(url, key, network).await,
        }
    }
}

impl Provider {
    async fn post(&self, url: &str, body: String) -> Result<Value> {
        self.http.json(self.http.post(url).header("Content-Type", "application/json").body(body)).await
    }

    async fn universal(&self, url: &str, network: &Network) -> Result<Location> {
        let json = self.post(url, to_json(network)?).await?;
        if let Some(error) = json.get("error") {
            bail!("{}", error.string("message")?);
        }
        let location = json.child("location")?;
        Ok(Location {
            latitude: location.f64("lat")?,
            longitude: location.f64("lng")?,
            accuracy: json.f64("accuracy")?,
        })
    }

    async fn open_cell_id(&self, base: &str, key: &str, network: &Network) -> Result<Location> {
        let tower = network.cell_towers.as_ref().and_then(|towers| towers.first()).context("No network information")?;
        let number = |value: Option<i64>| value.map_or_else(|| "null".to_owned(), |value| value.to_string());
        let url = format!(
            "{base}?format=json&mcc={}&mnc={}&lac={}&cellid={}&key={key}",
            number(tower.mobile_country_code.map(i64::from)),
            number(tower.mobile_network_code.map(i64::from)),
            number(tower.location_area_code.map(i64::from)),
            number(tower.cell_id),
        );
        let json = self.http.json(self.http.get(&url)).await?;
        if json.has("lat") && json.has("lon") {
            return Ok(Location { latitude: json.f64("lat")?, longitude: json.f64("lon")?, accuracy: 0.0 });
        }
        match (json.has("error"), json.has("code")) {
            (true, true) => bail!("{} ({})", json.string("error")?, json.i32("code")?),
            (true, false) => bail!("{}", json.string("error")?),
            _ => bail!("Coordinates are missing"),
        }
    }

    async fn unwired(&self, url: &str, key: &str, network: &Network) -> Result<Location> {
        let json = self.post(url, to_json(&unwired_request(network, key))?).await?;
        if json.string("status")? == "error" {
            bail!("{}", json.string("message")?);
        }
        Ok(Location { latitude: json.f64("lat")?, longitude: json.f64("lon")?, accuracy: json.f64("accuracy")? })
    }
}

fn unwired_request(network: &Network, key: &str) -> Value {
    let tower = |tower: &CellTower| {
        without_nulls(json!({
            "signalStrength": tower.signal_strength,
            "radio": tower.radio_type,
            "cid": tower.cell_id,
            "lac": tower.location_area_code,
            "mcc": tower.mobile_country_code,
            "mnc": tower.mobile_network_code,
        }))
    };
    let towers = network.cell_towers.as_ref().map(|towers| towers.iter().map(tower).collect::<Vec<_>>());
    let points = network.wifi_access_points.as_ref().map(|points| {
        let point = points.iter().map(|point| {
            without_nulls(json!({
                "channel": point.channel,
                "bssid": point.mac_address,
                "signal": point.signal_strength,
            }))
        });
        point.collect::<Vec<_>>()
    });
    without_nulls(json!({
        "mcc": network.home_mobile_country_code,
        "mnc": network.home_mobile_network_code,
        "radio": network.radio_type,
        "cells": towers,
        "wifi": points,
        "token": key,
    }))
}

fn without_nulls(value: Value) -> Value {
    match value {
        Value::Object(fields) => {
            Value::Object(fields.into_iter().filter(|(_, value)| !value.is_null()).collect::<Map<_, _>>())
        }
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{Stub, cases, config, error_text};

    #[tokio::test]
    async fn matches_traccar() {
        for case in cases("geolocation") {
            let stub = Stub::start(&case).await;
            let config = config(&case);
            let provider = build(&config, stub.http(&config)).unwrap();
            let network: Network = serde_json::from_value(case["network"].clone()).unwrap();
            match provider.locate(&network).await {
                Ok(location) => {
                    let actual = json!([location.latitude, location.longitude, location.accuracy]);
                    assert_eq!(actual, case["expected"]["location"], "{}", case["name"]);
                }
                Err(error) => assert_eq!(error.to_string(), error_text(&case), "{}", case["name"]),
            }
            stub.assert_request(&case);
        }
    }

    #[test]
    fn stays_off_without_what_it_needs() {
        let build = |values: &[(&str, &str)]| {
            let mut config = Config::new();
            values.iter().for_each(|(key, value)| config.set(key, *value));
            from_config(&config).is_some()
        };
        assert!(!build(&[("geolocation.key", "K1")]));
        assert!(!build(&[("geolocation.enable", "true")]));
        assert!(build(&[("geolocation.enable", "true"), ("geolocation.key", "K1")]));
        let unwired = [("geolocation.enable", "true"), ("geolocation.type", "unwired"), ("geolocation.key", "K1")];
        assert!(!build(&unwired));
    }
}
