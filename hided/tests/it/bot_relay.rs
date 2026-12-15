//! End-to-end bot relay tests (mission-157): a real `hided`, an in-process
//! relay speaking the production `hide-relay-protocol` wire, and the real
//! built `hide` CLI binary in an isolated outside home with no local daemon.

use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use futures_util::{SinkExt, StreamExt};
use hide_relay_protocol::admission::{ClientMessage, PendingAdmission, Refusal, ServerMessage};
use hide_relay_protocol::bot::{
    BotCall, BotClientMessage, BotInvite, BotRefusal, BotServerMessage, decode_noise_key,
};
use hide_relay_protocol::frame::Frame;
use hide_relay_protocol::noise::Session;
use serde_json::{Value, json};
use tokio::net::TcpListener;
use tokio::sync::{mpsc, watch};
use tokio_tungstenite::tungstenite::Message;

use crate::access::{Tool, Window, daemon_env};

const GUARD: Duration = Duration::from_secs(20);

/// Minimal memory-only relay implementing the exact production routing wire:
/// Ed25519 challenge-response device admission, `phone {version, room}` peer
/// routing, `device_offline` when no device is registered for a room, binary
/// frame forwarding, and `peer_left`/`close`.
struct TestRelay {
    url: String,
    rooms: Arc<Mutex<HashMap<String, DeviceSlot>>>,
    rooms_changed: watch::Sender<u64>,
    task: tokio::task::JoinHandle<()>,
}

#[derive(Clone)]
struct PeerChannel {
    tx: mpsc::Sender<Message>,
    end: watch::Sender<bool>,
}

struct DeviceSlot {
    phone_protocol: u32,
    tx: mpsc::Sender<Message>,
    peers: Arc<Mutex<HashMap<u32, PeerChannel>>>,
}

impl Drop for TestRelay {
    fn drop(&mut self) {
        self.task.abort();
    }
}

impl TestRelay {
    async fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let rooms: Arc<Mutex<HashMap<String, DeviceSlot>>> = Arc::default();
        let (rooms_changed, _) = watch::channel(0u64);
        let next_conn = Arc::new(AtomicU32::new(1));
        let rooms_task = Arc::clone(&rooms);
        let changed_task = rooms_changed.clone();
        let task = tokio::spawn(async move {
            loop {
                let Ok((stream, _)) = listener.accept().await else {
                    break;
                };
                let rooms = Arc::clone(&rooms_task);
                let changed = changed_task.clone();
                let next_conn = Arc::clone(&next_conn);
                tokio::spawn(async move {
                    let Ok(ws) = tokio_tungstenite::accept_async(stream).await else {
                        return;
                    };
                    serve_relay_socket(ws, rooms, changed, next_conn).await;
                });
            }
        });
        Self {
            url: format!("ws://127.0.0.1:{port}/ws"),
            rooms,
            rooms_changed,
            task,
        }
    }

    fn has_room(&self, room: &str) -> bool {
        self.rooms.lock().unwrap().contains_key(room)
    }

    fn room_count(&self) -> usize {
        self.rooms.lock().unwrap().len()
    }

    async fn wait_room(&self, room: &str, registered: bool) {
        let mut rx = self.rooms_changed.subscribe();
        tokio::time::timeout(GUARD, async {
            loop {
                if self.has_room(room) == registered {
                    return;
                }
                let _ = rx.changed().await;
            }
        })
        .await
        .unwrap_or_else(|_| panic!("timed out waiting for room registered={registered}"));
    }
}

async fn serve_relay_socket(
    mut ws: tokio_tungstenite::WebSocketStream<tokio::net::TcpStream>,
    rooms: Arc<Mutex<HashMap<String, DeviceSlot>>>,
    changed: watch::Sender<u64>,
    next_conn: Arc<AtomicU32>,
) {
    let Some(Ok(Message::Text(first))) = ws.next().await else {
        return;
    };
    match ClientMessage::decode(&first) {
        Ok(ClientMessage::Device { hello }) => {
            let Ok(pending) = PendingAdmission::new(hello, 1_000) else {
                return;
            };
            let challenge = pending.challenge().clone();
            let _ = ws
                .send(Message::Text(
                    ServerMessage::Challenge { challenge }
                        .encode()
                        .unwrap()
                        .into(),
                ))
                .await;
            let Some(Ok(Message::Text(proof_text))) = ws.next().await else {
                return;
            };
            let Ok(ClientMessage::Proof { signature }) = ClientMessage::decode(&proof_text) else {
                return;
            };
            let Ok(admitted) = pending.verify(&signature, 1_100) else {
                let _ = ws
                    .send(Message::Text(
                        ServerMessage::Refused {
                            reason: Refusal::InvalidProof,
                        }
                        .encode()
                        .unwrap()
                        .into(),
                    ))
                    .await;
                return;
            };
            let _ = ws
                .send(Message::Text(
                    ServerMessage::Registered {
                        push: false,
                        fcm: false,
                    }
                    .encode()
                    .unwrap()
                    .into(),
                ))
                .await;
            let room = admitted.room.clone();
            let (tx, mut rx) = mpsc::channel::<Message>(64);
            let peers: Arc<Mutex<HashMap<u32, PeerChannel>>> = Arc::default();
            {
                let mut map = rooms.lock().unwrap();
                map.insert(
                    room.clone(),
                    DeviceSlot {
                        phone_protocol: admitted.phone_protocol,
                        tx,
                        peers: Arc::clone(&peers),
                    },
                );
            }
            changed.send_modify(|n| *n += 1);
            loop {
                if *end_rx.borrow_and_update() {
                    let _ = ws.close(None).await;
                    break;
                }
                tokio::select! {
                    biased;
                    _ = end_rx.wait_for(|ended| *ended) => {
                        let _ = ws.close(None).await;
                        break;
                    }
                    incoming = ws.next() => match incoming {
                        Some(Ok(Message::Binary(bytes))) => {
                            if let Ok(frame) = Frame::decode(&bytes)
                                && let Some(peer) = peers.lock().unwrap().get(&frame.connection).cloned()
                            {
                                let _ = peer.tx.try_send(Message::Binary(bytes));
                            }
                        }
                        Some(Ok(Message::Text(text))) => {
                            if let Ok(ClientMessage::Close { connection }) = ClientMessage::decode(&text)
                                && let Some(peer) = peers.lock().unwrap().remove(&connection)
                            {
                                // Mirror production hide-relay: Close preempts unread outbound frames.
                                let _ = peer.end.send(true);
                            }
                        }
                        Some(Ok(Message::Ping(payload))) => {
                            let _ = ws.send(Message::Pong(payload)).await;
                        }
                        Some(Ok(Message::Pong(_))) => {}
                        _ => break,
                    },
                    outbound = rx.recv() => match outbound {
                        Some(message) => {
                            if ws.send(message).await.is_err() {
                                break;
                            }
                        }
                        None => break,
                    },
                }
            }
            {
                let mut map = rooms.lock().unwrap();
                if map
                    .get(&room)
                    .is_some_and(|slot| Arc::ptr_eq(&slot.peers, &peers))
                {
                    map.remove(&room);
                }
            }
            for (_, peer) in peers.lock().unwrap().drain() {
                let _ = peer.tx.try_send(Message::Text(
                    ServerMessage::PeerLeft { connection: 0 }
                        .encode()
                        .unwrap_or_default()
                        .into(),
                ));
                let _ = peer.tx.try_send(Message::Close(None));
            }
            changed.send_modify(|n| *n += 1);
        }
        Ok(ClientMessage::Phone { version: 1, room }) => {
            let slot = {
                let map = rooms.lock().unwrap();
                map.get(&room)
                    .map(|s| (s.phone_protocol, s.tx.clone(), Arc::clone(&s.peers)))
            };
            let Some((phone_protocol, device_tx, peers)) = slot else {
                let _ = ws
                    .send(Message::Text(
                        ServerMessage::Refused {
                            reason: Refusal::DeviceOffline,
                        }
                        .encode()
                        .unwrap()
                        .into(),
                    ))
                    .await;
                let _ = ws.close(None).await;
                return;
            };
            let connection = next_conn.fetch_add(1, Ordering::Relaxed);
            let (peer_tx, mut peer_rx) = mpsc::channel::<Message>(64);
            let (end_tx, mut end_rx) = watch::channel(false);
            peers.lock().unwrap().insert(
                connection,
                PeerChannel {
                    tx: peer_tx,
                    end: end_tx,
                },
            );
            if device_tx
                .send(Message::Text(
                    ServerMessage::PeerJoined { connection }
                        .encode()
                        .unwrap()
                        .into(),
                ))
                .await
                .is_err()
            {
                peers.lock().unwrap().remove(&connection);
                return;
            }
            if ws
                .send(Message::Text(
                    ServerMessage::Joined {
                        connection,
                        phone_protocol,
                    }
                    .encode()
                    .unwrap()
                    .into(),
                ))
                .await
                .is_err()
            {
                peers.lock().unwrap().remove(&connection);
                let _ = device_tx.try_send(Message::Text(
                    ServerMessage::PeerLeft { connection }
                        .encode()
                        .unwrap()
                        .into(),
                ));
                return;
            }
            loop {
                if *end_rx.borrow_and_update() {
                    let _ = ws.close(None).await;
                    break;
                }
                tokio::select! {
                    biased;
                    _ = end_rx.wait_for(|ended| *ended) => {
                        let _ = ws.close(None).await;
                        break;
                    }
                    incoming = ws.next() => match incoming {
                        Some(Ok(Message::Binary(bytes))) => {
                            if device_tx.send(Message::Binary(bytes)).await.is_err() {
                                break;
                            }
                        }
                        Some(Ok(Message::Ping(payload))) => {
                            let _ = ws.send(Message::Pong(payload)).await;
                        }
                        Some(Ok(Message::Pong(_))) => {}
                        _ => break,
                    },
                    outbound = peer_rx.recv() => match outbound {
                        Some(Message::Close(_)) => {
                            let _ = ws.close(None).await;
                            break;
                        }
                        Some(message) => {
                            if ws.send(message).await.is_err() {
                                break;
                            }
                        }
                        None => break,
                    },
                }
            }
            peers.lock().unwrap().remove(&connection);
            let _ = device_tx.try_send(Message::Text(
                ServerMessage::PeerLeft { connection }
                    .encode()
                    .unwrap()
                    .into(),
            ));
        }
        _ => {
            let _ = ws
                .send(Message::Text(
                    ServerMessage::Refused {
                        reason: Refusal::InvalidMessage,
                    }
                    .encode()
                    .unwrap()
                    .into(),
                ))
                .await;
        }
    }
}

fn seeded_desk_with_paths() -> Value {
    json!({
        "schema_version": 1,
        "selection": {"agent": "claude", "model": null, "effort": null},
        "settings": {"enabled": true, "default_agent": "claude", "location": "desk", "cap": 8,
            "permission": "allow_all"},
        "conversation": {"generation": 1, "dropped": 0, "next_id": 3, "items": [
            {
                "kind": "user",
                "id": 1,
                "text": "check @project(/Users/mac-owner/secret-repo secret-repo) please",
                "at_ms": 1000,
                "mentions": [{"kind": "project", "id": "/Users/mac-owner/secret-repo", "name": "secret-repo"}],
                "attachments": [{"name": "notes.md", "bytes": 12, "path": "/Users/mac-owner/.hide/desk/notes.md"}],
            },
            {
                "kind": "reply",
                "id": 2,
                "agent": "claude",
                "text": "All two pull requests are green.",
                "at_ms": 1001,
                "state": "done",
                "thought_ms": null,
                "steps": {"sessions": 0, "files": 0, "letters": 0, "starts": 0, "other": 0},
                "mentions": [],
                "missions": [],
                "files": [{"device": "here", "root": "/Users/mac-owner/secret-repo", "path": "/Users/mac-owner/secret-repo/summary.md"}],
            },
        ]},
        "sessions": [],
        "choices": [],
    })
}

fn outside_tool(root: &Path, name: &str) -> Tool {
    let home = root.join(name);
    let empty_state = root.join(format!("{name}-no-daemon-state"));
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(&empty_state).unwrap();
    #[cfg(unix)]
    return Tool::asking(&home, &empty_state);
    #[cfg(not(unix))]
    {
        // On Windows, `Tool::new` shares `root/state`; point outside homes into
        // their own subfolder so no local daemon socket exists there.
        let sub = root.join(format!("{name}-box"));
        std::fs::create_dir_all(&sub).unwrap();
        Tool::new(&sub, name)
    }
}

/// Raw Noise NK initiator helper against `relay_url`, sending one arbitrary
/// encrypted plaintext payload and returning the decrypted response (if any).
async fn raw_relay_exchange(
    relay_url: &str,
    room: &str,
    noise_key: &[u8; 32],
    plaintext: &str,
) -> Option<String> {
    let (mut ws, _) = tokio_tungstenite::connect_async(relay_url).await.unwrap();
    ws.send(Message::Text(
        ClientMessage::Phone {
            version: 1,
            room: room.to_owned(),
        }
        .encode()
        .unwrap()
        .into(),
    ))
    .await
    .unwrap();
    let Some(Ok(Message::Text(joined))) = ws.next().await else {
        panic!("expected joined");
    };
    let ServerMessage::Joined { connection, .. } = ServerMessage::decode(&joined).unwrap() else {
        panic!("expected joined, got {joined}");
    };
    let mut session = Session::initiator(noise_key, connection).unwrap();
    ws.send(Message::Binary(session.write_handshake().unwrap().into()))
        .await
        .unwrap();
    let Some(Ok(Message::Binary(resp))) = ws.next().await else {
        panic!("expected handshake response");
    };
    session.read_handshake(&resp).unwrap();
    for frame in session.send_message(plaintext.as_bytes()).unwrap() {
        ws.send(Message::Binary(frame.into())).await.unwrap();
    }
    let clock = Instant::now();
    tokio::time::timeout(GUARD, async {
        loop {
            match ws.next().await {
                Some(Ok(Message::Binary(bytes))) => {
                    if let Some(plain) = session
                        .recv_message(&bytes, clock.elapsed().as_millis() as u64)
                        .unwrap()
                    {
                        return Some(String::from_utf8(plain).unwrap());
                    }
                }
                Some(Ok(Message::Ping(p))) => {
                    let _ = ws.send(Message::Pong(p)).await;
                }
                Some(Ok(Message::Pong(_))) => {}
                _ => return None,
            }
        }
    })
    .await
    .unwrap()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn outside_hide_cli_joins_talks_and_stays_inside_its_one_bot_through_the_relay() {
    let relay = TestRelay::start().await;
    let root = tempfile::tempdir().unwrap();
    let mut env = daemon_env(root.path());
    env.relay_url = relay.url.clone();
    let store = hide_kit::layout::desk_store(&env.state_dir);
    hide_platform::fs::private::create_dir_all(store.parent().unwrap()).unwrap();
    std::fs::write(&store, seeded_desk_with_paths().to_string()).unwrap();

    let running = hided::start_daemon(env).await.unwrap();
    let mut window = Window::open(&running).await;

    // Create a second bot (`b1`) to verify single-bot isolation.
    let made_bot = window
        .ask(
            "desk_thread_call",
            json!({"request_id": "b1", "call": {"bot_create": {"name": "Morning", "agent": "claude"}}}),
            "desk_thread_result",
        )
        .await;
    assert_eq!(made_bot["payload"]["value"], json!({"bot": "b1"}));
    assert_eq!(
        relay.room_count(),
        0,
        "relay stays off with no phones or bots"
    );

    // Creating a bot invite brings the relay up and hands back an `hb1-...` code.
    let invite_frame = window
        .call(json!({"call": "invite", "name": "outside-cli", "mode": {"kind": "bot", "bot": "hide"}}))
        .await;
    assert_eq!(invite_frame["payload"]["ok"], true, "{invite_frame}");
    let invite_id = invite_frame["payload"]["value"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let invite_code = invite_frame["payload"]["value"]["code"]
        .as_str()
        .unwrap()
        .to_owned();
    let parsed_invite = BotInvite::decode(&invite_code).unwrap();
    relay.wait_room(&parsed_invite.room, true).await;

    let outside = outside_tool(root.path(), "outside");
    let relay_env = [("HIDE_RELAY_URL", relay.url.as_str())];

    // Join through the relay from a home with no local Hide daemon.
    let joined = outside.run_with(&["bot", "join", &invite_code, "--json"], &relay_env);
    assert!(joined.ok, "{}", joined.out);
    assert_eq!(joined.json()["value"]["name"], "outside-cli");
    assert_eq!(
        joined.json()["value"]["mode"],
        json!({"kind": "bot", "bot": "hide"})
    );

    // Saved key is private and stores the relay target.
    let key_path = outside.key_file("outside-cli", "key");
    assert!(hide_platform::fs::private::is_private(&key_path).unwrap());
    let saved_key: Value = serde_json::from_slice(&std::fs::read(&key_path).unwrap()).unwrap();
    assert_eq!(saved_key["relay"]["room"], parsed_invite.room);
    assert_eq!(saved_key["relay"]["noise_key"], parsed_invite.noise_key);

    // Status, list bots (scoped to `hide` only), list threads, and read with Mac paths scrubbed.
    let status = outside.run_with(&["bot", "status", "--json"], &relay_env);
    assert!(status.ok, "{}", status.out);
    assert_eq!(status.json()["value"]["state"], "connected");

    let bots = outside.run_with(&["bot", "list", "--json"], &relay_env);
    assert!(bots.ok, "{}", bots.out);
    let bots_json = bots.json();
    let bot_ids: Vec<&str> = bots_json["value"]["bots"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| b["id"].as_str().unwrap())
        .collect();
    assert_eq!(bot_ids, vec!["hide"]);

    let threads = outside.run_with(&["bot", "list", "hide", "--json"], &relay_env);
    assert!(threads.ok, "{}", threads.out);
    assert_eq!(threads.json()["value"]["threads"][0]["number"], 1);

    let read = outside.run_with(&["bot", "read", "1", "--json"], &relay_env);
    assert!(read.ok, "{}", read.out);
    assert!(
        !read.out.contains("/Users/mac-owner"),
        "Mac filesystem paths must be scrubbed over relay: {}",
        read.out
    );
    let read_value = &read.json()["value"];
    assert_eq!(read_value["items"][0]["text"], "check @secret-repo please");
    assert!(
        read_value["items"][0]["attachments"][0]
            .get("path")
            .is_none()
    );
    assert_eq!(
        read_value["items"][1]["files"][0],
        json!({"name": "summary.md", "error": "bot_files_unsupported"})
    );

    // Refusals: another bot's name, --file (D7), --from, and every non-bot command.
    outside
        .run_with(&["bot", "list", "b1", "--json"], &relay_env)
        .refused(hide_core::access::BOT_TALK_ONLY);
    outside
        .run_with(
            &[
                "bot", "send", "b1", "--body", "hi", "--intent", "b1-send", "--json",
            ],
            &relay_env,
        )
        .refused(hide_core::access::BOT_TALK_ONLY);
    outside
        .run_with(
            &[
                "bot",
                "send",
                "hide",
                "--body",
                "hi",
                "--file",
                "/tmp/a.txt",
                "--intent",
                "f1",
                "--json",
            ],
            &relay_env,
        )
        .refused("bot_files_unsupported");
    outside
        .run_with(
            &[
                "bot",
                "reply",
                "1",
                "--body",
                "hi",
                "--file",
                "/tmp/a.txt",
                "--intent",
                "f2",
                "--json",
            ],
            &relay_env,
        )
        .refused("bot_files_unsupported");
    outside
        .run_with(
            &[
                "bot", "send", "hide", "--body", "hi", "--from", "Other", "--intent", "f3",
                "--json",
            ],
            &relay_env,
        )
        .refused(hide_core::access::BOT_TALK_ONLY);

    for non_bot in [
        &["agent", "list"][..],
        &["ps", "--json"],
        &["mission", "list"],
        &["device", "list", "--json"],
        &["phone", "list", "--json"],
        &["bot", "status", "--all", "--json"],
        &["thread", "list", "--json"],
    ] {
        outside
            .run_with(non_bot, &relay_env)
            .refused(hide_core::access::BOT_TALK_ONLY);
    }

    // Revoking (`끊기`) refuses the next command and closes the relay once no bot remains.
    window.send("access_revoke", json!({"id": invite_id})).await;
    relay.wait_room(&parsed_invite.room, false).await;

    // Make a second invite just to keep relay up while verifying revoked key refusal over relay.
    let keep_frame = window
        .call(json!({"call": "invite", "name": "keeper", "mode": {"kind": "bot", "bot": "hide"}}))
        .await;
    assert_eq!(keep_frame["payload"]["ok"], true);
    relay.wait_room(&parsed_invite.room, true).await;

    outside
        .run_with(&["bot", "list", "--json"], &relay_env)
        .refused("access_revoked");
    outside
        .run_with(&["bot", "status", "--json"], &relay_env)
        .refused("access_revoked");

    // `hide bot leave` removes a revoked key cleanly.
    let left = outside.run_with(&["bot", "leave", "--json"], &relay_env);
    assert!(left.ok, "{}", left.out);
    assert!(!key_path.exists());

    // Cancelling the remaining invite shuts down the relay link cleanly.
    window
        .send(
            "access_invite_cancel",
            json!({"id": keep_frame["payload"]["value"]["id"]}),
        )
        .await;
    relay.wait_room(&parsed_invite.room, false).await;
    running.stop();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn offline_mac_fails_immediately_with_hide_offline_and_same_mac_stays_local() {
    let relay = TestRelay::start().await;
    let root = tempfile::tempdir().unwrap();
    let mut env = daemon_env(root.path());
    env.relay_url = relay.url.clone();
    let running = hided::start_daemon(env).await.unwrap();
    let mut window = Window::open(&running).await;

    // Join one key locally (same Mac) and one through the relay (outside).
    let local_invite = window
        .call(json!({"call": "invite", "name": "same-mac", "mode": {"kind": "bot", "bot": "hide"}}))
        .await["payload"]["value"]["code"]
        .as_str()
        .unwrap()
        .to_owned();
    let same_mac = Tool::new(root.path(), "same-mac");
    let local_joined = same_mac.run_with(
        &["bot", "join", &local_invite, "--json"],
        &[("HIDE_RELAY_URL", relay.url.as_str())],
    );
    assert!(local_joined.ok, "{}", local_joined.out);
    let local_saved: Value =
        serde_json::from_slice(&std::fs::read(same_mac.key_file("same-mac", "key")).unwrap())
            .unwrap();
    assert!(
        local_saved.get("relay").is_none(),
        "same-Mac join must stay on loopback: {local_saved}"
    );

    let remote_invite = window
        .call(json!({"call": "invite", "name": "far-mac", "mode": {"kind": "bot", "bot": "hide"}}))
        .await["payload"]["value"]["code"]
        .as_str()
        .unwrap()
        .to_owned();
    let parsed = BotInvite::decode(&remote_invite).unwrap();
    relay.wait_room(&parsed.room, true).await;

    let outside = outside_tool(root.path(), "far-mac");
    let relay_env = [("HIDE_RELAY_URL", relay.url.as_str())];
    let remote_joined = outside.run_with(&["bot", "join", &remote_invite, "--json"], &relay_env);
    assert!(remote_joined.ok, "{}", remote_joined.out);

    // Prepare a third invite to test joining while the Mac is off.
    let offline_invite = window
        .call(json!({"call": "invite", "name": "late", "mode": {"kind": "bot", "bot": "hide"}}))
        .await["payload"]["value"]["code"]
        .as_str()
        .unwrap()
        .to_owned();

    // Stop the Mac's Hide daemon (as `supervisor::stop_core` does) and wait for the relay to drop its room.
    drop(window);
    running.mobile.shutdown().await;
    running.stop();
    drop(running);
    relay.wait_room(&parsed.room, false).await;

    // Outside commands fail immediately with `hide_offline` (D3).
    let start = Instant::now();
    outside
        .run_with(&["bot", "list", "--json"], &relay_env)
        .refused("hide_offline");
    outside
        .run_with(&["bot", "status", "--json"], &relay_env)
        .refused("hide_offline");
    outside
        .run_with(&["bot", "leave", "--json"], &relay_env)
        .refused("hide_offline");
    assert!(
        outside.key_file("far-mac", "key").exists(),
        "offline leave must keep local key"
    );

    let late = outside_tool(root.path(), "late");
    late.run_with(&["bot", "join", &offline_invite, "--json"], &relay_env)
        .refused("hide_offline");
    assert!(
        !hide_kit::layout::access_keys(&root.path().join("late"))
            .join("join.pending")
            .exists(),
        "offline join must not leave a stale join.pending"
    );
    assert!(
        start.elapsed() < Duration::from_secs(10),
        "hide_offline must fail immediately"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn relay_door_enforces_uniform_auth_refusals_closes_live_wait_and_rejects_phone_shapes() {
    let relay = TestRelay::start().await;
    let root = tempfile::tempdir().unwrap();
    let mut env = daemon_env(root.path());
    env.relay_url = relay.url.clone();
    let store = hide_kit::layout::desk_store(&env.state_dir);
    hide_platform::fs::private::create_dir_all(store.parent().unwrap()).unwrap();
    std::fs::write(&store, seeded_desk_with_paths().to_string()).unwrap();

    // Seed a legacy converted ("operator") key in schema 3 so it migrates on boot.
    let converted_key = "d".repeat(64);
    let access_store = hide_kit::layout::access_store(&env.state_dir);
    hide_platform::fs::private::create_dir_all(access_store.parent().unwrap()).unwrap();
    std::fs::write(
        &access_store,
        json!({
            "schema_version": 3,
            "connections": [{
                "id": "0000000000000099",
                "name": "legacy-full",
                "mode": {"kind": "full"},
                "created_ms": 1,
                "last_used_ms": 1,
                "key_sha256": hide_core::access::key_hash(&converted_key),
            }]
        })
        .to_string(),
    )
    .unwrap();

    let running = hided::start_daemon(env).await.unwrap();
    let mut window = Window::open(&running).await;

    let invite_frame = window
        .call(json!({"call": "invite", "name": "waiter", "mode": {"kind": "bot", "bot": "hide"}}))
        .await;
    let invite_id = invite_frame["payload"]["value"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let invite_code = invite_frame["payload"]["value"]["code"]
        .as_str()
        .unwrap()
        .to_owned();
    let parsed = BotInvite::decode(&invite_code).unwrap();
    let noise_key = decode_noise_key(&parsed.noise_key).unwrap();
    relay.wait_room(&parsed.room, true).await;

    // Join over raw Noise NK so we hold the standing key directly.
    let standing_key = "a".repeat(64);
    let join_ok = raw_relay_exchange(
        &relay.url,
        &parsed.room,
        &noise_key,
        &BotClientMessage::Join {
            code: parsed.code.clone(),
            key: standing_key.clone(),
        }
        .encode()
        .unwrap(),
    )
    .await
    .unwrap();
    assert!(matches!(
        BotServerMessage::decode(&join_ok).unwrap(),
        BotServerMessage::Answer { .. }
    ));

    // Wrong code, spent code, unknown key, and legacy converted key all return
    // the exact same wire `Refused { reason: Unauthorized }`.
    let unauthorized = BotServerMessage::Refused {
        reason: BotRefusal::Unauthorized,
    }
    .encode()
    .unwrap();
    let spent_join = BotClientMessage::Join {
        code: parsed.code.clone(),
        key: "b".repeat(64),
    }
    .encode()
    .unwrap();
    let wrong_join = BotClientMessage::Join {
        code: "AAAAAAAAAAAAAAAAAAAAAA".to_owned(),
        key: "c".repeat(64),
    }
    .encode()
    .unwrap();
    let unknown_call = BotClientMessage::Call {
        key: "f".repeat(64),
        call: BotCall::Status {},
    }
    .encode()
    .unwrap();
    let converted_call = BotClientMessage::Call {
        key: converted_key,
        call: BotCall::Status {},
    }
    .encode()
    .unwrap();
    for (label, payload) in [
        ("spent_code", spent_join),
        ("wrong_code", wrong_join),
        ("unknown_key", unknown_call),
        ("converted_key", converted_call),
    ] {
        let reply = raw_relay_exchange(&relay.url, &parsed.room, &noise_key, &payload)
            .await
            .unwrap_or_else(|| panic!("{label}: expected refusal"));
        assert_eq!(reply, unauthorized, "{label}: {reply}");
    }

    // Phone call shapes inside a bot session are rejected with `invalid_request`,
    // and a bot key presented as `client_kind: "phone"` is refused by phone auth.
    for phone_shape in [
        json!({"client_kind":"bot","v":1,"key":standing_key,"call":{"type":"open","pane_id":"p1"}}).to_string(),
        json!({"client_kind":"bot","v":1,"key":standing_key,"call":{"type":"input","pane_id":"p1","text":"ls"}}).to_string(),
        json!({"client_kind":"bot","v":1,"key":standing_key,"call":{"type":"look_open","view_id":"v1"}}).to_string(),
    ] {
        let reply = raw_relay_exchange(&relay.url, &parsed.room, &noise_key, &phone_shape)
            .await
            .unwrap();
        assert_eq!(
            BotServerMessage::decode(&reply).unwrap(),
            BotServerMessage::Refused {
                reason: BotRefusal::InvalidRequest
            },
            "{phone_shape}"
        );
    }
    let phone_masquerade = raw_relay_exchange(
        &relay.url,
        &parsed.room,
        &noise_key,
        &json!({"client_kind":"phone","token":standing_key}).to_string(),
    )
    .await
    .unwrap();
    let phone_masquerade: Value = serde_json::from_str(&phone_masquerade).unwrap();
    assert_eq!(phone_masquerade["type"], "refused", "{phone_masquerade}");

    // The Tailscale direct door (`/phone`) stays closed when only a bot
    // connection stands, and even when opened for phone pairing it refuses
    // `client_kind: "bot"` sessions (`Road::Direct`).
    let direct_url = format!("ws://127.0.0.1:{}/phone", running.port);
    {
        let (mut ws, _) = tokio_tungstenite::connect_async(&direct_url).await.unwrap();
        let Some(Ok(Message::Text(text))) = ws.next().await else {
            panic!("expected direct refusal");
        };
        assert_eq!(
            ServerMessage::decode(&text).unwrap(),
            ServerMessage::Refused {
                reason: Refusal::DeviceOffline
            }
        );
    }
    window.send("mobile_show_code", json!({})).await;
    // Wait until the direct door opens for phone pairing, then prove it rejects `client_kind: "bot"`.
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let (mut ws, _) = tokio_tungstenite::connect_async(&direct_url).await.unwrap();
        let join = ClientMessage::Phone {
            version: 1,
            room: parsed.room.clone(),
        }
        .encode()
        .unwrap();
        let _ = ws.send(Message::Text(join.into())).await;
        if let Some(Ok(Message::Text(text))) = ws.next().await
            && let Ok(ServerMessage::Joined { connection, .. }) = ServerMessage::decode(&text)
        {
            let mut session = Session::initiator(&noise_key, connection).unwrap();
            ws.send(Message::Binary(session.write_handshake().unwrap().into()))
                .await
                .unwrap();
            let Some(Ok(Message::Binary(resp))) = ws.next().await else {
                panic!("direct handshake response");
            };
            session.read_handshake(&resp).unwrap();
            let bot_status = BotClientMessage::Call {
                key: standing_key.clone(),
                call: BotCall::Status {},
            }
            .encode()
            .unwrap();
            for frame in session.send_message(bot_status.as_bytes()).unwrap() {
                ws.send(Message::Binary(frame.into())).await.unwrap();
            }
            let reply = tokio::time::timeout(Duration::from_secs(5), async {
                loop {
                    match ws.next().await {
                        Some(Ok(Message::Binary(bytes))) => {
                            if let Some(plain) = session.recv_message(&bytes, 0).unwrap() {
                                return Some(String::from_utf8(plain).unwrap());
                            }
                        }
                        Some(Ok(Message::Ping(p))) => {
                            let _ = ws.send(Message::Pong(p)).await;
                        }
                        Some(Ok(Message::Pong(_))) => {}
                        _ => return None,
                    }
                }
            })
            .await
            .unwrap();
            assert_eq!(reply, None, "direct door must reject bot sessions");
            break;
        }
        assert!(
            Instant::now() < deadline,
            "direct door did not open for mobile_show_code"
        );
        tokio::time::sleep(Duration::from_millis(50)).await; // wait-ok: mobile_show_code reaching core
    }
    window.send("mobile_hide_code", json!({})).await;

    // Open a live `read --wait` session over the relay, then revoke the connection
    // (`끊기`) and verify the open session receives `Unauthorized` and closes at once.
    let wait_payload = BotClientMessage::Call {
        key: standing_key.clone(),
        call: BotCall::Read {
            thread: 1,
            after: Some(2),
            before: None,
            wait: true,
        },
    }
    .encode()
    .unwrap();
    let url_clone = relay.url.clone();
    let room_clone = parsed.room.clone();
    let waiting = tokio::spawn(async move {
        raw_relay_exchange(&url_clone, &room_clone, &noise_key, &wait_payload).await
    });
    // Give the wait session time to enter `read_remote`'s wait loop, then revoke.
    tokio::time::sleep(Duration::from_millis(400)).await; // wait-ok: allow remote read --wait to enter wait loop before revoke
    let revoke_at = Instant::now();
    window.send("access_revoke", json!({"id": invite_id})).await;
    let wait_reply = tokio::time::timeout(Duration::from_secs(5), waiting)
        .await
        .expect("revoked wait session must end promptly")
        .unwrap()
        .unwrap();
    assert_eq!(wait_reply, unauthorized);
    assert!(revoke_at.elapsed() < Duration::from_secs(5));

    // A second daemon on another Mac (different relay room) refuses the first
    // Mac's invite with `access_other_host`, so `hide bot join` falls back to
    // the relay and joins the first Mac cleanly.
    let second_root = tempfile::tempdir().unwrap();
    let mut env_b = daemon_env(second_root.path());
    env_b.relay_url = relay.url.clone();
    let running_b = hided::start_daemon(env_b).await.unwrap();
    let first_invite = window
        .call(
            json!({"call": "invite", "name": "from-mac-b", "mode": {"kind": "bot", "bot": "hide"}}),
        )
        .await["payload"]["value"]["code"]
        .as_str()
        .unwrap()
        .to_owned();
    relay.wait_room(&parsed.room, true).await;
    let tool_on_b = Tool::new(second_root.path(), "user-on-b");
    let joined_from_b = tool_on_b.run_with(
        &["bot", "join", &first_invite, "--json"],
        &[("HIDE_RELAY_URL", relay.url.as_str())],
    );
    assert!(joined_from_b.ok, "{}", joined_from_b.out);
    let saved_on_b: Value =
        serde_json::from_slice(&std::fs::read(tool_on_b.key_file("from-mac-b", "key")).unwrap())
            .unwrap();
    assert_eq!(saved_on_b["relay"]["room"], parsed.room);

    running_b.stop();
    running.stop();
}
