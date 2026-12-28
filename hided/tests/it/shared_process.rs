//! A caller from an agent's shared background process at the daemon of this
//! machine (ADR 0009): the built `hided` with a pane of its own engine, a
//! stand-in client in front of the pane that says what the pane shows, and a
//! stand-in shared process that runs in no pane and asks for the conversation
//! it is told. The daemon answers it for the pane that shows the
//! conversation, whichever pane the caller's environment names. The rule itself is
//! `hide-host/src/shared_process/tests.rs`'s to prove.
//!
//! It starts the built `hide-holder`, so it is ignored and the lanes that
//! have it run it (docs/TESTING.md, `prepare-ignored-tests.sh`).
#![cfg(unix)]

use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use base64::Engine as _;
use hide_agent_hooks::hook_request::{Caller, HookCommand, fresh_request_id, send};
use serde_json::{Value, json};

use crate::bot_at_work::App;

const ROLE: &str = "HIDE_SHARED_PROCESS_ROLE";
const HANG_GUARD: Duration = Duration::from_secs(60);

/// Not a test of its own: the client in front of the pane, which says what
/// the pane shows; the shared process, which starts one asker for each line
/// it reads; and that asker, which asks for a conversation or, given none, as
/// a terminal's `hide`.
#[test]
#[allow(clippy::disallowed_methods)] // a process the test kills later: it sleeps to stay alive
fn plays_a_role() {
    let Ok(role) = std::env::var(ROLE) else {
        return;
    };
    let asked = std::env::var("ASKED").unwrap_or_default();
    match role.as_str() {
        "client" => {
            let pane = std::env::var("HIDE_PANE_ID").unwrap();
            let said = registration(&pane, &asked);
            std::fs::write(std::env::var("SAID").unwrap(), said.to_string()).unwrap();
            std::thread::sleep(HANG_GUARD * 2); // wait-ok: played until the test ends it
        }
        "server" => {
            for line in std::io::stdin().lines() {
                let asked = role_of("asker").env("ASKED", line.unwrap()).output();
                std::io::stdout().write_all(&asked.unwrap().stdout).unwrap();
            }
        }
        _ if asked.is_empty() => {
            let hide = Command::new(std::env::var("HIDE_PROGRAM").unwrap())
                .args(["bot", "list"])
                .output()
                .unwrap();
            println!("answer {}", hide.status.success());
        }
        _ => println!("answer {}", registration("w9:p9", &asked)),
    }
}

/// The pane the daemon answers a caller for that names `pane` and `session`.
fn registration(pane: &str, session: &str) -> Value {
    let state = std::env::var("HIDE_STATE_DIR").unwrap();
    let caller = Caller {
        state_dir: Path::new(&state),
        pane_id: Some(pane),
        install: None,
        session: Some(session),
        named: None,
    };
    let id = fresh_request_id().unwrap();
    let by = Instant::now() + HANG_GUARD;
    match send(&caller, &id, HookCommand::Registration {}, by).answer {
        Ok(answer) if answer["ok"] == true => answer["result"]["pane_id"].clone(),
        Ok(answer) => json!({ "refused": answer["reason"] }),
        Err(failure) => json!({ "refused": failure.reason }),
    }
}

const ROLE_ARGUMENTS: [&str; 3] = ["shared_process::plays_a_role", "--exact", "--nocapture"];

fn role_of(role: &str) -> Command {
    playing(&std::env::current_exe().unwrap(), role)
}

fn playing(program: &Path, role: &str) -> Command {
    let mut command = Command::new(program);
    command
        .args(ROLE_ARGUMENTS)
        .env(ROLE, role)
        .stderr(Stdio::null());
    command
}

/// The first pane a snapshot's layouts name.
fn pane_of(frame: &Value) -> Option<String> {
    match frame {
        Value::Object(map) => map
            .get("pane_id")
            .and_then(Value::as_str)
            .filter(|pane| pane.contains(":p"))
            .map(str::to_owned)
            .or_else(|| map.values().find_map(pane_of)),
        Value::Array(values) => values.iter().find_map(pane_of),
        _ => None,
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs the built pane holder: HIDE_TEST_HOLDER_BIN"]
async fn the_daemon_answers_a_shared_process_for_the_pane_that_shows_its_conversation() {
    let app = App::new(600);
    let mut daemon = app.start().await;
    let project = app.home.join("project");
    std::fs::create_dir_all(&project).unwrap();
    let project = hide_platform::path::to_wire(&project).unwrap();
    daemon
        .window
        .send(
            "create_workspace",
            json!({"path": project, "label": "shared", "initialize_git": true}),
        )
        .await;
    let pane = daemon.window.until("the project's pane", pane_of).await;
    let geometry = json!({"pane_id": pane, "cols": 120, "rows": 40, "new_view": true});
    daemon.window.send("terminal_viewport", geometry).await;
    let agent = hide_agent_adapter::declared()
        .map(|row| row.definition)
        .find(|definition| definition.shared.is_some())
        .unwrap();
    let shared = agent.shared.as_ref().unwrap();
    // Both programs run under the agent's own name, by which Hide knows them.
    let exe = app.home.join(agent.executables[0]);
    std::os::unix::fs::symlink(std::env::current_exe().unwrap(), &exe).unwrap();
    let said = app.home.join("said");
    let line = format!(
        "HIDE_STATE_DIR='{}' SAID='{}' ASKED=one {ROLE}=client '{}' {} >/dev/null 2>&1\r",
        app.state.display(),
        said.display(),
        exe.display(),
        ROLE_ARGUMENTS.join(" ")
    );
    let bytes = base64::engine::general_purpose::STANDARD.encode(line);
    daemon
        .window
        .send("key", json!({"pane_id": pane, "bytes_base64": bytes}))
        .await;
    let own = app
        .wait("the client's word", || {
            serde_json::from_slice::<Value>(&std::fs::read(&said).ok()?).ok()
        })
        .await;
    assert_eq!(own, json!(pane), "a caller in its pane is the pane's");

    // In no registered project's folder, by which a caller in no pane is
    // judged: there any program is the project's.
    let mut server = playing(&exe, "server")
        .current_dir(&app.home)
        .env("HOME", &app.home)
        .env("HIDE_STATE_DIR", &app.state)
        .env("HIDE_PROGRAM", app.program("hide"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let accounts = hide_session::Accounts::new(&app.home);
    let folder = accounts.resolved().find_map(|(known, account)| {
        let state = account.path(hide_agent_adapter::AccountPath::State)?;
        (known.adapter().id == agent.id).then(|| state.to_owned())
    });
    let holder = folder.unwrap().join(shared.process);
    std::fs::create_dir_all(holder.parent().unwrap()).unwrap();
    std::fs::write(holder, json!({ "pid": server.id() }).to_string()).unwrap();

    let mut asks = server.stdin.take().unwrap();
    let mut answers = BufReader::new(server.stdout.take().unwrap()).lines();
    let mut ask = |conversation: &str| -> Value {
        writeln!(asks, "{conversation}").unwrap();
        let said = answers
            .by_ref()
            .map_while(Result::ok)
            .find_map(|line| Some(line.split_once("answer ")?.1.to_owned()))
            .expect("the asker answers");
        serde_json::from_str(&said).unwrap()
    };
    let shown = ask("one");
    let unshown = ask("two");
    let as_a_terminal = ask("");
    drop(asks);
    server.wait().unwrap();
    assert_eq!(shown, json!(pane), "the pane that shows the conversation");
    assert!(
        unshown["refused"].is_string(),
        "no pane shows it: {unshown}"
    );
    // What a terminal outside Hide may run, an agent's program may not, though
    // it runs in no pane.
    assert!(app.hide(&["bot", "list"]).status().unwrap().success());
    assert_eq!(as_a_terminal, json!(false));
}
