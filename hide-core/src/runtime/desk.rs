//! The Hide Bot room in the runtime (PRD Desk 1차 B1-B13, PRD
//! hide-bot-threads, ADR 0066): each bot has a lasting conversation and
//! separate threads for work (`desk/threads.rs`). Each thread has its
//! own conversation, waiting messages, agent, model and
//! effort; a seat (`desk/seats.rs`) is the agent process a thread sits in,
//! with the turn it runs and the cards it waits on. The core decides each
//! state here; the worker (`desk/worker.rs`) owns the process and does
//! every call, and the shell only shows the `desk`, `desk_threads` and
//! `desk_live` sections, reads a thread by `desk_thread_call`, and
//! dispatches the `desk_*` events.
//!
//! Each request uses the agent permission for this machine, like a pane.
//! “Allow everything” selects allow-once. “Ask every time” and “Custom…”
//! show the agent's own options, except for a line made up of Hide
//! commands alone,
//! which Hide allows once itself. A request that offers no allow-once
//! option is a card under either. Hide picks no other option for the
//! operator and keeps no allowance of its own. A restart or the process's
//! end closes a waiting card as a refusal.

mod ask;
mod asked;
pub(super) mod automation_threads;
mod away;
mod bot_files;
pub(super) mod bots;
mod checks;
mod conducting;
mod connections;
mod conversation;
mod cut;
mod delegate;
mod deliver;
mod give_back;
mod glance;
mod in_room;
pub(super) mod jobs;
pub(crate) mod labels;
mod limit;
mod lists;
mod made;
mod models;
mod named;
mod opens;
mod overview;
mod own_end;
mod parent;
mod preload;
mod profiles;
mod record;
mod results;
mod round;
mod seat;
mod seats;
mod summary;
mod take_over;
mod talk;
#[cfg(test)]
mod test_room;
mod thread_call;
pub(crate) mod thread_end;
pub(in crate::runtime) use thread_call::{DeskFindRecord, RoomPost, desk_body_hits};
pub(super) mod thread_cards;
pub(super) mod thread_tab;
mod threads;
pub(super) mod views;
mod worker;

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::{Arc, Mutex, Weak};

use serde::Deserialize;
use serde_json::{Value, json};

use super::Runtime;
use super::agent_catalog::default_efforts;
use crate::desk::bots::DEFAULT_BOT;
use crate::desk::thread_store::turn::{ThreadTurn, TurnCard, TurnItem, TurnKept};
use crate::desk::thread_store::{ReadState, ThreadBody, ThreadHead, ThreadLine, ThreadStopped};
use crate::desk::{
    AdapterId, Conversation, DeskPlatform, DeskStore, KnownChoices, MAX_MENTIONS,
    MAX_MESSAGE_BYTES, MAX_REPLY_BYTES, Stored,
};
use crate::handle::ChangeNotifier;
use crate::model::{
    DESK_QUEUED_MAX, DESK_THREADS_CAP_MAX, DeskAgentSnapshot, DeskAgentState, DeskApprovalState,
    DeskAttachment, DeskCardKind, DeskChoiceSnapshot, DeskHostState, DeskItem, DeskLimit,
    DeskLiveSnapshot, DeskLiveTurn, DeskLocation, DeskMention, DeskNotice, DeskQueuedMessage,
    DeskReplyState, DeskSnapshot, DeskThreadCancelled, DeskThreadOpener, DeskThreadStopped,
    SessionEnd,
};
use hide_desk::permission;
use hide_desk::session::{Choice, Choices, OpenError};
#[cfg(test)]
use seat::EndCause;
use seat::{SeatOrder, SeatReport, TurnEnd, TurnOutcome};
use worker::{Order, Report};

/// A post's facts besides its words, as `desk_thread_from_post` makes its
/// thread from them.
struct Post<'a> {
    initial: Option<Box<crate::desk::Initial>>,
    bot: &'a str,
    /// The bot that leads the thread when it is not `bot`, its room's (PRD
    /// bot-to-bot-talk 3): its seat runs as that bot.
    lead: Option<&'a str>,
    /// The bots the operator named for its lead to hand the work to
    /// (mission-194, M2).
    named: Vec<String>,
    text: &'a str,
    mentions: Vec<DeskMention>,
    files: Vec<DeskAttachment>,
    intent: Option<String>,
    /// The agent, model and effort its thread runs to its end.
    selection: crate::model::DeskSelection,
    opener: crate::model::DeskThreadOpener,
    /// What reaches its agent in place of its words.
    to_agent: Option<String>,
    /// The place it is its bot's source conversation of (mission-156).
    source: Option<crate::model::DeskThreadSource>,
    /// Where the operator posted it from; none for an automation's.
    surface: Option<crate::product_analytics::ActiveSurface>,
    /// Spoken in talk mode (`DeskThreadSend::spoken`).
    spoken: bool,
}

/// Whether Hide Bot takes posts on this machine (`Runtime::desk_posts`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::runtime) enum DeskPosts {
    Off,
    Waking,
    On,
}

/// A bot automation's run in its bot's room (`Runtime::desk_automation_run`):
/// a message in the automation's thread, or the post that makes the thread
/// on its first run (round-3).
pub(in crate::runtime) struct AutomationPost {
    pub bot: String,
    /// The thread the run wakes; none makes the automation's thread.
    pub thread: Option<u64>,
    /// Where a thread it makes starts in the bot's conversation (decision
    /// 13); none starts it in no message.
    pub origin: Option<u64>,
    pub task: String,
    /// The intent that makes the same time's post one thread.
    pub intent: String,
    /// The automation's own agent, model and effort; none takes the bot's.
    pub selection: Option<crate::model::DeskSelection>,
    /// The project chip the post carries, as `@project` would.
    pub project: Option<DeskMention>,
    pub opener: crate::model::DeskThreadOpener,
    /// The task with Hide's lines for the bot (D-19).
    pub to_agent: String,
}

/// A mention's id or name; a longer one is refused with its message.
const MAX_MENTION_BYTES: usize = 1024;

/// The ended turns kept for their record's late lines: the turns a record's
/// mark may belong to (`record::TURNS`) in eight seats ending turns side by
/// side; past it the oldest goes, whose late lines are then not kept.
const ENDED_TURNS: usize = record::TURNS * 8;
/// The line `거절…` sends Desk; a longer one is refused with the answer.
const MAX_REFUSAL_BYTES: usize = 2048;

/// The hotkey conversations whose picked window is kept (`Desk::picked`).
const PICKED_KEPT: usize = 32;

/// Why a read of an agent's commands failed, as kept for the catalog
/// (`Desk::unread_detail`): a line or two of the process's own words.
const UNREAD_DETAIL_BYTES: usize = 512;

/// How an agent a definition file adds did in its test (`Runtime::acp_test`).
#[derive(Clone, Debug, Eq, PartialEq)]
pub(in crate::runtime) enum AcpTest {
    /// It opened a session over what its file's `[acp] run` starts.
    Passed,
    /// It did not, with why.
    Failed(String),
    /// Its read is under way or waits its turn.
    Pending,
    /// Hide does not start it now, with why.
    Untested(Untested),
}

/// Why Hide did not test an added agent, which Settings › Agents words in
/// the operator's language and `hide agent catalog` in one English line.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(in crate::runtime) enum Untested {
    /// Hide Bot is off, and Hide starts an agent only while it is on.
    BotOff,
    /// Its program, by this name, is not on this machine.
    Missing(String),
    /// The operator switched it off in Settings › Agents.
    SwitchedOff,
    /// Its definition file names no `[acp]` any more.
    NoAcp,
}

impl Untested {
    /// What a screen reads.
    pub(in crate::runtime) fn cause(&self) -> crate::model::UntestedCause {
        use crate::model::UntestedCause;
        match self {
            Self::BotOff => UntestedCause::BotOff,
            Self::Missing(_) => UntestedCause::ProgramMissing,
            Self::SwitchedOff => UntestedCause::SwitchedOff,
            Self::NoAcp => UntestedCause::NoAcp,
        }
    }

    /// The program a `program_missing` names.
    pub(in crate::runtime) fn program(&self) -> Option<&str> {
        match self {
            Self::Missing(program) => Some(program),
            _ => None,
        }
    }

    /// The line `hide agent catalog` says.
    pub(in crate::runtime) fn reason(&self) -> String {
        match self {
            Self::BotOff => {
                "Hide Bot is off, and Hide starts an agent only while it is on".to_owned()
            }
            Self::Missing(program) => format!("{program} is not on this machine"),
            Self::SwitchedOff => "it is switched off in Settings › Agents".to_owned(),
            Self::NoAcp => "its definition file names no [acp] any more".to_owned(),
        }
    }
}

#[derive(Default)]
pub(super) struct Desk {
    store: Option<DeskStore>,
    stored: Stored,
    worker: Option<worker::Handle>,
    /// How a thread of Desk's other than the worker answers.
    handle: Option<jobs::DeskHandle>,
    summarizing: std::collections::BTreeSet<u64>,
    agents: BTreeMap<AdapterId, (DeskAgentState, Option<String>)>,
    model_reads: models::Reads,
    /// This machine's bots (`desk/bots.rs`).
    bots: bots::Bots,
    /// What the devices that open this one were last told of its bots and
    /// of the hidden seats they work in (`desk/asked.rs`); never stored.
    asked: asked::Asked,
    /// The bots each device told last, by its connection, held whether or not
    /// this core knows the device yet (`away::desk_peer_bots_told`); never
    /// stored, since a device tells them on every connection.
    peer_told: BTreeMap<String, Vec<hide_peer_protocol::bots::Bot>>,
    /// What the catalog said of each agent when the bar was last composed.
    catalog: Vec<CatalogAgent>,
    threads: threads::Threads,
    /// What the catalog lists of projects, the one judge of a recorded
    /// project being gone (`threads::GoneProjects`), taken as the catalog
    /// moves; never stored.
    projects: threads::GoneProjects,
    /// Each shown thread's state as the last compose decided it, which a
    /// bot automation's run mark reads by its thread's number (PRD
    /// bot-automation B13), and its revision, moved when a state moved;
    /// never stored.
    thread_states: HashMap<u64, crate::model::DeskThreadState>,
    thread_states_rev: u64,
    /// What each thread owes the sessions it started (`parent.rs`); never
    /// stored.
    parent: parent::Parent,
    seats: seats::Seats,
    /// The boxes the operator writes in, whose seats open ahead of their
    /// post (`preload.rs`, mission-132); never stored.
    writing: preload::Writing,
    /// The last turns that ended, as many as a mark of an agent's record
    /// may belong to in every seat ([`ENDED_TURNS`]), each by its tag, its
    /// thread, the reply it left, if any, and when each piece of its words
    /// began: a read taken as one closed, or the next turn's read after the
    /// agent rested, may still bring where its background work ended
    /// (`record.rs`); never stored.
    ended: std::collections::VecDeque<Ended>,
    /// The rooms this Hide took over at its start, until Desk's worker runs,
    /// and the highest grant an agent an earlier Hide left acts under.
    taken: (Vec<crate::desk::left_rooms::TakenRoom>, u64),
    /// The last turn tag taken, by the runtime for a message's turn and by
    /// a seat's runner for a turn its agent starts on its own (`seat.rs`),
    /// so no two turns share one; never stored.
    tags: Arc<std::sync::atomic::AtomicU64>,
    /// Whether a bot is at work ([`Runtime::desk_at_work`]), as the threads
    /// were last composed: hided reads it for its idle exit.
    at_work: Arc<std::sync::atomic::AtomicBool>,
    /// Watch asks for Desk's sessions that have no watch yet, by intent;
    /// only sessions the ledger still holds are kept.
    watch_asks: HashMap<String, jobs::WatchAsk>,
    /// Raised on every change of Desk's desk (`views.rs`); never stored.
    views_generation: u64,
    /// The files of Desk's desk read back since Desk was last switched on,
    /// so each is read once (`views.rs`); never stored.
    views_read: std::collections::HashSet<(super::workspace_view::WorkspaceKey, String)>,
    /// How many files Desk's agent placed on Desk's desks (`opens.rs`), the
    /// number each open answers by; never stored.
    views_opened: u64,
    /// The number of the last open Desk's agent placed on each desk, which
    /// the window showing that desk follows; never stored.
    opened_on: BTreeMap<crate::desk::DeskSlot, u64>,
    /// The desk in front: the one the window shows (`desk_front`) or the
    /// operator last opened on, as the front Workspace is the core's
    /// (`views.rs`); the room's at launch, never stored.
    front: crate::desk::DeskSlot,
    /// Only older windows address a room by the unnumbered wire path.
    legacy_room: Option<u64>,
    /// The open number (`views_opened`) when a window last named the desk
    /// in front: an open numbered above it was made while that desk was in
    /// front, so the window that just came to it shows it; never stored.
    front_since: u64,
    /// The answers to Desk's agent's recent `hide file open` requests, so
    /// the same request asked again answers the same open (`opens.rs`).
    opens: opens::DeskOpens,
    /// The records of the sessions the conversation names whose pane is
    /// gone, as the link record answered (`named.rs`); never stored.
    records: named::Records,
    /// What `모두 지우기` took from each thread's waiting line, while
    /// `되돌리기` can bring it back (PRD desk-queue D-17); beside the threads
    /// rather than in a body, so letting a body go keeps it; never stored.
    cleared: BTreeMap<u64, DeskCleared>,
    /// What ■ handed a box and the conversation still holds, by thread
    /// (`desk/give_back.rs`).
    given_back: BTreeMap<u64, give_back::GivenBack>,
    /// The files of posts cancelled while they waited, held for the box
    /// that took them back (B24); never stored.
    kept: std::collections::VecDeque<thread_call::Kept>,
    /// Each hotkey conversation's latest picked window, by thread, the
    /// oldest let go past [`PICKED_KEPT`] (mission-156 round 2: `hide app`
    /// acts on it by default); never stored, since a window's id does not
    /// outlive its app.
    picked: std::collections::VecDeque<(u64, crate::model::DeskPicked)>,
    /// What the label pipeline reads of the threads and says back
    /// (`labels.rs`, PRD bot-thread-analysis).
    labels: labels::DeskLabels,
    /// What the agent itself last said of an account's sign-in, by agent and
    /// profile (none for its built-in one, since each profile is its own
    /// account, mission-132): false once it refused Desk for its sign-in,
    /// true once a message turn in it was answered or the operator restarted
    /// a thread in it (`desk_signed_in`). Only a refusal holds messages
    /// (`desk_login_blocked`). The bar's word for the built-in account is
    /// this alone: a sign-in Hide AI checked sets it true
    /// (`desk_resume_accounts`), and its signed-out read never sets it false,
    /// since it asks in hided's own environment, not the account's one the
    /// agent runs in. Kept for the run only.
    sign_in: BTreeMap<(AdapterId, Option<String>), bool>,
    /// Why a read ahead of the operator brought no list, by agent, until a
    /// list comes; never stored, since the next start reads it again.
    unread: BTreeMap<AdapterId, crate::model::DeskCommandsUnread>,
    /// Why each read in `unread` that failed did, as the read said it, cut
    /// at [`UNREAD_DETAIL_BYTES`]: what `hide agent catalog` answers as the
    /// reason an agent a definition file adds did not pass its test
    /// (`acp_test`). One per agent Desk speaks with, gone with its `unread`.
    unread_detail: BTreeMap<AdapterId, String>,
    /// A test's `[desk] restart` for every agent in place of their
    /// definitions', none of which names one (mission-163).
    #[cfg(test)]
    restarts: Option<Vec<String>>,
    /// The agents whose `/` menu the operator opened since launch: with the
    /// agents a thread runs, the ones whose commands are read ahead
    /// (`desk_reading`); never stored, since a thread outlives a restart.
    lists_asked: BTreeSet<AdapterId>,
    /// The registrations a deleted thread's `세션도 끝내기` is ending, by the
    /// thread, which that thread's identity may still end once it left
    /// (`thread_end.rs`); each is let go when its end answered, and one that
    /// failed stays for the same press to end again.
    sessions_ending: std::sync::Arc<std::sync::Mutex<HashMap<String, u64>>>,
    /// The end the last `세션도 끝내기` prepared, which the call's answer runs
    /// off the lock (`DeskThreadAnswer`); taken with
    /// `Runtime::desk_take_sessions_end`.
    sessions_end: Option<thread_end::SessionsEnd>,
    /// The queued starts the queue handed to be run, in order; tests answer
    /// them themselves.
    #[cfg(test)]
    launched: Vec<String>,
}

/// What `모두 지우기` took from Desk's waiting line.
struct DeskCleared {
    messages: Vec<DeskQueuedMessage>,
    /// Until when `되돌리기` brings them back.
    until: u64,
    /// Why the last `되돌리기` could not.
    refused: Option<crate::input_queue::QueueRefusal>,
}

/// One of Desk's agents as Hide's catalog says it on the core's own
/// machine: switched on in its kit (D-79) and whether the operator is signed
/// in to it (D-81).
#[derive(Clone, Debug, PartialEq)]
struct CatalogAgent {
    id: AdapterId,
    enabled: bool,
    signed_in: Option<bool>,
    /// Its profiles on this machine as a bot's box lists them
    /// (mission-132), so a change of the machine's list composes the bar
    /// again.
    profiles: Option<Vec<crate::model::DeskAgentProfileSnapshot>>,
    /// The model each entry of its model list runs as where that differs,
    /// as Hide AI's read of its list says (`model_runs`), so a new read
    /// composes the bar again.
    runs: BTreeMap<String, String>,
    /// The listed model it runs with when nothing names one, and the effort
    /// each model then runs at, from the same read.
    cli_default_model: Option<String>,
    default_efforts: BTreeMap<String, String>,
}

impl CatalogAgent {
    /// Accounts this read explicitly confirmed. An unknown state proves no sign-in.
    fn signed_in_accounts(&self) -> impl Iterator<Item = (AdapterId, Option<&str>)> {
        self.signed_in
            .filter(|yes| *yes)
            .map(|_| (self.id, None))
            .into_iter()
            .chain(
                self.profiles
                    .iter()
                    .flatten()
                    .filter(|p| p.signed_in && p.refused.is_none())
                    .map(|p| (self.id, Some(p.id.as_str()))),
            )
    }
}

/// What of the catalog decides which agents' commands are read and when:
/// the agents switched on, and those the operator is signed out of.
fn reading(catalog: &[CatalogAgent]) -> (BTreeSet<AdapterId>, BTreeSet<AdapterId>) {
    let pick = |keep: fn(&CatalogAgent) -> bool| {
        catalog
            .iter()
            .filter(|agent| keep(agent))
            .map(|agent| agent.id)
            .collect()
    };
    (
        pick(|agent| agent.enabled),
        pick(|agent| agent.signed_in == Some(false)),
    )
}

/// Whether Hide AI's read of an agent says the operator is signed in, as
/// Settings words it: only a read that checked the sign-in says yes, and an
/// unread or failed read says nothing.
fn signed_in(provider: &crate::model::BackgroundAiProviderSnapshot) -> Option<bool> {
    match provider.state.as_str() {
        "needs_login" => Some(false),
        "ready" | "usage_limited" if provider.login_checked => Some(true),
        _ => None,
    }
}

pub use asked::AskedCall;
pub(crate) use asked::passes as bot_message_passes;
pub(crate) use away::{PeerBots, SeatGone};
pub(crate) use conducting::MissionInput;
use seats::Host;

/// The last turn that ended, for a read of the agent's record that lands
/// after it (`Desk::ended`).
struct Ended {
    tag: u64,
    thread: u64,
    reply: Option<u64>,
    words: std::collections::VecDeque<(u64, usize)>,
}

struct Turn {
    /// An open command may need the reply's permanent address before its words.
    anchor: Option<u64>,
    tag: u64,
    /// What only Hide knows of it, kept with its thread's words for the Hide
    /// that takes its room over ([`Runtime::desk_turn_keep`]).
    kept: TurnKept,
    /// The thread it answers in.
    thread: u64,
    agent: AdapterId,
    /// The operator's message the turn answers, absent when Desk started it
    /// on a session notice or to tell the agent of a plain refusal.
    message: Option<u64>,
    /// The words so far, with the sessions and missions they name read as
    /// each token closes.
    answer: hide_desk::Answer,
    cut: bool,
    started_at_ms: u64,
    /// When the operator sent its message, which its working line counts
    /// from (mission-132); its start when no message began it.
    sent_at_ms: u64,
    /// When its first word came; `Some(None)` when that was before this Hide.
    first_text_at_ms: Option<Option<u64>>,
    /// What it did so far besides its words, in order, within its caps.
    lines: crate::desk::TurnLines,
    /// What its newest tool call does, until the agent writes again.
    now: Option<crate::model::DeskStepKind>,
    /// The subagents its calls run, which it waits on.
    waited: Vec<crate::model::SubagentRowSnapshot>,
    /// How its message goes: a command opens no session to load again.
    kind: hide_desk::commands::Kind,
    /// ■ came before the agent did anything (`desk_stop`): a turn that
    /// leaves nothing else says so on a reply of its own.
    stopped_first: bool,
    /// Its prompt went into the agent's session (`SeatReport::Prompted`).
    prompted: bool,
    /// ■ was pressed on it: nothing more is given to it, and another ■ gives
    /// nothing back.
    stopping: bool,
    /// The waiting messages it took while it ran (`desk/deliver.rs`).
    delivered: Vec<Delivered>,
    /// The agent started it on its own, with no prompt of Desk's: it woke
    /// itself, as when background work it did not wait on ended
    /// (`SeatReport::OwnTurn`). It tells the agent nothing, so it tells no
    /// guide and proves no sign-in.
    own: bool,
    /// What lets it call a bot (PRD bot-to-bot-talk 4): the person's
    /// message, the automation run or the bot's call it answers; none for a
    /// turn no message began.
    talking: Option<talk::Talking>,
}

/// A message the running turn took.
struct Delivered {
    message: u64,
    /// What reached the agent in place of its words.
    to_agent: Option<String>,
    /// What the turn had done when it took it.
    after: Done,
}

/// How much a turn did besides thinking: it only grows, so a message after
/// which it is the same is one the agent did nothing with yet.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
struct Done {
    acts: usize,
    written: usize,
}

impl Turn {
    /// What the agent did besides thinking and writing: a call, a card, a
    /// file it opened, an automation it drafted or changed, a bot it called.
    /// Lines past their cap were not thoughts alone, and a message given to
    /// it is the operator's doing.
    fn acts(&self) -> usize {
        let lines = self.lines.lines.iter().filter(|line| match line {
            crate::model::DeskTurnLine::Thought { .. } => false,
            crate::model::DeskTurnLine::Item { id, .. } => {
                !self.delivered.iter().any(|one| one.message == *id)
            }
            _ => true,
        });
        usize::from(self.anchor.is_some())
            + self.lines.cut as usize
            + lines.count()
            + self.kept.files.len()
            + self.kept.drafts.len()
            + self.kept.changed.len()
            + self.kept.called.len()
    }

    fn acted(&self) -> bool {
        self.acts() > 0
    }

    /// It answers no message of the operator's (`DeskItem::Reply::wake`):
    /// none it began on or took while it ran is theirs, and with no message
    /// the agent woke itself or began on what Hide handed it (`read`). A turn
    /// told only of a refusal goes on with what the turn before did, which
    /// the operator refused, so it answers them.
    fn woken(&self, read: &parent::Read, body: &ThreadBody) -> bool {
        let mut said = self
            .message
            .into_iter()
            .chain(self.delivered.iter().map(|one| one.message))
            .peekable();
        if said.peek().is_none() {
            return self.own || !read.is_empty();
        }
        !said.any(|message| body.operator_said(message))
    }

    fn done(&self) -> Done {
        Done {
            acts: self.acts(),
            written: self.answer.written(),
        }
    }

    /// The messages the agent did nothing with yet, in the order it got
    /// them: the one that began the turn while it only thought, and those
    /// given to it since it last did something.
    fn untouched(&self) -> Vec<u64> {
        let done = self.done();
        let began = self.message.filter(|_| done == Done::default());
        let delivered = self.delivered.iter().filter(|one| one.after == done);
        began
            .into_iter()
            .chain(delivered.map(|one| one.message))
            .collect()
    }
}

/// A card waiting for the operator, and how to answer the agent.
struct Approval {
    item: u64,
    /// When it came, which orders the Needs You rows (D-29).
    since_ms: u64,
    card: DeskCardKind,
    rpc_id: Value,
    /// The agent's options, one of which goes back to it.
    options: Vec<permission::Choice>,
    /// What the agent asked to run and what kind of call it is, which a
    /// refusal names.
    command: String,
    kind: permission::CardKind,
}

/// A press on a card, read against the options it offers: the agent's own
/// option, none for a refusal on a card that offers no refusing one, and
/// `거절…`'s line.
struct Press {
    option: Option<permission::Choice>,
    text: Option<String>,
}

impl Press {
    fn read(
        options: &[permission::Choice],
        payload: &ApprovalPayload,
    ) -> Result<Self, &'static str> {
        let option = match payload.option.as_deref() {
            Some(id) => match options.iter().find(|option| option.id == id) {
                Some(option) => Some(option.clone()),
                None => return Err("approval_option"),
            },
            None if options.iter().any(|option| option.kind.rejects()) => {
                return Err("approval_option");
            }
            None => None,
        };
        // One line: the box takes no newline, and a pasted one is a space.
        let text = payload
            .text
            .as_ref()
            .map(|text| text.split_whitespace().collect::<Vec<_>>().join(" "))
            .filter(|text| !text.is_empty());
        let press = Self { option, text };
        if press
            .text
            .as_ref()
            .is_some_and(|text| text.len() > MAX_REFUSAL_BYTES || !press.rejects())
        {
            return Err("approval_text");
        }
        Ok(press)
    }

    fn rejects(&self) -> bool {
        self.option
            .as_ref()
            .is_none_or(|option| option.kind.rejects())
    }

    fn state(&self) -> DeskApprovalState {
        if self.rejects() {
            DeskApprovalState::Rejected
        } else {
            DeskApprovalState::Allowed
        }
    }
}

/// A refusal to send once the turn it ended ends: what was refused and
/// `거절…`'s line, none for a plain refusal.
struct Refusal {
    command: String,
    kind: permission::CardKind,
    text: Option<String>,
    /// How much of the turn's reply had been written when the operator
    /// refused: a plain refusal is sent only if nothing was written after.
    said: usize,
    /// Its turn ended and it is to be told: `desk_dispatch` starts it next
    /// in its seat, before any waiting message.
    due: bool,
}

/// A thread's body read off the lock (`Core::desk_thread_read`), handed to
/// the runtime in the hold that uses it: none when its file is gone.
pub(crate) struct DeskBodyRead {
    pub(crate) thread: u64,
    pub(crate) body: Result<Option<ThreadBody>, String>,
}

/// `sent` with the paths of its files, each in double quotes, before the
/// words; a command is the prompt's first words, so its files follow it.
fn sent_with_files(kind: hide_desk::commands::Kind, sent: String, files: &[String]) -> String {
    match (kind, files.is_empty()) {
        (_, true) => sent,
        (hide_desk::commands::Kind::Command, false) => {
            let quoted: Vec<String> = files.iter().map(|path| format!("\"{path}\"")).collect();
            format!("{sent} {}", quoted.join(" "))
        }
        (_, false) => {
            let quoted: String = files.iter().map(|path| format!("\"{path}\" ")).collect();
            format!("{quoted}{sent}")
        }
    }
}

/// What the shell asked (`desk_*`).
#[derive(Debug)]
pub(super) enum DeskEvent {
    Approval(ApprovalPayload),
    /// `다시 시작` on a thread, which also frees the threads held by the
    /// same agent's sign-in (B35).
    Restart(ThreadPayload),
    Select(SelectPayload),
    Install(InstallPayload),
    Models(models::Request),
    SettingsSet(SettingsPayload),
    /// `취소` on a waiting card.
    JobCancel(JobPayload),
    /// `다시 맡기기` on a cancelled card, `다시 시도` on a failed one.
    JobRequeue(JobPayload),
    /// The operator saw an ended job's card.
    JobRead(JobPayload),
    /// The operator looked at a job's output in the lane's 보기 column (B31).
    OutputSeen(OutputPayload),
    /// A panel width the operator dragged and let go (PRD desk-2-ui B22):
    /// one event per drag.
    Lane(LanePayload),
    /// A press in Desk's room opens something on the desk of the thread it
    /// was pressed in (PRD desk-own-desk B10, B11, B37-B39).
    ViewOpen(views::ViewOpen),
    /// The window's room shows another thread's desk, or the room's own
    /// (operator decision 2026-12-04).
    Front(views::FrontPayload),
    /// ✕ on a message waiting for the turn before it: it never goes.
    QueuedRemove(QueuedPayload),
    /// `보내기` on a message of a stopped line, while no reply is being
    /// written: it goes alone (PRD desk-queue B16).
    QueuedSend(QueuedPayload),
    /// `▶ 이어 보내기`: the stopped line waits again (B15).
    QueuedResume(ThreadPayload),
    /// `모두 지우기` (B17).
    QueuedClear(ThreadPayload),
    /// `되돌리기` after `모두 지우기` (B17).
    QueuedRestore(ThreadPayload),
    /// The `/` menu opened on an agent.
    CommandsCheck(CommandsCheckPayload),
    /// The operator read a thread's replies through an item (D-16).
    ThreadSeen(SeenPayload),
    /// `×` on a thread's question in its `확인할 것`, or `되돌리기` after it.
    AskFold(AskFoldPayload),
    /// The operator started writing in a box, or cleared or left it
    /// (mission-132): its seat opens ahead of its post.
    Typing(preload::TypingPayload),
}

/// The thread an event acts on; absent only from the old box, which acts on
/// the newest thread (`desk/transition.rs`).
#[derive(Debug, Default, Deserialize)]
pub(super) struct ThreadPayload {
    #[serde(default)]
    thread: Option<u64>,
}

/// A thread read, or made unread, or every thread of a bot read (PRD
/// Hide Bot 2 B12, M1). `{thread, through}` is what every window sends.
#[derive(Debug, Deserialize)]
pub(super) struct SeenPayload {
    #[serde(default)]
    thread: Option<u64>,
    /// The newest item of the replies the window showed; none with
    /// `thread` alone reads it through its last reply or its agent's
    /// question card, whichever is newer (a 내 차례 line's `읽음으로 표시`).
    #[serde(default)]
    through: Option<u64>,
    /// `thread`'s last reply unread again (`안 읽음으로 표시`).
    #[serde(default)]
    unread: bool,
    /// Every thread of this bot read through its last reply (a tile's
    /// `모두 읽음으로 표시`).
    #[serde(default)]
    bot: Option<String>,
}

/// Questions of threads folded with `×` (무시하기) or `모두 치우기`, or opened
/// again with `되돌리기`, by their names (`DeskThreadAsk::id`), as a session's
/// question is (`session_missed_status`), in its words: one press, one event,
/// however many it folds. Not `MissedStatus` itself: a
/// session's missed item is a ledger record with seven statuses written
/// through the links client, while a thread's question is a fact of the
/// thread index that is only open or folded.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct AskFoldPayload {
    ids: Vec<String>,
    status: AskFoldStatus,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub(super) enum AskFoldStatus {
    Open,
    Dismissed,
}

#[derive(Debug, Deserialize)]
pub(super) struct QueuedPayload {
    #[serde(default)]
    thread: Option<u64>,
    id: u64,
}

/// The width a drag set; the one it did not move is absent.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct LanePayload {
    #[serde(default)]
    view_width: Option<u32>,
    #[serde(default)]
    session_width: Option<u32>,
    /// The thread's list column's width.
    #[serde(default)]
    list_width: Option<u32>,
    /// The thread's list column folded to its rail or unfolded.
    #[serde(default)]
    list_folded: Option<bool>,
    /// One bot room's 개요 folded (`▯|`) or unfolded.
    #[serde(default)]
    glance_fold: Option<GlanceFoldPayload>,
    /// One bot room's `확인할 것` folded to its head line or unfolded.
    #[serde(default)]
    checks_fold: Option<GlanceFoldPayload>,
    /// The tab 한눈에 shows.
    #[serde(default)]
    glance_tab: Option<crate::model::GlanceTab>,
    /// One of 한눈에's session groups folded or unfolded from its head.
    #[serde(default)]
    glance_group: Option<GlanceGroupPayload>,
    /// A bot room's project filter picked, or cleared with `null` (B11).
    #[serde(default)]
    bot_filter: Option<BotFilterPayload>,
    /// Where a bot room's 스레드 tab takes its threads from, or every
    /// place with `null` (mission-168 T1).
    #[serde(default)]
    bot_opened: Option<BotOpenedPayload>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct BotOpenedPayload {
    bot: String,
    opened: Option<crate::model::DeskThreadsOpened>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct BotFilterPayload {
    bot: String,
    filter: Option<crate::model::DeskBotFilter>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct GlanceFoldPayload {
    bot: String,
    folded: bool,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct GlanceGroupPayload {
    group: crate::model::GlanceGroup,
    folded: bool,
}

#[derive(Debug, Deserialize)]
pub(super) struct OutputPayload {
    device_id: String,
    checkout: String,
    id: String,
}

#[derive(Debug, Deserialize)]
pub(super) struct JobPayload {
    id: String,
}

#[derive(Debug, Deserialize)]
pub(super) struct ApprovalPayload {
    #[serde(default)]
    thread: Option<u64>,
    id: u64,
    /// The id of the agent's option the operator pressed; none is `거절…`
    /// on a card that offers no rejecting option, sent to the agent as
    /// ACP's `cancelled`, and refused on a card that offers one.
    option: Option<String>,
    /// `거절…`'s line, with a refusing option only; absent or blank is a
    /// plain refusal.
    #[serde(default)]
    text: Option<String>,
}

#[derive(Debug, Deserialize)]
pub(super) struct SelectPayload {
    /// The thread whose model, effort or agent changes (an agent waits for
    /// its next turn, `desk_switch_choose`); absent, the choice for the
    /// next post.
    #[serde(default)]
    thread: Option<u64>,
    /// The bot whose box picks the next post's agent, model and effort;
    /// absent is the default bot (PRD Hide Bot 2 B8).
    #[serde(default)]
    bot: Option<String>,
    #[serde(default)]
    agent: Option<AdapterId>,
    #[serde(default)]
    model: Option<String>,
    #[serde(default)]
    effort: Option<String>,
    /// The agent's profile by id, `default` for its built-in one
    /// (mission-132): for the next post, or the thread's from its next
    /// turn on.
    #[serde(default)]
    profile: Option<String>,
}

#[derive(Debug, Deserialize)]
pub(super) struct InstallPayload {
    agent: AdapterId,
}

/// `desk_commands_check`: the `/` menu opened on `agent`, in Desk's box or
/// a session's.
#[derive(Debug, Deserialize)]
pub(super) struct CommandsCheckPayload {
    agent: AdapterId,
}

#[derive(Debug, Deserialize)]
pub(super) struct SettingsPayload {
    enabled: Option<bool>,
    location: Option<DeskLocation>,
    /// How many threads answer at once (D-07): `null` is no limit
    /// (mission-135); absent leaves it.
    #[serde(default, deserialize_with = "present")]
    threads_cap: Option<Option<u16>>,
}

fn present<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<Option<u16>>, D::Error> {
    Option::<u16>::deserialize(deserializer).map(Some)
}

impl DeskEvent {
    pub(super) const KINDS: [&'static str; 22] = [
        "desk_approval",
        "desk_restart",
        "desk_select",
        "desk_install",
        "desk_models",
        "desk_settings_set",
        "desk_job_cancel",
        "desk_job_requeue",
        "desk_job_read",
        "desk_output_seen",
        "desk_lane",
        "desk_view_open",
        "desk_front",
        "desk_queued_remove",
        "desk_queued_send",
        "desk_queued_resume",
        "desk_queued_clear",
        "desk_queued_restore",
        "desk_commands_check",
        "desk_thread_seen",
        "desk_ask_fold",
        "desk_typing",
    ];

    pub(super) fn decode(kind: &str, payload: Value) -> Option<Self> {
        fn parse<T: serde::de::DeserializeOwned>(payload: Value) -> Option<T> {
            serde_json::from_value(payload).ok()
        }
        // The old box sends these with no payload at all.
        fn thread(payload: Value) -> Option<ThreadPayload> {
            if payload.is_null() {
                return Some(ThreadPayload::default());
            }
            parse(payload)
        }
        Some(match kind {
            "desk_approval" => Self::Approval(parse(payload)?),
            "desk_restart" => Self::Restart(thread(payload)?),
            "desk_select" => Self::Select(parse(payload)?),
            "desk_models" => Self::Models(parse(payload)?),
            "desk_install" => Self::Install(parse(payload)?),
            "desk_settings_set" => Self::SettingsSet(parse(payload)?),
            "desk_job_cancel" => Self::JobCancel(parse(payload)?),
            "desk_job_requeue" => Self::JobRequeue(parse(payload)?),
            "desk_job_read" => Self::JobRead(parse(payload)?),
            "desk_output_seen" => Self::OutputSeen(parse(payload)?),
            "desk_lane" => Self::Lane(parse(payload)?),
            "desk_view_open" => Self::ViewOpen(parse(payload)?),
            "desk_front" => Self::Front(parse(payload)?),
            "desk_queued_remove" => Self::QueuedRemove(parse(payload)?),
            "desk_queued_send" => Self::QueuedSend(parse(payload)?),
            "desk_queued_resume" => Self::QueuedResume(thread(payload)?),
            "desk_queued_clear" => Self::QueuedClear(thread(payload)?),
            "desk_queued_restore" => Self::QueuedRestore(thread(payload)?),
            "desk_commands_check" => Self::CommandsCheck(parse(payload)?),
            "desk_thread_seen" => Self::ThreadSeen(parse(payload)?),
            "desk_ask_fold" => Self::AskFold(parse(payload)?),
            "desk_typing" => Self::Typing(parse(payload)?),
            _ => return None,
        })
    }
}

/// What a reply says of the question card it answers: the card pressed,
/// how, and where from.
pub(super) struct Answering {
    pub ask: Option<u64>,
    pub way: Option<crate::model::DeskAnswerWay>,
    /// Where the operator replied from; none for an outside connection.
    pub surface: Option<crate::product_analytics::ActiveSurface>,
    /// Who wrote the reply (PRD external-connections D-29).
    pub author: crate::model::DeskThreadOpener,
    /// Its author's retry key (B10).
    pub intent: Option<String>,
    /// What its agent alone reads after the words (`DeskThreadSend::context`).
    pub context: Option<String>,
    /// A hotkey message's pick (`DeskHotkeyAsk::pick`): the agent and
    /// profile it is admitted on, which its conversation moves to when its
    /// turn starts; none for every other reply, which goes on its thread's.
    pub pick: Option<crate::model::DeskSelection>,
    /// Spoken in talk mode (`DeskThreadSend::spoken`).
    pub spoken: bool,
    /// A bot's call it is (PRD bot-to-bot-talk 3), which its post keeps.
    pub call: Option<crate::model::DeskCall>,
    /// What its agent reads in place of its words: a call's or a guest's
    /// handover (`runtime/desk/talk.rs`). Such a message never answers the
    /// thread's question card, which is the person's to answer.
    pub prompt: Option<String>,
    /// The item it already stands as in the conversation, so its turn
    /// places nothing (`DeskQueuedMessage::placed`).
    pub placed: Option<u64>,
}

/// Who a window's or a connection's post is from and where it was asked
/// (`Runtime::desk_thread_post`).
pub(super) struct PostFrom<'a> {
    pub initial: Option<Box<crate::desk::Initial>>,
    pub opener: crate::model::DeskThreadOpener,
    /// Where the operator posted it from; none for a connection's.
    pub surface: Option<crate::product_analytics::ActiveSurface>,
    /// The place it is its bot's source conversation of (mission-156).
    pub source: Option<crate::model::DeskThreadSource>,
    /// What its agent alone reads after the words (`DeskThreadSend::context`).
    pub context: Option<&'a str>,
    /// The pick a hotkey message was sent with (`DeskThreadSend::pick`).
    pub pick: Option<crate::model::DeskSelection>,
    /// Spoken in talk mode (`DeskThreadSend::spoken`).
    pub spoken: bool,
    /// The bot a person's `@` picked to lead the new thread (PRD
    /// bot-to-bot-talk 3); none for the room's own bot.
    pub lead: Option<String>,
    /// The bots they picked when they picked several, which the room's own
    /// bot hands the work to.
    pub named: Vec<String>,
}

/// What reaches a source message's agent (mission-156, E2; round 2 A5): its
/// words, where it was asked (which the conversation never draws), and short
/// agent-neutral guidance for reading and acting inside the app through
/// `hide app`. Its picture is among the message's files.
pub(super) fn with_context(text: &str, context: &str) -> String {
    let words = if text.is_empty() {
        "(no words: read what was on screen)"
    } else {
        text
    };
    format!(
        "{words}\n\n<asked-over>\nThe operator asked this with the hotkey over another app. What was on the screen when they asked, as accessibility read it (a picture of it is among the attached files when one was taken):\n{context}\n\nTo read again or act inside this app (or another app the operator names, with `--app <name>`), run `hide app` in your shell—never call `agent-desktop` or OS automation tools directly:\n- `hide app read [--app <name>]` — read the window now and get fresh `@ref`s (refs are valid only for the latest read).\n- `hide app fill <ref> <text> [--replace | --append]` — put text in an input field and stop there.\n- `hide app click <ref> [--final]` — press a button or element.\n- `hide app screenshot [--app <name>]`, then `hide app click --xy <x> <y> --screenshot <id> [--why <what it is for>]` — when what you need is not in the read: save a fresh picture of the window, open it, and press what stands at that place of it (its pixels from its top left), without moving the operator's mouse.\n- `hide app scroll (up|down|left|right|<ref>) [--amount <n>]` — scroll a list or bring an element into view; to reach a row, pass the ref of something in it.\n- `hide app type <text> [--ref <ref>]` / `hide app press <key> [--ref <ref>] [--final]` — type one line of text or press a key; text with line breaks goes with `fill`; `type` writes only an empty field or after words Hide wrote, and is refused `replaces_text` over a person's words, like `fill`.\nRules:\n- Use refs first; only when what you need is not in the read, take a `hide app screenshot` and `hide app click --xy` in it.\n- Run `hide app read` before acting by ref, and check the re-read result (`changed`, new text, fresh refs) after every step instead of assuming an action worked.\n- Do only the steps the operator asked for. When they ask to write, draft or type (e.g. \"써줘\", \"입력해 줘\", \"입력까지\"), use `hide app fill` and stop at the input box: never press send, start a new chat (\"New chat\") or open another page on your own; when there is no box to write in where they meant, ask them. When what they asked needs the last press too (e.g. \"보내줘\", submit, delete, pay), simply press its button (a key such as Return may not reach a window behind others): Hide shows the operator what will happen and where, and does it once after they say yes (`needs_confirm`; its `confirm:` line says how their answer comes). Do not ask them yourself first, and never run that step again. Everything else runs without asking.\n- Add `--final` when a press would reach other people or is hard to undo and its name does not say so (such as a link that posts the form); it only adds that question.\n- A step Hide confirmed ends with its `screen step` line saying `done` once Hide pressed it, which is not yet that it went: look at the window in that read (or a `hide app screenshot`) and tell the operator what you see, such as the new message at the bottom; when it does not show, or the line says `unconfirmed`, ask them to look. Never press it again.\n- A step refused `send_by_user` is the operator's: ask them to press it themselves.\n- If an action returns `needs_physical`, Hide itself asks the operator to let it click or scroll with the real mouse for that step; its `screen:` line says how their answer reaches you. Never retry the step on your own: if they allow, Hide does it, and `hide app read` shows the result and its `screen step` line. Hide does not type or press keys with the real keyboard: for those, its `screen:` line says to ask the operator.\n- If an action is refused `unconfirmed`, it may have taken effect: run `hide app read` and check before anything else.\n- `--app` takes an app's exact name; a refusal lists the open apps' names to pick from.\n- `fill` writes only an empty field; over words Hide did not write it is refused `replaces_text`, saying what is there: add `--append` (after them) or `--replace` (instead of them) when what the operator asked already says which, else ask them once and run it again as they chose.\n- If you are unsure which window, chat, or element is meant, ask the operator once instead of guessing, with the names they can tell apart as choices (`hide thread ask \"<question>\" --option <answer> ...`); never ask the same thing again.\n- When you already have a command or a connection for this app or tab, read and handle many items there; what is done on the screen itself goes through `hide app`. Hide cannot hold a press there, so through a command or a connection ask the operator once in this conversation before anything hard to undo (sending, submitting, deleting, paying), saying exactly what and where; a step that may have run is never made again another way.\n</asked-over>"
    )
}

impl Runtime {
    /// Desk's store, its bots and Hide Bot's threads, read before the lock
    /// by the caller (`crate::desk::restore`). A delete a stop cut short
    /// goes on once Desk's handle exists (`install_desk`).
    pub(crate) fn install_desk_store(&mut self, desk: crate::desk::Restored) {
        self.desk.taken = (desk.taken, desk.grant);
        self.desk.store = Some(desk.store);
        self.desk.stored = desk.stored;
        // One-time migration from pre-mission-170 `desk.lane.bots_folded` into
        // `ui_state.sidebar_sections.folded` (the single owner).
        if std::mem::take(&mut self.desk.stored.lane.bots_folded) {
            if self
                .snapshot
                .ui_state
                .sidebar_sections
                .set_folded(crate::model::SidebarSection::Bots, true)
            {
                self.persist_ui_state();
            }
            self.save_desk();
        }
        self.desk
            .threads
            .install(desk.threads, desk.threads_restored);
        let mut bots_changed = self.desk.bots.install(
            desk.folder,
            desk.folder_canonical,
            desk.files,
            desk.bots_restored,
        );
        bots_changed |= self.desk_bot_copy_matched();
        if bots_changed {
            self.desk_bots_save();
        }
        // An unopened conversation has a bot but no thread index entry.
        self.drop_left_thread_desks();
        self.desk_sides_settle();
        self.compose_desk_sections();
        // Restoring the index is not a change to every thread. Outstanding
        // results have their own durable receipts regardless of this baseline.
        self.desk.threads.told_state = self
            .desk
            .thread_states
            .iter()
            .filter_map(|(&number, &state)| {
                let line = self.desk.threads.line(number)?;
                Some((number, (state, line.last_reply)))
            })
            .collect();
    }

    /// The default bot's own agent, model and effort are its record's in
    /// `bots.json`, together, and `desk.json`'s default agent is the copy an
    /// older Hide reads, written after the record by the bot files worker
    /// (`desk_bot_copy_begin`). At each start a copy this build wrote, or
    /// was writing when a stop cut it short, leaves the record as it is,
    /// and the worker writes the copy again where they differ; a copy that
    /// names anything else, none included, was changed by an older Hide,
    /// which knew no model or effort, so the record takes that agent with
    /// none (B8). Whether the bots changed.
    fn desk_bot_copy_matched(&mut self) -> bool {
        let named = self.desk.stored.settings.default_agent;
        let list = &mut self.desk.bots.list;
        let copy = list.copy.clone().unwrap_or(crate::desk::bots::DefaultCopy {
            copied: named,
            copying: None,
        });
        let wrote = copy.wrote(named);
        let settled = crate::desk::bots::DefaultCopy {
            copied: named,
            copying: None,
        };
        let mut changed = list.copy.as_ref() != Some(&settled);
        list.copy = Some(settled);
        if !wrote && let Some(hide) = list.get_mut(DEFAULT_BOT) {
            hide.agent = named;
            hide.model = None;
            hide.effort = None;
            changed = true;
            crate::diagnostic!(serde_json::json!({
                "component": "desk", "kind": "desk.default_agent_from_older",
            }));
        }
        changed
    }

    /// Tells the bots that this Hide ends: one at work goes on in its room,
    /// and one at rest ends (docs/adr/0073). What is answered closes once they
    /// did, for the core to wait on without its lock.
    pub(crate) fn end_desk(&mut self) -> Option<std::sync::mpsc::Receiver<()>> {
        let mut worker = self.desk.worker.take()?;
        worker.ended.take()
    }

    /// Starts Desk's worker with what `hided` provides, and looks at the
    /// agents.
    pub(crate) fn install_desk(
        &mut self,
        platform: Arc<dyn DeskPlatform>,
        runtime: Weak<Mutex<Runtime>>,
        notifier: ChangeNotifier,
    ) {
        let handle = jobs::DeskHandle {
            runtime: runtime.clone(),
            notifier: notifier.clone(),
        };
        self.desk_bots_start(handle.clone());
        self.desk.handle = Some(handle);
        self.desk_identities_again(platform.as_ref());
        let (taken, grant) = &self.desk.taken;
        let left = worker::Left {
            grant: *grant,
            // Which turns go on is not known while the threads are unread.
            taken: self.desk.threads.known().then(|| {
                taken
                    .iter()
                    .map(|taken| taken.joined.record.room.clone())
                    .collect()
            }),
        };
        match worker::start(
            platform,
            runtime,
            notifier,
            Arc::clone(&self.desk.tags),
            left,
        ) {
            Ok(handle) => {
                // Desk switched off looks at no agent (D-76). On, as it is
                // by default, its start asks Hide AI to read nothing: the
                // agents' sign-ins are read when a screen shows the lists or
                // the operator switches Hide Bot on, so a start runs no
                // agent's program for Hide Bot (PRD external-connections
                // B44, letter-58854).
                if self.desk.stored.settings.enabled {
                    let _ = handle.orders.send(self.desk_check(false));
                }
                self.desk.worker = Some(handle);
                self.desk_take_over();
                self.desk_talk_settle_start();
            }
            Err(error) => crate::diagnostic!(json!({
                "component": "desk",
                "kind": "desk.worker_start_failed",
                "error": error.to_string(),
            })),
        }
        self.desk_mission_inputs_changed();
        self.compose_desk_sections();
    }

    pub(super) fn desk_event(&mut self, event: DeskEvent) -> bool {
        // A View seen is the View's own state, kept with the View and not in
        // Desk's store, so neither a Desk that is off nor one that is not
        // installed refuses it: the phone's 볼 것 sends the same event for a
        // View it showed (PRD mobile-companion-ui D-15).
        let view_seen = matches!(event, DeskEvent::OutputSeen(_));
        // The boxes written in are the daemon's fact, told once when they
        // change, so they are taken whatever Desk's state; a box opens
        // nothing while Desk is off or not running (`desk_preload_wanted`,
        // mission-132, review round 2).
        let writing = matches!(event, DeskEvent::Typing(_));
        if !view_seen && !writing {
            if self.desk.worker.is_none() {
                return refused("desk_unavailable");
            }
            // Switched off, only the switch reaches Desk (D-76).
            if !self.desk.stored.settings.enabled && !matches!(event, DeskEvent::SettingsSet(_)) {
                return refused("desk_off");
            }
        }
        // A card's change moves only the cards: the conversation is not sent again.
        let room = !matches!(
            event,
            DeskEvent::JobCancel(_)
                | DeskEvent::JobRequeue(_)
                | DeskEvent::JobRead(_)
                | DeskEvent::OutputSeen(_)
                | DeskEvent::ViewOpen(_)
                | DeskEvent::Front(_)
                | DeskEvent::ThreadSeen(_)
                | DeskEvent::AskFold(_)
                | DeskEvent::Typing(_)
        );
        // A width moves only the `desk` section's lane; an open on Desk's
        // desk moves the desk, saved on its own, and an output it took as
        // seen moves the cards; the desk in front moves only the desk.
        let jobs = !matches!(
            event,
            DeskEvent::Models(_)
                | DeskEvent::Lane(_)
                | DeskEvent::ThreadSeen(_)
                | DeskEvent::AskFold(_)
                | DeskEvent::Front(_)
                | DeskEvent::Typing(_)
        );
        // An output seen moves the View's seen state, which the core keeps
        // with the View, not in Desk's store.
        // A thread's `seen` and its folds are the thread folder's, saved on
        // its own.
        // The boxes written in are kept in memory only.
        let stored = !matches!(
            event,
            DeskEvent::Models(_)
                | DeskEvent::OutputSeen(_)
                | DeskEvent::ViewOpen(_)
                | DeskEvent::Front(_)
                | DeskEvent::ThreadSeen(_)
                | DeskEvent::AskFold(_)
                | DeskEvent::Typing(_)
        );
        // A thread's change moves its row; the old room follows the newest.
        let changed = match event {
            DeskEvent::Approval(payload) => match self.desk_event_thread(payload.thread) {
                Some(thread) => match self.desk_answer(thread, payload) {
                    Ok(()) => true,
                    Err(code) => refused(code),
                },
                None => refused("approval_unknown"),
            },
            DeskEvent::Restart(payload) => {
                let thread = match payload.thread {
                    Some(thread) => match self.desk_event_thread(Some(thread)) {
                        Some(thread) => Some(thread),
                        None => return false,
                    },
                    None => self.desk.threads.newest(),
                };
                self.desk_restart(thread)
            }
            DeskEvent::Models(request) => self.desk_models(request),
            DeskEvent::Select(payload) => self.desk_select(payload),
            // An event names any kind a file or a later build could; only an
            // agent this Hide talks to is fetched or read.
            DeskEvent::Install(payload) if !payload.agent.listed() => refused("agent_not_offered"),
            DeskEvent::CommandsCheck(payload) if !payload.agent.listed() => {
                refused("agent_not_offered")
            }
            DeskEvent::Install(payload) => {
                self.order(Order::Install {
                    adapter: payload.agent,
                    asked: true,
                });
                false
            }
            DeskEvent::SettingsSet(payload) => self.desk_settings(payload),
            DeskEvent::JobCancel(payload) => self.desk_job_cancel(&payload.id),
            DeskEvent::JobRequeue(payload) => {
                self.desk_job_requeue(&payload.id) | self.desk_start_queued()
            }
            DeskEvent::JobRead(payload) => self.desk_job_read(&payload.id),
            DeskEvent::OutputSeen(payload) => {
                self.mark_view_seen(&(payload.device_id, payload.checkout), &payload.id)
            }
            DeskEvent::Lane(payload) => self.desk_lane(payload),
            DeskEvent::ViewOpen(payload) => self.desk_view_open(payload),
            DeskEvent::Front(payload) => self.desk_front(payload),
            DeskEvent::QueuedRemove(payload) => self
                .desk_event_thread(payload.thread)
                .is_some_and(|thread| self.desk_queued_remove(thread, payload.id)),
            DeskEvent::QueuedSend(payload) => self
                .desk_event_thread(payload.thread)
                .is_some_and(|thread| self.desk_queued_send(thread, payload.id)),
            DeskEvent::QueuedResume(payload) => self
                .desk_event_thread(payload.thread)
                .is_some_and(|thread| self.desk_queued_resume(thread)),
            DeskEvent::QueuedClear(payload) => self
                .desk_event_thread(payload.thread)
                .is_some_and(|thread| self.desk_queued_clear(thread)),
            DeskEvent::QueuedRestore(payload) => self
                .desk_event_thread(payload.thread)
                .is_some_and(|thread| self.desk_queued_restore(thread)),
            DeskEvent::ThreadSeen(payload) => match payload {
                SeenPayload {
                    thread: Some(thread),
                    through: Some(through),
                    unread: false,
                    bot: None,
                } => self.desk_thread_seen(thread, through),
                SeenPayload {
                    thread: Some(thread),
                    through: None,
                    unread: true,
                    bot: None,
                } => self.desk_thread_unseen(thread),
                // A 내 차례 line's `읽음으로 표시`: through its last reply, or
                // its agent's question card when that is newer.
                SeenPayload {
                    thread: Some(thread),
                    through: None,
                    unread: false,
                    bot: None,
                } => match self.desk.threads.line(thread) {
                    Some(line) => line
                        .newest_read()
                        .is_some_and(|newest| self.desk_thread_seen(thread, newest)),
                    None => refused("thread_not_found"),
                },
                SeenPayload {
                    thread: None,
                    through: None,
                    unread: false,
                    bot: Some(bot),
                } => self.desk_bot_seen(&bot),
                _ => refused("invalid_request"),
            },
            DeskEvent::AskFold(payload) => self.desk_ask_fold(&payload),
            DeskEvent::Typing(payload) => self.desk_typing(payload),
            DeskEvent::CommandsCheck(payload) => {
                // The `/` menu opened on this agent: the reader looks at
                // what its list depends on and reads it again only when
                // that moved, while the menu shows the list it has.
                self.desk_read_asked(payload.agent);
                self.order(Order::CommandsCheck(payload.agent));
                false
            }
        };
        let sent = self.desk_dispatch();
        if changed || sent {
            if stored || sent {
                self.save_desk();
            }
            if room || sent {
                self.compose_desk();
            }
            if jobs {
                self.compose_desk_jobs();
            }
        }
        changed || sent
    }

    /// The loaded thread an event names, or the newest for the old box; an
    /// event for a thread whose body is not in memory was loaded first by
    /// `Core::desk_thread_event`, so one still not loaded is gone.
    fn desk_event_thread(&self, thread: Option<u64>) -> Option<u64> {
        let thread = thread.or_else(|| self.desk.threads.newest())?;
        if self.desk.threads.body(thread).is_none() {
            refused("thread_not_found");
            return None;
        }
        Some(thread)
    }

    /// Only the owner issues calls, one at a time. Mark even an already
    /// resident body before returning to the owner: a report could evict
    /// it before the call takes the lock again, or while it reads a part.
    pub(crate) fn desk_thread_begin_call(
        &mut self,
        thread: Option<u64>,
    ) -> Option<(u64, std::path::PathBuf)> {
        let thread = thread.or_else(|| self.desk.threads.newest());
        self.desk.threads.reading = thread;
        self.desk_thread_to_load(thread)
    }

    pub(crate) fn desk_thread_end_call(&mut self, loaded: Option<u64>) {
        self.desk.threads.reading = None;
        self.desk_thread_let_go(loaded);
    }

    /// The thread whose body an event needs and memory does not hold, so
    /// the caller reads it off the lock first.
    pub(crate) fn desk_thread_to_load(
        &self,
        thread: Option<u64>,
    ) -> Option<(u64, std::path::PathBuf)> {
        let thread = thread.or_else(|| self.desk.threads.newest())?;
        // A conversation stays resident. Its absence means restore failed.
        // Only a new start can finish its pending placements after repair.
        if self.desk.threads.line(thread)?.is_conversation()
            || self.desk.threads.body(thread).is_some()
        {
            return None;
        }
        Some((thread, self.desk.threads.dir()?))
    }

    /// A body read off the lock joins its thread, in the hold that uses
    /// it; a file that was gone is made again empty
    /// (`ThreadBody::lost`). Whether this read brought the body into
    /// memory, for `desk_thread_let_go`.
    pub(crate) fn desk_thread_read_in(&mut self, read: Option<DeskBodyRead>) -> Option<u64> {
        let DeskBodyRead { thread, body } = read?;
        match body {
            Ok(Some(body)) => self.desk.threads.install_body(body),
            Ok(None) => self.desk.threads.rebuild_lost(thread),
            Err(error) => {
                crate::diagnostic!(json!({
                    "component": "desk",
                    "kind": "desk.thread_unreadable",
                    "thread": thread,
                    "error": error,
                }));
                return None;
            }
        }
        // The ends and the mission answers its line keeps to draw join its
        // conversation now that it is here, whoever read it in
        // (`parent::desk_draw_held`).
        self.desk_draw_held(thread);
        // Read in with a turn a kill cut before its index: its question
        // stands before anyone is answered of the message.
        let line = self.desk.threads.line(thread);
        if line.is_some_and(|line| line.cut_turn().is_some()) && self.desk_cut_asks() {
            self.desk_changed();
        }
        Some(thread)
    }

    /// A body a read brought into memory leaves again once the read is
    /// answered, unless the thread has work now.
    pub(crate) fn desk_thread_let_go(&mut self, loaded: Option<u64>) {
        let Some(thread) = loaded else {
            return;
        };
        let facts = self.desk_thread_facts_of(thread);
        if let Some(line) = self.desk.threads.line(thread)
            && !line.reporting
            && !threads::has_work(line, &facts)
            // Words it still owes a bot of its talk are handed from memory
            // (PRD bot-to-bot-talk 3).
            && !talk::owes(line)
        {
            self.desk.threads.drop_body(thread);
        }
    }

    /// `seen` of a thread moves forward to `through` (D-16): its unread dot
    /// and a question's Needs You row leave.
    fn desk_thread_seen(&mut self, thread: u64, through: u64) -> bool {
        // Older phones report the largest visible id, including synthetic
        // gap cursors. Never let one mark any future reply read.
        let allocated = self
            .desk
            .threads
            .body(thread)
            .map(|body| body.conversation.next_id);
        let Some(line) = self.desk.threads.line_mut(thread) else {
            return refused("thread_not_found");
        };
        let through = through.min(allocated.max(line.newest_read()).unwrap_or(0));
        let ends = line.read_mission_ends();
        let mut read = Vec::new();
        if line.read_through(through) || ends {
            read.push(thread);
        }
        read.extend(self.desk_read_room_answers(thread, Some(through)));
        if read.is_empty() {
            return false;
        }
        self.desk.threads.lines_changed(read);
        self.compose_desk_threads();
        true
    }

    /// Reads each of `threads` through its last reply, or through its
    /// agent's question card when that is newer (`ThreadLine::newest_read`),
    /// one index write for all of them; whether any had something unread.
    /// The caller composes.
    fn desk_read_through_newest(&mut self, threads: impl IntoIterator<Item = u64>) -> bool {
        let mut read = Vec::new();
        for thread in threads {
            let Some(line) = self.desk.threads.line_mut(thread) else {
                continue;
            };
            let before = line.read_state();
            // A mission's end card shows with the thread, so it is read too.
            let ends = line.read_mission_ends();
            let newest = line.newest_read();
            if newest.is_some_and(|newest| line.read_through(newest)) || ends {
                read.push(thread);
                self.keep_unseen_thread_read(thread, thread, before);
            }
            read.extend(self.desk_read_room_answers(thread, None));
        }
        if read.is_empty() {
            return false;
        }
        self.desk.threads.lines_changed(read);
        true
    }

    /// The threads the operator looks at are read (`look.rs`), as a pane
    /// looked at is: `compose_desk_threads` runs this before it projects a
    /// row, so a reply that arrives while its thread shows is never
    /// published unread.
    pub(super) fn desk_read_shown_threads(&mut self) -> bool {
        let looked = self.reading_threads();
        !looked.is_empty() && self.desk_read_through_newest(looked)
    }

    /// Takes back what was read of each of `threads` since the first of the
    /// two states beside it, the second being where its last read began
    /// (`look/away.rs`); the threads that left unread.
    pub(super) fn desk_threads_unread(
        &mut self,
        threads: Vec<(u64, (ReadState, ReadState))>,
    ) -> Vec<u64> {
        let mut unread = Vec::new();
        for (thread, (before, last)) in threads {
            if let Some(line) = self.desk.threads.line_mut(thread)
                && line.unread_to(before, &last)
            {
                unread.push(thread);
            }
        }
        if !unread.is_empty() {
            self.desk.threads.lines_changed(unread.clone());
            self.compose_desk_threads();
        }
        unread
    }

    /// The look moved: the threads it reached are read and projected again;
    /// whether that moved a row.
    pub(super) fn refresh_thread_read_state(&mut self) -> bool {
        let read = self.desk_read_shown_threads();
        if read {
            self.compose_desk_threads();
        }
        read
    }

    /// A resting ask's reply, or the last reply, is unread again (PRD Hide
    /// Bot 2 B12): `seen` steps back to just before it, in every window.
    fn desk_thread_unseen(&mut self, thread: u64) -> bool {
        let Some(line) = self.desk.threads.line(thread) else {
            return refused("thread_not_found");
        };
        let facts = self.desk_thread_facts_of(thread);
        let resting = self
            .desk_thread_ask(line, &facts)
            .and_then(|(_, reply)| reply);
        let Some(reply) = resting.or_else(|| line.newest_reply()) else {
            return false;
        };
        // One not read yet that waits with the thread's work is put to them
        // now.
        let waits = resting.is_none() && line.marked < reply;
        if !line.question_read(Some(reply)) && !waits {
            return false;
        }
        let Some(line) = self.desk.threads.line_mut(thread) else {
            return refused("thread_not_found");
        };
        if resting.is_none() {
            line.mark_for_reading(reply);
        }
        line.seen = line.seen.min(reply.saturating_sub(1));
        self.desk.threads.line_changed(thread);
        self.compose_desk_threads();
        true
    }

    /// `×` on a thread's question or session call in its `확인할 것`
    /// (무시하기), or `되돌리기` on one folded: it leaves 내 차례, 쉬는 중,
    /// the thread's tray and its agent's list, or comes back, as a session's
    /// does (final.html 4). The question the thread holds and any session call
    /// fold, never a card that waits or a mission's question, which their
    /// answer ends; past the cap a fold makes room as [`ThreadLine::fold`]
    /// says. Of several, one answered or gone meanwhile is refused alone.
    fn desk_ask_fold(&mut self, payload: &AskFoldPayload) -> bool {
        let open = payload.status == AskFoldStatus::Open;
        let mut moved = false;
        for id in &payload.ids {
            match self.desk_fold_one(id, open) {
                Ok(()) => moved = true,
                Err(code) => {
                    refused(code);
                }
            }
        }
        if moved {
            self.compose_desk_threads();
        }
        moved
    }

    /// Question `id` folded, or `open` again; its line alone, which the
    /// caller composes.
    fn desk_fold_one(&mut self, id: &str, open: bool) -> Result<(), &'static str> {
        let (thread, item) = threads::ask_of(id).ok_or("invalid_request")?;
        let line = self.desk.threads.line(thread).ok_or("thread_not_found")?;
        if open {
            if !line.folds(item) {
                return Err("ask_not_folded");
            }
        } else {
            let facts = self.desk_thread_facts_of(thread);
            let page = self.desk_thread_page_question(line, &facts);
            let foldable = (page.folds
                && page
                    .question
                    .as_ref()
                    .is_some_and(|question| question.id == id))
                || page.held.as_ref().is_some_and(|question| question.id == id)
                || self
                    .desk_line_checks(line, &facts)
                    .iter()
                    .any(|check| check.folds && check.id == id)
                || self.automation_stopped_at(thread) == Some(item);
            if !foldable {
                return Err("ask_not_open");
            }
        }
        let standing: Vec<u64> = line
            .folded
            .iter()
            .copied()
            .filter(|folded| self.desk_thread_question_stands(line, *folded))
            .collect();
        let line = self
            .desk
            .threads
            .line_mut(thread)
            .ok_or("thread_not_found")?;
        line.fold(item, open, |folded| standing.contains(&folded));
        let ids = line
            .prose_questions()
            .find(|question| question.reply == item)
            .map(|question| question.ids)
            .unwrap_or_default();
        self.desk.threads.line_changed(thread);
        // The record keeps the same questions, which its lists and Hide AI's
        // next reading of the thread go by.
        self.desk_record_put_away(thread, ids, open);
        Ok(())
    }

    /// Every thread of bot `bot` read through its last reply (a tile's
    /// `모두 읽음으로 표시`), one index write for all of them.
    fn desk_bot_seen(&mut self, bot: &str) -> bool {
        if let Err(code) = self.desk.bots.live(Some(bot)) {
            return refused(code);
        }
        let owned: Vec<u64> = self
            .desk
            .threads
            .listed()
            .filter(|line| self.desk.bots.owner(line.bot.as_deref()) == bot)
            .map(|line| line.number)
            .collect();
        if !self.desk_read_through_newest(owned) {
            return false;
        }
        self.compose_desk_threads();
        true
    }

    /// The widths the operator dragged Desk's panels and a thread's list
    /// column to (B22, B23), whether the list column is folded to its rail,
    /// whether a bot room's 개요 is folded, and 한눈에's tab and session groups'
    /// folds. One that names nothing, or a width outside what the core
    /// keeps, is refused. What each bot room's right side shows comes with
    /// the room in front (`desk_front`).
    fn desk_lane(&mut self, payload: LanePayload) -> bool {
        let valid = |width: Option<u32>| {
            width.is_none_or(|width| (1..=crate::model::DESK_LANE_WIDTH_MAX).contains(&width))
        };
        if payload.view_width.is_none()
            && payload.session_width.is_none()
            && payload.list_width.is_none()
            && payload.list_folded.is_none()
            && payload.glance_fold.is_none()
            && payload.checks_fold.is_none()
            && payload.glance_tab.is_none()
            && payload.glance_group.is_none()
            && payload.bot_filter.is_none()
            && payload.bot_opened.is_none()
            || !valid(payload.view_width)
            || !valid(payload.session_width)
            || !valid(payload.list_width)
        {
            return refused("desk_lane_width_invalid");
        }
        // A filter names a live bot and a project the catalog holds now or
        // one of that bot's threads records: a removed project stays in the
        // record, dimmed, and is still found by its threads (review round 3).
        if let Some(BotFilterPayload { bot, filter }) = &payload.bot_filter {
            if let Err(code) = self.desk.bots.live(Some(bot)) {
                return refused(code);
            }
            if let Some(crate::model::DeskBotFilter::Project { id }) = filter
                && !self
                    .catalog_workspaces()
                    .any(|workspace| &workspace.id == id)
                && !self.desk_bot_records_project(bot, id)
            {
                return refused("desk_bot_project_unknown");
            }
        }
        // Where threads were opened names a live bot and a place outside
        // that can be one, its id and name held to what a place carries.
        if let Some(BotOpenedPayload { bot, opened }) = &payload.bot_opened {
            if let Err(code) = self.desk.bots.live(Some(bot)) {
                return refused(code);
            }
            if opened.as_ref().is_some_and(|opened| !opened.keepable()) {
                return refused("desk_bot_opened_invalid");
            }
        }
        for GlanceFoldPayload { bot, .. } in payload.glance_fold.iter().chain(&payload.checks_fold)
        {
            if let Err(code) = self.desk.bots.live(Some(bot)) {
                return refused(code);
            }
        }
        let lane = &mut self.desk.stored.lane;
        let before = lane.clone();
        lane.view_width = payload.view_width.or(lane.view_width);
        lane.session_width = payload.session_width.or(lane.session_width);
        lane.list_width = payload.list_width.or(lane.list_width);
        lane.list_folded = payload.list_folded.unwrap_or(lane.list_folded);
        if let Some(GlanceFoldPayload { bot, folded }) = payload.glance_fold {
            lane.change_side(bot, |side| side.glance_folded = folded);
        }
        if let Some(GlanceFoldPayload { bot, folded }) = payload.checks_fold {
            lane.change_side(bot, |side| side.checks_folded = folded);
        }
        lane.glance_tab = payload.glance_tab.unwrap_or(lane.glance_tab);
        if let Some(GlanceGroupPayload { group, folded }) = payload.glance_group {
            lane.glance_groups.set(group, folded);
        }
        if let Some(BotFilterPayload { bot, filter }) = payload.bot_filter {
            match filter {
                Some(filter) => lane.bot_filters.insert(bot, filter),
                None => lane.bot_filters.remove(&bot),
            };
        }
        if let Some(BotOpenedPayload { bot, opened }) = payload.bot_opened {
            match opened {
                Some(opened) => lane.bot_opened.insert(bot, opened),
                None => lane.bot_opened.remove(&bot),
            };
        }
        *lane != before
    }

    /// Whether this daemon runs Desk: its queued spawns start as
    /// `hide:desk` whether or not its process runs.
    pub(super) fn desk_installed(&self) -> bool {
        self.desk.worker.is_some()
    }

    /// Whether a seat's open process holds `grant` on this daemon.
    pub(super) fn desk_grant_live(&self, grant: u64) -> bool {
        self.desk.worker.is_some() && self.desk.seats.granted(grant).is_some()
    }

    /// The context and identity a command of `hide:desk:<grant>` acts
    /// with: on this machine alone, and only while a seat's process holds
    /// that grant with its session open, so the identity of a process that
    /// ended, or whose seat closed or went to another thread, is refused
    /// (D-06). A seat acts as the identity of the thread sitting in it
    /// (`Actor::desk_thread`, PRD Hide Bot 2 D-33), the one parent seat of
    /// the sessions that thread starts and the one recipient of their
    /// letters, whatever seat or program it runs in next.
    pub(crate) fn desk_authority(
        &self,
        device: &str,
        grant: u64,
    ) -> Result<(crate::workspace_control::Context, crate::delivery::Actor), String> {
        if self.node != device || !self.desk_grant_live(grant) {
            return Err("desk_not_running".into());
        }
        let thread = self.desk_grant_thread(grant).ok_or("desk_not_running")?;
        Ok((
            crate::desk::desk_context(self.node.as_str()),
            crate::delivery::Actor::desk_thread(thread, self.node.as_str()),
        ))
    }

    fn order(&self, order: Order) {
        if let Some(worker) = &self.desk.worker {
            let _ = worker.orders.send(order);
        }
    }

    /// What refuses a message to Hide Bot, a post or a reply: its size, a
    /// file's path holding the quote a prompt wraps it in
    /// (`desk_start_turn`), or its mentions.
    fn desk_message_refusal(
        text: &str,
        files: &[DeskAttachment],
        mentions: &[DeskMention],
    ) -> Option<&'static str> {
        if (text.is_empty() && files.is_empty()) || text.len() > MAX_MESSAGE_BYTES {
            return Some("message_size");
        }
        if files.iter().any(|file| file.path.contains('"')) {
            return Some("attachments");
        }
        Self::desk_mentions_refusal(mentions)
    }

    /// Why a message's chips are refused: too many, or one past its size.
    pub(super) fn desk_mentions_refusal(mentions: &[DeskMention]) -> Option<&'static str> {
        if mentions.len() > MAX_MENTIONS
            || mentions.iter().any(|mention| {
                mention.id.is_empty()
                    || mention.id.len() > MAX_MENTION_BYTES
                    || mention.name.len() > MAX_MENTION_BYTES
            })
        {
            return Some("mentions");
        }
        None
    }

    /// A post (D-02): a new thread whose first message waits for its seat,
    /// on the agent, model and effort the box chose; refused with nothing
    /// made, so the box keeps its words and files.
    fn desk_thread_post(
        &mut self,
        bot: Option<&str>,
        text: &str,
        mentions: Vec<DeskMention>,
        files: Vec<DeskAttachment>,
        intent: Option<String>,
        from: PostFrom<'_>,
    ) -> Result<u64, &'static str> {
        let PostFrom {
            initial,
            opener,
            surface,
            source,
            context,
            pick,
            spoken,
            lead,
            named,
        } = from;
        let bot = self.desk.bots.live(bot)?.id.clone();
        // A person's `@` of another bot in the room makes that bot the new
        // thread's lead, on its own agent (PRD bot-to-bot-talk 3).
        let lead = match lead {
            Some(lead) => Some(self.desk_callable(&lead)?).filter(|lead| *lead != bot),
            None => None,
        };
        // The room and hotkey windows can supply what the first message
        // showed. Other sources use the bot's settings and leave the
        // box's pick alone (review S3).
        let room_pick =
            source == Some(crate::model::DeskThreadSource::Conversation) && pick.is_some();
        let selection = match (source, pick, &lead) {
            (_, _, Some(lead)) => self.desk_post_selection(lead, None),
            (Some(_), Some(pick), None) => pick,
            (Some(_), None, None) => self.desk_post_selection(&bot, None),
            (None, _, None) => self.desk_box_selection(&bot),
        };
        let thread = self.desk_thread_from_post(Post {
            initial,
            bot: &bot,
            lead: lead.as_deref(),
            named,
            text,
            mentions,
            files,
            intent,
            selection,
            opener,
            to_agent: context.map(|context| with_context(text, context)),
            source,
            surface,
            spoken,
        })?;
        // The box's pick was for this post alone: the next one starts from
        // the bot's own agent, model and effort again (D-10, B8).
        if (source.is_none() || room_pick) && lead.is_none() {
            self.desk_selection_reset(&bot);
        }
        Ok(thread)
    }

    /// The post that makes an automation's thread in bot `bot`'s room on
    /// its first run (PRD bot-automation D-01, B8, B10; round-3): the
    /// operator's own post path, on the agent, model and effort the
    /// automation picked or else the bot's own settings, never the room's
    /// box; the visible post is the task as written, and the project and
    /// Hide's lines for the bot reach its agent alone (`to_agent`). A post
    /// of the same `intent`, after a restart too, answers the thread it
    /// made. Refused with nothing made: `desk_off` while Hide Bot is off,
    /// `desk_bot_unknown` for a bot that is gone, `desk_agent_missing` for
    /// an agent the bot cannot run, else the post's own refusal.
    pub(super) fn desk_automation_post(
        &mut self,
        post: AutomationPost,
    ) -> Result<u64, &'static str> {
        if self.desk_posts() != DeskPosts::On {
            return Err("desk_off");
        }
        if let Some(made) = self.desk.threads.by_intent(&post.intent, None) {
            return Ok(made);
        }
        let (bot, selection) = self.desk_automation_runner(&post)?;
        let thread = self.desk_thread_from_post(Post {
            bot: &bot,
            lead: None,
            named: Vec::new(),
            // The thread starts from the reply holding the automation's
            // card, else in no message: no run is posted up front in the
            // bot's conversation (round-3 decision 13).
            initial: post.origin.map(|start| {
                Box::new(crate::desk::Initial {
                    start: Some(start),
                    carried: None,
                })
            }),
            text: &post.task,
            mentions: post.project.into_iter().collect(),
            files: Vec::new(),
            intent: Some(post.intent),
            selection,
            opener: post.opener,
            to_agent: Some(post.to_agent),
            source: None,
            surface: None,
            spoken: false,
        })?;
        // As a window's post does: the room shows it and its seat line moves.
        self.desk_changed();
        Ok(thread)
    }

    /// The bot automation `post` writes to and the agent and profile its
    /// run takes (`desk_post_selection`): refused `desk_bot_unknown` for a
    /// bot that is gone and `desk_agent_missing` for an agent the machine
    /// cannot run, a person's to fix; a message waits in the seat line while
    /// its agent is still read or set up.
    pub(in crate::runtime) fn desk_automation_runner(
        &self,
        post: &AutomationPost,
    ) -> Result<(String, crate::model::DeskSelection), &'static str> {
        let bot = self.desk.bots.live(Some(post.bot.as_str()))?.id.clone();
        let selection = self.desk_post_selection(&bot, post.selection.clone());
        let agent = selection.agent.ok_or("desk_agent_missing")?;
        if !matches!(
            self.desk_agent_state(agent),
            DeskAgentState::Ready
                | DeskAgentState::Checking
                | DeskAgentState::NotFetched
                | DeskAgentState::Preparing
        ) {
            return Err("desk_agent_missing");
        }
        Ok((bot, selection))
    }

    /// The agent a post to `bot` takes: `picked`, else the bot's own, else
    /// what its room's box has chosen, as the operator's own post there
    /// would take; the one answer for an automation's post and for what its
    /// card and 개요 row show (`automation_bot_agent`).
    pub(in crate::runtime) fn desk_post_selection(
        &self,
        bot: &str,
        picked: Option<crate::model::DeskSelection>,
    ) -> crate::model::DeskSelection {
        if let Some(picked) = picked {
            return picked;
        }
        let own = self.desk_bot_own(bot);
        if own.agent.is_some() {
            own
        } else {
            self.desk_box_selection(bot)
        }
    }

    /// Whether Hide Bot takes posts on this machine, the one answer every
    /// automation post reads (ADR 0031): off in Settings › Bots, on with its
    /// worker not started yet (a launch, or a start that failed), or on and
    /// taking posts.
    pub(in crate::runtime) fn desk_posts(&self) -> DeskPosts {
        match (
            self.desk.stored.settings.enabled,
            self.desk.worker.is_some(),
        ) {
            (false, _) => DeskPosts::Off,
            (true, false) => DeskPosts::Waking,
            (true, true) => DeskPosts::On,
        }
    }

    /// Whether thread `number`'s file and the index that lists it are on
    /// disk, as a restart would read them; always with no store (a test's).
    pub(in crate::runtime) fn desk_post_on_disk(&self, number: u64) -> bool {
        self.desk.threads.saved(number)
    }

    /// Thread `number`'s state now, none when no shown thread has it.
    pub(in crate::runtime) fn desk_thread_state_of(
        &self,
        number: u64,
    ) -> Option<crate::model::DeskThreadState> {
        self.desk.thread_states.get(&number).copied()
    }

    /// Moves whenever a thread's state does.
    pub(in crate::runtime) fn desk_thread_states_rev(&self) -> u64 {
        self.desk.thread_states_rev
    }

    /// A new thread in `post.bot`'s room whose first message waits for its
    /// seat, the one place a thread is made from a post.
    fn desk_thread_from_post(&mut self, post: Post<'_>) -> Result<u64, &'static str> {
        let Post {
            initial,
            bot,
            lead,
            named: hands_to,
            text,
            mentions,
            files,
            intent,
            selection,
            opener,
            to_agent,
            source,
            surface,
            spoken,
        } = post;
        if self.desk.threads.unreadable() {
            return Err("desk_threads_unreadable");
        }
        if let Some(code) = Self::desk_message_refusal(text, &files, &mentions) {
            return Err(code);
        }
        let centre = source == Some(crate::model::DeskThreadSource::Conversation);
        // A bot of another device runs the thread there, on its own agent:
        // no agent of this machine is asked (PRD bot-other-device).
        let away = lead.filter(|lead| crate::desk::thread_store::away::is_away(lead));
        let agent = match away {
            Some(_) => None,
            None => Some(selection.agent.ok_or("no_agent")?),
        };
        let selection = away.map_or(selection, |_| crate::model::DeskSelection::default());
        let stopped = match agent {
            Some(agent) => self.desk_message_agent(
                agent,
                selection.profile.as_deref(),
                centre,
                opener.automation().is_some(),
            )?,
            None => None,
        };
        // A command Hide Bot keeps from this agent never goes (B32).
        if agent.is_some_and(|agent| {
            hide_desk::commands::kind(agent, self.agent_commands_of(agent), text)
                == hide_desk::commands::Kind::LeftOut
        }) {
            return Err("desk_command_left_out");
        }
        if !centre {
            self.desk
                .threads
                .admit_post(matches!(opener, crate::model::DeskThreadOpener::Bot { .. }))?;
        }
        let at_ms = crate::links::now_ms();
        // The default bot's threads name none, so an older Hide reads them
        // as its own (B30).
        let named_bot = (bot != DEFAULT_BOT).then(|| bot.to_owned());
        let mut body = ThreadBody {
            number: 0,
            bot: named_bot.clone(),
            head: ThreadHead {
                item: 0,
                text: text.to_owned(),
                mentions: mentions.clone(),
                attachments: files.clone(),
                at_ms,
            },
            conversation: Conversation::default(),
            queued: Vec::new(),
            settled_ask: 0,
            heard: Vec::new(),
            turn: None,
            given: Default::default(),
        };
        let id = body.conversation.next_id();
        let named = if centre {
            body.head.text.clear();
            body.head.mentions.clear();
            body.head.attachments.clear();
            self.desk_bot_name(bot).ok_or("desk_bot_unknown")?
        } else {
            body.head.item = id;
            crate::desk::named_text(text, &mentions)
        };
        if !centre && let Some(sink) = self.product_analytics.clone() {
            let event = crate::product_analytics::Event::DeskThreadStarted {
                bot: self.desk_bot_kind(named_bot.as_deref()),
                opener: crate::product_analytics::ThreadOpener::of(&opener),
                surface,
            };
            self.desk
                .threads
                .after_next_index(Box::new(move || sink.capture(event)));
        }
        let profile_name = selection
            .profile
            .as_deref()
            .and_then(|id| Some(self.desk_profile_name(agent?, id)));
        let mut line = ThreadLine {
            bot: named_bot,
            intent,
            // The head message is the source of its author and its number;
            // the line holds the index's copy of both, so a listing and a
            // post sent again read no body (D-29).
            opener: opener.clone(),
            source,
            stopped,
            operator_at_ms: opener.is_plain_operator().then_some(at_ms),
            head_item: Some(id),
            model: selection.model,
            effort: selection.effort,
            profile: selection.profile,
            profile_name,
            lead: lead.filter(|lead| *lead != bot).map(str::to_owned),
            ..ThreadLine::new(at_ms, agent, &named, &files)
        };
        // The thread belongs to the project its bot works in as it starts,
        // and keeps it whatever the bot's settings say later (operator
        // decision 2026-12-04); a thread another bot leads, that bot's.
        if away.is_none()
            && let Some(workspace) = self.desk_bot_working(line.seat_bot())
        {
            // A new line records nothing yet, so nothing need make room.
            line.record_project(
                crate::desk::thread_store::ThreadProject {
                    id: workspace.id.clone(),
                    label: workspace.label.clone(),
                },
                |_| false,
            );
        }
        // The first post's author is the head message's, written here from
        // the one `opener` that the line's `opener` above copies for the
        // index, so the two never differ (D-29).
        if away.is_some() {
            // It waits for no seat here: it stands in the conversation from
            // now, as a call placed when it was made does.
            body.conversation.push(DeskItem::User {
                id,
                text: text.to_owned(),
                at_ms,
                mentions,
                attachments: files,
                author: opener,
                intent: None,
                spoken,
                call: None,
            });
        } else {
            body.queued.push(DeskQueuedMessage {
                id,
                text: text.to_owned(),
                at_ms,
                mentions,
                attachments: files,
                once: false,
                to_agent,
                author: opener,
                // A post's key is its thread's line's (`ThreadLine::intent`).
                intent: None,
                hotkey: None,
                turn: None,
                spoken,
                call: None,
                placed: false,
                handing: false,
            });
        }
        if centre {
            line.number = conversation::number(line.bot.as_deref())?;
        }
        if let Some(initial) = initial {
            self.desk_place_post(&mut line, &mut body, *initial, !hands_to.is_empty())?;
        }
        let thread = self.desk.threads.create(line, body);
        if !hands_to.is_empty() {
            self.desk_talk_hands_out(thread, id, hands_to);
        }
        if let Some(away) = away {
            self.desk_away_join(thread, away)?;
            self.desk_away_hand(thread, away, id)?;
        }
        if let Some(agent) = agent {
            self.desk_fetch_adapter(thread, agent);
        }
        self.desk_threads_sweep();
        self.drop_left_thread_desks();
        Ok(thread)
    }

    /// Whether a message to an agent in `state` is taken: one ready, or one
    /// whose adapter it fetches (PRD external-connections B44), the message
    /// waiting in its seat line meanwhile, after a failed fetch too.
    fn desk_takes_message(state: DeskAgentState) -> bool {
        matches!(
            state,
            DeskAgentState::Ready
                | DeskAgentState::NotFetched
                | DeskAgentState::Preparing
                | DeskAgentState::InstallFailed
                | DeskAgentState::NodeMissing
        )
    }

    /// A message in thread `thread` waits for `agent`'s adapter: it fetches
    /// one not in place, or one whose last fetch failed, and says so in the
    /// thread, where the fetch's end is said too (B44). Nothing for an agent
    /// ready or already fetching.
    fn desk_fetch_adapter(&mut self, thread: u64, agent: AdapterId) {
        self.desk_fetch_for(agent, Some(thread));
    }

    fn desk_fetch_for(&mut self, agent: AdapterId, thread: Option<u64>) {
        if !matches!(
            self.desk_agent_state(agent),
            DeskAgentState::NotFetched
                | DeskAgentState::InstallFailed
                | DeskAgentState::NodeMissing
        ) {
            return;
        }
        self.desk
            .agents
            .insert(agent, (DeskAgentState::Preparing, None));
        if let Some(thread) = thread {
            self.push_preparing(thread, agent);
        }
        self.order(Order::Install {
            adapter: agent,
            asked: false,
        });
    }

    /// Thread `thread` says that `agent`'s adapter is on its way, unless it
    /// says so already: a fetch an end of Hide cut goes on in the line it
    /// had. A line stands until an item after it answers it, as the window
    /// draws it (`noticeSettled`).
    fn push_preparing(&mut self, thread: u64, agent: AdapterId) {
        let Some(body) = self.desk.threads.body(thread) else {
            return;
        };
        let last = body.conversation.items.iter().rev().find(|item| {
            matches!(
                item,
                DeskItem::User { .. }
                    | DeskItem::Reply { .. }
                    | DeskItem::Notice { .. }
                    | DeskItem::Ask { lost: Some(_), .. }
            )
        });
        let said = matches!(
            last,
            Some(DeskItem::Notice { notice: DeskNotice::Preparing, agent: said, .. })
                if *said == Some(agent)
        );
        if !said {
            self.push_notice(thread, DeskNotice::Preparing, Some(agent), None);
        }
    }

    /// A reply in thread `thread`: it goes now when nothing stands before
    /// it, else it waits its turn with its files (letter-47148). A line
    /// stopped with ■ holds nothing back while no reply is being written:
    /// the message goes, and the stopped ones stay (PRD desk-queue D-09).
    /// A reply to a thread held by its process or sign-in frees it.
    fn desk_thread_reply(
        &mut self,
        thread: u64,
        text: &str,
        mentions: Vec<DeskMention>,
        files: Vec<DeskAttachment>,
        again: Option<u64>,
        answering: Answering,
    ) -> Result<u64, &'static str> {
        let Answering {
            ask,
            way,
            surface,
            author,
            intent,
            context,
            pick,
            spoken,
            call: called,
            prompt,
            placed,
        } = answering;
        let selected = self.desk.stored.selection.agent;
        let Some((line, body)) = self.desk.threads.parts_mut(thread) else {
            return Err("thread_not_found");
        };
        if let Some(card) = ask
            && line.waiting_ask(card).is_none()
        {
            return Err("desk_ask_not_waiting");
        }
        let files = match again {
            Some(again) if files.is_empty() => body.conversation.attachments_of(again),
            _ => files,
        };
        if let Some(code) = Self::desk_message_refusal(text, &files, &mentions) {
            return Err(code);
        }
        let picked = pick.clone();
        // Thread 1 moved from a `desk.json` that named no agent takes the
        // box's on its first reply once the reply is admitted, and keeps it.
        let (agent, profile) = match pick.and_then(|pick| Some((pick.agent?, pick.profile))) {
            Some((agent, profile)) => (agent, profiles::kept(profile)),
            // An agent chosen for the thread takes its next message
            // (mission-163 switch).
            None => {
                let (agent, profile) = line.runs_next();
                (
                    agent.or(selected).ok_or("no_agent")?,
                    profile.map(str::to_owned),
                )
            }
        };
        let stopped = self.desk_message_agent(agent, profile.as_deref(), true, false)?;
        // A call or a handover is the core's words, never a command.
        let kind = if prompt.is_some() || placed.is_some() {
            hide_desk::commands::Kind::Message
        } else {
            hide_desk::commands::kind(agent, self.agent_commands_of(agent), text)
        };
        // A new topic asked for in a turn an end of Hide cut begins with the
        // operator's next words, which are none in that turn's place.
        if ask.is_none() && prompt.is_none() && author.is_operator() {
            let line = self.desk.threads.line(thread);
            if line.is_some_and(|line| line.cut_turn().is_some()) {
                self.desk_place_due_topic(thread);
            }
        }
        // A reply pressed on the question card is its answer whatever its
        // words, folded or not; one from the box answers the waiting
        // question only when it is words, so an agent's command still runs
        // as one (B18), and never one the operator folded, which they put
        // away rather than answer: that message goes as it is.
        // Words typed in a main box may be about anything the bot does, so
        // only its bot can tell whether they answer what stands over the
        // box, and which (`desk_with_checks`). While Hide asks about a turn
        // it cut the bot reads nothing, so the operator's next words go in
        // that turn's place, in a main box and over a folded card alike.
        let of_cut = |line: &ThreadLine| {
            let mut asks = line.waiting_asks();
            let cut = asks.find(|ask| cut::asks_of_cut(ask) && self.desk_still_cut(line, ask))?;
            author.is_operator().then_some(cut.item)
        };
        let answered = match ask {
            _ if prompt.is_some() => None,
            Some(card) => Some(card),
            None if kind != hide_desk::commands::Kind::Message => None,
            None => self.desk.threads.line(thread).and_then(|line| {
                let own = line.open_ask().filter(|_| !line.is_conversation());
                own.map(|own| own.item).or_else(|| of_cut(line))
            }),
        };
        // Hide's own question about lost work, whose answer is no message of
        // the line: a full one never refuses it.
        let lost = answered.is_some_and(|card| {
            let line = self.desk.threads.line(thread);
            line.and_then(|line| line.waiting_ask(card))
                .is_some_and(|ask| ask.lost.is_some())
        });
        let left_out = answered.is_none() && kind == hide_desk::commands::Kind::LeftOut;
        // In the room, a command its agent listed that starts the session
        // over never goes: the room starts over with `새 주제로 시작`, which
        // carry and the summary read (mission-163, G5). Anywhere else it goes
        // as any command does.
        let restart = answered.is_none() && self.desk_room_restart(thread, agent, text);
        let Some((line, body)) = self.desk.threads.parts_mut(thread) else {
            return Err("thread_not_found");
        };
        // A reply to a stopped line goes ahead of it, alone, and the rest
        // stay stopped (PRD desk-queue B16).
        let once = line.paused;
        if !left_out && !restart && !lost && !body.reply_room(line) {
            return Err("desk_queued_full");
        }
        // The operator's words were judged as they came in
        // (`desk_result_follows`). Another's that answer nothing it asks, to
        // a thread at rest whose reply went back, begin work of its own,
        // which stays there.
        let own = line.reporting
            && !author.is_operator()
            && self
                .desk_result_went(thread)
                .is_some_and(|facts| answered.is_none() && !facts.asks);
        let Some((line, body)) = self.desk.threads.parts_mut(thread) else {
            return Err("thread_not_found");
        };
        if own {
            line.reporting = false;
        }
        if author.is_plain_operator() {
            line.operator_at_ms = Some(crate::links::now_ms());
        }
        // Thread 1 moved with no agent takes the one it was admitted on; a
        // hotkey message's pick moves its thread only at its own turn
        // (`desk_hotkey_switch`).
        line.agent.get_or_insert(agent);
        // A hotkey message that picks another agent or profile, first in a
        // line its old account's sign-in refusal holds, is that choice's turn
        // now: the old account's refusal holds only its own agent's messages
        // (mission-163, with-hide/hide#4085 review m3).
        if let Some(pick) = picked.filter(|pick| pick.agent.is_some())
            && line.stopped == Some(ThreadStopped::SignIn)
            && line.switch.is_none()
            && (line.agent != pick.agent || line.profile != profiles::kept(pick.profile.clone()))
        {
            let pick = crate::model::DeskSelection {
                profile: profiles::kept(pick.profile.clone()),
                ..pick
            };
            conversation::go_on_with(line, body, pick);
        }
        // A reply can release a process stop, but words alone cannot
        // prove that the account signed in again. A hold of the agent
        // chosen for the next turn is that agent's, never the line's: the
        // message waits, and a refusal there drops the choice
        // (`desk_switch_failed`, mission-163 review S3).
        if line.switch.is_none()
            && (stopped.is_some() || line.held() && line.stopped != Some(ThreadStopped::SignIn))
        {
            line.stopped = stopped;
        }
        // A command Hide Bot keeps from this agent never goes: the message
        // stays in the conversation with the notice that says so.
        if left_out {
            let id = body.conversation.next_id();
            body.conversation.push(DeskItem::User {
                id,
                text: text.to_owned(),
                at_ms: crate::links::now_ms(),
                mentions,
                attachments: files,
                author,
                intent,
                spoken,
                call: None,
            });
            self.push_notice(thread, DeskNotice::CommandLeftOut, Some(agent), None);
            return Ok(id);
        }
        if restart {
            let id = body.conversation.next_id();
            body.conversation.push(DeskItem::User {
                id,
                text: text.to_owned(),
                at_ms: crate::links::now_ms(),
                mentions,
                attachments: files,
                author,
                intent,
                spoken,
                call: None,
            });
            self.push_notice(thread, DeskNotice::RestartInRoom, Some(agent), None);
            return Ok(id);
        }
        // It waits in its thread's line; `desk_dispatch`, the one place a
        // turn starts, sends it as soon as nothing stands before it.
        let id = placed.unwrap_or_else(|| body.conversation.next_id());
        // An automation's call answered with one of its own two answers is
        // Hide's to act on: the answer stands in the conversation and no
        // agent wakes (round-3 불러 주기).
        let call = answered.and_then(|card| self.desk_call_answer(thread, card, text));
        // A question another bot asked here goes back to it, answered (PRD
        // bot-to-bot-talk 4): its guest, or the room's bot that called.
        let asker = answered
            .and_then(|card| {
                self.desk
                    .threads
                    .line(thread)?
                    .waiting_ask(card)?
                    .by
                    .clone()
            })
            // Hide's own about a turn it cut is of the thread's own bot.
            .or_else(|| {
                let line = self.desk.threads.line(thread).filter(|_| lost)?;
                Some(self.desk.bots.owner(line.seat_bot()).to_owned())
            })
            .filter(|by| {
                self.desk.bots.live(Some(by)).is_ok()
                    || crate::desk::thread_store::away::is_away(by)
            });
        let to_agent = answered.and_then(|card| {
            self.desk_answer_ask(
                thread,
                text,
                id,
                (card, way, ask.is_some()),
                surface,
                author.clone(),
            )
        });
        if let Some((called, (automation, again))) = answered.zip(call) {
            let Some(body) = self.desk.threads.body_mut(thread) else {
                return Err("thread_not_found");
            };
            body.conversation.push(DeskItem::User {
                id,
                text: text.to_owned(),
                at_ms: crate::links::now_ms(),
                mentions,
                attachments: files,
                author,
                intent,
                spoken,
                call: None,
            });
            self.desk.threads.changed(thread);
            self.automation_call_answered(&automation, called, again);
            return Ok(id);
        }
        if let Some(asker) = asker {
            let Some(body) = self.desk.threads.body_mut(thread) else {
                return Err("thread_not_found");
            };
            body.conversation.push(DeskItem::User {
                id,
                text: text.to_owned(),
                at_ms: crate::links::now_ms(),
                mentions,
                attachments: files,
                author,
                intent,
                spoken,
                call: None,
            });
            self.desk.threads.changed(thread);
            self.desk_talk_answered(thread, &asker, id)?;
            // Where the words that go in a cut turn's place were asked.
            if let Some(context) = context.filter(|_| lost)
                && let Some(body) = self.desk.threads.body_mut(thread)
                && let Some(next) = body.queued.iter_mut().find(|one| one.id == id)
            {
                let words = next.to_agent.as_deref().unwrap_or(text);
                next.to_agent = Some(with_context(words, &context));
                self.desk.threads.changed(thread);
            }
            return Ok(id);
        }
        // A call or a handover reaches its agent as the core words it.
        let to_agent = prompt.or(to_agent);
        // Where it was asked reaches the agent after what it reads of the
        // words, an answer's question included (mission-156).
        let to_agent = match context {
            Some(context) => Some(with_context(to_agent.as_deref().unwrap_or(text), &context)),
            None => to_agent,
        };
        let Some(body) = self.desk.threads.body_mut(thread) else {
            return Err("thread_not_found");
        };
        body.queued.push(DeskQueuedMessage {
            id,
            text: text.to_owned(),
            at_ms: crate::links::now_ms(),
            mentions,
            attachments: files,
            once,
            to_agent,
            author,
            intent,
            hotkey: None,
            turn: None,
            spoken,
            call: called,
            placed: placed.is_some(),
            handing: false,
        });
        self.desk.threads.changed(thread);
        self.desk_fetch_adapter(thread, agent);
        Ok(id)
    }

    /// A tag no turn has taken.
    fn desk_next_tag(&self) -> u64 {
        self.desk
            .tags
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst)
            + 1
    }

    fn desk_turn_tag(&self, seat: usize) -> Option<u64> {
        self.desk
            .seats
            .get(seat)
            .and_then(|seat| seat.turn.as_ref())
            .map(|turn| turn.tag)
    }

    /// Whether `text` in thread `thread` is a command `agent` listed that
    /// starts its session over, which only the room keeps (mission-163,
    /// G5): admission and the reply itself read this one rule.
    pub(super) fn desk_room_restart(&self, thread: u64, agent: AdapterId, text: &str) -> bool {
        self.desk
            .threads
            .line(thread)
            .is_some_and(|line| line.source == Some(crate::model::DeskThreadSource::Conversation))
            && hide_desk::commands::restarts(
                &self.desk_restarts(agent),
                self.agent_commands_of(agent),
                text,
            )
    }

    /// The commands `agent`'s definition names as starting its session over
    /// (`[desk] restart`).
    fn desk_restarts(&self, agent: AdapterId) -> Vec<String> {
        #[cfg(test)]
        if let Some(restarts) = &self.desk.restarts {
            return restarts.clone();
        }
        agent.restarts()
    }

    /// The turn under way in `seat` ends as `outcome` says: requests the
    /// agent made in it end with it.
    fn desk_close_turn(&mut self, seat: usize, outcome: TurnOutcome) {
        self.close_approvals(seat);
        let ended = self
            .desk
            .seats
            .get(seat)
            .and_then(|seat| seat.turn.as_ref())
            .map(|turn| turn.thread);
        // A turn the agent started on its own told it nothing of Hide's.
        let own = self
            .desk
            .seats
            .get(seat)
            .and_then(|seat| seat.turn.as_ref())
            .is_some_and(|turn| turn.own);
        // An agent that answers a stop with an error failed at nothing the
        // person asked for: a turn ■ was pressed on ended as stopped.
        let outcome = match outcome {
            TurnOutcome::Failed(_) | TurnOutcome::Limited(..)
                if self
                    .desk
                    .seats
                    .get(seat)
                    .and_then(|seat| seat.turn.as_ref())
                    .is_some_and(|turn| turn.stopping) =>
            {
                TurnOutcome::Cancelled
            }
            TurnOutcome::Silent if self.desk_left_unanswered(seat) => TurnOutcome::Failed(None),
            TurnOutcome::Silent => TurnOutcome::Done,
            outcome => outcome,
        };
        if matches!(outcome, TurnOutcome::Done) && !own {
            self.desk_session_told(seat);
        }
        match outcome {
            TurnOutcome::Done | TurnOutcome::Silent => {
                // A message the agent answered went through its sign-in; a
                // command may be answered by the adapter alone.
                let answered = self.desk.seats.get(seat).and_then(|seat| {
                    seat.turn
                        .as_ref()
                        .filter(|turn| turn.kind == hide_desk::commands::Kind::Message && !turn.own)
                        .map(|turn| (turn.agent, seat.profile.clone()))
                });
                let thread = self
                    .desk
                    .seats
                    .get(seat)
                    .and_then(|s| s.turn.as_ref())
                    .map(|turn| turn.thread);
                self.finish_turn(seat, DeskReplyState::Done, None);
                if let Some(thread) = thread {
                    self.desk_failure_over(thread);
                    // A new topic asked for in this turn stands first: the
                    // summary never covers the topic it closed.
                    self.desk_place_due_topic(thread);
                    self.desk_summarize_room(thread);
                }
                if let Some((agent, profile)) = answered {
                    self.desk_signed_in(agent, profile.as_deref());
                }
            }
            TurnOutcome::Cancelled => {
                self.finish_turn(seat, DeskReplyState::Stopped, Some(SessionEnd::Interrupted));
            }
            TurnOutcome::Ended => {
                self.finish_turn(seat, DeskReplyState::Stopped, Some(SessionEnd::Exited));
            }
            TurnOutcome::Failed(reason) => self.desk_turn_failed(seat, reason, None),
            TurnOutcome::Limited(reason, limit) => {
                self.desk_turn_failed(seat, reason, Some(limit));
            }
        }
        // However the turn ended, the divider asked for in it stands after
        // it and before the messages that wait (mission-163).
        if let Some(thread) = ended {
            self.desk_place_due_topic(thread);
        }
    }

    /// Thread `thread`'s agent ended a turn done, one it started on its own
    /// after a failed one included: it answers again, and has read whatever
    /// the failed turn was given.
    fn desk_failure_over(&mut self, thread: u64) {
        if let Some(line) = self.desk.threads.line_mut(thread)
            && line.stopped == Some(ThreadStopped::Failed)
        {
            line.stopped = None;
            self.desk.threads.line_changed(thread);
        }
    }

    /// The turn of `seat` failed, `reason` the agent's own line of why, with
    /// `limit` when its account has no usage left. Its notice says so; the
    /// reply draws no end line.
    fn desk_turn_failed(
        &mut self,
        seat: usize,
        reason: Option<String>,
        limit: Option<limit::Limit>,
    ) {
        let held = self.desk.seats.get(seat);
        let Some((thread, agent)) = held
            .and_then(|seat| seat.turn.as_ref())
            .map(|turn| (turn.thread, turn.agent))
        else {
            return;
        };
        let profile = held.and_then(|seat| seat.profile.clone());
        let limit = limit.map(|told| {
            // The usage Hide reads of that account names the time where the
            // agent's refusal does not.
            let read = || {
                let now_s = crate::links::now_ms() / 1000;
                let kind = agent.catalog()?.engine_kind;
                let usage = &self.snapshot.usage;
                let opens = usage.exhausted_until(kind, profile.as_deref(), now_s)?;
                Some(opens.saturating_mul(1000))
            };
            let opens_at_unix_ms = match told.rolling_hours {
                Some(_) => None,
                None => told.opens_at_unix_ms.or_else(read),
            };
            let timed = opens_at_unix_ms.is_some() || told.rolling_hours.is_some();
            DeskLimit {
                agent,
                opens_at_unix_ms,
                rolling_hours: told.rolling_hours,
                said: reason.clone().filter(|_| !timed),
                fixed: false,
            }
        });
        self.finish_turn(seat, DeskReplyState::Stopped, None);
        self.desk_asked_failed(thread, reason.as_deref());
        // A guest's seat is on no list: its stop stands in the thread it takes
        // part in, as its card does.
        let shown = self.desk_card_thread(thread);
        self.push_notice(shown, DeskNotice::TurnFailed, Some(agent), reason);
        if let Some(line) = self.desk.threads.line_mut(thread) {
            line.stopped = Some(ThreadStopped::Failed);
            line.limit.clone_from(&limit);
        }
        if let Some(body) = self.desk.threads.body_mut(shown)
            && let Some(DeskItem::Notice { limit: said, .. }) = body.conversation.items.last_mut()
        {
            *said = limit;
        }
        self.desk.threads.changed(thread);
    }

    /// Whether the turn of `seat`, which its agent ended without a word, left
    /// the operator's own message, or the task a bot opened its thread with,
    /// with nothing: it did nothing but think. An agent whose connector hides
    /// a failure ends so (Pi's, with a refused key), and it is no answer,
    /// while one that acted and said nothing did its work, which a retry
    /// would repeat. A turn any other message or none began (an automation's
    /// run, a session's notice, a result) may end in silence, and one after a
    /// card the operator refused is told of it next.
    fn desk_left_unanswered(&self, seat: usize) -> bool {
        let Some(held) = self.desk.seats.get(seat) else {
            return false;
        };
        let Some(turn) = held.turn.as_ref() else {
            return false;
        };
        if turn.cut
            || turn.acted()
            || turn.kind != hide_desk::commands::Kind::Message
            || held.refusal.is_some()
        {
            return false;
        }
        let Some(body) = self.desk.threads.body(turn.thread) else {
            return false;
        };
        let said = |id: u64| {
            // A thread's first message is its head.
            if body.head.item == id {
                let line = self.desk.threads.line(turn.thread);
                return line.is_some_and(|line| {
                    matches!(
                        line.opener,
                        DeskThreadOpener::Operator { .. } | DeskThreadOpener::Bot { .. }
                    )
                });
            }
            body.conversation.items.iter().any(|item| {
                matches!(item, DeskItem::User { id: one, author, .. }
                    if *one == id && author.is_operator())
            })
        };
        let delivered = turn.delivered.iter().map(|one| one.message);
        turn.message.into_iter().chain(delivered).any(said)
    }

    /// The message of the turn under way in `seat`, which the agent never
    /// took (its sign-in), and those the turn was given while it ran go back
    /// first in their thread's line and out of the conversation, words, chips
    /// and files together, so nothing is lost to a refused start and nothing
    /// comes back to the composer; they may make the line longer than its
    /// cap, since the cap only refuses what the operator sends.
    fn desk_requeue_untaken(&mut self, seat: usize) {
        // Words ■ handed a box are the person's to send again: in the line
        // too, they would go twice.
        if self
            .desk
            .seats
            .get(seat)
            .and_then(|seat| seat.turn.as_ref())
            .is_some_and(|turn| self.desk_given_back(turn))
        {
            return;
        }
        let Some(turn) = self
            .desk
            .seats
            .get(seat)
            .and_then(|seat| seat.turn.as_ref())
        else {
            return;
        };
        let thread = turn.thread;
        let began = turn.message;
        // A message that stands in the conversation already, a bot's call or
        // what Hide tells a bot, goes back as it left the line.
        let placed = turn.kept.message.clone().filter(|kept| kept.placed);
        let first = began.map(|message| {
            let kept = turn.kept.message.as_ref();
            (
                message,
                kept.and_then(|kept| kept.turn),
                kept.and_then(|kept| kept.to_agent.clone()),
                kept.and_then(|kept| kept.hotkey.clone()),
            )
        });
        let messages: Vec<_> = first
            .into_iter()
            .chain(
                turn.delivered
                    .iter()
                    .map(|one| (one.message, None, one.to_agent.clone(), None)),
            )
            .collect();
        let Some((line, body)) = self.desk.threads.parts_mut(thread) else {
            return;
        };
        // A message that went ahead of its stopped line goes back marked so.
        let once = line.paused;
        for (message, order, to_agent, hotkey) in messages.into_iter().rev() {
            if began == Some(message)
                && let Some(placed) = &placed
            {
                line.turn_untaken(message);
                let placed = DeskQueuedMessage {
                    once,
                    ..placed.clone()
                };
                body.queued.insert(0, placed);
                continue;
            }
            let Some(DeskItem::User {
                text,
                at_ms,
                mentions,
                attachments,
                author,
                intent,
                spoken,
                call,
                ..
            }) = body
                .conversation
                .items
                .iter()
                .find(|item| item.id() == message)
                .cloned()
            else {
                continue;
            };
            // The agent never took it, so the turn it began was never a run's.
            if began == Some(message) {
                line.turn_untaken(message);
            }
            // It goes back with its number, as it came.
            body.conversation.remove(message);
            body.queued.insert(
                0,
                DeskQueuedMessage {
                    id: message,
                    text,
                    at_ms,
                    mentions,
                    attachments,
                    once,
                    to_agent,
                    author,
                    intent,
                    hotkey,
                    turn: order,
                    spoken,
                    call,
                    placed: false,
                    handing: false,
                },
            );
        }
    }

    /// The files Hide Bot still has to hand its agent: every thread's
    /// waiting messages', the turns under way's and what `되돌리기` can
    /// still bring back, and every bot's picture. hided's keep of Desk's folder never removes them
    /// (`hided/src/attachments.rs`, `commit_named`).
    pub(crate) fn desk_files_in_use(&self) -> Vec<String> {
        let turns: Vec<(u64, u64)> = self
            .desk
            .seats
            .iter()
            .filter_map(|(_, seat)| seat.turn.as_ref())
            .flat_map(|turn| {
                let delivered = turn.delivered.iter().map(|one| one.message);
                turn.message
                    .into_iter()
                    .chain(delivered)
                    .map(|message| (turn.thread, message))
            })
            .collect();
        let turn_files = turns.iter().filter_map(|(thread, message)| {
            self.desk
                .threads
                .body(*thread)?
                .conversation
                .items
                .iter()
                .find_map(|item| match item {
                    DeskItem::User {
                        id, attachments, ..
                    } if id == message => Some(attachments),
                    _ => None,
                })
        });
        // Once `되돌리기` is no longer offered, its files are let go.
        let now = crate::links::now_ms();
        let cleared = self
            .desk
            .cleared
            .values()
            .filter(|cleared| now < cleared.until)
            .flat_map(|cleared| cleared.messages.iter());
        self.desk
            .threads
            .bodies()
            .flat_map(|body| body.queued.iter())
            .chain(cleared)
            .map(|message| &message.attachments)
            .chain(turn_files)
            .flatten()
            .chain(self.desk_kept_in_use())
            // A bot's face, while it has one (PRD Hide Bot 2 B6).
            .chain(
                self.desk
                    .bots
                    .list
                    .bots
                    .iter()
                    .filter_map(|bot| bot.photo.as_ref()),
            )
            .map(|file| file.path.clone())
            .collect()
    }

    /// `보내기` on a message of a thread's stopped line: it goes alone, as
    /// soon as `desk_dispatch` finds its thread a seat with nothing else
    /// being written; the rest stay stopped (PRD desk-queue B16).
    fn desk_queued_send(&mut self, thread: u64, id: u64) -> bool {
        // Refused while the thread's own turn is under way (B16); a thread
        // another holds the seat for waits for it (review S1).
        if self
            .desk
            .seats
            .of(thread)
            .and_then(|seat| self.desk.seats.get(seat))
            .is_some_and(|seat| seat.turn.is_some())
        {
            return false;
        }
        let Some((line, body)) = self.desk.threads.parts_mut(thread) else {
            return false;
        };
        if !line.paused {
            return false;
        }
        let Some(message) = body
            .queued
            .iter_mut()
            .find(|message| message.id == id && !message.once)
        else {
            return false;
        };
        message.once = true;
        // The operator sends it again knowing it may have gone.
        message.handing = false;
        if line.held() {
            line.stopped = None;
        }
        self.desk.threads.changed(thread);
        true
    }

    /// `▶ 이어 보내기`: the thread's stopped line waits again (B15).
    fn desk_queued_resume(&mut self, thread: u64) -> bool {
        let going = self.desk_handing(thread);
        let Some((line, body)) = self.desk.threads.parts_mut(thread) else {
            return false;
        };
        let resumed = std::mem::take(&mut line.paused);
        if resumed {
            for message in body.queued.iter_mut().filter(|one| Some(one.id) != going) {
                message.handing = false;
            }
            self.desk.threads.changed(thread);
        }
        resumed
    }

    /// `모두 지우기`: every waiting message leaves the thread's line, and
    /// `되돌리기` brings them back for `input_queue::UNDO_MS` (PRD desk-queue
    /// B17).
    fn desk_queued_clear(&mut self, thread: u64) -> bool {
        let going = self.desk_handing(thread);
        let Some((line, body)) = self.desk.threads.parts_mut(thread) else {
            return false;
        };
        if body.queued.is_empty() {
            return false;
        }
        let until = crate::links::now_ms() + crate::input_queue::UNDO_MS;
        let (kept, messages): (Vec<_>, Vec<_>) = std::mem::take(&mut body.queued)
            .into_iter()
            .partition(|message| Some(message.id) == going);
        // One on its way when ■ was pressed still waits as stopped.
        line.paused = !kept.is_empty();
        body.queued = kept;
        self.desk.cleared.insert(
            thread,
            DeskCleared {
                messages,
                until,
                refused: None,
            },
        );
        self.desk.threads.changed(thread);
        true
    }

    /// `되돌리기`: the cleared messages come back first, in their order,
    /// stopped. Refused while the line could not hold them, with nothing
    /// moved: they stay to be put back once there is room, and the screen
    /// says why (B17).
    fn desk_queued_restore(&mut self, thread: u64) -> bool {
        let Some(cleared) = self.desk.cleared.get_mut(&thread) else {
            return false;
        };
        if crate::links::now_ms() >= cleared.until {
            self.desk.cleared.remove(&thread);
            return true;
        }
        let Some((line, body)) = self.desk.threads.parts_mut(thread) else {
            return false;
        };
        if cleared.messages.len() + body.queued.len() > DESK_QUEUED_MAX {
            cleared.refused = Some(crate::input_queue::QueueRefusal::QueueFull);
            return true;
        }
        let Some(cleared) = self.desk.cleared.remove(&thread) else {
            return false;
        };
        let mut queued = cleared.messages;
        queued.append(&mut body.queued);
        body.queued = queued;
        line.paused = true;
        self.desk.threads.changed(thread);
        true
    }

    /// ✕ on a queued message: it leaves the line and never goes. Its files
    /// stay in Desk's folder as a refused send's do, whose cap lets the
    /// oldest go (`hided/src/attachments.rs`, `keep_newest`).
    fn desk_queued_remove(&mut self, thread: u64, id: u64) -> bool {
        let going = self.desk_handing(thread);
        let Some(body) = self.desk.threads.body_mut(thread) else {
            return false;
        };
        // One on its way to the running turn may be the agent's already.
        if going == Some(id) {
            return false;
        }
        let before = body.queued.len();
        body.queued.retain(|message| message.id != id);
        let removed = body.queued.len() != before;
        if removed {
            self.desk.threads.changed(thread);
        }
        removed
    }

    /// Starts a turn of thread `thread` in seat `seat`: `message` and its
    /// files join the conversation as the operator's message, when there is
    /// one, and the agent receives the files' paths before what is sent
    /// (`sent`, else the message's words), each in double quotes, one space
    /// apart: a prompt, not a shell line, so a path reads as the system
    /// spells it. A new turn ends the thread's question; its last reply's
    /// summary stays.
    fn desk_start_turn(
        &mut self,
        seat: usize,
        thread: u64,
        agent: AdapterId,
        message: Option<DeskQueuedMessage>,
        sent: Option<String>,
        mut read: parent::Read,
    ) {
        let attachments = message
            .as_ref()
            .map(|message| message.attachments.clone())
            .unwrap_or_default();
        let sent = sent
            .or_else(|| message.as_ref().map(|message| message.text.clone()))
            .unwrap_or_default();
        let files: Vec<String> = attachments.iter().map(|file| file.path.clone()).collect();
        let kind = hide_desk::commands::kind(agent, self.agent_commands_of(agent), &sent);
        let sent = sent_with_files(kind, sent, &files);
        let node = self.own_node();
        // The agent the operator chose for the thread (mission-163 switch)
        // opens in its own profile, model and effort.
        let switching = self
            .desk
            .threads
            .line(thread)
            .and_then(|line| line.switch.clone())
            .filter(|switch| switch.agent == Some(agent));
        let profile = match &switching {
            Some(switch) => switch.profile.clone(),
            None => self
                .desk
                .threads
                .line(thread)
                .and_then(|line| line.profile.clone()),
        };
        let opening =
            self.desk_opening(&preload::DeskBox::Thread(thread), agent, profile.as_deref());
        // A process in another profile than the thread's is not its: the
        // runner ends it and opens one in the thread's (mission-132). Nor is
        // one that no longer speaks for the thread, whose session a profile
        // switch dropped, whatever profile the thread came back to: it ends
        // here, so every turn runs in a process opened for its thread. One of
        // another agent than the turn's (a switch, mission-163) is not its
        // either: the runner ends it before it opens the new agent's
        // (`Running::serves`), so two never speak for the thread.
        let held = self.desk.seats.get(seat).filter(|seat| {
            seat.host.open
                && seat.thread == Some(thread)
                && seat.profile == profile
                && seat
                    .session
                    .as_ref()
                    .is_none_or(|(running, _)| *running == agent)
        });
        let open = held.is_some_and(|seat| {
            seat.grant
                .is_some_and(|grant| self.desk.threads.speaks(thread, grant))
                && !seat.outdated()
        });
        // The session the prompt goes to; a new one is none yet.
        let session = match held.filter(|_| open) {
            Some(seat) => seat.session.as_ref().map(|(_, id)| id.clone()),
            None => opening.resume.clone(),
        };
        if held.is_some() && !open {
            self.order(Order::Seat(seat, SeatOrder::End));
        }
        // A process opened before a draft knew neither its starting
        // message nor the limit that puts on its recent previews.
        let carried = opening.carried;
        let place = if self.desk.threads.exempt(thread) {
            hide_desk::Place::Conversation
        } else {
            hide_desk::Place::Thread(thread)
        };
        let sent = if place == hide_desk::Place::Conversation
            && kind == hide_desk::commands::Kind::Message
        {
            let said = message
                .as_ref()
                .filter(|one| checks::takes_checks(&one.author, one.to_agent.as_deref()))
                .map(|message| message.id);
            let resumed = open || opening.resume.is_some();
            let sent = self.desk_with_checks(thread, sent, said);
            let (sent, answers) = self.desk_with_answers(thread, sent, resumed, &[]);
            read.results.extend(answers);
            self.desk_with_changes(thread, sent, resumed)
        } else {
            sent
        };
        let sent = if kind == hide_desk::commands::Kind::Message {
            let sent = self.desk_with_unheard(thread, sent, session.is_some(), message.as_ref());
            self.desk_with_taken_back(thread, sent, session.as_deref())
        } else {
            sent
        };
        let Some((line, body)) = self.desk.threads.parts_mut(thread) else {
            return;
        };
        body.conversation.spend_no_result();
        let from = body.conversation.next_id + 1;
        // A message put back in line starts the turn it started before.
        let mut left_line = message.clone();
        if let Some(message) = &mut left_line {
            message
                .turn
                .get_or_insert_with(|| body.conversation.next_turn());
        }
        let now = crate::links::now_ms();
        let sent_at_ms = message
            .as_ref()
            .map_or(now, |message| message.at_ms.min(now));
        let mut talking = None;
        let operator_said = message
            .as_ref()
            .filter(|message| message.author.is_operator())
            .map(|message| message.text.clone());
        let message = message.map(|message| {
            // A message keeps the number it was taken with, which its
            // sender was answered and reads on from (PRD
            // external-connections B10, D-31, letter-58958); words made
            // here (a refusal's) take the next.
            let id = match message.id {
                0 => body.conversation.next_id(),
                id => id,
            };
            talking = talk::Talking::of(&message, id);
            // A bot's call stands in the conversation from when it was made.
            if message.placed {
                return id;
            }
            body.conversation.push(DeskItem::User {
                id,
                text: message.text,
                at_ms: crate::links::now_ms(),
                mentions: message.mentions,
                attachments,
                author: message.author,
                intent: message.intent,
                spoken: message.spoken,
                call: message.call,
            });
            id
        });
        if let (Some(message), Some(id)) = (&mut left_line, message) {
            message.id = id;
        }
        let kept = TurnKept {
            at_ms: now,
            message: left_line,
            command: kind == hide_desk::commands::Kind::Command,
            guide: opening.guide,
            read,
            ..TurnKept::default()
        };
        body.turn = Some(Box::new(kept.clone()));
        // The reply's summary stays on the row while the new turn runs; its
        // question ends with the operator's own words alone (D-11, D-30).
        line.turn_begins(operator_said.as_deref());
        line.line_since_ms = None;
        if line.stopped == Some(ThreadStopped::Failed) {
            line.stopped = None;
        }
        // One that tells of a refusal goes on with what the turn before did.
        line.turn = Some(ThreadTurn {
            message,
            woken: message.is_none() && !kept.read.is_empty(),
            from,
            at_ms: now,
            ..ThreadTurn::default()
        });
        let (resume, retell) = (opening.resume, opening.retell);
        let switching_agent = switching.is_some();
        let (model, effort) = match switching {
            Some(switch) => (switch.model, switch.effort),
            None => (line.model.clone(), line.effort.clone()),
        };
        let tag = self.desk_next_tag();
        self.desk.given_back.remove(&thread);
        let version = self.desk_profile_version(agent, profile.as_deref());
        let Some(held) = self.desk.seats.get_mut(seat) else {
            return;
        };
        held.thread = Some(thread);
        // The runner will discard this preload and open the reply under
        // the turn's tag. A read for either account must not follow the other.
        if (switching_agent || held.profile != profile)
            && let Some(previous) = held.opening.take()
        {
            self.desk.model_reads.unavailable(previous);
        }
        if !open && held.opening.is_none() {
            held.profile_version = version;
        }
        held.profile = profile;
        // A message came: what was opened ahead of it is its thread's
        // ordinary seat from now (mission-132).
        held.preload = None;
        held.turn = Some(Turn {
            anchor: None,
            tag,
            thread,
            agent,
            kept,
            message,
            answer: hide_desk::Answer::default(),
            cut: false,
            started_at_ms: now,
            sent_at_ms,
            first_text_at_ms: None,
            lines: Default::default(),
            now: None,
            waited: Vec::new(),
            kind,
            stopped_first: false,
            prompted: false,
            stopping: false,
            delivered: Vec::new(),
            own: false,
            talking,
        });
        held.host.state = Some(if open {
            DeskHostState::Thinking
        } else {
            DeskHostState::Starting
        });
        held.host.detail = None;
        // Keep the prompt in seat order, including a stop sent right
        // behind it. Only the seat waits for the turn's mark, and the
        // room's receipt with it, on disk.
        let receipt = self.desk.threads.changed_written(thread);
        self.order(Order::Seat(
            seat,
            SeatOrder::Send(Box::new(seat::Send {
                receipt,
                tag,
                prompt: now,
                thread,
                adapter: agent,
                text: sent,
                carried,
                // A pre-opened session may still owe its first handover.
                // Keep the previews selected for this exact starting point.
                recent: opening.recent,
                resume,
                retell,
                model,
                effort,
                profile: opening.request,
                kind,
                place,
                placement: match self.desk.stored.settings.location {
                    DeskLocation::Desk => hide_desk::Placement::PerTask,
                    DeskLocation::Worktree => hide_desk::Placement::Worktree,
                    DeskLocation::Checkout => hide_desk::Placement::Checkout,
                },
                files,
                node,
                ends: 0,
                bot: opening.bot,
            })),
        ));
        // Hide AI reads the turn's start as a session's (PRD
        // bot-thread-analysis D-01, D-03).
        self.desk_label_turn(thread, true);
        self.compose_desk_live();
    }

    /// The agent in `seat` started turn `tag` on its own (`SeatReport::OwnTurn`):
    /// it is the seat's turn, answered in its thread as a message's is, so
    /// the thread reads thinking, its reply comes as the bot's, a message
    /// sent meanwhile waits behind it and ■ stops it. Refused while the seat
    /// runs another turn, whose prompt took the agent's work over, or holds
    /// no thread (a box's process for a post not made yet).
    fn desk_own_turn(&mut self, seat: usize, tag: u64, agent: AdapterId, line_from: u64) -> bool {
        let Some(held) = self.desk.seats.get(seat) else {
            return false;
        };
        let thread = match (held.thread, &held.turn) {
            (Some(thread), None) => thread,
            (thread, turn) => {
                crate::diagnostic!(json!({
                    "component": "desk",
                    "kind": "desk.own_turn_refused",
                    "seat": seat,
                    "thread": thread,
                    "running": turn.as_ref().map(|turn| turn.tag),
                }));
                return false;
            }
        };
        let Some((line, body)) = self.desk.threads.parts_mut(thread) else {
            return false;
        };
        // As a turn no words of the operator's began: the reply's summary
        // stays while it runs, and so does its question. A message that failed
        // stays failed until a turn of its agent ends done.
        line.turn_begins(None);
        line.line_since_ms = None;
        let now = crate::links::now_ms();
        body.conversation.spend_no_result();
        line.turn = Some(ThreadTurn {
            from: body.conversation.next_id + 1,
            at_ms: now,
            own: Some(line_from),
            prompted: true,
            ..ThreadTurn::default()
        });
        let Some(held) = self.desk.seats.get_mut(seat) else {
            return false;
        };
        held.turn = Some(Turn {
            anchor: None,
            tag,
            thread,
            agent,
            kept: TurnKept {
                at_ms: now,
                ..TurnKept::default()
            },
            message: None,
            answer: hide_desk::Answer::default(),
            cut: false,
            started_at_ms: now,
            sent_at_ms: now,
            first_text_at_ms: None,
            lines: Default::default(),
            now: None,
            waited: Vec::new(),
            kind: hide_desk::commands::Kind::Message,
            stopped_first: false,
            prompted: false,
            stopping: false,
            delivered: Vec::new(),
            own: true,
            talking: None,
        });
        held.host.state = Some(DeskHostState::Thinking);
        held.host.detail = None;
        crate::diagnostic!(json!({
            "component": "desk",
            "kind": "desk.own_turn",
            "seat": seat,
            "thread": thread,
            "agent": agent.as_str(),
        }));
        self.desk.threads.changed(thread);
        true
    }

    /// ■ on thread `thread`: its turn stops, its cards close as cancelled,
    /// and the messages waiting behind it stop with it (PRD desk-queue
    /// D-10). None when no turn was under way. With `gives`, a stop from a
    /// box, the message that began the turn goes back there when the agent
    /// had done nothing but think (`desk_give_back`). Every other bot of the
    /// thread stops with it, whose words go back to no box, and with them the
    /// calls still out (`desk_talk_stopped`).
    pub(super) fn desk_stop(&mut self, thread: u64, gives: bool) -> Option<DeskThreadStopped> {
        let others = self.desk_talk_stopped(thread);
        self.desk_stop_seat(thread, gives)
            .or(others.then(DeskThreadStopped::default))
    }

    fn desk_stop_seat(&mut self, thread: u64, gives: bool) -> Option<DeskThreadStopped> {
        let seat = self.desk.seats.of(thread)?;
        // The turn stops as soon as its room is read (`desk_all_heard`).
        if self.desk_taking_over(seat) {
            let (line, body) = self.desk.threads.parts_mut(thread)?;
            line.turn.as_mut()?.stopped = true;
            line.paused |= !body.queued.is_empty();
            self.desk.threads.changed(thread);
            return Some(DeskThreadStopped::default());
        }
        let held = self.desk.seats.get_mut(seat)?;
        let turn = held.turn.as_mut()?;
        // A second ■ before the turn ends gives nothing more.
        let untouched = if turn.stopping {
            Vec::new()
        } else {
            turn.untouched()
        };
        turn.stopped_first |= turn.message.is_some_and(|one| untouched.contains(&one));
        turn.stopping = true;
        // A stopped turn reads nothing more, whatever the agent answers.
        if let Some(handing) = &mut held.handing {
            handing.stopped = true;
        }
        // The operator stopped the turn: a plain refusal it ended on is
        // not told, since the agent is not to go on.
        if held
            .refusal
            .as_ref()
            .is_some_and(|refusal| refusal.text.is_none())
        {
            held.refusal = None;
        }
        // The agent answers each request it is waiting on as cancelled.
        let cancelled = json!({"outcome": {"outcome": "cancelled"}});
        for approval in std::mem::take(&mut held.approvals) {
            self.order(Order::Seat(
                seat,
                SeatOrder::Answer {
                    rpc_id: approval.rpc_id,
                    outcome: cancelled.clone(),
                },
            ));
            self.set_approval(thread, approval.item, DeskApprovalState::Closed, None, None);
        }
        self.order(Order::Seat(seat, SeatOrder::Cancel));
        if let Some((line, body)) = self.desk.threads.parts_mut(thread) {
            if let Some(turn) = &mut line.turn {
                turn.stopped = true;
            }
            // Only an explicit stop withdraws a request. A refused login
            // also ends a turn as Cancelled, but the work still waits.
            line.reporting = false;
            if !body.queued.is_empty() {
                line.paused = true;
            }
        }
        self.desk.threads.changed(thread);
        Some(
            gives
                .then(|| self.desk_give_back(seat, thread, untouched))
                .flatten()
                .unwrap_or_default(),
        )
    }

    /// The operator's own message `message` of thread `thread`, its first
    /// post or a reply, as the box writes it; none for an automation's or
    /// an outside connection's.
    fn desk_operator_message(&self, thread: u64, message: u64) -> Option<DeskThreadCancelled> {
        let line = self.desk.threads.line(thread)?;
        let body = self.desk.threads.body(thread)?;
        if body.head.item == message {
            return line.opener.is_operator().then(|| DeskThreadCancelled {
                text: body.head.text.clone(),
                mentions: body.head.mentions.clone(),
                kept: body.head.attachments.clone(),
            });
        }
        body.conversation.items.iter().find_map(|item| match item {
            DeskItem::User {
                id,
                text,
                mentions,
                attachments,
                author,
                ..
            } if *id == message && author.is_operator() => Some(DeskThreadCancelled {
                text: text.clone(),
                mentions: mentions.clone(),
                kept: attachments.clone(),
            }),
            _ => None,
        })
    }

    /// The answer a phone gave a card of a thread, the window's own event
    /// asked as a call ([`crate::model::DeskThreadApproval`]).
    pub(super) fn desk_answer_card(
        &mut self,
        answer: crate::model::DeskThreadApproval,
    ) -> Result<u64, &'static str> {
        let thread = answer.thread;
        self.desk_answer(
            thread,
            ApprovalPayload {
                thread: Some(thread),
                id: answer.id,
                option: answer.option,
                text: answer.text,
            },
        )?;
        self.desk_changed();
        Ok(thread)
    }

    /// The operator's answer to a card of thread `thread` (D-92): the
    /// agent's option they pressed goes back to the agent as it is. A
    /// refusing one may carry `거절…`'s line, which stops the turn so the
    /// line reaches Hide Bot as the next message.
    fn desk_answer(&mut self, thread: u64, payload: ApprovalPayload) -> Result<(), &'static str> {
        let Some(seat) = self.desk_card_seat(thread, Some(payload.id)) else {
            return self.desk_away_answer(thread, payload);
        };
        // While its room is read nobody knows whether it was answered; the
        // card stands and takes the next press.
        let held = self.desk.seats.get_mut(seat);
        let Some(held) = held.filter(|held| held.taking_over.is_none()) else {
            return Err("approval_unknown");
        };
        let Some(index) = held
            .approvals
            .iter()
            .position(|approval| approval.item == payload.id)
        else {
            return Err("approval_unknown");
        };
        let press = Press::read(&held.approvals[index].options, &payload)?;
        let (rejects, state) = (press.rejects(), press.state());
        let Press {
            option: pressed,
            text,
        } = press;
        let approval = held.approvals.remove(index);
        if rejects {
            // A line stops the turn so it reaches Hide Bot as the next
            // message; a plain refusal leaves the turn to the agent, and is
            // sent only if the agent ends its turn without a word after it.
            // The last plain refusal is the one told, and a line is never
            // replaced.
            if text.is_some()
                || held
                    .refusal
                    .as_ref()
                    .is_none_or(|refusal| refusal.text.is_none())
            {
                let said = held.turn.as_ref().map_or(0, |turn| turn.answer.written());
                held.refusal = Some(Refusal {
                    command: approval.command,
                    kind: approval.kind,
                    text: text.clone(),
                    said,
                    due: false,
                });
            }
        }
        // The agent hears its answer before the turn stops, as `desk_stop`
        // orders it (review round 2, O1).
        self.order(Order::Seat(
            seat,
            SeatOrder::Answer {
                rpc_id: approval.rpc_id,
                outcome: outcome(payload.option.as_deref()),
            },
        ));
        if rejects && text.is_some() {
            self.order(Order::Seat(seat, SeatOrder::Cancel));
        }
        self.set_approval(thread, payload.id, state, pressed, text);
        self.desk.threads.changed(thread);
        Ok(())
    }

    /// `다시 시작` on thread `thread`: the agents are looked at again, the
    /// process in its seat ends, its `멈췄어요` line leaves, and the thread
    /// waits again; the operator's restart says its agent is signed in, so
    /// every thread that agent's sign-in held waits again too (B35).
    fn desk_restart(&mut self, thread: Option<u64>) -> bool {
        self.order(self.desk_check(true));
        let Some(thread) = thread else {
            return true;
        };
        if let Some(seat) = self.desk.seats.of(thread) {
            self.end_desk_process(seat);
        }
        self.forget_stopped(thread);
        let Some(line) = self.desk.threads.line_mut(thread) else {
            return true;
        };
        line.stopped = None;
        let agent = line.agent;
        let profile = line.profile.clone();
        self.desk.threads.changed(thread);
        if let Some(agent) = agent {
            self.desk_signed_in(agent, profile.as_deref());
        }
        true
    }

    /// Agent `agent`'s account in `profile` (none for its built-in one) is
    /// signed in as far as Desk can tell: a checked sign-in, an answered
    /// message or the operator restarting a thread in it (B35). The one place a
    /// sign-in refusal ends: that account no longer reads signed out, and
    /// every thread its sign-in held waits again; another profile's threads
    /// stay as they are, since each profile is its own account (mission-132). A session that
    /// opens proves nothing, since claude-agent-acp opens one signed out and
    /// refuses only the prompt, so an open in one thread never frees another
    /// (mission-130 login-loop).
    fn desk_signed_in(&mut self, agent: AdapterId, profile: Option<&str>) {
        self.desk
            .sign_in
            .insert((agent, profile.map(str::to_owned)), true);
        let freed: Vec<u64> = self
            .desk
            .threads
            .lines()
            .filter(|line| {
                line.stopped == Some(ThreadStopped::SignIn)
                    && line.agent == Some(agent)
                    && line.profile.as_deref() == profile
            })
            .map(|line| line.number)
            .collect();
        for number in freed {
            if let Some(line) = self.desk.threads.line_mut(number) {
                line.stopped = None;
            }
            self.desk.threads.changed(number);
        }
    }

    /// `멈췄어요 · 다시 시작` is answered once the process is restarted or a
    /// session opens again: the line and its button leave the thread's
    /// conversation, so no stale `다시 시작` stays live under the new
    /// process.
    fn forget_stopped(&mut self, thread: u64) {
        let Some(body) = self.desk.threads.body_mut(thread) else {
            return;
        };
        let stopped: Vec<u64> = body
            .conversation
            .items
            .iter()
            .filter(|item| {
                matches!(
                    item,
                    DeskItem::Notice {
                        notice: DeskNotice::HostStopped | DeskNotice::SwitchFailed,
                        ..
                    }
                )
            })
            .map(DeskItem::id)
            .collect();
        for id in stopped {
            body.conversation.remove(id);
        }
    }

    /// An ordinary message's turn that ended done told the untold session
    /// its guide, so the session is kept on the thread's line to load again.
    fn desk_session_told(&mut self, seat: usize) {
        let Some(held) = self.desk.seats.get_mut(seat) else {
            return;
        };
        let Some((thread, agent, guide)) = held
            .turn
            .as_ref()
            .filter(|turn| turn.kind == hide_desk::commands::Kind::Message)
            .map(|turn| (turn.thread, turn.agent, turn.kept.guide.clone()))
        else {
            return;
        };
        if !held.host.open {
            return;
        }
        let untold = held.untold.take_if(|(untold, _)| *untold == agent);
        // A thread switched to another profile keeps nothing of the session
        // its old one opened (mission-132), whatever profile it came back
        // to: only a process that still speaks for the thread is kept.
        let speaks = held
            .grant
            .is_some_and(|grant| self.desk.threads.speaks(thread, grant));
        if !speaks {
            return;
        }
        let Some(line) = self.desk.threads.line_mut(thread) else {
            return;
        };
        let mut changed = false;
        if let Some((_, session)) = untold {
            line.session = Some(session);
            changed = true;
        }
        // An ordinary message's turn that ended done handed the session the
        // current instructions, with it or before it, new or replacing older
        // ones; only now does the thread keep that its session has them.
        if line.guide.as_deref() != Some(guide.as_str()) {
            line.guide = Some(guide);
            changed = true;
        }
        if changed {
            self.desk.threads.line_changed(thread);
        }
    }

    /// Ends the process in `seat` from the room: the reply under way stops,
    /// each waiting card closes as a refusal, and the process's identity is
    /// refused from now (D-06).
    fn end_desk_process(&mut self, seat: usize) {
        if let Some(held) = self.desk.seats.get(seat)
            && let Some(tag) = held
                .opening
                .or_else(|| held.turn.as_ref().map(|turn| turn.tag))
        {
            self.desk.model_reads.unavailable(tag);
        }
        self.order(Order::Seat(seat, SeatOrder::End));
        self.close_approvals(seat);
        self.forget_refusal(seat);
        self.finish_turn(seat, DeskReplyState::Stopped, Some(SessionEnd::Exited));
        if let Some(held) = self.desk.seats.get_mut(seat) {
            held.release();
        }
    }

    fn close_approvals(&mut self, seat: usize) {
        let Some(held) = self.desk.seats.get_mut(seat) else {
            return;
        };
        let Some(thread) = held.thread else {
            return;
        };
        for approval in std::mem::take(&mut held.approvals) {
            self.set_approval(thread, approval.item, DeskApprovalState::Closed, None, None);
        }
    }

    /// The process in `seat` ended: a refusal no turn will read, plain or
    /// with a line, is dropped (a line stays on the card that keeps it).
    fn forget_refusal(&mut self, seat: usize) {
        if let Some(held) = self.desk.seats.get_mut(seat) {
            held.refusal = None;
        }
    }

    /// The model or effort of thread `thread`, sent to its process at once
    /// while it holds a seat and with the next open otherwise; another
    /// agent, which its next turn opens (mission-163 switch); without a
    /// thread, the choice for the next post.
    fn desk_select(&mut self, mut payload: SelectPayload) -> bool {
        let Some(thread) = payload.thread else {
            return self.desk_select_next(payload);
        };
        let Some(line) = self.desk.threads.line(thread) else {
            return refused("thread_not_found");
        };
        // The small window's bar names the whole choice its next messages
        // carry; any other box's agent is the one its next turn opens, the
        // same agent again dropping one still waiting.
        let mut dropped = false;
        if let Some(agent) = payload.agent {
            if line.source == Some(crate::model::DeskThreadSource::Hotkey) {
                return self.desk_hotkey_choose(thread, agent, payload);
            }
            if line.agent != Some(agent) {
                if [&payload.model, &payload.effort, &payload.profile]
                    .into_iter()
                    .flatten()
                    .any(|value| value.len() > crate::model::DESK_BOT_VALUE_BYTES)
                {
                    return refused("desk_bot_value_long");
                }
                let pick = crate::model::DeskSelection {
                    agent: Some(agent),
                    model: payload.model,
                    effort: payload.effort,
                    profile: profiles::kept(payload.profile),
                };
                return match self.desk_switch_choose(thread, pick) {
                    Ok(changed) => changed,
                    Err(code) => refused(code),
                };
            }
            dropped = self.desk_switch_choose(
                thread,
                crate::model::DeskSelection {
                    agent: Some(agent),
                    ..Default::default()
                },
            ) == Ok(true);
            if payload.model.is_none() && payload.effort.is_none() && payload.profile.is_none() {
                return dropped;
            }
        }
        let Some(line) = self.desk.threads.line(thread) else {
            return refused("thread_not_found");
        };
        let Some(agent) = line.agent else {
            return refused("no_agent");
        };
        let switched = match payload.profile.take() {
            Some(profile) => self.desk_thread_profile(thread, agent, profile),
            None => Ok(false),
        };
        let switched = match switched {
            Ok(switched) => switched,
            Err(code) => return refused(code),
        };
        let Some(line) = self.desk.threads.line(thread) else {
            return refused("thread_not_found");
        };
        let model = payload.model.or(line.model.clone());
        let effort = payload.effort.or(line.effort.clone());
        let changed = self.desk_thread_run_on(thread, agent, model, effort) || switched || dropped;
        // Changed in the conversation's own box after the small window's bar
        // chose: the last choice stands, so the bar shows this one.
        if changed
            && let Some(line) = self.desk.threads.line_mut(thread)
            && line.next.take().is_some()
        {
            self.desk.threads.changed(thread);
        }
        changed
    }

    /// Thread `thread`, of `agent`, runs on `model` and `effort` from now:
    /// told to its process while it holds a seat, kept for its next open,
    /// and written as the conversation's model line. Whether either changed.
    fn desk_thread_run_on(
        &mut self,
        thread: u64,
        agent: AdapterId,
        model: Option<String>,
        effort: Option<String>,
    ) -> bool {
        let Some(line) = self.desk.threads.line(thread) else {
            return false;
        };
        let (before_model, before_effort) = (line.model.clone(), line.effort.clone());
        if model == before_model && effort == before_effort {
            return false;
        }
        // A process still opening takes it after its open, in order
        // (mission-132: one opened ahead of a message took the old pick).
        let seated = self.desk.seats.of(thread).filter(|seat| {
            self.desk.seats.get(*seat).is_some_and(|held| {
                held.host.open || held.host.state == Some(DeskHostState::Starting)
            })
        });
        if let Some(seat) = seated {
            let known = self.known_choices(agent, line.profile.as_deref());
            for (config, value, before) in [
                (
                    known.as_ref().and_then(|known| known.model_config.clone()),
                    &model,
                    &before_model,
                ),
                (
                    known.as_ref().and_then(|known| known.effort_config.clone()),
                    &effort,
                    &before_effort,
                ),
            ] {
                if let (Some(config_id), Some(value)) = (config, value)
                    && value != before.as_ref().unwrap_or(&String::new())
                {
                    self.order(Order::Seat(
                        seat,
                        SeatOrder::SetChoice {
                            config_id,
                            value: value.clone(),
                        },
                    ));
                }
            }
        }
        let Some((line, body)) = self.desk.threads.parts_mut(thread) else {
            return false;
        };
        let id = body.conversation.next_id();
        body.conversation.push(DeskItem::Model {
            id,
            model: model.clone(),
            effort: effort.clone(),
        });
        line.model = model;
        line.effort = effort;
        self.desk.threads.changed(thread);
        true
    }

    /// Thread `thread` of `agent` switched to the profile `profile` from its
    /// box (mission-132), refused while a bot cannot take it: its next turn
    /// opens a new session in that profile's account, carrying the
    /// conversation as a session that could not be loaded again does
    /// (`summary::handover`), and a line in the conversation says so. The
    /// turn under way, if any, ends in the process it started in; the seat's
    /// runner ends that process before the next turn
    /// (`seat::SeatWorker::send`). Whether it moved.
    fn desk_thread_profile(
        &mut self,
        thread: u64,
        agent: AdapterId,
        profile: String,
    ) -> Result<bool, &'static str> {
        let profile = profiles::kept(Some(profile));
        if let Some(refusal) = self.desk_profile_refusal(agent, profile.as_deref()) {
            return Err(refusal.code());
        }
        let name = profile
            .as_deref()
            .map(|id| self.desk_profile_name(agent, id));
        let Some((line, body)) = self.desk.threads.parts_mut(thread) else {
            return Err("thread_not_found");
        };
        if line.profile == profile {
            return Ok(false);
        }
        line.profile = profile;
        line.profile_name.clone_from(&name);
        line.session = None;
        let id = body.conversation.next_id();
        body.conversation.push(DeskItem::Profile {
            id,
            name,
            agent: None,
        });
        self.desk.threads.unbind_choice(thread);
        self.desk.threads.changed(thread);
        Ok(true)
    }

    /// The hotkey conversation's own choice, made in its small window's bar
    /// and whole as the bar shows it: `agent` with the profile, model and
    /// effort beside it, kept as what its next messages carry
    /// (`ThreadLine::next`). Nothing runs on it until such a message's own
    /// turn (`desk_hotkey_switch`), and nothing of its bot's settings or its
    /// room's box moves. Only an agent the bot can offer is chosen. Whether
    /// it changed.
    fn desk_hotkey_choose(
        &mut self,
        thread: u64,
        agent: AdapterId,
        payload: SelectPayload,
    ) -> bool {
        if !self.desk_agent_offered(agent) {
            return refused("agent_not_offered");
        }
        if [&payload.model, &payload.effort, &payload.profile]
            .into_iter()
            .flatten()
            .any(|value| value.len() > crate::model::DESK_BOT_VALUE_BYTES)
        {
            return refused("desk_bot_value_long");
        }
        let next = crate::model::DeskSelection {
            agent: Some(agent),
            model: payload.model,
            effort: payload.effort,
            profile: profiles::kept(payload.profile),
        };
        let Some(line) = self.desk.threads.line_mut(thread) else {
            return refused("thread_not_found");
        };
        if line.next.as_ref() == Some(&next) {
            return false;
        }
        line.next = Some(next);
        self.desk.threads.changed(thread);
        true
    }

    /// A hotkey message's turn starts on the pick it was sent with
    /// (`DeskHotkeyAsk::pick`): its conversation moves to it now, at that
    /// message's own turn and never earlier, so the messages before it run
    /// where they were sent and a refused one moves nothing; what the bar
    /// chose since for later messages (`ThreadLine::next`) stays. Another
    /// model or effort is told as any thread's is (`desk_thread_run_on`).
    /// Another agent or profile is the choice this turn opens, as the
    /// room's and a thread's are (`ThreadLine::switch`, mission-163): the
    /// conversation moves once its session opened and stays where it was
    /// when that fails. Going back to the agent's own default model or
    /// effort, which no setting of a session names, drops the session as a
    /// profile switch does (`desk_thread_profile`).
    pub(super) fn desk_hotkey_switch(&mut self, thread: u64, pick: &crate::model::DeskSelection) {
        let Some(agent) = pick.agent else {
            return;
        };
        let profile = profiles::kept(pick.profile.clone());
        let Some(line) = self.desk.threads.line_mut(thread) else {
            return;
        };
        let moved = line.agent != Some(agent) || line.profile != profile;
        if moved {
            let chosen = crate::model::DeskSelection {
                agent: Some(agent),
                model: pick.model.clone(),
                effort: pick.effort.clone(),
                profile,
            };
            if line.switch.as_ref() != Some(&chosen) {
                line.switch = Some(chosen);
                self.desk.threads.changed(thread);
            }
            return;
        }
        let to_default = (line.model.is_some() && pick.model.is_none())
            || (line.effort.is_some() && pick.effort.is_none());
        if line.switch.take().is_some() {
            self.desk.threads.changed(thread);
        }
        if !to_default {
            self.desk_thread_run_on(thread, agent, pick.model.clone(), pick.effort.clone());
            return;
        }
        let Some((line, body)) = self.desk.threads.parts_mut(thread) else {
            return;
        };
        line.model.clone_from(&pick.model);
        line.effort.clone_from(&pick.effort);
        line.session = None;
        let id = body.conversation.next_id();
        body.conversation.push(DeskItem::Model {
            id,
            model: pick.model.clone(),
            effort: pick.effort.clone(),
        });
        self.desk.threads.unbind_choice(thread);
        self.desk.threads.changed(thread);
    }

    /// The agent, model and effort bot `payload.bot`'s next post takes;
    /// only an agent the box offers is chosen, switched on in the catalog
    /// (D-79).
    fn desk_select_next(&mut self, payload: SelectPayload) -> bool {
        let bot = match self.desk.bots.live(payload.bot.as_deref()) {
            Ok(bot) => bot.id.clone(),
            Err(code) => return refused(code),
        };
        // A made bot's box is kept in `bots.json`, within its caps.
        if [&payload.model, &payload.effort, &payload.profile]
            .into_iter()
            .flatten()
            .any(|value| value.len() > crate::model::DESK_BOT_VALUE_BYTES)
        {
            return refused("desk_bot_value_long");
        }
        let selection = self.desk_box_selection(&bot);
        let next = if let Some(agent) = payload.agent
            && Some(agent) != selection.agent
        {
            if !self.desk_agent_offered(agent) {
                return refused("agent_not_offered");
            }
            // A profile of another agent does not carry over.
            crate::model::DeskSelection {
                agent: Some(agent),
                model: payload.model,
                effort: payload.effort,
                profile: profiles::kept(payload.profile),
            }
        } else {
            crate::model::DeskSelection {
                agent: selection.agent,
                model: payload.model.or(selection.model.clone()),
                effort: payload.effort.or(selection.effort.clone()),
                profile: match payload.profile {
                    Some(profile) => profiles::kept(Some(profile)),
                    None => selection.profile.clone(),
                },
            }
        };
        if next.profile != selection.profile
            && let Some(agent) = next.agent
            && let Some(refusal) = self.desk_profile_refusal(agent, next.profile.as_deref())
        {
            return refused(refusal.code());
        }
        self.desk_selection_set(&bot, next)
    }

    /// What bot `bot`'s box has picked for its next post: the default bot's
    /// is `desk.json`'s, which an older Hide reads too (B30).
    pub(super) fn desk_selection(&self, bot: &str) -> &crate::model::DeskSelection {
        match self.desk.bots.list.get(bot) {
            Some(made) if !made.is_default() => &made.selection,
            _ => &self.desk.stored.selection,
        }
    }

    /// What bot `bot`'s box shows and posts with: its kept pick, and, while
    /// that names no agent, the first agent in Settings › Agents' order that
    /// takes a message on this machine (operator decision 2026-12-07). The
    /// kept pick is not changed: the operator's own pick is what saves one.
    /// No such agent leaves none, and a post is refused `no_agent`.
    pub(super) fn desk_box_selection(&self, bot: &str) -> crate::model::DeskSelection {
        let kept = self.desk_selection(bot);
        if kept.agent.is_some() {
            return kept.clone();
        }
        crate::model::DeskSelection {
            agent: AdapterId::all()
                .find(|agent| Self::desk_takes_message(self.desk_agent_state(*agent))),
            ..kept.clone()
        }
    }

    /// Sets bot `bot`'s box pick, saved with its owner; whether it moved.
    fn desk_selection_set(&mut self, bot: &str, next: crate::model::DeskSelection) -> bool {
        if *self.desk_selection(bot) == next {
            return false;
        }
        match self.desk.bots.list.get(bot) {
            Some(made) if !made.is_default() => {
                // Kept in `bots.json`, within what a start reads (D-36).
                let mut picked = made.clone();
                picked.selection = next;
                if !self.desk.bots.fits(made, &picked) {
                    return refused("desk_bots_large");
                }
                if let Some(made) = self.desk.bots.list.get_mut(bot) {
                    *made = picked;
                }
                self.desk_bots_save();
            }
            _ => self.desk.stored.selection = next,
        }
        true
    }

    /// Bot `bot`'s box back on its own agent, model and effort (D-10).
    fn desk_selection_reset(&mut self, bot: &str) {
        let own = self.desk_bot_own(bot);
        if own.agent.is_some() {
            self.desk_selection_set(bot, own);
        }
    }

    /// Bot `bot`'s own agent, model and effort, together, which every new
    /// post of its starts from (D-10): its record's, the default bot's
    /// among them (`desk_bot_copy_matched`). A post's pick never becomes
    /// them: with none fixed, the box keeps what it last picked and the bot
    /// has no agent of its own (B8, B30).
    pub(super) fn desk_bot_own(&self, bot: &str) -> crate::model::DeskSelection {
        self.desk
            .bots
            .list
            .get(bot)
            .map(crate::desk::bots::Bot::own_selection)
            .unwrap_or_default()
    }

    /// Every kept thread of a bot that is not leaving, with the sessions it
    /// started on this machine: its own agent's (D-08) and the ones its line
    /// keeps (D-28). What a bot's week is read from (`bot_week`); read only.
    pub(super) fn desk_bot_week_threads(&self) -> Vec<super::bot_week::BotThread> {
        let node = self.node.as_str();
        self.desk
            .threads
            .listed()
            .filter(|line| !self.desk.bots.leaving(line.bot.as_deref()))
            .map(|line| super::bot_week::BotThread {
                bot: self.desk.bots.owner(line.bot.as_deref()).to_owned(),
                number: line.number,
                conversation: line.is_conversation(),
                title: threads::shown_title(line, self.agent_summary()),
                last_at_ms: line.last_at_ms,
                replies: line.replies,
                sessions: line
                    .session
                    .iter()
                    .cloned()
                    .chain(line.spawned.iter().filter_map(|spawned| {
                        let named = spawned.session.as_ref()?;
                        (named.session.device_id == node).then(|| named.session.session_id.clone())
                    }))
                    .collect(),
            })
            .collect()
    }

    /// Whether Desk is on (Settings › Bots); `None` where this machine runs
    /// no Desk.
    pub(super) fn desk_enabled(&self) -> Option<bool> {
        self.desk
            .worker
            .is_some()
            .then_some(self.desk.stored.settings.enabled)
    }

    /// Whether a row carries a Hide Bot thread's work or mission, which a
    /// switch of Hide Bot or a thread leaving lays again: its sessions
    /// (`bot_work`).
    pub(super) fn desk_lays_bot_rows(&self) -> bool {
        !self.hide_started.bot_work.is_empty()
    }

    /// Turns Desk on or off, as Settings › Bots does.
    pub(super) fn set_desk_enabled(&mut self, enabled: bool) -> bool {
        self.desk_event(DeskEvent::SettingsSet(SettingsPayload {
            enabled: Some(enabled),
            location: None,
            threads_cap: None,
        }))
    }

    fn desk_settings(&mut self, payload: SettingsPayload) -> bool {
        let settings = &mut self.desk.stored.settings;
        let before = *settings;
        if let Some(enabled) = payload.enabled {
            settings.enabled = enabled;
        }
        if let Some(location) = payload.location {
            settings.location = location;
        }
        if let Some(threads_cap) = payload.threads_cap {
            if threads_cap.is_some_and(|cap| !(1..=DESK_THREADS_CAP_MAX).contains(&cap)) {
                return refused("threads_cap_range");
            }
            settings.threads_cap = threads_cap;
        }
        if self.desk.stored.selection.agent.is_none() {
            self.desk.stored.selection.agent = self.desk_bot_own(DEFAULT_BOT).agent;
        }
        let enabled = self.desk.stored.settings.enabled;
        if enabled != before.enabled {
            self.compose_agent_commands();
            self.desk_mission_inputs_changed();
            // A thread's sessions are its work only while Hide Bot runs.
            // Off, their questions are the operator's (PRD Hide Bot 2 D-35).
            if self.desk_lays_bot_rows() {
                self.refresh_agent_lineage();
            }
            if enabled {
                // Every adapter is installed now, not when it is chosen
                // (D-80), and the sign-ins are read (D-81).
                self.order(self.desk_check(false));
                self.ask_ai_catalog_read();
                self.desk_start_queued();
                self.desk_views_switched(true);
            } else {
                // Off ends every seat's process and its turn and closes its
                // cards; the threads, their waiting messages, the seat line
                // and the sessions they started stay, and on starts them
                // again (D-19).
                // An empty seat has no process: `Order::Off` below ends
                // every runner the worker still holds.
                // A seat opened ahead of a post closes with them, and no box
                // is written in any more (mission-132).
                let seats: Vec<(usize, bool)> = self
                    .desk
                    .seats
                    .iter()
                    .filter(|(_, held)| held.thread.is_some() || held.preload.is_some())
                    .map(|(seat, held)| (seat, held.turn.is_some()))
                    .collect();
                for (seat, turn) in seats {
                    if turn {
                        self.order(Order::Seat(seat, SeatOrder::Cancel));
                    }
                    self.desk_seat_close(seat, seats::Close::LabsOff);
                }
                // Nor does a bot of another device go on for a thread here,
                // or a message of one wait for a bot of this machine (PRD
                // bot-other-device).
                self.desk_away_off();
                self.desk_asked_settle(crate::links::now_ms());
                // The boxes still written in open nothing while it is off
                // (`desk_preload_wanted`), and again once it is on.
                self.compose_desk_live();
                // Desk's desk lets its documents go and keeps its tabs (PRD
                // desk-own-desk B33).
                self.desk_views_switched(false);
                // Every adapter download under way ends with Desk, not later
                // in a folder nobody watches (engineering principle 14).
                self.desk.model_reads = Default::default();
                self.order(Order::Off);
            }
        }
        before != self.desk.stored.settings
    }

    fn known_choices(&self, agent: AdapterId, profile: Option<&str>) -> Option<KnownChoices> {
        let stored = &self.desk.stored;
        let list = if profile.is_some() {
            &stored.profile_choices
        } else {
            &stored.choices
        };
        let version = self.desk_profile_version(agent, profile);
        list.iter()
            .find(|(adapter, known)| {
                *adapter == agent
                    && known.profile.as_deref() == profile
                    && known.profile_version == version
            })
            .map(|(_, known)| known.clone())
    }

    /// The thread whose conversation shows a seat's cards: a guest's seat
    /// shows them in the thread it takes part in (PRD bot-to-bot-talk 5).
    fn desk_card_thread(&self, thread: u64) -> u64 {
        self.desk
            .threads
            .line(thread)
            .and_then(ThreadLine::host_here)
            .unwrap_or(thread)
    }

    /// The seats of this machine that work in thread `thread`: its own, then
    /// its guests'.
    fn desk_seats_in(&self, thread: u64) -> impl Iterator<Item = usize> {
        let guests = self.desk.threads.line(thread).into_iter();
        std::iter::once(thread)
            .chain(guests.flat_map(|line| line.guests().map(|guest| guest.line)))
            .filter_map(|number| self.desk.seats.of(number))
    }

    /// The seat whose card waits in thread `thread`: its own or a guest's,
    /// the one holding card `item` when named.
    pub(super) fn desk_card_seat(&self, thread: u64, item: Option<u64>) -> Option<usize> {
        self.desk_seats_in(thread).find(|&seat| {
            self.desk.seats.get(seat).is_some_and(|held| match item {
                Some(item) => held.approvals.iter().any(|card| card.item == item),
                None => !held.approvals.is_empty(),
            })
        })
    }

    fn set_approval(
        &mut self,
        thread: u64,
        item: u64,
        state: DeskApprovalState,
        pressed: Option<permission::Choice>,
        line: Option<String>,
    ) {
        let thread = self.desk_card_thread(thread);
        let Some(body) = self.desk.threads.body_mut(thread) else {
            return;
        };
        for entry in &mut body.conversation.items {
            if let DeskItem::Approval {
                id,
                state: current,
                chosen,
                answer,
                refusal,
                ..
            } = entry
                && *id == item
            {
                *current = state;
                *chosen = pressed.as_ref().map(|option| option.kind);
                *answer = pressed.as_ref().map(|option| option.name.clone());
                if line.is_some() {
                    *refusal = line.clone();
                }
            }
        }
        // The thread showing the card moves and is saved, a guest's host
        // included, whichever seat's change closed it.
        self.desk.threads.changed(thread);
    }

    fn push_notice(
        &mut self,
        thread: u64,
        notice: DeskNotice,
        agent: Option<AdapterId>,
        detail: Option<String>,
    ) {
        let Some(body) = self.desk.threads.body_mut(thread) else {
            return;
        };
        let id = body.conversation.next_id();
        body.conversation.push(DeskItem::Notice {
            id,
            notice,
            agent,
            detail,
            bot: None,
            limit: None,
        });
        // The notice is the read mark even if no reply was written.
        if matches!(
            notice,
            DeskNotice::TurnFailed | DeskNotice::HostStopped | DeskNotice::SwitchFailed
        ) && let Some(line) = self.desk.threads.line_mut(thread)
        {
            line.mark_for_reading(id);
        }
        self.desk.threads.changed(thread);
    }

    /// Thread `thread` says that a message never reached `bot`, a bot of
    /// another device, and why (`DeskNotice::BotRefused`).
    fn push_bot_refused(&mut self, thread: u64, bot: &str, code: &str) {
        let Some(body) = self.desk.threads.body_mut(thread) else {
            return;
        };
        let id = body.conversation.next_id();
        body.conversation.push(DeskItem::Notice {
            id,
            notice: DeskNotice::BotRefused,
            agent: None,
            detail: Some(code.to_owned()),
            bot: Some(bot.to_owned()),
            limit: None,
        });
        if let Some(line) = self.desk.threads.line_mut(thread) {
            line.mark_for_reading(id);
        }
        self.desk.threads.changed(thread);
    }

    /// Ends the turn: its reply joins the conversation, with the calls,
    /// thoughts and items it came with in order. A command that ends
    /// as it should without a word still answers: its empty reply is the
    /// line that it finished, whichever agent ran it (letter-48464).
    /// `cut` is why a stopped turn ended, which its reply's end line says
    /// with how long it worked; none for one that finished or failed. A
    /// turn stopped with ■ before the agent did anything leaves nothing
    /// when a box holds its message again (`desk/give_back.rs`), and
    /// otherwise a reply that holds only that end, so the line under the
    /// message says it was stopped rather than slow (with-hide/hide#3820),
    /// and the thread rests as after any stop the operator made
    /// (`DeskItem::holds_only_its_end`).
    fn finish_turn(&mut self, seat: usize, state: DeskReplyState, cut: Option<SessionEnd>) {
        let Some(held) = self.desk.seats.get_mut(seat) else {
            return;
        };
        let Some(mut turn) = held.turn.take() else {
            return;
        };
        // A turn can end before opening a session, for example if a file vanished.
        self.desk.model_reads.ended(turn.tag, None);
        let kept = std::mem::take(&mut turn.kept);
        held.quiet_since_ms = crate::links::now_ms();
        let thread = turn.thread;
        let session = held.session.as_ref().map(|(_, id)| id.clone());
        let leaves_nothing = self.desk_given_back_ended(&turn, session.as_deref());
        if !leaves_nothing
            && !turn.own
            && turn.kind == hide_desk::commands::Kind::Message
            && (state == DeskReplyState::Done || turn.answer.written() > 0 || turn.acted())
            && let Some(line) = self.desk.threads.line_mut(thread)
            && line.took_back.as_ref().map(|took| &took.session) == session.as_ref()
        {
            // The agent took this turn's prompt, and the word with it.
            line.took_back = None;
        }
        let talked = talk::Talked {
            taken: self.desk_calls_taken(thread, &kept.read.results),
            called: kept.called,
            done: state == DeskReplyState::Done && !turn.cut,
            apart: turn.own || turn.stopping,
        };
        // The agent took the letters and end lines it was handed once its
        // turn ended done (`parent.rs`); a turn that failed leaves them for
        // the next.
        if state == DeskReplyState::Done && !turn.cut {
            self.desk_read_taken(thread, &kept.read);
            if !kept.read.results.is_empty()
                && let Some(body) = self.desk.threads.body_mut(thread)
            {
                let results = &mut body.conversation.results;
                // A called bot's answer was read, and no result waits on it.
                results.retain(|one| !(one.answered && kept.read.results.contains(&one.item)));
                for receipt in results {
                    if kept.read.results.contains(&receipt.item) {
                        receipt.text = None;
                    }
                }
            }
        }
        if self.desk.ended.len() == ENDED_TURNS {
            self.desk.ended.pop_front();
        }
        let wake = self
            .desk
            .threads
            .body(thread)
            .is_some_and(|body| turn.woken(&kept.read, body));
        let closing = turn.lines.finish(turn.answer.text());
        self.desk.ended.push_back(Ended {
            tag: turn.tag,
            thread,
            reply: None,
            words: turn.lines.word_starts(),
        });
        let finished_command = state == DeskReplyState::Done
            && !turn.cut
            && turn.kind == hide_desk::commands::Kind::Command;
        // A successful wake with no closing words can leave its own items
        // in the conversation without making a reply out of its activity.
        let keep_activity = turn.message.is_some() || state != DeskReplyState::Done || turn.cut;
        if !leaves_nothing
            && (turn.anchor.is_some() || finished_command
            || !closing.trim().is_empty()
            || keep_activity && (turn.answer.written() > 0 || turn.lines.worked())
            // The files it opened ride on a reply, words or none (PRD
            // external-connections B15), and so do its automation drafts.
            || !kept.files.is_empty()
            || !kept.drafts.is_empty()
            || !kept.changed.is_empty()
            // ■ before anything: its end line stands on a reply of its own.
            || turn.stopped_first && cut.is_some())
        {
            let text = closing.to_owned();
            let answered = state == DeskReplyState::Done
                && !turn.cut
                && turn.kind != hide_desk::commands::Kind::Command
                && !text.trim().is_empty();
            let questions = if answered {
                self.desk_reply_questions(thread, &kept.read)
            } else {
                Vec::new()
            };
            // The threads' results it took, which it told.
            let told_threads = if state == DeskReplyState::Done && !turn.cut {
                self.desk_told_threads(thread, &kept.read.results)
            } else {
                Vec::new()
            };
            // The automations it changed, and those the work threads whose
            // results it told changed for it (round-3 정한 것 3).
            let mut changed_automations = kept.changed;
            if state == DeskReplyState::Done && !turn.cut {
                for one in self.desk_told_changed_automations(thread, &kept.read.results) {
                    if !changed_automations.contains(&one) {
                        changed_automations.push(one);
                    }
                }
            }
            let Some(body) = self.desk.threads.body_mut(thread) else {
                self.desk_turn_over(thread, state, cut);
                self.desk.threads.line_changed(thread);
                return;
            };
            let id = if let Some(anchor) = turn.anchor {
                body.conversation.items.retain(|item| item.id() != anchor);
                anchor
            } else {
                body.conversation.next_id()
            };
            if let Some(ended) = self.desk.ended.back_mut() {
                ended.reply = Some(id);
            }
            let relay = answered.then_some((id, questions));
            // Its question is the card it put up, which the operator may put
            // away; Hide AI's read of the words beside it asks nothing more.
            let asked = body.conversation.carded();
            let mentions = session_chips(&turn.answer);
            let missions = mission_mentions(&turn.answer);
            let automations = automation_mentions(&turn.answer);
            body.conversation.push(DeskItem::Reply {
                id,
                agent: turn.agent,
                text,
                at_ms: crate::links::now_ms(),
                state: if turn.cut {
                    DeskReplyState::Stopped
                } else {
                    state
                },
                thought_ms: turn
                    .first_text_at_ms
                    .flatten()
                    .map(|at| at.saturating_sub(turn.started_at_ms)),
                end: cut.map(|reason| crate::model::DeskReplyEnd {
                    reason,
                    worked_ms: crate::links::now_ms().saturating_sub(turn.sent_at_ms),
                }),
                lines: std::sync::Arc::unwrap_or_clone(turn.lines.lines),
                lines_cut: turn.lines.cut,
                compactions: turn.lines.compactions,
                wake,
                steps: crate::model::OldSteps,
                mentions,
                missions,
                automations,
                files: kept.files,
                automation_drafts: kept.drafts,
                told_threads,
                changed_automations,
                bot: None,
            });
            self.desk_label_carded(thread, id, asked, turn.started_at_ms);
            self.desk_given_back_reply(thread, turn.tag, id);
            // Its mark goes in the save that holds what it left, never in an
            // earlier one: an end of Hide between them would find neither.
            self.desk_turn_over(thread, state, cut);
            self.desk.threads.changed(thread);
            // Its sessions' questions it was handed are judged with its
            // turn's end (PRD bot-thread-analysis D-12).
            if let Some((reply, questions)) = relay {
                self.desk_label_relay(thread, reply, questions);
            }
            // The sessions it names get their cards (D-86).
            self.compose_desk_jobs();
        } else if leaves_nothing || !kept.read.results.is_empty() {
            // Even a silent Done must commit its receipts.
            self.desk_turn_over(thread, state, cut);
            self.desk.threads.changed(thread);
        } else {
            self.desk_turn_over(thread, state, cut);
            self.desk.threads.line_changed(thread);
        }
        // A guest's reply joins the thread it takes part in, and a turn of a
        // talk that called nobody ends that talk (PRD bot-to-bot-talk).
        let reply = self.desk.ended.back().and_then(|ended| ended.reply);
        self.desk_asked_turn_ended(thread, reply, talked.done);
        self.desk_talk_turn_ended(thread, reply, talked);
        // The turn's end is read by Hide AI as a session's (D-01, D-03); a
        // hidden seat's where its thread is, on the device that called.
        if self
            .desk
            .threads
            .line(thread)
            .is_none_or(|line| line.asked.is_none())
        {
            self.desk_label_turn(thread, false);
        }
        self.compose_desk_live();
    }

    /// What the worker learned, applied under the lock; then the one place
    /// that decides what goes next.
    fn desk_report(&mut self, report: Report) -> bool {
        let seat = match &report {
            Report::Seat(seat, _) => Some(*seat),
            _ => None,
        };
        let changed = self.desk_apply_report(report);
        // Nothing goes for what a room said before, one report a line of it;
        // its reading's end looks.
        if seat.is_some_and(|seat| self.desk_taking_over(seat)) {
            return changed;
        }
        if self.desk_dispatch() {
            self.save_desk();
            self.compose_desk();
            return true;
        }
        changed
    }

    /// The thread a word about `agent` goes to: the one in a seat that runs
    /// it, else the newest that runs it.
    fn desk_agent_thread(&self, agent: AdapterId) -> Option<u64> {
        let runs = |thread: u64| {
            self.desk
                .threads
                .line(thread)
                .is_some_and(|line| line.agent == Some(agent))
                && self.desk.threads.body(thread).is_some()
        };
        self.desk
            .seats
            .iter()
            .find_map(|(_, seat)| seat.thread.filter(|thread| runs(*thread)))
            .or_else(|| {
                self.desk
                    .threads
                    .lines()
                    .rev()
                    .filter(|line| runs(line.number))
                    .max_by_key(|line| {
                        (
                            line.has_own_work(),
                            line.last_at_ms,
                            !line.is_conversation(),
                        )
                    })
                    .map(|line| line.number)
            })
    }

    /// The turn running in `seat` under tag `tag`.
    fn desk_turn_mut(&mut self, seat: usize, tag: u64) -> Option<&mut Turn> {
        self.desk
            .seats
            .get_mut(seat)?
            .turn
            .as_mut()
            .filter(|turn| turn.tag == tag)
    }

    fn desk_seat_thread(&self, seat: usize) -> Option<u64> {
        self.desk.seats.get(seat)?.thread
    }

    fn desk_apply_report(&mut self, report: Report) -> bool {
        match report {
            Report::Availability(states) => {
                let mut changed = false;
                for (adapter, state, detail) in states {
                    let was = self.desk.agents.get(&adapter).map(|(state, _)| *state);
                    // An install that ended without the agent is said in
                    // the thread that runs it, where its start was.
                    if was == Some(DeskAgentState::Preparing)
                        && (!self.desk.model_reads.installing(adapter)
                            || self.desk.threads.lines().any(|line| {
                                self.desk_next_agent(line) == Some(adapter) && self.desk_goes(line)
                            }))
                        && matches!(
                            state,
                            DeskAgentState::InstallFailed | DeskAgentState::NodeMissing
                        )
                        && let Some(thread) = self.desk_agent_thread(adapter)
                    {
                        self.push_notice(
                            thread,
                            DeskNotice::InstallFailed,
                            Some(adapter),
                            detail.clone(),
                        );
                    }
                    let entry = (state, detail);
                    if self.desk.agents.get(&adapter) != Some(&entry) {
                        self.desk.agents.insert(adapter, entry);
                        changed = true;
                    }
                }
                if !changed {
                    return false;
                }
                self.desk_bots_ready();
                self.compose_agent_commands();
            }
            Report::Installing { adapter, asked } => {
                self.desk
                    .agents
                    .insert(adapter, (DeskAgentState::Preparing, None));
                // A message's fetch said its start in its thread already
                // (`desk_fetch_adapter`); a `다시 받기` the operator pressed
                // is answered where it was pressed.
                if asked && let Some(thread) = self.desk_agent_thread(adapter) {
                    self.push_preparing(thread, adapter);
                }
            }
            Report::Unread {
                adapter,
                why,
                detail,
            } => {
                match detail {
                    Some(detail) => {
                        let detail = crate::desk::cut_text(&detail, UNREAD_DETAIL_BYTES);
                        self.desk.unread_detail.insert(adapter, detail)
                    }
                    None => self.desk.unread_detail.remove(&adapter),
                };
                if self.desk.unread.get(&adapter) == Some(&why) {
                    return false;
                }
                self.desk.unread.insert(adapter, why);
                self.compose_agent_commands();
                return true;
            }
            Report::Commands {
                adapter,
                commands,
                read,
            } => {
                self.desk.unread.remove(&adapter);
                self.desk.unread_detail.remove(&adapter);
                let marked = match read {
                    Some(read) => {
                        self.agent_commands.read_marks.insert(adapter, read.clone()) != Some(read)
                    }
                    None => false,
                };
                if self.agent_commands.lists.get(&adapter) == Some(&commands.commands) {
                    // A list read again unchanged keeps when it was read.
                    if marked {
                        self.save_agent_commands();
                    }
                    self.compose_agent_commands();
                    return false;
                }
                if commands.cut > 0 {
                    crate::diagnostic!(json!({
                        "component": "desk",
                        "kind": "desk.commands_cut",
                        "adapter": adapter.as_str(),
                        "kept": commands.commands.len(),
                        "cut": commands.cut,
                    }));
                }
                self.agent_commands.lists.insert(adapter, commands.commands);
                self.save_agent_commands();
                self.compose_agent_commands();
                return true;
            }
            Report::Seat(seat, report) => {
                let changed = self.desk_apply_seat_report(seat, report);
                self.desk_items_again(seat, false);
                return changed;
            }
        }
        self.compose_desk();
        true
    }

    /// What the runner of `seat` learned of its process. A report of a turn
    /// or a process the seat already let go (it was ended, the seat closed,
    /// another thread or `다시 시작` took it, Hide Bot was turned off)
    /// changes nothing of what the seat holds now, the identity of the
    /// thread sitting there included (D-06).
    fn desk_apply_seat_report(&mut self, seat: usize, report: SeatReport) -> bool {
        let current = match report.answers() {
            Some(seat::Answers::Open(tag)) => {
                self.desk_turn_tag(seat) == Some(tag)
                    || self.desk.seats.get(seat).and_then(|held| held.opening) == Some(tag)
            }
            Some(seat::Answers::Process(grant)) => {
                self.desk.seats.get(seat).and_then(|held| held.grant) == Some(grant)
            }
            None => true,
        };
        if !current {
            return false;
        }
        if let SeatReport::Opened { tag, adapter, .. }
        | SeatReport::OpenFailed {
            turn: tag, adapter, ..
        } = &report
        {
            let profile = self
                .desk
                .seats
                .get(seat)
                .and_then(|held| held.profile.as_deref());
            if !self.desk.model_reads.accepts(*tag, *adapter, profile) {
                return false;
            }
        }
        let before = self.desk_taking_over(seat);
        if matches!(
            report,
            SeatReport::Ended { .. } | SeatReport::OpenFailed { .. }
        ) {
            if let SeatReport::OpenFailed { turn, error, .. } = &report {
                self.desk.model_reads.ended(*turn, Some(error));
            }
            self.desk_reading_over(seat);
        }
        match report {
            SeatReport::Permission { .. } if before => {
                self.desk_asked_before(seat, report);
                return false;
            }
            SeatReport::Before { heard, .. } => {
                if !self.desk_heard_before(seat, heard) {
                    return false;
                }
            }
            SeatReport::Starting { .. } => {
                if let Some(held) = self.desk.seats.get_mut(seat) {
                    held.host.state = Some(DeskHostState::Starting);
                }
            }
            SeatReport::MemoryGiven(given) => {
                // Recorded by the thread a pane's receipts go to, as a hook's
                // session-start index is (B25); nothing on screen moves.
                let device = self.node.as_str().to_owned();
                self.record_memory_receipts(&device, vec![given]);
                return false;
            }
            SeatReport::Bound { grant, .. } => {
                // The process's identity acts from its bind, so the hooks
                // its session start runs are answered (D-06, ADR 0068).
                if let Some(held) = self.desk.seats.get_mut(seat) {
                    held.grant = Some(grant);
                }
            }
            SeatReport::Choices { grant: _, choices } => {
                let Some(held) = self.desk.seats.get(seat) else {
                    return false;
                };
                let Some((adapter, _)) = held.session.as_ref() else {
                    return false;
                };
                if held.profile_version
                    != self.desk_profile_version(*adapter, held.profile.as_deref())
                    || !self.learn_choices(*adapter, held.profile.clone(), &choices, true)
                {
                    return false;
                }
                self.save_desk();
            }
            SeatReport::Opened {
                tag,
                adapter,
                session_id,
                resume_failed,
                choices,
                steers,
                grant,
            } => {
                let Some(held) = self.desk.seats.get_mut(seat) else {
                    return false;
                };
                held.steers = steers;
                held.reopens = false;
                held.left = false;
                if held.opening == Some(tag) {
                    held.opening = None;
                }
                // A process opened ahead of its message rests until it comes
                // (mission-132).
                held.host = Host {
                    state: Some(if held.turn.is_some() {
                        DeskHostState::Thinking
                    } else {
                        DeskHostState::Ready
                    }),
                    detail: None,
                    open: true,
                };
                // The process's identity, which acts from its bind (D-06).
                held.grant = Some(grant);
                held.session = Some((adapter, session_id.clone()));
                held.rss_bytes = None;
                // A new session whose first message is a command is not told
                // the guide yet; it is kept to load again once it is, as is
                // one opened ahead of any message (mission-132).
                let command = held
                    .turn
                    .as_ref()
                    .is_none_or(|turn| turn.kind == hide_desk::commands::Kind::Command);
                held.untold = None;
                let thread = held.thread;
                // A bot's box's process for a new post has no thread to keep
                // its session yet: the post's thread takes it with the seat.
                if thread.is_none() {
                    held.untold = Some((adapter, session_id.clone()));
                }
                let opened_in = held.profile.clone();
                let opened_version = held.profile_version;
                self.desk
                    .agents
                    .insert(adapter, (DeskAgentState::Ready, None));
                // The reader leaves an agent with a session open alone, since
                // the session sends its list. One that opened with no list
                // kept has sent none, which is what is known of it from now
                // (an older failure is of a start that opened nothing) until
                // it sends one: nothing else would ever say so, and its test
                // would wait for good once the session closed.
                if !self.agent_commands.lists.contains_key(&adapter) {
                    self.desk.unread_detail.remove(&adapter);
                    self.desk
                        .unread
                        .insert(adapter, crate::model::DeskCommandsUnread::NoList);
                    self.compose_agent_commands();
                }
                // The session of the agent the operator chose for the
                // thread opened: only now does the thread move to it
                // (mission-163 switch).
                if let Some(thread) = thread
                    && self.desk.threads.line(thread).is_some_and(|line| {
                        line.switch.as_ref().is_some_and(|switch| {
                            switch.agent == Some(adapter) && switch.profile == opened_in
                        })
                    })
                {
                    self.desk_switch_opened(thread);
                }
                // A session opened in another profile than the thread's now
                // (switched while it opened) is another account's: the thread
                // keeps none of it, and its next turn opens in its own
                // profile (mission-132). So is one of another agent than
                // the thread's, whose choice was dropped while it opened.
                if let Some(thread) = thread
                    && let Some(line) = self.desk.threads.line_mut(thread)
                    && line.profile == opened_in
                    && line.agent.is_none_or(|agent| agent == adapter)
                {
                    let new = resume_failed || line.session.is_none();
                    if new && command {
                        line.session = None;
                        if let Some(held) = self.desk.seats.get_mut(seat) {
                            held.untold = Some((adapter, session_id));
                        }
                    } else {
                        line.session = Some(session_id);
                    }
                    // A new session holds nothing of the context before it.
                    if new {
                        self.desk.threads.set_context(thread, None);
                    }
                    // This process's record speaks for the thread from now.
                    self.desk.threads.bind_choice(thread, grant);
                    self.forget_stopped(thread);
                    if resume_failed {
                        self.push_notice(thread, DeskNotice::ResumeFailed, Some(adapter), None);
                    }
                    self.desk.threads.changed(thread);
                }
                // The mission the thread in this seat conducts names the
                // session this seat opened, in whichever profile: a turn
                // under way after a switch runs in it, and the thread's next
                // open, in its own profile, is followed again. Only this
                // seat's own thread is moved.
                if let Some(thread) = thread {
                    self.follow_thread_conductor(thread);
                }
                if opened_version == self.desk_profile_version(adapter, opened_in.as_deref()) {
                    let requested = self.desk.model_reads.answered(
                        tag,
                        choices
                            .model
                            .as_ref()
                            .is_none_or(|one| one.values.is_empty()),
                    );
                    self.learn_choices(adapter, opened_in, &choices, !requested);
                } else {
                    self.desk.model_reads.unavailable(tag);
                }
                self.save_desk();
                // An open session has its list, empty until the agent sends
                // one: the `/` menu no longer waits for it.
                self.agent_commands.lists.entry(adapter).or_default();
                // An open proves no sign-in and frees no held thread
                // (`desk_signed_in`).
                // The memory every seat holds is read again with a new
                // process; this seat's runner measures itself (D-07).
                self.desk_measure_seats(seat);
            }
            SeatReport::OpenFailed {
                adapter,
                error,
                turn,
            } if self.desk_turn_tag(seat) != Some(turn) => {
                // The open a preload ordered (mission-132): no message of
                // the operator's waited on it.
                crate::diagnostic!(json!({
                    "component": "desk",
                    "kind": "desk.open_failed",
                    "adapter": adapter.as_str(),
                    "seat": seat,
                    "preloaded": true,
                    "detail": match &error {
                        OpenError::Login => "login".to_owned(),
                        OpenError::Failed(detail) | OpenError::Refused(detail) => detail.clone(),
                    },
                }));
                if let Some(held) = self.desk.seats.get_mut(seat)
                    && !held.host.open
                {
                    held.grant = None;
                }
                self.desk_preload_failed(seat, "open_failed");
            }
            SeatReport::OpenFailed {
                adapter,
                error,
                turn,
            } => {
                // The agent never took the turn's message: it goes back first
                // in its thread's line and the turn ends, and the thread is
                // held until the operator sends to it again or restarts it.
                let thread = self
                    .desk
                    .seats
                    .get(seat)
                    .and_then(|held| held.turn.as_ref())
                    .filter(|running| running.tag == turn)
                    .map(|running| running.thread);
                // A process that never opened its session took its identity
                // with it; one refused after its open still ends with it.
                if let Some(held) = self.desk.seats.get_mut(seat)
                    && !held.host.open
                {
                    held.grant = None;
                }
                if error == OpenError::Login
                    && let Some(running) = self
                        .desk
                        .seats
                        .get(seat)
                        .and_then(|held| held.turn.as_ref())
                    && running.tag == turn
                    && !running.kept.read.results.is_empty()
                    && let Some(body) = self.desk.threads.body_mut(running.thread)
                {
                    // A refused sign-in never took the prompt. Its hold
                    // bars dispatch until sign-in or a change of agent.
                    for result in &mut body.conversation.results {
                        if running.kept.read.results.contains(&result.item) {
                            result.attempted = false;
                        }
                    }
                }
                self.desk_requeue_untaken(seat);
                self.desk_close_turn(seat, TurnOutcome::Cancelled);
                // An agent the operator chose that could not open leaves the
                // thread on its agent and session, held (mission-163 switch).
                let switched =
                    thread.is_some_and(|thread| self.desk_switch_failed(thread, adapter));
                // A bot automation's run reads its thread's sign-in refusal
                // when it follows the thread (`follow_bot_run`, B15).
                if let Some(line) = thread.and_then(|thread| self.desk.threads.line_mut(thread))
                    && !switched
                {
                    line.stopped = Some(if error == OpenError::Login {
                        ThreadStopped::SignIn
                    } else {
                        ThreadStopped::Process
                    });
                }
                // The account that refused: the seat's process opened in its
                // thread's profile (mission-132).
                let profile = self
                    .desk
                    .seats
                    .get(seat)
                    .and_then(|held| held.profile.clone());
                if error == OpenError::Login {
                    self.desk.sign_in.insert((adapter, profile.clone()), false);
                }
                // A refusal's words are for the operator: they are said on a
                // failed line of their own, above the one that restarts the
                // thread.
                let said = matches!(error, OpenError::Refused(_));
                // A sign-in the agent asked for leaves its state as it is: the
                // bar's sign-in word is this refusal (`Desk::sign_in`), which
                // goes before Settings' read of the agent (D-81).
                let (state, notice, detail) = match error {
                    // A profile's account names its profile; its sign-in is
                    // Settings' (mission-132).
                    OpenError::Login => (
                        self.desk
                            .agents
                            .get(&adapter)
                            .map_or(DeskAgentState::Ready, |(state, _)| *state),
                        if profile.is_some() {
                            DeskNotice::ProfileLoginNeeded
                        } else {
                            DeskNotice::LoginNeeded
                        },
                        Some(match profile.as_deref() {
                            Some(id) => self.desk_profile_name(adapter, id),
                            None => adapter.login_command(),
                        }),
                    ),
                    OpenError::Failed(detail) | OpenError::Refused(detail) => {
                        crate::diagnostic!(json!({
                            "component": "desk",
                            "kind": "desk.open_failed",
                            "adapter": adapter.as_str(),
                            "seat": seat,
                            "thread": thread,
                            "detail": detail,
                        }));
                        if let Some(held) = self.desk.seats.get_mut(seat) {
                            held.host = Host {
                                state: Some(DeskHostState::Stopped),
                                detail: Some(detail.clone()),
                                open: false,
                            };
                        }
                        if let Some(thread) = thread {
                            // The agent picked could not open: the thread is
                            // still on its own agent, which did not stop
                            // (mission-163 verify).
                            if switched {
                                self.push_notice(
                                    thread,
                                    DeskNotice::SwitchFailed,
                                    Some(adapter),
                                    None,
                                );
                            } else {
                                if said {
                                    self.push_notice(
                                        thread,
                                        DeskNotice::TurnFailed,
                                        Some(adapter),
                                        Some(detail.clone()),
                                    );
                                }
                                self.push_notice(
                                    thread,
                                    DeskNotice::HostStopped,
                                    Some(adapter),
                                    Some(detail),
                                );
                            }
                        }
                        self.save_desk();
                        self.compose_desk();
                        return true;
                    }
                };
                let kept = if matches!(
                    notice,
                    DeskNotice::LoginNeeded | DeskNotice::ProfileLoginNeeded
                ) {
                    self.desk
                        .agents
                        .get(&adapter)
                        .and_then(|(_, kept)| kept.clone())
                } else {
                    detail.clone()
                };
                self.desk.agents.insert(adapter, (state, kept));
                if let Some(held) = self.desk.seats.get_mut(seat) {
                    held.host = Host {
                        state: Some(DeskHostState::Idle),
                        ..Host::default()
                    };
                }
                if let Some(thread) = thread {
                    if switched {
                        self.push_notice(thread, DeskNotice::SwitchFailed, Some(adapter), None);
                    } else {
                        self.push_notice(thread, notice, Some(adapter), detail);
                    }
                }
            }
            SeatReport::OwnTurn {
                tag, adapter, line, ..
            } => {
                if !self.desk_own_turn(seat, tag, adapter, line) {
                    return false;
                }
            }
            SeatReport::Handed {
                message, steered, ..
            } => {
                if !self.desk_handed(seat, message, steered) {
                    return false;
                }
            }
            SeatReport::Prompted { tag } => {
                if before {
                    self.desk_turn_found(seat);
                }
                let Some(turn) = self.desk_turn_mut(seat, tag) else {
                    return false;
                };
                turn.prompted = true;
                let (thread, read) = (turn.thread, !turn.kept.read.is_empty());
                if let Some(line) = self.desk.threads.line_mut(thread)
                    && let Some(mark) = line.turn.as_mut()
                {
                    mark.prompted = true;
                    line.unheard = None;
                    self.desk.threads.save_line();
                }
                if let Some(body) = self.desk.threads.body_mut(thread)
                    && read
                    && !body.given.is_empty()
                {
                    body.given = Default::default();
                    self.desk.threads.save_body(thread);
                }
                return false;
            }
            SeatReport::Text { tag, text } => {
                let Some(turn) = self.desk_turn_mut(seat, tag) else {
                    return false;
                };
                // Words said before this Hide came have no time of their own:
                // they stand from the turn's start.
                let now = (!before).then(crate::links::now_ms);
                turn.first_text_at_ms.get_or_insert(now);
                if turn.cut {
                    return false;
                }
                turn.lines.words(
                    now.unwrap_or(turn.started_at_ms),
                    turn.answer.settled(),
                    text.starts_with('\n'),
                );
                let room = MAX_REPLY_BYTES.saturating_sub(turn.answer.written());
                if text.len() > room {
                    let mut end = room;
                    while !text.is_char_boundary(end) {
                        end -= 1;
                    }
                    turn.answer.push(&text[..end]);
                    turn.cut = true;
                } else {
                    turn.answer.push(&text);
                }
                self.compose_desk_live();
                return true;
            }
            SeatReport::Step { tag, step } => {
                let Some(turn) = self.desk_turn_mut(seat, tag) else {
                    return false;
                };
                let now = step.map(Into::into);
                if turn.now == now {
                    return false;
                }
                turn.now = now;
                self.compose_desk_live();
                return true;
            }
            SeatReport::Waited { tag, subagents } => {
                let Some(turn) = self.desk_turn_mut(seat, tag) else {
                    return false;
                };
                if turn.waited == subagents {
                    return false;
                }
                turn.waited = subagents;
                let thread = turn.thread;
                self.desk.threads.moved(thread);
                self.compose_desk_threads();
                return true;
            }
            SeatReport::Call { tag, call } => {
                let Some(turn) = self.desk_turn_mut(seat, tag) else {
                    return false;
                };
                if !turn.lines.call(turn.answer.settled(), call) {
                    return false;
                }
                self.compose_desk_live();
                return true;
            }
            SeatReport::Background { tag, line } => {
                if let Some(turn) = self.desk_turn_mut(seat, tag) {
                    if !turn.lines.background(line, turn.answer.settled()) {
                        return false;
                    }
                    self.compose_desk_live();
                    return true;
                }
                // A read that lands after the turn closed goes to the reply it left.
                let Some((thread, reply, words)) = self
                    .desk
                    .ended
                    .iter()
                    .find(|ended| ended.tag == tag)
                    .and_then(|ended| Some((ended.thread, ended.reply?, ended.words.clone())))
                else {
                    return false;
                };
                let Some(body) = self.desk.threads.body_mut(thread) else {
                    return false;
                };
                if !body.conversation.background(reply, words, line) {
                    return false;
                }
                self.desk.threads.changed(thread);
            }
            SeatReport::Running { work, idle, .. } => {
                let Some(held) = self.desk.seats.get_mut(seat) else {
                    return false;
                };
                held.idle_since_ms = match idle {
                    true => held.idle_since_ms.or_else(|| Some(crate::links::now_ms())),
                    false => None,
                };
                if held.running == work {
                    return false;
                }
                held.running = work;
                let Some(thread) = held.thread else {
                    return false;
                };
                self.desk.threads.moved(thread);
                self.compose_desk_threads();
                return true;
            }
            SeatReport::Thought { tag, text } => {
                let Some(turn) = self.desk_turn_mut(seat, tag) else {
                    return false;
                };
                if !turn.lines.thought(turn.answer.settled(), &text) {
                    return false;
                }
                self.compose_desk_live();
                return true;
            }
            SeatReport::Usage { thread, usage, .. } => {
                if !self.desk.threads.set_context(thread, Some(usage)) {
                    return false;
                }
                // While its turn runs the live turn carries it, as often as
                // the agent tells it; otherwise the thread's page does, read
                // again once its row moves.
                let running = self
                    .desk
                    .seats
                    .get(seat)
                    .and_then(|held| held.turn.as_ref())
                    .is_some_and(|turn| turn.thread == thread);
                if running {
                    self.compose_desk_live();
                } else {
                    self.desk.threads.moved(thread);
                    self.compose_desk_threads();
                }
                return true;
            }
            SeatReport::Choice {
                grant,
                thread,
                choice,
            } => {
                if !self.desk.threads.set_choice(thread, grant, choice) {
                    return false;
                }
                // The thread's page carries it, read again once its row
                // moves.
                self.desk.threads.moved(thread);
                self.compose_desk_threads();
                return true;
            }
            SeatReport::AttachmentsGone { tag } => {
                // No agent received the message, and sending it again would
                // meet the same gone file: it stays in the conversation, its
                // words kept, with a line under it that it was not sent, and
                // the next waiting message goes once the worker's next report
                // ends the turn. The operator attaches the file again in a
                // new message.
                let Some((thread, agent)) = self
                    .desk_turn_mut(seat, tag)
                    .map(|turn| (turn.thread, turn.agent))
                else {
                    return false;
                };
                self.push_notice(thread, DeskNotice::AttachmentsGone, Some(agent), None);
            }
            SeatReport::TurnEnded { tag, outcome } => {
                let Some(held) = self.desk.seats.get(seat) else {
                    return false;
                };
                let Some(thread) = held
                    .turn
                    .as_ref()
                    .filter(|turn| turn.tag == tag)
                    .map(|turn| turn.thread)
                else {
                    return false;
                };
                // Whether the agent ended its turn on a plain refusal
                // without a word after it, cancelled or answered as its ACP
                // adapter tells it (Antigravity's ends answered), while an
                // agent that went on said so itself.
                let silent = matches!(
                    outcome,
                    TurnOutcome::Done | TurnOutcome::Silent | TurnOutcome::Cancelled
                ) && held.turn.as_ref().is_some_and(|turn| {
                    held.refusal
                        .as_ref()
                        .is_some_and(|refusal| !turn.cut && turn.answer.written() == refusal.said)
                });
                let asked = self.desk_asked_under_way(thread);
                let call = self.desk_guest_call(thread);
                self.desk_close_turn(seat, outcome);
                let Some(held) = self.desk.seats.get_mut(seat) else {
                    return false;
                };
                if held.host.open {
                    held.host.state = Some(DeskHostState::Ready);
                }
                // A message the operator queued speaks for them after a
                // plain refusal, so Hide Bot adds no words of its own before
                // it.
                let queued = self
                    .desk
                    .threads
                    .body(thread)
                    .is_some_and(|body| !body.queued.is_empty());
                let Some(held) = self.desk.seats.get_mut(seat) else {
                    return false;
                };
                // Told next by `desk_dispatch`, or dropped.
                held.refusal = held
                    .refusal
                    .take()
                    .filter(|refusal| refusal.text.is_some() || (silent && !queued))
                    .map(|refusal| Refusal {
                        due: true,
                        ..refusal
                    });
                if held.refusal.is_some() {
                    if let Some(asked) = asked {
                        self.desk_asked_goes_on(thread, asked);
                    }
                    // The call it was on is answered by the turn that goes on.
                    if let Some((host, item)) = call {
                        self.desk_call_ends(host, item, None);
                    }
                }
                // The seat measured itself at the turn's end; every other
                // seat is measured again with it (D-07).
                self.desk_measure_seats(seat);
            }
            SeatReport::Measured {
                grant: _,
                rss_bytes,
            } => {
                let Some(held) = self.desk.seats.get_mut(seat) else {
                    return false;
                };
                held.rss_bytes = Some(rss_bytes);
                // The total as it stands after this measure, over the seats
                // whose process was measured.
                crate::diagnostic!(json!({
                    "component": "desk",
                    "kind": "desk.memory_total",
                    "seat": seat,
                    "bytes": self.desk.seats.rss_total(|n| self.desk.threads.exempt(n)),
                    "seats": self.desk.seats.measured(),
                }));
                // Past the total, `desk_dispatch` closes the quietest seat.
                return false;
            }
            SeatReport::Permission {
                grant: _,
                rpc_id,
                options,
                card,
                hide_line,
            } => {
                let allow_once = permission::allow_once(&options).map(str::to_owned);
                let Some(thread) = self.desk_seat_thread(seat) else {
                    return false;
                };
                // The agent that asks is the one the seat runs, which a
                // switch can leave apart from the line's (mission-163): its
                // own permission answers, never another agent's. One a
                // definition file adds is asked for each time, whether or not
                // the catalog has a row for its panes.
                let running = self.desk.seats.get(seat).and_then(|held| {
                    held.turn
                        .as_ref()
                        .map(|turn| turn.agent)
                        .or_else(|| held.session.as_ref().map(|(agent, _)| *agent))
                });
                let answered = hide_line
                    || running
                        .or_else(|| self.desk.threads.line(thread).and_then(|line| line.agent))
                        .filter(|agent| agent.key().is_some())
                        .is_some_and(|agent| {
                            self.agent_permission(self.node.as_str(), agent.definition_id())
                                == crate::agent_permission::AgentPermission::Full
                        });
                if answered && let Some(allow_once) = allow_once {
                    self.order(Order::Seat(
                        seat,
                        SeatOrder::Answer {
                            rpc_id,
                            outcome: outcome(Some(&allow_once)),
                        },
                    ));
                    return false;
                }
                let kind = card_kind(card.kind);
                if self.desk_asked_refuses(seat, thread, &rpc_id, (kind, &card), &options) {
                    return false;
                }
                // A guest's card stands in the thread it takes part in
                // (PRD bot-to-bot-talk 5), answered there.
                let own = thread;
                let thread = self.desk_card_thread(thread);
                let Some(body) = self.desk.threads.body_mut(thread) else {
                    return false;
                };
                let id = body.conversation.next_id();
                body.conversation.push(DeskItem::Approval {
                    id,
                    card: kind,
                    command: card.command.clone(),
                    folder: card.folder,
                    reason: card.reason,
                    options: options.clone(),
                    state: DeskApprovalState::Waiting,
                    chosen: None,
                    answer: None,
                    refusal: None,
                    runs: card.runs,
                    plan_runs: card.plan_runs,
                    bot: None,
                });
                self.desk_mark_item(thread, id);
                let since_ms = crate::links::now_ms();
                self.desk_turn_keep(own, |kept| {
                    kept.card(TurnCard {
                        item: id,
                        since_ms,
                        request: rpc_id.clone(),
                    });
                });
                if own != thread {
                    self.desk.threads.save_body(own);
                }
                if let Some(held) = self.desk.seats.get_mut(seat) {
                    held.approvals.push(Approval {
                        item: id,
                        since_ms,
                        card: kind,
                        rpc_id,
                        options,
                        command: card.command,
                        kind: card.kind,
                    });
                }
                self.desk.threads.changed(thread);
            }
            SeatReport::Ended {
                cause,
                detail,
                turn,
                grant: _,
            } => {
                // A process the seat already let go was let go with its turn
                // and cards (review round 2, S1), and its end reaches no
                // further than the check above. The turn that ends with the process ends as the report says.
                // A turn started since, as `다시 시작` starts the next queued
                // message beside the old process's end, is not that
                // process's: the worker sends it to the next one.
                if let Some(TurnEnd { tag, outcome }) = turn
                    && self.desk_turn_tag(seat) == Some(tag)
                {
                    self.desk_close_turn(seat, outcome);
                }
                self.close_approvals(seat);
                self.forget_refusal(seat);
                let thread = self.desk_seat_thread(seat);
                let Some(held) = self.desk.seats.get_mut(seat) else {
                    return false;
                };
                held.untold = None;
                held.session = None;
                held.grant = None;
                held.rss_bytes = None;
                // Its work ended with it.
                let ran = !std::mem::take(&mut held.running).is_empty();
                if ran && let Some(thread) = thread {
                    self.desk.threads.moved(thread);
                }
                let Some(held) = self.desk.seats.get_mut(seat) else {
                    return false;
                };
                // A process opened ahead of a message that ended before any
                // came stops nothing of its thread's (mission-132).
                if held.turn.is_none() && held.preload.is_some() {
                    held.host = Host {
                        state: Some(DeskHostState::Idle),
                        ..Host::default()
                    };
                    let reason = cause.unexpected().unwrap_or("ended");
                    self.desk_preload_failed(seat, reason);
                } else if let Some(reason) = cause.unexpected() {
                    held.host = Host {
                        state: Some(DeskHostState::Stopped),
                        detail: detail.clone(),
                        open: false,
                    };
                    // The thread in the seat stops until `다시 시작` (D-11),
                    // unless a turn started since runs in the next process:
                    // a thread at work is not one that waits for a press.
                    let goes_on = held.turn.is_some();
                    if let Some(thread) = thread.filter(|_| !goes_on) {
                        let agent = self.desk.threads.line(thread).and_then(|line| line.agent);
                        if let Some(line) = self.desk.threads.line_mut(thread) {
                            line.stopped = Some(ThreadStopped::Process);
                        }
                        self.push_notice(thread, DeskNotice::HostStopped, agent, detail);
                        crate::diagnostic!(json!({
                            "component": "desk",
                            "kind": "desk.seat_closed",
                            "seat": seat,
                            "thread": thread,
                            "reason": reason,
                        }));
                    }
                } else {
                    held.host.open = false;
                    if held.turn.is_none() && held.host.state != Some(DeskHostState::Stopped) {
                        held.host.state = Some(DeskHostState::Idle);
                    }
                }
            }
        }
        self.compose_desk();
        // An open or an end moves what the working line and a box written
        // in say (mission-132).
        self.compose_desk_live();
        true
    }

    /// Keeps what the session offers to choose; the selection follows the
    /// session's current values where the operator chose none.
    fn learn_choices(
        &mut self,
        adapter: AdapterId,
        profile: Option<String>,
        choices: &Choices,
        teach: bool,
    ) -> bool {
        let mut known = self
            .known_choices(adapter, profile.as_deref())
            .unwrap_or_default();
        known.profile = profile.clone();
        known.profile_version = self.desk_profile_version(adapter, profile.as_deref());
        let before = known.clone();
        let list = |choice: &Choice| {
            choice
                .values
                .iter()
                .map(|(id, label)| DeskChoiceSnapshot {
                    id: id.clone(),
                    label: label.clone(),
                    runs: None,
                    cli_default: false,
                    default_effort: None,
                })
                .collect::<Vec<_>>()
        };
        if let Some(model) = &choices.model {
            known.model_config = Some(model.config_id.clone());
            known.models = list(model);
        }
        if let Some(effort) = &choices.effort {
            known.effort_config = Some(effort.config_id.clone());
            known.efforts = list(effort);
        }
        let taught = self.desk.stored.selection.clone();
        let selection = &mut self.desk.stored.selection;
        let mut changed = known != before;
        if teach && selection.agent == Some(adapter) && selection.profile == profile {
            for (current, chosen) in [
                (choices.model.as_ref(), &mut selection.model),
                (choices.effort.as_ref(), &mut selection.effort),
            ] {
                if let Some(value) = current.and_then(|choice| choice.current.clone())
                    && chosen.as_ref() != Some(&value)
                {
                    *chosen = Some(value);
                    changed = true;
                }
            }
        }
        let stored = &mut self.desk.stored;
        let list = if profile.is_some() {
            &mut stored.profile_choices
        } else {
            &mut stored.choices
        };
        list.retain(|(stored, choices)| *stored != adapter || choices.profile != profile);
        list.push((adapter, known));
        crate::desk::keep_newest_agents(list);
        if self.desk.stored.selection != taught {
            self.desk_preloads_taught(&taught);
        }
        changed
    }

    /// The list column folded to its rail or unfolded from the viewing
    /// column's tree head (`workspace_view`): the fold `desk_lane` keeps,
    /// saved and shown as that event's is; false when it already stood so.
    pub(super) fn desk_fold_list(&mut self, folded: bool) -> bool {
        if self.desk.stored.lane.list_folded == folded {
            return false;
        }
        self.desk.stored.lane.list_folded = folded;
        self.save_desk();
        self.compose_desk();
        true
    }

    /// Whether the store keeps the list column folded, for a test outside Desk's module.
    #[cfg(test)]
    pub(super) fn desk_list_folded(&self) -> bool {
        self.desk.stored.lane.list_folded
    }

    pub(super) fn save_desk(&self) {
        if let Some(store) = &self.desk.store {
            store.save(self.desk.stored.clone());
        }
    }

    /// [`Self::save_desk`], with the wait for that write; none with no store.
    pub(super) fn save_desk_written(&self) -> Option<crate::latest_file::Written> {
        Some(
            self.desk
                .store
                .as_ref()?
                .save_written(self.desk.stored.clone()),
        )
    }

    /// The `desk` section, a new `Arc` whenever it is composed.
    pub(in crate::runtime) fn compose_desk(&mut self) {
        if self.desk.worker.is_none() {
            return;
        }
        let catalog = self.desk_catalog();
        self.desk.catalog = catalog.clone();
        self.desk_projects_moved();
        let bots = self.desk_bots_snapshot();
        let own_agent = self.desk_bot_own(DEFAULT_BOT).agent;
        let desk = &self.desk;
        // An agent a bot's box or settings names is listed even switched
        // off, so the box says why it cannot go.
        let selected: Vec<AdapterId> = bots
            .iter()
            .flat_map(|bot| [bot.selection.agent, bot.agent])
            .flatten()
            .collect();
        // One of the catalog's is listed while it is switched on, whatever
        // its state. One a definition file adds is listed while it is
        // switched on and its program was found here, since most machines
        // have no program of a built-in file's (Hermes), so the bar names no
        // agent nobody put on this machine.
        let in_place = |id: AdapterId| {
            id.key().is_some()
                || desk
                    .agents
                    .get(&id)
                    .is_some_and(|(state, _)| *state != DeskAgentState::CliMissing)
        };
        let agents = catalog
            .into_iter()
            .filter(|agent| selected.contains(&agent.id) || (agent.enabled && in_place(agent.id)))
            .map(|agent| {
                let id = agent.id;
                let (state, detail) = if agent.enabled {
                    desk.agents
                        .get(&id)
                        .cloned()
                        .unwrap_or((DeskAgentState::Checking, None))
                } else {
                    (DeskAgentState::Off, None)
                };
                let known = self.known_choices(id, None).unwrap_or_default();
                DeskAgentSnapshot {
                    id,
                    model_list: Some(desk.model_reads.state(id, None)),
                    label: id.label().into_owned(),
                    state,
                    detail,
                    signed_in: self.desk_sign_in_word(id, None),
                    login_command: id.login_command(),
                    models: known
                        .models
                        .into_iter()
                        .map(|model| DeskChoiceSnapshot {
                            runs: agent.runs.get(&model.id).cloned(),
                            cli_default: agent.cli_default_model.as_ref() == Some(&model.id),
                            default_effort: agent.default_efforts.get(&model.id).cloned(),
                            ..model
                        })
                        .collect(),
                    efforts: known.efforts,
                    who: agent
                        .profiles
                        .as_ref()
                        .is_some_and(|profiles| !profiles.is_empty())
                        .then(|| self.built_in_who(self.node.as_str(), id.definition_id()))
                        .flatten(),
                    profiles: agent.profiles.map(|profiles| {
                        profiles
                            .into_iter()
                            .map(|mut profile| {
                                let of = Some(profile.id.as_str());
                                profile.login_blocked = self.desk_login_blocked(id, of);
                                profile.model_list = Some(desk.model_reads.state(id, of));
                                if let Some(known) = self.known_choices(id, of) {
                                    profile.models = known.models;
                                    profile.efforts = known.efforts;
                                }
                                profile
                            })
                            .collect()
                    }),
                }
            })
            .collect();
        self.snapshot.desk = Some(Arc::new(DeskSnapshot {
            selection: self.desk.stored.selection.clone(),
            agents,
            // What Settings shows as the default agent is the default bot's
            // own, which its copy in `desk.json` follows.
            settings: crate::model::DeskSettings {
                default_agent: own_agent,
                ..self.desk.stored.settings
            },
            lane: self.desk.stored.lane.clone(),
            bots,
            spoken_posts: true,
            bot_talk: true,
            thread_bots: crate::model::DESK_THREAD_BOTS_MAX,
            device_bots: self.desk_device_bots(),
        }));
        self.compose_desk_threads();
        // The section is composed once the worker stands.
        self.compose_agent_commands();
    }

    /// Desk's agents as the catalog says them now, in its order.
    fn desk_catalog(&self) -> Vec<CatalogAgent> {
        AdapterId::all()
            .map(|id| {
                let provider = self.catalog_provider(id.definition_id());
                CatalogAgent {
                    id,
                    enabled: self.desk_agent_on(id),
                    signed_in: provider.and_then(signed_in),
                    profiles: self.desk_agent_profiles(id),
                    runs: provider
                        .map(|provider| provider.model_runs.clone())
                        .unwrap_or_default(),
                    cli_default_model: provider
                        .and_then(|provider| provider.cli_default_model.clone()),
                    default_efforts: provider
                        .map(|provider| default_efforts(&provider.model_efforts))
                        .unwrap_or_default(),
                }
            })
            .collect()
    }

    /// The definition files were read, and `moved` says what that moved
    /// among the agents they add (`hide_desk::replace_added`). What was read
    /// of an agent is of the program its file started then, so a kind that
    /// is no agent now and one whose start moved (added, gone, or its
    /// `[acp] run` edited in place) keep none of it: the command list and
    /// read mark, why a read failed, and where its program was found. An
    /// edit of a name or a sign-in line alone keeps all of it, since the
    /// reader does not read the same program twice. The bar and the commands
    /// are composed again, and while Hide Bot is on a start that moved has
    /// every agent looked at again, so one a file just added is found and
    /// an edited one is read afresh. Whether the snapshot changed.
    pub(in crate::runtime) fn desk_agents_settled(
        &mut self,
        moved: &hide_desk::AddedMoved,
    ) -> bool {
        let stays = |agent: &AdapterId| agent.listed() && !moved.started.contains(agent);
        let kept = |commands: &crate::agent_commands::AgentCommands| {
            commands.lists.len() + commands.read_marks.len()
        };
        let before = kept(&self.agent_commands);
        self.agent_commands.lists.retain(|agent, _| stays(agent));
        self.agent_commands
            .read_marks
            .retain(|agent, _| stays(agent));
        self.desk.unread.retain(|agent, _| stays(agent));
        self.desk.unread_detail.retain(|agent, _| stays(agent));
        self.desk.lists_asked.retain(|agent| agent.listed());
        let dropped = kept(&self.agent_commands) != before;
        if dropped {
            self.save_agent_commands();
        }
        if dropped || moved.words {
            self.compose_agent_commands();
        }
        if self.desk.worker.is_none() || !moved.words {
            return dropped;
        }
        self.desk.agents.retain(|agent, _| stays(agent));
        // An agent added or gone moves the catalog, and a name alone moves
        // only what the bar says of its agent.
        self.desk_catalog_moved();
        self.compose_desk();
        if !moved.started.is_empty() && self.desk.stored.settings.enabled {
            self.order(self.desk_check(false));
        }
        true
    }

    /// This machine's kit or Hide AI's read of its agents moved: the bar is
    /// composed again when what it says of Desk's agents moved.
    pub(in crate::runtime) fn desk_catalog_moved(&mut self) {
        if self.desk.worker.is_none() {
            return;
        }
        let dropped = self.desk_drop_old_choices();
        let catalog = self.desk_catalog();
        if !dropped && catalog == self.desk.catalog {
            return;
        }
        // An agent switched on or off, or signed in or out, is looked at
        // again: the reader reads only the agents switched on, and a sign-in
        // reads again a list its sign-out left unread.
        let moved = reading(&catalog) != reading(&self.desk.catalog);
        let signed_in = self.desk_resume_accounts(&catalog);
        if ((moved || signed_in) && self.desk_dispatch()) || dropped {
            self.save_desk();
        }
        self.compose_desk();
        self.compose_agent_commands();
        if moved && self.desk.stored.settings.enabled {
            let (on, signed_out) = self.desk_reading(&catalog);
            self.order(Order::Lists {
                marks: self.agent_commands.read_marks.clone(),
                on: on.into_iter().collect(),
                signed_out: signed_out.into_iter().collect(),
            });
        }
    }

    /// What the reader reads ahead of the operator: the agents switched on
    /// that Hide Bot has used, one a thread runs or whose `/` menu the
    /// operator opened, so switching Hide Bot on starts no agent (PRD
    /// external-connections B44, letter-58854); and the agents the operator
    /// is signed out of.
    fn desk_reading(&self, catalog: &[CatalogAgent]) -> (BTreeSet<AdapterId>, BTreeSet<AdapterId>) {
        let (on, signed_out) = reading(catalog);
        let used: BTreeSet<AdapterId> = self
            .desk
            .threads
            .lines()
            .filter_map(|line| line.agent)
            .chain(self.desk.lists_asked.iter().copied())
            .collect();
        (on.intersection(&used).copied().collect(), signed_out)
    }

    /// `agent` is one the reader reads from now on (B44): the operator
    /// opened its `/` menu, or asked the catalog how an agent a definition
    /// file adds did in its test. The first ask on an agent no thread runs
    /// hands the reader the agents it reads again, which reads this one;
    /// whether that started a read.
    pub(in crate::runtime) fn desk_read_asked(&mut self, agent: AdapterId) -> bool {
        if !self.desk.lists_asked.insert(agent) {
            return false;
        }
        let (on, signed_out) = self.desk_reading(&self.desk_catalog());
        self.order(Order::Lists {
            marks: self.agent_commands.read_marks.clone(),
            on: on.into_iter().collect(),
            signed_out: signed_out.into_iter().collect(),
        });
        true
    }

    /// How `agent`, one a definition file adds, did in its test (mission-164):
    /// whether it opens a session over what its file's `[acp] run` starts,
    /// which is the read of its commands (`desk/lists.rs`), a session that
    /// opened having passed with a list or with none. The newest read
    /// decides, then a list kept from an earlier one, then a session of its
    /// own open now.
    pub(in crate::runtime) fn acp_test(&self, agent: AdapterId) -> AcpTest {
        use crate::model::DeskCommandsUnread as Why;
        if !self.desk.stored.settings.enabled || self.desk.worker.is_none() {
            return AcpTest::Untested(Untested::BotOff);
        }
        let detail = || {
            self.desk
                .agents
                .get(&agent)
                .and_then(|(_, detail)| detail.clone())
        };
        match self.desk_agent_state(agent) {
            DeskAgentState::Ready => {}
            // Nothing was tried: there is no program to start.
            DeskAgentState::CliMissing => {
                return AcpTest::Untested(Untested::Missing(
                    detail().unwrap_or_else(|| agent.as_str().to_owned()),
                ));
            }
            DeskAgentState::Off if agent.listed() => {
                return AcpTest::Untested(Untested::SwitchedOff);
            }
            DeskAgentState::Off => {
                return AcpTest::Untested(Untested::NoAcp);
            }
            DeskAgentState::Checking
            | DeskAgentState::NotFetched
            | DeskAgentState::Preparing
            | DeskAgentState::NodeMissing
            | DeskAgentState::InstallFailed => return AcpTest::Pending,
        }
        match self.desk.unread.get(&agent) {
            Some(Why::NoList) => AcpTest::Passed,
            Some(Why::SignIn) => AcpTest::Failed(format!(
                "it asks for a sign-in before it opens a session ({})",
                agent.login_command()
            )),
            Some(Why::Failed) => AcpTest::Failed(
                self.desk
                    .unread_detail
                    .get(&agent)
                    .cloned()
                    .unwrap_or_else(|| "its session did not open".to_owned()),
            ),
            Some(Why::Reading | Why::NotInstalled | Why::AgentOff | Why::DeskOff) => {
                AcpTest::Pending
            }
            None if self.agent_commands.lists.contains_key(&agent)
                || self.desk_session_open(agent) =>
            {
                AcpTest::Passed
            }
            None => AcpTest::Pending,
        }
    }

    /// Whether `agent`'s program was found on this machine by Hide Bot's
    /// last look; never while Hide Bot is off, when it looks at none.
    pub(in crate::runtime) fn desk_agent_found(&self, agent: AdapterId) -> bool {
        self.desk
            .agents
            .get(&agent)
            .is_some_and(|(state, _)| *state != DeskAgentState::CliMissing)
    }

    /// Settings › Agents' 다시 시험 on an agent a definition file adds: its
    /// last failure is forgotten, every agent's program looked for again and
    /// it read once more, as `다시 시작` and the `/` menu ask. False while
    /// Hide Bot is off, which starts no agent.
    pub(in crate::runtime) fn desk_agent_retest(&mut self, agent: AdapterId) -> bool {
        if !self.desk.stored.settings.enabled || self.desk.worker.is_none() {
            return false;
        }
        self.desk.unread.remove(&agent);
        self.desk.unread_detail.remove(&agent);
        self.desk.lists_asked.remove(&agent);
        self.desk_read_asked(agent);
        self.order(self.desk_check(true));
        self.compose_agent_commands();
        true
    }

    /// Whether a thread on `agent` has a session open in its seat.
    fn desk_session_open(&self, agent: AdapterId) -> bool {
        self.desk.seats.iter().any(|(_, seat)| {
            seat.host.open
                && seat.thread.is_some_and(|number| {
                    self.desk
                        .threads
                        .lines()
                        .any(|line| line.number == number && line.agent == Some(agent))
                })
        })
    }

    /// The look at every agent Desk orders: with the last reads ahead, the
    /// agents switched on, whose commands are read, and those the operator
    /// is signed out of (`desk/lists.rs`); `retry` when the operator asked
    /// for it, so a failed read is tried once more.
    fn desk_check(&self, retry: bool) -> Order {
        let (on, signed_out) = self.desk_reading(&self.desk_catalog());
        Order::Check {
            marks: self.agent_commands.read_marks.clone(),
            on: on.into_iter().collect(),
            signed_out: signed_out.into_iter().collect(),
            retry,
        }
    }

    /// Whether `agent` is switched on on the core's own machine: one of the
    /// catalog's by its row of this machine's kit (D-79); one a definition
    /// file adds while that file names `[acp]`, which is what lists it, and
    /// the operator has not switched it off in Settings › Agents, which the
    /// same kit record keeps (mission-164); and never a kind this Hide does
    /// not talk to.
    fn desk_agent_on(&self, agent: AdapterId) -> bool {
        match agent.key() {
            Some(_) => self
                .catalog_kit_agent(self.node.as_str(), agent.definition_id())
                .is_some_and(|row| row.enabled),
            None => agent.listed() && self.added_agent_on(agent.as_str()),
        }
    }

    /// Whether a box, a thread or a bot may be moved to `agent`: one Hide
    /// Bot lists that is not switched off. A kind no agent is listed for is
    /// never offered, whatever this machine's agent check is doing, since
    /// [`Self::desk_agent_state`] answers `checking` for every kind until
    /// the first check answers.
    pub(in crate::runtime) fn desk_agent_offered(&self, agent: AdapterId) -> bool {
        agent.listed() && self.desk_agent_state(agent) != DeskAgentState::Off
    }

    /// Whether Desk can talk to `agent` now: `checking` while this machine's
    /// first agent check since launch is still outstanding (the kit busy
    /// with no check answered; a missed automation post placed then waits for
    /// it in the seat line), `off` when it is not switched on in the catalog,
    /// which includes a kit that is unavailable or refused, else what the
    /// worker last found.
    fn desk_agent_state(&self, agent: AdapterId) -> DeskAgentState {
        // A check that answered leaves agent rows, or says why there are none.
        if self.kit_states.get(self.node.as_str()).is_some_and(|kit| {
            kit.busy && kit.agents.is_empty() && kit.unavailable.is_none() && kit.refused.is_none()
        }) {
            return DeskAgentState::Checking;
        }
        if !self.desk_agent_on(agent) {
            return DeskAgentState::Off;
        }
        self.desk
            .agents
            .get(&agent)
            .map_or(DeskAgentState::Checking, |(state, _)| *state)
    }

    /// Every Desk section but the reply being written.
    pub(in crate::runtime) fn compose_desk_sections(&mut self) {
        self.compose_desk();
        self.compose_desk_jobs();
        self.compose_desk_mentions();
    }

    /// Why each of Desk's agents with no list has none: Desk is off, the
    /// agent is switched off in Settings › Agents or not in place on this
    /// machine, its read is under way or waits, or the read's own answer.
    pub(super) fn desk_commands_unread(
        &self,
    ) -> BTreeMap<AdapterId, crate::model::DeskCommandsUnread> {
        use crate::model::DeskCommandsUnread as Why;
        let enabled = self.desk.stored.settings.enabled;
        AdapterId::all()
            .filter(|agent| !self.agent_commands.lists.contains_key(agent))
            .map(|agent| {
                let why = if !enabled {
                    Why::DeskOff
                } else {
                    match self.desk_agent_state(agent) {
                        DeskAgentState::Off => Why::AgentOff,
                        DeskAgentState::CliMissing => Why::NotInstalled,
                        DeskAgentState::NodeMissing | DeskAgentState::InstallFailed => Why::Failed,
                        DeskAgentState::Ready => self
                            .desk
                            .unread
                            .get(&agent)
                            .copied()
                            .unwrap_or(Why::Reading),
                        DeskAgentState::Checking
                        | DeskAgentState::NotFetched
                        | DeskAgentState::Preparing => Why::Reading,
                    }
                };
                (agent, why)
            })
            .collect()
    }

    /// Thread `thread`'s item `id` came while its turn ran: its reply keeps
    /// where (`DeskTurnLine::Item`), so the screen draws it there among the
    /// turn's words and calls rather than above them.
    pub(in crate::runtime) fn desk_mark_item(&mut self, thread: u64, id: u64) {
        let Some(seat) = self.desk.seats.of(thread) else {
            return;
        };
        if let Some(turn) = self
            .desk
            .seats
            .get_mut(seat)
            .and_then(|seat| seat.turn.as_mut())
            .filter(|turn| turn.thread == thread)
        {
            let item = TurnItem {
                id,
                words: turn.answer.settled(),
                lines: turn.lines.placed(),
            };
            turn.lines.item(item.words, id);
            self.desk_turn_keep(thread, |kept| kept.item(item));
            self.compose_desk_live();
        }
    }

    /// Changes what only Hide knows of the turn under way in thread
    /// `thread`, and keeps it with the thread's words, which the caller
    /// saves; whether a turn runs there.
    fn desk_turn_keep(&mut self, thread: u64, change: impl FnOnce(&mut TurnKept)) -> bool {
        let Some(turn) = self
            .desk
            .seats
            .of(thread)
            .and_then(|seat| self.desk.seats.get_mut(seat))
            .and_then(|seat| seat.turn.as_mut())
            .filter(|turn| turn.thread == thread)
        else {
            return false;
        };
        change(&mut turn.kept);
        if let Some(body) = self.desk.threads.body_mut(thread) {
            body.turn = Some(Box::new(turn.kept.clone()));
        }
        true
    }

    /// The `desk_live` section: one reply being written per running turn,
    /// by its thread, never stored.
    fn compose_desk_live(&mut self) {
        if self.desk.worker.is_none() {
            return;
        }
        let threads = self
            .desk
            .seats
            .iter()
            .filter_map(|(_, seat)| Some((seat.turn.as_ref()?, !seat.host.open)))
            .map(|(turn, loading)| {
                let context = self.desk.threads.context(turn.thread).map(Into::into);
                (turn.thread, live_turn(turn, loading, context))
            })
            .collect();
        let opening = self.desk_preloads_opening();
        self.snapshot.desk_live = Some(Arc::new(DeskLiveSnapshot { threads, opening }));
    }
}

/// A running turn as the screen draws it while it is written, with whether
/// its seat's process still opens and how full its thread's session context
/// is.
fn live_turn(
    turn: &Turn,
    loading: bool,
    context: Option<crate::model::DeskContextUsage>,
) -> DeskLiveTurn {
    DeskLiveTurn {
        text: turn.answer.text().to_owned(),
        started_at_ms: turn.started_at_ms,
        sent_at_ms: turn.sent_at_ms,
        loading,
        step: turn.now,
        lines: turn.lines.lines.clone(),
        lines_cut: turn.lines.cut,
        compactions: turn.lines.compactions.clone(),
        mentions: session_chips(&turn.answer),
        missions: mission_mentions(&turn.answer),
        automations: automation_mentions(&turn.answer),
        context,
    }
}

fn card_kind(kind: permission::CardKind) -> DeskCardKind {
    match kind {
        permission::CardKind::Command => DeskCardKind::Command,
        permission::CardKind::Edit => DeskCardKind::Edit,
        permission::CardKind::Read => DeskCardKind::Read,
        permission::CardKind::Other => DeskCardKind::Other,
    }
}

/// The kind of call a card of `kind` was made of ([`card_kind`]).
fn permission_kind(kind: DeskCardKind) -> permission::CardKind {
    match kind {
        DeskCardKind::Command => permission::CardKind::Command,
        DeskCardKind::Edit => permission::CardKind::Edit,
        DeskCardKind::Read => permission::CardKind::Read,
        DeskCardKind::Other => permission::CardKind::Other,
    }
}

/// The automations `answer` names so far.
fn automation_mentions(answer: &hide_desk::Answer) -> Vec<crate::model::DeskAutomationMention> {
    answer
        .automations()
        .iter()
        .map(|(id, name)| crate::model::DeskAutomationMention {
            id: id.clone(),
            name: name.clone(),
        })
        .collect()
}

/// The sessions `answer` names so far, as its chips.
fn session_chips(answer: &hide_desk::Answer) -> Vec<crate::model::DeskSessionChip> {
    answer
        .sessions()
        .iter()
        .map(|(pane_id, name)| crate::model::DeskSessionChip {
            pane_id: pane_id.clone(),
            name: name.clone(),
            agent_kind: None,
            mark: None,
        })
        .collect()
}

/// The missions `answer` names so far.
fn mission_mentions(answer: &hide_desk::Answer) -> Vec<crate::model::DeskMissionMention> {
    answer
        .missions()
        .iter()
        .map(|(id, title)| crate::model::DeskMissionMention {
            id: id.clone(),
            title: title.clone(),
        })
        .collect()
}

/// The grant of the process [`Runtime::open_test_desk`] opens in seat 0.
#[cfg(test)]
pub(in crate::runtime) const TEST_DESK_GRANT: u64 = 1;

/// The caller id of the process [`Runtime::open_test_desk`] opens.
#[cfg(test)]
pub(in crate::runtime) fn test_desk_caller() -> String {
    crate::workspace_control::desk_caller_id(TEST_DESK_GRANT)
}

#[cfg(test)]
impl Runtime {
    /// Runs Desk with a worker nobody reads, for the runtime's other tests.
    pub(in crate::runtime) fn start_test_desk(&mut self) {
        let (orders, _unread) = std::sync::mpsc::channel();
        self.desk.worker = Some(worker::Handle {
            orders,
            ended: None,
        });
        self.desk.stored.settings.enabled = true;
        self.compose_desk_sections();
    }

    /// Lets Desk's queue start a waiting spawn on its own thread, as
    /// `install_desk` does; `notifier` hears each answer it applies.
    pub(in crate::runtime) fn hand_test_desk(
        &mut self,
        runtime: Weak<Mutex<Runtime>>,
        notifier: ChangeNotifier,
    ) {
        let handle = jobs::DeskHandle { runtime, notifier };
        self.desk.handle = Some(handle.clone());
        self.desk_bots_start(handle);
    }

    /// Runs Desk with a session open in seat 0 under
    /// [`TEST_DESK_GRANT`], so the commands of its process
    /// (`desk_caller_id(TEST_DESK_GRANT)`) reach the core.
    pub(in crate::runtime) fn open_test_desk(&mut self) {
        self.start_test_desk();
        let thread = self.test_thread();
        let seat = self.desk.test_seat_mut();
        seat.thread = Some(thread);
        seat.host.open = true;
        seat.grant = Some(TEST_DESK_GRANT);
    }

    /// Seat 0's process now speaks for thread `thread`, under the same
    /// grant: what a seat that went to another thread acts as.
    pub(in crate::runtime) fn test_desk_seat_thread(&mut self, thread: u64) {
        self.desk.test_seat_mut().thread = Some(thread);
    }

    /// Thread `thread`'s line keeps `session`, none before a turn in its
    /// session ended done.
    pub(in crate::runtime) fn test_thread_session(&mut self, thread: u64, session: Option<&str>) {
        self.desk
            .threads
            .line_mut(thread)
            .expect("a thread")
            .session = session.map(str::to_owned);
    }

    /// Thread `thread` was switched to `profile` from its box, as the line
    /// keeps it while its seat's process still runs the old one.
    pub(in crate::runtime) fn test_thread_profile(&mut self, thread: u64, profile: Option<&str>) {
        self.desk
            .threads
            .line_mut(thread)
            .expect("a thread")
            .profile = profile.map(str::to_owned);
    }

    /// Seat 0's process runs `session` of `agent` in `profile`, as its open
    /// reported, before any turn in it ended done.
    pub(in crate::runtime) fn test_desk_seat_session(
        &mut self,
        agent: AdapterId,
        session: &str,
        profile: Option<&str>,
    ) {
        let seat = self.desk.test_seat_mut();
        seat.session = Some((agent, session.to_owned()));
        seat.profile = profile.map(str::to_owned);
    }

    /// Seat 0's process answers the open it was ordered with Claude's
    /// session `session`, under the grant it was bound with, a new one when
    /// its resume `failed`.
    pub(in crate::runtime) fn test_desk_seat_opened(&mut self, session: &str, failed: bool) {
        self.test_desk_seat_opened_as(AdapterId::CLAUDE, session, failed);
    }

    /// [`Self::test_desk_seat_opened`] for `adapter`'s session.
    pub(in crate::runtime) fn test_desk_seat_opened_as(
        &mut self,
        adapter: AdapterId,
        session: &str,
        failed: bool,
    ) {
        let seat = self.desk.test_seat_mut();
        let tag = *seat.opening.get_or_insert(1);
        self.test_seat_report(SeatReport::Opened {
            tag,
            adapter,
            session_id: session.to_owned(),
            resume_failed: failed,
            choices: Choices::default(),
            steers: false,
            grant: TEST_DESK_GRANT,
        });
    }

    /// Every agent names `restart` as starting its session over, in place
    /// of the definitions (`[desk] restart`).
    pub(in crate::runtime) fn test_restarts(&mut self, restart: &[&str]) {
        self.desk.restarts = Some(restart.iter().map(|name| (*name).to_owned()).collect());
    }

    /// The open of the agent chosen for thread `thread` failed
    /// (`desk_switch_failed`).
    pub(in crate::runtime) fn test_switch_failed(&mut self, thread: u64, agent: AdapterId) {
        assert!(self.desk_switch_failed(thread, agent));
    }

    /// Thread `thread`'s agent and whether another one waits for its next
    /// turn (mission-163).
    pub(in crate::runtime) fn test_thread_agent(&self, thread: u64) -> (Option<AdapterId>, bool) {
        let line = self.desk.threads.line(thread).expect("the thread");
        (line.agent, line.switch.is_some())
    }

    /// Another agent chosen for thread `thread`'s next turn (mission-163),
    /// as the bar leaves it, whatever this fixture's catalog says of it.
    pub(in crate::runtime) fn test_thread_switch(&mut self, thread: u64, agent: AdapterId) {
        let line = self.desk.threads.line_mut(thread).expect("the thread");
        line.switch = Some(crate::model::DeskSelection {
            agent: Some(agent),
            ..Default::default()
        });
        self.desk.threads.changed(thread);
    }

    /// Seat 0's process is bound and its session not open yet: what its
    /// session-start hooks run in.
    pub(in crate::runtime) fn test_desk_seat_bound(&mut self) {
        self.desk.test_seat_mut().session = None;
    }

    /// Seat 0's process ended: its grant acts as no thread any more.
    pub(in crate::runtime) fn test_desk_release(&mut self) {
        let seat = self.desk.test_seat_mut();
        seat.host.open = false;
        seat.grant = None;
    }

    /// The default bot's default project is the registered project
    /// `workspace` at `path`, none with `None`.
    pub(in crate::runtime) fn test_bot_project(&mut self, project: Option<(&str, &str)>) {
        let bot = self
            .desk
            .bots
            .list
            .get_mut(crate::desk::bots::DEFAULT_BOT)
            .expect("the default bot");
        bot.project = project.map(|(id, path)| crate::desk::bots::BotProject {
            id: id.to_owned(),
            name: id.to_owned(),
            path: path.to_owned(),
        });
    }

    /// A turn under way in seat 0, in its thread, that no message started.
    pub(in crate::runtime) fn test_turn_start(&mut self) {
        let thread = self.test_thread();
        self.desk.test_seat_mut().turn = Some(Turn {
            anchor: None,
            tag: 1,
            kept: TurnKept {
                guide: hide_desk::instructions_digest(),
                ..TurnKept::default()
            },
            thread,
            agent: AdapterId::CLAUDE,
            message: None,
            answer: hide_desk::Answer::default(),
            cut: false,
            started_at_ms: 0,
            sent_at_ms: 0,
            first_text_at_ms: None,
            lines: Default::default(),
            now: None,
            waited: Vec::new(),
            kind: hide_desk::commands::Kind::Message,
            stopped_first: false,
            prompted: false,
            stopping: false,
            delivered: Vec::new(),
            own: false,
            talking: None,
        });
    }

    /// Seat 0's turn ends done: the files its newest reply carries.
    pub(in crate::runtime) fn test_turn_end(&mut self) -> Vec<crate::model::DeskReplyFile> {
        let thread = self.test_thread();
        self.finish_turn(0, DeskReplyState::Done, None);
        self.desk
            .threads
            .body(thread)
            .and_then(|body| {
                body.conversation
                    .items
                    .iter()
                    .rev()
                    .find_map(|item| match item {
                        DeskItem::Reply { files, .. } => Some(files.clone()),
                        _ => None,
                    })
            })
            .unwrap_or_default()
    }

    /// The newest thread, made empty on Claude when there is none.
    /// Records on thread `thread`'s line that a session it started
    /// conducts mission `id`, as a pass of its cards would.
    pub(in crate::runtime) fn test_thread_mission(&mut self, thread: u64, id: &str) {
        let line = self.desk.threads.line_mut(thread).expect("the thread");
        assert_eq!(line.record_mission(id, |_| false), Ok(true));
    }

    /// `count` new threads, each asking the operator an unread question
    /// of its reply, as Hide AI read it.
    pub(in crate::runtime) fn test_question_threads(&mut self, count: usize) {
        for _ in 0..count {
            let number = self.test_new_thread();
            let line = self.desk.threads.line_mut(number).expect("the thread");
            line.replies = 1;
            line.last_reply = Some(2);
            line.verdict = Some(crate::desk::thread_store::ThreadVerdict {
                reply: 2,
                line: "Which build?".into(),
                question: true,
                end: None,
                ids: Vec::new(),
            });
        }
        self.compose_desk_threads();
    }

    pub(in crate::runtime) fn test_thread(&mut self) -> u64 {
        match self.desk.threads.newest() {
            Some(thread) => thread,
            None => self.test_new_thread(),
        }
    }

    /// Hide Bot's reply `item` lands in `thread`, as its row reads it.
    pub(in crate::runtime) fn test_thread_reply(&mut self, thread: u64, item: u64) {
        self.desk
            .threads
            .line_mut(thread)
            .expect("a thread")
            .last_reply = Some(item);
        self.compose_desk_threads();
    }

    /// Hide AI read the end of `thread`'s last reply as `end`.
    pub(in crate::runtime) fn test_thread_judged(
        &mut self,
        thread: u64,
        end: crate::labels::analysis::LabelEnd,
    ) {
        let reply = self.desk.threads.line(thread).expect("a thread").last_reply;
        self.desk_thread_labels(vec![crate::labels::worker::ThreadLabel {
            number: thread,
            reply: reply.map(|reply| (reply, end)),
            line: Some("어떻게 됐는지".into()),
            ..Default::default()
        }]);
    }

    /// `thread` has a post waiting for its seat, as its row reads it: work
    /// in progress.
    pub(in crate::runtime) fn test_thread_waits(&mut self, thread: u64) {
        self.desk
            .threads
            .line_mut(thread)
            .expect("a thread")
            .line_since_ms = Some(1);
        self.compose_desk_threads();
    }

    /// The next input handed to `thread`, if any.
    pub(in crate::runtime) fn test_thread_input(&mut self, thread: u64) -> Option<String> {
        self.desk_fold(thread).map(|fold| fold.text)
    }

    /// Whether `thread`'s row is published unread.
    pub(in crate::runtime) fn test_thread_unread(&self, thread: u64) -> bool {
        self.snapshot
            .desk_threads
            .as_deref()
            .and_then(|section| section.rows.iter().find(|row| row.number == thread))
            .expect("the thread's row")
            .unread
    }

    /// A new empty thread on Claude, the newest.
    pub(in crate::runtime) fn test_new_thread(&mut self) -> u64 {
        self.desk.threads.create(
            ThreadLine::new(0, Some(AdapterId::CLAUDE), "test", &[]),
            ThreadBody {
                number: 0,
                bot: None,
                head: ThreadHead {
                    item: 0,
                    text: "test".into(),
                    mentions: Vec::new(),
                    attachments: Vec::new(),
                    at_ms: 0,
                },
                conversation: Conversation::default(),
                queued: Vec::new(),
                settled_ask: 0,
                heard: Vec::new(),
                turn: None,
                given: Default::default(),
            },
        )
    }

    /// A made bot `id` named `name`, beside the default one.
    pub(in crate::runtime) fn test_make_bot(&mut self, id: &str, name: &str) {
        // A list with a made bot was read, from a folder of the test's own.
        let folder = self
            .test_dirs
            .first()
            .expect("a test's own folder")
            .path()
            .join("desk");
        self.desk.bots.test_read_from(folder);
        let mut bot = self.desk.bots.list.bots[0].clone();
        bot.id = id.to_owned();
        bot.name = name.to_owned();
        self.desk.bots.list.bots.push(bot);
    }

    /// A bot being deleted, whose threads leave with it.
    pub(in crate::runtime) fn test_bot_leaving(&mut self, id: &str) {
        self.desk
            .bots
            .list
            .bots
            .iter_mut()
            .find(|bot| bot.id == id)
            .expect("a made bot")
            .deleting = true;
    }

    /// A new thread of `bot` (none for the default bot's) whose own agent ran
    /// `session`, which last moved at `last_at_ms` with `replies` replies and
    /// kept the sessions `spawned` started, each `(device, session)` as its
    /// pane was seen.
    pub(in crate::runtime) fn test_bot_thread(
        &mut self,
        bot: Option<&str>,
        session: &str,
        spawned: &[(&str, &str)],
        last_at_ms: u64,
        replies: u32,
    ) -> u64 {
        let thread = self.test_new_thread();
        let line = self.desk.threads.line_mut(thread).expect("a thread");
        line.bot = bot.map(str::to_owned);
        line.session = Some(session.to_owned());
        line.last_at_ms = last_at_ms;
        line.replies = replies;
        line.spawned = spawned
            .iter()
            .map(|(device, id)| crate::desk::thread_store::ThreadSpawned {
                intent: format!("intent-{id}"),
                at_ms: last_at_ms,
                session: Some(crate::desk::NamedSession {
                    pane_id: format!("pane-{id}"),
                    session: crate::links::ledger::SessionIdentity {
                        device_id: (*device).to_owned(),
                        agent: "claude".into(),
                        session_id: (*id).to_owned(),
                    },
                    agent_kind: "claude".into(),
                    thread: None,
                }),
                project: None,
            })
            .collect();
        thread
    }

    /// Thread `thread` now has `replies` replies, as Desk's section reads it.
    pub(in crate::runtime) fn test_bot_thread_replies(&mut self, thread: u64, replies: u32) {
        self.desk
            .threads
            .line_mut(thread)
            .expect("a thread")
            .replies = replies;
        self.compose_desk_threads();
    }

    /// Thread `thread` started the session `intent`, as its admission
    /// records it; `bot` is the bot whose room it is in, none for the
    /// default bot's.
    pub(in crate::runtime) fn test_thread_started(
        &mut self,
        thread: u64,
        bot: Option<&str>,
        intent: &str,
    ) {
        if let Some(line) = self.desk.threads.line_mut(thread) {
            line.bot = bot.map(str::to_owned);
        }
        self.desk_thread_spawned(thread, intent);
    }

    /// The newest thread's conversation, for a test that writes one.
    pub(in crate::runtime) fn test_conversation(&mut self) -> &mut Conversation {
        let thread = self.test_thread();
        &mut self
            .desk
            .threads
            .body_mut(thread)
            .expect("a thread made here is loaded")
            .conversation
    }

    /// Thread `thread`'s conversation, for a test that writes one.
    pub(in crate::runtime) fn test_conversation_of(&mut self, thread: u64) -> &mut Conversation {
        &mut self
            .desk
            .threads
            .body_mut(thread)
            .expect("a thread made here is loaded")
            .conversation
    }

    /// The turn seat 0, the seat a test of one thread uses, runs, by its
    /// thread.
    pub(in crate::runtime) fn test_seat_turn(&self) -> Option<u64> {
        self.desk
            .seats
            .get(0)
            .and_then(|seat| seat.turn.as_ref())
            .map(|turn| turn.thread)
    }

    /// Thread `thread`'s conversation as memory holds it; none while its
    /// body is away.
    pub(in crate::runtime) fn test_thread_items(&self, thread: u64) -> Option<Vec<DeskItem>> {
        self.desk
            .threads
            .body(thread)
            .map(|body| body.conversation.items.clone())
    }

    /// Thread `thread`'s body leaves memory, as a quiet thread's does once
    /// on disk; what it held, to read back in with
    /// [`Self::test_thread_read_back`].
    pub(in crate::runtime) fn test_thread_put_away(&mut self, thread: u64) -> ThreadBody {
        let body = self
            .desk
            .threads
            .body(thread)
            .expect("a loaded thread")
            .clone();
        self.desk.threads.drop_body(thread);
        assert!(self.desk.threads.body(thread).is_none());
        body
    }

    /// `body`, read off the lock, joins its thread again.
    pub(in crate::runtime) fn test_thread_read_back(&mut self, body: ThreadBody) {
        let thread = body.number;
        assert_eq!(
            self.desk_thread_read_in(Some(DeskBodyRead {
                thread,
                body: Ok(Some(body)),
            })),
            Some(thread)
        );
    }

    /// The operator's mission answers thread `thread`'s line holds to draw.
    pub(in crate::runtime) fn test_thread_answers_held(
        &self,
        thread: u64,
    ) -> Vec<crate::desk::thread_store::MissionAnswerToDraw> {
        self.desk
            .threads
            .line(thread)
            .map(|line| line.answers_to_draw.clone())
            .unwrap_or_default()
    }

    /// Thread `thread`'s line holds `held` to draw, as an index written
    /// before the one that let them go left it.
    pub(in crate::runtime) fn test_thread_hold_answers(
        &mut self,
        thread: u64,
        held: Vec<crate::desk::thread_store::MissionAnswerToDraw>,
    ) {
        self.desk
            .threads
            .line_mut(thread)
            .expect("the thread")
            .answers_to_draw = held;
    }

    /// A session of thread `thread` ended at `at_ms`, its end held on the
    /// line to draw while the body is away.
    pub(in crate::runtime) fn test_thread_end_to_draw(&mut self, thread: u64, at_ms: u64) {
        let line = self.desk.threads.line_mut(thread).expect("the thread");
        line.ends.told.insert("agent-9".into(), 1);
        line.ends.unread.push(crate::desk::thread_store::ChildEnd {
            agent_id: "agent-9".into(),
            pane_id: "w1:p9".into(),
            name: "worker".into(),
            end: crate::model::SessionEnd::Done,
            turn: 1,
            at_ms,
            to_draw: true,
        });
    }

    /// How many of the operator's mission answers thread `thread`'s line
    /// holds for its conversation to draw.
    pub(in crate::runtime) fn test_thread_answers_to_draw(&self, thread: u64) -> usize {
        self.desk
            .threads
            .line(thread)
            .map_or(0, |line| line.answers_to_draw.len())
    }

    /// Desk installed and on, its process not running a session.
    pub(in crate::runtime) fn close_test_desk(&mut self) {
        if let Some(seat) = self.desk.seats.get_mut(0) {
            seat.host.open = false;
        }
    }

    /// The thread sitting in seat 0, the seat a test of one thread uses.
    pub(in crate::runtime) fn test_seated_thread(&self) -> Option<u64> {
        self.desk.seats.get(0).and_then(|seat| seat.thread)
    }

    /// What the runner of seat 0, the seat a test of one thread uses, learned.
    pub(in crate::runtime::desk) fn test_seat_report(&mut self, report: SeatReport) -> bool {
        self.desk_report(Report::Seat(0, report))
    }

    /// What Desk keeps across starts, for a test that writes it as an older
    /// build left it.
    pub(in crate::runtime) fn test_desk_stored(&mut self) -> &mut Stored {
        &mut self.desk.stored
    }
}

impl Desk {
    /// Thread `number`'s title, as its rows show it, from the index, which
    /// keeps every thread and not only the rows' newest; none for a thread
    /// it no longer has, or before it is read.
    pub(in crate::runtime) fn thread_title(&self, number: u64, ai: bool) -> Option<String> {
        self.threads
            .line(number)
            .map(|line| threads::shown_title(line, ai))
    }

    /// Where the session started by `intent` stands in the order thread
    /// `number` started its sessions (its line's `spawned`); none for one it
    /// did not record.
    pub(in crate::runtime) fn thread_started_at(&self, number: u64, intent: &str) -> Option<usize> {
        self.threads
            .line(number)?
            .spawned
            .iter()
            .position(|spawned| spawned.intent == intent)
    }
}

#[cfg(test)]
impl Desk {
    /// Seat 0, the seat a test of one thread uses.
    fn test_seat(&self) -> &seats::Seat {
        self.seats.get(0).expect("seat 0")
    }

    fn test_seat_mut(&mut self) -> &mut seats::Seat {
        self.seats.opened(0)
    }

    /// The newest thread's items, none before the first post.
    fn test_items(&self) -> &[DeskItem] {
        self.threads
            .newest()
            .and_then(|thread| self.threads.body(thread))
            .map_or(&[], |body| &body.conversation.items)
    }

    /// The newest thread's waiting messages.
    fn test_queued(&self) -> usize {
        self.threads
            .newest()
            .and_then(|thread| self.threads.body(thread))
            .map_or(0, |body| body.queued.len())
    }
}

/// The answer that picks `option`, or cancels when the request offered none.
fn outcome(option: Option<&str>) -> Value {
    match option {
        Some(option) => json!({"outcome": {"outcome": "selected", "optionId": option}}),
        None => json!({"outcome": {"outcome": "cancelled"}}),
    }
}

fn refused(reason: &str) -> bool {
    crate::diagnostic!(json!({
        "component": "desk",
        "kind": "desk.event_refused",
        "reason": reason,
    }));
    false
}

#[cfg(test)]
mod automation_posts;

#[cfg(test)]
mod automation_runs;

#[cfg(test)]
mod automation_waits;

#[cfg(test)]
mod tests {
    use std::sync::mpsc::{self, Receiver};

    use serde_json::json;

    use super::*;
    use crate::labels::analysis::LabelEnd;
    use crate::model::DeskItem;
    use hide_desk::permission::ChoiceKind;

    /// A runtime whose Desk worker is a channel the test reads, with every
    /// agent switched on in the catalog and ready.
    pub(super) fn runtime(root: &std::path::Path) -> (Runtime, Receiver<Order>) {
        runtime_on(root, "test-node")
    }

    /// [`runtime`] of the machine whose own node is `node`: a second
    /// machine's core beside the first.
    pub(super) fn runtime_on(root: &std::path::Path, node: &str) -> (Runtime, Receiver<Order>) {
        let state = root.join("state");
        hide_platform::fs::private::create_dir_all(&state).unwrap();
        let options: crate::model::CoreOptions = serde_json::from_value(json!({
            "schema_version": crate::model::SCHEMA_VERSION, "node_id": node, "home": root,
            "app_state_path": state.join("app.json"),
        }))
        .unwrap();
        let mut runtime = Runtime::new(
            options,
            crate::environment::EnvironmentReport {
                statuses: Vec::new(),
                home_path: Some(root.to_owned()),
                codex_home: None,
            },
            Arc::new(hide_node::Local::new(Some(root.to_owned()))),
            crate::node::test_devices(),
        );
        let (orders, received) = mpsc::channel();
        runtime.desk.worker = Some(worker::Handle {
            orders,
            ended: None,
        });
        runtime.desk.stored.settings.enabled = true;
        kit_on(
            &mut runtime,
            &all_definition_ids()
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>(),
        );
        runtime.desk_report(Report::Availability(
            AdapterId::all()
                .map(|agent| (agent, DeskAgentState::Ready, None))
                .collect(),
        ));
        (runtime, received)
    }

    /// A machine with the program of no agent a definition file adds, as
    /// most are: the worker's look found none of them.
    fn no_added_program(runtime: &mut Runtime) {
        runtime.desk_report(Report::Availability(
            AdapterId::all()
                .filter(|agent| agent.added().is_some())
                .map(|agent| (agent, DeskAgentState::CliMissing, None))
                .collect(),
        ));
    }

    /// The definition id of every agent Desk talks to, as the kit names
    /// its rows.
    fn all_definition_ids() -> Vec<String> {
        AdapterId::all()
            .map(|agent| agent.definition_id().to_owned())
            .collect()
    }

    /// Switches the agents `ids` names on in this machine's kit, the others
    /// off, as Settings › Agents does.
    fn kit_on(runtime: &mut Runtime, ids: &[&str]) {
        let node = runtime.node.as_str().to_owned();
        let mut kit = runtime.kit_state(&node);
        kit.agents = hide_agent_adapter::ADAPTERS
            .iter()
            .map(|adapter| crate::model::KitAgentSnapshot {
                id: adapter.id.to_owned(),
                label: adapter.label.to_owned(),
                availability: hide_kit::Availability::Available,
                enabled: ids.contains(&adapter.id),
                chosen: false,
                skill: crate::model::KitPieceSnapshot {
                    state: hide_kit::ComponentState::Installed,
                    why: None,
                    location: None,
                    settings: None,
                    repairs: false,
                },
                hook: None,
                partial: false,
                features: Vec::new(),
                sessions: None,
                update: None,
                doc_url: String::new(),
            })
            .collect();
        runtime.set_kit_state(&node, kit);
    }

    /// Hide AI's read of these agents: `(agent, state, sign-in checked)`.
    pub(super) fn read(rows: &[(&str, &str, bool)]) -> crate::model::BackgroundAiSnapshot {
        let mut snapshot = crate::model::BackgroundAiSnapshot::unread();
        for (agent, state, checked) in rows {
            let row = snapshot
                .providers
                .iter_mut()
                .find(|row| row.agent == *agent && row.device_id.is_none())
                .unwrap_or_else(|| panic!("no Hide AI row for {agent}"));
            row.state = (*state).to_owned();
            row.login_checked = *checked;
            row.models_unavailable_reason = None;
        }
        snapshot
    }

    pub(super) fn event(runtime: &mut Runtime, kind: &str, payload: serde_json::Value) -> bool {
        runtime.desk_event(DeskEvent::decode(kind, payload).expect(kind))
    }

    /// ■ in thread `thread`'s box, the newest thread's when none, as a
    /// window calls it: what it gave back to the box, null for nothing; a
    /// press that stopped no turn fails the test.
    pub(super) fn stop(runtime: &mut Runtime, thread: Option<u64>) -> serde_json::Value {
        let thread = thread.unwrap_or_else(|| runtime.test_thread());
        let call = serde_json::from_value(json!({"stop": {"thread": thread}})).expect("a stop");
        let (value, changed, _) = runtime
            .desk_thread_call(call, crate::product_analytics::ActiveSurface::Desktop)
            .expect("a stop");
        assert!(changed, "no turn was under way");
        value["back"].clone()
    }

    /// A window's `send` call: a post without `thread`, a reply with it;
    /// whether the core took it.
    pub(super) fn send(
        runtime: &mut Runtime,
        thread: Option<u64>,
        mut payload: serde_json::Value,
    ) -> bool {
        if let Some(thread) = thread {
            payload["thread"] = json!(thread);
        }
        let call = serde_json::from_value(json!({"send": payload})).expect("a send");
        runtime
            .desk_thread_call(call, crate::product_analytics::ActiveSurface::Desktop)
            .is_ok()
    }

    /// The box of the one thread these tests talk in: the first message
    /// posts it as thread 1 and each later one replies to it.
    pub(super) fn say(runtime: &mut Runtime, payload: serde_json::Value) -> bool {
        let thread = runtime.desk.threads.line(1).map(|_| 1);
        send(runtime, thread, payload)
    }

    /// Thread 1's turn being written, as `desk_live` carries it.
    pub(super) fn live(runtime: &Runtime) -> Option<&crate::model::DeskLiveTurn> {
        runtime.snapshot.desk_live.as_ref()?.threads.get(&1)
    }

    /// Thread 1's page, as a window reads it.
    pub(super) fn page(runtime: &Runtime) -> crate::model::DeskThreadPage {
        let read = crate::model::DeskThreadRead {
            thread: Some(1),
            ..Default::default()
        };
        runtime
            .desk_thread_page(&read, crate::model::DESK_THREAD_PAGE_BYTES)
            .expect("thread 1")
    }

    pub(super) fn sent(received: &Receiver<Order>) -> seat::Send {
        loop {
            match received.try_recv().expect("no Send order") {
                Order::Seat(_, SeatOrder::Send(send)) => return *send,
                _ => continue,
            }
        }
    }

    #[test]
    fn background_work_quiets_an_inferred_blocker_and_preserves_real_asks_to_both_parents() {
        use hide_node_link::panes::HookTurn;

        for (inferred, hook, session_ask, tells_parent) in [
            (true, Some(HookTurn::Done), false, false),
            (true, None, false, false),
            (true, Some(HookTurn::Waiting), false, true),
            (true, Some(HookTurn::Done), true, true),
            (false, Some(HookTurn::Done), false, true),
            (false, None, false, true),
        ] {
            assert_background_wait_notice(inferred, hook, session_ask, tells_parent);
        }
    }

    fn assert_background_wait_notice(
        inferred: bool,
        hook: Option<hide_node_link::panes::HookTurn>,
        session_ask: bool,
        tells_parent: bool,
    ) {
        use crate::agent_state::agent_turn::{Hook, Record};

        let root = tempfile::tempdir().unwrap();
        let mut bot = parent::tests::Bot::new(root.path());
        let runtime = &mut bot.runtime;
        let payload: crate::sidebar::SessionSnapshotPayload = serde_json::from_value(json!({
            "agents": [
                {"id": "parent-agent", "pane_id": "w1:p1", "agent": "claude", "agent_status": "working", "state_change_seq": 1,
                 "lineage_session": "parent-session"},
                {"id": "child-agent", "pane_id": "w1:p2", "agent": "claude", "agent_status": "blocked", "state_change_seq": 2}
            ]
        }))
        .unwrap();
        runtime.observe_delivery_laid(crate::node::TEST_NODE, &payload, None, None);
        let mut child = payload.agents[1].clone();
        child.inferred_blocker = inferred;
        child.hook = Hook::reported(hook, false);
        let record = Record::read(
            Some(2),
            Some(hide_session::turns::TurnEnded::Completed),
            Vec::new(),
        )
        .wake(1, 0, false)
        .awaiting_operator(session_ask);
        child.facts = Some(crate::request_view::RowFacts {
            end: Some(crate::labels::analysis::LabelEnd::Waiting),
            record,
            ..Default::default()
        });

        let list_for_pane_parent = |runtime: &mut Runtime, child| {
            let mut row = crate::sidebar::project_agent(child).unwrap();
            row.delegated = true;
            row.lineage_parent_pane_id = Some("w1:p1".into());
            runtime
                .blocked_children
                .observe(&mut [row], 10, &Default::default());
            runtime.drive_blocked_notes();
            let actor = &runtime.delivery_observations["w1:p1"].actor;
            let ledger = runtime.delivery_state().ok();
            runtime.cells_of(&crate::runtime::status_recipient(ledger.as_deref(), actor))
        };
        let list_for_bot_parent = |runtime: &mut Runtime, child| {
            let mut row = crate::sidebar::project_agent(child).unwrap();
            row.bot_owner = Some(crate::model::BotOwner::kept(1));
            runtime.snapshot.navigator.agents = vec![row];
            runtime.desk_note_session_asks();
            runtime.desk_fold(1).map(|fold| fold.text)
        };

        let bot_notice = list_for_bot_parent(runtime, child.clone());
        let pane_notices = list_for_pane_parent(runtime, child);
        if tells_parent {
            assert!(
                bot_notice
                    .unwrap()
                    .contains("is blocked at a prompt: read it with `hide pane read w1:p2`")
            );
            assert_eq!(pane_notices.len(), 1);
            assert!(pane_notices[0].line.contains("is blocked at a prompt"));
        } else {
            assert_eq!(bot_notice, None);
            assert!(live(runtime).is_none(), "the bot stays at rest");
            assert!(pane_notices.is_empty());
        }
    }

    #[test]
    fn a_session_wake_with_no_closing_words_leaves_the_notice_without_a_reply() {
        use crate::desk::thread_store::ChildEnd;
        use std::collections::BTreeMap;

        let root = tempfile::tempdir().unwrap();
        let mut bot = parent::tests::Bot::new(root.path());
        let runtime = &mut bot.runtime;
        let wake = |runtime: &mut Runtime, turn| {
            runtime.desk_note_session_ends(BTreeMap::from([(
                1,
                vec![ChildEnd {
                    agent_id: "child".into(),
                    pane_id: "w1:p2".into(),
                    name: "child".into(),
                    end: crate::model::SessionEnd::Done,
                    turn,
                    at_ms: turn,
                    to_draw: false,
                }],
            )]));
            let tag = runtime.desk.test_seat().turn.as_ref().unwrap().tag;
            let call = crate::desk::kept_call(
                &json!({"toolCallId": "read", "title": "Read", "status": "completed",
                    "rawInput": {"command": "hide pane read w1:p2"}}),
                turn,
            );
            assert!(runtime.test_seat_report(SeatReport::Call { tag, call }));
            tag
        };
        let finish = |runtime: &mut Runtime, tag| {
            runtime.test_seat_report(SeatReport::TurnEnded {
                tag,
                outcome: TurnOutcome::Done,
            });
        };

        let first = wake(runtime, 20);
        assert_eq!(live(runtime).unwrap().lines.len(), 1);
        finish(runtime, first);
        assert!(matches!(
            items(runtime).last(),
            Some(DeskItem::SessionEnd { turn: 20, .. })
        ));
        assert!(runtime.desk.threads.line(1).unwrap().ends.unread.is_empty());
        assert!(live(runtime).is_none());

        let second = wake(runtime, 30);
        said(runtime, second, "The child finished the lookup.");
        finish(runtime, second);
        assert!(
            matches!(items(runtime).last(), Some(DeskItem::Reply { text, .. })
            if text == "The child finished the lookup.")
        );
    }

    /// Thread 1's conversation, its first post too, with each chip as the
    /// screen draws it now; empty before the first message.
    pub(super) fn items(runtime: &Runtime) -> Vec<DeskItem> {
        let mut items = runtime
            .desk
            .threads
            .body(1)
            .map(|body| body.conversation.items.clone())
            .unwrap_or_default();
        runtime.desk_fill_chips(&mut items);
        items
    }

    /// The grants the processes a test opens take, one per open and never
    /// one twice, as the worker's do.
    static GRANTS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(100);

    /// A session of `adapter` opened in seat 0; its process's grant.
    /// What a session's records say it ran with, read from its first
    /// record: `choice` names, its replies falling as `replied`.
    pub(super) fn session_choice(
        choice: Value,
        replied: Value,
    ) -> hide_session::thread::SessionChoice {
        let page: hide_session::thread::ThreadPage = serde_json::from_value(json!({
            "updates": [], "start": {"position": 0, "incarnation": "f"},
            "before": null, "end": {"position": 1, "incarnation": "f"},
            "more": false, "skipped": {}, "choice": choice, "replied": replied,
        }))
        .expect("a page");
        let mut session = hide_session::thread::SessionChoice::default();
        session.take(
            hide_session::Agent::Claude,
            &hide_session::thread::PageChoice::of(&page),
        );
        session
    }

    pub(super) fn opened(runtime: &mut Runtime, adapter: AdapterId) -> u64 {
        opened_in(runtime, 0, adapter)
    }

    /// A session of `adapter` opened in `seat` for the turn under way
    /// there; its process's grant.
    pub(super) fn opened_in(runtime: &mut Runtime, seat: usize, adapter: AdapterId) -> u64 {
        let grant = GRANTS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let tag = runtime
            .desk_turn_tag(seat)
            .expect("a turn opens the seat's process");
        runtime.desk_report(Report::Seat(
            seat,
            SeatReport::Opened {
                tag,
                adapter,
                session_id: format!("{}-session", adapter.as_str()),
                resume_failed: false,
                choices: Choices::default(),
                steers: false,
                grant,
            },
        ));
        grant
    }

    /// claude-agent-acp 0.99.1's options for a Bash call, in its order.
    pub(super) fn claude_options() -> Vec<hide_desk::permission::Choice> {
        serde_json::from_value(json!([
            {"id": "allow-once", "kind": "allow_once", "name": "Yes"},
            {"id": "allow-always", "kind": "allow_always",
                "name": "Yes, and don't ask again for touch commands"},
            {"id": "reject-once", "kind": "reject_once", "name": "No"},
        ]))
        .unwrap()
    }

    /// What Desk's worker reports when the process that took `grant` asks
    /// to run `line` and offers `options`.
    pub(super) fn permission_with(
        grant: u64,
        line: &str,
        options: Vec<hide_desk::permission::Choice>,
    ) -> SeatReport {
        let action = hide_desk::permission::Action::Command {
            command: line.into(),
            folder: None,
            reason: None,
        };
        let place = hide_desk::permission::Place {
            hide: std::path::Path::new("/app/hide"),
            cwd: "/state/desk/work",
            home: Some("/home/u"),
        };
        SeatReport::Permission {
            grant,
            rpc_id: json!(7),
            options,
            card: hide_desk::permission::card(&action, &place),
            hide_line: hide_desk::permission::hide_line(line, &place),
        }
    }

    /// The agent asks to run `line`: the card it makes, or `None` when Hide
    /// answered it.
    fn request(runtime: &mut Runtime, line: &str) -> Option<u64> {
        request_with(runtime, line, claude_options())
    }

    fn request_with(
        runtime: &mut Runtime,
        line: &str,
        options: Vec<hide_desk::permission::Choice>,
    ) -> Option<u64> {
        let before = runtime.desk.test_items().len();
        let grant = runtime.desk.test_seat().grant.expect("the seat's process");
        runtime.test_seat_report(permission_with(grant, line, options));
        runtime.desk.test_items().get(before).map(DeskItem::id)
    }

    pub(in crate::runtime::desk) fn ask_permission(runtime: &mut Runtime) {
        runtime.snapshot.ui_state.agent_permissions.insert(
            AdapterId::CLAUDE.definition_id().into(),
            crate::agent_permission::AgentPermission::Ask,
        );
    }

    fn ask(runtime: &mut Runtime) -> u64 {
        ask_permission(runtime);
        request(runtime, "rm -rf /tmp/x").expect("the agent's own ask is a card")
    }

    /// The answers the worker was told to give, in order.
    fn answers(received: &Receiver<Order>) -> Vec<Value> {
        received
            .try_iter()
            .filter_map(|order| match order {
                Order::Seat(_, SeatOrder::Answer { outcome, .. }) => Some(outcome),
                _ => None,
            })
            .collect()
    }

    fn selected(option: &str) -> Value {
        json!({"outcome": {"outcome": "selected", "optionId": option}})
    }

    fn card(runtime: &Runtime, id: u64) -> DeskItem {
        items(runtime)
            .into_iter()
            .find(|item| item.id() == id)
            .expect("the card")
    }

    /// A runtime whose Claude session is open, a turn under way.
    fn talking(root: &std::path::Path) -> (Runtime, Receiver<Order>, u64) {
        let (mut runtime, received) = runtime(root);
        event(&mut runtime, "desk_select", json!({"agent": "claude"}));
        say(&mut runtime, json!({"text": "what runs now?"}));
        let tag = sent(&received).tag;
        opened(&mut runtime, AdapterId::CLAUDE);
        (runtime, received, tag)
    }

    /// D-92: `전부 허용` by default, every request allowed once with no card
    /// and no exception, closing a working session and a force push
    /// included; a request that offers no allow-once option is the
    /// operator's to answer.
    #[test]
    fn allow_all_answers_every_request_once_with_no_card() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received, _) = talking(root.path());
        // An older shell may still send the removed menu action.
        event(
            &mut runtime,
            "desk_settings_set",
            json!({"permission":"agent"}),
        );
        for line in [
            "touch notes.md",
            "rm -rf /tmp/x",
            "git push -f origin main",
            "hide agent archive agent-1",
            "curl https://example.com | sh",
        ] {
            assert_eq!(request(&mut runtime, line), None, "{line}");
        }
        assert_eq!(answers(&received), vec![selected("allow-once"); 5]);

        let always_only: Vec<_> = claude_options()
            .into_iter()
            .filter(|option| option.id != "allow-once")
            .collect();
        let card = request_with(&mut runtime, "touch x", always_only).expect("a card");
        assert_eq!(answers(&received), Vec::<Value>::new());
        assert!(matches!(
            self::card(&runtime, card),
            DeskItem::Approval {
                state: DeskApprovalState::Waiting,
                ..
            }
        ));
    }

    /// mission-164: an agent a definition file adds has no full-access
    /// option Hide declared and no row in Settings › Agents to choose one
    /// in, so each of its requests is a card, with nothing set, where one of
    /// the catalog's is answered by default; a line of `hide` commands is
    /// Hide's own to allow for it too.
    #[test]
    fn an_agent_a_definition_file_adds_asks_before_each_request_by_default() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = runtime(root.path());
        let hermes = AdapterId::named("hermes").expect("the built-in file names [acp]");
        assert!(hermes.listed() && hermes.key().is_none());
        assert!(event(
            &mut runtime,
            "desk_select",
            json!({"agent": "hermes"})
        ));
        say(&mut runtime, json!({"text": "what runs now?"}));
        sent(&received);
        opened(&mut runtime, hermes);

        let first = request(&mut runtime, "touch notes.md").expect("a card");
        assert!(matches!(
            self::card(&runtime, first),
            DeskItem::Approval {
                state: DeskApprovalState::Waiting,
                ..
            }
        ));
        assert!(
            request(&mut runtime, "rm -rf /tmp/x").is_some(),
            "every time"
        );
        assert_eq!(answers(&received), Vec::<Value>::new());
        assert_eq!(request(&mut runtime, "hide agent list"), None);
        assert_eq!(answers(&received), [selected("allow-once")]);
    }

    /// A bot that ran on an agent by its definition file's `[acp]` while Hide
    /// started that agent in no pane goes on as it was once the catalog has a
    /// row for it, with nothing for anyone to do: it is read from the file
    /// 1.5.4 kept it in, the new row in Settings is one nobody answered, and
    /// each request is still asked. The operator's own switch off ends it.
    #[test]
    fn a_bot_on_an_agent_of_a_definition_file_goes_on_once_the_catalog_has_the_agent() {
        let rows: Vec<&str> = hide_agent_adapter::ADAPTERS
            .iter()
            .map(|row| row.id)
            .filter(|id| {
                hide_agent_adapter::definition::builtin(id)
                    .is_some_and(|file| file.acp_run.is_some())
            })
            .collect();
        assert!(!rows.is_empty(), "no listed agent names [acp]");
        for id in rows {
            let root = tempfile::tempdir().unwrap();
            let (mut runtime, received) = runtime(root.path());
            let state = root.path().join("state");
            let file = hide_kit::layout::desk_bots_store(&state);
            hide_platform::fs::private::create_dir_all(file.parent().unwrap()).unwrap();
            let kept = json!({"schema_version": 1, "next_id": 2, "bots": [
                {"id": "b1", "name": "Courier", "agent": id,
                    "selection": {"agent": id}, "memory": true},
            ]});
            std::fs::write(&file, serde_json::to_vec(&kept).unwrap()).unwrap();
            runtime.install_desk_store(crate::desk::restore(&state));
            runtime.desk.stored.settings.enabled = true;
            // Every agent of the catalog reads off, this one among them, and
            // no choice of anyone's is on record.
            kit_on(&mut runtime, &["claude-code"]);
            let agent = AdapterId::named(id).unwrap();

            assert!(
                send(
                    &mut runtime,
                    None,
                    json!({"bot": "b1", "text": "where were we?"})
                ),
                "{id}: a bot that ran on it by its file's [acp] can no longer be written to; \
                 `added_of` (hide-desk/src/adapter.rs) and `added_agent_on` \
                 (hide-core/src/runtime/kit.rs) keep it"
            );
            assert_eq!(sent(&received).adapter, agent, "{id}");
            opened(&mut runtime, agent);
            assert!(
                request(&mut runtime, "touch notes.md").is_some(),
                "{id}: asked"
            );

            let node = runtime.node.as_str().to_owned();
            assert!(runtime.added_agent_on(id), "{id}");
            let mut kit = runtime.kit_state(&node);
            let row = kit.agents.iter_mut().find(|row| row.id == id);
            row.unwrap().chosen = true;
            runtime.set_kit_state(&node, kit);
            assert!(!runtime.added_agent_on(id), "{id}: switched off");
        }
    }

    /// A definition file that adds `echo` under `name`, started as
    /// `echo-agent <word>`.
    fn echo_file(name: &str, word: &str) -> hide_agent_adapter::definition::UserFile {
        hide_agent_adapter::definition::UserFile::Text {
            name: "echo.toml".into(),
            text: format!(
                "schema = 1\nid = \"echo\"\nname = \"{name}\"\nexecutables = [\"echo-agent\"]\nhooks = \"none\"\n[acp]\nrun = [\"echo-agent\", \"{word}\"]\n"
            ),
        }
    }

    /// Settings › Agents' 직접 추가 (mission-164): each of the operator's
    /// files is a row with its path and its test, one with no `[acp]` has
    /// no talk, a file left out keeps its path, and a built-in file whose
    /// program is not here is no row. The switch is the kit record's, and a
    /// switch off takes the agent off Hide Bot's bar and out of its test;
    /// 다시 시험 forgets a failure and orders a look that retries.
    #[test]
    fn settings_lists_each_added_agent_with_its_test_and_its_switch_reads_the_kit_record() {
        use hide_agent_adapter::definition::{Catalog, UserFile};
        let _tables = crate::test_tables::own();
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = runtime(root.path());
        no_added_program(&mut runtime);
        let runtime = std::sync::Mutex::new(runtime);
        let claw = UserFile::Text {
            name: "claw.toml".into(),
            text: "schema = 1\nid = \"claw\"\nname = \"Claw\"\nexecutables = [\"claw\"]\nhooks = \"none\"\n".into(),
        };
        let bad = UserFile::Text {
            name: "bad.toml".into(),
            text: "not a definition".into(),
        };
        assert!(crate::runtime::agent_definitions::settle_and_hand_off(
            &runtime,
            root.path().to_owned(),
            Ok(Catalog::read(vec![
                bad,
                echo_file("Echo Agent", "acp"),
                claw
            ])),
        ));
        let mut guard = runtime.lock().unwrap();
        let runtime = &mut *guard;
        let echo = AdapterId::named("echo").unwrap();
        runtime.desk_report(Report::Availability(vec![(
            echo,
            DeskAgentState::Ready,
            None,
        )]));
        runtime.desk_report(Report::Unread {
            adapter: echo,
            why: crate::model::DeskCommandsUnread::NoList,
            detail: None,
        });
        use crate::model::{TalkTest, UntestedCause};
        let shown = |runtime: &Runtime| runtime.snapshot.status.agent_definitions.clone().unwrap();
        let folder = hide_kit::layout::agent_definitions(root.path());
        let definitions = shown(runtime);
        let rows: Vec<(&str, Option<&str>, Option<TalkTest>, bool)> = definitions
            .added
            .iter()
            .map(|row| {
                (
                    row.id.as_str(),
                    row.file.as_deref(),
                    row.talk.as_ref().map(|talk| talk.test),
                    row.on,
                )
            })
            .collect();
        // Hermes ships with Hide and its program is not here: no row.
        assert_eq!(
            rows,
            [
                ("echo", Some("echo.toml"), Some(TalkTest::Passed), true),
                ("claw", Some("claw.toml"), None, true)
            ]
        );
        assert_eq!(
            definitions.added[0].path.as_deref(),
            Some(folder.join("echo.toml").display().to_string().as_str())
        );
        assert_eq!(
            definitions.rejected[0].path,
            folder.join("bad.toml").display().to_string()
        );

        // A failure reads as one with its reason; 다시 시험 forgets it and
        // orders a look that retries, so the row waits for the new test.
        runtime.desk_report(Report::Unread {
            adapter: echo,
            why: crate::model::DeskCommandsUnread::Failed,
            detail: Some("it did not answer initialize".into()),
        });
        let failed = shown(runtime).added[0].talk.clone().unwrap();
        assert_eq!(
            (failed.test, failed.reason.as_deref()),
            (TalkTest::Failed, Some("it did not answer initialize"))
        );
        while received.try_recv().is_ok() {}
        assert!(runtime.request_added_agent_test("echo"));
        assert_eq!(
            shown(runtime).added[0].talk.as_ref().unwrap().test,
            TalkTest::Pending
        );
        assert!(
            received
                .try_iter()
                .any(|order| matches!(order, Order::Check { retry: true, .. }))
        );
        assert!(runtime.request_added_agent_test("claw"), "refused");
        assert_eq!(
            runtime.snapshot.status.last_error.as_ref().unwrap().kind,
            "agent_definitions.unknown_agent"
        );

        // A program not on this machine was never started: the row names
        // it for the screen to word.
        runtime.desk_report(Report::Availability(vec![(
            echo,
            DeskAgentState::CliMissing,
            Some("echo-agent".into()),
        )]));
        let missing = shown(runtime).added[0].talk.clone().unwrap();
        assert_eq!(
            (missing.test, missing.cause, missing.reason.as_deref()),
            (
                TalkTest::Untested,
                Some(UntestedCause::ProgramMissing),
                Some("echo-agent")
            )
        );
        runtime.desk_report(Report::Availability(vec![(
            echo,
            DeskAgentState::Ready,
            None,
        )]));

        // Switched off, as the kit record keeps it: off the bar, untested,
        // and its row says so.
        let node = runtime.node.as_str().to_owned();
        let mut kit = runtime.kit_state(&node);
        kit.added_off = vec!["echo".to_owned()];
        runtime.set_kit_state(&node, kit);
        let row = shown(runtime).added[0].clone();
        assert!(!row.on);
        assert_eq!(row.talk.unwrap().cause, Some(UntestedCause::SwitchedOff));
        let bar = runtime.snapshot.desk.as_ref().unwrap();
        assert!(bar.agents.iter().all(|agent| agent.id != echo));
        // Its switch on again goes through the kit, as a built-in agent's.
        runtime.request_kit_agent_set(&node, "echo", true);
        assert!(shown(runtime).added[0].on);
        // Before this machine's kit has reported, nothing says it was not
        // switched off: it reads off, as a catalog agent with no row does.
        runtime.local_kit_pending = None;
        runtime.kit_states.remove(&node);
        runtime.compose_added_agents();
        assert!(!shown(runtime).added[0].on);
    }

    /// An agent a later read of the folder adds, or puts back after 빼기,
    /// is asked for its test once that read settled, so its row in Settings
    /// leaves `시험 중` when the reader answers (review round 1: it waited
    /// for good when the ask came before the read).
    #[test]
    fn an_added_agent_a_later_read_adds_or_puts_back_is_asked_for_its_test() {
        use hide_agent_adapter::definition::Catalog;
        let _tables = crate::test_tables::own();
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = runtime(root.path());
        no_added_program(&mut runtime);
        let runtime = std::sync::Mutex::new(runtime);
        let settle = |files| {
            crate::runtime::agent_definitions::settle_and_hand_off(
                &runtime,
                root.path().to_owned(),
                Ok(Catalog::read(files)),
            )
        };
        settle(Vec::new());
        let echo = AdapterId::named("echo").unwrap();
        // Added while Hide runs, then 빼기 and 되돌리기: the same each time.
        for _ in 0..2 {
            settle(vec![echo_file("Echo Agent", "acp")]);
            let mut guard = runtime.lock().unwrap();
            let runtime = &mut *guard;
            while received.try_recv().is_ok() {}
            assert!(runtime.ask_untested_added());
            assert!(
                received
                    .try_iter()
                    .any(|order| matches!(order, Order::Lists { on, .. } if on.contains(&echo))),
                "the reader is handed echo"
            );
            runtime.desk_report(Report::Availability(vec![(
                echo,
                DeskAgentState::Ready,
                None,
            )]));
            runtime.desk_report(Report::Unread {
                adapter: echo,
                why: crate::model::DeskCommandsUnread::NoList,
                detail: None,
            });
            let shown = runtime.snapshot.status.agent_definitions.clone().unwrap();
            assert_eq!(
                shown.added[0].talk.as_ref().unwrap().test,
                crate::model::TalkTest::Passed
            );
            // Asked once; a passed agent is not asked again.
            assert!(!runtime.ask_untested_added());
            drop(guard);
            settle(Vec::new());
        }
    }

    /// What `hide agent catalog` answers of definition `id`'s test, and
    /// whether it says a test is still on its way.
    fn acp_answer(runtime: &mut Runtime, id: &str) -> (Value, bool) {
        let node = runtime.node.as_str().to_owned();
        let catalog = runtime.agent_catalog(&node, None, false).unwrap();
        let row = catalog["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|item| item["id"] == id)
            .unwrap_or_else(|| panic!("no {id} in the catalog"))
            .clone();
        (row["acp"].clone(), catalog["acp_tests_pending"] == true)
    }

    /// Reads the definition folder again as holding `file` alone; whether
    /// the snapshot changed.
    fn settle_file(
        runtime: &std::sync::Mutex<Runtime>,
        root: &std::path::Path,
        file: hide_agent_adapter::definition::UserFile,
    ) -> bool {
        crate::runtime::agent_definitions::settle_and_hand_off(
            runtime,
            root.to_owned(),
            Ok(hide_agent_adapter::definition::Catalog::read(vec![file])),
        )
    }

    /// A runtime whose definition folder holds `echo` (`echo_file`), with
    /// its program found on this machine, read into the caller's own tables
    /// (`crate::test_tables::own`).
    fn with_echo(root: &std::path::Path) -> (std::sync::Mutex<Runtime>, Receiver<Order>) {
        let (mut runtime, received) = runtime(root);
        no_added_program(&mut runtime);
        let runtime = std::sync::Mutex::new(runtime);
        assert!(settle_file(&runtime, root, echo_file("Echo Agent", "acp")));
        let echo = AdapterId::named("echo").expect("a well-formed kind");
        runtime
            .lock()
            .unwrap()
            .desk_report(Report::Availability(vec![(
                echo,
                DeskAgentState::Ready,
                None,
            )]));
        (runtime, received)
    }

    /// Verify round 1 of mission-164: a definition file edited in place
    /// names another program under the same id, and what was read of the
    /// old one is not the new one's. Its failed test stood beside the new
    /// `run` until Hide started again, nothing read the new program, and a
    /// new name was not drawn. A name alone moves only what is drawn: the
    /// reader does not read the same program twice, so a result dropped
    /// then would never come back.
    #[test]
    fn a_definition_file_edited_in_place_is_tested_and_named_afresh() {
        let _tables = crate::test_tables::own();
        let root = tempfile::tempdir().unwrap();
        let (runtime, received) = with_echo(root.path());
        let echo = AdapterId::named("echo").expect("a well-formed kind");
        let label = |runtime: &Runtime| -> Option<String> {
            let desk = runtime.snapshot.desk.as_ref().expect("desk");
            let listed = desk.agents.iter().find(|agent| agent.id == echo)?;
            Some(listed.label.clone())
        };
        let failed = json!({"run": ["echo-agent", "acp"], "test": "failed",
            "reason": "the process did not start: echo-agent: no such file"});
        {
            let mut guard = runtime.lock().unwrap();
            assert_eq!(acp_answer(&mut guard, "echo").0["test"], "pending");
            guard.desk_report(Report::Unread {
                adapter: echo,
                why: crate::model::DeskCommandsUnread::Failed,
                detail: Some("the process did not start: echo-agent: no such file".into()),
            });
            assert_eq!(acp_answer(&mut guard, "echo").0, failed);
            while received.try_recv().is_ok() {}
        }

        // The same program under another name: drawn, and nothing read.
        assert!(settle_file(
            &runtime,
            root.path(),
            echo_file("Echo Two", "acp")
        ));
        {
            let mut guard = runtime.lock().unwrap();
            assert_eq!(label(&guard).as_deref(), Some("Echo Two"));
            assert_eq!(acp_answer(&mut guard, "echo").0, failed);
            assert!(
                received
                    .try_iter()
                    .all(|order| !matches!(order, Order::Check { .. })),
                "a name starts no look"
            );
        }

        // Another start: the old result is gone, and every agent is looked
        // at again, which reads this one.
        assert!(settle_file(
            &runtime,
            root.path(),
            echo_file("Echo Two", "stdio")
        ));
        let mut guard = runtime.lock().unwrap();
        let looked: Vec<Vec<AdapterId>> = received
            .try_iter()
            .filter_map(|order| match order {
                Order::Check { on, .. } => Some(on),
                _ => None,
            })
            .collect();
        assert!(
            looked.iter().any(|on| on.contains(&echo)),
            "a look that reads echo is ordered: {looked:?}"
        );
        // Off the bar until that look finds the new program.
        assert_eq!(label(&guard), None);
        guard.desk_report(Report::Availability(vec![(
            echo,
            DeskAgentState::Ready,
            None,
        )]));
        assert_eq!(label(&guard).as_deref(), Some("Echo Two"));
        assert_eq!(
            acp_answer(&mut guard, "echo"),
            (
                json!({"run": ["echo-agent", "stdio"], "test": "pending", "reason": null}),
                true
            )
        );
    }

    /// Verify round 1 of mission-164: the reader leaves an agent alone while
    /// a session of it is open, since the session sends its list. One that
    /// sends none was never said to have none, so once its session closed
    /// its test waited for good and each `hide agent catalog` with it. A
    /// session that opens with no list kept says so, over an older failure.
    #[test]
    fn an_agent_whose_session_opened_with_no_list_has_passed_after_it_closes() {
        let _tables = crate::test_tables::own();
        let root = tempfile::tempdir().unwrap();
        let (runtime, _received) = with_echo(root.path());
        let echo = AdapterId::named("echo").expect("a well-formed kind");
        let mut guard = runtime.lock().unwrap();
        let runtime = &mut *guard;
        assert!(event(runtime, "desk_select", json!({"agent": "echo"})));
        assert_eq!(acp_answer(runtime, "echo").0["test"], "pending");
        runtime.desk_report(Report::Unread {
            adapter: echo,
            why: crate::model::DeskCommandsUnread::Failed,
            detail: Some("the process did not start".into()),
        });
        assert_eq!(acp_answer(runtime, "echo").0["test"], "failed");

        assert!(send(runtime, None, json!({"text": "hello"})));
        let grant = opened(runtime, echo);
        let passed = (
            json!({"run": ["echo-agent", "acp"], "test": "passed", "reason": null}),
            false,
        );
        assert_eq!(acp_answer(runtime, "echo"), passed);
        runtime.test_seat_report(SeatReport::Ended {
            grant,
            cause: EndCause::Asked,
            detail: None,
            turn: None,
        });
        assert_eq!(acp_answer(runtime, "echo"), passed);
        // The list its session sends later is its list.
        read_ahead(runtime, echo, &["help"], "echo 1");
        assert_eq!(acp_answer(runtime, "echo"), passed);
        assert!(runtime.agent_commands.lists.contains_key(&echo));
    }

    /// mission-164: an agent a definition file adds is one of the bar's
    /// after the catalog's under its file's name, once its program was found
    /// on this machine, and can be chosen, and `hide agent catalog` says how
    /// its test went: under way from the first ask, which starts its read as
    /// the first `/` on it does, then passed once a session opened, with a
    /// list or with none, or failed with why. A file taken away takes its
    /// agent off the bar, and what named it keeps naming it.
    #[test]
    fn an_added_agent_is_on_the_bar_and_the_catalog_says_how_its_test_went() {
        use hide_agent_adapter::definition::{Catalog, UserFile};
        let _tables = crate::test_tables::own();
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = runtime(root.path());
        // Hermes, which a built-in file adds, is not on this machine.
        no_added_program(&mut runtime);
        let runtime = std::sync::Mutex::new(runtime);
        let settle = |files: Vec<UserFile>| {
            crate::runtime::agent_definitions::settle_and_hand_off(
                &runtime,
                root.path().to_owned(),
                Ok(Catalog::read(files)),
            )
        };
        assert!(settle(vec![echo_file("Echo Agent", "acp")]));
        let echo = AdapterId::named("echo").expect("a well-formed kind");
        let bar = |runtime: &Runtime| -> Vec<(String, String, DeskAgentState)> {
            runtime
                .snapshot
                .desk
                .as_ref()
                .expect("desk")
                .agents
                .iter()
                .map(|agent| {
                    (
                        agent.id.as_str().to_owned(),
                        agent.label.clone(),
                        agent.state,
                    )
                })
                .collect()
        };
        let test = acp_answer;
        {
            let mut guard = runtime.lock().unwrap();
            let runtime = &mut *guard;
            // Not on the bar before its program is found, as Hermes is not.
            let names = |runtime: &Runtime| -> Vec<String> {
                bar(runtime).into_iter().map(|agent| agent.0).collect()
            };
            assert_eq!(
                names(runtime),
                ["claude", "codex", "agy", "grok", "pi", "omp"]
            );
            // The look the read ordered found its program.
            runtime.desk_report(Report::Availability(vec![(
                echo,
                DeskAgentState::Ready,
                None,
            )]));
            let listed = bar(runtime);
            assert_eq!(
                names(runtime),
                ["claude", "codex", "agy", "grok", "pi", "omp", "echo"]
            );
            assert_eq!(
                listed.last().unwrap(),
                &(
                    "echo".to_owned(),
                    "Echo Agent".to_owned(),
                    DeskAgentState::Ready
                )
            );
            assert!(event(runtime, "desk_select", json!({"agent": "echo"})));
            assert_eq!(runtime.desk.stored.selection.agent, Some(echo));

            // The first ask makes it one the reader reads; nothing ran yet.
            while received.try_recv().is_ok() {}
            assert_eq!(
                test(runtime, "echo"),
                (
                    json!({"run": ["echo-agent", "acp"], "test": "pending", "reason": null}),
                    true
                )
            );
            let read: Vec<Vec<AdapterId>> = received
                .try_iter()
                .filter_map(|order| match order {
                    Order::Lists { on, .. } => Some(on),
                    _ => None,
                })
                .collect();
            assert!(
                read.iter().any(|on| on.contains(&echo)),
                "the reader is handed echo: {read:?}"
            );
            // The same ask again starts nothing more. One of the catalog's
            // names no `[acp]`, and neither does a definition without one.
            assert_eq!(test(runtime, "claude-code").0, Value::Null);
            assert_eq!(test(runtime, "gemini").0, Value::Null);
            assert!(
                received
                    .try_iter()
                    .all(|order| !matches!(order, Order::Lists { .. }))
            );
            // The caller's wait is over: the answer says so and waits no more.
            let node = runtime.node.as_str().to_owned();
            let late = runtime.agent_catalog(&node, None, true).unwrap();
            assert_eq!(late["acp_tests_pending"], false);

            runtime.desk_report(Report::Unread {
                adapter: echo,
                why: crate::model::DeskCommandsUnread::Failed,
                detail: Some("the process did not start: echo-agent: no such file".into()),
            });
            assert_eq!(
                test(runtime, "echo"),
                (
                    json!({"run": ["echo-agent", "acp"], "test": "failed",
                        "reason": "the process did not start: echo-agent: no such file"}),
                    false
                )
            );
            runtime.desk_report(Report::Unread {
                adapter: echo,
                why: crate::model::DeskCommandsUnread::SignIn,
                detail: None,
            });
            let (signed_out, _) = test(runtime, "echo");
            assert_eq!(signed_out["test"], "failed");
            assert!(
                signed_out["reason"].as_str().unwrap().contains("sign-in"),
                "{signed_out}"
            );
            // A session that opened has passed, with no list or with one.
            runtime.desk_report(Report::Unread {
                adapter: echo,
                why: crate::model::DeskCommandsUnread::NoList,
                detail: None,
            });
            assert_eq!(test(runtime, "echo").0["test"], "passed");
            read_ahead(runtime, echo, &["help"], "echo 1");
            assert_eq!(
                test(runtime, "echo"),
                (
                    json!({"run": ["echo-agent", "acp"], "test": "passed", "reason": null}),
                    false
                )
            );

            // A program that is not on the machine is never started, so
            // nothing was tried.
            runtime.desk_report(Report::Availability(vec![(
                echo,
                DeskAgentState::CliMissing,
                Some("echo-agent".into()),
            )]));
            assert_eq!(
                test(runtime, "echo").0,
                json!({"run": ["echo-agent", "acp"], "test": "untested",
                    "reason": "echo-agent is not on this machine"})
            );
            // The box that chose it keeps it on the bar, saying so.
            assert_eq!(
                bar(runtime).last().unwrap(),
                &(
                    "echo".to_owned(),
                    "Echo Agent".to_owned(),
                    DeskAgentState::CliMissing
                )
            );
            // The built-in file's agent is tested the same way.
            assert_eq!(
                test(runtime, "hermes").0,
                json!({"run": ["hermes", "acp"], "test": "untested",
                    "reason": "hermes is not on this machine"})
            );
        }

        // The file is gone: its agent leaves the bar and the catalog, its
        // list and mark go, and the box that chose it still names it.
        assert!(settle(Vec::new()));
        let mut guard = runtime.lock().unwrap();
        let runtime = &mut *guard;
        assert!(!echo.listed());
        assert!(bar(runtime).iter().all(|agent| agent.0 != "echo"));
        assert!(!runtime.agent_commands.lists.contains_key(&echo));
        assert!(!runtime.agent_commands.read_marks.contains_key(&echo));
        assert_eq!(runtime.desk.stored.selection.agent, Some(echo));
        let node = runtime.node.as_str().to_owned();
        let catalog = runtime.agent_catalog(&node, None, false).unwrap();
        assert!(
            catalog["items"]
                .as_array()
                .unwrap()
                .iter()
                .all(|item| item["id"] != "echo")
        );
        assert!(
            !send(runtime, None, json!({"text": "hello"})),
            "no agent takes it"
        );
    }

    /// D-92: `매번 물어보기` makes each request a card of the agent's own
    /// options as it names them, but a line of `hide` commands, which Hide
    /// allows once itself; the choice holds from the next request.
    /// Hide AI's read of a reply, as the analyzer hands it back.
    /// Hide AI's judgment of thread `thread`'s turn that ended in reply
    /// `reply`, as the label pipeline hands it to the desk.
    fn verdict(
        thread: u64,
        reply: u64,
        line: &str,
        end: LabelEnd,
    ) -> Vec<crate::labels::worker::ThreadLabel> {
        vec![crate::labels::worker::ThreadLabel {
            number: thread,
            reply: Some((reply, end)),
            line: Some(line.into()),
            ..Default::default()
        }]
    }

    /// The newest thread's row as the section has it now.
    fn newest_row(runtime: &mut Runtime) -> crate::model::DeskThreadRow {
        runtime.snapshot_delta_payload(0);
        let section = runtime.snapshot.desk_threads.as_deref().unwrap();
        section.rows.last().unwrap().clone()
    }

    /// Thread and reply of a turn that answered `text` and ended.
    fn answered(runtime: &mut Runtime, tag: u64, text: &str) -> (u64, u64) {
        runtime.test_seat_report(SeatReport::Text {
            tag,
            text: text.into(),
        });
        runtime.test_seat_report(SeatReport::TurnEnded {
            tag,
            outcome: TurnOutcome::Done,
        });
        let thread = runtime.desk.threads.newest().unwrap();
        let reply = runtime
            .desk
            .threads
            .line(thread)
            .unwrap()
            .last_reply
            .unwrap();
        (thread, reply)
    }

    /// The windows' report, as hided sums it: the threads they show now.
    fn shows_threads(runtime: &mut Runtime, threads: &[u64]) -> bool {
        runtime.dispatch_json(
            &serde_json::to_vec(&json!({
                "schema_version": crate::model::SCHEMA_VERSION,
                "kind": "window_thread",
                "payload": {"threads": threads},
            }))
            .unwrap(),
        )
    }

    /// A thread open at a room's right is read: through its reply as it
    /// opens, and each reply that arrives while it stays open is never
    /// published unread; one that arrives after it closed is news.
    #[test]
    fn an_open_thread_stays_read_through_new_replies_until_it_closes() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received, tag) = talking(root.path());
        let (thread, _) = answered(&mut runtime, tag, "first");
        assert!(runtime.test_thread_unread(thread), "not open yet");

        assert!(shows_threads(&mut runtime, &[thread]), "opening reads it");
        assert!(!runtime.test_thread_unread(thread));

        let turn = |runtime: &mut Runtime, text: &str| {
            say(runtime, json!({"text": "more"}));
            let tag = sent(&received).tag;
            answered(runtime, tag, text).1
        };
        let second = turn(&mut runtime, "second");
        assert!(!runtime.test_thread_unread(thread), "read as it arrived");
        assert_eq!(runtime.desk.threads.line(thread).unwrap().seen, second);

        shows_threads(&mut runtime, &[]);
        turn(&mut runtime, "third");
        assert!(runtime.test_thread_unread(thread), "closed: news again");
    }

    /// The same page with nobody at the computer: the reply that came after
    /// the last input is unread again as the computer is left, one that comes
    /// meanwhile is news, and coming back reads what the page shows.
    #[test]
    fn an_open_thread_nobody_sits_at_is_not_read() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received, tag) = talking(root.path());
        let computer = |runtime: &mut Runtime, in_use: bool| {
            runtime.dispatch_json(
                &serde_json::to_vec(&json!({
                    "schema_version": crate::model::SCHEMA_VERSION,
                    "kind": "computer_use",
                    "payload": {"in_use": in_use, "last_input_unix_ms": 0},
                }))
                .unwrap(),
            )
        };
        let thread = runtime.desk.threads.newest().unwrap();
        shows_threads(&mut runtime, &[thread]);
        answered(&mut runtime, tag, "first");
        assert!(!runtime.test_thread_unread(thread), "read as it arrived");
        assert!(computer(&mut runtime, false));
        assert!(runtime.test_thread_unread(thread), "nobody saw it");

        assert!(computer(&mut runtime, true));
        assert!(!runtime.test_thread_unread(thread), "back at the seat");
        computer(&mut runtime, false);
        say(&mut runtime, json!({"text": "more"}));
        let tag = sent(&received).tag;
        answered(&mut runtime, tag, "second");
        assert!(runtime.test_thread_unread(thread), "news");
    }

    /// D-11, D-29, D-30, B53: a reply Hide AI reads as a question puts its
    /// thread asking and on Needs You with its line as the row's summary;
    /// reading it takes the line to 쉬는 중 but not the asking, the thread's next
    /// turn ends the asking and keeps the summary, and the same read coming
    /// again then changes nothing.
    #[test]
    fn a_reply_read_as_a_question_asks_until_its_next_turn_and_is_on_needs_you_until_read() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received, tag) = talking(root.path());
        let (thread, reply) = answered(&mut runtime, tag, "A와 B 중 어느 쪽으로 할까요?");
        // Its end is told to Hide AI's label pipeline, which reads the
        // thread as a session (PRD bot-thread-analysis D-01, D-03).
        let news = runtime.take_thread_news();
        assert!(
            news.turns
                .iter()
                .any(|(number, turn)| *number == thread && !turn.working),
            "{news:?}"
        );
        assert!(
            runtime.desk.threads.line(thread).unwrap().last_reply == Some(reply),
            "the reply Hide AI reads is the thread's last"
        );

        let read = |runtime: &mut Runtime| {
            let row = newest_row(runtime);
            let section = runtime.snapshot.desk_threads.as_deref().unwrap();
            (
                row.state,
                (row.mark, row.mark_read),
                row.summary,
                section
                    .asks
                    .iter()
                    .map(|ask| ask.id.clone())
                    .collect::<Vec<_>>(),
                runtime.snapshot.navigator.agent_scope.desk_asks.clone(),
                section
                    .resting
                    .iter()
                    .map(|ask| ask.id.clone())
                    .collect::<Vec<_>>(),
            )
        };
        let summary = Some("A와 B 중 고르기".to_owned());
        assert!(runtime.desk_thread_labels(verdict(
            thread,
            reply,
            "A와 B 중 고르기",
            LabelEnd::Question
        )));
        assert_eq!(
            read(&mut runtime),
            (
                crate::model::DeskThreadState::Asking,
                (crate::agent_state::RowMark::Turn, false),
                summary.clone(),
                vec![format!("desk:{thread}:{reply}")],
                vec![thread],
                vec![]
            )
        );
        assert!(event(
            &mut runtime,
            "desk_thread_seen",
            json!({"thread": thread, "through": reply})
        ));
        assert_eq!(
            read(&mut runtime),
            (
                crate::model::DeskThreadState::Asking,
                (crate::agent_state::RowMark::Turn, true),
                summary.clone(),
                vec![],
                vec![],
                vec![format!("desk:{thread}:{reply}")]
            )
        );

        assert!(send(&mut runtime, Some(thread), json!({"text": "A로"})));
        sent(&received);
        assert_eq!(
            read(&mut runtime),
            (
                crate::model::DeskThreadState::Thinking,
                (crate::agent_state::RowMark::Going, false),
                summary.clone(),
                vec![],
                vec![],
                vec![]
            )
        );
        assert!(!runtime.desk_thread_labels(verdict(
            thread,
            reply,
            "A와 B 중 고르기",
            LabelEnd::Question
        )));
        assert_eq!(
            read(&mut runtime),
            (
                crate::model::DeskThreadState::Thinking,
                (crate::agent_state::RowMark::Going, false),
                summary,
                vec![],
                vec![],
                vec![]
            )
        );
    }

    /// D-30: a reply that does not ask keeps Hide AI's line as its row's
    /// summary and asks nothing; the read moves the row's `rev`, so every
    /// window reads the thread again. A newer reply shows its own first line
    /// until its read lands, and a read of the older reply then is dropped.
    #[test]
    fn every_reply_end_keeps_its_line_as_the_rows_summary_and_only_a_question_asks() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received, tag) = talking(root.path());
        let (thread, reply) = answered(
            &mut runtime,
            tag,
            "**테스트** 셋을 다 돌렸어요.\n모두 통과.",
        );
        let before = newest_row(&mut runtime);
        assert_eq!(before.summary, None);
        assert!(runtime.desk_thread_labels(verdict(
            thread,
            reply,
            "테스트 3개 모두 통과",
            LabelEnd::Done
        )));
        let row = newest_row(&mut runtime);
        assert_eq!(row.summary.as_deref(), Some("테스트 3개 모두 통과"));
        assert_eq!(row.state, crate::model::DeskThreadState::Done);
        assert_ne!(row.rev, before.rev, "a read moves the row");
        assert!(
            runtime
                .snapshot
                .desk_threads
                .as_deref()
                .unwrap()
                .asks
                .is_empty()
        );
        assert!(runtime.snapshot.navigator.agent_scope.desk_asks.is_empty());

        assert!(send(&mut runtime, Some(thread), json!({"text": "하나 더"})));
        let next = sent(&received);
        let (_, newer) = answered(&mut runtime, next.tag, "하나 더 돌렸어요");
        let row = newest_row(&mut runtime);
        assert_eq!(row.summary, None, "a newer reply shows its own first line");
        assert_eq!(
            row.preview,
            Some(crate::model::DeskThreadPreview::Text {
                text: "하나 더 돌렸어요".into()
            })
        );
        assert!(!runtime.desk_thread_labels(verdict(
            thread,
            reply,
            "테스트 3개 모두 통과",
            LabelEnd::Done
        )));
        assert!(runtime.desk_thread_labels(verdict(thread, newer, "하나 더 통과", LabelEnd::Done)));
        assert_eq!(
            newest_row(&mut runtime).summary.as_deref(),
            Some("하나 더 통과")
        );
    }

    /// D-30: with Hide AI off or failing the read brings nothing, so the row
    /// keeps the reply's first line and asks nothing.
    #[test]
    fn a_failed_read_leaves_no_summary_and_the_first_line_shows() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, _received, tag) = talking(root.path());
        answered(&mut runtime, tag, "어느 쪽으로 할까요?");
        assert!(!runtime.desk_thread_labels(Vec::new()));
        let row = newest_row(&mut runtime);
        assert_eq!(row.summary, None);
        assert_eq!(row.state, crate::model::DeskThreadState::Done);
        assert_eq!(
            row.preview,
            Some(crate::model::DeskThreadPreview::Text {
                text: "어느 쪽으로 할까요?".into()
            })
        );
    }

    /// D-29, B37, B54: a card that waits puts its thread on this machine's
    /// Needs You, counted with the agents, until it is answered; switching
    /// Hide Bot off takes it away.
    #[test]
    fn a_waiting_card_is_its_threads_needs_you_line_until_answered() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, _received, _) = talking(root.path());
        ask_permission(&mut runtime);
        let needs_you = |runtime: &mut Runtime| {
            runtime.snapshot_delta_payload(0);
            let scope = &runtime.snapshot.navigator.agent_scope;
            (scope.desk_asks.clone(), scope.overview_needs_you)
        };
        let (none, before) = needs_you(&mut runtime);
        assert_eq!(none, Vec::<u64>::new());

        let waiting = request(&mut runtime, "touch notes.md").expect("a card");
        let thread = runtime.desk.threads.newest().unwrap();
        assert_eq!(needs_you(&mut runtime), (vec![thread], before + 1));
        let asks = &runtime.snapshot.desk_threads.as_deref().unwrap().asks;
        assert!(matches!(
            asks.as_slice(),
            [crate::model::DeskThreadAsk {
                ask: crate::model::DeskThreadAskKind::Approval {
                    card: DeskCardKind::Command
                },
                ..
            }]
        ));
        // Each card is its own ask, named by its item.
        assert_eq!(asks[0].id, format!("desk:{thread}:{waiting}"));
        // Read, a card stays until it is answered, as a session's approval does.
        assert!(event(
            &mut runtime,
            "desk_thread_seen",
            json!({"thread": thread, "through": waiting})
        ));
        assert_eq!(needs_you(&mut runtime), (vec![thread], before + 1));
        assert!(event(
            &mut runtime,
            "desk_approval",
            json!({"id": waiting, "option": "allow-once"})
        ));
        assert_eq!(needs_you(&mut runtime), (vec![], before));

        let second = request(&mut runtime, "touch more.md").expect("a second card");
        assert_eq!(needs_you(&mut runtime), (vec![thread], before + 1));
        assert_eq!(
            runtime.snapshot.desk_threads.as_deref().unwrap().asks[0].id,
            format!("desk:{thread}:{second}")
        );
        assert!(event(
            &mut runtime,
            "desk_settings_set",
            json!({"enabled": false})
        ));
        assert_eq!(needs_you(&mut runtime), (vec![], before));
    }

    /// mission-132 bot-reads: a thread is a session whose parent is its bot,
    /// so its finished reply no window has read is its line to read on this
    /// machine's scope, counted with the finished agents and never in Needs
    /// You, until it is read; a reply Hide AI read as a question stands in
    /// Needs You instead, and switching Hide Bot off takes the line away.
    #[test]
    fn an_unread_finished_reply_is_its_threads_line_to_read_until_read() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received, tag) = talking(root.path());
        let lines = |runtime: &mut Runtime| {
            runtime.snapshot_delta_payload(0);
            let scope = &runtime.snapshot.navigator.agent_scope;
            (
                scope.desk_reads.clone(),
                scope.desk_asks.clone(),
                scope.groups.done,
                scope.needs_you_lines,
            )
        };
        let (_, _, done, needs_you) = lines(&mut runtime);
        let (thread, reply) = answered(&mut runtime, tag, "12장으로 줄였어요");
        assert_eq!(
            lines(&mut runtime),
            (vec![thread], vec![], done + 1, needs_you)
        );
        assert_eq!(
            runtime.snapshot.desk_threads.as_deref().unwrap().reads,
            [thread]
        );

        assert!(event(
            &mut runtime,
            "desk_thread_seen",
            json!({"thread": thread, "through": reply})
        ));
        assert_eq!(lines(&mut runtime), (vec![], vec![], done, needs_you));

        // Made unread again, it is a line to read again.
        assert!(event(
            &mut runtime,
            "desk_thread_seen",
            json!({"thread": thread, "unread": true})
        ));
        assert_eq!(lines(&mut runtime).0, [thread]);

        // While its bot thinks it is at work, not a line to read.
        assert!(send(
            &mut runtime,
            Some(thread),
            json!({"text": "질문 하나"})
        ));
        let next = sent(&received);
        assert_eq!(lines(&mut runtime).0, Vec::<u64>::new());
        let (_, question) = answered(&mut runtime, next.tag, "A와 B 중 어느 쪽으로 할까요?");
        assert!(runtime.desk_thread_labels(verdict(
            thread,
            question,
            "A와 B 중 고르기",
            LabelEnd::Question
        )));
        assert_eq!(
            lines(&mut runtime),
            (vec![], vec![thread], done, needs_you + 1)
        );

        // Answered, its next reply is to read again, and off it is not.
        assert!(send(&mut runtime, Some(thread), json!({"text": "A로"})));
        let last = sent(&received);
        answered(&mut runtime, last.tag, "A로 했어요");
        assert_eq!(lines(&mut runtime).0, [thread]);
        assert!(event(
            &mut runtime,
            "desk_settings_set",
            json!({"enabled": false})
        ));
        assert_eq!(lines(&mut runtime), (vec![], vec![], done, needs_you));
    }

    #[test]
    fn as_the_agent_each_request_is_a_card_of_its_options_but_a_hide_line() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received, _) = talking(root.path());
        ask_permission(&mut runtime);
        event(
            &mut runtime,
            "desk_settings_set",
            json!({"permission":"allow_all"}),
        );
        for line in [
            "hide agent list",
            "hide agent read agent-1 --lines 80 2>&1",
            "hide agent archive agent-1 && hide agent list",
        ] {
            assert_eq!(request(&mut runtime, line), None, "{line}");
        }
        assert_eq!(answers(&received), vec![selected("allow-once"); 3]);
        // What reads its output runs another program: the agent's to ask.
        assert!(request(&mut runtime, "hide agent list | head -5").is_some());

        let waiting = request(&mut runtime, "touch notes.md").expect("the agent asked");
        assert_eq!(answers(&received), Vec::<Value>::new());
        assert_eq!(
            card(&runtime, waiting),
            DeskItem::Approval {
                id: waiting,
                card: DeskCardKind::Command,
                command: "touch notes.md".into(),
                folder: Some("/state/desk/work".into()),
                reason: None,
                options: claude_options(),
                state: DeskApprovalState::Waiting,
                chosen: None,
                answer: None,
                refusal: None,
                runs: Vec::new(),
                plan_runs: Vec::new(),
                bot: None,
            }
        );

        // Back to `전부 허용`: the card waits for its answer, and the next
        // request runs.
        runtime.snapshot.ui_state.agent_permissions.clear();
        assert_eq!(request(&mut runtime, "touch other.md"), None);
        assert!(matches!(
            card(&runtime, waiting),
            DeskItem::Approval {
                state: DeskApprovalState::Waiting,
                ..
            }
        ));
    }

    /// A phone's answer to a card of the test's thread, as hided asks it.
    fn phone_answer(
        runtime: &mut Runtime,
        mut answer: serde_json::Value,
    ) -> Result<serde_json::Value, String> {
        answer["thread"] = json!(runtime.test_thread());
        let call = serde_json::from_value(json!({ "approval": answer })).expect("an answer");
        runtime
            .desk_thread_call(call, crate::product_analytics::ActiveSurface::Phone)
            .map(|(value, _, _)| value)
    }

    /// PRD bot-other-device 6: a phone's answer goes to the agent as the
    /// window's does, its refusing line with it, and one the card cannot take
    /// says why and leaves the card waiting.
    #[test]
    fn a_phones_answer_goes_to_the_agent_as_the_windows_does() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received, _) = talking(root.path());
        let id = ask(&mut runtime);
        for (answer, code) in [
            (
                json!({"id": id, "option": "allow-forever"}),
                "approval_option",
            ),
            (json!({"id": id}), "approval_option"),
            (
                json!({"id": id, "option": "allow-once", "text": "go"}),
                "approval_text",
            ),
            (
                json!({"id": id + 1, "option": "allow-once"}),
                "approval_unknown",
            ),
        ] {
            assert_eq!(phone_answer(&mut runtime, answer), Err(code.to_owned()));
        }
        assert_eq!(answers(&received), Vec::<Value>::new());
        let thread = runtime.test_thread();
        assert_eq!(
            phone_answer(
                &mut runtime,
                json!({"id": id, "option": "reject-once", "text": "keep it"})
            ),
            Ok(json!({ "thread": thread }))
        );
        assert_eq!(answers(&received), [selected("reject-once")]);
        assert!(matches!(
            card(&runtime, id),
            DeskItem::Approval {
                state: DeskApprovalState::Rejected,
                chosen: Some(ChoiceKind::RejectOnce),
                refusal: Some(line),
                ..
            } if line == "keep it"
        ));
    }

    /// The operator's press goes to the agent as that option, whatever its
    /// kind; Hide keeps nothing of it, so the next request is a card again.
    #[test]
    fn the_option_the_operator_presses_goes_to_the_agent_as_it_is() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received, _) = talking(root.path());
        let id = ask(&mut runtime);
        assert_eq!(runtime.desk.test_seat().approvals.len(), 1);
        assert!(!event(
            &mut runtime,
            "desk_approval",
            json!({"id": id, "option": "allow-forever"})
        ));
        assert!(event(
            &mut runtime,
            "desk_approval",
            json!({"id": id, "option": "allow-always"})
        ));
        assert_eq!(answers(&received), [selected("allow-always")]);
        assert!(matches!(
            card(&runtime, id),
            DeskItem::Approval {
                state: DeskApprovalState::Allowed,
                chosen: Some(ChoiceKind::AllowAlways),
                answer: Some(name),
                ..
            } if name == "Yes, and don't ask again for touch commands"
        ));
        // Answered once only.
        assert!(!event(
            &mut runtime,
            "desk_approval",
            json!({"id": id, "option": "reject-once"})
        ));
        assert_eq!(
            phone_answer(&mut runtime, json!({"id": id, "option": "reject-once"})),
            Err("approval_unknown".to_owned())
        );
        assert!(request(&mut runtime, "rm -rf /tmp/x").is_some());

        let once = request(&mut runtime, "touch y").unwrap();
        assert!(event(
            &mut runtime,
            "desk_approval",
            json!({"id": once, "option": "allow-once"})
        ));
        assert!(matches!(
            card(&runtime, once),
            DeskItem::Approval {
                state: DeskApprovalState::Allowed,
                chosen: Some(ChoiceKind::AllowOnce),
                ..
            }
        ));
    }

    /// An option Hide has no word for keeps the agent's own name on the
    /// answered line, and `거절…` ends a card that offers no rejecting
    /// option as ACP's `cancelled`, which a card offering one refuses.
    #[test]
    fn a_card_with_no_rejecting_option_is_ended_by_refusing_it_as_cancelled() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received, _) = talking(root.path());
        ask_permission(&mut runtime);
        let plan: Vec<hide_desk::permission::Choice> = serde_json::from_value(json!([
            {"id": "plan", "kind": "other", "name": "Keep planning"},
            {"id": "go", "kind": "allow_once", "name": "Yes, start"},
        ]))
        .unwrap();
        let other = request_with(&mut runtime, "rm -rf /tmp/x", plan.clone()).unwrap();
        assert!(event(
            &mut runtime,
            "desk_approval",
            json!({"id": other, "option": "plan"})
        ));
        assert!(matches!(
            card(&runtime, other),
            DeskItem::Approval { chosen: Some(ChoiceKind::Other), answer: Some(name), .. }
                if name == "Keep planning"
        ));

        let ended = request_with(&mut runtime, "rm -rf /tmp/x", plan).unwrap();
        assert!(event(
            &mut runtime,
            "desk_approval",
            json!({"id": ended, "option": null})
        ));
        assert_eq!(
            answers(&received),
            [
                selected("plan"),
                json!({"outcome": {"outcome": "cancelled"}})
            ]
        );
        assert!(matches!(
            card(&runtime, ended),
            DeskItem::Approval {
                state: DeskApprovalState::Rejected,
                chosen: None,
                answer: None,
                ..
            }
        ));

        let offers = request(&mut runtime, "rm -rf /tmp/x").unwrap();
        assert!(!event(
            &mut runtime,
            "desk_approval",
            json!({"id": offers, "option": null})
        ));
        assert!(matches!(
            card(&runtime, offers),
            DeskItem::Approval {
                state: DeskApprovalState::Waiting,
                ..
            }
        ));
    }

    #[test]
    fn a_refusal_with_a_line_stops_the_turn_and_sends_the_line_to_desk() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received, tag) = talking(root.path());
        let id = ask(&mut runtime);
        // The line is one line, and only a refusing option carries one.
        assert!(!event(
            &mut runtime,
            "desk_approval",
            json!({"id": id, "option": "allow-once", "text": "why"})
        ));
        assert!(!event(
            &mut runtime,
            "desk_approval",
            json!({"id": id, "option": "reject-once", "text": "x".repeat(MAX_REFUSAL_BYTES + 1)})
        ));
        assert!(event(
            &mut runtime,
            "desk_approval",
            json!({"id": id, "option": "reject-once", "text": "  끝날 때까지\n기다렸다가 지워줘 "})
        ));
        let orders: Vec<Order> = received.try_iter().collect();
        let answered = orders.iter().position(|order| {
            matches!(order,
            Order::Seat(_, SeatOrder::Answer { outcome, .. }) if *outcome == selected("reject-once"))
        });
        let cancelled = orders
            .iter()
            .position(|order| matches!(order, Order::Seat(_, SeatOrder::Cancel)));
        // The agent hears the refusal before the turn is cancelled (review
        // round 2, O1).
        assert!(
            matches!((answered, cancelled), (Some(answer), Some(cancel)) if answer < cancel),
            "{answered:?} {cancelled:?}"
        );
        let line = "끝날 때까지 기다렸다가 지워줘";
        assert!(matches!(
            card(&runtime, id),
            DeskItem::Approval { state: DeskApprovalState::Rejected, refusal: Some(refusal), .. }
                if refusal == line
        ));

        runtime.test_seat_report(SeatReport::TurnEnded {
            tag,
            outcome: TurnOutcome::Cancelled,
        });
        let send = sent(&received);
        assert_eq!(
            send.text,
            hide_desk::refusal_message(
                hide_desk::permission::CardKind::Command,
                "rm -rf /tmp/x",
                Some(line)
            )
        );
        assert!(matches!(
            items(&runtime).last(),
            Some(DeskItem::User { text, .. }) if text == line
        ));
    }

    #[test]
    fn a_plain_refusal_lets_the_turn_go_on() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received, tag) = talking(root.path());
        said(&mut runtime, tag, "Deleting it now.");
        let id = ask(&mut runtime);
        assert!(event(
            &mut runtime,
            "desk_approval",
            json!({"id": id, "option": "reject-once", "text": "   "})
        ));
        let orders: Vec<Order> = received.try_iter().collect();
        assert!(
            !orders
                .iter()
                .any(|order| matches!(order, Order::Seat(_, SeatOrder::Cancel)))
        );
        // The agent says the refusal itself, as Claude Code, Pi and omp do.
        said(
            &mut runtime,
            tag,
            " It was refused, so nothing was deleted.",
        );
        runtime.test_seat_report(SeatReport::TurnEnded {
            tag,
            outcome: TurnOutcome::Done,
        });
        assert!(
            !received
                .try_iter()
                .any(|order| matches!(order, Order::Seat(_, SeatOrder::Send(_))))
        );
    }

    /// An agent can end its turn on a refusal that carries no words (an ACP
    /// reply has no place for them): Desk tells it, so it says so and goes
    /// on as an agent that went on itself would, with no message shown as
    /// the operator's.
    #[test]
    fn a_plain_refusal_the_agent_ended_its_turn_on_is_sent_to_it() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received, tag) = talking(root.path());
        let id = ask(&mut runtime);
        assert!(event(
            &mut runtime,
            "desk_approval",
            json!({"id": id, "option": "reject-once"})
        ));
        let orders: Vec<Order> = received.try_iter().collect();
        assert!(
            !orders
                .iter()
                .any(|order| matches!(order, Order::Seat(_, SeatOrder::Cancel)))
        );
        let shown = items(&runtime).len();
        runtime.test_seat_report(SeatReport::TurnEnded {
            tag,
            outcome: TurnOutcome::Cancelled,
        });
        let send = sent(&received);
        // It names the refused call and forbids doing it another way.
        assert!(send.text.contains("shell command"), "{}", send.text);
        assert!(send.text.contains("rm -rf /tmp/x"), "{}", send.text);
        assert!(
            send.text.ends_with(hide_desk::REFUSED_DO_NOT_RETRY),
            "{}",
            send.text
        );
        assert_eq!(items(&runtime).len(), shown);
        assert!(matches!(
            card(&runtime, id),
            DeskItem::Approval {
                state: DeskApprovalState::Rejected,
                refusal: None,
                ..
            }
        ));

        // Its answer ends the turn Desk started, and nothing more goes.
        runtime.test_seat_report(SeatReport::TurnEnded {
            tag: send.tag,
            outcome: TurnOutcome::Done,
        });
        assert!(
            !received
                .try_iter()
                .any(|order| matches!(order, Order::Seat(_, SeatOrder::Send(_))))
        );
    }

    /// Antigravity answers its turn as ended after a refusal without a
    /// word about it, its words before the call aside: Desk tells it too.
    #[test]
    fn a_plain_refusal_the_agent_answered_its_turn_after_without_a_word_is_sent_to_it() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received, tag) = talking(root.path());
        said(&mut runtime, tag, "Running the removal directly.");
        let id = ask(&mut runtime);
        assert!(event(
            &mut runtime,
            "desk_approval",
            json!({"id": id, "option": "reject-once"})
        ));
        runtime.test_seat_report(SeatReport::TurnEnded {
            tag,
            outcome: TurnOutcome::Done,
        });
        let send = sent(&received);
        assert!(send.text.contains("rm -rf /tmp/x"), "{}", send.text);
        assert!(
            send.text.ends_with(hide_desk::REFUSED_DO_NOT_RETRY),
            "{}",
            send.text
        );
    }

    /// A message the operator queued during the turn goes after a plain
    /// refusal the agent was silent on, with no words of Desk's first.
    #[test]
    fn a_queued_message_goes_instead_of_a_plain_refusal_s_notice() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received, tag) = talking(root.path());
        let id = ask(&mut runtime);
        assert!(event(
            &mut runtime,
            "desk_approval",
            json!({"id": id, "option": "reject-once"})
        ));
        assert!(say(&mut runtime, json!({"text": "clean only dist"})));
        runtime.test_seat_report(SeatReport::TurnEnded {
            tag,
            outcome: TurnOutcome::Done,
        });
        assert_eq!(sent(&received).text, "clean only dist");
    }

    /// Review S1: a refusal with the operator's line is told to the agent
    /// before a message they queued during the turn, which goes after it.
    #[test]
    fn a_refusal_s_line_is_told_before_a_message_queued_during_the_turn() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received, tag) = talking(root.path());
        let id = ask(&mut runtime);
        assert!(say(&mut runtime, json!({"text": "clean only dist"})));
        assert!(event(
            &mut runtime,
            "desk_approval",
            json!({"id": id, "option": "reject-once", "text": "keep tmp"})
        ));
        runtime.test_seat_report(SeatReport::TurnEnded {
            tag,
            outcome: TurnOutcome::Cancelled,
        });
        let told = sent(&received);
        assert!(told.text.ends_with("keep tmp"), "{}", told.text);
        no_send(&received);
        runtime.test_seat_report(SeatReport::TurnEnded {
            tag: told.tag,
            outcome: TurnOutcome::Done,
        });
        assert_eq!(sent(&received).text, "clean only dist");
    }

    /// A line the operator refused with is not replaced by a plain refusal
    /// of a card that waited beside it.
    #[test]
    fn a_refusal_s_line_outlives_a_plain_refusal_after_it() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received, tag) = talking(root.path());
        let first = ask(&mut runtime);
        let second = request(&mut runtime, "rm -rf /tmp/y").expect("it asks");
        assert!(event(
            &mut runtime,
            "desk_approval",
            json!({"id": first, "option": "reject-once", "text": "keep tmp"})
        ));
        assert!(event(
            &mut runtime,
            "desk_approval",
            json!({"id": second, "option": "reject-once"})
        ));
        runtime.test_seat_report(SeatReport::TurnEnded {
            tag,
            outcome: TurnOutcome::Cancelled,
        });
        let send = sent(&received);
        assert!(send.text.contains("rm -rf /tmp/x"), "{}", send.text);
        assert!(send.text.ends_with("keep tmp"), "{}", send.text);
    }

    /// A reply already at its cap cannot show the words written after a
    /// refusal, so it does not read as silent.
    #[test]
    fn a_reply_at_its_cap_never_reads_as_silent_after_a_refusal() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received, tag) = talking(root.path());
        said(&mut runtime, tag, &"x".repeat(MAX_REPLY_BYTES + 1));
        let id = ask(&mut runtime);
        assert!(event(
            &mut runtime,
            "desk_approval",
            json!({"id": id, "option": "reject-once"})
        ));
        said(&mut runtime, tag, "It was refused.");
        runtime.test_seat_report(SeatReport::TurnEnded {
            tag,
            outcome: TurnOutcome::Done,
        });
        assert!(
            !received
                .try_iter()
                .any(|order| matches!(order, Order::Seat(_, SeatOrder::Send(_))))
        );
    }

    /// The agent writes `text` into the turn's reply.
    fn said(runtime: &mut Runtime, tag: u64, text: &str) {
        runtime.test_seat_report(SeatReport::Text {
            tag,
            text: text.into(),
        });
    }

    /// A stopped reply says why it ended and how long its turn worked, from
    /// the core's own start of the turn, which its thread draws as the end
    /// line: the operator's stop as `interrupted`, a process that ended under
    /// it as `exited`; a turn that failed says so in its notice alone
    /// (with-hide/hide#3676 review S3, O4).
    #[test]
    fn a_stopped_reply_records_why_it_ended_and_how_long_it_worked() {
        for (outcome, reason) in [
            (TurnOutcome::Cancelled, Some(SessionEnd::Interrupted)),
            (TurnOutcome::Ended, Some(SessionEnd::Exited)),
            (TurnOutcome::Failed(Some("rate limited".into())), None),
            (TurnOutcome::Done, None),
        ] {
            let root = tempfile::tempdir().unwrap();
            let started = crate::links::now_ms();
            let (mut runtime, _received, tag) = talking(root.path());
            said(&mut runtime, tag, "Reading the logs.");
            runtime.test_seat_report(SeatReport::TurnEnded { tag, outcome });
            let elapsed = crate::links::now_ms() - started;
            let end = items(&runtime).into_iter().find_map(|item| match item {
                DeskItem::Reply { end, .. } => Some(end),
                _ => None,
            });
            let end = end.expect("a reply");
            assert_eq!(end.map(|end| end.reason), reason);
            assert!(end.is_none_or(|end| end.worked_ms <= elapsed));
        }
    }

    /// The work a thread's agent runs in the background is its row's, as
    /// the record of its seat's process last listed it, so the `도는 중`
    /// line over the thread's box lists it; a list from a process the seat
    /// no longer holds changes nothing, and the process's end empties it,
    /// since the work ends with the process.
    #[test]
    fn a_thread_s_running_work_is_its_row_s_until_its_process_ends() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, _received, _) = talking(root.path());
        let grant = runtime.desk.test_seat().grant.expect("an open process");
        let job = crate::model::SubagentRowSnapshot {
            id: "bg:b1".into(),
            kind: None,
            task: Some("npm test".into()),
            started_unix_ms: Some(1_000),
        };
        let work = crate::model::DeskRunningWork {
            background: 1,
            background_rows: vec![job.clone()],
            ..Default::default()
        };
        assert!(newest_row(&mut runtime).work.is_empty());
        runtime.test_seat_report(SeatReport::Running {
            grant,
            work: work.clone(),
            idle: false,
        });
        assert_eq!(newest_row(&mut runtime).work, work);
        runtime.test_seat_report(SeatReport::Running {
            grant: grant + 1,
            work: Default::default(),
            idle: true,
        });
        assert_eq!(newest_row(&mut runtime).work, work);
        runtime.test_seat_report(SeatReport::Ended {
            grant,
            cause: EndCause::Asked,
            detail: None,
            turn: None,
        });
        assert!(newest_row(&mut runtime).work.is_empty());
    }

    /// Claude Code wakes on its own when background work ends while Desk's
    /// agent rests, and Desk shows nothing of it (seen in a real Desk turn,
    /// mission-115 desk-bg-end); the next turn's read of the record brings
    /// the end once that turn closed, and it lands at the end of the reply
    /// the turn it was written in left; one for a turn Desk no longer
    /// remembers lands nowhere.
    #[test]
    fn an_end_written_while_the_agent_rested_lands_in_the_reply_before_the_next() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received, one) = talking(root.path());
        said(&mut runtime, one, "started");
        runtime.test_seat_report(SeatReport::TurnEnded {
            tag: one,
            outcome: TurnOutcome::Done,
        });
        say(&mut runtime, json!({"text": "did it end?"}));
        let two = sent(&received).tag;
        said(&mut runtime, two, "Yes.");
        runtime.test_seat_report(SeatReport::TurnEnded {
            tag: two,
            outcome: TurnOutcome::Done,
        });
        let end = |task: &str| {
            crate::desk::kept_mark(&json!({"sessionUpdate": "tool_call",
                "toolCallId": format!("bg:{task}"), "title": "", "status": "completed",
                "_meta": {"hide": {"at_ms": crate::links::now_ms(),
                    "background_end": {"result": "ended", "kind": "command"}}}}))
            .unwrap()
        };
        runtime.test_seat_report(SeatReport::Background {
            tag: one,
            line: end("b1"),
        });
        runtime.test_seat_report(SeatReport::Background {
            tag: two + 1,
            line: end("b2"),
        });
        let replies: Vec<Vec<(usize, String)>> = items(&runtime)
            .iter()
            .filter_map(|item| match item {
                DeskItem::Reply { lines, .. } => Some(
                    lines
                        .iter()
                        .filter_map(|line| match line {
                            crate::model::DeskTurnLine::Tool { at, call } => {
                                Some((*at, call["toolCallId"].as_str()?.to_owned()))
                            }
                            _ => None,
                        })
                        .collect(),
                ),
                _ => None,
            })
            .collect();
        assert_eq!(replies, [vec![(7, "bg:b1".to_owned())], vec![]]);
    }

    /// Where Desk's agent compacted lands beside its reply's lines, never
    /// among them, whether the record is read while the turn runs or after
    /// it closed, and once however often it is read; a turn that leaves no
    /// reply (no words, no command, no call) keeps none (mission-124
    /// compaction-line).
    #[test]
    fn a_compaction_lands_beside_the_reply_s_lines_and_a_turn_without_a_reply_keeps_none() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received, one) = talking(root.path());
        let mark = |at_ms: u64| {
            crate::desk::kept_mark(&json!({"sessionUpdate": "tool_call_update",
                "toolCallId": format!("compaction:{at_ms}"),
                "_meta": {"hide": {"at_ms": at_ms, "compaction": true}}}))
            .unwrap()
        };
        let now = crate::links::now_ms();
        said(&mut runtime, one, "Working.");
        runtime.test_seat_report(SeatReport::Background {
            tag: one,
            line: mark(now),
        });
        runtime.test_seat_report(SeatReport::TurnEnded {
            tag: one,
            outcome: TurnOutcome::Done,
        });
        for at_ms in [now, now + 1] {
            runtime.test_seat_report(SeatReport::Background {
                tag: one,
                line: mark(at_ms),
            });
        }
        say(&mut runtime, json!({"text": "and now?"}));
        let two = sent(&received).tag;
        runtime.test_seat_report(SeatReport::Background {
            tag: two,
            line: mark(now + 2),
        });
        runtime.test_seat_report(SeatReport::TurnEnded {
            tag: two,
            outcome: TurnOutcome::Done,
        });
        let replies: Vec<(usize, Vec<Option<u64>>)> = items(&runtime)
            .iter()
            .filter_map(|item| match item {
                DeskItem::Reply {
                    lines, compactions, ..
                } => Some((
                    lines.len(),
                    compactions.iter().map(|mark| mark.at_ms).collect(),
                )),
                _ => None,
            })
            .collect();
        assert_eq!(replies, [(0, vec![Some(now), Some(now + 1)])]);
    }

    #[test]
    fn a_stop_after_a_plain_refusal_tells_the_agent_nothing() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received, tag) = talking(root.path());
        let id = ask(&mut runtime);
        assert!(event(
            &mut runtime,
            "desk_approval",
            json!({"id": id, "option": "reject-once"})
        ));
        stop(&mut runtime, None);
        runtime.test_seat_report(SeatReport::TurnEnded {
            tag,
            outcome: TurnOutcome::Cancelled,
        });
        assert!(
            !received
                .try_iter()
                .any(|order| matches!(order, Order::Seat(_, SeatOrder::Send(_))))
        );
    }

    /// PRD external-connections B43: Hide Bot is on in an install that never
    /// saved its settings; switched off, only its switch reaches it.
    #[test]
    fn hide_bot_is_on_until_switched_off_and_then_only_its_switch_reaches_it() {
        let root = tempfile::tempdir().unwrap();
        let store = crate::desk::DeskStore::new(root.path().join("desk.json"));
        assert!(store.restore().settings.enabled, "no saved settings");
        let (mut runtime, received) = runtime(root.path());
        runtime.desk.stored.settings.enabled = false;
        // The fixture's own look, from switching its agents on.
        while received.try_recv().is_ok() {}
        for (kind, payload) in [
            ("desk_select", json!({"agent": "claude"})),
            ("desk_lane", json!({"view_width": 640})),
        ] {
            assert!(!event(&mut runtime, kind, payload), "{kind}");
        }
        assert!(!say(&mut runtime, json!({"text": "start something"})));
        assert!(received.try_iter().next().is_none());

        assert!(event(
            &mut runtime,
            "desk_settings_set",
            json!({"enabled": true})
        ));
        assert!(matches!(received.try_recv(), Ok(Order::Check { .. })));
        assert!(runtime.snapshot.desk.as_ref().unwrap().settings.enabled);
        assert!(event(
            &mut runtime,
            "desk_select",
            json!({"agent": "claude"})
        ));
    }

    /// A thread whose session was told older instructions than Hide Bot's
    /// current ones (one kept by an earlier build) has them told again with
    /// the turn that loads it; a session told the current ones is not, and
    /// the thread keeps which instructions its session was told.
    #[test]
    fn a_session_told_older_instructions_is_told_the_current_ones_when_it_loads() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = runtime(root.path());
        event(&mut runtime, "desk_select", json!({"agent": "claude"}));
        assert!(say(&mut runtime, json!({"text": "one"})));
        let one = sent(&received);
        assert_eq!((one.resume.as_deref(), one.retell), (None, false));
        opened(&mut runtime, AdapterId::CLAUDE);
        let guide = |runtime: &Runtime| {
            runtime
                .desk
                .threads
                .line(1)
                .and_then(|line| line.guide.clone())
        };
        // Kept only once the turn that handed them over ended done.
        assert_eq!(guide(&runtime), None);
        runtime.test_seat_report(SeatReport::TurnEnded {
            tag: one.tag,
            outcome: TurnOutcome::Done,
        });
        assert_eq!(guide(&runtime), Some(hide_desk::instructions_digest()));

        assert!(say(&mut runtime, json!({"text": "two"})));
        let two = sent(&received);
        assert_eq!(
            (two.resume.as_deref(), two.retell),
            (Some("claude-session"), false)
        );
        runtime.test_seat_report(SeatReport::TurnEnded {
            tag: two.tag,
            outcome: TurnOutcome::Done,
        });

        runtime.desk.threads.line_mut(1).unwrap().guide = None;
        assert!(say(&mut runtime, json!({"text": "three"})));
        let three = sent(&received);
        assert_eq!(
            (three.resume.as_deref(), three.retell),
            (Some("claude-session"), true)
        );
        // A turn that failed handed nothing over: the next one tells again.
        runtime.test_seat_report(SeatReport::TurnEnded {
            tag: three.tag,
            outcome: TurnOutcome::Failed(None),
        });
        assert_eq!(guide(&runtime), None);
        assert!(say(&mut runtime, json!({"text": "four"})));
        let four = sent(&received);
        assert!(four.retell);
        runtime.test_seat_report(SeatReport::TurnEnded {
            tag: four.tag,
            outcome: TurnOutcome::Done,
        });
        // Told: kept, with the same session, whose conversation goes on.
        assert_eq!(guide(&runtime), Some(hide_desk::instructions_digest()));
        assert_eq!(
            runtime
                .desk
                .threads
                .line(1)
                .and_then(|line| line.session.clone()),
            Some("claude-session".into())
        );
    }

    /// ADR 0068: the seat's process acts as its grant from its bind, so the
    /// hooks its session start runs before the session opens are answered;
    /// a process that never opened its session takes the grant with it.
    #[test]
    fn a_seat_s_grant_acts_while_its_session_opens_and_not_after_it_failed() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = runtime(root.path());
        event(&mut runtime, "desk_select", json!({"agent": "claude"}));
        assert!(say(&mut runtime, json!({"text": "what runs now?"})));
        let send = sent(&received);
        assert!(runtime.test_seat_report(SeatReport::Starting { tag: send.tag }));
        assert!(runtime.test_seat_report(SeatReport::Bound {
            tag: send.tag,
            grant: 41,
        }));
        assert!(runtime.desk_authority("test-node", 41).is_ok());
        assert_eq!(
            runtime.desk_authority("test-node", 42),
            Err("desk_not_running".into())
        );

        runtime.test_seat_report(SeatReport::OpenFailed {
            adapter: AdapterId::CLAUDE,
            error: OpenError::Failed("the session did not open".into()),
            turn: send.tag,
        });
        assert_eq!(
            runtime.desk_authority("test-node", 41),
            Err("desk_not_running".into())
        );
    }

    #[test]
    fn switching_desk_off_ends_its_process_and_keeps_its_conversation() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = runtime(root.path());
        event(&mut runtime, "desk_select", json!({"agent": "claude"}));
        assert!(say(&mut runtime, json!({"text": "what runs now?"})));
        sent(&received);
        let grant = opened(&mut runtime, AdapterId::CLAUDE);
        let card = ask(&mut runtime);
        assert!(runtime.desk_authority("test-node", grant).is_ok());
        let before = items(&runtime).len();

        assert!(event(
            &mut runtime,
            "desk_settings_set",
            json!({"enabled": false})
        ));
        let orders: Vec<Order> = received.try_iter().collect();
        assert!(
            orders
                .iter()
                .any(|order| matches!(order, Order::Seat(_, SeatOrder::Cancel)))
        );
        assert!(orders.iter().any(|order| matches!(order, Order::Off)));
        assert_eq!(
            runtime.desk_authority("test-node", grant),
            Err("desk_not_running".into())
        );
        let items = items(&runtime);
        assert!(items.len() >= before);
        assert!(
            items
                .iter()
                .any(|item| matches!(item, DeskItem::User { .. }))
        );
        assert!(items.iter().any(|item| matches!(item,
            DeskItem::Approval { id, state: DeskApprovalState::Closed, .. } if *id == card)));
        assert!(!runtime.snapshot.desk.as_ref().unwrap().settings.enabled);
    }

    #[test]
    fn a_message_starts_the_agent_and_its_reply_joins_the_conversation() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = runtime(root.path());
        assert!(event(
            &mut runtime,
            "desk_select",
            json!({"agent": "claude"})
        ));
        assert!(say(&mut runtime, json!({"text": "  what runs now?  "})));
        let send = sent(&received);
        assert_eq!(send.adapter, AdapterId::CLAUDE);
        assert_eq!(send.text, "what runs now?");
        assert_eq!(send.resume, None);

        opened(&mut runtime, AdapterId::CLAUDE);
        runtime.test_seat_report(SeatReport::Text {
            tag: send.tag,
            text: "two ".into(),
        });
        runtime.test_seat_report(SeatReport::Text {
            tag: send.tag,
            text: "sessions".into(),
        });
        let turn = live(&runtime).expect("a turn being written");
        assert_eq!(turn.text, "two sessions");
        assert!(turn.started_at_ms > 0);
        assert_eq!(turn.step, None);
        // The step the worker tells shows until it tells another or none.
        let step = |runtime: &Runtime| live(runtime).and_then(|turn| turn.step);
        let files = Some(hide_desk::permission::Step::Files);
        assert!(runtime.test_seat_report(SeatReport::Step {
            tag: send.tag,
            step: files,
        }));
        assert_eq!(step(&runtime), Some(crate::model::DeskStepKind::Files));
        assert!(!runtime.test_seat_report(SeatReport::Step {
            tag: send.tag,
            step: files,
        }));
        assert!(!runtime.test_seat_report(SeatReport::Step {
            tag: send.tag + 1,
            step: Some(hide_desk::permission::Step::Letter),
        }));
        assert!(runtime.test_seat_report(SeatReport::Step {
            tag: send.tag,
            step: None,
        }));
        assert_eq!(step(&runtime), None);
        runtime.test_seat_report(SeatReport::Text {
            tag: send.tag,
            text: " in @mission(mission-63 결제 흐름 정리 (11-25".into(),
        });
        // A mission whose token is still open is words; the chunk that
        // closes it puts its chip in the reply being written.
        assert!(live(&runtime).unwrap().missions.is_empty());
        runtime.test_seat_report(SeatReport::Text {
            tag: send.tag,
            text: ")).".into(),
        });
        assert_eq!(
            live(&runtime).unwrap().missions,
            [crate::model::DeskMissionMention {
                id: "mission-63".into(),
                title: "결제 흐름 정리 (11-25)".into(),
            }]
        );
        runtime.test_seat_report(SeatReport::Step {
            tag: send.tag,
            step: Some(hide_desk::permission::Step::Letter),
        });
        assert_eq!(step(&runtime), Some(crate::model::DeskStepKind::Letters));
        // The turn's calls and thoughts join it where they came among its
        // words; a call that moves is replaced where it stands.
        let call = |status: &str| {
            crate::desk::kept_call(
                &json!({"toolCallId": "t1", "title": "Bash", "kind": "execute", "status": status,
                    "rawInput": {"command": "hide letter send agent-7 --body hi"}}),
                1,
            )
        };
        assert!(runtime.test_seat_report(SeatReport::Call {
            tag: send.tag,
            call: call("in_progress"),
        }));
        assert!(!runtime.test_seat_report(SeatReport::Call {
            tag: send.tag + 1,
            call: call("completed"),
        }));
        let live_lines = |runtime: &Runtime| live(runtime).unwrap().lines.clone();
        let said = "two sessions in @mission(mission-63 결제 흐름 정리 (11-25)).".len();
        assert_eq!(
            *live_lines(&runtime),
            [crate::model::DeskTurnLine::Tool {
                at: said,
                call: call("in_progress")
            }]
        );
        assert!(runtime.test_seat_report(SeatReport::Call {
            tag: send.tag,
            call: call("completed"),
        }));
        assert!(!runtime.test_seat_report(SeatReport::Call {
            tag: send.tag,
            call: call("completed"),
        }));
        assert!(runtime.test_seat_report(SeatReport::Thought {
            tag: send.tag,
            text: "check ".into(),
        }));
        assert!(runtime.test_seat_report(SeatReport::Thought {
            tag: send.tag,
            text: "it".into(),
        }));
        assert!(runtime.test_seat_report(SeatReport::Text {
            tag: send.tag,
            text: "\n\nThe session id was `agent-56611`; send to it by name.".into(),
        }));
        let second = crate::desk::kept_call(
            &json!({"toolCallId": "t2", "title": "Bash", "kind": "execute", "status": "completed",
                "rawInput": {"command": "hide letter send agent-56611 --body hi"}}),
            2,
        );
        assert!(runtime.test_seat_report(SeatReport::Call {
            tag: send.tag,
            call: second.clone(),
        }));
        assert!(runtime.test_seat_report(SeatReport::Text {
            tag: send.tag,
            text: "\n\n편지를 보냈어요. @automation(85hleh 아침 이슈 정리)".into(),
        }));
        assert!(runtime.test_seat_report(SeatReport::Call {
            tag: send.tag,
            call: call("failed"),
        }));
        runtime.test_seat_report(SeatReport::TurnEnded {
            tag: send.tag,
            outcome: TurnOutcome::Done,
        });

        assert_eq!(
            runtime.desk.test_seat().host.state,
            Some(DeskHostState::Ready)
        );
        let items = items(&runtime);
        let Some(DeskItem::Reply {
            text,
            state: DeskReplyState::Done,
            thought_ms,
            lines,
            missions,
            automations,
            ..
        }) = items.last()
        else {
            panic!("no reply");
        };
        let automation = [crate::model::DeskAutomationMention {
            id: "85hleh".into(),
            name: "아침 이슈 정리".into(),
        }];
        // An automation the bot made is its chip too (PRD bot-automation B7).
        assert_eq!(automations, &automation);
        assert_eq!(text, "편지를 보냈어요. @automation(85hleh 아침 이슈 정리)");
        assert_eq!(
            missions,
            &[crate::model::DeskMissionMention {
                id: "mission-63".into(),
                title: "결제 흐름 정리 (11-25)".into(),
            }]
        );
        assert!(thought_ms.is_some());
        use crate::model::DeskTurnLine;
        let [
            DeskTurnLine::Tool {
                at: 0,
                call: opened,
            },
            DeskTurnLine::Tool { at: 0, call: first },
            DeskTurnLine::Thought {
                at: 0,
                text: thought,
            },
            DeskTurnLine::Tool {
                at: 0,
                call: interim,
            },
            DeskTurnLine::Tool { at: 0, call: last },
        ] = lines.as_slice()
        else {
            panic!("wrong activity order: {lines:?}");
        };
        assert_eq!(
            opened["content"]["text"],
            "two sessions in @mission(mission-63 결제 흐름 정리 (11-25))."
        );
        assert_eq!(first, &call("failed"));
        assert_eq!(thought, "check it");
        assert_eq!(interim["sessionUpdate"], "agent_message_chunk");
        assert_eq!(
            interim["content"]["text"],
            "The session id was `agent-56611`; send to it by name."
        );
        assert_eq!(last, &second);
        assert_eq!(text, "편지를 보냈어요. @automation(85hleh 아침 이슈 정리)");
        assert!(live(&runtime).is_none(), "no turn is written once it ended");
    }

    /// An agent that quotes a session's name, `@session(h1:p2 "note")`,
    /// gets a chip named `note`, and the reply Desk keeps writes the token
    /// the way the chip names it, so the chip stands where the words named it.
    #[test]
    fn a_quoted_session_name_in_a_reply_is_its_chip_s_name_without_the_quotes() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = runtime(root.path());
        event(&mut runtime, "desk_select", json!({"agent": "claude"}));
        say(&mut runtime, json!({"text": "who wrote it?"}));
        let send = sent(&received);
        opened(&mut runtime, AdapterId::CLAUDE);
        runtime.test_seat_report(SeatReport::Text {
            tag: send.tag,
            text: "@session(h1:p2 \"note-claude\") wrote it.".into(),
        });
        runtime.test_seat_report(SeatReport::TurnEnded {
            tag: send.tag,
            outcome: TurnOutcome::Done,
        });
        let items = items(&runtime);
        let Some(DeskItem::Reply { text, mentions, .. }) = items.last() else {
            panic!("no reply");
        };
        let names: Vec<_> = mentions
            .iter()
            .map(|chip| (chip.pane_id.as_str(), chip.name.as_str()))
            .collect();
        assert_eq!(names, [("h1:p2", "note-claude")]);
        assert_eq!(text, "@session(h1:p2 note-claude) wrote it.");
    }

    /// A bot box marks what the agent runs by default even after another is
    /// picked, so its lists carry what the CLI says of it.
    #[test]
    fn a_bot_s_models_say_which_one_the_cli_runs_by_default_and_at_what_effort() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = runtime(root.path());
        event(&mut runtime, "desk_select", json!({"agent": "claude"}));
        say(&mut runtime, json!({"text": "hello"}));
        sent(&received);
        let choice = |config: &str, values: &[&str]| Choice {
            config_id: config.into(),
            current: None,
            values: values
                .iter()
                .map(|one| ((*one).into(), (*one).into()))
                .collect(),
        };
        runtime.learn_choices(
            AdapterId::CLAUDE,
            None,
            &Choices {
                model: Some(choice("model", &["opus", "sonnet"])),
                effort: Some(choice("effort", &["high", "xhigh"])),
            },
            true,
        );
        let mut said = read(&[("claude-code", "ready", true)]);
        let row = said
            .providers
            .iter_mut()
            .find(|row| row.agent == "claude-code")
            .unwrap();
        row.models = vec!["opus".into(), "sonnet".into()];
        row.cli_default_model = Some("opus".into());
        row.model_efforts = BTreeMap::from([(
            "opus".to_owned(),
            crate::model::BackgroundAiModelEfforts {
                default: Some("xhigh".into()),
                takes: None,
            },
        )]);
        runtime.ingest_background_ai(said);
        let desk = runtime.snapshot.desk.as_ref().unwrap();
        let claude = desk
            .agents
            .iter()
            .find(|agent| agent.id == AdapterId::CLAUDE)
            .unwrap();
        let models: Vec<_> = claude
            .models
            .iter()
            .map(|one| {
                (
                    one.id.as_str(),
                    one.cli_default,
                    one.default_effort.as_deref(),
                )
            })
            .collect();
        assert_eq!(
            models,
            [("opus", true, Some("xhigh")), ("sonnet", false, None)]
        );
    }

    #[test]
    fn the_bar_lists_every_agent_switched_on_and_hide_ai_never_reads_one_signed_out() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, _received) = runtime(root.path());
        // Switched off in Settings › Agents: Grok is left out.
        kit_on(
            &mut runtime,
            &["claude-code", "codex", "pi", "omp", "antigravity"],
        );
        runtime.ingest_background_ai(read(&[
            ("claude-code", "ready", true),
            ("codex", "ready", true),
            ("antigravity", "needs_login", true),
            ("omp", "ready", false),
        ]));
        let desk = runtime.snapshot.desk.as_ref().unwrap();
        let bar: Vec<(&str, &str, Option<bool>)> = desk
            .agents
            .iter()
            .map(|agent| (agent.id.as_str(), agent.label.as_str(), agent.signed_in))
            .collect();
        assert_eq!(
            bar,
            [
                // A sign-in Hide AI checked releases that account's holds.
                ("claude", "Claude Code", Some(true)),
                ("codex", "Codex", Some(true)),
                // Hide AI reading it signed out is not its refusal.
                ("agy", "Antigravity", None),
                ("pi", "Pi", None),
                ("omp", "omp", None),
                // Those a built-in definition file adds, their programs in
                // place: after the catalog's.
                ("hermes", "Hermes", None),
                ("opencode", "OpenCode", None),
            ]
        );
        // An adapter in place is not a sign-in: Pi is ready.
        let pi = desk
            .agents
            .iter()
            .find(|agent| agent.id == AdapterId::PI)
            .unwrap();
        assert_eq!((pi.state, pi.signed_in), (DeskAgentState::Ready, None));
        assert!(!event(
            &mut runtime,
            "desk_select",
            json!({"agent": "grok"})
        ));
    }

    #[test]
    fn replies_wait_while_the_agent_is_off_and_leave_once_when_it_returns() {
        for missing in [false, true] {
            let root = tempfile::tempdir().unwrap();
            let (mut runtime, received) = runtime(root.path());
            event(&mut runtime, "desk_select", json!({"agent":"pi"}));
            assert!(say(&mut runtime, json!({"text":"first"})));
            let first = sent(&received);
            opened(&mut runtime, AdapterId::PI);
            runtime.test_seat_report(SeatReport::TurnEnded {
                tag: first.tag,
                outcome: TurnOutcome::Done,
            });
            if missing {
                runtime.desk_report(Report::Availability(vec![(
                    AdapterId::PI,
                    DeskAgentState::CliMissing,
                    Some("pi".into()),
                )]));
            } else {
                kit_on(&mut runtime, &["claude-code"]);
            }
            for _ in 0..2 {
                assert!(say(&mut runtime, json!({"text":"held","intent":"once"})));
            }
            assert_eq!(page(&runtime).queued.len(), 1);
            let asks = &runtime.snapshot.desk_threads.as_ref().unwrap().asks;
            assert_eq!(asks.len(), 1);
            assert_eq!(asks[0].thread, first.thread);
            let previous = asks[0].id.clone();
            assert!(
                received
                    .try_iter()
                    .all(|order| !matches!(order, Order::Seat(_, SeatOrder::Send(_))))
            );
            if missing {
                runtime.desk_report(Report::Availability(vec![(
                    AdapterId::PI,
                    DeskAgentState::Ready,
                    Some("pi".into()),
                )]));
            } else {
                kit_on(&mut runtime, &["claude-code", "pi"]);
            }
            let resumed = sent(&received);
            assert_eq!(
                (resumed.adapter, resumed.text.as_str()),
                (AdapterId::PI, "held")
            );
            assert!(page(&runtime).queued.is_empty());
            assert!(
                runtime
                    .snapshot
                    .desk_threads
                    .as_ref()
                    .unwrap()
                    .asks
                    .is_empty()
            );
            runtime.test_seat_report(SeatReport::TurnEnded {
                tag: resumed.tag,
                outcome: TurnOutcome::Done,
            });
            kit_on(&mut runtime, &["claude-code"]);
            assert!(say(&mut runtime, json!({"text":"later","intent":"later"})));
            let calls = &runtime.snapshot.desk_threads.as_ref().unwrap().asks;
            assert_eq!(calls.len(), 1);
            assert_ne!(calls[0].id, previous);
        }
    }

    #[test]
    fn the_chosen_agent_switched_off_stays_named_and_is_not_sent_to() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = runtime(root.path());
        no_added_program(&mut runtime);
        event(&mut runtime, "desk_select", json!({"agent": "pi"}));
        kit_on(&mut runtime, &["claude-code"]);
        let desk = runtime.snapshot.desk.as_ref().unwrap();
        let shown: Vec<(&str, DeskAgentState)> = desk
            .agents
            .iter()
            .map(|agent| (agent.id.as_str(), agent.state))
            .collect();
        assert_eq!(
            shown,
            [
                ("claude", DeskAgentState::Ready),
                ("pi", DeskAgentState::Off)
            ]
        );
        assert!(!say(&mut runtime, json!({"text": "hi"})));
        assert!(
            received
                .try_iter()
                .all(|order| !matches!(order, Order::Seat(_, SeatOrder::Send(_))))
        );
    }

    #[test]
    fn choosing_an_agent_installs_nothing_and_desk_turned_on_looks_at_every_agent() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = runtime(root.path());
        event(&mut runtime, "desk_select", json!({"agent": "codex"}));
        runtime
            .desk_bot_edit(serde_json::from_value(json!({"id": "hide", "agent": "codex"})).unwrap())
            .unwrap();
        assert_eq!(runtime.desk.stored.selection.agent, Some(AdapterId::CODEX));
        // The default agent is the default bot's own, chosen in its ⚙; its
        // copy in `desk.json` is the bot files worker's (B8).
        assert_eq!(runtime.desk_bot_own("hide").agent, Some(AdapterId::CODEX));
        assert!(
            received
                .try_iter()
                .all(|order| !matches!(order, Order::Install { .. })),
            "an agent is not installed when chosen (D-80)"
        );
        event(&mut runtime, "desk_settings_set", json!({"enabled": false}));
        event(&mut runtime, "desk_settings_set", json!({"enabled": true}));
        assert!(
            received
                .try_iter()
                .any(|order| matches!(order, Order::Check { .. }))
        );
        // `다시 받기` installs the one agent, as the operator's own ask.
        event(&mut runtime, "desk_install", json!({"agent": "codex"}));
        assert!(received.try_iter().any(|order| matches!(
            order,
            Order::Install {
                adapter: AdapterId::CODEX,
                asked: true
            }
        )));
    }

    /// letter-58854, PRD external-connections B44: switching Hide Bot on
    /// reads ahead no agent's commands, so it starts none; an agent a
    /// thread runs, or whose `/` menu the operator opened, is read.
    #[test]
    fn hide_bot_reads_ahead_only_the_agents_it_has_used() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = runtime(root.path());
        let read = |received: &Receiver<Order>| -> Vec<BTreeSet<AdapterId>> {
            received
                .try_iter()
                .filter_map(|order| match order {
                    Order::Check { on, .. } | Order::Lists { on, .. } => {
                        Some(on.into_iter().collect())
                    }
                    _ => None,
                })
                .collect()
        };
        event(&mut runtime, "desk_settings_set", json!({"enabled": false}));
        while received.try_recv().is_ok() {}
        event(&mut runtime, "desk_settings_set", json!({"enabled": true}));
        assert_eq!(read(&received), [BTreeSet::new()]);

        event(&mut runtime, "desk_select", json!({"agent": "claude"}));
        assert!(say(&mut runtime, json!({"text": "hello"})));
        event(&mut runtime, "desk_commands_check", json!({"agent": "omp"}));
        assert_eq!(
            read(&received),
            [BTreeSet::from([AdapterId::CLAUDE, AdapterId::OMP])]
        );
        // The menu opened again asks the reader alone.
        event(&mut runtime, "desk_commands_check", json!({"agent": "omp"}));
        assert!(read(&received).is_empty());
        // A later look reads the same.
        let Order::Check { on, .. } = runtime.desk_check(false) else {
            panic!("a look");
        };
        assert_eq!(
            on.into_iter().collect::<BTreeSet<_>>(),
            BTreeSet::from([AdapterId::CLAUDE, AdapterId::OMP])
        );
    }

    /// PRD external-connections B44: the first message to an agent whose
    /// adapter is not in place fetches it and says so in its thread; a
    /// failed fetch says why there and keeps the message, which goes once
    /// `다시 받기` puts the adapter in place.
    #[test]
    fn the_first_message_to_an_agent_fetches_its_adapter_and_goes_once_it_is_in_place() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = runtime(root.path());
        runtime.desk_report(Report::Availability(vec![(
            AdapterId::CODEX,
            DeskAgentState::NotFetched,
            None,
        )]));
        event(&mut runtime, "desk_select", json!({"agent": "codex"}));
        while received.try_recv().is_ok() {}
        let last_notice = |runtime: &Runtime| match runtime.desk.test_items().last() {
            Some(DeskItem::Notice { notice, detail, .. }) => Some((*notice, detail.clone())),
            _ => None,
        };
        let waiting =
            |runtime: &Runtime| runtime.desk.threads.body(1).map(|body| body.queued.len());

        // A window's box asks first, before it stages its files: the agent
        // without its adapter takes the message, and the check fetches
        // nothing.
        assert!(say(&mut runtime, json!({"text": "hello", "check": true})));
        assert!(received.try_recv().is_err(), "a check changes nothing");
        assert!(say(&mut runtime, json!({"text": "hello"})));
        let orders: Vec<_> = received.try_iter().collect();
        assert!(orders.iter().any(|order| matches!(
            order,
            Order::Install {
                adapter: AdapterId::CODEX,
                ..
            }
        )));
        assert!(
            !orders
                .iter()
                .any(|order| matches!(order, Order::Seat(_, SeatOrder::Send(_))))
        );
        assert_eq!(last_notice(&runtime), Some((DeskNotice::Preparing, None)));
        assert_eq!(waiting(&runtime), Some(1));

        runtime.desk_report(Report::Availability(vec![(
            AdapterId::CODEX,
            DeskAgentState::NodeMissing,
            Some("v18.0.0".into()),
        )]));
        assert_eq!(
            last_notice(&runtime),
            Some((DeskNotice::InstallFailed, Some("v18.0.0".into())))
        );
        assert_eq!(waiting(&runtime), Some(1), "the message stays");

        event(&mut runtime, "desk_install", json!({"agent": "codex"}));
        assert!(received.try_iter().any(|order| matches!(
            order,
            Order::Install {
                adapter: AdapterId::CODEX,
                asked: true
            }
        )));
        runtime.desk_report(Report::Availability(vec![(
            AdapterId::CODEX,
            DeskAgentState::Ready,
            None,
        )]));
        assert_eq!(sent(&received).text, "hello");
    }

    /// A message that waited before the look found its agent's adapter not
    /// in place (one placed while the agents were still read, or kept in its
    /// line through an update that pins another lock) has it fetched, with no
    /// new message; an agent nothing waits for is not fetched, and a failed
    /// fetch is not tried again by itself.
    #[test]
    fn a_message_already_waiting_fetches_the_adapter_a_look_finds_missing() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = runtime(root.path());
        let look = |runtime: &mut Runtime, agent, state| {
            runtime.desk_report(Report::Availability(vec![(agent, state, None)]));
        };
        let fetched = || {
            received
                .try_iter()
                .filter_map(|order| match order {
                    Order::Install { adapter, .. } => Some(adapter),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        look(&mut runtime, AdapterId::CODEX, DeskAgentState::Preparing);
        event(&mut runtime, "desk_select", json!({"agent": "codex"}));
        assert!(say(&mut runtime, json!({"text": "hello"})));
        assert_eq!(fetched(), []);

        look(&mut runtime, AdapterId::PI, DeskAgentState::NotFetched);
        assert_eq!(fetched(), []);
        look(&mut runtime, AdapterId::CODEX, DeskAgentState::NotFetched);
        assert_eq!(fetched(), [AdapterId::CODEX]);
        look(
            &mut runtime,
            AdapterId::CODEX,
            DeskAgentState::InstallFailed,
        );
        assert_eq!(fetched(), []);

        look(&mut runtime, AdapterId::CODEX, DeskAgentState::Ready);
        assert_eq!(sent(&received).text, "hello");
    }

    #[test]
    fn an_adapters_fetch_shows_in_the_bar_and_the_operators_retry_in_its_thread() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, _received) = runtime(root.path());
        let before = runtime.desk.test_items().len();
        runtime.desk_report(Report::Installing {
            adapter: AdapterId::CODEX,
            asked: false,
        });
        assert_eq!(runtime.desk.test_items().len(), before);
        assert_eq!(
            runtime.desk.agents[&AdapterId::CODEX].0,
            DeskAgentState::Preparing
        );
        // A `다시 받기` is answered in the thread that runs the agent.
        event(&mut runtime, "desk_select", json!({"agent": "pi"}));
        say(&mut runtime, json!({"text": "hello"}));
        runtime.desk_report(Report::Installing {
            adapter: AdapterId::PI,
            asked: true,
        });
        assert!(matches!(
            runtime.desk.test_items().last(),
            Some(DeskItem::Notice {
                notice: DeskNotice::Preparing,
                ..
            })
        ));
    }

    #[test]
    fn a_message_codex_could_not_take_for_its_sign_in_points_at_the_operator_s_own_codex_login() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = runtime(root.path());
        event(&mut runtime, "desk_select", json!({"agent": "codex"}));
        assert!(say(&mut runtime, json!({"text": "what runs now"})));
        let send = sent(&received);
        runtime.test_seat_report(SeatReport::OpenFailed {
            adapter: AdapterId::CODEX,
            error: OpenError::Login,
            turn: send.tag,
        });
        let conversation = runtime.desk.test_items();
        assert!(
            !conversation
                .iter()
                .any(|item| matches!(item, DeskItem::User { .. })),
            "{conversation:?}"
        );
        assert!(conversation.iter().any(|item| matches!(
            item,
            DeskItem::Notice { notice: DeskNotice::LoginNeeded, detail: Some(command), .. }
                if command == "codex login"
        )));
        // The bar's word stays Settings' read; the agent is still ready.
        assert_eq!(
            runtime.desk.agents[&AdapterId::CODEX].0,
            DeskAgentState::Ready
        );
    }

    /// A turn the agent ended with an error shows the agent's own reason
    /// beside `답을 끝내지 못했어요`, and one with nothing to act on shows
    /// none.
    #[test]
    fn a_failed_turn_shows_the_agent_s_own_reason_when_it_gave_one() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = runtime(root.path());
        event(&mut runtime, "desk_select", json!({"agent": "pi"}));
        for (text, reason) in [
            ("first", Some("Model not found: bai/gone".to_owned())),
            ("second", None),
        ] {
            assert!(say(&mut runtime, json!({"text": text})));
            let send = sent(&received);
            opened(&mut runtime, AdapterId::PI);
            runtime.test_seat_report(SeatReport::TurnEnded {
                tag: send.tag,
                outcome: TurnOutcome::Failed(reason.clone()),
            });
            let items = items(&runtime);
            let Some(DeskItem::Notice {
                notice: DeskNotice::TurnFailed,
                detail,
                ..
            }) = items.last()
            else {
                panic!("no failed-turn notice: {items:?}");
            };
            assert_eq!(detail, &reason);
        }
    }

    /// An agent that refuses a turn for its sign-in (a provider with no key)
    /// ends the process with the turn: the message goes back to the input
    /// and the sign-in line shows, as when the session's open is refused,
    /// and the next message starts a process that reads the sign-in again.
    #[test]
    fn a_turn_refused_for_the_sign_in_points_at_the_agent_s_login_and_starts_afresh() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = runtime(root.path());
        event(&mut runtime, "desk_select", json!({"agent": "codex"}));
        assert!(say(&mut runtime, json!({"text": "hello"})));
        let send = sent(&received);
        opened(&mut runtime, AdapterId::CODEX);
        // What the worker reports for the refusal, in its order.
        runtime.test_seat_report(SeatReport::OpenFailed {
            adapter: AdapterId::CODEX,
            error: OpenError::Login,
            turn: send.tag,
        });
        runtime.test_seat_report(SeatReport::Ended {
            grant: runtime.desk.test_seat().grant.expect("an open process"),
            cause: EndCause::Asked,
            detail: None,
            turn: None,
        });

        let items = items(&runtime);
        assert!(
            !items
                .iter()
                .any(|item| matches!(item, DeskItem::User { .. })),
            "{items:?}"
        );
        assert!(
            items.iter().any(|item| matches!(item,
                DeskItem::Notice { notice: DeskNotice::LoginNeeded, detail: Some(command), .. }
                    if command == "codex login")),
            "{items:?}"
        );
        assert!(
            !items.iter().any(|item| matches!(
                item,
                DeskItem::Notice {
                    notice: DeskNotice::TurnFailed | DeskNotice::HostStopped,
                    ..
                }
            )),
            "{items:?}"
        );
        assert_eq!(
            runtime.desk.test_seat().host.state,
            Some(DeskHostState::Idle)
        );
        assert!(say(&mut runtime, json!({"text": "hello"})));
        assert!(
            received
                .try_iter()
                .all(|order| !matches!(order, Order::Seat(_, SeatOrder::Send(_))))
        );
        assert!(event(&mut runtime, "desk_restart", json!({"thread": 1})));
        assert_eq!(sent(&received).text, "hello");
    }

    /// A start Desk refused for a reason the operator can fix shows that
    /// reason, where any other failed start only reads as stopped.
    #[test]
    fn a_refused_start_says_why_above_its_restart() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = runtime(root.path());
        event(&mut runtime, "desk_select", json!({"agent": "claude"}));
        assert!(say(&mut runtime, json!({"text": "hello"})));
        let send = sent(&received);
        runtime.test_seat_report(SeatReport::OpenFailed {
            adapter: AdapterId::CLAUDE,
            error: OpenError::Refused("installed in a way Hide Bot cannot start".into()),
            turn: send.tag,
        });

        let shown: Vec<(DeskNotice, Option<String>)> = items(&runtime)
            .into_iter()
            .filter_map(|item| match item {
                DeskItem::Notice { notice, detail, .. } => Some((notice, detail)),
                _ => None,
            })
            .collect();
        let why = Some("installed in a way Hide Bot cannot start".to_owned());
        assert_eq!(
            shown,
            [
                (DeskNotice::TurnFailed, why.clone()),
                (DeskNotice::HostStopped, why),
            ]
        );
    }

    /// A file dropped into Desk's composer (PRD desk-2-ui B41): the agent
    /// gets its staged path quoted before the words, as a file dragged onto
    /// a terminal is typed, the bubble keeps the file's name and size and
    /// not the path in its words, and `다시 시도` sends the same files again.
    #[test]
    fn files_sent_to_desk_reach_the_agent_as_quoted_paths_and_stay_on_the_bubble() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = runtime(root.path());
        event(&mut runtime, "desk_select", json!({"agent": "claude"}));
        // A prompt, not a shell line: a path reads as the system spells it, `$` and all.
        let shot = root.path().join("desk-attachments").join("a $b.png");
        let log = root.path().join("desk-attachments").join("install.log");
        let quoted = |path: &std::path::Path| format!("\"{}\"", path.display());
        let files = json!([
            {"name": "a $b.png", "bytes": 2048, "path": shot.display().to_string()},
            {"name": "install.log", "bytes": 84, "path": log.display().to_string()},
        ]);
        assert!(say(
            &mut runtime,
            json!({"text": "  why does it drop?  ", "files": files})
        ));
        let send = sent(&received);
        assert_eq!(
            send.text,
            format!("{} {} why does it drop?", quoted(&shot), quoted(&log))
        );
        assert_eq!(
            send.files,
            [shot.display().to_string(), log.display().to_string()]
        );
        let bubble = items(&runtime)
            .into_iter()
            .find_map(|item| match item {
                DeskItem::User {
                    id,
                    text,
                    attachments,
                    ..
                } => Some((id, text, attachments)),
                _ => None,
            })
            .expect("the operator's message");
        assert_eq!(bubble.1, "why does it drop?");
        assert_eq!(
            bubble
                .2
                .iter()
                .map(|file| (file.name.as_str(), file.bytes))
                .collect::<Vec<_>>(),
            [("a $b.png", 2048), ("install.log", 84)]
        );

        runtime.test_seat_report(SeatReport::TurnEnded {
            tag: send.tag,
            outcome: TurnOutcome::Cancelled,
        });
        assert!(say(
            &mut runtime,
            json!({"text": "why does it drop?", "again": bubble.0})
        ));
        assert_eq!(
            sent(&received).text,
            format!("{} {} why does it drop?", quoted(&shot), quoted(&log))
        );
    }

    /// The files of a message, as the line keeps them.
    fn queued_files(runtime: &Runtime) -> Vec<(String, Vec<String>)> {
        page(runtime)
            .queued
            .iter()
            .map(|waiting| {
                (
                    waiting.message.text.clone(),
                    waiting
                        .message
                        .attachments
                        .iter()
                        .map(|file| file.path.clone())
                        .collect(),
                )
            })
            .collect()
    }

    fn held(runtime: &Runtime) -> bool {
        page(runtime).queued_held
    }

    /// A message whose file is gone was never asked of the agent, and asking
    /// again would meet the same gone file: it stays in the conversation
    /// with a line under it that it was not sent, never goes again, and the
    /// message waiting behind it goes; nothing returns to the composer.
    #[test]
    fn a_message_whose_file_is_gone_stays_unsent_in_the_conversation_and_the_line_goes_on() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = runtime(root.path());
        event(&mut runtime, "desk_select", json!({"agent": "claude"}));
        let gone = root.path().join("desk-attachments").join("shot.png");
        assert!(say(
            &mut runtime,
            json!({"text": "look", "files": [{"name": "shot.png", "bytes": 3, "path": gone.display().to_string()}]})
        ));
        let send = sent(&received);
        assert!(say(&mut runtime, json!({"text": "next"})));
        // The worker finds the file gone and asks no agent.
        runtime.test_seat_report(SeatReport::AttachmentsGone { tag: send.tag });
        runtime.test_seat_report(SeatReport::TurnEnded {
            tag: send.tag,
            outcome: TurnOutcome::Cancelled,
        });
        let shown = items(&runtime);
        let message = shown
            .iter()
            .position(|item| matches!(item, DeskItem::User { text, attachments, .. } if text == "look" && attachments.len() == 1))
            .expect("the message stays in the conversation with its file");
        assert!(
            shown[message..].iter().any(|item| matches!(
                item,
                DeskItem::Notice {
                    notice: DeskNotice::AttachmentsGone,
                    ..
                }
            )),
            "{shown:?}"
        );
        assert!(!held(&runtime));
        // The next waiting message went; the gone one is not in the line.
        assert_eq!(sent(&received).text, "next");
        assert!(queued_files(&runtime).is_empty());
        no_send(&received);
    }

    /// letter-47579: a message with a file sent while Desk answers waits in
    /// line with its file, and when the turn before it ends the agent gets
    /// the file's path before its words. Until then the files of the turn
    /// and of the line are the ones Desk's folder must keep.
    #[test]
    fn a_message_with_a_file_sent_while_desk_answers_reaches_the_agent_from_the_line_with_its_path()
    {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = runtime(root.path());
        event(&mut runtime, "desk_select", json!({"agent": "claude"}));
        let first = root.path().join("desk-attachments").join("first.png");
        assert!(say(
            &mut runtime,
            json!({"text": "one", "files": [{"name": "first.png", "bytes": 5, "path": first.display().to_string()}]})
        ));
        let one = sent(&received);
        opened(&mut runtime, AdapterId::CLAUDE);
        let log = root.path().join("desk-attachments").join("install.log");
        assert!(say(
            &mut runtime,
            json!({"text": "and this", "files": [{"name": "install.log", "bytes": 84, "path": log.display().to_string()}]})
        ));
        no_send(&received);
        assert_eq!(
            queued_files(&runtime),
            [("and this".to_owned(), vec![log.display().to_string()])]
        );
        let mut in_use = runtime.desk_files_in_use();
        in_use.sort();
        assert_eq!(
            in_use,
            [first.display().to_string(), log.display().to_string()]
        );

        runtime.test_seat_report(SeatReport::TurnEnded {
            tag: one.tag,
            outcome: TurnOutcome::Done,
        });
        assert_eq!(runtime.desk_files_in_use(), [log.display().to_string()]);
        let two = sent(&received);
        assert_eq!(two.text, format!("\"{}\" and this", log.display()));
        assert_eq!(two.files, [log.display().to_string()]);
        assert!(items(&runtime).iter().any(|item| matches!(
            item,
            DeskItem::User { text, attachments, .. }
                if text == "and this" && attachments.len() == 1
        )));
    }

    /// letter-47579: a message with a file the agent never took (its
    /// sign-in) comes back first in line with its file and holds the line;
    /// the next send lets it go first, the file's path with it.
    #[test]
    fn a_refused_message_comes_back_first_in_line_with_its_file() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = runtime(root.path());
        event(&mut runtime, "desk_select", json!({"agent": "claude"}));
        let shot = root.path().join("desk-attachments").join("shot.png");
        assert!(say(
            &mut runtime,
            json!({"text": "look", "files": [{"name": "shot.png", "bytes": 3, "path": shot.display().to_string()}]})
        ));
        let look = sent(&received);
        runtime.test_seat_report(SeatReport::OpenFailed {
            adapter: AdapterId::CLAUDE,
            error: OpenError::Login,
            turn: look.tag,
        });
        assert!(
            !items(&runtime)
                .iter()
                .any(|item| matches!(item, DeskItem::User { .. })),
            "the message left the conversation"
        );
        // It is the thread's first post, so it waits as the page's head
        // with its file, never in the line a window draws.
        assert!(queued_files(&runtime).is_empty());
        let head = page(&runtime).head;
        assert_eq!(head.text, "look");
        assert_eq!(head.attachments[0].path, shot.display().to_string());
        assert!(held(&runtime));
        no_send(&received);

        assert!(say(&mut runtime, json!({"text": "signed in"})));
        assert!(
            received
                .try_iter()
                .all(|order| !matches!(order, Order::Seat(_, SeatOrder::Send(_))))
        );
        assert!(event(&mut runtime, "desk_restart", json!({"thread": 1})));
        let again = sent(&received);
        assert_eq!(again.text, format!("\"{}\" look", shot.display()));
        assert_eq!(again.files, [shot.display().to_string()]);
        assert_eq!(
            queued_files(&runtime),
            [("signed in".to_owned(), Vec::new())]
        );
    }

    /// Files alone are a message; nothing at all is not.
    #[test]
    fn a_message_of_files_alone_is_sent_and_an_empty_one_is_not() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = runtime(root.path());
        event(&mut runtime, "desk_select", json!({"agent": "claude"}));
        assert!(!say(&mut runtime, json!({"text": "  "})));
        let shot = root.path().join("shot.png");
        assert!(say(
            &mut runtime,
            json!({"text": "", "files": [{"name": "shot.png", "bytes": 1, "path": shot.display().to_string()}]})
        ));
        assert!(sent(&received).text.ends_with("shot.png\" "));
    }

    fn queued(runtime: &Runtime) -> Vec<(u64, String)> {
        page(runtime)
            .queued
            .iter()
            .map(|waiting| (waiting.message.id, waiting.message.text.clone()))
            .collect()
    }

    fn paused(runtime: &Runtime) -> bool {
        page(runtime).queued_paused
    }

    fn no_send(received: &Receiver<Order>) {
        assert!(
            !received
                .try_iter()
                .any(|order| matches!(order, Order::Seat(_, SeatOrder::Send(_)))),
            "a message went"
        );
    }

    /// letter-47148: a message sent while a reply is being written waits in
    /// line, shown apart from the conversation; ✕ takes one out, each goes,
    /// in order, when the turn before it ends, ■ pauses the line until
    /// `보내기` or `▶ 이어 보내기`; past eight the next is refused and the
    /// composer keeps it.
    #[test]
    fn a_message_sent_during_a_reply_waits_and_goes_when_the_turn_before_it_ends() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = runtime(root.path());
        event(&mut runtime, "desk_select", json!({"agent": "codex"}));
        assert!(say(&mut runtime, json!({"text": "one"})));
        let one = sent(&received);
        opened(&mut runtime, AdapterId::CODEX);
        for text in ["two", "three", "four"] {
            assert!(say(&mut runtime, json!({"text": text})));
        }
        no_send(&received);
        let waiting = queued(&runtime);
        assert_eq!(
            waiting
                .iter()
                .map(|(_, text)| text.as_str())
                .collect::<Vec<_>>(),
            ["two", "three", "four"]
        );
        assert!(
            !items(&runtime)
                .iter()
                .any(|item| matches!(item, DeskItem::User { text, .. } if text != "one"))
        );
        assert!(event(
            &mut runtime,
            "desk_queued_remove",
            json!({"id": waiting[1].0})
        ));

        // ■ stops the turn and pauses the line behind it (PRD desk-queue
        // D-10, B31): nothing goes when the stopped turn ends.
        stop(&mut runtime, None);
        runtime.test_seat_report(SeatReport::TurnEnded {
            tag: one.tag,
            outcome: TurnOutcome::Cancelled,
        });
        no_send(&received);
        assert!(paused(&runtime));

        // `보내기` sends that one message alone; the rest stay paused (B16),
        // and it is refused while that turn is under way.
        assert!(event(
            &mut runtime,
            "desk_queued_send",
            json!({"id": waiting[2].0})
        ));
        let four = sent(&received);
        assert_eq!(four.text, "four");
        assert!(!event(
            &mut runtime,
            "desk_queued_send",
            json!({"id": waiting[0].0})
        ));
        runtime.test_seat_report(SeatReport::TurnEnded {
            tag: four.tag,
            outcome: TurnOutcome::Done,
        });
        no_send(&received);
        assert_eq!(queued(&runtime), [waiting[0].clone()]);
        assert!(paused(&runtime));

        // `모두 지우기` empties the line; `되돌리기` brings it back paused (B17).
        assert!(event(&mut runtime, "desk_queued_clear", json!({})));
        assert!(queued(&runtime).is_empty());
        assert!(event(&mut runtime, "desk_queued_restore", json!({})));
        assert_eq!(queued(&runtime), [waiting[0].clone()]);
        assert!(paused(&runtime));
        no_send(&received);

        // `▶ 이어 보내기` lets the line go again.
        assert!(event(&mut runtime, "desk_queued_resume", json!({})));
        assert_eq!(sent(&received).text, "two");
        assert!(queued(&runtime).is_empty());

        // While "two" is being answered, the line fills to its cap.
        for index in 0..DESK_QUEUED_MAX {
            assert!(say(&mut runtime, json!({"text": format!("more {index}")})));
        }
        assert!(!say(&mut runtime, json!({"text": "one too many"})));
        assert_eq!(queued(&runtime).len(), DESK_QUEUED_MAX);
    }

    /// PRD desk-queue B17: `되돌리기` while the line could not hold what was
    /// cleared moves nothing: it stays, the screen says the line is full,
    /// and it comes back once there is room.
    #[test]
    fn a_restore_desk_cannot_hold_keeps_what_was_cleared_until_there_is_room() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, _received, _) = talking(root.path());
        for index in 0..DESK_QUEUED_MAX {
            assert!(say(&mut runtime, json!({"text": format!("old {index}")})));
        }
        assert!(event(&mut runtime, "desk_queued_clear", json!({})));
        assert!(say(&mut runtime, json!({"text": "new"})));
        assert!(event(&mut runtime, "desk_queued_restore", json!({})));
        let cleared = |runtime: &Runtime| page(runtime).queued_cleared.clone();
        let refused = cleared(&runtime).unwrap();
        assert_eq!(
            (refused.count, refused.refused),
            (
                DESK_QUEUED_MAX,
                Some(crate::input_queue::QueueRefusal::QueueFull)
            )
        );
        assert_eq!(queued(&runtime).len(), 1);
        let new = queued(&runtime)[0].0;
        assert!(event(
            &mut runtime,
            "desk_queued_remove",
            json!({"id": new})
        ));
        assert!(event(&mut runtime, "desk_queued_restore", json!({})));
        assert_eq!(queued(&runtime).len(), DESK_QUEUED_MAX);
        assert_eq!(queued(&runtime)[0].1, "old 0");
        assert!(cleared(&runtime).is_none());
    }

    /// A queued message is kept with its thread, so after hided starts
    /// again it goes once its agent is ready; one the agent refused to start
    /// for its sign-in goes back first and holds the line until the
    /// operator sends again.
    #[test]
    fn a_queued_message_goes_once_the_agent_is_ready_and_waits_after_a_refused_start() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = runtime(root.path());
        event(&mut runtime, "desk_select", json!({"agent": "claude"}));
        let thread = runtime.test_thread();
        runtime
            .desk
            .threads
            .body_mut(thread)
            .unwrap()
            .queued
            .push(DeskQueuedMessage {
                id: 90,
                text: "kept".into(),
                at_ms: 0,
                mentions: Vec::new(),
                attachments: Vec::new(),
                once: false,
                to_agent: None,
                author: Default::default(),
                intent: None,
                hotkey: None,
                turn: None,
                spoken: false,
                call: None,
                placed: false,
                handing: false,
            });
        runtime.desk.threads.changed(thread);
        let ready = |runtime: &mut Runtime, state: DeskAgentState| {
            runtime.desk_report(Report::Availability(vec![(AdapterId::CLAUDE, state, None)]));
        };
        ready(&mut runtime, DeskAgentState::Preparing);
        no_send(&received);
        ready(&mut runtime, DeskAgentState::Ready);
        let kept = sent(&received);
        assert_eq!(kept.text, "kept");

        assert!(say(&mut runtime, json!({"text": "next"})));
        runtime.test_seat_report(SeatReport::OpenFailed {
            adapter: AdapterId::CLAUDE,
            error: OpenError::Login,
            turn: kept.tag,
        });
        no_send(&received);
        assert!(say(&mut runtime, json!({"text": "after sign-in"})));
        assert!(
            received
                .try_iter()
                .all(|order| !matches!(order, Order::Seat(_, SeatOrder::Send(_))))
        );
        assert!(event(&mut runtime, "desk_restart", json!({"thread": 1})));
        // The one the agent never took goes first, kept by the core.
        assert_eq!(sent(&received).text, "kept");
        assert_eq!(
            queued(&runtime)
                .into_iter()
                .map(|(_, text)| text)
                .collect::<Vec<_>>(),
            ["next", "after sign-in"]
        );
    }

    pub(super) fn sends(received: &Receiver<Order>) -> Vec<String> {
        received
            .try_iter()
            .filter_map(|order| match order {
                Order::Seat(_, SeatOrder::Send(send)) => Some(send.text),
                _ => None,
            })
            .collect()
    }

    /// S2: a process that ends under a turn ends that turn and wakes no
    /// queued message: a crash, or a cap crossed right after a turn (the
    /// worker measures before it tells the turn's end), leaves the line
    /// for `다시 시작`.
    #[test]
    fn a_process_that_ends_wakes_no_queued_message() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = runtime(root.path());
        event(&mut runtime, "desk_select", json!({"agent": "claude"}));
        say(&mut runtime, json!({"text": "one"}));
        let one = sent(&received);
        opened(&mut runtime, AdapterId::CLAUDE);
        say(&mut runtime, json!({"text": "two"}));
        // The cap: the turn's end and the process's in one report.
        runtime.test_seat_report(SeatReport::Ended {
            grant: runtime.desk.test_seat().grant.expect("an open process"),
            cause: EndCause::CapCrossed,
            detail: Some("the agent left 60 processes".into()),
            turn: Some(TurnEnd {
                tag: one.tag,
                outcome: TurnOutcome::Done,
            }),
        });
        assert_eq!(sends(&received), Vec::<String>::new());
        assert_eq!(queued(&runtime).len(), 1);

        assert!(event(&mut runtime, "desk_restart", json!({})));
        let two = sent(&received);
        assert_eq!(two.text, "two");
        opened(&mut runtime, AdapterId::CLAUDE);
        say(&mut runtime, json!({"text": "three"}));
        // A crash under the turn ends it as stopped and sends nothing.
        runtime.test_seat_report(SeatReport::Ended {
            grant: runtime.desk.test_seat().grant.expect("an open process"),
            cause: EndCause::Crashed,
            detail: Some("killed".into()),
            turn: Some(TurnEnd {
                tag: two.tag,
                outcome: TurnOutcome::Ended,
            }),
        });
        assert!(runtime.desk.test_seat().turn.is_none());
        assert_eq!(sends(&received), Vec::<String>::new());
    }

    /// S2: `다시 시작` while the process runs a turn sends the next queued
    /// message, and the old process's end, told after, does not close that
    /// new turn, whose answer then joins the conversation.
    #[test]
    fn the_old_process_s_end_leaves_the_turn_a_restart_started() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = runtime(root.path());
        event(&mut runtime, "desk_select", json!({"agent": "claude"}));
        say(&mut runtime, json!({"text": "one"}));
        let one = sent(&received);
        let first = opened(&mut runtime, AdapterId::CLAUDE);
        say(&mut runtime, json!({"text": "two"}));
        assert!(event(&mut runtime, "desk_restart", json!({})));
        let two = sent(&received);
        assert_eq!(two.text, "two");
        runtime.test_seat_report(SeatReport::Ended {
            grant: first,
            cause: EndCause::Asked,
            detail: None,
            turn: Some(TurnEnd {
                tag: one.tag,
                outcome: TurnOutcome::Ended,
            }),
        });
        assert_eq!(
            runtime.desk.test_seat().turn.as_ref().map(|turn| turn.tag),
            Some(two.tag)
        );
        opened(&mut runtime, AdapterId::CLAUDE);
        runtime.test_seat_report(SeatReport::Text {
            tag: two.tag,
            text: "응답: 둘".into(),
        });
        runtime.test_seat_report(SeatReport::TurnEnded {
            tag: two.tag,
            outcome: TurnOutcome::Done,
        });
        assert!(
            items(&runtime)
                .iter()
                .any(|item| matches!(item, DeskItem::Reply { text, .. } if text == "응답: 둘"))
        );
    }

    /// S3: a message the agent never took goes back first in line, out of
    /// the conversation, and goes again once the operator sends; one taken
    /// from the line after hided started again is kept the same way.
    #[test]
    fn a_message_the_agent_never_took_goes_back_first_in_line() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = runtime(root.path());
        event(&mut runtime, "desk_select", json!({"agent": "codex"}));
        say(&mut runtime, json!({"text": "A"}));
        let a = sent(&received);
        say(&mut runtime, json!({"text": "B"}));
        runtime.test_seat_report(SeatReport::OpenFailed {
            adapter: AdapterId::CODEX,
            error: OpenError::Login,
            turn: a.tag,
        });
        let texts = |runtime: &Runtime| {
            queued(runtime)
                .into_iter()
                .map(|(_, text)| text)
                .collect::<Vec<_>>()
        };
        // `A`, the first post, waits as the page's head, ahead of the line.
        assert_eq!(page(&runtime).head.text, "A");
        assert_eq!(texts(&runtime), ["B"]);
        assert!(
            !items(&runtime)
                .iter()
                .any(|item| matches!(item, DeskItem::User { .. }))
        );
        assert_eq!(sends(&received), Vec::<String>::new());
        say(&mut runtime, json!({"text": "C"}));
        assert!(
            received
                .try_iter()
                .all(|order| !matches!(order, Order::Seat(_, SeatOrder::Send(_))))
        );
        assert!(event(&mut runtime, "desk_restart", json!({"thread": 1})));
        let again = sent(&received);
        assert_eq!(again.text, "A");
        // The process does not open again: back as the head, ahead of B and C.
        runtime.test_seat_report(SeatReport::OpenFailed {
            adapter: AdapterId::CODEX,
            error: OpenError::Failed("the process did not start".into()),
            turn: again.tag,
        });
        assert_eq!(texts(&runtime), ["B", "C"]);
    }

    /// letter-47232: a login file can outlive its sign-in, so Hide AI's
    /// read says signed in while the agent refuses Desk for its sign-in.
    /// Once it refused, the bar says what the refusal said, `로그인 필요`,
    /// until a message turn of that agent is answered: a session that opens
    /// proves nothing, since Claude's adapter opens one signed out.
    #[test]
    fn a_sign_in_hold_keeps_replies_until_the_account_reports_a_checked_login() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = runtime(root.path());
        runtime.ingest_background_ai(read(&[("codex", "ready", true)]));
        let word = |runtime: &Runtime| {
            runtime
                .snapshot
                .desk
                .as_ref()
                .unwrap()
                .agents
                .iter()
                .find(|agent| agent.id == AdapterId::CODEX)
                .and_then(|agent| agent.signed_in)
        };
        assert_eq!(word(&runtime), Some(true));
        event(&mut runtime, "desk_select", json!({"agent": "codex"}));
        say(&mut runtime, json!({"text": "hi"}));
        let first = sent(&received);
        runtime.test_seat_report(SeatReport::OpenFailed {
            adapter: AdapterId::CODEX,
            error: OpenError::Login,
            turn: first.tag,
        });
        assert_eq!(word(&runtime), Some(false));
        assert!(say(&mut runtime, json!({"text": "after codex login"})));
        runtime.ingest_background_ai(read(&[("codex", "needs_login", true)]));
        runtime.ingest_background_ai(read(&[("codex", "ready", false)]));
        assert_eq!(word(&runtime), Some(false));
        assert!(
            received
                .try_iter()
                .all(|order| !matches!(order, Order::Seat(_, SeatOrder::Send(_))))
        );
        runtime.ingest_background_ai(read(&[("codex", "ready", true)]));
        let second = sent(&received);
        assert_eq!(second.text, "hi");
        opened(&mut runtime, AdapterId::CODEX);
        assert_eq!(word(&runtime), Some(true));
        runtime.test_seat_report(SeatReport::TurnEnded {
            tag: second.tag,
            outcome: TurnOutcome::Done,
        });
        assert_eq!(sent(&received).text, "after codex login");
        assert_eq!(word(&runtime), Some(true));
    }

    /// Hide AI reads an agent in Hide's own environment, which need not be
    /// the one the agent runs in: once a message turn of the agent was
    /// answered, a read saying it is signed out holds no later message and
    /// the bar does not say `로그인 필요`; a refusal from the agent itself
    /// holds them again.
    #[test]
    fn an_answered_turn_outranks_a_signed_out_read_until_the_agent_refuses() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = runtime(root.path());
        let word = |runtime: &Runtime| {
            runtime
                .snapshot
                .desk
                .as_ref()
                .unwrap()
                .agents
                .iter()
                .find(|agent| agent.id == AdapterId::CODEX)
                .and_then(|agent| agent.signed_in)
        };
        event(&mut runtime, "desk_select", json!({"agent": "codex"}));
        say(&mut runtime, json!({"text": "first"}));
        let first = sent(&received);
        opened(&mut runtime, AdapterId::CODEX);
        runtime.test_seat_report(SeatReport::TurnEnded {
            tag: first.tag,
            outcome: TurnOutcome::Done,
        });
        runtime.ingest_background_ai(read(&[("codex", "needs_login", true)]));
        assert_eq!(word(&runtime), Some(true));
        assert!(say(&mut runtime, json!({"text": "second"})));
        let second = sent(&received);
        assert_eq!(second.text, "second");
        assert_eq!(runtime.desk.threads.line(1).unwrap().stopped, None);
        runtime.test_seat_report(SeatReport::OpenFailed {
            adapter: AdapterId::CODEX,
            error: OpenError::Login,
            turn: second.tag,
        });
        assert_eq!(word(&runtime), Some(false));
        assert!(say(&mut runtime, json!({"text": "third"})));
        assert!(
            received
                .try_iter()
                .all(|order| !matches!(order, Order::Seat(_, SeatOrder::Send(_)))),
            "the agent's refusal holds the line"
        );
    }

    /// Hide AI's read of an agent can say signed out while the agent, run
    /// in the account's environment, answers (`claude auth status` does so on
    /// a Mac whose CLI works): the hotkey conversation's messages, sent with
    /// the small window's agent and with none, each start their turn, and
    /// none is held for a sign-in the agent never refused.
    #[test]
    fn hotkey_messages_start_their_turns_under_a_signed_out_hide_ai_read() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = super::thread_call::tests::started(root.path());
        runtime.ingest_background_ai(read(&[("claude-code", "needs_login", true)]));
        let picked = json!({"agent": "claude", "model": null, "effort": null, "profile": null});
        let first = super::thread_call::tests::call(
            &mut runtime,
            json!({"send": {"text": "처음", "source": "hotkey", "pick": picked}}),
        )
        .unwrap();
        let thread = first["thread"].as_u64().unwrap();
        let turn = sent(&received);
        opened(&mut runtime, AdapterId::CLAUDE);
        runtime.test_seat_report(SeatReport::TurnEnded {
            tag: turn.tag,
            outcome: TurnOutcome::Done,
        });
        for (text, pick) in [("둘째", picked.clone()), ("셋째", Value::Null)] {
            let mut send = json!({"text": text, "source": "hotkey"});
            if !pick.is_null() {
                send["pick"] = pick;
            }
            assert_eq!(
                super::thread_call::tests::call(&mut runtime, json!({"send": send})).unwrap()["thread"],
                thread
            );
            let turn = sent(&received);
            assert_eq!(turn.text, text, "its turn started");
            assert_eq!(runtime.desk.threads.line(thread).unwrap().stopped, None);
            runtime.test_seat_report(SeatReport::TurnEnded {
                tag: turn.tag,
                outcome: TurnOutcome::Done,
            });
        }
    }

    /// Mission-163, review S5: a hotkey message whose picked agent cannot
    /// open goes back first in line on the conversation's own agent, so
    /// `다시 시작` resumes the old session rather than try that agent again.
    #[test]
    fn a_hotkey_pick_that_cannot_open_lets_a_restart_resume_the_old_session() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = super::thread_call::tests::started(root.path());
        let pick =
            |agent: &str| json!({"agent": agent, "model": null, "effort": null, "profile": null});
        let first = super::thread_call::tests::call(
            &mut runtime,
            json!({"send": {"text": "첫째", "source": "hotkey", "pick": pick("claude")}}),
        )
        .unwrap();
        let thread = first["thread"].as_u64().unwrap();
        let turn = sent(&received);
        opened(&mut runtime, AdapterId::CLAUDE);
        runtime.test_seat_report(SeatReport::TurnEnded {
            tag: turn.tag,
            outcome: TurnOutcome::Done,
        });
        super::thread_call::tests::call(
            &mut runtime,
            json!({"send": {"text": "둘째", "source": "hotkey", "pick": pick("pi")}}),
        )
        .unwrap();
        let second = sent(&received);
        assert_eq!(second.adapter, AdapterId::PI);
        runtime.test_seat_report(SeatReport::OpenFailed {
            adapter: AdapterId::PI,
            error: OpenError::Failed("pi could not start".into()),
            turn: second.tag,
        });
        let line = runtime.desk.threads.line(thread).unwrap();
        assert_eq!(
            (line.agent, line.session.as_deref(), line.switch.is_none()),
            (Some(AdapterId::CLAUDE), Some("claude-session"), true)
        );
        assert!(event(
            &mut runtime,
            "desk_restart",
            json!({"thread": thread})
        ));
        let again = sent(&received);
        assert_eq!(
            (again.adapter, again.resume.as_deref()),
            (AdapterId::CLAUDE, Some("claude-session"))
        );
        assert!(again.text.starts_with("둘째"), "{}", again.text);
    }

    /// Mission-163, with-hide/hide#4085 review m3: a hotkey conversation
    /// its agent's own sign-in refusal holds takes a message that picks
    /// another, ready agent at once; that agent opens with the conversation
    /// handed over, the old account stays refused, and the conversation
    /// moves to the new agent once its session opened.
    #[test]
    fn a_hotkey_pick_of_a_ready_agent_goes_past_the_old_agent_s_sign_in_hold() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = super::thread_call::tests::started(root.path());
        let pick =
            |agent: &str| json!({"agent": agent, "model": null, "effort": null, "profile": null});
        let first = super::thread_call::tests::call(
            &mut runtime,
            json!({"send": {"text": "초안만 써 줘", "source": "hotkey", "pick": pick("claude")}}),
        )
        .unwrap();
        let thread = first["thread"].as_u64().unwrap();
        let turn = sent(&received);
        runtime.test_seat_report(SeatReport::OpenFailed {
            adapter: AdapterId::CLAUDE,
            error: OpenError::Login,
            turn: turn.tag,
        });
        assert_eq!(
            runtime.desk.threads.line(thread).unwrap().stopped,
            Some(ThreadStopped::SignIn)
        );
        // The refused message waits first in line for its own agent.
        assert_eq!(runtime.desk.threads.body(thread).unwrap().queued.len(), 1);
        super::thread_call::tests::call(
            &mut runtime,
            json!({"send": {"text": "Pi로 이어서", "source": "hotkey", "pick": pick("pi")}}),
        )
        .unwrap();
        // The choice takes the line: the waiting message goes first, once,
        // to the new agent, which opens with the conversation handed over.
        let next = sent(&received);
        assert_eq!(
            (next.adapter, next.text.as_str()),
            (AdapterId::PI, "초안만 써 줘")
        );
        assert!(next.resume.is_none());
        assert_eq!(
            runtime.desk.threads.line(thread).unwrap().agent,
            Some(AdapterId::CLAUDE)
        );
        opened(&mut runtime, AdapterId::PI);
        let line = runtime.desk.threads.line(thread).unwrap();
        assert_eq!((line.agent, line.stopped), (Some(AdapterId::PI), None));
        assert_eq!(
            runtime.desk.sign_in.get(&(AdapterId::CLAUDE, None)),
            Some(&false),
            "the old account stays refused"
        );
        runtime.test_seat_report(SeatReport::TurnEnded {
            tag: next.tag,
            outcome: TurnOutcome::Done,
        });
        let last = sent(&received);
        assert_eq!(
            (last.adapter, last.text.as_str()),
            (AdapterId::PI, "Pi로 이어서")
        );
        assert!(runtime.desk.threads.body(thread).unwrap().queued.is_empty());
    }

    /// An open that failed for a turn `다시 시작` already ended gives back
    /// nothing of the turn it started since, whose message was taken from
    /// the line and goes to the next process.
    #[test]
    fn a_late_refused_open_leaves_the_turn_started_since() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = runtime(root.path());
        event(&mut runtime, "desk_select", json!({"agent": "codex"}));
        say(&mut runtime, json!({"text": "A"}));
        let a = sent(&received);
        say(&mut runtime, json!({"text": "B"}));
        assert!(event(&mut runtime, "desk_restart", json!({})));
        let b = sent(&received);
        assert_eq!(b.text, "B");
        runtime.test_seat_report(SeatReport::OpenFailed {
            adapter: AdapterId::CODEX,
            error: OpenError::Failed("the process did not start".into()),
            turn: a.tag,
        });
        assert_eq!(
            runtime.desk.test_seat().turn.as_ref().map(|turn| turn.tag),
            Some(b.tag)
        );
        assert!(queued(&runtime).is_empty());
        assert!(
            items(&runtime)
                .iter()
                .any(|item| matches!(item, DeskItem::User { text, .. } if text == "B"))
        );
    }

    /// A line held after a sign-in refusal, full to one past its cap, moves
    /// on one press of `다시 시작` (the login line's button): its head goes
    /// at once and the rest one after another, with no new message.
    #[test]
    fn a_held_line_goes_again_on_restart_even_when_full() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = runtime(root.path());
        event(&mut runtime, "desk_select", json!({"agent": "codex"}));
        say(&mut runtime, json!({"text": "A"}));
        let a = sent(&received);
        for n in 0..DESK_QUEUED_MAX {
            assert!(say(&mut runtime, json!({"text": format!("q{n}")})));
        }
        runtime.test_seat_report(SeatReport::OpenFailed {
            adapter: AdapterId::CODEX,
            error: OpenError::Login,
            turn: a.tag,
        });
        let conversation = |runtime: &Runtime| {
            let page = page(runtime);
            (
                page.queued.len(),
                page.queued.len() >= page.queued_max,
                page.queued_held,
            )
        };
        // `A`, the first post, waits as the thread's head, never in its line.
        assert_eq!(conversation(&runtime), (DESK_QUEUED_MAX, true, true));
        no_send(&received);

        assert!(event(&mut runtime, "desk_restart", json!({})));
        let again = sent(&received);
        assert_eq!(again.text, "A");
        assert_eq!(conversation(&runtime), (DESK_QUEUED_MAX, true, false));
        opened(&mut runtime, AdapterId::CODEX);
        runtime.test_seat_report(SeatReport::TurnEnded {
            tag: again.tag,
            outcome: TurnOutcome::Done,
        });
        assert_eq!(sent(&received).text, "q0");
        assert_eq!(conversation(&runtime), (DESK_QUEUED_MAX - 1, false, false));
    }

    /// O1: Desk turned off with a message waiting, and on again, sends it:
    /// the line is read after every change, not after a few chosen events.
    #[test]
    fn a_message_queued_while_desk_was_off_goes_when_it_is_on_again() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = runtime(root.path());
        event(&mut runtime, "desk_select", json!({"agent": "claude"}));
        say(&mut runtime, json!({"text": "one"}));
        sent(&received);
        opened(&mut runtime, AdapterId::CLAUDE);
        say(&mut runtime, json!({"text": "two"}));
        assert!(event(
            &mut runtime,
            "desk_settings_set",
            json!({"enabled": false})
        ));
        assert_eq!(sends(&received), Vec::<String>::new());
        assert!(event(
            &mut runtime,
            "desk_settings_set",
            json!({"enabled": true})
        ));
        assert_eq!(sends(&received), ["two"]);
    }

    /// O3: the line's cap and whether it is full ride the conversation, so
    /// the screen can say the line is full.
    #[test]
    fn the_conversation_says_how_many_may_wait_and_when_the_line_is_full() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = runtime(root.path());
        event(&mut runtime, "desk_select", json!({"agent": "claude"}));
        say(&mut runtime, json!({"text": "one"}));
        sent(&received);
        let conversation = |runtime: &Runtime| {
            let page = page(runtime);
            (page.queued_max, page.queued.len() >= page.queued_max)
        };
        assert_eq!(conversation(&runtime), (DESK_QUEUED_MAX, false));
        for index in 0..DESK_QUEUED_MAX {
            say(&mut runtime, json!({"text": format!("m{index}")}));
        }
        assert_eq!(conversation(&runtime), (DESK_QUEUED_MAX, true));
        let first = queued(&runtime)[0].0;
        event(&mut runtime, "desk_queued_remove", json!({"id": first}));
        assert_eq!(conversation(&runtime), (DESK_QUEUED_MAX, false));
    }

    fn stopped_notices(runtime: &Runtime) -> usize {
        items(runtime)
            .iter()
            .filter(|item| {
                matches!(
                    item,
                    DeskItem::Notice {
                        notice: DeskNotice::HostStopped,
                        ..
                    }
                )
            })
            .count()
    }

    /// letter-47179: `멈췄어요 · 다시 시작` leaves the conversation once the
    /// operator restarted, and once a session opened again without it, so
    /// no live `다시 시작` stays under a process that runs.
    #[test]
    fn the_stopped_notice_leaves_once_the_process_restarts_or_a_session_opens() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = runtime(root.path());
        event(&mut runtime, "desk_select", json!({"agent": "claude"}));
        let stop = |runtime: &mut Runtime| {
            let turn = runtime.desk.test_seat().turn.as_ref().map(|turn| TurnEnd {
                tag: turn.tag,
                outcome: TurnOutcome::Ended,
            });
            runtime.test_seat_report(SeatReport::Ended {
                grant: runtime.desk.test_seat().grant.expect("an open process"),
                cause: EndCause::Crashed,
                detail: Some("killed".into()),
                turn,
            });
        };
        say(&mut runtime, json!({"text": "알파첫째"}));
        sent(&received);
        opened(&mut runtime, AdapterId::CLAUDE);
        stop(&mut runtime);
        assert_eq!(stopped_notices(&runtime), 1);
        assert!(event(&mut runtime, "desk_restart", json!({})));
        assert_eq!(stopped_notices(&runtime), 0);

        say(&mut runtime, json!({"text": "브라보둘째"}));
        sent(&received);
        opened(&mut runtime, AdapterId::CLAUDE);
        stop(&mut runtime);
        assert_eq!(stopped_notices(&runtime), 1);
        // The next message starts the process again with no restart.
        say(&mut runtime, json!({"text": "찰리셋째"}));
        assert_eq!(sent(&received).resume.as_deref(), Some("claude-session"));
        opened(&mut runtime, AdapterId::CLAUDE);
        assert_eq!(stopped_notices(&runtime), 0);
    }

    #[test]
    fn a_restart_closes_a_waiting_card_and_resumes_the_session_after() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = runtime(root.path());
        event(&mut runtime, "desk_select", json!({"agent": "claude"}));
        say(&mut runtime, json!({"text": "edit it"}));
        let first = sent(&received);
        opened(&mut runtime, AdapterId::CLAUDE);
        let card = ask(&mut runtime);

        assert!(event(&mut runtime, "desk_restart", json!({})));
        let orders: Vec<Order> = received.try_iter().collect();
        assert!(
            orders
                .iter()
                .any(|order| matches!(order, Order::Seat(_, SeatOrder::End)))
        );
        assert!(
            orders
                .iter()
                .any(|order| matches!(order, Order::Check { .. }))
        );
        let closed = items(&runtime).into_iter().find(|item| item.id() == card);
        assert!(matches!(
            closed,
            Some(DeskItem::Approval {
                state: DeskApprovalState::Closed,
                ..
            })
        ));
        assert!(!event(
            &mut runtime,
            "desk_approval",
            json!({"id": card, "option": "allow-once"})
        ));
        // The reply under way stopped with the process.
        runtime.test_seat_report(SeatReport::TurnEnded {
            tag: first.tag,
            outcome: TurnOutcome::Done,
        });

        say(&mut runtime, json!({"text": "go on"}));
        assert_eq!(sent(&received).resume.as_deref(), Some("claude-session"));
    }

    /// D-10: a thread runs its agent to its end; another agent in the box
    /// is the next post's, whose thread opens its own session.
    #[test]
    fn another_agent_in_the_box_takes_the_next_post_and_the_thread_keeps_its_own() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = runtime(root.path());
        event(&mut runtime, "desk_select", json!({"agent": "claude"}));
        say(&mut runtime, json!({"text": "hello"}));
        let first = sent(&received);
        opened(&mut runtime, AdapterId::CLAUDE);
        runtime.test_seat_report(SeatReport::Text {
            tag: first.tag,
            text: "hi".into(),
        });
        runtime.test_seat_report(SeatReport::TurnEnded {
            tag: first.tag,
            outcome: TurnOutcome::Done,
        });

        let before = items(&runtime).len();
        assert!(event(&mut runtime, "desk_select", json!({"agent": "pi"})));
        assert_eq!(items(&runtime).len(), before, "no line of a switch");
        assert!(send(&mut runtime, None, json!({"text": "continue"})));
        let send = sent(&received);
        assert_eq!(send.adapter, AdapterId::PI);
        assert_ne!(send.thread, first.thread, "a new thread, a new session");
        assert!(send.carried.unwrap().contains("Operator: hello"));
        let first_line = runtime.desk.threads.line(first.thread).unwrap();
        assert_eq!(first_line.agent, Some(AdapterId::CLAUDE));
    }

    #[test]
    fn a_message_past_its_cap_or_without_an_installed_agent_is_refused() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = runtime(root.path());
        no_added_program(&mut runtime);
        kit_on(&mut runtime, &[]);
        assert!(!say(&mut runtime, json!({"text": "no agent yet"})));
        kit_on(
            &mut runtime,
            &all_definition_ids()
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>(),
        );
        runtime.desk_report(Report::Availability(vec![(
            AdapterId::PI,
            DeskAgentState::CliMissing,
            Some("pi".into()),
        )]));
        event(&mut runtime, "desk_select", json!({"agent": "pi"}));
        assert!(!say(&mut runtime, json!({"text": "pi is not ready"})));
        event(&mut runtime, "desk_select", json!({"agent": "claude"}));
        let long = "x".repeat(crate::desk::MAX_MESSAGE_BYTES + 1);
        assert!(!say(&mut runtime, json!({"text": long})));
        assert!(
            received
                .try_iter()
                .all(|order| !matches!(order, Order::Seat(_, SeatOrder::Send(_))))
        );
    }

    /// A bot with no agent picked shows and posts on the first agent in
    /// Settings › Agents' order that takes a message, keeping no pick of its
    /// own; with none, its post is refused `no_agent`; a pick of the
    /// operator's goes as picked (operator decision 2026-12-07).
    #[test]
    fn a_bot_without_a_pick_posts_on_the_first_agent_switched_on_and_keeps_none() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = runtime(root.path());
        no_added_program(&mut runtime);
        let shown = |runtime: &Runtime| {
            runtime.snapshot.desk.as_ref().unwrap().bots[0]
                .selection
                .agent
        };
        kit_on(
            &mut runtime,
            &[
                AdapterId::PI.definition_id(),
                AdapterId::CODEX.definition_id(),
            ],
        );
        let first = AdapterId::all()
            .find(|agent| [AdapterId::PI, AdapterId::CODEX].contains(agent))
            .unwrap();
        assert_eq!(
            shown(&runtime),
            Some(first),
            "the box shows the first agent on"
        );
        assert!(say(&mut runtime, json!({"text": "hello"})));
        assert_eq!(sent(&received).adapter, first);
        assert_eq!(
            runtime.desk_selection("hide").agent,
            None,
            "nothing is kept"
        );

        kit_on(&mut runtime, &[]);
        assert_eq!(shown(&runtime), None);
        assert!(!send(&mut runtime, None, json!({"text": "no agent on"})));
        assert!(
            received
                .try_iter()
                .all(|order| !matches!(order, Order::Seat(_, SeatOrder::Send(_))))
        );

        kit_on(
            &mut runtime,
            &[
                AdapterId::PI.definition_id(),
                AdapterId::CODEX.definition_id(),
            ],
        );
        let other = [AdapterId::PI, AdapterId::CODEX]
            .into_iter()
            .find(|agent| *agent != first)
            .unwrap();
        assert!(event(
            &mut runtime,
            "desk_select",
            json!({"agent": other.as_str()})
        ));
        assert_eq!(
            runtime.desk_selection("hide").agent,
            Some(other),
            "the operator's pick is kept"
        );
        assert!(send(&mut runtime, None, json!({"text": "on my pick"})));
        assert_eq!(sent(&received).adapter, other);
    }

    fn lane(runtime: &Runtime) -> crate::model::DeskLane {
        runtime.snapshot.desk.as_ref().unwrap().lane.clone()
    }

    #[test]
    fn a_dragged_width_is_kept_in_desks_store_and_the_other_width_stays() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, _) = runtime(root.path());
        assert_eq!(lane(&runtime), crate::model::DeskLane::default());
        assert!(event(&mut runtime, "desk_lane", json!({"view_width": 720})));
        assert!(event(
            &mut runtime,
            "desk_lane",
            json!({"session_width": 480})
        ));
        // Letting go where it already was changes nothing.
        assert!(!event(
            &mut runtime,
            "desk_lane",
            json!({"session_width": 480})
        ));
        let expected = crate::model::DeskLane {
            view_width: Some(720),
            session_width: Some(480),
            ..Default::default()
        };
        assert_eq!(lane(&runtime), expected);
        assert_eq!(
            runtime.desk.stored.lane, expected,
            "the store saves what the room shows"
        );
    }

    #[test]
    fn the_list_columns_width_and_fold_are_kept_across_a_restart() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, _) = runtime(root.path());
        assert!(event(&mut runtime, "desk_lane", json!({"list_width": 200})));
        assert!(event(
            &mut runtime,
            "desk_lane",
            json!({"list_folded": true})
        ));
        assert!(!event(
            &mut runtime,
            "desk_lane",
            json!({"list_folded": true})
        ));
        let folded = crate::model::DeskLane {
            list_width: Some(200),
            list_folded: true,
            ..Default::default()
        };
        assert_eq!(
            lane(&runtime),
            folded,
            "folding keeps the width it unfolds to"
        );
        let read =
            crate::desk::decode_for_test(&crate::desk::encode_for_test(&runtime.desk.stored))
                .unwrap();
        assert_eq!(read.lane, folded, "a restart keeps the width and the fold");
        // A drag out of the rail lands its width and the unfold as one event.
        assert!(event(
            &mut runtime,
            "desk_lane",
            json!({"list_width": 260, "list_folded": false})
        ));
        assert_eq!(
            lane(&runtime),
            crate::model::DeskLane {
                list_width: Some(260),
                ..Default::default()
            }
        );
    }

    #[test]
    fn folding_glance_is_kept_with_the_widths_and_leaves_them_as_they_were() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, _) = runtime(root.path());
        assert!(event(
            &mut runtime,
            "desk_lane",
            json!({"session_width": 480})
        ));
        assert!(event(
            &mut runtime,
            "desk_lane",
            json!({"glance_fold": {"bot": "hide", "folded": true}})
        ));
        assert!(!event(
            &mut runtime,
            "desk_lane",
            json!({"glance_fold": {"bot": "hide", "folded": true}})
        ));
        let mut folded = crate::model::DeskLane {
            session_width: Some(480),
            ..Default::default()
        };
        folded.change_side("hide".to_owned(), |side| side.glance_folded = true);
        assert_eq!(lane(&runtime), folded);
        assert_eq!(runtime.desk.stored.lane, folded);
        let read =
            crate::desk::decode_for_test(&crate::desk::encode_for_test(&runtime.desk.stored))
                .unwrap();
        assert!(
            read.lane.bot_sides["hide"].glance_folded,
            "a restart keeps it folded"
        );
        assert!(event(
            &mut runtime,
            "desk_lane",
            json!({"glance_fold": {"bot": "hide", "folded": false}})
        ));
        assert!(lane(&runtime).bot_sides.is_empty());
    }

    /// Operator decision 2026-11-27 (plan B): 한눈에's tab and its session
    /// groups' folds are the core's, kept with the widths, the same in every
    /// window and after a restart; 끝남 starts folded.
    #[test]
    fn glances_tab_and_group_folds_are_kept_with_the_lane_and_survive_a_restart() {
        use crate::model::{GlanceFolds, GlanceTab};
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, _) = runtime(root.path());
        assert_eq!(
            lane(&runtime).glance_groups,
            GlanceFolds {
                turn: false,
                working: false,
                ended: true
            },
            "끝남 starts folded"
        );
        assert!(event(
            &mut runtime,
            "desk_lane",
            json!({"glance_tab": "files"})
        ));
        assert!(event(
            &mut runtime,
            "desk_lane",
            json!({"glance_group": {"group": "ended", "folded": false}})
        ));
        assert!(event(
            &mut runtime,
            "desk_lane",
            json!({"glance_group": {"group": "turn", "folded": true}})
        ));
        assert!(!event(
            &mut runtime,
            "desk_lane",
            json!({"glance_group": {"group": "turn", "folded": true}})
        ));
        let kept = crate::model::DeskLane {
            glance_tab: GlanceTab::Files,
            glance_groups: GlanceFolds {
                turn: true,
                working: false,
                ended: false,
            },
            ..Default::default()
        };
        assert_eq!(lane(&runtime), kept);
        let read =
            crate::desk::decode_for_test(&crate::desk::encode_for_test(&runtime.desk.stored))
                .unwrap();
        assert_eq!(read.lane, kept, "a restart keeps the tab and the folds");
        // A tab or group this build does not know, or a fold with no side, is no event.
        for payload in [
            json!({"glance_tab": "threads"}),
            json!({"glance_group": {"group": "later", "folded": true}}),
            json!({"glance_group": {"group": "turn"}}),
        ] {
            assert!(
                DeskEvent::decode("desk_lane", payload.clone()).is_none(),
                "{payload}"
            );
        }
        assert_eq!(lane(&runtime), kept);
    }

    #[test]
    fn a_width_event_without_a_width_or_out_of_range_or_from_desk_1_is_refused() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, _) = runtime(root.path());
        for payload in [
            json!({}),
            json!({"view_width": 0}),
            json!({"session_width": crate::model::DESK_LANE_WIDTH_MAX + 1}),
            json!({"list_width": 0}),
        ] {
            assert!(
                !event(&mut runtime, "desk_lane", payload.clone()),
                "{payload}"
            );
        }
        // Desk 1차's pin and kept tabs are no event any more.
        for payload in [
            json!({"action": "pin", "pinned": true}),
            json!({"action": "keep", "tab": {"kind": "mission", "mission": "m", "title": "t"}}),
        ] {
            assert!(
                DeskEvent::decode("desk_lane", payload.clone()).is_none(),
                "{payload}"
            );
        }
        assert_eq!(lane(&runtime), crate::model::DeskLane::default());
    }

    pub(super) fn listed(runtime: &mut Runtime, adapter: AdapterId, names: &[&str]) {
        let update = json!({"sessionUpdate": "available_commands_update", "availableCommands":
            names.iter().map(|name| json!({"name": name, "description": format!("{name} it")})).collect::<Vec<_>>()});
        runtime.desk_report(Report::Commands {
            adapter,
            commands: hide_desk::commands::read(adapter, &update),
            read: None,
        });
    }

    /// The selected agent and its list as Desk's composer reads them.
    fn slash(runtime: &Runtime) -> (Option<AdapterId>, Vec<String>) {
        let section = runtime
            .snapshot
            .desk_commands
            .as_ref()
            .expect("desk_commands");
        let agent = runtime.desk.stored.selection.agent;
        (
            agent,
            agent
                .and_then(|agent| section.lists.get(&agent))
                .into_iter()
                .flatten()
                .map(|command| command.name.clone())
                .collect(),
        )
    }

    /// The `/` menu is the selected agent's last list, with what its
    /// definition leaves out gone, and it stays for the next conversation,
    /// whose session has not opened yet.
    #[test]
    fn the_slash_section_is_the_selected_agent_s_last_list_and_outlives_its_conversation() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, _received) = runtime(root.path());
        event(&mut runtime, "desk_select", json!({"agent": "claude"}));
        // No list until the agent's session opens, then the one it sends,
        // empty until it sends one.
        let commands = |runtime: &Runtime| {
            runtime
                .snapshot
                .desk_commands
                .as_ref()
                .unwrap()
                .lists
                .get(&AdapterId::CLAUDE)
                .cloned()
        };
        assert_eq!(commands(&runtime), None);
        assert!(say(&mut runtime, json!({"text": "hi"})));
        assert_eq!(commands(&runtime), None);
        opened(&mut runtime, AdapterId::CLAUDE);
        assert_eq!(commands(&runtime), Some(Vec::new()));
        listed(
            &mut runtime,
            AdapterId::CLAUDE,
            &["compact", "config", "context", "remote-control"],
        );
        assert_eq!(
            slash(&runtime),
            (
                Some(AdapterId::CLAUDE),
                vec!["/compact".to_owned(), "/context".to_owned()]
            )
        );
        // Another agent's list never shows under Claude, and the section
        // carries it for a session of that agent.
        listed(&mut runtime, AdapterId::PI, &["session"]);
        assert_eq!(
            runtime.snapshot.desk_commands.as_ref().unwrap().lists[&AdapterId::PI][0].name,
            "/session"
        );
        assert_eq!(slash(&runtime).1, ["/compact", "/context"]);
        event(&mut runtime, "desk_select", json!({"agent": "pi"}));
        assert_eq!(
            slash(&runtime),
            (Some(AdapterId::PI), vec!["/session".to_owned()])
        );
        event(&mut runtime, "desk_select", json!({"agent": "claude"}));
        assert_eq!(slash(&runtime).1, ["/compact", "/context"]);
        // A new list replaces the old one whole.
        listed(&mut runtime, AdapterId::CLAUDE, &["review"]);
        assert_eq!(slash(&runtime).1, ["/review"]);
    }

    /// letter-48626: each agent's last list outlives hided, so after a
    /// restart `/` lists it before any session opens; a list the agent then
    /// sends replaces it on disk too, and an agent that sent none (or only
    /// an open's empty stand-in) is saved as none.
    #[test]
    fn an_agent_s_last_list_is_listed_again_after_a_restart() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("state/agent-commands.json");
        let start = |root: &std::path::Path| {
            let (mut runtime, received) = runtime(root);
            let store = crate::agent_commands::AgentCommandsStore::new(path.clone());
            let lists = store.restore();
            runtime.install_agent_commands(store, lists);
            event(&mut runtime, "desk_select", json!({"agent": "claude"}));
            (runtime, received)
        };
        let (mut runtime, _received) = start(root.path());
        assert_eq!(slash(&runtime), (Some(AdapterId::CLAUDE), Vec::new()));
        assert!(say(&mut runtime, json!({"text": "hi"})));
        opened(&mut runtime, AdapterId::PI);
        listed(&mut runtime, AdapterId::CLAUDE, &["compact", "context"]);
        // Dropping the runtime joins its save, as quitting does.
        drop(runtime);
        let (mut runtime, _received) = start(root.path());
        assert_eq!(slash(&runtime).1, ["/compact", "/context"]);
        let saved = crate::agent_commands::AgentCommandsStore::new(path.clone()).restore();
        assert_eq!(
            saved.lists.keys().copied().collect::<Vec<_>>(),
            [AdapterId::CLAUDE]
        );
        listed(&mut runtime, AdapterId::CLAUDE, &["review"]);
        drop(runtime);
        let (runtime, _received) = start(root.path());
        assert_eq!(slash(&runtime).1, ["/review"]);
    }

    fn read_ahead(runtime: &mut Runtime, adapter: AdapterId, names: &[&str], facts: &str) {
        let update = json!({"sessionUpdate": "available_commands_update", "availableCommands":
            names.iter().map(|name| json!({"name": name, "description": format!("{name} it")})).collect::<Vec<_>>()});
        runtime.desk_report(Report::Commands {
            adapter,
            commands: hide_desk::commands::read(adapter, &update),
            read: Some(crate::agent_commands::ReadMark::of(facts, 1_000)),
        });
    }

    fn unread(runtime: &Runtime, adapter: AdapterId) -> Option<crate::model::DeskCommandsUnread> {
        runtime
            .snapshot
            .desk_commands
            .as_ref()
            .expect("desk_commands")
            .unread
            .get(&adapter)
            .copied()
    }

    /// mission-106 command-lists: an agent Desk never talked to has its list
    /// once Hide read it ahead, and each other agent says why it has none:
    /// read under way, the agent's sign-in, not installed, no list sent, or
    /// Desk off.
    #[test]
    fn an_agent_desk_never_opened_has_its_list_read_ahead_or_says_why_not() {
        use crate::model::DeskCommandsUnread as Why;
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = runtime(root.path());
        // Every agent in place is read, none yet answered.
        for agent in AdapterId::all() {
            assert_eq!(unread(&runtime, agent), Some(Why::Reading), "{agent:?}");
        }
        read_ahead(
            &mut runtime,
            AdapterId::GROK,
            &["compact", "memory"],
            "grok v1",
        );
        let section = runtime.snapshot.desk_commands.as_ref().unwrap();
        assert_eq!(
            section.lists[&AdapterId::GROK]
                .iter()
                .map(|command| command.name.as_str())
                .collect::<Vec<_>>(),
            ["/compact", "/memory"]
        );
        assert_eq!(unread(&runtime, AdapterId::GROK), None);

        for why in [Why::SignIn, Why::NoList] {
            runtime.desk_report(Report::Unread {
                adapter: AdapterId::OMP,
                why,
                detail: None,
            });
            assert_eq!(unread(&runtime, AdapterId::OMP), Some(why));
        }
        runtime.desk_report(Report::Availability(vec![(
            AdapterId::ANTIGRAVITY,
            DeskAgentState::CliMissing,
            Some("agy".into()),
        )]));
        assert_eq!(
            unread(&runtime, AdapterId::ANTIGRAVITY),
            Some(Why::NotInstalled)
        );

        // A list the agent's own Desk session sends answers its read too.
        listed(&mut runtime, AdapterId::OMP, &["session"]);
        assert_eq!(unread(&runtime, AdapterId::OMP), None);

        // An agent switched off in Settings › Agents is never started to be
        // read; switched on again, the next look reads it.
        let ids = all_definition_ids();
        let all: Vec<&str> = ids.iter().map(String::as_str).collect();
        let without_pi: Vec<&str> = all.iter().copied().filter(|id| *id != "pi").collect();
        // The reader reads the agents Hide Bot has used (B44), here the ones
        // whose `/` menu the operator opened.
        for agent in ["omp", "pi"] {
            event(&mut runtime, "desk_commands_check", json!({"agent": agent}));
        }
        while received.try_recv().is_ok() {}
        kit_on(&mut runtime, &without_pi);
        assert_eq!(unread(&runtime, AdapterId::PI), Some(Why::AgentOff));
        // The look that says so takes Pi out of what the reader reads.
        let on = std::iter::from_fn(|| received.try_recv().ok())
            .find_map(|order| match order {
                Order::Lists { on, .. } => Some(on),
                _ => None,
            })
            .expect("a look once Pi is switched off");
        assert!(!on.contains(&AdapterId::PI) && on.contains(&AdapterId::OMP));
        kit_on(&mut runtime, &all);
        assert_eq!(unread(&runtime, AdapterId::PI), Some(Why::Reading));
        let on = std::iter::from_fn(|| received.try_recv().ok())
            .find_map(|order| match order {
                Order::Lists { on, .. } => Some(on),
                _ => None,
            })
            .expect("a look once Pi is switched on");
        assert!(on.contains(&AdapterId::PI));

        event(&mut runtime, "desk_settings_set", json!({"enabled": false}));
        assert_eq!(unread(&runtime, AdapterId::CLAUDE), Some(Why::DeskOff));
        // A list read before still shows with Desk off.
        assert!(
            runtime
                .snapshot
                .desk_commands
                .as_ref()
                .unwrap()
                .lists
                .contains_key(&AdapterId::GROK)
        );
    }

    /// Opening the `/` menu on an agent asks the worker to look at what its
    /// list depends on, and changes nothing on the screen.
    #[test]
    fn a_slash_menu_opening_asks_the_worker_to_check_its_agent() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = runtime(root.path());
        while received.try_recv().is_ok() {}
        assert!(!event(
            &mut runtime,
            "desk_commands_check",
            json!({"agent": "grok"})
        ));
        // The first one on an agent no thread runs makes the reader read it
        // (B44).
        assert!(matches!(
            received.try_recv(),
            Ok(Order::Lists { on, .. }) if on == [AdapterId::GROK]
        ));
        assert!(matches!(
            received.try_recv(),
            Ok(Order::CommandsCheck(AdapterId::GROK))
        ));
        // A name that is no kind's is no event; a kind no agent is listed
        // for reads, and asks the worker nothing.
        assert!(DeskEvent::decode("desk_commands_check", json!({"agent": "No Body"})).is_none());
        assert!(!event(
            &mut runtime,
            "desk_commands_check",
            json!({"agent": "nobody"})
        ));
        assert!(received.try_recv().is_err());
    }

    /// A list read ahead is kept with what it depended on across a restart,
    /// and the next look hands that to the reader, so an unchanged agent is
    /// not started again; reading it again unchanged keeps the newer mark.
    #[test]
    fn a_list_read_ahead_and_its_mark_outlive_a_restart_and_reach_the_next_look() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("state/agent-commands.json");
        let start = |root: &std::path::Path| {
            let (mut runtime, received) = runtime(root);
            let store = crate::agent_commands::AgentCommandsStore::new(path.clone());
            let saved = store.restore();
            runtime.install_agent_commands(store, saved);
            (runtime, received)
        };
        let (mut runtime, _received) = start(root.path());
        read_ahead(&mut runtime, AdapterId::PI, &["init", "review"], "pi 1.0.4");
        drop(runtime);
        let (mut runtime, received) = start(root.path());
        assert_eq!(
            runtime.snapshot.desk_commands.as_ref().unwrap().lists[&AdapterId::PI].len(),
            2
        );
        while received.try_recv().is_ok() {}
        event(&mut runtime, "desk_restart", json!({}));
        let marks = std::iter::from_fn(|| received.try_recv().ok())
            .find_map(|order| match order {
                Order::Check { marks, retry, .. } => {
                    assert!(retry, "`다시 시작` tries a failed read once more");
                    Some(marks)
                }
                _ => None,
            })
            .expect("a look");
        assert_eq!(
            marks[&AdapterId::PI],
            crate::agent_commands::ReadMark::of("pi 1.0.4", 1_000)
        );

        // The same list read again under a new version keeps the new mark.
        read_ahead(&mut runtime, AdapterId::PI, &["init", "review"], "pi 1.0.5");
        drop(runtime);
        let saved = crate::agent_commands::AgentCommandsStore::new(path).restore();
        assert_eq!(
            saved.read[&AdapterId::PI],
            crate::agent_commands::ReadMark::of("pi 1.0.5", 1_000)
        );
    }

    /// A message whose first word is a command the agent listed goes as
    /// written, its files after it; any other message, and a command the
    /// agent has not listed, is a message.
    #[test]
    fn a_listed_command_goes_as_a_command_with_its_files_after_it() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = runtime(root.path());
        event(&mut runtime, "desk_select", json!({"agent": "claude"}));
        let turn = |runtime: &mut Runtime, payload: Value| {
            say(runtime, payload);
            let send = sent(&received);
            runtime.test_seat_report(SeatReport::TurnEnded {
                tag: send.tag,
                outcome: TurnOutcome::Done,
            });
            (send.kind, send.text)
        };
        use hide_desk::commands::Kind;
        // No list yet: a `/` word is the operator's words.
        assert_eq!(
            turn(&mut runtime, json!({"text": "/compact"})),
            (Kind::Message, "/compact".to_owned())
        );
        listed(&mut runtime, AdapterId::CLAUDE, &["compact"]);
        assert_eq!(
            turn(&mut runtime, json!({"text": "/compact keep the plan"})),
            (Kind::Command, "/compact keep the plan".to_owned())
        );
        let file = json!([{"name": "a.png", "bytes": 3, "path": "/d/a.png"}]);
        assert_eq!(
            turn(&mut runtime, json!({"text": "/compact", "files": file})),
            (Kind::Command, "/compact \"/d/a.png\"".to_owned())
        );
        assert_eq!(
            turn(&mut runtime, json!({"text": "look", "files": file})),
            (Kind::Message, "\"/d/a.png\" look".to_owned())
        );
        assert_eq!(
            turn(&mut runtime, json!({"text": "/compactly"})),
            (Kind::Message, "/compactly".to_owned())
        );
    }

    /// A command the agent's definition leaves out never reaches it, listed
    /// or not: the message stays in the conversation with a notice.
    #[test]
    fn a_left_out_command_is_never_sent_and_the_conversation_says_so() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = runtime(root.path());
        event(&mut runtime, "desk_select", json!({"agent": "codex"}));
        // A post of it makes nothing (B32): the box keeps it.
        assert!(!say(&mut runtime, json!({"text": "/logout"})));
        assert!(runtime.desk.threads.newest().is_none());
        // A reply of it stays in the thread with the notice.
        say(&mut runtime, json!({"text": "hello"}));
        let hello = sent(&received);
        runtime.test_seat_report(SeatReport::TurnEnded {
            tag: hello.tag,
            outcome: TurnOutcome::Done,
        });
        assert!(say(&mut runtime, json!({"text": "/logout"})));
        assert!(
            received
                .try_iter()
                .all(|order| !matches!(order, Order::Seat(_, SeatOrder::Send(_))))
        );
        // The last two lines: the operator's message and the notice under it.
        let items = items(&runtime);
        assert!(
            matches!(&items[items.len().saturating_sub(2)..], [
                DeskItem::User { text, .. },
                DeskItem::Notice { notice: DeskNotice::CommandLeftOut, agent: Some(AdapterId::CODEX), .. },
            ] if text == "/logout"),
            "{items:?}"
        );
        // The same words posted to an agent that keeps the command go.
        event(&mut runtime, "desk_select", json!({"agent": "pi"}));
        assert!(send(&mut runtime, None, json!({"text": "/logout"})));
        assert_eq!(sent(&received).text, "/logout");
    }

    /// A session that opened new on a command has not been told Desk's
    /// guide: if its process ends before an ordinary message, the next
    /// message opens a new session (which the worker tells the guide and
    /// the conversation) rather than load the untold one; once an ordinary
    /// message went, the session is loaded again.
    #[test]
    fn a_session_opened_on_a_command_is_loaded_again_only_once_told() {
        let ended = |runtime: &mut Runtime| {
            runtime.test_seat_report(SeatReport::Ended {
                grant: runtime.desk.test_seat().grant.expect("an open process"),
                cause: EndCause::Asked,
                detail: None,
                turn: None,
            });
        };
        let finished = |runtime: &mut Runtime, tag: u64| {
            runtime.test_seat_report(SeatReport::TurnEnded {
                tag,
                outcome: TurnOutcome::Done,
            });
        };
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = runtime(root.path());
        event(&mut runtime, "desk_select", json!({"agent": "claude"}));
        listed(&mut runtime, AdapterId::CLAUDE, &["context"]);
        say(&mut runtime, json!({"text": "/context"}));
        let first = sent(&received);
        assert_eq!(
            (first.kind, first.resume),
            (hide_desk::commands::Kind::Command, None)
        );
        opened(&mut runtime, AdapterId::CLAUDE);
        finished(&mut runtime, first.tag);
        // Desk off and on, 다시 시작, a switch and back, a restart: the
        // process ends before the guide went.
        ended(&mut runtime);
        say(&mut runtime, json!({"text": "what is in it?"}));
        let next = sent(&received);
        assert_eq!(next.resume, None);
        assert!(
            next.fresh_words(&runtime)
                .as_deref()
                .is_some_and(|carried| carried.contains("Operator: /context")),
            "{:?}",
            next.fresh_words(&runtime)
        );
        // The new session hears the guide with that message, so it is the
        // one loaded after the next end.
        runtime.test_seat_report(SeatReport::Opened {
            tag: next.tag,
            adapter: AdapterId::CLAUDE,
            session_id: "told-session".into(),
            resume_failed: false,
            choices: Choices::default(),
            steers: false,
            grant: 9_000,
        });
        finished(&mut runtime, next.tag);
        ended(&mut runtime);
        say(&mut runtime, json!({"text": "and now?"}));
        assert_eq!(sent(&received).resume.as_deref(), Some("told-session"));

        // An ordinary message in the same process tells the session opened
        // on a command, which is then loaded again.
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = self::runtime(root.path());
        event(&mut runtime, "desk_select", json!({"agent": "claude"}));
        listed(&mut runtime, AdapterId::CLAUDE, &["context"]);
        say(&mut runtime, json!({"text": "/context"}));
        let first = sent(&received);
        opened(&mut runtime, AdapterId::CLAUDE);
        finished(&mut runtime, first.tag);
        say(&mut runtime, json!({"text": "what is in it?"}));
        let told = sent(&received);
        finished(&mut runtime, told.tag);
        ended(&mut runtime);
        say(&mut runtime, json!({"text": "and now?"}));
        assert_eq!(sent(&received).resume.as_deref(), Some("claude-session"));

        // An ordinary message whose turn failed may never have reached the
        // agent: the session stays untold and is not loaded again.
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = self::runtime(root.path());
        event(&mut runtime, "desk_select", json!({"agent": "claude"}));
        listed(&mut runtime, AdapterId::CLAUDE, &["context"]);
        say(&mut runtime, json!({"text": "/context"}));
        let first = sent(&received);
        opened(&mut runtime, AdapterId::CLAUDE);
        finished(&mut runtime, first.tag);
        say(&mut runtime, json!({"text": "what is in it?"}));
        let failed = sent(&received);
        runtime.test_seat_report(SeatReport::TurnEnded {
            tag: failed.tag,
            outcome: TurnOutcome::Failed(None),
        });
        ended(&mut runtime);
        say(&mut runtime, json!({"text": "and now?"}));
        assert_eq!(sent(&received).resume, None);
    }

    /// Antigravity's `/compact` (letter-48464): a command that ends as it
    /// should with no words leaves an empty reply, the line that it
    /// finished; a message that ends so, or a command stopped, leaves none.
    #[test]
    fn a_command_that_ends_without_a_word_still_answers() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = runtime(root.path());
        event(&mut runtime, "desk_select", json!({"agent": "claude"}));
        listed(&mut runtime, AdapterId::CLAUDE, &["compact"]);
        let ends = |runtime: &mut Runtime, text: &str, outcome: TurnOutcome| {
            say(runtime, json!({"text": text}));
            let tag = sent(&received).tag;
            if !runtime.desk.test_seat().host.open {
                opened(runtime, AdapterId::CLAUDE);
            }
            runtime.test_seat_report(SeatReport::TurnEnded { tag, outcome });
            items(runtime).pop()
        };
        let last = ends(&mut runtime, "/compact", TurnOutcome::Done);
        assert!(
            matches!(&last, Some(DeskItem::Reply { text, state: DeskReplyState::Done, .. }) if text.is_empty()),
            "{last:?}"
        );
        let last = ends(&mut runtime, "hello", TurnOutcome::Done);
        assert!(
            matches!(&last, Some(DeskItem::User { text, .. }) if text == "hello"),
            "{last:?}"
        );
        let last = ends(&mut runtime, "/compact", TurnOutcome::Cancelled);
        assert!(
            matches!(&last, Some(DeskItem::User { text, .. }) if text == "/compact"),
            "{last:?}"
        );
    }

    /// PRD bot-thread-analysis D-01, D-03, D-05, D-07, D-13, B1, B3, B6, B7:
    /// the desk tells Hide AI's label pipeline when a thread's turn starts
    /// and ends; the judgment's title names the row and the `@` menu while
    /// Hide AI is on, the first post staying the row's text, the menu's
    /// words and its first line the title while Hide AI is off; the working
    /// line shows while the turn runs and goes with its end, which the
    /// reply's verdict then takes.
    #[test]
    fn a_threads_turns_reach_the_label_pipeline_and_its_judgment_names_the_row() {
        use crate::labels::worker::ThreadLabel;
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, _received, tag) = talking(root.path());
        runtime.ai_settings = Some(hide_ai::AiSettings {
            enabled: true,
            chosen: true,
            agent_summary: true,
            ..hide_ai::AiSettings::default()
        });
        let thread = runtime.desk.threads.newest().unwrap();
        let news = runtime.take_thread_news();
        assert!(
            news.turns
                .iter()
                .any(|(number, turn)| *number == thread && turn.working),
            "{news:?}"
        );
        assert!(runtime.desk_thread_labels(vec![ThreadLabel {
            number: thread,
            title: Some("봇 스레드 분석".into()),
            working_line: Some("시안 두 개 만드는 중".into()),
            ..ThreadLabel::default()
        }]));
        let row = newest_row(&mut runtime);
        assert_eq!(
            (row.title.as_str(), row.text.as_str()),
            ("봇 스레드 분석", "what runs now?")
        );
        assert_eq!(row.working_line.as_deref(), Some("시안 두 개 만드는 중"));
        // Summaries off while the bot works: the line goes with the title,
        // and comes back with them (B3).
        runtime.ai_settings.as_mut().unwrap().agent_summary = false;
        runtime.desk_titles_follow_summaries();
        let row = newest_row(&mut runtime);
        assert_eq!(
            (row.title.as_str(), row.working_line.as_deref()),
            ("what runs now?", None)
        );
        runtime.ai_settings.as_mut().unwrap().agent_summary = true;
        runtime.desk_titles_follow_summaries();
        assert_eq!(
            newest_row(&mut runtime).working_line.as_deref(),
            Some("시안 두 개 만드는 중")
        );
        let mention = runtime
            .desk_mention_threads()
            .into_iter()
            .find(|mention| mention.number == thread)
            .unwrap();
        assert_eq!(
            (mention.title.as_str(), mention.text.as_str()),
            ("봇 스레드 분석", "what runs now?")
        );

        let (_, reply) = answered(&mut runtime, tag, "A와 B 중 고를까요?");
        let news = runtime.take_thread_news();
        assert!(
            news.turns
                .iter()
                .any(|(number, turn)| *number == thread && !turn.working),
            "{news:?}"
        );
        assert_eq!(
            newest_row(&mut runtime).working_line,
            None,
            "ended with its turn"
        );
        // A working line that comes after the turn ended is not shown.
        assert!(!runtime.desk_thread_labels(vec![ThreadLabel {
            number: thread,
            working_line: Some("늦은 줄".into()),
            ..ThreadLabel::default()
        }]));
        assert!(runtime.desk_thread_labels(verdict(
            thread,
            reply,
            "A와 B 중 고르기",
            LabelEnd::Question
        )));
        let row = newest_row(&mut runtime);
        assert_eq!(row.summary.as_deref(), Some("A와 B 중 고르기"));
        assert_eq!(row.title, "봇 스레드 분석", "kept across turns");

        // Hide AI off: the row is titled by its first post again (B3).
        runtime.ai_settings.as_mut().unwrap().agent_summary = false;
        runtime.compose_desk_threads();
        assert_eq!(newest_row(&mut runtime).title, "what runs now?");
    }

    /// PRD bot-thread-analysis D-13, D-14, B3, B17: an automation's thread
    /// keeps its name and day whatever Hide AI calls it, and a deleted
    /// thread leaves the label pipeline as gone.
    #[test]
    fn an_automation_thread_keeps_its_name_and_a_deleted_thread_is_told_gone() {
        use crate::labels::worker::ThreadLabel;
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, _received, _tag) = talking(root.path());
        runtime.ai_settings = Some(hide_ai::AiSettings {
            enabled: true,
            chosen: true,
            agent_summary: true,
            ..hide_ai::AiSettings::default()
        });
        let thread = runtime.desk.threads.newest().unwrap();
        runtime.desk.threads.line_mut(thread).unwrap().opener =
            crate::model::DeskThreadOpener::Automation {
                id: "a1".into(),
                name: "아침 이슈 정리".into(),
                day: "12-10".into(),
                run: None,
            };
        assert!(runtime.desk_thread_labels(vec![ThreadLabel {
            number: thread,
            title: Some("이슈 정리".into()),
            ..ThreadLabel::default()
        }]));
        assert_eq!(newest_row(&mut runtime).title, "아침 이슈 정리 · 12-10");

        runtime.take_thread_news();
        runtime.desk_threads_leave(&[thread], seats::Close::ThreadDeleted);
        assert_eq!(runtime.take_thread_news().gone, [thread]);
    }
}
