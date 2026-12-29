//! `hide-agent-hooks <pi|omp> <operation>`, what Hide's Pi and omp extension
//! asks (PRD pi-omp-extension B3, B10): the compiled helper beside a stand-in
//! `hide` that records every call, run with the JSON the script sends.

#![cfg(unix)]

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::{Value, json};

use crate::stand_in_daemon::StandInDaemon;
use crate::{programs, stand_ins};

pub(super) const PANE: &str = "w1:p1";

/// Who runs the helper: the agent of a pane Hide manages, a Hide Bot seat's
/// agent, which names no pane but carries the seat's reference (ADR 0068),
/// an agent's shared background process for one of its conversations (ADR
/// 0009), or an agent outside all three.
#[derive(Clone, Copy)]
pub(super) enum Who {
    Pane,
    Seat,
    /// The conversation, from the agent's shared process.
    Conversation(&'static str),
    /// The conversation, from the chat in front of the pane.
    Chat(&'static str),
    Outside,
}

impl From<bool> for Who {
    fn from(in_pane: bool) -> Self {
        if in_pane { Self::Pane } else { Self::Outside }
    }
}

/// The `hide` the helper runs (a letter's confirmation) and the stand-in
/// daemon's answers to the helper's own requests: records each call beside
/// the test's HOME and answers as Hide does for this pane.
const FAKE_HIDE: &str = r#"#!/bin/sh
echo "$@" >> "${HOME%/*}/hide-calls"
echo "${HIDE_SESSION-} ${HIDE_PANE_ID-}" >> "${HOME%/*}/hide-callers"
case "$1 $2" in
  "hook letter_pull")
    plan=$(cat "${HOME%/*}/plan" 2>/dev/null)
    letter=$(cat "${HOME%/*}/letter" 2>/dev/null)
    printf '{"ok":true,"result":{"context":"LETTER-FOR-THIS-PANE","ids":["%s"],"remaining":0%s}}\n' "${letter:-letter-1}" "${plan:+,\"plan_context\":$plan}" ;;
  "hook letter_confirm") printf '{"ok":true,"result":{"confirmed":["%s"]}}\n' "$3" ;;
  "workspace bootstrap")
    case "${HIDE_SESSION-none}" in
      none) printf '{"ok":true,"result":{"pane_id":"%s"}}\n' "${HIDE_PANE_ID-}" ;;
      shown*) echo '{"ok":true,"result":{"pane_id":"w1:p7"}}' ;;
      opening*) echo '{"ok":false,"reason":"pane_opening"}'; exit 2 ;;
      *) echo '{"ok":true,"result":{"pane_id":null}}' ;;
    esac ;;
  "hook status")
    { cat; echo; } >> "${HOME%/*}/status"
    if [ -f "${HOME%/*}/status-down" ]; then echo '{"ok":false,"reason":"hide_unavailable"}'; exit 2; fi
    echo '{"ok":true,"result":{"recorded":true}}' ;;
  "hook memory")
    cat > "${HOME%/*}/memory-prompt-$4"
    global=''
    if [ -f "${HOME%/*}/global" ] && [ "$4" = SessionStart ]; then global=',"global":"GLOBAL\n"'; fi
    if [ -f "${HOME%/*}/memory-off" ]; then
      printf '%s\n' "{\"type\":\"workspace_result\",\"ok\":true,\"result\":{\"context\":null,\"outcome\":\"disabled\"$global}}"
    else
      printf '%s\n' "{\"type\":\"workspace_result\",\"ok\":true,\"result\":{\"context\":\"MEMORY-$4\\n\",\"outcome\":\"provided\",\"count\":1$global}}"
    fi ;;
  *) exit 1 ;;
esac
"#;

pub(super) struct Machine {
    daemon: StandInDaemon,
    _dir: tempfile::TempDir,
    pub(super) home: PathBuf,
    pub(super) helper: PathBuf,
}

impl Machine {
    pub(super) fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = hide_platform::fs::identity::canonical(dir.path()).unwrap();
        let home = root.join("home");
        let bin = root.join("bin");
        std::fs::create_dir_all(&home).unwrap();
        std::fs::create_dir_all(&bin).unwrap();
        let helper = bin.join("hide-agent-hooks");
        stand_ins::place(programs::hook(), &helper);
        // The stand-in finds its record from HOME, which the helper hands on.
        stand_ins::program(&bin.join("hide"), FAKE_HIDE);
        // The guardrails policy the core writes at its start: no protection on.
        let policy = home.join(".hide/agent-hooks/guardrails.json");
        std::fs::create_dir_all(policy.parent().unwrap()).unwrap();
        std::fs::write(policy, r#"{"version":1,"projects":[]}"#).unwrap();
        let daemon = StandInDaemon::serve(&bin.join("hide"), &[("HOME", home.clone().into())]);
        Self {
            daemon,
            _dir: dir,
            home,
            helper,
        }
    }

    /// A project whose files named `path` no agent reads or writes.
    pub(super) fn guarded_project(&self, path: &str) -> PathBuf {
        let project = self.home.join("project");
        std::fs::create_dir_all(project.join(".git")).unwrap();
        std::fs::write(project.join(".git/HEAD"), "ref: refs/heads/topic\n").unwrap();
        std::fs::write(
            self.home.join(".hide/agent-hooks/guardrails.json"),
            json!({"version": 1, "projects": [{"root": project, "base": null, "rules": {
                "worktree_folder": false, "base_branch": false, "agent_merge": false,
                "git_commands": false, "files": true, "paths": [path]}}]})
            .to_string(),
        )
        .unwrap();
        project
    }

    /// The state folder of the daemon this machine stands in for, which a
    /// script's route names.
    pub(super) fn state(&self) -> &Path {
        self.daemon.state()
    }

    /// The hooks' records folder of the daemon this machine stands in for.
    pub(super) fn records(&self) -> PathBuf {
        self.daemon.records()
    }

    /// Hide is closed from here on: no request finds a daemon.
    pub(super) fn close_hide(&self) {
        self.daemon.withdraw();
    }

    /// Runs omp's script's `operation`, which names this build's version as
    /// the extension does.
    fn run(&self, operation: &str, input: &Value, who: impl Into<Who>) -> Value {
        let mut input = input.clone();
        input["version"] = json!(hide_agent_hooks::pi_extension::VERSION);
        self.run_as("omp", operation, &input, who)
    }

    pub(super) fn run_as(
        &self,
        agent: &str,
        operation: &str,
        input: &Value,
        who: impl Into<Who>,
    ) -> Value {
        self.run_bytes_as(agent, operation, input.to_string().as_bytes(), who)
    }

    fn run_bytes(&self, operation: &str, input: &[u8], who: impl Into<Who>) -> Value {
        self.run_bytes_as("omp", operation, input, who)
    }

    fn run_bytes_as(
        &self,
        agent: &str,
        operation: &str,
        input: &[u8],
        who: impl Into<Who>,
    ) -> Value {
        let output = self.run_command(
            Command::new(&self.helper).args([agent, operation]),
            input,
            who,
        );
        serde_json::from_slice(&output).unwrap()
    }

    fn run_command(&self, command: &mut Command, input: &[u8], who: impl Into<Who>) -> Vec<u8> {
        // Said by a test alone: these tests may themselves run in such a shell.
        if !command.get_envs().any(|(name, _)| name == "GJCCODE") {
            command.env_remove("GJCCODE");
        }
        command
            .env(hide_platform::host::HOME_VARIABLE, &self.home)
            .env("PATH", "/usr/bin:/bin")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        for (key, _) in std::env::vars_os() {
            let name = key.to_string_lossy();
            if ["HERDR_", "HIDE_", "HCOORD_", "CURSOR_", "OPENCODE", "GROK_"]
                .iter()
                .any(|prefix| name.starts_with(prefix))
            {
                command.env_remove(key);
            }
        }
        self.daemon.route(command);
        match who.into() {
            Who::Pane => {
                command.env("HIDE_PANE_ID", PANE);
            }
            // The reference itself is the daemon's to read: a missing one
            // sends the request to the daemon of the route, as a pane's does.
            Who::Seat => {
                command.env("HIDE_CAP_REF", "/state/pane-capabilities/seat.json");
            }
            Who::Conversation(conversation) => {
                command.env("HIDE_SESSION", conversation);
            }
            Who::Chat(conversation) => {
                command
                    .env("HIDE_PANE_ID", PANE)
                    .env("HIDE_SESSION", conversation);
            }
            Who::Outside => {}
        }
        // Every operation ends within its own deadline, which is what bounds this wait.
        let mut child = hide_platform::process::OwnedChild::spawn(command).unwrap();
        let mut stdin = child.take_stdin().unwrap();
        stdin.write_all(input).unwrap();
        drop(stdin);
        let output = child
            .capture_until(
                std::time::Instant::now() + std::time::Duration::from_secs(10),
                64 * 1024,
            )
            .unwrap();
        assert!(output.status.success(), "helper exits 0");
        output.stdout
    }

    pub(super) fn calls(&self) -> Vec<String> {
        self.lines("hide-calls")
    }

    /// Who asked each time: the conversation it named and the pane.
    pub(super) fn callers(&self) -> Vec<String> {
        self.lines("hide-callers")
    }

    fn lines(&self, name: &str) -> Vec<String> {
        std::fs::read_to_string(self.home.parent().unwrap().join(name))
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect()
    }
}

#[test]
fn a_prompt_takes_the_panes_letters_for_this_session_and_confirms_nothing() {
    let machine = Machine::new();
    let answer = machine.run(
        "prompt",
        &json!({"session_id": "ses_root", "native_session": "ses_root", "prompt": "Fix it",
            "cwd": machine.home, "first": true}),
        true,
    );
    assert_eq!(answer["letters"], json!(["letter-1"]));
    // The first prompt carries the index and the cards its words match.
    assert_eq!(
        answer["context"],
        json!("MEMORY-SessionStart\nMEMORY-UserPromptSubmit\nLETTER-FOR-THIS-PANE")
    );
    // Memory and the letters are asked at once.
    let mut calls = machine.calls();
    calls.sort();
    // The pull names the prompt, by which the core knows a bell's.
    let pull = format!(
        "hook letter_pull --prompt-digest {} --session ses_root",
        hide_agent_hooks::delivery::prompt_digest("Fix it")
    );
    assert_eq!(
        calls,
        [
            pull.as_str(),
            "hook memory --event SessionStart --runtime omp --session ses_root",
            "hook memory --event UserPromptSubmit --runtime omp --session ses_root",
        ]
    );
}

/// PRD memory-self-improve B1, B2: the session's first prompt carries the
/// Hide global instruction, before Memory and whether or not Memory is on,
/// and a later prompt does not carry it again.
#[test]
fn the_first_prompt_carries_the_global_instruction_once_with_memory_on_or_off() {
    let machine = Machine::new();
    let shared = machine.home.parent().unwrap();
    std::fs::write(shared.join("global"), "").unwrap();
    let prompt = |first: bool| {
        machine.run(
            "prompt",
            &json!({"session_id": "ses_root", "native_session": "ses_root", "prompt": "Fix it",
                "cwd": machine.home, "first": first}),
            true,
        )["context"]
            .clone()
    };
    assert_eq!(
        prompt(true),
        json!("GLOBAL\nMEMORY-SessionStart\nMEMORY-UserPromptSubmit\nLETTER-FOR-THIS-PANE")
    );
    // The start guidance arrived before the session-start capsule did: the
    // next prompt still asking for that capsule carries it.
    let answer = machine.run(
        "prompt",
        &json!({"session_id": "ses_root", "native_session": "ses_root", "prompt": "Fix it",
            "cwd": machine.home, "first": false, "memory_first": true}),
        true,
    );
    assert!(
        answer["context"]
            .as_str()
            .unwrap()
            .starts_with("GLOBAL\nMEMORY-SessionStart")
    );
    std::fs::write(shared.join("memory-off"), "").unwrap();
    assert_eq!(prompt(true), json!("GLOBAL\nLETTER-FOR-THIS-PANE"));
    assert_eq!(prompt(false), json!("LETTER-FOR-THIS-PANE"));
}

/// ADR 0068: a Hide Bot seat's Pi or omp gets what a pane's gets at its
/// first prompt, the global instruction and Memory, a start text without the
/// pane's own lines, and is held by the opener
/// guard, but asks for no letter at a prompt or a tool: its thread's next
/// turn carries them, so none reaches it twice.
#[test]
fn a_hide_bot_seat_gets_a_panes_answers_but_takes_no_letter_for_pi_and_omp() {
    let version = hide_agent_hooks::pi_extension::VERSION;
    for agent in ["pi", "omp"] {
        let machine = Machine::new();
        std::fs::write(machine.home.parent().unwrap().join("global"), "").unwrap();
        let answer = machine.run_as(
            agent,
            "prompt",
            &json!({"session_id": "ses_root", "native_session": "ses_root", "prompt": "Fix it",
                "cwd": machine.home, "first": true, "version": version}),
            Who::Seat,
        );
        assert_eq!(
            answer["context"],
            json!("GLOBAL\nMEMORY-SessionStart\nMEMORY-UserPromptSubmit\n"),
            "{agent}"
        );
        assert_eq!(answer["letters"], json!([]), "{agent}");
        // Its start text is a pane's less the pane's own lines.
        let start = machine.run_as(
            agent,
            "start",
            &json!({"cwd": machine.home, "version": version}),
            Who::Seat,
        );
        assert_eq!(
            start["context"],
            json!(hide_agent_hooks::runtime::SEAT_START_CONTEXT),
            "{agent}"
        );
        let answer = machine.run_as(
            agent,
            "letters",
            &json!({"session_id": "ses_root", "version": version}),
            Who::Seat,
        );
        assert_eq!(answer, json!({"context": "", "letters": []}), "{agent}");
        let answer = machine.run_as(
            agent,
            "tool",
            &json!({"session_id": "ses_root", "tool": "bash", "command": "xdg-open out/shot.png",
                "cwd": machine.home, "version": version}),
            Who::Seat,
        );
        let reason = answer["deny"]
            .as_str()
            .unwrap_or_else(|| panic!("{agent}: {answer}"));
        assert!(
            reason.contains("file open out/shot.png"),
            "{agent}: {reason}"
        );
        let mut calls = machine.calls();
        calls.sort();
        assert_eq!(
            calls,
            [
                format!("hook memory --event SessionStart --runtime {agent} --session ses_root"),
                format!(
                    "hook memory --event UserPromptSubmit --runtime {agent} --session ses_root"
                ),
                "workspace bootstrap".to_owned(),
            ],
            "{agent}"
        );
    }
}

#[test]
fn confirm_confirms_exactly_the_letters_the_plugin_saw_stored() {
    let machine = Machine::new();
    let answer = machine.run("confirm", &json!({"letters": ["letter-1"]}), true);
    assert_eq!(answer["confirmed"], json!(["letter-1"]));
    assert_eq!(machine.calls(), ["hook letter_confirm letter-1"]);
    // Nothing to confirm asks nothing.
    let machine = Machine::new();
    assert_eq!(
        machine.run("confirm", &json!({"letters": []}), true),
        json!({})
    );
    // An id that would read as an option, or more than one bundle's letters,
    // asks nothing.
    let past_a_bundle: Vec<String> = (0..=hide_agent_hooks::delivery::BUNDLE_LETTERS)
        .map(|n| format!("letter-{n}"))
        .collect();
    for letters in [json!(["--hook"]), json!(past_a_bundle)] {
        assert_eq!(
            machine.run("confirm", &json!({ "letters": letters }), true),
            json!({})
        );
    }
    assert!(machine.calls().is_empty());
}

#[test]
fn a_result_handed_to_the_system_opener_is_refused_for_pi_and_omp() {
    for (agent, shell) in [("pi", "bash"), ("omp", "bash")] {
        let machine = Machine::new();
        let answer = machine.run_as(
            agent,
            "tool",
            &json!({"session_id": "ses_root", "tool": shell,
                    "command": "xdg-open out/shot.png", "cwd": machine.home,
                    "version": hide_agent_hooks::pi_extension::VERSION}),
            true,
        );
        let reason = answer["deny"]
            .as_str()
            .unwrap_or_else(|| panic!("{agent} {shell}: {answer}"));
        let hide = machine.helper.with_file_name("hide");
        assert!(
            reason.contains(&format!("{} file open out/shot.png", hide.display())),
            "{reason}"
        );
        assert_eq!(machine.calls(), ["workspace bootstrap"]);
        let log = std::fs::read_to_string(machine.records().join("spawn-guard.log")).unwrap();
        assert!(log.contains(&format!("\"runtime\":\"{agent}\"")), "{log}");
        assert!(!log.contains("shot.png"), "a path is never logged: {log}");

        // Outside a pane the call runs, and asks nothing.
        let machine = Machine::new();
        let answer = machine.run_as(
            agent,
            "tool",
            &json!({"session_id": "ses_root", "tool": shell, "command": "xdg-open out/shot.png",
                    "version": hide_agent_hooks::pi_extension::VERSION}),
            false,
        );
        assert_eq!(answer, json!({}));
        assert!(machine.calls().is_empty());
    }
}

#[test]
fn a_file_tool_on_a_protected_path_is_refused_for_pi_and_omp() {
    let machine = Machine::new();
    let project = machine.guarded_project(".env");
    let env = project.join(".env");
    for (agent, tool, args) in [
        ("pi", "write", json!({"path": env})),
        ("pi", "edit", json!({"path": env})),
        ("omp", "write", json!({"path": env})),
    ] {
        let answer = machine.run_as(
            agent,
            "tool",
            &json!({"session_id": "ses_root", "tool": tool, "args": args, "cwd": project,
                    "version": hide_agent_hooks::pi_extension::VERSION}),
            true,
        );
        let reason = answer["deny"]
            .as_str()
            .unwrap_or_else(|| panic!("{agent}: {answer}"));
        assert!(
            reason.contains("\"Guard files\" protection is on"),
            "{reason}"
        );
    }
    let answer = machine.run(
        "tool",
        &json!({"session_id": "ses_root", "tool": "write",
                "args": {"path": project.join("README.md")}, "cwd": project}),
        true,
    );
    assert!(answer["deny"].is_null(), "{answer}");
    // The answer says where the pane's plan is kept, for a session that no
    // prompt told, such as a print run in the pane.
    let record = answer["plan_record"].as_str().unwrap();
    assert!(record.ends_with("w1_p1.json"), "{record}");
    assert!(machine.calls().is_empty(), "no protection asks the daemon");
}

/// gjc 0.24.1 hands its shells the pane's variables with `GJCCODE=1`. A Pi, an
/// omp or a gjc started there, whatever version of its script it runs, is not
/// the pane's agent: nothing of it is reported and no letter or context comes
/// to it, while a protected file stays refused.
#[test]
fn an_agent_started_in_a_gjc_shell_speaks_for_no_pane_and_is_still_guarded() {
    for agent in ["pi", "omp", "gjc"] {
        for who in [Who::Pane, Who::Seat] {
            let machine = Machine::new();
            let project = machine.guarded_project(".env");
            let version = match agent {
                "gjc" => hide_agent_hooks::pi_extension::GJC_VERSION,
                _ => hide_agent_hooks::pi_extension::VERSION,
            };
            let run = |operation: &str, mut input: Value| {
                input["version"] = json!(version);
                input["session_id"] = json!("/s/inner.jsonl");
                let output = machine.run_command(
                    Command::new(&machine.helper)
                        .args([agent, operation])
                        .env("GJCCODE", "1"),
                    input.to_string().as_bytes(),
                    who,
                );
                output
            };
            // No output is no answer, which each script goes on without.
            for (operation, input) in [
                ("session", json!({})),
                ("start", json!({"cwd": project})),
                ("turn", json!({"turn": "working"})),
                ("subagents", json!({"working": 1, "done": 0, "running": []})),
                ("letters", json!({})),
                (
                    "prompt",
                    json!({"prompt": "x", "first": true, "memory_first": true, "cwd": project}),
                ),
            ] {
                assert_eq!(run(operation, input), b"", "{agent}: {operation}");
            }
            assert!(machine.calls().is_empty(), "{agent}: {:?}", machine.calls());

            let refused: Value = serde_json::from_slice(&run(
                "tool",
                json!({"tool": "write", "args": {"path": project.join(".env")},
                "cwd": project}),
            ))
            .unwrap();
            assert!(
                refused["deny"]
                    .as_str()
                    .is_some_and(|why| why.contains("Guard files")),
                "{agent}: {refused}"
            );
        }
    }
}

/// Pi and omp name a session by its file for letters and by its own id for
/// everything else. The core knows it by the id, so a record kept under the
/// file was another session's to the `hide task` that rewrote it, and a plan
/// put up in the middle of a turn was not seen (real Pi and omp, 2026-12-27).
#[test]
fn the_pane_plan_record_is_kept_and_read_by_the_sessions_own_id() {
    for agent in ["pi", "omp"] {
        let machine = Machine::new();
        let version = hide_agent_hooks::pi_extension::VERSION;
        let plan = json!({"mission": null, "conductor": null, "plan": {"review": "proposed",
            "current": null, "next": null, "done": 0, "total": 1, "finished": false,
            "updated_at_unix_ms": 0}});
        std::fs::write(
            machine.home.parent().unwrap().join("plan"),
            plan.to_string(),
        )
        .unwrap();
        let prompt = machine.run_as(
            agent,
            "prompt",
            &json!({"session_id": "/sessions/one.jsonl", "native_session": "one",
                "prompt": "Go on", "version": version}),
            true,
        );
        let record = std::fs::read(prompt["plan_record"].as_str().unwrap()).unwrap();
        let record: Value = serde_json::from_slice(&record).unwrap();
        assert_eq!(record["session"], "one", "{agent}");
        for (session, refused) in [("one", true), ("two", false)] {
            let answer = machine.run_as(
                agent,
                "tool",
                &json!({"native_session": session, "tool": "write", "args": {"path": "a.txt"},
                    "cwd": machine.home, "version": version}),
                true,
            );
            assert_eq!(
                answer["deny"].is_string(),
                refused,
                "{agent} {session}: {answer}"
            );
        }
    }
}

#[test]
fn outside_a_pane_or_with_unreadable_input_the_helper_answers_nothing_and_asks_nothing() {
    let machine = Machine::new();
    assert_eq!(
        machine.run(
            "tool",
            &json!({"session_id": "ses_root", "tool": "question"}),
            false
        ),
        json!({})
    );
    assert_eq!(
        machine.run("subagents", &json!({"working": 1, "done": 0}), false),
        json!({})
    );
    assert_eq!(machine.run_bytes("prompt", b"not json", true), json!({}));
    assert_eq!(machine.run("unknown", &json!({}), true), json!({}));
    assert!(machine.calls().is_empty());
}

/// The extension's counts and its session's turn reach the core through the
/// status report request, kept in the pane's record under the session the
/// extension names; a report the core does not take is recorded (PRD
/// engine-bundle-1 D-7, D-10).
#[test]
fn counts_and_turns_are_stored_under_the_session_and_reported_to_the_core() {
    let machine = Machine::new();
    let root = machine.home.parent().unwrap().to_path_buf();
    let reports = || -> Vec<Value> {
        std::fs::read_to_string(root.join("status"))
            .unwrap_or_default()
            .lines()
            .filter(|line| !line.is_empty())
            .map(|line| serde_json::from_str(line).unwrap())
            .collect()
    };
    let explore = json!({"id": "ses_child", "kind": "explore", "task": "Explore the parser",
        "started_unix_ms": 1_791_374_410_000_u64});
    let answer = machine.run(
        "subagents",
        &json!({"session_id": "ses_root", "working": 2, "done": 1, "running": [explore.clone()]}),
        true,
    );
    assert_eq!(answer, json!({"reported": true}));
    // The subagent the extension names is kept as an entry, the other as a count.
    let stored: Value =
        serde_json::from_slice(&std::fs::read(machine.records().join("panes/w1_p1.json")).unwrap())
            .unwrap();
    assert_eq!(
        stored,
        json!({"sessions": [{"working": 1, "done": 1, "version": hide_agent_hooks::HOOK_VERSION,
            "agent": "omp", "session": "ses_root", "running": [explore.clone()]}]})
    );
    let answer = machine.run(
        "turn",
        &json!({"session_id": "ses_root", "turn": "waiting", "tells_cover": true}),
        true,
    );
    assert_eq!(answer, json!({"reported": true}));
    // A script too old to be answered, of a newer Hide or that names no
    // version: its turns are not taken, so the pane can no longer say what
    // covers its prompt, and Settings and `doctor` say why.
    let unanswered = [
        json!(hide_agent_hooks::pi_extension::OLDEST_ANSWERED - 1),
        json!(hide_agent_hooks::pi_extension::VERSION + 1),
        Value::Null,
    ];
    for version in &unanswered {
        let answer = machine.run_as(
            "omp",
            "turn",
            &json!({"session_id": "ses_root", "turn": "waiting", "tells_cover": true,
                "version": version}),
            true,
        );
        assert_eq!(answer, json!({}), "{version}");
        let failure = hide_agent_hooks::report::last_failure_at(&machine.records())
            .unwrap()
            .unwrap();
        assert!(
            failure.error.contains("start the agent again"),
            "{version}: {}",
            failure.error
        );
    }
    let untold = json!({"runtime": "omp", "version": hide_agent_hooks::HOOK_VERSION,
        "session": "ses_root", "session_start": false, "tells_cover": false});
    let mut expected = vec![
        json!({"runtime": "omp", "version": hide_agent_hooks::HOOK_VERSION,
            "session": "ses_root", "counts": {"working": 2, "done": 1},
            "subagents": [explore.clone()], "session_start": false}),
        json!({"runtime": "omp", "version": hide_agent_hooks::HOOK_VERSION,
            "session": "ses_root", "turn": "waiting", "counts": {"working": 2, "done": 1},
            "subagents": [explore.clone()], "session_start": false, "tells_cover": true}),
    ];
    expected.extend(std::iter::repeat_n(untold, unanswered.len()));
    assert_eq!(reports(), expected);

    std::fs::write(root.join("status-down"), "").unwrap();
    let answer = machine.run(
        "subagents",
        &json!({"session_id": "ses_root", "working": 0, "done": 3}),
        true,
    );
    assert_eq!(answer, json!({"reported": false}));
    let failure = hide_agent_hooks::report::last_failure_at(&machine.records())
        .expect("records read")
        .expect("the failed report is recorded");
    assert_eq!(
        (
            failure.pane_id.as_str(),
            failure.agent.as_str(),
            failure.event.as_str()
        ),
        (PANE, "omp", "subagent count")
    );
}

#[test]
fn start_answers_hides_session_guidance() {
    let machine = Machine::new();
    let answer = machine.run("start", &json!({"cwd": machine.home}), true);
    let context = answer["context"].as_str().unwrap();
    assert!(
        context.starts_with(hide_agent_hooks::START_CONTEXT),
        "{context}"
    );
}

/// Pi's and omp's extension asks the core for Memory through `hide`: the
/// session-start index while the extension still wants one and then the
/// prompt's cards, with the prompt on stdin, for the host's own session id,
/// and nothing for an id that would read as an option; the letters ride
/// either way, and only an index the core answered is the session start.
#[test]
fn pi_and_omp_prompts_ask_the_core_for_memory_and_still_carry_letters() {
    let machine = Machine::new();
    let project = machine.home.parent().unwrap().join("project");
    std::fs::create_dir_all(&project).unwrap();
    let version = hide_agent_hooks::pi_extension::VERSION;
    let memory_calls = || {
        machine
            .calls()
            .into_iter()
            .filter(|call| call.starts_with("hook memory "))
            .collect::<Vec<_>>()
    };
    for agent in ["pi", "omp"] {
        let file = format!("/sessions/-work-/2026-10-09T00-00-00-000Z_{agent}.jsonl");
        let id = format!("01a11d1d-{agent}");
        let asked = |memory_first: bool| {
            machine.run_as(
                agent,
                "prompt",
                &json!({"session_id": file, "native_session": id, "prompt": "Fix it",
                    "cwd": project, "first": true, "memory_first": memory_first,
                    "version": version}),
                true,
            )
        };

        let answer = asked(true);
        assert_eq!(answer["memory_start"], json!(true), "{agent}");
        assert_eq!(answer["letters"], json!(["letter-1"]), "{agent}");
        assert_eq!(
            answer["context"],
            json!("MEMORY-SessionStart\nMEMORY-UserPromptSubmit\nLETTER-FOR-THIS-PANE"),
            "{agent}"
        );
        assert_eq!(
            memory_calls()[memory_calls().len() - 2..],
            [
                format!("hook memory --event SessionStart --runtime {agent} --session {id}"),
                format!("hook memory --event UserPromptSubmit --runtime {agent} --session {id}"),
            ]
        );

        let before = memory_calls().len();
        let answer = asked(false);
        assert_eq!(answer["memory_start"], json!(false), "{agent}");
        assert_eq!(
            memory_calls()[before..],
            [format!(
                "hook memory --event UserPromptSubmit --runtime {agent} --session {id}"
            )]
        );
        let prompt = |event: &str| {
            std::fs::read_to_string(
                machine
                    .home
                    .parent()
                    .unwrap()
                    .join(format!("memory-prompt-{event}")),
            )
            .unwrap()
        };
        // The index is asked with no prompt; the prompt's cards with it.
        assert_eq!(prompt("SessionStart"), "");
        assert_eq!(prompt("UserPromptSubmit"), "Fix it");

        // An id that would read as an option is no session: no Memory, the
        // letters still ride.
        let before = memory_calls().len();
        let answer = machine.run_as(
            agent,
            "prompt",
            &json!({"session_id": file, "native_session": "-x", "prompt": "Fix it", "cwd": project,
                "first": true, "memory_first": true, "version": version}),
            true,
        );
        assert_eq!(answer["memory_start"], json!(false), "{agent}");
        assert_eq!(answer["letters"], json!(["letter-1"]), "{agent}");
        assert_eq!(memory_calls().len(), before, "{agent}");
    }

    // With Memory off no index is answered, so the extension asks again.
    std::fs::write(machine.home.parent().unwrap().join("memory-off"), "").unwrap();
    let answer = machine.run_as(
        "pi",
        "prompt",
        &json!({"session_id": "/sessions/-work-/off.jsonl", "native_session": "01a11d1d-off",
            "prompt": "Fix it", "cwd": project, "first": true, "memory_first": true, "version": version}),
        true,
    );
    assert_eq!(answer["memory_start"], json!(false));
    assert_eq!(answer["context"], json!("LETTER-FOR-THIS-PANE"));
}
