//! The prompt hook as the agent runs it: the compiled helper beside a stand-in
//! `hide` that records what it was asked. The helper names the submitted
//! prompt by its digest and never by its text, hands the agent what the core
//! answers for it, and confirms only letters it actually handed over.

#![cfg(unix)]

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use hide_platform::process::OwnedChild;

use crate::programs;
use crate::stand_in_daemon::StandInDaemon;
use crate::stand_ins;

/// The line the stand-in core rang with.
const LINE: &str = "🦉 label-end-fix 보고: PR #881을 열었습니다";
/// SHA-256 of `LINE` without non-BMP characters, trimmed, and of
/// `please run the tests`, from Python hashlib.
const LINE_DIGEST: &str = "00a23306f40d42e3b7b2106eb079ab1f8f393cd8ca7c13a1a5b57832eb6b4b3a";
const OPERATOR_DIGEST: &str = "d5f5d18e68c6739345b7f53abb632b17c1c3663c1aebedc5a7d23987ec1ae706";

/// A stand-in `hide` that answers the bell's digest with a letter and any
/// other prompt with a count, as the core does once it has rung `LINE`.
fn fake_hide() -> String {
    format!(
        r#"#!/bin/sh
echo "$@" >> "$FAKE_HIDE_LOG"
case "$*" in
  "hook letter_pull --prompt-digest {LINE_DIGEST} --session fixture-session") echo '{{"ok":true,"result":{{"context":"LETTER-BODY","ids":["letter-1"],"remaining":0}}}}' ;;
  "hook letter_pull --prompt-digest "*" --session fixture-session") echo '{{"ok":true,"result":{{"context":"LETTERS-WAITING","ids":[],"remaining":0}}}}' ;;
  "hook letter_confirm letter-1") echo '{{"ok":true,"result":{{"confirmed":["letter-1"]}}}}' ;;
  *) echo '{{"ok":false,"reason":"unexpected"}}' ;;
esac
"#
    )
}

struct Kit {
    daemon: StandInDaemon,
    root: tempfile::TempDir,
}

impl Kit {
    /// A folder holding the helper and a `hide` beside it, as the install kit
    /// lays them out, and a daemon answering from the same table, so the
    /// helper reaches the stand-ins and nothing else.
    fn new() -> Self {
        Self::answering(&fake_hide())
    }

    /// [`new`](Self::new) with a stand-in `hide` that answers by `script`.
    fn answering(script: &str) -> Self {
        let root = tempfile::tempdir().unwrap();
        let bin = root.path().join("bin");
        std::fs::create_dir(&bin).unwrap();
        stand_ins::place(programs::hook(), &bin.join("hide-agent-hooks"));
        stand_ins::program(&bin.join("hide"), script);
        let daemon = StandInDaemon::serve(
            &bin.join("hide"),
            &[("FAKE_HIDE_LOG", root.path().join("asked.log").into())],
        );
        Self { daemon, root }
    }

    fn log(&self) -> PathBuf {
        self.root.path().join("asked.log")
    }

    fn asked(&self) -> Vec<String> {
        std::fs::read_to_string(self.log())
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect()
    }

    /// Runs the Claude Code prompt hook with `prompt` submitted and returns
    /// its stdout.
    fn prompt(&self, prompt: &str) -> String {
        let payload = serde_json::json!({
            "session_id": "fixture-session", "cwd": "/tmp/fixture-project",
            "hook_event_name": "UserPromptSubmit", "prompt": prompt,
        });
        self.hook("UserPromptSubmit", &payload, &[])
    }

    /// Runs the Claude Code hook for `event` with `payload` on its input and
    /// `envs` beside the fixture's, and returns its stdout.
    fn hook(&self, event: &str, payload: &serde_json::Value, envs: &[(&str, &str)]) -> String {
        self.run(event, Some(payload), envs)
    }

    /// [`hook`](Self::hook), or with no `payload` the hook whose input stays
    /// open and empty until it ends, as a stalled machine holds it past the
    /// hook's read budget.
    fn run(
        &self,
        event: &str,
        payload: Option<&serde_json::Value>,
        envs: &[(&str, &str)],
    ) -> String {
        self.run_delayed(event, payload, Duration::ZERO, envs)
    }

    fn run_delayed(
        &self,
        event: &str,
        payload: Option<&serde_json::Value>,
        stdin_delay: Duration,
        envs: &[(&str, &str)],
    ) -> String {
        let home: &Path = self.root.path();
        let mut command = Command::new(self.root.path().join("bin/hide-agent-hooks"));
        command
            .args(["hook", "--runtime", "claude-code", "--event", event])
            .env(hide_platform::host::HOME_VARIABLE, home)
            .env("FAKE_HIDE_LOG", self.log())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        for (key, _) in std::env::vars_os() {
            let name = key.to_string_lossy();
            if ["HERDR_", "HIDE_", "HCOORD_"]
                .iter()
                .any(|prefix| name.starts_with(prefix))
            {
                command.env_remove(key);
            }
        }
        command.envs(envs.iter().copied());
        self.daemon.route(&mut command);
        let mut child = OwnedChild::spawn(&mut command).unwrap();
        let mut stdin = child.take_stdin().unwrap();
        let (writer, _held_open) = match payload {
            Some(payload) => {
                let bytes = payload.to_string().into_bytes();
                let handle = std::thread::spawn(move || {
                    if !stdin_delay.is_zero() {
                        #[expect(
                            clippy::disallowed_methods,
                            reason = "deliberately delays stdin delivery inside PROMPT_PAYLOAD_BUDGET to exercise the outer/inner deadline race"
                        )]
                        std::thread::sleep(stdin_delay); // wait-ok: late stdin consumes hook budget
                    }
                    let _ = stdin.write_all(&bytes);
                    drop(stdin);
                });
                (Some(handle), None)
            }
            None => (None, Some(stdin)),
        };
        let output = child
            .capture_until(Instant::now() + Duration::from_secs(10), 64 * 1024)
            .expect("the hook ends within its bound");
        if let Some(writer) = writer {
            let _ = writer.join();
        }
        assert!(output.status.success());
        String::from_utf8(output.stdout).unwrap()
    }
}

#[test]
fn the_bell_turn_receives_the_letter_bodies_and_confirms_them() {
    let kit = Kit::new();
    let stdout = kit.prompt(LINE);
    assert!(stdout.contains("LETTER-BODY"), "{stdout}");
    assert_eq!(
        kit.asked(),
        [
            format!("hook letter_pull --prompt-digest {LINE_DIGEST} --session fixture-session"),
            "hook letter_confirm letter-1".into()
        ]
    );
}

#[test]
fn an_operator_prompt_receives_only_the_count_and_confirms_nothing() {
    let kit = Kit::new();
    let stdout = kit.prompt("please run the tests");
    assert!(stdout.contains("LETTERS-WAITING"), "{stdout}");
    assert!(!stdout.contains("LETTER-BODY"));
    assert_eq!(
        kit.asked(),
        [format!(
            "hook letter_pull --prompt-digest {OPERATOR_DIGEST} --session fixture-session"
        )]
    );
}

/// A prompt whose input never reaches the hook within its wait may be the
/// bell itself. The hook names no prompt and no session to the core, and the
/// missed read is on record: on the mini's journey of 2026-11-30 nothing
/// said why two bells in a row had been answered as the operator's.
#[test]
fn a_prompt_whose_input_never_arrives_names_no_prompt_and_records_the_missed_read() {
    let kit = Kit::answering(
        r#"#!/bin/sh
echo "$@" >> "$FAKE_HIDE_LOG"
echo '{"ok":true,"result":{"context":"","ids":[],"remaining":0}}'
"#,
    );
    let stdout = kit.run("UserPromptSubmit", None, &[]);
    assert_eq!(stdout, "");
    assert_eq!(kit.asked(), ["hook letter_pull"]);
    let recorded: serde_json::Value = serde_json::from_slice(
        &std::fs::read(kit.daemon.records().join("delivery-diagnostics.json")).unwrap(),
    )
    .unwrap();
    assert!(recorded["last"]["deadline"].is_u64(), "{recorded}");
}

#[test]
fn a_prompt_that_only_starts_like_the_bell_is_another_prompt() {
    let kit = Kit::new();
    kit.prompt(&format!("{LINE} Also fix the build."));
    let asked = kit.asked();
    assert_eq!(asked.len(), 1, "{asked:?}");
    assert!(!asked[0].contains(LINE_DIGEST), "{asked:?}");
}

/// A stand-in `hide` whose letter confirmation fails while the file
/// `<FAKE_HIDE_LOG>.late` exists, as a confirmation that reaches the core too
/// late for the hook's deadline does, and is taken otherwise. It is a file,
/// not a variable of the hook, because the stand-in daemon runs it, not the
/// hook.
fn late_confirm_hide() -> String {
    format!(
        r#"#!/bin/sh
echo "$@" >> "$FAKE_HIDE_LOG"
case "$*" in
  *"--prompt-digest {LINE_DIGEST} "*) echo '{{"ok":true,"result":{{"context":"LETTER-BODY","ids":["letter-1"],"remaining":0}}}}' ;;
  "hook letter_confirm letter-1")
    if [ -e "$FAKE_HIDE_LOG.late" ]; then echo '{{"ok":false,"reason":"request_timeout"}}'
    else echo '{{"ok":true,"result":{{"confirmed":["letter-1"]}}}}'; fi ;;
  *) echo '{{"ok":false,"reason":"unexpected"}}' ;;
esac
"#
    )
}

/// The letters the prompt hook handed the agent but could not confirm in
/// time are kept on the pane's machine, where its node hands them to the
/// core once the pane rests (`owed::take`): no later hook, which has the
/// same deadline, sends them, so a turn end asks nothing.
#[test]
fn a_confirmation_the_prompt_hook_missed_is_kept_for_the_node_and_no_hook_sends_it() {
    let kit = Kit::answering(&late_confirm_hide());
    let late = kit.log().with_extension("log.late");
    std::fs::write(&late, "").unwrap();
    let pane = [("HIDE_PANE_ID", "w1:p1")];
    let prompt = serde_json::json!({
        "session_id": "fixture-session", "cwd": "/tmp/fixture-project",
        "hook_event_name": "UserPromptSubmit", "prompt": LINE,
    });
    let stdout = kit.hook("UserPromptSubmit", &prompt, &pane);
    assert!(stdout.contains("LETTER-BODY"), "{stdout}");
    let confirms = || {
        kit.asked()
            .into_iter()
            .filter(|asked| asked.starts_with("hook letter_confirm"))
            .count()
    };
    assert_eq!(confirms(), 1, "{:?}", kit.asked());
    std::fs::remove_file(&late).unwrap();
    let stop = serde_json::json!({
        "session_id": "fixture-session", "cwd": "/tmp/fixture-project",
        "hook_event_name": "Stop", "stop_hook_active": false,
    });
    kit.hook("Stop", &stop, &pane);
    assert_eq!(confirms(), 1, "a turn end sends nothing: {:?}", kit.asked());
    let folder = kit.daemon.records().join("owed-confirmations");
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64;
    assert_eq!(
        hide_agent_hooks::owed::take(&folder, "w1:p1", now),
        Some(hide_agent_hooks::owed::Owed {
            session: "fixture-session".to_owned(),
            ids: vec!["letter-1".to_owned()],
        })
    );
}

/// When `letter_pull` times out or loses its connection before returning
/// letters, the hook prints nothing, sends no confirmation, and writes no
/// owed-confirmation record (even if the daemon later processed the pull).
#[test]
fn a_timed_out_pull_prints_nothing_and_writes_no_owed_confirmation() {
    let kit = Kit::answering(
        r#"#!/bin/sh
echo "$@" >> "$FAKE_HIDE_LOG"
echo '{"ok":false,"reason":"request_timeout"}'
"#,
    );
    let pane = [("HIDE_PANE_ID", "w1:p1")];
    let prompt = serde_json::json!({
        "session_id": "fixture-session", "cwd": "/tmp/fixture-project",
        "hook_event_name": "UserPromptSubmit", "prompt": LINE,
    });
    let stdout = kit.hook("UserPromptSubmit", &prompt, &pane);
    assert_eq!(stdout, "");
    let asked = kit.asked();
    assert!(
        asked.iter().any(|line| {
            line == &format!(
                "hook letter_pull --prompt-digest {LINE_DIGEST} --session fixture-session"
            )
        }),
        "{asked:?}"
    );
    assert!(
        !asked
            .iter()
            .any(|line| line.starts_with("hook letter_confirm")),
        "a timed-out pull must never confirm: {asked:?}"
    );
    let folder = kit.daemon.records().join("owed-confirmations");
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64;
    assert_eq!(hide_agent_hooks::owed::take(&folder, "w1:p1", now), None);
}

/// On a connected device whose link drops (`bridge_unavailable`) or whose
/// store times out (`delivery_timeout`) during `letter_confirm` after the hook
/// already printed the letters, `confirm_or_owe` keeps the owed confirmation
/// so the core settles it instead of ringing again.
#[test]
fn a_device_link_drop_during_confirm_keeps_the_owed_confirmation() {
    for reason in [
        "bridge_unavailable",
        "remote_unavailable",
        "delivery_timeout",
        "capacity",
    ] {
        let script = format!(
            r#"#!/bin/sh
echo "$@" >> "$FAKE_HIDE_LOG"
case "$*" in
  *"--prompt-digest {LINE_DIGEST} "*) echo '{{"ok":true,"result":{{"context":"LETTER-BODY","ids":["letter-1"],"remaining":0}}}}' ;;
  "hook letter_confirm letter-1") echo '{{"ok":false,"reason":"{reason}"}}' ;;
  *) echo '{{"ok":false,"reason":"unexpected"}}' ;;
esac
"#
        );
        let kit = Kit::answering(&script);
        let pane = [("HIDE_PANE_ID", "w1:p1")];
        let prompt = serde_json::json!({
            "session_id": "fixture-session", "cwd": "/tmp/fixture-project",
            "hook_event_name": "UserPromptSubmit", "prompt": LINE,
        });
        let stdout = kit.hook("UserPromptSubmit", &prompt, &pane);
        assert!(stdout.contains("LETTER-BODY"), "{reason}: {stdout}");
        let folder = kit.daemon.records().join("owed-confirmations");
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis() as u64;
        assert_eq!(
            hide_agent_hooks::owed::take(&folder, "w1:p1", now),
            Some(hide_agent_hooks::owed::Owed {
                session: "fixture-session".to_owned(),
                ids: vec!["letter-1".to_owned()],
            }),
            "{reason}"
        );
    }
}

/// When the prompt payload arrives late on a busy machine (close to the outer
/// hook's budget) and `letter_confirm` goes unanswered, writing the owed
/// record right after stdout flush and passing the remaining outer deadline to
/// the inner hook ensures the owed confirmation stays on disk so the letter is
/// settled rather than delivered a second time.
#[test]
fn a_late_payload_with_an_unanswered_confirm_still_keeps_the_owed_confirmation() {
    let script = format!(
        r#"#!/bin/sh
echo "$@" >> "$FAKE_HIDE_LOG"
case "$*" in
  *"--prompt-digest {LINE_DIGEST} "*) echo '{{"ok":true,"result":{{"context":"LETTER-BODY","ids":["letter-1"],"remaining":0}}}}' ;;
  "hook letter_confirm letter-1") sleep 3; echo '{{"ok":true,"result":{{"confirmed":["letter-1"]}}}}' ;;
  *) echo '{{"ok":false,"reason":"unexpected"}}' ;;
esac
"#
    );
    let kit = Kit::answering(&script);
    let pane = [("HIDE_PANE_ID", "w1:p1")];
    let prompt = serde_json::json!({
        "session_id": "fixture-session", "cwd": "/tmp/fixture-project",
        "hook_event_name": "UserPromptSubmit", "prompt": LINE,
    });
    let stdout = kit.run_delayed(
        "UserPromptSubmit",
        Some(&prompt),
        Duration::from_millis(400),
        &pane,
    );
    assert!(stdout.contains("LETTER-BODY"), "{stdout}");
    let folder = kit.daemon.records().join("owed-confirmations");
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64;
    assert_eq!(
        hide_agent_hooks::owed::take(&folder, "w1:p1", now),
        Some(hide_agent_hooks::owed::Owed {
            session: "fixture-session".to_owned(),
            ids: vec!["letter-1".to_owned()],
        })
    );
}

/// When `letter_confirm` succeeds normally, the owed confirmation written
/// right after stdout flush is cleared immediately so no stale record lingers.
#[test]
fn a_confirmed_handover_clears_its_owed_confirmation() {
    let kit = Kit::new();
    let pane = [("HIDE_PANE_ID", "w1:p1")];
    let prompt = serde_json::json!({
        "session_id": "fixture-session", "cwd": "/tmp/fixture-project",
        "hook_event_name": "UserPromptSubmit", "prompt": LINE,
    });
    let stdout = kit.hook("UserPromptSubmit", &prompt, &pane);
    assert!(stdout.contains("LETTER-BODY"), "{stdout}");
    let folder = kit.daemon.records().join("owed-confirmations");
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64;
    assert_eq!(hide_agent_hooks::owed::take(&folder, "w1:p1", now), None);
}

/// A stand-in `hide` for a loaded machine: it answers no letter pull before
/// the hook gives up while the file `<FAKE_HIDE_LOG>.late` exists, and the
/// bell's with its letter afterwards, at whatever point of the turn it is
/// asked. It keeps every report it is sent.
fn loaded_hide() -> String {
    format!(
        r#"#!/bin/sh
case "$*" in
  "hook status"*) cat >> "$FAKE_HIDE_LOG.status"; echo >> "$FAKE_HIDE_LOG.status"; echo '{{"ok":true,"result":{{"recorded":true}}}}'; exit ;;
esac
echo "$@" >> "$FAKE_HIDE_LOG"
case "$*" in
  "hook letter_pull"*)
    if [ -e "$FAKE_HIDE_LOG.late" ]; then echo '{{"ok":false,"reason":"request_timeout"}}'; exit; fi ;;
esac
case "$*" in
  "hook letter_pull"*"--prompt-digest {LINE_DIGEST} "*) echo '{{"ok":true,"result":{{"context":"LETTER-BODY","ids":["letter-1"],"remaining":0}}}}' ;;
  "hook letter_pull"*) echo '{{"ok":true,"result":{{"context":"","ids":[],"remaining":0}}}}' ;;
  "hook letter_confirm letter-1") echo '{{"ok":true,"result":{{"confirmed":["letter-1"]}}}}' ;;
  *) echo '{{"ok":false,"reason":"unexpected"}}' ;;
esac
"#
    )
}

/// A bell's turn whose prompt hook could not ask for the letter in time
/// (the mini's journey of 2026-12-24, whose machine was building) still gets
/// it, at its first tool call or at its end, and gets it once: the bell that
/// opened the turn has not to be typed a second time.
#[test]
fn a_letter_the_prompt_hook_could_not_ask_for_comes_at_the_turns_next_hook_once() {
    for (event, other) in [("PreToolUse", "Stop"), ("Stop", "PreToolUse")] {
        let kit = Kit::answering(&loaded_hide());
        let late = kit.log().with_extension("log.late");
        std::fs::write(&late, "").unwrap();
        let pane = [("HIDE_PANE_ID", "w1:p1")];
        let payload = |event: &str| {
            let mut payload = serde_json::json!({
                "session_id": "fixture-session", "cwd": "/tmp/fixture-project",
                "hook_event_name": event,
            });
            match event {
                "UserPromptSubmit" => payload["prompt"] = LINE.into(),
                "Stop" => payload["stop_hook_active"] = false.into(),
                _ => {
                    payload["tool_name"] = "Bash".into();
                    payload["tool_input"] = serde_json::json!({"command": "ls"});
                }
            }
            payload
        };
        let run = |event: &str| kit.hook(event, &payload(event), &pane);
        assert_eq!(run("UserPromptSubmit"), "", "{event}: nothing in time");
        // Still loaded: what is owed stays owed.
        assert_eq!(run(event), "", "{event}");
        // A subagent's call shares the session and is not the turn's own.
        let mut subagent = payload("PreToolUse");
        subagent["agent_id"] = "agent-1".into();
        std::fs::remove_file(&late).unwrap();
        assert_eq!(kit.hook("PreToolUse", &subagent, &pane), "", "{event}");
        let answer: serde_json::Value = serde_json::from_str(&run(event)).unwrap();
        let given = if event == "Stop" {
            serde_json::json!({"decision": "block", "reason": "LETTER-BODY"})
        } else {
            serde_json::json!({"hookSpecificOutput": {
                "hookEventName": "PreToolUse", "additionalContext": "LETTER-BODY"}})
        };
        assert_eq!(answer, given);
        // The end that gave the letter has the agent go on: its turn works.
        let reported = || {
            let reports =
                std::fs::read_to_string(kit.log().with_extension("log.status")).unwrap();
            let last: serde_json::Value =
                serde_json::from_str(reports.lines().last().unwrap()).unwrap();
            last["turn"].clone()
        };
        assert_eq!(reported(), "working", "{event}");
        let asked = kit.asked();
        assert!(
            asked.contains(&"hook letter_confirm letter-1".to_owned()),
            "{asked:?}"
        );
        for event in [event, other] {
            assert_eq!(run(event), "", "{event}: given once");
            if event == "Stop" {
                assert_eq!(reported(), "done");
            }
        }
        assert_eq!(kit.asked(), asked, "nothing owed, nothing asked");
    }
}

/// A prompt whose hook asked in time owes its turn nothing, whatever the
/// last prompt still owed.
#[test]
fn a_prompt_that_was_asked_for_ends_what_an_earlier_one_owed() {
    let kit = Kit::answering(&loaded_hide());
    let late = kit.log().with_extension("log.late");
    std::fs::write(&late, "").unwrap();
    let pane = [("HIDE_PANE_ID", "w1:p1")];
    let prompt = |prompt: &str| {
        serde_json::json!({
            "session_id": "fixture-session", "cwd": "/tmp/fixture-project",
            "hook_event_name": "UserPromptSubmit", "prompt": prompt,
        })
    };
    kit.hook("UserPromptSubmit", &prompt(LINE), &pane);
    std::fs::remove_file(&late).unwrap();
    kit.hook("UserPromptSubmit", &prompt("please run the tests"), &pane);
    let asked = kit.asked();
    let stop = serde_json::json!({
        "session_id": "fixture-session", "cwd": "/tmp/fixture-project",
        "hook_event_name": "Stop", "stop_hook_active": false,
    });
    assert_eq!(kit.hook("Stop", &stop, &pane), "");
    assert_eq!(kit.asked(), asked);
}
