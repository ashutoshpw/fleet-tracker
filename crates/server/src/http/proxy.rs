//! Passes requests on to the web app, so that this host serves Traccar's complete API.

use std::net::SocketAddr;
use std::time::Duration;

use axum::body::Body;
use axum::extract::{ConnectInfo, Request, State};
use axum::http::{HeaderMap, HeaderName, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};

use super::{Failure, WebState};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
/// Longest silence of the web app. Large reports take a while.
const READ_TIMEOUT: Duration = Duration::from_secs(300);

/// Headers that concern one connection only.
const HOP_BY_HOP: [HeaderName; 7] = [
    header::CONNECTION,
    header::PROXY_AUTHENTICATE,
    header::PROXY_AUTHORIZATION,
    header::TE,
    header::TRAILER,
    header::TRANSFER_ENCODING,
    header::UPGRADE,
];

#[derive(Clone)]
pub struct Proxy {
    client: reqwest::Client,
    origin: String,
}

impl Proxy {
    pub fn new(origin: &str) -> Option<Self> {
        let client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(CONNECT_TIMEOUT)
            .read_timeout(READ_TIMEOUT)
            .no_proxy()
            .build();
        match (reqwest::Url::parse(origin), client) {
            (Ok(url), Ok(client)) if matches!(url.scheme(), "http" | "https") => {
                Some(Self { client, origin: origin.to_owned() })
            }
            _ => {
                tracing::error!("FLEET_WEB_ORIGIN is not a web address, other requests get 502");
                None
            }
        }
    }
}

fn remove_hop_by_hop(headers: &mut HeaderMap) {
    let named: Vec<HeaderName> = headers
        .get_all(header::CONNECTION)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(','))
        .filter_map(|name| name.trim().parse().ok())
        .collect();
    for name in named.iter().chain(&HOP_BY_HOP) {
        headers.remove(name);
    }
    headers.remove("keep-alive");
}

/// Tells the web app about the connection that it doesn't see.
fn add_forwarded(headers: &mut HeaderMap, peer: Option<SocketAddr>) {
    if let Some(peer) = peer {
        let address = peer.ip().to_canonical().to_string();
        let earlier = headers.get("x-forwarded-for").and_then(|value| value.to_str().ok());
        let value = earlier.map_or(address.clone(), |earlier| format!("{earlier}, {address}"));
        if let Ok(value) = HeaderValue::try_from(value) {
            headers.insert("x-forwarded-for", value);
        }
    }
    if let Some(host) = headers.get(header::HOST).cloned()
        && !headers.contains_key("x-forwarded-host")
    {
        headers.insert("x-forwarded-host", host);
    }
    if !headers.contains_key("x-forwarded-proto") {
        headers.insert("x-forwarded-proto", HeaderValue::from_static("http"));
    }
}

pub(super) async fn forward(State(state): State<WebState>, request: Request) -> Response {
    let Some(proxy) = &state.proxy else {
        return Failure::new(StatusCode::BAD_GATEWAY, "The web app is not configured (FLEET_WEB_ORIGIN)")
            .into_response();
    };
    let peer = request.extensions().get::<ConnectInfo<SocketAddr>>().map(|info| info.0);
    let (parts, body) = request.into_parts();
    let has_body =
        parts.headers.contains_key(header::CONTENT_LENGTH) || parts.headers.contains_key(header::TRANSFER_ENCODING);
    let mut headers = parts.headers;
    add_forwarded(&mut headers, peer);
    remove_hop_by_hop(&mut headers);
    // The web app is found by its own name, which the client sets.
    headers.remove(header::HOST);

    let path = parts.uri.path_and_query().map_or("/", |path| path.as_str());
    let mut outgoing = proxy.client.request(parts.method, format!("{}{path}", proxy.origin)).headers(headers);
    if has_body {
        outgoing = outgoing.body(reqwest::Body::wrap_stream(body.into_data_stream()));
    }
    match outgoing.send().await {
        Ok(answer) => {
            let mut response = Response::new(Body::empty());
            *response.status_mut() = answer.status();
            *response.headers_mut() = answer.headers().clone();
            remove_hop_by_hop(response.headers_mut());
            *response.body_mut() = Body::from_stream(answer.bytes_stream());
            response
        }
        Err(error) => {
            tracing::warn!("the web app did not answer: {}", error.without_url());
            Failure::new(StatusCode::BAD_GATEWAY, "The web app is not reachable").into_response()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn passes_on_only_what_concerns_the_other_side() {
        let mut headers = HeaderMap::new();
        for (name, value) in [
            ("connection", "keep-alive, X-Private"),
            ("x-private", "1"),
            ("te", "trailers"),
            ("cookie", "a=b"),
            ("host", "fleet-api.test"),
            ("x-forwarded-for", "1.2.3.4"),
        ] {
            headers.insert(HeaderName::from_static(name), HeaderValue::from_static(value));
        }
        add_forwarded(&mut headers, Some("[::ffff:10.0.0.1]:5".parse().unwrap()));
        remove_hop_by_hop(&mut headers);
        assert_eq!(headers["x-forwarded-for"], "1.2.3.4, 10.0.0.1");
        assert_eq!(headers["x-forwarded-host"], "fleet-api.test");
        assert_eq!(headers["cookie"], "a=b");
        assert!(["connection", "x-private", "te"].iter().all(|name| !headers.contains_key(*name)));
    }
}
