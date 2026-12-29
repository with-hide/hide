//! The thread a screen shows of one agent pane's session (PRD
//! session-docs-and-assistant B25-B29, D-61..D-63, D-72), and the words its
//! input box types into that pane.
//!
//! One thread is open at a time, as one session record is. The record is
//! read where the session runs, by that machine's node (`Call::SessionThread`),
//! on a worker outside the lock; the answer comes back under a short lock.
//! The newest page is read once and kept; what the session writes after it
//! is read forward from where that page ended, again when the engine reports the
//! agent's state moved and, while a screen is attached, whenever a
//! once-a-second look at the session's file says it wrote, whatever state
//! the agent is in. The
//! state change alone reads too early: an agent writes the end of its turn
//! after it reports the turn ended (Claude Code appends its last answer once
//! its Stop hook ran), so only the file says when that end is there. A
//! forward read that fills becomes a kept page and the next one starts where
//! it ended, so a working session re-sends only its live page.
//!
//! Input goes only to the pane the thread was opened for, while it still
//! runs that session, through the one write a phone's reply takes too
//! (`crate::operator_input`): the node's input permit, the sleep gate, a last
//! look at the thread, then the engine's `prompt_agent`, which types the
//! words as a letter's bell is typed.

use super::*;
use crate::delivery::ledger::Ledger;
use crate::model::{
    SessionThreadHistorySnapshot, SessionThreadSnapshot, ThreadChoice, ThreadFailure,
    ThreadInputSnapshot, ThreadInputState, ThreadOlder, ThreadPageSnapshot, ThreadPane,
    ThreadSession, ThreadState,
};
use crate::recover::lock;
use crate::terminal_attachments as ingress;
use hide_node_link::protocol::Call;
use hide_session::session_activity::{SessionActivity, SessionActivityRequest};
use hide_session::thread::{
    Field, HideCall, LetterAnswer, PageChoice, SessionChoice, ThreadCursor, ThreadPage, ThreadRead,
    ThreadRequest, Unread, hide_call, opened_view, recorded_syntax, spawned_agent,
};
use serde_json::Value;
use std::collections::BTreeSet;
use std::time::Duration;

mod find;
pub(super) use find::ThreadFindPayload;
pub use find::{FoundWords, RecordHit, RecordUnread, find_in_record};

/// Whole pages a thread keeps besides its live one. A forward read that
/// fills past it lets the oldest go, which an older read brings back; an
/// older read past it lets the newest go, and the live page with it, which
/// reading newer brings back.
pub(super) const HISTORY_PAGES: usize = 4;

const READ_TIMEOUT: Duration = Duration::from_secs(20);
const ACTIVITY_TIMEOUT: Duration = Duration::from_secs(5);
const UNREACHABLE_RETRY_MS: u64 = 5_000;
const BUSY_RETRY_MS: u64 = 500;
const ACTIVITY_EVERY_MS: u64 = 1_000;
/// How long a look the node refused waits before the next one.
const REFUSED_LOOK_WAIT_MS: u64 = 5_000;

/// The session a pane's agent reports, as its thread is read. Desk keeps it
/// for a session its conversation names (`crate::desk::NamedSession`), so
/// the thread is read after the pane is gone.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct ThreadReference {
    agent: hide_session::Agent,
    /// The account the agent's profile names (PRD agent-profiles B19).
    account: hide_agent_adapter::AccountKey,
    reference_kind: String,
    reference_value: String,
    cwd: Option<String>,
    /// The background session its conversation went on in, which is read in
    /// its place while it is there ([`ThreadReference::read_in`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    continued_in: Option<String>,
}

impl ThreadReference {
    /// The same admission used by `of`, without account-specific read data.
    pub(crate) fn capability(
        agent: &crate::sidebar::SessionAgentPayload,
    ) -> crate::model::ThreadCapability {
        use crate::model::ThreadCapability;
        let Some(kind) = agent
            .agent
            .as_deref()
            .and_then(hide_session::Agent::from_kind)
        else {
            return ThreadCapability::None;
        };
        if !hide_session::thread::reads(kind) {
            return ThreadCapability::None;
        }
        if agent.agent_session.as_ref().is_some_and(|session| {
            !session.value.trim().is_empty()
                && session.value.len() <= 4096
                && matches!(session.kind.as_str(), "id" | "path")
        }) {
            ThreadCapability::Ready
        } else {
            ThreadCapability::Pending
        }
    }

    /// Opaque session identity for window-local mode invalidation, including path-based readers.
    pub(crate) fn identity(agent: &crate::sidebar::SessionAgentPayload) -> Option<String> {
        use sha2::{Digest, Sha256};
        if Self::capability(agent) != crate::model::ThreadCapability::Ready {
            return None;
        }
        let session = agent.agent_session.as_ref()?;
        let mut digest = Sha256::new();
        digest.update(agent.agent.as_deref()?.as_bytes());
        digest.update([0]);
        digest.update(session.kind.as_bytes());
        digest.update([0]);
        digest.update(session.value.as_bytes());
        Some(format!("{:x}", digest.finalize()))
    }

    /// The reference of an agent whose runtime has a thread reader and that
    /// reported its session, read in `account`; `None` otherwise.
    pub(crate) fn of(
        agent: &crate::sidebar::SessionAgentPayload,
        account: hide_agent_adapter::AccountKey,
    ) -> Option<Self> {
        if Self::capability(agent) != crate::model::ThreadCapability::Ready {
            return None;
        }
        let kind = hide_session::Agent::from_kind(agent.agent.as_deref()?)?;
        let session = agent.agent_session.as_ref()?;
        Some(Self {
            agent: kind,
            account,
            reference_kind: session.kind.clone(),
            reference_value: session.value.clone(),
            cwd: agent.cwd.clone().filter(|cwd| cwd.len() <= 4096),
            continued_in: None,
        })
    }

    /// The same session, its conversation read where `background` says it
    /// went on (`AgentsInBackground::went_on_in`).
    pub(crate) fn read_in(self, background: Option<&str>) -> Self {
        Self {
            continued_in: background.map(str::to_owned),
            ..self
        }
    }

    /// The kind and value of the session its conversation is read from.
    fn read_from(&self) -> (String, String) {
        match &self.continued_in {
            Some(session) => ("id".to_owned(), session.clone()),
            None => (self.reference_kind.clone(), self.reference_value.clone()),
        }
    }

    /// The session's own reference value, which its agent reports and its
    /// letters are kept under.
    pub(crate) fn session(&self) -> &str {
        &self.reference_value
    }

    /// Whether `other` names the same session: the same reader and reference,
    /// whatever folder or account each was read with, and wherever its
    /// conversation went on.
    fn same_session(&self, other: &Self) -> bool {
        self.agent == other.agent
            && self.reference_kind == other.reference_kind
            && self.reference_value == other.reference_value
    }

    /// Whether it holds what [`ThreadReference::of`] admits: a reference
    /// read back from a file is held to the same bounds.
    pub(crate) fn bounded(&self) -> bool {
        hide_session::thread::reads(self.agent)
            && self.reference_value.len() <= 4096
            && matches!(self.reference_kind.as_str(), "id" | "path")
            && self.cwd.as_ref().is_none_or(|cwd| cwd.len() <= 4096)
    }

    fn request(&self, read: ThreadRead) -> ThreadRequest {
        let (reference_kind, reference_value) = self.read_from();
        ThreadRequest {
            agent: self.agent,
            account: self.account.clone(),
            reference_kind,
            reference_value,
            cwd: self.cwd.clone(),
            read,
        }
    }

    fn activity(&self) -> SessionActivityRequest {
        let (reference_kind, reference_value) = self.read_from();
        SessionActivityRequest {
            agent: self.agent,
            account: self.account.clone(),
            reference_kind,
            reference_value,
            cwd: self.cwd.clone(),
            exact_route: false,
            expected_id: None,
        }
    }
}

#[derive(Default)]
pub(super) struct ThreadWork {
    generation: u64,
    open: Option<OpenThread>,
    /// A find over a Hide Bot conversation, in place of the open thread's.
    bot_find: Option<find::BotFind>,
    /// The model and effort a session input changed in a session whose pane
    /// keeps no launch record (an agent started by hand), by the session the
    /// agent reports, each with the count of the change that made it, at
    /// most [`SWITCHED_SESSIONS`]; a session with a record keeps its change
    /// there, so its restarts take it too.
    switched: BTreeMap<String, (u64, hide_agent_adapter::LaunchChoice)>,
    /// The count the next kept change takes.
    switches: u64,
}

/// The most sessions whose change from a session input is kept beside the
/// launch records; past it the session changed longest ago is let go, and
/// shows its start's choice again.
const SWITCHED_SESSIONS: usize = 256;

struct OpenThread {
    generation: u64,
    pane_id: String,
    device: String,
    raw_pane: String,
    terminal_id: Option<String>,
    /// `None` while the agent has not reported a session a thread reads; one
    /// reported later, in the same terminal, is taken up then.
    reference: Option<ThreadReference>,
    status: crate::agent_state::agent_turn::Screen,
    state_change_seq: Option<u64>,
    /// Where the live page begins; `None` until the newest page is read.
    tail_start: Option<ThreadCursor>,
    tail_end: Option<ThreadCursor>,
    /// Where each kept page begins, oldest first, beside the snapshot's pages,
    /// and how it was read.
    starts: Vec<Kept>,
    reading: bool,
    /// The record moved while a read was out: read again when it returns.
    owed: bool,
    /// A page of the record arrived and was drawn. Set only by a page,
    /// never by a wait, a lost node or a record not written yet, it is the
    /// one fact both rules read: a thread that drew a page keeps it past a
    /// refusal, and a ready thread that drew none is waiting for the first
    /// record (`ReadFailure::NotWritten`), read again each second until a
    /// page or a refusal answers, a refusal then showing as one.
    drew_page: bool,
    reading_older: bool,
    /// Which arrangement of kept pages a read was asked for: a find's jump
    /// or a return to the newest page starts another, and a page asked for
    /// under an earlier one is dropped when it arrives.
    epoch: u64,
    /// The kept pages end before the record does (a find's jump): the live
    /// page is not read, and reading newer goes on from `tail_start`.
    detached: bool,
    /// A find over the record, while the screen has one.
    find: Option<find::ThreadFind>,
    checking: bool,
    activity: Option<SessionActivity>,
    /// Why the last look failed, logged once until the reason changes.
    look_failure: Option<String>,
    next_check_ms: u64,
    retry_at_ms: Option<u64>,
    inputting: bool,
    /// The model and the effort the session's records last named, and
    /// whether a reply ran with each, from the newest and the forward pages
    /// (`hide_session::thread::SessionChoice`): what the thread shows for a
    /// field Hide neither started nor changed.
    recorded: SessionChoice,
    /// Each field the agent's records left unread, and why, already logged
    /// for this thread (at most two fields by three reasons).
    unread: BTreeSet<(Field, Unread)>,
}

/// What a switch line makes of the session's model and effort once it is
/// typed: Hide's own choice, kept for a restart, and the agent's as the
/// thread last read it, which the line changes the same way (a Codex model
/// line resets the effort it recorded too) until the agent writes again.
struct Switched {
    kept: hide_agent_adapter::LaunchChoice,
    runs: hide_agent_adapter::LaunchChoice,
}

/// A kept page's place in the record and the way it was read, which a find
/// reads it again by: a page read backward is the same page read `Before`
/// its end, one read forward is the same page read `From` its start (only
/// longer, for a page the session still writes).
#[derive(Clone, Debug)]
struct Kept {
    start: ThreadCursor,
    forward: bool,
}

impl Kept {
    fn back(start: ThreadCursor) -> Self {
        Self {
            start,
            forward: false,
        }
    }

    fn ahead(start: ThreadCursor) -> Self {
        Self {
            start,
            forward: true,
        }
    }
}

impl OpenThread {
    /// The oldest kept page's start.
    fn oldest(&self) -> Option<&ThreadCursor> {
        self.starts.first().map(|kept| &kept.start)
    }

    /// Starts another arrangement of kept pages: reads out under the last
    /// one are dropped when they answer, so none of them is waited on.
    fn rearrange(&mut self) {
        self.epoch += 1;
        self.reading = false;
        self.reading_older = false;
        self.owed = false;
        self.detached = false;
    }

    /// A thread opened on `pane_id`, read on `device`, before any page or
    /// look; a live pane's sets its terminal and status over it.
    fn opened(
        generation: u64,
        pane_id: String,
        device: String,
        reference: Option<ThreadReference>,
    ) -> Self {
        Self {
            generation,
            pane_id,
            device,
            raw_pane: String::new(),
            terminal_id: None,
            reference,
            status: Default::default(),
            state_change_seq: None,
            tail_start: None,
            tail_end: None,
            starts: Vec::new(),
            reading: false,
            owed: false,
            drew_page: false,
            reading_older: false,
            epoch: 0,
            detached: false,
            find: None,
            checking: false,
            activity: None,
            look_failure: None,
            next_check_ms: 0,
            retry_at_ms: None,
            inputting: false,
            recorded: Default::default(),
            unread: BTreeSet::new(),
        }
    }
}

#[derive(Clone, Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ThreadOpenPayload {
    pub pane_id: String,
    #[serde(default)]
    pub pane_conversation: bool,
}

#[derive(Clone, Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ThreadOlderPayload {
    pub generation: u64,
}

/// Made by hided only, from a screen's `thread_input` and the files it
/// staged: a client that sends it names arbitrary paths and is refused at
/// hided's boundary.
#[derive(Clone, Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ThreadInputPayload {
    pub generation: u64,
    pub pane_id: String,
    pub request_id: String,
    pub text: String,
    #[serde(default)]
    pub paths: Vec<String>,
    /// The bytes the files at `paths` hold together, which hided measured
    /// as it kept them: a line of waiting words is capped by them.
    #[serde(default)]
    pub bytes: u64,
    /// `그대로 보내기`: `text` is the words the strip shows, which the
    /// terminal's input holds; they are submitted there with Enter while it
    /// still shows them, and nothing is typed (`Typed::Left`).
    #[serde(default)]
    pub leftover: bool,
}

/// One nonblocking completion to the requesting connection, independent of
/// coalesced display snapshots. The input worker owns it until completion.
pub(crate) type ThreadInputReply =
    Arc<dyn Fn(Result<ThreadInputState, &'static str>) + Send + Sync>;

/// What one operator write into the thread's pane came back with.
type Written = Result<(), crate::operator_input::Unwritten>;

/// The answer a write gives the connection that asked for it.
fn answer_of(written: &Written) -> Result<ThreadInputState, &'static str> {
    written
        .as_ref()
        .map(|()| ThreadInputState::Sent)
        .map_err(crate::operator_input::Unwritten::reason)
}

/// A change of model or effort for the session a thread shows (`[switch]`
/// of its agent's definition): exactly one of `model` and `effort`.
#[derive(Clone, Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ThreadSwitchPayload {
    pub generation: u64,
    pub pane_id: String,
    pub request_id: String,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub effort: Option<String>,
}

/// Why a read answered no page.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum ReadFailure {
    /// The node could not be asked; nothing was read.
    Unreachable,
    /// The node or the session file was busy; a read a moment later can answer.
    Busy,
    /// The cursor's file was replaced: the thread starts over.
    Stale,
    /// The session the agent reported has not written its conversation
    /// yet (`session_file_missing`: no file, or a Claude Code file holding
    /// no message yet): the agent writes it with its first message, so for
    /// a pane still running that session this is an empty conversation, and
    /// for one whose pane is gone a missing record.
    NotWritten,
    NoRecord,
    Refused,
}

impl ReadFailure {
    fn of(error: &crate::node_access::LinkError) -> Self {
        use crate::node_access::LinkError;
        match error {
            LinkError::NotConnected(_) | LinkError::Unknown(_) => Self::Unreachable,
            LinkError::Busy => Self::Busy,
            LinkError::Refused(refusal) => match refusal.code {
                hide_node_link::ErrorCode::Busy => Self::Busy,
                _ if refusal.message == "thread_cursor_stale" => Self::Stale,
                hide_node_link::ErrorCode::NotFound
                    if refusal.message == "session_file_missing" =>
                {
                    Self::NotWritten
                }
                hide_node_link::ErrorCode::NotFound | hide_node_link::ErrorCode::Unsupported => {
                    Self::NoRecord
                }
                _ => Self::Refused,
            },
        }
    }
}

#[derive(Clone, Copy)]
enum ReadKind {
    Live,
    Older,
    /// The page after the newest kept one, while detached.
    Newer,
    /// A find's hit page that does not border the kept ones: it replaces
    /// them; `true` when it was read forward.
    Jump(bool),
}

impl Runtime {
    pub(in crate::runtime) fn session_thread_is_open(&self) -> bool {
        self.session_thread.open.is_some()
    }

    pub(super) fn open_session_thread(&mut self, payload: ThreadOpenPayload) -> bool {
        if payload.pane_conversation {
            self.note_feature_used(crate::product_analytics::Feature::PaneConversation);
        }
        if let Some(open) = &self.session_thread.open
            && open.pane_id == payload.pane_id
        {
            return false;
        }
        self.session_thread.open = None;
        self.session_thread.generation += 1;
        let generation = self.session_thread.generation;
        let observed = self.delivery_observations.get(&payload.pane_id);
        let mut thread = SessionThreadSnapshot {
            generation,
            state: ThreadState::Failed,
            pane_id: Some(payload.pane_id.clone()),
            failure: Some(ThreadFailure::NoRecord),
            connected: true,
            input: self.last_thread_input(),
            ..SessionThreadSnapshot::default()
        };
        if let Some(observation) = observed {
            thread.machine = Some(observation.actor.device_id.clone());
            let reference = observation.thread.clone();
            if reference.is_some() {
                thread.state = ThreadState::Loading;
                thread.failure = None;
            }
            self.session_thread.open = Some(OpenThread {
                raw_pane: observation.raw_pane_id.clone(),
                terminal_id: observation.terminal_id.clone(),
                status: observation.status.clone(),
                state_change_seq: observation.state_change_seq,
                ..OpenThread::opened(
                    generation,
                    payload.pane_id.clone(),
                    observation.actor.device_id.clone(),
                    reference,
                )
            });
        } else if let Some((device, reference)) = self.sleeping_thread(&payload.pane_id) {
            // An agent asleep in its pane: the engine no longer lists it, so
            // no observation holds its session, and the session its sleep
            // kept is read in its place. Its conversation stays to read while
            // it sleeps; the pane's terminal is taken from the agent that
            // wakes on it (`follow_session_thread`).
            thread.machine = Some(device.clone());
            thread.state = ThreadState::Loading;
            thread.failure = None;
            self.session_thread.open = Some(OpenThread::opened(
                generation,
                payload.pane_id.clone(),
                device,
                Some(reference),
            ));
        } else if let Some((device, reference)) = self.desk_named_thread(&payload.pane_id) {
            // A session a Desk chip names whose pane is gone: its kept
            // reference is read once, read-only (feedback 2, frame K). The
            // pane is gone from the start, so it takes no look and no input.
            thread.machine = Some(device.clone());
            thread.state = ThreadState::Loading;
            thread.failure = None;
            thread.pane = ThreadPane::Gone;
            self.session_thread.open = Some(OpenThread::opened(
                generation,
                payload.pane_id.clone(),
                device,
                Some(reference),
            ));
        } else {
            thread.pane = ThreadPane::Gone;
        }
        thread.choice = self.shown_choice(&payload.pane_id);
        thread.queue = self.input_queue_snapshot(&payload.pane_id);
        thread.leftover = self.leftover_snapshot(&payload.pane_id);
        self.snapshot.session_thread = Some(Arc::new(thread));
        self.snapshot.session_thread_history = Some(Arc::new(SessionThreadHistorySnapshot {
            generation,
            pages: Vec::new(),
        }));
        self.publish_thread_find();
        self.read_session_thread();
        // A session opened beside Desk is one of 한눈에's.
        if self.desk_glance_opened(&payload.pane_id) {
            self.save_desk();
        }
        // A session that is no job of Desk's gets its card for the thread's head (D-87).
        self.compose_desk_jobs();
        self.compose_desk_mentions();
        true
    }

    /// Where the session `pane_id` runs is read: the one its agent reported
    /// while it runs, else the one its sleep kept, as a thread opened on the
    /// pane reads it. Desk keeps it for a session its conversation names
    /// (`desk_named_session`), so the thread is read after the pane is gone.
    pub(in crate::runtime) fn pane_thread_reference(
        &self,
        pane_id: &str,
    ) -> Option<ThreadReference> {
        self.delivery_observations
            .get(pane_id)
            .and_then(|observation| observation.thread.clone())
            .or_else(|| {
                self.sleeping_thread(pane_id)
                    .map(|(_, reference)| reference)
            })
    }

    /// The machine and session of an agent asleep in `pane_id`, from its
    /// sleep record (PRD agent-sleep: the record is the only holder of the
    /// conversation id while the agent sleeps), read as its row reads it.
    fn sleeping_thread(&self, pane_id: &str) -> Option<(String, ThreadReference)> {
        let record = self.snapshot.ui_state.agent_sleep.records.get(pane_id)?;
        let session = record.session_id.as_deref()?;
        let reference = ThreadReference {
            agent: hide_session::Agent::from_kind(&record.kind)?,
            account: self.pane_account(
                pane_id,
                &record.kind,
                record.agent_name.as_deref(),
                Some(session),
            ),
            reference_kind: "id".to_owned(),
            reference_value: session.to_owned(),
            cwd: record.cwd.clone(),
            continued_in: None,
        };
        let device = crate::address::device_of(pane_id).unwrap_or(self.node.as_str());
        (reference.bounded() && !session.trim().is_empty()).then(|| (device.to_owned(), reference))
    }

    pub(super) fn close_session_thread(&mut self) -> bool {
        if self.session_thread.open.take().is_none()
            && self
                .snapshot
                .session_thread
                .as_ref()
                .is_none_or(|thread| thread.state == ThreadState::Closed)
        {
            return false;
        }
        let generation = self.session_thread.generation;
        self.snapshot.session_thread = Some(Arc::new(SessionThreadSnapshot {
            generation,
            input: self.last_thread_input(),
            ..SessionThreadSnapshot::default()
        }));
        self.snapshot.session_thread_history = Some(Arc::new(SessionThreadHistorySnapshot {
            generation,
            pages: Vec::new(),
        }));
        self.publish_thread_find();
        self.compose_desk_jobs();
        true
    }

    pub(super) fn read_older_session_thread(&mut self, payload: ThreadOlderPayload) -> bool {
        let Some(open) = self
            .session_thread
            .open
            .as_mut()
            .filter(|open| open.generation == payload.generation)
        else {
            return false;
        };
        let Some(before) = open.oldest().filter(|start| !start.at_start()).cloned() else {
            return false;
        };
        if open.reading_older {
            return false;
        }
        let Some(reference) = open.reference.clone() else {
            return false;
        };
        open.reading_older = true;
        let (generation, epoch, device) = (open.generation, open.epoch, open.device.clone());
        self.set_session_thread(|thread| thread.older = ThreadOlder::Loading);
        self.spawn_thread_read(
            (generation, epoch),
            &device,
            &reference,
            ThreadRead::Before(before),
            ReadKind::Older,
        );
        true
    }

    /// Reads the page after the newest kept one of a detached thread; one
    /// that reaches the record's end makes the thread live again.
    pub(super) fn read_newer_session_thread(&mut self, payload: ThreadOlderPayload) -> bool {
        let Some(open) = self
            .session_thread
            .open
            .as_mut()
            .filter(|open| open.generation == payload.generation && open.detached)
        else {
            return false;
        };
        let (Some(reference), Some(from)) = (open.reference.clone(), open.tail_start.clone())
        else {
            return false;
        };
        if open.reading {
            return false;
        }
        open.reading = true;
        let (generation, epoch, device) = (open.generation, open.epoch, open.device.clone());
        self.set_session_thread(|thread| thread.newer = ThreadOlder::Loading);
        self.spawn_thread_read(
            (generation, epoch),
            &device,
            &reference,
            ThreadRead::From(from),
            ReadKind::Newer,
        );
        true
    }

    /// Reopens a detached thread at the newest page, as an open reads it.
    pub(super) fn read_latest_session_thread(&mut self, payload: ThreadOlderPayload) -> bool {
        let Some(open) = self
            .session_thread
            .open
            .as_mut()
            .filter(|open| open.generation == payload.generation && open.detached)
        else {
            return false;
        };
        let _ = open;
        self.reopen_session_thread()
    }

    /// Reads the thread again from its newest page, live, as an open reads
    /// it; the pages it holds stay drawn until that page arrives.
    fn reopen_session_thread(&mut self) -> bool {
        let Some(open) = self.session_thread.open.as_mut() else {
            return false;
        };
        open.rearrange();
        open.tail_start = None;
        open.tail_end = None;
        open.starts.clear();
        let changed = self.set_session_thread(|thread| {
            thread.detached = false;
            thread.newer = ThreadOlder::Idle;
            thread.older = ThreadOlder::Idle;
            thread.tail = None;
        });
        self.read_session_thread();
        changed
    }

    /// Follows the open thread's pane in an engine session read of `device`:
    /// whether it still runs the session, and whether its agent's state
    /// moved, which reads the record again.
    pub(super) fn follow_session_thread(
        &mut self,
        device: &str,
        payload: &SessionSnapshotPayload,
    ) -> bool {
        // The session the pane's sleep keeps, while its agent sleeps.
        let kept = self
            .session_thread
            .open
            .as_ref()
            .filter(|open| open.device == device)
            .and_then(|open| self.sleeping_thread(&open.pane_id))
            .map(|(_, reference)| reference);
        let Some(open) = self
            .session_thread
            .open
            .as_mut()
            .filter(|open| open.device == device)
        else {
            return false;
        };
        let observed = self.delivery_observations.get(&open.pane_id);
        // A thread opened while its agent slept took no terminal: the agent
        // that wakes in the pane on the same session is the one it was
        // opened for, and its terminal and reference are taken up.
        if open.raw_pane.is_empty()
            && open.terminal_id.is_none()
            && let Some(observation) = observed
            && let (Some(woken), Some(reference)) = (&observation.thread, &open.reference)
            && woken.same_session(reference)
        {
            open.raw_pane.clone_from(&observation.raw_pane_id);
            open.terminal_id.clone_from(&observation.terminal_id);
            open.reference = Some(woken.clone());
        }
        let same_terminal = observed.is_some_and(|observation| {
            observation.terminal_id == open.terminal_id && observation.raw_pane_id == open.raw_pane
        });
        // The session's conversation went on in its agent's background, or
        // came back from it: the same thread, read from where it is now.
        let mut went_on = false;
        if same_terminal
            && let Some(now) = observed.and_then(|observation| observation.thread.as_ref())
            && let Some(reference) = open.reference.as_mut()
            && reference.same_session(now)
            && reference.continued_in != now.continued_in
        {
            reference.continued_in.clone_from(&now.continued_in);
            went_on = true;
        }
        let mut adopted = false;
        if same_terminal
            && open.reference.is_none()
            && let Some(reference) = observed.and_then(|observation| observation.thread.clone())
        {
            open.reference = Some(reference);
            adopted = true;
        }
        let pane = match observed {
            Some(observation)
                if same_terminal
                    && observation.thread.is_some()
                    && observation.thread == open.reference =>
            {
                ThreadPane::Same
            }
            // A terminal whose agent has not reported a session yet is
            // still the one the thread was opened for.
            Some(observation)
                if same_terminal && observation.thread.is_none() && open.reference.is_none() =>
            {
                ThreadPane::Same
            }
            Some(_) => ThreadPane::Changed,
            // Asleep on the session the thread reads: still the same pane.
            None if kept.as_ref().is_some_and(|kept| {
                open.reference
                    .as_ref()
                    .is_some_and(|reference| reference.same_session(kept))
            }) =>
            {
                ThreadPane::Same
            }
            None if payload
                .panes
                .iter()
                .any(|pane| pane.pane_id == open.raw_pane) =>
            {
                ThreadPane::Changed
            }
            None => ThreadPane::Gone,
        };
        let mut moved = false;
        if pane == ThreadPane::Same
            && let Some(observation) = observed
            && (observation.status != open.status
                || observation.state_change_seq != open.state_change_seq)
        {
            open.status.clone_from(&observation.status);
            open.state_change_seq = observation.state_change_seq;
            moved = true;
        }
        let mut changed = self.set_session_thread(|thread| {
            thread.pane = pane;
            if adopted {
                thread.state = ThreadState::Loading;
                thread.failure = None;
            }
        });
        if went_on {
            // A find's hits name pages of the file it left.
            let find = self
                .session_thread
                .open
                .as_mut()
                .and_then(|open| open.find.as_mut())
                .map(find::ThreadFind::record_changed);
            changed |= self.reopen_session_thread();
            changed |= find.is_some_and(|()| self.publish_thread_find());
        } else if adopted || moved {
            changed |= self.read_session_thread();
        }
        changed
    }

    /// Retries a read that could not reach the node and, while a screen is
    /// attached and the thread is drawn for the pane it was opened for,
    /// looks once a second at whether its session file moved, in every agent
    /// state: the file, not the state, says a turn's last lines were written.
    /// With no screen attached the thread rests; a screen attaching takes one
    /// look at once (`session_thread_screen_attached`).
    pub(super) fn tick_session_thread(&mut self, now_unix_ms: u64) -> bool {
        let Some(open) = self.session_thread.open.as_mut() else {
            return false;
        };
        let mut changed = false;
        if open.retry_at_ms.is_some_and(|at| at <= now_unix_ms) {
            open.retry_at_ms = None;
            changed |= self.read_session_thread();
        }
        let Some(open) = self.session_thread.open.as_mut() else {
            return changed;
        };
        let ready = self.snapshot.session_thread.as_ref().is_some_and(|thread| {
            thread.state == ThreadState::Ready && thread.pane == ThreadPane::Same
        });
        if !self.ui_attached
            || !ready
            || open.detached
            || open.checking
            || open.reading
            || open.retry_at_ms.is_some()
            || open.next_check_ms > now_unix_ms
        {
            return changed;
        }
        let Some(reference) = open.reference.clone() else {
            return changed;
        };
        // Ready with no page drawn is waiting for the first record: the read
        // itself is the look, answering with the page, the same wait, or the
        // refusal the screen says.
        if !open.drew_page {
            open.next_check_ms = now_unix_ms + ACTIVITY_EVERY_MS;
            return self.read_session_thread() || changed;
        }
        open.checking = true;
        open.next_check_ms = now_unix_ms + ACTIVITY_EVERY_MS;
        let (generation, device) = (open.generation, open.device.clone());
        let link = self.linked_node(&device).map(|(_, link)| link);
        let request = reference.activity();
        // `ACTIVITY_TIMEOUT` bounds this caller's wait, not the node's file
        // work, which keeps its call's place until it ends.
        let check = move || -> Result<SessionActivity, (ReadFailure, String)> {
            let link = link.map_err(|_| (ReadFailure::Unreachable, "node_unlinked".to_owned()))?;
            crate::node_access::call_as(
                link.as_ref(),
                Call::SessionActivity { request },
                ACTIVITY_TIMEOUT,
            )
            .map_err(|error| {
                // No answer in time is not a lost node: the look waits like a
                // refusal and the thread stays lit. Only an unlinked node dims.
                let failure = match error {
                    crate::node_access::LinkError::Unknown(_) => ReadFailure::Refused,
                    _ => ReadFailure::of(&error),
                };
                (failure, error.to_string())
            })
        };
        let Some(context) = self.worker_context.clone() else {
            return self.ingest_thread_activity(generation, check()) || changed;
        };
        let spawned = thread::Builder::new()
            .name("hide-thread-activity".to_owned())
            .spawn(move || {
                let activity = check();
                apply_in(&context, move |runtime| {
                    runtime.ingest_thread_activity(generation, activity)
                });
            });
        if spawned.is_err()
            && let Some(open) = self.session_thread.open.as_mut()
        {
            open.checking = false;
        }
        changed
    }

    /// A screen attached after none was: the open thread looks at its file
    /// on the next tick rather than a second later, so what was written
    /// while it rested shows at once.
    pub(super) fn session_thread_screen_attached(&mut self) {
        if let Some(open) = self.session_thread.open.as_mut() {
            open.next_check_ms = 0;
        }
    }

    pub(super) fn send_session_thread_input(&mut self, payload: ThreadInputPayload) -> bool {
        self.send_session_thread_input_answered(payload, None)
    }

    pub(crate) fn send_session_thread_input_answered(
        &mut self,
        payload: ThreadInputPayload,
        reply: Option<ThreadInputReply>,
    ) -> bool {
        if !ingress::valid_request_id(&payload.request_id) {
            if let Some(reply) = reply {
                reply(Err("invalid_request"));
            }
            return false;
        }
        // The operator's own words show where the session writes them: a
        // thread a find moved off the record's end goes back to it.
        if self
            .session_thread
            .open
            .as_ref()
            .is_some_and(|open| open.detached && open.generation == payload.generation)
        {
            self.reopen_session_thread();
        }
        self.type_into_thread(payload, None, reply)
    }

    /// Changes the model or the effort of the session the thread shows the
    /// way its agent does in its terminal: the line its definition's
    /// `[switch]` names, typed through the thread's input and answered on
    /// the same input state, but as a letter is typed: only while the agent
    /// is at rest, asks nothing and holds no unsent words, so its Enter never
    /// answers a question or sends someone's draft. Refused otherwise, with
    /// the reason, and nothing is typed.
    /// Once typed, the session's choice is what the line made it, kept on
    /// its pane's launch record when one describes the agent (a restart
    /// starts it so), else beside it by session.
    pub(super) fn switch_session_thread(&mut self, payload: ThreadSwitchPayload) -> bool {
        self.switch_session_thread_answered(payload, None)
    }

    pub(crate) fn switch_session_thread_answered(
        &mut self,
        payload: ThreadSwitchPayload,
        reply: Option<ThreadInputReply>,
    ) -> bool {
        use hide_agent_adapter::definition::SwitchTo;
        if !ingress::valid_request_id(&payload.request_id) {
            if let Some(reply) = reply {
                reply(Err("invalid_request"));
            }
            return false;
        }
        let to = match (payload.model.as_deref(), payload.effort.as_deref()) {
            (Some(model), None) => SwitchTo::Model(model),
            (None, Some(effort)) => SwitchTo::Effort(effort),
            _ => {
                return self.settle_thread_input_answered(
                    &payload.request_id,
                    Err("invalid_request"),
                    reply,
                );
            }
        };
        if self.session_thread.open.as_ref().is_none_or(|open| {
            open.generation != payload.generation || open.pane_id != payload.pane_id
        }) {
            return self.settle_thread_input_answered(&payload.request_id, Err("closed"), reply);
        }
        let Some(observation) = self.delivery_observations.get(&payload.pane_id) else {
            return self.settle_thread_input_answered(
                &payload.request_id,
                Err("switch_unsupported"),
                reply,
            );
        };
        // The line ends with Enter, which answers whatever the agent shows: a
        // question on screen (a permission's Enter allows it) or a turn under
        // way refuses it here, as the doorbell holds a letter
        // (`doorbell::takes_keys`); the engine's letter rule is the last
        // door for a state that moves after this read. Words in the input
        // that were never sent are someone's: the line would follow them
        // and send them with it (`Hold::Draft`).
        let busy = match crate::agent_state::agent_turn::keys_refused(&observation.status, true) {
            Some(crate::agent_state::agent_turn::KeysRefused::Prompt) => Some("agent_asking"),
            Some(crate::agent_state::agent_turn::KeysRefused::Working) => Some("agent_busy"),
            None if observation.unsent_draft() => Some("draft"),
            None => None,
        };
        if let Some(reason) = busy {
            return self.settle_thread_input_answered(&payload.request_id, Err(reason), reply);
        }
        let switch = hide_agent_adapter::definition::find(
            hide_agent_adapter::definition::builtins(),
            hide_agent_adapter::runtime_kind(&observation.actor.kind),
        )
        .map(|definition| &definition.switch);
        let Some(switch) = switch else {
            return self.settle_thread_input_answered(
                &payload.request_id,
                Err("switch_unsupported"),
                reply,
            );
        };
        // The line may name the model the agent wrote down (Grok's effort
        // line), so it is made from the choice the thread shows.
        let now = self.session_choice(&payload.pane_id);
        let line = match switch.line(to, &now) {
            Ok(line) => line,
            Err(reason) => {
                return self.settle_thread_input_answered(&payload.request_id, Err(reason), reply);
            }
        };
        let recorded = self
            .session_thread
            .open
            .as_ref()
            .filter(|open| open.pane_id == payload.pane_id)
            .map(|open| open.recorded.names())
            .unwrap_or_default();
        let after = Switched {
            kept: switch.after(to, &self.typed_choice(&payload.pane_id)),
            runs: switch.after(to, &recorded),
        };
        self.type_into_thread(
            ThreadInputPayload {
                generation: payload.generation,
                pane_id: payload.pane_id,
                request_id: payload.request_id,
                text: line,
                paths: Vec::new(),
                bytes: 0,
                leftover: false,
            },
            Some(after),
            reply,
        )
    }

    /// The model and effort Hide gave the session in `pane_id`: the last a
    /// session input changed, else its start's. Only this is kept for a
    /// restart, never what the agent wrote down.
    fn typed_choice(&self, pane_id: &str) -> hide_agent_adapter::LaunchChoice {
        self.reported_session(pane_id)
            .and_then(|session| self.session_thread.switched.get(session))
            .map(|(_, choice)| choice.clone())
            .or_else(|| {
                self.agent_rows()
                    .find(|row| row.pane_id == pane_id)
                    .map(|row| self.launch_choice_of(row))
            })
            .unwrap_or_default()
    }

    /// What the open thread's records say the session in `pane_id` runs
    /// with, if that thread is open on it.
    fn recorded_choice(&self, pane_id: &str) -> Option<&SessionChoice> {
        self.session_thread
            .open
            .as_ref()
            .filter(|open| open.pane_id == pane_id)
            .map(|open| &open.recorded)
    }

    /// The model and effort the session in `pane_id` runs with as Hide knows
    /// them, for a switch line that names them: what Hide gave it
    /// ([`Self::typed_choice`]), and for a field Hide gave none, the name the
    /// agent last wrote down while its thread is open, proven or not.
    fn session_choice(&self, pane_id: &str) -> hide_agent_adapter::LaunchChoice {
        let typed = self.typed_choice(pane_id);
        let recorded = self
            .recorded_choice(pane_id)
            .map(SessionChoice::names)
            .unwrap_or_default();
        hide_agent_adapter::LaunchChoice {
            model: typed.model.or(recorded.model),
            effort: typed.effort.or(recorded.effort),
        }
    }

    /// The model and effort the session's bar shows, each with where it came
    /// from ([`ThreadChoice::of`]): what Hide gave it over what its records
    /// say.
    fn shown_choice(&self, pane_id: &str) -> ThreadChoice {
        ThreadChoice::of(&self.typed_choice(pane_id), self.recorded_choice(pane_id))
    }

    /// Takes what a newest or forward page says of the session's model and
    /// effort, logs once each field its agent's records should name and left
    /// unread (the bar then shows the default alone), and shows the
    /// session's choice again when the page moved it.
    fn note_recorded_choice(&mut self, page: &PageChoice) -> bool {
        let Some(open) = self.session_thread.open.as_mut() else {
            return false;
        };
        let Some(agent) = open.reference.as_ref().map(|reference| reference.agent) else {
            return false;
        };
        let taken = open.recorded.take(agent, page);
        for (field, reason) in taken.unread {
            if open.unread.insert((field, reason)) {
                crate::diagnostic!(serde_json::json!({
                    "kind": "session_thread.choice_unread", "agent": agent.as_str(),
                    "field": field.as_str(), "reason": reason.as_str(),
                    "pane_id": open.pane_id, "generation": open.generation,
                }));
            }
        }
        if !taken.moved {
            return false;
        }
        let pane_id = open.pane_id.clone();
        let shown = self.shown_choice(&pane_id);
        self.set_session_thread(|thread| thread.choice = shown)
    }

    /// The session the agent in `pane_id` reports, as the thread reads it.
    fn reported_session(&self, pane_id: &str) -> Option<&String> {
        self.delivery_observations
            .get(pane_id)
            .and_then(|observation| observation.actor.session.as_ref())
    }

    /// Keeps `choice` as the session's in `pane_id` once its line was typed.
    fn keep_session_choice(&mut self, pane_id: &str, choice: &hide_agent_adapter::LaunchChoice) {
        let session = self.reported_session(pane_id).cloned();
        let row = self
            .agent_rows()
            .find(|row| row.pane_id == pane_id)
            .cloned();
        if row.is_some_and(|row| self.keep_launch_choice(&row, choice)) {
            if let Some(session) = &session {
                self.session_thread.switched.remove(session);
            }
        } else if let Some(session) = session {
            let work = &mut self.session_thread;
            if !work.switched.contains_key(&session) && work.switched.len() >= SWITCHED_SESSIONS {
                let oldest = work
                    .switched
                    .iter()
                    .min_by_key(|(_, (at, _))| *at)
                    .map(|(session, _)| session.clone());
                if let Some(oldest) = oldest {
                    work.switched.remove(&oldest);
                }
            }
            work.switches += 1;
            work.switched
                .insert(session, (work.switches, choice.clone()));
        }
    }

    /// Types the payload's text (with the files at its paths before it) into
    /// the thread's pane through the one operator write, answered on the
    /// thread's input state by its request id; `choice` is what a switch line
    /// makes the session's model and effort once it is typed.
    fn type_into_thread(
        &mut self,
        payload: ThreadInputPayload,
        choice: Option<Switched>,
        reply: Option<ThreadInputReply>,
    ) -> bool {
        let Some(open) = self.session_thread.open.as_ref().filter(|open| {
            open.generation == payload.generation && open.pane_id == payload.pane_id
        }) else {
            crate::diagnostic!(serde_json::json!({
                "kind": "session_thread.input_stale", "pane_id": payload.pane_id,
                "generation": payload.generation,
            }));
            // The screen keeps its words until an answer names them; a
            // closed thread keeps its section, so there is always one to
            // answer on.
            return self.settle_thread_input_answered(&payload.request_id, Err("closed"), reply);
        };
        let left = payload.leftover;
        let refusal = crate::operator_input::problem(&payload.text, payload.paths.len())
            .or((left && (choice.is_some() || !payload.paths.is_empty()))
                .then_some("invalid_request"))
            .or(self.thread_input_target(open.generation).err())
            .or(open.inputting.then_some("in_flight"));
        if let Some(reason) = refusal {
            return self.settle_thread_input_answered(&payload.request_id, Err(reason), reply);
        }
        // The operator's words wait for an agent at work, behind words that
        // wait already (PRD desk-queue D-01); a switch line is refused there
        // instead (`switch_session_thread`).
        if choice.is_none()
            && !left
            && self.input_route(&payload.pane_id) == crate::input_queue::Route::Queue
        {
            let queued = self.queue_input(
                &payload.pane_id,
                payload.text,
                payload.paths,
                payload.bytes,
                payload.request_id.clone(),
            );
            return match queued {
                Ok(_) => {
                    if let Some(reply) = reply {
                        reply(Ok(ThreadInputState::Queued));
                    }
                    self.settle_thread_queued(&payload.request_id)
                }
                Err(reason) => {
                    self.settle_thread_input_answered(&payload.request_id, Err(reason), reply)
                }
            };
        }
        let device = open.device.clone();
        let raw_pane = open.raw_pane.clone();
        let generation = open.generation;
        // The composer the words are read against before they are typed
        // (`operator_input::Typed::Words`), where Hide trusts its read; a
        // pane with none, or a version not yet checked, takes the words as
        // it did.
        let agent = self.composer_kind(&payload.pane_id);
        let Some(engine) = self
            .delivery_engine(&device)
            .map(crate::engine::EngineHandle::new)
        else {
            let reason = if device == self.node.as_str() {
                "unavailable"
            } else {
                "device_unreachable"
            };
            return self.settle_thread_input_answered(&payload.request_id, Err(reason), reply);
        };
        let attach = self.input_attach(&device);
        let terminals: Arc<dyn hide_node_link::terminal::TerminalRoutes> =
            Arc::clone(&self.terminals);
        let gate = Arc::clone(&self.input_gate);
        if let Some(open) = self.session_thread.open.as_mut() {
            open.inputting = true;
        }
        // Before the write, so the doorbell cannot judge the pane clean while
        // the words are landing; a refused write only holds the pane. A
        // switch line is typed as a letter, which the holder keeps in line
        // with any other, and a refused one must not leave a draft behind
        // that refuses the next switch.
        if choice.is_none() {
            self.note_delivery_key_at(&payload.pane_id, unix_milliseconds());
        }
        // Before the write too, so the turn the words begin is never read
        // before the core knows it is the operator's (`Turns::typing`).
        if choice.is_none() {
            self.turns.typing(&payload.pane_id);
        }
        let command = choice.is_some();
        let request_id = payload.request_id.clone();
        self.set_session_thread(|thread| {
            thread.input = Some(ThreadInputSnapshot {
                request_id: request_id.clone(),
                state: ThreadInputState::Sending,
                reason: None,
            });
        });
        let core_pane = payload.pane_id.clone();
        let pane = payload.pane_id.clone();
        let write = move |still: &dyn Fn() -> Result<(), &'static str>| -> Written {
            let text = attach
                .words(&payload.text, &payload.paths, &payload.request_id)
                .map_err(crate::operator_input::Unwritten::Unready)?;
            // The pane may have moved on while the words waited for
            // staging, their permit or the pane's admission: the write
            // asks once more, last.
            crate::operator_input::write(
                terminals.as_ref(),
                &gate,
                &core_pane,
                &raw_pane,
                if left {
                    crate::operator_input::Typed::Left {
                        words: &text,
                        agent: &agent,
                    }
                } else if command {
                    crate::operator_input::Typed::AtRest {
                        text: &text,
                        agent: &agent,
                        clear: &|| Ok(crate::engine::Clear::by_operator()),
                    }
                } else {
                    crate::operator_input::Typed::Words {
                        text: &text,
                        agent: &agent,
                    }
                },
                &|| still().map(|()| engine.clone()),
            )
        };
        let Some(context) = self.worker_context.clone() else {
            // Nothing moves between here and the write without a worker.
            let sent = write(&|| Ok(()));
            if let Some(reply) = reply {
                reply(answer_of(&sent));
            }
            return self.ingest_thread_written(
                &pane,
                generation,
                &request_id,
                sent,
                choice.as_ref(),
            );
        };
        let spawned = thread::Builder::new()
            .name("hide-thread-input".to_owned())
            .spawn({
                let request_id = request_id.clone();
                let reply = reply.clone();
                move || {
                    let still = || {
                        let runtime = context.runtime.upgrade().ok_or("closed")?;
                        let runtime = lock(&runtime);
                        runtime.thread_input_target(generation)
                    };
                    let sent = write(&still);
                    if let Some(reply) = reply {
                        reply(answer_of(&sent));
                    }
                    apply_in(&context, move |runtime| {
                        runtime.ingest_thread_written(
                            &pane,
                            generation,
                            &request_id,
                            sent,
                            choice.as_ref(),
                        )
                    });
                }
            });
        if spawned.is_err() {
            if let Some(reply) = reply {
                reply(Err("unavailable"));
            }
            return self.ingest_thread_input(generation, &request_id, Err("unavailable"), None);
        }
        true
    }

    /// A thread input's write came back: the words the terminal's input was
    /// read to hold at it go to the strip above the box (`runtime/leftover.rs`),
    /// a refusal for them saying so, and an input typed lets the strip go;
    /// then the answer, as every input's.
    fn ingest_thread_written(
        &mut self,
        pane: &str,
        generation: u64,
        request_id: &str,
        written: Written,
        choice: Option<&Switched>,
    ) -> bool {
        use crate::operator_input::{LEFT_GONE, Unwritten};
        let strip = match &written {
            Ok(()) | Err(Unwritten::Unready(LEFT_GONE)) => self.note_leftover(pane, None, false),
            Err(Unwritten::Holds(words)) => self.note_leftover(pane, Some(words.clone()), true),
            Err(_) => false,
        };
        let sent = written.map_err(|unwritten| unwritten.reason());
        self.ingest_thread_input(generation, request_id, sent, choice) | strip
    }

    /// Reads the live page: the newest page first, then forward from where
    /// the live page begins. A read already out is owed one more.
    fn read_session_thread(&mut self) -> bool {
        let Some(open) = self.session_thread.open.as_mut() else {
            return false;
        };
        let Some(reference) = open.reference.clone() else {
            return false;
        };
        // A detached thread reads newer only when the screen asks.
        if open.detached {
            return false;
        }
        if open.reading {
            open.owed = true;
            return false;
        }
        open.reading = true;
        open.owed = false;
        let read = match &open.tail_start {
            None => ThreadRead::Newest,
            Some(start) => ThreadRead::From(start.clone()),
        };
        let (generation, epoch, device) = (open.generation, open.epoch, open.device.clone());
        self.spawn_thread_read(
            (generation, epoch),
            &device,
            &reference,
            read,
            ReadKind::Live,
        );
        false
    }

    fn spawn_thread_read(
        &mut self,
        (generation, epoch): (u64, u64),
        device: &str,
        reference: &ThreadReference,
        read: ThreadRead,
        kind: ReadKind,
    ) {
        let request = reference.request(read);
        let link = self.linked_node(device).map(|(_, link)| link);
        // A forward read continues the pages already held, whose spawns its
        // output may name; the newest and an older page stand alone.
        let earlier = match (kind, &self.snapshot.session_thread_history) {
            (ReadKind::Live | ReadKind::Newer, Some(history)) => merged_parts(&history.pages),
            _ => BTreeMap::new(),
        };
        let later: Vec<_> = if matches!(kind, ReadKind::Older) {
            self.snapshot
                .session_thread_history
                .iter()
                .flat_map(|history| &history.pages)
                .chain(
                    self.snapshot
                        .session_thread
                        .iter()
                        .filter_map(|thread| thread.tail.as_ref()),
                )
                .cloned()
                .collect()
        } else {
            Vec::new()
        };
        let ledger = self.delivery_state().ok();
        let node = self.node.as_str().to_owned();
        let session = reference.session().to_owned();
        let device = device.to_owned();
        let read = move || -> Result<ReadPage, ReadFailure> {
            let link = link.map_err(|_| ReadFailure::Unreachable)?;
            crate::node_access::call_as::<ThreadPage>(
                link.as_ref(),
                Call::SessionThread { request },
                READ_TIMEOUT,
            )
            .map(|page| {
                ReadPage::of(
                    page,
                    &earlier,
                    &later,
                    ledger.as_deref(),
                    &node,
                    (&device, &session),
                )
            })
            .map_err(|error| {
                let failure = ReadFailure::of(&error);
                if matches!(
                    failure,
                    ReadFailure::NotWritten | ReadFailure::NoRecord | ReadFailure::Refused
                ) {
                    crate::diagnostic!(serde_json::json!({
                        "kind": "session_thread.read_refused", "generation": generation,
                        "error": error.to_string(),
                    }));
                }
                failure
            })
        };
        let Some(context) = self.worker_context.clone() else {
            let answer = read();
            self.ingest_thread_page((generation, epoch), kind, answer);
            return;
        };
        let spawned = thread::Builder::new()
            .name("hide-session-thread".to_owned())
            .spawn(move || {
                let answer = read();
                apply_in(&context, move |runtime| {
                    runtime.ingest_thread_page((generation, epoch), kind, answer)
                });
            });
        if spawned.is_err() {
            crate::diagnostic!(serde_json::json!({"kind": "session_thread.worker_failed"}));
            // No answer will come: the next move or look may read again.
            if let Some(open) = self
                .session_thread
                .open
                .as_mut()
                .filter(|open| open.generation == generation && open.epoch == epoch)
            {
                match kind {
                    ReadKind::Live | ReadKind::Newer => open.reading = false,
                    ReadKind::Older | ReadKind::Jump(_) => open.reading_older = false,
                }
            }
            // A jump that cannot be read leaves the thread on its newest page.
            if matches!(kind, ReadKind::Jump(_)) {
                self.reopen_session_thread();
            }
        }
    }

    fn ingest_thread_page(
        &mut self,
        (generation, epoch): (u64, u64),
        kind: ReadKind,
        answer: Result<ReadPage, ReadFailure>,
    ) -> bool {
        // A page asked for under an earlier arrangement of the kept pages
        // (before a find's jump or a return to the newest) borders none of
        // the pages kept now.
        let Some(open) = self
            .session_thread
            .open
            .as_mut()
            .filter(|open| open.generation == generation && open.epoch == epoch)
        else {
            return false;
        };
        match kind {
            ReadKind::Live | ReadKind::Newer => open.reading = false,
            ReadKind::Older | ReadKind::Jump(_) => open.reading_older = false,
        }
        // Whether the thread shows a page it read, which a refusal leaves as
        // it is, rather than the empty one a session not written yet stands
        // in.
        let drawn = open.drew_page;
        if matches!(kind, ReadKind::Live) {
            match &answer {
                Ok(_) => open.drew_page = true,
                Err(ReadFailure::Unreachable) => {
                    open.retry_at_ms = Some(unix_milliseconds() + UNREACHABLE_RETRY_MS);
                }
                Err(ReadFailure::Busy) => {
                    open.retry_at_ms = Some(unix_milliseconds() + BUSY_RETRY_MS);
                }
                Err(_) => {}
            }
        }
        let first_page = open.tail_start.is_none();
        let answer = answer.map(|mut page| {
            self.name_thread_bots(&mut page.snapshot.sessions);
            page
        });
        let changed = match (answer, kind) {
            (Ok(page), ReadKind::Older) => self.prepend_thread_page(page),
            (Ok(page), ReadKind::Jump(forward)) => self.take_jumped_thread_page(page, forward),
            (Ok(page), ReadKind::Newer) => {
                self.note_recorded_choice(&page.choice) | self.take_newer_thread_page(page)
            }
            (Err(ReadFailure::Stale), ReadKind::Newer | ReadKind::Jump(_)) => {
                self.reattach_stale_thread()
            }
            (Err(failure), ReadKind::Newer) => self.set_session_thread(|thread| {
                thread.newer = ThreadOlder::Failed;
                if failure == ReadFailure::Unreachable {
                    thread.connected = false;
                }
            }),
            // The hit's page could not be read: the thread goes back to the
            // record's end rather than stay off it with nothing to show.
            (Err(failure), ReadKind::Jump(_)) => {
                crate::diagnostic!(serde_json::json!({
                    "kind": "session_thread.find_jump_failed", "generation": generation,
                    "failure": format!("{failure:?}"),
                }));
                self.reopen_session_thread()
                    | self.set_session_thread(|thread| {
                        if failure == ReadFailure::Unreachable {
                            thread.connected = false;
                        }
                    })
            }
            (Ok(page), ReadKind::Live) if first_page => {
                self.note_recorded_choice(&page.choice) | self.take_newest_thread_page(page)
            }
            (Ok(page), ReadKind::Live) => {
                self.note_recorded_choice(&page.choice) | self.take_live_thread_page(page)
            }
            (Err(failure), ReadKind::Older) => self.set_session_thread(|thread| {
                thread.older = ThreadOlder::Failed;
                if failure == ReadFailure::Unreachable {
                    thread.connected = false;
                }
            }),
            (Err(ReadFailure::Unreachable), ReadKind::Live) => {
                self.set_session_thread(|thread| thread.connected = false)
            }
            (Err(ReadFailure::Busy), ReadKind::Live) => false,
            (Err(ReadFailure::Stale), ReadKind::Live) => self.reattach_stale_thread(),
            // The session the pane still runs has not written its record
            // yet: its conversation is empty until it does, and the thread
            // reads again each second until a page or a refusal answers
            // (`tick_session_thread`). The phone's conversation reads the
            // same answer the same way (`hided/src/mobile/phone.rs`).
            (Err(ReadFailure::NotWritten), ReadKind::Live)
                if !drawn
                    && self
                        .snapshot
                        .session_thread
                        .as_ref()
                        .is_some_and(|thread| thread.pane == ThreadPane::Same) =>
            {
                self.set_session_thread(|thread| {
                    thread.connected = true;
                    thread.state = ThreadState::Ready;
                    thread.failure = None;
                })
            }
            (Err(failure), ReadKind::Live) => {
                let failure = if matches!(failure, ReadFailure::NoRecord | ReadFailure::NotWritten)
                {
                    ThreadFailure::NoRecord
                } else {
                    ThreadFailure::Refused
                };
                // A thread already drawn keeps what it read; the refusal is
                // in the diagnostic log.
                self.set_session_thread(|thread| {
                    thread.connected = true;
                    if !drawn {
                        thread.state = ThreadState::Failed;
                        thread.failure = Some(failure);
                    }
                })
            }
        };
        let owed = self
            .session_thread
            .open
            .as_ref()
            .is_some_and(|open| open.owed && open.retry_at_ms.is_none());
        if owed {
            self.read_session_thread();
        }
        changed
    }

    fn take_newest_thread_page(&mut self, page: ReadPage) -> bool {
        let Some(open) = self.session_thread.open.as_mut() else {
            return false;
        };
        let has_older = !page.start.at_start();
        open.tail_start = Some(page.end.clone());
        open.tail_end = Some(page.end.clone());
        open.starts.clear();
        // A newest page with nothing in it is kept only when pages come
        // before it: the older read starts where it does.
        let mut pages = Vec::new();
        if has_older || !page.snapshot.updates.is_empty() {
            open.starts.push(Kept::back(page.start));
            pages.push(Arc::new(page.snapshot));
        }
        self.set_session_thread_history(pages)
            | self.set_session_thread(|thread| {
                thread.state = ThreadState::Ready;
                thread.failure = None;
                thread.connected = true;
                thread.has_older = has_older;
                thread.tail = None;
            })
    }

    fn take_live_thread_page(&mut self, page: ReadPage) -> bool {
        let Some(open) = self.session_thread.open.as_mut() else {
            return false;
        };
        if !page.more && open.tail_end.as_ref() == Some(&page.end) {
            return self.set_session_thread(|thread| thread.connected = true);
        }
        let snapshot = Arc::new(page.snapshot);
        if !page.more {
            open.tail_end = Some(page.end);
            return self.set_session_thread(|thread| {
                thread.connected = true;
                thread.tail = Some(snapshot);
            });
        }
        // The live page filled: it is kept whole and the next one starts
        // where it ended.
        open.tail_start = Some(page.end.clone());
        open.tail_end = Some(page.end);
        open.starts.push(Kept::ahead(page.start));
        open.owed = true;
        let mut pages = self
            .snapshot
            .session_thread_history
            .as_ref()
            .map(|history| history.pages.clone())
            .unwrap_or_default();
        pages.push(snapshot);
        let dropped = pages.len().saturating_sub(HISTORY_PAGES);
        pages.drain(..dropped);
        open.starts.drain(..dropped);
        let has_older = open.oldest().is_some_and(|start| !start.at_start());
        self.set_session_thread_history(pages)
            | self.set_session_thread(|thread| {
                thread.connected = true;
                thread.tail = None;
                thread.has_older = has_older;
            })
    }

    fn prepend_thread_page(&mut self, page: ReadPage) -> bool {
        let Some(open) = self.session_thread.open.as_mut() else {
            return false;
        };
        // Only the page that ends where the oldest kept one begins joins them.
        if open.oldest() != Some(&page.end) {
            return self.set_session_thread(|thread| thread.older = ThreadOlder::Idle);
        }
        // Past the kept pages the newest goes: a live thread first lets its
        // live page go and detaches, as a find's jump does, so it holds no
        // more than before and reads newer back from there; a live read still
        // out is dropped with the arrangement it was asked under.
        let mut pages: Vec<_> = self
            .snapshot
            .session_thread_history
            .as_ref()
            .map(|history| history.pages.clone())
            .unwrap_or_default();
        if open.starts.len() >= HISTORY_PAGES {
            if !open.detached {
                open.rearrange();
                open.detached = true;
            }
            let newest = open.starts.pop().expect("a full thread keeps pages").start;
            pages.pop();
            open.tail_start = Some(newest.clone());
            open.tail_end = Some(newest);
        }
        let has_older = !page.start.at_start();
        let detached = open.detached;
        open.starts.insert(0, Kept::back(page.start));
        pages.insert(0, Arc::new(page.snapshot));
        self.set_session_thread_history(pages)
            | self.set_session_thread(|thread| {
                thread.connected = true;
                thread.has_older = has_older;
                thread.older = ThreadOlder::Idle;
                thread.newer = ThreadOlder::Idle;
                if detached {
                    thread.detached = true;
                    thread.tail = None;
                }
            })
    }

    /// A find's hit page that borders no kept page: it is the only page
    /// kept now, and the thread is detached until reading newer reaches the
    /// record's end.
    fn take_jumped_thread_page(&mut self, page: ReadPage, forward: bool) -> bool {
        let Some(open) = self.session_thread.open.as_mut() else {
            return false;
        };
        let has_older = !page.start.at_start();
        // A page read forward to the record's end is the newest: the thread
        // is live again from where it ends.
        let detached = !(forward && !page.more);
        open.detached = detached;
        open.starts = vec![Kept {
            start: page.start,
            forward,
        }];
        open.tail_start = Some(page.end.clone());
        open.tail_end = Some(page.end);
        self.set_session_thread_history(vec![Arc::new(page.snapshot)])
            | self.set_session_thread(|thread| {
                thread.connected = true;
                thread.detached = detached;
                thread.has_older = has_older;
                thread.older = ThreadOlder::Idle;
                thread.newer = ThreadOlder::Idle;
                thread.tail = None;
            })
    }

    /// The page after a detached thread's newest kept one: kept, the oldest
    /// going past the thread's pages; one that reaches the record's end is
    /// the live page again, read on from there as the session writes.
    fn take_newer_thread_page(&mut self, page: ReadPage) -> bool {
        let Some(open) = self.session_thread.open.as_mut() else {
            return false;
        };
        if open.tail_start.as_ref() != Some(&page.start) {
            return self.set_session_thread(|thread| thread.newer = ThreadOlder::Idle);
        }
        if !page.more {
            open.detached = false;
            open.tail_end = Some(page.end);
            let tail = (!page.snapshot.updates.is_empty()).then(|| Arc::new(page.snapshot));
            return self.set_session_thread(|thread| {
                thread.connected = true;
                thread.detached = false;
                thread.newer = ThreadOlder::Idle;
                thread.tail = tail;
            });
        }
        open.tail_start = Some(page.end.clone());
        open.tail_end = Some(page.end);
        open.starts.push(Kept::ahead(page.start));
        let mut pages = self
            .snapshot
            .session_thread_history
            .as_ref()
            .map(|history| history.pages.clone())
            .unwrap_or_default();
        pages.push(Arc::new(page.snapshot));
        let dropped = pages.len().saturating_sub(HISTORY_PAGES);
        pages.drain(..dropped);
        open.starts.drain(..dropped);
        let has_older = open.oldest().is_some_and(|start| !start.at_start());
        self.set_session_thread_history(pages)
            | self.set_session_thread(|thread| {
                thread.connected = true;
                thread.newer = ThreadOlder::Idle;
                thread.has_older = has_older;
            })
    }

    /// The record was replaced under its cursors: the thread starts over
    /// from the newest page, live, and a find's hits, which name the old
    /// record, are dropped.
    fn reattach_stale_thread(&mut self) -> bool {
        let Some(open) = self.session_thread.open.as_mut() else {
            return false;
        };
        open.rearrange();
        open.tail_start = None;
        open.tail_end = None;
        open.starts.clear();
        open.owed = true;
        let find = open.find.as_mut().map(find::ThreadFind::record_changed);
        let changed = self.set_session_thread_history(Vec::new())
            | self.set_session_thread(|thread| {
                thread.tail = None;
                thread.has_older = false;
                thread.detached = false;
                thread.older = ThreadOlder::Idle;
                thread.newer = ThreadOlder::Idle;
            });
        changed | find.is_some_and(|()| self.publish_thread_find())
    }

    /// A look's answer. A failed look takes a read's path: a node that
    /// cannot be asked dims the thread and is asked again by a read 5 s
    /// later, a busy one is looked at again after 500 ms, and a refusal is
    /// logged once per reason and looked at again 5 s later.
    fn ingest_thread_activity(
        &mut self,
        generation: u64,
        answer: Result<SessionActivity, (ReadFailure, String)>,
    ) -> bool {
        let Some(open) = self
            .session_thread
            .open
            .as_mut()
            .filter(|open| open.generation == generation)
        else {
            return false;
        };
        open.checking = false;
        let now = unix_milliseconds();
        match answer {
            Ok(activity) => {
                open.look_failure = None;
                if open.activity.as_ref() == Some(&activity) {
                    return false;
                }
                open.activity = Some(activity);
                self.read_session_thread()
            }
            Err((ReadFailure::Unreachable, _)) => {
                open.retry_at_ms = Some(now + UNREACHABLE_RETRY_MS);
                self.set_session_thread(|thread| thread.connected = false)
            }
            Err((ReadFailure::Busy, _)) => {
                open.next_check_ms = now + BUSY_RETRY_MS;
                false
            }
            Err((_, reason)) => {
                open.next_check_ms = now + REFUSED_LOOK_WAIT_MS;
                if open.look_failure.as_deref() != Some(reason.as_str()) {
                    crate::diagnostic!(serde_json::json!({
                        "kind": "session_thread.look_failed", "generation": generation,
                        "error": reason,
                    }));
                    open.look_failure = Some(reason);
                }
                false
            }
        }
    }

    fn ingest_thread_input(
        &mut self,
        generation: u64,
        request_id: &str,
        sent: Result<(), &'static str>,
        choice: Option<&Switched>,
    ) -> bool {
        let Some(open) = self
            .session_thread
            .open
            .as_mut()
            .filter(|open| open.generation == generation)
        else {
            // The thread closed or another opened while the words were on
            // their way: the answer still reaches the screen by its request
            // id, through whichever thread section stands now, so the box
            // that sent them learns whether they went and is never left
            // waiting.
            return self.settle_thread_input(request_id, sent);
        };
        open.inputting = false;
        let pane_id = open.pane_id.clone();
        if sent.is_ok() {
            self.note_delivery_reply(&pane_id, "thread_input");
            self.record_operator_submit(&pane_id);
            if let Some(choice) = choice {
                self.keep_session_choice(&pane_id, &choice.kept);
                if let Some(open) = self.session_thread.open.as_mut() {
                    open.recorded.switched(&choice.runs);
                }
                let shown = self.shown_choice(&pane_id);
                self.set_session_thread(|thread| thread.choice = shown);
            }
            self.read_session_thread();
        } else if let Err(reason) = sent {
            crate::diagnostic!(serde_json::json!({
                "kind": "session_thread.input_refused", "pane_id": pane_id,
                "request_id": request_id, "reason": reason,
            }));
            if choice.is_none() && reason != crate::operator_input::Unwritten::Uncertain.reason() {
                self.turns.untyped(&pane_id);
            }
        }
        self.settle_thread_input(request_id, sent)
    }

    /// Whether an input for thread `generation` may still reach its pane:
    /// the thread is still open and its pane still runs the session it was
    /// opened for.
    fn thread_input_target(&self, generation: u64) -> Result<(), &'static str> {
        if self
            .session_thread
            .open
            .as_ref()
            .is_none_or(|open| open.generation != generation)
        {
            return Err("closed");
        }
        match self
            .snapshot
            .session_thread
            .as_ref()
            .map_or(ThreadPane::Gone, |thread| thread.pane)
        {
            ThreadPane::Same => Ok(()),
            ThreadPane::Changed => Err("pane_changed"),
            ThreadPane::Gone => Err("pane_gone"),
        }
    }

    /// The last input's answer, carried into the thread section that
    /// replaces this one, so an answer that landed just before a close or an
    /// open is not wiped before the screen reads it; the next input replaces
    /// it. An input still on its way is not carried: it would hold the new
    /// thread's box, and its answer reaches whichever thread stands when it
    /// lands.
    fn last_thread_input(&self) -> Option<ThreadInputSnapshot> {
        self.snapshot
            .session_thread
            .as_ref()
            .and_then(|thread| thread.input.clone())
            .filter(|input| input.state != ThreadInputState::Sending)
    }

    pub(super) fn settle_thread_input(
        &mut self,
        request_id: &str,
        sent: Result<(), &'static str>,
    ) -> bool {
        self.set_session_thread(|thread| {
            thread.input = Some(ThreadInputSnapshot {
                request_id: request_id.to_owned(),
                state: if sent.is_ok() {
                    ThreadInputState::Sent
                } else {
                    ThreadInputState::Refused
                },
                reason: sent.err().map(str::to_owned),
            });
        })
    }

    pub(super) fn settle_thread_input_answered(
        &mut self,
        request_id: &str,
        sent: Result<(), &'static str>,
        reply: Option<ThreadInputReply>,
    ) -> bool {
        if let Some(reply) = reply {
            reply(sent.map(|()| ThreadInputState::Sent));
        }
        self.settle_thread_input(request_id, sent)
    }

    /// The words of `request_id` wait in the pane's line: the box lets them
    /// go as it does sent ones (PRD desk-queue B1).
    pub(super) fn settle_thread_queued(&mut self, request_id: &str) -> bool {
        self.set_session_thread(|thread| {
            thread.input = Some(ThreadInputSnapshot {
                request_id: request_id.to_owned(),
                state: ThreadInputState::Queued,
                reason: None,
            });
        })
    }

    /// The open thread's pane, while one is open on a pane that still runs
    /// its session.
    pub(super) fn session_thread_pane(&self) -> Option<&str> {
        self.session_thread
            .open
            .as_ref()
            .map(|open| open.pane_id.as_str())
    }

    /// Whether the open thread is `generation`'s, on `pane`: an answer to
    /// an older open, or to another pane's, types nothing.
    pub(super) fn session_thread_is(&self, generation: u64, pane: &str) -> bool {
        self.session_thread
            .open
            .as_ref()
            .is_some_and(|open| open.generation == generation && open.pane_id == pane)
    }

    /// Changes the thread section, as a new value so a payload already
    /// handed out keeps the state it was taken at.
    pub(super) fn set_session_thread(
        &mut self,
        change: impl FnOnce(&mut SessionThreadSnapshot),
    ) -> bool {
        let Some(held) = self.snapshot.session_thread.as_ref() else {
            return false;
        };
        let mut next = SessionThreadSnapshot::clone(held);
        change(&mut next);
        if next == **held {
            return false;
        }
        self.snapshot.session_thread = Some(Arc::new(next));
        true
    }

    fn set_session_thread_history(&mut self, pages: Vec<Arc<ThreadPageSnapshot>>) -> bool {
        let generation = self.session_thread.generation;
        if self
            .snapshot
            .session_thread_history
            .as_ref()
            .is_some_and(|history| {
                history.generation == generation
                    && history.pages.len() == pages.len()
                    && history
                        .pages
                        .iter()
                        .zip(&pages)
                        .all(|(held, page)| Arc::ptr_eq(held, page))
            })
        {
            return false;
        }
        self.snapshot.session_thread_history =
            Some(Arc::new(SessionThreadHistorySnapshot { generation, pages }));
        true
    }
}

fn apply_in(context: &RuntimeWorkerContext, change: impl FnOnce(&mut Runtime) -> bool) {
    let Some(runtime) = context.runtime.upgrade() else {
        return;
    };
    let changed = {
        let mut guard = lock(&runtime);
        change(&mut guard)
    };
    drop(runtime);
    if changed {
        context.notifier.notify();
    }
}

/// A page as its read answered it: where it sits in the record, and the
/// screen's copy of it, made on the read's worker and never under the
/// runtime lock.
struct ReadPage {
    start: ThreadCursor,
    end: ThreadCursor,
    more: bool,
    /// What the page says of the session's model and effort.
    choice: PageChoice,
    snapshot: ThreadPageSnapshot,
}

impl ReadPage {
    /// `earlier` holds the parts of the pages before this one, so a spawn
    /// called there takes the agent this page's output names; `ledger`
    /// places the sessions the page names, on the core's node `node`.
    fn of(
        page: ThreadPage,
        earlier: &BTreeMap<String, HideCall>,
        later: &[Arc<ThreadPageSnapshot>],
        ledger: Option<&Ledger>,
        node: &str,
        source: (&str, &str),
    ) -> Self {
        let updates: Vec<Value> = page
            .updates
            .iter()
            .filter_map(|update| serde_json::to_value(update).ok())
            .collect();
        let mut parts = page_parts(&updates, earlier);
        let completions: Vec<_> = later
            .iter()
            .filter(|later| later.record == page.start.incarnation())
            .flat_map(|later| &later.updates)
            .filter_map(|update| {
                let id = update["toolCallId"].as_str()?;
                let part = parts.get_mut(id)?;
                LetterAnswer::of(update)?.recover_reply(id, part)
            })
            .collect();
        let sessions = ledger.map_or_else(BTreeMap::new, |ledger| {
            address_replies(
                updates.iter().chain(&completions),
                &mut parts,
                ledger,
                source,
            );
            page_sessions(&updates, &parts, ledger, node)
        });
        let at = page.start.position();
        let record = page.start.incarnation().to_owned();
        let choice = PageChoice::of(&page);
        Self {
            start: page.start,
            end: page.end,
            more: page.more,
            choice,
            snapshot: ThreadPageSnapshot {
                record,
                start: at,
                updates,
                parts,
                sessions,
            },
        }
    }
}

/// Recover a cut reply from its own retained envelope. The sender's device
/// and native session, original id, retry key and exact written body identify
/// a candidate letter; the original id alone identifies a whole conversation.
/// Match at most one letter id, as retries can reuse a key and body. A result
/// timestamp excludes replies sent after that call finished. An outstanding
/// call can still fail or send elsewhere, so it waits for its result.
pub(crate) fn address_replies<'a>(
    updates: impl IntoIterator<Item = &'a Value>,
    parts: &mut BTreeMap<String, HideCall>,
    ledger: &Ledger,
    (device, session): (&str, &str),
) {
    let ended: BTreeMap<_, _> = updates
        .into_iter()
        .filter_map(|update| {
            let id = update["toolCallId"].as_str()?;
            (update["sessionUpdate"] == "tool_call_update" && update["status"] == "completed")
                .then(|| (id, update["_meta"]["hide"]["at_ms"].as_u64()))
        })
        .collect();
    if ended.is_empty() {
        return;
    }
    let Some(sender) = crate::engine::tokens::session_digest(session) else {
        return;
    };
    // One walk of the capped ledger per page. Index only keys the page
    // asks for. Two candidates suffice to prove uniqueness at any time.
    let mut candidates: BTreeMap<_, [Option<&crate::delivery::ledger::Letter>; 2]> = parts
        .iter()
        .filter_map(|(id, part)| match part {
            HideCall::Letter {
                to: None,
                reply_to: Some(original),
                intent: Some(intent),
                body: Some(body),
                ..
            } if ended.contains_key(id.as_str()) => Some((
                (original.as_str(), intent.as_str(), body.as_str()),
                [None, None],
            )),
            _ => None,
        })
        .collect();
    if candidates.is_empty() {
        return;
    }
    for letter in &ledger.letters {
        if letter.kind != "reply"
            || letter.sender.device_id != device
            || letter.sender.session.as_deref() != Some(sender.as_str())
        {
            continue;
        }
        let Some(original) = letter.reply_to.as_ref() else {
            continue;
        };
        let Some([first, second]) = candidates.get_mut(&(
            original.as_str(),
            letter.intent.as_str(),
            letter.written_body(),
        )) else {
            continue;
        };
        if first.is_none_or(|other| letter.created_at_unix_ms < other.created_at_unix_ms) {
            *second = *first;
            *first = Some(letter);
        } else if second.is_none_or(|other| letter.created_at_unix_ms < other.created_at_unix_ms) {
            *second = Some(letter);
        }
    }
    let addressed: Vec<_> = parts
        .iter()
        .filter_map(|(call, part)| {
            let HideCall::Letter {
                to: None,
                reply_to: Some(original),
                intent: Some(intent),
                body: Some(body),
                ..
            } = part
            else {
                return None;
            };
            let Some([Some(letter), other]) =
                candidates.get(&(original.as_str(), intent.as_str(), body.as_str()))
            else {
                return None;
            };
            let ended = ended.get(call.as_str())?;
            let before_end = |letter: &crate::delivery::ledger::Letter| {
                ended.is_none_or(|at| letter.created_at_unix_ms <= at)
            };
            if before_end(letter) && !other.is_some_and(before_end) {
                return Some((
                    call.clone(),
                    letter.sent_to.as_ref().or(letter.to.as_ref())?.clone(),
                ));
            }
            None
        })
        .collect();
    for (call, addressee) in addressed {
        if let Some(HideCall::Letter { to, intent, .. }) = parts.get_mut(&call) {
            *to = Some(addressee);
            *intent = None;
        }
    }
}

/// Where each session the page names runs now: a letter's addressee, a
/// spawn's new agent and a received letter's sender, each as written, found
/// among the live registrations by id or name the way a letter's target is
/// (`coordination::resolve_registered`), its pane named as its agent row is
/// (`AgentRecord::pane_on`). A sender read from the doorbell's line is named
/// as the line showed it (its title, cut to `BELL_NAME_CHARS`), which no
/// registration may answer to; it is found through the letter that line rang
/// for (`Letter::bell_line`, its sender `Letter::from`) while the ledger
/// keeps that letter.
pub(crate) fn page_sessions(
    updates: &[Value],
    parts: &BTreeMap<String, HideCall>,
    ledger: &Ledger,
    node: &str,
) -> BTreeMap<String, ThreadSession> {
    let called = parts.values().filter_map(|part| match part {
        HideCall::Letter { to, reply_to, .. } => Some((to.as_deref()?, reply_to.is_none())),
        HideCall::Spawn { agent_id, .. } => Some((agent_id.as_deref()?, false)),
        HideCall::Plan | HideCall::View { .. } | HideCall::Mission { .. } => None,
    });
    let place = |record: &crate::coordination::AgentRecord| {
        let desk_thread = record.actor.desk_thread_number();
        ThreadSession {
            pane_id: if desk_thread.is_some() || record.ended {
                String::new()
            } else {
                record.pane_on(node)
            },
            machine: record.machine.clone(),
            name: (record.ended && desk_thread.is_none()).then(|| {
                record
                    .name
                    .as_deref()
                    .unwrap_or(&record.actor.name)
                    .to_owned()
            }),
            desk_thread,
        }
    };
    // A receipt gives the registration the letter went to. A successor
    // can receive a new reply, but does not inherit an older one's name.
    let mut exact = None;
    let mut sessions: BTreeMap<String, ThreadSession> = called
        .filter_map(|(name, allow_name)| {
            let recorded = exact
                .get_or_insert_with(|| {
                    ledger
                        .agents
                        .iter()
                        .map(|record| (record.id.as_str(), record))
                        .collect::<BTreeMap<_, _>>()
                })
                .get(name)
                .copied();
            let record = recorded.or_else(|| {
                allow_name
                    .then(|| crate::coordination::registered_record(ledger, name))
                    .flatten()
            })?;
            Some((name.to_owned(), place(record)))
        })
        .collect();
    let mut rung: Option<BTreeMap<(&str, Option<&str>), &str>> = None;
    for hide in updates.iter().map(|update| &update["_meta"]["hide"]) {
        let Some(name) = hide["from"].as_str() else {
            continue;
        };
        if sessions.contains_key(name) {
            continue;
        }
        let record = crate::coordination::registered_record(ledger, name).or_else(|| {
            let rung = rung.get_or_insert_with(|| rung_senders(ledger));
            let from = rung.get(&(name, hide["summary"].as_str()))?;
            crate::coordination::registered_record(ledger, from)
        });
        if let Some(record) = record {
            sessions.insert(name.to_owned(), place(record));
        }
    }
    sessions
}

/// Each bell line the ledger's letters were last rung with, by the sender
/// and first line it showed, to the registration that sent the letter; a
/// line shown for two senders names neither.
fn rung_senders(ledger: &Ledger) -> BTreeMap<(&str, Option<&str>), &str> {
    let mut rung: BTreeMap<(&str, Option<&str>), Option<&str>> = BTreeMap::new();
    for letter in &ledger.letters {
        let (Some(line), Some(from)) = (letter.bell_line.as_deref(), letter.from.as_deref()) else {
            continue;
        };
        let Some(bell) = hide_session::bell_line(line) else {
            continue;
        };
        rung.entry((bell.sender, bell.summary))
            .and_modify(|known| {
                if *known != Some(from) {
                    *known = None;
                }
            })
            .or_insert(Some(from));
    }
    rung.into_iter()
        .filter_map(|(shown, from)| Some((shown, from?)))
        .collect()
}

impl Runtime {
    /// What places the sessions a thread names (`page_sessions`): the
    /// delivery ledger's handle and the core's node, so the caller finds the
    /// names in it after the lock is let go.
    pub(crate) fn thread_places(&self) -> (Option<Arc<Ledger>>, String) {
        (self.delivery_state().ok(), self.node.as_str().to_owned())
    }
}

fn merged_parts(pages: &[Arc<ThreadPageSnapshot>]) -> BTreeMap<String, HideCall> {
    pages
        .iter()
        .flat_map(|page| page.parts.iter())
        .map(|(id, part)| (id.clone(), part.clone()))
        .collect()
}

/// The Hide parts a page's shell calls made, by tool call id (B26): a
/// `hide` command's call, and a spawn's or a reply's call again once its
/// output names the agent it made or answered, which may be on a later page
/// than the call.
pub fn page_parts(
    updates: &[Value],
    earlier: &BTreeMap<String, HideCall>,
) -> BTreeMap<String, HideCall> {
    let mut parts = BTreeMap::new();
    for update in updates {
        let Some(id) = update["toolCallId"].as_str() else {
            continue;
        };
        match update["sessionUpdate"].as_str() {
            Some("tool_call") if update["kind"] == "execute" => {
                let call = update["title"]
                    .as_str()
                    .zip(recorded_syntax(update))
                    .and_then(|(command, syntax)| hide_call(command, syntax));
                if let Some(call) = call {
                    parts.insert(id.to_owned(), call);
                }
            }
            Some("tool_call_update") => {
                let Some(call) = parts.get(id).or_else(|| earlier.get(id)).cloned() else {
                    continue;
                };
                let texts = || {
                    update["content"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(|content| content["content"]["text"].as_str())
                };
                let answered = match call {
                    HideCall::Spawn {
                        name,
                        intent,
                        agent_id: None,
                    } => texts()
                        .find_map(spawned_agent)
                        .map(|agent| HideCall::Spawn {
                            name,
                            intent,
                            agent_id: Some(agent),
                        }),
                    HideCall::View {
                        view,
                        target,
                        view_id: None,
                    } => texts().find_map(opened_view).map(|view_id| HideCall::View {
                        view,
                        target,
                        view_id: Some(view_id),
                    }),
                    mut letter @ HideCall::Letter { .. } => LetterAnswer::of(update)
                        .filter(|answer| answer.apply(&mut letter))
                        .map(|_| letter),
                    _ => None,
                };
                if let Some(answered) = answered {
                    parts.insert(id.to_owned(), answered);
                }
            }
            _ => {}
        }
    }
    parts
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::model::{ChoiceFrom, ChoiceValue};

    /// The model a thread's bar shows, whatever its source.
    fn model_of(choice: &ThreadChoice) -> Option<&str> {
        choice.model.as_ref().map(|model| model.value.as_str())
    }

    /// A choice the operator picked in Hide.
    fn picked(model: Option<&str>, effort: Option<&str>) -> ThreadChoice {
        let value = |value: Option<&str>| {
            value.map(|value| ChoiceValue {
                value: value.to_owned(),
                from: ChoiceFrom::Picked,
            })
        };
        ThreadChoice {
            model: value(model),
            effort: value(effort),
        }
    }
    use crate::node_access::{LinkAnswer, LinkError, NodeLink};
    use hide_node_link::sessions::ReaderFeatures;
    use serde_json::json;
    use std::sync::Mutex;
    use std::sync::atomic::AtomicBool;

    const SESSION: &str = "0b9a7a52-2f4e-4c1e-9f7a-3c1d2b4e5f60";
    const INPUT: &str = "4f1c2b3a-5d6e-4f70-8a9b-0c1d2e3f4a5b";

    /// A node that answers each thread read, and each look at the session's
    /// file, with the next scripted answer, and records the reads it was asked
    /// and the session the last one named.
    #[derive(Default)]
    struct ScriptedNode {
        answers: Mutex<VecDeque<Result<Value, LinkError>>>,
        asked: Mutex<Vec<ThreadRead>>,
        read_from: Mutex<String>,
        activities: Mutex<VecDeque<Result<Value, LinkError>>>,
    }

    impl ScriptedNode {
        fn answer(&self, answer: Result<Value, LinkError>) {
            self.answers.lock().unwrap().push_back(answer);
        }

        /// What the next look at the session's file finds.
        fn activity(&self, bytes: u64) {
            self.look(Ok(json!({"modified_at_unix_ms": bytes, "bytes": bytes})));
        }

        fn look(&self, answer: Result<Value, LinkError>) {
            self.activities.lock().unwrap().push_back(answer);
        }

        fn looks_left(&self) -> usize {
            self.activities.lock().unwrap().len()
        }

        fn asked(&self) -> Vec<ThreadRead> {
            std::mem::take(&mut *self.asked.lock().unwrap())
        }
    }

    impl NodeLink for ScriptedNode {
        fn call(&self, call: Call, _: Duration) -> Result<LinkAnswer, LinkError> {
            let request = match call {
                Call::SessionThread { request } => request,
                Call::SessionActivity { .. } => {
                    let answer = self.activities.lock().unwrap().pop_front();
                    return answer.expect("a scripted look").map(LinkAnswer::Parsed);
                }
                _ => panic!("a thread asks its node for pages and file activity only"),
            };
            self.asked.lock().unwrap().push(request.read);
            *self.read_from.lock().unwrap() = request.reference_value;
            let answer = self
                .answers
                .lock()
                .unwrap()
                .pop_front()
                .expect("a scripted answer");
            answer.map(LinkAnswer::Parsed)
        }

        fn reader_features(&self) -> Option<&ReaderFeatures> {
            static FEATURES: std::sync::LazyLock<ReaderFeatures> =
                std::sync::LazyLock::new(ReaderFeatures::implemented);
            Some(&FEATURES)
        }
    }

    /// A pane node that grants every input permit, or holds it for the test
    /// to grant once `hold` is set, and remembers how many bytes each asked
    /// for.
    #[derive(Default)]
    pub(in crate::runtime) struct GrantingTerminals {
        permits: Mutex<Vec<(String, usize)>>,
        pub(in crate::runtime) hold: AtomicBool,
        pub(in crate::runtime) held: Mutex<Option<hide_node_link::terminal::InputPermitReply>>,
    }

    impl hide_node_link::terminal::TerminalNode for GrantingTerminals {
        fn control(&self, _: hide_node_link::terminal::TerminalControl) {}
        fn type_into(
            &self,
            _: hide_node_link::terminal::KeyTarget,
            _: hide_node_link::terminal::ScreenInput,
            _: u64,
        ) {
            unreachable!("a thread's input never types through a screen's path");
        }
        fn view(&self, _: &str, _: hide_node_link::terminal::GridSize, _: bool) {
            unreachable!("a thread never attaches its pane");
        }
        fn redraw(&self, _: &str) {}
        fn input_permit(
            &self,
            pane: &str,
            bytes: usize,
            reply: hide_node_link::terminal::InputPermitReply,
        ) {
            self.permits.lock().unwrap().push((pane.to_owned(), bytes));
            if self.hold.load(std::sync::atomic::Ordering::SeqCst) {
                *self.held.lock().unwrap() = Some(reply);
            } else {
                reply(Ok(()));
            }
        }
    }

    impl hide_node_link::terminal::TerminalRoutes for GrantingTerminals {
        fn install_device(&self, _: &str, _: Arc<dyn hide_node_link::terminal::TerminalNode>) {}
        fn remove_device(&self, _: &str) {}
        fn terminals_unstarted(&self, _: &str, _: &str) {}
        fn keyboard_moved(&self) {}
        fn typed_since_move(&self, _: &str) -> bool {
            true
        }
    }

    fn runtime(node: &Arc<ScriptedNode>) -> Runtime {
        let folder = tempfile::tempdir().unwrap();
        let mut runtime = Runtime::new(
            CoreOptions {
                schema_version: SCHEMA_VERSION,
                home: None,
                node_id: crate::node::test_node(),
                app_state_path: folder
                    .path()
                    .join("state.json")
                    .to_string_lossy()
                    .into_owned(),
                host_helper_root: None,
                host_cli_dir: None,
                workspace_views_path: None,
                shortcut_import_path: None,
                local_issues_path: None,
                machine_name: None,
                windows_drives: None,
                account_state_folder: false,
            },
            environment::EnvironmentReport {
                statuses: Vec::new(),
                home_path: None,
                codex_home: None,
            },
            Arc::clone(node) as Arc<dyn NodeLink>,
            crate::node::test_devices(),
        );
        runtime.test_dirs.push(folder);
        runtime
    }

    /// The engine's session read of this machine: one Claude pane in terminal
    /// `terminal`, its session reported or not.
    fn observe(runtime: &mut Runtime, status: &str, seq: u64, terminal: &str, session: bool) {
        observe_read(runtime, status, seq, terminal, session, None);
    }

    /// [`observe`], with what the pass's session reads found.
    fn observe_read(
        runtime: &mut Runtime,
        status: &str,
        seq: u64,
        terminal: &str,
        session: bool,
        labels: Option<&crate::labels::overlay::LabelOverlay>,
    ) {
        let mut agent = json!({"id": "worker", "pane_id": "w1:p1", "agent": "claude",
            "agent_status": status, "state_change_seq": seq, "lineage_session": "s",
            "cwd": "/tmp/project"});
        if session {
            agent["agent_session"] = json!({"kind": "id", "value": SESSION});
        }
        let payload: SessionSnapshotPayload = serde_json::from_value(json!({
            "agents": [agent],
            "panes": [{"pane_id": "w1:p1", "terminal_id": terminal}],
        }))
        .unwrap();
        runtime.observe_delivery_laid(crate::node::TEST_NODE, &payload, None, labels);
    }

    fn cursor(position: u64) -> Value {
        json!({"position": position, "incarnation": "file-1"})
    }

    fn page(start: u64, end: u64, more: bool, updates: Vec<Value>) -> Value {
        json!({"updates": updates, "start": cursor(start),
            "before": (start > 0).then(|| cursor(start)), "end": cursor(end),
            "more": more, "skipped": {}})
    }

    fn said(text: &str) -> Value {
        json!({"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": text}})
    }

    fn thread(runtime: &Runtime) -> SessionThreadSnapshot {
        SessionThreadSnapshot::clone(runtime.snapshot.session_thread.as_ref().unwrap())
    }

    fn history(runtime: &Runtime) -> Arc<SessionThreadHistorySnapshot> {
        Arc::clone(runtime.snapshot.session_thread_history.as_ref().unwrap())
    }

    fn open(runtime: &mut Runtime) {
        runtime.open_session_thread(ThreadOpenPayload {
            pane_id: "w1:p1".to_owned(),
            pane_conversation: false,
        });
    }

    /// An agent asleep in its pane is no longer listed by the engine: its
    /// thread opened then reads the session its sleep kept, stays the same
    /// pane while it sleeps, and takes the terminal of the agent that wakes
    /// on that session, which input then reaches.
    #[test]
    fn a_thread_opened_while_the_agent_sleeps_reads_the_kept_session_and_follows_the_wake() {
        let node = Arc::new(ScriptedNode::default());
        let mut runtime = runtime(&node);
        let row: crate::model::SidebarAgentSnapshot = crate::sidebar::project_agents(
            serde_json::from_value(json!({"agents": [{"id": "worker", "pane_id": "w1:p1",
                "agent": "claude", "agent_status": "idle", "state_change_seq": 1,
                "cwd": "/tmp/project", "agent_session": {"kind": "id", "value": SESSION}}]}))
            .unwrap(),
        )
        .agents
        .remove(0);
        let mut record =
            crate::agent_sleep::SleepRecord::ending(&row, Some("/tmp/project".into()), 5).unwrap();
        record.phase = crate::agent_sleep::SleepPhase::Sleeping;
        runtime
            .snapshot
            .ui_state
            .agent_sleep
            .records
            .insert("w1:p1".into(), record);
        let asleep: SessionSnapshotPayload = serde_json::from_value(json!({
            "agents": [], "panes": [{"pane_id": "w1:p1", "terminal_id": "t1"}],
        }))
        .unwrap();
        runtime.observe_delivery_laid(crate::node::TEST_NODE, &asleep, None, None);

        node.answer(Ok(page(0, 100, false, vec![said("잠들기 전 답")])));
        open(&mut runtime);
        assert_eq!(node.asked(), vec![ThreadRead::Newest]);
        let shown = thread(&runtime);
        assert_eq!(
            (shown.state, shown.failure, shown.pane),
            (ThreadState::Ready, None, ThreadPane::Same)
        );
        runtime.follow_session_thread(crate::node::TEST_NODE, &asleep);
        assert_eq!(
            thread(&runtime).pane,
            ThreadPane::Same,
            "asleep on its session"
        );

        // The agent wakes on the same session in the same terminal.
        node.answer(Ok(page(0, 100, false, vec![said("잠들기 전 답")])));
        observe(&mut runtime, "idle", 2, "t1", true);
        assert_eq!(
            thread(&runtime).pane,
            ThreadPane::Same,
            "the woken agent is the one it was opened for"
        );
        let open = runtime.session_thread.open.as_ref().unwrap();
        assert_eq!(
            (open.raw_pane.as_str(), open.terminal_id.as_deref()),
            ("w1:p1", Some("t1"))
        );
    }

    /// The approved reader set controls row admission, before any file read or web rendering.
    #[test]
    fn reader_capability_and_identity_follow_the_reported_session() {
        use crate::model::ThreadCapability::{None, Pending, Ready};
        for name in [
            "claude",
            "codex",
            "pi",
            "omp",
            "grok",
            "antigravity",
            "hermes",
        ] {
            let mut agent: crate::sidebar::SessionAgentPayload =
                serde_json::from_value(json!({"id":"worker", "pane_id":"w1:p1", "agent":name}))
                    .unwrap();
            assert_eq!(ThreadReference::capability(&agent), Pending, "{name}");
            assert!(ThreadReference::identity(&agent).is_none());
            agent.agent_session =
                Some(serde_json::from_value(json!({"kind":"id", "value":SESSION})).unwrap());
            assert_eq!(ThreadReference::capability(&agent), Ready, "{name}");
            let identity = ThreadReference::identity(&agent).unwrap();
            agent.agent_session.as_mut().unwrap().value.push('2');
            assert_ne!(
                ThreadReference::identity(&agent).as_deref(),
                Some(identity.as_str())
            );
            agent.agent_session.as_mut().unwrap().value.clear();
            assert_eq!(ThreadReference::capability(&agent), Pending);
        }
        let agent = serde_json::from_value(
            json!({"id":"worker", "pane_id":"w1:p1", "agent":"unsupported"}),
        )
        .unwrap();
        assert_eq!(ThreadReference::capability(&agent), None);
    }

    #[test]
    fn a_thread_shows_its_newest_page_then_reads_on_from_where_it_ended_as_the_agent_moves() {
        let node = Arc::new(ScriptedNode::default());
        let mut runtime = runtime(&node);
        observe(&mut runtime, "idle", 1, "t1", true);
        node.answer(Ok(page(
            4096,
            9000,
            false,
            vec![
                json!({"sessionUpdate": "tool_call", "toolCallId": "call-1", "kind": "execute",
                    "title": "hide request send agent-7 --intent m:a --body hi", "status": "completed"}),
                said("편지를 보냈어요"),
            ],
        )));
        open(&mut runtime);
        assert_eq!(node.asked(), vec![ThreadRead::Newest]);
        let shown = thread(&runtime);
        assert_eq!(shown.state, ThreadState::Ready);
        assert_eq!(shown.pane, ThreadPane::Same);
        assert!(
            shown.has_older,
            "the page did not start at the session's start"
        );
        assert!(shown.tail.is_none());
        let kept = history(&runtime);
        assert_eq!(kept.pages.len(), 1);
        assert_eq!(
            kept.pages[0].updates[1]["content"]["text"],
            "편지를 보냈어요"
        );
        assert_eq!(
            kept.pages[0].parts.get("call-1"),
            Some(&HideCall::Letter {
                to: Some("agent-7".to_owned()),
                body: Some("hi".to_owned()),
                letter_kind: None,
                reply_to: None,
                intent: None,
            })
        );

        // The agent starts working: what it wrote since is read forward,
        // and only the live page changes.
        node.answer(Ok(page(9000, 9400, false, vec![said("다음 단계")])));
        observe(&mut runtime, "working", 2, "t1", true);
        assert_eq!(
            node.asked(),
            vec![ThreadRead::From(
                serde_json::from_value(cursor(9000)).unwrap()
            )]
        );
        let tail = thread(&runtime).tail.expect("the live page");
        assert_eq!(tail.updates.len(), 1);
        assert!(Arc::ptr_eq(&kept, &history(&runtime)));

        // An engine read in which nothing about the agent moved reads nothing.
        observe(&mut runtime, "working", 2, "t1", true);
        assert!(node.asked().is_empty());
    }

    /// What the node answers when it refuses a page, as `hide-host`'s
    /// `session_refusal` words a reader's reason.
    fn refused(reason: &str) -> LinkError {
        LinkError::Refused(hide_node_link::HostError::new(
            hide_node_link::ErrorCode::Io,
            reason,
        ))
    }

    /// A record put anew in the old one's place, shorter than what the thread
    /// drew or not, refuses the thread's cursor as stale: the thread lets go
    /// of what it drew and reads the newest page, so it shows what the record
    /// holds now. A record that only could not be read keeps what was drawn.
    #[test]
    fn a_drawn_thread_whose_record_was_replaced_is_read_anew_from_its_newest_page() {
        let node = Arc::new(ScriptedNode::default());
        let mut runtime = runtime(&node);
        observe(&mut runtime, "idle", 1, "t1", true);
        node.answer(Ok(page(4096, 9000, false, vec![said("지워질 말")])));
        open(&mut runtime);
        node.asked();
        let drawn = history(&runtime);

        // Unreadable for a moment: the drawn pages stay.
        node.answer(Err(refused("thread_file_unreadable")));
        observe(&mut runtime, "working", 2, "t1", true);
        let from_the_end = vec![ThreadRead::From(
            serde_json::from_value(cursor(9000)).unwrap(),
        )];
        assert_eq!(node.asked(), from_the_end);
        assert!(Arc::ptr_eq(&drawn, &history(&runtime)));

        // Replaced: the cursor is of no record that stands.
        node.answer(Err(refused("thread_cursor_stale")));
        node.answer(Ok(page(0, 300, false, vec![said("남은 말")])));
        observe(&mut runtime, "working", 3, "t1", true);
        assert_eq!(
            node.asked(),
            [from_the_end, vec![ThreadRead::Newest]].concat()
        );
        let shown = thread(&runtime);
        assert_eq!((shown.state, shown.has_older), (ThreadState::Ready, false));
        let kept = history(&runtime);
        let words = serde_json::to_string(&(&kept.pages, &shown.tail)).unwrap();
        assert!(
            words.contains("남은 말") && !words.contains("지워질 말"),
            "{words}"
        );
    }

    /// Claude Code's `/bg` or `←` moves the pane's conversation to a
    /// background session, whose file holds it from there: the thread open on
    /// the pane goes on from that file and stays the pane's, one opened later
    /// reads it too, and both read the pane's own session again once it is
    /// taken up in the pane. The pages already drawn stay until the first
    /// page of the other file arrives.
    #[test]
    fn a_thread_reads_on_where_its_panes_conversation_moved_and_back() {
        use crate::runtime::tests::agent_background::{WENT_ON_IN, moved, read_overlay};
        let node = Arc::new(ScriptedNode::default());
        let mut runtime = runtime(&node);
        let last = |runtime: &Runtime| {
            history(runtime).pages.last().unwrap().updates[0]["content"]["text"].clone()
        };
        observe(&mut runtime, "idle", 1, "t1", true);
        node.answer(Ok(page(0, 100, false, vec![said("새벽 2시의 답")])));
        open(&mut runtime);
        assert_eq!(*node.read_from.lock().unwrap(), SESSION);
        assert_eq!(node.asked(), vec![ThreadRead::Newest]);
        find(&mut runtime, "새벽", 0);
        assert_eq!(found(&runtime).total, 1);
        assert!(node.asked().is_empty());

        let left = read_overlay("w1:p1", SESSION, &moved(false));
        node.answer(Ok(page(0, 900, false, vec![said("아침 8시의 답")])));
        observe_read(&mut runtime, "idle", 1, "t1", true, Some(&left));
        assert_eq!(*node.read_from.lock().unwrap(), WENT_ON_IN);
        assert_eq!(node.asked(), vec![ThreadRead::Newest]);
        assert_eq!(thread(&runtime).pane, ThreadPane::Same);
        assert_eq!(last(&runtime), "아침 8시의 답");
        // A find's hits were pages of the file it left.
        let shown = found(&runtime);
        assert_eq!(
            (shown.total, shown.unavailable_reason, shown.current),
            (0, Some(crate::model::FindUnavailable::RecordChanged), None)
        );

        // The same pass again reads nothing; a thread opened now starts
        // where the conversation is.
        observe_read(&mut runtime, "idle", 1, "t1", true, Some(&left));
        assert!(node.asked().is_empty());
        runtime.close_session_thread();
        node.answer(Ok(page(0, 900, false, vec![said("아침 8시의 답")])));
        open(&mut runtime);
        assert_eq!(*node.read_from.lock().unwrap(), WENT_ON_IN);
        assert_eq!(node.asked(), vec![ThreadRead::Newest]);

        let back = read_overlay("w1:p1", SESSION, &moved(true));
        node.answer(Ok(page(0, 200, false, vec![said("이어 켠 뒤의 답")])));
        observe_read(&mut runtime, "idle", 1, "t1", true, Some(&back));
        assert_eq!(*node.read_from.lock().unwrap(), SESSION);
        assert_eq!(thread(&runtime).pane, ThreadPane::Same);
        assert_eq!(last(&runtime), "이어 켠 뒤의 답");
    }

    fn section(runtime: &Runtime) -> Arc<SessionThreadSnapshot> {
        Arc::clone(runtime.snapshot.session_thread.as_ref().unwrap())
    }

    #[test]
    fn an_answer_written_after_the_turn_ended_shows_on_the_next_look_at_the_file() {
        let node = Arc::new(ScriptedNode::default());
        let mut runtime = runtime(&node);
        observe(&mut runtime, "idle", 1, "t1", true);
        node.answer(Ok(page(0, 100, false, vec![said("처음")])));
        open(&mut runtime);
        assert_eq!(node.asked(), vec![ThreadRead::Newest]);
        let from = |position| ThreadRead::From(serde_json::from_value(cursor(position)).unwrap());
        let now = 1_000_000;

        // The first look knows no earlier one, so it reads; the record ends
        // where the page did and the section is not replaced.
        let before = section(&runtime);
        node.activity(100);
        node.answer(Ok(page(100, 100, false, vec![])));
        runtime.tick_session_thread(now);
        assert_eq!(node.asked(), vec![from(100)]);
        assert!(Arc::ptr_eq(&before, &section(&runtime)));

        // A turn starts and ends. The agent reports the end before it writes
        // its answer, so the read on that state change finds only the prompt.
        node.answer(Ok(page(100, 200, false, vec![said("질문")])));
        observe(&mut runtime, "working", 2, "t1", true);
        node.answer(Ok(page(100, 200, false, vec![said("질문")])));
        observe(&mut runtime, "idle", 3, "t1", true);
        assert_eq!(node.asked(), vec![from(100), from(100)]);
        assert_eq!(
            thread(&runtime).tail.expect("the live page").updates.len(),
            1
        );

        // The look after the turn sees the file the prompt moved; the next
        // one finds it where it was and reads nothing, leaving the section.
        node.activity(200);
        node.answer(Ok(page(100, 200, false, vec![said("질문")])));
        runtime.tick_session_thread(now + ACTIVITY_EVERY_MS);
        assert_eq!(node.asked(), vec![from(100)]);
        let before = section(&runtime);
        node.activity(200);
        runtime.tick_session_thread(now + 2 * ACTIVITY_EVERY_MS);
        assert!(node.asked().is_empty());
        assert!(Arc::ptr_eq(&before, &section(&runtime)));

        // The answer lands with no state change after it: the next look sees
        // the file moved and the open thread reads it. Looks keep their second.
        runtime.tick_session_thread(now + 2 * ACTIVITY_EVERY_MS + 1);
        node.activity(300);
        node.answer(Ok(page(100, 300, false, vec![said("질문"), said("답")])));
        runtime.tick_session_thread(now + 3 * ACTIVITY_EVERY_MS);
        assert_eq!(node.asked(), vec![from(100)]);
        let tail = thread(&runtime).tail.expect("the live page");
        assert_eq!(tail.updates[1]["content"]["text"], "답");

        // A record rewritten in place moves the file's time alone: the thread
        // asks whether the file changed, not whether the agent wrote
        // (`SessionActivity::wrote_since`, the watch's), so it reads again.
        node.look(Ok(json!({"modified_at_unix_ms": 301, "bytes": 300})));
        node.answer(Ok(page(100, 300, false, vec![said("질문"), said("답")])));
        runtime.tick_session_thread(now + 4 * ACTIVITY_EVERY_MS);
        assert_eq!(node.asked(), vec![from(100)]);
        assert_eq!(node.looks_left(), 0, "each scripted look was taken");
    }

    #[test]
    fn an_open_thread_rests_without_a_screen_and_looks_once_one_attaches() {
        let node = Arc::new(ScriptedNode::default());
        let mut runtime = runtime(&node);
        observe(&mut runtime, "idle", 1, "t1", true);
        node.answer(Ok(page(0, 100, false, vec![said("처음")])));
        open(&mut runtime);
        node.asked();
        let screen = |runtime: &mut Runtime, attached| {
            runtime.apply_event(super::events::Event::UiAttached(
                super::events::UiAttachedPayload { attached },
            ));
        };
        let now = 1_000_000;
        node.activity(100);
        node.answer(Ok(page(100, 100, false, vec![])));
        runtime.tick_session_thread(now);
        node.asked();

        // The last screen goes: no look, however much time passes.
        screen(&mut runtime, false);
        runtime.tick_session_thread(now + 60 * ACTIVITY_EVERY_MS);
        assert!(node.asked().is_empty());

        // A screen attaches: the next tick looks before its second is up.
        screen(&mut runtime, true);
        node.activity(300);
        node.answer(Ok(page(100, 300, false, vec![said("쉬는 동안 쓴 답")])));
        runtime.tick_session_thread(now + 60 * ACTIVITY_EVERY_MS + 1);
        assert_eq!(node.looks_left(), 0);
        assert_eq!(
            thread(&runtime).tail.expect("the live page").updates[0]["content"]["text"],
            "쉬는 동안 쓴 답"
        );
    }

    #[test]
    fn looks_stop_when_the_pane_runs_another_terminal_or_the_thread_closes() {
        let node = Arc::new(ScriptedNode::default());
        let mut runtime = runtime(&node);
        observe(&mut runtime, "idle", 1, "t1", true);
        node.answer(Ok(page(0, 100, false, vec![said("처음")])));
        open(&mut runtime);
        node.asked();
        // No look is scripted: one asked for would fail the test.
        observe(&mut runtime, "idle", 1, "t2", true);
        assert_eq!(thread(&runtime).pane, ThreadPane::Changed);
        runtime.tick_session_thread(1_000_000);
        assert!(runtime.close_session_thread());
        runtime.tick_session_thread(1_000_000 + ACTIVITY_EVERY_MS);
        assert!(node.asked().is_empty());
    }

    #[test]
    fn a_failed_look_dims_only_an_unlinked_node_and_logs_any_other_failure_once_per_reason() {
        let node = Arc::new(ScriptedNode::default());
        let mut runtime = runtime(&node);
        observe(&mut runtime, "idle", 1, "t1", true);
        node.answer(Ok(page(0, 100, false, vec![said("처음")])));
        open(&mut runtime);
        node.asked();
        fn open_thread(runtime: &mut Runtime) -> &mut OpenThread {
            runtime.session_thread.open.as_mut().unwrap()
        }
        let refused = |message: &str| {
            Err(LinkError::Refused(hide_node_link::HostError::new(
                hide_node_link::ErrorCode::Io,
                message,
            )))
        };

        // A refusal is logged, waits its 5 s, and the same reason again is not logged twice.
        let (_, logged) = crate::diagnostics::capture(|| {
            node.look(refused("session_activity_read_changed"));
            runtime.tick_session_thread(1_000_000);
            assert!(
                open_thread(&mut runtime).next_check_ms
                    >= unix_milliseconds() + REFUSED_LOOK_WAIT_MS - 1_000
            );
            open_thread(&mut runtime).next_check_ms = 0;
            node.look(refused("session_activity_read_changed"));
            runtime.tick_session_thread(1_000_000);
            open_thread(&mut runtime).next_check_ms = 0;
            node.look(refused("session_route_owner_changed"));
            runtime.tick_session_thread(1_000_000);
            // No answer in time (this machine's node still at its file work).
            open_thread(&mut runtime).next_check_ms = 0;
            node.look(Err(LinkError::Unknown(
                "This machine's node did not answer within 5000 ms".to_owned(),
            )));
            runtime.tick_session_thread(1_000_000);
            assert!(open_thread(&mut runtime).retry_at_ms.is_none());
        });
        let refusals: Vec<_> = logged
            .iter()
            .filter(|record| record["kind"] == "session_thread.look_failed")
            .collect();
        assert_eq!(refusals.len(), 3, "{logged:?}");
        assert!(
            thread(&runtime).connected,
            "a refusal or a late answer is no lost node"
        );

        // A node that cannot be asked dims the thread, and a read asks again 5 s later.
        open_thread(&mut runtime).next_check_ms = 0;
        node.look(Err(LinkError::NotConnected("gone".to_owned())));
        runtime.tick_session_thread(1_000_000);
        assert!(!thread(&runtime).connected);
        let due = open_thread(&mut runtime)
            .retry_at_ms
            .expect("a read is owed");
        assert!(due >= unix_milliseconds() + UNREACHABLE_RETRY_MS - 1_000);
        runtime.tick_session_thread(due - 1);
        assert!(node.asked().is_empty(), "no look while a read is owed");
        open_thread(&mut runtime).next_check_ms = due + ACTIVITY_EVERY_MS;
        node.answer(Ok(page(100, 100, false, vec![])));
        runtime.tick_session_thread(due);
        assert!(thread(&runtime).connected);
        assert_eq!(node.asked().len(), 1, "the owed read");
        assert_eq!(node.looks_left(), 0);
    }

    #[test]
    fn a_live_page_that_fills_is_kept_and_reading_goes_on_from_its_end() {
        let node = Arc::new(ScriptedNode::default());
        let mut runtime = runtime(&node);
        observe(&mut runtime, "idle", 1, "t1", true);
        node.answer(Ok(page(0, 100, false, vec![said("처음")])));
        open(&mut runtime);
        assert_eq!(node.asked(), vec![ThreadRead::Newest]);
        node.answer(Ok(page(100, 600_000, true, vec![said("긴 출력")])));
        node.answer(Ok(page(600_000, 600_100, false, vec![said("끝")])));
        observe(&mut runtime, "working", 2, "t1", true);
        let reads = node.asked();
        assert_eq!(reads.len(), 2, "{reads:?}");
        let kept = history(&runtime);
        assert_eq!(kept.pages.len(), 2);
        assert_eq!(kept.pages[1].updates[0]["content"]["text"], "긴 출력");
        let shown = thread(&runtime);
        assert!(!shown.has_older, "the first page starts the session");
        let tail = shown.tail.expect("the live page");
        assert_eq!(tail.updates[0]["content"]["text"], "끝");
        // Each page is named by where it begins in the record: the filled page
        // keeps the start it had while it was the live page.
        assert_eq!(
            (kept.pages[0].start, kept.pages[1].start, tail.start),
            (0, 100, 600_000)
        );
        // And by the record file it was read from, which a replaced file does
        // not share.
        assert_eq!(
            [&kept.pages[0].record, &kept.pages[1].record, &tail.record],
            ["file-1"; 3]
        );
    }

    fn typed(text: &str) -> Value {
        json!({"sessionUpdate": "user_message_chunk", "content": {"type": "text", "text": text}})
    }

    fn find(runtime: &mut Runtime, term: &str, step: i8) {
        let generation = thread(runtime).generation;
        runtime.find_in_session_thread(ThreadFindPayload {
            generation,
            term: term.to_owned(),
            step,
            bot: None,
        });
    }

    fn found(runtime: &Runtime) -> crate::model::SessionThreadFindSnapshot {
        crate::model::SessionThreadFindSnapshot::clone(
            runtime.snapshot.session_thread_find.as_ref().unwrap(),
        )
    }

    fn starts(runtime: &Runtime) -> Vec<u64> {
        history(runtime)
            .pages
            .iter()
            .map(|page| page.start)
            .collect()
    }

    /// A find reads the record from its newest page back to its start,
    /// matching the operator's and the agent's words in any case but no
    /// letter or thought, and shows the newest hit; each step reads the page
    /// of a hit the kept pages lack, which joins them when it borders the
    /// oldest, and goes round from the oldest hit to the newest.
    #[test]
    fn a_find_searches_the_whole_record_and_steps_through_its_hits_from_the_newest() {
        let node = Arc::new(ScriptedNode::default());
        let mut runtime = runtime(&node);
        observe(&mut runtime, "idle", 1, "t1", true);
        node.answer(Ok(page(900, 1000, false, vec![said("끝")])));
        open(&mut runtime);
        node.asked();
        let letter = json!({"sessionUpdate": "user_message_chunk",
            "content": {"type": "text", "text": "port in a letter"},
            "_meta": {"hide": {"origin": "letter"}}});
        let thought = json!({"sessionUpdate": "agent_thought_chunk",
            "content": {"type": "text", "text": "port in a thought"}});
        node.answer(Ok(page(
            500,
            900,
            false,
            vec![letter, said("포트는 Port 8080"), thought],
        )));
        node.answer(Ok(page(
            0,
            500,
            false,
            vec![typed("PORT 바꿔 줘"), said("네")],
        )));
        // The newest hit's page ends where the kept page begins: read as an older page.
        node.answer(Ok(page(
            500,
            900,
            false,
            vec![said("x"), said("포트는 Port 8080")],
        )));
        find(&mut runtime, "port", 0);
        assert_eq!(
            node.asked(),
            vec![
                ThreadRead::Before(serde_json::from_value(cursor(900)).unwrap()),
                ThreadRead::Before(serde_json::from_value(cursor(500)).unwrap()),
                ThreadRead::Before(serde_json::from_value(cursor(900)).unwrap()),
            ],
            "the kept page is searched as the screen holds it, the rest read back to the start"
        );
        let shown = found(&runtime);
        assert_eq!(
            (
                shown.term.as_str(),
                shown.index,
                shown.total,
                shown.searching,
                shown.truncated
            ),
            ("port", 1, 2, false, false)
        );
        let current = shown.current.unwrap();
        assert_eq!(
            (current.record.as_str(), current.start, current.update),
            ("file-1", 500, 1)
        );
        assert_eq!(starts(&runtime), vec![500, 900]);
        assert!(
            !thread(&runtime).detached,
            "a page that borders the kept ones keeps the thread live"
        );

        // Older: the operator's own words on the record's first page.
        node.answer(Ok(page(
            0,
            500,
            false,
            vec![typed("PORT 바꿔 줘"), said("네")],
        )));
        find(&mut runtime, "port", 1);
        let shown = found(&runtime);
        assert_eq!(shown.index, 2);
        assert_eq!(shown.current.unwrap().start, 0);
        assert_eq!(starts(&runtime), vec![0, 500, 900]);

        // Round to the newest, which is kept: nothing is read.
        node.asked();
        find(&mut runtime, "port", 1);
        assert_eq!(found(&runtime).index, 1);
        assert!(node.asked().is_empty());

        // An empty term ends the find.
        find(&mut runtime, "", 0);
        let shown = found(&runtime);
        assert_eq!(
            (shown.term.as_str(), shown.total, shown.current),
            ("", 0, None)
        );
    }

    /// A hit far back replaces the kept pages and detaches the thread: no
    /// live page is read while it is, an older read past the kept pages lets
    /// the newest go, and reading newer slides on until a page reaches the
    /// record's end, which makes the thread live again.
    #[test]
    fn a_far_hit_detaches_the_thread_until_reading_newer_reaches_the_end() {
        let node = Arc::new(ScriptedNode::default());
        let mut runtime = runtime(&node);
        observe(&mut runtime, "idle", 1, "t1", true);
        node.answer(Ok(page(2000, 2500, false, vec![said("최근")])));
        open(&mut runtime);
        node.answer(Ok(page(1000, 2000, false, vec![said("중간")])));
        node.answer(Ok(page(0, 1000, false, vec![typed("처음 질문")])));
        node.answer(Ok(page(0, 1000, false, vec![typed("처음 질문")])));
        node.asked();
        find(&mut runtime, "처음", 0);
        assert_eq!(
            node.asked().last(),
            Some(&ThreadRead::Before(
                serde_json::from_value(cursor(1000)).unwrap()
            ))
        );
        assert_eq!(starts(&runtime), vec![0]);
        let shown = thread(&runtime);
        assert!(shown.detached && shown.tail.is_none() && !shown.has_older);
        assert_eq!(found(&runtime).current.unwrap().start, 0);

        // The agent moves: a detached thread reads no live page.
        observe(&mut runtime, "working", 2, "t1", true);
        assert!(node.asked().is_empty());

        let generation = thread(&runtime).generation;
        node.answer(Ok(page(1000, 2000, true, vec![said("중간")])));
        runtime.read_newer_session_thread(ThreadOlderPayload { generation });
        assert_eq!(starts(&runtime), vec![0, 1000]);
        assert!(thread(&runtime).detached);
        node.answer(Ok(page(2000, 2600, false, vec![said("새 답")])));
        runtime.read_newer_session_thread(ThreadOlderPayload { generation });
        let shown = thread(&runtime);
        assert!(!shown.detached);
        assert_eq!(shown.tail.unwrap().updates[0]["content"]["text"], "새 답");
        node.asked();

        // Live again: the agent moving reads on from the live page.
        node.answer(Ok(page(2000, 2600, false, vec![said("새 답")])));
        observe(&mut runtime, "idle", 3, "t1", true);
        assert_eq!(
            node.asked(),
            vec![ThreadRead::From(
                serde_json::from_value(cursor(2000)).unwrap()
            )]
        );
    }

    /// Scrolling up never stops at the kept pages: past four, a live thread
    /// lets its live page and its newest kept page go and reads on, detached,
    /// so it holds no more pages than before; a live read still out when it
    /// detaches is dropped. Reading newer brings the pages back, and the one
    /// that reaches the record's end makes the thread live again.
    #[test]
    fn a_live_thread_reads_older_past_its_kept_pages_by_letting_the_newest_go() {
        let node = Arc::new(ScriptedNode::default());
        let mut runtime = runtime(&node);
        observe(&mut runtime, "idle", 1, "t1", true);
        node.answer(Ok(page(5000, 6000, false, vec![said("최근")])));
        open(&mut runtime);
        node.answer(Ok(page(6000, 6100, false, vec![said("지금 쓰는 말")])));
        observe(&mut runtime, "working", 2, "t1", true);
        assert!(thread(&runtime).tail.is_some());
        let generation = thread(&runtime).generation;
        for start in [4000, 3000, 2000] {
            node.answer(Ok(page(start, start + 1000, false, vec![said("앞")])));
            runtime.read_older_session_thread(ThreadOlderPayload { generation });
        }
        assert_eq!(starts(&runtime), vec![2000, 3000, 4000, 5000]);
        let epoch = runtime.session_thread.open.as_ref().unwrap().epoch;
        node.asked();

        // A fifth older page: read, kept, and the newest let go.
        node.answer(Ok(page(1000, 2000, false, vec![said("더 앞")])));
        runtime.read_older_session_thread(ThreadOlderPayload { generation });
        assert_eq!(
            node.asked(),
            vec![ThreadRead::Before(
                serde_json::from_value(cursor(2000)).unwrap()
            )]
        );
        assert_eq!(starts(&runtime), vec![1000, 2000, 3000, 4000]);
        let shown = thread(&runtime);
        assert!(shown.detached && shown.tail.is_none() && shown.has_older);
        assert_eq!(shown.older, ThreadOlder::Idle);

        // A live read asked before it detached answers into nothing, and a
        // detached thread reads no live page as the agent moves.
        let late = ReadPage::of(
            serde_json::from_value(page(6000, 6200, false, vec![said("늦은 답")])).unwrap(),
            &BTreeMap::new(),
            &[],
            None,
            crate::node::TEST_NODE,
            (crate::node::TEST_NODE, "s1"),
        );
        assert!(!runtime.ingest_thread_page((generation, epoch), ReadKind::Live, Ok(late)));
        observe(&mut runtime, "idle", 3, "t1", true);
        assert!(node.asked().is_empty());
        assert!(thread(&runtime).tail.is_none());

        // On to the record's first page, holding four.
        node.answer(Ok(page(0, 1000, false, vec![typed("처음 질문")])));
        runtime.read_older_session_thread(ThreadOlderPayload { generation });
        assert_eq!(starts(&runtime), vec![0, 1000, 2000, 3000]);
        assert!(!thread(&runtime).has_older);
        node.asked();

        // Back down: each newer page comes back, the oldest going, and the
        // one that reaches the end is the live page again.
        node.answer(Ok(page(4000, 5000, true, vec![said("앞")])));
        runtime.read_newer_session_thread(ThreadOlderPayload { generation });
        assert_eq!(starts(&runtime), vec![1000, 2000, 3000, 4000]);
        node.answer(Ok(page(5000, 6000, true, vec![said("최근")])));
        runtime.read_newer_session_thread(ThreadOlderPayload { generation });
        assert_eq!(starts(&runtime), vec![2000, 3000, 4000, 5000]);
        assert!(thread(&runtime).detached);
        node.answer(Ok(page(6000, 6200, false, vec![said("늦은 답")])));
        runtime.read_newer_session_thread(ThreadOlderPayload { generation });
        let shown = thread(&runtime);
        assert!(!shown.detached);
        assert_eq!(shown.tail.unwrap().updates[0]["content"]["text"], "늦은 답");
        assert_eq!(
            node.asked(),
            vec![
                ThreadRead::From(serde_json::from_value(cursor(4000)).unwrap()),
                ThreadRead::From(serde_json::from_value(cursor(5000)).unwrap()),
                ThreadRead::From(serde_json::from_value(cursor(6000)).unwrap()),
            ]
        );

        // Live again: the agent moving reads on from the live page.
        node.answer(Ok(page(6000, 6300, false, vec![said("새 말")])));
        observe(&mut runtime, "working", 4, "t1", true);
        assert_eq!(
            node.asked(),
            vec![ThreadRead::From(
                serde_json::from_value(cursor(6000)).unwrap()
            )]
        );
    }

    /// A page that holds nothing to draw (a record of pictures the reader
    /// passed over) is kept like any other, so the screen, which alone knows
    /// what draws, reads the page before it at once and each kept page still
    /// ends where the next begins.
    #[test]
    fn an_older_page_with_nothing_in_it_is_kept_and_the_one_before_it_reads_next() {
        let node = Arc::new(ScriptedNode::default());
        let mut runtime = runtime(&node);
        observe(&mut runtime, "idle", 1, "t1", true);
        node.answer(Ok(page(2000, 3000, false, vec![said("최근")])));
        open(&mut runtime);
        let generation = thread(&runtime).generation;
        node.answer(Ok(page(1000, 2000, false, Vec::new())));
        runtime.read_older_session_thread(ThreadOlderPayload { generation });
        let shown = thread(&runtime);
        assert_eq!((shown.older, shown.has_older), (ThreadOlder::Idle, true));
        assert_eq!(starts(&runtime), vec![1000, 2000]);
        node.asked();
        node.answer(Ok(page(0, 1000, false, vec![typed("처음 질문")])));
        runtime.read_older_session_thread(ThreadOlderPayload { generation });
        assert_eq!(
            node.asked(),
            vec![ThreadRead::Before(
                serde_json::from_value(cursor(1000)).unwrap()
            )]
        );
        assert_eq!(starts(&runtime), vec![0, 1000, 2000]);
    }

    /// A record replaced while the find walks it ends the search with no
    /// hits, saying so; Enter on the same term searches again.
    #[test]
    fn a_record_replaced_under_a_find_ends_it_and_the_same_term_searches_again() {
        let node = Arc::new(ScriptedNode::default());
        let mut runtime = runtime(&node);
        observe(&mut runtime, "idle", 1, "t1", true);
        node.answer(Ok(page(900, 1000, false, vec![said("port")])));
        open(&mut runtime);
        node.answer(Err(LinkError::Refused(hide_node_link::HostError::new(
            hide_node_link::ErrorCode::InvalidRequest,
            "thread_cursor_stale",
        ))));
        find(&mut runtime, "port", 0);
        let shown = found(&runtime);
        assert_eq!(
            (shown.total, shown.unavailable_reason, shown.current),
            (0, Some(crate::model::FindUnavailable::RecordChanged), None)
        );
        node.asked();
        node.answer(Ok(page(0, 900, false, vec![said("port")])));
        find(&mut runtime, "port", 1);
        let shown = found(&runtime);
        assert_eq!(
            (shown.index, shown.total, shown.unavailable_reason),
            (1, 2, None)
        );
        // The newest hit is on the kept page: nothing more is read.
        assert_eq!(node.asked().len(), 1);
        assert_eq!(shown.current.unwrap().start, 900);
    }

    /// A hit in the page the session is still writing, read after the
    /// thread opened, is shown where it is: nothing is read and the thread
    /// stays live.
    #[test]
    fn a_hit_in_the_live_page_moves_nothing() {
        let node = Arc::new(ScriptedNode::default());
        let mut runtime = runtime(&node);
        observe(&mut runtime, "idle", 1, "t1", true);
        node.answer(Ok(page(0, 100, false, vec![said("처음")])));
        open(&mut runtime);
        node.answer(Ok(page(100, 200, false, vec![said("포트를 바꿨어요")])));
        observe(&mut runtime, "working", 2, "t1", true);
        node.asked();
        find(&mut runtime, "포트", 0);
        assert!(
            node.asked().is_empty(),
            "the record's start is kept: nothing else to read"
        );
        let shown = found(&runtime);
        assert_eq!((shown.index, shown.total), (1, 1));
        assert_eq!(shown.current.unwrap().start, 100);
        assert!(!thread(&runtime).detached);
    }

    /// A hit's page that cannot be read takes the thread back to the
    /// record's end rather than leave it off the end with nothing new.
    #[test]
    fn a_jump_that_cannot_be_read_goes_back_to_the_newest_page() {
        let node = Arc::new(ScriptedNode::default());
        let mut runtime = runtime(&node);
        observe(&mut runtime, "idle", 1, "t1", true);
        node.answer(Ok(page(2000, 2500, false, vec![said("최근")])));
        open(&mut runtime);
        node.answer(Ok(page(1000, 2000, false, vec![said("중간")])));
        node.answer(Ok(page(0, 1000, false, vec![typed("처음 질문")])));
        node.answer(Err(LinkError::Refused(hide_node_link::HostError::new(
            hide_node_link::ErrorCode::Io,
            "thread_records_unreadable",
        ))));
        node.answer(Ok(page(2000, 2600, false, vec![said("최근")])));
        node.asked();
        find(&mut runtime, "처음", 0);
        let reads = node.asked();
        assert_eq!(reads.last(), Some(&ThreadRead::Newest), "{reads:?}");
        assert!(!thread(&runtime).detached);
        assert_eq!(starts(&runtime), vec![2000]);
        // Live again: the agent moving reads on.
        node.answer(Ok(page(2600, 2700, false, vec![said("새 답")])));
        observe(&mut runtime, "working", 2, "t1", true);
        assert_eq!(node.asked().len(), 1);
    }

    /// A walk's answer is taken only by the find that started it: a search
    /// replaced while its walk was out leaves nothing of the old one.
    #[test]
    fn a_replaced_search_takes_nothing_from_the_walk_it_replaced() {
        let node = Arc::new(ScriptedNode::default());
        let mut runtime = runtime(&node);
        observe(&mut runtime, "idle", 1, "t1", true);
        node.answer(Ok(page(0, 100, false, vec![said("b는 여기")])));
        open(&mut runtime);
        find(&mut runtime, "b", 0);
        assert_eq!(found(&runtime).total, 1);
        let generation = thread(&runtime).generation;
        // Another term searching, as a find replaced while its walk was out leaves it.
        runtime
            .session_thread
            .open
            .as_mut()
            .unwrap()
            .find
            .as_mut()
            .unwrap()
            .searching_again();
        let stale = find::Walked {
            hits: vec![
                find::Hit {
                    start: serde_json::from_value(cursor(0)).unwrap(),
                    end: serde_json::from_value(cursor(100)).unwrap(),
                    forward: false,
                    update: 0,
                };
                3
            ],
            ..find::Walked::default()
        };
        let other = Arc::new(std::sync::atomic::AtomicBool::new(true));
        assert!(!runtime.ingest_thread_find(generation, &other, stale));
        assert_eq!(found(&runtime).total, 1);
    }

    #[test]
    fn a_record_the_node_cannot_read_says_why_and_a_session_reported_later_is_read() {
        let node = Arc::new(ScriptedNode::default());
        let mut runtime = runtime(&node);
        // The agent has not reported its session yet.
        observe(&mut runtime, "idle", 1, "t1", false);
        open(&mut runtime);
        let shown = thread(&runtime);
        assert_eq!(
            (shown.state, shown.failure),
            (ThreadState::Failed, Some(ThreadFailure::NoRecord))
        );
        assert!(node.asked().is_empty());

        // It reports one: the thread reads it.
        node.answer(Err(LinkError::Refused(hide_node_link::HostError::new(
            hide_node_link::ErrorCode::Io,
            "thread_records_unreadable",
        ))));
        observe(&mut runtime, "idle", 1, "t1", true);
        assert_eq!(node.asked(), vec![ThreadRead::Newest]);
        let shown = thread(&runtime);
        assert_eq!(
            (shown.state, shown.failure, shown.pane),
            (
                ThreadState::Failed,
                Some(ThreadFailure::Refused),
                ThreadPane::Same
            )
        );

        // Another pane, never seen: no record, and no pane.
        runtime.open_session_thread(ThreadOpenPayload {
            pane_id: "w9:p9".to_owned(),
            pane_conversation: false,
        });
        let shown = thread(&runtime);
        assert_eq!(
            (shown.failure, shown.pane),
            (Some(ThreadFailure::NoRecord), ThreadPane::Gone)
        );
    }

    /// What the node answers for a session the agent reported whose file
    /// is not there (`hide-host`'s `session_refusal`).
    fn not_written() -> LinkError {
        LinkError::Refused(hide_node_link::HostError::new(
            hide_node_link::ErrorCode::NotFound,
            "session_file_missing",
        ))
    }

    /// Mission-109's walk on main efd23d6fff: a new session opened beside
    /// Desk before its first message read `기록 파일이 없어요`. Its pane still
    /// runs the session it reported, which writes its file with its first
    /// message, so the conversation is empty and nothing failed.
    #[test]
    fn a_session_that_has_not_written_its_record_yet_is_an_empty_conversation_read_once_it_writes()
    {
        let node = Arc::new(ScriptedNode::default());
        let mut runtime = runtime(&node);
        observe(&mut runtime, "idle", 1, "t1", true);
        node.answer(Err(not_written()));
        open(&mut runtime);
        assert_eq!(node.asked(), vec![ThreadRead::Newest]);
        let shown = thread(&runtime);
        assert_eq!(
            (shown.state, shown.failure, shown.pane, shown.connected),
            (ThreadState::Ready, None, ThreadPane::Same, true)
        );
        assert!(history(&runtime).pages.is_empty() && shown.tail.is_none());

        // A second later the thread reads again, no look first: still no file.
        let now = 1_000_000;
        node.answer(Err(not_written()));
        runtime.tick_session_thread(now);
        assert_eq!(node.asked(), vec![ThreadRead::Newest]);
        assert_eq!(
            (thread(&runtime).state, thread(&runtime).failure),
            (ThreadState::Ready, None)
        );

        // The first message writes the file: the next read shows it.
        node.answer(Ok(page(0, 100, false, vec![said("안녕")])));
        runtime.tick_session_thread(now + ACTIVITY_EVERY_MS);
        assert_eq!(node.asked(), vec![ThreadRead::Newest]);
        assert_eq!(
            history(&runtime).pages[0].updates[0]["content"]["text"],
            "안녕"
        );
        assert_eq!(node.looks_left(), 0, "no look while the record was awaited");
        // Read and drawn, a later refusal leaves what was read on screen.
        node.answer(Err(not_written()));
        observe(&mut runtime, "working", 2, "t1", true);
        assert_eq!(
            (thread(&runtime).state, thread(&runtime).failure),
            (ThreadState::Ready, None)
        );
    }

    /// Review round 1 of pull request 3099, F3: waiting for the first
    /// record is not a thread already read, so a real refusal after it
    /// shows as one.
    #[test]
    fn a_refusal_after_waiting_for_the_first_record_says_why() {
        let node = Arc::new(ScriptedNode::default());
        let mut runtime = runtime(&node);
        observe(&mut runtime, "idle", 1, "t1", true);
        node.answer(Err(not_written()));
        open(&mut runtime);
        assert_eq!(thread(&runtime).state, ThreadState::Ready);

        // The file appears, and its reader refuses it (another owner's id).
        node.answer(Err(LinkError::Refused(hide_node_link::HostError::new(
            hide_node_link::ErrorCode::Io,
            "label_session_id_mismatch",
        ))));
        runtime.tick_session_thread(1_000_000);
        assert_eq!(node.asked(), vec![ThreadRead::Newest, ThreadRead::Newest]);
        let shown = thread(&runtime);
        assert_eq!(
            (shown.state, shown.failure, shown.pane),
            (
                ThreadState::Failed,
                Some(ThreadFailure::Refused),
                ThreadPane::Same
            )
        );
    }

    /// A record that should be there, a gone session's a Desk chip kept,
    /// missing is still a failure the screen says.
    #[test]
    fn a_gone_sessions_kept_record_that_is_missing_reads_as_no_record() {
        let node = Arc::new(ScriptedNode::default());
        let mut runtime = runtime(&node);
        let mut stored = runtime.desk_stored_for_test().clone();
        stored.keep_named(vec![crate::desk::NamedSession {
            pane_id: "w1:p7".into(),
            session: crate::links::ledger::SessionIdentity {
                device_id: crate::node::TEST_NODE.into(),
                agent: "claude".into(),
                session_id: SESSION.into(),
            },
            agent_kind: "claude".into(),
            thread: Some(
                serde_json::from_value(json!({
                    "agent": "claude", "account": "default", "reference_kind": "id",
                    "reference_value": SESSION, "cwd": "/tmp/project",
                }))
                .unwrap(),
            ),
        }]);
        runtime.read_desk_store_for_test(stored);
        node.answer(Err(not_written()));
        runtime.open_session_thread(ThreadOpenPayload {
            pane_id: "w1:p7".to_owned(),
            pane_conversation: false,
        });
        assert_eq!(node.asked(), vec![ThreadRead::Newest]);
        let shown = thread(&runtime);
        assert_eq!(
            (shown.state, shown.failure, shown.pane),
            (
                ThreadState::Failed,
                Some(ThreadFailure::NoRecord),
                ThreadPane::Gone
            )
        );
    }

    /// Review round 2 of pull request 3099, F3: a busy or lost node while
    /// the first record is awaited draws no page, so the refusal that
    /// answers once the node is reached again still shows as one.
    #[test]
    fn a_refusal_after_a_busy_or_lost_node_while_awaiting_the_first_record_says_why() {
        let retry = |runtime: &Runtime| runtime.session_thread.open.as_ref().unwrap().retry_at_ms;
        for lost in [LinkError::Busy, LinkError::NotConnected("gone".to_owned())] {
            let node = Arc::new(ScriptedNode::default());
            let mut runtime = runtime(&node);
            observe(&mut runtime, "idle", 1, "t1", true);
            node.answer(Err(not_written()));
            open(&mut runtime);
            assert_eq!(thread(&runtime).state, ThreadState::Ready);

            // The next read meets a busy node, or none.
            node.answer(Err(lost));
            runtime.tick_session_thread(1_000_000);
            let due = retry(&runtime).expect("a retry is set");

            // Reached again, the node refuses the record that appeared.
            node.answer(Err(LinkError::Refused(hide_node_link::HostError::new(
                hide_node_link::ErrorCode::Io,
                "label_session_id_mismatch",
            ))));
            runtime.tick_session_thread(due);
            assert_eq!(node.asked().len(), 3);
            let shown = thread(&runtime);
            assert_eq!(
                (shown.state, shown.failure, shown.connected),
                (ThreadState::Failed, Some(ThreadFailure::Refused), true)
            );
        }
    }

    /// A device's thread is read by that device's node; one the core cannot
    /// reach says so and waits 5 s before it is asked again.
    #[test]
    fn a_device_thread_whose_node_cannot_be_reached_is_dimmed_and_waits_to_ask_again() {
        let node = Arc::new(ScriptedNode::default());
        let mut runtime = runtime(&node);
        let payload: SessionSnapshotPayload = serde_json::from_value(json!({
            "agents": [{"id": "worker", "pane_id": "w1:p1", "agent": "claude",
                "agent_status": "working", "state_change_seq": 1, "lineage_session": "s",
                "agent_session": {"kind": "id", "value": SESSION}}],
            "panes": [{"pane_id": "w1:p1", "terminal_id": "t1"}],
        }))
        .unwrap();
        runtime.observe_delivery_laid("mini", &payload, None, None);
        runtime.open_session_thread(ThreadOpenPayload {
            pane_id: "remote:mini:pane:w1:p1".to_owned(),
            pane_conversation: false,
        });
        let shown = thread(&runtime);
        assert_eq!(shown.machine.as_deref(), Some("mini"));
        assert!(!shown.connected);
        assert_eq!(shown.state, ThreadState::Loading);
        assert!(
            node.asked().is_empty(),
            "this machine's node never reads a device's session"
        );
        let retry = |runtime: &Runtime| runtime.session_thread.open.as_ref().unwrap().retry_at_ms;
        let due = retry(&runtime).expect("a retry is set");
        assert!(due >= unix_milliseconds() + UNREACHABLE_RETRY_MS - 1_000);
        assert!(!runtime.tick_session_thread(due - 1));
        assert_eq!(
            retry(&runtime),
            Some(due),
            "nothing is asked before it is due"
        );
        assert!(node.asked().is_empty());
    }

    /// mission-115 words-back: words the terminal's input holds are never
    /// typed over. The box's send types nothing, its words stay unsent, and
    /// the thread's strip shows the terminal's words as refused; `그대로
    /// 보내기` with those words is one Enter where they are, and the strip
    /// goes once it is taken (`docs/delivery.md`, Words left in the
    /// terminal's input).
    #[test]
    fn a_send_over_words_the_terminal_holds_types_nothing_and_send_as_is_is_one_enter() {
        const TYPED: &str =
            include_str!("../../../hide-agent-adapter/tests/fixtures/composer/claude-1-typed.ansi");
        let node = Arc::new(ScriptedNode::default());
        let mut runtime = runtime(&node);
        runtime.set_terminals(Arc::new(GrantingTerminals::default()) as _);
        let fake = crate::engine::fake::FakeEngine::start(|method, _| match method {
            "read_screen" => crate::engine::fake::reply(crate::engine::PaneText {
                text: TYPED.to_owned(),
                truncated: false,
            }),
            "prompt_agent" | "send_keys" => crate::engine::fake::reply(()),
            other => panic!("only a read, words and a key, got {other}"),
        });
        crate::runtime::delivery::tests::set_live(&mut runtime, Some(&fake));
        observe(&mut runtime, "idle", 1, "t1", true);
        crate::runtime::delivery::tests::trust_claude(&mut runtime, "2.1.0");
        node.answer(Ok(page(0, 100, false, vec![said("무엇을 할까요")])));
        open(&mut runtime);
        let generation = thread(&runtime).generation;
        let input = |text: &str, leftover: bool| ThreadInputPayload {
            generation,
            pane_id: "w1:p1".to_owned(),
            request_id: INPUT.to_owned(),
            text: text.to_owned(),
            paths: Vec::new(),
            bytes: 0,
            leftover,
        };
        runtime.send_session_thread_input(input("회원가입도 봐줘", false));
        assert!(fake.calls_of("prompt_agent").is_empty(), "nothing typed");
        assert!(fake.calls_of("send_keys").is_empty(), "nothing erased");
        assert_eq!(
            thread(&runtime)
                .input
                .map(|input| (input.state, input.reason)),
            Some((
                ThreadInputState::Refused,
                Some(crate::operator_input::HOLDS.to_owned())
            ))
        );
        assert_eq!(
            thread(&runtime).leftover,
            Some(crate::model::ThreadLeftover {
                text: "hello 안녕하세요".to_owned(),
                refused: true,
            })
        );

        node.answer(Ok(page(100, 200, false, vec![said("봤어요")])));
        runtime.send_session_thread_input(input("hello 안녕하세요", true));
        assert!(fake.calls_of("prompt_agent").is_empty());
        assert_eq!(
            fake.calls_of("send_keys"),
            [json!({"pane": "w1:p1", "keys": ["enter"]})]
        );
        assert_eq!(thread(&runtime).leftover, None);
    }

    /// Review round 1 (words-back S2): an agent version whose composer
    /// check has not passed is not read before a send, as letters do not
    /// trust its read either: a screen that would read as holding words
    /// takes the operator's words as before, and no strip stands.
    #[test]
    fn a_send_to_an_agent_version_not_seen_read_empty_types_as_before() {
        const TYPED: &str =
            include_str!("../../../hide-agent-adapter/tests/fixtures/composer/claude-1-typed.ansi");
        let node = Arc::new(ScriptedNode::default());
        let mut runtime = runtime(&node);
        runtime.set_terminals(Arc::new(GrantingTerminals::default()) as _);
        let fake = crate::engine::fake::FakeEngine::start(|method, _| match method {
            "read_screen" => crate::engine::fake::reply(crate::engine::PaneText {
                text: TYPED.to_owned(),
                truncated: false,
            }),
            "prompt_agent" => crate::engine::fake::reply(()),
            other => panic!("only a read and words, got {other}"),
        });
        crate::runtime::delivery::tests::set_live(&mut runtime, Some(&fake));
        observe(&mut runtime, "idle", 1, "t1", true);
        runtime.hook_diagnosis = Some(crate::runtime::delivery::tests::claude_at("2.1.0"));
        node.answer(Ok(page(0, 100, false, vec![said("무엇을 할까요")])));
        open(&mut runtime);
        let generation = thread(&runtime).generation;
        // A typed send reads the record again.
        node.answer(Ok(page(100, 200, false, vec![said("봤어요")])));
        runtime.send_session_thread_input(ThreadInputPayload {
            generation,
            pane_id: "w1:p1".to_owned(),
            request_id: INPUT.to_owned(),
            text: "회원가입도 봐줘".to_owned(),
            paths: Vec::new(),
            bytes: 0,
            leftover: false,
        });
        assert!(fake.calls_of("read_screen").is_empty(), "not read");
        assert_eq!(fake.calls_of("prompt_agent").len(), 1, "typed as before");
        assert_eq!(thread(&runtime).leftover, None);
    }

    /// Review round 1 (words-back S1): a strip the doorbell's read sets, or a
    /// key typed into the terminal lets go, changes the open conversation off
    /// any event, so the core announces it, once each: the shell pulls a
    /// snapshot only when the notifier announces.
    #[test]
    fn a_strip_moved_on_the_doorbells_pass_is_announced_once_each() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let node = Arc::new(ScriptedNode::default());
        let mut runtime = runtime(&node);
        observe(&mut runtime, "idle", 1, "t1", true);
        node.answer(Ok(page(0, 100, false, vec![said("무엇을 할까요")])));
        open(&mut runtime);
        let announced = Arc::new(AtomicUsize::new(0));
        runtime.install_worker_context(
            std::sync::Weak::new(),
            crate::handle::ChangeNotifier::announcing({
                let announced = Arc::clone(&announced);
                move || {
                    announced.fetch_add(1, Ordering::SeqCst);
                }
            }),
        );
        let due = crate::runtime::leftover::Due {
            pane_id: "w1:p1".to_owned(),
            raw_pane_id: "w1:p1".to_owned(),
            device_id: crate::node::TEST_NODE.to_owned(),
            kind: "claude".to_owned(),
            seq: runtime.delivery_observations["w1:p1"].state_change_seq,
            input_generation: runtime.delivery_observations["w1:p1"].input_generation,
        };
        runtime.note_leftover_read(&due, Ok(Some("로그인 버그 고쳐줘".to_owned())));
        assert_eq!(
            thread(&runtime).leftover,
            Some(crate::model::ThreadLeftover {
                text: "로그인 버그 고쳐줘".to_owned(),
                refused: false,
            })
        );
        assert_eq!(announced.load(Ordering::SeqCst), 1);
        runtime.follow_leftovers();
        assert_eq!(announced.load(Ordering::SeqCst), 1, "nothing moved");
        runtime.note_delivery_key_at("w1:p1", unix_milliseconds());
        runtime.follow_leftovers();
        assert_eq!(thread(&runtime).leftover, None);
        assert_eq!(announced.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn input_reaches_the_threads_pane_with_its_files_and_nothing_reaches_a_pane_that_changed() {
        let node = Arc::new(ScriptedNode::default());
        let mut runtime = runtime(&node);
        let terminals = Arc::new(GrantingTerminals::default());
        runtime.set_terminals(Arc::clone(&terminals) as _);
        let fake = crate::engine::fake::FakeEngine::start(|method, _| {
            assert_eq!(method, "prompt_agent");
            crate::engine::fake::reply(())
        });
        crate::runtime::delivery::tests::set_live(&mut runtime, Some(&fake));
        observe(&mut runtime, "idle", 1, "t1", true);
        node.answer(Ok(page(0, 100, false, vec![said("무엇을 할까요")])));
        open(&mut runtime);
        assert_eq!(node.asked(), vec![ThreadRead::Newest]);
        let generation = thread(&runtime).generation;
        let file = std::env::temp_dir().join("shot.png");
        let file = file.to_string_lossy().into_owned();
        node.answer(Ok(page(100, 200, false, vec![said("봤어요")])));
        runtime.send_session_thread_input(ThreadInputPayload {
            generation,
            pane_id: "w1:p1".to_owned(),
            request_id: INPUT.to_owned(),
            text: "이거 봐줘".to_owned(),
            paths: vec![file.clone()],
            bytes: 0,
            leftover: false,
        });
        let sent = fake.calls_of("prompt_agent");
        assert_eq!(sent.len(), 1, "{sent:?}");
        let params = &sent[0];
        assert_eq!(params["target"], "w1:p1");
        assert_eq!(params["text"], format!("\"{file}\" 이거 봐줘"));
        // The operator's words may answer a question on screen, so a blocked
        // agent does not refuse them as it refuses a letter.
        assert_eq!(params["by"], "Operator");
        assert_eq!(
            terminals.permits.lock().unwrap().as_slice(),
            &[(
                "w1:p1".to_owned(),
                params["text"].as_str().unwrap().len() + 1
            )]
        );
        assert_eq!(
            thread(&runtime).input,
            Some(ThreadInputSnapshot {
                request_id: INPUT.to_owned(),
                state: ThreadInputState::Sent,
                reason: None,
            })
        );
        assert_eq!(node.asked().len(), 1, "a sent input reads the thread on");

        // The pane now runs another terminal: nothing is typed into it.
        observe(&mut runtime, "idle", 1, "t2", true);
        assert_eq!(thread(&runtime).pane, ThreadPane::Changed);
        runtime.send_session_thread_input(ThreadInputPayload {
            generation,
            pane_id: "w1:p1".to_owned(),
            request_id: INPUT.to_owned(),
            text: "계속".to_owned(),
            paths: Vec::new(),
            bytes: 0,
            leftover: false,
        });
        assert_eq!(fake.calls_of("prompt_agent").len(), 1);
        assert_eq!(
            thread(&runtime)
                .input
                .map(|input| (input.state, input.reason)),
            Some((ThreadInputState::Refused, Some("pane_changed".to_owned())))
        );
    }

    /// Operator request 2026-12-01 and 2026-12-09 (with-hide/hide#3823): a
    /// session Hide started without a model shows what its agent wrote down,
    /// with where it came from: replied once a reply ran with it, recorded
    /// before then; what Hide typed stands over it as picked, and only what
    /// Hide typed is kept for a restart.
    #[test]
    fn the_thread_shows_the_model_the_agent_wrote_down_where_hide_gave_none() {
        let node = Arc::new(ScriptedNode::default());
        let mut runtime = runtime(&node);
        runtime.set_terminals(Arc::new(GrantingTerminals::default()) as _);
        let fake = crate::engine::fake::FakeEngine::start(|_, _| crate::engine::fake::reply(()));
        crate::runtime::delivery::tests::set_live(&mut runtime, Some(&fake));
        observe(&mut runtime, "idle", 1, "t1", true);
        let written = |start: u64, end: u64, choice: Value, replied: Value| {
            let mut page = page(start, end, false, vec![said("끝났어요")]);
            page["choice"] = choice;
            page["replied"] = replied;
            page
        };
        node.answer(Ok(written(
            0,
            100,
            json!({"model": "claude-opus-5-5", "effort": "xhigh"}),
            json!({"model": {"after": true}, "effort": {"after": true}}),
        )));
        open(&mut runtime);
        let generation = thread(&runtime).generation;
        let value = |value: &str, from: ChoiceFrom| {
            Some(ChoiceValue {
                value: value.to_owned(),
                from,
            })
        };
        assert_eq!(
            thread(&runtime).choice,
            ThreadChoice {
                model: value("claude-opus-5-5", ChoiceFrom::Replied),
                effort: value("xhigh", ChoiceFrom::Replied),
            }
        );
        // An effort typed from the bar stands over the one the agent wrote,
        // and the model it wrote stays shown beside it.
        node.answer(Ok(page(100, 100, false, Vec::new())));
        runtime.switch_session_thread(ThreadSwitchPayload {
            generation,
            pane_id: "w1:p1".to_owned(),
            request_id: INPUT.to_owned(),
            model: None,
            effort: Some("high".to_owned()),
        });
        assert_eq!(
            thread(&runtime).choice,
            ThreadChoice {
                model: value("claude-opus-5-5", ChoiceFrom::Replied),
                effort: value("high", ChoiceFrom::Picked),
            }
        );
        // A later turn names another model Hide never typed: recorded until
        // a reply runs with it, which the next page read proves.
        node.answer(Ok(written(
            100,
            200,
            json!({"model": "claude-sonnet-5-5", "effort": "xhigh"}),
            json!({}),
        )));
        observe(&mut runtime, "idle", 2, "t1", true);
        assert_eq!(
            thread(&runtime).choice,
            ThreadChoice {
                model: value("claude-sonnet-5-5", ChoiceFrom::Recorded),
                effort: value("high", ChoiceFrom::Picked),
            }
        );
        node.answer(Ok(written(
            200,
            300,
            json!({}),
            json!({"model": {"before": true}}),
        )));
        observe(&mut runtime, "idle", 3, "t1", true);
        assert_eq!(
            thread(&runtime).choice.model,
            value("claude-sonnet-5-5", ChoiceFrom::Replied)
        );
        // Only the typed effort is kept: a thread opened again on a record
        // that names nothing shows it alone.
        runtime.close_session_thread();
        node.answer(Ok(page(0, 100, false, Vec::new())));
        open(&mut runtime);
        assert_eq!(thread(&runtime).choice, picked(None, Some("high")));
    }

    /// A reply in a session read from its start that no record named a
    /// model or an effort before is logged once a thread, by agent, field
    /// and reason, with no words of the session; the bar shows the default.
    #[test]
    fn a_reply_no_record_named_a_model_for_is_logged_once() {
        let node = Arc::new(ScriptedNode::default());
        let mut runtime = runtime(&node);
        observe(&mut runtime, "idle", 1, "t1", true);
        let mut answer = page(0, 100, false, vec![said("끝났어요")]);
        answer["replied"] = json!({"model": {"before": true}, "effort": {"before": true}});
        node.answer(Ok(answer));
        let ((), logged) = crate::diagnostics::capture(|| open(&mut runtime));
        let unread: Vec<_> = logged
            .iter()
            .filter(|event| event["kind"] == "session_thread.choice_unread")
            .collect();
        assert_eq!(
            unread
                .iter()
                .map(|event| (&event["agent"], &event["field"], &event["reason"]))
                .collect::<Vec<_>>(),
            [
                (
                    &json!("claude"),
                    &json!("model"),
                    &json!("reply_without_name")
                ),
                (
                    &json!("claude"),
                    &json!("effort"),
                    &json!("reply_without_name")
                ),
            ]
        );
        assert!(
            unread
                .iter()
                .all(|event| !event.to_string().contains("끝났어요")),
            "no words of the session in the log"
        );
        assert_eq!(thread(&runtime).choice, ThreadChoice::default());
        let mut forward = page(100, 200, false, vec![said("또")]);
        forward["replied"] = json!({"model": {"before": true}});
        node.answer(Ok(forward));
        let ((), again) =
            crate::diagnostics::capture(|| observe(&mut runtime, "idle", 2, "t1", true));
        assert!(
            again
                .iter()
                .all(|event| event["kind"] != "session_thread.choice_unread"),
            "logged once a thread"
        );
    }

    /// A change of model or effort is typed as the line the agent's
    /// definition names, and the session's choice is what it made; a value
    /// the line could not carry types nothing.
    #[test]
    fn a_switch_types_the_agents_own_line_and_the_thread_shows_the_choice_it_made() {
        let node = Arc::new(ScriptedNode::default());
        let mut runtime = runtime(&node);
        runtime.set_terminals(Arc::new(GrantingTerminals::default()) as _);
        let fake = crate::engine::fake::FakeEngine::start(|_, _| crate::engine::fake::reply(()));
        crate::runtime::delivery::tests::set_live(&mut runtime, Some(&fake));
        observe(&mut runtime, "idle", 1, "t1", true);
        node.answer(Ok(page(0, 100, false, vec![said("무엇을 할까요")])));
        open(&mut runtime);
        let generation = thread(&runtime).generation;
        assert_eq!(thread(&runtime).choice, ThreadChoice::default());
        let switch = |runtime: &mut Runtime, model: Option<&str>, effort: Option<&str>| {
            node.answer(Ok(page(100, 100, false, Vec::new())));
            runtime.switch_session_thread(ThreadSwitchPayload {
                generation,
                pane_id: "w1:p1".to_owned(),
                request_id: INPUT.to_owned(),
                model: model.map(str::to_owned),
                effort: effort.map(str::to_owned),
            });
            thread(runtime)
                .input
                .map(|input| (input.state, input.reason))
        };
        assert_eq!(
            switch(&mut runtime, Some("sonnet"), None),
            Some((ThreadInputState::Sent, None))
        );
        assert_eq!(
            switch(&mut runtime, None, Some("high")),
            Some((ThreadInputState::Sent, None))
        );
        let typed: Vec<_> = fake
            .calls_of("prompt_agent")
            .iter()
            .map(|call| call["text"].as_str().unwrap().to_owned())
            .collect();
        assert_eq!(typed, ["/model sonnet", "/effort high"]);
        assert!(
            fake.calls_of("prompt_agent")
                .iter()
                .all(|call| call["by"] == "Letter"),
            "a switch line waits for the agent as a letter does"
        );
        assert_eq!(
            thread(&runtime).choice,
            picked(Some("sonnet"), Some("high"))
        );
        // A thread opened again shows the choice the session was left with.
        runtime.close_session_thread();
        node.answer(Ok(page(0, 100, false, Vec::new())));
        open(&mut runtime);
        let generation = thread(&runtime).generation;
        assert_eq!(model_of(&thread(&runtime).choice), Some("sonnet"));
        // An effort Claude does not name, two changes at once and a model
        // that is no one word type nothing.
        for (model, effort, reason) in [
            (None, Some("turbo"), "invalid_effort"),
            (Some("opus"), Some("high"), "invalid_request"),
            (Some("opus; rm"), None, "invalid_model"),
            // One a start takes, and a composer reads as a file to name.
            (Some("opus@1"), None, "invalid_model"),
        ] {
            runtime.switch_session_thread(ThreadSwitchPayload {
                generation,
                pane_id: "w1:p1".to_owned(),
                request_id: INPUT.to_owned(),
                model: model.map(str::to_owned),
                effort: effort.map(str::to_owned),
            });
            assert_eq!(
                thread(&runtime).input.and_then(|input| input.reason),
                Some(reason.to_owned())
            );
        }
        assert_eq!(fake.calls_of("prompt_agent").len(), 2);
    }

    /// A switch line ends with Enter, which answers whatever the agent shows:
    /// it is typed only while the agent asks nothing, is not in a turn and
    /// holds no unsent words; otherwise nothing is typed, the reason is
    /// said and the choice stays.
    #[test]
    fn a_switch_is_typed_only_to_an_agent_at_rest_with_nothing_unsent() {
        let node = Arc::new(ScriptedNode::default());
        let mut runtime = runtime(&node);
        runtime.set_terminals(Arc::new(GrantingTerminals::default()) as _);
        let refusal: Arc<Mutex<Option<&'static str>>> = Arc::default();
        let fake = crate::engine::fake::FakeEngine::start({
            let refusal = Arc::clone(&refusal);
            move |_, _| match *refusal.lock().unwrap() {
                Some(code) => crate::engine::fake::refused(code, "refused"),
                None => crate::engine::fake::reply(()),
            }
        });
        crate::runtime::delivery::tests::set_live(&mut runtime, Some(&fake));
        observe(&mut runtime, "idle", 1, "t1", true);
        node.answer(Ok(page(0, 100, false, vec![said("무엇을 할까요")])));
        open(&mut runtime);
        let generation = thread(&runtime).generation;
        let switch = |runtime: &mut Runtime, model: &str| {
            runtime.switch_session_thread(ThreadSwitchPayload {
                generation,
                pane_id: "w1:p1".to_owned(),
                request_id: INPUT.to_owned(),
                model: Some(model.to_owned()),
                effort: None,
            });
            thread(runtime)
                .input
                .map(|input| (input.state, input.reason))
        };
        let refused = |reason: &str| Some((ThreadInputState::Refused, Some(reason.to_owned())));
        let status = |runtime: &mut Runtime, status: &str| {
            runtime
                .delivery_observations
                .get_mut("w1:p1")
                .unwrap()
                .status = status.into();
        };
        // A permission or plan question on screen (its Enter would allow
        // it) and a turn under way, as the core reads the pane: the engine
        // is not asked.
        status(&mut runtime, "blocked");
        assert_eq!(switch(&mut runtime, "sonnet"), refused("agent_asking"));
        status(&mut runtime, "working");
        assert_eq!(switch(&mut runtime, "sonnet"), refused("agent_busy"));
        assert!(fake.calls_of("prompt_agent").is_empty());
        // The pane moved after that read: the engine's letter rule refuses.
        status(&mut runtime, "idle");
        for (code, reason) in [
            ("agent_blocked", "agent_asking"),
            ("agent_not_ready", "agent_busy"),
        ] {
            *refusal.lock().unwrap() = Some(code);
            assert_eq!(switch(&mut runtime, "sonnet"), refused(reason), "{code}");
        }
        assert_eq!(fake.calls_of("prompt_agent").len(), 2);
        assert_eq!(thread(&runtime).choice, ThreadChoice::default());

        // A refused line left nothing behind that reads as a draft: picked
        // again at rest with an empty input, it is typed, as a letter.
        assert!(!runtime.delivery_observations["w1:p1"].unsent_draft());
        *refusal.lock().unwrap() = None;
        node.answer(Ok(page(100, 100, false, Vec::new())));
        assert_eq!(
            switch(&mut runtime, "sonnet"),
            Some((ThreadInputState::Sent, None))
        );
        let sent = fake.calls_of("prompt_agent");
        assert_eq!(sent.len(), 3);
        assert_eq!(
            (&sent[2]["text"], &sent[2]["by"]),
            (&json!("/model sonnet"), &json!("Letter"))
        );
        assert_eq!(model_of(&thread(&runtime).choice), Some("sonnet"));

        // Words someone typed in the terminal and did not send: the line
        // would follow them and send them, so nothing is typed.
        let observation = runtime.delivery_observations.get_mut("w1:p1").unwrap();
        observation.last_input_at_unix_ms = observation.last_submit_at_unix_ms + 1;
        assert!(observation.unsent_draft());
        assert_eq!(switch(&mut runtime, "haiku"), refused("draft"));
        assert_eq!(fake.calls_of("prompt_agent").len(), 3);
        assert_eq!(model_of(&thread(&runtime).choice), Some("sonnet"));
    }

    /// A session whose pane keeps a launch record keeps its change there, so
    /// a wake, a fork or a resume Hide makes of it starts it with that
    /// choice; nothing is kept beside it.
    #[test]
    fn a_switch_is_kept_on_the_launch_record_its_restarts_read() {
        let node = Arc::new(ScriptedNode::default());
        let mut runtime = runtime(&node);
        runtime.set_terminals(Arc::new(GrantingTerminals::default()) as _);
        let fake = crate::engine::fake::FakeEngine::start(|_, _| crate::engine::fake::reply(()));
        crate::runtime::delivery::tests::set_live(&mut runtime, Some(&fake));
        observe(&mut runtime, "idle", 1, "t1", true);
        let payload: SessionSnapshotPayload = serde_json::from_value(json!({"agents": [
            {"pane_id": "w1:p1", "agent_status": "idle", "agent": "claude", "name": "worker",
             "state_change_seq": 1},
        ]}))
        .unwrap();
        let row = crate::sidebar::project_agents(payload).agents.remove(0);
        assert_eq!(row.started_name.as_deref(), Some("worker"));
        runtime.snapshot.navigator.agents = vec![row];
        runtime.snapshot.ui_state.pane_launches.insert(
            "w1:p1".to_owned(),
            crate::model::PaneLaunch {
                pending: false,
                start: 0,
                kind: "claude".to_owned(),
                name: "worker".to_owned(),
                choice: hide_agent_adapter::LaunchChoice {
                    model: Some("opus".to_owned()),
                    effort: Some("high".to_owned()),
                },
                session: None,
                profile: None,
            },
        );
        node.answer(Ok(page(0, 100, false, Vec::new())));
        open(&mut runtime);
        assert_eq!(model_of(&thread(&runtime).choice), Some("opus"));
        node.answer(Ok(page(100, 100, false, Vec::new())));
        runtime.switch_session_thread(ThreadSwitchPayload {
            generation: thread(&runtime).generation,
            pane_id: "w1:p1".to_owned(),
            request_id: INPUT.to_owned(),
            model: Some("sonnet".to_owned()),
            effort: None,
        });
        assert_eq!(
            runtime.snapshot.ui_state.pane_launches["w1:p1"].choice,
            hide_agent_adapter::LaunchChoice {
                model: Some("sonnet".to_owned()),
                effort: Some("high".to_owned()),
            }
        );
        assert!(runtime.session_thread.switched.is_empty());
    }

    /// Past [`SWITCHED_SESSIONS`], the session changed longest ago is let
    /// go, not the first by name, and a session changed again keeps its
    /// place without letting another go.
    #[test]
    fn the_kept_switches_let_go_of_the_session_changed_longest_ago() {
        let node = Arc::new(ScriptedNode::default());
        let mut runtime = runtime(&node);
        observe(&mut runtime, "idle", 1, "t1", true);
        let choice = hide_agent_adapter::LaunchChoice {
            model: Some("sonnet".to_owned()),
            effort: None,
        };
        let keep = |runtime: &mut Runtime, session: &str| {
            runtime
                .delivery_observations
                .get_mut("w1:p1")
                .unwrap()
                .actor
                .session = Some(session.to_owned());
            runtime.keep_session_choice("w1:p1", &choice);
        };
        keep(&mut runtime, "z-oldest");
        for index in 1..SWITCHED_SESSIONS {
            keep(&mut runtime, &format!("a-{index:03}"));
        }
        assert_eq!(runtime.session_thread.switched.len(), SWITCHED_SESSIONS);
        keep(&mut runtime, "a-001");
        assert_eq!(runtime.session_thread.switched.len(), SWITCHED_SESSIONS);
        assert!(runtime.session_thread.switched.contains_key("z-oldest"));
        keep(&mut runtime, "m-new");
        let kept = &runtime.session_thread.switched;
        assert_eq!(kept.len(), SWITCHED_SESSIONS);
        assert!(!kept.contains_key("z-oldest"));
        assert!(kept.contains_key("a-001") && kept.contains_key("m-new"));
        keep(&mut runtime, "m-newer");
        assert!(
            !runtime.session_thread.switched.contains_key("a-002"),
            "a-001 was changed again after a-002"
        );
    }

    /// An agent whose definition writes no `[switch]` line (one whose model
    /// is changed only in a menu of its own) is refused before anything is
    /// typed.
    #[test]
    fn an_agent_with_no_switch_line_types_nothing() {
        assert_eq!(
            hide_agent_adapter::definition::Switch::default().line(
                hide_agent_adapter::definition::SwitchTo::Model("gpt"),
                &hide_agent_adapter::LaunchChoice::default()
            ),
            Err("switch_unsupported")
        );
        // Grok's effort line names the model, so it waits for a known one.
        let grok = hide_agent_adapter::definition::builtin("grok").unwrap();
        let effort = hide_agent_adapter::definition::SwitchTo::Effort("low");
        assert_eq!(
            grok.switch
                .line(effort, &hide_agent_adapter::LaunchChoice::default()),
            Err("needs_model")
        );
        let known = hide_agent_adapter::LaunchChoice {
            model: Some("grok-4.7".to_owned()),
            effort: None,
        };
        assert_eq!(
            grok.switch.line(effort, &known).as_deref(),
            Ok("/model grok-4.7 low")
        );
        // Codex's model line puts the effort back to the model's own.
        let codex = hide_agent_adapter::definition::builtin("codex").unwrap();
        let after = codex.switch.after(
            hide_agent_adapter::definition::SwitchTo::Model("gpt-6"),
            &hide_agent_adapter::LaunchChoice {
                model: None,
                effort: Some("high".to_owned()),
            },
        );
        assert_eq!(after.effort, None);
    }

    /// A pane the engine no longer knows refuses the words as gone; once the core
    /// has seen the pane close, nothing is typed and the engine is not asked.
    #[test]
    fn input_to_a_gone_pane_is_refused_as_pane_gone_and_a_closed_pane_is_never_asked() {
        let node = Arc::new(ScriptedNode::default());
        let mut runtime = runtime(&node);
        runtime.set_terminals(Arc::new(GrantingTerminals::default()) as _);
        let fake = crate::engine::fake::FakeEngine::start(|method, _| {
            assert_eq!(method, "prompt_agent");
            crate::engine::fake::refused("pane_not_found", "no such pane")
        });
        crate::runtime::delivery::tests::set_live(&mut runtime, Some(&fake));
        observe(&mut runtime, "idle", 1, "t1", true);
        node.answer(Ok(page(0, 100, false, vec![said("무엇을 할까요")])));
        open(&mut runtime);
        let generation = thread(&runtime).generation;
        let send = |runtime: &mut Runtime| {
            runtime.send_session_thread_input(ThreadInputPayload {
                generation,
                pane_id: "w1:p1".to_owned(),
                request_id: INPUT.to_owned(),
                text: "계속".to_owned(),
                paths: Vec::new(),
                bytes: 0,
                leftover: false,
            });
        };
        let refusal = |runtime: &Runtime| {
            thread(runtime)
                .input
                .map(|input| (input.state, input.reason))
        };
        let gone = Some((ThreadInputState::Refused, Some("pane_gone".to_owned())));

        // The core still sees the pane, the engine does not.
        send(&mut runtime);
        assert_eq!(fake.calls_of("prompt_agent").len(), 1);
        assert_eq!(refusal(&runtime), gone);

        // The engine's next read has no such pane.
        let payload: SessionSnapshotPayload =
            serde_json::from_value(json!({"agents": [], "panes": []})).unwrap();
        runtime.observe_delivery_laid(crate::node::TEST_NODE, &payload, None, None);
        assert_eq!(thread(&runtime).pane, ThreadPane::Gone);
        send(&mut runtime);
        assert_eq!(
            fake.calls_of("prompt_agent").len(),
            1,
            "a closed pane is not asked"
        );
        assert_eq!(refusal(&runtime), gone);
    }

    /// The pane is asked once more under the lock just before the words go:
    /// a terminal that changed while they waited for their permit gets
    /// nothing.
    #[test]
    fn input_whose_pane_changes_while_it_waits_for_its_permit_is_never_typed() {
        let node = Arc::new(ScriptedNode::default());
        let mut runtime = runtime(&node);
        let terminals = Arc::new(GrantingTerminals::default());
        terminals
            .hold
            .store(true, std::sync::atomic::Ordering::SeqCst);
        runtime.set_terminals(Arc::clone(&terminals) as _);
        let fake = crate::engine::fake::FakeEngine::start(|method, _| {
            assert_eq!(method, "prompt_agent");
            crate::engine::fake::reply(())
        });
        crate::runtime::delivery::tests::set_live(&mut runtime, Some(&fake));
        observe(&mut runtime, "idle", 1, "t1", true);
        node.answer(Ok(page(0, 100, false, vec![said("무엇을 할까요")])));
        open(&mut runtime);
        let generation = thread(&runtime).generation;
        let shared = crate::runtime::tests::SharedRuntime::new(runtime);
        {
            let mut runtime = shared.lock().unwrap();
            runtime.worker_context = Some(RuntimeWorkerContext {
                runtime: shared.weak(),
                notifier: crate::handle::ChangeNotifier::noop(),
            });
            runtime.send_session_thread_input(ThreadInputPayload {
                generation,
                pane_id: "w1:p1".to_owned(),
                request_id: INPUT.to_owned(),
                text: "계속".to_owned(),
                paths: Vec::new(),
                bytes: 0,
                leftover: false,
            });
        }
        crate::runtime::tests::wait_for("the input's permit ask", || {
            terminals.held.lock().unwrap().is_some()
        });
        observe(&mut shared.lock().unwrap(), "idle", 1, "t2", true);
        let grant = terminals.held.lock().unwrap().take().unwrap();
        grant(Ok(()));
        crate::runtime::tests::wait_for("the input's answer", || {
            thread(&shared.lock().unwrap())
                .input
                .is_some_and(|input| input.state != ThreadInputState::Sending)
        });
        assert!(
            fake.calls_of("prompt_agent").is_empty(),
            "{:?}",
            fake.calls_of("prompt_agent")
        );
        assert_eq!(
            thread(&shared.lock().unwrap())
                .input
                .map(|input| (input.state, input.reason)),
            Some((ThreadInputState::Refused, Some("pane_changed".to_owned())))
        );
    }

    /// Two windows sending in one burst each get their own answer even if
    /// no snapshot is read between the refusal and the accepted write.
    #[test]
    fn every_input_completes_even_when_display_outcomes_coalesce() {
        let node = Arc::new(ScriptedNode::default());
        let mut runtime = runtime(&node);
        let terminals = Arc::new(GrantingTerminals::default());
        terminals
            .hold
            .store(true, std::sync::atomic::Ordering::SeqCst);
        runtime.set_terminals(Arc::clone(&terminals) as _);
        let fake = crate::engine::fake::FakeEngine::start(|method, _| {
            assert_eq!(method, "prompt_agent");
            crate::engine::fake::reply(())
        });
        crate::runtime::delivery::tests::set_live(&mut runtime, Some(&fake));
        observe(&mut runtime, "idle", 1, "t1", true);
        node.answer(Ok(page(0, 100, false, vec![said("ready")])));
        open(&mut runtime);
        let generation = thread(&runtime).generation;
        let shared = crate::runtime::tests::SharedRuntime::new(runtime);
        let (first_tx, first_rx) = std::sync::mpsc::channel();
        let (second_tx, second_rx) = std::sync::mpsc::channel();
        let input = |request: &str| ThreadInputPayload {
            generation,
            pane_id: "w1:p1".to_owned(),
            request_id: request.to_owned(),
            text: "reply".to_owned(),
            paths: Vec::new(),
            bytes: 0,
            leftover: false,
        };
        {
            let mut runtime = shared.lock().unwrap();
            runtime.worker_context = Some(RuntimeWorkerContext {
                runtime: shared.weak(),
                notifier: crate::handle::ChangeNotifier::noop(),
            });
            runtime.send_session_thread_input_answered(
                input(INPUT),
                Some(Arc::new(move |answer| {
                    first_tx.send(answer).unwrap();
                })),
            );
        }
        crate::runtime::tests::wait_for("the first input's permit", || {
            terminals.held.lock().unwrap().is_some()
        });
        shared.lock().unwrap().send_session_thread_input_answered(
            input("22222222-2222-4222-8222-222222222222"),
            Some(Arc::new(move |answer| {
                second_tx.send(answer).unwrap();
            })),
        );
        assert_eq!(
            second_rx.recv_timeout(Duration::from_secs(5)).unwrap(),
            Err("in_flight")
        );
        terminals.held.lock().unwrap().take().unwrap()(Ok(()));
        assert_eq!(
            first_rx.recv_timeout(Duration::from_secs(5)).unwrap(),
            Ok(ThreadInputState::Sent)
        );
        assert_eq!(fake.calls_of("prompt_agent").len(), 1);
    }

    /// An input that arrives after its thread closed, or after another
    /// pane's opened, types nothing and is answered as closed, so the screen
    /// that sent it gets its words back.
    #[test]
    fn input_for_a_thread_that_is_no_longer_open_is_answered_as_closed() {
        let node = Arc::new(ScriptedNode::default());
        let mut runtime = runtime(&node);
        runtime.set_terminals(Arc::new(GrantingTerminals::default()) as _);
        let fake = crate::engine::fake::FakeEngine::start(|method, _| {
            panic!("nothing reaches the engine, asked {method}");
        });
        crate::runtime::delivery::tests::set_live(&mut runtime, Some(&fake));
        observe(&mut runtime, "idle", 1, "t1", true);
        node.answer(Ok(page(0, 100, false, vec![said("무엇을 할까요")])));
        open(&mut runtime);
        let generation = thread(&runtime).generation;
        runtime.close_session_thread();
        runtime.send_session_thread_input(ThreadInputPayload {
            generation,
            pane_id: "w1:p1".to_owned(),
            request_id: INPUT.to_owned(),
            text: "계속".to_owned(),
            paths: Vec::new(),
            bytes: 0,
            leftover: false,
        });
        assert!(fake.calls_of("prompt_agent").is_empty());
        assert_eq!(
            thread(&runtime)
                .input
                .map(|input| (input.request_id, input.state, input.reason)),
            Some((
                INPUT.to_owned(),
                ThreadInputState::Refused,
                Some("closed".to_owned())
            ))
        );
    }

    /// Words on their way when their thread closes are answered on the
    /// closed thread section, by their request id (mission-109 review round
    /// 3).
    #[test]
    fn an_input_answered_after_its_thread_closed_reaches_the_closed_thread() {
        let node = Arc::new(ScriptedNode::default());
        let mut runtime = runtime(&node);
        let terminals = Arc::new(GrantingTerminals::default());
        terminals
            .hold
            .store(true, std::sync::atomic::Ordering::SeqCst);
        runtime.set_terminals(Arc::clone(&terminals) as _);
        let fake = crate::engine::fake::FakeEngine::start(|method, _| {
            panic!("nothing reaches the engine, asked {method}");
        });
        crate::runtime::delivery::tests::set_live(&mut runtime, Some(&fake));
        observe(&mut runtime, "idle", 1, "t1", true);
        node.answer(Ok(page(0, 100, false, vec![said("무엇을 할까요")])));
        open(&mut runtime);
        let generation = thread(&runtime).generation;
        let shared = crate::runtime::tests::SharedRuntime::new(runtime);
        {
            let mut runtime = shared.lock().unwrap();
            runtime.worker_context = Some(RuntimeWorkerContext {
                runtime: shared.weak(),
                notifier: crate::handle::ChangeNotifier::noop(),
            });
            runtime.send_session_thread_input(ThreadInputPayload {
                generation,
                pane_id: "w1:p1".to_owned(),
                request_id: INPUT.to_owned(),
                text: "계속".to_owned(),
                paths: Vec::new(),
                bytes: 0,
                leftover: false,
            });
        }
        crate::runtime::tests::wait_for("the input's permit ask", || {
            terminals.held.lock().unwrap().is_some()
        });
        shared.lock().unwrap().close_session_thread();
        let grant = terminals.held.lock().unwrap().take().unwrap();
        grant(Ok(()));
        crate::runtime::tests::wait_for("the input's answer", || {
            thread(&shared.lock().unwrap())
                .input
                .is_some_and(|input| input.state != ThreadInputState::Sending)
        });
        let runtime = shared.lock().unwrap();
        assert_eq!(thread(&runtime).state, ThreadState::Closed);
        assert_eq!(
            thread(&runtime)
                .input
                .map(|input| (input.request_id, input.state, input.reason)),
            Some((
                INPUT.to_owned(),
                ThreadInputState::Refused,
                Some("closed".to_owned())
            ))
        );
        assert!(fake.calls_of("prompt_agent").is_empty());
    }

    /// Words on their way when their thread closes and opens again are
    /// answered through the thread that stands then, by their request id,
    /// and the answer stays across the next close and open, so the box that
    /// sent them is never left waiting (mission-109 review round 3).
    #[test]
    fn an_input_answered_after_its_thread_closed_and_opened_again_reaches_the_thread_that_stands() {
        let node = Arc::new(ScriptedNode::default());
        let mut runtime = runtime(&node);
        let terminals = Arc::new(GrantingTerminals::default());
        terminals
            .hold
            .store(true, std::sync::atomic::Ordering::SeqCst);
        runtime.set_terminals(Arc::clone(&terminals) as _);
        let fake = crate::engine::fake::FakeEngine::start(|method, _| {
            panic!("nothing reaches the engine, asked {method}");
        });
        crate::runtime::delivery::tests::set_live(&mut runtime, Some(&fake));
        observe(&mut runtime, "idle", 1, "t1", true);
        node.answer(Ok(page(0, 100, false, vec![said("무엇을 할까요")])));
        open(&mut runtime);
        let generation = thread(&runtime).generation;
        let shared = crate::runtime::tests::SharedRuntime::new(runtime);
        {
            let mut runtime = shared.lock().unwrap();
            runtime.worker_context = Some(RuntimeWorkerContext {
                runtime: shared.weak(),
                notifier: crate::handle::ChangeNotifier::noop(),
            });
            runtime.send_session_thread_input(ThreadInputPayload {
                generation,
                pane_id: "w1:p1".to_owned(),
                request_id: INPUT.to_owned(),
                text: "계속".to_owned(),
                paths: Vec::new(),
                bytes: 0,
                leftover: false,
            });
        }
        crate::runtime::tests::wait_for("the input's permit ask", || {
            terminals.held.lock().unwrap().is_some()
        });
        {
            let mut runtime = shared.lock().unwrap();
            runtime.close_session_thread();
            node.answer(Ok(page(0, 100, false, vec![said("무엇을 할까요")])));
            open(&mut runtime);
            assert_ne!(thread(&runtime).generation, generation);
        }
        let grant = terminals.held.lock().unwrap().take().unwrap();
        grant(Ok(()));
        let answered = |runtime: &Runtime| {
            thread(runtime)
                .input
                .map(|input| (input.request_id, input.state, input.reason))
        };
        let refused = Some((
            INPUT.to_owned(),
            ThreadInputState::Refused,
            Some("closed".to_owned()),
        ));
        crate::runtime::tests::wait_for("the input's answer", || {
            answered(&shared.lock().unwrap()) == refused
        });
        assert!(fake.calls_of("prompt_agent").is_empty());
        let mut runtime = shared.lock().unwrap();
        runtime.close_session_thread();
        assert_eq!(answered(&runtime), refused);
        node.answer(Ok(page(0, 100, false, vec![said("무엇을 할까요")])));
        open(&mut runtime);
        assert_eq!(answered(&runtime), refused);
    }

    /// A device thread's words go to that device's engine, addressed by the
    /// pane id the device knows, and never to this machine's.
    #[test]
    fn input_to_a_device_thread_reaches_the_pane_on_that_device() {
        let node = Arc::new(ScriptedNode::default());
        let mut runtime = runtime(&node);
        let terminals = Arc::new(GrantingTerminals::default());
        runtime.set_terminals(Arc::clone(&terminals) as _);
        let local = crate::engine::fake::FakeEngine::start(|method, _| {
            unreachable!("a device thread's input reached this machine's engine: {method}")
        });
        crate::runtime::delivery::tests::set_live(&mut runtime, Some(&local));
        let device = crate::engine::fake::FakeEngine::start(|method, _| {
            assert_eq!(method, "prompt_agent");
            crate::engine::fake::reply(())
        });
        runtime
            .snapshot
            .status
            .remote
            .push(crate::model::RemoteStatusSnapshot {
                target_id: "mini".to_owned(),
                state: "connected".to_owned(),
                message: None,
                session: None,
                files: crate::model::RemoteFileListSnapshot::idle(),
                catalog: Default::default(),
                unreachable_since_unix_ms: None,
            });
        runtime.install_remote_control(crate::live::RemoteControlContext::new(
            "mini",
            device.engine(),
            std::sync::Weak::new(),
            crate::handle::ChangeNotifier::noop(),
        ));
        let payload: SessionSnapshotPayload = serde_json::from_value(json!({
            "agents": [{"id": "worker", "pane_id": "w1:p1", "agent": "claude",
                "agent_status": "idle", "state_change_seq": 1, "lineage_session": "s",
                "agent_session": {"kind": "id", "value": SESSION}}],
            "panes": [{"pane_id": "w1:p1", "terminal_id": "t1"}],
        }))
        .unwrap();
        runtime.observe_delivery_laid("mini", &payload, None, None);
        let pane = "remote:mini:pane:w1:p1";
        runtime.open_session_thread(ThreadOpenPayload {
            pane_id: pane.to_owned(),
            pane_conversation: false,
        });
        let generation = thread(&runtime).generation;
        runtime.send_session_thread_input(ThreadInputPayload {
            generation,
            pane_id: pane.to_owned(),
            request_id: INPUT.to_owned(),
            text: "계속해".to_owned(),
            paths: Vec::new(),
            bytes: 0,
            leftover: false,
        });
        let sent = device.calls_of("prompt_agent");
        assert_eq!(sent.len(), 1, "{sent:?}");
        assert_eq!(sent[0]["target"], "w1:p1");
        assert_eq!(sent[0]["text"], "계속해");
        assert_eq!(
            terminals.permits.lock().unwrap().as_slice(),
            &[(pane.to_owned(), "계속해".len() + 1)]
        );
        assert_eq!(
            thread(&runtime).input.map(|input| input.state),
            Some(ThreadInputState::Sent)
        );
        // A switch reaches the device's engine the same way, as a letter, and
        // the device session shows the choice it made.
        runtime.switch_session_thread(ThreadSwitchPayload {
            generation,
            pane_id: pane.to_owned(),
            request_id: INPUT.to_owned(),
            model: Some("sonnet".to_owned()),
            effort: None,
        });
        let sent = device.calls_of("prompt_agent");
        assert_eq!(sent.len(), 2, "{sent:?}");
        assert_eq!(
            (&sent[1]["target"], &sent[1]["text"], &sent[1]["by"]),
            (&json!("w1:p1"), &json!("/model sonnet"), &json!("Letter"))
        );
        assert_eq!(model_of(&thread(&runtime).choice), Some("sonnet"));
    }

    /// A letter's addressee, a spawn's agent and a received letter's sender
    /// are placed by the live registration that answers to the name as
    /// written; an ended or unknown one is left to its name.
    #[test]
    fn the_sessions_a_page_names_are_placed_by_their_live_registration() {
        let record = |id: &str, name: &str, machine: &str, pane: &str, ended: bool| {
            crate::coordination::AgentRecord {
                id: id.into(),
                name: Some(name.into()),
                machine: machine.into(),
                host_scope: "scope".into(),
                native_machine: machine.into(),
                session: format!("{id}-session"),
                instance: pane.into(),
                pane: pane.into(),
                parent: None,
                origin: None,
                project: None,
                actor: crate::delivery::Actor {
                    pane_id: pane.into(),
                    name: name.into(),
                    kind: "claude".into(),
                    device_id: machine.into(),
                    session: crate::engine::tokens::session_digest(&format!("{id}-session")),
                },
                ended,
                ended_explicitly: false,
                terminal_id: None,
                forked: false,
                successor: None,
                end: None,
                said_at: None,
                child_turn: None,
            }
        };
        let ledger = Ledger {
            agents: vec![
                // A device's registration keeps the device's own pane id.
                record("agent-7", "review", "mini", "w2:p1", false),
                record("agent-9", "desk-conductor", "mac", "w1:p3", false),
                record("agent-42", "old", "mac", "w1:p4", true),
            ],
            ..Default::default()
        };
        let updates = vec![
            json!({"sessionUpdate": "user_message_chunk",
                "content": {"type": "text", "text": "다음 단계"},
                "_meta": {"hide": {"origin": "letter", "from": "desk-conductor"}}}),
            json!({"sessionUpdate": "tool_call", "toolCallId": "a", "kind": "execute",
                "title": "hide request send agent-7 --intent m:ask --body 봐줘"}),
            json!({"sessionUpdate": "tool_call", "toolCallId": "b", "kind": "execute",
                "title": "hide agent spawn --name old"}),
            json!({"sessionUpdate": "tool_call", "toolCallId": "c", "kind": "execute",
                "title": "hide request send nobody --intent m:ask"}),
        ];
        let parts = page_parts(&updates, &BTreeMap::new());
        let place = |pane: &str, machine: &str| ThreadSession {
            pane_id: pane.into(),
            machine: machine.into(),
            ..Default::default()
        };
        assert_eq!(
            page_sessions(&updates, &parts, &ledger, "mac"),
            BTreeMap::from([
                (
                    "agent-7".to_owned(),
                    place("remote:mini:pane:w2:p1", "mini")
                ),
                ("desk-conductor".to_owned(), place("w1:p3", "mac")),
            ])
        );
    }

    /// A doorbell's line names its sender by the title it showed, cut to the
    /// line's length, which no registration answers to: the sender is the
    /// one the letter that line rang for was sent by, and a line two
    /// senders' letters were rung with names neither.
    #[test]
    fn a_received_letter_whose_bell_cut_the_senders_title_is_placed_by_the_letter_it_rang_for() {
        let record = |id: &str, name: &str, pane: &str| -> crate::coordination::AgentRecord {
            serde_json::from_value(json!({
                "id": id, "name": name, "machine": "mac", "host_scope": "scope",
                "native_machine": "mac", "session": format!("{id}-session"), "instance": pane,
                "terminal_id": null, "pane": pane, "parent": null, "project": null,
                "actor": {"pane_id": pane, "name": name, "kind": "codex", "device_id": "mac",
                    "session": format!("{id}-session")},
                "ended": false
            }))
            .unwrap()
        };
        let letter = |id: u64, from: &str, line: &str| -> crate::delivery::ledger::Letter {
            let actor = json!({"pane_id": "w1:p1", "name": "lead", "kind": "claude",
                "device_id": "mac", "session": "s"});
            let mut letter: crate::delivery::ledger::Letter = serde_json::from_value(json!({
                "id": format!("letter-{id}"), "intent": format!("intent-{id}"),
                "sender": actor, "recipient": actor, "kind": "reply", "body": "b",
                "state": "delivered", "waiting_answer": false, "reply_to": null,
                "created_at_unix_ms": id, "finished_at_unix_ms": null,
                "bell_errors": 0, "bell_sent": true
            }))
            .unwrap();
            letter.from = Some(from.into());
            letter.bell_line = Some(line.into());
            letter
        };
        let cut = "Reply to letters via hide lette…";
        let ledger = Ledger {
            agents: vec![
                record("agent-5", "m115-rows-review", "w1:p5"),
                record("agent-6", "other", "w1:p6"),
            ],
            letters: vec![
                letter(1, "agent-5", &format!("🦉 {cut} 답장: 고쳤어요")),
                letter(
                    2,
                    "agent-5",
                    &format!("🦉 {cut} 답장: 고쳤어요 · hide inbox"),
                ),
                letter(3, "agent-5", &format!("🦉 {cut} 보고: 같은 줄")),
                letter(4, "agent-6", &format!("🦉 {cut} 보고: 같은 줄")),
            ],
            ..Default::default()
        };
        let received = |summary: &str| {
            json!({"sessionUpdate": "user_message_chunk",
                "content": {"type": "text", "text": "🦉"},
                "_meta": {"hide": {"origin": "letter", "from": cut, "kind": "reply", "summary": summary}}})
        };
        let place = ThreadSession {
            pane_id: "w1:p5".into(),
            machine: "mac".into(),
            ..Default::default()
        };
        let updates = [received("고쳤어요")];
        assert_eq!(
            page_sessions(&updates, &BTreeMap::new(), &ledger, "mac"),
            BTreeMap::from([(cut.to_owned(), place)])
        );
        let updates = [received("같은 줄")];
        assert_eq!(
            page_sessions(&updates, &BTreeMap::new(), &ledger, "mac"),
            BTreeMap::new()
        );
    }

    /// A reply's answer cut by the shell that ran it (the Conductor's
    /// `hide letter reply letter-56624 ... | head -c 20`, 2026-12-04) names
    /// no addressee, nor does the command: the page reader takes it from
    /// the letter the reply sent, while the ledger keeps it, and places it;
    /// a reply the ledger no longer keeps stays addressed to no one, and a
    /// send keeps the word it was given.
    #[test]
    fn a_reply_whose_answer_was_cut_is_addressed_by_the_letter_it_sent() {
        let record = |id: &str, name: &str, session: &str| -> crate::coordination::AgentRecord {
            serde_json::from_value(json!({
                "id": id, "name": name, "machine": "mac", "host_scope": "scope",
                "native_machine": "mac", "session": session, "instance": format!("w1:{id}"),
                "terminal_id": null, "pane": format!("w1:{id}"), "parent": null, "project": null,
                "actor": {"pane_id": format!("w1:{id}"), "name": name, "kind": "codex",
                    "device_id": "mac", "session": session},
                "ended": false
            }))
            .unwrap()
        };
        let letter = |id: &str, from: &str, to: &str, intent: &str, body: &str, reply_to: &str| {
            let sender = json!({"pane_id": "w1:p1", "name": "lead", "kind": "claude",
            "device_id": "mac", "session": crate::engine::tokens::session_digest(
                if from == "agent-1" { "lead-session" } else { "s9" }
            )});
            let mut letter: crate::delivery::ledger::Letter = serde_json::from_value(json!({
                "id": id, "intent": intent, "sender": sender, "recipient": sender,
                "kind": "reply", "body": body, "state": "delivered", "waiting_answer": false,
                "reply_to": reply_to, "created_at_unix_ms": 8, "finished_at_unix_ms": null,
                "bell_errors": 0, "bell_sent": true
            }))
            .unwrap();
            letter.from = Some(from.into());
            letter.to = Some(to.into());
            letter
        };
        // This conversation is agent-1's (native session `lead-session`).
        let mut first_recipient = record("agent-5", "bot-tile-working", "s5");
        first_recipient.ended = true;
        first_recipient.successor = Some("agent-6".into());
        let successor = record("agent-6", "bot-tile-next", "s6");
        let same_name = record("agent-12", "bot-tile-working", "s12");
        let mut first_reply = letter("letter-8", "agent-1", "agent-5", "ok", "OK", "letter-7");
        first_reply.state = crate::delivery::ledger::State::Pending;
        first_reply.hand_to("agent-6", successor.actor.clone());
        first_reply.hand_to("agent-12", same_name.actor.clone());
        assert_eq!(first_reply.to.as_deref(), Some("agent-12"));
        let retained = serde_json::to_value(first_reply).unwrap();
        let receipt = json!({"ok": true, "value": &retained}).to_string();
        assert_eq!(
            hide_session::thread::letter_addressee(&receipt).as_deref(),
            Some("agent-5")
        );
        let first_reply = serde_json::from_value(retained).unwrap();
        let mut later_same_call = letter("letter-11", "agent-1", "agent-6", "ok", "OK", "letter-7");
        later_same_call.created_at_unix_ms = 18;
        let ledger = Ledger {
            agents: vec![
                record("agent-1", "lead", "lead-session"),
                first_recipient,
                successor,
                record("agent-9", "other", "s9"),
                same_name,
            ],
            letters: vec![
                // Another session's reply under the same letter, key and words.
                letter("letter-20", "agent-9", "agent-9", "ok", "OK", "letter-7"),
                // Two replies of this session under one key, with other words:
                // the asker, then its successor.
                first_reply,
                letter(
                    "letter-9",
                    "agent-1",
                    "agent-6",
                    "ok",
                    "다시 OK",
                    "letter-7",
                ),
                // A reply sent under a key a later call reused, refused.
                letter("letter-10", "agent-1", "agent-5", "again", "OK", "letter-7"),
                later_same_call,
            ],
            ..Default::default()
        };
        let call = |id: &str, title: &str| json!({"sessionUpdate": "tool_call", "toolCallId": id, "kind": "execute", "title": title});
        let answer = |id: &str, text: &str| {
            json!({"sessionUpdate": "tool_call_update", "toolCallId": id, "status": "completed",
                "_meta": {"hide": {"at_ms": if id == "ambiguous" { 20 } else { 9 }}},
                "content": [{"type": "content", "content": {"type": "text", "text": text}}]})
        };
        let cut = r#"{"ok":true,"value":{"#;
        let updates = vec![
            call(
                "a",
                "hide letter reply letter-7 --intent ok --body OK 2>&1 | head -c 20",
            ),
            answer("a", cut),
            call(
                "a2",
                "hide letter reply letter-7 --intent ok --body '다시 OK' | head -c 20",
            ),
            answer("a2", cut),
            call(
                "b",
                "hide letter reply letter-3 --intent old --body OK 2>&1 | head -c 20",
            ),
            answer("b", cut),
            call(
                "c",
                "hide letter send review --kind request --intent ask --body 봐줘 | head -c 20",
            ),
            answer("c", cut),
            call("d", "hide letter reply letter-7 --body OK | head -c 20"),
            answer("d", cut),
            call(
                "e",
                "hide letter reply letter-7 --intent again --body OK | head -c 20",
            ),
            answer("e", r#"{"ok":false,"error":{"#),
            call(
                "running",
                "hide letter reply letter-7 --intent again --body OK",
            ),
            call(
                "ambiguous",
                "hide letter reply letter-7 --intent ok --body OK",
            ),
            answer("ambiguous", cut),
        ];
        let read = ReadPage::of(
            serde_json::from_value(page(0, 100, false, updates.clone())).unwrap(),
            &BTreeMap::new(),
            &[],
            Some(&ledger),
            "mac",
            ("mac", "lead-session"),
        );
        let to = |id: &str| match read.snapshot.parts.get(id) {
            Some(HideCall::Letter { to, .. }) => to.clone(),
            other => panic!("{id} is no letter: {other:?}"),
        };
        // Each reply by its own words, never the other session's.
        assert_eq!(to("a").as_deref(), Some("agent-5"));
        assert_eq!(to("a2").as_deref(), Some("agent-6"));
        // No letter of its own, no key, or refused: no one.
        assert_eq!(to("b"), None);
        assert_eq!(to("d"), None);
        assert_eq!(to("e"), None);
        assert_eq!(to("running"), None);
        assert_eq!(to("ambiguous"), None);
        assert_eq!(to("c").as_deref(), Some("review"));
        assert_eq!(
            read.snapshot.sessions.get("agent-5"),
            Some(&ThreadSession {
                machine: "mac".into(),
                name: Some("bot-tile-working".into()),
                ..Default::default()
            })
        );
        let starts = BTreeMap::from([
            (
                "ended".into(),
                HideCall::Spawn {
                    agent_id: Some("agent-5".into()),
                    name: Some("bot-tile-working".into()),
                    intent: None,
                },
            ),
            (
                "unknown".into(),
                HideCall::Spawn {
                    agent_id: None,
                    name: Some("bot-tile-working".into()),
                    intent: None,
                },
            ),
        ]);
        let starts = page_sessions(&[], &starts, &ledger, "mac");
        assert_eq!(starts.len(), 1);
        assert_eq!(starts["agent-5"].pane_id, "");
        // Loading the older call after the newer result keeps the same
        // addressee and uses the result's time to exclude a later send.
        let newer = Arc::new(ThreadPageSnapshot {
            updates: vec![answer("a", cut)],
            record: read.snapshot.record.clone(),
            ..Default::default()
        });
        let older = ReadPage::of(
            serde_json::from_value(page(0, 100, false, vec![updates[0].clone()])).unwrap(),
            &BTreeMap::new(),
            &[newer],
            Some(&ledger),
            "mac",
            ("mac", "lead-session"),
        );
        assert!(matches!(older.snapshot.parts.get("a"),
            Some(HideCall::Letter { to: Some(to), .. }) if to == "agent-5"
        ));
        assert_eq!(older.snapshot.updates.len(), 1);
        // Read as another session's conversation, the same calls take none
        // of these letters.
        let other = ReadPage::of(
            serde_json::from_value(page(0, 100, false, updates)).unwrap(),
            &BTreeMap::new(),
            &[],
            Some(&ledger),
            "mac",
            ("mac", "s5"),
        );
        assert!(matches!(
            other.snapshot.parts.get("a"),
            Some(HideCall::Letter { to: None, .. })
        ));
    }

    /// A reply's call and its cut answer read on two pages: the answer's page
    /// carries the reply again, so the ledger addresses it there.
    #[test]
    fn a_reply_whose_cut_answer_comes_on_a_later_page_is_addressed_there() {
        let call = json!({"sessionUpdate": "tool_call", "toolCallId": "a", "kind": "execute",
            "title": "hide letter reply letter-7 --intent ok --body OK | head -c 20"});
        let first = page_parts(&[call], &BTreeMap::new());
        let answer = json!({"sessionUpdate": "tool_call_update", "toolCallId": "a", "status": "completed",
            "content": [{"type": "content", "content": {"type": "text", "text": "{\"ok\":true,\"value\":{"}}]});
        let later = page_parts(std::slice::from_ref(&answer), &first);
        assert!(matches!(
            later.get("a"),
            Some(HideCall::Letter { to: None, reply_to: Some(answered), intent: Some(intent), .. })
                if answered == "letter-7" && intent == "ok"
        ));
        // A refused answer carries it with no key, so nothing addresses it.
        let refused = json!({"sessionUpdate": "tool_call_update", "toolCallId": "a", "status": "completed",
            "content": [{"type": "content", "content": {"type": "text", "text": "{\"ok\":false,\"error\":{"}}]});
        assert!(matches!(
            page_parts(&[refused], &first).get("a"),
            Some(HideCall::Letter { intent: None, .. })
        ));
    }

    /// A command is read in the shell the session's machine marked on it:
    /// PowerShell's `&` calls the bundled `hide` and `\` separates names,
    /// where a POSIX shell's `&` backgrounds and `\` escapes; an unmarked
    /// call came from a reader before the mark and is read as POSIX, and a
    /// mark this build does not know draws no part.
    #[test]
    fn a_hide_command_call_is_read_in_the_shell_its_call_is_marked_with() {
        let title = r"& 'C:\Hide\hide.exe' file open .\out.png";
        let call = |id: &str, shell: Option<&str>| {
            let mut update = json!({"sessionUpdate": "tool_call", "toolCallId": id,
                "kind": "execute", "title": title});
            if let Some(shell) = shell {
                update["_meta"] = json!({"hide": {"shell": shell}});
            }
            update
        };
        let view = |target: &str| HideCall::View {
            view: hide_session::thread::ViewKind::File,
            target: target.to_owned(),
            view_id: None,
        };
        let parts = page_parts(
            &[
                call("ps", Some("powershell")),
                call("sh", Some("posix")),
                call("old", None),
                call("new", Some("nushell")),
            ],
            &BTreeMap::new(),
        );
        assert_eq!(
            parts,
            BTreeMap::from([
                ("ps".to_owned(), view(r".\out.png")),
                ("sh".to_owned(), view(".out.png")),
                ("old".to_owned(), view(".out.png")),
            ])
        );
    }

    #[test]
    fn a_hide_command_call_is_named_as_its_part_and_a_spawn_takes_its_agent_from_a_later_page() {
        let first = vec![
            json!({"sessionUpdate": "tool_call", "toolCallId": "a", "kind": "execute",
                "title": "hide agent spawn --name review --intent m:review"}),
            json!({"sessionUpdate": "tool_call", "toolCallId": "b", "kind": "execute",
                "title": "cargo test"}),
            json!({"sessionUpdate": "tool_call", "toolCallId": "c", "kind": "read",
                "title": "hide task set"}),
        ];
        let parts = page_parts(&first, &BTreeMap::new());
        assert_eq!(
            parts,
            BTreeMap::from([(
                "a".to_owned(),
                HideCall::Spawn {
                    name: Some("review".to_owned()),
                    intent: Some("m:review".to_owned()),
                    agent_id: None,
                }
            )])
        );
        let later = vec![
            json!({"sessionUpdate": "tool_call_update", "toolCallId": "a",
            "status": "completed", "content": [{"type": "content", "content": {"type": "text",
            "text": "{\"ok\":true,\"result\":{\"id\":\"agent-42\"}}"}}]}),
        ];
        assert_eq!(
            page_parts(&later, &parts).get("a"),
            Some(&HideCall::Spawn {
                name: Some("review".to_owned()),
                intent: Some("m:review".to_owned()),
                agent_id: Some("agent-42".to_owned()),
            })
        );
    }

    /// A letter's part takes its addressee from the answer its call printed
    /// (a real one, from a Codex CLI session's record; a send prints the same
    /// letter): a reply, which names only the letter it answers, and a send
    /// to a pane id, which the session list does not read. A refused letter
    /// keeps what its command named.
    #[test]
    fn a_letters_part_takes_its_addressee_from_the_answer_it_printed() {
        let call = |id: &str, title: &str| json!({"sessionUpdate": "tool_call", "toolCallId": id, "kind": "execute", "title": title});
        let answer = |id: &str, text: &str| {
            json!({"sessionUpdate": "tool_call_update", "toolCallId": id, "status": "completed",
                "content": [{"type": "content", "content": {"type": "text", "text": text}}]})
        };
        let letter = |to: Option<&str>, kind: &str, reply_to: Option<&str>| HideCall::Letter {
            to: to.map(str::to_owned),
            body: Some("notes.md 첫 줄은 정확해요.".to_owned()),
            letter_kind: Some(kind.to_owned()),
            reply_to: reply_to.map(str::to_owned),
            intent: None,
        };
        let printed = include_str!("../../tests/fixtures/letter-reply-answer.txt");
        let refused = "{\"ok\":false,\"reason\":\"letter_not_found\"}";
        let reply = "hide letter reply letter-7 --intent m:a --body 'notes.md 첫 줄은 정확해요.'";
        let send = "hide letter send h2:p3 --kind request --intent m:b --body 'notes.md 첫 줄은 정확해요.'";
        let parts = page_parts(
            &[
                call("a", reply),
                answer("a", printed),
                call("b", reply),
                answer("b", refused),
                call("c", send),
                answer("c", printed),
                call("d", send),
                answer("d", refused),
            ],
            &BTreeMap::new(),
        );
        assert_eq!(
            parts.get("a"),
            Some(&letter(Some("agent-1"), "reply", Some("letter-7")))
        );
        assert_eq!(
            parts.get("b"),
            Some(&letter(None, "reply", Some("letter-7")))
        );
        assert_eq!(
            parts.get("c"),
            Some(&letter(Some("agent-1"), "request", None))
        );
        assert_eq!(
            parts.get("d"),
            Some(&letter(Some("h2:p3"), "request", None))
        );
    }

    /// A View part is found by the id its call's answer named, which may come
    /// on a later page than the call; a refused open keeps the words alone.
    #[test]
    fn an_open_calls_part_takes_the_view_id_its_answer_named() {
        let call = |id: &str, title: &str| json!({"sessionUpdate": "tool_call", "toolCallId": id, "kind": "execute", "title": title});
        let answer = |id: &str, text: &str| {
            json!({"sessionUpdate": "tool_call_update", "toolCallId": id, "status": "completed",
                "content": [{"type": "content", "content": {"type": "text", "text": text}}]})
        };
        let view = |target: &str, view_id: Option<&str>| HideCall::View {
            view: hide_session::thread::ViewKind::Browser,
            target: target.to_owned(),
            view_id: view_id.map(str::to_owned),
        };
        let first = page_parts(
            &[
                call("a", "hide browser open agents/runs/copy-pos/index.html"),
                call(
                    "b",
                    "hide browser open github.com/with-hide/hide/pull/2529/files",
                ),
            ],
            &BTreeMap::new(),
        );
        let later = page_parts(
            &[
                answer(
                    "a",
                    "{\"type\":\"workspace_result\",\"ok\":true,\"result\":{\"view_id\":\"v7\"}}",
                ),
                answer("b", "{\"ok\":false,\"reason\":\"browser_unsupported\"}"),
            ],
            &first,
        );
        assert_eq!(
            later,
            BTreeMap::from([(
                "a".to_owned(),
                view("agents/runs/copy-pos/index.html", Some("v7"))
            )])
        );
        assert_eq!(
            first.get("b"),
            Some(&view("github.com/with-hide/hide/pull/2529/files", None))
        );
    }

    const SECOND: &str = "5a2d3c4b-6e7f-4a81-9bac-1d2e3f4a5b6c";

    fn send_words(runtime: &mut Runtime, generation: u64, request: &str, text: &str) {
        runtime.send_session_thread_input(ThreadInputPayload {
            generation,
            pane_id: "w1:p1".to_owned(),
            request_id: request.to_owned(),
            text: text.to_owned(),
            paths: Vec::new(),
            bytes: 0,
            leftover: false,
        });
    }

    fn waiting(runtime: &Runtime) -> Vec<String> {
        thread(runtime)
            .queue
            .map(|queue| queue.lines.into_iter().map(|line| line.text).collect())
            .unwrap_or_default()
    }

    /// The engine reports the agent at `status` under `seq`, the session read
    /// settled and nothing waiting for the operator; the open thread reads
    /// what it wrote.
    fn moved(runtime: &mut Runtime, node: &ScriptedNode, status: &str, seq: u64) {
        node.answer(Ok(page(100, 100 + seq, false, vec![said("…")])));
        observe(runtime, status, seq, "t1", true);
        crate::runtime::delivery::tests::read_nothing_waits(
            runtime.delivery_observations.get_mut("w1:p1").unwrap(),
        );
    }

    fn queued_runtime(
        node: &Arc<ScriptedNode>,
    ) -> (Runtime, Arc<crate::engine::fake::FakeEngine<'static>>, u64) {
        let mut runtime = runtime(node);
        runtime.set_terminals(Arc::new(GrantingTerminals::default()) as _);
        let fake = crate::engine::fake::FakeEngine::start(|method, _| {
            assert!(
                matches!(method, "prompt_agent" | "interrupt_agent"),
                "{method}"
            );
            crate::engine::fake::reply(())
        });
        crate::runtime::delivery::tests::set_live(&mut runtime, Some(&fake));
        observe(&mut runtime, "working", 1, "t1", true);
        node.answer(Ok(page(0, 100, false, vec![said("일하는 중")])));
        open(&mut runtime);
        let generation = thread(&runtime).generation;
        send_words(&mut runtime, generation, INPUT, "테스트도 돌려 줘");
        send_words(&mut runtime, generation, SECOND, "끝나면 PR 열어 줘");
        (runtime, fake, generation)
    }

    /// A queued send and a stop each answer their requester, even when the
    /// display only retains the last outcome (pane conversation CR-06 and
    /// desk-queue B1, B10, B12).
    #[test]
    fn queued_input_and_interrupt_complete_independently_of_the_display() {
        let node = Arc::new(ScriptedNode::default());
        let (mut runtime, fake, generation) = queued_runtime(&node);
        let (send_tx, send_rx) = std::sync::mpsc::channel();
        runtime.send_session_thread_input_answered(
            ThreadInputPayload {
                generation,
                pane_id: "w1:p1".to_owned(),
                request_id: INPUT.to_owned(),
                text: "one more line".to_owned(),
                paths: Vec::new(),
                bytes: 0,
                leftover: false,
            },
            Some(Arc::new(move |answer| send_tx.send(answer).unwrap())),
        );
        let (stop_tx, stop_rx) = std::sync::mpsc::channel();
        runtime.interrupt_session_thread_answered(
            crate::runtime::ThreadInterruptPayload {
                generation,
                pane_id: "w1:p1".to_owned(),
                request_id: SECOND.to_owned(),
            },
            Some(Arc::new(move |answer| stop_tx.send(answer).unwrap())),
        );
        assert_eq!(thread(&runtime).input.unwrap().request_id, SECOND);
        assert_eq!(send_rx.try_recv().unwrap(), Ok(ThreadInputState::Queued));
        assert_eq!(stop_rx.try_recv().unwrap(), Ok(ThreadInputState::Sent));
        assert!(fake.calls_of("prompt_agent").is_empty());
        assert_eq!(fake.calls_of("interrupt_agent").len(), 1);

        let (closed_tx, closed_rx) = std::sync::mpsc::channel();
        runtime.interrupt_session_thread_answered(
            crate::runtime::ThreadInterruptPayload {
                generation: generation + 1,
                pane_id: "w1:p1".to_owned(),
                request_id: INPUT.to_owned(),
            },
            Some(Arc::new(move |answer| closed_tx.send(answer).unwrap())),
        );
        assert_eq!(closed_rx.try_recv().unwrap(), Err("closed"));
        assert_eq!(fake.calls_of("interrupt_agent").len(), 1);
    }

    /// The open conversation says of its waiting line that it goes when the
    /// mission the operator stopped goes on, from the stop to its end.
    #[test]
    fn a_waiting_line_says_it_waits_for_a_stopped_mission() {
        let node = Arc::new(ScriptedNode::default());
        let (mut runtime, _fake, _) = queued_runtime(&node);
        moved(&mut runtime, &node, "idle", 2);
        let halted = |runtime: &Runtime| thread(runtime).queue.unwrap().halted;
        let agent = runtime.delivery_observations["w1:p1"].actor.clone();
        runtime.stopped_mission_for_test(&agent);
        assert!(runtime.mission_go_on_event("mission-9", 1, ""));
        assert!(!halted(&runtime));
        assert!(runtime.mission_halt_event("mission-9"));
        assert!(halted(&runtime));
        let key = runtime.missions.book.missions[0].halt.as_ref().unwrap().key;
        assert!(runtime.mission_go_on_event("mission-9", key, ""));
        assert!(!halted(&runtime));
    }

    /// PRD desk-queue B1-B3, B29: words sent while the agent works are typed
    /// into nothing, wait in the pane's line in order, and go one at a time
    /// as the agent rests, as a letter's bell is typed; a letter's bell
    /// waits behind them.
    #[test]
    fn words_sent_while_the_agent_works_wait_and_go_one_at_a_time_at_its_rests() {
        let node = Arc::new(ScriptedNode::default());
        let (mut runtime, fake, _) = queued_runtime(&node);
        assert!(
            fake.calls_of("prompt_agent").is_empty(),
            "nothing is typed into a working agent"
        );
        assert_eq!(
            thread(&runtime).input.map(|input| input.state),
            Some(ThreadInputState::Queued),
            "the box lets the words go as it does sent ones"
        );
        assert_eq!(waiting(&runtime), ["테스트도 돌려 줘", "끝나면 PR 열어 줘"]);
        assert_eq!(
            thread(&runtime).queue.map(|queue| queue.state),
            Some(crate::model::InputQueueState::Waiting)
        );
        assert!(runtime.input_queue_waits("w1:p1"), "a letter's bell waits");

        moved(&mut runtime, &node, "idle", 2);
        runtime.send_queued_lines(unix_milliseconds());
        let sent = fake.calls_of("prompt_agent");
        assert_eq!(sent.len(), 1, "{sent:?}");
        assert_eq!(sent[0]["text"], "테스트도 돌려 줘");
        assert_eq!(
            sent[0]["by"], "Letter",
            "typed only at rest, as a letter is"
        );
        assert_eq!(waiting(&runtime), ["끝나면 PR 열어 줘"]);
        runtime.send_queued_lines(unix_milliseconds());
        assert_eq!(
            fake.calls_of("prompt_agent").len(),
            1,
            "the next waits for the turn the first starts"
        );
        assert!(
            !thread(&runtime).queue.unwrap().stalled,
            "a line whose turn is coming offers no ▶"
        );

        moved(&mut runtime, &node, "working", 3);
        runtime.send_queued_lines(unix_milliseconds());
        assert_eq!(fake.calls_of("prompt_agent").len(), 1, "never into a turn");
        moved(&mut runtime, &node, "idle", 4);
        runtime.send_queued_lines(unix_milliseconds());
        let sent = fake.calls_of("prompt_agent");
        assert_eq!(sent.len(), 2);
        assert_eq!(sent[1]["text"], "끝나면 PR 열어 줘");
        assert!(
            thread(&runtime).queue.is_none(),
            "the last line gone, the group goes"
        );
        assert!(!runtime.input_queue_waits("w1:p1"));
    }

    /// Review round 1 (words-back O2): a waiting line that meets words in
    /// the terminal's input at the agent's rest is typed over nothing: it
    /// stays first in the pane's line, the line pauses, and the strip says
    /// why, as a send from the box does (`runtime/leftover.rs`).
    #[test]
    fn a_waiting_line_that_meets_words_left_in_the_terminal_stays_and_pauses_the_line() {
        const TYPED: &str =
            include_str!("../../../hide-agent-adapter/tests/fixtures/composer/claude-1-typed.ansi");
        let node = Arc::new(ScriptedNode::default());
        let mut runtime = runtime(&node);
        runtime.set_terminals(Arc::new(GrantingTerminals::default()) as _);
        let fake = crate::engine::fake::FakeEngine::start(|method, _| match method {
            "read_screen" => crate::engine::fake::reply(crate::engine::PaneText {
                text: TYPED.to_owned(),
                truncated: false,
            }),
            other => panic!("only a read, got {other}"),
        });
        crate::runtime::delivery::tests::set_live(&mut runtime, Some(&fake));
        observe(&mut runtime, "working", 1, "t1", true);
        crate::runtime::delivery::tests::trust_claude(&mut runtime, "2.1.0");
        node.answer(Ok(page(0, 100, false, vec![said("일하는 중")])));
        open(&mut runtime);
        let generation = thread(&runtime).generation;
        send_words(&mut runtime, generation, INPUT, "테스트도 돌려 줘");
        assert_eq!(waiting(&runtime), ["테스트도 돌려 줘"]);

        moved(&mut runtime, &node, "idle", 2);
        runtime.send_queued_lines(unix_milliseconds());
        assert!(
            fake.calls_of("prompt_agent").is_empty(),
            "typed over nothing"
        );
        assert_eq!(fake.calls_of("read_screen").len(), 1);
        assert_eq!(
            waiting(&runtime),
            ["테스트도 돌려 줘"],
            "the line stays first"
        );
        assert_eq!(
            thread(&runtime).queue.map(|queue| queue.state),
            Some(crate::model::InputQueueState::Paused)
        );
        assert_eq!(
            thread(&runtime).leftover,
            Some(crate::model::ThreadLeftover {
                text: "hello 안녕하세요".to_owned(),
                refused: true,
            })
        );
        runtime.send_queued_lines(unix_milliseconds());
        assert_eq!(
            fake.calls_of("read_screen").len(),
            1,
            "a paused line reads nothing"
        );
    }

    /// mission-115 plain-folder: a task start whose agent took no input
    /// within the wait (agy at its folder trust question) leaves its first
    /// prompt in that pane's line, the operator's own words: nothing is
    /// typed while the agent asks, it is typed once when the agent rests,
    /// though the agent has no session before that first input, and never
    /// into the agent of another pane; ✕ keeps it from going at all.
    #[test]
    fn a_first_prompt_past_the_wait_waits_in_its_panes_line_and_goes_once_at_rest() {
        let node = Arc::new(ScriptedNode::default());
        // agy names no session before its first prompt; Claude Code started
        // with its prompt typed (a batch launcher, a command line past its
        // limit) names one at its start, which no read has settled.
        for session in [None, Some("claude-session")] {
            for removed in [false, true] {
                first_prompt_waits(&node, session, removed);
            }
        }
    }

    /// A start's first prompt waiting in its pane's line, with the engine
    /// that refuses a letter's typing while `asking` and keeps what it took.
    struct StartLine {
        runtime: Runtime,
        fake: Arc<crate::engine::fake::FakeEngine<'static>>,
        asking: Arc<std::sync::atomic::AtomicBool>,
        typed: Arc<Mutex<Vec<Value>>>,
        session: Option<&'static str>,
        line: u64,
    }

    impl StartLine {
        fn kind(&self) -> &'static str {
            if self.session.is_some() {
                "claude"
            } else {
                "agy"
            }
        }

        /// The engine reads the start's agent in w1:p1 `status`, and an
        /// agent of the same kind beside it in w1:p2 at rest.
        fn observe(&mut self, status: &str, seq: u64) {
            let kind = self.kind();
            let mut agent = json!({"id": "task-agent", "pane_id": "w1:p1", "agent": kind,
                "agent_status": status, "state_change_seq": seq, "cwd": "/tmp/plain"});
            if let Some(session) = self.session {
                agent["lineage_session"] = json!(session);
                agent["agent_session"] = json!({"kind": "id", "value": session});
            }
            let payload: SessionSnapshotPayload = serde_json::from_value(json!({
                "agents": [agent,
                    {"id": "beside", "pane_id": "w1:p2", "agent": kind,
                     "agent_status": "idle", "state_change_seq": 1, "cwd": "/tmp/plain"}],
                "panes": [{"pane_id": "w1:p1", "terminal_id": "t1"},
                          {"pane_id": "w1:p2", "terminal_id": "t2"}],
            }))
            .unwrap();
            self.runtime
                .observe_delivery_laid(crate::node::TEST_NODE, &payload, None, None);
        }

        /// The agent's prompt hook reports a prompt it took, through the
        /// pane's own pull, before the engine shows the session that turn
        /// began.
        fn prompt_hook(&mut self) {
            let actor = self.runtime.delivery_observations["w1:p1"].actor.clone();
            let context = crate::workspace_control::Context {
                device_id: crate::node::TEST_NODE.into(),
                workspace_id: "workspace".into(),
                checkout_id: "checkout".into(),
                checkout_path: "/tmp/plain".into(),
            };
            let _ = self.runtime.prepare_as(
                crate::node::TEST_NODE,
                "w1:p1",
                context,
                crate::delivery::worker::Proven::Now,
                actor,
                crate::delivery::Command::Pull {
                    prompt_digest: Some(hide_agent_hooks::delivery::prompt_digest("by hand")),
                    session: Some("first-session".into()),
                    point: hide_node_link::panes::PullPoint::Prompt,
                    bundle: true,
                },
            );
        }

        fn typed(&self) -> Vec<Value> {
            self.typed.lock().unwrap().clone()
        }

        fn waiting(&self) -> usize {
            self.runtime
                .input_queue_snapshot("w1:p1")
                .map_or(0, |line| line.lines.len())
        }
    }

    /// Starts an agent in w1:p1 at its folder trust question, whose first
    /// prompt was not typed in the start's wait.
    fn start_line(node: &Arc<ScriptedNode>, session: Option<&'static str>) -> StartLine {
        use std::sync::atomic::{AtomicBool, Ordering};
        let mut runtime = runtime(node);
        runtime.set_terminals(Arc::new(GrantingTerminals::default()) as _);
        let asking = Arc::new(AtomicBool::new(true));
        let typed = Arc::new(Mutex::new(Vec::<Value>::new()));
        let fake = crate::engine::fake::FakeEngine::start({
            let (asking, typed) = (Arc::clone(&asking), Arc::clone(&typed));
            move |method, params| {
                assert_eq!(method, "prompt_agent");
                if asking.load(Ordering::SeqCst) {
                    return crate::engine::fake::refused("agent_not_ready", "settling");
                }
                typed.lock().unwrap().push(params.clone());
                crate::engine::fake::reply(())
            }
        });
        crate::runtime::delivery::tests::set_live(&mut runtime, Some(&fake));
        let mut start = StartLine {
            runtime,
            fake,
            asking,
            typed,
            session,
            line: 0,
        };
        start.observe("blocked", 1);
        let kind = start.kind();
        let runtime = &mut start.runtime;
        let id = runtime
            .begin_task_operation(
                "agent_start",
                Some("/tmp/plain".into()),
                None,
                None,
                Some(kind.into()),
            )
            .unwrap();
        runtime.set_task_agent_launch(
            id,
            Some("Ask me which file to create".into()),
            Vec::new(),
            Default::default(),
            None,
        );
        assert!(runtime.ingest_task_operation_result(
            id,
            Ok(crate::worktree_control::WorktreeTaskOutcome {
                path: "/tmp/plain".into(),
                pane_id: "w1:p1".into(),
                created_tab_id: None,
                purpose_error: None,
                unconfirmed_purpose_token: None,
                issue_error: None,
                shell: crate::agent_start::ShellStart::Plain,
            }),
        ));
        assert!(runtime.ingest_task_agent_result(
            id,
            crate::worktree_control::TaskAgentOutcome::Waiting(None),
        ));
        let operation = runtime.snapshot.task_operation.clone().unwrap();
        assert_eq!(operation.agent_phase.as_deref(), Some("started"));
        assert_eq!(operation.agent_reason, None, "no notice: the prompt waits");
        let line = runtime
            .input_queue_snapshot("w1:p1")
            .expect("the pane's line");
        assert_eq!(line.lines.len(), 1);
        assert_eq!(line.lines[0].text, "Ask me which file to create");
        assert!(runtime.input_queue_snapshot("w1:p2").is_none());
        start.line = line.lines[0].id;
        start
    }

    fn first_prompt_waits(node: &Arc<ScriptedNode>, session: Option<&'static str>, removed: bool) {
        use std::sync::atomic::Ordering;
        let mut start = start_line(node, session);
        // While the engine holds the agent at its question nothing is tried,
        // however long it asks.
        let mut now = unix_milliseconds();
        for seq in [1, 2] {
            start.observe("blocked", seq);
            start.runtime.send_queued_lines(now);
            now += 3_000;
        }
        assert!(
            start.fake.calls_of("prompt_agent").is_empty(),
            "no try while the agent asks"
        );
        if removed {
            start
                .runtime
                .input_queue_event(crate::runtime::input_queue::QueueEvent::Remove(
                    serde_json::from_value(json!({"pane_id": "w1:p1", "id": start.line})).unwrap(),
                ));
        }
        // The question answered: the engine refuses while the agent settles,
        // then takes input, whatever the session's read says and whatever
        // was typed at the question.
        start.observe("idle", 3);
        start.runtime.send_queued_lines(now);
        start.asking.store(false, Ordering::SeqCst);
        start.runtime.send_queued_lines(now + 3_000);
        start.runtime.send_queued_lines(now + 6_000);
        let sent = start.typed();
        if removed {
            assert!(sent.is_empty(), "a removed prompt never goes: {sent:?}");
        } else {
            assert_eq!(
                start.fake.calls_of("prompt_agent").len(),
                2,
                "refused, then taken"
            );
            assert_eq!(sent.len(), 1, "once: {sent:?}");
            assert_eq!(sent[0]["text"], "Ask me which file to create");
            assert_eq!(sent[0]["target"], "w1:p1");
            assert_eq!(sent[0]["by"], "Letter");
        }
        assert_eq!(start.waiting(), 0);
        if session.is_some() {
            // The operator's own words still wait for the rest verdict: a
            // session whose read has not settled holds them.
            start
                .runtime
                .queue_input("w1:p1", "and then?".into(), Vec::new(), 0, String::new())
                .unwrap();
            start.observe("idle", 4);
            start.runtime.send_queued_lines(now + 9_000);
            assert_eq!(start.typed().len(), usize::from(!removed));
            assert_eq!(start.waiting(), 1);
        }
    }

    /// A start prompt is the start's until the agent's prompt hook reports
    /// its first turn, even before the engine shows that turn's session; a
    /// screen read as working is no turn. A first message typed by hand
    /// makes it an ordinary line, which waits for the rest a line goes at.
    /// A paused start prompt's 보내기 sends it as the line would, on the
    /// engine's state.
    #[test]
    fn a_start_prompt_ends_at_the_agents_prompt_hook_and_a_paused_one_sends_on_the_engines_state() {
        use std::sync::atomic::Ordering;
        let node = Arc::new(ScriptedNode::default());
        // A start screen the engine reads as working before any turn is no
        // turn: the prompt stays the start's and goes once input is taken.
        let mut start = start_line(&node, None);
        start.asking.store(false, Ordering::SeqCst);
        start.observe("working", 2);
        start.runtime.send_queued_lines(unix_milliseconds());
        start.observe("idle", 3);
        start.runtime.send_queued_lines(unix_milliseconds() + 3_000);
        assert_eq!(start.typed().len(), 1);
        assert_eq!(start.waiting(), 0);

        // The operator typed a first message by hand: the agent's prompt
        // hook ends the mark, and the line waits as the operator's words.
        let mut start = start_line(&node, None);
        start.asking.store(false, Ordering::SeqCst);
        start.prompt_hook();
        start.observe("working", 2);
        start.runtime.send_queued_lines(unix_milliseconds());
        start.observe("idle", 3);
        start.runtime.send_queued_lines(unix_milliseconds() + 3_000);
        assert!(
            start.typed().is_empty(),
            "an ordinary line waits for a record"
        );
        assert_eq!(start.waiting(), 1);

        let mut start = start_line(&node, None);
        start.asking.store(false, Ordering::SeqCst);
        assert!(start.runtime.input_queue.queues.pause("w1:p1"));
        let line = start.line;
        let send = || {
            crate::runtime::input_queue::QueueEvent::Send(
                serde_json::from_value(json!({"pane_id": "w1:p1", "id": line})).unwrap(),
            )
        };
        let event = send();
        start.runtime.input_queue_event(event);
        assert!(start.typed().is_empty(), "not while the agent asks");
        start.observe("idle", 2);
        let event = send();
        start.runtime.input_queue_event(event);
        assert_eq!(start.typed().len(), 1);
        assert_eq!(start.waiting(), 0);
    }

    /// A line whose typing the engine keeps refusing in one state pauses
    /// after `NOT_NOW_TRIES` as refused, with its reason and 보내기, which
    /// tries it once more on the same verdict, so a start screen passed late
    /// in the same state still lets the operator send it.
    #[test]
    fn a_line_refused_in_one_state_pauses_with_its_reason_and_sends_on_the_same_verdict() {
        use std::sync::atomic::Ordering;
        let node = Arc::new(ScriptedNode::default());
        let mut start = start_line(&node, None);
        start.observe("idle", 2);
        let mut now = unix_milliseconds();
        for _ in 0..40 {
            start.runtime.send_queued_lines(now);
            now += 3_000;
        }
        assert_eq!(
            start.fake.calls_of("prompt_agent").len(),
            15,
            "then no more"
        );
        let line = start.runtime.input_queue_snapshot("w1:p1").unwrap();
        assert_eq!(line.state, crate::model::InputQueueState::Paused);
        assert_eq!(
            line.lines[0].failure,
            Some(crate::input_queue::Failure::Refused)
        );
        // The agent takes input in the same state; the operator sends it.
        start.asking.store(false, Ordering::SeqCst);
        start
            .runtime
            .input_queue_event(crate::runtime::input_queue::QueueEvent::Send(
                serde_json::from_value(json!({"pane_id": "w1:p1", "id": start.line})).unwrap(),
            ));
        assert_eq!(start.typed().len(), 1);
        assert_eq!(start.waiting(), 0);
    }

    /// ✕ on a line the engine refused takes its wait with it: the line
    /// behind it is tried at once.
    #[test]
    fn the_line_behind_a_removed_one_is_tried_at_once() {
        let node = Arc::new(ScriptedNode::default());
        let mut start = start_line(&node, None);
        let behind = start
            .runtime
            .queue_start_input("w1:p1", "and this".into())
            .unwrap();
        start.observe("idle", 2);
        let now = unix_milliseconds();
        start.runtime.send_queued_lines(now);
        assert_eq!(start.fake.calls_of("prompt_agent").len(), 1, "refused");
        start
            .runtime
            .input_queue_event(crate::runtime::input_queue::QueueEvent::Remove(
                serde_json::from_value(json!({"pane_id": "w1:p1", "id": start.line})).unwrap(),
            ));
        start.runtime.send_queued_lines(now);
        let calls = start.fake.calls_of("prompt_agent");
        assert_eq!(calls.len(), 2, "the next is tried at once: {calls:?}");
        assert_eq!(calls[1]["text"], "and this");
        assert_ne!(behind, start.line);
    }

    /// PRD desk-queue B10, B14-B16: ■ types the agent's interrupt keys and
    /// pauses the line, which then goes only by a line's 보내기 (that line
    /// alone) or 이어 보내기.
    #[test]
    fn a_stop_pauses_the_line_until_a_line_is_sent_or_it_resumes() {
        let node = Arc::new(ScriptedNode::default());
        let (mut runtime, fake, generation) = queued_runtime(&node);
        runtime.input_queue_event(crate::runtime::input_queue::QueueEvent::Interrupt(
            crate::runtime::input_queue::ThreadInterruptPayload {
                generation,
                pane_id: "w1:p1".to_owned(),
                request_id: INPUT.to_owned(),
            },
        ));
        let keys = fake.calls_of("interrupt_agent");
        assert_eq!(keys.len(), 1, "{keys:?}");
        assert_eq!(keys[0]["keys"], json!(["esc"]));
        assert_eq!(
            thread(&runtime).queue.map(|queue| queue.state),
            Some(crate::model::InputQueueState::Paused)
        );

        moved(&mut runtime, &node, "idle", 2);
        runtime.send_queued_lines(unix_milliseconds());
        assert!(
            fake.calls_of("prompt_agent").is_empty(),
            "a paused line does not go at the rest"
        );
        assert!(
            !runtime.input_queue_waits("w1:p1"),
            "nor holds a letter back"
        );

        let second = thread(&runtime).queue.unwrap().lines[1].id;
        runtime.input_queue_event(crate::runtime::input_queue::QueueEvent::Send(
            serde_json::from_value(json!({"pane_id": "w1:p1", "id": second})).unwrap(),
        ));
        let sent = fake.calls_of("prompt_agent");
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0]["text"], "끝나면 PR 열어 줘");
        assert_eq!(waiting(&runtime), ["테스트도 돌려 줘"]);
        assert_eq!(
            thread(&runtime).queue.map(|queue| queue.state),
            Some(crate::model::InputQueueState::Paused),
            "the rest stays paused"
        );

        moved(&mut runtime, &node, "working", 3);
        moved(&mut runtime, &node, "idle", 4);
        runtime.input_queue_event(crate::runtime::input_queue::QueueEvent::Resume(
            serde_json::from_value(json!({"pane_id": "w1:p1"})).unwrap(),
        ));
        runtime.send_queued_lines(unix_milliseconds());
        let sent = fake.calls_of("prompt_agent");
        assert_eq!(sent.len(), 2);
        assert_eq!(sent[1]["text"], "테스트도 돌려 줘");
    }

    /// PRD desk-queue B12, B19, D-23: an agent that asks takes the
    /// operator's words as its answer at once, and ■ types nothing into it.
    #[test]
    fn an_asking_agent_takes_words_now_and_a_stop_types_nothing() {
        let node = Arc::new(ScriptedNode::default());
        let mut runtime = runtime(&node);
        runtime.set_terminals(Arc::new(GrantingTerminals::default()) as _);
        let fake = crate::engine::fake::FakeEngine::start(|_, _| crate::engine::fake::reply(()));
        crate::runtime::delivery::tests::set_live(&mut runtime, Some(&fake));
        observe(&mut runtime, "blocked", 1, "t1", true);
        node.answer(Ok(page(0, 100, false, vec![said("허용할까요?")])));
        open(&mut runtime);
        let generation = thread(&runtime).generation;
        runtime.input_queue_event(crate::runtime::input_queue::QueueEvent::Interrupt(
            crate::runtime::input_queue::ThreadInterruptPayload {
                generation,
                pane_id: "w1:p1".to_owned(),
                request_id: SECOND.to_owned(),
            },
        ));
        assert!(fake.calls_of("interrupt_agent").is_empty());
        assert_eq!(
            thread(&runtime).input.and_then(|input| input.reason),
            Some("agent_asking".to_owned())
        );
        node.answer(Ok(page(100, 200, false, vec![said("네")])));
        send_words(&mut runtime, generation, INPUT, "응 허용해");
        let sent = fake.calls_of("prompt_agent");
        assert_eq!(sent.len(), 1, "{sent:?}");
        assert_eq!(sent[0]["by"], "Operator");
        assert!(thread(&runtime).queue.is_none());
    }

    /// One line waiting behind a working Claude, typed by `respond`'s
    /// engine, with the runtime's lines kept in `file` when given.
    fn one_waiting(
        node: &Arc<ScriptedNode>,
        file: Option<std::path::PathBuf>,
        respond: impl FnMut(&'static str, &serde_json::Value) -> crate::engine::fake::Reply
        + Send
        + 'static,
    ) -> (Runtime, Arc<crate::engine::fake::FakeEngine<'static>>, u64) {
        let mut runtime = runtime(node);
        runtime.set_terminals(Arc::new(GrantingTerminals::default()) as _);
        if let Some(file) = file {
            runtime.install_input_queue(
                crate::input_queue::InputQueueStore::new(file),
                crate::input_queue::Queues::default(),
            );
        }
        let fake = crate::engine::fake::FakeEngine::start(respond);
        crate::runtime::delivery::tests::set_live(&mut runtime, Some(&fake));
        observe(&mut runtime, "working", 1, "t1", true);
        node.answer(Ok(page(0, 100, false, vec![said("일하는 중")])));
        open(&mut runtime);
        let generation = thread(&runtime).generation;
        send_words(&mut runtime, generation, INPUT, "테스트도 돌려 줘");
        assert_eq!(waiting(&runtime), ["테스트도 돌려 줘"]);
        (runtime, fake, generation)
    }

    /// PRD desk-queue D-14, B22: an agent that moved before the words went
    /// leaves them first in line, waiting, not paused, for the next rest.
    #[test]
    fn a_line_the_engine_refuses_stays_first_and_waits() {
        let node = Arc::new(ScriptedNode::default());
        let (mut runtime, fake, _) = one_waiting(&node, None, |method, _| match method {
            "prompt_agent" => crate::engine::fake::refused("agent_not_ready", "not ready"),
            _ => crate::engine::fake::reply(()),
        });
        moved(&mut runtime, &node, "idle", 2);
        runtime.send_queued_lines(unix_milliseconds());
        assert_eq!(fake.calls_of("prompt_agent").len(), 1, "it was tried");
        assert_eq!(waiting(&runtime), ["테스트도 돌려 줘"]);
        let queue = thread(&runtime).queue.unwrap();
        assert_eq!(queue.state, crate::model::InputQueueState::Waiting);
        assert_eq!(queue.lines[0].failure, None);
    }

    /// PRD desk-queue D-08, B13: a turn the agent's record reports
    /// interrupted in its terminal pauses the line, and nothing goes at the
    /// rest it leaves.
    #[test]
    fn a_turn_interrupted_in_the_terminal_pauses_the_line() {
        let node = Arc::new(ScriptedNode::default());
        let (mut runtime, fake, _) =
            one_waiting(&node, None, |_, _| crate::engine::fake::reply(()));
        moved(&mut runtime, &node, "idle", 2);
        runtime
            .delivery_observations
            .get_mut("w1:p1")
            .unwrap()
            .projected
            .as_mut()
            .unwrap()
            .turn
            .interrupted = true;
        runtime.send_queued_lines(unix_milliseconds());
        assert!(fake.calls_of("prompt_agent").is_empty());
        assert_eq!(
            thread(&runtime).queue.map(|queue| queue.state),
            Some(crate::model::InputQueueState::Paused)
        );
    }

    /// PRD desk-queue B12, D-24: an agent that turned to a permission
    /// between the press of ■ and its keys takes none: the engine refuses
    /// where it types them, the box says the agent asks, and the line is
    /// neither paused nor held.
    #[test]
    fn a_stop_the_engine_finds_asking_types_nothing_and_pauses_nothing() {
        let node = Arc::new(ScriptedNode::default());
        let (mut runtime, fake, generation) = one_waiting(&node, None, |method, _| match method {
            "interrupt_agent" => crate::engine::fake::refused("agent_blocked", "blocked"),
            _ => crate::engine::fake::reply(()),
        });
        runtime.input_queue_event(crate::runtime::input_queue::QueueEvent::Interrupt(
            crate::runtime::input_queue::ThreadInterruptPayload {
                generation,
                pane_id: "w1:p1".to_owned(),
                request_id: SECOND.to_owned(),
            },
        ));
        assert_eq!(fake.calls_of("interrupt_agent").len(), 1);
        assert_eq!(
            thread(&runtime).input.and_then(|input| input.reason),
            Some("agent_asking".to_owned())
        );
        assert_eq!(
            thread(&runtime).queue.map(|queue| queue.state),
            Some(crate::model::InputQueueState::Waiting)
        );
        moved(&mut runtime, &node, "idle", 2);
        runtime.send_queued_lines(unix_milliseconds());
        assert_eq!(
            fake.calls_of("prompt_agent").len(),
            1,
            "the line goes at the next rest as before"
        );
    }

    /// PRD desk-queue D-13: the operator's waiting words hold a letter's
    /// bell at the rest they go at, and never a bell the doorbell lets into
    /// a turn (five minutes, `--now`).
    #[test]
    fn waiting_words_hold_a_bell_at_rest_and_never_one_rung_into_a_turn() {
        let node = Arc::new(ScriptedNode::default());
        let (mut runtime, _, _) = one_waiting(&node, None, |_, _| crate::engine::fake::reply(()));
        let working = runtime.delivery_observations["w1:p1"].clone();
        assert!(!runtime.input_queue_holds_bell(&working));
        moved(&mut runtime, &node, "idle", 2);
        let resting = runtime.delivery_observations["w1:p1"].clone();
        assert!(runtime.input_queue_holds_bell(&resting));
    }

    /// The Conductor's call for R8 (PRD desk-queue D-02): a line that moved
    /// nothing, found at rest two passes after it landed, offers ▶, and the
    /// next waits for it.
    #[test]
    fn a_line_that_opens_no_turn_offers_resume_and_the_next_waits_for_it() {
        let node = Arc::new(ScriptedNode::default());
        let (mut runtime, fake, _) = queued_runtime(&node);
        moved(&mut runtime, &node, "idle", 2);
        runtime.send_queued_lines(unix_milliseconds());
        assert_eq!(fake.calls_of("prompt_agent").len(), 1);
        for _ in 0..2 {
            moved(&mut runtime, &node, "idle", 2);
            runtime.send_queued_lines(unix_milliseconds());
        }
        assert!(thread(&runtime).queue.unwrap().stalled, "▶ 이어 보내기");
        assert_eq!(fake.calls_of("prompt_agent").len(), 1, "the next waits");
        runtime.input_queue_event(crate::runtime::input_queue::QueueEvent::Resume(
            serde_json::from_value(json!({"pane_id": "w1:p1"})).unwrap(),
        ));
        runtime.send_queued_lines(unix_milliseconds());
        let sent = fake.calls_of("prompt_agent");
        assert_eq!(sent.len(), 2);
        assert_eq!(sent[1]["text"], "끝나면 PR 열어 줘");
    }

    /// PRD desk-queue D-14, B21, B23: the file says a line is on its way
    /// before it is typed, so hided stopping after the engine took it and
    /// before its answer brings it back paused as uncertain, never typed
    /// again on its own; a save that fails types nothing.
    #[test]
    fn a_line_on_its_way_when_hided_stops_comes_back_uncertain_and_untyped() {
        let node = Arc::new(ScriptedNode::default());
        let root = tempfile::tempdir().unwrap();
        let file = root.path().join("input-queue.json");
        let (mut runtime, _, _) = one_waiting(&node, Some(file.clone()), |_, _| {
            crate::engine::fake::reply(())
        });
        moved(&mut runtime, &node, "idle", 2);
        runtime
            .input_queue
            .queues
            .take("w1:p1", None, Some(2))
            .unwrap();
        runtime
            .save_input_queue_written()
            .unwrap()
            .wait(std::time::Duration::from_secs(10))
            .unwrap();
        drop(runtime);

        let restored = crate::input_queue::InputQueueStore::new(file.clone()).restore();
        let (mut again, fake, _) = one_waiting(&node, None, |_, _| crate::engine::fake::reply(()));
        again.install_input_queue(crate::input_queue::InputQueueStore::new(file), restored);
        moved(&mut again, &node, "idle", 2);
        again.send_queued_lines(unix_milliseconds());
        assert!(
            fake.calls_of("prompt_agent").is_empty(),
            "never typed again"
        );
        let queue = again.input_queue_snapshot("w1:p1").unwrap();
        assert_eq!(queue.state, crate::model::InputQueueState::Paused);
        assert_eq!(
            queue.lines[0].failure,
            Some(crate::input_queue::Failure::Uncertain)
        );

        // A file that cannot be written: the line is not typed.
        let blocked = root.path().join("blocked");
        std::fs::write(&blocked, b"").unwrap();
        let (mut runtime, fake, _) =
            one_waiting(&node, Some(blocked.join("input-queue.json")), |_, _| {
                crate::engine::fake::reply(())
            });
        moved(&mut runtime, &node, "idle", 2);
        runtime.send_queued_lines(unix_milliseconds());
        assert!(fake.calls_of("prompt_agent").is_empty());
        assert_eq!(waiting(&runtime), ["테스트도 돌려 줘"]);
    }

    /// PRD desk-queue B27: a closed pane's line goes with it, and its files
    /// are no longer held.
    #[test]
    fn a_closed_panes_line_and_files_go_with_it() {
        let node = Arc::new(ScriptedNode::default());
        let (mut runtime, _, generation) =
            one_waiting(&node, None, |_, _| crate::engine::fake::reply(()));
        runtime.send_session_thread_input(ThreadInputPayload {
            generation,
            pane_id: "w1:p1".to_owned(),
            request_id: SECOND.to_owned(),
            text: "이 파일도 봐 줘".to_owned(),
            paths: vec!["/held/notes.md".to_owned()],
            bytes: 10,
            leftover: false,
        });
        assert_eq!(runtime.input_queue_files_in_use(), ["/held/notes.md"]);
        runtime.input_queue_follow_panes(&|pane| pane != "w1:p1");
        assert!(runtime.input_queue_files_in_use().is_empty());
        assert!(runtime.input_queue_snapshot("w1:p1").is_none());
    }
}
