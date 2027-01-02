//! Desk's agent's own record, read for what its ACP stream leaves out:
//! where the agent's background work started and ended, and where it
//! compacted its conversation. Claude Code's ACP adapter sends nothing when a
//! background command or subagent ends, while the agent's record holds it, so
//! Desk reads that record by the reader a session's conversation is read by
//! (`hide_session::thread`), through the core's own node
//! (`Call::SessionThread`), for every agent whose thread Hide reads. The
//! reader alone decides what an end is, only for an agent whose definition
//! file declares `[session] background_ends`, and what a compaction is, only
//! for a format whose record marks one; Desk only places them among a turn's
//! lines ([`crate::desk::kept_mark`]).
//!
//! The record is read on a thread of its own ([`Follow`]), never on Desk's
//! worker, so a slow node never holds back the turn's ACP messages; what it
//! finds reaches the worker as an order. It is read forward from where the
//! last read ended, so each record is read once; the first read of a session
//! reads its newest page. A mark belongs to the turn whose prompt went out
//! last before the record wrote it, as a turn owns only the ACP messages
//! that came after its prompt ([`hide_desk::session::TurnReader`]): an end
//! written before the newest two turns, such as one a resumed session's
//! newest page holds, is no turn's.
//!
//! The same pages say what model and effort the session ran with
//! ([`Record::choice`]): each page read is taken into one
//! [`SessionChoice`], the rule a pane's session bar reads by, and the
//! thread's bar shows it (`ThreadChoice::of`, with-hide/hide#3823).
//!
//! What started and has not ended is what the agent still runs
//! ([`Record::running`]): a start this process's turns wrote that no end
//! named since. While that list holds one, the thread reads the record
//! forward again every [`RUNNING_READ`], so an end written after the turn
//! closed takes its work off the list; it stops once nothing runs, and ends
//! with the process, which ends the work with it (mission-135
//! running-tray-bot).
//!
//! An empty list alone does not say that nothing runs: the seat is told so
//! ([`Record::nothing_runs`]) only for an agent whose background work Hide can
//! know, once every record its process wrote was read, and read once more
//! [`RUNNING_READ`] after the turn's last ask, since a record may reach the
//! file after the turn closed.
//!
//! While a turn the agent started on its own runs, the record is read on the
//! same interval for how that turn ends ([`super::own_end`]).

use std::collections::{BTreeSet, VecDeque};
use std::sync::Arc;
use std::sync::mpsc::Sender;
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use hide_desk::AdapterId;
use hide_node_link::protocol::Call;
use hide_session::thread::{
    Field, PageChoice, SessionChoice, ThreadCursor, ThreadPage, ThreadRead, ThreadRequest, Unread,
};
use serde_json::{Value, json};

use super::own_end::{OwnTurn, Reading};
use super::seat::SeatOrder;
use crate::node_access::NodeLink;
use crate::recover::Resident;

/// How long one page of a read may take; a read takes at most
/// [`MAX_PAGES`] of them.
const READ_TIMEOUT: Duration = Duration::from_secs(10);
/// Forward pages one read takes at most; past it the rest is read next time,
/// from where this read ended.
const MAX_PAGES: usize = 8;
/// How often the record is read again while work it started has not ended:
/// the core's interval for reading an agent's own files again
/// (`crate::labels::worker::FOLLOW_UP_READ`).
const RUNNING_READ: Duration = Duration::from_secs(3);
/// The work a record lists as still running at most. Nothing it holds can
/// be dropped, since none of it has ended, so past it a start is counted
/// unlisted by its kind ([`Unlisted`]) and logged once
/// (`desk.record_running_full`); the screen names fewer still and counts the
/// rest (`seat::MAX_NAMED_RUNNING`).
const MAX_RUNNING: usize = 1024;
/// The newest ended work a record remembers by its id, so an end told again
/// takes nothing off ([`Record::track`]): as much as it lists running at most,
/// past which the oldest goes, whose end is by then long told.
const MAX_ENDED: usize = MAX_RUNNING;
/// What a start's description keeps, enough for the one line a row shows.
const MAX_STARTED_WORDS: usize = 512;
/// The turns a mark may belong to: the running one and the one before it,
/// whose end a read taken as it closed, or the next turn's read after the
/// agent rested, may still be bringing in.
pub(super) const TURNS: usize = 2;

/// Keep each turn's original prompt time and discard attribution to older
/// turns, whose replies the runtime can no longer place a mark in.
fn remember_turn(turns: &mut VecDeque<(u64, u64)>, tag: u64, since_ms: u64) {
    if turns.back().is_some_and(|(held, _)| *held == tag) {
        return;
    }
    if turns.len() == TURNS {
        turns.pop_front();
    }
    turns.push_back((tag, since_ms));
}

/// Where background work started or ended, or where the agent compacted,
/// for turn `tag`: the reader's update kept as a turn's line
/// (`crate::desk::kept_mark`), dated by the record (`_meta.hide.at_ms`).
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Mark {
    pub tag: u64,
    pub line: Value,
}

/// What Desk has read of its session's record.
pub(super) struct Record {
    request: ThreadRequest,
    /// Where the last read ended; `None` before the first read, or after
    /// the file was replaced.
    cursor: Option<ThreadCursor>,
    /// The newest turns, oldest first, each with when its prompt went out.
    turns: VecDeque<(u64, u64)>,
    /// A refused read was logged; the next is logged only after one
    /// succeeds.
    refused: bool,
    /// When this process's first turn's prompt went out: a start written
    /// before it is an earlier process's, whose work ended with it.
    opened_ms: Option<u64>,
    /// The work started and not ended, oldest first ([`Self::running`]).
    running: Vec<Started>,
    /// The work started past [`MAX_RUNNING`], counted by kind and listed
    /// nowhere ([`Self::unlisted`]).
    unlisted: Unlisted,
    /// The newest work whose end took it off the list or the count, by its
    /// `bg:<task>` id, oldest first: at most [`MAX_ENDED`].
    ended: VecDeque<String>,
    /// A start past [`MAX_RUNNING`] was logged; the next is logged only
    /// after the list has room again.
    full: bool,
    /// The model and the effort the pages read so far say the session ran
    /// with ([`Self::choice`]).
    choice: SessionChoice,
    /// Each field the agent's records left unread, and why, already logged
    /// for this record (at most two fields by four reasons).
    unread: BTreeSet<(Field, Unread)>,
    /// A page moved [`Self::choice`] since the thread last told it.
    choice_moved: bool,
    /// Every record this process wrote until where the last read ended was
    /// read, and none that may have started background work was passed over.
    whole: bool,
    /// The last read stopped at [`MAX_PAGES`], before the record's end.
    behind: bool,
    /// The turn the agent started on its own that runs, until the record
    /// says how it ended.
    own: Option<Reading>,
}

/// Work still running that the list holds no room for, by kind: counted, so
/// the row still counts it and the record is still read until its end,
/// which an end read forward naming no listed start takes off.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Unlisted {
    pub subagents: u32,
    pub other: u32,
}

impl Unlisted {
    fn is_empty(self) -> bool {
        self.subagents == 0 && self.other == 0
    }

    /// The count of `kind`'s work.
    fn of(&mut self, kind: Option<&str>) -> &mut u32 {
        if kind == Some("subagent") {
            &mut self.subagents
        } else {
            &mut self.other
        }
    }

    /// Takes one of `kind`'s off, or of the other kind when `kind`'s has none
    /// (an end that does not say its kind).
    fn ended(&mut self, kind: Option<&str>) {
        if *self.of(kind) > 0 {
            *self.of(kind) -= 1;
        } else if self.subagents > 0 {
            self.subagents -= 1;
        } else {
            self.other = self.other.saturating_sub(1);
        }
    }
}

/// Background work the record says started and has not said ended: its
/// start's `bg:<task>` id, which its end names, and what the start says.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Started {
    pub id: String,
    /// `command`, `subagent` or `monitor`, when the start says.
    pub kind: Option<String>,
    /// What the agent called the work, when the record says.
    pub description: Option<String>,
    /// The call that started it, whose input names it.
    pub call: Option<String>,
    pub at_ms: Option<u64>,
    /// When a timer is over on its own, when the start says.
    pub due_ms: Option<u64>,
}

impl Record {
    /// The record of `adapter`'s session `session_id`, run in `cwd` in
    /// `account`, the one the process's profile runs in, when Hide reads its
    /// agent's thread.
    pub(super) fn of(
        adapter: AdapterId,
        session_id: &str,
        cwd: &str,
        account: hide_agent_adapter::AccountKey,
    ) -> Option<Self> {
        let agent = adapter.catalog()?.session?;
        if !hide_session::thread::reads(agent) {
            return None;
        }
        Some(Self {
            request: ThreadRequest {
                agent,
                reference_kind: "id".into(),
                reference_value: session_id.to_owned(),
                cwd: Some(cwd.to_owned()),
                account,
                read: ThreadRead::Newest,
            },
            cursor: None,
            turns: VecDeque::new(),
            refused: false,
            opened_ms: None,
            running: Vec::new(),
            unlisted: Unlisted::default(),
            ended: VecDeque::new(),
            full: false,
            choice: SessionChoice::default(),
            unread: BTreeSet::new(),
            choice_moved: false,
            whole: false,
            behind: false,
            own: None,
        })
    }

    /// What the pages read so far say the session ran with.
    pub(super) fn choice(&self) -> &SessionChoice {
        &self.choice
    }

    /// Forgets what the pages read so far said the session ran with, told
    /// as a move when they had said anything.
    fn forget_choice(&mut self) {
        let said = Field::ALL
            .iter()
            .any(|field| self.choice.get(*field).is_some());
        self.choice = SessionChoice::default();
        self.choice_moved |= said;
    }

    /// Takes what a newest or forward page says of the session's model and
    /// effort, and logs once each field the agent's records should name and
    /// left unread (the bar then shows the default alone).
    fn take_choice(&mut self, page: &ThreadPage) {
        let agent = self.request.agent;
        let taken = self.choice.take(agent, &PageChoice::of(page));
        self.choice_moved |= taken.moved;
        for (field, reason) in taken.unread {
            if self.unread.insert((field, reason)) {
                crate::diagnostic!(json!({
                    "component": "desk",
                    "kind": "desk.choice_unread",
                    "agent": agent.as_str(),
                    "field": field.as_str(),
                    "reason": reason.as_str(),
                    "session": self.request.reference_value,
                }));
            }
        }
    }

    /// Turn `tag`'s prompt went out at `since_ms`.
    fn turn(&mut self, tag: u64, since_ms: u64) {
        self.opened_ms.get_or_insert(since_ms);
        remember_turn(&mut self.turns, tag, since_ms);
    }

    /// What the seat last said of the turn its agent started on its own, none
    /// once none runs.
    fn own_turn(&mut self, told: Option<OwnTurn>) {
        match (&mut self.own, told) {
            (Some(own), Some(turn)) if own.tag() == turn.tag => own.told(turn),
            (own, turn) => *own = turn.map(Reading::new),
        }
    }

    /// The work this process's agent started and the record has not said
    /// ended, oldest first.
    pub(super) fn running(&self) -> &[Started] {
        &self.running
    }

    /// The work still running that the list holds no room for, by kind.
    pub(super) fn unlisted(&self) -> Unlisted {
        self.unlisted
    }

    /// Whether anything this process's agent started still runs, listed or
    /// not.
    fn runs(&self) -> bool {
        !self.running.is_empty() || !self.unlisted.is_empty()
    }

    /// Whether the record proves that nothing this process's agent started
    /// still runs in the background. One read in part, refused, or of an agent
    /// whose background work Hide cannot know proves nothing.
    fn nothing_runs(&self) -> bool {
        self.request.agent.knows_background() && self.whole && !self.behind && !self.runs()
    }

    /// Whether `page`, read from the newest records, reaches back to this
    /// process's first turn.
    fn reaches_back(&self, page: &ThreadPage) -> bool {
        let at_ms = |update: Value| update.pointer("/_meta/hide/at_ms")?.as_u64();
        page.before.is_none()
            || page
                .updates
                .iter()
                .filter_map(|update| at_ms(serde_json::to_value(update).ok()?))
                .any(|at| self.opened_ms.is_some_and(|opened| at < opened))
    }

    /// Keeps what mark `line` says of the work still running: a start this
    /// process wrote joins the list, an end takes its start off. A start
    /// with no time counts only when read forward, after the last read; on a
    /// newest page it may be this process's, so the record proves nothing.
    fn track(&mut self, line: &Value, forward: bool) {
        let Some(id) = line.get("toolCallId").and_then(Value::as_str) else {
            return;
        };
        let hide = line.pointer("/_meta/hide");
        let at_ms = hide
            .and_then(|hide| hide.get("at_ms"))
            .and_then(Value::as_u64);
        let this_process = match (at_ms, self.opened_ms) {
            (Some(at), Some(opened)) => at >= opened,
            (Some(_), None) => false,
            (None, _) => forward,
        };
        if let Some(end) = hide.and_then(|hide| hide.get("background_end")) {
            let listed = self.running.len();
            self.running.retain(|started| started.id != id);
            // An end this process wrote that names no listed start is one of
            // the work counted unlisted, an earlier process's work having
            // ended with it. An end told again (a subagent its agent stopped,
            // by the stop's result and then by a notification) takes no
            // second one off. Only an end read forward takes one off: a newest
            // page read again after a refused cursor may hold an end the last
            // read already took, longer ago than `ended` remembers
            // (verify round 3). An end first read on such a page leaves its
            // work counted, the one error left: ended work that still shows
            // as running until the process ends, never running work that
            // leaves the row early.
            if self.running.len() == listed {
                if !this_process || !forward || self.ended.iter().any(|ended| ended == id) {
                    return;
                }
                self.unlisted.ended(end.get("kind").and_then(Value::as_str));
            }
            self.remember_ended(id.to_owned());
            return;
        }
        let Some(start) = hide.and_then(|hide| hide.get("background_start")) else {
            return;
        };
        self.whole &= at_ms.is_some() || forward;
        if !this_process || self.running.iter().any(|started| started.id == id) {
            return;
        }
        if self.running.len() >= MAX_RUNNING {
            let count = self.unlisted.of(start.get("kind").and_then(Value::as_str));
            *count = count.saturating_add(1);
            if !std::mem::replace(&mut self.full, true) {
                crate::diagnostic!(json!({
                    "component": "desk",
                    "kind": "desk.record_running_full",
                    "agent": self.request.agent.as_str(),
                    "cap": MAX_RUNNING,
                }));
            }
            return;
        }
        self.full = false;
        let word = |key: &str| {
            start
                .get(key)
                .and_then(Value::as_str)
                .map(|text| crate::desk::cut_text(text, MAX_STARTED_WORDS))
        };
        self.running.push(Started {
            id: id.to_owned(),
            kind: word("kind"),
            description: word("description"),
            call: word("call"),
            at_ms,
            due_ms: start.get("due_ms").and_then(Value::as_u64),
        });
    }

    fn remember_ended(&mut self, id: String) {
        if self.ended.len() == MAX_ENDED {
            self.ended.pop_front();
        }
        self.ended.push_back(id);
    }

    /// Takes the timers due by `now_ms` off the list: the record may never
    /// say one ended.
    fn expire(&mut self, now_ms: u64) {
        let due = |started: &mut Started| started.due_ms.is_some_and(|due| due <= now_ms);
        let over: Vec<Started> = self.running.extract_if(.., due).collect();
        for started in over {
            self.remember_ended(started.id);
        }
    }

    /// Reads what the record wrote since the last read and answers the
    /// marks a turn owns, in record order.
    fn read(&mut self, node: &dyn NodeLink) -> Vec<Mark> {
        let mut marks = Vec::new();
        for _ in 0..MAX_PAGES {
            let forward = self.cursor.is_some();
            let mut request = self.request.clone();
            request.read = match &self.cursor {
                Some(cursor) => ThreadRead::From(cursor.clone()),
                None => ThreadRead::Newest,
            };
            let page = match crate::node_access::call_as::<ThreadPage>(
                node,
                Call::SessionThread { request },
                READ_TIMEOUT,
            ) {
                Ok(page) => page,
                Err(error) => {
                    if !std::mem::replace(&mut self.refused, true) {
                        crate::diagnostic!(json!({
                            "component": "desk",
                            "kind": "desk.record_unread",
                            "agent": self.request.agent.as_str(),
                            "session": self.request.reference_value,
                            "error": error.to_string(),
                        }));
                    }
                    // What the record proved is not known now: the bar shows
                    // the default until a read proves it again from the
                    // newest page.
                    self.forget_choice();
                    self.whole = false;
                    // A replaced file refuses the cursor: the next read
                    // starts again from its newest page.
                    if forward {
                        self.cursor = None;
                    }
                    return marks;
                }
            };
            self.refused = false;
            self.take_choice(&page);
            self.behind = page.more;
            self.cursor = Some(page.end.clone());
            if !forward {
                self.whole = self.reaches_back(&page);
            }
            self.whole &= !page.may_hide_work();
            let updates: Vec<Value> = page
                .updates
                .iter()
                .filter_map(|update| serde_json::to_value(update).ok())
                .collect();
            if let Some(own) = &mut self.own {
                for update in &updates {
                    own.take(update, forward);
                }
            }
            marks.extend(self.marks(updates, forward));
            if !self.behind {
                break;
            }
        }
        marks
    }

    /// The marks among `updates`, read in record order, each with the turn
    /// it belongs to: the newest whose prompt went out before the record
    /// wrote it. A mark with no time is the newest turn's only when read
    /// forward, where everything came after the last read.
    fn marks(&mut self, updates: impl IntoIterator<Item = Value>, forward: bool) -> Vec<Mark> {
        let mut marks = Vec::new();
        for update in updates {
            let Some(line) = crate::desk::kept_mark(&update) else {
                continue;
            };
            self.track(&line, forward);
            let owner = match line.pointer("/_meta/hide/at_ms").and_then(Value::as_u64) {
                Some(at) => self
                    .turns
                    .iter()
                    .rev()
                    .find(|(_, since)| *since <= at)
                    .map(|(tag, _)| *tag),
                None => self.turns.back().filter(|_| forward).map(|(tag, _)| *tag),
            };
            if let Some(tag) = owner {
                marks.push(Mark { tag, line });
            }
        }
        marks
    }
}

/// What the seat asked for and the thread has not read yet: the newest
/// [`TURNS`] turns with when each one's prompt went out, and the node the
/// newest ask named. Asks that come while a read runs fold into it, so it
/// never holds more than [`TURNS`] turns however many calls the running turn
/// makes, and one read takes everything the record wrote until then.
#[derive(Default)]
struct Pending {
    turns: VecDeque<(u64, u64)>,
    node: Option<Arc<dyn NodeLink>>,
    /// The seat's newest word of the turn its agent started on its own.
    own: Option<Option<OwnTurn>>,
    /// The seat let its [`Follow`] go: the thread ends once what is pending
    /// was read.
    closed: bool,
}

impl Pending {
    /// An ask for turn `tag`, whose prompt went out at `since_ms`, through
    /// `node`, the core's own.
    fn ask(&mut self, tag: u64, since_ms: u64, node: Arc<dyn NodeLink>) {
        remember_turn(&mut self.turns, tag, since_ms);
        self.node = Some(node);
    }
}

type Shared = Arc<(Mutex<Pending>, Condvar)>;

fn pending(shared: &Shared) -> MutexGuard<'_, Pending> {
    shared.0.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The thread that reads one Desk session's record. Dropping it ends the
/// thread after the read under way and what was asked behind it, each at
/// most [`MAX_PAGES`] pages of [`READ_TIMEOUT`] (160 s together); the seat's
/// runner never waits for it. The seat's runner drops it with the process,
/// so the reads again while work runs ([`RUNNING_READ`]) end with it too.
pub(super) struct Follow {
    shared: Shared,
}

impl Follow {
    /// Starts the thread over `record`, the record of the process `grant`;
    /// what it finds goes to the seat's runner as [`SeatOrder::Background`],
    /// the work still running and whether the record proves that nothing runs,
    /// each time either changes, as [`SeatOrder::Running`], and what the
    /// session ran with, each time it changes, as [`SeatOrder::Choice`].
    pub(super) fn start(
        record: Record,
        orders: Sender<SeatOrder>,
        grant: u64,
    ) -> std::io::Result<Self> {
        Self::start_every(record, orders, grant, RUNNING_READ)
    }

    /// [`Self::start`], reading again every `every`.
    pub(super) fn start_every(
        record: Record,
        orders: Sender<SeatOrder>,
        grant: u64,
        every: Duration,
    ) -> std::io::Result<Self> {
        let shared = Shared::default();
        let thread = Arc::clone(&shared);
        let mut record = record;
        Resident::spawn("hide-core-desk-record", move || {
            follow(&mut record, &thread, &orders, grant, every);
        })?;
        Ok(Self { shared })
    }

    /// Asks for what the record wrote since the last read, for turn `tag`.
    pub(super) fn read(&self, tag: u64, since_ms: u64, node: Arc<dyn NodeLink>) {
        pending(&self.shared).ask(tag, since_ms, node);
        self.shared.1.notify_one();
    }

    /// Reads on for how turn `turn`, which the agent started on its own,
    /// ends, told as [`SeatOrder::OwnEnd`]; for no turn once it is over or a
    /// prompt took it over.
    pub(super) fn own_turn(&self, turn: Option<OwnTurn>, node: Arc<dyn NodeLink>) {
        let mut pending = pending(&self.shared);
        pending.own = Some(turn);
        if turn.is_some() {
            pending.node = Some(node);
        }
        drop(pending);
        self.shared.1.notify_one();
    }
}

impl Drop for Follow {
    fn drop(&mut self) {
        pending(&self.shared).closed = true;
        self.shared.1.notify_one();
    }
}

/// Reads the record each time something is pending, taking every ask that
/// waited behind a slow read as one read, since one read takes everything
/// written until then; and, while work the record started has not ended,
/// listed or counted unlisted, or a turn the agent started on its own runs,
/// again every `every` through the node the last ask named, forward from
/// where the last read ended, until nothing runs or the seat lets it go. An
/// ask that found nothing running is read once more `every` later, before the
/// seat is told so: what the turn wrote last may have come after its read.
fn follow(
    record: &mut Record,
    shared: &Shared,
    orders: &Sender<SeatOrder>,
    grant: u64,
    every: Duration,
) {
    let mut node: Option<Arc<dyn NodeLink>> = None;
    let mut read_again = false;
    let mut idle = false;
    loop {
        let turns = {
            let mut waiting = pending(shared);
            loop {
                if let Some(own) = waiting.own.take() {
                    record.own_turn(own);
                }
                if waiting.node.is_some() {
                    break;
                }
                if waiting.closed {
                    return;
                }
                if node.is_some() && (read_again || record.runs() || record.own.is_some()) {
                    let (next, wait) = shared
                        .1
                        .wait_timeout(waiting, every)
                        .unwrap_or_else(PoisonError::into_inner);
                    waiting = next;
                    if wait.timed_out() && waiting.node.is_none() && !waiting.closed {
                        break;
                    }
                } else {
                    waiting = shared
                        .1
                        .wait(waiting)
                        .unwrap_or_else(PoisonError::into_inner);
                }
            }
            read_again = waiting.node.is_some();
            if let Some(asked) = waiting.node.take() {
                node = Some(asked);
            }
            std::mem::take(&mut waiting.turns)
        };
        let Some(link) = node.clone() else {
            continue;
        };
        for (tag, since_ms) in turns {
            record.turn(tag, since_ms);
        }
        let before = (record.running().to_vec(), record.unlisted());
        let marks = record.read(link.as_ref());
        record.expire(crate::links::now_ms());
        for mark in marks {
            let sent = orders.send(SeatOrder::Background {
                tag: mark.tag,
                line: mark.line,
            });
            if sent.is_err() {
                return;
            }
        }
        let was_idle = std::mem::replace(&mut idle, !read_again && record.nothing_runs());
        if record.running() != before.0.as_slice()
            || record.unlisted() != before.1
            || idle != was_idle
        {
            let sent = orders.send(SeatOrder::Running {
                grant,
                work: record.running().to_vec(),
                unlisted: record.unlisted(),
                idle,
            });
            if sent.is_err() {
                return;
            }
        }
        if let Some(own) = &mut record.own
            && let Some(cut) = own.over()
        {
            let tag = own.tag();
            record.own = None;
            if orders.send(SeatOrder::OwnEnd { grant, tag, cut }).is_err() {
                return;
            }
        }
        if std::mem::take(&mut record.choice_moved) {
            let sent = orders.send(SeatOrder::Choice {
                grant,
                choice: record.choice().clone(),
            });
            if sent.is_err() {
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record() -> Record {
        Record::of(AdapterId::CLAUDE, "s1", "/desk", Default::default())
            .expect("Claude Code writes its ends")
    }

    fn call(id: &str) -> Value {
        json!({"sessionUpdate": "tool_call", "toolCallId": id, "title": "Bash"})
    }

    fn end(task: &str, at: Option<u64>) -> Value {
        let mut hide = json!({"background_end": {"result": "failed", "kind": "command"}});
        if let Some(at) = at {
            hide["at_ms"] = json!(at);
        }
        json!({"sessionUpdate": "tool_call", "toolCallId": format!("bg:{task}"), "title": "", "_meta": {"hide": hide}})
    }

    fn start(task: &str, at: Option<u64>) -> Value {
        let mut hide =
            json!({"background_start": {"kind": "command", "call": format!("toolu_{task}")}});
        if let Some(at) = at {
            hide["at_ms"] = json!(at);
        }
        json!({"sessionUpdate": "tool_call_update", "toolCallId": format!("bg:{task}"), "_meta": {"hide": hide}})
    }

    fn running(record: &Record) -> Vec<&str> {
        record
            .running()
            .iter()
            .map(|started| started.id.as_str())
            .collect()
    }

    /// What started and has not ended is what still runs: a start this
    /// process's turns wrote joins the list with what it says, its end
    /// takes it off whichever turn wrote it, and a start written before the
    /// process's first turn, an earlier process's whose work ended with it,
    /// or one with no time on a newest page read again, never joins.
    #[test]
    fn what_started_and_has_not_ended_is_what_still_runs() {
        let mut record = record();
        record.turn(7, 100);
        record.marks(
            [
                start("old", Some(90)),
                start("b1", Some(120)),
                start("b2", Some(130)),
            ],
            false,
        );
        assert_eq!(running(&record), ["bg:b1", "bg:b2"]);
        assert_eq!(
            record.running()[0],
            Started {
                id: "bg:b1".into(),
                kind: Some("command".into()),
                description: None,
                call: Some("toolu_b1".into()),
                at_ms: Some(120),
                due_ms: None,
            }
        );
        record.turn(8, 200);
        record.turn(9, 300);
        record.marks([end("b1", Some(350)), end("old", Some(360))], true);
        assert_eq!(running(&record), ["bg:b2"]);
        record.marks([start("b3", None)], false);
        assert_eq!(running(&record), ["bg:b2"]);
        record.marks([start("b3", None), start("b2", Some(370))], true);
        assert_eq!(running(&record), ["bg:b2", "bg:b3"]);
    }

    /// A timer leaves the list once it is due, with no end in the record; an
    /// end told later takes no other work off, and work with no due time stays.
    #[test]
    fn a_timer_leaves_the_list_once_it_is_due() {
        let mut timer = start("t1", Some(120));
        timer["_meta"]["hide"]["background_start"]["due_ms"] = json!(500);
        let mut record = record();
        record.turn(7, 100);
        record.marks([timer, start("b1", Some(130))], false);
        record.unlisted.other = 1;
        record.expire(499);
        assert_eq!(running(&record), ["bg:t1", "bg:b1"]);
        record.expire(500);
        assert_eq!(running(&record), ["bg:b1"]);
        record.marks([end("t1", Some(510))], true);
        assert_eq!(running(&record), ["bg:b1"]);
        assert_eq!(record.unlisted().other, 1);
    }

    /// Nothing it holds has ended, so a full list drops none of it: the
    /// oldest, whose end has not come, still runs once the others end
    /// (verify round 1), and a start past [`MAX_RUNNING`] is counted
    /// unlisted, so it still runs, and the record is still read, until an
    /// end names it (verify round 2).
    #[test]
    fn a_full_list_keeps_every_start_that_has_not_ended_listed_or_counted() {
        let mut record = record();
        record.turn(1, 100);
        let starts: Vec<Value> = (0..=MAX_RUNNING as u64)
            .map(|at| start(&format!("b{at}"), Some(200 + at)))
            .collect();
        record.marks(starts, true);
        assert_eq!(record.running().len(), MAX_RUNNING);
        assert_eq!(record.running()[0].id, "bg:b0");
        assert_eq!(
            record.unlisted(),
            Unlisted {
                subagents: 0,
                other: 1
            }
        );
        let ends: Vec<Value> = (1..MAX_RUNNING as u64)
            .map(|at| end(&format!("b{at}"), Some(5_000)))
            .collect();
        record.marks(ends, true);
        assert_eq!(running(&record), ["bg:b0"]);
        record.marks([end("b0", Some(5_000))], true);
        assert!(record.running().is_empty());
        assert!(record.runs(), "the unlisted start has not ended");
        // An earlier process's end changes nothing of this one's.
        record.marks([end("old", Some(50))], true);
        assert_eq!(
            record.unlisted(),
            Unlisted {
                subagents: 0,
                other: 1
            }
        );
        record.marks([end(&format!("b{MAX_RUNNING}"), Some(6_000))], true);
        assert!(!record.runs());
    }

    /// An end told again, as Claude Code tells a subagent its agent stopped at
    /// work by the stop's result and then by a notification, ends that work
    /// once: it takes no other work off the count, listed work or not.
    #[test]
    fn an_end_told_again_takes_no_other_work_off_the_count() {
        let mut record = record();
        record.turn(1, 100);
        let starts: Vec<Value> = (0..MAX_RUNNING as u64 + 2)
            .map(|at| start(&format!("b{at}"), Some(200 + at)))
            .collect();
        record.marks(starts, true);
        assert_eq!(record.unlisted().other, 2);
        let listed = [end("b0", Some(5_000)), end("b0", Some(5_006))];
        record.marks(listed, true);
        assert_eq!(record.unlisted().other, 2, "b0 was listed");
        let past = format!("b{MAX_RUNNING}");
        record.marks([end(&past, Some(6_000))], true);
        record.marks([end(&past, Some(6_006))], true);
        assert_eq!(record.unlisted().other, 1, "one more still runs");
        // The rest of the list ends too, one end more than is remembered: the
        // oldest makes room, so the newest told again still takes nothing off.
        let rest = (1..MAX_RUNNING as u64).map(|at| end(&format!("b{at}"), Some(7_000)));
        record.marks(rest.collect::<Vec<_>>(), true);
        assert!(record.running().is_empty());
        assert_eq!(record.ended.len(), MAX_ENDED);
        let newest = end(&format!("b{}", MAX_RUNNING - 1), Some(7_006));
        record.marks([newest], true);
        assert_eq!(record.unlisted().other, 1, "past what is remembered");
    }

    /// The node a read asks through, telling the test of each read.
    struct Told {
        pages: Pages,
        reads: Sender<()>,
    }

    impl NodeLink for Told {
        fn reader_features(&self) -> Option<&hide_node_link::sessions::ReaderFeatures> {
            self.pages.reader_features()
        }

        fn call(
            &self,
            call: Call,
            timeout: Duration,
        ) -> Result<hide_node_link::LinkAnswer, hide_node_link::LinkError> {
            let answer = self.pages.call(call, timeout);
            let _ = self.reads.send(());
            answer
        }
    }

    /// The next order the record's thread sends, a list of the work still
    /// running, after the marks that come before it.
    fn next_running(received: &std::sync::mpsc::Receiver<SeatOrder>) -> (u64, Vec<String>) {
        loop {
            match received.recv_timeout(READ_TIMEOUT).expect("an order") {
                SeatOrder::Running { grant, work, .. } => {
                    return (grant, work.into_iter().map(|started| started.id).collect());
                }
                SeatOrder::Background { .. } => {}
                _ => panic!("the record worker sends marks and lists"),
            }
        }
    }

    /// Work started in a turn and ended after the turn closed leaves the
    /// list at the next read, which the thread takes on its own while
    /// something runs, forward from where the last read ended; once nothing
    /// runs it reads no more until asked.
    #[test]
    fn an_end_written_after_the_turn_takes_its_work_off_at_the_next_read() {
        let (reads, read) = std::sync::mpsc::channel();
        let node = Arc::new(Told {
            pages: Pages::of([
                page(1, json!([start("b1", Some(150))]), false),
                page(2, json!([]), false),
                page(3, json!([end("b1", Some(400))]), false),
            ]),
            reads,
        });
        let (orders, received) = std::sync::mpsc::channel();
        let follow = Follow::start_every(record(), orders, 7, Duration::from_millis(1)).unwrap();
        follow.read(1, 100, node.clone());
        assert_eq!(next_running(&received), (7, vec!["bg:b1".to_owned()]));
        assert_eq!(next_running(&received), (7, Vec::new()));
        for _ in 0..3 {
            read.recv_timeout(READ_TIMEOUT).expect("a read");
        }
        // Nothing runs: no read comes in a hundred of its intervals.
        assert!(read.recv_timeout(Duration::from_millis(100)).is_err());
        let reads = node.pages.reads();
        assert_eq!(reads[0], ThreadRead::Newest);
        assert_eq!(
            reads[1..].iter().map(position).collect::<Vec<_>>(),
            [Some(1), Some(2)]
        );
        drop(follow);
    }

    /// A read that finds nothing started is taken once more, and none of its
    /// own after that; only then is the seat told that nothing runs.
    #[test]
    fn with_nothing_running_the_record_is_read_once_more_and_the_seat_told() {
        let (reads, read) = std::sync::mpsc::channel();
        let node = Arc::new(Told {
            pages: Pages::of([
                page(1, json!([end("b0", Some(150))]), false),
                page(2, json!([]), false),
            ]),
            reads,
        });
        let (orders, received) = std::sync::mpsc::channel();
        let follow = Follow::start_every(record(), orders, 7, Duration::from_millis(1)).unwrap();
        follow.read(1, 100, node.clone());
        read.recv_timeout(READ_TIMEOUT).expect("the asked read");
        read.recv_timeout(READ_TIMEOUT).expect("the read after it");
        assert!(read.recv_timeout(Duration::from_millis(100)).is_err());
        drop(follow);
        let told: Vec<(usize, bool)> = received
            .iter()
            .filter_map(|order| match order {
                SeatOrder::Running { work, idle, .. } => Some((work.len(), idle)),
                _ => None,
            })
            .collect();
        assert_eq!(told, [(0, true)]);
        assert_eq!(
            node.pages.reads().iter().map(position).collect::<Vec<_>>(),
            [None, Some(1)]
        );
    }

    /// The turn's last read may come before the record holds what the turn
    /// started last: the read after it finds that, so the seat is never told
    /// that nothing runs over work that does, and is once it ended.
    #[test]
    fn work_written_after_the_turn_s_last_read_is_never_told_as_nothing_running() {
        let node = Arc::new(Pages::of([
            page(1, json!([]), false),
            page(2, json!([start("b1", Some(150))]), false),
            page(3, json!([end("b1", Some(400))]), false),
        ]));
        let (orders, received) = std::sync::mpsc::channel();
        let follow = Follow::start_every(record(), orders, 7, Duration::from_millis(1)).unwrap();
        follow.read(1, 100, node);
        let mut told = Vec::new();
        while told.len() < 2 {
            if let SeatOrder::Running { work, idle, .. } =
                received.recv_timeout(READ_TIMEOUT).expect("an order")
            {
                told.push((work.len(), idle));
            }
        }
        assert_eq!(told, [(1, false), (0, true)]);
        drop(follow);
    }

    /// `page` with what `with` changes of it.
    fn but(
        page: Result<Value, hide_node_link::LinkError>,
        with: Value,
    ) -> Result<Value, hide_node_link::LinkError> {
        let mut page = page?;
        for (key, value) in with.as_object().unwrap() {
            page[key] = value.clone();
        }
        Ok(page)
    }

    /// Nothing listed as running is proof only from a record read whole, of an
    /// agent whose background work Hide can know: Codex's says nothing of a
    /// command that still runs, and one refused, read in part or passed over
    /// may hold a start.
    #[test]
    fn only_a_whole_record_of_an_agent_hide_knows_the_work_of_proves_nothing_runs() {
        let empty = |at| page(at, json!([]), false);
        let older = json!({"before": {"position": 1, "incarnation": "f"}});
        let skipped = |reason: &str| json!({"skipped": {reason: 1}});
        let old_call = json!({"sessionUpdate": "tool_call", "toolCallId": "t", "title": "Bash",
            "_meta": {"hide": {"at_ms": 90}}});
        let (claude, codex) = (AdapterId::CLAUDE, AdapterId::CODEX);
        for (case, adapter, pages, proven) in [
            ("read whole", claude, vec![empty(1)], true),
            ("starts unsaid", codex, vec![empty(1)], false),
            ("tools unchecked", AdapterId::GROK, vec![empty(1)], false),
            (
                "a start with no time",
                claude,
                vec![page(1, json!([start("b1", None)]), false)],
                false,
            ),
            (
                "running",
                claude,
                vec![page(1, json!([start("b1", Some(150))]), false)],
                false,
            ),
            (
                "ended",
                claude,
                vec![
                    page(1, json!([start("b1", Some(150))]), false),
                    page(2, json!([end("b1", Some(160))]), false),
                ],
                true,
            ),
            (
                "refused",
                claude,
                vec![empty(1), refused("thread_file_unreadable")],
                false,
            ),
            (
                "read again after a refusal",
                claude,
                vec![empty(1), refused("thread_cursor_stale"), empty(3)],
                true,
            ),
            (
                "the process's first records on an older page",
                claude,
                vec![but(empty(2), older.clone())],
                false,
            ),
            (
                "back to before the process",
                claude,
                vec![but(page(2, json!([old_call]), false), older)],
                true,
            ),
            (
                "a record too large to read",
                claude,
                vec![but(empty(1), skipped("line_capacity")), empty(2)],
                false,
            ),
            (
                "a call whose work is not followed",
                claude,
                vec![but(empty(1), skipped("background_start_unknown"))],
                false,
            ),
            (
                "words that are no conversation",
                claude,
                vec![but(empty(1), skipped("injected"))],
                true,
            ),
            (
                "not at its end",
                claude,
                std::iter::once(empty(1))
                    .chain((2..MAX_PAGES + 2).map(|at| page(at, json!([]), true)))
                    .collect(),
                false,
            ),
        ] {
            let mut record = Record::of(adapter, "s1", "/desk", Default::default()).unwrap();
            record.turn(1, 100);
            let pages = Pages::of(pages);
            while !pages.answers.lock().unwrap().is_empty() {
                record.read(&pages);
            }
            assert_eq!(record.nothing_runs(), proven, "{case}");
        }
    }

    /// An end belongs to the turn whose prompt went out last before the
    /// record wrote it; one written before the turns Desk follows, as a
    /// resumed session's newest page holds, is no turn's, and one with no
    /// time is the newest turn's only when read forward.
    #[test]
    fn each_end_belongs_to_the_turn_it_was_written_in() {
        let mut record = record();
        record.turn(7, 100);
        let first = record.marks(
            [call("toolu_old"), end("old", Some(90)), call("toolu_1")],
            false,
        );
        assert_eq!(first, []);
        record.turn(8, 200);
        let next = record.marks(
            [
                end("b1", Some(150)),
                call("toolu_2"),
                end("b2", Some(210)),
                end("b3", None),
            ],
            true,
        );
        let owned: Vec<(u64, &str)> = next
            .iter()
            .map(|mark| (mark.tag, mark.line["toolCallId"].as_str().unwrap()))
            .collect();
        assert_eq!(owned, [(7, "bg:b1"), (8, "bg:b2"), (8, "bg:b3")]);
        // A newest page read again after a replaced file takes no end it
        // cannot place in time.
        assert_eq!(record.marks([end("b4", None)], false), []);
    }

    /// Past [`TURNS`] the oldest turn goes: an end written in it is no
    /// turn's, since no reply it left is still remembered.
    #[test]
    fn an_end_of_a_turn_older_than_the_last_two_is_no_turn_s() {
        let mut record = record();
        record.turn(1, 100);
        record.turn(2, 200);
        record.turn(3, 300);
        let marks = record.marks([end("old", Some(150)), end("b2", Some(250))], true);
        let owned: Vec<(u64, &str)> = marks
            .iter()
            .map(|mark| (mark.tag, mark.line["toolCallId"].as_str().unwrap()))
            .collect();
        assert_eq!(owned, [(2, "bg:b2")]);
    }

    /// Asks that come while a read runs, one per call the running turn
    /// makes, fold into one pending read that keeps the newest [`TURNS`]
    /// turns with each one's first prompt time and the newest node; past it
    /// nothing grows.
    #[test]
    fn asks_behind_a_read_fold_into_the_newest_turns_and_never_grow() {
        let first = Arc::new(Pages::of([page(
            1,
            json!([end("in-flight", Some(150))]),
            false,
        )]));
        let (started, reading) = std::sync::mpsc::channel();
        let (resume, released) = std::sync::mpsc::channel();
        let blocked = Arc::new(BlockedPage {
            pages: first.clone(),
            started,
            released: Mutex::new(released),
        });
        let next = Arc::new(Pages::of([page(
            2,
            json!([
                end("old", Some(160)),
                end("previous", Some(210)),
                end("current", Some(310))
            ]),
            false,
        )]));
        let (orders, received) = std::sync::mpsc::channel();
        let follow = Follow::start(record(), orders, 1).unwrap();
        follow.read(7, 100, blocked);
        reading
            .recv_timeout(READ_TIMEOUT)
            .expect("first read started");
        for _ in 0..1_000 {
            follow.read(7, 100, first.clone());
        }
        follow.read(8, 200, first.clone());
        for _ in 0..1_000 {
            follow.read(8, 250, first.clone());
        }
        follow.read(9, 300, first.clone());
        follow.read(9, 350, next.clone());
        assert_eq!(pending(&follow.shared).turns, [(8, 200), (9, 300)]);
        drop(follow);
        resume.send(()).unwrap();

        for (expected_tag, expected_id) in
            [(7, "bg:in-flight"), (8, "bg:previous"), (9, "bg:current")]
        {
            let SeatOrder::Background { tag, line } =
                received.recv_timeout(READ_TIMEOUT).expect("record mark")
            else {
                panic!("the record worker only sends marks");
            };
            assert_eq!(
                (tag, line["toolCallId"].as_str()),
                (expected_tag, Some(expected_id))
            );
        }
        assert!(matches!(
            received.recv_timeout(READ_TIMEOUT),
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected)
        ));
        assert_eq!(first.reads(), [ThreadRead::Newest]);
        assert_eq!(
            next.reads().iter().map(position).collect::<Vec<_>>(),
            [Some(1)]
        );
    }

    /// Hold the first node response so every later request meets a busy reader.
    struct BlockedPage {
        pages: Arc<Pages>,
        started: Sender<()>,
        released: Mutex<std::sync::mpsc::Receiver<()>>,
    }

    impl NodeLink for BlockedPage {
        fn reader_features(&self) -> Option<&hide_node_link::sessions::ReaderFeatures> {
            self.pages.reader_features()
        }

        fn call(
            &self,
            call: Call,
            timeout: Duration,
        ) -> Result<hide_node_link::LinkAnswer, hide_node_link::LinkError> {
            self.started.send(()).unwrap();
            self.released.lock().unwrap().recv_timeout(timeout).unwrap();
            self.pages.call(call, timeout)
        }
    }

    /// The core's own node as the record read meets it: each read answers
    /// the next of `answers`, and every read is kept.
    struct Pages {
        answers: std::sync::Mutex<VecDeque<Result<Value, hide_node_link::LinkError>>>,
        reads: std::sync::Mutex<Vec<ThreadRead>>,
        accounts: std::sync::Mutex<Vec<hide_agent_adapter::AccountKey>>,
    }

    impl Pages {
        fn of(answers: impl IntoIterator<Item = Result<Value, hide_node_link::LinkError>>) -> Self {
            Self {
                answers: std::sync::Mutex::new(answers.into_iter().collect()),
                reads: std::sync::Mutex::default(),
                accounts: std::sync::Mutex::default(),
            }
        }

        fn reads(&self) -> Vec<ThreadRead> {
            std::mem::take(&mut *self.reads.lock().unwrap())
        }

        /// The account each read asked in.
        fn accounts(&self) -> Vec<hide_agent_adapter::AccountKey> {
            std::mem::take(&mut *self.accounts.lock().unwrap())
        }
    }

    impl NodeLink for Pages {
        fn reader_features(&self) -> Option<&hide_node_link::sessions::ReaderFeatures> {
            static READERS: std::sync::LazyLock<hide_node_link::sessions::ReaderFeatures> =
                std::sync::LazyLock::new(hide_node_link::sessions::ReaderFeatures::implemented);
            Some(&READERS)
        }

        fn call(
            &self,
            call: Call,
            _: Duration,
        ) -> Result<hide_node_link::LinkAnswer, hide_node_link::LinkError> {
            let Call::SessionThread { request } = call else {
                panic!("the record read asks only for the session's thread");
            };
            self.accounts.lock().unwrap().push(request.account.clone());
            self.reads.lock().unwrap().push(request.read);
            let answer = self
                .answers
                .lock()
                .unwrap()
                .pop_front()
                .expect("an answer for each read");
            answer.map(hide_node_link::LinkAnswer::Parsed)
        }
    }

    /// A page ending at `at`, with `updates`, saying whether more follow.
    fn page(at: usize, updates: Value, more: bool) -> Result<Value, hide_node_link::LinkError> {
        let cursor = |at: usize| json!({"position": at, "incarnation": "f"});
        Ok(
            json!({"updates": updates, "start": cursor(at.saturating_sub(1)), "before": null,
            "end": cursor(at), "more": more, "skipped": {}}),
        )
    }

    fn refused(message: &str) -> Result<Value, hide_node_link::LinkError> {
        Err(hide_node_link::LinkError::Refused(
            hide_node_link::HostError::new(hide_node_link::ErrorCode::NotFound, message),
        ))
    }

    /// Where a forward read began, `None` for the newest page.
    fn position(read: &ThreadRead) -> Option<u64> {
        match read {
            ThreadRead::From(cursor) => serde_json::to_value(cursor).ok()?["position"].as_u64(),
            _ => None,
        }
    }

    /// One read takes at most [`MAX_PAGES`] forward pages; the next goes on
    /// from where it stopped, so nothing is skipped or read twice.
    #[test]
    fn a_read_stops_after_its_page_cap_and_the_next_goes_on_from_there() {
        let mut record = record();
        record.turn(1, 100);
        let pages = Pages::of(std::iter::once(page(1, json!([]), false)).chain(
            (2..=MAX_PAGES + 2).map(|at| {
                page(
                    at,
                    json!([end(&format!("b{at}"), Some(150))]),
                    at <= MAX_PAGES + 1,
                )
            }),
        ));
        assert_eq!(record.read(&pages), []);
        assert_eq!(pages.reads(), [ThreadRead::Newest]);
        assert_eq!(record.read(&pages).len(), MAX_PAGES);
        let reads = pages.reads();
        assert_eq!(reads.len(), MAX_PAGES);
        assert_eq!(position(&reads[0]), Some(1));
        let next = record.read(&pages);
        assert_eq!(next[0].line["toolCallId"], format!("bg:b{}", MAX_PAGES + 2));
        assert_eq!(position(&pages.reads()[0]), Some(MAX_PAGES as u64 + 1));
    }

    /// A refused read keeps what its earlier pages found and draws nothing
    /// more: a refused first read is asked again from the newest page, and
    /// a refused forward read starts again from the newest page, where an
    /// end with a time still finds its turn and the turn's line takes it
    /// once (`TurnLines::background`).
    #[test]
    fn a_refused_read_keeps_what_it_found_and_starts_again_from_the_newest_page() {
        let mut record = record();
        record.turn(1, 100);
        let pages = Pages::of([
            refused("session_file_missing"),
            page(4, json!([]), false),
            page(5, json!([end("b1", Some(150))]), true),
            refused("thread_cursor_stale"),
            page(9, json!([end("b1", Some(150)), end("b2", None)]), false),
        ]);
        assert_eq!(record.read(&pages), []);
        assert_eq!(record.read(&pages), []);
        let found = record.read(&pages);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].line["toolCallId"], "bg:b1");
        let again = record.read(&pages);
        assert_eq!(again.len(), 1);
        assert_eq!(again[0].line["toolCallId"], "bg:b1");
        let reads = pages.reads();
        assert_eq!(
            reads.iter().map(position).collect::<Vec<_>>(),
            [None, None, Some(4), Some(5), None]
        );
    }

    /// A newest page read again after a refused cursor holds an end the
    /// last read already took: it lowers the unlisted count no second time,
    /// so the start past [`MAX_RUNNING`] whose end has not come still runs
    /// (verify round 3).
    #[test]
    fn verifier_cursor_recovery_does_not_end_a_different_unlisted_job() {
        let mut record = record();
        record.turn(7, 100);
        let starts: Vec<Value> = (0..=MAX_RUNNING as u64)
            .map(|at| start(&format!("b{at}"), Some(150 + at)))
            .collect();
        let ends: Vec<Value> = (1..MAX_RUNNING as u64)
            .map(|at| end(&format!("b{at}"), Some(6_000)))
            .collect();
        let pages = Pages::of([
            page(1, json!(starts), false),
            page(2, json!([end("b0", Some(5_000))]), false),
            refused("thread_cursor_stale"),
            page(3, json!([end("b0", Some(5_000))]), false),
            page(4, json!(ends), false),
        ]);
        for _ in 0..5 {
            record.read(&pages);
        }
        assert!(record.running().is_empty());
        assert_eq!(
            pages.reads().iter().map(position).collect::<Vec<_>>(),
            [None, Some(1), Some(2), None, Some(3)]
        );
        assert_eq!(
            record.unlisted().other,
            1,
            "b{MAX_RUNNING} started and has no end: b0's end read again must not take it off"
        );
        assert!(record.runs(), "the unlisted start still runs");
    }

    /// A start past [`MAX_RUNNING`] counts on whichever page first shows it,
    /// so running work never goes uncounted, while its end lowers the count
    /// only when read forward: on a newest page it may be one already taken.
    #[test]
    fn an_unlisted_start_counts_on_any_page_and_its_end_only_read_forward() {
        let mut record = record();
        record.turn(1, 100);
        let starts: Vec<Value> = (0..MAX_RUNNING as u64)
            .map(|at| start(&format!("b{at}"), Some(200 + at)))
            .collect();
        record.marks(starts, true);
        record.marks([start("past", Some(5_000))], false);
        assert_eq!(record.unlisted().other, 1);
        record.marks([end("past", Some(6_000))], false);
        assert_eq!(record.unlisted().other, 1);
        record.marks([end("past", Some(6_000))], true);
        assert!(record.unlisted().is_empty());
    }

    /// A page ending at `at` that says `choice` of the session's model and
    /// effort, its replies falling as `replied`, with the counts `skipped`.
    fn named(
        at: usize,
        choice: Value,
        replied: Value,
        skipped: Value,
    ) -> Result<Value, hide_node_link::LinkError> {
        let mut page = page(at, json!([]), false)?;
        page["choice"] = choice;
        page["replied"] = replied;
        page["skipped"] = skipped;
        Ok(page)
    }

    /// What the session ran with reaches the seat each time a read moves
    /// it, by the rule a pane's bar reads by: a name no reply has run with
    /// yet, then the reply that proves it read forward; a read that moves
    /// nothing tells nothing, and a read that fails forgets what was proven
    /// (with-hide/hide#3823).
    #[test]
    fn what_the_session_ran_with_reaches_the_seat_each_time_it_moves() {
        use hide_session::thread::Ran;
        let (reads, read) = std::sync::mpsc::channel();
        let node = Arc::new(Told {
            pages: Pages::of([
                named(1, json!({"model": "claude-opus-5-5"}), json!({}), json!({})),
                named(2, json!({}), json!({"model": {"before": true}}), json!({})),
                named(3, json!({}), json!({"model": {"before": true}}), json!({})),
                refused("thread_unreadable"),
            ]),
            reads,
        });
        let (orders, received) = std::sync::mpsc::channel();
        // No read but the ones asked for.
        let follow = Follow::start_every(record(), orders, 7, Duration::from_secs(3_600)).unwrap();
        for tag in 1..=4 {
            follow.read(tag, 100 * tag, node.clone());
            read.recv_timeout(READ_TIMEOUT).expect("a read");
        }
        drop(follow);
        let told: Vec<(u64, Option<Ran>)> = received
            .iter()
            .map(|order| match order {
                SeatOrder::Choice { grant, choice } => (grant, choice.get(Field::Model).cloned()),
                _ => panic!("the pages name no background work"),
            })
            .collect();
        let ran = |replied| {
            Some(Ran {
                name: "claude-opus-5-5".to_owned(),
                replied,
            })
        };
        // A read that fails knows nothing of now: the bar goes back to the
        // default until a read proves it again (review round 1, 2).
        assert_eq!(told, [(7, ran(false)), (7, ran(true)), (7, None)]);
    }

    /// A profile's session is written in its own account's folder: the
    /// record is asked for there, never in the default account (review
    /// round 1, 4).
    #[test]
    fn a_profile_s_record_is_read_in_its_own_account() {
        let account = hide_agent_adapter::AccountKey::Folder("/profiles/work/.claude".into());
        let mut record =
            Record::of(AdapterId::CLAUDE, "s1", "/desk", account.clone()).expect("read");
        let pages = Pages::of([page(1, json!([]), false)]);
        record.read(&pages);
        assert_eq!(pages.accounts(), [account]);
    }

    /// A field the agent's records should name and leave unread is logged
    /// once a record, by agent, field and reason, never a word of the
    /// session; the field stays unknown, which the bar shows as the default.
    #[test]
    fn a_field_the_records_leave_unread_is_logged_once_a_record() {
        let mut record = record();
        record.turn(1, 100);
        let pages = Pages::of([
            named(
                1,
                json!({}),
                json!({"model": {"lost": true}}),
                json!({"model_missing": 1}),
            ),
            named(
                2,
                json!({}),
                json!({"model": {"lost": true}}),
                json!({"model_missing": 1}),
            ),
        ]);
        let ((), logged) = crate::diagnostics::capture(|| {
            record.read(&pages);
            record.read(&pages);
        });
        let unread: Vec<_> = logged
            .iter()
            .filter(|event| event["kind"] == "desk.choice_unread")
            .map(|event| {
                (
                    event["component"].clone(),
                    event["agent"].clone(),
                    event["field"].clone(),
                    event["reason"].clone(),
                )
            })
            .collect();
        assert_eq!(
            unread,
            [(
                json!("desk"),
                json!("claude"),
                json!("model"),
                json!("name_missing")
            )]
        );
        assert_eq!(record.choice().get(Field::Model), None);
    }

    /// Every Desk agent whose thread Hide reads has its record read, Pi's
    /// too, whose record writes no background end but marks where it
    /// compacted.
    #[test]
    fn every_agent_whose_thread_hide_reads_is_read() {
        for adapter in [
            AdapterId::CLAUDE,
            AdapterId::CODEX,
            AdapterId::PI,
            AdapterId::OMP,
            AdapterId::ANTIGRAVITY,
            AdapterId::GROK,
        ] {
            assert!(
                Record::of(adapter, "s1", "/desk", Default::default()).is_some(),
                "{adapter:?}"
            );
        }
    }
}
