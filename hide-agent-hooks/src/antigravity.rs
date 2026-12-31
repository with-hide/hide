//! What agy's (the Antigravity CLI's) hook events say, and what Hide answers
//! them (PRD antigravity-first-class).
//!
//! agy runs one `hooks.json` block per tool beside the others, and Hide's is
//! named `hide` (`crate::guidance`, [`crate::guidance::GuidanceAgent::Antigravity`]).
//! Its events carry camelCase JSON on stdin, every one naming the
//! conversation it belongs to (agy 1.3.6, measured 2026-10-16):
//!
//! | Event | Hide's answer |
//! | --- | --- |
//! | `SessionStart` (the first prompt of a conversation, never a resume) | the guidance and the Memory index, as an injected system message |
//! | `PreInvocation` (every model call; `invocationNum` 0 is a prompt's first) | the prompt's Memory cards and the pane's letters, the same way; a subagent's counts it working |
//! | `PreToolUse` | `{"decision":"deny","reason"}` for a refused call, `{"decision":"ask"}` on every other path |
//! | `Stop` (one per turn of each conversation) | nothing, or the letter the prompt's hook had no time for ([`crate::turn_letters`]); a subagent's own stop counts it done |
//!
//! agy refuses a tool call whose `PreToolUse` hook fails (a nonzero exit,
//! output that is not its JSON, a timeout, a missing program), unlike every
//! other agent Hide supports; empty output with exit 0 lets the call run
//! (agy 1.4.0, measured 2026-10-17). So the tool answer is always one of the
//! two lines above, and the installed command prints the ask line itself when
//! the helper is gone.
//!
//! In agy 1.4.0 only `deny` changes what agy does: `allow`, `ask` and an empty
//! answer all leave agy's own permission question exactly as it is with no
//! hook, asking before a command or a write and not before a read (measured
//! 2026-10-17). Hide answers `ask` because agy's hook contract documents
//! `allow` as running the call without its question: Hide never makes agy ask
//! less than agy's own rules would, and so cannot spare the operator agy's
//! question before Hide's own commands either.
//!
//! A subagent is a conversation of its own in the same process and pane,
//! with its own `SessionStart`, `PreInvocation` and `Stop` and no parent
//! field. Its transcript opens with the message its parent sent it
//! (`[Message] ... sender=<parent conversation id> ...`), after any steps a
//! hook injected at its start, which is how its events are told from the
//! pane's own conversation ([`root_of`]). agy 1.4.0 wrote that message as the
//! subagent's `SessionStart` ran; agy 1.5.9 writes it only after the
//! subagent's first model call, and names every event of a conversation its
//! operator never prompted with an empty `lastUserInput`, which is how a
//! subagent is known before its parent is ([`Event::prompted`], measured
//! 2026-11-15).
//!
//! An agy process can also run a model call of an earlier conversation it
//! never opened, with that conversation's id and its last prompt: in the
//! agent canary of 2026-11-27 a new agy, started 1.1 s after the pane of the
//! account's earlier agy closed, called the model once with the earlier
//! conversation before its own first call, and the hook named the earlier
//! conversation from the new pane (with-hide/hide#3124). agy adds the folder
//! it works in to a conversation's `workspacePaths` when it starts or opens
//! the conversation, so an event whose folders do not hold that folder is of
//! a conversation this agy did not open ([`opened_here`]).

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde::Deserialize;
use serde_json::{Value, json};

use crate::hook_request::PullPoint;
use crate::report::HookRefusal;

/// agy's answer that leaves a tool call to agy's own permission rules.
pub const ASK: &str = r#"{"decision":"ask"}"#;

/// agy's refusal of a tool call; the model reads the reason as the step's
/// error.
pub fn deny(reason: &str) -> String {
    json!({ "decision": "deny", "reason": reason }).to_string()
}

/// agy cuts one injected message at about 48 KiB (49,312 characters of a
/// 161 KB one arrived); Hide's text stays far below it, and a longer one is
/// cut here at a character boundary rather than by agy in the middle.
const INJECT_LIMIT: usize = 40 * 1024;

/// One system message added to the conversation, which agy records in the
/// transcript (`SYSTEM_MESSAGE`) and never draws on screen.
pub fn inject(text: &str) -> Option<String> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    let mut end = text.len().min(INJECT_LIMIT);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    let text = &text[..end];
    Some(json!({ "injectSteps": [{ "systemMessage": { "systemMessage": text } }] }).to_string())
}

/// The letters a turn still gets after its prompt, as agy takes them: before
/// its next model call, or as why it goes on where its turn would end.
pub fn later_answer(point: PullPoint, letters: &str) -> Option<String> {
    match point {
        PullPoint::TurnEnd => {
            Some(json!({ "decision": "continue", "reason": letters }).to_string())
        }
        PullPoint::Tool | PullPoint::Prompt => inject(letters),
    }
}

/// The facts of one agy hook event Hide reads.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Event {
    /// The conversation id, a lowercase UUID; one that is not is no id.
    pub conversation: Option<String>,
    /// `invocationNum` of an invocation event: 0 for a prompt's first model
    /// call.
    pub invocation: Option<u64>,
    /// Whether the operator prompted the conversation: `lastUserInput` is
    /// the operator's latest prompt in each event of the pane's own
    /// conversation and empty in each of a subagent's, which only its
    /// parent's message started. `None` from an agy that sends no such field.
    pub prompted: Option<bool>,
    /// That prompt's text, with agy's `<USER_REQUEST>` wrapper taken off
    /// ([`request_text`]); `None` when the event carries none.
    pub prompt: Option<String>,
    /// The folders the conversation is open in (`workspacePaths`): the one
    /// it started in and each a later agy opened it from. `None` from an agy
    /// that sends no such field.
    pub workspaces: Option<Vec<String>>,
    /// Whether a `Stop` ends a turn that finished by itself
    /// (`terminationReason` `NO_TOOL_CALL`), rather than one the operator, an
    /// error or a limit cut.
    pub finished: bool,
    /// Whether a `Stop` says nothing of the conversation runs any more
    /// (`fullyIdle`): agy 1.6.6 runs no `Stop` hook for a subagent its parent
    /// ends or that died with an earlier process.
    pub idle: bool,
    /// Why the provider refused the turn a `Stop` ends (`terminationReason`
    /// `ERROR` with its `error`), when that ended it.
    pub refused: Option<HookRefusal>,
}

impl Event {
    /// Reads the payload whole; a cut or unreadable one names nothing.
    pub fn read(payload: &[u8], truncated: bool) -> Self {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Input {
            conversation_id: Option<String>,
            invocation_num: Option<u64>,
            last_user_input: Option<String>,
            workspace_paths: Option<Value>,
            termination_reason: Option<String>,
            // Read as they come: another shape of either loses itself and
            // not the turn's end.
            fully_idle: Option<Value>,
            error: Option<Value>,
        }
        let Some(input) = (!truncated)
            .then(|| serde_json::from_slice::<Input>(payload).ok())
            .flatten()
        else {
            return Self::default();
        };
        Self {
            conversation: input.conversation_id.filter(|id| valid_conversation(id)),
            invocation: input.invocation_num,
            finished: input.termination_reason.as_deref() == Some("NO_TOOL_CALL"),
            idle: input.fully_idle == Some(Value::Bool(true)),
            refused: (input.termination_reason.as_deref() == Some("ERROR")).then(|| {
                let error = input.error.as_ref();
                let said =
                    error.and_then(|error| error.as_str().or_else(|| error["message"].as_str()));
                HookRefusal::told(None, said.unwrap_or_default())
            }),
            prompted: input
                .last_user_input
                .as_ref()
                .map(|input| !input.is_empty()),
            prompt: input
                .last_user_input
                .map(|input| request_text(&input))
                .filter(|prompt| !prompt.is_empty()),
            // A field of another shape says nothing of the folders, and
            // takes nothing else of the event with it.
            workspaces: input.workspace_paths.and_then(|paths| {
                paths
                    .as_array()?
                    .iter()
                    .map(|path| path.as_str().map(str::to_owned))
                    .collect()
            }),
        }
    }
}

/// Whether `event` is of a conversation the agy that runs this hook did not
/// open ([`opened_here`]); each such event is logged with the pane, the
/// event and the conversation's id, so a start that named another
/// conversation shows where its events went. One that cannot be told, and
/// one from an agy that names no folders, is taken as this agy's own, as
/// before agy named its folders.
pub fn opened_elsewhere(home: &Path, event: &Event, name: &str) -> bool {
    let elsewhere = event.workspaces.as_deref().and_then(opened_here) == Some(false);
    if elsewhere {
        let line = json!({
            "component": "agent_hooks",
            "kind": "antigravity.conversation_opened_elsewhere",
            "pane": crate::pane::from_env(),
            "event": name,
            "conversation": event.conversation,
        });
        crate::hook_log::append(home, &line.to_string());
    }
    elsewhere
}

/// Whether the agy that runs this hook opened the conversation open in
/// `workspaces` ([`Event::workspaces`]). agy adds the folder it works in when
/// it starts a conversation (a new one names only that folder) or opens one
/// (`--conversation`, `/resume`: the folder it started in and this one),
/// measured on agy 1.5.18 on 2026-11-28. So the conversation is this agy's
/// when one of its folders is the folder of a process this hook runs under:
/// agy itself is [`AGY_LEVEL`] up, and one more is read in case a shell
/// stands between them. Folders are compared by identity, so another
/// spelling of one still counts.
///
/// `Some(false)` only when agy's own process was read and no folder is one
/// of theirs. `None`, which the caller takes as this agy's own, when it
/// cannot be told ([`ancestors`], [`named_among`]).
pub fn opened_here(workspaces: &[String]) -> Option<bool> {
    let folders = ancestors(std::process::id(), &System, AGY_LEVEL, System::folder_of)?;
    named_among(workspaces, &folders, |workspace, folder| {
        hide_platform::fs::identity::same_file(workspace, folder)
    })
}

/// Whether one of `workspaces` is one of `folders`: `Some(true)` at the first
/// that is, `Some(false)` when every one was compared and none is, and `None`
/// when one could not be looked up (renamed or removed since agy opened it)
/// and none matched, since it may have been agy's, or when there are none.
fn named_among(
    workspaces: &[String],
    folders: &[PathBuf],
    same: impl Fn(&Path, &Path) -> std::io::Result<bool>,
) -> Option<bool> {
    if workspaces.is_empty() {
        return None;
    }
    let mut unread = false;
    for workspace in workspaces {
        for folder in folders {
            match same(Path::new(workspace), folder) {
                Ok(true) => return Some(true),
                Ok(false) => {}
                Err(_) => unread = true,
            }
        }
    }
    (!unread).then_some(false)
}

/// How many processes up from this hook agy itself is: its parent on macOS
/// and Linux, and on Windows three up, through the `cmd /c` and PowerShell
/// its installed command runs in (`docs/agent-hooks.md`), which work in agy's
/// hook folder.
const AGY_LEVEL: usize = if cfg!(windows) { 3 } else { 1 };

/// What [`ancestors`] walks up by, the system's answer outside tests.
trait Processes {
    fn parent_of(&self, pid: u32) -> std::io::Result<u32>;
    fn start_time(&self, pid: u32) -> std::io::Result<u64>;
}

struct System;

impl Processes for System {
    fn parent_of(&self, pid: u32) -> std::io::Result<u32> {
        hide_platform::process::parent_of(pid)
    }
    fn start_time(&self, pid: u32) -> std::io::Result<u64> {
        hide_platform::process::start_time(pid)
    }
}

impl System {
    fn folder_of(&self, pid: u32) -> std::io::Result<PathBuf> {
        hide_platform::process::observed_cwd_of(pid)
    }
    fn arguments_of(&self, pid: u32) -> std::io::Result<Vec<String>> {
        hide_platform::process::argv_of(pid)
    }
}

/// What `read` says of the processes above `pid`, its parent first, up to
/// one above agy (`agy_level + 1`, for a shell between agy and its hook) or
/// the end of the tree: the root, or a parent that
/// has exited (on Windows the system no longer vouches for its pid). `None`
/// unless at least `agy_level` were read, so the answers always include
/// agy's and are never only the wrappers' around it, and `None` when a
/// process on the way cannot be read or a parent reads as started after its
/// child (a later process under a reused pid).
fn ancestors<P: Processes, T>(
    mut pid: u32,
    processes: &P,
    agy_level: usize,
    read: impl Fn(&P, u32) -> std::io::Result<T>,
) -> Option<Vec<T>> {
    let mut above = Vec::new();
    let mut started = processes.start_time(pid).ok()?;
    while above.len() <= agy_level {
        let parent = match processes.parent_of(pid) {
            Ok(parent) if parent <= 1 || parent == pid => break,
            Ok(parent) => parent,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => break,
            Err(_) => return None,
        };
        let parent_started = processes
            .start_time(parent)
            .ok()
            .filter(|parent_started| *parent_started <= started)?;
        above.push(read(processes, parent).ok()?);
        pid = parent;
        started = parent_started;
    }
    (above.len() >= agy_level).then_some(above)
}

/// An account variable as the agy that runs this hook has it: `AGY_ACCOUNT_DIR`
/// is Hide's own name for the folder agy's argument moved it to, so the
/// argument says it, for an agy the operator started by hand too, and for one
/// an agent in an account ran without it. The variable stands in where the
/// system does not say how agy was started.
pub fn variable(name: &str) -> Option<std::ffi::OsString> {
    let rule = hide_agent_adapter::AgentId::Antigravity
        .adapter()
        .account_rule()
        .filter(|rule| rule.var(name).is_some());
    let started = rule.and_then(|rule| {
        let option = rule.arguments.first()?.strip_suffix("={account}")?;
        let above = ancestors(std::process::id(), &System, AGY_LEVEL, System::arguments_of)?;
        started_in(&above, option)
    });
    match started {
        Some(folder) => folder.map(Into::into),
        None => std::env::var_os(name),
    }
}

/// The folder `option` names among the arguments of the nearest agy of
/// `programs`, none for one started without it; `None` where no agy is among
/// them, or its folder is named from where it stands.
fn started_in(programs: &[Vec<String>], option: &str) -> Option<Option<String>> {
    let agy = programs.iter().find(|argv| {
        let program = argv.first().map(|program| Path::new(program.as_str()));
        program
            .and_then(Path::file_stem)
            .is_some_and(|stem| stem == "agy")
    })?;
    let mut words = agy.iter().skip(1).take_while(|word| *word != "--");
    let mut folder = None;
    while let Some(word) = words.next() {
        if word == option {
            folder = words.next().cloned();
        } else if let Some(value) = word
            .strip_prefix(option)
            .and_then(|rest| rest.strip_prefix('='))
        {
            folder = Some(value.to_owned());
        }
    }
    match folder {
        Some(folder) if !Path::new(&folder).is_absolute() => None,
        folder => Some(folder),
    }
}

/// agy's conversation ids are lowercase UUIDs (`984dbf44-34b2-444c-91fd-34a2581196c4`).
pub fn valid_conversation(id: &str) -> bool {
    id.len() == 36
        && id.char_indices().all(|(at, character)| match at {
            8 | 13 | 18 | 23 => character == '-',
            _ => character.is_ascii_digit() || ('a'..='f').contains(&character),
        })
}

/// The folder of the conversations of the account the agy that runs this
/// hook is in ([`variable`]), the default account's under `home` when it names
/// none. `None` when what it names is no folder.
pub fn sessions(home: &Path) -> Option<PathBuf> {
    sessions_of(home, variable)
}

fn sessions_of(
    home: &Path,
    variable: impl Fn(&str) -> Option<std::ffi::OsString>,
) -> Option<PathBuf> {
    use hide_agent_adapter::{AccountPath, NodeEnv, Profile};
    let adapter = hide_agent_adapter::AgentId::Antigravity.adapter();
    let node = NodeEnv::new(Some(home.to_path_buf()))
        .with_account_variables(adapter.account_rule(), variable);
    adapter
        .resolve(&Profile::builtin_default(adapter.id), &node)
        .ok()?
        .path(AccountPath::Sessions)
        .map(Path::to_path_buf)
}

/// The transcript agy writes for `conversation`, below [`sessions`]. The path
/// is built from the id rather than read from the payload's
/// `transcriptPath`, so a hook never opens a file outside agy's own folder.
fn transcript(sessions: &Path, conversation: &str) -> PathBuf {
    hide_session::antigravity::transcript(sessions, conversation)
}

/// How much of a transcript's opening is read: the steps hooks injected at
/// the start, each at most about 48 KiB ([`INJECT_LIMIT`] for Hide's), and
/// then the parent's message.
const OPENING_LIMIT: u64 = 256 * 1024;

/// The most opening steps read for the parent's message.
const OPENING_STEPS: usize = 8;

/// The most subagent levels followed up to the pane's own conversation; agy
/// nests far fewer, and a longer chain is cut rather than walked.
const NESTING_LIMIT: usize = 8;

/// The pane's own conversation above a subagent `conversation`: its parent,
/// or for a subagent a subagent started, the first conversation up the chain
/// that no other started. `None` for a conversation of its own, and for a
/// subagent whose parent's message is not written yet. Each parent is read
/// from its transcript's opening. In agy 1.4.0 a subagent's `SessionStart`
/// runs as agy writes that message (both stamped the same second), so a start
/// waits until `deadline` for it to appear; the parents above it are already
/// written.
pub fn root_of(sessions: &Path, conversation: &str, deadline: Instant) -> Option<String> {
    let mut root = parent_of(sessions, conversation, deadline)?;
    let mut seen = vec![conversation.to_owned(), root.clone()];
    while seen.len() <= NESTING_LIMIT {
        match parent_of(sessions, &root, Instant::now()) {
            Some(parent) if !seen.contains(&parent) => {
                seen.push(parent.clone());
                root = parent;
            }
            _ => break,
        }
    }
    Some(root)
}

/// The conversation that started subagent `conversation`, read from its
/// transcript's first step, waiting until `deadline` for that line.
// A production wait, not test code: agy gives the hook no event for the
// line it is about to write, and the deadline bounds the wait.
#[allow(clippy::disallowed_methods)]
fn parent_of(sessions: &Path, conversation: &str, deadline: Instant) -> Option<String> {
    let path = transcript(sessions, conversation);
    loop {
        match opening(&path) {
            Opening::Message(message) => {
                return sender(&message).filter(|parent| parent != conversation);
            }
            Opening::Own => return None,
            Opening::Unwritten if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(20));
            }
            Opening::Unwritten => return None,
        }
    }
}

/// What the parent asked subagent `conversation` to do: the `content=` of the
/// `[Message]` that opens its transcript; none for a conversation of its own
/// or one whose message is not written yet.
pub fn subagent_task(sessions: &Path, conversation: &str) -> Option<String> {
    let Opening::Message(message) = opening(&transcript(sessions, conversation)) else {
        return None;
    };
    sender(&message)?;
    let task = &message[message.find(" content=")? + " content=".len()..];
    let task = task.split("</SYSTEM_MESSAGE>").next().unwrap_or(task);
    crate::report::subagent_words(task, crate::report::SUBAGENT_TASK_LIMIT)
}

/// How a transcript opens.
enum Opening {
    /// With a parent's message, from its `[Message]` on: a subagent's.
    Message(String),
    /// With a step that is no system message, such as the operator's prompt:
    /// a conversation of its own.
    Own,
    /// With nothing yet, or only the steps hooks injected at its start.
    Unwritten,
}

/// The parent's message among the system messages that open the transcript:
/// agy's own (`source` `SYSTEM`), past those a hook injected (`SYSTEM_SDK`).
fn opening(path: &Path) -> Opening {
    let steps =
        hide_session::read_first_records(path, OPENING_LIMIT, OPENING_STEPS).unwrap_or_default();
    for line in steps {
        let Ok(step) = serde_json::from_str::<Value>(&line) else {
            return Opening::Own;
        };
        if step.get("type").and_then(Value::as_str) != Some("SYSTEM_MESSAGE") {
            return Opening::Own;
        }
        let content = step
            .get("content")
            .and_then(Value::as_str)
            .unwrap_or_default();
        if step.get("source").and_then(Value::as_str) == Some("SYSTEM")
            && let Some(at) = content.find("[Message]")
        {
            return Opening::Message(content[at..].to_owned());
        }
    }
    Opening::Unwritten
}

/// The `sender=<id>` of the `[Message]` a parent conversation sent.
fn sender(message: &str) -> Option<String> {
    let start = message.find(" sender=")? + " sender=".len();
    let id = message.get(start..start + 36)?;
    valid_conversation(id).then(|| id.to_owned())
}

/// How much of a transcript's end is read for the prompt that started the
/// current turn.
const TAIL_LIMIT: u64 = 256 * 1024;

/// The operator's latest prompt in `conversation`, which `PreInvocation`
/// does not carry: the last `USER_INPUT` step of the transcript's tail, with
/// agy's `<USER_REQUEST>` wrapper taken off. It is only the search input of
/// Memory; the prompt itself is never changed.
pub fn last_prompt(sessions: &Path, conversation: &str) -> Option<String> {
    let tail = hide_session::read_tail(&transcript(sessions, conversation), TAIL_LIMIT).ok()?;
    tail.records()
        .filter_map(|(_, line)| serde_json::from_str::<Value>(line).ok())
        .filter(|step| step.get("type").and_then(Value::as_str) == Some("USER_INPUT"))
        .filter_map(|step| {
            step.get("content")
                .and_then(Value::as_str)
                .map(request_text)
        })
        .last()
}

/// The text inside agy's `<USER_REQUEST>` wrapper, or the whole content.
pub fn request_text(content: &str) -> String {
    let inner = content
        .split_once("<USER_REQUEST>")
        .and_then(|(_, rest)| rest.split_once("</USER_REQUEST>"))
        .map_or(content, |(inner, _)| inner);
    inner.trim().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    const PARENT: &str = "ade08778-fcdd-4e96-88ba-fd1c4e594fa2";
    const CHILD: &str = "7956974a-cd2e-41c0-bd3b-4c12822badd5";

    fn write_transcript(sessions: &Path, conversation: &str, lines: &[Value]) {
        let path = transcript(sessions, conversation);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let text: String = lines.iter().map(|line| format!("{line}\n")).collect();
        std::fs::write(path, text).unwrap();
    }

    /// The turn's end is read whatever shape the words beside it take.
    #[test]
    fn a_stop_ends_its_turn_whatever_its_error_and_its_idleness_look_like() {
        for (idle, error, line) in [
            (json!(true), json!("Error 500"), "Error 500"),
            (json!("yes"), json!({"message": "Error 500"}), "Error 500"),
            (json!(null), json!(["odd"]), "error"),
        ] {
            let stop = json!({"conversationId": PARENT, "terminationReason": "ERROR",
                "fullyIdle": idle, "error": error});
            let read = Event::read(stop.to_string().as_bytes(), false);
            assert_eq!(read.conversation.as_deref(), Some(PARENT), "{stop}");
            assert_eq!(read.idle, idle == json!(true), "{stop}");
            assert_eq!(read.refused.unwrap().line, line, "{stop}");
        }
    }

    #[test]
    fn the_answers_are_the_shapes_agy_reads() {
        assert_eq!(
            serde_json::from_str::<Value>(ASK).unwrap(),
            json!({"decision": "ask"})
        );
        assert_eq!(
            serde_json::from_str::<Value>(&deny("no")).unwrap(),
            json!({"decision": "deny", "reason": "no"})
        );
        assert_eq!(
            serde_json::from_str::<Value>(&inject("hello").unwrap()).unwrap(),
            json!({"injectSteps": [{"systemMessage": {"systemMessage": "hello"}}]})
        );
        assert!(inject("  \n").is_none());
        let long = "가".repeat(INJECT_LIMIT);
        let injected: Value = serde_json::from_str(&inject(&long).unwrap()).unwrap();
        let text = injected["injectSteps"][0]["systemMessage"]["systemMessage"]
            .as_str()
            .unwrap();
        assert!(text.len() <= INJECT_LIMIT && text.chars().all(|c| c == '가'));
    }

    #[test]
    fn an_event_names_its_conversation_only_when_it_is_an_agy_id() {
        let event = Event::read(
            json!({"conversationId": PARENT, "invocationNum": 0, "initialNumSteps": 3})
                .to_string()
                .as_bytes(),
            false,
        );
        assert_eq!(event.conversation.as_deref(), Some(PARENT));
        assert_eq!(event.invocation, Some(0));
        for id in [
            "",
            "../../etc",
            &PARENT.to_uppercase(),
            &format!("{PARENT}x"),
        ] {
            let read = Event::read(json!({"conversationId": id}).to_string().as_bytes(), false);
            assert_eq!(read.conversation, None, "{id}");
        }
        assert_eq!(
            Event::read(br#"{"conversationId":"#, false),
            Event::default()
        );
        let whole = json!({"conversationId": PARENT}).to_string();
        assert_eq!(Event::read(whole.as_bytes(), true), Event::default());
    }

    /// A process table: each pid's parent (or the error asking for it),
    /// start time and folder; a pid missing is a process gone.
    struct Table(Vec<(u32, std::io::Result<u32>, u64, &'static str)>);

    impl Processes for Table {
        fn parent_of(&self, pid: u32) -> std::io::Result<u32> {
            match self.0.iter().find(|row| row.0 == pid) {
                Some((_, Ok(parent), _, _)) => Ok(*parent),
                Some((_, Err(error), _, _)) => Err(std::io::Error::from(error.kind())),
                None => Err(std::io::ErrorKind::NotFound.into()),
            }
        }
        fn start_time(&self, pid: u32) -> std::io::Result<u64> {
            let row = self.0.iter().find(|row| row.0 == pid);
            row.map(|row| row.2)
                .ok_or_else(|| std::io::ErrorKind::NotFound.into())
        }
    }

    impl Table {
        fn folder_of(&self, pid: u32) -> std::io::Result<PathBuf> {
            match self.0.iter().find(|row| row.0 == pid) {
                Some((_, _, _, "")) => Err(std::io::ErrorKind::PermissionDenied.into()),
                Some((_, _, _, folder)) => Ok(PathBuf::from(folder)),
                None => Err(std::io::ErrorKind::NotFound.into()),
            }
        }
    }

    /// The Windows chain: the helper, PowerShell, `cmd /c`, agy, and above
    /// agy a parent that may have exited.
    fn windows_chain(above_agy: Option<u32>) -> Table {
        let mut rows = vec![
            (40, Ok(30), 40, "C:/hook"),
            (30, Ok(20), 30, "C:/gemini/config"),
            (20, Ok(10), 20, "C:/gemini/config"),
            (
                10,
                above_agy.ok_or_else(|| std::io::ErrorKind::NotFound.into()),
                10,
                "C:/work",
            ),
        ];
        if let Some(pid) = above_agy {
            rows.push((pid, Ok(1), 1, "C:/"));
        }
        Table(rows)
    }

    #[test]
    fn agys_folder_is_read_or_nothing_is_told() {
        // agy's parent exited: the walk ends there, with agy's folder read.
        let folders = ancestors(40, &windows_chain(None), 3, Table::folder_of).unwrap();
        assert_eq!(
            folders,
            ["C:/gemini/config", "C:/gemini/config", "C:/work"].map(PathBuf::from)
        );
        assert_eq!(
            ancestors(40, &windows_chain(Some(7)), 3, Table::folder_of)
                .unwrap()
                .len(),
            4
        );

        // agy itself is gone: only the wrappers' folders were read.
        let mut gone = windows_chain(None);
        gone.0.retain(|row| row.0 != 10);
        assert_eq!(ancestors(40, &gone, 3, Table::folder_of), None);
        // The tree ends at the root below agy's level.
        let mut orphan = windows_chain(None);
        orphan.0[1].1 = Ok(1);
        assert_eq!(ancestors(40, &orphan, 3, Table::folder_of), None);
        // A parent that cannot be read, whose folder cannot be read, or that
        // started after its child is not told.
        let mut refused = windows_chain(None);
        refused.0[1].1 = Err(std::io::ErrorKind::PermissionDenied.into());
        assert_eq!(ancestors(40, &refused, 3, Table::folder_of), None);
        let mut hidden = windows_chain(None);
        hidden.0[3].3 = "";
        assert_eq!(ancestors(40, &hidden, 3, Table::folder_of), None);
        let mut reused = windows_chain(None);
        reused.0[3].2 = 50;
        assert_eq!(ancestors(40, &reused, 3, Table::folder_of), None);

        // On macOS and Linux agy is the hook's parent.
        assert_eq!(
            ancestors(20, &windows_chain(None), 1, Table::folder_of).unwrap(),
            ["C:/work"].map(PathBuf::from)
        );
    }

    #[test]
    fn a_folder_that_cannot_be_looked_up_leaves_the_answer_untold_unless_another_matches() {
        let folders = ["/work", "/gemini/config"].map(PathBuf::from);
        let same = |workspace: &Path, folder: &Path| match workspace.to_str().unwrap() {
            "/gone" => Err(std::io::ErrorKind::NotFound.into()),
            _ => Ok(workspace == folder),
        };
        let named = |workspaces: &[&str]| {
            let workspaces: Vec<String> = workspaces.iter().map(|w| w.to_string()).collect();
            named_among(&workspaces, &folders, same)
        };
        assert_eq!(named(&["/elsewhere"]), Some(false));
        assert_eq!(named(&["/elsewhere", "/work"]), Some(true));
        assert_eq!(named(&["/gone", "/work"]), Some(true));
        assert_eq!(named(&["/gone", "/elsewhere"]), None);
        assert_eq!(named(&[]), None);
    }

    #[test]
    fn an_event_names_its_folders_and_one_of_another_shape_names_none() {
        let read = |paths: Value| {
            Event::read(
                json!({"conversationId": PARENT, "workspacePaths": paths})
                    .to_string()
                    .as_bytes(),
                false,
            )
        };
        assert_eq!(
            read(json!(["/a", "/b"])).workspaces,
            Some(vec!["/a".to_owned(), "/b".to_owned()])
        );
        for other in [json!("['/a']"), json!(["/a", 1]), json!(null)] {
            let event = read(other.clone());
            assert_eq!(event.workspaces, None, "{other}");
            assert_eq!(event.conversation.as_deref(), Some(PARENT), "{other}");
        }
    }

    #[test]
    fn an_event_says_whether_the_operator_prompted_its_conversation() {
        let read = |input: Value| {
            Event::read(
                json!({"conversationId": PARENT, "lastUserInput": input})
                    .to_string()
                    .as_bytes(),
                false,
            )
            .prompted
        };
        assert_eq!(read(json!("Fix the test")), Some(true));
        // agy 1.5.9 sends a subagent's every event an empty one.
        assert_eq!(read(json!("")), Some(false));
        // An agy older than the field says nothing either way.
        assert_eq!(read(Value::Null), None);
    }

    /// The prompt hook names the prompt it runs for by its digest, so the
    /// core knows a bell's turn from the operator's own (with-hide/hide#2580).
    #[test]
    fn an_event_carries_the_prompt_it_runs_for() {
        let read = |input: Value| {
            Event::read(
                json!({"conversationId": PARENT, "invocationNum": 0, "lastUserInput": input})
                    .to_string()
                    .as_bytes(),
                false,
            )
            .prompt
        };
        assert_eq!(read(json!("Fix the test")).as_deref(), Some("Fix the test"));
        assert_eq!(
            read(json!("<USER_REQUEST>\nFix the test\n</USER_REQUEST>")).as_deref(),
            Some("Fix the test")
        );
        assert_eq!(read(json!("")), None);
        assert_eq!(read(Value::Null), None);
    }

    /// The first step agy writes for a subagent `parent` started.
    fn started_by(parent: &str) -> Value {
        json!({
            "step_index": 0, "source": "SYSTEM", "type": "SYSTEM_MESSAGE", "status": "DONE",
            "content": format!("The following is a <SYSTEM_MESSAGE> not actually sent by the user.\n\n<SYSTEM_MESSAGE>\n[Message] timestamp=2026-10-16T04:53:25Z sender={parent} priority=MESSAGE_PRIORITY_HIGH content=Run it.\n</SYSTEM_MESSAGE>"),
        })
    }

    #[test]
    fn a_subagent_is_told_by_the_message_its_parent_sent() {
        let home = tempfile::tempdir().unwrap();
        write_transcript(home.path(), CHILD, &[started_by(PARENT)]);
        write_transcript(
            home.path(),
            PARENT,
            &[
                json!({"step_index": 0, "type": "USER_INPUT", "content": "<USER_REQUEST>\nhi\n</USER_REQUEST>"}),
            ],
        );
        // A subagent the subagent started counts under the pane's own
        // conversation, the one the pane's agent reports.
        let grandchild = "c0c0c0c0-0000-4000-8000-000000000003";
        write_transcript(home.path(), grandchild, &[started_by(CHILD)]);
        let now = Instant::now();
        assert_eq!(root_of(home.path(), CHILD, now).as_deref(), Some(PARENT));
        assert_eq!(
            root_of(home.path(), grandchild, now).as_deref(),
            Some(PARENT)
        );
        assert_eq!(root_of(home.path(), PARENT, now), None);
        // What the parent asked is the message's words; the parent's own
        // conversation was asked nothing.
        assert_eq!(
            subagent_task(home.path(), CHILD).as_deref(),
            Some("Run it.")
        );
        assert_eq!(subagent_task(home.path(), PARENT), None);
        // No transcript before the deadline: a conversation of its own.
        let missing = "00000000-0000-4000-8000-000000000000";
        let waited = Instant::now();
        assert_eq!(
            root_of(home.path(), missing, waited + Duration::from_millis(60)),
            None
        );
        assert!(waited.elapsed() >= Duration::from_millis(60));
    }

    #[test]
    fn a_subagent_is_told_past_the_steps_hooks_injected_at_its_start() {
        let home = tempfile::tempdir().unwrap();
        // agy 1.5.9: what a hook injected at the subagent's start comes
        // first, and the parent's message lands only after its first model
        // call.
        let injected = json!({
            "step_index": 0, "source": "SYSTEM_SDK", "type": "SYSTEM_MESSAGE",
            "content": "<SYSTEM_MESSAGE>\nThe following system message was injected by a SessionStart hook:\nInside Hide\n</SYSTEM_MESSAGE>",
        });
        write_transcript(home.path(), CHILD, std::slice::from_ref(&injected));
        let now = Instant::now();
        assert_eq!(root_of(home.path(), CHILD, now), None);
        assert_eq!(subagent_task(home.path(), CHILD), None);

        let mut message = started_by(PARENT);
        message["step_index"] = json!(1);
        write_transcript(home.path(), CHILD, &[injected, message]);
        assert_eq!(root_of(home.path(), CHILD, now).as_deref(), Some(PARENT));
        assert_eq!(
            subagent_task(home.path(), CHILD).as_deref(),
            Some("Run it.")
        );

        // The pane's own conversation opens with the operator's prompt, and
        // the replies its subagents send it later name no parent of it.
        let mut reply = started_by(CHILD);
        reply["step_index"] = json!(6);
        write_transcript(
            home.path(),
            PARENT,
            &[
                json!({"step_index": 0, "source": "USER_EXPLICIT", "type": "USER_INPUT", "content": "<USER_REQUEST>\nhi\n</USER_REQUEST>"}),
                reply,
            ],
        );
        assert_eq!(root_of(home.path(), PARENT, now), None);
        assert_eq!(subagent_task(home.path(), PARENT), None);
    }

    /// The nearest agy's own argument says the account: one the operator ran
    /// by hand with it, and none for one an account's agent ran without it.
    #[test]
    fn an_agy_is_in_the_account_its_own_arguments_name() {
        let absolute = |name: &str| std::env::temp_dir().join(name).display().to_string();
        let started = |programs: &[&[&str]]| {
            let owned = |argv: &&[&str]| argv.iter().map(|word| (*word).to_owned()).collect();
            started_in(
                &programs.iter().map(owned).collect::<Vec<_>>(),
                "--gemini_dir",
            )
        };
        let (one, two) = (absolute("one"), absolute("two"));
        let joined = format!("--gemini_dir={one}");
        assert_eq!(
            started(&[&["/bin/agy", &joined, "-p", "hi"]]),
            Some(Some(one.clone()))
        );
        assert_eq!(started(&[&["agy", "--gemini_dir", &two]]), Some(Some(two)));
        assert_eq!(started(&[&["agy"], &["agy", &joined]]), Some(None));
        // A prompt that names the option is no argument.
        assert_eq!(started(&[&["agy", "--", &joined]]), Some(None));
        assert_eq!(
            started(&[&["sh", "-c", "hook"], &["agy", &joined]]),
            Some(Some(one))
        );
        assert_eq!(started(&[&["agy", "--gemini_dir=here"]]), None);
        assert_eq!(started(&[&["zsh"], &["login"]]), None);
    }

    #[test]
    fn a_hook_reads_the_conversations_of_the_account_its_agy_runs_in() {
        let home = tempfile::tempdir().unwrap();
        let brain = |folder: &Path| Some(folder.join("antigravity-cli").join("brain"));
        assert_eq!(
            sessions_of(home.path(), |_| None),
            brain(&home.path().join(".gemini"))
        );
        let account = home.path().join("accounts").join("agy");
        let named = |name: &str| (name == "AGY_ACCOUNT_DIR").then(|| account.clone().into());
        assert_eq!(sessions_of(home.path(), named), brain(&account));
        assert_eq!(
            sessions_of(home.path(), |_| Some("accounts/agy".into())),
            None
        );
    }

    #[test]
    fn the_prompt_is_the_last_user_request_of_the_tail() {
        let home = tempfile::tempdir().unwrap();
        write_transcript(
            home.path(),
            PARENT,
            &[
                json!({"step_index": 0, "type": "USER_INPUT", "content": "<USER_REQUEST>\nfirst\n</USER_REQUEST>\n<ADDITIONAL_METADATA>\nlocal time\n</ADDITIONAL_METADATA>"}),
                json!({"step_index": 1, "type": "PLANNER_RESPONSE", "content": "ok"}),
                json!({"step_index": 2, "type": "USER_INPUT", "content": "<USER_REQUEST>\nsecond prompt\n</USER_REQUEST>"}),
                json!({"step_index": 3, "type": "SYSTEM_MESSAGE", "content": "injected"}),
            ],
        );
        assert_eq!(
            last_prompt(home.path(), PARENT).as_deref(),
            Some("second prompt")
        );
        assert_eq!(request_text("plain"), "plain");
        assert_eq!(last_prompt(home.path(), CHILD), None);
    }
}
