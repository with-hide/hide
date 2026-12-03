//! A folder some names below a trusted one, judged name by name: each is a
//! folder of this account and no link, so a link at any of them never lends
//! the caller a folder outside the one it trusts, for what it makes, uses or
//! removes there.
//!
//! The trusted folder is read with its links followed; the names below it
//! are never followed. A refused boundary entry is marked by [`is_refusal`],
//! separately from an operating system error.

use std::io;
use std::path::{Path, PathBuf};

use super::identity::canonical;
use super::private::{DirectoryRefusal, create_dir_all, directory_refused, own_dir};

/// The folder `names` below `base`, as the machine spells it: with `make`,
/// `base` and each name are made owner-only when they are not there, and
/// nothing is made below a name refused; without it, a folder not there yet
/// is none. A name that is a link, not a folder, or another account's is
/// refused.
pub fn dir_below(base: &Path, names: &[&str], make: bool) -> io::Result<Option<PathBuf>> {
    check(names)?;
    if make {
        create_dir_all(base)?;
    }
    let mut at = match canonical(base) {
        Ok(base) => base,
        Err(error) if !make && error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    for name in names {
        at.push(name);
        if make {
            own_dir(&at)?;
            continue;
        }
        match std::fs::symlink_metadata(&at) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error),
            Ok(found) if found.file_type().is_symlink() || !found.is_dir() => {
                return Err(directory_refused(&at, "is a link or not a folder"));
            }
            Ok(_) => {}
        }
    }
    Ok(Some(at))
}

/// Removes the folder `names` below `base` with everything in it, through
/// the open folder that holds it, which was reached name by name from
/// `base`: a link swapped in at any name after it was judged never takes the
/// removal outside `base`. A name that is a link or not a folder is refused
/// and nothing is removed; a target missing when reached is already gone.
/// An error after opening the target, including a vanished child, is a
/// failed attempt. The caller can retry from the tree still on disk.
pub fn remove_dir_below(base: &Path, names: &[&str]) -> io::Result<()> {
    check(names)?;
    let Some((last, above)) = names.split_last() else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "no folder below the base is named",
        ));
    };
    let base = match canonical(base) {
        Ok(base) => base,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error),
    };
    sys::remove(&base, above, last)
}

/// A name is one folder's: never empty, `.`, `..` or one with a separator.
fn check(names: &[&str]) -> io::Result<()> {
    if names.iter().all(|name| {
        !name.is_empty() && *name != "." && *name != ".." && !name.contains(['/', '\\'])
    }) {
        Ok(())
    } else {
        Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "a name below the base is not one folder's",
        ))
    }
}

/// Whether the named boundary was refused, independent of the OS error kind.
pub fn is_refusal(error: &io::Error) -> bool {
    error
        .get_ref()
        .is_some_and(|inner| inner.is::<DirectoryRefusal>())
}

#[cfg(unix)]
mod sys {
    use std::ffi::{CStr, CString, OsStr};
    use std::io;
    use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
    use std::os::unix::ffi::OsStrExt;
    use std::path::Path;

    /// Opens `name` in the folder `dir` as a folder, never through a link.
    fn open_at(dir: RawFd, name: &CStr) -> io::Result<OwnedFd> {
        // SAFETY: `name` is a valid C string for the call, and the returned
        // descriptor is owned only here.
        let fd = unsafe {
            libc::openat(
                dir,
                name.as_ptr(),
                libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC,
            )
        };
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: `fd` was just opened and nothing else owns it.
        Ok(unsafe { OwnedFd::from_raw_fd(fd) })
    }

    fn named_dir(dir: RawFd, name: &CStr, at: &Path) -> io::Result<Option<OwnedFd>> {
        match open_at(dir, name) {
            Ok(opened) => Ok(Some(opened)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) if matches!(error.raw_os_error(), Some(libc::ELOOP | libc::ENOTDIR)) => {
                Err(super::directory_refused(at, "is a link or not a folder"))
            }
            Err(error) => Err(error),
        }
    }

    fn c_name(name: &OsStr) -> io::Result<CString> {
        CString::new(name.as_bytes())
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "a name holds a NUL"))
    }

    fn last_error_unless(result: libc::c_int) -> io::Result<()> {
        if result < 0 {
            Err(io::Error::last_os_error())
        } else {
            Ok(())
        }
    }

    /// The names in the open folder `dir`, `.` and `..` left out.
    fn entries(dir: &OwnedFd) -> io::Result<Vec<CString>> {
        // SAFETY: `dup` copies a descriptor this function borrows; the copy
        // is handed to `fdopendir`, which owns it until `closedir`.
        let copy = unsafe { libc::dup(dir.as_raw_fd()) };
        if copy < 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: `copy` is an open folder descriptor owned by nothing else.
        let stream = unsafe { libc::fdopendir(copy) };
        if stream.is_null() {
            let error = io::Error::last_os_error();
            // SAFETY: `fdopendir` failed, so `copy` is still ours to close.
            unsafe { libc::close(copy) };
            return Err(error);
        }
        let mut names = Vec::new();
        let read = loop {
            // POSIX distinguishes the end of a directory from a read error
            // by leaving errno alone only at the end.
            #[cfg(any(target_os = "linux", target_os = "macos"))]
            // SAFETY: errno is local to this thread.
            unsafe {
                #[cfg(target_os = "linux")]
                {
                    *libc::__errno_location() = 0;
                }
                #[cfg(target_os = "macos")]
                {
                    *libc::__error() = 0;
                }
            }
            // SAFETY: `stream` is open until `closedir` below; errno is read
            // only when `readdir` returns null.
            let entry = unsafe { libc::readdir(stream) };
            if entry.is_null() {
                #[cfg(any(target_os = "linux", target_os = "macos"))]
                {
                    let error = io::Error::last_os_error();
                    if error.raw_os_error() != Some(0) {
                        break Err(error);
                    }
                }
                break Ok(names);
            }
            // SAFETY: `entry` points at a record `readdir` filled, valid
            // until the next call on `stream`.
            let name = unsafe { CStr::from_ptr((*entry).d_name.as_ptr()) };
            if name.to_bytes() != b"." && name.to_bytes() != b".." {
                names.push(name.to_owned());
            }
        };
        // SAFETY: `stream` is open and closed once.
        unsafe { libc::closedir(stream) };
        read
    }

    /// Removes `name` in the open folder `parent` with what it holds,
    /// every step relative to an open folder.
    fn remove_tree(parent: &OwnedFd, name: &CStr, dir: OwnedFd) -> io::Result<()> {
        for entry in entries(&dir)? {
            #[cfg(test)]
            super::tests::after_list(OsStr::from_bytes(entry.as_bytes()));
            // SAFETY: `stat` is written by the call; `entry` is a valid C
            // string and `dir` is open.
            let mut stat: libc::stat = unsafe { std::mem::zeroed() };
            last_error_unless(unsafe {
                libc::fstatat(
                    dir.as_raw_fd(),
                    entry.as_ptr(),
                    &mut stat,
                    libc::AT_SYMLINK_NOFOLLOW,
                )
            })?;
            if stat.st_mode & libc::S_IFMT == libc::S_IFDIR {
                let child = open_at(dir.as_raw_fd(), &entry)?;
                remove_tree(&dir, &entry, child)?;
            } else {
                // SAFETY: as above.
                last_error_unless(unsafe { libc::unlinkat(dir.as_raw_fd(), entry.as_ptr(), 0) })?;
            }
        }
        // SAFETY: as above.
        last_error_unless(unsafe {
            libc::unlinkat(parent.as_raw_fd(), name.as_ptr(), libc::AT_REMOVEDIR)
        })
    }

    pub(super) fn remove(base: &Path, above: &[&str], last: &str) -> io::Result<()> {
        let base_name = c_name(base.as_os_str())?;
        let mut dir = match open_at(libc::AT_FDCWD, &base_name) {
            Ok(dir) => dir,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(error) => return Err(error),
        };
        let mut at = base.to_path_buf();
        for name in above {
            at.push(name);
            let Some(child) = named_dir(dir.as_raw_fd(), &c_name(OsStr::new(name))?, &at)? else {
                return Ok(());
            };
            dir = child;
        }
        at.push(last);
        let name = c_name(OsStr::new(last))?;
        let Some(target) = named_dir(dir.as_raw_fd(), &name, &at)? else {
            return Ok(());
        };
        remove_tree(&dir, &name, target)
    }
}

#[cfg(windows)]
mod sys {
    use std::fs;
    use std::io;
    use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
    use std::path::Path;

    use windows_sys::Win32::Storage::FileSystem::{
        FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS,
        FILE_FLAG_OPEN_REPARSE_POINT, FILE_READ_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE,
    };

    /// Opens the folder `at` as itself, shared for reading and writing but
    /// not for delete, so it cannot be renamed or replaced while it is held.
    fn hold(at: &Path) -> io::Result<fs::File> {
        let folder = fs::OpenOptions::new()
            .access_mode(FILE_READ_ATTRIBUTES)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
            .open(at)?;
        let metadata = folder.metadata()?;
        if metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 || !metadata.is_dir() {
            return Err(super::directory_refused(at, "is a link or not a folder"));
        }
        Ok(folder)
    }

    fn remove_tree(at: &Path, folder: fs::File) -> io::Result<()> {
        for child in fs::read_dir(at)? {
            let child = child?;
            #[cfg(test)]
            super::tests::after_list(&child.file_name());
            let path = child.path();
            let attributes = fs::symlink_metadata(&path)?.file_attributes();
            if attributes & FILE_ATTRIBUTE_DIRECTORY == 0 {
                fs::remove_file(&path)?;
            } else if attributes & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
                fs::remove_dir(&path)?;
            } else {
                // A child swapped for a link makes the walk incomplete.
                // It is not a refusal of the bot's folder boundary.
                let child = hold(&path).map_err(|error| {
                    if super::is_refusal(&error) {
                        io::Error::other(error.to_string())
                    } else {
                        error
                    }
                })?;
                remove_tree(&path, child)?;
            }
        }
        drop(folder);
        fs::remove_dir(at)
    }

    pub(super) fn remove(base: &Path, above: &[&str], last: &str) -> io::Result<()> {
        let mut at = base.to_path_buf();
        let mut held = Vec::with_capacity(above.len() + 1);
        let base = match hold(&at) {
            Ok(folder) => folder,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(error) => return Err(error),
        };
        held.push(base);
        for name in above {
            at.push(name);
            match hold(&at) {
                Ok(folder) => held.push(folder),
                Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
                Err(error) => return Err(error),
            }
        }
        at.push(last);
        let target = match hold(&at) {
            Ok(folder) => folder,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(error) => return Err(error),
        };
        remove_tree(&at, target)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::ffi::OsStr;
    use std::fs;

    thread_local! {
        static VANISH_AFTER_LIST: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
    }

    pub(super) fn after_list(name: &OsStr) {
        VANISH_AFTER_LIST.with_borrow_mut(|vanish| {
            if let Some(path) = vanish.as_deref()
                && path.file_name() == Some(name)
            {
                fs::remove_file(path).unwrap();
                *vanish = None;
            }
        });
    }

    #[test]
    fn a_child_vanishing_after_listing_leaves_the_removal_for_retry() {
        let root = tempfile::tempdir().unwrap();
        let base = canonical(root.path()).unwrap();
        let names = ["bots", "b1"];
        let target = dir_below(&base, &names, true).unwrap().unwrap();
        let child = target.join("vanishing");
        fs::write(&child, "child").unwrap();
        VANISH_AFTER_LIST.with_borrow_mut(|vanish| *vanish = Some(child.clone()));

        let error = remove_dir_below(&base, &names).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::NotFound);
        assert!(!is_refusal(&error));
        assert!(!child.exists());
        assert!(target.is_dir(), "the target has not been removed");
        remove_dir_below(&base, &names).unwrap();
        assert!(!target.exists());
    }
}
