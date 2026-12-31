//! The contract of `hide_platform::host`, stated as what a caller observes.
//! The same file runs on macOS, Linux and Windows. The Herdr folders it
//! names are the ones Herdr v0.9.5 reads (`persist/io.rs`), for moving a
//! 1.1 session into the core's own engine.

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::Command;

use hide_platform::host;

#[test]
fn the_home_folder_is_an_absolute_folder_that_exists() {
    let home = host::home_dir().unwrap();
    assert!(home.is_absolute(), "{}", home.display());
    assert!(home.is_dir(), "{} is not a folder", home.display());
}

#[test]
fn the_state_folder_under_a_home_is_the_systems_own_convention() {
    let home = std::env::temp_dir().join("example-home");
    let expected = if cfg!(target_os = "macos") {
        home.join("Library").join("Application Support")
    } else if cfg!(windows) {
        home.join("AppData").join("Local")
    } else {
        home.join(".local").join("state")
    };
    assert_eq!(host::state_dir_under(&home), expected);
    // Without a variable that moves it, the account's state folder is the
    // one under its home.
    let home_only = variables(vec![(host::HOME_VARIABLE, home.clone())]);
    if !cfg!(windows) {
        assert_eq!(host::state_dir_from(&home_only).unwrap(), expected);
    }
}

#[test]
fn the_state_folder_is_the_accounts_own() {
    let state = host::state_dir().unwrap();
    assert!(state.is_absolute(), "{}", state.display());
    if std::env::var_os("XDG_STATE_HOME").is_none() {
        let home = host::home_dir().unwrap();
        assert!(
            state.starts_with(&home),
            "{} is not under {}",
            state.display(),
            home.display()
        );
    }
}

/// A folder holding a file named like the program that the system would not
/// run: no execute bit on Unix, no extension on Windows.
fn decoy(name: &str) -> tempfile::TempDir {
    let folder = tempfile::tempdir().unwrap();
    fs::write(folder.path().join(name), b"not a program").unwrap();
    folder
}

fn path_with_first(first: &Path) -> std::ffi::OsString {
    let mut folders = vec![first.to_path_buf()];
    folders.extend(std::env::split_paths(&host::login_path().unwrap()));
    std::env::join_paths(folders).unwrap()
}

#[test]
fn git_is_found_on_the_login_path_and_runs() {
    let git = host::find_program(&host::login_path().unwrap(), "git").expect("git on PATH");
    assert!(git.is_absolute(), "{}", git.display());
    let output = Command::new(&git).arg("--version").output().unwrap();
    assert!(
        output.status.success(),
        "{} --version failed",
        git.display()
    );
    assert!(String::from_utf8_lossy(&output.stdout).starts_with("git version"));
}

#[test]
fn a_file_the_system_would_not_run_is_passed_over() {
    let decoy = decoy("git");
    let git = host::find_program(&path_with_first(decoy.path()), "git").expect("git on PATH");
    assert!(
        !git.starts_with(decoy.path()),
        "{} is not a program",
        git.display()
    );
}

#[test]
fn a_missing_program_is_not_found() {
    assert_eq!(
        host::find_program(
            &host::login_path().unwrap(),
            "hide-platform-no-such-program"
        ),
        None
    );
}

#[test]
fn the_default_shell_when_there_is_one_is_a_file_that_exists() {
    match host::default_shell() {
        Ok(shell) => {
            assert!(shell.is_absolute(), "{}", shell.display());
            assert!(shell.is_file(), "{} does not exist", shell.display());
        }
        // Windows always names its command interpreter; a Unix process may
        // be started without SHELL, and then there is no answer to give.
        Err(error) if cfg!(windows) => panic!("{error}"),
        Err(error) => {
            assert_eq!(error.kind(), ErrorKind::NotFound, "{error}");
            assert!(std::env::var_os("SHELL").is_none());
        }
    }
}

/// A stand-in login shell: `body` runs first, as startup files do, then the
/// command the caller passed with `-ilc`.
#[cfg(unix)]
fn fake_shell(folder: &Path, body: &str) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let shell = folder.join("shell");
    fs::write(
        &shell,
        format!("#!/bin/sh\n{body}\n[ \"$1\" = -ilc ] || exit 64\neval \"$2\"\n"),
    )
    .unwrap();
    fs::set_permissions(&shell, fs::Permissions::from_mode(0o755)).unwrap();
    shell
}

#[cfg(unix)]
#[test]
fn the_login_shell_path_is_what_its_startup_files_set_past_what_they_print() {
    use std::sync::atomic::AtomicBool;
    use std::time::Duration;
    let folder = tempfile::tempdir().unwrap();
    let home = folder.path().join("home");
    let shell = fake_shell(
        folder.path(),
        "echo 'Last login: today'\necho 'nvm: warning' >&2\nPATH=\"$HOME/.grok/bin:$PATH\"\nexport PATH",
    );

    let path = host::login_shell(
        &shell,
        &home,
        Duration::from_secs(10),
        &AtomicBool::new(false),
    )
    .unwrap()
    .path;

    let folders: Vec<PathBuf> = std::env::split_paths(&path).collect();
    // The shell ran with the home it was given, not this process's.
    assert_eq!(folders[0], home.join(".grok/bin"), "{path:?}");
    assert!(folders.len() > 1, "the inherited folders follow: {path:?}");
}

/// A variable this process has that the account's login variables do not
/// name, such as one the test runner set: the account's environment must not
/// carry it.
fn a_variable_only_this_process_has() -> Option<String> {
    std::env::vars_os()
        .filter_map(|(name, _)| name.into_string().ok())
        .find(|name| {
            !hide_platform::process::LOGIN_CHILD_VARIABLES
                .iter()
                .any(|login| login.eq_ignore_ascii_case(name))
                && !name.starts_with('=')
        })
}

/// What a caller starts a program with from the login shell's answer: what
/// the startup files export, a value with a line break whole, and neither the
/// shell's own variables nor one only this process has.
#[cfg(unix)]
#[test]
fn the_login_shell_environment_is_what_its_startup_files_export_over_the_login_variables() {
    use std::ffi::OsString;
    use std::sync::atomic::AtomicBool;
    use std::time::Duration;
    let folder = tempfile::tempdir().unwrap();
    let home = folder.path().join("home");
    let shell = fake_shell(
        folder.path(),
        "echo 'Last login: today'\nPROVIDER_KEY='one\ntwo'\nexport PROVIDER_KEY\ncd /",
    );

    let environment = host::login_shell(
        &shell,
        &home,
        Duration::from_secs(10),
        &AtomicBool::new(false),
    )
    .unwrap()
    .environment
    .unwrap();

    let value = |name: &str| {
        environment
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.clone())
    };
    assert_eq!(value("PROVIDER_KEY"), Some(OsString::from("one\ntwo")));
    assert_eq!(value("HOME"), Some(home.into_os_string()));
    for own in ["PWD", "OLDPWD", "SHLVL", "_"] {
        assert_eq!(value(own), None, "{own}");
    }
    if let Some(name) = a_variable_only_this_process_has() {
        assert_eq!(
            value(&name),
            None,
            "{name} is this process's, not the account's"
        );
    }
}

/// An `env` that cannot list with NUL ends (or fails) leaves the
/// environment unread, while the `PATH` read beside it still holds.
#[cfg(unix)]
#[test]
fn a_login_shell_whose_env_cannot_list_still_answers_its_path() {
    use std::sync::atomic::AtomicBool;
    use std::time::Duration;
    let folder = tempfile::tempdir().unwrap();
    let home = folder.path().join("home");
    let bin = folder.path().join("bin");
    fs::create_dir_all(&bin).unwrap();
    crate::stand_ins::program(&bin.join("env"), "#!/bin/sh\nprintf 'A=1\\nB=2\\n'\n");
    let shell = fake_shell(
        folder.path(),
        &format!("PATH=\"{}:$PATH\"\nexport PATH", bin.display()),
    );

    let read = host::login_shell(
        &shell,
        &home,
        Duration::from_secs(10),
        &AtomicBool::new(false),
    )
    .unwrap();

    assert_eq!(
        std::env::split_paths(&read.path).next(),
        Some(bin),
        "{:?}",
        read.path
    );
    assert!(read.environment.is_err(), "{:?}", read.environment);
}

#[cfg(unix)]
#[test]
fn a_login_shell_that_prints_no_path_or_never_answers_is_refused_in_time() {
    use std::sync::atomic::AtomicBool;
    use std::time::{Duration, Instant};
    let folder = tempfile::tempdir().unwrap();
    let silent = fake_shell(folder.path(), "exit 0");
    let error = host::login_shell(
        &silent,
        folder.path(),
        Duration::from_secs(10),
        &AtomicBool::new(false),
    )
    .unwrap_err();
    assert_eq!(error.kind(), ErrorKind::InvalidData, "{error}");

    let hanging = folder.path().join("hanging");
    fs::create_dir(&hanging).unwrap();
    let hanging = fake_shell(&hanging, "sleep 30");
    let started = Instant::now();
    let error = host::login_shell(
        &hanging,
        folder.path(),
        Duration::from_millis(500),
        &AtomicBool::new(false),
    )
    .unwrap_err();
    assert_eq!(error.kind(), ErrorKind::TimedOut, "{error}");
    assert!(started.elapsed() < Duration::from_secs(10));
}

/// Windows builds the account's environment for a sign-in: the account's
/// own folders are in it, and a variable only this process has is not. macOS
/// and Linux build none; the login shell sets it up there.
#[test]
fn the_account_environment_is_the_sign_in_s_on_windows_only() {
    let environment = match host::account_environment() {
        Ok(environment) => environment,
        Err(error) if cfg!(windows) => panic!("{error}"),
        Err(error) => {
            assert_eq!(error.kind(), ErrorKind::Unsupported, "{error}");
            return;
        }
    };
    let has = |name: &str| {
        environment
            .iter()
            .any(|(key, _)| key.to_string_lossy().eq_ignore_ascii_case(name))
    };
    assert!(has("SystemRoot") && has("USERPROFILE"), "{environment:?}");
    if let Some(name) = a_variable_only_this_process_has() {
        assert!(!has(&name), "{name} is this process's, not the account's");
    }
}

#[cfg(windows)]
#[test]
fn windows_has_no_login_shell_to_ask() {
    use std::sync::atomic::AtomicBool;
    let error = host::login_shell(
        &host::default_shell().unwrap(),
        &host::home_dir().unwrap(),
        std::time::Duration::from_secs(1),
        &AtomicBool::new(false),
    )
    .unwrap_err();
    assert_eq!(error.kind(), ErrorKind::Unsupported, "{error}");
}

#[test]
fn the_tailscale_location_is_absolute_where_the_system_has_one() {
    match host::tailscale_cli() {
        Ok(cli) => assert!(cli.is_absolute(), "{}", cli.display()),
        Err(error) if cfg!(target_os = "linux") => {
            assert_eq!(error.kind(), ErrorKind::Unsupported, "{error}")
        }
        Err(error) => panic!("{error}"),
    }
}

#[test]
fn the_machine_names_itself_the_same_way_twice() {
    let name = host::name().unwrap();
    assert!(!name.is_empty());
    assert_eq!(host::name().unwrap(), name);
    // What another machine shows it as: never the local network's spelling.
    let shown = host::computer_name().unwrap();
    assert!(!shown.trim().is_empty());
    assert!(!shown.to_ascii_lowercase().ends_with(".local"), "{shown}");
    assert_eq!(host::computer_name().unwrap(), shown);
    let id = host::machine_id().unwrap();
    assert!(!id.is_empty());
    assert!(
        !id.chars().any(char::is_whitespace),
        "machine identities contain no whitespace"
    );
    assert!(
        id == id.to_lowercase(),
        "lineage identities use one spelling"
    );
    assert!(
        host::machine_id().unwrap() == id,
        "the native machine identity is stable"
    );
    #[cfg(target_os = "macos")]
    assert!(
        id.len() == 36
            && id.bytes().enumerate().all(|(index, byte)| {
                if matches!(index, 8 | 13 | 18 | 23) {
                    byte == b'-'
                } else {
                    byte.is_ascii_hexdigit()
                }
            }),
        "the macOS identity is a hardware UUID"
    );
}

/// Where the system keeps an item it trashed, found and removed again so the
/// test leaves the account's Trash as it found it.
#[cfg(not(target_os = "macos"))]
fn take_back_from_the_trash(name: &str) -> bool {
    let items: Vec<_> = trash::os_limited::list()
        .unwrap()
        .into_iter()
        .filter(|item| item.name == std::ffi::OsStr::new(name))
        .collect();
    let found = !items.is_empty();
    trash::os_limited::purge_all(items).unwrap();
    found
}

#[test]
fn a_trashed_file_leaves_its_folder_for_the_trash() {
    let folder = tempfile::Builder::new()
        .prefix("hide-platform-trash-")
        .tempdir()
        .unwrap();
    // No extension: the Recycle Bin lists an item by its shell display name,
    // which drops an extension Explorer knows (`.txt`) under its default view.
    let name = format!(
        "{}-{}",
        folder.path().file_name().unwrap().to_str().unwrap(),
        std::process::id()
    );
    let file: PathBuf = folder.path().join(&name);
    let contents = format!("to be trashed: {name}");
    fs::write(&file, &contents).unwrap();
    // NSFileManager uses the OS account's Trash, even under an isolated
    // HOME. Register cleanup before the move so a failed assertion cannot
    // leave our item behind. Product home resolution stays HOME-aware.
    #[cfg(target_os = "macos")]
    let cleanup = macos_trash::OwnedTrash::new(
        &file,
        macos_trash::os_account_trash_dir().unwrap(),
        contents.as_bytes(),
    )
    .unwrap();
    let parent = hide_platform::fs::open_dir(folder.path()).unwrap();
    let checked = hide_platform::fs::identity::file_id(&file).unwrap();
    assert_eq!(
        host::trash(&parent, name.as_ref(), checked).unwrap(),
        host::Trashed::Moved
    );
    assert!(file.symlink_metadata().is_err(), "the file is still there");
    #[cfg(target_os = "macos")]
    let found = cleanup.take_back().unwrap();
    #[cfg(not(target_os = "macos"))]
    let found = take_back_from_the_trash(&name);
    assert!(found, "{name} is not in the system's Trash");
}

/// Restore puts an item back where the Trash says it was, in the temporary
/// folder and, on Linux, on a volume that keeps a trash of its own.
/// `hide-host/tests/it/volumes.rs` does it on other Windows drives.
#[cfg(not(target_os = "macos"))]
#[test]
fn a_trashed_folder_is_restored_to_its_own_place() {
    let volumes = [
        std::env::temp_dir(),
        #[cfg(target_os = "linux")]
        PathBuf::from("/dev/shm"),
    ];
    for volume in volumes {
        let folder = tempfile::Builder::new()
            .prefix("hide-platform-restore-")
            .tempdir_in(&volume)
            .unwrap();
        let name = folder.path().file_name().unwrap();
        let item = folder.path().join(name);
        fs::create_dir(&item).unwrap();
        fs::write(item.join("a.txt"), "inside").unwrap();
        let parent = hide_platform::fs::open_dir(folder.path()).unwrap();
        let checked = hide_platform::fs::identity::file_id(&item).unwrap();
        host::trash(&parent, name, checked).unwrap();
        assert!(!item.exists());
        let kept: Vec<_> = trash::os_limited::list()
            .unwrap()
            .into_iter()
            .filter(|kept| kept.name == name)
            .collect();
        assert_eq!(kept.len(), 1, "{kept:?}");
        trash::os_limited::restore_all(kept).unwrap();
        assert_eq!(fs::read_to_string(item.join("a.txt")).unwrap(), "inside");
    }
}

/// An item that took the checked one's name before the ask is not taken.
#[test]
fn an_item_other_than_the_checked_one_is_not_trashed() {
    let folder = tempfile::tempdir().unwrap();
    fs::write(folder.path().join("checked"), "checked").unwrap();
    fs::write(folder.path().join("a.txt"), "swapped in").unwrap();
    let parent = hide_platform::fs::open_dir(folder.path()).unwrap();
    let checked = hide_platform::fs::identity::file_id(&folder.path().join("checked")).unwrap();
    assert_eq!(
        host::trash(&parent, "a.txt".as_ref(), checked).unwrap(),
        host::Trashed::Replaced
    );
    assert_eq!(
        fs::read_to_string(folder.path().join("a.txt")).unwrap(),
        "swapped in"
    );
}

/// A terminal stands in the folder, or a program holds a file of it: the
/// Recycle Bin takes all of a folder or none of it.
#[cfg(windows)]
#[test]
fn a_folder_in_use_stays_whole() {
    use std::os::windows::fs::OpenOptionsExt;
    let outer = tempfile::tempdir().unwrap();
    let folder = outer.path().join("work");
    let files = ["a.txt", "b.txt", r"sub\c.txt"].map(|name| folder.join(name));
    fs::create_dir_all(folder.join("sub")).unwrap();
    for file in &files {
        fs::write(file, "kept").unwrap();
    }
    let parent = hide_platform::fs::open_dir(outer.path()).unwrap();
    let checked = hide_platform::fs::identity::file_id(&folder).unwrap();
    let refused = |by: &str| {
        let answer = host::trash(&parent, "work".as_ref(), checked);
        assert!(answer.is_err(), "{by}: {answer:?}");
        for file in &files {
            assert_eq!(fs::read_to_string(file).unwrap(), "kept", "{by}");
        }
    };

    // FILE_SHARE_READ alone.
    let held = fs::OpenOptions::new()
        .read(true)
        .share_mode(1)
        .open(&files[1])
        .unwrap();
    refused("a file of it is held");
    drop(held);

    let mut stands = std::process::Command::new("ping.exe")
        .args(["-n", "60", "127.0.0.1"])
        .current_dir(folder.join("sub"))
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let answer = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        refused("a program stands in it");
    }));
    stands.kill().unwrap();
    stands.wait().unwrap();
    answer.unwrap();
}

/// A share keeps no Recycle Bin, and the shell deletes there for good.
#[cfg(windows)]
#[test]
fn an_item_the_recycle_bin_cannot_keep_stays() {
    let folder = tempfile::tempdir().unwrap();
    let real = hide_platform::fs::identity::canonical(folder.path()).unwrap();
    let share = PathBuf::from(real.to_str().unwrap().replacen("C:", r"\\localhost\C$", 1));
    fs::write(share.join("a.txt"), "kept").unwrap();
    let parent = hide_platform::fs::open_dir(&share).unwrap();
    let checked = hide_platform::fs::identity::file_id(&share.join("a.txt")).unwrap();
    assert!(host::trash(&parent, "a.txt".as_ref(), checked).is_err());
    assert_eq!(fs::read_to_string(share.join("a.txt")).unwrap(), "kept");
}

#[cfg(target_os = "macos")]
mod macos_trash {
    use std::ffi::{CStr, OsStr};
    use std::fs::{self, File, OpenOptions};
    use std::io::{self, Read};
    use std::mem::MaybeUninit;
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::fs::OpenOptionsExt;
    use std::path::{Path, PathBuf};

    use hide_platform::fs::identity;

    pub(super) fn os_account_trash_dir() -> io::Result<PathBuf> {
        // One bounded account lookup, independent of the fixture's HOME.
        // An unusually large directory-service entry fails before trashing.
        const MAX_ACCOUNT_BYTES: usize = 64 * 1024;
        let mut buffer = vec![0u8; MAX_ACCOUNT_BYTES];
        let mut account = MaybeUninit::<libc::passwd>::zeroed();
        let mut found = std::ptr::null_mut();
        // SAFETY: both output buffers are writable and outlive the call.
        // getuid takes no arguments and reads only the calling process's uid.
        let status = unsafe {
            libc::getpwuid_r(
                libc::getuid(),
                account.as_mut_ptr(),
                buffer.as_mut_ptr().cast(),
                buffer.len(),
                &mut found,
            )
        };
        if status != 0 {
            return Err(io::Error::from_raw_os_error(status));
        }
        if found.is_null() {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                "the OS account has no user-database entry",
            ));
        }
        // SAFETY: a successful lookup with a non-null result filled account.
        let account = unsafe { account.assume_init() };
        if account.pw_dir.is_null() {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                "the OS account has no home folder",
            ));
        }
        // SAFETY: getpwuid_r placed this NUL-terminated string in buffer,
        // which remains alive until the path has been copied.
        let bytes = unsafe { CStr::from_ptr(account.pw_dir) }.to_bytes();
        let home = PathBuf::from(OsStr::from_bytes(bytes));
        if !home.is_absolute() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "the OS account's home is not an absolute path",
            ));
        }
        Ok(home.join(".Trash"))
    }

    pub(super) struct OwnedTrash {
        kept: PathBuf,
        // Keep the original open so its file identity cannot be reused while
        // this guard is responsible for the item, including on unwinding.
        original: File,
        contents: Vec<u8>,
    }

    impl OwnedTrash {
        pub(super) fn new(file: &Path, trash: PathBuf, contents: &[u8]) -> io::Result<Self> {
            let name = file.file_name().ok_or_else(|| {
                io::Error::new(io::ErrorKind::InvalidInput, "the fixture has no file name")
            })?;
            let kept = trash.join(name);
            match kept.symlink_metadata() {
                Ok(_) => {
                    return Err(io::Error::new(
                        io::ErrorKind::AlreadyExists,
                        "the fixture's exact Trash name is already occupied",
                    ));
                }
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => return Err(error),
            }
            let original = File::open(file)?;
            // This contract observes a rename, whose identity survives. Do
            // not move a fixture across volumes and then lose its identity.
            // The account home exists even before its first Trash item.
            let parent = trash.parent().ok_or_else(|| {
                io::Error::new(io::ErrorKind::InvalidInput, "the Trash has no parent")
            })?;
            if identity::file_id_of(&original)?.volume() != identity::file_id(parent)?.volume() {
                return Err(io::Error::other(
                    "place the fixture temp folder on the OS account's volume before trashing",
                ));
            }
            Ok(Self {
                kept,
                original,
                contents: contents.to_vec(),
            })
        }

        pub(super) fn take_back(&self) -> io::Result<bool> {
            let metadata = match self.kept.symlink_metadata() {
                Ok(metadata) => metadata,
                Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
                Err(error) => return Err(error),
            };
            let refused = || {
                io::Error::other(format!(
                    "retained {}: ownership mismatch; inspect the fixture identity before recovery",
                    self.kept.display()
                ))
            };
            if !metadata.is_file() || metadata.len() != self.contents.len() as u64 {
                return Err(refused());
            }
            let kept = OpenOptions::new()
                .read(true)
                .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
                .open(&self.kept)?;
            let expected = identity::file_id_of(&self.original)?;
            if identity::file_id_of(&kept)? != expected {
                return Err(refused());
            }
            let mut contents = Vec::new();
            kept.take(self.contents.len() as u64 + 1)
                .read_to_end(&mut contents)?;
            if contents != self.contents || identity::file_id_nofollow(&self.kept)? != expected {
                return Err(refused());
            }
            fs::remove_file(&self.kept)?;
            Ok(true)
        }
    }

    impl Drop for OwnedTrash {
        fn drop(&mut self) {
            if let Err(error) = self.take_back() {
                let recovery = format!(
                    "fixture_trash.cleanup_failed path={} error={error}; inspect the retained item before recovery",
                    self.kept.display()
                );
                if std::thread::panicking() {
                    // The test is already failing; report recovery without a
                    // second panic aborting the remaining fixture destructors.
                    println!("{recovery}");
                } else {
                    panic!("{recovery}");
                }
            }
        }
    }

    #[test]
    fn owned_trash_is_cleaned_when_an_assertion_unwinds() {
        let folder = tempfile::tempdir().unwrap();
        let trash = folder.path().join("trash");
        fs::create_dir(&trash).unwrap();
        let file = folder.path().join("owned");
        let kept = trash.join("owned");
        let unrelated = trash.join("unrelated");
        fs::write(&file, b"owned content").unwrap();
        fs::write(&unrelated, b"leave alone").unwrap();
        let failure = std::panic::catch_unwind(|| {
            let _cleanup = OwnedTrash::new(&file, trash, b"owned content").unwrap();
            fs::rename(&file, &kept).unwrap();
            panic!("a failure after the move");
        });
        assert!(failure.is_err());
        assert!(!kept.exists(), "our trashed item survived the assertion");
        assert_eq!(fs::read(unrelated).unwrap(), b"leave alone");
    }

    #[test]
    fn owned_trash_refuses_a_different_file_with_the_same_name_and_content() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("owned");
        let trash = folder.path().join("trash");
        fs::create_dir(&trash).unwrap();
        fs::write(&file, b"owned content").unwrap();
        let cleanup = OwnedTrash::new(&file, trash.clone(), b"owned content").unwrap();
        let replacement = trash.join("owned");
        fs::write(&replacement, b"owned content").unwrap();
        assert!(cleanup.take_back().is_err());
        assert_eq!(fs::read(&replacement).unwrap(), b"owned content");
        // This replacement is also ours, inside the private test folder.
        fs::remove_file(replacement).unwrap();
    }

    #[test]
    fn owned_trash_refuses_changed_content_on_the_original_file() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("owned");
        let trash = folder.path().join("trash");
        fs::create_dir(&trash).unwrap();
        fs::write(&file, b"owned content").unwrap();
        let cleanup = OwnedTrash::new(&file, trash.clone(), b"owned content").unwrap();
        let kept = trash.join("owned");
        fs::rename(&file, &kept).unwrap();
        fs::write(&kept, b"other content").unwrap();
        assert!(cleanup.take_back().is_err());
        assert_eq!(fs::read(&kept).unwrap(), b"other content");
        fs::write(&kept, b"owned content").unwrap();
        assert!(cleanup.take_back().unwrap());
    }
}

#[test]
fn trashing_a_missing_file_fails() {
    let folder = tempfile::tempdir().unwrap();
    let parent = hide_platform::fs::open_dir(folder.path()).unwrap();
    let checked = hide_platform::fs::identity::file_id(folder.path()).unwrap();
    assert!(host::trash(&parent, "missing".as_ref(), checked).is_err());
}

/// A record of the environment holding only `pairs`.
fn variables(pairs: Vec<(&'static str, PathBuf)>) -> impl Fn(&str) -> Option<std::ffi::OsString> {
    move |name| {
        pairs
            .iter()
            .find(|(key, _)| *key == name)
            .map(|(_, value)| value.clone().into_os_string())
    }
}

#[test]
fn herdrs_config_folder_is_resolved_in_herdrs_own_order() {
    let base = std::env::temp_dir();
    let home = base.join("example-home");
    let roaming = base.join("example-roaming");
    let config = base.join("example-config");

    let home_only = variables(vec![(host::HOME_VARIABLE, home.clone())]);
    let expected = if cfg!(windows) {
        home.join("AppData").join("Roaming").join("herdr")
    } else {
        home.join(".config").join("herdr")
    };
    assert_eq!(host::herdr_config_dir_from(&home_only).unwrap(), expected);

    let with_appdata = variables(vec![
        (host::HOME_VARIABLE, home.clone()),
        ("APPDATA", roaming.clone()),
    ]);
    assert_eq!(
        host::herdr_config_dir_from(&with_appdata).unwrap(),
        if cfg!(windows) {
            roaming.join("herdr")
        } else {
            home.join(".config/herdr")
        }
    );

    let with_config = variables(vec![
        (host::HOME_VARIABLE, home.clone()),
        ("APPDATA", roaming),
        ("XDG_CONFIG_HOME", config.clone()),
    ]);
    assert_eq!(
        host::herdr_config_dir_from(&with_config).unwrap(),
        config.join("herdr")
    );

    let relative = variables(vec![
        (host::HOME_VARIABLE, home),
        ("XDG_CONFIG_HOME", PathBuf::from("relative")),
    ]);
    assert_eq!(
        host::herdr_config_dir_from(&relative).unwrap_err().kind(),
        ErrorKind::InvalidInput
    );
    assert_eq!(
        host::herdr_config_dir_from(&variables(Vec::new()))
            .unwrap_err()
            .kind(),
        ErrorKind::NotFound
    );
}

#[test]
fn the_network_address_set_leaves_loopback_out() {
    match host::network_addresses() {
        Ok(addresses) => assert!(
            addresses.iter().all(|address| !address.is_loopback()),
            "{addresses:?}"
        ),
        Err(error) => assert!(
            cfg!(windows) && error.kind() == ErrorKind::Unsupported,
            "{error}"
        ),
    }
}

#[test]
fn a_posix_locale_names_its_language_in_the_order_messages_are_read() {
    let locale = |pairs: Vec<(&'static str, &'static str)>| {
        let pairs: Vec<(&'static str, PathBuf)> = pairs
            .into_iter()
            .map(|(name, value)| (name, PathBuf::from(value)))
            .collect();
        host::primary_language_from(&variables(pairs))
    };
    assert_eq!(locale(vec![("LANG", "ko_KR.UTF-8")]).unwrap(), "ko-KR");
    assert_eq!(
        locale(vec![
            ("LANG", "en_US.UTF-8"),
            ("LC_MESSAGES", "ja_JP.UTF-8")
        ])
        .unwrap(),
        "ja-JP"
    );
    assert_eq!(
        locale(vec![
            ("LC_MESSAGES", "ja_JP"),
            ("LC_ALL", "zh_CN.GB2312@stroke")
        ])
        .unwrap(),
        "zh-CN"
    );
    for named_none in [vec![], vec![("LANG", "C.UTF-8")], vec![("LC_ALL", "POSIX")]] {
        assert_eq!(locale(named_none).unwrap_err().kind(), ErrorKind::NotFound);
    }
}

/// with-hide/hide#2706: a terminal's program with no locale reads UTF-8 by
/// the system's own name for it; a locale the account set, whatever it
/// names, is left alone, and an empty variable names none.
#[test]
fn a_terminal_gives_utf8_only_to_a_program_whose_environment_names_no_locale() {
    let given = |pairs: Vec<(&'static str, &'static str)>| {
        let pairs: Vec<(&'static str, PathBuf)> = pairs
            .into_iter()
            .map(|(name, value)| (name, PathBuf::from(value)))
            .collect();
        host::terminal_locale_from(&variables(pairs))
    };
    for named in ["LC_ALL", "LC_CTYPE", "LANG"] {
        assert_eq!(given(vec![(named, "C")]), None, "{named}");
    }
    let none = given(vec![("LANG", ""), ("LC_MESSAGES", "ko_KR.UTF-8")]);
    if cfg!(target_os = "macos") {
        assert_eq!(none, Some(("LC_CTYPE", "UTF-8")));
    } else if cfg!(windows) {
        assert_eq!(none, None);
    } else {
        // Whether the system has C.UTF-8, as its own `locale -a` lists it,
        // from glibc's archive or a folder alike.
        let listed = std::process::Command::new("locale")
            .arg("-a")
            .output()
            .expect("locale -a runs");
        let has = String::from_utf8_lossy(&listed.stdout).lines().any(|name| {
            name.eq_ignore_ascii_case("C.utf8") || name.eq_ignore_ascii_case("C.UTF-8")
        });
        assert_eq!(none, has.then_some(("LC_CTYPE", "C.UTF-8")));
    }
}

#[test]
fn the_primary_language_is_a_tag_or_says_the_system_names_none() {
    match host::primary_language() {
        Ok(tag) => assert!(
            !tag.is_empty() && tag.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'),
            "{tag}"
        ),
        Err(error) => assert_eq!(error.kind(), ErrorKind::NotFound, "{error}"),
    }
}

/// PRD wsl-device B16: a WSL distribution says where the PC's drives are,
/// from its kernel release or the variable `wsl.exe` sets, and any other
/// machine says it is not one.
#[test]
fn a_wsl_distribution_names_where_the_windows_drives_are() {
    let none = |_: &str| None;
    let distro = |name: &str| (name == "WSL_DISTRO_NAME").then(|| "Ubuntu".into());
    for release in [
        "5.15.153.1-microsoft-standard-WSL2",
        "4.4.0-19041-Microsoft",
    ] {
        assert_eq!(
            host::windows_drives_from(release, &none, None).unwrap(),
            "/mnt",
            "{release}"
        );
    }
    assert_eq!(
        host::windows_drives_from("6.8.0-45-generic", &distro, None).unwrap(),
        "/mnt"
    );
    assert_eq!(
        host::windows_drives_from("6.8.0-45-generic", &none, None)
            .unwrap_err()
            .kind(),
        ErrorKind::NotFound,
        "an ordinary Linux server is not a WSL distribution"
    );
    let moved = "[boot]\nsystemd=true\n\n[automount]\nenabled = true\nroot = \"/win/\" # moved\n";
    assert_eq!(
        host::windows_drives_from("5.15-microsoft-standard-WSL2", &none, Some(moved)).unwrap(),
        "/win"
    );
    let elsewhere = "[network]\nroot = /nope\n";
    assert_eq!(
        host::windows_drives_from("5.15-microsoft-standard-WSL2", &none, Some(elsewhere)).unwrap(),
        "/mnt",
        "a root outside [automount] moves nothing"
    );
    assert_eq!(
        host::windows_drives_from(
            "5.15-microsoft-standard-WSL2",
            &none,
            Some("[automount]\nroot = win\n")
        )
        .unwrap_err()
        .kind(),
        ErrorKind::InvalidData
    );
}

#[test]
fn only_a_linux_machine_reads_whether_it_is_a_wsl_distribution() {
    let answer = host::windows_drives();
    if cfg!(target_os = "linux") {
        assert!(
            matches!(&answer, Ok(root) if root.starts_with('/'))
                || answer
                    .as_ref()
                    .is_err_and(|error| error.kind() == ErrorKind::NotFound),
            "{answer:?}"
        );
    } else {
        assert_eq!(answer.unwrap_err().kind(), ErrorKind::Unsupported);
    }
}

/// A shell only where the system holds it: a program an agent wrote under a
/// shell's name is none, and neither is cmd.exe.
#[test]
fn only_a_shell_in_the_system_s_own_place_is_a_system_shell() {
    let (own, others) = if cfg!(windows) {
        let root = std::env::var("SystemRoot").unwrap();
        (
            format!(r"{root}\system32\WindowsPowerShell\v1.0\POWERSHELL.EXE"),
            vec![
                format!(r"{root}\System32\cmd.exe"),
                r"C:\Users\u\powershell.exe".to_owned(),
                "powershell.exe".to_owned(),
            ],
        )
    } else {
        (
            "/bin/sh".to_owned(),
            ["/tmp/sh", "sh", "/bin/../tmp/sh", "/bin/ls", "/usr/bin/env"]
                .map(str::to_owned)
                .to_vec(),
        )
    };
    assert!(hide_platform::host::is_system_shell(&own));
    assert!(Path::new(&own).is_file(), "{own}");
    for other in others {
        assert!(!hide_platform::host::is_system_shell(&other), "{other}");
    }
}
