//! Fleet's device server: receives positions, processes and stores them, and shows them to browsers.
//! `README.md` describes its parts.

pub mod app;
mod blocking;
mod cache;
mod commands;
mod db;
mod forward;
mod gateway;
mod http;
mod ingest;
mod live;
mod media;
mod notify;
mod services;
mod sessions;
pub mod settings;
mod stats;
mod video;
