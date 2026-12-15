//! A Hide Bot seat's agent, run as each agent's ACP mode runs its hook
//! (ADR 0068): the compiled helper with no pane variable and the seat's
//! reference (`HIDE_CAP_REF`), beside a stand-in daemon that answers Memory
//! with the global instruction and has a letter waiting. What it asserts is
//! what the agent observes: the session start a pane's agent gets, but for
//! the pane's own Workspace note, and no letter at a prompt, since the
//! thread's next turn carries them. Pi and omp are `plugin_helper`'s, and
//! every agent's opener guard is `opener_guard`'s.

#![cfg(unix)]

use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use hide_platform::process::OwnedChild;
use serde_json::{Value, json};

use crate::stand_in_daemon::StandInDaemon;
use crate::{programs, stand_ins};

const PANE: &str = "w1:p4";
const CONVERSATION: &str = "ade08778-fcdd-4e96-88ba-fd1c4e594fa2";

/// Records each request and answers it as the daemon does for a caller of
/// a registered project with one letter waiting.
const FAKE_HIDE: &str = r#"#!/bin/sh
[ "$1" = --help ] && exit 0
echo "$@" >> "${HOME%/*}/hide-calls"
case "$1 $2" in
  "workspace bootstrap") echo '{"ok":true,"reference":"/x"}' ;;
  "hook memory") printf '%s\n' '{"type":"workspace_result","ok":true,"result":{"context":"MEMORY-CARDS\n","outcome":"provided","count":1,"global":"GLOBAL-INSTRUCTION\n"}}' ;;
  "hook workspace_info") printf '%s\n' '{"ok":true,"result":{"context":{"device_id":"local","workspace_id":"w1","checkout_path":"/srv/fixture-checkout"},"capabilities":["workspace.info"]}}' ;;
  "hook letter_pull") echo '{"ok":true,"result":{"context":"LETTER-BODY","ids":["letter-1"],"remaining":0}}' ;;
  "hook letter_confirm") echo '{"ok":true,"result":{"confirmed":["letter-1"]}}' ;;
  "hook status") cat > /dev/null; echo '{"ok":true,"result":{"recorded":true}}' ;;
  *) exit 1 ;;
esac
"#;

#[derive(Clone, Copy, Debug)]
enum Who {
    Pane,
    Seat,
}

struct Machine {
    daemon: StandInDaemon,
    _dir: tempfile::TempDir,
    root: PathBuf,
    home: PathBuf,
    hook: PathBuf,
}

impl Machine {
    fn new() -> Self {
        // Short whatever `TMPDIR` is: the stand-in daemon's socket is below it.
        let dir = tempfile::Builder::new()
            .prefix("sh")
            .tempdir_in("/tmp")
            .unwrap();
        let root = hide_platform::fs::identity::canonical(dir.path()).unwrap();
        let home = root.join("home");
        let bin = root.join("bin");
        std::fs::create_dir_all(&home).unwrap();
        std::fs::create_dir_all(&bin).unwrap();
        let hook = bin.join("hide-agent-hooks");
        stand_ins::place(programs::hook(), &hook);
        stand_ins::program(&bin.join("hide"), FAKE_HIDE);
        // The guardrails policy the core writes at its start: no protection on.
        let policy = home.join(".hide/agent-hooks/guardrails.json");
        std::fs::create_dir_all(policy.parent().unwrap()).unwrap();
        std::fs::write(policy, r#"{"version":1,"projects":[]}"#).unwrap();
        let daemon = StandInDaemon::serve(&bin.join("hide"), &[("HOME", home.clone().into())]);
        Self {
            daemon,
            _dir: dir,
            root,
            home,
            hook,
        }
    }

    /// One run of `runtime`'s hook for `event` with `payload` on its stdin.
    fn run(&self, runtime: &str, event: &str, payload: &Value, who: Who) -> String {
        let mut command = Command::new(&self.hook);
        command
            .args(["hook", "--runtime", runtime, "--event", event])
            .args(["--memory-injection", "--source", "hide-subagents@6"])
            .env(hide_platform::host::HOME_VARIABLE, &self.home)
            .env("PATH", &self.home)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        for (key, _) in std::env::vars_os() {
            let name = key.to_string_lossy();
            if ["HIDE_", "HCOORD_", "CURSOR_", "OPENCODE", "GROK_"]
                .iter()
                .any(|prefix| name.starts_with(prefix))
            {
                command.env_remove(key);
            }
        }
        self.daemon.route(&mut command);
        match who {
            Who::Pane => command.env("HIDE_PANE_ID", PANE),
            // The reference itself is the daemon's to read: a missing one
            // sends the request to the daemon of the route, as a pane's does.
            Who::Seat => command.env("HIDE_CAP_REF", "/state/pane-capabilities/seat.json"),
        };
        if runtime == "grok" {
            command
                .env("GROK_HOOK_EVENT", event)
                .env("GROK_SESSION_ID", "s1");
        }
        let mut child = OwnedChild::spawn(&mut command).unwrap();
        let mut input = child.take_stdin().unwrap();
        input.write_all(payload.to_string().as_bytes()).unwrap();
        drop(input);
        let output = child
            .capture_until(Instant::now() + Duration::from_secs(15), 64 * 1024)
            .expect("the hook ends within its budget");
        assert!(output.status.success(), "{runtime} {event} {who:?}");
        String::from_utf8(output.stdout).unwrap()
    }

    /// The requests the hook sent, as the `hide` commands that send them,
    /// and forgets them.
    fn take_calls(&self) -> Vec<String> {
        let path = self.root.join("hide-calls");
        let calls = std::fs::read_to_string(&path).unwrap_or_default();
        let _ = std::fs::remove_file(path);
        calls.lines().map(str::to_owned).collect()
    }
}

fn start_payload(runtime: &str) -> Value {
    match runtime {
        "antigravity" => json!({ "conversationId": CONVERSATION }),
        "grok" => json!({ "hookEventName": "session_start", "sessionId": "s1" }),
        _ => json!({ "session_id": "s1", "hook_event_name": "SessionStart" }),
    }
}

fn prompt_payload(runtime: &str) -> Value {
    match runtime {
        "antigravity" => {
            json!({ "conversationId": CONVERSATION, "invocationNum": 0, "lastUserInput": "Fix it" })
        }
        "grok" => {
            json!({ "hookEventName": "user_prompt_submit", "sessionId": "s1", "prompt": "Fix it" })
        }
        _ => {
            json!({ "session_id": "s1", "hook_event_name": "UserPromptSubmit", "prompt": "Fix it" })
        }
    }
}

/// A seat's session start carries the global instruction, the guide and
/// Memory as a pane's does, and leaves out only what is a pane's own: the
/// Workspace note, which names a checkout a seat is not bound to, and the
/// guide's lines for that checkout and for a pane beside it. Grok's session
/// start adds no context in a pane either (INSTALL.md), and says nothing in a
/// seat.
#[test]
fn a_seat_s_session_start_is_a_pane_s_but_for_the_pane_s_own_lines() {
    for runtime in ["claude-code", "codex", "antigravity"] {
        let machine = Machine::new();
        let pane = machine.run(runtime, "SessionStart", &start_payload(runtime), Who::Pane);
        assert!(pane.contains("/srv/fixture-checkout"), "{runtime}: {pane}");
        machine.take_calls();
        let seat = machine.run(runtime, "SessionStart", &start_payload(runtime), Who::Seat);
        for part in ["GLOBAL-INSTRUCTION", "MEMORY-CARDS", "hide guide"] {
            assert!(pane.contains(part), "{runtime} pane: {pane}");
            assert!(seat.contains(part), "{runtime} seat: {seat}");
        }
        assert!(!seat.contains("/srv/fixture-checkout"), "{runtime}: {seat}");
        // The start text without the pane's own lines (ADR 0068).
        for pane_only in [
            "hide checkout show",
            "hide agent spawn --beside",
            "hide diff open",
        ] {
            assert!(pane.contains(pane_only), "{runtime} pane: {pane}");
            assert!(!seat.contains(pane_only), "{runtime} seat: {seat}");
        }
        let calls = machine.take_calls();
        assert!(
            calls
                .iter()
                .any(|call| call.starts_with("hook memory --event SessionStart")),
            "{runtime}: {calls:?}"
        );
        assert!(
            !calls
                .iter()
                .any(|call| call.starts_with("hook workspace_info")),
            "{runtime}: {calls:?}"
        );
    }
    let machine = Machine::new();
    for who in [Who::Pane, Who::Seat] {
        let said = machine.run("grok", "SessionStart", &start_payload("grok"), who);
        assert!(said.trim().is_empty(), "grok {who:?}: {said}");
    }
}

/// A pane's prompt takes its letters; a seat's asks for none, since its
/// thread's next turn carries them, and still gets its Memory.
#[test]
fn a_seat_s_prompt_takes_no_letter_where_a_pane_s_does() {
    for runtime in ["claude-code", "codex", "antigravity"] {
        let machine = Machine::new();
        let pane = machine.run(
            runtime,
            "UserPromptSubmit",
            &prompt_payload(runtime),
            Who::Pane,
        );
        assert!(pane.contains("LETTER-BODY"), "{runtime}: {pane}");
        let calls = machine.take_calls();
        assert!(
            calls
                .iter()
                .any(|call| call.starts_with("hook letter_pull")),
            "{runtime}: {calls:?}"
        );
        let seat = machine.run(
            runtime,
            "UserPromptSubmit",
            &prompt_payload(runtime),
            Who::Seat,
        );
        assert!(!seat.contains("LETTER-BODY"), "{runtime}: {seat}");
        assert!(seat.contains("MEMORY-CARDS"), "{runtime}: {seat}");
        let calls = machine.take_calls();
        assert!(
            !calls.iter().any(|call| call.starts_with("hook letter_")),
            "{runtime}: {calls:?}"
        );
    }
    let machine = Machine::new();
    machine.run(
        "grok",
        "UserPromptSubmit",
        &prompt_payload("grok"),
        Who::Seat,
    );
    let calls = machine.take_calls();
    assert!(
        !calls.iter().any(|call| call.starts_with("hook letter_")),
        "grok: {calls:?}"
    );
}
