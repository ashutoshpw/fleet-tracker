// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2025 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust; calls the Firebase HTTP API instead of using its library.

//! Commands for phones, which are not connected but can be woken up by a push message.

use anyhow::{Context as _, Result, bail};
use base64::Engine as _;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use fleet_core::date::Date;
use fleet_core::keys;
use fleet_core::model::Command;
use fleet_processing::model::Device;
use ring::{rand, signature};
use serde::Deserialize;
use serde_json::{Map, Value as Json, json};

use crate::app::Core;

const TOKENS: &str = "notificationTokens";
const TRACCAR_URL: &str = "https://www.traccar.org/push/";
const FIREBASE_URL: &str = "https://fcm.googleapis.com";
const FIREBASE_SCOPE: &str = "https://www.googleapis.com/auth/firebase.messaging";

const POSITION_COMMANDS: [&str; 3] =
    [Command::TYPE_POSITION_SINGLE, Command::TYPE_POSITION_PERIODIC, Command::TYPE_POSITION_STOP];
const PHONE_COMMANDS: [&str; 4] = [
    Command::TYPE_POSITION_SINGLE,
    Command::TYPE_POSITION_PERIODIC,
    Command::TYPE_POSITION_STOP,
    Command::TYPE_FACTORY_RESET,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sender {
    Firebase,
    Traccar,
    FindHub,
    /// A name that Traccar doesn't know either.
    Unknown,
}

impl Sender {
    /// Java `CommandSenderManager.getSender`.
    pub fn of(core: &Core, device: &Device) -> Option<Self> {
        if let Some(name) = device.get_string(&keys::COMMAND_SENDER.name) {
            return match name.as_str() {
                "firebase" => Some(Self::Firebase),
                "traccar" => Some(Self::Traccar),
                "findHub" => core.config.get_bool(&keys::COMMAND_FIND_HUB_ENABLE).then_some(Self::FindHub),
                _ => Some(Self::Unknown),
            };
        }
        if !device.has_attribute(TOKENS) {
            None
        } else if core.config.has(&keys::COMMAND_CLIENT_SERVICE_ACCOUNT) {
            Some(Self::Firebase)
        } else {
            core.config.has(&keys::NOTIFICATOR_TRACCAR_KEY).then_some(Self::Traccar)
        }
    }

    pub fn supported_commands(self) -> &'static [&'static str] {
        match self {
            Self::FindHub => &POSITION_COMMANDS,
            Self::Firebase | Self::Traccar => &PHONE_COMMANDS,
            Self::Unknown => &[],
        }
    }

    pub async fn send(self, core: &Core, device: &Device, command: &Command) -> Result<()> {
        match self {
            Self::Firebase => send_firebase(core, device, command).await,
            Self::Traccar => send_traccar(core, device, command).await,
            Self::FindHub => send_find_hub(core, device, command).await,
            Self::Unknown => bail!("Unknown command sender"),
        }
    }
}

fn tokens(device: &Device) -> Result<Vec<String>> {
    let tokens = device.get_string(TOKENS).context("Missing device notification tokens")?;
    Ok(tokens.split([',', ' ']).filter(|token| !token.is_empty()).map(str::to_owned).collect())
}

fn message_data(device: &Device, command: &Command) -> Result<Json> {
    let mut data = Map::new();
    data.insert("command".to_owned(), json!(command.kind));
    data.insert("deviceId".to_owned(), json!(device.unique_id));
    if command.kind == Command::TYPE_POSITION_PERIODIC {
        data.insert("interval".to_owned(), json!(command.get_i32(Command::KEY_FREQUENCY)?.to_string()));
    }
    Ok(Json::Object(data))
}

async fn send_traccar(core: &Core, device: &Device, command: &Command) -> Result<()> {
    let key = core.config.get_string(&keys::NOTIFICATOR_TRACCAR_KEY).unwrap_or_default();
    let body = json!({
        "type": "client",
        "registration_ids": tokens(device)?,
        "data": message_data(device, command)?,
    });
    let response = core
        .http
        .post(&core.push_urls.traccar)
        .header("Authorization", format!("key={key}"))
        .json(&body)
        .send()
        .await
        .map_err(reqwest::Error::without_url)?;
    if !response.status().is_success() {
        bail!("HTTP code {}", response.status().as_u16());
    }
    let answer: Json = response.json().await.map_err(reqwest::Error::without_url)?;
    for result in answer["responses"].as_array().into_iter().flatten() {
        if result["success"] != true {
            bail!("{}", result["error"]["message"].as_str().unwrap_or("Push message failed"));
        }
    }
    Ok(())
}

/// `positionSingle` becomes `position-single`.
fn kebab_case(kind: &str) -> String {
    let mut out = String::with_capacity(kind.len() + 4);
    for c in kind.chars() {
        if c.is_ascii_uppercase() && out.ends_with(|c: char| c.is_ascii_lowercase() || c.is_ascii_digit()) {
            out.push('-');
        }
        out.push(c.to_ascii_lowercase());
    }
    out
}

async fn send_find_hub(core: &Core, device: &Device, command: &Command) -> Result<()> {
    let (Some(url), Some(key)) =
        (device.get_string(&keys::COMMAND_FIND_HUB_URL.name), device.get_string(&keys::COMMAND_FIND_HUB_KEY.name))
    else {
        bail!("Missing device URL or API key");
    };
    let mut target = reqwest::Url::parse(&url).context("Invalid device URL")?;
    let kind = kebab_case(&command.kind);
    target.path_segments_mut().map_err(|()| anyhow::anyhow!("Invalid device URL"))?.pop_if_empty().extend([
        "devices",
        &device.unique_id,
        &kind,
    ]);
    if command.kind == Command::TYPE_POSITION_PERIODIC {
        target.query_pairs_mut().append_pair("interval", &command.get_i32(Command::KEY_FREQUENCY)?.to_string());
    }
    let response = core
        .http
        .post(target)
        .header("Accept", "application/json")
        .bearer_auth(key)
        .send()
        .await
        .map_err(reqwest::Error::without_url)?;
    if !response.status().is_success() {
        bail!("HTTP code {}", response.status().as_u16());
    }
    Ok(())
}

/// The parts of a Google service account file that are needed to sign in.
#[derive(Deserialize)]
struct ServiceAccount {
    project_id: String,
    client_email: String,
    private_key: String,
    token_uri: String,
}

/// An access token for Firebase and the time until which it is good.
pub struct AccessToken {
    text: String,
    expires: i64,
}

async fn firebase_token(core: &Core, account: &ServiceAccount) -> Result<String> {
    #[derive(Deserialize)]
    struct Answer {
        access_token: String,
        expires_in: i64,
    }
    let now = Date::now().millis() / 1000;
    let mut cached = core.firebase_token.lock().await;
    if let Some(token) = cached.as_ref().filter(|token| token.expires > now + 60) {
        return Ok(token.text.clone());
    }
    let assertion = sign_assertion(account, now)?;
    let form = format!("grant_type=urn%3Aietf%3Aparams%3Aoauth%3Agrant-type%3Ajwt-bearer&assertion={assertion}");
    let response = core
        .http
        .post(&account.token_uri)
        .header("Content-Type", "application/x-www-form-urlencoded")
        .body(form)
        .send()
        .await
        .map_err(reqwest::Error::without_url)?;
    if !response.status().is_success() {
        bail!("Google refused the service account with HTTP code {}", response.status().as_u16());
    }
    let answer: Answer = response.json().await.map_err(reqwest::Error::without_url)?;
    let text = answer.access_token;
    *cached = Some(AccessToken { text: text.clone(), expires: now + answer.expires_in });
    Ok(text)
}

fn sign_assertion(account: &ServiceAccount, now: i64) -> Result<String> {
    let body: String = account.private_key.lines().filter(|line| !line.starts_with("-----")).collect();
    let der = STANDARD.decode(body.trim()).context("the private key of the service account is not readable")?;
    let key = signature::RsaKeyPair::from_pkcs8(&der)
        .map_err(|_| anyhow::anyhow!("the private key of the service account is not valid"))?;
    let claims = json!({
        "iss": account.client_email, "scope": FIREBASE_SCOPE, "aud": account.token_uri, "iat": now, "exp": now + 3600,
    });
    let header = json!({ "alg": "RS256", "typ": "JWT" });
    let content =
        format!("{}.{}", URL_SAFE_NO_PAD.encode(header.to_string()), URL_SAFE_NO_PAD.encode(claims.to_string()));
    let mut signed = vec![0; key.public().modulus_len()];
    key.sign(&signature::RSA_PKCS1_SHA256, &rand::SystemRandom::new(), content.as_bytes(), &mut signed)
        .map_err(|_| anyhow::anyhow!("cannot sign with the key of the service account"))?;
    Ok(format!("{content}.{}", URL_SAFE_NO_PAD.encode(signed)))
}

async fn send_firebase(core: &Core, device: &Device, command: &Command) -> Result<()> {
    /// Firebase installation IDs have this length. Registration tokens are longer.
    const INSTALLATION_ID_LENGTH: usize = 22;
    let tokens = tokens(device)?;
    let account = core
        .config
        .get_string(&keys::COMMAND_CLIENT_SERVICE_ACCOUNT)
        .context("command.client.serviceAccount is not set")?;
    let account: ServiceAccount =
        serde_json::from_str(&account).map_err(|_| anyhow::anyhow!("command.client.serviceAccount is not readable"))?;
    let access = firebase_token(core, &account).await?;
    let url = format!("{}/v1/projects/{}/messages:send", core.push_urls.firebase, account.project_id);
    let mut failure = None;
    for token in tokens {
        let target = if token.len() == INSTALLATION_ID_LENGTH { "fid" } else { "token" };
        let body = json!({ "message": {
            target: token,
            "data": message_data(device, command)?,
            "android": { "priority": "high" },
            "apns": {
                "headers": { "apns-push-type": "background", "apns-priority": "5" },
                "payload": { "aps": { "content-available": 1 } },
            },
        }});
        let response = core.http.post(&url).bearer_auth(&access).json(&body).send().await;
        let response = response.map_err(reqwest::Error::without_url)?;
        if !response.status().is_success() {
            let status = response.status().as_u16();
            let answer: Json = response.json().await.unwrap_or_default();
            let message = answer["error"]["message"].as_str().map(str::to_owned);
            failure.get_or_insert(message.unwrap_or_else(|| format!("HTTP code {status}")));
        }
    }
    failure.map_or(Ok(()), |message| bail!(message))
}

/// Addresses of the push services, which tests replace.
pub struct PushUrls {
    pub traccar: String,
    pub firebase: String,
}

impl Default for PushUrls {
    fn default() -> Self {
        Self { traccar: TRACCAR_URL.to_owned(), firebase: FIREBASE_URL.to_owned() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_commands_for_find_hub() {
        assert_eq!(kebab_case("positionSingle"), "position-single");
        assert_eq!(kebab_case("positionStop"), "position-stop");
        assert_eq!(kebab_case("custom"), "custom");
    }

    #[test]
    fn phones_get_the_interval_as_text() {
        let device = Device { unique_id: "42".to_owned(), ..Device::default() };
        let mut command = Command::new(1, Command::TYPE_POSITION_PERIODIC);
        command.set(Command::KEY_FREQUENCY, 60);
        let expected = json!({ "command": "positionPeriodic", "deviceId": "42", "interval": "60" });
        assert_eq!(message_data(&device, &command).unwrap(), expected);
    }
}
