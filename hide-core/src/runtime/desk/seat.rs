//! A seat's runner (ADR 0066, Seats): the one thread that owns the agent
//! process of one seat of Hide Bot's (engineering practice: resident
//! processes). Every ACP call of that process runs here, off the runtime
//! lock and apart from every other seat's, so a slow start (up to 90 s), an
//! end or a measure of one seat never holds another's reply, stop or card
//! (D-06). What it learns reaches the runtime as [`Report::Seat`] under a
//! short lock.
//!
//! Ownership (process.md): the worker starts at most one runner per seat
//! and is its one owner; the runner is the one owner of its process and of
//! the thread that follows its record. A process opens for a message
//! (`Send`) or ahead of one, while its box is written in (`Open`,
//! mission-132). The process ends on `End` (its seat
//! closed or was taken), when its turn crosses its cap, when it dies, and
//! with the runner, which ends on `Shutdown`, when the worker drops it on
//! `Off`. It runs in a room (docs/adr/0073), so hided's own end does not end
//! it: a runner that ends with hided leaves a process at work in its room
//! ([`SeatOrder::Leave`]), and the next hided's runner takes it over
//! ([`SeatOrder::TakeOver`]). Each process start takes a new grant
//! (`hide:desk:<grant>`), the identity its `hide` presents, revoked with the
//! process.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

use hide_desk::AdapterId;
use hide_desk::adapter;
use hide_desk::context::{self, Usage};
use hide_desk::host::{Host, MAX_DESCENDANTS, MAX_RSS_BYTES};
use hide_desk::permission;
use hide_desk::rpc::{CallError, Incoming, Message, Sink};
use hide_desk::session::{self, Choices, OpenError, Update};
use hide_holder_protocol::room::Side;
use serde_json::{Value, json};

use super::limit;
use super::own_end::{Cut, OwnTurn};
use super::take_over::Heard;
use super::worker::{OpenSessions, Report, Reporter, launch_for};
use crate::desk::left_rooms::{RoomNote, TakenRoom};
use crate::desk::{DeskCredential, DeskPlatform};
use crate::labels::worker::SightedMemoryReceipt;

/// Messages from the agent waiting for the runner; past this, reply text is
/// dropped (and logged) rather than held, while requests and answers still
/// queue, since the agent waits on them.
const MAX_QUEUED_INCOMING: usize = 4096;
/// Tool calls remembered per session for the permission request that may
/// follow one; the oldest is forgotten first.
const MAX_ANNOUNCED: usize = 256;

/// An order for one seat's process.
pub(super) enum SeatOrder {
    Send(Box<Send>),
    /// Opens the process and its session ahead of a message, while its box
    /// is written in (mission-132), sending nothing: the message that
    /// follows for the same thread, agent, profile and bot finds it open,
    /// and a new post's thread takes a process its bot's box opened.
    Open(Box<Open>),
    /// Goes on with a process at work an earlier hided left in its room.
    TakeOver(Box<TakeOver>),
    /// Gives a waiting message to the turn under way ([`session::steer`]),
    /// answered by [`SeatReport::Handed`].
    Hand(Box<Hand>),
    /// What the agent of the process that took `grant` said of `message`.
    Handed {
        grant: u64,
        message: u64,
        steered: session::Steered,
    },
    /// Ends the turn under way.
    Cancel,
    /// Answers a permission request with `outcome`.
    Answer {
        rpc_id: Value,
        outcome: Value,
    },
    SetChoice {
        config_id: String,
        value: String,
    },
    /// Ends the seat's process; the seat's next message starts a new one.
    End,
    /// Measures the process's tree and tells it ([`SeatReport::Measured`]),
    /// for the memory all seats hold together (D-07).
    Measure,
    /// A message from the agent of the process that took `grant`, numbered by
    /// the line of its room it came in.
    Incoming {
        grant: u64,
        number: u64,
        incoming: Incoming,
    },
    /// Where the agent's background work started or ended, which the
    /// session's record read found for turn `tag` ([`super::record`]).
    Background {
        tag: u64,
        line: Value,
    },
    /// The work the record of the process `grant` says its agent started
    /// and has not ended, oldest first, each time it changes
    /// ([`super::record::Record::running`]), and whether the record proves
    /// that nothing runs.
    Running {
        grant: u64,
        work: Vec<super::record::Started>,
        unlisted: super::record::Unlisted,
        idle: bool,
    },
    /// What the record of the process `grant` says its session ran with,
    /// each time it changes ([`super::record::Record::choice`]).
    Choice {
        grant: u64,
        choice: hide_session::thread::SessionChoice,
    },
    /// The record of the process `grant` says how turn `tag`, which its agent
    /// started on its own, ended: cut short by its provider, or as its
    /// adapter told ([`super::own_end`]).
    OwnEnd {
        grant: u64,
        tag: u64,
        cut: Option<Cut>,
    },
    /// The runner ends, and its process with it.
    Shutdown,
    /// The runner ends with hided: a process at work goes on in its room for
    /// the next hided, and one at rest ends.
    Leave,
}

/// A waiting message for the running turn.
pub(super) struct Hand {
    pub(super) message: u64,
    pub(super) grant: u64,
    pub(super) text: String,
    pub(super) files: Vec<String>,
    pub(super) node: Arc<dyn crate::node_access::NodeLink>,
    /// The thread's file with the message marked as given, which is on disk
    /// before the agent gets it, so a restart never sends it a second time.
    pub(super) receipt: Option<crate::latest_file::Written>,
}

impl Hand {
    /// Gives it to the turn of session `session_id`, once its mark is on
    /// disk; one that is not, or whose file is gone, is given to nobody and
    /// waits for a turn of its own, which says why.
    fn give(&self, connection: &hide_desk::rpc::Connection, session_id: &str) -> session::Steered {
        let marked = self
            .receipt
            .as_ref()
            .is_none_or(|written| written.wait(crate::latest_file::DISK_WAIT).is_ok());
        if !marked || !self.files.is_empty() && files_gone(self.node.as_ref(), &self.files) {
            return session::Steered::NotTaken;
        }
        session::steer(connection, session_id, self.message, &self.text)
    }
}

/// What a seat's runner tells the runtime of its process.
///
/// Each report names what it answers: a turn (its tag) or a process (its
/// grant). The runtime applies it only while that is still the seat's turn
/// or process, so a report of one the seat already let go changes nothing
/// of the thread sitting there now (D-06).
pub(super) enum SeatReport {
    /// The process for turn `tag` starts.
    Starting {
        tag: u64,
    },
    /// The process for turn `tag` is bound to `hide:desk:<grant>`, before
    /// its session opens, so the hooks its session start runs act as the
    /// seat (ADR 0068).
    Bound {
        tag: u64,
        grant: u64,
    },
    /// The session for turn `tag` opened in a process that acts as
    /// `hide:desk:<grant>`.
    Opened {
        tag: u64,
        adapter: AdapterId,
        session_id: String,
        resume_failed: bool,
        choices: Choices,
        /// The agent takes a message into its running turn.
        steers: bool,
        grant: u64,
    },
    /// What became of a message given to the turn under way.
    Handed {
        grant: u64,
        message: u64,
        steered: session::Steered,
    },
    /// The session did not open, or the agent refused it for its sign-in.
    /// `turn` is the turn whose message the agent never took, which ends
    /// with this report: no other report of the runner tells that turn's end.
    OpenFailed {
        adapter: AdapterId,
        error: OpenError,
        turn: u64,
    },
    /// The prompt of turn `tag` went into the agent's session, which holds
    /// its message from now, however the turn ends.
    Prompted {
        tag: u64,
    },
    Text {
        tag: u64,
        text: String,
    },
    /// What the turn's newest tool call does, sent each time that moves, so
    /// the line under the reply says it while the turn runs; none once the
    /// agent writes again. The runner alone decides it (`Running::note_step`,
    /// `Running::wrote`); the runtime shows what it is told.
    Step {
        tag: u64,
        step: Option<hide_desk::permission::Step>,
    },
    /// The subagents the calls of turn `tag` run, oldest first, sent each
    /// time they move ([`Running::note_subagent`]).
    Waited {
        tag: u64,
        subagents: Vec<crate::model::SubagentRowSnapshot>,
    },
    /// A tool call the running turn made, announced or moved, as its line
    /// keeps it (`crate::desk::kept_call`, cut here off the lock).
    Call {
        tag: u64,
        call: Value,
    },
    /// A piece of a thought the running turn showed.
    Thought {
        tag: u64,
        text: String,
    },
    /// Where the agent's background work started or ended, as its own
    /// record says (`super::record`), kept as a line
    /// (`crate::desk::kept_mark`), dated by the record.
    Background {
        tag: u64,
        line: Value,
    },
    /// The work the agent of the process `grant` still runs in the
    /// background, named by the call that started it; `idle` once its record
    /// proves that it runs none ([`super::seats::Seat::idle_since_ms`]).
    Running {
        grant: u64,
        work: crate::model::DeskRunningWork,
        idle: bool,
    },
    TurnEnded {
        tag: u64,
        outcome: TurnOutcome,
    },
    /// The agent of the process `grant` started turn `tag` on its own, with
    /// no prompt of Desk's open: it woke itself, as when background work it
    /// did not wait on ended. The turn's words and calls follow under `tag`
    /// and its end as [`SeatReport::TurnEnded`], as a prompt's do.
    OwnTurn {
        grant: u64,
        tag: u64,
        adapter: AdapterId,
        /// The line of its room it began with.
        line: u64,
    },
    /// What the room of the process `grant`, which an earlier Hide started,
    /// holds beside the turn's own words and calls, or that it is read.
    Before {
        grant: u64,
        heard: Heard,
    },
    /// A file the message names is gone (Desk's folder dropped it past its
    /// cap), so the agent was not asked; the turn ends next.
    AttachmentsGone {
        tag: u64,
    },
    /// A request the agent made, for the runtime to answer from the
    /// operator's choice or put on a card: the agent's options, the card,
    /// and whether it runs only `hide` commands.
    /// The process `grant` asks the operator before a tool call.
    Permission {
        grant: u64,
        rpc_id: Value,
        options: Vec<permission::Choice>,
        card: permission::Card,
        hide_line: bool,
    },
    /// The message carrying the bot's Memory went into its session (PRD
    /// Hide Bot 2 B25), with the receipt Memory signed for that session,
    /// for the runtime to record as a hook's session-start index is. Not a
    /// report of the seat's turn or process: the session was given the
    /// cards, whatever the seat holds when it is read.
    MemoryGiven(SightedMemoryReceipt),
    /// The memory the tree of the process `grant` holds now (D-07).
    Measured {
        grant: u64,
        rss_bytes: u64,
    },
    /// How full the context of the session the process `grant` runs for
    /// `thread` is now, as its agent last told it.
    Usage {
        grant: u64,
        thread: u64,
        usage: Usage,
    },
    /// What the model and the effort of the session the process `grant`
    /// runs for `thread` are, as its records name them and its replies prove
    /// them.
    Choice {
        grant: u64,
        thread: u64,
        choice: hide_session::thread::SessionChoice,
    },
    /// The process `grant` ended, and why. `turn` is the turn that ends
    /// with it and how, told here and nowhere else, so no order between two
    /// reports decides whether the next queued message goes; a turn started
    /// since, whose message the runner has yet to send, is not this
    /// process's.
    Ended {
        cause: EndCause,
        detail: Option<String>,
        turn: Option<TurnEnd>,
        /// The process's identity, so an end that comes after the seat
        /// ended it, or gave it to another thread, touches nothing of the
        /// seat now.
        grant: u64,
    },
}

/// Why a seat's process ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum EndCause {
    /// The runtime asked for it (`End`, `Shutdown`), or a sign-in refusal
    /// ended it to read the sign-in again.
    Asked,
    /// It died, or its connection closed.
    Crashed,
    /// Its tree crossed [`MAX_DESCENDANTS`] or [`MAX_RSS_BYTES`] at a turn's end.
    CapCrossed,
}

impl EndCause {
    /// The `desk.seat_closed` reason of an end nobody asked for.
    pub(super) fn unexpected(self) -> Option<&'static str> {
        match self {
            EndCause::Asked => None,
            EndCause::Crashed => Some("crashed"),
            EndCause::CapCrossed => Some("cap_crossed"),
        }
    }
}

/// A seat's runner as its owner, the worker, holds it: dropping it ends the
/// runner and waits for it, which ends the seat's process first.
pub(super) struct Runner {
    orders: Sender<SeatOrder>,
    /// Ends asked of the runner so far ([`SeatWorker::ends`]).
    ends: Arc<AtomicU64>,
    /// hided ends ([`SeatWorker::leaving`]).
    leaving: Arc<AtomicBool>,
    /// A `Measure` waits in the runner's channel: piled ones fold into it.
    measuring: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Runner {
    pub(super) fn start(
        seat: usize,
        platform: Arc<dyn DeskPlatform>,
        reporter: Reporter,
        open: OpenSessions,
        grants: Arc<AtomicU64>,
        tags: Arc<AtomicU64>,
    ) -> std::io::Result<Self> {
        let (orders, received) = mpsc::channel();
        let worker = SeatWorker {
            seat,
            platform,
            reporter,
            orders: orders.clone(),
            queued: Arc::new(AtomicUsize::new(0)),
            handled: 0,
            signed_out: Arc::new(AtomicBool::new(false)),
            dropped_reported: Arc::new(AtomicBool::new(false)),
            open,
            grants,
            tags,
            at: 0,
            ends: Arc::new(AtomicU64::new(0)),
            leaving: Arc::new(AtomicBool::new(false)),
            measuring: Arc::new(AtomicBool::new(false)),
            running: None,
        };
        Self::spawn(worker, received)
    }

    /// Runs `worker` on a thread of its own, reading `received`.
    fn spawn(worker: SeatWorker, received: Receiver<SeatOrder>) -> std::io::Result<Self> {
        let orders = worker.orders.clone();
        let ends = Arc::clone(&worker.ends);
        let leaving = Arc::clone(&worker.leaving);
        let measuring = Arc::clone(&worker.measuring);
        let thread = std::thread::Builder::new()
            .name(format!("hide-core-desk-seat-{}", worker.seat))
            .spawn(move || worker.run(&received))?;
        Ok(Self {
            orders,
            ends,
            leaving,
            measuring,
            thread: Some(thread),
        })
    }

    /// Hands `order` to the runner; the order back when the runner is
    /// gone (it ended on its own), which its owner treats as a runner that
    /// could not start.
    pub(super) fn send(&self, mut order: SeatOrder) -> Result<(), Box<SeatOrder>> {
        match &mut order {
            SeatOrder::End | SeatOrder::Shutdown => {
                self.ends.fetch_add(1, Ordering::SeqCst);
            }
            SeatOrder::TakeOver(over) => over.ends = self.ends.load(Ordering::SeqCst),
            SeatOrder::Send(send) => send.ends = self.ends.load(Ordering::SeqCst),
            SeatOrder::Open(open) => open.ends = self.ends.load(Ordering::SeqCst),
            // One measure answers every one asked before it.
            SeatOrder::Measure if self.measuring.swap(true, Ordering::SeqCst) => return Ok(()),
            _ => {}
        }
        self.orders.send(order).map_err(|error| Box::new(error.0))
    }

    /// Asks the runner to end, without waiting for it: its owner asks every
    /// runner first and then waits for each, so they end side by side.
    pub(super) fn stop(&self) {
        let _ = self.send(SeatOrder::Shutdown);
    }

    /// Asks the runner to end with hided, leaving a process at work, whatever
    /// order the runner is in.
    pub(super) fn leave(&self) {
        self.leaving.store(true, Ordering::SeqCst);
        let _ = self.send(SeatOrder::Leave);
    }
}

impl Drop for Runner {
    /// The runner holds a sender of its own for the agent's messages, so
    /// its channel never closes by itself: its end is said. The join waits
    /// for the order the runner is in, then the process's end
    /// (`Host::end`): an open waits up to `session::CONTROL_TIMEOUT` (90 s),
    /// a choice as long, and a file check up to 5 s.
    fn drop(&mut self) {
        self.stop();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

struct SeatWorker {
    seat: usize,
    platform: Arc<dyn DeskPlatform>,
    reporter: Reporter,
    /// The runner's own sender, for the agent's messages and its record.
    orders: Sender<SeatOrder>,
    queued: Arc<AtomicUsize>,
    /// The last line of the process's room carried out here: through it
    /// nothing need be heard again once the thread's file holds the turn.
    handled: u64,
    /// The running agent said it is signed out ([`session::sign_in_status`]),
    /// so a call it refuses then is refused for the sign-in, whatever code
    /// the refusal carries.
    signed_out: Arc<AtomicBool>,
    /// Reply text was dropped past [`MAX_QUEUED_INCOMING`] and logged once.
    dropped_reported: Arc<AtomicBool>,
    /// The agent of each seat whose session is open, this seat's entry
    /// written here.
    open: OpenSessions,
    grants: Arc<AtomicU64>,
    /// Desk's turn tags, which the runtime takes for a message's turn and
    /// this runner for a turn the agent starts on its own, so no two turns
    /// share one.
    tags: Arc<AtomicU64>,
    /// The line of the room being read, or read last.
    at: u64,
    /// Counts the ends asked of the runner, bumped as each is handed to it:
    /// a `Send` handed over before an end ([`Send::ends`] behind this count)
    /// is a turn the runtime gave up, so it opens nothing, and a process it
    /// opened ends at once, told and prompted nothing. An early exit only:
    /// the runtime's own check of each report against the seat's turn and
    /// grant is the rule.
    ends: Arc<AtomicU64>,
    /// hided ends: an order under way that an end cuts short leaves its
    /// process, which the next hided takes over, in place of ending it.
    leaving: Arc<AtomicBool>,
    measuring: Arc<AtomicBool>,
    running: Option<Running>,
}

/// A message for the seat's process, as the runtime starts its turn.
pub(super) struct Send {
    pub receipt: Option<crate::latest_file::Written>,
    pub tag: u64,
    /// The id its prompt goes to the agent under: when the turn started, as
    /// its mark on disk says (`ThreadTurn::at_ms`).
    pub prompt: u64,
    /// The thread the message is in: a process runs one thread's session,
    /// so a message of another thread ends it first (D-08).
    pub thread: u64,
    pub adapter: AdapterId,
    pub text: String,
    /// Only a draft has an initial prefix from a different conversation.
    pub carried: Option<String>,
    /// The other threads a new session is told of (D-04).
    pub recent: hide_desk::Recent,
    pub resume: Option<String>,
    /// `resume` was told older instructions than the current ones, which
    /// its next ordinary message carries (`hide_desk::Guide::replacing`).
    pub retell: bool,
    pub model: Option<String>,
    pub effort: Option<String>,
    /// The agent and the profile its thread's session opens in
    /// (mission-132), resolved as a pane's start is
    /// (`crate::launch::resolve`) when the process opens.
    pub profile: Box<crate::launch::Request>,
    /// Where the session answers, as the thread's line says: its bot's
    /// lasting conversation or work thread `thread` (mission-163 fix ①).
    pub place: hide_desk::Place,
    /// Where Settings › Bots puts each task's work (B19).
    pub placement: hide_desk::Placement,
    /// Whether the message runs one of the agent's commands, which goes
    /// with nothing before it; the core decides it from the agent's list.
    pub kind: hide_desk::commands::Kind,
    /// The files `text` names (PRD desk-2-ui B41), each looked for on
    /// `node` before the agent is asked.
    pub files: Vec<String>,
    /// The core's own node, which checks the files and reads the session's
    /// record ([`super::record`]).
    pub node: Arc<dyn crate::node_access::NodeLink>,
    /// The runner's count of ends asked when the message was handed to it,
    /// which [`Runner::send`] writes over what the runtime put here: an end
    /// asked after it means the runtime gave the turn up.
    pub ends: u64,
    /// What the thread's bot gives its session (PRD Hide Bot 2 D-09, D-17).
    pub bot: Box<SeatBot>,
}

impl Send {
    /// What its process opens with when none runs for it.
    fn opening(&self) -> Open {
        Open {
            tag: self.tag,
            thread: Some(self.thread),
            adapter: self.adapter,
            carried: self.carried.clone(),
            recent: self.recent.clone(),
            resume: self.resume.clone(),
            retell: self.retell,
            model: self.model.clone(),
            effort: self.effort.clone(),
            profile: self.profile.clone(),
            node: Arc::clone(&self.node),
            ends: self.ends,
            bot: self.bot.clone(),
        }
    }
}

/// What a seat's process opens its session with, for a message's turn
/// ([`Send::opening`]) or ahead of one (`SeatOrder::Open`, mission-132), as
/// [`Send`]'s fields of the same names say.
pub(super) struct Open {
    pub tag: u64,
    /// The thread whose session opens; none for a new post's, whose thread
    /// is made when it is sent and takes the process then.
    pub thread: Option<u64>,
    pub adapter: AdapterId,
    pub carried: Option<String>,
    pub recent: hide_desk::Recent,
    pub resume: Option<String>,
    pub retell: bool,
    pub model: Option<String>,
    pub effort: Option<String>,
    pub profile: Box<crate::launch::Request>,
    pub node: Arc<dyn crate::node_access::NodeLink>,
    pub ends: u64,
    pub bot: Box<SeatBot>,
}

/// A process at work an earlier hided left in its room, for the seat of its
/// thread to go on with.
pub(super) struct TakeOver {
    pub tag: u64,
    pub prompt: Began,
    /// When the turn started: what its agent's record says of before is no
    /// part of it.
    pub since_ms: u64,
    pub taken: TakenRoom,
    pub node: Arc<dyn crate::node_access::NodeLink>,
    /// As [`Send::ends`].
    pub ends: u64,
}

/// How a turn began, by which its room tells it from the ones before it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Began {
    /// With the prompt that went under this id.
    Prompt(u64),
    /// By its agent itself, with this line of the room.
    Own(u64),
    /// None is under way: every turn up to this line of the room is over and
    /// kept. What comes after began with no Hide there.
    Before(u64),
}

/// What a turn takes from its thread's bot.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct SeatBot {
    /// The made bot whose own folder its sessions open in, made here if it
    /// is not there yet and refused when it is not the bot's own
    /// (`desk::bots::bot_folder`); none for the default bot, whose sessions
    /// open in Desk's own working folder.
    pub made: Option<String>,
    /// What the bot adds to a new session's first message.
    pub brief: hide_desk::BotBrief,
    /// Where the bot's Memory is read for a new session's first message,
    /// while it is on, for an agent whose hooks give no Memory: the hooks
    /// of any other give it (ADR 0068).
    pub memory: Option<SeatMemory>,
}

/// The bot's Memory a new session reads (PRD Hide Bot 2 B25): its folder as
/// a Memory project, in the store at `database`.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct SeatMemory {
    pub database: PathBuf,
    pub node: crate::node::NodeId,
    /// The bot's id, which names its cards in the index (`b3:m12`), apart
    /// from its project's that the seat's hooks give (`m12`).
    pub bot: String,
    /// The project the bot's Memory was turned on as, read as it is, never
    /// by the folder's path again (review round 1).
    pub memory: crate::desk::bots::BotMemory,
}

/// The longest a new session waits for its bot's Memory, as an agent's own
/// session-start hook does; past it the session starts without it.
const MEMORY_READ: std::time::Duration = std::time::Duration::from_secs(2);

impl SeatMemory {
    /// What the bot's Memory gives session `session_id` of `adapter`, as
    /// the receipt of its start the runtime records once the session holds
    /// it ([`SeatReport::MemoryGiven`]); none when it holds nothing or
    /// cannot be read in time.
    fn given(&self, adapter: AdapterId, session_id: &str) -> Option<SightedMemoryReceipt> {
        let text = self.context(adapter, session_id)?;
        Some(SightedMemoryReceipt {
            context_reset: false,
            provider: adapter.as_str().to_owned(),
            session_id: session_id.to_owned(),
            // The folder the session runs in is the bot's Memory project's.
            cwd: self.memory.root.clone(),
            // The brief opens the session, before any event it stores, as
            // an agent's own session-start index does; a guide told again
            // to a resumed session is named there too, and is the same
            // receipt when its cards are the same.
            offset: 0,
            text,
        })
    }

    /// The index and receipt the bot's Memory renders for a session start.
    fn context(&self, adapter: AdapterId, session_id: &str) -> Option<String> {
        self.context_at(adapter, session_id, std::time::Instant::now)
    }

    fn context_at(
        &self,
        adapter: AdapterId,
        session_id: &str,
        now: impl Fn() -> std::time::Instant + std::marker::Send + Clone + 'static,
    ) -> Option<String> {
        let until = now() + MEMORY_READ;
        let identity = self
            .memory
            .identity(&self.node)
            .inspect_err(|error| {
                crate::diagnostic!(json!({
                    "component": "desk", "kind": "desk.bot_memory_unread",
                    "error": error,
                }));
            })
            .ok()?;
        hide_memory::hook::context_until(
            &self.database,
            &identity,
            hide_memory::hook::HookRequest {
                runtime_id: adapter.as_str(),
                event: hide_memory::hook::HookEvent::SessionStart,
                session_id,
                prompt: None,
                card_owner: Some(&self.bot),
            },
            move || now() >= until,
        )
        .context
    }
}

/// What a report answers, which the runtime checks against its seat first.
pub(super) enum Answers {
    /// The open ordered for the turn with this tag, or by a preload with
    /// this tag (`Seat::opening`).
    Open(u64),
    /// The process that took this grant.
    Process(u64),
}

impl SeatReport {
    /// The turn, open or process the report answers; none for a report of a
    /// turn's words or end, which its own arm matches against the turn (a
    /// `Background` line also against the turns that just ended).
    pub(super) fn answers(&self) -> Option<Answers> {
        match self {
            SeatReport::Starting { tag }
            | SeatReport::Bound { tag, .. }
            | SeatReport::Opened { tag, .. } => Some(Answers::Open(*tag)),
            SeatReport::OpenFailed { turn, .. } => Some(Answers::Open(*turn)),
            SeatReport::Permission { grant, .. }
            | SeatReport::Measured { grant, .. }
            | SeatReport::Usage { grant, .. }
            | SeatReport::Choice { grant, .. }
            | SeatReport::Running { grant, .. }
            | SeatReport::OwnTurn { grant, .. }
            | SeatReport::Before { grant, .. }
            | SeatReport::Handed { grant, .. }
            | SeatReport::Ended { grant, .. } => Some(Answers::Process(*grant)),
            _ => None,
        }
    }
}

/// A turn's end that a process's end tells.
pub(super) struct TurnEnd {
    pub tag: u64,
    pub outcome: TurnOutcome,
}

pub(super) enum TurnOutcome {
    Done,
    /// The agent ended it as done without a word to the person. Whether that
    /// leaves a message unanswered is the runtime's to say.
    Silent,
    Cancelled,
    /// The turn failed, with the agent's own one-line reason when it gave
    /// one (a provider's refusal, a model it cannot reach), which the
    /// operator can act on; the rest is in the diagnostic log.
    Failed(Option<String>),
    /// The turn failed because the agent's account has no usage left, with
    /// the agent's own words of it.
    Limited(Option<String>, limit::Limit),
    /// The process ended under it.
    Ended,
}

/// The longest reason a failed turn shows: one line of the agent's error.
const MAX_REASON_CHARS: usize = 200;

/// What a failed turn shows: the agent's own error message, first line,
/// when the agent answered with one. A call that got no answer, or a stream
/// that ended, names nothing the operator can act on (design rule 13).
fn reason(error: &CallError) -> Option<String> {
    let CallError::Rejected(rejected) = error else {
        return None;
    };
    first_line(&rejected.message)
}

/// How a turn `adapter` answered with `error` ended: past its account's
/// limit when the refusal says so, with the agent's own words of it, else as
/// a failure. `opens` is when the account opens, where the agent told that
/// apart from the refusal.
fn failure(adapter: AdapterId, error: &CallError, opens: Option<u64>) -> TurnOutcome {
    let now_ms = crate::links::now_ms();
    let CallError::Rejected(rejected) = error else {
        return TurnOutcome::Failed(None);
    };
    let zone = jiff::tz::TimeZone::system();
    let Some(refused) = limit::refused(adapter, rejected, now_ms, &zone) else {
        return TurnOutcome::Failed(reason(error));
    };
    let words = limit::words(rejected)
        .and_then(first_line)
        .or_else(|| reason(error));
    let opens_at_unix_ms = refused
        .opens_at_unix_ms
        .or(opens.filter(|opens| *opens > now_ms));
    TurnOutcome::Limited(
        words,
        limit::Limit {
            opens_at_unix_ms,
            ..refused
        },
    )
}

/// The first line of the agent's own words with any text in it, at most
/// [`MAX_REASON_CHARS`], ending with `…` when cut.
fn first_line(words: &str) -> Option<String> {
    let line = words.lines().map(str::trim).find(|line| !line.is_empty())?;
    if line.chars().count() <= MAX_REASON_CHARS {
        return Some(line.to_owned());
    }
    let kept: String = line.chars().take(MAX_REASON_CHARS - 1).collect();
    Some(format!("{}…", kept.trim_end()))
}

/// The work of each kind a thread's row names at most; the rest it counts
/// (`DeskRunningWork`), so the row stays small whatever the record holds.
const MAX_NAMED_RUNNING: usize = 64;

/// The work still running, counted and named as a pane row counts and names
/// its subagents (`crate::sidebar::running_subagents`): a subagent by what
/// it was asked to do and the agent's name for its kind, a command or a
/// watch by its command, each from the call that started it while the
/// session remembers it, else from what the record says of it; subagents and
/// the rest apart, as the tray's line counts them, each counted whole and
/// named oldest first up to [`MAX_NAMED_RUNNING`], and the work the record
/// counts unlisted counted with its kind.
fn running_work(
    work: &[super::record::Started],
    unlisted: super::record::Unlisted,
    announced: &HashMap<String, Value>,
) -> crate::model::DeskRunningWork {
    use hide_agent_hooks::report::{SUBAGENT_TASK_LIMIT, subagent_words};
    // What the record counts and lists nowhere is counted here too, named
    // by no row.
    let mut named = crate::model::DeskRunningWork {
        subagents: unlisted.subagents,
        background: unlisted.other,
        ..Default::default()
    };
    for started in work {
        let call = started.call.as_deref().and_then(|id| announced.get(id));
        let input = |key: &str| {
            call.and_then(|call| call.pointer(&format!("/rawInput/{key}")))
                .and_then(Value::as_str)
        };
        let title = call
            .and_then(|call| call.get("title"))
            .and_then(Value::as_str);
        let subagent = started.kind.as_deref() == Some("subagent");
        let said = started.description.as_deref();
        let row = match subagent {
            true => subagent_row(&started.id, call, said, started.at_ms),
            false => crate::model::SubagentRowSnapshot {
                id: started.id.clone(),
                kind: None,
                task: [input("command"), said, input("description"), title]
                    .into_iter()
                    .flatten()
                    .find_map(|text| subagent_words(text, SUBAGENT_TASK_LIMIT)),
                started_unix_ms: started.at_ms,
            },
        };
        let (count, rows) = if subagent {
            (&mut named.subagents, &mut named.subagent_rows)
        } else {
            (&mut named.background, &mut named.background_rows)
        };
        *count = count.saturating_add(1);
        if rows.len() < MAX_NAMED_RUNNING {
            rows.push(row);
        }
    }
    named
}

/// A subagent as a pane row names one, by `call`, the call that started it:
/// what it was asked to do and the agent's name for its kind, else what the
/// record said of it.
fn subagent_row(
    id: &str,
    call: Option<&Value>,
    said: Option<&str>,
    at: Option<u64>,
) -> crate::model::SubagentRowSnapshot {
    use hide_agent_hooks::report::{SUBAGENT_KIND_LIMIT, SUBAGENT_TASK_LIMIT, subagent_words};
    let word = |pointer: &str| {
        call.and_then(|call| call.pointer(pointer))
            .and_then(Value::as_str)
    };
    crate::model::SubagentRowSnapshot {
        id: id.to_owned(),
        kind: word("/rawInput/subagent_type")
            .and_then(|kind| subagent_words(kind, SUBAGENT_KIND_LIMIT)),
        task: [
            word("/rawInput/description"),
            said,
            word("/rawInput/prompt"),
            word("/title"),
        ]
        .into_iter()
        .flatten()
        .find_map(|text| subagent_words(text, SUBAGENT_TASK_LIMIT)),
        started_unix_ms: at,
    }
}

/// `work` with the subagents the running turn's own calls run beside what the
/// record lists ([`Running::note_subagent`]): each counted, and named oldest
/// first up to [`MAX_NAMED_RUNNING`].
pub(super) fn with_waited(
    mut work: crate::model::DeskRunningWork,
    waited: &[crate::model::SubagentRowSnapshot],
) -> crate::model::DeskRunningWork {
    if !waited.is_empty() {
        work.subagents = work
            .subagents
            .saturating_add(u32::try_from(waited.len()).unwrap_or(u32::MAX));
        work.subagent_rows.extend_from_slice(waited);
        work.subagent_rows.sort_by_key(|row| row.started_unix_ms);
        work.subagent_rows.truncate(MAX_NAMED_RUNNING);
    }
    work
}

/// An open the agent refused, as Desk reads it: one from an agent that
/// said it is signed out is a sign-in refusal (B6), whatever it answered.
fn open_refusal(error: OpenError, signed_out: bool) -> OpenError {
    match error {
        OpenError::Failed(_) if signed_out => OpenError::Login,
        other => other,
    }
}

/// The seat's process and its session.
struct Running {
    host: Host,
    /// The identity this process acts as (`hide:desk:<grant>`).
    grant: u64,
    adapter: AdapterId,
    /// The profile the process runs with, as its start named it.
    profile: hide_agent_adapter::ProfileId,
    /// The thread whose session runs; none for a process its bot's box
    /// opened for a new post, until that post's thread takes it.
    thread: Option<u64>,
    /// The made bot whose folder and brief it opened with; none for the
    /// default bot.
    made: Option<String>,
    session_id: String,
    /// Its agent takes a message into the running turn ([`session::steers`]).
    steers: bool,
    credential: DeskCredential,
    /// The tool calls the session announced, by id.
    announced: HashMap<String, Value>,
    announced_order: Vec<String>,
    /// Each listed model's context window, kept only for an agent that
    /// tells its context in a prompt's answer
    /// ([`AdapterId::context_in_reply`]).
    windows: Option<context::Windows>,
    /// When the account it runs on opens again, as its adapter told it
    /// ahead of the refusal ([`limit::told_opens`]).
    opens_at_unix_ms: Option<u64>,
    /// The running turn, its reply and its tool calls; it owns only what
    /// arrived after its prompt went out, so a `session/load`'s replay still
    /// waiting in the channel is no turn's.
    turn: session::TurnReader,
    /// Work the agent did with no turn running, which its adapter tells no
    /// end of, was logged: once per process.
    unprompted_logged: bool,
    /// What this session has been told of Desk's guide and the work
    /// placement, which decides how each message goes to it.
    guide: hide_desk::Guide,
    /// The receipt of the bot's Memory the guide carries, until the message
    /// carrying it goes into the session ([`SeatReport::MemoryGiven`]).
    memory: Option<SightedMemoryReceipt>,
    /// What the next hided is told of its room.
    note: RoomNote,
    /// The folder its session opened in: Desk's working folder, or its
    /// bot's (PRD Hide Bot 2 D-17).
    work: PathBuf,
    /// The thread that reads the session's own record, for an agent whose
    /// record writes where its background work ended, through `node`, the
    /// core's own, as the last message carried it.
    record: Option<super::record::Follow>,
    node: Option<Arc<dyn crate::node_access::NodeLink>>,
    /// When the running turn's prompt went out: the record's marks written
    /// before it are no turn's.
    since_ms: u64,
    /// The turn the agent started on its own that runs, or that its adapter
    /// ended and its record has yet to say how ([`SeatOrder::OwnEnd`]).
    own: Option<OwnTurn>,
    /// When the last turn ended.
    rested_ms: u64,
    /// The last line of what the running turn wrote.
    last_line: String,
    /// The running turn's newest call, by id, and the step last sent for
    /// it as `Report::Step`: an update of an older call never moves it, and
    /// the agent writing forgets it, so the next call is told even when it
    /// does the same kind of thing.
    now: Option<Now>,
    /// The subagents the running turn's calls run.
    waited: Waited,
}

/// The subagents the calls of turn `tag` run, oldest first, each named by its
/// call's id ([`Running::note_subagent`]).
#[derive(Debug, Default)]
struct Waited {
    tag: u64,
    subagents: Vec<crate::model::SubagentRowSnapshot>,
}

/// What [`Running::note_subagent`] answers: the turn's list, and whether the
/// call that moved it left its subagent running behind it.
#[derive(Debug, PartialEq)]
struct WaitedMoved {
    tag: u64,
    subagents: Vec<crate::model::SubagentRowSnapshot>,
    left: bool,
}

/// The call the line under Desk's reply speaks of, and what it was told.
#[derive(Debug, PartialEq)]
struct Now {
    tag: u64,
    id: String,
    step: hide_desk::permission::Step,
}

impl SeatWorker {
    fn run(mut self, received: &Receiver<SeatOrder>) {
        while let Ok(order) = received.recv() {
            if self.reporter.gone() {
                self.leave();
                break;
            }
            if !self.handle(order) {
                break;
            }
        }
        self.end_process();
    }

    /// Carries out `order`; false once the runner is to end.
    fn handle(&mut self, order: SeatOrder) -> bool {
        match order {
            SeatOrder::Send(send) => self.send(*send),
            SeatOrder::Open(open) => {
                if !self.given_up(open.ends) {
                    self.ready(&open);
                }
            }
            SeatOrder::TakeOver(over) => self.take_over(*over),
            SeatOrder::Hand(hand) => self.hand(*hand),
            SeatOrder::Handed {
                grant,
                message,
                steered,
            } => self.tell(SeatReport::Handed {
                grant,
                message,
                steered,
            }),
            SeatOrder::Cancel => {
                if let Some(running) = &self.running
                    && running.turn.running().is_some()
                {
                    let _ = session::cancel(running.host.connection(), &running.session_id);
                }
                // No prompt is answered for a turn the agent started on its
                // own, so its stop ends it here; what the agent still sends
                // of the stopped work belongs to no turn.
                self.own_turn_stopped();
            }
            SeatOrder::Answer { rpc_id, outcome } => {
                if let Some(running) = &self.running {
                    let _ = running.host.connection().respond(&rpc_id, outcome);
                }
            }
            SeatOrder::SetChoice { config_id, value } => self.set_choice(&config_id, &value),
            SeatOrder::End => self.end_process(),
            SeatOrder::Shutdown => return false,
            SeatOrder::Leave => {
                self.leave();
                return false;
            }
            SeatOrder::Measure => {
                self.measuring.store(false, Ordering::SeqCst);
                self.measure();
            }
            SeatOrder::Incoming {
                grant,
                number,
                incoming,
            } => {
                self.queued.fetch_sub(1, Ordering::SeqCst);
                // A process the seat already ended still has messages on
                // their way, its reader's close among them, which can come
                // after the next process opened: they are not the running
                // one's (a seat handed to another thread ends one process
                // and opens the next within one pair of orders).
                if self
                    .running
                    .as_ref()
                    .is_some_and(|running| running.grant == grant)
                {
                    self.incoming(number, incoming);
                    self.handled = number;
                }
            }
            SeatOrder::Background { tag, line } => {
                self.tell(SeatReport::Background { tag, line });
            }
            SeatOrder::Running {
                grant,
                work,
                unlisted,
                idle,
            } => {
                // A list of a process the seat already ended is no one's.
                let Some(running) = self
                    .running
                    .as_mut()
                    .filter(|running| running.grant == grant)
                else {
                    return true;
                };
                // A subagent the record lists now is its own to end.
                let waited = running.waited.subagents.len();
                running.waited.subagents.retain(|row| {
                    !work
                        .iter()
                        .any(|started| started.call.as_deref() == Some(row.id.as_str()))
                });
                let waited = (running.waited.subagents.len() != waited)
                    .then(|| (running.waited.tag, running.waited.subagents.clone()));
                let work = running_work(&work, unlisted, &running.announced);
                let named = match work.named() {
                    true => work.clone(),
                    false => crate::model::DeskRunningWork::default(),
                };
                if running.note.running != named {
                    running.note.running = named;
                    running.noted(self.seat);
                }
                self.tell(SeatReport::Running { grant, work, idle });
                // Told after the list it moved to, so it is never in neither.
                if let Some((tag, subagents)) = waited {
                    self.tell(SeatReport::Waited { tag, subagents });
                }
            }
            SeatOrder::Choice { grant, choice } => {
                // A choice of a process the seat already ended is no one's.
                if let Some(thread) = self
                    .running
                    .as_ref()
                    .filter(|running| running.grant == grant)
                    .and_then(|running| running.thread)
                {
                    self.tell(SeatReport::Choice {
                        grant,
                        thread,
                        choice,
                    });
                }
            }
            SeatOrder::OwnEnd { grant, tag, cut } => self.own_turn_read(grant, tag, cut),
        }
        true
    }

    /// Tells the runtime what this seat's process did.
    fn tell(&self, report: SeatReport) {
        self.reporter.report(Report::Seat(self.seat, report));
    }

    /// Whether an end was asked of the runner after an order stamped with
    /// `ends` was handed to it.
    fn given_up(&self, ends: u64) -> bool {
        self.ends.load(Ordering::SeqCst) != ends
    }

    /// Whether an end was asked after the message of `send` was handed over,
    /// which goes no further. As hided ends, the room of its thread stays: it
    /// says that the agent never got the message, so the next hided gives it
    /// again.
    fn unsent(&mut self, send: &Send) -> bool {
        if !self.given_up(send.ends) {
            return false;
        }
        let own = |running: &Running| running.thread == Some(send.thread);
        if self.leaving() && self.running.as_ref().is_some_and(own) {
            self.leave_room();
        }
        true
    }

    fn leaving(&self) -> bool {
        self.leaving.load(Ordering::SeqCst)
    }

    fn send(&mut self, send: Send) {
        if self.unsent(&send) {
            return;
        }
        if !send.files.is_empty() && files_gone(send.node.as_ref(), &send.files) {
            self.tell(SeatReport::AttachmentsGone { tag: send.tag });
            self.tell(SeatReport::TurnEnded {
                tag: send.tag,
                outcome: TurnOutcome::Cancelled,
            });
            return;
        }
        let ready = self.ready(&send.opening());
        if self.unsent(&send) || !ready {
            return;
        }
        // The turn's mark is on disk before its agent hears of it, so an end
        // of Hide from here on finds the turn (ADR 0074).
        // The write goes on while the session opens.
        if let Some(receipt) = &send.receipt
            && let Err(reason) = receipt.wait(crate::latest_file::DISK_WAIT)
        {
            crate::diagnostic!(serde_json::json!({
                "component":"desk", "kind":"desk.turn_unsaved", "thread":send.thread, "code":reason
            }));
            self.tell(SeatReport::TurnEnded {
                tag: send.tag,
                outcome: TurnOutcome::Failed(None),
            });
            return;
        }
        let history = if send.kind == hide_desk::commands::Kind::Message
            && self
                .running
                .as_ref()
                .is_some_and(|r| r.guide.needs_handover())
        {
            self.reporter.handover(send.thread, send.tag)
        } else {
            None
        };
        if self.unsent(&send) {
            return;
        }
        let Some(running) = &mut self.running else {
            return;
        };
        // This thread's own words with the agent before, else what the
        // lasting conversation handed it, each told for what it is.
        let carried = history
            .map(hide_desk::Carried::Before)
            .or(send.carried.map(hide_desk::Carried::Conversation));
        if let Some(carried) = carried {
            running.guide.handover(carried, send.recent);
        }
        let text = running
            .guide
            .message(send.place, send.placement, send.kind, &send.text);
        running.node = Some(Arc::clone(&send.node));
        running.since_ms = crate::links::now_ms();
        let connection = running.host.connection();
        // What was said until now is on disk with this turn's mark: the room
        // need not keep it.
        let _ = connection.taken(self.handled);
        let from = connection.next_line();
        match session::prompt(
            connection,
            &running.session_id,
            &text,
            send.prompt,
            send.tag,
        ) {
            Ok(()) => {
                running.turn.start(send.tag, from);
                running.own_turn(None);
                // The session holds the message now, and with the guide the
                // bot's Memory, however the turn ends.
                let given = running
                    .guide
                    .carried_guide()
                    .then(|| running.memory.take())
                    .flatten();
                self.tell(SeatReport::Prompted { tag: send.tag });
                if let Some(given) = given {
                    self.tell(SeatReport::MemoryGiven(given));
                }
            }
            Err(error) => {
                self.turn_failed(send.adapter, &error);
                let ended = TurnEnd {
                    tag: send.tag,
                    outcome: TurnOutcome::Failed(reason(&error)),
                };
                if matches!(error, CallError::Closed(_)) {
                    self.end_process_with(EndCause::Crashed, None, Some(ended));
                } else {
                    let past_cap = self.past_cap();
                    self.turn_ended(ended.tag, ended.outcome, past_cap);
                }
            }
        }
    }

    /// Gives a waiting message to the turn under way. Its mark reaching the
    /// disk, the look at its files and the agent's word can each take a
    /// while, so a thread of its own waits for them (one per seat at most,
    /// each wait bounded) while the turn's messages, a stop and a card's
    /// answer still go through here.
    fn hand(&mut self, hand: Hand) {
        let ready = self
            .running
            .as_ref()
            .filter(|running| running.grant == hand.grant)
            .filter(|running| running.turn.running().is_some() && running.turn.own().is_none());
        let not_taken = SeatOrder::Handed {
            grant: hand.grant,
            message: hand.message,
            steered: session::Steered::NotTaken,
        };
        let Some(running) = ready else {
            let _ = self.orders.send(not_taken);
            return;
        };
        let connection = Arc::clone(running.host.connection());
        let session_id = running.session_id.clone();
        let (grant, message) = (hand.grant, hand.message);
        let given = move || hand.give(&connection, &session_id);
        if !self.hear_steered(grant, message, given) {
            let _ = self.orders.send(not_taken);
        }
    }

    /// Has a thread of its own wait for `word`, the agent's on `message`;
    /// whether it does.
    fn hear_steered(
        &self,
        grant: u64,
        message: u64,
        word: impl FnOnce() -> session::Steered + std::marker::Send + 'static,
    ) -> bool {
        let orders = self.orders.clone();
        let started = std::thread::Builder::new()
            .name("hide-desk-steer".into())
            .spawn(move || {
                let steered = word();
                let _ = orders.send(SeatOrder::Handed {
                    grant,
                    message,
                    steered,
                });
            });
        if let Err(error) = &started {
            crate::diagnostic!(json!({
                "component": "desk",
                "kind": "desk.steer_unstarted",
                "error": error.to_string(),
            }));
        }
        started.is_ok()
    }

    /// Makes a process run for `open`, as its first message or ahead of it;
    /// whether one does. A process runs one thread's session of one agent
    /// in one profile for one bot; it never deletes a session, so the
    /// thread it leaves loads it again (D-08), and a thread switched to
    /// another profile opens a new one in that profile's account
    /// (mission-132). A process its bot's box opened for a new post, before
    /// its thread was made, is that thread's once the thread's first
    /// message comes.
    fn ready(&mut self, open: &Open) -> bool {
        if self
            .running
            .as_ref()
            .is_some_and(|running| !running.serves(open))
        {
            self.end_process();
        }
        if let Some(running) = &mut self.running {
            if running.thread.is_none() && open.thread.is_some() {
                running.thread = open.thread;
                running.note.thread = open.thread;
                running.noted(self.seat);
            }
            if open.retell {
                running.prepare_guide(open, false);
            }
            return true;
        }
        self.tell(SeatReport::Starting { tag: open.tag });
        match self.open(open) {
            Ok((running, resume_failed, choices)) => {
                self.start_opened(open, running, resume_failed, choices)
            }
            Err(error) => {
                self.tell(SeatReport::OpenFailed {
                    adapter: open.adapter,
                    error,
                    turn: open.tag,
                });
                false
            }
        }
    }

    /// Makes the process `open` started the running one and tells the
    /// runtime, unless an end was asked after `open`'s order was handed
    /// over: then it ends at once, told and prompted nothing.
    fn start_opened(
        &mut self,
        send: &Open,
        mut running: Running,
        resume_failed: bool,
        choices: Choices,
    ) -> bool {
        if self.given_up(send.ends) {
            self.running = Some(running);
            // As hided ends, its message's order decides (`unsent`), and one
            // opened ahead of a message rests.
            if !self.leaving() {
                self.end_process();
            }
            return false;
        }
        running.noted(self.seat);
        let fresh = send.resume.is_none() || resume_failed;
        if fresh || send.retell {
            running.prepare_guide(send, fresh);
        }
        self.tell(SeatReport::Opened {
            tag: send.tag,
            adapter: send.adapter,
            session_id: running.session_id.clone(),
            resume_failed,
            choices,
            steers: running.steers,
            grant: running.grant,
        });
        self.open
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(self.seat, send.adapter);
        self.running = Some(running);
        // A new process counts toward the memory every seat holds from its
        // start (D-07).
        self.measure();
        true
    }

    /// Starts the seat's process for `send.adapter` and opens its session,
    /// then applies the chosen model and effort.
    fn open(&mut self, send: &Open) -> Result<(Running, bool, Choices), OpenError> {
        let adapter = send.adapter;
        let places = self.platform.places();
        let grant = self.grants.fetch_add(1, Ordering::SeqCst) + 1;
        // The thread's profile as its machine answers for it now, by the
        // one reading a pane's start takes (`launch::resolve`): a profile
        // gone, being removed or refused there stops the turn with why,
        // never opening in another account (mission-132).
        let resolved =
            crate::launch::resolve(Some(send.node.as_ref()), &send.profile).map_err(|refusal| {
                // A pane's refusal advises another start; a thread's way out
                // is another profile in its own box.
                OpenError::Failed(match send.profile.profile() {
                    Some((_, name)) if refusal.code == crate::launch::PROFILE_GONE => format!(
                        "{}'s profile {name} is gone; pick another profile in this thread's box",
                        adapter.label()
                    ),
                    _ => refusal.detail,
                })
            })?;
        // The account the profile runs in, whose folder its session's record
        // is written to.
        let account = crate::launch::LaunchProfile::account_of(resolved.record().as_ref());
        let profiled = resolved.desk_run().map_err(OpenError::Failed)?;
        let house = self.platform.house().map_err(OpenError::Failed)?;
        // Two agents never open one session: what is left of the thread's
        // last one is gone before this one starts.
        if let Some(thread) = send.thread {
            end_left(&house.rooms, thread).map_err(OpenError::Failed)?;
        }
        let credential = self.platform.issue(grant).map_err(OpenError::Failed)?;
        let launch = match launch_for(
            adapter,
            &places,
            Some(&credential.reference),
            profiled.as_ref(),
        ) {
            Ok((launch, _)) => launch,
            Err(error) => {
                self.platform.revoke(&credential);
                return Err(error);
            }
        };
        self.signed_out.store(false, Ordering::SeqCst);
        self.handled = 0;
        let mut note = RoomNote {
            thread: send.thread,
            grant,
            nonce: credential.nonce.clone(),
            adapter,
            profile: send.profile.target.profile.clone(),
            account: account.clone(),
            made: send.bot.made.clone(),
            session: None,
            steers: false,
            loads: false,
            windows: None,
            running: Default::default(),
            over: None,
        };
        let host = match Host::start(&house, &launch, note.written(), self.sink(grant)) {
            Ok(host) => host,
            Err(error) => {
                self.platform.revoke(&credential);
                return Err(OpenError::Failed(format!(
                    "the process did not start: {error}"
                )));
            }
        };
        let close = |platform: &Arc<dyn DeskPlatform>, host: Host, error: OpenError| {
            let tail = host.end().unwrap_or_default();
            platform.revoke(&credential);
            match error {
                OpenError::Failed(detail) if !tail.is_empty() && !detail.contains(&tail) => {
                    OpenError::Failed(format!("{detail}: {tail}"))
                }
                other => other,
            }
        };
        if let Err(error) = self.platform.bind(&credential, host.pid(), host.started()) {
            return Err(close(&self.platform, host, OpenError::Failed(error)));
        }
        self.tell(SeatReport::Bound {
            tag: send.tag,
            grant,
        });
        let work = match self.work_dir(send.bot.made.as_deref()) {
            Ok(work) => work,
            Err(error) => return Err(close(&self.platform, host, OpenError::Failed(error))),
        };
        let opened = match session::open(host.connection(), &work, send.resume.as_deref()) {
            Ok(opened) => opened,
            Err(error) => {
                let error = open_refusal(error, self.signed_out.load(Ordering::SeqCst));
                return Err(close(&self.platform, host, error));
            }
        };
        let mut choices = opened.choices.clone();
        for (choice, wanted) in [
            (opened.choices.model.as_ref(), send.model.as_deref()),
            (opened.choices.effort.as_ref(), send.effort.as_deref()),
        ] {
            if let (Some(choice), Some(wanted)) = (choice, wanted)
                && choice.current.as_deref() != Some(wanted)
                && choice.values.iter().any(|(id, _)| id == wanted)
                && let Ok(answer) = session::set_choice(
                    host.connection(),
                    &opened.session_id,
                    &choice.config_id,
                    wanted,
                )
            {
                merge_choices(&mut choices, answer);
            }
        }
        let record = self.follow_record(adapter, &opened.session_id, &work, account, grant);
        let windows = adapter.context_in_reply().then_some(opened.windows);
        note.session = Some(opened.session_id.clone());
        note.steers = opened.steers;
        note.loads = opened.loads;
        note.windows.clone_from(&windows);
        let opened_at = host.connection().next_line();
        Ok((
            Running {
                host,
                grant,
                adapter,
                profile: send.profile.target.profile.clone(),
                thread: send.thread,
                made: send.bot.made.clone(),
                session_id: opened.session_id,
                steers: opened.steers,
                credential,
                announced: HashMap::new(),
                announced_order: Vec::new(),
                windows,
                opens_at_unix_ms: None,
                // What arrived before the session opened, a load's replay,
                // begins no turn of the agent's own.
                turn: session::TurnReader::new(opened.prelude, adapter.failed_turn_mark())
                    .own_turns(adapter.own_turn_end(), opened_at),
                unprompted_logged: false,
                guide: hide_desk::Guide::resumed(),
                memory: None,
                note,
                record,
                node: None,
                since_ms: 0,
                own: None,
                rested_ms: crate::links::now_ms(),
                last_line: String::new(),
                now: None,
                waited: Waited::default(),
                work,
            },
            opened.resume_failed,
            choices,
        ))
    }

    /// Follows the record of session `session_id`, for an agent whose record
    /// Hide reads.
    fn follow_record(
        &self,
        adapter: AdapterId,
        session_id: &str,
        work: &std::path::Path,
        account: hide_agent_adapter::AccountKey,
        grant: u64,
    ) -> Option<super::record::Follow> {
        let work = hide_platform::path::to_wire_lossy(work);
        let record = super::record::Record::of(adapter, session_id, &work, account)?;
        super::record::Follow::start(record, self.orders.clone(), grant)
            .inspect_err(|error| {
                crate::diagnostic!(json!({
                    "component": "desk",
                    "kind": "desk.record_unfollowed",
                    "error": error.to_string(),
                }));
            })
            .ok()
    }

    /// The folder a session of the bot `made` opens in, or of the default bot.
    fn work_dir(&self, made: Option<&str>) -> Result<PathBuf, String> {
        let desk = self.platform.places().desk;
        match made {
            Some(bot) => match crate::desk::bots::bot_folder(&desk, bot, true) {
                Ok(Some(work)) => Ok(work),
                refused => Err(format!("the bot's folder: {refused:?}")),
            },
            None => Ok(adapter::work_dir(&desk)),
        }
    }

    /// What the reader of the process that took `grant` sends the runner.
    fn sink(&self, grant: u64) -> Sink {
        let orders = Mutex::new(self.orders.clone());
        let queued = Arc::clone(&self.queued);
        let reported = Arc::clone(&self.dropped_reported);
        let signed_out = Arc::clone(&self.signed_out);
        Arc::new(move |number, incoming: Incoming| {
            // Read here, on the connection's reader, so it is known before
            // the answer to the call it came ahead of.
            if let Incoming::Notification { method, params } = &incoming
                && let Some(signed_in) = session::sign_in_status(method, params)
            {
                signed_out.store(!signed_in, Ordering::SeqCst);
            }
            if matches!(incoming, Incoming::Notification { .. })
                && queued.load(Ordering::SeqCst) >= MAX_QUEUED_INCOMING
            {
                if !reported.swap(true, Ordering::SeqCst) {
                    crate::diagnostic!(json!({
                        "component": "desk",
                        "kind": "desk.incoming_dropped",
                        "cap": MAX_QUEUED_INCOMING,
                    }));
                }
                return;
            }
            queued.fetch_add(1, Ordering::SeqCst);
            let sent = orders
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .send(SeatOrder::Incoming {
                    grant,
                    number,
                    incoming,
                });
            if sent.is_err() {
                queued.fetch_sub(1, Ordering::SeqCst);
            }
        })
    }

    fn set_choice(&mut self, config_id: &str, value: &str) {
        let Some(running) = &self.running else {
            return;
        };
        match session::set_choice(
            running.host.connection(),
            &running.session_id,
            config_id,
            value,
        ) {
            Ok(choices) => self.reporter.report(Report::Choices {
                adapter: running.adapter,
                choices,
            }),
            Err(error) => crate::diagnostic!(json!({
                "component": "desk",
                "kind": "desk.choice_refused",
                "config": config_id,
                "error": error.to_string(),
            })),
        }
    }

    fn incoming(&mut self, number: u64, incoming: Incoming) {
        self.at = number;
        // What was said before this Hide came has no time of its own.
        let seen = (!self.taking_over()).then(crate::links::now_ms);
        match incoming {
            Incoming::Notification { method, params } if method == "session/update" => {
                let update = session::read_update(&params);
                self.own_turn_begins(number, &update);
                let Some(running) = &mut self.running else {
                    return;
                };
                let text = running.turn.read(number, &update);
                // The agent writing puts the call it spoke of behind it.
                let cleared = text.as_ref().is_some_and(|(tag, _)| running.wrote(*tag));
                if let Some((_, text)) = text.as_ref().filter(|_| running.own.is_some()) {
                    running.wrote_line(text);
                }
                let adapter = running.adapter;
                if let Some(opens) = limit::told_opens(&params) {
                    running.opens_at_unix_ms = Some(opens);
                }
                let (grant, thread) = (running.grant, running.thread);
                match update {
                    Update::Tool { id, call } => {
                        let first = !running.announced.contains_key(&id);
                        let step = running.note_step(&id, call);
                        let waited = running.note_subagent(&id, seen);
                        // Stamped now: the turn's line keeps the first stamp it got.
                        let line = running
                            .turn
                            .running()
                            .filter(|_| running.turn.made(&id))
                            .and_then(|tag| {
                                let call = running.announced.get(&id)?;
                                Some((tag, crate::desk::kept_call(call, seen)))
                            });
                        let made = line.as_ref().map(|(tag, _)| *tag);
                        if let Some((tag, call)) = line {
                            self.tell(SeatReport::Call { tag, call });
                        }
                        if let Some((tag, step)) = step {
                            self.tell(SeatReport::Step {
                                tag,
                                step: Some(step),
                            });
                        }
                        // A new call means the agent went on: what its
                        // record wrote before it is read now, not only at
                        // the turn's end. A subagent left running is the
                        // record's to list from here.
                        let mut read = made.filter(|_| first);
                        if let Some(moved) = waited {
                            read = read.or(moved.left.then_some(moved.tag));
                            self.tell(SeatReport::Waited {
                                tag: moved.tag,
                                subagents: moved.subagents,
                            });
                        }
                        if let Some(tag) = read {
                            self.read_record(tag);
                        }
                    }
                    Update::Thought { text } => {
                        if let Some(tag) = running.turn.owner(number) {
                            self.tell(SeatReport::Thought { tag, text });
                        }
                    }
                    Update::Choices(choices) => {
                        self.reporter.report(Report::Choices { adapter, choices })
                    }
                    Update::Commands(update) => self.reporter.report(Report::Commands {
                        adapter,
                        commands: hide_desk::commands::read(adapter, &update),
                        read: None,
                    }),
                    Update::Usage(usage) => {
                        if let Some(thread) = thread {
                            self.tell(SeatReport::Usage {
                                grant,
                                thread,
                                usage,
                            });
                        }
                    }
                    Update::Text { .. } | Update::Break | Update::Info(_) | Update::Other => {}
                }
                if let Some((tag, text)) = text {
                    if cleared {
                        self.tell(SeatReport::Step { tag, step: None });
                    }
                    self.tell(SeatReport::Text { tag, text });
                }
                self.own_turn_ends(&method, &params);
            }
            Incoming::Notification { method, params } if method == context::MODELS_UPDATE => {
                if let Some(windows) = self
                    .running
                    .as_mut()
                    .and_then(|running| running.windows.as_mut())
                {
                    *windows = context::Windows::read(&params);
                }
            }
            Incoming::Notification { method, params } => self.own_turn_ends(&method, &params),
            Incoming::Request { id, method, params } => {
                let Some(running) = &self.running else {
                    return;
                };
                if method == "session/request_permission" {
                    self.permission(id, &params);
                } else {
                    let _ = running.host.connection().respond_error(
                        &id,
                        -32601,
                        "Desk offers no client methods",
                    );
                }
            }
            // The connection closed under the call: its end comes right
            // after (`rpc.rs`) and tells this turn's with the process's, so
            // the message behind it waits for the operator rather than go
            // before the thread is known to have stopped.
            Incoming::Reply {
                result: Err(CallError::Closed(_)),
                ..
            } => {}
            Incoming::Reply { tag, result } => {
                let Some(running) = &mut self.running else {
                    return;
                };
                let adapter = running.adapter;
                let opens = running.opens_at_unix_ms;
                let usage = running
                    .windows
                    .as_ref()
                    .zip(result.as_ref().ok())
                    .and_then(|(windows, answer)| Usage::of_answer(answer, windows))
                    .zip(running.thread)
                    .map(|(usage, thread)| SeatReport::Usage {
                        grant: running.grant,
                        thread,
                        usage,
                    });
                let answered = running.turn.end(tag);
                let current = answered.is_some();
                if current {
                    running.rested_ms = crate::links::now_ms();
                }
                let failed = answered
                    .as_ref()
                    .and_then(|answered| answered.failed.clone());
                let wrote = answered.as_ref().is_some_and(|answered| answered.wrote);
                if let Some(answered) = answered {
                    // The reply's last words, an escape string that never
                    // ended, come before the turn closes.
                    if let Some(text) = answered.rest {
                        self.tell(SeatReport::Text { tag, text });
                    }
                }
                if let Some(usage) = usage {
                    self.tell(usage);
                }
                let outcome = match result {
                    Ok(answer) => match (session::stop_reason(&answer), failed) {
                        (Some("cancelled"), _) => TurnOutcome::Cancelled,
                        // The adapter marked the turn failed and answered it
                        // as ended: what it wrote after the mark is its error.
                        (_, Some(words)) => {
                            let reason = first_line(&words);
                            self.turn_failed(
                                adapter,
                                &format!(
                                    "failed turn mark: {}",
                                    reason.as_deref().unwrap_or_default()
                                ),
                            );
                            TurnOutcome::Failed(reason)
                        }
                        (Some("refusal"), None) => {
                            crate::diagnostic!(json!({
                                "component": "desk",
                                "kind": "desk.turn_refused",
                                "adapter": adapter.as_str(),
                            }));
                            TurnOutcome::Failed(None)
                        }
                        _ if wrote => TurnOutcome::Done,
                        _ => TurnOutcome::Silent,
                    },
                    Err(error)
                        if current
                            && session::signs_in(
                                &error,
                                self.signed_out.load(Ordering::SeqCst),
                            ) =>
                    {
                        self.turn_failed(adapter, &error);
                        self.sign_in_needed(adapter, tag);
                        return;
                    }
                    Err(error) => {
                        self.turn_failed(adapter, &error);
                        failure(adapter, &error, opens)
                    }
                };
                if current {
                    self.read_record(tag);
                    // What the turn's message carried is told only now, so
                    // a turn that did not end done leaves it owed for the
                    // next ordinary message on this process, as the core
                    // keeps the thread's instructions untold (ADR 0032).
                    if matches!(outcome, TurnOutcome::Done | TurnOutcome::Silent)
                        && let Some(running) = &mut self.running
                    {
                        running.guide.told();
                    }
                }
                let past_cap = self.past_cap();
                self.turn_ended(tag, outcome, past_cap);
            }
            Incoming::Closed { why } => {
                self.end_process_with(EndCause::Crashed, Some(why), None);
            }
        }
    }

    /// Begins a turn of the agent's own when `update`, numbered `number`, is
    /// work it does while no turn runs, for an adapter that tells such a
    /// turn's end ([`session::TurnReader::begins_own`]); work of an adapter
    /// that tells none stays out of every turn and is logged once. A
    /// message the runtime handed over just before still goes: its prompt
    /// takes the turn over, as the agent takes it into the work under way.
    fn own_turn_begins(&mut self, number: u64, update: &Update) {
        let Some(running) = &mut self.running else {
            return;
        };
        if !running.turn.begins_own(number, update) {
            if running.turn.unprompted(number, update) && !running.unprompted_logged {
                running.unprompted_logged = true;
                crate::diagnostic!(json!({
                    "component": "desk",
                    "kind": "desk.unprompted_work",
                    "adapter": running.adapter.as_str(),
                    "seat": self.seat,
                    "grant": running.grant,
                }));
            }
            return;
        }
        // The one before it is over as its adapter told, its record unread.
        if let Some(before) = running.own.take() {
            self.own_turn_ended(before.tag, TurnOutcome::Done);
        }
        let Some(running) = &mut self.running else {
            return;
        };
        let tag = self.tags.fetch_add(1, Ordering::SeqCst) + 1;
        running.since_ms = crate::links::now_ms();
        running.starts_own(tag, number);
        let (grant, adapter) = (running.grant, running.adapter);
        self.tell(SeatReport::OwnTurn {
            grant,
            tag,
            adapter,
            line: number,
        });
    }

    /// The adapter told the end of the turn the agent started on its own, when
    /// `method` with `params` is that. It tells a refused one's no
    /// differently, so the turn ends once its record says how
    /// ([`Self::own_turn_read`]); as told, when it has none to read.
    fn own_turn_ends(&mut self, method: &str, params: &Value) {
        let Some(tag) = self
            .running
            .as_ref()
            .and_then(|running| running.turn.ends_own(method, params))
        else {
            return;
        };
        let Some(failed) = self.own_turn_closes(tag) else {
            return;
        };
        if let Some(words) = failed {
            return self.own_turn_ended(tag, TurnOutcome::Failed(first_line(&words)));
        }
        let Some(running) = &mut self.running else {
            return;
        };
        let own = running.own.map(|own| OwnTurn { ended: true, ..own });
        if !running.own_turn(own) {
            self.own_turn_ended(tag, TurnOutcome::Done);
        }
    }

    /// ■ on a turn the agent started on its own ends it.
    fn own_turn_stopped(&mut self) {
        if let Some(tag) = self.running.as_ref().and_then(|running| running.turn.own())
            && self.own_turn_closes(tag).is_some()
        {
            self.own_turn_ended(tag, TurnOutcome::Cancelled);
        }
    }

    /// The record of the process `grant` says how turn `tag`, which its agent
    /// started on its own, ended. A cut ends one its adapter told no end of.
    fn own_turn_read(&mut self, grant: u64, tag: u64, cut: Option<Cut>) {
        let Some(running) = self.running.as_ref() else {
            return;
        };
        if running.grant != grant || running.own.is_none_or(|own| own.tag != tag) {
            return;
        }
        let adapter = running.adapter;
        let opens_at_unix_ms = running.opens_at_unix_ms;
        self.own_turn_closes(tag);
        let said = self
            .running
            .as_ref()
            .and_then(|running| first_line(&running.last_line));
        let outcome = match cut {
            None => TurnOutcome::Done,
            Some(Cut::Error) => TurnOutcome::Failed(said),
            Some(Cut::Limit) => TurnOutcome::Limited(
                said,
                limit::Limit {
                    opens_at_unix_ms: opens_at_unix_ms
                        .filter(|opens| *opens > crate::links::now_ms()),
                    rolling_hours: None,
                },
            ),
        };
        if let Some(cut) = cut {
            self.turn_failed(adapter, &format!("a turn of its own: {cut:?}"));
        }
        self.own_turn_ended(tag, outcome);
    }

    /// Turn `tag`, which the agent started on its own, takes no more of its
    /// messages: what it wrote after its adapter's mark of a failed turn, and
    /// none when it does not run.
    fn own_turn_closes(&mut self, tag: u64) -> Option<Option<String>> {
        let running = self.running.as_mut()?;
        let answered = running.turn.end(tag)?;
        running.rested_ms = crate::links::now_ms();
        if let Some(text) = answered.rest {
            running.wrote_line(&text);
            self.tell(SeatReport::Text { tag, text });
        }
        Some(answered.failed)
    }

    /// The turn `tag` the agent started on its own is over as `outcome`, with
    /// what its record wrote.
    fn own_turn_ended(&mut self, tag: u64, outcome: TurnOutcome) {
        if let Some(running) = &mut self.running {
            running.own_turn(None);
        }
        self.read_record(tag);
        let past_cap = self.past_cap();
        self.turn_ended(tag, outcome, past_cap);
    }

    /// Asks the record's thread for what the session's record wrote since
    /// its last read, for turn `tag`: the answer comes back as
    /// [`SeatOrder::Background`], so the turn's ACP messages never wait on it.
    fn read_record(&self, tag: u64) {
        let Some(running) = &self.running else {
            return;
        };
        if let (Some(record), Some(node)) = (&running.record, &running.node) {
            record.read(tag, running.since_ms, Arc::clone(node));
        }
    }

    /// Records a failed turn, which the screen shows only by the agent's own
    /// first line.
    fn turn_failed(&self, adapter: AdapterId, error: &dyn std::fmt::Display) {
        crate::diagnostic!(json!({
            "component": "desk",
            "kind": "desk.turn_failed",
            "adapter": adapter.as_str(),
            "error": error.to_string(),
        }));
    }

    /// The agent refused a turn until the operator signs in, as a provider
    /// with no key does (B6). The turn ends as one the session's open
    /// refused: its message goes back to the operator's input and the
    /// sign-in line shows. The process ends with it, since an agent reads its
    /// sign-in and its environment as it starts; the next message starts
    /// one that reads them again.
    fn sign_in_needed(&mut self, adapter: AdapterId, tag: u64) {
        self.tell(SeatReport::OpenFailed {
            adapter,
            error: OpenError::Login,
            turn: tag,
        });
        self.end_process();
    }

    /// Reads a permission request off the lock for the runtime to answer
    /// (D-92): the agent's options, the card, and whether the line runs only
    /// `hide` commands.
    fn permission(&mut self, rpc_id: Value, params: &Value) {
        let Some(running) = &self.running else {
            return;
        };
        let call_id = params
            .pointer("/toolCall/toolCallId")
            .and_then(Value::as_str);
        let announced = call_id.and_then(|id| running.announced.get(id));
        let request = permission::read_request(params, announced).run_by(running.adapter);
        let places = self.platform.places();
        let hide = places.hide_dir.join(hide_program());
        let cwd = hide_platform::path::to_wire_lossy(&running.work);
        let home = hide_platform::host::home_dir()
            .ok()
            .map(|home| hide_platform::path::to_wire_lossy(&home));
        let place = permission::Place {
            hide: &hide,
            cwd: &cwd,
            home: home.as_deref(),
        };
        // A line that would have Hide run a command line of the agent's, or
        // names a plan that cannot be read, is the operator's to approve
        // (D2, D3, mission-151); a plan file is read here, off the lock.
        let (card, hide_line) = request.ask(&place);
        let grant = running.grant;
        self.tell(SeatReport::Permission {
            grant,
            rpc_id,
            options: request.choices,
            card,
            hide_line,
        });
    }

    /// Measures the process's tree and tells the runtime the memory it
    /// holds, which it adds up over every seat (D-07). A tree that could
    /// not be read tells nothing: the seat keeps its last measure.
    fn measure(&self) -> Option<hide_desk::host::TreeMeasure> {
        let running = self.running.as_ref()?;
        let measure = running
            .host
            .measure()
            .inspect_err(|error| {
                crate::diagnostic!(json!({
                    "component": "desk",
                    "kind": "desk.measure_failed",
                    "seat": self.seat,
                    "error": error.to_string(),
                }));
            })
            .ok()?;
        self.tell(SeatReport::Measured {
            grant: running.grant,
            rss_bytes: measure.rss_bytes,
        });
        Some(measure)
    }

    /// Measures the process tree after a turn: past its own cap, why, for
    /// the stopped line.
    fn past_cap(&self) -> Option<String> {
        let measure = self.measure()?;
        if measure.descendants <= MAX_DESCENDANTS && measure.rss_bytes <= MAX_RSS_BYTES {
            return None;
        }
        crate::diagnostic!(json!({
            "component": "desk",
            "kind": "desk.cap_crossed",
            "seat": self.seat,
            "descendants": measure.descendants,
            "rss_bytes": measure.rss_bytes,
        }));
        Some(format!(
            "the agent left {} processes and {} MiB",
            measure.descendants,
            measure.rss_bytes / (1024 * 1024)
        ))
    }

    /// A turn the agent answered ends. Past its cap the process ends with
    /// it, in one report, so the thread shows it stopped with `다시 시작`
    /// and the next queued message waits for that rather than start
    /// another process.
    fn turn_ended(&mut self, tag: u64, outcome: TurnOutcome, past_cap: Option<String>) {
        if let Some(running) = &mut self.running {
            running.note.over = Some(self.at);
            // Before the runtime takes the thread's mark of the turn away. A
            // bot that runs nothing on is at rest, and its room is read no
            // more.
            if !running.note.running.is_empty() {
                running.noted(self.seat);
            }
        }
        match past_cap {
            Some(detail) => self.end_process_with(
                EndCause::CapCrossed,
                Some(detail),
                Some(TurnEnd { tag, outcome }),
            ),
            None => self.tell(SeatReport::TurnEnded { tag, outcome }),
        }
    }

    /// Whether what was said before this Hide came is still being read.
    fn taking_over(&self) -> bool {
        let running = self.running.as_ref();
        running.is_some_and(|running| running.host.has_old())
    }

    /// Goes on with a process an earlier hided left at work: gives it its
    /// identity again, reads what was said in the turn from its start, both
    /// sides, and then hears the agent from here on. Nothing goes to the
    /// agent while it reads, but the answers it waited for go after.
    fn take_over(&mut self, over: TakeOver) {
        let TakenRoom {
            note,
            joined,
            credential,
            ..
        } = over.taken;
        let credential = credential.unwrap_or_else(|| DeskCredential {
            reference: PathBuf::new(),
            nonce: note.nonce.clone(),
        });
        if self.given_up(over.ends) {
            // As hided ends, the next one takes it; else its owner is gone,
            // and so is it.
            if !self.leaving() {
                self.platform.revoke(&credential);
                if let Ok(house) = self.platform.house() {
                    let _ = Host::take_over(house.rooms, joined).end();
                }
            }
            return;
        }
        let welcome = joined.welcome.clone();
        let grant = note.grant;
        let lost = |worker: &Self, got: bool, why: &str| {
            crate::diagnostic!(json!({
                "component": "desk",
                "kind": "desk.take_over_lost",
                "seat": worker.seat,
                "grant": grant,
                "got": got,
                "why": why,
            }));
            let heard = Heard::Lost { got };
            worker.tell(SeatReport::Before { grant, heard });
        };
        let house = match self.platform.house() {
            Ok(house) => house,
            Err(error) => return lost(self, true, &error),
        };
        let mut host = Host::take_over(house.rooms, joined);
        let Some(session_id) = note.session.clone() else {
            // Its session was still opening as its note was written last. The
            // room says whether the prompt went all the same.
            let got = welcome.from > welcome.turn || holds_prompt(&mut host, over.prompt);
            drop(host);
            return lost(self, got, "no session");
        };
        let work = match self.work_dir(note.made.as_deref()) {
            Ok(work) => work,
            Err(error) => {
                drop(host);
                return lost(self, true, &error);
            }
        };
        let adapter = note.adapter;
        let mark = adapter.failed_turn_mark();
        self.running = Some(Running {
            host,
            grant,
            adapter,
            profile: note.profile.clone(),
            thread: note.thread,
            made: note.made.clone(),
            steers: note.steers,
            credential,
            announced: HashMap::new(),
            announced_order: Vec::new(),
            windows: note.windows.clone(),
            opens_at_unix_ms: None,
            turn: session::TurnReader::new(None, mark)
                .own_turns(adapter.own_turn_end(), welcome.from),
            unprompted_logged: false,
            guide: hide_desk::Guide::resumed(),
            memory: None,
            record: self.follow_record(adapter, &session_id, &work, note.account.clone(), grant),
            node: Some(over.node),
            since_ms: over.since_ms,
            own: None,
            // Nothing says when the turn before one of the agent's own ended:
            // the record's newest line is its.
            rested_ms: match over.prompt {
                Began::Own(_) => 0,
                Began::Prompt(_) | Began::Before(_) => over.since_ms,
            },
            last_line: String::new(),
            now: None,
            waited: Waited::default(),
            work,
            session_id,
            note,
        });
        self.open
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(self.seat, adapter);
        let mut before = Before::new(over.tag, over.prompt);
        if welcome.from > welcome.turn {
            before.front_gone(self, welcome.from);
        }
        loop {
            // An end asked meanwhile is not kept waiting by a long turn.
            if self.given_up(over.ends) {
                return match self.leaving() {
                    true => self.leave_room(),
                    false => self.end_process(),
                };
            }
            let Some(running) = &mut self.running else {
                // The agent had refused the turn for its sign-in, which ended
                // the process.
                return;
            };
            match running.host.old() {
                Ok(Some(old)) => before.read(self, old),
                Ok(None) => break,
                Err(error) => {
                    self.let_go_of_process();
                    return lost(self, true, &error);
                }
            }
        }
        if !before.began && !matches!(before.prompt, Began::Before(_)) {
            self.let_go_of_process();
            return lost(self, false, "its prompt is not in the room");
        }
        self.go_on(before);
    }

    /// Hears the agent of the process taken over from here on: the calls the
    /// earlier hided left unanswered find their place, and what the agent
    /// asked that nobody answered is asked now.
    fn go_on(&mut self, before: Before) {
        let Some(running) = &mut self.running else {
            return;
        };
        let grant = running.grant;
        let connection = Arc::clone(running.host.connection());
        if let Began::Prompt(id) = before.prompt
            && running.turn.running() == Some(before.tag)
            && running.turn.own().is_none()
        {
            let _ = connection.reply_to(id, before.tag);
        }
        let steered = before.steered.and_then(|message| {
            let awaited = connection.answer_to(session::steer_id(message)).ok()?;
            Some((message, awaited))
        });
        // What was said before the turn is over and kept.
        if let Some(line) = before.line {
            let _ = connection.taken(line.saturating_sub(1));
        }
        self.handled = connection.next_line().saturating_sub(1);
        let sink = self.sink(grant);
        let followed = self
            .running
            .as_mut()
            .map(|running| running.host.follow(sink));
        if let Some(Err(error)) = followed {
            let detail = format!("its lines could not be read: {error}");
            return self.end_process_with(EndCause::Crashed, Some(detail), None);
        }
        for id in before.unknown {
            let _ = connection.respond_error(&id, -32601, "Desk offers no client methods");
        }
        if let Some((message, awaited)) = steered {
            self.hear_steered(grant, message, move || {
                session::steer_answer(&connection, &awaited)
            });
        }
        self.tell(SeatReport::Before {
            grant,
            heard: Heard::All,
        });
        // Work it left may have ended with no Hide there.
        if let Began::Before(_) = before.prompt {
            self.read_record(before.tag);
        }
        self.measure();
    }

    /// Ends the process without telling a turn's end: its turn is told
    /// otherwise.
    fn let_go_of_process(&mut self) {
        self.open
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .remove(&self.seat);
        if let Some(running) = self.running.take() {
            self.platform.revoke(&running.credential);
            let _ = running.host.end();
        }
    }

    /// hided ends: a process whose turn runs, or that runs on work a finished
    /// turn left, goes on in its room, and one at rest is ended below with the
    /// runner.
    fn leave(&mut self) {
        let works = |running: &Running| {
            let turn = running.turn.running().is_some() || running.own.is_some();
            running.note.works(turn)
        };
        if self.running.as_ref().is_some_and(works) {
            self.leave_room();
        }
    }

    /// Lets the process go on in its room, for the hided that comes next.
    fn leave_room(&mut self) {
        self.open
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .remove(&self.seat);
        if let Some(running) = self.running.take() {
            crate::diagnostic!(json!({
                "component": "desk",
                "kind": "desk.left_at_work",
                "seat": self.seat,
                "grant": running.grant,
                "room": running.host.room(),
            }));
            running.host.leave();
        }
    }

    /// Ends the process as the runtime asked.
    fn end_process(&mut self) {
        self.end_process_with(EndCause::Asked, None, None);
    }

    /// Ends the process, revoking its identity first. `last` is the turn
    /// that ends with it when the caller knows how it ended; otherwise the
    /// turn it ran ends as the process's.
    fn end_process_with(&mut self, cause: EndCause, detail: Option<String>, last: Option<TurnEnd>) {
        self.open
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .remove(&self.seat);
        let Some(running) = self.running.take() else {
            return;
        };
        let Running {
            host,
            credential,
            turn,
            own,
            grant,
            ..
        } = running;
        let turn = last.or_else(|| {
            let (tag, outcome) = match turn.running() {
                Some(tag) => (tag, TurnOutcome::Ended),
                // Its adapter told its end before the process went.
                None => (own?.tag, TurnOutcome::Done),
            };
            Some(TurnEnd { tag, outcome })
        });
        self.platform.revoke(&credential);
        let ended = host.end();
        if let Err(error) = &ended {
            crate::diagnostic!(json!({
                "component": "desk",
                "kind": "desk.end_unconfirmed",
                "seat": self.seat,
                "error": error,
            }));
        }
        self.tell(SeatReport::Ended {
            cause,
            detail,
            turn,
            grant,
        });
    }
}

/// Whether the room `host` holds, of which nothing was read yet, has the
/// prompt a turn began with; one that cannot be read may.
fn holds_prompt(host: &mut Host, prompt: Began) -> bool {
    loop {
        match host.old() {
            Ok(Some(old)) => {
                if let Message::Request { id, method, .. } = &old.message
                    && method == session::PROMPT
                    && prompt == Began::Prompt(number_of(id))
                {
                    return true;
                }
            }
            Ok(None) => return false,
            Err(_) => return true,
        }
    }
}

/// Ends every room of thread `thread`'s that is left: one of an earlier Hide
/// at rest, and one whose end could not be confirmed when it was asked for.
fn end_left(rooms: &hide_kit::panes::rooms::Rooms, thread: u64) -> Result<(), String> {
    for found in rooms.find()? {
        if RoomNote::read(&found.record.note).is_some_and(|note| note.thread == Some(thread)) {
            rooms.end(&found.record.room)?;
        }
    }
    Ok(())
}

impl Running {
    /// Keeps what the next hided is told of the process with its room. One
    /// that cannot be written leaves the room to be closed at the next start.
    fn noted(&self, seat: usize) {
        if let Err(error) = self.host.note(&self.note.written()) {
            crate::diagnostic!(json!({
                "component": "desk",
                "kind": "desk.room_unnoted",
                "seat": seat,
                "error": error,
            }));
        }
    }

    /// A changed brief reaches an open conversation the same way as a
    /// loaded session whose guide was written by an older build.
    fn prepare_guide(&mut self, send: &Open, fresh: bool) {
        let mut brief = send.bot.brief.clone();
        // An agent whose hooks give Memory gets its bot's with its project's
        // there, at every start, compaction and prompt (ADR 0068), so its
        // first message carries none.
        self.memory = send
            .bot
            .memory
            .as_ref()
            .filter(|_| !send.adapter.memory_by_hooks())
            .and_then(|memory| memory.given(send.adapter, &self.session_id));
        brief.memory = self.memory.as_ref().map(|given| given.text.clone());
        let guide = if fresh {
            hide_desk::Guide::new_session(
                send.carried.clone().map(hide_desk::Carried::Conversation),
                send.recent.clone(),
            )
        } else {
            hide_desk::Guide::replacing(send.recent.clone())
        };
        self.guide = guide.with_bot(brief);
    }

    /// Whether this process is the one `open` would open: the same agent,
    /// profile and bot, and its thread's session, or a new post's process
    /// for a thread that loads no session yet.
    fn serves(&self, open: &Open) -> bool {
        self.adapter == open.adapter
            && self.profile == open.profile.target.profile
            && self.made == open.bot.made
            && match (self.thread, open.thread) {
                (Some(running), Some(wanted)) => running == wanted,
                (None, Some(_)) => open.resume.is_none(),
                (None, None) => true,
                (Some(_), None) => false,
            }
    }

    /// Keeps the call `id` the session announced or moved and answers the
    /// running turn's step when it moved: an id seen for the first time
    /// becomes the turn's newest call, whatever update kind carried it, and an update moves the step only for that newest call
    /// (its kind or input may arrive late), never for an older one ending.
    fn note_step(&mut self, id: &str, call: Value) -> Option<(u64, hide_desk::permission::Step)> {
        let first = !self.announced.contains_key(id);
        self.remember(id.to_owned(), call);
        let tag = self.turn.running()?;
        if !self.turn.made(id) {
            return None;
        }
        let newest = self
            .now
            .as_ref()
            .is_some_and(|now| now.tag == tag && now.id == id);
        if !first && !newest {
            return None;
        }
        let step = hide_desk::permission::step(self.announced.get(id)?);
        let told = self
            .now
            .as_ref()
            .is_some_and(|now| now.tag == tag && now.step == step);
        self.now = Some(Now {
            tag,
            id: id.to_owned(),
            step,
        });
        (!told).then_some((tag, step))
    }

    /// Keeps the subagent the call `id` runs, when the running turn made it
    /// and it runs one ([`AdapterId::subagent_call`]), and answers the turn's
    /// whole list when it moved. A subagent joins once its call says what it
    /// was asked, and leaves as its call ends; one the agent does not wait on
    /// stays until the record lists it, so a row never blinks between the
    /// two, but not one read back from before this Hide (`seen` none): it may
    /// have ended since, which only the record says. Past [`MAX_ANNOUNCED`],
    /// the calls the session remembers, one more is not listed. The next turn
    /// starts with none.
    fn note_subagent(&mut self, id: &str, seen: Option<u64>) -> Option<WaitedMoved> {
        let rule = self.adapter.subagent_call()?;
        let tag = self.turn.running()?;
        if self.waited.tag != tag {
            self.waited = Waited {
                tag,
                subagents: Vec::new(),
            };
        }
        let call = self.announced.get(id)?;
        let ended = matches!(call["status"].as_str(), Some("completed" | "failed"));
        // The input comes piece by piece after the call is announced.
        let asked = call["rawInput"]
            .as_object()
            .is_some_and(|input| !input.is_empty());
        let held = &mut self.waited.subagents;
        let mut left = false;
        match held.iter().position(|row| row.id == id) {
            Some(at) if ended => {
                left = seen.is_some() && rule.left(call) && call["status"] == "completed";
                if !left {
                    held.remove(at);
                }
            }
            Some(at) if asked => {
                let row = subagent_row(id, Some(call), None, held[at].started_unix_ms);
                if held[at] == row {
                    return None;
                }
                held[at] = row;
            }
            Some(_) => return None,
            None => {
                if ended
                    || !asked
                    || held.len() >= MAX_ANNOUNCED
                    || !self.turn.made(id)
                    || !rule.runs(call)
                {
                    return None;
                }
                held.push(subagent_row(id, Some(call), None, seen));
            }
        }
        Some(WaitedMoved {
            tag,
            subagents: held.clone(),
            left,
        })
    }

    /// The agent started turn `tag` on its own with line `from`: its record is
    /// read on for how it ends.
    fn starts_own(&mut self, tag: u64, from: u64) {
        self.turn.start_own(tag, from);
        self.last_line.clear();
        self.own_turn(Some(OwnTurn {
            tag,
            after_ms: self.rested_ms,
            ended: false,
        }));
    }

    /// `own` is the turn the agent started on its own now; whether its record
    /// is read on for how it ends.
    fn own_turn(&mut self, own: Option<OwnTurn>) -> bool {
        let moved = self.own != own;
        self.own = own;
        let (Some(record), Some(node)) = (&self.record, &self.node) else {
            return false;
        };
        if moved {
            record.own_turn(own, Arc::clone(node));
        }
        own.is_some()
    }

    /// Keeps the last line with a word in it of what the turn wrote, at most
    /// [`MAX_REASON_CHARS`] and one more, by which a cut one shows.
    fn wrote_line(&mut self, text: &str) {
        self.last_line.push_str(text);
        let mut lines = self.last_line.lines().rev();
        let Some(last) = lines.find(|line| !line.trim().is_empty()) else {
            return;
        };
        let mut last: String = last.chars().take(MAX_REASON_CHARS + 1).collect();
        if self.last_line.ends_with('\n') {
            last.push('\n');
        }
        self.last_line = last;
    }

    /// The agent wrote in turn `tag`: the call it spoke of is behind it, so
    /// answers whether a step was showing and is now cleared.
    fn wrote(&mut self, tag: u64) -> bool {
        self.now.take_if(|now| now.tag == tag).is_some()
    }

    fn remember(&mut self, id: String, call: Value) {
        if let Some(announced) = self.announced.get_mut(&id) {
            session::merge_tool(announced, &call);
            return;
        }
        if self.announced_order.len() >= MAX_ANNOUNCED {
            let oldest = self.announced_order.remove(0);
            self.announced.remove(&oldest);
        }
        self.announced_order.push(id.clone());
        self.announced.insert(id, call);
    }
}

/// What was said in a room before this hided took it over, read in order.
struct Before {
    tag: u64,
    prompt: Began,
    /// The turn's first line was read, or its front is gone; with no turn
    /// under way, what is read is past the finished ones.
    began: bool,
    /// The line of the turn's prompt.
    line: Option<u64>,
    /// The front of the turn may be gone.
    gone: bool,
    /// The message given to the turn whose answer has not come.
    steered: Option<u64>,
    /// The agent's requests of methods Desk does not offer that nobody
    /// refused yet.
    unknown: Vec<Value>,
}

impl Before {
    fn new(tag: u64, prompt: Began) -> Self {
        Self {
            tag,
            prompt,
            began: false,
            line: None,
            gone: false,
            steered: None,
            unknown: Vec::new(),
        }
    }

    /// The room let its oldest lines go, and `from` is the first it holds. The
    /// turn's own first line may be among them, so what is read counts as the
    /// turn's until that line comes after all.
    fn front_gone(&mut self, worker: &mut SeatWorker, from: u64) {
        let Some(running) = &mut worker.running else {
            return;
        };
        match self.prompt {
            Began::Own(line) if line >= from => return,
            Began::Before(_) => return,
            Began::Own(_) => running.starts_own(self.tag, from),
            Began::Prompt(_) => running.turn.start(self.tag, from),
        }
        self.gone = true;
        self.began = true;
        let grant = running.grant;
        worker.tell(SeatReport::Before {
            grant,
            heard: Heard::Missed,
        });
    }

    fn read(&mut self, worker: &mut SeatWorker, old: hide_desk::host::Old) {
        worker.at = old.number;
        if let Message::Notification { method, params } = &old.message
            && old.side == Side::Program
            && let Some(signed_in) = session::sign_in_status(method, params)
        {
            worker.signed_out.store(!signed_in, Ordering::SeqCst);
        }
        let Some(running) = &mut worker.running else {
            return;
        };
        let (grant, number) = (running.grant, old.number);
        let tell = |worker: &SeatWorker, heard: Heard| {
            worker.tell(SeatReport::Before { grant, heard });
        };
        if let Began::Before(over) = self.prompt {
            self.began = number > over;
        }
        if self.prompt == Began::Own(number) {
            running.starts_own(self.tag, number);
            self.began = true;
        }
        match (old.side, old.message) {
            (Side::Hided, Message::Request { id, method, .. }) => {
                if method == session::PROMPT && self.prompt == Began::Prompt(number_of(&id)) {
                    running.turn.start(self.tag, number);
                    self.began = true;
                    self.line = Some(number);
                    self.gone = false;
                    self.steered = None;
                    self.unknown.clear();
                    worker.tell(SeatReport::Prompted { tag: self.tag });
                } else if let Some(message) = session::steered_message(&id)
                    && self.began
                {
                    self.steered = Some(message);
                    tell(worker, Heard::Steered { message });
                }
            }
            (Side::Hided, Message::Notification { method, .. }) => {
                if method == session::CANCEL && self.began {
                    tell(worker, Heard::Stopped);
                    // No prompt answers for a turn of the agent's own.
                    worker.own_turn_stopped();
                }
            }
            (Side::Hided, Message::Response { id, result }) => {
                self.unknown.retain(|unknown| *unknown != id);
                if let (true, Ok(outcome)) = (self.began, result) {
                    let rpc_id = id;
                    tell(worker, Heard::Answered { rpc_id, outcome });
                }
            }
            (Side::Program, message) if !self.began => {
                // An earlier turn's, but for the calls that name work still
                // running.
                if let Message::Notification { method, params } = &message
                    && method == "session/update"
                    && let Update::Tool { id, call } = session::read_update(params)
                {
                    running.remember(id, call);
                }
            }
            (Side::Program, Message::Request { id, method, params }) => {
                if method == "session/request_permission" {
                    worker.permission(id, &params);
                } else {
                    self.unknown.push(id);
                }
            }
            (Side::Program, Message::Notification { method, params }) => {
                let notice = Incoming::Notification { method, params };
                worker.incoming(number, notice);
            }
            (Side::Program, Message::Response { id, result }) => {
                let result = result.map_err(CallError::Rejected);
                if self.prompt == Began::Prompt(number_of(&id)) {
                    let tag = self.tag;
                    worker.incoming(number, Incoming::Reply { tag, result });
                } else if let Some(message) = session::steered_message(&id) {
                    self.steered = self.steered.filter(|given| *given != message);
                    worker.tell(SeatReport::Handed {
                        grant,
                        message,
                        steered: session::steered(&result),
                    });
                }
            }
        }
    }
}

/// A request's id as the number it is; 0, which no request takes, for any
/// other.
fn number_of(id: &Value) -> u64 {
    id.as_u64().unwrap_or(0)
}

fn merge_choices(choices: &mut Choices, answer: Choices) {
    if answer.model.is_some() {
        choices.model = answer.model;
    }
    if answer.effort.is_some() {
        choices.effort = answer.effort;
    }
}

/// Whether the node that holds Desk's files says one of `files` is gone,
/// which Desk's folder does past its cap (`hided/src/attachments.rs`). A
/// node that does not answer proves nothing, and the message goes.
fn files_gone(node: &dyn crate::node_access::NodeLink, files: &[String]) -> bool {
    let paths: Vec<String> = files
        .iter()
        .map(|file| hide_platform::path::to_wire_lossy(std::path::Path::new(file)))
        .collect();
    match crate::node_access::call_as::<hide_node_link::catalog::PathFacts>(
        node,
        hide_node_link::protocol::Call::PathFacts {
            paths: paths.clone(),
        },
        std::time::Duration::from_secs(5),
    ) {
        Ok(facts) => paths
            .iter()
            .any(|path| facts.paths.get(path).is_none_or(|fact| !fact.exists)),
        Err(error) => {
            crate::diagnostic!(json!({
                "component": "desk",
                "kind": "desk.attachments_unchecked",
                "error": error.to_string(),
            }));
            false
        }
    }
}

fn hide_program() -> &'static str {
    if cfg!(windows) { "hide.exe" } else { "hide" }
}

#[cfg(test)]
pub(super) mod tests {
    use std::path::PathBuf;

    use super::super::test_room::TestRoom;
    use super::*;
    use crate::desk::DeskPlaces;
    use crate::model::DeskHostState;
    use crate::model::{DeskItem, DeskNotice};
    use crate::runtime::Runtime;
    use crate::runtime::desk::tests::{event, items, opened, runtime, say, sends, sent};

    pub(in crate::runtime::desk) struct NoCapability;

    impl DeskPlatform for NoCapability {
        fn issue(&self, _: u64) -> Result<DeskCredential, String> {
            Err("not in this test".into())
        }
        fn bind(&self, _: &DeskCredential, _: u32, _: u64) -> Result<(), String> {
            Ok(())
        }
        fn issue_again(&self, _: u64, _: &str, _: u32, _: u64) -> Result<DeskCredential, String> {
            Err("not in this test".into())
        }
        fn revoke(&self, _: &DeskCredential) {}
        fn places(&self) -> DeskPlaces {
            DeskPlaces {
                adapters: PathBuf::new(),
                desk: PathBuf::new(),
                hide_dir: PathBuf::new(),
            }
        }
        fn house(&self) -> Result<hide_desk::host::House, String> {
            Err("not in this test".into())
        }
    }

    /// [`NoCapability`] with a house of no rooms, that says each identity an
    /// open asks for.
    struct Issues {
        issued: Mutex<Sender<u64>>,
        state: Arc<tempfile::TempDir>,
    }

    impl Issues {
        fn new(issued: Sender<u64>) -> Arc<Self> {
            Arc::new(Self {
                issued: Mutex::new(issued),
                state: super::super::test_room::state_folder(),
            })
        }
    }

    impl DeskPlatform for Issues {
        fn issue(&self, grant: u64) -> Result<DeskCredential, String> {
            let _ = self.issued.lock().unwrap().send(grant);
            NoCapability.issue(grant)
        }
        fn bind(&self, credential: &DeskCredential, pid: u32, started: u64) -> Result<(), String> {
            NoCapability.bind(credential, pid, started)
        }
        fn issue_again(&self, _: u64, _: &str, _: u32, _: u64) -> Result<DeskCredential, String> {
            Err("not in this test".into())
        }
        fn revoke(&self, credential: &DeskCredential) {
            NoCapability.revoke(credential);
        }
        fn places(&self) -> DeskPlaces {
            NoCapability.places()
        }
        fn house(&self) -> Result<hide_desk::host::House, String> {
            Ok(house_of(self.state.path()))
        }
    }

    /// The house of state folder `state`, whose holder program starts nothing.
    pub(in crate::runtime::desk) fn house_of(state: &std::path::Path) -> hide_desk::host::House {
        let rooms = hide_kit::panes::rooms::Rooms::open(state, state, |_| {}).unwrap();
        hide_desk::host::House {
            rooms: Arc::new(rooms),
            holder: hide_kit::holders::Source {
                program: PathBuf::new(),
                conpty: None,
                identity: None,
            },
        }
    }

    /// Seat 0's runner whose process is played by a [`TestRoom`], speaking for
    /// `adapter`, running the turn `tag` under the grant the runtime holds
    /// for that seat, and reporting to `runtime`.
    fn worker_running(runtime: &Arc<Mutex<Runtime>>, adapter: AdapterId, tag: u64) -> SeatWorker {
        let host = TestRoom::play("").host();
        let mut turn = session::TurnReader::new(None, adapter.failed_turn_mark())
            .own_turns(adapter.own_turn_end(), 1);
        turn.start(tag, 1);
        let (orders, _) = mpsc::channel();
        let grant = runtime
            .lock()
            .unwrap()
            .desk
            .test_seat()
            .grant
            .expect("the seat's session opened");
        SeatWorker {
            seat: 0,
            platform: Arc::new(NoCapability),
            reporter: Reporter::for_test(runtime),
            orders,
            queued: Arc::new(AtomicUsize::new(0)),
            handled: 0,
            signed_out: Arc::new(AtomicBool::new(false)),
            dropped_reported: Arc::new(AtomicBool::new(false)),
            open: Arc::new(Mutex::new(std::collections::BTreeMap::new())),
            grants: Arc::new(AtomicU64::new(grant)),
            tags: Arc::clone(&runtime.lock().unwrap().desk.tags),
            at: 0,
            ends: Arc::new(AtomicU64::new(0)),
            leaving: Arc::new(AtomicBool::new(false)),
            measuring: Arc::new(AtomicBool::new(false)),
            running: Some(Running {
                host,
                grant,
                adapter,
                profile: hide_agent_adapter::ProfileId::default_profile(),
                thread: Some(1),
                made: None,
                session_id: "s1".into(),
                steers: false,
                credential: DeskCredential {
                    reference: PathBuf::new(),
                    nonce: String::new(),
                },
                announced: HashMap::new(),
                announced_order: Vec::new(),
                windows: adapter.context_in_reply().then(Default::default),
                opens_at_unix_ms: None,
                turn,
                unprompted_logged: false,
                guide: hide_desk::Guide::resumed(),
                memory: None,
                note: RoomNote {
                    thread: Some(1),
                    grant,
                    nonce: String::new(),
                    adapter,
                    profile: hide_agent_adapter::ProfileId::default_profile(),
                    account: Default::default(),
                    made: None,
                    session: Some("s1".into()),
                    steers: false,
                    loads: true,
                    windows: None,
                    running: Default::default(),
                    over: None,
                },
                record: None,
                node: None,
                since_ms: 0,
                own: None,
                rested_ms: 0,
                last_line: String::new(),
                now: None,
                waited: Waited::default(),
                work: PathBuf::new(),
            }),
        }
    }

    /// Seat `seat`'s runner over a process of its own, as the worker holds
    /// it, with the process's room, and the seat's map of open sessions, which
    /// held keeps that runner from ending its process.
    pub(in crate::runtime::desk) fn idle_runner(
        runtime: &Arc<Mutex<Runtime>>,
        seat: usize,
        tag: u64,
        platform: Arc<dyn DeskPlatform>,
    ) -> (Runner, TestRoom, OpenSessions) {
        let mut worker = worker_running(runtime, AdapterId::CLAUDE, tag);
        worker.seat = seat;
        worker.platform = platform;
        let (orders, received) = mpsc::channel();
        worker.orders = orders;
        let process = room_of(&worker);
        let open = Arc::clone(&worker.open);
        (Runner::spawn(worker, received).unwrap(), process, open)
    }

    /// The room of the process `worker` runs.
    fn room_of(worker: &SeatWorker) -> TestRoom {
        TestRoom::of(&worker.running.as_ref().expect("its process").host)
    }

    /// A runtime with a turn under way on `adapter` and one message behind
    /// it.
    pub(in crate::runtime::desk) fn a_turn_and_one_waiting(
        root: &std::path::Path,
        adapter: AdapterId,
    ) -> (
        Arc<Mutex<Runtime>>,
        Receiver<super::super::worker::Order>,
        u64,
    ) {
        let (mut runtime, received) = runtime(root);
        event(
            &mut runtime,
            "desk_select",
            json!({"agent": adapter.as_str()}),
        );
        say(&mut runtime, json!({"text": "one"}));
        let one = sent(&received);
        opened(&mut runtime, adapter);
        say(&mut runtime, json!({"text": "two"}));
        (Arc::new(Mutex::new(runtime)), received, one.tag)
    }

    fn after(runtime: &Arc<Mutex<Runtime>>) -> (bool, usize, Option<DeskHostState>) {
        let runtime = runtime.lock().unwrap();
        (
            runtime.desk.test_seat().turn.is_some(),
            runtime.desk.test_queued(),
            runtime.desk.test_seat().host.state,
        )
    }

    /// Thread #41 (2026-12-07): the bot said it would report when its
    /// background command ended, Claude Code woke itself when it did and
    /// answered, and the thread never showed the answer, so the operator
    /// asked again. Frames as claude-agent-acp 0.99.1 sends them after the
    /// prompt's answer: the woken turn's call and words, then its result's
    /// `usage_update` with `cost`. The turn is the thread's, thinking while
    /// it runs, its words the bot's reply; a message sent meanwhile waits
    /// for its end, and ■ ends it at once since no prompt will.
    #[test]
    fn a_turn_the_agent_starts_on_its_own_is_its_thread_s_reply_and_holds_the_next_message() {
        use crate::runtime::desk::tests::stop;
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = runtime(root.path());
        event(&mut runtime, "desk_select", json!({"agent": "claude"}));
        say(&mut runtime, json!({"text": "사업소득 찾아 줘"}));
        let one = sent(&received);
        opened(&mut runtime, AdapterId::CLAUDE);
        let runtime = Arc::new(Mutex::new(runtime));
        let mut worker = worker_running(&runtime, AdapterId::CLAUDE, one.tag);
        let update = |update: Value| Incoming::Notification {
            method: "session/update".into(),
            params: json!({"sessionId": "s1", "update": update}),
        };
        let said = |text: &str| {
            update(json!({"sessionUpdate": "agent_message_chunk",
                "content": {"type": "text", "text": text}}))
        };
        let result = || {
            update(
                json!({"sessionUpdate": "usage_update", "used": 48247, "size": 1_000_000,
                "cost": {"amount": 0.43, "currency": "USD"},
                "_meta": {"_claude/origin": {"kind": "task-notification"}}}),
            )
        };
        let replies = |runtime: &Arc<Mutex<Runtime>>| -> Vec<String> {
            items(&runtime.lock().unwrap())
                .into_iter()
                .filter_map(|item| match item {
                    DeskItem::Reply { text, .. } => Some(text),
                    _ => None,
                })
                .collect()
        };
        worker.incoming(100, said("Aside가 찾고 있어요. 끝나면 알려 드릴게요."));
        worker.incoming(101, result());
        worker.incoming(
            102,
            Incoming::Reply {
                tag: one.tag,
                result: Ok(json!({"stopReason": "end_turn"})),
            },
        );
        assert_eq!(after(&runtime), (false, 0, Some(DeskHostState::Ready)));
        // A background command's late status is no work of a new turn.
        worker.incoming(
            103,
            update(
                json!({"sessionUpdate": "tool_call_update", "toolCallId": "bg1",
                "status": "completed"}),
            ),
        );
        assert_eq!(after(&runtime), (false, 0, Some(DeskHostState::Ready)));

        // The agent wakes itself: its first call begins its own turn.
        worker.incoming(
            104,
            update(json!({"sessionUpdate": "tool_call", "toolCallId": "read1",
                "status": "pending", "title": "Read File", "kind": "read"})),
        );
        assert_eq!(after(&runtime), (true, 0, Some(DeskHostState::Thinking)));
        assert!(say(
            &mut runtime.lock().unwrap(),
            json!({"text": "어케 됏어"})
        ));
        assert_eq!(
            sends(&received),
            Vec::<String>::new(),
            "it waits for the turn"
        );
        worker.incoming(105, said("2024년 사업소득은 아직 확인하지 못했습니다."));
        worker.incoming(106, result());
        assert_eq!(
            replies(&runtime),
            [
                "Aside가 찾고 있어요. 끝나면 알려 드릴게요.",
                "2024년 사업소득은 아직 확인하지 못했습니다."
            ]
        );
        let two = sent(&received);
        assert_eq!(two.text, "어케 됏어");
        runtime
            .lock()
            .unwrap()
            .test_seat_report(SeatReport::TurnEnded {
                tag: two.tag,
                outcome: TurnOutcome::Done,
            });

        // ■ on a turn the agent started stops it at once.
        worker.incoming(107, said("다시 찾아볼게요."));
        assert!(runtime.lock().unwrap().desk.test_seat().turn.is_some());
        assert_eq!(stop(&mut runtime.lock().unwrap(), Some(1)), json!(null));
        worker.handle(SeatOrder::Cancel);
        assert!(!after(&runtime).0, "■ ended the agent's own turn");
        assert_eq!(
            replies(&runtime).last().map(String::as_str),
            Some("다시 찾아볼게요.")
        );
        worker.end_process();
    }

    /// S2, from the worker: a process that dies under a turn tells that
    /// turn's end with its own, so the message behind it waits for
    /// `다시 시작` rather than go to a process that is ending.
    #[test]
    fn a_process_that_dies_under_a_turn_sends_no_queued_message() {
        let root = tempfile::tempdir().unwrap();
        let (runtime, received, tag) = a_turn_and_one_waiting(root.path(), AdapterId::CLAUDE);
        let mut worker = worker_running(&runtime, AdapterId::CLAUDE, tag);
        // As `rpc.rs` tells a connection that closed: the open call first.
        worker.incoming(
            u64::MAX,
            Incoming::Reply {
                tag,
                result: Err(CallError::Closed("the agent exited".into())),
            },
        );
        worker.incoming(
            u64::MAX,
            Incoming::Closed {
                why: "the agent exited".into(),
            },
        );
        assert!(worker.running.is_none());
        assert_eq!(sends(&received), Vec::<String>::new());
        assert_eq!(after(&runtime), (false, 1, Some(DeskHostState::Stopped)));
    }

    /// How full a thread's session context is reaches its page as its agent
    /// tells it: Claude Code's `usage_update`, the newest replacing the one
    /// before, while its prompt's answer is not read; Grok's answer, its
    /// turn's last model call against the window its model list names, as
    /// grok 1.0.104 sent them on 2026-12-05.
    #[test]
    fn a_thread_s_context_comes_from_its_agent_s_own_report() {
        use crate::model::DeskContextUsage;
        use crate::runtime::desk::tests::{live, page};
        let context = |runtime: &Arc<Mutex<Runtime>>| page(&runtime.lock().unwrap()).context;
        let grok_answer = || {
            Ok(json!({"stopReason": "end_turn", "_meta": {
                "modelId": "grok-4.7", "inputTokens": 36_572, "outputTokens": 54,
                "usage": {"inputTokens": 109_320, "outputTokens": 347, "modelCalls": 3}}}))
        };
        let grok_models = || Incoming::Notification {
            method: context::MODELS_UPDATE.into(),
            params: json!({"currentModelId": "grok-4.7", "availableModels": [
                {"modelId": "grok-4.7", "_meta": {"totalContextTokens": 256_000}}]}),
        };

        let root = tempfile::tempdir().unwrap();
        let (runtime, _received, tag) = a_turn_and_one_waiting(root.path(), AdapterId::CLAUDE);
        let mut worker = worker_running(&runtime, AdapterId::CLAUDE, tag);
        let usage = |used: u64| Incoming::Notification {
            method: "session/update".into(),
            params: json!({"sessionId": "s1", "update": {"sessionUpdate": "usage_update",
                "used": used, "size": 1_000_000}}),
        };
        for adapter in [AdapterId::GROK, AdapterId::ANTIGRAVITY] {
            let other = tempfile::tempdir().unwrap();
            let (rt, _orders, turn) = a_turn_and_one_waiting(other.path(), adapter);
            let mut seat = worker_running(&rt, adapter, turn);
            assert_eq!(live(&rt.lock().unwrap()).unwrap().context, None);
            seat.incoming(1, usage(800_000));
            assert_eq!(
                live(&rt.lock().unwrap()).unwrap().context,
                Some(DeskContextUsage {
                    used: 800_000,
                    size: 1_000_000
                })
            );
        }
        worker.incoming(1, usage(30_000));
        worker.incoming(2, usage(45_210));
        let told = DeskContextUsage {
            used: 45_210,
            size: 1_000_000,
        };
        assert_eq!(live(&runtime.lock().unwrap()).unwrap().context, Some(told));
        // Even with a window listed, a Claude Code answer is not read.
        worker.incoming(3, grok_models());
        worker.incoming(
            4,
            Incoming::Reply {
                tag,
                result: grok_answer(),
            },
        );
        assert_eq!(context(&runtime), Some(told), "Claude's answer is not read");
        drop(worker);

        let root = tempfile::tempdir().unwrap();
        let (runtime, _received, tag) = a_turn_and_one_waiting(root.path(), AdapterId::GROK);
        let mut worker = worker_running(&runtime, AdapterId::GROK, tag);
        worker.incoming(1, grok_models());
        worker.incoming(
            2,
            Incoming::Reply {
                tag,
                result: grok_answer(),
            },
        );
        assert_eq!(
            context(&runtime),
            Some(DeskContextUsage {
                used: 36_626,
                size: 256_000
            })
        );
    }

    /// A seat handed to another thread ends its process and opens the next
    /// within one pair of orders, so the ended process's close can come
    /// after the next one opened: it ends nothing of the running process.
    #[test]
    fn an_ended_process_s_close_leaves_the_next_process_running() {
        let root = tempfile::tempdir().unwrap();
        let (runtime, received, tag) = a_turn_and_one_waiting(root.path(), AdapterId::CLAUDE);
        let mut worker = worker_running(&runtime, AdapterId::CLAUDE, tag);
        let grant = worker.running.as_ref().unwrap().grant;
        let closed = |grant| SeatOrder::Incoming {
            grant,
            number: u64::MAX,
            incoming: Incoming::Closed {
                why: "the agent exited".into(),
            },
        };
        worker.queued.fetch_add(1, Ordering::SeqCst);
        worker.handle(closed(grant - 1));
        assert!(
            worker.running.is_some(),
            "an earlier process's close ended this one"
        );
        assert_eq!(after(&runtime), (true, 1, Some(DeskHostState::Thinking)));

        worker.queued.fetch_add(1, Ordering::SeqCst);
        worker.handle(closed(grant));
        assert!(worker.running.is_none());
        assert_eq!(sends(&received), Vec::<String>::new());
    }

    /// The thread of a room taken over went before its runner came to the
    /// room: nobody holds it any more, so it ends. hided's own end leaves it
    /// to the next.
    #[test]
    fn a_room_whose_thread_went_before_it_was_read_ends() {
        struct Rooms(PathBuf);
        impl DeskPlatform for Rooms {
            fn issue(&self, grant: u64) -> Result<DeskCredential, String> {
                NoCapability.issue(grant)
            }
            fn bind(&self, _: &DeskCredential, _: u32, _: u64) -> Result<(), String> {
                Ok(())
            }
            fn issue_again(
                &self,
                _: u64,
                _: &str,
                _: u32,
                _: u64,
            ) -> Result<DeskCredential, String> {
                Err("not in this test".into())
            }
            fn revoke(&self, _: &DeskCredential) {}
            fn places(&self) -> DeskPlaces {
                NoCapability.places()
            }
            fn house(&self) -> Result<hide_desk::host::House, String> {
                Ok(house_of(&self.0))
            }
        }
        for leaving in [true, false] {
            let root = tempfile::tempdir().unwrap();
            let (runtime, _received, one) = a_turn_and_one_waiting(root.path(), AdapterId::CLAUDE);
            let node = runtime.lock().unwrap().own_node();
            let mut worker = worker_running(&runtime, AdapterId::CLAUDE, one);
            let note = worker.running.as_ref().unwrap().note.clone();
            worker.running = None;
            let room = TestRoom::play("");
            worker.platform = Arc::new(Rooms(room.state_dir.clone()));
            worker.ends.fetch_add(1, Ordering::SeqCst);
            worker.leaving.store(leaving, Ordering::SeqCst);
            worker.handle(SeatOrder::TakeOver(Box::new(TakeOver {
                tag: one,
                prompt: Began::Prompt(1),
                since_ms: 0,
                taken: TakenRoom {
                    rests: false,
                    note,
                    joined: room.joined(),
                    credential: None,
                },
                node,
                ends: 0,
            })));
            assert_eq!(room.ended(), !leaving);
        }
    }

    /// hided ends before a message handed over went: its agent never got it,
    /// and the room stays to say so to the next hided. Asked by the runtime,
    /// the same end ends the process.
    #[test]
    fn an_end_of_hided_before_a_message_went_leaves_the_room_that_says_so() {
        for leaving in [true, false] {
            let root = tempfile::tempdir().unwrap();
            let (runtime, received, one) = a_turn_and_one_waiting(root.path(), AdapterId::CLAUDE);
            let mut worker = worker_running(&runtime, AdapterId::CLAUDE, one);
            let room = room_of(&worker);
            let two = the_next_message(&runtime, &received, one);
            worker.running.as_mut().unwrap().turn.end(one);
            worker.ends.fetch_add(1, Ordering::SeqCst);
            worker.leaving.store(leaving, Ordering::SeqCst);
            worker.handle(SeatOrder::Send(Box::new(two)));
            worker.end_process();
            assert_eq!(room.ended(), !leaving);
            assert!(room.heard(Some("session/prompt")).is_empty());
        }
    }

    /// hided's own end leaves a bot at work in its room, a turn under way or
    /// a build it left running, and ends one at rest.
    #[test]
    fn hided_s_end_leaves_a_bot_at_work_and_ends_one_at_rest() {
        let root = tempfile::tempdir().unwrap();
        let (runtime, _received, tag) = a_turn_and_one_waiting(root.path(), AdapterId::CLAUDE);
        let build = json!({"background": 1, "background_rows": [{"id": "bg:b1"}]});
        for (turn, work, stays) in [
            (true, json!({}), true),
            (false, build, true),
            (false, json!({}), false),
        ] {
            let mut worker = worker_running(&runtime, AdapterId::CLAUDE, tag);
            let running = worker.running.as_mut().unwrap();
            running.note.running = serde_json::from_value(work).unwrap();
            if !turn {
                running.turn.end(tag);
            }
            let room = room_of(&worker);
            let (orders, received) = mpsc::channel();
            worker.orders = orders;
            let runner = Runner::spawn(worker, received).unwrap();
            runner.leave();
            drop(runner);
            assert_eq!(room.ended(), !stays);
        }
    }

    /// The message behind turn `one` goes, as the runtime sends it once
    /// `one` is done.
    fn the_next_message(
        runtime: &Arc<Mutex<Runtime>>,
        received: &Receiver<super::super::worker::Order>,
        one: u64,
    ) -> Send {
        runtime
            .lock()
            .unwrap()
            .test_seat_report(SeatReport::TurnEnded {
                tag: one,
                outcome: TurnOutcome::Done,
            });
        sent(received)
    }

    /// A message handed to the runner before an end was asked is a turn the
    /// runtime gave up (its seat closed, or Hide Bot went off): it is never
    /// prompted, and a process its open started ends at once with nothing
    /// told, so the seat keeps the process it held.
    #[test]
    fn a_message_handed_over_before_an_end_is_never_prompted_nor_opened() {
        let root = tempfile::tempdir().unwrap();
        let (runtime, received, one) = a_turn_and_one_waiting(root.path(), AdapterId::CLAUDE);
        let mut worker = worker_running(&runtime, AdapterId::CLAUDE, one);
        let two = the_next_message(&runtime, &received, one);
        worker.ends.fetch_add(1, Ordering::SeqCst);
        assert!(worker.handle(SeatOrder::Send(Box::new(two))));
        let running = worker.running.as_ref().expect("its end is the End's");
        assert_eq!(running.turn.running(), Some(one), "the given-up turn ran");

        // An open that ran while the end was asked: its process ends untold.
        let three = {
            let mut runtime = runtime.lock().unwrap();
            let two = runtime.desk.test_seat().turn.as_ref().unwrap().tag;
            runtime.test_seat_report(SeatReport::TurnEnded {
                tag: two,
                outcome: TurnOutcome::Done,
            });
            assert!(say(&mut runtime, json!({"text": "three"})));
            sent(&received)
        };
        let held = runtime.lock().unwrap().desk.test_seat().grant;
        let mut opened = worker.running.take().unwrap();
        opened.grant = held.unwrap() + 1;
        let process = TestRoom::of(&opened.host);
        assert!(!worker.start_opened(&three.opening(), opened, false, Choices::default()));
        assert!(worker.running.is_none());
        assert!(process.ended());
        let runtime = runtime.lock().unwrap();
        assert_eq!(runtime.desk.test_seat().grant, held, "the open was told");
        assert_eq!(
            runtime.desk.test_seat().turn.as_ref().map(|turn| turn.tag),
            Some(three.tag)
        );
    }

    /// The runner stamps each message with the ends asked before it was
    /// handed over: one handed over before an end never opens, and one
    /// handed over after an end opens a new process (refused here: this
    /// test's platform issues no identity, which ends its turn).
    #[test]
    fn a_message_handed_over_before_an_end_never_opens_and_one_after_it_does() {
        let root = tempfile::tempdir().unwrap();
        let (runtime, received, one) = a_turn_and_one_waiting(root.path(), AdapterId::CLAUDE);
        let (issued, issues) = mpsc::channel();
        let platform: Arc<dyn DeskPlatform> = Issues::new(issued);
        let (before, before_process, _) = idle_runner(&runtime, 0, one, Arc::clone(&platform));
        let (after_end, _, _) = idle_runner(&runtime, 0, one, platform);
        let two = the_next_message(&runtime, &received, one);
        assert!(before.send(SeatOrder::Send(Box::new(two))).is_ok());
        assert!(before.send(SeatOrder::End).is_ok());
        drop(before);
        assert!(before_process.ended());
        assert!(issues.try_recv().is_err(), "the given-up message opened");

        let two = {
            let mut runtime = runtime.lock().unwrap();
            assert!(say(&mut runtime, json!({"text": "three"})));
            runtime.desk.test_seat().turn.as_ref().unwrap().tag
        };
        let three = the_next_message(&runtime, &received, two);
        assert!(after_end.send(SeatOrder::End).is_ok());
        assert!(after_end.send(SeatOrder::Send(Box::new(three))).is_ok());
        issues
            .recv_timeout(std::time::Duration::from_secs(60))
            .expect("the message handed over after the end opened");
        drop(after_end);
        assert!(!after(&runtime).0, "the refused open ended its turn");
    }

    /// Mission-132 (review round 1, O3): a process a bot's box opened ahead
    /// of a new post, before its thread was made, is that thread's once its
    /// first message comes, the same process with nothing opened again; a
    /// message of another bot's or another profile's ends it and opens its
    /// own (refused here: this test's platform issues no identity).
    #[test]
    fn a_process_opened_ahead_of_a_post_serves_its_thread_and_not_another_bot_s_or_profile_s() {
        let root = tempfile::tempdir().unwrap();
        let (runtime, received, one) = a_turn_and_one_waiting(root.path(), AdapterId::CLAUDE);
        let (issued, issues) = mpsc::channel();
        let mut worker = worker_running(&runtime, AdapterId::CLAUDE, one);
        worker.platform = Issues::new(issued);
        let first = the_next_message(&runtime, &received, one).opening();
        let fresh = |thread: u64| Open {
            tag: first.tag,
            thread: Some(thread),
            adapter: first.adapter,
            carried: None,
            recent: first.recent.clone(),
            resume: None,
            retell: false,
            model: first.model.clone(),
            effort: first.effort.clone(),
            profile: first.profile.clone(),
            node: Arc::clone(&first.node),
            ends: first.ends,
            bot: first.bot.clone(),
        };
        let process = {
            let running = worker.running.as_mut().unwrap();
            // Opened ahead of a post: no thread yet.
            running.thread = None;
            TestRoom::of(&running.host)
        };
        assert!(worker.ready(&fresh(7)));
        assert_eq!(worker.running.as_ref().unwrap().thread, Some(7));
        assert!(!process.ended(), "the same process serves the new thread");
        assert!(issues.try_recv().is_err(), "nothing opened again");

        let mut other = fresh(7);
        other.bot.made = Some("b1".into());
        assert!(!worker.ready(&other));
        assert!(process.ended(), "another bot's message ends it");
        assert!(issues.try_recv().is_ok(), "and opens its own");
    }

    /// Mission-132 (review round 1, O3): an open ahead of a post that was
    /// handed over before an end is never opened: the box was left before
    /// the runner reached it.
    #[test]
    fn an_open_handed_over_before_an_end_opens_nothing() {
        let root = tempfile::tempdir().unwrap();
        let (runtime, received, one) = a_turn_and_one_waiting(root.path(), AdapterId::CLAUDE);
        let (issued, issues) = mpsc::channel();
        let platform: Arc<dyn DeskPlatform> = Issues::new(issued);
        let (runner, process, held) = idle_runner(&runtime, 0, one, platform);
        let mut open = the_next_message(&runtime, &received, one).opening();
        // Another thread's session, which the running process does not hold.
        open.thread = Some(9);
        open.resume = Some("s9".into());
        // The runner waits in an end before it, so both are handed over
        // before it reaches the open.
        let waits = held.lock().unwrap();
        assert!(runner.send(SeatOrder::End).is_ok());
        assert!(runner.send(SeatOrder::Open(Box::new(open))).is_ok());
        assert!(runner.send(SeatOrder::End).is_ok());
        drop(waits);
        drop(runner);
        assert!(process.ended());
        assert!(issues.try_recv().is_err(), "the given-up open opened");
    }

    /// mission-132, c2: a thread switched to another profile ends the
    /// process its seat holds in the old one, and the new profile is asked
    /// of its machine as a pane's start asks it (`launch::resolve`): one the
    /// machine refuses stops the turn with its reason, and nothing opens in
    /// the built-in default instead.
    #[test]
    fn a_thread_in_another_profile_ends_the_old_process_and_never_opens_in_the_default() {
        use super::super::profiles::tests::{listed, profile};
        let root = tempfile::tempdir().unwrap();
        let (runtime, received, one) = a_turn_and_one_waiting(root.path(), AdapterId::CLAUDE);
        let (issued, issues) = mpsc::channel();
        let mut worker = worker_running(&runtime, AdapterId::CLAUDE, one);
        worker.platform = Issues::new(issued);
        let process = room_of(&worker);
        {
            let mut guard = runtime.lock().unwrap();
            // The machine lists the profile; its node, asked when the seat
            // opens, keeps no profiles (no state folder in this test).
            listed(
                &mut guard,
                vec![profile(AdapterId::CLAUDE, "p-work", "work")],
            );
            assert!(event(
                &mut guard,
                "desk_select",
                json!({"thread": 1, "profile": "p-work"})
            ));
        }
        let next = the_next_message(&runtime, &received, one);
        assert_eq!(next.profile.target.profile.0, "p-work");
        worker.handle(SeatOrder::Send(Box::new(next)));
        assert!(process.ended(), "the old profile's process still runs");
        assert!(worker.running.is_none());
        assert!(issues.try_recv().is_err(), "a process was started");
        let runtime = runtime.lock().unwrap();
        let said = super::super::tests::items(&runtime)
            .into_iter()
            .rev()
            .find_map(|item| match item {
                crate::model::DeskItem::Notice { detail, .. } => detail,
                _ => None,
            });
        assert!(
            said.as_deref()
                .is_some_and(|detail| detail.contains("does not support profiles")),
            "{said:?}"
        );
    }

    /// S2, from the worker: a turn the agent answered past its cap ends
    /// with the process, in one report, so the message behind it waits for
    /// `다시 시작`; under the cap it goes at once.
    #[test]
    fn a_turn_past_the_cap_ends_with_its_process_and_sends_no_queued_message() {
        let root = tempfile::tempdir().unwrap();
        let (runtime, received, tag) = a_turn_and_one_waiting(root.path(), AdapterId::CLAUDE);
        let mut worker = worker_running(&runtime, AdapterId::CLAUDE, tag);
        worker.running.as_mut().unwrap().turn.end(tag);
        worker.turn_ended(
            tag,
            TurnOutcome::Done,
            Some("the agent left 60 processes".into()),
        );
        assert!(worker.running.is_none());
        assert_eq!(sends(&received), Vec::<String>::new());
        assert_eq!(after(&runtime), (false, 1, Some(DeskHostState::Stopped)));

        let root = tempfile::tempdir().unwrap();
        let (runtime, received, tag) = a_turn_and_one_waiting(root.path(), AdapterId::CLAUDE);
        let mut worker = worker_running(&runtime, AdapterId::CLAUDE, tag);
        worker.running.as_mut().unwrap().turn.end(tag);
        worker.turn_ended(tag, TurnOutcome::Done, None);
        assert_eq!(sends(&received), ["two"]);
        worker.end_process();
    }

    /// A node that answers `Call::PathFacts` with `exists` for each path, or
    /// does not answer.
    struct Facts(Option<Vec<(&'static str, bool)>>);

    impl crate::node_access::NodeLink for Facts {
        fn call(
            &self,
            call: hide_node_link::protocol::Call,
            _: std::time::Duration,
        ) -> Result<crate::node_access::LinkAnswer, crate::node_access::LinkError> {
            assert!(matches!(
                call,
                hide_node_link::protocol::Call::PathFacts { .. }
            ));
            let Some(facts) = &self.0 else {
                return Err(crate::node_access::LinkError::Unknown("timed out".into()));
            };
            let paths: serde_json::Map<String, Value> = facts
                .iter()
                .map(|(path, exists)| {
                    (
                        (*path).to_owned(),
                        json!({"comparison": path, "exists": exists}),
                    )
                })
                .collect();
            Ok(json!({"paths": paths, "repositories": {}}).into())
        }
    }

    #[test]
    fn a_desk_file_the_node_says_is_gone_stops_the_message_and_a_silent_node_does_not() {
        let files = [
            "/state/desk-attachments/a.png".to_owned(),
            "/state/desk-attachments/b.log".to_owned(),
        ];
        let both = Facts(Some(vec![
            ("/state/desk-attachments/a.png", true),
            ("/state/desk-attachments/b.log", true),
        ]));
        assert!(!files_gone(&both, &files));
        let one_gone = Facts(Some(vec![
            ("/state/desk-attachments/a.png", true),
            ("/state/desk-attachments/b.log", false),
        ]));
        assert!(files_gone(&one_gone, &files));
        assert!(!files_gone(&Facts(None), &files));
    }

    /// letter-47671, from the worker: a Codex turn whose model failed
    /// (429 here, as codex-acp 2.5.0 sent it) is answered `end_turn`, and
    /// still ends as a failed turn with Codex's words as its reason and no
    /// reply text; the message behind it goes next, as after any turn.
    #[test]
    fn a_turn_its_adapter_marked_failed_ends_failed_and_the_next_message_goes() {
        let root = tempfile::tempdir().unwrap();
        let (runtime, received, tag) = a_turn_and_one_waiting(root.path(), AdapterId::CODEX);
        let mut worker = worker_running(&runtime, AdapterId::CODEX, tag);
        let update = |update: Value| Incoming::Notification {
            method: "session/update".into(),
            params: json!({"sessionId": "s1", "update": update}),
        };
        worker.incoming(
            100,
            update(json!({"sessionUpdate": "session_info_update",
                "_meta": {"codex": {"threadStatus": {"type": "systemError"}}}})),
        );
        worker.incoming(
            101,
            update(
                json!({"sessionUpdate": "agent_message_chunk", "content": {"type": "text",
                "text": "exceeded retry limit, last status: 429 Too Many Requests\n\n"}}),
            ),
        );
        worker.incoming(
            102,
            Incoming::Reply {
                tag,
                result: Ok(json!({"stopReason": "end_turn", "usage": null,
                    "_meta": {"quota": {"token_count": null, "model_usage": []}}})),
            },
        );
        assert_eq!(sends(&received), ["two"]);
        let items = items(&runtime.lock().unwrap());
        assert!(
            !items
                .iter()
                .any(|item| matches!(item, DeskItem::Reply { .. })),
            "the error became a reply: {items:?}"
        );
        assert!(items.iter().any(|item| matches!(item,
            DeskItem::Notice { notice: DeskNotice::TurnFailed, detail: Some(detail), .. }
                if detail == "exceeded retry limit, last status: 429 Too Many Requests")));
        worker.end_process();
    }

    /// pi-acp 0.0.34 answers a turn its provider refused (a 401 for the key,
    /// 2026-12-23) as `end_turn` with nothing but its own status around it:
    /// the message is not answered, and the thread says so.
    #[test]
    fn a_turn_a_connector_ended_without_a_word_did_not_finish() {
        let root = tempfile::tempdir().unwrap();
        let (runtime, received, tag) = a_turn_and_one_waiting(root.path(), AdapterId::PI);
        let mut worker = worker_running(&runtime, AdapterId::PI, tag);
        for (number, running) in [(100, true), (101, false)] {
            let update = json!({"sessionUpdate": "session_info_update",
                "_meta": {"piAcp": {"queueDepth": 0, "running": running}}});
            worker.incoming(
                number,
                Incoming::Notification {
                    method: "session/update".into(),
                    params: json!({"sessionId": "s1", "update": update}),
                },
            );
        }
        worker.incoming(
            102,
            Incoming::Reply {
                tag,
                result: Ok(json!({"stopReason": "end_turn"})),
            },
        );
        let items = items(&runtime.lock().unwrap());
        assert!(items.iter().any(|item| matches!(
            item,
            DeskItem::Notice {
                notice: DeskNotice::TurnFailed,
                detail: None,
                limit: None,
                ..
            }
        )));
        assert_eq!(sends(&received), ["two"], "what waited still goes");
        worker.end_process();
    }

    /// Review F4-R2: a loaded session told older instructions gets the
    /// current ones with every ordinary message on the same process until a
    /// turn carrying them ends done. A prompt the agent refused leaves them
    /// owed, a late answer to an older prompt acknowledges nothing, and the
    /// thread keeps them untold until the turn that carried them ends done.
    #[test]
    fn replaced_instructions_go_again_on_the_same_process_until_a_turn_ends_done() {
        let root = tempfile::tempdir().unwrap();
        let (runtime, received, tag) = a_turn_and_one_waiting(root.path(), AdapterId::CODEX);
        let mut worker = worker_running(&runtime, AdapterId::CODEX, tag);
        let room = room_of(&worker);
        let done = |tag: u64| Incoming::Reply {
            tag,
            result: Ok(json!({"stopReason": "end_turn"})),
        };
        let refused = |tag: u64| Incoming::Reply {
            tag,
            result: Err(CallError::Rejected(hide_desk::rpc::RpcError {
                code: -32603,
                message: "Internal error".into(),
                data: None,
            })),
        };
        let told = |runtime: &Arc<Mutex<Runtime>>| {
            let runtime = runtime.lock().unwrap();
            runtime.desk.threads.line(1).unwrap().guide.clone()
        };
        let process = |worker: &SeatWorker| {
            let running = worker.running.as_ref().expect("the process stays");
            (running.host.room().to_owned(), running.session_id.clone())
        };
        // The prompts the agent process received, in order.
        let prompts = || -> Vec<String> {
            room.heard(Some(session::PROMPT))
                .iter()
                .map(|request| {
                    request["params"]["prompt"][0]["text"]
                        .as_str()
                        .unwrap()
                        .to_owned()
                })
                .collect()
        };
        let next = |runtime: &Arc<Mutex<Runtime>>, worker: &mut SeatWorker, text: &str| {
            say(&mut runtime.lock().unwrap(), json!({ "text": text }));
            let send = sent(&received);
            let tag = send.tag;
            worker.send(send);
            tag
        };
        let replaced = |text: &str| text.starts_with(hide_desk::INSTRUCTIONS_REPLACED);

        // The first turn ends; then the thread reads as one made before the
        // instructions changed, its session loaded and owed the current ones.
        worker.incoming(100, done(tag));
        runtime
            .lock()
            .unwrap()
            .desk
            .threads
            .line_mut(1)
            .unwrap()
            .guide = None;
        worker.running.as_mut().unwrap().guide =
            hide_desk::Guide::replacing(hide_desk::Recent::default());
        let opened = process(&worker);

        // The agent refuses the prompt that carries them; the process and
        // its session stay, and the thread keeps them untold.
        let two = sent(&received);
        let first = two.tag;
        worker.send(two);
        worker.incoming(101, refused(first));
        assert_eq!(process(&worker), opened);
        assert_eq!(told(&runtime), None);

        // The next message carries them again; an older prompt's late answer
        // while it runs acknowledges nothing, so they are still owed after
        // this one is refused too.
        let three = next(&runtime, &mut worker, "three");
        worker.incoming(102, done(first));
        assert_eq!(told(&runtime), None);
        worker.incoming(103, refused(three));
        assert_eq!(told(&runtime), None);

        // Carried again, and told once its turn ends done.
        let four = next(&runtime, &mut worker, "four");
        let said = Incoming::Notification {
            method: "session/update".into(),
            params: json!({"sessionId": "s1", "update": {"sessionUpdate": "agent_message_chunk",
                "content": {"type": "text", "text": "Four."}}}),
        };
        worker.incoming(104, said);
        worker.incoming(105, done(four));
        assert_eq!(process(&worker), opened);
        assert_eq!(told(&runtime), Some(hide_desk::instructions_digest()));

        next(&runtime, &mut worker, "five");
        crate::runtime::tests::wait_for("the agent process to read four prompts", || {
            prompts().len() >= 4
        });
        let texts = prompts();
        assert_eq!(texts.len(), 4, "{texts:?}");
        for (text, ends) in texts.iter().zip(["two", "three", "four"]) {
            assert!(replaced(text) && text.ends_with(ends), "{text}");
        }
        assert!(
            !replaced(&texts[3]) && texts[3].ends_with("five"),
            "{}",
            texts[3]
        );
        worker.end_process();
    }

    /// The line under Desk's reply says what the turn's newest call does:
    /// a call after the agent wrote is told even when it is the same kind
    /// as the one before, and an older call ending never brings its step
    /// back (review letter-48069).
    #[test]
    fn the_working_step_follows_the_newest_call_and_starts_over_after_text() {
        let root = tempfile::tempdir().unwrap();
        let (runtime, _received, tag) = a_turn_and_one_waiting(root.path(), AdapterId::CLAUDE);
        let mut worker = worker_running(&runtime, AdapterId::CLAUDE, tag);
        let update = |update: Value| Incoming::Notification {
            method: "session/update".into(),
            params: json!({"sessionId": "s1", "update": update}),
        };
        let call = |id: &str, kind: &str, input: Value| {
            update(
                json!({"sessionUpdate": "tool_call", "toolCallId": id, "kind": kind,
                "status": "in_progress", "rawInput": input}),
            )
        };
        let done = |id: &str| {
            update(
                json!({"sessionUpdate": "tool_call_update", "toolCallId": id, "status": "completed"}),
            )
        };
        let step = |runtime: &Arc<Mutex<Runtime>>| {
            runtime
                .lock()
                .unwrap()
                .snapshot
                .desk_live
                .as_ref()
                .and_then(|live| live.threads.get(&1).and_then(|turn| turn.step))
        };
        use crate::model::DeskStepKind;

        worker.incoming(100, call("a", "execute", json!({"command": "hide ps"})));
        assert_eq!(step(&runtime), Some(DeskStepKind::Sessions));
        worker.incoming(
            101,
            update(json!({"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": "Looking. "}})),
        );
        assert_eq!(step(&runtime), None);
        worker.incoming(
            102,
            call(
                "b",
                "execute",
                json!({"command": "hide agent show agent-1"}),
            ),
        );
        assert_eq!(step(&runtime), Some(DeskStepKind::Sessions));

        worker.incoming(103, call("c", "read", json!({"path": "/tmp/notes.md"})));
        assert_eq!(step(&runtime), Some(DeskStepKind::Files));
        worker.incoming(104, call("d", "execute", json!({"command": "hide ps"})));
        assert_eq!(step(&runtime), Some(DeskStepKind::Sessions));
        worker.incoming(105, done("c"));
        assert_eq!(step(&runtime), Some(DeskStepKind::Sessions));
        worker.incoming(
            106,
            update(json!({"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": "Two."}})),
        );
        worker.incoming(107, done("d"));
        assert_eq!(step(&runtime), None);
        worker.end_process();
    }

    /// The subagents a turn waits on are its thread's running work, as the
    /// ones it left in the background are, from when their call says what
    /// they do until it ends. Calls as claude-agent-acp 0.99.1 sent them to
    /// a bot on 2026-12-26: named `Task` with no input, then the input piece
    /// by piece, then progress whose `_meta` alone moves. One left in the
    /// background stays one line until the record lists it, and none outlives
    /// its turn.
    #[test]
    fn the_subagents_a_turn_waits_on_are_its_thread_s_running_work_until_their_calls_end() {
        let root = tempfile::tempdir().unwrap();
        let (runtime, _received, tag) = a_turn_and_one_waiting(root.path(), AdapterId::CLAUDE);
        let mut worker = worker_running(&runtime, AdapterId::CLAUDE, tag);
        let line = std::cell::Cell::new(100);
        let update = |worker: &mut SeatWorker, id: &str, fields: Value| {
            line.set(line.get() + 1);
            let mut update = json!({"sessionUpdate": "tool_call_update", "toolCallId": id,
                "_meta": {"claudeCode": {"toolName": "Agent"}}});
            session::merge_tool(&mut update, &fields);
            worker.incoming(
                line.get(),
                Incoming::Notification {
                    method: "session/update".into(),
                    params: json!({"sessionId": "s1", "update": update}),
                },
            );
        };
        let work = || {
            let mut runtime = runtime.lock().unwrap();
            runtime.snapshot_delta_payload(0);
            let section = runtime.snapshot.desk_threads.as_deref().unwrap();
            section.rows.last().unwrap().work.clone()
        };
        let named = |work: crate::model::DeskRunningWork| {
            assert_eq!(work.subagents as usize, work.subagent_rows.len());
            work.subagent_rows
                .into_iter()
                .map(|row| (row.kind.unwrap_or_default(), row.task.unwrap_or_default()))
                .collect::<Vec<_>>()
        };
        let row = |kind: &str, task: &str| (kind.to_owned(), task.to_owned());
        let announced = json!({"sessionUpdate": "tool_call", "title": "Task", "kind": "think", "status": "pending", "rawInput": {}});

        update(&mut worker, "a", announced.clone());
        assert!(work().is_empty(), "nothing says what it does yet");
        update(
            &mut worker,
            "a",
            json!({"title": "Mac prices", "rawInput": {"description": "Mac prices", "run_in_background": false}}),
        );
        update(&mut worker, "b", announced.clone());
        update(
            &mut worker,
            "b",
            json!({"rawInput": {"description": "Owner opinions", "subagent_type": "Explore", "prompt": "Read"}}),
        );
        // Another tool of the turn is no subagent.
        update(
            &mut worker,
            "c",
            json!({"sessionUpdate": "tool_call", "status": "pending", "rawInput": {"command": "ls"},
                "_meta": {"claudeCode": {"toolName": "Bash"}}}),
        );
        update(
            &mut worker,
            "a",
            json!({"status": "in_progress", "_meta": {"claudeCode": {"toolResponse": {"elapsedTimeSeconds": 30}}}}),
        );
        assert_eq!(
            named(work()),
            [row("", "Mac prices"), row("Explore", "Owner opinions")]
        );
        update(&mut worker, "a", json!({"status": "completed"}));
        assert_eq!(named(work()), [row("Explore", "Owner opinions")]);
        update(&mut worker, "b", json!({"status": "failed"}));
        assert!(work().is_empty());

        update(&mut worker, "d", announced.clone());
        update(
            &mut worker,
            "d",
            json!({"rawInput": {"description": "Watch the build", "run_in_background": true}}),
        );
        update(&mut worker, "d", json!({"status": "completed"}));
        assert_eq!(named(work()), [row("", "Watch the build")]);
        let grant = worker.running.as_ref().unwrap().grant;
        let listed = super::super::record::Started {
            id: "bg:a1".into(),
            kind: Some("subagent".into()),
            description: None,
            call: Some("d".into()),
            at_ms: Some(1),
            due_ms: None,
        };
        worker.handle(SeatOrder::Running {
            grant,
            work: vec![listed],
            unlisted: super::super::record::Unlisted::default(),
            idle: false,
        });
        assert_eq!(work().subagent_rows[0].id, "bg:a1");
        assert_eq!(named(work()), [row("", "Watch the build")]);

        update(&mut worker, "e", announced);
        update(
            &mut worker,
            "e",
            json!({"rawInput": {"description": "Cut short"}}),
        );
        assert_eq!(work().subagents, 2);
        runtime
            .lock()
            .unwrap()
            .test_seat_report(SeatReport::TurnEnded {
                tag,
                outcome: TurnOutcome::Cancelled,
            });
        assert_eq!(named(work()), [row("", "Watch the build")]);
        worker.end_process();
    }

    /// A turn that ended on a file read does not hide the next turn's first
    /// file read: what was told belongs to its turn (review letter-48079).
    #[test]
    fn the_next_turn_tells_its_first_step_even_when_the_last_turn_ended_on_it() {
        let root = tempfile::tempdir().unwrap();
        let (runtime, _received, tag) = a_turn_and_one_waiting(root.path(), AdapterId::CLAUDE);
        let mut worker = worker_running(&runtime, AdapterId::CLAUDE, tag);
        let read = |id: &str| {
            session::read_update(
                &json!({"sessionId": "s1", "update": {"sessionUpdate": "tool_call",
                "toolCallId": id, "kind": "read", "status": "in_progress",
                "rawInput": {"path": "/tmp/notes.md"}}}),
            )
        };
        let running = worker.running.as_mut().unwrap();
        let note = |running: &mut Running, number: u64, id: &str| {
            let update = read(id);
            running.turn.read(number, &update);
            let Update::Tool { id, call } = update else {
                panic!("a tool call reads as one");
            };
            running.note_step(&id, call)
        };
        assert_eq!(
            note(running, 100, "a"),
            Some((tag, permission::Step::Files))
        );
        running.turn.end(tag);
        running.turn.start(tag + 1, 200);
        assert_eq!(
            note(running, 201, "b"),
            Some((tag + 1, permission::Step::Files))
        );
        worker.end_process();
    }

    /// Mockup v3 section 8: each call the running turn makes, and each
    /// thought it shows, reaches the turn being written as a line, a call's
    /// updates moving its one line.
    #[test]
    fn a_turn_s_calls_and_thoughts_reach_the_answer_being_written() {
        let root = tempfile::tempdir().unwrap();
        let (runtime, _received, tag) = a_turn_and_one_waiting(root.path(), AdapterId::CODEX);
        let mut worker = worker_running(&runtime, AdapterId::CODEX, tag);
        let update = |worker: &mut SeatWorker, number: u64, update: Value| {
            worker.incoming(
                number,
                Incoming::Notification {
                    method: "session/update".into(),
                    params: json!({"sessionId": "s1", "update": update}),
                },
            );
        };
        update(
            &mut worker,
            100,
            json!({"sessionUpdate": "agent_thought_chunk", "content": {"type": "text", "text": "look "}}),
        );
        update(
            &mut worker,
            101,
            json!({"sessionUpdate": "agent_thought_chunk", "content": {"type": "text", "text": "first"}}),
        );
        update(
            &mut worker,
            102,
            json!({"sessionUpdate": "tool_call", "toolCallId": "t1", "title": "Bash",
            "kind": "execute", "status": "in_progress", "rawInput": {"command": "hide agent list"}}),
        );
        update(
            &mut worker,
            103,
            json!({"sessionUpdate": "tool_call_update", "toolCallId": "t1", "status": "failed"}),
        );
        let lines = runtime
            .lock()
            .unwrap()
            .snapshot
            .desk_live
            .as_ref()
            .unwrap()
            .threads[&1]
            .lines
            .clone();
        let [
            crate::model::DeskTurnLine::Thought { at: 0, text },
            crate::model::DeskTurnLine::Tool { at: 0, call },
        ] = lines.as_slice()
        else {
            panic!("a thought then a call: {lines:?}");
        };
        assert_eq!(text, "look first");
        assert_eq!(
            (call["toolCallId"].as_str(), call["status"].as_str()),
            (Some("t1"), Some("failed"))
        );
        assert_eq!(call["rawInput"]["command"], "hide agent list");
        worker.end_process();
    }

    /// The core's own node as Desk's record read meets it: each read of
    /// the session's record answers the next page and says it was read.
    struct RecordNode {
        pages: Mutex<std::collections::VecDeque<Value>>,
        reads: Mutex<Vec<hide_session::thread::ThreadRead>>,
        read: Mutex<Sender<()>>,
    }

    impl crate::node_access::NodeLink for RecordNode {
        fn reader_features(&self) -> Option<&hide_node_link::sessions::ReaderFeatures> {
            static READERS: std::sync::LazyLock<hide_node_link::sessions::ReaderFeatures> =
                std::sync::LazyLock::new(hide_node_link::sessions::ReaderFeatures::implemented);
            Some(&READERS)
        }

        fn call(
            &self,
            call: hide_node_link::protocol::Call,
            _: std::time::Duration,
        ) -> Result<hide_node_link::LinkAnswer, hide_node_link::LinkError> {
            let hide_node_link::protocol::Call::SessionThread { request } = call else {
                panic!("Desk's record read asks only for the session's thread");
            };
            assert_eq!(
                (
                    request.reference_kind.as_str(),
                    request.reference_value.as_str()
                ),
                ("id", "s1")
            );
            let mut reads = self.reads.lock().unwrap();
            reads.push(request.read);
            let at = reads.len();
            let page = self.pages.lock().unwrap().pop_front().unwrap_or(json!([]));
            let cursor = |at: usize| json!({"position": at, "incarnation": "f"});
            let _ = self.read.lock().unwrap().send(());
            Ok(hide_node_link::LinkAnswer::Parsed(json!({
                "updates": page, "start": cursor(at - 1), "before": null,
                "end": cursor(at), "more": false, "skipped": {},
            })))
        }
    }

    /// The adapter ends a turn its agent started on its own the same way
    /// whether the provider refused it or not, writes the refusal as its
    /// words, and may tell no end at all: the record says it, so the thread
    /// stands failed with nothing to return.
    #[test]
    fn a_turn_of_the_agents_own_ends_as_its_record_says() {
        for (wrote, told, failed) in [
            ("error", true, true),
            ("limit", true, true),
            ("error", false, true),
            ("words", true, false),
        ] {
            let case = format!("{wrote}, told: {told}");
            let root = tempfile::tempdir().unwrap();
            let (mut runtime, received) = runtime(root.path());
            event(&mut runtime, "desk_select", json!({"agent": "claude"}));
            say(&mut runtime, json!({"text": "Build it"}));
            let one = sent(&received);
            opened(&mut runtime, AdapterId::CLAUDE);
            let runtime = Arc::new(Mutex::new(runtime));
            let mut worker = worker_running(&runtime, AdapterId::CLAUDE, one.tag);
            let (read, _reads) = mpsc::channel();
            let node = Arc::new(RecordNode {
                pages: Mutex::default(),
                reads: Mutex::default(),
                read: Mutex::new(read),
            });
            let (orders, ordered) = mpsc::channel();
            worker.orders = orders;
            let running = worker.running.as_mut().unwrap();
            running.record = Some(
                super::super::record::Follow::start_every(
                    super::super::record::Record::of(
                        AdapterId::CLAUDE,
                        "s1",
                        "/desk",
                        Default::default(),
                    )
                    .unwrap(),
                    worker.orders.clone(),
                    running.grant,
                    std::time::Duration::from_millis(5),
                )
                .unwrap(),
            );
            running.node = Some(node.clone());
            let update = |update: Value| Incoming::Notification {
                method: "session/update".into(),
                params: json!({"sessionId": "s1", "update": update}),
            };
            let said = |text: &str| json!({"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": text}});
            worker.incoming(100, update(said("It builds.")));
            worker.incoming(
                101,
                Incoming::Reply {
                    tag: one.tag,
                    result: Ok(json!({"stopReason": "end_turn"})),
                },
            );
            assert!(!after(&runtime).0, "{case}");

            let words = "API Error: Unable to connect";
            let mut line = match wrote {
                "words" => said(words),
                reason => json!({"sessionUpdate": "tool_call_update", "toolCallId": "turn_end:r1",
                    "_meta": {"hide": {"turn_end": {"reason": reason}}}}),
            };
            line["_meta"]["hide"]["at_ms"] = json!(crate::links::now_ms());
            worker.incoming(102, update(said(words)));
            assert!(after(&runtime).0, "{case}: its own turn runs");
            // The record is read on while it does.
            node.pages.lock().unwrap().push_back(json!([line]));
            if told {
                worker.incoming(
                    103,
                    update(
                        json!({"sessionUpdate": "usage_update", "used": 1, "size": 2,
                        "cost": {"amount": 0.1, "currency": "USD"}}),
                    ),
                );
            }
            loop {
                let order = ordered
                    .recv_timeout(std::time::Duration::from_secs(10))
                    .unwrap_or_else(|_| panic!("{case}: no end"));
                let ends = matches!(order, SeatOrder::OwnEnd { .. });
                worker.handle(order);
                if ends {
                    break;
                }
            }
            assert!(!after(&runtime).0, "{case}: it ended");
            let runtime = runtime.lock().unwrap();
            let line = runtime.desk.threads.line(one.thread).unwrap();
            assert_eq!(
                line.stopped,
                failed.then_some(crate::desk::thread_store::ThreadStopped::Failed),
                "{case}"
            );
            assert_eq!(line.limit.is_some(), wrote == "limit", "{case}");
            let notice = items(&runtime).into_iter().find_map(|item| match item {
                DeskItem::Notice {
                    notice: DeskNotice::TurnFailed,
                    detail,
                    ..
                } => detail,
                _ => None,
            });
            assert_eq!(notice.as_deref(), failed.then_some(words), "{case}");
        }
    }

    /// Claude Code's ACP adapter tells nothing when background work ends
    /// (seen in a real Desk turn, node bg-end-line); the record does, and
    /// its reader's line reaches the turn where it stood when the record
    /// wrote it, after the calls Desk saw before then and above the words
    /// that followed, even when the read that finds it lands after the turn
    /// closed. The record is read on a thread of its own, forward from
    /// where the last read ended, so an end is never taken twice, and an
    /// end it wrote before the prompt is no turn's.
    #[test]
    fn a_background_end_the_record_holds_reaches_the_turn_where_it_stood_then() {
        let root = tempfile::tempdir().unwrap();
        let (runtime, _received, tag) = a_turn_and_one_waiting(root.path(), AdapterId::CLAUDE);
        let mut worker = worker_running(&runtime, AdapterId::CLAUDE, tag);
        // The reader's lines, in the shape `hide_session::thread` makes them.
        let call = |id: &str| json!({"sessionUpdate": "tool_call", "toolCallId": id, "title": "Bash", "kind": "execute", "status": "completed"});
        let start = |at: u64| {
            json!({"sessionUpdate": "tool_call_update", "toolCallId": "bg:b1",
            "_meta": {"hide": {"at_ms": at, "background_start": {"kind": "command", "call": "toolu_1"}}}})
        };
        let end = |task: &str, at: u64| {
            json!({"sessionUpdate": "tool_call", "toolCallId": format!("bg:{task}"), "title": "", "kind": "execute", "status": "failed",
            "_meta": {"hide": {"at_ms": at, "background_end": {"result": "failed", "kind": "command", "exit_code": 3,
                "description": "Build the candidate", "call": "toolu_1"}}}})
        };
        let (read, reads_done) = mpsc::channel();
        let node = Arc::new(RecordNode {
            pages: Mutex::new(
                [
                    json!([end("old", 500), call("toolu_1")]),
                    // The record had not written the work yet.
                    json!([]),
                ]
                .into(),
            ),
            reads: Mutex::new(Vec::new()),
            read: Mutex::new(read),
        });
        let (orders, ordered) = mpsc::channel();
        worker.orders = orders;
        let running = worker.running.as_mut().unwrap();
        running.record = Some(
            // No read but the ones asked for.
            super::super::record::Follow::start_every(
                super::super::record::Record::of(
                    AdapterId::CLAUDE,
                    "s1",
                    "/desk",
                    Default::default(),
                )
                .unwrap(),
                worker.orders.clone(),
                running.grant,
                std::time::Duration::from_secs(3_600),
            )
            .unwrap(),
        );
        running.node = Some(node.clone());
        running.since_ms = 1_000;
        // Waits for the record's next read and hands the worker what it found.
        let settle = |worker: &mut SeatWorker, marks: usize| {
            reads_done
                .recv_timeout(std::time::Duration::from_secs(10))
                .unwrap();
            for _ in 0..marks {
                let order = ordered
                    .recv_timeout(std::time::Duration::from_secs(10))
                    .unwrap();
                assert!(matches!(order, SeatOrder::Background { .. }));
                worker.handle(order);
            }
        };
        let update = |worker: &mut SeatWorker, number: u64, update: Value| {
            worker.incoming(
                number,
                Incoming::Notification {
                    method: "session/update".into(),
                    params: json!({"sessionId": "s1", "update": update}),
                },
            );
        };
        let said = |text: &str| json!({"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": text}});
        update(&mut worker, 100, said("Starting."));
        update(&mut worker, 101, call("toolu_1"));
        settle(&mut worker, 0);
        update(&mut worker, 102, call("toolu_2"));
        settle(&mut worker, 0);
        // The record writes the work after both calls and before the words
        // that follow, on the same clock: each waits for the clock to move.
        let tick = || {
            let from = crate::links::now_ms();
            loop {
                let now = crate::links::now_ms();
                if now > from {
                    return now;
                }
                std::hint::spin_loop();
            }
        };
        let then = tick();
        node.pages.lock().unwrap().push_back(json!([
            start(then),
            end("b1", then),
            call("toolu_3")
        ]));
        tick();
        update(&mut worker, 103, said("It failed."));
        worker.incoming(
            104,
            Incoming::Reply {
                tag,
                result: Ok(json!({"stopReason": "end_turn"})),
            },
        );
        assert!(
            runtime
                .lock()
                .unwrap()
                .desk
                .test_seat()
                .turn
                .as_ref()
                .is_none_or(|turn| turn.tag != tag)
        );
        settle(&mut worker, 2);
        let reads = node.reads.lock().unwrap().clone();
        assert!(
            matches!(
                reads.as_slice(),
                [
                    hide_session::thread::ThreadRead::Newest,
                    hide_session::thread::ThreadRead::From(_),
                    hide_session::thread::ThreadRead::From(_)
                ]
            ),
            "{reads:?}"
        );
        let items = items(&runtime.lock().unwrap());
        let Some(DeskItem::Reply { text, lines, .. }) = items
            .iter()
            .find(|item| matches!(item, DeskItem::Reply { .. }))
        else {
            panic!("the turn left no reply: {items:?}");
        };
        assert_eq!(text, "It failed.");
        let read: Vec<(usize, &str, &str)> = lines
            .iter()
            .map(|line| {
                let crate::model::DeskTurnLine::Tool { at, call } = line else {
                    panic!("only activity and calls: {lines:?}");
                };
                (
                    *at,
                    call["sessionUpdate"].as_str().unwrap(),
                    call["toolCallId"]
                        .as_str()
                        .or_else(|| call.pointer("/content/text").and_then(Value::as_str))
                        .unwrap(),
                )
            })
            .collect();
        assert_eq!(
            read,
            [
                (0, "agent_message_chunk", "Starting."),
                (0, "tool_call", "toolu_1"),
                (0, "tool_call", "toolu_2"),
                (0, "tool_call_update", "bg:b1"),
                (0, "tool_call", "bg:b1"),
            ]
        );
        let crate::model::DeskTurnLine::Tool { call: ended, .. } = &lines[4] else {
            unreachable!()
        };
        assert_eq!(
            ended["_meta"]["hide"]["background_end"],
            json!({"result": "failed", "kind": "command", "exit_code": 3,
                "description": "Build the candidate", "call": "toolu_1"})
        );
        worker.end_process();
    }

    /// A turn the operator stopped reads as stopped even when its adapter
    /// marked it failed on the way out: `cancelled` comes before the mark,
    /// so no failed line shows for a turn the operator ended.
    #[test]
    fn a_cancelled_turn_its_adapter_marked_failed_reads_as_stopped() {
        let root = tempfile::tempdir().unwrap();
        let (runtime, received, tag) = a_turn_and_one_waiting(root.path(), AdapterId::CODEX);
        let mut worker = worker_running(&runtime, AdapterId::CODEX, tag);
        worker.incoming(
            100,
            Incoming::Notification {
                method: "session/update".into(),
                params: json!({"sessionId": "s1", "update": {"sessionUpdate": "session_info_update",
                    "_meta": {"codex": {"threadStatus": {"type": "systemError"}}}}}),
            },
        );
        worker.incoming(
            101,
            Incoming::Reply {
                tag,
                result: Ok(json!({"stopReason": "cancelled"})),
            },
        );
        assert_eq!(sends(&received), ["two"]);
        let items = items(&runtime.lock().unwrap());
        assert!(
            !items.iter().any(|item| matches!(
                item,
                DeskItem::Notice {
                    notice: DeskNotice::TurnFailed,
                    ..
                }
            )),
            "a stopped turn read as failed: {items:?}"
        );
        worker.end_process();
    }

    #[test]
    fn a_failed_turn_names_the_agent_s_own_first_line_and_nothing_hide_s() {
        let rejected = |message: &str| {
            CallError::Rejected(hide_desk::rpc::RpcError {
                code: -32603,
                message: message.into(),
                data: None,
            })
        };
        assert_eq!(
            reason(&rejected("Rate limit reached\n  at provider.ts:12")),
            Some("Rate limit reached".into())
        );
        let long = reason(&rejected(&"x".repeat(500))).unwrap();
        assert_eq!(long.chars().count(), MAX_REASON_CHARS);
        assert!(long.ends_with("x…"), "a cut reason says so: {long}");
        assert_eq!(reason(&rejected("  ")), None);
        for nothing_to_act_on in [
            CallError::Unanswered,
            CallError::Busy,
            CallError::Closed("eof".into()),
        ] {
            assert_eq!(reason(&nothing_to_act_on), None);
        }
    }

    /// letter-47232: a refusal is for the sign-in when it is ACP's
    /// `auth_required`, or any refusal of an agent that said it is signed
    /// out; an open it refused so reads as the sign-in line, not a stop.
    #[test]
    fn a_refusal_after_the_agent_said_it_is_signed_out_is_a_sign_in_refusal() {
        let rejected = |code: i64| {
            CallError::Rejected(hide_desk::rpc::RpcError {
                code,
                message: "Internal error".into(),
                data: None,
            })
        };
        assert!(session::signs_in(&rejected(session::AUTH_REQUIRED), false));
        assert!(!session::signs_in(&rejected(-32603), false));
        assert!(session::signs_in(&rejected(-32603), true));
        assert!(!session::signs_in(&CallError::Closed("eof".into()), true));
        assert_eq!(
            open_refusal(
                OpenError::Failed("session/new: rejected -32603".into()),
                true
            ),
            OpenError::Login
        );
        assert_eq!(
            open_refusal(OpenError::Failed("x".into()), false),
            OpenError::Failed("x".into())
        );
    }

    /// B25: the bot's Memory a new session's first message carries, for an
    /// agent whose hooks give no Memory (Grok), is recorded as an agent's own
    /// session-start index is, once that message is in the session: the
    /// cards it lists were given, so one quiet past
    /// the stale line stays fresh, and the session that got them may not
    /// report one stale on an index line alone, where before it read as
    /// never given.
    #[test]
    fn a_bot_s_memory_in_a_first_message_is_recorded_as_given_to_that_session() {
        const DAY_MS: u64 = 24 * 60 * 60 * 1000;
        let root = tempfile::tempdir().unwrap();
        let (runtime, received, one) = a_turn_and_one_waiting(root.path(), AdapterId::GROK);
        runtime.lock().unwrap().install_worker_context(
            Arc::downgrade(&runtime),
            crate::handle::ChangeNotifier::noop(),
        );
        let (database, node, link) = {
            let runtime = runtime.lock().unwrap();
            (
                runtime.memory_database_path(),
                runtime.node.clone(),
                runtime.own_node(),
            )
        };
        // The bot's folder, its Memory on with one card learned 40 days ago.
        let folder = root.path().join("bot");
        std::fs::create_dir_all(&folder).unwrap();
        let project = crate::memory_hook::project_identity(
            link.as_ref(),
            &node,
            &hide_platform::path::to_wire_lossy(&folder),
            std::time::Duration::from_secs(10),
        )
        .unwrap();
        let learned = crate::links::now_ms() - 40 * DAY_MS;
        {
            let mut store = hide_memory::MemoryStore::open(&database).unwrap();
            store
                .ensure_project(&project.id, &project.root, node.as_str())
                .unwrap();
            store.set_enabled(&project.id, true, true).unwrap();
            store
                .apply_candidates(
                    &hide_memory::AnalysisBatch {
                        id: "learned".into(),
                        project_id: project.id.clone(),
                        provider: "claude".into(),
                        analysis_provider: "claude".into(),
                        session_id: "earlier".into(),
                        content_hash: "learned".into(),
                        created_at_unix_ms: learned,
                    },
                    &[hide_memory::Candidate {
                        text: "Count the statistics from the newest origin".into(),
                        title: String::new(),
                        aliases: Vec::new(),
                        kind: hide_memory::CandidateKind::Rule,
                        confidence: 0.9,
                        salience: 0.9,
                        source_offsets: vec![1],
                        human_offsets: vec![1],
                        source_times: Default::default(),
                        source_words: Default::default(),
                        cited_paths: Vec::new(),
                        relation: hide_memory::CandidateRelation::New,
                    }],
                )
                .unwrap();
        }
        let memory = SeatMemory {
            database: database.clone(),
            node,
            bot: "b1".to_owned(),
            memory: crate::desk::bots::BotMemory {
                id: project.id.clone(),
                root: hide_platform::path::to_wire_lossy(&project.root),
            },
        };

        let start = std::time::Instant::now();
        let first = Arc::new(std::sync::atomic::AtomicBool::new(true));
        let expired = memory.context_at(AdapterId::GROK, "expired", move || {
            if first.swap(false, Ordering::Relaxed) {
                start
            } else {
                start + std::time::Duration::from_secs(2)
            }
        });
        assert!(expired.is_none());

        // The thread's next message opens a new session of the bot.
        let mut worker = worker_running(&runtime, AdapterId::GROK, one);
        let room = room_of(&worker);
        let mut two = the_next_message(&runtime, &received, one);
        two.resume = None;
        two.bot.memory = Some(memory);
        let mut retell = two.opening();
        let opened = worker.running.take().unwrap();
        let session = opened.session_id.clone();
        assert!(worker.start_opened(&two.opening(), opened, false, Choices::default()));
        worker.send(two);

        let stale = |store: &mut hide_memory::MemoryStore| {
            store
                .report_stale(
                    &project.id,
                    1,
                    &hide_memory::StaleReporter {
                        runtime: AdapterId::GROK.as_str(),
                        session_id: &session,
                        report_offset: None,
                    },
                    "moved",
                    crate::links::now_ms(),
                )
                .unwrap()
        };
        // Waited for by reading alone: a report polled in a loop is a write
        // that held the store while the receipt was written, and the
        // receipt was refused as `database is locked`.
        crate::runtime::tests::wait_for("the session's Memory receipt", || {
            let read = rusqlite::Connection::open_with_flags(
                &database,
                rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
            )
            .unwrap();
            read.query_row(
                "SELECT EXISTS(SELECT 1 FROM injection_receipts WHERE project_id=?1 AND session_id=?2)",
                rusqlite::params![project.id, session],
                |row| row.get::<_, bool>(0),
            )
            .unwrap_or(false)
        });
        let mut store = hide_memory::MemoryStore::open(&database).unwrap();
        assert!(matches!(
            stale(&mut store),
            hide_memory::StaleOutcome::Refused(hide_memory::StaleRefusal::IndexOnly)
        ));
        let aged = store
            .age_cards(&project.id, crate::links::now_ms())
            .unwrap();
        assert!(aged.staled.is_empty(), "{aged:?}");
        let card = store.item_by_number(&project.id, 1).unwrap().unwrap();
        assert_eq!(card.aging, hide_memory::Aging::Fresh);
        // The index names the bot's card by the bot, apart from its
        // project's bare `m1`, while the receipt keeps the store's name.
        let first = room.wait_heard(Some(session::PROMPT), 1)[0]["params"]["prompt"][0]["text"]
            .as_str()
            .expect("the first message")
            .to_owned();
        assert!(first.contains("\nb1:m1 "), "{first}");
        assert!(first.contains("items=\"m1@"), "{first}");
        let running = worker.running.as_mut().unwrap();
        running.guide.told();
        let message = |running: &mut Running| {
            running.guide.message(
                hide_desk::Place::Conversation,
                hide_desk::Placement::PerTask,
                hide_desk::commands::Kind::Message,
                "continue",
            )
        };
        assert!(!message(running).contains("\nb1:m1 "));
        running.prepare_guide(&retell, false);
        assert_eq!(message(running).matches("\nb1:m1 ").count(), 1);
        running.guide.told();
        assert!(!message(running).contains("\nb1:m1 "));
        // An agent whose own hooks give Memory gets the bot's there, beside
        // its project's, at every start, compaction and prompt (ADR 0068):
        // its first message carries no bot index, and none is recorded here.
        retell.adapter = AdapterId::CLAUDE;
        running.prepare_guide(&retell, true);
        let first = message(running);
        assert!(first.starts_with(hide_desk::INSTRUCTIONS), "{first}");
        assert!(!first.contains("Bot Memory index"), "{first}");
        assert!(!first.contains("\nb1:m1 "), "{first}");
        assert!(running.memory.is_none());
        assert_eq!(MEMORY_READ, std::time::Duration::from_secs(2));
        worker.end_process();
    }

    /// The work still running is named as a pane row names its subagents:
    /// a command by its command's first line, a subagent by what it was
    /// asked and the agent's name for its kind, from the call that started
    /// it; one whose call the session no longer remembers by what the
    /// record says of it; subagents apart from the rest, each oldest first.
    #[test]
    fn running_work_is_named_by_the_call_that_started_it() {
        use crate::model::SubagentRowSnapshot;
        let announced = HashMap::from([
            (
                "toolu_1".to_owned(),
                json!({"title": "Bash", "rawInput": {"command": "npm test\n--watch", "description": "Run the tests"}}),
            ),
            (
                "toolu_2".to_owned(),
                json!({"title": "Task", "rawInput": {"description": "Find the cap", "prompt": "Read every file", "subagent_type": "Explore"}}),
            ),
        ]);
        let started = |id: &str, kind: &str, call: &str, description: Option<&str>, at: u64| {
            super::super::record::Started {
                id: id.into(),
                kind: Some(kind.into()),
                description: description.map(str::to_owned),
                call: Some(call.into()),
                at_ms: Some(at),
                due_ms: None,
            }
        };
        let work = running_work(
            &[
                started("bg:b1", "command", "toolu_1", None, 10),
                started("bg:b2", "subagent", "toolu_2", None, 20),
                started("bg:b3", "monitor", "toolu_gone", Some("Watch the log"), 30),
            ],
            super::super::record::Unlisted::default(),
            &announced,
        );
        let row = |id: &str, kind: Option<&str>, task: &str, at: u64| SubagentRowSnapshot {
            id: id.into(),
            kind: kind.map(str::to_owned),
            task: Some(task.into()),
            started_unix_ms: Some(at),
        };
        assert_eq!(
            work.background_rows,
            [
                row("bg:b1", None, "npm test", 10),
                row("bg:b3", None, "Watch the log", 30)
            ]
        );
        assert_eq!(
            work.subagent_rows,
            [row("bg:b2", Some("Explore"), "Find the cap", 20)]
        );
        assert_eq!((work.subagents, work.background), (1, 2));
    }

    /// Past [`MAX_NAMED_RUNNING`] of a kind the row counts the rest and
    /// names the oldest, and counts what the record counts unlisted with its
    /// kind, so nothing still running reads as ended.
    #[test]
    fn running_work_past_its_named_cap_is_counted_whole() {
        let work: Vec<_> = (0..MAX_NAMED_RUNNING as u64 + 6)
            .map(|at| super::super::record::Started {
                id: format!("bg:b{at}"),
                kind: Some("command".into()),
                description: Some(format!("job {at}")),
                call: None,
                at_ms: Some(at),
                due_ms: None,
            })
            .collect();
        let unlisted = super::super::record::Unlisted {
            subagents: 2,
            other: 3,
        };
        let named = running_work(&work, unlisted, &HashMap::new());
        assert_eq!(named.background, MAX_NAMED_RUNNING as u32 + 6 + 3);
        assert_eq!(named.background_rows.len(), MAX_NAMED_RUNNING);
        assert_eq!(named.background_rows[0].id, "bg:b0");
        assert_eq!(named.subagents, 2);
        assert!(named.subagent_rows.is_empty());
    }
}
