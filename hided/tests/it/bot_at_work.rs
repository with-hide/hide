//! The idle exit beside a Hide Bot at work, on every system: the built
//! `hided`, started by `hide connect` on a home of its own, whose bot is a
//! real agent process, stays past its idle window with no screen while the
//! bot's turn runs, and ends after the window as before once the bot rests
//! (ADR 0007, Lifetime).

use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::access::Window;
use crate::always_on_update::build_package;
use crate::connect_stop::{StopOnDrop, isolated_program, json as answered};

/// The stand-in agent's program and its definition's id: this test binary
/// under another name, which says that it is the agent.
const AGENT: &str = "bot-stand-in";
/// The idle window of the daemon under test, in seconds.
const IDLE_SECS: u64 = 2;

/// The agent: speaks ACP over its standard streams, writes `prompted` beside
/// itself as it is given a turn, and ends the turn once `finish` is there.
/// Under the test binary's own name it returns at once.
#[test]
#[allow(clippy::disallowed_methods)] // the agent works until the test says its turn is over
fn stand_in_agent() {
    let at = std::env::current_exe().unwrap();
    if at.file_stem() != Some(AGENT.as_ref()) {
        return;
    }
    let folder = at.parent().unwrap();
    let send = |value: Value| {
        let mut out = std::io::stdout().lock();
        writeln!(out, "{value}").unwrap();
        out.flush().unwrap();
    };
    for line in std::io::stdin().lock().lines() {
        let Ok(message) = serde_json::from_str::<Value>(&line.unwrap()) else {
            continue;
        };
        let id = message["id"].clone();
        let result = match message["method"].as_str() {
            Some("initialize") => json!({"protocolVersion": 1, "agentCapabilities": {}}),
            Some("session/new") => json!({"sessionId": "s1"}),
            Some("session/prompt") => {
                std::fs::write(folder.join("prompted"), "").unwrap();
                let until = Instant::now() + Duration::from_secs(120);
                while !folder.join("finish").exists() && Instant::now() < until {
                    std::thread::sleep(Duration::from_millis(50)); // wait-ok: the test writes the file that ends the turn
                }
                send(
                    json!({"jsonrpc": "2.0", "method": "session/update", "params": {
                    "sessionId": "s1", "update": {"sessionUpdate": "agent_message_chunk",
                        "content": {"type": "text", "text": "done"}}}}),
                );
                json!({"stopReason": "end_turn"})
            }
            _ => json!({}),
        };
        if !id.is_null() {
            send(json!({"jsonrpc": "2.0", "id": id, "result": result}));
        }
    }
}

/// Puts the agent on the account's search under `home` with the definition
/// file that adds it; its folder.
fn install(home: &Path) -> PathBuf {
    let bin = home.join(".local").join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let program = bin.join(format!("{AGENT}{}", std::env::consts::EXE_SUFFIX));
    let own = std::env::current_exe().unwrap();
    if std::fs::hard_link(&own, &program).is_err() {
        std::fs::copy(&own, &program).unwrap();
    }
    let agents = home.join(".hide").join("agents");
    std::fs::create_dir_all(&agents).unwrap();
    let definition = format!(
        "schema = 1\nid = \"{AGENT}\"\nname = \"Stand-in\"\nexecutables = [\"{AGENT}\"]\n\
         hooks = \"none\"\n\n[acp]\nrun = [\"{AGENT}\", \"--exact\", \
         \"bot_at_work::stand_in_agent\", \"-q\", \"--test-threads=1\"]\n"
    );
    std::fs::write(agents.join(format!("{AGENT}.toml")), definition).unwrap();
    bin
}

/// The first object in `value` that `is` takes.
fn object<'a>(value: &'a Value, is: &dyn Fn(&Value) -> bool) -> Option<&'a Value> {
    match value {
        Value::Object(map) => is(value)
            .then_some(value)
            .or_else(|| map.values().find_map(|value| object(value, is))),
        Value::Array(values) => values.iter().find_map(|value| object(value, is)),
        _ => None,
    }
}

async fn serving(port: u16) -> bool {
    tokio::net::TcpStream::connect(("127.0.0.1", port))
        .await
        .is_ok()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_bot_at_work_keeps_an_idle_daemon_until_it_rests() {
    let dir = tempfile::tempdir().unwrap();
    let root = hide_platform::fs::identity::canonical(dir.path()).unwrap();
    let home = root.join("home");
    let state = root.join("state");
    // Only an app's own daemon has the kit that switches an agent on.
    let app = build_package(&root.join("app"));
    std::fs::create_dir_all(&home).unwrap();
    let agent = install(&home);
    let _stop = StopOnDrop {
        home: &home,
        state: &state,
    };
    let program = |name: &str| app.join(format!("{name}{}", std::env::consts::EXE_SUFFIX));
    // A Windows job's first start of a new build is slow (`isolated`).
    crate::stand_ins::ready_with_args(&program("hided"), &["node", "--version"]);
    let mut connect = isolated_program(program("hide"), &home, &state);
    connect
        .arg("connect")
        .env("HIDE_IDLE_SECS", IDLE_SECS.to_string());
    let (ok, connected) = answered(&mut connect);
    assert!(ok, "hide connect failed: {connected}");
    let port = connected["port"].as_u64().unwrap() as u16;
    let kept: Value =
        serde_json::from_slice(&std::fs::read(state.join("hided.json")).unwrap()).unwrap();

    let mut window = Window::at(port, kept["token"].as_str().unwrap(), Some("web")).await;
    window
        .until("the kit's first-run choice", |frame| {
            object(frame, &|one| one["agent_onboarding"] == "pending").map(|_| ())
        })
        .await;
    window
        .send(
            "agent_onboarding_apply",
            json!({"agents": [AGENT], "finish": true}),
        )
        .await;
    window
        .until("the bot's agent ready", |frame| {
            object(frame, &|one| one["id"] == AGENT && one["state"] == "ready").map(|_| ())
        })
        .await;
    let sent = window
        .ask(
            "desk_thread_call",
            json!({"request_id": "post", "call": {"send": {"text": "work", "mentions": []}}}),
            "desk_thread_result",
        )
        .await;
    assert_eq!(sent["payload"]["ok"], true, "{sent}");
    let deadline = Instant::now() + Duration::from_secs(60);
    while !agent.join("prompted").exists() {
        assert!(Instant::now() < deadline, "the agent was given no turn");
        tokio::time::sleep(Duration::from_millis(50)).await; // wait-ok: the agent's process opened and took the turn
    }
    drop(window);

    tokio::time::sleep(Duration::from_secs(IDLE_SECS + 4)).await; // wait-ok: the idle window has passed with no screen and no pane
    assert!(serving(port).await, "the daemon ended under a bot's turn");

    std::fs::write(agent.join("finish"), "").unwrap();
    let deadline = Instant::now() + Duration::from_secs(30);
    while serving(port).await {
        assert!(
            Instant::now() < deadline,
            "the daemon outlived its idle window with its bot at rest"
        );
        tokio::time::sleep(Duration::from_millis(200)).await; // wait-ok: the daemon has ended and closed its port
    }
}
