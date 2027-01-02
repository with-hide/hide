//! Local streams between processes of one account: a Unix domain socket on
//! macOS and Linux, a named pipe on Windows, behind one type.
//!
//! The address is a filesystem path on every system, so one name works on
//! all three. On Windows the path is also the pipe's name (the pipe is
//! `\\.\pipe\<path>`) and a small marker file is kept at the path while the listener
//! lives, so "does the path exist" means the same as it does for a socket
//! file.
//!
//! What a caller can rely on, on all three systems (`tests/it/ipc.rs` checks
//! each line):
//!
//! - Reads and writes are byte streams; a peer that closes ends a read with
//!   `Ok(0)`.
//! - A read timeout ends a read with `ErrorKind::TimedOut` once the time has
//!   passed; it never returns early with no data.
//! - A write timeout ends a write a peer that stopped reading holds, with
//!   `TimedOut` once the time has passed and never earlier; a write that had
//!   moved some bytes by then answers with their count. A write cut short so
//!   may leave the peer holding part of what its caller meant as one message,
//!   so every later write on the stream, through any handle, fails with
//!   `TimedOut`.
//! - A stream opened for one exchange ([`LocalStream::connect_until`]) waits
//!   for its connect, and for each later read and write, no later than the
//!   exchange's deadline, and answers `TimedOut` once it has passed, until
//!   [`LocalStream::clear_deadline`] lets it go on as a long-lived stream.
//! - A [`LocalStream::duplicate`] reads on one thread while the original
//!   writes on another, and the bytes of each direction arrive whole.
//! - [`ShutdownHandle::shutdown`] called from another thread ends a read
//!   that is blocked, with `Ok(0)`, and a write a peer that stopped reading
//!   holds, with an error; later reads return `Ok(0)` and later writes fail
//!   with `BrokenPipe`. A peer's read blocked on the other end hears the
//!   shutdown as its end of stream, after the bytes already sent, whichever
//!   handles on the shut end are still held. A Unix socket's `shutdown(2)`
//!   does that; a Windows pipe has no such call, so the shutdown closes its
//!   end's handle once no read or write of this process is inside it
//!   (#2655). What the peer's writes do afterwards differs by system and is
//!   not promised.
//! - [`LocalListener::bind`] fails with `AddrInUse` while another listener
//!   lives at the path, whether or not its queue is full (#403), and replaces
//!   what a dead one left behind. A listener is alive while it holds a lock
//!   on `<path>.lock`, which the kernel ends with the process and the
//!   listener's drop removes along with its path.
//! - Clients that connect and leave never hold up the next connect, whether
//!   or not anyone is in `accept`, up to the listener's backlog (#315): a
//!   socket's queue on Unix, 64 connections plus the listening instances on
//!   Windows.
//! - Past the backlog, macOS refuses a connect at once with
//!   `ConnectionRefused` (its queue holds 128), Windows with `TimedOut` after
//!   its wait, and Linux, whose queue is the system's `somaxconn`, waits for
//!   room instead; either way the listener serves on once `accept` catches
//!   up (#396).
//! - [`ListenerCloser::close`] called from another thread ends an `accept`
//!   that is waiting, with `ConnectionAborted`, and every later one.
//! - Only the account that bound the listener can connect to it, and a
//!   client reaches only its own account's listener: a Windows pipe name is
//!   global, so a connect to a pipe another account holds at that name is
//!   refused with `PermissionDenied`.
//!
//! Where the system cannot answer, the call says `ErrorKind::Unsupported`:
//! a peer's pid where the system does not report it.

use std::fmt;
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

#[cfg(unix)]
use interprocess::local_socket::Stream as RawStream;
#[cfg(unix)]
use interprocess::local_socket::prelude::*;
#[cfg(unix)]
use interprocess::local_socket::{GenericFilePath, Listener as RawListener, ListenerOptions, Name};
#[cfg(windows)]
use sys::Pipe as RawStream;

/// What a listener's path may hold when nobody listens: connecting to it is
/// refused or finds nothing. A connect that times out is a listener that
/// answers too slowly, not an absent one.
fn leftover_connect_error(kind: io::ErrorKind) -> bool {
    matches!(
        kind,
        io::ErrorKind::ConnectionRefused | io::ErrorKind::NotFound
    )
}

/// How long a connect waits for a listener that has not yet accepted. A
/// Unix socket never waits; a Windows pipe whose instances are all busy
/// would wait for ever without it.
#[cfg(windows)]
const CONNECT_BOUND: Duration = Duration::from_secs(2);

/// The connections a Windows listener holds that no `accept` has taken: its
/// queue, the one its accept thread hands on, and its listening instances; a
/// connect past them waits for an instance.
#[cfg(windows)]
pub const HELD_UNACCEPTED: usize = sys::QUEUE + 1 + sys::INSTANCES;

#[cfg(unix)]
fn endpoint_name(path: &Path) -> io::Result<Name<'_>> {
    path.to_fs_name::<GenericFilePath>()
}

/// The pipe a path names: `\\.\pipe\<path>`.
#[cfg(windows)]
fn pipe_name(path: &Path) -> String {
    format!(r"\\.\pipe\{}", path.to_string_lossy())
}

fn timeout_nanos(timeout: Option<Duration>) -> io::Result<u64> {
    match timeout {
        None => Ok(0),
        Some(duration) if duration.is_zero() => Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "a zero timeout is not a timeout",
        )),
        Some(duration) => Ok(u64::try_from(duration.as_nanos()).unwrap_or(u64::MAX)),
    }
}

fn timeout_of(nanos: &AtomicU64) -> Option<Duration> {
    match nanos.load(Ordering::Relaxed) {
        0 => None,
        nanos => Some(Duration::from_nanos(nanos)),
    }
}

/// What every deadline is counted from, so one fits in an atomic.
fn epoch() -> Instant {
    static EPOCH: OnceLock<Instant> = OnceLock::new();
    *EPOCH.get_or_init(Instant::now)
}

/// One past the deadline's offset from [`epoch`], so 0 stays "none"; a
/// deadline from before the epoch is the epoch, which has passed.
fn deadline_nanos(deadline: Instant) -> u64 {
    let offset = deadline.saturating_duration_since(epoch()).as_nanos();
    u64::try_from(offset)
        .unwrap_or(u64::MAX - 1)
        .min(u64::MAX - 1)
        + 1
}

fn deadline_of(nanos: &AtomicU64) -> Option<Instant> {
    match nanos.load(Ordering::Relaxed) {
        0 => None,
        nanos => Some(epoch() + Duration::from_nanos(nanos - 1)),
    }
}

struct Shared {
    raw: RawStream,
    /// The write timeout, which every handle on the stream shares.
    write_timeout: AtomicU64,
    /// A write was cut short, so no later one may follow it.
    write_cut: AtomicBool,
    #[cfg(unix)]
    send_timeout: sys::SendTimeout,
    #[cfg(windows)]
    stop: sys::Stop,
}

/// What one read or write moved, and whether it was cut short: ended by its
/// time, or by a failed wait, before the peer had taken all it was given.
struct Moved {
    count: usize,
    cut: bool,
}

/// One connected end of a local stream.
pub struct LocalStream {
    shared: Arc<Shared>,
    read_timeout: AtomicU64,
    deadline: AtomicU64,
}

impl fmt::Debug for LocalStream {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("LocalStream")
            .finish_non_exhaustive()
    }
}

impl LocalStream {
    fn from_raw(raw: RawStream) -> Self {
        Self {
            shared: Arc::new(Shared {
                raw,
                write_timeout: AtomicU64::new(0),
                write_cut: AtomicBool::new(false),
                #[cfg(unix)]
                send_timeout: sys::SendTimeout::default(),
                #[cfg(windows)]
                stop: sys::Stop::default(),
            }),
            read_timeout: AtomicU64::new(0),
            deadline: AtomicU64::new(0),
        }
    }

    /// Connects to the listener at `path`. `NotFound` or `ConnectionRefused`
    /// when nobody answers there, and `ConnectionRefused` on macOS too when
    /// the listener's backlog is full; `TimedOut` on Windows when a listener
    /// exists but takes no connection within two seconds.
    pub fn connect(path: &Path) -> io::Result<Self> {
        sys::connect(path, None).map(Self::from_raw)
    }

    /// Connects to the listener at `path` for one exchange that must be over
    /// by `deadline`, which then bounds every later read and write on this
    /// handle ([`set_deadline`](Self::set_deadline)). Answers as
    /// [`connect`](Self::connect) does, except that the connect itself waits
    /// for a busy listener (a Windows pipe with no free instance, a Unix
    /// listener whose backlog is full) no later than the deadline and then
    /// answers `TimedOut`, and a deadline already passed is `TimedOut` before
    /// anything is tried.
    pub fn connect_until(path: &Path, deadline: Instant) -> io::Result<Self> {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(io::ErrorKind::TimedOut.into());
        }
        let stream = sys::connect(path, Some(left)).map(Self::from_raw)?;
        stream.set_deadline(deadline);
        Ok(stream)
    }

    /// Bounds every later read and write on this handle by `deadline`: each
    /// waits no longer than its own timeout or the time left, whichever is
    /// shorter, and once the deadline has passed each answers `TimedOut`
    /// without touching the stream. A duplicate made afterwards keeps it.
    pub fn set_deadline(&self, deadline: Instant) {
        self.deadline
            .store(deadline_nanos(deadline), Ordering::Relaxed);
    }

    /// Takes away this handle's deadline, so a stream opened for its first
    /// exchange goes on as a long-lived one; a duplicate made before keeps
    /// its own.
    pub fn clear_deadline(&self) {
        self.deadline.store(0, Ordering::Relaxed);
    }

    /// Bounds every later read. `None` blocks until data, end of stream or a
    /// shutdown. A zero timeout is `InvalidInput`.
    pub fn set_read_timeout(&self, timeout: Option<Duration>) -> io::Result<()> {
        let nanos = timeout_nanos(timeout)?;
        sys::set_read_timeout(&self.shared, timeout)?;
        self.read_timeout.store(nanos, Ordering::Relaxed);
        Ok(())
    }

    /// Bounds every later write. `None` blocks until the peer has taken the
    /// bytes or a shutdown. A zero timeout is `InvalidInput`.
    pub fn set_write_timeout(&self, timeout: Option<Duration>) -> io::Result<()> {
        let nanos = timeout_nanos(timeout)?;
        self.shared.write_timeout.store(nanos, Ordering::Relaxed);
        Ok(())
    }

    /// A second handle on the same stream, so one thread reads while another
    /// writes. A write timeout set through either applies to both; a read
    /// timeout and a deadline belong to the handle they were set on.
    pub fn duplicate(&self) -> Self {
        Self {
            shared: Arc::clone(&self.shared),
            read_timeout: AtomicU64::new(self.read_timeout.load(Ordering::Relaxed)),
            deadline: AtomicU64::new(self.deadline.load(Ordering::Relaxed)),
        }
    }

    /// How long the next read or write may wait: its own `timeout`, cut to
    /// what is left before the deadline. `TimedOut` once the deadline has
    /// passed.
    fn within_deadline(&self, timeout: Option<Duration>) -> io::Result<Option<Duration>> {
        let Some(deadline) = deadline_of(&self.deadline) else {
            return Ok(timeout);
        };
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(io::ErrorKind::TimedOut.into());
        }
        Ok(Some(timeout.map_or(left, |timeout| timeout.min(left))))
    }

    /// A handle another thread uses to end this stream's blocked reads and
    /// writes.
    pub fn shutdown_handle(&self) -> ShutdownHandle {
        ShutdownHandle {
            shared: Arc::clone(&self.shared),
        }
    }

    /// Two connected streams inside this process, for a test double that
    /// stands in for a peer. Nothing outside the process can reach them.
    pub fn pair() -> io::Result<(Self, Self)> {
        sys::pair()
    }

    /// The pid of the process at the other end, when the system reports it.
    pub fn peer_pid(&self) -> io::Result<u32> {
        sys::peer_pid(&self.shared)
    }

    /// Whether the process at the other end runs as this process's account.
    /// On Unix the system names the peer's user; a pipe on Windows admits
    /// only the account that owns it, so its peer always is.
    pub fn peer_is_this_account(&self) -> io::Result<bool> {
        sys::peer_is_this_account(&self.shared)
    }
}

impl Read for LocalStream {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let timeout = self.within_deadline(timeout_of(&self.read_timeout))?;
        sys::read(&self.shared, timeout, buffer)
    }
}

impl Write for LocalStream {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        if self.shared.write_cut.load(Ordering::SeqCst) {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "an earlier write on this stream was cut short",
            ));
        }
        let timeout = self.within_deadline(timeout_of(&self.shared.write_timeout))?;
        let written = sys::write(&self.shared, timeout, buffer)?;
        if written.cut {
            self.shared.write_cut.store(true, Ordering::SeqCst);
            if written.count == 0 {
                return Err(io::ErrorKind::TimedOut.into());
            }
        }
        Ok(written.count)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[cfg(windows)]
impl std::os::windows::io::AsRawHandle for LocalStream {
    /// The pipe's handle, null once the stream was shut down, which closes
    /// it.
    fn as_raw_handle(&self) -> std::os::windows::io::RawHandle {
        sys::raw_handle(&self.shared.raw)
    }
}

/// Ends a [`LocalStream`]'s reads and writes from any thread.
pub struct ShutdownHandle {
    shared: Arc<Shared>,
}

impl fmt::Debug for ShutdownHandle {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ShutdownHandle")
            .finish_non_exhaustive()
    }
}

impl ShutdownHandle {
    /// A read blocked on the stream returns `Ok(0)` and a blocked write
    /// fails; later reads return `Ok(0)` and later writes fail with
    /// `BrokenPipe`. The other end reads what was already sent and then its
    /// end of stream. Idempotent.
    pub fn shutdown(&self) {
        sys::shutdown(&self.shared);
    }
}

/// A bound endpoint that accepts [`LocalStream`]s.
pub struct LocalListener {
    inner: sys::Listener,
    path: PathBuf,
    #[cfg(windows)]
    marker: String,
    // Last, so it is released after the socket is gone: a bind that finds the
    // lock free finds no listener's socket either.
    _presence: Presence,
}

impl fmt::Debug for LocalListener {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("LocalListener")
            .field("path", &self.path)
            .finish_non_exhaustive()
    }
}

impl LocalListener {
    /// Binds `path`, private to the current account from the moment it
    /// exists. `AddrInUse` while another listener holds the path's lock
    /// (`<path>.lock`), whatever state its queue is in, or still answers a
    /// connect (a listener of a build that took no lock); what a dead
    /// listener left at the path is replaced.
    pub fn bind(path: &Path) -> io::Result<Self> {
        // Before any folder or lock is made, so a path the system cannot
        // address fails whole and names itself.
        sys::check_path(path)?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        // Held from before the leftover check to the end of the listener, so
        // two binds at one path take turns and a live listener is known by
        // its lock, not by how a connect to it fails.
        let presence = Presence::claim(path, Duration::ZERO)?;
        clear_leftover(path)?;
        let inner = sys::Listener::bind(path)?;
        #[cfg(windows)]
        let marker = sys::write_marker(path)?;
        Ok(Self {
            inner,
            path: path.to_path_buf(),
            #[cfg(windows)]
            marker,
            _presence: presence,
        })
    }

    /// Waits for the next connection. A client that connected and left
    /// before it was accepted may still be handed out; its stream reads end
    /// of stream at once. `ConnectionAborted` once the listener is closed.
    pub fn accept(&self) -> io::Result<LocalStream> {
        self.inner.accept().map(LocalStream::from_raw)
    }

    /// A handle another thread uses to end this listener's `accept`s.
    pub fn closer(&self) -> ListenerCloser {
        ListenerCloser {
            closing: self.inner.closing(),
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

/// Ends a [`LocalListener`]'s `accept`s from any thread.
#[derive(Clone)]
pub struct ListenerCloser {
    closing: Arc<sys::Closing>,
}

impl fmt::Debug for ListenerCloser {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ListenerCloser")
            .finish_non_exhaustive()
    }
}

impl ListenerCloser {
    /// An `accept` waiting on the listener returns `ConnectionAborted`, and
    /// so does every later one. Idempotent. The path stays the listener's
    /// until it is dropped; on Windows the pipe stops taking connects at the
    /// close.
    pub fn close(&self) {
        self.closing.close();
    }
}

fn listener_closed() -> io::Error {
    io::Error::new(io::ErrorKind::ConnectionAborted, "the listener was closed")
}

#[cfg(windows)]
impl Drop for LocalListener {
    fn drop(&mut self) {
        // The pipe goes with the handle; the marker is this listener's only
        // trace, removed only while it is still this listener's.
        if fs::read_to_string(&self.path).is_ok_and(|text| text == self.marker) {
            let _ = fs::remove_file(&self.path);
        }
    }
}

/// Whether this system can address a local endpoint at `path`: refused, with
/// the path, its length and the limit in the reason, where a Unix socket
/// address cannot hold it; a Windows pipe has no such limit. For a caller
/// that decides where an endpoint goes before the program that binds it
/// starts.
pub fn check_path(path: &Path) -> io::Result<()> {
    sys::check_path(path)
}

/// Whether the entry at `path` has the kind a local listener leaves: a socket
/// on Unix, a marker file on Windows. A link is judged as itself, not followed.
/// This only reads metadata; it neither connects nor removes the entry.
pub fn is_endpoint(path: &Path) -> io::Result<bool> {
    fs::symlink_metadata(path).map(|metadata| sys::is_leftover_kind(&metadata))
}

/// Removes what a listener that ended without its drop (a process killed
/// outright) left at `path`: the endpoint (a socket on Unix, the marker file
/// on Windows) and its `<path>.lock`. Answers whether an endpoint was there.
/// `AddrInUse` while a listener lives at the path, which is told by its lock
/// as [`LocalListener::bind`] tells it, and an error for anything at the path
/// a listener does not leave, which is never removed.
///
/// A caller that knows the listener's process has ended gives `wait` for its
/// lock to go: Windows releases a dead process's file locks a moment after
/// the process ends, so a lock still held then is waited out up to `wait`.
pub fn remove_leftover(path: &Path, wait: Duration) -> io::Result<bool> {
    let presence = Presence::claim(path, wait)?;
    let there = fs::symlink_metadata(path).is_ok();
    clear_leftover(path)?;
    // Dropped while the endpoint is gone: the lock file goes with it.
    drop(presence);
    Ok(there)
}

/// Whether a listener lives at `endpoint`, told by its lock as
/// [`LocalListener::bind`] tells it: held means one lives, free or not there
/// means none does. It creates, removes and waits for nothing, and holds the
/// lock shared for one try, which a bind or a cleaner waits out
/// ([`Presence::claim`]), so asking never makes either fail. An error when the
/// lock file is there but is not the account's own to open, and when the
/// listener that holds it runs as administrator and this process does not
/// (Windows): that one lives and takes no connection of this one's, so the
/// caller may neither use it nor take it for gone.
pub fn listener_lives(endpoint: &Path) -> io::Result<bool> {
    use crate::fs::lock::held_exclusively;
    use crate::fs::private::{made_as_administrator, open_own_file};

    let path = Presence::path(endpoint);
    let file = match open_own_file(&path, false) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(at(&path, error)),
    };
    let held = held_exclusively(&file).map_err(|error| at(&path, error))?;
    // The lock file is the account's whichever of its processes made it; the
    // marker the listener left at its path is its maker's, as its pipe is.
    let elevated = match held.then(|| made_as_administrator(endpoint)) {
        Some(Ok(elevated)) => elevated,
        // Not left there yet: the listener takes its lock first.
        Some(Err(error)) if error.kind() == io::ErrorKind::NotFound => false,
        Some(Err(error)) => return Err(at(endpoint, error)),
        None => false,
    };
    if elevated {
        return Err(at(
            endpoint,
            io::Error::new(
                io::ErrorKind::PermissionDenied,
                "its listener is running as administrator, and this process is not",
            ),
        ));
    }
    Ok(held)
}

/// An exclusive lock on `<endpoint>.lock`, held by a listener from before it
/// binds until it is dropped.
///
/// A refused connect cannot say whether a listener lives: macOS refuses it for
/// a dead socket and for a live listener whose queue is full alike (#403). The
/// kernel ends a lock with its holder, whatever way that holder ends, so a
/// held lock means a live listener and a free one means none.
struct Presence {
    path: PathBuf,
    /// The file this presence locked, which `drop` removes only while it is
    /// still the one at `path`.
    id: crate::fs::identity::FileId,
    _lock: crate::fs::lock::Lock,
}

impl Presence {
    /// How often a claim opens the lock file again because a listener ending
    /// at that moment removed it. Past it, something binds and drops at this
    /// path without pause, which is reported rather than waited out.
    const REOPENS: usize = 8;

    /// How long a claim waits out readers past its own wait: a reader
    /// ([`listener_lives`]) holds the lock shared for one try and no longer.
    const READERS: Duration = Duration::from_secs(5);

    fn path(endpoint: &Path) -> PathBuf {
        let mut name = endpoint.as_os_str().to_owned();
        name.push(".lock");
        PathBuf::from(name)
    }

    /// `AddrInUse` while another listener holds the lock. The lock file is
    /// the account's own private regular file, opened as itself: a link, a
    /// file of another account or one with a second name is refused rather
    /// than followed or locked, as it may sit in a folder others can write.
    fn claim(endpoint: &Path, wait: Duration) -> io::Result<Self> {
        use crate::fs::identity::{file_id_nofollow, file_id_of};
        use crate::fs::lock::{Waited, lock_past_readers};
        use crate::fs::private::open_own_file;

        let path = Self::path(endpoint);
        for _ in 0..Self::REOPENS {
            let file = open_own_file(&path, true).map_err(|error| at(&path, error))?;
            let opened = file_id_of(&file).map_err(|error| at(&path, error))?;
            match lock_past_readers(file, wait, Self::READERS).map_err(|error| at(&path, error))? {
                Waited::Locked(lock) => {
                    // A listener that ended removed its file while it still
                    // held the lock, so a file opened just before that is no
                    // longer the one at the path; locking it excludes no one.
                    // Only "not there" means that: any other answer is a
                    // failure of this claim.
                    match file_id_nofollow(&path) {
                        Ok(current) if current == opened => {
                            return Ok(Self {
                                path,
                                id: opened,
                                _lock: lock,
                            });
                        }
                        Ok(_) => {}
                        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                        Err(error) => return Err(at(&path, error)),
                    }
                }
                Waited::TimedOut | Waited::Cancelled => return Err(already_answers(endpoint)),
            }
        }
        Err(io::Error::new(
            io::ErrorKind::WouldBlock,
            format!("{} kept changing while it was claimed", path.display()),
        ))
    }
}

impl Drop for Presence {
    fn drop(&mut self) {
        // Removed while the lock is still held, which is what `claim`'s
        // identity check relies on, and only while the file at the path is
        // still the one locked: a file put there since (a cleaner ran, a
        // later bind made its own) is another listener's lock to keep. The
        // lock is released as the field drops.
        let still_ours = crate::fs::identity::file_id_nofollow(&self.path)
            .is_ok_and(|current| current == self.id);
        if still_ours {
            let _ = fs::remove_file(&self.path);
        }
    }
}

/// `error` with the file it concerns, same kind: a lock that cannot be taken
/// (no `flock` on the filesystem, a name too long once `.lock` is added) must
/// say which file.
fn at(path: &Path, error: io::Error) -> io::Error {
    io::Error::new(error.kind(), format!("{}: {error}", path.display()))
}

/// Removes what a dead listener left at `path`, and refuses a live one.
///
/// Only what a listener leaves is removed: a socket on Unix, the marker file
/// on Windows. Anything else at the path is the caller's, and `bind` fails
/// rather than delete it. The caller holds the path's [`Presence`], so no
/// listener of this build is alive.
///
/// The connect that follows is a transition path for a listener of a build
/// that bound without the lock, which `Presence` cannot see. Remove it, and
/// the `ConnectionRefused` reading it leans on (the #403 hole), once no
/// supported build binds without the lock.
fn clear_leftover(path: &Path) -> io::Result<()> {
    let Ok(metadata) = fs::symlink_metadata(path) else {
        return Ok(());
    };
    if !sys::is_leftover_kind(&metadata) {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            format!("{} exists and is not a local endpoint", path.display()),
        ));
    }
    match LocalStream::connect(path) {
        Ok(_) => Err(already_answers(path)),
        Err(error) if error.kind() == io::ErrorKind::TimedOut => Err(already_answers(path)),
        Err(error) if leftover_connect_error(error.kind()) => match fs::remove_file(path) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        },
        Err(error) => Err(error),
    }
}

/// The pid of the process at the other end of a connected Unix socket.
/// `Unsupported` where the system does not report it.
#[cfg(target_os = "macos")]
fn peer_pid_of_fd(socket: &impl std::os::fd::AsFd) -> io::Result<u32> {
    use std::os::fd::AsRawFd;
    let mut pid: libc::pid_t = 0;
    let mut size = std::mem::size_of::<libc::pid_t>() as libc::socklen_t;
    // SAFETY: the output pointers refer to initialized stack values and the
    // descriptor stays owned by `socket` for the whole call.
    let result = unsafe {
        libc::getsockopt(
            socket.as_fd().as_raw_fd(),
            libc::SOL_LOCAL,
            libc::LOCAL_PEERPID,
            (&mut pid as *mut libc::pid_t).cast(),
            &mut size,
        )
    };
    if result != 0 {
        return Err(io::Error::last_os_error());
    }
    u32::try_from(pid)
        .ok()
        .filter(|pid| *pid > 0)
        .ok_or_else(|| io::Error::from(io::ErrorKind::Unsupported))
}

#[cfg(target_os = "linux")]
fn peer_pid_of_fd(socket: &impl std::os::fd::AsFd) -> io::Result<u32> {
    use std::os::fd::AsRawFd;
    // SAFETY: an all-zero `ucred` is a valid value.
    let mut credentials: libc::ucred = unsafe { std::mem::zeroed() };
    let mut size = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
    // SAFETY: the output pointers are writable for their declared sizes and
    // the descriptor stays owned by `socket` for the whole call.
    let result = unsafe {
        libc::getsockopt(
            socket.as_fd().as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            (&mut credentials as *mut libc::ucred).cast(),
            &mut size,
        )
    };
    if result != 0 {
        return Err(io::Error::last_os_error());
    }
    u32::try_from(credentials.pid)
        .ok()
        .filter(|pid| *pid > 0)
        .ok_or_else(|| io::Error::from(io::ErrorKind::Unsupported))
}

/// The user id of the process at the other end of a connected Unix socket.
#[cfg(target_os = "macos")]
fn peer_uid_of_fd(socket: &impl std::os::fd::AsFd) -> io::Result<libc::uid_t> {
    use std::os::fd::AsRawFd;
    let mut uid: libc::uid_t = 0;
    let mut gid: libc::gid_t = 0;
    // SAFETY: the output pointers refer to initialized stack values and the
    // descriptor stays owned by `socket` for the whole call.
    if unsafe { libc::getpeereid(socket.as_fd().as_raw_fd(), &mut uid, &mut gid) } != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(uid)
}

#[cfg(target_os = "linux")]
fn peer_uid_of_fd(socket: &impl std::os::fd::AsFd) -> io::Result<libc::uid_t> {
    use std::os::fd::AsRawFd;
    // SAFETY: an all-zero `ucred` is a valid value.
    let mut credentials: libc::ucred = unsafe { std::mem::zeroed() };
    let mut size = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
    // SAFETY: the output pointers are writable for their declared sizes and
    // the descriptor stays owned by `socket` for the whole call.
    let result = unsafe {
        libc::getsockopt(
            socket.as_fd().as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            (&mut credentials as *mut libc::ucred).cast(),
            &mut size,
        )
    };
    if result != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(credentials.uid)
}

fn already_answers(path: &Path) -> io::Error {
    io::Error::new(
        io::ErrorKind::AddrInUse,
        format!("a listener already answers at {}", path.display()),
    )
}

#[cfg(unix)]
mod sys {
    use std::net::Shutdown;
    use std::os::fd::{AsFd, AsRawFd};
    use std::os::unix::net::UnixStream;
    use std::sync::atomic::AtomicBool;
    use std::time::Instant;

    use interprocess::local_socket::ListenerNonblockingMode;
    use interprocess::os::unix::local_socket::ListenerOptionsExt as _;

    use super::*;

    /// A connect with no `wait` blocks as the system's does: on Linux, until
    /// a listener whose backlog is full takes it. With one it never waits
    /// longer than `wait` and then ends `TimedOut`, as a Windows connect to a
    /// busy pipe does.
    ///
    /// The bounded connect is a blocking one, on Linux on a socket whose
    /// send timeout is `wait`, which Linux's connect waits for a full backlog
    /// by. macOS refuses a full backlog at once, so it sets none: it refuses
    /// every socket option once the peer has closed, which a listener that
    /// answers and closes the connection at once does before the connect is
    /// back (with-hide/hide-private#616). It is not
    /// interprocess's nonblocking connect: on Linux a full backlog answers a
    /// nonblocking connect `EAGAIN`, no connect is under way, and that
    /// connect waits for the socket to be writable, which an unconnected one
    /// is at once, so it hands back a stream that never connected.
    pub(super) fn connect(path: &Path, wait: Option<Duration>) -> io::Result<RawStream> {
        check_path(path)?;
        let Some(wait) = wait else {
            return RawStream::connect(endpoint_name(path)?);
        };
        connect_within(path, wait)
            .map(|socket| interprocess::os::unix::uds_local_socket::Stream::from(socket).into())
    }

    fn connect_within(path: &Path, wait: Duration) -> io::Result<std::os::fd::OwnedFd> {
        use std::os::fd::{FromRawFd, OwnedFd};
        use std::os::unix::ffi::OsStrExt;

        let bytes = path.as_os_str().as_bytes();
        // SAFETY: an all-zero `sockaddr_un` is a valid, empty address.
        let mut address: libc::sockaddr_un = unsafe { std::mem::zeroed() };
        if bytes.is_empty() || bytes.contains(&0) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "a socket path must be a non-empty name with no NUL byte",
            ));
        }
        address.sun_family = libc::AF_UNIX as libc::sa_family_t;
        for (slot, byte) in address.sun_path.iter_mut().zip(bytes) {
            *slot = *byte as libc::c_char;
        }
        // Where the system can, the socket is close-on-exec from the moment
        // it exists, so a program another thread starts never inherits it.
        #[cfg(not(target_vendor = "apple"))]
        let kind = libc::SOCK_STREAM | libc::SOCK_CLOEXEC;
        #[cfg(target_vendor = "apple")]
        let kind = libc::SOCK_STREAM;
        // SAFETY: a plain socket call; the descriptor is owned at once.
        let fd = unsafe { libc::socket(libc::AF_UNIX, kind, 0) };
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: `fd` was just created and nothing else owns it.
        let socket = unsafe { OwnedFd::from_raw_fd(fd) };
        // macOS has no atomic flag; interprocess sets it the same way there.
        // SAFETY: a flag call on the descriptor `socket` owns.
        #[cfg(target_vendor = "apple")]
        if unsafe { libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC) } != 0 {
            return Err(io::Error::last_os_error());
        }
        #[cfg(not(target_vendor = "apple"))]
        set_send_timeout(fd, Some(wait))?;
        #[cfg(target_vendor = "apple")]
        let _ = wait;
        let length = std::mem::size_of::<libc::sockaddr_un>() as libc::socklen_t;
        // SAFETY: the address is filled within its size and outlives the call.
        if unsafe { libc::connect(fd, (&raw const address).cast(), length) } != 0 {
            let error = io::Error::last_os_error();
            return Err(match error.raw_os_error() {
                // The send timeout ran out while the backlog stayed full.
                Some(libc::EAGAIN | libc::EINPROGRESS) => io::ErrorKind::TimedOut.into(),
                // A signal ended the wait; the deadline's own clock is the
                // caller's, who asks again only while time is left.
                Some(libc::EINTR) => io::ErrorKind::Interrupted.into(),
                _ => error,
            });
        }
        // The stream's writes are bounded by its own deadline, not this one.
        #[cfg(not(target_vendor = "apple"))]
        set_send_timeout(fd, None)?;
        Ok(socket)
    }

    #[cfg(not(target_vendor = "apple"))]
    fn set_send_timeout(fd: libc::c_int, timeout: Option<Duration>) -> io::Result<()> {
        // A zero `timeval` is no timeout, so a wait under a microsecond is
        // rounded up to one.
        let timeout = timeout.map(|timeout| timeout.max(Duration::from_micros(1)));
        let value = libc::timeval {
            tv_sec: timeout.map_or(0, |timeout| {
                libc::time_t::try_from(timeout.as_secs()).unwrap_or(libc::time_t::MAX)
            }),
            // Under a million, which `suseconds_t` holds on every system (an
            // `i32` on macOS, an `i64` on Linux).
            tv_usec: timeout.map_or(0, |timeout| timeout.subsec_micros() as libc::suseconds_t),
        };
        // SAFETY: `value` is a `timeval` that outlives the call.
        let set = unsafe {
            libc::setsockopt(
                fd,
                libc::SOL_SOCKET,
                libc::SO_SNDTIMEO,
                (&raw const value).cast(),
                std::mem::size_of::<libc::timeval>() as libc::socklen_t,
            )
        };
        if set == 0 {
            Ok(())
        } else {
            Err(io::Error::last_os_error())
        }
    }

    /// Refuses a path a socket address cannot hold, with the path, its length
    /// and the limit in the reason. The address holds `sun_path` bytes and a
    /// terminating NUL (104 on macOS, 108 on Linux), and the system's own
    /// refusal names none of it. A path never moves to another place here: a
    /// caller that owns the folder shortens it.
    pub(super) fn check_path(path: &Path) -> io::Result<()> {
        use std::os::unix::ffi::OsStrExt;

        // SAFETY: an all-zero `sockaddr_un` is a valid, empty address.
        let address: libc::sockaddr_un = unsafe { std::mem::zeroed() };
        let capacity = address.sun_path.len();
        let length = path.as_os_str().as_bytes().len();
        if length >= capacity {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!(
                    "the socket path {} is {length} bytes, and a Unix socket path (sun_path) must be shorter than {capacity}",
                    path.display()
                ),
            ));
        }
        Ok(())
    }

    /// A listener leaves a socket; a regular file or directory is not its.
    pub(super) fn is_leftover_kind(metadata: &fs::Metadata) -> bool {
        use std::os::unix::fs::FileTypeExt;
        metadata.file_type().is_socket()
    }

    pub(super) fn set_read_timeout(_: &Shared, _: Option<Duration>) -> io::Result<()> {
        // Applied by `read`, which waits for the socket to be readable before
        // it reads. `SO_RCVTIMEO` would do the same, but macOS refuses to set
        // it (`EINVAL`) once the peer has closed, even while bytes the peer
        // sent are still waiting to be read.
        Ok(())
    }

    /// Returns once a read would not block: data, end of stream or an error,
    /// which the read that follows reports. `TimedOut` after `timeout`; with
    /// none, it waits until then.
    fn wait_readable(shared: &Shared, timeout: Option<Duration>) -> io::Result<()> {
        let RawStream::UdSocket(socket) = &shared.raw;
        let descriptor = socket.inner().as_raw_fd();
        let deadline = timeout.map(|timeout| Instant::now() + timeout);
        loop {
            let millis = match deadline {
                Some(deadline) => {
                    let remaining = deadline.saturating_duration_since(Instant::now());
                    if remaining.is_zero() {
                        return Err(io::ErrorKind::TimedOut.into());
                    }
                    // Rounded up, so the wait is never shorter than asked.
                    remaining.as_micros().div_ceil(1000).min(i32::MAX as u128) as libc::c_int
                }
                None => -1,
            };
            let mut poll = libc::pollfd {
                fd: descriptor,
                events: libc::POLLIN,
                revents: 0,
            };
            // SAFETY: `poll` is a live local and the descriptor stays owned
            // by the stream for the whole call.
            let ready = unsafe { libc::poll(&mut poll, 1, millis) };
            if ready > 0 {
                return Ok(());
            }
            if ready < 0 {
                let error = io::Error::last_os_error();
                if error.kind() != io::ErrorKind::Interrupted {
                    return Err(error);
                }
            }
        }
    }

    /// A read with a timeout waits for the socket in `poll` first, and so
    /// does every read on macOS, whose `recv` blocked on a local socket
    /// sometimes sleeps through its peer's shutdown, and then through its
    /// own end's, while `poll` wakes for both (with-hide/hide-private#351).
    /// The `recv` that follows a ready `poll` returns at once.
    pub(super) fn read(
        shared: &Shared,
        timeout: Option<Duration>,
        buffer: &mut [u8],
    ) -> io::Result<usize> {
        if timeout.is_some() || cfg!(target_vendor = "apple") {
            wait_readable(shared, timeout)?;
        }
        let mut raw = &shared.raw;
        raw.read(buffer)
    }

    /// The send timeout the socket carries now (`SO_SNDTIMEO`), as
    /// nanoseconds plus one, zero for none, so a write whose timeout has not
    /// changed sets nothing.
    #[derive(Default)]
    pub(super) struct SendTimeout(AtomicU64);

    fn apply_send_timeout(shared: &Shared, timeout: Option<Duration>) -> io::Result<()> {
        let nanos = timeout_nanos(timeout)?;
        if shared.send_timeout.0.load(Ordering::Relaxed) == nanos {
            return Ok(());
        }
        match shared.raw.set_send_timeout(timeout) {
            Ok(()) => {
                shared.send_timeout.0.store(nanos, Ordering::Relaxed);
                Ok(())
            }
            // macOS refuses any socket option once the peer has closed, and
            // then the send that follows fails at once without waiting, so
            // the send's own failure is the answer.
            Err(error)
                if cfg!(target_vendor = "apple") && error.kind() == io::ErrorKind::InvalidInput =>
            {
                Ok(())
            }
            Err(error) => Err(error),
        }
    }

    /// With a `timeout`, the socket's send timeout bounds the send, renewed
    /// for the time left when the system ends it early. Not a send that
    /// never blocks: macOS ignores `MSG_DONTWAIT` on a local socket.
    pub(super) fn write(
        shared: &Shared,
        timeout: Option<Duration>,
        buffer: &[u8],
    ) -> io::Result<Moved> {
        let mut raw = &shared.raw;
        let deadline = timeout.map(|timeout| Instant::now() + timeout);
        let mut wait = timeout;
        loop {
            apply_send_timeout(shared, wait)?;
            match raw.write(buffer) {
                Ok(count) => {
                    // A send ends short of its buffer only when its time ran
                    // out or a signal stopped it.
                    let cut = count < buffer.len()
                        && deadline.is_some_and(|deadline| Instant::now() >= deadline);
                    return Ok(Moved { count, cut });
                }
                Err(error)
                    if matches!(
                        error.kind(),
                        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                    ) =>
                {
                    let Some(deadline) = deadline else {
                        return Err(error);
                    };
                    let left = deadline.saturating_duration_since(Instant::now());
                    if left.is_zero() {
                        return Ok(Moved {
                            count: 0,
                            cut: true,
                        });
                    }
                    wait = Some(left);
                }
                Err(error) => return Err(error),
            }
        }
    }

    pub(super) fn shutdown(shared: &Shared) {
        let RawStream::UdSocket(socket) = &shared.raw;
        let _ = socket.inner().shutdown(Shutdown::Both);
    }

    pub(super) fn peer_pid(shared: &Shared) -> io::Result<u32> {
        let RawStream::UdSocket(socket) = &shared.raw;
        peer_pid_of_fd(socket.inner())
    }

    pub(super) fn peer_is_this_account(shared: &Shared) -> io::Result<bool> {
        let RawStream::UdSocket(socket) = &shared.raw;
        // SAFETY: geteuid has no preconditions and cannot fail.
        Ok(peer_uid_of_fd(socket.inner())? == unsafe { libc::geteuid() })
    }

    pub(super) fn pair() -> io::Result<(LocalStream, LocalStream)> {
        let (first, second) = std::os::unix::net::UnixStream::pair()?;
        Ok((
            LocalStream::from_raw(RawStream::UdSocket(first.into())),
            LocalStream::from_raw(RawStream::UdSocket(second.into())),
        ))
    }

    /// A Unix socket queues a connection until it is accepted, a dropped one
    /// included, so `accept` only has to be free to stop: it waits on the
    /// listener and on a wake socket together, and the listener never blocks.
    pub(super) struct Listener {
        raw: RawListener,
        wake: UnixStream,
        closing: Arc<Closing>,
    }

    pub(super) struct Closing {
        closed: AtomicBool,
        signal: UnixStream,
    }

    impl Closing {
        pub(super) fn close(&self) {
            self.closed.store(true, Ordering::SeqCst);
            // The wake end then reads end of stream, which `poll` reports.
            let _ = self.signal.shutdown(Shutdown::Both);
        }
    }

    impl Listener {
        pub(super) fn bind(path: &Path) -> io::Result<Self> {
            let raw = listen(path)?;
            let (wake, signal) = UnixStream::pair()?;
            Ok(Self {
                raw,
                wake,
                closing: Arc::new(Closing {
                    closed: AtomicBool::new(false),
                    signal,
                }),
            })
        }

        pub(super) fn closing(&self) -> Arc<Closing> {
            Arc::clone(&self.closing)
        }

        pub(super) fn accept(&self) -> io::Result<RawStream> {
            let RawListener::UdSocket(listener) = &self.raw;
            loop {
                if self.closing.closed.load(Ordering::SeqCst) {
                    return Err(listener_closed());
                }
                let mut polls = [
                    libc::pollfd {
                        fd: listener.as_fd().as_raw_fd(),
                        events: libc::POLLIN,
                        revents: 0,
                    },
                    libc::pollfd {
                        fd: self.wake.as_raw_fd(),
                        events: libc::POLLIN,
                        revents: 0,
                    },
                ];
                // SAFETY: `polls` is a live local array of two entries and
                // both descriptors stay open for the whole call.
                let ready = unsafe { libc::poll(polls.as_mut_ptr(), 2, -1) };
                if ready < 0 {
                    let error = io::Error::last_os_error();
                    if error.kind() == io::ErrorKind::Interrupted {
                        continue;
                    }
                    return Err(error);
                }
                if polls[1].revents != 0 {
                    return Err(listener_closed());
                }
                match self.raw.accept() {
                    Ok(stream) => {
                        // macOS hands out a nonblocking listener's
                        // connections nonblocking too.
                        stream.set_nonblocking(false)?;
                        return Ok(stream);
                    }
                    // Another thread took it between the poll and here.
                    Err(error) if error.kind() == io::ErrorKind::WouldBlock => {}
                    Err(error) => return Err(error),
                }
            }
        }
    }

    fn listen(path: &Path) -> io::Result<RawListener> {
        let create = |with_mode: bool| {
            let mut options = ListenerOptions::new()
                .name(endpoint_name(path)?)
                .nonblocking(ListenerNonblockingMode::Accept)
                .reclaim_name(true);
            if with_mode {
                // Applied before bind, so the socket is never visible with
                // looser permissions.
                options = options.mode(0o600);
            }
            options.create_sync()
        };
        match create(true) {
            Ok(listener) => Ok(listener),
            Err(error) if error.kind() == io::ErrorKind::Unsupported => {
                // The system cannot fix the mode before bind. Tighten it
                // right after; the parent folder is the account's own.
                use std::os::unix::fs::PermissionsExt;
                let listener = create(false)?;
                fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;
                Ok(listener)
            }
            Err(error) => Err(error),
        }
    }
}

#[cfg(windows)]
mod sys {
    use std::ffi::c_void;
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use std::sync::atomic::AtomicBool;
    use std::sync::{Mutex, mpsc};
    use std::time::Instant;

    use interprocess::os::windows::security_descriptor::{
        AsSecurityDescriptor, SecurityDescriptor,
    };
    use windows_sys::Win32::Foundation::{
        ERROR_ACCESS_DENIED, ERROR_BROKEN_PIPE, ERROR_IO_PENDING, ERROR_NO_DATA,
        ERROR_OPERATION_ABORTED, ERROR_PIPE_CONNECTED, ERROR_PIPE_NOT_CONNECTED, HANDLE,
        INVALID_HANDLE_VALUE, STATUS_PENDING, WAIT_OBJECT_0, WAIT_TIMEOUT,
    };
    use windows_sys::Win32::Security::SECURITY_ATTRIBUTES;
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_FLAG_OVERLAPPED, FlushFileBuffers, PIPE_ACCESS_DUPLEX,
        ReadFile, WriteFile,
    };
    use windows_sys::Win32::System::IO::{
        CancelIoEx, GetOverlappedResult, GetOverlappedResultEx, OVERLAPPED,
    };
    use windows_sys::Win32::System::Pipes::{
        ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, GetNamedPipeClientProcessId,
        GetNamedPipeServerProcessId, PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS,
        PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES, PIPE_WAIT, PeekNamedPipe,
    };
    use windows_sys::Win32::System::Threading::{
        CreateEventW, INFINITE, ResetEvent, SetEvent, WaitForMultipleObjects,
    };

    use super::*;

    /// Connects with a bounded wait, `CONNECT_BOUND` or `wait` if that is
    /// shorter: the default of `connect` waits for ever for a pipe whose
    /// instances are all busy, so every connection is bounded.
    pub(super) fn connect(path: &Path, wait: Option<Duration>) -> io::Result<RawStream> {
        use interprocess::ConnectWaitMode;
        use interprocess::os::windows::named_pipe::{DuplexPipeStream, pipe_mode::Bytes};

        let name = pipe_name(path);
        let wait = wait.map_or(CONNECT_BOUND, |wait| wait.min(CONNECT_BOUND));
        let pipe = DuplexPipeStream::<Bytes>::connect_by_path_with_wait_mode(
            name.as_str(),
            ConnectWaitMode::Timeout(wait),
        )
        .map_err(|error| match error.kind() {
            // The wait mode documents `TimedOut` and reports `WouldBlock`.
            io::ErrorKind::WouldBlock => io::Error::from(io::ErrorKind::TimedOut),
            _ => error,
        })?;
        let handle = OwnedHandle::try_from(pipe)
            .map_err(|_| io::Error::other("a fresh pipe stream is not split"))?;
        // A pipe name is not inside the folder its path names, so the folder's
        // access list does not keep another account from creating it first.
        if !crate::fs::private::handle_owned_by_current_user(&handle)? {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                format!(
                    "the listener at {} belongs to another account",
                    path.display()
                ),
            ));
        }
        Ok(Pipe::new(handle, false))
    }

    /// One connected end of a pipe.
    ///
    /// Not `interprocess`'s stream: the only way into it from a handle
    /// reopens the handle (`ReOpenFile`), and a reopen relative to a pipe
    /// handle is a new client connect to the same pipe. With one instance
    /// listening, as `interprocess`'s own listener keeps, that connect fails
    /// and the original is kept; with several, it takes another instance and
    /// the original end is closed, so the peer's next write fails with "the
    /// pipe is being closed" and the instance taken waits for ever.
    pub(super) struct Pipe {
        /// The end's handle, until a shutdown or the drop closes it. A read
        /// or write copies its value out and does not hold the lock while it
        /// waits: [`enter`] is what keeps the handle open under it.
        handle: Mutex<Option<OwnedHandle>>,
        /// The listener's end, which asks for the client's pid.
        server: bool,
        /// Whether anything was written, which the peer may not have read.
        written: AtomicBool,
    }

    impl Pipe {
        fn new(handle: OwnedHandle, server: bool) -> Self {
            Self {
                handle: Mutex::new(Some(handle)),
                server,
                written: AtomicBool::new(false),
            }
        }

        fn held(&self) -> std::sync::MutexGuard<'_, Option<OwnedHandle>> {
            self.handle
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
        }

        /// The handle's value, null once the end is closed.
        fn raw(&self) -> HANDLE {
            self.held()
                .as_ref()
                .map_or(std::ptr::null_mut(), |handle| handle.as_raw_handle())
        }

        /// Cancels every read and write pending on the end, under the
        /// handle's lock so the cancel never names a handle already closed.
        fn cancel(&self) {
            if let Some(handle) = self.held().as_ref() {
                // SAFETY: the handle is open while the lock is held; a null
                // overlapped pointer cancels every pending request on it.
                let _ = unsafe { CancelIoEx(handle.as_raw_handle(), std::ptr::null()) };
            }
        }

        /// Closes the end, which is what tells the peer it ended: its reads
        /// take what was already sent and then end.
        /// Closing throws away what this end wrote and the peer has not read
        /// yet, so an end that wrote is kept open by a thread of its own
        /// until the peer has read it all or gone (`FlushFileBuffers`), as
        /// `interprocess` does. The answer a listener writes just before it
        /// drops the stream is how the pane bootstrap replies.
        fn close(&self) {
            let Some(handle) = self.held().take() else {
                return;
            };
            if !self.written.load(Ordering::Relaxed) {
                return;
            }
            // A thread that cannot start drops the handle, which closes it.
            let _ = std::thread::Builder::new()
                .name("hide-ipc-linger".to_owned())
                .spawn(move || {
                    // SAFETY: the handle is open for the whole call.
                    unsafe { FlushFileBuffers(handle.as_raw_handle()) };
                });
        }

        /// One read or write, overlapped as the handle was opened, waited for
        /// on this thread's own event so a read and a write on two threads
        /// never take each other's completion. With a `timeout`, an operation
        /// still pending once it has passed is cancelled and comes back cut
        /// short, with the count of what it moved before the cancel took.
        /// Every exit waits until the operation has ended, since until then
        /// the system may still use the caller's buffer.
        fn io(
            handle: HANDLE,
            timeout: Option<Duration>,
            start: impl FnOnce(HANDLE, *mut OVERLAPPED) -> i32,
        ) -> io::Result<Moved> {
            thread_local! {
                static EVENT: std::cell::OnceCell<OwnedHandle> = const { std::cell::OnceCell::new() };
            }
            EVENT.with(|cell| {
                let event = match cell.get() {
                    Some(event) => event,
                    None => {
                        let made = event()?;
                        cell.get_or_init(|| made)
                    }
                };
                let deadline = timeout.map(|timeout| Instant::now() + timeout);
                // SAFETY: an all-zero OVERLAPPED is valid; only the event is set.
                let mut overlapped: OVERLAPPED = unsafe { std::mem::zeroed() };
                overlapped.hEvent = event.as_raw_handle();
                if start(handle, &mut overlapped) == 0 {
                    let code = last_error_code();
                    if code != ERROR_IO_PENDING {
                        return Err(os_error(code));
                    }
                }
                let mut transferred = 0_u32;
                let Some(deadline) = deadline else {
                    // SAFETY: the operation started on this OVERLAPPED, which
                    // stays on this frame until this wait has seen it end.
                    if unsafe { GetOverlappedResult(handle, &overlapped, &mut transferred, 1) } == 0
                    {
                        return Err(io::Error::last_os_error());
                    }
                    return Ok(Moved {
                        count: transferred as usize,
                        cut: false,
                    });
                };
                // A wait can end up to a timer tick before the time it was
                // given, so it is renewed until the deadline has passed. What
                // breaks the loop is a failed wait's error, or none for time
                // that ran out.
                let failure = loop {
                    let left = deadline.saturating_duration_since(Instant::now());
                    if left.is_zero() {
                        break None;
                    }
                    // Rounded up, so no wait is shorter than asked; `INFINITE`
                    // is the one value it may not reach.
                    let millis = u32::try_from(left.as_micros().div_ceil(1000))
                        .unwrap_or(INFINITE)
                        .min(INFINITE - 1);
                    // SAFETY: the operation started on this OVERLAPPED, which
                    // stays on this frame until a wait has seen it end.
                    let done = unsafe {
                        GetOverlappedResultEx(handle, &overlapped, &mut transferred, millis, 0)
                    };
                    if done != 0 {
                        return Ok(Moved {
                            count: transferred as usize,
                            cut: false,
                        });
                    }
                    let code = last_error_code();
                    if code == WAIT_TIMEOUT {
                        continue;
                    }
                    if ended(&overlapped) {
                        // The operation's own failure.
                        return Err(os_error(code));
                    }
                    // The wait failed with the operation still running.
                    break Some(os_error(code));
                };
                cancel_until_ended(handle, &overlapped);
                match finished(handle, &overlapped) {
                    Ok(count) => Ok(Moved { count, cut: false }),
                    Err((count, error))
                        if error.raw_os_error() == Some(ERROR_OPERATION_ABORTED as i32) =>
                    {
                        match failure {
                            Some(failure) if count == 0 => Err(failure),
                            _ => Ok(Moved { count, cut: true }),
                        }
                    }
                    Err((_, error)) => Err(error),
                }
            })
        }

        fn peer_pid(&self, handle: HANDLE) -> io::Result<u32> {
            let mut pid = 0_u32;
            // SAFETY: the caller is inside the handle, which keeps it open,
            // and the out pointer refers to a live local.
            let answered = unsafe {
                if self.server {
                    GetNamedPipeClientProcessId(handle, &mut pid)
                } else {
                    GetNamedPipeServerProcessId(handle, &mut pid)
                }
            };
            if answered == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(pid)
        }
    }

    /// Whether the operation started on `overlapped` has ended
    /// (`HasOverlappedIoCompleted`).
    fn ended(overlapped: *const OVERLAPPED) -> bool {
        // SAFETY: the caller keeps the OVERLAPPED alive; the system writes
        // `Internal` while the operation runs, so it is read fresh.
        let status = unsafe { std::ptr::read_volatile(std::ptr::addr_of!((*overlapped).Internal)) };
        status != STATUS_PENDING as usize
    }

    /// How long one look at a cancelled operation waits before cancelling
    /// it again.
    const CANCEL_LOOK: u32 = 10;

    /// Cancels the operation started on `overlapped` and waits until it has
    /// ended. A cancel the system refuses, or that finds nothing yet, is
    /// tried again rather than trusted: until the operation ends its buffer
    /// may not be released, so an unbounded wait on a cancel that did not
    /// take would never return.
    fn cancel_until_ended(handle: HANDLE, overlapped: &OVERLAPPED) {
        let mut transferred = 0_u32;
        while !ended(overlapped) {
            // SAFETY: cancels only the operation started on this OVERLAPPED,
            // which the caller keeps alive until this returns.
            unsafe { CancelIoEx(handle, overlapped) };
            // SAFETY: as above; the wait is bounded and its answer is not
            // used, `ended` decides.
            unsafe { GetOverlappedResultEx(handle, overlapped, &mut transferred, CANCEL_LOOK, 0) };
        }
    }

    /// What an ended operation moved, or its failure with the count it had
    /// moved first.
    fn finished(handle: HANDLE, overlapped: &OVERLAPPED) -> Result<usize, (usize, io::Error)> {
        let mut transferred = 0_u32;
        // SAFETY: the operation has ended, so this does not wait.
        if unsafe { GetOverlappedResult(handle, overlapped, &mut transferred, 0) } == 0 {
            return Err((transferred as usize, io::Error::last_os_error()));
        }
        Ok(transferred as usize)
    }

    /// An end nobody shut down closes with its last handle.
    impl Drop for Pipe {
        fn drop(&mut self) {
            self.close();
        }
    }

    impl Pipe {
        /// Reads into `buffer` through `handle`, the caller's hold inside
        /// this end.
        fn read(handle: HANDLE, buffer: &mut [u8]) -> io::Result<usize> {
            let length = u32::try_from(buffer.len()).unwrap_or(u32::MAX);
            let data = buffer.as_mut_ptr();
            // SAFETY: the buffer outlives the operation, which `io` waits for.
            Self::io(handle, None, |handle, overlapped| unsafe {
                ReadFile(handle, data, length, std::ptr::null_mut(), overlapped)
            })
            .map(|read| read.count)
        }

        /// Writes from `buffer`, waiting at most `timeout` for the peer to
        /// take the bytes.
        fn write_within(
            &self,
            handle: HANDLE,
            buffer: &[u8],
            timeout: Option<Duration>,
        ) -> io::Result<Moved> {
            let length = u32::try_from(buffer.len()).unwrap_or(u32::MAX);
            let data = buffer.as_ptr();
            // SAFETY: the buffer outlives the operation, which `io` waits for.
            let written = Self::io(handle, timeout, |handle, overlapped| unsafe {
                WriteFile(handle, data, length, std::ptr::null_mut(), overlapped)
            })?;
            self.written.store(true, Ordering::Relaxed);
            Ok(written)
        }
    }

    /// A named pipe has no address limit like a Unix socket's.
    pub(super) fn check_path(_path: &Path) -> io::Result<()> {
        Ok(())
    }

    /// The marker file is the only thing a listener leaves on Windows.
    pub(super) fn is_leftover_kind(metadata: &fs::Metadata) -> bool {
        metadata.file_type().is_file()
    }

    /// The owner of the pipe and nobody else; inherited rights are cut off.
    const PRIVATE_SDDL: &str = "D:P(A;;GA;;;OW)";
    /// Waits between looks at a pipe that has no data yet, growing to a cap.
    const FIRST_PAUSE: Duration = Duration::from_millis(1);
    const LONGEST_PAUSE: Duration = Duration::from_millis(4);
    /// How long `shutdown` keeps cancelling a read or write still starting.
    const SHUTDOWN_ATTEMPTS: u32 = 200;

    /// `cancelled` ends the stream; `inside` counts the calls that hold the
    /// end's handle (a read, a write, a look at what waits, the peer's pid),
    /// so a `shutdown` that raced one cancels again until it has left, and
    /// the handle is closed only once none is left.
    #[derive(Default)]
    pub(super) struct Stop {
        cancelled: AtomicBool,
        inside: std::sync::atomic::AtomicUsize,
    }

    /// One call's hold inside the end's handle, which stays open until the
    /// hold is dropped.
    struct Inside<'a> {
        shared: &'a Shared,
        handle: HANDLE,
    }

    impl Drop for Inside<'_> {
        fn drop(&mut self) {
            leave(self.shared);
        }
    }

    /// Enters the end's handle for one call; none once the stream was shut
    /// down. The count goes up before the cancel is read, and a shutdown
    /// sets the cancel before it reads the count, so either this call sees
    /// the cancel and never touches the handle, or the shutdown sees the
    /// call and leaves the handle open until it has left.
    fn enter(shared: &Shared) -> Option<Inside<'_>> {
        let stop = &shared.stop;
        stop.inside.fetch_add(1, Ordering::SeqCst);
        if stop.cancelled.load(Ordering::SeqCst) {
            leave(shared);
            return None;
        }
        Some(Inside {
            shared,
            handle: shared.raw.raw(),
        })
    }

    fn leave(shared: &Shared) {
        let stop = &shared.stop;
        if stop.inside.fetch_sub(1, Ordering::SeqCst) == 1 && stop.cancelled.load(Ordering::SeqCst)
        {
            close_if_idle(shared);
        }
    }

    /// Closes a shut end's handle once no call is inside it: the last call
    /// to leave does, or the shutdown itself when none was inside.
    fn close_if_idle(shared: &Shared) {
        if shared.stop.inside.load(Ordering::SeqCst) == 0 {
            shared.raw.close();
        }
    }

    pub(super) fn raw_handle(raw: &RawStream) -> *mut c_void {
        raw.raw()
    }

    pub(super) fn set_read_timeout(_: &Shared, _: Option<Duration>) -> io::Result<()> {
        // Applied by `read`, which looks at the pipe before it reads.
        Ok(())
    }

    fn peer_gone(error: &io::Error) -> bool {
        // BROKEN_PIPE, NO_DATA, PIPE_NOT_CONNECTED
        error.kind() == io::ErrorKind::BrokenPipe
            || matches!(error.raw_os_error(), Some(109 | 232 | 233))
    }

    /// Bytes waiting in the pipe, or `None` once the peer is gone.
    fn available(handle: HANDLE) -> io::Result<Option<u32>> {
        let mut waiting = 0_u32;
        // SAFETY: the caller is inside the handle, which keeps it open, and
        // the out pointer refers to a live local; the buffers are null with
        // length zero, which is how a peek asks for the byte count only.
        let peeked = unsafe {
            PeekNamedPipe(
                handle,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                &mut waiting,
                std::ptr::null_mut(),
            )
        };
        if peeked != 0 {
            return Ok(Some(waiting));
        }
        let error = io::Error::last_os_error();
        if peer_gone(&error) {
            Ok(None)
        } else {
            Err(error)
        }
    }

    fn settle(stop: &Stop, result: io::Result<usize>) -> io::Result<usize> {
        match result {
            Err(error)
                if stop.cancelled.load(Ordering::SeqCst)
                    && error.raw_os_error() == Some(ERROR_OPERATION_ABORTED as i32) =>
            {
                Ok(0)
            }
            Err(error) if peer_gone(&error) => Ok(0),
            other => other,
        }
    }

    #[allow(clippy::disallowed_methods)] // a production wait: Windows named pipes have no readiness wait, so the read backs off between availability checks until its deadline
    pub(super) fn read(
        shared: &Shared,
        timeout: Option<Duration>,
        buffer: &mut [u8],
    ) -> io::Result<usize> {
        let stop = &shared.stop;
        let Some(timeout) = timeout else {
            let Some(inside) = enter(shared) else {
                return Ok(0);
            };
            let result = Pipe::read(inside.handle, buffer);
            drop(inside);
            return settle(stop, result);
        };
        let deadline = Instant::now() + timeout;
        let mut pause = FIRST_PAUSE;
        loop {
            {
                let Some(inside) = enter(shared) else {
                    return Ok(0);
                };
                match available(inside.handle)? {
                    None => return Ok(0),
                    Some(0) => {}
                    Some(_) => {
                        let result = Pipe::read(inside.handle, buffer);
                        drop(inside);
                        return settle(stop, result);
                    }
                }
            }
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(io::ErrorKind::TimedOut.into());
            }
            std::thread::sleep(pause.min(remaining));
            pause = (pause * 2).min(LONGEST_PAUSE);
        }
    }

    pub(super) fn write(
        shared: &Shared,
        timeout: Option<Duration>,
        buffer: &[u8],
    ) -> io::Result<Moved> {
        let stop = &shared.stop;
        // Entered before the cancel is read, as a read is, so a shutdown that
        // lands between the check and the write cancels it again.
        let Some(inside) = enter(shared) else {
            return Err(io::ErrorKind::BrokenPipe.into());
        };
        let result = shared.raw.write_within(inside.handle, buffer, timeout);
        drop(inside);
        result.map_err(|error| {
            if stop.cancelled.load(Ordering::SeqCst) {
                io::ErrorKind::BrokenPipe.into()
            } else {
                error
            }
        })
    }

    /// Ends this end's reads and writes, then closes its handle, which is
    /// how the peer hears the end: a pipe has no call that ends a stream for
    /// the other side while this side's handle stays open. A call the cancel
    /// has not freed within the attempts closes the handle when it leaves.
    #[allow(clippy::disallowed_methods)] // a production wait: shutdown retries the pipe cancel until the blocked reader or writer has left, one millisecond apart
    pub(super) fn shutdown(shared: &Shared) {
        let stop = &shared.stop;
        stop.cancelled.store(true, Ordering::SeqCst);
        for _ in 0..SHUTDOWN_ATTEMPTS {
            shared.raw.cancel();
            if stop.inside.load(Ordering::SeqCst) == 0 {
                break;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        close_if_idle(shared);
    }

    pub(super) fn peer_pid(shared: &Shared) -> io::Result<u32> {
        let Some(inside) = enter(shared) else {
            return Err(io::Error::new(
                io::ErrorKind::NotConnected,
                "the stream was shut down",
            ));
        };
        shared.raw.peer_pid(inside.handle)
    }

    /// Every pipe is created with an access list that admits only the
    /// account that owns it (`PRIVATE_SDDL`).
    pub(super) fn peer_is_this_account(_shared: &Shared) -> io::Result<bool> {
        Ok(true)
    }

    /// A pipe has no unnamed pair, so the two ends meet on a private name that
    /// goes away with the listener.
    pub(super) fn pair() -> io::Result<(LocalStream, LocalStream)> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!(
            "hide-pair-{}-{}.sock",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let listener = LocalListener::bind(&path)?;
        let client = LocalStream::connect(&path)?;
        let server = listener.accept()?;
        Ok((client, server))
    }

    /// Pipe instances kept listening at once. A client takes an instance when
    /// it connects, and holds it until the instance is served even when it has
    /// already left, so with one instance (what `interprocess`'s listener
    /// keeps) a client that came and went blocked every connect behind it
    /// (#315). With several, the others still answer while one is replaced.
    pub(super) const INSTANCES: usize = 4;
    /// Connections served but not yet accepted, as a socket's backlog; past
    /// it the accept thread waits and the instances fill up.
    pub(super) const QUEUE: usize = 64;
    /// What `interprocess` asked for; the system grows the buffer as needed.
    const BUFFER_HINT: u32 = 512;

    fn os_error(code: u32) -> io::Error {
        io::Error::from_raw_os_error(code as i32)
    }

    fn last_error_code() -> u32 {
        io::Error::last_os_error().raw_os_error().unwrap_or(0) as u32
    }

    fn owned(raw: HANDLE) -> OwnedHandle {
        // SAFETY: callers pass a handle they just created and own alone.
        unsafe { OwnedHandle::from_raw_handle(raw) }
    }

    /// One pipe name and the access list every instance of it gets.
    struct Endpoint {
        name: widestring::U16CString,
        security: SecurityDescriptor,
    }

    impl Endpoint {
        fn instance(&self, first: bool) -> io::Result<OwnedHandle> {
            let attributes = SECURITY_ATTRIBUTES {
                nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
                lpSecurityDescriptor: self.security.as_sd().cast_mut(),
                bInheritHandle: 0,
            };
            let mut open = PIPE_ACCESS_DUPLEX | FILE_FLAG_OVERLAPPED;
            if first {
                // Another live listener on the name refuses this one.
                open |= FILE_FLAG_FIRST_PIPE_INSTANCE;
            }
            // SAFETY: the name is NUL-terminated and the attributes and the
            // descriptor they point at outlive the call.
            let pipe = unsafe {
                CreateNamedPipeW(
                    self.name.as_ptr(),
                    open,
                    PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
                    PIPE_UNLIMITED_INSTANCES,
                    BUFFER_HINT,
                    BUFFER_HINT,
                    0,
                    &attributes,
                )
            };
            if pipe == INVALID_HANDLE_VALUE {
                let error = io::Error::last_os_error();
                if first && error.raw_os_error() == Some(ERROR_ACCESS_DENIED as i32) {
                    return Err(io::Error::new(
                        io::ErrorKind::AddrInUse,
                        "another listener owns this pipe name",
                    ));
                }
                return Err(error);
            }
            Ok(owned(pipe))
        }
    }

    fn event() -> io::Result<OwnedHandle> {
        // SAFETY: no attributes and no name; a manual-reset event, unset.
        let event = unsafe { CreateEventW(std::ptr::null(), 1, 0, std::ptr::null()) };
        if event.is_null() {
            return Err(io::Error::last_os_error());
        }
        Ok(owned(event))
    }

    pub(super) struct Closing {
        closed: AtomicBool,
        stop: OwnedHandle,
    }

    impl Closing {
        pub(super) fn close(&self) {
            self.closed.store(true, Ordering::SeqCst);
            // SAFETY: the event is open for as long as `self` is borrowed.
            unsafe { SetEvent(self.stop.as_raw_handle()) };
        }
    }

    /// The pipe instances are served by a thread of the listener's own, which
    /// clears an instance a client left and queues one a client holds, so
    /// connects never wait on whoever calls `accept`.
    pub(super) struct Listener {
        accepted: Mutex<Option<mpsc::Receiver<io::Result<OwnedHandle>>>>,
        closing: Arc<Closing>,
        serving: Option<std::thread::JoinHandle<()>>,
    }

    impl Listener {
        pub(super) fn bind(path: &Path) -> io::Result<Self> {
            let sddl = widestring::U16CString::from_str(PRIVATE_SDDL)
                .map_err(|error| io::Error::new(io::ErrorKind::InvalidInput, error))?;
            let name = widestring::U16CString::from_str(pipe_name(path))
                .map_err(|error| io::Error::new(io::ErrorKind::InvalidInput, error))?;
            let endpoint = Endpoint {
                name,
                security: SecurityDescriptor::deserialize(&sddl)?,
            };
            let mut instances = Vec::with_capacity(INSTANCES);
            for index in 0..INSTANCES {
                instances.push(Instance {
                    pipe: endpoint.instance(index == 0)?,
                    event: event()?,
                });
            }
            let closing = Arc::new(Closing {
                closed: AtomicBool::new(false),
                stop: event()?,
            });
            let (queue, accepted) = mpsc::sync_channel(QUEUE);
            let stop = closing.stop.try_clone()?;
            let serving = std::thread::Builder::new()
                .name("hide-ipc-accept".to_owned())
                .spawn(move || serve(endpoint, instances, stop, queue))?;
            Ok(Self {
                accepted: Mutex::new(Some(accepted)),
                closing,
                serving: Some(serving),
            })
        }

        pub(super) fn closing(&self) -> Arc<Closing> {
            Arc::clone(&self.closing)
        }

        pub(super) fn accept(&self) -> io::Result<RawStream> {
            if self.closing.closed.load(Ordering::SeqCst) {
                return Err(listener_closed());
            }
            let accepted = self
                .accepted
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let Some(accepted) = accepted.as_ref() else {
                return Err(listener_closed());
            };
            match accepted.recv() {
                _ if self.closing.closed.load(Ordering::SeqCst) => Err(listener_closed()),
                Ok(Ok(handle)) => Ok(Pipe::new(handle, true)),
                Ok(Err(error)) => Err(error),
                // The thread ends only when closed or when every instance
                // failed, and it queued each failure first.
                Err(_) => Err(io::Error::other("the listener stopped serving")),
            }
        }
    }

    impl Drop for Listener {
        fn drop(&mut self) {
            self.closing.close();
            // A thread waiting for room in the queue gives up once the queue
            // is gone.
            self.accepted
                .get_mut()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .take();
            if let Some(serving) = self.serving.take() {
                let _ = serving.join();
            }
        }
    }

    struct Instance {
        pipe: OwnedHandle,
        event: OwnedHandle,
    }

    /// One instance's connect in flight. The `OVERLAPPED` is boxed because
    /// the system writes to it until the connect completes or is cancelled.
    struct Slot {
        instance: Option<Instance>,
        overlapped: Box<OVERLAPPED>,
        pending: bool,
    }

    enum Outcome {
        Pending,
        /// A client holds the instance; it may already have left.
        Connected,
        /// A client connected and left before the instance was served.
        Gone,
    }

    impl Slot {
        fn pipe(&self) -> HANDLE {
            self.instance
                .as_ref()
                .map_or(std::ptr::null_mut(), |instance| {
                    instance.pipe.as_raw_handle()
                })
        }

        /// Starts listening on the instance, answering at once when a client
        /// is already there.
        fn start(&mut self) -> io::Result<Outcome> {
            let Some(instance) = self.instance.as_ref() else {
                return Ok(Outcome::Pending);
            };
            let event = instance.event.as_raw_handle();
            // SAFETY: the event is open while `instance` is borrowed.
            unsafe { ResetEvent(event) };
            // SAFETY: an all-zero OVERLAPPED is valid; only the event is set.
            *self.overlapped = unsafe { std::mem::zeroed() };
            self.overlapped.hEvent = event;
            // SAFETY: the pipe is open and the boxed OVERLAPPED stays put
            // until the connect completes or is cancelled in `cancel`.
            if unsafe { ConnectNamedPipe(self.pipe(), &mut *self.overlapped) } != 0 {
                return Ok(Outcome::Connected);
            }
            match last_error_code() {
                ERROR_IO_PENDING => {
                    self.pending = true;
                    Ok(Outcome::Pending)
                }
                ERROR_PIPE_CONNECTED => Ok(Outcome::Connected),
                ERROR_NO_DATA => Ok(Outcome::Gone),
                code => Err(os_error(code)),
            }
        }

        /// How the connect that signalled the event ended.
        fn finish(&mut self) -> io::Result<Outcome> {
            self.pending = false;
            let mut transferred = 0_u32;
            // SAFETY: the connect this OVERLAPPED started has completed.
            if unsafe { GetOverlappedResult(self.pipe(), &*self.overlapped, &mut transferred, 0) }
                != 0
            {
                return Ok(Outcome::Connected);
            }
            match last_error_code() {
                ERROR_NO_DATA | ERROR_BROKEN_PIPE | ERROR_PIPE_NOT_CONNECTED => Ok(Outcome::Gone),
                code => Err(os_error(code)),
            }
        }

        /// Frees the instance a client left, so it can listen again.
        fn clear(&mut self) -> io::Result<()> {
            // SAFETY: the pipe is open; no connect is in flight on it.
            if unsafe { DisconnectNamedPipe(self.pipe()) } == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        }

        /// Ends a connect in flight and waits until the system lets go of the
        /// OVERLAPPED.
        fn cancel(&mut self) {
            if !self.pending {
                return;
            }
            let mut transferred = 0_u32;
            // SAFETY: the pipe is open and this OVERLAPPED is its connect's;
            // waiting for the result keeps the box alive until it is done.
            unsafe {
                CancelIoEx(self.pipe(), &*self.overlapped);
                GetOverlappedResult(self.pipe(), &*self.overlapped, &mut transferred, 1);
            }
            self.pending = false;
        }
    }

    /// The accept thread: keeps every instance listening, hands a connected
    /// one to the queue and puts a fresh instance in its place, and clears
    /// one a client left. Ends when stopped, when the queue is dropped, or
    /// when no instance is left; a failure is queued for `accept` to report.
    fn serve(
        endpoint: Endpoint,
        instances: Vec<Instance>,
        stop: OwnedHandle,
        queue: mpsc::SyncSender<io::Result<OwnedHandle>>,
    ) {
        let mut slots: Vec<Slot> = instances
            .into_iter()
            .map(|instance| Slot {
                instance: Some(instance),
                // SAFETY: an all-zero OVERLAPPED is valid.
                overlapped: Box::new(unsafe { std::mem::zeroed() }),
                pending: false,
            })
            .collect();
        'serving: loop {
            for slot in &mut slots {
                // A client may already be there, or may come and go again
                // while the instance is being cleared.
                while slot.instance.is_some() && !slot.pending {
                    let outcome = slot.start();
                    if !act_on(&endpoint, slot, outcome, &queue) {
                        break 'serving;
                    }
                }
            }
            slots.retain(|slot| slot.instance.is_some());
            if slots.is_empty() {
                break;
            }
            let mut waits: Vec<HANDLE> = slots
                .iter()
                .filter_map(|slot| slot.instance.as_ref())
                .map(|instance| instance.event.as_raw_handle())
                .collect();
            waits.push(stop.as_raw_handle());
            // SAFETY: every handle in `waits` is open for the whole wait.
            let woke =
                unsafe { WaitForMultipleObjects(waits.len() as u32, waits.as_ptr(), 0, INFINITE) };
            let index = woke.wrapping_sub(WAIT_OBJECT_0) as usize;
            if index == slots.len() {
                break;
            }
            if index > slots.len() {
                let _ = queue.send(Err(io::Error::last_os_error()));
                break;
            }
            let outcome = slots[index].finish();
            if !act_on(&endpoint, &mut slots[index], outcome, &queue) {
                break;
            }
        }
        for slot in &mut slots {
            slot.cancel();
        }
    }

    /// Acts on how an instance's connect ended. `false` when the thread has
    /// to stop because nobody takes from the queue any more.
    fn act_on(
        endpoint: &Endpoint,
        slot: &mut Slot,
        outcome: io::Result<Outcome>,
        queue: &mpsc::SyncSender<io::Result<OwnedHandle>>,
    ) -> bool {
        match outcome {
            Ok(Outcome::Pending) => true,
            Ok(Outcome::Gone) => match slot.clear() {
                Ok(()) => true,
                // An instance that cannot be cleared would answer "gone" to
                // every connect after it; it is given up like a failed one.
                Err(error) => {
                    slot.instance = None;
                    queue.send(Err(error)).is_ok()
                }
            },
            Ok(Outcome::Connected) => {
                let Some(instance) = slot.instance.as_mut() else {
                    return true;
                };
                // A fresh instance takes the served one's place before the
                // served one is queued, so the slot listens again at once.
                match endpoint.instance(false) {
                    Ok(fresh) => {
                        let served = std::mem::replace(&mut instance.pipe, fresh);
                        queue.send(Ok(served)).is_ok()
                    }
                    Err(error) => {
                        let served = slot.instance.take().map(|instance| instance.pipe);
                        served.is_none_or(|pipe| queue.send(Ok(pipe)).is_ok())
                            && queue.send(Err(error)).is_ok()
                    }
                }
            }
            Err(error) => {
                // This instance cannot listen any more; the others go on.
                slot.instance = None;
                queue.send(Err(error)).is_ok()
            }
        }
    }

    /// Records that this listener, and not another, owns `path`.
    pub(super) fn write_marker(path: &Path) -> io::Result<String> {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_nanos());
        let marker = format!("{}:{now}", std::process::id());
        fs::write(path, &marker)?;
        Ok(marker)
    }
}
