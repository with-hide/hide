//! The Explorer's changes to a checkout: a new file or folder, a rename, a
//! move into another folder, and a move to the Trash (PRD S5.5 B16-B18).
//!
//! Every change runs through handles opened under the checkout root, so a
//! path that leaves it, a link that points out of it, or a folder replaced at
//! a checked spelling cannot redirect the change. Nothing here overwrites: a
//! creation uses the exclusive open, and a rename or move uses the platform
//! layer's rename that refuses to replace
//! (`hide_platform::fs::atomic::rename_no_replace`), so a name that appears
//! between the caller's decision and the call is refused rather than
//! replaced.
//! There is no permanent delete: a target whose Trash cannot take the item
//! leaves it where it was (B17).

use std::ffi::OsStr;
use std::io;
use std::path::Path;

use cap_std::fs::{Dir, OpenOptions};
use hide_platform::fs::{atomic, identity};
use hide_platform::host::Trashed;

use crate::error::{ErrorCode, HostError, HostResult};
use crate::root::{Root, open_parent, wire_number};
pub use hide_node_link::mutate::{Changed, valid_name};

/// A new empty file, or a new folder, named `name` in `parent`.
pub fn create(dir: &Dir, parent: &Path, name: &str, directory: bool) -> HostResult<Changed> {
    let name = valid_name(name)?;
    let folder = open_folder(dir, parent)?;
    let folder_name = display_name(parent);
    let result = if directory {
        folder.create_dir(Path::new(name))
    } else {
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        folder.open_with(Path::new(name), &options).map(drop)
    };
    result.map_err(|error| describe(&error, name, &folder_name))?;
    Ok(Changed {})
}

/// `relative` takes the name `name` in the folder it is in.
pub fn rename(dir: &Dir, relative: &Path, name: &str) -> HostResult<Changed> {
    let name = valid_name(name)?;
    let (parent, current) = open_parent(dir, relative)?;
    if current == OsStr::new(name) {
        return Err(HostError::new(
            ErrorCode::InvalidPath,
            "The name is unchanged",
        ));
    }
    require_item(&parent, &current)?;
    let folder_name = display_name(relative.parent().unwrap_or(Path::new("")));
    atomic::rename_no_replace(&parent, &current, &parent, OsStr::new(name))
        .map_err(|error| describe(&error, name, &folder_name))?;
    Ok(Changed {})
}

/// `relative` moves into the folder `destination`, keeping its name.
pub fn move_into(dir: &Dir, relative: &Path, destination: &Path) -> HostResult<Changed> {
    if destination == relative || destination.starts_with(relative) {
        return Err(HostError::new(
            ErrorCode::InvalidPath,
            "A folder cannot be moved into itself",
        ));
    }
    if relative.parent().unwrap_or(Path::new("")) == destination {
        return Err(HostError::new(
            ErrorCode::InvalidPath,
            "The item is already in that folder",
        ));
    }
    let (parent, name) = open_parent(dir, relative)?;
    require_item(&parent, &name)?;
    let target = open_folder(dir, destination)?;
    atomic::rename_no_replace(&parent, &name, &target, &name)
        .map_err(|error| describe(&error, &name.to_string_lossy(), &display_name(destination)))?;
    Ok(Changed {})
}

/// The identity of an item as a listing shows it and a trash checks it: the
/// id of the entry itself, a link's own and not its target's.
pub fn item_inode(parent: &Dir, name: &OsStr) -> io::Result<u64> {
    identity::entry_id(parent, name).map(wire_number)
}

/// Moves `relative` to the Trash of the machine that holds it.
///
/// `expected_inode` is the item the operator confirmed: an item replaced at
/// that path while the prompt was open is refused and stays, and one that
/// replaces it as the Trash takes it is put back (B17, B18,
/// `hide_platform::host::trash`).
pub fn trash(root: &Root, relative: &Path, expected_inode: Option<u64>) -> HostResult<Changed> {
    let (parent, name) = open_parent(root.dir(), relative)?;
    let item = name.to_string_lossy();
    let changed = || {
        HostError::new(
            ErrorCode::Conflict,
            format!("{item} changed while the prompt was open; nothing was moved"),
        )
    };
    require_item(&parent, &name)?;
    let checked = identity::entry_id(&parent, &name)
        .map_err(|error| HostError::io(&error, format!("{item} could not be inspected")))?;
    if expected_inode.is_some_and(|expected| wire_number(checked) != expected) {
        return Err(changed());
    }
    match hide_platform::host::trash(&parent, &name, checked) {
        Ok(Trashed::Moved) => Ok(Changed {}),
        Ok(Trashed::Replaced) => Err(changed()),
        Ok(Trashed::Unsettled(why)) => Err(HostError::new(ErrorCode::Io, format!("{item}: {why}"))),
        Err(error) => Err(HostError::new(
            ErrorCode::Unsupported,
            format!("{item} could not be moved to the Trash: {error}"),
        )),
    }
}

pub(crate) fn open_folder(dir: &Dir, relative: &Path) -> HostResult<Dir> {
    let opened = if relative.as_os_str().is_empty() {
        dir.try_clone()
    } else {
        dir.open_dir(relative)
    };
    opened.map_err(|error| match error.kind() {
        io::ErrorKind::NotFound => HostError::new(
            ErrorCode::NotFound,
            format!("The folder {} no longer exists", display_name(relative)),
        ),
        _ => HostError::io(
            &error,
            format!("The folder {} could not be opened", display_name(relative)),
        ),
    })
}

/// The item a rename, move or trash starts from, as it is now. One that is
/// already gone is named as such rather than reported as a failed write.
pub(crate) fn require_item(parent: &Dir, name: &OsStr) -> HostResult<cap_std::fs::Metadata> {
    parent.symlink_metadata(Path::new(name)).map_err(|error| {
        if error.kind() == io::ErrorKind::NotFound {
            HostError::new(
                ErrorCode::NotFound,
                format!("{} no longer exists", name.to_string_lossy()),
            )
        } else {
            HostError::io(
                &error,
                format!("{} could not be inspected", name.to_string_lossy()),
            )
        }
    })
}

fn display_name(relative: &Path) -> String {
    relative
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "the checkout".to_owned())
}

/// The sentence the operator reads for a failed change, with the code the
/// caller branches on.
fn describe(error: &io::Error, name: &str, folder: &str) -> HostError {
    let mut described = HostError::io(error, String::new());
    described.message = match error.kind() {
        io::ErrorKind::AlreadyExists => format!("{name} already exists in {folder}"),
        io::ErrorKind::NotFound => format!("The folder {folder} no longer exists"),
        io::ErrorKind::PermissionDenied if described.code == ErrorCode::OutsideRoot => {
            format!("{name} is outside the checkout")
        }
        io::ErrorKind::PermissionDenied => format!("{folder} is not writable"),
        io::ErrorKind::CrossesDevices => {
            "Items can only be moved within the same volume".to_owned()
        }
        _ => format!("{name} could not be written: {error}"),
    };
    described
}
