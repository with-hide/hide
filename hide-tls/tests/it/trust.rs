use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::Arc;

use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer};
use rustls::{ServerConfig, ServerConnection, StreamOwned};

/// Answers one HTTPS request at `https://localhost` with a certificate the
/// made-up company signed, on a thread that ends with that request.
fn answer_once() -> (String, std::thread::JoinHandle<()>) {
    let config =
        ServerConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(
                vec![
                    CertificateDer::from_pem_slice(include_bytes!("../fixtures/localhost.pem"))
                        .unwrap(),
                ],
                PrivateKeyDer::from_pem_slice(include_bytes!("../fixtures/localhost.key.pem"))
                    .unwrap(),
            )
            .unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!(
        "https://localhost:{}/",
        listener.local_addr().unwrap().port()
    );
    let served = std::thread::spawn(move || {
        let (socket, _) = listener.accept().unwrap();
        let connection = ServerConnection::new(Arc::new(config)).unwrap();
        let mut stream = StreamOwned::new(connection, socket);
        let mut request = Vec::new();
        while !request.ends_with(b"\r\n\r\n") {
            let mut byte = [0];
            // A client that refuses the certificate leaves here.
            match stream.read(&mut byte) {
                Ok(1) => request.push(byte[0]),
                _ => return,
            }
        }
        stream
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\nConnection: close\r\n\r\nhello")
            .unwrap();
    });
    (url, served)
}

fn get(url: &str) -> Result<String, ureq::Error> {
    hide_tls::https::agent(ureq::Agent::config_builder().proxy(None).build())
        .get(url)
        .call()?
        .body_mut()
        .read_to_string()
}

#[test]
fn a_certificate_neither_judge_vouches_for_is_refused_and_told_from_a_network_failure() {
    let (url, served) = answer_once();
    let refused = get(&url).unwrap_err();
    assert!(hide_tls::certificate_refused(&refused), "{refused}");
    served.join().unwrap();

    let free = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap();
    let unreached = get(&format!("https://localhost:{}/", free.port())).unwrap_err();
    assert!(!hide_tls::certificate_refused(&unreached), "{unreached}");
}

/// The role [`a_root_the_system_trusts_is_accepted`] runs in a process of
/// its own, whose environment names the company's root. On macOS and
/// Windows it is run by hand on a throwaway machine whose trust store was
/// given the root.
#[test]
#[ignore = "needs the made-up company's root in the system's trust store"]
fn reads_through_the_company_root() {
    let (url, served) = answer_once();
    assert_eq!(get(&url).unwrap(), "hello");
    served.join().unwrap();
}

/// Linux alone takes a root from a file its environment names; macOS and
/// Windows would need the account's own trust settings changed.
#[cfg(target_os = "linux")]
#[test]
fn a_root_the_system_trusts_is_accepted() {
    let ran = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "trust::reads_through_the_company_root",
            "--ignored",
        ])
        .env(
            "SSL_CERT_FILE",
            concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/tests/fixtures/company-root.pem"
            ),
        )
        .output()
        .unwrap();
    let out = String::from_utf8_lossy(&ran.stdout);
    assert!(ran.status.success() && out.contains("1 passed"), "{out}");
}
