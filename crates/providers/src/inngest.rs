//! Sends events to Inngest, in the cloud or on a server of one's own.

use std::fmt;

use fleet_core::config::Config;
use fleet_core::json::{Json, JsonExt};
use serde::Serialize;
use url::Url;

use crate::http::Http;

/// The fields that Inngest knows. Any type with the same JSON can be sent too.
#[derive(Clone, Debug, Serialize)]
pub struct Event {
    /// Events with the same ID start their functions only once within 24 hours.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    pub name: String,
    pub data: Json,
    /// Milliseconds since 1970. Absent means now.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ts: Option<i64>,
}

#[derive(Debug)]
pub struct InngestError {
    /// Absent when no answer came.
    pub status: Option<u16>,
    pub message: String,
}

impl InngestError {
    /// False when Inngest will refuse the same events every time, so that only a change can help.
    pub fn is_temporary(&self) -> bool {
        self.status.is_none_or(|status| status >= 500 || matches!(status, 408 | 429))
    }
}

impl fmt::Display for InngestError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.status {
            Some(status) => write!(f, "Inngest answered {status}: {}", self.message),
            None => write!(f, "Inngest can't be reached: {}", self.message),
        }
    }
}

impl std::error::Error for InngestError {}

#[derive(Clone)]
pub struct InngestClient {
    http: Http,
    url: String,
}

impl InngestClient {
    /// Reads `INNGEST_EVENT_URL`, `INNGEST_DEV` and `INNGEST_EVENT_KEY`; the first one that is set wins.
    pub fn from_config(config: &Config) -> Option<Self> {
        let url = event_url(config)?;
        if let Err(error) = Url::parse(&url) {
            tracing::error!("the address for Inngest events is not valid: {error}, no events are sent");
            return None;
        }
        Some(Self { http: Http::new(config)?, url })
    }

    /// Sends all events in one request and returns their IDs. Either all are accepted or none.
    pub async fn send<T: Serialize>(&self, events: &[T]) -> Result<Vec<String>, InngestError> {
        if events.is_empty() {
            return Ok(Vec::new());
        }
        let unreachable = |error: anyhow::Error| InngestError { status: None, message: format!("{error:#}") };
        let response = self.http.send(self.http.post(&self.url).json(events)).await.map_err(unreachable)?;
        let status = response.status();
        let text = response.text().await.unwrap_or_default();
        if !status.is_success() {
            return Err(InngestError { status: Some(status.as_u16()), message: text });
        }
        let ids = serde_json::from_str::<Json>(&text).ok().and_then(|json| json.get("ids").cloned());
        Ok(ids.unwrap_or_default().items().iter().filter_map(|id| id.as_str().map(str::to_owned)).collect())
    }
}

fn event_url(config: &Config) -> Option<String> {
    let setting = |name: &str| config.raw(name).map(str::trim).filter(|value| !value.is_empty());
    if let Some(url) = setting("inngest.event.url") {
        return Some(url.to_owned());
    }
    // As in Inngest's libraries: a switch, or the address of the development server.
    match setting("inngest.dev") {
        None | Some("0" | "false") => {}
        Some(server) if server.starts_with("http") => return Some(format!("{}/e/dev", server.trim_end_matches('/'))),
        Some(_) => return Some("http://localhost:8288/e/dev".to_owned()),
    }
    let key = setting("inngest.event.key");
    if key.is_none() {
        tracing::warn!("INNGEST_EVENT_KEY is not set, no events are sent to Inngest");
    }
    key.map(|key| format!("https://inn.gs/e/{key}"))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::testing::Stub;

    fn config(variables: &[(&str, &str)]) -> Config {
        Config::new().with_environment(variables.iter().map(|(name, value)| (name.to_string(), value.to_string())))
    }

    #[test]
    fn picks_the_address() {
        let url = |variables: &[(&str, &str)]| event_url(&config(variables));
        assert_eq!(url(&[]), None);
        assert_eq!(url(&[("INNGEST_EVENT_KEY", "K1")]).unwrap(), "https://inn.gs/e/K1");
        assert_eq!(url(&[("INNGEST_EVENT_KEY", "K1"), ("INNGEST_DEV", "0")]).unwrap(), "https://inn.gs/e/K1");
        assert_eq!(url(&[("INNGEST_EVENT_KEY", "K1"), ("INNGEST_DEV", "1")]).unwrap(), "http://localhost:8288/e/dev");
        assert_eq!(url(&[("INNGEST_DEV", "http://dev:8288/")]).unwrap(), "http://dev:8288/e/dev");
        let own = "http://inngest:8288/e/K2";
        assert_eq!(url(&[("INNGEST_EVENT_URL", own), ("INNGEST_DEV", "1")]).unwrap(), own);
    }

    #[tokio::test]
    async fn sends_events_together() {
        let stub = Stub::start(&json!({"response": {"ids": ["01A", "01B"], "status": 200}})).await;
        let config = config(&[("INNGEST_EVENT_KEY", "K1")]);
        let mut client = InngestClient::from_config(&config).unwrap();
        client.http = stub.http(&config);
        let event = |id: Option<&str>| Event {
            id: id.map(str::to_owned),
            name: "fleet/notification.requested".into(),
            data: json!({"eventId": 5}),
            ts: id.map(|_| 1),
        };
        assert_eq!(client.send(&[event(Some("a")), event(None)]).await.unwrap(), ["01A", "01B"]);
        let request = stub.requests().remove(0);
        assert_eq!((&*request.method, &*request.url), ("POST", "https://inn.gs/e/K1"));
        assert_eq!(request.headers["content-type"], "application/json");
        let name = "fleet/notification.requested";
        let expected = json!([
            {"id": "a", "name": name, "data": {"eventId": 5}, "ts": 1},
            {"name": name, "data": {"eventId": 5}},
        ]);
        assert_eq!(serde_json::from_str::<Json>(&request.body).unwrap(), expected);
        client.send::<Event>(&[]).await.unwrap();
        assert_eq!(stub.count(), 1);
    }

    #[tokio::test]
    async fn tells_temporary_failures_from_lasting_ones() {
        let config = config(&[("INNGEST_EVENT_KEY", "S3CRET")]);
        let mut client = InngestClient::from_config(&config).unwrap();
        for (status, temporary) in [(401, false), (400, false), (429, true), (503, true)] {
            let stub = Stub::start(&json!({"response": {"error": "x"}, "status": status})).await;
            client.http = stub.http(&config);
            let error = client.send(&[json!({"name": "a"})]).await.unwrap_err();
            assert_eq!((error.status, error.is_temporary()), (Some(status), temporary));
        }
        client.http.stub = Some(([127, 0, 0, 1], 1).into());
        let error = client.send(&[json!({"name": "a"})]).await.unwrap_err();
        assert!(error.is_temporary() && error.status.is_none());
        assert!(!format!("{error:?} {error}").contains("S3CRET"));
    }
}
