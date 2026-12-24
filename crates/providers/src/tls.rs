//! One TLS setup for every client: rustls with ring, the Mozilla roots and the machine's own.

use std::sync::{Arc, Once};

use anyhow::Result;
use rustls::crypto::CryptoProvider;
use rustls::{ClientConfig, RootCertStore};

// Marked as deprecated because it lacks post-quantum key exchange. The replacement needs a C toolchain.
#[allow(deprecated)]
fn provider() -> CryptoProvider {
    rustls::crypto::ring::default_provider()
}

/// Some libraries ask rustls for the process default, which has to be chosen when several are compiled in.
pub fn install_provider() {
    static INSTALL: Once = Once::new();
    INSTALL.call_once(|| {
        // An error means that the program has already chosen one.
        let _ = provider().install_default();
    });
}

pub fn client_config() -> Result<Arc<ClientConfig>> {
    let mut roots = RootCertStore { roots: webpki_roots::TLS_SERVER_ROOTS.to_vec() };
    roots.add_parsable_certificates(rustls_native_certs::load_native_certs().certs);
    let config = ClientConfig::builder_with_provider(Arc::new(provider())).with_safe_default_protocol_versions()?;
    Ok(Arc::new(config.with_root_certificates(roots).with_no_client_auth()))
}

/// Certificates from the file in `SSL_CERT_FILE`, for libraries that take extra roots only as text.
pub fn extra_roots() -> Option<String> {
    std::fs::read_to_string(std::env::var_os("SSL_CERT_FILE")?).ok()
}
