//! The letters a turn still gets after its prompt, as each agent runs the
//! compiled hook: a bell's turn whose prompt hook got no answer in time (the
//! mini's journey of 2026-12-24, whose machine was building) gets the letter
//! at its next tool call or at its end, once, so the bell that opened the turn
//! has not to be typed again.
//!
//! The stand-in daemon answers from a table kept here, so the same cases run
//! on every system.

use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use hide_platform::process::OwnedChild;
use serde_json::{Value, json};

use crate::programs;
use crate::stand_in_daemon::StandInDaemon;

/// The line the stand-in core rang with.
const LINE: &str = "🦉 label-end-fix 보고: PR #881을 열었습니다";
const SESSION: &str = "0a1b2c3d-0000-4000-8000-000000000001";

/// How an agent's events reach the compiled hook.
#[derive(Clone, Copy, PartialEq)]
enum Through {
    /// A command hook of the agent's own, one run an event.
    Hook,
    /// Hide's extension in the agent, which asks its helper and confirms what
    /// the agent stored (`src/pi_extension/extension.js`,
    /// `src/hermes_plugin/plugin.py`).
    Extension,
}

/// One belled agent's hook events as it sends them, and the letter as it reads
/// it beside a tool call and at its turn's end, or `None` for an agent whose
/// turn's end hands nothing over: there the bell is typed again at rest.
struct Agent {
    id: &'static str,
    through: Through,
    prompt: fn(&str) -> (&'static str, Value),
    tool: (&'static str, Value),
    end: (&'static str, Value),
    beside: Value,
    goes_on: Option<Value>,
}

/// Every agent a bell rings for: one whose adapter declares the bell joins
/// this table, and gets the later hand-over by the path the others take.
fn belled_agents() -> Vec<Agent> {
    let beside = json!({"hookSpecificOutput": {
        "hookEventName": "PreToolUse", "additionalContext": "LETTER-BODY"}});
    let goes_on = Some(json!({"decision": "block", "reason": "LETTER-BODY"}));
    let claude_like = |id| Agent {
        id,
        through: Through::Hook,
        prompt: |prompt| {
            (
                "UserPromptSubmit",
                json!({"session_id": SESSION, "prompt": prompt}),
            )
        },
        tool: (
            "PreToolUse",
            json!({"session_id": SESSION, "tool_name": "Bash", "tool_input": {"command": "ls"}}),
        ),
        end: (
            "Stop",
            json!({"session_id": SESSION, "stop_hook_active": false}),
        ),
        beside: beside.clone(),
        goes_on: goes_on.clone(),
    };
    let extension = |id| Agent {
        id,
        through: Through::Extension,
        prompt: |prompt| ("prompt", json!({"session_id": SESSION, "prompt": prompt})),
        tool: ("letters", json!({"session_id": SESSION})),
        end: ("turn", json!({"session_id": SESSION, "turn": "done"})),
        beside: json!("LETTER-BODY"),
        goes_on: None,
    };
    let agents = vec![
        claude_like("claude-code"),
        claude_like("codex"),
        extension("pi"),
        extension("omp"),
        extension("hermes"),
        extension("opencode"),
        extension("gjc"),
        Agent {
            id: "grok",
            through: Through::Hook,
            prompt: |prompt| {
                (
                    "UserPromptSubmit",
                    json!({"sessionId": SESSION, "prompt": prompt}),
                )
            },
            tool: (
                "PreToolUse",
                json!({"sessionId": SESSION, "toolName": "run_terminal_command",
                    "toolInput": {"command": "ls"}}),
            ),
            end: (
                "Stop",
                json!({"sessionId": SESSION, "stopHookActive": false, "backgroundTasks": []}),
            ),
            beside: beside.clone(),
            goes_on: goes_on.clone(),
        },
        Agent {
            id: "antigravity",
            through: Through::Hook,
            prompt: |prompt| {
                (
                    "UserPromptSubmit",
                    json!({"conversationId": SESSION, "invocationNum": 0, "lastUserInput": prompt}),
                )
            },
            tool: (
                "UserPromptSubmit",
                json!({"conversationId": SESSION, "invocationNum": 1, "lastUserInput": LINE}),
            ),
            end: (
                "Stop",
                json!({"conversationId": SESSION, "lastUserInput": LINE,
                    "terminationReason": "NO_TOOL_CALL"}),
            ),
            beside: json!({"injectSteps": [{"systemMessage": {"systemMessage": "LETTER-BODY"}}]}),
            goes_on: Some(json!({"decision": "continue", "reason": "LETTER-BODY"})),
        },
    ];
    let listed: Vec<_> = agents.iter().map(|agent| agent.id).collect();
    for row in hide_agent_adapter::ADAPTERS
        .iter()
        .filter(|row| row.bell.is_some())
    {
        assert!(listed.contains(&row.id), "{} is proven here", row.id);
    }
    agents
}

/// What the stand-in core was asked and told, and whether its machine is
/// loaded: a loaded core takes a letter pull and answers it too late.
#[derive(Default)]
struct Core {
    loaded: bool,
    /// The letter pulls that named a prompt, by digest.
    named: Vec<String>,
    confirmed: usize,
    turn: Value,
}

struct Machine {
    daemon: StandInDaemon,
    _dir: tempfile::TempDir,
    home: PathBuf,
    hook: PathBuf,
    core: Arc<Mutex<Core>>,
}

impl Machine {
    fn new() -> Self {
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
        let core = Arc::new(Mutex::new(Core::default()));
        let served = Arc::clone(&core);
        let bell = hide_agent_hooks::delivery::prompt_digest(LINE);
        let daemon = StandInDaemon::serve_table(move |command| {
            let mut core = served.lock().unwrap();
            let result = match command["kind"].as_str()? {
                "letter_pull" => {
                    let digest = command["prompt_digest"].as_str();
                    core.named.extend(digest.map(str::to_owned));
                    if core.loaded {
                        return Some(json!({"ok": false, "reason": "request_timeout"}));
                    }
                    if digest == Some(bell.as_str()) && core.confirmed == 0 {
                        json!({"context": "LETTER-BODY", "ids": ["letter-1"], "remaining": 0})
                    } else {
                        json!({"context": "", "ids": [], "remaining": 0})
                    }
                }
                // The pane that shows the conversation of an agent whose
                // script runs in no pane.
                "registration" => json!({"pane_id": "w1:p1"}),
                "letter_confirm" => {
                    core.confirmed += 1;
                    json!({"confirmed": command["ids"]})
                }
                "status" => {
                    core.turn = command["report"]["turn"].clone();
                    json!({"recorded": true})
                }
                _ => return Some(json!({"ok": false, "reason": "not_in_this_fixture"})),
            };
            Some(json!({"ok": true, "result": result}))
        });
        Self {
            daemon,
            _dir: dir,
            home,
            hook,
            core,
        }
    }

    fn load(&self, loaded: bool) {
        self.core.lock().unwrap().loaded = loaded;
    }

    /// What `agent` is given for `event`, `null` for nothing.
    fn run(&self, agent: &Agent, (event, payload): &(&str, Value)) -> Value {
        match agent.through {
            Through::Hook => self.ask(&["hook", "--runtime", agent.id, "--event", event], payload),
            Through::Extension => self.extend(agent.id, event, payload),
        }
    }

    /// One event as Hide's extension takes it to its helper: the turn a
    /// prompt opens is reported, and letters are confirmed once the agent
    /// stored the message that carries them.
    fn extend(&self, agent: &str, operation: &str, payload: &Value) -> Value {
        let hook = hide_agent_adapter::adapter(agent).unwrap().hook;
        let hide_agent_adapter::HookInstall::Plugin(dialect) = hook else {
            panic!("{agent} has no extension of Hide's");
        };
        let version = hide_agent_hooks::plugin::of(dialect).entry().version;
        let ask = |operation: &str, mut payload: Value| {
            payload["version"] = json!(version);
            self.ask(&[agent, operation], &payload)
        };
        let answer = ask(operation, payload.clone());
        if operation == "prompt" {
            ask("turn", json!({"session_id": SESSION, "turn": "working"}));
        }
        if answer["letters"]
            .as_array()
            .is_some_and(|ids| !ids.is_empty())
        {
            ask(
                "confirm",
                json!({"session_id": SESSION, "letters": answer["letters"]}),
            );
        }
        match answer["context"].as_str() {
            Some(context) if !context.is_empty() => json!(context),
            _ => Value::Null,
        }
    }

    /// What the compiled hook prints for `arguments` with `payload` on its
    /// input.
    fn ask(&self, arguments: &[&str], payload: &Value) -> Value {
        let mut command = Command::new(&self.hook);
        command
            .args(arguments)
            .env(hide_platform::host::HOME_VARIABLE, &self.home)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        // Fixtures never inherit operator capability, pane or server routing.
        for (key, _) in std::env::vars_os() {
            let name = key.to_string_lossy();
            if ["HIDE_", "HCOORD_", "GROK_", "CURSOR_", "OPENCODE"]
                .iter()
                .any(|prefix| name.starts_with(prefix))
            {
                command.env_remove(key);
            }
        }
        command.env("HIDE_PANE_ID", "w1:p1");
        self.daemon.route(&mut command);
        let mut child = OwnedChild::spawn(&mut command).unwrap();
        let mut input = child.take_stdin().unwrap();
        input.write_all(payload.to_string().as_bytes()).unwrap();
        drop(input);
        // A hang guard: the hook ends within its own budget.
        let output = child
            .capture_until(Instant::now() + Duration::from_secs(15), 64 * 1024)
            .expect("the hook ended within its budget");
        assert!(output.status.success(), "{arguments:?}");
        if output.stdout.is_empty() {
            return Value::Null;
        }
        serde_json::from_slice(&output.stdout).unwrap()
    }
}

#[test]
fn a_letter_the_prompt_hook_got_no_answer_for_comes_at_the_turns_next_hook_once() {
    for agent in belled_agents() {
        for at_end in [false, true] {
            let what = format!("{} at_end={at_end}", agent.id);
            let machine = Machine::new();
            let (first, given) = if at_end {
                let Some(goes_on) = &agent.goes_on else {
                    continue;
                };
                (&agent.end, goes_on)
            } else {
                (&agent.tool, &agent.beside)
            };
            machine.load(true);
            assert_eq!(machine.run(&agent, &(agent.prompt)(LINE)), Value::Null);
            // Still loaded: what is owed stays owed.
            assert_eq!(machine.run(&agent, first), Value::Null, "{what}");
            machine.load(false);
            assert_eq!(&machine.run(&agent, first), given, "{what}");
            let asked = {
                let core = machine.core.lock().unwrap();
                assert_eq!(core.confirmed, 1, "{what}");
                // The end that gave the letter has the agent go on.
                assert_eq!(core.turn, "working", "{what}");
                core.named.clone()
            };
            for next in [&agent.tool, &agent.end] {
                assert_eq!(machine.run(&agent, next), Value::Null, "{what}: once");
            }
            let core = machine.core.lock().unwrap();
            assert_eq!(core.turn, "done", "{what}");
            assert_eq!((&core.named, core.confirmed), (&asked, 1), "{what}: once");
        }
    }
}

/// The next prompt ends what the last one still owed: its turn's hooks never
/// name the last bell again, and one whose own hook answered it names none.
#[test]
fn a_later_prompt_ends_what_an_earlier_one_owed() {
    let bell = hide_agent_hooks::delivery::prompt_digest(LINE);
    for agent in belled_agents() {
        let machine = Machine::new();
        machine.load(true);
        machine.run(&agent, &(agent.prompt)(LINE));
        machine.load(false);
        machine.run(&agent, &(agent.prompt)("please run the tests"));
        for next in [&agent.tool, &agent.end] {
            assert_eq!(machine.run(&agent, next), Value::Null, "{}", agent.id);
        }
        let core = machine.core.lock().unwrap();
        let bells = core.named.iter().filter(|digest| **digest == bell);
        assert_eq!(bells.count(), 1, "{}: {:?}", agent.id, core.named);
        let adds_context = hide_agent_adapter::adapter(agent.id)
            .and_then(|row| row.prompt_hook)
            .is_some_and(|hook| hook.context);
        assert_eq!(
            core.named.len(),
            if adds_context { 2 } else { 3 },
            "{}",
            agent.id
        );
    }
}

/// A subagent's tool call shares the main agent's session and is not its
/// turn's: the letter stays owed for the turn's own next hook.
#[test]
fn a_subagents_tool_call_takes_no_letter_the_turn_is_owed() {
    let machine = Machine::new();
    let agents = belled_agents();
    let claude = &agents[0];
    machine.load(true);
    machine.run(claude, &(claude.prompt)(LINE));
    machine.load(false);
    let mut call = claude.tool.clone();
    call.1["agent_id"] = "agent-1".into();
    assert_eq!(machine.run(claude, &call), Value::Null);
    assert_eq!(machine.run(claude, &claude.tool), claude.beside);
}

/// agy tells its `Stop` hook why the turn ended: one the operator cut is not
/// gone on with, and its letter waits for the next bell.
#[test]
fn an_agy_turn_the_operator_cut_is_not_gone_on_with() {
    let machine = Machine::new();
    let agents = belled_agents();
    let agy = agents
        .iter()
        .find(|agent| agent.id == "antigravity")
        .unwrap();
    machine.load(true);
    machine.run(agy, &(agy.prompt)(LINE));
    machine.load(false);
    let mut end = agy.end.clone();
    end.1["terminationReason"] = "USER_CANCELED".into();
    assert_eq!(machine.run(agy, &end), Value::Null);
    assert_eq!(machine.core.lock().unwrap().confirmed, 0);
}
