use std::time::Duration;

use anyhow::{Result, bail};
use fleet_core::config::Config;
use fleet_core::keys;
use fleet_providers::axiom;
use fleet_server::app::App;
use fleet_server::settings::Settings;
use tokio::signal::unix::{SignalKind, signal};
use tracing_subscriber::layer::SubscriberExt as _;
use tracing_subscriber::util::SubscriberInitExt as _;
use tracing_subscriber::{EnvFilter, Layer as _, fmt};

#[tokio::main]
async fn main() -> Result<()> {
    if std::env::args().nth(1).as_deref() == Some("health") {
        return check_health().await;
    }
    let settings = Settings::load()?;
    let axiom = start_logging(&settings.config);

    let result = run(settings).await;
    if let Err(error) = &result {
        tracing::error!("the server failed: {error:#}");
    }
    if let Some(axiom) = axiom {
        let _ = tokio::time::timeout(Duration::from_secs(5), axiom.flush()).await;
    }
    result
}

async fn run(settings: Settings) -> Result<()> {
    let (mut terminate, mut interrupt) = (signal(SignalKind::terminate())?, signal(SignalKind::interrupt())?);
    let app = tokio::select! {
        app = App::start(settings, fleet_protocols::all()) => app?,
        _ = terminate.recv() => return Ok(()),
        _ = interrupt.recv() => return Ok(()),
    };
    tokio::select! {
        _ = terminate.recv() => {}
        _ = interrupt.recv() => {}
    }
    app.stop().await;
    Ok(())
}

/// Logs to the output, as JSON with `FLEET_LOG_FORMAT=json`, and to Axiom if it's set up.
fn start_logging(config: &Config) -> Option<axiom::AxiomHandle> {
    let level = config.get_string(&keys::LOGGER_LEVEL).unwrap_or_default();
    let level = match level.as_str() {
        "warning" => "warn",
        "trace" | "debug" | "info" | "warn" | "error" | "off" => &level,
        _ => "info",
    };
    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new(format!("{level},hyper=warn,sqlx=warn,rustls=warn")));
    let json = std::env::var("FLEET_LOG_FORMAT").is_ok_and(|format| format == "json");
    let output = if json { fmt::layer().json().boxed() } else { fmt::layer().boxed() };
    let (layer, handle) = axiom::from_config(config, "fleet-server").unzip();
    tracing_subscriber::registry().with(filter).with(output).with(layer).init();
    handle
}

/// `fleet-server health`: succeeds when the server on this machine answers. For Docker.
async fn check_health() -> Result<()> {
    let settings = Settings::load()?;
    let url = format!("http://127.0.0.1:{}/healthz", settings.config.get_i32(&keys::WEB_PORT));
    let client = reqwest::Client::builder().no_proxy().timeout(Duration::from_secs(5)).build()?;
    let answer = client.get(url).send().await?;
    if !answer.status().is_success() {
        bail!("the server answered {}", answer.status());
    }
    Ok(())
}
