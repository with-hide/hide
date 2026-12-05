//! An outside connection talking with Hide Bot at the daemon (PRD
//! external-connections c2, c3, D-10, D-42): the built `hide` run as a bot
//! connection, a second bot's connection and a full one, against a daemon
//! started with no saved settings, whose Hide Bot is on. Hide Bot's room
//! holds one thread, seeded as an older Hide's conversation, since this
//! machine has no agent a post could go to: a post, its reply and a wait
//! are the core's tests (`runtime/desk/connections.rs`), which go through
//! the same `desk_thread_talk` the daemon calls.

use serde_json::{Value, json};

use crate::access::{Window, approved, daemon_env};

/// An older Hide's `desk.json` with one question and its reply, which Hide
/// Bot reads as thread 1 of its own room.
fn older_conversation() -> Value {
    json!({
        "schema_version": 1,
        "selection": {"agent": "claude", "model": null, "effort": null},
        "settings": {"enabled": true, "default_agent": "claude", "location": "desk", "cap": 8,
            "permission": "allow_all"},
        "conversation": {"generation": 1, "dropped": 0, "next_id": 3, "items": [
            {"kind": "user", "id": 1, "text": "오늘 열린 PR 정리해줘", "at_ms": 1000, "mentions": []},
            {"kind": "reply", "id": 2, "agent": "claude", "text": "열린 PR은 두 개예요.",
                "at_ms": 1001, "state": "done", "thought_ms": null,
                "steps": {"sessions": 0, "files": 0, "letters": 0, "starts": 0, "other": 0},
                "mentions": [], "missions": []},
        ]},
        "sessions": [],
        "choices": [],
    })
}

/// c2 (D-10, B6) and c3 (D-42, B43): Hide Bot is on with no saved settings,
/// so a connection talks with it at once; a bot connection reads its own
/// bot's threads, a full one every bot's, and another bot's connection is
/// refused the thread with `bot_talk_only` and what to do, and does not see
/// it listed.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_bot_connection_reads_its_own_bots_threads_and_is_refused_another_bots() {
    let root = tempfile::tempdir().unwrap();
    let env = daemon_env(root.path());
    let store = hide_kit::layout::desk_store(&env.state_dir);
    hide_platform::fs::private::create_dir_all(store.parent().unwrap()).unwrap();
    std::fs::write(&store, older_conversation().to_string()).unwrap();
    let running = hided::start_daemon(env).await.unwrap();
    let mut window = Window::open(&running).await;
    let made = window
        .ask(
            "desk_thread_call",
            json!({"request_id": "made", "call": {"bot_create": {"name": "아침 정리", "agent": "claude"}}}),
            "desk_thread_result",
        )
        .await;
    assert_eq!(made["payload"]["value"], json!({"bot": "b1"}), "{made}");

    let (own, _) = approved(
        root.path(),
        &mut window,
        "own",
        json!({"kind": "bot", "bot": "hide"}),
    )
    .await;
    let (other, _) = approved(
        root.path(),
        &mut window,
        "other",
        json!({"kind": "bot", "bot": "b1"}),
    )
    .await;
    let (full, _) = approved(root.path(), &mut window, "full", json!({"kind": "full"})).await;

    let numbers = |listed: &crate::access::Ran| -> Vec<Value> {
        assert!(listed.ok, "{}", listed.out);
        listed.json()["value"]["threads"]
            .as_array()
            .unwrap()
            .iter()
            .map(|thread| thread["number"].clone())
            .collect()
    };
    for (name, tool) in [("own", &own), ("full", &full)] {
        let listed = tool.run(&["thread", "list", "--json"]);
        assert_eq!(numbers(&listed), [json!(1)], "{name}: {}", listed.out);
        let read = tool.run(&["thread", "read", "1", "--json"]);
        assert!(read.ok, "{name}: {}", read.out);
        assert!(
            read.out.contains("오늘 열린 PR 정리해줘"),
            "{name}: {}",
            read.out
        );
    }
    let listed = other.run(&["thread", "list", "--json"]);
    assert!(numbers(&listed).is_empty(), "{}", listed.out);
    let read = other.run(&["thread", "read", "1", "--json"]);
    read.refused(hide_core::access::BOT_TALK_ONLY);
    assert!(!read.out.contains("오늘 열린 PR"), "{}", read.out);
    running.stop();
}
