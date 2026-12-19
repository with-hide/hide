//! Advisory locks on files and folders, held by an open descriptor.
//!
//! The lock lives as long as the [`Lock`] and ends with the process that
//! holds it, so a crash never leaves one behind. On Unix it belongs to the
//! open file, not the descriptor: a child another thread starts while the
//! lock is held has a copy of the descriptor until it starts its program
//! (descriptors are close-on-exec), so closing ours would leave the lock held
//! for that moment and a one-try lock elsewhere would find it busy (issue
//! 820). Dropping a [`Lock`] therefore releases it before it closes the
//! descriptor, and it is free at once. It orders cooperating
//! programs and stops nobody else from opening the file. A shared lock admits
//! other shared locks; an exclusive lock admits none. Because the in-process
//! queue is writer-fair (a new shared request waits behind any already-queued
//! exclusive waiter), shared locks are not re-entrant on the same thread: a
//! thread that already holds a shared lock must not request a second shared
//! lock on the same file identity.
//!
//! A folder can be locked as well as a file ([`lock_dir`]), through a
//! descriptor the system can lock, which is not always the one a caller
//! holds. On Unix `flock` takes a folder, but `cap-std` opens its folders with
//! `O_PATH` on Linux and the kernel answers `EBADF` to a lock or a flush on
//! those, so the folder is locked through a fresh descriptor of the same
//! folder. Windows refuses a byte-range lock on a folder altogether, so the
//! lock is on a file of the account's own that stands for the folder.

use std::collections::{HashMap, VecDeque};
use std::fs::{self, File};
use std::io;
use std::sync::{Arc, Condvar, Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use super::Handle;
use super::identity::{self, FileId};

/// How long a wait sleeps after its first try; each later sleep is twice
/// the one before, up to [`POLL`]. Within one process, waiters on the same
/// file identity form a FIFO queue and wake via a condition variable as soon
/// as the predecessor drops its lock; across processes, [`POLL`] caps the
/// backoff low enough that a long waiter does not starve behind fresh
/// contenders (with-hide/hide#4197).
const FIRST_POLL: Duration = Duration::from_millis(1);

/// The longest a wait sleeps between two tries against another process, or
/// between `cancelled` checks while queued in-process.
const POLL: Duration = Duration::from_millis(4);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Mode {
    Shared,
    Exclusive,
}

/// A lock held on a file or folder; dropping it releases the lock.
#[derive(Debug)]
pub struct Lock {
    file: File,
    permit: Option<Permit>,
}

impl Drop for Lock {
    fn drop(&mut self) {
        // Release the OS lock before waking the next in-process waiter so its
        // OS `try_lock` succeeds immediately, and before closing the
        // descriptor so a child forked meanwhile does not keep it held (#820).
        let _ = self.file.unlock();
        drop(self.permit.take());
    }
}

/// How a wait for a lock ended.
#[derive(Debug)]
#[must_use = "a wait that timed out or was cancelled holds no lock"]
pub enum Waited {
    Locked(Lock),
    /// Another holder still had it when the time ran out.
    TimedOut,
    /// `cancelled` answered yes before the lock came free.
    Cancelled,
}

/// Locks `file`, ordering in-process waiters on the same file identity in
/// strict FIFO order and waking them as soon as the previous holder releases
/// it, and polling across processes starting at [`FIRST_POLL`] up to [`POLL`]
/// until `within` has passed or `cancelled` says to stop. A `within` of zero
/// is one try. The lock is held on the descriptor, so the file is kept open
/// for as long as the lock is. Shared locks are not re-entrant on the same
/// thread: because a queued exclusive waiter blocks subsequent shared
/// requests, taking a second shared lock on the same file identity from a
/// thread already holding one can deadlock.
#[allow(clippy::disallowed_methods)] // a production wait, not test code
pub fn lock_file(
    file: File,
    mode: Mode,
    within: Duration,
    cancelled: &dyn Fn() -> bool,
) -> io::Result<Waited> {
    let Ok(id) = identity::file_id_of(&file) else {
        return lock_file_raw(file, mode, within, cancelled);
    };
    let ticket = Ticket::enter(id, mode);
    let deadline = Instant::now() + within;
    let mut pause = FIRST_POLL;
    let mut was_turn = false;
    loop {
        let my_turn = {
            let state = ticket.lock_state();
            state.is_turn(ticket.ticket, mode)
        };
        if my_turn {
            if !was_turn {
                pause = FIRST_POLL;
                was_turn = true;
            }
            if attempt(&file, mode)? {
                let permit = ticket.promote();
                return Ok(Waited::Locked(Lock {
                    file,
                    permit: Some(permit),
                }));
            }
        }
        if cancelled() {
            return Ok(Waited::Cancelled);
        }
        let now = Instant::now();
        if now >= deadline {
            return Ok(Waited::TimedOut);
        }
        let step = pause.min(deadline - now);
        if my_turn {
            std::thread::sleep(step);
        } else {
            let state = ticket.lock_state();
            if !state.is_turn(ticket.ticket, mode) {
                let _ = ticket.slot().changed.wait_timeout(state, step);
            }
        }
        pause = (pause * 2).min(POLL);
    }
}

#[allow(clippy::disallowed_methods)] // fallback when a handle has no FileId
fn lock_file_raw(
    file: File,
    mode: Mode,
    within: Duration,
    cancelled: &dyn Fn() -> bool,
) -> io::Result<Waited> {
    let deadline = Instant::now() + within;
    let mut pause = FIRST_POLL;
    loop {
        if attempt(&file, mode)? {
            return Ok(Waited::Locked(Lock { file, permit: None }));
        }
        if cancelled() {
            return Ok(Waited::Cancelled);
        }
        let now = Instant::now();
        if now >= deadline {
            return Ok(Waited::TimedOut);
        }
        std::thread::sleep(pause.min(deadline - now));
        pause = (pause * 2).min(POLL);
    }
}

/// Locks `file` exclusively as [`lock_file`] does, except that a lock held
/// only shared is waited out for up to `readers` even past `within`: a
/// reader asks with [`held_exclusively`], which holds it for one try, so only
/// an exclusive holder makes this time out, and that one still at `within`.
#[allow(clippy::disallowed_methods)] // a production wait, not test code
pub fn lock_past_readers(file: File, within: Duration, readers: Duration) -> io::Result<Waited> {
    let Ok(id) = identity::file_id_of(&file) else {
        return lock_past_readers_raw(file, within, readers);
    };
    let ticket = Ticket::enter(id, Mode::Exclusive);
    let begun = Instant::now();
    let mut pause = FIRST_POLL;
    let mut was_turn = false;
    loop {
        let (my_turn, in_process_readers_only) = {
            let state = ticket.lock_state();
            let my_turn = state.is_turn(ticket.ticket, Mode::Exclusive);
            let readers_only = !state.exclusive
                && state.shared > 0
                && state
                    .waiters
                    .iter()
                    .take_while(|waiter| waiter.ticket != ticket.ticket)
                    .all(|waiter| waiter.mode == Mode::Shared);
            (my_turn, readers_only)
        };
        if my_turn {
            if !was_turn {
                pause = FIRST_POLL;
                was_turn = true;
            }
            if attempt(&file, Mode::Exclusive)? {
                let permit = ticket.promote();
                return Ok(Waited::Locked(Lock {
                    file,
                    permit: Some(permit),
                }));
            }
        }
        let readers_only = if my_turn {
            // Granted shared, the OS lock is held by external readers alone.
            let shared = attempt(&file, Mode::Shared)?;
            if shared {
                file.unlock()?;
            }
            shared
        } else {
            in_process_readers_only
        };
        let waited = begun.elapsed();
        if waited >= within && !(readers_only && waited < readers) {
            return Ok(Waited::TimedOut);
        }
        let limit = if readers_only {
            readers.max(within)
        } else {
            within
        };
        let step = pause.min(limit.saturating_sub(waited));
        if my_turn {
            std::thread::sleep(step);
        } else {
            let state = ticket.lock_state();
            if !state.is_turn(ticket.ticket, Mode::Exclusive) {
                let _ = ticket.slot().changed.wait_timeout(state, step);
            }
        }
        pause = (pause * 2).min(POLL);
    }
}

#[allow(clippy::disallowed_methods)] // fallback when a handle has no FileId
fn lock_past_readers_raw(file: File, within: Duration, readers: Duration) -> io::Result<Waited> {
    let begun = Instant::now();
    let mut pause = FIRST_POLL;
    loop {
        if attempt(&file, Mode::Exclusive)? {
            return Ok(Waited::Locked(Lock { file, permit: None }));
        }
        // Granted shared, the lock is held by readers alone.
        let readers_only = attempt(&file, Mode::Shared)?;
        if readers_only {
            file.unlock()?;
        }
        let waited = begun.elapsed();
        if waited >= within && !(readers_only && waited < readers) {
            return Ok(Waited::TimedOut);
        }
        let limit = if readers_only {
            readers.max(within)
        } else {
            within
        };
        std::thread::sleep(pause.min(limit.saturating_sub(waited)));
        pause = (pause * 2).min(POLL);
    }
}

/// Whether another holds `file`'s lock exclusively. It takes the lock shared
/// for one try and releases it before it answers, never waiting, so a claim
/// that meets it waits it out ([`lock_past_readers`]) rather than fail.
pub fn held_exclusively(file: &File) -> io::Result<bool> {
    if attempt(file, Mode::Shared)? {
        file.unlock()?;
        Ok(false)
    } else {
        Ok(true)
    }
}

/// Takes a blocking lock for an existing serialization boundary. The guard
/// explicitly releases it on drop, like the bounded acquisition above, and
/// participates in the same in-process FIFO queue so waiters wake immediately.
/// As with [`lock_file`], shared locks are not re-entrant on the same thread.
pub fn lock_file_blocking(file: File, mode: Mode) -> io::Result<Lock> {
    let Ok(id) = identity::file_id_of(&file) else {
        match mode {
            Mode::Shared => file.lock_shared()?,
            Mode::Exclusive => file.lock()?,
        }
        return Ok(Lock { file, permit: None });
    };
    let ticket = Ticket::enter(id, mode);
    {
        let mut state = ticket.lock_state();
        while !state.is_turn(ticket.ticket, mode) {
            state = ticket
                .slot()
                .changed
                .wait(state)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }
    match mode {
        Mode::Shared => file.lock_shared()?,
        Mode::Exclusive => file.lock()?,
    }
    let permit = ticket.promote();
    Ok(Lock {
        file,
        permit: Some(permit),
    })
}

/// Locks the open folder `dir` the way [`lock_file`] locks a file.
pub fn lock_dir(
    dir: &impl Handle,
    mode: Mode,
    within: Duration,
    cancelled: &dyn Fn() -> bool,
) -> io::Result<Waited> {
    lock_file(sys::lock_target(dir)?, mode, within, cancelled)
}

/// One try. `Ok(false)` is "somebody else holds it".
fn attempt(file: &File, mode: Mode) -> io::Result<bool> {
    let tried = match mode {
        Mode::Shared => file.try_lock_shared(),
        Mode::Exclusive => file.try_lock(),
    };
    match tried {
        Ok(()) => Ok(true),
        Err(fs::TryLockError::WouldBlock) => Ok(false),
        Err(fs::TryLockError::Error(error)) => Err(error),
    }
}

// ---- In-process per-FileId FIFO queue -----------------------------------

struct TableEntry {
    refs: usize,
    slot: Arc<Slot>,
}

#[derive(Debug)]
struct Slot {
    state: Mutex<SlotState>,
    changed: Condvar,
}

#[derive(Debug, Default)]
struct SlotState {
    next_ticket: u64,
    exclusive: bool,
    shared: usize,
    waiters: VecDeque<Waiter>,
}

#[derive(Debug)]
struct Waiter {
    ticket: u64,
    mode: Mode,
}

impl Slot {
    fn new() -> Self {
        Self {
            state: Mutex::new(SlotState::default()),
            changed: Condvar::new(),
        }
    }
}

impl SlotState {
    fn is_turn(&self, ticket: u64, mode: Mode) -> bool {
        match mode {
            Mode::Exclusive => {
                !self.exclusive
                    && self.shared == 0
                    && self
                        .waiters
                        .front()
                        .is_some_and(|waiter| waiter.ticket == ticket)
            }
            Mode::Shared => {
                if self.exclusive {
                    return false;
                }
                for waiter in &self.waiters {
                    if waiter.ticket == ticket {
                        return true;
                    }
                    if waiter.mode == Mode::Exclusive {
                        return false;
                    }
                }
                false
            }
        }
    }
}

fn table() -> &'static Mutex<HashMap<FileId, TableEntry>> {
    static TABLE: OnceLock<Mutex<HashMap<FileId, TableEntry>>> = OnceLock::new();
    TABLE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Reference-counted handle to a [`FileId`]'s queue slot. Dropping the last
/// reference removes the map entry so the table stays bounded by live locks
/// and active waiters. Never locked while holding `Slot::state`.
#[derive(Debug)]
struct SlotRef {
    id: FileId,
    slot: Arc<Slot>,
}

impl SlotRef {
    fn acquire(id: FileId) -> Self {
        let mut map = table().lock().unwrap_or_else(PoisonError::into_inner);
        let entry = map.entry(id).or_insert_with(|| TableEntry {
            refs: 0,
            slot: Arc::new(Slot::new()),
        });
        entry.refs += 1;
        Self {
            id,
            slot: Arc::clone(&entry.slot),
        }
    }
}

impl Drop for SlotRef {
    fn drop(&mut self) {
        let mut map = table().lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(entry) = map.get_mut(&self.id) {
            entry.refs -= 1;
            if entry.refs == 0 {
                map.remove(&self.id);
            }
        }
    }
}

struct Ticket {
    slot_ref: Option<SlotRef>,
    ticket: u64,
    mode: Mode,
}

impl Ticket {
    fn enter(id: FileId, mode: Mode) -> Self {
        let slot_ref = SlotRef::acquire(id);
        let ticket = {
            let mut state = slot_ref
                .slot
                .state
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            let ticket = state.next_ticket;
            state.next_ticket = state.next_ticket.wrapping_add(1);
            state.waiters.push_back(Waiter { ticket, mode });
            ticket
        };
        Self {
            slot_ref: Some(slot_ref),
            ticket,
            mode,
        }
    }

    fn slot(&self) -> &Slot {
        &self.slot_ref.as_ref().expect("active ticket").slot
    }

    fn lock_state(&self) -> std::sync::MutexGuard<'_, SlotState> {
        self.slot()
            .state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn promote(mut self) -> Permit {
        let slot_ref = self.slot_ref.take().expect("ticket promoted once");
        {
            let mut state = slot_ref
                .slot
                .state
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            if let Some(pos) = state
                .waiters
                .iter()
                .position(|waiter| waiter.ticket == self.ticket)
            {
                state.waiters.remove(pos);
            }
            match self.mode {
                Mode::Exclusive => state.exclusive = true,
                Mode::Shared => state.shared += 1,
            }
            slot_ref.slot.changed.notify_all();
        }
        Permit {
            slot_ref,
            mode: self.mode,
        }
    }
}

impl Drop for Ticket {
    fn drop(&mut self) {
        if let Some(slot_ref) = self.slot_ref.take() {
            {
                let mut state = slot_ref
                    .slot
                    .state
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner);
                if let Some(pos) = state
                    .waiters
                    .iter()
                    .position(|waiter| waiter.ticket == self.ticket)
                {
                    state.waiters.remove(pos);
                }
                slot_ref.slot.changed.notify_all();
            }
            drop(slot_ref);
        }
    }
}

#[derive(Debug)]
struct Permit {
    slot_ref: SlotRef,
    mode: Mode,
}

impl Drop for Permit {
    fn drop(&mut self) {
        let mut state = self
            .slot_ref
            .slot
            .state
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        match self.mode {
            Mode::Exclusive => state.exclusive = false,
            Mode::Shared => state.shared -= 1,
        }
        self.slot_ref.slot.changed.notify_all();
    }
}

#[cfg(unix)]
mod sys {
    use std::fs::File;
    use std::io;

    use super::Handle;

    pub(super) fn lock_target(dir: &impl Handle) -> io::Result<File> {
        crate::fs::reopen_dir_for_io(dir)
    }
}

#[cfg(windows)]
mod sys {
    use std::fs::File;
    use std::io;
    use std::path::PathBuf;

    use super::Handle;
    use crate::fs::{identity, private};

    /// How many lock files an account ever has: a folder maps to one of them
    /// by its identity, and two folders that map to the same one only wait
    /// for each other (a task holding one and asking for the other waits for
    /// itself until the wait runs out), never lock wrongly. No cleanup is
    /// needed, because the number cannot grow.
    const STRIPES: u64 = 1 << 16;

    /// Windows refuses a byte-range lock on a folder (`ERROR_ACCESS_DENIED`),
    /// and a lock file inside the folder would put a file in the checkout of
    /// whoever is being saved to. So a folder is locked through a file of its
    /// own that lives with the account's local data, named by the folder's
    /// identity. The lock is therefore one account's: two accounts working in
    /// one folder do not exclude each other here as they do under `flock`.
    pub(super) fn lock_target(dir: &impl Handle) -> io::Result<File> {
        let id = identity::file_id_of(dir)?;
        let mut hash = 0xcbf2_9ce4_8422_2325u64;
        for byte in id
            .volume()
            .to_le_bytes()
            .into_iter()
            .chain(id.index().to_le_bytes())
        {
            hash = (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
        }
        let folder = lock_folder()?;
        private::open_or_create_file(&folder.join(format!("{:04x}.lock", hash % STRIPES)))
    }

    /// `<state folder>\hide\locks` (under `%LOCALAPPDATA%`), made private on first use and, when it
    /// was there already, trusted only if the account owns it and nobody else
    /// can change it, since another account that made it first could hold
    /// every lock for ever.
    fn lock_folder() -> io::Result<PathBuf> {
        let mut folder = crate::host::state_dir()?;
        for part in ["hide", "locks"] {
            folder.push(part);
            match private::create_dir(&folder) {
                Ok(()) => {}
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                    if !private::owned_by_current_user(&folder)?
                        || private::others_can_modify(&folder)?
                    {
                        return Err(io::Error::new(
                            io::ErrorKind::PermissionDenied,
                            format!(
                                "{} can be changed by another account, so no lock is kept there",
                                folder.display()
                            ),
                        ));
                    }
                }
                Err(error) => return Err(error),
            }
        }
        Ok(folder)
    }
}
