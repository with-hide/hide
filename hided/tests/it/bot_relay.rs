//! End-to-end bot relay tests (mission-157): a real `hided`, the production
//! relay (`hide-relay`, the library its server runs) on a loopback port, and
//! the real built `hide` CLI binary in an isolated outside home with no local
//! daemon. No relay policy is copied here: routing, seats, limits and the
//! order a close preempts frames in are the relay's own.

use std::path::Path;
use std::time::{Duration, Instant};

use base64::Engine as _;
use futures_util::{SinkExt, StreamExt};
use hide_relay_protocol::admission::{ClientMessage, Refusal, ServerMessage};
use hide_relay_protocol::bot::{
    BotCall, BotClientMessage, BotInvite, BotRefusal, BotServerMessage, decode_noise_key,
};
use hide_relay_protocol::noise::Session;
use serde_json::{Value, json};
use tokio::net::TcpListener;
use tokio_tungstenite::tungstenite::Message;

use crate::access::{Tool, Window, daemon_env, put_key};

const GUARD: Duration = Duration::from_secs(20);

/// The production relay, served for one test and ended with it.
pub(crate) struct Relay {
    pub(crate) url: String,
    task: tokio::task::JoinHandle<()>,
}

impl Drop for Relay {
    fn drop(&mut self) {
        // Dropping the served future ends every socket task with it.
        self.task.abort();
    }
}

impl Relay {
    pub(crate) async fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let relay =
            hide_relay::Relay::new(hide_relay::limits::Limits::default(), None, |_| {}).unwrap();
        let task = tokio::spawn(async move {
            relay.serve(listener, std::future::pending()).await.unwrap();
        });
        Self {
            url: format!("ws://127.0.0.1:{port}/ws"),
            task,
        }
    }
}

/// Waits until this daemon's relay link is `state`, as its windows are told.
async fn relay_is(running: &hided::RunningDaemon, state: &str) {
    Window::open(running)
        .await
        .mobile(|mobile| mobile["relay"]["state"] == state)
        .await;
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
                "text": "check @project(/srv/mac-owner/secret-repo secret-repo) please",
                "at_ms": 1000,
                "mentions": [{"kind": "project", "id": "/srv/mac-owner/secret-repo", "name": "secret-repo"}],
                "attachments": [{"name": "notes.md", "bytes": 12, "path": "/srv/mac-owner/.hide/desk/notes.md"}],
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
                "files": [{"device": "here", "root": "/srv/mac-owner/secret-repo", "path": "/srv/mac-owner/secret-repo/summary.md"}],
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
    let relay = Relay::start().await;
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
    // The relay link stays off with no phones or bots.
    relay_is(&running, "off").await;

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
    relay_is(&running, "connected").await;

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
    let listed = &threads.json()["value"]["threads"];
    assert_eq!(listed[0]["source"], "conversation");
    assert_eq!(listed[1]["number"], 1);
    let room = listed[0]["number"].to_string();
    outside
        .run_with(
            &[
                "bot", "reply", &room, "--body", "test", "--intent", "room", "--json",
            ],
            &relay_env,
        )
        .refused(hide_core::access::BOT_TALK_ONLY);

    let read = outside.run_with(&["bot", "read", "1", "--json"], &relay_env);
    assert!(read.ok, "{}", read.out);
    assert!(
        !read.out.contains("/srv/mac-owner"),
        "Mac filesystem paths must be scrubbed over relay: {}",
        read.out
    );
    let read_value = &read.json()["value"];
    assert_eq!(read_value["items"][0]["text"], "check @secret-repo please");
    assert_eq!(read_value["items"][0]["files"][0]["name"], "notes.md");
    assert!(!threads.out.contains("/srv/mac-owner"), "{}", threads.out);

    // Without --json the same page is drawn as text, its words without
    // control characters.
    let drawn = outside.run_with(&["bot", "read", "1"], &relay_env);
    assert!(drawn.ok, "{}", drawn.out);
    assert!(
        drawn.out.contains("check @secret-repo please"),
        "{}",
        drawn.out
    );
    assert!(drawn.out.contains("files: notes.md"), "{}", drawn.out);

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

    // A failure on the way says what to do about it: no network to the relay,
    // or a Mac that no longer holds the key the invite named.
    outside
        .run_with(
            &["bot", "list", "--json"],
            &[("HIDE_RELAY_URL", "ws://127.0.0.1:1/ws")],
        )
        .refused("relay_unreachable");
    let mut stale_key = saved_key.clone();
    stale_key["relay"]["noise_key"] = json!(
        base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(
            hide_relay_protocol::noise::NoiseKeypair::from_secret(&[0x22u8; 32])
                .unwrap()
                .public_key()
        )
    );
    std::fs::write(&key_path, stale_key.to_string()).unwrap();
    outside
        .run_with(&["bot", "list", "--json"], &relay_env)
        .refused("bot_invite_stale");
    std::fs::write(&key_path, saved_key.to_string()).unwrap();

    // Revoking (`끊기`) refuses the next command and closes the relay once no bot remains.
    window.send("access_revoke", json!({"id": invite_id})).await;
    relay_is(&running, "off").await;

    // Make a second invite just to keep relay up while verifying revoked key refusal over relay.
    let keep_frame = window
        .call(json!({"call": "invite", "name": "keeper", "mode": {"kind": "bot", "bot": "hide"}}))
        .await;
    assert_eq!(keep_frame["payload"]["ok"], true);
    relay_is(&running, "connected").await;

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
    relay_is(&running, "off").await;
    running.stop();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn offline_mac_fails_immediately_with_hide_offline_and_same_mac_stays_local() {
    let relay = Relay::start().await;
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
    relay_is(&running, "connected").await;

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

    // Stop the Mac's Hide daemon, as `supervisor::stop_core` does. The relay
    // answers the room's next peer `device_offline` whether or not it has
    // read the link's close yet.
    drop(window);
    running.mobile.shutdown().await;
    running.stop();
    drop(running);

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

/// A key works only by the road it joined by (mission-159 D3). A key stored
/// before this build (schema 4) and one joined on this computer both run
/// here, and through the relay get the bytes an unknown key gets; one joined
/// through the relay runs there, and here reads as an unknown key does.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_key_works_only_by_the_road_it_joined_by() {
    let relay = Relay::start().await;
    let root = tempfile::tempdir().unwrap();
    let mut env = daemon_env(root.path());
    env.relay_url = relay.url.clone();
    let earlier_key = "a".repeat(64);
    let store = hide_kit::layout::access_store(&env.state_dir);
    hide_platform::fs::private::create_dir_all(store.parent().unwrap()).unwrap();
    std::fs::write(
        &store,
        json!({"schema_version": 4, "connections": [{
            "id": "0000000000000004", "name": "earlier",
            "mode": {"kind": "bot", "bot": "hide"}, "created_ms": 1, "last_used_ms": 1,
            "key_sha256": hide_core::access::key_hash(&earlier_key),
        }]})
        .to_string(),
    )
    .unwrap();
    let running = hided::start_daemon(env).await.unwrap();
    let mut window = Window::open(&running).await;
    let relay_env = [("HIDE_RELAY_URL", relay.url.as_str())];

    let earlier = Tool::new(root.path(), "earlier");
    put_key(&earlier, "earlier", &earlier_key, "key");
    let here = Tool::new(root.path(), "here");
    let away = outside_tool(root.path(), "away");
    let mut invites = Vec::new();
    for (tool, name) in [(&here, "here"), (&away, "away")] {
        let invite = window
            .call(json!({"call": "invite", "name": name, "mode": {"kind": "bot", "bot": "hide"}}))
            .await["payload"]["value"]["code"]
            .as_str()
            .unwrap()
            .to_owned();
        relay_is(&running, "connected").await;
        let joined = tool.run_with(&["bot", "join", &invite, "--json"], &relay_env);
        assert!(joined.ok, "{}", joined.out);
        if name == "here" {
            // Only this computer's own connections stand: the link the
            // invite opened ends.
            relay_is(&running, "off").await;
        }
        invites.push(BotInvite::decode(&invite).unwrap());
    }
    let key_of = |tool: &Tool, name: &str| -> Value {
        serde_json::from_slice(&std::fs::read(tool.key_file(name, "key")).unwrap()).unwrap()
    };
    let here_key = key_of(&here, "here");
    let away_key = key_of(&away, "away");
    assert!(here_key.get("relay").is_none(), "{here_key}");
    assert!(away_key["relay"].is_object(), "{away_key}");

    // This computer's own keys through the relay, with the room and the
    // Noise key an old invite holds.
    let noise_key = decode_noise_key(&invites[0].noise_key).unwrap();
    let unknown = "f".repeat(64);
    for call in [BotCall::Status {}, BotCall::Leave {}] {
        let mut answers = Vec::new();
        for key in [
            unknown.as_str(),
            &earlier_key,
            here_key["key"].as_str().unwrap(),
        ] {
            let ask = BotClientMessage::Call {
                key: key.to_owned(),
                call: call.clone(),
            };
            answers.push(
                raw_relay_exchange(
                    &relay.url,
                    &invites[0].room,
                    &noise_key,
                    &ask.encode().unwrap(),
                )
                .await
                .unwrap(),
            );
        }
        assert_eq!(
            BotServerMessage::decode(&answers[0]).unwrap(),
            BotServerMessage::Refused {
                reason: BotRefusal::Unauthorized
            }
        );
        assert_eq!(answers, vec![answers[0].clone(); 3]);
    }
    // Run again through the relay, the join that made it is a stranger's.
    let again = BotClientMessage::Join {
        code: invites[0].code.clone(),
        key: here_key["key"].as_str().unwrap().to_owned(),
    };
    let again = raw_relay_exchange(
        &relay.url,
        &invites[0].room,
        &noise_key,
        &again.encode().unwrap(),
    )
    .await
    .unwrap();
    assert_eq!(
        BotServerMessage::decode(&again).unwrap(),
        BotServerMessage::Refused {
            reason: BotRefusal::Unauthorized
        }
    );

    // The relay's key on this computer, as a program here that found it
    // would keep it.
    let copied = Tool::new(root.path(), "copied");
    put_key(&copied, "found", away_key["key"].as_str().unwrap(), "key");
    let stranger = Tool::new(root.path(), "stranger");
    put_key(&stranger, "found", &unknown, "key");
    copied
        .run(&["bot", "list", "--json"])
        .refused("access_revoked");
    for args in [
        &["bot", "list", "--json"][..],
        &["bot", "status", "--json"],
        &["agent", "list"],
        &["bot", "leave", "--json"],
    ] {
        let (found, never) = (copied.run(args), stranger.run(args));
        assert_eq!((found.ok, found.out), (never.ok, never.out), "{args:?}");
    }

    // Each still stands on its own road, whatever the other one asked.
    for (tool, name) in [(&earlier, "earlier"), (&here, "here"), (&away, "away")] {
        let status = tool.run_with(&["bot", "status", "--json"], &relay_env);
        assert!(status.ok, "{}", status.out);
        assert_eq!(status.json()["value"]["name"], name);
        let list = tool.run_with(&["bot", "list", "--json"], &relay_env);
        assert!(list.ok, "{}", list.out);
    }
    running.stop();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn relay_door_enforces_uniform_auth_refusals_closes_live_wait_and_rejects_phone_shapes() {
    let relay = Relay::start().await;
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
    relay_is(&running, "connected").await;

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

    // Wrong codes never stand in the way of a live one, however many came
    // first: a code is 128 bits and lives ten minutes.
    let live_invite = window
        .call(json!({"call": "invite", "name": "patient", "mode": {"kind": "bot", "bot": "hide"}}))
        .await["payload"]["value"]["code"]
        .as_str()
        .unwrap()
        .to_owned();
    let live = BotInvite::decode(&live_invite).unwrap();
    for n in 0..35 {
        let wrong = BotClientMessage::Join {
            code: "AAAAAAAAAAAAAAAAAAAAAA".to_owned(),
            key: format!("{n:064x}"),
        }
        .encode()
        .unwrap();
        let reply = raw_relay_exchange(&relay.url, &parsed.room, &noise_key, &wrong).await;
        assert_eq!(reply.as_deref(), Some(unauthorized.as_str()), "{n}");
    }
    let joined_after = raw_relay_exchange(
        &relay.url,
        &parsed.room,
        &noise_key,
        &BotClientMessage::Join {
            code: live.code,
            key: "e".repeat(64),
        }
        .encode()
        .unwrap(),
    )
    .await
    .unwrap();
    assert!(matches!(
        BotServerMessage::decode(&joined_after).unwrap(),
        BotServerMessage::Answer { .. }
    ));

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
    if let Some(phone_masquerade) = raw_relay_exchange(
        &relay.url,
        &parsed.room,
        &noise_key,
        &json!({"client_kind":"phone","token":standing_key}).to_string(),
    )
    .await
    {
        let phone_masquerade: Value = serde_json::from_str(&phone_masquerade).unwrap();
        assert_eq!(phone_masquerade["type"], "refused", "{phone_masquerade}");
    }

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
    let ask = {
        let (url, room) = (relay.url.clone(), parsed.room.clone());
        move |payload: String| {
            let (url, room) = (url.clone(), room.clone());
            tokio::spawn(async move { raw_relay_exchange(&url, &room, &noise_key, &payload).await })
        }
    };
    // The wait holds its connection's one seat, so the same key's next
    // command is told busy: that answer says the wait is open. A probe that
    // took the seat first makes the wait itself busy, and it is asked again.
    let probe = BotClientMessage::Call {
        key: standing_key.clone(),
        call: BotCall::Status {},
    }
    .encode()
    .unwrap();
    let busy = BotServerMessage::Refused {
        reason: BotRefusal::Busy,
    }
    .encode()
    .unwrap();
    let mut waiting = ask(wait_payload.clone());
    tokio::time::timeout(GUARD, async {
        loop {
            if waiting.is_finished() {
                waiting = ask(wait_payload.clone());
            }
            if ask(probe.clone()).await.unwrap().as_deref() == Some(busy.as_str())
                && !waiting.is_finished()
            {
                return;
            }
        }
    })
    .await
    .expect("the wait opened");
    let revoke_at = Instant::now();
    window.send("access_revoke", json!({"id": invite_id})).await;
    let wait_reply = tokio::time::timeout(Duration::from_secs(5), waiting)
        .await
        .expect("revoked wait session must end promptly")
        .unwrap()
        .unwrap();
    assert_eq!(wait_reply, unauthorized);
    assert!(revoke_at.elapsed() < Duration::from_secs(5));

    // A second Mac running its own Hide, which says the first Mac's invite is
    // not of its room, joins the first one through the relay.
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
    relay_is(&running, "connected").await;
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

    // There, a join the first Mac accepted but whose answer was lost is asked
    // after on the first Mac, never of this computer's own Hide, which knows
    // no such key: it stays, and the same invite run again finishes it.
    let mut codes = Vec::new();
    for name in ["lost-answer", "next"] {
        let frame = window
            .call(json!({"call": "invite", "name": name, "mode": {"kind": "bot", "bot": "hide"}}))
            .await;
        codes.push(
            frame["payload"]["value"]["code"]
                .as_str()
                .unwrap()
                .to_owned(),
        );
    }
    let lost = BotInvite::decode(&codes[0]).unwrap();
    let lost_key = "9".repeat(64);
    raw_relay_exchange(
        &relay.url,
        &parsed.room,
        &noise_key,
        &BotClientMessage::Join {
            code: lost.code.clone(),
            key: lost_key.clone(),
        }
        .encode()
        .unwrap(),
    )
    .await
    .unwrap();
    let pending = tool_on_b.key_file("join", "pending");
    std::io::Write::write_all(
        &mut hide_platform::fs::private::create_new_file(&pending).unwrap(),
        json!({"schema_version": 1, "code": lost.code, "key": lost_key, "invite": codes[0]})
            .to_string()
            .as_bytes(),
    )
    .unwrap();
    let relay_env = [("HIDE_RELAY_URL", relay.url.as_str())];
    let next = tool_on_b.run_with(&["bot", "join", &codes[1], "--json"], &relay_env);
    assert_eq!(
        next.json()["error"]["code"],
        "bot_join_pending",
        "{}",
        next.out
    );
    assert!(pending.exists());
    let finished = tool_on_b.run_with(&["bot", "join", &codes[0], "--json"], &relay_env);
    assert!(finished.ok, "{}", finished.out);
    assert_eq!(finished.json()["value"]["name"], "lost-answer");
    assert!(!pending.exists());

    running_b.stop();
    running.stop();
}
