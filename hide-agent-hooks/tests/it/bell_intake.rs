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

    /// [`hook`](Self::hook) in pane `w1:p1`, its input written `late`
    /// seconds after it started, as a loaded machine hands it over.
    fn hook_fed_after(&self, late: &str, event: &str, payload: &serde_json::Value) -> String {
        let mut feeder = OwnedChild::spawn(
            Command::new("/bin/sh")
                .args(["-c", "sleep \"$0\"; printf %s \"$1\"", late])
                .arg(payload.to_string())
                .stdin(Stdio::null())
                .stdout(Stdio::piped()),
        )
        .unwrap();
        let mut command = self.command(event, &[("HIDE_PANE_ID", "w1:p1")]);
        command.stdin(Stdio::from(feeder.take_stdout().unwrap()));
        let mut child = OwnedChild::spawn(&mut command).unwrap();
        finished(&mut child)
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
        let mut command = self.command(event, envs);
        let mut child = OwnedChild::spawn(&mut command).unwrap();
        let mut stdin = child.take_stdin().unwrap();
        let _held_open = match payload {
            Some(payload) => {
                stdin.write_all(payload.to_string().as_bytes()).unwrap();
                drop(stdin);
                None
            }
            None => Some(stdin),
        };
        finished(&mut child)
    }

    /// The hook for `event`, its input a pipe, with `envs` and none of this
    /// process's own panes.
    fn command(&self, event: &str, envs: &[(&str, &str)]) -> Command {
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
        command
    }
}

/// The stdout of a hook that ended well within its bound.
fn finished(child: &mut OwnedChild) -> String {
    let output = child
        .capture_until(Instant::now() + Duration::from_secs(10), 64 * 1024)
        .expect("the hook ends within its bound");
    assert!(output.status.success());
    String::from_utf8(output.stdout).unwrap()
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

/// What the prompt hook printed stays on record on the pane's machine, where
/// its node finds it (`owed::owed`), whenever the confirmation did not come
/// back: refused for whatever reason, or never answered, also when the hook's
/// input came so late that the outer hook ends it before the confirmation's
/// own deadline. One that was confirmed leaves nothing, and neither does a
/// hook whose pull was refused, which printed nothing.
#[test]
fn a_printed_letter_stays_on_record_until_the_core_confirms_it() {
    let confirmed = r#"echo '{"ok":true,"result":{"confirmed":["letter-1"]}}'"#;
    let refused = |reason: &str| format!(r#"echo '{{"ok":false,"reason":"{reason}"}}'"#);
    let bundle =
        r#"echo '{"ok":true,"result":{"context":"LETTER-BODY","ids":["letter-1"],"remaining":0}}'"#;
    let never = "exec sleep 5";
    let cases = [
        (bundle.to_owned(), confirmed.to_owned(), "0", true, false),
        (bundle.to_owned(), refused("capacity"), "0", true, true),
        (
            bundle.to_owned(),
            refused("delivery_unavailable"),
            "0",
            true,
            true,
        ),
        (
            bundle.to_owned(),
            refused("delivery_timeout"),
            "0",
            true,
            true,
        ),
        (
            bundle.to_owned(),
            refused("request_timeout"),
            "0",
            true,
            true,
        ),
        (bundle.to_owned(), never.to_owned(), "0", true, true),
        (bundle.to_owned(), never.to_owned(), "0.35", true, true),
        (
            refused("delivery_timeout"),
            confirmed.to_owned(),
            "0",
            false,
            false,
        ),
    ];
    // Each case is its own hook and daemon, most of it waiting.
    std::thread::scope(|scope| {
        for (pull, confirm, late, prints, kept) in cases {
            scope.spawn(move || {
                let case = format!("{pull} / {confirm} / {late}");
                let kit = Kit::answering(&format!(
                    r#"#!/bin/sh
echo "$@" >> "$FAKE_HIDE_LOG"
case "$*" in
  "hook letter_pull "*) {pull} ;;
  "hook letter_confirm "*) {confirm} ;;
  *) echo '{{"ok":false,"reason":"unexpected"}}' ;;
esac
"#
                ));
                let payload = serde_json::json!({
                    "session_id": "fixture-session", "cwd": "/tmp/fixture-project",
                    "hook_event_name": "UserPromptSubmit", "prompt": LINE,
                });
                let stdout = kit.hook_fed_after(late, "UserPromptSubmit", &payload);
                assert_eq!(stdout.contains("LETTER-BODY"), prints, "{case}: {stdout}");
                let folder = kit.daemon.records().join("owed-confirmations");
                let expected = kept.then(|| hide_agent_hooks::owed::Owed {
                    session: "fixture-session".to_owned(),
                    ids: vec!["letter-1".to_owned()],
                });
                assert_eq!(
                    hide_agent_hooks::owed::owed(&folder, "w1:p1"),
                    expected,
                    "{case}"
                );
            });
        }
    });
}
