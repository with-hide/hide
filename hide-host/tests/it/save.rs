//! The save contract (PRD S5.5 B13-B15): a save never discards a change that
//! was complete at the path before it took effect, never leaves the original
//! truncated, and refuses a target it cannot replace faithfully.

use std::fs;
#[cfg(unix)]
use std::os::unix::fs::{PermissionsExt, symlink, symlink as symlink_dir};
#[cfg(windows)]
use std::os::windows::fs::{symlink_dir, symlink_file as symlink};
use std::path::{Path, PathBuf};

use hide_host::document::{self, revision_of};
use hide_host::save::{Exchange, SaveStage, save, save_observed, save_with};
use hide_host::{ErrorCode, Root};
use hide_platform::fs::identity::file_id;

struct Fixture {
    _outer: tempfile::TempDir,
    checkout: PathBuf,
    root: Root,
}

fn fixture(file: &str, contents: &str) -> Fixture {
    let outer = tempfile::tempdir().unwrap();
    let checkout = outer.path().join("checkout");
    fs::create_dir(&checkout).unwrap();
    fs::write(checkout.join(file), contents).unwrap();
    let root = Root::open(&checkout).unwrap();
    Fixture {
        _outer: outer,
        checkout,
        root,
    }
}

/// Whether `folder`'s filesystem exchanges two names, asked of the platform
/// call directly on two scratch files and not through the save, so a test can
/// hold the save to using the exchange wherever it works.
fn exchanges(folder: &Path) -> bool {
    use std::ffi::OsStr;
    let (left, right) = (
        OsStr::new(".exchange-probe-a"),
        OsStr::new(".exchange-probe-b"),
    );
    fs::write(folder.join(left), "a").unwrap();
    fs::write(folder.join(right), "b").unwrap();
    let dir = cap_std::fs::Dir::open_ambient_dir(folder, cap_std::ambient_authority()).unwrap();
    let exchanged = match hide_platform::fs::atomic::exchange(&dir, left, right) {
        Ok(()) => true,
        Err(error) if error.kind() == std::io::ErrorKind::Unsupported => false,
        Err(error) => panic!("the exchange probe failed: {error}"),
    };
    fs::remove_file(folder.join(left)).unwrap();
    fs::remove_file(folder.join(right)).unwrap();
    exchanged
}

fn leftovers(folder: &Path) -> Vec<String> {
    fs::read_dir(folder)
        .unwrap()
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
        .filter(|name| name.contains(".hide-save-"))
        .collect()
}

#[test]
fn a_save_replaces_the_contents_and_keeps_the_permissions() {
    let f = fixture("a.txt", "old");
    #[cfg(unix)]
    fs::set_permissions(f.checkout.join("a.txt"), fs::Permissions::from_mode(0o640)).unwrap();
    let opened = document::open(f.root.dir(), Path::new("a.txt")).unwrap();
    let saved = save(
        f.root.dir(),
        Path::new("a.txt"),
        b"new",
        opened.revision.as_deref().unwrap(),
    )
    .unwrap();
    assert_eq!(fs::read_to_string(f.checkout.join("a.txt")).unwrap(), "new");
    assert_eq!(saved.revision, revision_of(b"new"));
    #[cfg(unix)]
    assert_eq!(
        fs::metadata(f.checkout.join("a.txt"))
            .unwrap()
            .permissions()
            .mode()
            & 0o7777,
        0o640
    );
    assert!(leftovers(&f.checkout).is_empty());
}

#[test]
fn a_file_changed_since_it_was_read_is_a_conflict_and_is_not_written() {
    let f = fixture("a.txt", "old");
    let read = revision_of(b"old");
    fs::write(f.checkout.join("a.txt"), "theirs").unwrap();
    let error = save(f.root.dir(), Path::new("a.txt"), b"mine", &read).unwrap_err();
    assert_eq!(error.code, ErrorCode::Conflict);
    assert_eq!(
        error.actual_revision.as_deref(),
        Some(revision_of(b"theirs").as_str())
    );
    assert_eq!(
        fs::read_to_string(f.checkout.join("a.txt")).unwrap(),
        "theirs"
    );
}

/// The window the check cannot close: another writer finishes a write after
/// the check and before the exchange. Their version must survive.
#[test]
fn a_write_that_lands_between_the_check_and_the_exchange_is_kept() {
    let f = fixture("a.txt", "old");
    let path = f.checkout.join("a.txt");
    let error = save_observed(
        f.root.dir(),
        Path::new("a.txt"),
        b"mine",
        &revision_of(b"old"),
        &mut |stage, _, _| {
            if stage != SaveStage::BeforeExchange {
                return;
            }
            fs::write(&path, "theirs, written in place").unwrap();
        },
    )
    .unwrap_err();
    assert_eq!(error.code, ErrorCode::Conflict);
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        "theirs, written in place"
    );
    assert!(leftovers(&f.checkout).is_empty());
}

/// A third writer that renames over the path while this save puts the second
/// writer's file back. Where the filesystem exchanges (the test's own temp
/// folder on a local disk), the save has to use the exchange, and the swap
/// back displaces the third writer's file, which has to survive beside the
/// path rather than be removed as this save's own leftover. Where it cannot
/// (temp folder on NFS), the save takes the link-and-rename path, which
/// leaves the third writer's file at the path and the second writer's beside
/// it, as `without_the_exchange_a_third_writer_before_the_put_back_keeps_its_file`
/// asserts; either way nothing is lost.
#[test]
fn a_third_writer_during_the_swap_back_keeps_its_file() {
    let f = fixture("a.txt", "old");
    let path = f.checkout.join("a.txt");
    let exchanges = exchanges(f._outer.path());
    let mut fell_back = false;
    let error = save_observed(
        f.root.dir(),
        Path::new("a.txt"),
        b"mine",
        &revision_of(b"old"),
        &mut |stage, _, _| match stage {
            SaveStage::BeforeExchange => fs::write(&path, "theirs").unwrap(),
            SaveStage::BeforeSwapBack => {
                let staged = f.checkout.join("third-editor.tmp");
                fs::write(&staged, "third").unwrap();
                fs::rename(&staged, &path).unwrap();
            }
            SaveStage::BeforeReplace => fell_back = true,
        },
    )
    .unwrap_err();
    assert_eq!(
        fell_back, !exchanges,
        "the save uses the exchange exactly where the filesystem has it"
    );
    let (at_path, beside) = if exchanges {
        ("theirs", "third")
    } else {
        ("third", "theirs")
    };
    assert_eq!(error.code, ErrorCode::Conflict);
    assert_eq!(fs::read_to_string(&path).unwrap(), at_path);
    // The conflict names the revision now at the path, so Keep Editing can
    // adopt it instead of conflicting on every later save.
    assert_eq!(
        error.actual_revision.as_deref(),
        Some(revision_of(at_path.as_bytes()).as_str())
    );
    let kept: Vec<String> = leftovers(&f.checkout)
        .iter()
        .map(|name| fs::read_to_string(f.checkout.join(name)).unwrap())
        .collect();
    assert_eq!(kept, vec![beside.to_owned()], "{error:?}");
}

/// Editors that save by rename replace the inode rather than writing it.
#[test]
fn a_file_replaced_by_rename_in_the_window_is_kept() {
    let f = fixture("a.txt", "old");
    let path = f.checkout.join("a.txt");
    let error = save_observed(
        f.root.dir(),
        Path::new("a.txt"),
        b"mine",
        &revision_of(b"old"),
        &mut |stage, _, _| {
            if stage != SaveStage::BeforeExchange {
                return;
            }
            let staged = f.checkout.join("other-editor.tmp");
            fs::write(&staged, "theirs, renamed over").unwrap();
            fs::rename(&staged, &path).unwrap();
        },
    )
    .unwrap_err();
    assert_eq!(error.code, ErrorCode::Conflict);
    assert_eq!(fs::read_to_string(&path).unwrap(), "theirs, renamed over");
}

/// A deleted file in the window is a conflict too: the save does not bring
/// back a file someone removed, and it does not report success.
#[test]
fn a_file_deleted_in_the_window_is_not_recreated() {
    let f = fixture("a.txt", "old");
    let path = f.checkout.join("a.txt");
    let error = save_observed(
        f.root.dir(),
        Path::new("a.txt"),
        b"mine",
        &revision_of(b"old"),
        &mut |stage, _, _| {
            if stage == SaveStage::BeforeExchange {
                fs::remove_file(&path).unwrap();
            }
        },
    )
    .unwrap_err();
    assert_ne!(error.code, ErrorCode::InvalidRequest);
    assert!(!path.exists(), "a deleted file must not reappear");
    assert!(leftovers(&f.checkout).is_empty());
}

/// The checkout is moved away and another folder takes its path while the
/// save runs: the opened handle still names the verified file, so the write
/// lands there and nothing is written into the impostor. On Windows the open
/// handle keeps the checkout from being moved at all.
#[cfg(unix)]
#[test]
fn a_checkout_replaced_during_the_save_does_not_redirect_it() {
    let f = fixture("a.txt", "old");
    let moved = f.checkout.with_file_name("moved");
    let result = save_observed(
        f.root.dir(),
        Path::new("a.txt"),
        b"mine",
        &revision_of(b"old"),
        &mut |stage, _, _| {
            if stage != SaveStage::BeforeExchange {
                return;
            }
            fs::rename(&f.checkout, &moved).unwrap();
            fs::create_dir(&f.checkout).unwrap();
            fs::write(f.checkout.join("a.txt"), "impostor").unwrap();
        },
    );
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(fs::read_to_string(moved.join("a.txt")).unwrap(), "mine");
    assert_eq!(
        fs::read_to_string(f.checkout.join("a.txt")).unwrap(),
        "impostor"
    );
    assert_eq!(
        Root::open_pinned(&f.checkout, f.root.identity())
            .unwrap_err()
            .code,
        ErrorCode::RootReplaced
    );
}

#[test]
fn a_link_inside_the_checkout_saves_its_target_and_a_link_out_of_it_is_refused() {
    let f = fixture("target.txt", "old");
    symlink("target.txt", f.checkout.join("link.txt")).unwrap();
    save(
        f.root.dir(),
        Path::new("link.txt"),
        b"through the link",
        &revision_of(b"old"),
    )
    .unwrap();
    assert_eq!(
        fs::read_to_string(f.checkout.join("target.txt")).unwrap(),
        "through the link"
    );
    assert!(
        fs::symlink_metadata(f.checkout.join("link.txt"))
            .unwrap()
            .file_type()
            .is_symlink()
    );

    let outside = f.checkout.parent().unwrap().join("outside");
    fs::create_dir(&outside).unwrap();
    fs::write(outside.join("secret.txt"), "secret").unwrap();
    symlink_dir(&outside, f.checkout.join("escape")).unwrap();
    symlink(
        outside.join("secret.txt"),
        f.checkout.join("secret-link.txt"),
    )
    .unwrap();
    for path in ["escape/secret.txt", "secret-link.txt"] {
        let error = save(f.root.dir(), Path::new(path), b"x", &revision_of(b"secret")).unwrap_err();
        assert_eq!(error.code, ErrorCode::OutsideRoot, "{path}: {error:?}");
    }
    assert_eq!(
        fs::read_to_string(outside.join("secret.txt")).unwrap(),
        "secret"
    );
    assert!(document::open(f.root.dir(), Path::new("escape/secret.txt")).is_err());
}

#[test]
fn read_only_and_hard_linked_files_are_refused_unchanged() {
    let f = fixture("a.txt", "old");
    let path = f.checkout.join("a.txt");
    let writable = fs::metadata(&path).unwrap().permissions();
    let mut read_only = writable.clone();
    read_only.set_readonly(true);
    fs::set_permissions(&path, read_only).unwrap();
    let error = save(f.root.dir(), Path::new("a.txt"), b"x", &revision_of(b"old")).unwrap_err();
    assert_eq!(error.code, ErrorCode::PermissionDenied);
    assert_eq!(fs::read_to_string(&path).unwrap(), "old");

    fs::set_permissions(&path, writable).unwrap();
    fs::hard_link(&path, f.checkout.join("twin.txt")).unwrap();
    let error = save(f.root.dir(), Path::new("a.txt"), b"x", &revision_of(b"old")).unwrap_err();
    assert_eq!(error.code, ErrorCode::Unsupported);
    assert_eq!(fs::read_to_string(&path).unwrap(), "old");
}

/// A repository an elevated terminal cloned, or a drive an earlier Windows
/// left: another owner's file whose access list lets this account write. The
/// same owner's file that the list lets it only read is refused.
#[cfg(windows)]
#[test]
fn a_file_of_another_owner_is_saved_where_its_access_list_lets_this_account_write() {
    let f = fixture("a.txt", "old");
    let icacls = |arguments: &[&str]| {
        let done = std::process::Command::new("icacls")
            .arg(f.checkout.join("a.txt"))
            .args(arguments)
            .output()
            .unwrap();
        assert!(done.status.success(), "{done:?}");
    };
    let everyone = "*S-1-1-0:(WD,AD)";
    icacls(&["/setowner", "*S-1-5-18"]);
    icacls(&["/deny", everyone]);
    let error = save(
        f.root.dir(),
        Path::new("a.txt"),
        b"new",
        &revision_of(b"old"),
    )
    .unwrap_err();
    assert_eq!(error.code, ErrorCode::PermissionDenied);
    assert_eq!(fs::read_to_string(f.checkout.join("a.txt")).unwrap(), "old");
    icacls(&["/remove:d", "*S-1-1-0"]);
    save(
        f.root.dir(),
        Path::new("a.txt"),
        b"new",
        &revision_of(b"old"),
    )
    .unwrap();
    assert_eq!(fs::read_to_string(f.checkout.join("a.txt")).unwrap(), "new");
}

#[test]
fn saving_what_is_already_there_writes_nothing() {
    let f = fixture("a.txt", "same");
    let before = file_id(&f.checkout.join("a.txt")).unwrap();
    let saved = save(
        f.root.dir(),
        Path::new("a.txt"),
        b"same",
        &revision_of(b"same"),
    )
    .unwrap();
    assert_eq!(saved.revision, revision_of(b"same"));
    assert_eq!(file_id(&f.checkout.join("a.txt")).unwrap(), before);
}

/// A save repeated after its answer was lost finds its own bytes there.
#[test]
fn a_file_that_already_holds_the_draft_is_saved_whatever_revision_was_expected() {
    let f = fixture("a.txt", "mine");
    let saved = save(
        f.root.dir(),
        Path::new("a.txt"),
        b"mine",
        &revision_of(b"old"),
    )
    .unwrap();
    assert_eq!(saved.revision, revision_of(b"mine"));
}

/// Settling a save whose answer was lost reads the revision after that save
/// has finished, even from another handle, as a new helper would.
#[test]
#[allow(clippy::disallowed_methods)] // time for the other thread to block in the lock the save holds: nothing reports a thread waiting on a folder lock
fn a_revision_read_waits_for_a_save_in_progress_in_the_folder() {
    let f = fixture("a.txt", "old");
    let checkout = f.checkout.clone();
    let mut reader = None;
    save_observed(
        f.root.dir(),
        Path::new("a.txt"),
        b"mine",
        &revision_of(b"old"),
        &mut |stage, _, _| {
            if stage != SaveStage::BeforeExchange {
                return;
            }
            let checkout = checkout.clone();
            let (asking, asked) = std::sync::mpsc::channel();
            reader = Some(std::thread::spawn(move || {
                let root = Root::open(&checkout).unwrap();
                asking.send(()).unwrap();
                hide_host::save::current_revision(root.dir(), Path::new("a.txt")).unwrap()
            }));
            // The window covers only the last step into the lock, not the
            // thread's start or the folder's opening. Whichever way the
            // reader and the save meet, it reads what the save left.
            asked
                .recv_timeout(std::time::Duration::from_secs(10))
                .unwrap();
            std::thread::sleep(std::time::Duration::from_millis(200));
        },
    )
    .unwrap();
    assert_eq!(reader.unwrap().join().unwrap(), revision_of(b"mine"));
}

/// A filesystem without an atomic exchange (NFS answers `EINVAL`): the save
/// links the original aside, renames the new file over the path, and leaves
/// nothing beside it.
#[cfg(unix)]
#[test]
fn without_the_exchange_a_save_renames_over_the_file_and_keeps_the_permissions() {
    use std::os::unix::fs::MetadataExt;
    let f = fixture("a.txt", "old");
    let path = f.checkout.join("a.txt");
    fs::set_permissions(&path, fs::Permissions::from_mode(0o640)).unwrap();
    let before = fs::metadata(&path).unwrap().ino();
    let saved = save_with(
        f.root.dir(),
        Path::new("a.txt"),
        b"new",
        &revision_of(b"old"),
        Exchange::Unsupported,
        &mut |_, _, _| {},
    )
    .unwrap();
    assert_eq!(saved.revision, revision_of(b"new"));
    assert_eq!(fs::read_to_string(&path).unwrap(), "new");
    let after = fs::metadata(&path).unwrap();
    assert_ne!(
        after.ino(),
        before,
        "the new file was renamed over the path"
    );
    assert_eq!(after.permissions().mode() & 0o7777, 0o640);
    assert_eq!(after.nlink(), 1);
    assert!(leftovers(&f.checkout).is_empty());
}

/// Another editor replaces the whole file after the check: the side name
/// links their file, the check after the rename sees it, and it goes back.
#[test]
fn without_the_exchange_a_file_replaced_before_the_link_is_put_back() {
    let f = fixture("a.txt", "old");
    let path = f.checkout.join("a.txt");
    let error = save_with(
        f.root.dir(),
        Path::new("a.txt"),
        b"mine",
        &revision_of(b"old"),
        Exchange::Unsupported,
        &mut |stage, _, _| {
            if stage != SaveStage::BeforeExchange {
                return;
            }
            let staged = f.checkout.join("other-editor.tmp");
            fs::write(&staged, "theirs, renamed over").unwrap();
            fs::rename(&staged, &path).unwrap();
        },
    )
    .unwrap_err();
    assert_eq!(error.code, ErrorCode::Conflict);
    assert_eq!(
        error.actual_revision.as_deref(),
        Some(revision_of(b"theirs, renamed over").as_str())
    );
    assert_eq!(fs::read_to_string(&path).unwrap(), "theirs, renamed over");
    assert!(leftovers(&f.checkout).is_empty());
}

/// A write into the original after it was linked aside and before the
/// rename lands in the file the side name keeps, so it is seen and put back.
#[test]
fn without_the_exchange_a_write_into_the_file_just_before_the_rename_is_put_back() {
    let f = fixture("a.txt", "old");
    let path = f.checkout.join("a.txt");
    let error = save_with(
        f.root.dir(),
        Path::new("a.txt"),
        b"mine",
        &revision_of(b"old"),
        Exchange::Unsupported,
        &mut |stage, _, _| {
            if stage == SaveStage::BeforeReplace {
                fs::write(&path, "theirs, written in place").unwrap();
            }
        },
    )
    .unwrap_err();
    assert_eq!(error.code, ErrorCode::Conflict);
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        "theirs, written in place"
    );
    assert!(leftovers(&f.checkout).is_empty());
}

/// A third writer replaces the path before the second writer's file is put
/// back: the rename back would overwrite it, so the second writer's file
/// stays beside the path and the third writer's stays at it.
#[test]
fn without_the_exchange_a_third_writer_before_the_put_back_keeps_its_file() {
    let f = fixture("a.txt", "old");
    let path = f.checkout.join("a.txt");
    let error = save_with(
        f.root.dir(),
        Path::new("a.txt"),
        b"mine",
        &revision_of(b"old"),
        Exchange::Unsupported,
        &mut |stage, _, _| match stage {
            SaveStage::BeforeReplace => fs::write(&path, "theirs").unwrap(),
            SaveStage::BeforeSwapBack => {
                let staged = f.checkout.join("third-editor.tmp");
                fs::write(&staged, "third").unwrap();
                fs::rename(&staged, &path).unwrap();
            }
            SaveStage::BeforeExchange => {}
        },
    )
    .unwrap_err();
    assert_eq!(error.code, ErrorCode::Conflict);
    assert_eq!(fs::read_to_string(&path).unwrap(), "third");
    assert_eq!(
        error.actual_revision.as_deref(),
        Some(revision_of(b"third").as_str())
    );
    let kept: Vec<String> = leftovers(&f.checkout)
        .iter()
        .map(|name| fs::read_to_string(f.checkout.join(name)).unwrap())
        .collect();
    assert_eq!(kept, vec!["theirs".to_owned()], "{error:?}");
}

/// A save that ended between the link and the rename left a second name for
/// the file itself. The next save removes it rather than refusing the file
/// as hard-linked, and keeps an original a save displaced before it died.
#[test]
fn a_side_link_a_dead_save_left_is_removed_by_the_next_save() {
    let f = fixture("a.txt", "old");
    let path = f.checkout.join("a.txt");
    fs::hard_link(&path, f.checkout.join(".a.txt.hide-save-1-0")).unwrap();
    fs::write(f.checkout.join(".a.txt.hide-save-2-0"), "older").unwrap();
    save(
        f.root.dir(),
        Path::new("a.txt"),
        b"new",
        &revision_of(b"old"),
    )
    .unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), "new");
    assert_eq!(
        leftovers(&f.checkout),
        vec![".a.txt.hide-save-2-0".to_owned()]
    );
}
