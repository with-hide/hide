//! The `CODEX_HOME` each app-server runs under, and the sweep that releases
//! the private ones an owner could not.
//!
//! `Drop` removes a private home on every exit path the owner survives. A
//! `kill -9` is the one it does not, so the next owner to start removes the
//! homes whose owner pid is gone. The sweep only touches directories this
//! module named.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use hide_platform::fs::link;
use hide_platform::process::is_alive as pid_alive;

use crate::log::AiLogEvent;
use crate::{AiError, AiLogSink, ProviderId};

const PREFIX: &str = "hide-ai-codex-home-";

/// At most this many homes are removed per sweep, so one start never spends
/// long on a backlog (344 dead owners' homes on one machine on 2026-09-28);
/// the next start continues where this one stopped.
const SWEEP_LIMIT: usize = 32;

/// Where one app-server keeps its state, `CODEX_HOME`.
pub(crate) enum CodexHome {
    /// Hide's own owner-only directory, holding nothing but a link to the
    /// account's `auth.json`. It carries no `config.toml`, so nothing the
    /// user configured reaches the app-server, and it is removed when the
    /// session ends. The credential file itself is only referenced, never
    /// read.
    Private(PathBuf),
    /// The account's own folder, taken only when this account may not make
    /// a link to a file (Windows without Developer Mode or the privilege to
    /// create symbolic links, error 1314; with-hide/hide#2531). The
    /// app-server then reads the user's `config.toml`, so the session
    /// switches off what Hide must not start (`codex.rs`). Hide makes
    /// nothing in it and removes nothing from it.
    Account(PathBuf),
}

/// The value a child of the backend's item reads for a variable.
pub(crate) type Variable<'a> = &'a dyn Fn(&str) -> Option<std::ffi::OsString>;

impl CodexHome {
    /// A home signed in as the account `variable` names (an item's own
    /// `CODEX_HOME`, else this process's; PRD agent-profiles-phase2 D-07):
    /// a private one linking that account's `auth.json`, or the account's
    /// own folder when the system refuses this account a link to a file.
    /// Any other failure leaves the provider unavailable, so no fault but
    /// that one makes the app-server read the user's configuration.
    pub(crate) fn create(variable: Variable<'_>) -> Result<Self, AiError> {
        let account =
            source_codex_dir(variable).map_err(|kind| home_unavailable("account", kind))?;
        let dir = std::env::temp_dir().join(format!(
            "{PREFIX}{}-{}",
            std::process::id(),
            unique_suffix()
        ));
        create_private_dir(&dir).map_err(|kind| home_unavailable("mkdir", kind))?;
        let home = Self::Private(dir);
        match link::create_link(&account.join("auth.json"), &home.path().join("auth.json")) {
            Ok(()) => Ok(home),
            // Dropping the private home removes the empty folder.
            Err(error) if link::needs_privilege(&error) => Ok(Self::Account(account)),
            Err(error) => Err(home_unavailable("symlink", error.kind())),
        }
    }

    /// The folder the app-server is given as `CODEX_HOME`.
    pub(crate) fn path(&self) -> &Path {
        match self {
            Self::Private(path) | Self::Account(path) => path,
        }
    }
}

impl Drop for CodexHome {
    fn drop(&mut self) {
        if let Self::Private(path) = self {
            let _ = std::fs::remove_dir_all(path);
        }
    }
}

/// Sweeps the temporary directory for homes of dead owners on a thread of its
/// own, so the caller (a backend being built, possibly under someone else's
/// lock) never waits on the filesystem. The thread is detached: a process that
/// exits mid-sweep leaves the rest for the next start, which is safe because
/// a removal that already happened is simply not found again.
pub(crate) fn spawn_sweep(sink: Arc<dyn AiLogSink>) {
    let thread_sink = Arc::clone(&sink);
    let spawned = std::thread::Builder::new()
        .name("hide-ai-codex-home-sweep".to_owned())
        .spawn(move || {
            let report = sweep(&std::env::temp_dir(), SWEEP_LIMIT);
            log_sweep(report, thread_sink.as_ref());
        });
    if let Err(error) = spawned {
        let mut event = AiLogEvent::new("ai.codex_home.sweep_failed");
        event.provider = Some(ProviderId::CODEX);
        event.detail = Some(format!("stage=thread;kind={}", error.kind()));
        sink.log(event);
    }
}

#[derive(Debug, Default, PartialEq)]
struct SweepReport {
    removed: usize,
    bytes: u64,
    /// Dead owners' homes that could not be removed.
    failed: usize,
    /// Directory listing errors. The listing stops at the first one, so a
    /// nonzero count means the rest of the temporary directory went unswept.
    unreadable: usize,
    /// The kind of the first removal or read error, so a `failed` count that
    /// repeats every start says why.
    first_error: Option<std::io::ErrorKind>,
    /// More dead owners' homes were left than the limit allowed removing.
    capped: bool,
}

impl SweepReport {
    fn record_error(&mut self, kind: std::io::ErrorKind) {
        self.first_error.get_or_insert(kind);
    }
}

fn log_sweep(report: Result<SweepReport, std::io::ErrorKind>, sink: &dyn AiLogSink) {
    let mut event = match report {
        Ok(SweepReport {
            removed: 0,
            failed: 0,
            unreadable: 0,
            ..
        }) => return,
        Ok(report) => {
            let mut detail = format!(
                "removed={};bytes={};failed={};unreadable={};capped={}",
                report.removed, report.bytes, report.failed, report.unreadable, report.capped
            );
            if let Some(kind) = report.first_error {
                detail.push_str(&format!(";first_error={kind}"));
            }
            let mut event = AiLogEvent::new("ai.codex_home.swept");
            event.detail = Some(detail);
            event
        }
        Err(kind) => {
            let mut event = AiLogEvent::new("ai.codex_home.sweep_failed");
            event.detail = Some(format!("stage=read_dir;kind={kind}"));
            event
        }
    };
    event.provider = Some(ProviderId::CODEX);
    sink.log(event);
}

/// Removes up to `limit` homes under `root` whose owner pid is no longer
/// alive. A live pid keeps its homes even when the pid was reused by an
/// unrelated process: keeping a dead owner's directory costs disk, deleting a
/// live owner's breaks its app-server. A name that does not parse, anything
/// that is not a plain directory, and a directory another user owns are left
/// alone.
fn sweep(root: &Path, limit: usize) -> Result<SweepReport, std::io::ErrorKind> {
    let mut report = SweepReport::default();
    let entries = std::fs::read_dir(root).map_err(|error| error.kind())?;
    for entry in entries {
        let entry = match entry {
            Ok(entry) => entry,
            Err(error) => {
                report.unreadable += 1;
                report.record_error(error.kind());
                continue;
            }
        };
        let Some(pid) = entry.file_name().to_str().and_then(owner_pid) else {
            continue;
        };
        let path = entry.path();
        if !is_own_directory(&path) || pid_alive(pid) {
            continue;
        }
        if report.removed + report.failed >= limit {
            report.capped = true;
            break;
        }
        let bytes = tree_bytes(&path);
        match std::fs::remove_dir_all(&path) {
            Ok(()) => {
                report.removed += 1;
                report.bytes += bytes;
            }
            // Another owner's sweep got there first.
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => {
                report.failed += 1;
                report.record_error(error.kind());
            }
        }
    }
    Ok(report)
}

/// The owner pid encoded in `hide-ai-codex-home-<pid>-<nanos>`, or `None`
/// for any name this module did not produce.
fn owner_pid(name: &str) -> Option<u32> {
    let (pid, nanos) = name.strip_prefix(PREFIX)?.split_once('-')?;
    let all_digits = |part: &str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
    if !all_digits(pid) || !all_digits(nanos) {
        return None;
    }
    pid.parse().ok().filter(|pid| *pid != 0)
}

fn is_own_directory(path: &Path) -> bool {
    // `symlink_metadata`, so a symlink carrying the prefix is never followed.
    std::fs::symlink_metadata(path).is_ok_and(|meta| meta.is_dir())
        && hide_platform::fs::private::owned_by_current_user(path).unwrap_or(false)
}

/// The bytes a home holds, for the log line. Symlinks are counted as
/// themselves and never followed, so the user's `auth.json` is not measured.
fn tree_bytes(path: &Path) -> u64 {
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return 0;
    };
    if !meta.is_dir() {
        return meta.len();
    }
    std::fs::read_dir(path)
        .map(|entries| {
            entries
                .flatten()
                .map(|entry| tree_bytes(&entry.path()))
                .sum()
        })
        .unwrap_or(0)
}

fn home_unavailable(stage: &str, kind: std::io::ErrorKind) -> AiError {
    AiError::ProviderUnavailable(format!("codex_home_unavailable:{stage}:{kind}"))
}

/// The directory the user's real `auth.json` lives in: Codex's own folder as
/// the item runs it (`CODEX_HOME` as `variable` reads it, or `~/.codex`),
/// the account as those variables move it (`hide_agent_adapter::resolve`). A
/// relative `CODEX_HOME` leaves the home unavailable rather than linking a
/// path Codex would read against another folder.
fn source_codex_dir(variable: Variable<'_>) -> Result<PathBuf, std::io::ErrorKind> {
    use hide_agent_adapter::{AccountPath, NodeEnv, Profile, Refusal};
    let codex = hide_agent_adapter::AgentId::Codex.adapter();
    let node = NodeEnv::new(hide_platform::host::home_dir().ok())
        .with_account_variables(codex.account_rule(), variable);
    codex
        .resolve(&Profile::builtin_default(codex.id), &node)
        .map_err(|refusal| match refusal {
            Refusal::NoAccountHome => std::io::ErrorKind::NotFound,
            _ => std::io::ErrorKind::InvalidInput,
        })
        .map(|account| {
            account
                .path(AccountPath::State)
                .expect("Codex declares its own folder")
                .to_path_buf()
        })
}

/// What an account's configuration gives a session started with no model or
/// effort named; each is `None` where it names none.
#[derive(Default)]
pub(crate) struct Configured {
    pub model: Option<String>,
    pub effort: Option<String>,
}

/// What the `config.toml` of the account `variable` names gives a session
/// started with none: its `model` and its `model_reasoning_effort`, neither
/// when there is no file. An error when the file cannot be read as Codex's,
/// or when the `profile` it selects names either: Codex refuses such a file
/// (codex-cli 0.179.0, 2026-12-24) or reads it by a version Hide does not
/// know here, so what a session runs is not known.
pub(crate) fn configured(variable: Variable<'_>) -> Result<Configured, std::io::ErrorKind> {
    let text = match std::fs::read_to_string(source_codex_dir(variable)?.join("config.toml")) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(Configured::default());
        }
        Err(error) => return Err(error.kind()),
    };
    let config: toml::Table = text.parse().map_err(|_| std::io::ErrorKind::InvalidData)?;
    let of = |table: &toml::Table, key: &str| Some(table.get(key)?.as_str()?.to_owned());
    let read = |table: &toml::Table| Configured {
        model: of(table, "model"),
        effort: of(table, "model_reasoning_effort"),
    };
    let selected = config
        .get("profile")
        .and_then(toml::Value::as_str)
        .and_then(|name| config.get("profiles")?.get(name)?.as_table())
        .map(read);
    match selected {
        Some(Configured {
            model: None,
            effort: None,
        })
        | None => Ok(read(&config)),
        Some(_) => Err(std::io::ErrorKind::InvalidData),
    }
}

fn unique_suffix() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0)
}

fn create_private_dir(dir: &Path) -> Result<(), std::io::ErrorKind> {
    hide_platform::fs::private::create_dir(dir).map_err(|error| error.kind())
}

/// Which home an account gets, on every system: the answer to expect comes
/// from asking the system for a link to a file directly, never from the code
/// under test, so the test holds on an account that may link (Unix, an
/// elevated or Developer Mode Windows account) and on one that may not.
#[cfg(test)]
mod create_tests {
    use super::*;

    /// Held by every test here that makes a home: one test counts this
    /// process's homes before and after its call, so a home another test
    /// makes on a parallel thread of the same process (`cargo test`) would
    /// read as one its call left behind.
    static HOMES: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn homes_alone() -> std::sync::MutexGuard<'static, ()> {
        HOMES
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// An account folder signed in: `auth.json` is a file, so a link to it
    /// is a link to a file on Windows.
    fn account() -> tempfile::TempDir {
        let account = tempfile::tempdir().expect("an account folder is creatable");
        std::fs::write(account.path().join("auth.json"), b"{}").expect("credential writes");
        account
    }

    /// Whether this account may make a link to a file, asked of the system.
    fn may_link_a_file() -> bool {
        let probe = tempfile::tempdir().expect("a probe folder is creatable");
        let target = probe.path().join("target");
        std::fs::write(&target, b"x").expect("target writes");
        #[cfg(unix)]
        let made = std::os::unix::fs::symlink(&target, probe.path().join("link"));
        #[cfg(windows)]
        let made = std::os::windows::fs::symlink_file(&target, probe.path().join("link"));
        match made {
            Ok(()) => true,
            // ERROR_PRIVILEGE_NOT_HELD: no privilege and no Developer Mode.
            Err(error) if error.raw_os_error() == Some(1314) => false,
            Err(error) => panic!("the probe link failed for another reason: {error}"),
        }
    }

    #[test]
    fn an_account_that_may_link_gets_a_private_home_else_its_own_folder() {
        let _alone = homes_alone();
        let account = account();
        let codex_home = account.path().as_os_str().to_owned();
        let home = CodexHome::create(&|name| (name == "CODEX_HOME").then(|| codex_home.clone()))
            .expect("a home is made either way");
        if may_link_a_file() {
            let CodexHome::Private(path) = &home else {
                panic!("an account that may link runs in a private home");
            };
            let entries: Vec<_> = std::fs::read_dir(path)
                .expect("the private home is readable")
                .map(|entry| entry.expect("entry").file_name())
                .collect();
            assert_eq!(
                entries,
                ["auth.json"],
                "the private home holds the link alone"
            );
            assert!(link::is_link_to(
                &path.join("auth.json"),
                &account.path().join("auth.json")
            ));
            let path = path.clone();
            drop(home);
            assert!(!path.exists(), "the private home goes with its session");
        } else {
            let CodexHome::Account(path) = &home else {
                panic!("an account the system refuses a link runs in its own folder");
            };
            assert_eq!(path, account.path());
            drop(home);
        }
        let left: Vec<_> = std::fs::read_dir(account.path())
            .expect("the account folder is readable")
            .map(|entry| entry.expect("entry").file_name())
            .collect();
        assert_eq!(
            left,
            ["auth.json"],
            "nothing is made in or removed from the account"
        );
    }

    /// A link the system refuses for any reason but the privilege, here a
    /// target longer than the system's longest path (`ENAMETOOLONG`), is a
    /// fault, not a reason to read the user's configuration.
    #[cfg(unix)]
    #[test]
    fn a_link_refused_for_another_reason_leaves_the_provider_unavailable() {
        let long = std::path::PathBuf::from("/")
            .join("a".repeat(250))
            .join("b".repeat(250));
        let too_long = (0..20).fold(long, |path, _| path.join("c".repeat(250)));
        let _alone = homes_alone();
        let before = private_homes_of_this_process();
        let refused = CodexHome::create(&|name| {
            (name == "CODEX_HOME").then(|| too_long.as_os_str().to_owned())
        });
        match refused {
            Err(AiError::ProviderUnavailable(reason)) => {
                assert!(
                    reason.starts_with("codex_home_unavailable:symlink:"),
                    "{reason}"
                );
            }
            Err(other) => panic!("{other:?}"),
            Ok(home) => panic!("a home was made: {}", home.path().display()),
        }
        assert_eq!(
            private_homes_of_this_process(),
            before,
            "the refused home was removed"
        );
    }

    #[cfg(unix)]
    fn private_homes_of_this_process() -> Vec<std::ffi::OsString> {
        let own = format!("{PREFIX}{}-", std::process::id());
        let mut homes: Vec<_> = std::fs::read_dir(std::env::temp_dir())
            .expect("the temporary folder is readable")
            .filter_map(Result::ok)
            .map(|entry| entry.file_name())
            .filter(|name| name.to_string_lossy().starts_with(&own))
            .collect();
        homes.sort();
        homes
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    /// A fixture root of its own, so the sweep under test never sees the
    /// real temporary directory.
    fn root(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!(
            "hide-ai-sweep-{name}-{}-{}",
            std::process::id(),
            unique_suffix()
        ));
        std::fs::create_dir_all(&root).expect("a fixture root is creatable");
        root
    }

    /// A pid no process has: a child that has exited and been reaped.
    fn dead_pid() -> u32 {
        let mut child = std::process::Command::new("true")
            .spawn()
            .expect("`true` starts");
        let pid = child.id();
        child.wait().expect("`true` is reaped");
        pid
    }

    /// A home as an app-server leaves it: state files beside an `auth.json`
    /// symlink pointing at a credential outside the home.
    fn home(root: &Path, name: &str, credential: &Path) -> PathBuf {
        let home = root.join(name);
        std::fs::create_dir_all(home.join("shell_snapshots")).expect("home is creatable");
        std::fs::write(home.join("models_cache.json"), vec![b'x'; 1000]).expect("state writes");
        std::fs::write(home.join("shell_snapshots/one"), vec![b'x'; 24]).expect("state writes");
        std::os::unix::fs::symlink(credential, home.join("auth.json")).expect("symlink");
        home
    }

    #[test]
    fn a_dead_owners_home_is_removed_and_its_credential_survives() {
        let root = root("dead");
        let credential = root.join("auth.json");
        std::fs::write(&credential, b"{}").expect("credential writes");
        let home = home(&root, &format!("{PREFIX}{}-1", dead_pid()), &credential);

        let report = sweep(&root, SWEEP_LIMIT).expect("the root is readable");

        assert!(!home.exists());
        assert!(credential.exists(), "the symlink target is never followed");
        assert_eq!(report.removed, 1);
        assert!(report.bytes >= 1024, "state files are counted: {report:?}");
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn a_live_owners_home_and_foreign_names_are_kept() {
        let root = root("kept");
        let credential = root.join("auth.json");
        std::fs::write(&credential, b"{}").expect("credential writes");
        let dead = dead_pid();
        let kept = [
            format!("{PREFIX}{}-1", std::process::id()),
            format!("{PREFIX}{dead}"),
            format!("{PREFIX}{dead}-1-extra"),
            format!("{PREFIX}x{dead}-1"),
            format!("{PREFIX}0-1"),
            format!("hide-ai-codex-{dead}-1"),
        ];
        for name in &kept {
            home(&root, name, &credential);
        }
        let file = root.join(format!("{PREFIX}{dead}-2"));
        std::fs::write(&file, b"not a directory").expect("file writes");
        let elsewhere = root.join("elsewhere");
        std::fs::create_dir(&elsewhere).expect("target is creatable");
        let link = root.join(format!("{PREFIX}{dead}-3"));
        std::os::unix::fs::symlink(&elsewhere, &link).expect("symlink");

        let report = sweep(&root, SWEEP_LIMIT).expect("the root is readable");

        for name in &kept {
            assert!(root.join(name).exists(), "{name} is kept");
        }
        assert!(file.exists());
        assert!(link.symlink_metadata().is_ok() && elsewhere.exists());
        assert_eq!(report, SweepReport::default());
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn a_home_whose_pid_belongs_to_another_user_is_kept() {
        let root = root("eperm");
        let credential = root.join("auth.json");
        // SAFETY: `getuid` has no preconditions and cannot fail.
        if unsafe { libc::getuid() } == 0 {
            return; // root may signal pid 1, so `kill` would not answer EPERM.
        }
        // pid 1 is root's, so `kill` answers EPERM for anyone else: a process
        // exists, so its homes are not ours to judge.
        let home = home(&root, &format!("{PREFIX}1-1"), &credential);

        let report = sweep(&root, SWEEP_LIMIT).expect("the root is readable");

        assert!(pid_alive(1));
        assert!(home.exists());
        assert_eq!(report, SweepReport::default());
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn a_home_that_cannot_be_removed_is_logged_with_its_error_kind() {
        use std::os::unix::fs::PermissionsExt;
        // SAFETY: `getuid` has no preconditions and cannot fail.
        if unsafe { libc::getuid() } == 0 {
            return; // root removes a read-only directory's entries anyway.
        }
        let root = root("failed");
        let credential = root.join("auth.json");
        let home = home(&root, &format!("{PREFIX}{}-1", dead_pid()), &credential);
        let locked = home.join("shell_snapshots");
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o500)).expect("chmod");

        let report = sweep(&root, SWEEP_LIMIT);
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o700)).ok();
        let recorder = Recorder::default();
        log_sweep(report, &recorder);

        let events = recorder.0.lock().expect("recorder lock");
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].event, "ai.codex_home.swept");
        let detail = events[0].detail.as_deref().unwrap_or_default();
        assert!(
            detail.contains("removed=0;") && detail.contains("failed=1;"),
            "{detail}"
        );
        assert!(
            detail.ends_with(";first_error=permission denied"),
            "{detail}"
        );
        std::fs::remove_dir_all(&root).ok();
    }

    #[derive(Default)]
    struct Recorder(std::sync::Mutex<Vec<AiLogEvent>>);

    impl AiLogSink for Recorder {
        fn log(&self, event: AiLogEvent) {
            self.0.lock().expect("recorder lock").push(event);
        }
    }

    #[test]
    fn one_sweep_removes_at_most_the_limit() {
        let root = root("limit");
        let credential = root.join("auth.json");
        let dead = dead_pid();
        for nanos in 0..3 {
            home(&root, &format!("{PREFIX}{dead}-{nanos}"), &credential);
        }

        let first = sweep(&root, 2).expect("the root is readable");
        let second = sweep(&root, 2).expect("the root is readable");

        assert_eq!((first.removed, first.capped), (2, true));
        assert_eq!((second.removed, second.capped), (1, false));
        std::fs::remove_dir_all(&root).ok();
    }
}
