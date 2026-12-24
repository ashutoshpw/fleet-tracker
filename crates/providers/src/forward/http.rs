// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2022 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

//! Forwarding with web requests: a GET with values in the address, or a POST with JSON.

use std::sync::Arc;

use anyhow::{Context as _, Result};
use fleet_core::config::Config;
use fleet_core::date::Date;
use fleet_core::java::double_to_string;
use fleet_core::keys;
use fleet_core::model::Position;
use fleet_core::util::checksum;
use reqwest::RequestBuilder;

use super::retry::Unsendable;
use super::{Delivery, EventData, EventForwarder, PositionData, PositionForwarder};
use crate::http::{Http, parse_headers};
use crate::java::{fixed, to_json, url_encode};

type Headers = Vec<(String, String)>;

fn deliver(http: &Http, request: RequestBuilder) -> Delivery {
    let http = http.clone();
    Box::pin(async move { http.check(request).await.map(|_| ()) })
}

fn failed(error: anyhow::Error) -> Delivery {
    Box::pin(async { Err(error) })
}

fn is_content_type(name: &str) -> bool {
    name.eq_ignore_ascii_case("Content-Type")
}

pub struct PositionUrl {
    http: Http,
    template: String,
    headers: Headers,
}

impl PositionUrl {
    pub fn new(config: &Config, template: String, http: Http) -> Self {
        Self { http, template, headers: parse_headers(config.get_string(&keys::FORWARD_HEADER)) }
    }
}

impl PositionForwarder for PositionUrl {
    fn forward(&self, data: Arc<PositionData>) -> Delivery {
        match format_request(&self.template, &data) {
            Ok(url) => {
                let request = self.http.get(&url);
                deliver(
                    &self.http,
                    self.headers.iter().fold(request, |request, (name, value)| request.header(name, value)),
                )
            }
            Err(error) => failed(error),
        }
    }
}

fn format_request(template: &str, data: &PositionData) -> Result<String> {
    let (position, device) = (&*data.position, &*data.device);
    let time = |date: Option<Date>, name| {
        date.map(|date| date.millis().to_string()).with_context(|| format!("the position has no {name}"))
    };
    let mut request = template
        .replace("{name}", &url_encode(device.name.as_deref().unwrap_or_default()))
        .replace("{uniqueId}", &device.unique_id)
        .replace("{status}", device.status())
        .replace("{deviceId}", &position.device_id.to_string())
        .replace("{protocol}", position.protocol.as_deref().unwrap_or("null"))
        .replace("{deviceTime}", &time(position.device_time, "device time")?)
        .replace("{fixTime}", &time(position.fix_time, "fix time")?)
        .replace("{valid}", &position.valid.to_string())
        .replace("{latitude}", &double_to_string(position.latitude))
        .replace("{longitude}", &double_to_string(position.longitude))
        .replace("{altitude}", &double_to_string(position.altitude))
        .replace("{speed}", &double_to_string(position.speed))
        .replace("{course}", &double_to_string(position.course))
        .replace("{accuracy}", &double_to_string(position.accuracy))
        .replace("{statusCode}", opengts_status(position));
    if let Some(address) = &position.address {
        request = request.replace("{address}", &url_encode(address));
    }
    if request.contains("{attributes}") {
        request = request.replace("{attributes}", &url_encode(&to_json(&position.attributes)?));
    }
    if request.contains("{gprmc}") {
        request = request.replace("{gprmc}", &gprmc(position)?);
    }
    // Traccar's HTTP client refuses an address with a leftover placeholder, such as {address} without an address.
    if let Some((name, _)) = request.split_once('{').and_then(|(_, rest)| rest.split_once('}')) {
        return Err(Unsendable(format!("The template variable '{name}' has no value")).into());
    }
    Ok(request)
}

fn gprmc(position: &Position) -> Result<String> {
    let time = position.fix_time.context("the position has no fix time")?.to_utc();
    let degrees = |value: f64, width: usize, positive, negative| {
        let value: f64 = value;
        let minutes = fixed(value.abs() % 1.0 * 60.0, 4);
        let side = if value < 0.0 { negative } else { positive };
        format!("{:0width$}{minutes:0>7},{side}", value.abs() as i32)
    };
    let sentence = format!(
        "GPRMC,{},A,{},{},{},{},{},,",
        time.format("%H%M%S%.3f"),
        degrees(position.latitude, 2, 'N', 'S'),
        degrees(position.longitude, 3, 'E', 'W'),
        fixed(position.speed, 2),
        fixed(position.course, 2),
        time.format("%d%m%y"),
    );
    Ok(format!("${sentence}{}", checksum::nmea(&sentence)))
}

fn opengts_status(position: &Position) -> &'static str {
    if position.has_attribute(Position::KEY_ALARM) {
        "0xF841" // STATUS_PANIC_ON
    } else if position.speed < 1.0 {
        "0xF020" // STATUS_LOCATION
    } else {
        "0xF11C" // STATUS_MOTION_MOVING
    }
}

pub struct PositionJson {
    http: Http,
    url: String,
    content_type: String,
    headers: Headers,
}

impl PositionJson {
    pub fn new(config: &Config, url: String, http: Http) -> Self {
        let headers = parse_headers(config.get_string(&keys::FORWARD_HEADER));
        let (kinds, headers): (Headers, Headers) = headers.into_iter().partition(|(name, _)| is_content_type(name));
        let content_type = kinds.into_iter().next_back().map(|(_, value)| value);
        Self { http, url, content_type: content_type.unwrap_or_else(|| JSON.to_owned()), headers }
    }
}

const JSON: &str = "application/json";

impl PositionForwarder for PositionJson {
    fn forward(&self, data: Arc<PositionData>) -> Delivery {
        let url = data.url.as_deref().unwrap_or(&self.url);
        // A device with a blank address opts out.
        if url.trim().is_empty() {
            return Box::pin(async { Ok(()) });
        }
        let body = match data.to_json() {
            Ok(body) => body,
            Err(error) => return failed(error),
        };
        let mut request = self.http.post(url).body(body);
        // The headers may hold credentials, so they go only to the address they were configured for.
        if url == self.url {
            request = request.header("Content-Type", &self.content_type);
            request = self.headers.iter().fold(request, |request, (name, value)| request.header(name, value));
        } else {
            request = request.header("Content-Type", JSON);
        }
        deliver(&self.http, request)
    }
}

pub struct EventJson {
    http: Http,
    url: String,
    headers: Headers,
}

impl EventJson {
    pub fn new(config: &Config, url: String, http: Http) -> Self {
        let mut headers = parse_headers(config.get_string(&keys::EVENT_FORWARD_HEADERS));
        headers.retain(|(name, _)| !is_content_type(name));
        Self { http, url, headers }
    }
}

impl EventForwarder for EventJson {
    fn forward(&self, data: EventData) -> Delivery {
        match data.to_json() {
            Ok(body) => {
                let request = self.http.post(&self.url).header("Content-Type", JSON).body(body);
                deliver(
                    &self.http,
                    self.headers.iter().fold(request, |request, (name, value)| request.header(name, value)),
                )
            }
            Err(error) => failed(error),
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::Value;

    use super::*;
    use crate::forward::testing::{event_data, position_data};
    use crate::testing::{Stub, cases, config, error_text};

    #[tokio::test]
    async fn positions_in_the_address_match_traccar() {
        for case in cases("positionForwarders").iter().filter(|case| case["config"]["forward.type"].is_null()) {
            let stub = Stub::start(&serde_json::json!({"response": {}})).await;
            let config = config(case);
            let url = config.get_string(&keys::FORWARD_URL).unwrap();
            let forwarder = PositionUrl::new(&config, url, stub.http(&config));
            let result = forwarder.forward(Arc::new(position_data(case))).await;
            assert_eq!(result.map_or_else(|error| error.to_string(), |_| String::new()), error_text(case));
            stub.assert_request(case);
        }
    }

    #[tokio::test]
    async fn events_match_traccar() {
        for case in cases("eventForwarders") {
            let stub = Stub::start(&serde_json::json!({"response": {}})).await;
            let config = config(&case);
            let url = config.get_string(&keys::EVENT_FORWARD_URL).unwrap();
            EventJson::new(&config, url, stub.http(&config)).forward(event_data(&case)).await.unwrap();
            stub.assert_request(&case);
        }
    }

    #[tokio::test]
    async fn json_positions_use_the_address_of_the_device() {
        let case = cases("positionForwarders").remove(0);
        let mut config = Config::new();
        config.set("forward.header", "Authorization: Bearer x\nContent-Type: application/vnd.fleet+json");
        let send = async |url: Option<&str>| {
            let stub = Stub::start(&serde_json::json!({"response": {}})).await;
            let forwarder = PositionJson::new(&config, "https://one.example.com/".into(), stub.http(&config));
            let data = PositionData { url: url.map(str::to_owned), ..position_data(&case) };
            forwarder.forward(Arc::new(data)).await.unwrap();
            stub.requests()
        };

        for url in [None, Some("https://one.example.com/")] {
            let requests = send(url).await;
            assert_eq!(requests[0].url, "https://one.example.com/");
            assert_eq!(requests[0].headers["authorization"], "Bearer x");
            assert_eq!(requests[0].headers["content-type"], "application/vnd.fleet+json");
            assert_eq!(requests[0].body, case["expected"]["json"].as_str().unwrap());
        }
        let requests = send(Some("https://two.example.com/a")).await;
        assert_eq!(requests[0].url, "https://two.example.com/a");
        assert_eq!(requests[0].headers["content-type"], "application/json");
        assert!(!requests[0].headers.contains_key("authorization"));
        assert!(send(Some(" ")).await.is_empty());
    }

    #[test]
    fn json_matches_traccar_for_every_position() {
        for case in cases("positionForwarders") {
            assert_eq!(Value::from(position_data(&case).to_json().unwrap()), case["expected"]["json"]);
        }
    }
}
