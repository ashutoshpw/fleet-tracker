//! Settings of the server: Traccar's keys plus the variables that only Fleet has.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use anyhow::{Context as _, Result, bail};
use fleet_core::config::Config;
use fleet_core::keys;

use crate::notify::NOTIFICATORS;

/// Which device ports are opened when nobody has chosen in the protocol settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DevicePorts {
    /// OsmAnd and the protocols that the configuration names.
    Named,
    /// Every protocol, as Traccar does.
    All,
}

/// Certificate and key files for `<protocol>.ssl`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TlsFiles {
    pub certificate: PathBuf,
    pub key: PathBuf,
}

#[derive(Clone, Debug)]
pub struct Settings {
    pub config: Arc<Config>,
    pub database_url: String,
    pub web_origin: Option<String>,
    pub internal_secret: Option<String>,
    pub device_ports: DevicePorts,
    pub tls: Option<TlsFiles>,
    /// Open device connections, for all protocols together.
    pub max_connections: usize,
    /// Open device connections from one address. Zero means no limit.
    pub max_connections_per_address: usize,
}

const DEFAULT_MAX_CONNECTIONS: usize = 20_000;

impl Settings {
    pub fn load() -> Result<Self> {
        let variables: Vec<(String, String)> =
            std::env::vars_os().filter_map(|(k, v)| Some((k.into_string().ok()?, v.into_string().ok()?))).collect();
        let xml = match variables.iter().find(|(name, value)| name == "FLEET_CONFIG" && !value.is_empty()) {
            Some((_, path)) => Some(
                std::fs::read_to_string(path).with_context(|| format!("cannot read the FLEET_CONFIG file {path}"))?,
            ),
            None => None,
        };
        Self::from_parts(xml.as_deref(), variables)
    }

    pub fn from_parts(xml: Option<&str>, variables: impl IntoIterator<Item = (String, String)>) -> Result<Self> {
        let variables: HashMap<String, String> = variables.into_iter().collect();
        let text = |name: &str| variables.get(name).map(|value| value.trim().to_owned()).filter(|v| !v.is_empty());
        let mut config = xml.map(Config::from_xml).transpose()?.unwrap_or_default().with_environment(variables.clone());
        // The jobs deliver most channels and leave out those that aren't set up there.
        if !config.has(&keys::NOTIFICATOR_TYPES) {
            config.set(&keys::NOTIFICATOR_TYPES.name, NOTIFICATORS);
        }

        // The server keeps settings and prepared statements in its sessions, which a transaction pooler would lose.
        let database_url = match text("DATABASE_URL_DIRECT").or_else(|| text("DATABASE_URL")) {
            Some(url) => url,
            None => jdbc_url(&config).context("DATABASE_URL is not set")?,
        };
        let device_ports = match text("FLEET_DEVICE_PORTS").map(|value| value.to_lowercase()).as_deref() {
            None | Some("named") => DevicePorts::Named,
            Some("all") => DevicePorts::All,
            Some(other) => bail!("FLEET_DEVICE_PORTS must be `all` or `named`, not `{other}`"),
        };
        let tls = match (text("FLEET_TLS_CERT"), text("FLEET_TLS_KEY")) {
            (Some(certificate), Some(key)) => Some(TlsFiles { certificate: certificate.into(), key: key.into() }),
            (None, None) => None,
            _ => bail!("FLEET_TLS_CERT and FLEET_TLS_KEY belong together"),
        };
        let number = |name: &str, default: usize| -> Result<usize> {
            text(name).map_or(Ok(default), |value| value.parse().with_context(|| format!("{name} is not a number")))
        };
        Ok(Self {
            database_url,
            web_origin: text("FLEET_WEB_ORIGIN").map(|origin| origin.trim_end_matches('/').to_owned()),
            internal_secret: text("FLEET_INTERNAL_SECRET"),
            device_ports,
            tls,
            max_connections: number("FLEET_MAX_CONNECTIONS", DEFAULT_MAX_CONNECTIONS)?,
            max_connections_per_address: number("FLEET_MAX_CONNECTIONS_PER_ADDRESS", 0)?,
            config: Arc::new(config),
        })
    }
}

/// The database of a Traccar configuration file, whose URL starts with `jdbc:`.
fn jdbc_url(config: &Config) -> Option<String> {
    let url = config.get_string(&keys::DATABASE_URL)?;
    let address = url.trim().strip_prefix("jdbc:")?.strip_prefix("postgresql://")?.to_owned();
    let encode = |text: String| -> String {
        text.bytes()
            .map(|b| match b {
                b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' => (b as char).to_string(),
                _ => format!("%{b:02X}"),
            })
            .collect()
    };
    let user = encode(config.get_string(&keys::DATABASE_USER).unwrap_or_default());
    let password = encode(config.get_string(&keys::DATABASE_PASSWORD).unwrap_or_default());
    Some(format!("postgres://{user}:{password}@{address}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings(variables: &[(&str, &str)]) -> Result<Settings> {
        Settings::from_parts(None, variables.iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned())))
    }

    #[test]
    fn prefers_the_direct_database() {
        let both = settings(&[("DATABASE_URL", "postgres://pooled"), ("DATABASE_URL_DIRECT", "postgres://direct")]);
        assert_eq!(both.unwrap().database_url, "postgres://direct");
        assert_eq!(settings(&[("DATABASE_URL", "postgres://a")]).unwrap().database_url, "postgres://a");
        assert!(settings(&[]).is_err());
    }

    #[test]
    fn reads_the_database_of_a_traccar_file() {
        let xml = r"<properties><entry key='database.url'>jdbc:postgresql://db:5432/traccar</entry>
            <entry key='database.user'>me</entry><entry key='database.password'>a/b</entry></properties>";
        let settings = Settings::from_parts(Some(xml), []).unwrap();
        assert_eq!(settings.database_url, "postgres://me:a%2Fb@db:5432/traccar");
        assert_eq!(settings.device_ports, DevicePorts::Named);
    }

    #[test]
    fn refuses_unclear_values() {
        let url = ("DATABASE_URL", "postgres://a");
        assert!(settings(&[url, ("FLEET_DEVICE_PORTS", "some")]).is_err());
        assert!(settings(&[url, ("FLEET_TLS_CERT", "/a.pem")]).is_err());
        assert!(settings(&[url, ("FLEET_MAX_CONNECTIONS", "many")]).is_err());
    }
}
