//! One owned writer. It reads the core's own node and the node of each
//! device with no Hide of its own (SSH, WSL) the same way, and asks each
//! machine this one opens that runs its own Hide for the days it counted
//! (`peer_days`). No runtime lock is held while listing, parsing, asking,
//! transacting, pruning or building a report.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use hide_node_link::{NodeLink, call_as, protocol::Call};
use hide_session::{
    Agent,
    usage::{Candidate, Candidates, Checkpoint, Step},
};

use super::ai_usage::AiUsageQueue;
use super::peer_days;
use super::prices::{Cache, Fetch};
use super::project_cost::{self, ProjectCost, ProjectCosts, ProjectRoots};
use super::query::{self, Projection};
use super::store::{AiRow, Daily, Received, Store};
use crate::core_calls::CoreLink;

const REST: Duration = Duration::from_millis(20);
/// Hide AI's queue is written at most this often, in one transaction.
const AI_BATCH: Duration = Duration::from_secs(1);
const CALL_TIMEOUT: Duration = Duration::from_secs(2);
const RETRY: Duration = Duration::from_secs(30);
/// New calls make the projects' costs again at most this often.
const COST_REBUILD: Duration = Duration::from_secs(30);
/// How long another machine's ask keeps this worker reading as if a window
/// were open: a core with no window (a server) reads only while asked.
const ASKED_AWAKE: Duration = Duration::from_secs(10 * 60);
/// How long an ask waits for the other machine's core.
const ASK_WITHIN: Duration = Duration::from_secs(15);
/// Every kept day is asked again this often, so a day the other machine
/// counted late (its own first backfill) arrives; between, only the last
/// three days are.
const FULL_EVERY: Duration = Duration::from_secs(6 * 60 * 60);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Progress {
    pub agent: Agent,
    pub reading: bool,
    pub files_done: usize,
    pub files_total: usize,
    pub limited: bool,
    pub skipped: u64,
    pub failure: Option<&'static str>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Report {
    pub projection: Option<Arc<Projection>>,
    /// Each project's last seven days, for the projects the core named.
    pub projects: ProjectCosts,
    pub progress: Vec<Progress>,
    pub failure: Option<&'static str>,
    pub price_failure: Option<&'static str>,
    /// Each other machine the ledger counts, and how current it is.
    pub devices: Vec<DeviceStatus>,
    /// This machine's own days as last read, for a machine that opens it
    /// and asks (`peer_days::answer`).
    pub own: Own,
}

/// This machine's rows as the report was built from them. Two reports hold
/// the same rows when they hold the same read, so they compare by pointer.
#[derive(Clone, Debug, Default)]
pub struct Own {
    pub daily: Arc<Vec<Daily>>,
    pub ai: Arc<Vec<AiRow>>,
}

impl PartialEq for Own {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.daily, &other.daily) && Arc::ptr_eq(&self.ai, &other.ai)
    }
}

impl Eq for Own {}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeviceStatus {
    pub device: String,
    /// When its usage was last read or handed whole; absent before the
    /// first time.
    pub as_of_ms: Option<u64>,
    pub failure: Option<&'static str>,
    /// Hide still knows it but reaches it neither to read nor to ask
    /// (offline): its kept days still count, as of `as_of_ms`.
    pub away: bool,
}

/// How the ledger reaches a machine whose usage it counts besides its own.
#[derive(Clone)]
pub enum Reach {
    /// A device with no Hide of its own (SSH, WSL): its files, read through
    /// its node as this machine's own are.
    Read(Arc<dyn NodeLink>),
    /// A machine this one opens that runs its own Hide: the days it
    /// counted, asked of its core by `key`.
    Ask {
        key: String,
        link: Arc<dyn CoreLink>,
    },
    /// A machine Hide still knows that it cannot reach now: neither read nor
    /// asked, and shown as of its last update. A machine Hide no longer
    /// knows is not named at all, and its kept days only count.
    Away,
}

#[derive(Clone)]
pub struct Source {
    pub device: String,
    pub reach: Reach,
}

impl PartialEq for Source {
    fn eq(&self, other: &Self) -> bool {
        self.device == other.device
            && match (&self.reach, &other.reach) {
                (Reach::Read(a), Reach::Read(b)) => Arc::ptr_eq(a, b),
                (Reach::Ask { key: a, link: x }, Reach::Ask { key: b, link: y }) => {
                    a == b && Arc::ptr_eq(x, y)
                }
                (Reach::Away, Reach::Away) => true,
                _ => false,
            }
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub struct Activity {
    pub visible: bool,
    pub open: bool,
}

#[derive(Default)]
struct Mailbox {
    stop: bool,
    activity: Activity,
    /// The checkouts of each of this machine's projects, replaced whole.
    projects: Arc<Vec<ProjectRoots>>,
    /// The other machines the ledger counts, replaced whole.
    sources: Arc<Vec<Source>>,
    /// When another machine last asked for this one's days.
    asked: Option<Instant>,
}

#[derive(Clone)]
pub struct Client(Arc<(Mutex<Mailbox>, Condvar)>);

impl Client {
    /// Two booleans replace prior intent; input and session-sync events do
    /// no ledger work and cannot grow a queue.
    pub fn activity(&self, activity: Activity) {
        let (lock, wake) = &*self.0;
        if let Ok(mut mailbox) = lock.lock()
            && mailbox.activity != activity
        {
            mailbox.activity = activity;
            wake.notify_one();
        }
    }

    /// The projects whose costs the report carries, replacing the last
    /// ones; an unchanged list wakes nothing.
    pub fn projects(&self, projects: Vec<ProjectRoots>) {
        let (lock, wake) = &*self.0;
        if let Ok(mut mailbox) = lock.lock()
            && *mailbox.projects != projects
        {
            mailbox.projects = Arc::new(projects);
            wake.notify_one();
        }
    }

    /// The other machines the ledger counts, replacing the last ones; an
    /// unchanged list wakes nothing.
    pub fn sources(&self, sources: Vec<Source>) {
        let (lock, wake) = &*self.0;
        if let Ok(mut mailbox) = lock.lock()
            && *mailbox.sources != sources
        {
            mailbox.sources = Arc::new(sources);
            wake.notify_one();
        }
    }

    /// Another machine asked for this machine's days: the worker reads as
    /// if a window were open for `ASKED_AWAKE`, so the next ask finds them
    /// current.
    pub fn asked(&self) {
        let (lock, wake) = &*self.0;
        if let Ok(mut mailbox) = lock.lock() {
            let waking = mailbox.asked.is_none_or(|at| at.elapsed() >= ASKED_AWAKE);
            mailbox.asked = Some(Instant::now());
            if waking {
                wake.notify_one();
            }
        }
    }

    fn named_sources(&self) -> Arc<Vec<Source>> {
        let (lock, _) = &*self.0;
        lock.lock()
            .map(|mailbox| Arc::clone(&mailbox.sources))
            .unwrap_or_default()
    }

    fn named_projects(&self) -> Arc<Vec<ProjectRoots>> {
        let (lock, _) = &*self.0;
        lock.lock()
            .map(|mailbox| Arc::clone(&mailbox.projects))
            .unwrap_or_default()
    }

    fn wait(&self, duration: Duration) -> Option<Activity> {
        let (lock, wake) = &*self.0;
        let guard = lock.lock().ok()?;
        if guard.stop {
            return None;
        }
        let (guard, _) = wake.wait_timeout(guard, duration).ok()?;
        let mut activity = guard.activity;
        activity.visible |= guard.asked.is_some_and(|at| at.elapsed() < ASKED_AWAKE);
        (!guard.stop).then_some(activity)
    }
}

pub struct Worker {
    client: Client,
    join: Option<JoinHandle<()>>,
}

impl Worker {
    pub fn spawn(
        path: PathBuf,
        device: String,
        own: Arc<dyn NodeLink>,
        ai: Arc<AiUsageQueue>,
        mut publish: impl FnMut(Report) + Send + 'static,
    ) -> Result<Self, &'static str> {
        let client = Client(Arc::new((Mutex::new(Mailbox::default()), Condvar::new())));
        let worker_client = client.clone();
        let join = thread::Builder::new()
            .name("hide-usage-ledger".into())
            .spawn(move || {
                let mut previous = None;
                while let Some(activity) = worker_client.wait(Duration::from_millis(1)) {
                    match Engine::open(&path, device.clone(), Arc::clone(&ai)) {
                        Ok(mut engine) => {
                            let mut activity = activity;
                            let mut published = None;
                            loop {
                                // Stored whether or not a window is open; only
                                // a visible window makes it a new report.
                                engine.flush_ai(false);
                                if activity.visible {
                                    engine.sources(&worker_client.named_sources());
                                    engine.prices_step(&own);
                                    engine.step(own.as_ref(), activity);
                                    engine.ask_step(activity);
                                }
                                let interval =
                                    Duration::from_secs(if activity.open { 5 } else { 30 });
                                if published.is_none_or(|at: Instant| at.elapsed() >= interval)
                                    || (activity.visible && engine.ai_dirty)
                                {
                                    let report = engine
                                        .report(activity.visible, &worker_client.named_projects());
                                    if previous.as_ref() != Some(&report) {
                                        publish(report.clone());
                                        previous = Some(report);
                                    }
                                    published = Some(Instant::now());
                                }
                                let Some(next) = worker_client.wait(if activity.visible {
                                    REST
                                } else {
                                    Duration::from_secs(1)
                                }) else {
                                    engine.flush_ai(true);
                                    return;
                                };
                                activity = next;
                            }
                        }
                        Err(code) => {
                            let report = Report {
                                projection: None,
                                // No store, no cost: the tile says it failed
                                // rather than waiting forever (B33).
                                projects: ProjectCosts {
                                    failed: true,
                                    ..ProjectCosts::default()
                                },
                                progress: Vec::new(),
                                failure: Some(code),
                                price_failure: None,
                                devices: Vec::new(),
                                own: Own::default(),
                            };
                            if previous.as_ref() != Some(&report) {
                                diagnostic(code, None, 0);
                                publish(report.clone());
                                previous = Some(report);
                            }
                            if worker_client.wait(RETRY).is_none() {
                                return;
                            }
                        }
                    }
                }
            })
            .map_err(|_| "usage_worker_start_failed")?;
        Ok(Self {
            client,
            join: Some(join),
        })
    }

    pub fn client(&self) -> Client {
        self.client.clone()
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        let (lock, wake) = &*self.client.0;
        if let Ok(mut guard) = lock.lock() {
            guard.stop = true;
            wake.notify_one();
        }
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

/// One machine whose files the ledger reads through its node: this one
/// first, then each device with no Hide of its own.
struct Reader {
    device: String,
    /// A device's node; this machine's own is the one each step is handed.
    link: Option<Arc<dyn NodeLink>>,
    agents: Vec<AgentWork>,
    next: usize,
    /// When a listing of it last succeeded.
    read_at: Option<u64>,
}

impl Reader {
    fn new(
        store: &Store,
        device: String,
        link: Option<Arc<dyn NodeLink>>,
    ) -> Result<Self, &'static str> {
        let agents = Agent::supported()
            .filter(|agent| *agent != Agent::Cursor)
            .map(|agent| {
                Ok(AgentWork {
                    progress: Progress {
                        agent,
                        reading: !store.backfill_complete(&device, agent)?,
                        files_done: 0,
                        files_total: 0,
                        limited: store.limited(&device, agent)?,
                        skipped: 0,
                        failure: None,
                    },
                    queue: VecDeque::new(),
                    active: None,
                    listed: None,
                    failed: false,
                })
            })
            .collect::<Result<Vec<_>, &'static str>>()?;
        Ok(Self {
            device,
            link,
            agents,
            next: 0,
            read_at: None,
        })
    }

    fn status(&self) -> DeviceStatus {
        DeviceStatus {
            device: self.device.clone(),
            as_of_ms: self.read_at,
            failure: self.agents.iter().find_map(|work| work.progress.failure),
            away: false,
        }
    }
}

/// One machine this one opens that runs its own Hide, asked for its days.
struct PeerAsk {
    device: String,
    key: String,
    link: Arc<dyn CoreLink>,
    asking: Option<Asking>,
    /// A pass over every kept day runs: the first day still to ask for.
    pass: Option<Option<String>>,
    /// When the last pass over every kept day ended.
    passed: Option<Instant>,
    next_at: Option<Instant>,
    received_at: Option<u64>,
    failure: Option<&'static str>,
}

/// An ask on its way, with the first day it asked for.
struct Asking {
    since: Option<String>,
    answer: std::sync::mpsc::Receiver<Result<serde_json::Value, String>>,
}

impl PeerAsk {
    fn status(&self) -> DeviceStatus {
        DeviceStatus {
            device: self.device.clone(),
            as_of_ms: self.received_at,
            failure: self.failure,
            away: false,
        }
    }
}

struct AgentWork {
    progress: Progress,
    queue: VecDeque<Candidate>,
    active: Option<(Candidate, Option<Checkpoint>)>,
    listed: Option<Instant>,
    failed: bool,
}

struct Engine {
    store: Store,
    device: String,
    /// This machine's reader first.
    readers: Vec<Reader>,
    next_reader: usize,
    asks: Vec<PeerAsk>,
    dirty: bool,
    daily: Arc<Vec<Daily>>,
    ai: Arc<AiUsageQueue>,
    ai_flushed: Instant,
    /// What the report was last built from. The store may hold newer rows
    /// (`ai_dirty`), which a visible window reads and a hidden one does not.
    ai_rows: Arc<Vec<AiRow>>,
    ai_limited: bool,
    ai_dirty: bool,
    /// The Hide AI days other machines handed this one, with their device.
    peer_ai_rows: Arc<Vec<(String, AiRow)>>,
    /// When each other machine's days were last brought up to date, as
    /// stored, so one that is away is still shown as of then.
    updated: std::collections::BTreeMap<String, u64>,
    /// The machines Hide still knows but cannot reach now (`Reach::Away`).
    away: Vec<String>,
    failure: Option<&'static str>,
    /// Version 3 calls still wait to be moved (`Store::convert`): until they
    /// are, no call is read, counted or pruned.
    converting: bool,
    /// The calls this process moved, logged when the last batch moved.
    converted: u64,
    convert_retry: Option<Instant>,
    /// Compacting is looked at once per open and once after a conversion.
    compacting: bool,
    pruned: Instant,
    pruning: bool,
    prune_retry: Option<Instant>,
    prices: Cache,
    price_fetch: Option<Fetch>,
    price_failure: Option<&'static str>,
    price_retry: Option<Instant>,
    costs: Costs,
}

/// The projects' costs as last built, and what they were built from.
#[derive(Default)]
struct Costs {
    /// Absent until a build succeeded.
    value: Option<Arc<Vec<ProjectCost>>>,
    /// Hide AI's seven days, built with `value`.
    hide_ai: Option<u64>,
    /// Every session's seven days, built with `value`, and built even while
    /// no project is named: a bot's sessions run outside every project too.
    sessions: Option<Arc<project_cost::SessionWeeks>>,
    projects: Arc<Vec<ProjectRoots>>,
    today: String,
    built: Option<Instant>,
    /// New calls the build reads, or a new price table, since the last one.
    dirty: bool,
    /// Hide AI rows written since `hide_ai` was built: only that figure is
    /// built again, from the `ai_daily` rows, not the projects' calls.
    hide_ai_dirty: bool,
    /// The latest build's failure; the last built value stays.
    failure: Option<&'static str>,
    /// The last built value was past `EVENT_LIMIT` and that was logged.
    capacity_logged: bool,
}

impl Costs {
    fn published(&self) -> ProjectCosts {
        ProjectCosts {
            built: self.value.clone(),
            failed: self.failure.is_some(),
            hide_ai_micro_usd: self.hide_ai,
            sessions: self.sessions.clone(),
        }
    }
}

impl Engine {
    fn open(
        path: &std::path::Path,
        device: String,
        ai: Arc<AiUsageQueue>,
    ) -> Result<Self, &'static str> {
        let store = Store::open(path)?;
        let converting = store.converting()?;
        let compacting = !converting && store.compaction_due()?;
        let readers = vec![Reader::new(&store, device.clone(), None)?];
        let daily = Arc::new(store.daily()?);
        // A Hide AI table that cannot be read must not stop the session
        // ledger: it is named once and read again at the next write.
        let (ai_rows, ai_limited, ai_unread) = match (store.ai_rows(), store.ai_limited()) {
            (Ok(rows), Ok(limited)) => (rows, limited, false),
            (Err(code), _) | (_, Err(code)) => {
                diagnostic(code, None, 0);
                (Vec::new(), false, true)
            }
        };
        let ai_rows = Arc::new(ai_rows);
        let peer_ai_rows = match store.peer_ai_rows() {
            Ok(rows) => rows,
            Err(code) => {
                diagnostic(code, None, 0);
                Vec::new()
            }
        };
        let updated = match store.updated() {
            Ok(rows) => rows,
            Err(code) => {
                diagnostic(code, None, 0);
                Vec::new()
            }
        };
        let (prices, price_failure) = match store.prices() {
            Ok(prices) => (prices, None),
            Err(code) => {
                diagnostic(code, None, 0);
                (Cache::default(), Some(code))
            }
        };
        Ok(Self {
            store,
            device,
            readers,
            next_reader: 0,
            asks: Vec::new(),
            dirty: false,
            daily,
            ai,
            ai_flushed: Instant::now(),
            ai_rows,
            ai_limited,
            ai_dirty: ai_unread,
            peer_ai_rows: Arc::new(peer_ai_rows),
            updated: updated
                .into_iter()
                .map(|row| (row.device, row.at))
                .collect(),
            away: Vec::new(),
            failure: None,
            converting,
            converted: 0,
            convert_retry: None,
            compacting,
            pruned: Instant::now(),
            pruning: true,
            prune_retry: None,
            prices,
            price_fetch: None,
            price_failure,
            price_retry: None,
            costs: Costs {
                dirty: true,
                ..Costs::default()
            },
        })
    }

    fn prices_step(&mut self, own: &Arc<dyn NodeLink>) {
        if let Some(outcome) = self.price_fetch.as_mut().and_then(Fetch::take) {
            self.price_fetch = None;
            let outcome = outcome.and_then(|table| {
                let mut cache = self.prices.clone();
                cache.table = Some(table);
                self.store.save_prices(&cache)?;
                self.prices = cache;
                self.costs.dirty = true;
                Ok(())
            });
            self.price_failure = outcome.err();
            if let Some(code) = self.price_failure {
                diagnostic(code, None, 0);
            }
        }
        let now = crate::links::now_ms();
        if self.price_fetch.is_some()
            || !self.prices.due(now)
            || self.price_retry.is_some_and(|at| at.elapsed() < RETRY)
        {
            return;
        }
        // Persist the attempt before any network activity, including failed
        // attempts, so restarts cannot retry more than once per day.
        let mut attempted = self.prices.clone();
        attempted.attempted_at = Some(now);
        match self.store.save_prices(&attempted) {
            Ok(()) => {
                self.prices = attempted;
                match Fetch::start(Arc::clone(own)) {
                    Ok(fetch) => self.price_fetch = Some(fetch),
                    Err(code) => {
                        self.price_failure = Some(code);
                        diagnostic(code, None, 0);
                    }
                }
            }
            Err(code) => {
                self.price_retry = Some(Instant::now());
                if self.price_failure != Some(code) {
                    diagnostic(code, None, 0);
                }
                self.price_failure = Some(code);
            }
        }
    }

    /// One node read and one atomic store step per turn, followed by a rest.
    /// Round-robin selection prevents a large agent history starving another.
    fn step(&mut self, own: &dyn NodeLink, activity: Activity) {
        if self.converting {
            self.convert_step();
            return;
        }
        if self.compacting {
            self.compacting = false;
            // The operator cannot act on a store left larger than it could
            // be: its failure goes to the log, and the next open looks again.
            match self
                .store
                .compaction_due()
                .and_then(|due| due.then(|| self.store.compact()).transpose())
            {
                Ok(Some(())) => diagnostic("usage_store_compacted", None, 0),
                Ok(None) => {}
                Err(code) => diagnostic(code, None, 0),
            }
            return;
        }
        let now = crate::links::now_ms();
        let zone = jiff::tz::TimeZone::system();
        if (self.pruning || self.pruned.elapsed() >= Duration::from_secs(30 * 60))
            && self.prune_retry.is_none_or(|at| at.elapsed() >= RETRY)
        {
            match self.store.prune(now, &zone) {
                Ok(more) => {
                    self.pruning = more;
                    self.pruned = Instant::now();
                    // Pruning removes calls past the 45-day horizon only,
                    // none a project's cost reads.
                    self.dirty = true;
                    // Pruning also ages Hide AI rows out.
                    self.ai_dirty = true;
                    self.prune_retry = None;
                }
                Err(code) => {
                    self.prune_retry = Some(Instant::now());
                    self.failed(code);
                }
            }
            return;
        }
        // Machines take turns, and within one its agents do.
        let reader = self.next_reader % self.readers.len();
        self.next_reader = (reader + 1) % self.readers.len();
        let link = self.readers[reader].link.clone();
        let device = self.readers[reader].device.clone();
        let own: &dyn NodeLink = match &link {
            Some(link) => link.as_ref(),
            None => own,
        };
        let index = self.readers[reader].next;
        self.readers[reader].next = (index + 1) % self.readers[reader].agents.len();
        let work = &mut self.readers[reader].agents[index];
        let agent = work.progress.agent;
        let interval = Duration::from_secs(if activity.open { 3 } else { 30 });
        if work.active.is_none() && work.queue.is_empty() {
            if work
                .listed
                .is_some_and(|at| at.elapsed() < if work.failed { RETRY } else { interval })
            {
                return;
            }
            work.listed = Some(Instant::now());
            let listed: Result<Candidates, _> = call_as(
                own,
                Call::UsageFiles {
                    agent,
                    since_unix_ms: 0,
                },
                CALL_TIMEOUT,
            );
            match listed {
                Ok(listed) if listed.files.len() <= hide_session::usage::CANDIDATE_LIMIT => {
                    if !listed.capped
                        && listed.skipped == 0
                        && let Err(code) = self.store.retire_cursors(&device, agent, &listed.files)
                    {
                        work.fail(code);
                        return;
                    }
                    work.progress.files_done = 0;
                    work.progress.files_total = listed.files.len();
                    work.progress.limited = match self.store.limited(&device, agent) {
                        Ok(limited) => listed.capped || limited,
                        Err(code) => {
                            work.fail(code);
                            return;
                        }
                    };
                    work.progress.skipped = listed.skipped;
                    work.progress.failure = None;
                    work.failed = listed.capped || listed.skipped > 0;
                    if listed.capped {
                        diagnostic(
                            "usage_candidate_capacity",
                            Some(agent),
                            listed.files.len() as u64,
                        );
                    }
                    if listed.skipped > 0 {
                        diagnostic("usage_discovery_skipped", Some(agent), listed.skipped);
                    }
                    work.queue = listed.files.into();
                }
                Ok(_) => {
                    work.fail("usage_list_failed");
                    return;
                }
                Err(error) => {
                    work.fail_because("usage_list_failed", &error);
                    return;
                }
            }
            let empty = work.queue.is_empty();
            self.read_through(reader, now);
            if empty {
                self.finish(reader, index, now, &zone);
            }
            return;
        }
        if work.active.is_none() {
            let Some(candidate) = work.queue.pop_front() else {
                return;
            };
            let path = candidate.path.as_str();
            match self.store.checkpoint(&device, agent, path) {
                Ok(saved) => {
                    if saved.as_ref().is_some_and(|(stamp, checkpoint)| {
                        stamp == &candidate && checkpoint.is_finished()
                    }) {
                        work.progress.files_done += 1;
                        if work.queue.is_empty() {
                            self.finish(reader, index, now, &zone);
                        }
                        return;
                    }
                    work.active = Some((candidate, saved.map(|(_, checkpoint)| checkpoint)));
                }
                Err(code) => {
                    work.fail(code);
                    return;
                }
            }
        }
        let (candidate, checkpoint) = work.active.as_ref().unwrap();
        let step: Result<Step, _> = call_as(
            own,
            Call::UsageRead {
                agent,
                path: candidate.path.clone(),
                checkpoint: checkpoint.clone(),
            },
            CALL_TIMEOUT,
        );
        match step {
            Ok(step) => match self
                .store
                .ingest(&device, agent, candidate, &step, now, &zone)
            {
                Ok(ingested) => {
                    self.dirty |= ingested.added > 0 || ingested.updated > 0;
                    // A backfill of older history leaves the costs as they are.
                    self.costs.dirty |= ingested
                        .newest_ms
                        .is_some_and(|at| at >= project_cost::since(now));
                    work.progress.limited |= ingested.limited > 0;
                    let skipped = step
                        .skipped
                        .values()
                        .copied()
                        .sum::<u64>()
                        .saturating_add(ingested.changed as u64)
                        .saturating_add(ingested.invalid as u64)
                        .saturating_add(ingested.expired as u64);
                    work.progress.skipped = work.progress.skipped.saturating_add(skipped);
                    if skipped > 0 {
                        diagnostic("usage_records_skipped", Some(agent), skipped);
                    }
                    if ingested.limited > 0 {
                        diagnostic("usage_event_capacity", Some(agent), ingested.limited as u64);
                    }
                    if step.has_more {
                        work.active.as_mut().unwrap().1 = Some(step.checkpoint);
                    } else {
                        work.active = None;
                        work.progress.files_done += 1;
                        if work.queue.is_empty() {
                            self.finish(reader, index, now, &zone);
                        }
                    }
                }
                Err(code) => {
                    work.active = None;
                    work.fail(code);
                }
            },
            Err(error) => {
                work.active = None;
                work.fail_because("usage_read_failed", &error);
            }
        }
    }

    /// Takes the other machines the runtime named: a machine still named the
    /// same way keeps its progress, one no longer named stops being read or
    /// asked, and its kept days stay (the operator decided they do).
    fn sources(&mut self, sources: &[Source]) {
        self.away = sources
            .iter()
            .filter(|source| matches!(source.reach, Reach::Away))
            .map(|source| source.device.clone())
            .collect();
        let wanted_read: Vec<(&str, &Arc<dyn NodeLink>)> = sources
            .iter()
            .filter(|source| source.device != self.device)
            .filter_map(|source| match &source.reach {
                Reach::Read(link) => Some((source.device.as_str(), link)),
                Reach::Ask { .. } | Reach::Away => None,
            })
            .collect();
        let kept = self.readers.len();
        self.readers.retain(|reader| {
            reader.device == self.device
                || wanted_read.iter().any(|(device, link)| {
                    *device == reader.device
                        && reader
                            .link
                            .as_ref()
                            .is_some_and(|kept| Arc::ptr_eq(link, kept))
                })
        });
        for (device, link) in wanted_read {
            if self.readers.iter().any(|reader| reader.device == device) {
                continue;
            }
            match Reader::new(&self.store, device.to_owned(), Some(Arc::clone(link))) {
                Ok(mut reader) => {
                    reader.read_at = self.updated.get(device).copied();
                    self.readers.push(reader);
                }
                Err(code) => self.failed(code),
            }
        }
        if self.readers.len() != kept {
            self.next_reader = 0;
        }
        self.asks.retain(|ask| {
            sources.iter().any(|source| {
                source.device == ask.device
                    && matches!(&source.reach, Reach::Ask { key, link }
                        if *key == ask.key && Arc::ptr_eq(link, &ask.link))
            })
        });
        for source in sources {
            let Reach::Ask { key, link } = &source.reach else {
                continue;
            };
            if source.device == self.device
                || self.asks.iter().any(|ask| ask.device == source.device)
            {
                continue;
            }
            self.asks.push(PeerAsk {
                device: source.device.clone(),
                key: key.clone(),
                link: Arc::clone(link),
                asking: None,
                pass: None,
                passed: None,
                next_at: None,
                received_at: self.updated.get(&source.device).copied(),
                failure: None,
            });
        }
    }

    /// Takes each finished ask's answer into the store and sends the asks
    /// that are due: a pass over every kept day, a page at a time, on the
    /// first ask and every `FULL_EVERY`, and the last three days between.
    fn ask_step(&mut self, activity: Activity) {
        let now = crate::links::now_ms();
        let zone = jiff::tz::TimeZone::system();
        let interval = Duration::from_secs(if activity.open { 30 } else { 5 * 60 });
        for index in 0..self.asks.len() {
            let finished = self.asks[index].asking.as_ref().and_then(|asking| {
                match asking.answer.try_recv() {
                    Ok(result) => Some(result),
                    Err(std::sync::mpsc::TryRecvError::Empty) => None,
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        Some(Err("usage_ask_failed".to_owned()))
                    }
                }
            });
            if let Some(result) = finished {
                let Asking { since, .. } = self.asks[index].asking.take().expect("asked");
                let device = self.asks[index].device.clone();
                let outcome = result
                    .map_err(|code| {
                        crate::diagnostic!(serde_json::json!({
                            "component": "usage_ledger", "kind": "usage_ask_failed",
                            "device": device, "reason": code,
                        }));
                        "usage_ask_failed"
                    })
                    .and_then(peer_days::read)
                    .and_then(|answer| {
                        if answer.since != since {
                            return Err("usage_answer_invalid");
                        }
                        let (days, ai) = answer.rows(&device);
                        self.store.receive(&Received {
                            device: &device,
                            since: since.as_deref(),
                            until: answer.until.as_deref(),
                            days: &days,
                            ai: &ai,
                            at: now,
                        })?;
                        Ok(answer.until)
                    });
                let answered = outcome.is_ok();
                let ask = &mut self.asks[index];
                match outcome {
                    Ok(until) => {
                        ask.failure = None;
                        self.dirty = true;
                        self.ai_dirty = true;
                        match (ask.pass.is_some(), until) {
                            // The next page of the pass goes at once.
                            (true, Some(next)) => {
                                ask.pass = Some(Some(next));
                                ask.next_at = None;
                            }
                            (true, None) => {
                                ask.pass = None;
                                ask.passed = Some(Instant::now());
                                ask.received_at = Some(now);
                                ask.next_at = Some(Instant::now() + interval);
                            }
                            (false, _) => {
                                ask.received_at = Some(now);
                                ask.next_at = Some(Instant::now() + interval);
                            }
                        }
                    }
                    Err(code) => {
                        if ask.failure != Some(code) {
                            diagnostic(code, None, 0);
                        }
                        ask.failure = Some(code);
                        ask.next_at = Some(Instant::now() + RETRY);
                    }
                }
                if answered {
                    let device = self.asks[index].device.clone();
                    self.updated.insert(device, now);
                }
            }
            let ask = &mut self.asks[index];
            if ask.asking.is_some() || ask.next_at.is_some_and(|at| at > Instant::now()) {
                continue;
            }
            if ask.pass.is_none() && ask.passed.is_none_or(|at| at.elapsed() >= FULL_EVERY) {
                ask.pass = Some(None);
            }
            let since = match &ask.pass {
                Some(first) => first.clone(),
                None => match super::local_day(now.saturating_sub(2 * super::DAY_MS), &zone) {
                    Ok(day) => Some(day),
                    Err(code) => {
                        ask.failure = Some(code);
                        ask.next_at = Some(Instant::now() + RETRY);
                        continue;
                    }
                },
            };
            let request = serde_json::to_value(peer_days::Ask {
                since: since.clone(),
            })
            .unwrap_or_default();
            let (send, answer) = std::sync::mpsc::sync_channel(1);
            let (link, key) = (Arc::clone(&ask.link), ask.key.clone());
            // Not joined: it holds no store and ends with its ask, at most
            // `ASK_WITHIN`, or sooner when the connection ends; a dropped
            // receiver only makes its send fail.
            let started = thread::Builder::new()
                .name("hide-usage-ask".into())
                .spawn(move || {
                    let _ = send.send(link.usage(&key, request, ASK_WITHIN));
                });
            match started {
                Ok(_) => ask.asking = Some(Asking { since, answer }),
                Err(_) => {
                    ask.failure = Some("usage_ask_start_failed");
                    ask.next_at = Some(Instant::now() + RETRY);
                }
            }
        }
    }

    /// One batch of a version 3 store's calls moved. A failed batch moved
    /// nothing and is tried again after `RETRY`.
    fn convert_step(&mut self) {
        if self.convert_retry.is_some_and(|at| at.elapsed() < RETRY) {
            return;
        }
        match self
            .store
            .convert()
            .and_then(|moved| Ok((moved, self.store.converting()?)))
        {
            Ok((moved, left)) => {
                self.convert_retry = None;
                self.converted += moved as u64;
                if !left {
                    self.converting = false;
                    // The moved calls left their old pages free.
                    self.compacting = true;
                    self.costs.dirty = true;
                    // A failure a batch reported clears with the next read.
                    self.dirty = true;
                    diagnostic("usage_store_converted", None, self.converted);
                }
            }
            Err(code) => {
                self.convert_retry = Some(Instant::now());
                self.failed(code);
            }
        }
    }

    /// A reader's listing is done: its device is read through `now`. For a
    /// device other than this one the time is kept, so the device is shown
    /// as of then while it is away; a failed write is a diagnostic only.
    fn read_through(&mut self, reader: usize, now: u64) {
        let reader = &mut self.readers[reader];
        reader.read_at = Some(now);
        if reader.device == self.device {
            return;
        }
        let device = reader.device.clone();
        if let Err(code) = self.store.read_through(&device, now) {
            diagnostic(code, None, 0);
        }
        self.updated.insert(device, now);
    }

    fn finish(&mut self, reader: usize, index: usize, now: u64, zone: &jiff::tz::TimeZone) {
        let reader = &mut self.readers[reader];
        let work = &mut reader.agents[index];
        if work.progress.reading && !work.failed {
            match self
                .store
                .complete_backfill(&reader.device, work.progress.agent, now, zone)
            {
                Ok(()) => {
                    work.progress.reading = false;
                    self.pruning = true;
                }
                Err(code) => work.fail(code),
            }
        }
    }

    fn failed(&mut self, code: &'static str) {
        if self.failure != Some(code) {
            diagnostic(code, None, 0);
        }
        self.failure = Some(code);
    }

    /// Writes what the routers told since the last write. A failed write is a
    /// diagnostic with the calls it lost, not a screen state: the operator
    /// cannot act on it.
    fn flush_ai(&mut self, force: bool) {
        if !force && self.ai_flushed.elapsed() < AI_BATCH {
            return;
        }
        self.ai_flushed = Instant::now();
        let batch = self.ai.take(&jiff::tz::TimeZone::system());
        if batch.is_empty() {
            return;
        }
        for feature in &batch.unmapped {
            crate::diagnostic!(
                serde_json::json!({ "component": "usage_ledger", "kind": "ai_usage_feature_unmapped", "feature": feature })
            );
        }
        for (code, count) in [
            ("ai_usage_queue_full", batch.dropped),
            ("ai_usage_tokens_invalid", batch.invalid),
            ("ai_usage_day_invalid", batch.lost),
        ] {
            if count > 0 {
                diagnostic(code, None, count);
            }
        }
        if batch.parts.is_empty() && batch.unknown.is_empty() {
            return;
        }
        match self.store.ai_record(&batch.parts, &batch.unknown) {
            Ok(recorded) => {
                self.ai_dirty = true;
                // The projects' cost carries the week's Hide AI figure
                // (PRD project-panel-results B24).
                self.costs.hide_ai_dirty = true;
                if recorded.refused > 0 {
                    diagnostic("ai_usage_row_capacity", None, recorded.refused as u64);
                }
            }
            Err(code) => {
                // The batch is gone with the failed transaction, so every
                // failure names how many calls it lost.
                let lost = batch
                    .parts
                    .iter()
                    .filter(|part| part.starts_attempt)
                    .count() as u64
                    + batch.unknown.iter().map(|u| u.count).sum::<u64>();
                diagnostic(code, None, lost);
            }
        }
    }

    /// A report for a window that is `visible` or not. A hidden window's
    /// report keeps the Hide AI rows it last read, so a call alone makes no
    /// new report and nothing is published for it (B17); the next visible
    /// report reads the newest.
    /// The projects' costs, built again when the projects or the day
    /// changed, or new calls came at most every `COST_REBUILD`. A failed
    /// build keeps the last costs, stays due and is tried again after the
    /// same wait, logged once per cause; the frame says it failed (B33).
    fn project_costs(&mut self, projects: &Arc<Vec<ProjectRoots>>) -> ProjectCosts {
        // Calls still being moved would read as missing; the costs stay
        // pending until the conversion ends.
        if self.converting {
            return self.costs.published();
        }
        let now = crate::links::now_ms();
        let zone = jiff::tz::TimeZone::system();
        let Ok(today) = super::local_day(now, &zone) else {
            return self.costs.published();
        };
        // The first build runs with no project named too: the sessions'
        // weeks need none. Once tried, a failed one waits `COST_REBUILD`
        // like any other.
        let moved = *self.costs.projects != **projects
            || self.costs.today != today
            || (self.costs.built.is_none() && self.costs.sessions.is_none());
        let due = self.costs.dirty
            && self
                .costs
                .built
                .is_none_or(|at| at.elapsed() >= COST_REBUILD);
        if !moved && !due {
            if self.costs.hide_ai_dirty && self.costs.value.is_some() {
                self.costs.hide_ai_dirty = false;
                let hide_ai = today
                    .parse::<jiff::civil::Date>()
                    .map_err(|_| "usage_date_invalid")
                    .and_then(project_cost::first_day)
                    .and_then(|first| {
                        project_cost::hide_ai_cost(
                            &self.store.ai_rows()?,
                            first,
                            self.prices.table.as_ref(),
                            now,
                        )
                    });
                match hide_ai {
                    Ok(value) => self.costs.hide_ai = Some(value),
                    Err(code) => diagnostic(code, None, 0),
                }
            }
            return self.costs.published();
        }
        self.costs.hide_ai_dirty = false;
        self.costs.projects = Arc::clone(projects);
        self.costs.today = today.clone();
        self.costs.built = Some(Instant::now());
        self.costs.dirty = false;
        let built = today
            .parse::<jiff::civil::Date>()
            .map_err(|_| "usage_date_invalid")
            .and_then(|date| {
                let mut preparation = project_cost::Preparation::new(projects, date)?;
                let limited = self.store.recent_calls(
                    &self.device,
                    project_cost::since(now),
                    project_cost::EVENT_LIMIT,
                    |agent, day, event| preparation.add(agent, day, &event),
                )?;
                let table = self.prices.table.as_ref();
                let hide_ai = project_cost::hide_ai_cost(
                    &self.store.ai_rows()?,
                    project_cost::first_day(date)?,
                    table,
                    now,
                )?;
                Ok((preparation.finish(limited, table, now)?, hide_ai, limited))
            });
        match built {
            Ok((prepared, hide_ai, limited)) => {
                self.costs.hide_ai = Some(hide_ai);
                if limited && !self.costs.capacity_logged {
                    diagnostic(
                        "usage_project_cost_capacity",
                        None,
                        project_cost::EVENT_LIMIT as u64,
                    );
                }
                self.costs.capacity_logged = limited;
                self.costs.failure = None;
                self.costs.sessions = Some(Arc::new(prepared.sessions));
                // Nothing named yet: no project's cost is known, not zero.
                self.costs.value = (!projects.is_empty()).then(|| Arc::new(prepared.projects));
            }
            Err(code) => {
                if self.costs.failure != Some(code) {
                    diagnostic(code, None, 0);
                }
                self.costs.failure = Some(code);
                self.costs.dirty = true;
            }
        }
        self.costs.published()
    }

    /// Every other machine the ledger counts that Hide still knows: those
    /// read or asked now, then those away, as of their last update.
    fn devices(&self) -> Vec<DeviceStatus> {
        let mut devices: Vec<DeviceStatus> = self.readers[1..]
            .iter()
            .map(Reader::status)
            .chain(self.asks.iter().map(PeerAsk::status))
            .collect();
        let away: Vec<DeviceStatus> = self
            .updated
            .iter()
            .filter(|(device, _)| {
                self.away.contains(device) && !devices.iter().any(|now| now.device == **device)
            })
            .map(|(device, at)| DeviceStatus {
                device: device.clone(),
                as_of_ms: Some(*at),
                failure: None,
                away: true,
            })
            .collect();
        devices.extend(away);
        devices
    }

    fn report(&mut self, visible: bool, projects: &Arc<Vec<ProjectRoots>>) -> Report {
        if self.ai_dirty && visible {
            match (
                self.store.ai_rows(),
                self.store.ai_limited(),
                self.store.peer_ai_rows(),
            ) {
                (Ok(rows), Ok(limited), Ok(peers)) => {
                    self.ai_rows = Arc::new(rows);
                    self.ai_limited = limited;
                    self.peer_ai_rows = Arc::new(peers);
                    self.ai_dirty = false;
                }
                (Err(code), _, _) | (_, Err(code), _) | (_, _, Err(code)) => {
                    // Read again at the next write, not on every turn.
                    self.ai_dirty = false;
                    self.failed(code);
                }
            }
        }
        if self.dirty {
            match self.store.daily() {
                Ok(daily) => {
                    self.daily = Arc::new(daily);
                    self.dirty = false;
                    self.failure = None;
                }
                Err(code) => self.failed(code),
            }
        }
        let progress: Vec<_> = self.readers[0]
            .agents
            .iter()
            .map(|work| work.progress.clone())
            .collect();
        let projection = match query::prepare(
            &self.daily,
            &query::Hide {
                rows: &self.ai_rows,
                peers: &self.peer_ai_rows,
                limited: self.ai_limited,
            },
            &progress,
            self.prices.table.as_ref(),
            &self.device,
            crate::links::now_ms(),
            &jiff::tz::TimeZone::system(),
        ) {
            Ok(projection) => projection.map(Arc::new),
            Err(code) => {
                self.failed(code);
                None
            }
        };
        Report {
            projection,
            projects: self.project_costs(projects),
            progress,
            failure: self.failure,
            price_failure: self.price_failure,
            devices: self.devices(),
            own: Own {
                daily: Arc::clone(&self.daily),
                ai: Arc::clone(&self.ai_rows),
            },
        }
    }
}

impl AgentWork {
    fn fail(&mut self, code: &'static str) {
        self.fail_with(code, None);
    }

    /// A failed node call, with what the node said: a refusal's own code
    /// (`usage_read_Database`) or how the link failed, so the log tells a
    /// database error from a timeout.
    fn fail_because(&mut self, code: &'static str, error: &crate::node_access::LinkError) {
        self.fail_with(code, Some(crate::links::link_code(error, "node")));
    }

    fn fail_with(&mut self, code: &'static str, reason: Option<String>) {
        if self.progress.failure != Some(code) {
            let agent = self.progress.agent.as_str();
            crate::diagnostic!(serde_json::json!({
                "component": "usage_ledger", "kind": code, "agent": agent, "count": 0, "reason": reason,
            }));
        }
        self.progress.failure = Some(code);
        self.failed = true;
    }
}

fn diagnostic(code: &'static str, agent: Option<Agent>, count: u64) {
    crate::diagnostic!(
        serde_json::json!({ "component": "usage_ledger", "kind": code, "agent": agent.map(|agent| agent.as_str()), "count": count })
    );
}

#[cfg(test)]
mod tests;
