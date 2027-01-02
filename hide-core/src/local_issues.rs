//! Local issues: the issue source for a project that keeps its issues on this
//! Mac rather than on GitHub (the Tasks board's `Local` adapter, `tasks.rs`).
//!
//! Every project's local issues live in one file in hided's state directory,
//! `local-issues.json` beside `core-state.json`, keyed by the project's path:
//! the core's own machine's projects under `projects`, and a node's that
//! dials the core under `devices` by that node's id, which is the slot a core
//! move before 1.2.0 wrote the machine giving up the core into, so its
//! issues were the same ones after the move. The runtime reads it once when it is created, before any
//! lock exists, holds the store in memory, applies a change there at once,
//! and hands the whole store to a save thread, so no file I/O happens under
//! the runtime mutex (the UI state's own save pattern, `write_ui_state`).
//!
//! An issue is numbered per project from 1 and shown as `L-<n>`; a number is
//! never reused, so a link written into a branch keeps naming the same issue.
//!
//! The same record is the operator's to-do (the task board): beside its title
//! and memo it holds what there is to do and when it is done. One of no
//! project is kept under [`NO_PROJECT`], which no project's path is, so an
//! older Hide keeps it and shows it nowhere.
//!
//! What it says ([`LocalIssue::spec`]) is one and kept; each hand over of it
//! to an agent is a [`Run`] of its own beside it, newest last. Who runs, how
//! a run is followed and where the card stands is `runtime/todos.rs`.

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

/// The file format version this code writes and reads.
const VERSION: u32 = 1;
/// Issues one project may hold. Creating past it is refused, not truncated.
pub const ISSUES_PER_PROJECT: usize = 2_000;
/// Projects the store may hold, every machine's together.
pub const PROJECTS: usize = 500;
/// The key the to-dos of no project (`내 일`) are kept under on the core's own
/// machine.
pub const NO_PROJECT: &str = "";
/// A title is one line of at most this many characters.
pub const TITLE_LIMIT: usize = 256;
/// A body is at most this many bytes.
pub const BODY_LIMIT: usize = 64 * 1024;
/// The runs a to-do keeps; past it the oldest goes.
pub const RUNS_KEPT: usize = 10;
/// The words for one run alone, and what an agent or the operator says of its
/// end, are each at most this many bytes.
pub const WORDS_LIMIT: usize = 8 * 1024;

/// When a to-do is done (`완료 기준`): once the operator looked at it, once
/// its pull request merged, or the operator's own sentence.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(schemars::JsonSchema), schemars(rename = "TodoCriterion"))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Criterion {
    Confirm,
    Merge,
    Said { text: String },
}

/// Who ended a to-do.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(schemars::JsonSchema), schemars(rename = "TodoEnder"))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Ender {
    Operator,
    /// An agent, by its kind.
    Agent {
        agent: String,
    },
    /// A Hide Bot bot or a connected program, by its name.
    Bot {
        name: String,
    },
    /// Hide, once the run's pull request merged.
    Merge,
}

/// Who ended a to-do and what they said of it; when is its
/// `closed_at_unix_ms`.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Ending {
    pub by: Ender,
    /// What the agent saw, the operator's own words, or the pull request.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
}

/// Where a run's agent is: the pane it was last seen in and the conversation
/// it had there. The pane is enough before it names its conversation.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct RunPlace {
    pub pane_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_id: Option<String>,
}

/// A `지금 알리기`: the spec it tells of and, once it is kept, the letter that
/// says so, which is taken back when the agent reads that spec first.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Told {
    pub spec: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub letter: Option<String>,
}

/// What a run's agent asks the operator to look at.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Said {
    pub at_unix_ms: u64,
    pub text: String,
}

/// One hand over of a to-do to an agent, which nothing of the to-do's spec is
/// mixed into.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub struct Run {
    pub agent: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
    /// The operator's words for this time only.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub words: String,
    pub started_at_unix_ms: u64,
    /// The spec the agent read last ([`LocalIssue::spec`]).
    pub read: String,
    /// What the operator had the agent told of (`지금 알리기`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub told: Option<Told>,
    /// The folder it works in, once it is made.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<String>,
    /// None until its pane is made.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<RunPlace>,
    /// Its agent was seen at work or asking, so one at rest now stopped.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub begun: bool,
    /// Why its start did not come through, as the code the screen words.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failure: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub said: Option<Said>,
    /// The operator took the to-do back from it; its agent works on alone.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub off: bool,
    /// How the to-do ended while this was its run, kept when it is brought
    /// back.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ended: Option<Ending>,
    /// The merged pull requests, by address, that ended it, so the same merge
    /// ends it once.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub merged: Vec<String>,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(from = "StoredIssue", into = "StoredIssue")]
pub struct LocalIssue {
    /// The explicit add intent, retained through restart and title edits.
    pub intent: Option<String>,
    pub number: u32,
    pub title: String,
    /// What there is to do (`할 것`), empty while nothing is written.
    pub work: String,
    /// The memo.
    pub body: String,
    pub criterion: Option<Criterion>,
    /// The agent it was handed to wrote the criterion, which the operator had
    /// left blank.
    pub criterion_by_agent: bool,
    pub open: bool,
    pub created_at_unix_ms: u64,
    pub updated_at_unix_ms: u64,
    /// Actual closure, unchanged by edits; absent in older stores.
    pub closed_at_unix_ms: Option<u64>,
    /// Who ended it and why; absent while it is open and in older stores.
    pub ended: Option<Ending>,
    /// Newest last, at most [`RUNS_KEPT`].
    pub runs: Vec<Run>,
}

/// The parts of a to-do's spec, by the names the command line gives them.
const SPEC_PARTS: [&str; 4] = ["title", "work", "memo", "criterion"];

/// The parts in which the spec `now` is not the one that was `read`.
pub fn changed_parts(read: &str, now: &str) -> Vec<&'static str> {
    let mut read = read.split('-');
    SPEC_PARTS
        .into_iter()
        .zip(now.split('-'))
        .filter(|(_, part)| read.next() != Some(part))
        .map(|(name, _)| name)
        .collect()
}

impl LocalIssue {
    /// The spec as an agent read it, as a digest of each part's words in the
    /// order of [`SPEC_PARTS`]: an edit that puts back what the agent read is
    /// no change, and nothing keeps count.
    pub fn spec(&self) -> String {
        use sha2::Digest;
        let criterion = match &self.criterion {
            None => String::new(),
            Some(Criterion::Confirm) => "confirm".into(),
            Some(Criterion::Merge) => "merge".into(),
            Some(Criterion::Said { text }) => format!("said {text}"),
        };
        [&self.title, &self.work, &self.body, &criterion]
            .map(|part| {
                let digest = sha2::Sha256::digest(part.as_bytes());
                digest[..8]
                    .iter()
                    .map(|byte| format!("{byte:02x}"))
                    .collect::<String>()
            })
            .join("-")
    }

    /// The run its agent is followed by: the newest, unless the operator took
    /// the to-do back from it.
    pub fn run(&self) -> Option<&Run> {
        self.runs.last().filter(|run| !run.off)
    }

    pub fn run_mut(&mut self) -> Option<&mut Run> {
        self.runs.last_mut().filter(|run| !run.off)
    }
}

/// An issue as the file holds it. A Hide from before to-dos reads the fields
/// it knows and writes only those back, so `body` carries every word the
/// operator wrote, and `memo` says which of them are the memo: after such a
/// write the parts are one memo, and no word is gone.
#[derive(Clone, Debug, Deserialize, Serialize)]
struct StoredIssue {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    intent: Option<String>,
    number: u32,
    title: String,
    #[serde(default)]
    body: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    memo: Option<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    work: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    criterion: Option<Criterion>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    criterion_by_agent: bool,
    open: bool,
    created_at_unix_ms: u64,
    updated_at_unix_ms: u64,
    #[serde(default)]
    closed_at_unix_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    ended: Option<Ending>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    runs: Vec<Run>,
}

impl From<StoredIssue> for LocalIssue {
    fn from(stored: StoredIssue) -> Self {
        Self {
            intent: stored.intent,
            number: stored.number,
            title: stored.title,
            work: stored.work,
            body: stored.memo.unwrap_or(stored.body),
            criterion: stored.criterion,
            criterion_by_agent: stored.criterion_by_agent,
            open: stored.open,
            created_at_unix_ms: stored.created_at_unix_ms,
            updated_at_unix_ms: stored.updated_at_unix_ms,
            closed_at_unix_ms: stored.closed_at_unix_ms,
            ended: stored.ended,
            runs: stored.runs,
        }
    }
}

impl From<LocalIssue> for StoredIssue {
    fn from(issue: LocalIssue) -> Self {
        let said = match &issue.criterion {
            Some(Criterion::Said { text }) => text.as_str(),
            _ => "",
        };
        let whole = [issue.work.as_str(), issue.body.as_str(), said]
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join("\n\n");
        Self {
            intent: issue.intent,
            number: issue.number,
            title: issue.title,
            memo: (whole != issue.body).then_some(issue.body),
            body: whole,
            work: issue.work,
            criterion: issue.criterion,
            criterion_by_agent: issue.criterion_by_agent,
            open: issue.open,
            created_at_unix_ms: issue.created_at_unix_ms,
            updated_at_unix_ms: issue.updated_at_unix_ms,
            closed_at_unix_ms: issue.closed_at_unix_ms,
            ended: issue.ended,
            runs: issue.runs,
        }
    }
}

/// One edit of an issue: the parts it names; a part left out stays as it is,
/// and a blank sentence takes the criterion away.
#[derive(Clone, Debug, Default)]
pub struct IssueEdit {
    pub title: Option<String>,
    pub work: Option<String>,
    pub body: Option<String>,
    pub criterion: Option<Criterion>,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub struct LocalIssueProject {
    /// The number the next issue takes; never lowered, so no number repeats.
    pub next_number: u32,
    pub issues: Vec<LocalIssue>,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub struct LocalIssueStore {
    #[serde(default)]
    pub version: u32,
    /// By project path.
    #[serde(default)]
    pub projects: BTreeMap<String, LocalIssueProject>,
    /// Another machine's projects, by the id this folder names that machine
    /// by and then by project path: a core move before 1.2.0 kept the
    /// machine giving up the core here. A node that dials the core reads
    /// and changes its own entry through it; every save keeps every entry.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub devices: BTreeMap<String, BTreeMap<String, LocalIssueProject>>,
}

/// `L-3`, the id a local issue shows.
pub fn display_id(number: u32) -> String {
    format!("L-{number}")
}

/// The number in an id an operator or a branch wrote for a local issue:
/// `L-3`, `l-3`, `#3` or `3`.
pub fn parse_id(value: &str) -> Option<u32> {
    let value = value.trim();
    let digits = value
        .strip_prefix("L-")
        .or_else(|| value.strip_prefix("l-"))
        .or_else(|| value.strip_prefix('#'))
        .unwrap_or(value);
    digits.parse::<u32>().ok().filter(|number| *number > 0)
}

/// Why the store refused a local issue, as the code the screen words
/// (`localIssue.<code>`) with the one limit its sentence names; `Display` is
/// the log's English.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LocalIssueError {
    TitleEmpty,
    TitleMultiline,
    /// The most characters a title holds.
    TitleTooLong(usize),
    /// The most KiB a body holds.
    BodyTooLong(usize),
    /// A criterion is one line of at most this many characters.
    CriterionInvalid(usize),
    /// The most KiB the words of a run or of an end hold.
    WordsTooLong(usize),
    /// The most projects the store keeps issues for.
    ProjectsFull(usize),
    /// The most issues one project keeps.
    IssuesFull(usize),
    /// No issue of that number in the project.
    Missing,
}

impl LocalIssueError {
    pub fn code(self) -> &'static str {
        match self {
            Self::TitleEmpty => "title_empty",
            Self::TitleMultiline => "title_multiline",
            Self::TitleTooLong(_) => "title_too_long",
            Self::BodyTooLong(_) => "body_too_long",
            Self::CriterionInvalid(_) => "criterion_invalid",
            Self::WordsTooLong(_) => "words_too_long",
            Self::ProjectsFull(_) => "projects_full",
            Self::IssuesFull(_) => "issues_full",
            Self::Missing => "missing",
        }
    }

    pub fn limit(self) -> Option<u64> {
        match self {
            Self::TitleTooLong(limit)
            | Self::BodyTooLong(limit)
            | Self::CriterionInvalid(limit)
            | Self::WordsTooLong(limit)
            | Self::ProjectsFull(limit)
            | Self::IssuesFull(limit) => Some(limit as u64),
            Self::TitleEmpty | Self::TitleMultiline | Self::Missing => None,
        }
    }
}

impl std::fmt::Display for LocalIssueError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::TitleEmpty => write!(formatter, "the issue title is empty"),
            Self::TitleMultiline => write!(formatter, "the issue title is more than one line"),
            Self::TitleTooLong(limit) => {
                write!(formatter, "the issue title is over {limit} characters")
            }
            Self::BodyTooLong(limit) => write!(formatter, "the issue body is over {limit} KiB"),
            Self::CriterionInvalid(limit) => {
                write!(
                    formatter,
                    "the criterion is not one line of at most {limit} characters"
                )
            }
            Self::WordsTooLong(limit) => write!(formatter, "the words are over {limit} KiB"),
            Self::ProjectsFull(limit) => {
                write!(
                    formatter,
                    "local issues are kept for at most {limit} projects"
                )
            }
            Self::IssuesFull(limit) => {
                write!(formatter, "a project holds at most {limit} local issues")
            }
            Self::Missing => write!(formatter, "the local issue does not exist"),
        }
    }
}

/// A title as the store keeps it: one line, trimmed, within the limit.
pub fn validated_title(title: &str) -> Result<String, LocalIssueError> {
    let title = title.trim();
    if title.is_empty() {
        return Err(LocalIssueError::TitleEmpty);
    }
    if title.contains(['\n', '\r']) {
        return Err(LocalIssueError::TitleMultiline);
    }
    if title.chars().count() > TITLE_LIMIT {
        return Err(LocalIssueError::TitleTooLong(TITLE_LIMIT));
    }
    Ok(title.to_owned())
}

pub fn validated_body(body: &str) -> Result<String, LocalIssueError> {
    if body.len() > BODY_LIMIT {
        return Err(LocalIssueError::BodyTooLong(BODY_LIMIT / 1024));
    }
    Ok(body.trim_end().to_owned())
}

/// The words of a run or of an end as the store keeps them.
pub fn validated_words(words: &str) -> Result<String, LocalIssueError> {
    if words.len() > WORDS_LIMIT {
        return Err(LocalIssueError::WordsTooLong(WORDS_LIMIT / 1024));
    }
    Ok(words.trim().to_owned())
}

/// A criterion as the store keeps it; a blank sentence is none.
fn validated_criterion(criterion: &Criterion) -> Result<Option<Criterion>, LocalIssueError> {
    let Criterion::Said { text } = criterion else {
        return Ok(Some(criterion.clone()));
    };
    match validated_title(text) {
        Ok(text) => Ok(Some(Criterion::Said { text })),
        Err(LocalIssueError::TitleEmpty) => Ok(None),
        Err(_) => Err(LocalIssueError::CriterionInvalid(TITLE_LIMIT)),
    }
}

impl LocalIssueStore {
    /// One machine's projects: the core's own for `None`, a node's by its id.
    fn machine(&self, machine: Option<&str>) -> Option<&BTreeMap<String, LocalIssueProject>> {
        match machine {
            None => Some(&self.projects),
            Some(device) => self.devices.get(device),
        }
    }

    fn project_mut(&mut self, machine: Option<&str>, path: &str) -> Option<&mut LocalIssueProject> {
        match machine {
            None => self.projects.get_mut(path),
            Some(device) => self.devices.get_mut(device)?.get_mut(path),
        }
    }

    pub fn issue_mut(
        &mut self,
        machine: Option<&str>,
        path: &str,
        number: u32,
    ) -> Option<&mut LocalIssue> {
        self.project_mut(machine, path)?
            .issues
            .iter_mut()
            .find(|issue| issue.number == number)
    }

    /// A project on `machine`: the core's own for `None`, a node's by its id.
    pub fn project(&self, machine: Option<&str>, path: &str) -> Option<&LocalIssueProject> {
        self.machine(machine)?.get(path)
    }

    pub fn issue(&self, machine: Option<&str>, path: &str, number: u32) -> Option<&LocalIssue> {
        self.project(machine, path)?
            .issues
            .iter()
            .find(|issue| issue.number == number)
    }

    /// Adds an open issue to a project and returns its number.
    pub fn create(
        &mut self,
        machine: Option<&str>,
        path: &str,
        title: &str,
        body: &str,
        now_unix_ms: u64,
    ) -> Result<u32, LocalIssueError> {
        let title = validated_title(title)?;
        let body = validated_body(body)?;
        let held = self.projects.len() + self.devices.values().map(BTreeMap::len).sum::<usize>();
        if self.project(machine, path).is_none() && held >= PROJECTS {
            return Err(LocalIssueError::ProjectsFull(PROJECTS));
        }
        let projects = match machine {
            None => &mut self.projects,
            Some(device) => self.devices.entry(device.to_owned()).or_default(),
        };
        let project = projects.entry(path.to_owned()).or_default();
        if project.issues.len() >= ISSUES_PER_PROJECT {
            return Err(LocalIssueError::IssuesFull(ISSUES_PER_PROJECT));
        }
        let number = project.next_number.max(1);
        project.next_number = number + 1;
        project.issues.push(LocalIssue {
            number,
            title,
            body,
            open: true,
            created_at_unix_ms: now_unix_ms,
            updated_at_unix_ms: now_unix_ms,
            ..LocalIssue::default()
        });
        self.version = VERSION;
        Ok(number)
    }

    /// A repeated add resolves to the memo the first add made.
    pub fn create_once(
        &mut self,
        machine: Option<&str>,
        path: &str,
        intent: &str,
        title: &str,
        now: u64,
    ) -> Result<u32, LocalIssueError> {
        if let Some(issue) = self.project(machine, path).and_then(|project| {
            project
                .issues
                .iter()
                .find(|issue| issue.intent.as_deref() == Some(intent))
        }) {
            return Ok(issue.number);
        }
        let number = self.create(machine, path, title, "", now)?;
        self.issue_mut(machine, path, number)
            .expect("new memo")
            .intent = Some(intent.to_owned());
        Ok(number)
    }

    /// Whether a to-do of `title` with the parts `edit` names would be taken,
    /// with nothing made.
    pub fn judge(title: &str, edit: &IssueEdit) -> Result<(), LocalIssueError> {
        validated_title(title)?;
        for part in [&edit.work, &edit.body].into_iter().flatten() {
            validated_body(part)?;
        }
        edit.criterion
            .as_ref()
            .map(validated_criterion)
            .transpose()?;
        Ok(())
    }

    /// Rewrites the parts of an issue `edit` names, all of them or, when one
    /// is refused, none; `Ok(false)` when they are already these.
    pub fn update(
        &mut self,
        machine: Option<&str>,
        path: &str,
        number: u32,
        edit: &IssueEdit,
        now_unix_ms: u64,
    ) -> Result<bool, LocalIssueError> {
        let issue = self
            .issue_mut(machine, path, number)
            .ok_or(LocalIssueError::Missing)?;
        let mut next = issue.clone();
        if let Some(title) = &edit.title {
            next.title = validated_title(title)?;
        }
        if let Some(work) = &edit.work {
            next.work = validated_body(work)?;
        }
        if let Some(body) = &edit.body {
            next.body = validated_body(body)?;
        }
        if let Some(criterion) = &edit.criterion {
            next.criterion = validated_criterion(criterion)?;
            next.criterion_by_agent = false;
        }
        if next == *issue {
            return Ok(false);
        }
        next.updated_at_unix_ms = now_unix_ms;
        *issue = next;
        Ok(true)
    }

    /// Moves a to-do to another project of `to`'s machine, which numbers it
    /// anew, its runs with it; refused as an add there is.
    pub fn relocate(
        &mut self,
        machine: Option<&str>,
        path: &str,
        number: u32,
        to: (Option<&str>, &str),
        now_unix_ms: u64,
    ) -> Result<u32, LocalIssueError> {
        let mut moved = self
            .issue(machine, path, number)
            .ok_or(LocalIssueError::Missing)?
            .clone();
        let next = self.create(to.0, to.1, &moved.title, "", now_unix_ms)?;
        moved.number = next;
        moved.updated_at_unix_ms = now_unix_ms;
        *self.issue_mut(to.0, to.1, next).expect("just made there") = moved;
        self.delete(machine, path, number)?;
        Ok(next)
    }

    /// Ends an open to-do by `ending`, its run with it.
    pub fn end(
        &mut self,
        machine: Option<&str>,
        path: &str,
        number: u32,
        ending: Ending,
        now_unix_ms: u64,
    ) -> bool {
        if !self.set_open(machine, path, number, false, now_unix_ms) {
            return false;
        }
        let issue = self
            .issue_mut(machine, path, number)
            .expect("just closed here");
        if let Some(run) = issue.run_mut() {
            run.ended = Some(ending.clone());
        }
        issue.ended = Some(ending);
        true
    }

    /// Hands a to-do over: its newest run, the oldest past [`RUNS_KEPT`]
    /// going.
    pub fn begin_run(&mut self, machine: Option<&str>, path: &str, number: u32, run: Run) -> bool {
        let Some(issue) = self.issue_mut(machine, path, number) else {
            return false;
        };
        issue.runs.push(run);
        let over = issue.runs.len().saturating_sub(RUNS_KEPT);
        if over > 0 {
            crate::diagnostic!(serde_json::json!({
                "component": "todos", "kind": "todo.run_dropped",
                "todo": display_id(number), "dropped": over, "kept": RUNS_KEPT,
            }));
        }
        issue.runs.drain(..over);
        true
    }

    /// Removes a memo the backlog just made (`되돌리기`, PRD
    /// overview-device-tasks D-21). Its number is not given out again.
    pub fn delete(
        &mut self,
        machine: Option<&str>,
        path: &str,
        number: u32,
    ) -> Result<(), LocalIssueError> {
        let project = self
            .project_mut(machine, path)
            .ok_or(LocalIssueError::Missing)?;
        let before = project.issues.len();
        project.issues.retain(|issue| issue.number != number);
        if project.issues.len() == before {
            return Err(LocalIssueError::Missing);
        }
        Ok(())
    }

    /// Opens or closes an issue; `false` when there is no such issue or it
    /// already is in that state.
    pub fn set_open(
        &mut self,
        machine: Option<&str>,
        path: &str,
        number: u32,
        open: bool,
        now_unix_ms: u64,
    ) -> bool {
        let Some(issue) = self.issue_mut(machine, path, number) else {
            return false;
        };
        if issue.open == open {
            return false;
        }
        issue.open = open;
        issue.updated_at_unix_ms = now_unix_ms;
        issue.closed_at_unix_ms = (!open).then_some(now_unix_ms);
        issue.ended = None;
        true
    }
}

/// Reads the store. A file that is not there is an empty store; one that
/// cannot be read or parsed is an error, so a damaged file is never
/// overwritten by an empty one.
pub fn load(path: &Path) -> Result<LocalIssueStore, String> {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(LocalIssueStore {
                version: VERSION,
                ..LocalIssueStore::default()
            });
        }
        Err(error) => return Err(format!("{}: {error}", path.display())),
    };
    let store: LocalIssueStore =
        serde_json::from_slice(&bytes).map_err(|error| format!("{}: {error}", path.display()))?;
    if store.version > VERSION {
        return Err(format!(
            "{} was written by a newer Hide (version {})",
            path.display(),
            store.version
        ));
    }
    Ok(store)
}

/// Writes the whole store through a temporary file and a rename, so a crash
/// mid-write leaves the previous file intact.
pub fn save(path: &Path, store: &LocalIssueStore) -> Result<(), String> {
    let directory = path
        .parent()
        .ok_or_else(|| format!("{} has no parent directory", path.display()))?;
    hide_platform::fs::private::create_dir_all(directory)
        .map_err(|error| format!("{}: {error}", directory.display()))?;
    let bytes = serde_json::to_vec_pretty(store).map_err(|error| error.to_string())?;
    let temporary = path.with_extension(format!("json.{}.tmp", std::process::id()));
    std::fs::write(&temporary, bytes)
        .map_err(|error| format!("{}: {error}", temporary.display()))?;
    std::fs::rename(&temporary, path).map_err(|error| {
        let _ = std::fs::remove_file(&temporary);
        format!("{}: {error}", path.display())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rewritten(title: &str, body: &str) -> IssueEdit {
        IssueEdit {
            title: Some(title.into()),
            body: Some(body.into()),
            ..IssueEdit::default()
        }
    }

    /// A to-do handed over again and again keeps its newest runs alone.
    #[test]
    fn the_runs_past_ten_go_oldest_first() {
        let mut store = LocalIssueStore::default();
        store.create(None, "/shop", "Change it", "", 1).unwrap();
        for at in 1..=12 {
            let run = Run {
                started_at_unix_ms: at,
                ..Run::default()
            };
            assert!(store.begin_run(None, "/shop", 1, run));
        }
        let kept = &store.issue(None, "/shop", 1).unwrap().runs;
        let kept: Vec<u64> = kept.iter().map(|run| run.started_at_unix_ms).collect();
        assert_eq!(kept, (3..=12).collect::<Vec<u64>>());
    }

    /// D14: retrying an add after a restart returns its first memo even
    /// when the operator has since edited or closed that memo.
    #[test]
    fn an_add_intent_survives_reload_and_later_edits() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("local-issues.json");
        let mut store = LocalIssueStore::default();
        assert_eq!(
            store
                .create_once(None, "/p", "add-1", "First title", 1)
                .unwrap(),
            1
        );
        store
            .update(None, "/p", 1, &rewritten("Edited title", "Private body"), 2)
            .unwrap();
        store.set_open(None, "/p", 1, false, 3);
        save(&path, &store).unwrap();
        let mut loaded = load(&path).unwrap();
        assert_eq!(
            loaded
                .create_once(None, "/p", "add-1", "First title", 4)
                .unwrap(),
            1
        );
        assert_eq!(loaded.project(None, "/p").unwrap().issues.len(), 1);
        let memo = loaded.issue(None, "/p", 1).unwrap();
        assert_eq!(
            (memo.title.as_str(), memo.body.as_str(), memo.open),
            ("Edited title", "Private body", false)
        );
        assert_eq!(
            loaded
                .create_once(None, "/p", "add-2", "First title", 5)
                .unwrap(),
            2
        );
        assert_eq!(
            loaded
                .create_once(Some("node"), "/p", "add-1", "Node memo", 6)
                .unwrap(),
            1
        );
    }

    /// The record a shipped Hide from before to-dos reads and writes: it knows
    /// these fields alone and drops every other.
    #[derive(Deserialize, Serialize)]
    struct OlderIssue {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        intent: Option<String>,
        number: u32,
        title: String,
        #[serde(default)]
        body: String,
        open: bool,
        created_at_unix_ms: u64,
        updated_at_unix_ms: u64,
        #[serde(default)]
        closed_at_unix_ms: Option<u64>,
    }

    #[derive(Deserialize, Serialize)]
    struct OlderProject {
        next_number: u32,
        issues: Vec<OlderIssue>,
    }

    #[derive(Deserialize, Serialize)]
    struct OlderStore {
        version: u32,
        projects: BTreeMap<String, OlderProject>,
    }

    /// T1: a file with to-dos opens in an older Hide, and one it saved comes
    /// back with every word the operator wrote, a to-do of no project too.
    #[test]
    fn an_older_hide_reads_and_saves_the_file_and_no_word_is_lost() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("local-issues.json");
        let mut store = LocalIssueStore::default();
        store
            .create(None, "/p", "Change the photo", "Not the dark one", 1)
            .unwrap();
        store
            .create(None, NO_PROJECT, "Book the dentist", "", 1)
            .unwrap();
        let edit = IssueEdit {
            work: Some("Pick three".into()),
            criterion: Some(Criterion::Said {
                text: "All three fit".into(),
            }),
            ..IssueEdit::default()
        };
        assert!(store.update(None, "/p", 1, &edit, 2).unwrap());
        assert!(!store.update(None, "/p", 1, &edit, 3).unwrap());
        save(&path, &store).unwrap();
        assert_eq!(load(&path).unwrap(), store);

        let older: OlderStore = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(older.version, 1);
        assert_eq!(
            older.projects["/p"].issues[0].body,
            "Pick three\n\nNot the dark one\n\nAll three fit"
        );
        std::fs::write(&path, serde_json::to_vec(&older).unwrap()).unwrap();
        let back = load(&path).unwrap();
        let todo = back.issue(None, "/p", 1).unwrap();
        assert_eq!(todo.title, "Change the photo");
        assert_eq!(todo.body, "Pick three\n\nNot the dark one\n\nAll three fit");
        assert_eq!((todo.work.as_str(), &todo.criterion), ("", &None));
        assert_eq!(
            back.issue(None, NO_PROJECT, 1).unwrap().title,
            "Book the dentist"
        );
    }

    #[test]
    fn a_criterion_is_one_line_and_a_blank_one_takes_it_away() {
        let mut store = LocalIssueStore::default();
        store.create(None, "/p", "t", "", 1).unwrap();
        let mut set = |criterion: Criterion| {
            let edit = IssueEdit {
                criterion: Some(criterion),
                ..IssueEdit::default()
            };
            store
                .update(None, "/p", 1, &edit, 2)
                .map(|_| store.issue(None, "/p", 1).unwrap().criterion.clone())
        };
        let said = |text: &str| Criterion::Said { text: text.into() };
        assert_eq!(set(Criterion::Merge), Ok(Some(Criterion::Merge)));
        assert_eq!(
            set(said("two\nlines")),
            Err(LocalIssueError::CriterionInvalid(TITLE_LIMIT))
        );
        assert_eq!(set(said(" it fits ")), Ok(Some(said("it fits"))));
        assert_eq!(set(said("  ")), Ok(None));
    }

    #[test]
    fn numbers_never_repeat_and_ids_read_back() {
        let mut store = LocalIssueStore::default();
        assert_eq!(store.create(None, "/p", "첫 이슈", "", 1).unwrap(), 1);
        assert_eq!(store.create(None, "/p", "둘째", "본문", 2).unwrap(), 2);
        assert_eq!(store.create(None, "/q", "다른 프로젝트", "", 3).unwrap(), 1);
        store.projects.get_mut("/p").unwrap().issues.remove(1);
        assert_eq!(store.create(None, "/p", "셋째", "", 4).unwrap(), 3);
        assert_eq!(display_id(3), "L-3");
        for written in ["L-3", "l-3", "#3", "3", " L-3 "] {
            assert_eq!(parse_id(written), Some(3), "{written}");
        }
        for invalid in ["L-0", "L-", "x", "L-3a", ""] {
            assert_eq!(parse_id(invalid), None, "{invalid}");
        }
    }

    #[test]
    fn titles_and_bodies_are_bounded() {
        let mut store = LocalIssueStore::default();
        assert!(store.create(None, "/p", "  ", "", 1).is_err());
        assert!(store.create(None, "/p", "두\n줄", "", 1).is_err());
        assert!(
            store
                .create(None, "/p", &"가".repeat(TITLE_LIMIT + 1), "", 1)
                .is_err()
        );
        assert!(
            store
                .create(None, "/p", "ok", &"a".repeat(BODY_LIMIT + 1), 1)
                .is_err()
        );
        assert!(store.projects.is_empty());
    }

    #[test]
    fn a_project_past_its_cap_is_refused() {
        let mut store = LocalIssueStore::default();
        store.projects.insert(
            "/p".into(),
            LocalIssueProject {
                next_number: ISSUES_PER_PROJECT as u32 + 1,
                issues: (1..=ISSUES_PER_PROJECT as u32)
                    .map(|number| LocalIssue {
                        number,
                        title: "t".into(),
                        open: true,
                        ..LocalIssue::default()
                    })
                    .collect(),
            },
        );
        assert!(store.create(None, "/p", "one more", "", 1).is_err());
    }

    #[test]
    fn closure_time_survives_edits_and_tracks_reopen_and_close() {
        let mut store = LocalIssueStore::default();
        store.create(None, "/p", "First work", "", 1).unwrap();
        assert!(store.set_open(None, "/p", 1, false, 2));
        assert!(
            store
                .update(None, "/p", 1, &rewritten("Edited after closure", ""), 3)
                .unwrap()
        );
        let issue = &store.projects["/p"].issues[0];
        assert_eq!(issue.updated_at_unix_ms, 3);
        assert_eq!(issue.closed_at_unix_ms, Some(2));
        assert!(store.set_open(None, "/p", 1, true, 4));
        assert_eq!(store.projects["/p"].issues[0].closed_at_unix_ms, None);
        assert!(store.set_open(None, "/p", 1, false, 5));
        assert_eq!(store.projects["/p"].issues[0].closed_at_unix_ms, Some(5));
        let old: LocalIssue = serde_json::from_str(
            r#"{"number":1,"title":"Older closed work","open":false,"created_at_unix_ms":1,"updated_at_unix_ms":3}"#,
        ).unwrap();
        assert_eq!(old.closed_at_unix_ms, None);
    }

    #[test]
    fn the_store_survives_a_round_trip_and_a_missing_file_is_empty() {
        let folder = tempfile::tempdir().unwrap();
        let directory = folder.path().to_path_buf();
        let path = directory.join("local-issues.json");
        assert!(load(&path).unwrap().projects.is_empty());
        let mut store = LocalIssueStore::default();
        store.create(None, "/p", "한국어 제목", "본문", 7).unwrap();
        assert!(store.set_open(None, "/p", 1, false, 8));
        assert!(!store.set_open(None, "/p", 1, false, 9));
        save(&path, &store).unwrap();
        assert_eq!(load(&path).unwrap(), store);
        std::fs::write(&path, b"{not json").unwrap();
        assert!(load(&path).is_err());
    }

    /// A node's projects are its own: the same path on the core's machine
    /// and on a node are two projects, each numbering from its own last
    /// issue, and a project counts against the cap whichever machine holds it.
    #[test]
    fn a_node_s_projects_are_kept_apart_and_keep_their_numbers() {
        let mut store = LocalIssueStore::default();
        assert_eq!(store.create(None, "/p", "core", "", 1).unwrap(), 1);
        assert_eq!(
            store.create(Some("macbook"), "/p", "node", "", 2).unwrap(),
            1
        );
        assert_eq!(
            store
                .create(Some("macbook"), "/p", "node 2", "", 3)
                .unwrap(),
            2
        );
        assert_eq!(store.issue(None, "/p", 2), None);
        assert_eq!(
            store.issue(Some("macbook"), "/p", 2).unwrap().title,
            "node 2"
        );
        assert_eq!(store.project(Some("mini"), "/p"), None);
        assert!(store.set_open(Some("macbook"), "/p", 1, false, 4));
        assert!(store.issue(None, "/p", 1).unwrap().open);
        assert!(
            store
                .update(Some("macbook"), "/p", 2, &rewritten("renamed", ""), 5)
                .unwrap()
        );
        assert!(
            store
                .update(None, "/p", 2, &rewritten("renamed", ""), 5)
                .is_err()
        );
        assert_eq!(store.projects.len(), 1);
        assert_eq!(store.devices["macbook"].len(), 1);

        let mut full = LocalIssueStore::default();
        for index in 0..PROJECTS - 1 {
            full.create(None, &format!("/own/{index}"), "t", "", 1)
                .unwrap();
        }
        full.create(Some("macbook"), "/node", "t", "", 1).unwrap();
        assert!(full.create(Some("macbook"), "/node/2", "t", "", 1).is_err());
        assert!(full.create(None, "/own/x", "t", "", 1).is_err());
        assert_eq!(full.create(Some("macbook"), "/node", "t", "", 1), Ok(2));
    }

    /// A store a move left over the cap, the giving machine's projects added
    /// to the new core's, still loads and reads, and its projects keep taking
    /// issues; only a project new to it is refused.
    #[test]
    fn a_store_over_the_cap_loads_and_refuses_only_new_projects() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("local-issues.json");
        let mut store = LocalIssueStore::default();
        for index in 0..PROJECTS {
            store
                .create(None, &format!("/own/{index}"), "t", "", 1)
                .unwrap();
        }
        store.devices.entry("macbook".into()).or_default().insert(
            "/node".into(),
            LocalIssueProject {
                next_number: 8,
                issues: vec![LocalIssue {
                    number: 7,
                    title: "moved".into(),
                    open: true,
                    ..LocalIssue::default()
                }],
            },
        );
        save(&path, &store).unwrap();
        let mut loaded = load(&path).unwrap();
        assert_eq!(
            loaded.issue(Some("macbook"), "/node", 7).unwrap().title,
            "moved"
        );
        assert_eq!(
            loaded.create(Some("macbook"), "/node", "next", "", 2),
            Ok(8)
        );
        assert_eq!(loaded.create(None, "/own/0", "next", "", 2), Ok(2));
        assert!(loaded.create(None, "/own/new", "t", "", 2).is_err());
        assert!(
            loaded
                .create(Some("macbook"), "/node/new", "t", "", 2)
                .is_err()
        );
    }
}
