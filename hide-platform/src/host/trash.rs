//! The system's Trash: the Recycle Bin on Windows, the account's Trash on
//! macOS, the freedesktop trash on Linux.
//!
//! An item goes there from its own place, because what a system's Restore
//! gives back is the path the item was taken from. Each system is handed a
//! path, so another item could come to stand at it between the caller's look
//! and the system's move, and none can be told to wait: macOS and Linux have
//! no such hold, and the Windows shell refuses an item anyone holds. So what
//! the Trash holds afterwards is looked at again, and an item other than the
//! one the caller checked goes back to its place. Nothing is ever deleted: a
//! volume with no Trash refuses, and the item stays.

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
    let item = Item::at(&place)?;
    if item.id()? != checked {
        return Ok(Trashed::Replaced);
    }
    hand_over(&place, &item)
}

/// One item, wherever it is moved to. Its number names it on macOS and Linux;
/// on Windows it is kept open, for exFAT numbers a file by the place of its
/// entry, which a move changes. The handle asks no access, so it refuses
/// nobody the item.
struct Item {
    #[cfg(unix)]
    id: FileId,
    #[cfg(windows)]
    open: fs::File,
}

impl Item {
    fn at(place: &Path) -> io::Result<Self> {
        Ok(Self {
            #[cfg(unix)]
            id: identity::file_id_nofollow(place)?,
            #[cfg(windows)]
            open: crate::fs::open_for_query(place, false)?,
        })
    }

    fn id(&self) -> io::Result<FileId> {
        #[cfg(unix)]
        return Ok(self.id);
        #[cfg(windows)]
        return identity::file_id_of(&self.open);
    }
}

fn hand_over(place: &Path, checked: &Item) -> io::Result<Trashed> {
    let kept = sys::trash(place)?;
    if identity::file_id_nofollow(&kept.item)? == checked.id()? {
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

#[cfg(target_os = "macos")]
mod sys {
    use std::io;
    use std::path::{Path, PathBuf};

    use objc2_foundation::{NSFileManager, NSString, NSURL};

    use super::Kept;

    /// `NSFileManager`, not Finder: Finder's route runs `osascript` and asks
    /// for Automation permission on first use, which an SSH session cannot
    /// answer. It records the item's place for Finder's Put Back all the same.
    pub(super) fn trash(place: &Path) -> io::Result<Kept> {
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
    pub(super) fn trash(place: &Path) -> io::Result<Kept> {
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
    use std::io;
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

    /// The shell's own report of one deletion: where the item is kept.
    #[implement(IFileOperationProgressSink)]
    struct Watch(Rc<RefCell<Option<PathBuf>>>);

    #[allow(non_snake_case)]
    impl IFileOperationProgressSink_Impl for Watch_Impl {
        /// The shell deletes for good what it cannot recycle, and says so only
        /// here: a network share, a drive or an account with no Recycle Bin,
        /// an item larger than it holds.
        fn PreDeleteItem(&self, flags: u32, _: Ref<IShellItem>) -> Result<()> {
            eprintln!("M193 pre flags {flags:#x}");
            if flags & TSF_DELETE_RECYCLE_IF_POSSIBLE.0 as u32 == 0 {
                return Err(E_ABORT.into());
            }
            Ok(())
        }

        fn PostDeleteItem(
            &self,
            flags: u32,
            _: Ref<IShellItem>,
            result: HRESULT,
            kept: Ref<IShellItem>,
        ) -> Result<()> {
            eprintln!(
                "M193 post flags {flags:#x} {result:?} kept {}",
                kept.is_some()
            );
            if let Some(kept) = kept.as_ref() {
                // SAFETY: the shell allocates the text and it is freed once,
                // after it is read.
                let path = unsafe {
                    let text = kept.GetDisplayName(SIGDN_FILESYSPATH)?;
                    let path = text.to_hstring();
                    CoTaskMemFree(Some(text.as_ptr().cast_const().cast()));
                    path
                };
                *self.0.borrow_mut() = Some(PathBuf::from(path.to_os_string()));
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

    /// # Safety
    ///
    /// COM is initialized on this thread.
    unsafe fn recycle(name: &HSTRING, watch: IFileOperationProgressSink) -> Result<()> {
        unsafe {
            let item: IShellItem = SHCreateItemFromParsingName(name, None)?;
            let operation: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
            operation.SetOperationFlags(FOF_NO_UI | FOFX_RECYCLEONDELETE | FOFX_EARLYFAILURE)?;
            operation.DeleteItem(&item, &watch)?;
            operation.PerformOperations()
        }
    }

    pub(super) fn trash(place: &Path) -> io::Result<Kept> {
        // The shell reads no `\\?\` path.
        let name = place
            .to_str()
            .and_then(short_verbatim)
            .map_or_else(|| HSTRING::from(place), HSTRING::from);
        let kept = Rc::new(RefCell::new(None));
        let _com = Com::new()?;
        // SAFETY: calls on interfaces this thread made in its own apartment,
        // with arguments that outlive them.
        unsafe { recycle(&name, Watch(kept.clone()).into()) }.map_err(|error| {
            io::Error::other(if error.code() == E_ABORT {
                "no Recycle Bin of its drive can keep it".to_owned()
            } else {
                format!("the shell answered {:#010x}", error.code().0)
            })
        })?;
        let item: PathBuf = kept
            .take()
            .ok_or_else(|| io::Error::other("the shell did not say where it is kept"))?;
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
            hand_over(&place, &Item::at(&checked).unwrap()).unwrap(),
            Trashed::Replaced
        );
        assert_eq!(fs::read_to_string(&place).unwrap(), "swapped in");
    }
}

#[cfg(all(test, windows))]
mod m193 {
    use std::path::Path;
    use std::process::Command;
    use std::time::Duration;

    use super::*;
    use crate::fs::lock::{self, Mode};

    fn powershell(script: &str) -> String {
        let output = Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-Command", script])
            .output()
            .unwrap();
        let said = format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(output.status.success(), "{said}");
        said
    }

    struct Volume {
        image: PathBuf,
        root: PathBuf,
        _folder: tempfile::TempDir,
    }

    impl Volume {
        fn new(system: &str, letter: char) -> Self {
            let folder = tempfile::tempdir().unwrap();
            let image = folder.path().join("volume.vhdx");
            let script = folder.path().join("make.txt");
            fs::write(
                &script,
                format!(
                    "create vdisk file=\"{0}\" maximum=20000 type=expandable\r\nselect vdisk file=\"{0}\"\r\nattach vdisk\r\nconvert gpt\r\ncreate partition primary\r\nassign letter={letter}\r\n",
                    image.display()
                ),
            )
            .unwrap();
            powershell(&format!("diskpart /s '{}'", script.display()));
            powershell(&format!(
                "Format-Volume -DriveLetter {letter} -FileSystem {system} -Confirm:$false -Force | Out-String"
            ));
            Self {
                image,
                root: PathBuf::from(format!("{letter}:\\")),
                _folder: folder,
            }
        }
    }

    impl Drop for Volume {
        fn drop(&mut self) {
            let _ = Command::new("powershell.exe")
                .args([
                    "-NoProfile",
                    "-Command",
                    &format!("Dismount-DiskImage -ImagePath '{}'", self.image.display()),
                ])
                .output();
        }
    }

    fn look(what: &str, root: &Path) {
        let project = root.join("dev").join("project");
        fs::create_dir_all(project.join("sub").join("deep")).unwrap();
        fs::write(project.join("sub").join("deep").join("in.txt"), "in").unwrap();
        fs::write(project.join("m193file.txt"), "a").unwrap();
        fs::write(project.join("m193other.txt"), "other").unwrap();
        let mut read_only = fs::metadata(project.join("m193other.txt"))
            .unwrap()
            .permissions();
        read_only.set_readonly(true);
        let id = |path: &Path| identity::file_id_nofollow(path);
        println!(
            "M193 {what} root {:?} project {:?} file {:?} other {:?}",
            id(root),
            id(&project),
            id(&project.join("m193file.txt")),
            id(&project.join("m193other.txt"))
        );
        // The same file under another name and in another folder.
        fs::rename(project.join("m193file.txt"), project.join("renamed.txt")).unwrap();
        println!("M193 {what} renamed {:?}", id(&project.join("renamed.txt")));
        fs::rename(
            project.join("renamed.txt"),
            project.join("sub").join("m193file.txt"),
        )
        .unwrap();
        println!(
            "M193 {what} moved {:?}",
            id(&project.join("sub").join("m193file.txt"))
        );
        fs::rename(
            project.join("sub").join("m193file.txt"),
            project.join("m193file.txt"),
        )
        .unwrap();
        println!("M193 {what} back {:?}", id(&project.join("m193file.txt")));
        let before = id(&project.join("sub"));
        fs::rename(project.join("sub"), project.join("sub2")).unwrap();
        fs::create_dir(project.join("into")).unwrap();
        fs::rename(project.join("sub2"), project.join("into").join("sub")).unwrap();
        println!(
            "M193 {what} folder {before:?} moved {:?}",
            id(&project.join("into").join("sub"))
        );
        fs::rename(project.join("into").join("sub"), project.join("sub")).unwrap();

        let dir = crate::fs::open_dir(&project).unwrap();
        println!(
            "M193 {what} exchange {:?}",
            atomic::exchange(
                &dir,
                OsStr::new("m193file.txt"),
                OsStr::new("m193other.txt")
            )
        );
        println!(
            "M193 {what} contents {:?} {:?}",
            fs::read_to_string(project.join("m193file.txt")),
            fs::read_to_string(project.join("m193other.txt"))
        );
        println!(
            "M193 {what} no-replace {:?}",
            atomic::rename_no_replace(
                &dir,
                OsStr::new("m193file.txt"),
                &dir,
                OsStr::new("m193other.txt")
            )
            .map_err(|e| (e.kind(), e.to_string()))
        );
        println!(
            "M193 {what} link {:?}",
            fs::hard_link(project.join("m193other.txt"), project.join("linked.txt"))
                .map_err(|e| (e.kind(), e.to_string()))
        );
        println!(
            "M193 {what} lock {:?}",
            lock::lock_dir(&dir, Mode::Exclusive, Duration::from_secs(1), &|| false).is_ok()
        );
        println!("M193 {what} sync {:?}", atomic::sync_dir(&dir));

        let linked =
            std::os::windows::fs::symlink_dir(project.join("sub"), project.join("m193link"));
        println!("M193 {what} symlink {linked:?}");
        for name in ["m193file.txt", "sub", "m193link", "m193other.txt"] {
            let Ok(checked) = identity::entry_id(&dir, OsStr::new(name)) else {
                continue;
            };
            let held = crate::fs::open_for_query(&project.join(name), false).unwrap();
            println!(
                "M193 {what} trash {name}: {:?}",
                trash(&dir, OsStr::new(name), checked).map_err(|e| (e.kind(), e.to_string()))
            );
            println!(
                "M193 {what} trash {name}: left {:?}, held is at {:?} as {:?}",
                fs::symlink_metadata(project.join(name)).is_ok(),
                identity::path_of(&held),
                identity::file_id_of(&held)
            );
        }
        // A swapped item.
        fs::write(project.join("m193swap.txt"), "swapped in").unwrap();
        fs::write(project.join("m193was.txt"), "checked").unwrap();
        let swap = project.join("m193swap.txt");
        println!(
            "M193 {what} swapped {:?}, there again {:?}",
            hand_over(&swap, &Item::at(&project.join("m193was.txt")).unwrap())
                .map_err(|e| (e.kind(), e.to_string())),
            fs::read_to_string(project.join("m193swap.txt"))
        );
        // A long path.
        let mut long = project.clone();
        for _ in 0..5 {
            long.push("p".repeat(60));
        }
        let long = PathBuf::from(format!(r"\\?\{}", long.display()));
        if !what.starts_with("share") {
            fs::create_dir_all(&long).unwrap();
            fs::write(long.join("m193long.txt"), "long").unwrap();
            let folder = crate::fs::open_dir(&long).unwrap();
            let checked = identity::entry_id(&folder, OsStr::new("m193long.txt")).unwrap();
            println!(
                "M193 {what} long {:?}, left {}",
                trash(&folder, OsStr::new("m193long.txt"), checked)
                    .map_err(|e| (e.kind(), e.to_string())),
                long.join("m193long.txt").exists()
            );
        }
        for item in ::trash::os_limited::list().unwrap() {
            if item
                .original_parent
                .display()
                .to_string()
                .contains("project")
            {
                println!(
                    "M193 {what} bin holds {:?} from {:?} id {:?}",
                    item.name, item.original_parent, item.id
                );
            }
        }
    }

    #[test]
    fn a_first_drive() {
        let folder = tempfile::tempdir().unwrap();
        look("C", folder.path());
    }

    #[test]
    fn a_share() {
        let folder = tempfile::tempdir().unwrap();
        let real = identity::canonical(folder.path()).unwrap();
        let share = real
            .display()
            .to_string()
            .replacen("C:", r"\\localhost\C$", 1);
        println!("M193 share {share}");
        look("share", Path::new(&share));
    }

    #[test]
    fn b_ntfs() {
        let volume = Volume::new("NTFS", 'S');
        look("ntfs", &volume.root);
    }

    #[test]
    fn b_refs() {
        let volume = Volume::new("ReFS", 'R');
        look("refs", &volume.root);
    }

    #[test]
    fn b_exfat() {
        let volume = Volume::new("exFAT", 'E');
        look("exfat", &volume.root);
    }
}
