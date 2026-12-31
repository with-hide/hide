//! One engine's labels: which session each agent pane runs, when its
//! conversation is read, when it is analyzed, and what the projection shows.
//!
//! The session-sync coordinator owns one worker and drives it from the agent
//! state it already follows (`observe`), from its tick (`tick`) and from the
//! worker's own wake (`drain`). Nothing here runs under the runtime mutex:
//! conversation reads run on the worker's reader thread, analyses on the
//! core's one analyzer, and the coordinator hands the runtime an overlay of
//! the result with each publish (`overlay`), which the runtime lays on every
//! projection it ingests.
//!
//! A read happens only when a pane's state, status or session reference
//! moved, when a read left a backlog, when a provider wait ran out, or once
//! three seconds after a turn started with its prompt not yet written
//! (B12). A label is shown only while the pane's current reference proves
//! the session it was made for (D-04): a new session, a reused pane, a
//! provider change or an A -> B -> A switch shows nothing of the old session
//! until the new one is proven, and every read and analysis result carries
//! the generation it started under so a late one is dropped.

use std::collections::{BTreeMap, HashSet, VecDeque};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use hide_session::label_transcript::{
    LabelEvent, LabelEventKind, LabelTranscript, LabelTranscriptRequest, MemoryReceiptPart,
};
use hide_session::{Agent, PrSighting, label_reference_token};
use serde_json::json;

use super::analysis::{AnalysisFailure, LabelEnd};
use super::analysis::{
    AnalysisPhase, GoalUpdate, OwedLine, TURN_HEAD_CHARS, analysis_context, analysis_phase,
    context_fingerprint, goal_evidence, message_before, newest_user_is_last, retain_bounded,
    rolling_analysis_context, task_input_cursor, turn_key,
};
use super::analyzer::{AnalysisJob, AnalysisResult, LabelAnalyzer};
use super::context_label;
use super::facts::{InputView, LogTarget, PullRequestTimes, ReadFacts, Requester};
use super::generator::{GeneratorLock, LockPlace};
use super::input::{OperatorInput, Submit};
use super::overlay::LabelOverlay;
use super::record::{MetadataWrite, RecordBinding, RecordConnection};
use super::store::{JudgedEnd, LabelStore, PaneRecord, SaidEnd};
use crate::agent_state::agent_turn::{self, Screen, ScreenRead};
use crate::links::ledger::{
    Conversation, FlowChange, LedgerAnswer, LedgerCall, LedgerContext, LedgerUpdate,
    RecordedRequest, RequestSummary, SUMMARY_BATCH, SessionIdentity, SessionMetadata, WorkAuthor,
    missed_id, without_attachments,
};
use crate::links::worker::LinkClient;
use crate::model::TurnPhase;
use crate::recover::{Resident, lock};
use crate::suggestions::ledger::{ImprovementKind, Signal};

mod threads;

/// A conversation the worker judges: a pane's session, by the pane's id, or
/// a Hide Bot thread, by its number (PRD bot-thread-analysis D-01, D-02).
pub(crate) type Unit = Conversation<String>;

/// A unit's name in what the worker writes (its diagnostics, its requests'
/// ids, a thread record's owner): a pane's id, or `thread:<number>`, which
/// no pane's id is. Never read back.
fn unit_name(unit: &Unit) -> std::borrow::Cow<'_, str> {
    match unit {
        Conversation::Session(id) => std::borrow::Cow::Borrowed(id),
        Conversation::Thread(number) => std::borrow::Cow::Owned(format!("thread:{number}")),
    }
}

/// Whether `unit` is pane `pane_id`'s.
fn is_pane(unit: &Unit, pane_id: &str) -> bool {
    matches!(unit, Conversation::Session(id) if id == pane_id)
}

/// `unit`'s record: a pane's in `panes`, a thread's in `threads`. A free
/// function, so it borrows only the two maps beside a unit's turns.
fn record_of<'a>(
    panes: &'a mut BTreeMap<String, PaneRecord>,
    threads: &'a mut BTreeMap<u64, PaneRecord>,
    unit: &Unit,
) -> Option<&'a mut PaneRecord> {
    match unit {
        Conversation::Session(id) => panes.get_mut(id),
        Conversation::Thread(number) => threads.get_mut(number),
    }
}
pub(crate) use threads::{THREAD_GONE, ThreadLabel};

/// The minimum interval between native-file current-metadata reads, also
/// used for the single follow-up when a starting turn has no prompt yet and
/// for the first read again of a stop whose answer was not written yet.
pub(crate) const FOLLOW_UP_READ: Duration = Duration::from_secs(3);
/// How long the end of a turn the agent began by itself stands unjudged while
/// work it left runs on and its last words hold no question mark: such work
/// brings another end soon as a rule, and an end that stands may ask in words
/// alone. Measured over 14 days of one Mac's sessions (2026-12-31): of 160
/// such ends a day 26 stand this long, 52 stand ten minutes.
const LEFT_END_STANDS: Duration = Duration::from_secs(20 * 60);
/// How long a turn must have been working before its start is asked. About
/// a quarter of turns end within 15 s (2,384 turns measured 2026-10-16: 23%
/// within 15 s, 38% within 30 s), and the end call names the goal too, so a
/// start asked for them would be replaced before anyone read it. A pane
/// that has no goal yet is not held, so its first name is not late.
pub(crate) const START_DELAY: Duration = Duration::from_secs(15);
/// A cold context is read by the links worker; retry without spending a call.
const CONTEXT_READ_RETRY: Duration = Duration::from_millis(250);
/// How long a turn's end waits for its context from the first time it found
/// none. Past it the turn is recorded unjudged (PRD label-judgment-fixes
/// D-08): a context the links worker could not read is not retried forever.
const CONTEXT_WAIT_LIMIT: Duration = Duration::from_secs(30);
/// How long a read the machine could not answer (a device whose helper is
/// not connected) waits before it is tried again, so the pane catches up
/// after a reconnect without waiting for its next state change (B14).
const UNAVAILABLE_RETRY: Duration = Duration::from_secs(15);
/// The waits before a read that failed for a reason that clears by itself is
/// tried again: a transaction in flight, or a session file its agent has not
/// written yet (Claude writes it with the first message). One entry per
/// retry, so the list is also the cap; past it the pane waits for its next
/// state change, which re-arms the schedule, and a read that met the writer
/// every time is refused as [`READ_STALE`].
pub(crate) const READ_RETRY_BACKOFF: [Duration; 4] = [
    Duration::from_secs(15),
    Duration::from_secs(30),
    Duration::from_secs(60),
    Duration::from_secs(120),
];
/// Why a read that met the agent writing its records on every retry is
/// refused: a hold that outlasts the backoff is no write in flight.
const READ_STALE: &str = "session_read_stale";
/// The most sighted pull requests waiting between two takes; a read that
/// finds more keeps the newest.
const SIGHTED_LIMIT: usize = 32;
/// Native-proven short records waiting for the existing ledger writer.
const METADATA_WRITE_LIMIT: usize = 512;
/// The most Memory receipts waiting between two takes; a hook writes at most
/// one a prompt, so more means the core stopped taking them.
const RECEIPT_LIMIT: usize = 64;
/// How long after a session printed a pull request's address its absence from
/// GitHub's answer still sets off a read: a session prints the address of a
/// pull request it has just made, while an older sighting is a session read
/// again from its start, or a pull request past the newest 200 the list
/// holds, which a read would only answer the same way.
const SIGHTING_FRESH_MS: u64 = 15 * 60 * 1_000;

/// How much longer a sighting printed at `at_unix_ms` is recent enough to read
/// for, or `None` once it is not. Never more than the whole window: a
/// transcript written while the clock ran ahead would otherwise hold its
/// address for as long as the clock was wrong.
pub(crate) fn sighting_fresh_for(at_unix_ms: u64, now_unix_ms: u64) -> Option<Duration> {
    at_unix_ms
        .saturating_add(SIGHTING_FRESH_MS)
        .checked_sub(now_unix_ms)
        .map(|left| Duration::from_millis(left.min(SIGHTING_FRESH_MS)))
}

/// Why a read produced nothing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ReadFailure {
    /// The machine cannot be reached now (a device without a helper
    /// connection). The pane keeps its label and waits for its next change.
    Unavailable(String),
    /// The native writer prevented a consistent read; previous proof stands.
    Pending(String),
    /// The read ran and refused, with a stable reason code.
    Refused(String),
}

/// Where a server's conversations are read: this machine's files, or a
/// device's through its helper. Blocks; called only on the reader thread.
pub(crate) trait TranscriptSource: Send + Sync {
    fn read(&self, request: &LabelTranscriptRequest) -> Result<LabelTranscript, ReadFailure>;
    fn resolve(&self, _pane: &str, _agent: Agent) -> Result<Option<(String, String)>, ReadFailure> {
        Ok(None)
    }
    /// The node that holds the session files, which watches them for a stop
    /// waiting on its record (`super::session_watch`); a source with none
    /// has those stops read again on the clock.
    fn node(&self) -> Result<Arc<dyn crate::node_access::NodeLink>, String> {
        Err("session_watch_unavailable".to_owned())
    }
    /// Hide Bot thread `number`'s record after item `after` (`super::thread`),
    /// which only the core that keeps the thread holds.
    fn read_thread(
        &self,
        _number: u64,
        _after: Option<u64>,
    ) -> Result<super::thread::ThreadTranscript, ReadFailure> {
        Err(ReadFailure::Unavailable(
            "thread_read_unavailable".to_owned(),
        ))
    }
}

/// A pull request address a read found in a session's tool output that the
/// core's GitHub answer did not hold, with the pane whose session printed it;
/// the coordinator hands it to `Runtime::read_sighted_pull_requests`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SightedPullRequest {
    pub(crate) pane_id: String,
    /// `owner/name`, lowercase, as `PullRequestTimes` keys it.
    pub(crate) repository: String,
    pub(crate) number: u64,
    pub(crate) at_unix_ms: u64,
}

/// A Memory receipt an agent's session stored, with what Memory needs to
/// check and record it; the coordinator hands it to
/// `Runtime::take_memory_handoff`, and a Hide Bot seat the one its bot's
/// brief carried (`SeatReport::MemoryGiven`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SightedMemoryReceipt {
    pub(crate) context_reset: bool,
    /// Memory's provider id: the agent's engine kind, or the kind its
    /// definition file gives an agent Hide Bot talks to by that file.
    pub(crate) provider: String,
    pub(crate) session_id: String,
    /// The pane's cwd, or the seat's bot folder, which names the Project.
    pub(crate) cwd: String,
    /// The message's index in the session; with the session it names the
    /// turn. A seat's brief opens its session, at 0.
    pub(crate) offset: u64,
    pub(crate) text: String,
}

/// A session a live pane on the target's machine holds, as Memory names it:
/// the provider (the agent's engine kind) and the session id.
pub(crate) type MemorySession = (&'static str, String);

/// What the label reads give Memory since the last take: the receipts they
/// found, and the sessions live panes hold when that set moved, so Memory's
/// own walk leaves those to the label read and analyzes a session as soon as
/// its pane lets it go (PRD project-memory-v2 B2, D-16).
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct MemoryHandoff {
    pub(crate) receipts: Vec<SightedMemoryReceipt>,
    pub(crate) live_sessions: Option<std::collections::BTreeSet<MemorySession>>,
}

/// One agent as the coordinator's replica holds it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ObservedAgent {
    pub(crate) pane_id: String,
    pub(crate) agent: Option<String>,
    /// The engine's screen, which the turn alone reads; the worker takes
    /// its state only to know when to read the session again
    /// ([`RecordReader`]).
    pub(crate) status: Screen,
    /// Where the agent's turn stands, as the core makes it from its hook, its
    /// session record and its screen (ADR 0064): what is judged, and of
    /// which state. A pane no core laid a turn on yet has none and is judged
    /// by nothing.
    pub(crate) turn: TurnStands,
    /// The engine's `agent_session` as `(kind, value)`.
    pub(crate) reference: Option<(String, String)>,
    pub(crate) cwd: Option<String>,
    pub(crate) state_change_seq: u64,
    /// The account the agent reads its sessions in: its profile's, from
    /// the pane's launch record (PRD agent-profiles B19).
    pub(crate) account: hide_agent_adapter::AccountKey,
}

/// Where an agent's turn stands (`AgentTurnSnapshot::phase` and
/// `since_unix_ms`), as the worker judges it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct TurnStands {
    pub(crate) phase: TurnPhase,
    pub(crate) since: u64,
}

impl TurnStands {
    /// Of a pane no core laid a turn on yet.
    pub(crate) const UNLAID: Self = Self {
        phase: TurnPhase::Unknown,
        since: 0,
    };

    fn working(self) -> bool {
        self.phase == TurnPhase::Working
    }

    /// The agent rests, whether or not its turn waits on work it started.
    fn rests(self) -> bool {
        matches!(self.phase, TurnPhase::Resting | TurnPhase::Waiting)
    }
}

/// The session record's reader, and no other module: the one that may take
/// the engine screen's state from the turn's module, to know when to read
/// the session again and to date what it read by the state it was read
/// under. It makes no turn's phase or end; those are the turn's (ADR 0064).
/// Its field is private, so only this module makes one.
pub(crate) struct RecordReader(());

pub(crate) struct WorkerConfig {
    pub(crate) ledger: Arc<std::sync::Mutex<Option<LinkClient>>>,
    /// Where a turn's failed tool calls go (PRD hide-ai-suggestions B4).
    pub(crate) suggestions: SuggestionsHandle,
    /// The store key: the core's node id, or `device:<id>`.
    pub(crate) target: String,
    /// Where the engine's generator lock is (D-10); see `generator`.
    pub(crate) lock: LockPlace,
    /// Where the runtime records the operator's submits (D-19).
    pub(crate) input: Arc<OperatorInput>,
    /// The language labels are asked in when the worker starts; see
    /// [`LabelWorker::follow_core`].
    pub(crate) language: hide_ai::OutputLanguage,
    /// How long a turn works before its start is asked; see [`START_DELAY`].
    pub(crate) start_delay: Duration,
    /// Whether a stop waiting for its record is read again when its session
    /// file's node says the file was written (`super::session_watch`), on
    /// this machine and on a device alike; off only where a test reads again
    /// on its own ticks.
    pub(crate) watch_sessions: bool,
}

pub(crate) type Wake = Arc<dyn Fn() + Send + Sync>;
/// The suggestion worker's client once it started; shared by every worker.
pub(crate) type SuggestionsHandle =
    Arc<std::sync::Mutex<Option<crate::suggestions::worker::SuggestionClient>>>;

/// The client a shared slot holds now, with the slot let go again.
pub(super) fn client_in<T: Clone>(slot: &std::sync::Mutex<Option<T>>) -> Option<T> {
    lock(slot).clone()
}

/// Hands what went wrong in a pane's turn (a tool call left failed, a stop
/// for the operator) to the suggestion worker as records of the pane's
/// session in its folder; without a session or a folder there is nothing to
/// count them by. A time of zero is now. A Hide Bot thread's are its
/// conversation's, in each of its projects, at the message its turn
/// answered (`item`, PRD bot-thread-analysis D-10, B15).
fn send_suggestion_records(
    suggestions: &SuggestionsHandle,
    target: &str,
    agent: &str,
    session: Option<&str>,
    cwd: Option<&str>,
    item: Option<u64>,
    facts: Vec<(Signal, String, u64, Option<ImprovementKind>)>,
) {
    use crate::suggestions::ledger::{Observation, SessionRef};
    use crate::suggestions::worker::{Command, ProjectRef};
    let (Some(session), Some(cwd)) = (session, cwd) else {
        return;
    };
    let Some(client) = client_in(suggestions) else {
        return;
    };
    let node = target.strip_prefix("device:").unwrap_or(target);
    let Ok(node) = crate::node::NodeId::parse(node) else {
        return;
    };
    let now = crate::runtime::unix_milliseconds();
    let facts = facts
        .into_iter()
        .map(|(signal, tag, at, improvement)| Observation {
            signal,
            tag,
            session: Some(SessionRef {
                agent: agent.to_owned(),
                id: session.to_owned(),
            }),
            pr: None,
            checkout: Some(cwd.to_owned()),
            at_unix_ms: if at == 0 { now } else { at },
            always: false,
            head: None,
            improvement,
            said: None,
            item,
        })
        .collect();
    client.send(Command::Observe {
        project: ProjectRef {
            node,
            path: cwd.to_owned(),
        },
        facts,
    });
}

fn send_session_seen(
    suggestions: &SuggestionsHandle,
    target: &str,
    agent: Agent,
    session: &str,
    cwd: Option<&str>,
) {
    use crate::suggestions::ledger::SessionRef;
    use crate::suggestions::worker::{Command, ProjectRef};
    let Some(cwd) = cwd else {
        return;
    };
    let Some(client) = client_in(suggestions) else {
        return;
    };
    let Ok(node) = crate::node::NodeId::parse(target.strip_prefix("device:").unwrap_or(target))
    else {
        return;
    };
    client.send(Command::SessionSeen {
        project: ProjectRef {
            node,
            path: cwd.to_owned(),
        },
        session: SessionRef {
            agent: agent.as_str().to_owned(),
            id: session.to_owned(),
        },
        checkout: cwd.to_owned(),
        at_unix_ms: crate::runtime::unix_milliseconds(),
    });
}

enum WorkerResult {
    Read {
        pane: String,
        generation: u64,
        reference: String,
        resolved_reference: Option<(String, String)>,
        metadata: Box<MetadataRead>,
        from_start: bool,
        /// The engine's `state_change_seq` the read was asked under, and the
        /// state the turn stood in.
        asked_under: (Option<u64>, u64),
        result: Box<Result<LabelTranscript, ReadFailure>>,
    },
    /// A Hide Bot thread's read (`threads`).
    ThreadRead {
        number: u64,
        generation: u64,
        from_start: bool,
        result: Box<Result<super::thread::ThreadTranscript, ReadFailure>>,
    },
    Analysis(Box<AnalysisOutcome>),
    Metadata {
        write: Box<MetadataWrite>,
        result: Result<SessionMetadata, String>,
    },
    /// What the node's watch of the session files saw
    /// (`super::session_watch`).
    Watch(super::session_watch::Told),
}

/// What an analysis was asked under, carried back with its answer.
struct AnalysisMeta {
    ledger_session: Option<SessionIdentity>,
    work_author: bool,
    answers: Vec<crate::links::ledger::AsksAnswer>,
    /// The ledger names the pane's parent, so its header shows its newest
    /// request, whoever sent it, rather than the operator's.
    delegated: bool,
    turn_witness: Option<String>,
    /// The ids the context gave the requests owed a summary, and the
    /// offsets they stand for (PRD session-record-goal-flow D-06).
    owed: Vec<(String, u64)>,
    /// The turn began with the operator's `/goal`, which opens a flow
    /// whatever the answer says (D-09, B15).
    goal_command: bool,
    /// For a thread, the ids the context gave its sessions' questions and
    /// the questions they stand for (PRD bot-thread-analysis D-12).
    relay: Vec<(String, (String, u64))>,
    /// The newest reply the context holds, which a thread's verdict is of.
    reply: Option<u64>,
    /// Where the turn begins, and the message it goes on from: the same, but
    /// for a turn the agent began by itself.
    offset: Option<u64>,
    request_offset: Option<u64>,
    at_unix_ms: u64,
    request_at_unix_ms: u64,
    /// When the operator's first request in this turn arrived: a flow this
    /// turn opens starts there, before a letter that landed later (B14).
    flow_at_unix_ms: u64,
    unit: Unit,
    generation: u64,
    /// The state the agent's turn stood in as this was asked
    /// (`TurnStands::since`); zero for a thread.
    since: u64,
    owner: String,
    turn: u64,
    phase: AnalysisPhase,
    /// Asked for what a permission prompt waits on, which the row says while
    /// the turn goes on.
    permission: bool,
    task_input_cursor: Option<u64>,
    goal_evidence: Option<String>,
    goal_evidence_start: Option<u64>,
    goal_evidence_refresh: Option<String>,
    /// The turn began with the operator's request, so it may move the goal
    /// (D-09).
    operator_turn: bool,
    context_chars: usize,
    /// At a turn's end, the turn's own answer, which each new question's
    /// quoted sentence must be in; empty at its start.
    answer: String,
}

impl AnalysisMeta {
    /// Whether this judges how the turn ended. The words read for a permission
    /// prompt are of a turn that goes on once it is answered.
    fn ends_turn(&self) -> bool {
        self.phase == AnalysisPhase::TurnEnd && !self.permission
    }

    /// Notes what of the turn needs no more asking about. Its end settles the
    /// start too, so a turn first seen at its end does not go back for a task
    /// it no longer needs.
    fn settle(&self, record: &mut PaneRecord) {
        record.analysis_turn_start = Some(self.turn);
        if self.ends_turn() {
            record.analysis_turn_end = Some(self.turn);
        }
        if self.permission {
            record.permission_read = Some(self.turn);
        }
    }
}

struct AnalysisOutcome {
    meta: AnalysisMeta,
    result: AnalysisResult,
}

#[derive(Default)]
struct MetadataRead {
    value: Option<SessionMetadata>,
    persisted: Option<SessionMetadata>,
    failure: Option<String>,
}

struct ReadJob {
    pane: String,
    generation: u64,
    reference: String,
    from_start: bool,
    asked_under: (Option<u64>, u64),
    request: LabelTranscriptRequest,
    discover: bool,
    metadata: Option<(String, SessionMetadata)>,
    import_legacy: bool,
}

/// Whether a refused read says only that the session is not there yet or
/// was being written as it was read, so reading again can answer. The codes
/// are the ones `hide-session` gives a located file that is absent and a
/// file that changed during the read, on this machine and, through the
/// helper, on a device. Any other refusal is the reader's answer for the
/// session's bytes as they are.
/// The read's refusal for a session whose file does not exist (yet).
const SESSION_FILE_MISSING: &str = "session_file_missing";

fn refusal_clears_by_itself(reason: &str) -> bool {
    matches!(reason, SESSION_FILE_MISSING | "label_session_read_changed")
}

struct PaneState {
    agent: Agent,
    status: ScreenRead,
    turn: TurnStands,
    /// When the state `turn` stands in has lasted [`LEFT_END_STANDS`].
    left_end_due: Instant,
    /// The engine's own word for the screen, which the link ledger keeps
    /// as the session's native state.
    native_state: Option<String>,
    reference: Option<(String, String)>,
    reference_token: Option<String>,
    reported_reference: Option<String>,
    record_connection: RecordConnection,
    metadata: Option<SessionMetadata>,
    metadata_saved: Option<SessionMetadata>,
    /// Last desired value considered for saving, independent of another
    /// pane's acknowledgement of this same conversation.
    metadata_observed: Option<SessionMetadata>,
    metadata_loaded: bool,
    cwd: Option<String>,
    /// The account every read of the pane's session names.
    account: hide_agent_adapter::AccountKey,
    generation: u64,
    /// When its conversation is read and judged, as a thread's is.
    schedule: Schedule,
    follow_up_armed: bool,
    /// Why the current session's last read refused, when reading again
    /// cannot answer (`refusal_clears_by_itself`): letters to the pane wait
    /// on a read that will not come. A read that lands and another session
    /// clear it.
    refused: Option<String>,
    /// When this worker began seeing the pane, and so its input (D-19).
    input_observed_since_unix_ms: u64,
    /// The newest operator submit matched to a message.
    claimed_submit: Option<Submit>,
    /// The stop whose turn's answer its session file did not hold yet when
    /// it was read; see [`LabelWorker::await_answer`].
    answer_unwritten: Option<AnswerWait>,
    /// The skip reasons already logged, so a cap that holds on every read
    /// (more subagent files than one read takes) is logged once.
    skip_reasons_logged: std::collections::BTreeSet<String>,
    /// The current turn's tool calls and failures, carried from read to
    /// read in this process (PRD hide-ai-suggestions D-45).
    tools: Option<hide_session::tools::ToolTracker>,
    /// The session whose waits were handed on as suggestion records, and
    /// which kinds, so a wait is sent once a session.
    waits_sent: Option<(String, Vec<&'static str>)>,
}

/// When one conversation the worker follows is read and judged, a pane's
/// and a Hide Bot thread's alike (PRD bot-thread-analysis D-01).
#[derive(Default)]
struct Schedule {
    /// The conversation since the anchor, bounded; empty until the first
    /// read of this process.
    events: VecDeque<LabelEvent>,
    events_loaded: bool,
    needs_read: bool,
    next_analysis_at: Option<Instant>,
    /// The turn whose start is held back and when it falls due.
    start_held: Option<(u64, Instant)>,
    /// The turn whose end is judged once its session file holds it, and until
    /// when that is waited for.
    end_held: Option<(u64, Instant)>,
    /// When the end of a turn the agent began by itself is judged though work
    /// it left runs on ([`LEFT_END_STANDS`]).
    end_left: Option<Instant>,
    follow_up_at: Option<Instant>,
    /// The turn whose end waits for its ledger context, and since when; see
    /// [`CONTEXT_WAIT_LIMIT`]. It counts only time spent waiting: the turn
    /// working again, the switch going off or the generator role changing
    /// hands starts it over.
    context_wait: Option<(u64, Instant)>,
    /// The turn whose end already had its one retry after a timeout (D-33).
    end_retried: Option<u64>,
    /// Retries spent in this transient read episode, counted against
    /// `READ_RETRY_BACKOFF`; a new state, a new session or a success resets it.
    read_retries: u8,
    /// The last failure logged, so a repeating one is logged once.
    last_failure: Option<String>,
}

impl Schedule {
    /// Schedules the next read of a transient failure and says whether one
    /// was left in `READ_RETRY_BACKOFF`.
    fn retry_later(&mut self, now: Instant) -> bool {
        let wait = READ_RETRY_BACKOFF.get(usize::from(self.read_retries));
        self.follow_up_at = wait.map(|wait| now + *wait);
        self.read_retries = self.read_retries.saturating_add(1);
        wait.is_some()
    }
}

/// A stop read before its turn's answer was written, and the reads again it
/// owns. The budget belongs to one session's one stop: another session or
/// another stop starts its own, and the read it scheduled ends with it.
#[derive(Debug)]
struct AnswerWait {
    /// The session the stop was read in (`PaneRecord::owner`).
    owner: String,
    /// The engine's `state_change_seq` of the stop, and the state the turn
    /// stood in.
    stop: (u64, u64),
    /// The reads made for it so far, counted against `FOLLOW_UP_READ` and
    /// then `READ_RETRY_BACKOFF`.
    spent: u8,
    /// When its next read is due; `None` once the schedule is spent, or
    /// while the session file is watched (`watched`).
    due: Option<Instant>,
    /// The session file whose next write reads it again, for this machine's
    /// panes (`super::session_watch`).
    watched: Option<String>,
}

/// What `decide` reads and moves of one conversation, a pane's or a Hide
/// Bot thread's (`threads`): borrowed field by field, so its events stay
/// borrowed while its waits move.
struct Turns<'a> {
    schedule: &'a mut Schedule,
    working: bool,
    /// The state the pane's turn stands in; zero for a thread.
    since: u64,
    /// The turn rests by its hook's word, ahead of its screen.
    told_first: bool,
    /// It stands asking the operator.
    asking: bool,
    /// When the state it stands in has lasted [`LEFT_END_STANDS`]; none for a
    /// thread, whose turns are all the operator's.
    left_end_due: Option<Instant>,
    generation: u64,
    reference: Option<String>,
    tools: Option<&'a hide_session::tools::ToolTracker>,
    /// The pane's agent, which names its session in the record and says
    /// whether it has `/goal`; none for a thread.
    agent: Option<Agent>,
    /// For a thread, the reply its sessions' questions were handed with.
    relay: Option<&'a (u64, Vec<super::thread::RelayQuestion>)>,
}

impl PaneState {
    fn turns(&mut self) -> Turns<'_> {
        Turns {
            schedule: &mut self.schedule,
            working: self.turn.working(),
            since: self.turn.since,
            told_first: self.turn.rests() && self.status != ScreenRead::AtRest,
            asking: self.turn.phase == TurnPhase::Asking,
            left_end_due: Some(self.left_end_due),
            generation: self.generation,
            reference: self.reference_token.clone(),
            tools: self.tools.as_ref(),
            agent: Some(self.agent),
            relay: None,
        }
    }
}

pub(crate) struct LabelWorker {
    ledger: Arc<std::sync::Mutex<Option<LinkClient>>>,
    suggestions: SuggestionsHandle,
    target: String,
    store: Arc<LabelStore>,
    analyzer: Arc<LabelAnalyzer>,
    input: Arc<OperatorInput>,
    records: BTreeMap<String, PaneRecord>,
    panes: BTreeMap<String, PaneState>,
    /// The Hide Bot threads followed beside the panes, by their number.
    threads: BTreeMap<u64, threads::ThreadState>,
    /// Their records, by number, which `labels.json` keeps beside the
    /// panes' (`LabelStore::threads`); this machine's worker alone has any.
    thread_records: BTreeMap<u64, PaneRecord>,
    /// What judgments said of threads since the desk last took it.
    thread_labels: Vec<ThreadLabel>,
    /// What names the account of each of this machine's panes, with the
    /// edits it was taken at (`Runtime::account_launches`).
    account_launches: Option<((u64, u64), crate::runtime::agent_choice::AccountReads)>,
    generator: GeneratorLock,
    reader: Reader,
    results: Receiver<WorkerResult>,
    sender: Sender<WorkerResult>,
    wake: Wake,
    read_in_flight: Option<Unit>,
    analysis_in_flight: Option<Unit>,
    metadata_in_flight: bool,
    pending_metadata: BTreeMap<SessionIdentity, MetadataWrite>,
    /// Panes owing an analysis while another runs, in arrival order.
    waiting: VecDeque<Unit>,
    next_generation: u64,
    dirty: bool,
    /// GitHub's creation time of each pull request the core has read.
    pull_request_times: Arc<PullRequestTimes>,
    /// What the reads since the last `take_sighted` found that the core has
    /// not read; see `note_sighted`.
    sighted: Vec<SightedPullRequest>,
    /// What the reads since the last `take_memory_handoff` found; see
    /// `note_receipts`.
    receipts: Vec<SightedMemoryReceipt>,
    /// The live sessions the last handoff reported.
    handed_sessions: std::collections::BTreeSet<MemorySession>,
    /// The operator's agent-summary switch (D-11). Off, no analysis is
    /// asked for and the overlay lays no AI field; reads go on, because the
    /// rows stand on what they find.
    summaries: bool,
    /// Hide AI's usage-limit pause: no analysis is asked for while it holds,
    /// but no label already made is taken off a row (docs/AI_PROVIDERS.md,
    /// The usage limit).
    paused: bool,
    /// Since when the operator's switch is on: the session's record keeps a
    /// request made before that as unjudged. A pause does not move it, since
    /// what a turn ends on meanwhile is judged once the pause ends.
    summaries_on_since: u64,
    /// The core's output language, which every new request is asked in
    /// (PRD ai-output-language B1, B2, B10): a device's labels too, whatever
    /// that machine's own language is.
    language: hide_ai::OutputLanguage,
    /// How long a turn works before its start is asked.
    start_delay: Duration,
    /// The source the reads go through, whose node watches the session
    /// files the stops wait on.
    source: Arc<dyn TranscriptSource>,
    /// Whether stops wait on their session file's next write; see
    /// [`WorkerConfig::watch_sessions`].
    watch_sessions: bool,
    /// The node's watch of those files (`super::session_watch`).
    session_watches: super::session_watch::SessionWatches,
    /// The node does not know the watch (a node older than protocol 107):
    /// the stops are read again on the backoff, and it was logged once.
    watch_failed: bool,
    /// The session files the node could not watch (a folder past the
    /// system's watch capacity): their stops are read on the clock, and the
    /// set keeps only the files a stop still waits on.
    unwatchable: std::collections::BTreeSet<String>,
}

impl LabelWorker {
    pub(crate) fn spawn(
        config: WorkerConfig,
        store: Arc<LabelStore>,
        analyzer: Arc<LabelAnalyzer>,
        source: Arc<dyn TranscriptSource>,
        wake: Wake,
    ) -> Result<Self, String> {
        let (sender, results) = channel();
        let mut records = store.target(&config.target);
        for record in records.values_mut() {
            record.forget_engine_state();
        }
        let thread_records = if config.target == store.node() {
            store.threads()
        } else {
            BTreeMap::new()
        };
        let reader = Reader::spawn(
            Arc::clone(&source),
            sender.clone(),
            Arc::clone(&wake),
            Arc::clone(&config.ledger),
            config.target.clone(),
            &records,
        )?;
        Ok(Self {
            ledger: config.ledger,
            suggestions: config.suggestions,
            records,
            generator: GeneratorLock::new(config.lock, &config.target, Arc::clone(&wake)),
            target: config.target,
            input: config.input,
            store,
            analyzer,
            panes: BTreeMap::new(),
            threads: BTreeMap::new(),
            thread_records,
            thread_labels: Vec::new(),
            account_launches: None,
            reader,
            results,
            sender,
            wake,
            read_in_flight: None,
            analysis_in_flight: None,
            metadata_in_flight: false,
            pending_metadata: BTreeMap::new(),
            waiting: VecDeque::new(),
            next_generation: 0,
            dirty: false,
            pull_request_times: Arc::default(),
            sighted: Vec::new(),
            receipts: Vec::new(),
            handed_sessions: Default::default(),
            summaries: true,
            paused: false,
            summaries_on_since: 0,
            language: config.language,
            start_delay: config.start_delay,
            source,
            watch_sessions: config.watch_sessions,
            session_watches: Default::default(),
            watch_failed: false,
            unwatchable: Default::default(),
        })
    }

    /// Follows the server's agents. `live_panes` is the server's complete
    /// pane topology when the caller has one; records of panes outside it
    /// are dropped (D-08), while an agent list alone never drops a record,
    /// because a restored server lists its agents late. Returns whether
    /// anything the projection shows changed.
    pub(crate) fn observe(
        &mut self,
        agents: &[ObservedAgent],
        live_panes: Option<&HashSet<String>>,
        now: Instant,
        now_unix_ms: u64,
    ) -> bool {
        // Settled before anything is laid on a payload, so the first
        // projection already shows what the store proves.
        let mut changed = self.ensure_generator(now);
        let has_ledger = lock(&self.ledger).is_some();
        let asks = self.asks();
        let mut seen = HashSet::new();
        for observed in agents {
            seen.insert(observed.pane_id.as_str());
            let mut fresh = false;
            let record = self
                .records
                .entry(observed.pane_id.clone())
                .or_insert_with(|| {
                    fresh = true;
                    PaneRecord::first_seen(observed.state_change_seq, now_unix_ms)
                });
            if fresh {
                self.dirty = true;
                changed = true;
            }
            // A count from an earlier engine is taken, not compared: the
            // difference says nothing about what ran (`forget_engine_state`).
            let recount = std::mem::take(&mut record.seq_of_earlier_engine);
            let seq_moved = !recount && record.state_change_seq != observed.state_change_seq;
            let was_working = record.agent_status == Some(ScreenRead::Working);
            let status = agent_turn::screen_for_record_reader(RecordReader(()), &observed.status);
            if record.state_change_seq != observed.state_change_seq {
                record.state_change_seq = observed.state_change_seq;
                self.dirty = true;
                changed = true;
            }
            // The time the pane stands since is the turn's, never the
            // screen's: a screen that moves with no turn behind it (a
            // compaction at rest, a dialog drawn anew) changes nothing the
            // agent did. A pane restored by a new engine goes on from the time
            // and the state kept here until it settles in another
            // (`Turns::lay`; operator report 2026-11-14: every restart dated
            // every wait anew).
            let turn = observed.turn;
            let known = turn.phase != TurnPhase::Unknown;
            let stood = record.turn_phase.or_else(|| record.stood());
            let turn_moved = known && record.changed_unix_ms != turn.since;
            if turn_moved {
                record.changed_unix_ms = turn.since;
                self.dirty = true;
                changed = true;
            }
            if known {
                record.restoring = false;
                // Another state under the time of a question is what the pane
                // shows while its session is unread (`Turns::lay`): it stands
                // on the question until it is dated anew.
                let held = stood == Some(TurnPhase::Asking) && !turn_moved;
                if record.turn_phase != Some(turn.phase) && !held {
                    record.turn_phase = Some(turn.phase);
                    self.dirty = true;
                }
            }
            let status_moved = record.agent_status != Some(status);
            if status_moved {
                record.agent_status = Some(status);
                self.dirty = true;
            }
            // A running agent is not waiting on anyone: the last turn's end
            // and sentence go off the row, and the new turn's analysis writes
            // anew, or they come back where it said nothing new (`settle_end`).
            // An agent at rest or asking that stands so in another state than
            // it did worked in between, even when no pass saw it work.
            let rested = stood.is_some_and(|phase| TurnStands { phase, since: 0 }.rests());
            let ran = turn.working()
                || (turn_moved
                    && (rested || stood == Some(TurnPhase::Asking))
                    && (turn.rests() || turn.phase == TurnPhase::Asking));
            if ran
                && record
                    .end
                    .is_some_and(|end| end != LabelEnd::Working || rested)
            {
                record.set_end_aside();
                self.dirty = true;
                changed = true;
            }
            let Some(agent) = provider(observed.agent.as_deref()) else {
                self.forget_pane(&observed.pane_id);
                continue;
            };
            let reference_token = observed
                .reference
                .as_ref()
                .and_then(|(kind, value)| label_reference_token(agent.as_str(), kind, value));
            // A turn that just ended is not a stop until its session read lands
            // (#902): the read is owed from the moment the engine reports the stop
            // until it lands, fails or the agent runs again. A state first
            // seen here, or one a read already settled, owes nothing.
            record.turn_end_owed = if !agent.reports_wake_devices()
                || status != ScreenRead::AtRest
                || reference_token.is_none()
                || !self.generator.held()
                || record.turns_seq == Some(observed.state_change_seq)
            {
                None
            } else if seq_moved {
                (was_working || record.turn_end_owed.is_some()).then_some(observed.state_change_seq)
            } else {
                record.turn_end_owed
            };
            let reference_moved = self
                .panes
                .get(&observed.pane_id)
                .is_some_and(|pane| pane.reported_reference != reference_token);
            if turn_moved || reference_moved {
                record.notice_finalized = None;
            }
            if reference_moved {
                record.provider_waiting = false;
            }
            // Only an observed turn ending owes a notice judgment. A
            // restart seeds notifications without replaying past work.
            record.notice_owed =
                if !asks || !self.generator.held() || reference_token.is_none() || !turn.rests() {
                    None
                } else if turn_moved {
                    (stood == Some(TurnPhase::Working) || rested || record.notice_owed.is_some())
                        .then_some(turn.since)
                } else {
                    record.notice_owed
                };
            if record.provider_waiting {
                changed |= settle_recovery_notice(record, &self.target, &observed.pane_id);
            }
            let stood_for = Duration::from_millis(now_unix_ms.saturating_sub(turn.since));
            let left_end_due = now + LEFT_END_STANDS.saturating_sub(stood_for);
            match self.panes.get_mut(&observed.pane_id) {
                None => {
                    // Import a resumable legacy record even if no lifecycle
                    // or transcript content changed since the last daemon.
                    self.dirty = true;
                    // A restart resumes where it stopped: an unchanged pane
                    // whose position belongs to its current reference is
                    // not read until something moves (B10).
                    // An agent whose read reports its turns is read again
                    // unless its wait was read for this very state, so a
                    // record from before turns were read is not trusted.
                    let resumable = !fresh
                        && !seq_moved
                        && !status_moved
                        && reference_token.is_some()
                        && record.read_reference == reference_token
                        && record.checkpoint.is_some()
                        && (!agent.reports_turns()
                            || record.turns_seq == Some(record.state_change_seq));
                    let needs_read = !resumable || has_ledger;
                    record.first_read_owed = needs_read && reference_token.is_some();
                    self.next_generation += 1;
                    self.panes.insert(
                        observed.pane_id.clone(),
                        PaneState {
                            agent,
                            status,
                            turn,
                            left_end_due,
                            native_state: agent_turn::screen_word_for_ledger(
                                RecordReader(()),
                                &observed.status,
                            ),
                            reference: observed.reference.clone(),
                            reference_token: reference_token.clone(),
                            reported_reference: reference_token.clone(),
                            record_connection: if resumable {
                                RecordConnection::Confirmed
                            } else {
                                RecordConnection::Checking
                            },
                            metadata: (record.proven_for(reference_token.as_deref())
                                || (reference_token.is_none()
                                    && record.native_session_id.as_deref().is_some_and(|id| {
                                        label_reference_token(agent.as_str(), "id", id)
                                            == record.owner
                                    })
                                    && record.owner.is_some()))
                            .then(|| SessionMetadata::of_label(record)),
                            metadata_saved: None,
                            metadata_observed: None,
                            metadata_loaded: false,
                            cwd: observed.cwd.clone(),
                            account: observed.account.clone(),
                            generation: self.next_generation,
                            schedule: Schedule {
                                needs_read,
                                // Native-file titles and waits can change
                                // without an engine lifecycle transition,
                                // including at EOF.
                                follow_up_at: (resumable && agent.requires_native_file_proof())
                                    .then_some(now + FOLLOW_UP_READ),
                                ..Schedule::default()
                            },
                            follow_up_armed: status_moved,
                            refused: None,
                            input_observed_since_unix_ms: now_unix_ms,
                            claimed_submit: None,
                            answer_unwritten: None,
                            skip_reasons_logged: Default::default(),
                            tools: None,
                            waits_sent: None,
                        },
                    );
                }
                Some(pane) => {
                    if pane.reported_reference != reference_token
                        || pane.agent != agent
                        || pane.account != observed.account
                    {
                        // Another session, or none: everything in flight
                        // for the old one is dropped when it lands.
                        self.next_generation += 1;
                        pane.generation = self.next_generation;
                        pane.schedule.events.clear();
                        pane.schedule.events_loaded = false;
                        pane.schedule.next_analysis_at = None;
                        pane.schedule.follow_up_at = None;
                        pane.answer_unwritten = None;
                        pane.schedule.read_retries = 0;
                        pane.refused = None;
                        pane.schedule.needs_read = true;
                        pane.record_connection = RecordConnection::Checking;
                        // A newly reported session supersedes the provisional
                        // locator at once, before its asynchronous read lands.
                        // Missing hook identity keeps the last display only.
                        if pane.agent != agent || reference_token.is_some() {
                            pane.metadata = None;
                        }
                        pane.metadata_saved = None;
                        pane.metadata_observed = None;
                        pane.metadata_loaded = false;
                        pane.reference_token = reference_token.clone();
                        pane.reference = observed.reference.clone();
                        self.waiting
                            .retain(|unit| !is_pane(unit, &observed.pane_id));
                        changed = true;
                        crate::diagnostic!(json!({
                            "component": "labels",
                            "kind": "session.reference_changed",
                            "target": self.target,
                            "pane_id": observed.pane_id,
                            "reference": reference_token,
                            "generation": pane.generation,
                        }));
                    }
                    // The screen moving says the file may have grown, and the
                    // turn moving under a screen that stood says so as surely.
                    if seq_moved || status_moved || pane.turn != turn {
                        pane.schedule.read_retries = 0;
                        pane.schedule.needs_read = true;
                        pane.follow_up_armed = turn.working();
                    }
                    // The turn works again: its end, when it comes, waits
                    // for its context afresh.
                    if turn.working() {
                        pane.schedule.context_wait = None;
                    }
                    // A stop waiting for its answer ends when the agent works
                    // again or another stop comes, and its read with it.
                    if pane.answer_unwritten.as_ref().is_some_and(|wait| {
                        stop_shown(status, turn) == ScreenRead::Working
                            || wait.stop != (observed.state_change_seq, turn.since)
                    }) {
                        pane.answer_unwritten = None;
                    }
                    pane.agent = agent;
                    pane.status = status;
                    if pane.turn.since != turn.since {
                        pane.left_end_due = left_end_due;
                    }
                    pane.turn = turn;
                    pane.native_state =
                        agent_turn::screen_word_for_ledger(RecordReader(()), &observed.status);
                    pane.reported_reference = reference_token;
                    pane.cwd = observed.cwd.clone();
                    pane.account = observed.account.clone();
                }
            }
        }
        let gone: Vec<String> = self
            .panes
            .keys()
            .filter(|id| !seen.contains(id.as_str()))
            .cloned()
            .collect();
        for id in gone {
            self.forget_pane(&id);
        }
        if let Some(live) = live_panes {
            // An agent the engine lists is live even when its pane is not in
            // the pane list yet (a pane created between the two reads).
            let before = self.records.len();
            self.records
                .retain(|id, _| live.contains(id) || seen.contains(id.as_str()));
            if self.records.len() != before {
                self.dirty = true;
            }
        }
        self.schedule(now);
        self.persist(now);
        changed
    }

    /// Takes the core's latest pull request creation times and judges every
    /// session's sightings against them (D-31). Returns whether a row's pull
    /// requests changed.
    pub(crate) fn set_pull_request_times(&mut self, times: Arc<PullRequestTimes>) -> bool {
        if Arc::ptr_eq(&self.pull_request_times, &times) {
            return false;
        }
        self.pull_request_times = times;
        let mut changed = false;
        for record in self.records.values_mut() {
            changed |= record.facts.judge_created(&self.pull_request_times);
        }
        if changed {
            self.dirty = true;
            self.persist(Instant::now());
        }
        changed
    }

    /// Keeps each recent address this read sighted that the core's pull
    /// requests do not hold, once, so the core can read its project before
    /// the next re-read would (a session prints the address of a pull request
    /// it has just made). Only this Mac's projects have their pull requests
    /// read, so a device's worker keeps none.
    fn note_sighted(&mut self, pane_id: &str, sightings: &[PrSighting], now_unix_ms: u64) {
        if self.target != self.store.node() {
            return;
        }
        for sighting in sightings {
            if sighting_fresh_for(sighting.at_unix_ms, now_unix_ms).is_none() {
                continue;
            }
            let repository = sighting.repository.to_ascii_lowercase();
            let known =
                self.pull_request_times
                    .contains_key(&(repository.clone(), sighting.number))
                    || self.sighted.iter().any(|kept| {
                        kept.number == sighting.number && kept.repository == repository
                    });
            if !known {
                self.sighted.push(SightedPullRequest {
                    pane_id: pane_id.to_owned(),
                    repository,
                    number: sighting.number,
                    at_unix_ms: sighting.at_unix_ms,
                });
            }
        }
        if self.sighted.len() > SIGHTED_LIMIT {
            let dropped = self.sighted.len() - SIGHTED_LIMIT;
            self.sighted.sort_by_key(|sighting| sighting.at_unix_ms);
            self.sighted.drain(..dropped);
            crate::diagnostic!(json!({
                "component": "labels",
                "kind": "read.sighted_capped",
                "target": self.target,
                "pane_id": pane_id,
                "dropped": dropped,
            }));
        }
    }

    /// Keeps the Memory receipts a read of this target's sessions found. Only
    /// an id-referenced session in a known cwd can name the Project and
    /// session Memory checks a receipt against; which machines have Memory is
    /// the runtime's to decide (`Runtime::take_memory_handoff`).
    fn note_receipts(&mut self, pane_id: &str, receipts: &[MemoryReceiptPart]) {
        if receipts.is_empty() {
            return;
        }
        let Some(pane) = self.panes.get(pane_id) else {
            return;
        };
        let (Some((kind, session_id)), Some(cwd)) = (&pane.reference, &pane.cwd) else {
            return;
        };
        if kind != "id" {
            return;
        }
        let provider = pane.agent.as_str();
        self.receipts
            .extend(receipts.iter().map(|receipt| SightedMemoryReceipt {
                context_reset: receipt.context_reset,
                provider: provider.to_owned(),
                session_id: session_id.clone(),
                cwd: cwd.clone(),
                offset: receipt.offset,
                text: receipt.text.clone(),
            }));
        if self.receipts.len() > RECEIPT_LIMIT {
            let dropped = self.receipts.len() - RECEIPT_LIMIT;
            self.receipts.drain(..dropped);
            crate::diagnostic!(json!({
                "component": "labels",
                "kind": "read.memory_receipts_capped",
                "target": self.target,
                "pane_id": pane_id,
                "dropped": dropped,
            }));
        }
    }

    /// Takes the Memory receipts the reads since the last take found, and
    /// the sessions this target's live panes hold when they changed; `None`
    /// when there is nothing to hand over. Which machines have Memory is the
    /// runtime's to decide (`Runtime::take_memory_handoff`).
    pub(crate) fn take_memory_handoff(&mut self) -> Option<MemoryHandoff> {
        let live: std::collections::BTreeSet<MemorySession> = self
            .panes
            .values()
            .filter_map(|pane| match &pane.reference {
                Some((kind, session)) if kind == "id" => {
                    Some((pane.agent.as_str(), session.clone()))
                }
                _ => None,
            })
            .collect();
        let live_sessions = (live != self.handed_sessions).then(|| {
            self.handed_sessions = live.clone();
            live
        });
        let receipts = std::mem::take(&mut self.receipts);
        (!receipts.is_empty() || live_sessions.is_some()).then_some(MemoryHandoff {
            receipts,
            live_sessions,
        })
    }

    /// Takes what the reads since the last take sighted (`note_sighted`).
    pub(crate) fn take_sighted(&mut self) -> Vec<SightedPullRequest> {
        std::mem::take(&mut self.sighted)
    }

    /// Runs what came due: the generator role, provider waits, follow-up
    /// reads. Returns whether anything shown changed.
    /// Reads the sessions of `panes` again on the next schedule, for typed
    /// input waiting on the agent's own record (`delivery::typed`): an agent
    /// can write the prompt to its session file after the read its stop
    /// asked for. A pane this worker does not follow is skipped. Whether
    /// any read was asked.
    pub(crate) fn read_again(&mut self, panes: &[String]) -> bool {
        let mut asked = false;
        for pane_id in panes {
            if let Some(pane) = self.panes.get_mut(pane_id) {
                pane.schedule.needs_read |= pane.reference_token.is_some();
                asked |= pane.schedule.needs_read;
            }
        }
        asked
    }

    pub(crate) fn tick(&mut self, now: Instant) -> bool {
        let mut changed = self.ensure_generator(now);
        if !self.generator.held() {
            return changed;
        }
        let ids: Vec<String> = self.panes.keys().cloned().collect();
        for id in ids {
            let pane = self.panes.get_mut(&id).expect("listed above");
            if pane.schedule.follow_up_at.is_some_and(|at| now >= at) {
                pane.schedule.follow_up_at = None;
                pane.schedule.needs_read = true;
            }
            if let Some(wait) = pane.answer_unwritten.as_mut()
                && wait.due.is_some_and(|at| now >= at)
            {
                wait.due = None;
                pane.schedule.needs_read = true;
            }
            if pane.schedule.next_analysis_at.is_some_and(|at| now >= at) {
                pane.schedule.next_analysis_at = None;
                if pane.schedule.events_loaded {
                    changed |= self.decide(&Unit::Session(id), now);
                } else {
                    pane.schedule.needs_read |= pane.reference_token.is_some();
                }
            }
        }
        let numbers: Vec<u64> = self.threads.keys().copied().collect();
        for number in numbers {
            let thread = self.threads.get_mut(&number).expect("listed above");
            if thread.schedule.follow_up_at.is_some_and(|at| now >= at) {
                thread.schedule.follow_up_at = None;
                thread.schedule.needs_read = true;
            }
            if thread.schedule.next_analysis_at.is_some_and(|at| now >= at) {
                thread.schedule.next_analysis_at = None;
                // A running turn is read again first, so its start reads
                // what the turn has written by now, as a pane's start reads
                // its session file as it stands.
                if thread.schedule.events_loaded && !thread.turn.working {
                    changed |= self.decide(&Unit::Thread(number), now);
                } else {
                    thread.schedule.needs_read = true;
                }
            }
        }
        self.schedule(now);
        self.persist(now);
        changed
    }

    /// Takes the reader's and the analyzer's results. Returns whether
    /// anything shown changed.
    pub(crate) fn drain(&mut self, now: Instant, now_unix_ms: u64) -> bool {
        // A linked node's answer to the generator lock wakes the worker too.
        let mut changed = self.ensure_generator(now);
        while let Ok(result) = self.results.try_recv() {
            changed |= match result {
                WorkerResult::Read {
                    pane,
                    generation,
                    reference,
                    resolved_reference,
                    metadata,
                    from_start,
                    asked_under,
                    result,
                } => self.accept_read(
                    &pane,
                    generation,
                    &reference,
                    resolved_reference,
                    *metadata,
                    (from_start, asked_under),
                    *result,
                    (now, now_unix_ms),
                ),
                WorkerResult::ThreadRead {
                    number,
                    generation,
                    from_start,
                    result,
                } => self.accept_thread_read(number, generation, from_start, *result, now),
                WorkerResult::Analysis(outcome) => self.handle_analysis(*outcome, now),
                WorkerResult::Watch(super::session_watch::Told::Written(path)) => {
                    self.read_written(path.as_deref());
                    false
                }
                WorkerResult::Watch(super::session_watch::Told::Unwatched(files)) => {
                    self.unwatched(files);
                    false
                }
                WorkerResult::Watch(super::session_watch::Told::Ended {
                    reason,
                    unsupported,
                }) => {
                    self.watch_lost(&reason, unsupported);
                    false
                }
                WorkerResult::Metadata { write, result } => {
                    self.metadata_in_flight = false;
                    match result {
                        Ok(_) => {
                            if self
                                .pending_metadata
                                .get(&write.session)
                                .is_some_and(|current| {
                                    current.at_unix_ms == write.at_unix_ms
                                        && current.metadata == write.metadata
                                })
                            {
                                self.pending_metadata.remove(&write.session);
                            }
                            for (id, pane) in &mut self.panes {
                                if self.records.get(id).is_some_and(|record| {
                                    record.owner.as_deref() == Some(write.owner.as_str())
                                        && record.proven_for(pane.reference_token.as_deref())
                                        && pane.record_connection == RecordConnection::Confirmed
                                }) {
                                    pane.metadata_saved = Some(write.metadata.clone());
                                }
                            }
                            self.dirty = true;
                        }
                        Err(code) => {
                            if let Some(current) = self.pending_metadata.get_mut(&write.session) {
                                current.due = now + UNAVAILABLE_RETRY;
                            }
                            crate::diagnostic!(
                                json!({"component":"labels","kind":"record.write_failed","target":self.target,"code":code})
                            );
                        }
                    }
                    false
                }
            };
        }
        self.schedule(now);
        self.persist(now);
        changed
    }

    /// What these labels lay onto a projection; see [`LabelOverlay`].
    pub(crate) fn overlay(&self) -> LabelOverlay {
        LabelOverlay::of_records(self.records.iter(), self.generator.shows(), self.summaries)
            .with_refusals(self.panes.iter().filter_map(|(id, pane)| {
                pane.refused
                    .clone()
                    .map(|reason| (id.clone(), pane.reference_token.clone(), reason))
            }))
            .with_bindings(
                self.panes
                    .iter()
                    .filter(|_| self.generator.shows())
                    .filter_map(|(id, pane)| {
                        pane.metadata.clone().map(|mut metadata| {
                            if !self.summaries {
                                metadata.goal = None;
                                metadata.summary.clear();
                            }
                            (
                                id.clone(),
                                RecordBinding {
                                    provider: pane.agent.as_str().into(),
                                    reported_reference: pane.reported_reference.clone(),
                                    connection: pane.record_connection,
                                    metadata,
                                },
                            )
                        })
                    }),
            )
    }

    /// The edit of the launch records [`Self::account_of`] reads, which the
    /// core hands again only once they moved.
    pub(crate) fn account_launches_edit(&self) -> Option<(u64, u64)> {
        self.account_launches.as_ref().map(|(edit, _)| *edit)
    }

    /// Takes what `Runtime::account_launches` answered.
    pub(crate) fn follow_account_launches(
        &mut self,
        launches: ((u64, u64), crate::runtime::agent_choice::AccountReads),
    ) {
        self.account_launches = Some(launches);
    }

    /// The account the `kind` agent started under `name` whose
    /// conversation is `session` reads its sessions in, in this machine's
    /// pane `pane_id`, by the rule `Runtime::pane_account` follows
    /// (`agent_choice::pane_run`) over the reports and records the core
    /// handed this worker.
    pub(crate) fn account_of(
        &self,
        pane_id: &str,
        kind: &str,
        name: Option<&str>,
        session: Option<&str>,
    ) -> hide_agent_adapter::AccountKey {
        let reads = self.account_launches.as_ref().map(|(_, reads)| reads);
        let reported = reads
            .and_then(|reads| reads.reported.get(pane_id))
            .filter(|(agent, _)| {
                hide_agent_adapter::adapter(kind).map(|adapter| adapter.id) == Some(agent.as_str())
            })
            .map(|(_, key)| (key, None));
        let recorded = reads
            .and_then(|reads| reads.launches.get(pane_id))
            .filter(|launch| {
                crate::runtime::agent_choice::launch_describes(launch, kind, name, session)
            })
            .and_then(|launch| launch.profile.as_ref());
        crate::runtime::agent_choice::pane_run(reported, recorded).account
    }

    /// Takes what the core says labels follow: the operator's agent-summary
    /// switch, Hide AI's usage-limit pause and the output language of the
    /// requests made from now on; a label already shown keeps the language
    /// it was asked in (D-09). One call, so a caller cannot hand one without
    /// the others. Returns whether what the projection shows changed.
    pub(crate) fn follow_core(
        &mut self,
        summaries: bool,
        paused: bool,
        language: hide_ai::OutputLanguage,
        now: Instant,
    ) -> bool {
        self.language = language;
        self.follow_switches(summaries, paused, now)
    }

    /// Takes the operator's agent-summary switch alone; see
    /// [`Self::follow_switches`].
    #[cfg(test)]
    pub(crate) fn set_summaries(&mut self, on: bool, now: Instant) -> bool {
        self.follow_switches(on, self.paused, now)
    }

    /// Takes Hide AI's usage-limit pause alone; see
    /// [`Self::follow_switches`].
    #[cfg(test)]
    pub(crate) fn set_paused(&mut self, paused: bool, now: Instant) -> bool {
        self.follow_switches(self.summaries, paused, now)
    }

    /// Takes the switch and the pause together, then lets the asking follow
    /// them once, so a switch turned on in the same call a pause starts asks
    /// nothing. The switch off takes every AI field off the rows and on lays
    /// the stored labels again; the pause stops the asking only
    /// ([`Self::follow_asks`]), so the labels already made stay on the rows
    /// and a row the operator read does not change while its agent does
    /// nothing. Returns whether the rows' AI fields or the asking moved, the
    /// asking stopping settling the notices owed.
    fn follow_switches(&mut self, summaries: bool, paused: bool, now: Instant) -> bool {
        let asked = self.asks();
        let shown = self.summaries != summaries;
        if shown && summaries {
            self.summaries_on_since = crate::links::now_ms();
        }
        self.summaries = summaries;
        self.paused = paused;
        self.follow_asks(asked, now) | shown
    }

    /// Whether analyses are asked: summaries are on and Hide AI is not
    /// paused.
    fn asks(&self) -> bool {
        self.summaries && !self.paused
    }

    /// Starts or stops the asking when it moved from `asked`. Stopping
    /// cancels the request running and asks for nothing more; starting asks
    /// each pane for its current turn only, since the turns that ended while
    /// nothing was asked are not owed. Returns whether it moved.
    fn follow_asks(&mut self, asked: bool, now: Instant) -> bool {
        let on = self.asks();
        if on == asked {
            return false;
        }
        self.restart_context_waits();
        if on {
            let loaded = self
                .panes
                .iter()
                .filter(|(_, pane)| pane.schedule.events_loaded)
                .map(|(id, _)| Unit::Session(id.clone()))
                .chain(
                    self.threads
                        .iter()
                        .filter(|(_, thread)| thread.schedule.events_loaded)
                        .map(|(number, _)| Unit::Thread(*number)),
                )
                .collect::<Vec<_>>();
            for id in loaded {
                if !self.waiting.contains(&id) {
                    self.waiting.push_back(id);
                }
            }
            self.schedule(now);
        } else {
            self.waiting.clear();
            for record in self
                .records
                .values_mut()
                .chain(self.thread_records.values_mut())
            {
                record.finalize_notice();
            }
            if self.analysis_in_flight.is_some() {
                self.analyzer.cancel_running();
            }
        }
        true
    }

    /// Nothing is being read or analyzed and nothing waits to be.
    #[cfg(test)]
    pub(crate) fn settled(&self) -> bool {
        self.read_in_flight.is_none()
            && self.analysis_in_flight.is_none()
            && !self.metadata_in_flight
            && self.waiting.is_empty()
            && !self
                .panes
                .values()
                .any(|pane| pane.schedule.needs_read && pane.reference_token.is_some())
            && !self
                .threads
                .values()
                .any(|thread| thread.schedule.needs_read)
    }

    #[cfg(test)]
    pub(crate) fn reader_idle(&self) -> bool {
        self.read_in_flight.is_none()
    }

    #[cfg(test)]
    pub(crate) fn analyzer_idle(&self) -> bool {
        self.analysis_in_flight.is_none()
    }

    /// Takes the generator role when it is free. Returns whether this worker
    /// started or stopped generating; one that took the role over from
    /// another core reads again whatever moved while that one generated.
    fn ensure_generator(&mut self, now: Instant) -> bool {
        let (changed, took_over) = self.generator.ensure(now);
        if took_over {
            for pane in self.panes.values_mut() {
                pane.schedule.needs_read |= pane.reference_token.is_some();
            }
            for thread in self.threads.values_mut() {
                thread.schedule.needs_read = true;
            }
        }
        if changed {
            self.restart_context_waits();
        }
        changed
    }

    /// A wait for a turn's context that stood still (nothing was asked
    /// meanwhile) starts over rather than spending its limit at once.
    fn restart_context_waits(&mut self) {
        for pane in self.panes.values_mut() {
            pane.schedule.context_wait = None;
        }
        for thread in self.threads.values_mut() {
            thread.schedule.context_wait = None;
        }
    }

    /// The pane's or the thread's record.
    fn record(&self, unit: &Unit) -> Option<&PaneRecord> {
        match unit {
            Conversation::Session(id) => self.records.get(id),
            Conversation::Thread(number) => self.thread_records.get(number),
        }
    }

    /// The pane's or the thread's turns `decide` and `handle_analysis` read.
    fn unit_turns(&mut self, unit: &Unit) -> Option<Turns<'_>> {
        match unit {
            Conversation::Session(id) => self.panes.get_mut(id).map(PaneState::turns),
            Conversation::Thread(number) => self
                .threads
                .get_mut(number)
                .map(|thread| thread.turns(*number)),
        }
    }

    fn forget_pane(&mut self, pane_id: &str) {
        if self.panes.remove(pane_id).is_some() {
            self.waiting.retain(|unit| !is_pane(unit, pane_id));
        }
        if let Some(record) = self.records.get_mut(pane_id) {
            record.turn_end_owed = None;
        }
    }

    fn persist(&mut self, now: Instant) {
        if std::mem::take(&mut self.dirty) {
            for (id, pane) in &mut self.panes {
                let Some(record) = self
                    .records
                    .get(id)
                    .filter(|r| r.proven_for(pane.reference_token.as_deref()))
                else {
                    continue;
                };
                if pane.record_connection != RecordConnection::Confirmed {
                    continue;
                }
                let Some(_) = record.native_session_id.as_ref() else {
                    continue;
                };
                let mut metadata = SessionMetadata::of_label(record);
                if metadata.summary.is_empty() {
                    metadata.summary = pane
                        .metadata
                        .as_ref()
                        .map(|m| m.summary.clone())
                        .unwrap_or_default();
                }
                if let Some(old) = &pane.metadata {
                    // Before a complete read, the saved title stands.
                    if record.facts.custom_title_read == crate::session_names::Settled::Unread {
                        metadata.manual_title.clone_from(&old.manual_title);
                    }
                    for pr in &old.created_prs {
                        if !metadata
                            .created_prs
                            .iter()
                            .any(|(repo, number, _)| repo == &pr.0 && *number == pr.1)
                        {
                            metadata.created_prs.push(pr.clone());
                        }
                    }
                }
                metadata.created_prs.truncate(20);
                pane.metadata = Some(metadata.clone());
                if pane.metadata_observed.as_ref() == Some(&metadata) {
                    continue;
                }
                let session = SessionIdentity {
                    device_id: self
                        .target
                        .strip_prefix("device:")
                        .unwrap_or(&self.target)
                        .into(),
                    agent: pane.agent.as_str().into(),
                    session_id: record.native_session_id.clone().expect("checked above"),
                };
                if pane.metadata_saved.as_ref() != Some(&metadata)
                    || self
                        .pending_metadata
                        .get(&session)
                        .is_some_and(|write| write.metadata != metadata)
                {
                    if self
                        .pending_metadata
                        .get(&session)
                        .is_some_and(|write| write.metadata == metadata)
                    {
                        pane.metadata_observed = Some(metadata);
                        continue;
                    }
                    if !self.pending_metadata.contains_key(&session)
                        && self.pending_metadata.len() >= METADATA_WRITE_LIMIT
                    {
                        crate::diagnostic!(
                            json!({"component":"labels","kind":"record.write_capacity","target":self.target,"limit":METADATA_WRITE_LIMIT})
                        );
                        continue;
                    }
                    self.pending_metadata.insert(
                        session.clone(),
                        MetadataWrite {
                            session,
                            owner: record.owner.clone().expect("proven record"),
                            metadata: metadata.clone(),
                            at_unix_ms: super::overlay::unix_milliseconds(),
                            due: now,
                            merge_history: !pane.metadata_loaded,
                        },
                    );
                }
                pane.metadata_observed = Some(metadata);
            }
            self.store.save_target(&self.target, &self.records);
            if self.target == self.store.node() {
                self.store.save_threads(&self.thread_records);
            }
        }
    }

    fn schedule(&mut self, now: Instant) {
        if !self.generator.held() {
            return;
        }
        self.follow_watch();
        self.schedule_read();
        self.schedule_metadata(now);
        self.schedule_analysis(now);
    }

    fn schedule_metadata(&mut self, now: Instant) {
        if self.metadata_in_flight || self.read_in_flight.is_some() {
            return;
        }
        let Some(write) = self
            .pending_metadata
            .values()
            .find(|write| write.due <= now)
        else {
            return;
        };
        if lock(&self.ledger).is_none() {
            return;
        }
        self.metadata_in_flight = true;
        self.reader.write(write.clone());
    }

    fn schedule_read(&mut self) {
        if self.read_in_flight.is_some() || self.metadata_in_flight {
            return;
        }
        let next = self
            .panes
            .iter()
            .find(|(_, pane)| pane.schedule.needs_read)
            .map(|(id, _)| id.clone());
        let Some(id) = next else {
            self.schedule_thread_read();
            return;
        };
        let pane = self.panes.get_mut(&id).expect("found above");
        pane.schedule.needs_read = false;
        let record = self.records.get(&id);
        let reference = pane.reference_token.clone().unwrap_or_default();
        let same_file =
            record.is_some_and(|record| record.read_reference.as_ref() == Some(&reference));
        // An in-memory reader appends after the checkpoint; a reader that
        // lost its events (a restart) starts at the last human record, and a
        // new file starts at its beginning. While summaries are on, a usage
        // pause included (its end asks this pane), a pane with no goal yet
        // starts at the beginning too: its context is the operator's
        // requests from the first one on, and the first lies before the
        // last human record.
        let checkpoint = if !same_file {
            None
        } else if pane.schedule.events_loaded {
            record.and_then(|record| record.checkpoint.clone())
        } else if self.summaries && record.is_some_and(PaneRecord::needs_initial_context) {
            None
        } else {
            record.and_then(|record| record.anchor.clone())
        };
        let (kind, value) = pane.reference.clone().unwrap_or_default();
        let subagents = record
            .filter(|_| same_file)
            .map(|record| record.facts.subagents.clone())
            .unwrap_or_default();
        let turns = record
            .filter(|_| same_file)
            .and_then(|record| record.turns.clone());
        let job = ReadJob {
            pane: id.clone(),
            generation: pane.generation,
            reference,
            from_start: !pane.schedule.events_loaded || checkpoint.is_none(),
            asked_under: (
                record.map(|record| record.state_change_seq),
                pane.turn.since,
            ),
            request: LabelTranscriptRequest {
                agent: pane.agent,
                account: pane.account.clone(),
                reference_kind: kind,
                reference_value: value,
                cwd: pane.cwd.clone(),
                checkpoint,
                subagents,
                turns,
                tools: pane.tools.clone().filter(|_| same_file),
            },
            discover: pane.reported_reference.is_none(),
            import_legacy: !pane.metadata_loaded,
            metadata: record
                .filter(|record| {
                    pane.metadata_loaded && record.proven_for(pane.reference_token.as_deref())
                })
                .and_then(|record| Some((record.owner.clone()?, pane.metadata.clone()?))),
        };
        self.read_in_flight = Some(Unit::Session(id));
        self.reader.submit(job);
    }

    fn schedule_analysis(&mut self, now: Instant) {
        while self.analysis_in_flight.is_none() {
            let Some(id) = self.waiting.pop_front() else {
                return;
            };
            self.decide(&id, now);
        }
    }

    fn log_failure(&mut self, unit: &Unit, kind: &str, reason: &str) {
        let pane_id = match unit {
            Conversation::Session(id) => id,
            Conversation::Thread(number) => {
                let Some(thread) = self.threads.get_mut(number) else {
                    return;
                };
                let key = format!("{kind}:{reason}");
                if thread.schedule.last_failure.as_deref() != Some(key.as_str()) {
                    thread.schedule.last_failure = Some(key);
                    crate::diagnostic!(json!({
                        "component": "labels",
                        "kind": kind,
                        "target": self.target,
                        "pane_id": unit_name(unit),
                        "generation": thread.generation,
                        "reason": reason,
                    }));
                }
                return;
            }
        };
        let Some(pane) = self.panes.get_mut(pane_id) else {
            return;
        };
        let key = format!("{kind}:{reason}");
        if pane.schedule.last_failure.as_deref() == Some(key.as_str()) {
            return;
        }
        pane.schedule.last_failure = Some(key);
        crate::diagnostic!(json!({
            "component": "labels",
            "kind": kind,
            "target": self.target,
            "pane_id": pane_id,
            "reference": pane.reference_token,
            "generation": pane.generation,
            "reason": reason,
        }));
    }

    #[allow(clippy::too_many_arguments)]
    fn accept_read(
        &mut self,
        pane_id: &str,
        generation: u64,
        requested: &str,
        resolved: Option<(String, String)>,
        metadata: MetadataRead,
        position: (bool, (Option<u64>, u64)),
        result: Result<LabelTranscript, ReadFailure>,
        clock: (Instant, u64),
    ) -> bool {
        if self
            .read_in_flight
            .as_ref()
            .is_some_and(|unit| is_pane(unit, pane_id))
        {
            self.read_in_flight = None;
        }
        let Some(pane) = self
            .panes
            .get_mut(pane_id)
            .filter(|p| p.generation == generation)
        else {
            return false;
        };
        let previous = (pane.record_connection, pane.metadata.clone());
        let success = result.as_ref().is_ok_and(|read| {
            read.confirmed
                .native_session_id
                .as_deref()
                .is_some_and(|id| {
                    label_reference_token(pane.agent.as_str(), "id", id).as_deref()
                        == Some(read.confirmed.owner.as_str())
                })
        });
        if !success {
            pane.record_connection = RecordConnection::Unconfirmed;
            pane.schedule.follow_up_at = Some(clock.0 + UNAVAILABLE_RETRY);
            let changed = previous.0 != pane.record_connection;
            let current = pane.reference_token.clone();
            if let Err(error) = &result {
                let reason = match error {
                    ReadFailure::Unavailable(v)
                    | ReadFailure::Pending(v)
                    | ReadFailure::Refused(v) => v,
                };
                self.log_failure(
                    &Unit::Session(pane_id.to_owned()),
                    "session.unconfirmed",
                    reason,
                );
            }
            // Retain display history even when the current native read
            // revokes turn/control proof. A missing locator has no such proof.
            return if current.as_deref() == Some(requested) {
                changed
                    | self.handle_read(
                        pane_id, generation, requested, position, result, None, clock,
                    )
            } else {
                changed
            };
        }
        let reference = resolved
            .as_ref()
            .and_then(|(kind, value)| label_reference_token(pane.agent.as_str(), kind, value))
            .or_else(|| pane.reference_token.clone());
        let Some(reference) = reference else {
            return false;
        };
        if pane.reference_token.as_ref() != Some(&reference) {
            // A newly discovered B invalidates A's analyzer too, even on an
            // A -> B -> A walk with no hook reporting either transition.
            self.next_generation += 1;
            pane.generation = self.next_generation;
            pane.schedule.events.clear();
            pane.schedule.events_loaded = false;
            pane.schedule.next_analysis_at = None;
            pane.answer_unwritten = None;
            pane.metadata_saved = None;
            pane.metadata_observed = None;
            pane.metadata_loaded = false;
            self.waiting.retain(|unit| !is_pane(unit, pane_id));
        }
        pane.reference_token = Some(reference.clone());
        if let Some(resolved) = resolved {
            pane.reference = Some(resolved);
        }
        let current_generation = pane.generation;
        let same_owner = self.records.get(pane_id).is_some_and(|record| {
            result
                .as_ref()
                .is_ok_and(|read| record.owner.as_ref() == Some(&read.confirmed.owner))
        });
        let metadata_failed = metadata.failure.is_some();
        pane.metadata_loaded = !metadata_failed;
        if let Some(written) = metadata.persisted {
            pane.metadata_saved = Some(written.clone());
        }
        if let Some(code) = metadata.failure {
            crate::diagnostic!(
                json!({"component":"labels","kind":"record.read_failed","pane_id":pane_id,"code":code})
            );
        }
        let saved = metadata
            .value
            .or_else(|| same_owner.then(|| pane.metadata.clone()).flatten());
        // A resume argv is launch intent, not live identity: an agent can
        // choose another conversation without replacing its process. Read
        // the intended record, but grant no current facts or analysis until
        // the engine reports the conversation its hooks witnessed.
        if pane.reported_reference.is_none() {
            let read = result.as_ref().expect("native identity checked above");
            let mut display = saved
                .or_else(|| same_owner.then(|| pane.metadata.clone()).flatten())
                .unwrap_or_default();
            if read.title.is_some() {
                display.native_title = read.title.clone().filter(|value| !value.trim().is_empty());
            }
            if read.custom_title.is_some() {
                display.manual_title = read
                    .custom_title
                    .clone()
                    .filter(|value| !value.trim().is_empty());
            }
            pane.record_connection = RecordConnection::Unconfirmed;
            pane.metadata = Some(display);
            pane.schedule.follow_up_at = Some(clock.0 + UNAVAILABLE_RETRY);
            return previous != (pane.record_connection, pane.metadata.clone());
        }
        let mut changed = self.handle_read(
            pane_id,
            current_generation,
            &reference,
            position,
            result,
            saved.as_ref(),
            clock,
        );
        let record = &self.records[pane_id];
        let mut display = saved.unwrap_or_else(|| SessionMetadata::of_label(record));
        display.native_title.clone_from(&record.facts.title);
        // The ledger's manual title is a complete read's (`session_names`);
        // before one, the saved title stands.
        if let crate::session_names::Settled::Read(title) = &record.facts.custom_title_read {
            display.manual_title.clone_from(title);
        }
        if record.goal.is_some() {
            display.goal.clone_from(&record.goal);
        }
        if !record.line.is_empty() {
            display.summary.clone_from(&record.line);
        }
        for pr in &record.facts.created_prs {
            if !display
                .created_prs
                .iter()
                .any(|(repo, number, _)| *repo == pr.repository && *number == pr.number)
            {
                display
                    .created_prs
                    .push((pr.repository.clone(), pr.number, pr.sighted_at_unix_ms));
            }
        }
        display
            .created_prs
            .sort_by_key(|(_, _, at)| std::cmp::Reverse(*at));
        display.created_prs.truncate(20);
        let pane = self.panes.get_mut(pane_id).expect("accepted pane");
        pane.record_connection = RecordConnection::Confirmed;
        pane.metadata = Some(display);
        if metadata_failed {
            let retry = clock.0 + UNAVAILABLE_RETRY;
            pane.schedule.follow_up_at = Some(
                pane.schedule
                    .follow_up_at
                    .map_or(retry, |due| due.min(retry)),
            );
        }
        changed |= previous != (pane.record_connection, pane.metadata.clone());
        changed
    }

    #[allow(clippy::too_many_arguments)]
    fn handle_read(
        &mut self,
        pane_id: &str,
        generation: u64,
        reference: &str,
        (from_start, (asked_seq, asked_since)): (bool, (Option<u64>, u64)),
        result: Result<LabelTranscript, ReadFailure>,
        saved: Option<&SessionMetadata>,
        (now, now_unix_ms): (Instant, u64),
    ) -> bool {
        if self
            .read_in_flight
            .as_ref()
            .is_some_and(|unit| is_pane(unit, pane_id))
        {
            self.read_in_flight = None;
        }
        let Some(pane) = self.panes.get(pane_id) else {
            return false;
        };
        if pane.generation != generation || pane.reference_token.as_deref() != Some(reference) {
            return false;
        }
        let transcript = match result {
            Ok(transcript) => transcript,
            Err(ReadFailure::Unavailable(reason)) => {
                self.log_failure(
                    &Unit::Session(pane_id.to_owned()),
                    "read.unavailable",
                    &reason,
                );
                if let Some(pane) = self.panes.get_mut(pane_id) {
                    pane.schedule.follow_up_at = Some(now + UNAVAILABLE_RETRY);
                }
                return self.invalidate_turn_read(pane_id);
            }
            Err(ReadFailure::Pending(reason)) => {
                let pane = self.panes.get_mut(pane_id).expect("checked above");
                if !pane.schedule.retry_later(now) {
                    // Met the writer on every retry: no write lasts that
                    // long, but a writer that died holding its database
                    // leaves it held for good, and the row would go on
                    // naming a conversation no read can prove is still there.
                    return self.refuse_read(pane_id, READ_STALE, now);
                }
                self.log_failure(&Unit::Session(pane_id.to_owned()), "read.pending", &reason);
                // A transaction in flight says nothing about session identity.
                // Its previous wait is not proof of the current turn, however.
                let released = self.release_turn_end(pane_id);
                let changed = self
                    .records
                    .get_mut(pane_id)
                    .is_some_and(PaneRecord::void_read);
                self.dirty |= changed || released;
                return changed || released;
            }
            // Only a session whose file no read ever found recorded no turn: a
            // file read once and gone since says nothing of the turns it held,
            // and is refused as any read is, however often it is read again.
            Err(ReadFailure::Refused(reason))
                if reason == SESSION_FILE_MISSING
                    && self.records.get(pane_id).is_none_or(|record| {
                        record.found_reference.as_deref() != Some(reference)
                    }) =>
            {
                return self.read_no_record(pane_id, reference, asked_seq, now);
            }
            Err(ReadFailure::Refused(reason)) => return self.refuse_read(pane_id, &reason, now),
        };
        let mut changed = false;
        if let Some(id) = transcript.confirmed.native_session_id.as_deref()
            && label_reference_token(pane.agent.as_str(), "id", id).as_deref()
                != Some(transcript.confirmed.owner.as_str())
        {
            return self.refuse_read(pane_id, "label_session_id_mismatch", now);
        }
        let named_by_command = pane.agent.adapter().definition.title_command.is_some();
        let target = self.target.clone();
        let record = self
            .records
            .get_mut(pane_id)
            .expect("an observed pane has a record");
        let owner = transcript.confirmed.owner.clone();
        // Forgetting the verdicts forgets which submits they claimed too, so
        // the messages are judged again against every submit kept.
        let mut verdicts_forgotten = false;
        if record.owner.as_deref() != Some(owner.as_str()) {
            if record.owner.is_some() || record.goal.is_some() {
                crate::diagnostic!(json!({
                    "component": "labels",
                    "kind": "session.reset",
                    "target": target,
                    "pane_id": pane_id,
                    "reference": reference,
                    "generation": generation,
                }));
            }
            record.reset_session(Some(owner));
            record.forget_position();
            self.waiting.retain(|unit| !is_pane(unit, pane_id));
            verdicts_forgotten = true;
            changed = true;
        } else if transcript.rescanned.is_some()
            || record.incarnation.as_ref().is_some_and(|incarnation| {
                !hide_session::incarnation_continues(incarnation, &transcript.confirmed.incarnation)
            })
        {
            crate::diagnostic!(json!({
                "component": "labels",
                "kind": "session.transcript_restarted",
                "target": target,
                "pane_id": pane_id,
                "generation": generation,
                "reason": transcript.rescanned,
            }));
            record.reset_analysis();
            verdicts_forgotten = true;
            changed = true;
        }
        record.provider = Some(pane.agent.as_str().into());
        if let Some(saved) = saved {
            if record.facts.title.is_none() {
                record.facts.title.clone_from(&saved.native_title);
            }
            if record.facts.custom_title.is_none() {
                record.facts.custom_title.clone_from(&saved.manual_title);
            }
            if record.goal.is_none() {
                record.goal.clone_from(&saved.goal);
            }
            if record.analysis_turn_start.is_none() {
                record.analysis_turn_start = saved.analysed_start;
            }
            if record.analysis_turn_end.is_none() {
                record.analysis_turn_end = saved.analysed_end;
            }
        }
        if record.proven_reference.as_deref() != Some(reference) {
            record.proven_reference = Some(reference.to_owned());
            changed = true;
        }
        changed |= record.native_session_id != transcript.confirmed.native_session_id;
        record.native_session_id = transcript.confirmed.native_session_id.clone();
        changed |= record.native_source_path != transcript.confirmed.source_path;
        record.native_source_path = transcript.confirmed.source_path.clone();
        record.read_reference = Some(reference.to_owned());
        record.found_reference = Some(reference.to_owned());
        record.checkpoint = Some(transcript.checkpoint.clone());
        if from_start || transcript.anchor.is_some() {
            record.anchor = transcript.anchor.clone();
        }
        record.incarnation = Some(transcript.confirmed.incarnation.clone());
        // The wait is bound to the state the read was asked under, and known
        // only once the backlog is read (D-06).
        let waited = (
            record.turn_read(),
            record.user_turn(),
            record.wake_read(),
            record.turn_ended(),
            record.answered_calls(),
            record.continued_elsewhere(),
            record.continued_in().map(str::to_owned),
        );
        let lost_before = record
            .turns
            .as_ref()
            .and_then(hide_session::turns::TurnTracker::wake_loss);
        record.turns = transcript.turns.clone();
        record.turns_seq = asked_seq.filter(|_| !transcript.has_more);
        record.read_since = (!transcript.has_more).then_some(asked_since);
        changed |= !transcript.has_more && std::mem::take(&mut record.first_read_owed);
        record.turns_at_rest = record.at_rest_under(asked_seq);
        changed |= record.unrecorded.take().is_some();
        changed |= (
            record.turn_read(),
            record.user_turn(),
            record.wake_read(),
            record.turn_ended(),
            record.answered_calls(),
            record.continued_elsewhere(),
            record.continued_in().map(str::to_owned),
        ) != waited;
        // The read the turn's end was owed landed. The read moved `turns_seq`
        // to the state it was owed for, so the release is published with it.
        if record.turn_end_owed.is_some() && record.turn_end_owed == record.turns_seq {
            record.turn_end_owed = None;
        }
        let lost_now = record
            .turns
            .as_ref()
            .and_then(hide_session::turns::TurnTracker::wake_loss);
        if lost_before.is_none()
            && let Some(cause) = lost_now
        {
            crate::diagnostic!(wake_loss_diagnostic(pane_id, cause));
        }
        self.dirty = true;
        let pane = self.panes.get_mut(pane_id).expect("checked above");
        if verdicts_forgotten {
            pane.claimed_submit = None;
        }
        pane.tools = transcript.tools.clone();
        let mut failed_tools = transcript.failed_tools.clone();
        // A stopped agent's turn is over once its records are read through.
        if !transcript.has_more
            && pane.turn.rests()
            && let Some(tools) = pane.tools.as_mut()
        {
            failed_tools.extend(tools.end_turn());
        }
        let session = record.native_session_id.as_deref();
        let mut facts = failed_tools
            .into_iter()
            .map(|failure| (Signal::FailedTool, failure.head, failure.at_unix_ms, None))
            .collect::<Vec<_>>();
        // The agent stopped for the operator: a native question, or the engine's
        // `blocked` (a permission or input prompt). A plan waiting for
        // approval is the turn's own end, not a stop.
        let waits = [
            (record
                .turns
                .as_ref()
                .and_then(hide_session::turns::TurnTracker::waiting)
                == Some(hide_session::turns::Waiting::Question))
            .then_some("question"),
            (pane.status == ScreenRead::Asking).then_some("blocked"),
        ];
        if let Some(session) = session {
            if pane
                .waits_sent
                .as_ref()
                .is_none_or(|(sent, _)| sent != session)
            {
                pane.waits_sent = Some((session.to_owned(), Vec::new()));
                // A session new to this pane, once, for the watch after a
                // merge (PRD hide-ai-suggestions B15).
                send_session_seen(
                    &self.suggestions,
                    &target,
                    pane.agent,
                    session,
                    pane.cwd.as_deref(),
                );
            }
            let sent = &mut pane.waits_sent.as_mut().expect("set above").1;
            for wait in waits.into_iter().flatten() {
                if !sent.contains(&wait) {
                    sent.push(wait);
                    facts.push((Signal::AgentWait, wait.to_owned(), 0, None));
                }
            }
        }
        if !facts.is_empty() {
            send_suggestion_records(
                &self.suggestions,
                &target,
                pane.agent.as_str(),
                session,
                pane.cwd.as_deref(),
                None,
                facts,
            );
        }
        let submits = self.input.submits(&target, pane_id);
        let bells = self.input.bells(&target, pane_id);
        // Migrate Pi names written by older readers before applying the next
        // name (including an explicit clear). Older remote helpers use that
        // same source-less custom slot, so their reads are demoted too.
        if named_by_command && let Some(name) = record.facts.custom_title.take() {
            record.facts.title = Some(name);
            changed = true;
        }
        changed |= record.facts.fold(
            ReadFacts {
                events: &transcript.events,
                title: if named_by_command {
                    transcript
                        .title
                        .as_deref()
                        .or(transcript.custom_title.as_deref())
                } else {
                    transcript.title.as_deref()
                },
                custom_title: if named_by_command {
                    None
                } else {
                    transcript.custom_title.as_deref()
                },
                sightings: &transcript.pr_sightings,
                subagents: &transcript.subagents,
            },
            InputView {
                submits: &submits,
                bells: &bells,
                observed_since_unix_ms: pane.input_observed_since_unix_ms,
                claimed: &mut pane.claimed_submit,
            },
            &LogTarget {
                target: &target,
                pane_id,
            },
        );
        changed |= record.facts.judge_created(&self.pull_request_times);
        // Only a read that reached the end says which manual title is the
        // agent's last (`session_names`).
        let read = crate::session_names::Settled::Read(record.facts.custom_title.clone());
        if !transcript.has_more && record.facts.custom_title_read != read {
            record.facts.custom_title_read = read;
            changed = true;
        }
        // Use the same kept requester verdict as labels. Sender envelopes
        // remain other-agent messages even when they are the first message.
        if let Some(native_id) = record.native_session_id.clone() {
            let session = SessionIdentity {
                device_id: self
                    .target
                    .strip_prefix("device:")
                    .unwrap_or(&self.target)
                    .to_owned(),
                agent: pane.agent.as_str().to_owned(),
                session_id: native_id,
            };
            let context = client_in(&self.ledger).and_then(|client| client.context(&session));
            // A missing or evicted context is unknown lineage, not a root.
            let parent = context
                .as_ref()
                .and_then(|context| context.parent_name.clone());
            // A request is the work's author's; a letter (an envelope, or the
            // doorbell's line Hide typed) keeps its sender and stays in the
            // record as a letter (D-18, D-19); anything else is not the
            // record's.
            let letter = |event: &LabelEvent| match record.facts.requester_at(event.offset) {
                Some(Requester::Named(name)) => Some(name.clone()),
                _ => event.sender.clone(),
            };
            let recorded = transcript
                .events
                .iter()
                .filter(|event| {
                    event.is_message() && (!event.text.trim().is_empty() || event.images > 0)
                })
                .filter_map(|event| {
                    let letter_from = if record.facts.feeds_work(event, parent.as_deref()) {
                        None
                    } else {
                        Some(letter(event)?)
                    };
                    Some(RecordedRequest {
                        offset: event.offset,
                        at_unix_ms: event.at_unix_ms,
                        text: hide_session::links::cut(&event.text),
                        author: if parent.is_some() {
                            WorkAuthor::Parent
                        } else {
                            WorkAuthor::Operator
                        },
                        images: event.images,
                        letter_from,
                        count: 1,
                        ..RecordedRequest::default()
                    })
                })
                .collect::<Vec<_>>();
            let excluded = transcript
                .events
                .iter()
                .filter(|event| {
                    event.is_message()
                        && context.is_some()
                        && !recorded
                            .iter()
                            .any(|request| request.offset == event.offset)
                })
                .map(|event| event.offset)
                .collect::<Vec<_>>();
            let requests = recorded;
            if let Some(client) = client_in(&self.ledger) {
                let unjudged = requests
                    .iter()
                    .filter(|request| {
                        request.letter_from.is_none()
                            && (!self.summaries || request.at_unix_ms < self.summaries_on_since)
                    })
                    .map(|request| request.offset)
                    .collect();
                for update in [
                    LedgerUpdate::Requests {
                        session: session.clone(),
                        cwd: pane.cwd.clone().unwrap_or_default(),
                        path: record.native_source_path.clone(),
                        requests,
                    },
                    LedgerUpdate::ExcludeRequests {
                        session: session.clone(),
                        parent_name: parent.clone(),
                        offsets: excluded,
                    },
                    LedgerUpdate::Unjudged {
                        session: session.clone(),
                        offsets: unjudged,
                    },
                    LedgerUpdate::Title {
                        session,
                        native_title: record.facts.title.clone(),
                        manual_title: record.facts.custom_title.clone(),
                        settled: !transcript.has_more,
                        state: pane
                            .native_state
                            .clone()
                            .unwrap_or_else(|| "unknown".to_owned()),
                    },
                ] {
                    if let Err(code) = client.ledger(update) {
                        crate::diagnostic!(
                            json!({"component":"labels","kind":"ledger.enqueue_failed","pane_id":pane_id,"code":code})
                        );
                    }
                }
            }
        }
        self.note_sighted(pane_id, &transcript.pr_sightings, now_unix_ms);
        self.note_receipts(pane_id, &transcript.memory_receipts);
        let pane = self.panes.get_mut(pane_id).expect("checked above");
        let new_reason = transcript
            .skipped_reasons
            .keys()
            .any(|reason| !pane.skip_reasons_logged.contains(reason));
        if transcript.skipped_lines > 0 || new_reason {
            crate::diagnostic!(json!({
                "component": "labels",
                "kind": "read.lines_skipped",
                "target": target,
                "pane_id": pane_id,
                "lines": transcript.skipped_lines,
                "reasons": transcript.skipped_reasons,
            }));
            pane.skip_reasons_logged
                .extend(transcript.skipped_reasons.keys().cloned());
        }
        pane.schedule.last_failure = None;
        pane.refused = None;
        pane.schedule.read_retries = 0;
        if from_start || transcript.rescanned.is_some() {
            pane.schedule.events.clear();
        }
        pane.schedule.events.extend(transcript.events);
        // A reader that starts over reads the first words of such a turn
        // without the line before them, which the session's file does not hold.
        if let Some(began) = self
            .records
            .get(pane_id)
            .and_then(|record| record.judged.as_ref()?.began)
        {
            begin_own_turn(&mut pane.schedule.events, began);
        }
        retain_bounded(&mut pane.schedule.events);
        pane.schedule.events_loaded = true;
        if transcript.has_more {
            // Finish the backlog before naming a task from part of it.
            pane.schedule.needs_read = true;
            return changed;
        }
        changed |= self.settle_end(pane_id, now);
        let pane = self.panes.get_mut(pane_id).expect("checked above");
        // A line and its end belong to the Human turn that was analyzed.
        // A new turn can begin while the engine still reports Working, or while
        // the old turn's end analysis is in flight.
        if let Some(turn) = turn_key(pane.schedule.events.make_contiguous())
            && let Some(record) = self.records.get_mut(pane_id)
            && record.analysis_turn_start != Some(turn)
            && (record.end.is_some() || !record.line.is_empty())
        {
            record.line.clear();
            record.end = None;
            self.dirty = true;
            changed = true;
        }
        let armed = std::mem::take(&mut pane.follow_up_armed);
        let submitted_before = self.analysis_in_flight.clone();
        changed |= self.decide(&Unit::Session(pane_id.to_owned()), now);
        // The turn started but its prompt was not written yet: one more
        // read shortly after, rather than naming the task at its end.
        if armed
            && let Some(pane) = self.panes.get_mut(pane_id)
            && pane.turn.working()
            && self.analysis_in_flight == submitted_before
            && !self.waiting.iter().any(|unit| is_pane(unit, pane_id))
        {
            let record = &self.records[pane_id];
            let events = pane.schedule.events.make_contiguous();
            let start_owed = in_own_turn(events)
                || turn_key(events).is_none_or(|turn| record.analysis_turn_start == Some(turn));
            if start_owed {
                pane.schedule.follow_up_at = Some(now + FOLLOW_UP_READ);
            }
        }
        self.await_answer(pane_id, now);
        // One serialized, budgeted read per native-file pane, no sooner than
        // three seconds after its last result. The existing worker owns the
        // I/O; unchanged facts neither publish nor rewrite the saved store.
        if let Some(pane) = self.panes.get_mut(pane_id)
            && pane.agent.requires_native_file_proof()
        {
            pane.schedule.follow_up_at = Some(now + FOLLOW_UP_READ);
        }
        changed
    }

    /// The engine reads a stop from the agent's screen, and the agent writes
    /// its records after: a read under the stop can find the operator's
    /// message still last, the turn's answer not yet in the file, and with
    /// nothing else moving no read would come again, so the turn's end would
    /// never be judged. Such a stop reads its session again after
    /// `FOLLOW_UP_READ` and then on `READ_RETRY_BACKOFF`, on a deadline of
    /// its own ([`AnswerWait`]), until a read finds the answer, the agent
    /// works again, another stop comes or the pane reads another session;
    /// past the backoff it waits for the agent's next state change and says
    /// so once. A dialog's stop (`blocked`) is the same: Claude Code draws
    /// its question before it writes the call that asks it, so the read under
    /// the dialog can find no call for the dialog to be about, and the
    /// question would wait wordless. An agent whose session is read on a
    /// cadence of its own (`requires_native_file_proof`) needs none.
    fn await_answer(&mut self, pane_id: &str, now: Instant) {
        let (Some(pane), Some(record)) = (self.panes.get_mut(pane_id), self.records.get(pane_id))
        else {
            return;
        };
        // The read is owed whatever the summary switch says: the turn's end
        // and the calls it answered are what a letter's approval hold ends
        // on (`agent_hooks::facts::end_by_session_read`).
        let owner = record.owner.as_ref().filter(|_| {
            !pane.agent.requires_native_file_proof()
                && stop_unwritten(
                    stop_shown(pane.status, pane.turn),
                    pane.schedule.events.make_contiguous(),
                    record.turns.as_ref(),
                )
        });
        let Some(owner) = owner else {
            pane.answer_unwritten = None;
            return;
        };
        let seq = record.state_change_seq;
        let stop = (seq, pane.turn.since);
        let spent = match &pane.answer_unwritten {
            Some(wait) if wait.owner == *owner && wait.stop == stop => wait.spent,
            _ => 0,
        };
        // The answer usually lands within a second of the stop, so the first
        // read again comes at the follow-up interval and the backoff after it.
        let wait = match usize::from(spent) {
            0 => Some(FOLLOW_UP_READ),
            spent => READ_RETRY_BACKOFF.get(spent - 1).copied(),
        };
        // The session file's node says when the record is written: it is
        // read again then, and no clock is needed while the watch holds.
        let watched = record.native_source_path.clone().filter(|path| {
            self.watch_sessions && !self.watch_failed && !self.unwatchable.contains(path)
        });
        if watched.is_none() && wait.is_none() && usize::from(spent) == READ_RETRY_BACKOFF.len() + 1
        {
            crate::diagnostic!(json!({
                "component": "labels",
                "kind": "turn_end.unwritten",
                "target": self.target,
                "pane_id": pane_id,
                "session_id": record.native_session_id,
                "state_change_seq": seq,
                "status": pane.status,
                "message": "A stopped turn's answer, or the call its dialog asks about, never reached its session file; the read waits for the agent's next state change",
            }));
        }
        pane.answer_unwritten = Some(AnswerWait {
            owner: owner.clone(),
            stop,
            spent: spent.saturating_add(1),
            due: wait.filter(|_| watched.is_none()).map(|wait| now + wait),
            watched,
        });
    }

    /// A watched session file was written, or any may have been (`None`):
    /// each stop waiting on it is read again now.
    fn read_written(&mut self, path: Option<&str>) {
        for pane in self.panes.values_mut() {
            let Some(watched) = pane
                .answer_unwritten
                .as_ref()
                .and_then(|wait| wait.watched.as_deref())
            else {
                continue;
            };
            if path.is_none_or(|path| path == watched) {
                pane.schedule.needs_read = true;
            }
        }
    }

    /// Has the node watch the session files the waiting stops wait on, and
    /// no others; past the node's limit the rest are read again on the
    /// clock. A watch that cannot start goes the way of one that ended.
    fn follow_watch(&mut self) {
        if !self.watch_sessions || self.watch_failed {
            return;
        }
        let waiting: std::collections::BTreeSet<&str> = self
            .panes
            .iter()
            .filter(|(_, pane)| pane.answer_unwritten.is_some())
            .filter_map(|(pane_id, _)| self.records.get(pane_id)?.native_source_path.as_deref())
            .collect();
        self.unwatchable
            .retain(|path| waiting.contains(path.as_str()));
        let mut wanted: std::collections::BTreeSet<String> = self
            .panes
            .values()
            .filter_map(|pane| pane.answer_unwritten.as_ref()?.watched.clone())
            .collect();
        let over: Vec<String> = wanted
            .iter()
            .skip(hide_node_link::sessions::SESSION_WATCH_LIMIT)
            .cloned()
            .collect();
        if !over.is_empty() {
            for path in &over {
                wanted.remove(path);
            }
            self.read_on_clock(|watched| over.iter().any(|path| path == watched));
        }
        let sender = self.sender.clone();
        let wake = Arc::clone(&self.wake);
        let source = Arc::clone(&self.source);
        let followed = self.session_watches.follow(
            &wanted,
            || source.node(),
            move |told| {
                if sender.send(WorkerResult::Watch(told)).is_ok() {
                    wake();
                }
            },
        );
        if let Err(reason) = followed {
            self.watch_lost(&reason, false);
        }
    }

    /// The node's watch ended or could not start: the stops it watched for
    /// are read again on the clock, and a later stop starts another watch,
    /// unless the node does not know the call, which no later watch changes.
    fn watch_lost(&mut self, reason: &str, unsupported: bool) {
        crate::diagnostic!(json!({
            "component": "labels",
            "kind": "session_watch.failed",
            "target": self.target,
            "error": reason,
            "unsupported": unsupported,
        }));
        self.watch_failed |= unsupported;
        self.session_watches.stop();
        self.read_on_clock(|_| true);
    }

    /// The node could not watch these session files: the cause is logged,
    /// and the stops waiting on them are read on the clock until each ends.
    fn unwatched(&mut self, files: Vec<(String, String)>) {
        let reasons: std::collections::BTreeSet<&str> =
            files.iter().map(|(_, reason)| reason.as_str()).collect();
        crate::diagnostic!(json!({
            "component": "labels",
            "kind": "session_watch.unwatched",
            "target": self.target,
            "files": files.len(),
            "reasons": reasons,
        }));
        self.unwatchable
            .extend(files.into_iter().map(|(path, _)| path));
        let unwatchable = std::mem::take(&mut self.unwatchable);
        self.read_on_clock(|watched| unwatchable.contains(watched));
        self.unwatchable = unwatchable;
    }

    /// The stops waiting on a file `which` names are read again after
    /// [`FOLLOW_UP_READ`] rather than on the file's write.
    fn read_on_clock(&mut self, which: impl Fn(&str) -> bool) {
        let now = Instant::now();
        for pane in self.panes.values_mut() {
            if let Some(wait) = pane.answer_unwritten.as_mut()
                && wait.watched.as_deref().is_some_and(&which)
            {
                wait.watched = None;
                wait.due = Some(now + FOLLOW_UP_READ);
            }
        }
    }

    /// A read that found no session file for `reference`, which no read has
    /// found before: the read is refused
    /// as any other is, and what it found is a fact of its own, laid for the
    /// state it was asked under: the session recorded no turn, so a turn the
    /// agent was given and the engine reads at rest never ran. The turn end
    /// the state owed has its read.
    fn read_no_record(
        &mut self,
        pane_id: &str,
        reference: &str,
        asked_seq: Option<u64>,
        now: Instant,
    ) -> bool {
        let landed = asked_seq.and_then(|seq| {
            let record = self.records.get_mut(pane_id)?;
            (record.turn_end_owed == Some(seq)).then(|| record.turn_end_owed.take())
        });
        let changed = self.refuse_read(pane_id, SESSION_FILE_MISSING, now) || landed.is_some();
        let Some(record) = self.records.get_mut(pane_id) else {
            return changed;
        };
        // Read while the agent works, a missing file is a first record still
        // to come, not a turn that never ran.
        let found = asked_seq
            .filter(|_| record.at_rest_under(asked_seq))
            .map(|seq| (reference.to_owned(), seq));
        let moved = record.unrecorded != found;
        record.unrecorded = found;
        changed || moved
    }

    /// A failed reread cannot certify the previous native wait for this state.
    /// Keep its bounded tracker/checkpoint for a later successful continuation.
    /// A read that refused: what it proved of the session is gone, and the
    /// pane is read again when its refusal can clear.
    fn refuse_read(&mut self, pane_id: &str, reason: &str, now: Instant) -> bool {
        self.log_failure(&Unit::Session(pane_id.to_owned()), "read.refused", reason);
        let mut changed = false;
        if let Some(pane) = self.panes.get_mut(pane_id) {
            let refused = (!refusal_clears_by_itself(reason)).then(|| reason.to_owned());
            changed = pane.refused != refused;
            pane.refused = refused;
            if pane.agent.requires_native_file_proof() {
                pane.schedule.follow_up_at = Some(now + UNAVAILABLE_RETRY);
            } else if refusal_clears_by_itself(reason) && !pane.schedule.retry_later(now) {
                self.log_failure(
                    &Unit::Session(pane_id.to_owned()),
                    "read.retry_capped",
                    reason,
                );
            }
        }
        self.invalidate_turn_read(pane_id) || changed
    }

    fn invalidate_turn_read(&mut self, pane_id: &str) -> bool {
        let released = self.release_turn_end(pane_id);
        let first = self.first_read_ended(pane_id);
        self.revoke_turn_read(pane_id) || released || first
    }

    /// The pane's session was read, or could not be. Whether that was this
    /// worker's first read of it.
    fn first_read_ended(&mut self, pane_id: &str) -> bool {
        self.records
            .get_mut(pane_id)
            .is_some_and(|record| std::mem::take(&mut record.first_read_owed))
    }

    /// A read that failed cannot say whether a task will wake the agent, and
    /// never will for this state, so the row goes back to what the engine reports.
    /// The hold ends on every path of the read, not on a timer: the read has
    /// its own bound (`DEVICE_READ_TIMEOUT`).
    fn release_turn_end(&mut self, pane_id: &str) -> bool {
        let Some(owed) = self.records.get_mut(pane_id).and_then(|record| {
            let notice = record.finalize_notice();
            record.turn_end_owed.take().or(notice)
        }) else {
            return false;
        };
        crate::diagnostic!(json!({
            "component": "labels",
            "kind": "turn_end.unread",
            "target": self.target,
            "pane_id": pane_id,
            "state_change_seq": self.records[pane_id].state_change_seq,
            "owed": owed,
            "message": "The session read for a turn that just ended failed; the row is shown as the engine reports it",
        }));
        true
    }

    fn revoke_turn_read(&mut self, pane_id: &str) -> bool {
        if self
            .panes
            .get(pane_id)
            .is_some_and(|pane| pane.agent.requires_native_proof())
        {
            let changed = self.records.get(pane_id).is_some_and(|record| {
                record.owner.is_some()
                    || record.proven_reference.is_some()
                    || record.native_session_id.is_some()
                    || record.turns_seq.is_some()
            });
            if let Some(record) = self.records.get_mut(pane_id) {
                record.reset_session(None);
                record.forget_position();
            }
            if let Some(pane) = self.panes.get_mut(pane_id) {
                pane.schedule.events.clear();
                pane.schedule.events_loaded = false;
                pane.claimed_submit = None;
                pane.answer_unwritten = None;
            }
            self.waiting.retain(|unit| !is_pane(unit, pane_id));
            self.dirty |= changed;
            return changed;
        }
        let changed = self
            .records
            .get_mut(pane_id)
            .is_some_and(PaneRecord::void_read);
        self.dirty |= changed;
        changed
    }

    /// Decides the end judged last, on the row or set aside from it
    /// (`JudgedEnd`), once a read asked under the state the agent stands in has
    /// landed:
    ///
    /// - Another message, or a turn the records say the agent began by itself:
    ///   it is that earlier turn's, which the session's record holds.
    /// - The person stopped the agent: it is over.
    /// - New words with neither before them: the agent went on after an end it
    ///   had come to, so they are a turn of its own, judged and recorded under
    ///   its own place.
    /// - Nothing new, and the agent rests: those are still its last words, and
    ///   the judgment of them goes back on the row, asked for once.
    ///
    /// It waits while the agent works in silence or asks, while a read fails
    /// and through a restart. Another session in the pane, or this one's file
    /// written anew, forgets it (`PaneRecord::reset_analysis`).
    /// Returns whether anything shown changed.
    fn settle_end(&mut self, pane_id: &str, now: Instant) -> bool {
        let (Some(pane), Some(record)) =
            (self.panes.get_mut(pane_id), self.records.get_mut(pane_id))
        else {
            return false;
        };
        let Some(judged) = record.judged.as_ref() else {
            return false;
        };
        let set_aside = judged.set_aside.is_some();
        if !set_aside && record.shown_end().is_none() || record.read_since != Some(pane.turn.since)
        {
            return false;
        }
        let events = pane.schedule.events.make_contiguous();
        let Some(turn) = turn_key(events) else {
            return false;
        };
        let interrupted = record
            .turn_ended()
            .is_some_and(|(_, ended)| ended == hide_session::turns::TurnEnded::Interrupted);
        let new_words = events
            .iter()
            .find(|event| {
                event.kind == LabelEventKind::Assistant
                    && judged.reply.is_none_or(|reply| event.offset > reply)
            })
            .map(|event| event.offset);
        let outcome = if turn != judged.turn {
            "another_turn"
        } else if interrupted {
            "interrupted"
        } else if new_words.is_some() {
            "went_on"
        } else if !set_aside || !pane.turn.rests() {
            return false;
        } else {
            // The hook tells a rest before the agent writes its last words, so
            // a read between the two finds none.
            let rested = pane.left_end_due.checked_sub(LEFT_END_STANDS);
            let due = rested.map_or(now, |rested| rested + FOLLOW_UP_READ);
            let told_first = pane.status != ScreenRead::AtRest;
            let unrecorded = record
                .turns
                .as_ref()
                .is_some_and(hide_session::turns::TurnTracker::end_unrecorded);
            if told_first && unrecorded && now < due {
                pane.schedule.follow_up_at = Some(due);
                return false;
            }
            "laid"
        };
        // Another turn's reading takes the last one's line and end off the row.
        if !set_aside && outcome != "went_on" {
            return false;
        }
        if outcome == "went_on" {
            record.set_end_aside();
        }
        let judged = record.judged.as_mut().expect("checked above");
        let said = judged.set_aside.take();
        if outcome == "went_on" {
            judged.began = new_words;
            begin_own_turn(&mut pane.schedule.events, new_words.expect("checked above"));
            retain_bounded(&mut pane.schedule.events);
            let unit = Unit::Session(pane_id.to_owned());
            if !self.waiting.contains(&unit) {
                self.waiting.push_back(unit);
            }
        }
        let laid = said.filter(|_| outcome == "laid");
        let changed = laid.is_some() || !set_aside;
        if let Some(said) = laid {
            record.lay_end(said);
            // The end this rest owed a judgment of has one.
            if record.notice_owed == Some(pane.turn.since) {
                record.notice_owed = None;
            }
        }
        self.dirty = true;
        crate::diagnostic!(json!({
            "component": "labels", "kind": "end.settled", "target": self.target,
            "pane_id": pane_id, "turn": format!("{turn:016x}"), "outcome": outcome,
        }));
        changed
    }

    /// Whether the pane owes an analysis now and, if the analyzer is free
    /// for this server, hands it in. Returns whether anything shown changed.
    fn decide(&mut self, unit: &Unit, now: Instant) -> bool {
        if !self.asks() {
            return false;
        }
        // A pane's conversation or a Hide Bot thread's, judged alike (PRD
        // bot-thread-analysis D-01).
        let thread = unit.thread();
        let name = unit_name(unit);
        let pane_id: &str = &name;
        let pane = match unit {
            Conversation::Session(id) => self.panes.get_mut(id).map(PaneState::turns),
            Conversation::Thread(number) => self
                .threads
                .get_mut(number)
                .map(|state| state.turns(*number)),
        };
        let Some(pane) = pane else {
            return false;
        };
        let Some(record) = record_of(&mut self.records, &mut self.thread_records, unit) else {
            return false;
        };
        let (Some(owner), Some(reference)) = (record.owner.clone(), pane.reference.clone()) else {
            return false;
        };
        if !record.proven_for(Some(&reference)) || !pane.schedule.events_loaded {
            return false;
        }
        // A previous turn's cached events cannot settle a new stop while
        // its own read is still in flight.
        if record.notice_owed.is_some() && record.read_since != record.notice_owed {
            return false;
        }
        let events = pane.schedule.events.make_contiguous();
        let working = pane.working;
        // The end this rest owes is one set aside, still to be decided
        // (`settle_end`): its notice waits for that.
        if !working
            && record
                .judged
                .as_ref()
                .is_some_and(|judged| judged.set_aside.is_some())
        {
            return false;
        }
        // An interruption is the user's own act, not a new task: the turn is
        // settled and no request is spent on it. How the turn ended is the
        // session record's one answer, the one the turn reads (ADR 0064). A
        // turn the record reads unanswered is not settled here: Claude Code
        // writes its answer after the stop, and the read that finds it
        // judges the end.
        let stopped = record
            .turn_ended()
            .is_some_and(|(_, ended)| ended == hide_session::turns::TurnEnded::Interrupted);
        if !working && stopped {
            let turn = turn_key(events);
            if record.analysis_turn_start != turn || record.analysis_turn_end != turn {
                record.analysis_turn_start = turn;
                record.analysis_turn_end = turn;
                self.dirty = true;
            }
            return record.notice_owed.take().is_some();
        }
        let Some(turn) = turn_key(events) else {
            return record.notice_owed.take().is_some();
        };
        // A pane's agent that went on by itself has no new request to name,
        // and its end is judged once nothing is left to wake it again, as
        // soon as its last words can ask something, or once it stood a while
        // (`LEFT_END_STANDS`): work it left running brings another end soon,
        // and each reading is paid for.
        let own_turn = pane.agent.is_some() && in_own_turn(events);
        let goes_on = own_turn
            && !working
            && record
                .wake_read()
                .is_some_and(|(_, wake)| !wake.expiries.is_empty())
            && !super::analysis::may_ask(&super::analysis::turn_answer(events));
        let left_until = pane.left_end_due.filter(|due| goes_on && now < *due);
        // Whatever moved since it was laid, the wait is laid anew below or
        // over.
        if let Some(due) = pane.schedule.end_left.take()
            && pane.schedule.next_analysis_at == Some(due)
        {
            pane.schedule.next_analysis_at = None;
        }
        let initial_context = record.needs_initial_context();
        let Some(phase) = analysis_phase(
            newest_user_is_last(events),
            working,
            own_turn || record.analysis_turn_start == Some(turn),
            left_until.is_some() || record.analysis_turn_end == Some(turn),
        ) else {
            pane.schedule.next_analysis_at = left_until;
            pane.schedule.end_left = left_until;
            return record.notice_owed.take().is_some();
        };
        // A permission asked on the way ends no turn: the agent goes on with it
        // once it has its answer. The first of a turn is read so the row says
        // what it waits on, and no other, since a long turn asks many. A
        // question or a plan its records hold is judged as an end: a turn can
        // end on one (a plan of Codex), and its record keeps what was asked.
        let permission =
            phase == AnalysisPhase::TurnEnd && pane.asking && record.user_turn().is_none();
        if permission && record.permission_read == Some(turn) {
            return false;
        }
        // The turn ended while its start was held: the end is due now.
        if phase == AnalysisPhase::TurnEnd
            && let Some((_, due)) = pane.schedule.start_held.take()
            && pane.schedule.next_analysis_at == Some(due)
        {
            pane.schedule.next_analysis_at = None;
        }
        // A hook tells the end before the agent writes it (Claude Code, by a
        // few hundred ms), and a read between the two takes words from before
        // the last for the answer: while the screen does not show the rest
        // yet, the end is judged once its record is read, or a read again
        // later at most.
        let unrecorded = phase == AnalysisPhase::TurnEnd
            && pane.told_first
            && record
                .turns
                .as_ref()
                .is_some_and(hide_session::turns::TurnTracker::end_unrecorded);
        if unrecorded {
            let due = match pane.schedule.end_held {
                Some((held, due)) if held == turn => due,
                _ => {
                    let due = now + FOLLOW_UP_READ;
                    pane.schedule.end_held = Some((turn, due));
                    due
                }
            };
            if now < due {
                pane.schedule.next_analysis_at = Some(due);
                return false;
            }
        } else if let Some((_, due)) = pane.schedule.end_held.take()
            && pane.schedule.next_analysis_at == Some(due)
        {
            pane.schedule.next_analysis_at = None;
        }
        if pane.schedule.next_analysis_at.is_some_and(|at| now < at) {
            return false;
        }
        // A turn's start waits for the turn to have worked a while: most
        // short turns end first, and their end call names the goal. A pane
        // with no goal yet is named at once: nothing shows its work until
        // the first answer lands.
        if phase == AnalysisPhase::TurnStart
            && record.goal.is_some()
            && record.task_input_cursor.is_some()
            && !self.start_delay.is_zero()
        {
            let due = match pane.schedule.start_held {
                Some((held, due)) if held == turn => due,
                _ => {
                    let due = now + self.start_delay;
                    pane.schedule.start_held = Some((turn, due));
                    due
                }
            };
            if now < due {
                pane.schedule.next_analysis_at = Some(due);
                return false;
            }
        }
        if self.analysis_in_flight.is_some() {
            // A newer read can finish before this pane's older analysis.
            // Reconsider it when that analysis lands, just like another
            // pane; otherwise no further read may wake the owed turn.
            if !self.waiting.contains(unit) {
                self.waiting.push_back(unit.clone());
            }
            return false;
        }
        // The goal reads the operator's requests only (D-09).
        let facts = &record.facts;
        let operator =
            |event: &LabelEvent| event.sender.is_none() && facts.feeds_analysis(event.offset);
        // A letter that lands while the agent works does not take the turn
        // from the operator's request before it (B14, B15).
        let turn_events = super::analysis::this_turn(events, record.analysis_turn_end);
        let operator_turn = turn_events
            .iter()
            .any(|event| event.kind == LabelEventKind::Human && operator(event));
        let device = self.target.strip_prefix("device:").unwrap_or(&self.target);
        // A thread is one conversation of the record, named by its number
        // whichever session its bot ran it in (D-03, B19).
        let ledger_session = match (thread, pane.agent) {
            (Some(number), _) => Some(SessionIdentity::thread(device, number)),
            (None, Some(agent)) => record.native_session_id.as_ref().map(|id| SessionIdentity {
                device_id: device.to_owned(),
                agent: agent.as_str().to_owned(),
                session_id: id.clone(),
            }),
            (None, None) => None,
        };
        let ledger_client = client_in(&self.ledger);
        let ledger = ledger_session.as_ref().and_then(|session| {
            ledger_client
                .as_ref()
                .and_then(|client| client.context(session))
        });
        // Only the newly assigned request has a known origin. A first read
        // containing several historical requests cannot prove which one
        // established the current goal; never label the oldest as its origin.
        let delta = super::analysis::new_human_turns(events, record.task_input_cursor)
            .into_iter()
            .filter(operator)
            .collect::<Vec<_>>();
        let evidence_events: &[LabelEvent] = if delta.len() == 1
            && events
                .iter()
                .rfind(|event| event.is_message())
                .is_some_and(|event| event.offset == delta[0].offset)
        {
            let first = &delta[0];
            let start = events
                .iter()
                .position(|event| event.offset == first.offset)
                .expect("delta is from these events");
            &events[start..]
        } else {
            &[]
        };
        let evidence = goal_evidence(evidence_events, &operator);
        let evidence_start = evidence_events
            .iter()
            .find(|event| event.kind == LabelEventKind::Human && operator(event))
            .map(|event| event.offset);
        // A start can precede the agent's explanation of a path-only brief.
        // Refresh only from that same assignment's original request, never
        // from a later narrow follow-up. Once another turn begins, retention
        // may keep the original request but prune its replies: the saved
        // clarification remains authoritative then.
        let evidence_refresh = record
            .goal_evidence_start
            .and_then(|offset| events.iter().position(|event| event.offset == offset))
            .filter(|start| {
                !events[start + 1..]
                    .iter()
                    .any(|event| event.kind == LabelEventKind::Human)
            })
            .and_then(|start| goal_evidence(&events[start..], &operator));
        let parent_name = ledger
            .as_ref()
            .and_then(|ledger| ledger.parent_name.clone());
        // The turn's own request is summarized for the pane's header whoever
        // typed it, except a letter, which is never a request (B24).
        let turn_request = events
            .iter()
            .rfind(|event| event.kind == LabelEventKind::Human)
            .filter(|event| {
                event.sender.is_none()
                    && !matches!(facts.requester_at(event.offset), Some(Requester::Named(_)))
            });
        let (owed_offsets, owed): (Vec<u64>, Vec<OwedLine>) = owed_requests(
            events,
            ledger.as_ref(),
            &record.summarized,
            &|event| facts.feeds_work(event, parent_name.as_deref()),
            turn_request,
            self.summaries_on_since,
        )
        .into_iter()
        .unzip();
        // A turn's end reads a long turn at both ends (PRD
        // hide-ai-suggestions D-56); its start reads it as before.
        let turn_head = match phase {
            AnalysisPhase::TurnStart => 0,
            AnalysisPhase::TurnEnd => TURN_HEAD_CHARS,
        };
        let mut context = if initial_context && record.goal.is_none() {
            analysis_context(events, &operator, &owed, turn_head)
        } else {
            rolling_analysis_context(
                record.goal.as_deref().unwrap_or_default(),
                evidence_refresh
                    .as_deref()
                    .or(record.goal_evidence.as_deref())
                    .unwrap_or_default(),
                &owed,
                events,
                turn_head,
            )
        };
        if context.is_empty() {
            // Nothing the operator asked is in view: the turn is settled
            // unanalyzed and said once, never skipped in silence.
            crate::diagnostic!(json!({
                "component": "labels",
                "kind": "analysis.skipped_no_context",
                "target": self.target,
                "pane_id": pane_id,
                "generation": pane.generation,
                "phase": phase.label(),
                "initial_context": initial_context,
            }));
            record.analysis_turn_start = Some(turn);
            if phase == AnalysisPhase::TurnEnd {
                record.analysis_turn_end = Some(turn);
            }
            self.dirty = true;
            return record.notice_owed.take().is_some();
        }
        if phase == AnalysisPhase::TurnEnd
            && let Some(session) = ledger_session.as_ref()
            && let Some(client) = ledger_client.as_ref()
            && ledger.is_none()
        {
            // The link worker will fill a cold/evicted context. Never settle
            // the turn with a fabricated root author or empty open work.
            let since = match pane.schedule.context_wait {
                Some((waiting, since)) if waiting == turn => since,
                _ => {
                    pane.schedule.context_wait = Some((turn, now));
                    now
                }
            };
            let waited = now.saturating_duration_since(since);
            if waited < CONTEXT_WAIT_LIMIT {
                pane.schedule.next_analysis_at = Some(now + CONTEXT_READ_RETRY);
                return false;
            }
            // It never came: the turn is a failure like any other, its line
            // and end cleared rather than the last turn's left standing.
            pane.schedule.context_wait = None;
            pane.schedule.next_analysis_at = None;
            let cleared = record.end.is_some() || !record.line.is_empty();
            let released = record.finalize_notice().is_some();
            record.end = None;
            record.line.clear();
            record.analysis_turn_start = Some(turn);
            record.analysis_turn_end = Some(turn);
            self.dirty = true;
            if let Some(offset) = events
                .iter()
                .rfind(|event| event.kind == LabelEventKind::Human)
                .map(|event| event.offset)
                && let Err(code) = client.ledger(LedgerUpdate::Unjudged {
                    session: session.clone(),
                    offsets: vec![offset],
                })
            {
                crate::diagnostic!(
                    json!({"component":"labels","kind":"ledger.enqueue_failed","pane_id":pane_id,"code":code})
                );
            }
            crate::diagnostic!(json!({
                "component": "labels",
                "kind": "analysis.context_unavailable",
                "target": self.target,
                "pane_id": pane_id,
                "session_id": session.session_id,
                "generation": pane.generation,
                "turn": format!("{turn:016x}"),
                "waited_ms": waited.as_millis() as u64,
            }));
            return cleared || released;
        }
        pane.schedule.context_wait = None;
        let ledger = ledger.unwrap_or_default();
        let work_author = events
            .iter()
            .rfind(|event| event.kind == LabelEventKind::Human)
            .is_some_and(|event| facts.feeds_work(event, ledger.parent_name.as_deref()));
        // A delegated session asks its parent, whose reply or request
        // letter answers it, or the operator typing into its pane (B12). The
        // parent is matched by the name the lineage gives it, its wire name,
        // never by the name a bell line shows, which is its pane's title.
        // The operator's own answer, a person's turn they marked done
        // included, settles every question, or the ones it names
        // (`session_answer`); the parent's settles all but the operator's own
        // steps.
        let parent = ledger.parent_name.as_deref();
        let answered_by = |event: &LabelEvent| {
            use crate::links::ledger::AsksAnswered;
            if event.kind != LabelEventKind::Human {
                return None;
            }
            let letter = facts.letter_of(event);
            if matches!(
                facts.requester_at(event.offset),
                Some(super::facts::Requester::Operator)
            ) || letter.as_ref().is_some_and(|letter| letter.operator)
                || (parent.is_none() && facts.feeds_work(event, None))
            {
                return Some(AsksAnswered::Operator);
            }
            let parent = parent?;
            (facts.feeds_work(event, Some(parent))
                || letter.is_some_and(|letter| letter.from == parent && letter.answers()))
            .then_some(AsksAnswered::Parent)
        };
        // The record takes the ones since the turn it holds last.
        let answers: Vec<_> = events
            .iter()
            .filter_map(|event| {
                let by = answered_by(event)?;
                Some(crate::links::ledger::AsksAnswer {
                    offset: event.offset,
                    by,
                    named: match by {
                        crate::links::ledger::AsksAnswered::Operator => {
                            crate::session_answer::named_questions(&event.text)
                        }
                        crate::links::ledger::AsksAnswered::Parent => Vec::new(),
                    },
                })
            })
            .collect();
        let turn_witness = events
            .iter()
            .rfind(|event| event.kind == LabelEventKind::Human)
            .and_then(|event| hide_session::label_transcript::work_turn(events, event.offset))
            .map(|turn| turn.witness());
        // Only Claude Code and Codex have the command; the same words typed
        // to another agent are an ordinary request (B15).
        let flow_at_unix_ms = turn_events
            .iter()
            .find(|event| event.kind == LabelEventKind::Human && operator(event))
            .or_else(|| {
                events
                    .iter()
                    .rfind(|event| event.kind == LabelEventKind::Human)
            })
            .map_or(0, |event| event.at_unix_ms);
        let goal_command = pane.agent.is_some_and(|agent| {
            turn_events.iter().any(|event| {
                event.kind == LabelEventKind::Human
                    && operator(event)
                    && crate::links::store::goal_command(agent.as_str(), &event.text).is_some()
            })
        });
        // The questions of the sessions a thread started that its reply was
        // handed are judged in the same turn end (D-12, B8): whether the
        // reply put each to the operator.
        let relay: Vec<(String, (String, u64))> = match pane.relay {
            Some((reply, questions))
                if phase == AnalysisPhase::TurnEnd
                    && events
                        .iter()
                        .rfind(|event| event.kind == LabelEventKind::Assistant)
                        .is_some_and(|event| event.offset == *reply) =>
            {
                // Every question handed: one at most for each of the
                // thread's sessions that asks on its own screen, so the
                // thread's sessions bound them (D-12, B8).
                questions
                    .iter()
                    .enumerate()
                    .map(|(at, question)| (format!("child-{at}"), question.key.clone()))
                    .collect()
            }
            _ => Vec::new(),
        };
        if phase == AnalysisPhase::TurnEnd {
            context.insert_str(0, context_label::session_role(ledger.parent_name.is_some()));
            let relayed: Vec<(String, String)> = relay
                .iter()
                .zip(
                    pane.relay
                        .map(|(_, questions)| questions.as_slice())
                        .unwrap_or_default(),
                )
                .map(|((id, _), question)| {
                    (id.clone(), format!("{}: {}", question.name, question.text))
                })
                .collect();
            context.push_str(&super::analysis::work_context(&ledger, &relayed));
            if !relay.is_empty() {
                // A relayed question can be anywhere in the reply, which the
                // turn's context reads at both ends only.
                context.push_str("\n<complete-reply>");
                context.push_str(&super::analysis::turn_answer(events));
                context.push_str("</complete-reply>");
            }
            let summary = events
                .iter()
                .rfind(|event| event.kind == LabelEventKind::Human)
                .zip(pane.tools)
                .and_then(|(request, tools)| tools.summary(request.offset));
            context.push_str(&super::analysis::tool_use_context(summary.as_ref()));
        }
        let generation = pane.generation;
        let retry = if phase == AnalysisPhase::TurnEnd && pane.schedule.end_retried == Some(turn) {
            ":retry"
        } else {
            ""
        };
        let request_id = format!(
            "{}/{pane_id}:{owner}:{generation}:{turn:016x}:{}{retry}:{:016x}",
            self.target,
            phase.label(),
            context_fingerprint(&context)
        );
        let mut request = context_label::request(
            phase,
            self.language,
            &format!("{}/{pane_id}", self.target),
            request_id,
            &context,
        );
        if !relay.is_empty() {
            context_label::relay_children(&mut request, relay.len());
        }
        // The turn's own answers alone: the prompt speaks of this turn.
        let mut said = answers.iter().filter(|answer| {
            turn_events
                .first()
                .is_some_and(|first| first.offset <= answer.offset)
        });
        if phase == AnalysisPhase::TurnEnd
            && said.clone().next().is_some()
            && said.all(|answer| !answer.named.is_empty())
        {
            context_label::named_answers(&mut request);
        }
        let meta = AnalysisMeta {
            since: pane.since,
            ledger_session,
            work_author,
            answers,
            delegated: ledger.parent_name.is_some(),
            turn_witness,
            owed: owed
                .iter()
                .zip(&owed_offsets)
                .map(|(line, offset)| (line.id.clone(), *offset))
                .collect(),
            goal_command,
            relay,
            reply: events
                .iter()
                .rfind(|event| event.kind == LabelEventKind::Assistant)
                .map(|event| event.offset),
            offset: events
                .iter()
                .rfind(|event| event.kind == LabelEventKind::Human)
                .map(|event| event.offset),
            request_offset: events
                .iter()
                .rfind(|event| match thread {
                    Some(_) => event.kind == LabelEventKind::Human,
                    None => event.is_message(),
                })
                .map(|event| event.offset),
            at_unix_ms: events.last().map_or(0, |event| event.at_unix_ms),
            request_at_unix_ms: events
                .iter()
                .rfind(|event| event.kind == LabelEventKind::Human)
                .map_or(0, |event| event.at_unix_ms),
            flow_at_unix_ms,
            unit: unit.clone(),
            generation,
            owner,
            turn,
            phase,
            permission,
            task_input_cursor: task_input_cursor(events),
            goal_evidence: evidence,
            goal_evidence_start: evidence_start,
            goal_evidence_refresh: evidence_refresh,
            operator_turn,
            context_chars: context.chars().count(),
            answer: if phase == AnalysisPhase::TurnEnd {
                super::analysis::turn_answer(events)
            } else {
                String::new()
            },
        };
        self.analysis_in_flight = Some(unit.clone());
        let sender = self.sender.clone();
        let wake = Arc::clone(&self.wake);
        self.analyzer.submit(AnalysisJob {
            phase,
            request,
            done: Box::new(move |result| {
                let _ = sender.send(WorkerResult::Analysis(Box::new(AnalysisOutcome {
                    meta,
                    result,
                })));
                wake();
            }),
        });
        false
    }

    fn handle_analysis(&mut self, outcome: AnalysisOutcome, now: Instant) -> bool {
        let AnalysisOutcome {
            meta: outcome,
            result,
        } = outcome;
        if self.analysis_in_flight.as_ref() == Some(&outcome.unit) {
            self.analysis_in_flight = None;
        }
        let unit = outcome.unit.clone();
        let name = unit_name(&unit);
        let pane_id: &str = &name;
        let thread = unit.thread();
        let current = self
            .unit_turns(&unit)
            .is_some_and(|turns| turns.generation == outcome.generation)
            && self
                .record(&unit)
                .and_then(|record| record.owner.as_deref())
                == Some(outcome.owner.as_str());
        if !current {
            crate::diagnostic!(json!({
                "component": "labels",
                "kind": "analysis.discarded_session",
                "target": self.target,
                "pane_id": pane_id,
                "generation": outcome.generation,
            }));
            if self.unit_turns(&unit).is_some() && !self.waiting.contains(&unit) {
                self.waiting.push_back(unit.clone());
            }
            return false;
        }
        // Switched off or paused while it ran: nothing it said is kept, and
        // the turn is asked again when the asking comes back.
        if !self.asks() {
            return false;
        }
        // Reads and analyses can finish in either order. Keep an older
        // turn's judgment in the record, but never publish its sentence over
        // a newer Human turn that the reader has already proven.
        let stale_turn = self
            .unit_turns(&unit)
            .and_then(|unit| turn_key(unit.schedule.events.make_contiguous()))
            .is_some_and(|turn| turn != outcome.turn);
        // A TurnEnd request was made for a stopped agent. If it has since
        // resumed, its old sentence cannot describe the running turn, even
        // before the new transcript read has completed (or if that read fails).
        // The same when it rested again since: that rest is another end.
        let moved_on = outcome.phase == AnalysisPhase::TurnEnd
            && self
                .unit_turns(&unit)
                .is_some_and(|unit| unit.working || unit.since != outcome.since);
        let stale_display = stale_turn || moved_on;
        // Whether another message came is known only once the state the agent
        // stands in is read. Until then what was judged is the end it was asked
        // about: the session's record takes it, and the row waits
        // (`settle_end`). A thread's answer names the reply it judged.
        let set_aside = moved_on && !stale_turn && thread.is_none() && outcome.ends_turn();
        match result {
            Ok((provider, mut analysis)) => {
                let relayed = take_relayed(analysis.work.as_mut(), &outcome.relay, &outcome.answer);
                // How the stopped turn ends, settled once against the turn's
                // own answer (`stopped_end`): a question needs its action
                // stated or a new ask quoted from the answer, one only asked
                // again is no new demand, a block needs its cause. Only the
                // end changes here: the row counts a repeated question behind
                // Hide AI's line.
                if let Some(end) = analysis
                    .work
                    .as_ref()
                    .map(|work| work.stopped_end(analysis.end, &analysis.line, &outcome.answer))
                    .filter(|end| *end != analysis.end)
                {
                    crate::diagnostic!(json!({
                        "component": "labels",
                        "kind": "analysis.end_settled",
                        "target": self.target,
                        "pane_id": pane_id,
                        "turn": format!("{:016x}", outcome.turn),
                        "answered": analysis.end,
                        "end": end,
                    }));
                    analysis.end = end;
                }
                // A turn that ended on a new question is said in that
                // question's own sentence, the one its record keeps, so the
                // row and its notices word it as the question list does.
                if let Some(sentence) = analysis
                    .work
                    .as_ref()
                    .and_then(|work| work.question_line(analysis.end, &outcome.answer))
                {
                    analysis.line = sentence;
                }
                // Of a permission prompt the row takes its line alone: what the
                // turn asked and left is judged once, at its end.
                if outcome.permission {
                    analysis.work = None;
                }
                // The questions are checked against the turn's own answer
                // before anything keeps them; what the checks dropped or
                // folded is counted, never named.
                // Read before the checks take the judgment: a question the
                // turn only asked again is no news (`asked_only_again`).
                let asks_again = analysis
                    .work
                    .as_ref()
                    .map(|work| work.asked_only_again(analysis.end, &outcome.answer))
                    .unwrap_or_default();
                let judgment = analysis.work.clone().map(|work| {
                    let (judgment, checks) = work.checked(&outcome.answer);
                    if checks.listed > 0 {
                        crate::diagnostic!(json!({
                            "component": "labels",
                            "kind": "analysis.asks_checked",
                            "target": self.target,
                            "pane_id": pane_id,
                            "turn": format!("{:016x}", outcome.turn),
                            "listed": checks.listed,
                            "unquoted": checks.unquoted,
                            "to_parent": checks.to_parent,
                            "over_limit": checks.over_limit,
                        }));
                    }
                    judgment
                });
                // The ids the record keeps the turn's new questions under, so
                // the question the row rings for now and the one laid from the
                // record later are one (`SidebarAgentSnapshot::own_asks`).
                let asked: Vec<(String, String)> = judgment
                    .iter()
                    .zip(outcome.offset)
                    .flat_map(|(judgment, offset)| {
                        let missed = judgment.missed.iter().enumerate();
                        missed.filter(|(_, missed)| missed.asks_operator()).map(
                            move |(index, missed)| (missed_id(offset, index), missed.text.clone()),
                        )
                    })
                    .collect();
                let settled: Vec<String> = judgment
                    .iter()
                    .flat_map(|judgment| &judgment.resolved)
                    .map(|resolved| resolved.id.clone())
                    .collect();
                let record = record_of(&mut self.records, &mut self.thread_records, &unit)
                    .expect("checked above");
                record.provider_waiting = false;
                let previous_goal = record.goal.clone();
                // Only the operator's turn moves the goal; another agent's
                // letter cannot. Either boundary may open a flow, the turn's
                // end first of all, since it reads what the turn made (D-09,
                // B14); a start and an end that both open one at the same
                // request are one flow. The operator's `/goal` opens a flow
                // whatever the answer says (B15); a goal the parser refused
                // keeps the flow.
                let goal_update = if outcome.goal_command && analysis.goal.is_some() {
                    GoalUpdate::Replace
                } else {
                    analysis.goal_update
                };
                let may_update_goal = previous_goal.is_none()
                    || (outcome.operator_turn
                        && match goal_update {
                            GoalUpdate::Replace => true,
                            GoalUpdate::Refine => !stale_display,
                            GoalUpdate::Keep => false,
                        });
                let goal_changed =
                    may_update_goal && analysis.goal.is_some() && previous_goal != analysis.goal;
                if goal_changed {
                    record.goal = analysis.goal.clone();
                }
                // A new goal opens a flow; a clearer name for the same work
                // renames the one it is in (D-09).
                let change = if previous_goal.is_none() || goal_update == GoalUpdate::Replace {
                    FlowChange::New
                } else {
                    FlowChange::Rename
                };
                let summaries = analysis
                    .requests
                    .iter()
                    .filter_map(|line| {
                        let offset = outcome
                            .owed
                            .iter()
                            .find(|(id, _)| *id == line.id)
                            .map(|(_, offset)| *offset)?;
                        Some(RequestSummary {
                            offset,
                            summary: line.summary.clone(),
                            answers: line.answers.clone(),
                        })
                    })
                    .filter(|summary| !summary.summary.is_empty())
                    .collect::<Vec<_>>();
                let turn_summary = outcome.offset.and_then(|offset| {
                    summaries
                        .iter()
                        .find(|summary| summary.offset == offset)
                        .map(|summary| summary.summary.clone())
                });
                // A summary the ledger did not take is asked again; one with
                // no ledger to take it is not, since nothing would keep it.
                let offsets = summaries
                    .iter()
                    .map(|summary| summary.offset)
                    .collect::<Vec<_>>();
                let client = client_in(&self.ledger);
                let kept = match (outcome.ledger_session.clone(), client) {
                    _ if summaries.is_empty() => true,
                    (Some(session), Some(client)) => {
                        match client.ledger(LedgerUpdate::Summaries { session, summaries }) {
                            Ok(()) => true,
                            Err(code) => {
                                crate::diagnostic!(
                                    json!({"component":"labels","kind":"ledger.enqueue_failed","pane_id":pane_id,"code":code})
                                );
                                false
                            }
                        }
                    }
                    _ => true,
                };
                if kept {
                    record.note_summarized(offsets);
                }
                if record.goal.is_some()
                    && (previous_goal.is_none()
                        || (may_update_goal && goal_update == GoalUpdate::Replace))
                {
                    record.goal_evidence.clone_from(&outcome.goal_evidence);
                    record.goal_evidence_start = outcome.goal_evidence_start;
                } else if record.goal.is_some() && outcome.goal_evidence_refresh.is_some() {
                    record
                        .goal_evidence
                        .clone_from(&outcome.goal_evidence_refresh);
                }
                if let Some(session) = outcome.ledger_session.clone()
                    && let Some(client) = client_in(&self.ledger)
                    && client
                        .ledger_started_at()
                        .is_some_and(|since| outcome.request_at_unix_ms >= since)
                    && outcome.request_at_unix_ms >= self.summaries_on_since
                {
                    if let Some(goal) = record.goal.clone()
                        && let Err(code) = client.ledger(LedgerUpdate::Chapter {
                            session: session.clone(),
                            goal,
                            at_unix_ms: outcome.flow_at_unix_ms,
                            change: if goal_changed {
                                change
                            } else {
                                FlowChange::Rename
                            },
                            closed_result: analysis.closed_result.clone().filter(|_| {
                                goal_changed && change == FlowChange::New && previous_goal.is_some()
                            }),
                        })
                    {
                        crate::diagnostic!(
                            json!({"component":"labels","kind":"ledger.enqueue_failed","pane_id":pane_id,"code":code})
                        );
                    }
                    if outcome.phase == AnalysisPhase::TurnEnd
                        && let Some(offset) = outcome.offset
                        && let Some(judgment) = judgment.clone()
                        && let Err(code) = client.ledger(LedgerUpdate::TurnEnd {
                            session,
                            offset,
                            started_at_unix_ms: outcome.request_at_unix_ms,
                            at_unix_ms: outcome.at_unix_ms,
                            end: analysis.end,
                            line: analysis.line.clone(),
                            work_author: outcome.work_author,
                            answers: outcome.answers.clone(),
                            turn_witness: outcome.turn_witness.clone(),
                            judgment,
                        })
                    {
                        crate::diagnostic!(
                            json!({"component":"labels","kind":"ledger.enqueue_failed","pane_id":pane_id,"code":code})
                        );
                    }
                }
                if analysis.improvements_dropped > 0 {
                    crate::diagnostic!(json!({
                        "component": "labels",
                        "kind": "analysis.improvements_dropped",
                        "target": self.target,
                        "pane_id": pane_id,
                        "dropped": analysis.improvements_dropped,
                    }));
                }
                // A problem the turn's judgment says was left over is a
                // suggestion record of the session, weighed low (PRD
                // hide-ai-suggestions D-30), and so is each improvement.
                if outcome.phase == AnalysisPhase::TurnEnd
                    && let Some(judgment) = judgment.as_ref()
                {
                    // Each point where the turn lost time is a record of
                    // its own, with its kind (D-54, D-55).
                    let problems = judgment
                        .missed
                        .iter()
                        .filter(|missed| missed.kind == crate::links::ledger::MissedKind::Problem)
                        .map(|missed| {
                            (
                                Signal::LabelMissed,
                                missed.text.clone(),
                                outcome.at_unix_ms,
                                None,
                            )
                        })
                        .chain(analysis.improvements.iter().map(|point| {
                            (
                                Signal::Improvement,
                                point.text.clone(),
                                outcome.at_unix_ms,
                                Some(point.kind),
                            )
                        }))
                        .collect::<Vec<_>>();
                    if problems.is_empty() {
                        // Nothing to hand on.
                    } else if let Conversation::Session(id) = &unit
                        && let Some(pane) = self.panes.get(id)
                    {
                        send_suggestion_records(
                            &self.suggestions,
                            &self.target,
                            pane.agent.as_str(),
                            record.native_session_id.as_deref(),
                            pane.cwd.as_deref(),
                            None,
                            problems,
                        );
                    } else if let Some(number) = thread
                        && let Some(facts) = self
                            .threads
                            .get(&number)
                            .and_then(|state| state.facts.as_ref())
                    {
                        let session = number.to_string();
                        for (device, place) in &facts.places {
                            send_suggestion_records(
                                &self.suggestions,
                                device,
                                crate::links::ledger::THREAD_AGENT,
                                Some(&session),
                                Some(place),
                                outcome.offset,
                                problems.clone(),
                            );
                        }
                    }
                }
                // The summary belongs to the message at its own offset, so a
                // late answer about an older turn never covers a newer request
                // (PRD pane-last-request B12), and that older turn keeps how
                // it ended; a turn the agent resumed since keeps no stale end.
                // Another agent's letter is not kept beside an operator's
                // request: the header shows the operator's (D-10), and a lead
                // pane's letters would push its summary out of the ring. A
                // delegated child's header shows its newest request, so it
                // keeps them all.
                let mut turns_changed = false;
                // A turn the agent began by itself goes on with the request
                // the header shows, and says how that one stands now.
                if let Some(offset) = outcome.request_offset {
                    let shown = outcome.delegated
                        || record.facts.operator_request.is_none()
                        || record
                            .facts
                            .requester_at(offset)
                            .is_none_or(Requester::is_operator);
                    let outcome_kept =
                        !outcome.permission && (!stale_display || stale_turn || set_aside);
                    if shown {
                        turns_changed = record.record_turn(
                            offset,
                            turn_summary.as_deref().unwrap_or_default(),
                            outcome_kept.then_some((analysis.end, analysis.line.as_str())),
                            outcome.request_at_unix_ms,
                        );
                    }
                    // The witness lets the turn card read the whole answer of
                    // the request it shows.
                    if outcome.phase == AnalysisPhase::TurnEnd
                        && outcome_kept
                        && shown
                        && outcome.offset == Some(offset)
                    {
                        turns_changed |=
                            record.note_turn_witness(offset, outcome.turn_witness.as_deref());
                    }
                }
                if stale_display {
                    record.task_input_cursor =
                        outcome.task_input_cursor.or(record.task_input_cursor);
                    outcome.settle(record);
                    self.dirty = true;
                    let said = SaidEnd {
                        end: analysis.end,
                        line: analysis.line.clone(),
                        asks_again: asks_again.clone(),
                        asked: asked.iter().map(|(id, _)| id.clone()).collect(),
                    };
                    if set_aside {
                        record.judged = Some(judged_end(record, &outcome, Some(said)));
                    }
                    crate::diagnostic!(json!({
                        "component": "labels",
                        "kind": if set_aside {
                            "analysis.set_aside"
                        } else {
                            "analysis.discarded_old_turn_display"
                        },
                        "target": self.target, "pane_id": pane_id,
                        "turn": format!("{:016x}", outcome.turn),
                    }));
                    if set_aside {
                        return self.settle_end(pane_id, now) | goal_changed | turns_changed;
                    }
                    // A late summary still reaches the header it names, and
                    // a thread's title and relayed questions their desk.
                    if let Some(number) = thread {
                        self.note_thread_label(threads::thread_label(
                            number,
                            self.record(&unit).expect("checked above"),
                            outcome.phase,
                            (outcome.reply, analysis.end),
                            threads::ThreadAsks {
                                relayed,
                                asked,
                                settled,
                                again: !asks_again.is_empty(),
                            },
                            false,
                        ));
                    }
                    return goal_changed || turns_changed;
                }
                if outcome.phase == AnalysisPhase::TurnEnd
                    && record.notice_owed == Some(outcome.since)
                {
                    record.notice_owed = None;
                }
                // A reply that answers the question ending a turn this
                // label read as finished: a missed question, kept as a
                // signal for checking the verdict, with ids only
                // (needs-you-cleanup D-06, D-15). Only the turn's first
                // analysis reads the end of the turn before it.
                if record.end == Some(LabelEnd::Done)
                    && record.analysis_turn_start != Some(outcome.turn)
                {
                    for request in analysis
                        .requests
                        .iter()
                        .filter(|request| request.answers.is_some())
                    {
                        crate::diagnostic!(json!({
                            "component": "labels",
                            "kind": "verdict.answer_after_done",
                            "target": self.target,
                            "pane_id": pane_id,
                            "turn": format!("{:016x}", outcome.turn),
                            "request_id": request.id,
                        }));
                    }
                }
                record.lay_end(SaidEnd {
                    end: analysis.end,
                    line: analysis.line.clone(),
                    asks_again: asks_again.clone(),
                    asked: asked.iter().map(|(id, _)| id.clone()).collect(),
                });
                let judged_a_pane = outcome.ends_turn() && thread.is_none();
                if judged_a_pane {
                    record.judged = Some(judged_end(record, &outcome, None));
                }
                record.task_input_cursor = outcome.task_input_cursor.or(record.task_input_cursor);
                outcome.settle(record);
                self.dirty = true;
                // Enough to reconstruct a verdict later without any content.
                crate::diagnostic!(json!({
                    "component": "labels",
                    "kind": "analysis.recorded",
                    "target": self.target,
                    "pane_id": pane_id,
                    "generation": outcome.generation,
                    "phase": outcome.phase.label(),
                    "goal_changed": goal_changed,
                    "operator_turn": outcome.operator_turn,
                    "goal_chars": analysis.goal.as_ref().map_or(0, |goal| goal.chars().count()),
                    "line_chars": analysis.line.chars().count(),
                    "requests": analysis.requests.len(),
                    "end": analysis.end,
                    "context_chars": outcome.context_chars,
                    "turn": format!("{:016x}", outcome.turn),
                    "provider": provider.to_string(),
                }));
                if let Some(unit) = self.unit_turns(&unit) {
                    unit.schedule.next_analysis_at = None;
                }
                if let Some(number) = thread {
                    let record = self.record(&unit).expect("checked above");
                    self.note_thread_label(threads::thread_label(
                        number,
                        record,
                        outcome.phase,
                        (outcome.reply, analysis.end),
                        threads::ThreadAsks {
                            relayed,
                            asked,
                            settled,
                            again: !asks_again.is_empty(),
                        },
                        true,
                    ));
                }
                // Words read while this was asked are not of what it judged.
                if judged_a_pane {
                    self.settle_end(pane_id, now);
                }
                true
            }
            // A stopping daemon records nothing; the next one asks again.
            Err(AnalysisFailure::Stopped) => false,
            // A failure judged nothing, so the rest the agent stands in is
            // asked about as any failed end is.
            Err(failure) => {
                if stale_display && !set_aside {
                    let record = record_of(&mut self.records, &mut self.thread_records, &unit)
                        .expect("checked above");
                    record.task_input_cursor =
                        outcome.task_input_cursor.or(record.task_input_cursor);
                    outcome.settle(record);
                    self.dirty = true;
                    if outcome.ends_turn()
                        && outcome.work_author
                        && let Some(session) = outcome.ledger_session.clone()
                        && let Some(offset) = outcome.offset
                        && let Some(client) = client_in(&self.ledger)
                        && let Err(code) = client.ledger(LedgerUpdate::Unjudged {
                            session,
                            offsets: vec![offset],
                        })
                    {
                        crate::diagnostic!(
                            json!({"component":"labels","kind":"ledger.enqueue_failed","pane_id":pane_id,"code":code})
                        );
                    }
                    self.log_failure(
                        &unit,
                        "analysis.discarded_old_turn_failure",
                        &failure.detail(),
                    );
                    return false;
                }
                // The turn's own line and end are unknown now: the row shows
                // its facts and never stops on a guess; the goal stays
                // (D-33, B20).
                let record = record_of(&mut self.records, &mut self.thread_records, &unit)
                    .expect("checked above");
                // The row is of the state the agent stands in now, which this
                // was not asked about. The end alone is still owed: the agent
                // is past this turn's start.
                if set_aside {
                    record.analysis_turn_start = Some(outcome.turn);
                    self.dirty = true;
                }
                let mut cleared = !set_aside && (record.end.is_some() || !record.line.is_empty());
                if cleared {
                    record.end = None;
                    record.line.clear();
                    self.dirty = true;
                }
                if let Some(offset) = outcome
                    .request_offset
                    .filter(|_| !set_aside && !outcome.permission)
                    && record.forget_turn_outcome(offset)
                {
                    self.dirty = true;
                }
                let turns = self.unit_turns(&unit).expect("checked above");
                if outcome.ends_turn()
                    && failure.timed_out()
                    && turns.schedule.end_retried != Some(outcome.turn)
                {
                    turns.schedule.end_retried = Some(outcome.turn);
                    turns.schedule.next_analysis_at = Some(now);
                    self.log_failure(&unit, "analysis.retried", &failure.detail());
                    return cleared;
                }
                match failure.retry_after() {
                    Some(wait) => {
                        let record = record_of(&mut self.records, &mut self.thread_records, &unit)
                            .expect("checked above");
                        record.provider_waiting = true;
                        cleared |= settle_recovery_notice(record, &self.target, pane_id);
                        if let Some(unit) = self.unit_turns(&unit) {
                            unit.schedule.next_analysis_at = Some(now + wait);
                        }
                        self.log_failure(&unit, "analysis.provider_unavailable", &failure.detail());
                    }
                    None => {
                        // Park the turn so it is not asked again until the
                        // user takes the next one.
                        let record = record_of(&mut self.records, &mut self.thread_records, &unit)
                            .expect("checked above");
                        outcome.settle(record);
                        cleared |= record.finalize_notice().is_some();
                        self.dirty = true;
                        // Only a turn the session's own work began is recorded
                        // as unjudged when its judgment fails: a watch alert or
                        // a reply leaves no mark (B4, D-09). An end asked about
                        // again later is not unjudged yet: the record takes no
                        // judgment after that mark.
                        if outcome.ends_turn()
                            && outcome.work_author
                            && let Some(session) = outcome.ledger_session.clone()
                            && let Some(offset) = outcome.offset
                            && let Some(client) = client_in(&self.ledger)
                            && let Err(code) = client.ledger(LedgerUpdate::Unjudged {
                                session,
                                offsets: vec![offset],
                            })
                        {
                            crate::diagnostic!(
                                json!({"component":"labels","kind":"ledger.enqueue_failed","pane_id":pane_id,"code":code})
                            );
                        }
                        self.log_failure(&unit, "analysis.abandoned", &failure.detail());
                    }
                }
                cleared
            }
        }
    }
}

/// Recovery retries keep updating labels, but the turn's notification has
/// finished. This one bounded marker is cleared by the next lifecycle state.
fn settle_recovery_notice(record: &mut PaneRecord, target: &str, pane_id: &str) -> bool {
    let Some(seq) = record.finalize_notice() else {
        return false;
    };
    crate::diagnostic!(json!({
        "component": "labels", "kind": "notification.provider_recovery",
        "target": target, "pane_id": pane_id, "state_change_seq": seq,
    }));
    true
}

/// A thread's turn end judged the questions of its sessions as
/// `child-<n>` lines (`relay`): those its reply put to the operator are
/// relayed (PRD bot-thread-analysis D-12, B8), and none of them is a line of
/// the thread's own, so the judgment the record keeps and the turn's end are
/// read without them.
fn take_relayed(
    work: Option<&mut context_label::JudgedWork>,
    relay: &[(String, (String, u64))],
    answer: &str,
) -> Vec<(String, u64)> {
    let Some(work) = work.filter(|_| !relay.is_empty()) else {
        return Vec::new();
    };
    let mut relayed: Vec<(String, u64)> = work
        .relayed_questions(answer)
        .filter_map(|id| relay.iter().find(|(child, _)| child == id))
        .map(|(_, key)| key.clone())
        .collect();
    relayed.sort_unstable();
    relayed.dedup();
    let ids: Vec<&str> = relay.iter().map(|(id, _)| id.as_str()).collect();
    work.forget_same_as(&ids);
    relayed
}

/// The requests one analysis summarizes (PRD session-record-goal-flow D-06,
/// B6, B34): those the ledger says are owed, and those it has not recorded
/// yet, oldest first, at most [`SUMMARY_BATCH`]; the turn's own request is
/// always among them, so the pane's header has its summary. A request this
/// record already summarized is not asked again while the ledger catches up,
/// and none older than the moment summaries came on is asked at all.
fn owed_requests(
    events: &[LabelEvent],
    ledger: Option<&LedgerContext>,
    summarized: &[u64],
    feeds_work: &dyn Fn(&LabelEvent) -> bool,
    turn_request: Option<&LabelEvent>,
    since: u64,
) -> Vec<(u64, OwedLine)> {
    let mut owed = std::collections::BTreeMap::new();
    if let Some(ledger) = ledger {
        // A row the link reader stored before its sender was known (a bell
        // line) is no request once these events show whose it is.
        for request in ledger.owed.iter().filter(|request| {
            events
                .iter()
                .find(|event| event.offset == request.offset)
                .is_none_or(feeds_work)
        }) {
            owed.insert((request.at_unix_ms, request.offset), request.text.clone());
        }
    }
    let requests = events
        .iter()
        .filter(|event| {
            event.kind == LabelEventKind::Human
                && event.at_unix_ms >= since
                && (!event.text.trim().is_empty() || event.images > 0)
                && feeds_work(event)
        })
        .collect::<Vec<_>>();
    // With no ledger context yet, only the turn's own request is known to
    // be new.
    let newest = ledger.map(|ledger| ledger.newest_offset);
    for event in &requests {
        let unrecorded = match newest {
            Some(newest) => newest.is_none_or(|newest| event.offset > newest),
            None => requests
                .last()
                .is_some_and(|last| last.offset == event.offset),
        };
        let key = (event.at_unix_ms, event.offset);
        if unrecorded || owed.contains_key(&key) {
            owed.insert(key, event.text.clone());
        }
    }
    if let Some(event) = turn_request {
        owed.insert((event.at_unix_ms, event.offset), event.text.clone());
    }
    owed.retain(|(_, offset), _| !summarized.contains(offset));
    let current = turn_request
        .or(requests.last().copied())
        .map(|event| (event.at_unix_ms, event.offset))
        .filter(|key| owed.contains_key(key));
    let mut chosen = owed
        .keys()
        .copied()
        .filter(|key| Some(*key) != current)
        .take(SUMMARY_BATCH - usize::from(current.is_some()))
        .collect::<Vec<_>>();
    chosen.extend(current);
    chosen
        .into_iter()
        .enumerate()
        .map(|(index, key)| {
            // One attachment can be both a path in the words and an image
            // the reader counted: the larger count is the message's.
            let (text, images) = without_attachments(&owed[&key]);
            let images = images.max(
                events
                    .iter()
                    .find(|event| event.offset == key.1)
                    .map_or(0, |event| event.images),
            );
            let text = match images {
                0 => text,
                n => format!("[image ×{n}] {text}").trim().to_owned(),
            };
            (
                key.1,
                OwedLine {
                    id: format!("r{}", index + 1),
                    text,
                    before: message_before(events, key.1),
                },
            )
        })
        .collect()
}

/// The end `outcome` judged, as `record` keeps it: a turn that began where no
/// record says so (`JudgedEnd::began`) is named by its first words.
fn judged_end(
    record: &PaneRecord,
    outcome: &AnalysisMeta,
    set_aside: Option<SaidEnd>,
) -> JudgedEnd {
    let began = record.judged.as_ref().and_then(|judged| judged.began);
    JudgedEnd {
        turn: outcome.turn,
        reply: outcome.reply,
        since: outcome.since,
        began: began.filter(|began| outcome.offset == Some(*began)),
        set_aside,
    }
}

/// Puts the line of a turn the agent began by itself before its first words,
/// those at `began`, where the events hold them and no later turn.
fn begin_own_turn(events: &mut VecDeque<LabelEvent>, began: u64) {
    let later = events
        .iter()
        .any(|event| event.kind == LabelEventKind::Human && event.offset >= began);
    let first = events
        .iter()
        .position(|event| event.kind == LabelEventKind::Assistant && event.offset == began);
    if let Some(at) = first.filter(|_| !later) {
        let at_unix_ms = events[at].at_unix_ms;
        events.insert(at, LabelEvent::own_turn(began, at_unix_ms));
    }
}

/// Whether the turn the events end in is one the agent began by itself.
fn in_own_turn(events: &[LabelEvent]) -> bool {
    events
        .iter()
        .rfind(|event| event.kind == LabelEventKind::Human)
        .is_some_and(LabelEvent::begins_own_turn)
}

/// The stop the session's records are waited for: the turn's rest, when it
/// rests under a screen that reads otherwise (Claude Code's line of the
/// background agents it waits for), else what the screen shows, since an
/// interruption is told by its record alone and the turn works until then.
fn stop_shown(status: ScreenRead, turn: TurnStands) -> ScreenRead {
    if turn.rests() {
        ScreenRead::AtRest
    } else {
        status
    }
}

/// Whether the stop the engine reads from the agent's screen has records the
/// agent has not written yet ([`LabelWorker::await_answer`]). At rest, the
/// operator's message still being the newest event is a turn whose answer
/// is owed: only an answer or an interruption ends it. Under a dialog, a turn
/// whose every call the records mark, holding no question, plan or call
/// without a result, owes the call the dialog asks about, wherever it falls
/// in the turn ([`hide_session::turns::TurnTracker::holds_open_call`]).
fn stop_unwritten(
    status: ScreenRead,
    events: &[LabelEvent],
    turns: Option<&hide_session::turns::TurnTracker>,
) -> bool {
    match status {
        ScreenRead::AtRest => {
            newest_user_is_last(events)
                || turns.is_some_and(hide_session::turns::TurnTracker::end_unrecorded)
        }
        ScreenRead::Asking => turns.is_some_and(|turns| !turns.holds_open_call()),
        ScreenRead::Working | ScreenRead::Unknown => false,
    }
}

/// The record of the moment a session's read stopped proving background work
/// (status-model.md, A quiet row that waits). The two causes call for
/// different action, so each has a kind of its own: one is a limit to raise,
/// the other a record this reader could not follow.
fn wake_loss_diagnostic(pane_id: &str, cause: hide_session::turns::WakeLoss) -> serde_json::Value {
    use hide_session::turns::WakeLoss;
    match cause {
        WakeLoss::Capacity => json!({
            "component": "labels",
            "kind": "wake_devices.capacity",
            "pane_id": pane_id,
            "limit": hide_session::turns::WAKE_DEVICE_LIMIT,
            "message": "More background tasks, or calls waiting for their result, were open at once than are tracked; the row does not wait on them",
        }),
        WakeLoss::Lost => json!({
            "component": "labels",
            "kind": "wake_devices.lost",
            "pane_id": pane_id,
            "message": "A session record that may have started or ended a background task could not be followed (too large to keep, or in a form this reader does not know); the row does not wait on tasks until the agent's next start",
        }),
    }
}

fn provider(kind: Option<&str>) -> Option<Agent> {
    let agent = Agent::from_kind(kind?)?;
    // History readers survive retirement from active launch and hook support.
    let adapter = agent.adapter();
    adapter.titles.or(adapter.conversation)
}

/// The worker's one reader thread: reads run one at a time, in the order
/// the worker hands them in, and each answer wakes the coordinator.
enum ReaderJob {
    Read(Box<ReadJob>),
    Write(Box<MetadataWrite>),
    /// A Hide Bot thread's record after item `after`.
    Thread {
        number: u64,
        generation: u64,
        after: Option<u64>,
        from_start: bool,
    },
}

struct Reader {
    jobs: Option<Sender<ReaderJob>>,
    thread: Option<Resident>,
}

impl Reader {
    fn spawn(
        source: Arc<dyn TranscriptSource>,
        results: Sender<WorkerResult>,
        wake: Wake,
        ledger: Arc<std::sync::Mutex<Option<LinkClient>>>,
        target: String,
        records: &BTreeMap<String, PaneRecord>,
    ) -> Result<Self, String> {
        // Compatibility candidates keep only the existing short metadata,
        // never raw facts or a path. They need an explicit native id and a
        // matching provider digest at the eventual native-proven read.
        let mut legacy: Vec<_> = records
            .values()
            .filter_map(|record| {
                Some((
                    record.native_session_id.clone()?,
                    record.owner.clone()?,
                    SessionMetadata::of_label(record),
                    record.changed_unix_ms,
                ))
            })
            .collect();
        legacy.sort_by_key(|(_, _, _, at)| std::cmp::Reverse(*at));
        if legacy.len() > 512 {
            crate::diagnostic!(
                json!({"component":"labels","kind":"record.import_capacity","dropped":legacy.len()-512})
            );
            legacy.truncate(512);
        }
        let (jobs, receiver) = channel::<ReaderJob>();
        let thread = Resident::spawn("hide-core-labels-reader", move || {
            while let Ok(job) = receiver.recv() {
                let job = match job {
                    ReaderJob::Read(job) => *job,
                    ReaderJob::Thread {
                        number,
                        generation,
                        after,
                        from_start,
                    } => {
                        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                            source.read_thread(number, after)
                        }))
                        .unwrap_or_else(|_| {
                            Err(ReadFailure::Refused("reader_panicked".to_owned()))
                        });
                        if results
                            .send(WorkerResult::ThreadRead {
                                number,
                                generation,
                                from_start,
                                result: Box::new(result),
                            })
                            .is_err()
                        {
                            return;
                        }
                        wake();
                        continue;
                    }
                    ReaderJob::Write(write) => {
                        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                            let client = client_in(&ledger).ok_or("record_ledger_unavailable")?;
                            write.save(&client)
                        }))
                        .unwrap_or_else(|_| Err("reader_panicked".into()));
                        if results
                            .send(WorkerResult::Metadata { write, result })
                            .is_err()
                        {
                            return;
                        }
                        wake();
                        continue;
                    }
                };
                // The answer must arrive whatever happens here: a panic
                // that escaped would leave this server's reads in flight
                // forever.
                let answer = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    let mut request = job.request.clone();
                    let mut from_start = job.from_start;
                    let resolved = if job.discover {
                        match source.resolve(&job.pane, request.agent)? {
                            Some((kind, value)) => {
                                if kind != request.reference_kind
                                    || value != request.reference_value
                                {
                                    from_start = true;
                                    request.checkpoint = None;
                                    request.subagents = Default::default();
                                    request.turns = None;
                                }
                                request.reference_kind = kind.clone();
                                request.reference_value = value.clone();
                                Some((kind, value))
                            }
                            None => {
                                return Err(ReadFailure::Unavailable(
                                    "session_reference_unconfirmed".into(),
                                ));
                            }
                        }
                    } else {
                        None
                    };
                    let transcript = source.read(&request)?;
                    let old = legacy.iter().find(|(native, owner, _, _)| {
                        Some(native) == transcript.confirmed.native_session_id.as_ref()
                            && *owner == transcript.confirmed.owner
                    });
                    let mut written = None;
                    let metadata = (|| {
                        let id = transcript
                            .confirmed
                            .native_session_id
                            .as_ref()
                            .ok_or("record_identity_unavailable")?;
                        if label_reference_token(request.agent.as_str(), "id", id).as_deref()
                            != Some(transcript.confirmed.owner.as_str())
                        {
                            return Err("record_identity_mismatch".into());
                        }
                        let session = SessionIdentity {
                            device_id: target.strip_prefix("device:").unwrap_or(&target).into(),
                            agent: request.agent.as_str().into(),
                            session_id: id.clone(),
                        };
                        let Some(client) = client_in(&ledger) else {
                            return Err("record_ledger_unavailable".into());
                        };
                        if client.ledger_started_at().is_none() {
                            return Err("record_ledger_unavailable".into());
                        }
                        if let Some((owner, saved)) = &job.metadata
                            && *owner == transcript.confirmed.owner
                        {
                            return Ok(Some(saved.clone()));
                        }
                        let LedgerAnswer::Metadata(saved) =
                            client.call(LedgerCall::Metadata(session.clone()))?
                        else {
                            return Err("record_answer_mismatch".into());
                        };
                        if let Some((_, _, display, at)) = old.filter(|_| job.import_legacy) {
                            // A pre-migration title row is not proof that
                            // its legacy goal/summary was imported. Fill
                            // only missing history, under the legacy time
                            // so a newer committed record still wins.
                            let mut imported = saved.clone().unwrap_or_default();
                            imported.native_title = imported
                                .native_title
                                .or_else(|| display.native_title.clone());
                            imported.manual_title = imported
                                .manual_title
                                .or_else(|| display.manual_title.clone());
                            imported.goal = imported.goal.or_else(|| display.goal.clone());
                            if imported.summary.is_empty() {
                                imported.summary.clone_from(&display.summary);
                            }
                            imported.analysed_start =
                                imported.analysed_start.or(display.analysed_start);
                            imported.analysed_end = imported.analysed_end.or(display.analysed_end);
                            for pr in &display.created_prs {
                                if !imported
                                    .created_prs
                                    .iter()
                                    .any(|(repo, number, _)| repo == &pr.0 && *number == pr.1)
                                {
                                    imported.created_prs.push(pr.clone());
                                }
                            }
                            imported.created_prs.truncate(20);
                            if saved.as_ref() == Some(&imported) {
                                return Ok(saved);
                            }
                            let LedgerAnswer::Metadata(saved) =
                                client.call(LedgerCall::SaveMetadata {
                                    session,
                                    metadata: Box::new(imported),
                                    at_unix_ms: *at,
                                })?
                            else {
                                return Err("record_answer_mismatch".into());
                            };
                            written = saved.clone();
                            return Ok(saved);
                        }
                        Ok(saved)
                    })();
                    let metadata = match metadata {
                        Ok(value) => MetadataRead {
                            value,
                            persisted: written,
                            failure: None,
                        },
                        Err(code) => MetadataRead {
                            value: old.map(|(_, _, display, _)| display.clone()),
                            persisted: None,
                            failure: Some(code),
                        },
                    };
                    Ok((resolved, transcript, metadata, from_start))
                }))
                .unwrap_or_else(|_| Err(ReadFailure::Refused("reader_panicked".to_owned())));
                let (resolved_reference, result, metadata, from_start) = match answer {
                    Ok((resolved, transcript, metadata, from_start)) => {
                        (resolved, Ok(transcript), metadata, from_start)
                    }
                    Err(error) => (None, Err(error), MetadataRead::default(), job.from_start),
                };
                if results
                    .send(WorkerResult::Read {
                        pane: job.pane,
                        generation: job.generation,
                        reference: job.reference,
                        resolved_reference,
                        metadata: Box::new(metadata),
                        from_start,
                        asked_under: job.asked_under,
                        result: Box::new(result),
                    })
                    .is_err()
                {
                    return;
                }
                wake();
            }
        })
        .map_err(|error| format!("label reader could not be started: {error}"))?;
        Ok(Self {
            jobs: Some(jobs),
            thread: Some(thread),
        })
    }

    fn submit(&self, job: ReadJob) {
        if let Some(jobs) = self.jobs.as_ref() {
            let _ = jobs.send(ReaderJob::Read(Box::new(job)));
        }
    }
    fn submit_thread(&self, job: ReaderJob) {
        if let Some(jobs) = self.jobs.as_ref() {
            let _ = jobs.send(job);
        }
    }
    fn write(&self, write: MetadataWrite) {
        if let Some(jobs) = &self.jobs {
            let _ = jobs.send(ReaderJob::Write(Box::new(write)));
        }
    }
}

impl Drop for Reader {
    fn drop(&mut self) {
        self.jobs.take();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}
