//! An outside connection talking with Hide Bot at the daemon (PRD
//! external-connections c2, c3, D-10, D-42): the built `hide` run as a bot
//! connection, a second bot's connection and a local one. A daemon started
//! with no saved settings has Hide Bot on; for the rest Hide Bot's room
//! holds one thread, seeded as an older Hide's conversation whose switch was
//! saved on, since this machine has no agent a post could go to: a post,
//! its reply and a wait's reasons from the thread are the core's tests
//! (`runtime/desk/connections.rs`), which go through the same
//! `desk_thread_talk` the daemon calls.

use serde_json::{Value, json};

use crate::access::{Window, daemon_env, joined};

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

/// c2 (D-10, B6): a bot connection reads its own bot's threads, a local one
/// every bot's, and another bot's connection is refused the thread with
/// `bot_talk_only` and what to do, and does not see it listed.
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

    let (own, _) = joined(
        root.path(),
        &mut window,
        "own",
        json!({"kind": "bot", "bot": "hide"}),
    )
    .await;
    let (other, _) = joined(
        root.path(),
        &mut window,
        "other",
        json!({"kind": "bot", "bot": "b1"}),
    )
    .await;
    let local = crate::access::Tool::new(root.path(), "local");

    let numbers = |listed: &crate::access::Ran| -> Vec<Value> {
        assert!(listed.ok, "{}", listed.out);
        listed.json()["value"]["threads"]
            .as_array()
            .unwrap()
            .iter()
            .map(|thread| thread["number"].clone())
            .collect()
    };
    for (name, tool) in [("own", &own), ("local", &local)] {
        let listed = tool.run(&["thread", "list", "--json"]);
        let room = hide_kit::layout::DESK_CONVERSATION_BASE;
        assert_eq!(
            numbers(&listed),
            [json!(room), json!(1)],
            "{name}: {}",
            listed.out
        );
        let read_room = tool.run(&["bot", "read", &room.to_string(), "--json"]);
        assert!(read_room.ok, "{name}: {}", read_room.out);
        assert_eq!(read_room.json()["value"]["row"]["source"], "conversation");
        let write = tool.run(&[
            "bot",
            "reply",
            &room.to_string(),
            "--body",
            "test",
            "--intent",
            "room",
            "--json",
        ]);
        write.refused(hide_core::access::BOT_TALK_ONLY);
        assert!(write.out.contains("conversation is read-only"));
        assert!(write.out.contains("hide bot send"));
        let read = tool.run(&["thread", "read", "1", "--json"]);
        assert!(read.ok, "{name}: {}", read.out);
        assert!(
            read.out.contains("오늘 열린 PR 정리해줘"),
            "{name}: {}",
            read.out
        );
    }
    let search = ["thread", "search", "열린 PR", "--bot", "hide", "--json"];
    own.run(&search).refused(hide_core::access::BOT_TALK_ONLY);
    other.run(&search).refused(hide_core::access::BOT_TALK_ONLY);
    let found = local.run(&search);
    assert!(found.ok, "{}", found.out);
    let value = found.json()["value"].clone();
    assert_eq!(value["hits"][0]["thread"], 1);
    assert_eq!(value["hits"][0]["item"], 2);
    assert_eq!(value["hits"][0]["at_unix_ms"], 1001);
    assert_eq!(value["hits"][0]["text"], "열린 PR은 두 개예요.");
    let empty = local.run(&[
        "thread",
        "search",
        "열린 PR",
        "--bot",
        "아침 정리",
        "--json",
    ]);
    assert!(empty.ok, "{}", empty.out);
    assert_eq!(empty.json()["value"]["hits"], json!([]));
    assert!(empty.json()["value"]["next"].is_null());
    local
        .run(&[
            "thread",
            "search",
            "열린 PR",
            "--bot",
            "hide",
            "--device",
            "elsewhere",
        ])
        .refused("thread_on_another_device");
    let listed = other.run(&["thread", "list", "--json"]);
    assert!(numbers(&listed).is_empty(), "{}", listed.out);
    let read = other.run(&["thread", "read", "1", "--json"]);
    read.refused(hide_core::access::BOT_TALK_ONLY);
    assert!(!read.out.contains("오늘 열린 PR"), "{}", read.out);
    running.stop();
}

/// cli c2 (PRD external-connections B9, B16, B31, B32, B33): `hide bot
/// list` lists the bots in its new shape, a bot connection its own alone;
/// `hide thread list|read` with their options answer what `hide bot list
/// <bot>|read` answer, as JSON and as text; a bot connection's other
/// commands, the connections list among them, are refused `bot_talk_only`
/// with the commands it may run, which a local connection runs; and `hide
/// connect` with a word after it is refused with its usage and no address.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_bot_words_answer_as_the_thread_words_and_a_bot_connection_runs_nothing_else() {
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
    let (own, _) = joined(
        root.path(),
        &mut window,
        "own",
        json!({"kind": "bot", "bot": "hide"}),
    )
    .await;
    let local = crate::access::Tool::new(root.path(), "local");

    // B33: the bots, never the connections; a bot connection sees its own.
    let ids = |tool: &crate::access::Tool| -> Vec<Value> {
        let listed = tool.run(&["bot", "list", "--json"]);
        assert!(listed.ok, "{}", listed.out);
        let value = &listed.json()["value"];
        assert!(value.get("connections").is_none(), "{value}");
        value["bots"]
            .as_array()
            .unwrap()
            .iter()
            .map(|bot| bot["id"].clone())
            .collect()
    };
    assert_eq!(ids(&own), [json!("hide")]);
    assert_eq!(ids(&local), [json!("hide"), json!("b1")]);
    let text = own.run(&["bot", "list"]);
    assert!(text.ok && text.out.starts_with("hide · "), "{}", text.out);

    // B32: the old words with their options answer as the new ones.
    for (name, tool) in [("own", &own), ("local", &local)] {
        for (old, new) in [
            (
                &["thread", "list", "--limit", "5", "--json"][..],
                &["bot", "list", "hide", "--limit", "5", "--json"][..],
            ),
            (
                &["thread", "read", "1", "--json"],
                &["bot", "read", "1", "--json"],
            ),
            (
                &["thread", "read", "#1", "--before", "2", "--json"],
                &["bot", "read", "#1", "--before", "2", "--json"],
            ),
            (&["thread", "read", "1"], &["bot", "read", "1"]),
            (&["thread", "list"], &["bot", "list", "hide"]),
        ] {
            // Hide's first check of its agents may land between the two and
            // move the thread's `blocked`; the pair is then run again, so
            // both words are read over one state.
            let mut ran = (tool.run(old), tool.run(new));
            for _ in 0..2 {
                if ran.0.out == ran.1.out {
                    break;
                }
                ran = (tool.run(old), tool.run(new));
            }
            let (old_ran, new_ran) = ran;
            assert!(
                old_ran.ok && new_ran.ok,
                "{name} {old:?}: {}\n{}",
                old_ran.out,
                new_ran.out
            );
            assert_eq!(old_ran.out, new_ran.out, "{name}: {old:?} and {new:?}");
        }
    }
    let read = own.run(&["bot", "read", "1", "--json"]).json();
    assert_eq!(read["value"]["row"]["number"], 1, "{read}");
    assert!(read["value"]["items"][0]["id"].is_u64(), "{read}");

    // B16, B33: a bot connection talks with its bot and does nothing else.
    for args in [
        &["bot", "status", "--all", "--json"][..],
        &[
            "bot", "send", "hide", "--body", "test", "--intent", "t", "--from", "Muse", "--json",
        ],
        &[
            "bot", "reply", "1", "--from", "Muse", "--body", "test", "--intent", "r", "--json",
        ],
        &["bot", "list", "b1"],
        &["agent", "list"],
        &["ps", "--json"],
        &["mission", "list"],
        &["thread", "mark-read", "1"],
        &["device", "list", "--json"],
        &[
            "letter", "send", "someone", "--intent", "look", "--body", "please",
        ],
    ] {
        let refused = own.run(args);
        refused.refused(hide_core::access::BOT_TALK_ONLY);
        if args.contains(&"--from") {
            assert!(refused.out.contains("Omit --from"), "{}", refused.out);
        }
    }
    // The operator's own shell marks it read, and the thread stays (#4407).
    let marked = local.run(&["thread", "mark-read", "1", "--json"]);
    assert_eq!(marked.json()["value"], json!({"thread": 1}));
    assert!(local.run(&["thread", "read", "1"]).ok);
    // One code for a bot this machine does not have (B19, B28).
    local
        .run(&["bot", "list", "nosuch", "--json"])
        .refused(hide_core::access::BOT_UNKNOWN);
    local
        .run(&[
            "bot", "send", "nosuch", "--body", "hi", "--intent", "k", "--from", "Muse", "--json",
        ])
        .refused(hide_core::access::BOT_UNKNOWN);
    let connections = local.run(&["bot", "status", "--all", "--json"]);
    assert!(connections.ok, "{}", connections.out);
    let mut names: Vec<Value> = connections.json()["value"]["connections"]
        .as_array()
        .unwrap()
        .iter()
        .map(|connection| connection["name"].clone())
        .collect();
    names.sort_by_key(ToString::to_string);
    assert_eq!(names, [json!("own")]);

    // B31: a word after `hide connect` is refused before anything runs.
    for args in [&["connect", "request"][..], &["connect", "--json"]] {
        let connect = own.run(args);
        assert!(!connect.ok, "{}", connect.out);
        assert!(
            connect.out.contains("usage: hide connect"),
            "{}",
            connect.out
        );
        assert!(!connect.out.contains("token"), "{}", connect.out);
        assert!(!connect.out.contains("127.0.0.1"), "{}", connect.out);
    }
    running.stop();
}

/// The final e2e's d3 (B29): a deleted bot's connection answers
/// `bot_deleted` to its first, second and third command, and to each after
/// a restart, until it requests again with a new key.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_deleted_bots_connection_answers_bot_deleted_to_every_command_until_it_leaves() {
    let root = tempfile::tempdir().unwrap();
    let env = daemon_env(root.path());
    let store = hide_kit::layout::desk_store(&env.state_dir);
    hide_platform::fs::private::create_dir_all(store.parent().unwrap()).unwrap();
    std::fs::write(&store, older_conversation().to_string()).unwrap();
    let running = hided::start_daemon(env.clone()).await.unwrap();
    let mut window = Window::open(&running).await;
    let made = window
        .ask(
            "desk_thread_call",
            json!({"request_id": "made", "call": {"bot_create": {"name": "아침 정리", "agent": "claude"}}}),
            "desk_thread_result",
        )
        .await;
    assert_eq!(made["payload"]["value"], json!({"bot": "b1"}), "{made}");
    let (tool, _) = joined(
        root.path(),
        &mut window,
        "morning",
        json!({"kind": "bot", "bot": "b1"}),
    )
    .await;
    let listed = tool.run(&["thread", "list", "--json"]);
    assert!(listed.ok, "{}", listed.out);

    let deleted = window
        .ask(
            "desk_thread_call",
            json!({"request_id": "gone", "call": {"bot_delete": {"id": "b1"}}}),
            "desk_thread_result",
        )
        .await;
    assert_eq!(deleted["payload"]["ok"], true, "{deleted}");
    let every = [
        &["thread", "list", "--json"][..],
        &["thread", "read", "1", "--json"],
        &["bot", "status", "--json"],
    ];
    for args in every {
        tool.run(args).refused("access_bot_deleted");
    }
    drop(window);
    // Dropped, not only stopped: the drop saves the core's state and lets go
    // of the state folder's lock, as a daemon's exit does.
    drop(running);
    let running = hided::start_daemon(env).await.unwrap();
    for args in every {
        tool.run(args).refused("access_bot_deleted");
    }
    assert!(tool.run(&["bot", "leave", "--json"]).ok);
    assert!(!tool.key_file("morning", "key").exists());
    running.stop();
}

/// The key a connection's home keeps for `name`.
fn key_of(tool: &crate::access::Tool, name: &str) -> String {
    let kept: Value =
        serde_json::from_slice(&std::fs::read(tool.key_file(name, "key")).unwrap()).unwrap();
    kept["key"].as_str().unwrap().to_owned()
}

/// One `read --wait` on thread 1 past its last item, on the connection
/// socket a tool's `hide` opens, run on a thread of its own: its answer or
/// refusal.
fn wait_on(env: &hided::env::Env, key: &str) -> std::sync::mpsc::Receiver<Result<Value, String>> {
    let (answer, answered) = std::sync::mpsc::channel();
    let (env, key) = (env.clone(), key.to_owned());
    std::thread::spawn(move || {
        let command: hide_core::DeskThreadCommand = serde_json::from_value(
            json!({"read": {"thread": 1, "before": null, "after": 2, "wait": true}}),
        )
        .unwrap();
        let read = hided::workspace_cli::Credential::tool(&env, key).and_then(|mut credential| {
            hided::workspace_cli::request_thread(&mut credential, &command)
        });
        let _ = answer.send(read);
    });
    answered
}

/// The refusal a scoped answer carries, if it is one.
fn refusal(answer: &Result<Value, String>) -> Option<&str> {
    match answer {
        Ok(answer) if answer["ok"] == false => answer["reason"].as_str(),
        _ => None,
    }
}

/// Verify round 1 F2, PRD external-connections D-30, B8, B25, B27: on the
/// daemon's own connection socket a connection holds at most
/// DESK_CONNECTION_IN_FLIGHT waits, the next refused at its cap; switching
/// Hide Bot off ends every one with `hide_bot_off`, and a wait after that
/// ends `disconnected` when the operator disconnects the connection.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_connections_waits_past_its_cap_are_refused_and_each_ends_as_hide_bot_or_the_operator_ends_it()
 {
    let root = tempfile::tempdir().unwrap();
    let env = daemon_env(root.path());
    let store = hide_kit::layout::desk_store(&env.state_dir);
    hide_platform::fs::private::create_dir_all(store.parent().unwrap()).unwrap();
    std::fs::write(&store, older_conversation().to_string()).unwrap();
    let running = hided::start_daemon(env.clone()).await.unwrap();
    let mut window = Window::open(&running).await;
    let (tool, id) = joined(
        root.path(),
        &mut window,
        "waiter",
        json!({"kind":"bot","bot":"hide"}),
    )
    .await;
    let key = key_of(&tool, "waiter");
    let cap = hide_core::DESK_CONNECTION_IN_FLIGHT;

    // One wait at a time, each held once it is not answered at once,
    // until one is refused at the cap. One taken late, past a wait still
    // being taken, is refused in its place, so the count is checked at the
    // end.
    let mut asked = Vec::new();
    let refused = loop {
        assert!(asked.len() <= 2 * cap, "no wait was refused");
        let answered = wait_on(&env, &key);
        match answered.recv_timeout(std::time::Duration::from_millis(400)) {
            Ok(answer) => break answer,
            Err(_) => asked.push(answered),
        }
    };
    assert_eq!(
        refusal(&refused),
        Some(hide_core::access::IN_FLIGHT),
        "{refused:?}"
    );

    window
        .send("desk_settings_set", json!({"enabled": false}))
        .await;
    let answers: Vec<_> = asked
        .into_iter()
        .map(|answered| {
            answered
                .recv_timeout(std::time::Duration::from_secs(20))
                .expect("the wait ended")
        })
        .collect();
    let off = answers
        .iter()
        .filter(|answer| {
            answer
                .as_ref()
                .is_ok_and(|answer| answer["result"]["ended"] == "hide_bot_off")
        })
        .count();
    assert_eq!(off, cap, "{answers:?}");
    assert!(
        answers.iter().all(|answer| {
            refusal(answer) == Some(hide_core::access::IN_FLIGHT)
                || answer
                    .as_ref()
                    .is_ok_and(|answer| answer["result"]["ended"] == "hide_bot_off")
        }),
        "{answers:?}"
    );

    window
        .send("desk_settings_set", json!({"enabled": true}))
        .await;
    let last = wait_on(&env, &key);
    assert!(
        last.recv_timeout(std::time::Duration::from_millis(1500))
            .is_err(),
        "the slots came back"
    );
    window.send("access_revoke", json!({"id": id})).await;
    let answer = last
        .recv_timeout(std::time::Duration::from_secs(20))
        .expect("the wait ended")
        .expect("answered");
    assert_eq!(answer["result"]["ended"], "disconnected", "{answer}");
    running.stop();
}

/// c3 (D-41, B43), B25: a daemon that never saved Hide Bot's settings has it
/// on, so a connection lists its threads at once; switched off, the
/// connection's bot commands are refused `bot_off`, and on again they run.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn hide_bot_is_on_at_a_new_daemon_and_its_switch_reaches_a_connection() {
    let root = tempfile::tempdir().unwrap();
    let env = daemon_env(root.path());
    assert!(!hide_kit::layout::desk_store(&env.state_dir).exists());
    let running = hided::start_daemon(env).await.unwrap();
    let mut window = Window::open(&running).await;
    let (local, _) = joined(
        root.path(),
        &mut window,
        "morning",
        json!({"kind":"bot","bot":"hide"}),
    )
    .await;
    let listed = local.run(&["thread", "list", "--json"]);
    assert!(listed.ok, "{}", listed.out);

    window
        .send("desk_settings_set", json!({"enabled": false}))
        .await;
    // The switch lands with the core's next event: each try is a command.
    let off = (0..50)
        .map(|_| local.run(&["thread", "list", "--json"]))
        .find(|listed| !listed.ok)
        .expect("refused once Hide Bot is off");
    off.refused(hide_core::access::BOT_OFF);
    window
        .send("desk_settings_set", json!({"enabled": true}))
        .await;
    let on = (0..50)
        .map(|_| local.run(&["thread", "list", "--json"]))
        .find(|listed| listed.ok)
        .expect("answered once Hide Bot is on");
    assert!(on.json()["value"]["threads"].is_array(), "{}", on.out);
    running.stop();
}

/// A wait was assigned 3 before reply 4 was placed. A missing range
/// between this older part and the live tail must leave both readable.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_search_resumes_inside_an_archived_part_and_reads_around_a_hit_by_placement() {
    use hide_kit::layout::{desk_store, desk_thread_parts, desk_threads_dir};
    let root = tempfile::tempdir().unwrap();
    let env = daemon_env(root.path());
    let parts = desk_threads_dir(&env.state_dir).join(desk_thread_parts(1));
    hide_platform::fs::private::create_dir_all(&parts).unwrap();
    let mut store = older_conversation();
    let conversation = &mut store["conversation"];
    let message =
        |id, text: &str| json!({"kind":"user","id":id,"text":text,"at_ms":1000+id,"mentions":[]});
    let mut items = vec![
        message(1, "회의"),
        message(2, "결제 A 확정"),
        message(4, "결제 B로 변경 확정"),
        message(3, "결제 C 검토 중"),
    ];
    items.extend((5..=53).map(|id| message(id, "결제 내역")));
    let ids: std::collections::BTreeMap<_, _> = (1..=53).map(|id| (id, 1)).collect();
    std::fs::write(
        parts.join("1.json"),
        json!({"thread":1,"number":1,"items":items}).to_string(),
    )
    .unwrap();
    std::fs::write(parts.join("ids-0.json"), serde_json::to_vec(&ids).unwrap()).unwrap();
    conversation["items"] = json!([message(55, "결제 마감")]);
    conversation["archive"] =
        json!({"parts":2,"replies":0,"last_reply_part":0,"first_user":1,"pins":[]});
    conversation["next_id"] = json!(56);
    std::fs::write(desk_store(&env.state_dir), store.to_string()).unwrap();
    let running = hided::start_daemon(env).await.unwrap();
    let local = crate::access::Tool::new(root.path(), "local");
    let run = |args: &[&str]| {
        let result = local.run(args);
        assert!(result.ok, "{}", result.out);
        result.json()["value"].clone()
    };
    let args = ["thread", "search", "결제", "--bot", "hide", "--json"];
    let first = run(&args);
    assert_eq!(first["unreadable"], json!([1]), "{first}");
    assert_eq!(first["hits"][0]["item"], 55);
    let cursor = first["next"].as_str().unwrap();
    let second = run(&[&args[..], &["--cursor", cursor]].concat());
    assert!(second["next"].is_null());
    let hits: Vec<_> = [&first, &second]
        .into_iter()
        .flat_map(|p| p["hits"].as_array().unwrap())
        .map(|hit| hit["item"].as_u64().unwrap())
        .collect();
    let expected: Vec<_> = [55]
        .into_iter()
        .chain((5..=53).rev())
        .chain([3, 4, 2])
        .collect();
    assert_eq!(hits, expected);
    assert_eq!(
        second["hits"][1],
        json!({"thread":1,"item":4,"at_unix_ms":1004,"text":"결제 B로 변경 확정"})
    );
    let before = run(&["thread", "read", "1", "--before", "3", "--json"]);
    assert_eq!(
        before["items"].as_array().unwrap().last().unwrap()["text"],
        "결제 B로 변경 확정"
    );
    let after = run(&["thread", "read", "1", "--after", "4", "--json"]);
    assert_eq!(after["items"][0]["text"], "결제 C 검토 중");
    running.stop();
}
