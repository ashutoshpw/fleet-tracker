// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2018 - 2026 Anton Tananaev (anton@traccar.org),
// Copyright 2018 Andrey Kunitsyn (andrey@traccar.org), Apache License 2.0. Modified: rewritten in Rust.

//! Files and live video of devices, for people who may see them.

use anyhow::Result;
use axum::extract::{Path, Request, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use tower::ServiceExt as _;
use tower_http::services::ServeFile;

use super::{WebState, proxy};
use crate::app::Core;
use crate::http::Login;

const PLAYLIST_TYPE: &str = "application/vnd.apple.mpegurl";
const SEGMENT_TYPE: &str = "video/mp2t";

/// Signing in with a password is the API's business. It asks this server for the file afterwards.
fn has_password(request: &Request) -> bool {
    let header = request.headers().get(header::AUTHORIZATION).and_then(|value| value.to_str().ok());
    header.is_some_and(|value| value.get(..6).is_some_and(|scheme| scheme.eq_ignore_ascii_case("basic ")))
}

async fn login(core: &Core, headers: &HeaderMap) -> Result<Login, StatusCode> {
    match core.login(headers, None).await {
        Ok(Some(login)) => {
            core.statistics.request(login.tenant, login.user_id);
            Ok(login)
        }
        Ok(None) => Err(StatusCode::UNAUTHORIZED),
        Err(error) if error.chain().any(|cause| cause.is::<sqlx::Error>()) => {
            tracing::error!("request failed: {error:#}");
            Err(StatusCode::INTERNAL_SERVER_ERROR)
        }
        Err(_) => Err(StatusCode::FORBIDDEN),
    }
}

/// Java `MediaFilter`.
pub(super) async fn get_media(
    state: State<WebState>,
    Path((unique_id, file)): Path<(String, String)>,
    request: Request,
) -> Response {
    if has_password(&request) {
        return proxy::forward(state, request).await;
    }
    let core = &state.core;
    let headers = request.headers().clone();
    let mut response = match login(core, &headers).await {
        Err(status) => status.into_response(),
        Ok(login) => match core.cache.find_device(&unique_id) {
            Some(device) if core.may_see_device(&login, device.id) => {
                send_file(core, device.tenant, &unique_id, &file, request).await
            }
            _ => StatusCode::FORBIDDEN.into_response(),
        },
    };
    // Devices send these files, so a browser must not run anything inside them.
    response.headers_mut().insert(header::CONTENT_SECURITY_POLICY, HeaderValue::from_static("sandbox"));
    response
}

/// Sends a file, or the part of it that the request asks for.
pub(super) async fn send_file(core: &Core, tenant: i64, unique_id: &str, file: &str, request: Request) -> Response {
    let Ok(path) = core.media.path(tenant, unique_id, file) else { return StatusCode::NOT_FOUND.into_response() };
    match ServeFile::new(path).oneshot(request).await {
        Ok(response) => response.into_response(),
        Err(never) => match never {},
    }
}

pub(super) async fn get_stream(
    state: State<WebState>,
    Path((device_id, channel, file)): Path<(i64, i32, String)>,
    request: Request,
) -> Response {
    if has_password(&request) {
        return proxy::forward(state, request).await;
    }
    let headers = request.headers().clone();
    match login(&state.core, &headers).await {
        Err(status) => status.into_response(),
        Ok(login) if state.core.may_see_device(&login, device_id) => {
            send_stream(&state.core, device_id, channel, &file)
        }
        Ok(_) => StatusCode::FORBIDDEN.into_response(),
    }
}

/// `live.m3u8`, or a segment such as `12.ts`.
pub(super) fn send_stream(core: &Core, device_id: i64, channel: i32, file: &str) -> Response {
    let no_store = (header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    if file == "live.m3u8" {
        let kind = (header::CONTENT_TYPE, HeaderValue::from_static(PLAYLIST_TYPE));
        return ([kind, no_store], core.videos.playlist(device_id, channel)).into_response();
    }
    let index = file.strip_suffix(".ts").and_then(|index| index.parse().ok());
    match index.and_then(|index| core.videos.segment(device_id, channel, index)) {
        Some(data) => {
            let kind = (header::CONTENT_TYPE, HeaderValue::from_static(SEGMENT_TYPE));
            ([kind, no_store], axum::body::Bytes::from_owner(data)).into_response()
        }
        None => StatusCode::NOT_FOUND.into_response(),
    }
}
