//! The caller boundary: a real hided dials a private WebSocket listener, which
//! speaks shared admission/routing messages. The phone executes the real Noise
//! initiator. This fixture stores no room state or server policy of its own.
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use futures_util::{SinkExt, StreamExt};
use hide_relay_protocol::{
    admission::{self, ClientMessage, PendingAdmission, Refusal, ServerMessage},
    noise::Session,
    qr::PairingQr,
};
use serde_json::{Value, json};
use std::{path::Path, time::Duration};
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::{
    MaybeTlsStream, WebSocketStream,
    tungstenite::{Message, client::IntoClientRequest},
};

/// hided's socket on the fixture relay.
pub(crate) type Device = WebSocketStream<TcpStream>;
type Shell = WebSocketStream<MaybeTlsStream<TcpStream>>;
const GUARD: Duration = Duration::from_secs(20);

fn env(at: &Path, port: u16) -> hided::env::Env {
    let mut env = hided::env::load_from(|key| match key {
        "HOME" | "USERPROFILE" => Some(at.to_string_lossy().into_owned()),
        "HIDE_STATE_DIR" => Some(at.join("state").to_string_lossy().into_owned()),
        "HIDE_RELAY_URL" => Some(format!("ws://127.0.0.1:{port}/ws")),
        "HIDE_TAILSCALE_BIN" => Some(at.join("no-tailscale").to_string_lossy().into_owned()),
        _ => None,
    })
    .unwrap();
    env.bind = "127.0.0.1:0".parse().unwrap();
    env.keep_alive = true;
    env
}

async fn next<S>(socket: &mut WebSocketStream<S>) -> Option<Message>
where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin,
{
    tokio::time::timeout(GUARD, async {
        loop {
            match socket.next().await {
                Some(Ok(Message::Ping(bytes))) => {
                    socket.send(Message::Pong(bytes)).await.unwrap();
                }
                Some(Ok(Message::Pong(_))) => {}
                Some(Ok(message)) => return Some(message),
                _ => return None,
            }
        }
    })
    .await
    .expect("socket progress")
}
async fn event(shell: &mut Shell, kind: &str, payload: Value) {
    shell
        .send(Message::Text(
            json!({"schema_version":2,"kind":kind,"payload":payload})
                .to_string()
                .into(),
        ))
        .await
        .unwrap();
}
async fn state(shell: &mut Shell, accept: impl Fn(&Value) -> bool) -> Value {
    tokio::time::timeout(GUARD, async {
        loop {
            if let Some(Message::Text(text)) = next(shell).await {
                let frame: Value = serde_json::from_str(&text).unwrap();
                if frame["type"] == "mobile" && accept(&frame["payload"]) {
                    return frame["payload"].clone();
                }
            } else {
                panic!("renderer closed");
            }
        }
    })
    .await
    .expect("mobile state")
}
async fn shell(running: &hided::RunningDaemon) -> Shell {
    let mut request = format!("ws://127.0.0.1:{}/ws", running.port)
        .into_client_request()
        .unwrap();
    request.headers_mut().insert(
        "origin",
        format!("http://127.0.0.1:{}", running.port)
            .parse()
            .unwrap(),
    );
    let mut shell = tokio_tungstenite::connect_async(request).await.unwrap().0;
    shell
        .send(Message::Text(
            json!({"token":running.token,"schema_version":2,"client_kind":"desktop"})
                .to_string()
                .into(),
        ))
        .await
        .unwrap();
    shell
}
async fn control(device: &mut Device, message: ServerMessage) {
    device
        .send(Message::Text(message.encode().unwrap().into()))
        .await
        .unwrap();
}
/// Admits hided's device socket on `listener` as a current relay does; a
/// test outside this module that needs a pairing code on every system uses
/// it too (`pairing::remote_view`).
pub(crate) async fn accept(listener: &TcpListener) -> Device {
    accept_answering(
        listener,
        ServerMessage::Registered {
            push: false,
            fcm: false,
        }
        .encode()
        .unwrap(),
    )
    .await
}
/// Admits hided's device socket and confirms it with `registered`, spelled as
/// the relay under test spells it: an older relay sends `{"type":"registered"}`.
/// Every dial names `fcm` in the upgrade header, so a relay may write it.
async fn accept_answering(listener: &TcpListener, registered: String) -> Device {
    let (stream, _) = tokio::time::timeout(GUARD, listener.accept())
        .await
        .unwrap()
        .unwrap();
    let mut fields = None;
    // The callback's shape is tungstenite's, its error the HTTP response.
    #[allow(clippy::result_large_err)]
    let mut device = tokio_tungstenite::accept_hdr_async(
        stream,
        |request: &tokio_tungstenite::tungstenite::handshake::server::Request, response| {
            fields = request
                .headers()
                .get(admission::REGISTERED_FIELDS_HEADER)
                .and_then(|value| value.to_str().ok())
                .map(str::to_owned);
            Ok(response)
        },
    )
    .await
    .unwrap();
    assert!(
        fields.is_some_and(|value| admission::registered_fields_name(
            &value,
            admission::REGISTERED_FIELD_FCM
        )),
        "hided names the fcm field when it dials"
    );
    let Some(Message::Text(text)) = next(&mut device).await else {
        panic!("device hello");
    };
    let ClientMessage::Device { hello } = ClientMessage::decode(&text).unwrap() else {
        panic!("device hello");
    };
    let pending = PendingAdmission::new(hello, 0).unwrap();
    control(
        &mut device,
        ServerMessage::Challenge {
            challenge: pending.challenge().clone(),
        },
    )
    .await;
    let Some(Message::Text(text)) = next(&mut device).await else {
        panic!("device proof");
    };
    let ClientMessage::Proof { signature } = ClientMessage::decode(&text).unwrap() else {
        panic!("device proof");
    };
    pending.verify(&signature, 1).unwrap();
    device.send(Message::Text(registered.into())).await.unwrap();
    device
}
async fn phone(device: &mut Device, qr: &PairingQr, connection: u32, auth: Value) -> Session {
    let mut session = handshake(device, qr, connection).await;
    send(device, &mut session, auth).await;
    session
}
async fn handshake(device: &mut Device, qr: &PairingQr, connection: u32) -> Session {
    control(device, ServerMessage::PeerJoined { connection }).await;
    let public: [u8; 32] = URL_SAFE_NO_PAD
        .decode(&qr.noise_key)
        .unwrap()
        .try_into()
        .unwrap();
    let mut session = Session::initiator(&public, connection).unwrap();
    device
        .send(Message::Binary(session.write_handshake().unwrap().into()))
        .await
        .unwrap();
    let Some(Message::Binary(bytes)) = next(device).await else {
        panic!("Noise response");
    };
    session.read_handshake(&bytes).unwrap();
    session
}
async fn send(device: &mut Device, phone: &mut Session, message: Value) {
    for frame in phone.send_message(message.to_string().as_bytes()).unwrap() {
        device.send(Message::Binary(frame.into())).await.unwrap();
    }
}
async fn receive(device: &mut Device, phone: &mut Session, kind: &str) -> Value {
    loop {
        let Some(Message::Binary(bytes)) = next(device).await else {
            panic!("encrypted {kind}");
        };
        let received = phone
            .recv_message(&bytes, 0)
            .unwrap_or_else(|error| panic!("waiting for {kind}: {error:?}"));
        if let Some(plain) = received {
            let frame: Value = serde_json::from_slice(&plain).unwrap();
            if frame["type"] == kind {
                return frame;
            }
        }
    }
}
async fn closed(device: &mut Device, connection: u32) {
    loop {
        match next(device).await {
            Some(Message::Text(text))
                if ClientMessage::decode(&text).unwrap()
                    == (ClientMessage::Close { connection }) =>
            {
                return;
            }
            Some(Message::Binary(_)) => {}
            other => panic!("expected peer close, got {other:?}"),
        }
    }
}

#[tokio::test]
async fn relay_pairs_encrypts_reconnects_revokes_and_stops() {
    let dir = tempfile::tempdir().unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let running = hided::start_daemon(env(dir.path(), listener.local_addr().unwrap().port()))
        .await
        .unwrap();
    let mut shell = shell(&running).await;
    // With no phone and no QR window asking, nothing runs: there is no
    // switch, and Settings opening starts nothing (mission-127).
    let off = state(&mut shell, |_| true).await;
    assert_eq!(off["relay"]["state"], "off");
    assert!(off.get("method").is_none() && off.get("enabled").is_none());
    event(&mut shell, "mobile_observe", json!({"observing":true})).await;
    assert!(
        tokio::time::timeout(Duration::from_millis(1200), listener.accept())
            .await
            .is_err()
    );
    // The QR window asks for a code: the relay comes up for it, and the code
    // is made once it is connected.
    event(&mut shell, "mobile_show_code", json!({})).await;
    let mut device = accept(&listener).await;
    let code = state(&mut shell, |s| {
        s["relay"]["state"] == "connected" && s["qr"].is_string()
    })
    .await;
    let qr = PairingQr::decode(code["qr"].as_str().unwrap()).unwrap();
    assert_eq!(code["url"], "https://app.withhide.dev/");
    assert!(hide_platform::fs::private::is_private(&dir.path().join("state/mobile.json")).unwrap());
    let mut first = phone(
        &mut device,
        &qr,
        1,
        json!({"client_kind":"phone","pair":qr.code,"name":"iPhone"}),
    )
    .await;
    let paired = receive(&mut device, &mut first, "paired").await;
    // Over the relay hided hears only the phone's own frames, and says how
    // long it keeps a silent one, which a phone back from the background reads.
    let hello = receive(&mut device, &mut first, "hello").await;
    assert_eq!(hello["silent_limit_ms"], 45_000);
    // No Tailscale here, so no direct door is named.
    assert!(hello.get("direct").is_none(), "{hello}");
    // The QR and the hello name this machine as another Hide names it: its
    // computer name, not the host name macOS ends with `.local`.
    let named = hide_platform::host::computer_name()
        .ok()
        .as_deref()
        .and_then(hide_peer::link::clean_name);
    assert_eq!(hello["mac_name"].as_str(), named.as_deref(), "{hello}");
    assert_eq!(Some(qr.name.as_str()), named.as_deref());
    receive(&mut device, &mut first, "agents").await;
    let listed = state(&mut shell, |s| {
        s["phones"].as_array().is_some_and(|p| p.len() == 1) && s["phones"][0]["connected"] == true
    })
    .await;
    assert!(listed["qr"].is_null(), "single use code");
    assert_eq!(listed["phones"][0]["road"], "relay");
    assert_eq!(listed["phones"][0]["rescan"], false);
    // Retry must not cancel a healthy link; the new QR fences the renderer
    // command before the original encrypted session answers the next ping.
    event(&mut shell, "mobile_retry", json!({})).await;
    event(&mut shell, "mobile_show_code", json!({})).await;
    state(&mut shell, |s| s["qr"].is_string()).await;
    send(&mut device, &mut first, json!({"type":"ping","id":1})).await;
    receive(&mut device, &mut first, "pong").await;
    // Replay is rejected by hided, without bringing the relay link down.
    let replay = first
        .send_message(br#"{"type":"ping","id":1}"#)
        .unwrap()
        .remove(0);
    device
        .send(Message::Binary(replay.clone().into()))
        .await
        .unwrap();
    receive(&mut device, &mut first, "pong").await;
    device.send(Message::Binary(replay.into())).await.unwrap();
    closed(&mut device, 1).await;
    let mut tampered = phone(
        &mut device,
        &qr,
        2,
        json!({"client_kind":"phone","token":paired["credential"]}),
    )
    .await;
    receive(&mut device, &mut tampered, "agents").await;
    let mut bytes = tampered
        .send_message(br#"{"type":"ping","id":2}"#)
        .unwrap()
        .remove(0);
    *bytes.last_mut().unwrap() ^= 1;
    device.send(Message::Binary(bytes.into())).await.unwrap();
    closed(&mut device, 2).await;
    let mut incomplete = phone(
        &mut device,
        &qr,
        3,
        json!({"client_kind":"phone","token":paired["credential"]}),
    )
    .await;
    receive(&mut device, &mut incomplete, "agents").await;
    let chunk = incomplete
        .send_message(&vec![b'x'; 128_000])
        .unwrap()
        .remove(0);
    device.send(Message::Binary(chunk.into())).await.unwrap();
    // No more bytes arrive: hided must poll the Noise reassembly deadline.
    closed(&mut device, 3).await;
    let phone_id = paired["phone_id"].as_str().unwrap();
    assert!(matches!(
        running.mobile.reserve_input(phone_id, "lost-answer"),
        hided::mobile::Reservation::Write
    ));
    running.mobile.settle_input(
        phone_id,
        "lost-answer",
        Some(hided::mobile::InputState::Written),
    );
    // Losing all relay state is sufficient: a new signed admission and fresh
    // Noise state restore the same phone credential and device identity.
    drop(device);
    state(&mut shell, |s| s["relay"]["state"] == "retrying").await;
    let mut device = accept(&listener).await;
    state(&mut shell, |s| s["relay"]["state"] == "connected").await;
    let mut second = phone(
        &mut device,
        &qr,
        1,
        json!({"client_kind":"phone","token":paired["credential"]}),
    )
    .await;
    receive(&mut device, &mut second, "agents").await;
    // A connection's first list is followed by the missions, pull request, automations and bots frames, so they are read before the next message is judged.
    receive(&mut device, &mut second, "missions").await;
    receive(&mut device, &mut second, "prs").await;
    receive(&mut device, &mut second, "automations").await;
    receive(&mut device, &mut second, "bots").await;
    // Socket teardown must retain the already applied reply's request record.
    assert!(matches!(
        running.mobile.reserve_input(phone_id, "lost-answer"),
        hided::mobile::Reservation::Seen(hided::mobile::InputState::Written)
    ));
    // The QR the retry check asked for goes; the paired phone keeps the
    // relay up on its own.
    event(&mut shell, "mobile_hide_code", json!({})).await;
    state(&mut shell, |s| s["qr"].is_null()).await;
    event(
        &mut shell,
        "mobile_revoke",
        json!({"phone_id":paired["phone_id"]}),
    )
    .await;
    closed(&mut device, 1).await;
    // With no phone left and no QR asked for, the relay link goes.
    state(&mut shell, |s| s["relay"]["state"] == "off").await;
    assert!(matches!(
        next(&mut device).await,
        None | Some(Message::Close(_))
    ));
    // Explicit retry with nothing to carry cannot open a link. The renderer
    // answer fences the command; the interval covers the first reconnect
    // ceiling.
    event(&mut shell, "mobile_retry", json!({})).await;
    assert!(
        tokio::time::timeout(Duration::from_millis(1200), listener.accept())
            .await
            .is_err()
    );
    running.stop();
}

/// The phones' roads run only while a phone that can connect is paired or
/// the QR window wants a code (mission-127): a phone paired the old Tailscale
/// way is listed to scan the QR again and keeps nothing running, an older
/// settings file's switch and method start nothing, and a pairing is a new
/// row beside it.
#[tokio::test]
async fn phones_paired_the_old_tailscale_way_are_listed_to_scan_again_and_start_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let state_dir = dir.path().join("state");
    std::fs::create_dir(&state_dir).unwrap();
    std::fs::write(
        state_dir.join("mobile.json"),
        json!({"enabled":true,"method":"tailscale","last_tailnet":"fixture.ts.net"}).to_string(),
    )
    .unwrap();
    let now = hided::mobile::now_ms();
    std::fs::write(
        state_dir.join("phones.json"),
        json!({"phones":[{
            "id":"old","name":"Galaxy","credential_sha256":"0".repeat(64),
            "paired_at_ms":now,"last_seen_ms":now,"origin":{"paired":"fixture.ts.net"},
        }]})
        .to_string(),
    )
    .unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let running = hided::start_daemon(env(dir.path(), listener.local_addr().unwrap().port()))
        .await
        .unwrap();
    let mut shell = shell(&running).await;
    let listed = state(&mut shell, |_| true).await;
    assert_eq!(listed["relay"]["state"], "off");
    assert_eq!(listed["phones"].as_array().unwrap().len(), 1);
    assert_eq!(listed["phones"][0]["id"], "old");
    assert_eq!(listed["phones"][0]["rescan"], true);
    assert_eq!(listed["phones"][0]["connected"], false);
    assert!(listed["phones"][0]["road"].is_null());
    assert!(
        tokio::time::timeout(Duration::from_millis(1200), listener.accept())
            .await
            .is_err(),
        "an old phone alone keeps nothing running"
    );
    event(&mut shell, "mobile_show_code", json!({})).await;
    let mut device = accept(&listener).await;
    let code = state(&mut shell, |s| s["qr"].is_string()).await;
    let qr = PairingQr::decode(code["qr"].as_str().unwrap()).unwrap();
    let mut again = phone(
        &mut device,
        &qr,
        1,
        json!({"client_kind":"phone","pair":qr.code,"name":"Galaxy"}),
    )
    .await;
    let paired = receive(&mut device, &mut again, "paired").await;
    let both = state(&mut shell, |s| {
        s["phones"].as_array().is_some_and(|p| p.len() == 2)
    })
    .await;
    // The pairing is the current row; the old one stays until 빼기 or the
    // seven-day rule.
    assert_eq!(both["phones"][0]["id"], paired["phone_id"]);
    assert_eq!(both["phones"][0]["rescan"], false);
    assert_eq!(both["phones"][1]["id"], "old");
    assert_eq!(both["phones"][1]["rescan"], true);
    running.stop();
}

/// An entry an older build left on 443 (the `/m/` page's) has its record
/// dropped when no Tailscale command is there to remove it, and the relay
/// carries the phone on.
#[tokio::test]
async fn a_missing_tailscale_cli_drops_an_older_serve_record_and_the_relay_carries_on() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("state")).unwrap();
    std::fs::write(
        dir.path().join("state/mobile.json"),
        json!({
            "enabled":true,"method":"relay",
            "serve":{"dns_name":"fixture.ts.net","port":1234,"added_at":1},
        })
        .to_string(),
    )
    .unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let running = hided::start_daemon(env(dir.path(), listener.local_addr().unwrap().port()))
        .await
        .unwrap();
    let mut shell = shell(&running).await;
    event(&mut shell, "mobile_show_code", json!({})).await;
    let _device = accept(&listener).await;
    let shown = state(&mut shell, |s| s["qr"].is_string()).await;
    assert!(shown.get("failure").is_none(), "{shown}");
    let deadline = std::time::Instant::now() + GUARD;
    loop {
        let saved: Value =
            serde_json::from_slice(&std::fs::read(dir.path().join("state/mobile.json")).unwrap())
                .unwrap();
        if saved["serve"].is_null() {
            break;
        }
        assert!(std::time::Instant::now() < deadline, "{saved}");
        tokio::time::sleep(Duration::from_millis(100)).await; // wait-ok: the door's pass runs on the resident loop's tick
    }
    running.stop();
}

#[tokio::test]
async fn unauthenticated_peers_expire_without_using_paired_phone_slots() {
    let dir = tempfile::tempdir().unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let running = hided::start_daemon(env(dir.path(), listener.local_addr().unwrap().port()))
        .await
        .unwrap();
    let mut shell = shell(&running).await;
    state(&mut shell, |_| true).await;
    event(&mut shell, "mobile_show_code", json!({})).await;
    let mut device = accept(&listener).await;
    let code = state(&mut shell, |s| s["qr"].is_string()).await;
    let qr = PairingQr::decode(code["qr"].as_str().unwrap()).unwrap();
    // Two peers stop before Noise; two finish Noise but never send credentials.
    // These four connections must not consume the four paired-phone slots.
    for connection in [1, 2] {
        control(&mut device, ServerMessage::PeerJoined { connection }).await;
    }
    for connection in [3, 4] {
        let _ = handshake(&mut device, &qr, connection).await;
    }
    let mut paired = phone(
        &mut device,
        &qr,
        5,
        json!({"client_kind":"phone","pair":qr.code,"name":"Phone"}),
    )
    .await;
    receive(&mut device, &mut paired, "paired").await;
    receive(&mut device, &mut paired, "agents").await;
    let listed = state(&mut shell, |s| {
        s["phones"].as_array().is_some_and(|p| p.len() == 1)
    })
    .await;
    assert_eq!(listed["phones"].as_array().unwrap().len(), 1);
    // The wait observes the product's ten-second deadline, not a settling delay.
    let mut closed_peers = std::collections::BTreeSet::new();
    while closed_peers.len() < 4 {
        match next(&mut device).await {
            Some(Message::Text(text)) => {
                let ClientMessage::Close { connection } = ClientMessage::decode(&text).unwrap()
                else {
                    panic!("expected peer close");
                };
                assert!((1..=4).contains(&connection));
                assert!(closed_peers.insert(connection));
            }
            Some(Message::Binary(bytes)) => {
                // Consume status updates just as a real phone does, preserving
                // the authenticated receive sequence while its peers expire.
                paired.recv_message(&bytes, 0).unwrap();
            }
            other => panic!("expected peer close, got {other:?}"),
        }
    }
    send(&mut device, &mut paired, json!({"type":"ping","id":9})).await;
    assert_eq!(receive(&mut device, &mut paired, "pong").await["id"], 9);
    running.stop();
}

#[tokio::test]
async fn relay_reports_version_and_capacity_refusals_in_the_connection_line() {
    let dir = tempfile::tempdir().unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let running = hided::start_daemon(env(dir.path(), listener.local_addr().unwrap().port()))
        .await
        .unwrap();
    let mut shell = shell(&running).await;
    state(&mut shell, |_| true).await;
    event(&mut shell, "mobile_show_code", json!({})).await;
    let mut device = accept(&listener).await;
    control(
        &mut device,
        ServerMessage::Refused {
            reason: Refusal::UnsupportedVersion,
        },
    )
    .await;
    assert_eq!(
        state(&mut shell, |s| s["relay"]["state"] == "refused").await["relay"]["reason"],
        "unsupported_version"
    );
    event(&mut shell, "mobile_retry", json!({})).await;
    let mut device = accept(&listener).await;
    control(
        &mut device,
        ServerMessage::Refused {
            reason: Refusal::DailyLimit,
        },
    )
    .await;
    assert_eq!(
        state(&mut shell, |s| s["relay"]["reason"] == "daily_limit").await["relay"]["state"],
        "refused"
    );
    running.stop();
}

#[path = "../fixtures/push_key.rs"]
mod push_key;
use push_key::AppKey;

/// The push request hided sends over its device socket, read by the relay.
/// Phone frames that arrive meanwhile still pass through the phone's
/// session, whose order every later frame depends on.
async fn push_request(
    device: &mut Device,
    phone: &mut Session,
) -> hide_relay_protocol::admission::PushRequest {
    loop {
        match next(device).await {
            Some(Message::Text(text)) => {
                let ClientMessage::Push(request) = ClientMessage::decode(&text).unwrap() else {
                    panic!("expected push_request, got {text}");
                };
                return request;
            }
            Some(Message::Binary(bytes)) => {
                phone.recv_message(&bytes, 0).unwrap();
            }
            other => panic!("expected push_request, got {other:?}"),
        }
    }
}

/// The FCM request hided sends over its device socket, read as `push_request`.
async fn fcm_request(
    device: &mut Device,
    phone: &mut Session,
) -> hide_relay_protocol::admission::FcmRequest {
    loop {
        match next(device).await {
            Some(Message::Text(text)) => {
                let ClientMessage::Fcm(request) = ClientMessage::decode(&text).unwrap() else {
                    panic!("expected fcm_request, got {text}");
                };
                return request;
            }
            Some(Message::Binary(bytes)) => {
                phone.recv_message(&bytes, 0).unwrap();
            }
            other => panic!("expected fcm_request, got {other:?}"),
        }
    }
}

fn phones_file(dir: &Path) -> String {
    std::fs::read_to_string(dir.join("state/phones.json")).unwrap()
}

const APP_TOKEN: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

#[tokio::test]
async fn an_app_phone_is_notified_through_the_relay_and_a_gone_token_is_dropped() {
    use hide_relay_protocol::admission::{PushEnvironment, PushOutcome, PushResult};
    let dir = tempfile::tempdir().unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let running = hided::start_daemon(env(dir.path(), listener.local_addr().unwrap().port()))
        .await
        .unwrap();
    let mut shell = shell(&running).await;
    // The QR window asking for a code brings the relay up for it.
    event(&mut shell, "mobile_show_code", json!({})).await;
    let mut device = accept_answering(
        &listener,
        ServerMessage::Registered {
            push: true,
            fcm: false,
        }
        .encode()
        .unwrap(),
    )
    .await;
    state(&mut shell, |s| s["relay"]["state"] == "connected").await;
    event(&mut shell, "mobile_show_code", json!({})).await;
    let code = state(&mut shell, |s| s["qr"].is_string()).await;
    let qr = PairingQr::decode(code["qr"].as_str().unwrap()).unwrap();
    let mut session = phone(
        &mut device,
        &qr,
        1,
        json!({"client_kind":"phone","pair":qr.code,"name":"iPhone"}),
    )
    .await;
    let paired = receive(&mut device, &mut session, "paired").await;
    receive(&mut device, &mut session, "agents").await;
    let phone_id = paired["phone_id"].as_str().unwrap().to_owned();

    // A malformed registration is refused and stores nothing.
    let key = AppKey::new();
    let mut wrong = key.registration("../not-hex");
    send(&mut device, &mut session, wrong.take()).await;
    let refused = receive(&mut device, &mut session, "push_state").await;
    assert_eq!(refused["notifications"], "refused");
    send(&mut device, &mut session, key.registration(APP_TOKEN)).await;
    let stored = receive(&mut device, &mut session, "push_state").await;
    assert_eq!(stored["notifications"], "on");
    assert!(phones_file(dir.path()).contains(APP_TOKEN));
    let listed = state(&mut shell, |s| s["phones"][0]["notifications"] == "on").await;
    assert_eq!(listed["phones"][0]["id"], phone_id);

    // A notice goes out as one push request: the token, the environment, an
    // opaque collapse value and the ciphertext, and nothing readable.
    let notice = json!({
        "title": "a secret task title",
        "state": "needs_you",
        "tag": "device-1:w1:p1",
        "device_id": "device-1",
        "pane_id": "w1:p1",
        "clear": [],
    });
    let mobile = std::sync::Arc::clone(&running.mobile);
    let (id, payload) = (phone_id.clone(), notice.clone());
    let sent = tokio::task::spawn_blocking(move || mobile.push_to_app(&id, &payload));
    let request = push_request(&mut device, &mut session).await;
    assert_eq!(request.token, APP_TOKEN);
    assert_eq!(request.environment, PushEnvironment::Sandbox);
    assert!(!request.collapse.contains("w1") && !request.collapse.contains("device"));
    let body = URL_SAFE_NO_PAD.decode(&request.payload).unwrap();
    assert!(!String::from_utf8_lossy(&body).contains("secret"));
    let text = ClientMessage::Push(request.clone()).encode().unwrap();
    assert!(!text.contains("a secret task title") && !text.contains("w1:p1"));
    control(
        &mut device,
        ServerMessage::PushResult(PushResult {
            id: request.id,
            result: PushOutcome::Delivered,
        }),
    )
    .await;
    assert_eq!(sent.await.unwrap(), Ok(()));
    // The phone's key opens it to the notice JSON hided sends Web Push.
    let plain: Value = serde_json::from_slice(&key.decrypt(&body)).unwrap();
    assert_eq!(plain, notice);

    // The same agent collapses to the same value on this phone.
    let mobile = std::sync::Arc::clone(&running.mobile);
    let (id, payload) = (phone_id.clone(), notice.clone());
    let sent = tokio::task::spawn_blocking(move || mobile.push_to_app(&id, &payload));
    let again = push_request(&mut device, &mut session).await;
    assert_eq!(again.collapse, request.collapse);
    assert_ne!(again.id, request.id);
    // Apple refused the token itself (the wrong environment or topic, or a malformed token): that is a
    // configuration problem, so hided keeps the registration and does not retry.
    control(
        &mut device,
        ServerMessage::PushResult(PushResult {
            id: again.id,
            result: PushOutcome::TokenRejected,
        }),
    )
    .await;
    assert_eq!(sent.await.unwrap(), Err("token_rejected"));
    assert!(phones_file(dir.path()).contains(APP_TOKEN));
    let mobile = std::sync::Arc::clone(&running.mobile);
    let (id, payload) = (phone_id.clone(), notice.clone());
    let sent = tokio::task::spawn_blocking(move || mobile.push_to_app(&id, &payload));
    let third = push_request(&mut device, &mut session).await;
    // Apple called the token gone: hided drops it and does not retry.
    control(
        &mut device,
        ServerMessage::PushResult(PushResult {
            id: third.id,
            result: PushOutcome::TokenGone,
        }),
    )
    .await;
    assert_eq!(sent.await.unwrap(), Err("token_gone"));
    assert!(!phones_file(dir.path()).contains(APP_TOKEN));
    state(&mut shell, |s| s["phones"][0]["notifications"] == "unasked").await;
    let mobile = std::sync::Arc::clone(&running.mobile);
    let (id, payload) = (phone_id.clone(), notice.clone());
    assert_eq!(
        tokio::task::spawn_blocking(move || mobile.push_to_app(&id, &payload))
            .await
            .unwrap(),
        Err("no_registration")
    );

    // Unpairing removes a registration with the phone.
    send(
        &mut device,
        &mut session,
        AppKey::new().registration(APP_TOKEN),
    )
    .await;
    receive(&mut device, &mut session, "push_state").await;
    assert!(phones_file(dir.path()).contains(APP_TOKEN));
    event(&mut shell, "mobile_revoke", json!({"phone_id": phone_id})).await;
    closed(&mut device, 1).await;
    assert!(!phones_file(dir.path()).contains(APP_TOKEN));
    running.stop();
}

/// The shape of an FCM registration token: base64url, a colon, more base64url.
const FCM_TOKEN: &str = "cXdlcnR5dWlvcGFzZGZnaGprbA:APA91bHqU0dGVzdC10b2tlbi1mb3ItdGhlLWFuZHJvaWQtYXBwLW9mLWhpZGUtdGhhdC1sb29rcy1saWtlLWdvb2dsZXMtb3du";

/// Pairs one phone over a relay that answered `registered` with `push` and
/// `fcm` as given, and returns what the test drives.
async fn paired_app_phone(
    dir: &Path,
    push: bool,
    fcm: bool,
) -> (hided::RunningDaemon, Shell, Device, Session, String) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let running = hided::start_daemon(env(dir, listener.local_addr().unwrap().port()))
        .await
        .unwrap();
    let mut shell = shell(&running).await;
    // The QR window asking for a code brings the relay up for it.
    event(&mut shell, "mobile_show_code", json!({})).await;
    let mut device = accept_answering(
        &listener,
        ServerMessage::Registered { push, fcm }.encode().unwrap(),
    )
    .await;
    state(&mut shell, |s| s["relay"]["state"] == "connected").await;
    event(&mut shell, "mobile_show_code", json!({})).await;
    let code = state(&mut shell, |s| s["qr"].is_string()).await;
    let qr = PairingQr::decode(code["qr"].as_str().unwrap()).unwrap();
    let mut session = phone(
        &mut device,
        &qr,
        1,
        json!({"client_kind":"phone","pair":qr.code,"name":"Android"}),
    )
    .await;
    let paired = receive(&mut device, &mut session, "paired").await;
    receive(&mut device, &mut session, "agents").await;
    let phone_id = paired["phone_id"].as_str().unwrap().to_owned();
    (running, shell, device, session, phone_id)
}

/// The Android app's registration is the phone record's third way: it
/// replaces an iOS registration and is replaced by one, a notice goes out to
/// it as an `fcm_request` carrying only the token and the ciphertext, Google's
/// gone answer drops it, its refusal keeps it, and a denied permission or an
/// unpairing removes it.
#[tokio::test]
async fn an_android_app_phone_is_notified_through_fcm_and_a_gone_token_is_dropped() {
    use hide_relay_protocol::admission::{PushOutcome, PushResult};
    let dir = tempfile::tempdir().unwrap();
    let (running, mut shell, mut device, mut session, phone_id) =
        paired_app_phone(dir.path(), true, true).await;
    let key = AppKey::new();

    // A token Google would not issue is refused and stores nothing.
    send(
        &mut device,
        &mut session,
        key.fcm_registration("not a token"),
    )
    .await;
    let refused = receive(&mut device, &mut session, "push_state").await;
    assert_eq!(refused["notifications"], "refused");
    // An FCM registration replaces an APNs one, and the reverse.
    send(&mut device, &mut session, key.registration(APP_TOKEN)).await;
    receive(&mut device, &mut session, "push_state").await;
    send(&mut device, &mut session, key.fcm_registration(FCM_TOKEN)).await;
    let stored = receive(&mut device, &mut session, "push_state").await;
    assert_eq!(stored["notifications"], "on");
    let file = phones_file(dir.path());
    assert!(file.contains(FCM_TOKEN) && !file.contains(APP_TOKEN));
    send(&mut device, &mut session, key.registration(APP_TOKEN)).await;
    receive(&mut device, &mut session, "push_state").await;
    let file = phones_file(dir.path());
    assert!(!file.contains(FCM_TOKEN) && file.contains(APP_TOKEN));
    send(&mut device, &mut session, key.fcm_registration(FCM_TOKEN)).await;
    receive(&mut device, &mut session, "push_state").await;
    let listed = state(&mut shell, |s| s["phones"][0]["notifications"] == "on").await;
    assert_eq!(listed["phones"][0]["id"], phone_id);
    // An app that opens a line of 내 차례 that is no agent's says so in its
    // registration, and only then is rung for one; the same phone registering
    // from an older app, which says nothing, takes it back (PRD Hide Bot 2 B37).
    assert!(!phones_file(dir.path()).contains("opens_own"));
    let mut opens = key.fcm_registration(FCM_TOKEN);
    opens["opens"] = json!(["own"]);
    send(&mut device, &mut session, opens).await;
    receive(&mut device, &mut session, "push_state").await;
    assert!(phones_file(dir.path()).contains("opens_own"));
    send(&mut device, &mut session, key.fcm_registration(FCM_TOKEN)).await;
    receive(&mut device, &mut session, "push_state").await;
    assert!(!phones_file(dir.path()).contains("opens_own"));

    // A notice goes out as one FCM request: the token and the ciphertext,
    // nothing readable, and no collapse value.
    let notice = json!({
        "title": "a secret task title",
        "state": "needs_you",
        "tag": "device-1:w1:p1",
        "device_id": "device-1",
        "pane_id": "w1:p1",
        "clear": [],
    });
    let push = |notice: &Value| {
        let mobile = std::sync::Arc::clone(&running.mobile);
        let (id, payload) = (phone_id.clone(), notice.clone());
        tokio::task::spawn_blocking(move || mobile.push_to_app(&id, &payload))
    };
    let sent = push(&notice);
    let request = fcm_request(&mut device, &mut session).await;
    assert_eq!(request.token, FCM_TOKEN);
    let text = ClientMessage::Fcm(request.clone()).encode().unwrap();
    assert!(!text.contains("secret") && !text.contains("w1:p1") && !text.contains("collapse"));
    let body = URL_SAFE_NO_PAD.decode(&request.payload).unwrap();
    control(
        &mut device,
        ServerMessage::PushResult(PushResult {
            id: request.id,
            result: PushOutcome::Delivered,
        }),
    )
    .await;
    assert_eq!(sent.await.unwrap(), Ok(()));
    // The phone's key opens it to the notice JSON hided sends Web Push.
    let plain: Value = serde_json::from_slice(&key.decrypt(&body)).unwrap();
    assert_eq!(plain, notice);
    // Decrypting spends the private half; the app's next key is a new one.
    let key = AppKey::new();

    // Google refused the token itself (another Firebase project, a malformed
    // token): a configuration problem, so the registration stays.
    let sent = push(&notice);
    let again = fcm_request(&mut device, &mut session).await;
    assert_ne!(again.id, request.id);
    control(
        &mut device,
        ServerMessage::PushResult(PushResult {
            id: again.id,
            result: PushOutcome::TokenRejected,
        }),
    )
    .await;
    assert_eq!(sent.await.unwrap(), Err("token_rejected"));
    assert!(phones_file(dir.path()).contains(FCM_TOKEN));
    // Google called the token gone: hided drops it and does not retry.
    let sent = push(&notice);
    let third = fcm_request(&mut device, &mut session).await;
    control(
        &mut device,
        ServerMessage::PushResult(PushResult {
            id: third.id,
            result: PushOutcome::TokenGone,
        }),
    )
    .await;
    assert_eq!(sent.await.unwrap(), Err("token_gone"));
    assert!(!phones_file(dir.path()).contains(FCM_TOKEN));
    assert_eq!(push(&notice).await.unwrap(), Err("no_registration"));

    // A denied permission removes it, and so does unpairing.
    send(&mut device, &mut session, key.fcm_registration(FCM_TOKEN)).await;
    receive(&mut device, &mut session, "push_state").await;
    send(
        &mut device,
        &mut session,
        json!({"type":"push_permission","state":"denied"}),
    )
    .await;
    state(&mut shell, |s| s["phones"][0]["notifications"] == "off").await;
    assert!(!phones_file(dir.path()).contains(FCM_TOKEN));
    send(&mut device, &mut session, key.fcm_registration(FCM_TOKEN)).await;
    receive(&mut device, &mut session, "push_state").await;
    assert!(phones_file(dir.path()).contains(FCM_TOKEN));
    event(&mut shell, "mobile_revoke", json!({"phone_id": phone_id})).await;
    closed(&mut device, 1).await;
    assert!(!phones_file(dir.path()).contains(FCM_TOKEN));
    running.stop();
}

/// A relay that did not say `fcm` (one without an FCM project, or one from
/// before FCM, which leaves the field out) is never sent an `fcm_request`: the
/// notice is dropped with its reason and the link carries the phone on.
#[tokio::test]
async fn a_relay_without_fcm_keeps_the_link_and_is_never_sent_an_fcm_request() {
    let dir = tempfile::tempdir().unwrap();
    let (running, _shell, mut device, mut session, phone_id) =
        paired_app_phone(dir.path(), true, false).await;
    send(
        &mut device,
        &mut session,
        AppKey::new().fcm_registration(FCM_TOKEN),
    )
    .await;
    assert_eq!(
        receive(&mut device, &mut session, "push_state").await["notifications"],
        "on"
    );
    let mobile = std::sync::Arc::clone(&running.mobile);
    let sent = tokio::task::spawn_blocking(move || {
        mobile.push_to_app(&phone_id, &json!({"title":"t","tag":"d:p","clear":[]}))
    });
    assert_eq!(sent.await.unwrap(), Err("relay_without_fcm"));
    // `receive` fails on any text message, so no request reached this relay.
    send(&mut device, &mut session, json!({"type":"ping","id":1})).await;
    receive(&mut device, &mut session, "pong").await;
    running.stop();
}

#[tokio::test]
async fn an_older_relay_keeps_the_link_and_is_never_sent_a_push_request() {
    let dir = tempfile::tempdir().unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let running = hided::start_daemon(env(dir.path(), listener.local_addr().unwrap().port()))
        .await
        .unwrap();
    let mut shell = shell(&running).await;
    event(&mut shell, "mobile_show_code", json!({})).await;
    // Exactly what a relay from before push answers.
    let mut device = accept_answering(&listener, r#"{"type":"registered"}"#.to_owned()).await;
    state(&mut shell, |s| s["relay"]["state"] == "connected").await;
    event(&mut shell, "mobile_show_code", json!({})).await;
    let code = state(&mut shell, |s| s["qr"].is_string()).await;
    let qr = PairingQr::decode(code["qr"].as_str().unwrap()).unwrap();
    let mut session = phone(
        &mut device,
        &qr,
        1,
        json!({"client_kind":"phone","pair":qr.code,"name":"iPhone"}),
    )
    .await;
    let paired = receive(&mut device, &mut session, "paired").await;
    receive(&mut device, &mut session, "agents").await;
    send(
        &mut device,
        &mut session,
        AppKey::new().registration(APP_TOKEN),
    )
    .await;
    assert_eq!(
        receive(&mut device, &mut session, "push_state").await["notifications"],
        "on"
    );
    let mobile = std::sync::Arc::clone(&running.mobile);
    let id = paired["phone_id"].as_str().unwrap().to_owned();
    let sent = tokio::task::spawn_blocking(move || {
        mobile.push_to_app(&id, &json!({"title":"t","tag":"d:p","clear":[]}))
    });
    assert_eq!(sent.await.unwrap(), Err("relay_without_push"));
    // The link stays up and carries the phone; `receive` fails on any text
    // message, so no push request reached this relay.
    send(&mut device, &mut session, json!({"type":"ping","id":1})).await;
    receive(&mut device, &mut session, "pong").await;
    running.stop();
}

/// A real notice reaches an iOS app phone through the relay: a watch warning
/// its observer left unconfirmed for an hour in a seeded ledger becomes the
/// operator notice, and hided's delivery pass takes the app branch, encrypting it for
/// the registered key and handing it to the relay. Nothing calls the send
/// directly. The pass runs once a minute, so this waits for it.
#[cfg(unix)]
#[tokio::test]
async fn an_operator_notice_reaches_an_app_phone_through_the_relay() {
    use hide_relay_protocol::admission::{PushOutcome, PushResult};
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let state_dir = dir.path().join("state");
    std::fs::create_dir_all(&state_dir).unwrap();
    std::fs::set_permissions(&state_dir, std::fs::Permissions::from_mode(0o700)).unwrap();
    let private = |name: &str, value: Value| {
        let path = state_dir.join(name);
        std::fs::write(&path, value.to_string()).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
    };
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64;
    // A watch whose observer never confirmed its warning, an hour after it:
    // its target runs on a machine that is not connected, so the core keeps
    // the watch as it is until the notice is claimed.
    let actor = |name: &str, device: &str| hide_core::delivery::Actor {
        pane_id: name.into(),
        name: name.into(),
        kind: "claude".into(),
        device_id: device.into(),
        session: Some(format!("{name}-session")),
    };
    let (parent, target) = (actor("lead", "local"), actor("worker", "mini"));
    let activity =
        now - hide_core::delivery::INACTIVITY_MS - hide_core::delivery::SECOND_WARNING_MS - 60_000;
    let mut ledger = hide_core::delivery::ledger::Ledger::default();
    let watch = hide_core::delivery::watch::start(&mut ledger, &parent, &target, activity).unwrap();
    hide_core::delivery::watch::tick(
        &mut ledger,
        &[hide_core::delivery::watch::Reading {
            id: watch.id,
            // The engine's word as the saved ledger carries it.
            status: serde_json::from_value(json!("idle")).unwrap(),
            status_available: true,
            state_change_seq: Some(activity),
            engine: None,
            status_changed_at_unix_ms: activity,
            session: None,
            failure: None,
            gone: false,
            asking: false,
            rests: false,
        }],
        activity + hide_core::delivery::INACTIVITY_MS,
    )
    .unwrap();
    // The warning is the observer's status cell, not a letter; the target's
    // session stands for what no push may carry.
    assert!(ledger.letters.is_empty() && ledger.watches[0].warning_count == 1);
    let session = target.session.clone().unwrap();
    private(
        "delivery-ledger.json",
        serde_json::to_value(&ledger).unwrap(),
    );
    private("mobile.json", json!({"push_mode": "always"}));
    let key = AppKey::new();
    let registration = key.registration(APP_TOKEN);
    private(
        "phones.json",
        json!({"phones": [{
            "id": "phone-1", "name": "iPhone", "credential_sha256": "0".repeat(64),
            "paired_at_ms": now, "last_seen_ms": now, "notifications": "on",
            "origin": "relay",
            "apns": {
                "token": APP_TOKEN, "environment": "sandbox",
                "p256dh": registration["key"]["p256dh"], "auth": registration["key"]["auth"],
            },
        }]}),
    );
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let running = hided::start_daemon(env(dir.path(), listener.local_addr().unwrap().port()))
        .await
        .unwrap();
    let mut device = accept_answering(
        &listener,
        ServerMessage::Registered {
            push: true,
            fcm: false,
        }
        .encode()
        .unwrap(),
    )
    .await;
    // The delivery pass starts a minute after the daemon; pings are answered
    // meanwhile so the link stays up.
    let request = tokio::time::timeout(Duration::from_secs(120), async {
        loop {
            match device.next().await {
                Some(Ok(Message::Ping(bytes))) => {
                    device.send(Message::Pong(bytes)).await.unwrap();
                }
                Some(Ok(Message::Text(text))) => {
                    let ClientMessage::Push(request) = ClientMessage::decode(&text).unwrap() else {
                        panic!("expected push_request, got {text}");
                    };
                    return request;
                }
                Some(Ok(_)) => {}
                other => panic!("relay link ended: {other:?}"),
            }
        }
    })
    .await
    .expect("the delivery pass sent the notice to the relay");
    assert_eq!(request.token, APP_TOKEN);
    control(
        &mut device,
        ServerMessage::PushResult(PushResult {
            id: request.id,
            result: PushOutcome::Delivered,
        }),
    )
    .await;
    let body = URL_SAFE_NO_PAD.decode(&request.payload).unwrap();
    let plain: Value = serde_json::from_slice(&key.decrypt(&body)).unwrap();
    // The notice names the agent its observer did not confirm and the
    // computer's room, and never its session; Apple sees neither.
    assert_eq!(plain["state"], "observer_unconfirmed");
    assert_eq!(plain["place"], "worker");
    assert!(plain["room"].is_string());
    assert!(!plain.to_string().contains(&session));
    let wire = ClientMessage::Push(request).encode().unwrap();
    assert!(!wire.contains("worker"));
    running.stop();
}

/// An app phone's record as `phones.json` keeps it, with the key `key` registered for `APP_TOKEN`.
#[cfg(unix)]
fn write_app_phone(dir: &Path, key: &AppKey) {
    use std::os::unix::fs::PermissionsExt;
    let state_dir = dir.join("state");
    std::fs::create_dir_all(&state_dir).unwrap();
    std::fs::set_permissions(&state_dir, std::fs::Permissions::from_mode(0o700)).unwrap();
    let private = |name: &str, value: Value| {
        let path = state_dir.join(name);
        std::fs::write(&path, value.to_string()).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
    };
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64;
    let registration = key.registration(APP_TOKEN);
    private("mobile.json", json!({"push_mode": "always"}));
    private(
        "phones.json",
        json!({"phones": [{
            "id": "phone-1", "name": "iPhone", "credential_sha256": "0".repeat(64),
            "paired_at_ms": now, "last_seen_ms": now, "notifications": "on", "origin": "relay",
            "apns": {
                "token": APP_TOKEN, "environment": "sandbox",
                "p256dh": registration["key"]["p256dh"], "auth": registration["key"]["auth"],
            },
        }]}),
    );
}

#[cfg(unix)]
#[tokio::test]
async fn notices_that_found_no_relay_link_are_sent_once_when_it_comes_up() {
    use hide_relay_protocol::admission::{PushOutcome, PushResult};
    let dir = tempfile::tempdir().unwrap();
    let key = AppKey::new();
    write_app_phone(dir.path(), &key);
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let running = hided::start_daemon(env(dir.path(), listener.local_addr().unwrap().port()))
        .await
        .unwrap();
    // The listener has not accepted the relay's socket yet, so there is no link: each notice is held.
    let notice = |tag: &str, title: &str| json!({"title": title, "state": "needs_you", "tag": tag, "device_id": "d", "pane_id": "w1:p1", "clear": []});
    let mobile = std::sync::Arc::clone(&running.mobile);
    tokio::task::spawn_blocking(move || {
        // The same agent twice: the newer replaces the older. A second agent keeps its own.
        mobile.push_or_hold("phone-1", notice("d|w1:p1", "first"), None);
        mobile.push_or_hold("phone-1", notice("d|w1:p2", "other agent"), None);
        mobile.push_or_hold("phone-1", notice("d|w1:p1", "newer"), None);
    })
    .await
    .unwrap();

    let mut device = accept_answering(
        &listener,
        ServerMessage::Registered {
            push: true,
            fcm: false,
        }
        .encode()
        .unwrap(),
    )
    .await;
    let mut requests = Vec::new();
    for _ in 0..2 {
        let request = tokio::time::timeout(Duration::from_secs(30), async {
            loop {
                match next(&mut device).await {
                    Some(Message::Text(text)) => {
                        let ClientMessage::Push(request) = ClientMessage::decode(&text).unwrap()
                        else {
                            panic!("expected push_request, got {text}");
                        };
                        return request;
                    }
                    Some(_) => {}
                    other => panic!("relay link ended: {other:?}"),
                }
            }
        })
        .await
        .expect("a held notice is sent once the link is up");
        control(
            &mut device,
            ServerMessage::PushResult(PushResult {
                id: request.id,
                result: PushOutcome::Delivered,
            }),
        )
        .await;
        requests.push(request);
    }
    // One per agent in the order they were held; the first agent's older notice was replaced by the newer one.
    assert_ne!(
        requests[0].collapse, requests[1].collapse,
        "two agents, two collapse values"
    );
    let body = URL_SAFE_NO_PAD.decode(&requests[1].payload).unwrap();
    let plain: Value = serde_json::from_slice(&key.decrypt(&body)).unwrap();
    assert_eq!(plain["title"], "newer");
    // Nothing else is sent: a flush sends each held notice once and holds nothing again.
    let more = tokio::time::timeout(Duration::from_millis(1500), async {
        loop {
            if let Some(Message::Text(text)) = next(&mut device).await {
                return text;
            }
        }
    })
    .await;
    assert!(more.is_err(), "no third request: {more:?}");
    running.stop();
}
