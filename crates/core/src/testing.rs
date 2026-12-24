//! Checks a protocol against recorded output of Traccar's own classes.
//!
//! `crates/protocols/vectors/<protocol>.json` holds every input from Traccar's protocol tests with
//! the complete positions, frames, commands and replies that Traccar 6.18.1 produced for it.

use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use anyhow::{Context as _, Result, anyhow, bail};
use serde_json::Value as Json;

use crate::buf::ByteBuf;
use crate::config::Config;
use crate::context::{Channel, Context, DeviceInfo, Services, VideoFrame};
use crate::date::clock;
use crate::http::{HttpRequest, HttpResponse};
use crate::model::{Command, Position, Value};
use crate::mqtt::MqttMessage;
use crate::pipeline::{Message, Pipeline};
use crate::session::{DeviceSession, SessionRef};
use crate::util::data;

/// Constructor arguments of a handler, without Traccar's protocol object.
pub struct Args<'a>(&'a [Json]);

impl Args<'_> {
    pub fn bool(&self, index: usize) -> bool {
        self.0.get(index).and_then(Json::as_bool).unwrap_or_default()
    }

    pub fn int(&self, index: usize) -> i32 {
        self.0.get(index).and_then(Json::as_i64).unwrap_or_default() as i32
    }
}

/// Adds the handler with a Java class name to a pipeline.
pub type AddHandler = fn(&mut Pipeline, &str, &Args<'_>);

/// Applies a stubbed method of a mocked handler, for encoders that read a decoder's state.
pub type ApplyStub = fn(&mut Context, &str, &Value);

/// The world of Traccar's `BaseTest`: device 1, default settings, and a session as soon as an ID was given.
struct TestServices {
    config: Config,
    known: AtomicBool,
    unique_id: Mutex<String>,
    media: Mutex<Option<String>>,
}

impl TestServices {
    fn new(encoder: bool) -> Self {
        let unique_id = if encoder { "123456789012345" } else { "" };
        Self {
            config: Config::new(),
            known: AtomicBool::new(false),
            unique_id: Mutex::new(unique_id.to_owned()),
            media: Mutex::default(),
        }
    }

    fn unique_id(&self) -> String {
        self.unique_id.lock().unwrap().clone()
    }
}

impl Services for TestServices {
    fn config(&self) -> &Config {
        &self.config
    }

    fn device_session(
        &self,
        _protocol: &str,
        _channel: Option<&Channel>,
        _remote: Option<SocketAddr>,
        unique_ids: &[&str],
    ) -> Result<Option<SessionRef>> {
        if !unique_ids.is_empty() {
            self.known.store(true, Ordering::Relaxed);
        }
        let known = self.known.load(Ordering::Relaxed);
        Ok(known.then(|| Arc::new(DeviceSession::new(1, "", None))))
    }

    fn lookup_device(&self, _unique_ids: &[&str]) -> Result<Option<DeviceInfo>> {
        Ok(self.device(1))
    }

    fn device(&self, device_id: i64) -> Option<DeviceInfo> {
        Some(DeviceInfo { id: device_id, unique_id: self.unique_id(), model: None })
    }

    fn attribute(&self, _device_id: i64, _name: &str, _server: bool) -> Option<Value> {
        None
    }

    fn write_media(&self, _unique_id: &str, _data: &[u8], _extension: &str) -> Result<Option<String>> {
        Ok(self.media.lock().unwrap().clone())
    }

    fn read_queued_commands(&self, _device_id: i64, _count: usize) -> Result<Vec<Command>> {
        Ok(Vec::new())
    }

    fn update_notification_token(&self, _device_id: i64, _token: &str) -> Result<()> {
        Ok(())
    }

    fn video_frame(&self, _frame: VideoFrame<'_>) -> Result<()> {
        Ok(())
    }

    fn video_end(&self, _device_id: i64, _channel: i32) {}
}

struct Handler {
    pipeline: Pipeline,
    ctx: Context,
    services: Arc<TestServices>,
}

impl Handler {
    fn new(case: &Json, add: AddHandler, with_channel: bool) -> Self {
        let services = Arc::new(TestServices::new(text(case, "kind") == "encoder"));
        let channel = with_channel.then(|| Channel { id: 1, local: ([127, 0, 0, 1], 5000).into(), datagram: false });
        // Traccar's tests create handlers without a protocol, which it reports as "unknown".
        let mut ctx = Context::new("unknown", services.clone(), channel);
        ctx.set_remote_address(with_channel.then(|| ([127, 0, 0, 1], 5000).into()));
        let mut pipeline = Pipeline::new();
        for handler in case["handlers"].as_array().into_iter().flatten() {
            let args = handler["args"].as_array().map_or(&[][..], Vec::as_slice);
            add(&mut pipeline, text(handler, "class"), &Args(args));
        }
        Self { pipeline, ctx, services }
    }

    fn prepare(&mut self, case: &Json, stub: ApplyStub) -> Result<()> {
        for item in case["set"].as_array().into_iter().flatten() {
            let (name, value) = (text(item, "name"), &item["value"]);
            if name == "setModelOverride" {
                self.ctx.set_model_override(value.as_str().map(str::to_owned));
            } else {
                self.pipeline.configure(name, &Value::from(value.clone()))?;
            }
        }
        for item in case["stubs"].as_array().into_iter().flatten() {
            let value = &item["value"];
            match text(item, "name") {
                "getUniqueId" => *self.services.unique_id.lock().unwrap() = value.as_str().unwrap_or("").to_owned(),
                "writeFile" => *self.services.media.lock().unwrap() = value.as_str().map(str::to_owned),
                name => stub(&mut self.ctx, name, &Value::from(value.clone())),
            }
        }
        Ok(())
    }
}

fn text<'a>(json: &'a Json, key: &str) -> &'a str {
    json[key].as_str().unwrap_or_default()
}

fn input(case: &Json) -> Result<Message> {
    let input = &case["input"];
    let hex = |key: &str| -> Result<ByteBuf> { Ok(ByteBuf::from(data::parse_hex(text(input, key))?)) };
    Ok(match text(input, "type") {
        "binary" => Message::Binary(hex("hex")?),
        "text" => Message::Text(text(input, "text").to_owned()),
        "http" => {
            let headers = input["headers"].as_array().into_iter().flatten();
            let headers = headers
                .map(|h| (h[0].as_str().unwrap_or_default().to_owned(), h[1].as_str().unwrap_or_default().to_owned()));
            Message::HttpRequest(HttpRequest {
                method: text(input, "method").to_owned(),
                uri: text(input, "uri").to_owned(),
                headers: headers.collect(),
                body: hex("hex")?,
            })
        }
        "httpResponse" => Message::HttpResponse(HttpResponse::new(200, hex("hex")?)),
        "mqttConnect" => Message::Mqtt(MqttMessage::Connect {
            client_id: text(input, "clientId").to_owned(),
            username: None,
            password: None,
        }),
        "mqttPublish" => Message::Mqtt(MqttMessage::Publish {
            topic: text(input, "topic").to_owned(),
            packet_id: input["packetId"].as_i64().unwrap_or(1) as i32,
            qos: 1,
            payload: hex("hex")?,
        }),
        other => bail!("unknown input type {other}"),
    })
}

fn message_json(message: &Message) -> Option<Json> {
    Some(match message {
        Message::Binary(buf) => serde_json::json!({ "hex": buf.hex_dump() }),
        Message::Text(text) => serde_json::json!({ "text": text }),
        Message::HttpResponse(response) => {
            let body = crate::util::text::decode_latin1(response.body.as_slice());
            serde_json::json!({ "httpStatus": response.status, "body": body })
        }
        _ => return None,
    })
}

/// Values that Traccar takes from the clock are recorded as `<volatile>` or `<now-relative>`.
fn is_volatile(value: &Json) -> bool {
    value.as_str().is_some_and(|v| v == "<volatile>" || v == "<now-relative>")
}

fn same(expected: &Json, actual: &Json) -> bool {
    match (expected, actual) {
        _ if is_volatile(expected) => true,
        (Json::Number(a), Json::Number(b)) => {
            if a.is_f64() != b.is_f64() {
                return false;
            }
            let (a, b) = (a.as_f64().unwrap_or(f64::NAN), b.as_f64().unwrap_or(f64::NAN));
            a == b || (a - b).abs() <= a.abs().max(b.abs()) * 1e-12
        }
        (Json::Array(a), Json::Array(b)) => a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same(a, b)),
        (Json::Object(a), Json::Object(b)) => {
            let keys = a.keys().chain(b.keys());
            keys.into_iter().all(|key| same(a.get(key).unwrap_or(&Json::Null), b.get(key).unwrap_or(&Json::Null)))
        }
        (a, b) => a == b,
    }
}

fn compare_positions(expected: &Json, actual: &[Position], problems: &mut Vec<String>) -> Result<()> {
    let expected = expected.as_array().context("no recorded positions")?;
    if expected.len() != actual.len() {
        problems.push(format!("expected {} positions, got {}", expected.len(), actual.len()));
        return Ok(());
    }
    for (index, (expected, position)) in expected.iter().zip(actual).enumerate() {
        let mut actual = serde_json::to_value(position)?;
        actual["outdated"] = position.outdated.into();
        let none = serde_json::Map::new();
        let expected = expected.as_object().unwrap_or(&none);
        for (key, value) in actual.as_object().unwrap_or(&none) {
            if matches!(key.as_str(), "id" | "serverTime" | "attributes") {
                continue;
            }
            let wanted = expected.get(key).unwrap_or(&Json::Null);
            if !same(wanted, value) {
                problems.push(format!("position {index} {key}: expected {wanted}, got {value}"));
            }
        }
        let wanted = expected.get("attributes").and_then(Json::as_object).unwrap_or(&none);
        let types = expected.get("attributeTypes").and_then(Json::as_object).unwrap_or(&none);
        for (key, value) in wanted {
            match position.attributes.get(key) {
                None => problems.push(format!("position {index} attribute {key}: expected {value}, got nothing")),
                Some(found) => {
                    let kind = match found {
                        Value::Bool(_) => "Boolean",
                        Value::Int(_) => "Integer",
                        Value::Long(_) => "Long",
                        Value::Double(_) => "Double",
                        Value::String(_) => "String",
                        Value::Json(_) => "Json",
                    };
                    let json = serde_json::to_value(found)?;
                    // Java keeps a few raw `Short` and `Float` values, which its JSON can't tell from the wider types.
                    let wanted_kind = match types.get(key).and_then(Json::as_str) {
                        Some("Byte" | "Short") => "Integer",
                        Some("Float") => "Double",
                        other => other.unwrap_or(kind),
                    };
                    if !same(value, &json) || (kind != wanted_kind && !is_volatile(value)) {
                        problems.push(format!(
                            "position {index} attribute {key}: expected {wanted_kind} {value}, got {kind} {json}"
                        ));
                    }
                }
            }
        }
        for key in position.attributes.0.keys().filter(|key| !wanted.contains_key(*key)) {
            problems.push(format!(
                "position {index} attribute {key}: not expected, got {:?}",
                position.attributes.get(key)
            ));
        }
    }
    Ok(())
}

fn compare_messages(name: &str, expected: &Json, actual: &[Json], problems: &mut Vec<String>) {
    let none = Vec::new();
    let expected = expected.as_array().unwrap_or(&none);
    if expected.len() != actual.len() || !expected.iter().zip(actual).all(|(a, b)| same(a, b)) {
        problems.push(format!(
            "{name}: expected {}, got {}",
            Json::from(expected.clone()),
            Json::from(actual.to_vec())
        ));
    }
}

fn run_case(case: &Json, handlers: &mut [Handler; 2], stub: ApplyStub) -> Result<Vec<String>> {
    let mut problems = Vec::new();
    let expected = &case["output"];
    let [quiet, connected] = handlers;
    quiet.prepare(case, stub)?;
    let failed = !expected["error"].is_null();
    match text(case, "kind") {
        "decoder" => {
            let (result, _) = quiet.pipeline.decode_once(&mut quiet.ctx, input(case)?);
            match result {
                Err(error) if !failed => problems.push(format!("error: {error:#}")),
                Err(_) => {}
                Ok(_) if failed => problems.push(format!("expected the error {}", expected["error"])),
                Ok(positions) => {
                    compare_positions(&expected["positions"], &positions.unwrap_or_default(), &mut problems)?
                }
            }
            connected.prepare(case, stub)?;
            let (_, responses) = connected.pipeline.decode_once(&mut connected.ctx, input(case)?);
            if expected["responseError"].is_null() && !failed {
                let wanted = expected["responses"].as_array().cloned().unwrap_or_default();
                let comparable = !wanted.iter().any(|r| r.is_string() || r["other"].is_string() || is_volatile(r));
                if comparable {
                    let responses: Vec<Json> = responses.iter().filter_map(message_json).collect();
                    compare_messages("responses", &wanted.into(), &responses, &mut problems);
                } else if wanted.len() != responses.len() {
                    problems.push(format!("expected {} responses, got {}", wanted.len(), responses.len()));
                }
            }
        }
        "frame" => {
            let frames = quiet.pipeline.frames_once(&mut quiet.ctx, &input(case)?.into_binary()?)?;
            let frames: Vec<Json> = frames.iter().map(|f| serde_json::json!({ "hex": f.hex_dump() })).collect();
            compare_messages("frames", &expected["frames"], &frames, &mut problems);
        }
        "frameEncoder" => {
            let frame = quiet.pipeline.encode_frame_once(&mut quiet.ctx, input(case)?.into_binary()?)?;
            let frames = [serde_json::json!({ "hex": frame.hex_dump() })];
            compare_messages("frames", &expected["frames"], &frames, &mut problems);
        }
        "encoder" => {
            let mut command: Command = serde_json::from_value(case["input"]["command"].clone())?;
            let result = quiet.pipeline.encode_command(&mut quiet.ctx, &mut command);
            match result {
                Err(error) if !failed => problems.push(format!("error: {error:#}")),
                Err(_) => {}
                Ok(message) => {
                    let messages: Vec<Json> = message.iter().filter_map(message_json).collect();
                    let wanted = &expected["messages"];
                    let nothing =
                        wanted.as_array().is_some_and(|m| m.iter().all(|m| m["other"].is_string() || m.is_null()));
                    if !nothing {
                        compare_messages("messages", wanted, &messages, &mut problems);
                    }
                }
            }
        }
        other => bail!("unknown case kind {other}"),
    }
    Ok(problems)
}

/// Runs every recorded case of a protocol and panics with all differences.
pub fn check_protocol(protocol: &str, add: AddHandler, stub: ApplyStub) {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("../protocols/vectors");
    let path = directory.join(format!("{protocol}.json"));
    let content = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let file: Json = serde_json::from_str(&content).expect("valid test vectors");
    clock::set_fixed(file["recordedAt"].as_i64());
    let mut sessions: HashMap<String, [Handler; 2]> = HashMap::new();
    let mut failures = Vec::new();
    let cases = file["cases"].as_array().expect("cases");
    for case in cases {
        let handlers = sessions
            .entry(text(case, "session").to_owned())
            .or_insert_with(|| [Handler::new(case, add, false), Handler::new(case, add, true)]);
        let problems = run_case(case, handlers, stub).unwrap_or_else(|e| vec![format!("{:#}", anyhow!(e))]);
        if !problems.is_empty() {
            let mut input = case["input"].to_string();
            input.truncate(input.floor_char_boundary(400));
            failures.push(format!(
                "case {} ({})\n  input: {input}\n  {}",
                case["index"],
                text(case, "test"),
                problems.join("\n  ")
            ));
        }
    }
    clock::set_fixed(None);
    assert!(
        failures.is_empty(),
        "{protocol}: {} of {} cases differ from Traccar\n{}",
        failures.len(),
        cases.len(),
        failures.join("\n")
    );
}

/// Adds the test that compares a protocol with Traccar's recorded output.
///
/// ```ignore
/// fleet_core::protocol_test!("freedom", |pipeline, class, _args| match class {
///     "FreedomProtocolDecoder" => { pipeline.decoder(FreedomDecoder); }
///     other => panic!("{other}"),
/// });
/// ```
#[macro_export]
macro_rules! protocol_test {
    ($name:literal, $add:expr) => {
        $crate::protocol_test!($name, $add, |_ctx, name, _value| panic!("no stub for {name}"));
    };
    ($name:literal, $add:expr, $stub:expr) => {
        #[cfg(test)]
        #[test]
        fn matches_traccar() {
            $crate::testing::check_protocol($name, $add, $stub);
        }
    };
}
