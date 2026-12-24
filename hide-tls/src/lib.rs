//! Whose certificates Hide's own connections to the internet accept.
//!
//! A company that inspects TLS answers every address with a certificate its
//! own root signed, and puts that root in the trust store of the computers
//! it manages. So a certificate is good here when the roots compiled into
//! Hide vouch for it, or when the operating system does. The compiled-in
//! roots are asked first: a connection they vouch for never waits on the
//! system's store, and a machine whose store is missing or empty still
//! connects (`docs/adr/0075-outbound-tls-trust.md`).
//!
//! [`client_config`] serves a caller that takes a rustls configuration,
//! [`verifier`] one that builds its own, and [`https::agent`] makes the
//! HTTPS client; no other crate names a root certificate.

pub mod https;

use std::error::Error;
use std::sync::{Arc, LazyLock};

use rustls::client::WebPkiServerVerifier;
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::CryptoProvider;
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{ClientConfig, DigitallySignedStruct, RootCertStore, SignatureScheme};

/// The one configuration of Hide's outbound TLS, with no ALPN: a WebSocket
/// or an HTTP/1.1 request.
pub fn client_config() -> Arc<ClientConfig> {
    static CONFIG: LazyLock<Arc<ClientConfig>> = LazyLock::new(|| {
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        Arc::new(
            ClientConfig::builder_with_provider(Arc::clone(&provider))
                .with_safe_default_protocol_versions()
                .expect("ring serves TLS 1.2 and 1.3")
                // The name of rustls's door for a verifier of one's own;
                // this one accepts nothing neither judge vouches for.
                .dangerous()
                .with_custom_certificate_verifier(verifier(provider))
                .with_no_client_auth(),
        )
    });
    Arc::clone(&CONFIG)
}

/// The judge behind [`client_config`], for a client that builds its own
/// configuration around it.
pub fn verifier(provider: Arc<CryptoProvider>) -> Arc<dyn ServerCertVerifier> {
    let roots = RootCertStore {
        roots: webpki_roots::TLS_SERVER_ROOTS.to_vec(),
    };
    Arc::new(Judge::new(roots, provider))
}

/// Whether `error`, or anything it came from, is a server certificate this
/// machine does not accept: the network was reached, and checking it again
/// helps nobody.
pub fn certificate_refused(error: &(dyn Error + 'static)) -> bool {
    if let Some(error) = error.downcast_ref::<rustls::Error>() {
        return matches!(error, rustls::Error::InvalidCertificate(_));
    }
    // An io::Error's `source` skips the error it wraps, and ureq's names
    // none at all.
    let within = if let Some(error) = error.downcast_ref::<std::io::Error>() {
        error
            .get_ref()
            .map(|within| within as &(dyn Error + 'static))
    } else {
        match error.downcast_ref::<ureq::Error>() {
            Some(ureq::Error::Io(error)) => Some(error as &(dyn Error + 'static)),
            Some(ureq::Error::Rustls(error)) => Some(error as &(dyn Error + 'static)),
            _ => error.source(),
        }
    };
    within.is_some_and(certificate_refused)
}

/// Runs `ask`, which reads the system's store and on Windows may wait on the
/// network for ten seconds, with this thread's other tasks handed to another
/// one. rustls asks for its answer in the middle of a handshake, so it
/// cannot be awaited; a runtime of one thread has nothing to hand on.
fn off_the_worker<T>(ask: impl FnOnce() -> T) -> T {
    use tokio::runtime::{Handle, RuntimeFlavor};
    match Handle::try_current() {
        Ok(runtime) if runtime.runtime_flavor() == RuntimeFlavor::MultiThread => {
            tokio::task::block_in_place(ask)
        }
        _ => ask(),
    }
}

/// The compiled-in roots, then the operating system.
#[derive(Debug)]
struct Judge {
    bundled: Arc<WebPkiServerVerifier>,
    provider: Arc<CryptoProvider>,
}

impl Judge {
    fn new(roots: RootCertStore, provider: Arc<CryptoProvider>) -> Self {
        Self {
            bundled: WebPkiServerVerifier::builder_with_provider(
                Arc::new(roots),
                Arc::clone(&provider),
            )
            .build()
            .expect("the compiled-in roots are not empty"),
            provider,
        }
    }
}

impl ServerCertVerifier for Judge {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        intermediates: &[CertificateDer<'_>],
        server_name: &ServerName<'_>,
        ocsp_response: &[u8],
        now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        let refused = match self.bundled.verify_server_cert(
            end_entity,
            intermediates,
            server_name,
            ocsp_response,
            now,
        ) {
            Ok(verified) => return Ok(verified),
            Err(refused) => refused,
        };
        // Read anew each time, so a root the operator just installed counts
        // on the next attempt without a restart. A system with no store to
        // read has nothing to add to the refusal.
        off_the_worker(|| {
            let Ok(system) = rustls_platform_verifier::Verifier::new(Arc::clone(&self.provider))
            else {
                return Err(refused);
            };
            system.verify_server_cert(end_entity, intermediates, server_name, ocsp_response, now)
        })
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        self.bundled.verify_tls12_signature(message, cert, dss)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        self.bundled.verify_tls13_signature(message, cert, dss)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.bundled.supported_verify_schemes()
    }
}

#[cfg(test)]
mod tests {
    use rustls::pki_types::pem::PemObject;

    use super::*;

    /// What the compiled-in roots vouch for is good on a computer whose
    /// system does not know the root: here the made-up company's stands in
    /// for one of them, which no system has.
    #[test]
    fn a_compiled_in_root_is_enough_without_the_system() {
        let certificate = |pem: &[u8]| CertificateDer::from_pem_slice(pem).unwrap();
        let mut roots = RootCertStore::empty();
        roots
            .add(certificate(include_bytes!(
                "../tests/fixtures/company-root.pem"
            )))
            .unwrap();
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        Judge::new(roots, provider)
            .verify_server_cert(
                &certificate(include_bytes!("../tests/fixtures/localhost.pem")),
                &[],
                &ServerName::try_from("localhost").unwrap(),
                &[],
                UnixTime::now(),
            )
            .unwrap();
    }
}
