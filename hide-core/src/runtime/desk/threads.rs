//! Hide Bot's threads in the runtime (ADR 0066, PRD hide-bot-threads D-02,
//! D-09, D-11, D-16, D-18): every thread's line, the bodies held in memory,
//! the one place that decides what goes to an agent next
//! ([`Runtime::desk_dispatch`]), and the rules every row, count, list and
//! command reads a thread by. A line carries every input of those rules, so
//! none needs a body; a body is in memory while its thread has work, and is
//! read off the lock when an event names a thread whose body is not.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use serde_json::json;

use super::super::Runtime;
use crate::desk::thread_store::{
    MAX_THREADS, ThreadBody, ThreadIndex, ThreadLine, ThreadStopped, ThreadStore, ThreadsMigrated,
    ThreadsRestored,
};
use crate::model::{
    DESK_LIVE_ROWS, DESK_THREAD_ROWS, DeskAgentState, DeskHostState, DeskJobActivity, DeskJobState,
    DeskThreadAsk, DeskThreadAskKind, DeskThreadBlocked, DeskThreadCounts, DeskThreadPreview,
    DeskThreadRow, DeskThreadState, DeskThreadsSection,
};

/// The characters of a thread's title (D-05, D-14).
pub(super) const TITLE_CHARS: usize = 120;

/// New posts that may wait for a seat; the next is refused
/// `desk_posts_full` and stays in the box (B23).
pub(super) const POSTS_WAITING_MAX: usize = 8;

/// Every thread, by number, oldest first.
pub(super) struct Threads {
    store: Option<ThreadStore>,
    next_number: u64,
    migrated: Option<ThreadsMigrated>,
    lines: BTreeMap<u64, ThreadLine>,
    bodies: BTreeMap<u64, ThreadBody>,
    /// Why the folder could not be read, which refuses every post: the
    /// files stay for the build that can read them.
    unreadable: Option<String>,
    /// Moves on every change of a thread, so a window holding it reads it
    /// again; in memory only, as a window reads everything again after a
    /// restart.
    revs: HashMap<u64, u64>,
    next_rev: u64,
    /// Moves when the sweep deletes threads.
    sweep_rev: u64,
}

impl Default for Threads {
    fn default() -> Self {
        Self {
            store: None,
            next_number: 1,
            migrated: None,
            lines: BTreeMap::new(),
            bodies: BTreeMap::new(),
            unreadable: None,
            revs: HashMap::new(),
            next_rev: 0,
            sweep_rev: 0,
        }
    }
}

impl Threads {
    pub(super) fn install(&mut self, store: ThreadStore, restored: ThreadsRestored) {
        let ThreadsRestored {
            index,
            bodies,
            unreadable,
        } = restored;
        self.store = Some(store);
        self.next_number = index.next_number;
        self.migrated = index.migrated;
        self.lines = index
            .lines
            .into_iter()
            .map(|line| (line.number, line))
            .collect();
        self.bodies = bodies;
        self.unreadable = unreadable;
    }

    pub(super) fn unreadable(&self) -> bool {
        self.unreadable.is_some()
    }

    pub(super) fn line(&self, number: u64) -> Option<&ThreadLine> {
        self.lines.get(&number)
    }

    pub(super) fn line_mut(&mut self, number: u64) -> Option<&mut ThreadLine> {
        self.lines.get_mut(&number)
    }

    pub(super) fn lines(&self) -> impl DoubleEndedIterator<Item = &ThreadLine> {
        self.lines.values()
    }

    pub(super) fn body(&self, number: u64) -> Option<&ThreadBody> {
        self.bodies.get(&number)
    }

    pub(super) fn body_mut(&mut self, number: u64) -> Option<&mut ThreadBody> {
        self.bodies.get_mut(&number)
    }

    /// Both halves of a loaded thread.
    pub(super) fn parts_mut(&mut self, number: u64) -> Option<(&mut ThreadLine, &mut ThreadBody)> {
        Some((self.lines.get_mut(&number)?, self.bodies.get_mut(&number)?))
    }

    pub(super) fn bodies(&self) -> impl Iterator<Item = &ThreadBody> {
        self.bodies.values()
    }

    pub(super) fn bodies_mut(&mut self) -> impl Iterator<Item = &mut ThreadBody> {
        self.bodies.values_mut()
    }

    pub(super) fn newest(&self) -> Option<u64> {
        self.lines.keys().next_back().copied()
    }

    pub(super) fn rev(&self, number: u64) -> u64 {
        self.revs.get(&number).copied().unwrap_or(0)
    }

    pub(super) fn sweep_rev(&self) -> u64 {
        self.sweep_rev
    }

    /// The folder a body is read from off the lock; none before the store
    /// is installed.
    pub(super) fn dir(&self) -> Option<std::path::PathBuf> {
        self.store.as_ref().map(|store| store.dir().to_owned())
    }

    /// A new thread from its line and body, numbered here: the number only
    /// grows (D-17).
    pub(super) fn create(&mut self, mut line: ThreadLine, mut body: ThreadBody) -> u64 {
        let number = self.next_number;
        self.next_number += 1;
        line.number = number;
        body.number = number;
        self.lines.insert(number, line);
        self.bodies.insert(number, body);
        crate::diagnostic!(json!({
            "component": "desk",
            "kind": "desk.thread_created",
            "thread": number,
        }));
        self.changed(number);
        number
    }

    /// A body read off the lock joins the threads, unless one is already
    /// loaded or its thread is gone.
    pub(super) fn install_body(&mut self, body: ThreadBody) {
        if self.lines.contains_key(&body.number) {
            self.bodies.entry(body.number).or_insert(body);
        }
    }

    /// Thread `number` changed: its line reads its body again, its `rev`
    /// moves, and both are saved, the body before the index.
    pub(super) fn changed(&mut self, number: u64) {
        let Some(line) = self.lines.get_mut(&number) else {
            return;
        };
        if let Some(body) = self.bodies.get(&number) {
            line.summarize(body);
            if let Some(store) = &self.store {
                store.save_body(body.clone());
            }
        }
        self.next_rev += 1;
        self.revs.insert(number, self.next_rev);
        self.save_index();
    }

    /// Only a line moved (`seen`, the seat line): the index is saved.
    pub(super) fn line_changed(&mut self, number: u64) {
        self.next_rev += 1;
        self.revs.insert(number, self.next_rev);
        self.save_index();
    }

    fn save_index(&self) {
        if let Some(store) = &self.store {
            store.save_index(ThreadIndex {
                next_number: self.next_number,
                migrated: self.migrated.clone(),
                lines: self.lines.values().cloned().collect(),
            });
        }
    }

    /// Thread `number` leaves: its index line first, then its file.
    pub(super) fn remove(&mut self, number: u64) -> Option<ThreadBody> {
        self.lines.remove(&number)?;
        self.revs.remove(&number);
        let body = self.bodies.remove(&number);
        self.save_index();
        if let Some(store) = &self.store {
            store.remove_body(number);
        }
        body
    }

    /// Lets go of the bodies `keep` does not hold, once each is on disk, so
    /// a read never meets a stale or missing file.
    pub(super) fn evict(&mut self, keep: impl Fn(u64) -> bool) {
        let store = self.store.as_ref();
        self.bodies.retain(|number, _| {
            keep(*number) || store.is_some_and(|store| store.body_pending(*number))
        });
    }

    /// Past [`MAX_THREADS`], the oldest threads without work leave, the
    /// index line first and then the file; with none to let go the index
    /// grows past it and says so.
    pub(super) fn sweep(&mut self, works: impl Fn(&ThreadLine) -> bool) -> bool {
        let over = self.lines.len().saturating_sub(MAX_THREADS);
        if over == 0 {
            return false;
        }
        let gone: Vec<u64> = self
            .lines
            .values()
            .filter(|line| !works(line))
            .take(over)
            .map(|line| line.number)
            .collect();
        if gone.len() < over {
            crate::diagnostic!(json!({
                "component": "desk",
                "kind": "desk.threads_over_cap",
                "threads": self.lines.len(),
            }));
        }
        if gone.is_empty() {
            return false;
        }
        for number in &gone {
            self.lines.remove(number);
            self.bodies.remove(number);
            self.revs.remove(number);
        }
        self.save_index();
        if let Some(store) = &self.store {
            for number in &gone {
                store.remove_body(*number);
            }
        }
        crate::diagnostic!(json!({
            "component": "desk",
            "kind": "desk.thread_swept",
            "threads": gone,
        }));
        self.sweep_rev += 1;
        true
    }
}

/// A thread's title (D-05, D-14): the first line of its first post with no
/// control characters, cut at [`TITLE_CHARS`].
/// The name of thread `thread`'s ask on `item` (`DeskThreadAsk::id`).
fn ask_id(thread: u64, item: u64) -> String {
    format!("desk:{thread}:{item}")
}

pub(super) fn thread_title(line: &ThreadLine) -> String {
    line.text
        .lines()
        .map(str::trim)
        .find(|text| !text.is_empty())
        .unwrap_or_default()
        .chars()
        .filter(|character| !character.is_control())
        .take(TITLE_CHARS)
        .collect()
}

/// What the runtime knows of a thread besides its line, read once per
/// compose.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Facts {
    /// It sits in a seat, busy or quiet.
    pub(super) seated: bool,
    /// Its seat runs a turn, or starts one.
    pub(super) turn: bool,
    /// A card in its seat waits for the operator.
    pub(super) approval: bool,
    /// Its seat holds a refusal still to tell, or a session not yet told.
    pub(super) owed: bool,
    /// A session it started asks the operator.
    pub(super) spawned_asking: bool,
    /// A session it started holds a place.
    pub(super) spawned_working: bool,
    /// Its place in the seat line, from 1.
    pub(super) wait: Option<u32>,
}

/// Whether a thread has work (D-18): the one predicate the sweep, a body in
/// memory and a live row read.
pub(super) fn has_work(line: &ThreadLine, facts: &Facts) -> bool {
    facts.seated
        || facts.turn
        || facts.approval
        || facts.owed
        || facts.spawned_asking
        || facts.spawned_working
        || line.line_since_ms.is_some()
        || line.queued > 0
        || line.stopped.is_some()
}

/// A thread's state (D-11), first that holds: asking, thinking, waiting,
/// stopped, working, done.
pub(super) fn desk_thread_state(line: &ThreadLine, facts: &Facts) -> DeskThreadState {
    if facts.approval || facts.spawned_asking || line.verdict.is_some() {
        DeskThreadState::Asking
    } else if facts.turn {
        DeskThreadState::Thinking
    } else if line.line_since_ms.is_some() || (line.queued > 0 && !line.paused) {
        DeskThreadState::Waiting
    } else if line.stopped.is_some() || line.paused {
        DeskThreadState::Stopped
    } else if facts.spawned_working {
        DeskThreadState::Working
    } else {
        DeskThreadState::Done
    }
}

/// The head's counts: asking, and thinking, waiting and working together.
pub(super) fn desk_thread_counts(
    states: impl Iterator<Item = DeskThreadState>,
) -> DeskThreadCounts {
    let mut counts = DeskThreadCounts::default();
    for state in states {
        match state {
            DeskThreadState::Asking => counts.asking += 1,
            DeskThreadState::Thinking | DeskThreadState::Waiting | DeskThreadState::Working => {
                counts.active += 1;
            }
            DeskThreadState::Stopped | DeskThreadState::Done => {}
        }
    }
    counts
}

impl Runtime {
    /// The facts of every thread the runtime holds something of: its seat,
    /// its seat line place, and the sessions it started as their cards say.
    pub(super) fn desk_all_thread_facts(&self) -> BTreeMap<u64, Facts> {
        let mut facts: BTreeMap<u64, Facts> = BTreeMap::new();
        for (_, seat) in self.desk.seats.iter() {
            let Some(thread) = seat.thread else {
                continue;
            };
            let entry = facts.entry(thread).or_default();
            entry.seated = true;
            entry.turn |= seat.turn.is_some() || seat.host.state == Some(DeskHostState::Starting);
            entry.approval |= !seat.approvals.is_empty();
            entry.owed |= seat.refusal.is_some() || seat.untold.is_some();
        }
        for (place, number) in self.desk_seat_line().into_iter().enumerate() {
            facts.entry(number).or_default().wait = u32::try_from(place + 1).ok();
        }
        let spawned: Vec<(u64, &str)> = self
            .desk
            .threads
            .lines()
            .flat_map(|line| {
                line.spawned
                    .iter()
                    .map(move |spawned| (line.number, spawned.intent.as_str()))
            })
            .collect();
        if !spawned.is_empty() {
            let index = self.desk_card_index();
            let cards: HashMap<String, (bool, bool)> = self
                .desk_cards(&index)
                .into_iter()
                .map(|card| {
                    let asking = card.state == DeskJobState::Open
                        && card.activity == Some(DeskJobActivity::Asking);
                    (card.id.clone(), (asking, card.holds_place()))
                })
                .collect();
            for (number, intent) in spawned {
                if let Some((asking, working)) = cards.get(intent) {
                    let entry = facts.entry(number).or_default();
                    entry.spawned_asking |= asking;
                    entry.spawned_working |= working;
                }
            }
        }
        facts
    }

    /// The threads waiting for a seat, in the order they take one: by when
    /// each began to wait, then by number, so the line holds through a
    /// restart (D-09).
    pub(super) fn desk_seat_line(&self) -> Vec<u64> {
        let mut line: Vec<(u64, u64)> = self
            .desk
            .threads
            .lines()
            .filter_map(|line| Some((line.line_since_ms?, line.number)))
            .collect();
        line.sort_unstable();
        line.into_iter().map(|(_, number)| number).collect()
    }

    /// Why thread `line`'s agent cannot take a message now, if it cannot.
    fn desk_thread_blocked(&self, line: &ThreadLine) -> Option<DeskThreadBlocked> {
        let agent = line.agent?;
        match self.desk_agent_state(agent) {
            DeskAgentState::Off => Some(DeskThreadBlocked::AgentOff),
            DeskAgentState::CliMissing => Some(DeskThreadBlocked::NotInstalled),
            DeskAgentState::NodeMissing => Some(DeskThreadBlocked::NodeMissing),
            DeskAgentState::InstallFailed => Some(DeskThreadBlocked::InstallFailed),
            DeskAgentState::Ready if self.desk.sign_in_refused.contains(&agent) => {
                Some(DeskThreadBlocked::SignedOut)
            }
            DeskAgentState::Ready | DeskAgentState::Checking | DeskAgentState::Preparing => None,
        }
    }

    /// The facts of thread `thread` alone.
    pub(super) fn desk_thread_facts_of(&self, thread: u64) -> Facts {
        self.desk_all_thread_facts()
            .get(&thread)
            .copied()
            .unwrap_or_default()
    }

    pub(super) fn desk_thread_row_of(&self, line: &ThreadLine, facts: &Facts) -> DeskThreadRow {
        let state = desk_thread_state(line, facts);
        DeskThreadRow {
            number: line.number,
            opener: line.opener,
            at_unix_ms: line.at_ms,
            last_at_unix_ms: line.last_at_ms,
            agent: line.agent,
            title: thread_title(line),
            text: line.text.clone(),
            text_cut: line.text_cut,
            files: line.files,
            preview: line.preview.clone(),
            replies: line.replies,
            sessions: u32::try_from(line.spawned.len()).unwrap_or(u32::MAX),
            state,
            wait: (state == DeskThreadState::Waiting)
                .then_some(facts.wait)
                .flatten(),
            unread: line.unread(),
            blocked: self.desk_thread_blocked(line),
            rev: self.desk.threads.rev(line.number),
        }
    }

    /// The `desk_threads` section, replaced only when it changed; bodies no
    /// thread holds work for are let go after it.
    pub(in crate::runtime) fn compose_desk_threads(&mut self) {
        if self.desk.worker.is_none() {
            return;
        }
        let facts = self.desk_all_thread_facts();
        let none = Facts::default();
        let fact = |number: u64| facts.get(&number).unwrap_or(&none);
        let threads = &self.desk.threads;
        let total = threads.lines.len();
        let newest = total.saturating_sub(DESK_THREAD_ROWS);
        let mut rows = Vec::new();
        let mut live = Vec::new();
        let mut states = Vec::with_capacity(total);
        let mut asks = Vec::new();
        for (at, line) in threads.lines().enumerate() {
            let facts = fact(line.number);
            let row = self.desk_thread_row_of(line, facts);
            states.push((line.number, row.state));
            if let Some(ask) = self.desk_thread_ask(line, facts) {
                asks.push(ask);
            }
            if at >= newest {
                rows.push(row);
            } else if has_work(line, facts) || row.unread || row.state == DeskThreadState::Asking {
                live.push((has_work(line, facts), row));
            }
        }
        // Past the cap, rows that only read unread or ask leave first,
        // oldest first; a row with work never leaves.
        let mut live_more = 0;
        while live.len() > DESK_LIVE_ROWS {
            match live.iter().position(|(works, _)| !works) {
                Some(at) => {
                    live.remove(at);
                    live_more += 1;
                }
                None => break,
            }
        }
        asks.sort_by_key(|ask| (ask.since_unix_ms, ask.thread));
        let counts = desk_thread_counts(states.iter().map(|(_, state)| *state));
        let pick = |wanted: &dyn Fn(DeskThreadState) -> bool| -> Vec<u64> {
            states
                .iter()
                .filter(|(_, state)| wanted(*state))
                .map(|(number, _)| *number)
                .collect()
        };
        let section = DeskThreadsSection {
            more: newest > 0,
            unread: rows
                .iter()
                .chain(live.iter().map(|(_, row)| row))
                .any(|row| row.unread),
            rows,
            live_rows: live.into_iter().map(|(_, row)| row).collect(),
            live_more,
            sweep_rev: threads.sweep_rev(),
            counts,
            asking: pick(&|state| state == DeskThreadState::Asking),
            active: pick(&|state| {
                matches!(
                    state,
                    DeskThreadState::Thinking | DeskThreadState::Waiting | DeskThreadState::Working
                )
            }),
            asks,
            unreadable: threads.unreadable(),
        };
        if self.snapshot.desk_threads.as_deref() != Some(&section) {
            self.snapshot.desk_threads = Some(Arc::new(section));
        }
        let keep = |number: u64| {
            self.desk
                .threads
                .line(number)
                .is_some_and(|line| has_work(line, fact(number)))
                || self.desk_transition_keeps(number)
        };
        let kept: Vec<u64> = self
            .desk
            .threads
            .bodies()
            .map(|body| body.number)
            .filter(|number| keep(*number))
            .collect();
        self.desk.threads.evict(|number| kept.contains(&number));
    }

    /// The newest threads but `thread`, which a new session of it is told
    /// of (D-04): each one's state, title and last reply's line, cut by the
    /// guide.
    pub(super) fn desk_recent_threads(&self, thread: u64) -> hide_desk::Recent {
        let facts = self.desk_all_thread_facts();
        let none = Facts::default();
        let others: Vec<&ThreadLine> = self
            .desk
            .threads
            .lines()
            .filter(|line| line.number != thread)
            .collect();
        let threads = others
            .iter()
            .rev()
            .take(hide_desk::RECENT_THREADS)
            .map(|line| {
                let state = desk_thread_state(line, facts.get(&line.number).unwrap_or(&none));
                hide_desk::RecentThread {
                    number: line.number,
                    state: serde_json::to_value(state)
                        .ok()
                        .and_then(|state| state.as_str().map(str::to_owned))
                        .unwrap_or_default(),
                    title: thread_title(line),
                    result: line.preview.as_ref().map(|preview| match preview {
                        DeskThreadPreview::Text { text } => text.clone(),
                        DeskThreadPreview::Job { .. } => "started a session".to_owned(),
                        DeskThreadPreview::Handed { name, line } => format!("{name}: {line}"),
                    }),
                }
            })
            .collect();
        hide_desk::Recent {
            threads,
            more: others.len() > hide_desk::RECENT_THREADS,
        }
    }

    /// The Hide Bot threads that ask, each its own Needs You line on this
    /// machine's scope (D-29, B54); none while Hide Bot is off.
    pub(in crate::runtime) fn publish_desk_asks(&mut self) -> bool {
        let asks: Vec<u64> = self
            .snapshot
            .desk_threads
            .as_deref()
            .filter(|_| self.desk.stored.settings.enabled)
            .map(|section| section.asks.iter().map(|ask| ask.thread).collect())
            .unwrap_or_default();
        let mut by_device = std::collections::BTreeMap::new();
        if !asks.is_empty() {
            by_device.insert(self.node.as_str().to_owned(), asks);
        }
        self.agent_scope_cache.note_desk_asks(by_device) && self.refresh_agent_scopes()
    }

    /// The Needs You row thread `line` puts up (D-29): a card that waits,
    /// else a reply Hide AI read as a question while the operator has not
    /// read it.
    fn desk_thread_ask(&self, line: &ThreadLine, facts: &Facts) -> Option<DeskThreadAsk> {
        let title = thread_title(line);
        if facts.approval {
            let seat = self.desk.seats.of(line.number)?;
            let approval = self.desk.seats.get(seat)?.approvals.first()?;
            return Some(DeskThreadAsk {
                id: ask_id(line.number, approval.item),
                thread: line.number,
                title,
                since_unix_ms: approval.since_ms,
                ask: DeskThreadAskKind::Approval {
                    card: approval.card,
                },
            });
        }
        let verdict = line.verdict.as_ref()?;
        if line.seen >= verdict.reply {
            return None;
        }
        Some(DeskThreadAsk {
            id: ask_id(line.number, verdict.reply),
            thread: line.number,
            title,
            since_unix_ms: line.last_at_ms,
            ask: DeskThreadAskKind::Question {
                line: verdict.line.clone(),
            },
        })
    }

    /// The one place that decides what goes to an agent next, read after
    /// every event and every report (D-09): for each thread, oldest in the
    /// seat line first, the first of its waiting messages goes once nothing
    /// stands before it (no turn or refusal in its seat, its line not
    /// stopped, its agent ready, Hide Bot on). A thread in a seat starts it
    /// there; one without takes a free or quiet seat, or stands in the seat
    /// line until one is.
    pub(super) fn desk_dispatch(&mut self) -> bool {
        if !self.desk.stored.settings.enabled || self.desk.worker.is_none() {
            return false;
        }
        let mut wanting: Vec<(u64, u64)> = self
            .desk
            .threads
            .lines()
            .filter(|line| line.queued > 0 && !line.paused && !held(line))
            .filter(|line| self.desk.threads.body(line.number).is_some())
            .filter(|line| {
                line.agent
                    .is_some_and(|agent| self.desk_agent_state(agent) == DeskAgentState::Ready)
            })
            .map(|line| (line.line_since_ms.unwrap_or(u64::MAX), line.number))
            .collect();
        wanting.sort_unstable();
        let mut changed = false;
        for (_, number) in wanting {
            let seat = match self.desk.seats.of(number) {
                Some(seat) => seat,
                None => {
                    let threads = &self.desk.threads;
                    let keeps = |thread: u64| {
                        threads
                            .line(thread)
                            .is_some_and(|line| line.queued > 0 && !line.paused && !held(line))
                    };
                    match self.desk.seats.free(keeps) {
                        Some(seat) => {
                            self.desk_seat_take(seat, number);
                            seat
                        }
                        None => {
                            changed |= self.desk_stand_in_line(number);
                            continue;
                        }
                    }
                }
            };
            changed |= self.desk_start_queued_head(seat, number);
        }
        changed
    }

    /// Thread `number` waits for a seat from now, if it did not already.
    fn desk_stand_in_line(&mut self, number: u64) -> bool {
        let Some(line) = self.desk.threads.line_mut(number) else {
            return false;
        };
        if line.line_since_ms.is_some() {
            return false;
        }
        line.line_since_ms = Some(crate::links::now_ms());
        crate::diagnostic!(json!({
            "component": "desk",
            "kind": "desk.seat_wait",
            "thread": number,
        }));
        self.desk.threads.line_changed(number);
        true
    }

    /// Seat `seat` takes thread `number`: the thread it held, if any, gives
    /// it up, and the thread leaves the seat line. Its process ends when
    /// the next message goes to another thread (`worker.rs`, D-08).
    fn desk_seat_take(&mut self, seat: usize, number: u64) {
        let Some(taken) = self.desk.seats.get_mut(seat) else {
            return;
        };
        let before = taken.thread.replace(number);
        taken.untold = None;
        if let Some(before) = before.filter(|before| *before != number) {
            crate::diagnostic!(json!({
                "component": "desk",
                "kind": "desk.seat_closed",
                "seat": seat,
                "thread": before,
                "reason": "idle_taken",
            }));
            self.desk.threads.line_changed(before);
        }
        crate::diagnostic!(json!({
            "component": "desk",
            "kind": "desk.seat_started",
            "seat": seat,
            "thread": number,
        }));
        if let Some(line) = self.desk.threads.line_mut(number)
            && line.line_since_ms.take().is_some()
        {
            self.desk.threads.line_changed(number);
        }
    }

    /// The first waiting message of thread `number` goes in seat `seat`, if
    /// the seat is not busy and its process did not stop.
    fn desk_start_queued_head(&mut self, seat: usize, number: u64) -> bool {
        let Some(held) = self.desk.seats.get(seat) else {
            return false;
        };
        if held.busy() || held.host.state == Some(DeskHostState::Stopped) {
            return false;
        }
        let Some((line, body)) = self.desk.threads.parts_mut(number) else {
            return false;
        };
        let Some(agent) = line.agent else {
            return false;
        };
        if body.queued.is_empty() {
            return false;
        }
        let message = body.queued.remove(0);
        self.desk_start_turn(seat, number, agent, Some(message), None);
        true
    }

    /// The items of the threads in memory, newest thread first and each
    /// newest item first: the lines whose chips and letters are followed
    /// (D-28).
    pub(super) fn desk_newest_items(&self) -> impl Iterator<Item = &crate::model::DeskItem> {
        self.desk
            .threads
            .bodies
            .values()
            .rev()
            .flat_map(|body| body.conversation.items.iter().rev())
    }

    /// Past the cap of threads, the oldest without work leave (D-18).
    pub(super) fn desk_threads_sweep(&mut self) {
        let facts = self.desk_all_thread_facts();
        let none = Facts::default();
        self.desk
            .threads
            .sweep(|line| has_work(line, facts.get(&line.number).unwrap_or(&none)));
    }

    /// The `@` menu's threads (D-14): the newest
    /// [`crate::model::DESK_MENTION_THREADS`], newest first, each with its
    /// title and state.
    pub(super) fn desk_mention_threads(&self) -> Vec<crate::model::DeskMentionThread> {
        let facts = self.desk_all_thread_facts();
        let none = Facts::default();
        self.desk
            .threads
            .lines()
            .rev()
            .take(crate::model::DESK_MENTION_THREADS)
            .map(|line| crate::model::DeskMentionThread {
                number: line.number,
                title: thread_title(line),
                state: desk_thread_state(line, facts.get(&line.number).unwrap_or(&none)),
            })
            .collect()
    }

    /// The thread a command of Hide Bot's acts for: the thread in the
    /// caller's seat. This build has one seat and no grant yet (node
    /// `seats`), so it is that seat's thread.
    pub(in crate::runtime) fn desk_caller_thread(&self, _grant: Option<u64>) -> Option<u64> {
        self.desk.seats.iter().find_map(|(_, seat)| seat.thread)
    }
}

/// Whether a thread's waiting messages are held until the operator acts:
/// its process stopped under it or its agent refused it for the sign-in
/// (`다시 시작`, a send to it or a session that opens answers that).
pub(super) fn held(line: &ThreadLine) -> bool {
    matches!(
        line.stopped,
        Some(ThreadStopped::Process | ThreadStopped::SignIn)
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::desk::AdapterId;

    fn line(number: u64) -> ThreadLine {
        ThreadLine {
            number,
            opener: Default::default(),
            at_ms: 0,
            last_at_ms: 0,
            agent: Some(AdapterId::CLAUDE),
            model: None,
            effort: None,
            session: None,
            text: "  \n첫 줄\u{7}이에요\n둘째 줄".into(),
            text_cut: false,
            files: 0,
            preview: None,
            replies: 0,
            spawned: Vec::new(),
            last_reply: None,
            seen: 0,
            verdict: None,
            line_since_ms: None,
            queued: 0,
            paused: false,
            stopped: None,
        }
    }

    #[test]
    fn a_title_is_the_first_line_with_words_without_control_characters() {
        assert_eq!(thread_title(&line(1)), "첫 줄이에요");
        let mut long = line(1);
        long.text = "가".repeat(TITLE_CHARS + 5);
        assert_eq!(thread_title(&long).chars().count(), TITLE_CHARS);
    }

    #[test]
    fn a_state_is_the_first_that_holds_and_the_counts_follow_it() {
        let quiet = Facts::default();
        let mut thread = line(1);
        assert_eq!(desk_thread_state(&thread, &quiet), DeskThreadState::Done);
        let working = Facts {
            spawned_working: true,
            ..quiet
        };
        assert_eq!(
            desk_thread_state(&thread, &working),
            DeskThreadState::Working
        );
        thread.stopped = Some(ThreadStopped::Failed);
        assert_eq!(
            desk_thread_state(&thread, &working),
            DeskThreadState::Stopped
        );
        thread.queued = 2;
        assert_eq!(
            desk_thread_state(&thread, &working),
            DeskThreadState::Waiting
        );
        thread.paused = true;
        assert_eq!(
            desk_thread_state(&thread, &working),
            DeskThreadState::Stopped
        );
        thread.line_since_ms = Some(5);
        assert_eq!(
            desk_thread_state(&thread, &working),
            DeskThreadState::Waiting
        );
        let turn = Facts {
            turn: true,
            ..working
        };
        assert_eq!(desk_thread_state(&thread, &turn), DeskThreadState::Thinking);
        thread.verdict = Some(crate::desk::thread_store::ThreadVerdict {
            reply: 3,
            line: "어느 쪽으로 할까요?".into(),
        });
        assert_eq!(desk_thread_state(&thread, &turn), DeskThreadState::Asking);

        let counts = desk_thread_counts(
            [
                DeskThreadState::Asking,
                DeskThreadState::Thinking,
                DeskThreadState::Waiting,
                DeskThreadState::Working,
                DeskThreadState::Stopped,
                DeskThreadState::Done,
            ]
            .into_iter(),
        );
        assert_eq!((counts.asking, counts.active), (1, 3));
    }

    /// D-29, B38: a session the thread started that asks makes the thread
    /// ask, and reaches Needs You on its own row, never on a second one.
    #[test]
    fn a_session_s_question_asks_on_the_thread_but_is_no_second_needs_you_line() {
        let runtime = crate::runtime::tests::runtime();
        let facts = Facts {
            spawned_asking: true,
            ..Facts::default()
        };
        let line = line(3);
        assert_eq!(desk_thread_state(&line, &facts), DeskThreadState::Asking);
        assert_eq!(runtime.desk_thread_ask(&line, &facts), None);
    }

    #[test]
    fn a_thread_has_work_while_anything_of_its_own_waits_or_runs() {
        let quiet = Facts::default();
        let mut thread = line(1);
        assert!(!has_work(&thread, &quiet));
        thread.verdict = Some(crate::desk::thread_store::ThreadVerdict {
            reply: 3,
            line: "물음".into(),
        });
        assert!(!has_work(&thread, &quiet), "a question alone keeps no body");
        for facts in [
            Facts {
                seated: true,
                ..quiet
            },
            Facts {
                owed: true,
                ..quiet
            },
            Facts {
                spawned_working: true,
                ..quiet
            },
        ] {
            assert!(has_work(&thread, &facts));
        }
        thread.stopped = Some(ThreadStopped::SignIn);
        assert!(has_work(&thread, &quiet));
        assert!(held(&thread));
    }
}
