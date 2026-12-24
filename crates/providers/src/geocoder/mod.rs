// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2012 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

//! Reverse geocoding: an address for a coordinate.

mod address;
mod datum;
mod plus_codes;
mod services;

use std::num::NonZeroUsize;
use std::sync::{Arc, Mutex, PoisonError};

use anyhow::{Result, bail};
use async_trait::async_trait;
use fleet_core::config::Config;
use fleet_core::keys;
use lru::LruCache;

pub use address::{Address, AddressFormat};
use services::Service;

use crate::http::Http;
use crate::java::format_coordinates;

#[async_trait]
pub trait Geocoder: Send + Sync {
    async fn address(&self, latitude: f64, longitude: f64) -> Result<String>;
}

/// Called before each request to a geocoding service, for the server's statistics. Cached answers don't count.
pub type RequestCounter = Arc<dyn Fn() + Send + Sync>;

/// The geocoder of the `geocoder.*` settings.
pub fn from_config(config: &Config, on_request: Option<RequestCounter>) -> Option<Arc<dyn Geocoder>> {
    if !config.get_bool(&keys::GEOCODER_ENABLE) {
        return None;
    }
    let kind = config.get_string(&keys::GEOCODER_TYPE).unwrap_or_default();
    if kind == "pluscodes" {
        return Some(Arc::new(PlusCodes));
    }
    Some(Arc::new(ServiceGeocoder::new(config, &kind, Http::new(config)?, on_request)?))
}

/// Computes a Plus Code. No request, no cache.
struct PlusCodes;

#[async_trait]
impl Geocoder for PlusCodes {
    async fn address(&self, latitude: f64, longitude: f64) -> Result<String> {
        Ok(plus_codes::encode(latitude, longitude))
    }
}

struct ServiceGeocoder {
    http: Http,
    service: Service,
    format: AddressFormat,
    cache: Option<Mutex<LruCache<(u64, u64), String>>>,
    on_request: Option<RequestCounter>,
}

impl ServiceGeocoder {
    fn new(config: &Config, kind: &str, http: Http, on_request: Option<RequestCounter>) -> Option<Self> {
        let service = match Service::new(
            kind,
            config.get_string(&keys::GEOCODER_URL),
            config.get_string(&keys::GEOCODER_KEY),
            config.get_string(&keys::GEOCODER_LANGUAGE),
        ) {
            Ok(service) => service,
            Err(missing) => {
                tracing::warn!("{missing} is not set for geocoder {kind}, addresses are off");
                return None;
            }
        };
        let format = config.get_string(&keys::GEOCODER_FORMAT);
        let cache_size = usize::try_from(config.get_i32(&keys::GEOCODER_CACHE_SIZE)).ok().and_then(NonZeroUsize::new);
        Some(Self {
            http,
            service,
            format: format.map_or_else(AddressFormat::default, |format| AddressFormat::new(&format)),
            // Grows as needed, so a huge limit costs nothing up front.
            cache: cache_size.map(|size| {
                let mut cache = LruCache::unbounded();
                cache.resize(size);
                Mutex::new(cache)
            }),
            on_request,
        })
    }

    fn with_cache<T>(&self, action: impl FnOnce(&mut LruCache<(u64, u64), String>) -> T) -> Option<T> {
        self.cache.as_ref().map(|cache| action(&mut cache.lock().unwrap_or_else(PoisonError::into_inner)))
    }
}

#[async_trait]
impl Geocoder for ServiceGeocoder {
    async fn address(&self, latitude: f64, longitude: f64) -> Result<String> {
        let (latitude, longitude) =
            if self.service.chinese_datum { datum::wgs84_to_gcj02(latitude, longitude) } else { (latitude, longitude) };
        let key = (latitude.to_bits(), longitude.to_bits());
        if let Some(address) = self.with_cache(|cache| cache.get(&key).cloned()).flatten() {
            return Ok(address);
        }
        if let Some(on_request) = &self.on_request {
            on_request();
        }
        let url = format_coordinates(&self.service.template, latitude, longitude);
        let json = self.http.json(self.http.get(&url)).await?;
        let Some(address) = (self.service.parse)(&json)? else {
            bail!("Empty address. Error: {}", (self.service.error)(&json).as_deref().unwrap_or("none given"));
        };
        let address = self.format.format(&address);
        self.with_cache(|cache| cache.put(key, address.clone()));
        Ok(address)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;
    use crate::testing::{Stub, cases, config, number};

    #[tokio::test]
    async fn matches_traccar() {
        for case in cases("geocoders") {
            let stub = Stub::start(&case).await;
            let config = config(&case);
            let kind = config.get_string(&keys::GEOCODER_TYPE).unwrap();
            let geocoder: Arc<dyn Geocoder> = if kind == "pluscodes" {
                from_config(&config, None).unwrap()
            } else {
                Arc::new(ServiceGeocoder::new(&config, &kind, stub.http(&config), None).unwrap())
            };
            let result = geocoder.address(number(&case, "latitude"), number(&case, "longitude")).await;
            assert_eq!(result.ok().as_deref(), case["expected"]["address"].as_str(), "{}", case["name"]);
            stub.assert_request(&case);
        }
    }

    #[tokio::test]
    async fn caches_and_counts_requests() {
        let case = cases("geocoders").into_iter().find(|case| case["name"] == "tencent").unwrap();
        let stub = Stub::start(&case).await;
        let mut config = config(&case);
        config.set("geocoder.cacheSize", "2");
        let requests = Arc::new(AtomicUsize::new(0));
        let counter = requests.clone();
        let on_request: RequestCounter = Arc::new(move || {
            counter.fetch_add(1, Ordering::Relaxed);
        });
        let geocoder = ServiceGeocoder::new(&config, "tencent", stub.http(&config), Some(on_request)).unwrap();
        for (latitude, expected) in [(1.0, 1), (1.0, 1), (2.0, 2), (1.0, 2), (3.0, 3), (1.0, 3), (2.0, 4)] {
            geocoder.address(latitude, 100.0).await.unwrap();
            assert_eq!(requests.load(Ordering::Relaxed), expected);
        }
        assert_eq!(stub.count(), 4);
    }

    #[tokio::test]
    async fn explains_failures_without_the_key() {
        let mut case = cases("geocoders").into_iter().find(|case| case["name"] == "baidu refuses").unwrap();
        let stub = Stub::start(&case).await;
        let config = config(&case);
        let geocoder = ServiceGeocoder::new(&config, "baidu", stub.http(&config), None).unwrap();
        let error = geocoder.address(1.0, 2.0).await.unwrap_err();
        assert_eq!(error.to_string(), "Empty address. Error: APP不存在");
        drop(stub);

        case["config"]["geocoder.key"] = "S3CRET".into();
        let config = crate::testing::config(&case);
        let mut http = Http::new(&config).unwrap();
        http.stub = Some(([127, 0, 0, 1], 1).into());
        let geocoder = ServiceGeocoder::new(&config, "baidu", http, None).unwrap();
        let error = geocoder.address(1.0, 2.0).await.unwrap_err();
        assert!(!format!("{error:?}").contains("S3CRET"), "{error:?}");
    }

    #[test]
    fn stays_off_without_what_it_needs() {
        let build = |values: &[(&str, &str)]| {
            let mut config = Config::new();
            values.iter().for_each(|(key, value)| config.set(key, *value));
            from_config(&config, None).is_some()
        };
        assert!(!build(&[]), "the default service needs a key");
        assert!(build(&[("geocoder.key", "K1")]));
        assert!(!build(&[("geocoder.key", "K1"), ("geocoder.enable", "false")]));
        assert!(!build(&[("geocoder.type", "bingmaps"), ("geocoder.key", "K1")]), "needs an address");
        assert!(!build(&[("geocoder.type", "here")]));
        assert!(build(&[("geocoder.type", "here"), ("geocoder.url", "http://localhost/here")]));
        assert!(build(&[("geocoder.type", "nominatim")]));
    }
}
