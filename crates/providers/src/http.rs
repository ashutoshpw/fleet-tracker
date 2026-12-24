//! The HTTP client shared by all providers.

use std::time::Duration;

use anyhow::{Context as _, Result, bail};
use fleet_core::config::Config;
use fleet_core::json::Json;
use fleet_core::keys;
use reqwest::{Client, RequestBuilder, Response};

#[derive(Clone)]
pub struct Http {
    client: Client,
    /// Sends every request here instead, with the real address in a header.
    #[cfg(test)]
    pub stub: Option<std::net::SocketAddr>,
}

impl Http {
    /// Uses Traccar's `client.connectTimeout` and `client.readTimeout`. `None` after logging the reason.
    pub fn new(config: &Config) -> Option<Self> {
        crate::tls::install_provider();
        let timeout = |key| Duration::from_millis(config.get_i64(key).max(1) as u64);
        let client = Client::builder()
            .user_agent(concat!("Fleet/", env!("CARGO_PKG_VERSION")))
            .connect_timeout(timeout(&keys::CLIENT_CONNECT_TIMEOUT))
            .read_timeout(timeout(&keys::CLIENT_READ_TIMEOUT))
            .build();
        match client {
            Ok(client) => Some(Self {
                client,
                #[cfg(test)]
                stub: None,
            }),
            Err(error) => {
                tracing::error!("HTTP client failed to start: {error}");
                None
            }
        }
    }

    pub fn get(&self, url: &str) -> RequestBuilder {
        self.client.get(url)
    }

    pub fn post(&self, url: &str) -> RequestBuilder {
        self.client.post(url)
    }

    /// Errors come without the address, because it may hold a key.
    pub async fn send(&self, request: RequestBuilder) -> Result<Response> {
        #[cfg(test)]
        let request = match self.stub {
            Some(stub) => redirect(&self.client, request, stub)?,
            None => request,
        };
        let response = request.send().await.map_err(reqwest::Error::without_url).context("request failed")?;
        Ok(response)
    }

    /// Sends a request and fails on any status but success.
    pub async fn check(&self, request: RequestBuilder) -> Result<Response> {
        let response = self.send(request).await?;
        if !response.status().is_success() {
            bail!("HTTP code {}", response.status().as_u16());
        }
        Ok(response)
    }

    /// The JSON object in a successful answer.
    pub async fn json(&self, request: RequestBuilder) -> Result<Json> {
        let response = self.check(request).await?;
        let json: Json = response.json().await.map_err(reqwest::Error::without_url).context("unreadable answer")?;
        if !json.is_object() {
            bail!("the answer is not a JSON object");
        }
        Ok(json)
    }
}

#[cfg(test)]
fn redirect(client: &Client, request: RequestBuilder, stub: std::net::SocketAddr) -> Result<RequestBuilder> {
    let mut request = request.build().map_err(reqwest::Error::without_url)?;
    let target = request.url().to_string();
    *request.url_mut() = format!("http://{stub}/").parse()?;
    request.headers_mut().insert("x-target", target.parse()?);
    Ok(RequestBuilder::from_parts(client.clone(), request))
}

/// `Name: value` lines as in `forward.header`. A line without a colon is skipped with a warning.
pub fn parse_headers(lines: Option<String>) -> Vec<(String, String)> {
    let parse = |line: &str| {
        let header = line.split_once(':').map(|(name, value)| (name.trim().to_owned(), value.trim().to_owned()));
        if header.is_none() {
            tracing::warn!("a forwarding header line has no colon and is ignored");
        }
        header
    };
    lines.unwrap_or_default().lines().filter(|line| !line.is_empty()).filter_map(parse).collect()
}
