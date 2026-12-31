//! Claude Code's hook inside another agent's session (PRD settings-cleanup
//! D-25): run as the agent runs it, the compiled helper beside a stand-in
//! daemon that answers the letter pull with one letter and keeps every request.
//! Outside such a session the hook takes and confirms the letter; inside
//! Grok it takes and confirms nothing, and its counters, Memory and guidance
//! are what they were; inside Cursor, whose own Hide hook speaks there, or
//! OpenCode, whose session Hide no longer reads, it does nothing at all.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use hide_platform::process::OwnedChild;

use serde_json::{Value, json};

use crate::programs;
use crate::stand_in_daemon::StandInDaemon;

const PANE: &str = "w1:p1";

/// The stand-in daemon hands over one letter, confirms it, and answers
/// nothing else.
fn answer(command: &Value) -> Option<Value> {
    match command["kind"].as_str()? {
        "letter_pull" => Some(
            json!({"ok": true, "result": {"context": "LETTER-FOR-THIS-PANE", "ids": ["letter-1"]}}),
        ),
        "letter_confirm" => Some(json!({"ok": true, "result": {"confirmed": ["letter-1"]}})),
        _ => None,
    }
}

/// The helper as the kit lays it out, and the daemon that hands it letters.
struct Machine {
    daemon: StandInDaemon,
    _dir: tempfile::TempDir,
    home: PathBuf,
    hook: PathBuf,
}

impl Machine {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = hide_platform::fs::identity::canonical(dir.path()).unwrap();
        let home = root.join("home");
        let bin = root.join("bin");
        std::fs::create_dir_all(&home).unwrap();
        std::fs::create_dir_all(&bin).unwrap();
        Self {
            daemon: StandInDaemon::serve_table(answer),
            _dir: dir,
            home,
            hook: programs::kit(&bin),
        }
    }

    /// One hook run of Claude Code's entry, with `origin` in its environment.
    fn run(&self, event: &str, origin: &[(&str, &str)]) -> String {
        self.run_as("claude-code", event, origin)
    }

    fn run_as(&self, runtime: &str, event: &str, origin: &[(&str, &str)]) -> String {
        let mut command = Command::new(&self.hook);
        command
            .args(["hook", "--runtime", runtime, "--event", event])
            .args(["--source", "hide-subagents@6"])
            .env(hide_platform::host::HOME_VARIABLE, &self.home)
            .env("PATH", &self.home)
            .env("HIDE_PANE_ID", PANE)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        for (key, _) in std::env::vars_os() {
            let name = key.to_string_lossy();
            if ["HERDR_", "HIDE_", "HCOORD_", "CURSOR_", "OPENCODE", "GROK_"]
                .iter()
                .any(|prefix| name.starts_with(prefix))
                && name != "HIDE_PANE_ID"
            {
                command.env_remove(key);
            }
        }
        self.daemon.route(&mut command);
        command.envs(origin.iter().copied());
        let mut child = OwnedChild::spawn(&mut command).unwrap();
        let output = child
            .capture_until(Instant::now() + Duration::from_secs(15), 64 * 1024)
            .expect("the hook ends within its bound");
        assert!(output.status.success());
        String::from_utf8(output.stdout).unwrap()
    }

    /// The hooks' records folder of the daemon this machine stands in for,
    /// where a hook of the daemon keeps what it writes.
    fn records(&self) -> PathBuf {
        self.daemon.records()
    }

    /// The letter requests the hook made; the guidance asks other things (the
    /// Workspace, which the stand-in does not answer).
    fn calls(&self) -> Vec<String> {
        let mut asked = self.daemon.words();
        asked.retain(|words| words.starts_with("hook letter_"));
        asked
    }

    /// Every file Hide's hook left under the home and in the daemon's
    /// records, with its bytes.
    fn files(&self) -> BTreeMap<PathBuf, Vec<u8>> {
        let mut found = BTreeMap::new();
        walk(&self.home, &mut found);
        walk(&self.records(), &mut found);
        found
    }
}

#[test]
fn outside_another_agent_the_hook_takes_and_confirms_the_letter() {
    let machine = Machine::new();

    let stdout = machine.run("UserPromptSubmit", &[]);

    assert!(stdout.contains("LETTER-FOR-THIS-PANE"), "{stdout}");
    assert_eq!(
        machine.calls(),
        ["hook letter_pull", "hook letter_confirm letter-1"]
    );
}

#[test]
fn inside_grok_or_opencode_the_hook_takes_and_confirms_no_letter() {
    for origin in [
        &[("OPENCODE", "1"), ("OPENCODE_PID", "4242")][..],
        &[
            ("GROK_HOOK_EVENT", "UserPromptSubmit"),
            ("GROK_SESSION_ID", "s1"),
        ][..],
    ] {
        let machine = Machine::new();

        let stdout = machine.run("UserPromptSubmit", origin);

        assert_eq!(stdout, "", "{origin:?}");
        assert!(
            machine.calls().is_empty(),
            "{origin:?}: {:?}",
            machine.calls()
        );
    }
}

/// Grok and Cursor run Claude Code's hooks beside their own, and Hide's own
/// hook for each is the one that counts and refuses (PRD grok-cursor-hooks
/// D-05). Grok's session start is passive, so the guidance Claude Code's hook
/// printed there never reached the model.
#[test]
fn inside_grok_the_whole_hook_is_silent() {
    let machine = Machine::new();
    let origin = &[
        ("GROK_HOOK_EVENT", "SessionStart"),
        ("GROK_SESSION_ID", "s1"),
    ][..];
    for event in [
        "SessionStart",
        "SubagentStart",
        "SubagentStop",
        "Stop",
        "PreToolUse",
    ] {
        assert_eq!(machine.run(event, origin), "", "{event}");
    }
    assert!(machine.calls().is_empty());
    assert!(machine.files().is_empty());

    // A Claude Code started from a Grok session's shell may inherit its
    // session id, but Grok does not run its hook: it counts, and takes no
    // letters meant for the Grok pane.
    let launched = Machine::new();
    let origin = &[("GROK_SESSION_ID", "s1")][..];
    launched.run("SubagentStart", origin);
    assert!(!launched.files().is_empty(), "the counters wrote a record");
    assert_eq!(launched.run("UserPromptSubmit", origin), "");
    assert!(launched.calls().is_empty());
}

#[test]
fn cursor_and_opencode_silence_the_whole_hook() {
    for origin in [
        &[("CURSOR_VERSION", "2.0.0")][..],
        &[("OPENCODE", "1"), ("OPENCODE_PID", "4242")][..],
    ] {
        let machine = Machine::new();

        assert_eq!(machine.run("SessionStart", origin), "", "{origin:?}");
        assert_eq!(machine.run("UserPromptSubmit", origin), "", "{origin:?}");
        machine.run("SubagentStart", origin);
        assert!(machine.calls().is_empty(), "{origin:?}");
        assert!(machine.files().is_empty(), "{origin:?}");
    }
}

#[test]
fn cursor_silences_claude_aliases_before_any_hook_effect() {
    let machine = Machine::new();
    for runtime in ["claude", " CLAUDE_CODE ", " CLAUDE-CODE "] {
        for event in ["SessionStart", "UserPromptSubmit", "PreToolUse", "Stop"] {
            assert_eq!(
                machine.run_as(runtime, event, &[("CURSOR_VERSION", "2.0.0")]),
                "",
                "{runtime}: {event}"
            );
        }
    }
    assert!(machine.calls().is_empty());
    assert!(machine.files().is_empty());
}

/// Every file below `dir`, with its bytes; a folder that does not exist holds
/// none.
fn walk(dir: &Path, found: &mut BTreeMap<PathBuf, Vec<u8>>) {
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            walk(&path, found);
        } else {
            found.insert(path.clone(), std::fs::read(&path).unwrap_or_default());
        }
    }
}
