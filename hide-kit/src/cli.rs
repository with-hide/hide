//! The `hide` command in the account's command folder: a Unix link, or on
//! Windows a hard link to the installation's `hide.exe` that runs it by the
//! shim file beside it (`cli_windows.rs`), since Windows gives a standard
//! account no symlink.
//!
//! The name is Hide's to replace only when it is absent or is already a link
//! into a place only Hide puts it: an app bundle's `Contents/Resources`, or
//! one of the target's own roots such as a device helper root. A file, or a
//! link anywhere else, is the operator's and stays. A link to another Hide
//! installation's command that is still there is that installation's, kept
//! by its own pass: a pane's `hide` reaches the installation that started
//! the pane whichever one holds the name (docs/agent-hooks.md, More than one
//! Hide on an account).

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use crate::{KitTarget, PartCause, Reason};
#[cfg(not(windows))]
use crate::{Observed, RemoveOutcome};

#[cfg(windows)]
#[path = "cli_windows.rs"]
mod windows;
#[cfg(windows)]
pub(crate) use windows::{install, observe, remove};

const CLI_NAME: &str = if cfg!(windows) { "hide.exe" } else { "hide" };

pub(crate) fn link_path(target: &KitTarget) -> PathBuf {
    target.cli_dir.join(CLI_NAME)
}

/// The `hide` program a `hide` command at `own` stands in for, when `own` is
/// the command a Windows kit put in a command folder (`cli_windows.rs`):
/// that command runs nothing of its own and hands every call, its arguments
/// unchanged, to the program its shim file names. `None` for every other
/// `hide`, and always on macOS and Linux, where the command is a link. An
/// error when the shim file is there but cannot be read as Hide's.
pub fn stands_in_for(own: &Path) -> Option<std::io::Result<PathBuf>> {
    #[cfg(windows)]
    {
        windows::stands_in_for(own)
    }
    #[cfg(not(windows))]
    {
        let _ = own;
        None
    }
}

pub(crate) fn wanted(target: &KitTarget) -> PathBuf {
    target.kit_dir.join(CLI_NAME)
}

/// Whether a link target is one only Hide would have written. A target that
/// climbs out with `..` is nobody's to judge by prefix, so it is not Hide's.
fn hides_own(target: &KitTarget, destination: &Path) -> bool {
    if destination
        .components()
        .any(|part| matches!(part, std::path::Component::ParentDir))
    {
        return false;
    }
    if destination == wanted(target) {
        return true;
    }
    // A generic `resources/hide` suffix is not ownership. A live package
    // proves it by layout; our last installed destination proves it after
    // that package is gone. An unreadable record grants no authority.
    if crate::bundled_kit_dir(destination).is_some()
        || crate::record::load(&target.home, &target.install)
            .is_ok_and(|record| record.owns_cli(destination))
    {
        return true;
    }
    target
        .owned_roots
        .iter()
        .any(|root| destination.starts_with(root))
        || in_app_bundle(destination)
}

/// The installation a Hide command at `destination` belongs to, read from
/// where it sits: a desktop package's resources are the app's, and a build
/// folder or the `current` link under a helper root is that root's.
fn install_at(destination: &Path) -> Option<String> {
    if crate::bundled_kit_dir(destination).is_some() || in_app_bundle(destination) {
        return Some(hide_agent_hooks::route::APP_INSTALL.to_owned());
    }
    let folder = destination.parent()?;
    let name = folder.file_name()?.to_str()?;
    if name != crate::CURRENT && !crate::is_build_name(name) {
        return None;
    }
    Some(hide_agent_hooks::route::install_of_root(folder.parent()?))
}

/// Whether the command at `destination` is `target`'s installation's own, by
/// where it sits or by what that installation's record last installed.
fn installs_own(target: &KitTarget, destination: &Path) -> bool {
    install_at(destination).as_deref() == Some(target.install.as_str())
        || crate::record::load(&target.home, &target.install)
            .is_ok_and(|record| record.owns_cli(destination))
}

/// Whether the account's `hide` command is `target`'s installation's own.
pub(crate) fn held_by(target: &KitTarget) -> bool {
    #[cfg(windows)]
    let destination = windows::reached(target);
    #[cfg(not(windows))]
    let destination = std::fs::read_link(link_path(target)).ok();
    destination.is_some_and(|destination| installs_own(target, &destination))
}

/// Whether `destination` is the command of another installation on this
/// account that is still there.
fn held_by_another(target: &KitTarget, destination: &Path) -> bool {
    install_at(destination).is_some_and(|install| install != target.install)
        && destination.is_file()
}

fn other_install(destination: &Path) -> Reason {
    Reason::with(
        PartCause::OtherInstall,
        destination.display().to_string(),
        format!(
            "another Hide on this account holds the hide command, {}; Hide left it",
            destination.display()
        ),
    )
}

fn in_app_bundle(destination: &Path) -> bool {
    let mut parts = destination.iter().rev();
    parts.next() == Some(OsStr::new(CLI_NAME))
        && parts.next() == Some(OsStr::new("Resources"))
        && parts.next() == Some(OsStr::new("Contents"))
        && parts
            .next()
            .is_some_and(|bundle| Path::new(bundle).extension() == Some(OsStr::new("app")))
}

#[cfg(not(windows))]
pub(crate) fn observe(target: &KitTarget) -> Observed {
    let link = link_path(target);
    if !wanted(target).is_file() {
        return Observed::Blocked(Reason::with(
            PartCause::NoHelper,
            wanted(target).display().to_string(),
            format!(
                "this build has no hide command at {}",
                wanted(target).display()
            ),
        ));
    }
    let metadata = match std::fs::symlink_metadata(&link) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Observed::Missing,
        Err(error) => {
            return Observed::Blocked(Reason::with(
                PartCause::Unreadable,
                link.display().to_string(),
                format!("{} could not be inspected: {error}", link.display()),
            ));
        }
    };
    if !metadata.file_type().is_symlink() {
        return Observed::Blocked(Reason::with(
            PartCause::OtherProgram,
            link.display().to_string(),
            format!("{} is another program's file; Hide left it", link.display()),
        ));
    }
    match std::fs::read_link(&link) {
        Ok(destination) if destination == wanted(target) => Observed::Current,
        Ok(destination) if held_by_another(target, &destination) => {
            Observed::Absent(other_install(&destination))
        }
        Ok(destination) if hides_own(target, &destination) => Observed::Stale(Reason::with(
            PartCause::OtherBuild,
            destination.display().to_string(),
            format!(
                "{} points at an older Hide, {}",
                link.display(),
                destination.display()
            ),
        )),
        Ok(destination) => Observed::Blocked(Reason::with(
            PartCause::OtherProgram,
            link.display().to_string(),
            format!(
                "{} already points at {}; Hide left it",
                link.display(),
                destination.display()
            ),
        )),
        Err(error) => Observed::Blocked(Reason::with(
            PartCause::Unreadable,
            link.display().to_string(),
            format!("{} could not be read: {error}", link.display()),
        )),
    }
}

#[cfg(not(windows))]
pub(crate) fn install(target: &KitTarget) -> Result<(), String> {
    let link = link_path(target);
    std::fs::create_dir_all(&target.cli_dir)
        .map_err(|error| format!("{} could not be created: {error}", target.cli_dir.display()))?;
    hide_platform::fs::link::replace_link(&wanted(target), &link)
        .map_err(|error| format!("{} could not be linked: {error}", link.display()))
}

#[cfg(not(windows))]
pub(crate) fn remove(target: &KitTarget) -> RemoveOutcome {
    let link = link_path(target);
    match std::fs::read_link(&link) {
        Ok(destination) if held_by_another(target, &destination) => RemoveOutcome::Kept {
            reason: format!("{} is another Hide's on this account", link.display()),
        },
        Ok(destination) if hides_own(target, &destination) => match std::fs::remove_file(&link) {
            Ok(()) => RemoveOutcome::Removed,
            Err(error) => RemoveOutcome::Failed {
                reason: format!("{} could not be removed: {error}", link.display()),
            },
        },
        Ok(_) => RemoveOutcome::Kept {
            reason: format!("{} is not Hide's link", link.display()),
        },
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => RemoveOutcome::Absent,
        Err(_) => RemoveOutcome::Kept {
            reason: format!("{} is not Hide's link", link.display()),
        },
    }
}
