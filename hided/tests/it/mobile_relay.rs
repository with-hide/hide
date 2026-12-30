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

/// What reads one JSON frame at a time: a window's socket, or a phone's
/// session. `None` once it closed or went quiet for 15 s.
pub(crate) trait Frames {
    async fn frame(&mut self) -> Option<Value>;
}

pub(crate) async fn next_frame(socket: &mut impl Frames) -> Option<Value> {
    socket.frame().await
}

/// A phone on the direct door or a relay: the room its QR names, then the
/// Noise session against the key in that QR, as the phone app opens it.
pub(crate) struct Phone {
    socket: Shell,
    session: Session,
    /// The messages it read, which an `ack` counts.
    received: u64,
}

impl Phone {
    /// Joins the room at `url`, the door's or a relay's.
    pub(crate) async fn open_at(
        url: &str,
        qr: &PairingQr,
        headers: &[(&'static str, &str)],
    ) -> Self {
        let mut request = url.into_client_request().unwrap();
        for (name, value) in headers {
            request.headers_mut().insert(*name, value.parse().unwrap());
        }
        let mut socket = tokio_tungstenite::connect_async(request)
            .await
            .expect("the road opens")
            .0;
        let join = ClientMessage::Phone {
            version: 1,
            room: qr.room.clone(),
        };
        socket
            .send(Message::Text(join.encode().unwrap().into()))
            .await
            .unwrap();
        let Some(Ok(Message::Text(text))) = socket.next().await else {
            panic!("the join is answered");
        };
        let ServerMessage::Joined { connection, .. } = ServerMessage::decode(&text).unwrap() else {
            panic!("joined, not {text}");
        };
        let public: [u8; 32] = URL_SAFE_NO_PAD
            .decode(&qr.noise_key)
            .unwrap()
            .try_into()
            .unwrap();
        let mut session = Session::initiator(&public, connection).unwrap();
        socket
            .send(Message::Binary(session.write_handshake().unwrap().into()))
            .await
            .unwrap();
        let Some(Ok(Message::Binary(bytes))) = socket.next().await else {
            panic!("the Noise response");
        };
        session.read_handshake(&bytes).unwrap();
        Self {
            socket,
            session,
            received: 0,
        }
    }

    /// Confirms every message read so far, as the phone app does once it was
    /// refused.
    pub(crate) async fn confirm(&mut self) {
        let ack = json!({"type": "ack", "received": self.received});
        self.try_send(ack).await.unwrap();
    }

    pub(crate) async fn try_send(&mut self, message: Value) -> Result<(), String> {
        let frames = self
            .session
            .send_message(message.to_string().as_bytes())
            .map_err(|error| format!("{error:?}"))?;
        for frame in frames {
            self.socket
                .send(Message::Binary(frame.into()))
                .await
                .map_err(|error| error.to_string())?;
        }
        Ok(())
    }
}

impl Frames for Phone {
    async fn frame(&mut self) -> Option<Value> {
        loop {
            match tokio::time::timeout(Duration::from_secs(15), self.socket.next()).await {
                Ok(Some(Ok(Message::Binary(bytes)))) => {
                    if let Some(plain) = self.session.recv_message(&bytes, 0).ok()? {
                        self.received += 1;
                        return serde_json::from_slice(&plain).ok();
                    }
                }
                Ok(Some(Ok(Message::Close(_)))) | Ok(None) | Err(_) => return None,
                Ok(Some(Ok(_))) => {}
                Ok(Some(Err(_))) => return None,
            }
        }
    }
}

pub(crate) async fn send_phone(socket: &mut Phone, message: Value) {
    socket.try_send(message).await.unwrap();
}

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
    receive_counting(device, phone, kind, &mut 0).await
}
/// `receive`, adding every message it read to `received`, as an `ack` counts
/// them.
async fn receive_counting(
    device: &mut Device,
    phone: &mut Session,
    kind: &str,
    received: &mut u64,
) -> Value {
    loop {
        let Some(Message::Binary(bytes)) = next(device).await else {
            panic!("encrypted {kind}");
        };
        let message = phone
            .recv_message(&bytes, 0)
            .unwrap_or_else(|error| panic!("waiting for {kind}: {error:?}"));
        if let Some(plain) = message {
            *received += 1;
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
    // A connection's first list is followed by the missions, pull request, automations and bots frames, so they are read before the next message is judged.
    let mut read = 0;
    for kind in ["agents", "missions", "prs", "automations", "bots"] {
        receive_counting(&mut device, &mut second, kind, &mut read).await;
    }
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
    // The phone reads why and says so, as its app does.
    assert_eq!(
        receive_counting(&mut device, &mut second, "refused", &mut read).await["reason"],
        "revoked"
    );
    send(
        &mut device,
        &mut second,
        json!({"type": "ack", "received": read}),
    )
    .await;
    closed(&mut device, 1).await;
    // With no phone left to let in or to tell and no QR asked for, the relay
    // link goes.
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

/// A phone revoked while its app was closed hears so when it dials again
/// (operator 2026-12-22): the relay link outlives the last phone until then,
/// over a restart too. With no link the relay answers that no computer is
/// there, which the phone reads as this one being switched off. The relay is
/// the production one, whose close goes ahead of what it still holds for a
/// phone: a computer that closed as it refused would cut the refusal off.
/// What the log keeps of an upload that went wrong (with-hide/hide#4670): why
/// the phone's connection ended and how many uploads it cut, and the code a
/// refused one was answered, once for the frames already behind it. No
/// record names a file.
#[tokio::test]
async fn a_cut_or_refused_upload_leaves_its_reason_in_the_log() {
    let dir = tempfile::tempdir().unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let running = hided::start_daemon(env(dir.path(), listener.local_addr().unwrap().port()))
        .await
        .unwrap();
    let mut shell = shell(&running).await;
    event(&mut shell, "mobile_show_code", json!({})).await;
    let mut device = accept(&listener).await;
    let code = state(&mut shell, |s| s["qr"].is_string()).await;
    let qr = PairingQr::decode(code["qr"].as_str().unwrap()).unwrap();
    let pair = json!({"client_kind":"phone","pair":qr.code,"name":"iPhone"});
    let mut cut = phone(&mut device, &qr, 1, pair).await;
    receive(&mut device, &mut cut, "hello").await;
    let stage = |n: u32| format!("{n:08}-0123-4123-8123-0123456789ab");
    let begin = |n: u32, size: u64| json!({"type":"attach_begin","stage":stage(n),"name":"holiday.jpg","size":size});
    let chunk = |n: u32| json!({"type":"attach_chunk","stage":stage(n),"seq":0,"data":"UE5H"});
    for frame in [
        begin(1, 3),
        chunk(1),
        json!({"type":"attach_end","stage":stage(1)}),
    ] {
        send(&mut device, &mut cut, frame).await;
        receive(&mut device, &mut cut, "attach_ack").await;
    }
    for frame in [begin(2, 64 * 1024 * 1024), chunk(2), begin(3, 6), chunk(3)] {
        send(&mut device, &mut cut, frame).await;
        receive(&mut device, &mut cut, "attach_ack").await;
    }
    control(&mut device, ServerMessage::PeerLeft { connection: 1 }).await;
    state(&mut shell, |s| s["phones"][0]["connected"] == false).await;

    let log = dir.path().join("state/Logs/core.jsonl");
    let said = async |kind: &str| {
        tokio::time::timeout(GUARD, async {
            loop {
                let text = std::fs::read_to_string(&log).unwrap_or_default();
                let found: Vec<Value> = text
                    .lines()
                    .filter_map(|line| serde_json::from_str::<Value>(line).ok())
                    .filter(|record| record["kind"] == kind)
                    .collect();
                if !found.is_empty() {
                    assert!(!text.contains("holiday"), "a file's name reached the log");
                    return found;
                }
                tokio::time::sleep(Duration::from_millis(20)).await; // wait-ok: the record the log's own writer thread has yet to write
            }
        })
        .await
        .unwrap()
    };
    let ended = said("phone.disconnected").await;
    assert_eq!(ended.len(), 1, "{ended:?}");
    assert_eq!(ended[0]["reason"], "phone_left", "{ended:?}");
    assert_eq!(ended[0]["uploads_unfinished"], 1, "{ended:?}");
    let refused = said("phone.upload_refused").await;
    assert_eq!(refused.len(), 1, "{refused:?}");
    assert_eq!(refused[0]["reason"], "too_large", "{refused:?}");
    assert_eq!(refused[0]["frame"], "attach_begin", "{refused:?}");
    running.stop();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_phone_revoked_while_away_is_refused_when_it_dials_and_then_the_link_goes() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let relay =
        hide_relay::Relay::new(hide_relay::limits::Limits::default(), None, |_| {}).unwrap();
    let served = tokio::spawn(async move {
        relay.serve(listener, std::future::pending()).await.unwrap();
    });
    let url = format!("ws://127.0.0.1:{port}/ws");
    let dir = tempfile::tempdir().unwrap();
    let running = hided::start_daemon(env(dir.path(), port)).await.unwrap();
    let mut window = shell(&running).await;
    event(&mut window, "mobile_show_code", json!({})).await;
    let code = state(&mut window, |s| s["qr"].is_string()).await;
    let qr = PairingQr::decode(code["qr"].as_str().unwrap()).unwrap();
    let mut away = Phone::open_at(&url, &qr, &[]).await;
    // It confirms what it reads, as the app does: the first lists sent all at
    // once to a phone that does not can pass the relay's eight envelopes.
    send_phone(
        &mut away,
        json!({"client_kind":"phone","pair":qr.code,"name":"iPhone","acks":true}),
    )
    .await;
    let paired = next_frame(&mut away).await.unwrap();
    assert_eq!(paired["type"], "paired", "{paired}");
    drop(away);
    state(&mut window, |s| s["phones"][0]["connected"] == false).await;
    event(
        &mut window,
        "mobile_revoke",
        json!({"phone_id":paired["phone_id"]}),
    )
    .await;
    state(&mut window, |s| s["phones"] == json!([])).await;
    drop(window);
    running.mobile.shutdown().await;
    running.stop();
    drop(running);

    let running = hided::start_daemon(env(dir.path(), port)).await.unwrap();
    let mut window = shell(&running).await;
    state(&mut window, |s| s["relay"]["state"] == "connected").await;
    let dial = async || {
        let mut back = Phone::open_at(&url, &qr, &[]).await;
        send_phone(
            &mut back,
            json!({"client_kind":"phone","token":paired["credential"]}),
        )
        .await;
        // The first and only thing it is sent: nothing opens for it.
        assert_eq!(
            next_frame(&mut back).await,
            Some(json!({"type":"refused","reason":"revoked"}))
        );
        back
    };
    // A connection that ends without a word may never have carried the
    // refusal, so the computer is still there when the phone dials again.
    drop(dial().await);
    let mut back = dial().await;
    back.confirm().await;
    assert_eq!(next_frame(&mut back).await, None);
    state(&mut window, |s| s["relay"]["state"] == "off").await;
    served.abort();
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

/// An entry an older build left on 443 (the `/m/` page's) keeps its record
/// while no Tailscale command is there to ask whether it is still there, so
/// a CLI that comes back can remove it (the `mobile` tests prove that), and
/// the relay carries the phone on.
#[tokio::test]
async fn a_missing_tailscale_cli_keeps_an_older_serve_record_and_the_relay_carries_on() {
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
    running.mobile.reconcile().await;
    let saved: Value =
        serde_json::from_slice(&std::fs::read(dir.path().join("state/mobile.json")).unwrap())
            .unwrap();
    assert_eq!(saved["serve"]["port"], 1234, "{saved}");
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

/// With no phone paired, the QR window closed and opened again at once
/// shows a new QR, though the relay link the closed window kept up has not
/// closed yet: the window's asking and the link being open are two facts,
/// and a link still up issues the new code on it (or, once it is closing,
/// the next link does), so the window never stays at 연결 중. The two
/// events run back to back on the test's one thread, so the relay link sees
/// them only together, as a quick close and reopen does.
#[tokio::test]
async fn the_qr_window_closed_and_opened_again_at_once_shows_a_new_qr() {
    let dir = tempfile::tempdir().unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let running = hided::start_daemon(env(dir.path(), listener.local_addr().unwrap().port()))
        .await
        .unwrap();
    let mut shell = shell(&running).await;
    event(&mut shell, "mobile_show_code", json!({})).await;
    let device = accept(&listener).await;
    let first = state(&mut shell, |s| {
        s["relay"]["state"] == "connected" && s["qr"].is_string()
    })
    .await;
    // A link that does close is answered by the next one, which this relay
    // admits as it would the first.
    let relay = tokio::spawn(async move {
        let mut links = vec![device];
        loop {
            links.push(accept(&listener).await);
        }
    });
    let change = |kind: &str| json!({"schema_version": 2, "kind": kind, "payload": {}});
    running
        .mobile
        .handle_event(0, &change("mobile_hide_code"))
        .unwrap();
    running
        .mobile
        .handle_event(0, &change("mobile_show_code"))
        .unwrap();
    let again = state(&mut shell, |s| {
        s["qr"].is_string() && s["qr"] != first["qr"]
    })
    .await;
    assert_eq!(again["relay"]["state"], "connected");
    relay.abort();
    running.stop();
}

/// A phone the production relay cannot write to as fast as hided sends: a
/// phone on a slow link, here one that reads nothing for a while behind small
/// socket buffers, so every envelope past what the buffers hold waits in the
/// relay's queue for it. Production logged this as `cap_exceeded`
/// `outbound_queue` in the second after `peer_closed` of 182 bytes, the
/// phone's handshake and token: hided sent its first lists and every list
/// change back to back, and the relay refused the phone at its ninth
/// envelope. hided now keeps what is out to a phone that confirms what it
/// read within the relay's eight envelopes, and a list that changed while the
/// phone waited reaches it once, as its newest value.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_phone_slower_than_hided_is_paced_and_never_refused_by_the_relay() {
    use std::sync::{Arc, Mutex};
    /// Bytes each side's kernel holds for the phone's socket, so what the
    /// relay writes past them stays in the relay's own queue.
    const BUFFER: u32 = 4096;
    /// List changes made while the phone reads nothing: each is one small
    /// envelope, together many times what the buffers hold.
    const CHANGES: usize = 601;
    let events: Arc<Mutex<Vec<hide_relay::event::Event>>> = Arc::default();
    let refusals = {
        let events = Arc::clone(&events);
        move || {
            events
                .lock()
                .unwrap()
                .iter()
                .filter(|event| event.event == "cap_exceeded")
                .filter_map(|event| event.cap)
                .collect::<Vec<_>>()
        }
    };
    // An accepted socket takes its buffer sizes from its listener.
    let socket = tokio::net::TcpSocket::new_v4().unwrap();
    socket.set_send_buffer_size(BUFFER).unwrap();
    socket.bind("127.0.0.1:0".parse().unwrap()).unwrap();
    let listener = socket.listen(64).unwrap();
    let port = listener.local_addr().unwrap().port();
    let relay = hide_relay::Relay::new(hide_relay::limits::Limits::default(), None, {
        let events = Arc::clone(&events);
        move |event| events.lock().unwrap().push(event)
    })
    .unwrap();
    let served = tokio::spawn(async move {
        relay.serve(listener, std::future::pending()).await.unwrap();
    });
    let dir = tempfile::tempdir().unwrap();
    let running = hided::start_daemon(env(dir.path(), port)).await.unwrap();
    let mut shell = shell(&running).await;
    event(&mut shell, "mobile_show_code", json!({})).await;
    let code = state(&mut shell, |s| {
        s["relay"]["state"] == "connected" && s["qr"].is_string()
    })
    .await;
    let qr = PairingQr::decode(code["qr"].as_str().unwrap()).unwrap();

    let stream = {
        let socket = tokio::net::TcpSocket::new_v4().unwrap();
        socket.set_recv_buffer_size(BUFFER).unwrap();
        socket
            .connect(format!("127.0.0.1:{port}").parse().unwrap())
            .await
            .unwrap()
    };
    let (mut phone, _) =
        tokio_tungstenite::client_async(format!("ws://127.0.0.1:{port}/ws"), stream)
            .await
            .unwrap();
    phone
        .send(Message::Text(
            ClientMessage::Phone {
                version: 1,
                room: qr.room.clone(),
            }
            .encode()
            .unwrap()
            .into(),
        ))
        .await
        .unwrap();
    let Some(Message::Text(joined)) = next(&mut phone).await else {
        panic!("joined");
    };
    let ServerMessage::Joined { connection, .. } = ServerMessage::decode(&joined).unwrap() else {
        panic!("joined, got {joined}");
    };
    let noise_key: [u8; 32] = URL_SAFE_NO_PAD
        .decode(&qr.noise_key)
        .unwrap()
        .try_into()
        .unwrap();
    let mut session = Session::initiator(&noise_key, connection).unwrap();
    phone
        .send(Message::Binary(session.write_handshake().unwrap().into()))
        .await
        .unwrap();
    let Some(Message::Binary(answer)) = next(&mut phone).await else {
        panic!("Noise response");
    };
    session.read_handshake(&answer).unwrap();
    // The phone says it confirms what it reads, and reads its first two
    // messages without confirming them: the hello is built after the first
    // lists, so every change below comes after them.
    send(
        &mut phone,
        &mut session,
        json!({"client_kind": "phone", "pair": qr.code, "name": "iPhone", "acks": true}),
    )
    .await;
    /// What the phone read: messages counted as an `ack` counts them.
    #[derive(Default)]
    struct Read {
        received: u64,
        acking: bool,
        types: Vec<String>,
        modes: Vec<String>,
    }
    impl Read {
        fn take(&mut self, plain: &[u8]) {
            self.received += 1;
            let frame: Value = serde_json::from_slice(plain).unwrap();
            match frame["type"].as_str() {
                Some("hello") => self.acking = frame["acks"] == true,
                Some("meta") => self
                    .modes
                    .push(frame["push_mode"].as_str().unwrap().to_owned()),
                _ => {}
            }
            self.types.push(frame["type"].as_str().unwrap().to_owned());
        }
        fn last_is(list: &[String], word: &str) -> bool {
            list.last().is_some_and(|last| last == word)
        }
    }
    let mut read = Read::default();
    while !Read::last_is(&read.types, "hello") {
        match next(&mut phone).await {
            Some(Message::Binary(bytes)) => {
                if let Some(plain) = session.recv_message(&bytes, 0).unwrap() {
                    read.take(&plain);
                }
            }
            other => panic!(
                "the phone's socket ended after {:?} with {other:?}; the relay refused it over {:?}",
                read.types,
                refusals()
            ),
        }
    }
    // Then it reads nothing while a list it is sent changes over and over,
    // ending on `always`.
    let change = |mode: &str| json!({"schema_version": 2, "kind": "mobile_push_mode", "payload": {"mode": mode}});
    for turn in 0..CHANGES {
        let mode = if turn % 2 == 0 {
            "always"
        } else {
            "app_closed"
        };
        running.mobile.handle_event(0, &change(mode)).unwrap();
        tokio::task::yield_now().await;
        if !refusals().is_empty() {
            break;
        }
    }
    assert_eq!(
        refusals(),
        vec![],
        "the relay refused a phone hided sent more than it read"
    );
    // The phone reads now, confirming every message it has as it goes.
    tokio::time::timeout(GUARD, async {
        if read.acking {
            let ack = json!({"type": "ack", "received": read.received});
            send(&mut phone, &mut session, ack).await;
        }
        while !Read::last_is(&read.modes, "always") {
            let bytes = match next(&mut phone).await {
                Some(Message::Binary(bytes)) => bytes,
                other => panic!(
                    "the phone's socket ended after {:?} with {other:?}; the relay refused it over {:?}",
                    read.types,
                    refusals()
                ),
            };
            let Some(plain) = session.recv_message(&bytes, 0).unwrap() else {
                continue;
            };
            read.take(&plain);
            if read.acking {
                let ack = json!({"type": "ack", "received": read.received});
                send(&mut phone, &mut session, ack).await;
            }
        }
    })
    .await
    .expect("the phone reads its newest list");
    let Read {
        acking,
        types,
        modes,
        ..
    } = read;
    assert_eq!(types[..2], ["paired", "hello"], "{types:?}");
    assert!(acking, "this computer's hello says it reads acks");
    // The first lists, then the newest value: not each of the changes the
    // phone was too slow to take.
    assert!(modes.len() <= 3, "{modes:?}");
    assert_eq!(refusals(), vec![]);
    served.abort();
    running.stop();
}
