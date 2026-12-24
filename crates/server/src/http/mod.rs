//! The HTTP port: live updates, media and calls from the API. Everything else goes on to the web app.

mod auth;
mod internal;
mod media;
mod proxy;

pub use auth::Login;

use std::net::SocketAddr;
use std::sync::Arc;

use anyhow::{Context as _, Result};
use axum::extract::ws::{WebSocketUpgrade, rejection::WebSocketUpgradeRejection};
use axum::extract::{DefaultBodyLimit, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{any, get};
use axum::{Json, Router};
use fleet_core::keys;
use serde::Deserialize;
use serde_json::json;
use tokio::net::TcpListener;
use tokio_util::sync::CancellationToken;
use tokio_util::task::TaskTracker;

use crate::app::Core;
use crate::live;

/// Images and other files that the API passes on.
const MAX_BODY: usize = 64 * 1024 * 1024;

#[derive(Clone)]
pub struct WebState {
    core: Arc<Core>,
    proxy: Option<proxy::Proxy>,
    sockets: TaskTracker,
    stop: CancellationToken,
}

/// An answer in the form that the API expects: `{"error": "message"}`.
pub struct Failure(StatusCode, String);

impl Failure {
    fn new(status: StatusCode, message: impl Into<String>) -> Self {
        Self(status, message.into())
    }
}

impl IntoResponse for Failure {
    fn into_response(self) -> Response {
        (self.0, Json(json!({ "error": self.1 }))).into_response()
    }
}

/// A request that cannot be carried out. Trouble with the database is the server's own fault.
impl From<anyhow::Error> for Failure {
    fn from(error: anyhow::Error) -> Self {
        if error.chain().any(|cause| cause.is::<sqlx::Error>()) {
            tracing::error!("request failed: {error:#}");
            return Self::new(StatusCode::INTERNAL_SERVER_ERROR, "Database error");
        }
        Self::new(StatusCode::BAD_REQUEST, error.to_string())
    }
}

pub fn router(core: Arc<Core>, sockets: TaskTracker, stop: CancellationToken) -> Router {
    let secret = core.settings.internal_secret.as_deref();
    let proxy = core.settings.web_origin.as_deref().and_then(|origin| proxy::Proxy::new(origin, secret));
    let state = WebState { core, proxy, sockets, stop };
    Router::new()
        .route("/healthz", get(async || "OK"))
        .route("/api/socket", get(open_socket))
        .route("/api/media/{unique_id}/{file}", get(media::get_media))
        .route("/api/stream/{device_id}/{channel}/{file}", get(media::get_stream))
        .nest("/internal", internal::router(state.clone()))
        .fallback(any(proxy::forward))
        .layer(DefaultBodyLimit::max(MAX_BODY))
        .with_state(state)
}

/// Opens the port of `web.port` and `web.address`.
pub async fn bind(core: &Core) -> Result<TcpListener> {
    let port = u16::try_from(core.config.get_i32(&keys::WEB_PORT)).context("web.port is not a port")?;
    let address = core.config.get_string(&keys::WEB_ADDRESS).unwrap_or_else(|| "0.0.0.0".to_owned());
    TcpListener::bind((address.as_str(), port)).await.with_context(|| format!("cannot open port {port}"))
}

/// Serves until `stop`, then finishes the requests that are under way.
pub async fn serve(listener: TcpListener, router: Router, stop: CancellationToken) -> Result<()> {
    let service = router.into_make_service_with_connect_info::<SocketAddr>();
    axum::serve(listener, service).with_graceful_shutdown(stop.cancelled_owned()).await?;
    Ok(())
}

#[derive(Deserialize)]
struct SocketQuery {
    token: Option<String>,
}

/// Java `AsyncSocketServlet`. Traccar answers a visitor with an empty 200 and a bad token with 500; here both
/// get 401.
async fn open_socket(
    State(state): State<WebState>,
    Query(query): Query<SocketQuery>,
    headers: HeaderMap,
    upgrade: Result<WebSocketUpgrade, WebSocketUpgradeRejection>,
) -> Response {
    let upgrade = match upgrade {
        Ok(upgrade) => upgrade,
        Err(_) => return StatusCode::METHOD_NOT_ALLOWED.into_response(),
    };
    let login = match state.core.login(&headers, query.token.as_deref()).await {
        Ok(Some(login)) => login,
        Ok(None) => return StatusCode::UNAUTHORIZED.into_response(),
        Err(error) if error.chain().any(|cause| cause.is::<sqlx::Error>()) => {
            return Failure::from(error).into_response();
        }
        Err(error) => {
            tracing::info!("socket refused: {error:#}");
            return StatusCode::UNAUTHORIZED.into_response();
        }
    };
    let (core, stop, sockets) = (state.core, state.stop, state.sockets);
    // Browsers only ever send a few bytes.
    upgrade.max_message_size(64 * 1024).on_upgrade(move |socket| async move {
        // Tracked, so that a shutdown can wait until every browser was told.
        let _ = sockets.spawn(live::serve(core, socket, login, stop)).await;
    })
}
