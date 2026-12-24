// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2018 - 2026 Anton Tananaev (anton@traccar.org),
// 2018 Andrey Kunitsyn (andrey@traccar.org), 2021 Subodh Ranadive (subodhranadive3103@gmail.com),
// Apache License 2.0. Modified: rewritten in Rust.

//! Text messages through any HTTP service or through Amazon SNS.

mod sns;

use std::fmt::Write as _;
use std::sync::Arc;

use anyhow::{Result, bail};
use async_trait::async_trait;
use fleet_core::config::Config;
use fleet_core::keys;
use fleet_core::util::data::print_base64;

use crate::http::Http;
use crate::java::url_encode;

#[async_trait]
pub trait SmsClient: Send + Sync {
    async fn send(&self, phone: &str, message: &str) -> Result<()>;
}

/// The client of the `sms.http.*` settings, or else of `sms.aws.*`.
pub fn from_config(config: &Config) -> Option<Arc<dyn SmsClient>> {
    if config.has(&keys::SMS_HTTP_URL) {
        Some(Arc::new(HttpSmsClient::new(config, Http::new(config)?)?))
    } else if config.has(&keys::SMS_AWS_REGION) {
        Some(Arc::new(sns::SnsClient::new(config, Http::new(config)?)?))
    } else {
        None
    }
}

struct HttpSmsClient {
    http: Http,
    url: String,
    authorization: Option<(String, String)>,
    template: String,
    format: Format,
}

#[derive(Clone, Copy)]
enum Format {
    Xml,
    Json,
    Form,
}

impl HttpSmsClient {
    fn new(config: &Config, http: Http) -> Option<Self> {
        let template = config.get_string(&keys::SMS_HTTP_TEMPLATE).unwrap_or_default().trim().to_owned();
        let format = match template.chars().next() {
            Some('<') => Format::Xml,
            Some('{' | '[') => Format::Json,
            Some(_) => Format::Form,
            None => {
                tracing::error!("sms.http.template is not set, text messages are off");
                return None;
            }
        };
        let authorization = config.get_string(&keys::SMS_HTTP_AUTHORIZATION).or_else(|| {
            let user = config.get_string(&keys::SMS_HTTP_USER)?;
            let password = config.get_string(&keys::SMS_HTTP_PASSWORD)?;
            Some(format!("Basic {}", print_base64(format!("{user}:{password}").as_bytes())))
        });
        let header = config.get_string(&keys::SMS_HTTP_AUTHORIZATION_HEADER).unwrap_or_default();
        Some(Self {
            http,
            url: config.get_string(&keys::SMS_HTTP_URL).unwrap_or_default(),
            authorization: authorization.map(|value| (header, value)),
            template,
            format,
        })
    }
}

#[async_trait]
impl SmsClient for HttpSmsClient {
    async fn send(&self, phone: &str, message: &str) -> Result<()> {
        let (kind, escape): (_, fn(&str) -> String) = match self.format {
            Format::Xml => ("application/xml;charset=UTF-8", escape_xml),
            Format::Json => ("application/json;charset=UTF-8", escape_json),
            Format::Form => ("application/x-www-form-urlencoded;charset=UTF-8", url_encode),
        };
        let body = self.template.replace("{phone}", &escape(phone)).replace("{message}", &escape(message));
        let mut request = self.http.post(&self.url).header("Content-Type", kind).body(body);
        if let Some((name, value)) = &self.authorization {
            request = request.header(name, value);
        }
        let response = self.http.send(request).await?;
        if !response.status().is_success() {
            let status = response.status().as_u16();
            bail!("SMS service answered {status}: {}", response.text().await.unwrap_or_default());
        }
        Ok(())
    }
}

/// Jackson's `JsonStringEncoder`.
fn escape_json(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            '\0'..='\u{1f}' => _ = write!(out, "\\u{:04X}", u32::from(c)),
            _ => out.push(c),
        }
    }
    out
}

/// `StringEscapeUtils.escapeXml10`: characters that XML 1.0 forbids are dropped.
fn escape_xml(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '"' => out.push_str("&quot;"),
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '\'' => out.push_str("&apos;"),
            '\t' | '\n' | '\r' => out.push(c),
            '\0'..='\u{1f}' | '\u{fffe}' | '\u{ffff}' => {}
            '\u{7f}'..='\u{84}' | '\u{86}'..='\u{9f}' => _ = write!(out, "&#{};", u32::from(c)),
            _ => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{Stub, cases, config};

    #[tokio::test]
    async fn matches_traccar() {
        for case in cases("sms") {
            let stub = Stub::start(&case).await;
            let config = config(&case);
            let client = HttpSmsClient::new(&config, stub.http(&config)).unwrap();
            let text = |key: &str| case[key].as_str().unwrap().to_owned();
            client.send(&text("phone"), &text("message")).await.unwrap();
            stub.assert_request(&case);
        }
    }

    #[tokio::test]
    async fn reports_the_answer_of_a_failure() {
        let mut case = cases("sms").remove(0);
        case["status"] = 402.into();
        case["response"] = "no credit".into();
        let stub = Stub::start(&case).await;
        let config = config(&case);
        let client = HttpSmsClient::new(&config, stub.http(&config)).unwrap();
        let error = client.send("1", "2").await.unwrap_err();
        assert_eq!(error.to_string(), "SMS service answered 402: \"no credit\"");
    }

    #[test]
    fn escapes_rare_characters() {
        assert_eq!(escape_json("\u{1f}\u{8}\r"), "\\u001F\\b\\r");
        assert_eq!(escape_xml("\u{7f}\u{85}\u{1}\u{ffff}\r"), "&#127;\u{85}\r");
    }

    #[test]
    fn stays_off_without_what_it_needs() {
        let mut config = Config::new();
        assert!(from_config(&config).is_none());
        config.set("sms.aws.region", "eu-west-1");
        assert!(from_config(&config).is_none());
        config.set("sms.aws.access", "a");
        config.set("sms.aws.secret", "b");
        assert!(from_config(&config).is_some());
        config.set("sms.http.url", "http://localhost/");
        assert!(from_config(&config).is_none(), "the HTTP settings win, and the template is missing");
        config.set("sms.http.template", "{phone}{message}");
        assert!(from_config(&config).is_some());
    }
}
