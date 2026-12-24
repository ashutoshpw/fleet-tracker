// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2022 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust; the same rules as `packages/api/src/auth`.

//! Finds out who a request belongs to, from its session cookie or a signed token.

use anyhow::{Context as _, Result, bail};
use axum::http::{HeaderMap, header};
use base64::Engine as _;
use base64::alphabet;
use base64::engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig};
use fleet_core::date::Date;
use fleet_core::keys;
use ring::signature;
use serde::Deserialize;
use serde_json::Value as Json;
use sha2::{Digest as _, Sha256};
use sqlx::Row as _;
use sqlx::postgres::PgRow;
use subtle::ConstantTimeEq as _;

use crate::app::Core;
use crate::db;

const SESSION_COOKIE: &str = "JSESSIONID";
/// Traccar's user for the service account token, which has no row in `tc_users`.
const SERVICE_ACCOUNT_ID: i64 = 9_000_000_000_000_000_000;
const DEFAULT_SESSION_SECONDS: i64 = 30 * 86_400;
/// How stale the stored expiration may get before a request extends it.
const EXTEND_AFTER_MILLIS: i64 = 3_600_000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Login {
    pub user_id: i64,
    pub tenant: i64,
    pub administrator: bool,
    pub expiration: Option<Date>,
    pub token_id: Option<i64>,
}

/// Compares secrets without telling through its timing how much of them is right.
pub fn same_secret(first: &str, second: &str) -> bool {
    Sha256::digest(first).ct_eq(&Sha256::digest(second)).into()
}

fn cookie<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    let values = headers.get_all(header::COOKIE).iter().filter_map(|value| value.to_str().ok());
    let mut pairs = values.flat_map(|value| value.split(';')).filter_map(|part| part.split_once('='));
    pairs.find(|(key, value)| key.trim() == name && !value.trim().is_empty()).map(|(_, value)| value.trim())
}

fn host_name(url: &str) -> Option<String> {
    reqwest::Url::parse(url).ok()?.host_str().map(str::to_lowercase)
}

/// Whether a browser page may use a session: from the origin that signed in, or from the same host.
fn is_origin_valid(headers: &HeaderMap, signed_in_from: Option<&str>) -> bool {
    let Some(origin) = headers.get(header::ORIGIN) else { return true };
    let Ok(origin) = origin.to_str() else { return false };
    if let Some(expected) = signed_in_from {
        return expected == origin;
    }
    let host = headers.get(header::HOST).and_then(|host| host.to_str().ok());
    let host = host.and_then(|host| host_name(&format!("http://{host}")));
    host.is_some() && host == host_name(origin)
}

/// The content of a token, with Traccar's short names.
#[derive(Debug, Deserialize)]
struct TokenData {
    #[serde(default)]
    i: i64,
    #[serde(default)]
    u: i64,
    e: Json,
    p: Option<String>,
}

impl TokenData {
    fn expiration(&self) -> Result<Date> {
        match &self.e {
            Json::Number(millis) => millis.as_i64().map(Date::new).context("invalid expiration"),
            Json::String(text) => Date::parse_iso(text),
            _ => bail!("the token has no expiration"),
        }
    }
}

/// Accepts both base64 alphabets, with and without padding, as Java's decoder does.
fn decode_base64(text: &str) -> Result<Vec<u8>> {
    let options = GeneralPurposeConfig::new()
        .with_decode_padding_mode(DecodePaddingMode::Indifferent)
        .with_decode_allow_trailing_bits(true);
    let text = text.trim().replace('+', "-").replace('/', "_");
    Ok(GeneralPurpose::new(&alphabet::URL_SAFE, options).decode(text)?)
}

/// Checks the layout and the signature: length, signature, data.
fn verify_token(token: &str, public_key: &[u8]) -> Result<TokenData> {
    let bytes = decode_base64(token)?;
    let (&length, rest) = bytes.split_first().context("the token is empty")?;
    let (signed, data) = rest.split_at_checked(length as usize).context("the token is too short")?;
    // The key is stored with a description in front. The point itself is the last 65 bytes.
    let point = public_key.len().checked_sub(65).and_then(|start| public_key.get(start..)).context("bad public key")?;
    signature::UnparsedPublicKey::new(&signature::ECDSA_P256_SHA256_ASN1, point)
        .verify(data, signed)
        .map_err(|_| anyhow::anyhow!("Invalid signature"))?;
    serde_json::from_slice(data).context("the token is not readable")
}

impl Core {
    /// The user of a request: from `token` if there is one, then from the headers. `None` for a visitor.
    pub async fn login(&self, headers: &HeaderMap, token: Option<&str>) -> Result<Option<Login>> {
        if let Some(token) = token {
            return self.login_by_token(token).await.map(Some);
        }
        if let Some(value) = headers.get(header::AUTHORIZATION) {
            let (scheme, credentials) = value.to_str()?.split_once(' ').context("Unsupported authorization scheme")?;
            if !scheme.eq_ignore_ascii_case("bearer") {
                bail!("Unsupported authorization scheme");
            }
            return self.login_by_token(credentials).await.map(Some);
        }
        self.login_by_session(headers).await
    }

    fn service_account(&self) -> Login {
        Login {
            user_id: SERVICE_ACCOUNT_ID,
            tenant: self.cache.first_tenant(),
            administrator: true,
            expiration: None,
            token_id: None,
        }
    }

    async fn login_by_session(&self, headers: &HeaderMap) -> Result<Option<Login>> {
        let Some(id) = cookie(headers, SESSION_COOKIE) else { return Ok(None) };
        let hash = hex::encode(Sha256::digest(id));
        let row = sqlx::query(
            "SELECT s.userid, s.expiresat, s.attributes AS session, u.tenantid, u.administrator, u.disabled, \
             u.expirationtime, t.disabled AS tenantdisabled FROM fleet_sessions AS s \
             LEFT JOIN tc_users AS u ON u.id = s.userid LEFT JOIN fleet_tenants AS t ON t.id = u.tenantid \
             WHERE s.idhash = $1 AND s.expiresat > now()",
        )
        .bind(&hash)
        .fetch_optional(&self.pool)
        .await?;
        let Some(row) = row else { return Ok(None) };
        let session: Json = row.try_get("session")?;
        if !is_origin_valid(headers, session["origin"].as_str()) {
            return Ok(None);
        }
        let expiration = session["expiration"].as_str().map(Date::parse_iso).transpose()?;
        if expiration.is_some_and(|time| time < Date::now()) {
            sqlx::query("DELETE FROM fleet_sessions WHERE idhash = $1").bind(&hash).execute(&self.pool).await?;
            return Ok(None);
        }
        if session["serviceAccount"] == true {
            return Ok(Some(self.service_account()));
        }
        let user_id: Option<i64> = row.try_get("userid")?;
        let Some(user_id) = user_id.filter(|_| row.try_get::<i64, _>("tenantid").is_ok()) else { return Ok(None) };
        let token_id = session["tokenId"].as_str().map(str::parse).transpose()?;
        let login = read_user(&row, user_id, expiration, token_id)?;
        if let Some(token_id) = token_id {
            self.check_revoked(token_id).await?;
        }
        self.extend_session(&hash, db::date(row.try_get("expiresat")?)).await?;
        Ok(Some(login))
    }

    /// Moves the end of a session forward while it is in use.
    async fn extend_session(&self, hash: &str, expires: Option<Date>) -> Result<()> {
        let seconds = Some(self.config.get_i64(&keys::WEB_SESSION_TIMEOUT)).filter(|seconds| *seconds > 0);
        let timeout = seconds.unwrap_or(DEFAULT_SESSION_SECONDS).saturating_mul(1000);
        let extended = Date::now().plus_millis(timeout);
        let gained = extended.millis() - expires.map_or(0, Date::millis);
        if gained > EXTEND_AFTER_MILLIS.min(timeout / 10) {
            sqlx::query("UPDATE fleet_sessions SET expiresat = $2 WHERE idhash = $1")
                .bind(hash)
                .bind(extended.to_utc())
                .execute(&self.pool)
                .await?;
        }
        Ok(())
    }

    async fn login_by_token(&self, token: &str) -> Result<Login> {
        if let Some(expected) = self.config.get_string(&keys::WEB_SERVICE_ACCOUNT_TOKEN)
            && !expected.is_empty()
            && same_secret(&expected, token)
        {
            return Ok(self.service_account());
        }
        let data = verify_token(token, &self.token_key().await?)?;
        if !matches!(data.p.as_deref(), None | Some("a")) {
            bail!("Invalid token purpose");
        }
        let expiration = data.expiration()?;
        if expiration < Date::now() {
            bail!("Token has expired");
        }
        self.check_revoked(data.i).await?;
        let row = sqlx::query(
            "SELECT u.tenantid, u.administrator, u.disabled, u.expirationtime, t.disabled AS tenantdisabled \
             FROM tc_users AS u LEFT JOIN fleet_tenants AS t ON t.id = u.tenantid WHERE u.id = $1",
        )
        .bind(data.u)
        .fetch_optional(&self.pool)
        .await?
        .context("Unknown account")?;
        read_user(&row, data.u, Some(expiration), Some(data.i))
    }

    /// The public half of the key that the API signs tokens with. The API creates it with its first token.
    async fn token_key(&self) -> Result<Vec<u8>> {
        let mut key = self.token_key.lock().await;
        if key.is_none() {
            *key = sqlx::query_scalar("SELECT publickey FROM tc_keystore ORDER BY id LIMIT 1")
                .fetch_optional(&self.pool)
                .await?;
        }
        key.clone().context("no tokens have been issued yet")
    }

    async fn check_revoked(&self, token_id: i64) -> Result<()> {
        let found: Option<i64> = sqlx::query_scalar("SELECT id FROM tc_revoked_tokens WHERE id = $1")
            .bind(token_id)
            .fetch_optional(&self.pool)
            .await?;
        if found.is_some() {
            bail!("Token has been revoked");
        }
        Ok(())
    }

    /// Java `PermissionsService.checkPermission(Device.class, ...)`, within the user's tenant.
    pub fn may_see_device(&self, login: &Login, device_id: i64) -> bool {
        let Some(entry) = self.cache.entry(device_id).filter(|entry| entry.tenant == login.tenant) else {
            return false;
        };
        login.administrator || self.cache.visible_to(entry.id).contains(&login.user_id)
    }
}

/// Reads the user of a login and refuses accounts that may not sign in.
fn read_user(row: &PgRow, user_id: i64, expiration: Option<Date>, token_id: Option<i64>) -> Result<Login> {
    let is_set = |column: &str| -> sqlx::Result<bool> { Ok(row.try_get::<Option<bool>, _>(column)?.unwrap_or(false)) };
    if is_set("disabled")? {
        bail!("User is disabled");
    }
    let user_expiration = db::date(row.try_get("expirationtime")?);
    if user_expiration.is_some_and(|time| Date::now() > time) {
        bail!("User has expired");
    }
    if is_set("tenantdisabled")? {
        bail!("Tenant is disabled");
    }
    Ok(Login {
        user_id,
        tenant: row.try_get("tenantid")?,
        administrator: is_set("administrator")?,
        expiration: [expiration, user_expiration].into_iter().flatten().min(),
        token_id,
    })
}

#[cfg(test)]
mod tests {
    use axum::http::HeaderValue;
    use base64::engine::general_purpose::URL_SAFE_NO_PAD;
    use ring::rand::SystemRandom;
    use ring::signature::{ECDSA_P256_SHA256_ASN1_SIGNING, EcdsaKeyPair, KeyPair as _};

    use super::*;

    fn headers(values: &[(header::HeaderName, &'static str)]) -> HeaderMap {
        values.iter().map(|(name, value)| (name.clone(), HeaderValue::from_static(value))).collect()
    }

    #[test]
    fn reads_tokens_of_the_api() {
        let random = SystemRandom::new();
        let key = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, &random).unwrap();
        let key = EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, key.as_ref(), &random).unwrap();
        let data = br#"{"i":9223372036854775807,"u":5,"e":"2030-01-02T03:04:05.000+00:00","p":"a"}"#;
        let signed = key.sign(&random, data).unwrap();
        let mut bytes = vec![signed.as_ref().len() as u8];
        bytes.extend_from_slice(signed.as_ref());
        bytes.extend_from_slice(data);

        // The database has the key with a description of 26 bytes in front.
        let mut public_key = vec![0; 26];
        public_key.extend_from_slice(key.public_key().as_ref());
        let token = verify_token(&URL_SAFE_NO_PAD.encode(&bytes), &public_key).unwrap();
        assert_eq!((token.i, token.u, token.p.as_deref()), (i64::MAX, 5, Some("a")));
        assert_eq!(token.expiration().unwrap().to_iso(), "2030-01-02T03:04:05.000+00:00");

        *bytes.last_mut().unwrap() ^= 1;
        assert!(verify_token(&URL_SAFE_NO_PAD.encode(&bytes), &public_key).is_err());
        for bad in ["", "AA", "/w", "%%"] {
            assert!(verify_token(bad, &public_key).is_err(), "{bad}");
        }
    }

    #[test]
    fn sessions_work_only_from_their_origin() {
        let own = headers(&[(header::HOST, "fleet.test:8082"), (header::ORIGIN, "http://fleet.test")]);
        assert!(is_origin_valid(&own, None));
        assert!(!is_origin_valid(&own, Some("http://other.test")));
        assert!(is_origin_valid(&own, Some("http://fleet.test")));
        let foreign = headers(&[(header::HOST, "fleet.test"), (header::ORIGIN, "http://evil.test")]);
        assert!(!is_origin_valid(&foreign, None));
        assert!(is_origin_valid(&HeaderMap::new(), None));
        assert!(!is_origin_valid(&headers(&[(header::ORIGIN, "null")]), None));
    }

    #[test]
    fn finds_the_cookie() {
        let headers = headers(&[(header::COOKIE, "a=b; JSESSIONID= x=y ; c")]);
        assert_eq!(cookie(&headers, SESSION_COOKIE), Some("x=y"));
        assert_eq!(cookie(&headers, "d"), None);
    }
}
