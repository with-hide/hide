//! The Explorer's listing of one folder inside a checkout.

use std::cmp::Ordering;
use std::path::Path;

use cap_std::fs::Dir;

use crate::error::{ErrorCode, HostError, HostResult};
pub use hide_node_link::list::{Entry, LIST_CAP, Listing};

/// The one name the Explorer hides: the repository's own directory.
const GIT_DIR_NAME: &str = ".git";

/// The children of `relative` under `dir`: files and directories, hidden
/// names included, `.git` left out, directories first and then the natural
/// order the Explorer uses.
///
/// A child that is neither a file nor a directory, and a symlink whose target
/// leaves `dir` or resolves to nothing, is not a row: the listing never
/// describes a path outside the checkout, not even as a name.
///
/// `real_root` is the canonical path `dir` was opened at. The handle refuses
/// every absolute link target, so one whose resolution lies under
/// `real_root` is followed as that relative path, through the same handle;
/// the resolution only classifies the row and never opens anything.
///
/// When the root is the account's home folder (`home`), its top level also
/// leaves out the names [`home_clutter`] names, for tidiness and speed: a
/// typed path or a link still opens them (PRD home-folder-project D-04).
pub fn list(
    dir: &Dir,
    relative: &Path,
    real_root: &Path,
    home: Option<&Path>,
) -> HostResult<Listing> {
    let top_of_home = relative.as_os_str().is_empty()
        && home.is_some_and(|home| crate::register::is_home(real_root, home));
    list_where(dir, relative, real_root, |name| {
        name == GIT_DIR_NAME || (top_of_home && home_clutter(name))
    })
}

/// The name of the folder a system keeps an account's app data in, at the
/// top of the home folder: macOS' `Library`, Windows' `AppData`; the other
/// systems keep theirs in hidden folders, which [`home_clutter`] leaves out
/// already.
pub const APP_DATA_DIR: Option<&str> = if cfg!(target_os = "macos") {
    Some("Library")
} else if cfg!(windows) {
    Some("AppData")
} else {
    None
};

/// Whether a top-level name of the home folder is left out of the Explorer's
/// listing and the file index of a project that is the home folder: a hidden
/// name (a leading dot) or the system's app-data folder.
pub fn home_clutter(name: &str) -> bool {
    name.starts_with('.') || APP_DATA_DIR == Some(name)
}

/// [`list`] with the caller's own names to leave out (`skip`), which are
/// passed over before the cap counts them, so a folder of hidden names
/// never fills a listing that shows none of them.
pub fn list_where(
    dir: &Dir,
    relative: &Path,
    real_root: &Path,
    skip: impl Fn(&str) -> bool,
) -> HostResult<Listing> {
    let folder = if relative.as_os_str().is_empty() {
        dir.try_clone()
            .map_err(|error| HostError::io(&error, "The folder could not be opened"))?
    } else {
        dir.open_dir(relative)
            .map_err(|error| HostError::io(&error, "The folder could not be opened"))?
    };
    let read = folder
        .entries()
        .map_err(|error| HostError::io(&error, "The folder could not be read"))?;
    let mut entries = Vec::new();
    let mut truncated = false;
    for item in read {
        let Ok(item) = item else { continue };
        let name = item.file_name();
        let Some(name) = name.to_str() else { continue };
        if skip(name) {
            continue;
        }
        let Ok(file_type) = item.file_type() else {
            continue;
        };
        let is_directory = if file_type.is_symlink() {
            // cap-std follows the link only while it stays inside `dir`.
            let target = folder.metadata(Path::new(name)).or_else(|error| {
                let link = read_link_text(&folder, name).map_err(|_| error)?;
                if !link.is_absolute() {
                    return Err(std::io::Error::from(std::io::ErrorKind::PermissionDenied));
                }
                let resolved = hide_platform::fs::identity::canonical(&link)?;
                let inside = resolved
                    .strip_prefix(real_root)
                    .map_err(|_| std::io::Error::from(std::io::ErrorKind::PermissionDenied))?;
                dir.metadata(inside)
            });
            match target {
                Ok(target) if target.is_dir() => true,
                Ok(target) if target.is_file() => false,
                _ => continue,
            }
        } else if file_type.is_dir() {
            true
        } else if file_type.is_file() {
            false
        } else {
            continue;
        };
        if entries.len() == LIST_CAP {
            truncated = true;
            break;
        }
        let inode = match crate::mutate::item_inode(&folder, std::ffi::OsStr::new(name)) {
            Ok(inode) => inode,
            // The entry went between the read and the look.
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => {
                return Err(HostError::io(&error, "The folder could not be read"));
            }
        };
        entries.push(Entry {
            name: name.to_owned(),
            is_directory,
            inode,
        });
    }
    entries.sort_by(|left, right| {
        right
            .is_directory
            .cmp(&left.is_directory)
            .then_with(|| natural_cmp(&left.name, &right.name))
    });
    Ok(Listing { entries, truncated })
}

/// A link's target as written. cap-std refuses to return an absolute one,
/// which is exactly the case the caller needs to classify.
#[cfg(unix)]
fn read_link_text(folder: &Dir, name: &str) -> std::io::Result<std::path::PathBuf> {
    use std::ffi::{CString, OsStr};
    use std::os::fd::AsRawFd;
    use std::os::unix::ffi::OsStrExt;
    let name = CString::new(name)?;
    let mut buffer = vec![0u8; libc::PATH_MAX as usize];
    let read = unsafe {
        libc::readlinkat(
            folder.as_raw_fd(),
            name.as_ptr(),
            buffer.as_mut_ptr().cast(),
            buffer.len(),
        )
    };
    if read < 0 {
        return Err(std::io::Error::last_os_error());
    }
    buffer.truncate(read as usize);
    Ok(OsStr::from_bytes(&buffer).into())
}

#[cfg(not(unix))]
fn read_link_text(_folder: &Dir, _name: &str) -> std::io::Result<std::path::PathBuf> {
    Err(std::io::Error::from(std::io::ErrorKind::Unsupported))
}

/// Refuses a listing request whose folder is a file, with the code a caller
/// maps to `not_a_directory`.
/// The most paths one stamp request names: the Explorer watch cap, the same
/// on this machine (`hided/src/watch.rs`) and on a device.
pub const MAX_STAMPED_FOLDERS: usize = 64;

/// A fingerprint of each path's own entry, for the Explorer's watch (PRD
/// S5.5 B43) and the shown files' watch: for a folder, which directory the
/// path names and when its list of names last changed, so a changed stamp
/// means the folder is worth listing again; for a regular file, which file
/// the path names, when it was last written and its size, so a changed stamp
/// means the file is worth reading again. Each path is opened from the root
/// handle, so a path that leaves the checkout or names neither is `None`
/// rather than an error that would hide the other paths' answers.
pub fn stamps(dir: &Dir, folders: &[String]) -> HostResult<Vec<Option<String>>> {
    if folders.len() > MAX_STAMPED_FOLDERS {
        return Err(HostError::new(
            ErrorCode::TooLarge,
            format!("At most {MAX_STAMPED_FOLDERS} folders are watched at once"),
        ));
    }
    folders
        .iter()
        .map(|folder| {
            let relative = crate::root::relative_path(folder)?;
            let opened = if relative.as_os_str().is_empty() {
                dir.try_clone()
            } else {
                dir.open_dir(&relative)
            };
            Ok(opened
                .ok()
                .and_then(|folder| folder_stamp(&folder))
                .or_else(|| file_stamp(dir, &relative)))
        })
        .collect()
}

fn folder_stamp(folder: &Dir) -> Option<String> {
    let id = hide_platform::fs::identity::file_id_of(folder).ok()?;
    entry_stamp(id.volume(), id.index(), &folder.dir_metadata().ok()?)
}

/// A regular file's stamp: its entry's and its size, since a write within the
/// clock's resolution can leave the modification time alone.
fn file_stamp(dir: &Dir, relative: &Path) -> Option<String> {
    let metadata = dir
        .metadata(relative)
        .ok()
        .filter(cap_std::fs::Metadata::is_file)?;
    #[cfg(unix)]
    let (volume, index) = {
        use cap_std::fs::MetadataExt;
        (metadata.dev(), u128::from(metadata.ino()))
    };
    // Windows names a file only through a handle: one that asks for no access,
    // which a program that holds the file to itself does not refuse.
    #[cfg(windows)]
    let (volume, index) = {
        use cap_std::fs::OpenOptionsExt;
        let mut options = cap_std::fs::OpenOptions::new();
        options.access_mode(0);
        let file = dir.open_with(relative, &options).ok()?;
        let id = hide_platform::fs::identity::file_id_of(&file).ok()?;
        (id.volume(), id.index())
    };
    Some(format!(
        "{}:{}",
        entry_stamp(volume, index, &metadata)?,
        metadata.len()
    ))
}

/// Which entry it is and when it was last changed: one put in its place in the
/// same instant, or with the same time, is another entry.
fn entry_stamp(volume: u64, index: u128, metadata: &cap_std::fs::Metadata) -> Option<String> {
    let modified = metadata
        .modified()
        .ok()?
        .into_std()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?
        .as_nanos();
    Some(format!("{volume}:{index}:{modified}"))
}

/// Opens `relative` under `dir` to read it as a regular file. The open
/// itself never waits: a FIFO with no writer, or a device, opens at once on
/// Unix (`O_NONBLOCK`, and no terminal becomes this process's), and the
/// opened handle is refused unless it is a regular file, so a name swapped
/// for another kind between a look and the open reads nothing either.
/// Windows has no such files at a path.
pub fn open_regular_file(dir: &Dir, relative: &Path) -> std::io::Result<std::fs::File> {
    let mut options = cap_std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use cap_std::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NONBLOCK | libc::O_NOCTTY);
    }
    let file = dir.open_with(relative, &options)?.into_std();
    if !file.metadata()?.is_file() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            format!("{} is not a regular file", relative.display()),
        ));
    }
    Ok(file)
}

pub fn require_directory(dir: &Dir, relative: &Path) -> HostResult<()> {
    if relative.as_os_str().is_empty() {
        return Ok(());
    }
    let metadata = dir
        .metadata(relative)
        .map_err(|error| HostError::io(&error, "The folder could not be opened"))?;
    if metadata.is_dir() {
        Ok(())
    } else {
        Err(HostError::new(
            ErrorCode::NotADirectory,
            "The path is not a folder",
        ))
    }
}

/// The order the Explorer shows names in: case-insensitive, with a run
/// of digits compared as a number, so `file2` sorts before `file10`.
/// `localizedStandardCompare` is the rule the approved line names and this is
/// that rule's comparable part; a tie keeps the order the folder was read in.
pub fn natural_cmp(left: &str, right: &str) -> Ordering {
    let mut left = left.chars().flat_map(char::to_lowercase).peekable();
    let mut right = right.chars().flat_map(char::to_lowercase).peekable();
    loop {
        match (left.peek().copied(), right.peek().copied()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(l), Some(r)) if l.is_ascii_digit() && r.is_ascii_digit() => {
                let left_run = take_digits(&mut left);
                let right_run = take_digits(&mut right);
                let order = number_order(&left_run, &right_run);
                if order != Ordering::Equal {
                    return order;
                }
            }
            (Some(l), Some(r)) => {
                left.next();
                right.next();
                let order = l.cmp(&r);
                if order != Ordering::Equal {
                    return order;
                }
            }
        }
    }
}

fn take_digits(iter: &mut std::iter::Peekable<impl Iterator<Item = char>>) -> String {
    let mut run = String::new();
    while let Some(digit) = iter.peek().copied() {
        if !digit.is_ascii_digit() {
            break;
        }
        run.push(digit);
        iter.next();
    }
    run
}

/// Two digit runs by their value; leading zeros do not count.
fn number_order(left: &str, right: &str) -> Ordering {
    let left = left.trim_start_matches('0');
    let right = right.trim_start_matches('0');
    left.len().cmp(&right.len()).then_with(|| left.cmp(right))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_sort_case_insensitively_and_by_the_value_of_a_digit_run() {
        let mut names = vec!["File10.txt", "file2.txt", "beta", "Beta2", "alpha"];
        names.sort_by(|left, right| natural_cmp(left, right));
        assert_eq!(
            names,
            vec!["alpha", "beta", "Beta2", "file2.txt", "File10.txt"]
        );
        assert_eq!(natural_cmp("007", "7"), Ordering::Equal);
        assert_eq!(natural_cmp("a", "a "), Ordering::Less);
    }
}
