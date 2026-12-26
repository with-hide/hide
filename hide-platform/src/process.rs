//! Processes the app starts, and processes it only looks at.
//!
//! The one way a child is started is [`OwnedChild::spawn`]: the child leads
//! its own process group on Unix and lives in its own job object on Windows,
//! so ending it ends everything it started, and dropping the owner ends it
//! too (engineering rule 14; practice `process.md`). On Windows the job also
//! ends the child when the owner dies without running a destructor
//! (`KILL_ON_JOB_CLOSE`). A resident child ([`start_resident`]) the owned
//! child starts leaves its group on Unix; on Windows only an owned child
//! started to place one ([`OwnedChild::spawn_letting_residents_leave`]) lets
//! it leave the job, and every other start inside stays in it. [`OwnedChild::spawn_guarded`] adds an acknowledged
//! independent Unix owner channel for cooperative children that retain an
//! [`OwnerWatch`], without using or replacing stdin.
//!
//! What a caller can rely on, on all three systems (`tests/it/process.rs` checks
//! each line):
//!
//! - [`OwnedChild::kill_tree`] and dropping the owner end the child and every
//!   process it started, including ones that already left its direct line
//!   (while the child has not been waited for; a finished child's leftovers
//!   are ended by `kill_tree` at the moment it exits).
//! - [`OwnedChild::spawn_tied`] ends the child's tree when this process dies
//!   without running a destructor, for a child that watches nothing itself.
//! - [`kill_tree`] ends a process and its descendants by pid.
//! - [`is_alive`], [`parent_of`], [`descends_from`] and [`start_time`] describe a pid; a pid that
//!   does not exist is `false` or `NotFound`, never a default. A start time is
//!   an opaque number whose only use is to compare with itself, to tell a pid
//!   from a later process that reused it.
//! - [`argv_of`] gives the arguments a process was started with on macOS and
//!   Linux, and says `Unsupported` on Windows.
//! - [`image_of`] names the file a process was started from, and that file
//!   stays its answer when the file is renamed, deleted or replaced at its
//!   path; [`running`] names every process this account can see that runs
//!   a given file.
//! - [`measure_tree`] counts a process's descendants and sums their resident
//!   memory, reading the kernel's tables and forking nothing.
//! - [`run_to_end`] answers a child's exit code and capped output, or ends the
//!   child's whole tree when its deadline passes or the caller stops waiting.
//! - [`raise_open_file_limit`] lifts this process's soft open-file limit to
//!   the most the system takes, and a resident child starts with the limit
//!   this process started with; [`keep_starting_open_file_limit`] starts any
//!   other child with it too.
//! - [`set_output_aside`] keeps this process's own output, when the system
//!   appends it to a file, to that file and the one set aside before it.
//! - A pid that names no process a caller may signal (0 and 1) is refused with
//!   `InvalidInput` by every function that ends a process, so a damaged pid
//!   file cannot reach the caller's own group or the init process.
//!
//! Where the system cannot answer, the call says `ErrorKind::Unsupported`:
//! a Windows process has no working directory a caller can read, no process
//! group to signal, no polite termination, and no identity of its image file.

use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStderr, ChildStdin, ChildStdout, Command, ExitStatus};
use std::time::{Duration, Instant};

#[cfg(windows)]
pub mod console_input;
mod open_files;
mod resident;
mod session;

pub use open_files::{OpenFileLimit, keep_starting_open_file_limit, raise_open_file_limit};

pub use resident::{
    JobLimits, LENT_KEY, Lent, MAX_LENT, Resident, ResidentCommand, Taken, own_job, start_resident,
    take_lent,
};
pub use session::{Session, SessionEnd};

/// How deep the walk down a process tree goes. A real tree is a handful deep;
/// the bound only stops a pid-reuse cycle in a corrupt reading from looping.
const MAX_DEPTH: usize = 32;

/// How long ending a tied child's tree ([`OwnedChild::spawn_tied`]) waits
/// for what it killed to have ended: a killed process is gone within
/// milliseconds, so only one stuck in the kernel, or a tree that keeps
/// starting processes, reaches it.
const TIED_END_LIMIT: Duration = Duration::from_secs(5);

/// How long dropping a tied child waits for the process it owns to exit
/// once the tree's end was asked, and again once it was killed: the Unix
/// supervisor exits as it reports, after at most a second's diagnostic
/// write, and a Windows child once its job ended.
const TIED_REAP_LIMIT: Duration = Duration::from_secs(2);

/// How ending a tied child's tree went. Only a confirmed end lets the child
/// count as ended; an unconfirmed one is an error its owner gets in place of
/// the child's status.
#[derive(Clone, Copy, Debug)]
enum Ending {
    /// Nothing of the tree runs; `ended_any` says whether something still
    /// ran for the end to kill.
    Confirmed { ended_any: bool },
    /// `left` processes still ran when the bound passed, or nothing said
    /// how many.
    Unconfirmed { left: Option<usize> },
}

impl Ending {
    fn result(self) -> io::Result<bool> {
        match self {
            Self::Confirmed { ended_any } => Ok(ended_any),
            Self::Unconfirmed { left: Some(left) } => Err(io::Error::new(
                io::ErrorKind::TimedOut,
                format!("a tied child's tree outlived its end: {left} still running"),
            )),
            Self::Unconfirmed { left: None } => Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "a tied child's tree end is unconfirmed: nothing reported it",
            )),
        }
    }
}

/// Why [`OwnedChild::spawn_tied`] could not start a child on macOS: this
/// program's file was replaced at its path since it started, as an app
/// update does, and only this program started again from the new file can
/// supervise a tied child.
#[cfg(target_os = "macos")]
#[derive(Debug)]
struct ProgramReplaced(PathBuf);

#[cfg(target_os = "macos")]
impl std::fmt::Display for ProgramReplaced {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            formatter,
            "this program's file at {} was replaced since it started, so it cannot supervise a tied child",
            self.0.display()
        )
    }
}

#[cfg(target_os = "macos")]
impl std::error::Error for ProgramReplaced {}

/// Writes one diagnostic line where this process's standard error goes
/// without ever blocking, dropping what does not fit at once: the fallback of
/// a record on a path that must never block (`diagnostic::emit_never_blocking`).
pub(crate) fn diagnose(line: &str) {
    sys::diagnose(line);
}

/// Whether `error`, from [`OwnedChild::spawn_tied`], says that this
/// program's file was replaced since it started (macOS, after an app
/// update): nothing but starting this program again lets it start a tied
/// child, so its caller tells the operator so rather than trying again.
pub fn program_replaced(error: &io::Error) -> bool {
    #[cfg(target_os = "macos")]
    {
        error
            .get_ref()
            .is_some_and(|inner| inner.is::<ProgramReplaced>())
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = error;
        false
    }
}

/// Hard allocation ceiling for one capture, across stdout and stderr.
/// A caller's smaller limit remains binding (hooks use 64 KiB).
pub const MAX_CAPTURE_BYTES: usize = 1024 * 1024;

/// Replaces this process with exactly `shell`, passing `-<basename>` as its
/// sole argument (`argv[0]`), the Unix login-shell convention. The caller
/// invokes this at its entry point, before starting threads or daemon roles.
/// Stdio, environment, working directory, PID and kernel start time survive;
/// no child, waiter or owner service is created. Success never returns.
///
/// Use `execv`, not `CommandExt::exec`: Rust's latter calls `execvp`, whose
/// ENOEXEC handling can interpret invalid executable text through `/bin/sh`.
/// Here only the kernel interprets the exact absolute executable supplied;
/// an invalid format, missing file or permission error is returned unchanged,
/// with no PATH search or fallback. Non-Unix systems return Unsupported.
pub fn exec_login_shell(shell: &Path) -> io::Result<std::convert::Infallible> {
    #[cfg(unix)]
    {
        use std::ffi::CString;
        use std::os::unix::ffi::OsStrExt;

        if !shell.is_absolute() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "shell path must be absolute",
            ));
        }
        let basename = shell.file_name().ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "shell path must name an executable",
            )
        })?;
        let executable = CString::new(shell.as_os_str().as_bytes()).map_err(|_| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "shell path contains a NUL byte",
            )
        })?;
        let mut login_name = Vec::with_capacity(basename.len() + 1);
        login_name.push(b'-');
        login_name.extend_from_slice(basename.as_bytes());
        let login_name = CString::new(login_name).map_err(|_| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "shell name contains a NUL byte",
            )
        })?;
        let arguments = [login_name.as_ptr(), std::ptr::null()];
        // SAFETY: both C strings live through this call, argv is terminated
        // by a null pointer, and no environment or inherited descriptor is
        // modified. execv returns only on failure, with errno describing it.
        unsafe {
            libc::execv(executable.as_ptr(), arguments.as_ptr());
        }
        Err(io::Error::last_os_error())
    }
    #[cfg(not(unix))]
    {
        let _ = shell;
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "login-shell process replacement requires Unix",
        ))
    }
}

/// Runs `command` as this process's own program, what a pane's start line
/// does through `hide agent exec` to start an agent with its profile's
/// variables (docs/ARCHITECTURE.md, Starting an agent with a profile). The
/// caller invokes it at its entry point, before any thread starts.
///
/// On Unix this process becomes the program (`CommandExt::exec`, which looks
/// a bare name up on the `PATH` the command will run with), so its pid,
/// process group, signals and exit code are the program's own, as when the
/// shell started it; success never returns. Windows replaces no process: the
/// program runs as this process's one child, in a job that ends with this
/// process, so ending it, or the console closing, ends the program's whole
/// tree; this process takes no Ctrl-C or Ctrl-Break of its own, which reach
/// the program in its console group as before, waits for the program, and
/// answers its exit code for the caller to exit with.
///
/// `spawned` runs on Windows alone, with the program's pid, once the program
/// is in the job and resumed, the point past which nothing of its start can
/// fail; while it runs the program's process is held, so the pid is still
/// the program's. Unix never runs it: what follows a successful
/// replacement is the program, never this caller.
pub fn hand_over(mut command: Command, spawned: impl FnOnce(u32)) -> io::Result<i32> {
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        let _ = spawned;
        Err(command.exec())
    }
    #[cfg(windows)]
    {
        sys::hand_over(&mut command, spawned)
    }
}

/// Runs `command` in this process's stead, as a command shim does. On Unix
/// this process becomes the program, as in [`hand_over`], and success never
/// returns. On Windows the program shares this process's console and streams,
/// takes the console's Ctrl-C and Ctrl-Break itself (this process ignores
/// them and waits on), and its exit code is answered for the caller to exit
/// with.
/// Unlike [`hand_over`] it puts the program in no job, so what the program
/// starts to outlive it, such as a core, keeps its own lifetime, as it did
/// under the `cmd.exe` a `.cmd` shim ran in.
pub fn stand_in(mut command: Command) -> io::Result<i32> {
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        Err(command.exec())
    }
    #[cfg(windows)]
    {
        sys::leave_interrupts_to_children()?;
        // Windows always has a code.
        Ok(command.status()?.code().unwrap_or(1))
    }
}

/// Runtime-injected launch metadata, never an operator setting: optional for
/// standalone commands, required by a guarded Unix launch. The value names
/// one inherited stream-socket descriptor >= 3; malformed values fail before
/// work starts. Missing metadata means no Unix watch (the parent then cannot
/// acknowledge a guarded launch). Windows instead injects a private Local
/// job name; the receiver verifies its own membership and closes the query
/// handle before returning. Neither key is a security authority for callers
/// that control this account's launch environment.
pub const OWNER_LAUNCH_KEYS: &[&str] = &["HIDE_PROCESS_OWNER_FD", "HIDE_PROCESS_OWNER_JOB"];

/// The prefix of the operator's own Herdr pane identity (`HERDR_PANE_ID`,
/// `HERDR_SOCKET_PATH` and the rest). A Hide pane is no Herdr pane, and a
/// program that read one would act on the Herdr the operator runs, so every
/// pane and every child Hide starts withholds these variables. The one rule
/// the copies in the holder, desk, node and core share; see
/// [`is_foreign_pane_identity`].
pub const FOREIGN_PANE_IDENTITY: &str = "HERDR_";

/// Whether the variable `name` is part of the foreign pane identity, ignoring
/// case as a Windows variable name does.
pub fn is_foreign_pane_identity(name: &str) -> bool {
    name.to_ascii_uppercase().starts_with(FOREIGN_PANE_IDENTITY)
}

/// The variables a child that has to find the account's own login receives
/// from this process, and nothing else: what locates the account (its home
/// and name), the programs it runs (`PATH`, and on Windows `PATHEXT`), and
/// the scratch and state folders the system gives every process.
///
/// Windows needs more than Unix because its programs read them where Unix
/// programs read `HOME`: Node takes the home folder from `USERPROFILE`, its
/// network and crypto start-up fail without `SystemRoot`, and credentials and
/// caches sit under `APPDATA` and `LOCALAPPDATA`. The rest are the standard
/// system folders and shell a normal login has (`ComSpec`, `windir`,
/// `SystemDrive`, `ProgramFiles`, `ProgramFiles(x86)`, `ProgramData`,
/// `HOMEDRIVE`, `HOMEPATH`), and `CLAUDE_CODE_GIT_BASH_PATH`: the Claude CLI
/// needs Git Bash on native Windows and finds it through that variable or
/// `ProgramFiles`. None is a hook switch or a secret. Anything a caller wants kept
/// out of the child (a hook switch, a nested-session marker) is left out by
/// not being listed.
pub const LOGIN_CHILD_VARIABLES: &[&str] = if cfg!(windows) {
    &[
        "PATH",
        "PATHEXT",
        "SystemRoot",
        "USERPROFILE",
        "USERNAME",
        "TEMP",
        "TMP",
        "APPDATA",
        "LOCALAPPDATA",
        "ComSpec",
        "windir",
        "SystemDrive",
        "ProgramFiles",
        "ProgramFiles(x86)",
        "ProgramData",
        "HOMEDRIVE",
        "HOMEPATH",
        "CLAUDE_CODE_GIT_BASH_PATH",
    ]
} else {
    &["HOME", "PATH", "USER", "LOGNAME", "TMPDIR"]
};

/// One word of a Windows command line, as a program's C runtime reads it
/// back: quoted, with each quote and the backslashes before it or before the
/// closing quote doubled. Hide writes a command line as text for a Task
/// Scheduler task and for a program asked to run as an administrator.
pub(crate) fn windows_word(word: &str) -> String {
    let mut quoted = String::from("\"");
    let mut backslashes = 0;
    for character in word.chars() {
        match character {
            '\\' => backslashes += 1,
            '"' => {
                quoted.extend(std::iter::repeat_n('\\', backslashes * 2 + 1));
                quoted.push('"');
                backslashes = 0;
            }
            other => {
                quoted.extend(std::iter::repeat_n('\\', backslashes));
                quoted.push(other);
                backslashes = 0;
            }
        }
    }
    quoted.extend(std::iter::repeat_n('\\', backslashes * 2));
    quoted.push('"');
    quoted
}

#[cfg(test)]
mod windows_word_tests {
    use super::windows_word;

    #[test]
    fn a_word_is_quoted_as_a_windows_program_reads_it_back() {
        assert_eq!(windows_word("C:\\a b\\hided.exe"), "\"C:\\a b\\hided.exe\"");
        assert_eq!(windows_word("C:\\dir\\"), "\"C:\\dir\\\\\"");
        assert_eq!(windows_word("say \"hi\""), "\"say \\\"hi\\\"\"");
        assert_eq!(windows_word("a\\\"b"), "\"a\\\\\\\"b\"");
    }
}

/// Gives `command` exactly [`LOGIN_CHILD_VARIABLES`], each copied from this
/// process when it is set, and removes every other inherited variable. A
/// variable the caller sets on `command` afterwards is added to those.
#[allow(clippy::disallowed_methods)] // env_clear: the one place a child's environment is cleared, to the login variables
pub fn restrict_to_login_environment(command: &mut Command) {
    let kept: Vec<_> = LOGIN_CHILD_VARIABLES
        .iter()
        .filter_map(|key| std::env::var_os(key).map(|value| (*key, value)))
        .collect();
    command.env_clear().envs(kept);
}

/// A cooperative Unix child's independent watch of its owning process.
/// Hold it until all work and output are finished. It uses its own channel,
/// not stdin; after startup the descriptor is close-on-exec. Only one watch
/// may live in a process. Windows's job supplies the lifetime boundary.
pub struct OwnerWatch {
    #[cfg(unix)]
    channel: std::os::unix::net::UnixStream,
    #[cfg(unix)]
    cancelled: std::sync::Arc<std::sync::atomic::AtomicBool>,
    /// The reader polls this channel's peer beside the owner channel, so
    /// closing the watch wakes it by data and end of stream, which poll
    /// reports on every system, not by a shutdown or a receive timeout.
    #[cfg(unix)]
    wake: Option<std::os::unix::net::UnixStream>,
    #[cfg(unix)]
    reader: Option<std::thread::JoinHandle<()>>,
    #[cfg(windows)]
    active: bool,
}

impl OwnerWatch {
    pub fn from_launch() -> io::Result<Option<Self>> {
        #[cfg(unix)]
        let (key, foreign) = (OWNER_LAUNCH_KEYS[0], OWNER_LAUNCH_KEYS[1]);
        #[cfg(windows)]
        let (key, foreign) = (OWNER_LAUNCH_KEYS[1], OWNER_LAUNCH_KEYS[0]);
        if std::env::var_os(foreign).is_some() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "owner launch metadata belongs to another operating system",
            ));
        }
        match std::env::var_os(key) {
            None => Ok(None),
            Some(value) => sys::watch_owner(value).map(Some),
        }
    }

    /// Cancels and joins the watch on a normal child exit. The explicit form
    /// reports failures; drop also cancels so an early return keeps no reader.
    pub fn close(mut self) -> io::Result<()> {
        self.close_inner()
    }

    fn close_inner(&mut self) -> io::Result<()> {
        #[cfg(unix)]
        {
            use std::io::Write;
            use std::sync::atomic::Ordering;
            let Some(reader) = self.reader.take() else {
                return Ok(());
            };
            self.cancelled.store(true, Ordering::SeqCst);
            // One byte wakes the reader's poll; closing the end after it is
            // the second signal, so the wake does not depend on the write.
            // Join and return the admission slot on every path.
            let woken = self.wake.take().map(|mut wake| wake.write_all(&[1]));
            let joined = reader
                .join()
                .map_err(|_| io::Error::other("owner watch panicked"));
            sys::watch_closed();
            if let Some(woken) = woken {
                woken?;
            }
            joined?;
        }
        #[cfg(windows)]
        if self.active {
            self.active = false;
            sys::watch_closed();
        }
        Ok(())
    }
}

impl Drop for OwnerWatch {
    fn drop(&mut self) {
        if let Err(error) = self.close_inner() {
            crate::diagnostic!(
                serde_json::json!({"component": "platform", "kind": "process.owner_watch_cleanup_failed", "error": error.to_string()})
            );
        }
    }
}

/// Complete output from a child whose exit and owned cleanup were observed.
#[derive(Debug)]
pub struct CapturedOutput {
    pub status: ExitStatus,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
}

#[derive(Debug)]
pub enum CaptureFailureKind {
    Deadline,
    OutputLimit { limit: usize },
    Io(io::Error),
    Cleanup,
}

/// A failed capture retains bounded partial bytes and the primary failure.
/// A separate cleanup error means the caller still owns an unconfirmed
/// child and must explicitly finish or report its cleanup; it is not gone.
#[derive(Debug)]
pub struct CaptureError {
    pub kind: CaptureFailureKind,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    pub cleanup: Option<io::Error>,
}

impl std::fmt::Display for CaptureError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.kind {
            CaptureFailureKind::Deadline => {
                formatter.write_str("child capture deadline reached")?
            }
            CaptureFailureKind::OutputLimit { limit } => {
                write!(formatter, "child output exceeds {limit} bytes")?
            }
            CaptureFailureKind::Io(source) => write!(formatter, "child capture failed: {source}")?,
            CaptureFailureKind::Cleanup => formatter.write_str("child cleanup unconfirmed")?,
        }
        if let Some(source) = &self.cleanup {
            write!(formatter, "; cleanup: {source}")?;
        }
        Ok(())
    }
}

impl std::error::Error for CaptureError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match &self.kind {
            CaptureFailureKind::Io(source) => Some(source),
            _ => self.cleanup.as_ref().map(|error| error as _),
        }
    }
}

/// A failed guarded launch keeps its primary error. If cleanup could not be
/// confirmed within the launch deadline, its child handle stays in the error
/// for explicit recovery rather than being declared gone. Obtain this value
/// by downcasting the returned `io::Error`'s inner error.
#[derive(Debug)]
pub struct GuardedSpawnError {
    pub source: io::Error,
    pub cleanup: Option<io::Error>,
    pub child: Option<OwnedChild>,
}

impl std::fmt::Display for GuardedSpawnError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "guarded child launch failed: {}", self.source)?;
        if let Some(source) = &self.cleanup {
            write!(formatter, "; cleanup unconfirmed: {source}")?;
        }
        Ok(())
    }
}

impl std::error::Error for GuardedSpawnError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.source)
    }
}

fn failed_guarded_spawn(source: io::Error, mut child: OwnedChild, deadline: Instant) -> io::Error {
    let cleanup = child.finish_capture(deadline).err();
    let kind = source.kind();
    let child = cleanup.as_ref().map(|_| child);
    io::Error::new(
        kind,
        GuardedSpawnError {
            source,
            cleanup,
            child,
        },
    )
}

/// A child this process started and answers for: it leads its own group, and
/// dropping the owner ends the child and everything it started that is still
/// alive.
pub struct OwnedChild {
    child: Child,
    tie: sys::Tie,
    /// Started by [`Self::spawn_tied`]: it counts as ended only once its
    /// whole tree is confirmed gone.
    tied: bool,
    /// The tree is already ended, so a later drop has nothing to signal.
    ended: bool,
    /// The child has been waited for, so its id may name another process.
    reaped: bool,
    /// Ownership was given up: the drop ends nothing.
    released: bool,
    /// A deadline-bound run must never block in its destructor.
    bounded_drop: bool,
}

impl OwnedChild {
    /// Starts `command` as a child that leads its own group, so a terminal's
    /// interrupt or hangup sent to this process's group no longer reaches it.
    /// The caller sets the program, arguments, environment and stdio first; on
    /// Windows the creation flags are replaced by the ones the job needs.
    pub fn spawn(command: &mut Command) -> io::Result<Self> {
        let (child, tie) = sys::spawn(command, None, false)?;
        Ok(Self {
            child,
            tie,
            tied: false,
            ended: false,
            reaped: false,
            released: false,
            bounded_drop: false,
        })
    }

    /// [`Self::spawn`] for a program whose work is to start a resident child
    /// ([`start_resident`]) that outlives it, such as `hided core-update`,
    /// which starts the core it updates to: on Windows its job lets a start
    /// that asks to leave it go, as a resident leaves the group on Unix.
    /// Every other process it starts stays in the job and ends with it.
    pub fn spawn_letting_residents_leave(command: &mut Command) -> io::Result<Self> {
        let (child, tie) = sys::spawn(command, None, true)?;
        Ok(Self {
            child,
            tie,
            tied: false,
            ended: false,
            reaped: false,
            released: false,
            bounded_drop: false,
        })
    }

    /// [`Self::spawn`] for a child that is not cooperative and must still
    /// end with this process when it dies without running a destructor,
    /// such as an `ssh` still signing in, which reads nothing that would tell
    /// it. Its whole tree, `setsid` processes included, has ended before the
    /// child counts as ended: `wait`, `try_wait` and `kill_tree` answer only
    /// once that is confirmed, and an end nothing confirmed within its bound
    /// is their error, never a status.
    ///
    /// On Unix the owned process is this program started again as the
    /// child's supervisor, which runs before `main` and so needs no part of
    /// the caller: it starts the child, passes the child's status on as its
    /// own, and ends the tree when the child exits, when this process says
    /// so, and when this process dies, which closes the watch it reads.
    /// Linux runs the file this process runs, even once it was replaced;
    /// macOS runs the file at its path and refuses one put there since, as
    /// an app update does. Its three standard streams are always pipes, and
    /// the command's program, arguments, environment changes and folder are
    /// carried; an `env_clear` is not. On Windows the child's job holds the
    /// tree.
    pub fn spawn_tied(command: &mut Command) -> io::Result<Self> {
        Self::spawn_tied_within(command, TIED_END_LIMIT)
    }

    /// [`Self::spawn_tied`] with the bound its tree's end is confirmed
    /// within, for a test that needs the bound to pass.
    #[doc(hidden)]
    pub fn spawn_tied_within(command: &mut Command, end_limit: Duration) -> io::Result<Self> {
        let (child, tie) = sys::spawn_tied(command, end_limit)?;
        Ok(Self {
            child,
            tie,
            tied: true,
            ended: false,
            reaped: false,
            released: false,
            bounded_drop: false,
        })
    }

    /// Starts a cooperative child with an abrupt-owner-death boundary.
    /// Unix children call [`OwnerWatch::from_launch`] before other work and
    /// hold the watch for their full lifetime; the constructor waits for its
    /// acknowledgement using the same absolute deadline. Windows uses the
    /// existing non-inherited kill-on-close job. Runtime stdin is untouched.
    /// An uncooperative Unix program cannot return guarded success.
    pub fn spawn_guarded(mut command: Command, deadline: Instant) -> io::Result<Self> {
        let (child, tie) = sys::spawn(&mut command, Some(deadline), false)?;
        Ok(Self {
            child,
            tie,
            tied: false,
            ended: false,
            reaped: false,
            released: false,
            bounded_drop: true,
        })
    }

    /// Captures piped stdout/stderr until the child exits, then ends what it
    /// left in its tree and reads what the pipes still hold until they are
    /// empty, as [`run_to_end`] does: a write end held outside the tree does
    /// not hold the capture open. Reads are nonblocking on Unix and peek only
    /// available pipe bytes on Windows; there are no reader threads or joins.
    /// Nothing extends the absolute deadline, and neither pipe can exceed the
    /// caller's combined limit or [`MAX_CAPTURE_BYTES`]. Stdin stays owned
    /// by the caller and is neither read nor replaced here.
    ///
    /// Every error attempts owned tree cleanup within that same deadline.
    /// When cleanup cannot be confirmed, the returned error reports it and
    /// this handle remains the caller's responsibility for explicit reaping.
    /// Kernel calls themselves have no universal cancellation guarantee.
    pub fn capture_until(
        &mut self,
        deadline: Instant,
        output_limit: usize,
    ) -> Result<CapturedOutput, CaptureError> {
        self.bounded_drop = true;
        let mut stdout = Vec::new();
        let mut stderr = Vec::new();
        let captured = (|| {
            if output_limit == 0 || output_limit > MAX_CAPTURE_BYTES {
                return Err(CaptureFailureKind::Io(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "capture limit must be between 1 byte and 1 MiB",
                )));
            }
            let mut out = self.child.stdout.take();
            let mut err = self.child.stderr.take();
            if let Some(pipe) = &out {
                sys::nonblocking(pipe).map_err(CaptureFailureKind::Io)?;
            }
            if let Some(pipe) = &err {
                sys::nonblocking(pipe).map_err(CaptureFailureKind::Io)?;
            }
            let mut exited = false;
            let mut tree_ended = false;
            loop {
                if Instant::now() >= deadline {
                    return Err(CaptureFailureKind::Deadline);
                }
                if !exited && sys::has_exited(&self.child).map_err(CaptureFailureKind::Io)? {
                    // The walk needs the leader unreaped, and so does the
                    // end's confirmation, which may signal the group again
                    // (`sys::tree_ended`): only the unreaped leader keeps the
                    // group's id from being another group's.
                    self.kill_tree().map_err(CaptureFailureKind::Io)?;
                    exited = true;
                }
                // Asked before the reads, so they come after the last write
                // anything in the tree could make.
                if exited && !tree_ended {
                    tree_ended = sys::tree_ended(&self.child, &mut self.tie)
                        .map_err(CaptureFailureKind::Io)?;
                    if tree_ended {
                        self.try_wait()
                            .map_err(CaptureFailureKind::Io)?
                            .ok_or_else(|| {
                                CaptureFailureKind::Io(io::Error::other(
                                    "observed exit could not be reaped",
                                ))
                            })?;
                    }
                }
                let out_progress = read_capture(&mut out, &mut stdout, stderr.len(), output_limit)?;
                let err_progress = read_capture(&mut err, &mut stderr, stdout.len(), output_limit)?;
                if tree_ended && !out_progress && !err_progress {
                    break;
                }
                if !out_progress && !err_progress {
                    pause_until(deadline);
                }
            }
            Ok(())
        })();
        let cleanup = self.finish_capture(deadline);
        match (captured, cleanup) {
            (Ok(()), Ok(status)) => Ok(CapturedOutput {
                status,
                stdout,
                stderr,
            }),
            (captured, cleanup) => Err(CaptureError {
                kind: captured.err().unwrap_or(CaptureFailureKind::Cleanup),
                stdout,
                stderr,
                cleanup: cleanup.err(),
            }),
        }
    }

    fn finish_capture(&mut self, deadline: Instant) -> io::Result<ExitStatus> {
        // Keep the leader unreaped until the tree is walked: a waited-for
        // leader no longer proves ancestry or owns its pid.
        self.kill_tree()?;
        loop {
            if let Some(status) = self.try_wait()? {
                return Ok(status);
            }
            if Instant::now() >= deadline {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "owned child exit unconfirmed",
                ));
            }
            pause_until(deadline);
        }
    }

    pub fn id(&self) -> u32 {
        self.child.id()
    }

    pub fn take_stdin(&mut self) -> Option<ChildStdin> {
        self.child.stdin.take()
    }

    pub fn take_stdout(&mut self) -> Option<ChildStdout> {
        self.child.stdout.take()
    }

    pub fn take_stderr(&mut self) -> Option<ChildStderr> {
        self.child.stderr.take()
    }

    /// `Ok(None)` while the child runs. A tied child's status comes only
    /// with its whole tree confirmed gone; an end nothing confirmed is the
    /// error, also when asked again.
    pub fn try_wait(&mut self) -> io::Result<Option<ExitStatus>> {
        let Some(status) = self.child.try_wait()? else {
            return Ok(None);
        };
        self.reaped = true;
        sys::reaped(&mut self.tie)?;
        Ok(Some(status))
    }

    /// The child's status, as [`Self::try_wait`] answers it once it exits.
    pub fn wait(&mut self) -> io::Result<ExitStatus> {
        let status = self.child.wait()?;
        self.reaped = true;
        sys::reaped(&mut self.tie)?;
        Ok(status)
    }

    /// Gives up ownership without ending anything: what the child started
    /// stays running (a daemon a finished command left on purpose). The child
    /// should have been waited for first, so none is left unreaped.
    pub fn release(mut self) {
        // A cooperative watch requires its owner until the guarded child
        // finishes. Releasing a still-live guarded child closes that channel,
        // and it exits; detached daemons must use the legacy spawn path.
        sys::release(&mut self.tie);
        self.released = true;
    }

    /// Ends the child and everything it started, with no chance to clean up,
    /// and says whether anything was still running to end. Safe to call after
    /// the child has exited (it still ends what the child left behind, as long
    /// as something of its group lives) and more than once. The child is not
    /// reaped: `wait` does that. On Unix, descendants that left the group with
    /// `setsid` are found by walking the process table before the group is
    /// signalled, which is only done while the child has not been waited for:
    /// a reaped child's pid may name another process. A tied child's tree
    /// is ended by its supervisor, and this returns once the end is
    /// confirmed; an end nothing confirmed within its bound is the error.
    pub fn kill_tree(&mut self) -> io::Result<bool> {
        if self.ended && self.reaped && !self.tied {
            // Nothing is left that this owner could name, and the child's id
            // may be another process's by now.
            return Ok(false);
        }
        let ended = sys::kill_tree_of(&mut self.child, &mut self.tie, self.reaped);
        // A tied child's supervisor has nothing more to be told either way.
        self.ended = ended.is_ok() || self.tied;
        ended
    }
}

impl Drop for OwnedChild {
    fn drop(&mut self) {
        if self.released {
            return;
        }
        if self.tied {
            self.drop_tied();
            return;
        }
        // A child already waited for leaves nothing on Unix for the drop to
        // name (its pid may be another process's by now); a caller that wants
        // the leftovers of a finished child ended calls `kill_tree` at the
        // moment it exits. A Windows job ends them when it closes after this.
        if !self.ended && !self.reaped {
            self.ended = sys::kill_tree_of(&mut self.child, &mut self.tie, false).is_ok();
        }
        if (self.ended || self.reaped) && !self.bounded_drop {
            // The kill is a signal away from the child exiting; reaping here
            // leaves no zombie and costs microseconds.
            let _ = self.child.wait();
        } else {
            // A failed kill or a deadline-bound run cannot wait on a live
            // child here. The run reports uncertainty and retains ownership.
            let _ = self.child.try_wait();
        }
    }
}

impl OwnedChild {
    /// Ends a tied child's tree when nothing did yet, then reaps the process
    /// this owns within [`TIED_REAP_LIMIT`], killed once the first bound
    /// passes: after an end nothing confirmed it may be stuck, and a drop
    /// never waits on it without a bound. One that still has not exited is
    /// left to a thread that reaps it once it does.
    fn drop_tied(&mut self) {
        let mut unconfirmed = None;
        if !self.ended && !self.reaped {
            unconfirmed = sys::kill_tree_of(&mut self.child, &mut self.tie, false).err();
            self.ended = true;
        }
        let mut reaped = self.reaped;
        for kill in [false, true] {
            if reaped {
                break;
            }
            if kill {
                let _ = self.child.kill();
            }
            let until = Instant::now() + TIED_REAP_LIMIT;
            loop {
                match self.child.try_wait() {
                    Ok(Some(_)) => {
                        reaped = true;
                        break;
                    }
                    Ok(None) if Instant::now() < until => pause_until(until),
                    Ok(None) | Err(_) => break,
                }
            }
        }
        let pid = self.child.id();
        if let Some(error) = unconfirmed {
            crate::diagnostic::emit_never_blocking(
                serde_json::json!({"component": "platform", "kind": "process.tied_end_unconfirmed_at_drop", "pid": pid, "error": error.to_string()}),
            );
        }
        if !reaped {
            sys::reap_later(pid);
        }
    }
}

/// Waits `period` between two looks at the process table.
#[cfg(unix)]
#[allow(clippy::disallowed_methods)] // a production wait, not test code
fn pause(period: Duration) {
    std::thread::sleep(period);
}

#[allow(clippy::disallowed_methods)] // a production wait, not test code
fn pause_until(deadline: Instant) {
    let remaining = deadline.saturating_duration_since(Instant::now());
    if !remaining.is_zero() {
        std::thread::sleep(remaining.min(Duration::from_millis(2)));
    }
}

fn read_capture<P: Read + sys::PipeHandle>(
    pipe: &mut Option<P>,
    bytes: &mut Vec<u8>,
    other_len: usize,
    limit: usize,
) -> Result<bool, CaptureFailureKind> {
    let Some(reader) = pipe else { return Ok(false) };
    let remaining = limit - bytes.len() - other_len;
    let mut buffer = [0u8; 4096];
    let capacity = buffer.len().min(remaining + 1);
    match sys::read_available(reader, &mut buffer[..capacity]) {
        Ok(Some(0)) => {
            *pipe = None;
            Ok(true)
        }
        Ok(Some(count)) => {
            bytes.extend_from_slice(&buffer[..count.min(remaining)]);
            if count > remaining {
                Err(CaptureFailureKind::OutputLimit { limit })
            } else {
                Ok(true)
            }
        }
        Ok(None) => Ok(false),
        Err(source) => Err(CaptureFailureKind::Io(source)),
    }
}

impl std::fmt::Debug for OwnedChild {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("OwnedChild")
            .field("id", &self.child.id())
            .finish_non_exhaustive()
    }
}

/// The most output [`run_to_end`] keeps from one stream; the rest is read and
/// dropped, because a child that writes forever must not grow its caller
/// (engineering rule 15).
pub const RUN_OUTPUT_CAP: usize = 64 * 1024;

/// What a child [`run_to_end`] waited for answered.
#[derive(Debug)]
pub struct Finished {
    /// `None` when a signal ended it.
    pub code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
}

impl Finished {
    pub fn succeeded(&self) -> bool {
        self.code == Some(0)
    }

    /// The last non-empty line of standard error, for a one-sentence reason.
    pub fn last_error_line(&self) -> String {
        self.stderr
            .lines()
            .rev()
            .find(|line| !line.trim().is_empty())
            .unwrap_or("")
            .trim()
            .to_owned()
    }
}

/// Why [`run_to_end`] has no answer. The child and everything it started are
/// ended in every case but `Start`.
#[derive(Debug)]
pub enum RunFailure {
    Start(io::Error),
    /// A wait, pipe read or cleanup failed; cleanup uncertainty retains a
    /// [`RunCleanupFailure`] inside this error for explicit recovery.
    Wait(io::Error),
    /// The deadline passed first.
    TimedOut,
    /// The caller raised `stop` first.
    Stopped,
}

/// Cleanup could not be confirmed. The original answer and child ownership
/// remain available through `RunFailure::Wait`'s I/O error, never a fake exit.
#[derive(Debug)]
pub struct RunCleanupFailure {
    pub outcome: Result<Finished, RunFailure>,
    pub cleanup: io::Error,
    pub child: OwnedChild,
}

impl std::fmt::Display for RunCleanupFailure {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            formatter,
            "child {} cleanup unconfirmed: {}; original ",
            self.child.id(),
            self.cleanup
        )?;
        match &self.outcome {
            Ok(finished) => write!(formatter, "exit code {:?}", finished.code)?,
            Err(failure) => write!(formatter, "failure {failure:?}")?,
        }
        write!(formatter, "; recover the retained child before proceeding")
    }
}

impl std::error::Error for RunCleanupFailure {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.cleanup)
    }
}

const RUN_POLL: std::time::Duration = std::time::Duration::from_millis(20);

/// When a killed child that is still not seen to end counts as one the kernel
/// could not end. It does not wait out a slow machine: a SIGKILL or a
/// terminated job ends a process in milliseconds even on a loaded runner, so a
/// leader still running this long after is held in the kernel (an I/O that
/// cannot be interrupted, a driver), which waiting longer would not end.
const END_UNCONFIRMED_AFTER: std::time::Duration = std::time::Duration::from_secs(10);

/// Runs `command` as an [`OwnedChild`] with no input and capped outputs.
/// The answer is the leader's code and what its tree wrote: once the leader
/// exits, its tree is ended, and once nothing of it is left running the
/// pipes are read until they are empty. The run does not wait for every
/// write end to close, because one can be held outside the tree for as long
/// as its holder lives: a helper that left the group, or a child another
/// thread started while this run's pipes were being made (macOS makes a pipe
/// and marks it close-on-exec in two calls, and a child started between them
/// keeps both ends). The original deadline and stop apply through draining.
/// Cleanup precedes that drain on every exit; the leader's end is confirmed
/// by its observed exit (`confirm_end`), and uncertainty retains ownership
/// in the error.
pub fn run_to_end(
    command: &mut Command,
    deadline: std::time::Duration,
    stop: &std::sync::atomic::AtomicBool,
) -> Result<Finished, RunFailure> {
    run_owned(command, deadline, stop, OwnedChild::spawn)
}

/// [`run_to_end`] for a program whose work is to start a resident child
/// that outlives it ([`OwnedChild::spawn_letting_residents_leave`]).
pub fn run_to_end_letting_residents_leave(
    command: &mut Command,
    deadline: std::time::Duration,
    stop: &std::sync::atomic::AtomicBool,
) -> Result<Finished, RunFailure> {
    run_owned(
        command,
        deadline,
        stop,
        OwnedChild::spawn_letting_residents_leave,
    )
}

/// [`run_to_end`] with the child started tied to this process
/// ([`OwnedChild::spawn_tied`]), so its tree also ends when this process
/// ends without returning here: for a long run a daemon starts that must not
/// outlive it, such as a download into a folder the daemon owns.
pub fn run_to_end_tied(
    command: &mut Command,
    deadline: std::time::Duration,
    stop: &std::sync::atomic::AtomicBool,
) -> Result<Finished, RunFailure> {
    run_owned(command, deadline, stop, OwnedChild::spawn_tied)
}

fn run_owned(
    command: &mut Command,
    deadline: std::time::Duration,
    stop: &std::sync::atomic::AtomicBool,
    spawn: fn(&mut Command) -> io::Result<OwnedChild>,
) -> Result<Finished, RunFailure> {
    use std::process::Stdio;
    use std::time::Instant;
    let end = Instant::now().checked_add(deadline).ok_or_else(|| {
        RunFailure::Start(io::Error::new(
            io::ErrorKind::InvalidInput,
            "invalid run deadline",
        ))
    })?;
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = spawn(command).map_err(RunFailure::Start)?;
    child.bounded_drop = true;
    // A tied child's input is always a pipe; closing it gives the child the
    // same end of input as a null one.
    drop(child.take_stdin());
    let outcome = capture_run(&mut child, end, stop);
    let cleanup = child
        .kill_tree()
        .and_then(|_| confirm_end(&mut child, END_UNCONFIRMED_AFTER));
    match cleanup {
        Ok(()) => outcome,
        Err(cleanup) => Err(RunFailure::Wait(io::Error::other(RunCleanupFailure {
            outcome,
            cleanup,
            child,
        }))),
    }
}

/// Waits until the ended child's exit is observed. The kill is sent, and its
/// effect is that state, not a moment: Windows ends a job's processes after
/// `TerminateJobObject` returns, so a busy machine can take longer than one
/// poll interval. The wait is on the exit itself where the system has one
/// (`sys::wait_exit`), so a stopped run waits the same way: a process the
/// kill reached is seen ending at once. It gives up only when `give_up`
/// passes, which means the kernel did not end the child, and the caller then
/// keeps the child in `RunCleanupFailure`.
fn confirm_end(child: &mut OwnedChild, give_up: std::time::Duration) -> io::Result<()> {
    let started = Instant::now();
    loop {
        if child.try_wait()?.is_some() {
            return Ok(());
        }
        let waited = started.elapsed();
        if waited >= give_up {
            crate::diagnostic!(serde_json::json!({
                "component": "platform",
                "kind": "process.end_unconfirmed",
                "pid": child.id(),
                "waited_ms": waited.as_millis() as u64,
            }));
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "the killed child did not end; the system is still holding it",
            ));
        }
        sys::wait_exit(&child.child, RUN_POLL.min(give_up - waited))?;
    }
}

#[allow(clippy::disallowed_methods)] // a production wait, not test code
fn capture_run(
    child: &mut OwnedChild,
    end: std::time::Instant,
    stop: &std::sync::atomic::AtomicBool,
) -> Result<Finished, RunFailure> {
    use std::sync::atomic::Ordering;
    use std::time::Instant;
    let mut stdout = child
        .take_stdout()
        .ok_or_else(|| RunFailure::Wait(io::Error::other("missing stdout pipe")))?;
    let mut stderr = child
        .take_stderr()
        .ok_or_else(|| RunFailure::Wait(io::Error::other("missing stderr pipe")))?;
    sys::nonblocking(&stdout).map_err(RunFailure::Wait)?;
    sys::nonblocking(&stderr).map_err(RunFailure::Wait)?;
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let (mut out_end, mut err_end) = (false, false);
    let mut status = None;
    let mut exited = false;
    let mut tree_ended = false;
    loop {
        if !exited && sys::has_exited(&child.child).map_err(RunFailure::Wait)? {
            // Observe without reaping: the leader's identity still belongs to
            // this owner while its group and remaining descendants are ended,
            // and while the end's confirmation may signal the group again
            // (`sys::tree_ended`).
            child.kill_tree().map_err(RunFailure::Wait)?;
            exited = true;
        }
        // Asked before the reads, so they come after the last write anything
        // in the tree could make.
        if exited && !tree_ended {
            tree_ended = sys::tree_ended(&child.child, &mut child.tie).map_err(RunFailure::Wait)?;
            if tree_ended {
                status = Some(child.try_wait().map_err(RunFailure::Wait)?.ok_or_else(|| {
                    RunFailure::Wait(io::Error::other("observed exit could not be reaped"))
                })?);
            }
        }
        if stop.load(Ordering::Relaxed) {
            return Err(RunFailure::Stopped);
        }
        if Instant::now() >= end {
            return Err(RunFailure::TimedOut);
        }
        let out_read =
            drain_available(&mut stdout, &mut out, &mut out_end).map_err(RunFailure::Wait)?;
        let err_read =
            drain_available(&mut stderr, &mut err, &mut err_end).map_err(RunFailure::Wait)?;
        // A pass that read nothing after the tree ended found both pipes
        // empty: one read holds at most a buffer's worth, so a pass that read
        // something is followed by another.
        if let Some(status) = status.filter(|_| tree_ended && !out_read && !err_read) {
            return Ok(Finished {
                code: status.code(),
                stdout: String::from_utf8_lossy(&out).into_owned(),
                stderr: String::from_utf8_lossy(&err).into_owned(),
            });
        }
        if !out_read && !err_read {
            std::thread::sleep(end.saturating_duration_since(Instant::now()).min(RUN_POLL));
        }
    }
}

fn drain_available<P: io::Read + sys::PipeHandle>(
    stream: &mut P,
    kept: &mut Vec<u8>,
    ended: &mut bool,
) -> io::Result<bool> {
    if *ended {
        return Ok(false);
    }
    let mut buffer = [0u8; 8192];
    match sys::read_available(stream, &mut buffer)? {
        Some(0) => {
            *ended = true;
            Ok(false)
        }
        Some(read) => {
            let room = RUN_OUTPUT_CAP.saturating_sub(kept.len());
            kept.extend_from_slice(&buffer[..read.min(room)]);
            Ok(true)
        }
        None => Ok(false),
    }
}

/// Makes `command` start a child that no signal sent to this process's group,
/// terminal or console reaches, and that holds none of this process's
/// standard handles and none of the descriptors or handles this process was
/// given beyond them: a daemon whose lifetime is its own, and whose start
/// leaves a caller reading this process's output, or a pipe it lent to this
/// process, to see that stream end when this process does. Nothing owns the
/// child afterwards.
///
/// A supervisor lends its child more than the standard streams (a debugging
/// pipe, a readiness pipe) and does not mark them close-on-exec, so a program
/// that starts a daemon would pass them on and the daemon would hold them for
/// as long as it lives. On Unix the child marks every descriptor above the
/// standard three close-on-exec before it runs, so the program it becomes
/// starts without them. Windows hands a child every inheritable handle of its
/// parent, and this process's standard handles are inheritable whenever its
/// own parent passed them in (the pipe a caller reads), so there they, and
/// every other inheritable handle this process holds, are made uninheritable
/// first. A child started later with [`std::process::Stdio::inherit`] still
/// gets the standard ones: the standard library hands it an inheritable copy.
///
/// The Windows sweep changes this process's own handle table, not only the
/// child's, so it is for a short-lived program that starts a daemon and then
/// ends (`hide connect`, through the daemon's `spawn_owned`), with no other
/// thread starting a child at the same time: a child another thread starts
/// meanwhile would lose the inheritable handles it was meant to get. A caller
/// that starts children from several threads must not use it. The sweep also
/// asks only about handle values 4 to 65,536, so a handle above that bound
/// stays inheritable.
pub fn detach(command: &mut Command) -> io::Result<()> {
    sys::detach(command)
}

/// What the process cap is made of: how many processes run under one pid and
/// how much memory they hold.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TreeMeasure {
    /// Every process under the pid, transitively; the pid itself is not
    /// counted.
    pub descendants: usize,
    /// Resident memory summed over the pid and all of its descendants.
    pub rss_bytes: u64,
}

fn checked_pid(pid: u32) -> io::Result<u32> {
    if pid <= 1 || pid > i32::MAX as u32 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("{pid} names no process that may be signalled"),
        ));
    }
    Ok(pid)
}

/// Ends `pid` and every process under it, and on Unix the group `pid` leads,
/// which reaches members whose parent has already exited. Windows keeps no
/// group, so a descendant whose parent has exited is out of reach there; an
/// owner that must end one uses [`OwnedChild`]. A process that is already gone
/// is not an error: the result a caller wants holds.
pub fn kill_tree(pid: u32) -> io::Result<()> {
    let pid = checked_pid(pid)?;
    sys::kill_tree(pid)
}

/// Asks `pid` to end, as politely as the system allows: `SIGTERM` on Unix.
/// Windows has no polite form, so there the process ends at once.
pub fn terminate(pid: u32) -> io::Result<()> {
    sys::terminate(checked_pid(pid)?)
}

/// Ends the job `leader` leads, which is how a terminal's foreground job is
/// ended: `SIGTERM` to every member of its process group on Unix. Windows
/// keeps no group, and names the job by its first process, so there `leader`
/// and every process under it end at once, each held open from before the
/// first end so no later process holding a reused pid is reached; a
/// descendant whose parent had already exited is out of reach, as for
/// [`kill_tree`]. An error means nothing was ended: the leader would not end,
/// or (Windows) the process table could not be read.
pub fn terminate_group(leader: u32) -> io::Result<GroupEnd> {
    sys::terminate_group(checked_pid(leader)?)
}

/// What [`terminate_group`] did.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum GroupEnd {
    /// The group was signalled (Unix), or its leader is down (Windows), so
    /// the job no longer holds its terminal. `left` names each process under
    /// a Windows leader that was left running, and why.
    Ended { left: Vec<LeftRunning> },
    /// No such group (Unix) or live leader (Windows) was left, or (macOS)
    /// every process in the group had begun its exit: the job was ending on
    /// its own, and may hold its terminal a moment longer.
    Gone,
}

/// A process under an ended job's leader that is still running: it would not
/// end, or it could not be told apart from a later process holding its pid
/// and was left alone.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LeftRunning {
    pub pid: u32,
    pub reason: String,
}

/// Whether the process with this pid has not yet ended. A process owned by
/// another account counts while it runs. One that has ended has ended before
/// anything reaps it: a Unix zombie answers signal 0 until its parent, or init
/// once it is orphaned, waits for it, and a Windows process stays open while
/// any handle to it does, and neither counts. A Windows process counts until
/// the system has closed every handle it held, so a file it held can be
/// removed once it no longer counts.
pub fn is_alive(pid: u32) -> bool {
    pid != 0 && sys::is_alive(pid)
}

/// The pid of the process that started `pid`. `NotFound` when `pid` does not
/// exist; on Windows also when its parent has exited, because the system keeps
/// only the parent's old pid and another process may hold it now. macOS and
/// Linux answer it for any account's process, from the public process table,
/// as `ps` lists it: a caller's walk goes through the setuid root `login`
/// Terminal starts every macOS shell under. Windows will not describe some
/// other accounts' processes (`PermissionDenied`), which
/// `started_by_other_account` tells apart there.
pub fn parent_of(pid: u32) -> io::Result<u32> {
    sys::parent_of(pid)
}

/// Whether `pid` is `ancestor` or one of its descendants, by walking the
/// parent column up from `pid`. A walk that meets a process that no longer
/// exists, the root of the tree, or more than [`MAX_DEPTH`] parents answers
/// `false`: an ancestry that cannot be shown is not claimed.
pub fn descends_from(pid: u32, ancestor: u32) -> bool {
    let mut current = pid;
    for _ in 0..=MAX_DEPTH {
        if current == ancestor {
            return true;
        }
        if current <= 1 {
            return false;
        }
        match parent_of(current) {
            Ok(parent) if parent != current => current = parent,
            _ => return false,
        }
    }
    false
}

/// The processes from `pid` up to `ancestor`, both included, each with when
/// it started ([`start_time`]), by the walk [`descends_from`] makes. `None`
/// when that walk would answer `false`, when a process on it is gone before
/// its start is read, or when a parent reads as having started after its
/// child, which means its pid now names a later process: a lineage that
/// cannot be shown is not claimed.
pub fn lineage(pid: u32, ancestor: u32) -> Option<Vec<(u32, u64)>> {
    let mut current = (pid, start_time(pid).ok()?);
    let mut lineage = Vec::new();
    for _ in 0..=MAX_DEPTH {
        lineage.push(current);
        if current.0 == ancestor {
            return Some(lineage);
        }
        if current.0 <= 1 {
            return None;
        }
        let parent = parent_of(current.0)
            .ok()
            .filter(|parent| *parent != current.0)?;
        let started = start_time(parent)
            .ok()
            .filter(|started| *started <= current.1)?;
        current = (parent, started);
    }
    None
}

/// When `pid` started, as a number only comparable with another start time of
/// the same system. `NotFound` when `pid` does not exist, which is never
/// while [`is_alive`] still counts it: a process this no longer answers for
/// has let go of everything it held. A Unix zombie keeps its start time until
/// it is reaped.
pub fn start_time(pid: u32) -> io::Result<u64> {
    sys::start_time(pid)
}

/// When `pid` started, on this machine's clock, to compare with a time a file
/// states. `NotFound` when `pid` does not exist. On Linux the kernel counts a
/// start from the boot, so it is exact to about a hundredth of a second and
/// moves with a clock that is set while the process runs.
pub fn started_at(pid: u32) -> io::Result<std::time::SystemTime> {
    sys::clock_start(pid)
}

/// The device of the terminal `pid` controls, spelled as `ttyname` spells it
/// (`/dev/ttys003`, `/dev/pts/3`). `NotFound` when the process is gone or
/// controls no terminal, `Unsupported` on Windows, whose consoles have no
/// device a program can name.
pub fn controlling_terminal(pid: u32) -> io::Result<PathBuf> {
    sys::controlling_terminal(pid)
}

/// The leader of the group in the foreground of the terminal `shell`
/// controls, `shell` itself while it runs none: the program the terminal's
/// keys reach now. On Windows the process [`console_foreground`] names.
/// `NotFound` when `shell` is gone or controls no terminal.
pub fn front_of(shell: u32) -> io::Result<u32> {
    #[cfg(windows)]
    return console_foreground(shell);
    #[cfg(unix)]
    sys::front_of(shell)
}

/// How much processor time `pid` has used so far, in user and kernel mode
/// together. Read beside the time a process has run, it says whether a
/// process that missed a deadline was working or waiting. `NotFound` when
/// `pid` does not exist.
pub fn cpu_time(pid: u32) -> io::Result<Duration> {
    sys::cpu_time(pid)
}

/// The directory `pid` is working in, as the kernel reports it. `NotFound`
/// when the process is gone, `PermissionDenied` when the system refuses to
/// say, `Unsupported` on Windows.
pub fn cwd_of(pid: u32) -> io::Result<PathBuf> {
    sys::cwd_of(pid)
}

/// The directory `pid` works in, as far as this system lets another process
/// see it: the kernel's answer ([`cwd_of`]) on macOS and Linux, and on
/// Windows, which has no such query, the directory the process's own
/// parameters hold, observed as a listener owner's is
/// ([`crate::listeners`]). It is fit to refuse removing a folder a program
/// works in, never to prove who a caller is. `NotFound` when the process is
/// gone, `PermissionDenied` when the system refuses to say.
pub fn observed_cwd_of(pid: u32) -> io::Result<PathBuf> {
    #[cfg(windows)]
    {
        crate::listeners::observe_cwd(pid).map(|cwd| cwd.as_path().to_path_buf())
    }
    #[cfg(not(windows))]
    {
        cwd_of(pid)
    }
}

/// The name of the program `pid` runs, as the system lists it: the file name
/// of its image on Windows, the command name elsewhere, which Linux keeps to
/// its first 15 bytes. `NotFound` when the process is gone.
pub fn name_of(pid: u32) -> io::Result<String> {
    sys::name_of(pid)
}

/// The installed npm package a runtime's script belongs to: the package
/// under the nearest `node_modules` in its path, scoped or not, so a
/// generic script name such as `cli.js` still says which program it is.
/// Windows runs an npm launcher's script with no exec from the launcher,
/// and a program started as `node …/node_modules/<package>/dist/cli.js`
/// names only `cli` anywhere. A path with `.` or `..` in it, or with no
/// file under its package, names none. No file is read.
pub fn package_of_script(script: &str) -> Option<String> {
    let parts: Vec<_> = script
        .split(['/', '\\'])
        .filter(|part| !part.is_empty())
        .collect();
    if parts.iter().any(|part| matches!(*part, "." | "..")) {
        return None;
    }
    let at = parts
        .iter()
        .rposition(|part| part.eq_ignore_ascii_case("node_modules"))?;
    let package = parts.get(at + 1)?;
    let (package, first_script) = if package.starts_with('@') {
        (format!("{package}/{}", parts.get(at + 2)?), at + 3)
    } else {
        ((*package).to_owned(), at + 2)
    };
    // npm's own bound on a package name.
    if package.len() > 214 || first_script >= parts.len() {
        return None;
    }
    Some(package)
}

/// The arguments `pid` was started with, its program first, as the system
/// keeps them: the kernel's copy of the start's arguments on macOS
/// (`KERN_PROCARGS2`), `/proc/<pid>/cmdline` on Linux, where a program that
/// rewrote its arguments reads as it rewrote them and a process that has
/// ended but not been reaped has none, and the native command-line query
/// on Windows, parsed by the system's quote/backslash rules.
/// `NotFound` when the process is gone,
/// `PermissionDenied` when the system will not say (another account's
/// process on macOS). Windows bounds the command line to its system limit
/// and reports a failed or unstable read instead of empty arguments.
pub fn argv_of(pid: u32) -> io::Result<Vec<String>> {
    sys::argv_of(pid)
}

/// The processes in process group `group`, zombies included, as one look at
/// the system's process table finds them: a terminal's foreground is a
/// group (`tcgetpgrp`). Windows keeps no process group, so there the group
/// is the job its first process leads ([`console_foreground`]): that
/// process and every process under it, as [`terminate_group`] ends it.
/// `NotFound` on Windows when the leader has ended.
pub fn group_members(group: u32) -> io::Result<Vec<u32>> {
    #[cfg(unix)]
    return sys::group_members(group);
    #[cfg(windows)]
    {
        if !sys::is_alive(group) {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                format!("process {group} has ended"),
            ));
        }
        let mut members = vec![group];
        members.extend(
            descendants(group)?
                .into_iter()
                .filter(|pid| !is_console_host(*pid)),
        );
        Ok(members)
    }
}

/// The console host programs Windows starts for a console, which run no
/// program of the console's own: a console process that made a new console
/// gets one as its child.
#[cfg(windows)]
const CONSOLE_HOSTS: [&str; 2] = ["conhost.exe", "OpenConsole.exe"];

/// Whether `pid` runs a console host ([`CONSOLE_HOSTS`]), named as Windows
/// names programs, without case. A process gone since is none.
#[cfg(windows)]
fn is_console_host(pid: u32) -> bool {
    name_of(pid).is_ok_and(|name| {
        CONSOLE_HOSTS
            .iter()
            .any(|host| host.eq_ignore_ascii_case(&name))
    })
}

/// The process that stands in for the foreground group of the console whose
/// program is `shell`, on Windows, which names no foreground for a console:
/// the oldest process `shell` started that still runs, the program the
/// shell runs now (a line typed into it starts one, and the shell waits on
/// it), or `shell` itself while it runs none; a console host is never it.
/// A single-child cmd or PowerShell wrapper is followed to the program it
/// waits for; any other program leads its descendants ([`group_members`]).
/// An unreadable process table or live child identity is an error, never
/// evidence that the shell runs alone. A Windows pane's foreground
/// is read the same way, from the shell down. `NotFound`
/// when `shell` has ended.
#[cfg(windows)]
pub fn console_foreground(shell: u32) -> io::Result<u32> {
    let shell_started = start_time(shell)?;
    let walk = sys::Walk::new()?;
    let mut oldest = None;
    // A walk used to end a tree may leave an unreadable row alone. A
    // readiness proof cannot: skipping that child would type into a busy
    // pane. Propagate uncertainty, which the holder reports as unreadable.
    for child in walk.child_identities(shell)? {
        let (child, started) = child?;
        if !is_console_host(child) {
            oldest = Some(oldest.map_or((started, child), |previous| {
                std::cmp::min(previous, (started, child))
            }));
        }
    }
    let mut foreground = oldest.map_or(shell, |(_, child)| child);
    // npm's .cmd launcher and an explicit PowerShell -File wrapper stay
    // alive while their program runs, and so does Hide's own start of an
    // agent with a profile (`hide agent exec`, [`hand_over`]), which on
    // Windows waits for its program as its one child. Follow only an
    // unambiguous chain of those, never a runtime's helpers or an
    // agent-specific name.
    for depth in 0..MAX_DEPTH {
        if foreground == shell {
            break;
        }
        let name = name_of(foreground)?;
        if !["cmd.exe", "powershell.exe", "pwsh.exe", "hide.exe"]
            .iter()
            .any(|wrapper| wrapper.eq_ignore_ascii_case(&name))
        {
            break;
        }
        let children: Vec<_> = walk
            .child_identities(foreground)?
            .into_iter()
            .collect::<io::Result<Vec<_>>>()?
            .into_iter()
            .map(|(pid, _)| pid)
            .filter(|child| !is_console_host(*child))
            .collect();
        if children.len() != 1 {
            break;
        }
        if depth + 1 == MAX_DEPTH || children[0] == foreground || children[0] == shell {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "console shell wrapper chain exceeds its depth limit",
            ));
        }
        foreground = children[0];
    }
    // The shell's start is read again, so a shell that ended during the
    // look, and whose pid another process took, is not answered for.
    if start_time(shell)? != shell_started {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            format!("process {shell} has ended"),
        ));
    }
    Ok(foreground)
}

/// The program file a process runs, as the kernel keeps it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Image {
    /// Where the file is now: a rename of it or of a folder above it is
    /// followed, and a file deleted since is named at the path it last had.
    pub path: PathBuf,
    /// The file the process was started from, which a new file put at its
    /// path does not take over.
    pub file: crate::fs::identity::FileId,
}

/// The program file `pid` runs. `NotFound` when the process is gone,
/// `PermissionDenied` when the system will not say. `Unsupported` on
/// Windows, which names a process's image by the path it was started from
/// and keeps no identity of the file that follows a rename.
pub fn image_of(pid: u32) -> io::Result<Image> {
    sys::image_of(pid)
}

/// The running program's path as the kernel names it, never its argv or
/// changeable process name. Unlike [`image_of`], this is also available on
/// Windows, whose kernel supplies a path but no stable image file identity.
/// A caller binding it to a pid checks [`start_time`] before and after the
/// read. An inaccessible or ended process is an error, never an empty path.
pub fn image_path(pid: u32) -> io::Result<PathBuf> {
    sys::image_path(pid)
}

/// Whether this process's account still appears in `pid`'s kernel account
/// identity. Unix checks real, effective and saved UIDs (Linux's fs UID as
/// well), so a setuid intermediate is not mistaken for an account boundary.
/// Windows compares user SIDs, regardless of elevation. The caller binds
/// this observation to [`start_time`]; an unreadable identity is an error.
pub fn same_account(pid: u32) -> io::Result<bool> {
    sys::same_account(pid)
}

/// Windows: whether `pid`, a process of this account, was started by a
/// process of another account that the system will not describe to this
/// one, which is what [`parent_of`] meets above a login a service made, such
/// as the SSH server's own per-login process under its `SYSTEM` service.
/// Unix reads every process's account, so [`same_account`] answers there.
///
/// The parent is the one the process table names; another account's
/// process holding a pid whose own process has ended is just as far from
/// this account's ancestry. A parent this account may read is not answered
/// for here (`InvalidData`): [`parent_of`] and [`same_account`] read it. A
/// refused parent counts as another account's only when this account may
/// not read its access list either, or reads an owner that is not this
/// account (the owner's own right to it, which a process of this account
/// keeps unless it took that right from itself). `NotFound` when `pid` or
/// its parent ended during the read.
#[cfg(windows)]
pub fn started_by_other_account(pid: u32) -> io::Result<bool> {
    sys::started_by_other_account(pid)
}

/// Windows: whether `pid`, a process the system will not describe to this
/// account, is another account's or one that keeps even its owner out: it
/// refuses this account its access list too, or names an owner that is not
/// this account. That is the process of an administrator's SSH login seen
/// from the account's desktop session, whose access list names only the
/// administrators and that login; a process of this account that only
/// hides itself is not. `InvalidData` for a process this account may read,
/// whose account [`same_account`] reads; `NotFound` once it has ended.
#[cfg(windows)]
pub fn owned_elsewhere(pid: u32) -> io::Result<bool> {
    sys::owned_elsewhere(pid)
}

/// Whether `pid` is `ancestor` or one of its descendants, read from one
/// look at the parent column of the system's process table, through
/// processes this account may not read as well. A step whose two processes
/// can both be read stops where the parent started after the child, whose
/// pid now names a later process; a walk deeper than [`MAX_DEPTH`] cannot
/// be shown and is an error, never `false`. Unix reads every process, so
/// there it is [`descends_from`].
pub fn descends_listed(pid: u32, ancestor: u32) -> io::Result<bool> {
    #[cfg(windows)]
    {
        sys::descends_listed(pid, ancestor)
    }
    #[cfg(not(windows))]
    {
        Ok(descends_from(pid, ancestor))
    }
}

/// Every process this account can see whose program file is `file`, read
/// from one look at the system's process table: a process that runs the
/// file under another path (renamed, linked or deleted since) is one of
/// them, and one started from a newer file at the same path is not. A
/// process the system will not describe (another account's) or that ends
/// during the look is left out.
///
/// Windows keeps no identity of a process's image, only the path it names
/// for it, so there a process counts when the file at that path is `file`:
/// Windows refuses to delete or overwrite a file a running process was
/// started from, so that file is its image unless the file or a folder above
/// it was renamed since. A process whose image was renamed may be left out,
/// but one started from another file is never counted.
pub fn running(file: &crate::fs::identity::FileId) -> io::Result<Vec<u32>> {
    sys::running_file(file)
}

/// What tells this boot of the machine from every other, as the kernel
/// names it: `/proc/sys/kernel/random/boot_id` on Linux and
/// `kern.bootsessionuuid` on macOS, both made at boot and never changed until
/// the next one. A process named by its pid and [`start_time`] is the same
/// process only within one boot, since Linux counts a start time from the
/// boot. `Unsupported` on Windows, whose start time is a time of day.
pub fn boot_id() -> io::Result<String> {
    sys::boot_id()
}

/// When this boot of the machine began, as the kernel tells it:
/// `kern.boottime` on macOS, `btime` in `/proc/stat` on Linux, and on
/// Windows the time of day less `GetTickCount64`, the milliseconds since
/// the start. Nothing a process wrote before this moment was written by a
/// process that still runs, since none outlives the boot. The kernel moves
/// it with the clock, so it is exact only to the second.
pub fn boot_time() -> io::Result<std::time::SystemTime> {
    sys::boot_time()
}

/// How the terminal a process controls takes typed input, which decides
/// whether a line typed into it before the process reads it can be cut.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LineInput {
    /// The terminal hands each key over as it arrives (canonical mode is
    /// off): a shell's line editor is reading, or a full-screen program.
    Keys,
    /// The kernel holds an unfinished line until Enter and drops every byte
    /// past `limit` of it, Enter included (canonical mode). A shell still
    /// running its startup files, before its line editor starts, reads this
    /// way.
    Lines { limit: usize },
    /// A Windows console: there is no kernel line discipline in front of
    /// the program, so no line length is enforced by the terminal.
    Console,
}

/// How the terminal whose pseudoterminal master the caller holds takes input
/// now, read as [`line_input`] reads a process's terminal, from the master's
/// own descriptor, so a pane's holder asks its terminal without finding it
/// again by pid. `None` on Windows: a pseudoconsole keeps its program's
/// console input mode (`ENABLE_LINE_INPUT`) inside the console host, which
/// the holder of its master has no handle to ask; a process attached to that
/// console can, which [`console_input`] runs as a helper.
#[cfg(unix)]
pub fn master_line_input(master: std::os::fd::BorrowedFd<'_>) -> io::Result<Option<LineInput>> {
    sys::input_of_descriptor(std::os::fd::AsRawFd::as_raw_fd(&master)).map(Some)
}

/// See the Unix form: Windows' pseudoconsole cannot say.
#[cfg(windows)]
pub fn master_line_input(_master: ()) -> io::Result<Option<LineInput>> {
    Ok(None)
}

/// How the controlling terminal of `pid` takes input now. `NotFound` when
/// the process is gone or controls no terminal; `PermissionDenied` when the
/// terminal is not this account's to read.
pub fn line_input(pid: u32) -> io::Result<LineInput> {
    sys::line_input(pid)
}

/// Counts and sizes the process tree rooted at `pid`. `NotFound` when `pid`
/// does not exist.
pub fn measure_tree(pid: u32) -> io::Result<TreeMeasure> {
    let descendants = descendants(pid)?;
    let mut rss_bytes = sys::rss(pid)?;
    for member in &descendants {
        // A member that exited since the walk holds nothing.
        rss_bytes = rss_bytes.saturating_add(sys::rss(*member).unwrap_or(0));
    }
    Ok(TreeMeasure {
        descendants: descendants.len(),
        rss_bytes,
    })
}

/// A process as it was recorded: its pid and the start time
/// [`start_time`] read for it then, so a later process that took the pid is
/// never taken for it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Recorded {
    pub pid: u32,
    pub started: u64,
}

/// Whether ending the terminal session of a pane, whose holder is `holder`
/// and whose program is `shell`, would end no process but `shell` itself
/// (with-hide/hide-private#646), judged by the set the holder's end ends
/// ([`Session::end`]): on Unix every member of the session the shell leads,
/// so a job in the background, or one left behind when the process that
/// started it exited, counts as the shell's foreground program does; on
/// Windows every process of the kill-on-close job the holder holds the shell
/// in, a console host aside, read through a copy of the holder's own handle
/// to it, since the job has no name and its handle is never inherited.
///
/// A holder or shell that is not the recorded process, a job that cannot be
/// found or read, and a look at the process table that cannot be made are
/// errors, never evidence that the shell runs alone. On Windows the copy of
/// the job's handle is closed before this returns; a holder that ended
/// meanwhile has its job, and what it holds, ended when that copy closes.
pub fn runs_alone(holder: Recorded, shell: Recorded) -> io::Result<bool> {
    #[cfg(windows)]
    {
        let members = sys::held_job_members(holder, shell)?;
        Ok(members
            .iter()
            .all(|member| *member == shell.pid || is_console_host(*member)))
    }
    #[cfg(unix)]
    {
        // The holder's end ends the session its shell leads, whichever
        // holder holds it.
        let _ = holder;
        let session = Session::left_by(shell.pid, shell.started)?;
        let members = session.members()?;
        if !members.contains(&shell.pid) {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                format!("{} is not the recorded shell, or has ended", shell.pid),
            ));
        }
        Ok(members.iter().all(|member| *member == shell.pid))
    }
}

/// Every process under `root`, parents before children, read from one look
/// at the system's process table. A root that has ended, or has no
/// children, has none. On Windows a child is only one that started after its
/// parent, because the table keeps a parent's pid after the parent has exited
/// and another process may hold that pid now.
pub fn descendants(root: u32) -> io::Result<Vec<u32>> {
    let mut walk = sys::Walk::new()?;
    let mut found: Vec<u32> = Vec::new();
    let mut level = vec![root];
    for _ in 0..MAX_DEPTH {
        let mut next = Vec::new();
        for parent in &level {
            for child in walk.children_of(*parent) {
                if child != root && !found.contains(&child) {
                    found.push(child);
                    next.push(child);
                }
            }
        }
        if next.is_empty() {
            break;
        }
        level = next;
    }
    Ok(found)
}

/// Sets this process's own output aside once it has grown past `limit`
/// bytes: when its standard error is the file at `log`, as a login agent's
/// is when the system appends the agent's output there, that file is renamed
/// to `aside`, replacing the one before, and standard error, and standard
/// output where it went to the same file, go on in a new private file at
/// `log`. Answers whether it did. Output that is not that file (a terminal, a
/// pipe, another file) is left alone, whatever `log` holds, except the file
/// at `aside` with nothing at `log`: a set-aside that failed and could not
/// name its file back leaves the output there, and the next ask moves it on
/// to a new file at `log`.
///
/// The system opens the file once, when it starts the process, so a rename
/// alone would leave this process writing on under the new name; asked again
/// and again while the process runs, this keeps it to two files. `Unsupported`
/// on Windows, which starts no login agent with its output appended to a file.
pub fn set_output_aside(log: &Path, aside: &Path, limit: u64) -> io::Result<bool> {
    sys::set_output_aside(log, aside, limit)
}

#[cfg(unix)]
mod sys {
    use std::os::fd::{AsRawFd, FromRawFd};
    use std::os::unix::net::UnixStream;
    use std::os::unix::process::CommandExt;
    use std::sync::atomic::{AtomicBool, Ordering};

    use super::*;

    /// A group needs no handle: its id is the leader's pid.
    pub(super) struct Tie {
        // The child's dedicated reader gets EOF if the owner crashes.
        _owner: Option<UnixStream>,
        /// A tied child's supervisor ([`spawn_tied`]), which this process
        /// tells to end the tree and which reports how the end went. Boxed:
        /// most children have none, and every owner of a child carries this.
        supervisor: Option<Box<Supervisor>>,
    }

    /// This process's side of a tied child's supervisor: the watch it is
    /// told on and reports on, and its report once it gave one.
    struct Supervisor {
        watch: UnixStream,
        heard: Vec<u8>,
        report: Option<super::Ending>,
    }

    impl Supervisor {
        /// The next line the supervisor says, waiting up to `within`; `None`
        /// once it has said all it will.
        fn hear(&mut self, within: Duration) -> io::Result<Option<String>> {
            let until = Instant::now() + within;
            loop {
                if let Some(end) = self.heard.iter().position(|byte| *byte == b'\n') {
                    let line: Vec<u8> = self.heard.drain(..=end).collect();
                    return Ok(Some(String::from_utf8_lossy(&line[..end]).into_owned()));
                }
                if self.heard.len() > 128 {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "tied supervisor said too much",
                    ));
                }
                let left = until.saturating_duration_since(Instant::now());
                if left.is_zero() {
                    return Err(io::ErrorKind::TimedOut.into());
                }
                // Waited on with `poll`: macOS refuses a read timeout on a
                // socket whose other end has closed, which is how a
                // supervisor that exited leaves it.
                let mut look = libc::pollfd {
                    fd: self.watch.as_raw_fd(),
                    events: libc::POLLIN,
                    revents: 0,
                };
                let wait =
                    libc::c_int::try_from(left.as_millis().max(1)).unwrap_or(libc::c_int::MAX);
                // SAFETY: one valid `pollfd` for the count passed.
                match unsafe { libc::poll(&mut look, 1, wait) } {
                    0 => continue,
                    ready if ready < 0 => {
                        let error = io::Error::last_os_error();
                        if error.kind() == io::ErrorKind::Interrupted {
                            continue;
                        }
                        return Err(error);
                    }
                    _ => {}
                }
                let mut buffer = [0u8; 64];
                match self.watch.read(&mut buffer) {
                    Ok(0) => return Ok(None),
                    Ok(read) => self.heard.extend_from_slice(&buffer[..read]),
                    Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                    Err(error) => return Err(error),
                }
            }
        }

        /// How the supervisor said its tree's end went, waiting up to
        /// `within` for it to say. Silence, or the watch closing first, is
        /// an end nothing confirmed. What it said of its child's start
        /// after this process stopped waiting for that comes first.
        fn report(&mut self, within: Duration) -> super::Ending {
            if let Some(report) = self.report {
                return report;
            }
            let until = Instant::now() + within;
            let report = loop {
                let line = match self.hear(until.saturating_duration_since(Instant::now())) {
                    Ok(Some(line)) => line,
                    _ => break super::Ending::Unconfirmed { left: None },
                };
                break match line.split_once(' ') {
                    Some(("confirmed", ended_any)) => super::Ending::Confirmed {
                        ended_any: ended_any == "1",
                    },
                    Some(("unconfirmed", left)) => super::Ending::Unconfirmed {
                        left: left.parse().ok(),
                    },
                    Some(("started" | "failed", _)) => continue,
                    _ => super::Ending::Unconfirmed { left: None },
                };
            };
            self.report = Some(report);
            report
        }
    }

    /// The variable that makes this program a tied child's supervisor
    /// ([`supervise_if_asked`]): the protocol's version, the watch's
    /// descriptor, the descriptor diagnostics go to, and the end's and the
    /// start's bounds in milliseconds, space separated. The first two keep
    /// their place in every version, so a supervisor of another version can
    /// still say on the watch that it does not speak this one.
    const SUPERVISOR_KEY: &std::ffi::CStr = c"HIDE_TIED_SUPERVISOR";
    const SUPERVISOR_VERSION: &str = "2";

    /// How long a tied child's start may take, from this process's side and
    /// from the supervisor's: a program starting, so only a machine that
    /// cannot run one reaches it.
    const TIED_START_LIMIT: Duration = Duration::from_secs(10);

    /// How much longer than the end's own bound this process waits for the
    /// supervisor's report before it gives the supervisor up.
    const TIED_REPORT_SLACK: Duration = Duration::from_secs(2);

    /// Runs a tied child's supervisor in place of this program's `main` when
    /// this process was started as one ([`spawn_tied`]), and does nothing
    /// else: one look at the environment when the variable is absent.
    #[ctor::ctor(unsafe)]
    fn supervise_if_asked() {
        // SAFETY: before `main`, with this process's one thread.
        let marker = unsafe { libc::getenv(SUPERVISOR_KEY.as_ptr()) };
        if marker.is_null() {
            return;
        }
        // SAFETY: `getenv` answered a string the environment owns, copied
        // before the variable is taken out, so that neither the child nor
        // the processes it starts see it.
        let marker = unsafe { std::ffi::CStr::from_ptr(marker) }
            .to_bytes()
            .to_vec();
        // SAFETY: as above.
        unsafe { libc::unsetenv(SUPERVISOR_KEY.as_ptr()) };
        supervisor::run(&marker, &supervisor::arguments())
    }

    /// The file a tied child's supervisor runs: the one this process was
    /// started from, which on Linux the kernel names even once it was
    /// replaced or deleted at its path. macOS names it by its path only, so
    /// a file put at that path since, as an app update does, is refused
    /// rather than run: it may be another build, or no supervisor at all.
    fn own_program() -> io::Result<PathBuf> {
        #[cfg(target_os = "macos")]
        {
            let image = image_of(std::process::id()).map_err(|error| {
                io::Error::new(
                    error.kind(),
                    format!("this program's own file could not be read: {error}"),
                )
            })?;
            match crate::fs::identity::file_id(&image.path) {
                Ok(file) if file == image.file => Ok(image.path),
                Ok(_) | Err(_) => Err(io::Error::other(super::ProgramReplaced(image.path))),
            }
        }
        #[cfg(not(target_os = "macos"))]
        {
            Ok(PathBuf::from("/proc/self/exe"))
        }
    }

    pub(super) fn spawn_tied(
        command: &mut Command,
        end_limit: Duration,
    ) -> io::Result<(Child, Tie)> {
        // The supervisor runs what `command` names, with its environment and
        // folder; its three standard streams are pipes the child gets. Its
        // own failure to start is not the child's program missing.
        let supervisor_failed = |error: io::Error| {
            io::Error::other(format!("the tied supervisor could not start: {error}"))
        };
        let program = own_program().map_err(|error| {
            if super::program_replaced(&error) {
                error
            } else {
                supervisor_failed(error)
            }
        })?;
        let mut supervisor = Command::new(program);
        supervisor
            .arg(command.get_program())
            .args(command.get_args())
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped());
        for (key, value) in command.get_envs() {
            match value {
                Some(value) => supervisor.env(key, value),
                None => supervisor.env_remove(key),
            };
        }
        if let Some(folder) = command.get_current_dir() {
            supervisor.current_dir(folder);
        }
        let (reader, watch) = UnixStream::pair()?;
        // Where this process's own diagnostics go, so the supervisor's still
        // reach them once this process is gone.
        let diagnostics = diagnostics_of_its_own()?;
        let descriptors = [reader.as_raw_fd(), diagnostics.as_raw_fd()];
        supervisor.env(
            SUPERVISOR_KEY.to_str().unwrap_or_default(),
            format!(
                "{SUPERVISOR_VERSION} {} {} {} {}",
                descriptors[0],
                descriptors[1],
                end_limit.as_millis(),
                TIED_START_LIMIT.as_millis()
            ),
        );
        // SAFETY: only async-signal-safe fcntl and prctl run after fork. The
        // descriptors live until spawn returns, and `supervisor` is dropped
        // here, so the closure never runs on a recycled descriptor.
        unsafe {
            supervisor.pre_exec(move || {
                for descriptor in descriptors {
                    let flags = libc::fcntl(descriptor, libc::F_GETFD);
                    if flags < 0
                        || libc::fcntl(descriptor, libc::F_SETFD, flags & !libc::FD_CLOEXEC) < 0
                    {
                        return Err(io::Error::last_os_error());
                    }
                }
                // Kept across exec: every process under the supervisor whose
                // parent ends comes back under it.
                #[cfg(target_os = "linux")]
                if libc::prctl(libc::PR_SET_CHILD_SUBREAPER, 1, 0, 0, 0) < 0 {
                    return Err(io::Error::last_os_error());
                }
                Ok(())
            });
        }
        let (mut child, mut tie) =
            spawn(&mut supervisor, None, false).map_err(supervisor_failed)?;
        drop(reader);
        drop(diagnostics);
        tie.supervisor = Some(Box::new(Supervisor {
            watch,
            heard: Vec::new(),
            report: None,
        }));
        if let Err(error) = started(&mut tie, TIED_START_LIMIT) {
            // Nothing of the child runs: the supervisor leads its group and
            // holds the child until this process answers, or the child never
            // ran its program. The group is all there is to end.
            let _ = signal(-(child.id() as libc::pid_t), libc::SIGKILL);
            let _ = child.wait();
            return Err(error);
        }
        Ok((child, tie))
    }

    /// Where this process's standard error goes, as a descriptor no write
    /// to blocks and no child inherits. A regular file never blocks a write,
    /// so it is shared as it is; any other stream is opened again by its
    /// name as a description of its own, made nonblocking, so this
    /// process's own writes stay as they were: Linux names every stream but
    /// a socket, macOS only a terminal. Anything else gets `/dev/null`, and
    /// what is written there is dropped rather than ever blocking.
    pub(super) fn diagnostics_of_its_own() -> io::Result<std::os::fd::OwnedFd> {
        // SAFETY: an all-zero `stat` is a valid value, filled before use.
        let mut status: libc::stat = unsafe { std::mem::zeroed() };
        // SAFETY: `fstat` writes into the value this function owns.
        let regular = unsafe { libc::fstat(libc::STDERR_FILENO, &mut status) } == 0
            && status.st_mode & libc::S_IFMT == libc::S_IFREG;
        if regular && let Ok(shared) = duplicate(libc::STDERR_FILENO) {
            return Ok(shared);
        }
        let opened = |name: &std::ffi::CStr| {
            // SAFETY: `open` takes a terminated path and flags and returns a
            // new descriptor this value owns.
            let descriptor = unsafe {
                libc::open(
                    name.as_ptr(),
                    libc::O_WRONLY
                        | libc::O_APPEND
                        | libc::O_NONBLOCK
                        | libc::O_NOCTTY
                        | libc::O_CLOEXEC,
                )
            };
            // SAFETY: as above.
            (descriptor >= 0).then(|| unsafe { std::os::fd::OwnedFd::from_raw_fd(descriptor) })
        };
        #[cfg(target_os = "linux")]
        if let Some(own) = opened(c"/proc/self/fd/2") {
            return Ok(own);
        }
        #[cfg(not(target_os = "linux"))]
        {
            let mut name = [0 as libc::c_char; 256];
            // SAFETY: `ttyname_r` writes a terminated name of at most the
            // buffer's length.
            if unsafe { libc::ttyname_r(libc::STDERR_FILENO, name.as_mut_ptr(), name.len()) } == 0
                // SAFETY: as above.
                && let Some(own) = opened(unsafe { std::ffi::CStr::from_ptr(name.as_ptr()) })
            {
                return Ok(own);
            }
        }
        opened(c"/dev/null").ok_or_else(io::Error::last_os_error)
    }

    /// A copy of `descriptor` that no child inherits.
    fn duplicate(descriptor: libc::c_int) -> io::Result<std::os::fd::OwnedFd> {
        // SAFETY: `fcntl` duplicates a descriptor this process holds.
        let copy = unsafe { libc::fcntl(descriptor, libc::F_DUPFD_CLOEXEC, 3) };
        if copy < 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: the copy is a new descriptor this function owns.
        Ok(unsafe { std::os::fd::OwnedFd::from_raw_fd(copy) })
    }

    /// Waits up to `limit` for the supervisor to say that the child runs,
    /// or why it does not, and answers an error only when nothing of the
    /// child runs. The supervisor says `spawned` while it holds the child,
    /// and lets it go only once this process answers `go`, which it does
    /// only within `limit`: an owner past it never answers, and the
    /// supervisor then ends the held child itself, so nothing ran. Once
    /// `go` is written the child may run and start processes of its own
    /// whatever the supervisor says or fails to say next, and the supervisor
    /// can end before it says more, which the child itself can do: anything
    /// but `failed` then hands the child to its owner, whose end of it ends
    /// its tree as every end does.
    fn started(tie: &mut Tie, limit: Duration) -> io::Result<()> {
        let supervisor = tie
            .supervisor
            .as_mut()
            .ok_or_else(|| io::Error::other("tied child has no supervisor"))?;
        let until = Instant::now() + limit;
        let timed_out = || {
            io::Error::new(
                io::ErrorKind::TimedOut,
                "tied supervisor said nothing in time: this program has no supervisor, or cannot start",
            )
        };
        let mut released = false;
        loop {
            let line = match supervisor.hear(until.saturating_duration_since(Instant::now())) {
                Ok(Some(line)) => line,
                Ok(None) | Err(_) if released => return Ok(()),
                Ok(None) => {
                    return Err(io::Error::new(
                        io::ErrorKind::UnexpectedEof,
                        "tied supervisor ended before its child started: this program has no supervisor",
                    ));
                }
                Err(error) if error.kind() == io::ErrorKind::TimedOut => return Err(timed_out()),
                Err(error) => return Err(error),
            };
            match line.split_once(' ') {
                Some(("spawned", _)) if !released => {
                    if Instant::now() >= until {
                        return Err(timed_out());
                    }
                    // A supervisor that cannot hear it has not let the child go.
                    std::io::Write::write_all(&mut supervisor.watch, b"go\n")?;
                    released = true;
                }
                Some(("failed", code)) => {
                    return Err(code
                        .parse()
                        .map(io::Error::from_raw_os_error)
                        .unwrap_or_else(|_| io::Error::other("tied child did not start")));
                }
                _ if released => return Ok(()),
                Some(("unsupported", version)) => {
                    return Err(io::Error::new(
                        io::ErrorKind::Unsupported,
                        format!(
                            "this program's file speaks tied supervisor version {version}, not {SUPERVISOR_VERSION}: it was replaced by another build"
                        ),
                    ));
                }
                _ => {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        format!("tied supervisor said {line:?}"),
                    ));
                }
            }
        }
    }

    /// The supervisor has exited: its report says whether its tree ended,
    /// and it said it before it exited.
    pub(super) fn reaped(tie: &mut Tie) -> io::Result<()> {
        match tie.supervisor.as_mut() {
            Some(supervisor) => supervisor.report(TIED_REPORT_SLACK).result().map(drop),
            None => Ok(()),
        }
    }

    /// What a tied child's supervisor ends ([`supervisor::run`]): every
    /// process under it on Linux, where it is a child subreaper, so a
    /// process whose parent ends comes back under it. macOS has no
    /// subreaper and keeps instead, for each process, the unique id of the
    /// process that started it, also once launchd takes it: the tree is
    /// the child and what chains by those ids to the supervisor or the
    /// child, whose ids are read before the child runs. A process whose
    /// starter is neither and was reaped before any look saw it breaks the
    /// chain there (docs/INSTALL.md, What each system supports).
    struct Tree {
        supervisor: u32,
        child: u32,
        #[cfg(target_os = "macos")]
        roots: [u64; 2],
        /// Every unique id a look found in the tree, kept from look to
        /// look so that a process whose starter one look saw still chains
        /// once that starter is gone.
        #[cfg(target_os = "macos")]
        known: std::collections::BTreeSet<u64>,
        /// The last look was whole and found no process of the tree.
        #[cfg(target_os = "macos")]
        quiet: bool,
    }

    /// What one look at a tied tree saw: its processes that still run, each
    /// named so that its kill reaches it alone, and whether the look proved
    /// that none runs. Only a proof ends the tree; a look that could not
    /// read the table, or name a process it found, proves nothing.
    struct Seen {
        running: Vec<Member>,
        gone: bool,
    }

    impl Tree {
        /// Linux: the kernel's word is the proof. Every process of the tree
        /// whose parent ended came back under the supervisor, so once waiting
        /// reports no child of it, exited or running, nothing of the tree
        /// runs; the look reaps what exited as it asks, keeping the child's
        /// status. What runs is named from one pass over `/proc`: a pass or
        /// a name that fails leaves a process unkilled for this look, and
        /// the kernel still counts it.
        #[cfg(not(target_os = "macos"))]
        fn look(&mut self, status: &mut Option<libc::c_int>) -> Seen {
            if !supervisor::reap(self.child, status) {
                return Seen {
                    running: Vec::new(),
                    gone: true,
                };
            }
            let running = descendants(self.supervisor)
                .unwrap_or_default()
                .into_iter()
                .filter(|pid| is_alive(*pid))
                .filter_map(|pid| Member::pin(pid, self.supervisor))
                .collect();
            Seen {
                running,
                gone: false,
            }
        }

        #[cfg(target_os = "macos")]
        fn look(&mut self, status: &mut Option<libc::c_int>) -> Seen {
            self.look_between(status, || {})
        }

        /// macOS: two looks in a row that are whole and find no process of
        /// the tree are the proof. A table that does not read, or a process
        /// whose ids do not read while it exists, leaves a look short of
        /// whole. A look that found a process of the tree is never quiet,
        /// also once that process ended before the look at which of them
        /// still run: what it started meanwhile is in no table yet, and the
        /// next look finds it by the ids this one kept. `between` runs
        /// between the table and that look, where a test moves the tree.
        #[cfg(target_os = "macos")]
        fn look_between(
            &mut self,
            status: &mut Option<libc::c_int>,
            between: impl FnOnce(),
        ) -> Seen {
            supervisor::reap(self.child, status);
            let (found, whole) = match all_pids() {
                Ok(pids) => {
                    let table: Vec<(u32, io::Result<[u64; 2]>)> =
                        pids.into_iter().map(|pid| (pid, unique_ids(pid))).collect();
                    lineage(&table, self.roots, &mut self.known)
                }
                Err(_) => (Vec::new(), false),
            };
            between();
            let quiet = whole && found.is_empty();
            let gone = quiet && self.quiet;
            self.quiet = quiet;
            let running: Vec<Member> = found
                .into_iter()
                .filter(|(pid, _)| is_alive(*pid))
                .map(|(pid, id)| Member { pid, id })
                .collect();
            Seen { running, gone }
        }
    }

    /// Kills every running process of a tied tree but its supervisor, and
    /// looks again until a look proves that none runs: a process can start
    /// another between a look and its kill. A killed process is gone within
    /// milliseconds, so past `limit` only one the kill cannot end, a tree
    /// that keeps starting processes, or one the looks cannot see is left,
    /// and the end is unconfirmed.
    fn end_tree(
        tree: &mut Tree,
        status: &mut Option<libc::c_int>,
        limit: Duration,
    ) -> super::Ending {
        let until = Instant::now() + limit;
        let mut ended_any = false;
        loop {
            let seen = tree.look(status);
            if seen.gone {
                return super::Ending::Confirmed { ended_any };
            }
            if Instant::now() >= until {
                return super::Ending::Unconfirmed {
                    left: (!seen.running.is_empty()).then_some(seen.running.len()),
                };
            }
            for member in &seen.running {
                ended_any |= member.kill();
            }
            pause_until(Instant::now() + Duration::from_millis(1));
        }
    }

    /// A process to end, named so that its kill reaches that process and
    /// never one that took its pid since it was found. Linux pins it with a
    /// pidfd, checked to be under the ancestor it was found under once
    /// open; macOS keeps its unique id, checked again right before the
    /// signal, since no macOS call signals a process by its unique id.
    struct Member {
        #[cfg(not(target_os = "linux"))]
        pid: u32,
        #[cfg(target_os = "linux")]
        pidfd: std::os::fd::OwnedFd,
        #[cfg(target_os = "macos")]
        id: u64,
    }

    impl Member {
        /// `None` for a process that is gone, is not under `ancestor`, or
        /// cannot be pinned: each leaves nothing this value could signal.
        #[cfg(target_os = "linux")]
        fn pin(pid: u32, ancestor: u32) -> Option<Self> {
            // SAFETY: `pidfd_open` takes a pid and flags and returns a new
            // descriptor this value owns.
            let fd = unsafe { libc::syscall(libc::SYS_pidfd_open, pid as libc::pid_t, 0) };
            if fd < 0 {
                return None;
            }
            // SAFETY: the descriptor was just opened and is owned here alone.
            let pidfd = unsafe { std::os::fd::OwnedFd::from_raw_fd(fd as libc::c_int) };
            descends_from(pid, ancestor).then_some(Self { pidfd })
        }

        #[cfg(target_os = "linux")]
        fn kill(&self) -> bool {
            // SAFETY: the descriptor is open; no signal information is passed.
            let sent = unsafe {
                libc::syscall(
                    libc::SYS_pidfd_send_signal,
                    self.pidfd.as_raw_fd(),
                    libc::SIGKILL,
                    std::ptr::null::<libc::siginfo_t>(),
                    0,
                )
            };
            sent == 0
        }

        #[cfg(target_os = "macos")]
        fn pin(pid: u32, _: u32) -> Option<Self> {
            unique_id(pid).ok().map(|id| Self { pid, id })
        }

        #[cfg(target_os = "macos")]
        fn kill(&self) -> bool {
            unique_id(self.pid).is_ok_and(|id| id == self.id)
                && signal(self.pid as libc::pid_t, libc::SIGKILL).is_ok()
        }

        /// Unix systems other than Linux and macOS are not supported
        /// targets; this keeps them building with the walk's pid.
        #[cfg(not(any(target_os = "linux", target_os = "macos")))]
        fn pin(pid: u32, _: u32) -> Option<Self> {
            Some(Self { pid })
        }

        #[cfg(not(any(target_os = "linux", target_os = "macos")))]
        fn kill(&self) -> bool {
            signal(self.pid as libc::pid_t, libc::SIGKILL).is_ok()
        }
    }

    /// The processes of `table`, each with the unique ids `unique_ids` read
    /// for it, that are in the tree of a supervisor and child with the
    /// unique ids `[supervisor, child]`, with their unique ids: the child,
    /// a process `known` holds from an earlier look, and every process
    /// whose starter is one of these or the supervisor. `known` gains each
    /// one found. The answer is whole unless the ids of a process did not
    /// read while it still existed; one that ended between the table and
    /// its read (`ESRCH`) is gone.
    #[cfg(target_os = "macos")]
    fn lineage(
        table: &[(u32, io::Result<[u64; 2]>)],
        [supervisor, child]: [u64; 2],
        known: &mut std::collections::BTreeSet<u64>,
    ) -> (Vec<(u32, u64)>, bool) {
        let mut whole = true;
        let mut ids = Vec::new();
        for (pid, read) in table {
            match read {
                Ok(read) => ids.push((*pid, *read)),
                Err(error) if error.raw_os_error() == Some(libc::ESRCH) => {}
                Err(_) => whole = false,
            }
        }
        known.extend([supervisor, child]);
        let mut found: Vec<(u32, u64)> = Vec::new();
        loop {
            let before = found.len();
            for (pid, [id, starter]) in &ids {
                let in_tree = *id != supervisor && (known.contains(id) || known.contains(starter));
                if in_tree && !found.iter().any(|(found, _)| found == pid) {
                    known.insert(*id);
                    found.push((*pid, *id));
                }
            }
            if found.len() == before {
                return (found, whole);
            }
        }
    }

    #[cfg(target_os = "macos")]
    fn unique_id(pid: u32) -> io::Result<u64> {
        unique_ids(pid).map(|[id, _]| id)
    }

    /// A process's unique id and the unique id of the process that started
    /// it, which the system keeps when it hands the process to launchd. No
    /// id is ever given to another process, unlike a pid.
    #[cfg(target_os = "macos")]
    fn unique_ids(pid: u32) -> io::Result<[u64; 2]> {
        // `struct proc_uniqidentifierinfo` (`sys/proc_info.h`), which libc
        // does not declare.
        #[repr(C)]
        #[derive(Default)]
        struct Identifiers {
            uuid: [u8; 16],
            unique_id: u64,
            starter_unique_id: u64,
            id_version: i32,
            reserved: [u32; 1],
            reserved_more: [u64; 2],
        }
        const PROC_PIDUNIQIDENTIFIERINFO: libc::c_int = 17;
        let raw = system_pid(pid)?;
        let mut info = Identifiers::default();
        let size = std::mem::size_of::<Identifiers>() as libc::c_int;
        // SAFETY: the buffer is a value we own of the size we pass.
        let written = unsafe {
            libc::proc_pidinfo(
                raw,
                PROC_PIDUNIQIDENTIFIERINFO,
                0,
                (&mut info as *mut Identifiers).cast(),
                size,
            )
        };
        if written != size {
            return Err(io::Error::last_os_error());
        }
        Ok([info.unique_id, info.starter_unique_id])
    }

    /// A tied child's supervisor: this program, started again by
    /// [`spawn_tied`] with [`SUPERVISOR_KEY`] set, which runs here from a
    /// constructor before `main`, so it keeps to the C library and to
    /// what of the standard library needs nothing `main` sets up, and
    /// never panics on purpose. It starts the child, held before it runs
    /// until its unique id is read (macOS), says that it runs, and waits:
    /// for the child to exit, for the owner to write `end`, or for the
    /// watch to close, which is the owner's death. Each way it ends the
    /// tree the same way ([`end_tree`]), says how that went, and exits
    /// with the child's status. On Linux it reaps every orphan that comes
    /// back under it while the tree runs, and nothing while it ends it, so
    /// a killed child's pid stays its own until the supervisor exits.
    pub(super) mod supervisor {
        use std::ffi::CString;
        use std::io::Write;
        use std::sync::atomic::AtomicI32;

        use super::*;

        /// The write end of the pipe a child's exit wakes the supervisor on.
        static WAKE: AtomicI32 = AtomicI32::new(-1);

        /// The signals the supervisor ignores from before it starts the
        /// child, which the child gets back as they were before it runs.
        const SHIELDED: [libc::c_int; 5] = [
            libc::SIGPIPE,
            libc::SIGHUP,
            libc::SIGINT,
            libc::SIGQUIT,
            libc::SIGTERM,
        ];

        extern "C" fn on_child(_: libc::c_int) {
            let wake = WAKE.load(Ordering::Relaxed);
            if wake >= 0 {
                let saved = io::Error::last_os_error().raw_os_error().unwrap_or(0);
                let byte = 0u8;
                // SAFETY: `write` is async-signal-safe; a full pipe already
                // holds a wake, so a refused write loses nothing.
                unsafe { libc::write(wake, (&byte as *const u8).cast(), 1) };
                set_errno(saved);
            }
        }

        fn set_errno(value: libc::c_int) {
            // SAFETY: the location is this thread's own errno.
            unsafe {
                #[cfg(target_os = "linux")]
                {
                    *libc::__errno_location() = value;
                }
                #[cfg(target_os = "macos")]
                {
                    *libc::__error() = value;
                }
            }
            #[cfg(not(any(target_os = "linux", target_os = "macos")))]
            let _ = value;
        }

        /// The child's program and arguments: this process's arguments after
        /// its own name. Linux reads them from the kernel, since some C
        /// libraries call a constructor without them.
        pub(in super::super) fn arguments() -> Vec<CString> {
            #[cfg(target_os = "linux")]
            {
                let mut line = std::fs::read("/proc/self/cmdline").unwrap_or_default();
                if line.last() == Some(&0) {
                    line.pop();
                }
                line.split(|byte| *byte == 0)
                    .skip(1)
                    .filter_map(|argument| CString::new(argument).ok())
                    .collect()
            }
            #[cfg(not(target_os = "linux"))]
            {
                // SAFETY: the C runtime keeps the arguments for the life of
                // the process and sets them before any constructor runs.
                unsafe {
                    let count = *libc::_NSGetArgc();
                    let values = *libc::_NSGetArgv();
                    (1..count.max(0) as usize)
                        .map(|index| std::ffi::CStr::from_ptr(*values.add(index)).to_owned())
                        .collect()
                }
            }
        }

        /// Runs the supervisor and exits as the child did.
        pub(in super::super) fn run(marker: &[u8], arguments: &[CString]) -> ! {
            exit_as(supervise(marker, arguments))
        }

        enum Why {
            Exited,
            Told,
            OwnerGone,
        }

        fn supervise(marker: &[u8], arguments: &[CString]) -> Option<libc::c_int> {
            let marker = std::str::from_utf8(marker).ok()?;
            let mut fields = marker.split(' ');
            let version = fields.next()?;
            let watch_fd: libc::c_int = fields.next()?.parse().ok()?;
            close_on_exec(watch_fd);
            // SAFETY: the owner passed this descriptor open, for this
            // process alone.
            let mut watch = unsafe { UnixStream::from_raw_fd(watch_fd) };
            // A line the owner does not read in time is lost rather than
            // keeping the supervisor from its end.
            let _ = watch.set_nonblocking(true);
            // From before the child exists, the tree's own signals to its
            // group (a `kill 0`) reach the supervisor too, which ends only by
            // its own decision, and a write to an owner that is gone is an
            // error, not its end. The child gets them back as this process
            // was given them before it runs.
            let mut given = [libc::SIG_DFL; SHIELDED.len()];
            for (given, shielded) in given.iter_mut().zip(SHIELDED) {
                // SAFETY: plain calls on this process's own signal state.
                let before = unsafe { libc::signal(shielded, libc::SIG_IGN) };
                if before != libc::SIG_ERR {
                    *given = before;
                }
            }
            if version != SUPERVISOR_VERSION {
                let _ = writeln!(watch, "unsupported {SUPERVISOR_VERSION}");
                return None;
            }
            let diagnostics_fd: libc::c_int = fields.next()?.parse().ok()?;
            close_on_exec(diagnostics_fd);
            // SAFETY: as the watch.
            let diagnostics = unsafe { std::fs::File::from_raw_fd(diagnostics_fd) };
            let limit = Duration::from_millis(fields.next()?.parse().ok()?);
            let start_limit = Duration::from_millis(fields.next()?.parse().ok()?);
            let (wake, woken) = match wake_pipe() {
                Ok(pipe) => pipe,
                Err(error) => {
                    let _ = writeln!(watch, "failed {}", error.raw_os_error().unwrap_or(0));
                    return None;
                }
            };
            WAKE.store(woken, Ordering::Relaxed);
            // SAFETY: an all-zero `sigaction` is a valid value, filled before use.
            unsafe {
                let mut action: libc::sigaction = std::mem::zeroed();
                action.sa_sigaction = on_child as extern "C" fn(libc::c_int) as usize;
                action.sa_flags = libc::SA_RESTART | libc::SA_NOCLDSTOP;
                libc::sigemptyset(&mut action.sa_mask);
                libc::sigaction(libc::SIGCHLD, &action, std::ptr::null_mut());
            }
            let (child, mut tree) = match start(arguments, &mut watch, &given, start_limit) {
                Ok(started) => started,
                Err(error) => {
                    // Nothing of the child runs: it never ran its program,
                    // and it was reaped. An owner that stopped waiting for
                    // the start reads its end from that.
                    let _ = writeln!(watch, "failed {}", error.raw_os_error().unwrap_or(0));
                    let _ = writeln!(watch, "confirmed 0");
                    return Some(127 << 8);
                }
            };
            leave_streams();
            let mut status = None;
            let mut released = false;
            let mut heard = Vec::new();
            let why = loop {
                reap(child, &mut status);
                if status.is_some() {
                    if released {
                        return status;
                    }
                    break Why::Exited;
                }
                let mut looks = [
                    libc::pollfd {
                        fd: if released { -1 } else { watch_fd },
                        events: libc::POLLIN,
                        revents: 0,
                    },
                    libc::pollfd {
                        fd: wake,
                        events: libc::POLLIN,
                        revents: 0,
                    },
                ];
                // SAFETY: the array is valid for the count passed.
                if unsafe { libc::poll(looks.as_mut_ptr(), 2, -1) } < 0 {
                    continue;
                }
                if looks[1].revents != 0 {
                    let mut drained = [0u8; 64];
                    // SAFETY: the buffer is valid for its length.
                    while unsafe { libc::read(wake, drained.as_mut_ptr().cast(), drained.len()) }
                        > 0
                    {}
                }
                if looks[0].revents != 0 {
                    let mut buffer = [0u8; 64];
                    match watch.read(&mut buffer) {
                        Ok(0) => break Why::OwnerGone,
                        Ok(read) => heard.extend_from_slice(&buffer[..read]),
                        Err(error)
                            if matches!(
                                error.kind(),
                                io::ErrorKind::Interrupted | io::ErrorKind::WouldBlock
                            ) => {}
                        Err(_) => break Why::OwnerGone,
                    }
                    let mut told = false;
                    while let Some(end) = heard.iter().position(|byte| *byte == b'\n') {
                        let line: Vec<u8> = heard.drain(..=end).collect();
                        match &line[..end] {
                            b"end" => told = true,
                            b"release" => released = true,
                            _ => {}
                        }
                    }
                    if told {
                        break Why::Told;
                    }
                    heard.truncate(64);
                }
            };
            let ending = end_tree(&mut tree, &mut status, limit);
            if status.is_none() {
                let mut raw = 0;
                let flags = match ending {
                    super::super::Ending::Confirmed { .. } => 0,
                    super::super::Ending::Unconfirmed { .. } => libc::WNOHANG,
                };
                // SAFETY: waits for this process's own child.
                if unsafe { libc::waitpid(child as libc::pid_t, &mut raw, flags) } > 0 {
                    status = Some(raw);
                }
            }
            match ending {
                super::super::Ending::Confirmed { ended_any } => {
                    let _ = writeln!(watch, "confirmed {}", u8::from(ended_any));
                }
                super::super::Ending::Unconfirmed { left } => {
                    let left = left.unwrap_or(0);
                    let _ = writeln!(watch, "unconfirmed {left}");
                    diagnose(
                        &diagnostics,
                        &format!(
                            "process.tied_tree_outlived_its_end supervisor={} child={child} left={left} after={}\n",
                            tree.supervisor,
                            match why {
                                Why::Exited => "child_exit",
                                Why::Told => "owner_end",
                                Why::OwnerGone => "owner_gone",
                            }
                        ),
                    );
                }
            }
            status
        }

        /// Writes `line` to the owner's diagnostics in one write, which the
        /// owner gave as a descriptor that never blocks
        /// ([`super::diagnostics_of_its_own`]): a line that does not fit at
        /// once is dropped, so a pipe nobody empties cannot keep the
        /// supervisor from exiting.
        fn diagnose(diagnostics: &std::fs::File, line: &str) {
            // SAFETY: a plain write of a buffer this function borrows.
            unsafe { libc::write(diagnostics.as_raw_fd(), line.as_ptr().cast(), line.len()) };
        }

        fn close_on_exec(descriptor: libc::c_int) {
            // SAFETY: plain calls on a descriptor this process holds.
            unsafe {
                let flags = libc::fcntl(descriptor, libc::F_GETFD);
                if flags >= 0 {
                    libc::fcntl(descriptor, libc::F_SETFD, flags | libc::FD_CLOEXEC);
                }
            }
        }

        /// A pipe whose ends no child inherits, read end first; the write
        /// end never blocks.
        fn pipe() -> io::Result<[libc::c_int; 2]> {
            let mut ends = [0; 2];
            // SAFETY: the array has room for the two descriptors.
            if unsafe { libc::pipe(ends.as_mut_ptr()) } < 0 {
                return Err(io::Error::last_os_error());
            }
            for end in ends {
                close_on_exec(end);
            }
            Ok(ends)
        }

        fn wake_pipe() -> io::Result<(libc::c_int, libc::c_int)> {
            let [read, write] = pipe()?;
            for end in [read, write] {
                // SAFETY: plain calls on descriptors this process holds.
                unsafe {
                    let flags = libc::fcntl(end, libc::F_GETFL);
                    libc::fcntl(end, libc::F_SETFL, flags | libc::O_NONBLOCK);
                }
            }
            Ok((read, write))
        }

        /// Starts the child, held before it runs until what names its tree
        /// is read and the owner has been told it exists (`spawned`), and
        /// answers its pid once it runs its program (`started`). A program
        /// that cannot run is the error `execvp` gave.
        fn start(
            arguments: &[CString],
            watch: &mut UnixStream,
            given: &[libc::sighandler_t; SHIELDED.len()],
            limit: Duration,
        ) -> io::Result<(u32, Tree)> {
            if arguments.is_empty() {
                return Err(io::ErrorKind::InvalidInput.into());
            }
            let mut pointers: Vec<*const libc::c_char> =
                arguments.iter().map(|argument| argument.as_ptr()).collect();
            pointers.push(std::ptr::null());
            let [held, hold] = pipe()?;
            let [failed, fail] = pipe()?;
            // SAFETY: this process has one thread, so the child may run
            // anything; it runs only the calls below.
            let pid = unsafe { libc::fork() };
            if pid == 0 {
                // SAFETY: as above.
                unsafe {
                    libc::close(hold);
                    libc::close(failed);
                    for (shielded, given) in SHIELDED.into_iter().zip(given) {
                        libc::signal(shielded, *given);
                    }
                    let mut byte = 0u8;
                    loop {
                        let read = libc::read(held, (&mut byte as *mut u8).cast(), 1);
                        if read == 1 {
                            break;
                        }
                        if read == 0
                            || io::Error::last_os_error().kind() != io::ErrorKind::Interrupted
                        {
                            libc::_exit(125);
                        }
                    }
                    libc::execvp(pointers[0], pointers.as_ptr());
                    let error = io::Error::last_os_error().raw_os_error().unwrap_or(0);
                    libc::write(fail, (&error as *const libc::c_int).cast(), 4);
                    libc::_exit(127);
                }
            }
            // SAFETY: plain closes of this process's own ends.
            unsafe {
                libc::close(held);
                libc::close(fail);
            }
            if pid < 0 {
                let error = io::Error::last_os_error();
                // SAFETY: as above.
                unsafe {
                    libc::close(hold);
                    libc::close(failed);
                }
                return Err(error);
            }
            let supervisor = std::process::id();
            // What names the tree is read while the child is still held, so
            // a failure leaves nothing running: the child ends as its hold
            // closes, before it runs anything.
            #[cfg(target_os = "macos")]
            let roots =
                match unique_id(supervisor).and_then(|own| Ok([own, unique_id(pid as u32)?])) {
                    Ok(roots) => roots,
                    Err(error) => {
                        let mut raw = 0;
                        // SAFETY: plain closes of this process's own ends, and a
                        // wait for its own child, which exits once its hold closes.
                        unsafe {
                            libc::close(hold);
                            libc::close(failed);
                            libc::waitpid(pid, &mut raw, 0);
                        }
                        return Err(error);
                    }
                };
            let tree = Tree {
                supervisor,
                child: pid as u32,
                #[cfg(target_os = "macos")]
                roots,
                #[cfg(target_os = "macos")]
                known: std::collections::BTreeSet::from(roots),
                #[cfg(target_os = "macos")]
                quiet: false,
            };
            let _ = writeln!(watch, "spawned {pid}");
            if !answered(watch, limit) {
                let mut raw = 0;
                // SAFETY: as above: the held child exits once its hold closes.
                unsafe {
                    libc::close(hold);
                    libc::close(failed);
                    libc::waitpid(pid, &mut raw, 0);
                }
                return Err(io::Error::from_raw_os_error(libc::ETIMEDOUT));
            }
            let byte = 0u8;
            let mut error = 0 as libc::c_int;
            // SAFETY: plain reads and writes of values this function owns.
            let told = unsafe {
                libc::write(hold, (&byte as *const u8).cast(), 1);
                libc::close(hold);
                let told = loop {
                    let read = libc::read(failed, (&mut error as *mut libc::c_int).cast(), 4);
                    if read >= 0 || io::Error::last_os_error().kind() != io::ErrorKind::Interrupted
                    {
                        break read;
                    }
                };
                libc::close(failed);
                told
            };
            if told == 4 {
                let mut raw = 0;
                // SAFETY: waits for this process's own child, which has exited.
                unsafe { libc::waitpid(pid, &mut raw, 0) };
                return Err(io::Error::from_raw_os_error(error));
            }
            let _ = writeln!(watch, "started {pid}");
            Ok((pid as u32, tree))
        }

        /// Whether the owner answers `spawned` with `go` within `limit`.
        /// Silence, the owner's end or anything else is no, and the child is
        /// never let go: an owner past its own bound does not answer. Read a
        /// byte at a time, so nothing said after it is taken.
        fn answered(watch: &mut UnixStream, limit: Duration) -> bool {
            let until = Instant::now() + limit;
            let mut heard = Vec::new();
            loop {
                if heard.last() == Some(&b'\n') {
                    return heard == b"go\n";
                }
                if heard.len() > 8 {
                    return false;
                }
                let left = until.saturating_duration_since(Instant::now());
                if left.is_zero() {
                    return false;
                }
                let mut look = libc::pollfd {
                    fd: watch.as_raw_fd(),
                    events: libc::POLLIN,
                    revents: 0,
                };
                let wait =
                    libc::c_int::try_from(left.as_millis().max(1)).unwrap_or(libc::c_int::MAX);
                // SAFETY: one valid `pollfd` for the count passed.
                match unsafe { libc::poll(&mut look, 1, wait) } {
                    0 => continue,
                    ready if ready < 0 => {
                        if io::Error::last_os_error().kind() == io::ErrorKind::Interrupted {
                            continue;
                        }
                        return false;
                    }
                    _ => {}
                }
                let mut byte = [0u8; 1];
                match watch.read(&mut byte) {
                    Ok(0) => return false,
                    Ok(_) => heard.push(byte[0]),
                    Err(error)
                        if matches!(
                            error.kind(),
                            io::ErrorKind::Interrupted | io::ErrorKind::WouldBlock
                        ) => {}
                    Err(_) => return false,
                }
            }
        }

        /// The child has the supervisor's standard streams, which are the
        /// owner's pipes; letting go of them leaves their end to the child.
        fn leave_streams() {
            // SAFETY: plain calls on this process's own descriptors.
            unsafe {
                let null = libc::open(c"/dev/null".as_ptr(), libc::O_RDWR);
                if null >= 0 {
                    for stream in 0..3 {
                        libc::dup2(null, stream);
                    }
                    if null > 2 {
                        libc::close(null);
                    }
                }
            }
        }

        /// Reaps every exited child of the supervisor without waiting, keeps
        /// the child's status when it is one of them, and says whether the
        /// supervisor still has a child, exited or running: only the
        /// kernel's `ECHILD` says it has none.
        pub(in super::super) fn reap(child: u32, status: &mut Option<libc::c_int>) -> bool {
            // Linux: whatever signal a child that came back under the
            // supervisor ends with, it is still a child.
            #[cfg(target_os = "linux")]
            let every = libc::__WALL;
            #[cfg(not(target_os = "linux"))]
            let every = 0;
            loop {
                let mut raw = 0;
                // SAFETY: waits, without blocking, for this process's children.
                let reaped = unsafe { libc::waitpid(-1, &mut raw, libc::WNOHANG | every) };
                if reaped > 0 {
                    if reaped as u32 == child {
                        *status = Some(raw);
                    }
                    continue;
                }
                if reaped == 0 {
                    return true;
                }
                match io::Error::last_os_error().raw_os_error() {
                    Some(libc::EINTR) => {}
                    Some(libc::ECHILD) => return false,
                    _ => return true,
                }
            }
        }

        /// Exits with the child's status: its exit code, or the signal that
        /// ended it, except one that would leave a core dump of this
        /// program, which is passed on by its number as a shell does.
        fn exit_as(status: Option<libc::c_int>) -> ! {
            // SAFETY: plain calls that end this process.
            unsafe {
                match status {
                    Some(status) if libc::WIFEXITED(status) => {
                        libc::_exit(libc::WEXITSTATUS(status))
                    }
                    Some(status) if libc::WIFSIGNALED(status) => {
                        let ended_by = libc::WTERMSIG(status);
                        if !libc::WCOREDUMP(status)
                            && [
                                libc::SIGHUP,
                                libc::SIGINT,
                                libc::SIGKILL,
                                libc::SIGPIPE,
                                libc::SIGALRM,
                                libc::SIGTERM,
                                libc::SIGUSR1,
                                libc::SIGUSR2,
                            ]
                            .contains(&ended_by)
                        {
                            libc::signal(ended_by, libc::SIG_DFL);
                            let mut set: libc::sigset_t = std::mem::zeroed();
                            libc::sigemptyset(&mut set);
                            libc::sigaddset(&mut set, ended_by);
                            libc::sigprocmask(libc::SIG_UNBLOCK, &set, std::ptr::null_mut());
                            libc::raise(ended_by);
                        }
                        libc::_exit(128 + ended_by)
                    }
                    _ => libc::_exit(125),
                }
            }
        }
    }

    // A resident leaves the group on its own (`setsid`): there is nothing
    // to let.
    pub(super) fn spawn(
        command: &mut Command,
        deadline: Option<Instant>,
        _residents_leave: bool,
    ) -> io::Result<(Child, Tie)> {
        for key in OWNER_LAUNCH_KEYS {
            command.env_remove(key);
        }
        command.process_group(0);
        let Some(deadline) = deadline else {
            return command.spawn().map(|child| {
                (
                    child,
                    Tie {
                        _owner: None,
                        supervisor: None,
                    },
                )
            });
        };
        deadline
            .checked_duration_since(Instant::now())
            .filter(|value| !value.is_zero())
            .ok_or_else(|| io::Error::from(io::ErrorKind::TimedOut))?;
        let (reader, mut owner) = UnixStream::pair()?;
        let descriptor = reader.as_raw_fd();
        command.env(OWNER_LAUNCH_KEYS[0], descriptor.to_string());
        // SAFETY: only async-signal-safe fcntl runs after fork. The descriptor
        // lives through spawn; guarded spawn consumes Command, so the closure
        // cannot later act on a recycled descriptor in a reused Command.
        unsafe {
            command.pre_exec(move || {
                let flags = libc::fcntl(descriptor, libc::F_GETFD);
                if flags < 0
                    || libc::fcntl(descriptor, libc::F_SETFD, flags & !libc::FD_CLOEXEC) < 0
                {
                    return Err(io::Error::last_os_error());
                }
                Ok(())
            });
        }
        let child = command.spawn()?;
        drop(reader);
        let mut ready = [0u8; 1];
        let acknowledged = (|| {
            let remaining = deadline
                .checked_duration_since(Instant::now())
                .filter(|value| !value.is_zero())
                .ok_or_else(|| io::Error::from(io::ErrorKind::TimedOut))?;
            owner.set_read_timeout(Some(remaining))?;
            owner.read_exact(&mut ready)
        })()
        .and_then(|()| {
            if ready == *b"R" && Instant::now() < deadline {
                Ok(())
            } else {
                Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "owner watch not acknowledged",
                ))
            }
        });
        if let Err(source) = acknowledged {
            let tie = Tie {
                _owner: Some(owner),
                supervisor: None,
            };
            let owned = OwnedChild {
                child,
                tie,
                tied: false,
                ended: false,
                reaped: false,
                released: false,
                bounded_drop: true,
            };
            return Err(failed_guarded_spawn(source, owned, deadline));
        }
        Ok((
            child,
            Tie {
                _owner: Some(owner),
                supervisor: None,
            },
        ))
    }

    static WATCH_OPEN: AtomicBool = AtomicBool::new(false);

    pub(super) fn watch_closed() {
        WATCH_OPEN.store(false, Ordering::SeqCst);
    }

    pub(super) fn watch_owner(value: std::ffi::OsString) -> io::Result<OwnerWatch> {
        use std::io::Write;
        let descriptor = value
            .to_str()
            .and_then(|v| v.parse::<libc::c_int>().ok())
            .filter(|v| *v >= 3)
            .ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "invalid owner launch descriptor",
                )
            })?;
        let mut kind = 0;
        let mut length = std::mem::size_of_val(&kind) as libc::socklen_t;
        // SAFETY: output pointers refer to live locals, and descriptor is
        // checked as a stream socket before ownership is taken.
        if unsafe {
            libc::getsockopt(
                descriptor,
                libc::SOL_SOCKET,
                libc::SO_TYPE,
                (&mut kind as *mut libc::c_int).cast(),
                &mut length,
            )
        } < 0
            || kind != libc::SOCK_STREAM
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "owner descriptor is not a stream socket",
            ));
        }
        // SAFETY: fcntl acts only on the validated inherited descriptor.
        let flags = unsafe { libc::fcntl(descriptor, libc::F_GETFD) };
        if flags < 0
            || unsafe { libc::fcntl(descriptor, libc::F_SETFD, flags | libc::FD_CLOEXEC) } < 0
        {
            return Err(io::Error::last_os_error());
        }
        if WATCH_OPEN
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "one owner watch is already active",
            ));
        }
        // SAFETY: guarded launch reserved this descriptor for this receiver.
        // This is the only owner; downstream execs do not inherit it.
        let channel = unsafe { UnixStream::from_raw_fd(descriptor) };
        let cancelled = std::sync::Arc::new(AtomicBool::new(false));
        let mut stream = match channel.try_clone() {
            Ok(stream) => stream,
            Err(source) => {
                watch_closed();
                return Err(source);
            }
        };
        let (woken, wake) = match UnixStream::pair() {
            Ok(pair) => pair,
            Err(source) => {
                watch_closed();
                return Err(source);
            }
        };
        let stopping = cancelled.clone();
        let reader = match std::thread::Builder::new()
            .name("owned-child-watch".into())
            .spawn(move || {
                let mut byte = [0u8; 1];
                loop {
                    let mut polls = [
                        libc::pollfd {
                            fd: stream.as_raw_fd(),
                            events: libc::POLLIN,
                            revents: 0,
                        },
                        libc::pollfd {
                            fd: woken.as_raw_fd(),
                            events: libc::POLLIN,
                            revents: 0,
                        },
                    ];
                    #[cfg(test)]
                    POLLING.fetch_add(1, Ordering::SeqCst);
                    // SAFETY: `polls` is a live local array of two entries and
                    // both descriptors stay open for the whole call.
                    let ready = unsafe { libc::poll(polls.as_mut_ptr(), 2, -1) };
                    // A watch that is closing wins over an owner that is going
                    // away at the same moment.
                    if stopping.load(Ordering::SeqCst) || polls[1].revents != 0 {
                        return;
                    }
                    if ready < 0 && io::Error::last_os_error().kind() == io::ErrorKind::Interrupted
                    {
                        continue;
                    }
                    if ready > 0 {
                        // Readable data is not the owner's end: only end of
                        // stream or a channel failure is.
                        match stream.read(&mut byte) {
                            Ok(count) if count > 0 => continue,
                            Err(source)
                                if matches!(
                                    source.kind(),
                                    io::ErrorKind::Interrupted | io::ErrorKind::WouldBlock
                                ) =>
                            {
                                continue;
                            }
                            _ => {}
                        }
                    }
                    // EOF or a channel failure cannot leave a live unguarded child.
                    if let Err(source) = super::kill_tree(std::process::id()) {
                        crate::diagnostic!(serde_json::json!({"component": "platform", "kind": "process.owner_lost_cleanup_failed", "error": source.to_string()}));
                    }
                    // SAFETY: this process's owner is gone; a failed kill must
                    // still stop this cooperative child rather than continue.
                    unsafe { libc::_exit(125) };
                }
            }) {
            Ok(reader) => reader,
            Err(source) => {
                watch_closed();
                return Err(source);
            }
        };
        let mut watch = OwnerWatch {
            channel,
            cancelled,
            wake: Some(wake),
            reader: Some(reader),
        };
        watch.channel.write_all(b"R")?;
        Ok(watch)
    }

    /// Counts the reader's entries into its poll, so a test knows the reader
    /// is waiting before it closes the watch.
    #[cfg(test)]
    pub(super) static POLLING: std::sync::atomic::AtomicUsize =
        std::sync::atomic::AtomicUsize::new(0);

    pub(super) use std::os::fd::AsRawFd as PipeHandle;

    pub(super) fn nonblocking(pipe: &impl PipeHandle) -> io::Result<()> {
        let descriptor = pipe.as_raw_fd();
        // SAFETY: the descriptor is borrowed and open for the operation.
        let flags = unsafe { libc::fcntl(descriptor, libc::F_GETFL) };
        if flags < 0
            || unsafe { libc::fcntl(descriptor, libc::F_SETFL, flags | libc::O_NONBLOCK) } < 0
        {
            Err(io::Error::last_os_error())
        } else {
            Ok(())
        }
    }

    pub(super) fn read_available<P: Read + PipeHandle>(
        pipe: &mut P,
        bytes: &mut [u8],
    ) -> io::Result<Option<usize>> {
        match pipe.read(bytes) {
            Err(source)
                if matches!(
                    source.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
                ) =>
            {
                Ok(None)
            }
            read => read.map(Some),
        }
    }

    /// Unix has no wait on one child's exit with a limit, and a killed
    /// child's exit is seen by the next `try_wait`, so this only paces it.
    #[allow(clippy::disallowed_methods)] // a production wait, not test code
    pub(super) fn wait_exit(_: &Child, at_most: Duration) -> io::Result<()> {
        std::thread::sleep(at_most);
        Ok(())
    }

    pub(super) fn has_exited(child: &Child) -> io::Result<bool> {
        // SAFETY: a zeroed siginfo_t is valid writable storage. WNOWAIT keeps
        // the leader unreaped so cleanup can still identify its descendants.
        let mut info: libc::siginfo_t = unsafe { std::mem::zeroed() };
        if unsafe {
            libc::waitid(
                libc::P_PID,
                child.id() as libc::id_t,
                &mut info,
                libc::WEXITED | libc::WNOHANG | libc::WNOWAIT,
            )
        } < 0
        {
            return Err(io::Error::last_os_error());
        }
        // macOS also answers for a stopped child, `WEXITED` alone or not, and
        // a stopped child has not ended: only an exit, a kill or a core dump
        // is the end `waitpid` can then reap.
        let ended = matches!(
            info.si_code,
            libc::CLD_EXITED | libc::CLD_KILLED | libc::CLD_DUMPED
        );
        #[cfg(target_os = "macos")]
        return Ok(info.si_pid != 0 && ended);
        #[cfg(target_os = "linux")]
        // SAFETY: waitid initialized siginfo_t above.
        return Ok(unsafe { info.si_pid() } != 0 && ended);
    }

    /// The highest descriptor the fallback marks; one above it stays
    /// inheritable. A table larger than this is not a supervisor's loan of a
    /// pipe or two, and a scan of it would cost the start more than it protects.
    const MARKED_DESCRIPTOR_LIMIT: libc::c_int = 65_536;

    pub(super) fn detach(command: &mut Command) -> io::Result<()> {
        // A child's standard streams are the ones its Command names, and the
        // standard library opens its own descriptors close-on-exec. What the
        // parent was lent by its supervisor is neither, so it is marked here.
        command.process_group(0);
        let mut inherited = Inherited::prepare();
        // SAFETY: after fork the closure calls only `fcntl`, which POSIX lists
        // as async-signal-safe, `getpid`, and bare system-call entries
        // (`syscall`, and `proc_pidinfo`, libproc's wrapper of one): none
        // allocates or takes a lock, and the only memory written is the
        // child's own copy of the listing buffer prepared before the fork.
        unsafe { command.pre_exec(move || inherited.mark()) };
        Ok(())
    }

    /// The descriptor value below which the fallback scan marks: the open-file
    /// limit, or the bound when the limit is indeterminate (`sysconf` answers
    /// -1) or larger than the bound.
    fn fallback_limit() -> libc::c_int {
        // SAFETY: `sysconf` takes an integer and has no memory effects.
        let table = unsafe { libc::sysconf(libc::_SC_OPEN_MAX) };
        if table <= 0 {
            MARKED_DESCRIPTOR_LIMIT
        } else {
            libc::c_int::try_from(table)
                .unwrap_or(MARKED_DESCRIPTOR_LIMIT)
                .min(MARKED_DESCRIPTOR_LIMIT)
        }
    }

    /// Entries the descriptor listing keeps beyond the table's size when it
    /// was prepared, for what other threads open before the fork; a listing
    /// that fills its buffer anyway is not trusted and the scan runs.
    #[cfg(target_os = "macos")]
    const LISTING_SPARE: usize = 64;

    /// What a child marks close-on-exec between its fork and its exec,
    /// prepared before the fork: nothing may be allocated there and
    /// `sysconf` is not on POSIX's list of calls safe there, so the fallback
    /// scan's bound and, on macOS, the buffer the open descriptors are
    /// listed into are made here, and the child only uses them.
    pub(super) struct Inherited {
        limit: libc::c_int,
        #[cfg(target_os = "macos")]
        listing: Vec<libc::proc_fdinfo>,
    }

    impl Inherited {
        pub(super) fn prepare() -> Self {
            #[cfg(target_os = "macos")]
            let listing = {
                // SAFETY: a null buffer asks only for the size the list
                // takes now; nothing is written.
                let needed = unsafe {
                    libc::proc_pidinfo(
                        libc::getpid(),
                        libc::PROC_PIDLISTFDS,
                        0,
                        std::ptr::null_mut(),
                        0,
                    )
                };
                let entries =
                    usize::try_from(needed).unwrap_or(0) / std::mem::size_of::<libc::proc_fdinfo>();
                vec![
                    libc::proc_fdinfo {
                        proc_fd: 0,
                        proc_fdtype: 0,
                    };
                    entries + LISTING_SPARE
                ]
            };
            Self {
                limit: fallback_limit(),
                #[cfg(target_os = "macos")]
                listing,
            }
        }

        /// Marks every descriptor above the standard three close-on-exec, so
        /// the exec that follows drops them. Marking, not closing: the
        /// standard library reports a failed exec to its parent through a
        /// descriptor in this range that must survive until the exec. Linux
        /// marks the range in one call and macOS marks only the descriptors
        /// the child holds, as the kernel lists them: a scan of every number
        /// up to the limit cost a start about 7 ms there (65,536 `fcntl`s),
        /// against microseconds for the list. Either falls back to the scan.
        pub(super) fn mark(&mut self) -> io::Result<()> {
            #[cfg(target_os = "linux")]
            {
                // `close_range` with CLOSE_RANGE_CLOEXEC marks the whole
                // range in one call (Linux 5.11). An older kernel answers
                // ENOSYS or EINVAL.
                const CLOSE_RANGE_CLOEXEC: libc::c_uint = 4;
                // SAFETY: the call takes three integers and has no memory
                // effects.
                let marked = unsafe {
                    libc::syscall(
                        libc::SYS_close_range,
                        3 as libc::c_uint,
                        libc::c_uint::MAX,
                        CLOSE_RANGE_CLOEXEC,
                    )
                };
                if marked == 0 {
                    return Ok(());
                }
            }
            #[cfg(target_os = "macos")]
            if self.mark_listed() {
                return Ok(());
            }
            for descriptor in 3..self.limit {
                mark_close_on_exec(descriptor);
            }
            Ok(())
        }

        /// Marks the descriptors the kernel lists for this process, and says
        /// whether the list was whole.
        #[cfg(target_os = "macos")]
        fn mark_listed(&mut self) -> bool {
            let entry = std::mem::size_of::<libc::proc_fdinfo>();
            let Ok(capacity) = libc::c_int::try_from(self.listing.len() * entry) else {
                return false;
            };
            // SAFETY: `proc_pidinfo` is libproc's wrapper of the bare
            // `proc_info` system call: it writes at most `capacity` bytes into
            // this process's own buffer and takes no lock.
            let written = unsafe {
                libc::proc_pidinfo(
                    libc::getpid(),
                    libc::PROC_PIDLISTFDS,
                    0,
                    self.listing.as_mut_ptr().cast(),
                    capacity,
                )
            };
            // Nothing written is a failure; a full buffer may be cut short.
            if written <= 0 || written >= capacity {
                return false;
            }
            for listed in &self.listing[..written as usize / entry] {
                if listed.proc_fd >= 3 {
                    mark_close_on_exec(listed.proc_fd);
                }
            }
            true
        }
    }

    fn mark_close_on_exec(descriptor: libc::c_int) {
        // SAFETY: `fcntl` on a descriptor number this process may not hold
        // fails with EBADF and does nothing else; the flag is the only thing
        // set.
        unsafe {
            let flags = libc::fcntl(descriptor, libc::F_GETFD);
            if flags >= 0 && flags & libc::FD_CLOEXEC == 0 {
                libc::fcntl(descriptor, libc::F_SETFD, flags | libc::FD_CLOEXEC);
            }
        }
    }

    /// `pid` as the system's own pid type, for every read about a process.
    /// A `pid_t` is signed, so a pid above `i32::MAX` names no process the
    /// system could have started: it is `NotFound`, the answer Linux's
    /// `/proc` and Windows give for it, never a negative pid handed to the
    /// kernel, which reads that as a group or refuses it as invalid input.
    fn system_pid(pid: u32) -> io::Result<libc::pid_t> {
        libc::pid_t::try_from(pid).map_err(|_| {
            io::Error::new(io::ErrorKind::NotFound, format!("no process has pid {pid}"))
        })
    }

    /// Signals `target` (a pid, or a negative group id), where the process
    /// having gone already is an answer, not a failure.
    fn signal(target: libc::pid_t, signal: libc::c_int) -> io::Result<()> {
        // SAFETY: `kill` takes plain integers and has no memory effects.
        if unsafe { libc::kill(target, signal) } == 0 {
            return Ok(());
        }
        let error = io::Error::last_os_error();
        match error.raw_os_error() {
            Some(libc::ESRCH) => Err(io::ErrorKind::NotFound.into()),
            _ => Err(error),
        }
    }

    /// Writes one diagnostic line where this process's standard error goes
    /// without ever blocking ([`diagnostics_of_its_own`]); a line that does
    /// not fit at once is dropped.
    pub(super) fn diagnose(line: &str) {
        if let Ok(diagnostics) = diagnostics_of_its_own() {
            // SAFETY: a plain write of a buffer this function borrows.
            unsafe { libc::write(diagnostics.as_raw_fd(), line.as_ptr().cast(), line.len()) };
        }
    }

    /// How many children a drop could not reap in time the reaper holds.
    const REAPER_CAP: usize = 64;

    /// This process's one thread that reaps the children a drop could not
    /// wait for within its bound, and what it waits for.
    #[derive(Default)]
    struct Reaping {
        state: std::sync::Mutex<ReapingState>,
        more: std::sync::Condvar,
    }

    #[derive(Default)]
    struct ReapingState {
        waiting: Vec<u32>,
        running: bool,
    }

    static REAPING: std::sync::OnceLock<Reaping> = std::sync::OnceLock::new();

    /// Hands this process's child `pid`, which nothing else waits for, to
    /// the reaper, started with the first. The reaper never blocks on one:
    /// it asks each without waiting, every 100 ms while it holds any. Past
    /// [`REAPER_CAP`], or with no thread to run it, the child is refused,
    /// logged, and stays unreaped until this process exits.
    pub(super) fn reap_later(pid: u32) {
        admit(REAPING.get_or_init(Reaping::default), pid, REAPER_CAP);
    }

    fn admit(reaping: &'static Reaping, pid: u32, cap: usize) {
        let mut state = reaping
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if state.waiting.len() >= cap {
            drop(state);
            crate::diagnostic::emit_never_blocking(
                serde_json::json!({"component": "platform", "kind": "process.tied_reaper_full", "pid": pid, "cap": cap}),
            );
            return;
        }
        if !state.running {
            let started = std::thread::Builder::new()
                .name("hide-tied-reaper".to_owned())
                .spawn(move || reap_waiting(reaping));
            if let Err(error) = started {
                drop(state);
                crate::diagnostic::emit_never_blocking(
                    serde_json::json!({"component": "platform", "kind": "process.tied_reaper_unstarted", "pid": pid, "error": error.to_string()}),
                );
                return;
            }
            state.running = true;
        }
        state.waiting.push(pid);
        drop(state);
        reaping.more.notify_one();
        crate::diagnostic::emit_never_blocking(
            serde_json::json!({"component": "platform", "kind": "process.tied_child_left_to_reaper", "pid": pid}),
        );
    }

    fn reap_waiting(reaping: &'static Reaping) {
        let mut state = reaping
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        loop {
            state.waiting.retain(|pid| {
                let mut raw = 0;
                // SAFETY: asks, without waiting, about this process's own child.
                match unsafe { libc::waitpid(*pid as libc::pid_t, &mut raw, libc::WNOHANG) } {
                    0 => true,
                    reaped if reaped > 0 => false,
                    _ => io::Error::last_os_error().kind() == io::ErrorKind::Interrupted,
                }
            });
            state = if state.waiting.is_empty() {
                reaping
                    .more
                    .wait(state)
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
            } else {
                reaping
                    .more
                    .wait_timeout(state, Duration::from_millis(100))
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .0
            };
        }
    }

    /// The owner stops owning the child, which runs on: a tied child's
    /// supervisor waits for it and ends nothing.
    pub(super) fn release(tie: &mut Tie) {
        if let Some(mut supervisor) = tie.supervisor.take() {
            let _ = std::io::Write::write_all(&mut supervisor.watch, b"release\n");
        }
    }

    pub(super) fn kill_tree_of(child: &mut Child, tie: &mut Tie, reaped: bool) -> io::Result<bool> {
        let leader = child.id();
        // A tied child's supervisor ends its own tree and says how that
        // went; nothing of the tree is left for this process to signal.
        if let Some(supervisor) = tie.supervisor.as_mut() {
            if supervisor.report.is_none() && !reaped {
                // A supervisor that has exited already said its report.
                let _ = std::io::Write::write_all(&mut supervisor.watch, b"end\n");
                let report = supervisor.report(super::TIED_END_LIMIT + TIED_REPORT_SLACK);
                if matches!(report, super::Ending::Unconfirmed { left: None }) {
                    // It said nothing in time: ending the supervisor is all
                    // that is left, and what it held is unconfirmed, which
                    // the error says.
                    let _ = signal(-(leader as libc::pid_t), libc::SIGKILL);
                }
            }
            return supervisor.report(TIED_REPORT_SLACK).result();
        }
        // Members that left the group (a `setsid` helper) are reached only by
        // walking the table, and each is pinned before the first signal:
        // ending a parent hands its children to init, out of the walk's
        // reach. A reaped child's id may be another process's, so nothing is
        // walked for it.
        let members: Vec<Member> = if reaped {
            Vec::new()
        } else {
            descendants(leader)
                .unwrap_or_default()
                .into_iter()
                .filter_map(|pid| Member::pin(pid, leader))
                .collect()
        };
        // The group is the child's own, so this reaches only what the child
        // started, even once the child has exited (an unreaped leader, or any
        // living member, keeps the group id from being reused).
        let mut ended = match signal(-(leader as libc::pid_t), libc::SIGKILL) {
            Ok(()) => true,
            // The group is this account's own, so a refusal means only
            // zombies are left in it, which macOS reports as `EPERM`.
            Err(error) if error.raw_os_error() == Some(libc::EPERM) => false,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                // No group left: the child is gone or never led one.
                if child.try_wait()?.is_some() {
                    false
                } else {
                    child.kill()?;
                    true
                }
            }
            Err(error) => return Err(error),
        };
        for member in &members {
            ended |= member.kill();
        }
        Ok(ended)
    }

    /// Whether nothing is left running in the child's group, by the answer
    /// `is_alive` gives each member: a zombie has ended, a process still on
    /// its way out has not, so no member can write any more once this holds.
    /// Signal 0 to the group cannot say it: macOS refuses it with `EPERM`
    /// both when only zombies are left and while a killed member is still
    /// exiting. A member that left the group was signalled by `kill_tree_of`
    /// but is not waited for here, since only its pid would name it. A tied
    /// child's tree has ended once its supervisor confirmed it.
    ///
    /// Asked only after the group was signalled to end, and only while the
    /// leader is unreaped: its id, which is the group's, cannot be another
    /// process's then, so the members this counts and a signal it sends are
    /// this group's alone; the caller reaps the leader once this holds. A
    /// member still running may have been started while the first signal
    /// was sent, by a parent it had not yet stopped: macOS does not hold such
    /// a start back, and the started process kept running
    /// (`a_capture_returns_after_every_process_its_tree_ran_has_let_go_of_its_files`).
    /// The group is signalled again each time one is found; a member that is
    /// only on its way out is signalled for nothing.
    pub(super) fn tree_ended(child: &Child, tie: &mut Tie) -> io::Result<bool> {
        if let Some(supervisor) = &tie.supervisor {
            return Ok(matches!(
                supervisor.report,
                Some(super::Ending::Confirmed { .. })
            ));
        }
        let group = child.id();
        if !group_members(group)?.into_iter().any(is_alive) {
            return Ok(true);
        }
        match signal(-(group as libc::pid_t), libc::SIGKILL) {
            // Only zombies were left by now (`EPERM` on macOS), or nothing.
            Err(error)
                if error.raw_os_error() == Some(libc::EPERM)
                    || error.kind() == io::ErrorKind::NotFound => {}
            result => result?,
        }
        Ok(false)
    }

    /// The processes whose group is `group`, zombies included.
    #[cfg(target_os = "macos")]
    pub(super) fn group_members(group: u32) -> io::Result<Vec<u32>> {
        // A group id is its leader's pid: one the system cannot hold leads
        // no group, as Linux finds no member of it.
        let Ok(group) = system_pid(group) else {
            return Ok(Vec::new());
        };
        // `proc_listpgrppids` counts pids, as `proc_listchildpids` does (see
        // `Walk::children_of`).
        // SAFETY: the first call asks for the size with a null buffer; the
        // second writes at most `capacity` ints into a buffer we own.
        unsafe {
            let needed = libc::proc_listpgrppids(group, std::ptr::null_mut(), 0);
            if needed < 0 {
                return Err(io::Error::last_os_error());
            }
            // Slack for members that appear between the two calls.
            let capacity = needed as usize + 16;
            let mut buffer = vec![0i32; capacity];
            let byte_len = (capacity * std::mem::size_of::<i32>()) as libc::c_int;
            let written = libc::proc_listpgrppids(group, buffer.as_mut_ptr().cast(), byte_len);
            if written < 0 {
                return Err(io::Error::last_os_error());
            }
            buffer.truncate((written as usize).min(capacity));
            Ok(buffer
                .into_iter()
                .filter(|member| *member > 0)
                .map(|member| member as u32)
                .collect())
        }
    }

    /// The processes whose group is `group`, zombies included.
    #[cfg(target_os = "linux")]
    pub(super) fn group_members(group: u32) -> io::Result<Vec<u32>> {
        let mut members = Vec::new();
        for entry in std::fs::read_dir("/proc")? {
            let Ok(entry) = entry else { continue };
            let Some(pid) = entry
                .file_name()
                .to_str()
                .and_then(|name| name.parse::<u32>().ok())
            else {
                continue;
            };
            // A process that exits during the pass is simply not listed.
            if linux::fields(pid)
                .and_then(|fields| linux::field::<u32>(&fields, 2))
                .is_ok_and(|member_of| member_of == group)
            {
                members.push(pid);
            }
        }
        Ok(members)
    }

    pub(super) fn kill_tree(pid: u32) -> io::Result<()> {
        // Read the tree before the first kill: ending a parent hands its
        // children to init, out of the walk's reach.
        let members = descendants(pid).unwrap_or_default();
        let mut first_error = None;
        let mut end = |target: u32| match signal(target as libc::pid_t, libc::SIGKILL) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => {
                first_error.get_or_insert(error);
            }
        };
        // The pid last: when it is this process's own, nothing after it runs.
        for member in members {
            end(member);
        }
        // Signal descendants before the group: when pid is this process,
        // killing its group first would prevent it from ending helpers that
        // left that group. The group also reaches reparented members.
        let _ = signal(-(pid as libc::pid_t), libc::SIGKILL);
        end(pid);
        first_error.map_or(Ok(()), Err)
    }

    pub(super) fn terminate(pid: u32) -> io::Result<()> {
        signal(pid as libc::pid_t, libc::SIGTERM)
    }

    pub(super) fn terminate_group(leader: u32) -> io::Result<super::GroupEnd> {
        match signal(-(leader as libc::pid_t), libc::SIGTERM) {
            Ok(()) => Ok(super::GroupEnd::Ended { left: Vec::new() }),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(super::GroupEnd::Gone),
            #[cfg(target_os = "macos")]
            Err(error) if error.raw_os_error() == Some(libc::EPERM) && mac::all_exiting(leader) => {
                Ok(super::GroupEnd::Gone)
            }
            Err(error) => Err(error),
        }
    }

    pub(super) fn is_alive(pid: u32) -> bool {
        let Ok(raw) = system_pid(pid) else {
            return false;
        };
        // SAFETY: signal 0 only checks that the process exists and may be
        // signalled.
        let exists = unsafe { libc::kill(raw, 0) } == 0
            // `EPERM` is a process of another account: it exists.
            || io::Error::last_os_error().raw_os_error() == Some(libc::EPERM);
        // A zombie still answers signal 0, but it has ended.
        exists && !is_zombie(pid)
    }

    /// Whether the system lists `pid` as ended and waiting to be reaped, or
    /// no longer lists it. `proc_pidinfo` has no answer for such a process
    /// (its task is gone), so the state is read from the process table, as
    /// `ps` reads it.
    #[cfg(target_os = "macos")]
    fn is_zombie(pid: u32) -> bool {
        match mac::listed(pid) {
            // A process reaped between the caller's signal 0 and this read
            // is no longer listed, and has ended too.
            Ok(None) => true,
            Ok(Some(listed)) => listed.ended(),
            Err(_) => false,
        }
    }

    /// Whether the system lists `pid` as ended and waiting to be reaped
    /// (`Z`), or in the instant before its entry goes (`X`), or no longer
    /// lists it: a process reaped between the caller's signal 0 and this
    /// read has ended too. A process whose first thread has ended is listed
    /// `Z` while its other threads are still on their way out, so it has
    /// ended only once that thread is the last one it lists.
    #[cfg(target_os = "linux")]
    fn is_zombie(pid: u32) -> bool {
        match linux::fields(pid) {
            Ok(fields) => {
                matches!(fields.first().map(String::as_str), Some("Z" | "X"))
                    && std::fs::read_dir(format!("/proc/{pid}/task"))
                        .map_or(true, |tasks| tasks.count() <= 1)
            }
            Err(error) => {
                error.kind() == io::ErrorKind::NotFound || error.raw_os_error() == Some(libc::ESRCH)
            }
        }
    }

    #[cfg(target_os = "macos")]
    mod mac {
        use super::*;

        /// The head of `struct extern_proc` (`sys/proc.h`) through `p_stat`:
        /// libc declares no `kinfo_proc` for Apple targets. `p_un` is a
        /// union whose `p_starttime` (a `timeval`) is what a listed process
        /// keeps of its start.
        #[repr(C)]
        struct Head {
            p_un: [usize; 2],
            p_vmspace: usize,
            p_sigacts: usize,
            p_flag: libc::c_int,
            pub(in super::super) p_stat: libc::c_char,
        }

        pub(in super::super) struct Listed {
            head: Head,
            pub(in super::super) uids: [u32; 3],
            /// `kp_eproc.e_ppid`: the process that started it, which the
            /// table names for any account's process, as `ps` lists it.
            pub(in super::super) parent: u32,
        }

        impl Listed {
            /// When the process started, in microseconds, as
            /// `proc_pidinfo`'s `pbi_start_tvsec` and `pbi_start_tvusec`
            /// say it: both are the kernel's `p_start`.
            pub(in super::super) fn started(&self) -> u64 {
                let seconds = self.head.p_un[0] as u64;
                // `tv_usec` is a 32-bit `suseconds_t` at the start of the
                // second word.
                let micros = u64::from(self.head.p_un[1] as u32);
                seconds * 1_000_000 + micros
            }

            pub(in super::super) fn ended(&self) -> bool {
                self.head.p_stat as u32 == libc::SZOMB
            }

            /// Whether its exit has begun, which stays so once it has ended.
            fn exiting(&self) -> bool {
                /// "Working on exiting" (`sys/proc.h`), what `ps` shows as
                /// `E`: libc does not declare it.
                const P_WEXIT: libc::c_int = 0x2000;
                self.head.p_flag & P_WEXIT != 0
            }
        }

        /// Whether every process of `group` has begun its exit. macOS signals
        /// no such process, and answers `EPERM` for a group that holds no
        /// other, the same as for one whose processes this account may not
        /// signal. A group that cannot be read is not said to be exiting.
        pub(in super::super) fn all_exiting(group: u32) -> bool {
            group_members(group).is_ok_and(|members| {
                members.into_iter().all(|pid| {
                    // One no longer listed has been reaped since.
                    listed(pid).is_ok_and(|listed| listed.is_none_or(|listed| listed.exiting()))
                })
            })
        }

        /// `pid`'s entry in the process table, which lists a process from
        /// its start until it is reaped, through its end: `proc_pidinfo`
        /// stops answering once its task is gone, while the process is still
        /// on its way out and holds what it held (with-hide/hide-private#585).
        /// `None` when the table no longer lists it.
        pub(in super::super) fn listed(pid: u32) -> io::Result<Option<Listed>> {
            // `sizeof(struct kinfo_proc)` on 64-bit macOS.
            const KINFO_PROC: usize = 648;
            let pid = system_pid(pid)?;
            let mut name = [libc::CTL_KERN, libc::KERN_PROC, libc::KERN_PROC_PID, pid];
            let mut buffer = [0u64; KINFO_PROC / 8];
            let mut size = KINFO_PROC;
            // SAFETY: the name is four ints, and the buffer is valid and
            // aligned for `size` bytes and read only after `sysctl` fills all
            // of them.
            let read = unsafe {
                libc::sysctl(
                    name.as_mut_ptr(),
                    name.len() as libc::c_uint,
                    buffer.as_mut_ptr().cast(),
                    &mut size,
                    std::ptr::null_mut(),
                    0,
                )
            };
            if read != 0 {
                return Err(io::Error::last_os_error());
            }
            if size == 0 {
                return Ok(None);
            }
            if size != KINFO_PROC {
                return Err(io::Error::other(format!(
                    "the process table answered {size} bytes for process {pid}, not a kinfo_proc's {KINFO_PROC}"
                )));
            }
            // SAFETY: the buffer holds a whole `kinfo_proc`, which starts
            // with the `extern_proc` this head is a prefix of, and is aligned
            // for its words.
            let head = unsafe { buffer.as_ptr().cast::<Head>().read() };
            // sys/sysctl.h's 64-bit kinfo_proc, as for KINFO_PROC above
            // (each its `offsetof`): kp_eproc.e_pcred.p_ruid at 392,
            // e_pcred.p_svuid at 396, e_ucred.cr_uid at 420 and
            // kp_eproc.e_ppid at 560. Unlike proc_pidinfo, which refuses a root
            // process to another account, this public process table names
            // another account's sshd, and the parent of the setuid root
            // `login` Terminal starts every shell under, without access to
            // its task or image.
            let word = |offset: usize| {
                let word = buffer[offset / 8].to_ne_bytes();
                let at = offset % 8;
                u32::from_ne_bytes(word[at..at + 4].try_into().expect("one 32-bit field"))
            };
            Ok(Some(Listed {
                head,
                uids: [word(392), word(420), word(396)],
                parent: word(560),
            }))
        }

        pub(in super::super) fn error_for_missing_info() -> io::Error {
            let error = io::Error::last_os_error();
            match error.raw_os_error() {
                Some(libc::ESRCH) | Some(0) | None => io::ErrorKind::NotFound.into(),
                Some(libc::EPERM) | Some(libc::EACCES) => io::ErrorKind::PermissionDenied.into(),
                _ => error,
            }
        }

        /// How many of a process's regions are read looking for its program,
        /// which is mapped at the bottom of its address space.
        pub(in super::super) const REGION_LIMIT: usize = 1024;

        /// `PROC_PIDREGIONPATHINFO` and the two structures it fills, from
        /// `<sys/proc_info.h>`; libc declares neither.
        const PROC_PIDREGIONPATHINFO: libc::c_int = 8;

        #[repr(C)]
        pub(in super::super) struct RegionInfo {
            pri_protection: u32,
            pri_max_protection: u32,
            pri_inheritance: u32,
            pri_flags: u32,
            pri_offset: u64,
            pri_behavior: u32,
            pri_user_wired_count: u32,
            pri_user_tag: u32,
            pri_pages_resident: u32,
            pri_pages_shared_now_private: u32,
            pri_pages_swapped_out: u32,
            pri_pages_dirtied: u32,
            pri_ref_count: u32,
            pri_shadow_depth: u32,
            pri_share_mode: u32,
            pri_private_pages_resident: u32,
            pri_shared_pages_resident: u32,
            pri_obj_id: u32,
            pri_depth: u32,
            pub(in super::super) pri_address: u64,
            pub(in super::super) pri_size: u64,
        }

        #[repr(C)]
        pub(in super::super) struct RegionWithPath {
            pub(in super::super) prp_prinfo: RegionInfo,
            pub(in super::super) prp_vip: libc::vnode_info_path,
        }

        // The sizes the macOS 15 SDK's `sizeof` gives.
        const _: () = assert!(std::mem::size_of::<RegionInfo>() == 96);
        const _: () = assert!(std::mem::size_of::<RegionWithPath>() == 1272);

        /// The region of `pid`'s memory at `address`, or the next one above
        /// it, with the file it maps (an empty path when it maps none).
        pub(in super::super) fn region_at(pid: u32, address: u64) -> io::Result<RegionWithPath> {
            let raw = system_pid(pid)?;
            // SAFETY: an all-zero region structure is a valid value.
            let mut region: RegionWithPath = unsafe { std::mem::zeroed() };
            let size = std::mem::size_of::<RegionWithPath>() as libc::c_int;
            // SAFETY: the buffer is valid for `size` bytes and read only after
            // `proc_pidinfo` reports that it filled the whole structure.
            let written = unsafe {
                libc::proc_pidinfo(
                    raw,
                    PROC_PIDREGIONPATHINFO,
                    address,
                    (&mut region as *mut RegionWithPath).cast(),
                    size,
                )
            };
            if written == size {
                Ok(region)
            } else {
                Err(error_for_missing_info())
            }
        }

        pub(in super::super) fn bsd_info(pid: u32) -> io::Result<libc::proc_bsdinfo> {
            let raw = system_pid(pid)?;
            // SAFETY: an all-zero `proc_bsdinfo` is a valid value.
            let mut info: libc::proc_bsdinfo = unsafe { std::mem::zeroed() };
            let size = std::mem::size_of::<libc::proc_bsdinfo>() as libc::c_int;
            // SAFETY: the buffer is valid for `size` bytes and read only after
            // `proc_pidinfo` reports that it filled the whole structure.
            let written = unsafe {
                libc::proc_pidinfo(
                    raw,
                    libc::PROC_PIDTBSDINFO,
                    0,
                    (&mut info as *mut libc::proc_bsdinfo).cast(),
                    size,
                )
            };
            if written == size {
                Ok(info)
            } else {
                Err(error_for_missing_info())
            }
        }

        unsafe extern "C" {
            /// `devname_r(3)`: the reentrant `devname`, since node calls run
            /// on several threads at once.
            fn devname_r(
                dev: libc::dev_t,
                kind: libc::mode_t,
                buf: *mut libc::c_char,
                len: libc::c_int,
            ) -> *mut libc::c_char;
        }

        /// The name under `/dev` of the character device `device`.
        pub(in super::super) fn device_name(device: u32) -> io::Result<String> {
            let mut buffer = [0 as libc::c_char; 128];
            // SAFETY: the buffer is valid for `len` bytes, and the answer is
            // read only as a terminated string inside it.
            let named = unsafe {
                devname_r(
                    device as libc::dev_t,
                    libc::S_IFCHR,
                    buffer.as_mut_ptr(),
                    buffer.len() as libc::c_int,
                )
            };
            if named.is_null() {
                return Err(io::Error::new(
                    io::ErrorKind::NotFound,
                    "the terminal device has no name",
                ));
            }
            // SAFETY: `devname_r` answered a terminated string.
            let name = unsafe { std::ffi::CStr::from_ptr(named) };
            name.to_str()
                .map(str::to_owned)
                .map_err(|_| io::Error::other("the terminal device's name is not UTF-8"))
        }
    }

    #[cfg(target_os = "macos")]
    pub(super) fn parent_of(pid: u32) -> io::Result<u32> {
        mac::listed(pid)?
            .map(|listed| listed.parent)
            .ok_or_else(|| io::ErrorKind::NotFound.into())
    }

    #[cfg(target_os = "macos")]
    pub(super) fn same_account(pid: u32) -> io::Result<bool> {
        let info = mac::listed(pid)?.ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))?;
        // SAFETY: getuid takes no arguments and cannot fail.
        let ours = unsafe { libc::getuid() };
        Ok(info.uids.contains(&ours))
    }

    /// `MAX_INPUT` in `<sys/syslimits.h>`: the tty driver drops each byte
    /// that would make the unread input reach it (`ttyinput`), so a typed
    /// line keeps its first 1,023 bytes and loses the rest and its Enter.
    #[cfg(target_os = "macos")]
    const LINE_LIMIT: usize = 1024;

    /// Linux's `N_TTY_BUF_SIZE`: canonical input holds at most 4,095 bytes
    /// of a line and the room left for its newline. `_PC_MAX_INPUT` answers
    /// 255 there, which is not the limit the line discipline enforces.
    #[cfg(target_os = "linux")]
    const LINE_LIMIT: usize = 4096;

    /// Opens the terminal at `path` for its attributes only: it does not
    /// become this process's controlling terminal, the open does not wait,
    /// and anything but the character device `matches` names is refused.
    fn open_terminal(
        path: &std::path::Path,
        matches: impl Fn(u64) -> bool,
    ) -> io::Result<std::fs::File> {
        use std::os::unix::fs::{FileTypeExt, MetadataExt, OpenOptionsExt};
        let file = std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOCTTY | libc::O_NONBLOCK)
            .open(path)?;
        let metadata = file.metadata()?;
        if !metadata.file_type().is_char_device() || !matches(metadata.rdev()) {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                format!("{} is not the process's terminal", path.display()),
            ));
        }
        Ok(file)
    }

    fn input_of(terminal: &std::fs::File) -> io::Result<super::LineInput> {
        input_of_descriptor(terminal.as_raw_fd())
    }

    /// The input mode of the terminal open on `descriptor`, which the caller
    /// keeps open for the call.
    pub(super) fn input_of_descriptor(
        descriptor: std::os::fd::RawFd,
    ) -> io::Result<super::LineInput> {
        // SAFETY: an all-zero `termios` is a valid value for the call to fill.
        let mut attributes: libc::termios = unsafe { std::mem::zeroed() };
        // SAFETY: the caller keeps the descriptor open for the call and the
        // structure is valid for writes.
        if unsafe { libc::tcgetattr(descriptor, &mut attributes) } != 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(if attributes.c_lflag & libc::ICANON != 0 {
            super::LineInput::Lines { limit: LINE_LIMIT }
        } else {
            super::LineInput::Keys
        })
    }

    #[cfg(target_os = "macos")]
    pub(super) fn line_input(pid: u32) -> io::Result<super::LineInput> {
        // `e_tdev` is the controlling terminal's device, `NODEV` (all bits
        // set) for a process that has none.
        let device = mac::bsd_info(pid)?.e_tdev;
        if device == u32::MAX {
            return Err(no_terminal(pid));
        }
        let name = mac::device_name(device)?;
        let terminal = open_terminal(&std::path::Path::new("/dev").join(name), |rdev| {
            rdev as u32 == device
        })?;
        input_of(&terminal)
    }

    #[cfg(target_os = "linux")]
    pub(super) fn line_input(pid: u32) -> io::Result<super::LineInput> {
        // `tty_nr`, the controlling terminal's device in the kernel's
        // encoding: the minor's low byte, the major, then its high bits.
        let (major, minor) = linux::terminal(pid)?.ok_or_else(|| no_terminal(pid))?;
        let device = libc::makedev(major, minor);
        // The kernel names the terminal nowhere else, so it is found where
        // the process holds it: bash, zsh and fish on their standard streams,
        // csh and tcsh on a descriptor they moved it to, those closed. Each
        // one is looked at by name first, since opening one that is not the
        // terminal (a pipe, another device) could be felt at its other end.
        use std::os::unix::fs::{FileTypeExt, MetadataExt};
        for held in std::fs::read_dir(format!("/proc/{pid}/fd"))? {
            let path = held?.path();
            let is_terminal = std::fs::metadata(&path)
                .is_ok_and(|held| held.file_type().is_char_device() && held.rdev() == device);
            if is_terminal && let Ok(terminal) = open_terminal(&path, |rdev| rdev == device) {
                return input_of(&terminal);
            }
        }
        Err(io::Error::new(
            io::ErrorKind::NotFound,
            format!("process {pid} holds its terminal on no descriptor"),
        ))
    }

    #[cfg(target_os = "macos")]
    pub(super) fn start_time(pid: u32) -> io::Result<u64> {
        mac::listed(pid)?
            .map(|listed| listed.started())
            .ok_or_else(|| io::ErrorKind::NotFound.into())
    }

    #[cfg(target_os = "macos")]
    pub(super) fn clock_start(pid: u32) -> io::Result<std::time::SystemTime> {
        let info = mac::bsd_info(pid)?;
        Ok(std::time::UNIX_EPOCH
            + Duration::from_secs(info.pbi_start_tvsec)
            + Duration::from_micros(info.pbi_start_tvusec))
    }

    #[cfg(target_os = "macos")]
    pub(super) fn controlling_terminal(pid: u32) -> io::Result<PathBuf> {
        let device = mac::bsd_info(pid)?.e_tdev;
        if device == u32::MAX {
            return Err(no_terminal(pid));
        }
        Ok(std::path::Path::new("/dev").join(mac::device_name(device)?))
    }

    #[cfg(target_os = "macos")]
    pub(super) fn front_of(shell: u32) -> io::Result<u32> {
        let info = mac::bsd_info(shell)?;
        if info.e_tdev == u32::MAX || info.e_tpgid == 0 || info.e_tpgid == u32::MAX {
            return Err(no_terminal(shell));
        }
        Ok(info.e_tpgid)
    }

    fn no_terminal(pid: u32) -> io::Error {
        io::Error::new(
            io::ErrorKind::NotFound,
            format!("process {pid} controls no terminal"),
        )
    }

    #[cfg(target_os = "macos")]
    pub(super) fn name_of(pid: u32) -> io::Result<String> {
        let info = mac::bsd_info(pid)?;
        // `pbi_name` keeps twice as much of the name as `pbi_comm`, and is
        // empty for a process that never set it.
        let name = if info.pbi_name[0] != 0 {
            &info.pbi_name[..]
        } else {
            &info.pbi_comm[..]
        };
        let bytes: Vec<u8> = name
            .iter()
            .map(|&byte| byte as u8)
            .take_while(|&byte| byte != 0)
            .collect();
        if bytes.is_empty() {
            return Err(io::Error::other("the process lists no name"));
        }
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    }

    #[cfg(target_os = "macos")]
    pub(super) fn argv_of(pid: u32) -> io::Result<Vec<String>> {
        let target = system_pid(pid)?;
        let mut name = [libc::CTL_KERN, libc::KERN_ARGMAX];
        let mut most: libc::c_int = 0;
        let mut size = std::mem::size_of::<libc::c_int>();
        // SAFETY: the name is two ints and the buffer is one int, read only
        // after `sysctl` succeeds.
        let read = unsafe {
            libc::sysctl(
                name.as_mut_ptr(),
                name.len() as libc::c_uint,
                (&mut most as *mut libc::c_int).cast(),
                &mut size,
                std::ptr::null_mut(),
                0,
            )
        };
        if read != 0 || most <= 0 {
            return Err(io::Error::last_os_error());
        }
        let mut buffer = vec![0u8; most as usize];
        let mut size = buffer.len();
        let mut name = [libc::CTL_KERN, libc::KERN_PROCARGS2, target];
        // SAFETY: the name is three ints and the buffer is valid for `size`
        // bytes, of which `sysctl` says how many it filled.
        let read = unsafe {
            libc::sysctl(
                name.as_mut_ptr(),
                name.len() as libc::c_uint,
                buffer.as_mut_ptr().cast(),
                &mut size,
                std::ptr::null_mut(),
                0,
            )
        };
        if read != 0 {
            let error = io::Error::last_os_error();
            // The kernel answers EINVAL both for a process that is gone and
            // for one it will not describe; the process table tells them
            // apart.
            return Err(match error.raw_os_error() {
                Some(libc::ESRCH) => io::ErrorKind::NotFound.into(),
                Some(libc::EINVAL) | Some(libc::EPERM) => match mac::bsd_info(pid) {
                    Ok(_) => io::ErrorKind::PermissionDenied.into(),
                    Err(missing) => missing,
                },
                _ => error,
            });
        }
        buffer.truncate(size);
        // The layout `KERN_PROCARGS2` fills: the argument count, the path
        // the program was executed by, NUL padding, then the arguments one
        // NUL-terminated string each, then the environment.
        let count = buffer
            .get(..4)
            .map(|bytes| i32::from_ne_bytes(bytes.try_into().unwrap()))
            .filter(|count| *count >= 0)
            .ok_or_else(|| io::Error::other("the kernel's arguments carry no count"))?;
        let rest = &buffer[4..];
        let path_end = rest
            .iter()
            .position(|&byte| byte == 0)
            .unwrap_or(rest.len());
        let mut strings = rest[path_end..]
            .split(|&byte| byte == 0)
            .skip_while(|part| part.is_empty());
        Ok((0..count)
            .map_while(|_| strings.next())
            .map(|part| String::from_utf8_lossy(part).into_owned())
            .collect())
    }

    #[cfg(target_os = "macos")]
    pub(super) fn cwd_of(pid: u32) -> io::Result<PathBuf> {
        use std::os::unix::ffi::OsStringExt;

        let raw = system_pid(pid)?;
        // SAFETY: an all-zero `proc_vnodepathinfo` is a valid value.
        let mut info: libc::proc_vnodepathinfo = unsafe { std::mem::zeroed() };
        let size = std::mem::size_of::<libc::proc_vnodepathinfo>() as libc::c_int;
        // SAFETY: the buffer is valid for `size` bytes and read only after
        // `proc_pidinfo` reports that it filled the whole structure.
        let written = unsafe {
            libc::proc_pidinfo(
                raw,
                libc::PROC_PIDVNODEPATHINFO,
                0,
                (&mut info as *mut libc::proc_vnodepathinfo).cast(),
                size,
            )
        };
        if written != size {
            return Err(mac::error_for_missing_info());
        }
        // libc declares the MAXPATHLEN buffer as 32 rows of 32 for old
        // compilers; the path is the NUL-terminated prefix of the flattened
        // bytes.
        let bytes: Vec<u8> = info
            .pvi_cdir
            .vip_path
            .iter()
            .flatten()
            .map(|&byte| byte as u8)
            .take_while(|&byte| byte != 0)
            .collect();
        if bytes.is_empty() {
            return Err(io::ErrorKind::NotFound.into());
        }
        Ok(PathBuf::from(std::ffi::OsString::from_vec(bytes)))
    }

    /// The kernel names the program's path but not its file; the program's
    /// own mapping does. Its text is the lowest region that maps the file at
    /// that path, or a file the kernel names there: a region's file is the one
    /// the process mapped, so a file put at the path later is not it. Names
    /// alone do not settle it, since a file with several (hard links) is
    /// named by the one used last, which can change between two reads.
    #[cfg(target_os = "macos")]
    pub(super) fn image_path(pid: u32) -> io::Result<PathBuf> {
        use std::os::unix::ffi::OsStringExt;

        let raw = system_pid(pid)?;
        let mut buffer = vec![0_u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
        // SAFETY: the buffer is valid for the length passed, and only the
        // bytes the call reports are read.
        let length =
            unsafe { libc::proc_pidpath(raw, buffer.as_mut_ptr().cast(), buffer.len() as u32) };
        if length <= 0 {
            return Err(mac::error_for_missing_info());
        }
        buffer.truncate(length as usize);
        Ok(PathBuf::from(std::ffi::OsString::from_vec(buffer)))
    }

    #[cfg(target_os = "macos")]
    pub(super) fn image_of(pid: u32) -> io::Result<super::Image> {
        use std::os::unix::ffi::OsStrExt;

        let path = image_path(pid)?;
        let buffer = path.as_os_str().as_bytes();
        let at_path = crate::fs::identity::file_id(&path).ok();
        let mut address = 0_u64;
        for _ in 0..mac::REGION_LIMIT {
            let region = match mac::region_at(pid, address) {
                // No region is left above the address.
                Err(error) if error.raw_os_error() == Some(libc::EINVAL) => break,
                region => region?,
            };
            let named: Vec<u8> = region
                .prp_vip
                .vip_path
                .iter()
                .flatten()
                .map(|&byte| byte as u8)
                .take_while(|&byte| byte != 0)
                .collect();
            let stat = &region.prp_vip.vip_vi.vi_stat;
            // `st_dev` is a signed `dev_t` that a path's metadata widens
            // with its sign; the region keeps the same bits unsigned.
            let volume = stat.vst_dev as i32 as u64;
            let file = crate::fs::identity::FileId::new(volume, u128::from(stat.vst_ino));
            if named == buffer || at_path == Some(file) {
                return Ok(super::Image { path, file });
            }
            address = region
                .prp_prinfo
                .pri_address
                .checked_add(region.prp_prinfo.pri_size)
                .ok_or_else(|| io::Error::other("the process's regions end without its program"))?;
        }
        Err(io::Error::other(
            "the program's file is not among the process's first regions",
        ))
    }

    #[cfg(target_os = "macos")]
    #[allow(deprecated)] // libc's mach_timebase_info, which the mach2 crate would only repeat
    pub(super) fn cpu_time(pid: u32) -> io::Result<Duration> {
        let raw = system_pid(pid)?;
        // SAFETY: an all-zero `proc_taskinfo` is a valid value.
        let mut info: libc::proc_taskinfo = unsafe { std::mem::zeroed() };
        let size = std::mem::size_of::<libc::proc_taskinfo>() as libc::c_int;
        // SAFETY: `proc_pidinfo` writes at most `size` bytes into a value we
        // own, and reports how many it wrote.
        let written = unsafe {
            libc::proc_pidinfo(
                raw,
                libc::PROC_PIDTASKINFO,
                0,
                (&mut info as *mut libc::proc_taskinfo).cast(),
                size,
            )
        };
        if written != size {
            return Err(mac::error_for_missing_info());
        }
        // The totals are in the machine's absolute time units, which are
        // nanoseconds on Intel and not on Apple silicon.
        let mut timebase = libc::mach_timebase_info { numer: 0, denom: 0 };
        // SAFETY: `timebase` is writable.
        let read = unsafe { libc::mach_timebase_info(&mut timebase) };
        if read != 0 || timebase.denom == 0 {
            return Err(io::Error::other(
                "the machine's time base could not be read",
            ));
        }
        let units = u128::from(info.pti_total_user) + u128::from(info.pti_total_system);
        let nanos = units * u128::from(timebase.numer) / u128::from(timebase.denom);
        Ok(Duration::from_nanos(
            u64::try_from(nanos).unwrap_or(u64::MAX),
        ))
    }

    #[cfg(target_os = "macos")]
    pub(super) fn rss(pid: u32) -> io::Result<u64> {
        let raw = system_pid(pid)?;
        // SAFETY: an all-zero `proc_taskinfo` is a valid value.
        let mut info: libc::proc_taskinfo = unsafe { std::mem::zeroed() };
        let size = std::mem::size_of::<libc::proc_taskinfo>() as libc::c_int;
        // SAFETY: `proc_pidinfo` writes at most `size` bytes into a value we
        // own, and reports how many it wrote.
        let written = unsafe {
            libc::proc_pidinfo(
                raw,
                libc::PROC_PIDTASKINFO,
                0,
                (&mut info as *mut libc::proc_taskinfo).cast(),
                size,
            )
        };
        if written == size {
            Ok(info.pti_resident_size)
        } else {
            Err(mac::error_for_missing_info())
        }
    }

    /// Every pid the kernel lists now. A list that fills its whole buffer
    /// may have been cut short, so it is read again with more room, and
    /// one that keeps outgrowing it is an error rather than a short list.
    #[cfg(target_os = "macos")]
    pub(super) fn all_pids() -> io::Result<Vec<u32>> {
        let mut slack = 64;
        for _ in 0..4 {
            // SAFETY: the first call asks for the count with a null buffer;
            // the second writes at most `capacity` ints into a buffer we
            // own, and returns how many it wrote (`proc_listallpids` counts
            // pids, not bytes, as `proc_listchildpids` does).
            let (mut buffer, written) = unsafe {
                let needed = libc::proc_listallpids(std::ptr::null_mut(), 0);
                if needed <= 0 {
                    return Err(io::Error::last_os_error());
                }
                // Slack for processes that start between the two calls.
                let capacity = needed as usize + slack;
                let mut buffer = vec![0i32; capacity];
                let byte_len = (capacity * std::mem::size_of::<i32>()) as libc::c_int;
                let written = libc::proc_listallpids(buffer.as_mut_ptr().cast(), byte_len);
                if written <= 0 {
                    return Err(io::Error::last_os_error());
                }
                (buffer, written as usize)
            };
            if written >= buffer.len() {
                slack *= 4;
                continue;
            }
            buffer.truncate(written);
            return Ok(buffer
                .into_iter()
                .filter_map(|pid| u32::try_from(pid).ok())
                .filter(|pid| *pid != 0)
                .collect());
        }
        Err(io::Error::other(
            "the process table kept growing past the room given to read it",
        ))
    }

    /// The kernel answers "who are the children of this pid" directly, so a
    /// walk asks for each level and reads no table.
    #[cfg(target_os = "macos")]
    pub(super) struct Walk;

    #[cfg(target_os = "macos")]
    impl Walk {
        pub(super) fn new() -> io::Result<Self> {
            Ok(Self)
        }

        pub(super) fn children_of(&mut self, pid: u32) -> Vec<u32> {
            // `proc_listchildpids` takes its buffer size in bytes but returns
            // a count of pids, both for the null-buffer size query and for
            // the filled buffer (libproc divides by `sizeof(int)` before
            // returning). That differs from `proc_listpids`, which returns
            // bytes. Reading the count as bytes and dividing again made three
            // children measure as zero (2026-09-20).
            let Ok(raw) = system_pid(pid) else {
                return Vec::new();
            };
            // SAFETY: the first call asks for the size with a null buffer;
            // the second writes at most `capacity` ints into a buffer we own.
            // Both are the documented `proc_listchildpids` contract.
            unsafe {
                let needed = libc::proc_listchildpids(raw, std::ptr::null_mut(), 0);
                if needed <= 0 {
                    return Vec::new();
                }
                // Slack for children that appear between the two calls.
                let capacity = needed as usize + 16;
                let mut buffer = vec![0i32; capacity];
                let byte_len = (capacity * std::mem::size_of::<i32>()) as libc::c_int;
                let written = libc::proc_listchildpids(raw, buffer.as_mut_ptr().cast(), byte_len);
                if written <= 0 {
                    return Vec::new();
                }
                buffer.truncate((written as usize).min(capacity));
                buffer
                    .into_iter()
                    .filter(|child| *child > 0)
                    .map(|child| child as u32)
                    .collect()
            }
        }
    }

    #[cfg(target_os = "linux")]
    mod linux {
        use super::*;

        /// The text of `/proc/<pid>/<file>`.
        pub(in super::super) fn read(pid: u32, file: &str) -> io::Result<String> {
            std::fs::read_to_string(format!("/proc/{pid}/{file}")).map_err(|error| {
                // A process that exits during the read answers `ESRCH`, which
                // Rust does not name.
                if error.raw_os_error() == Some(libc::ESRCH) {
                    io::ErrorKind::NotFound.into()
                } else {
                    error
                }
            })
        }

        /// The fields of `/proc/<pid>/stat` after the command name, which may
        /// itself contain spaces and parentheses (hence the last `) `).
        pub(in super::super) fn fields(pid: u32) -> io::Result<Vec<String>> {
            let stat = read(pid, "stat")?;
            let (_, rest) = stat
                .rsplit_once(") ")
                .ok_or_else(|| io::Error::other("unreadable process status"))?;
            Ok(rest.split_whitespace().map(str::to_owned).collect())
        }

        /// The major and minor of the terminal `pid` controls: `tty_nr`, in
        /// the kernel's encoding: the minor's low byte, the major, then its
        /// high bits.
        pub(in super::super) fn terminal(pid: u32) -> io::Result<Option<(u32, u32)>> {
            let encoded = field::<i32>(&fields(pid)?, 4)? as u32;
            Ok((encoded != 0).then_some((
                (encoded >> 8) & 0xfff,
                (encoded & 0xff) | ((encoded >> 12) & 0xfff00),
            )))
        }

        pub(in super::super) fn field<T: std::str::FromStr>(
            fields: &[String],
            index: usize,
        ) -> io::Result<T> {
            fields
                .get(index)
                .and_then(|value| value.parse().ok())
                .ok_or_else(|| io::Error::other("unreadable process status"))
        }
    }

    #[cfg(target_os = "linux")]
    pub(super) fn parent_of(pid: u32) -> io::Result<u32> {
        linux::field(&linux::fields(pid)?, 1)
    }

    #[cfg(target_os = "linux")]
    pub(super) fn start_time(pid: u32) -> io::Result<u64> {
        linux::field(&linux::fields(pid)?, 19)
    }

    #[cfg(target_os = "linux")]
    pub(super) fn clock_start(pid: u32) -> io::Result<std::time::SystemTime> {
        let ticks = linux::field::<u64>(&linux::fields(pid)?, 19)?;
        // SAFETY: a plain call.
        let per_second = unsafe { libc::sysconf(libc::_SC_CLK_TCK) };
        if per_second <= 0 {
            return Err(io::Error::last_os_error());
        }
        // Counted back from now: `btime` in `/proc/stat` is a whole second.
        let up = std::fs::read_to_string("/proc/uptime")?
            .split_whitespace()
            .next()
            .and_then(|value| value.parse::<f64>().ok())
            .ok_or_else(|| io::Error::other("/proc/uptime names no time"))?;
        let ran = (up - ticks as f64 / per_second as f64).max(0.0);
        std::time::SystemTime::now()
            .checked_sub(Duration::from_secs_f64(ran))
            .ok_or_else(|| io::Error::other("the process started before the clock"))
    }

    #[cfg(target_os = "linux")]
    pub(super) fn controlling_terminal(pid: u32) -> io::Result<PathBuf> {
        /// `UNIX98_PTY_SLAVE_MAJOR`: every pseudoterminal's device.
        const PTS_MAJOR: u32 = 136;
        match linux::terminal(pid)? {
            Some((PTS_MAJOR, minor)) => Ok(PathBuf::from(format!("/dev/pts/{minor}"))),
            Some((major, minor)) => Err(io::Error::new(
                io::ErrorKind::Unsupported,
                format!("the terminal {major}:{minor} is no pseudoterminal"),
            )),
            None => Err(no_terminal(pid)),
        }
    }

    #[cfg(target_os = "linux")]
    pub(super) fn front_of(shell: u32) -> io::Result<u32> {
        // `tpgid`, -1 for a process that controls no terminal.
        u32::try_from(linux::field::<i32>(&linux::fields(shell)?, 5)?)
            .ok()
            .filter(|group| *group > 0)
            .ok_or_else(|| no_terminal(shell))
    }

    #[cfg(target_os = "linux")]
    pub(super) fn cpu_time(pid: u32) -> io::Result<Duration> {
        // `utime` and `stime`, in clock ticks.
        let fields = linux::fields(pid)?;
        let ticks = linux::field::<u64>(&fields, 11)? + linux::field::<u64>(&fields, 12)?;
        // SAFETY: a plain call.
        let per_second = unsafe { libc::sysconf(libc::_SC_CLK_TCK) };
        if per_second <= 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(Duration::from_nanos(
            ticks.saturating_mul(1_000_000_000) / per_second as u64,
        ))
    }

    #[cfg(target_os = "linux")]
    pub(super) fn name_of(pid: u32) -> io::Result<String> {
        let name = linux::read(pid, "comm")?;
        Ok(name.strip_suffix('\n').unwrap_or(&name).to_owned())
    }

    #[cfg(target_os = "linux")]
    fn account_uids(status: &str) -> io::Result<[u32; 4]> {
        let line = status
            .lines()
            .find_map(|line| line.strip_prefix("Uid:"))
            .ok_or_else(|| io::Error::other("the process has no UIDs"))?;
        let uids = line
            .split_whitespace()
            .map(|uid| uid.parse::<u32>().map_err(io::Error::other))
            .collect::<io::Result<Vec<_>>>()?;
        uids.try_into()
            .map_err(|_| io::Error::other("the process has incomplete UIDs"))
    }

    #[cfg(target_os = "linux")]
    pub(super) fn same_account(pid: u32) -> io::Result<bool> {
        let uids = account_uids(&linux::read(pid, "status")?)?;
        // SAFETY: getuid takes no arguments and cannot fail.
        Ok(uids.contains(&unsafe { libc::getuid() }))
    }

    #[cfg(target_os = "linux")]
    pub(super) fn argv_of(pid: u32) -> io::Result<Vec<String>> {
        let bytes = std::fs::read(format!("/proc/{pid}/cmdline")).map_err(|error| {
            if error.raw_os_error() == Some(libc::ESRCH) {
                io::ErrorKind::NotFound.into()
            } else {
                error
            }
        })?;
        let bytes = bytes.strip_suffix(&[0]).unwrap_or(&bytes);
        if bytes.is_empty() {
            return Ok(Vec::new());
        }
        Ok(bytes
            .split(|&byte| byte == 0)
            .map(|part| String::from_utf8_lossy(part).into_owned())
            .collect())
    }

    #[cfg(target_os = "linux")]
    pub(super) fn cwd_of(pid: u32) -> io::Result<PathBuf> {
        std::fs::read_link(format!("/proc/{pid}/cwd"))
    }

    #[cfg(target_os = "linux")]
    pub(super) fn image_path(pid: u32) -> io::Result<PathBuf> {
        image_of(pid).map(|image| image.path)
    }

    /// `/proc/<pid>/exe` reads as the file's present path, with ` (deleted)`
    /// after one that was deleted, and following it reaches the file the
    /// process runs either way.
    #[cfg(target_os = "linux")]
    pub(super) fn image_of(pid: u32) -> io::Result<super::Image> {
        use std::os::unix::ffi::OsStrExt;

        let link = PathBuf::from(format!("/proc/{pid}/exe"));
        let named = std::fs::read_link(&link)?;
        let file = crate::fs::identity::file_id(&link)?;
        let deleted = named
            .as_os_str()
            .as_bytes()
            .strip_suffix(b" (deleted)")
            .filter(|_| !named.exists())
            .map(|bytes| PathBuf::from(std::ffi::OsStr::from_bytes(bytes)));
        Ok(super::Image {
            path: deleted.unwrap_or(named),
            file,
        })
    }

    #[cfg(target_os = "linux")]
    pub(super) fn rss(pid: u32) -> io::Result<u64> {
        let pages: u64 = linux::field(&linux::fields(pid)?, 21)?;
        // SAFETY: `sysconf` takes a plain integer and has no memory effects.
        let page = unsafe { libc::sysconf(libc::_SC_PAGESIZE) };
        Ok(pages.saturating_mul(u64::try_from(page).unwrap_or(4096)))
    }

    #[allow(
        clippy::disallowed_methods,
        reason = "stderr is named to be duplicated and measured as the log file it is, never written to"
    )]
    pub(super) fn set_output_aside(log: &Path, aside: &Path, limit: u64) -> io::Result<bool> {
        use crate::fs::identity::{file_id, file_id_of};

        let error_output = crate::fs::duplicate(&io::stderr())?;
        let written = error_output.metadata()?;
        if !written.is_file() || written.len() <= limit {
            return Ok(false);
        }
        let at_log = match file_id(log) {
            Ok(id) => Some(id),
            Err(error) if error.kind() == io::ErrorKind::NotFound => None,
            Err(error) => return Err(error),
        };
        let written_to = file_id_of(&error_output)?;
        let output_too = file_id_of(&io::stdout()).is_ok_and(|id| id == written_to);
        let mut onto = vec![libc::STDERR_FILENO];
        if output_too {
            onto.push(libc::STDOUT_FILENO);
        }
        match at_log {
            Some(id) if id == written_to => {
                std::fs::rename(log, aside)?;
                // A step after the rename that fails puts the file back at
                // `log` with the streams on it, so the next ask finds it as
                // before and tries again.
                onto_fresh(log, &error_output, &onto)
                    .map_err(|error| put_back(aside, log, error))?;
            }
            // A set-aside whose file could not be named back left the
            // streams on `aside` with nothing at `log`; this ask finishes it,
            // so this process never writes on, uncapped, to a file no ask
            // would set aside.
            None if file_id(aside).is_ok_and(|id| id == written_to) => {
                onto_fresh(log, &error_output, &onto)?;
            }
            _ => return Ok(false),
        }
        Ok(true)
    }

    /// Moves the standard streams `onto` from `was` to a new private file at
    /// `log`, or, when a step fails, leaves every one on `was` and no file
    /// at `log`.
    fn onto_fresh(log: &Path, was: &std::fs::File, onto: &[libc::c_int]) -> io::Result<()> {
        use std::os::unix::fs::OpenOptionsExt;

        let fresh = std::fs::OpenOptions::new()
            .append(true)
            .create_new(true)
            .mode(0o600)
            .open(log)?;
        for (moved, descriptor) in onto.iter().enumerate() {
            if let Err(error) = redirect(&fresh, *descriptor) {
                for descriptor in &onto[..moved] {
                    let _ = redirect(was, *descriptor);
                }
                drop(fresh);
                let _ = std::fs::remove_file(log);
                return Err(error);
            }
        }
        Ok(())
    }

    /// `descriptor` (a standard stream) now writes to `file`. `dup2`
    /// replaces it in one step, so a write from another thread goes to one
    /// file or the other.
    fn redirect(file: &std::fs::File, descriptor: libc::c_int) -> io::Result<()> {
        // SAFETY: `file` is open for the call, and `descriptor` is a
        // standard stream this process holds.
        if unsafe { libc::dup2(file.as_raw_fd(), descriptor) } < 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    /// Names the file set aside `log` again after `error`, and answers
    /// `error`, or both when that fails too; the next ask then finds the
    /// streams on `aside` with nothing at `log` and finishes the set-aside.
    fn put_back(aside: &Path, log: &Path, error: io::Error) -> io::Error {
        match std::fs::rename(aside, log) {
            Ok(()) => error,
            Err(back) => io::Error::new(
                error.kind(),
                format!("{error}; the output stays at {} ({back})", aside.display()),
            ),
        }
    }

    pub(super) fn running_file(file: &crate::fs::identity::FileId) -> io::Result<Vec<u32>> {
        Ok(all_pids()?
            .into_iter()
            .filter(|pid| image_of(*pid).is_ok_and(|image| image.file == *file))
            .collect())
    }

    #[cfg(target_os = "linux")]
    pub(super) fn boot_time() -> io::Result<std::time::SystemTime> {
        let stat = std::fs::read_to_string("/proc/stat")?;
        let seconds = stat
            .lines()
            .find_map(|line| line.strip_prefix("btime "))
            .and_then(|value| value.trim().parse::<u64>().ok())
            .ok_or_else(|| io::Error::other("/proc/stat names no boot time"))?;
        Ok(std::time::UNIX_EPOCH + std::time::Duration::from_secs(seconds))
    }

    #[cfg(target_os = "linux")]
    pub(super) fn boot_id() -> io::Result<String> {
        let id = std::fs::read_to_string("/proc/sys/kernel/random/boot_id")?;
        let id = id.trim();
        if id.is_empty() {
            return Err(io::Error::other("the kernel names no boot id"));
        }
        Ok(id.to_owned())
    }

    #[cfg(target_os = "macos")]
    pub(super) fn boot_time() -> io::Result<std::time::SystemTime> {
        let mut booted = libc::timeval {
            tv_sec: 0,
            tv_usec: 0,
        };
        let mut size = std::mem::size_of::<libc::timeval>();
        // SAFETY: the name is a nul-terminated string and `booted` is a
        // `timeval` of `size` bytes, the type the kernel answers this name in.
        if unsafe {
            libc::sysctlbyname(
                c"kern.boottime".as_ptr(),
                (&raw mut booted).cast(),
                &mut size,
                std::ptr::null_mut(),
                0,
            )
        } != 0
        {
            return Err(io::Error::last_os_error());
        }
        let seconds = u64::try_from(booted.tv_sec)
            .map_err(|_| io::Error::other("the kernel names a boot before 1970"))?;
        let micros = u64::try_from(booted.tv_usec).unwrap_or(0);
        Ok(std::time::UNIX_EPOCH
            + std::time::Duration::from_secs(seconds)
            + std::time::Duration::from_micros(micros))
    }

    #[cfg(target_os = "macos")]
    pub(super) fn boot_id() -> io::Result<String> {
        let mut buffer = [0_u8; 64];
        let mut size = buffer.len();
        // SAFETY: the name is a nul-terminated string and the buffer is
        // valid for `size` bytes, of which only the ones reported are read.
        if unsafe {
            libc::sysctlbyname(
                c"kern.bootsessionuuid".as_ptr(),
                buffer.as_mut_ptr().cast(),
                &mut size,
                std::ptr::null_mut(),
                0,
            )
        } != 0
        {
            return Err(io::Error::last_os_error());
        }
        let id: String = buffer[..size.min(buffer.len())]
            .iter()
            .take_while(|byte| **byte != 0)
            .map(|byte| *byte as char)
            .collect();
        if id.is_empty() {
            return Err(io::Error::other("the kernel names no boot session"));
        }
        Ok(id)
    }

    /// Every pid `/proc` lists now.
    #[cfg(target_os = "linux")]
    pub(super) fn all_pids() -> io::Result<Vec<u32>> {
        Ok(std::fs::read_dir("/proc")?
            .filter_map(Result::ok)
            .filter_map(|entry| entry.file_name().to_str()?.parse::<u32>().ok())
            .collect())
    }

    /// `/proc` lists every process once; one pass builds the parent table a
    /// walk then reads from.
    #[cfg(target_os = "linux")]
    pub(super) struct Walk {
        children: std::collections::HashMap<u32, Vec<u32>>,
    }

    #[cfg(target_os = "linux")]
    impl Walk {
        pub(super) fn new() -> io::Result<Self> {
            let mut children: std::collections::HashMap<u32, Vec<u32>> =
                std::collections::HashMap::new();
            for entry in std::fs::read_dir("/proc")? {
                let Ok(entry) = entry else { continue };
                let Some(pid) = entry
                    .file_name()
                    .to_str()
                    .and_then(|name| name.parse::<u32>().ok())
                else {
                    continue;
                };
                // A process that exits during the pass is simply not listed.
                if let Ok(parent) = parent_of(pid) {
                    children.entry(parent).or_default().push(pid);
                }
            }
            Ok(Self { children })
        }

        pub(super) fn children_of(&mut self, pid: u32) -> Vec<u32> {
            self.children.get(&pid).cloned().unwrap_or_default()
        }
    }

    #[cfg(test)]
    mod tests {
        use std::io::Write;

        use super::super::Ending;
        use super::*;

        #[cfg(target_os = "linux")]
        #[test]
        fn a_setuid_intermediate_keeps_its_original_account() {
            let ours = 1000;
            for status in [
                "Uid:\t1000\t0\t0\t0\n",
                "Uid:\t0\t0\t1000\t0\n",
                "Uid:\t0\t1000\t0\t0\n",
                "Uid:\t0\t0\t0\t1000\n",
            ] {
                assert!(account_uids(status).unwrap().contains(&ours));
            }
            assert!(
                !account_uids("Uid:\t0\t0\t0\t0\n").unwrap().contains(&ours),
                "the SSH daemon with none of our UIDs is an account boundary"
            );
            for broken in ["", "Uid: 1000", "Uid: 1000 1000 bad 1000"] {
                assert!(account_uids(broken).is_err());
            }
        }

        const SHORT: Duration = Duration::from_millis(200);

        /// A tie whose supervisor says what a test writes on the stream
        /// this answers.
        fn told() -> (Tie, UnixStream) {
            let (watch, said) = UnixStream::pair().unwrap();
            let supervisor = Supervisor {
                watch,
                heard: Vec::new(),
                report: None,
            };
            let tie = Tie {
                _owner: None,
                supervisor: Some(Box::new(supervisor)),
            };
            (tie, said)
        }

        fn report(tie: &mut Tie) -> Ending {
            tie.supervisor.as_mut().unwrap().report(SHORT)
        }

        /// What this process answered the supervisor, waiting a little.
        fn answer(said: &mut UnixStream) -> Vec<u8> {
            said.set_read_timeout(Some(SHORT)).unwrap();
            let mut answer = [0u8; 16];
            match std::io::Read::read(said, &mut answer) {
                Ok(read) => answer[..read].to_vec(),
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => Vec::new(),
                Err(error) => panic!("{error}"),
            }
        }

        #[test]
        fn a_start_that_goes_quiet_once_the_child_was_let_go_hands_the_child_over() {
            let (mut tie, mut said) = told();
            said.write_all(b"spawned 7\n").unwrap();
            started(&mut tie, SHORT).unwrap();
            assert_eq!(answer(&mut said), b"go\n");
            // What the supervisor says of the start later comes before the
            // end's report.
            said.write_all(b"started 7\nconfirmed 1\n").unwrap();
            assert!(matches!(
                report(&mut tie),
                Ending::Confirmed { ended_any: true }
            ));
        }

        #[test]
        fn a_start_whose_supervisor_ends_once_the_child_was_let_go_hands_the_child_over() {
            let (mut tie, mut said) = told();
            said.write_all(b"spawned 7\n").unwrap();
            let supervisor = std::thread::spawn(move || answer(&mut said));
            started(&mut tie, SHORT).unwrap();
            assert_eq!(supervisor.join().unwrap(), b"go\n");
            assert!(matches!(
                report(&mut tie),
                Ending::Unconfirmed { left: None }
            ));
        }

        #[test]
        fn a_start_whose_supervisor_ends_before_it_hears_the_answer_is_an_error() {
            let (mut tie, mut said) = told();
            said.write_all(b"spawned 7\n").unwrap();
            drop(said);
            started(&mut tie, SHORT).unwrap_err();
        }

        #[test]
        fn a_start_that_goes_quiet_while_the_child_is_held_is_an_error() {
            let (mut tie, _said) = told();
            let error = started(&mut tie, SHORT).unwrap_err();
            assert_eq!(error.kind(), io::ErrorKind::TimedOut);
        }

        #[test]
        fn an_owner_past_its_start_bound_never_lets_the_held_child_go() {
            let (mut tie, mut said) = told();
            said.write_all(b"spawned 7\n").unwrap();
            let error = started(&mut tie, Duration::ZERO).unwrap_err();
            assert_eq!(error.kind(), io::ErrorKind::TimedOut);
            assert_eq!(answer(&mut said), b"");
        }

        #[test]
        fn a_child_that_could_not_run_its_program_is_an_error_after_it_was_let_go() {
            let (mut tie, mut said) = told();
            said.write_all(b"spawned 7\nfailed 2\nconfirmed 0\n")
                .unwrap();
            let error = started(&mut tie, SHORT).unwrap_err();
            assert_eq!(error.kind(), io::ErrorKind::NotFound);
        }

        #[test]
        fn the_reaper_reaps_what_it_holds_without_waiting_and_refuses_past_its_cap() {
            let reaping: &'static Reaping = Box::leak(Box::default());
            let children: Vec<u32> = (0..3)
                .map(|_| Command::new("/bin/sleep").arg("0.3").spawn().unwrap().id())
                .collect();
            for pid in &children {
                admit(reaping, *pid, 2);
            }
            let held = reaping.state.lock().unwrap().waiting.clone();
            assert_eq!(held, children[..2]);
            let until = Instant::now() + Duration::from_secs(5);
            while !reaping.state.lock().unwrap().waiting.is_empty() && Instant::now() < until {
                pause_until(Instant::now() + Duration::from_millis(20));
            }
            let mut raw = 0;
            // SAFETY: waits for this test's own child, which the reaper refused.
            let refused = unsafe { libc::waitpid(children[2] as libc::pid_t, &mut raw, 0) };
            let state = reaping.state.lock().unwrap();
            assert!(state.waiting.is_empty() && state.running);
            assert_eq!(refused, children[2] as libc::pid_t);
            for pid in &children[..2] {
                // SAFETY: asks, without waiting, about this test's own child.
                let asked = unsafe { libc::waitpid(*pid as libc::pid_t, &mut raw, libc::WNOHANG) };
                assert_eq!(asked, -1, "{pid} was not reaped");
            }
        }

        /// The child of the tree, alive when the table is read, starts a
        /// process in a session of its own and exits before the look at
        /// which processes still run: that look proves nothing, and the next
        /// finds the new process by the child's id.
        #[cfg(target_os = "macos")]
        #[test]
        fn a_member_that_ends_between_the_table_and_the_look_leaves_no_proof() {
            let folder = tempfile::tempdir().unwrap();
            let ready = folder.path().join("ready");
            let mut child = Command::new("/bin/sh")
                .args([
                    "-c",
                    r#"read -r _
perl -e 'use POSIX; POSIX::setsid(); open(my $f, ">", $ARGV[0]) or die; print $f $$; close $f; sleep 60' "$1" >/dev/null 2>&1 &
while [ ! -s "$1" ]; do :; done"#,
                    "sh",
                ])
                .arg(&ready)
                .stdin(std::process::Stdio::piped())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn()
                .unwrap();
            // No supervisor process: the tree is the child and what chains
            // to it, not what else this test process started.
            let supervisor = std::process::id();
            let roots = [u64::MAX, unique_id(child.id()).unwrap()];
            let mut tree = Tree {
                supervisor,
                child: child.id(),
                roots,
                known: std::collections::BTreeSet::from(roots),
                quiet: true,
            };
            let mut status = None;
            let mut input = child.stdin.take().unwrap();
            let seen = tree.look_between(&mut status, || {
                input.write_all(b"\n").unwrap();
                child.wait().unwrap();
            });
            let started: u32 = std::fs::read_to_string(&ready).unwrap().parse().unwrap();
            let next = tree.look(&mut status);
            // SAFETY: a plain signal to the process this test's child started.
            unsafe { libc::kill(started as libc::pid_t, libc::SIGKILL) };
            assert!(seen.running.is_empty() && !seen.gone);
            assert_eq!(
                next.running
                    .iter()
                    .map(|member| member.pid)
                    .collect::<Vec<_>>(),
                [started]
            );
            assert!(!next.gone);
        }

        // The ids below: the supervisor is 1, the child 2.
        #[cfg(target_os = "macos")]
        const ROOTS: [u64; 2] = [1, 2];

        #[cfg(target_os = "macos")]
        #[test]
        fn a_process_whose_ids_do_not_read_while_it_exists_leaves_the_tree_unproven() {
            let table = [
                (10, Ok([2, 1])),
                (11, Err(io::Error::from_raw_os_error(libc::EPERM))),
            ];
            let mut known = std::collections::BTreeSet::new();
            let (found, whole) = lineage(&table, ROOTS, &mut known);
            assert_eq!(found, [(10, 2)]);
            assert!(!whole);
        }

        #[cfg(target_os = "macos")]
        #[test]
        fn a_process_that_ended_before_its_ids_were_read_is_gone() {
            let table = [
                (10, Ok([2, 1])),
                (11, Err(io::Error::from_raw_os_error(libc::ESRCH))),
            ];
            let mut known = std::collections::BTreeSet::new();
            assert_eq!(lineage(&table, ROOTS, &mut known), (vec![(10, 2)], true));
        }

        #[cfg(target_os = "macos")]
        #[test]
        fn a_process_whose_starter_only_an_earlier_look_saw_is_in_the_tree() {
            let mut known = std::collections::BTreeSet::new();
            // The child started 3, which started 4, and the supervisor is
            // listed with the process that started it.
            let first = [(9, Ok([1, 0])), (10, Ok([2, 1])), (11, Ok([3, 2]))];
            assert_eq!(
                lineage(&first, ROOTS, &mut known),
                (vec![(10, 2), (11, 3)], true)
            );
            // 3 is gone by the next look; 4, which it started, still runs
            // beside a process of no one in the tree.
            let next = [(12, Ok([4, 3])), (13, Ok([8, 7]))];
            assert_eq!(lineage(&next, ROOTS, &mut known), (vec![(12, 4)], true));
        }
    }
}

#[cfg(windows)]
mod sys {
    use std::os::windows::io::AsRawHandle;
    use std::os::windows::process::CommandExt;

    use windows_sys::Win32::Foundation::{
        CloseHandle, DUPLICATE_SAME_ACCESS, DuplicateHandle, ERROR_ACCESS_DENIED,
        ERROR_ALREADY_EXISTS, FILETIME, GetHandleInformation, GetLastError, HANDLE,
        HANDLE_FLAG_INHERIT, INVALID_HANDLE_VALUE, STILL_ACTIVE, SetHandleInformation,
        WAIT_OBJECT_0, WAIT_TIMEOUT,
    };
    use windows_sys::Win32::System::Console::{
        GetConsoleCP, GetStdHandle, STD_ERROR_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE,
    };
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next,
    };
    use windows_sys::Win32::System::IO::{CreateIoCompletionPort, GetQueuedCompletionStatus};
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, IsProcessInJob, JOB_OBJECT_LIMIT_BREAKAWAY_OK,
        JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_ASSOCIATE_COMPLETION_PORT,
        JOBOBJECT_BASIC_ACCOUNTING_INFORMATION, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        JobObjectAssociateCompletionPortInformation, JobObjectBasicAccountingInformation,
        JobObjectBasicProcessIdList, JobObjectExtendedLimitInformation, OpenJobObjectW,
        QueryInformationJobObject, SetInformationJobObject, TerminateJobObject,
    };
    use windows_sys::Win32::System::Pipes::PeekNamedPipe;
    use windows_sys::Win32::System::ProcessStatus::{
        K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS,
    };
    use windows_sys::Win32::System::SystemServices::{
        JOB_OBJECT_MSG_NEW_PROCESS, JOB_OBJECT_QUERY,
    };
    use windows_sys::Win32::System::Threading::INFINITE;

    use std::collections::{HashMap, VecDeque};
    use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
    use windows_sys::Win32::System::Threading::{
        CREATE_NEW_PROCESS_GROUP, CREATE_NO_WINDOW, CREATE_SUSPENDED, DETACHED_PROCESS,
        GetCurrentProcess, GetExitCodeProcess, GetProcessTimes, OpenProcess, OpenThread,
        PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE,
        QueryFullProcessImageNameW, ResumeThread, THREAD_SUSPEND_RESUME, TerminateProcess,
        WaitForSingleObject,
    };

    use super::*;

    /// A handle that closes when dropped.
    struct Owned(HANDLE);

    // SAFETY: a kernel handle is a plain number that any thread may use.
    unsafe impl Send for Owned {}
    // SAFETY: as above; every use is a call the kernel serialises.
    unsafe impl Sync for Owned {}

    impl Drop for Owned {
        fn drop(&mut self) {
            // SAFETY: the handle is open and owned by this value.
            unsafe { CloseHandle(self.0) };
        }
    }

    fn open(pid: u32, access: u32) -> io::Result<Owned> {
        // SAFETY: a plain call with integers; a null result is the failure.
        let handle = unsafe { OpenProcess(access, 0, pid) };
        if handle.is_null() {
            let error = io::Error::last_os_error();
            // ERROR_INVALID_PARAMETER is what a pid that does not exist gets.
            return Err(if error.raw_os_error() == Some(87) {
                io::ErrorKind::NotFound.into()
            } else {
                error
            });
        }
        Ok(Owned(handle))
    }

    /// Like [`open`], but a process that has ended ([`ended`]) is `NotFound`
    /// even while some handle keeps its object: it is gone for every purpose
    /// of the caller, as a reaped Unix process is. It is the end
    /// [`is_alive`] reads, so a process that answers here counts as alive
    /// there: between setting a process's exit code and signalling its
    /// object the system closes the handles it held, and a caller told it
    /// had ended by the exit code met its socket still held
    /// (with-hide/hide-private#585).
    fn open_live(pid: u32, access: u32) -> io::Result<Owned> {
        let process = open_waitable(pid, access)?;
        if ended(&process)? {
            return Err(io::ErrorKind::NotFound.into());
        }
        Ok(process)
    }

    /// `pid` opened with `access`, the query right and the right to wait on
    /// it; a process that refuses the wait, as one of another account may,
    /// is opened without it, and [`ended`] reads its exit code.
    fn open_waitable(pid: u32, access: u32) -> io::Result<Owned> {
        match open(
            pid,
            access | PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE,
        ) {
            Err(error) if error.kind() == io::ErrorKind::PermissionDenied => {
                open(pid, access | PROCESS_QUERY_LIMITED_INFORMATION)
            }
            opened => opened,
        }
    }

    /// Whether the process behind `process` has ended: its object is
    /// signalled. The system ends a process after `TerminateProcess`
    /// returns, sets its exit code, closes its handles, and signals its
    /// object last, and Microsoft documents the wait on it as the way to be
    /// sure; a test told by the exit code that a process had ended was
    /// refused a folder it had used (with-hide/hide-private#327). Only a
    /// handle without the right to wait ([`open_waitable`]) is read by its
    /// exit code. A wait or a read that fails is the error.
    fn ended(process: &Owned) -> io::Result<bool> {
        match signalled(process) {
            Err(error) if error.raw_os_error() == Some(ERROR_ACCESS_DENIED as i32) => {
                end_begun(process)
            }
            answer => answer,
        }
    }

    /// Whether the process behind `process` has begun to end: its exit code
    /// is set. It has then been told to end and will, though it may still
    /// hold what it held ([`ended`]).
    fn end_begun(process: &Owned) -> io::Result<bool> {
        let mut code = 0u32;
        // SAFETY: the handle is open and `code` is writable.
        if unsafe { GetExitCodeProcess(process.0, &mut code) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(code != STILL_ACTIVE as u32)
    }

    /// Ends the process behind `process`. One whose end has begun has what
    /// was asked: the system refuses to end it again with access denied.
    fn end(process: &Owned) -> io::Result<()> {
        // SAFETY: the handle is open with the access the call needs.
        if unsafe { TerminateProcess(process.0, 1) } != 0 {
            return Ok(());
        }
        // The refusal is the answer unless the exit code says the end began.
        let error = io::Error::last_os_error();
        if matches!(end_begun(process), Ok(true)) {
            return Ok(());
        }
        Err(error)
    }

    /// The job a child lives in. Closing it ends everything still in it.
    /// The child's job, whether the child was put in it, for a tied child
    /// the bound its tree's end is confirmed within, and every process the
    /// job has run, followed from its start (`Members`).
    pub(super) struct Tie(Owned, bool, Option<Duration>, Members);

    /// Every process a child's job has run, followed from the moment it
    /// joined. The system counts a process out of its job before it has
    /// closed the handles the process held, and signals the process's object
    /// only after (Microsoft's "Terminating a Process" lists the handles
    /// closed before the object signalled), so a job that counts nothing
    /// running can still hold a file or a folder its last process used; the
    /// end of a tree waits for the signal of every process it ran.
    ///
    /// The job announces each process that joins it, before it can run, on
    /// the one completion port of this process, set on the job before the
    /// child is started; one thread reads that port for the life of the
    /// process (`serve`), and each notice costs it a fixed amount of work. It
    /// holds each announced process until it is signalled: each notice checks
    /// the next few held processes in turn and lets go of those signalled, so
    /// one slow to end holds up no other, and one whose exit notice never
    /// came is let go on its turn. A pid that no longer opens,
    /// or opens as a process outside the job, had its object deleted, which
    /// happens only after its handles were closed, so it has ended whole.
    /// Microsoft does not guarantee a job's notices arrive, so the notices are
    /// counted against the job's own count of the processes it ever ran: an
    /// end is not confirmed while one is owed. A process that could not be
    /// followed (one that refuses to be held or waited on, or one past
    /// [`HELD_LIMIT`]), and the port no longer being read, is kept as the
    /// reason, and every later question about the end answers with it.
    pub(super) struct Members {
        key: usize,
        notices: &'static Notices,
        followed: Arc<Mutex<Followed>>,
    }

    /// What the notice thread has learned of one job's processes.
    struct Followed {
        /// The job, by a handle of the thread's own, so a pid can be checked
        /// against it after the owner's handle is closed.
        job: Owned,
        announced: u64,
        /// Each announced process not yet seen signalled, by pid.
        held: HashMap<u32, Owned>,
        /// Every held pid once, in the order they are next checked.
        turns: VecDeque<u32>,
        lost: Option<String>,
    }

    /// The completion port the jobs of this process announce their
    /// processes on.
    struct Notices {
        port: Owned,
        registry: Mutex<Registry>,
    }

    /// The jobs a port is read for and whether it still is, changed under
    /// one lock, so no job joins a port once it is no longer read.
    struct Registry {
        jobs: HashMap<usize, Arc<Mutex<Followed>>>,
        next: usize,
        down: Option<String>,
    }

    /// Ctrl-C and Ctrl-Break are the program's: this process handles them as
    /// done, so they never end it before its child. A handler routine is not
    /// inherited, so the child keeps the console's default. Every other event
    /// (the console closing) takes the default, which ends this process and
    /// with it the job.
    unsafe extern "system" fn child_takes_interrupts(event: u32) -> windows_sys::core::BOOL {
        use windows_sys::Win32::System::Console::{CTRL_BREAK_EVENT, CTRL_C_EVENT};
        windows_sys::core::BOOL::from(event == CTRL_C_EVENT || event == CTRL_BREAK_EVENT)
    }

    /// [`super::stand_in`]'s part on Windows: this process takes no Ctrl-C
    /// or Ctrl-Break, which reach its child in the same console group.
    pub(super) fn leave_interrupts_to_children() -> io::Result<()> {
        use windows_sys::Win32::System::Console::SetConsoleCtrlHandler;
        // SAFETY: the handler is a function that lives as long as the program.
        if unsafe { SetConsoleCtrlHandler(Some(child_takes_interrupts), 1) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    /// [`super::hand_over`] on Windows: the program, started suspended so it
    /// cannot start a process of its own before it is in the job, in a
    /// kill-on-close job only this process holds, in this process's console
    /// group, waited for.
    pub(super) fn hand_over(command: &mut Command, spawned: impl FnOnce(u32)) -> io::Result<i32> {
        // SAFETY: an all-zero limit structure is a valid value.
        let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { std::mem::zeroed() };
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        // SAFETY: attributes and name may be null.
        let job = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
        if job.is_null() {
            return Err(io::Error::last_os_error());
        }
        let job = Owned(job);
        // SAFETY: `limits` is valid for the size passed.
        let set = unsafe {
            SetInformationJobObject(
                job.0,
                JobObjectExtendedLimitInformation,
                (&limits as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
                std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            )
        };
        if set == 0 {
            return Err(io::Error::last_os_error());
        }
        leave_interrupts_to_children()?;
        command.creation_flags(CREATE_SUSPENDED);
        let mut child = command.spawn()?;
        // SAFETY: both handles are open; the child's is owned by `child`.
        let tied = if unsafe { AssignProcessToJobObject(job.0, child.as_raw_handle()) } == 0 {
            Err(io::Error::last_os_error())
        } else {
            resume(child.id())
        };
        if let Err(error) = tied {
            let _ = child.kill();
            let _ = child.wait();
            return Err(error);
        }
        spawned(child.id());
        let status = child.wait()?;
        // Windows always has a code; the job closes with this process.
        Ok(status.code().unwrap_or(1))
    }

    pub(super) fn spawn(
        command: &mut Command,
        deadline: Option<Instant>,
        residents_leave: bool,
    ) -> io::Result<(Child, Tie)> {
        for key in OWNER_LAUNCH_KEYS {
            command.env_remove(key);
        }
        if deadline.is_some_and(|deadline| Instant::now() >= deadline) {
            return Err(io::ErrorKind::TimedOut.into());
        }
        // SAFETY: an all-zero limit structure is a valid value.
        let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { std::mem::zeroed() };
        // A child started to place a resident lets a start that asks to
        // leave the job (`start_resident`) go, as a resident leaves the
        // process group on Unix; every other process stays in it.
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE
            | if residents_leave {
                JOB_OBJECT_LIMIT_BREAKAWAY_OK
            } else {
                0
            };
        static NEXT_JOB: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let name = deadline.map(|_| {
            format!(
                "Local\\hide-owner-{}-{}",
                std::process::id(),
                NEXT_JOB.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            )
        });
        let wide = name
            .as_ref()
            .map(|name| name.encode_utf16().chain(Some(0)).collect::<Vec<_>>());
        // SAFETY: attributes may be null; the optional name is terminated
        // and lives through the call. Never adopt a pre-existing named job.
        let job = unsafe {
            CreateJobObjectW(
                std::ptr::null(),
                wide.as_ref().map_or(std::ptr::null(), |name| name.as_ptr()),
            )
        };
        if job.is_null() {
            return Err(io::Error::last_os_error());
        }
        let job = Owned(job);
        // SAFETY: read immediately after successful CreateJobObjectW.
        if name.is_some() && unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
            return Err(io::ErrorKind::AlreadyExists.into());
        }
        if let Some(name) = name {
            command.env(OWNER_LAUNCH_KEYS[1], name);
        }
        // SAFETY: `limits` is valid for the size passed.
        let set = unsafe {
            SetInformationJobObject(
                job.0,
                JobObjectExtendedLimitInformation,
                (&limits as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
                std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            )
        };
        if set == 0 {
            return Err(io::Error::last_os_error());
        }
        let members = Members::follow(&job)?;
        // Suspended, so the child cannot start a process of its own before it
        // is inside the job. An owner with no console of its own (a detached
        // daemon) would have Windows open a visible console window for every
        // console child, so such a child gets a console without a window; an
        // owner with a console shares it, as before, whether or not that
        // console has a window (a CI runner's has none).
        // SAFETY: a plain call; code page 0 means this process has no console.
        let windowless = if unsafe { GetConsoleCP() } == 0 {
            CREATE_NO_WINDOW
        } else {
            0
        };
        command.creation_flags(CREATE_NEW_PROCESS_GROUP | windowless | CREATE_SUSPENDED);
        let mut child = command.spawn()?;
        // SAFETY: both handles are open; the child's is owned by `child`.
        let assigned = unsafe { AssignProcessToJobObject(job.0, child.as_raw_handle()) };
        if assigned == 0 {
            let error = io::Error::last_os_error();
            if let Some(deadline) = deadline {
                let owned = OwnedChild {
                    child,
                    tie: Tie(job, false, None, members),
                    tied: false,
                    ended: false,
                    reaped: false,
                    released: false,
                    bounded_drop: true,
                };
                return Err(failed_guarded_spawn(error, owned, deadline));
            }
            let _ = child.kill();
            let _ = child.wait();
            return Err(error);
        }
        if let Err(error) = resume(child.id()) {
            if let Some(deadline) = deadline {
                let owned = OwnedChild {
                    child,
                    tie: Tie(job, true, None, members),
                    tied: false,
                    ended: false,
                    reaped: false,
                    released: false,
                    bounded_drop: true,
                };
                return Err(failed_guarded_spawn(error, owned, deadline));
            }
            let _ = child.kill();
            let _ = child.wait();
            return Err(error);
        }
        let tie = Tie(job, true, None, members);
        if let Some(deadline) = deadline.filter(|deadline| Instant::now() >= *deadline) {
            let owned = OwnedChild {
                child,
                tie,
                tied: false,
                ended: false,
                reaped: false,
                released: false,
                bounded_drop: true,
            };
            return Err(failed_guarded_spawn(
                io::ErrorKind::TimedOut.into(),
                owned,
                deadline,
            ));
        }
        Ok((child, tie))
    }

    static WATCH_OPEN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

    pub(super) fn watch_closed() {
        WATCH_OPEN.store(false, std::sync::atomic::Ordering::SeqCst);
    }

    pub(super) fn watch_owner(value: std::ffi::OsString) -> io::Result<OwnerWatch> {
        let name = value
            .to_str()
            .filter(|name| name.len() <= 96)
            .and_then(|name| name.strip_prefix("Local\\hide-owner-"))
            .and_then(|suffix| suffix.split_once('-'))
            .filter(|(pid, sequence)| {
                pid.parse::<u32>().is_ok() && sequence.parse::<u64>().is_ok()
            });
        if name.is_none() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "invalid owner launch job",
            ));
        }
        use std::os::windows::ffi::OsStrExt;
        let wide: Vec<u16> = value.encode_wide().chain(Some(0)).collect();
        // SAFETY: the validated name is terminated; the handle is not
        // inherited and is kept only for this membership query.
        let handle = unsafe { OpenJobObjectW(JOB_OBJECT_QUERY, 0, wide.as_ptr()) };
        if handle.is_null() {
            return Err(io::Error::last_os_error());
        }
        let job = Owned(handle);
        let mut member = 0;
        // SAFETY: current-process pseudo handle and query handle are valid,
        // and member is writable. An unrelated inherited CI job is no proof.
        if unsafe { IsProcessInJob(GetCurrentProcess(), job.0, &mut member) } == 0 {
            return Err(io::Error::last_os_error());
        }
        if member == 0 {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        // SAFETY: the query-only handle is open, and the limits buffer is
        // valid for its declared size. Membership alone is not a lifetime
        // boundary if a different launcher created a job without this flag.
        let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { std::mem::zeroed() };
        if unsafe {
            QueryInformationJobObject(
                job.0,
                JobObjectExtendedLimitInformation,
                (&mut limits as *mut JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
                std::mem::size_of_val(&limits) as u32,
                std::ptr::null_mut(),
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        if limits.BasicLimitInformation.LimitFlags & JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE == 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "owner job has no lifetime boundary",
            ));
        }
        // Closing this proof handle before returning keeps the parent the
        // sole persistent handle owner: the child cannot keep the job alive.
        drop(job);
        if WATCH_OPEN
            .compare_exchange(
                false,
                true,
                std::sync::atomic::Ordering::SeqCst,
                std::sync::atomic::Ordering::SeqCst,
            )
            .is_err()
        {
            return Err(io::ErrorKind::AlreadyExists.into());
        }
        Ok(OwnerWatch { active: true })
    }

    pub(super) use std::os::windows::io::AsRawHandle as PipeHandle;

    // Windows anonymous pipes cannot use Unix O_NONBLOCK. The owned reader
    // peeks first and reads no more than the bytes already in the pipe.
    pub(super) fn nonblocking(_: &impl PipeHandle) -> io::Result<()> {
        Ok(())
    }

    pub(super) fn read_available<P: Read + PipeHandle>(
        pipe: &mut P,
        bytes: &mut [u8],
    ) -> io::Result<Option<usize>> {
        let mut available = 0;
        // SAFETY: the pipe handle is borrowed and the only output is live.
        let peeked = unsafe {
            PeekNamedPipe(
                pipe.as_raw_handle(),
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                &mut available,
                std::ptr::null_mut(),
            )
        };
        if peeked == 0 {
            let source = io::Error::last_os_error();
            // ERROR_BROKEN_PIPE / NO_DATA / PIPE_NOT_CONNECTED mark EOF.
            return if matches!(source.raw_os_error(), Some(109 | 232 | 233)) {
                Ok(Some(0))
            } else {
                Err(source)
            };
        }
        if available == 0 {
            return Ok(None);
        }
        let count = bytes.len().min(available as usize);
        pipe.read(&mut bytes[..count]).map(Some)
    }

    /// Returns when the child's process handle is signalled (it ended) or
    /// after `at_most`, whichever comes first.
    pub(super) fn wait_exit(child: &Child, at_most: Duration) -> io::Result<()> {
        let milliseconds = u32::try_from(at_most.as_millis()).unwrap_or(u32::MAX);
        // SAFETY: the process handle is owned by child and stays open for the
        // call; waiting does not release the process's identity.
        match unsafe { WaitForSingleObject(child.as_raw_handle(), milliseconds) } {
            WAIT_OBJECT_0 | WAIT_TIMEOUT => Ok(()),
            _ => Err(io::Error::last_os_error()),
        }
    }

    pub(super) fn has_exited(child: &Child) -> io::Result<bool> {
        // SAFETY: the process handle is owned by child. A zero wait observes
        // exit without blocking or releasing the process's identity.
        match unsafe { WaitForSingleObject(child.as_raw_handle(), 0) } {
            WAIT_OBJECT_0 => Ok(true),
            WAIT_TIMEOUT => Ok(false),
            _ => Err(io::Error::last_os_error()),
        }
    }

    /// Starts the one thread a suspended process was created with.
    fn resume(pid: u32) -> io::Result<()> {
        // SAFETY: a plain call; the invalid handle value is the failure.
        let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0) };
        if snapshot == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        let snapshot = Owned(snapshot);
        // SAFETY: an all-zero entry with `dwSize` set is what the API wants.
        let mut entry: THREADENTRY32 = unsafe { std::mem::zeroed() };
        entry.dwSize = std::mem::size_of::<THREADENTRY32>() as u32;
        // SAFETY: `entry` is valid for the size it declares.
        let mut more = unsafe { Thread32First(snapshot.0, &mut entry) } != 0;
        while more {
            if entry.th32OwnerProcessID == pid {
                // SAFETY: a plain call; a null result is the failure.
                let thread = unsafe { OpenThread(THREAD_SUSPEND_RESUME, 0, entry.th32ThreadID) };
                if thread.is_null() {
                    return Err(io::Error::last_os_error());
                }
                let thread = Owned(thread);
                // SAFETY: the thread handle is open; `u32::MAX` is the failure.
                if unsafe { ResumeThread(thread.0) } == u32::MAX {
                    return Err(io::Error::last_os_error());
                }
                return Ok(());
            }
            // SAFETY: as for the first call.
            more = unsafe { Thread32Next(snapshot.0, &mut entry) } != 0;
        }
        Err(io::Error::other("the new process has no thread to start"))
    }

    /// How many handle values `detach` asks about: values 4 to 65,536. A
    /// process that holds more handles than this is not one a supervisor lent
    /// a pipe to, and the sweep stays a bounded start cost.
    const INHERITED_HANDLE_SLOTS: usize = 16_384;

    pub(super) fn detach(command: &mut Command) -> io::Result<()> {
        command.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
        for which in [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE] {
            // SAFETY: a plain call; null or INVALID_HANDLE_VALUE means none.
            let handle = unsafe { GetStdHandle(which) };
            if handle.is_null() || handle == INVALID_HANDLE_VALUE {
                continue;
            }
            // SAFETY: the handle is this process's own standard handle.
            if unsafe { SetHandleInformation(handle, HANDLE_FLAG_INHERIT, 0) } == 0 {
                return Err(io::Error::last_os_error());
            }
        }
        // What the parent's supervisor lent it besides the standard handles is
        // inheritable too. The table cannot be listed, but a handle value is a
        // multiple of four, so the values a process realistically holds are
        // asked about one by one; a value that names no handle answers with an
        // error and nothing changes.
        for slot in 1..=INHERITED_HANDLE_SLOTS {
            let handle = (slot * 4) as HANDLE;
            let mut flags = 0u32;
            // SAFETY: `flags` is valid for the write; a value that is no handle fails.
            if unsafe { GetHandleInformation(handle, &mut flags) } != 0
                && flags & HANDLE_FLAG_INHERIT != 0
            {
                // SAFETY: the handle is one this process holds, and the flag is the only thing cleared.
                unsafe { SetHandleInformation(handle, HANDLE_FLAG_INHERIT, 0) };
            }
        }
        Ok(())
    }

    /// The job already ends the tree when this process dies; a tied child
    /// counts as ended only once nothing of its job runs.
    pub(super) fn spawn_tied(
        command: &mut Command,
        end_limit: Duration,
    ) -> io::Result<(Child, Tie)> {
        let (child, mut tie) = spawn(command, None, false)?;
        tie.2 = Some(end_limit);
        Ok((child, tie))
    }

    /// A tied child has exited: what it left in its job is ended, and its
    /// end is confirmed once the job has nothing running.
    pub(super) fn reaped(tie: &mut Tie) -> io::Result<()> {
        match tie.2 {
            Some(limit) => end_job(tie, limit).map(drop),
            None => Ok(()),
        }
    }

    /// Ends everything in a tied child's job and waits, up to `limit`, until
    /// it has all ended (`left_running`): `TerminateJobObject` returns before
    /// its processes have ended.
    fn end_job(tie: &mut Tie, limit: Duration) -> io::Result<bool> {
        if !tie.1 {
            // Assignment failed before the suspended child could run, so the
            // child was alone and its exit was seen first.
            return Ok(false);
        }
        let running = active_processes(tie)?;
        // SAFETY: the job handle is open for as long as `tie` lives.
        if running > 0 && unsafe { TerminateJobObject((tie.0).0, 1) } == 0 {
            return Err(io::Error::last_os_error());
        }
        let until = Instant::now() + limit;
        loop {
            let left = left_running(tie)?;
            if left == 0 {
                return super::Ending::Confirmed {
                    ended_any: running > 0,
                }
                .result();
            }
            if Instant::now() >= until {
                return super::Ending::Unconfirmed { left: Some(left) }.result();
            }
            pause_until(Instant::now() + Duration::from_millis(1));
        }
    }

    /// The kill-on-close job a terminal session's program joins before it
    /// runs ([`super::Session`]), followed like an owned child's from before
    /// anything joins it. Its handle is never inherited, so the job closes,
    /// and ends what it holds, when this process ends however it ends.
    pub(super) struct SessionJob(Tie);

    /// The most processes [`SessionJob::pids`] names; a job with more names
    /// this many.
    const SESSION_PIDS_CAP: usize = 1024;

    impl SessionJob {
        pub(super) fn new() -> io::Result<Self> {
            // SAFETY: no attributes and no name: a new job nobody else holds.
            let job = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
            if job.is_null() {
                return Err(io::Error::last_os_error());
            }
            let job = Owned(job);
            // SAFETY: an all-zero limit structure is a valid value.
            let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { std::mem::zeroed() };
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            // SAFETY: `limits` is valid for the size passed.
            let set = unsafe {
                SetInformationJobObject(
                    job.0,
                    JobObjectExtendedLimitInformation,
                    (&limits as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
                    std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
                )
            };
            if set == 0 {
                return Err(io::Error::last_os_error());
            }
            let members = Members::follow(&job)?;
            Ok(Self(Tie(job, true, None, members)))
        }

        pub(super) fn handle(&self) -> std::os::windows::io::RawHandle {
            (self.0).0.0.cast()
        }

        /// The processes the job counts as running, at most
        /// [`SESSION_PIDS_CAP`] of them.
        pub(super) fn pids(&self) -> io::Result<Vec<u32>> {
            job_pids((self.0).0.0).map(|(_, pids)| pids)
        }

        pub(super) fn end(&mut self, limit: Duration) -> io::Result<super::SessionEnd> {
            match end_job(&mut self.0, limit) {
                Ok(_) => Ok(super::SessionEnd::Ended),
                Err(error) if error.kind() == io::ErrorKind::TimedOut => {
                    Ok(super::SessionEnd::Unconfirmed { left: self.pids()? })
                }
                Err(error) => Err(error),
            }
        }
    }

    /// The most handles of a holder read to find its job; a holder with
    /// more is refused rather than read in part.
    const HELD_HANDLES_CAP: usize = 65_536;

    /// `ProcessHandleInformation`, which lists a process's handles
    /// (Windows 8 and later).
    const PROCESS_HANDLE_INFORMATION: u32 = 51;

    /// One entry of `PROCESS_HANDLE_SNAPSHOT_INFORMATION`.
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct HandleEntry {
        handle: HANDLE,
        handle_count: usize,
        pointer_count: usize,
        granted_access: u32,
        object_type_index: u32,
        attributes: u32,
        reserved: u32,
    }

    /// The members of every job `holder` holds `shell` in, read through a
    /// copy of the holder's own handle to it ([`super::runs_alone`]). Each
    /// process is opened and checked against its recorded start time first,
    /// so a pid another process took is refused; a handle the holder closed
    /// or reused meanwhile is no job holding the shell and is passed over.
    /// No such job, or one whose list is longer than is read, is an error.
    pub(super) fn held_job_members(
        holder: super::Recorded,
        shell: super::Recorded,
    ) -> io::Result<Vec<u32>> {
        use windows_sys::Win32::System::Threading::{
            PROCESS_DUP_HANDLE, PROCESS_QUERY_INFORMATION,
        };
        let recorded = |process: &Owned, recorded: super::Recorded| -> io::Result<()> {
            if started_at(process)? == recorded.started {
                Ok(())
            } else {
                Err(io::Error::new(
                    io::ErrorKind::NotFound,
                    format!("{} is not the recorded process", recorded.pid),
                ))
            }
        };
        let holding = open_live(holder.pid, PROCESS_QUERY_INFORMATION | PROCESS_DUP_HANDLE)?;
        recorded(&holding, holder)?;
        let program = open_live(shell.pid, PROCESS_QUERY_LIMITED_INFORMATION)?;
        recorded(&program, shell)?;
        let query = crate::windows_process::nt_query()?;
        let header = 2 * std::mem::size_of::<usize>();
        let mut size = header + 64 * std::mem::size_of::<HandleEntry>();
        let max = header + HELD_HANDLES_CAP * std::mem::size_of::<HandleEntry>();
        let buffer = loop {
            // usize words keep the entries aligned.
            let mut buffer = vec![0usize; size.div_ceil(std::mem::size_of::<usize>())];
            let mut needed = 0u32;
            // SAFETY: the buffer is writable for the size passed, and the
            // call writes `needed` only.
            let status = unsafe {
                query(
                    holding.0,
                    PROCESS_HANDLE_INFORMATION,
                    buffer.as_mut_ptr().cast(),
                    u32::try_from(buffer.len() * std::mem::size_of::<usize>()).unwrap_or(u32::MAX),
                    &mut needed,
                )
            };
            if status >= 0 {
                break buffer;
            }
            // STATUS_INFO_LENGTH_MISMATCH: the table grew past the buffer.
            if status != 0xc000_0004_u32 as i32 || size >= max {
                return Err(io::Error::other(format!(
                    "the handles of {} could not be read: status {status:#x}",
                    holder.pid
                )));
            }
            size = (needed as usize).max(size * 2).min(max);
        };
        let count = buffer[0];
        if count > HELD_HANDLES_CAP
            || header + count * std::mem::size_of::<HandleEntry>()
                > buffer.len() * std::mem::size_of::<usize>()
        {
            return Err(io::Error::other(format!(
                "{} holds {count} handles, more than are read",
                holder.pid
            )));
        }
        // SAFETY: the call wrote `count` entries after the two-word header,
        // inside the buffer, as checked above; the buffer is usize-aligned.
        let entries = unsafe {
            std::slice::from_raw_parts(buffer.as_ptr().add(2).cast::<HandleEntry>(), count)
        };
        let mut members = Vec::new();
        let mut found = false;
        for entry in entries {
            let mut copy: HANDLE = std::ptr::null_mut();
            // SAFETY: both process handles are open; `copy` is writable. A
            // handle that is no job, or no longer open, fails or is passed
            // over below.
            let copied = unsafe {
                DuplicateHandle(
                    holding.0,
                    entry.handle,
                    GetCurrentProcess(),
                    &mut copy,
                    JOB_OBJECT_QUERY,
                    0,
                    0,
                )
            };
            if copied == 0 {
                continue;
            }
            let copy = Owned(copy);
            let mut holds = 0;
            // SAFETY: both handles are open; a handle that is no job makes
            // the call fail.
            if unsafe { IsProcessInJob(program.0, copy.0, &mut holds) } == 0 || holds == 0 {
                continue;
            }
            found = true;
            let (running, pids) = job_pids(copy.0)?;
            if running > pids.len() {
                return Err(io::Error::other(format!(
                    "a job of {} runs {running} processes, more than are read",
                    holder.pid
                )));
            }
            members.extend(pids);
        }
        if !found {
            return Err(io::Error::other(format!(
                "{} holds no job that holds {}",
                holder.pid, shell.pid
            )));
        }
        members.sort_unstable();
        members.dedup();
        Ok(members)
    }

    /// How many processes the job behind `job` counts as running, and the
    /// first [`SESSION_PIDS_CAP`] of them.
    fn job_pids(job: HANDLE) -> io::Result<(usize, Vec<u32>)> {
        #[repr(C)]
        struct List {
            assigned: u32,
            listed: u32,
            ids: [usize; SESSION_PIDS_CAP],
        }
        // SAFETY: an all-zero list is a valid value.
        let mut list: Box<List> = Box::new(unsafe { std::mem::zeroed() });
        // SAFETY: the job handle is open and `list` is valid for the size
        // passed.
        let queried = unsafe {
            QueryInformationJobObject(
                job,
                JobObjectBasicProcessIdList,
                (&mut *list as *mut List).cast(),
                std::mem::size_of::<List>() as u32,
                std::ptr::null_mut(),
            )
        };
        if queried == 0 {
            return Err(io::Error::last_os_error());
        }
        let listed = (list.listed as usize).min(SESSION_PIDS_CAP);
        Ok((
            list.assigned as usize,
            list.ids[..listed].iter().map(|id| *id as u32).collect(),
        ))
    }

    /// A Windows process leaves nothing to reap: closing its handle is all.
    pub(super) fn reap_later(_: u32) {}

    /// Writes one diagnostic line to this process's standard error when it
    /// is a file, which never blocks a write; a pipe or a console may, so
    /// the line is dropped there.
    #[allow(
        clippy::disallowed_methods,
        reason = "the write's result is ignored, so a stderr that cannot be written loses the line and never unwinds the caller"
    )]
    pub(super) fn diagnose(line: &str) {
        use windows_sys::Win32::Storage::FileSystem::{FILE_TYPE_DISK, GetFileType};
        // SAFETY: plain calls on this process's standard error handle.
        let to_file = unsafe { GetFileType(GetStdHandle(STD_ERROR_HANDLE)) } == FILE_TYPE_DISK;
        if to_file {
            let _ = std::io::Write::write_all(&mut std::io::stderr(), line.as_bytes());
        }
    }

    pub(super) fn release(tie: &mut Tie) {
        // SAFETY: an all-zero limit structure is a valid value: no flags.
        let limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { std::mem::zeroed() };
        // SAFETY: the job handle is open and `limits` is valid for the size
        // passed. A failure leaves the job closing on drop, which ends the tree.
        unsafe {
            SetInformationJobObject(
                (tie.0).0,
                JobObjectExtendedLimitInformation,
                (&limits as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
                std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            )
        };
    }

    pub(super) fn kill_tree_of(child: &mut Child, tie: &mut Tie, reaped: bool) -> io::Result<bool> {
        if let (Some(limit), true) = (tie.2, tie.1) {
            return end_job(tie, limit);
        }
        if !tie.1 {
            // Assignment failed before the suspended child could run. Its
            // process handle is still ours, but the empty job cannot end it.
            if reaped || has_exited(child)? {
                return Ok(false);
            }
            child.kill()?;
            return Ok(true);
        }
        let active = active_processes(tie)?;
        // SAFETY: the job handle is open for as long as `tie` lives.
        if unsafe { TerminateJobObject((tie.0).0, 1) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(active > 0)
    }

    /// The most processes of one child's job held at once; a tree with more
    /// left to end cannot be followed, which is its end's answer.
    const HELD_LIMIT: usize = 4096;

    /// The most children whose jobs are followed at once; another child is
    /// refused at its start.
    const JOB_LIMIT: usize = 1024;

    /// How many held processes one notice checks for their signal, so a
    /// notice costs the same however many are held. Each held process came
    /// with a notice that checked two, so checks outpace holds even when no
    /// exit notice comes, and an ended one is let go within one turn of
    /// them all.
    const CHECKS_PER_NOTICE: usize = 2;

    /// The notices of this process, started with the first child. A thread
    /// that cannot start stops them, so every child after is refused.
    fn notices() -> io::Result<&'static Notices> {
        static NOTICES: OnceLock<Result<Notices, String>> = OnceLock::new();
        let notices = NOTICES
            .get_or_init(|| Notices::open().map_err(|error| error.to_string()))
            .as_ref()
            .map_err(|reason| io::Error::other(format!("job notices cannot be read: {reason}")))?;
        static SERVED: std::sync::Once = std::sync::Once::new();
        SERVED.call_once(|| {
            if let Err(error) = std::thread::Builder::new()
                .name("hide-job-notices".into())
                .spawn(move || serve(notices))
            {
                notices.stop(format!("its thread could not start: {error}"));
            }
        });
        Ok(notices)
    }

    /// Reads the port as long as this process lives, one notice at a time.
    fn serve(notices: &'static Notices) {
        loop {
            let (mut message, mut key, mut overlapped) = (0u32, 0usize, std::ptr::null_mut());
            // SAFETY: the port is never closed and every output is writable.
            let read = unsafe {
                GetQueuedCompletionStatus(
                    notices.port.0,
                    &mut message,
                    &mut key,
                    &mut overlapped,
                    INFINITE,
                )
            };
            if read == 0 {
                notices.stop(io::Error::last_os_error().to_string());
                return;
            }
            let followed = lock(&notices.registry).jobs.get(&key).cloned();
            // A job whose owner has let it go has nothing left to follow.
            if let Some(followed) = followed {
                // The notice carries the pid where an overlapped pointer
                // would be.
                lock(&followed).notice(message, overlapped as usize as u32);
            }
        }
    }

    /// The lock's value; a thread that panicked while holding it left
    /// nothing a reader could not read.
    fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
        mutex.lock().unwrap_or_else(PoisonError::into_inner)
    }

    impl Notices {
        fn open() -> io::Result<Self> {
            // SAFETY: a new port that no file handle is tied to.
            let port =
                unsafe { CreateIoCompletionPort(INVALID_HANDLE_VALUE, std::ptr::null_mut(), 0, 1) };
            if port.is_null() {
                return Err(io::Error::last_os_error());
            }
            Ok(Self {
                port: Owned(port),
                registry: Mutex::new(Registry {
                    jobs: HashMap::new(),
                    next: 1,
                    down: None,
                }),
            })
        }

        /// The port is no longer read: every job followed now keeps the
        /// reason and has its notices taken off the port, which the system
        /// can refuse and which is then only logged, and no job joins it after.
        fn stop(&self, reason: String) {
            let mut registry = lock(&self.registry);
            if registry.down.is_some() {
                return;
            }
            crate::diagnostic::emit_never_blocking(
                serde_json::json!({"component": "platform", "kind": "process.job_notices_down", "reason": reason.to_string()}),
            );
            for followed in registry.jobs.values() {
                let mut followed = lock(followed);
                followed.lose(format!("job notices stopped: {reason}"));
                if let Err(error) = associate(&followed.job, std::ptr::null_mut(), 0) {
                    crate::diagnostic::emit_never_blocking(
                        serde_json::json!({"component": "platform", "kind": "process.job_notices_left_set", "error": error.to_string()}),
                    );
                }
            }
            registry.down = Some(reason);
        }

        /// Why the port is no longer read, once it is not.
        fn down(&self) -> Option<String> {
            lock(&self.registry).down.clone()
        }
    }

    /// Points `job`'s notices at `port` with `key`; a null port takes them
    /// away (Windows 8 and later).
    fn associate(job: &Owned, port: HANDLE, key: usize) -> io::Result<()> {
        let association = JOBOBJECT_ASSOCIATE_COMPLETION_PORT {
            CompletionKey: key as *mut core::ffi::c_void,
            CompletionPort: port,
        };
        // SAFETY: the job handle is open and `association` is valid for the
        // size passed.
        let set = unsafe {
            SetInformationJobObject(
                job.0,
                JobObjectAssociateCompletionPortInformation,
                (&association as *const JOBOBJECT_ASSOCIATE_COMPLETION_PORT).cast(),
                std::mem::size_of::<JOBOBJECT_ASSOCIATE_COMPLETION_PORT>() as u32,
            )
        };
        if set == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    impl Members {
        /// Follows `job`'s processes: its notices go to this process's port
        /// from before anything joins it.
        fn follow(job: &Owned) -> io::Result<Self> {
            Self::follow_on(notices()?, job)
        }

        /// Follows `job` on `notices`. Joining and the port's stop share
        /// one lock, so a job joins only a port that is still read.
        fn follow_on(notices: &'static Notices, job: &Owned) -> io::Result<Self> {
            let mut copy = std::ptr::null_mut();
            // SAFETY: both process handles are this process's, the job's is
            // open, and `copy` is writable.
            let copied = unsafe {
                DuplicateHandle(
                    GetCurrentProcess(),
                    job.0,
                    GetCurrentProcess(),
                    &mut copy,
                    0,
                    0,
                    DUPLICATE_SAME_ACCESS,
                )
            };
            if copied == 0 {
                return Err(io::Error::last_os_error());
            }
            let followed = Arc::new(Mutex::new(Followed {
                job: Owned(copy),
                announced: 0,
                held: HashMap::new(),
                turns: VecDeque::new(),
                lost: None,
            }));
            let mut registry = lock(&notices.registry);
            if let Some(reason) = &registry.down {
                return Err(io::Error::other(format!("job notices stopped: {reason}")));
            }
            if registry.jobs.len() >= JOB_LIMIT {
                return Err(io::Error::other(format!(
                    "more than {JOB_LIMIT} children are followed at once"
                )));
            }
            let key = registry.next;
            registry.next += 1;
            registry.jobs.insert(key, Arc::clone(&followed));
            // Registered before the job can announce anything.
            if let Err(error) = associate(job, notices.port.0, key) {
                registry.jobs.remove(&key);
                return Err(error);
            }
            Ok(Self {
                key,
                notices,
                followed,
            })
        }
    }

    impl Drop for Members {
        fn drop(&mut self) {
            lock(&self.notices.registry).jobs.remove(&self.key);
        }
    }

    impl Followed {
        /// One notice of the job's, at a fixed cost. Whatever it says, the
        /// next held processes are checked first, so one that ended makes
        /// room for the process the notice announces.
        fn notice(&mut self, message: u32, pid: u32) {
            self.let_go_of_signalled();
            if message == JOB_OBJECT_MSG_NEW_PROCESS {
                self.announced += 1;
                if self.lost.is_none()
                    && let Err(error) = self.hold(pid)
                {
                    self.lose(format!("process {pid}: {error}"));
                }
            }
        }

        /// Holds the process `pid` names while it is this job's and has not
        /// ended.
        fn hold(&mut self, pid: u32) -> io::Result<()> {
            if self.held.contains_key(&pid) {
                return Ok(());
            }
            let process = match open(pid, PROCESS_SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION) {
                Ok(process) => process,
                // Its object is gone, so its handles were closed.
                Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
                Err(error) => return Err(error),
            };
            let mut member = 0;
            // SAFETY: both handles are open and `member` is writable.
            if unsafe { IsProcessInJob(process.0, self.job.0, &mut member) } == 0 {
                return Err(io::Error::last_os_error());
            }
            // Another process took the pid of one whose object is gone.
            if member == 0 || signalled(&process)? {
                return Ok(());
            }
            if self.held.len() >= HELD_LIMIT {
                return Err(io::Error::other(format!(
                    "more than {HELD_LIMIT} processes left to end"
                )));
            }
            self.keep(pid, process);
            Ok(())
        }

        /// Holds `process` as `pid`, checked after every one held before it.
        fn keep(&mut self, pid: u32, process: Owned) {
            self.held.insert(pid, process);
            self.turns.push_back(pid);
        }

        /// Checks the next [`CHECKS_PER_NOTICE`] held processes in turn and
        /// lets go of those signalled; one that is not, or whose wait fails,
        /// waits for its next turn behind the rest, and the failure is kept.
        fn let_go_of_signalled(&mut self) {
            for _ in 0..CHECKS_PER_NOTICE {
                let Some(pid) = self.turns.pop_front() else {
                    return;
                };
                let Some(process) = self.held.get(&pid) else {
                    continue;
                };
                match signalled(process) {
                    Ok(true) => {
                        self.held.remove(&pid);
                    }
                    Ok(false) => self.turns.push_back(pid),
                    Err(error) => {
                        self.turns.push_back(pid);
                        self.lose(format!("process {pid} could not be waited on: {error}"));
                    }
                }
            }
        }

        /// Lets go of every held process that has ended, for the owner
        /// asking about the end; one whose wait fails stays held, and the
        /// failure is kept.
        fn let_go_of_ended(&mut self) {
            let mut failure = None;
            self.held.retain(|pid, process| match signalled(process) {
                Ok(ended) => !ended,
                Err(error) => {
                    failure.get_or_insert(format!("process {pid} could not be waited on: {error}"));
                    true
                }
            });
            let held = &self.held;
            self.turns.retain(|pid| held.contains_key(pid));
            if let Some(reason) = failure {
                self.lose(reason);
            }
        }

        /// The first reason a process could not be followed; it stays.
        fn lose(&mut self, reason: String) {
            if self.lost.is_none() {
                crate::diagnostic::emit_never_blocking(
                    serde_json::json!({"component": "platform", "kind": "process.job_follow_lost", "reason": reason.to_string()}),
                );
                self.lost = Some(reason);
            }
        }
    }

    /// Whether `process` has ended: its object is signalled. A wait that
    /// fails is the error, with what the system said.
    fn signalled(process: &Owned) -> io::Result<bool> {
        // SAFETY: the handle is open with the access a wait needs.
        match unsafe { WaitForSingleObject(process.0, 0) } {
            WAIT_OBJECT_0 => Ok(true),
            WAIT_TIMEOUT => Ok(false),
            _ => Err(io::Error::last_os_error()),
        }
    }

    /// How many processes of the job have not ended, at least: the most of
    /// those it counts as running, those it ran whose notice has not been
    /// read yet, and those announced that are not signalled. The job's count
    /// is read before the notices, so each process it counts is either
    /// announced by then or still owed. A process that could not be followed
    /// is the error, now and every time after.
    fn left_running(tie: &Tie) -> io::Result<usize> {
        if let Some(reason) = tie.3.notices.down() {
            return Err(io::Error::other(format!(
                "the job's processes could not all be followed: job notices stopped: {reason}"
            )));
        }
        let (active, total) = accounting(tie)?;
        let mut followed = lock(&tie.3.followed);
        if followed.lost.is_none() {
            followed.let_go_of_ended();
        }
        if let Some(lost) = &followed.lost {
            return Err(io::Error::other(format!(
                "the job's processes could not all be followed: {lost}"
            )));
        }
        let owed = u64::from(total).saturating_sub(followed.announced) as usize;
        Ok((active as usize).max(owed).max(followed.held.len()))
    }

    /// Whether everything in the child's job has ended: the job counts
    /// nothing running and every process it ran is signalled (`Members`). A
    /// terminated job ends its processes after `TerminateJobObject` returns,
    /// so this is asked until it holds; it is asked only after the job was
    /// ended, and while the job still counts a process running it is ended
    /// again, so a process started while the first end was sent is ended
    /// too, as on Unix. A child whose assignment failed is alone in its
    /// tree, and its exit was seen before this is asked.
    pub(super) fn tree_ended(_: &Child, tie: &mut Tie) -> io::Result<bool> {
        if !tie.1 {
            return Ok(true);
        }
        // SAFETY: the job handle is open for as long as `tie` lives.
        if active_processes(tie)? > 0 && unsafe { TerminateJobObject((tie.0).0, 1) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(left_running(tie)? == 0)
    }

    fn active_processes(tie: &Tie) -> io::Result<u32> {
        Ok(accounting(tie)?.0)
    }

    /// The processes the job counts as running and those it has ever run.
    fn accounting(tie: &Tie) -> io::Result<(u32, u32)> {
        // SAFETY: an all-zero accounting structure is a valid value.
        let mut accounting: JOBOBJECT_BASIC_ACCOUNTING_INFORMATION = unsafe { std::mem::zeroed() };
        // SAFETY: the job handle is open for as long as `tie` lives and
        // `accounting` is valid for the size passed.
        let queried = unsafe {
            QueryInformationJobObject(
                (tie.0).0,
                JobObjectBasicAccountingInformation,
                (&mut accounting as *mut JOBOBJECT_BASIC_ACCOUNTING_INFORMATION).cast(),
                std::mem::size_of::<JOBOBJECT_BASIC_ACCOUNTING_INFORMATION>() as u32,
                std::ptr::null_mut(),
            )
        };
        if queried == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok((accounting.ActiveProcesses, accounting.TotalProcesses))
    }

    pub(super) fn kill_tree(pid: u32) -> io::Result<()> {
        let root = match Held::open(pid) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
            held => held?,
        };
        // A table that cannot be read still leaves the root ended, and says
        // that what it started was not reached.
        let tree = hold_tree(&root);
        root.end()?;
        let (members, _) = tree?;
        let mut first_error = None;
        for member in &members {
            if let Err(error) = member.end() {
                first_error.get_or_insert(error);
            }
        }
        first_error.map_or(Ok(()), Err)
    }

    pub(super) fn terminate(pid: u32) -> io::Result<()> {
        end(&open_live(pid, PROCESS_TERMINATE)?)
    }

    /// Windows keeps no process group: a terminal's foreground job is named
    /// by its first process, which stands in for the group, so the job is that process and
    /// everything under it. No signal asks a process on another console to
    /// end, so each ends at once, as `terminate` ends one.
    pub(super) fn terminate_group(leader: u32) -> io::Result<super::GroupEnd> {
        let root = match Held::open(leader) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Ok(super::GroupEnd::Gone);
            }
            held => held?,
        };
        // Held before the first end, and a failed read ends nothing: ending
        // the leader alone would leave what it started running with no owner.
        let (members, mut left) = hold_tree(&root)?;
        root.end()?;
        // The job no longer holds the terminal once its leader is down, so a
        // member that would not end is told to the caller, not a failure.
        for member in &members {
            if let Err(error) = member.end() {
                left.push(super::LeftRunning {
                    pid: member.pid,
                    reason: error.to_string(),
                });
            }
        }
        Ok(super::GroupEnd::Ended { left })
    }

    /// A live process held open, so no later process can take its pid while
    /// the handle lives, with when it started.
    struct Held {
        pid: u32,
        process: Owned,
        started: u64,
    }

    impl Held {
        fn open(pid: u32) -> io::Result<Self> {
            let process = open_live(pid, PROCESS_TERMINATE)?;
            let started = started_at(&process)?;
            Ok(Self {
                pid,
                process,
                started,
            })
        }

        /// Ends the process; one whose end has begun has what was asked.
        fn end(&self) -> io::Result<()> {
            end(&self.process)
        }
    }

    /// Every live process under `root`, parents before children, each held
    /// open. The process table keeps the pid a parent had when its child
    /// started and holds no handle, so a row alone could name a later process
    /// that took an ended one's pid. A row is taken as a child only when the
    /// process its pid opens started no earlier than its held parent, and a
    /// second look at the table, read while it is held, still lists it under
    /// that parent; one opened but not matched so is left alone and named
    /// with why. A process started while the tree is read is out of reach.
    fn hold_tree(root: &Held) -> io::Result<(Vec<Held>, Vec<super::LeftRunning>)> {
        let mut members: Vec<Held> = Vec::new();
        let mut left = Vec::new();
        let mut parents = vec![(root.pid, root.started)];
        let mut table = process_table()?;
        for _ in 0..MAX_DEPTH {
            let mut opened = Vec::new();
            for &(pid, parent) in &table {
                let Some(&(_, parent_started)) = parents.iter().find(|(held, _)| *held == parent)
                else {
                    continue;
                };
                if pid == root.pid
                    || pid == parent
                    || members.iter().any(|member| member.pid == pid)
                {
                    continue;
                }
                match Held::open(pid) {
                    // An older process listed under a pid its parent took
                    // later: it is not this tree's.
                    Ok(held) if held.started < parent_started => {}
                    Ok(held) => opened.push((held, parent)),
                    Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                    Err(error) => left.push(super::LeftRunning {
                        pid,
                        reason: format!("it could not be opened to tell it apart: {error}"),
                    }),
                }
            }
            if opened.is_empty() {
                break;
            }
            table = process_table()?;
            parents.clear();
            for (held, parent) in opened {
                match table.iter().find(|(pid, _)| *pid == held.pid) {
                    Some(&(_, listed)) if listed == parent => {
                        parents.push((held.pid, held.started));
                        members.push(held);
                    }
                    Some(_) => left.push(super::LeftRunning {
                        pid: held.pid,
                        reason: "another process took its pid while the tree was read".into(),
                    }),
                    // It ended while held: nothing is left to end.
                    None => {}
                }
            }
            if parents.is_empty() {
                break;
            }
        }
        Ok((members, left))
    }

    /// When the process behind `process` started.
    fn started_at(process: &Owned) -> io::Result<u64> {
        let zero = FILETIME {
            dwLowDateTime: 0,
            dwHighDateTime: 0,
        };
        let (mut created, mut exited, mut kernel, mut user) = (zero, zero, zero, zero);
        // SAFETY: the handle is open and every output is writable.
        let read = unsafe {
            GetProcessTimes(process.0, &mut created, &mut exited, &mut kernel, &mut user)
        };
        if read == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok((u64::from(created.dwHighDateTime) << 32) | u64::from(created.dwLowDateTime))
    }

    /// A process counts until it has ended ([`ended`]), as [`open_live`]
    /// reads it. A wait or a read that fails confirms nothing, so the
    /// process still counts and the failure is logged.
    pub(super) fn is_alive(pid: u32) -> bool {
        match open_waitable(pid, 0) {
            Ok(process) => ended(&process).map_or_else(
                |error| {
                    crate::diagnostic::emit_never_blocking(serde_json::json!({"component": "platform", "kind": "process.alive_unconfirmed", "pid": pid, "error": error.to_string()}));
                    true
                },
                |ended| !ended,
            ),
            // A process of another account refuses the query and exists.
            Err(error) => error.kind() == io::ErrorKind::PermissionDenied,
        }
    }

    pub(super) fn start_time(pid: u32) -> io::Result<u64> {
        started_at(&open_live(pid, PROCESS_QUERY_LIMITED_INFORMATION)?)
    }

    pub(super) fn clock_start(pid: u32) -> io::Result<std::time::SystemTime> {
        /// Seconds from 1601, where Windows counts from, to 1970.
        const TO_UNIX: u64 = 11_644_473_600;
        // A count of 100 ns.
        let units = start_time(pid)?;
        std::time::UNIX_EPOCH
            .checked_add(Duration::from_nanos((units % 10_000_000) * 100))
            .and_then(|time| {
                time.checked_add(Duration::from_secs(
                    (units / 10_000_000).checked_sub(TO_UNIX)?,
                ))
            })
            .ok_or_else(|| io::Error::other("the process started before 1970"))
    }

    pub(super) fn controlling_terminal(_pid: u32) -> io::Result<PathBuf> {
        Err(io::ErrorKind::Unsupported.into())
    }

    pub(super) fn cpu_time(pid: u32) -> io::Result<Duration> {
        let process = open_live(pid, PROCESS_QUERY_LIMITED_INFORMATION)?;
        let zero = FILETIME {
            dwLowDateTime: 0,
            dwHighDateTime: 0,
        };
        let (mut created, mut exited, mut kernel, mut user) = (zero, zero, zero, zero);
        // SAFETY: the handle is open and every output is writable.
        let read = unsafe {
            GetProcessTimes(process.0, &mut created, &mut exited, &mut kernel, &mut user)
        };
        if read == 0 {
            return Err(io::Error::last_os_error());
        }
        // Both are counts of 100 ns.
        let units =
            |time: FILETIME| (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime);
        Ok(Duration::from_nanos(
            units(kernel)
                .saturating_add(units(user))
                .saturating_mul(100),
        ))
    }

    pub(super) fn name_of(pid: u32) -> io::Result<String> {
        let process = open_live(pid, PROCESS_QUERY_LIMITED_INFORMATION)?;
        let mut buffer = [0_u16; 1024];
        let mut length = buffer.len() as u32;
        // SAFETY: the handle is open, and the buffer holds the `length` units
        // the call is told of.
        let named =
            unsafe { QueryFullProcessImageNameW(process.0, 0, buffer.as_mut_ptr(), &mut length) };
        if named == 0 {
            return Err(io::Error::last_os_error());
        }
        let image = String::from_utf16_lossy(&buffer[..length as usize]);
        Ok(image.rsplit('\\').next().unwrap_or(&image).to_owned())
    }

    pub(super) fn cwd_of(_: u32) -> io::Result<PathBuf> {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "Windows reports no working directory for another process",
        ))
    }

    pub(super) fn argv_of(pid: u32) -> io::Result<Vec<String>> {
        let process = open_live(pid, PROCESS_QUERY_LIMITED_INFORMATION)?;
        let argv = crate::windows_process::argv(process.0)?;
        if ended(&process)? {
            return Err(io::ErrorKind::NotFound.into());
        }
        Ok(argv)
    }

    /// The path `pid` was started from, as the system names it.
    pub(super) fn image_path(pid: u32) -> io::Result<PathBuf> {
        use std::os::windows::ffi::OsStringExt;

        let process = open_live(pid, PROCESS_QUERY_LIMITED_INFORMATION)?;
        let mut buffer = vec![0_u16; 32 * 1024];
        let mut length = buffer.len() as u32;
        // SAFETY: the handle is open, and the buffer holds the `length` units
        // the call is told of.
        let named =
            unsafe { QueryFullProcessImageNameW(process.0, 0, buffer.as_mut_ptr(), &mut length) };
        if named == 0 {
            return Err(io::Error::last_os_error());
        }
        buffer.truncate(length as usize);
        Ok(PathBuf::from(std::ffi::OsString::from_wide(&buffer)))
    }

    /// See [`super::running`]: the file at the path each process was
    /// started from.
    pub(super) fn running_file(file: &crate::fs::identity::FileId) -> io::Result<Vec<u32>> {
        let mut found = Vec::new();
        for (pid, _) in process_table()? {
            // The idle and system processes have no image file.
            if pid == 0 || pid == 4 {
                continue;
            }
            let Ok(path) = image_path(pid) else {
                continue;
            };
            if crate::fs::identity::file_id(&path).is_ok_and(|id| id == *file) {
                found.push(pid);
            }
        }
        Ok(found)
    }

    pub(super) fn boot_id() -> io::Result<String> {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "a Windows start time is a time of day, which needs no boot to compare",
        ))
    }

    pub(super) fn boot_time() -> io::Result<std::time::SystemTime> {
        // SAFETY: takes no arguments and cannot fail.
        let since = unsafe { windows_sys::Win32::System::SystemInformation::GetTickCount64() };
        std::time::SystemTime::now()
            .checked_sub(std::time::Duration::from_millis(since))
            .ok_or_else(|| io::Error::other("the machine started before the clock's epoch"))
    }

    pub(super) fn image_of(_: u32) -> io::Result<super::Image> {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "Windows names a process's image by the path it started from, not by its file",
        ))
    }

    pub(super) fn same_account(pid: u32) -> io::Result<bool> {
        crate::fs::private::process_is_current_user(pid)
    }

    pub(super) fn started_by_other_account(pid: u32) -> io::Result<bool> {
        let started = start_time(pid)?;
        let table = process_table()?;
        let (_, parent) = table
            .iter()
            .find(|(candidate, _)| *candidate == pid)
            .ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))?;
        let other = owned_elsewhere(*parent)?;
        // The pid still names the process whose parent was read.
        if start_time(pid)? != started {
            return Err(io::ErrorKind::NotFound.into());
        }
        Ok(other)
    }

    pub(super) fn owned_elsewhere(pid: u32) -> io::Result<bool> {
        match open_live(pid, PROCESS_QUERY_LIMITED_INFORMATION) {
            Ok(_) => Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "the process is readable, so its account is read from it",
            )),
            Err(error) if error.kind() == io::ErrorKind::PermissionDenied => {
                crate::fs::private::process_owned_elsewhere(pid)
            }
            Err(error) => Err(error),
        }
    }

    pub(super) fn descends_listed(pid: u32, ancestor: u32) -> io::Result<bool> {
        let table = process_table()?;
        let mut current = pid;
        for _ in 0..=super::MAX_DEPTH {
            if current == ancestor {
                return Ok(true);
            }
            if current <= 4 {
                return Ok(false);
            }
            let Some((_, parent)) = table.iter().find(|(candidate, _)| *candidate == current)
            else {
                return Ok(false);
            };
            if *parent == current || *parent == 0 {
                return Ok(false);
            }
            // Read where both can be: a parent that started after its child
            // is a later process holding an ended parent's pid.
            if let (Ok(child), Ok(parent_started)) = (start_time(current), start_time(*parent))
                && parent_started > child
            {
                return Ok(false);
            }
            current = *parent;
        }
        Err(io::Error::other("the ancestry is deeper than a walk reads"))
    }

    pub(super) fn set_output_aside(_: &Path, _: &Path, _: u64) -> io::Result<bool> {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "Windows starts no login agent with its output appended to a file",
        ))
    }

    /// A pane's console keeps typed keys as input events for the program,
    /// with no line discipline that could drop part of a line.
    pub(super) fn line_input(pid: u32) -> io::Result<super::LineInput> {
        start_time(pid).map(|_| super::LineInput::Console)
    }

    pub(super) fn rss(pid: u32) -> io::Result<u64> {
        let process = open_live(pid, PROCESS_QUERY_LIMITED_INFORMATION)?;
        // SAFETY: an all-zero counter structure is a valid value.
        let mut counters: PROCESS_MEMORY_COUNTERS = unsafe { std::mem::zeroed() };
        counters.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
        // SAFETY: the handle is open and `counters` is valid for `cb` bytes.
        let read = unsafe { K32GetProcessMemoryInfo(process.0, &mut counters, counters.cb) };
        if read == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(counters.WorkingSetSize as u64)
    }

    pub(super) fn parent_of(pid: u32) -> io::Result<u32> {
        let started = start_time(pid)?;
        let table = process_table()?;
        let (_, parent) = table
            .iter()
            .find(|(candidate, _)| *candidate == pid)
            .ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))?;
        // The table keeps the pid the parent had when the child started. A
        // parent that has exited, or whose pid another process now holds (it
        // started after the child), is not shown.
        match start_time(*parent) {
            Ok(parent_started) if parent_started <= started => Ok(*parent),
            Ok(_) => Err(io::Error::other("the parent pid was reused")),
            Err(error) => Err(error),
        }
    }

    /// `(pid, parent pid)` for every process, from one snapshot.
    fn process_table() -> io::Result<Vec<(u32, u32)>> {
        // SAFETY: a plain call; the invalid handle value is the failure.
        let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
        if snapshot == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        let snapshot = Owned(snapshot);
        // SAFETY: an all-zero entry with `dwSize` set is what the API wants.
        let mut entry: PROCESSENTRY32W = unsafe { std::mem::zeroed() };
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut table = Vec::new();
        // SAFETY: `entry` is valid for the size it declares.
        let mut more = unsafe { Process32FirstW(snapshot.0, &mut entry) } != 0;
        while more {
            table.push((entry.th32ProcessID, entry.th32ParentProcessID));
            // SAFETY: as for the first call.
            more = unsafe { Process32NextW(snapshot.0, &mut entry) } != 0;
        }
        let error = io::Error::last_os_error();
        if error.raw_os_error() != Some(windows_sys::Win32::Foundation::ERROR_NO_MORE_FILES as i32)
        {
            return Err(error);
        }
        Ok(table)
    }

    /// The parent column of a Windows process table is the pid at the time the
    /// child started, and the parent may have exited and its pid been reused
    /// since: a child that started before its "parent" is not its child.
    pub(super) struct Walk {
        table: Vec<(u32, u32)>,
    }

    impl Walk {
        pub(super) fn new() -> io::Result<Self> {
            Ok(Self {
                table: process_table()?,
            })
        }

        /// A shell is idle only after every listed child's identity has
        /// been checked. An exited child is absent, an unreadable one is
        /// unknown, and a child older than this parent belongs to an old
        /// holder of its pid.
        pub(super) fn child_identities(&self, pid: u32) -> io::Result<Vec<io::Result<(u32, u64)>>> {
            let parent_started = start_time(pid)?;
            let mut children = Vec::new();
            for &(child, parent) in &self.table {
                if parent != pid {
                    continue;
                }
                match start_time(child) {
                    Ok(started) if started >= parent_started => children.push(Ok((child, started))),
                    Ok(_) => {}
                    Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                    Err(error) => children.push(Err(error)),
                }
            }
            Ok(children)
        }

        /// A row whose start, or whose parent's, cannot be read is no child:
        /// it cannot be told from a later process holding an ended one's pid.
        pub(super) fn children_of(&mut self, pid: u32) -> Vec<u32> {
            self.child_identities(pid)
                .unwrap_or_default()
                .into_iter()
                .filter_map(Result::ok)
                .map(|(pid, _)| pid)
                .collect()
        }
    }

    #[cfg(test)]
    mod tests {
        use windows_sys::Win32::System::SystemServices::JOB_OBJECT_MSG_EXIT_PROCESS;
        use windows_sys::Win32::System::Threading::{CreateEventW, SetEvent};

        use super::*;

        /// A member that ended on its own after it was held, as one often
        /// does once its leader is down, refuses `TerminateProcess` with
        /// access denied; it has what was asked, so it is no failure.
        #[test]
        fn ending_a_held_process_that_has_already_ended_is_done() {
            let mut child = Command::new("cmd")
                .args(["/c", "pause"])
                .stdin(std::process::Stdio::piped())
                .stdout(std::process::Stdio::null())
                .spawn()
                .unwrap();
            let held = Held::open(child.id()).unwrap();
            child.kill().unwrap();
            child.wait().unwrap();
            held.end().unwrap();
        }

        /// A job of this process's own, with nothing in it.
        fn empty_job() -> Owned {
            // SAFETY: attributes and name may be null.
            let job = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
            assert!(!job.is_null(), "{}", io::Error::last_os_error());
            Owned(job)
        }

        /// Notices of the test's own, which no thread reads.
        fn own_notices() -> &'static Notices {
            Box::leak(Box::new(Notices::open().unwrap()))
        }

        /// Once its notices stop being read, a job followed before answers
        /// every question about its end with why, and no job joins after,
        /// whichever side of the stop it asked from.
        #[test]
        fn a_job_followed_before_the_notices_stopped_answers_why_and_none_joins_after() {
            let notices = own_notices();
            let before = empty_job();
            let members = Members::follow_on(notices, &before).unwrap();
            notices.stop("the test stopped them".into());
            let refused = Members::follow_on(notices, &empty_job())
                .err()
                .expect("a job joins notices that are no longer read");
            assert!(
                refused.to_string().contains("the test stopped them"),
                "{refused}"
            );
            assert!(
                lock(&notices.registry).jobs.len() == 1,
                "the refused job was registered"
            );
            let tie = Tie(before, true, None, members);
            let answer = left_running(&tie).unwrap_err();
            assert!(
                answer.to_string().contains("the test stopped them"),
                "{answer}"
            );
            assert!(
                lock(&tie.3.followed).lost.is_some(),
                "the followed job was not told"
            );
        }

        /// The jobs followed at once have a cap: one more child is refused
        /// at its start, and one that ends frees its place.
        #[test]
        fn a_child_past_the_followed_jobs_cap_is_refused_and_an_ended_one_frees_its_place() {
            let notices = own_notices();
            let jobs: Vec<Owned> = (0..JOB_LIMIT).map(|_| empty_job()).collect();
            let mut followed: Vec<Members> = jobs
                .iter()
                .map(|job| Members::follow_on(notices, job).unwrap())
                .collect();
            let extra = empty_job();
            let refused = Members::follow_on(notices, &extra)
                .err()
                .expect("a job past the cap was followed");
            assert!(
                refused.to_string().contains(&JOB_LIMIT.to_string()),
                "{refused}"
            );
            followed.pop();
            Members::follow_on(notices, &extra).unwrap();
        }

        /// An event the test sets, standing in for a held process: the
        /// notices read only whether its object is signalled.
        fn object(signalled: bool) -> Owned {
            // SAFETY: attributes and name may be null; manual reset.
            let event = unsafe {
                CreateEventW(std::ptr::null(), 1, i32::from(signalled), std::ptr::null())
            };
            assert!(!event.is_null(), "{}", io::Error::last_os_error());
            Owned(event)
        }

        /// Held processes are checked in turn: one slow to end, held
        /// before, holds up no ended one behind it, and an ended one whose
        /// exit notice never came is let go within one turn of them all.
        #[test]
        fn an_ended_process_is_let_go_behind_one_slow_to_end_without_its_exit_notice() {
            let mut followed = Followed {
                job: empty_job(),
                announced: 0,
                held: HashMap::new(),
                turns: VecDeque::new(),
                lost: None,
            };
            let slow = object(false);
            // Setting it later stands for the slow process ending.
            let slow_handle = slow.0;
            followed.keep(1, slow);
            followed.keep(2, object(false));
            followed.keep(3, object(false));
            followed.keep(4, object(true));
            // Only the slow one's exit is announced, over and over.
            for _ in 0..followed.held.len().div_ceil(CHECKS_PER_NOTICE) {
                followed.notice(JOB_OBJECT_MSG_EXIT_PROCESS, 1);
            }
            let mut held: Vec<u32> = followed.held.keys().copied().collect();
            held.sort_unstable();
            assert_eq!(held, [1, 2, 3], "the ended process is still held");
            assert_eq!(followed.turns.len(), 3);
            // SAFETY: the event is still held open by `followed`.
            assert!(unsafe { SetEvent(slow_handle) } != 0);
            for _ in 0..followed.held.len().div_ceil(CHECKS_PER_NOTICE) {
                followed.notice(JOB_OBJECT_MSG_EXIT_PROCESS, 1);
            }
            assert!(!followed.held.contains_key(&1), "the slow one stayed held");
            assert!(followed.lost.is_none(), "{:?}", followed.lost);
        }
    }
}

#[cfg(all(test, unix))]
mod owner_watch_tests {
    use std::io::Read;
    use std::os::fd::IntoRawFd;
    use std::os::unix::net::UnixStream;
    use std::sync::atomic::Ordering;
    use std::sync::mpsc;
    use std::time::Duration;

    use super::sys;

    /// Limit for a wait on something that should already have happened; it
    /// only ends a hang and is not what the test measures.
    const HANG_LIMIT: Duration = Duration::from_secs(30);

    /// Closing a watch ends its reader by the wake, whatever the owner's end
    /// is doing: the owner stays connected and silent, so neither an end of
    /// stream nor a timeout can be what ends the reader (#446).
    #[test]
    fn closing_the_watch_wakes_a_reader_that_is_waiting_on_a_silent_owner() {
        for round in 0..2 {
            let (child_end, mut owner_end) = UnixStream::pair().unwrap();
            let before = sys::POLLING.load(Ordering::SeqCst);
            let watch = sys::watch_owner(child_end.into_raw_fd().to_string().into())
                .unwrap_or_else(|error| panic!("round {round}: {error}"));
            // The watch acknowledges itself on the owner's end.
            let mut ack = [0_u8; 1];
            owner_end.read_exact(&mut ack).unwrap();
            assert_eq!(&ack, b"R");
            // The order is the test's: the reader is in its poll before the
            // watch closes.
            let hang = std::time::Instant::now() + HANG_LIMIT;
            while sys::POLLING.load(Ordering::SeqCst) == before {
                assert!(std::time::Instant::now() < hang, "the reader never polled");
                std::thread::yield_now();
            }
            let (closed, hear) = mpsc::channel();
            std::thread::spawn(move || {
                closed.send(watch.close()).unwrap();
            });
            hear.recv_timeout(HANG_LIMIT)
                .expect("closing the watch never returned")
                .expect("the watch closes cleanly");
            // The owner end lived through the close, and the slot is free for
            // the next watch in this process (the second round).
            drop(owner_end);
        }
    }
}

#[cfg(test)]
mod run_cleanup_tests {
    use super::*;

    const ROLE: &str = "HIDE_PLATFORM_CLEANUP_TEST_LIFETIME_MS";

    /// The child of the tests below: it ends on its own after the lifetime
    /// it is given, which is longer than one poll interval.
    #[test]
    #[allow(clippy::disallowed_methods)] // the child sleeps to stay alive
    fn child_role() {
        if let Ok(lifetime) = std::env::var(ROLE) {
            std::thread::sleep(Duration::from_millis(lifetime.parse().unwrap()));
        }
    }

    fn child(lifetime_ms: u64) -> OwnedChild {
        OwnedChild::spawn(
            Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "process::run_cleanup_tests::child_role",
                    "--test-threads=1",
                ])
                .env(ROLE, lifetime_ms.to_string())
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null()),
        )
        .unwrap()
    }

    #[test]
    fn an_exit_that_comes_after_one_poll_interval_is_still_confirmed() {
        let mut child = child(300);
        confirm_end(&mut child, END_UNCONFIRMED_AFTER).unwrap();
        assert!(child.try_wait().unwrap().is_some());
    }

    #[test]
    fn a_child_still_running_when_the_end_is_given_up_is_left_to_the_caller() {
        let mut child = child(30_000);
        let error = confirm_end(&mut child, Duration::from_millis(100)).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::TimedOut, "{error}");
        assert!(
            child.try_wait().unwrap().is_none(),
            "the child is retained, not reaped"
        );
        child.kill_tree().unwrap();
        child.wait().unwrap();
    }
}
