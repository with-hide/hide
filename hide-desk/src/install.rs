//! Putting an adapter's pinned package in place when Desk is turned on
//! (PRD Desk D-58, D-80), for each agent Desk speaks to through its vendor's
//! adapter.
//!
//! `npm ci` installs exactly the lock in `contracts/desk-adapters/<id>/`,
//! every package checked against its integrity, into a staging folder that
//! is renamed into place only once the program is there, so a failed or
//! interrupted install leaves nothing that looks installed and the next
//! try (`다시 받기`, or Desk turned on again) starts over. What is installed
//! needs no network until a build pins another version or another lock. A
//! dependency's fix moves the lock and not the adapter's version, so an
//! install's folder is named by both, and builds that pin different locks and
//! share the account's folder each keep their own.
//! Node 22 or later and npm come from the account's `PATH`: Hide does not
//! fetch Node.

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::{Duration, SystemTime};

use hide_platform::process;
use hide_platform::programs::Program;
use sha2::{Digest, Sha256};

use crate::adapter::{AdapterId, Pin};

/// The oldest Node the adapters run on.
pub const MIN_NODE_MAJOR: u32 = 22;
/// How long one install may take.
pub const INSTALL_DEADLINE: Duration = Duration::from_secs(10 * 60);
const VERSION_DEADLINE: Duration = Duration::from_secs(20);
/// The lock an install is made from, which stays in its folder.
const LOCK: &str = "package-lock.json";
/// Written last into a finished install; its time is when a build last found
/// the install in place.
const DONE: &str = ".hide-installed";
/// How long another build's install stays with no build finding it in place.
const UNUSED_FOR: Duration = Duration::from_secs(7 * 24 * 60 * 60);

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum InstallError {
    /// No `node` on the account's `PATH`.
    NodeMissing,
    /// `node` is older than [`MIN_NODE_MAJOR`]; the version it reported.
    NodeTooOld(String),
    NpmMissing,
    /// Another install of the same adapter is running.
    Busy,
    /// The install ran and failed; the last line npm wrote.
    Failed(String),
    /// The install was stopped (Desk turned off, or its worker ended) and
    /// left nothing behind.
    Stopped,
}

/// The folder one adapter version is installed in from one lock.
fn version_dir(root: &Path, adapter: AdapterId, pin: &Pin) -> PathBuf {
    let lock = format!("{:x}", Sha256::digest(pin.lock));
    root.join(format!(
        "{}-{}-{}",
        adapter.as_str(),
        pin.version,
        &lock[..16]
    ))
}

/// The installed package folder, when `adapter` has a pinned package and
/// this version is in place from the lock this build pins.
pub fn installed(root: &Path, adapter: AdapterId) -> Option<PathBuf> {
    let pin = adapter.pin()?;
    let dir = version_dir(root, adapter, &pin);
    let package = dir.join("node_modules").join(pin.package);
    if !(dir.join(DONE).is_file() && package.join(pin.entry).is_file()) {
        return None;
    }
    // Only keeps the install from another build's [`unused`]; one whose mark
    // cannot be written runs all the same.
    let _ = std::fs::File::options()
        .write(true)
        .open(dir.join(DONE))
        .and_then(|mark| mark.set_modified(SystemTime::now()));
    Some(package)
}

/// The installs of `adapter` other builds left that no build has used for
/// [`UNUSED_FOR`]. None until this build's own is as old: a build before the
/// mark was kept leaves none, and may still run on its install.
pub fn unused(root: &Path, adapter: AdapterId, now: SystemTime) -> Vec<PathBuf> {
    let Some(pin) = adapter.pin() else {
        return Vec::new();
    };
    let old = |path: &Path| {
        std::fs::metadata(path)
            .and_then(|metadata| metadata.modified())
            .is_ok_and(|time| now.duration_since(time).unwrap_or_default() > UNUSED_FOR)
    };
    let own = version_dir(root, adapter, &pin);
    let Ok(entries) = std::fs::read_dir(root) else {
        return Vec::new();
    };
    if !old(&own.join(LOCK)) {
        return Vec::new();
    }
    let prefix = format!("{}-", adapter.as_str());
    entries
        .flatten()
        .filter(|entry| entry.file_name().to_string_lossy().starts_with(&prefix))
        .map(|entry| entry.path())
        .filter(|dir| {
            let mark = dir.join(DONE);
            *dir != own && old(if mark.is_file() { &mark } else { dir })
        })
        .collect()
}

/// Removes an install [`unused`] named. Its mark goes first, so one removed
/// halfway is not in place for any build and is named again.
pub fn remove(dir: &Path) {
    let _ = std::fs::remove_file(dir.join(DONE));
    let _ = std::fs::remove_dir_all(dir);
}

/// Checks the account's Node, which every adapter runs on.
pub fn check_node(node: &Program) -> Result<(), InstallError> {
    let mut command = node.command();
    command.arg("--version");
    let finished = process::run_to_end(&mut command, VERSION_DEADLINE, &AtomicBool::new(false))
        .map_err(|_| InstallError::NodeMissing)?;
    let version = finished.stdout.trim().to_owned();
    let major = version
        .trim_start_matches('v')
        .split('.')
        .next()
        .and_then(|major| major.parse::<u32>().ok());
    match major {
        Some(major) if major >= MIN_NODE_MAJOR => Ok(()),
        _ => Err(InstallError::NodeTooOld(version)),
    }
}

/// Installs `adapter` under `root` and returns its package folder. An
/// install already in place is returned as it is.
pub fn install(
    root: &Path,
    adapter: AdapterId,
    npm: &Program,
    stop: &AtomicBool,
) -> Result<PathBuf, InstallError> {
    let Some(pin) = adapter.pin() else {
        return Err(InstallError::Failed(format!(
            "{} has no adapter to install",
            adapter.label()
        )));
    };
    if let Some(package) = installed(root, adapter) {
        return Ok(package);
    }
    let failed = |error: std::io::Error| InstallError::Failed(error.to_string());
    hide_platform::fs::private::create_dir_all(root).map_err(failed)?;
    let lock = hide_platform::fs::private::open_or_create_file(
        &root.join(format!("{}.lock", adapter.as_str())),
    )
    .map_err(failed)?;
    let _held = match hide_platform::fs::lock::lock_file(
        lock,
        hide_platform::fs::lock::Mode::Exclusive,
        Duration::ZERO,
        &|| false,
    )
    .map_err(failed)?
    {
        hide_platform::fs::lock::Waited::Locked(held) => held,
        _ => return Err(InstallError::Busy),
    };
    // Another install may have finished while this one waited.
    if let Some(package) = installed(root, adapter) {
        return Ok(package);
    }
    let staging = root.join(format!(".{}-{}.staging", adapter.as_str(), pin.version));
    if staging.exists() {
        std::fs::remove_dir_all(&staging).map_err(failed)?;
    }
    hide_platform::fs::private::create_dir_all(&staging).map_err(failed)?;
    std::fs::write(staging.join("package.json"), pin.manifest).map_err(failed)?;
    std::fs::write(staging.join(LOCK), pin.lock).map_err(failed)?;
    let mut command = npm.command();
    command
        .args([
            "ci",
            "--omit=dev",
            "--no-audit",
            "--no-fund",
            "--no-update-notifier",
        ])
        .current_dir(&staging);
    // Tied to this process, so npm ends with hided however hided ends and
    // never writes into a folder nobody owns any more.
    let finished = match process::run_to_end_tied(&mut command, INSTALL_DEADLINE, stop) {
        Ok(finished) => finished,
        Err(failure) => {
            let _ = std::fs::remove_dir_all(&staging);
            return Err(match failure {
                process::RunFailure::Stopped => InstallError::Stopped,
                failure => InstallError::Failed(format!("npm ci did not finish: {failure:?}")),
            });
        }
    };
    if !finished.succeeded() {
        let _ = std::fs::remove_dir_all(&staging);
        return Err(InstallError::Failed(finished.last_error_line()));
    }
    if !staging
        .join("node_modules")
        .join(pin.package)
        .join(pin.entry)
        .is_file()
    {
        let _ = std::fs::remove_dir_all(&staging);
        return Err(InstallError::Failed(
            "the adapter's program is missing".into(),
        ));
    }
    std::fs::write(staging.join(DONE), pin.version).map_err(failed)?;
    let target = version_dir(root, adapter, &pin);
    if target.exists() {
        // A folder without the done marker is an install that never
        // finished.
        std::fs::remove_dir_all(&target).map_err(failed)?;
    }
    std::fs::rename(&staging, &target).map_err(failed)?;
    installed(root, adapter)
        .ok_or_else(|| InstallError::Failed("not in place after the rename".into()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::Ordering;
    use std::time::Instant;

    /// An `npm` that runs `cmd` on Windows and `sh` elsewhere, in the folder
    /// it is started in.
    fn stand_in_npm(folder: &Path, sh: &str, cmd: &str) -> Program {
        let search = std::env::var_os("PATH").unwrap_or_default();
        if cfg!(windows) {
            let path = folder.join("npm.cmd");
            std::fs::write(&path, format!("@echo off\r\n{cmd}\r\n")).unwrap();
            Program::named(path, search)
        } else {
            let path = folder.join("npm");
            std::fs::write(&path, format!("#!/bin/sh\n{sh}\n")).unwrap();
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
            }
            Program::named(path, search)
        }
    }

    /// Desk turned off stops an install under way: npm has ended and its
    /// staging folder is gone when the call returns, so nothing writes into
    /// the adapters' folder afterwards.
    #[test]
    #[allow(clippy::disallowed_methods)] // polls for the stand-in's start file, bounded by a deadline
    fn a_stopped_install_ends_npm_and_leaves_no_staging_folder() {
        let root = tempfile::tempdir().unwrap();
        let bin = tempfile::tempdir().unwrap();
        // Marks its start and then runs until it is ended.
        let npm = stand_in_npm(
            bin.path(),
            "echo $$ > started\nexec sleep 120",
            "echo started> started\r\nping -n 120 127.0.0.1 > nul",
        );
        let adapter = AdapterId::PI;
        let staging = root.path().join(format!(
            ".{}-{}.staging",
            adapter.as_str(),
            adapter.pin().unwrap().version
        ));
        let started = staging.join("started");
        let stop = AtomicBool::new(false);
        let (result, pid) = std::thread::scope(|scope| {
            let raiser = scope.spawn(|| {
                let waited = Instant::now();
                let pid = loop {
                    if let Ok(text) = std::fs::read_to_string(&started)
                        && text.ends_with('\n')
                    {
                        break text.trim().parse::<u32>().ok();
                    }
                    if waited.elapsed() > Duration::from_secs(30) {
                        break None;
                    }
                    std::thread::sleep(Duration::from_millis(20));
                };
                stop.store(true, Ordering::SeqCst);
                pid
            });
            let result = install(root.path(), adapter, &npm, &stop);
            (result, raiser.join().unwrap())
        });
        assert_eq!(result, Err(InstallError::Stopped));
        assert!(!staging.exists(), "the staging folder outlived the stop");
        if cfg!(unix) {
            let pid = pid.expect("the stand-in npm never started");
            assert!(!process::is_alive(pid), "npm outlived the stop");
        }
    }

    #[test]
    fn a_folder_without_the_done_marker_is_not_installed() {
        let root = tempfile::tempdir().unwrap();
        let dir = version_dir(root.path(), AdapterId::PI, &AdapterId::PI.pin().unwrap());
        let package = dir.join("node_modules").join("pi-acp");
        std::fs::create_dir_all(package.join("dist")).unwrap();
        std::fs::write(package.join("dist/index.js"), "").unwrap();
        assert_eq!(installed(root.path(), AdapterId::PI), None);
        std::fs::write(dir.join(DONE), "0.0.34").unwrap();
        assert_eq!(installed(root.path(), AdapterId::PI), Some(package));
    }

    /// A finished install of `adapter` in `dir`, whose program says `text`,
    /// last used at `used`.
    fn finished(dir: &Path, text: &str, used: SystemTime) {
        let program = dir.join("node_modules/pi-acp/dist/index.js");
        std::fs::create_dir_all(program.parent().unwrap()).unwrap();
        std::fs::write(program, text).unwrap();
        for file in [LOCK, DONE] {
            std::fs::write(dir.join(file), "").unwrap();
            at(&dir.join(file), used);
        }
    }

    fn at(file: &Path, time: SystemTime) {
        let file = std::fs::File::options().write(true).open(file).unwrap();
        file.set_modified(time).unwrap();
    }

    /// A dependency's fix changes the lock and leaves the adapter's version:
    /// the install a released build made under the version alone is not this
    /// build's, and the next install puts the pinned packages beside it, for
    /// a build that still runs the other.
    #[test]
    fn an_install_from_another_lock_is_not_this_builds_and_stays_beside_its_own() {
        let root = tempfile::tempdir().unwrap();
        let bin = tempfile::tempdir().unwrap();
        let adapter = AdapterId::PI;
        let earlier = root.path().join("pi-0.0.34");
        finished(&earlier, "earlier", SystemTime::now());
        assert_eq!(installed(root.path(), adapter), None);

        let npm = stand_in_npm(
            bin.path(),
            "mkdir -p node_modules/pi-acp/dist\nprintf pinned > node_modules/pi-acp/dist/index.js",
            "mkdir node_modules\\pi-acp\\dist\r\n<nul set /p=pinned> node_modules\\pi-acp\\dist\\index.js\r\nexit /b 0",
        );
        let package = install(root.path(), adapter, &npm, &AtomicBool::new(false)).unwrap();
        assert_eq!(installed(root.path(), adapter), Some(package.clone()));
        let program =
            |package: &Path| std::fs::read_to_string(package.join("dist/index.js")).unwrap();
        assert_eq!(program(&package), "pinned");
        assert_eq!(program(&earlier.join("node_modules/pi-acp")), "earlier");
    }

    /// Another build's install goes once neither it nor the wait for a build
    /// that marks no use is younger than the bound; one used since stays.
    #[test]
    fn an_install_no_build_used_for_a_week_is_unused_once_this_builds_is_as_old() {
        let root = tempfile::tempdir().unwrap();
        let adapter = AdapterId::PI;
        let own = version_dir(root.path(), adapter, &adapter.pin().unwrap());
        let now = SystemTime::now();
        let old = now - UNUSED_FOR - Duration::from_secs(60);
        let (left, used) = (
            root.path().join("pi-0.0.34"),
            root.path().join("pi-0.0.33-a"),
        );
        finished(&left, "", old);
        finished(&used, "", now);
        finished(&root.path().join("codex-2.5.0"), "", old);
        assert!(unused(root.path(), adapter, now).is_empty());

        finished(&own, "", now);
        assert!(unused(root.path(), adapter, now).is_empty());
        at(&own.join(LOCK), old);
        assert_eq!(
            unused(root.path(), adapter, now),
            std::slice::from_ref(&left)
        );
        remove(&left);
        assert!(!left.exists());
    }
}
