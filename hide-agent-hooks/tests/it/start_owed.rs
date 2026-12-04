//! A session start is the one moment Claude Code and Codex are given the
//! Project Memory index, so a start that missed it must not be the end of
//! it: run as the agent runs them, the compiled helper's next prompt hook
//! asks for what the start owed and gives it once, and a start that was
//! answered asks nothing more (with-hide/hide issue 3260, where a loaded
//! core answered a start without its index and the session never had it).
//!
//! The stand-in daemon answers from a table kept here, so the same cases
//! run on every system.

use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use hide_platform::process::OwnedChild;
use serde_json::{Value, json};

use crate::programs;
use crate::stand_in_daemon::StandInDaemon;

const SESSION: &str = "fixture-session";
const GLOBAL: &str = "<hide-global-instruction>GLOBAL-ONCE</hide-global-instruction>\n";
const INDEX: &str = "<hide-memory-index>INDEX-CARD-TITLE</hide-memory-index>\n";
const CARDS: &str = "<hide-memory-context>PROMPT-CARD-BODY</hide-memory-context>\n";

/// The index, as a core that read its store answers a session start.
fn read() -> Option<Value> {
    Some(json!({"context": INDEX, "outcome": "provided", "count": 1, "global": GLOBAL}))
}

/// A core that answered a session start without reading Memory in time.
fn unread() -> Option<Value> {
    Some(json!({"context": null, "outcome": "deadline", "global": GLOBAL}))
}

/// A core whose Project has Memory off.
fn off() -> Option<Value> {
    Some(json!({"context": null, "outcome": "disabled"}))
}

struct Machine {
    daemon: StandInDaemon,
    _dir: tempfile::TempDir,
    home: PathBuf,
    hook: PathBuf,
    /// The answers to the session-start asks still to come, first first;
    /// `None` is a core that sends no answer.
    starts: Arc<Mutex<Vec<Option<Value>>>>,
    /// The event of every Memory ask the daemon took, in order.
    asked: Arc<Mutex<Vec<String>>>,
    /// The session of every session-start ask, in order.
    started: Arc<Mutex<Vec<String>>>,
}

/// Who runs the hook: Claude Code in a Hide pane, or in a Hide Bot seat whose
/// process was handed the reference at this path (ADR 0068).
enum Caller<'a> {
    Pane,
    Seat(&'a std::path::Path),
}

impl Machine {
    /// A machine whose core answers every prompt with a card.
    fn new(starts: Vec<Option<Value>>) -> Self {
        Self::answering(
            starts,
            json!({"context": CARDS, "outcome": "provided", "count": 1}),
        )
    }

    /// A machine whose core answers every prompt's own ask with `cards`.
    fn answering(starts: Vec<Option<Value>>, cards: Value) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = hide_platform::fs::identity::canonical(dir.path()).unwrap();
        let home = root.join("home");
        std::fs::create_dir_all(&home).unwrap();
        let hook = programs::hook().to_path_buf();
        #[cfg(unix)]
        let hook = {
            let at = root.join("bin/hide-agent-hooks");
            crate::stand_ins::place(&hook, &at);
            at
        };
        let starts = Arc::new(Mutex::new(starts));
        let asked = Arc::new(Mutex::new(Vec::new()));
        let started = Arc::new(Mutex::new(Vec::new()));
        let (answers, record) = (Arc::clone(&starts), Arc::clone(&asked));
        let start_sessions = Arc::clone(&started);
        let daemon = StandInDaemon::serve_table(move |command| {
            let result = match command["kind"].as_str()? {
                "memory" => {
                    let event = command["event"].as_str()?;
                    record.lock().unwrap().push(event.to_owned());
                    let session = command["session"].as_str().unwrap_or_default();
                    assert!(!session.is_empty(), "{command}");
                    match event {
                        "SessionStart" => {
                            start_sessions.lock().unwrap().push(session.to_owned());
                            // An ask the test did not expect has no answer
                            // here, and is on the list the test reads.
                            let mut answers = answers.lock().unwrap();
                            if answers.is_empty() {
                                return None;
                            }
                            answers.remove(0)?
                        }
                        _ => cards.clone(),
                    }
                }
                "letter_pull" => json!({"context": "", "ids": [], "remaining": 0}),
                "status" => json!({"recorded": true}),
                _ => return Some(json!({"ok": false, "reason": "not_in_this_fixture"})),
            };
            Some(json!({"ok": true, "result": result}))
        });
        Self {
            daemon,
            _dir: dir,
            home,
            hook,
            starts,
            asked,
            started,
        }
    }

    /// What the hook of `event` adds to the agent's context, run as Claude
    /// Code runs it in a Hide pane.
    fn context(&self, event: &str, payload: Value) -> String {
        self.context_as(event, payload, Caller::Pane)
    }

    /// What the hook of `event` adds to the agent's context, run as Claude
    /// Code runs it for `caller`.
    fn context_as(&self, event: &str, payload: Value, caller: Caller<'_>) -> String {
        let mut command = Command::new(&self.hook);
        command
            .args([
                "hook",
                "--runtime",
                "claude-code",
                "--event",
                event,
                "--memory-injection",
            ])
            .env(hide_platform::host::HOME_VARIABLE, &self.home)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        // Fixtures never inherit operator capability, pane or server routing.
        for (key, _) in std::env::vars_os() {
            let name = key.to_string_lossy();
            if ["HIDE_", "HCOORD_"]
                .iter()
                .any(|prefix| name.starts_with(prefix))
            {
                command.env_remove(key);
            }
        }
        match caller {
            Caller::Pane => command.env("HIDE_PANE_ID", "w1:p1"),
            Caller::Seat(reference) => command.env("HIDE_CAP_REF", reference),
        };
        self.daemon.route(&mut command);
        let mut child = OwnedChild::spawn(&mut command).unwrap();
        let mut input = child.take_stdin().unwrap();
        input.write_all(payload.to_string().as_bytes()).unwrap();
        drop(input);
        // A hang guard: the hook ends within its own budget.
        let output = child
            .capture_until(Instant::now() + Duration::from_secs(15), 64 * 1024)
            .expect("the hook ended within its budget");
        assert!(output.status.success());
        if output.stdout.is_empty() {
            return String::new();
        }
        let answer: Value = serde_json::from_slice(&output.stdout).unwrap();
        answer["hookSpecificOutput"]["additionalContext"]
            .as_str()
            .unwrap_or_default()
            .to_owned()
    }

    fn start(&self) -> String {
        self.context(
            "SessionStart",
            json!({"session_id": SESSION, "hook_event_name": "SessionStart"}),
        )
    }

    fn prompt(&self) -> String {
        self.context(
            "UserPromptSubmit",
            json!({"session_id": SESSION, "hook_event_name": "UserPromptSubmit",
                "prompt": "which rule holds for the granite review"}),
        )
    }

    /// The Memory asks the daemon took since the last call, in order.
    fn asked(&self) -> Vec<String> {
        std::mem::take(&mut *self.asked.lock().unwrap())
    }
}

/// The failure of issue 3260: the core answered the start, with the global
/// instruction, but its Memory read did not end in time. The index comes
/// with the session's next prompt, once, and the instruction is not repeated.
#[test]
fn a_start_answered_without_its_index_gets_it_with_the_next_prompt() {
    let machine = Machine::new(vec![unread(), read()]);
    let start = machine.start();
    assert!(start.contains("GLOBAL-ONCE"), "{start}");
    assert!(!start.contains("INDEX-CARD-TITLE"), "{start}");
    assert_eq!(machine.asked(), ["SessionStart"]);

    let prompt = machine.prompt();
    assert!(prompt.contains("INDEX-CARD-TITLE"), "{prompt}");
    assert!(prompt.contains("PROMPT-CARD-BODY"), "{prompt}");
    assert!(!prompt.contains("GLOBAL-ONCE"), "{prompt}");
    let mut asked = machine.asked();
    asked.sort();
    assert_eq!(asked, ["SessionStart", "UserPromptSubmit"]);

    // Given: the prompt after it asks only for its own cards.
    let later = machine.prompt();
    assert!(later.contains("PROMPT-CARD-BODY"), "{later}");
    assert!(!later.contains("INDEX-CARD-TITLE"), "{later}");
    assert_eq!(machine.asked(), ["UserPromptSubmit"]);
    assert!(machine.starts.lock().unwrap().is_empty());
}

/// A start whose ask had no answer gave nothing of what a start gives, so
/// the prompt that reaches the core brings all of it; a prompt whose ask is
/// not answered either leaves it owed.
#[test]
fn a_start_with_no_answer_gets_all_of_it_once_the_core_answers() {
    let machine = Machine::new(vec![None, None, read()]);
    let start = machine.start();
    assert!(
        start.contains(hide_agent_hooks::START_CONTEXT),
        "the start still gets its own text: {start}"
    );
    assert!(!start.contains("GLOBAL-ONCE"), "{start}");

    // Still unanswered: the prompt keeps its own cards and owes the rest.
    let unanswered = machine.prompt();
    assert!(unanswered.contains("PROMPT-CARD-BODY"), "{unanswered}");
    assert!(!unanswered.contains("INDEX-CARD-TITLE"), "{unanswered}");

    let answered = machine.prompt();
    let at = |text: &str| {
        answered
            .find(text)
            .unwrap_or_else(|| panic!("{text} is not in {answered}"))
    };
    // The global instruction, then Memory, as a start orders them.
    assert!(at("GLOBAL-ONCE") < at("INDEX-CARD-TITLE"));
    assert!(at("INDEX-CARD-TITLE") < at("PROMPT-CARD-BODY"));
    machine.asked();

    let later = machine.prompt();
    assert!(!later.contains("GLOBAL-ONCE"), "{later}");
    assert!(!later.contains("INDEX-CARD-TITLE"), "{later}");
    assert_eq!(machine.asked(), ["UserPromptSubmit"]);
}

/// An answer with nothing in it has nothing to lose on its way to the agent:
/// the prompt that learned Memory is off settles what the start owed, though
/// it prints nothing, and the next prompt asks once.
#[test]
fn a_prompt_with_nothing_to_say_still_settles_what_the_start_owed() {
    let machine = Machine::answering(vec![None, off()], off().unwrap());
    machine.start();
    assert_eq!(machine.prompt(), "");
    let mut asked = machine.asked();
    asked.sort();
    assert_eq!(asked, ["SessionStart", "SessionStart", "UserPromptSubmit"]);
    machine.prompt();
    assert_eq!(machine.asked(), ["UserPromptSubmit"]);
}

/// A start Memory answered owes nothing, whatever it answered: its index,
/// or that Memory is off for the Project. Its prompts ask once each.
#[test]
fn a_start_memory_answered_asks_nothing_again() {
    for answer in [read(), off()] {
        let machine = Machine::new(vec![answer]);
        machine.start();
        machine.prompt();
        assert_eq!(machine.asked(), ["SessionStart", "UserPromptSubmit"]);
    }
}

/// ADR 0068: a Hide Bot seat whose start had no answer gets all of it with
/// its next prompt, as a pane does, from its own record: another seat that
/// went through more sessions than one record keeps, each start unanswered,
/// never pushes it out, and a seat whose process ended leaves no record.
#[test]
fn a_seat_s_unanswered_start_is_given_with_its_next_prompt_whatever_other_seats_did() {
    let many = hide_agent_hooks::counters::SESSIONS_PER_PANE + 1;
    // The ended seat's start, A's and each of B's have no answer.
    let mut starts = vec![None; 2 + many];
    starts.push(read());
    let machine = Machine::new(starts);
    let references = machine.home.join("pane-capabilities");
    std::fs::create_dir_all(&references).unwrap();
    // Each seat's reference is there while its process runs; an empty one
    // holds no credential, so its hook asks the daemon of its route.
    let [a, b, ended] = ["a1", "b2", "c3"].map(|name| {
        let reference = references.join(format!("{name}.json"));
        hide_platform::fs::private::create_new_file(&reference).unwrap();
        reference
    });
    let start = |reference: &std::path::Path, session: &str| {
        machine.context_as(
            "SessionStart",
            json!({"session_id": session, "hook_event_name": "SessionStart"}),
            Caller::Seat(reference),
        )
    };
    let prompt = |reference: &std::path::Path, session: &str| {
        machine.context_as(
            "UserPromptSubmit",
            json!({"session_id": session, "hook_event_name": "UserPromptSubmit",
                "prompt": "which rule holds for the granite review"}),
            Caller::Seat(reference),
        )
    };

    // A seat whose process then ended keeps a record until another writes.
    start(&ended, "ended-session");
    std::fs::remove_file(&ended).unwrap();
    // A's start has no answer, so it owes the whole start.
    let first = start(&a, "seat-a-session");
    assert!(!first.contains("GLOBAL-ONCE"), "{first}");
    // B goes through more sessions than one record keeps, none answered.
    for at in 0..many {
        start(&b, &format!("seat-b-session-{at}"));
    }
    machine.asked();
    machine.started.lock().unwrap().clear();

    let given = prompt(&a, "seat-a-session");
    assert!(given.contains("GLOBAL-ONCE"), "{given}");
    assert!(given.contains("INDEX-CARD-TITLE"), "{given}");
    assert_eq!(*machine.started.lock().unwrap(), ["seat-a-session"]);
    let later = prompt(&a, "seat-a-session");
    assert!(!later.contains("GLOBAL-ONCE"), "{later}");

    let records: Vec<String> = std::fs::read_dir(hide_agent_hooks::counters::state_directory_in(
        &machine.daemon.records(),
    ))
    .map(|entries| {
        entries
            .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
            .collect()
    })
    .unwrap_or_default();
    assert!(
        records.contains(&"hide-bot-seat-a1.json".to_owned()),
        "{records:?}"
    );
    assert!(
        records.contains(&"hide-bot-seat-b2.json".to_owned()),
        "{records:?}"
    );
    assert!(
        !records.contains(&"hide-bot-seat-c3.json".to_owned()),
        "{records:?}"
    );
}
