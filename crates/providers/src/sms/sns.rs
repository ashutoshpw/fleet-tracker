//! Amazon SNS `Publish`, signed with Signature Version 4.

use anyhow::{Result, bail};
use async_trait::async_trait;
use chrono::Utc;
use fleet_core::config::Config;
use fleet_core::keys;
use hmac::{Hmac, Mac};
use sha2::{Digest, Sha256};

use super::SmsClient;
use crate::http::Http;
use crate::java::url_encode;

const CONTENT_TYPE: &str = "application/x-www-form-urlencoded; charset=utf-8";

pub struct SnsClient {
    http: Http,
    host: String,
    signer: Signer,
}

impl SnsClient {
    pub fn new(config: &Config, http: Http) -> Option<Self> {
        let region = config.get_string(&keys::SMS_AWS_REGION)?;
        let access = config.get_string(&keys::SMS_AWS_ACCESS);
        let secret = config.get_string(&keys::SMS_AWS_SECRET);
        let (Some(access), Some(secret)) = (access, secret) else {
            tracing::warn!("sms.aws.access or sms.aws.secret is not set, text messages are off");
            return None;
        };
        let suffix = if region.starts_with("cn-") { ".cn" } else { "" };
        let host = format!("sns.{region}.amazonaws.com{suffix}");
        Some(Self { http, host, signer: Signer { region, access, secret } })
    }
}

#[async_trait]
impl SmsClient for SnsClient {
    async fn send(&self, phone: &str, message: &str) -> Result<()> {
        let body = body(phone, message);
        let time = Utc::now().format("%Y%m%dT%H%M%SZ").to_string();
        let headers = [("content-type", CONTENT_TYPE), ("host", &*self.host), ("x-amz-date", &*time)];
        let authorization = self.signer.authorization(&headers, &body);
        let request = self
            .http
            .post(&format!("https://{}/", self.host))
            .header("Content-Type", CONTENT_TYPE)
            .header("X-Amz-Date", &time)
            .header("Authorization", authorization)
            .body(body);
        let response = self.http.send(request).await?;
        if !response.status().is_success() {
            let status = response.status().as_u16();
            bail!("Amazon SNS answered {status}: {}", response.text().await.unwrap_or_default());
        }
        Ok(())
    }
}

fn body(phone: &str, message: &str) -> String {
    let attribute = |number: u8, name: &str, value: &str| {
        let entry = format!("MessageAttributes.entry.{number}");
        format!("&{entry}.Name={name}&{entry}.Value.DataType=String&{entry}.Value.StringValue={value}")
    };
    format!(
        "Action=Publish&Version=2010-03-31&PhoneNumber={}&Message={}{}{}",
        url_encode(phone),
        url_encode(message),
        attribute(1, "AWS.SNS.SMS.SMSType", "Transactional"),
        attribute(2, "AWS.SNS.SMS.SenderID", "SNS"),
    )
}

struct Signer {
    region: String,
    access: String,
    secret: String,
}

impl Signer {
    /// The `Authorization` value of a POST to `/`. Headers have to be in lower case, sorted by name, and
    /// include `x-amz-date`.
    fn authorization(&self, headers: &[(&str, &str)], body: &str) -> String {
        let time = headers.iter().find(|(name, _)| *name == "x-amz-date").map_or("", |(_, value)| value);
        let day = time.split('T').next().unwrap_or_default();
        let names: Vec<&str> = headers.iter().map(|(name, _)| *name).collect();
        let names = names.join(";");
        let lines: String = headers.iter().map(|(name, value)| format!("{name}:{}\n", value.trim())).collect();
        let request = format!("POST\n/\n\n{lines}\n{names}\n{}", hex(&Sha256::digest(body)));
        let scope = format!("{day}/{}/sns/aws4_request", self.region);
        let text = format!("AWS4-HMAC-SHA256\n{time}\n{scope}\n{}", hex(&Sha256::digest(request)));

        let start = format!("AWS4{}", self.secret).into_bytes();
        let key = [day, &self.region, "sns", "aws4_request"].iter().fold(start, |key, part| hmac(&key, part));
        let signature = hex(&hmac(&key, &text));
        format!("AWS4-HMAC-SHA256 Credential={}/{scope}, SignedHeaders={names}, Signature={signature}", self.access)
    }
}

fn hmac(key: &[u8], text: &str) -> Vec<u8> {
    // HMAC takes keys of any length.
    let Ok(mut mac) = Hmac::<Sha256>::new_from_slice(key) else { return Vec::new() };
    mac.update(text.as_bytes());
    mac.finalize().into_bytes().to_vec()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use chrono::DateTime;
    use serde_json::json;

    use super::*;
    use crate::testing::{Stub, cases};

    fn signer() -> Signer {
        Signer { region: "eu-west-1".into(), access: "AKIDEXAMPLE".into(), secret: "example-secret".into() }
    }

    /// Bodies and signatures recorded from the AWS library that Traccar uses.
    #[test]
    fn signs_like_the_aws_library() {
        let recorded = cases("sns");
        assert_eq!(recorded.len(), 2);
        assert_eq!(body("+15550100", "Hello"), recorded[0]["body"]);
        assert_eq!(body("+15550100", "Ärger & 50% ~*+ /x\n😀"), recorded[1]["body"]);
        for request in recorded {
            let headers = request["headers"].as_object().unwrap();
            let text = |name: &str| headers[name].as_str().unwrap();
            let signed = text("authorization").split("SignedHeaders=").nth(1).unwrap().split(',').next().unwrap();
            let signed: Vec<(&str, &str)> = signed.split(';').map(|name| (name, text(name))).collect();
            let actual = signer().authorization(&signed, request["body"].as_str().unwrap());
            assert_eq!(actual, text("authorization"));
        }
    }

    #[tokio::test]
    async fn sends_and_reports_failures() {
        let stub = Stub::start(&json!({"response": {}})).await;
        let mut config = Config::new();
        for (key, value) in [("region", "eu-west-1"), ("access", "AKIDEXAMPLE"), ("secret", "example-secret")] {
            config.set(&format!("sms.aws.{key}"), value);
        }
        let client = SnsClient::new(&config, stub.http(&config)).unwrap();
        client.send("+15550100", "Hello").await.unwrap();
        let request = stub.requests().remove(0);
        assert_eq!(request.url, "https://sns.eu-west-1.amazonaws.com/");
        assert_eq!(request.body, body("+15550100", "Hello"));
        let time = &request.headers["x-amz-date"];
        assert!(DateTime::parse_from_str(&format!("{time}+0000"), "%Y%m%dT%H%M%SZ%z").is_ok());
        let headers = [("content-type", CONTENT_TYPE), ("host", "sns.eu-west-1.amazonaws.com"), ("x-amz-date", time)];
        assert_eq!(request.headers["authorization"], signer().authorization(&headers, &request.body));

        let stub = Stub::start(&json!({"response": "denied", "status": 403})).await;
        let client = SnsClient::new(&config, stub.http(&config)).unwrap();
        let error = client.send("+15550100", "Hello").await.unwrap_err();
        assert_eq!(error.to_string(), "Amazon SNS answered 403: \"denied\"");
    }
}
