//! A local HTTP server that answers from the recorded cases in `vectors/providers.json`.

use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};

use fleet_core::config::Config;
use serde_json::Value;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinHandle;

use crate::http::Http;

/// The cases of one section. `tools/Golden.java` filled in `expected` with Traccar's own classes.
pub fn cases(section: &str) -> Vec<Value> {
    let vectors: Value = serde_json::from_str(include_str!("../vectors/providers.json")).unwrap();
    vectors[section].as_array().unwrap().clone()
}

pub fn config(case: &Value) -> Config {
    let mut config = Config::new();
    for (key, value) in case["config"].as_object().unwrap() {
        config.set(key, value.as_str().unwrap());
    }
    config
}

pub fn number(case: &Value, key: &str) -> f64 {
    case[key].as_f64().unwrap()
}

/// Traccar's error message without the exception class.
pub fn error_text(case: &Value) -> String {
    let text = case["expected"]["error"].as_str().unwrap_or_default();
    if let Some((_, status)) = text.split_once("HTTP ") {
        return format!("HTTP code {}", status.split(' ').next().unwrap());
    }
    text.split_once(": ").map_or(text, |(_, message)| message).to_owned()
}

#[derive(Clone, Debug)]
pub struct Request {
    pub method: String,
    pub url: String,
    /// Names in lower case, repeated values joined with a comma.
    pub headers: BTreeMap<String, String>,
    pub body: String,
}

pub struct Stub {
    pub address: SocketAddr,
    requests: Arc<Mutex<Vec<Request>>>,
    task: JoinHandle<()>,
}

impl Drop for Stub {
    fn drop(&mut self) {
        self.task.abort();
    }
}

impl Stub {
    /// Answers every request with the `response` and `status` of the case.
    pub async fn start(case: &Value) -> Self {
        let status = case["status"].as_u64().unwrap_or(200) as u16;
        Self::with_statuses(&case["response"].to_string(), vec![status]).await
    }

    /// Answers with one status after another, then repeats the last one.
    pub async fn with_statuses(body: &str, statuses: Vec<u16>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let requests = Arc::new(Mutex::new(Vec::new()));
        let (log, body) = (requests.clone(), body.to_owned());
        let task = tokio::spawn(async move {
            loop {
                let (stream, _) = listener.accept().await.unwrap();
                let (log, body, statuses) = (log.clone(), body.clone(), statuses.clone());
                tokio::spawn(async move { answer(stream, &log, &body, &statuses).await });
            }
        });
        Self { address, requests, task }
    }

    pub fn http(&self, config: &Config) -> Http {
        let mut http = Http::new(config).unwrap();
        http.stub = Some(self.address);
        http
    }

    pub fn requests(&self) -> Vec<Request> {
        self.requests.lock().unwrap().clone()
    }

    pub fn count(&self) -> usize {
        self.requests.lock().unwrap().len()
    }

    /// Checks that exactly the request that Traccar made has arrived, with every header it set.
    pub fn assert_request(&self, case: &Value) {
        let name = &case["name"];
        let requests = self.requests();
        let Some(expected) = case["expected"].get("request") else {
            assert!(requests.is_empty(), "{name}: unexpected {requests:?}");
            return;
        };
        assert_eq!(requests.len(), 1, "{name}");
        let request = &requests[0];
        assert_eq!(request.method, expected["method"], "{name}");
        assert_eq!(request.url, expected["url"], "{name}");
        for (header, values) in expected["headers"].as_object().unwrap() {
            let values: Vec<&str> = values.as_array().unwrap().iter().filter_map(Value::as_str).collect();
            let actual = request.headers.get(&header.to_lowercase());
            assert_eq!(actual, Some(&values.join(",")), "{name}: {header}");
        }
        assert_eq!(request.body, expected["body"].as_str().unwrap_or_default(), "{name}");
    }
}

/// Serves one connection until the client closes it.
async fn answer(mut stream: TcpStream, log: &Mutex<Vec<Request>>, body: &str, statuses: &[u16]) {
    let mut buffer = Vec::new();
    loop {
        let head_end = loop {
            if let Some(end) = buffer.windows(4).position(|window| window == b"\r\n\r\n") {
                break end;
            }
            if stream.read_buf(&mut buffer).await.unwrap_or(0) == 0 {
                return;
            }
        };
        let head = String::from_utf8(buffer[..head_end].to_vec()).unwrap();
        let mut lines = head.split("\r\n");
        let start = lines.next().unwrap();
        let mut headers = BTreeMap::new();
        for (name, value) in lines.filter_map(|line| line.split_once(':')) {
            let entry: &mut String = headers.entry(name.to_lowercase()).or_default();
            if !entry.is_empty() {
                entry.push(',');
            }
            entry.push_str(value.trim());
        }
        let length = headers.get("content-length").map_or(0, |length| length.parse().unwrap());
        while buffer.len() < head_end + 4 + length {
            if stream.read_buf(&mut buffer).await.unwrap_or(0) == 0 {
                return;
            }
        }
        let content = buffer[head_end + 4..head_end + 4 + length].to_vec();
        buffer.drain(..head_end + 4 + length);

        let mut words = start.split(' ');
        let method = words.next().unwrap().to_owned();
        let path = words.next().unwrap().to_owned();
        let url = headers.get("x-target").cloned().unwrap_or(path);
        let status = {
            let mut log = log.lock().unwrap();
            log.push(Request { method, url, headers, body: String::from_utf8(content).unwrap() });
            statuses.get(log.len() - 1).or(statuses.last()).copied().unwrap()
        };
        let length = body.len();
        let answer = format!(
            "HTTP/1.1 {status} Status\r\nContent-Type: application/json\r\nContent-Length: {length}\r\n\r\n{body}"
        );
        if stream.write_all(answer.as_bytes()).await.is_err() {
            return;
        }
    }
}
