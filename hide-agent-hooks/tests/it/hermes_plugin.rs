//! Hide's plugin for Hermes as the kit writes it, on every system: its
//! callbacks run in Python by `tests/hermes-plugin/test_*.py` against a
//! stand-in helper, with the failures a helper can have, and the real
//! helper's answers for a conversation of the account's shared gateway.
//!
//! Python is required, not optional: the plugin is Python and a run without
//! it proves nothing about it, so a missing one fails here.

use std::path::{Path, PathBuf};
use std::process::Command;

use hide_agent_hooks::hermes_plugin::PLUGIN;

fn crate_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// The Python this machine runs, by its own path. Windows answers `python3`
/// with a stub that opens its store when none is installed.
fn python() -> String {
    ["python3", "python"]
        .into_iter()
        .find_map(|name| {
            let output = Command::new(name)
                .args(["-c", "import sys; print(sys.executable)"])
                .output()
                .ok()?;
            let path = String::from_utf8(output.stdout).ok()?.trim().to_owned();
            (output.status.success() && !path.is_empty()).then_some(path)
        })
        .expect("Python runs Hide's Hermes plugin test; install Python 3.11 or later")
}

/// A program at `helper` that runs the stand-in beside it.
fn stand_in(helper: &Path, python: &str) {
    let script = helper.with_file_name("stand_in.py");
    std::fs::copy(crate_dir().join("tests/hermes-plugin/stand_in.py"), &script).unwrap();
    #[cfg(unix)]
    crate::stand_ins::program(
        helper,
        // The store keeps one file per body, so the body names no test's folder.
        &format!("#!/bin/sh\nexec '{python}' \"${{0%/*}}/stand_in.py\" \"$@\"\n"),
    );
    #[cfg(windows)]
    std::fs::write(
        helper,
        format!("@\"{python}\" \"{}\" %*\r\n", script.display()),
    )
    .unwrap();
}

#[test]
fn the_plugin_gives_each_conversation_its_own_and_no_failure_of_hides_reaches_hermes() {
    run_in_python("test_plugin.py");
}

#[test]
fn the_plugin_tells_every_answered_model_call_until_it_is_written() {
    run_in_python("test_spending.py");
}

/// Runs a test file of `tests/hermes-plugin` against the plugin as the kit
/// installs it, in a home and with a stand-in helper of its own.
fn run_in_python(test: &str) {
    let python = python();
    let dir = tempfile::tempdir().unwrap();
    let home = hide_platform::fs::identity::canonical(dir.path()).unwrap();
    let helper = home.join("kit").join(if cfg!(windows) {
        "hide-agent-hooks.cmd"
    } else {
        "hide-agent-hooks"
    });
    std::fs::create_dir_all(helper.parent().unwrap()).unwrap();
    stand_in(&helper, &python);
    let folder = PLUGIN.config_directory(home.as_path());
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("config.yaml"), "plugins:\n  enabled: []\n").unwrap();
    PLUGIN
        .install(home.as_path(), crate::hook_target(&helper))
        .unwrap();
    let module = PLUGIN.path(home.as_path(), None);
    let route = std::fs::read_to_string(&module)
        .unwrap()
        .lines()
        .find_map(|line| line.strip_prefix("ROUTE = ").map(str::to_owned))
        .unwrap();

    let output = Command::new(&python)
        .arg(crate_dir().join("tests/hermes-plugin").join(test))
        .env("HIDE_TEST_PLUGIN", module.parent().unwrap())
        .env("HIDE_TEST_HELPER", &helper)
        .env("HIDE_TEST_ROUTE", route)
        .env("PYTHONDONTWRITEBYTECODE", "1")
        .env(hide_platform::host::HOME_VARIABLE, &home)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

/// Several helpers write the account's calls down at once, on every system
/// and with no Hide running, and one call told by two of them is one call.
#[test]
fn calls_told_by_several_helpers_at_once_are_all_kept_and_known_as_one_each() {
    use std::io::Write;
    use std::process::Stdio;

    use hide_session::usage;
    use serde_json::json;

    let dir = tempfile::tempdir().unwrap();
    let home = hide_platform::fs::identity::canonical(dir.path()).unwrap();
    let started = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs_f64();
    let tell = |calls: Vec<serde_json::Value>, version: u32| {
        let mut command = Command::new(crate::programs::hook());
        for (name, _) in std::env::vars_os() {
            if name.to_string_lossy().starts_with("HIDE_") {
                command.env_remove(name);
            }
        }
        let mut helper = command
            .args(["hermes", "usage"])
            .env(hide_platform::host::HOME_VARIABLE, &home)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let question = json!({"session_id": "", "version": version, "calls": calls});
        helper
            .stdin
            .take()
            .unwrap()
            .write_all(question.to_string().as_bytes())
            .unwrap();
        helper
    };
    let call = |number: usize| {
        json!({"request": format!("local-one:t:api:{number}"), "started_at": started,
            "ended_at": started, "session": "local-one", "cwd": "/work/app", "model": "m",
            "provider": "custom", "usage": {"input_tokens": 1, "output_tokens": 1,
            "cache_read_tokens": 0, "cache_write_tokens": 0, "cache_write_by_ttl": [],
            "reasoning_tokens": 0, 
            "prompt_reported": true}})
    };
    // Each helper tells eight calls, four of which the next one tells too,
    // and one that says nothing usable, which costs the others nothing. A
    // plugin an update found open is heard as well.
    let helpers: Vec<_> = (0..6)
        .map(|first| {
            let mut calls: Vec<_> = (first * 4..first * 4 + 8).map(call).collect();
            calls.push(json!({"request": "PRIVATE"}));
            tell(
                calls,
                if first == 0 {
                    1
                } else {
                    hide_agent_hooks::hermes_plugin::VERSION
                },
            )
        })
        .collect();
    for helper in helpers {
        let output = helper.wait_with_output().unwrap();
        let answer: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(answer, json!({"counted": true}));
    }

    let accounts = hide_session::Accounts::new(&home);
    let format = hide_agent_adapter::SessionFormat::Hermes;
    let listed = usage::list(&accounts, format, 0).unwrap();
    // One file, or two when the day turned meanwhile.
    assert!((1..=2).contains(&listed.files.len()), "{listed:?}");
    let mut keys = Vec::new();
    for file in &listed.files {
        let path = hide_platform::path::from_wire(&file.path).unwrap();
        assert!(!std::fs::read_to_string(&path).unwrap().contains("PRIVATE"));
        let mut saved = None;
        loop {
            let step = usage::read(&accounts, format, &path, saved).unwrap();
            assert!(step.skipped.is_empty(), "{:?}", step.skipped);
            keys.extend(step.events.into_iter().map(|event| event.key));
            if !step.has_more {
                break;
            }
            saved = Some(step.checkpoint);
        }
    }
    assert_eq!(keys.len(), 6 * 8);
    keys.sort();
    keys.dedup();
    assert_eq!(keys.len(), 7 * 4);
}

/// What the real helper answers the plugin: it asks the daemon which pane
/// shows the conversation, and speaks for that one alone.
#[cfg(unix)]
mod answers {
    use hide_agent_hooks::hermes_plugin::VERSION;
    use serde_json::{Value, json};

    use crate::plugin_helper::{Machine, Who};

    fn ask(machine: &Machine, operation: &str, conversation: &'static str, more: Value) -> Value {
        let mut input = json!({"session_id": conversation, "native_session": conversation,
            "version": VERSION, "cwd": machine.home});
        input
            .as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        machine.run_as("hermes", operation, &input, Who::Conversation(conversation))
    }

    #[test]
    fn a_shown_conversation_gets_its_panes_guidance_memory_and_letters() {
        let machine = Machine::new();
        let start = ask(&machine, "start", "shown-1", json!({}));
        assert!(!start["context"].as_str().unwrap().is_empty());
        assert_eq!(start["pane"], "w1:p7");
        let mut prompt = ask(
            &machine,
            "prompt",
            "shown-1",
            json!({"prompt": "Fix it", "first": true, "memory_first": true}),
        );
        let record = prompt["plan_record"].take();
        assert!(record.as_str().unwrap().ends_with("w1_p7.json"), "{record}");
        assert_eq!(
            prompt,
            json!({"pane": "w1:p7", "plan_record": null, "letters": ["letter-1"], "memory_start": true,
                "context": "MEMORY-SessionStart\nMEMORY-UserPromptSubmit\nLETTER-FOR-THIS-PANE"})
        );
        // The plugin reads where the plan is kept before a write or a command,
        // and asks only while the pane's plan or mission could refuse one.
        for (review, bounds) in [("approved", false), ("proposed", true)] {
            let kept = json!({"mission": null, "conductor": null, "plan": {"review": review,
                "current": null, "next": null, "done": 0, "total": 1, "finished": false,
                "updated_at_unix_ms": 0}});
            std::fs::write(
                machine.home.parent().unwrap().join("plan"),
                kept.to_string(),
            )
            .unwrap();
            let answer = ask(&machine, "prompt", "shown-1", json!({"prompt": "Go on"}));
            let record = std::fs::read(answer["plan_record"].as_str().unwrap()).unwrap();
            let record: Value = serde_json::from_slice(&record).unwrap();
            assert_eq!(
                record["bounds"],
                json!({"write": bounds, "shell": bounds}),
                "{record}"
            );
        }
        let late = ask(&machine, "letters", "shown-1", json!({}));
        assert_eq!(late["letters"], json!(["letter-1"]));
        let taken = ask(
            &machine,
            "confirm",
            "shown-1",
            json!({"letters": ["letter-1"]}),
        );
        assert_eq!(taken["confirmed"], json!(["letter-1"]));
        let counted = ask(
            &machine,
            "subagents",
            "shown-1",
            json!({"working": 1, "done": 2}),
        );
        assert_eq!(counted["reported"], true);
        // Only ever as the pane Hide found.
        for caller in machine.callers() {
            assert!(
                ["shown-1 ", "shown-1 w1:p7"].contains(&caller.as_str()),
                "{caller}"
            );
        }
        let memory = "hook memory --event UserPromptSubmit --runtime hermes --session shown-1";
        assert!(machine.calls().iter().any(|call| call == memory));
    }

    /// The chat in front of a pane names both, so the daemon hears from
    /// inside the pane which conversation the pane shows.
    #[test]
    fn a_panes_chat_says_which_conversation_its_pane_shows() {
        let machine = Machine::new();
        let input =
            json!({"session_id": "shown-1", "native_session": "shown-1", "version": VERSION});
        let answer = machine.run_as("hermes", "session", &input, Who::Chat("shown-1"));
        assert_eq!(answer["pane"], "w1:p7");
        let said = format!("shown-1 {}", crate::plugin_helper::PANE);
        assert_eq!(machine.callers()[0], said);
    }

    #[test]
    fn a_conversation_no_pane_shows_gets_the_guards_of_its_project_and_nothing_else() {
        let machine = Machine::new();
        for (operation, more) in [
            ("start", json!({})),
            ("session", json!({})),
            ("prompt", json!({"prompt": "Fix it", "first": true})),
            ("letters", json!({})),
            ("confirm", json!({"letters": ["letter-1"]})),
            ("turn", json!({"turn": "working"})),
            ("subagents", json!({"working": 1})),
        ] {
            assert_eq!(
                ask(&machine, operation, "elsewhere", more),
                json!({"pane": null}),
                "{operation}"
            );
        }
        assert!(
            machine
                .calls()
                .iter()
                .all(|call| call == "workspace bootstrap")
        );
        // A project with a protection on is guarded in any session.
        let project = machine.guarded_project(".env");
        for conversation in ["elsewhere", "shown-1"] {
            let call = |tool: &str, path: &str| {
                ask(
                    &machine,
                    "tool",
                    conversation,
                    json!({"tool": tool, "args": {"path": path}, "cwd": project}),
                )
            };
            for tool in ["read_file", "write_file", "patch"] {
                let answer = call(tool, ".env");
                assert!(
                    answer["deny"].is_string(),
                    "{conversation} {tool}: {answer}"
                );
            }
            assert_eq!(call("read_file", "a.txt").get("deny"), None);
            // A patch that names its files in its text alone, and a write the
            // plugin could not read.
            for (tool, args, refused) in [
                (
                    "patch",
                    json!({"patch": "*** Begin Patch\n*** Update File: .env"}),
                    true,
                ),
                (
                    "patch",
                    json!({"patch": "*** Begin Patch\n*** Add File: a.txt"}),
                    false,
                ),
                ("patch", json!({}), true),
                (
                    "process_manage",
                    json!({"action": "write", "data": "cat .env"}),
                    true,
                ),
                ("text_to_speech", json!({"output_path": ".env"}), true),
                ("vision_analyze", json!({"image_url": ".env"}), true),
                (
                    "execute_code",
                    json!({"code": format!("open('/x/.hide/state/{}')",
                        hide_agent_hooks::global_guard::FILE_NAME)}),
                    true,
                ),
            ] {
                let more = json!({"tool": tool, "args": args, "cwd": project});
                let answer = ask(&machine, "tool", conversation, more);
                assert_eq!(
                    answer["deny"].is_string(),
                    refused,
                    "{tool} {args}: {answer}"
                );
            }
        }
    }

    /// A pane that just opened may still say it shows the conversation: the
    /// plugin is told to ask a prompt again, and nothing is recorded as a
    /// failure.
    #[test]
    fn a_conversation_whose_pane_is_just_opening_is_to_ask_again() {
        let machine = Machine::new();
        for operation in ["start", "prompt", "letters"] {
            assert_eq!(
                ask(
                    &machine,
                    operation,
                    "opening-1",
                    json!({"prompt": "Fix it"})
                ),
                json!({"pane": null, "opening": true}),
                "{operation}"
            );
        }
        let call = json!({"tool": "terminal", "args": {"command": "ls"}});
        assert_eq!(
            ask(&machine, "tool", "opening-1", call),
            json!({"pane": null})
        );
        assert!(!machine.records().join("delivery-diagnostics.json").exists());
    }

    #[test]
    fn a_shell_call_that_opens_a_result_is_refused_in_the_pane_that_shows_it_alone() {
        let machine = Machine::new();
        let open = json!({"tool": "terminal", "args": {"command": "xdg-open out/shot.png"}});
        let refused = ask(&machine, "tool", "shown-1", open.clone());
        assert!(
            refused["deny"]
                .as_str()
                .is_some_and(|reason| reason.contains("file open out/shot.png")),
            "{refused}"
        );
        assert_eq!(
            ask(&machine, "tool", "elsewhere", open),
            json!({"pane": null})
        );
        // Typed into a command it left running, it opens the same.
        let typed = json!({"tool": "process_manage",
            "args": {"action": "submit", "data": "xdg-open out/shot.png"}});
        let refused = ask(&machine, "tool", "shown-1", typed);
        assert!(refused["deny"].is_string(), "{refused}");
    }

    /// A background process kept running past the versions Hide answers says so
    /// for the pane that shows the conversation, as Settings and `doctor` read.
    #[test]
    fn a_plugin_too_old_to_answer_leaves_word_to_start_it_again() {
        let machine = Machine::new();
        let old = hide_agent_hooks::hermes_plugin::OLDEST_ANSWERED - 1;
        let more = json!({"turn": "working", "version": old});
        assert_eq!(ask(&machine, "turn", "shown-1", more), json!({}));
        let failure = hide_agent_hooks::report::last_failure_at(&machine.records())
            .unwrap()
            .unwrap();
        assert_eq!(failure.pane_id, "w1:p7");
        assert!(
            failure.error.contains("start the agent again"),
            "{}",
            failure.error
        );
    }

    /// With Hide closed every operation is answered at once with no pane, and
    /// the project's guards still hold.
    #[test]
    fn with_hide_closed_a_turn_is_given_nothing_and_its_guards_hold() {
        let machine = Machine::new();
        let project = machine.guarded_project(".env");
        machine.close_hide();
        for operation in ["start", "prompt", "letters", "confirm", "turn", "subagents"] {
            let more = json!({"prompt": "Fix it", "letters": ["l"], "turn": "done", "working": 1});
            let began = std::time::Instant::now();
            assert_eq!(
                ask(&machine, operation, "shown-1", more),
                json!({"pane": null})
            );
            // Far inside the plugin's own shortest limit, 1.5 s, on an idle
            // machine; a loaded one is why the bound is not that.
            assert!(began.elapsed().as_secs() < 10, "{operation}");
        }
        for (path, refused) in [(".env", true), ("a.txt", false)] {
            let more = json!({"tool": "write_file", "args": {"path": path}, "cwd": project});
            let answer = ask(&machine, "tool", "shown-1", more);
            assert_eq!(answer["deny"].is_string(), refused, "{path}: {answer}");
        }
        assert!(machine.calls().is_empty());
    }

    /// The plugin in a pane's chat that cannot tell which conversation the
    /// pane shows says so: Settings and `doctor` show it as the hook's failure
    /// until a report arrives.
    #[test]
    fn a_chat_that_cannot_name_its_conversation_is_the_hooks_failure() {
        let machine = Machine::new();
        let failure = || hide_agent_hooks::report::last_failure_at(&machine.records()).unwrap();
        let said = "ImportError: no module";
        let unnamed = json!({"session_id": "", "version": VERSION, "unnamed": said});
        let answer = machine.run_as("hermes", "session", &unnamed, Who::Pane);
        assert_eq!(answer["reported"], false);
        let kept = failure().expect("the failure is kept");
        assert_eq!(
            (kept.agent.as_str(), kept.event.as_str()),
            ("hermes", "session start")
        );
        assert!(kept.message().contains(said), "{}", kept.message());
        let named = json!({"session_id": "one", "version": VERSION});
        machine.run_as("hermes", "session", &named, Who::Pane);
        assert_eq!(failure(), None);
    }

    /// A background process older than the plugin's file runs without a
    /// plugin, or with the one an update of Hide replaced. Only the first is
    /// said, and it stands through every other report until the plugin asks
    /// from that process.
    #[test]
    fn a_background_process_no_plugin_answers_in_is_said_until_one_does() {
        let machine = Machine::new();
        let failure = || hide_agent_hooks::report::last_failure_at(&machine.records()).unwrap();
        let seconds = |time: std::time::SystemTime| {
            time.duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_secs_f64()
        };
        let began = seconds(std::time::SystemTime::now()) - 60.0;
        let older = |began: f64| {
            let asked = json!({"session_id": "", "version": VERSION,
                "start_again": "hermes gateway restart", "process_started": began});
            machine.run_as("hermes", "session", &asked, Who::Pane)["reported"].clone()
        };
        assert_eq!(older(began), false);
        let kept = failure().expect("the failure is kept");
        assert!(
            kept.message().contains("hermes gateway restart"),
            "{}",
            kept.message()
        );
        // Another pane's chat, and another agent, reported well.
        let named = json!({"session_id": "one", "version": VERSION});
        machine.run_as("hermes", "session", &named, Who::Pane);
        hide_agent_hooks::report::record_outcome_at(
            &machine.records(),
            "w1:p9",
            "claude",
            "Stop",
            &hide_agent_hooks::report::outcome(Ok(()), Ok(())),
        )
        .unwrap();
        assert_eq!(failure(), Some(kept));
        // The plugin asks from the process: the older one's too, after an update.
        let opened = json!({"session_id": "one", "version": hide_agent_hooks::hermes_plugin::OLDEST_ANSWERED});
        machine.run_as("hermes", "start", &opened, Who::Conversation("one"));
        assert_eq!(failure(), None);
        assert_eq!(older(began), true);
        assert_eq!(failure(), None);
        // One that began since has not asked yet.
        assert_eq!(older(seconds(std::time::SystemTime::now()) + 60.0), false);
        assert!(failure().is_some());
    }

    #[test]
    fn a_plugin_another_build_wrote_is_answered_with_nothing() {
        let machine = Machine::new();
        let answer = ask(
            &machine,
            "prompt",
            "shown-1",
            json!({"version": VERSION + 1}),
        );
        assert_eq!(answer, json!({}));
        assert!(machine.calls().is_empty());
    }
}
