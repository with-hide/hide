//! A folder some names below a trusted one, judged name by name: each is a
//! folder of this account and no link, so a link at any of them never lends
//! the caller a folder outside the one it trusts, for what it makes, uses or
//! removes there.
//!
//! The trusted folder is read with its links followed; the names below it
//! are never followed. A name refused is `PermissionDenied`, naming it, and
//! a failure to read or change one is the error the system gave.

use std::io;
use std::path::{Path, PathBuf};

use super::identity::canonical;
use super::private::{create_dir_all, own_dir};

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
                return Err(refused(&at));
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
/// and nothing is removed; a folder already gone is removed.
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
    match sys::remove(&base, above, last) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        removed => removed,
    }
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

fn refused(at: &Path) -> io::Error {
    io::Error::new(
        io::ErrorKind::PermissionDenied,
        format!("{} is a link or not a folder", at.display()),
    )
}

#[cfg(unix)]
mod sys {
    use std::ffi::{CStr, CString, OsStr};
    use std::io;
    use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
    use std::os::unix::ffi::OsStrExt;
    use std::path::Path;

    /// Opens `name` in the folder `dir` as a folder, never through a link.
    fn open_at(dir: RawFd, name: &CStr, at: &Path) -> io::Result<OwnedFd> {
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
            let error = io::Error::last_os_error();
            return Err(match error.raw_os_error() {
                Some(libc::ELOOP | libc::ENOTDIR) => super::refused(at),
                _ => error,
            });
        }
        // SAFETY: `fd` was just opened and nothing else owns it.
        Ok(unsafe { OwnedFd::from_raw_fd(fd) })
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
        loop {
            // SAFETY: `stream` is open until `closedir` below; errno is read
            // only when `readdir` returns null.
            let entry = unsafe { libc::readdir(stream) };
            if entry.is_null() {
                break;
            }
            // SAFETY: `entry` points at a record `readdir` filled, valid
            // until the next call on `stream`.
            let name = unsafe { CStr::from_ptr((*entry).d_name.as_ptr()) };
            if name.to_bytes() != b"." && name.to_bytes() != b".." {
                names.push(name.to_owned());
            }
        }
        // SAFETY: `stream` is open and closed once.
        unsafe { libc::closedir(stream) };
        Ok(names)
    }

    /// Removes `name` in the open folder `parent` with what it holds,
    /// every step relative to an open folder.
    fn remove_tree(parent: &OwnedFd, name: &CStr, at: &Path) -> io::Result<()> {
        let dir = open_at(parent.as_raw_fd(), name, at)?;
        for entry in entries(&dir)? {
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
                remove_tree(&dir, &entry, &at.join(OsStr::from_bytes(entry.as_bytes())))?;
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
        let mut dir = open_at(libc::AT_FDCWD, &base_name, base)?;
        let mut at = base.to_path_buf();
        for name in above {
            at.push(name);
            dir = open_at(dir.as_raw_fd(), &c_name(OsStr::new(name))?, &at)?;
        }
        at.push(last);
        remove_tree(&dir, &c_name(OsStr::new(last))?, &at)
    }
}

#[cfg(windows)]
mod sys {
    use std::fs;
    use std::io;
    use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
    use std::path::Path;

    use windows_sys::Win32::Storage::FileSystem::{
        FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
        FILE_READ_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE,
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
            return Err(super::refused(at));
        }
        Ok(folder)
    }

    pub(super) fn remove(base: &Path, above: &[&str], last: &str) -> io::Result<()> {
        // Each folder on the way is held until the removal ends, so none of
        // them becomes a link meanwhile; the standard removal below never
        // follows a link or junction inside.
        let mut at = base.to_path_buf();
        let mut held = vec![hold(&at)?];
        for name in above {
            at.push(name);
            held.push(hold(&at)?);
        }
        at.push(last);
        drop(hold(&at)?);
        let removed = fs::remove_dir_all(&at);
        drop(held);
        removed
    }
}
