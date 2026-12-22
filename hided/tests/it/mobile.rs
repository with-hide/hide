//! Settings › Devices, the direct door and the phone's session against a real
//! daemon, a fixture relay that only admits it and hands out the pairing QR
//! (`mobile_relay`), and a fake `tailscale` CLI (PRD mobile-companion B1-B18,
//! B36, B37; mission-127). The fake keeps its whole state in files in the
//! test's own folder, so nothing here reaches the machine's Tailscale. A phone
//! here reaches the daemon by the direct door on loopback, which speaks the
//! phone half of the relay and carries the same Noise session.
// A daemon starts only where it can listen for panes locally, which Windows
// cannot yet (#315).
#![cfg(unix)]

use std::path::Path;
use std::time::Duration;

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use futures_util::{SinkExt, StreamExt};
use hide_relay_protocol::{
    admission::{ClientMessage, Refusal, ServerMessage},
    noise::Session,
    qr::PairingQr,
};
use hided::env::Env;
use hided::mobile::direct::DIRECT_PORT;
use serde_json::{Value, json};
use tokio::net::TcpListener;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::http::header::ORIGIN;

use crate::mobile_relay::Device;
use crate::support::fake_tailscale::{DNS, FakeTailscale};

pub(crate) type Socket =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

fn env(dir: &Path, tailscale: &Path, relay_port: u16) -> Env {
    Env {
        home: dir.to_path_buf(),
        state_dir: dir.join("state"),
        legacy_state_dir: None,
        account_state_folder: false,
        keep_alive: true,
        vite_origin: None,
        bind: "127.0.0.1:0".parse().unwrap(),
        idle_secs: 600,
        build: None,
        starter_program: None,
        open_command: None,
        host_helper_root: None,
        host_cli_dir: None,
        pane_id: None,
        tailscale_bin: Some(tailscale.to_path_buf()),
        relay_url: format!("ws://127.0.0.1:{relay_port}/ws"),
        // The fake's tailnet name resolves nowhere: the door is checked on
        // the daemon's own port.
        direct_check_loopback: true,
        peer_direct: None,
        peer_relay: None,
        peer_relay_only: false,
        screen_net_hosts: Default::default(),
        voice_test_model: None,
        search_path: None,
        install: None,
        access: None,
    }
}

pub(crate) async fn connect(port: u16, origin: &str) -> Socket {
    let mut request = format!("ws://127.0.0.1:{port}/ws")
        .into_client_request()
        .unwrap();
    request
        .headers_mut()
        .insert(ORIGIN, origin.parse().unwrap());
    tokio_tungstenite::connect_async(request)
        .await
        .expect("ws connect")
        .0
}

pub(crate) fn loopback(port: u16) -> String {
    format!("http://127.0.0.1:{port}")
}

/// What reads one JSON frame at a time: a window's socket, or a phone's
/// session. `None` once it closed or went quiet for 15 s.
pub(crate) trait Frames {
    async fn frame(&mut self) -> Option<Value>;
}

impl Frames for Socket {
    async fn frame(&mut self) -> Option<Value> {
        loop {
            match tokio::time::timeout(Duration::from_secs(15), self.next()).await {
                Ok(Some(Ok(Message::Text(text)))) => return serde_json::from_str(&text).ok(),
                Ok(Some(Ok(Message::Close(_)))) | Ok(None) | Err(_) => return None,
                Ok(Some(Ok(_))) => {}
                Ok(Some(Err(_))) => return None,
            }
        }
    }
}

pub(crate) async fn next_frame(socket: &mut impl Frames) -> Option<Value> {
    socket.frame().await
}

/// A phone on the direct door or a relay: the room its QR names, then the
/// Noise session against the key in that QR, as the phone app opens it.
pub(crate) struct Phone {
    socket: Socket,
    session: Session,
    /// The messages it read, which an `ack` counts.
    received: u64,
}

impl Phone {
    async fn open(port: u16, qr: &PairingQr) -> Self {
        Self::open_with(port, qr, &[]).await
    }

    /// Opens the door with `headers` on the upgrade, as `tailscale serve`
    /// adds its own.
    async fn open_with(port: u16, qr: &PairingQr, headers: &[(&'static str, &str)]) -> Self {
        Self::open_at(&format!("ws://127.0.0.1:{port}/phone"), qr, headers).await
    }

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

    async fn try_send(&mut self, message: Value) -> Result<(), String> {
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

/// A daemon with its window's socket, the fixture relay it dials and the
/// fake Tailscale it runs.
struct Daemon {
    running: hided::RunningDaemon,
    shell: Socket,
    relay: TcpListener,
    link: Option<Device>,
    fake: FakeTailscale,
}

impl Daemon {
    /// Starts a daemon whose Tailscale is ready.
    async fn start(dir: &Path) -> Self {
        let fake = FakeTailscale::new(dir);
        fake.ready();
        Self::start_with(dir, fake).await
    }

    async fn start_with(dir: &Path, fake: FakeTailscale) -> Self {
        let relay = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let running = hided::start_daemon(env(dir, &fake.bin, relay.local_addr().unwrap().port()))
            .await
            .unwrap();
        let shell = renderer(&running).await;
        Self {
            running,
            shell,
            relay,
            link: None,
            fake,
        }
    }

    fn port(&self) -> u16 {
        self.running.port
    }

    /// Asks for a code as the QR window does, admits the relay the first
    /// time it dials, and returns the QR once it is shown.
    async fn show_qr(&mut self) -> PairingQr {
        event(&mut self.shell, "mobile_show_code", json!({})).await;
        if self.link.is_none() {
            self.link = Some(crate::mobile_relay::accept(&self.relay).await);
        }
        let shown = mobile_frame(&mut self.shell, |frame| frame["qr"].is_string()).await;
        let link = shown["qr"].as_str().unwrap();
        assert!(
            link.starts_with("https://app.withhide.dev/#pair="),
            "{link}"
        );
        PairingQr::decode(link).unwrap()
    }

    /// Pairs one phone on the door; returns its session after `hello`, the
    /// QR it scanned, its id and its credential.
    async fn paired_phone(&mut self) -> (Phone, PairingQr, String, String) {
        let qr = self.show_qr().await;
        let (mut socket, answer) = pair(self.port(), &qr).await;
        assert_eq!(answer["type"], "paired", "{answer}");
        let phone_id = answer["phone_id"].as_str().unwrap().to_owned();
        let credential = answer["credential"].as_str().unwrap().to_owned();
        let hello = loop {
            let frame = next_frame(&mut socket).await.expect("hello");
            if frame["type"] == "hello" {
                break frame;
            }
        };
        assert_eq!(hello["silent_limit_ms"], 45_000);
        // A phone draws Tab, Shift+Tab, Left and Right only where this stands.
        assert_eq!(hello["terminal_keys"], true);
        // The frames queued before the pairing list no phone; reading up to
        // the one that lists this phone leaves a later "no phones" frame to a
        // revoke.
        mobile_frame(&mut self.shell, |frame| {
            frame["phones"]
                .as_array()
                .is_some_and(|phones| phones.iter().any(|phone| phone["id"] == phone_id.as_str()))
        })
        .await;
        (socket, qr, phone_id, credential)
    }

    fn stop(self) {
        self.running.stop();
    }
}

/// A renderer (the desktop shell) on the shell token; returns its socket.
async fn renderer(running: &hided::RunningDaemon) -> Socket {
    shell(running.port, &running.token).await
}

/// The shell of the daemon at `port` whose token is `token`.
pub(crate) async fn shell(port: u16, token: &str) -> Socket {
    let mut socket = connect(port, &loopback(port)).await;
    socket
        .send(Message::Text(
            json!({"token": token, "schema_version": 2, "client_kind": "desktop"})
                .to_string()
                .into(),
        ))
        .await
        .unwrap();
    socket
}

/// Reads frames until a `mobile` frame satisfies `accept`. The frames queue
/// on the socket in the order they were published, so a frame that matches
/// may be an old one: a state that was already true before the step being
/// waited on (no phones before one was paired) matches a frame published
/// before that step. Wait first for a frame that only the step before it can
/// have made, then for the one this step makes.
pub(crate) async fn mobile_frame(socket: &mut Socket, accept: impl Fn(&Value) -> bool) -> Value {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
    loop {
        assert!(
            tokio::time::Instant::now() < deadline,
            "no matching mobile frame"
        );
        let frame = next_frame(socket).await.expect("socket open");
        if frame["type"] == "mobile" && accept(&frame["payload"]) {
            return frame["payload"].clone();
        }
    }
}

pub(crate) async fn event(socket: &mut Socket, kind: &str, payload: Value) {
    socket
        .send(Message::Text(
            json!({"schema_version": 2, "kind": kind, "payload": payload})
                .to_string()
                .into(),
        ))
        .await
        .unwrap();
}

/// Pairs on the door with the code in `qr`; the session and its first answer.
async fn pair(port: u16, qr: &PairingQr) -> (Phone, Value) {
    let mut socket = Phone::open(port, qr).await;
    send_phone(
        &mut socket,
        json!({"client_kind": "phone", "pair": qr.code, "name": "iPhone"}),
    )
    .await;
    let first = next_frame(&mut socket).await.expect("an answer");
    (socket, first)
}

/// Connects a paired phone on the door; the session and its first answer.
async fn phone(port: u16, qr: &PairingQr, credential: &str) -> (Phone, Value) {
    let mut socket = Phone::open(port, qr).await;
    send_phone(
        &mut socket,
        json!({"client_kind": "phone", "token": credential}),
    )
    .await;
    let first = next_frame(&mut socket).await.expect("an answer");
    (socket, first)
}

/// Revokes the phone in Settings and returns once the shell's list no longer
/// has it. The phone was listed first (`paired_phone`), so the list without
/// it that this waits for is the revoke's own.
async fn revoke_from_settings(shell: &mut Socket, phone_id: &str) {
    event(shell, "mobile_revoke", json!({"phone_id": phone_id})).await;
    mobile_frame(shell, |frame| {
        frame["phones"]
            .as_array()
            .is_some_and(|phones| phones.iter().all(|phone| phone["id"] != phone_id))
    })
    .await;
}

/// Returns once hided closed its relay link, with what it sent before passed
/// over.
async fn link_closed(link: &mut Device) {
    let closed = tokio::time::timeout(Duration::from_secs(20), async {
        loop {
            match link.next().await {
                None | Some(Ok(Message::Close(_))) | Some(Err(_)) => return,
                Some(Ok(_)) => {}
            }
        }
    })
    .await;
    assert!(closed.is_ok(), "the relay link stayed");
}

async fn http_status(port: u16, path: &str, headers: &[&str]) -> String {
    let url = format!("http://127.0.0.1:{port}{path}");
    let mut args = vec![
        "-s",
        "-o",
        "/dev/null",
        "-w",
        "%{http_code}",
        "--path-as-is",
    ];
    for header in headers {
        args.extend(["-H", header]);
    }
    args.push(&url);
    let output = tokio::process::Command::new("/usr/bin/curl")
        .args(&args)
        .output()
        .await
        .unwrap();
    String::from_utf8(output.stdout).unwrap()
}

/// The macOS app's executable answers as the CLI only when asked to, and
/// hided has no terminal around it to ask for it; the fake, like that
/// executable, refuses unless `TAILSCALE_BE_CLI=1` reaches it.
#[tokio::test]
async fn the_app_executable_is_run_as_the_cli() {
    let dir = tempfile::tempdir().unwrap();
    let fake = FakeTailscale::new(dir.path());
    fake.ready();
    let status = hided::mobile::tailscale::status(&fake.bin)
        .await
        .expect("tailscale status runs as the CLI");
    assert!(status.logged_in);
    assert_eq!(status.dns_name.as_deref(), Some(DNS));
}

/// The status answer does not follow the size of the tailnet: the full one
/// lists every peer, about 1.2 KB each, and a tailnet of some 900 puts it past
/// the 1 MiB a command may print, which would block Mobile for good. hided
/// asks for the answer without the peers, whose fields it never reads.
#[tokio::test]
async fn a_tailnet_too_big_to_list_its_peers_still_answers_status() {
    let dir = tempfile::tempdir().unwrap();
    let fake = FakeTailscale::new(dir.path());
    fake.ready();
    fake.crowded_tailnet(1_500);
    let listed = std::fs::metadata(fake.state.join("status-with-peers.json"))
        .unwrap()
        .len();
    assert!(
        listed > 1024 * 1024,
        "the tailnet's full answer is {listed} bytes, not past the bound"
    );
    let status = hided::mobile::tailscale::status(&fake.bin)
        .await
        .expect("the status without peers fits whatever the tailnet's size");
    assert!(status.logged_in);
    assert_eq!(status.dns_name.as_deref(), Some(DNS));
}

/// A command's answer is read when it has exited, not when its output closes:
/// a process left holding the output open must not keep the answer to the
/// 15 s command deadline. On macOS a child another thread starts while the
/// command's pipes are being made keeps them for as long as it lives, and a
/// command that exited in milliseconds then timed out (with-hide/hide-private
/// #524). `hide-platform`'s `a_pipe_holder_outside_the_tree_does_not_hold_the_answer`
/// owns the holder outside the command's tree; this holds that the Tailscale
/// commands are read the same way, with the holder inside it. The holder lives
/// 20 s, past the deadline, so a read that waits for the output to close fails.
#[tokio::test]
async fn a_process_left_holding_the_command_s_output_does_not_hold_its_answer() {
    let dir = tempfile::tempdir().unwrap();
    let fake = FakeTailscale::new(dir.path());
    fake.ready();
    fake.hold_pipes();
    let status = hided::mobile::tailscale::status(&fake.bin)
        .await
        .expect("the answer comes at the command's exit");
    assert!(status.logged_in);
    assert_eq!(status.dns_name.as_deref(), Some(DNS));
}

/// Changes of what the door needs that meet a pass already running cost one
/// pass more, not one each: the pass that follows reads them all (`PassOwed`).
/// The first pass is held inside `tailscale status` so the changes arrive
/// while it runs. A change only owes a pass, which the resident loop or a
/// forced pass runs; the two forced passes asked for after the release run
/// in the order they were asked for, so the count is final once the second
/// one returns. What can run: the held pass, one pass for the debt the
/// changes left, and the two forced ones, so four at most; a pass for each
/// change is at least five.
#[tokio::test]
async fn two_changes_that_meet_a_running_pass_cost_one_pass_more() {
    let dir = tempfile::tempdir().unwrap();
    let daemon = Daemon::start(dir.path()).await;
    let change =
        |kind: &str, payload: Value| json!({"schema_version": 2, "kind": kind, "payload": payload});
    let mobile = &daemon.running.mobile;
    mobile.reconcile().await;
    assert_eq!(
        daemon.fake.status_runs(),
        0,
        "with no phone and no QR asked for, tailscale never runs (B1)"
    );

    daemon.fake.hold_status();
    mobile
        .handle_event(0, &change("mobile_show_code", json!({})))
        .unwrap();
    let held = mobile.clone();
    let first = tokio::spawn(async move { held.reconcile().await });
    daemon.fake.wait_for_status_runs(1).await;
    mobile
        .handle_event(0, &change("mobile_hide_code", json!({})))
        .unwrap();
    mobile
        .handle_event(0, &change("mobile_show_code", json!({})))
        .unwrap();
    daemon.fake.release_status();
    first.await.unwrap();
    mobile.reconcile().await;
    mobile.reconcile().await;

    let runs = daemon.fake.status_runs();
    assert!(
        runs <= 4,
        "tailscale status ran {runs} times; the two changes should cost one pass"
    );
    daemon.running.mobile.shutdown().await;
    daemon.stop();
}

/// With no phone paired and no QR window asking for a code, nothing runs:
/// no relay link, no `tailscale` command, and Settings opening starts
/// neither (mission-127, B1).
#[tokio::test]
async fn nothing_runs_without_a_phone_or_a_qr_window() {
    let dir = tempfile::tempdir().unwrap();
    let mut daemon = Daemon::start(dir.path()).await;
    let frame = mobile_frame(&mut daemon.shell, |_| true).await;
    assert_eq!(frame["relay"]["state"], "off");
    assert!(frame["qr"].is_null());
    assert_eq!(frame["phones"], json!([]));
    assert_eq!(frame["url"], "https://app.withhide.dev/");
    event(
        &mut daemon.shell,
        "mobile_observe",
        json!({"observing": true}),
    )
    .await;
    daemon.running.mobile.reconcile().await;
    assert!(
        tokio::time::timeout(Duration::from_millis(300), daemon.relay.accept())
            .await
            .is_err(),
        "no relay link"
    );
    assert_eq!(daemon.fake.calls(), "", "no tailscale command (B1)");
    // The door answers nobody either, and makes no keys for a caller.
    door_closed(daemon.port()).await;
    let saved: Value = std::fs::read(dir.path().join("state/mobile.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default();
    assert!(saved["relay_keys"].is_null(), "{saved}");
    daemon.stop();
}

/// Asserts the door refuses a caller before it names a room, as the relay
/// says a computer is offline while its link is down.
async fn door_closed(port: u16) {
    let (mut door, _) = tokio_tungstenite::connect_async(format!("ws://127.0.0.1:{port}/phone"))
        .await
        .unwrap();
    let Some(Ok(Message::Text(text))) = door.next().await else {
        panic!("a refusal");
    };
    assert!(
        matches!(
            ServerMessage::decode(&text),
            Ok(ServerMessage::Refused {
                reason: Refusal::DeviceOffline
            })
        ),
        "{text}"
    );
}

/// mission-127: while a phone is paired or the QR window wants a code, hide's
/// entry stands on the door's port of this machine's tailnet name, and once
/// its own check through it answered, every phone's `hello` names that name;
/// a phone that came in by the door runs the same session there, and its row
/// says so. With no phone left the entry goes.
#[tokio::test]
async fn the_door_opens_on_its_port_and_a_phone_runs_its_session_there() {
    let dir = tempfile::tempdir().unwrap();
    let mut daemon = Daemon::start(dir.path()).await;
    let port = daemon.port();
    let qr = daemon.show_qr().await;
    daemon.running.mobile.reconcile().await;
    assert_eq!(
        daemon.fake.proxy(DIRECT_PORT),
        Some(format!("http://127.0.0.1:{port}"))
    );
    assert!(
        daemon.fake.proxy(443).is_none(),
        "443 is the person's own, never hide's"
    );
    assert!(
        daemon.fake.calls().contains(&format!(
            "serve --bg --yes --https={DIRECT_PORT} http://127.0.0.1:{port}"
        )),
        "{}",
        daemon.fake.calls()
    );
    let (mut socket, answer) = pair(port, &qr).await;
    assert_eq!(answer["type"], "paired", "{answer}");
    assert_eq!(answer["name"], "iPhone");
    let phone_id = answer["phone_id"].as_str().unwrap().to_owned();
    let hello = loop {
        let frame = next_frame(&mut socket).await.expect("hello");
        if frame["type"] == "hello" {
            break frame;
        }
    };
    assert_eq!(hello["direct"], json!({"host": DNS}), "{hello}");
    let listed = mobile_frame(&mut daemon.shell, |frame| {
        frame["phones"][0]["connected"] == true
    })
    .await;
    assert_eq!(listed["phones"][0]["road"], "direct");
    assert_eq!(listed["phones"][0]["rescan"], false);
    assert!(listed["qr"].is_null(), "single use code");
    send_phone(&mut socket, json!({"type": "ping", "id": 41})).await;
    assert_eq!(
        next_pong(&mut socket).await,
        json!({"type": "pong", "id": 41})
    );
    // A pass that finds its own entry in place adds nothing and checks the
    // door again only when the name or the port changed.
    daemon.running.mobile.reconcile().await;
    assert_eq!(daemon.fake.calls().matches("serve --bg").count(), 1);
    // A stale code is refused on the door as on the relay.
    let (_stale, answer) = pair(port, &qr).await;
    assert_eq!(answer, json!({"type": "refused", "reason": "code_expired"}));

    revoke_from_settings(&mut daemon.shell, &phone_id).await;
    let revoked = loop {
        let frame = next_frame(&mut socket).await.expect("why it is let go");
        if frame["type"] == "refused" {
            break frame;
        }
    };
    assert_eq!(revoked, json!({"type": "refused", "reason": "revoked"}));
    // The phone says it read that, as its app does, so nobody is left to be
    // told, and the computer closes its end.
    socket.confirm().await;
    assert_eq!(next_frame(&mut socket).await, None);
    // With no phone left the door closes with the relay link.
    door_closed(port).await;
    daemon.running.mobile.reconcile().await;
    assert!(daemon.fake.proxy(DIRECT_PORT).is_none());
    assert!(
        daemon.fake.calls().contains(&format!(
            "serve --yes --https={DIRECT_PORT} --set-path=/ off"
        )),
        "{}",
        daemon.fake.calls()
    );
    link_closed(daemon.link.as_mut().unwrap()).await;
    daemon.stop();
}

/// An entry an older build left on 443 for the `/m/` page is removed, only
/// when it is still hide's own; someone else's entry there stays untouched.
#[tokio::test]
async fn an_entry_an_older_build_left_on_443_is_removed_only_when_it_is_hides() {
    for (target, ours) in [
        ("http://127.0.0.1:40123", true),
        ("http://127.0.0.1:3000", false),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let state = dir.path().join("state");
        std::fs::create_dir_all(&state).unwrap();
        std::fs::write(
            state.join("mobile.json"),
            json!({"enabled": true, "method": "tailscale",
                "serve": {"dns_name": DNS, "port": 40123, "added_at": 1}})
            .to_string(),
        )
        .unwrap();
        let fake = FakeTailscale::new(dir.path());
        fake.ready();
        fake.add_entry(443, target);
        let daemon = Daemon::start_with(dir.path(), fake).await;
        daemon.running.mobile.reconcile().await;
        assert_eq!(
            daemon.fake.proxy(443).is_none(),
            ours,
            "{target}: {}",
            daemon.fake.calls()
        );
        let saved: Value =
            serde_json::from_slice(&std::fs::read(state.join("mobile.json")).unwrap()).unwrap();
        assert!(saved["serve"].is_null(), "the record goes either way");
        assert!(
            daemon.fake.proxy(DIRECT_PORT).is_none(),
            "no door with no phone"
        );
        daemon.stop();
    }
}

/// The record of an older build's 443 entry outlives a Tailscale CLI that is
/// briefly missing: nothing could ask whether the entry is still there, so
/// the record stays, and the pass after the CLI is back removes the entry.
#[tokio::test]
async fn an_older_builds_443_record_survives_a_missing_cli_until_its_entry_goes() {
    let dir = tempfile::tempdir().unwrap();
    let state = dir.path().join("state");
    std::fs::create_dir_all(&state).unwrap();
    std::fs::write(
        state.join("mobile.json"),
        json!({"serve": {"dns_name": DNS, "port": 40123, "added_at": 1}}).to_string(),
    )
    .unwrap();
    let fake = FakeTailscale::new(dir.path());
    fake.ready();
    fake.add_entry(443, "http://127.0.0.1:40123");
    let away = dir.path().join("tailscale-away");
    std::fs::rename(&fake.bin, &away).unwrap();
    let daemon = Daemon::start_with(dir.path(), fake).await;
    let saved = || -> Value {
        serde_json::from_slice(&std::fs::read(state.join("mobile.json")).unwrap()).unwrap()
    };
    daemon.running.mobile.reconcile().await;
    assert_eq!(
        saved()["serve"]["port"],
        40123,
        "kept while no CLI can be asked"
    );
    assert_eq!(
        daemon.fake.proxy(443),
        Some("http://127.0.0.1:40123".to_owned())
    );
    std::fs::rename(&away, &daemon.fake.bin).unwrap();
    daemon.running.mobile.reconcile().await;
    assert!(daemon.fake.proxy(443).is_none(), "{}", daemon.fake.calls());
    assert!(
        saved()["serve"].is_null(),
        "let go once its entry is removed"
    );
    daemon.stop();
}

/// The door's entry is added only after the record that says hide owns it is
/// on disk: with the settings file unwritable nothing is added, so no entry
/// is left that a later start with no phone and no QR would not know to
/// remove; once the file can be written the entry is added and recorded.
#[tokio::test]
async fn the_door_entry_is_added_only_after_its_record_is_saved() {
    let dir = tempfile::tempdir().unwrap();
    let mut daemon = Daemon::start(dir.path()).await;
    let settings = dir.path().join("state/mobile.json");
    // A folder, not empty, where the settings file goes: no write can
    // replace it, whatever the account may do past permissions.
    let _ = std::fs::remove_file(&settings);
    std::fs::create_dir_all(settings.join("held")).unwrap();
    event(&mut daemon.shell, "mobile_show_code", json!({})).await;
    // The QR window wants the roads (its keys cannot be saved either).
    mobile_frame(&mut daemon.shell, |frame| frame["relay"]["state"] != "off").await;
    daemon.running.mobile.reconcile().await;
    assert!(
        daemon.fake.calls().contains("serve status"),
        "the pass came to the add: {}",
        daemon.fake.calls()
    );
    assert!(
        !daemon.fake.calls().contains("--bg"),
        "{}",
        daemon.fake.calls()
    );
    assert!(daemon.fake.proxy(DIRECT_PORT).is_none());

    std::fs::remove_dir_all(&settings).unwrap();
    daemon.running.mobile.reconcile().await;
    let port = daemon.port();
    assert_eq!(
        daemon.fake.proxy(DIRECT_PORT),
        Some(format!("http://127.0.0.1:{port}"))
    );
    let saved: Value = serde_json::from_slice(&std::fs::read(&settings).unwrap()).unwrap();
    assert_eq!(saved["serve"]["https_port"], DIRECT_PORT, "{saved}");
    assert_eq!(saved["serve"]["port"], port, "{saved}");
    daemon.running.mobile.shutdown().await;
    daemon.stop();
}

/// Someone else's entry on the door's port, a refused command or a logged
/// out Tailscale leaves the door closed and unnamed, and the relay carries
/// the phone; an add that took but then reported a failure is recognised as
/// hide's own on the next pass. None of it reaches the screen.
#[tokio::test]
async fn a_door_that_cannot_open_is_never_named_and_the_relay_carries_the_phone() {
    let dir = tempfile::tempdir().unwrap();
    let mut daemon = Daemon::start(dir.path()).await;
    let port = daemon.port();
    // Someone's own server, alive on the port their entry points at.
    let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let theirs = json!({"TCP": {DIRECT_PORT.to_string(): {"HTTPS": true}},
        "Web": {format!("{DNS}:{DIRECT_PORT}"): {"Handlers": {"/": {"Proxy": format!("http://127.0.0.1:{}", server.local_addr().unwrap().port())}}}}});
    daemon.fake.set_serve(theirs);
    let (_socket, qr, _phone_id, credential) = daemon.paired_phone().await;
    daemon.running.mobile.reconcile().await;
    assert!(
        !daemon.fake.calls().contains("--bg"),
        "nothing added over theirs"
    );
    let hello = |answer: Value| {
        assert_eq!(answer["type"], "hello", "{answer}");
        answer
    };
    let (_first, answer) = phone(port, &qr, &credential).await;
    assert!(hello(answer).get("direct").is_none());
    event(
        &mut daemon.shell,
        "mobile_observe",
        json!({"observing": true}),
    )
    .await;
    let frame = mobile_frame(&mut daemon.shell, |frame| {
        frame["relay"]["state"] == "connected"
    })
    .await;
    assert!(frame.get("failure").is_none() && frame.get("exposure").is_none());

    // A refused add: nothing is left behind, and no name is given.
    std::fs::remove_file(daemon.fake.state.join("serve.json")).unwrap();
    std::fs::write(daemon.fake.state.join("fail-serve"), "").unwrap();
    daemon.running.mobile.reconcile().await;
    assert!(daemon.fake.proxy(DIRECT_PORT).is_none());
    let (_second, answer) = phone(port, &qr, &credential).await;
    assert!(hello(answer).get("direct").is_none());
    let saved: Value =
        serde_json::from_slice(&std::fs::read(dir.path().join("state/mobile.json")).unwrap())
            .unwrap();
    assert!(saved["serve"].is_null(), "{saved}");

    // An add that took and then failed is hide's own on the next pass.
    std::fs::remove_file(daemon.fake.state.join("fail-serve")).unwrap();
    std::fs::write(daemon.fake.state.join("apply-then-fail"), "").unwrap();
    daemon.running.mobile.reconcile().await;
    std::fs::remove_file(daemon.fake.state.join("apply-then-fail")).unwrap();
    daemon.running.mobile.reconcile().await;
    assert_eq!(
        daemon.fake.calls().matches("--bg").count(),
        2,
        "the refused add and the one that took, not a third"
    );
    let (_third, answer) = phone(port, &qr, &credential).await;
    assert_eq!(hello(answer)["direct"]["host"], DNS);

    // Logged out: the name is withdrawn from the next hello.
    daemon.fake.logged_out();
    daemon.running.mobile.reconcile().await;
    let (_fourth, answer) = phone(port, &qr, &credential).await;
    assert!(hello(answer).get("direct").is_none());
    daemon.running.mobile.shutdown().await;
    daemon.stop();
}

/// A restart on another port finds hide's own entry there and points it at
/// the new port, once.
#[tokio::test]
async fn a_restart_on_a_new_port_moves_hides_entry() {
    let dir = tempfile::tempdir().unwrap();
    let state = dir.path().join("state");
    std::fs::create_dir_all(&state).unwrap();
    std::fs::write(
        state.join("mobile.json"),
        json!({"serve": {"dns_name": DNS, "https_port": DIRECT_PORT, "port": 40999, "added_at": 1}})
            .to_string(),
    )
    .unwrap();
    let fake = FakeTailscale::new(dir.path());
    fake.ready();
    fake.add_entry(DIRECT_PORT, "http://127.0.0.1:40999");
    let mut daemon = Daemon::start_with(dir.path(), fake).await;
    let port = daemon.port();
    daemon.show_qr().await;
    daemon.running.mobile.reconcile().await;
    assert_eq!(
        daemon.fake.proxy(DIRECT_PORT),
        Some(format!("http://127.0.0.1:{port}"))
    );
    let calls = daemon.fake.calls();
    assert_eq!(calls.matches("off").count(), 1, "{calls}");
    assert_eq!(calls.matches("--bg").count(), 1, "{calls}");
    daemon.running.mobile.shutdown().await;
    assert!(
        daemon.fake.proxy(DIRECT_PORT).is_none(),
        "a graceful stop takes hide's entry down"
    );
    daemon.stop();
}

/// An entry in hide's shape that the record does not name is judged by what
/// it points at: this daemon's own port is taken back as it is (a record
/// another Tailscale account overwrote), and a port nothing listens on (a
/// daemon killed with its state folder) is replaced, so neither leaves the
/// door closed for good.
#[tokio::test]
async fn an_unrecorded_entry_is_taken_back_when_it_is_this_daemons_or_its_target_is_gone() {
    let dir = tempfile::tempdir().unwrap();
    let gone = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let fake = FakeTailscale::new(dir.path());
    fake.ready();
    fake.add_entry(DIRECT_PORT, &format!("http://127.0.0.1:{gone}"));
    let mut daemon = Daemon::start_with(dir.path(), fake).await;
    let port = daemon.port();
    daemon.show_qr().await;
    daemon.running.mobile.reconcile().await;
    assert_eq!(
        daemon.fake.proxy(DIRECT_PORT),
        Some(format!("http://127.0.0.1:{port}"))
    );
    let calls = daemon.fake.calls();
    assert_eq!(calls.matches("off").count(), 1, "{calls}");
    assert_eq!(calls.matches("--bg").count(), 1, "{calls}");

    // The record lost, the entry to this daemon stays and is recorded again.
    let mobile_json = dir.path().join("state/mobile.json");
    let mut saved: Value = serde_json::from_slice(&std::fs::read(&mobile_json).unwrap()).unwrap();
    saved["serve"]["dns_name"] = json!("other.tailnet.ts.net");
    std::fs::write(&mobile_json, saved.to_string()).unwrap();
    daemon.running.mobile.shutdown().await;
    daemon.stop();
    let fake = FakeTailscale::new(dir.path());
    fake.ready();
    let mut daemon = Daemon::start_with(dir.path(), fake).await;
    let port = daemon.port();
    daemon
        .fake
        .add_entry(DIRECT_PORT, &format!("http://127.0.0.1:{port}"));
    let before = daemon.fake.calls();
    daemon.show_qr().await;
    daemon.running.mobile.reconcile().await;
    let calls = daemon.fake.calls();
    let since = &calls[before.len()..];
    assert!(!since.contains("--bg") && !since.contains("off"), "{since}");
    let saved: Value = serde_json::from_slice(&std::fs::read(&mobile_json).unwrap()).unwrap();
    assert_eq!(saved["serve"]["dns_name"], DNS, "{saved}");
    assert_eq!(saved["serve"]["port"], port, "{saved}");
    daemon.running.mobile.shutdown().await;
    daemon.stop();
}

/// Through `tailscale serve` only the door answers: the windows' socket,
/// the page, its assets and the health check are not there, whatever Host
/// or Origin the caller claims, and the `/m/` page is gone everywhere.
#[tokio::test]
async fn the_tailnet_reaches_only_the_phone_door() {
    let dir = tempfile::tempdir().unwrap();
    let mut daemon = Daemon::start(dir.path()).await;
    let port = daemon.port();
    let tailnet_host = format!("Host: {DNS}");
    for path in ["/health", "/", "/ws", "/m/", "/assets/app.js", "/relay"] {
        assert_eq!(
            http_status(port, path, &[&tailnet_host]).await,
            "404",
            "{path}"
        );
    }
    // Tailscale routes by TLS name, so a tailnet caller can claim a loopback
    // Host; the forwarded-for header serve always adds still gives it away.
    let loopback_host = format!("Host: 127.0.0.1:{port}");
    assert_eq!(
        http_status(
            port,
            "/health",
            &[&loopback_host, "X-Forwarded-For: 100.64.0.7"]
        )
        .await,
        "404"
    );
    assert_eq!(http_status(port, "/health", &[]).await, "200");
    assert_eq!(http_status(port, "/m/missing.js", &[]).await, "404");
    let mut forged = format!("ws://127.0.0.1:{port}/ws")
        .into_client_request()
        .unwrap();
    forged
        .headers_mut()
        .insert(ORIGIN, loopback(port).parse().unwrap());
    forged.headers_mut().insert(
        "tailscale-user-login",
        "someone@example.com".parse().unwrap(),
    );
    assert!(
        tokio_tungstenite::connect_async(forged).await.is_err(),
        "the windows' socket is not on the tailnet"
    );
    // The door is, with the headers serve adds.
    let qr = daemon.show_qr().await;
    let mut socket = Phone::open_with(
        port,
        &qr,
        &[
            ("x-forwarded-for", "100.64.0.7"),
            ("tailscale-user-login", "someone@example.com"),
        ],
    )
    .await;
    send_phone(
        &mut socket,
        json!({"client_kind": "phone", "pair": qr.code, "name": "iPhone"}),
    )
    .await;
    assert_eq!(next_frame(&mut socket).await.unwrap()["type"], "paired");
    daemon.stop();
}

/// The door speaks only the phone half of the relay: a join that names
/// another room, or anything but a join, is refused before any session.
#[tokio::test]
async fn the_door_refuses_a_join_for_another_room() {
    let dir = tempfile::tempdir().unwrap();
    let mut daemon = Daemon::start(dir.path()).await;
    daemon.show_qr().await;
    for first in [
        ClientMessage::Phone {
            version: 1,
            room: "A".repeat(43),
        }
        .encode()
        .unwrap(),
        json!({"client_kind": "phone", "pair": "x"}).to_string(),
    ] {
        let (mut socket, _) =
            tokio_tungstenite::connect_async(format!("ws://127.0.0.1:{}/phone", daemon.port()))
                .await
                .unwrap();
        socket.send(Message::Text(first.into())).await.unwrap();
        let Some(Ok(Message::Text(text))) = socket.next().await else {
            panic!("a refusal");
        };
        assert!(
            matches!(
                ServerMessage::decode(&text),
                Ok(ServerMessage::Refused { .. })
            ),
            "{text}"
        );
    }
    daemon.stop();
}

#[tokio::test]
async fn the_last_mobile_page_closing_takes_the_shown_code_with_it() {
    let dir = tempfile::tempdir().unwrap();
    let mut daemon = Daemon::start(dir.path()).await;
    event(
        &mut daemon.shell,
        "mobile_observe",
        json!({"observing": true}),
    )
    .await;
    daemon.show_qr().await;
    // Another window that never opened Settings › Devices is not an observer.
    let mut other = renderer(&daemon.running).await;
    mobile_frame(&mut other, |frame| frame["qr"].is_string()).await;
    let Daemon {
        running,
        shell,
        mut link,
        ..
    } = daemon;
    drop(shell);
    mobile_frame(&mut other, |frame| frame["qr"].is_null()).await;
    // With no phone, the relay link goes with the code.
    link_closed(link.as_mut().unwrap()).await;
    running.mobile.shutdown().await;
    running.stop();
}

#[tokio::test]
async fn phones_are_capped_and_revoked() {
    let dir = tempfile::tempdir().unwrap();
    let mut daemon = Daemon::start(dir.path()).await;
    let port = daemon.port();
    let mut credentials = Vec::new();
    for _ in 0..4 {
        let (socket, _qr, phone_id, credential) = daemon.paired_phone().await;
        drop(socket);
        credentials.push((phone_id, credential));
    }
    let qr = daemon.show_qr().await;
    event(
        &mut daemon.shell,
        "mobile_observe",
        json!({"observing": true}),
    )
    .await;
    let frame = mobile_frame(&mut daemon.shell, |frame| {
        frame["phones"]
            .as_array()
            .is_some_and(|phones| phones.len() == 4)
    })
    .await;
    assert_eq!(frame["max_phones"], 4);
    let (_fifth, answer) = pair(port, &qr).await;
    assert_eq!(
        answer,
        json!({"type": "refused", "reason": "phone_limit"}),
        "B14"
    );
    // A phone's vocabulary: everything else is refused (B17).
    let (mut socket, hello) = phone(port, &qr, &credentials[0].1).await;
    assert_eq!(hello["type"], "hello");
    for request in [
        json!({"type": "file_open", "path": "/etc/hosts"}),
        json!({"schema_version": 2, "kind": "ui_state_update", "payload": {}}),
        json!({"type": "snapshot"}),
        json!({"type": "open", "device_id": "local", "pane_id": "w9:p9"}),
    ] {
        send_phone(&mut socket, request).await;
    }
    let mut refused = 0;
    let mut gone = 0;
    while refused + gone < 4 {
        let frame = next_frame(&mut socket).await.expect("an answer");
        match frame["type"].as_str() {
            Some("refused_request") => refused += 1,
            Some("rows") => {
                assert_eq!(
                    frame["state"], "gone",
                    "a pane that is no agent is not opened"
                );
                gone += 1;
            }
            _ => {}
        }
    }
    // Revoking closes its live connection and a second revoke is quiet (B15, B9).
    event(
        &mut daemon.shell,
        "mobile_revoke",
        json!({"phone_id": credentials[0].0}),
    )
    .await;
    event(
        &mut daemon.shell,
        "mobile_revoke",
        json!({"phone_id": credentials[0].0}),
    )
    .await;
    let mut revoked = None;
    while let Some(frame) = next_frame(&mut socket).await {
        if frame["type"] == "refused" {
            revoked = Some(frame);
            socket.confirm().await;
        }
    }
    assert_eq!(
        revoked,
        Some(json!({"type": "refused", "reason": "revoked"}))
    );
    let (_again, answer) = phone(port, &qr, &credentials[0].1).await;
    assert_eq!(
        answer,
        json!({"type": "refused", "reason": "revoked"}),
        "B16"
    );
    let frame = mobile_frame(&mut daemon.shell, |frame| {
        frame["phones"]
            .as_array()
            .is_some_and(|phones| phones.len() == 3)
    })
    .await;
    assert!(
        frame["phones"]
            .as_array()
            .unwrap()
            .iter()
            .all(|phone| phone["id"] != credentials[0].0)
    );
    daemon.stop();
}

/// The seven-day rule holds at start for every phone, and a phone paired the
/// old Tailscale way that is still within it is listed to scan the QR again,
/// outside the four-phone cap, and is not let in (mission-127).
#[tokio::test]
async fn a_phone_unseen_for_seven_days_is_revoked_at_start_and_an_old_one_is_listed_to_scan_again()
{
    let dir = tempfile::tempdir().unwrap();
    let state = dir.path().join("state");
    std::fs::create_dir_all(&state).unwrap();
    let week = 7 * 24 * 60 * 60 * 1000_u64;
    let now = hided::mobile::now_ms();
    let hash = |credential: &str| hided::mobile::phones::credential_hash(credential);
    std::fs::write(
        state.join("phones.json"),
        json!({"phones": [
            {"id": "old", "name": "iPad", "credential_sha256": hash("old-credential"), "paired_at_ms": 0, "last_seen_ms": now - week - 1000,
             "notifications": "on", "origin": "relay", "push": {"endpoint": "https://web.push.apple.com/x", "p256dh": "k", "auth": "a"}},
            {"id": "recent", "name": "iPhone", "credential_sha256": hash("recent-credential"), "paired_at_ms": 0, "last_seen_ms": now - 3 * 24 * 60 * 60 * 1000, "origin": "relay"},
            {"id": "tailnet", "name": "Galaxy", "credential_sha256": hash("tailnet-credential"), "paired_at_ms": 0, "last_seen_ms": now, "origin": {"paired": DNS}},
        ]})
        .to_string(),
    )
    .unwrap();
    let mut daemon = Daemon::start(dir.path()).await;
    let port = daemon.port();
    let frame = mobile_frame(&mut daemon.shell, |_| true).await;
    let phones = frame["phones"].as_array().unwrap();
    assert_eq!(
        phones
            .iter()
            .map(|phone| (phone["id"].as_str().unwrap(), phone["rescan"] == true))
            .collect::<Vec<_>>(),
        [("recent", false), ("tailnet", true)]
    );
    assert_eq!(
        phones[0]["revoke_at_ms"],
        phones[0]["last_seen_ms"].as_u64().unwrap() + week
    );
    let file = std::fs::read_to_string(state.join("phones.json")).unwrap();
    assert!(
        !file.contains("web.push.apple.com"),
        "the subscription went with it (B36)"
    );
    let qr = daemon.show_qr().await;
    for credential in ["old-credential", "tailnet-credential"] {
        let (_socket, answer) = phone(port, &qr, credential).await;
        assert_eq!(answer, json!({"type": "refused", "reason": "revoked"}));
    }
    daemon.stop();
}

/// Opens the start sheet and returns the catalog hided sends for it.
async fn open_sheet(socket: &mut Phone) -> Value {
    send_phone(socket, json!({"type": "start_sheet", "open": true})).await;
    loop {
        let frame = next_frame(socket).await.expect("a start catalog");
        if frame["type"] == "start_catalog"
            && frame["targets"].as_array().is_some_and(|t| !t.is_empty())
        {
            return frame;
        }
    }
}

async fn start_result(socket: &mut Phone, request_id: &str) -> Value {
    loop {
        let frame = next_frame(socket).await.expect("a start result");
        if frame["type"] == "start_result" && frame["request_id"] == request_id {
            return frame;
        }
    }
}

/// Every distinct answer the core's snapshot carries for `request_id` within `window`:
/// its task slot and its last error, as the desktop shell would read them.
async fn core_answers(shell: &mut Socket, request_id: &str, window: Duration) -> Vec<Value> {
    let deadline = tokio::time::Instant::now() + window;
    let mut seen: Vec<Value> = Vec::new();
    while let Ok(Some(frame)) = tokio::time::timeout_at(deadline, next_frame(shell)).await {
        for pointer in [
            "/payload/rest/status/last_error",
            "/payload/rest/task_operation",
        ] {
            if let Some(value) = frame.pointer(pointer)
                && value["request_id"] == request_id
                && !seen.contains(value)
            {
                seen.push(value.clone());
            }
        }
    }
    seen
}

#[tokio::test]
async fn a_start_from_an_unadmitted_phone_is_refused_and_nothing_reaches_the_core() {
    let dir = tempfile::tempdir().unwrap();
    seed_project(dir.path());
    let mut daemon = Daemon::start(dir.path()).await;
    let (mut socket, qr, phone_id, credential) = daemon.paired_phone().await;
    let _ = &qr;
    let catalog = open_sheet(&mut socket).await;
    let target = first_target(&catalog);
    let start = |request_id: &str| json!({"type": "start_agent", "request_id": request_id, "text": "테스트 고쳐줘", "target": target.as_str(), "kind": "claude"});
    // A connection with no credential never reaches the vocabulary (B45).
    let (mut stranger, refused) = phone(daemon.port(), &qr, &"0".repeat(64)).await;
    assert_eq!(refused["type"], "refused");
    let _ = stranger.try_send(start("stranger-1")).await;
    // A phone revoked after it connected is refused before anything is dispatched.
    revoke_from_settings(&mut daemon.shell, &phone_id).await;
    let answer = daemon
        .running
        .mobile
        .start_agent(&phone_id, &start("revoked-1"))
        .await;
    assert_eq!(answer["ok"], false);
    assert_eq!(answer["reason"], "revoked");
    // The QR window keeps the roads up with no phone left, so the revoked
    // credential is answered as revoked. The link went with the last phone,
    // so the relay is admitted again as it redials.
    daemon.link = None;
    daemon.show_qr().await;
    let (_again, answer) = phone(daemon.port(), &qr, &credential).await;
    assert_eq!(answer, json!({"type": "refused", "reason": "revoked"}));
    for request_id in ["stranger-1", "revoked-1"] {
        let answers = core_answers(&mut daemon.shell, request_id, Duration::from_millis(800)).await;
        assert!(answers.is_empty(), "the core saw {request_id}: {answers:?}");
    }
    daemon.stop();
}

/// The next `pong` the phone receives, with the other frames passed over.
async fn next_pong(socket: &mut Phone) -> Value {
    loop {
        let frame = next_frame(socket).await.expect("a pong");
        if frame["type"] == "pong" {
            return frame;
        }
    }
}

#[tokio::test]
async fn a_ping_gets_its_number_back_until_the_phone_is_revoked() {
    let dir = tempfile::tempdir().unwrap();
    let mut daemon = Daemon::start(dir.path()).await;
    let (mut socket, qr, phone_id, _credential) = daemon.paired_phone().await;
    let _ = &qr;
    send_phone(&mut socket, json!({"type": "ping", "id": 41})).await;
    assert_eq!(
        next_pong(&mut socket).await,
        json!({"type": "pong", "id": 41})
    );
    // An input is written beside the socket loop and answers as a frame; the loop keeps answering after it.
    send_phone(
        &mut socket,
        json!({"type": "input", "request_id": "r-1", "device_id": "local", "pane_id": "w9:p9", "text": "hi"}),
    )
    .await;
    send_phone(&mut socket, json!({"type": "ping", "id": 40})).await;
    let mut result = None;
    let mut pong = None;
    while result.is_none() || pong.is_none() {
        let frame = next_frame(&mut socket).await.expect("an answer");
        match frame["type"].as_str() {
            Some("input_result") => result = Some(frame),
            Some("pong") => pong = Some(frame),
            _ => {}
        }
    }
    assert_eq!(result.unwrap()["request_id"], "r-1");
    assert_eq!(pong.unwrap(), json!({"type": "pong", "id": 40}));
    // A ping with no number is refused and recorded; the connection stays and the next one is answered.
    send_phone(&mut socket, json!({"type": "ping"})).await;
    send_phone(&mut socket, json!({"type": "ping", "id": 42})).await;
    assert_eq!(
        next_pong(&mut socket).await,
        json!({"type": "pong", "id": 42})
    );
    // A phone no longer let in is never answered with a pong.
    revoke_from_settings(&mut daemon.shell, &phone_id).await;
    let _ = socket.try_send(json!({"type": "ping", "id": 43})).await;
    let mut refused = false;
    while let Some(frame) = next_frame(&mut socket).await {
        assert_ne!(frame["type"], "pong", "{frame}");
        refused |= frame == json!({"type": "refused", "reason": "revoked"});
    }
    assert!(refused, "a revoked phone is told why");
    daemon.stop();
}

#[tokio::test]
async fn a_repeated_start_request_id_starts_once_and_returns_the_first_answer() {
    let dir = tempfile::tempdir().unwrap();
    seed_project(dir.path());
    let mut daemon = Daemon::start(dir.path()).await;
    let (mut socket, qr, _phone_id, _credential) = daemon.paired_phone().await;
    let _ = &qr;
    let target = first_target(&open_sheet(&mut socket).await);
    let start = json!({"type": "start_agent", "request_id": "retry-1", "text": "테스트 고쳐줘", "target": target.as_str(), "kind": "claude"});
    send_phone(&mut socket, start.clone()).await;
    let first = start_result(&mut socket, "retry-1").await;
    assert_ne!(first["reason"], "unknown_target", "{first}");
    // The core answered the request id once; a network retry of the same id
    // changes nothing and gets the same answer.
    let before = core_answers(&mut daemon.shell, "retry-1", Duration::from_millis(500)).await;
    assert!(!before.is_empty(), "the core never saw the start");
    send_phone(&mut socket, start).await;
    let second = start_result(&mut socket, "retry-1").await;
    assert_eq!(second, first);
    let after = core_answers(&mut daemon.shell, "retry-1", Duration::from_millis(800)).await;
    assert!(
        after.iter().all(|value| before.contains(value)),
        "a second start reached the core: {after:?}"
    );
    daemon.stop();
}

#[tokio::test]
async fn a_start_the_sheet_never_offered_is_refused_by_the_daemon() {
    let dir = tempfile::tempdir().unwrap();
    seed_project(dir.path());
    let mut daemon = Daemon::start(dir.path()).await;
    let (mut socket, qr, _phone_id, _credential) = daemon.paired_phone().await;
    let _ = &qr;
    let offered = first_target(&open_sheet(&mut socket).await);
    for (request_id, target, kind, reason) in [
        ("bad-target", "/etc", "claude", "unknown_target"),
        ("bad-kind", offered.as_str(), "terminal", "unknown_kind"),
        ("old-home", "home:local", "claude", "unknown_target"),
    ] {
        send_phone(
            &mut socket,
            json!({"type": "start_agent", "request_id": request_id, "text": "x", "target": target, "kind": kind}),
        )
        .await;
        let answer = start_result(&mut socket, request_id).await;
        assert_eq!(
            (answer["ok"].clone(), answer["reason"].clone()),
            (json!(false), json!(reason))
        );
        assert!(
            core_answers(&mut daemon.shell, request_id, Duration::from_millis(300))
                .await
                .is_empty()
        );
    }
    send_phone(
        &mut socket,
        json!({"type": "start_agent", "request_id": "not a valid id", "text": "x", "target": offered.as_str(), "kind": "claude"}),
    )
    .await;
    loop {
        let frame = next_frame(&mut socket).await.expect("an answer");
        if frame["type"] == "start_result" {
            assert_eq!(frame["reason"], "invalid_request");
            break;
        }
    }
    daemon.stop();
}

/// A project registered in the state folder before the daemon starts, so the
/// start sheet has a target (Hide keeps no Home to start in: PRD
/// retire-hide-home D-01). It needs no pane, so no holder starts.
fn seed_project(dir: &Path) {
    let project = hide_platform::fs::identity::canonical(dir)
        .unwrap()
        .join("work");
    std::fs::create_dir_all(&project).unwrap();
    let state = dir.join("state");
    std::fs::create_dir_all(&state).unwrap();
    let node = hide_platform::host::machine_id().unwrap();
    std::fs::write(
        state.join("core-state.json"),
        json!({"schema_version": 1, "expanded_paths": [], "workspace_registrations": [
            {"id": "workspace:work", "label": "work", "path": project.to_string_lossy(), "device_id": node, "pinned": true}
        ]})
        .to_string(),
    )
    .unwrap();
}

/// The id of the first target a start catalog lists.
fn first_target(catalog: &Value) -> String {
    catalog["targets"][0]["id"].as_str().unwrap().to_owned()
}

/// The desktop app's agent notifications share the phone's follower but not
/// its setting: only a desktop window can turn them on (PRD
/// first-run-onboarding D-14), and a browser tab asking is refused.
#[tokio::test]
async fn only_a_desktop_window_turns_agent_notifications_on() {
    let dir = tempfile::tempdir().unwrap();
    let daemon = Daemon::start(dir.path()).await;
    let running = &daemon.running;
    let mut tab = connect(running.port, &loopback(running.port)).await;
    tab.send(Message::Text(
        json!({"token": running.token, "schema_version": 2, "client_kind": "web"})
            .to_string()
            .into(),
    ))
    .await
    .unwrap();
    event(&mut tab, "desktop_notices", json!({"wanted": true})).await;
    loop {
        let frame = next_frame(&mut tab).await.expect("socket open");
        if frame["type"] == "refused" {
            assert_eq!(frame["payload"]["kind"], "desktop_notices");
            assert_eq!(frame["payload"]["reason"], "not_here");
            break;
        }
    }

    let mut window = renderer(running).await;
    event(&mut window, "desktop_notices", json!({"wanted": true})).await;
    event(&mut window, "desktop_notices", json!({"wanted": "yes"})).await;
    loop {
        let frame = next_frame(&mut window).await.expect("socket open");
        if frame["type"] == "error" {
            assert_eq!(
                frame["message"], "desktop_notices.wanted must be a boolean",
                "the well-formed request before it was taken without an error"
            );
            break;
        }
    }
    daemon.stop();
}

/// Views the agent of the pane `w1:p7`, closed since, opened on files of the
/// seeded project and that are still open: each its id, its file's name and
/// its kind. Answers this machine's id and the project's folder.
fn seed_opened(dir: &Path, views: &[(&str, &str, &str)]) -> (String, std::path::PathBuf) {
    seed_project(dir);
    let state = dir.join("state");
    hide_platform::fs::private::restrict_to_owner(&state).unwrap();
    let private = |name: &str, content: Value| {
        let mut file = hide_platform::fs::private::create_new_file(&state.join(name)).unwrap();
        std::io::Write::write_all(&mut file, content.to_string().as_bytes()).unwrap();
    };
    let node = hide_platform::host::machine_id().unwrap();
    let work = hide_platform::fs::identity::canonical(dir.join("work")).unwrap();
    // The digest of the native session below, as every registration keeps it.
    let digest = "78b61bd4cb4a536692684f0b0151f2017c9fd027bd5be6f38ec278960ad90bd1";
    let opener = json!({
        "device_id": node, "terminal_id": "term-run", "session": digest,
        "provider": "claude", "name": "run",
    });
    let displays: Vec<Value> = views
        .iter()
        .map(|(id, name, kind)| {
            json!({
                "id": id, "path": work.join(name).to_string_lossy(), "kind": kind,
                "committed": (*kind == "diff").then_some(false),
                "opener": opener, "openers": [opener],
            })
        })
        .collect();
    private(
        "workspace-views.json",
        json!({"schema_version": 6, "workspaces": [{
            "device_id": node, "path": work.to_string_lossy(),
            "shelf": {
                "root": {"area": {"id": "a1", "active": displays[0]["id"], "displays": displays}},
                "active_area": "a1", "next_id": 10,
            },
        }]}),
    );
    let ledger = hide_core::delivery::ledger::Ledger {
        next_id: 2,
        agents: vec![hide_core::coordination::AgentRecord {
            id: "agent-1".into(),
            name: None,
            machine: node.clone(),
            host_scope: node.clone(),
            native_machine: node.clone(),
            session: "native-run".into(),
            instance: "w1:p7".into(),
            terminal_id: Some("term-run".into()),
            pane: "w1:p7".into(),
            parent: None,
            origin: None,
            project: None,
            actor: hide_core::delivery::Actor {
                pane_id: "w1:p7".into(),
                name: "w1:p7".into(),
                kind: "claude".into(),
                device_id: node.clone(),
                session: Some(digest.into()),
            },
            ended: true,
            ended_explicitly: false,
            forked: false,
            successor: None,
            end: None,
            said_at: None,
            child_turn: None,
        }],
        ..Default::default()
    };
    private(
        "delivery-ledger.json",
        serde_json::to_value(&ledger).unwrap(),
    );
    (node, work)
}

/// The head of the read `request_id`, or the one frame that answered it, with
/// the bytes of its chunks.
async fn look_read(socket: &mut Phone, request_id: &str) -> (Value, Vec<u8>) {
    let (mut head, mut bytes) = (Value::Null, Vec::new());
    loop {
        let frame = next_frame(socket).await.expect("the read's answer");
        if frame["request_id"] != request_id {
            continue;
        }
        match frame["type"].as_str() {
            Some("look_head") => head = frame,
            Some("look_chunk") => {
                let data = base64::engine::general_purpose::STANDARD
                    .decode(frame["data"].as_str().unwrap())
                    .unwrap();
                bytes.extend(data);
                let ack =
                    json!({"type": "look_ack", "request_id": request_id, "seq": frame["seq"]});
                send_phone(socket, ack).await;
            }
            Some("look_end") => return (head, bytes),
            _ => return (frame, bytes),
        }
    }
}

/// mission-123: a View an agent opened reads on the phone after its pane
/// closed, for as long as the desktop has the View open. The state a daemon
/// finds on disk then is seeded: the project, the View with its opener, and
/// the opener's registration; no pane runs. What the pane has not open now is
/// closed, and the phone's list is what it may read.
#[tokio::test]
async fn a_view_still_open_after_its_agents_pane_closed_reads_on_the_phone() {
    let dir = tempfile::tempdir().unwrap();
    let (node, work) = seed_opened(dir.path(), &[("d2", "metrics.html", "file")]);
    std::fs::write(work.join("metrics.html"), "<h1>Usage metrics</h1>\n").unwrap();
    let mut daemon = Daemon::start(dir.path()).await;
    let (mut socket, qr, _phone_id, _credential) = daemon.paired_phone().await;
    let _ = &qr;
    let pane = |message: Value| {
        let mut message = message;
        message["device_id"] = json!(node);
        message["pane_id"] = json!("w1:p7");
        message
    };
    send_phone(&mut socket, pane(json!({"type": "open"}))).await;
    let looks = loop {
        let frame = next_frame(&mut socket).await.expect("the pane's Views");
        if frame["type"] == "looks" {
            break frame;
        }
    };
    assert_eq!(looks["views"][0]["id"], "d2", "{looks}");
    send_phone(
        &mut socket,
        pane(json!({"type": "look_open", "request_id": "read-1", "view_id": "d2"})),
    )
    .await;
    let head = loop {
        let frame = next_frame(&mut socket).await.expect("the View's content");
        if frame["request_id"] == "read-1" {
            break frame;
        }
    };
    assert_eq!(
        (&head["type"], &head["mode"]),
        (&json!("look_head"), &json!("html")),
        "{head}"
    );
    send_phone(
        &mut socket,
        pane(json!({"type": "look_open", "request_id": "read-2", "view_id": "d9"})),
    )
    .await;
    let closed = loop {
        let frame = next_frame(&mut socket).await.expect("an answer");
        if frame["request_id"] == "read-2" {
            break frame;
        }
    };
    assert_eq!(closed["state"], "closed", "{closed}");
    // The same pane named under another device is not that pane.
    let mut elsewhere = pane(json!({"type": "look_open", "request_id": "read-3", "view_id": "d2"}));
    elsewhere["device_id"] = json!("mini");
    send_phone(&mut socket, elsewhere).await;
    let refused = loop {
        let frame = next_frame(&mut socket).await.expect("an answer");
        if frame["request_id"] == "read-3" {
            break frame;
        }
    };
    assert_eq!(refused["state"], "refused", "{refused}");
    // This machine's pane spelled as a device's names no pane (no device is
    // registered under the node's own id), so the read is refused before the
    // core's catalog, agent row, tool gate or registrations are asked.
    let mut alias = pane(json!({"type": "look_open", "request_id": "read-4", "view_id": "d2"}));
    alias["pane_id"] = json!(hide_core::address::scoped_id(
        &node,
        hide_core::address::Kind::Pane,
        "w1:p7"
    ));
    send_phone(&mut socket, alias).await;
    let refused = loop {
        let frame = next_frame(&mut socket).await.expect("an answer");
        if frame["request_id"] == "read-4" {
            break frame;
        }
    };
    assert_eq!(refused["state"], "refused", "{refused}");
    daemon.stop();
}

/// A change an agent opened reads on the phone as a list and then, a file by
/// its place in that list, as its changed lines; a PDF as its bytes to a
/// phone that says it draws one, and by name alone past the cap or to an
/// older phone.
#[tokio::test]
async fn changed_lines_and_a_pdf_read_on_the_phone_that_draws_them() {
    let dir = tempfile::tempdir().unwrap();
    let opened = [
        ("d1", "total.txt", "diff"),
        ("d2", "report.pdf", "file"),
        ("d3", "large.pdf", "file"),
    ];
    let (node, work) = seed_opened(dir.path(), &opened);
    let git = |arguments: &[&str]| {
        let ran = std::process::Command::new("git")
            .arg("-C")
            .arg(&work)
            .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid"])
            .args(["-c", "core.autocrlf=false"])
            .args(arguments)
            .output()
            .unwrap();
        assert!(ran.status.success(), "git {arguments:?}: {ran:?}");
    };
    git(&["init", "-q"]);
    std::fs::write(work.join("logo.bin"), [0, 1, 2, 3]).unwrap();
    std::fs::write(work.join("total.txt"), "one\ntwo\nthree\n").unwrap();
    std::fs::write(work.join("huge.txt"), "").unwrap();
    git(&["add", "."]);
    git(&["commit", "-q", "-m", "first"]);
    std::fs::write(work.join("logo.bin"), [0, 9, 9, 9]).unwrap();
    std::fs::write(work.join("total.txt"), "one\nTWO\nthree\n").unwrap();
    // Past the host's cap for one diff, 256 KiB.
    std::fs::write(work.join("huge.txt"), "a line of ten\n".repeat(30_000)).unwrap();
    let mut pdf = b"%PDF-1.7\n".to_vec();
    pdf.resize(200_000, 7);
    std::fs::write(work.join("report.pdf"), &pdf).unwrap();
    pdf.resize(10 * 1024 * 1024 + 1, 7);
    std::fs::write(work.join("large.pdf"), &pdf).unwrap();

    let mut daemon = Daemon::start(dir.path()).await;
    let (mut older, qr, _phone_id, credential) = daemon.paired_phone().await;
    let mut newer = Phone::open(daemon.port(), &qr).await;
    let first = json!({"client_kind": "phone", "token": credential, "pdf": true});
    send_phone(&mut newer, first).await;
    let pane = |mut message: Value| {
        message["device_id"] = json!(node);
        message["pane_id"] = json!("w1:p7");
        message
    };
    for (socket, kind) in [(&mut older, "other"), (&mut newer, "pdf")] {
        send_phone(socket, pane(json!({"type": "open"}))).await;
        let looks = loop {
            let frame = next_frame(socket).await.expect("the pane's Views");
            if frame["type"] == "looks" {
                break frame;
            }
        };
        let rows = looks["views"].as_array().unwrap();
        let of = |id: &str| rows.iter().find(|row| row["id"] == id).unwrap();
        assert_eq!(
            (&of("d1")["kind"], &of("d2")["kind"]),
            (&json!("changes"), &json!(kind))
        );
    }
    let read = |id: &str, view: &str| {
        pane(json!({"type": "look_open", "request_id": id, "view_id": view}))
    };
    send_phone(&mut older, read("r-1", "d2")).await;
    assert_eq!(look_read(&mut older, "r-1").await.0["state"], "other");
    send_phone(&mut newer, read("r-1", "d2")).await;
    let (head, bytes) = look_read(&mut newer, "r-1").await;
    assert_eq!((&head["mode"], bytes.len()), (&json!("pdf"), 200_000));
    assert!(bytes == pdf[..200_000]);
    send_phone(&mut newer, read("r-2", "d3")).await;
    assert_eq!(look_read(&mut newer, "r-2").await.0["state"], "too_large");

    send_phone(&mut newer, read("list-1", "d1")).await;
    let (list, _) = look_read(&mut newer, "list-1").await;
    let files = list["files"].as_array().unwrap();
    let at = |path: &str| files.iter().position(|file| file["path"] == path).unwrap();
    let code = |id: &str, list: &str, file: usize| {
        pane(json!({
            "type": "look_code", "request_id": id, "view_id": "d1", "list": list, "file": file,
        }))
    };
    send_phone(&mut newer, code("c-1", "list-1", at("total.txt"))).await;
    let (head, lines) = look_read(&mut newer, "c-1").await;
    assert_eq!(
        (&head["mode"], &head["truncated"]),
        (&json!("diff"), &json!(false))
    );
    assert_eq!(
        String::from_utf8(lines).unwrap(),
        "@@ -1,3 +1,3 @@\n one\n-two\n+TWO\n three\n"
    );
    send_phone(&mut newer, code("c-2", "list-1", at("logo.bin"))).await;
    assert_eq!(look_read(&mut newer, "c-2").await.0["state"], "binary");
    send_phone(&mut newer, code("c-6", "list-1", at("huge.txt"))).await;
    let (head, lines) = look_read(&mut newer, "c-6").await;
    assert_eq!(head["truncated"], true, "{head}");
    // The first part of it, in whole lines.
    let lines = String::from_utf8(lines).unwrap();
    assert!(lines.len() > 200 * 1024 && lines.len() <= 256 * 1024);
    let mut rows = lines.lines();
    assert!(rows.next().unwrap().starts_with("@@ "));
    assert!(rows.all(|row| row == "+a line of ten") && lines.ends_with('\n'));
    // A list the phone was not sent last, and a file taken back since.
    send_phone(&mut newer, code("c-3", "list-0", 0)).await;
    assert_eq!(
        look_read(&mut newer, "c-3").await.0["state"],
        "list_changed"
    );
    std::fs::write(work.join("total.txt"), "one\ntwo\nthree\n").unwrap();
    send_phone(&mut newer, code("c-4", "list-1", at("total.txt"))).await;
    assert_eq!(
        look_read(&mut newer, "c-4").await.0["state"],
        "list_changed"
    );
    // The older phone, on its own connection, was sent no list to name.
    send_phone(&mut older, code("c-5", "list-1", 0)).await;
    assert_eq!(
        look_read(&mut older, "c-5").await.0["state"],
        "list_changed"
    );
    daemon.stop();
}

async fn look_result(socket: &mut Phone, request_id: &str) -> Value {
    loop {
        let frame = next_frame(socket).await.expect("a look result");
        assert!(
            !matches!(
                frame["type"].as_str(),
                Some("look_head" | "look_chunk" | "look_end" | "look_changes")
            ),
            "content reached the phone: {frame}"
        );
        if frame["type"] == "look_result" && frame["request_id"] == request_id {
            return frame;
        }
    }
}

/// PRD mobile-companion-ui B27, D-16: a phone names a View by its id and
/// nothing else. A request that carries a path, a root or a checkout is
/// refused, and a View a pane has not open is closed; neither sends
/// content. The reasons
/// `scope.refused` records for each are decided in `phone.rs` (`look_scope`,
/// `look_target`), where a unit test holds them: this process has no log
/// file of its own to read them from.
#[tokio::test]
async fn a_phone_asking_for_a_path_is_refused_and_no_content_is_sent() {
    let dir = tempfile::tempdir().unwrap();
    let mut daemon = Daemon::start(dir.path()).await;
    let (mut socket, qr, _phone_id, _credential) = daemon.paired_phone().await;
    let _ = &qr;
    let node = hide_platform::host::machine_id().unwrap();
    let ask = |request_id: &str, extra: Value| {
        let mut message = json!({
            "type": "look_open", "request_id": request_id,
            "device_id": node, "pane_id": "w9:p9", "view_id": "view-1",
        });
        message
            .as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        message
    };
    for (request_id, extra) in [
        ("path-1", json!({"path": "/etc/passwd"})),
        ("root-1", json!({"root": "/"})),
        ("checkout-1", json!({"checkout": "/mnt/other/repo"})),
        ("file-1", json!({"file": "../../secret"})),
    ] {
        send_phone(&mut socket, ask(request_id, extra)).await;
        let answer = look_result(&mut socket, request_id).await;
        assert_eq!(answer["state"], "refused", "{answer}");
    }
    // A pane the engine ran no View from has none open: a View it names is
    // closed (a phone names only panes and Views it was shown).
    send_phone(&mut socket, ask("agent-1", json!({}))).await;
    assert_eq!(look_result(&mut socket, "agent-1").await["state"], "closed");
    // Opening that pane's detail is refused as gone, and the phone is told
    // the Views the pane has open, so its list and a read agree.
    send_phone(
        &mut socket,
        json!({"type": "open", "device_id": node, "pane_id": "w9:p9"}),
    )
    .await;
    let (mut rows, mut looks) = (None, None);
    while rows.is_none() || looks.is_none() {
        let frame = next_frame(&mut socket).await.expect("an answer to open");
        match frame["type"].as_str() {
            Some("rows") => rows = Some(frame),
            Some("looks") => looks = Some(frame),
            _ => {}
        }
    }
    assert_eq!(rows.unwrap()["state"], "gone");
    assert_eq!(
        looks.unwrap(),
        json!({"type": "looks", "device_id": node, "pane_id": "w9:p9", "views": [], "omitted": 0})
    );
    // A confirmation or a seen mark for what is not open is refused too, and nothing is read.
    send_phone(
        &mut socket,
        json!({"type": "look_seen", "device_id": node, "pane_id": "w9:p9", "view_id": "view-1"}),
    )
    .await;
    send_phone(
        &mut socket,
        json!({"type": "look_ack", "request_id": "never-1"}),
    )
    .await;
    send_phone(&mut socket, json!({"type": "ping", "id": 7})).await;
    assert_eq!(
        next_pong(&mut socket).await,
        json!({"type": "pong", "id": 7})
    );
    daemon.stop();
}
