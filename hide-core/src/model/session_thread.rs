//! The thread a screen shows of one agent pane's session (PRD
//! session-docs-and-assistant B25-B29): its record read as ACP session
//! updates, the `hide` calls in it named as the Hide parts they made, and
//! what became of the words its input box sent to the pane.
//!
//! Two sections carry it, so a session that works re-sends only what it
//! wrote: `session_thread` holds the thread's state and the page the
//! session is still writing, `session_thread_history` the whole pages
//! before it, which change only when one is read or the live page fills.

#[cfg(test)]
use schemars::JsonSchema;
use std::collections::BTreeMap;
use std::sync::Arc;

use hide_session::thread::{Field, HideCall, SessionChoice};
use serde::{Deserialize, Serialize};

/// Where the thread's read stands.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, schemars(rename = "SessionThreadState"))]
pub enum ThreadState {
    /// No thread is open.
    #[default]
    Closed,
    /// The first page is being read.
    Loading,
    Ready,
    /// The record could not be read; `failure` says why.
    Failed,
}

/// Why a thread's record could not be read, the one line the screen words
/// beside `터미널로` (B27).
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, schemars(rename = "SessionThreadFailure"))]
pub enum ThreadFailure {
    /// The session has no record Hide can read: none was reported, its file
    /// is gone, or its agent has no thread reader.
    NoRecord,
    /// The record is there and its reader refused it.
    Refused,
}

/// Whether the pane still runs the session the thread was opened for. Input
/// goes only to the same session.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, schemars(rename = "SessionThreadPane"))]
pub enum ThreadPane {
    #[default]
    Same,
    /// The pane now runs another session, terminal or agent.
    Changed,
    /// The pane is no longer there.
    Gone,
}

/// Where the read of the page before the oldest one stands
/// (`session_thread_older`).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, schemars(rename = "SessionThreadOlder"))]
pub enum ThreadOlder {
    #[default]
    Idle,
    Loading,
    Failed,
}

/// What became of the words the thread's input box sent.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum ThreadInputState {
    Sending,
    /// The engine took the words and the Enter for the pane.
    Sent,
    /// The agent was at work, so the words wait in the pane's line
    /// (`queue`), typed at a later rest (PRD desk-queue B1).
    Queued,
    /// The answers a pane's sheet left waiting are out of the pane's line
    /// and will never be typed.
    TakenBack,
    /// Nothing was typed into the pane; `reason` says why.
    Refused,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema), schemars(rename = "SessionThreadInput"))]
pub struct ThreadInputSnapshot {
    pub request_id: String,
    pub state: ThreadInputState,
    /// A stable code the screen words, for a refusal.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

/// The shape of one ACP session update: `sessionUpdate` names the variant,
/// and its other fields are the protocol's, in camelCase.
#[cfg_attr(test, derive(JsonSchema), schemars(rename_all = "camelCase", extend("additionalProperties" = true)))]
#[allow(dead_code, reason = "only its schema is used")]
pub(super) struct ThreadUpdate {
    session_update: String,
}

/// One page of the thread: ACP session updates as the reader wrote them
/// (`sessionUpdate` names the variant, fields in camelCase), each `hide`
/// call on it by the tool call id it replaces, and where the sessions the
/// page names run.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema), schemars(rename = "ThreadPage"))]
pub struct ThreadPageSnapshot {
    /// The record file the page was read from (its incarnation), and where
    /// the page begins in it, a byte offset: together the page's name, which
    /// reading a page before it, the live page filling and joining the kept
    /// ones, or the oldest kept page being let go never changes, and which a
    /// record replaced at the same path never shares, so a screen keys a line
    /// by them and the line's place in the page.
    pub record: String,
    pub start: u64,
    #[cfg_attr(test, schemars(with = "Vec<ThreadUpdate>"))]
    pub updates: Vec<serde_json::Value>,
    pub parts: BTreeMap<String, HideCall>,
    /// Each session a letter or a spawn on the page names (its registration
    /// id or name, as written) that a live registration answers to, by that
    /// name: a chip draws the session's row (B26). A name no live
    /// registration answers to is left out, and the chip draws the name.
    pub sessions: BTreeMap<String, ThreadSession>,
}

/// Where a session a thread names runs: its pane as the agent rows key it,
/// on its machine.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct ThreadSession {
    pub pane_id: String,
    pub machine: String,
    /// A display name when available without a sidebar row, including a bot's name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// The Hide Bot thread whose own seat the session is
    /// (`Actor::desk_thread_number`), which its chip names by its bot.
    #[serde(skip)]
    pub desk_thread: Option<u64>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema), schemars(rename = "SessionThreadSection"))]
pub struct SessionThreadSnapshot {
    /// Advances with every open, so a screen tells a new thread from the
    /// one it drew and an older page or input answers only this one.
    pub generation: u64,
    pub state: ThreadState,
    /// The pane the thread was opened for, as the core names it (a device's
    /// pane as `remote:<device>:pane:<id>`); `None` while closed.
    pub pane_id: Option<String>,
    /// The machine whose node reads the record.
    pub machine: Option<String>,
    pub failure: Option<ThreadFailure>,
    pub pane: ThreadPane,
    /// Whether that machine's node can be reached now; a thread whose node
    /// is not keeps what it read, dimmed (B23).
    pub connected: bool,
    /// Whether the session holds records before the oldest page read.
    pub has_older: bool,
    pub older: ThreadOlder,
    /// The kept pages end before the record does: a find moved them to an
    /// older hit (`session_thread_find`), or reading older went past the
    /// pages kept (`session_thread_older`), so no live page is read and `tail`
    /// is empty until reading newer (`session_thread_newer`) reaches the
    /// record's end, or the screen reopens at the newest page.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub detached: bool,
    /// The read of the page after the newest kept one, while detached.
    pub newer: ThreadOlder,
    /// The page the session is still writing, read again as it writes.
    pub tail: Option<Arc<ThreadPageSnapshot>>,
    pub input: Option<ThreadInputSnapshot>,
    /// The operator's words that wait for the pane's agent to rest (PRD
    /// desk-queue); none while it holds none.
    pub queue: Option<InputQueueSnapshot>,
    /// Words the pane's terminal input holds, which the strip above the box
    /// shows (`runtime/leftover.rs`); none while it holds none or was not
    /// read.
    pub leftover: Option<ThreadLeftover>,
    /// The model and effort the session runs with as Hide knows them, each
    /// with where it came from (docs/adr/0026-session-threads.md, A
    /// session's model and effort).
    pub choice: ThreadChoice,
}

/// The model and the effort a session's bar shows: what the operator picked
/// in Hide, else what the session's records name; each absent where neither
/// says, which a screen shows as the agent's default. A pane's session and a
/// Hide Bot thread's both carry it, made by [`ThreadChoice::of`].
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct ThreadChoice {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<ChoiceValue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<ChoiceValue>,
}

impl ThreadChoice {
    /// What a bar shows of a session Hide gave `picked` and whose records
    /// say `recorded`: a field Hide picked stands over the records, which
    /// name a change only once the agent's next turn runs; else the records'
    /// name, `replied` once a reply the agent wrote ran with it.
    pub fn of(picked: &hide_agent_adapter::LaunchChoice, recorded: Option<&SessionChoice>) -> Self {
        let shown = |field: Field| {
            if let Some(value) = field.of(picked) {
                return Some(ChoiceValue {
                    value: value.clone(),
                    from: ChoiceFrom::Picked,
                });
            }
            recorded?.get(field).map(|ran| ChoiceValue {
                value: ran.name.clone(),
                from: if ran.replied {
                    ChoiceFrom::Replied
                } else {
                    ChoiceFrom::Recorded
                },
            })
        };
        Self {
            model: shown(Field::Model),
            effort: shown(Field::Effort),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.model.is_none() && self.effort.is_none()
    }
}

/// One field of a [`ThreadChoice`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema), schemars(rename = "ThreadChoiceValue"))]
pub struct ChoiceValue {
    pub value: String,
    pub from: ChoiceFrom,
}

/// Where a [`ChoiceValue`] came from. A screen shows a picked value as the
/// session's, a replied one beside the default it ran as, and a recorded one
/// as the default alone: the session wrote it down, and no reply has shown
/// it ran yet.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum ChoiceFrom {
    /// The operator picked it in Hide: at the start, or in the bar since,
    /// which a restart keeps as the start's.
    Picked,
    /// The session's records name it and a reply the agent wrote ran with it.
    Replied,
    /// The session's records name it, and no reply has run with it yet.
    Recorded,
}

/// Words left in a pane's terminal input, as the strip above every
/// conversation box shows them (`docs/delivery.md`, Words left in the
/// terminal's input).
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct ThreadLeftover {
    /// What the terminal's input shows, line by line as the agent drew it.
    pub text: String,
    /// A send was refused for them: `터미널 입력칸에 남은 말이 있어 안 보냈어요`.
    pub refused: bool,
}

/// Whether a pane's waiting words go at its agent's rests.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum InputQueueState {
    /// `대기 중`: one goes each time the agent rests.
    Waiting,
    /// `멈춤`: none goes until the operator sends one or resumes.
    Paused,
}

/// A pane's waiting words, as every screen draws them above its input
/// (PRD desk-queue D-05).
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema), schemars(rename = "InputQueue"))]
pub struct InputQueueSnapshot {
    pub state: InputQueueState,
    /// Oldest first, the order they go in.
    pub lines: Vec<InputQueueLine>,
    /// How many the line holds (`input_queue::LINES_MAX`).
    pub max: usize,
    /// The line holds `max`: a send now is refused.
    pub full: bool,
    /// The line typed last opened no turn the doorbell could see, so the
    /// next waits for `▶ 이어 보내기` or the agent's next move.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub stalled: bool,
    /// The operator stopped its agent's mission, so the line waits until the
    /// mission goes on.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub halted: bool,
    /// What `모두 지우기` took, while `되돌리기` can bring it back.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cleared: Option<InputQueueCleared>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct InputQueueLine {
    pub id: u64,
    pub text: String,
    /// The names of the files it attaches.
    pub files: Vec<String>,
    /// On its way to the pane: it has no ✕.
    pub sending: bool,
    /// Why it did not go.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub failure: Option<crate::input_queue::Failure>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct InputQueueCleared {
    pub count: usize,
    /// When `되돌리기` stops being offered.
    pub until_unix_ms: u64,
    /// Why the last `되돌리기` could not bring them back now.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub refused: Option<crate::input_queue::QueueRefusal>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[cfg_attr(
    test,
    derive(JsonSchema),
    schemars(rename = "SessionThreadHistorySection")
)]
pub struct SessionThreadHistorySnapshot {
    pub generation: u64,
    /// The whole pages before the tail, oldest first.
    pub pages: Vec<Arc<ThreadPageSnapshot>>,
}

/// A Hide Bot conversation a find reads in place of the open session's
/// (`session_thread_find` with `bot`): one thread's replies, `{"thread": n}`,
/// or one bot's room of posts, `{"room": "<bot>"}`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, serde::Deserialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum BotConversation {
    Thread(u64),
    Room(String),
}

/// Why a find stopped short.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum FindUnavailable {
    /// A part of the record could not be read.
    Unavailable,
    /// The record was replaced, so the hits named pages it no longer holds.
    RecordChanged,
}

/// A find over the open thread's whole record (`session_thread_find`), or
/// over a Hide Bot conversation's (`bot`): what it found, counted from the
/// newest hit, and which one the screen shows. An empty `term` is no find.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[cfg_attr(
    test,
    derive(JsonSchema),
    schemars(rename = "SessionThreadFindSection")
)]
pub struct SessionThreadFindSnapshot {
    pub generation: u64,
    pub term: String,
    /// The hit shown, 1 for the newest; 0 while none is.
    pub index: usize,
    pub total: usize,
    /// The record holds more than was searched: the count is of its newer
    /// part (at most 1000 hits from at most 64 pages).
    pub truncated: bool,
    pub searching: bool,
    /// Why the search stopped short, with the hits it found before.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unavailable_reason: Option<FindUnavailable>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub current: Option<ThreadFindHit>,
    /// The bot conversation searched; none for the open session's.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bot: Option<BotConversation>,
    /// A bot conversation's hit shown: a thread's item id (its first post's
    /// too), or a room's thread number.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub item: Option<u64>,
}

/// Where a hit stands: the page it is on, named as the screen names a page
/// (`ThreadPageSnapshot::record` and `start`), and its update's place there.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct ThreadFindHit {
    pub record: String,
    pub start: u64,
    pub update: usize,
}
