//! Calls from the API, see "Between the API and the Rust server" in `architecture.md`.

use axum::body::Bytes;
use axum::extract::{FromRequest, Path, Query, Request, State};
use axum::http::{StatusCode, header};
use axum::middleware::{Next, from_fn_with_state};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use fleet_core::keys;
use fleet_core::model::Command;
use fleet_processing::directory::Directory as _;
use fleet_processing::model::{Attribute, Device, DeviceAccumulators, Event};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use super::auth::same_secret;
use super::media::{send_file, send_stream};
use super::{Failure, WebState};
use crate::app::Core;
use crate::commands::{TYPES, supported};
use crate::stats::Report;

pub(super) fn router(state: WebState) -> Router<WebState> {
    Router::new()
        .route("/health", get(health))
        .route("/commands/send", post(send_command))
        .route("/commands/types", get(command_types))
        .route("/protocols", get(protocols))
        .route("/attributes/test", post(test_attribute))
        .route("/geocode", get(geocode))
        .route("/devices/{id}/accumulators", post(set_accumulators))
        .route("/media/{unique_id}/{file}", put(put_media).get(get_media))
        .route("/stream/{device_id}/{channel}/{file}", get(get_stream))
        .route("/socket/events", post(push_event))
        .route("/users/{id}/disconnect", post(disconnect_user))
        .route("/statistics", get(statistics))
        .fallback(async || StatusCode::NOT_FOUND)
        .layer(from_fn_with_state(state, check_secret))
}

/// Without a secret nobody can call these, rather than everybody.
async fn check_secret(State(state): State<WebState>, request: Request, next: Next) -> Response {
    let Some(secret) = &state.core.settings.internal_secret else {
        return Failure::new(StatusCode::UNAUTHORIZED, "FLEET_INTERNAL_SECRET is not set").into_response();
    };
    let given = request.headers().get(header::AUTHORIZATION).and_then(|value| value.to_str().ok());
    match given.and_then(|value| value.strip_prefix("Bearer ")) {
        Some(given) if same_secret(given, secret) => next.run(request).await,
        _ => Failure::new(StatusCode::UNAUTHORIZED, "Unauthorized").into_response(),
    }
}

type Answer<T> = Result<T, Failure>;

/// A JSON body whose mistakes are answered in the form that the API can read.
struct Body<T>(T);

impl<T: DeserializeOwned, S: Send + Sync> FromRequest<S> for Body<T> {
    type Rejection = Failure;

    async fn from_request(request: Request, state: &S) -> Result<Self, Failure> {
        let body = Json::<T>::from_request(request, state).await;
        body.map(|Json(value)| Self(value)).map_err(|error| Failure::new(StatusCode::BAD_REQUEST, error.body_text()))
    }
}

async fn health(State(state): State<WebState>) -> Json<Value> {
    let core = &state.core;
    Json(json!({
        "status": "ok",
        "version": env!("CARGO_PKG_VERSION"),
        "connections": core.sessions.connections(),
        "browsers": core.hub.connected(),
        "positionsInFlight": core.ingest.in_flight(),
    }))
}

async fn send_command(State(state): State<WebState>, Body(command): Body<Command>) -> Answer<Json<Value>> {
    Ok(Json(match state.core.send_command(command).await? {
        Some(command) => json!({ "queued": true, "command": command }),
        None => json!({ "queued": false }),
    }))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", default)]
#[derive(Default)]
struct TypesQuery {
    device_id: i64,
    text_channel: bool,
}

async fn command_types(State(state): State<WebState>, Query(query): Query<TypesQuery>) -> Answer<Json<Value>> {
    let types = match query.device_id {
        0 => TYPES.to_vec(),
        id => state.core.command_types(id, query.text_channel).await?,
    };
    Ok(Json(types.into_iter().map(|kind| json!({ "type": kind })).collect()))
}

async fn protocols(State(state): State<WebState>) -> Json<Value> {
    let core = &state.core;
    let mut protocols: Vec<_> = core.protocols.values().collect();
    protocols.sort_by_key(|protocol| protocol.name);
    let describe = |protocol: &std::sync::Arc<fleet_core::pipeline::Protocol>| {
        json!({
            "name": protocol.name,
            "port": core.config.protocol_port(protocol.name),
            "dataCommands": supported(protocol, false),
            "textCommands": supported(protocol, true),
        })
    };
    Json(protocols.into_iter().map(describe).collect())
}

#[derive(Deserialize)]
struct DeviceQuery {
    #[serde(rename = "deviceId")]
    device_id: i64,
}

async fn test_attribute(
    State(state): State<WebState>,
    Query(query): Query<DeviceQuery>,
    Body(attribute): Body<Attribute>,
) -> Answer<Json<Value>> {
    let core = &state.core;
    core.cache.load_history(query.device_id).await?;
    let position = core.cache.last_position(query.device_id);
    let position = position.ok_or_else(|| Failure::new(StatusCode::BAD_REQUEST, "The device has no position"))?;
    let result = core.processor.computed_attributes().test(&attribute, &position, &*core.cache)?;
    Ok(Json(json!({ "result": result })))
}

#[derive(Deserialize)]
struct Coordinates {
    latitude: f64,
    longitude: f64,
}

async fn geocode(State(state): State<WebState>, Query(query): Query<Coordinates>) -> Answer<Json<Value>> {
    let lookups = &state.core.lookups;
    if !lookups.available().geocoder {
        return Err(Failure::new(StatusCode::BAD_REQUEST, "Reverse geocoding is not enabled"));
    }
    let address = lookups.address(query.latitude, query.longitude).await?;
    Ok(Json(json!({ "address": address })))
}

async fn set_accumulators(
    State(state): State<WebState>,
    Path(id): Path<i64>,
    Body(values): Body<DeviceAccumulators>,
) -> Answer<StatusCode> {
    state.core.update_accumulators(DeviceAccumulators { device_id: id, ..values }).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// The tenant that has the files of a device, which may be too new for the cache.
async fn media_tenant(core: &Core, unique_id: &str) -> Answer<i64> {
    let entry = match core.cache.find_device(unique_id) {
        Some(entry) => Some(entry),
        None => core.cache.fetch_device(&core.pool, unique_id).await?,
    };
    entry.map(|entry| entry.tenant).ok_or_else(|| Failure::new(StatusCode::NOT_FOUND, "Unknown device"))
}

async fn put_media(
    State(state): State<WebState>,
    Path((unique_id, file)): Path<(String, String)>,
    content: Bytes,
) -> Answer<StatusCode> {
    Device::check_unique_id(&unique_id)?;
    let limit = state.core.config.get_i32(&keys::MEDIA_BUFFER_SIZE);
    if content.len() > usize::try_from(limit).unwrap_or(0) {
        return Err(Failure::new(StatusCode::PAYLOAD_TOO_LARGE, "The file is too large"));
    }
    let core = state.core;
    let tenant = media_tenant(&core, &unique_id).await?;
    let written = tokio::task::spawn_blocking(move || core.media.write(tenant, &unique_id, &file, &content)).await;
    written.map_err(|error| Failure::new(StatusCode::INTERNAL_SERVER_ERROR, error.to_string()))??;
    Ok(StatusCode::NO_CONTENT)
}

/// Without a check of the user, which the API has done.
async fn get_media(
    State(state): State<WebState>,
    Path((unique_id, file)): Path<(String, String)>,
    request: Request,
) -> Answer<Response> {
    let tenant = media_tenant(&state.core, &unique_id).await?;
    Ok(send_file(&state.core, tenant, &unique_id, &file, request).await)
}

async fn get_stream(
    State(state): State<WebState>,
    Path((device_id, channel, file)): Path<(i64, i32, String)>,
) -> Response {
    send_stream(&state.core, device_id, channel, &file)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PushedEvent {
    user_ids: Vec<i64>,
    event: Event,
}

async fn push_event(State(state): State<WebState>, Body(pushed): Body<PushedEvent>) -> StatusCode {
    for user in pushed.user_ids {
        state.core.hub.send_event(user, &pushed.event);
    }
    StatusCode::NO_CONTENT
}

async fn disconnect_user(State(state): State<WebState>, Path(id): Path<i64>) -> StatusCode {
    state.core.hub.disconnect(id);
    StatusCode::NO_CONTENT
}

async fn statistics(State(state): State<WebState>) -> Json<Report> {
    Json(state.core.statistics.collect())
}
