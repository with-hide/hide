//! The per-pane subagent count the hook keeps between invocations.
//!
//! A hook script is stateless: it is started fresh for every event and knows
//! only its environment. The count therefore lives here, keyed by
//! the pane the environment names ([`crate::pane::from_env`]), one record per session the pane's hooks heard from, and
//! is reported to the core after the events that change it
//! ([`crate::report`]; PRD D-53, PRD engine-bundle-1 D-7).
//!
//! A pane runs more than one session's hooks when the operator's own hook
//! starts `claude -p` in the pane's environment; that session gets a record
//! of its own, so it never resets the pane's. Which record is the pane's
//! agent is the core's to say, from the session recorded for the pane.

use std::collections::HashSet;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::memory::StartOwed;
use crate::report::{
    HookSubagent, HookTurn, SUBAGENT_KIND_LIMIT, SUBAGENT_TASK_LIMIT, subagent_words,
};
use crate::runtime::{AgentRuntime, HOOK_VERSION, HookEvent};

/// The most subagents one session may have running at once, and the most
/// finished ones it remembers by id. A record is read and rewritten whole by
/// every event, so it is bounded; crossing the running cap is a failed hook
/// event the pane's last report failure shows, not a larger record.
const RUNNING_LIMIT: usize = 256;
const FINISHED_LIMIT: usize = 256;
/// The subagents a session's main agent asked for that have not started yet
/// ([`Told::asked`]); past it the oldest ask is dropped, since a start that
/// never came leaves its ask behind until the turn ends.
const ASKED_LIMIT: usize = 16;
/// The sessions one pane's file keeps; the one heard from least recently
/// goes first. The core's facts keep the same sessions by this constant
/// (`hide-core`'s `agent_hooks::facts`).
pub const SESSIONS_PER_PANE: usize = 8;

/// What one pane's session has spawned.
///
/// `blocked` is deliberately absent rather than zero: neither shipped runtime
/// reports a blocked subagent, and drawing a zero would claim knowledge the
/// adapter does not have (PRD B32, D-53).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct PaneCounters {
    #[serde(default)]
    pub working: u32,
    #[serde(default)]
    pub done: u32,
}

/// One session's record in its pane's file: the counts, who reported them,
/// and the turn its hook last reported.
///
/// `version` is the hook version of the helper that wrote it, `agent` the
/// adapter id of the runtime that reported, and `session` the agent's own id
/// of the session, when the hook's input named it.
///
/// `running` and `finished` are the subagents an agent names by id: a start
/// puts an id in `running`, with what the event said of it and when, its stop
/// moves it to `finished` once, and a repeated stop or the stop of an id that
/// never started changes nothing. `working` counts the subagents of an agent
/// whose events carry no id. `asked` are the subagents the main agent asked
/// for that have not started yet, which a start of the same kind takes its
/// task from ([`Told::asked`]).
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
struct Record {
    #[serde(default)]
    working: u32,
    #[serde(default)]
    done: u32,
    #[serde(default)]
    version: Option<u32>,
    #[serde(default)]
    agent: Option<String>,
    #[serde(default)]
    session: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "running_entries"
    )]
    running: Vec<HookSubagent>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    finished: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    asked: Vec<Asked>,
    /// The turn the last report said, so a tool event reports only a move.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    turn: Option<HookTurn>,
    /// The calls whose permission the operator has not answered yet
    /// ([`ToolCall::key`]), oldest first: the session's own and its
    /// subagents'. Each stands until its call ends or the session file
    /// records its result, whatever the turn does; a turn's end does not
    /// close a background subagent's dialog.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    waiting: Vec<String>,
    /// What the session's start did not give its agent and a later prompt
    /// still owes it ([`crate::memory::StartOwed`]): kept by the session's
    /// own start and prompt hooks ([`owe_start`]) through every [`change`]
    /// of the session. A plugin's totals ([`store`]) carry none: its plugin
    /// asks for the index again with each prompt.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    start_owed: Option<StartOwed>,
    /// The digest of the session's last prompt while its hook could not ask
    /// what the prompt brings: the turn's next tool call or its end asks it
    /// again ([`take_prompt_owed`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    prompt_owed: Option<String>,
}

/// A subagent the main agent asked for that has not started yet: the kind it
/// asked for, when it named one, and the task it gave.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
struct Asked {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    kind: Option<String>,
    task: String,
}

/// A record's running subagents, each as the id alone a helper before
/// [`HookSubagent`] wrote or as the whole entry.
fn running_entries<'de, D>(deserializer: D) -> Result<Vec<HookSubagent>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Entry {
        Id(String),
        Whole(HookSubagent),
    }
    Ok(Vec::<Entry>::deserialize(deserializer)?
        .into_iter()
        .map(|entry| match entry {
            Entry::Id(id) => HookSubagent {
                id,
                ..HookSubagent::default()
            },
            Entry::Whole(subagent) => subagent,
        })
        .collect())
}

/// What an event said of its subagents beyond which one started or stopped:
/// what the one it starts is, a subagent the main agent asks for, and the
/// tasks it names for running ones by id. All of it is the agent's own words,
/// made one short line before it is kept ([`subagent_words`]).
#[derive(Clone, Copy, Debug, Default)]
pub struct Told<'a> {
    /// The kind of the subagent the event starts (Claude Code's
    /// `agent_type`).
    pub kind: Option<&'a str>,
    /// The task of the subagent the event starts, when the event says it
    /// (Antigravity's first message).
    pub task: Option<&'a str>,
    /// A subagent the main agent asks for and that has not started yet, its
    /// kind and its task (Claude Code's `Agent` call, whose `description` no
    /// `SubagentStart` carries): the next start of that kind takes the task.
    pub asked: Option<(Option<&'a str>, &'a str)>,
    /// Tasks the event names for subagents by id (Claude Code's
    /// `background_tasks`, Codex's agent paths), for running ones that have
    /// none yet.
    pub tasks: &'a [(String, String)],
}

impl Record {
    fn counters(&self) -> PaneCounters {
        PaneCounters {
            working: self
                .working
                .saturating_add(u32::try_from(self.running.len()).unwrap_or(u32::MAX)),
            done: self.done,
        }
    }

    /// Whether this record is `who`'s: the same runtime, and the same
    /// session when both name one. An event that names none is the runtime's
    /// last session, as a record that names none is taken by the first that
    /// does.
    fn is(&self, who: Reporter<'_>) -> bool {
        self.agent.as_deref() == who.agent
            && match (who.session, self.session.as_deref()) {
                (Some(event), Some(kept)) => event == kept,
                _ => true,
            }
    }
}

/// A pane's file: its sessions' records, the last heard from last.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
struct PaneFile {
    sessions: Vec<Record>,
}

impl PaneFile {
    /// A file as written, or one record of a helper that kept one per pane.
    fn decode(raw: &[u8]) -> serde_json::Result<Self> {
        serde_json::from_slice::<Self>(raw).or_else(|_| {
            serde_json::from_slice::<Record>(raw).map(|record| Self {
                sessions: vec![record],
            })
        })
    }
}

/// Who is reporting a pane's counts: the runtime's adapter id, and the
/// session the hook's input named, when it did.
///
/// A session the hook could not read stays unknown rather than carried over
/// from an earlier event of the pane, except by an event that changes no
/// count ([`Change::None`]), which is not evidence of a different session.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Reporter<'a> {
    pub agent: Option<&'a str>,
    pub session: Option<&'a str>,
}

/// Where the counts live, under the pane records of this process's
/// installation ([`crate::route::pane_records`]): Hide's own directory, never
/// the runtime's, and never another installation's part of it.
///
/// A state route this process cannot read is its own error rather than the
/// account's folder, so a hook writes nowhere rather than into another
/// daemon's records (engineering rule 4).
pub fn state_directory(home: &Path) -> io::Result<PathBuf> {
    Ok(state_directory_in(&crate::route::pane_records(home)?))
}

/// [`state_directory`] under the pane records folder named directly: one
/// installation's, as a node, a first run of its core or a test names it.
pub fn state_directory_in(pane_records: &Path) -> PathBuf {
    pane_records.join("panes")
}

fn record_path(home: &Path, pane_id: &str) -> io::Result<PathBuf> {
    Ok(record_path_in(&crate::route::pane_records(home)?, pane_id))
}

fn record_path_in(pane_records: &Path, pane_id: &str) -> PathBuf {
    crate::route::pane_file(&state_directory_in(pane_records), pane_id)
}

/// How long one event waits for another event of the same pane to finish its
/// update. Parallel subagents start and stop together, and an update read
/// before another one's write would lose that one.
const LOCK_WAIT: Duration = Duration::from_millis(1_000);

/// One change an event makes to a pane's counts.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Change<'a> {
    /// A session started. The record already is that session's when the event
    /// names it; an event that names none starts the record over.
    SessionStarted,
    /// A new process took the session over: a `SessionStart` from `startup`
    /// or `resume`. The old process's subagents ended with it without a
    /// `SubagentStop`, so none is working any more and none is counted done;
    /// otherwise it is [`Change::SessionStarted`].
    Reopened,
    /// The agent compacted its conversation: a `SessionStart` from `compact`,
    /// which it sends in the middle of a turn as much as at rest. The session,
    /// its turn, its open approvals and its subagents go on; only what a
    /// subagent was asked for is forgotten.
    Compacted,
    /// One subagent started: by id when the agent names it, and a subagent that
    /// stopped and is running again is not counted done any more.
    Started(Option<&'a str>),
    /// One subagent stopped: a known id moves from working to done once.
    Stopped(Option<&'a str>),
    /// A subagent's own tool call, or agy's own model call: it works, as
    /// [`Change::Started`] says, and the event reports only when that moved a
    /// count. A Codex follow-up task to a finished subagent sends no
    /// `SubagentStart`, and its tool calls come before its `SubagentStop`;
    /// an agy subagent is known only from its second model call.
    Working(&'a str),
    /// The turn ended with this many subagents still running, for an agent
    /// that names none by id: none for an agent whose subagents end with its
    /// turn, and the background ones Grok lists for a turn that leaves them
    /// running.
    Settled { running: u32 },
    /// The turn ended and the agent listed the subagents that still run. A
    /// subagent it no longer lists ended without a stop reaching the hook, and
    /// is no longer working; it is not counted done, since nothing said it
    /// finished.
    Listed { running: &'a [String] },
    /// The main turn ended and Codex's session file says the main agent
    /// stopped these subagents during it
    /// ([`hide_session::calls::codex_subagents_stopped_in_turn`]), which sends
    /// no `SubagentStop`: they are no longer working, and are not counted
    /// done, since they did not finish.
    Ended { ids: &'a [String] },
    /// The event changes no count; the pane's counts are only republished.
    None,
}

impl<'a> Change<'a> {
    /// The change one event of a six-event runtime makes, from what its input
    /// said.
    ///
    /// Both runtimes name each subagent, and in both a background subagent
    /// outlives its parent's turn (measured: the turn's `Stop` fires before
    /// the subagent's `SubagentStop`), so no `Stop` sweeps. Claude Code lists
    /// the ones still running when a turn ends; a `Stop` without that list
    /// changes nothing rather than guessing. Codex lists none, and a
    /// subagent its main agent stops sends no `SubagentStop`, so its main
    /// turn's end, a `Stop` or an `Interrupt`, ends the subagents the session
    /// file says the turn stopped (`stopped`, [`Change::Ended`]); a file that
    /// could not be read changes nothing. A follow-up task to a finished Codex
    /// subagent sends no `SubagentStart`: the older tools open each of its
    /// turns with a `UserPromptSubmit` that names it, and its tool calls name
    /// it with either. A `SessionStart` from `startup` or `resume` is a new
    /// process of the agent, which runs none of the old one's subagents, and
    /// one from `compact` starts nothing.
    pub fn of(
        runtime: Option<AgentRuntime>,
        event: HookEvent,
        input: &'a SubagentInput,
        stopped: Option<&'a [String]>,
    ) -> Self {
        match event {
            HookEvent::SessionStart => match input.source.as_deref() {
                Some("startup" | "resume") => Self::Reopened,
                Some("compact") => Self::Compacted,
                _ => Self::SessionStarted,
            },
            HookEvent::UserPromptSubmit if input.subagent.is_some() => {
                Self::Started(input.subagent.as_deref())
            }
            HookEvent::Stop | HookEvent::Interrupt
                if runtime == Some(AgentRuntime::Codex) && input.subagent.is_none() =>
            {
                stopped.map_or(Self::None, |ids| Self::Ended { ids })
            }
            HookEvent::PreToolUse if runtime == Some(AgentRuntime::Codex) => {
                input.subagent.as_deref().map_or(Self::None, Self::Working)
            }
            HookEvent::UserPromptSubmit
            | HookEvent::PreToolUse
            | HookEvent::PostToolUse
            | HookEvent::PostToolUseFailure
            | HookEvent::PermissionRequest
            | HookEvent::Notification
            | HookEvent::Interrupt
            // A refused turn lists no subagents; their counts stand until the
            // session's next `Stop`.
            | HookEvent::StopFailure => Self::None,
            HookEvent::SubagentStart => Self::Started(input.subagent.as_deref()),
            HookEvent::SubagentStop => Self::Stopped(input.subagent.as_deref()),
            // A subagent's own turn end is not the session's.
            HookEvent::Stop if input.subagent.is_some() => Self::None,
            HookEvent::Stop => match &input.running {
                Some(running) if runtime == Some(AgentRuntime::ClaudeCode) => {
                    Self::Listed { running }
                }
                _ => Self::None,
            },
        }
    }
}

/// What a six-event runtime's hook input says about the subagent count: the
/// session it came from, the subagent it is about, and the subagents that
/// were running when a turn ended.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct SubagentInput {
    pub session: Option<String>,
    pub subagent: Option<String>,
    /// The ids Claude Code's `background_tasks` lists as running subagents,
    /// when the input has that list.
    pub running: Option<Vec<String>>,
    /// The task `background_tasks` gives each running subagent it lists
    /// (`description`), by id.
    pub tasks: Vec<(String, String)>,
    /// How many tasks that are not subagents `background_tasks` lists as
    /// running (a shell the agent started in the background), when the input
    /// has that list: the turn waits on them as it ends.
    pub background: Option<u32>,
    /// The kind of subagent the event is about (`agent_type`).
    pub kind: Option<String>,
    /// The turn the event is about (Codex's `turn_id`).
    pub turn: Option<String>,
    /// What started the session, for a `SessionStart` (`startup`, `resume`,
    /// `clear`, `compact`, ...).
    pub source: Option<String>,
    /// The session file the agent keeps (`transcript_path`): the main
    /// agent's, in a subagent's event too, except a Codex subagent's start
    /// and its own tool calls, which name the subagent's own (Codex 0.169.0).
    pub transcript: Option<PathBuf>,
}

impl SubagentInput {
    /// The subagents Codex's session file says the main agent stopped during
    /// the main turn this event ends: read for a Codex `Stop` or `Interrupt`
    /// of the main agent only, and `None` for any other event. An input cut
    /// off before it named the file and the turn, or a file that could not be
    /// read, is the error, which the caller records as the pane's report
    /// failure while the counts stay as the hooks left them.
    pub fn stopped(
        &self,
        runtime: Option<AgentRuntime>,
        event: HookEvent,
    ) -> Option<Result<Vec<String>, String>> {
        let ends_main_turn = runtime == Some(AgentRuntime::Codex)
            && matches!(event, HookEvent::Stop | HookEvent::Interrupt)
            && self.subagent.is_none();
        if !ends_main_turn {
            return None;
        }
        let (Some(transcript), Some(turn)) = (self.transcript.as_deref(), self.turn.as_deref())
        else {
            return Some(Err(
                "the turn end's input named no session file or turn, so the subagents its \
                 main agent stopped were not read"
                    .to_owned(),
            ));
        };
        Some(
            hide_session::calls::codex_subagents_stopped_in_turn(transcript, turn).map_err(
                |error| {
                    format!(
                        "the main session file could not be read at the turn's end, so the \
                         subagents its main agent stopped were not read: {error}"
                    )
                },
            ),
        )
    }
}

impl SubagentInput {
    /// Reads the input whole. One that was cut off or cannot be read names
    /// nothing, which the counts treat as an event of an unknown session.
    pub fn read(payload: &[u8], truncated: bool) -> Self {
        #[derive(Deserialize)]
        struct Task {
            id: Option<String>,
            #[serde(rename = "type")]
            kind: Option<String>,
            status: Option<String>,
            description: Option<String>,
        }
        #[derive(Deserialize)]
        struct Input {
            session_id: Option<String>,
            agent_id: Option<String>,
            agent_type: Option<String>,
            background_tasks: Option<Vec<Task>>,
            turn_id: Option<String>,
            transcript_path: Option<PathBuf>,
            source: Option<String>,
        }
        let Some(input) = (!truncated)
            .then(|| serde_json::from_slice::<Input>(payload).ok())
            .flatten()
        else {
            return Self::default();
        };
        let background = input.background_tasks.as_ref().map(|tasks| {
            let running = tasks.iter().filter(|task| {
                task.status.as_deref() == Some("running")
                    && task.kind.as_deref().is_some_and(|kind| kind != "subagent")
            });
            u32::try_from(running.count()).unwrap_or(u32::MAX)
        });
        let running: Option<Vec<Task>> = input.background_tasks.map(|tasks| {
            tasks
                .into_iter()
                .filter(|task| {
                    task.kind.as_deref() == Some("subagent")
                        && task.status.as_deref() == Some("running")
                        && task.id.as_deref().is_some_and(valid_subagent)
                })
                .collect()
        });
        Self {
            session: input
                .session_id
                .filter(|id| crate::delivery::valid_session(id)),
            subagent: input.agent_id.filter(|id| valid_subagent(id)),
            tasks: running
                .iter()
                .flatten()
                .filter_map(|task| Some((task.id.clone()?, task.description.clone()?)))
                .collect(),
            running: running.map(|tasks| tasks.into_iter().filter_map(|task| task.id).collect()),
            background,
            kind: input.agent_type,
            turn: input.turn_id,
            source: input.source,
            transcript: input.transcript_path,
        }
    }
}

/// The session an event's input names, from the bytes that arrived when
/// the input was cut at the read limit: `session_id` comes first.
pub fn session_named(payload: &[u8], truncated: bool) -> Option<String> {
    if !truncated {
        return SubagentInput::read(payload, false).session;
    }
    prefix_string(payload, "session_id")
        .filter(|id| crate::delivery::valid_session(id))
        .map(str::to_owned)
}

fn valid_subagent(id: &str) -> bool {
    !id.is_empty() && id.len() <= 128 && !id.chars().any(char::is_control)
}

/// What a change did to its session's record.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Applied {
    /// The session's counts after the change.
    pub counters: PaneCounters,
    /// Whether the change moved the session's counts.
    pub counted: bool,
    /// The turn the session's last report said, before this change.
    pub previous_turn: Option<HookTurn>,
    /// Whether the turn or the open approvals moved.
    pub moved: bool,
    /// The session's turn after the change.
    pub turn: Option<HookTurn>,
    /// The session's open approvals after the change.
    pub waiting: Vec<String>,
    /// The subagents the session runs by id after the change, oldest first.
    pub subagents: Vec<HookSubagent>,
}

/// What one hook event says of its session's turn and the operator's open
/// approvals ([`apply`]).
#[derive(Clone, Copy, Debug)]
pub enum Said<'a> {
    /// Nothing of either: a count, a session start.
    Nothing,
    /// The turn the event says: a prompt, a `Stop`, an interrupt, a
    /// notification, a permission request that names no call.
    Turn(HookTurn),
    /// A permission request that names the call it asks about.
    Asks(&'a str),
    /// One of the session's tool events, its subagents' included.
    Tool {
        event: HookEvent,
        call: &'a ToolCall,
    },
}

/// The most approvals one session keeps open at once; crossing it is a
/// failed hook event the pane's last report failure shows.
pub const WAITING_LIMIT: usize = 16;

/// Folds what an event says into the session's turn and open approvals.
///
/// A prompt and an interrupt close every dialog, since the operator is back
/// at the prompt; a `Stop` ends the turn and leaves a background subagent's
/// dialog open, and so does the prompt that rests after it (Claude Code's
/// `idle_prompt`), which says nothing of the subagent's call
/// (with-hide/hide#3443). A rest while the turn still runs is an interrupt,
/// as the core reads it (`agent_hooks::facts`). A request that names its call
/// opens that call's approval and leaves the turn alone; one that names none
/// (Codex, a notification) makes the turn wait while no named one is open.
/// A tool event ends the approval of the call it ends, its subagent's
/// included; a call of the session's own after a
/// turn that ended, rested or waited on nothing named runs the turn again.
fn fold_said(record: &mut Record, said: Said<'_>) -> io::Result<()> {
    match said {
        Said::Nothing => {}
        Said::Turn(HookTurn::Working) => {
            record.turn = Some(HookTurn::Working);
            record.waiting.clear();
        }
        Said::Turn(HookTurn::Idle) => {
            if matches!(record.turn, Some(HookTurn::Working | HookTurn::Waiting)) {
                record.waiting.clear();
            }
            record.turn = Some(HookTurn::Idle);
        }
        Said::Turn(HookTurn::Done) => record.turn = Some(HookTurn::Done),
        Said::Turn(HookTurn::Waiting) => {
            if record.waiting.is_empty() {
                record.turn = Some(HookTurn::Waiting);
            }
        }
        Said::Asks(call) => {
            if !record.waiting.iter().any(|open| open == call) {
                if record.waiting.len() >= WAITING_LIMIT {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidInput,
                        format!("a session has more than {WAITING_LIMIT} open approvals"),
                    ));
                }
                record.waiting.push(call.to_owned());
            }
        }
        Said::Tool { event, call } => {
            if matches!(
                event,
                HookEvent::PostToolUse | HookEvent::PostToolUseFailure
            ) && let Some(at) = record.waiting.iter().position(|open| call.ends(open))
            {
                record.waiting.remove(at);
            }
            if !call.subagent
                && matches!(
                    record.turn,
                    Some(HookTurn::Done | HookTurn::Idle | HookTurn::Waiting)
                )
            {
                record.turn = Some(HookTurn::Working);
            }
        }
    }
    Ok(())
}

/// One session's record as a reader outside the hook sees it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SessionRecord {
    pub agent: String,
    pub version: u32,
    pub session: Option<String>,
    pub counters: PaneCounters,
    /// The turn its last report said: a turn that stands at `Working` or
    /// `Waiting` in a pane whose agent no longer runs was cut off (PRD
    /// engine-bundle-4-herdr-removal D-22).
    pub turn: Option<HookTurn>,
    /// The subagents it runs by id, oldest first, as a report lists them.
    pub subagents: Vec<HookSubagent>,
}

impl SessionRecord {
    fn of(record: &Record) -> Option<Self> {
        Some(Self {
            agent: record.agent.clone()?,
            version: record.version?,
            session: record.session.clone(),
            counters: record.counters(),
            turn: record.turn,
            subagents: crate::report::reported_subagents(&record.running),
        })
    }
}

/// The records of `pane_id`'s file of this process's installation, oldest
/// first; none for a pane no hook wrote, for a file that cannot be read, and
/// for a records folder whose route does not resolve.
pub fn records(home: &Path, pane_id: &str) -> Vec<SessionRecord> {
    crate::route::pane_records(home)
        .map_or_else(|_| Vec::new(), |records| records_in(&records, pane_id))
}

/// [`records`] in a records folder named directly, as a first run of the
/// core or the engine that reads them as `hook_records` resolves it.
pub fn records_in(records: &Path, pane_id: &str) -> Vec<SessionRecord> {
    read_file_in(records, pane_id).map_or_else(
        |_| Vec::new(),
        |file| file.sessions.iter().filter_map(SessionRecord::of).collect(),
    )
}

/// Every pane's records, oldest first, by the pane id its file is named for
/// (`w7B_pM.json` for `w7B:pM`), at most `limit` panes. A core that has no
/// facts of its own yet reads them once, so a pane whose agent last reported
/// before the hooks reported to the core keeps its connection.
/// A pane of a workspace moved from Herdr (`w`) and one the core's own engine made
/// (`h`, PRD engine-bundle-4-herdr-removal D-26) are both read: the hook
/// reads only the shape of the file's name and never the engine's ids, since
/// a pane is named by its record, not by its id. A file whose name no pane id
/// makes, or that holds no record of an agent and its version, is passed
/// over.
pub fn every_pane(home: &Path, limit: usize) -> Vec<(String, Vec<SessionRecord>)> {
    crate::route::pane_records(home)
        .map_or_else(|_| Vec::new(), |records| every_pane_in(&records, limit))
}

/// [`every_pane`] in a records folder named directly.
pub fn every_pane_in(records: &Path, limit: usize) -> Vec<(String, Vec<SessionRecord>)> {
    let Ok(entries) = fs::read_dir(state_directory_in(records)) else {
        return Vec::new();
    };
    let mut panes = Vec::new();
    for path in entries.flatten().map(|entry| entry.path()) {
        if panes.len() >= limit {
            break;
        }
        let Some(pane_id) = path
            .file_name()
            .and_then(|name| name.to_str())
            .and_then(|name| name.strip_suffix(".json"))
            .and_then(|stem| stem.split_once('_'))
            .filter(|(workspace, pane)| {
                (workspace.starts_with('w') || workspace.starts_with('h'))
                    && pane.starts_with('p')
                    && !pane.contains('_')
            })
            .map(|(workspace, pane)| format!("{workspace}:{pane}"))
        else {
            continue;
        };
        let Ok(file) = read_file_in(records, &pane_id) else {
            continue;
        };
        let records: Vec<SessionRecord> =
            file.sessions.iter().filter_map(SessionRecord::of).collect();
        if !records.is_empty() {
            panes.push((pane_id, records));
        }
    }
    panes
}

/// What the pane's record says of `who`'s session: the runtime's last
/// session in the pane, read without a change.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct SessionState {
    /// `None` for a session that never named itself.
    pub session: Option<String>,
    /// The turn its last report said.
    pub turn: Option<HookTurn>,
    /// Its open approvals.
    pub waiting: Vec<String>,
    /// What its start still owes it ([`owe_start`]).
    pub start_owed: Option<StartOwed>,
    /// The prompt whose hook could not ask what it brings ([`owe_prompt`]).
    pub prompt_owed: Option<String>,
}

pub fn session_state(home: &Path, pane_id: &str, who: Reporter<'_>) -> Option<SessionState> {
    let file = read_file(home, pane_id).ok()?;
    let record = file.sessions.iter().rev().find(|record| record.is(who))?;
    Some(SessionState {
        session: record.session.clone(),
        turn: record.turn,
        waiting: record.waiting.clone(),
        start_owed: record.start_owed,
        prompt_owed: record.prompt_owed.clone(),
    })
}

/// Keeps `owed`, what the start of `who`'s session still owes it, in the
/// session's record of the pane's file, under the lock every change holds.
/// A session that names none has no record to keep it in, and one with
/// nothing owed and no record gets none.
pub fn owe_start(
    home: &Path,
    pane_id: &str,
    who: Reporter<'_>,
    owed: Option<StartOwed>,
) -> io::Result<()> {
    owe_start_in(&crate::route::pane_records(home)?, pane_id, who, owed)
}

/// [`owe_start`] in a records folder named directly.
pub fn owe_start_in(
    records: &Path,
    pane_id: &str,
    who: Reporter<'_>,
    owed: Option<StartOwed>,
) -> io::Result<()> {
    keep_in(records, pane_id, who, owed.is_some(), |record| {
        std::mem::replace(&mut record.start_owed, owed) != owed
    })
}

/// Keeps `digest`, the prompt `who`'s session just submitted whose hook ended
/// before it asked what the prompt brings, or with `None` that the last one
/// was asked, so an earlier prompt's is never asked in this one's turn. A
/// session that owed nothing and owes nothing costs one read and no lock.
pub fn owe_prompt(
    home: &Path,
    pane_id: &str,
    who: Reporter<'_>,
    digest: Option<&str>,
) -> io::Result<()> {
    if digest.is_none() && !owes_prompt(home, pane_id, who) {
        return Ok(());
    }
    keep_in(
        &crate::route::pane_records(home)?,
        pane_id,
        who,
        digest.is_some(),
        |record| {
            let moved = record.prompt_owed.as_deref() != digest;
            record.prompt_owed = digest.map(str::to_owned);
            moved
        },
    )
}

/// Takes what [`owe_prompt`] kept for `who`'s session, so of the hooks of one
/// batch of tool calls a single one asks. A session that owes nothing, nearly
/// every one, costs one read of the pane's file and no lock.
pub fn take_prompt_owed(
    home: &Path,
    pane_id: &str,
    who: Reporter<'_>,
) -> io::Result<Option<String>> {
    if !owes_prompt(home, pane_id, who) {
        return Ok(None);
    }
    let mut taken = None;
    keep_in(
        &crate::route::pane_records(home)?,
        pane_id,
        who,
        false,
        |record| {
            taken = record.prompt_owed.take();
            taken.is_some()
        },
    )?;
    Ok(taken)
}

fn owes_prompt(home: &Path, pane_id: &str, who: Reporter<'_>) -> bool {
    session_state(home, pane_id, who).is_some_and(|state| state.prompt_owed.is_some())
}

/// Changes what `who`'s session is owed in its record of the pane's file,
/// under the lock every change holds; `keep` says whether it moved anything,
/// and `owes` whether something is owed now. A session that names none has no
/// record to keep it in, and one with nothing owed and no record gets none.
fn keep_in(
    records: &Path,
    pane_id: &str,
    who: Reporter<'_>,
    owes: bool,
    keep: impl FnOnce(&mut Record) -> bool,
) -> io::Result<()> {
    if who.session.is_none() {
        return Ok(());
    }
    let path = record_path_in(records, pane_id);
    if !owes && !path.is_file() {
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        hide_platform::fs::private::create_dir_all(parent)?;
    }
    let held = hold_in(records, hide_platform::fs::lock::Mode::Exclusive)?;
    let mut file = read_lenient(&path);
    let at = file
        .sessions
        .iter()
        .rposition(|record| record.is(who))
        .unwrap_or_else(|| {
            // The event's own report makes the session's record after this;
            // the one written here is that record, found by its session.
            file.sessions.push(Record {
                version: Some(HOOK_VERSION),
                agent: who.agent.map(str::to_owned),
                session: who.session.map(str::to_owned),
                ..Record::default()
            });
            file.sessions.len() - 1
        });
    if !keep(&mut file.sessions[at]) {
        return Ok(());
    }
    if file.sessions.len() > SESSIONS_PER_PANE {
        file.sessions.remove(0);
    }
    write_file(&path, &file)?;
    drop(held);
    Ok(())
}

/// One tool event's call, as far as its input was read: whether a subagent
/// made it, and which call it is (`key`), the tool's name and a digest of its
/// input. An input cut at the read limit names its tool and its subagent from
/// the bytes that arrived, which come before the large parts.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ToolCall {
    pub subagent: bool,
    name: Option<String>,
    input: Option<String>,
    /// The session file the agent keeps, which records a refused call.
    pub transcript: Option<PathBuf>,
    /// The subagent the main agent asks for with this call, its kind and
    /// its task: Claude Code's `Agent` call (`Task` before 2.1),
    /// `subagent_type` and `description`.
    pub asks: Option<(Option<String>, String)>,
    /// What the call asks to run, when its input names a command
    /// (`tool_input.command`) and was read whole.
    pub asked: Option<crate::report::HookAsked>,
}

impl ToolCall {
    pub fn read(payload: &[u8], truncated: bool) -> Self {
        #[derive(Deserialize)]
        struct Input {
            agent_id: Option<String>,
            tool_name: Option<String>,
            tool_input: Option<serde_json::Value>,
            transcript_path: Option<PathBuf>,
        }
        if !truncated && let Ok(input) = serde_json::from_slice::<Input>(payload) {
            let subagent = input.agent_id.is_some_and(|id| !id.is_empty());
            let asks = (!subagent && matches!(input.tool_name.as_deref(), Some("Agent" | "Task")))
                .then_some(input.tool_input.as_ref())
                .flatten()
                .and_then(|tool| {
                    let task = tool.get("description")?.as_str()?.to_owned();
                    let kind = tool
                        .get("subagent_type")
                        .and_then(serde_json::Value::as_str)
                        .map(str::to_owned);
                    Some((kind, task))
                });
            return Self {
                subagent,
                name: input.tool_name,
                input: input.tool_input.as_ref().map(hide_session::calls::digest),
                transcript: input.transcript_path,
                asks,
                asked: input
                    .tool_input
                    .as_ref()
                    .and_then(|tool| tool.get("command")?.as_str())
                    .and_then(crate::report::HookAsked::of),
            };
        }
        Self {
            subagent: prefix_string(payload, "agent_id").is_some_and(|id| !id.is_empty()),
            name: prefix_string(payload, "tool_name").map(str::to_owned),
            input: None,
            transcript: prefix_string(payload, "transcript_path").map(PathBuf::from),
            asks: None,
            asked: None,
        }
    }

    /// `name:digest`, or `name:` when the input was not read whole; `None`
    /// for an input that named no tool.
    pub fn key(&self) -> Option<String> {
        let name = self.name.as_deref()?;
        match self.input.as_deref() {
            Some(input) => hide_session::calls::key_by_name(name).map(|key| key + input),
            None => hide_session::calls::key_by_name(name),
        }
    }

    /// Whether this is the call `waited` names: the same tool, with the same
    /// input when both were read whole.
    fn ends(&self, waited: &str) -> bool {
        self.name
            .as_deref()
            .is_some_and(|name| hide_session::calls::ends(waited, name, self.input.as_deref()))
    }
}

/// The tool an input cut at the read limit names, from the bytes that arrived.
pub fn prefix_tool(payload: &[u8]) -> Option<&str> {
    prefix_string(payload, "tool_name")
}

/// The string value of the first `"key":"…"` in `payload`, for an input cut
/// at the read limit. A value with an escape in it is not read.
fn prefix_string<'a>(payload: &'a [u8], key: &str) -> Option<&'a str> {
    let text = match std::str::from_utf8(payload) {
        Ok(text) => text,
        Err(error) => std::str::from_utf8(&payload[..error.valid_up_to()]).ok()?,
    };
    let after = &text[text.find(&format!("\"{key}\""))? + key.len() + 2..];
    let value = after
        .trim_start()
        .strip_prefix(':')?
        .trim_start()
        .strip_prefix('"')?;
    let end = value.find('"')?;
    let value = &value[..end];
    (!value.contains('\\')).then_some(value)
}

fn read_file(home: &Path, pane_id: &str) -> io::Result<PaneFile> {
    read_file_in(&crate::route::pane_records(home)?, pane_id)
}

fn read_file_in(records: &Path, pane_id: &str) -> io::Result<PaneFile> {
    let _held = hold_in(records, hide_platform::fs::lock::Mode::Shared)?;
    let raw = fs::read(record_path_in(records, pane_id))?;
    PaneFile::decode(&raw).map_err(io::Error::from)
}

/// The counts of the session the pane's file heard from last.
pub fn read(home: &Path, pane_id: &str) -> PaneCounters {
    read_file(home, pane_id)
        .ok()
        .and_then(|file| file.sessions.last().map(Record::counters))
        .unwrap_or_default()
}

/// Applies one [`Change`] to `who`'s record in the pane's file and returns
/// its new counts.
pub fn change(
    home: &Path,
    pane_id: &str,
    change: Change<'_>,
    who: Reporter<'_>,
) -> io::Result<PaneCounters> {
    apply(
        home,
        pane_id,
        change,
        who,
        Said::Nothing,
        None,
        Told::default(),
    )
    .map(|applied| applied.counters)
}

/// Applies one [`Change`] to `who`'s record, and notes `turn` as the one its
/// next report says, with the call (`ToolCall::key`) a waiting turn waits
/// on. A later wait that names none, such as Claude Code's notification of
/// the same request, keeps the call the request named. What the event
/// `told` of its subagents is kept on them ([`Told`]).
///
/// The record is read, changed and written while the lock is held, so two
/// events of one pane never both start from the same count. The write is not
/// synced: a count describes running sessions and is rebuilt by their next
/// events, so it does not have to survive a crash, and a sync inside the lock
/// would make parallel subagent starts wait out the lock.
pub fn apply(
    home: &Path,
    pane_id: &str,
    change: Change<'_>,
    who: Reporter<'_>,
    said: Said<'_>,
    transcript: Option<&Path>,
    told: Told<'_>,
) -> io::Result<Applied> {
    apply_in(
        &crate::route::pane_records(home)?,
        pane_id,
        change,
        who,
        said,
        transcript,
        told,
    )
}

/// [`apply`] in a records folder named directly, as a first run of the core,
/// the engine's own restore or a test names the daemon it stands for.
pub fn apply_in(
    records: &Path,
    pane_id: &str,
    change: Change<'_>,
    who: Reporter<'_>,
    said: Said<'_>,
    transcript: Option<&Path>,
    told: Told<'_>,
) -> io::Result<Applied> {
    let path = record_path_in(records, pane_id);
    if let Some(parent) = path.parent() {
        hide_platform::fs::private::create_dir_all(parent)?;
    }
    let held = hold_in(records, hide_platform::fs::lock::Mode::Exclusive)?;
    let mut file = read_lenient(&path);
    let before = file.clone();
    let mut record = match file.sessions.iter().rposition(|record| record.is(who)) {
        Some(at) => file.sessions.remove(at),
        None => Record::default(),
    };
    let previous_turn = record.turn;
    let previous_waiting = record.waiting.clone();
    let previous_counters = record.counters();
    match change {
        // A session that names itself has its own record already, or is the
        // record's own; one that names none cannot say which, and starts over.
        Change::SessionStarted | Change::Reopened => {
            if who.session.is_none() {
                record = Record::default();
            }
            if change == Change::Reopened {
                record.running.clear();
            }
            record.asked.clear();
            record.turn = None;
            record.waiting.clear();
        }
        Change::Compacted => record.asked.clear(),
        Change::Started(Some(subagent)) => record.start(subagent, told, now_unix_ms())?,
        Change::Working(subagent) => record.start(subagent, told, now_unix_ms())?,
        Change::Started(None) => record.working = record.working.saturating_add(1),
        Change::Stopped(Some(subagent)) => record.stop(subagent),
        Change::Stopped(None) => {
            record.working = record.working.saturating_sub(1);
            record.done = record.done.saturating_add(1);
        }
        Change::Settled { running } => record.working = running,
        Change::Listed { running } => {
            let mut listed: Vec<String> = Vec::with_capacity(running.len());
            for id in running {
                if !listed.contains(id) {
                    listed.push(id.clone());
                }
            }
            if listed.len() > RUNNING_LIMIT {
                return Err(too_many());
            }
            for id in &listed {
                if let Some(at) = record.finished.iter().position(|finished| finished == id) {
                    record.finished.remove(at);
                    record.done = record.done.saturating_sub(1);
                }
            }
            // A subagent listed again keeps what was heard of it; one heard of
            // first here started before the hook knew it, at a time unknown.
            let mut kept = std::mem::take(&mut record.running);
            record.running = listed
                .into_iter()
                .map(|id| match kept.iter().position(|known| known.id == id) {
                    Some(at) => kept.swap_remove(at),
                    None => HookSubagent {
                        id,
                        ..HookSubagent::default()
                    },
                })
                .collect();
            // The turn ended: an ask no start took is not waiting any more.
            record.asked.clear();
        }
        Change::Ended { ids } => record.running.retain(|running| !ids.contains(&running.id)),
        Change::None => {}
    }
    record.ask(told.asked);
    record.name_tasks(told.tasks);
    fold_said(&mut record, said)?;
    // A refusal in the dialog sends no event: whatever event comes next
    // with the session file's path finds the refused call's result there.
    if let Some(transcript) = transcript
        && !record.waiting.is_empty()
    {
        record
            .waiting
            .retain(|open| !hide_session::calls::answered_in_claude_file(transcript, open));
    }
    let moved = record.turn != previous_turn || record.waiting != previous_waiting;
    let (turn, waiting) = (record.turn, record.waiting.clone());
    let subagents = record.running.clone();
    record.version = Some(HOOK_VERSION);
    record.agent = who.agent.map(str::to_owned);
    if who.session.is_some() {
        record.session = who.session.map(str::to_owned);
    }
    let counters = record.counters();
    let counted = counters != previous_counters;
    file.sessions.push(record);
    if file.sessions.len() > SESSIONS_PER_PANE {
        file.sessions.remove(0);
    }
    // A tool event that moved nothing leaves the file as it was.
    if file != before {
        write_file(&path, &file)?;
    }
    drop(held);
    Ok(Applied {
        counters,
        counted,
        previous_turn,
        moved,
        turn,
        waiting,
        subagents,
    })
}

/// Now, in milliseconds since the Unix epoch: when a subagent the hook hears
/// of first started, as near as the hook can tell.
fn now_unix_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| {
            u64::try_from(since.as_millis()).unwrap_or(u64::MAX)
        })
}

fn too_many() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidInput,
        format!("a session has more than {RUNNING_LIMIT} subagents running"),
    )
}

impl Record {
    /// `subagent` runs: a subagent that finished and runs again is not
    /// counted done any more. One heard of first now starts now, with the
    /// kind and task the event `told`, or else the task of the oldest ask of
    /// its kind; one already running keeps its start and fills in only what
    /// it lacked.
    fn start(&mut self, subagent: &str, told: Told<'_>, now: u64) -> io::Result<()> {
        if let Some(at) = self.finished.iter().position(|id| id == subagent) {
            self.finished.remove(at);
            self.done = self.done.saturating_sub(1);
        }
        let at = match self.running.iter().position(|known| known.id == subagent) {
            Some(at) => at,
            None => {
                if self.running.len() >= RUNNING_LIMIT {
                    return Err(too_many());
                }
                self.running.push(HookSubagent {
                    id: subagent.to_owned(),
                    started_unix_ms: Some(now),
                    ..HookSubagent::default()
                });
                self.running.len() - 1
            }
        };
        let kind = told
            .kind
            .and_then(|kind| subagent_words(kind, SUBAGENT_KIND_LIMIT));
        let task = told
            .task
            .and_then(|task| subagent_words(task, SUBAGENT_TASK_LIMIT))
            .or_else(|| {
                let fresh = self.running[at].task.is_none();
                fresh.then(|| self.take_ask(kind.as_deref())).flatten()
            });
        let entry = &mut self.running[at];
        if entry.kind.is_none() {
            entry.kind = kind;
        }
        if entry.task.is_none() {
            entry.task = task;
        }
        Ok(())
    }

    /// Keeps a subagent the main agent asked for, until a start takes it or
    /// the turn ends; past [`ASKED_LIMIT`] the oldest ask goes.
    fn ask(&mut self, asked: Option<(Option<&str>, &str)>) {
        let Some((kind, task)) = asked else { return };
        let Some(task) = subagent_words(task, SUBAGENT_TASK_LIMIT) else {
            return;
        };
        if self.asked.len() >= ASKED_LIMIT {
            self.asked.remove(0);
        }
        self.asked.push(Asked {
            kind: kind.and_then(|kind| subagent_words(kind, SUBAGENT_KIND_LIMIT)),
            task,
        });
    }

    /// The task of the oldest ask of `kind`, or of the oldest ask that named
    /// no kind, taken off the asks; asks start in the order they were made.
    fn take_ask(&mut self, kind: Option<&str>) -> Option<String> {
        let at = self
            .asked
            .iter()
            .position(|asked| asked.kind.is_some() && asked.kind.as_deref() == kind)
            .or_else(|| self.asked.iter().position(|asked| asked.kind.is_none()))?;
        Some(self.asked.remove(at).task)
    }

    /// Gives the running subagents `tasks` names the task it gives them,
    /// where they have none yet.
    fn name_tasks(&mut self, tasks: &[(String, String)]) {
        for (id, task) in tasks {
            if let Some(entry) = self
                .running
                .iter_mut()
                .find(|entry| &entry.id == id && entry.task.is_none())
            {
                entry.task = subagent_words(task, SUBAGENT_TASK_LIMIT);
            }
        }
    }

    /// `subagent` finished: a running one moves to done once, and a repeated
    /// stop or one of a subagent that never started changes nothing.
    fn stop(&mut self, subagent: &str) {
        if let Some(at) = self.running.iter().position(|known| known.id == subagent) {
            self.running.remove(at);
            self.remember_finished(subagent);
            self.done = self.done.saturating_add(1);
        }
    }

    /// Remembers that `subagent` finished, so that one that starts again is
    /// not counted done twice. The oldest ids go first.
    fn remember_finished(&mut self, subagent: &str) {
        if self.finished.len() >= FINISHED_LIMIT {
            self.finished.remove(0);
        }
        self.finished.push(subagent.to_owned());
    }
}

/// Replaces `who`'s counts with ones its agent keeps itself: omp's
/// extension follows its subagents and sends the totals, not events, with
/// the running subagents it names, which are part of `working`. It holds the
/// same lock as [`change`], so a total and an event never interleave. The
/// subagents kept, each made one short line, are returned for the report.
pub fn store(
    home: &Path,
    pane_id: &str,
    counters: PaneCounters,
    named: &[HookSubagent],
    who: Reporter<'_>,
) -> io::Result<Vec<HookSubagent>> {
    let path = record_path(home, pane_id)?;
    if let Some(parent) = path.parent() {
        hide_platform::fs::private::create_dir_all(parent)?;
    }
    let held = hold(home, hide_platform::fs::lock::Mode::Exclusive)?;
    let mut file = read_lenient(&path);
    let turn = file
        .sessions
        .iter()
        .rposition(|record| record.is(who))
        .and_then(|at| file.sessions.remove(at).turn);
    let mut running: Vec<HookSubagent> = Vec::new();
    for subagent in named.iter().filter(|subagent| valid_subagent(&subagent.id)) {
        if running.len() >= RUNNING_LIMIT {
            return Err(too_many());
        }
        if !running.iter().any(|known| known.id == subagent.id) {
            running.push(HookSubagent {
                id: subagent.id.clone(),
                kind: subagent
                    .kind
                    .as_deref()
                    .and_then(|kind| subagent_words(kind, SUBAGENT_KIND_LIMIT)),
                task: subagent
                    .task
                    .as_deref()
                    .and_then(|task| subagent_words(task, SUBAGENT_TASK_LIMIT)),
                started_unix_ms: subagent.started_unix_ms,
            });
        }
    }
    // `working` counts every running subagent; the record counts the named
    // ones by their entries.
    let anonymous = counters
        .working
        .saturating_sub(u32::try_from(running.len()).unwrap_or(u32::MAX));
    file.sessions.push(Record {
        working: anonymous,
        done: counters.done,
        version: Some(HOOK_VERSION),
        agent: who.agent.map(str::to_owned),
        session: who.session.map(str::to_owned),
        turn,
        running: running.clone(),
        ..Record::default()
    });
    if file.sessions.len() > SESSIONS_PER_PANE {
        file.sessions.remove(0);
    }
    write_file(&path, &file)?;
    drop(held);
    Ok(running)
}

/// The file as it is, or an empty one when it is missing or cannot be read:
/// the next write replaces it whole, under the lock the caller holds.
fn read_lenient(path: &Path) -> PaneFile {
    fs::read(path)
        .ok()
        .and_then(|raw| PaneFile::decode(&raw).ok())
        .unwrap_or_default()
}

/// Writes a pane's file in place, private to the account, under a held lock.
///
/// The file is cut to its first byte before it is written, never emptied:
/// ext4 sends a file that was emptied and written again to the disk as it is
/// closed (`auto_da_alloc`), and the next update waits for that write. Eight
/// updates took 0.3 s that way beside sixteen programs that sync, so events
/// of one pane ran out of [`LOCK_WAIT`] and lost their counts
/// (with-hide/hide#3292). What an update cut off part way leaves is still
/// the start of a record and nothing of the earlier one, which no event
/// reads and the next one starts over ([`read_lenient`]).
fn write_file(path: &Path, file: &PaneFile) -> io::Result<()> {
    let mut handle = hide_platform::fs::private::open_or_create_file(path)?;
    if handle.metadata()?.len() > 1 {
        handle.set_len(1)?;
    }
    handle.write_all(&serde_json::to_vec(file)?)
}

/// One lock file beside the records, not the record itself: Windows locks a
/// byte range against every other handle, so a record locked by one handle
/// could not be rewritten through another. It is the account's own, so no
/// other account can hold it and stall every count.
fn hold(
    home: &Path,
    mode: hide_platform::fs::lock::Mode,
) -> io::Result<hide_platform::fs::lock::Lock> {
    hold_in(&crate::route::pane_records(home)?, mode)
}

fn hold_in(
    records: &Path,
    mode: hide_platform::fs::lock::Mode,
) -> io::Result<hide_platform::fs::lock::Lock> {
    let lock = hide_platform::fs::private::open_or_create_file(&lock_path_in(records))?;
    match hide_platform::fs::lock::lock_file(lock, mode, LOCK_WAIT, &|| false)? {
        hide_platform::fs::lock::Waited::Locked(held) => Ok(held),
        _ => Err(io::Error::new(
            io::ErrorKind::TimedOut,
            "another hook event held the pane counts",
        )),
    }
}

/// The lock every count update holds. It sits beside the records' folder,
/// so the sweep in [`retain`] never takes it for a record.
fn lock_path_in(records: &Path) -> PathBuf {
    records.join("panes.lock")
}

/// Drops a pane's record. Used by the diagnosis when a pane is gone.
pub fn forget(home: &Path, pane_id: &str) -> io::Result<()> {
    match fs::remove_file(record_path(home, pane_id)?) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}

/// Drops the records of the Hide Bot seats whose process ended, and reports
/// how many went. A seat's record is named by its reference
/// (`pane::seat_record`), which the daemon removes with the seat's
/// capability when its process ends, so a seat record whose reference is
/// gone from `references` belongs to no live seat, and a live seat's is never
/// dropped (ADR 0068).
pub fn forget_ended_seats(home: &Path, references: &Path) -> io::Result<usize> {
    let prefix = format!("{}-", crate::pane::SEAT);
    let directory = state_directory(home)?;
    let entries = match fs::read_dir(&directory) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(0),
        Err(error) => return Err(error),
    };
    let mut dropped = 0;
    for entry in entries {
        let path = entry?.path();
        let Some(reference) = path
            .file_name()
            .and_then(|name| name.to_str())
            .and_then(|name| name.strip_prefix(&prefix))
            .and_then(|name| name.strip_suffix(".json"))
        else {
            continue;
        };
        if !references.join(format!("{reference}.json")).exists() {
            match fs::remove_file(&path) {
                Ok(()) => dropped += 1,
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => return Err(error),
            }
        }
    }
    Ok(dropped)
}

/// Drops every record whose pane no longer exists, and reports how many went.
///
/// A pane that the engine has stopped listing cannot be running a session, so its
/// counts belong to one that is over and nothing can ask for them again (PRD
/// B31, D-53). Panes are the key rather than agents because the record is
/// written by `SessionStart`, which can run before the agent is listed;
/// sweeping by agent would race a session into losing its own count.
///
/// A record the sweep cannot read its name back from is left alone: this
/// directory is Hide's, but deleting a file on a guess is not a cleanup.
pub fn retain<'a>(
    home: &Path,
    live_pane_ids: impl IntoIterator<Item = &'a str>,
) -> io::Result<usize> {
    let keep: HashSet<PathBuf> = live_pane_ids
        .into_iter()
        .map(|pane_id| record_path(home, pane_id))
        .collect::<io::Result<HashSet<PathBuf>>>()?;
    let directory = state_directory(home)?;
    let entries = match fs::read_dir(&directory) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(0),
        Err(error) => return Err(error),
    };
    let mut dropped = 0;
    for entry in entries {
        let path = entry?.path();
        if path.extension().is_none_or(|extension| extension != "json") || keep.contains(&path) {
            continue;
        }
        fs::remove_file(&path)?;
        dropped += 1;
    }
    Ok(dropped)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_call_cut_at_the_read_limit_still_names_its_tool_and_its_subagent() {
        let whole = br#"{"session_id":"s","agent_id":"a1","tool_name":"WebFetch","tool_input":{"url":"u"},"tool_response":"long"}"#;
        let call = ToolCall::read(whole, false);
        assert!(call.subagent);
        let key = call.key().unwrap();
        assert!(key.starts_with("WebFetch:") && key.len() == "WebFetch:".len() + 16);
        let cut = ToolCall::read(&whole[..80], true);
        assert!(cut.subagent);
        assert_eq!(cut.key().as_deref(), Some("WebFetch:"));
        // A cut call matches the waited one by its tool, and a whole one by
        // its input too.
        assert!(cut.ends(&key));
        let other = ToolCall::read(
            br#"{"tool_name":"WebFetch","tool_input":{"url":"v"}}"#,
            false,
        );
        assert!(!other.ends(&key));
        assert!(!ToolCall::read(br#"{"tool_name":"Read","tool_input":{}}"#, false).ends(&key));
    }

    fn call(name: &str, input: &str, subagent: bool) -> ToolCall {
        ToolCall {
            subagent,
            name: Some(name.to_owned()),
            input: Some(input.to_owned()),
            transcript: None,
            asks: None,
            asked: None,
        }
    }

    fn said(root: &Path, said: Said<'_>) -> Applied {
        apply(
            root,
            "w1:p1",
            Change::None,
            WHO,
            said,
            None,
            Told::default(),
        )
        .unwrap()
    }

    /// A request opens its call's approval and a call's end closes it,
    /// whoever made the call; a call beside it, a notification of it and a
    /// `Stop` leave it open (Claude Code 2.1.314 runs a subagent in the
    /// background, so the main turn can end while its dialog is open).
    #[test]
    fn an_approval_stays_open_until_its_call_ends_through_a_stop_and_a_sibling() {
        let root = home("open-approvals");
        let bash = call("Bash", "ab", true);
        let read = call("Read", "cd", false);
        said(&root, Said::Turn(HookTurn::Working));
        let asked = said(&root, Said::Asks("Bash:ab"));
        assert!(asked.moved);
        assert_eq!(asked.waiting, ["Bash:ab"]);
        assert_eq!(asked.turn, Some(HookTurn::Working));
        for step in [
            Said::Tool {
                event: HookEvent::PreToolUse,
                call: &read,
            },
            Said::Tool {
                event: HookEvent::PostToolUse,
                call: &read,
            },
            Said::Turn(HookTurn::Waiting),
            Said::Tool {
                event: HookEvent::PreToolUse,
                call: &bash,
            },
        ] {
            let applied = said(&root, step);
            assert!(!applied.moved, "{step:?}");
            assert_eq!(applied.waiting, ["Bash:ab"]);
        }
        let stopped = said(&root, Said::Turn(HookTurn::Done));
        assert_eq!(
            (stopped.turn, stopped.waiting.as_slice()),
            (Some(HookTurn::Done), &["Bash:ab".to_owned()][..])
        );
        // The subagent's approved call ends: the dialog is closed, and the
        // turn the main session ended stays ended.
        let ended = said(
            &root,
            Said::Tool {
                event: HookEvent::PostToolUse,
                call: &bash,
            },
        );
        assert!(ended.moved);
        assert_eq!((ended.turn, ended.waiting.len()), (Some(HookTurn::Done), 0));
        // A notification that names no call waits while none is open, and
        // the session's next call runs the turn again.
        assert_eq!(
            said(&root, Said::Turn(HookTurn::Waiting)).turn,
            Some(HookTurn::Waiting)
        );
        let resumed = said(
            &root,
            Said::Tool {
                event: HookEvent::PreToolUse,
                call: &read,
            },
        );
        assert_eq!(resumed.turn, Some(HookTurn::Working));
        // An interrupt, a rest while the turn runs, closes every dialog; the
        // rest after a finished turn, however often it comes, leaves a named
        // one open, and the next prompt closes it.
        said(&root, Said::Asks("Bash:ab"));
        assert!(said(&root, Said::Turn(HookTurn::Idle)).waiting.is_empty());
        said(&root, Said::Turn(HookTurn::Done));
        said(&root, Said::Asks("Bash:ab"));
        for _ in 0..2 {
            let rested = said(&root, Said::Turn(HookTurn::Idle));
            assert_eq!(
                (rested.turn, rested.waiting.as_slice()),
                (Some(HookTurn::Idle), &["Bash:ab".to_owned()][..])
            );
        }
        assert!(
            said(&root, Said::Turn(HookTurn::Working))
                .waiting
                .is_empty()
        );
        fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn a_session_keeps_at_most_its_limit_of_open_approvals() {
        let root = home("approval-limit");
        for index in 0..WAITING_LIMIT {
            said(&root, Said::Asks(&format!("Bash:{index:016x}")));
        }
        assert!(
            apply(
                &root,
                "w1:p1",
                Change::None,
                WHO,
                Said::Asks("Bash:ffff"),
                None,
                Told::default()
            )
            .is_err()
        );
        fs::remove_dir_all(&root).ok();
    }

    /// A refusal in the dialog sends no event: the session's next tool
    /// event finds the call's result in the session file.
    #[test]
    fn a_refusal_the_session_file_records_closes_the_approval_at_the_next_call() {
        let root = home("refused");
        let transcript = root.join("session.jsonl");
        let input = serde_json::json!({"command": "rm -rf build"});
        let waited = hide_session::calls::key("Bash", &input).unwrap();
        let call = serde_json::json!({"type": "assistant", "message": {"role": "assistant",
            "content": [{"type": "tool_use", "id": "toolu_bash", "name": "Bash", "input": input}]}});
        let refusal = serde_json::json!({"type": "user", "message": {"role": "user",
            "content": [{"type": "tool_result", "tool_use_id": "toolu_bash", "is_error": true,
                         "content": "User refused permission to run tool"}]}});
        fs::write(&transcript, format!("{call}\n{refusal}\n")).unwrap();
        said(&root, Said::Turn(HookTurn::Working));
        said(&root, Said::Asks(&waited));
        let next = ToolCall::read(
            serde_json::json!({"tool_name": "Edit", "tool_input": {},
                "transcript_path": transcript})
            .to_string()
            .as_bytes(),
            false,
        );
        let applied = apply(
            &root,
            "w1:p1",
            Change::None,
            WHO,
            Said::Tool {
                event: HookEvent::PreToolUse,
                call: &next,
            },
            next.transcript.as_deref(),
            Told::default(),
        )
        .unwrap();
        assert!(applied.moved);
        assert!(applied.waiting.is_empty());
        fs::remove_dir_all(&root).ok();
    }

    const WHO: Reporter<'static> = Reporter {
        agent: Some("claude-code"),
        session: Some("session-a"),
    };

    fn home(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!(
            "hide-agent-hooks-counters-{name}-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        root
    }

    #[test]
    fn a_started_subagent_counts_until_it_stops_and_then_counts_as_done() {
        let root = home("lifecycle");
        let pane = "w7B:pM";
        assert_eq!(
            change(&root, pane, Change::SessionStarted, WHO).unwrap(),
            PaneCounters::default()
        );
        change(&root, pane, Change::Started(None), WHO).unwrap();
        let two = change(&root, pane, Change::Started(None), WHO).unwrap();
        assert_eq!(
            two,
            PaneCounters {
                working: 2,
                done: 0
            }
        );
        let one = change(&root, pane, Change::Stopped(None), WHO).unwrap();
        assert_eq!(
            one,
            PaneCounters {
                working: 1,
                done: 1
            }
        );
        fs::remove_dir_all(&root).unwrap();
    }

    /// What a start owes is its session's own: the start's report and the
    /// session's later events keep it, another session of the pane owes
    /// nothing by it, and it is gone once given.
    #[test]
    fn what_a_start_owes_stays_with_its_session_until_it_is_given() {
        let root = home("start-owed");
        let pane = "w7B:pM";
        let owed = |who| session_state(&root, pane, who).and_then(|state| state.start_owed);
        // Nothing owed and no record: none is made.
        owe_start(&root, pane, WHO, None).unwrap();
        assert_eq!(session_state(&root, pane, WHO), None);
        owe_start(&root, pane, WHO, Some(StartOwed::Index)).unwrap();
        change(&root, pane, Change::SessionStarted, WHO).unwrap();
        change(&root, pane, Change::Started(None), WHO).unwrap();
        assert_eq!(owed(WHO), Some(StartOwed::Index));
        let next = Reporter {
            session: Some("session-b"),
            ..WHO
        };
        change(&root, pane, Change::SessionStarted, next).unwrap();
        assert_eq!(owed(next), None);
        assert_eq!(owed(WHO), Some(StartOwed::Index));
        owe_start(&root, pane, WHO, None).unwrap();
        assert_eq!(owed(WHO), None);
        // The count the session's events made is still its own.
        assert_eq!(
            records(&root, pane)
                .iter()
                .find(|record| record.session.as_deref() == WHO.session)
                .map(|record| record.counters.working),
            Some(1)
        );
        // A session that names none has no record to keep it in.
        let blind = Reporter {
            session: None,
            ..WHO
        };
        owe_start(&root, "w7B:pN", blind, Some(StartOwed::Whole)).unwrap();
        assert_eq!(session_state(&root, "w7B:pN", blind), None);
        fs::remove_dir_all(&root).unwrap();
    }

    /// The prompt a session is owed is its own, stands through its other
    /// events and beside what its start owes, and is taken once.
    #[test]
    fn a_prompt_owed_stays_with_its_session_and_is_taken_once() {
        let root = home("prompt-owed");
        let pane = "w7B:pM";
        let next = Reporter {
            session: Some("session-b"),
            ..WHO
        };
        // Nothing owed and no record: none is made.
        owe_prompt(&root, pane, WHO, None).unwrap();
        assert_eq!(session_state(&root, pane, WHO), None);
        owe_prompt(&root, pane, WHO, Some("digest-a")).unwrap();
        owe_start(&root, pane, WHO, Some(StartOwed::Index)).unwrap();
        change(&root, pane, Change::Started(None), WHO).unwrap();
        change(&root, pane, Change::SessionStarted, next).unwrap();
        assert_eq!(take_prompt_owed(&root, pane, next).unwrap(), None);
        assert_eq!(
            take_prompt_owed(&root, pane, WHO).unwrap().as_deref(),
            Some("digest-a")
        );
        assert_eq!(take_prompt_owed(&root, pane, WHO).unwrap(), None);
        let state = session_state(&root, pane, WHO).unwrap();
        assert_eq!(state.start_owed, Some(StartOwed::Index));
        // A later prompt that was asked for ends an earlier one's.
        owe_prompt(&root, pane, WHO, Some("digest-b")).unwrap();
        owe_prompt(&root, pane, WHO, None).unwrap();
        assert_eq!(take_prompt_owed(&root, pane, WHO).unwrap(), None);
        // A session that names none has no record to keep it in.
        let blind = Reporter {
            session: None,
            ..WHO
        };
        owe_prompt(&root, "w7B:pN", blind, Some("digest-c")).unwrap();
        assert_eq!(session_state(&root, "w7B:pN", blind), None);
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_turn_that_ends_sweeps_a_count_a_missing_stop_left_behind() {
        let root = home("sweep");
        let pane = "w7B:pM";
        change(&root, pane, Change::SessionStarted, WHO).unwrap();
        change(&root, pane, Change::Started(None), WHO).unwrap();
        change(&root, pane, Change::Started(None), WHO).unwrap();
        let swept = change(&root, pane, Change::Settled { running: 0 }, WHO).unwrap();
        assert_eq!(swept.working, 0, "no subagent outlives its turn");
        assert_eq!(swept.done, 0, "the sweep does not invent completions");
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_new_session_in_the_same_pane_does_not_inherit_the_last_ones_numbers() {
        let root = home("reset");
        let pane = "w7B:pM";
        change(&root, pane, Change::Started(None), WHO).unwrap();
        change(&root, pane, Change::Stopped(None), WHO).unwrap();
        assert_eq!(
            read(&root, pane),
            PaneCounters {
                working: 0,
                done: 1
            }
        );
        let next = Reporter {
            session: Some("session-b"),
            ..WHO
        };
        assert_eq!(
            change(&root, pane, Change::SessionStarted, next).unwrap(),
            PaneCounters::default()
        );
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_sweep_drops_the_records_of_panes_that_are_gone_and_keeps_the_rest() {
        let root = home("retain");
        change(&root, "w1:pA", Change::Started(None), WHO).unwrap();
        change(&root, "w1:pB", Change::Started(None), WHO).unwrap();
        change(&root, "w2:pC", Change::Started(None), WHO).unwrap();
        // A file the sweep did not write is not its business.
        fs::write(state_directory(&root).unwrap().join("notes.txt"), b"kept").unwrap();

        assert_eq!(retain(&root, ["w1:pA", "w2:pC"]).unwrap(), 1);
        assert_eq!(read(&root, "w1:pA").working, 1);
        assert_eq!(read(&root, "w2:pC").working, 1);
        assert_eq!(
            read(&root, "w1:pB"),
            PaneCounters::default(),
            "a dead session's count is gone rather than waiting to be redrawn"
        );
        assert!(state_directory(&root).unwrap().join("notes.txt").exists());

        // Idempotent: the same live set sweeps nothing the second time.
        assert_eq!(retain(&root, ["w1:pA", "w2:pC"]).unwrap(), 0);
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_sweep_before_any_hook_has_run_is_not_an_error() {
        let root = home("retain-empty");
        assert_eq!(retain(&root, ["w1:pA"]).unwrap(), 0);
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn parallel_starts_of_one_pane_all_count() {
        let root = home("parallel");
        let pane = "w7B:pM";
        let threads: Vec<_> = (0..8)
            .map(|_| {
                let root = root.clone();
                std::thread::spawn(move || change(&root, pane, Change::Started(None), WHO).unwrap())
            })
            .collect();
        for thread in threads {
            thread.join().unwrap();
        }
        assert_eq!(read(&root, pane).working, 8);
        fs::remove_dir_all(&root).unwrap();
    }

    /// with-hide/hide#3292: a record emptied before it is written goes to the
    /// disk as it is closed on ext4, and the next event waits for that. No
    /// moment of an update leaves the file empty, a reader that takes the
    /// lock sees one whole record or the next, and a record that got shorter
    /// keeps nothing of the longer one.
    #[test]
    fn an_update_never_empties_the_record_and_a_reader_sees_one_whole() {
        let root = home("in-place");
        let pane = "w7B:pM";
        let long = "a-subagent-with-a-long-name-".repeat(4);
        change(&root, pane, Change::Started(Some("a")), WHO).unwrap();
        let path = record_path(&root, pane).unwrap();
        let done = std::sync::atomic::AtomicBool::new(false);
        std::thread::scope(|scope| {
            let looks = scope.spawn(|| {
                let mut emptied = 0;
                while !done.load(std::sync::atomic::Ordering::Relaxed) {
                    emptied += usize::from(fs::metadata(&path).unwrap().len() == 0);
                }
                emptied
            });
            let reads = scope.spawn(|| {
                let mut torn = 0;
                while !done.load(std::sync::atomic::Ordering::Relaxed) {
                    torn += usize::from(!(1..=2).contains(&read(&root, pane).working));
                }
                torn
            });
            let ended = Change::Ended {
                ids: std::slice::from_ref(&long),
            };
            let updated = (0..100).try_for_each(|_| {
                change(&root, pane, Change::Started(Some(long.as_str())), WHO)?;
                change(&root, pane, ended, WHO).map(drop)
            });
            done.store(true, std::sync::atomic::Ordering::Relaxed);
            updated.unwrap();
            assert_eq!(looks.join().unwrap(), 0, "an update emptied the record");
            assert_eq!(reads.join().unwrap(), 0, "a reader saw no whole record");
        });
        let kept = fs::read(&path).unwrap();
        assert!(!String::from_utf8(kept).unwrap().contains(&long));
        assert_eq!(read(&root, pane).working, 1);
        fs::remove_dir_all(&root).unwrap();
    }

    /// An update ended part way leaves the start of a record: the next event
    /// of the pane starts it over rather than failing on it.
    #[test]
    fn a_record_an_ended_update_left_part_written_is_started_over() {
        let root = home("cut-off");
        let pane = "w7B:pM";
        change(&root, pane, Change::Started(Some("a")), WHO).unwrap();
        let path = record_path(&root, pane).unwrap();
        let whole = fs::read(&path).unwrap();
        for left in [1, whole.len() / 2, whole.len() - 1] {
            fs::write(&path, &whole[..left]).unwrap();
            assert_eq!(read(&root, pane), PaneCounters::default(), "{left} bytes");
            let next = change(&root, pane, Change::Started(Some("b")), WHO).unwrap();
            assert_eq!(next.working, 1, "{left} bytes");
            assert_eq!(read(&root, pane).working, 1, "{left} bytes");
        }
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_turn_that_leaves_background_subagents_running_keeps_them_counted() {
        let root = home("settled");
        let pane = "w7B:pM";
        for _ in 0..3 {
            change(&root, pane, Change::Started(None), WHO).unwrap();
        }
        let settled = change(&root, pane, Change::Settled { running: 2 }, WHO).unwrap();
        assert_eq!(settled.working, 2);
        let one = change(&root, pane, Change::Stopped(None), WHO).unwrap();
        assert_eq!((one.working, one.done), (1, 1));
        fs::remove_dir_all(&root).unwrap();
    }

    fn ids(list: &[&str]) -> Vec<String> {
        list.iter().map(|id| (*id).to_owned()).collect()
    }

    fn counts(root: &Path, pane: &str) -> (u32, u32) {
        let counters = read(root, pane);
        (counters.working, counters.done)
    }

    // The order below is what an interactive Claude Code 2.1.300 sent for two
    // background subagents that each paused on a background command twice
    // (agents/runs/fix-claude-subagent-counts/dbg2/events.log): a `Stop` that
    // lists both before either stops, a `SubagentStop` at each pause, and a
    // `SubagentStart` with the same agent_id when the command ends.
    #[test]
    fn a_subagent_that_pauses_and_resumes_is_one_subagent() {
        let root = home("pause");
        let pane = "w7B:pM";
        let apply = |change| {
            super::change(&root, pane, change, WHO).unwrap();
        };
        let both = ids(&["a", "b"]);
        apply(Change::SessionStarted);
        apply(Change::Started(Some("a")));
        apply(Change::Started(Some("b")));
        apply(Change::Listed { running: &both });
        assert_eq!(
            counts(&root, pane),
            (2, 0),
            "the parent's turn end is no sweep"
        );
        apply(Change::Stopped(Some("a")));
        apply(Change::Stopped(Some("b")));
        assert_eq!(counts(&root, pane), (0, 2));
        apply(Change::Listed { running: &[] });
        assert_eq!(counts(&root, pane), (0, 2));
        // Resumed by its command's end: running again, and not done twice.
        apply(Change::Started(Some("a")));
        apply(Change::Started(Some("b")));
        assert_eq!(counts(&root, pane), (2, 0));
        apply(Change::Stopped(Some("a")));
        apply(Change::Stopped(Some("b")));
        assert_eq!(counts(&root, pane), (0, 2));
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_repeated_stop_or_the_stop_of_an_unknown_subagent_changes_nothing() {
        let root = home("repeat-stop");
        let pane = "w7B:pM";
        change(&root, pane, Change::Started(Some("a")), WHO).unwrap();
        change(&root, pane, Change::Stopped(Some("a")), WHO).unwrap();
        for stopped in ["a", "never-started"] {
            change(&root, pane, Change::Stopped(Some(stopped)), WHO).unwrap();
        }
        assert_eq!(counts(&root, pane), (0, 1));
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_start_repeated_for_a_running_subagent_counts_it_once() {
        let root = home("repeat-start");
        let pane = "w7B:pM";
        for _ in 0..3 {
            change(&root, pane, Change::Started(Some("a")), WHO).unwrap();
        }
        assert_eq!(counts(&root, pane), (1, 0));
        fs::remove_dir_all(&root).unwrap();
    }

    // A subagent stopped with the agent's TaskStop tool sends no SubagentStop
    // (measured), so the next turn end's list is what ends it, uncounted as
    // done because nothing said it finished.
    #[test]
    fn a_subagent_killed_without_a_stop_leaves_when_the_next_turn_end_no_longer_lists_it() {
        let root = home("killed");
        let pane = "w7B:pM";
        change(&root, pane, Change::Started(Some("a")), WHO).unwrap();
        change(
            &root,
            pane,
            Change::Listed {
                running: &ids(&["a"]),
            },
            WHO,
        )
        .unwrap();
        assert_eq!(counts(&root, pane), (1, 0));
        change(&root, pane, Change::Listed { running: &[] }, WHO).unwrap();
        assert_eq!(counts(&root, pane), (0, 0));
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_list_names_a_subagent_whose_start_never_arrived() {
        let root = home("listed-new");
        let pane = "w7B:pM";
        change(
            &root,
            pane,
            Change::Listed {
                running: &ids(&["a", "a", "b"]),
            },
            WHO,
        )
        .unwrap();
        assert_eq!(counts(&root, pane), (2, 0));
        fs::remove_dir_all(&root).unwrap();
    }

    // The measured trace of the lead pane: a nested `claude -p` started by the
    // operator's Stop hook runs SessionStart, UserPromptSubmit and Stop with
    // the pane's environment, in a session of its own.
    #[test]
    fn a_nested_session_keeps_a_record_of_its_own_and_leaves_the_panes_alone() {
        let root = home("nested");
        let pane = "w7B:pM";
        let nested = Reporter {
            session: Some("nested"),
            ..WHO
        };
        change(&root, pane, Change::Started(Some("a")), WHO).unwrap();
        change(&root, pane, Change::Stopped(Some("a")), WHO).unwrap();
        change(&root, pane, Change::Started(Some("b")), WHO).unwrap();
        for event in [
            Change::SessionStarted,
            Change::None,
            Change::Listed { running: &[] },
            Change::Settled { running: 0 },
        ] {
            change(&root, pane, event, nested).unwrap();
        }
        let own = change(&root, pane, Change::None, WHO).unwrap();
        assert_eq!((own.working, own.done), (1, 1));
        let file = PaneFile::decode(&fs::read(record_path(&root, pane).unwrap()).unwrap()).unwrap();
        assert_eq!(file.sessions.len(), 2);
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_pane_keeps_its_latest_sessions_and_drops_the_oldest() {
        let root = home("sessions-cap");
        let pane = "w7B:pM";
        for index in 0..=SESSIONS_PER_PANE {
            let session = format!("s-{index}");
            let who = Reporter {
                session: Some(&session),
                ..WHO
            };
            change(&root, pane, Change::Started(None), who).unwrap();
        }
        let file = PaneFile::decode(&fs::read(record_path(&root, pane).unwrap()).unwrap()).unwrap();
        assert_eq!(file.sessions.len(), SESSIONS_PER_PANE);
        assert_eq!(file.sessions[0].session.as_deref(), Some("s-1"));
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_file_an_older_helper_wrote_is_read_as_its_one_session() {
        let root = home("older");
        let pane = "w7B:pM";
        fs::create_dir_all(state_directory(&root).unwrap()).unwrap();
        fs::write(
            record_path(&root, pane).unwrap(),
            br#"{"working":2,"done":4,"version":8,"agent":"claude-code","session":"session-a"}"#,
        )
        .unwrap();
        let counted = change(&root, pane, Change::Started(None), WHO).unwrap();
        assert_eq!((counted.working, counted.done), (3, 4));
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_session_notes_the_turn_its_report_said_and_a_session_start_forgets_it() {
        let root = home("turn");
        let pane = "w7B:pM";
        let first = apply(
            &root,
            pane,
            Change::None,
            WHO,
            Said::Turn(HookTurn::Working),
            None,
            Told::default(),
        )
        .unwrap();
        assert_eq!(first.previous_turn, None);
        let again = apply(
            &root,
            pane,
            Change::None,
            WHO,
            Said::Turn(HookTurn::Done),
            None,
            Told::default(),
        )
        .unwrap();
        assert_eq!(again.previous_turn, Some(HookTurn::Working));
        apply(
            &root,
            pane,
            Change::SessionStarted,
            WHO,
            Said::Nothing,
            None,
            Told::default(),
        )
        .unwrap();
        let after = apply(
            &root,
            pane,
            Change::None,
            WHO,
            Said::Nothing,
            None,
            Told::default(),
        )
        .unwrap();
        assert_eq!(after.previous_turn, None);
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_compaction_or_resume_of_the_same_session_keeps_its_subagents() {
        let root = home("same-session-start");
        let pane = "w7B:pM";
        change(&root, pane, Change::Started(Some("a")), WHO).unwrap();
        change(&root, pane, Change::SessionStarted, WHO).unwrap();
        assert_eq!(counts(&root, pane), (1, 0));
        // A runtime that names no session cannot say it is the same one.
        let blind = Reporter {
            session: None,
            ..WHO
        };
        change(&root, pane, Change::SessionStarted, blind).unwrap();
        assert_eq!(counts(&root, pane), (0, 0));
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn the_running_set_has_a_cap_and_crossing_it_is_an_error() {
        let root = home("cap");
        let pane = "w7B:pM";
        for index in 0..RUNNING_LIMIT {
            change(
                &root,
                pane,
                Change::Started(Some(&format!("a{index}"))),
                WHO,
            )
            .unwrap();
        }
        let error = change(&root, pane, Change::Started(Some("one-more")), WHO).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
        assert_eq!(counts(&root, pane).0, RUNNING_LIMIT as u32);
        let too_long: Vec<String> = (0..=RUNNING_LIMIT)
            .map(|index| format!("b{index}"))
            .collect();
        assert!(change(&root, pane, Change::Listed { running: &too_long }, WHO).is_err());
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn the_finished_ids_a_record_remembers_are_bounded_and_the_count_is_not() {
        let root = home("finished-cap");
        let pane = "w7B:pM";
        for index in 0..FINISHED_LIMIT + 5 {
            let id = format!("a{index}");
            change(&root, pane, Change::Started(Some(&id)), WHO).unwrap();
            change(&root, pane, Change::Stopped(Some(&id)), WHO).unwrap();
        }
        assert_eq!(counts(&root, pane), (0, (FINISHED_LIMIT + 5) as u32));
        let file = PaneFile::decode(&fs::read(record_path(&root, pane).unwrap()).unwrap()).unwrap();
        assert_eq!(file.sessions[0].finished.len(), FINISHED_LIMIT);
        fs::remove_dir_all(&root).unwrap();
    }

    // Claude Code 2.1.300 payloads, trimmed to the fields the hook reads.
    const CLAUDE_STOP: &[u8] = br#"{"session_id":"s1","hook_event_name":"Stop","stop_hook_active":false,
        "background_tasks":[
          {"id":"a4d1fa","type":"subagent","status":"running","description":"A","agent_type":"general-purpose"},
          {"id":"bmfo3f","type":"shell","status":"running","command":"sleep 100"},
          {"id":"aa43d5","type":"subagent","status":"completed"}]}"#;
    const CLAUDE_SUBAGENT_STOP: &[u8] = br#"{"session_id":"s1","agent_id":"a4d1fa","agent_type":"general-purpose",
        "hook_event_name":"SubagentStop","background_tasks":[{"id":"a4d1fa","type":"subagent","status":"running"}]}"#;

    #[test]
    fn the_input_names_the_session_the_subagent_and_the_ones_still_running() {
        let stop = SubagentInput::read(CLAUDE_STOP, false);
        assert_eq!(stop.session.as_deref(), Some("s1"));
        assert_eq!(stop.subagent, None);
        assert_eq!(
            stop.running,
            Some(ids(&["a4d1fa"])),
            "only running subagents"
        );
        let sub = SubagentInput::read(CLAUDE_SUBAGENT_STOP, false);
        assert_eq!(sub.subagent.as_deref(), Some("a4d1fa"));
        // No list is not an empty one.
        let none = SubagentInput::read(br#"{"session_id":"s1"}"#, false);
        assert_eq!(none.running, None);
        let empty = SubagentInput::read(br#"{"session_id":"s1","background_tasks":[]}"#, false);
        assert_eq!(empty.running, Some(Vec::new()));
        // Cut off or unreadable names nothing.
        assert_eq!(
            SubagentInput::read(CLAUDE_STOP, true),
            SubagentInput::default()
        );
        assert_eq!(SubagentInput::read(b"{", false), SubagentInput::default());
        assert_eq!(
            SubagentInput::read(br#"{"session_id":"-rf","agent_id":""}"#, false),
            SubagentInput::default()
        );
    }

    #[test]
    fn each_event_makes_the_change_its_runtime_can_vouch_for() {
        let stop = SubagentInput::read(CLAUDE_STOP, false);
        let sub = SubagentInput::read(CLAUDE_SUBAGENT_STOP, false);
        let blank = SubagentInput::default();
        let claude = Some(AgentRuntime::ClaudeCode);
        let of = |runtime, event, input| Change::of(runtime, event, input, None);
        assert_eq!(
            of(claude, HookEvent::Stop, &stop),
            Change::Listed {
                running: &ids(&["a4d1fa"])
            }
        );
        // A turn end that lists nothing changes nothing for Claude Code, and
        // a subagent's own end is not the session's.
        assert_eq!(of(claude, HookEvent::Stop, &blank), Change::None);
        assert_eq!(of(claude, HookEvent::Stop, &sub), Change::None);
        // Codex's turn end never sweeps: without what its session file said
        // it changes nothing, and with it, it applies that.
        let codex = Some(AgentRuntime::Codex);
        assert_eq!(of(codex, HookEvent::Stop, &blank), Change::None);
        assert_eq!(of(codex, HookEvent::Interrupt, &blank), Change::None);
        let stopped = ids(&["d"]);
        for event in [HookEvent::Stop, HookEvent::Interrupt] {
            assert_eq!(
                Change::of(codex, event, &blank, Some(&stopped)),
                Change::Ended { ids: &stopped }
            );
        }
        // A file is no word on Claude Code's turn, nor a subagent's tool call.
        assert_eq!(
            Change::of(claude, HookEvent::Stop, &blank, Some(&stopped)),
            Change::None
        );
        assert_eq!(of(claude, HookEvent::PreToolUse, &sub), Change::None);
        assert_eq!(
            of(codex, HookEvent::PreToolUse, &sub),
            Change::Working("a4d1fa")
        );
        assert_eq!(of(codex, HookEvent::PreToolUse, &blank), Change::None);
        // A prompt that names a subagent is that subagent's turn starting.
        assert_eq!(
            of(codex, HookEvent::UserPromptSubmit, &sub),
            Change::Started(Some("a4d1fa"))
        );
        assert_eq!(
            of(claude, HookEvent::SubagentStart, &sub),
            Change::Started(Some("a4d1fa"))
        );
        assert_eq!(
            of(claude, HookEvent::SubagentStop, &sub),
            Change::Stopped(Some("a4d1fa"))
        );
        assert_eq!(
            of(claude, HookEvent::SessionStart, &blank),
            Change::SessionStarted
        );
        assert_eq!(
            of(claude, HookEvent::UserPromptSubmit, &blank),
            Change::None
        );
    }

    // B44: a core that starts with no facts file of its own takes the
    // records of a pane moved from Herdr and of a pane its own engine made alike.
    #[test]
    fn every_pane_reads_the_records_of_herdr_and_engine_panes_alike() {
        let root = home("both-engines");
        change(&root, "w1:p1", Change::Started(None), WHO).unwrap();
        change(&root, "h1:p2", Change::Started(None), WHO).unwrap();
        change(&root, "h1:p2", Change::Started(None), WHO).unwrap();
        fs::write(state_directory(&root).unwrap().join("x1_p3.json"), "{}").unwrap();
        let mut found: Vec<(String, u32)> = every_pane(&root, 16)
            .into_iter()
            .map(|(pane, records)| (pane, records[0].counters.working))
            .collect();
        found.sort();
        assert_eq!(found, [("h1:p2".to_owned(), 2), ("w1:p1".to_owned(), 1)]);
        fs::remove_dir_all(&root).unwrap();
    }

    fn told<'a>(kind: Option<&'a str>, tasks: &'a [(String, String)]) -> Told<'a> {
        Told {
            kind,
            tasks,
            ..Told::default()
        }
    }

    fn subagent(
        id: &str,
        kind: Option<&str>,
        task: Option<&str>,
    ) -> (String, Option<String>, Option<String>) {
        (
            id.to_owned(),
            kind.map(str::to_owned),
            task.map(str::to_owned),
        )
    }

    fn named(subagents: &[HookSubagent]) -> Vec<(String, Option<String>, Option<String>)> {
        subagents
            .iter()
            .map(|entry| (entry.id.clone(), entry.kind.clone(), entry.task.clone()))
            .collect()
    }

    /// Claude Code's `SubagentStart` names a kind and no task: a start takes
    /// the task of the oldest ask of its kind that its main agent's `Agent`
    /// call made, a start no ask fits waits for `background_tasks` to name
    /// one, and a turn's list keeps what was heard of each.
    #[test]
    fn a_subagent_keeps_its_kind_and_the_task_its_ask_or_its_list_names() {
        let root = home("told");
        let pane = "w7B:pM";
        let apply_told = |change: Change<'_>, told: Told<'_>| {
            apply(&root, pane, change, WHO, Said::Nothing, None, told).unwrap()
        };
        for (kind, task) in [
            ("Explore", "find the login code\nand more"),
            ("Plan", "plan the fix"),
        ] {
            apply_told(
                Change::None,
                Told {
                    asked: Some((Some(kind), task)),
                    ..Told::default()
                },
            );
        }
        let planned = apply_told(Change::Started(Some("a1")), told(Some("Plan"), &[]));
        assert_eq!(
            named(&planned.subagents),
            [subagent("a1", Some("Plan"), Some("plan the fix"))]
        );
        assert!(planned.subagents[0].started_unix_ms.is_some());
        let explored = apply_told(Change::Started(Some("a2")), told(Some("Explore"), &[]));
        assert_eq!(
            named(&explored.subagents)[1],
            subagent("a2", Some("Explore"), Some("find the login code")),
            "the first line of the task, and the asks are taken in order"
        );
        let unasked = apply_told(Change::Started(Some("a3")), told(Some("Explore"), &[]));
        assert_eq!(
            named(&unasked.subagents)[2],
            subagent("a3", Some("Explore"), None)
        );
        let tasks = vec![
            ("a3".to_owned(), "collect the logs".to_owned()),
            ("a1".to_owned(), "a task it already has".to_owned()),
        ];
        let running = ids(&["a1", "a3"]);
        let listed = apply_told(Change::Listed { running: &running }, told(None, &tasks));
        assert_eq!(
            named(&listed.subagents),
            [
                subagent("a1", Some("Plan"), Some("plan the fix")),
                subagent("a3", Some("Explore"), Some("collect the logs")),
            ]
        );
        assert_eq!(
            listed.subagents[0].started_unix_ms,
            planned.subagents[0].started_unix_ms
        );
        assert_eq!(
            records(&root, pane)[0].subagents,
            listed.subagents,
            "a reader outside the hook sees the same subagents"
        );
        fs::remove_dir_all(&root).unwrap();
    }

    /// A record a helper before the subagent entries wrote lists bare ids,
    /// which still read as running subagents.
    #[test]
    fn a_record_of_bare_running_ids_still_reads() {
        let root = home("bare-ids");
        let path = record_path(&root, "w7B:pM").unwrap();
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(
            &path,
            format!(
                r#"{{"sessions":[{{"working":1,"done":2,"version":{HOOK_VERSION},"agent":"claude-code","session":"session-a","running":["a1","a2"]}}]}}"#
            ),
        )
        .unwrap();
        let record = &records(&root, "w7B:pM")[0];
        assert_eq!(
            record.counters,
            PaneCounters {
                working: 3,
                done: 2
            }
        );
        assert_eq!(
            named(&record.subagents),
            [subagent("a1", None, None), subagent("a2", None, None)]
        );
        fs::remove_dir_all(&root).unwrap();
    }

    /// An agent that keeps its own totals names some of its running
    /// subagents: those are kept as entries, in one short line each, and the
    /// rest stay a count.
    #[test]
    fn stored_totals_keep_the_named_subagents_and_count_the_rest() {
        let root = home("store-named");
        let pane = "w7B:pM";
        let omp = Reporter {
            agent: Some("omp"),
            session: Some("ses_a"),
        };
        let given = [
            HookSubagent {
                id: "ses_b".to_owned(),
                kind: Some("explore".to_owned()),
                task: Some("read the router\nsecond line".to_owned()),
                started_unix_ms: Some(7),
            },
            HookSubagent::default(),
        ];
        let kept = store(
            &root,
            pane,
            PaneCounters {
                working: 3,
                done: 1,
            },
            &given,
            omp,
        )
        .unwrap();
        assert_eq!(
            named(&kept),
            [subagent("ses_b", Some("explore"), Some("read the router"))]
        );
        assert_eq!(kept[0].started_unix_ms, Some(7));
        let record = &records(&root, pane)[0];
        assert_eq!(
            record.counters,
            PaneCounters {
                working: 3,
                done: 1
            }
        );
        assert_eq!(record.subagents, kept);
        fs::remove_dir_all(&root).unwrap();
    }

    /// The main agent's `Agent` call asks for a subagent, and a turn's end
    /// names each running one's task; a subagent's own `Agent` call asks for
    /// none of the main agent's.
    #[test]
    fn the_input_names_the_asked_subagent_and_the_running_ones_tasks() {
        let call = ToolCall::read(
            br#"{"session_id":"s1","tool_name":"Agent","tool_input":{"description":"Find the login code","subagent_type":"Explore","prompt":"..."}}"#,
            false,
        );
        assert_eq!(
            call.asks,
            Some((Some("Explore".to_owned()), "Find the login code".to_owned()))
        );
        let nested = ToolCall::read(
            br#"{"session_id":"s1","agent_id":"a1","tool_name":"Agent","tool_input":{"description":"x"}}"#,
            false,
        );
        assert_eq!(nested.asks, None);
        let stop = SubagentInput::read(CLAUDE_STOP, false);
        assert_eq!(stop.tasks, [("a4d1fa".to_owned(), "A".to_owned())]);
        let sub = SubagentInput::read(CLAUDE_SUBAGENT_STOP, false);
        assert_eq!(sub.kind.as_deref(), Some("general-purpose"));
    }

    #[test]
    fn two_panes_keep_separate_counts() {
        let root = home("panes");
        change(&root, "w1:pA", Change::Started(None), WHO).unwrap();
        change(&root, "w2:pB", Change::Started(None), WHO).unwrap();
        change(&root, "w2:pB", Change::Started(None), WHO).unwrap();
        assert_eq!(read(&root, "w1:pA").working, 1);
        assert_eq!(read(&root, "w2:pB").working, 2);
        fs::remove_dir_all(&root).unwrap();
    }
}
