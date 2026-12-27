//! A node's terminal service (PRD core-host-node-terminal): its panes'
//! attaches, the bytes that flow through them and the rules they keep.
//!
//! The core decides which panes attach and says so with
//! [`TerminalControl`]; this service attaches, holds, writes and reads, and
//! tells the core what changed with [`TerminalReport`]. A key from the screen
//! reaches a pane's writer through [`TerminalNode::type_into`] and a frame reaches
//! the screen through the [`OutputSink`], neither passing the core.
//!
//! The rules are the ones the core ran before this layer (D-12): an attach
//! waits for a size, a frame at a grid the view is not drawn at is held
//! until a full frame at the view's grid, a failed attach is retried four
//! times, and keys typed before a pane
//! can take them are held within their caps.
//!
//! One lock guards the service. A key, a frame and a control each take it
//! for a few map lookups; nothing under it waits on a process, a socket or
//! the core. Reports are handed to their sink under it, so a pane's states
//! keep their order. Output is decided under it and handed to its sink
//! after it, in the order it was decided ([`Deliveries`]), so encoding a
//! large frame for the screens holds up no key or control. Each sink must
//! return at once and never call back.

mod command;
pub mod copies;
pub mod device;
mod echo_timing;
pub mod engine_panes;
pub mod flight;
pub mod holder;
mod input;
pub use input::{KeySenders, Refusal, Refusals, Unreported};
mod permit;
pub mod protocol;
pub mod router;
pub mod session;

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::panic::{self, AssertUnwindSafe};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, Weak};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use hide_node_link::terminal::{
    AttachmentInputOutcome, GridSize, KeyTarget, MAX_ATTACHED_PANES, MAX_ATTACHMENT_INPUT_BYTES,
    MAX_FRAME_WATCHES, PaneTerminalState, ScreenInput, TerminalControl, TerminalNode,
    TerminalReport,
};
use serde_json::json;

use self::input::{
    AttachmentHold, HeldChunk, InputFact, InputFacts, KeyRoute, PaneHold, Requests, Typed, Typist,
};
use self::protocol::SessionEvent;
pub use self::session::{Attacher, Cleanup, OpenFailure, SessionEvents, SessionWriter, Transport};
use self::session::{ChildHold, Children, Session};

/// Where a node's frames go: the screen-side hub on this machine, or the
/// link up from a device.
pub trait OutputSink: Send + Sync {
    /// One pane's bytes, in order. Called with the service's lock released,
    /// one call at a time per service: it must never call the service.
    fn output(&self, pane: &str, bytes: &[u8], full: bool);
    /// The pane's output so far is no longer anyone's: it was released or is
    /// gone.
    fn forget(&self, pane: &str);
    /// The text the pane's program wrote to the clipboard (OSC 52), for the
    /// screen that looks at it to put on its own clipboard once. It is no
    /// part of the pane's output: a sink never keeps it for a screen that
    /// connects or draws the pane again later.
    fn clipboard(&self, pane: &str, text: &[u8]);
    /// The grid the pane's output that follows was drawn at, told before a
    /// frame that starts the pane's picture and whenever it changes. Only a
    /// sink that draws for a screen with no view of its own listens (a
    /// guest node's tap).
    fn grid(&self, _pane: &str, _rows: u16, _cols: u16) {}
    /// The node refused typed input for `pane` ([`KEYS_NOT_SENT`]): the sink
    /// tells the screens it serves that typed there, and answers whether the
    /// node's linked core is told too. Asked whether a core is linked or
    /// not, so a screen that typed hears it either way. Called with the
    /// service's lock held, unlike [`OutputSink::output`]: it takes only its
    /// own locks and never calls the service. A sink that serves no screen
    /// of its own leaves it to the core.
    fn key_refused(&self, pane: &str, kind: &'static str, senders: KeySenders) -> bool;
}

pub use hide_node_link::terminal::ReportSink;

/// Panes a node tracks that were never asked to attach, each named by a
/// screen's view or a core control. At it, those only a view named are
/// forgotten (`Inner::forget_unowned`); with none to forget, a view of a
/// pane the node does not know is refused.
const MAX_UNATTACHED_PANES: usize = 2 * MAX_ATTACHED_PANES;

/// The refusals of typed input the operator can act on while the pane
/// stays connected: keys a pane's hold or writer could not take, keys a
/// link or tap never sent, and keys a link ended on before anything came
/// back after them, which may not have arrived. A node reports them as
/// errors; a device's and a guest's reach the operator's screen as this
/// node's do, and the screen shows each as the input-lost notice
/// (`web/src/errorNotice.ts`,
/// `KEYS_LOST`, which also holds the core's own hold failure). Every other
/// error a device sends stays a note in the log.
pub const KEYS_NOT_SENT: [&str; 3] = [
    "terminal.input_discarded",
    "terminal.input_unconfirmed",
    "terminal.input_overflow",
];

/// Seconds between a failed control attach and its next attempt, and before
/// each attempt to open a pane's lost facts watch again (`holder::watch`).
const RETRY_SECONDS: [u64; 4] = [5, 10, 20, 30];
/// How long a close waits for the attach children it ended to exit. Each
/// one's reaper ends its child within about a second and a quarter (the
/// release's answer, then a short wait before it kills), so this is a
/// hang guard rather than a pace.
const CLOSE_WITHIN: Duration = Duration::from_secs(5);

/// What a node does on its own about a failed attach.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RetryPolicy {
    /// Try again on [`RETRY_SECONDS`] while the pane is shown, then wait for
    /// the operator's Reconnect.
    Automatic,
    /// Wait for the operator's Reconnect. A device's panes have always been
    /// left to their connection's own reconnect.
    Manual,
}

/// The state a session close leaves its pane in when attaching again
/// cannot help, by the close's category; `None` for a close that may be
/// tried again. Only a pane's holder names these (`holder::category`).
fn final_close(category: &str) -> Option<&'static str> {
    match category {
        "program_exited" | "terminated" => Some("ended"),
        "taken_over" => Some("taken_over"),
        "unsupported_holder_version" => Some("unsupported"),
        _ => None,
    }
}

/// The key refusal a holder's close names: the holder drops the input a
/// connection sent when it closes it for input its program could not take
/// in time (`input_queue_full`) or that the pane's terminal refused
/// (`input_failed`), so whoever typed it is told.
fn dropped_input(category: &str) -> Option<&'static str> {
    match category {
        "input_queue_full" => Some("terminal.input_overflow"),
        "input_failed" => Some("terminal.input_discarded"),
        _ => None,
    }
}

#[derive(Clone, Debug)]
struct Recovery {
    due: Option<Instant>,
    retries: usize,
    reason: String,
    last_attempt_at_unix_ms: Option<u64>,
}

impl Recovery {
    fn new(now: Instant, reason: String) -> Self {
        Self {
            due: Some(now + Duration::from_secs(RETRY_SECONDS[0])),
            retries: 0,
            reason,
            last_attempt_at_unix_ms: None,
        }
    }

    fn advance(&mut self, now: Instant) -> bool {
        if self.due.is_none_or(|due| now < due) {
            return false;
        }
        if self.retries == RETRY_SECONDS.len() {
            self.due = None;
            return false;
        }
        self.retries += 1;
        // Give the final attempt time to receive a frame before exhausting it.
        let seconds = RETRY_SECONDS.get(self.retries).copied().unwrap_or(5);
        self.due = Some(now + Duration::from_secs(seconds));
        true
    }

    fn decision(&self) -> &'static str {
        if self.due.is_some() {
            "automatic_bounded"
        } else {
            "manual"
        }
    }

    fn message(&self) -> String {
        if self.due.is_none() {
            format!(
                "{}. Automatic retries exhausted; use Reconnect to try again.",
                self.reason
            )
        } else if self.retries == 0 {
            format!("{}. Retrying in 5 seconds.", self.reason)
        } else {
            format!(
                "Retrying terminal connection ({}/4). {}.",
                self.retries, self.reason
            )
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct Lifecycle {
    state: &'static str,
    message: Option<String>,
    generation: u64,
    attempt: u64,
    exit_category: Option<String>,
    retry_decision: &'static str,
}

impl Default for Lifecycle {
    fn default() -> Self {
        Self {
            state: "idle",
            message: None,
            generation: 0,
            attempt: 0,
            exit_category: None,
            retry_decision: "automatic_initial",
        }
    }
}

#[derive(Default)]
struct Pane {
    senders: KeySenders,
    lifecycle: Lifecycle,
    /// The generation a session of this pane may deliver for.
    current_generation: Option<u64>,
    session: Option<Session>,
    pending_spawn: Option<SpawnRequest>,
    /// The core's input waiting on the writer, with who typed it.
    commands: Vec<(command::Receipt, Typist)>,
    release_after_input: Option<String>,
    /// The PTY size last settled, which an attach asks for.
    size: Option<GridSize>,
    /// `size` is the one the pane's holder had when it attached with none
    /// decided, so the first view's grid is the one it takes, as an attach
    /// after that view would have.
    size_from_holder: bool,
    /// The last attempt opened the pane as a holder pane. One that did not
    /// (its holder was not started yet) holds back no attach once it is.
    attempted_as_holder: bool,
    /// The grid the screen draws the pane at, which a frame must match.
    view: Option<GridSize>,
    recovery: Option<Recovery>,
    need_full: bool,
    foreign_grid: Option<GridSize>,
    /// The grid the output sink was last told this pane is drawn at.
    told_grid: Option<GridSize>,
    awaiting_size: bool,
    closing: bool,
    asleep: bool,
    asleep_reported: bool,
    hold: PaneHold,
    /// While the core's own engine types letters into the pane: the
    /// operator's keys typed meanwhile, written after the last letter's
    /// submit in the order typed (PRD engine-bundle-3-core-owns D-13).
    letter: Option<LetterHold>,
    /// Held keys being written into the pane's program, from a submit on
    /// (`Inner::replay`).
    replay: Option<input::Replay>,
    /// The wheel turned while no session was open to take it.
    wheel: Option<HeldWheel>,
    reported: Option<PaneTerminalState>,
}

impl Pane {
    /// The session a screen's wheel or pointer event goes to: none while the
    /// pane is attached only for the engine's input, which its screens read as
    /// released.
    fn screen_session(&self) -> Option<&Session> {
        self.session
            .as_ref()
            .filter(|_| self.release_after_input.is_none())
    }
}

/// A wheel held for a pane until a session takes it: its signed lines
/// joined, and when the last of them was turned, which is its place among the
/// keys held for the pane. It keeps no cell, since the program under the
/// pointer then may not be the one that takes it.
struct HeldWheel {
    lines: i32,
    at: Instant,
}

impl HeldWheel {
    fn write(&self, session: &Session) -> Result<(), session::WriteRefused> {
        if self.lines == 0 {
            return Ok(());
        }
        session.scroll(self.lines, None, None, 0)
    }
}

/// The keys held while letters are typed into a pane, and how many letters
/// are being typed: a letter that begins while another is typed shares its
/// hold, and the keys are written once the last of them has been submitted.
#[derive(Default)]
struct LetterHold {
    letters: usize,
    keys: PaneHold,
}

struct SpawnRequest {
    pane: String,
    generation: u64,
    /// `None` only for a pane that keeps its own size
    /// ([`Attacher::keeps_own_size`]).
    size: Option<GridSize>,
}

type SpawnedSession = (Session, Box<dyn SessionEvents>, Option<GridSize>);

struct Attachment {
    pane: String,
    hold: AttachmentHold,
    /// The paste and what was held behind it are in the session's writer;
    /// keys typed now follow them there.
    delivering: bool,
}

/// A pane's input to the holder that runs it now (with-hide/hide-private#646):
/// the writers of its sessions that still write or whose connection the
/// holder still reads, and whether any write to this holder failed, which
/// stays until the holder changes, since what reached the holder is then
/// not known. A session whose writer ended having written everything and
/// whose connection ended leaves no trace, so it holds no more than those
/// sessions and one flag. The pane's next session opens only once the
/// connections counted here have ended (`Shared::spawn`): the holder drops
/// what an earlier connection sent once a later one takes it over.
#[derive(Default)]
struct HolderInput {
    running: Vec<session::WriterLife>,
    failed: bool,
}

/// The most writers of one pane's sessions counted at once. A released or
/// replaced session's writer and connection end within its release's bound
/// (`Session::drop`), so more than this many still counted means attaches
/// came faster than sessions end; the pane's input is then counted as not
/// known rather than counted further.
const MAX_HOLDER_WRITERS: usize = 8;

impl HolderInput {
    /// Takes out the sessions whose writer and connection both ended,
    /// keeping a failure.
    fn fold(&mut self) {
        self.running.retain(|life| {
            match life.end() {
                session::WriterEnd::Running => return true,
                session::WriterEnd::Settled => {}
                session::WriterEnd::Failed => self.failed = true,
            }
            !life.decided_clear()
        });
    }

    /// The sessions the pane's next one waits on: those whose connection is
    /// not decided yet, which the holder may still read, and those that left
    /// a doubt for it to tell.
    fn open_connections(&self) -> Vec<session::WriterLife> {
        self.running
            .iter()
            .filter(|life| !life.decided_clear())
            .cloned()
            .collect()
    }

    /// Counts `life`, a new session's writer, within [`MAX_HOLDER_WRITERS`].
    fn count(&mut self, pane: &str, life: session::WriterLife) {
        self.fold();
        if self.running.len() >= MAX_HOLDER_WRITERS {
            self.running.remove(0);
            if !self.failed {
                crate::diagnostic!(json!({
                    "component": "terminal_session",
                    "kind": "terminal.holder_writers_over_cap",
                    "pane_id": pane,
                    "cap": MAX_HOLDER_WRITERS,
                }));
            }
            self.failed = true;
        }
        self.running.push(life);
    }
}

#[derive(Default)]
struct Inner {
    panes: HashMap<String, Pane>,
    /// Panes whose next frame the core waits on, and when it asked: kept
    /// apart from `panes`, since the core watches a pane it just created
    /// before it attaches it, and a watch must not hold a pane's place.
    watches: HashMap<String, Instant>,
    requests: Requests,
    facts: HashMap<String, InputFacts>,
    /// The pane the core's keyboard is in, as the core last said or as the
    /// last screen key moved it.
    focus_pane: Option<String>,
    shown: HashSet<String>,
    attachment: Option<Attachment>,
    next_generation: u64,
    reports: Vec<(TerminalReport, KeySenders)>,
    /// Output decided by the work under the lock now, handed over after it.
    deliveries: Vec<Delivery>,
    spawns: Vec<(SpawnRequest, ChildHold)>,
    retired: Vec<Session>,
    /// What each pane's input to the holder that runs it now has come to
    /// ([`HolderInput`]), kept apart from the pane's sessions, so a release,
    /// an attach of this pane or another, or a forget leaves it, and set
    /// back only when the pane's holder changes ([`Service::holder_replaced`]).
    holder_input: BTreeMap<String, HolderInput>,
    /// Something may now be due earlier than the clock's current wait.
    wake_clock: bool,
    refusals: Refusals,
    /// Its owner ended it ([`Service::close`]): no session starts again.
    closed: bool,
    permits: Arc<std::sync::atomic::AtomicUsize>,
}

#[derive(Default)]
struct Clock {
    stopping: bool,
    /// Moves whenever a deadline may have moved, so a wake between the
    /// clock reading its deadline and waiting on it is never lost.
    version: u64,
}

/// What the service hands its output sink, decided under its lock.
enum Delivery {
    Output {
        pane: String,
        bytes: Vec<u8>,
        full: bool,
    },
    Forget {
        pane: String,
    },
    Clipboard {
        pane: String,
        text: Vec<u8>,
    },
    Grid {
        pane: String,
        size: GridSize,
    },
}

/// Output decided under the service's lock and not yet handed to the sink.
/// Each batch is queued before the lock is released, so the queue holds
/// output in the order it was decided, and one thread at a time hands it
/// over. A session's reader returns only once its batch was handed, so it
/// is slowed by its own frames and the queue holds at most one frame batch
/// per reader. Every other caller (a control or a key from the core, the
/// clock, an attach) never waits, and what it queues (a notice, a forget) is
/// small. A thread hands over its own batch and any of those small
/// deliveries, never another reader's frame: that reader is waiting to take
/// it, with whatever small deliveries follow it. So a control never waits
/// on, or encodes, a frame. A sink that panics is logged and the next
/// delivery goes on.
#[derive(Default)]
struct Deliveries {
    /// Each delivery, and whether the thread that queued it waits for it.
    queue: VecDeque<(Delivery, bool)>,
    /// Deliveries queued, and handed to the sink, since the service started.
    queued: u64,
    handed: u64,
    /// A thread is handing the queue over.
    handing: bool,
}

struct Shared {
    inner: Mutex<Inner>,
    deliveries: Mutex<Deliveries>,
    handed: Condvar,
    wake: Condvar,
    clock: Mutex<Clock>,
    attacher: Box<dyn Attacher>,
    outputs: Arc<dyn OutputSink>,
    reports: Arc<dyn ReportSink>,
    policy: RetryPolicy,
    children: Arc<Children>,
}

/// A node's terminals. Dropping it ends every session it holds and joins
/// its clock.
pub struct Service {
    shared: Arc<Shared>,
    clock: Option<JoinHandle<()>>,
}

/// The refusal of input other than the sleep's own to a pane whose agent
/// is asleep.
pub(crate) const PANE_ASLEEP: &str = "pane_asleep";

fn asleep_message(pane: &str) -> String {
    format!("Pane {pane}'s agent is asleep; input was not sent")
}

fn unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| {
            u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX)
        })
}

impl Service {
    /// Whether `pane`'s agent is asleep, as the core last told this node.
    pub(crate) fn asleep(&self, pane: &str) -> bool {
        self.shared
            .run(|inner, _| inner.panes.get(pane).is_some_and(|entry| entry.asleep))
    }

    /// Waits until everything handed to `pane`'s session writers before this
    /// call has been written to the holder that runs it now, up to `within`:
    /// the current session's, and those of the sessions released or replaced
    /// before it, whose writers write what they were handed until they end.
    /// A write to this holder that ever failed, or one still waiting when
    /// `within` passes, is an error: what reached the holder is then not
    /// known. Input held for the pane, for its attach or behind a letter, is
    /// not waited for: a pane that is asleep drops or refuses it when it is
    /// written.
    pub(crate) fn writes_settled(&self, pane: &str, within: Duration) -> Result<(), String> {
        let deadline = Instant::now() + within;
        let failed =
            || format!("a write to pane {pane}'s holder failed, so what reached it is not known");
        let (done, settled) = std::sync::mpsc::channel();
        let (earlier, handed) = self.shared.run(|inner, _| {
            let current = inner
                .panes
                .get(pane)
                .and_then(|entry| entry.session.as_ref());
            let input = inner.holder_input.entry(pane.to_owned()).or_default();
            input.fold();
            if input.failed {
                return Err(failed());
            }
            let current_life = current.map(Session::life);
            let earlier: Vec<_> = input
                .running
                .iter()
                .filter(|life| {
                    !current_life
                        .as_ref()
                        .is_some_and(|current| current.same(life))
                })
                .cloned()
                .collect();
            let Some(session) = current else {
                return Ok((earlier, false));
            };
            session
                .after_writes(session::Written::new(move |written| {
                    let _ = done.send(written);
                }))
                .map(|()| (earlier, true))
                .map_err(|refused| refused.message(pane))
        })?;
        for life in earlier {
            if let Err(why) = life.settled_by(deadline) {
                self.shared.run(|inner, _| {
                    if let Some(input) = inner.holder_input.get_mut(pane) {
                        input.fold();
                    }
                });
                return Err(format!(
                    "an earlier session's writes to pane {pane}'s holder {why}, within {within:?}"
                ));
            }
        }
        if !handed {
            return Ok(());
        }
        let left = deadline.saturating_duration_since(Instant::now());
        match settled.recv_timeout(left) {
            Ok(true) => Ok(()),
            Ok(false) | Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => Err(failed()),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => Err(format!(
                "the writes to pane {pane}'s holder were not done within {within:?}"
            )),
        }
    }

    /// A node's start found `pane`'s holder running. The pane attaches now
    /// only if its screen was already asked for: the core reads its saved
    /// layout before the node has said which holders run, so the panes it
    /// shows may have asked first and been refused, and those attach at once
    /// rather than on their retry clock. A pane nobody asked for stays
    /// unattached until a screen shows it or input needs it, so the panes on
    /// screen never wait behind the attach cap for panes no one looks at.
    pub(crate) fn holder_found(&self, pane: &str) {
        self.shared.run(|inner, shared| {
            let asked = inner
                .panes
                .get(pane)
                .is_some_and(|entry| !matches!(entry.lifecycle.state, "idle" | "released"));
            if asked {
                inner.control(
                    shared,
                    TerminalControl::Attach {
                        pane: pane.to_owned(),
                        size: None,
                        manual: false,
                    },
                );
            }
        });
    }

    /// A new holder runs `pane` in place of the one that ran it: the pane's
    /// input state starts afresh for it, and in the same step the pane is
    /// attached again under a new generation, as an operator's Reconnect
    /// is (a manual attach, since the renewal's close left the screen
    /// closing, which an ordinary attach does not open again; the size the
    /// core named for the pane is kept and sent to the holder). So a session
    /// of the earlier holder, current or still opening, is
    /// retired or never installed, its writer's late end lands in the state
    /// it was counted in, which is gone, and no writer of the new holder is
    /// counted before the state it belongs to exists. A pane no screen holds
    /// is not attached: one attached only for the engine's input is released
    /// now, its session and any opening one retired even while a caller's
    /// input or a letter has yet to let go of it, and a released one stays
    /// so, until the next input attaches it to the new holder
    /// (`Inner::attach_for_input`).
    pub(crate) fn holder_replaced(&self, pane: &str) {
        self.shared.run(|inner, shared| {
            inner.holder_input.remove(pane);
            let entry = inner.panes.get(pane);
            let for_input = entry.and_then(|entry| entry.release_after_input.clone());
            let released = entry.is_some_and(|entry| {
                entry.session.is_none() && matches!(entry.lifecycle.state, "released" | "idle")
            });
            if let Some(message) = for_input {
                // Retired even while a caller's input or a letter has yet to
                // let go of the pane: nothing of the earlier holder outlives
                // its replacement.
                inner.retire_released(pane, message);
                return;
            }
            if released {
                return;
            }
            inner.control(
                shared,
                TerminalControl::Attach {
                    pane: pane.to_owned(),
                    size: None,
                    manual: true,
                },
            );
        });
    }

    /// The holder that ran `pane` is ended and none runs it: what was
    /// written to it is no longer anyone's.
    pub(crate) fn holder_gone(&self, pane: &str) {
        self.shared.run(|inner, _| {
            inner.holder_input.remove(pane);
        });
    }

    fn route_input(&self, target: KeyTarget, chunk: HeldChunk) {
        let now = Instant::now();
        self.shared
            .run(|inner, _| inner.route_input(target, chunk, now));
    }

    /// What a screen typed or pasted: the operator's input, taken and held
    /// the same way whichever it is.
    fn operator_input(
        &self,
        target: KeyTarget,
        input: Typed,
        typed_at_unix_ms: u64,
        senders: KeySenders,
    ) {
        self.route_input(
            target,
            HeldChunk {
                command: None,
                permit: None,
                typed_at: Instant::now(),
                typed_at_unix_ms,
                input,
                by: Typist::Operator,
                senders,
            },
        );
    }

    /// Types `input` into `pane` as the core's own engine, behind every key
    /// typed there before it. It is not the operator's typing: no input fact
    /// is reported for it, and a letter's hold does not take it. A pane no
    /// screen holds is attached for it and released once the input ends
    /// (`Inner::attach_for_input`), and the input waits in the pane's hold
    /// as a new pane's keys do (64 KiB, 3 s). While the pane is asleep only
    /// the sleep's own input ([`Typist::Sleeper`]) is taken; any other is
    /// refused here, to its caller, and one queued when the pane went to
    /// sleep is cancelled ([`TerminalControl::Asleep`]).
    fn type_input(
        &self,
        pane: &str,
        input: Typed,
        by: Typist,
    ) -> Result<(), hide_node_link::holders::HolderError> {
        if input.len() > hide_node_link::terminal::INPUT_HOLD_LIMIT_BYTES {
            return Err(command::refused(
                "pane_input_limit",
                "Pane input exceeds the held-input byte limit",
            ));
        }
        let now = Instant::now();
        let receipt = self.shared.run(|inner, shared| {
            if inner.closed || !inner.takes_input(shared, pane) {
                return Err(command::refused(
                    "pane_input_unavailable",
                    "Pane input has no live terminal owner",
                ));
            }
            if by != Typist::Sleeper && inner.panes.get(pane).is_some_and(|entry| entry.asleep) {
                return Err(command::refused(PANE_ASLEEP, &asleep_message(pane)));
            }
            let (receipt, command) = command::Receipt::take(&inner.permits)?;
            inner.attach_for_input(shared, pane, now);
            inner
                .panes
                .get_mut(pane)
                .expect("checked above")
                .commands
                .push((receipt.clone(), by));
            inner.route_input(
                KeyTarget::Pane(pane.to_owned()),
                HeldChunk {
                    typed_at: now,
                    typed_at_unix_ms: unix_ms(),
                    input,
                    by,
                    senders: KeySenders::default(),
                    permit: None,
                    command: Some(command),
                },
                now,
            );
            Ok(receipt)
        })?;
        struct Input<'a> {
            service: &'a Service,
            pane: &'a str,
            receipt: command::Receipt,
        }
        impl Drop for Input<'_> {
            fn drop(&mut self) {
                self.receipt.cancel("Pane input caller ended");
                self.service.shared.run(|inner, _| {
                    if let Some(entry) = inner.panes.get_mut(self.pane) {
                        entry
                            .commands
                            .retain(|(receipt, _)| receipt != &self.receipt);
                        entry.hold.discard_finished_commands();
                    }
                    inner.finish_input_release(self.pane);
                });
            }
        }
        let input = Input {
            service: self,
            pane,
            receipt,
        };
        input.receipt.wait()
    }

    /// Types a letter into `pane` as the core's own engine: one submission
    /// of `text`'s parts, then `submit` once `gap` has passed since the text
    /// was written ([`Typed::Submit`]);
    /// the holder that owns the program's terminal keeps the gap there, and
    /// a holder built before submissions is refused it. The
    /// operator's keys typed into the pane until the submission was handed
    /// to the pane's writer are held, at most 64 KiB and 3 s as a new pane's
    /// are, and written after it in the order typed, so none lands inside
    /// the letter and none is lost (PRD engine-bundle-3-core-owns D-13). The
    /// hold ends on every way out, a panic included.
    fn type_letter(
        &self,
        pane: &str,
        text: Vec<Typed>,
        submit: Typed,
        gap: Duration,
    ) -> Result<(), hide_node_link::holders::HolderError> {
        struct Letter<'a> {
            service: &'a Service,
            pane: &'a str,
        }
        impl Drop for Letter<'_> {
            fn drop(&mut self) {
                let now = Instant::now();
                self.service
                    .shared
                    .run(|inner, _| inner.end_letter(self.pane, now));
            }
        }
        let _work = self.shared.run(|inner, shared| {
            if inner.closed
                || !inner.takes_input(shared, pane)
                || inner.panes.get(pane).is_some_and(|entry| entry.closing)
            {
                return Err(command::refused(
                    "pane_input_unavailable",
                    "Pane input has no live terminal owner",
                ));
            }
            if inner.panes.get(pane).is_some_and(|entry| entry.asleep) {
                return Err(command::refused(PANE_ASLEEP, &asleep_message(pane)));
            }
            let work = command::Work::take(&inner.permits)?;
            inner
                .panes
                .get_mut(pane)
                .expect("checked above")
                .letter
                .get_or_insert_with(LetterHold::default)
                .letters += 1;
            Ok(work)
        })?;
        let _letter = Letter {
            service: self,
            pane,
        };
        let part = |typed: Typed| match typed {
            Typed::Bytes(bytes) => Ok(hide_holder_protocol::SubmitPart::Input(bytes)),
            Typed::Paste(text) => Ok(hide_holder_protocol::SubmitPart::Paste(text)),
            Typed::Keys(keys) => Ok(hide_holder_protocol::SubmitPart::Keys(keys)),
            Typed::Submit(_) => Err(command::refused(
                "pane_input_invalid",
                "A letter's text or submit is not a submission of its own",
            )),
        };
        if text.len() > hide_holder_protocol::MAX_SUBMIT_PARTS {
            return Err(command::refused(
                "pane_input_invalid",
                "A letter's text has more parts than a submission takes",
            ));
        }
        if gap > hide_holder_protocol::MAX_SUBMIT_GAP {
            return Err(command::refused(
                "pane_input_invalid",
                "A letter's submit gap is longer than a submission takes",
            ));
        }
        let submission = hide_holder_protocol::Submit {
            text: text.into_iter().map(part).collect::<Result<_, _>>()?,
            gap,
            enter: part(submit)?,
        };
        self.type_input(pane, Typed::Submit(Box::new(submission)), Typist::Engine)
    }
}

impl Inner {
    /// One letter typed into `pane` ended. Once the last has, the keys the
    /// letters held go ahead of the pane's replay queue when it has one,
    /// since they were typed before the fork held the pane, or are written
    /// in the order typed.
    fn end_letter(&mut self, pane: &str, now: Instant) {
        let Some(entry) = self.panes.get_mut(pane) else {
            return;
        };
        let Some(letter) = entry.letter.as_mut() else {
            return;
        };
        letter.letters -= 1;
        if letter.letters > 0 {
            return;
        }
        let Some(held) = entry.letter.take() else {
            return;
        };
        let (keys, stale) = held.keys.take_in_order(now);
        self.refuse_discarded(pane, stale, now);
        let Some(entry) = self.panes.get_mut(pane) else {
            return;
        };
        if let Some(replay) = entry.replay.as_mut() {
            if replay.put_first(pane, keys) {
                let request = replay.request.clone();
                self.replay_overflowed(request);
            }
        } else {
            for chunk in keys {
                self.route_input(KeyTarget::Pane(pane.to_owned()), chunk, now);
            }
        }
        self.pump_replay(pane, now);
        self.finish_input_release(pane);
    }

    /// The replay queue for `request` dropped keys past its cap: the core
    /// asks the operator to type them again (the fork's input-loss notice).
    fn replay_overflowed(&mut self, request: String) {
        self.report(TerminalReport::RequestDiscarded {
            request,
            reason: "limit".to_owned(),
        });
    }

    fn route_input(&mut self, target: KeyTarget, chunk: HeldChunk, now: Instant) {
        let target = match target {
            // A request holds the operator's keys typed into a new pane until
            // its agent runs; the engine's own typing there (that agent's
            // start line) is what the request waits for, so it is never held
            // behind it.
            KeyTarget::Pane(ref pane) if !chunk.by.engine() => self
                .requests
                .holder(pane)
                .map(KeyTarget::Request)
                .unwrap_or(target),
            _ => target,
        };
        self.record_senders(&target, chunk.senders);
        match target {
            KeyTarget::Pane(pane) => self.write_key(&pane, chunk, true, now),
            KeyTarget::Request(request) => match self.requests.route(&request, chunk) {
                (KeyRoute::Pane(pane), Some(chunk)) => self.write_key(&pane, chunk, false, now),
                (KeyRoute::Dropped { limit: true }, _) => {
                    self.report(TerminalReport::RequestDiscarded {
                        request,
                        reason: "limit".to_owned(),
                    })
                }
                (KeyRoute::Held, _) => self.wake_clock = true,
                _ => {}
            },
        }
        self.expire_fork_input(now);
    }

    /// A refusal answers this input without ending its existing owner.
    /// Record its origin there even when preflight sends no bytes onward.
    fn record_senders(&mut self, target: &KeyTarget, senders: KeySenders) -> KeySenders {
        match target {
            KeyTarget::Pane(pane) => {
                if let Some(entry) = self.panes.get_mut(pane) {
                    entry.senders |= senders;
                    return entry.senders;
                }
            }
            KeyTarget::Request(request) => {
                let (pane, senders) = self.requests.record_senders(request, senders);
                if let Some(pane) = pane
                    && let Some(entry) = self.panes.get_mut(&pane)
                {
                    entry.senders |= senders;
                    return entry.senders;
                }
                return senders;
            }
        }
        senders
    }
}

impl Service {
    pub fn start(
        attacher: Box<dyn Attacher>,
        outputs: Arc<dyn OutputSink>,
        reports: Arc<dyn ReportSink>,
        policy: RetryPolicy,
    ) -> std::io::Result<Self> {
        let shared = Arc::new(Shared {
            inner: Mutex::default(),
            deliveries: Mutex::default(),
            handed: Condvar::new(),
            wake: Condvar::new(),
            clock: Mutex::default(),
            attacher,
            outputs,
            reports,
            policy,
            children: Arc::default(),
        });
        let clock_shared = Arc::downgrade(&shared);
        let clock = thread::Builder::new()
            .name("hide-node-terminal-clock".into())
            .spawn(move || run_clock(clock_shared))?;
        Ok(Self {
            shared,
            clock: Some(clock),
        })
    }

    /// Panes holding a session or starting one.
    pub fn attached(&self) -> usize {
        self.shared.lock().attached()
    }

    /// Ends every session it holds and starts none after, and returns once
    /// each session it opened has been released: its owner ended (a core
    /// whose role stopped; a node whose link ended, in a process that goes
    /// on as a core), whoever still holds the service. A holder
    /// takes one connection at a time, so the role that follows starts only
    /// after this returns. A session still open after [`CLOSE_WITHIN`] is
    /// left to its reaper and logged.
    pub fn close(&self) {
        self.shared.run(|inner, _| {
            inner.closed = true;
            inner.wake_clock = true;
            for (pane, session) in &mut inner.panes {
                for (receipt, _) in &session.commands {
                    receipt.cancel("Terminal service closed");
                }
                log_discarded(pane, session.hold.discard("service_closed"));
                if let Some(replay) = session.replay.take() {
                    replay.discard(pane, "service_closed");
                }
            }
            for (_, mut pane) in inner.panes.drain() {
                inner.retired.extend(pane.session.take());
            }
            inner.requests.close();
        });
        let live = self.shared.children.wait_gone(CLOSE_WITHIN);
        if live > 0 {
            crate::diagnostic!(json!({
                "component": "terminal_session",
                "kind": "terminal.close_unfinished",
                "live": live,
                "within_ms": CLOSE_WITHIN.as_millis() as u64,
            }));
        }
    }
}

impl Drop for Service {
    fn drop(&mut self) {
        self.shared.clock_lock().stopping = true;
        self.shared.wake.notify_all();
        // Sessions end with their panes: their reapers release and end the
        // attach children.
        self.close();
        if let Some(clock) = self.clock.take() {
            let _ = clock.join();
        }
    }
}

impl Service {
    pub fn type_from(
        &self,
        target: KeyTarget,
        input: ScreenInput,
        typed_at_unix_ms: u64,
        senders: KeySenders,
    ) {
        // A paste the pane's holder could not queue whole would reach the
        // program cut, with its first lines entered, so it is refused whole
        // and nothing is sent.
        if let ScreenInput::Paste(text) = &input
            && text.len() > hide_holder_protocol::MAX_WHOLE_PASTE
        {
            let subject = match &target {
                KeyTarget::Pane(pane) | KeyTarget::Request(pane) => pane.clone(),
            };
            let bytes = text.len();
            self.shared.run(|inner, _| {
                let senders = inner.record_senders(&target, senders);
                inner.refuse_from(
                    &subject,
                    "terminal.input_overflow",
                    format!(
                        "A paste of {bytes} bytes into {subject} is more than its pane takes at once ({} bytes); nothing was sent",
                        hide_holder_protocol::MAX_WHOLE_PASTE
                    ),
                    Instant::now(),
                    senders,
                )
            });
            return;
        }
        let typed = match input {
            ScreenInput::Keys(bytes) => Typed::Bytes(bytes),
            ScreenInput::Paste(text) => Typed::Paste(text),
        };
        self.operator_input(target, typed, typed_at_unix_ms, senders);
    }
}

impl TerminalNode for Service {
    fn input_permit(
        &self,
        pane: &str,
        bytes: usize,
        reply: hide_node_link::terminal::InputPermitReply,
    ) {
        use hide_node_link::terminal::InputPermitError;
        if bytes > hide_node_link::terminal::INPUT_HOLD_LIMIT_BYTES {
            reply(Err(InputPermitError::Limit));
            return;
        }
        let count = Arc::clone(&self.shared.lock().permits);
        let Some(permit) = permit::Permit::take(&count, reply) else {
            return;
        };
        self.route_input(
            KeyTarget::Pane(pane.to_owned()),
            HeldChunk {
                typed_at: Instant::now(),
                typed_at_unix_ms: unix_ms(),
                input: Typed::Bytes(vec![0; bytes.max(1)]),
                by: Typist::Operator,
                senders: KeySenders::default(),
                command: None,
                permit: Some(permit),
            },
        );
    }

    fn control(&self, control: TerminalControl) {
        self.shared
            .run(|inner, shared| inner.control(shared, control));
    }

    fn type_into(&self, target: KeyTarget, input: ScreenInput, typed_at_unix_ms: u64) {
        self.type_from(target, input, typed_at_unix_ms, KeySenders::CORE);
    }

    fn view(&self, pane: &str, size: GridSize, new_view: bool) {
        let now = Instant::now();
        self.shared.run(|inner, shared| {
            // A screen names the panes it draws, and nothing but the cap
            // keeps a client from naming panes no node has.
            if !inner.panes.contains_key(pane) && inner.unattached() >= MAX_UNATTACHED_PANES {
                inner.forget_unowned();
            }
            if !inner.panes.contains_key(pane) && inner.unattached() >= MAX_UNATTACHED_PANES {
                inner.refuse(
                    pane,
                    "terminal.pane_limit",
                    format!(
                        "This machine already tracks {MAX_UNATTACHED_PANES} panes that were never attached; Pane {pane} was not drawn"
                    ),
                    now,
                );
                return;
            }
            let entry = inner.panes.entry(pane.to_owned()).or_default();
            let changed = entry.view.replace(size) != Some(size);
            if !changed && !new_view {
                return;
            }
            entry.need_full = true;
            // A holder pane attached at its own size before any grid was
            // decided (a pane its node started while no view drew it) takes
            // the view's, which the core sees as the size the pane already
            // has and so never sends.
            if entry.size_from_holder && entry.size != Some(size) {
                inner.resize(shared, pane, size, now);
                return;
            }
            // The core sends no resize for a grid that did not change, so a
            // view at the grid the session runs at asks for the whole screen
            // here, as a redraw does; any other grid's resize brings one.
            if entry.size == Some(size)
                && let Some(session) = entry
                    .session
                    .as_ref()
                && let Err(refused) = session.redraw(size.rows, size.cols)
            {
                let message = refused.message(pane);
                inner.error(pane, "terminal.resize_failed", message);
            }
        });
    }

    fn redraw(&self, pane: &str) {
        self.shared.run(|inner, _| inner.redraw(pane, "redraw"));
    }
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn deliveries_lock(&self) -> MutexGuard<'_, Deliveries> {
        self.deliveries
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Hands the queued output to the sink: this thread's batch, numbered
    /// `first..=through`, and the deliveries no thread waits for. A thread
    /// that `waits` (a session's reader) returns once its batch was handed;
    /// any other returns as soon as its batch is another thread's to hand.
    fn hand_over(&self, first: u64, through: u64, waits: bool) {
        // Whether this thread may hand the next delivery over: one of its
        // own batch, or one whose thread does not wait for it. Past its own
        // batch, the next reader's frame is that reader's to hand.
        let mine = |deliveries: &Deliveries| {
            deliveries.queue.front().is_some_and(|(_, waited_for)| {
                !*waited_for || (waits && (first..=through).contains(&(deliveries.handed + 1)))
            })
        };
        let mut deliveries = self.deliveries_lock();
        loop {
            if deliveries.handed >= through {
                return;
            }
            if !deliveries.handing && mine(&deliveries) {
                break;
            }
            if !waits {
                return;
            }
            deliveries = self
                .handed
                .wait(deliveries)
                .unwrap_or_else(|poisoned| poisoned.into_inner());
        }
        deliveries.handing = true;
        while mine(&deliveries) {
            let (delivery, _) = deliveries.queue.pop_front().expect("looked at above");
            drop(deliveries);
            let handed = panic::catch_unwind(AssertUnwindSafe(|| match &delivery {
                Delivery::Output { pane, bytes, full } => self.outputs.output(pane, bytes, *full),
                Delivery::Forget { pane } => self.outputs.forget(pane),
                Delivery::Clipboard { pane, text } => self.outputs.clipboard(pane, text),
                Delivery::Grid { pane, size } => self.outputs.grid(pane, size.rows, size.cols),
            }));
            if handed.is_err() {
                let (pane, what) = match &delivery {
                    Delivery::Output { pane, .. } => (pane, "output"),
                    Delivery::Forget { pane } => (pane, "forget"),
                    Delivery::Clipboard { pane, .. } => (pane, "clipboard"),
                    Delivery::Grid { pane, .. } => (pane, "grid"),
                };
                crate::diagnostic!(json!({
                    "component": "terminal_session",
                    "kind": "terminal.sink_panicked",
                    "pane_id": pane,
                    "forget": what == "forget",
                    "delivery": what,
                }));
            }
            // A frame's bytes are freed before the queue's lock is taken.
            drop(delivery);
            deliveries = self.deliveries_lock();
            deliveries.handed += 1;
        }
        deliveries.handing = false;
        drop(deliveries);
        // The next delivery is a waiting reader's frame: it takes it now.
        self.handed.notify_all();
    }

    fn clock_lock(&self) -> MutexGuard<'_, Clock> {
        self.clock
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Runs `work` under the lock and sends its reports before the lock is
    /// released, so two threads' reports reach the core in the order their
    /// work ran and a pane's older state never lands after a newer one; then
    /// starts its attaches and wakes the clock when a deadline may have
    /// moved, with the lock released.
    fn run<T>(self: &Arc<Self>, work: impl FnOnce(&mut Inner, &Arc<Shared>) -> T) -> T {
        self.run_as(false, work)
    }

    /// [`Shared::run`] for a session's reader, which returns only once the
    /// output it decided was handed over.
    fn run_reading<T>(self: &Arc<Self>, work: impl FnOnce(&mut Inner, &Arc<Shared>) -> T) -> T {
        self.run_as(true, work)
    }

    fn run_as<T>(
        self: &Arc<Self>,
        waits: bool,
        work: impl FnOnce(&mut Inner, &Arc<Shared>) -> T,
    ) -> T {
        let (value, spawns, retired, wake, batch) = {
            let mut inner = self.lock();
            let value = work(&mut inner, self);
            for (report, senders) in inner.reports.drain(..) {
                if let TerminalReport::Error { pane, kind, .. } = &report
                    && let Some(kind) = KEYS_NOT_SENT.iter().find(|known| **known == kind)
                    && !self.outputs.key_refused(pane, kind, senders)
                {
                    continue;
                }
                self.reports.report(report);
            }
            let batch = (!inner.deliveries.is_empty()).then(|| {
                let mut deliveries = self.deliveries_lock();
                let first = deliveries.queued + 1;
                deliveries.queued += inner.deliveries.len() as u64;
                deliveries
                    .queue
                    .extend(inner.deliveries.drain(..).map(|delivery| (delivery, waits)));
                (first, deliveries.queued)
            });
            (
                value,
                std::mem::take(&mut inner.spawns),
                std::mem::take(&mut inner.retired),
                std::mem::take(&mut inner.wake_clock),
                batch,
            )
        };
        if let Some((first, through)) = batch {
            self.hand_over(first, through, waits);
        }
        drop(retired);
        for (spawn, child) in spawns {
            self.spawn(spawn, child);
        }
        if wake {
            self.clock_lock().version += 1;
            self.wake.notify_all();
        }
        value
    }

    /// Waits until each of `pane`'s earlier connections is decided: a
    /// holder that a new connection takes over drops what an earlier one
    /// sent and it had not read yet, so the next session opens only once the
    /// holder answered the earlier release, or the earlier session's reaper
    /// decided it at its bound ([`session::RELEASE_BOUND`]), which is this
    /// wait's only bound. An earlier connection decided without the
    /// holder's answer while a key it wrote was in doubt tells the keys may
    /// not have arrived.
    fn wait_for_earlier_connections(
        self: &Arc<Self>,
        pane: &str,
        earlier: Vec<session::WriterLife>,
    ) {
        let mut senders = KeySenders::default();
        let in_doubt = earlier
            .iter()
            .filter(|life| {
                let doubt = life.take_doubt_once_decided();
                if doubt {
                    senders |= life.senders();
                }
                doubt
            })
            .count();
        if in_doubt == 0 {
            return;
        }
        crate::diagnostic!(json!({
            "component": "terminal_session",
            "kind": "terminal.earlier_connection_unanswered",
            "pane_id": pane,
            "connections": in_doubt,
        }));
        self.run(|inner, _| {
            inner.refuse_from(
                pane,
                "terminal.input_unconfirmed",
                format!(
                    "Pane {pane} reconnected after its earlier connection ended without the holder's answer, so keys nothing came back after may not have arrived"
                ),
                Instant::now(),
                senders,
            )
        });
    }

    fn spawn(self: &Arc<Self>, request: SpawnRequest, child: ChildHold) {
        let shared = Arc::downgrade(self);
        let pane = request.pane.clone();
        let generation = request.generation;
        let started = thread::Builder::new()
            .name(format!("hide-node-terminal-spawn-{pane}"))
            .spawn(move || {
                let Some(shared) = shared.upgrade() else {
                    return;
                };
                let earlier = {
                    let inner = shared.lock();
                    if !inner.spawn_current(&request) {
                        return;
                    }
                    inner
                        .holder_input
                        .get(&request.pane)
                        .map(HolderInput::open_connections)
                        .unwrap_or_default()
                };
                shared.wait_for_earlier_connections(&request.pane, earlier);
                // A later spawn may have taken the pane's turn during the
                // wait: this one opening now would take the holder over
                // from it.
                if !shared.lock().spawn_current(&request) {
                    return;
                }
                let began = Instant::now();
                let opened = shared.attacher.open_transport(&request.pane, request.size);
                // The pane lease spans the actual open, not just its result.
                // A stale successful open is shut down before releasing it.
                if !shared.lock().spawn_current(&request) {
                    if let Ok(transport) = opened {
                        transport.close();
                    }
                    return;
                }
                let result = opened.and_then(|transport| {
                    let found_size = transport.size;
                    let failure_shared = Arc::downgrade(&shared);
                    let failure_pane = request.pane.clone();
                    let on_failure = Box::new(move |message| {
                        if let Some(shared) = failure_shared.upgrade() {
                            shared.run(|inner, shared| {
                                inner.write_failed(shared, &failure_pane, generation, message)
                            });
                        }
                    });
                    Session::start(&request.pane, generation, transport, on_failure)
                        .map(|(session, reader)| (session.counted(child), reader, found_size))
                        .map_err(OpenFailure::retried)
                });
                shared.run(|inner, shared| {
                    inner.ingest_spawn(
                        shared,
                        &request.pane,
                        generation,
                        result,
                        began.elapsed().as_millis(),
                    )
                });
            });
        if let Err(error) = started {
            self.run(|inner, shared| {
                inner.ingest_spawn(
                    shared,
                    &pane,
                    generation,
                    Err(OpenFailure::retried(format!(
                        "terminal session worker could not be started: {error}"
                    ))),
                    0,
                )
            });
        }
    }
}

/// Logs held keys a pane will not be given. Alone, it is for a pane whose
/// screen already says it takes no input: one closed, one whose session
/// failed, or a service that closed.
fn log_discarded(pane: &str, lost: Option<input::Discarded>) {
    if let Some(input::Discarded { reason, bytes, .. }) = lost {
        crate::diagnostic!(json!({
            "component": "terminal_input",
            "kind": "terminal.input_discarded",
            "pane_id": pane,
            "reason": reason,
            "bytes": bytes,
        }));
    }
}

/// Sleeps until the next retry or held input report is
/// due; an idle service waits without waking.
fn run_clock(shared: Weak<Shared>) {
    let mut seen = 0;
    loop {
        let Some(strong) = shared.upgrade() else {
            return;
        };
        seen = strong.clock_lock().version.max(seen);
        let deadline = strong.run(|inner, shared| {
            let deadline = inner.tick(shared, Instant::now());
            // This pass already accounts for what it scheduled.
            inner.wake_clock = false;
            deadline
        });
        let mut clock = strong.clock_lock();
        loop {
            if clock.stopping {
                return;
            }
            if clock.version != seen {
                seen = clock.version;
                break;
            }
            match deadline {
                Some(deadline) => {
                    let wait = deadline.saturating_duration_since(Instant::now());
                    if wait.is_zero() {
                        break;
                    }
                    let (guard, timeout) = strong
                        .wake
                        .wait_timeout(clock, wait)
                        .unwrap_or_else(|poisoned| poisoned.into_inner());
                    clock = guard;
                    if timeout.timed_out() {
                        break;
                    }
                }
                None => {
                    clock = strong
                        .wake
                        .wait(clock)
                        .unwrap_or_else(|poisoned| poisoned.into_inner());
                }
            }
        }
    }
}

impl Inner {
    fn attached(&self) -> usize {
        self.panes
            .values()
            .filter(|pane| pane.session.is_some() || pane.lifecycle.state == "starting")
            .count()
    }

    /// Panes known only from a view or a control, never asked to attach.
    fn unattached(&self) -> usize {
        self.panes
            .values()
            .filter(|pane| pane.session.is_none() && pane.lifecycle.state == "idle")
            .count()
    }

    /// Forgets the panes only a view named: never asked to attach, not on
    /// the core's screen, holding no keys and carrying nothing the core said
    /// of them (asleep, closing, a paste's target), which it says only once.
    /// A screen's resize that was on its way when the core forgot its pane
    /// leaves one.
    fn forget_unowned(&mut self) {
        let shown = &self.shown;
        let pasting = self.attachment.as_ref().map(|attachment| &attachment.pane);
        let unowned = self
            .panes
            .iter()
            .filter(|(pane, entry)| {
                entry.session.is_none()
                    && entry.lifecycle.state == "idle"
                    && matches!(entry.hold, PaneHold::Empty)
                    && !entry.asleep
                    && !entry.closing
                    && !shown.contains(*pane)
                    && pasting != Some(*pane)
            })
            .map(|(pane, _)| pane.clone())
            .collect::<Vec<_>>();
        if unowned.is_empty() {
            return;
        }
        for pane in &unowned {
            self.panes.remove(pane);
            self.facts.remove(pane);
        }
        crate::diagnostic!(json!({
            "component": "terminal_session",
            "kind": "terminal.unowned_panes_forgotten",
            "panes": unowned.len(),
        }));
    }

    fn report(&mut self, report: TerminalReport) {
        self.reports.push((report, KeySenders::default()));
    }

    /// Output for the sink, handed over once the lock is released.
    fn output(&mut self, pane: &str, bytes: Vec<u8>, full: bool) {
        if self
            .panes
            .get(pane)
            .is_some_and(|entry| entry.release_after_input.is_some())
        {
            return;
        }
        self.deliveries.push(Delivery::Output {
            pane: pane.to_owned(),
            bytes,
            full,
        });
    }

    fn note(&mut self, pane: &str, kind: &str, message: String) {
        crate::diagnostic!(json!({"kind": kind, "pane_id": pane, "message": message}));
        self.report(TerminalReport::Note {
            pane: pane.to_owned(),
            kind: kind.to_owned(),
            message,
        });
    }

    fn error(&mut self, pane: &str, kind: &'static str, message: String) {
        self.report(TerminalReport::Error {
            pane: pane.to_owned(),
            kind: kind.to_owned(),
            message,
        });
    }

    /// A refusal of a key, reported at most once a window per pane and
    /// kind, whether this node knows the pane or not; the rest of the
    /// window's are counted and logged when it passes ([`Inner::tick`]).
    /// Held keys `pane` will not be given: logged, and told to whoever typed
    /// them, since nothing on the screen says they went nowhere.
    fn refuse_discarded(&mut self, pane: &str, lost: Option<input::Discarded>, now: Instant) {
        let Some(lost) = lost else {
            return;
        };
        let senders = lost.senders;
        log_discarded(pane, Some(lost));
        if !senders.is_empty() {
            self.refuse_from(
                pane,
                "terminal.input_discarded",
                format!("Keys typed into pane {pane} could not be given to it and were not sent"),
                now,
                senders,
            );
        }
    }

    fn refuse(&mut self, pane: &str, kind: &'static str, message: String, now: Instant) {
        self.refuse_from(pane, kind, message, now, KeySenders::default());
    }

    fn refuse_from(
        &mut self,
        pane: &str,
        kind: &'static str,
        message: String,
        now: Instant,
        senders: KeySenders,
    ) {
        let senders = senders
            | self
                .panes
                .get(pane)
                .map_or(KeySenders::default(), |entry| entry.senders);
        match self.refusals.refuse(pane, kind, now) {
            Refusal::Report => self.reports.push((
                TerminalReport::Error {
                    pane: pane.to_owned(),
                    kind: kind.to_owned(),
                    message,
                },
                senders,
            )),
            Refusal::Count { first } => self.wake_clock |= first,
        }
    }

    /// Reports the pane's state when it changed since the core last heard.
    fn sync(&mut self, pane_id: &str) {
        let Some(pane) = self.panes.get_mut(pane_id) else {
            return;
        };
        let mut state = PaneTerminalState {
            state: pane.lifecycle.state.to_owned(),
            generation: pane.lifecycle.generation,
            attempt: pane.lifecycle.attempt,
            message: pane.lifecycle.message.clone(),
            exit_category: pane.lifecycle.exit_category.clone(),
            retry_decision: pane.lifecycle.retry_decision.to_owned(),
            last_attempt_at_unix_ms: pane
                .recovery
                .as_ref()
                .and_then(|recovery| recovery.last_attempt_at_unix_ms),
        };
        if let Some(message) = &pane.release_after_input {
            state.state = "released".to_owned();
            state.message = Some(message.clone());
            state.retry_decision = "on_next_visit".to_owned();
        }
        if pane.reported.as_ref() == Some(&state) {
            return;
        }
        pane.reported = Some(state.clone());
        self.report(TerminalReport::State {
            pane: pane_id.to_owned(),
            state,
        });
    }

    fn control(&mut self, shared: &Arc<Shared>, control: TerminalControl) {
        let now = Instant::now();
        match control {
            TerminalControl::Attach { pane, size, manual } => {
                let entry = self.panes.entry(pane.clone()).or_default();
                // An attach is always answered with the pane's state, an
                // unchanged one too: a pane's holder attaches it at its start,
                // and the core drops that report while no layout it has read
                // holds the pane yet, so the attach it asks for once it does
                // would otherwise go unanswered.
                entry.reported = None;
                let was_released = entry.release_after_input.take().is_some();
                if entry.session.is_none()
                    && let Some(size) = size
                {
                    entry.size = Some(size);
                    entry.size_from_holder = false;
                }
                if manual {
                    for (receipt, _) in &entry.commands {
                        receipt.cancel("Terminal connection was replaced");
                    }
                    entry.hold.discard_finished_commands();
                    entry.recovery = None;
                    self.retired.extend(entry.session.take());
                    entry.lifecycle = Lifecycle {
                        attempt: entry.lifecycle.attempt,
                        retry_decision: "manual",
                        ..Lifecycle::default()
                    };
                }
                self.request_control(shared, &pane, now);
                if was_released {
                    self.redraw(&pane, "visible_again");
                    self.give_held_wheel(&pane, now);
                }
            }
            TerminalControl::Release { pane, message } => self.release(&pane, message),
            TerminalControl::Forget { pane } => {
                self.wake_clock = true;
                self.requests.forget(&pane);
                if let Some(mut entry) = self.panes.remove(&pane) {
                    self.retired.extend(entry.session.take());
                    for (receipt, _) in &entry.commands {
                        receipt.cancel("Pane was forgotten");
                    }
                    log_discarded(&pane, entry.hold.discard("pane_gone"));
                    if let Some(replay) = entry.replay.take() {
                        replay.discard(&pane, "pane_gone");
                    }
                }
                self.facts.remove(&pane);
                self.watches.remove(&pane);
                self.deliveries.push(Delivery::Forget { pane });
            }
            TerminalControl::Closing { pane, closing } => match self.panes.get_mut(&pane) {
                Some(entry) => {
                    entry.closing = closing;
                    if closing {
                        self.wake_clock = true;
                        for (receipt, _) in &entry.commands {
                            receipt.cancel("Pane is closing");
                        }
                        entry.hold.discard_finished_commands();
                    }
                }
                // A pane this node never heard of is not closing; one told
                // so first (a device's new link) is, before it attaches.
                None if !closing => {}
                None => {
                    self.panes.entry(pane).or_default().closing = true;
                }
            },
            TerminalControl::Resize { pane, size } => self.resize(shared, &pane, size, now),
            TerminalControl::Shown { panes } => {
                self.shown = panes.into_iter().collect();
                self.wake_clock = true;
            }
            TerminalControl::Focus { pane } => self.focus_pane = pane,
            TerminalControl::Scroll {
                pane,
                lines,
                column,
                row,
                modifiers,
            } => {
                // A pane this node was never told of holds nothing: a screen
                // could name any number of them, and the view that draws a
                // pane names it before a wheel can turn over it.
                let Some(entry) = self.panes.get(&pane) else {
                    return;
                };
                match entry.screen_session() {
                    Some(session) => {
                        if let Err(refused) = session.scroll(lines, column, row, modifiers) {
                            self.refuse_scroll(&pane, refused, now);
                        }
                    }
                    None => self.hold_wheel(&pane, lines, now),
                }
            }
            TerminalControl::Mouse {
                pane,
                action,
                button,
                column,
                row,
                modifiers,
                outside,
            } => {
                let mouse = hide_holder_protocol::Mouse {
                    action,
                    button,
                    col: column,
                    row,
                    outside,
                    // The screen's bits (shift 1, ctrl 2, alt 4, meta 8) are
                    // the protocol's.
                    modifiers: hide_holder_protocol::Modifiers(modifiers),
                };
                let Some(session) = self
                    .panes
                    .get(&pane)
                    .filter(|entry| !entry.closing)
                    .and_then(Pane::screen_session)
                else {
                    return;
                };
                if let Err(refused) = session.mouse(mouse) {
                    self.refuse(&pane, "terminal.mouse_failed", refused.message(&pane), now);
                }
            }
            TerminalControl::Asleep { pane, asleep } => match self.panes.get_mut(&pane) {
                Some(entry) => {
                    entry.asleep = asleep;
                    if asleep {
                        // The core's input that has not reached the writer
                        // yet is not the agent's any more, and the shell's
                        // never: its caller is told. The sleep's own is kept.
                        for (receipt, by) in &entry.commands {
                            if *by != Typist::Sleeper {
                                receipt.cancel(&asleep_message(&pane));
                            }
                        }
                        entry.hold.discard_finished_commands();
                    } else {
                        entry.asleep_reported = false;
                    }
                }
                // A pane this node never heard of is already awake.
                None if !asleep => {}
                None => {
                    self.panes.entry(pane).or_default().asleep = true;
                }
            },
            TerminalControl::RequestOpen { request, fork } => {
                self.requests.open(&request, now);
                self.requests.set_fork(&request, fork);
                self.wake_clock = true;
            }
            TerminalControl::RequestHold { request, pane } => {
                self.requests.hold_for(&request, &pane);
                let senders = self.requests.senders(&request);
                if let Some(entry) = self.panes.get_mut(&pane) {
                    entry.senders |= senders;
                }
            }
            TerminalControl::RequestResolve { request, pane } => {
                self.expire_fork_input(now);
                let fork = self.requests.is_fork(&request);
                let held = self.requests.resolve(&request, &pane, now);
                let senders = self.requests.senders(&request);
                if self.requests.names(&pane) {
                    self.panes.entry(pane.clone()).or_default().senders |= senders;
                }
                let (held, stale) = input::fresh_chunks(held, now);
                self.refuse_discarded(&pane, stale, now);
                if held.is_empty() {
                    return;
                }
                crate::diagnostic!(json!({
                    "component": "terminal_input",
                    "kind": "terminal.input_handed_over",
                    "pane_id": pane,
                    "chunks": held.len(),
                    "bytes": held.iter().map(|chunk| chunk.input.len()).sum::<usize>(),
                }));
                if fork {
                    self.replay(&pane, &request, held, now);
                } else {
                    for chunk in held {
                        self.write_key(&pane, chunk, false, now);
                    }
                }
            }
            TerminalControl::RequestDiscard { request, reason } => {
                let lost = self.requests.discard(&request, &reason, now);
                if lost && reason == "unconfirmed" {
                    self.report(TerminalReport::RequestDiscarded { request, reason });
                }
            }
            TerminalControl::AttachmentHold { pane, intent } => {
                self.attachment = Some(Attachment {
                    pane,
                    hold: AttachmentHold::new(intent),
                    delivering: false,
                });
            }
            TerminalControl::AttachmentRefuse { intent } => {
                if let Some(attachment) = self
                    .attachment
                    .as_mut()
                    .filter(|attachment| attachment.hold.intent == intent)
                {
                    attachment.hold.cancelling = true;
                    attachment.hold.clear();
                }
            }
            TerminalControl::AttachmentDeliver {
                intent,
                generation,
                paths,
            } => self.deliver_attachment(shared, &intent, generation, &paths),
            TerminalControl::AttachmentRelease { intent } => {
                if self
                    .attachment
                    .as_ref()
                    .is_some_and(|attachment| attachment.hold.intent == intent)
                {
                    self.attachment = None;
                }
            }
            TerminalControl::WatchFrame { pane } => self.watch_frame(pane, now),
            // The node's link decides where output goes, not its service.
            TerminalControl::Mirror { .. } => {}
        }
    }

    /// Keeps a wheel for `pane` until its session opens, joined with what it
    /// already holds; the first of them is noted, not each.
    fn hold_wheel(&mut self, pane: &str, lines: i32, now: Instant) {
        let Some(entry) = self.panes.get_mut(pane) else {
            return;
        };
        let first = entry.wheel.is_none();
        let wheel = entry.wheel.get_or_insert(HeldWheel { lines: 0, at: now });
        wheel.lines = wheel.lines.saturating_add(lines);
        wheel.at = now;
        if first {
            self.note(
                pane,
                "terminal.scroll_deferred",
                format!(
                    "Pane {pane} was scrolled before its terminal attached; the wheel is sent when it attaches"
                ),
            );
        }
    }

    /// Writes the wheel `pane` holds to the session its screens now have.
    fn give_held_wheel(&mut self, pane: &str, now: Instant) {
        let Some(entry) = self.panes.get_mut(pane) else {
            return;
        };
        if entry.screen_session().is_some()
            && let Some(wheel) = entry.wheel.take()
            && let Some(session) = entry.screen_session()
            && let Err(refused) = wheel.write(session)
        {
            self.refuse_scroll(pane, refused, now);
        }
    }

    /// A wheel the pane's writer did not take, told at most once a window, as
    /// a key's refusal is: a screen sends one a frame.
    fn refuse_scroll(&mut self, pane: &str, refused: session::WriteRefused, now: Instant) {
        self.refuse(pane, "terminal.scroll_failed", refused.message(pane), now);
    }

    fn watch_frame(&mut self, pane: String, now: Instant) {
        if self.watches.len() >= MAX_FRAME_WATCHES
            && !self.watches.contains_key(&pane)
            && let Some(oldest) = self
                .watches
                .iter()
                .min_by_key(|(_, asked)| **asked)
                .map(|(pane, _)| pane.clone())
        {
            self.watches.remove(&oldest);
            crate::diagnostic!(json!({
                "component": "terminal_session",
                "kind": "terminal.frame_watch_dropped",
                "pane_id": oldest,
                "cap": MAX_FRAME_WATCHES,
            }));
        }
        self.watches.insert(pane, now);
    }

    /// Hands the paste and what was typed behind it to the pane's writer.
    /// The core hears it was written once the session's pipe took it
    /// ([`Inner::attachment_written`]), never when it was only queued.
    fn deliver_attachment(
        &mut self,
        shared: &Arc<Shared>,
        intent: &str,
        generation: u64,
        paths: &[String],
    ) {
        let not_written = |inner: &mut Self| {
            inner.report(TerminalReport::AttachmentDelivered {
                intent: intent.to_owned(),
                written: false,
            });
        };
        let Some(attachment) = self
            .attachment
            .as_ref()
            .filter(|attachment| attachment.hold.intent == intent && !attachment.delivering)
        else {
            return not_written(self);
        };
        // The shell under a sleeping agent is not where a dropped file's path
        // belongs; the paste waits for the agent, as the typing behind it does.
        if self
            .panes
            .get(&attachment.pane)
            .is_some_and(|entry| entry.asleep)
        {
            crate::diagnostic!(json!({
                "component": "agent_sleep",
                "kind": "agent_sleep.attachment_refused",
                "pane_id": attachment.pane,
            }));
            return not_written(self);
        }
        let queued = attachment.hold.queued().to_vec();
        let senders = self
            .panes
            .get(&attachment.pane)
            .map_or(KeySenders::default(), |entry| entry.senders);
        let Some(session) = self
            .panes
            .get(&attachment.pane)
            .and_then(|entry| entry.session.as_ref())
            .filter(|session| session.generation == generation)
        else {
            // A paste that could not be handed over keeps what was typed
            // behind it for the retry.
            return not_written(self);
        };
        // Each path goes to the pane's holder as a paste of its own, which
        // the holder wraps in bracketed paste only when the program turned
        // that mode on, with a space typed after it.
        let mut pieces = paths.iter().flat_map(|path| {
            [
                Typed::Paste(path.as_bytes().to_vec()),
                Typed::Bytes(b" ".to_vec()),
            ]
        });
        if pieces
            .next()
            .is_none_or(|first| session.input(first, senders).is_err())
        {
            return not_written(self);
        }
        let told = Arc::downgrade(shared);
        let told_intent = intent.to_owned();
        // The barrier after the paths says when they were written. A refusal
        // once the first path was handed over is not retried, which would
        // type the paths again: the paste ends as written and the refusal is
        // reported.
        let unconfirmed = match pieces.find_map(|piece| session.input(piece, senders).err()) {
            Some(refused) => Some(refused),
            None => session
                .after_writes(session::Written::new(move |written| {
                    if let Some(shared) = told.upgrade() {
                        shared.run(|inner, _| inner.attachment_written(&told_intent, written));
                    }
                }))
                .err(),
        };
        // What was typed behind the paste follows it on the same writer, in
        // the order typed.
        let behind = queued
            .into_iter()
            .find_map(|input| session.input(input, senders).err());
        let pane = attachment.pane.clone();
        let attachment = self.attachment.as_mut().expect("matched above");
        attachment.hold.clear();
        attachment.delivering = true;
        let finished = unconfirmed.is_some();
        let now = Instant::now();
        for refused in [unconfirmed, behind].into_iter().flatten() {
            self.refuse_write(&pane, refused, now);
        }
        if finished {
            self.attachment_written(intent, true);
        }
    }

    /// The pane's writer took the paste, or its session ended first.
    fn attachment_written(&mut self, intent: &str, written: bool) {
        if let Some(attachment) = self
            .attachment
            .as_mut()
            .filter(|attachment| attachment.hold.intent == intent)
        {
            if written {
                self.attachment = None;
            } else {
                attachment.delivering = false;
            }
        }
        self.report(TerminalReport::AttachmentDelivered {
            intent: intent.to_owned(),
            written,
        });
    }

    /// Hands the keys a fork request held for `pane` to the pane's one
    /// replay queue ([`input::Replay`]), which gives them to the pane's
    /// writer in the order typed once the pane takes keys.
    fn replay(&mut self, pane: &str, request: &str, held: Vec<HeldChunk>, now: Instant) {
        if !self.panes.contains_key(pane) && self.requests.names(pane) {
            // The engine made the pane for keys the operator is already typing,
            // before the core asked for it to attach.
            self.panes.insert(pane.to_owned(), Pane::default());
        }
        let Some(entry) = self.panes.get_mut(pane) else {
            return;
        };
        match entry.replay.as_mut() {
            Some(replay) => {
                let mut crossed = false;
                for chunk in held {
                    crossed |= replay.push(pane, chunk);
                }
                if crossed {
                    let request = replay.request.clone();
                    self.replay_overflowed(request);
                }
            }
            None => {
                entry.replay = Some(input::Replay::new(
                    request,
                    now + input::HELD_INPUT_MAX_AGE,
                    held,
                ));
            }
        }
        self.wake_clock = true;
        self.pump_replay(pane, now);
    }

    /// Gives the pane's writer its whole replay queue once the pane takes
    /// keys: a session open, no letter being typed and not closing. To a
    /// transport that takes submissions whole, each submit goes with the
    /// keys typed before it as one submission, whose gap the holder keeps
    /// ([`input::submissions`]), and the operator's keys typed after go
    /// behind it. On Windows, a queue whose
    /// submission's gap would end past the hold's age is dropped and
    /// reported rather than started; once handed over, every submit is
    /// written. A holder built before submissions takes none of them, which
    /// is reported.
    fn pump_replay(&mut self, pane: &str, now: Instant) {
        loop {
            let Some(entry) = self.panes.get_mut(pane) else {
                return;
            };
            let submissions = entry
                .session
                .as_ref()
                .filter(|_| !entry.closing && entry.letter.is_none())
                .map(Session::submissions);
            let Some(replay) = entry.replay.as_mut() else {
                return;
            };
            let chunks = match submissions {
                None => {
                    let Some(permit) = replay.take_permit_head() else {
                        return;
                    };
                    self.write_now(pane, permit, false, now);
                    continue;
                }
                Some(session::Submissions::Refused) => {
                    return self.drop_replay(pane, "unsupported");
                }
                Some(session::Submissions::Whole)
                    if replay.submits()
                        && replay.ends.saturating_duration_since(now)
                            <= input::REPLAYED_SUBMIT_GAP =>
                {
                    return self.drop_replay(pane, "timeout");
                }
                Some(session::Submissions::Whole) => {
                    input::submissions(entry.replay.take().expect("looked at above").take())
                }
            };
            for chunk in chunks {
                self.write_now(pane, chunk, false, now);
            }
            return;
        }
    }

    /// Drops the rest of the pane's replay queue and tells the core, which
    /// asks the operator to type it again (the fork's input-loss notice).
    fn drop_replay(&mut self, pane: &str, reason: &str) {
        let Some(replay) = self
            .panes
            .get_mut(pane)
            .and_then(|entry| entry.replay.take())
        else {
            return;
        };
        let request = replay.request.clone();
        replay.discard(pane, reason);
        self.report(TerminalReport::RequestDiscarded {
            request,
            reason: reason.to_owned(),
        });
    }

    /// Writes one key to its pane. `focus` is a key the operator typed into
    /// this pane on the screen; a key held for a creation reaches its new
    /// pane without moving the keyboard.
    fn write_key(&mut self, pane: &str, chunk: HeldChunk, focus: bool, now: Instant) {
        if chunk.by == Typist::Operator
            && let Some(replay) = self
                .panes
                .get_mut(pane)
                .and_then(|entry| entry.replay.as_mut())
        {
            if replay.push(pane, chunk) {
                let request = replay.request.clone();
                self.replay_overflowed(request);
            }
            return;
        }
        if chunk.by == Typist::Operator
            && let Some(letter) = self
                .panes
                .get_mut(pane)
                .and_then(|entry| entry.letter.as_mut())
        {
            let lost = letter.keys.hold(chunk);
            self.refuse_discarded(pane, lost, now);
            return;
        }
        self.write_now(pane, chunk, focus, now);
    }

    /// [`Self::write_key`] past the queues that hold the operator's keys: a
    /// replay queue writes its own keys here.
    fn write_now(&mut self, pane: &str, chunk: HeldChunk, focus: bool, now: Instant) {
        if let Some(permit) = &chunk.permit {
            use hide_node_link::terminal::InputPermitError;
            let result = if now >= permit.deadline() {
                Err(InputPermitError::Discarded)
            } else if self.closed || self.panes.get(pane).is_some_and(|entry| entry.closing) {
                Err(InputPermitError::Unavailable)
            } else if self.panes.get(pane).is_some_and(|entry| entry.asleep) {
                Err(InputPermitError::Asleep)
            } else {
                Ok(())
            };
            if result.is_err() {
                permit.finish(result);
            } else if self
                .panes
                .get(pane)
                .is_some_and(|entry| !matches!(entry.hold, PaneHold::Empty))
            {
                // Earlier desktop keys still await their controller. Keep
                // the permission behind them, without requiring an attach
                // when there is no earlier input to order against.
                let lost = self
                    .panes
                    .get_mut(pane)
                    .expect("checked above")
                    .hold
                    .hold(chunk);
                self.refuse_discarded(pane, lost, now);
                self.wake_clock = true;
            } else if let Some(session) = self
                .panes
                .get(pane)
                .and_then(|entry| entry.session.as_ref())
            {
                if let Err(refused) = Self::write_session_chunk(session, chunk) {
                    self.refuse_write(pane, refused, now);
                }
            } else {
                permit.finish(Ok(()));
            }
            return;
        }
        if !self.panes.contains_key(pane) && !self.requests.names(pane) {
            // A pane this node was never told of takes no key and records no
            // fact: a screen could name any number of them.
            self.refuse(
                pane,
                "terminal.unavailable",
                format!("Pane {pane} has no terminal session; use Reconnect to try again"),
                now,
            );
            return;
        }
        let operator = chunk.by == Typist::Operator;
        let submitted = match &chunk.input {
            Typed::Bytes(bytes) => operator && input::submits(bytes),
            Typed::Submit(submit) => {
                operator
                    && matches!(&submit.enter, hide_holder_protocol::SubmitPart::Input(bytes)
                        if input::submits(bytes))
            }
            Typed::Paste(_) | Typed::Keys(_) => false,
        };
        // A sleeping agent's pane takes none of the operator's typing; the
        // core's own engine types its sleep (the agent's quit key) and its
        // wake (the resume line) there while the sleep record holds it
        // asleep, so its input goes through.
        let asleep = self.panes.get(pane).is_some_and(|entry| entry.asleep);
        if asleep && operator {
            self.input_fact(pane, &chunk, (false, false), "write_key_asleep", now);
            let entry = self.panes.get_mut(pane).expect("checked above");
            if !entry.asleep_reported {
                entry.asleep_reported = true;
                crate::diagnostic!(json!({
                    "component": "agent_sleep",
                    "kind": "agent_sleep.input_dropped",
                    "pane_id": pane,
                }));
            }
            return;
        }
        // The operator's keys and pastes typed while an attachment is pasted
        // wait behind it; the engine's input is not theirs and goes its way.
        if matches!(chunk.input, Typed::Bytes(_) | Typed::Paste(_))
            && operator
            && let Some(attachment) = self
                .attachment
                .as_mut()
                .filter(|attachment| attachment.pane == pane && !attachment.delivering)
        {
            let intent = attachment.hold.intent.clone();
            let outcome = if attachment.hold.cancelling {
                Some(AttachmentInputOutcome::Cancelling)
            } else if attachment.hold.held() + chunk.input.len() > MAX_ATTACHMENT_INPUT_BYTES {
                Some(AttachmentInputOutcome::Limit)
            } else {
                attachment.hold.hold(chunk.input.clone());
                None
            };
            self.input_fact(
                pane,
                &chunk,
                (false, false),
                "write_key_attachment_hold",
                now,
            );
            if let Some(outcome) = outcome {
                self.report(TerminalReport::AttachmentInput {
                    intent,
                    outcome,
                    bytes: chunk.input.len(),
                });
            }
            return;
        }
        if operator {
            self.input_fact(pane, &chunk, (submitted, focus), "write_key", now);
        }
        self.write_typed(pane, chunk, now);
    }

    fn write_session_chunk(
        session: &Session,
        chunk: HeldChunk,
    ) -> Result<(), session::WriteRefused> {
        if let Some(command) = chunk.command {
            session.command(chunk.input, command)
        } else if let Some(permit) = chunk.permit {
            let done = permit.clone();
            let result = session.after_writes(session::Written::new(move |written| {
                done.finish(if written && Instant::now() < done.deadline() {
                    Ok(())
                } else {
                    Err(hide_node_link::terminal::InputPermitError::Discarded)
                });
            }));
            if result.is_err() {
                permit.finish(Err(hide_node_link::terminal::InputPermitError::Unavailable));
            }
            result
        } else {
            session.input(chunk.input, chunk.senders)
        }
    }

    fn input_fact(
        &mut self,
        pane: &str,
        chunk: &HeldChunk,
        (submitted, focus): (bool, bool),
        path: &'static str,
        now: Instant,
    ) {
        let at = chunk.typed_at_unix_ms;
        // Every screen key is the operator's in that pane, but only one into
        // another pane than the last moves the keyboard and cannot wait.
        let moves = focus && self.focus_pane.as_deref() != Some(pane);
        if moves {
            self.focus_pane = Some(pane.to_owned());
        }
        let facts = self.facts.entry(pane.to_owned()).or_default();
        let waiting = facts.deadline().is_some();
        let fact = facts.key(now, at, submitted, moves, (chunk.input.len(), path));
        if !waiting && facts.deadline().is_some() {
            self.wake_clock = true;
        }
        if let Some(fact) = fact {
            self.report_input(pane.to_owned(), fact);
        }
    }

    /// Tells the core what the pane's keys amount to, and leaves a record of
    /// the input that moved the doorbell's draft clock when its window has
    /// passed: counts and the path, never a byte of what was typed. Its
    /// `submitted` means this node took an Enter typed on a screen and
    /// handed it on toward the pane's writer, not that the holder or the
    /// program read it.
    fn report_input(&mut self, pane: String, fact: InputFact) {
        if let Some(trace) = &fact.trace {
            crate::diagnostic!(json!({
                "component": "terminal_input",
                "kind": "terminal.input",
                "pane_id": pane,
                "path": trace.path,
                "keys": trace.keys,
                "bytes": trace.bytes,
                "submitted": trace.submitted,
            }));
        }
        self.report(TerminalReport::Input {
            pane,
            at_unix_ms: fact.at_unix_ms,
            submitted: fact.submitted,
            focus: fact.focus,
        });
    }

    /// The writer path every key takes once it is the pane's.
    fn write_typed(&mut self, pane: &str, chunk: HeldChunk, now: Instant) {
        if !self.panes.contains_key(pane) && self.requests.names(pane) {
            // The engine made the pane for keys the operator is already
            // typing, before the core asked for it to attach.
            self.panes.insert(pane.to_owned(), Pane::default());
        }
        if let Some(entry) = self.panes.get_mut(pane) {
            entry.senders |= chunk.senders;
        }
        if self
            .panes
            .get(pane)
            .is_some_and(|entry| entry.session.is_none())
            && self.opening(pane)
        {
            let entry = self.panes.get_mut(pane).expect("checked above");
            let lost = entry.hold.hold(chunk);
            self.refuse_discarded(pane, lost, now);
            return;
        }
        self.write_control(
            pane,
            chunk.input,
            chunk.by,
            chunk.command,
            now,
            chunk.senders,
        );
    }

    /// Writes input to the pane's controller, or says why it cannot. `by`
    /// is who typed it; a screen's answer to its terminal is the operator's.
    fn write_control(
        &mut self,
        pane: &str,
        input: Typed,
        by: Typist,
        command: Option<command::Command>,
        now: Instant,
        senders: KeySenders,
    ) {
        let Some(entry) = self.panes.get(pane) else {
            self.refuse(
                pane,
                "terminal.unavailable",
                format!("Pane {pane} has no terminal session; use Reconnect to try again"),
                now,
            );
            return;
        };
        if entry.asleep && by != Typist::Sleeper {
            // Bytes a screen answers its terminal with are no more for the
            // shell under a sleeping agent than a key is, and the core's own
            // engine input that waited (a hold, a letter's held keys) is
            // refused to its caller; only the sleep's own typing, its end and
            // its wake, goes through.
            if let Some(command) = command {
                command.refused(&asleep_message(pane));
            }
            return;
        }
        if entry.closing {
            self.refuse(
                pane,
                "terminal.close_pending",
                format!("Pane {pane} is closing; input was not sent"),
                now,
            );
            return;
        }
        let result = match entry.session.as_ref() {
            Some(session) => match command {
                Some(command) => session.command(input, command),
                None => session.input(input, senders),
            },
            None => {
                self.refuse(
                    pane,
                    "terminal.unavailable",
                    format!("Pane {pane} has no terminal session; use Reconnect to try again"),
                    now,
                );
                return;
            }
        };
        if let Err(refused) = result {
            self.refuse_write(pane, refused, now);
        }
    }

    /// Tells why a session did not take input: a full writer refuses it as
    /// overflow, one window a second (the pane stays connected, so the
    /// screen says nothing else); a failed writer is the session failing,
    /// which the pane's state shows next.
    fn refuse_write(&mut self, pane: &str, refused: session::WriteRefused, now: Instant) {
        match refused {
            session::WriteRefused::Full => self.refuse(
                pane,
                "terminal.input_overflow",
                session::WriteRefused::Full.message(pane),
                now,
            ),
            session::WriteRefused::Failed(message) => {
                self.error(pane, "terminal.write_failed", message)
            }
            session::WriteRefused::Unsupported(message) => {
                self.refuse(pane, "terminal.unsupported_holder", message, now)
            }
        }
    }

    /// Whether the pane is on its way to a control session: never attached
    /// yet, waiting for its view's size, starting, or retrying after a
    /// failed start. A released, ended or closing pane is not.
    fn opening(&self, pane: &str) -> bool {
        let Some(entry) = self.panes.get(pane) else {
            return false;
        };
        if entry.closing {
            return false;
        }
        match entry.lifecycle.state {
            "idle" | "waiting_size" | "starting" => true,
            "unavailable" => entry
                .recovery
                .as_ref()
                .is_some_and(|recovery| recovery.due.is_some()),
            _ => false,
        }
    }

    fn schedule_recovery(
        &mut self,
        shared: &Arc<Shared>,
        pane: &str,
        reason: String,
        now: Instant,
    ) {
        if shared.policy == RetryPolicy::Manual {
            return;
        }
        let Some(entry) = self.panes.get_mut(pane) else {
            return;
        };
        if entry.recovery.is_none() {
            self.wake_clock = true;
        }
        let recovery = entry
            .recovery
            .get_or_insert_with(|| Recovery::new(now, reason.clone()));
        recovery.reason = reason;
        entry.lifecycle.message = Some(recovery.message());
        entry.lifecycle.retry_decision = recovery.decision();
    }

    fn retry_decision(&self, pane: &str, fallback: &'static str) -> &'static str {
        self.panes
            .get(pane)
            .and_then(|entry| entry.recovery.as_ref())
            .map_or(fallback, Recovery::decision)
    }

    fn request_control(&mut self, shared: &Arc<Shared>, pane: &str, now: Instant) {
        let Some(entry) = self.panes.get(pane) else {
            return;
        };
        let refused_at_cap = entry.lifecycle.state == "unavailable"
            && entry.lifecycle.exit_category.as_deref() == Some("attach_limit");
        // An attempt made before the pane's holder was started could not
        // reach it, whether it already failed or is still on its way to
        // failing; the attach its holder's start asks for goes now rather
        // than on that attempt's retry clock (a late answer of the earlier
        // generation is dropped). A pane that never gets a
        // holder (closed, or its holder ended) stays on that clock.
        let holder_arrived = (matches!(entry.lifecycle.state, "unavailable" | "starting")
            && !entry.attempted_as_holder
            && shared.attacher.keeps_own_size(pane))
            || (entry.lifecycle.exit_category.as_deref() == Some("holder_start_failed")
                && shared.attacher.holds(pane));
        let allowed = entry.session.is_none()
            && (refused_at_cap
                || holder_arrived
                || !matches!(
                    entry.lifecycle.state,
                    "starting"
                        | "controlling"
                        | "unavailable"
                        | "ended"
                        | "closing"
                        | "taken_over"
                        | "unsupported"
                ));
        if !allowed {
            self.sync(pane);
            return;
        }
        // A pane no holder runs yet has no size of its own, so it waits for
        // a view to report one. A pane's holder already has a size and
        // attaches at it.
        if entry.size.is_none() && !shared.attacher.keeps_own_size(pane) {
            let entry = self.panes.get_mut(pane).expect("checked above");
            let first = !entry.awaiting_size;
            entry.awaiting_size = true;
            entry.lifecycle.state = "waiting_size";
            if first {
                self.note(
                    pane,
                    "terminal.attach_deferred",
                    format!(
                        "Pane {pane} is waiting for its view to report a size before attaching"
                    ),
                );
            }
            self.schedule_recovery(
                shared,
                pane,
                "Waiting for the pane view to report its size".to_owned(),
                now,
            );
            self.sync(pane);
            return;
        }
        let attempt = entry.lifecycle.attempt.saturating_add(1);
        self.start_session(
            shared,
            pane,
            attempt,
            if attempt == 1 {
                "automatic_initial"
            } else {
                "manual"
            },
            None,
            now,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn start_session(
        &mut self,
        shared: &Arc<Shared>,
        pane: &str,
        attempt: u64,
        retry_decision: &'static str,
        message: Option<String>,
        now: Instant,
    ) {
        if self.closed {
            return;
        }
        self.next_generation = self.next_generation.saturating_add(1);
        let generation = self.next_generation;
        let at_cap = !shared.children.contains(pane)
            && self
                .panes
                .get(pane)
                .is_none_or(|entry| entry.pending_spawn.is_none())
            && shared.children.occupied_with(
                self.panes.iter().filter_map(|(pane, entry)| {
                    entry.pending_spawn.as_ref().map(|_| pane.as_str())
                }),
            ) >= MAX_ATTACHED_PANES;
        let Some(entry) = self.panes.get_mut(pane) else {
            return;
        };
        entry.pending_spawn = None;
        entry.need_full = true;
        entry.current_generation = Some(generation);
        self.retired.extend(entry.session.take());
        entry.attempted_as_holder = shared.attacher.keeps_own_size(pane);
        entry.lifecycle = Lifecycle {
            state: "starting",
            message,
            generation,
            attempt,
            exit_category: None,
            retry_decision,
        };
        self.schedule_recovery(
            shared,
            pane,
            "Waiting for the first terminal frame".to_owned(),
            now,
        );
        if let Some(recovery) = self
            .panes
            .get_mut(pane)
            .and_then(|entry| entry.recovery.as_mut())
        {
            recovery.last_attempt_at_unix_ms = Some(unix_ms());
        }
        let decision = self.retry_decision(pane, retry_decision);
        let entry = self.panes.get_mut(pane).expect("checked above");
        entry.lifecycle.retry_decision = decision;
        // The view's grid is the one the frame guard accepts, so it is the
        // grid the attach asks for.
        if let Some(view) = entry.view {
            entry.size = Some(view);
        }
        let size = entry.size;
        self.sync(pane);
        self.note(
            pane,
            "terminal.session_requested",
            format!("Starting terminal session for pane {pane}"),
        );
        if at_cap {
            let message = format!(
                "This machine already keeps {MAX_ATTACHED_PANES} panes attached; Pane {pane} attaches when it is shown again"
            );
            self.record_failure(
                shared,
                pane,
                generation,
                attempt,
                "attach_limit",
                &message,
                0,
                now,
            );
            crate::diagnostic!(json!({
                "component": "terminal_session",
                "kind": "terminal.attach_limit",
                "pane_id": pane,
                "generation": generation,
                "limit": MAX_ATTACHED_PANES,
            }));
            return;
        }
        // A pane that keeps no size of its own and arrives here without one
        // is a routing bug, said rather than attached at a guess.
        if size.is_none() && !shared.attacher.keeps_own_size(pane) {
            let message =
                format!("Pane {pane} has no reported terminal size, so it cannot be attached");
            self.record_failure(
                shared,
                pane,
                generation,
                attempt,
                "size_unknown",
                &message,
                0,
                now,
            );
            self.error(pane, "terminal.size_unknown", message);
            return;
        }
        self.panes
            .get_mut(pane)
            .expect("checked above")
            .pending_spawn = Some(SpawnRequest {
            pane: pane.to_owned(),
            generation,
            size,
        });
        self.admit_spawn(shared, pane);
    }

    fn spawn_current(&self, request: &SpawnRequest) -> bool {
        !self.closed
            && self.panes.get(&request.pane).is_some_and(|entry| {
                entry.current_generation == Some(request.generation)
                    && entry.lifecycle.state == "starting"
            })
    }

    fn admit_spawn(&mut self, shared: &Arc<Shared>, pane: &str) {
        let Some(entry) = self.panes.get_mut(pane) else {
            return;
        };
        let Some(request) = entry.pending_spawn.as_ref() else {
            return;
        };
        if self.closed
            || entry.current_generation != Some(request.generation)
            || entry.lifecycle.state != "starting"
        {
            entry.pending_spawn = None;
            return;
        }
        let weak = Arc::downgrade(shared);
        let Some(child) = shared.children.hold(
            pane,
            Box::new(move || {
                if let Some(shared) = weak.upgrade() {
                    shared.clock_lock().version += 1;
                    shared.wake.notify_all();
                }
            }),
        ) else {
            return;
        };
        self.spawns
            .push((entry.pending_spawn.take().expect("checked above"), child));
    }

    #[allow(clippy::too_many_arguments)]
    fn record_failure(
        &mut self,
        shared: &Arc<Shared>,
        pane: &str,
        generation: u64,
        attempt: u64,
        category: &str,
        message: &str,
        elapsed_ms: u128,
        now: Instant,
    ) {
        let Some(entry) = self.panes.get_mut(pane) else {
            return;
        };
        entry.lifecycle = Lifecycle {
            state: "unavailable",
            message: Some(message.to_owned()),
            generation,
            attempt,
            exit_category: Some(category.to_owned()),
            retry_decision: "manual",
        };
        if category == "attach_limit" {
            // A pane over the cap attaches when it is shown again, never on
            // the retry clock the start already armed.
            entry.recovery = None;
        } else {
            self.schedule_recovery(
                shared,
                pane,
                format!("Terminal start refused: {message}"),
                now,
            );
        }
        self.sync(pane);
        crate::diagnostic!(json!({
            "component": "terminal_session",
            "kind": "terminal.session_unavailable",
            "pane_id": pane,
            "generation": generation,
            "attempt": attempt,
            "duration_ms": elapsed_ms,
            "exit_category": category,
            "retry_decision": self.retry_decision(pane, "manual"),
        }));
    }

    #[allow(clippy::too_many_arguments)]
    fn ingest_spawn(
        &mut self,
        shared: &Arc<Shared>,
        pane: &str,
        generation: u64,
        result: Result<SpawnedSession, OpenFailure>,
        elapsed_ms: u128,
    ) {
        let now = Instant::now();
        let current = self.panes.get(pane).is_some_and(|entry| {
            entry.current_generation == Some(generation) && entry.lifecycle.state == "starting"
        });
        if !current {
            // A late session for a pane that moved on ends with its parts,
            // which kill and reap its child, and only then is it gone.
            if let Ok((session, _, _)) = result {
                self.retired.push(session);
            }
            return;
        }
        let attempt = self.panes[pane].lifecycle.attempt;
        let (session, reader, found_size) = match result {
            Ok(opened) => opened,
            Err(failure) if !failure.retried => {
                self.ended_for_good(pane, generation, attempt, failure.category, failure.message);
                return;
            }
            Err(failure) => {
                self.spawn_failed(
                    shared,
                    pane,
                    generation,
                    attempt,
                    failure.category,
                    failure.message,
                    elapsed_ms,
                    now,
                );
                return;
            }
        };
        let entry = self.panes.get_mut(pane).expect("checked above");
        // A pane attached with no size takes the one its transport found;
        // a size its transport already has is not sent again, since a
        // holder resizes its PTY on every resize it is sent.
        // A view that arrived while the session opened is the grid an
        // attach after it would have asked for, as `start_session` reads it.
        if entry.size.is_none() {
            entry.size = entry.view.or(found_size);
            entry.size_from_holder = entry.view.is_none();
        }
        if let Some(size) = entry.size
            && found_size != Some(size)
            && let Err(refused) = session.resize(size.rows, size.cols)
        {
            self.error(
                pane,
                "terminal.resize_after_attach_failed",
                refused.message(pane),
            );
        }
        let entry = self.panes.get_mut(pane).expect("checked above");
        let wheel = match entry.release_after_input {
            None => entry.wheel.take(),
            Some(_) => None,
        };
        // The wheel goes where it was turned among the held keys.
        let ([before, after], stale) = entry
            .hold
            .take_chunks(now, wheel.as_ref().map(|wheel| wheel.at));
        self.refuse_discarded(pane, stale, now);
        for (keys, wheel) in [(before, wheel), (after, None)] {
            for chunk in keys {
                if let Err(refused) = Self::write_session_chunk(&session, chunk) {
                    self.refuse_write(pane, refused, now);
                }
            }
            if let Some(wheel) = wheel
                && let Err(refused) = wheel.write(&session)
            {
                self.refuse_scroll(pane, refused, now);
            }
        }
        let reader_shared = Arc::downgrade(shared);
        let reader_pane = pane.to_owned();
        let echo = session.echo();
        let reader_life = session.life();
        let reader_started = session::spawn_reader(pane, session.life(), reader, move |event| {
            if matches!(event, SessionEvent::Frame { .. }) {
                echo.frame();
            }
            let Some(shared) = reader_shared.upgrade() else {
                return false;
            };
            shared.run_reading(|inner, shared| {
                inner.session_event(
                    shared,
                    &reader_pane,
                    generation,
                    event,
                    reader_life.senders(),
                )
            })
        });
        if let Err(message) = reader_started {
            self.retired.push(session);
            self.spawn_failed(
                shared,
                pane,
                generation,
                attempt,
                "reader_start_failed",
                message,
                elapsed_ms,
                now,
            );
            return;
        }
        for input in self.holder_input.values_mut() {
            input.fold();
        }
        self.holder_input
            .entry(pane.to_owned())
            .or_default()
            .count(pane, session.life());
        let entry = self.panes.get_mut(pane).expect("checked above");
        entry.session = Some(session);
        let message = entry.lifecycle.message.clone();
        let decision = self.retry_decision(pane, "none");
        let entry = self.panes.get_mut(pane).expect("checked above");
        entry.lifecycle = Lifecycle {
            state: "controlling",
            message,
            generation,
            attempt,
            exit_category: None,
            retry_decision: decision,
        };
        self.sync(pane);
        self.pump_replay(pane, now);
        self.note(
            pane,
            "terminal.session_ready",
            format!("Pane {pane} terminal session ready in {elapsed_ms} ms"),
        );
        crate::diagnostic!(json!({
            "component": "terminal_session",
            "kind": "terminal.session_ready",
            "pane_id": pane,
            "generation": generation,
            "attempt": attempt,
            "duration_ms": elapsed_ms,
            "retry_decision": decision,
        }));
    }

    #[allow(clippy::too_many_arguments)]
    fn spawn_failed(
        &mut self,
        shared: &Arc<Shared>,
        pane: &str,
        generation: u64,
        attempt: u64,
        category: &str,
        message: String,
        elapsed_ms: u128,
        now: Instant,
    ) {
        self.record_failure(
            shared, pane, generation, attempt, category, &message, elapsed_ms, now,
        );
        let notice = format!("\r\n[Terminal session for {pane} failed: {message}]\r\n");
        self.output(pane, notice.into_bytes(), false);
        self.error(
            pane,
            if category == "reader_start_failed" {
                "terminal.session_reader_failed"
            } else {
                "terminal.session_failed"
            },
            message,
        );
    }

    /// One event from a session's reader; answers whether it keeps reading.
    /// A reader reads to its session's end, a retired session's too, so its
    /// connection is marked let go only once the holder has let it go.
    fn session_event(
        &mut self,
        shared: &Arc<Shared>,
        pane: &str,
        generation: u64,
        event: SessionEvent,
        senders: KeySenders,
    ) -> bool {
        match event {
            SessionEvent::Frame {
                width,
                height,
                full,
                bytes,
            } => {
                self.frame(
                    pane,
                    generation,
                    bytes,
                    GridSize {
                        rows: height,
                        cols: width,
                    },
                    full,
                );
                true
            }
            SessionEvent::Clipboard { text } => {
                self.clipboard(pane, generation, text);
                true
            }
            SessionEvent::Ended { category, message } => {
                self.closed(shared, pane, generation, category, message, senders);
                false
            }
        }
    }

    /// Hands the screen what the current session's program wrote to the
    /// clipboard, once; a session no longer current hands nothing.
    fn clipboard(&mut self, pane: &str, generation: u64, text: Vec<u8>) {
        let Some(entry) = self.panes.get(pane) else {
            return;
        };
        if entry.current_generation != Some(generation) || entry.session.is_none() {
            return;
        }
        // A pane attached only to take input has no screen looking at it.
        if entry.release_after_input.is_none() {
            self.deliveries.push(Delivery::Clipboard {
                pane: pane.to_owned(),
                text,
            });
        }
    }

    /// Hands a frame of the current session to the screen, unless its grid
    /// is not the one the view draws at or a full frame is awaited; a session no
    /// longer current hands nothing.
    #[allow(clippy::too_many_arguments)]
    fn frame(
        &mut self,
        pane: &str,
        generation: u64,
        bytes: Vec<u8>,
        arrived: GridSize,
        full: bool,
    ) {
        let Some(entry) = self.panes.get_mut(pane) else {
            return;
        };
        if entry.current_generation != Some(generation) || entry.session.is_none() {
            return;
        }
        let expected = entry.view.or(entry.size);
        if expected != Some(arrived) {
            entry.need_full = true;
            if entry.foreign_grid.replace(arrived) != Some(arrived) {
                crate::diagnostic!(json!({
                    "component": "terminal", "kind": "terminal.frame_geometry_mismatch",
                    "pane_id": pane, "frame": [arrived.cols, arrived.rows],
                    "expected": expected.map(|size| [size.cols, size.rows]),
                }));
            }
            return;
        }
        entry.foreign_grid = None;
        if entry.need_full && !full {
            return;
        }
        // The replacement full frame resets the screen's parser itself, so no
        // empty canvas is ever shown between the two.
        let reset = std::mem::take(&mut entry.need_full);
        let regrid = reset || entry.told_grid.replace(arrived) != Some(arrived);
        entry.told_grid = Some(arrived);
        let watched = self.watches.remove(pane).is_some();
        if let Some(recovery) = entry.recovery.take() {
            crate::diagnostic!(json!({
                "kind": "terminal.control_frame_ready", "pane_id": pane,
                "generation": generation, "occurred_at": unix_ms(),
                "retries": recovery.retries,
                "last_attempt_at_unix_ms": recovery.last_attempt_at_unix_ms,
                "rows": arrived.rows, "cols": arrived.cols,
            }));
        }
        entry.lifecycle.message = None;
        entry.lifecycle.retry_decision = "none";
        self.sync(pane);
        if regrid {
            self.deliveries.push(Delivery::Grid {
                pane: pane.to_owned(),
                size: arrived,
            });
        }
        // Only a frame this node began with a reset draws the whole screen
        // for a reader that lost output; a transport's own full frames may
        // not.
        if reset {
            let mut drawn = Vec::with_capacity(bytes.len() + 2);
            drawn.extend_from_slice(b"\x1bc");
            drawn.extend_from_slice(&bytes);
            self.output(pane, drawn, true);
        } else {
            self.output(pane, bytes, false);
        }
        if watched {
            self.report(TerminalReport::FrameShown {
                pane: pane.to_owned(),
                at_unix_ms: unix_ms(),
            });
        }
    }

    /// A session's close, with the category its transport gave it. A close
    /// that says the pane is over or someone else's ([`final_close`]) is not
    /// tried again; every other close ends only the transport, never the
    /// pane.
    fn closed(
        &mut self,
        shared: &Arc<Shared>,
        pane: &str,
        generation: u64,
        category: &'static str,
        message: String,
        senders: KeySenders,
    ) {
        let now = Instant::now();
        // Told even when the writer's failure on the cut connection retired
        // the session first, or a reconnect already moved the pane to a
        // newer connection: the holder's close is what names the keys, and
        // the reader counted it as answered, so nothing else tells them.
        if let Some(kind) = dropped_input(category)
            && !self.panes.get(pane).is_some_and(|entry| entry.closing)
        {
            self.refuse_from(
                pane,
                kind,
                format!("Pane {pane}'s holder dropped input it could not deliver: {message}"),
                now,
                senders,
            );
        }
        let Some(entry) = self.panes.get_mut(pane) else {
            return;
        };
        if entry.current_generation != Some(generation) || entry.session.is_none() {
            return;
        }
        self.retired.extend(entry.session.take());
        let attempt = entry.lifecycle.attempt;
        let closing = entry.closing;
        // A pane Hide asked to close ends its transport as a
        // consequence of the close. It is not a failure, so nothing is drawn
        // over its last frame.
        if closing {
            let entry = self.panes.get_mut(pane).expect("checked above");
            entry.lifecycle = Lifecycle {
                state: "closing",
                message: None,
                generation,
                attempt,
                exit_category: Some(category.to_owned()),
                retry_decision: "none",
            };
            self.sync(pane);
            crate::diagnostic!(json!({
                "component": "terminal_session",
                "kind": "terminal.session_closed_with_pane",
                "pane_id": pane,
                "generation": generation,
                "attempt": attempt,
                "exit_category": category,
                "retry_decision": "none",
            }));
            return;
        }
        if final_close(category).is_some() {
            self.ended_for_good(pane, generation, attempt, category, message);
            return;
        }
        let entry = self.panes.get_mut(pane).expect("checked above");
        entry.lifecycle = Lifecycle {
            state: "ended",
            message: Some(message.clone()),
            generation,
            attempt,
            exit_category: Some(category.to_owned()),
            retry_decision: "manual",
        };
        self.schedule_recovery(shared, pane, message.clone(), now);
        self.sync(pane);
        let notice = format!("\r\n[{message}]\r\n");
        self.output(pane, notice.into_bytes(), false);
        crate::diagnostic!(json!({
            "component": "terminal_session",
            "kind": "terminal.session_ended",
            "pane_id": pane,
            "generation": generation,
            "attempt": attempt,
            "exit_category": category,
            "retry_decision": self.retry_decision(pane, "manual"),
        }));
    }

    /// A pane whose session cannot come back by attaching again: its
    /// program ended, another node took it over, or its holder speaks a
    /// version this build does not. Nothing is retried; a manual attach
    /// still may. A pane taken over gets no notice drawn: it is shown by
    /// whoever took it.
    fn ended_for_good(
        &mut self,
        pane: &str,
        generation: u64,
        attempt: u64,
        category: &'static str,
        message: String,
    ) {
        let Some(entry) = self.panes.get_mut(pane) else {
            return;
        };
        let state = final_close(category).unwrap_or("ended");
        self.retired.extend(entry.session.take());
        entry.recovery = None;
        entry.lifecycle = Lifecycle {
            state,
            message: Some(message.clone()),
            generation,
            attempt,
            exit_category: Some(category.to_owned()),
            retry_decision: "none",
        };
        self.sync(pane);
        if state != "taken_over" {
            let notice = format!("\r\n[{message}]\r\n");
            self.output(pane, notice.into_bytes(), false);
        }
        crate::diagnostic!(json!({
            "component": "terminal_session",
            "kind": "terminal.session_over",
            "pane_id": pane,
            "generation": generation,
            "attempt": attempt,
            "exit_category": category,
            "retry_decision": "none",
        }));
    }

    fn write_failed(&mut self, shared: &Arc<Shared>, pane: &str, generation: u64, message: String) {
        let now = Instant::now();
        let Some(entry) = self.panes.get_mut(pane) else {
            return;
        };
        // A write on a session its holder already closed fails as a
        // consequence of that close, which said what happened.
        if entry.current_generation != Some(generation) || entry.session.is_none() {
            crate::diagnostic!(json!({
                "component": "terminal_session",
                "kind": "terminal.write_failed_after_close",
                "pane_id": pane,
                "generation": generation,
                "message": message,
            }));
            return;
        }
        self.error(pane, "terminal.write_failed", message.clone());
        let entry = self.panes.get_mut(pane).expect("checked above");
        self.retired.extend(entry.session.take());
        entry.lifecycle.state = "unavailable";
        self.schedule_recovery(shared, pane, message.clone(), now);
        self.sync(pane);
        crate::diagnostic!(json!({
            "component": "terminal_session",
            "kind": "terminal.control_write_failed",
            "pane_id": pane,
            "generation": generation,
            "message": message,
            "retry_decision": self.retry_decision(pane, "manual"),
        }));
    }

    /// Whether the engine's input can go to `pane`: a pane this node tracks,
    /// or one whose holder it runs or starts and tracks nothing of
    /// ([`Attacher::holds`]), as after the node starts again or once
    /// `forget_unowned` dropped an idle entry. Such a pane gets an entry
    /// here, so the input attaches it (`attach_for_input`) as it does a
    /// released one; the entries this adds are bounded by the holders the
    /// node runs.
    fn takes_input(&mut self, shared: &Shared, pane: &str) -> bool {
        if self.panes.contains_key(pane) {
            return true;
        }
        if !shared.attacher.holds(pane) {
            return false;
        }
        self.panes.entry(pane.to_owned()).or_default();
        true
    }

    /// Attaches `pane` for the engine's input only when no screen holds it:
    /// one the core released, or one this node knows only from a control
    /// such as `Asleep` that came before any attach (a device just linked,
    /// with-hide/hide-private#660). It reads released throughout and is
    /// released again once the input ends, unless the core attaches it
    /// meanwhile, so a pane no screen shows keeps no session (and a
    /// device's node sends no output) after it.
    fn attach_for_input(&mut self, shared: &Arc<Shared>, pane: &str, now: Instant) {
        let Some(entry) = self.panes.get_mut(pane) else {
            return;
        };
        if entry.session.is_some()
            || entry.closing
            || !matches!(entry.lifecycle.state, "released" | "idle")
        {
            return;
        }
        let message =
            entry.lifecycle.message.clone().unwrap_or_else(|| {
                format!("Pane {pane} is attached only while Hide types into it")
            });
        entry.release_after_input.get_or_insert(message);
        self.request_control(shared, pane, now);
    }

    fn finish_input_release(&mut self, pane: &str) {
        let message = self.panes.get_mut(pane).and_then(|entry| {
            if entry.commands.is_empty() && entry.letter.is_none() {
                entry.release_after_input.take()
            } else {
                None
            }
        });
        if let Some(message) = message {
            self.release(pane, message);
        }
    }

    fn release(&mut self, pane: &str, message: String) {
        let Some(entry) = self.panes.get_mut(pane) else {
            return;
        };
        if entry.lifecycle.state == "released" {
            return;
        }
        if !entry.commands.is_empty() || entry.letter.is_some() {
            let first = entry.release_after_input.is_none();
            entry.release_after_input = Some(message);
            self.watches.remove(pane);
            self.sync(pane);
            if first {
                self.deliveries.push(Delivery::Forget {
                    pane: pane.to_owned(),
                });
            }
            return;
        }
        self.retire_released(pane, message);
    }

    /// Releases `pane` now, whatever input is still in flight: its session
    /// and any opening one are retired (a late one reads the pane released
    /// and is not installed), and it reads released until it attaches again.
    fn retire_released(&mut self, pane: &str, message: String) {
        let Some(entry) = self.panes.get_mut(pane) else {
            return;
        };
        entry.release_after_input = None;
        entry.pending_spawn = None;
        // A released pane draws no frame until it attaches again.
        self.watches.remove(pane);
        let generation = entry.current_generation.unwrap_or_default();
        self.retired.extend(entry.session.take());
        entry.awaiting_size = false;
        entry.recovery = None;
        let lost = entry.hold.discard("released");
        entry.lifecycle = Lifecycle {
            state: "released",
            message: Some(message),
            generation,
            attempt: entry.lifecycle.attempt,
            exit_category: None,
            retry_decision: "on_next_visit",
        };
        self.sync(pane);
        self.refuse_discarded(pane, lost, Instant::now());
        self.drop_replay(pane, "released");
        self.deliveries.push(Delivery::Forget {
            pane: pane.to_owned(),
        });
        crate::diagnostic!(json!({
            "component": "terminal_session",
            "kind": "terminal.session_released",
            "pane_id": pane,
            "generation": generation,
        }));
    }

    fn resize(&mut self, shared: &Arc<Shared>, pane: &str, size: GridSize, now: Instant) {
        let entry = self.panes.entry(pane.to_owned()).or_default();
        if entry.awaiting_size {
            entry.awaiting_size = false;
            entry.recovery = None;
            entry.size = Some(size);
            entry.lifecycle.state = "idle";
            self.request_control(shared, pane, now);
            return;
        }
        let previous = entry.size.replace(size);
        entry.size_from_holder = false;
        if previous == Some(size) && !entry.need_full {
            return;
        }
        crate::diagnostic!(json!({
            "kind": "terminal.resize_settled", "pane_id": pane,
            "rows": size.rows, "cols": size.cols,
        }));
        let result = match entry.session.as_ref() {
            // At the size it has, a pane that awaits a full frame asks for one.
            Some(session) if previous == Some(size) => session
                .redraw(size.rows, size.cols)
                .map_err(|refused| refused.message(pane)),
            Some(session) => session
                .resize(size.rows, size.cols)
                .map_err(|refused| refused.message(pane)),
            None => Ok(()),
        };
        if let Err(message) = result {
            self.error(pane, "terminal.resize_failed", message);
        }
    }

    /// A reader lost output: the next frame it draws is a full one.
    fn redraw(&mut self, pane: &str, cause: &'static str) {
        let Some(entry) = self.panes.get_mut(pane) else {
            return;
        };
        entry.need_full = true;
        crate::diagnostic!(json!({
            "component": "terminal", "kind": "terminal.redraw_requested",
            "pane_id": pane, "cause": cause,
            "generation": entry.current_generation,
        }));
        if let (Some(session), Some(size)) = (entry.session.as_ref(), entry.size)
            && let Err(refused) = session.redraw(size.rows, size.cols)
        {
            self.error(pane, "terminal.resize_failed", refused.message(pane));
        }
    }

    /// Advances what time alone moves, and answers when it must run next.
    fn tick(&mut self, shared: &Arc<Shared>, now: Instant) -> Option<Instant> {
        let waiting = self
            .panes
            .iter()
            .filter_map(|(pane, entry)| entry.pending_spawn.as_ref().map(|_| pane.clone()))
            .collect::<Vec<_>>();
        for pane in waiting {
            self.admit_spawn(shared, &pane);
        }
        self.expire_fork_input(now);
        self.requests.expire_permits(now);
        for entry in self.panes.values_mut() {
            entry.hold.expire_permits(now);
        }
        let replays = self
            .panes
            .iter()
            .filter(|(_, entry)| {
                entry
                    .replay
                    .as_ref()
                    .is_some_and(|replay| now >= replay.ends)
            })
            .map(|(pane, _)| pane.clone())
            .collect::<Vec<_>>();
        for pane in replays {
            // Its pane did not take the keys in time: an attaching pane
            // drops keys that old too.
            self.drop_replay(&pane, "timeout");
        }
        let due = self
            .panes
            .iter()
            .filter(|(pane, entry)| {
                self.shown.contains(*pane)
                    && entry
                        .recovery
                        .as_ref()
                        .and_then(|recovery| recovery.due)
                        .is_some_and(|due| now >= due)
            })
            .map(|(pane, _)| pane.clone())
            .collect::<Vec<_>>();
        for pane in due {
            self.retry(shared, &pane, now);
        }
        let reports = self
            .facts
            .iter_mut()
            .filter_map(|(pane, facts)| facts.due(now).map(|fact| (pane.clone(), fact)))
            .collect::<Vec<_>>();
        for (pane, fact) in reports {
            self.report_input(pane, fact);
        }
        for unreported in self.refusals.due(now) {
            unreported.log("terminal_service");
        }
        self.next_deadline()
    }

    fn retry(&mut self, shared: &Arc<Shared>, pane: &str, now: Instant) {
        let entry = self.panes.get_mut(pane).expect("collected by the caller");
        if entry.closing {
            entry.recovery = None;
            return;
        }
        let recovery = entry.recovery.as_mut().expect("collected by the caller");
        let retry = recovery.advance(now);
        let message = recovery.message();
        if retry && entry.size.is_some() {
            let attempt = entry.lifecycle.attempt + 1;
            self.start_session(
                shared,
                pane,
                attempt,
                "automatic_bounded",
                Some(message.clone()),
                now,
            );
        } else {
            entry.lifecycle.message = Some(message.clone());
            entry.lifecycle.retry_decision = if retry { "automatic_bounded" } else { "manual" };
            if !retry {
                entry.lifecycle.state = "unavailable";
                self.retired.extend(entry.session.take());
                // A late spawn cannot revive an exhausted attempt.
                entry.current_generation = None;
                // The pane is no longer connecting; keys held for it would
                // run whenever the operator reconnects, so they end here.
                log_discarded(pane, entry.hold.discard("session_failed"));
                if let Some(replay) = entry.replay.take() {
                    replay.discard(pane, "session_failed");
                }
            }
            self.sync(pane);
        }
        self.note(
            pane,
            if retry {
                "terminal.retrying"
            } else {
                "terminal.retries_exhausted"
            },
            format!("Pane {pane}: {message}"),
        );
    }

    fn next_deadline(&self) -> Option<Instant> {
        let panes = self.panes.iter().flat_map(|(pane, entry)| {
            let retry = entry
                .recovery
                .as_ref()
                .and_then(|recovery| recovery.due)
                .filter(|_| self.shown.contains(pane));
            let replay = entry.replay.as_ref().map(|replay| replay.ends);
            [retry, entry.hold.permit_deadline(), replay]
        });
        let facts = self.facts.values().map(InputFacts::deadline);
        panes
            .chain(facts)
            .chain([self.refusals.deadline(), self.requests.deadline()])
            .flatten()
            .min()
    }

    fn expire_fork_input(&mut self, now: Instant) {
        for request in self.requests.expire_forks(now) {
            self.report(TerminalReport::RequestDiscarded {
                request,
                reason: "timeout".to_owned(),
            });
        }
    }
}

#[cfg(test)]
mod tests;
