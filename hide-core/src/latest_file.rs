//! A file that only ever holds the latest value its owner handed over.
//!
//! The runtime holds the authoritative copy; the file lets a daemon that has
//! just started draw it before it has read the world again. The write runs on
//! a thread of its own, never under `Mutex<Runtime>`: the owner hands over an
//! owned value and the thread serializes and replaces the file. One thread
//! and one pending slot per file, so a burst of values writes the newest and
//! skips the rest, and the thread is joined when the file is dropped.
//!
//! Each save has a ticket, and an owner whose next step must not happen
//! before a value is on disk waits for its ticket off the lock
//! ([`Written::wait`]): the write that answers it may carry a newer value.
//!
//! A value whose write failed (a full disk) stays the latest one: the next
//! save replaces it, and the file writes it once more as it is dropped.

use crate::recover::caught;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::Duration;

pub(crate) struct LatestFile<T: Send + 'static> {
    path: PathBuf,
    thread: &'static str,
    /// Diagnostics are `{component}` records of kind `{subject}.save_failed`
    /// and `{subject}.save_join_failed`.
    component: &'static str,
    subject: &'static str,
    encode: fn(&T) -> Result<Vec<u8>, String>,
    slot: Arc<Shared<T>>,
    worker: Mutex<Option<JoinHandle<()>>>,
}

struct Shared<T> {
    slot: Mutex<Slot<T>>,
    /// Rung each time a write ends, for [`Written::wait`].
    ended: Condvar,
}

struct Slot<T> {
    latest: Option<T>,
    active: bool,
    /// The ticket of the newest value handed over, which `latest` holds
    /// while it waits.
    handed: u64,
    /// The newest ticket whose value, or a newer one, reached the disk.
    written: u64,
    /// The newest ticket whose write failed, so its waiters are told.
    failed: u64,
}

/// A wait for one save to reach the disk, held off the owner's lock.
/// The longest a step that must not run before its write is on disk waits
/// for it before it stops: a bot delete's steps and a thread delete's answer.
pub(crate) const DISK_WAIT: Duration = Duration::from_secs(10);

pub(crate) struct Written {
    shared: Arc<dyn Ticketed + Send + Sync>,
    ticket: u64,
}

trait Ticketed {
    fn wait(&self, ticket: u64, limit: Duration) -> Result<(), &'static str>;
}

impl<T: Send> Ticketed for Shared<T> {
    fn wait(&self, ticket: u64, limit: Duration) -> Result<(), &'static str> {
        let slot = self.slot.lock().unwrap_or_else(PoisonError::into_inner);
        let (slot, waited) = self
            .ended
            .wait_timeout_while(slot, limit, |slot| {
                slot.written < ticket && slot.failed < ticket
            })
            .unwrap_or_else(PoisonError::into_inner);
        if slot.written >= ticket {
            Ok(())
        } else if waited.timed_out() {
            Err("save_timeout")
        } else {
            Err("save_failed")
        }
    }
}

impl Written {
    /// Blocks until the value this ticket stands for, or a newer one, is on
    /// disk; refused when its write failed or took past `limit`. Never under
    /// the owner's lock.
    pub(crate) fn wait(&self, limit: Duration) -> Result<(), &'static str> {
        self.shared.wait(self.ticket, limit)
    }
}

impl<T: Send + 'static> LatestFile<T> {
    pub(crate) fn new(
        path: PathBuf,
        thread: &'static str,
        component: &'static str,
        subject: &'static str,
        encode: fn(&T) -> Result<Vec<u8>, String>,
    ) -> Self {
        Self {
            path,
            thread,
            component,
            subject,
            encode,
            slot: Arc::new(Shared {
                slot: Mutex::new(Slot {
                    latest: None,
                    active: false,
                    handed: 0,
                    written: 0,
                    failed: 0,
                }),
                ended: Condvar::new(),
            }),
            worker: Mutex::new(None),
        }
    }

    /// Queues `value` to replace the file. A value still waiting when a newer
    /// one arrives is dropped.
    pub(crate) fn save(&self, value: T) {
        self.hand(value);
    }

    /// [`Self::save`], with the wait for that value to reach the disk.
    pub(crate) fn save_written(&self, value: T) -> Written {
        let ticket = self.hand(value);
        Written {
            shared: Arc::clone(&self.slot) as Arc<dyn Ticketed + Send + Sync>,
            ticket,
        }
    }

    fn hand(&self, value: T) -> u64 {
        let mut slot = self
            .slot
            .slot
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        slot.handed += 1;
        let ticket = slot.handed;
        slot.latest = Some(value);
        if slot.active {
            return ticket;
        }
        let mut worker = self.worker.lock().unwrap_or_else(PoisonError::into_inner);
        // The previous worker has cleared `active` and is returning.
        if let Some(finished) = worker.take() {
            let _ = finished.join();
        }
        let shared = Arc::clone(&self.slot);
        let path = self.path.clone();
        let (component, subject, encode) = (self.component, self.subject, self.encode);
        match std::thread::Builder::new()
            .name(self.thread.to_owned())
            .spawn(move || write_latest(&shared, &path, component, subject, encode))
        {
            Ok(handle) => {
                slot.active = true;
                *worker = Some(handle);
            }
            Err(error) => {
                // Nothing will write it: its waiters are told now.
                slot.failed = ticket;
                self.slot.ended.notify_all();
                crate::diagnostic!(serde_json::json!({
                    "component": self.component,
                    "kind": format!("{}.save_failed", self.subject),
                    "message": format!("worker could not start: {error}"),
                }));
            }
        }
        ticket
    }
}

impl<T: Send + 'static> Drop for LatestFile<T> {
    /// A save queued just before quitting reaches the disk first, and one
    /// whose write failed is tried once more.
    fn drop(&mut self) {
        let worker = self
            .worker
            .get_mut()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        if let Some(worker) = worker
            && worker.join().is_err()
        {
            crate::diagnostic!(serde_json::json!({
                "component": self.component,
                "kind": format!("{}.save_join_failed", self.subject),
            }));
        }
        write_latest(
            &self.slot,
            &self.path,
            self.component,
            self.subject,
            self.encode,
        );
    }
}

/// Why a write failed that panicked; its place is in the log's
/// `core.panicked`.
const PANICKED: &str = "the write panicked";

fn write_latest<T>(
    shared: &Shared<T>,
    path: &Path,
    component: &str,
    subject: &str,
    encode: fn(&T) -> Result<Vec<u8>, String>,
) {
    loop {
        let (value, ticket) = {
            let mut slot = shared.slot.lock().unwrap_or_else(PoisonError::into_inner);
            match slot.latest.take() {
                Some(value) => (value, slot.handed),
                None => {
                    slot.active = false;
                    return;
                }
            }
        };
        // A write that panics failed like any other: the value waits again and
        // whoever waits for it is told.
        let written =
            caught(|| write(path, &value, encode)).unwrap_or_else(|_| Err(PANICKED.into()));
        let stopped = {
            let mut slot = shared.slot.lock().unwrap_or_else(PoisonError::into_inner);
            match &written {
                Ok(()) => slot.written = slot.written.max(ticket),
                Err(_) => slot.failed = slot.failed.max(ticket),
            }
            // Kept unless a newer value came meanwhile, which is written now.
            let stopped = written.is_err() && slot.latest.is_none();
            if stopped {
                slot.latest = Some(value);
                slot.active = false;
            }
            stopped
        };
        shared.ended.notify_all();
        if let Err(reason) = written {
            crate::diagnostic!(serde_json::json!({
                "component": component,
                "kind": format!("{subject}.save_failed"),
                "path": path.to_string_lossy(),
                "message": reason,
            }));
        }
        if stopped {
            return;
        }
    }
}

/// [`LatestFile`] for many files of one owner: one save thread writes each
/// path's newest value, and removes a path handed for removal. What waits is
/// written by its [`Tier`], not by when it was handed: every waiting base
/// before any leaf, every waiting leaf before any waiting root, and every
/// removal after them. So an owner whose
/// root names its leaves (the thread store's index, ADR 0066) never finds a
/// root on disk newer than a leaf handed before it, however values of the
/// same path were folded together while they waited, and never finds a
/// leaf gone while a root that names it waits. A write that fails stops the
/// line there: nothing else is written until the next save tries what
/// waits again, in the same tiers.
pub(crate) struct LatestFiles<T: Send + 'static> {
    companions: Companions<T>,
    committed: fn(&T),
    thread: &'static str,
    component: &'static str,
    subject: &'static str,
    encode: fn(&T) -> Result<Vec<u8>, String>,
    shared: Arc<KeyedShared<T>>,
    worker: Mutex<Option<JoinHandle<()>>>,
    /// A test's save thread that cannot start.
    #[cfg(test)]
    refuse_start: std::sync::atomic::AtomicBool,
}

/// Work on files owned by a leaf, on the same writer before the leaf is
/// replaced or removed. A failure keeps the leaf and stops the same queue.
type Companions<T> = fn(&Path, Option<&T>) -> Result<(), String>;

/// Where a file of a [`LatestFiles`] is written among the files waiting.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Tier {
    /// A file the leaves and roots name (the bots the thread store's files
    /// name): written before any of them.
    Base,
    /// A file no other file of the owner counts on being written after,
    /// but a base.
    Leaf,
    /// A file that names leaves: written only once no leaf waits.
    Root,
}

struct KeyedShared<T> {
    keyed: Mutex<Keyed<T>>,
    /// Rung each time a write ends or the line stops, for a path's wait.
    ended: Condvar,
}

/// One path's newest value waiting, or its removal (`None`).
struct Waiting<T> {
    path: PathBuf,
    value: Option<T>,
    tier: Tier,
    /// What runs once this path is on disk as handed, or newer; it moves to
    /// a newer value of the same path, and waits again with a failed one.
    after: Vec<After>,
}

/// Work an owner runs once a file it handed reaches the disk, on the save
/// thread and outside its lock, such as a count a statistic makes only of
/// what was kept.
pub(crate) type After = Box<dyn FnOnce() + Send>;

impl<T> Waiting<T> {
    /// Its place in the line: bases, leaves, then roots, then removals.
    fn rank(&self) -> u8 {
        match (&self.value, self.tier) {
            (Some(_), Tier::Base) => 0,
            (Some(_), Tier::Leaf) => 1,
            (Some(_), Tier::Root) => 2,
            (None, _) => 3,
        }
    }
}

struct Keyed<T> {
    /// What waits, one entry per path, oldest hand first within a rank.
    queue: Vec<Waiting<T>>,
    /// The path being written now.
    writing: Option<PathBuf>,
    active: bool,
    /// Whether the line stopped at a write that failed, or at a save thread
    /// that could not start; what waits stays for the next save.
    stopped: bool,
}

/// Work that waits for the next write of one path, run once a write handed
/// after it is on disk. Each write carries one step that runs everything
/// added before that write was handed, so a newer write's step covers every
/// older one's, and a step [`AFTER_MAX`] lets go loses no work. What waits
/// is what its owner accepted, and runs once; at most [`AFTER_WORK_MAX`]
/// waits, and work past it, while writes keep failing, is not taken.
#[derive(Clone, Default)]
pub(crate) struct AfterWrites(Arc<Mutex<Added>>);

/// The most work that waits for one path's next write (`AfterWrites`).
const AFTER_WORK_MAX: usize = 256;

#[derive(Default)]
struct Added {
    handed: u64,
    work: Vec<(u64, After)>,
}

impl AfterWrites {
    /// `after` waits for the next write handed; past [`AFTER_WORK_MAX`]
    /// waiting it is not taken, which `subject`'s diagnostic says.
    pub(crate) fn add(&self, after: After, subject: &str) {
        let mut added = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if added.work.len() >= AFTER_WORK_MAX {
            drop(added);
            crate::diagnostic!(serde_json::json!({
                "component": "latest_file", "kind": format!("{subject}.after_refused"),
                "waiting": AFTER_WORK_MAX,
            }));
            return;
        }
        let next = added.handed + 1;
        added.work.push((next, after));
    }

    /// The step the write handed now carries: what was added before it;
    /// none when nothing waits.
    pub(crate) fn hand(&self) -> Vec<After> {
        let mut added = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        added.handed += 1;
        if added.work.is_empty() {
            return Vec::new();
        }
        let through = added.handed;
        let writes = self.clone();
        vec![Box::new(move || writes.run_through(through))]
    }

    fn run_through(&self, through: u64) {
        let ready: Vec<After> = {
            let mut added = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            let (ready, waiting) = std::mem::take(&mut added.work)
                .into_iter()
                .partition(|(tag, _)| *tag <= through);
            added.work = waiting;
            ready.into_iter().map(|(_, work)| work).collect()
        };
        for work in ready {
            work();
        }
    }
}

/// The most work a path keeps to run once it is written; past it, while a
/// stopped line keeps a path waiting, the oldest is let go and said once.
const AFTER_MAX: usize = 64;

/// `older` then `newer`, within [`AFTER_MAX`], the oldest let go first.
fn joined(mut older: Vec<After>, mut newer: Vec<After>, subject: &str) -> Vec<After> {
    older.append(&mut newer);
    let over = older.len().saturating_sub(AFTER_MAX);
    if over > 0 {
        crate::diagnostic!(serde_json::json!({
            "component": "latest_file", "kind": format!("{subject}.after_dropped"),
            "dropped": over,
        }));
        older.drain(..over);
    }
    older
}

impl<T> Keyed<T> {
    /// `path`'s newest value, or its removal, takes the place of what
    /// waited for the same path, and the work to run after it with it.
    fn enqueue(&mut self, mut waiting: Waiting<T>, subject: &str) {
        if let Some(at) = self
            .queue
            .iter()
            .position(|queued| queued.path == waiting.path)
        {
            let older = self.queue.remove(at);
            waiting.after = joined(older.after, std::mem::take(&mut waiting.after), subject);
        } else if waiting.after.len() > AFTER_MAX {
            waiting.after = joined(Vec::new(), std::mem::take(&mut waiting.after), subject);
        }
        self.queue.push(waiting);
    }

    /// The next to write: the first of the lowest rank.
    fn next(&mut self) -> Option<Waiting<T>> {
        let (at, _) = self
            .queue
            .iter()
            .enumerate()
            .min_by_key(|(at, waiting)| (waiting.rank(), *at))?;
        Some(self.queue.remove(at))
    }

    fn pending(&self, path: &Path) -> bool {
        self.writing.as_deref() == Some(path) || self.queue.iter().any(|queued| queued.path == path)
    }
}

/// A wait for one path of a [`LatestFiles`] to reach the disk as handed, or
/// newer.
struct PathWait<T> {
    shared: Arc<KeyedShared<T>>,
    path: PathBuf,
}

impl<T: Send> Ticketed for PathWait<T> {
    fn wait(&self, _ticket: u64, limit: Duration) -> Result<(), &'static str> {
        let keyed = self
            .shared
            .keyed
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let (keyed, _) = self
            .shared
            .ended
            .wait_timeout_while(keyed, limit, |keyed| {
                keyed.pending(&self.path) && !keyed.stopped
            })
            .unwrap_or_else(PoisonError::into_inner);
        if !keyed.pending(&self.path) {
            Ok(())
        } else if keyed.stopped {
            Err("save_failed")
        } else {
            Err("save_timeout")
        }
    }
}

impl<T: Send + 'static> LatestFiles<T> {
    pub(crate) fn new(
        thread: &'static str,
        component: &'static str,
        subject: &'static str,
        encode: fn(&T) -> Result<Vec<u8>, String>,
    ) -> Self {
        Self {
            thread,
            component,
            subject,
            encode,
            companions: |_, _| Ok(()),
            committed: |_| {},
            shared: Arc::new(KeyedShared {
                keyed: Mutex::new(Keyed {
                    queue: Vec::new(),
                    writing: None,
                    active: false,
                    stopped: false,
                }),
                ended: Condvar::new(),
            }),
            worker: Mutex::new(None),
            #[cfg(test)]
            refuse_start: std::sync::atomic::AtomicBool::new(false),
        }
    }

    /// Acknowledge the companion work only after the owning file is replaced.
    pub(crate) fn with_companions(mut self, companions: Companions<T>, committed: fn(&T)) -> Self {
        self.committed = committed;
        self.companions = companions;
        self
    }

    /// Queues `value` to replace `path`, in its `tier`: a value of the same
    /// path still waiting is dropped.
    pub(crate) fn save(&self, path: PathBuf, value: T, tier: Tier) {
        self.save_then(path, value, tier, Vec::new());
    }

    /// [`Self::save`], with `after` run once `path` is on disk as handed
    /// here or newer; never when it is not.
    pub(crate) fn save_then(&self, path: PathBuf, value: T, tier: Tier, after: Vec<After>) {
        self.hand(Waiting {
            path,
            value: Some(value),
            tier,
            after,
        });
    }

    /// Queues `path`'s removal, after every write waiting.
    pub(crate) fn remove(&self, path: PathBuf) {
        self.hand(Waiting {
            path,
            value: None,
            tier: Tier::Leaf,
            after: Vec::new(),
        });
    }

    /// [`Self::remove`], with the wait for the file to be gone.
    pub(crate) fn remove_written(&self, path: PathBuf) -> Written {
        self.remove(path.clone());
        self.written(path)
    }

    /// The wait for `path`, as handed now or newer, to reach the disk,
    /// refused at once while the line is stopped.
    pub(crate) fn written(&self, path: PathBuf) -> Written {
        Written {
            shared: Arc::new(PathWait {
                shared: Arc::clone(&self.shared),
                path,
            }),
            ticket: 0,
        }
    }

    /// Whether a value of `path` waits or is being written, so the file on
    /// disk may still be older than what its owner handed.
    pub(crate) fn pending(&self, path: &Path) -> bool {
        self.shared
            .keyed
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .pending(path)
    }

    fn hand(&self, waiting: Waiting<T>) {
        let mut keyed = self
            .shared
            .keyed
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        keyed.enqueue(waiting, self.subject);
        if keyed.active {
            return;
        }
        // A stopped line tries what waits again.
        keyed.stopped = false;
        let mut worker = self.worker.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(finished) = worker.take() {
            let _ = finished.join();
        }
        let shared = Arc::clone(&self.shared);
        let companions = self.companions;
        let committed = self.committed;
        let (component, subject, encode) = (self.component, self.subject, self.encode);
        #[cfg(test)]
        let refused = self.refuse_start.load(std::sync::atomic::Ordering::Relaxed);
        #[cfg(not(test))]
        let refused = false;
        let started = if refused {
            Err(std::io::Error::other("refused by the test"))
        } else {
            std::thread::Builder::new()
                .name(self.thread.to_owned())
                .spawn(move || {
                    write_each(&shared, component, subject, encode, companions, committed)
                })
        };
        match started {
            Ok(handle) => {
                keyed.active = true;
                *worker = Some(handle);
            }
            Err(error) => {
                // Nothing writes what waits: it stays for the next save, and
                // its waits are refused now.
                keyed.stopped = true;
                self.shared.ended.notify_all();
                crate::diagnostic!(serde_json::json!({
                    "component": self.component,
                    "kind": format!("{}.save_failed", self.subject),
                    "message": format!("worker could not start: {error}"),
                }));
            }
        }
    }
}

impl<T: Send + 'static> Drop for LatestFiles<T> {
    /// Every file handed before quitting reaches the disk first, and a line
    /// a failed write stopped is tried once more.
    fn drop(&mut self) {
        let worker = self
            .worker
            .get_mut()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        if let Some(worker) = worker
            && worker.join().is_err()
        {
            crate::diagnostic!(serde_json::json!({
                "component": self.component,
                "kind": format!("{}.save_join_failed", self.subject),
            }));
        }
        self.shared
            .keyed
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .stopped = false;
        write_each(
            &self.shared,
            self.component,
            self.subject,
            self.encode,
            self.companions,
            self.committed,
        );
    }
}

fn write_each<T>(
    shared: &KeyedShared<T>,
    component: &str,
    subject: &str,
    encode: fn(&T) -> Result<Vec<u8>, String>,
    companions: Companions<T>,
    committed: fn(&T),
) {
    loop {
        let waiting = {
            let mut keyed = shared.keyed.lock().unwrap_or_else(PoisonError::into_inner);
            match keyed.next() {
                Some(waiting) => {
                    keyed.writing = Some(waiting.path.clone());
                    waiting
                }
                None => {
                    keyed.writing = None;
                    keyed.active = false;
                    shared.ended.notify_all();
                    return;
                }
            }
        };
        let path = &waiting.path;
        let done = caught(|| {
            companions(path, waiting.value.as_ref()).and_then(|()| match &waiting.value {
                Some(value) => write(path, value, encode).map(|()| committed(value)),
                None => match std::fs::remove_file(path) {
                    Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
                        Err(format!("could not be removed: {error}"))
                    }
                    _ => Ok(()),
                },
            })
        })
        .unwrap_or_else(|_| Err(PANICKED.into()));
        let mut keyed = shared.keyed.lock().unwrap_or_else(PoisonError::into_inner);
        keyed.writing = None;
        if let Err(reason) = done {
            crate::diagnostic!(serde_json::json!({
                "component": component,
                "kind": format!("{subject}.save_failed"),
                "path": path.to_string_lossy(),
                "message": reason,
            }));
            // The line stops here and the failed value waits again, unless
            // a newer value of its path came meanwhile, which takes what was
            // to run after it; what waits keeps its tiers, so a later root
            // never goes past this leaf.
            match keyed
                .queue
                .iter_mut()
                .find(|queued| queued.path == waiting.path)
            {
                Some(newer) => {
                    newer.after = joined(waiting.after, std::mem::take(&mut newer.after), subject);
                }
                None => keyed.queue.insert(0, waiting),
            }
            keyed.stopped = true;
            keyed.active = false;
            shared.ended.notify_all();
            return;
        }
        shared.ended.notify_all();
        drop(keyed);
        for after in waiting.after {
            let _ = caught(after);
        }
    }
}

fn write<T>(
    path: &Path,
    value: &T,
    encode: fn(&T) -> Result<Vec<u8>, String>,
) -> Result<(), String> {
    write_bytes(path, &encode(value)?)
}

/// A companion file uses the same private replacement as its root.
pub(crate) fn write_bytes(path: &Path, bytes: &[u8]) -> Result<(), String> {
    may_save(path)?;
    if let Some(parent) = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        hide_platform::fs::private::create_dir_all(parent)
            .map_err(|error| format!("folder could not be prepared: {error}"))?;
    }
    hide_platform::fs::atomic::write_file(path, bytes, hide_platform::fs::Access::Private)
        .map(|_| ())
        .map_err(|error| format!("could not be replaced: {error}"))
}

/// Writes `bytes` to `path` unless a file is there already, which is the
/// earliest copy and is kept: a store's copy of the file a schema conversion
/// read, which a build from before can be put back on. Whether it wrote.
pub(crate) fn keep_first_copy(path: &Path, bytes: &[u8]) -> Result<bool, String> {
    if path.exists() {
        return Ok(false);
    }
    hide_platform::fs::atomic::write_file(path, bytes, hide_platform::fs::Access::Private)
        .map(|_| true)
        .map_err(|error| format!("could not be written: {error}"))
}

/// Moves a store's file its loader could not read beside it, named with
/// `now_unix_ms`, so the next save starts a new file and the unreadable one
/// is kept for a person rather than written over. Where it went. One that
/// cannot be opened, as one another program locks, may be whole and is not
/// moved.
pub(crate) fn set_aside(path: &Path, now_unix_ms: u64) -> Result<PathBuf, String> {
    std::fs::File::open(path).map_err(|error| format!("could not be opened: {error}"))?;
    move_aside(path, now_unix_ms)
}

/// [`set_aside`] for a file its owner makes again from what it holds, so
/// one that cannot be opened makes way too.
pub(crate) fn move_aside(path: &Path, now_unix_ms: u64) -> Result<PathBuf, String> {
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or("has no file name")?;
    let aside = path.with_file_name(format!("{name}.unreadable-{now_unix_ms}"));
    if aside.try_exists().map_err(|error| error.to_string())? {
        return Err("could not be set aside: a preserved file has its name".into());
    }
    std::fs::rename(path, &aside).map_err(|error| format!("could not be set aside: {error}"))?;
    Ok(aside)
}

/// The files that still hold what this start could not use, by path: one it
/// could not open, which may be whole and is read by the next start, or one
/// it could not move. No save of this run replaces them ([`may_save`]).
static HELD: Mutex<BTreeSet<PathBuf>> = Mutex::new(BTreeSet::new());

fn held() -> std::sync::MutexGuard<'static, BTreeSet<PathBuf>> {
    HELD.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A store's file its loader could not use: why, and where the original was
/// set aside, or why it stays in its place.
#[derive(Debug)]
pub(crate) struct Unread {
    pub(crate) reason: String,
    pub(crate) kept: Result<PathBuf, String>,
}

impl std::fmt::Display for Unread {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "the file could not be used ({}); ", self.reason)?;
        match &self.kept {
            Ok(kept) => write!(f, "the original was kept at {}", kept.display()),
            Err(why) => write!(
                f,
                "it {why}, so it stays in its place and nothing is saved over it until Hide starts again"
            ),
        }
    }
}

/// The value `decode` reads from the store's file at `path`, `None` when
/// there is no file. One whose content is not of this build is set aside
/// before the caller starts with its defaults, so no later save replaces it;
/// one that could not be opened may be whole and is left for the next start.
pub(crate) fn read_or_set_aside<T>(
    path: &Path,
    cap: u64,
    decode: impl FnOnce(&[u8]) -> Result<T, String>,
) -> Result<Option<T>, Unread> {
    held().remove(path);
    let aside = || set_aside(path, crate::links::now_ms());
    let (reason, kept) = match read_within(path, cap) {
        Capped::Missing => return Ok(None),
        Capped::Failed { reason, .. } => (reason, Err("may be whole".to_owned())),
        Capped::Over(length) => (past_cap(length, cap), aside()),
        Capped::Bytes(bytes) => match decode(&bytes) {
            Ok(value) => return Ok(Some(value)),
            Err(reason) => (reason, aside()),
        },
    };
    if kept.is_err() {
        held().insert(path.to_owned());
    }
    Err(Unread { reason, kept })
}

/// Refuses a save over what this start could not use ([`HELD`]).
pub(crate) fn may_save(path: &Path) -> Result<(), String> {
    if held().contains(path) {
        return Err(
            "holds what Hide could not read as it started; start Hide again to read it".into(),
        );
    }
    Ok(())
}

/// What a read held to a cap came to.
pub(crate) enum Capped {
    Missing,
    /// It holds more than the cap, this much when it was last measured.
    Over(u64),
    /// It could not be read past `bytes`; `held` says another program held
    /// it, which a later read may not meet.
    Failed {
        reason: String,
        bytes: u64,
        held: bool,
    },
    Bytes(Vec<u8>),
}

fn past_cap(length: u64, cap: u64) -> String {
    format!("is {length} bytes, past the {cap} byte cap")
}

/// The file's bytes, or `None` when there is no file; a file past `cap` is
/// refused rather than read.
pub(crate) fn read_capped(path: &Path, cap: u64) -> Result<Option<Vec<u8>>, String> {
    match read_within(path, cap) {
        Capped::Missing => Ok(None),
        Capped::Over(length) => Err(past_cap(length, cap)),
        Capped::Failed { reason, .. } => Err(reason),
        Capped::Bytes(bytes) => Ok(Some(bytes)),
    }
}

/// [`read_capped`], saying each outcome apart and what it cost. The open
/// file is measured and the read itself held to the cap, so one that grows
/// or is replaced meanwhile costs no more.
pub(crate) fn read_within(path: &Path, cap: u64) -> Capped {
    let failed = |doing: &str, error: std::io::Error, bytes: usize| Capped::Failed {
        reason: format!("could not be {doing}: {error}"),
        bytes: bytes as u64,
        held: hide_platform::fs::in_use::held_by_another(&error),
    };
    let file = match hide_platform::fs::atomic::open_when_free(path) {
        Ok(file) => file,
        // A file standing where the folder would be holds none of its files,
        // as Windows answers it.
        Err(error)
            if matches!(
                error.kind(),
                std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory
            ) =>
        {
            return Capped::Missing;
        }
        Err(error) => return failed("opened", error, 0),
    };
    let length = match file.metadata() {
        Ok(file) => file.len(),
        Err(error) => return failed("measured", error, 0),
    };
    if length > cap {
        return Capped::Over(length);
    }
    let mut bytes = Vec::with_capacity(length as usize);
    let mut file = std::io::Read::take(file, cap.saturating_add(1));
    if let Err(error) = std::io::Read::read_to_end(&mut file, &mut bytes) {
        return failed("read", error, bytes.len());
    }
    if bytes.len() as u64 > cap {
        return Capped::Over(bytes.len() as u64);
    }
    Capped::Bytes(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn encode(value: &String) -> Result<Vec<u8>, String> {
        Ok(value.as_bytes().to_vec())
    }

    #[test]
    fn a_saved_value_is_on_disk_once_its_wait_returns() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("value.txt");
        let file = LatestFile::new(path.clone(), "test-save", "test", "test", encode);
        file.save("first".to_owned());
        let written = file.save_written("second".to_owned());
        assert_eq!(written.wait(Duration::from_secs(10)), Ok(()));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "second");
    }

    #[test]
    fn a_write_that_panics_fails_and_the_next_save_reaches_the_disk() {
        fn encode_or_panic(value: &String) -> Result<Vec<u8>, String> {
            assert_ne!(value, "planted");
            encode(value)
        }
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("value.txt");
        let wait = Duration::from_secs(10);
        let file = LatestFile::new(path.clone(), "test-save", "test", "test", encode_or_panic);
        assert_eq!(
            file.save_written("planted".to_owned()).wait(wait),
            Err("save_failed")
        );
        assert_eq!(file.save_written("next".to_owned()).wait(wait), Ok(()));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "next");

        let files = LatestFiles::new("test-save", "test", "test", encode_or_panic);
        files.save(path.clone(), "planted".to_owned(), Tier::Leaf);
        assert_eq!(files.written(path.clone()).wait(wait), Err("save_failed"));
        files.save(path.clone(), "last".to_owned(), Tier::Leaf);
        assert_eq!(files.written(path.clone()).wait(wait), Ok(()));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "last");
    }

    #[test]
    fn many_files_reach_the_disk_newest_value_each_and_a_removal_after_what_came_before() {
        let root = tempfile::tempdir().unwrap();
        let (body, index) = (root.path().join("1.json"), root.path().join("index.json"));
        let files = LatestFiles::new("test-save", "test", "test", encode);
        files.save(body.clone(), "body".to_owned(), Tier::Leaf);
        files.save(index.clone(), "index with 1".to_owned(), Tier::Root);
        files.save(body.clone(), "body again".to_owned(), Tier::Leaf);
        drop(files);
        assert_eq!(std::fs::read_to_string(&body).unwrap(), "body again");
        assert_eq!(std::fs::read_to_string(&index).unwrap(), "index with 1");

        // A removal handed while the body still waits goes after the index
        // that no longer names it, never before.
        let files = LatestFiles::new("test-save", "test", "test", encode);
        files.save(body.clone(), "body last".to_owned(), Tier::Leaf);
        files.save(index.clone(), "index without 1".to_owned(), Tier::Root);
        files.remove(body.clone());
        drop(files);
        assert!(!body.exists());
        assert_eq!(std::fs::read_to_string(&index).unwrap(), "index without 1");
    }

    /// Review O1 and round 3, S3: whatever order values were handed and
    /// folded in, every body waiting is written before the index, and a
    /// removal after both; so a body handed again while the index that
    /// counts on it waits (a failed answer's body saved anew) still goes
    /// first. The bots the two name go before either (PRD Hide Bot 2
    /// review round 1): a thread is never on disk with a bot that is not.
    #[test]
    fn every_waiting_body_goes_before_the_index_and_a_removal_last() {
        let mut keyed = Keyed {
            queue: Vec::new(),
            writing: None,
            active: false,
            stopped: false,
        };
        let mut hand = |name: &str, value: Option<&'static str>, tier: Tier| {
            keyed.enqueue(
                Waiting {
                    path: PathBuf::from(name),
                    value,
                    tier,
                    after: Vec::new(),
                },
                "test",
            );
        };
        hand("1.json", Some("body 1"), Tier::Leaf);
        hand("index.json", Some("index naming 1"), Tier::Root);
        hand("2.json", Some("body 2"), Tier::Leaf);
        hand("index.json", Some("index naming 2"), Tier::Root);
        hand("1.json", None, Tier::Leaf);
        hand("2.json", Some("body 2 answered"), Tier::Leaf);
        hand("bots.json", Some("bots naming b1"), Tier::Base);
        let mut order = Vec::new();
        while let Some(next) = keyed.next() {
            order.push((next.path.to_str().unwrap().to_owned(), next.value));
        }
        assert_eq!(
            order,
            [
                ("bots.json".to_owned(), Some("bots naming b1")),
                ("2.json".to_owned(), Some("body 2 answered")),
                ("index.json".to_owned(), Some("index naming 2")),
                ("1.json".to_owned(), None),
            ]
        );
    }

    /// What an owner runs after a save runs once that path is on disk, the
    /// newer value's write taking the older one's; a write that fails runs
    /// nothing until the next save writes it.
    /// Work added before each write, while a stopped line keeps the path
    /// waiting past [`AFTER_MAX`] writes, still runs once each when the
    /// write lands: the newest write's step covers every older one's.
    #[test]
    fn work_added_before_writes_past_the_cap_runs_once_each() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let ran = Arc::new(AtomicUsize::new(0));
        let writes = AfterWrites::default();
        let mut keyed = Keyed::<&'static str> {
            queue: Vec::new(),
            writing: None,
            active: false,
            stopped: true,
        };
        let added = AFTER_MAX * 2 + 3;
        for _ in 0..added {
            let ran = Arc::clone(&ran);
            writes.add(
                Box::new(move || {
                    ran.fetch_add(1, Ordering::Relaxed);
                }),
                "test",
            );
            keyed.enqueue(
                Waiting {
                    path: PathBuf::from("index.json"),
                    value: Some("index"),
                    tier: Tier::Root,
                    after: writes.hand(),
                },
                "test",
            );
        }
        let waiting = keyed.next().expect("the path waits once");
        assert!(waiting.after.len() <= AFTER_MAX);
        for after in waiting.after {
            after();
        }
        assert_eq!(ran.load(Ordering::Relaxed), added);
        for after in writes.hand() {
            after();
        }
        assert_eq!(ran.load(Ordering::Relaxed), added, "none runs twice");
    }

    /// Work waiting for a write that keeps failing is held within its cap:
    /// what was taken runs once when a write lands, and work past the cap
    /// is not taken.
    #[test]
    fn work_waiting_for_writes_that_fail_is_held_within_its_cap() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let ran = Arc::new(AtomicUsize::new(0));
        let writes = AfterWrites::default();
        let mut failed = Vec::new();
        for _ in 0..AFTER_WORK_MAX + 40 {
            let ran = Arc::clone(&ran);
            writes.add(
                Box::new(move || {
                    ran.fetch_add(1, Ordering::Relaxed);
                }),
                "test",
            );
            // Each write fails, and its step is dropped with it.
            failed.push(writes.hand());
        }
        drop(failed);
        for after in writes.hand() {
            after();
        }
        assert_eq!(ran.load(Ordering::Relaxed), AFTER_WORK_MAX);
        for after in writes.hand() {
            after();
        }
        assert_eq!(ran.load(Ordering::Relaxed), AFTER_WORK_MAX, "none twice");
    }

    /// Work waiting on a path that a stopped line keeps waiting is held
    /// within its cap, the oldest let go first.
    #[test]
    fn work_waiting_on_a_path_is_held_within_its_cap() {
        let mut keyed = Keyed::<&'static str> {
            queue: Vec::new(),
            writing: None,
            active: false,
            stopped: true,
        };
        for _ in 0..AFTER_MAX + 5 {
            keyed.enqueue(
                Waiting {
                    path: PathBuf::from("index.json"),
                    value: Some("index"),
                    tier: Tier::Root,
                    after: vec![Box::new(|| {})],
                },
                "test",
            );
        }
        let waiting = keyed.next().expect("the path waits once");
        assert_eq!(waiting.after.len(), AFTER_MAX);
        assert!(keyed.next().is_none());
    }

    #[test]
    fn work_after_a_save_runs_once_its_file_is_on_disk() {
        let root = tempfile::tempdir().unwrap();
        let folder = root.path().join("bodies");
        std::fs::write(&folder, b"").unwrap();
        let (body, index) = (folder.join("1.json"), root.path().join("index.json"));
        let ran = Arc::new(Mutex::new(Vec::<&'static str>::new()));
        let after = |name: &'static str| -> After {
            let ran = Arc::clone(&ran);
            Box::new(move || ran.lock().unwrap().push(name))
        };
        let files = LatestFiles::new("test-save", "test", "test", encode);
        files.save_then(
            body.clone(),
            "body".to_owned(),
            Tier::Leaf,
            vec![after("body")],
        );
        let held = {
            files.save(index.clone(), "index".to_owned(), Tier::Root);
            files.written(index.clone())
        };
        assert_eq!(held.wait(Duration::from_secs(30)), Err("save_failed"));
        assert!(
            ran.lock().unwrap().is_empty(),
            "nothing runs for a failed write"
        );

        std::fs::remove_file(&folder).unwrap();
        let again = {
            files.save(body.clone(), "body again".to_owned(), Tier::Leaf);
            files.written(body.clone())
        };
        assert_eq!(again.wait(Duration::from_secs(30)), Ok(()));
        drop(files);
        assert_eq!(std::fs::read_to_string(&body).unwrap(), "body again");
        assert_eq!(*ran.lock().unwrap(), ["body"]);
    }

    /// Review round 2, S3: a write that fails stops the line, so the index
    /// handed after a body is not written past it, and a wait on that index
    /// is refused at once; the next save tries the body first, then the
    /// index, and a wait handed with an older value is answered by a newer
    /// one.
    #[test]
    fn a_failed_write_holds_back_what_came_after_it_until_the_next_save() {
        let root = tempfile::tempdir().unwrap();
        // A file where the body's folder would be: nothing is written under it.
        let folder = root.path().join("bodies");
        std::fs::write(&folder, b"").unwrap();
        let (body, index) = (folder.join("1.json"), root.path().join("index.json"));
        let files = LatestFiles::new("test-save", "test", "test", encode);
        files.save(body.clone(), "body 1".to_owned(), Tier::Leaf);
        let held = {
            files.save(index.clone(), "index naming 1".to_owned(), Tier::Root);
            files.written(index.clone())
        };
        assert_eq!(held.wait(Duration::from_secs(30)), Err("save_failed"));
        assert!(!index.exists(), "the index never goes past the failed body");
        assert!(files.pending(&body) && files.pending(&index));

        std::fs::remove_file(&folder).unwrap();
        std::fs::create_dir(&folder).unwrap();
        let first = {
            files.save(index.clone(), "index naming 1, seen".to_owned(), Tier::Root);
            files.written(index.clone())
        };
        files.save(
            index.clone(),
            "index naming 1, seen again".to_owned(),
            Tier::Root,
        );
        let newer = files.written(index.clone());
        assert_eq!(first.wait(Duration::from_secs(30)), Ok(()));
        assert_eq!(newer.wait(Duration::from_secs(30)), Ok(()));
        assert_eq!(std::fs::read_to_string(&body).unwrap(), "body 1");
        assert_eq!(
            std::fs::read_to_string(&index).unwrap(),
            "index naming 1, seen again"
        );
    }

    /// Review round 3, S3: a body whose write failed, saved again while the
    /// index after it still waits, reaches the disk before that index is
    /// tried; a stop at the index (its write fails here) leaves the newer
    /// body on disk with the older index, the order the store reads back.
    #[test]
    fn a_body_saved_again_after_its_write_failed_lands_before_the_waiting_index() {
        let root = tempfile::tempdir().unwrap();
        let folder = root.path().join("bodies");
        std::fs::write(&folder, b"").unwrap();
        let (body, index) = (folder.join("1.json"), root.path().join("index.json"));
        let files = LatestFiles::new("test-save", "test", "test", encode);
        files.save(body.clone(), "body asking".to_owned(), Tier::Leaf);
        let held = {
            files.save(index.clone(), "index asking".to_owned(), Tier::Root);
            files.written(index.clone())
        };
        assert_eq!(held.wait(Duration::from_secs(30)), Err("save_failed"));

        // The body can be written now and the index cannot: a full folder
        // where the index would go.
        std::fs::remove_file(&folder).unwrap();
        std::fs::create_dir(&folder).unwrap();
        std::fs::create_dir_all(index.join("held")).unwrap();
        let answered = {
            files.save(body.clone(), "body answered".to_owned(), Tier::Leaf);
            files.written(body.clone())
        };
        assert_eq!(answered.wait(Duration::from_secs(30)), Ok(()));
        assert_eq!(std::fs::read_to_string(&body).unwrap(), "body answered");
        let held = {
            files.save(index.clone(), "index answered".to_owned(), Tier::Root);
            files.written(index.clone())
        };
        assert_eq!(held.wait(Duration::from_secs(30)), Err("save_failed"));

        std::fs::remove_dir_all(&index).unwrap();
        files.save(folder.join("2.json"), "another".to_owned(), Tier::Leaf);
        drop(files);
        assert_eq!(std::fs::read_to_string(&index).unwrap(), "index answered");
    }

    /// Review round 3, S3: a save thread that cannot start drops nothing:
    /// a wait on what it would have written is refused, and the next save
    /// writes it.
    #[test]
    fn a_save_thread_that_cannot_start_keeps_what_waits_and_refuses_its_wait() {
        let root = tempfile::tempdir().unwrap();
        let index = root.path().join("index.json");
        let files = LatestFiles::new("test-save", "test", "test", encode);
        files
            .refuse_start
            .store(true, std::sync::atomic::Ordering::Relaxed);
        let held = {
            files.save(index.clone(), "index asking".to_owned(), Tier::Root);
            files.written(index.clone())
        };
        assert_eq!(held.wait(Duration::from_secs(10)), Err("save_failed"));
        assert!(files.pending(&index), "nothing was dropped");
        files
            .refuse_start
            .store(false, std::sync::atomic::Ordering::Relaxed);
        files.save(root.path().join("1.json"), "body".to_owned(), Tier::Leaf);
        assert_eq!(held.wait(Duration::from_secs(30)), Ok(()));
        assert_eq!(std::fs::read_to_string(&index).unwrap(), "index asking");
    }

    #[test]
    fn a_path_is_pending_until_its_newest_value_is_written() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("1.json");
        let files = LatestFiles::new("test-save", "test", "test", encode);
        files.save(path.clone(), "value".to_owned(), Tier::Leaf);
        let waited = std::time::Instant::now();
        while files.pending(&path) {
            assert!(waited.elapsed() < Duration::from_secs(30), "the write ends");
            std::thread::yield_now();
        }
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "value");
        assert!(!files.pending(&root.path().join("2.json")));
    }

    /// A save the disk refused is not lost with the run: with no later save,
    /// the store writes it as it is dropped.
    #[test]
    fn a_value_the_disk_refused_is_written_as_the_store_ends() {
        let root = tempfile::tempdir().unwrap();
        let folder = root.path().join("folder");
        std::fs::write(&folder, b"a file where the folder would be").unwrap();
        let path = folder.join("value.txt");
        let file = LatestFile::new(path.clone(), "test-save", "test", "test", encode);
        let written = file.save_written("kept".to_owned());
        assert_eq!(written.wait(Duration::from_secs(10)), Err("save_failed"));
        std::fs::remove_file(&folder).unwrap();
        drop(file);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "kept");
    }

    /// The same for a store of many files, in their order.
    #[test]
    fn files_the_disk_refused_are_written_as_the_store_ends() {
        let root = tempfile::tempdir().unwrap();
        let folder = root.path().join("folder");
        std::fs::write(&folder, b"a file where the folder would be").unwrap();
        let (body, index) = (folder.join("1.json"), folder.join("index.json"));
        let files = LatestFiles::new("test-save", "test", "test", encode);
        files.save(body.clone(), "body".to_owned(), Tier::Leaf);
        files.save(index.clone(), "index".to_owned(), Tier::Root);
        let written = files.written(index.clone());
        assert!(written.wait(Duration::from_secs(10)).is_err());
        std::fs::remove_file(&folder).unwrap();
        drop(files);
        assert_eq!(std::fs::read_to_string(&body).unwrap(), "body");
        assert_eq!(std::fs::read_to_string(&index).unwrap(), "index");
    }

    #[test]
    fn a_wait_whose_write_failed_is_refused_at_once() {
        let root = tempfile::tempdir().unwrap();
        // A file where the folder would be: nothing can be written under it.
        let blocked = root.path().join("blocked");
        std::fs::write(&blocked, b"").unwrap();
        let file = LatestFile::new(
            blocked.join("value.txt"),
            "test-save",
            "test",
            "test",
            encode,
        );
        let written = file.save_written("lost".to_owned());
        assert_eq!(written.wait(Duration::from_secs(10)), Err("save_failed"));
    }
}
