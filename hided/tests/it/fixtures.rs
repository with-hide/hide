//! The HOME of a daemon a test starts, on every system: the one place a
//! test makes one, so no test daemon runs under a HOME the kit reads as the
//! account's own (docs/TESTING.md, A daemon's HOME is a fixture's).

use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use hide_platform::fs::in_use::{first_in_use, held_by_another};
use hide_platform::fs::lock::{Lock, Mode, Waited, lock_file, lock_file_blocking};
use hide_platform::fs::private;

/// What a fixture folder's owner file adds to the folder's name: it sits
/// beside the folder, not in it, so it outlives every step of the folder's
/// removal ([`FixtureRoot`]).
const OWNER_SUFFIX: &str = ".hide-fixture-root";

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
    fixture_root_in(&temporary, prefix)
}

/// [`fixture_root`] in `temporary`.
fn fixture_root_in(temporary: &Path, prefix: &str) -> FixtureRoot {
    remove_ended(temporary);
    let path = tempfile::Builder::new()
        .prefix(prefix)
        .tempdir_in(temporary)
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
    /// A folder a process still holds is left to the next `fixture_root`;
    /// any other failure to remove it fails the test, after the failure the
    /// test is already unwinding from, if any.
    fn drop(&mut self) {
        let Some(owner) = self.owner.take() else {
            return;
        };
        let Err(error) = remove(&self.path, owner) else {
            return;
        };
        let failure = format!(
            "the fixture folder {} could not be removed: {error}",
            self.path.display()
        );
        if still_held(&self.path, &error) {
            eprintln!("{failure}; a process still holds it, and the next fixture_root tries again");
        } else if std::thread::panicking() {
            eprintln!("{failure}");
        } else {
            panic!("{failure}");
        }
    }
}

/// The owner file of the fixture folder `folder`.
fn owner_file(folder: &Path) -> PathBuf {
    let mut name = folder.as_os_str().to_owned();
    name.push(OWNER_SUFFIX);
    PathBuf::from(name)
}

/// Holds the owner file of the new fixture folder `folder`. The file is
/// locked before it has the name [`remove_ended`] looks for, so no other
/// test ever finds it free while this one lives.
fn own(folder: &Path) -> io::Result<Lock> {
    let owner = owner_file(folder);
    let mut staged = owner.clone().into_os_string();
    staged.push(".new");
    let staged = PathBuf::from(staged);
    let held = private::create_new_file(&staged)
        .and_then(|file| lock_file_blocking(file, Mode::Exclusive))
        .and_then(|lock| std::fs::rename(&staged, &owner).map(|()| lock));
    if held.is_err() {
        let _ = std::fs::remove_file(&staged);
    }
    held
}

/// Removes each fixture folder in `temporary` whose test has ended: one
/// whose owner file is this account's own regular file and free.
/// A folder with no owner file, made by a build before them, is left alone,
/// since nothing tells it from one a test of that build still uses; so is
/// another account's. A folder a process still holds is left to the next
/// try; any other failure fails the test that met it, once every folder
/// was tried, since nothing will remove that folder on its own.
fn remove_ended(temporary: &Path) {
    let mut failed = Vec::new();
    let entries = std::fs::read_dir(temporary)
        .unwrap_or_else(|error| panic!("{}: {error}", temporary.display()));
    for entry in entries {
        let name = match entry {
            Ok(entry) => entry.file_name(),
            Err(error) => {
                failed.push(format!("{}: {error}", temporary.display()));
                continue;
            }
        };
        // A name that is the suffix alone would name `temporary` itself.
        let Some(folder) = name
            .to_str()
            .and_then(|name| name.strip_suffix(OWNER_SUFFIX))
            .filter(|folder| !folder.is_empty())
        else {
            continue;
        };
        let folder = temporary.join(folder);
        // Opened as the name itself: a link, a folder or another account's
        // file there is no owner file of this account's.
        let ended = private::open_own_file(&owner_file(&folder), false)
            .and_then(|file| lock_file(file, Mode::Exclusive, Duration::ZERO, &|| false));
        let removed = match ended {
            Ok(Waited::Locked(owner)) => match own_folder(&folder) {
                Ok(true) => remove(&folder, owner),
                // A link or another account's folder has its name.
                Ok(false) => continue,
                Err(error) => Err(error),
            },
            // Its test still runs.
            Ok(_) => continue,
            // Not this account's owner file, or another try removed it.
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
        match removed {
            Ok(()) => {}
            Err(error) if still_held(&folder, &error) => eprintln!(
                "the ended fixture folder {} is left to the next fixture_root: a process still \
                 holds it: {error}",
                folder.display()
            ),
            Err(error) => failed.push(format!("{}: {error}", folder.display())),
        }
    }
    assert!(
        failed.is_empty(),
        "fixture folders whose tests ended could not be removed; remove them by hand: {failed:#?}"
    );
}

/// Whether `folder` is this account's own folder, not a link to one, or
/// nothing is there any more.
fn own_folder(folder: &Path) -> io::Result<bool> {
    match std::fs::symlink_metadata(folder) {
        Ok(found) => Ok(found.is_dir() && private::owned_by_current_user(folder)?),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(true),
        Err(error) => Err(error),
    }
}

/// Removes the fixture folder `folder` while `owner` holds its owner file,
/// then the owner file, which so outlives every step of the folder's
/// removal: a folder any step left still has it for the next try. What
/// another try removed first is no error.
fn remove(folder: &Path, owner: Lock) -> io::Result<()> {
    let gone = |removed: io::Result<()>| match removed {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    };
    gone(std::fs::remove_dir_all(folder))?;
    drop(owner);
    gone(std::fs::remove_file(owner_file(folder)))
}

/// Whether `error`, from removing `folder`, says a process still holds a
/// file in it (Windows refuses to remove a file in use, or a folder a
/// process works in) or wrote into it while it was being removed, as one a
/// test left that is still ending does. That passes on its own, and the
/// next `fixture_root` tries again.
fn still_held(folder: &Path, error: &io::Error) -> bool {
    error.kind() == io::ErrorKind::DirectoryNotEmpty
        || held_by_another(error)
        || first_in_use(folder).is_ok_and(|held| held.is_some())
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

/// What a test a runner killed leaves in `temporary`: its folder, with a
/// build in it, and, unless it is a build's from before them, its owner
/// file, which nobody holds once that test's process is gone.
fn left_by_a_killed_test(temporary: &Path, owner: bool) -> PathBuf {
    let folder = tempfile::Builder::new()
        .prefix("hx")
        .tempdir_in(temporary)
        .unwrap()
        .keep();
    let build = folder.join("home").join("build");
    std::fs::create_dir_all(&build).unwrap();
    std::fs::write(build.join("hided"), "a build").unwrap();
    if owner {
        std::fs::write(owner_file(&folder), "").unwrap();
    }
    folder
}

/// A fixture folder is removed once no test holds it, and never before: a
/// folder whose owner file nobody holds, as a test a runner killed leaves
/// it, goes with the next `fixture_root`; the folder of a test that still
/// runs stays, and so does one with no owner file, made by a build before
/// them, or one whose owner file is not a file; a folder its test drops
/// leaves nothing (with-hide/hide#3167). Each part runs in a temporary
/// folder of its own, which no other test's `fixture_root` looks into.
#[test]
fn a_fixture_folder_is_removed_once_no_test_holds_it_and_never_before() {
    let temporary = tempfile::tempdir().unwrap();
    let temporary = temporary.path();
    let running = fixture_root_in(temporary, "hx");
    let killed = left_by_a_killed_test(temporary, true);
    let older = left_by_a_killed_test(temporary, false);
    // A folder where its owner file should be is no owner file.
    let not_owned = left_by_a_killed_test(temporary, false);
    std::fs::create_dir(owner_file(&not_owned)).unwrap();

    let next = fixture_root_in(temporary, "hx");

    assert!(
        !killed.exists() && !owner_file(&killed).exists(),
        "the folder no test holds is still there: {}",
        killed.display()
    );
    assert!(
        running.path().is_dir() && owner_file(running.path()).is_file(),
        "the folder of a running test was removed: {}",
        running.path().display()
    );
    for kept in [&older, &not_owned] {
        assert!(
            kept.join("home").join("build").join("hided").is_file(),
            "a folder with no owner file was removed: {}",
            kept.display()
        );
    }
    let dropped = [running.path().to_owned(), next.path().to_owned()];
    drop((running, next));
    for folder in dropped {
        assert!(
            !folder.exists() && !owner_file(&folder).exists(),
            "a dropped fixture folder is still there: {}",
            folder.display()
        );
    }
}

/// A fixture folder whose removal failed keeps its owner file and goes
/// with a later `fixture_root` once what kept it is gone. On Windows a
/// process that still holds a file in it keeps it, which passes on its own
/// and fails no test; elsewhere a folder its test made read-only keeps it,
/// which nothing settles, so the test that met it fails and says so.
#[test]
fn a_fixture_folder_whose_removal_failed_goes_with_a_later_fixture_root() {
    let temporary = tempfile::tempdir().unwrap();
    let temporary = temporary.path();
    let killed = left_by_a_killed_test(temporary, true);
    let stuck = killed.join("home").join("build");
    #[cfg(windows)]
    let held = {
        use std::os::windows::fs::OpenOptionsExt;
        std::fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(stuck.join("hided"))
            .unwrap()
    };
    #[cfg(unix)]
    let mode = |mode| {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&stuck, std::fs::Permissions::from_mode(mode)).unwrap();
    };
    #[cfg(unix)]
    mode(0o500);

    let tried = std::panic::catch_unwind(|| fixture_root_in(temporary, "hx"));

    assert!(
        stuck.join("hided").is_file() && owner_file(&killed).is_file(),
        "a folder that could not be removed lost its owner file: {}",
        killed.display()
    );
    assert_eq!(
        tried.is_ok(),
        cfg!(windows),
        "whether the test that met the folder failed"
    );
    drop(tried);
    #[cfg(windows)]
    drop(held);
    #[cfg(unix)]
    mode(0o700);

    let next = fixture_root_in(temporary, "hx");

    assert!(
        !killed.exists() && !owner_file(&killed).exists(),
        "the folder is still there once nothing kept it: {}",
        killed.display()
    );
    drop(next);
}
