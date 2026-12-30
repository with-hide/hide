//! Reporting a pane's agent to the core: its turn and its subagent counts.
//!
//! The report is one hook request to hided (`HookCommand::Status`), which proves the caller is in
//! the pane like every other hook request and hands the report to the core
//! (PRD engine-bundle-1 D-7). The request ends
//! within [`REPORT_TIMEOUT`], so a daemon that is gone or does not answer
//! costs the agent's turn that long and no more (B13).

use schemars::JsonSchema;
use std::fs;
use std::io;
use std::path::Path;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::runtime::{AgentRuntime, HookEvent};

/// How long one report may hold the agent's hook slot.
pub const REPORT_TIMEOUT: Duration = Duration::from_secs(2);

/// What the helper leaves the agent of its hook's time: the process ends
/// and the agent reads its answer within it.
const EXIT_MARGIN: Duration = Duration::from_millis(500);

/// When a report of the hook started at `started` for `event` must end: at
/// most [`REPORT_TIMEOUT`] from `now`, and inside the time the agent gives
/// the hook (`install::hook_timeout`, what the entry asks for), counted
/// from the hook's start rather than from the work before the report.
pub fn deadline(started: Instant, runtime: AgentRuntime, event: HookEvent) -> Instant {
    let budget = Duration::from_secs(crate::install::hook_timeout(runtime, event));
    (Instant::now() + REPORT_TIMEOUT).min(started + budget.saturating_sub(EXIT_MARGIN))
}

/// One hook event's report on the pane's agent, as the core keeps it.
#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct HookStatusReport {
    /// The adapter id of the runtime that reported.
    pub runtime: String,
    /// The hook protocol the helper speaks (`HOOK_VERSION`).
    pub version: u32,
    /// The agent's own id of the session the event came from, when the
    /// hook's input named one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
    /// The turn this event says the session is in; absent for an event that
    /// says nothing about it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turn: Option<HookTurn>,
    /// The session's subagent counts after this event; absent for an event
    /// whose counts are not known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub counts: Option<HookCounts>,
    /// The subagents the session runs now that its agent names, oldest
    /// first, at most [`SUBAGENTS_REPORTED`]: what each is and since when, as
    /// the hook heard it. Sent with `counts`, which also counts the ones the
    /// agent names no id for; absent with them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subagents: Option<Vec<HookSubagent>>,
    /// The event a session start is: a new session's report clears the
    /// turn the pane's earlier session left.
    #[serde(default)]
    pub session_start: bool,
    /// The calls whose permission the operator has not answered yet
    /// (`counters::Said::Asks`, `hide_session::calls::key`), oldest first:
    /// the session waits on the operator while any is open, whatever its
    /// turn says. Absent for an event that says nothing of them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub waiting: Option<Vec<String>>,
    /// At a session's start, the account variables set in the agent's
    /// process (`account::reported_variables`), empty for its default
    /// account: the core reads a pane the operator started by hand in that
    /// account (PRD agent-profiles D-03, D-35). Absent on every other event,
    /// for an agent Hide keeps no accounts of, and from a helper that
    /// predates it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<Vec<(String, String)>>,
    /// Why the provider refused the turn this event ended (Claude Code's
    /// `StopFailure`); absent on every other event.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refused: Option<HookRefusal>,
    /// What the permission request this event is asks to run, whichever
    /// agent sent it (`HookAsked`); absent on every other event. A report
    /// that says a turn and carries none ends the one before it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asked: Option<HookAsked>,
    /// How many tasks other than subagents the agent's own list says run as
    /// its turn ends (Claude Code's `Stop` input, `background_tasks`: a shell
    /// it started in the background): the turn waits on them, and the core
    /// rests it as waiting at once instead of waiting for the session read
    /// that would show them. Absent on every other event and from an agent
    /// whose input has no such list, and zero is a list that names none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background: Option<u32>,
    /// Whether the agent's own hook tells, as a waiting turn, when something
    /// covers its prompt while the prompt stays on show, and when that goes.
    /// The core rings an agent whose adapter says so
    /// (`hide_agent_adapter::Bell::covered_unseen`) only in a pane that said
    /// yes. Absent on a report that says nothing of it, as every one of an
    /// agent whose screen shows what covers it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tells_cover: Option<bool>,
}

/// The most bytes of a command a permission request reports. A card shows
/// two lines of at most 200 characters (`hided/src/mobile/calls.rs`), so a
/// longer command only has to arrive as cut.
pub const ASKED_COMMAND_LIMIT: usize = 1024;

/// The command a permission request asks to run: `tool_input.command`,
/// which Claude Code's shell and Codex's shell and edit tools carry, cut to
/// [`ASKED_COMMAND_LIMIT`] bytes with `cut` saying so. An agent that records
/// the call in its session file only once it is allowed (Codex) names it
/// nowhere else while the operator is asked.
#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "AgentAsked")]
pub struct HookAsked {
    pub command: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub cut: bool,
    /// `command` names the files of a patch, not a line the agent's dialog
    /// draws, so no screen can be checked against it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub patch: bool,
}

/// What an edit tool's input holds in place of a command: a patch, which
/// opens with this line and names each file it changes after one of the
/// headers below. The card names the files, not the patch's lines.
const PATCH_ENVELOPE: &str = "*** Begin Patch";
const PATCH_HEADERS: [&str; 3] = ["*** Add File: ", "*** Update File: ", "*** Delete File: "];

impl HookAsked {
    /// The command `command` names, cut at a character boundary; `None` for
    /// one of no words, which the card could not check against anything. A
    /// patch is named by the files it changes (`apply_patch: a.rs, b.rs`).
    pub fn of(command: &str) -> Option<Self> {
        if command.trim().is_empty() {
            return None;
        }
        if command.trim_start().starts_with(PATCH_ENVELOPE) {
            let files: Vec<&str> = command
                .lines()
                .filter_map(|line| {
                    PATCH_HEADERS
                        .iter()
                        .find_map(|header| line.strip_prefix(header))
                })
                .map(str::trim)
                .collect();
            if !files.is_empty() {
                return Self::of_line(&format!("apply_patch: {}", files.join(", "))).map(|named| {
                    Self {
                        patch: true,
                        ..named
                    }
                });
            }
        }
        Self::of_line(command)
    }

    fn of_line(command: &str) -> Option<Self> {
        let mut end = command.len().min(ASKED_COMMAND_LIMIT);
        while !command.is_char_boundary(end) {
            end -= 1;
        }
        Some(Self {
            command: command[..end].to_owned(),
            cut: end < command.len(),
            patch: false,
        })
    }
}

/// The longest refusal line a report carries, in bytes: one line of a
/// letter, never the agent's whole message.
pub const REFUSAL_LINE_LIMIT: usize = 200;

/// Why the provider refused a turn, as the agent said it: a usage limit or
/// another API error, and the first line it showed for it.
#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct HookRefusal {
    pub kind: RefusalKind,
    pub line: String,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RefusalKind {
    /// The account's usage limit (`rate_limit`).
    Limit,
    /// Any other refusal: the provider failed, was overloaded or refused
    /// the request.
    Error,
}

impl HookRefusal {
    /// The refusal a Claude Code `StopFailure` input names, read whole:
    /// `error`, one of its kinds (`rate_limit`, `server_error`,
    /// `overloaded`, ...), and the first line of `last_assistant_message`,
    /// cut to [`REFUSAL_LINE_LIMIT`]. None for an input cut short or that
    /// names no `error`.
    pub fn read(payload: &[u8], truncated: bool) -> Option<Self> {
        #[derive(Deserialize)]
        struct Input {
            error: Option<String>,
            last_assistant_message: Option<String>,
        }
        if truncated {
            return None;
        }
        let input = serde_json::from_slice::<Input>(payload).ok()?;
        let error = input.error?;
        let kind = if error == "rate_limit" {
            RefusalKind::Limit
        } else {
            RefusalKind::Error
        };
        let shown = input
            .last_assistant_message
            .as_deref()
            .and_then(|message| message.lines().map(str::trim).find(|line| !line.is_empty()))
            .unwrap_or(error.as_str());
        Some(Self {
            kind,
            line: cut_line(shown),
        })
    }
}

/// `line`, cut to [`REFUSAL_LINE_LIMIT`].
fn cut_line(line: &str) -> String {
    let mut end = line.len().min(REFUSAL_LINE_LIMIT);
    while !line.is_char_boundary(end) {
        end -= 1;
    }
    line[..end].to_owned()
}

/// Why the turn a script saw end failed, as its host said it: `kind`, the
/// host's own name for the failure where it has one, and its message.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct TurnFailure {
    pub kind: Option<String>,
    pub message: String,
    /// It was told before: the turn is said again because something that
    /// stood over it closed, and nothing failed anew.
    pub again: bool,
}

/// The names a host has for an account that has used up what it may use:
/// OpenCode's error, Hermes's failure class, and the providers' own types,
/// which Hermes passes on beside it.
const USED_UP_KINDS: [&str; 4] = [
    "provider.quota",
    "billing",
    "usage_limit_reached",
    "insufficient_quota",
];

/// The words by which the providers behind Pi, omp, Hermes and OpenCode say
/// the same in a message: a plan's window (OpenAI's, Anthropic's refusals for
/// a subscription), a quota, or credits that ran out. A bare `quota` or
/// `billing` is none of them: a limit of the minute names both.
const USED_UP: [&str; 11] = [
    "usage limit",
    "usage_limit",
    "insufficient_quota",
    "exceeded your current quota",
    "quota reached",
    "account's rate limit",
    "out of credits",
    "out of extra usage",
    "credit balance",
    "insufficient credits",
    "insufficient balance",
];

/// A limit of the minute, which passes by itself, whatever else it says.
const PASSING: [&str; 7] = [
    "per minute",
    "per-minute",
    "perminute",
    "per min",
    "per second",
    "(rpm)",
    "(tpm)",
];

impl From<TurnFailure> for HookRefusal {
    fn from(failed: TurnFailure) -> Self {
        let said = failed.message.trim();
        let words = said.to_lowercase();
        let has = |any: &[&str]| any.iter().any(|word| words.contains(word));
        let named = failed.kind.as_deref().unwrap_or_default();
        let named = named
            .split_whitespace()
            .any(|kind| USED_UP_KINDS.contains(&kind));
        let kind = if (named || has(&USED_UP)) && !has(&PASSING) {
            RefusalKind::Limit
        } else {
            RefusalKind::Error
        };
        // Pi passes on the provider's answer as it came: its message is the
        // line a person reads.
        let answered = said
            .find('{')
            .and_then(|at| serde_json::from_str::<serde_json::Value>(&said[at..]).ok())
            .and_then(|answer| {
                ["/message", "/error/message"]
                    .iter()
                    .find_map(|at| answer.pointer(at)?.as_str().map(str::to_owned))
            });
        let line = answered.as_deref().unwrap_or(said);
        let line = line.lines().map(str::trim).find(|line| !line.is_empty());
        Self {
            kind,
            line: cut_line(line.or(failed.kind.as_deref()).unwrap_or("error")),
        }
    }
}

/// Where a session's turn stands, as its hook saw it.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum HookTurn {
    /// A prompt was submitted, or a tool runs.
    Working,
    /// The turn ended.
    Done,
    /// The agent asks the operator for a permission or an answer.
    Waiting,
    /// The agent waits at its prompt without having finished a turn: the
    /// operator interrupted it. A turn that already ended stays ended.
    Idle,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct HookCounts {
    pub working: u32,
    pub done: u32,
}

/// The most running subagents one report lists: the screens list a session's
/// subagents under its row, and a session running more says how many more.
pub const SUBAGENTS_REPORTED: usize = 16;

/// The running subagents a report lists: the oldest [`SUBAGENTS_REPORTED`],
/// since the screens list them oldest first and say how many more run.
pub fn reported_subagents(running: &[HookSubagent]) -> Vec<HookSubagent> {
    running.iter().take(SUBAGENTS_REPORTED).cloned().collect()
}

/// The longest kind a report carries, in characters.
pub const SUBAGENT_KIND_LIMIT: usize = 64;

/// The longest task a report carries, in characters: one short line, never
/// the prompt the agent gave its subagent.
pub const SUBAGENT_TASK_LIMIT: usize = 120;

/// One subagent a session runs, as its hook heard of it: the agent's id for
/// it, the agent's name for its kind and the task it was given when the agent
/// says them, and when the hook first heard it run.
#[derive(Clone, Debug, Default, Eq, PartialEq, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "SubagentRow")]
pub struct HookSubagent {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started_unix_ms: Option<u64>,
}

/// `text` as one line a row can show: its first non-empty line, trimmed,
/// without control characters, cut to `limit` characters; `None` when
/// nothing is left.
pub fn subagent_words(text: &str, limit: usize) -> Option<String> {
    let line = text.lines().map(str::trim).find(|line| !line.is_empty())?;
    let words: String = line
        .chars()
        .filter(|character| !character.is_control())
        .take(limit)
        .collect();
    let words = words.trim();
    (!words.is_empty()).then(|| words.to_owned())
}
/// Sends `report` for the pane, until `deadline`. A refusal or a failure to
/// ask comes back as the cause it is recorded under
/// ([`crate::delivery::refusal_cause`]).
pub fn report(report: &HookStatusReport, deadline: Instant) -> Result<(), String> {
    crate::delivery::ask(
        crate::hook_request::HookCommand::Status {
            report: report.clone(),
        },
        deadline,
    )
    .map(|_| ())
    .map_err(|failure| failure.code.to_owned())
}

/// Which step of one event failed. The failure record carries it, and the
/// journey reads it instead of guessing from the sentence: the same cause
/// text can be a refused pane record or a report the core did not take.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FailureKind {
    /// The pane's record could not be written; the report still went.
    Record,
    /// The report did not reach the core; the record was kept.
    Report,
    /// Both failed in one event; each one's own sentence is beside this.
    RecordAndReport,
}

/// The last report that did not reach the core, kept so the failure is a
/// sentence in `doctor` and in Settings rather than a pane that quietly
/// reads as uninstrumented (engineering rules 4 and 10).
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct ReportFailure {
    pub pane_id: String,
    /// The adapter id of the agent whose hook reported.
    #[serde(default)]
    pub agent: String,
    pub event: String,
    pub error: String,
    pub at_unix_ms: u64,
    /// Which step failed, so a reader names the cause without reading the
    /// sentence. Absent in a record an earlier build wrote, whose kind is
    /// then unknown rather than guessed from its words.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<FailureKind>,
    /// The pane record's own sentence, when that step failed; both are kept
    /// so one failure never hides the other.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub record_error: Option<String>,
    /// The report's own sentence, when that step failed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub report_error: Option<String>,
}

impl ReportFailure {
    /// The one sentence both surfaces show.
    pub fn message(&self) -> String {
        format!(
            "The hook could not report to Hide for pane {} on {}: {}",
            self.pane_id, self.event, self.error
        )
    }
}

/// What one event's two steps did: keeping the record the counts and the
/// turn are read from, and reporting the session to the core. Both are kept
/// apart so a failure of one never hides the other
/// (engineering rules 4 and 10).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Outcome {
    pub kept: Result<(), String>,
    pub reported: Result<(), String>,
}

/// The outcome of an event that kept its record and reported itself.
pub fn outcome(kept: Result<(), String>, reported: Result<(), String>) -> Outcome {
    Outcome { kept, reported }
}

impl Outcome {
    /// Whether both steps went: the one answer a caller that only says
    /// "reported" reads.
    pub fn is_ok(&self) -> bool {
        self.kept.is_ok() && self.reported.is_ok()
    }

    /// The one sentence the failure record's `error` holds: the step that
    /// failed, or both when both did.
    fn message(&self) -> Option<String> {
        match (&self.kept, &self.reported) {
            (Ok(()), Ok(())) => None,
            (Err(kept), Ok(())) => Some(kept.clone()),
            (Ok(()), Err(reported)) => Some(reported.clone()),
            (Err(kept), Err(reported)) => Some(format!("{kept}; {reported}")),
        }
    }

    /// Which step failed, in the record's own terms.
    fn kind(&self) -> Option<FailureKind> {
        match (&self.kept, &self.reported) {
            (Ok(()), Ok(())) => None,
            (Err(_), Ok(())) => Some(FailureKind::Record),
            (Ok(()), Err(_)) => Some(FailureKind::Report),
            (Err(_), Err(_)) => Some(FailureKind::RecordAndReport),
        }
    }
}

/// Records the outcome of one report for the pane this process runs in: the
/// failure record and its log line go in the folder the hooks' records of
/// this process's daemon and installation live in
/// ([`crate::route::pane_records`]), so a helper's failure and the app's
/// never overwrite each other, and the pane a start waits on is the pane
/// whose failure `doctor`, a node and the journey find.
///
/// A failure replaces the last one and a success clears it, so the file
/// describes the hook's current state rather than its history. One kept as
/// [`SHARED_PROCESS`] is not about one report: only
/// [`shared_process_answers`] ends it.
pub fn record_outcome(
    home: &Path,
    pane_id: &str,
    agent: &str,
    event: &str,
    outcome: &Outcome,
) -> io::Result<()> {
    record_outcome_at(
        &crate::route::pane_records(home)?,
        pane_id,
        agent,
        event,
        outcome,
    )
}

/// [`record_outcome`] in a records folder named directly: the daemon's own,
/// as a test names it without reading this process's environment.
pub fn record_outcome_at(
    records: &Path,
    pane_id: &str,
    agent: &str,
    event: &str,
    outcome: &Outcome,
) -> io::Result<()> {
    let path = records.join("last-report-failure.json");
    let Some(error) = outcome.message() else {
        if matches!(last_failure_at(records), Ok(Some(kept)) if kept.event == SHARED_PROCESS) {
            return Ok(());
        }
        return match fs::remove_file(&path) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(error),
        };
    };
    let failure = ReportFailure {
        pane_id: pane_id.to_owned(),
        agent: agent.to_owned(),
        event: event.to_owned(),
        error,
        at_unix_ms: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|elapsed| elapsed.as_millis() as u64)
            .unwrap_or(0),
        kind: outcome.kind(),
        record_error: outcome.kept.as_ref().err().cloned(),
        report_error: outcome.reported.as_ref().err().cloned(),
    };
    // The file holds the hook's state now, which the next success
    // clears; the log keeps every report that did not arrive. Both
    // are written, and a log that could not be is named to the
    // caller rather than dropped, since a failure record that is
    // lost is the thing `doctor` and Settings exist to show
    // (engineering rules 4 and 10).
    let logged = crate::hook_log::append_line(
        &crate::hook_log::log_path_at(records),
        &serde_json::json!({
            "component": "agent_hooks",
            "kind": "report.failed",
            "failure": failure.kind,
            "pane": failure.pane_id,
            "agent": failure.agent,
            "event": failure.event,
            "cause": failure.error,
            "at_unix_ms": failure.at_unix_ms,
        })
        .to_string(),
    );
    if let Some(parent) = path.parent() {
        hide_platform::fs::private::create_dir_all(parent)?;
    }
    let recorded = fs::write(&path, serde_json::to_vec(&failure)?);
    match (logged, recorded) {
        (Ok(()), Ok(())) => Ok(()),
        (Err(log), Ok(())) => Err(log),
        (Ok(()), Err(record)) => Err(record),
        (Err(log), Err(record)) => Err(io::Error::other(format!(
            "the log could not be written ({log}) and neither could the record ({record})"
        ))),
    }
}

/// [`record_outcome`], reporting a record that could not be written on
/// standard error rather than leaving the hook silent: the agent runs the
/// hook's process, and what it prints reaches the pane, so a hook whose
/// records folder is refused still says why (engineering rule 10).
///
/// When the failure record itself cannot be kept, both sentences are
/// printed: the step that failed and the record that could not hold it, so
/// the agent is never left with only the second.
#[allow(
    clippy::disallowed_macros,
    reason = "a hook's standard error is what the agent runtime shows the agent, so printing to it is the hook's output"
)]
pub fn record_and_say(home: &Path, pane_id: &str, agent: &str, event: &str, outcome: &Outcome) {
    if let Err(error) = record_outcome(home, pane_id, agent, event, outcome) {
        if let Some(original) = outcome.message() {
            eprintln!("hide-agent-hooks: {original}");
        }
        eprintln!("hide-agent-hooks: the hook's failure record was not kept: {error}");
    }
}

/// The event a failure is kept under when an agent's one shared process runs
/// without Hide's script. It says how that process stands, so no other
/// report's success ends it, another agent's or another pane's.
pub const SHARED_PROCESS: &str = "shared process";

/// Notes that Hide's script answers in the process every conversation of
/// `agent` runs in, whichever build wrote it, and ends the failure that said
/// it does not.
pub fn shared_process_answers(home: &Path, agent: &str) -> io::Result<()> {
    let records = crate::route::pane_records(home)?;
    hide_platform::fs::private::create_dir_all(&records)?;
    fs::write(heard_file(&records, agent), b"")?;
    if last_failure_at(&records)?
        .is_some_and(|kept| kept.event == SHARED_PROCESS && kept.agent == agent)
    {
        fs::remove_file(records.join("last-report-failure.json"))?;
    }
    Ok(())
}

/// Whether Hide's script answered in `agent`'s shared process since `started`,
/// which is when that process began: one that began earlier than the script's
/// file was written still answers with the script before it.
pub fn shared_process_answered_since(
    home: &Path,
    agent: &str,
    started: SystemTime,
) -> io::Result<bool> {
    match fs::metadata(heard_file(&crate::route::pane_records(home)?, agent)) {
        Ok(heard) => Ok(heard.modified()? >= started),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

/// Written each time the script in `agent`'s shared process asks for a
/// conversation; its time is the answer.
fn heard_file(records: &Path, agent: &str) -> std::path::PathBuf {
    records.join(format!("{agent}-shared-process.heard"))
}

/// The last recorded failure for the pane this process runs in, from the
/// folder that pane's hook wrote to ([`crate::route::pane_records`]), or
/// none when the last report succeeded or no report has run.
///
/// A file that cannot be read back is reported as a failure of its own
/// rather than read as "no failure", and a route or a read that fails is
/// that error, not a clean bill (engineering rule 4).
pub fn last_failure(home: &Path) -> io::Result<Option<ReportFailure>> {
    last_failure_at(&crate::route::pane_records(home)?)
}

/// [`last_failure`] in a records folder named directly: the one a daemon's
/// node, doctor and a test read, which is the folder the hook of the same
/// daemon wrote to.
///
/// `NotFound` is the one answer that means absence: no report has failed
/// there, or the file a success removed is gone. Every other read error is
/// kept as this caller's error, so a records folder this process may not
/// read is `Hook records unreadable` in `doctor` and Settings rather than
/// the same empty answer as a hook that never failed (engineering rule 4).
pub fn last_failure_at(records: &Path) -> io::Result<Option<ReportFailure>> {
    let path = records.join("last-report-failure.json");
    let raw = match fs::read(&path) {
        Ok(raw) => raw,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => {
            return Err(io::Error::new(
                error.kind(),
                format!("{} could not be read: {error}", path.display()),
            ));
        }
    };
    Ok(match serde_json::from_slice(&raw) {
        Ok(failure) => Some(failure),
        Err(error) => Some(ReportFailure {
            error: format!("{} could not be read back: {error}", path.display()),
            kind: None,
            ..ReportFailure::default()
        }),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// The words each host handed its script when a stand-in refused it as a
    /// used-up account is refused (Pi 1.9.1, omp 19.4.11, OpenCode 2.6.7 and
    /// Hermes, 2026-12-30), beside failures that say nothing of the account.
    #[test]
    fn a_failed_turn_is_a_limit_where_the_account_is_used_up() {
        let read = |kind: Option<&str>, message: &str| {
            let refused = HookRefusal::from(TurnFailure {
                kind: kind.map(str::to_owned),
                message: message.to_owned(),
                again: false,
            });
            (refused.kind, refused.line)
        };
        let reached = "The usage limit has been reached";
        let exceeded =
            "You exceeded your current quota, please check your plan and billing details.";
        for (kind, message, line) in [
            (
                None,
                format!(r#"429: {{"type":"usage_limit_reached","message":"{reached}","resets_in_seconds":7200}}"#),
                reached.to_owned(),
            ),
            (
                None,
                format!("429 {reached} (type=usage_limit_reached param=usage_limit_reached)"),
                format!("429 {reached} (type=usage_limit_reached param=usage_limit_reached)"),
            ),
            (Some("provider.quota"), exceeded.to_owned(), exceeded.to_owned()),
            (Some("billing"), "HTTP 402".to_owned(), "HTTP 402".to_owned()),
            (
                None,
                r#"429 {"type":"error","error":{"type":"rate_limit_error","message":"This request would exceed your account's rate limit."}}"#.to_owned(),
                "This request would exceed your account's rate limit.".to_owned(),
            ),
        ] {
            assert_eq!(read(kind, &message), (RefusalKind::Limit, line));
        }
        for (message, line) in [
            (
                "503 upstream connect error\nretry",
                "503 upstream connect error",
            ),
            (
                "Rate limit reached for requests per min (RPM): Limit 3. Visit /account/billing",
                "Rate limit reached for requests per min (RPM): Limit 3. Visit /account/billing",
            ),
            (
                "Resource has been exhausted (e.g. check quota).",
                "Resource has been exhausted (e.g. check quota).",
            ),
            ("", "error"),
        ] {
            assert_eq!(read(None, message), (RefusalKind::Error, line.to_owned()));
        }
    }

    #[test]
    fn a_refusal_is_a_limit_only_for_rate_limit_and_keeps_one_cut_line() {
        let read =
            |input: serde_json::Value| HookRefusal::read(input.to_string().as_bytes(), false);
        assert_eq!(
            read(json!({"error": "server_error",
                        "last_assistant_message": "\nAPI Error: 500 Internal server error.\nmore"})),
            Some(HookRefusal {
                kind: RefusalKind::Error,
                line: "API Error: 500 Internal server error.".to_owned()
            })
        );
        assert_eq!(
            read(json!({"error": "overloaded"})),
            Some(HookRefusal {
                kind: RefusalKind::Error,
                line: "overloaded".to_owned()
            })
        );
        let long = read(json!({"error": "rate_limit", "last_assistant_message": "한".repeat(100)}))
            .unwrap();
        assert_eq!(long.kind, RefusalKind::Limit);
        assert_eq!(
            long.line,
            "한".repeat(66),
            "cut on a character inside the limit"
        );
        assert_eq!(
            read(json!({"last_assistant_message": "no error named"})),
            None
        );
        assert_eq!(HookRefusal::read(br#"{"error":"rate_limit"}"#, true), None);
    }

    /// A request's command is kept whole up to the limit, cut at a character
    /// boundary past it with `cut` saying so, and a patch is named by the
    /// files it changes; a blank command names nothing.
    #[test]
    fn the_command_a_request_asks_to_run_is_bounded_and_a_patch_is_named_by_its_files() {
        let whole = HookAsked::of("cargo test --workspace").unwrap();
        assert_eq!(
            (whole.command.as_str(), whole.cut),
            ("cargo test --workspace", false)
        );
        assert_eq!(HookAsked::of("  \n "), None);
        let exact = "x".repeat(ASKED_COMMAND_LIMIT);
        assert!(!HookAsked::of(&exact).unwrap().cut);
        // A character that straddles the limit is left out whole.
        let wide = format!("{}한", "x".repeat(ASKED_COMMAND_LIMIT - 1));
        let cut = HookAsked::of(&wide).unwrap();
        assert_eq!(
            (cut.command.len(), cut.cut),
            (ASKED_COMMAND_LIMIT - 1, true)
        );
        let patch = "*** Begin Patch\n*** Update File: src/a.rs\n@@\n-x\n+y\n*** Delete File: old.rs\n*** End Patch\n";
        let named = HookAsked::of(patch).unwrap();
        assert_eq!(
            (named.command.as_str(), named.patch),
            ("apply_patch: src/a.rs, old.rs", true)
        );
        // An envelope that names no file is kept as it is.
        let bare = HookAsked::of("*** Begin Patch\n*** End Patch").unwrap();
        assert_eq!(
            (bare.command.as_str(), bare.patch),
            ("*** Begin Patch\n*** End Patch", false)
        );
    }

    fn scratch(name: &str) -> std::path::PathBuf {
        let root = std::env::temp_dir().join(format!(
            "hide-agent-hooks-report-{name}-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).expect("scratch directory");
        root
    }

    #[test]
    fn a_report_names_the_agent_its_session_turn_and_counts() {
        let report = HookStatusReport {
            runtime: "claude".to_owned(),
            version: crate::HOOK_VERSION,
            session: Some("s-1".to_owned()),
            turn: Some(HookTurn::Waiting),
            counts: Some(HookCounts {
                working: 2,
                done: 5,
            }),
            subagents: None,
            session_start: false,
            waiting: None,
            account: None,
            refused: None,
            asked: None,
            background: None,
            tells_cover: None,
        };
        assert_eq!(
            serde_json::to_value(&report).unwrap(),
            json!({"runtime": "claude", "version": crate::HOOK_VERSION, "session": "s-1",
                "turn": "waiting", "counts": {"working": 2, "done": 5}, "session_start": false})
        );
        // What an event says nothing about stays out of the report.
        let bare: HookStatusReport =
            serde_json::from_value(json!({"runtime": "grok", "version": crate::HOOK_VERSION}))
                .unwrap();
        assert_eq!(
            (bare.session, bare.turn, bare.counts, bare.account),
            (None, None, None, None)
        );
        // A session's start says the account its agent runs in; the default
        // account is an empty list, not an absent one.
        let started: HookStatusReport = serde_json::from_value(json!({
            "runtime": "claude-code", "version": crate::HOOK_VERSION, "session_start": true,
            "account": [["CLAUDE_CONFIG_DIR", "/accounts/claude-a"]],
        }))
        .unwrap();
        assert_eq!(
            started.account,
            Some(vec![(
                "CLAUDE_CONFIG_DIR".to_owned(),
                "/accounts/claude-a".to_owned()
            )])
        );
    }

    #[test]
    fn a_failure_is_recorded_with_its_pane_agent_and_event_and_a_success_clears_it() {
        let root = scratch("failure");
        let failed = outcome(
            Ok(()),
            Err("The hook could not reach Hide: unavailable".to_owned()),
        );
        record_outcome_at(&root, "w1:p1", "claude", "Stop", &failed).expect("record");
        let failure = last_failure_at(&root)
            .expect("records read")
            .expect("a failure is remembered");
        assert_eq!(
            (
                failure.pane_id.as_str(),
                failure.agent.as_str(),
                failure.event.as_str(),
                failure.kind,
            ),
            ("w1:p1", "claude", "Stop", Some(FailureKind::Report))
        );
        assert!(failure.message().contains("w1:p1"));
        record_outcome_at(&root, "w1:p1", "claude", "Stop", &outcome(Ok(()), Ok(())))
            .expect("clear");
        assert!(last_failure_at(&root).expect("records read").is_none());
        // The log keeps the failure the success cleared from the record, and
        // names the step beside the sentence.
        let log = fs::read_to_string(crate::hook_log::log_path_at(&root)).unwrap();
        let line: serde_json::Value = serde_json::from_str(log.lines().last().unwrap()).unwrap();
        assert_eq!(
            (
                &line["kind"],
                &line["failure"],
                &line["pane"],
                &line["event"],
                &line["cause"]
            ),
            (
                &json!("report.failed"),
                &json!("report"),
                &json!("w1:p1"),
                &json!("Stop"),
                &json!("The hook could not reach Hide: unavailable")
            )
        );
        fs::remove_dir_all(&root).ok();
    }

    /// A refused pane record and a report that never reached the core each
    /// name their own step, and both sentences are kept apart when both
    /// failed, so one failure never hides the other (engineering rule 4).
    #[test]
    fn each_failing_step_is_named_and_both_are_kept_when_both_fail() {
        let root = scratch("kinds");
        let record_only = outcome(
            Err("the pane's count could not be changed: denied".to_owned()),
            Ok(()),
        );
        record_outcome_at(&root, "w1:p1", "claude", "SessionStart", &record_only).unwrap();
        let failure = last_failure_at(&root).unwrap().unwrap();
        assert_eq!(failure.kind, Some(FailureKind::Record));
        assert_eq!(
            (
                failure.record_error.as_deref(),
                failure.report_error.as_deref()
            ),
            (Some("the pane's count could not be changed: denied"), None)
        );

        let both = outcome(
            Err("the pane's count could not be changed: denied".to_owned()),
            Err("The hook could not reach Hide: unavailable".to_owned()),
        );
        record_outcome_at(&root, "w1:p1", "claude", "SessionStart", &both).unwrap();
        let failure = last_failure_at(&root).unwrap().unwrap();
        assert_eq!(failure.kind, Some(FailureKind::RecordAndReport));
        assert_eq!(
            (
                failure.record_error.as_deref(),
                failure.report_error.as_deref()
            ),
            (
                Some("the pane's count could not be changed: denied"),
                Some("The hook could not reach Hide: unavailable")
            )
        );
        assert_eq!(
            failure.error,
            "the pane's count could not be changed: denied; The hook could not reach Hide: unavailable"
        );
        fs::remove_dir_all(&root).ok();
    }

    /// A record an earlier build wrote holds no kind, and is read back as an
    /// unknown kind with its own sentence, never guessed into a report
    /// failure from its words: the old plugin's turn path wrote record
    /// failures there too.
    #[test]
    fn a_record_without_a_kind_stays_unknown_and_keeps_its_sentence() {
        let root = scratch("legacy");
        let path = root.join("last-report-failure.json");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(
            &path,
            json!({
                "pane_id": "w1:p1", "agent": "opencode", "event": "turn",
                "error": "the pane's record could not be changed: denied", "at_unix_ms": 7,
            })
            .to_string(),
        )
        .unwrap();
        let failure = last_failure_at(&root)
            .expect("records read")
            .expect("read back");
        assert_eq!(failure.kind, None);
        assert_eq!(
            failure.error,
            "the pane's record could not be changed: denied"
        );
        assert_eq!(
            (failure.record_error, failure.report_error),
            (None, None),
            "an earlier record names no step of its own"
        );
        fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn an_unreadable_failure_record_is_a_failure_not_a_clean_bill() {
        let root = scratch("unreadable");
        let path = root.join("last-report-failure.json");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, b"not json").unwrap();
        let failure = last_failure_at(&root)
            .expect("records read")
            .expect("reported");
        assert!(failure.error.contains("could not be read back"));
        fs::remove_dir_all(&root).ok();
    }
}
