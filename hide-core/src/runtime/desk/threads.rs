//! Hide Bot's threads in the runtime (ADR 0066, PRD hide-bot-threads D-02,
//! D-09, D-11, D-16, D-18): every thread's line, the bodies held in memory,
//! the one place that decides what goes to an agent next
//! ([`Runtime::desk_dispatch`]), and the rules every row, count, list and
//! command reads a thread by. A line carries every input of those rules, so
//! none needs a body; a body is in memory while its thread has work, and is
//! read off the lock when an event names a thread whose body is not.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use hide_desk::context::Usage;
use hide_session::thread::{Field, Ran, SessionChoice};
use serde_json::json;

use super::super::Runtime;
use super::jobs::CardIndex;
use super::parent::{Fold, Read};
use super::seat::SeatOrder;
use super::seats::{Close, Seat};
use super::worker::Order;
use crate::agent_state::{RowMark, StopVerdict, StoppedTurn};
use crate::delivery::Actor;
use crate::desk::NamedSession;
use crate::desk::thread_store::{
    MAX_THREAD_PROJECTS, MAX_THREADS, Recorded, ThreadBody, ThreadIndex, ThreadLine, ThreadProject,
    ThreadSpawned, ThreadStore, ThreadsMigrated, ThreadsRestored,
};
use crate::model::{
    DESK_LIVE_ROWS, DESK_THREAD_ROWS, DeskAgentState, DeskAskKind, DeskGlanceFile, DeskHostState,
    DeskJobActivity, DeskJobSnapshot, DeskJobState, DeskThreadAsk, DeskThreadAskKind,
    DeskThreadBlocked, DeskThreadChildSession, DeskThreadChildWork, DeskThreadCounts,
    DeskThreadMade, DeskThreadPreview, DeskThreadProject, DeskThreadRow, DeskThreadState,
    DeskThreadsSection, SidebarAgentSnapshot,
};

/// New posts that may wait for a seat; the next is refused
/// `desk_posts_full` and stays in the box (B23).
pub(super) const POSTS_WAITING_MAX: usize = 8;
/// Across all bots, leave half the line for direct posts and automations.
const BOT_POSTS_WAITING_MAX: usize = POSTS_WAITING_MAX / 2;

/// What Hide lists of the projects threads record, as the catalog said at
/// its last move ([`Runtime::desk_projects_moved`]): the one judge of
/// whether a recorded project is gone, which a record at its cap, a thread
/// row, 개요 and a bot's start folder all read, and of the name a screen
/// gives it (review round 1, O1; round 3, 3 and 4).
#[derive(Default)]
pub(super) struct GoneProjects {
    /// The catalog's projects, this machine's and each connected device's,
    /// by id with the name it lists each under.
    listed: HashMap<String, String>,
}

impl GoneProjects {
    /// Whether project `id` is one of this machine's the catalog no longer
    /// lists; a device's (`remote:<device>:project:…`, see
    /// `node_migration`) never is, since its list is away while the device is.
    pub(super) fn holds(&self, id: &str) -> bool {
        !crate::address::is_device_scoped(id) && !self.listed.contains_key(id)
    }

    /// A project recorded under `recorded` as a screen names it: the
    /// catalog's name while Hide lists it, and whether it is gone.
    pub(super) fn named(&self, id: &str, recorded: &str) -> DeskThreadProject {
        DeskThreadProject {
            id: id.to_owned(),
            label: self
                .listed
                .get(id)
                .map_or(recorded, String::as_str)
                .to_owned(),
            gone: self.holds(id),
        }
    }

    /// Whether `catalog` lists the same projects under the same names; read
    /// before anything is built, so a publish that moved no project builds
    /// nothing.
    fn lists<'a>(
        &self,
        catalog: impl Iterator<Item = &'a crate::model::WorkspaceSnapshot>,
    ) -> bool {
        let mut count = 0;
        for workspace in catalog {
            if self.listed.get(&workspace.id) != Some(&workspace.label) {
                return false;
            }
            count += 1;
        }
        count == self.listed.len()
    }
}

/// Every thread, by number, oldest first.
pub(super) struct Threads {
    store: Option<ThreadStore>,
    next_number: u64,
    migrated: Option<ThreadsMigrated>,
    lines: BTreeMap<u64, ThreadLine>,
    bodies: BTreeMap<u64, ThreadBody>,
    /// The one owner-thread call reading this body or its older parts
    /// outside the lock. Reports can still change or delete the thread.
    pub(super) reading: Option<u64>,
    /// The finds over many threads that still read outside the lock
    /// (`thread_call/moved.rs`).
    pub(super) finds: super::thread_call::Finds,
    /// Why the folder could not be read, which refuses every post: the
    /// files stay for the build that can read them.
    unreadable: Option<String>,
    /// Moves on every change of a thread, so a window holding it reads it
    /// again; in memory only, as a window reads everything again after a
    /// restart.
    revs: HashMap<u64, u64>,
    next_rev: u64,
    /// A result captured early by a follow-up keeps the same gathering
    /// deadline. Only the delay is volatile, never the letter.
    pub(super) settling: HashMap<u64, u64>,
    pub(super) results_due: HashMap<u64, u64>,
    pub(super) told_state: HashMap<u64, (DeskThreadState, Option<u64>)>,
    /// Moves when the sweep deletes threads.
    sweep_rev: u64,
    /// What the sessions each thread started do, as the last pass of
    /// Desk's cards read them; in memory only, and only threads whose
    /// sessions ask, hold a place or were cancelled.
    spawned: BTreeMap<u64, SpawnedFacts>,
    /// What the sessions each thread started made (`made.rs`), as the last
    /// pass of Desk's cards read it; in memory only, and only threads whose
    /// sessions or bot made something.
    made: BTreeMap<u64, DeskThreadMade>,
    /// What each thread's missions and sessions do now (`child_work`), as
    /// the last pass of Desk's cards read it; in memory only, and only
    /// threads with a mission open or a live session.
    child_work: BTreeMap<u64, ChildRead>,
    /// The missions each thread records that ask, by the mission and when
    /// it first asked (`Runtime::desk_thread_asking_missions`), as the last
    /// pass read them, so a mission that starts or stops asking composes
    /// the threads again; in memory only.
    mission_calls: Vec<(u64, String, u64)>,
    /// The threads an automation's run went on in as the last pass read
    /// them ([`Runtime::refresh_desk_runs`]).
    waking: HashSet<u64>,
    /// The automations stopped for a person as the section last drew them
    /// ([`Runtime::refresh_desk_runs`]).
    stopped_automations: Vec<(String, crate::model::DeskCheck)>,
    /// How full each thread's session context is, as its agent last told
    /// it; in memory only, so after a restart a thread shows none until its
    /// agent tells it again.
    context: HashMap<u64, Usage>,
    /// What each thread's session ran with, as the record of the process
    /// that speaks for it says (`record::Record::choice`): the process its
    /// session was opened in for the thread, or handed to it while it had
    /// none, by that process's grant, which never repeats. In memory only,
    /// so after a restart a thread's bar shows the default until its next
    /// process's record is read.
    choice: HashMap<u64, (u64, Option<SessionChoice>)>,
    /// The index is past [`MAX_THREADS`] with nothing to let go, said once
    /// until it is back under (review m10).
    over_cap: bool,
    /// What runs once the next index write is on disk: a count a statistic
    /// makes only of a thread or an answer that was kept (B52).
    after_index: crate::latest_file::AfterWrites,
    /// The index writes asked for, which a test counts.
    #[cfg(test)]
    index_saves: std::sync::atomic::AtomicU64,
}

/// What a thread's page stands over its box ([`Runtime::desk_thread_page_question`]).
#[derive(Default)]
pub(super) struct PageQuestion {
    pub(super) question: Option<DeskThreadAsk>,
    pub(super) folds: bool,
    pub(super) held: Option<DeskThreadAsk>,
}

/// What the sessions a thread started do (D-28): one of them is open,
/// one of them works. What one of them asks is no fact of the thread's
/// here: a session it keeps asks the thread, whose 내 차례 line says when
/// that calls the operator (`parent.rs`), and one it handed off is the
/// operator's own root, whose question stands on its own row, as a pane
/// parent's handoff's does (with-hide/hide#3838).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(super) struct SpawnedFacts {
    /// One of them waits in Desk's queue or holds a place, whatever it does
    /// (`DeskJobSnapshot::has_work`): what keeps the thread (`has_work`).
    pub(super) open: bool,
    /// One of them has work in progress, as every parent reads a child's
    /// (`turn::has_work_in_progress`), or is still being started: what the
    /// thread's state reads.
    pub(super) working: bool,
    /// Its sessions cancelled while they waited in Desk's queue, which its
    /// row does not count (D-16).
    pub(super) cancelled: u32,
}

/// One session a thread started as its tab reads it: its card, and the
/// sidebar row the card read, if it read one.
pub(super) struct ThreadCard<'a> {
    pub(super) card: DeskJobSnapshot,
    pub(super) row: Option<&'a SidebarAgentSnapshot>,
}

/// What one pass read of the sessions every thread started, taken into the
/// store once the pass let go of its cards.
pub(super) struct ThreadSessionsRead {
    facts: BTreeMap<u64, SpawnedFacts>,
    seen: Vec<(u64, String, NamedSession)>,
    /// The registered project a session's card names once it left the seat
    /// line, where its thread does not record it yet (D-14, B10): a session
    /// still waiting may yet be cancelled and go nowhere.
    placed: Vec<(u64, ThreadProject)>,
    /// A mission a session's card says it conducts, where its thread does
    /// not record it yet (with-hide/hide#3802).
    led: Vec<(u64, String)>,
    made: BTreeMap<u64, DeskThreadMade>,
    child_work: BTreeMap<u64, ChildRead>,
}

/// What one pass read of a thread's missions and sessions for its reply bar
/// ([`shown_child_work`] makes the row's `child_work` of it): its open
/// missions in the bar's order, and each live session it started that
/// conducts none of them, newest started first, with whether it works.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct ChildRead {
    missions: Vec<String>,
    sessions: Vec<(DeskThreadChildSession, bool)>,
}

impl ChildRead {
    fn is_empty(&self) -> bool {
        self.missions.is_empty() && self.sessions.is_empty()
    }
}

impl Default for Threads {
    fn default() -> Self {
        Self {
            store: None,
            next_number: 1,
            migrated: None,
            lines: BTreeMap::new(),
            bodies: BTreeMap::new(),
            reading: None,
            finds: Default::default(),
            unreadable: None,
            revs: HashMap::new(),
            next_rev: 0,
            settling: HashMap::new(),
            results_due: HashMap::new(),
            told_state: HashMap::new(),
            sweep_rev: 0,
            spawned: BTreeMap::new(),
            made: BTreeMap::new(),
            child_work: BTreeMap::new(),
            mission_calls: Vec::new(),
            waking: HashSet::new(),
            stopped_automations: Vec::new(),
            context: HashMap::new(),
            choice: HashMap::new(),
            over_cap: false,
            after_index: crate::latest_file::AfterWrites::default(),
            #[cfg(test)]
            index_saves: Default::default(),
        }
    }
}

fn recorded_bot(line: &ThreadLine) -> &str {
    line.bot
        .as_deref()
        .unwrap_or(crate::desk::bots::DEFAULT_BOT)
}

impl Threads {
    pub(super) fn install(&mut self, store: ThreadStore, restored: ThreadsRestored) {
        let ThreadsRestored {
            index,
            bodies,
            unreadable,
            rebuilt,
            marked,
        } = restored;
        store.restored(index.next_number);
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
        // A body made again for a file that was gone is saved with the
        // line it changed, the body first.
        for number in rebuilt {
            self.changed(number);
        }
        // An index an older Hide wrote is written once, saying it keeps
        // each line's bot (`thread_store::recover_bots`).
        if marked {
            self.save_index();
        }
    }

    /// The number the next thread takes.
    pub(super) fn next_number(&self) -> u64 {
        self.next_number
    }

    /// A conversation sleeps like every other seat. Only admission and
    /// the memory limit exclude it from the ordinary count.
    pub(super) fn exempt(&self, number: u64) -> bool {
        self.line(number).is_some_and(ThreadLine::is_conversation)
    }

    /// Whether the last reply of `line` went back to its bot's conversation,
    /// which keeps its receipt, or stands there as its bot's answer.
    pub(super) fn returned(&self, line: &ThreadLine) -> bool {
        if let Some(room) = &line.in_room {
            return line
                .last_reply
                .is_some_and(|reply| room.settled == Some(reply) && room.holds(reply));
        }
        super::conversation::number(line.bot.as_deref())
            .ok()
            .and_then(|room| self.body(room))
            .is_some_and(|room| {
                room.conversation.results.iter().any(|result| {
                    result.thread == line.number && Some(result.reply) == line.last_reply
                })
            })
    }

    /// Whether the last reply of `line` is still to go back.
    pub(super) fn owes_result(&self, line: &ThreadLine) -> bool {
        line.reporting
            && line.last_reply.is_some()
            && match &line.in_room {
                // Its first answer stands there while the work goes on: the
                // thread is judged once more as it comes to rest.
                Some(room) => room.settled != line.last_reply,
                None => !self.returned(line),
            }
    }

    pub(super) fn unreadable(&self) -> bool {
        self.unreadable.is_some()
    }

    #[cfg(test)]
    pub(super) fn set_unreadable(&mut self, why: Option<String>) {
        self.unreadable = why;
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

    /// The turn of message `item` of hidden seat `number` went with a stop
    /// ([`ThreadLine::settle_asked`]).
    pub(super) fn settle_asked(&mut self, number: u64, item: u64) {
        if let Some((line, body)) = self.parts_mut(number) {
            line.settle_asked(body, Some(item));
        }
    }

    /// The question thread `number` waits with is over with no answer, its
    /// card saying so. Whether one was.
    pub(super) fn close_ask(&mut self, number: u64) -> bool {
        let Some((line, body)) = self.parts_mut(number) else {
            return false;
        };
        let Some(ask) = line
            .ask
            .as_ref()
            .map(|ask| ask.item)
            .and_then(|item| line.take_ask(body, item))
        else {
            return false;
        };
        if let Some(crate::model::DeskItem::Ask { replaced, .. }) = body
            .conversation
            .items
            .iter_mut()
            .find(|item| item.id() == ask.item)
        {
            *replaced = true;
        }
        self.changed(number);
        true
    }

    /// The lines a person's lists read: every thread but a guest's seat
    /// (`ThreadLine::listed`, PRD bot-to-bot-talk scene 4).
    pub(super) fn listed(&self) -> impl DoubleEndedIterator<Item = &ThreadLine> {
        self.lines.values().filter(|line| line.listed())
    }

    pub(super) fn recorded_bot(&self, thread: u64) -> Option<&str> {
        self.line(thread).map(recorded_bot)
    }

    /// The same records may supply words to a new session or to a search.
    /// A legacy record with no bot belongs to the default bot. An unknown
    /// id never falls back to it as it does for display.
    pub(super) fn history(&self, bot: &str) -> impl DoubleEndedIterator<Item = &ThreadLine> {
        self.lines().filter(move |line| {
            (line.source.is_none() || line.is_conversation())
                && line.listed()
                && recorded_bot(line) == bot
        })
    }

    pub(super) fn body(&self, number: u64) -> Option<&ThreadBody> {
        self.bodies.get(&number)
    }

    pub(super) fn body_mut(&mut self, number: u64) -> Option<&mut ThreadBody> {
        self.bodies.get_mut(&number)
    }

    /// Both halves of a loaded thread, to read.
    pub(super) fn parts(&self, number: u64) -> Option<(&ThreadLine, &ThreadBody)> {
        Some((self.lines.get(&number)?, self.bodies.get(&number)?))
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

    pub(super) fn admit_post(&self, by_bot: bool) -> Result<(), &'static str> {
        let mut waiting = 0;
        let mut bots = 0;
        for line in self.listed().filter(|line| {
            !line.is_conversation() && line.line_since_ms.is_some() && line.last_reply.is_none()
        }) {
            waiting += 1;
            if matches!(line.opener, crate::model::DeskThreadOpener::Bot { .. }) {
                bots += 1;
            }
        }
        if waiting >= POSTS_WAITING_MAX {
            Err("desk_posts_full")
        } else if by_bot && bots >= BOT_POSTS_WAITING_MAX {
            Err("desk_bot_posts_full")
        } else {
            Ok(())
        }
    }

    pub(super) fn newest(&self) -> Option<u64> {
        self.listed()
            .rev()
            .find(|line| !line.is_conversation())
            .map(|line| line.number)
            .or_else(|| self.lines.keys().next_back().copied())
    }

    pub(super) fn rev(&self, number: u64) -> u64 {
        self.revs.get(&number).copied().unwrap_or(0)
    }

    /// The last change of any thread: every later one has a greater
    /// [`Self::rev`].
    pub(super) fn last_rev(&self) -> u64 {
        self.next_rev
    }

    #[cfg(test)]
    pub(super) fn index_writes(&self) -> u64 {
        self.index_saves.load(std::sync::atomic::Ordering::Relaxed)
    }

    pub(super) fn sweep_rev(&self) -> u64 {
        self.sweep_rev
    }

    /// Whether every thread's line is known: the store is installed and
    /// its index was read, so a number with no line is a thread that left.
    pub(super) fn known(&self) -> bool {
        self.store.is_some() && self.unreadable.is_none()
    }

    /// The folder a body is read from off the lock; none before the store
    /// is installed.
    pub(super) fn dir(&self) -> Option<std::path::PathBuf> {
        self.store.as_ref().map(|store| store.dir().to_owned())
    }

    /// A new thread from its line and body, numbered here: the number only
    /// grows (D-17).
    pub(super) fn create(&mut self, line: ThreadLine, body: ThreadBody) -> u64 {
        let number = self.insert(line, body);
        self.changed(number);
        number
    }

    /// Keep a new room and the thread opened in it in the same index write.
    pub(super) fn insert(&mut self, mut line: ThreadLine, mut body: ThreadBody) -> u64 {
        let number = if line.is_conversation() {
            line.number
        } else {
            let number = self.next_number;
            self.next_number += 1;
            number
        };
        line.number = number;
        body.number = number;
        self.lines.insert(number, line);
        self.bodies.insert(number, body);
        crate::diagnostic!(json!({
            "component": "desk",
            "kind": "desk.thread_created",
            "thread": number,
        }));
        number
    }

    /// A body read off the lock joins the threads, unless one is already
    /// loaded or its thread is gone.
    pub(super) fn install_body(&mut self, mut body: ThreadBody) {
        let Some(line) = self.lines.get_mut(&body.number) else {
            return;
        };
        if self.bodies.contains_key(&body.number) {
            return;
        }
        // The line's question and the body's answers settle as one
        // (`ThreadLine::settle_ask`), whatever a stop left between their
        // writes, and a turn whose index was never written is cut.
        let mut settled = line.settle_ask(&mut body) | line.settle_read(&mut body);
        // An index from before the line said where it stands.
        if line.said.is_none() {
            line.summarize(&body);
            settled = true;
        }
        let number = body.number;
        self.bodies.insert(number, body);
        if settled {
            self.changed(number);
        }
    }

    /// Thread `number`'s file was gone when a read looked for it: it is
    /// made again empty ([`ThreadBody::lost`]) and saved with its line.
    pub(super) fn rebuild_lost(&mut self, number: u64) {
        if self.bodies.contains_key(&number) {
            return;
        }
        let Some(line) = self.lines.get_mut(&number) else {
            return;
        };
        let body = ThreadBody::lost(line);
        self.bodies.insert(number, body);
        self.changed(number);
    }

    /// Whether thread `number`'s file and an index listing it are on disk;
    /// always with no store (a test's).
    pub(super) fn saved(&self, number: u64) -> bool {
        self.store
            .as_ref()
            .is_none_or(|store| !store.body_pending(number) && !store.index_pending())
    }

    pub(super) fn history_full(&self, number: u64) -> bool {
        self.body(number)
            .is_some_and(|body| body.conversation.archive.full())
    }

    /// Retry a stalled writer on admission. Leave the caller's message
    /// with its owner until the pending batches have been acknowledged.
    pub(super) fn retry_full_history(&self, number: u64) -> bool {
        if !self.history_full(number) {
            return false;
        }
        if let (Some(store), Some(body)) = (&self.store, self.body(number)) {
            store.save_body(body.clone());
        }
        true
    }

    /// A conversation's tail stays available for its threads' quotations
    /// and automation posts. A thread's own body can leave once saved.
    pub(super) fn drop_body(&mut self, number: u64) {
        if !self.line(number).is_some_and(ThreadLine::is_conversation)
            && self.reading != Some(number)
            && self
                .store
                .as_ref()
                .is_none_or(|store| !store.body_pending(number))
        {
            self.bodies.remove(&number);
        }
    }

    /// Thread `number` changed: its line reads its body again, its `rev`
    /// moves, and both are saved, the body before the index.
    pub(super) fn changed(&mut self, number: u64) {
        let _ = self.changed_written(number);
    }

    /// [`Self::changed`], with the wait for the index holding the change to
    /// reach the disk; none when no store keeps the threads (a test's) or the
    /// index cannot be written over.
    pub(super) fn changed_written(&mut self, number: u64) -> Option<crate::latest_file::Written> {
        self.lines.get(&number)?;
        self.save_body(number);
        self.save_index_written()
    }

    pub(super) fn save_body(&mut self, number: u64) {
        let Some(line) = self.lines.get_mut(&number) else {
            return;
        };
        if let Some(body) = self.bodies.get_mut(&number) {
            body.conversation.trim();
            line.summarize(body);
            if let Some(store) = &self.store {
                store.save_body(body.clone());
            }
        }
        self.next_rev += 1;
        self.revs.insert(number, self.next_rev);
    }

    /// Only what a start reads of a line moved, which no screen shows: the
    /// index is saved and no `rev` moves.
    pub(super) fn save_line(&self) {
        self.save_index();
    }

    /// Only a line moved (`seen`, the seat line): the index is saved.
    pub(super) fn line_changed(&mut self, number: u64) {
        self.lines_changed([number]);
    }

    /// Only these lines moved: each moves its `rev`, and the index is
    /// saved once.
    pub(super) fn lines_changed(&mut self, numbers: impl IntoIterator<Item = u64>) {
        for number in numbers {
            self.bump(number);
        }
        self.save_index();
    }

    /// Only what the line shows from memory moved (what its sessions owe
    /// it): its `rev` moves, so a window reads it again, and nothing is
    /// written.
    pub(super) fn moved(&mut self, number: u64) {
        if self.lines.contains_key(&number) {
            self.bump(number);
        }
    }

    fn bump(&mut self, number: u64) {
        self.next_rev += 1;
        self.revs.insert(number, self.next_rev);
    }

    /// What thread `number`'s sessions made, whole; `None` for a thread
    /// it does not hold, an empty one while they made nothing.
    pub(super) fn made(&self, number: u64) -> Option<&DeskThreadMade> {
        static NOTHING: DeskThreadMade = DeskThreadMade {
            outputs: Vec::new(),
            more: false,
            missions: Vec::new(),
            pulls: Vec::new(),
            cut: false,
        };
        self.lines
            .contains_key(&number)
            .then(|| self.made.get(&number).unwrap_or(&NOTHING))
    }

    /// Takes a pass's read of what the threads' sessions made; whether it
    /// moved, which moves the rows but no thread's page.
    fn read_made(&mut self, read: BTreeMap<u64, DeskThreadMade>) -> bool {
        if read == self.made {
            return false;
        }
        self.made = read;
        true
    }

    /// What the last pass read of thread `number`'s missions and sessions;
    /// nothing while it has no mission open and no live session.
    fn child_work(&self, number: u64) -> ChildRead {
        self.child_work.get(&number).cloned().unwrap_or_default()
    }

    /// Takes a pass's read of what the threads' missions and sessions do
    /// now; whether it moved, which moves the rows but no thread's page.
    fn read_child_work(&mut self, read: BTreeMap<u64, ChildRead>) -> bool {
        if read == self.child_work {
            return false;
        }
        self.child_work = read;
        true
    }

    /// Takes a pass's read of what each thread's sessions do; a thread whose
    /// read moved moves its `rev`, so a window holding it reads its tabs
    /// again (review S2). Whether any moved.
    pub(super) fn read_spawned(&mut self, read: BTreeMap<u64, SpawnedFacts>) -> bool {
        if read == self.spawned {
            return false;
        }
        let moved: BTreeSet<u64> = self
            .spawned
            .keys()
            .chain(read.keys())
            .copied()
            .filter(|number| self.spawned.get(number) != read.get(number))
            .collect();
        self.spawned = read;
        for number in moved {
            if self.lines.contains_key(&number) {
                self.bump(number);
            }
        }
        true
    }

    /// Keeps the session each thread's started session runs now (D-28), so
    /// its tab finds that session's row once the ledger no longer names it,
    /// and records the projects they went to; the index is saved once when
    /// any moved. Whether a thread's projects moved, which its row shows.
    fn sessions_seen(
        &mut self,
        seen: Vec<(u64, String, NamedSession)>,
        placed: Vec<(u64, ThreadProject)>,
        gone: &GoneProjects,
    ) -> bool {
        let mut moved = false;
        for (number, intent, session) in seen {
            let Some(spawned) = self.spawned_mut(number, &intent) else {
                continue;
            };
            if spawned.session.as_ref() != Some(&session) {
                spawned.session = Some(session);
                moved = true;
            }
        }
        // Where a session went is on its thread's row, so a thread whose
        // projects moved moves its `rev` (B10).
        let mut placed_any = false;
        for (number, project) in placed {
            if self.record_project_unsaved(number, project, gone) {
                placed_any = true;
            }
        }
        if moved || placed_any {
            self.save_index();
        }
        placed_any
    }

    /// Records that thread `number` worked in `project` (operator decision
    /// 2026-12-04), saved with the index; whether its line changed.
    pub(super) fn record_project(
        &mut self,
        number: u64,
        project: ThreadProject,
        gone: &GoneProjects,
    ) -> bool {
        let moved = self.record_project_unsaved(number, project, gone);
        if moved {
            self.save_index();
        }
        moved
    }

    /// The one record of a thread's project ([`ThreadLine::record_project`]):
    /// a line full at [`MAX_THREAD_PROJECTS`] that dropped a gone project or
    /// left the new one out says so in the diagnostic log, once a line for
    /// the second, and its row carries `projects_cut` (review round 1, O1).
    fn record_project_unsaved(
        &mut self,
        number: u64,
        project: ThreadProject,
        gone: &GoneProjects,
    ) -> bool {
        let Some(line) = self.lines.get_mut(&number) else {
            return false;
        };
        let id = project.id.clone();
        let recorded = line.record_project(project, |id| gone.holds(id));
        match &recorded {
            Recorded::Replaced { dropped } => crate::diagnostic!(json!({
                "component": "desk", "kind": "desk.thread_project_dropped",
                "thread": number, "project": id, "dropped": dropped.id, "cap": MAX_THREAD_PROJECTS,
            })),
            Recorded::Full { first: true } => crate::diagnostic!(json!({
                "component": "desk", "kind": "desk.thread_projects_full",
                "thread": number, "project": id, "cap": MAX_THREAD_PROJECTS,
            })),
            Recorded::Added | Recorded::Already | Recorded::Full { first: false } => {}
        }
        let moved = recorded.moved();
        if moved {
            self.bump(number);
        }
        moved
    }

    fn spawned_mut(&mut self, number: u64, intent: &str) -> Option<&mut ThreadSpawned> {
        self.lines
            .get_mut(&number)?
            .spawned
            .iter_mut()
            .find(|spawned| spawned.intent == intent)
    }

    /// Writes the index, never over one this build could not read: those
    /// threads are left for the build that can (review m5).
    fn save_index(&self) {
        let _ = self.save_index_written();
    }

    /// Blocks until every thread file waiting is on disk: the index is
    /// written after every body handed before it, so its write covers them.
    #[cfg(test)]
    pub(in crate::runtime) fn test_saved(&self) {
        if let Some(written) = self.save_index_written() {
            written
                .wait(crate::latest_file::DISK_WAIT)
                .expect("the thread files reach the disk");
        }
    }

    /// The wait for what the threads hold now to be on disk; none when it is.
    pub(super) fn unsaved(&self) -> Option<crate::latest_file::Written> {
        let pending = self.store.as_ref().is_some_and(ThreadStore::index_pending);
        // Handed again, so a writer a failed write stopped tries once more.
        pending.then(|| self.save_index_written()).flatten()
    }

    /// [`Self::save_index`], with the wait for it to reach the disk.
    pub(super) fn save_index_written(&self) -> Option<crate::latest_file::Written> {
        if self.unreadable.is_some() {
            return None;
        }
        #[cfg(test)]
        self.index_saves
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        self.store.as_ref().map(|store| {
            let after = self.after_index.hand();
            store.save_index_then(
                ThreadIndex {
                    next_number: self.next_number,
                    migrated: self.migrated.clone(),
                    bots: true,
                    lines: self.lines.values().cloned().collect(),
                },
                after,
            )
        })
    }

    /// `after` runs once the next index write, which the caller makes in
    /// the same change, is on disk: at once with no store to wait for (a
    /// test's), never over an index this build could not read.
    pub(super) fn after_next_index(&self, after: crate::latest_file::After) {
        if self.unreadable.is_some() {
            return;
        }
        if self.store.is_none() {
            after();
            return;
        }
        self.after_index.add(after, "desk.thread_index");
    }

    /// The thread a post with key `intent` made, if one did.
    pub(super) fn by_intent(
        &self,
        intent: &str,
        writer: Option<&crate::model::DeskThreadOpener>,
    ) -> Option<u64> {
        self.lines
            .values()
            .find(|line| {
                line.intent.as_deref() == Some(intent)
                    && writer.map_or_else(
                        || line.opener.automation().is_some(),
                        |author| line.opener.same_writer(author),
                    )
            })
            .map(|line| line.number)
    }

    /// Bot `bot`'s source conversation from `source`, if it has one: the
    /// thread a message from there that names none joins (mission-156, E2),
    /// of Hide & Peek's many the one that moved last.
    pub(super) fn by_source(
        &self,
        bot: &str,
        source: crate::model::DeskThreadSource,
    ) -> Option<u64> {
        self.lines
            .values()
            .filter(|line| line.source == Some(source) && recorded_bot(line) == bot)
            .max_by_key(|line| (line.last_at_ms, line.number))
            .map(|line| line.number)
    }

    /// Removing a line also changes the page under its starting message,
    /// even if a more recent row already has the highest revision.
    fn forget(&mut self, number: u64) -> Option<()> {
        let removed = self.lines.remove(&number)?;
        if !removed.is_conversation()
            && let Ok(owner) = super::conversation::number(removed.bot.as_deref())
        {
            self.moved(owner);
            if let Some(room) = self.body_mut(owner) {
                let results = &mut room.conversation.results;
                let before = results.len();
                results.retain(|result| result.thread != number);
                if before != results.len() {
                    self.save_body(owner);
                }
            }
        }
        self.told_state.remove(&number);
        self.results_due.remove(&number);
        self.settling.remove(&number);
        self.revs.remove(&number);
        self.spawned.remove(&number);
        self.context.remove(&number);
        self.choice.remove(&number);
        Some(())
    }

    /// How full thread `number`'s session context is, as its agent last
    /// told it.
    pub(super) fn context(&self, number: u64) -> Option<Usage> {
        self.context.get(&number).copied()
    }

    /// Thread `number`'s agent told how full its context is now, or its
    /// session was replaced and nothing is known (`None`); whether that
    /// moved anything. A thread that left takes none.
    pub(super) fn set_context(&mut self, number: u64, usage: Option<Usage>) -> bool {
        if !self.lines.contains_key(&number) {
            return false;
        }
        let before = match usage {
            Some(usage) => self.context.insert(number, usage),
            None => self.context.remove(&number),
        };
        before != usage
    }

    /// What thread `number`'s session ran with, as the record of the
    /// process that speaks for it last said.
    pub(super) fn choice(&self, number: u64) -> Option<&SessionChoice> {
        self.choice.get(&number)?.1.as_ref()
    }

    /// The process `grant` was opened for thread `number`, or handed to it
    /// while it had none: its record speaks for the thread from now, and
    /// what an earlier process's said goes, so a session opened again starts
    /// over from its own record's first read.
    pub(super) fn bind_choice(&mut self, number: u64, grant: u64) {
        if self
            .choice
            .get(&number)
            .is_none_or(|(bound, _)| *bound != grant)
        {
            self.choice.insert(number, (grant, None));
        }
    }

    /// Whether process `grant` speaks for thread `number`.
    pub(super) fn speaks(&self, number: u64, grant: u64) -> bool {
        self.choice
            .get(&number)
            .is_some_and(|(bound, _)| *bound == grant)
    }

    /// Thread `number` dropped its session (a profile switch): no process
    /// speaks for it until one opens for it, so a late read of the old one,
    /// whatever profile the thread comes back to, is no one's.
    pub(super) fn unbind_choice(&mut self, number: u64) {
        self.choice.remove(&number);
    }

    /// What the record of process `grant` says thread `number`'s session ran
    /// with, taken only from the process that speaks for it. Whether what its
    /// bar shows moved.
    pub(super) fn set_choice(&mut self, number: u64, grant: u64, choice: SessionChoice) -> bool {
        let Some((bound, held)) = self.choice.get_mut(&number) else {
            return false;
        };
        if *bound != grant {
            return false;
        }
        let before = shown(held.as_ref());
        *held = Some(choice);
        before != shown(held.as_ref())
    }

    /// Thread `number` leaves: its index line first, then its file.
    pub(super) fn remove(&mut self, number: u64) -> Option<ThreadBody> {
        self.forget(number)?;
        let body = self.bodies.remove(&number);
        self.save_index();
        if let Some(store) = &self.store {
            store.remove_body(number);
        }
        body
    }

    /// Threads `numbers` leave at once, with their bot (PRD Hide Bot 2 B28):
    /// one index write without their lines, then their files, each one
    /// asked again even when its line had already left, so a delete a stop
    /// cut short takes the file it left behind; the writes to wait for.
    /// None without a store, or with an index this build could not read.
    pub(super) fn remove_all_written(
        &mut self,
        numbers: &[u64],
    ) -> Option<Vec<crate::latest_file::Written>> {
        if self.unreadable.is_some() {
            return None;
        }
        let mut gone = false;
        for number in numbers {
            if self.forget(*number).is_some() {
                self.bodies.remove(number);
                gone = true;
            }
        }
        if gone {
            self.sweep_rev += 1;
        }
        let mut waits = vec![self.save_index_written()?];
        let store = self.store.as_ref()?;
        waits.extend(
            numbers
                .iter()
                .map(|number| store.remove_body_written(*number)),
        );
        Some(waits)
    }

    /// Writes the bots before any thread file waiting (`super::bots`).
    pub(super) fn save_bots(
        &self,
        list: crate::desk::bots::BotList,
        after: Vec<crate::latest_file::After>,
    ) -> Option<crate::latest_file::Written> {
        self.store
            .as_ref()
            .map(|store| store.save_bots(list, after))
    }

    /// The wait for the bots handed so far to be on disk.
    pub(super) fn bots_written(&self) -> Option<crate::latest_file::Written> {
        self.store.as_ref().map(ThreadStore::bots_written)
    }

    /// Lets go of the bodies `keep` does not hold, once each is on disk, so
    /// a read never meets a stale or missing file; before a store is
    /// installed none is on disk, so none goes.
    pub(super) fn evict(&mut self, keep: impl Fn(u64) -> bool) {
        let store = self.store.as_ref();
        self.bodies.retain(|number, _| {
            self.reading == Some(*number)
                || keep(*number)
                || store.is_none_or(|store| store.body_pending(*number))
        });
    }

    /// Past [`MAX_THREADS`], the oldest threads without work leave, the
    /// index line first and then the file; with none to let go the index
    /// grows past it and says so.
    pub(super) fn sweep(&mut self, works: impl Fn(&ThreadLine) -> bool) -> bool {
        let over = self
            .listed()
            .filter(|line| !line.is_conversation())
            .count()
            .saturating_sub(MAX_THREADS);
        if over == 0 {
            self.over_cap = false;
            return false;
        }
        let swept: Vec<&ThreadLine> = self
            .listed()
            // The bot's lasting conversation is one per bot and never goes;
            // its Hide & Peek conversations, many, leave as any thread.
            .filter(|line| !line.is_conversation() && !works(line))
            .take(over)
            .collect();
        // A guest's seat is no thread of its own: each goes with the thread it
        // takes part in, never alone (PRD bot-to-bot-talk scene 4).
        let gone: Vec<u64> = swept
            .iter()
            .flat_map(|line| {
                std::iter::once(line.number)
                    .chain(line.guests().filter_map(|guest| guest.seat_line()))
            })
            .collect();
        let stays_over = swept.len() < over;
        if stays_over && !self.over_cap {
            crate::diagnostic!(json!({
                "component": "desk",
                "kind": "desk.threads_over_cap",
                "threads": self.lines.len(),
            }));
        }
        self.over_cap = stays_over;
        if gone.is_empty() {
            return false;
        }
        for number in &gone {
            self.forget(*number);
            self.bodies.remove(number);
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

/// The name of thread `thread`'s ask on `item` (`DeskThreadAsk::id`).
pub(super) fn ask_id(thread: u64, item: u64) -> String {
    format!("desk:{thread}:{item}")
}

/// The thread and the item an ask's name holds ([`ask_id`]); none for any
/// other text.
pub(super) fn ask_of(id: &str) -> Option<(u64, u64)> {
    let (thread, item) = id.strip_prefix("desk:")?.split_once(':')?;
    Some((thread.parse().ok()?, item.parse().ok()?))
}

/// A thread's title before Hide AI named it (D-05, D-14): the first line
/// of its first post's own words ([`crate::desk::thread_store::post_title`]).
pub(super) fn thread_title(line: &ThreadLine) -> String {
    crate::desk::thread_store::post_title(&line.opener, &line.text)
}

/// The title a thread's row and every reader of it show (PRD
/// bot-thread-analysis D-05, D-13, B1, B3): Hide AI's short title while
/// Hide AI's summaries are on (`ai`) and it named the thread; today's title
/// ([`thread_title`]) before then, with them off, and for an automation's
/// thread, which its name and day title.
pub(super) fn shown_title(line: &ThreadLine, ai: bool) -> String {
    if line.is_conversation() {
        return line.text.clone();
    }
    let automation = matches!(
        line.opener,
        crate::model::DeskThreadOpener::Automation { .. }
    );
    match &line.ai_title {
        Some(title) if ai && !automation && !title.trim().is_empty() => title.clone(),
        _ => thread_title(line),
    }
}

/// What the runtime knows of a thread besides its line, read once per
/// compose.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Facts {
    /// It sits in a seat, busy or quiet.
    pub(super) seated: bool,
    /// Its seat runs a turn, or starts one.
    pub(super) turn: bool,
    /// Its seat's process is still opening, so its agent has not taken the
    /// message yet (final.html 9, row 1).
    pub(super) loading: bool,
    /// A card in its seat waits for the operator.
    pub(super) approval: bool,
    /// Its seat holds a refusal still to tell, or a session not yet told.
    pub(super) owed: bool,
    /// A session it started waits in Desk's queue or holds a place.
    pub(super) spawned_open: bool,
    /// A session it started has work in progress (`SpawnedFacts::working`).
    pub(super) spawned_working: bool,
    /// A mission it records still plans or runs: the thread stands in 작업 중
    /// for it, its row standing for the mission (mission-147), until the
    /// mission closes, waiting for its merges included.
    pub(super) mission_running: bool,
    /// The mission it conducts is stopped by the operator: its row stands
    /// for the mission, which is stopped.
    pub(super) mission_halted: bool,
    /// Sessions it started that were cancelled while they waited.
    pub(super) spawned_cancelled: u32,
    /// Its place in the seat line, from 1.
    pub(super) wait: Option<u32>,
    /// Its sessions have a letter or an ask open (`parent.rs`).
    pub(super) sessions_owed: bool,
    /// Its sessions owe it a read it can take now, which wakes it.
    pub(super) owes: bool,
    /// It puts up a 내 차례 line ([`Runtime::desk_thread_ask`]), read once
    /// every other fact is in: the one answer its state, its line and the
    /// `확인할 것` over its box read (with-hide/hide#3838).
    pub(super) asks: bool,
    /// Its sessions that still run (`Runtime::desk_running_by_thread`).
    pub(super) running: u32,
    /// Its bots' own states while several take part (PRD bot-to-bot-talk 5,
    /// 둘이 동시에 일함): its lead's before its guests' facts joined these,
    /// each guest's seat's, and the calling room bot's conversation's
    /// (`Runtime::desk_join_participants`).
    pub(super) bots: super::talk::BotStates,
    /// A guest's seat waits in the seat line or to go on (PRD
    /// bot-to-bot-talk 5): the thread waits while it does.
    pub(super) guest_waits: bool,
    /// A guest's seat puts up a 내 차례 line of its own the operator has
    /// still to take (a card that waits): the thread's turn as its own line
    /// would be, though the line is named after the guest's seat.
    pub(super) guest_calls: bool,
    /// A guest's seat has work, which keeps the thread's words and its
    /// row as its own work would.
    pub(super) guest_work: bool,
    /// A guest's seat stopped with an answer unfinished
    /// (`ThreadLine::unfinished`).
    pub(super) guest_unfinished: bool,
    /// Work a bot of another device left running after its turn goes on
    /// there (PRD bot-other-device): the thread reads at work, while its
    /// result returns once the turn ended, as any thread's does.
    pub(super) behind: bool,
    /// Work its own agent left running after its turn goes on
    /// ([`left_running`]): the thread reads at work as a session waiting on
    /// its own background work does, while its turn is over for what follows
    /// a turn, its result and its automation's run.
    pub(super) left_running: bool,
}

impl Facts {
    /// Work of the thread's own goes on whatever its turn does: a session or
    /// a mission of it, or what a bot left running. What its reply is weighed
    /// against.
    fn work_moves(&self) -> bool {
        self.mission_running || self.spawned_working || self.behind || self.left_running
    }

    /// The same without what its own agent left running: what follows the
    /// end of its turn reads these.
    pub(super) fn of_turn(&self) -> Self {
        Self {
            left_running: false,
            ..*self
        }
    }
}

/// Whether what thread `line`'s agent left running after its turn keeps the
/// thread at work, by what keeps a session's row waiting on its own: its
/// subagents, and a background command or watch only while Hide AI has not
/// read the turn as finished (`agent_turn::background_pending`), since a
/// finished turn may leave a server up for good. Work only counted may have
/// ended without saying which it was, so it keeps nothing.
fn left_running(line: &ThreadLine, work: &crate::model::DeskRunningWork) -> bool {
    !work.subagent_rows.is_empty()
        || (!work.background_rows.is_empty()
            && line.newest_verdict() != Some(StopVerdict::Finished))
}

/// Whether a thread has work (D-18): the one predicate the sweep, a body in
/// memory and a live row read.
pub(super) fn has_work(line: &ThreadLine, facts: &Facts) -> bool {
    facts.seated
        || facts.turn
        || facts.approval
        || facts.owed
        || facts.spawned_open
        || facts.spawned_working
        || facts.mission_running
        || facts.mission_halted
        || facts.sessions_owed
        || line.line_since_ms.is_some()
        || line.queued > 0
        || line.stopped.is_some()
        || line.cut_turn().is_some()
        || line.open_ask().is_some()
        || facts.guest_work
}

/// Session `spawned` of a thread as the pass reads it for its reply bar
/// (`child_work`): while it works (`working`, the pass's one reading of it)
/// or its row stands, at rest or asking, with what it asks, since whether
/// the operator waits on it is its thread's 내 차례 line's to say
/// ([`shown_child_work`]), a letter of a resting one too. A session that
/// conducts a mission is its mission's line, never its own; one ended is
/// not read.
fn child_session(
    spawned: &ThreadSpawned,
    found: &ThreadCard<'_>,
    working: bool,
) -> Option<(DeskThreadChildSession, bool)> {
    let card = &found.card;
    if card.mission.is_some() || (!working && found.row.is_none()) {
        return None;
    }
    let session = DeskThreadChildSession {
        job: card.id.clone(),
        pane_id: card.pane_id.clone(),
        title: card.title.clone(),
        agent_kind: card.agent_kind.clone(),
        mark: card.mark,
        ask: card.ask,
        started_at_unix_ms: spawned.at_ms,
    };
    Some((session, working))
}

/// A thread's sessions newest started first, the order its reply bar reads
/// the ones at work in.
fn children_in_order(
    mut children: Vec<(DeskThreadChildSession, bool)>,
) -> Vec<(DeskThreadChildSession, bool)> {
    children.sort_by_key(|(session, _)| std::cmp::Reverse(session.started_at_unix_ms));
    children
}

/// What a thread's row says its missions and sessions do, from the pass's
/// read and the session its 내 차례 line calls the operator about
/// (`called`, only while the thread asks): that one first, with what it asks
/// (a letter it waits on read as a question), then those at work, each with
/// no ask; a session that asks only its bot is left out, since its bot takes
/// it up and the row's dot says no one called the operator, so the row's two
/// lines never disagree (operator, 2026-12-10).
pub(super) fn shown_child_work(read: ChildRead, called: Option<&str>) -> DeskThreadChildWork {
    let mut sessions = Vec::new();
    let mut held = None;
    for (mut session, working) in read.sessions {
        if called.is_some() && session.pane_id.as_deref() == called {
            session.ask = Some(session.ask.unwrap_or(DeskAskKind::Question));
            held = Some(session);
        } else if working {
            session.ask = None;
            sessions.push(session);
        }
    }
    sessions.splice(0..0, held);
    DeskThreadChildWork {
        missions: read.missions,
        sessions,
    }
}

/// The missions a thread's row stands for (`DeskThreadRow::row_missions`):
/// the open ones in their order, then those ended unread, each once.
pub(super) fn row_missions(open: &[String], ended: &[String]) -> Vec<String> {
    let mut missions = open.to_vec();
    for id in ended {
        if !missions.contains(id) {
            missions.push(id.clone());
        }
    }
    missions
}

/// The status mark a thread's state draws (D-30), the sidebar's for a task
/// row in the same state, read as a session whose parent is its bot: the bot
/// at work is the working dot, the bot at rest while a session it started
/// works is the still dot a parent waiting on its child wears, and a thread
/// with something to read is a session's turn to read, at rest and over a
/// session it started at work alike ([`Reading`]); read, it rests on the
/// quiet ring, a stopped one saying so in words and drawing the plain dot
/// until then. It is the thread's one mark (operator decision 2026-12-06):
/// no other dot stands for its unread reply.
pub(super) fn thread_mark(state: DeskThreadState, reading: Reading) -> RowMark {
    match state {
        DeskThreadState::Asking => RowMark::Turn,
        DeskThreadState::Thinking => RowMark::Going,
        DeskThreadState::Waiting => RowMark::Waiting,
        DeskThreadState::Working => reading.mark(true).unwrap_or(RowMark::Waiting),
        DeskThreadState::Stopped => reading
            .mark(false)
            .map_or(RowMark::Quiet, |_| RowMark::Unread),
        DeskThreadState::Done => reading.mark(false).unwrap_or(RowMark::Quiet),
    }
}

/// What a thread holds for the operator to read; nothing by default. Its
/// bot's turn is judged as a session's own turn is, by the one rule both
/// follow (`StoppedTurn::to_read`), so a reply that only says the work went
/// on, or that a session's report woke, waits with that work. Beside it
/// stand the two things no session holds: a mission it recorded that closed,
/// and what was put to the operator by hand or by a failure.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Reading {
    turn: StoppedTurn,
    /// The end of its missions no window has shown.
    mission_end: StoppedTurn,
    /// The operator marked a reply unread, or a failure left a notice
    /// (`ThreadLine::mark_for_reading`): it stands whatever its turn says.
    marked: bool,
}

impl Reading {
    /// The mark to read, green when any of it finished; `None` with nothing
    /// to read now. `over_work` says a session or a mission of it works.
    fn mark(self, over_work: bool) -> Option<RowMark> {
        [self.turn, self.mission_end]
            .into_iter()
            .filter_map(|turn| turn.to_read(over_work))
            .max_by_key(|mark| *mark == RowMark::Done)
            .or_else(|| self.marked.then(|| RowMark::to_read(self.turn.verdict)))
    }
}

/// The mark thread `line` wears, and whether it is drawn read: its state's
/// ([`thread_mark`]), but for a question the operator read. That one steps
/// back under a reply to read that came after it, as a session's read
/// question does under a turn that ended (`docs/status-model/questions.md`,
/// A question laid on a row stays read): the thread wears the mark it would
/// without the question, and once that is read rests on the dimmed turn
/// again. `calls_now` says a 내 차례 line of it, its guest's included, is
/// still the operator's to take, which nothing steps over; `reading` is
/// nothing while 읽을 것 does not take the thread at all, so its mark and its
/// group are then what they are without a reply.
fn standing_mark(
    line: &ThreadLine,
    facts: &Facts,
    calls_now: bool,
    reading: Reading,
) -> (RowMark, bool) {
    let state = desk_thread_state(line, facts);
    if state != DeskThreadState::Asking || calls_now {
        return (thread_mark(state, reading), false);
    }
    let under = Facts {
        asks: false,
        ..*facts
    };
    match thread_mark(desk_thread_state(line, &under), reading) {
        mark @ (RowMark::Done | RowMark::Unread) => (mark, false),
        _ => (RowMark::Turn, true),
    }
}

/// A thread's state (D-11), first that holds: asking, thinking, waiting,
/// working for a mission it records that plans or runs, stopped, working
/// (a session it started at work, or what its bot left running), done. It asks while it puts up a 내 차례 line, read
/// from that line's own pick (`Facts::asks`) and from nothing else, so the
/// dot never asks what the thread does not show (with-hide/hide#3838); a
/// seat still opening waits: its agent thinks once it took the message.
pub(super) fn desk_thread_state(line: &ThreadLine, facts: &Facts) -> DeskThreadState {
    if facts.asks {
        DeskThreadState::Asking
    } else if facts.turn && !facts.loading {
        DeskThreadState::Thinking
    } else if facts.loading
        || line.line_since_ms.is_some()
        || line.can_go()
        || facts.owes
        || facts.guest_waits
    {
        DeskThreadState::Waiting
    } else if line.stopped == Some(crate::desk::thread_store::ThreadStopped::Failed)
        && line.reply_unread()
    {
        DeskThreadState::Stopped
    } else if facts.mission_running {
        // Its row stands for the mission on the lists (mission-147), which
        // runs on whatever stopped the thread's own agent.
        DeskThreadState::Working
    } else if facts.mission_halted
        || line.stopped.is_some()
        || facts.guest_unfinished
        || line.paused
        || line.cut_turn().is_some()
    {
        DeskThreadState::Stopped
    } else if facts.spawned_working || facts.behind || facts.left_running {
        DeskThreadState::Working
    } else {
        DeskThreadState::Done
    }
}

/// Whether thread `line` rests with its result to return: nothing of it goes
/// on but what a bot left running ([`Facts::behind`], [`Facts::left_running`]),
/// whatever it asks the operator.
pub(super) fn result_returns(line: &ThreadLine, facts: &Facts) -> bool {
    let facts = Facts {
        asks: false,
        behind: false,
        ..facts.of_turn()
    };
    desk_thread_state(line, &facts) == DeskThreadState::Done
}

fn blocked_words(
    reason: DeskThreadBlocked,
    language: crate::model::InterfaceLanguage,
) -> Option<&'static str> {
    use crate::model::InterfaceLanguage::{English, Japanese, Korean, SimplifiedChinese};
    let words = match reason {
        DeskThreadBlocked::SignedOut => [
            "Sign in to continue",
            "로그인하면 이어서 진행합니다",
            "ログインすると再開します",
            "登录后继续",
        ],
        DeskThreadBlocked::NotInstalled => [
            "Install the agent to continue",
            "에이전트를 설치하면 이어서 진행합니다",
            "エージェントをインストールすると再開します",
            "安装代理后继续",
        ],
        DeskThreadBlocked::AgentOff => [
            "Enable the agent to continue",
            "에이전트를 켜면 이어서 진행합니다",
            "エージェントを有効にすると再開します",
            "启用代理后继续",
        ],
        DeskThreadBlocked::NodeMissing | DeskThreadBlocked::InstallFailed => return None,
    };
    Some(
        words[match language {
            English => 0,
            Korean => 1,
            Japanese => 2,
            SimplifiedChinese => 3,
        }],
    )
}

/// Whether a 내 차례 line of a thread is still the operator's to take: its
/// own (`ask`) not read, or its guest's.
fn calls_now(facts: &Facts, ask: Option<&(DeskThreadAsk, Option<u64>)>) -> bool {
    facts.guest_calls || ask.is_some_and(|(_, read)| read.is_none())
}

/// Whether thread `row` is a line to read (mission-132 bot-reads): a session
/// whose parent is its bot, it stands there as a session's finished turn
/// does, with a reply no window has read, its mark the one to read
/// ([`standing_mark`]), the one decision its row, the lists and its bot's
/// dot read; a thread that asks stands in Needs You instead, and
/// one at work among the working.
fn reads_as_finished(row: &DeskThreadRow) -> bool {
    matches!(row.mark, RowMark::Done | RowMark::Unread)
}

/// The one place threads are counted (operator decision 2026-12-10, thread
/// #85): how many of the section's 내 차례 (`asking`), 읽을 것 (`reads`)
/// and 작업 중 (`active`) threads `counted` takes, every thread for the
/// section's head and one bot's for its own. Each thread stands in one of the
/// lists, so it counts once.
pub(super) fn desk_thread_counts(
    asking: &[u64],
    reads: &[u64],
    active: &[u64],
    counted: impl Fn(u64) -> bool,
) -> DeskThreadCounts {
    let count = |numbers: &[u64]| {
        let taken = numbers.iter().filter(|number| counted(**number)).count();
        u32::try_from(taken).unwrap_or(u32::MAX)
    };
    DeskThreadCounts {
        asking: count(asking),
        reads: count(reads),
        active: count(active),
    }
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
            // A seat opened ahead of a post with none sent yet is no work
            // of its thread's (mission-132).
            let loading = seat.turn.is_some() && seat.host.state == Some(DeskHostState::Starting);
            entry.turn |= seat.turn.is_some() || loading;
            entry.loading |= loading;
            entry.approval |= !seat.approvals.is_empty();
            entry.owed |= seat.refusal.is_some() || seat.untold.is_some();
            entry.left_running |= self
                .desk
                .threads
                .line(thread)
                .is_some_and(|line| left_running(line, &seat.running));
        }
        for (place, number) in self.desk_seat_line().into_iter().enumerate() {
            facts.entry(number).or_default().wait = u32::try_from(place + 1).ok();
        }
        // A card of a bot of another device stands in the thread itself.
        for line in self.desk.threads.lines() {
            if !line.away.is_empty() && self.desk_away_approval(line).is_some() {
                facts.entry(line.number).or_default().approval = true;
            }
        }
        // What their sessions do is the last pass's read (review S2), never
        // a read of the ledger for each caller.
        for (&number, spawned) in &self.desk.threads.spawned {
            let entry = facts.entry(number).or_default();
            entry.spawned_open = spawned.open;
            entry.spawned_working = spawned.working;
            entry.spawned_cancelled = spawned.cancelled;
        }
        for (number, running) in self.desk_running_by_thread() {
            facts.entry(number).or_default().running = running;
        }
        // What the sessions it started as their parent owe it (D-33).
        for number in self.desk_owed_threads() {
            let Some(line) = self.desk.threads.line(number) else {
                continue;
            };
            let entry = facts.entry(number).or_default();
            entry.sessions_owed = true;
            entry.owes = self.desk_owes(line) && self.desk_goes(line);
        }
        // A mission it conducts that still plans or runs keeps it at work,
        // whatever its Conductor's own turn does (mission-147).
        for line in self.desk.threads.lines() {
            if self.desk_mission_running(line.number) {
                let halted = self.halt_holds_thread(line.number);
                let facts = facts.entry(line.number).or_default();
                facts.mission_running = !halted;
                facts.mission_halted = halted;
            }
        }
        // Whether it asks is read off the one pick of its 내 차례 line, once
        // every other fact is in, so its state and its line never disagree
        // (review round 1, O2). Only a thread with a question of its own or
        // a fact above can ask.
        for line in self.desk.threads.lines() {
            let known = facts.get(&line.number).copied();
            if known.is_none()
                && line.waiting_asks().next().is_none()
                && line.verdict.is_none()
                && line.standing.is_empty()
                && line.queued == 0
                && self.desk_pending_result(line).is_none()
                && line.missions.is_empty()
            {
                continue;
            }
            if self
                .desk_thread_ask(line, &known.unwrap_or_default())
                .is_some()
            {
                facts.entry(line.number).or_default().asks = true;
            }
        }
        self.desk_join_participants(&mut facts);
        facts
    }

    /// Only the current Conductor holds a seat or represents running work.
    /// A recorded chip survives a takeover without keeping either right.
    pub(super) fn desk_mission_running(&self, number: u64) -> bool {
        self.missions.book.missions.iter().any(|mission| {
            matches!(
                mission.status,
                crate::missions::MissionStatus::Planning | crate::missions::MissionStatus::Running
            ) && self.conductor_thread(&mission.conductor.actor) == Some(number)
        })
    }

    /// A planning or running Conductor never yields its seat to the cap or
    /// memory total. A process exit or a deliberate stop still closes it.
    fn desk_keeps_seat(&self, number: u64) -> bool {
        self.desk_mission_running(number)
            || self
                .desk
                .threads
                .line(number)
                .is_some_and(|line| self.desk_goes(line))
    }

    /// Mission `mission` closed (done, waiting for its merges, or
    /// cancelled) from planning or running: its conducting thread is
    /// a line to read until a window shows it (operator decision 2026-12-11,
    /// mission-147), saved with the index. None while Hide Bot is off, when
    /// the mission is the operator's own row (D-35).
    pub(in crate::runtime) fn desk_note_mission_ended(&mut self, mission: &str) {
        if !self.desk.stored.settings.enabled {
            return;
        }
        let number = self
            .missions
            .book
            .get(mission)
            .and_then(|m| self.conductor_thread(&m.conductor.actor));
        let Some(number) = number else {
            return;
        };
        if !self
            .desk
            .threads
            .line_mut(number)
            .is_some_and(|line| line.note_mission_ended(mission))
        {
            return;
        }
        self.desk.threads.lines_changed(vec![number]);
        self.compose_desk_threads();
    }

    /// The work thread `thread`'s agent runs beside its own words: what it
    /// left in the background, as the record of the process its seat holds
    /// for it last said, and the subagents its running turn waits on, as that
    /// turn's calls say. None while no seat holds it, since the work ends
    /// with its process.
    fn desk_thread_running_work(&self, thread: u64) -> crate::model::DeskRunningWork {
        self.desk
            .seats
            .iter()
            .find(|(_, seat)| seat.thread == Some(thread))
            .map(|(_, seat)| {
                let turn = seat.turn.as_ref().filter(|turn| turn.thread == thread);
                super::seat::with_waited(
                    seat.running.clone(),
                    turn.map_or(&[], |turn| turn.waited.as_slice()),
                )
            })
            .unwrap_or_default()
    }

    /// Count live descendants by parent for both the thread row and bot
    /// card. They keep running when the thread or bot is deleted.
    pub(super) fn desk_running_by_thread(&self) -> HashMap<u64, u32> {
        let mut running = HashMap::<u64, u32>::new();
        let started = &self.hide_started;
        for work in &started.bot_work {
            if self.desk.threads.line(work.thread).is_some() {
                *running.entry(work.thread).or_default() += 1;
            }
        }
        running
    }

    /// The sessions `spawned` names as cards, by intent (D-28), in one pass
    /// over the ledger and the rows: the ledger's card, however old its
    /// spawn; past the ledger's marks, or once the pane it started in let
    /// it go, the card of the row its saved session runs in now, found by
    /// that session's identity and never by the pane it was saved from (a
    /// woken session comes back in another pane).
    pub(super) fn desk_thread_cards<'a>(
        &'a self,
        index: &CardIndex<'a>,
        spawned: impl IntoIterator<Item = &'a ThreadSpawned>,
    ) -> HashMap<String, ThreadCard<'a>> {
        let spawned: Vec<&ThreadSpawned> = spawned.into_iter().collect();
        if spawned.is_empty() {
            return HashMap::new();
        }
        let wanted: HashSet<&str> = spawned
            .iter()
            .map(|spawned| spawned.intent.as_str())
            .collect();
        let mut cards: HashMap<String, ThreadCard<'a>> = self
            .desk_cards_read(index, Some(&wanted))
            .into_iter()
            .map(|(card, row)| (card.id.clone(), ThreadCard { card, row }))
            .collect();
        let live = |card: &ThreadCard<'_>| card.row.is_some() || card.card.has_work();
        let saved: Vec<(&str, &NamedSession)> = spawned
            .iter()
            .filter(|spawned| !cards.get(&spawned.intent).is_some_and(live))
            .filter_map(|spawned| Some((spawned.intent.as_str(), spawned.session.as_ref()?)))
            .collect();
        if saved.is_empty() {
            return cards;
        }
        // A recorded session may outlive its spawn. A known parentless
        // start excluded by desk_spawns must not come back via its name.
        let ledger = self.delivery_state().ok();
        let independent: HashSet<_> = ledger
            .iter()
            .flat_map(|ledger| &ledger.spawns)
            .filter(|spawn| spawn.mode != crate::coordination::SpawnMode::Delegation)
            .map(|spawn| spawn.intent.as_str())
            .collect();
        let running = self.desk_sessions_running();
        for (intent, named) in saved {
            if independent.contains(intent) {
                continue;
            }
            let Some(row) = running.get(&named.session).copied() else {
                continue;
            };
            let mut card = self.desk_row_card(row, index);
            card.thread = index.threads.get(intent).copied();
            card.bot = card.thread.and_then(|thread| self.desk_thread_bot(thread));
            cards.insert(
                intent.to_owned(),
                ThreadCard {
                    card,
                    row: Some(row),
                },
            );
        }
        cards
    }

    /// The thread whose line started the session `row` runs (D-28), by the
    /// session that line keeps, whatever the cards' cap and the thread rows'
    /// window hold, and whatever the row's current owner (`bot_owner`) is:
    /// the record's first message is the task that thread's bot handed
    /// (operator 2026-12-04). One walk of the thread lines, bounded by
    /// [`MAX_THREADS`], for the one session a conversation is open on.
    pub(super) fn desk_thread_starting(
        &self,
        row: &crate::model::SidebarAgentSnapshot,
    ) -> Option<u64> {
        let session = self.row_session(row)?;
        self.desk
            .threads
            .lines()
            .find(|line| {
                line.spawned.iter().any(|spawned| {
                    spawned
                        .session
                        .as_ref()
                        .is_some_and(|named| named.session == session)
                })
            })
            .map(|line| line.number)
    }

    /// What one pass reads of the sessions every thread started: what each
    /// thread's sessions do, and the session each runs now.
    pub(super) fn desk_thread_sessions_read(
        &self,
        index: &CardIndex<'_>,
        files: &[DeskGlanceFile],
    ) -> ThreadSessionsRead {
        let lines = || self.desk.threads.lines();
        let cards = self.desk_thread_cards(index, lines().flat_map(|line| &line.spawned));
        let mut facts: BTreeMap<u64, SpawnedFacts> = BTreeMap::new();
        let mut made: BTreeMap<u64, super::made::Gather> = BTreeMap::new();
        let opened_at: HashMap<(&str, &str, &str), super::made::Opened> = index
            .displays
            .iter()
            .map(|((device, checkout), display)| {
                (
                    (device.as_str(), checkout.as_str(), display.id.as_str()),
                    (
                        display.agent_opened_unix_ms.unwrap_or_default(),
                        display.opened_stamp,
                    ),
                )
            })
            .collect();
        // A View the index does not hold (none: the cards and the bot's files
        // are read from it) would sort as the oldest.
        let opened = |output: &crate::model::DeskJobOutput| {
            output
                .device_id
                .as_deref()
                .zip(output.checkout.as_deref())
                .and_then(|(device, checkout)| {
                    opened_at
                        .get(&(device, checkout, output.id.as_str()))
                        .copied()
                })
                .unwrap_or_default()
        };
        let mut seen = Vec::new();
        let mut placed = Vec::new();
        let mut led = Vec::new();
        let mut child_work: BTreeMap<u64, ChildRead> = BTreeMap::new();
        for line in lines() {
            // The missions the line records come first, in the order they
            // were recorded, whether or not their Conductor still stands.
            let mut open = Vec::new();
            for id in &line.missions {
                if let Some(mission) = self
                    .snapshot
                    .missions
                    .items
                    .iter()
                    .find(|one| one.id == *id)
                {
                    made.entry(line.number)
                        .or_default()
                        .mission(id, mission.status.open());
                }
            }
            for mission in self.snapshot.missions.items.iter().filter(|m| {
                m.conductor
                    .thread
                    .as_ref()
                    .is_some_and(|t| t.thread == line.number)
            }) {
                if !line.missions.contains(&mission.id) {
                    led.push((line.number, mission.id.clone()));
                    made.entry(line.number)
                        .or_default()
                        .mission(&mission.id, mission.status.open());
                }
                if mission.status.open() {
                    open.push(mission.id.clone());
                }
            }
            let mut children = Vec::new();
            for spawned in &line.spawned {
                let Some(found) = cards.get(&spawned.intent) else {
                    continue;
                };
                made.entry(line.number)
                    .or_default()
                    .card(&found.card, found.row, opened);
                // The registered project its card names once it left the
                // seat line, recorded once and kept (D-14, B10): a session
                // that starts in no registered project names none, one
                // still waiting may be cancelled and go nowhere, and a card
                // that no longer names its project (removed from Hide)
                // takes nothing off the record.
                let started = !matches!(
                    found.card.state,
                    DeskJobState::Queued | DeskJobState::Cancelled
                );
                if started
                    && let Some(id) = &found.card.project.workspace_id
                    && !line.holds_project(id)
                {
                    placed.push((
                        line.number,
                        ThreadProject {
                            id: id.clone(),
                            label: found.card.project.label.clone(),
                        },
                    ));
                }
                // Its work is in progress as its own card reads its row
                // (`DeskJobActivity::of`, every parent's reading: its own
                // turn, or once that ended a wait it declared or the children
                // and subagents it still runs), or its start is not done
                // yet; a session merely open, at rest or asking, works
                // nothing, so its thread rests too (final.html 9, row 7).
                // Its place keeps the thread (`open`). While a result waits on
                // it, one whose device is not back since a start of Hide may
                // work: nobody can say that it rests.
                let unseen = line.reporting
                    && found.card.state == DeskJobState::Open
                    && found.card.disconnected
                    && found.row.is_none();
                let working = unseen
                    || matches!(
                        found.card.state,
                        DeskJobState::Queued | DeskJobState::Starting
                    )
                    || found
                        .row
                        .is_some_and(|row| DeskJobActivity::of(row) == DeskJobActivity::Working);
                let open = found.card.has_work();
                let cancelled = found.card.state == DeskJobState::Cancelled;
                if open || working || cancelled {
                    let entry = facts.entry(line.number).or_default();
                    entry.open |= open;
                    entry.working |= working;
                    entry.cancelled += u32::from(cancelled);
                }
                if let Some(child) = child_session(spawned, found, working) {
                    children.push(child);
                }
                // Its identity finds its row; where its record is read is a
                // chip's, so the index does not carry it a thousand times.
                if let Some(named) =
                    found
                        .row
                        .and_then(|row| self.desk_named_session(row))
                        .map(|named| NamedSession {
                            thread: None,
                            ..named
                        })
                    && spawned.session.as_ref() != Some(&named)
                {
                    seen.push((line.number, spawned.intent.clone(), named));
                }
            }
            let work = ChildRead {
                missions: self.desk_thread_open_missions(line, open),
                sessions: children_in_order(children),
            };
            if !work.is_empty() {
                child_work.insert(line.number, work);
            }
        }
        for file in files {
            if let Some(thread) = file.thread
                && self.desk.threads.line(thread).is_some()
            {
                made.entry(thread)
                    .or_default()
                    .file(file, opened(&file.output));
            }
        }
        let made = made
            .into_iter()
            .map(|(number, gather)| (number, gather.done()))
            .filter(|(_, made)| !made.is_empty())
            .collect();
        ThreadSessionsRead {
            facts,
            seen,
            placed,
            led,
            made,
            child_work,
        }
    }

    /// The missions of `open`, those thread `line` records that are still
    /// open, as its reply bar lists them: those that ask the operator
    /// first, the one that asked first first (`desk_thread_asking_missions`),
    /// then the newest.
    fn desk_thread_open_missions(&self, line: &ThreadLine, open: Vec<String>) -> Vec<String> {
        if open.is_empty() {
            return open;
        }
        let asking = self.desk_thread_asking_missions(line);
        let mut ordered: Vec<String> = asking
            .iter()
            .map(|(_, id)| *id)
            .filter(|id| open.iter().any(|one| one == id))
            .map(str::to_owned)
            .collect();
        for id in open.into_iter().rev() {
            if !ordered.contains(&id) {
                ordered.push(id);
            }
        }
        ordered
    }

    /// Takes a pass's read into the threads: the sessions each runs now are
    /// saved, and when what a thread's sessions do moved, its row moves and
    /// the section is composed again.
    pub(super) fn desk_take_thread_sessions(&mut self, read: ThreadSessionsRead) {
        // The catalog is read only for a line its cap judges by it.
        for (number, project) in &read.placed {
            self.desk_judge_fresh_for(*number, &project.id);
        }
        let placed = self
            .desk
            .threads
            .sessions_seen(read.seen, read.placed, &self.desk.projects);
        let led = self.desk_record_missions(read.led);
        let made = self.desk.threads.read_made(read.made);
        let child_work = self.desk.threads.read_child_work(read.child_work);
        if self.desk.threads.read_spawned(read.facts) || placed || led || made || child_work {
            self.compose_desk_threads();
        }
    }

    /// Records on each thread's line the missions its sessions conduct
    /// (`ThreadLine::record_mission`), saving the index once when any line
    /// changed; whether one did. A mission Hide no longer holds, or one
    /// that ended, is what a full line drops.
    pub(in crate::runtime) fn desk_record_missions(&mut self, led: Vec<(u64, String)>) -> bool {
        if led.is_empty() {
            return false;
        }
        let missions = &self.snapshot.missions.items;
        let finished = |id: &str| {
            missions
                .iter()
                .find(|one| one.id == id)
                .is_none_or(|one| !one.status.open())
        };
        let mut moved = false;
        for (number, id) in led {
            let Some(line) = self.desk.threads.line_mut(number) else {
                continue;
            };
            match line.record_mission(&id, finished) {
                Ok(true) => {
                    self.desk.threads.bump(number);
                    moved = true;
                }
                Ok(false) => {}
                Err(cap) => crate::diagnostic!(json!({
                    "component": "desk", "kind": "desk.thread_missions_full",
                    "thread": number, "mission": id, "cap": cap,
                })),
            }
        }
        if moved {
            self.desk.threads.save_index();
        }
        moved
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
    /// The agent thread `line`'s next turn runs on: the pick of the hotkey
    /// message that starts it, which its thread moves to then
    /// (`desk_hotkey_switch`), else its own.
    pub(super) fn desk_next_agent(&self, line: &ThreadLine) -> Option<crate::desk::AdapterId> {
        let body = self.desk.threads.body(line.number);
        let next = body.and_then(|body| {
            body.queued
                .iter()
                .find(|message| message.once)
                .or_else(|| body.queued.first().filter(|_| !line.paused))
        });
        next.and_then(|message| message.hotkey.as_ref()?.pick.as_ref()?.agent)
            .or(line.runs_next().0)
    }

    pub(super) fn desk_thread_blocked(&self, line: &ThreadLine) -> Option<DeskThreadBlocked> {
        // Another agent chosen for the next turn is read, not the stop the
        // old one left (mission-163 switch).
        let (agent, profile) = line.runs_next();
        let agent = agent?;
        let stopped = line.switch.is_none().then_some(line.stopped).flatten();
        match self.desk_agent_state(agent) {
            DeskAgentState::Off => Some(DeskThreadBlocked::AgentOff),
            DeskAgentState::CliMissing => Some(DeskThreadBlocked::NotInstalled),
            DeskAgentState::NodeMissing => Some(DeskThreadBlocked::NodeMissing),
            DeskAgentState::InstallFailed => Some(DeskThreadBlocked::InstallFailed),
            DeskAgentState::Ready
                if stopped == Some(crate::desk::thread_store::ThreadStopped::SignIn)
                    || self.desk_login_blocked(agent, profile) =>
            {
                Some(DeskThreadBlocked::SignedOut)
            }
            // A message fetches its adapter and waits for it (PRD
            // external-connections B44).
            DeskAgentState::Ready
            | DeskAgentState::Checking
            | DeskAgentState::NotFetched
            | DeskAgentState::Preparing => None,
        }
    }

    /// Records that thread `thread` worked in the catalog's project
    /// `workspace_id` (a file its bot opened there), once; its row moves
    /// when that is new.
    pub(super) fn desk_thread_worked_in(&mut self, thread: u64, workspace_id: &str) {
        if self
            .desk
            .threads
            .line(thread)
            .is_none_or(|line| line.holds_project(workspace_id))
        {
            return;
        }
        let Some(workspace) = self
            .catalog_workspaces()
            .find(|workspace| !workspace.unlisted && workspace.id == workspace_id)
        else {
            return;
        };
        let project = ThreadProject {
            id: workspace.id.clone(),
            label: workspace.label.clone(),
        };
        self.desk_judge_fresh_for(thread, &project.id);
        if self
            .desk
            .threads
            .record_project(thread, project, &self.desk.projects)
        {
            self.compose_desk_threads();
        }
    }

    /// Brings the one judge of what is gone up to the catalog before thread
    /// `thread`'s record decides by it, which only a line full at
    /// [`MAX_THREAD_PROJECTS`] without `project` does: the judge is otherwise
    /// taken on a publish, so with no window pulling one a project registered
    /// since would read gone and lose its place (review round 1, m2).
    fn desk_judge_fresh_for(&mut self, thread: u64, project: &str) {
        let judged = self.desk.threads.line(thread).is_some_and(|line| {
            line.projects.len() >= MAX_THREAD_PROJECTS && !line.holds_project(project)
        });
        if judged && self.desk_projects_moved() {
            self.compose_desk();
        }
    }

    /// Takes what the catalog lists of projects now into the one judge of
    /// what is gone ([`GoneProjects`]); whether it moved, which a removed or
    /// renamed project, one registered again or a device that came or went
    /// does. Its cost when nothing moved is one look-up per catalog project
    /// and no allocation, on every publish whose `rest` moved.
    pub(in crate::runtime) fn desk_projects_moved(&mut self) -> bool {
        if self.desk.projects.lists(self.catalog_workspaces()) {
            return false;
        }
        let listed: HashMap<String, String> = self
            .catalog_workspaces()
            .map(|workspace| (workspace.id.clone(), workspace.label.clone()))
            .collect();
        if listed == self.desk.projects.listed {
            return false;
        }
        self.desk.projects.listed = listed;
        true
    }

    /// The facts of thread `thread` alone.
    pub(super) fn desk_thread_facts_of(&self, thread: u64) -> Facts {
        self.desk_all_thread_facts()
            .get(&thread)
            .copied()
            .unwrap_or_default()
    }

    pub(super) fn desk_thread_row_of(&self, line: &ThreadLine, facts: &Facts) -> DeskThreadRow {
        let ask = self.desk_thread_ask(line, facts);
        let calls = self.desk_threads_call();
        let lists = calls && !self.automation_wakes(line.number);
        self.desk_thread_row_with_ask(line, facts, ask.as_ref(), (calls, lists))
    }

    /// Whether Hide Bot's threads call the operator. Off, Hide Bot calls no
    /// one (PRD bot-automation D-17): a thread's ask is drawn read and none
    /// of its lines stands on a list. Read once per composed section, and
    /// what follows the section (the bot tiles, this machine's scope, the
    /// notice list) reads the section rather than the switch.
    fn desk_threads_call(&self) -> bool {
        self.desk.stored.settings.enabled
    }

    /// What thread `line` holds for the operator to read. The end of a
    /// mission is a finished answer to them, unless every unread end is a
    /// cancel, which is a stop as a cut reply is.
    fn desk_thread_reading(&self, line: &ThreadLine) -> Reading {
        let ended = !line.ended_missions.is_empty();
        let finished = line.ended_missions.iter().any(|id| {
            self.snapshot
                .missions
                .items
                .iter()
                .find(|mission| mission.id == *id)
                .is_none_or(|mission| mission.status != crate::missions::MissionStatus::Cancelled)
        });
        let end = finished.then_some(StopVerdict::Finished);
        Reading {
            turn: StoppedTurn {
                unread: line.reply_unread(),
                verdict: line.newest_verdict(),
                answer: line.unread_answer(),
            },
            mission_end: StoppedTurn {
                unread: ended,
                verdict: end,
                answer: end,
            },
            marked: line.marked_unread(),
        }
    }

    /// Thread `line`'s row with the pick of its 내 차례 line made (`ask`),
    /// whether the threads call the operator (`calls`) and whether 읽을 것
    /// takes this one (`lists`): never while they do not call, nor while an
    /// automation's run goes on in it, whose reply is read when the run ends
    /// with it (`desk_automation_read`).
    fn desk_thread_row_with_ask(
        &self,
        line: &ThreadLine,
        facts: &Facts,
        ask: Option<&(DeskThreadAsk, Option<u64>)>,
        (calls, lists): (bool, bool),
    ) -> DeskThreadRow {
        let state = desk_thread_state(line, facts);
        let calls_now = calls_now(facts, ask);
        let reading = self.desk_thread_reading(line);
        let listed = if lists { reading } else { Reading::default() };
        let (mark, read) = standing_mark(line, facts, calls_now, listed);
        // What it asks now is to read whatever its work does.
        let over_work = match state {
            DeskThreadState::Asking => !calls_now && facts.work_moves(),
            DeskThreadState::Thinking | DeskThreadState::Waiting => facts.work_moves(),
            DeskThreadState::Working => true,
            DeskThreadState::Stopped | DeskThreadState::Done => false,
        };
        DeskThreadRow {
            number: line.number,
            bot: self.desk.bots.owner(line.bot.as_deref()).to_owned(),
            opener: line.opener.clone(),
            source: line.source,
            origin: line.origin,
            at_unix_ms: line.at_ms,
            last_at_unix_ms: line.last_at_ms,
            moved_at_unix_ms: line.last_at_ms,
            ended_at_unix_ms: line
                .ended_missions
                .iter()
                .filter_map(|id| {
                    self.snapshot
                        .missions
                        .items
                        .iter()
                        .find(|mission| mission.id == *id)?
                        .closed_at_unix_ms
                })
                .max(),
            operator_at_unix_ms: line.operator_at(),
            last_reply_at_unix_ms: line.last_reply_at_ms,
            agent: line
                .agent
                .or_else(|| self.desk_away_runs(line).and_then(|(agent, ..)| agent)),
            title: shown_title(line, self.agent_summary()),
            text: line.text.clone(),
            text_cut: line.text_cut,
            working_line: self.desk_working_line(line.number),
            files: line.files,
            attachments: line.attachments.clone(),
            preview: line.preview.clone(),
            summary: line.summary().map(str::to_owned),
            replies: line.replies,
            projects: line
                .projects
                .iter()
                .map(|project| self.desk.projects.named(&project.id, &project.label))
                .collect(),
            projects_cut: line.projects_cut,
            sessions: u32::try_from(line.spawned.len())
                .unwrap_or(u32::MAX)
                .saturating_sub(facts.spawned_cancelled),
            running: facts.running,
            ending: self.desk_thread_ending_of(line.number, facts),
            work: self.desk_thread_running_work(line.number),
            state,
            answering: self
                .desk_seats_in(line.number)
                .filter_map(|seat| self.desk.seats.get(seat))
                .any(|seat| seat.turn.is_some())
                || line.guests().any(|guest| {
                    let seat = self.desk.threads.line(guest.line);
                    !guest.owed.is_empty() || seat.is_some_and(ThreadLine::can_go)
                }),
            wait: (state == DeskThreadState::Waiting)
                .then_some(facts.wait)
                .flatten(),
            waiting_since_unix_ms: (state == DeskThreadState::Waiting)
                .then_some(line.line_since_ms)
                .flatten(),
            unread: reading.mark(over_work).is_some(),
            mark,
            // Off, Hide Bot calls no one: what a thread asks is drawn read.
            mark_read: mark == RowMark::Turn && (read || !calls),
            blocked: self.desk_thread_blocked(line),
            limit: self.desk_line_limit(line),
            stop_settled: state == DeskThreadState::Stopped
                && !line.unfinished()
                && !facts.guest_unfinished,
            made: self
                .desk
                .threads
                .made(line.number)
                .map(super::made::row_cut)
                .unwrap_or_default(),
            missions: line.missions.clone(),
            row_missions: row_missions(
                &self.desk.threads.child_work(line.number).missions,
                &line.ended_missions,
            ),
            child_work: shown_child_work(
                self.desk.threads.child_work(line.number),
                ask.filter(|_| state == DeskThreadState::Asking)
                    .and_then(|(ask, _)| match &ask.ask {
                        DeskThreadAskKind::Session { pane_id, .. } => Some(pane_id.as_str()),
                        _ => None,
                    }),
            ),
            asking_missions: self
                .desk_thread_asking_missions(line)
                .into_iter()
                .map(|(_, id)| id.to_owned())
                .collect(),
            stand: match ask.map(|(ask, _)| ask) {
                // What a session or a mission of the thread asks stands over
                // its box too; what Hide AI read into the last reply is
                // that reply's.
                Some(ask)
                    if matches!(
                        ask.ask,
                        DeskThreadAskKind::Session { .. } | DeskThreadAskKind::Mission { .. }
                    ) =>
                {
                    format!("{}/{}", line.stand(), ask.id)
                }
                _ => line.stand(),
            },
            rev: self.desk.threads.rev(line.number),
            lead: line.lead.clone(),
            in_room: super::in_room::row_in_room(line),
            participants: self.desk_thread_participants(line, facts, state),
            talk: super::talk::row_talk(line),
            device_bots: self.desk_thread_device_bots(line),
            reconnecting: self.desk_thread_reconnecting(line),
        }
    }

    /// The `desk_threads` section, replaced only when it changed; bodies no
    /// thread holds work for are let go after it.
    pub(in crate::runtime) fn compose_desk_threads(&mut self) {
        if self.desk.worker.is_none() {
            return;
        }
        self.desk_read_shown_threads();
        let facts = self.desk_all_thread_facts();
        let none = Facts::default();
        let fact = |number: u64| facts.get(&number).unwrap_or(&none);
        let threads = &self.desk.threads;
        // A deleted bot's threads leave every list at once (B28).
        let shown: Vec<&ThreadLine> = threads
            .listed()
            .filter(|line| !self.desk.bots.leaving(line.bot.as_deref()))
            .collect();
        // The center list's rows are counted among the threads a person
        // started in Hide; a source conversation rides in `sources` (E3).
        let listed = shown.iter().filter(|line| !line.lasting()).count();
        let newest = listed.saturating_sub(DESK_THREAD_ROWS);
        let total = shown.len();
        let mut rows = Vec::new();
        let mut live = Vec::new();
        let mut sources = Vec::new();
        let mut conversations = Vec::new();
        let mut at = 0;
        let mut states = Vec::with_capacity(total);
        let mut asks = Vec::new();
        let mut resting = Vec::new();
        let mut reads = Vec::new();
        let mut active = Vec::new();
        let calls = self.desk_threads_call();
        let waking = self.automation_waking();
        for line in shown.iter().copied() {
            let facts = fact(line.number);
            let ask = self.desk_thread_ask(line, facts);
            let lists = calls && !waking.contains(&line.number);
            let row = self.desk_thread_row_with_ask(line, facts, ask.as_ref(), (calls, lists));
            let calls_now = calls_now(facts, ask.as_ref());
            states.push((line.number, desk_thread_state(line, &facts.of_turn())));
            // Off, its ask and its unread reply stand on no list.
            let ask = ask.filter(|_| calls);
            // A thread stands in the sidebar's groups as a session's row
            // does, in one alone (operator decision 2026-12-10, thread #85):
            // its 내 차례 line (`asks`) and its line to read come before its
            // work, an asking thread's state being none of the working ones.
            // A bot's lasting conversation is the bot's own work and stands
            // there as a thread does, under the bot's name (operator
            // 2026-12-18): talked to in its room, the bot is at work, and a
            // reply that came while no window showed it is a line to read.
            let to_read = reads_as_finished(&row);
            // One group alone: a thread to read or whose turn is the
            // operator's rests no read question beside it.
            let rests = !to_read && !calls_now;
            if to_read {
                reads.push((row.read_since_unix_ms(), row.number));
            } else if matches!(
                row.state,
                DeskThreadState::Thinking | DeskThreadState::Waiting | DeskThreadState::Working
            ) {
                active.push(row.number);
            }
            match ask {
                Some((ask, None)) => asks.push(ask),
                Some((ask, Some(_))) if rests => resting.push(ask),
                Some(_) | None => {}
            }
            if line.is_conversation() {
                conversations.push(row);
                continue;
            }
            if line.lasting() {
                sources.push(row);
                continue;
            }
            // A guest's card stands in the thread it takes part in, with the
            // guest's face, answered on its own seat (PRD bot-to-bot-talk 5).
            for seat in line.guests().filter_map(|guest| threads.line(guest.line)) {
                let Some((mut ask, rest)) = self
                    .desk_thread_ask(seat, fact(seat.number))
                    .filter(|_| calls)
                else {
                    continue;
                };
                ask.asker = seat.lead.clone();
                match rest {
                    None => asks.push(ask),
                    Some(_) if rests => resting.push(ask),
                    Some(_) => {}
                }
            }
            if at >= newest {
                rows.push(row);
            } else {
                let works = has_work(line, facts) || facts.work_moves();
                if works || row.unread || row.state == DeskThreadState::Asking {
                    live.push((works, row));
                }
            }
            at += 1;
        }
        // A bot's Hide & Peek conversations, the one that moved last first;
        // past [`DESK_HOTKEY_ROWS`] a bot's older ones at rest leave the
        // section, still threads its room reads by number.
        sources.sort_by(|a: &DeskThreadRow, b: &DeskThreadRow| {
            (&a.bot, a.source, std::cmp::Reverse(a.last_at_unix_ms)).cmp(&(
                &b.bot,
                b.source,
                std::cmp::Reverse(b.last_at_unix_ms),
            ))
        });
        let mut kept: HashMap<String, usize> = HashMap::new();
        let mut sources_more: BTreeMap<String, u32> = BTreeMap::new();
        sources.retain(|row| {
            if row.source != Some(crate::model::DeskThreadSource::Hotkey) {
                return true;
            }
            let held = kept.entry(row.bot.clone()).or_default();
            *held += 1;
            let stays = *held <= crate::model::DESK_HOTKEY_ROWS
                || row.unread
                || matches!(
                    row.state,
                    DeskThreadState::Asking
                        | DeskThreadState::Thinking
                        | DeskThreadState::Waiting
                        | DeskThreadState::Working
                );
            if !stays {
                *sources_more.entry(row.bot.clone()).or_default() += 1;
            }
            stays
        });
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
        resting.sort_by_key(|ask| (ask.since_unix_ms, ask.thread));
        reads.sort_unstable();
        let by_number: HashMap<u64, DeskThreadState> = states.iter().copied().collect();
        if by_number != self.desk.thread_states {
            self.desk.thread_states = by_number;
            self.desk.thread_states_rev += 1;
        }
        // The threads that ask, each once: a guest's card is its thread's.
        let mut asked = HashSet::new();
        let asking: Vec<u64> = asks
            .iter()
            .map(|ask| ask.in_thread.unwrap_or(ask.thread))
            .filter(|thread| asked.insert(*thread))
            .collect();
        let reads: Vec<u64> = reads.into_iter().map(|(_, number)| number).collect();
        let counts = desk_thread_counts(&asking, &reads, &active, |_| true);
        let mut bots = self.desk_bot_threads(&asking, &reads, &active, newest);
        let mut checks = self.desk_checks(&facts);
        for bot in &mut bots {
            bot.checks = checks.remove(&bot.bot).unwrap_or_default();
        }
        for row in conversations {
            if let Some(bot) = bots.iter_mut().find(|bot| bot.bot == row.bot) {
                bot.conversation = Some(row);
            }
        }
        // Said once each time live rows start to be left out.
        let cut_before = self
            .snapshot
            .desk_threads
            .as_deref()
            .map_or(0, |section| section.live_more);
        if live_more > 0 && cut_before == 0 {
            crate::diagnostic!(json!({
                "component": "desk",
                "kind": "desk.live_rows_cut",
                "left_out": live_more,
            }));
        }
        let section = DeskThreadsSection {
            more: newest > 0,
            // Any thread's, a row left out of the section included (review
            // round 2, O4).
            unread: !reads.is_empty(),
            rows,
            live_rows: live.into_iter().map(|(_, row)| row).collect(),
            live_more,
            sources,
            sources_more,
            sweep_rev: threads.sweep_rev(),
            counts,
            asking,
            active,
            asks,
            resting,
            reads,
            unreadable: threads.unreadable(),
            bots,
        };
        self.desk.threads.waking = waking;
        self.desk.threads.stopped_automations = self.desk_automation_stops();
        // Arm a deadline only on the transition to a finished row. A
        // child's work may last much longer than its parent's last words.
        let now = crate::links::now_ms();
        let threads = &mut self.desk.threads;
        for &(number, _) in &states {
            if threads.line(number).is_some_and(|line| {
                threads.owes_result(line)
                    && !line.last_reply_cut
                    && result_returns(line, facts.get(&number).unwrap_or(&none))
                    && !threads.body(number).is_some_and(|body| {
                        let reply = line.last_reply.unwrap_or_default();
                        body.conversation.only_asked(reply)
                    })
            }) {
                threads
                    .results_due
                    .entry(number)
                    .or_insert_with(|| now.saturating_add(super::results::SETTLE_MS));
            } else {
                threads.results_due.remove(&number);
            }
        }
        if self.snapshot.desk_threads.as_deref() != Some(&section) {
            self.snapshot.desk_threads = Some(Arc::new(section));
            // The `@` menu's threads follow the section, not the next
            // refresh of the rows (review round 2, O5).
            let threads = self.desk_mention_threads();
            if let Some(mentions) = self
                .snapshot
                .desk_mentions
                .as_deref()
                .filter(|mentions| mentions.threads != threads)
            {
                let mut next = mentions.clone();
                next.threads = threads;
                self.snapshot.desk_mentions = Some(Arc::new(next));
            }
        }
        // A thread whose box is written in keeps its body for the seat its
        // box opens ahead (mission-132), at most the boxes written in.
        let keep = |number: u64| {
            self.desk
                .writing
                .holds(&super::preload::DeskBox::Thread(number))
                || self.desk.threads.line(number).is_some_and(|line| {
                    line.is_conversation()
                        || self.desk.threads.owes_result(line)
                        || has_work(line, fact(number))
                        || super::talk::owes(line)
                })
                // A guest's seat keeps its words while its thread does,
                // which hands it words (PRD bot-to-bot-talk 3).
                || self.desk.threads.line(number).and_then(ThreadLine::host_here).is_some_and(|host| {
                    self.desk.threads.line(host).is_some_and(|line| {
                        has_work(line, fact(host)) || super::talk::owes(line)
                    })
                })
                || self.automation_wakes(number)
                || self.desk_left_at_work(number)
        };
        let kept: Vec<u64> = self
            .desk
            .threads
            .bodies()
            .map(|body| body.number)
            .filter(|number| keep(*number))
            .collect();
        self.desk.threads.evict(|number| kept.contains(&number));
        self.desk_asked_moved();
        self.desk
            .at_work
            .store(self.desk_at_work(), std::sync::atomic::Ordering::SeqCst);
    }

    /// Whether a bot is at work on this machine: a turn under way, a card
    /// that waits, or work a turn left running that its agent's record names
    /// (ADR 0007, Lifetime). A seat at rest is none, whatever its process.
    fn desk_at_work(&self) -> bool {
        let mut seats = self.desk.seats.iter();
        seats.any(|(_, seat)| seat.busy() || seat.running.named())
    }

    /// The flag of [`Self::desk_at_work`] hided reads for its idle exit.
    pub(crate) fn bots_at_work(&self) -> Arc<std::sync::atomic::AtomicBool> {
        Arc::clone(&self.desk.at_work)
    }

    /// The newest threads but `thread`, which a new session of it is told
    /// of (D-04): each one's state, title and last reply's line, cut by the
    /// guide.
    /// Whether one of bot `bot`'s threads records project `id`, the record
    /// being the one owner of where a thread worked, a removed project too.
    pub(super) fn desk_bot_records_project(&self, bot: &str, id: &str) -> bool {
        self.desk
            .threads
            .listed()
            .any(|line| self.desk.bots.owner(line.bot.as_deref()) == bot && line.holds_project(id))
    }

    /// Opening a box and keeping its process must use the same brief; where
    /// the session answers is told with each turn (`hide_desk::Place`).
    pub(super) fn desk_box_bot(&self, of: &super::preload::DeskBox) -> super::seat::SeatBot {
        use super::preload::DeskBox;
        match of {
            DeskBox::Thread(thread) => self.desk_bot_seat(*thread),
            DeskBox::Post(bot) => self.desk_bot_seat_of(bot),
        }
    }

    /// What a new process opens with for box `of`'s next message in
    /// `profile`, the one place a turn's open and one opened ahead of it
    /// read it (mission-132, review round 1, O2): the conversation it
    /// carries, the bot's other threads it is told of, the session it loads
    /// and whether it is told the guide again, its launch, and what it takes
    /// from its bot. A bot's new post has no thread yet, so none of the
    /// first four but the other threads.
    pub(super) fn desk_opening(
        &self,
        of: &super::preload::DeskBox,
        agent: crate::desk::AdapterId,
        profile: Option<&str>,
    ) -> Opening {
        use super::preload::DeskBox;
        let line = match of {
            DeskBox::Thread(thread) => self.desk.threads.parts(*thread),
            DeskBox::Post(_) => None,
        };
        let recent = match of {
            DeskBox::Thread(thread) => self.desk_recent_threads(*thread),
            DeskBox::Post(bot) => self.desk_bot_recent_threads(bot, None),
        };
        let bot = self.desk_box_bot(of);
        let guide = if line.is_some_and(|(line, _)| line.is_conversation()) {
            bot.brief
                .conversation_digest(bot.memory.as_ref().map(|m| m.memory.id.as_str()))
        } else {
            hide_desk::instructions_digest()
        };
        let (carried, resume, retell, known) = match line {
            Some((line, body)) => {
                // Another agent chosen for the thread opens a new session of
                // its own with the handover; the old session stays the
                // line's until that one opened (mission-163 switch).
                let switching = line
                    .switch
                    .as_ref()
                    .is_some_and(|switch| switch.agent == Some(agent));
                let resume = line.session.clone().filter(|_| !switching);
                (
                    // A branch alone brings a prefix from another thread. The
                    // seat reads its own words only after a fresh session opens.
                    if body.conversation.items.is_empty() && body.conversation.archive.empty() {
                        body.conversation.initial.clone()
                    } else {
                        None
                    },
                    resume.clone(),
                    resume.is_some() && line.guide.as_deref() != Some(guide.as_str()),
                    line.profile_name.clone().filter(|_| !switching),
                )
            }
            None => (None, None, false, None),
        };
        Opening {
            guide,
            carried,
            recent,
            resume,
            retell,
            request: Box::new(self.desk_launch_request(agent, profile, known.as_deref())),
            bot: Box::new(bot),
        }
    }

    pub(super) fn desk_recent_threads(&self, thread: u64) -> hide_desk::Recent {
        // A bot's own threads alone: another bot's are not its to recall
        // (PRD Hide Bot 2 D-06).
        match self.desk.threads.line(thread) {
            // The latest titles and previews could repeat words placed after
            // a draft's starting message, outside the prefix it was given.
            Some(line)
                if (line.origin.is_some() && !line.head_is_start)
                    || self
                        .desk
                        .threads
                        .body(thread)
                        .is_some_and(|b| b.conversation.topic().is_some()) =>
            {
                hide_desk::Recent::default()
            }
            // A thread runs as its seat's bot as recorded, which recalls its
            // own room's threads, a guest the room it comes from (PRD
            // bot-to-bot-talk); a deleted bot's recalls none.
            Some(line) => self.desk_bot_recent_threads(
                line.seat_bot().unwrap_or(crate::desk::bots::DEFAULT_BOT),
                Some(thread),
            ),
            None => hide_desk::Recent::default(),
        }
    }

    /// The threads a new session of bot `bot` is told of, but `except`'s own
    /// (a new post's process opens before its thread is made, mission-132).
    pub(super) fn desk_bot_recent_threads(
        &self,
        bot: &str,
        except: Option<u64>,
    ) -> hide_desk::Recent {
        if self.desk.bots.unreadable.is_some() || self.desk.bots.list.get(bot).is_none() {
            return hide_desk::Recent::default();
        }
        let facts = self.desk_all_thread_facts();
        let none = Facts::default();
        let others: Vec<&ThreadLine> = self
            .desk
            .threads
            .history(bot)
            .filter(|line| Some(line.number) != except)
            .rev()
            .take(hide_desk::RECENT_THREADS + 1)
            .collect();
        let threads = others
            .iter()
            .take(hide_desk::RECENT_THREADS)
            .map(|line| {
                let state = desk_thread_state(line, facts.get(&line.number).unwrap_or(&none));
                hide_desk::RecentThread {
                    number: line.number,
                    state: serde_json::to_value(state)
                        .ok()
                        .and_then(|state| state.as_str().map(str::to_owned))
                        .unwrap_or_default(),
                    title: shown_title(line, self.agent_summary()),
                    result: line.summary().map(str::to_owned).or_else(|| {
                        line.preview.as_ref().map(|preview| match preview {
                            DeskThreadPreview::Text { text } => {
                                text.lines().next().unwrap_or_default().to_owned()
                            }
                            DeskThreadPreview::Job { .. } => "started a session".to_owned(),
                            DeskThreadPreview::Handed { name, line } => format!("{name}: {line}"),
                        })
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
    /// machine's scope (D-29, B54), and those that hold a finished reply not
    /// read, each its own line to read there as a session's finished turn
    /// (mission-132 bot-reads); none while Hide Bot is off.
    pub(in crate::runtime) fn publish_desk_asks(&mut self) -> bool {
        // The section holds no ask or reply to read while Hide Bot is off
        // (`desk_threads_call`).
        let section = self.snapshot.desk_threads.as_deref();
        let asks: Vec<u64> = section
            .map(|section| section.asks.iter().map(|ask| ask.thread).collect())
            .unwrap_or_default();
        let reads: Vec<u64> = section
            .map(|section| section.reads.clone())
            .unwrap_or_default();
        let node = self.node.as_str();
        let by_device = |lines: Vec<u64>| {
            let mut by_device = std::collections::BTreeMap::new();
            if !lines.is_empty() {
                by_device.insert(node.to_owned(), lines);
            }
            by_device
        };
        let (asks, reads) = (by_device(asks), by_device(reads));
        self.agent_scope_cache.note_desk_asks(asks, reads) && self.refresh_agent_scopes()
    }

    /// The 내 차례 line thread `line` puts up (D-29), and the item the
    /// operator read if it rests. Its agent's own question first while the
    /// operator has not read it; then a card that waits, until allowed or
    /// refused; then its sessions' call that waits on a person now (a
    /// person's step, a prompt or a letter while the thread cannot move);
    /// then its own question read, under which what its turns left open of
    /// its sessions is its agent's to take up (B18); then its sessions' call
    /// left open at rest; then the question it holds
    /// ([`Self::desk_thread_held_question`]). A call stays until answered,
    /// read or not; a question is in Needs You until read and rests in the
    /// 태스크 list's 쉬는 중 once read, as a session's does
    /// (`agent_group_for`). A question the operator folded is none of these.
    /// Hide's own question for using the screen stays as a call does, read
    /// or not, until answered (`BotThreadScreenAsks`): its agent waits on it,
    /// stopped, and it is a permission no screen may miss (Conductor,
    /// verify O-V5).
    pub(super) fn desk_thread_ask(
        &self,
        line: &ThreadLine,
        facts: &Facts,
    ) -> Option<(DeskThreadAsk, Option<u64>)> {
        let question = self
            .desk_thread_held_question(line, facts)
            .map(|(ask, read)| {
                let read = read.filter(|_| ask.screen.is_none());
                (ask, read)
            });
        let own = line.open_ask().is_some();
        if own && question.as_ref().is_some_and(|(_, read)| read.is_none()) {
            return question;
        }
        if let Some(ask) = self.desk_thread_approval(line, facts) {
            return Some((ask, None));
        }
        if let Some(ask) = self.desk_thread_blocked_ask(line, facts) {
            return Some((ask, None));
        }
        // A mission its session conducts asks: the thread's line is where
        // that call stands in 내 차례 (with-hide/hide#3802), until the
        // mission asks nothing, answered on the mission.
        if let Some((since, kind)) = self.desk_thread_mission_asks(line).into_iter().next() {
            return Some((
                self.desk_thread_ask_line(line, facts, since, since, kind),
                None,
            ));
        }
        if let Some(call) = self
            .desk_session_call(line, facts)
            .filter(|call| call.now || !own)
        {
            let kind = self.desk_session_call_kind(call.of);
            let ask = self.desk_thread_ask_line(line, facts, call.since_ms, call.since_ms, kind);
            return Some((ask, None));
        }
        question
    }

    /// The card that waits in thread `line`: one of its own seat, else one
    /// of a bot of another device that works for it. Its guest's stands on
    /// the guest seat's line (`in_thread`), so a card waiting there leaves
    /// this thread's other asks standing (PRD bot-to-bot-talk 5).
    pub(super) fn desk_thread_approval(
        &self,
        line: &ThreadLine,
        facts: &Facts,
    ) -> Option<DeskThreadAsk> {
        if facts.approval
            && let Some(approval) = self
                .desk
                .seats
                .of(line.number)
                .and_then(|seat| self.desk.seats.get(seat)?.approvals.first())
        {
            let kind = DeskThreadAskKind::Approval {
                card: approval.card,
            };
            return Some(self.desk_thread_ask_line(
                line,
                facts,
                approval.item,
                approval.since_ms,
                kind,
            ));
        }
        let (bot, item, since_ms, card) = self.desk_away_approval(line)?;
        let kind = DeskThreadAskKind::Approval { card };
        Some(DeskThreadAsk {
            device_bot: self.desk_line_device_bot(line, Some(&bot)),
            asker: Some(bot),
            ..self.desk_thread_ask_line(line, facts, item, since_ms, kind)
        })
    }

    /// What holds up work that waits in thread `line` and only the operator
    /// ends: its agent signed out, off or not installed.
    pub(super) fn desk_thread_blocked_ask(
        &self,
        line: &ThreadLine,
        facts: &Facts,
    ) -> Option<DeskThreadAsk> {
        if line.queued == 0 && self.desk_pending_result(line).is_none() && !self.desk_owes(line) {
            return None;
        }
        let blocked = self.desk_thread_blocked(line)?;
        let words = blocked_words(blocked, self.interface_language())?;
        // Keep the first waiting message's key as further words queue.
        let item = self
            .desk
            .threads
            .body(line.number)
            .and_then(|b| b.queued.first())
            .map(|m| m.id)
            .or_else(|| self.desk_pending_result(line))
            .unwrap_or(line.at_ms);
        let kind = DeskThreadAskKind::Bot { line: words.into() };
        Some(self.desk_thread_ask_line(line, facts, item, line.at_ms, kind))
    }

    /// The missions thread `line` records that ask the operator now, by
    /// when each first asked, the one that asked first first, none the
    /// operator put away (with-hide/hide#3802): the one choice its row
    /// (`asking_missions`), its 내 차례 line and the missions' own lines
    /// read.
    pub(super) fn desk_thread_asking_missions<'a>(
        &'a self,
        line: &'a ThreadLine,
    ) -> Vec<(u64, &'a str)> {
        let mut asking: Vec<(u64, &str)> = self
            .snapshot
            .missions
            .items
            .iter()
            .filter(|m| {
                m.conductor
                    .thread
                    .as_ref()
                    .is_some_and(|t| t.thread == line.number)
            })
            .filter(|mission| !self.mission_put_away(mission))
            .filter_map(|mission| Some((mission.asks.first()?.since_unix_ms, mission.id.as_str())))
            .collect();
        asking.sort();
        asking
    }

    /// What each mission thread `line` records asks the operator now, the
    /// one that asked first first, by when it asked, with its decision's
    /// words, none for a gate, a merge or a raise.
    pub(super) fn desk_thread_mission_asks(
        &self,
        line: &ThreadLine,
    ) -> Vec<(u64, DeskThreadAskKind)> {
        self.desk_thread_asking_missions(line)
            .into_iter()
            .filter_map(|(since, id)| {
                let mission = self
                    .snapshot
                    .missions
                    .items
                    .iter()
                    .find(|one| one.id == id)?;
                let decision = mission.asks.first().is_some_and(|ask| {
                    ask.kind == crate::runtime::mission_asks::MissionAskKind::Decision
                });
                Some((
                    since,
                    DeskThreadAskKind::Mission {
                        mission: mission.id.clone(),
                        title: mission.title.clone(),
                        line: mission.decision.clone().filter(|_| decision),
                    },
                ))
            })
            .collect()
    }

    /// The missions Hide Bot's threads call the operator for now: every
    /// mission that asks of a thread whose line stands in 내 차례, which
    /// their own line leaves to the thread; none while Hide Bot is off,
    /// which lists no ask.
    pub(in crate::runtime) fn desk_thread_called_missions(&self) -> HashSet<String> {
        self.snapshot
            .desk_threads
            .as_deref()
            .into_iter()
            .flat_map(|section| &section.asks)
            .flat_map(|ask| ask.missions.iter().cloned())
            .collect()
    }

    /// Writes the operator's answer to mission `answer.mission` into the
    /// conversation of the thread that conducts it now, once, at this
    /// moment, so it stands in time order among the thread's items
    /// (mission-149); a thread that only records the mission, as one that
    /// handed it off before (PRD bot-thread-conductor D-14), gets none. A
    /// thread whose body is away holds it on its line, and the body is read
    /// in to draw it. The line makes nothing unread, since the operator made
    /// it; the answer is the thread's next turn's input
    /// (`desk_mission_inputs`, D-18).
    pub(in crate::runtime) fn desk_note_mission_answer(
        &mut self,
        answer: crate::desk::thread_store::MissionAnswerToDraw,
    ) {
        let Some(number) = self
            .missions
            .book
            .get(&answer.mission)
            .and_then(|mission| self.conductor_thread(&mission.conductor.actor))
        else {
            return;
        };
        if let Some(body) = self.desk.threads.body_mut(number) {
            if body.conversation.items.iter().any(|item| {
                matches!(item,
                crate::model::DeskItem::MissionAnswer{mission,key,at_ms,..}
                if mission==&answer.mission && *key==answer.key && *at_ms==answer.at_ms)
            }) {
                return;
            }
            let id = body.conversation.next_id();
            body.conversation.push(answer.item(id));
            self.desk.threads.changed(number);
        } else {
            let Some(line) = self.desk.threads.line_mut(number) else {
                return;
            };
            if line.answers_to_draw.contains(&answer) {
                return;
            }
            if line.hold_answer(answer) {
                crate::diagnostic!(json!({
                    "component": "desk", "kind": "desk.mission_answer_to_draw_dropped",
                    "thread": number, "cap": crate::desk::thread_store::ANSWERS_TO_DRAW,
                }));
            }
            self.desk.threads.line_changed(number);
        }
        self.request_republish();
        self.desk_load_owed_bodies();
        self.compose_desk_threads();
    }

    /// Composes the threads again when an automation's run began or ended in
    /// one, or an automation stopped for a person or goes on again: 읽을 것
    /// takes no reply of a run that goes on, `확인할 것` holds a stopped one,
    /// and how a run ends (answered, failed, stopped, its time skipped) is
    /// the automations' record, no event of Hide Bot's. Run as every publish
    /// reads the automations, before their lines are laid.
    pub(in crate::runtime) fn refresh_desk_runs(&mut self) {
        if self.automation_waking() != self.desk.threads.waking
            || self.desk_automation_stops() != self.desk.threads.stopped_automations
        {
            self.compose_desk_threads();
        }
    }

    /// Composes the threads again when what the missions they record ask
    /// moved (with-hide/hide#3802): a mission's question is no event of
    /// Hide Bot's, so the threads would not read it otherwise. Run after
    /// the mission views and before their own lines are laid.
    pub(in crate::runtime) fn refresh_desk_mission_calls(&mut self) {
        let calls: Vec<(u64, String, u64)> = self
            .desk
            .threads
            .lines()
            .flat_map(|line| {
                self.desk_thread_asking_missions(line)
                    .into_iter()
                    .map(move |(since, id)| (line.number, id.to_owned(), since))
            })
            .collect();
        if calls != self.desk.threads.mission_calls {
            self.desk.threads.mission_calls = calls;
            self.compose_desk_threads();
        }
    }

    /// The question thread `line` holds for the operator, read or not, and
    /// the item a read goes through once read (final.html 4): its agent's
    /// own while it waits, else a session's ask Hide AI read, else a reply
    /// Hide AI read as one, an unread one before a read one; never one the
    /// operator folded, nor a card that waits or a session's call, which
    /// stand before it. The one pick its 내 차례 line, its `확인할 것`, a
    /// fold and its agent's list read.
    pub(super) fn desk_thread_held_question(
        &self,
        line: &ThreadLine,
        facts: &Facts,
    ) -> Option<(DeskThreadAsk, Option<u64>)> {
        if let Some(own) = line.open_ask() {
            let kind = DeskThreadAskKind::Bot { line: own.line() };
            let read = Some(own.item).filter(|item| line.question_read(Some(*item)));
            return Some((
                self.desk_thread_ask_line(line, facts, own.item, own.at_ms, kind),
                read,
            ));
        }
        let session = self
            .desk_session_question(line, facts)
            .map(|(call, reply)| {
                let kind = self.desk_session_call_kind(call.of);
                let ask =
                    self.desk_thread_ask_line(line, facts, call.since_ms, call.since_ms, kind);
                (ask, reply.filter(|_| line.question_read(reply)))
            });
        let verdict = line
            .open_question()
            .map(|question| self.desk_prose_ask(line, facts, question));
        match (session, verdict) {
            (Some(session), Some(verdict)) if session.1.is_some() && verdict.1.is_none() => {
                Some(verdict)
            }
            (Some(session), _) => Some(session),
            (None, verdict) => verdict,
        }
    }

    /// A question Hide AI read in a reply of thread `line` as it stands, and
    /// the reply once the operator read it in the thread itself: one its bot
    /// told in the main conversation was told there before Hide AI read it as
    /// a question, so it still calls.
    pub(super) fn desk_prose_ask(
        &self,
        line: &ThreadLine,
        facts: &Facts,
        question: crate::desk::thread_store::StandingQuestion,
    ) -> (DeskThreadAsk, Option<u64>) {
        let kind = DeskThreadAskKind::Question {
            line: question.line,
        };
        (
            self.desk_thread_ask_line(line, facts, question.reply, question.at_ms, kind),
            Some(question.reply).filter(|reply| line.operator_read(*reply)),
        )
    }

    /// The line of thread `line` an ask named after `item` stands as.
    pub(super) fn desk_thread_ask_line(
        &self,
        line: &ThreadLine,
        facts: &Facts,
        item: u64,
        since_unix_ms: u64,
        ask: DeskThreadAskKind,
    ) -> DeskThreadAsk {
        // Its agent's own question, when the line is one: a line that only
        // words what holds the thread up (`desk_thread_blocked_ask`) names
        // no card of its agent's.
        let own = matches!(ask, DeskThreadAskKind::Bot { .. })
            .then(|| line.waiting_ask(item))
            .flatten();
        let asker = own
            .and_then(|own| own.by.clone())
            .or_else(|| line.lead.clone());
        DeskThreadAsk {
            id: ask_id(line.number, item),
            thread: line.number,
            bot: self.desk.bots.owner(line.bot.as_deref()).to_owned(),
            title: shown_title(line, self.agent_summary()),
            since_unix_ms,
            ask,
            menu: crate::model::DeskThreadAskMenu {
                replies: line.replies,
                unread: line.unread(),
                running: facts.running,
                ending: self.desk_thread_ending_of(line.number, facts),
            },
            missions: self
                .desk_thread_asking_missions(line)
                .into_iter()
                .map(|(_, id)| id.to_owned())
                .collect(),
            screen: own.and_then(|own| own.screen.clone()),
            more: super::talk::more_stands(line),
            device_bot: self.desk_line_device_bot(line, asker.as_deref()),
            asker,
            in_thread: line.host_here(),
            lost: own.and_then(|own| own.lost),
        }
    }

    /// The question thread `line` holds for the operator, read or not
    /// ([`Self::desk_thread_held_question`]): what `×` folds and its
    /// agent's list reads.
    pub(super) fn desk_thread_question(
        &self,
        line: &ThreadLine,
        facts: &Facts,
    ) -> Option<DeskThreadAsk> {
        self.desk_thread_held_question(line, facts)
            .map(|(ask, _)| ask)
    }

    /// What stands over thread `line`'s box (`확인할 것`): its one 내 차례
    /// pick ([`Self::desk_thread_ask`]), the value its state reads, so the
    /// thread never asks with nothing in it to answer (with-hide/hide#3838);
    /// whether `×` folds it, which the question it holds
    /// ([`Self::desk_thread_question`]) and a session's call both do, while
    /// a card that waits and a mission's question stand until answered; and
    /// that held question under the pick whenever the pick is another ask.
    pub(super) fn desk_thread_page_question(
        &self,
        line: &ThreadLine,
        facts: &Facts,
    ) -> PageQuestion {
        let held = self.desk_thread_question(line, facts);
        let Some((ask, _)) = self.desk_thread_ask(line, facts) else {
            return PageQuestion::default();
        };
        // The pick is the held question itself, not one that only shares
        // its id (a session's call is named by when it asked).
        let is_held = held.as_ref() == Some(&ask);
        let folds = is_held || matches!(ask.ask, DeskThreadAskKind::Session { .. });
        PageQuestion {
            question: Some(ask),
            folds,
            held: held.filter(|_| !is_held),
        }
    }

    /// Whether the question or session call thread `line` named after `item`
    /// still stands: its agent's own, a reply Hide AI read as one, or a
    /// session's ask or letter. A fold of one that no longer does is finished,
    /// and goes first at the cap.
    pub(super) fn desk_thread_question_stands(&self, line: &ThreadLine, item: u64) -> bool {
        line.waiting_ask(item).is_some()
            || line.stop_since() == Some(item)
            || self.automation_stopped_at(line.number) == Some(item)
            || line
                .prose_questions()
                .any(|question| question.reply == item)
            || self.desk_session_ask_stands(line.number, item)
    }

    /// The one place that decides what goes to an agent next, read after
    /// every event and every report (D-09): for each thread, oldest in the
    /// seat line first, the first of its waiting messages goes once nothing
    /// stands before it (no turn or refusal in its seat, its line not
    /// stopped, its agent ready, Hide Bot on). A thread in a seat starts it
    /// there; one without takes a free or quiet seat, or stands in the seat
    /// line until one is. A seat opened ahead of a post is kept to its box
    /// first, and the boxes written in open theirs last, in the room the
    /// messages left (mission-132, `preload.rs`).
    pub(super) fn desk_dispatch(&mut self) -> bool {
        let settled = self.desk_handing_settle()
            | self.desk_given_back_settle()
            | self.desk_ended_runs_leave();
        // Nor does anything go before the bots of the rooms this Hide took
        // over have their seats (`take_over.rs`).
        if !self.desk.stored.settings.enabled
            || self.desk.worker.is_none()
            || !self.desk.taken.0.is_empty()
        {
            return settled;
        }
        let mut changed = settled | self.desk_preloads_settle();
        // What a talk between bots owes a guest, a room's bot or the thread's
        // lead is handed before anything goes (PRD bot-to-bot-talk 3).
        changed |= self.desk_talk_hand_owed();
        changed |= self.desk_talk_hand_rooms();
        changed |= self.desk_talk_tell();
        // Work of a bot of another device that went is asked about once its
        // thread holds no other question (PRD bot-other-device).
        changed |= self.desk_away_ask_lost();
        // So is a turn an end of Hide cut (`cut.rs`).
        changed |= self.desk_cut_asks();
        changed |= self.desk_fit_seats();
        changed |= self.desk_tell_refusals();
        // A line that can no longer go (its messages taken out) leaves the
        // seat line, so its place and its waiting state never outlive what
        // it waited with.
        let left: Vec<u64> = self
            .desk
            .threads
            .lines()
            .filter(|line| line.line_since_ms.is_some() && !self.desk_goes(line))
            .map(|line| line.number)
            .collect();
        for number in left {
            if let Some(line) = self.desk.threads.line_mut(number) {
                line.line_since_ms = None;
                self.desk.threads.line_changed(number);
                changed = true;
            }
        }
        self.desk_read_going_bodies();
        // A turn that waits for an adapter not in place fetches it, whatever
        // it waits with: a message placed before the agents were looked at or
        // before an update moved the pin, or what its sessions owe it. A
        // failed fetch is not `NotFetched`, so this never fetches in a loop.
        let unfetched: Vec<_> = self
            .desk
            .threads
            .lines()
            .filter(|line| self.desk_goes(line))
            .filter(|line| self.desk.threads.body(line.number).is_some())
            .filter_map(|line| Some((line.number, self.desk_next_agent(line)?)))
            .filter(|(_, agent)| self.desk_agent_state(*agent) == DeskAgentState::NotFetched)
            .collect();
        for (number, agent) in unfetched {
            self.desk_fetch_adapter(number, agent);
            changed = true;
        }
        let mut wanting: Vec<_> = self
            .desk
            .threads
            .lines()
            .filter(|line| self.desk_goes(line))
            .filter(|line| self.desk.threads.body(line.number).is_some())
            .filter(|line| {
                self.desk_next_agent(line)
                    .is_some_and(|agent| self.desk_agent_state(agent) == DeskAgentState::Ready)
            })
            .map(|line| {
                (
                    !(line.is_conversation() || self.desk_mission_running(line.number)),
                    line.line_since_ms.unwrap_or(u64::MAX),
                    line.number,
                )
            })
            .collect();
        wanting.sort_unstable();
        for (ordinary, _, number) in wanting {
            let seat = match self.desk.seats.of(number) {
                Some(seat) => seat,
                None if !ordinary => {
                    // A conversation or a Conductor can always open a seat.
                    let seat = self.desk.seats.empty();
                    self.desk_seat_take(seat, number);
                    seat
                }
                None => {
                    let keeps = |thread| self.desk_keeps_seat(thread);
                    let cap = self.desk.stored.settings.threads_cap;
                    match self
                        .desk
                        .seats
                        .free(cap, keeps, |n| self.desk.threads.exempt(n))
                    {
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
        changed |= self.desk_preloads_open();
        changed |= self.desk_open_models();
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
    /// it up and its process ends first (D-08), so the thread that took it
    /// opens its own session with the recent threads and what it carried
    /// (review round 2, S1); the thread leaves the seat line.
    fn desk_seat_take(&mut self, seat: usize, number: u64) {
        // A seat named past the others opens here (mission-135).
        self.desk.seats.opened(seat);
        let Some((before, preload)) = self
            .desk
            .seats
            .get(seat)
            .map(|held| (held.thread, held.preload.is_some()))
        else {
            return;
        };
        // A bot's box's seat opened ahead of a new post is another's
        // process too (mission-132).
        if before.is_some_and(|before| before != number) || (preload && before.is_none()) {
            self.desk_seat_close(seat, Close::IdleTaken);
        }
        let Some(taken) = self.desk.seats.get_mut(seat) else {
            return;
        };
        taken.thread = Some(number);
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

    /// Closes the seats the cap or the memory every seat holds no longer
    /// leaves room for, the quietest first (D-07, B27, B28): the one place a
    /// seat closes for either. A busy seat is never closed; it closes after
    /// its work, since this is read again after every report.
    fn desk_fit_seats(&mut self) -> bool {
        let mut changed = false;
        loop {
            let keeps = |thread| self.desk_keeps_seat(thread);
            let cap = self.desk.stored.settings.threads_cap;
            let Some((seat, why)) = self
                .desk
                .seats
                .to_close(cap, keeps, |n| self.desk.threads.exempt(n))
            else {
                return changed;
            };
            self.desk_seat_close(seat, why);
            changed = true;
        }
    }

    /// Closes seat `seat` for `why`: its process ends, a turn under way
    /// stops and its cards close (only Labs off closes a busy seat), and its
    /// thread gives the seat up without stopping, so its next message takes
    /// a seat again and loads its session (D-08, D-19).
    pub(super) fn desk_seat_close(&mut self, seat: usize, why: Close) {
        let Some((thread, untold, preload)) = self.desk.seats.get(seat).map(|held| {
            (
                held.thread,
                held.untold.is_some(),
                held.preload.as_ref().map(|preload| preload.for_box.clone()),
            )
        }) else {
            return;
        };
        self.end_desk_process(seat);
        if let Some(held) = self.desk.seats.get_mut(seat) {
            held.thread = None;
            held.quiet_since_ms = 0;
        }
        if thread.is_none() && preload.is_none() {
            return;
        }
        crate::diagnostic!(json!({
            "component": "desk",
            "kind": "desk.seat_closed",
            "seat": seat,
            "thread": thread,
            // A bot's box opened it ahead of a new post (mission-132).
            "bot": match &preload {
                Some(super::preload::DeskBox::Post(bot)) => Some(bot.as_str()),
                _ => None,
            },
            "preloaded": preload.is_some(),
            "reason": why.as_str(),
            // Sessions the thread had not told its agent of yet are not
            // told it now (review m11).
            "untold_dropped": untold,
            "bytes": self.desk.seats.rss_total(|n| self.desk.threads.exempt(n)),
        }));
        if let Some(thread) = thread {
            self.desk.threads.line_changed(thread);
        }
    }

    /// Asks every seat with a process but `except` to measure its tree, so
    /// the memory every seat holds is read again (D-07); each answers as
    /// `SeatReport::Measured`, never under the lock.
    pub(super) fn desk_measure_seats(&self, except: usize) {
        let open: Vec<usize> = self
            .desk
            .seats
            .iter()
            .filter(|(seat, held)| *seat != except && held.grant.is_some())
            .map(|(seat, _)| seat)
            .collect();
        for seat in open {
            self.order(Order::Seat(seat, SeatOrder::Measure));
        }
    }

    /// Thread `number`'s next message goes in seat `seat` when the seat is
    /// not busy: the first marked to go ahead of its stopped line, else the
    /// head of a line that runs. A stopped process is the line's own stop
    /// (`ThreadLine::held`), so the seat's host is not asked again.
    fn desk_start_queued_head(&mut self, seat: usize, number: u64) -> bool {
        if self.desk.seats.get(seat).is_none_or(Seat::busy) {
            return false;
        }
        // A divider whose turn ended before a restart stands before the
        // next message (mission-163), but after the turn a restart cut that
        // goes on.
        // While the mission it conducts is stopped, only the operator's own
        // message goes, past any other waiting before it.
        let halted = self.halt_holds_thread(number);
        let goes =
            |message: &crate::model::DeskQueuedMessage| !halted || message.author.is_operator();
        let next = self.desk.threads.body(number);
        let next = next
            .and_then(|body| body.queued.iter().find(|one| goes(one)))
            .map(|one| one.id);
        if next.is_none_or(|item| self.desk_lost_answer(number, item) != Some(Some(0))) {
            self.desk_place_due_topic(number);
        }
        let Some((line, body)) = self.desk.threads.parts(number) else {
            return false;
        };
        let at = body
            .queued
            .iter()
            .position(|message| message.once)
            .or_else(|| {
                let head = body.queued.iter().position(goes);
                head.filter(|_| !line.paused)
            });
        // Nobody can say any more whether the agent took it into its last
        // turn: the line stops, and the operator says whether it goes.
        if at.is_some_and(|at| body.queued[at].handing) {
            if let Some(line) = self.desk.threads.line_mut(number) {
                line.paused = true;
            }
            self.desk.threads.changed(number);
            return true;
        }
        // A hotkey message runs on what the small window showed when it was
        // sent, and its conversation moves there only now, at its own turn.
        let pick = at.and_then(|at| body.queued[at].hotkey.as_ref()?.pick.clone());
        if let Some(pick) = pick {
            self.desk_hotkey_switch(number, &pick);
        }
        let Some((line, body)) = self.desk.threads.parts(number) else {
            return false;
        };
        // The agent the operator chose for it opens with this turn.
        let Some(agent) = line.runs_next().0 else {
            return false;
        };
        if let Some((item, run)) = at.and_then(|at| {
            let message = &body.queued[at];
            Some((message.id, message.author.run()?.0.to_owned()))
        }) {
            self.desk_run_starts(number, item, &run);
        }
        let Some((line, body)) = self.desk.threads.parts(number) else {
            return false;
        };
        // What its sessions owe it is read with the operator's message, or
        // alone (`parent.rs`), unless the message is a command of the
        // agent's own, which goes as it is, or nothing holds the line.
        // An answer to its agent's question goes with the question it
        // answers (`ask.rs`), never as a command.
        let answer = at.and_then(|at| body.queued[at].to_agent.clone());
        let command = answer.is_none()
            && at.is_some_and(|at| {
                hide_desk::commands::kind(
                    agent,
                    self.agent_commands_of(agent),
                    &body.queued[at].text,
                ) == hide_desk::commands::Kind::Command
            });
        let moves = self.desk_thread_can_move(line);
        let fold = (moves && !command)
            .then(|| self.desk_fold(number))
            .flatten();
        let Some((_, body)) = self.desk.threads.parts_mut(number) else {
            return false;
        };
        let message = at.map(|at| {
            let mut message = body.queued.remove(at);
            message.once = false;
            message
        });
        // The window stays on the message too, so a start its agent never
        // takes puts it back in line with its window (review N3).
        if let Some(ask) = message.as_ref().and_then(|message| message.hotkey.clone()) {
            self.desk_hotkey_started(number, ask);
        }
        let Some(fold) = fold else {
            let Some(message) = message else {
                return false;
            };
            self.desk_start_turn(seat, number, agent, Some(message), answer, Read::default());
            return true;
        };
        self.desk_fold_told(number, &fold.read);
        // An end of Hide cut the turn that had some of it already.
        let before = self.desk.threads.body(number);
        let fold = match before.is_some_and(|body| body.given.meets(&fold.read)) {
            true => Fold {
                text: super::cut::given_again(&fold.text),
                ..fold
            },
            false => fold,
        };
        let sent = match (&message, answer) {
            (_, Some(answer)) => format!("{}\n{answer}", fold.text),
            (Some(message), None) => format!("{}\n{}", fold.text, message.text),
            (None, None) => fold.text.trim_end().to_owned(),
        };
        self.desk_start_turn(seat, number, agent, message, Some(sent), fold.read);
        true
    }

    /// A refusal due to its agent (the operator's line, or a plain refusal
    /// the agent ended its turn on without a word) goes in its seat before
    /// anything else of that thread's: the seat stays busy until it went
    /// (`Seat::busy`), so no other message or thread takes it first.
    fn desk_tell_refusals(&mut self) -> bool {
        let due: Vec<(usize, u64)> = self
            .desk
            .seats
            .iter()
            .filter(|(_, seat)| {
                seat.turn.is_none() && seat.refusal.as_ref().is_some_and(|refusal| refusal.due)
            })
            .filter_map(|(at, seat)| Some((at, seat.thread?)))
            .collect();
        let mut told = false;
        for (seat, thread) in due {
            let Some(agent) = self.desk.threads.line(thread).and_then(|line| line.agent) else {
                continue;
            };
            let Some(refusal) = self
                .desk
                .seats
                .get_mut(seat)
                .and_then(|held| held.refusal.take())
            else {
                continue;
            };
            let sent =
                hide_desk::refusal_message(refusal.kind, &refusal.command, refusal.text.as_deref());
            let message = refusal.text.map(|text| crate::model::DeskQueuedMessage {
                id: 0,
                text,
                at_ms: crate::links::now_ms(),
                mentions: Vec::new(),
                attachments: Vec::new(),
                once: false,
                to_agent: None,
                author: crate::model::DeskThreadOpener::default(),
                intent: None,
                hotkey: None,
                turn: None,
                spoken: false,
                call: None,
                placed: false,
                handing: false,
            });
            self.desk_start_turn(seat, thread, agent, message, Some(sent), Read::default());
            told = true;
        }
        told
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
        // A thread an automation still wakes sleeps most of the time, so it
        // would go first: it stays while its automation does (round-3
        // decision 15).
        let woken = self.automation_threads();
        // The hidden seats of a thread that goes are told so (PRD
        // bot-other-device), read before its line is gone.
        let away: Vec<(u64, Vec<super::away::SeatGone>)> = self
            .desk
            .threads
            .listed()
            .map(|line| (line.number, super::away::seats_of(line)))
            .filter(|(_, seats)| !seats.is_empty())
            .collect();
        let owing: BTreeSet<u64> = self
            .desk
            .threads
            .listed()
            .filter(|line| self.desk.threads.owes_result(line))
            .map(|line| line.number)
            .collect();
        self.desk.threads.sweep(|line| {
            owing.contains(&line.number)
                || has_work(line, facts.get(&line.number).unwrap_or(&none))
                || woken.contains(&line.number)
        });
        let gone = away
            .into_iter()
            .filter(|(number, _)| self.desk.threads.line(*number).is_none())
            .flat_map(|(_, seats)| seats)
            .collect();
        self.desk_away_seats_gone(gone);
    }

    /// The `@` menu's threads (D-14): each bot's newest
    /// [`crate::model::DESK_MENTION_THREADS`], newest first, each with its
    /// bot, title and state, so a room's menu lists its own bot's threads
    /// however many another bot has (PRD Hide Bot 2 D-18, B15); a deleted
    /// bot's threads are left out. Bounded by the threads kept (D-18).
    pub(super) fn desk_mention_threads(&self) -> Vec<crate::model::DeskMentionThread> {
        let facts = self.desk_all_thread_facts();
        let none = Facts::default();
        let mut taken: HashMap<&str, usize> = HashMap::new();
        self.desk
            .threads
            .listed()
            .rev()
            .filter(|line| !self.desk.bots.leaving(line.bot.as_deref()))
            .filter_map(|line| {
                let bot = self.desk.bots.owner(line.bot.as_deref());
                let count = taken.entry(bot).or_default();
                if *count >= crate::model::DESK_MENTION_THREADS {
                    return None;
                }
                *count += 1;
                Some(crate::model::DeskMentionThread {
                    number: line.number,
                    bot: bot.to_owned(),
                    title: shown_title(line, self.agent_summary()),
                    text: line.text.clone(),
                    state: desk_thread_state(line, facts.get(&line.number).unwrap_or(&none)),
                })
            })
            .collect()
    }

    /// The thread a command of Hide Bot's acts for: the one sitting in the
    /// seat whose open process is `caller` (`hide:desk:<grant>`); none for
    /// another caller, or for a grant no seat holds now (D-06, B29).
    pub(crate) fn desk_caller_thread(&self, caller: &str) -> Option<u64> {
        let crate::workspace_control::Caller::Desk { grant } =
            crate::workspace_control::Caller::parse(caller)
        else {
            return None;
        };
        self.desk_grant_thread(grant)
    }

    /// The window `caller`'s thread was last asked over with the hotkey
    /// (mission-156 round 2, A2): `hide app` acts on it by default.
    pub(crate) fn desk_caller_picked(&self, caller: &str) -> Option<&crate::model::DeskPicked> {
        let thread = self.desk_caller_thread(caller)?;
        self.desk
            .picked
            .iter()
            .find(|(kept, _)| *kept == thread)
            .map(|(_, picked)| picked)
    }

    /// The place of the turn under way in `caller`'s seat in the order its
    /// conversation's turns started (mission-156 round 2): `hide app` binds
    /// its reads, and the write lock a write takes, to that turn until a
    /// later one. A message put back in line keeps its place, so its next
    /// start is the same turn; a turn no message of the operator's began (a
    /// notice) has none.
    pub(crate) fn desk_caller_turn(&self, caller: &str) -> Option<u64> {
        let crate::workspace_control::Caller::Desk { grant } =
            crate::workspace_control::Caller::parse(caller)
        else {
            return None;
        };
        self.desk
            .seats
            .get(self.desk.seats.granted(grant)?)?
            .turn
            .as_ref()?
            .kept
            .message
            .as_ref()?
            .turn
    }

    /// A hotkey message of `thread` starts its turn: the window it was
    /// asked over is its conversation's now, and one sent without a window
    /// leaves the conversation with none, so no act goes to an earlier
    /// message's window (review N3).
    pub(super) fn desk_hotkey_started(&mut self, thread: u64, ask: crate::model::DeskHotkeyAsk) {
        self.desk.picked.retain(|(kept, _)| *kept != thread);
        if let Some(picked) = ask.picked {
            self.desk_keep_picked(thread, picked);
        }
    }

    /// Keeps `picked` as `thread`'s window, the oldest conversation's let
    /// go past `PICKED_KEPT`.
    pub(super) fn desk_keep_picked(&mut self, thread: u64, picked: crate::model::DeskPicked) {
        self.desk.picked.retain(|(kept, _)| *kept != thread);
        self.desk.picked.push_back((thread, picked));
        while self.desk.picked.len() > super::PICKED_KEPT {
            self.desk.picked.pop_front();
        }
    }

    /// Whether thread `thread` is one this machine keeps.
    pub(in crate::runtime) fn desk_thread_exists(&self, thread: u64) -> bool {
        self.desk.threads.line(thread).is_some()
    }

    /// Whether `actor` is thread `thread`'s identity on this machine, a
    /// recipient a letter may be sent to (D-33).
    pub(crate) fn desk_thread_recipient_current(&self, thread: u64, actor: &Actor) -> bool {
        *actor == Actor::desk_thread(thread, self.node.as_str()) && self.desk_thread_exists(thread)
    }

    /// The thread sitting in the seat whose open process holds `grant`.
    pub(in crate::runtime) fn desk_grant_thread(&self, grant: u64) -> Option<u64> {
        self.desk.seats.get(self.desk.seats.granted(grant)?)?.thread
    }

    /// The bot whose box opened the seat holding `grant` ahead of a new
    /// post, which no thread sits in yet (mission-132).
    pub(super) fn desk_grant_post(&self, grant: u64) -> Option<&str> {
        let held = self.desk.seats.get(self.desk.seats.granted(grant)?)?;
        match &held.preload.as_ref()?.for_box {
            super::preload::DeskBox::Post(bot) => Some(bot),
            super::preload::DeskBox::Thread(_) => None,
        }
    }
}

/// What a new process opens with ([`Runtime::desk_opening`]).
pub(super) struct Opening {
    pub(super) guide: String,
    pub(super) carried: Option<String>,
    pub(super) recent: hide_desk::Recent,
    pub(super) resume: Option<String>,
    pub(super) retell: bool,
    pub(super) request: Box<crate::launch::Request>,
    pub(super) bot: Box<super::seat::SeatBot>,
}

/// What a bar shows of a session's choice: each field's name and whether a
/// reply proved it.
fn shown(choice: Option<&SessionChoice>) -> [Option<Ran>; 2] {
    Field::ALL.map(|field| choice.and_then(|choice| choice.get(field)).cloned())
}

#[cfg(test)]
mod child_work_tests;
#[cfg(test)]
mod mission_record_tests;
#[cfg(test)]
mod parent_rule_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::desk::AdapterId;
    use crate::desk::thread_store::ThreadStopped;

    /// Review round 1, O1: only a project of this machine that the catalog
    /// no longer lists is gone; a device's, whose list is away while the
    /// device is, never is, and one still listed is not.
    #[test]
    fn only_this_machine_s_project_the_catalog_no_longer_lists_is_gone() {
        let gone = GoneProjects {
            listed: HashMap::from([
                ("ws-app".to_owned(), "app".to_owned()),
                ("remote:mini:project:p".to_owned(), "p".to_owned()),
            ]),
        };
        assert!(gone.holds("ws-removed"));
        assert!(!gone.holds("ws-app"));
        assert!(!gone.holds("remote:mini:project:p"));
        assert!(
            !gone.holds("remote:away:project:q"),
            "a device not connected lists nothing"
        );
        // A screen names a project by the catalog while it lists it, else by
        // the name it was recorded under, dimmed only when it is gone.
        assert_eq!(
            gone.named("ws-app", "old-name"),
            DeskThreadProject {
                id: "ws-app".into(),
                label: "app".into(),
                gone: false
            }
        );
        assert_eq!(
            gone.named("ws-removed", "removed"),
            DeskThreadProject {
                id: "ws-removed".into(),
                label: "removed".into(),
                gone: true
            }
        );
        assert_eq!(
            gone.named("remote:away:project:q", "q"),
            DeskThreadProject {
                id: "remote:away:project:q".into(),
                label: "q".into(),
                gone: false
            }
        );
    }

    /// #3553 review round 3, 11: a thread's record at its cap on the
    /// runtime's path, a file its bot opened: the new project takes the
    /// place of the oldest gone one, a device's is never taken, and the row
    /// says the record was cut; with no gone one left the next is not
    /// recorded and the record stays as it was.
    #[test]
    fn a_record_at_its_cap_makes_room_only_for_a_gone_project_and_its_row_says_it_was_cut() {
        use crate::runtime::tests::{checkout, workspace};
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, _received) = super::super::thread_call::tests::started(root.path());
        let listed = |id: &str| {
            let path = format!("/work/{id}");
            workspace(id, id, &path, vec![checkout(id, id, &path, None)])
        };
        runtime.snapshot.navigator.workspaces = vec![listed("ws-app"), listed("ws-new")];
        runtime.compose_desk_sections();
        let device = |at: usize| ThreadProject {
            id: format!("remote:mini:project:{at}"),
            label: format!("p{at}"),
        };
        let mut full = line(0);
        full.projects = (0..MAX_THREAD_PROJECTS).map(device).collect();
        full.projects[1] = ThreadProject {
            id: "ws-gone".into(),
            label: "gone".into(),
        };
        let body = ThreadBody::lost(&mut full);
        let number = runtime.desk.threads.create(full, body);
        let row = |runtime: &Runtime| {
            let section = runtime.snapshot.desk_threads.as_deref().unwrap();
            let row = section
                .rows
                .iter()
                .find(|row| row.number == number)
                .unwrap();
            let ids: Vec<String> = row
                .projects
                .iter()
                .map(|project| project.id.clone())
                .collect();
            (ids, row.projects_cut)
        };

        runtime.desk_thread_worked_in(number, "ws-app");
        let (ids, cut) = row(&runtime);
        assert_eq!(ids.len(), MAX_THREAD_PROJECTS);
        assert_eq!(ids[0], "remote:mini:project:0", "a device's stays");
        assert!(
            !ids.contains(&"ws-gone".to_owned()),
            "the gone one made room"
        );
        assert_eq!(ids.last().map(String::as_str), Some("ws-app"));
        assert!(cut, "the row says the record is no longer whole");

        runtime.desk_thread_worked_in(number, "ws-new");
        let (after, cut) = row(&runtime);
        assert_eq!(after, ids, "nothing gone is left to make room");
        assert!(cut);
    }

    /// Review round 1 of room-projects-core, m2: a project registered since
    /// the last publish, with no window pulling one, is listed when a full
    /// line's record judges what is gone, so it keeps its place and the new
    /// project is left out.
    #[test]
    fn a_full_line_judges_by_the_catalog_of_now_though_no_publish_carried_it() {
        use crate::runtime::tests::{checkout, workspace};
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, _received) = super::super::thread_call::tests::started(root.path());
        let listed = |id: &str| {
            let path = format!("/work/{id}");
            workspace(id, id, &path, vec![checkout(id, id, &path, None)])
        };
        runtime.snapshot.navigator.workspaces = vec![listed("ws-app")];
        runtime.compose_desk_sections();
        let mut full = line(0);
        full.projects = (0..MAX_THREAD_PROJECTS)
            .map(|at| ThreadProject {
                id: format!("remote:mini:project:{at}"),
                label: format!("p{at}"),
            })
            .collect();
        full.projects[1] = ThreadProject {
            id: "ws-later".into(),
            label: "later".into(),
        };
        let body = ThreadBody::lost(&mut full);
        let number = runtime.desk.threads.create(full, body);
        assert!(
            runtime.desk.projects.holds("ws-later"),
            "unlisted when the judge was last taken"
        );

        runtime
            .snapshot
            .navigator
            .workspaces
            .push(listed("ws-later"));
        runtime.desk_thread_worked_in(number, "ws-app");
        let line = runtime.desk.threads.line(number).unwrap();
        assert!(line.holds_project("ws-later"), "registered since, it stays");
        assert!(!line.holds_project("ws-app"), "nothing gone made room");
        assert!(line.projects_cut);
    }

    fn line(number: u64) -> ThreadLine {
        ThreadLine {
            number,
            bot: None,
            intent: None,
            opener: Default::default(),
            source: None,
            continued: None,
            origin: None,
            reporting: false,
            in_room: None,
            head_is_start: false,
            moving: false,
            took_back: None,
            named: Vec::new(),
            head_item: None,
            at_ms: 0,
            last_at_ms: 0,
            operator_at_ms: None,
            agent: Some(AdapterId::CLAUDE),
            model: None,
            effort: None,
            profile: None,
            profile_name: None,
            next: None,
            switch: None,
            topic_due: false,
            session: None,
            guide: None,
            text: "  \n첫 줄\u{7}이에요\n둘째 줄".into(),
            text_cut: false,
            files: 0,
            attachments: Vec::new(),
            preview: None,
            replies: 0,
            spawned: Vec::new(),
            projects: Vec::new(),
            projects_cut: false,
            missions: Vec::new(),
            answers_to_draw: Vec::new(),
            ended_missions: Vec::new(),
            last_reply: None,
            last_answer: None,
            finished_answer: 0,
            copied: None,
            marked: 0,
            last_reply_at_ms: None,
            last_reply_cut: false,
            said: None,
            seen: 0,
            run_read: 0,
            bot_told: 0,
            run: None,
            turn: None,
            unheard: None,
            verdict: None,
            standing: Vec::new(),
            relayed: None,
            ai_title: None,
            line_since_ms: None,
            queued: 0,
            once: 0,
            paused: false,
            stopped: None,
            limit: None,
            ask: None,
            earlier_asks: Vec::new(),
            folded: Vec::new(),
            ends: Default::default(),
            lead: None,
            guest: None,
            more_guests: Vec::new(),
            host: None,
            talk: None,
            away: Vec::new(),
            asked: None,
        }
    }

    #[test]
    fn a_title_is_the_first_line_with_words_without_control_characters() {
        assert_eq!(thread_title(&line(1)), "첫 줄이에요");
        let mut long = line(1);
        long.text = "가".repeat(crate::desk::thread_store::POST_TITLE_CHARS + 5);
        assert_eq!(
            thread_title(&long).chars().count(),
            crate::desk::thread_store::POST_TITLE_CHARS
        );
    }

    /// A post that quotes another thread's post (`인용해 말하기`) is titled
    /// by its own words, never by the quote ahead of them; a post that only
    /// starts like a quote keeps its first line.
    #[test]
    fn a_quoting_post_is_titled_by_its_own_words() {
        let mut quoting = line(1);
        quoting.text = "> [Hide · 20:41](#thread-3-item-7)\n> 둘 다 아직 열려 있어요.\n\n그럼 3580부터 고쳐 줘\n둘째 줄".into();
        assert_eq!(thread_title(&quoting), "그럼 3580부터 고쳐 줘");
        quoting.text = "> 그냥 인용\n> 둘째\n\n말".into();
        assert_eq!(thread_title(&quoting), "> 그냥 인용");
    }

    /// D-30: a thread's state draws the sidebar's mark for a task row in the
    /// same state, as a session whose parent is its bot (final.html 3): the
    /// bot at work breathes, the bot at rest while a session it started
    /// works stands still as a parent waiting on its child does; a stopped
    /// thread rests its mark and says so in words.
    #[test]
    fn a_thread_s_state_draws_the_sidebar_s_mark() {
        let marks: Vec<RowMark> = [
            DeskThreadState::Asking,
            DeskThreadState::Thinking,
            DeskThreadState::Waiting,
            DeskThreadState::Stopped,
            DeskThreadState::Working,
            DeskThreadState::Done,
        ]
        .into_iter()
        .map(|state| thread_mark(state, Reading::default()))
        .collect();
        assert_eq!(
            marks,
            [
                RowMark::Turn,
                RowMark::Going,
                RowMark::Waiting,
                RowMark::Quiet,
                RowMark::Waiting,
                RowMark::Quiet
            ]
        );
    }

    /// A thread with a reply not read wears a session's turn to read as its
    /// one mark (operator decision 2026-12-06), by the rule a session's row
    /// follows (operator decision 2026-12-30): at rest green when Hide AI
    /// read its turn as finished, else the plain dot; over a session it
    /// started at work only a finished answer to the operator stands, and a
    /// reply that says the work goes on, one a session's report woke and one
    /// not judged wait with that work. A closed mission is a finished
    /// answer, and what the operator marked unread stands whatever its turn
    /// says. An ask, its bot at work or a wait for it keeps its own mark.
    #[test]
    fn a_reply_not_read_stands_over_work_only_as_a_finished_answer_to_the_operator() {
        use StopVerdict::{Finished, Unfinished};
        let turn = |verdict, answer| StoppedTurn {
            unread: true,
            verdict,
            answer,
        };
        let of = |verdict, answer| Reading {
            turn: turn(verdict, answer),
            ..Reading::default()
        };
        let answered = of(Some(Finished), Some(Finished));
        let under_way = of(Some(Unfinished), Some(Unfinished));
        let not_judged = of(None, None);
        let woken = of(Some(Finished), None);
        let woken_after_an_answer = of(Some(Unfinished), Some(Finished));
        let mission_closed = Reading {
            mission_end: turn(Some(Finished), Some(Finished)),
            ..of(Some(Unfinished), None)
        };
        let marked_unread = Reading {
            marked: true,
            ..under_way
        };
        // (what it holds, its mark over work, at rest)
        for (reading, over_work, at_rest) in [
            (answered, RowMark::Done, RowMark::Done),
            (under_way, RowMark::Waiting, RowMark::Unread),
            (not_judged, RowMark::Waiting, RowMark::Unread),
            (woken, RowMark::Waiting, RowMark::Done),
            (woken_after_an_answer, RowMark::Done, RowMark::Unread),
            (mission_closed, RowMark::Done, RowMark::Done),
            (marked_unread, RowMark::Unread, RowMark::Unread),
        ] {
            let mark = |state| thread_mark(state, reading);
            assert_eq!(
                (mark(DeskThreadState::Working), mark(DeskThreadState::Done)),
                (over_work, at_rest),
                "{reading:?}"
            );
            assert_eq!(
                (
                    mark(DeskThreadState::Asking),
                    mark(DeskThreadState::Thinking),
                    mark(DeskThreadState::Waiting),
                    mark(DeskThreadState::Stopped),
                ),
                (
                    RowMark::Turn,
                    RowMark::Going,
                    RowMark::Waiting,
                    RowMark::Unread
                ),
                "{reading:?}"
            );
        }
    }

    #[test]
    fn a_state_is_the_first_that_holds() {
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
        // Its 내 차례 line's pick (`Facts::asks`) comes before everything.
        let asks = Facts { asks: true, ..turn };
        assert_eq!(desk_thread_state(&thread, &asks), DeskThreadState::Asking);
    }

    /// The [`crate::model::DESK_HOTKEY_ROWS`] cap on a bot's Hide & Peek
    /// conversations in `sources`: newest first, past it the oldest at rest
    /// leave the list, one that asks stays however old, and each that left
    /// is still a thread of the room.
    #[test]
    fn past_the_hide_and_peek_list_cap_the_oldest_at_rest_leave_it_and_one_that_asks_stays() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, _) = super::super::tests::runtime(root.path());
        let total = crate::model::DESK_HOTKEY_ROWS as u64 + 2;
        for number in 1..=total {
            let mut thread = ThreadLine {
                bot: Some("hide".into()),
                source: Some(crate::model::DeskThreadSource::Hotkey),
                last_at_ms: number * 1000,
                ..line(number)
            };
            if number == 1 {
                thread.replies = 1;
                thread.last_reply = Some(2);
                thread.verdict = Some(crate::desk::thread_store::ThreadVerdict {
                    reply: 2,
                    line: "Which build?".into(),
                    question: true,
                    end: None,
                    ids: Vec::new(),
                });
            }
            runtime.desk.threads.lines.insert(number, thread);
        }
        runtime.compose_desk_threads();
        let section = runtime.snapshot.desk_threads.as_ref().unwrap();
        let listed = section
            .sources
            .iter()
            .filter(|row| row.source == Some(crate::model::DeskThreadSource::Hotkey))
            .map(|row| row.number)
            .collect::<Vec<_>>();
        let mut expected = (3..=total).rev().collect::<Vec<_>>();
        expected.push(1);
        assert_eq!(listed, expected);
        // The list says what it left out.
        assert_eq!(
            section.sources_more,
            std::collections::BTreeMap::from([("hide".to_owned(), 1)])
        );
        assert!(
            runtime.desk.threads.line(2).is_some(),
            "still a thread of the room"
        );
    }

    /// Review round 1: a thread whose only fact is the question it holds
    /// has no facts of the runtime, and still reads asking.
    #[test]
    fn a_thread_whose_only_fact_is_its_question_reads_asking() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, _) = super::super::tests::runtime(root.path());
        let mut thread = line(1);
        thread.replies = 1;
        thread.last_reply = Some(2);
        thread.verdict = Some(crate::desk::thread_store::ThreadVerdict {
            reply: 2,
            line: "Which build?".into(),
            question: true,
            end: None,
            ids: Vec::new(),
        });
        runtime.desk.threads.lines.insert(1, thread);
        runtime.compose_desk_threads();
        let section = runtime.snapshot.desk_threads.as_ref().unwrap();
        let row = section.rows.iter().find(|row| row.number == 1).unwrap();
        assert_eq!(
            (row.state, row.mark),
            (DeskThreadState::Asking, RowMark::Turn)
        );
        assert_eq!(section.asks.len(), 1);
    }

    #[test]
    fn an_ask_keeps_its_menu_facts_past_the_live_row_cap() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, _) = super::super::tests::runtime(root.path());
        let total = (DESK_THREAD_ROWS + DESK_LIVE_ROWS + 1) as u64;
        for number in 1..=total {
            let mut thread = line(number);
            thread.replies = 1;
            thread.last_reply = Some(2);
            thread.verdict = Some(crate::desk::thread_store::ThreadVerdict {
                reply: 2,
                line: "Which build?".into(),
                question: true,
                end: None,
                ids: Vec::new(),
            });
            runtime.desk.threads.lines.insert(number, thread);
        }
        runtime.compose_desk_threads();
        let section = runtime.snapshot.desk_threads.as_ref().unwrap();
        assert_eq!(section.live_more, 1);
        assert!(
            !section
                .rows
                .iter()
                .chain(&section.live_rows)
                .any(|row| row.number == 1)
        );
        let ask = section
            .asks
            .iter()
            .find(|ask| ask.thread == 1)
            .expect("retained ask");
        assert!(ask.menu.unread);
        assert_eq!(ask.menu.replies, 1);
    }

    #[test]
    fn a_thread_has_work_while_anything_of_its_own_waits_or_runs() {
        let quiet = Facts::default();
        let mut thread = line(1);
        assert!(!has_work(&thread, &quiet));
        thread.verdict = Some(crate::desk::thread_store::ThreadVerdict {
            reply: 3,
            line: "물음".into(),
            question: true,
            end: None,
            ids: Vec::new(),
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
        assert!(thread.held());
    }

    /// Review O3, D-11: a thread whose process died or whose sign-in was
    /// refused reads stopped with messages waiting, which dispatch never
    /// takes, and waiting once only `보내기` marks one to go.
    #[test]
    fn a_held_thread_with_messages_waiting_reads_stopped_until_one_is_sent() {
        let quiet = Facts::default();
        for stop in [ThreadStopped::Process, ThreadStopped::SignIn] {
            let mut thread = line(1);
            thread.queued = 2;
            thread.stopped = Some(stop);
            assert!(!thread.can_go());
            assert_eq!(desk_thread_state(&thread, &quiet), DeskThreadState::Stopped);
            thread.stopped = None;
            thread.once = 1;
            thread.paused = true;
            assert!(thread.can_go());
            assert_eq!(desk_thread_state(&thread, &quiet), DeskThreadState::Waiting);
        }
    }

    /// Review O6: past [`MAX_THREADS`] the oldest threads without work
    /// leave; a full index of threads that all work keeps every one.
    /// One past [`MAX_THREADS`] threads, odd numbers a made bot's and even
    /// ones Hide's; thread `source`, if any, is Hide's hotkey conversation.
    fn full_threads(source: Option<u64>) -> Threads {
        let mut threads = Threads::default();
        for at in 0..=MAX_THREADS {
            let bot = (at % 2 == 0).then(|| "b1".to_owned());
            let body = ThreadBody {
                number: 0,
                bot: bot.clone(),
                head: crate::desk::thread_store::ThreadHead {
                    item: 0,
                    text: "글".into(),
                    mentions: Vec::new(),
                    attachments: Vec::new(),
                    at_ms: 0,
                },
                conversation: crate::desk::Conversation::default(),
                queued: Vec::new(),
                settled_ask: 0,
                heard: Vec::new(),
                turn: None,
                given: Default::default(),
            };
            let source =
                (source == Some(at as u64 + 1)).then_some(crate::model::DeskThreadSource::Hotkey);
            threads.create(
                ThreadLine {
                    bot,
                    source,
                    ..line(0)
                },
                body,
            );
        }
        threads
    }

    /// Hide & Peek's history (2026-12-17): a bot keeps many Hide & Peek
    /// conversations, so past the cap the oldest without work leaves as any
    /// thread does.
    #[test]
    fn past_the_thread_cap_a_hide_and_peek_conversation_leaves_as_any_thread() {
        let mut threads = full_threads(Some(2));
        assert_eq!(
            threads.by_source("hide", crate::model::DeskThreadSource::Hotkey),
            Some(2)
        );
        assert_eq!(
            threads.by_source("b1", crate::model::DeskThreadSource::Hotkey),
            None
        );
        assert!(threads.sweep(|line| line.bot.is_some()));
        assert!(threads.line(2).is_none(), "the oldest without work left");
        assert!(threads.line(4).is_some());
    }

    #[test]
    fn past_the_thread_cap_the_oldest_without_work_leave_and_working_ones_stay() {
        // Every bot's threads count toward the one cap (PRD Hide Bot 2
        // D-36): odd numbers are a made bot's, even ones Hide's.
        let mut threads = full_threads(None);
        assert!(!threads.sweep(|_| true), "every one works");
        assert_eq!(threads.lines().count(), MAX_THREADS + 1);
        assert!(threads.over_cap);

        // The made bot's threads all work: Hide's oldest, which is done,
        // leaves before any of them.
        assert!(threads.sweep(|line| line.bot.is_some()));
        assert_eq!(threads.lines().count(), MAX_THREADS);
        assert!(threads.line(1).is_some(), "the oldest works and stays");
        assert!(threads.line(2).is_none(), "the oldest without work left");
        assert!(!threads.sweep(|_| false), "back at the cap");
        assert!(!threads.over_cap);
    }

    /// Review O1: a read that finds no file for a thread in the index makes
    /// its body again empty, its waiting count gone, so it reads and takes
    /// replies again.
    #[test]
    fn a_body_read_that_finds_no_file_is_made_again_empty() {
        let mut threads = Threads::default();
        let mut waiting = line(0);
        waiting.queued = 2;
        waiting.paused = true;
        let body = ThreadBody::lost(&mut line(0));
        let number = threads.create(waiting, body);
        threads.line_mut(number).unwrap().queued = 2;
        threads.drop_body(number);
        assert!(threads.body(number).is_none());

        threads.rebuild_lost(number);
        let body = threads.body(number).expect("made again");
        assert!(body.queued.is_empty() && body.conversation.items.is_empty());
        let line = threads.line(number).unwrap();
        assert_eq!((line.queued, line.paused), (0, false));
    }

    /// The keys a value writes are ones the contract's def names, and the
    /// ones it requires are there.
    fn fits(def: &serde_json::Value, value: &serde_json::Value) -> Result<(), String> {
        let named: Vec<&String> = def["properties"].as_object().unwrap().keys().collect();
        let have: Vec<&String> = value.as_object().unwrap().keys().collect();
        let open = def["additionalProperties"] != serde_json::Value::Bool(false);
        for key in &have {
            if !open && !named.contains(key) {
                return Err(format!("{key} is not in the contract: {value}"));
            }
        }
        for key in def["required"].as_array().unwrap() {
            let key = key.as_str().unwrap();
            if value.get(key).is_none() {
                return Err(format!("{key} is missing: {value}"));
            }
        }
        for (key, shape) in def["properties"].as_object().unwrap() {
            let Some(field) = value.get(key) else {
                continue;
            };
            let typed = match shape["type"].as_str() {
                Some("string") => field.is_string(),
                Some("integer") => field.is_u64(),
                Some("boolean") => field.is_boolean(),
                _ => true,
            };
            if !typed || shape.get("const").is_some_and(|value| value != field) {
                return Err(format!("{key} is not its contract's {shape}: {field}"));
            }
            if let Some(values) = shape["enum"].as_array()
                && !values.contains(field)
            {
                return Err(format!("{key} is none of {values:?}: {field}"));
            }
        }
        Ok(())
    }

    /// PRD bot-thread-analysis c1: a thread's row, its `@` menu entry and
    /// the source a record line names it by are the shapes
    /// `contracts/hided-ws.schema.json` names, so the screen draws the AI
    /// title, the first post, the working line and the thread chip from the
    /// contract alone.
    #[test]
    fn a_threads_row_mention_and_source_are_the_shapes_the_wire_contract_names() {
        use crate::links::ledger::{SessionIdentity, SessionWorkSummary, ThreadSource};
        let schema: serde_json::Value =
            serde_json::from_str(include_str!("../../../../contracts/hided-ws.schema.json"))
                .unwrap();
        let defs = &schema["$defs"];
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, _received) = super::super::thread_call::tests::started(root.path());
        let mut posted = line(0);
        posted.text = "첫 줄이에요\n둘째 줄에만 있는 낱말".into();
        let body = ThreadBody::lost(&mut posted);
        let number = runtime.desk.threads.create(posted, body);
        runtime.compose_desk_sections();

        let section = runtime.snapshot.desk_threads.as_deref().unwrap();
        let row = section
            .rows
            .iter()
            .find(|row| row.number == number)
            .unwrap();
        let mut wire = serde_json::to_value(row).unwrap();
        fits(&defs["deskThreadRowLabel"], &wire).unwrap();
        assert!(wire.get("working_line").is_none(), "no turn runs: {wire}");
        assert_eq!(wire["text"], "첫 줄이에요\n둘째 줄에만 있는 낱말");
        let mut working = row.clone();
        working.working_line = Some("시안 두 개 만드는 중".into());
        wire = serde_json::to_value(&working).unwrap();
        fits(&defs["deskThreadRowLabel"], &wire).unwrap();
        assert_eq!(wire["working_line"], "시안 두 개 만드는 중");

        let mentions = runtime.snapshot.desk_mentions.as_deref().unwrap();
        let mention = mentions
            .threads
            .iter()
            .find(|thread| thread.number == number)
            .unwrap();
        let wire = serde_json::to_value(mention).unwrap();
        fits(&defs["deskMentionThread"], &wire).unwrap();
        assert_eq!(wire["text"], "첫 줄이에요\n둘째 줄에만 있는 낱말");
        assert_eq!(wire["title"], row.title);

        let source = ThreadSource {
            bot: "bot-2".into(),
            bot_name: "지킬".into(),
            number: 75,
            item: Some(12),
            gone: true,
        };
        let wire = serde_json::to_value(&source).unwrap();
        fits(&defs["threadSource"], &wire).unwrap();
        let live = ThreadSource {
            item: None,
            gone: false,
            ..source
        };
        let work = SessionWorkSummary {
            session: SessionIdentity::thread("node", 75),
            title: "봇 스레드 대화분석".into(),
            fallback_title: "hide-bot".into(),
            native_title: None,
            manual_title: None,
            cwd: None,
            ended_at_unix_ms: None,
            open_missed: 0,
            subtree_open_missed: 0,
            missed: Vec::new(),
            thread: Some(live),
            asks: Vec::new(),
            ask_put_away_at_unix_ms: None,
            last_line: None,
            committed_at_unix_ms: None,
            parent: None,
        };
        let wire = serde_json::to_value(&work).unwrap();
        assert_eq!(
            wire["session"],
            serde_json::json!({"device_id": "node", "agent": "hide-bot", "session_id": "75"})
        );
        assert_eq!(
            wire["thread"],
            serde_json::json!({"bot": "bot-2", "bot_name": "지킬", "number": 75})
        );
        fits(&defs["threadSource"], &wire["thread"]).unwrap();
        assert_eq!(
            SessionIdentity::thread("node", 75).conversation().thread(),
            Some(75)
        );
    }
}
