//! The stamps the Explorer's watch and the shown files' watch compare (PRD
//! S5.5 B43): a folder's stamp moves when its list of names changes or
//! another folder takes its path, a file's when it is written or replaced,
//! each stays put otherwise, and nothing outside the checkout is read.

use std::fs;
use std::path::Path;

use hide_host::list::{MAX_STAMPED_FOLDERS, stamps};
use hide_host::{ErrorCode, Root};

/// A link at `link`, where this account may make one: without it the name leads
/// nowhere, which is answered as a link that leaves the checkout is.
fn leak(target: &Path, link: &Path) {
    match hide_platform::fs::link::create_link(target, link) {
        Err(error) if hide_platform::fs::link::needs_privilege(&error) => {}
        made => made.unwrap(),
    }
}

/// Returns once the file system's clock has passed the time `folder` was last
/// changed at: a change inside one tick of that clock leaves the time alone.
fn past_the_tick(folder: &Path, probe: &Path) {
    let changed = fs::metadata(folder).unwrap().modified().unwrap();
    loop {
        fs::write(probe, "x").unwrap();
        if fs::metadata(probe).unwrap().modified().unwrap() > changed {
            return;
        }
        std::thread::yield_now();
    }
}

#[test]
fn a_folders_stamp_moves_only_when_its_names_change_or_it_is_replaced() {
    let outer = tempfile::tempdir().unwrap();
    let checkout = outer.path().join("checkout");
    fs::create_dir_all(checkout.join("src")).unwrap();
    fs::create_dir(outer.path().join("outside")).unwrap();
    leak(&outer.path().join("outside"), &checkout.join("escape"));
    let root = Root::open(&checkout).unwrap();
    let folders = [
        "".to_owned(),
        "src".to_owned(),
        "escape".to_owned(),
        "gone".to_owned(),
    ];

    let first = stamps(root.dir(), &folders).unwrap();
    assert!(first[0].is_some() && first[1].is_some());
    assert_eq!(
        first[2], None,
        "a link that leaves the checkout is not read"
    );
    assert_eq!(first[3], None);
    assert_eq!(
        stamps(root.dir(), &folders).unwrap(),
        first,
        "nothing changed"
    );

    past_the_tick(&checkout.join("src"), &outer.path().join("probe"));
    fs::write(checkout.join("src/new.txt"), "x").unwrap();
    let added = stamps(root.dir(), &folders).unwrap();
    assert_eq!(
        added[0], first[0],
        "a change inside src leaves the root's names alone"
    );
    assert_ne!(added[1], first[1]);

    fs::rename(checkout.join("src"), checkout.join("old")).unwrap();
    fs::create_dir(checkout.join("src")).unwrap();
    let replaced = stamps(root.dir(), &folders).unwrap();
    assert_ne!(
        replaced[1], added[1],
        "another folder at the path is another stamp"
    );

    let error = stamps(root.dir(), &vec![String::new(); MAX_STAMPED_FOLDERS + 1]).unwrap_err();
    assert_eq!(error.code, ErrorCode::TooLarge);
    let error = stamps(root.dir(), &["../outside".to_owned()]).unwrap_err();
    assert_eq!(error.code, ErrorCode::InvalidPath);
}

#[test]
fn a_files_stamp_moves_when_it_is_written_or_replaced() {
    let outer = tempfile::tempdir().unwrap();
    let checkout = outer.path().join("checkout");
    fs::create_dir_all(checkout.join("docs")).unwrap();
    fs::write(checkout.join("docs/plan.md"), "one").unwrap();
    fs::write(outer.path().join("secret.md"), "outside").unwrap();
    leak(&outer.path().join("secret.md"), &checkout.join("leak.md"));
    let root = Root::open(&checkout).unwrap();
    let files = ["docs/plan.md".to_owned(), "leak.md".to_owned()];

    let first = stamps(root.dir(), &files).unwrap();
    assert!(first[0].is_some());
    assert_eq!(
        first[1], None,
        "a link that leaves the checkout is not read"
    );
    assert_eq!(
        stamps(root.dir(), &files).unwrap(),
        first,
        "nothing changed"
    );

    fs::write(checkout.join("docs/plan.md"), "one, then two").unwrap();
    let written = stamps(root.dir(), &files).unwrap();
    assert_ne!(written[0], first[0], "a write in place moves the stamp");

    fs::write(checkout.join("docs/next.md"), "three").unwrap();
    fs::rename(checkout.join("docs/next.md"), checkout.join("docs/plan.md")).unwrap();
    let replaced = stamps(root.dir(), &files).unwrap();
    assert_ne!(
        replaced[0], written[0],
        "an editor's atomic save moves the stamp"
    );

    // A restored or copied file brings its time with it.
    let time = fs::metadata(checkout.join("docs/plan.md"))
        .unwrap()
        .modified()
        .unwrap();
    fs::write(checkout.join("docs/next.md"), "other").unwrap();
    fs::File::options()
        .write(true)
        .open(checkout.join("docs/next.md"))
        .unwrap()
        .set_modified(time)
        .unwrap();
    fs::rename(checkout.join("docs/next.md"), checkout.join("docs/plan.md")).unwrap();
    assert_ne!(
        stamps(root.dir(), &files).unwrap()[0],
        replaced[0],
        "another file of the same time and size is another stamp"
    );

    fs::remove_file(checkout.join("docs/plan.md")).unwrap();
    assert_eq!(stamps(root.dir(), &files).unwrap()[0], None);
}
