//! The system's Trash: the Recycle Bin on Windows, the account's Trash on
//! macOS, the freedesktop trash on Linux.
//!
//! An item goes there from its own place, because what a system's Restore
//! gives back is the path the item was taken from. Each system is handed a
//! path, so another item could come to stand at it between the caller's look
//! and the system's move. Windows holds the item until the shell takes it;
//! macOS and Linux have no such hold. On every system what the Trash holds
//! afterwards is looked at again, and an item other than the one the caller
//! checked goes back to its place. Nothing is ever deleted: a volume with no
//! Trash refuses, and the item stays.

use std::ffi::OsStr;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::fs::Handle;
use crate::fs::atomic;
use crate::fs::identity::{self, FileId};

/// What became of an item handed to the Trash.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Trashed {
    /// The Trash holds it, and Restore brings it back to its place.
    Moved,
    /// Another item had taken its name. That one is at its place again, and
    /// nothing is in the Trash.
    Replaced,
}

/// An item as the Trash keeps it.
struct Kept {
    item: PathBuf,
    /// The file beside it that says where Restore puts it, where the system
    /// keeps one.
    note: Option<PathBuf>,
}

/// Moves the entry `name` of the open folder `parent` to the system's Trash
/// when it is still the entry `checked` names, a link's own.
pub fn trash(parent: &impl Handle, name: &OsStr, checked: FileId) -> io::Result<Trashed> {
    let place = identity::path_of(parent)?.join(name);
    let hold = sys::hold(&place)?;
    if identity::file_id_nofollow(&place)? != checked {
        return Ok(Trashed::Replaced);
    }
    hand_over(&place, hold, checked)
}

fn hand_over(place: &Path, hold: sys::Hold, checked: FileId) -> io::Result<Trashed> {
    let kept = sys::trash(place, hold)?;
    if identity::file_id_nofollow(&kept.item)? == checked {
        return Ok(Trashed::Moved);
    }
    atomic::rename_no_replace_path(&kept.item, place).map_err(|error| {
        io::Error::new(
            error.kind(),
            format!(
                "another item had taken its name and could not be put back ({error}); it is in the Trash as {}",
                kept.item.display()
            ),
        )
    })?;
    if let Some(note) = kept.note {
        fs::remove_file(note)?;
    }
    Ok(Trashed::Replaced)
}

/// Nothing on macOS and Linux keeps another program from renaming an item.
#[cfg(unix)]
mod no_hold {
    pub(super) struct Hold;

    pub(super) fn hold(_: &std::path::Path) -> std::io::Result<Hold> {
        Ok(Hold)
    }
}

#[cfg(target_os = "macos")]
mod sys {
    use std::io;
    use std::path::{Path, PathBuf};

    use objc2_foundation::{NSFileManager, NSString, NSURL};

    use super::Kept;
    pub(super) use super::no_hold::{Hold, hold};

    /// `NSFileManager`, not Finder: Finder's route runs `osascript` and asks
    /// for Automation permission on first use, which an SSH session cannot
    /// answer. It records the item's place for Finder's Put Back all the same.
    pub(super) fn trash(place: &Path, _: Hold) -> io::Result<Kept> {
        let path = place
            .to_str()
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "its name is not text"))?;
        let url = NSURL::fileURLWithPath(&NSString::from_str(path));
        let mut kept = None;
        NSFileManager::defaultManager()
            .trashItemAtURL_resultingItemURL_error(&url, Some(&mut kept))
            .map_err(|error| io::Error::other(error.localizedDescription().to_string()))?;
        let item = kept
            .and_then(|url| url.path())
            .ok_or_else(|| io::Error::other("the Trash did not say where it is"))?;
        Ok(Kept {
            item: PathBuf::from(item.to_string()),
            note: None,
        })
    }
}

#[cfg(not(any(target_os = "macos", windows)))]
mod sys {
    use std::fs;
    use std::io::{self, Write};
    use std::os::unix::ffi::OsStrExt;
    use std::path::{Path, PathBuf};

    use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, percent_encode};

    use super::Kept;
    pub(super) use super::no_hold::{Hold, hold};
    use crate::fs::{atomic, identity, private};

    /// What a path keeps as it is written in a note.
    const NOTE: &AsciiSet = &NON_ALPHANUMERIC
        .remove(b'/')
        .remove(b'-')
        .remove(b'_')
        .remove(b'.')
        .remove(b'~');

    /// The freedesktop trash (its specification 1.0): the item goes into
    /// `files` by a rename, under a free name its note in `info` reserves.
    pub(super) fn trash(place: &Path, _: Hold) -> io::Result<Kept> {
        let name = place
            .file_name()
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "it has no name"))?;
        let (folder, written) = folder_for(place)?;
        let (files, info) = (folder.join("files"), folder.join("info"));
        private::create_dir_all(&files)?;
        private::create_dir_all(&info)?;
        let text = format!(
            "[Trash Info]\nPath={}\nDeletionDate={}\n",
            percent_encode(written.as_os_str().as_bytes(), NOTE),
            local_time(),
        );
        let mut copy = 1;
        loop {
            let mut kept = name.to_owned();
            if copy > 1 {
                kept.push(format!(".{copy}"));
            }
            copy += 1;
            let item = files.join(&kept);
            kept.push(".trashinfo");
            let note = info.join(kept);
            let mut file = match private::create_new_file(&note) {
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                made => made?,
            };
            let moved = file
                .write_all(text.as_bytes())
                .and_then(|()| atomic::rename_no_replace_path(place, &item));
            let Err(error) = moved else {
                return Ok(Kept {
                    item,
                    note: Some(note),
                });
            };
            fs::remove_file(&note)?;
            if error.kind() != io::ErrorKind::AlreadyExists {
                return Err(error);
            }
        }
    }

    /// The trash folder on `place`'s own volume, and `place` as a note there
    /// writes it: the home's with the whole path, or for another volume the
    /// account's `.Trash-<uid>` at its top with the path below that.
    fn folder_for(place: &Path) -> io::Result<(PathBuf, PathBuf)> {
        let volume = |path: &Path| identity::file_id(path).map(|id| id.volume());
        let parent = place.parent().unwrap_or(place);
        let own = volume(parent)?;
        let home = match std::env::var_os("XDG_DATA_HOME").map(PathBuf::from) {
            Some(data) if data.is_absolute() => data,
            _ => crate::host::home_dir()?.join(".local").join("share"),
        }
        .join("Trash");
        private::create_dir_all(&home)?;
        if volume(&home)? == own {
            return Ok((home, place.to_owned()));
        }
        let top = parent
            .ancestors()
            .take_while(|folder| volume(folder).is_ok_and(|volume| volume == own))
            .last()
            .unwrap_or(parent);
        // SAFETY: the call takes nothing and cannot fail.
        let folder = top.join(format!(".Trash-{}", unsafe { libc::getuid() }));
        private::own_dir(&folder)?;
        Ok((folder, place.strip_prefix(top).unwrap_or(place).to_owned()))
    }

    fn local_time() -> String {
        // SAFETY: `tm` is plain numbers and a null pointer, valid as zeroes;
        // both calls read and write only the values given here.
        let now = unsafe {
            let seconds = libc::time(std::ptr::null_mut());
            let mut now: libc::tm = std::mem::zeroed();
            libc::localtime_r(&seconds, &mut now);
            now
        };
        format!(
            "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}",
            now.tm_year + 1900,
            now.tm_mon + 1,
            now.tm_mday,
            now.tm_hour,
            now.tm_min,
            now.tm_sec
        )
    }
}

#[cfg(windows)]
mod sys {
    use std::cell::RefCell;
    use std::fs;
    use std::io;
    use std::os::windows::fs::OpenOptionsExt;
    use std::path::{Path, PathBuf};
    use std::rc::Rc;

    use windows::Win32::Foundation::E_ABORT;
    use windows::Win32::System::Com::{
        CLSCTX_ALL, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoCreateInstance,
        CoInitializeEx, CoTaskMemFree, CoUninitialize,
    };
    use windows::Win32::UI::Shell::{
        FOF_NO_UI, FOFX_EARLYFAILURE, FOFX_RECYCLEONDELETE, FileOperation, IFileOperation,
        IFileOperationProgressSink, IFileOperationProgressSink_Impl, IShellItem,
        SHCreateItemFromParsingName, SIGDN_FILESYSPATH, TSF_DELETE_RECYCLE_IF_POSSIBLE,
    };
    use windows_core::{HRESULT, HSTRING, PCWSTR, Ref, Result, implement};
    use windows_sys::Win32::Storage::FileSystem::{
        DELETE, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_READ,
        FILE_SHARE_WRITE,
    };

    use super::Kept;
    use crate::fs::identity::short_verbatim;

    /// COM on this thread for as long as it lives.
    struct Com;

    impl Com {
        fn new() -> io::Result<Self> {
            // SAFETY: balanced by the drop, on the same thread.
            unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) }
                .ok()?;
            Ok(Self)
        }
    }

    impl Drop for Com {
        fn drop(&mut self) {
            // SAFETY: `new` succeeded on this thread.
            unsafe { CoUninitialize() };
        }
    }

    /// An item open without delete sharing: no other program can rename,
    /// replace or delete it. `DELETE` is the right the move itself needs, and
    /// Windows counts no open that asks for less.
    pub(super) struct Hold(#[allow(dead_code)] fs::File);

    pub(super) fn hold(place: &Path) -> io::Result<Hold> {
        fs::OpenOptions::new()
            .access_mode(DELETE)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
            .open(place)
            .map(Hold)
    }

    /// The shell's own report of one deletion.
    #[implement(IFileOperationProgressSink)]
    struct Watch {
        /// Let go as the shell takes the item, whose move it would refuse.
        hold: RefCell<Option<Hold>>,
        kept: Rc<RefCell<Option<PathBuf>>>,
    }

    #[allow(non_snake_case)]
    impl IFileOperationProgressSink_Impl for Watch_Impl {
        /// The shell deletes for good what it cannot recycle, and says so only
        /// here: a network share, a drive or an account with no Recycle Bin,
        /// an item larger than it holds.
        fn PreDeleteItem(&self, flags: u32, _: Ref<IShellItem>) -> Result<()> {
            if flags & TSF_DELETE_RECYCLE_IF_POSSIBLE.0 as u32 == 0 {
                return Err(E_ABORT.into());
            }
            self.hold.take();
            Ok(())
        }

        fn PostDeleteItem(
            &self,
            flags: u32,
            _: Ref<IShellItem>,
            result: HRESULT,
            kept: Ref<IShellItem>,
        ) -> Result<()> {
            if let Some(kept) = kept.as_ref() {
                // SAFETY: the shell allocates the text and it is freed once,
                // after it is read.
                let path = unsafe {
                    let text = kept.GetDisplayName(SIGDN_FILESYSPATH)?;
                    let path = text.to_hstring();
                    CoTaskMemFree(Some(text.as_ptr().cast()));
                    path
                };
                *self.kept.borrow_mut() = Some(PathBuf::from(path.to_os_string()));
            }
            Ok(())
        }

        fn StartOperations(&self) -> Result<()> {
            Ok(())
        }
        fn FinishOperations(&self, _: HRESULT) -> Result<()> {
            Ok(())
        }
        fn PreRenameItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> Result<()> {
            Ok(())
        }
        fn PostRenameItem(
            &self,
            _: u32,
            _: Ref<IShellItem>,
            _: &PCWSTR,
            _: HRESULT,
            _: Ref<IShellItem>,
        ) -> Result<()> {
            Ok(())
        }
        fn PreMoveItem(
            &self,
            _: u32,
            _: Ref<IShellItem>,
            _: Ref<IShellItem>,
            _: &PCWSTR,
        ) -> Result<()> {
            Ok(())
        }
        fn PostMoveItem(
            &self,
            _: u32,
            _: Ref<IShellItem>,
            _: Ref<IShellItem>,
            _: &PCWSTR,
            _: HRESULT,
            _: Ref<IShellItem>,
        ) -> Result<()> {
            Ok(())
        }
        fn PreCopyItem(
            &self,
            _: u32,
            _: Ref<IShellItem>,
            _: Ref<IShellItem>,
            _: &PCWSTR,
        ) -> Result<()> {
            Ok(())
        }
        fn PostCopyItem(
            &self,
            _: u32,
            _: Ref<IShellItem>,
            _: Ref<IShellItem>,
            _: &PCWSTR,
            _: HRESULT,
            _: Ref<IShellItem>,
        ) -> Result<()> {
            Ok(())
        }
        fn PreNewItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> Result<()> {
            Ok(())
        }
        fn PostNewItem(
            &self,
            _: u32,
            _: Ref<IShellItem>,
            _: &PCWSTR,
            _: &PCWSTR,
            _: u32,
            _: HRESULT,
            _: Ref<IShellItem>,
        ) -> Result<()> {
            Ok(())
        }
        fn UpdateProgress(&self, _: u32, _: u32) -> Result<()> {
            Ok(())
        }
        fn ResetTimer(&self) -> Result<()> {
            Ok(())
        }
        fn PauseTimer(&self) -> Result<()> {
            Ok(())
        }
        fn ResumeTimer(&self) -> Result<()> {
            Ok(())
        }
    }

    pub(super) fn trash(place: &Path, hold: Hold) -> io::Result<Kept> {
        // The shell reads no `\\?\` path.
        let name = place
            .to_str()
            .and_then(short_verbatim)
            .map_or_else(|| HSTRING::from(place), HSTRING::from);
        let kept = Rc::new(RefCell::new(None));
        let _com = Com::new()?;
        // SAFETY: calls on interfaces this thread made in its own apartment,
        // with arguments that outlive them.
        let aborted = unsafe {
            let item: IShellItem = SHCreateItemFromParsingName(&name, None)?;
            let operation: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
            operation.SetOperationFlags(FOF_NO_UI | FOFX_RECYCLEONDELETE | FOFX_EARLYFAILURE)?;
            let watch: IFileOperationProgressSink = Watch {
                hold: RefCell::new(Some(hold)),
                kept: kept.clone(),
            }
            .into();
            operation.DeleteItem(&item, &watch)?;
            operation.PerformOperations()?;
            operation.GetAnyOperationsAborted()?.as_bool()
        };
        let item: PathBuf = kept
            .take()
            .ok_or_else(|| io::Error::other("the Recycle Bin did not take it"))?;
        // `$RNAME` is the item and `$INAME` its note.
        let note = item
            .file_name()
            .and_then(|name| name.to_str()?.strip_prefix("$R"))
            .map(|name| item.with_file_name(format!("$I{name}")));
        Ok(Kept { item, note })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The system takes a path, so another item may stand there by the time
    /// it does: that one was never confirmed, and it does not stay taken.
    #[test]
    fn an_item_that_took_the_checked_ones_name_is_put_back() {
        let folder = tempfile::Builder::new()
            .prefix("hide-trash-swap-")
            .tempdir()
            .unwrap();
        let place = identity::canonical(folder.path())
            .unwrap()
            .join(folder.path().file_name().unwrap());
        let checked = folder.path().join("checked");
        fs::write(&checked, "checked").unwrap();
        fs::write(&place, "swapped in").unwrap();
        assert_eq!(
            hand_over(
                &place,
                sys::hold(&place).unwrap(),
                identity::file_id(&checked).unwrap()
            )
            .unwrap(),
            Trashed::Replaced
        );
        assert_eq!(fs::read_to_string(&place).unwrap(), "swapped in");
    }
}
