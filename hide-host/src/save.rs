//! Saving an editor document without ever discarding a change someone else
//! made, and without ever leaving the original truncated.
//!
//! This is not a compare-and-swap: no filesystem call compares content and
//! replaces a file in one step. It is exchange-and-verify:
//!
//! 1. the file is checked (a regular file, not a symlink, one link apart
//!    from a save's own side name, writable, this user's own or on Windows
//!    one its access list lets this user write) and its bytes are hashed
//!    against the revision the caller read; a different hash is a conflict
//!    and nothing is written;
//! 2. the new bytes go to a temporary file in the same opened folder, with the
//!    original's permissions, and are synced;
//! 3. the temporary file and the original are exchanged by the platform layer
//!    (`hide_platform::fs::atomic::exchange`: one atomic call on macOS and
//!    Linux, a replace that keeps the old file under another name on
//!    Windows), so the path never names a truncated file. On macOS and Linux
//!    it names the old file or the new one at every moment; on Windows
//!    `ReplaceFileW` moves the old file aside before the new one takes its
//!    name, so for that moment the path names nothing, and a reader there is
//!    told the file does not exist;
//! 4. the file that was displaced is hashed again. If it is not the revision
//!    the caller read, someone changed it between step 1 and step 3: the two
//!    are exchanged back, their version stays at the path, and the save is a
//!    conflict. Only when it matches is the displaced file removed.
//!
//! So every change that was complete at the path before the exchange
//! survives, and the operator's draft survives in the caller whatever
//! happens. What this cannot see is a writer that already holds the old file
//! open and writes to it after step 4; a later save of that writer's content
//! will then be judged against the new revision like any other edit.
//!
//! A filesystem that cannot exchange (NFS answers `EINVAL`, and several
//! network filesystems on macOS refuse `RENAME_SWAP`) takes step 3 in two
//! calls: the original gets a second name beside it (a hard link), then the
//! temporary file is renamed over the path. The displaced file is then under
//! that side name, and step 4 runs on it as above; putting it back is a rename
//! of the side name over the path, done only while the path still holds this
//! save's bytes: when a third writer has replaced the path meanwhile, its
//! file stays at the path and the second writer's stays beside it. Every
//! change written into the original file is still seen, since the side name
//! is the same file. What this loses that the exchange does not: a writer
//! that replaces the whole file (a rename over the path) in the moment
//! between the link and the rename, and a third writer that replaces it
//! between the check before putting back and the rename back. A filesystem
//! that cannot link either is refused before the path changes
//! (PRD S5.5 B13-B15), and the log's `file_saved` record names which way a
//! save went (`exchange` or `link_and_rename`).
//!
//! A process that dies between steps 3 and 4 leaves the displaced original
//! beside the file under its `.hide-save-` name, so it is kept, not lost.
//! One that dies between the link and the rename leaves only a second name
//! for the file itself; the next save removes it, as it is no other file.
//!
//! Saves and revision reads in one folder hold an advisory lock on that
//! folder, exclusive for a save and shared for a read. Only Hide takes it, so
//! it orders Hide's own work: a revision read that settles a save whose
//! answer was lost (B14) waits for that save to finish, even when the save
//! runs in a helper process whose connection already ended.
//!
//! A file whose bytes already equal the draft is saved whatever revision the
//! caller expected: nothing would change, and a save whose answer was lost
//! and then repeated as a new intent finds its own content there.
//!
//! A symbolic link inside the checkout is saved through: its target, resolved
//! inside the opened root, is the file that is checked and exchanged, and the
//! link stays a link. A link that leaves the root is refused by the handle.

use std::ffi::{OsStr, OsString};
use std::io::{self, Write};
use std::path::Path;

use cap_std::fs::{Dir, OpenOptions};
use hide_platform::fs::lock::{self, Mode, Waited};
use hide_platform::fs::permissions::{Permissions, account_can_replace};
use hide_platform::fs::{atomic, identity};

use crate::document::{MAX_EDITABLE_BYTES, read_bounded, revision_of};
use crate::error::{ErrorCode, HostError, HostResult};
use crate::root::open_parent;
pub use hide_node_link::save::Saved;

/// The points a test can stop a save at to change the world underneath it.
#[doc(hidden)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SaveStage {
    /// The original was checked and the temporary file is written; the
    /// exchange has not happened.
    BeforeExchange,
    /// Only where the exchange is unsupported: the original has its second
    /// name beside it and the temporary file has not been renamed over it.
    BeforeReplace,
    /// The replacement displaced a file other than the expected one, and this
    /// save is about to put it back.
    BeforeSwapBack,
}

/// Whether a save may use the platform's atomic exchange. A test answers
/// `Unsupported` to take the path a filesystem without one (NFS) takes.
#[doc(hidden)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Exchange {
    Platform,
    Unsupported,
}

/// Saves `contents` to `relative` under `dir` if the file there still holds
/// `expected_revision`.
pub fn save(
    dir: &Dir,
    relative: &Path,
    contents: &[u8],
    expected_revision: &str,
) -> HostResult<Saved> {
    save_observed(
        dir,
        relative,
        contents,
        expected_revision,
        &mut |_, _, _| {},
    )
}

#[doc(hidden)]
pub fn save_observed(
    dir: &Dir,
    relative: &Path,
    contents: &[u8],
    expected_revision: &str,
    observe: &mut dyn FnMut(SaveStage, &Dir, &OsStr),
) -> HostResult<Saved> {
    save_with(
        dir,
        relative,
        contents,
        expected_revision,
        Exchange::Platform,
        observe,
    )
}

#[doc(hidden)]
pub fn save_with(
    dir: &Dir,
    relative: &Path,
    contents: &[u8],
    expected_revision: &str,
    exchange: Exchange,
    observe: &mut dyn FnMut(SaveStage, &Dir, &OsStr),
) -> HostResult<Saved> {
    if contents.len() as u64 > MAX_EDITABLE_BYTES {
        return Err(HostError::new(
            ErrorCode::TooLarge,
            "The document is larger than the editable size; the draft was preserved",
        ));
    }
    let resolved = resolve_link(dir, relative)?;
    let (parent, name) = open_parent(dir, &resolved)?;
    let _lock = lock_folder(&parent, true)?;
    let original = inspect_target(&parent, &name)?;
    let current = read_revision(&parent, &name)?;
    if current == revision_of(contents) {
        return Ok(Saved { revision: current });
    }
    if current != expected_revision {
        return Err(HostError::conflict(
            Some(current),
            "The file changed on disk; choose Reload or Keep Editing",
        ));
    }

    let temporary = write_temporary(&parent, &name, contents, &original.permissions)?;
    observe(SaveStage::BeforeExchange, &parent, &name);
    let (method, displaced) = match replace(&parent, &temporary, &name, exchange, observe) {
        Ok(replaced) => replaced,
        Err(error) => {
            let _ = parent.remove_file(Path::new(&temporary));
            return Err(error);
        }
    };

    let previous = read_revision(&parent, &displaced);
    if previous.as_deref().ok() != Some(expected_revision) {
        observe(SaveStage::BeforeSwapBack, &parent, &name);
        return Err(put_back(
            method,
            &parent,
            &displaced,
            &name,
            &revision_of(contents),
            previous.ok(),
        ));
    }
    parent.remove_file(Path::new(&displaced)).map_err(|error| {
        HostError::io(
            &error,
            format!(
                "The file was saved but its previous version could not be removed from {}",
                displaced.to_string_lossy()
            ),
        )
    })?;
    // A directory that cannot be flushed does not undo a save that landed;
    // the node's error stream records it.
    if let Err(error) = atomic::sync_dir(&parent) {
        hide_platform::diagnostic!(serde_json::json!({
            "component": "save",
            "kind": "folder_flush_failed",
            "message": error.to_string(),
        }));
    }
    hide_platform::diagnostic!(serde_json::json!({
        "component": "save",
        "kind": "file_saved",
        "method": method.as_str(),
    }));
    Ok(Saved {
        revision: revision_of(contents),
    })
}

/// How a save put its new bytes at the path while keeping the file it
/// displaced under another name.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Method {
    /// One atomic exchange of the temporary file and the original.
    Exchange,
    /// Where the filesystem has no exchange (NFS, some network shares): the
    /// original is linked to a side name, then the temporary file is renamed
    /// over the path.
    LinkAndRename,
}

impl Method {
    fn as_str(self) -> &'static str {
        match self {
            Self::Exchange => "exchange",
            Self::LinkAndRename => "link_and_rename",
        }
    }
}

/// Puts `temporary` at `name` and answers the name the displaced file now
/// has. The exchange is tried first; only a filesystem that refuses it as
/// unsupported takes the link-and-rename path, and one that cannot link
/// either is refused with nothing at the path changed.
fn replace(
    parent: &Dir,
    temporary: &OsStr,
    name: &OsStr,
    exchange: Exchange,
    observe: &mut dyn FnMut(SaveStage, &Dir, &OsStr),
) -> HostResult<(Method, OsString)> {
    let exchanged = match exchange {
        Exchange::Platform => atomic::exchange(parent, temporary, name),
        Exchange::Unsupported => Err(io::Error::from(io::ErrorKind::Unsupported)),
    };
    match exchanged {
        Ok(()) => return Ok((Method::Exchange, temporary.to_owned())),
        Err(error) if error.kind() == io::ErrorKind::Unsupported => {}
        Err(error) => {
            return Err(HostError::io(
                &error,
                "The file could not be saved; the draft was preserved",
            ));
        }
    }
    let side = link_aside(parent, name)?;
    observe(SaveStage::BeforeReplace, parent, name);
    if let Err(error) = parent.rename(Path::new(temporary), parent, Path::new(name)) {
        // The original still has its name; the side name is only a second
        // link to it.
        let _ = parent.remove_file(Path::new(&side));
        return Err(HostError::io(
            &error,
            "The file could not be saved; the draft was preserved",
        ));
    }
    Ok((Method::LinkAndRename, side))
}

/// A second name for the file at `name`, beside it, so the rename over the
/// path leaves the original reachable to be checked and put back.
fn link_aside(parent: &Dir, name: &OsStr) -> HostResult<OsString> {
    let mut last_error = None;
    for attempt in 0..8u32 {
        let side = save_name(name, attempt);
        match parent.hard_link(Path::new(name), parent, Path::new(&side)) {
            Ok(()) => return Ok(side),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => last_error = Some(error),
            // A filesystem without hard links answers `ENOTSUP` or, on Linux,
            // `EPERM`; the file was already checked to be this user's own and
            // writable, so a refusal here is the filesystem's.
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::Unsupported | io::ErrorKind::PermissionDenied
                ) =>
            {
                return Err(cannot_replace());
            }
            Err(error) => {
                return Err(HostError::io(
                    &error,
                    "The file could not be saved; the draft was preserved",
                ));
            }
        }
    }
    Err(HostError::io(
        &last_error.unwrap_or_else(|| io::Error::from(io::ErrorKind::AlreadyExists)),
        "A temporary save file could not be created; the draft was preserved",
    ))
}

fn cannot_replace() -> HostError {
    HostError::new(
        ErrorCode::Unsupported,
        "This filesystem cannot replace a file atomically, so the file was not saved; the draft was preserved",
    )
}

/// Someone changed the file between the check and the replacement, so the
/// file `displaced` holds goes back to the path and the save is a conflict.
/// `ours` is the revision of the bytes this save put at the path.
fn put_back(
    method: Method,
    parent: &Dir,
    displaced: &OsStr,
    name: &OsStr,
    ours: &str,
    actual: Option<String>,
) -> HostError {
    let changed_twice = || {
        // The path holds a third writer's file; its revision is what Keep
        // Editing adopts, and the second writer's stays beside it.
        HostError::conflict(
            read_revision(parent, name).ok(),
            format!(
                "The file changed on disk twice while it was being saved; the other versions are kept, one beside it as {}, and the draft was preserved",
                displaced.to_string_lossy()
            ),
        )
    };
    let not_put_back = |error: io::Error| {
        HostError::conflict(
            read_revision(parent, name).ok(),
            format!(
                "The file changed on disk while it was being saved and could not be put back ({error}); the other version is kept beside it as {}, and the draft was preserved",
                displaced.to_string_lossy()
            ),
        )
    };
    let theirs_kept = move || {
        HostError::conflict(
            actual,
            "The file changed on disk while it was being saved; the other version was kept and the draft was preserved",
        )
    };
    match method {
        Method::Exchange => match atomic::exchange(parent, displaced, name) {
            // The swap back normally leaves this save's own bytes under the
            // displaced name. If a third writer replaced the path in between,
            // that name now holds the third writer's file, which is kept.
            Ok(()) if read_revision(parent, displaced).as_deref().ok() == Some(ours) => {
                let _ = parent.remove_file(Path::new(displaced));
                theirs_kept()
            }
            Ok(()) => changed_twice(),
            Err(error) => not_put_back(error),
        },
        Method::LinkAndRename => {
            // A rename back overwrites whatever is at the path, so it happens
            // only while the path still holds this save's own bytes.
            if read_revision(parent, name).as_deref().ok() != Some(ours) {
                return changed_twice();
            }
            match parent.rename(Path::new(displaced), parent, Path::new(name)) {
                Ok(()) => theirs_kept(),
                Err(error) => not_put_back(error),
            }
        }
    }
}

struct Target {
    permissions: Permissions,
}

/// Opens the existing file at `name` to read it, without waiting on a
/// device that has no writer and without following a link swapped in since
/// it was inspected.
fn open_regular(parent: &Dir, name: &OsStr) -> io::Result<std::fs::File> {
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use cap_std::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NONBLOCK | libc::O_NOCTTY | libc::O_NOFOLLOW);
    }
    Ok(parent.open_with(Path::new(name), &options)?.into_std())
}

/// Refuses every target a replace-by-exchange could not save faithfully.
fn inspect_target(parent: &Dir, name: &OsStr) -> HostResult<Target> {
    let metadata = parent.symlink_metadata(Path::new(name)).map_err(|error| {
        HostError::io(
            &error,
            "The existing file could not be inspected; the draft was preserved",
        )
    })?;
    if metadata.file_type().is_symlink() {
        return Err(HostError::new(
            ErrorCode::Unsupported,
            "The file is a symbolic link, so saving would replace the link; open its target instead. The draft was preserved",
        ));
    }
    if !metadata.is_file() {
        return Err(HostError::new(
            ErrorCode::NotAFile,
            "The save target is no longer a regular file; the draft was preserved",
        ));
    }
    let inspect = |error: io::Error| {
        HostError::io(
            &error,
            "The existing file could not be inspected; the draft was preserved",
        )
    };
    let file = open_regular(parent, name).map_err(inspect)?;
    if identity::link_count(&file).map_err(inspect)? > 1
        && (remove_save_links(parent, name, &file).map_err(inspect)? == 0
            || identity::link_count(&file).map_err(inspect)? > 1)
    {
        return Err(HostError::new(
            ErrorCode::Unsupported,
            "The file has other hard links, which a save would separate from it; the draft was preserved",
        ));
    }
    let permissions = Permissions::of(&file).map_err(inspect)?;
    if !permissions.owner_can_write() {
        return Err(HostError::new(
            ErrorCode::PermissionDenied,
            "The file is read-only on disk; the draft was preserved",
        ));
    }
    if !account_can_replace(&file).map_err(inspect)? {
        return Err(HostError::new(
            ErrorCode::PermissionDenied,
            "The file belongs to another user, and this account may not save over it; the draft was preserved",
        ));
    }
    Ok(Target { permissions })
}

/// Removes the names beside `name` that a save which ended between linking
/// the original aside and renaming over it left: a `.hide-save-` name that
/// is the same file as `file`. Removing one loses nothing, since the file
/// keeps its own name; without this the file would read as hard-linked and
/// refuse every later save. Answers how many it removed.
fn remove_save_links(parent: &Dir, name: &OsStr, file: &std::fs::File) -> io::Result<usize> {
    let prefix = save_prefix(name);
    let id = identity::file_id_of(file)?;
    let mut removed = 0;
    for entry in parent.entries()? {
        let entry_name = entry?.file_name();
        if !entry_name
            .as_encoded_bytes()
            .starts_with(prefix.as_encoded_bytes())
            || identity::entry_id(parent, &entry_name)? != id
        {
            continue;
        }
        parent.remove_file(Path::new(&entry_name))?;
        removed += 1;
    }
    if removed > 0 {
        hide_platform::diagnostic!(serde_json::json!({
            "component": "save",
            "kind": "save_link_removed",
            "count": removed,
        }));
    }
    Ok(removed)
}

fn read_revision(parent: &Dir, name: &OsStr) -> HostResult<String> {
    let mut file = open_regular(parent, name).map_err(|error| {
        HostError::io(
            &error,
            "The existing file could not be read; the draft was preserved",
        )
    })?;
    let bytes = read_bounded(&mut file)?.ok_or_else(|| {
        HostError::new(
            ErrorCode::TooLarge,
            "The file grew beyond the editable size; the draft was preserved",
        )
    })?;
    Ok(revision_of(&bytes))
}

/// The hidden name beside `name` a save writes its new bytes under, or
/// links the original to: `.<name>.hide-save-<pid>-<attempt>`.
fn save_name(name: &OsStr, attempt: u32) -> OsString {
    let mut saved = save_prefix(name);
    saved.push(format!("{}-{attempt}", std::process::id()));
    saved
}

fn save_prefix(name: &OsStr) -> OsString {
    let mut prefix = OsString::from(".");
    prefix.push(name);
    prefix.push(".hide-save-");
    prefix
}

fn write_temporary(
    parent: &Dir,
    name: &OsStr,
    contents: &[u8],
    permissions: &Permissions,
) -> HostResult<OsString> {
    let mut last_error = None;
    for attempt in 0..8u32 {
        let temporary = save_name(name, attempt);
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        if let Some(mode) = permissions.unix_mode() {
            use cap_std::fs::OpenOptionsExt;
            // Made with the original's bits so it is never wider than it,
            // even for the moment before they are applied exactly.
            options.mode(mode);
        }
        match parent.open_with(Path::new(&temporary), &options) {
            Ok(file) => {
                let mut file = file.into_std();
                let written = (|| {
                    // create applies the umask; the saved file keeps the
                    // original's exact permissions.
                    permissions.apply(&file)?;
                    file.write_all(contents)?;
                    file.sync_all()
                })();
                if let Err(error) = written {
                    let _ = parent.remove_file(Path::new(&temporary));
                    return Err(HostError::io(
                        &error,
                        "The file could not be saved; the draft was preserved",
                    ));
                }
                return Ok(temporary);
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => last_error = Some(error),
            Err(error) => {
                return Err(HostError::io(
                    &error,
                    "The folder is not writable, so the file could not be saved safely; the draft was preserved",
                ));
            }
        }
    }
    Err(HostError::io(
        &last_error.unwrap_or_else(|| io::Error::from(io::ErrorKind::AlreadyExists)),
        "A temporary save file could not be created; the draft was preserved",
    ))
}

/// The content revision of `relative` now, read the same way a save reads it
/// and after any save in progress in its folder has finished.
pub fn current_revision(dir: &Dir, relative: &Path) -> HostResult<String> {
    let resolved = resolve_link(dir, relative)?;
    let (parent, name) = open_parent(dir, &resolved)?;
    let _lock = lock_folder(&parent, false)?;
    read_revision(&parent, &name)
}

/// `relative` itself, or when it names a symbolic link, the file the link
/// resolves to inside `dir`. `Dir::canonicalize` answers a path relative to
/// the handle and refuses one that leaves it.
fn resolve_link(dir: &Dir, relative: &Path) -> HostResult<std::path::PathBuf> {
    let is_link = dir
        .symlink_metadata(relative)
        .map(|metadata| metadata.file_type().is_symlink())
        .unwrap_or(false);
    if !is_link {
        return Ok(relative.to_path_buf());
    }
    dir.canonicalize(relative).map_err(|error| {
        HostError::io(
            &error,
            "The link's target could not be resolved inside the checkout; the draft was preserved",
        )
    })
}

/// How long a save waits for another of Hide's saves in the same folder
/// before it answers busy instead of queueing forever.
const LOCK_WAIT: std::time::Duration = std::time::Duration::from_secs(20);

/// The folder's advisory lock, released when dropped (or when the process
/// holding it ends). `parent` is a handle `cap-std` opened, which the
/// platform layer locks through a descriptor the system accepts.
fn lock_folder(folder: &Dir, exclusive: bool) -> HostResult<lock::Lock> {
    let mode = if exclusive {
        Mode::Exclusive
    } else {
        Mode::Shared
    };
    match lock::lock_dir(folder, mode, LOCK_WAIT, &|| false) {
        Ok(Waited::Locked(held)) => Ok(held),
        Ok(Waited::TimedOut | Waited::Cancelled) => Err(HostError::new(
            ErrorCode::Busy,
            "Another save in this folder has not finished; the draft was preserved",
        )),
        Err(error) => Err(HostError::io(
            &error,
            "The folder could not be locked for the save; the draft was preserved",
        )),
    }
}
