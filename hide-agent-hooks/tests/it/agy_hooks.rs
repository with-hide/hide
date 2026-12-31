//! agy's hook block (PRD antigravity-first-class), run as agy runs it: the
//! compiled helper with agy's own payload on stdin (camelCase keys, the call
//! under `toolCall`, agy 1.4.0, measured), beside a stand-in daemon that
//! registers the checkout, hands over one letter and keeps every request.
//! What it asserts is what agy observes: the answer on stdout, in the shape
//! agy reads, and the letters the daemon was asked to confirm.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use hide_platform::process::OwnedChild;
use serde_json::{Value, json};

use crate::programs;
use crate::stand_in_daemon::{Answer, Request, StandInDaemon};

const PANE: &str = "w1:p3";
const CONVERSATION: &str = "ade08778-fcdd-4e96-88ba-fd1c4e594fa2";
const SUBAGENT: &str = "7956974a-cd2e-41c0-bd3b-4c12822badd5";
/// The account's earlier conversation, which another agy opened elsewhere.
const EARLIER: &str = "9aacde14-30b8-4ffe-b00e-ef4b9647aa5f";

/// The stand-in daemon: the checkout is registered, the pane has one letter
/// and every other request (Memory, the Workspace) is not answered.
fn daemon(command: &Value) -> Option<Value> {
    match command["kind"].as_str()? {
        "registration" => Some(json!({"ok": true, "reference": "/x"})),
        "letter_pull" => Some(
            json!({"ok": true, "result": {"context": "LETTER-FOR-THIS-PANE", "ids": ["letter-1"]}}),
        ),
        "letter_confirm" => Some(json!({"ok": true, "result": {"confirmed": ["letter-1"]}})),
        _ => None,
    }
}

/// The largest payload an empty pipe takes whole on every system: the least
/// POSIX lets `PIPE_BUF` be, which macOS's is.
const PIPE_BUF: usize = 512;

struct Machine {
    daemon: StandInDaemon,
    _dir: tempfile::TempDir,
    root: PathBuf,
    home: PathBuf,
    hook: PathBuf,
    /// A checkout on branch `topic`, the conversation's folder.
    checkout: PathBuf,
}

struct Run {
    stdout: String,
    status_ok: bool,
    diagnostics: String,
}

impl Machine {
    fn new() -> Self {
        Self::beside(StandInDaemon::serve_table(daemon))
    }

    fn beside(daemon: StandInDaemon) -> Self {
        // Short whatever `TMPDIR` is: the payload below carries paths from
        // here and must fit PIPE_BUF. Windows has no `/tmp`.
        let mut folder = tempfile::Builder::new();
        folder.prefix("ah");
        #[cfg(unix)]
        let dir = folder.tempdir_in("/tmp").unwrap();
        #[cfg(not(unix))]
        let dir = folder.tempdir().unwrap();
        let root = hide_platform::fs::identity::canonical(dir.path()).unwrap();
        let home = root.join("home");
        let bin = root.join("bin");
        let checkout = root.join("repo");
        std::fs::create_dir_all(&home).unwrap();
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::create_dir_all(checkout.join(".git")).unwrap();
        std::fs::write(checkout.join(".git/HEAD"), "ref: refs/heads/topic\n").unwrap();
        let hook = programs::kit(&bin);
        // The guardrails policy the core writes at its start: no protection on.
        let policy = home.join(".hide/agent-hooks/guardrails.json");
        std::fs::create_dir_all(policy.parent().unwrap()).unwrap();
        std::fs::write(policy, r#"{"version":1,"projects":[]}"#).unwrap();
        Self {
            daemon,
            _dir: dir,
            root,
            home,
            hook,
            checkout,
        }
    }

    /// One run of the block's entry for `event`, as agy starts it in `pane`.
    fn run(&self, event: &str, payload: &Value, pane: Option<&str>) -> Run {
        let payload = payload.to_string();
        // The input is ready before the hook's 500 ms payload budget starts.
        // PIPE_BUF fits in an empty pipe, so this write cannot wait for a
        // reader that has not started yet. Larger fixture input fails here.
        assert!(payload.len() <= PIPE_BUF);
        let (reader, mut writer) = std::io::pipe().unwrap();
        writer.write_all(payload.as_bytes()).unwrap();
        drop(writer);
        self.run_with_input(event, pane, reader.into(), None)
    }

    /// [`Self::run`] from an agy that works in `folder` ([`under_agy_in`]).
    fn run_in(&self, folder: &Path, event: &str, payload: &Value, pane: Option<&str>) -> Run {
        let payload = payload.to_string();
        assert!(payload.len() <= PIPE_BUF);
        let (reader, mut writer) = std::io::pipe().unwrap();
        writer.write_all(payload.as_bytes()).unwrap();
        drop(writer);
        self.run_with_input(event, pane, reader.into(), Some(folder))
    }

    fn run_with_input(
        &self,
        event: &str,
        pane: Option<&str>,
        input: Stdio,
        folder: Option<&Path>,
    ) -> Run {
        let arguments = [
            "hook",
            "--runtime",
            "antigravity",
            "--event",
            event,
            "--source",
            "hide-subagents@6",
        ];
        let mut command = match folder {
            Some(folder) => under_agy_in(folder, &self.hook, &arguments),
            None => {
                let mut command = Command::new(&self.hook);
                command.args(arguments);
                command
            }
        };
        command
            .env(hide_platform::host::HOME_VARIABLE, &self.home)
            .env("PATH", &self.home)
            .stdin(input)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        for (key, _) in std::env::vars_os() {
            let name = key.to_string_lossy();
            if ["HERDR_", "HIDE_", "HCOORD_", "CURSOR_", "OPENCODE", "GROK_"]
                .iter()
                .any(|prefix| name.starts_with(prefix))
            {
                command.env_remove(key);
            }
        }
        self.daemon.route(&mut command);
        if let Some(pane) = pane {
            command.env("HIDE_PANE_ID", pane);
        }
        let mut child = OwnedChild::spawn(&mut command).unwrap();
        let output = child
            .capture_until(Instant::now() + Duration::from_secs(15), 64 * 1024)
            .expect("the hook ends within its bound");
        Run {
            stdout: String::from_utf8(output.stdout).unwrap(),
            status_ok: output.status.success(),
            diagnostics: format!(
                "stderr={:?}; guard={:?}; asked={:?}",
                String::from_utf8_lossy(&output.stderr),
                std::fs::read_to_string(self.daemon.records().join("spawn-guard.log")),
                self.daemon.words(),
            ),
        }
    }

    fn shell(&self, command: &str) -> Value {
        json!({
            "conversationId": CONVERSATION,
            "toolCall": { "name": "run_command", "args": { "CommandLine": command, "Cwd": self.checkout } },
        })
    }

    /// The letter requests the stand-in was asked.
    fn inbox_calls(&self) -> Vec<String> {
        let mut asked = self.daemon.words();
        asked.retain(|words| words.starts_with("hook letter_"));
        asked
    }

    /// agy's transcript of `conversation`, opened by `parent`'s message as
    /// agy 1.5.9 writes a subagent's: after what a hook injected at its start.
    fn subagent_of(&self, conversation: &str, parent: &str) {
        let path = transcript(&self.home, conversation);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let injected = json!({
            "step_index": 0,
            "source": "SYSTEM_SDK",
            "type": "SYSTEM_MESSAGE",
            "content": "<SYSTEM_MESSAGE>\nThe following system message was injected by a SessionStart hook:\nanother tool's note\n</SYSTEM_MESSAGE>",
        });
        let message = json!({
            "step_index": 1,
            "source": "SYSTEM",
            "type": "SYSTEM_MESSAGE",
            "content": format!("<SYSTEM_MESSAGE>\n[Message] timestamp=2026-11-15T12:20:22Z sender={parent} priority=MESSAGE_PRIORITY_HIGH content=Look at the tests.\n</SYSTEM_MESSAGE>"),
        });
        std::fs::write(path, format!("{injected}\n{message}\n")).unwrap();
    }

    /// The sessions the hook reported to the daemon, in order.
    fn reported_sessions(&self) -> Vec<String> {
        self.daemon
            .reports()
            .iter()
            .filter_map(|report| report["session"].as_str().map(str::to_owned))
            .collect()
    }

    /// The subagents and counts the pane's record keeps under `session`.
    fn record_of(&self, session: &str) -> Option<hide_agent_hooks::counters::SessionRecord> {
        hide_agent_hooks::counters::records_in(&self.daemon.records(), PANE)
            .into_iter()
            .find(|record| record.session.as_deref() == Some(session))
    }
}

/// The hook run with `arguments` under processes that work in `folder`, as many
/// as stand between agy and its hook: one shell, or on Windows the `cmd /c`
/// and the PowerShell the installed command runs in, here a second `cmd`,
/// since what counts is how far up agy is and not which shells are between
/// (`windows_hook_command` runs the installed command itself).
fn under_agy_in(folder: &Path, hook: &Path, arguments: &[&str]) -> Command {
    #[cfg(unix)]
    let mut shell = {
        let mut shell = Command::new("/bin/sh");
        shell
            .args(["-c", r#""$0" "$@"; exit $?"#])
            .arg(hook)
            .args(arguments);
        shell
    };
    #[cfg(windows)]
    let mut shell = {
        use std::os::windows::process::CommandExt;
        // `/s` takes off the outer quotes alone, so what is inside them is
        // the line as written. The second `cmd` is named whole, since the
        // hook's PATH holds none.
        let line = format!("\"{}\" {}", hook.display(), arguments.join(" "));
        let mut shell = Command::new("cmd.exe");
        shell.raw_arg(format!("/d /s /c \"%ComSpec% /d /s /c \"{line}\"\""));
        shell
    };
    shell.current_dir(folder);
    shell
}

fn transcript(home: &Path, conversation: &str) -> PathBuf {
    home.join(".gemini/antigravity-cli/brain")
        .join(conversation)
        .join(".system_generated/logs/transcript_full.jsonl")
}

fn answer(run: &Run) -> Value {
    assert!(
        run.status_ok,
        "agy refuses a call whose hook fails; {}",
        run.diagnostics
    );
    serde_json::from_str(run.stdout.trim())
        .unwrap_or_else(|_| panic!("{:?}; {}", run.stdout, run.diagnostics))
}

fn refusal(run: &Run) -> Value {
    let answer = answer(run);
    assert_eq!(answer["decision"], "deny", "{answer}; {}", run.diagnostics);
    answer
}

/// The text of the one system message an answer injects.
fn injected(run: &Run) -> String {
    let answer = answer(run);
    let steps = answer["injectSteps"].as_array().expect("injectSteps");
    assert_eq!(steps.len(), 1, "{answer}");
    steps[0]["systemMessage"]["systemMessage"]
        .as_str()
        .expect("a system message")
        .to_owned()
}

#[test]
fn an_ordinary_call_is_left_to_agy() {
    let machine = Machine::new();

    let ask = json!({ "decision": "ask" });
    let view = json!({
        "conversationId": CONVERSATION,
        "toolCall": { "name": "view_file", "args": { "AbsolutePath": machine.checkout.join("README.md") } },
    });
    for (payload, pane) in [
        (machine.shell("cargo test"), Some(PANE)),
        (view, Some(PANE)),
        (machine.shell("open out/report.html"), None),
        (json!("not agy's payload"), Some(PANE)),
    ] {
        let run = machine.run("PreToolUse", &payload, pane);
        assert_eq!(answer(&run), ask, "{payload}");
    }
}

#[test]
fn an_open_pipe_without_a_payload_leaves_the_call_to_agy() {
    let machine = Machine::new();
    let (reader, held_open) = std::io::pipe().unwrap();
    let run = machine.run_with_input("PreToolUse", Some(PANE), reader.into(), None);
    drop(held_open);
    assert_eq!(
        answer(&run),
        json!({ "decision": "ask" }),
        "{}",
        run.diagnostics
    );
    assert!(machine.daemon.asked().is_empty(), "{}", run.diagnostics);
}

#[test]
fn a_result_handed_to_the_system_opener_is_denied_in_agys_shape() {
    let machine = Machine::new();
    let denied = refusal(&machine.run(
        "PreToolUse",
        &machine.shell("open out/report.html"),
        Some(PANE),
    ));
    let reason = denied["reason"].as_str().unwrap();
    let hide = programs::hide_beside(&machine.hook);
    assert!(
        reason.contains(&format!("{} browser open out/report.html", hide.display())),
        "{reason}"
    );
    let ask = json!({ "decision": "ask" });
    let run = machine.run("PreToolUse", &machine.shell("open ."), Some(PANE));
    assert_eq!(answer(&run), ask);
}

#[test]
fn the_first_prompt_of_a_conversation_is_given_hides_guidance() {
    let machine = Machine::new();

    let run = machine.run(
        "SessionStart",
        &json!({ "conversationId": CONVERSATION }),
        Some(PANE),
    );

    assert!(
        injected(&run).contains(hide_agent_hooks::START_CONTEXT),
        "{}",
        run.stdout
    );
    assert!(machine.inbox_calls().is_empty());
}

#[test]
fn a_prompts_first_model_call_injects_the_panes_letter_and_then_confirms_it() {
    let machine = Machine::new();

    let first = machine.run(
        "UserPromptSubmit",
        &json!({ "conversationId": CONVERSATION, "invocationNum": 0 }),
        Some(PANE),
    );

    assert!(injected(&first).contains("LETTER-FOR-THIS-PANE"));
    assert_eq!(
        machine.inbox_calls(),
        [
            format!("hook letter_pull --session {CONVERSATION}"),
            "hook letter_confirm letter-1".to_owned(),
        ]
    );

    // A later model call of the turn is the gap after a tool: it asks for
    // the letters due while the agent works (`--tool`), injects them the
    // same way and confirms them once printed (PRD letters-to-busy-agents).
    let later = machine.run(
        "UserPromptSubmit",
        &json!({ "conversationId": CONVERSATION, "invocationNum": 1 }),
        Some(PANE),
    );
    assert!(injected(&later).contains("LETTER-FOR-THIS-PANE"));
    assert!(later.status_ok);
    assert_eq!(
        machine.inbox_calls()[2..],
        [
            format!("hook letter_pull --session {CONVERSATION} --tool"),
            "hook letter_confirm letter-1".to_owned(),
        ]
    );

    // Outside a pane Hide manages the gap asks nothing and answers nothing.
    let outside = machine.run(
        "UserPromptSubmit",
        &json!({ "conversationId": CONVERSATION, "invocationNum": 2 }),
        None,
    );
    assert_eq!(outside.stdout, "");
    assert!(outside.status_ok);
    assert_eq!(machine.inbox_calls().len(), 4);
}

/// The core takes a bell's turn by the digest of the prompt the hook runs
/// for, so agy's prompt hook names it: without it a bell typed into agy's
/// empty prompt reads as the operator's own prompt and its letters stay
/// queued (#2580). The prompt is agy's `lastUserInput`.
#[test]
fn a_prompts_first_model_call_names_its_prompt_by_digest() {
    let machine = Machine::new();

    let run = machine.run(
        "UserPromptSubmit",
        &json!({
            "conversationId": CONVERSATION,
            "invocationNum": 0,
            "lastUserInput": "please run the tests",
        }),
        Some(PANE),
    );

    assert!(run.status_ok, "{}", run.diagnostics);
    // SHA-256 of `please run the tests`, from Python hashlib.
    assert_eq!(
        machine.inbox_calls()[0],
        format!(
            "hook letter_pull --prompt-digest \
             d5f5d18e68c6739345b7f53abb632b17c1c3663c1aebedc5a7d23987ec1ae706 \
             --session {CONVERSATION}"
        )
    );
}

#[test]
fn a_subagent_is_given_no_guidance_and_takes_no_letter_of_the_panes() {
    let machine = Machine::new();
    machine.subagent_of(SUBAGENT, CONVERSATION);

    let start = machine.run(
        "SessionStart",
        &json!({ "conversationId": SUBAGENT }),
        Some(PANE),
    );
    let prompt = machine.run(
        "UserPromptSubmit",
        &json!({ "conversationId": SUBAGENT, "invocationNum": 0 }),
        Some(PANE),
    );

    for run in [start, prompt] {
        assert!(run.status_ok);
        assert_eq!(run.stdout, "");
    }
    assert!(machine.inbox_calls().is_empty());
}

/// agy 1.5.9 runs a subagent's start and first model call before it writes
/// the parent's message, and names a subagent's every event with an empty
/// `lastUserInput`. That subagent gets nothing of the pane's, never stands
/// as the pane's session, and its next model call counts it under the pane's
/// own conversation with the task its parent gave it.
#[test]
fn a_subagent_known_before_its_parent_is_counted_from_its_next_model_call() {
    let machine = Machine::new();
    let own = machine.run(
        "SessionStart",
        &json!({ "conversationId": CONVERSATION, "lastUserInput": "Fan out" }),
        Some(PANE),
    );
    assert!(own.status_ok, "{}", own.diagnostics);
    let asked = machine.inbox_calls().len();
    let subagent = |event: &str, invocation: Option<u64>| {
        let mut payload = json!({ "conversationId": SUBAGENT, "lastUserInput": "" });
        if let Some(invocation) = invocation {
            payload["invocationNum"] = json!(invocation);
        }
        machine.run(event, &payload, Some(PANE))
    };

    for run in [
        subagent("SessionStart", None),
        subagent("UserPromptSubmit", Some(0)),
    ] {
        assert!(run.status_ok, "{}", run.diagnostics);
        assert_eq!(run.stdout, "");
    }
    assert_eq!(machine.inbox_calls().len(), asked);
    assert!(machine.record_of(SUBAGENT).is_none());
    assert!(
        machine
            .record_of(CONVERSATION)
            .unwrap()
            .subagents
            .is_empty()
    );

    machine.subagent_of(SUBAGENT, CONVERSATION);
    let next = subagent("UserPromptSubmit", Some(1));
    assert!(next.status_ok, "{}", next.diagnostics);
    assert_eq!(next.stdout, "");
    let record = machine.record_of(CONVERSATION).unwrap();
    assert_eq!(record.counters.working, 1);
    let listed: Vec<_> = record
        .subagents
        .iter()
        .map(|subagent| (subagent.id.as_str(), subagent.task.as_deref()))
        .collect();
    assert_eq!(listed, [(SUBAGENT, Some("Look at the tests."))]);
    assert_eq!(machine.inbox_calls().len(), asked);

    assert!(subagent("Stop", None).status_ok);
    let record = machine.record_of(CONVERSATION).unwrap();
    assert_eq!((record.counters.working, record.counters.done), (0, 1));
    assert!(machine.record_of(SUBAGENT).is_none());
}

/// agy's call of `tool` with `args`, in the checkout.
fn call(machine: &Machine, tool: &str, args: Value) -> Value {
    json!({
        "conversationId": CONVERSATION,
        "toolCall": { "name": tool, "args": args },
        "workspacePaths": [machine.checkout],
    })
}

#[test]
fn a_guarded_file_is_refused_to_each_of_agys_file_tools_and_its_shell() {
    let machine = Machine::new();
    let policy = machine.home.join(".hide/agent-hooks/guardrails.json");
    std::fs::write(
        &policy,
        json!({"version": 1, "projects": [{"root": machine.checkout, "base": "main", "rules": {
            "worktree_folder": false, "base_branch": false, "agent_merge": false,
            "git_commands": false, "files": true, "paths": [".env"],
        }}]})
        .to_string(),
    )
    .unwrap();
    let env = machine.checkout.join(".env");

    for payload in [
        call(&machine, "view_file", json!({ "AbsolutePath": env })),
        call(
            &machine,
            "write_to_file",
            json!({ "TargetFile": env, "CodeContent": "x" }),
        ),
        call(
            &machine,
            "replace_file_content",
            json!({ "TargetFile": env, "ReplacementContent": "x" }),
        ),
        call(
            &machine,
            "multi_replace_file_content",
            json!({ "TargetFile": env, "ReplacementChunks": [] }),
        ),
        call(
            &machine,
            "run_command",
            json!({ "CommandLine": "cat .env", "Cwd": machine.checkout }),
        ),
    ] {
        let denied = refusal(&machine.run("PreToolUse", &payload, Some(PANE)));
        assert!(
            denied["reason"].as_str().unwrap().contains("Guard files"),
            "{denied}"
        );
    }
    let other = call(
        &machine,
        "view_file",
        json!({ "AbsolutePath": machine.checkout.join("README.md") }),
    );
    assert_eq!(
        answer(&machine.run("PreToolUse", &other, Some(PANE))),
        json!({ "decision": "ask" })
    );
}

#[test]
fn a_hide_that_never_answers_lets_the_call_run_well_inside_the_blocks_timeout() {
    // The daemon is there and stuck.
    let machine = Machine::beside(StandInDaemon::serve(|_: &Request| Answer::Never));
    // The timeout agy is told, from the block Hide writes.
    std::fs::create_dir_all(machine.home.join(".gemini/config")).unwrap();
    hide_agent_hooks::guidance::install(
        hide_agent_hooks::guidance::GuidanceAgent::Antigravity,
        &machine.home,
        crate::hook_target(&machine.hook),
    )
    .unwrap();
    let block: Value = serde_json::from_str(
        &std::fs::read_to_string(machine.home.join(".gemini/config/hooks.json")).unwrap(),
    )
    .unwrap();
    let timeout = Duration::from_secs(
        block["hide"]["PreToolUse"][0]["hooks"][0]["timeout"]
            .as_u64()
            .unwrap(),
    );

    // An opening has a bounded daemon check; a native question runs normally.
    for payload in [
        machine.shell("open out/report.html"),
        call(&machine, "ask_question", json!({ "Question": "q" })),
    ] {
        let started = Instant::now();
        let run = machine.run("PreToolUse", &payload, Some(PANE));
        let took = started.elapsed();
        assert!(run.status_ok);
        assert_eq!(answer(&run), json!({ "decision": "ask" }), "{payload}");
        assert!(took * 2 < timeout, "{took:?} of {timeout:?} for {payload}");
    }
    let asked = machine.daemon.words();
    assert!(
        asked.iter().any(|words| words == "workspace bootstrap"),
        "{asked:?}"
    );
}

/// agy can call the model with an earlier conversation of the account that
/// it never opened (with-hide/hide#3124: a new agy did so 1.1 s after the
/// earlier agy's pane closed, before its own first model call). Those events
/// name that conversation and the folder it was opened in, never the one
/// this agy works in: they get nothing of the pane's, no letter among them,
/// and never stand as its session, which is the conversation this agy
/// started. A conversation this agy opened from another folder is its own.
#[test]
fn a_conversation_this_agy_did_not_open_never_stands_as_the_panes_session() {
    let machine = Machine::new();
    let here = machine.checkout.clone();
    let elsewhere = machine.root.join("elsewhere");
    std::fs::create_dir_all(&elsewhere).unwrap();
    let earlier = |event: &str, extra: Value| {
        let mut payload = json!({
            "conversationId": EARLIER,
            "lastUserInput": "Reply with exactly ONE",
            "workspacePaths": [elsewhere],
        });
        payload
            .as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        machine.run_in(&here, event, &payload, Some(PANE))
    };

    for run in [
        earlier("UserPromptSubmit", json!({ "invocationNum": 0 })),
        earlier("Stop", json!({})),
    ] {
        assert!(run.status_ok, "{}", run.diagnostics);
        assert_eq!(run.stdout, "", "{}", run.diagnostics);
    }
    let start = machine.run_in(
        &here,
        "SessionStart",
        &json!({
            "conversationId": CONVERSATION,
            "lastUserInput": "Reply with exactly TWO",
            "workspacePaths": [here],
        }),
        Some(PANE),
    );
    assert!(start.status_ok, "{}", start.diagnostics);

    assert!(
        machine.inbox_calls().is_empty(),
        "{:?}",
        machine.inbox_calls()
    );
    assert_eq!(machine.reported_sessions(), [CONVERSATION]);
    assert!(machine.record_of(EARLIER).is_none());
    assert!(machine.record_of(CONVERSATION).is_some());

    // The conversation this agy started takes the pane's letter.
    let prompt = machine.run_in(
        &here,
        "UserPromptSubmit",
        &json!({
            "conversationId": CONVERSATION,
            "invocationNum": 0,
            "lastUserInput": "Reply with exactly TWO",
            "workspacePaths": [here],
        }),
        Some(PANE),
    );
    assert!(
        injected(&prompt).contains("LETTER-FOR-THIS-PANE"),
        "{}",
        prompt.diagnostics
    );
    assert_eq!(machine.reported_sessions(), [CONVERSATION, CONVERSATION]);

    // The earlier conversation, opened from here: agy names both folders.
    let resumed = machine.run_in(
        &here,
        "UserPromptSubmit",
        &json!({
            "conversationId": EARLIER,
            "invocationNum": 0,
            "lastUserInput": "Reply with exactly THREE",
            "workspacePaths": [elsewhere, here],
        }),
        Some(PANE),
    );
    assert!(resumed.status_ok, "{}", resumed.diagnostics);
    assert_eq!(
        machine.reported_sessions(),
        [CONVERSATION, CONVERSATION, EARLIER],
        "{}",
        resumed.diagnostics
    );
    assert!(machine.record_of(EARLIER).is_some());
}

/// A conversation whose folder cannot be looked up any more (renamed or
/// removed since agy opened it) cannot be told from this agy's own, and is
/// taken as the pane's, as before agy named its folders.
#[test]
fn a_conversation_whose_folder_cannot_be_looked_up_stays_the_panes() {
    let machine = Machine::new();
    let here = machine.checkout.clone();
    let gone = machine.root.join("gone");

    let start = machine.run_in(
        &here,
        "SessionStart",
        &json!({
            "conversationId": CONVERSATION,
            "lastUserInput": "Reply with exactly ONE",
            "workspacePaths": [gone],
        }),
        Some(PANE),
    );

    assert!(start.status_ok, "{}", start.diagnostics);
    assert_eq!(
        machine.reported_sessions(),
        [CONVERSATION],
        "{}",
        start.diagnostics
    );
}

/// agy 1.6.6 runs no `Stop` hook for a subagent its parent ends
/// (`manage_subagents`) or that dies with the process: its main `Stop` says
/// whether anything of the conversation still runs (`fullyIdle`), and why the
/// provider refused a turn that ended on it.
#[test]
fn a_main_stop_says_what_still_runs_and_why_the_provider_refused_the_turn() {
    let machine = Machine::new();
    let own = |event: &str, more: Value| {
        let mut payload = json!({ "conversationId": CONVERSATION, "lastUserInput": "Fan out" });
        for (key, value) in more.as_object().unwrap() {
            payload[key] = value.clone();
        }
        let run = machine.run(event, &payload, Some(PANE));
        assert!(run.status_ok, "{event}: {}", run.diagnostics);
    };
    own("SessionStart", json!({}));
    own("UserPromptSubmit", json!({ "invocationNum": 0 }));
    machine.subagent_of(SUBAGENT, CONVERSATION);
    let subagent = json!({ "conversationId": SUBAGENT, "lastUserInput": "", "invocationNum": 1 });
    let run = machine.run("UserPromptSubmit", &subagent, Some(PANE));
    assert!(run.status_ok, "{}", run.diagnostics);
    let working = || machine.record_of(CONVERSATION).unwrap().counters.working;
    let finished =
        |idle: bool| json!({ "terminationReason": "NO_TOOL_CALL", "error": "", "fullyIdle": idle });
    own("Stop", finished(false));
    assert_eq!(working(), 1, "it runs on after the turn");
    own("Stop", finished(true));
    assert_eq!(working(), 0);

    let error = "generating and executing: Error 500, Message: server had an error\nError ID: 1";
    own(
        "Stop",
        json!({ "terminationReason": "ERROR", "error": error, "fullyIdle": true }),
    );
    let refused: Vec<Value> = machine
        .daemon
        .reports()
        .iter()
        .filter(|report| report["turn"] == "done")
        .map(|report| report["refused"].clone())
        .collect();
    let line = "generating and executing: Error 500, Message: server had an error";
    assert_eq!(
        refused,
        [
            Value::Null,
            Value::Null,
            json!({ "kind": "error", "line": line })
        ]
    );
}
