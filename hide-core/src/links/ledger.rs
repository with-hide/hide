//! Session work records. Values cross worker boundaries; SQLite remains
//! exclusively owned by `hide-links`.

use crate::labels::analysis::LabelEnd;
#[cfg(test)]
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

pub const REQUEST_LIMIT: usize = 2_000;
/// Goal flows one session keeps; the oldest goes first past it (PRD
/// session-record-goal-flow B30).
pub const FLOW_LIMIT: usize = 200;
/// Pull request sightings one session keeps.
pub const SIGHTING_LIMIT: usize = 200;
pub const MISSED_LIMIT: usize = 200;
pub const NEW_MISSED_LIMIT: usize = 3;
/// The lines one turn may list in all: its new ones and the open questions
/// it repeats by id (`NewMissedWork::same_as`), which add no line.
pub const TURN_MISSED_LIMIT: usize = 12;
pub const MISSED_CHARS: usize = 80;
/// The longest sentence a question keeps as the agent asked it (`quote`):
/// the judgment's schema caps it, the prompt asks for it, and a longer one
/// is not kept, so the line shows Hide AI's summary instead.
pub const QUOTE_CHARS: usize = 200;
/// The longest request summary kept: two lines of the widest language's
/// line (B8), the one cap the label's schema, its parser and the ledger share.
pub const SUMMARY_CHARS: usize = 160;
/// Requests one analysis summarizes, oldest first; the rest wait for the
/// next one (B34).
pub const SUMMARY_BATCH: usize = 8;
/// Requests owed a summary that a context carries, oldest first.
pub const OWED_IN_CONTEXT: usize = 16;
/// Two identical messages from one sender this close together read as one
/// line with a count (D-18).
pub const REPEAT_WINDOW_MS: u64 = 60_000;
pub const LEDGER_QUEUE_LIMIT: usize = 512;
pub const SEARCH_LIMIT: usize = 50;
pub const LEDGER_RPC_LIMIT: usize = 16;
/// Typed backlog attempts kept: the newest complete ones are dropped past it.
pub const BACKLOG_INTENT_LIMIT: usize = 512;
/// Unconfirmed typed items the ledger holds at once, all of which a restart
/// offers back; a new create past them is refused rather than one evicted,
/// since its row may still retry it.
pub const PENDING_BACKLOG_LIMIT: usize = 32;
/// Descendant edges below a root; traversal also includes the root itself.
pub const LEDGER_DEPTH_LIMIT: usize = 32;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct MissedSource {
    pub session: SessionIdentity,
    pub id: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IssueAttempt {
    pub repository: String,
    pub title: String,
    pub body: String,
    pub started_at_unix_ms: u64,
    pub reconcile: bool,
    pub number: Option<u64>,
    pub url: Option<String>,
    /// Issue numbers other attempts in the same repository already name, so
    /// a reconcile by title never takes one of them for this attempt's.
    pub claimed: Vec<u64>,
}

/// A backlog item typed into the backlog's input or the quick add (PRD
/// overview-device-tasks D-34): the shell's intent key names one item across
/// every retry and restart, so a retry never makes a second issue.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BacklogIntent {
    pub intent: String,
    pub device: String,
    pub project: String,
    pub workspace_id: String,
}

/// Whose GitHub create an attempt is: a missed-work line's, or a typed item's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AttemptKey {
    Missed(MissedSource),
    Intent(BacklogIntent),
}

/// A typed item whose create was not confirmed, kept across restarts so its
/// retry still converges on one issue.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingBacklog {
    pub intent: BacklogIntent,
    pub title: String,
    pub started_at_unix_ms: u64,
}

/// Where a backlog item came from, when a missed-work line made it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BacklogOrigin {
    pub session: SessionIdentity,
    pub missed: MissedWork,
    /// The Hide Bot thread the session is, with the line's item.
    pub thread: Option<ThreadSource>,
}

/// The selected item's owner on the wire, across window holds and worker reads.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BacklogOriginIdentity {
    pub workspace_id: String,
    pub device_id: String,
    pub task_key: String,
}

impl BacklogOriginIdentity {
    pub fn validate(&self) -> Result<(), String> {
        for (name, value, limit) in [
            ("workspace_id", self.workspace_id.as_str(), 256),
            ("device_id", self.device_id.as_str(), 64),
            ("task_key", self.task_key.as_str(), 256),
        ] {
            if value.is_empty() || value.len() > limit {
                return Err(format!(
                    "backlog_origin.{name} must have 1 to {limit} bytes"
                ));
            }
        }
        Ok(())
    }
}

/// Local memo numbers belong to one device and path; GitHub numbers to a repository.
#[derive(Clone, Debug)]
pub enum BacklogTarget {
    Local {
        device_id: String,
        path: String,
        number: u32,
    },
    Github(crate::issues::IssueReference),
}

impl BacklogTarget {
    pub fn for_project(device: &str, path: &str, key: &str) -> Option<Self> {
        if let Some((root, number)) = crate::tasks::parse_local_key(key) {
            return (root == path && !device.is_empty()).then(|| Self::Local {
                device_id: device.to_owned(),
                path: root.to_owned(),
                number,
            });
        }
        crate::tasks::parse_github_key(key).map(Self::Github)
    }

    pub fn key(&self) -> String {
        match self {
            Self::Local { path, number, .. } => crate::tasks::local_key(path, *number),
            Self::Github(reference) => crate::tasks::github_key(reference),
        }
    }

    pub fn local_device(&self) -> Option<&str> {
        match self {
            Self::Local { device_id, .. } => Some(device_id),
            Self::Github(_) => None,
        }
    }
}

/// Short store operations asked by a worker, never waited on by Runtime.
#[derive(Clone, Debug)]
pub enum LedgerCall {
    Record(SessionIdentity),
    /// Every saved plan, read once when the worker starts (PRD hide-plan).
    Plans,
    /// Every name a person gave a session in Hide, read once when the worker
    /// starts.
    SessionNames,
    /// Display-only history. Never contains a turn, wait or control proof.
    Metadata(SessionIdentity),
    /// Returns only after the existing writer commits the display update.
    SaveMetadata {
        session: SessionIdentity,
        metadata: Box<SessionMetadata>,
        at_unix_ms: u64,
    },
    ReserveIssue {
        key: AttemptKey,
        repository: String,
        title: String,
        body: String,
        at_unix_ms: u64,
    },
    StartIssue {
        key: AttemptKey,
        title: String,
        body: String,
        at_unix_ms: u64,
    },
    /// The issue exists: a missed line turns `backlog` with the item's key,
    /// a typed item's attempt completes.
    FinishIssue {
        key: AttemptKey,
        number: u64,
        url: String,
    },
    UnknownIssue(AttemptKey),
    /// A missed line became a memo (`backlog_key` is the memo's task key).
    BacklogLocal {
        source: MissedSource,
        backlog_key: String,
    },
    /// The item was undone: the missed line it came from is open again and
    /// its attempt is forgotten, so the next `백로그로` makes a new item.
    ReleaseBacklog {
        target: BacklogTarget,
    },
    /// The operator cleared a typed item that failed.
    DismissBacklog {
        intent: String,
    },
    /// Typed items whose create is not confirmed.
    PendingBacklog,
    /// The missed line a backlog item came from, if one did.
    BacklogOrigin {
        target: BacklogTarget,
    },
    /// Every backlog item key a missed line made, and every GitHub issue
    /// Hide made for the backlog, each newest first and at most
    /// `BACKLOG_KEYS_LIMIT`.
    BacklogKeys,
    /// Whether Hide made this GitHub issue for the backlog: a typed item's
    /// or a missed line's completed create names it. Only such an issue is
    /// closed by `되돌리기` (D-21).
    MadeIssue {
        repository: String,
        number: u32,
    },
    /// An agent folds one of its own session's open questions with the
    /// line it gave (`hide session fold-ask`): the same fold Hide AI writes,
    /// answered only once committed (docs/status-model.md, A question still
    /// waiting).
    FoldAsk {
        session: SessionIdentity,
        id: String,
        reason: String,
    },
}

/// What an agent's fold of a question found.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FoldAsk {
    /// Folded with its reason, under `정리됨`.
    Folded,
    /// No longer open: answered, folded, put away, made a backlog item, or
    /// asked in a flow the session has moved past. Nothing changed.
    Closed,
    /// The operator opened it again: only their own answer closes it.
    Reopened,
    /// No question of this session has the id.
    Unknown,
}

/// The backlog item keys `BacklogKeys` answers per list; the backlog shows
/// far fewer.
pub const BACKLOG_KEYS_LIMIT: usize = 1024;

/// A Local backlog flag belongs to a device; a GitHub flag is shared by repository/number.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct BacklogMissedKey {
    pub task_key: String,
    pub device_id: Option<String>,
}

#[derive(Debug)]
pub enum LedgerAnswer {
    Record(Box<SessionRecord>),
    Metadata(Option<SessionMetadata>),
    Attempt(IssueAttempt),
    Saved,
    Pending(Vec<PendingBacklog>),
    Origin(Option<Box<BacklogOrigin>>),
    BacklogKeys {
        missed: Vec<BacklogMissedKey>,
        made: Vec<String>,
    },
    Made(bool),
    Plans(Vec<crate::plans::Plan>),
    FoldAsk(FoldAsk),
    SessionNames(Vec<(SessionIdentity, crate::session_names::HideName)>),
}

#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(deny_unknown_fields)]
#[cfg_attr(test, schemars(rename = "WorkSession"))]
pub struct SessionIdentity {
    pub device_id: String,
    pub agent: String,
    pub session_id: String,
}

/// The `agent` of a Hide Bot thread's conversation in the record (PRD
/// bot-thread-analysis D-02, D-03): the thread is one conversation, named by
/// its number on the core that keeps it, whichever agent session its bot
/// ran it in, so a profile switch keeps one record (B19). Only
/// [`Conversation::stored`] reads it, and the record's session search
/// leaves it out in its query.
pub const THREAD_AGENT: &str = "hide-bot";

/// What a conversation is (PRD bot-thread-analysis D-02): an agent's
/// session, named by `S`, or a Hide Bot thread, by its number on the core
/// that keeps it. The label worker judges both alike, and the record and the
/// suggestion records store a thread as the agent [`THREAD_AGENT`] with its
/// number for an id.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Conversation<S> {
    Session(S),
    Thread(u64),
}

impl<S> Conversation<S> {
    /// The conversation stored as `agent`'s `id`, `session` when it is an
    /// agent's: the one place a stored conversation is told a thread's.
    pub fn stored(agent: &str, id: &str, session: S) -> Self {
        match id.parse().ok().filter(|_| agent == THREAD_AGENT) {
            Some(number) => Self::Thread(number),
            None => Self::Session(session),
        }
    }

    /// The thread it is, when it is one.
    pub fn thread(&self) -> Option<u64> {
        match self {
            Self::Thread(number) => Some(*number),
            Self::Session(_) => None,
        }
    }
}

impl SessionIdentity {
    /// Thread `number`'s conversation on the core `device`.
    pub fn thread(device: &str, number: u64) -> Self {
        Self {
            device_id: device.to_owned(),
            agent: THREAD_AGENT.to_owned(),
            session_id: number.to_string(),
        }
    }

    /// What this conversation is.
    pub fn conversation(&self) -> Conversation<&Self> {
        Conversation::stored(&self.agent, &self.session_id, self)
    }
}

/// The Hide Bot thread a record line came from (PRD bot-thread-analysis
/// D-09, D-10, D-14): what its chip draws (the bot's face, `지킬 #75`) and
/// where a press goes. `contracts/hided-ws.schema.json`, `threadSource`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct ThreadSource {
    /// The bot's id, whose face the chip draws.
    pub bot: String,
    /// The bot's name as the thread's record last read it, so a bot renamed
    /// or deleted since still names its threads.
    pub bot_name: String,
    pub number: u64,
    /// The thread item the line names: the message the turn answered, whose
    /// reply follows it. Absent on a work summary, whose missed lines name
    /// theirs as `turn_offset`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item: Option<u64>,
    /// The thread was deleted or let go: the chip is dimmed and opens
    /// nothing (D-14, B17).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub gone: bool,
}

/// Conversation-owned words, separate from a pane's current execution.
/// Uses the link ledger's existing session retention and bounded PR list.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SessionMetadata {
    pub native_title: Option<String>,
    pub manual_title: Option<String>,
    pub goal: Option<String>,
    pub summary: String,
    pub created_prs: Vec<(String, u64, u64)>,
    pub analysed_start: Option<u64>,
    pub analysed_end: Option<u64>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum WorkAuthor {
    #[default]
    Operator,
    Parent,
}

/// One message a session was sent, as its record keeps it. A letter (a
/// Hide envelope, or the doorbell's `🦉` line) names its sender and is no
/// request of the operator's (D-18, D-19).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(deny_unknown_fields)]
#[cfg_attr(test, schemars(rename = "WorkRequest"))]
pub struct RecordedRequest {
    pub offset: u64,
    pub at_unix_ms: u64,
    /// The words as the record shows them: an attachment's path is counted
    /// in `images` instead, and a `/goal` command's name in `goal_command`.
    pub text: String,
    pub author: WorkAuthor,
    #[serde(default)]
    pub images: u32,
    /// The label's one-line summary; absent until an analysis gave one.
    #[serde(default)]
    pub summary: Option<String>,
    /// For a reply to the agent's question, which question it answers.
    #[serde(default)]
    pub answers: Option<String>,
    #[serde(default)]
    pub letter_from: Option<String>,
    /// The same words sent again within [`REPEAT_WINDOW_MS`], this one
    /// included; 1 for one message.
    #[serde(default = "one")]
    pub count: u32,
    /// The offsets of the later copies merged into this line, so a History
    /// hit or a missed line on one of them finds it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub repeats: Vec<u64>,
    #[serde(default)]
    pub goal_command: bool,
}

impl RecordedRequest {
    /// Whether this line is the message at `offset`, or one merged into it.
    pub fn holds(&self, offset: u64) -> bool {
        self.offset == offset || self.repeats.contains(&offset)
    }
}

fn one() -> u32 {
    1
}

/// A quoted or bare path to an image the operator attached, or Claude
/// Code's placeholder for a pasted one.
static ATTACHMENT: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
    regex::Regex::new(
        r#"(?i)"[^"\n]*\.(?:png|jpe?g|gif|webp|heic|bmp|tiff?)"|'[^'\n]*\.(?:png|jpe?g|gif|webp|heic|bmp|tiff?)'|(?:~|/)[^\s"']*\.(?:png|jpe?g|gif|webp|heic|bmp|tiff?)\b|\[Image #\d+\]"#,
    )
    .expect("valid attachment expression")
});

/// `text` without the attachments in it, and how many there were (D-18,
/// B25): the record and the label show a count, never a path.
pub fn without_attachments(text: &str) -> (String, u32) {
    let found = ATTACHMENT.find_iter(text).count() as u32;
    if found == 0 {
        return (text.to_owned(), 0);
    }
    let kept = ATTACHMENT
        .replace_all(text, " ")
        .split(' ')
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    (kept.trim().to_owned(), found)
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkChapter {
    pub id: String,
    pub goal: String,
    pub at_unix_ms: u64,
    /// How the flow ended, as the label that opened the next one said
    /// (PRD session-record-fact-status D-02).
    pub closed_result: Option<String>,
}

/// How a turn ended and its one line.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct TurnOutcome {
    pub end: LabelEnd,
    pub line: String,
    pub at_unix_ms: u64,
}

/// The record's top state (D-10): the last turn that was not stopped by a
/// usage limit, and the limit's line when the newest turn was.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct RecordStatus {
    pub end: LabelEnd,
    pub line: String,
    pub at_unix_ms: u64,
    pub limited: Option<String>,
    /// The current flow's pull requests, when all of them settled after
    /// that turn (PRD session-record-fact-status D-01, B2): shown in place
    /// of its line.
    pub settled: Option<PrSettlement>,
    /// When that turn began, which places it in its flow as the flow list
    /// does; the record reads it and the wire does not.
    #[serde(skip)]
    pub started_at_unix_ms: u64,
}

/// Every pull request a flow made, merged or closed, from the stored PR
/// facts and never from a label (PRD session-record-fact-status D-01).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct PrSettlement {
    pub state: SettledState,
    /// The merged ones when any merged, else the closed ones.
    pub numbers: Vec<u64>,
    /// When the last of them settled.
    pub at_unix_ms: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum SettledState {
    Merged,
    Closed,
}

/// What a flow's result line shows, newest knowledge first (PRD
/// session-record-fact-status D-01, D-02, D-04).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum FlowResult {
    /// Its last finished turn, else its last turn a limit did not stop,
    /// else its last turn.
    Turn(TurnOutcome),
    /// The line the label that opened the next flow gave this one.
    Closing { line: String, at_unix_ms: u64 },
    /// It stopped on a question or a wait and the operator went on to the
    /// next flow; the line is its last turn's.
    MovedOn { line: String, at_unix_ms: u64 },
    /// Its pull requests all settled after its line.
    Settled(PrSettlement),
}

/// One goal flow (D-03, D-05): the requests sent while it was open, placed
/// by time, and for a past flow the result of its turns (D-11).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct WorkFlow {
    pub id: String,
    pub name: String,
    pub at_unix_ms: u64,
    /// Oldest first, letters included.
    pub requests: Vec<RecordedRequest>,
    /// The lines that are requests: letters do not count.
    pub request_count: usize,
    pub result: Option<FlowResult>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum MissedKind {
    /// Read only from records `context_label.v9` wrote; v10 no longer asks
    /// for it, because the pull request and CI already carry an assigned
    /// task's own remainder.
    Leftover,
    Problem,
    FollowUp,
    /// A question or decision the agent put to the operator that waits for
    /// an answer (D-12): the record's `나를 기다리는 것`, never the backlog's.
    Ask,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum MissedStatus {
    Open,
    Resolved,
    /// A GitHub issue Hide made from it before the backlog existed, or one
    /// the session's own turn made and reported.
    Issue,
    Dismissed,
    /// `백로그로` made an item of it: `backlog_key` names the item.
    Backlog,
    /// A question Hide AI read as settled or moot in a turn no answer came
    /// in, or its agent folded (`hide session fold-ask`): folded under `정리됨`
    /// with its reason, never removed, and one press opens it again
    /// (docs/status-model.md, A question still waiting). Never one the
    /// operator opened again.
    Folded,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct MissedWork {
    pub id: String,
    pub kind: MissedKind,
    pub text: String,
    pub status: MissedStatus,
    pub at_unix_ms: u64,
    pub turn_offset: u64,
    #[serde(skip_serializing)]
    pub turn_witness: Option<String>,
    pub issue_repository: Option<String>,
    pub issue_number: Option<u64>,
    /// The backlog item `백로그로` made, as a task key
    /// (`github:owner/repo#7`, `local:/path#3`).
    pub backlog_key: Option<String>,
    pub creating: bool,
    /// Why Hide AI or the agent folded the question, one line; only on a
    /// folded one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// A question the operator opened again (`다시 열기`): only their own
    /// answer closes it, and neither Hide AI, the agent nor a parent's
    /// letter settles it. Core only.
    #[serde(skip)]
    pub reopened: bool,
    /// For a question: whether only the operator can take its step
    /// ([`NewMissedWork::operator_only`]); none on a line recorded before it
    /// was kept. Core only: the row carries it (`OpenAskSnapshot`).
    #[serde(skip)]
    pub operator_only: Option<bool>,
    /// Whether the session's agent was already given the question at a
    /// prompt, which gives each one once. Core only.
    #[serde(skip)]
    pub given: bool,
    /// For a question: the sentence of the agent's answer that asks it, as
    /// Hide AI quoted it and the core found it in that answer, refreshed when
    /// a later answer asks it again. The thread's question line shows it and
    /// lights it in the message. None on a line recorded before it was kept.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quote: Option<String>,
    /// When the later answer that asks it in `quote` was written; none while
    /// that is the answer of `at_unix_ms`. Core only: the row carries it
    /// (`OpenAskSnapshot`).
    #[serde(skip)]
    pub quoted_at_unix_ms: Option<u64>,
    /// For an open question a turn listed again as it closed the line before
    /// it: the line it was first asked in. A question answered and asked
    /// again in a later turn is a new one. Core only.
    #[serde(skip)]
    pub first: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewMissedWork {
    pub kind: MissedKind,
    pub text: String,
    /// For a question: whether only the operator can take its step
    /// themselves (a sign-in, an approval, a permission, information to
    /// type in), which a parent's letter cannot answer. Absent when the
    /// judgment did not say, which counts as not known to be anyone
    /// else's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub operator_only: Option<bool>,
    /// The id of the session's open question this line repeats, in the same
    /// or in other words: that question stays one line. Text alone cannot
    /// say it, since a turn a letter woke words the same question again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub same_as: Option<String>,
    /// A question the parent agent, the Conductor or a reviewer can answer,
    /// not the operator: it is kept folded, out of the operator's open
    /// questions, and one press opens it. Never one only the operator can
    /// take the step of.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub to_parent: bool,
    /// For a question: the sentence of the turn's answer that asks it, kept
    /// only once the core found it there ([`MissedWork::quote`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quote: Option<String>,
}

impl NewMissedWork {
    /// Whether the record keeps it as an open question of the operator's: a
    /// new one, not one the parent answers, which is kept folded.
    pub(crate) fn asks_operator(&self) -> bool {
        self.kind == MissedKind::Ask && self.same_as.is_none() && !self.is_the_parents()
    }

    /// Whether the parent answers it and not the operator.
    pub(crate) fn is_the_parents(&self) -> bool {
        self.kind == MissedKind::Ask && self.to_parent && self.operator_only != Some(true)
    }
}

/// The record's id of the `index`th line the turn at `offset` left.
pub(crate) fn missed_id(offset: u64, index: usize) -> String {
    format!("missed-{offset}-{index}")
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResolvedMissedWork {
    pub id: String,
    pub issue_number: Option<u64>,
    /// For a question no answer came in for: what settled it or made it
    /// moot, one line, which folds it with that reason. Empty or absent
    /// folds nothing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

/// Who answered the session's questions in a turn (B12): the operator,
/// which settles every question, or a delegated session's parent, which
/// settles all but the operator's own steps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AsksAnswered {
    Operator,
    Parent,
}

/// A message that answered the session's questions (B12): where it stands
/// in the conversation, whose it is, and the questions it names, which it
/// answers alone; one that names none answers every question before it
/// (`crate::session_answer`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AsksAnswer {
    pub offset: u64,
    pub by: AsksAnswered,
    pub named: Vec<String>,
}

#[cfg(test)]
impl AsksAnswer {
    /// The operator's message at `offset` that names no question.
    pub fn plain(offset: u64) -> Self {
        Self {
            offset,
            by: AsksAnswered::Operator,
            named: Vec::new(),
        }
    }
}

/// A request's summary from one analysis, keyed by the request's offset.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RequestSummary {
    pub offset: u64,
    pub summary: String,
    pub answers: Option<String>,
}

/// The extra judgment travels with the existing turn-end answer, never in
/// an additional provider call.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TurnJudgment {
    pub missed: Vec<NewMissedWork>,
    pub resolved: Vec<ResolvedMissedWork>,
}

/// Whether a goal starts a flow or renames the current one (D-09).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlowChange {
    New,
    Rename,
}

#[derive(Clone, Debug)]
pub enum LedgerUpdate {
    /// A session's plan as the core holds it now, or `None` when it went
    /// (PRD hide-plan D-30).
    Plan {
        session: SessionIdentity,
        plan: Option<Box<crate::plans::Plan>>,
    },
    /// A native-proven label, including the compatibility import. Older
    /// observations cannot replace a newer saved label.
    Metadata {
        session: SessionIdentity,
        native_title: Option<String>,
        manual_title: Option<String>,
        goal: Option<String>,
        summary: String,
        created_prs: Vec<(String, u64, u64)>,
        at_unix_ms: u64,
        analysed_start: Option<u64>,
        analysed_end: Option<u64>,
    },
    /// A turn observed with summaries off, or whose END judgment failed for
    /// good. It remains a raw request whatever is judged of it later; an end
    /// still to be asked about again is not one.
    Unjudged {
        session: SessionIdentity,
        offsets: Vec<u64>,
    },
    ExcludeRequests {
        session: SessionIdentity,
        parent_name: Option<String>,
        offsets: Vec<u64>,
    },
    Title {
        session: SessionIdentity,
        native_title: Option<String>,
        manual_title: Option<String>,
        state: String,
        /// The read reached the end of the session's records. While the
        /// session holds a Hide name, only such a read moves its manual
        /// title (`session_names`).
        settled: bool,
    },
    /// The name a person gave the session in Hide, or none to go back to
    /// the automatic name (`session_names`).
    Name {
        session: SessionIdentity,
        name: Option<crate::session_names::HideName>,
    },
    Requests {
        session: SessionIdentity,
        cwd: String,
        path: Option<String>,
        requests: Vec<RecordedRequest>,
    },
    Chapter {
        session: SessionIdentity,
        goal: String,
        at_unix_ms: u64,
        change: FlowChange,
        /// With a new flow, how the one before it ended (PRD
        /// session-record-fact-status D-02).
        closed_result: Option<String>,
    },
    /// Summaries one analysis gave, at either boundary (D-06).
    Summaries {
        session: SessionIdentity,
        summaries: Vec<RequestSummary>,
    },
    TurnEnd {
        session: SessionIdentity,
        offset: u64,
        /// When the input that woke the turn arrived: a request, a letter, an
        /// answer or an alert. A turn with no recorded request starts here,
        /// so what it makes falls inside it (PRD task-continuation D-03).
        started_at_unix_ms: u64,
        at_unix_ms: u64,
        end: LabelEnd,
        line: String,
        work_author: bool,
        /// What whoever the session's asks wait on said in the conversation
        /// read so far, oldest first: the operator, or for a delegated
        /// session its parent (B12). The store takes those since the turn it
        /// recorded last, so one whose own turn was never judged counts here.
        answers: Vec<AsksAnswer>,
        turn_witness: Option<String>,
        judgment: TurnJudgment,
    },
    MissedStatus {
        session: SessionIdentity,
        id: String,
        status: MissedStatus,
    },
    /// The session's agent was given these open questions at a prompt, so
    /// a later prompt does not give them again.
    AsksGiven {
        session: SessionIdentity,
        ids: Vec<String>,
        at_unix_ms: u64,
    },
    /// A Hide Bot thread's conversation ([`THREAD_AGENT`]) as its record
    /// names and places it, written with each read of it (PRD
    /// bot-thread-analysis D-09, D-11): its bot, by id and name, and the
    /// folders of the projects it worked in, each on its device, which put
    /// its open work in each of those projects in place of a session's cwd.
    Thread {
        session: SessionIdentity,
        bot: String,
        bot_name: String,
        places: Vec<(String, String)>,
    },
    /// The thread was deleted or let go (D-14, B17): its open missed lines
    /// leave every list, and what a backlog item or a suggestion kept of it
    /// names it gone.
    ThreadGone { session: SessionIdentity },
}

/// A request that waits for its summary, with the words the ledger keeps.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct OwedRequest {
    pub offset: u64,
    pub at_unix_ms: u64,
    pub text: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct LedgerContext {
    pub parent_name: Option<String>,
    pub open_missed: Vec<MissedWork>,
    /// The oldest requests still owed a summary, at most
    /// [`OWED_IN_CONTEXT`] (B34).
    pub owed: Vec<OwedRequest>,
    /// The newest request offset the ledger holds: a message past it is not
    /// recorded yet, so it is owed a summary too.
    pub newest_offset: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct WorkOutput {
    pub kind: String,
    pub repository: String,
    pub number: u64,
    pub title: String,
    pub url: String,
    pub state: String,
    pub stale: bool,
    pub last_read_at_unix_ms: Option<u64>,
    pub created_at_unix_ms: u64,
    pub source: SessionIdentity,
    pub source_name: String,
    /// When its session first printed it, which places it in a flow.
    #[serde(skip)]
    pub sighted_at_unix_ms: u64,
    /// When GitHub merged or closed it, from the link reader's PR facts.
    #[serde(skip)]
    pub settled_at_unix_ms: Option<u64>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct SessionRecord {
    pub session: SessionIdentity,
    pub title: String,
    pub fallback_title: String,
    pub native_title: Option<String>,
    /// The name a person gave the session, in Hide or in the agent, as
    /// `session_names::shown` chooses it.
    pub manual_title: Option<String>,
    pub state: Option<String>,
    pub cwd: Option<String>,
    pub project: Option<String>,
    pub repository: Option<String>,
    pub path: Option<String>,
    pub started_at_unix_ms: Option<u64>,
    pub ended_at_unix_ms: Option<u64>,
    /// The last substantive turn and a limit's badge (D-10, B10).
    pub status: Option<RecordStatus>,
    /// Questions and decisions waiting on the operator (D-12).
    pub asks: Vec<MissedWork>,
    /// The current flow's questions Hide AI folded, oldest first, each with
    /// its reason (`MissedStatus::Folded`).
    pub folded_asks: Vec<MissedWork>,
    /// Oldest first; the last is the current flow (D-03).
    pub flows: Vec<WorkFlow>,
    /// Requests the cap dropped from this session (B30).
    pub omitted_requests: u64,
    /// This session's and every descendant's outputs, newest first.
    pub outputs: Vec<WorkOutput>,
    /// The `PR` section: this session's pull requests first, then one group
    /// per direct child holding its whole subtree's (B18). The runtime lays
    /// them from the session's one list (`agent_state::work::family`), the
    /// list its rows draw; the ledger never reads or writes them.
    pub pr_groups: Vec<crate::agent_state::work::family::PrGroup>,
    /// Pull requests of that list past its cap, the count its row's list
    /// leaves out too.
    #[serde(skip_serializing_if = "crate::agent_state::work::family::is_zero")]
    pub pr_omitted: usize,
    /// The session's own plan as its map draws it, kept after the session
    /// ends (PRD hide-plan B9, B21).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plan: Option<Box<crate::plans::PlanView>>,
    pub children: Vec<SessionRecord>,
    /// Every missed line, for the ledger's own context and the backlog; the
    /// screen reads `asks`.
    #[serde(skip)]
    pub missed: Vec<MissedWork>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(JsonSchema), schemars(rename = "SessionRecordSection"))]
pub struct SessionRecordSnapshot {
    pub session: Option<SessionIdentity>,
    pub loading: bool,
    pub failure: Option<String>,
    pub record: Option<SessionRecord>,
    /// The Views the record's session and its descendants opened, the one
    /// looked at last first, at most `RECORD_VIEWS` (PRD
    /// session-docs-and-assistant D-40). The runtime keeps them with the
    /// View lists; the ledger never reads them.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub views: Vec<crate::model::RecordViewSnapshot>,
    /// The Views past that cap, counted so the gallery's `+N` stays exact.
    pub views_omitted: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct SessionWorkSummary {
    pub session: SessionIdentity,
    pub title: String,
    pub fallback_title: String,
    pub native_title: Option<String>,
    /// The name a person gave the session, in Hide or in the agent, as
    /// `session_names::shown` chooses it.
    pub manual_title: Option<String>,
    pub cwd: Option<String>,
    pub ended_at_unix_ms: Option<u64>,
    pub open_missed: usize,
    pub subtree_open_missed: usize,
    pub missed: Vec<MissedWork>,
    /// The Hide Bot thread this conversation is ([`THREAD_AGENT`]), which
    /// its lines' chip names in place of a session's; absent for a session.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thread: Option<ThreadSource>,
    /// The questions to the operator that still wait, oldest first, as the
    /// record's `나를 기다리는 것` lists them; the row reads them (status-model.md,
    /// A question still waiting). Core only.
    #[serde(skip)]
    pub asks: Vec<MissedWork>,
    /// When the session's newest judged turn asked a question the operator
    /// has put away since (무시하기); none while that turn asked none, or none
    /// of them is put away. The row then no longer asks what that turn ended
    /// on. Core only.
    #[serde(skip)]
    pub ask_put_away_at_unix_ms: Option<u64>,
    /// The line the record keeps for the session's last judged turn, empty
    /// when none was judged: a task's `마지막에 한 말` (PRD
    /// project-panel-results D-21). Core only.
    #[serde(skip)]
    pub last_line: Option<String>,
    /// When the session last ran `git commit`, as its file recorded it: a
    /// task's `main 커밋` result reads it (PRD project-panel-results D-20).
    /// Core only.
    #[serde(skip)]
    pub committed_at_unix_ms: Option<u64>,
    /// The session that started this one, as the record keeps the edge after
    /// either ends: a session's pull requests gather its ended descendants'
    /// along it (`agent_state::work::Recorded`). Core only.
    #[serde(skip)]
    pub parent: Option<SessionIdentity>,
}

impl LedgerUpdate {
    pub fn session(&self) -> &SessionIdentity {
        match self {
            Self::Plan { session, .. }
            | Self::Unjudged { session, .. }
            | Self::ExcludeRequests { session, .. }
            | Self::Title { session, .. }
            | Self::Name { session, .. }
            | Self::Metadata { session, .. }
            | Self::Requests { session, .. }
            | Self::Chapter { session, .. }
            | Self::Summaries { session, .. }
            | Self::TurnEnd { session, .. }
            | Self::MissedStatus { session, .. }
            | Self::AsksGiven { session, .. }
            | Self::Thread { session, .. }
            | Self::ThreadGone { session } => session,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct SessionSearchHit {
    pub session: SessionIdentity,
    pub title: String,
    pub matched: String,
    pub at_unix_ms: u64,
    pub cwd: Option<String>,
    pub project_root: Option<String>,
    /// Current core/archival evidence, never the last recorded native state.
    pub status: SessionSearchStatus,
    pub matches: Vec<SessionSearchMatch>,
    pub match_count: usize,
    pub request_count: usize,
}

/// What of a session a search matched.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum SessionSearchKind {
    Request,
    Title,
    Flow,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct SessionSearchMatch {
    pub kind: SessionSearchKind,
    pub text: String,
    pub at_unix_ms: u64,
    pub request_offset: Option<u64>,
}

/// A total order even when devices/providers reuse a native session id.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct SessionSearchCursor {
    pub at_unix_ms: u64,
    pub device_id: String,
    pub agent: String,
    pub session_id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(default, deny_unknown_fields)]
pub struct SessionSearchOptions {
    pub request_id: Option<String>,
    pub device_id: Option<String>,
    pub project_root: Option<String>,
    pub agent: Option<String>,
    pub since_unix_ms: Option<u64>,
    pub until_unix_ms: Option<u64>,
    pub status: Option<SessionSearchStatus>,
    pub include_titles: bool,
    pub include_flows: bool,
    pub cursor: Option<SessionSearchCursor>,
}

impl SessionSearchOptions {
    pub fn bounded(&self) -> bool {
        self.request_id
            .as_ref()
            .is_none_or(|value| value.len() <= 128)
            && [&self.device_id, &self.project_root, &self.agent]
                .iter()
                .all(|value| value.as_ref().is_none_or(|value| value.len() <= 4096))
            && self.cursor.as_ref().is_none_or(|cursor| {
                [&cursor.device_id, &cursor.agent, &cursor.session_id]
                    .iter()
                    .all(|value| !value.is_empty() && value.len() <= 4096)
            })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum SessionSearchStatus {
    Current,
    Working,
    Done,
    NeedsYou,
    Archived,
    Retained,
}

/// The runtime's identity-proven state at query admission, bounded before
/// leaving its lock. It is not persisted as another source of truth.
#[derive(Clone, Debug, Serialize)]
pub struct SessionSearchPresence {
    pub session: SessionIdentity,
    pub status: SessionSearchStatus,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SessionSearchPage {
    pub results: Vec<SessionSearchHit>,
    pub next_cursor: Option<SessionSearchCursor>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct OutputCreator {
    pub source: SessionIdentity,
    pub kind: String,
    pub repository: String,
    pub number: u64,
    /// The output as the record last read it, which a session's pull
    /// requests draw once GitHub's list no longer holds it. Core only.
    #[serde(skip)]
    pub url: String,
    #[serde(skip)]
    pub title: String,
    #[serde(skip)]
    pub state: String,
    #[serde(skip)]
    pub last_read_at_unix_ms: Option<u64>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(JsonSchema), schemars(rename = "SessionWorkSearch"))]
pub struct SessionSearchSnapshot {
    pub query: String,
    pub options: SessionSearchOptions,
    pub loading: bool,
    pub failure: Option<String>,
    pub results: Vec<SessionSearchHit>,
    pub next_cursor: Option<SessionSearchCursor>,
}
