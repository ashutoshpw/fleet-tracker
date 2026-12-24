//! Ships log lines to Axiom. Lines go out exactly as they were logged, so never log secrets.

use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use chrono::{SecondsFormat, Utc};
use fleet_core::config::Config;
use fleet_core::json::Json;
use serde_json::{Map, json};
use tokio::sync::{mpsc, oneshot};
use tokio::time::{Instant, sleep, timeout_at};
use tracing::field::{Field, Visit};
use tracing::span::{Attributes, Id, Record};
use tracing::{Event, Subscriber};
use tracing_subscriber::Layer;
use tracing_subscriber::layer::Context;
use tracing_subscriber::registry::LookupSpan;

use crate::http::Http;

const QUEUE: usize = 10_000;
const BATCH: usize = 1000;
const INTERVAL: Duration = Duration::from_secs(2);
const ATTEMPTS: u32 = 4;
/// Libraries under the HTTP client. Shipping their lines would create new ones without end.
const OWN_TARGETS: [&str; 6] = ["hyper", "h2", "reqwest", "rustls", "tower_http", module_path!()];

type Fields = Map<String, Json>;

enum Item {
    Line(Fields),
    Flush(oneshot::Sender<()>),
}

/// A layer for `tracing_subscriber`. It never blocks: when the queue is full, lines are dropped and counted.
pub struct AxiomLayer {
    sender: mpsc::Sender<Item>,
    service: &'static str,
    dropped: Arc<AtomicU64>,
}

#[derive(Clone)]
pub struct AxiomHandle {
    sender: mpsc::Sender<Item>,
    dropped: Arc<AtomicU64>,
}

impl AxiomHandle {
    /// Sends everything logged so far. Await it before the program ends, with a time limit of your choice.
    pub async fn flush(&self) {
        let (done, wait) = oneshot::channel();
        if self.sender.send(Item::Flush(done)).await.is_ok() {
            let _ = wait.await;
        }
    }

    /// Lines lost so far, because the queue was full or Axiom didn't accept them.
    pub fn dropped(&self) -> u64 {
        self.dropped.load(Ordering::Relaxed)
    }
}

/// Reads `AXIOM_TOKEN`, `AXIOM_DATASET` and `AXIOM_URL`. `service` marks the lines, for example `fleet-server`.
/// Call it inside a tokio runtime.
pub fn from_config(config: &Config, service: &'static str) -> Option<(AxiomLayer, AxiomHandle)> {
    let token = config.raw("axiom.token").filter(|value| !value.is_empty())?;
    let dataset = config.raw("axiom.dataset").filter(|value| !value.is_empty())?;
    let base = config.raw("axiom.url").filter(|value| !value.is_empty()).unwrap_or("https://api.axiom.co");
    let shipper = Shipper {
        http: Http::new(config)?,
        url: format!("{}/v1/datasets/{dataset}/ingest", base.trim_end_matches('/')),
        token: token.to_owned(),
        dropped: Arc::default(),
        service,
    };
    Some(start(shipper, QUEUE))
}

fn start(shipper: Shipper, queue: usize) -> (AxiomLayer, AxiomHandle) {
    let (sender, receiver) = mpsc::channel(queue);
    let handle = AxiomHandle { sender: sender.clone(), dropped: shipper.dropped.clone() };
    let layer = AxiomLayer { sender, service: shipper.service, dropped: shipper.dropped.clone() };
    tokio::spawn(shipper.run(receiver));
    (layer, handle)
}

struct Shipper {
    http: Http,
    url: String,
    token: String,
    dropped: Arc<AtomicU64>,
    service: &'static str,
}

impl Shipper {
    async fn run(self, mut receiver: mpsc::Receiver<Item>) {
        let mut reported = 0;
        let mut closed = false;
        while !closed {
            let Some(first) = receiver.recv().await else { return };
            let deadline = Instant::now() + INTERVAL;
            let mut lines = Vec::new();
            let mut flushed = None;
            let mut next = Some(first);
            loop {
                match next {
                    Some(Item::Line(line)) => lines.push(Json::Object(line)),
                    Some(Item::Flush(done)) => {
                        flushed = Some(done);
                        break;
                    }
                    None => {
                        closed = true;
                        break;
                    }
                }
                if lines.len() >= BATCH {
                    break;
                }
                next = match timeout_at(deadline, receiver.recv()).await {
                    Ok(next) => next,
                    Err(_) => break,
                };
            }
            let dropped = self.dropped.load(Ordering::Relaxed);
            if dropped > reported {
                lines.push(json!({
                    "_time": now(), "level": "warn", "service": self.service,
                    "message": "log lines were dropped", "dropped": dropped - reported,
                }));
                reported = dropped;
            }
            if !lines.is_empty() {
                self.ship(&lines).await;
            }
            if let Some(done) = flushed {
                let _ = done.send(());
            }
        }
    }

    async fn ship(&self, lines: &[Json]) {
        let mut problem = String::new();
        for attempt in 0..ATTEMPTS {
            if attempt > 0 {
                sleep(Duration::from_millis(250 << (2 * attempt))).await;
            }
            match self.http.send(self.http.post(&self.url).bearer_auth(&self.token).json(lines)).await {
                Ok(response) if response.status().is_success() => return,
                Ok(response) => {
                    problem = format!("Axiom answered {}", response.status().as_u16());
                    if response.status().is_client_error() && response.status().as_u16() != 429 {
                        break;
                    }
                }
                Err(error) => problem = format!("Axiom can't be reached: {error:#}"),
            }
        }
        self.dropped.fetch_add(lines.len() as u64, Ordering::Relaxed);
        // This target isn't shipped, so the line reaches only the other outputs.
        tracing::warn!("{problem}, {} log lines are lost", lines.len());
    }
}

fn now() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true)
}

struct Collect<'a>(&'a mut Fields);

impl Collect<'_> {
    fn put(&mut self, field: &Field, value: impl Into<Json>) {
        self.0.insert(field.name().to_owned(), value.into());
    }
}

impl Visit for Collect<'_> {
    fn record_f64(&mut self, field: &Field, value: f64) {
        self.put(field, value);
    }

    fn record_i64(&mut self, field: &Field, value: i64) {
        self.put(field, value);
    }

    fn record_u64(&mut self, field: &Field, value: u64) {
        self.put(field, value);
    }

    fn record_bool(&mut self, field: &Field, value: bool) {
        self.put(field, value);
    }

    fn record_str(&mut self, field: &Field, value: &str) {
        self.put(field, value);
    }

    fn record_debug(&mut self, field: &Field, value: &dyn fmt::Debug) {
        self.put(field, format!("{value:?}"));
    }
}

/// Fields of a span, kept until it closes.
struct SpanFields(Fields);

impl<S: Subscriber + for<'a> LookupSpan<'a>> Layer<S> for AxiomLayer {
    fn on_new_span(&self, attributes: &Attributes<'_>, id: &Id, context: Context<'_, S>) {
        if let Some(span) = context.span(id) {
            let mut fields = Fields::new();
            attributes.record(&mut Collect(&mut fields));
            span.extensions_mut().insert(SpanFields(fields));
        }
    }

    fn on_record(&self, id: &Id, values: &Record<'_>, context: Context<'_, S>) {
        if let Some(span) = context.span(id)
            && let Some(SpanFields(fields)) = span.extensions_mut().get_mut()
        {
            values.record(&mut Collect(fields));
        }
    }

    fn on_event(&self, event: &Event<'_>, context: Context<'_, S>) {
        let metadata = event.metadata();
        let target = metadata.target();
        let own =
            |name: &&str| target.strip_prefix(*name).is_some_and(|rest| rest.is_empty() || rest.starts_with("::"));
        if OWN_TARGETS.iter().any(own) {
            return;
        }
        let mut line = Fields::new();
        for span in context.event_scope(event).into_iter().flat_map(|scope| scope.from_root()) {
            if let Some(SpanFields(fields)) = span.extensions().get() {
                line.extend(fields.clone());
            }
        }
        event.record(&mut Collect(&mut line));
        line.insert("_time".to_owned(), now().into());
        line.insert("level".to_owned(), metadata.level().as_str().to_lowercase().into());
        line.insert("service".to_owned(), self.service.into());
        line.insert("target".to_owned(), target.into());
        if self.sender.try_send(Item::Line(line)).is_err() {
            self.dropped.fetch_add(1, Ordering::Relaxed);
        }
    }
}

#[cfg(test)]
mod tests {
    use tracing_subscriber::layer::SubscriberExt;

    use super::*;
    use crate::testing::Stub;

    fn shipper(stub: &Stub) -> Shipper {
        let config = Config::new();
        Shipper {
            http: stub.http(&config),
            url: "https://api.axiom.co/v1/datasets/fleet/ingest".into(),
            token: "T1".into(),
            dropped: Arc::default(),
            service: "fleet-server",
        }
    }

    fn lines(stub: &Stub, request: usize) -> Vec<Json> {
        serde_json::from_str(&stub.requests()[request].body).unwrap()
    }

    #[tokio::test]
    async fn ships_lines_with_the_fields_of_their_spans() {
        let stub = Stub::start(&json!({"response": {"ingested": 1}})).await;
        let (layer, handle) = start(shipper(&stub), 10);
        tracing::subscriber::with_default(tracing_subscriber::registry().with(layer), || {
            let span = tracing::info_span!(target: "gateway", "device", device = 7, protocol = tracing::field::Empty);
            let _entered = span.enter();
            span.record("protocol", "gt06");
            tracing::warn!(target: "gateway", speed = 1.5, valid = true, name = ?Some(1), level = "x", "bad {}", "fix");
            tracing::error!(target: "hyper::client", "not shipped");
            tracing::error!(target: "hyperion", "shipped");
        });
        handle.flush().await;

        let request = stub.requests().remove(0);
        assert_eq!(request.url, "https://api.axiom.co/v1/datasets/fleet/ingest");
        assert_eq!(request.headers["authorization"], "Bearer T1");
        let mut lines = lines(&stub, 0);
        assert_eq!(lines.len(), 2);
        let time = lines[0].as_object_mut().unwrap().remove("_time").unwrap();
        assert!(chrono::DateTime::parse_from_rfc3339(time.as_str().unwrap()).is_ok());
        let expected = json!({
            "device": 7, "protocol": "gt06", "speed": 1.5, "valid": true, "name": "Some(1)", "message": "bad fix",
            "level": "warn", "service": "fleet-server", "target": "gateway",
        });
        assert_eq!(lines[0], expected);
        assert_eq!(lines[1]["target"], "hyperion");
        assert_eq!(handle.dropped(), 0);
    }

    #[tokio::test]
    async fn drops_and_reports_what_does_not_fit() {
        let stub = Stub::start(&json!({"response": {}})).await;
        let (layer, handle) = start(shipper(&stub), 3);
        // The shipper can't run before this task waits.
        tracing::subscriber::with_default(tracing_subscriber::registry().with(layer), || {
            (0..5).for_each(|n| tracing::info!(target: "gateway", n));
        });
        assert_eq!(handle.dropped(), 2);
        handle.flush().await;
        let lines = lines(&stub, 0);
        assert_eq!(lines.len(), 4);
        assert_eq!(lines[3]["dropped"], 2);
    }

    #[tokio::test]
    async fn tries_again_and_gives_up_on_a_refusal() {
        for (statuses, attempts, dropped) in [(vec![503, 429, 200], 3, 0), (vec![403], 1, 1)] {
            let stub = Stub::with_statuses("{}", statuses).await;
            let mut shipper = shipper(&stub);
            shipper.service = "x";
            let (layer, handle) = start(shipper, 3);
            tracing::subscriber::with_default(
                tracing_subscriber::registry().with(layer),
                || tracing::info!(target: "gateway", "a"),
            );
            handle.flush().await;
            assert_eq!((stub.count(), handle.dropped()), (attempts, dropped));
        }
    }

    #[tokio::test]
    async fn needs_a_token_and_a_dataset() {
        let build = |names: &[&str]| {
            let variables = names.iter().map(|name| (name.to_string(), "x".to_string()));
            from_config(&Config::new().with_environment(variables), "fleet-server").is_some()
        };
        assert!(!build(&[]) && !build(&["AXIOM_TOKEN"]) && !build(&["AXIOM_DATASET"]));
        assert!(build(&["AXIOM_TOKEN", "AXIOM_DATASET"]));
    }
}
