//! Grok's active hooks and retired Cursor entries, run as
//! each agent runs them: the compiled helper with the agent's documented
//! payload on stdin, its documented environment, a stand-in `hide` that
//! answers the daemon's calls and keeps the status reports. What it asserts is
//! what the agent and the core observe: the answer on stdout, and the counts
//! the core is told.

#![cfg(unix)]

#[cfg(target_os = "macos")]
use std::time::Duration;

use std::io::Write;

use serde_json::{Value, json};

use super::pre_tool::{Machine, OPENER, PANE};

const GROK: &[(&str, &str)] = &[
    ("GROK_HOOK_EVENT", "pre_tool_use"),
    ("GROK_SESSION_ID", "grok-session"),
];

#[test]
fn grok_observes_a_prompt_without_printing_or_confirming_its_answer() {
    let machine = Machine::new("letters");
    let prompt = "🦉 lead 보고: waiting";
    let run = machine.run_event(
        "grok",
        "UserPromptSubmit",
        &json!({"sessionId":"grok-session", "session_id":"grok-session", "prompt":prompt})
            .to_string(),
        Some(PANE),
        GROK,
    );
    assert!(run.status_ok, "{run:?}");
    assert!(run.stdout.is_empty(), "{run:?}");
    assert_eq!(
        machine.calls(),
        [format!(
            "hook letter_pull --prompt-digest {} --session grok-session",
            hide_agent_hooks::delivery::prompt_digest(prompt)
        )]
    );
}

#[test]
fn grok_stop_cannot_loop_even_when_confirmation_fails() {
    for mode in ["letters-once", "letters-confirm-fails"] {
        let machine = Machine::new(mode);
        for active in [false, true] {
            let run = machine.run_event(
                "grok",
                "Stop",
                &json!({"sessionId":"grok-session", "stopHookActive":active, "backgroundTasks":[]})
                    .to_string(),
                Some(PANE),
                GROK,
            );
            assert!(run.status_ok, "{run:?}");
            if active {
                assert!(run.stdout.is_empty(), "{run:?}");
            } else {
                let answer: Value = serde_json::from_str(&run.stdout).unwrap();
                assert_eq!(answer, json!({"decision":"block", "reason":"BODY-ONCE"}));
                if mode == "letters-confirm-fails" {
                    assert!(run.stderr.contains("\"code\":\"confirm\""), "{run:?}");
                }
            }
        }
        assert_eq!(
            machine.calls(),
            [
                "hook letter_pull --session grok-session --turn-end",
                "hook letter_confirm letter-1",
            ]
        );
    }
    // Neither a child stop nor a missing native identity may take the
    // parent's letters, even when the mailbox has something to return.
    let machine = Machine::new("letters");
    for payload in [
        json!({"sessionId":"child", "subagentType":"explorer"}),
        json!({}),
        json!({"sessionId":"-invalid"}),
    ] {
        let run = machine.run_event("grok", "Stop", &payload.to_string(), Some(PANE), GROK);
        assert!(run.stdout.is_empty(), "{run:?}");
    }
    assert!(machine.calls().is_empty());
}

#[test]
fn grok_diagnoses_conflicting_session_ids_at_every_intake_point() {
    for event in ["UserPromptSubmit", "PreToolUse", "Stop"] {
        let machine = Machine::new("letters");
        let payload = json!({
            "sessionId":"private-session-a", "session_id":"private-session-b",
            "prompt":"private-prompt", "toolName":"read_file", "toolInput":{},
        });
        let run = machine.run_event("grok", event, &payload.to_string(), Some(PANE), GROK);
        assert!(run.status_ok && run.stdout.is_empty(), "{event}: {run:?}");
        assert!(machine.calls().is_empty(), "{event}: {:?}", machine.calls());
        let diagnostic =
            std::fs::read_to_string(machine.records().join("delivery-diagnostics.json"))
                .unwrap_or_default();
        assert!(
            diagnostic.contains("session_conflict"),
            "{event}: {diagnostic:?} {run:?}"
        );
        assert!(!diagnostic.contains("private-"));
        assert!(!run.stderr.contains("private-"));
    }
}

fn grok_shell(machine: &Machine, command: &str) -> String {
    json!({
        "hookEventName": "pre_tool_use",
        "hook_event_name": "PreToolUse",
        "sessionId": "grok-session",
        "cwd": machine.checkout,
        "workspaceRoot": machine.checkout,
        "permissionMode": "default",
        "toolName": "run_terminal_command",
        "toolInput": { "command": command },
        "toolUseId": "t1",
        "toolInputTruncated": false,
    })
    .to_string()
}

fn cursor_shell(machine: &Machine, command: &str) -> String {
    json!({
        "conversation_id": "c1",
        "generation_id": "g1",
        "hook_event_name": "preToolUse",
        "cursor_version": "2026.10.01",
        "workspace_roots": [machine.checkout],
        "tool_name": "Shell",
        "tool_input": { "command": command, "working_directory": machine.checkout },
        "tool_use_id": "abc123",
        "cwd": machine.checkout,
    })
    .to_string()
}

const CURSOR: &[(&str, &str)] = &[("CURSOR_VERSION", "2026.10.01")];

#[test]
fn a_grok_opener_is_refused_with_the_reason_claude_code_gets_and_other_calls_run() {
    let machine = Machine::new("registered");
    let run = machine.run_event(
        "grok",
        "PreToolUse",
        &grok_shell(&machine, OPENER),
        Some(PANE),
        GROK,
    );
    assert!(run.status_ok);
    let reason = machine.reason(&run);
    assert!(
        reason.contains("browser open https://example.com/report"),
        "{reason}"
    );
    assert!(machine.guard_log().contains("\"runtime\":\"grok\""));

    let run = machine.run_event(
        "grok",
        "PreToolUse",
        &grok_shell(&machine, "cargo test"),
        Some(PANE),
        GROK,
    );
    assert!(run.status_ok);
    assert_eq!(run.stdout, "", "an ordinary call runs with no answer");
}

#[test]
fn a_grok_event_that_starts_with_byte_order_marks_is_still_read() {
    // Windows PowerShell can prefix piped UTF-8 JSON with one or two BOMs.
    let machine = Machine::new("registered");
    for marks in ["\u{feff}", "\u{feff}\u{feff}"] {
        let run = machine.run_event(
            "grok",
            "PreToolUse",
            &format!("{marks}{}", grok_shell(&machine, OPENER)),
            Some(PANE),
            GROK,
        );
        assert!(run.status_ok, "{run:?}");
        assert!(
            machine
                .reason(&run)
                .contains("browser open https://example.com/report")
        );
    }
}

#[test]
fn retired_cursor_entries_are_silent_for_openers_ordinary_and_unreadable_calls() {
    let machine = Machine::new("registered");
    for (payload, pane) in [
        (cursor_shell(&machine, OPENER), Some(PANE)),
        (cursor_shell(&machine, "npm install"), Some(PANE)),
        (cursor_shell(&machine, OPENER), None),
        (
            "open https://example.com/report but not json".to_owned(),
            Some(PANE),
        ),
        (String::new(), Some(PANE)),
        (
            format!("\u{feff}\u{feff}{}", cursor_shell(&machine, OPENER)),
            Some(PANE),
        ),
    ] {
        let run = machine.run_event("cursor", "PreToolUse", &payload, pane, CURSOR);
        assert!(run.status_ok, "{run:?}");
        assert!(run.stdout.is_empty() && run.stderr.is_empty(), "{run:?}");
    }
    assert!(machine.calls().is_empty());
    assert!(machine.guard_log().is_empty());
}

#[test]
fn retired_cursor_entries_never_ask_an_unavailable_daemon() {
    for daemon in ["unregistered", "down", "mute", "later", "slow"] {
        let machine = Machine::new(daemon);
        let run = machine.run_event(
            "cursor",
            "PreToolUse",
            &cursor_shell(&machine, OPENER),
            Some(PANE),
            CURSOR,
        );
        assert!(run.status_ok, "{daemon}: {run:?}");
        assert!(
            run.stdout.is_empty() && run.stderr.is_empty(),
            "{daemon}: {run:?}"
        );
        assert!(machine.calls().is_empty(), "{daemon}");
        assert!(machine.guard_log().is_empty(), "{daemon}");
    }
}

#[test]
#[allow(clippy::disallowed_methods)] // env_clear: the hook sees only the launch metadata the test names
fn a_retired_cursor_hook_with_a_failed_owner_handshake_stays_silent() {
    let machine = Machine::new("registered");
    for event in ["PreToolUse", "SubagentStart"] {
        let mut child = std::process::Command::new(&machine.hook)
            .args(["hook", "--runtime", "cursor", "--event", event])
            .args(["--source", "hide-guidance@2"])
            .env_clear()
            .env("PATH", &machine.home)
            .env("HIDE_PANE_ID", PANE)
            .env("HIDE_PROCESS_OWNER_JOB", "no-such-job")
            .env(hide_platform::host::HOME_VARIABLE, &machine.home)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let _ = child
            .stdin
            .take()
            .unwrap()
            .write_all(cursor_shell(&machine, OPENER).as_bytes());
        let output = child.wait_with_output().unwrap();
        assert!(output.status.success(), "{event}: {:?}", output.status);
        assert!(output.stdout.is_empty(), "{event}: {output:?}");
    }
    assert!(machine.calls().is_empty());
}

#[test]
fn inside_grok_the_claude_code_hook_and_cursors_entries_say_and_ask_nothing() {
    // Grok runs `~/.claude/settings.json` and `~/.cursor/hooks.json` beside
    // its own file; only its own hook may refuse (D-05).
    let machine = Machine::new("registered");
    let claude = json!({
        "session_id": "grok-session", "cwd": machine.checkout, "hook_event_name": "PreToolUse",
        "tool_name": "Bash", "tool_input": { "command": OPENER },
    })
    .to_string();
    let run = machine.run_event("claude-code", "PreToolUse", &claude, Some(PANE), GROK);
    assert!(
        run.status.success(),
        "Claude Code compatibility hook: {run:?}"
    );
    assert_eq!(run.stdout, "");
    for event in ["PreToolUse", "SubagentStart"] {
        let run = machine.run_event(
            "cursor",
            event,
            &cursor_shell(&machine, OPENER),
            Some(PANE),
            GROK,
        );
        assert!(run.status.success(), "{event}: {run:?}");
        assert_eq!(run.stdout, "", "{event}");
    }
    assert!(
        machine.calls().is_empty(),
        "nothing but Grok's hook asked the daemon"
    );
    let run = machine.run_event(
        "grok",
        "PreToolUse",
        &grok_shell(&machine, OPENER),
        Some(PANE),
        GROK,
    );
    assert!(machine.reason(&run).contains("browser open"));
    assert_eq!(machine.calls().len(), 1);
}

// macOS refuses a native helper before main when its file's signature cannot
// be admitted. Fixture staging must admit its private copy, not change the
// build output or let a rejected --help start count as readiness.
#[cfg(target_os = "macos")]
#[test]
fn a_private_hook_is_admitted_without_changing_an_unsigned_source() {
    let machine = Machine::new("registered");
    let source = machine.root.join("unsigned-hook");
    let original = crate::programs::hook();
    std::io::copy(
        &mut std::fs::File::open(original).unwrap(),
        &mut std::fs::File::create(&source).unwrap(),
    )
    .unwrap();
    std::fs::set_permissions(&source, std::fs::metadata(original).unwrap().permissions()).unwrap();
    let codesign = |args: &[&str]| {
        let mut command = std::process::Command::new("/usr/bin/codesign");
        command
            .args(args)
            .arg(&source)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped());
        hide_platform::process::OwnedChild::spawn(&mut command)
            .unwrap()
            .capture_until(
                std::time::Instant::now() + Duration::from_secs(60),
                64 * 1024,
            )
            .unwrap()
    };
    assert!(codesign(&["--remove-signature"]).status.success());
    crate::stand_ins::place(&source, &machine.hook);
    let run = machine.run_event("grok", "PreToolUse", "{}", Some(PANE), GROK);
    assert!(run.status.success(), "{run:?}");
    assert_eq!(run.stdout, "");
    assert_eq!(run.stderr, "");
    assert!(machine.calls().is_empty());
    assert!(!codesign(&["--verify", "--strict"]).status.success());
}

#[test]
fn a_grok_question_tool_stays_native_without_a_question_guard() {
    // Native question and plan approval tools never ask Hide's shell guards.
    for tool in ["ask_user_question", "exit_plan_mode"] {
        let machine = Machine::new("registered");
        let payload = json!({
            "hook_event_name": "PreToolUse", "sessionId": "grok-session", "toolName": tool,
            "toolInput": { "questions": [{ "question": "private-question-text" }] },
        })
        .to_string();
        let run = machine.run_event("grok", "PreToolUse", &payload, Some(PANE), GROK);
        assert!(run.status_ok, "{tool}");
        assert_eq!(run.stdout, "", "{tool}");
        // The call ran, so the hook asked for the letters due and nothing else.
        assert_eq!(
            machine.calls(),
            ["hook letter_pull --session grok-session --tool"],
            "{tool}"
        );
    }
}

/// A running Grok tool receives and confirms due letters. Retired Cursor
/// entries cannot take or confirm those letters.
#[test]
fn a_running_tool_receives_grok_letters_while_retired_cursor_takes_none() {
    let machine = Machine::new("letters");
    let run = machine.run_event(
        "grok",
        "PreToolUse",
        &grok_shell(&machine, "cargo test"),
        Some(PANE),
        GROK,
    );
    assert!(run.status_ok, "{run:?}");
    let answer: Value = serde_json::from_str(run.stdout.trim()).expect(&run.stdout);
    assert_eq!(answer["hookSpecificOutput"]["hookEventName"], "PreToolUse");
    assert!(
        answer["hookSpecificOutput"]["additionalContext"]
            .as_str()
            .unwrap()
            .contains("BODY-1")
    );
    assert!(
        answer["hookSpecificOutput"]
            .get("permissionDecision")
            .is_none()
    );
    assert_eq!(
        machine.calls(),
        [
            "hook letter_pull --session grok-session --tool",
            "hook letter_confirm letter-1"
        ]
    );

    let run = machine.run_event(
        "cursor",
        "PreToolUse",
        &cursor_shell(&machine, "npm test"),
        Some(PANE),
        CURSOR,
    );
    assert!(run.status_ok, "{run:?}");
    assert!(run.stdout.is_empty() && run.stderr.is_empty(), "{run:?}");
    assert_eq!(machine.calls().len(), 2);

    // A refused call carries no letters: they wait for one that runs.
    let run = machine.run_event(
        "grok",
        "PreToolUse",
        &grok_shell(&machine, OPENER),
        Some(PANE),
        GROK,
    );
    assert!(machine.reason(&run).contains("browser open"));
    assert_eq!(machine.calls().len(), 3, "{:?}", machine.calls());

    // Outside a pane, and without a session, nothing is asked.
    let run = machine.run_event(
        "grok",
        "PreToolUse",
        &grok_shell(&machine, "cargo test"),
        None,
        GROK,
    );
    assert_eq!(run.stdout, "");
    let run = machine.run_event("cursor", "PreToolUse", "{}", Some(PANE), CURSOR);
    assert!(run.status_ok && run.stdout.is_empty(), "{run:?}");
    assert_eq!(machine.calls().len(), 3);
}

/// `(working, done)` of every status report that carried counts, in order.
fn counts(machine: &Machine) -> Vec<(String, String)> {
    machine
        .status_reports()
        .iter()
        .filter_map(|report| {
            let counts = report.get("counts")?;
            Some((counts["working"].to_string(), counts["done"].to_string()))
        })
        .collect()
}

fn pair(working: u32, done: u32) -> (String, String) {
    (working.to_string(), done.to_string())
}

// Mission c3: a session start names the pane's session to the core before
// the first turn, so letters and the inbox reach the agent from its start on
// the core's own engine, where no Herdr integration names it.
#[test]
fn a_grok_session_start_reports_the_session_it_starts() {
    let machine = Machine::new("registered");
    let env = [
        ("GROK_HOOK_EVENT", "session_start"),
        ("GROK_SESSION_ID", "grok-session"),
    ];
    let run = machine.run_event(
        "grok",
        "SessionStart",
        r#"{"sessionId":"grok-session"}"#,
        Some(PANE),
        &env,
    );
    assert!(run.status_ok, "{run:?}");
    let reports = machine.status_reports();
    let started: Vec<_> = reports
        .iter()
        .map(|report| {
            (
                report["session"].as_str(),
                report["session_start"].as_bool(),
            )
        })
        .collect();
    assert_eq!(started, [(Some("grok-session"), Some(true))]);
}

// Issue 3182: Grok runs its session start beside the prompt it was started
// with, and on a busy machine that hook's input can come past its read. The
// pane's session then comes with the main session's prompt and turn end. A
// subagent runs the same hooks beside it, after the main turn ended too (Grok
// 1.0.116): they say nothing of the pane's session or its turn. The tasks the
// turn's end lists besides subagents are what it waits on.
#[test]
fn a_grok_main_sessions_events_name_the_session_and_its_turn_and_a_subagents_say_nothing() {
    let machine = Machine::new("registered");
    for (event, grok_event, payload) in [
        (
            "UserPromptSubmit",
            "user_prompt_submit",
            json!({"sessionId":"child", "subagentType":"general", "prompt":"look"}),
        ),
        (
            "UserPromptSubmit",
            "user_prompt_submit",
            json!({"sessionId":"grok-session", "prompt":"the brief"}),
        ),
        (
            "Stop",
            "stop",
            json!({"sessionId":"child", "subagentType":"general", "backgroundTasks":[]}),
        ),
        (
            "Stop",
            "stop",
            json!({"sessionId":"grok-session", "stopHookActive":false, "backgroundTasks":[
                {"id":"a", "type":"subagent", "status":"running"},
                {"id":"b", "type":"shell", "status":"running", "command":"sleep 30"}]}),
        ),
        (
            "UserPromptSubmit",
            "user_prompt_submit",
            json!({"sessionId":"child", "subagentType":"general", "prompt":"look on"}),
        ),
        (
            "PreToolUse",
            "pre_tool_use",
            json!({"sessionId":"child", "subagentType":"general", "toolName":"run_terminal_command",
                "toolInput":{"command":"ls"}}),
        ),
    ] {
        let env = [
            ("GROK_HOOK_EVENT", grok_event),
            ("GROK_SESSION_ID", "grok-session"),
        ];
        let run = machine.run_event("grok", event, &payload.to_string(), Some(PANE), &env);
        assert!(run.status_ok, "{event}: {run:?}");
    }
    let said: Vec<_> = machine
        .status_reports()
        .iter()
        .map(|report| {
            let word = |field: &str| report[field].as_str().map(str::to_owned);
            (word("session"), word("turn"), report["background"].as_u64())
        })
        .collect();
    let main = || Some("grok-session".to_owned());
    assert_eq!(
        said,
        [
            (main(), Some("working".to_owned()), None),
            (main(), Some("done".to_owned()), Some(1)),
        ]
    );
}

#[test]
fn grok_counts_its_subagents_and_keeps_background_ones_past_the_turn() {
    let machine = Machine::new("registered");
    let env = |event: &'static str| {
        vec![
            ("GROK_HOOK_EVENT", event),
            ("GROK_SESSION_ID", "grok-session"),
        ]
    };
    let grok = |event: &str, grok_event: &'static str, payload: &str| {
        let run = machine.run_event("grok", event, payload, Some(PANE), &env(grok_event));
        assert!(run.status_ok, "{event}");
        assert_eq!(run.stdout, "", "{event}: a passive event answers nothing");
    };
    grok(
        "SessionStart",
        "session_start",
        r#"{"sessionId":"grok-session"}"#,
    );
    grok(
        "SubagentStart",
        "subagent_start",
        r#"{"sessionId":"grok-session","subagentType":"explore"}"#,
    );
    grok(
        "SubagentStart",
        "subagent_start",
        r#"{"sessionId":"grok-session","subagentType":"general"}"#,
    );
    // Even a repeated Stop still settles the background subagent count.
    grok(
        "Stop",
        "stop",
        r#"{"sessionId":"grok-session","stopHookActive":true,"reason":"end_turn","backgroundTasks":[
            {"id":"a","type":"subagent","status":"running","agentType":"general"},
            {"id":"b","type":"shell","status":"running","command":"npm run dev"}]}"#,
    );
    // A subagent's own stop leaves the pane's count alone.
    grok(
        "Stop",
        "stop",
        r#"{"sessionId":"child","subagentType":"general","backgroundTasks":[]}"#,
    );
    // The background subagent finishes in its own session.
    grok(
        "SubagentStop",
        "subagent_stop",
        r#"{"sessionId":"child","subagentType":"general"}"#,
    );
    assert_eq!(
        counts(&machine),
        [pair(0, 0), pair(1, 0), pair(2, 0), pair(1, 0), pair(0, 1)]
    );
}

#[test]
fn retired_cursor_subagent_hooks_are_silent_and_report_no_count() {
    let machine = Machine::new("registered");
    let env = vec![("CURSOR_VERSION", "2026.10.01")];
    let start = json!({
        "conversation_id": "c1", "hook_event_name": "subagentStart", "subagent_id": "s1",
        "subagent_type": "explore", "task": "look", "parent_conversation_id": "c1",
        "tool_call_id": "t1", "is_parallel_worker": false,
    })
    .to_string();
    for _ in 0..2 {
        let run = machine.run_event("cursor", "SubagentStart", &start, Some(PANE), &env);
        assert!(run.status_ok && run.stdout.is_empty(), "{run:?}");
    }
    let stop = json!({"conversation_id": "c1", "subagent_type": "explore", "status": "completed", "loop_count": 0}).to_string();
    let run = machine.run_event("cursor", "SubagentStop", &stop, Some(PANE), &env);
    assert!(run.status_ok, "{run:?}");
    assert_eq!(run.stdout, "", "subagentStop asks for no follow-up");
    let run = machine.run_event(
        "cursor",
        "Stop",
        r#"{"conversation_id":"c1","status":"completed","loop_count":0}"#,
        Some(PANE),
        &env,
    );
    assert!(run.status_ok, "{run:?}");
    assert_eq!(run.stdout, "", "stop asks for no follow-up");
    // Old entries left before retirement cannot publish pane counts.
    assert_eq!(counts(&machine), []);
}

#[test]
fn inside_grok_one_subagent_is_counted_once_however_many_of_hides_hooks_run() {
    // Grok runs Hide's Claude Code hook, Hide's Cursor entry and Hide's own
    // Grok file for the same subagent; only the last one counts (B4).
    let machine = Machine::new("registered");
    let env = vec![
        ("GROK_HOOK_EVENT", "subagent_start"),
        ("GROK_SESSION_ID", "grok-session"),
    ];
    let payload = r#"{"sessionId":"grok-session","subagentType":"explore"}"#;
    for runtime in ["claude-code", "cursor", "grok"] {
        let run = machine.run_event(runtime, "SubagentStart", payload, Some(PANE), &env);
        assert!(run.status_ok, "{runtime}");
        assert_eq!(run.stdout, "", "{runtime}");
    }
    assert_eq!(counts(&machine), [pair(1, 0)]);
}
