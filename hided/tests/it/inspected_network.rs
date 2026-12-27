//! A network that inspects TLS, as a company's security program does: every
//! address answers with a certificate the company's own root signed. The
//! relay here is the production one behind a proxy that ends TLS that way
//! (`docs/adr/0075-outbound-tls-trust.md`).

use std::sync::Arc;
use std::time::Duration;

use hide_relay_protocol::bot::BotInvite;
use hide_relay_protocol::noise::NoiseKeypair;
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer};
use serde_json::json;
use tokio::net::{TcpListener, TcpStream};
use tokio_rustls::TlsAcceptor;

use crate::access::{Tool, Window, daemon_env};
use crate::bot_relay::Relay;

const UNTRUSTED: &str = "relay_certificate_untrusted";

/// `relay` as this network answers for it, at `wss://localhost`.
struct Inspected {
    url: String,
    task: tokio::task::JoinHandle<()>,
    _relay: Relay,
}

impl Drop for Inspected {
    fn drop(&mut self) {
        self.task.abort();
    }
}

impl Inspected {
    async fn start() -> Self {
        let relay = Relay::start().await;
        let upstream = relay.url["ws://".len()..relay.url.len() - "/ws".len()].to_owned();
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let config = rustls::ServerConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(
                vec![
                    CertificateDer::from_pem_slice(include_bytes!(
                        "../../../hide-tls/tests/fixtures/localhost.pem"
                    ))
                    .unwrap(),
                ],
                PrivateKeyDer::from_pem_slice(include_bytes!(
                    "../../../hide-tls/tests/fixtures/localhost.key.pem"
                ))
                .unwrap(),
            )
            .unwrap();
        let acceptor = TlsAcceptor::from(Arc::new(config));
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let task = tokio::spawn(async move {
            let mut carried = tokio::task::JoinSet::new();
            loop {
                let (client, _) = listener.accept().await.unwrap();
                let (acceptor, upstream) = (acceptor.clone(), upstream.clone());
                carried.spawn(async move {
                    // A client that does not trust the certificate ends here.
                    let Ok(mut client) = acceptor.accept(client).await else {
                        return;
                    };
                    let mut relay = TcpStream::connect(upstream).await.unwrap();
                    let _ = tokio::io::copy_bidirectional(&mut client, &mut relay).await;
                });
            }
        });
        Self {
            url: format!("wss://localhost:{port}/ws"),
            task,
            _relay: relay,
        }
    }
}

/// On a computer that was never given the company's root, what is refused
/// says it is the certificate, not the network.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_relay_certificate_no_one_vouches_for_is_named_as_the_reason() {
    let network = Inspected::start().await;
    let root = tempfile::tempdir().unwrap();
    let mut env = daemon_env(root.path());
    env.relay_url = network.url.clone();
    let running = hided::start_daemon(env).await.unwrap();

    let asked = tokio::time::timeout(
        Duration::from_secs(20),
        running.mobile.answer_cli(
            hided::mobile::command::Ask::Pair,
            hided::pairing::Caller::Operator,
        ),
    )
    .await
    .expect("a refused certificate ends the wait for the relay");
    assert_eq!(asked["ok"], false, "{asked}");
    assert_eq!(asked["reason"], UNTRUSTED, "{asked}");

    let mut window = Window::open(&running).await;
    window.send("mobile_show_code", json!({})).await;
    window
        .mobile(|mobile| {
            mobile["relay"] == json!({"state": "retrying", "reason": UNTRUSTED})
                && mobile["qr"].is_null()
        })
        .await;
    running.stop();

    let noise = NoiseKeypair::from_secret(&[7; 32]).unwrap().public_key();
    let device = hide_relay_protocol::admission::DeviceKey::from_seed(&[7; 32]).public_key();
    let invite = BotInvite::new(&device, &noise, &[7; 16])
        .unwrap()
        .encode()
        .unwrap();
    Tool::new(&root.path().join("outside"), "home")
        .run_with(
            &["bot", "join", &invite, "--json"],
            &[("HIDE_RELAY_URL", network.url.as_str())],
        )
        .refused(UNTRUSTED);
}

/// On a computer whose system was given the company's root, the phone relay
/// carries the daemon and an outside tool as on any other network. Linux
/// only: it reads the root from the file `SSL_CERT_FILE` names, where macOS
/// and Windows would need the account's own trust settings changed.
#[cfg(target_os = "linux")]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_root_the_system_trusts_carries_the_relay() {
    let network = Inspected::start().await;
    let company = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../hide-tls/tests/fixtures/company-root.pem"
    );
    let trusting = [
        ("SSL_CERT_FILE", company),
        ("HIDE_RELAY_URL", network.url.as_str()),
        ("HIDE_TAILSCALE_BIN", "/no-tailscale"),
    ];
    let root = crate::fixtures::fixture_root("hide-inspected-");
    let home = root.path().join("home");
    let _owner = crate::fixtures::own_fixture_home(&home);
    let state = root.path().join("state");
    let machine = Tool::asking(&home, &state);
    let connected = machine.run_with(&["connect"], &trusting);
    assert!(connected.ok, "{}", connected.out);
    let daemon = hided::state_file::read_state(&state).unwrap().unwrap();
    let mut window = Window::at(daemon.port, &daemon.token, Some("web")).await;

    window.send("mobile_show_code", json!({})).await;
    window
        .mobile(|mobile| mobile["relay"]["state"] == "connected" && mobile["qr"].is_string())
        .await;

    let invite = window
        .call(json!({"call": "invite", "name": "outside", "mode": {"kind": "bot", "bot": "hide"}}))
        .await;
    let code = invite["payload"]["value"]["code"].as_str().unwrap();
    let outside = Tool::asking(
        &root.path().join("outside"),
        &root.path().join("outside-state"),
    );
    outside
        .run_with(&["bot", "join", code, "--json"], &trusting[1..])
        .refused(UNTRUSTED);
    let joined = outside.run_with(&["bot", "join", code, "--json"], &trusting);
    assert!(joined.ok, "{}", joined.out);

    let stopped = machine.run(&["stop"]);
    assert!(stopped.ok, "{}", stopped.out);
}
