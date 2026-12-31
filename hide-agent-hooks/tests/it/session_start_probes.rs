//! SessionStart asks Memory and the Workspace probe at once: run as Claude
//! Code runs it, the compiled helper with a stand-in daemon whose Memory
//! answer waits until the probe has been asked. Asked one after the other,
//! Memory would wait out its own deadline and the session would start
//! without it. No `hide` is beside the helper: every request is the hook's
//! own, and starts no program.

use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::{Mutex, mpsc};
use std::time::{Duration, Instant};

use hide_platform::process::OwnedChild;
use serde_json::json;

use crate::stand_in_daemon::StandInDaemon;
use crate::{programs, stand_ins};

/// The helper and a daemon whose Memory answers only once the Workspace probe
/// has been asked.
struct Machine {
    daemon: StandInDaemon,
    _dir: tempfile::TempDir,
    home: PathBuf,
    hook: PathBuf,
    /// Says the probe was asked ([`Machine::new`]).
    probed: mpsc::Sender<()>,
}

impl Machine {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = hide_platform::fs::identity::canonical(dir.path()).unwrap();
        let home = root.join("home");
        let bin = root.join("bin");
        std::fs::create_dir_all(&home).unwrap();
        std::fs::create_dir_all(&bin).unwrap();
        // The helper alone: no `hide` is beside it.
        let hook = bin.join(hide_agent_hooks::HELPER_BINARY_NAME);
        stand_ins::place(programs::hook(), &hook);
        let (probed, asked) = mpsc::channel();
        let (says, asked) = (Mutex::new(probed.clone()), Mutex::new(asked));
        let daemon = StandInDaemon::serve_table(move |command| match command["kind"].as_str()? {
            "memory" => {
                // The bound only keeps a stand-in from outliving its test:
                // the helper's Memory deadline ends the wait sooner.
                asked
                    .lock()
                    .unwrap()
                    .recv_timeout(Duration::from_secs(5))
                    .ok()?;
                Some(
                    json!({"ok": true, "result": {"context": "MEMORY-FOR-THIS-SESSION\n",
                    "outcome": "provided", "count": 1, "global": "GLOBAL-FOR-EVERY-SESSION\n"}}),
                )
            }
            "workspace_info" => {
                says.lock().unwrap().send(()).ok()?;
                Some(
                    json!({"ok": true, "reference": "/x/reference.json", "result": {
                    "context": {"device_id": "local", "workspace_id": "w1",
                        "checkout_path": "/srv/fixture-checkout"},
                    "capabilities": ["workspace.info"]}}),
                )
            }
            _ => None,
        });
        Self {
            daemon,
            _dir: dir,
            home,
            hook,
            probed,
        }
    }

    fn session_start(&self, pane: Option<&str>) -> serde_json::Value {
        let mut command = Command::new(&self.hook);
        command
            .args([
                "hook",
                "--runtime",
                "claude-code",
                "--event",
                "SessionStart",
                "--memory-injection",
            ])
            .env(hide_platform::host::HOME_VARIABLE, &self.home)
            .env("PATH", "/usr/bin:/bin")
            .env_remove("XDG_STATE_HOME")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        // Fixtures never inherit operator capability, pane or server routing.
        for (key, _) in std::env::vars_os() {
            let name = key.to_string_lossy();
            if ["HERDR_", "HIDE_", "HCOORD_"]
                .iter()
                .any(|prefix| name.starts_with(prefix))
            {
                command.env_remove(key);
            }
        }
        if let Some(pane) = pane {
            command.env("HIDE_PANE_ID", pane);
        }
        self.daemon.route(&mut command);
        let mut child = OwnedChild::spawn(&mut command).unwrap();
        let mut input = child.take_stdin().unwrap();
        input
            .write_all(br#"{"session_id":"fixture-session","hook_event_name":"SessionStart"}"#)
            .unwrap();
        drop(input);
        // A hang guard: the hook ends within its own budget.
        let output = child
            .capture_until(Instant::now() + Duration::from_secs(15), 64 * 1024)
            .expect("the hook ended within its budget");
        assert!(output.status.success());
        serde_json::from_slice(&output.stdout).unwrap()
    }
}

#[test]
fn session_start_asks_memory_and_the_workspace_probe_at_once() {
    let machine = Machine::new();
    // Nothing the hook could start as `hide` is there to start.
    assert!(!programs::hide_beside(&machine.hook).exists());
    let answer = machine.session_start(Some("w1:p1"));
    let context = answer["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap_or_default();
    // Memory answered, so the probe was asked while Memory was
    // still waiting for its answer.
    assert!(context.contains("MEMORY-FOR-THIS-SESSION"), "{answer}");
    // Memory comes before the start text, and the probe's guidance after
    // both (docs/agent-hooks.md, What the hook returns and reports back).
    let guidance = context
        .find("this session's checkout is `/srv/fixture-checkout`")
        .unwrap_or_else(|| panic!("{answer}"));
    let start = context
        .find(hide_agent_hooks::START_CONTEXT)
        .unwrap_or_else(|| panic!("{answer}"));
    assert!(context.find("MEMORY-FOR-THIS-SESSION").unwrap() < start);
    assert!(start < guidance);
    // The Hide global instruction rides in its own slot, before Memory
    // (PRD memory-self-improve B1).
    assert!(
        context.find("GLOBAL-FOR-EVERY-SESSION").unwrap()
            < context.find("MEMORY-FOR-THIS-SESSION").unwrap(),
        "{answer}"
    );
    let mut calls = machine.daemon.words();
    calls.sort();
    assert_eq!(
        calls,
        [
            "hook memory --event SessionStart --runtime claude --session fixture-session",
            // A pane's session also reports that it started.
            "hook status",
            "hook workspace_info",
        ]
    );
}

#[test]
fn a_session_outside_a_hide_pane_is_not_probed_and_gets_no_guidance() {
    let machine = Machine::new();
    // Memory's stand-in waits for the probe; nothing will ask it here.
    machine.probed.send(()).unwrap();
    let answer = machine.session_start(None);
    let context = answer["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap_or_default();
    assert!(!context.contains("Hide Workspace:"), "{answer}");
    assert!(!context.contains("/srv/fixture-checkout"), "{answer}");
    let calls = machine.daemon.words();
    assert!(
        !calls.iter().any(|call| call == "hook workspace_info"),
        "{calls:?}"
    );
}
