//! The HOME of a daemon a test starts, on every system: the one place a
//! test makes one, so no test daemon runs under a HOME the kit reads as the
//! account's own (docs/TESTING.md, A daemon's HOME is a fixture's).

use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use hide_platform::fs::lock::{Lock, Mode, Waited, lock_file, lock_file_blocking};

/// The file directly inside a fixture folder that its test holds locked for
/// as long as it uses the folder ([`FixtureRoot`]).
const ROOT_OWNER_FILE: &str = ".hide-fixture-root";

/// A folder for the HOMEs of the daemons a test starts: in the system's
/// temporary folder as the account's own home names it, the only place a
/// marked HOME is read as a fixture's (`hide_kit::layout::fixture_home`).
/// `TMPDIR` is not that place on a Mac, so `tempfile::tempdir()` is not
/// this.
///
/// It first removes the fixture folders there whose tests have ended
/// without removing them ([`FixtureRoot`]).
pub fn fixture_root(prefix: &str) -> FixtureRoot {
    let temporary = if cfg!(windows) {
        hide_platform::user_agents::account_home()
            .expect("the account's home")
            .join("AppData")
            .join("Local")
            .join("Temp")
    } else {
        PathBuf::from("/tmp")
    };
    remove_ended(&temporary);
    let path = tempfile::Builder::new()
        .prefix(prefix)
        .tempdir_in(&temporary)
        .expect("a folder in the system's temporary folder")
        .keep();
    match own(&path) {
        Ok(owner) => FixtureRoot {
            path,
            owner: Some(owner),
        },
        Err(error) => {
            let _ = std::fs::remove_dir_all(&path);
            panic!(
                "the fixture folder {}'s owner lock: {error}",
                path.display()
            );
        }
    }
}

/// A fixture folder ([`fixture_root`]), removed when it is dropped. Its
/// test holds the folder's owner file locked while it uses it, and the
/// system lets that lock go with the test's process however it ends, so a
/// folder a runner's timeout or a cancelled job left is one whose lock
/// anyone can take, and the next `fixture_root` on the machine removes it.
/// A killed core-update test's folder holds four debug builds of `hided`
/// and `hide`, and seventeen such folders filled 28 GB of the Mac mini's
/// disk (with-hide/hide#3167).
pub struct FixtureRoot {
    path: PathBuf,
    owner: Option<Lock>,
}

impl FixtureRoot {
    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for FixtureRoot {
    fn drop(&mut self) {
        let Some(owner) = self.owner.take() else {
            return;
        };
        if let Err(error) = remove_owned(&self.path, owner) {
            eprintln!(
                "the fixture folder {} is left to the next fixture_root: {error}",
                self.path.display()
            );
        }
    }
}

/// Holds the owner file of the new fixture folder `path`. The file is
/// locked before it has the name [`remove_ended`] looks for, so no other
/// test ever finds it free while this one lives.
fn own(path: &Path) -> io::Result<Lock> {
    let staged = path.join(format!("{ROOT_OWNER_FILE}.new"));
    let file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&staged)?;
    let owner = lock_file_blocking(file, Mode::Exclusive)?;
    std::fs::rename(&staged, path.join(ROOT_OWNER_FILE))?;
    Ok(owner)
}

/// Removes each fixture folder in `temporary` whose test has ended: one
/// whose owner file is there and free. A folder with no owner file, made by
/// a build before them, is left alone, since nothing tells it from one a
/// test of that build still uses; so is another account's.
fn remove_ended(temporary: &Path) {
    let entries = std::fs::read_dir(temporary)
        .unwrap_or_else(|error| panic!("{}: {error}", temporary.display()));
    for entry in entries {
        let folder = match entry {
            Ok(entry) if entry.file_type().is_ok_and(|kind| kind.is_dir()) => entry.path(),
            Ok(_) => continue,
            Err(error) => {
                eprintln!("{}: {error}", temporary.display());
                continue;
            }
        };
        let ended = std::fs::File::open(folder.join(ROOT_OWNER_FILE))
            .and_then(|file| lock_file(file, Mode::Exclusive, Duration::ZERO, &|| false));
        let removed = match ended {
            Ok(Waited::Locked(owner)) => remove_owned(&folder, owner),
            // Its test still runs.
            Ok(_) => continue,
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::NotFound | io::ErrorKind::PermissionDenied
                ) =>
            {
                continue;
            }
            Err(error) => Err(error),
        };
        if let Err(error) = removed {
            eprintln!(
                "the ended fixture folder {} is left to the next fixture_root: {error}",
                folder.display()
            );
        }
    }
}

/// Removes the fixture folder `folder` while `owner` holds its owner file:
/// all the rest first, and only once that is gone the owner file and the
/// folder, so a folder that could not be emptied (a program a test left
/// running from it on Windows) still has its owner file for the next try.
/// A part another try removed first is no error.
fn remove_owned(folder: &Path, owner: Lock) -> io::Result<()> {
    let gone = |removed: io::Result<()>| match removed {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    };
    let entries = match std::fs::read_dir(folder) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        entries => entries?,
    };
    for entry in entries {
        let entry = entry?;
        if entry.file_name() == ROOT_OWNER_FILE {
            continue;
        }
        let path = entry.path();
        // A folder, or a link that `remove_dir_all` takes away without
        // following it, a Windows link to a folder included.
        gone(if entry.file_type()?.is_file() {
            std::fs::remove_file(&path)
        } else {
            std::fs::remove_dir_all(&path)
        })?;
    }
    drop(owner);
    gone(std::fs::remove_file(folder.join(ROOT_OWNER_FILE)))?;
    gone(std::fs::remove_dir(folder))
}

/// Makes `home` the HOME of a daemon a test starts, marked as a fixture's.
/// The account is the one that runs the test whatever HOME says, and a
/// daemon under an unmarked HOME reaches what is that account's: a paired
/// core loads a login item into it (PRD device-connect-iroh D-41), which a
/// test that fails partway leaves there. A HOME the kit does not read as a
/// fixture's fails the test here, before any daemon starts under it.
pub fn fixture_home(home: &std::path::Path) {
    std::fs::create_dir_all(home).expect("the fixture HOME");
    std::fs::write(home.join(hide_kit::layout::FIXTURE_HOME_MARKER), "")
        .expect("the fixture HOME's marker");
    assert!(
        hide_kit::layout::fixture_home(home),
        "{} is not a fixture HOME (make its folder with `fixtures::fixture_root`): a daemon \
         under it would reach the login items of the account that runs this test",
        home.display()
    );
}

/// The lock a test holds on its fixture HOME's owner file
/// (`hided::env::FIXTURE_OWNER_FILE`) while it runs. Every `hided` under
/// that HOME ends once the lock is let go, which the system does with the
/// test's process however it ends, so a test a runner kills leaves none of
/// its daemons running, the ones it holds no handle to included (a core a
/// core update started; with-hide/hide#3119). Dropping it lets go too.
pub struct FixtureOwner {
    _lock: hide_platform::fs::lock::Lock,
}

/// Makes `home` a fixture HOME ([`fixture_home`]) this test owns
/// ([`FixtureOwner`]); taken before the first daemon starts under it.
pub fn own_fixture_home(home: &std::path::Path) -> FixtureOwner {
    fixture_home(home);
    let file = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(home.join(hided::env::FIXTURE_OWNER_FILE))
        .expect("the fixture HOME's owner file");
    let lock =
        hide_platform::fs::lock::lock_file_blocking(file, hide_platform::fs::lock::Mode::Exclusive)
            .expect("the fixture HOME's owner lock");
    FixtureOwner { _lock: lock }
}

/// A fixture folder is removed once no test holds it, and never before: a
/// folder whose owner file nobody holds, as a test a runner killed leaves
/// it, goes with the next `fixture_root`; the folder of a test that still
/// runs stays, and so does one with no owner file, made by a build before
/// them; a folder its test drops leaves nothing (with-hide/hide#3167).
#[test]
fn a_fixture_folder_is_removed_once_no_test_holds_it_and_never_before() {
    let running = fixture_root("hx");
    let temporary = running.path().parent().unwrap().to_owned();
    let left = |owner: bool| {
        let folder = tempfile::Builder::new()
            .prefix("hx")
            .tempdir_in(&temporary)
            .unwrap()
            .keep();
        let build = folder.join("home").join("build");
        std::fs::create_dir_all(&build).unwrap();
        std::fs::write(build.join("hided"), "a build").unwrap();
        if owner {
            std::fs::write(folder.join(ROOT_OWNER_FILE), "").unwrap();
        }
        folder
    };
    let killed = left(true);
    let older = left(false);

    let next = fixture_root("hx");

    assert!(
        !killed.exists(),
        "the folder no test holds is still there: {}",
        killed.display()
    );
    assert!(
        running.path().join(ROOT_OWNER_FILE).is_file(),
        "the folder of a running test was removed: {}",
        running.path().display()
    );
    let older_kept = older.join("home").join("build").join("hided").is_file();
    std::fs::remove_dir_all(&older).unwrap();
    assert!(
        older_kept,
        "a folder with no owner file was removed: {}",
        older.display()
    );
    let dropped = [running.path().to_owned(), next.path().to_owned()];
    drop((running, next));
    for folder in dropped {
        assert!(
            !folder.exists(),
            "a dropped fixture folder is still there: {}",
            folder.display()
        );
    }
}
