//! What each saved store does when its file is damaged, locked, from a newer
//! build, refused by the disk or cut short by a stop: what a start could not
//! use is never replaced.
//!
//! A store of one file ([`STORES`]) sets a damaged or newer one aside and
//! starts again beside it. One it could not open may be whole: it stays for
//! the next start, and this run saves nothing over it. A folder with an index
//! (the missions, Hide Bot's threads and the bots they name) stays as it is
//! and is not written in that run, since a new index would drop what the
//! folder still holds
//! ([`a_folder_whose_index_a_start_cannot_read_is_left_whole`]).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde_json::json;

use crate::latest_file::DISK_WAIT;

/// Saves a value that names `n` and returns once the write ended, whether
/// the disk took it or not.
type Save = Box<dyn FnMut(u64)>;

struct Store {
    name: &'static str,
    path: fn(&Path) -> PathBuf,
    /// Reads the store as a start does, and hands back its saves.
    start: fn(&Path) -> Save,
}

const STORES: [Store; 7] = [
    Store {
        name: "core state",
        path: core_state,
        start: |dir| {
            let path = core_state(dir);
            let (mut state, sizes, _) = crate::persistence::load(&path);
            Box::new(move |n| {
                state.expanded_paths = vec![n.to_string()];
                let _ = crate::persistence::save(&path, &state, &sizes);
            })
        },
    },
    Store {
        name: "automations",
        path: hide_kit::layout::automations_store,
        start: |dir| {
            let (store, mut book, _) =
                crate::runtime::automations::restore(hide_kit::layout::automations_store(dir));
            Box::new(move |n| {
                book.last_choice = Some(crate::automations::AgentChoice {
                    kind: "claude".into(),
                    profile: None,
                    model: Some(n.to_string()),
                    effort: None,
                });
                if let Some(store) = &store {
                    let _ = store.save_written(book.clone()).wait(DISK_WAIT);
                }
            })
        },
    },
    Store {
        name: "Desk",
        path: hide_kit::layout::desk_store,
        start: |dir| {
            let store = crate::desk::DeskStore::new(hide_kit::layout::desk_store(dir));
            let mut stored = store.restore();
            Box::new(move |n| {
                stored.lane.view_width = Some(400 + n as u32);
                let _ = store.save_written(stored.clone()).wait(DISK_WAIT);
            })
        },
    },
    Store {
        name: "mission history",
        path: |dir| {
            hide_kit::layout::mission_history(&hide_kit::layout::missions_dir(dir), "mission-1")
        },
        start: |dir| {
            use crate::mission_events::{EventKind, MissionEvent, MissionEventStore};
            let store = MissionEventStore::new(hide_kit::layout::mission_histories(dir));
            store.restore(["mission-1"].into_iter());
            Box::new(move |n| {
                store.append(
                    "mission-1",
                    &[std::sync::Arc::new(MissionEvent::new(n, EventKind::Node))],
                );
                let _ = store.read_barrier().wait();
            })
        },
    },
    Store {
        name: "bot connections",
        path: hide_kit::layout::access_store,
        start: |dir| {
            let (store, _) = crate::runtime::access::restore(hide_kit::layout::access_store(dir));
            Box::new(move |n| {
                let connections = json!({"schema_version": 5, "converted": [
                    {"id": format!("{n:016x}"), "name": "old", "key_sha256": format!("{n:064x}")},
                ]});
                let stored =
                    crate::access::decode(&serde_json::to_vec(&connections).unwrap()).unwrap();
                let _ = store.save_written(stored).wait(DISK_WAIT);
            })
        },
    },
    Store {
        name: "dashboard",
        path: hide_kit::layout::dashboard_store,
        start: |dir| {
            let (store, mut book) =
                crate::dashboard::restore(hide_kit::layout::dashboard_store(dir));
            Box::new(move |n| {
                let target = crate::dashboard::Target::Address {
                    url: format!("https://example.com/{n}"),
                    checkout: None,
                };
                book.add("local", target, None, n).unwrap();
                let _ = store.save_written(book.clone()).wait(DISK_WAIT);
            })
        },
    },
    Store {
        name: "input queue",
        path: hide_kit::layout::input_queue,
        start: |dir| {
            let store =
                crate::input_queue::InputQueueStore::new(hide_kit::layout::input_queue(dir));
            let mut queues = store.restore();
            Box::new(move |n| {
                queues.next_id = n;
                let _ = store.save_written(queues.clone()).wait(DISK_WAIT);
            })
        },
    },
];

fn core_state(dir: &Path) -> PathBuf {
    dir.join(crate::node_migration::CORE_STATE)
}

/// Why a start cannot read a file.
#[derive(Clone, Copy, Debug)]
enum Fault {
    Torn,
    Newer,
    Locked,
}

const FAULTS: [Fault; 3] = [Fault::Torn, Fault::Newer, Fault::Locked];

/// A file under a fault; dropping it lets the file be read again, wherever
/// it is by then.
struct Faulty {
    bytes: Vec<u8>,
    path: PathBuf,
    /// Another program's hold on it, which on Windows also refuses its move.
    #[cfg(windows)]
    held: Option<std::fs::File>,
}

impl Faulty {
    /// `None` where the account reads past every permission (root).
    fn plant(path: &Path, fault: Fault) -> Option<Self> {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let bytes = match fault {
            Fault::Torn => b"{\"schema_version\": 1, \"what the operator".to_vec(),
            Fault::Newer => br#"{"schema_version": 99, "what": "a newer build saved"}"#.to_vec(),
            Fault::Locked => std::fs::read(path)
                .unwrap_or_else(|_| b"{\"schema_version\": 1, \"held\": true}".to_vec()),
        };
        std::fs::write(path, &bytes).unwrap();
        #[cfg(windows)]
        let held = matches!(fault, Fault::Locked).then(|| {
            use std::os::windows::fs::OpenOptionsExt;
            std::fs::OpenOptions::new()
                .read(true)
                .share_mode(0)
                .open(path)
                .unwrap()
        });
        #[cfg(unix)]
        if matches!(fault, Fault::Locked) {
            mode(path, 0o000);
        }
        (!matches!(fault, Fault::Locked) || std::fs::read(path).is_err()).then(|| Self {
            bytes,
            path: path.to_owned(),
            #[cfg(windows)]
            held,
        })
    }

    /// Lets the file be read again: where it is now, its own path or the one
    /// it was set aside under.
    fn release(&mut self) -> Vec<PathBuf> {
        #[cfg(windows)]
        drop(self.held.take());
        let mut found = asides(&self.path);
        if self.path.exists() {
            found.push(self.path.clone());
        }
        #[cfg(unix)]
        for path in &found {
            mode(path, 0o600);
        }
        found.retain(|path| std::fs::read(path).unwrap() == self.bytes);
        found
    }
}

#[cfg(unix)]
fn mode(path: &Path, mode: u32) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
}

/// The files `path`'s store set aside.
fn asides(path: &Path) -> Vec<PathBuf> {
    let name = format!(
        "{}.unreadable-",
        path.file_name().unwrap().to_str().unwrap()
    );
    std::fs::read_dir(path.parent().unwrap())
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| {
            let found = path.file_name().unwrap().to_str().unwrap();
            found.starts_with(&name)
        })
        .collect()
}

#[test]
fn a_damaged_or_newer_file_is_set_aside_and_the_store_saves_in_its_place() {
    for store in &STORES {
        for fault in [Fault::Torn, Fault::Newer] {
            let case = format!("{} {fault:?}", store.name);
            let state = tempfile::tempdir().unwrap();
            let path = (store.path)(state.path());
            let mut faulty = Faulty::plant(&path, fault).unwrap();
            (store.start)(state.path())(1);
            assert_eq!(faulty.release(), asides(&path), "{case}");
            assert_eq!(asides(&path).len(), 1, "{case}: the original is kept");
            let saved = std::fs::read(&path).unwrap();
            drop((store.start)(state.path()));
            assert_eq!(asides(&path).len(), 1, "{case}: and what followed reads");
            assert_eq!(std::fs::read(&path).unwrap(), saved, "{case}");
        }
    }
}

/// A file that only could not be opened is whole: moved, the operator would
/// find their devices and agents gone. It stays, also once it opens again
/// within the run, and the next start reads it.
#[test]
fn a_file_that_was_locked_at_the_start_is_read_whole_by_the_next_one() {
    for store in &STORES {
        let state = tempfile::tempdir().unwrap();
        let path = (store.path)(state.path());
        (store.start)(state.path())(1);
        let Some(mut locked) = Faulty::plant(&path, Fault::Locked) else {
            return;
        };
        let mut save = (store.start)(state.path());
        save(2);
        assert_eq!(
            locked.release(),
            std::slice::from_ref(&path),
            "{}",
            store.name
        );
        save(3);
        drop(save);
        assert_eq!(
            locked.release(),
            std::slice::from_ref(&path),
            "{}",
            store.name
        );
        (store.start)(state.path())(4);
        assert!(asides(&path).is_empty(), "{}: it reads", store.name);
        assert_ne!(
            std::fs::read(&path).unwrap(),
            locked.bytes,
            "{}: and saves in its place again",
            store.name
        );
    }
}

/// A damaged file in a folder that takes no move stays too, and this run
/// saves nothing over it, also once the folder would take it.
#[cfg(unix)]
#[test]
fn a_file_that_cannot_be_set_aside_is_not_saved_over_in_that_run() {
    for store in &STORES {
        let state = tempfile::tempdir().unwrap();
        let path = (store.path)(state.path());
        let mut faulty = Faulty::plant(&path, Fault::Torn).unwrap();
        let Some(full) = NoRoom::at(&path) else {
            return;
        };
        let mut save = (store.start)(state.path());
        save(1);
        drop(full);
        save(2);
        drop(save);
        assert_eq!(
            faulty.release(),
            std::slice::from_ref(&path),
            "{}",
            store.name
        );
    }
}

/// The disk takes no write of the file, as a full one takes none, until this
/// is dropped.
struct NoRoom {
    #[cfg(unix)]
    folder: PathBuf,
    #[cfg(windows)]
    _held: std::fs::File,
}

impl NoRoom {
    /// `None` where the account writes past every permission (root).
    fn at(path: &Path) -> Option<Self> {
        #[cfg(unix)]
        {
            let folder = path.parent().unwrap().to_owned();
            mode(&folder, 0o500);
            let full = Self { folder };
            std::fs::write(full.folder.join("probe"), b"")
                .is_err()
                .then_some(full)
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            let held = std::fs::OpenOptions::new()
                .read(true)
                .share_mode(1)
                .open(path)
                .unwrap();
            Some(Self { _held: held })
        }
    }
}

#[cfg(unix)]
impl Drop for NoRoom {
    fn drop(&mut self) {
        mode(&self.folder, 0o700);
    }
}

#[test]
fn a_save_the_disk_refuses_leaves_the_last_one_whole_and_the_next_one_lands() {
    for store in &STORES {
        let state = tempfile::tempdir().unwrap();
        let path = (store.path)(state.path());
        let mut save = (store.start)(state.path());
        save(1);
        let last = std::fs::read(&path).unwrap();
        let Some(full) = NoRoom::at(&path) else {
            return;
        };
        save(2);
        assert_eq!(std::fs::read(&path).unwrap(), last, "{}", store.name);
        drop(full);
        let beside = std::fs::read_dir(path.parent().unwrap())
            .unwrap()
            .filter(|entry| {
                let name = entry.as_ref().unwrap().file_name();
                name.to_str().unwrap().contains(".hide-")
            })
            .count();
        assert_eq!(beside, 0, "{}: no part of the refused save", store.name);
        save(3);
        assert_ne!(std::fs::read(&path).unwrap(), last, "{}", store.name);
    }
}

/// A stop between a save's temporary file and its rename leaves the last save
/// as it was, and one between setting a file aside and the first save after
/// it leaves the original where it was moved.
#[test]
fn a_stop_between_two_writes_loses_neither_the_last_save_nor_the_original() {
    for store in &STORES {
        let state = tempfile::tempdir().unwrap();
        let path = (store.path)(state.path());
        (store.start)(state.path())(1);
        let last = std::fs::read(&path).unwrap();
        let name = path.file_name().unwrap().to_str().unwrap();
        std::fs::write(path.with_file_name(format!(".{name}.hide-1-0")), b"{\"half").unwrap();
        drop((store.start)(state.path()));
        assert_eq!(std::fs::read(&path).unwrap(), last, "{}", store.name);
        assert!(asides(&path).is_empty(), "{}: it was read", store.name);

        let mut faulty = Faulty::plant(&path, Fault::Torn).unwrap();
        drop((store.start)(state.path()));
        (store.start)(state.path())(2);
        let kept = faulty.release();
        assert!(
            kept.len() == 1 && kept[0] != path,
            "{}: {kept:?}",
            store.name
        );
        assert!(path.exists(), "{}: saves again", store.name);
    }
}

fn core(state: &Path) -> Box<crate::Core> {
    let home = state.join("home");
    std::fs::create_dir_all(&home).unwrap();
    crate::Core::create(
        crate::CoreOptions {
            schema_version: crate::SCHEMA_VERSION,
            home: Some(home.display().to_string()),
            node_id: crate::node::test_node(),
            app_state_path: core_state(state).display().to_string(),
            host_helper_root: None,
            host_cli_dir: None,
            workspace_views_path: None,
            shortcut_import_path: None,
            local_issues_path: None,
            machine_name: None,
            windows_drives: None,
            account_state_folder: false,
        },
        std::sync::Arc::new(hide_node::Local::new(Some(home))),
        None,
        crate::node::test_devices(),
        crate::node::test_terminals().0,
        crate::node::test_terminals().1,
    )
    .expect("a core starts")
}

/// The core starts over a core state it cannot read, saves the next change,
/// and tells the window that opens on it, with the original's place in the
/// diagnostics.
#[test]
#[allow(clippy::disallowed_methods)] // polls for the file the core's save thread writes, bounded by a deadline
fn a_core_that_cannot_read_its_state_keeps_it_and_says_where() {
    for fault in [Fault::Torn, Fault::Newer] {
        let state = tempfile::tempdir().unwrap();
        let path = core_state(state.path());
        let mut faulty = Faulty::plant(&path, fault).unwrap();
        let core = core(state.path());
        let snapshot = String::from_utf8(core.snapshot_delta(0)).unwrap();
        assert_eq!(told(&core), "ui_state.set_aside", "{fault:?}");
        assert_eq!(told(&core), serde_json::Value::Null, "{fault:?}: once");
        let event = json!({
            "schema_version": crate::SCHEMA_VERSION, "kind": "practice_invite_close",
            "payload": null,
        });
        assert!(core.dispatch_bytes(event.to_string().as_bytes()));
        let saved = || {
            std::fs::read(&path)
                .ok()
                .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
                .is_some_and(|saved| saved["practice_invite_closed"] == true)
        };
        let deadline = std::time::Instant::now() + DISK_WAIT;
        while !saved() {
            assert!(std::time::Instant::now() < deadline, "{fault:?}: no save");
            std::thread::sleep(std::time::Duration::from_millis(5)); // wait-ok: the change in the file the save thread writes, within DISK_WAIT
        }
        let kept = faulty.release();
        assert_eq!(kept.len(), 1, "{fault:?}: the original is kept");
        let name = kept[0].file_name().unwrap().to_str().unwrap();
        assert!(
            snapshot.contains("ui_state.unread") && snapshot.contains(name),
            "{fault:?}: the diagnostics name {name}"
        );
    }
}

/// The failure a window that opens now is told.
fn told(core: &crate::Core) -> serde_json::Value {
    let attached = json!({
        "schema_version": crate::SCHEMA_VERSION, "kind": "ui_attached",
        "payload": {"attached": true},
    });
    // Answers whether the snapshot changed, which it need not.
    core.dispatch_bytes(attached.to_string().as_bytes());
    let snapshot: serde_json::Value = serde_json::from_slice(&core.snapshot_delta(0)).unwrap();
    snapshot["rest"]["status"]["last_error"]["kind"].clone()
}

/// Only a state set aside is told: one left in its place is read by the next
/// start, and nothing was there to lose without one.
#[test]
fn a_core_whose_state_stayed_in_its_place_or_was_never_there_tells_nothing() {
    let state = tempfile::tempdir().unwrap();
    let start = || told(&core(state.path()));
    assert_eq!(start(), serde_json::Value::Null);
    let path = core_state(state.path());
    let Some(mut locked) = Faulty::plant(&path, Fault::Locked) else {
        return;
    };
    assert_eq!(start(), serde_json::Value::Null);
    assert_eq!(locked.release(), std::slice::from_ref(&path));
}

/// A state folder with a finished mission, and a made bot with a thread that
/// a start has placed in the bot's conversation.
fn folders() -> tempfile::TempDir {
    use crate::desk::thread_store::{ThreadIndex, ThreadLine, ThreadStore};
    use hide_kit::layout;
    let state = tempfile::tempdir().unwrap();
    let mut mission = crate::missions::tests::mission();
    mission.status = crate::missions::MissionStatus::Done;
    mission.closed_at_unix_ms = Some(2);
    let book = crate::missions::MissionBook {
        missions: vec![mission],
        next: 1,
        ..Default::default()
    };
    crate::mission_store::MissionFiles::new(layout::missions_dir(state.path()), None)
        .write(&book, &mut Vec::new())
        .unwrap();

    let mut bots = crate::desk::bots::BotList::of(&Default::default());
    let mut made = bots.bots[0].clone();
    made.id = crate::desk::bots::made_id(1);
    made.name = "Made".into();
    let bot = made.id.clone();
    bots.bots.push(made);
    bots.next_id = 2;
    let threads = layout::desk_threads_dir(state.path());
    std::fs::create_dir_all(&threads).unwrap();
    std::fs::write(
        layout::desk_bots_store(state.path()),
        crate::desk::bots::encode_for_test(&bots),
    )
    .unwrap();
    let mut line = ThreadLine::new(1, None, "a thread of the made bot", &[]);
    line.number = 1;
    line.bot = Some(bot);
    let store = ThreadStore::new(threads.clone(), layout::desk_bots_store(state.path()));
    let index = ThreadIndex {
        next_number: 2,
        lines: vec![line],
        ..Default::default()
    };
    store
        .save_index_then(index, Vec::new())
        .wait(DISK_WAIT)
        .unwrap();
    drop(store);
    // As a build before the conversations left it: the first start moves the
    // thread into the bot's, and the second finds nothing left to move.
    std::fs::remove_file(layout::desk_rooms_index(&threads)).unwrap();
    drop(core(state.path()));
    drop(core(state.path()));
    let rooms = std::fs::read_to_string(layout::desk_rooms_index(&threads)).unwrap();
    assert!(rooms.contains("\"bot\":\"b1\""), "{rooms}");
    ask_in_the_conversation(&threads, &rooms);
    drop(core(state.path()));
    state
}

/// Three questions of the made bot's conversation that wait at once, as its
/// agent asked them: on its line and as cards in its file.
fn ask_in_the_conversation(threads: &Path, rooms: &str) {
    use hide_kit::layout;
    let number = layout::DESK_CONVERSATION_BASE + 1;
    let mut index: serde_json::Value = serde_json::from_str(rooms).unwrap();
    let path = layout::desk_thread_file(threads, number);
    let mut body: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    let first = body["conversation"]["next_id"].as_u64().unwrap() + 1;
    let asks: Vec<serde_json::Value> = (first..first + 3)
        .map(|item| json!({"item": item, "at_ms": item, "question": format!("Question {item}?")}))
        .collect();
    let lines = index["lines"].as_array_mut().unwrap();
    let line = lines
        .iter_mut()
        .find(|line| line["number"] == number)
        .unwrap();
    line["earlier_asks"] = json!(asks[..2]);
    line["ask"] = asks[2].clone();
    let items = body["conversation"]["items"].as_array_mut().unwrap();
    items.extend(asks.iter().map(|ask| {
        json!({"kind": "ask", "id": ask["item"], "question": ask["question"], "at_ms": ask["at_ms"]})
    }));
    body["conversation"]["next_id"] = json!(first + 2);
    std::fs::write(layout::desk_rooms_index(threads), index.to_string()).unwrap();
    std::fs::write(path, body.to_string()).unwrap();
}

/// The questions the made bot's conversation waits on, as its line and as
/// its cards say.
fn questions(state: &Path) -> [Vec<u64>; 2] {
    use hide_kit::layout;
    let threads = layout::desk_threads_dir(state);
    let number = layout::DESK_CONVERSATION_BASE + 1;
    let read = |path: PathBuf| -> serde_json::Value {
        serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
    };
    let index = read(layout::desk_rooms_index(&threads));
    let lines = index["lines"].as_array().unwrap();
    let line = lines.iter().find(|line| line["number"] == number).unwrap();
    let earlier = line["earlier_asks"].as_array().into_iter().flatten();
    let asks = earlier
        .chain(line.get("ask"))
        .map(|ask| ask["item"].as_u64().unwrap())
        .collect();
    let body = read(layout::desk_thread_file(&threads, number));
    let cards = body["conversation"]["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|item| {
            item["kind"] == "ask"
                && item.get("answer").is_none_or(|a| a.is_null())
                && item["replaced"] != true
        })
        .map(|item| item["id"].as_u64().unwrap())
        .collect();
    [asks, cards]
}

/// A conversation holds several questions at once: a stop between the two
/// files, or a file of it that is gone, loses none that still waits.
#[test]
fn a_conversations_questions_all_come_back_when_its_file_is_gone() {
    use hide_kit::layout;
    let state = folders();
    let [asks, cards] = questions(state.path());
    assert_eq!(asks.len(), 3, "each waits after a start");
    assert_eq!(asks, cards);
    let threads = layout::desk_threads_dir(state.path());
    std::fs::remove_file(layout::desk_thread_file(
        &threads,
        layout::DESK_CONVERSATION_BASE + 1,
    ))
    .unwrap();
    drop(core(state.path()));
    assert_eq!(questions(state.path()), [asks.clone(), asks]);
}

/// Every saved file of the missions, the bots and the threads.
fn files(state: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    fn walk(folder: &Path, found: &mut BTreeMap<PathBuf, Vec<u8>>) {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(&path, found);
            } else {
                found.insert(path.clone(), std::fs::read(&path).unwrap());
            }
        }
    }
    let mut found = BTreeMap::new();
    walk(&hide_kit::layout::missions_dir(state), &mut found);
    walk(&hide_kit::layout::desk_dir(state), &mut found);
    found
}

/// The bots a start could not read were the case that lost: their
/// conversations were read against a list that lacked them, and saved
/// without their lines.
#[test]
fn a_folder_whose_index_a_start_cannot_read_is_left_whole() {
    use hide_kit::layout;
    let state = folders();
    let missions = layout::missions_dir(state.path());
    let threads = layout::desk_threads_dir(state.path());
    let healthy = files(state.path());
    for path in [
        layout::mission_index(&missions),
        layout::mission_file(&missions, "mission-1"),
        layout::desk_bots_store(state.path()),
        layout::desk_threads_index(&threads),
        layout::desk_rooms_index(&threads),
        layout::desk_thread_file(&threads, layout::DESK_CONVERSATION_BASE + 1),
    ] {
        for fault in FAULTS {
            let case = format!("{} {fault:?}", path.file_name().unwrap().display());
            let Some(mut faulty) = Faulty::plant(&path, fault) else {
                continue;
            };
            drop(core(state.path()));
            assert_eq!(
                faulty.release(),
                std::slice::from_ref(&path),
                "{case}: left in place"
            );
            let after = files(state.path());
            for (other, bytes) in healthy.iter().filter(|(other, _)| **other != path) {
                assert_eq!(after.get(other), Some(bytes), "{case}: {}", other.display());
            }
            std::fs::write(&path, &healthy[&path]).unwrap();
        }
    }
    drop(core(state.path()));
    assert_eq!(files(state.path()), healthy, "and read again as it was");
}

/// `desk.json` keeps a copy of the default bot's agent, which an older Hide
/// may change there; a file that is lost, or locked for one run, is no such
/// change.
#[test]
fn the_default_bot_keeps_its_agent_when_the_file_with_its_copy_cannot_be_read() {
    let claude = Some(crate::desk::AdapterId::CLAUDE);
    for fault in [Fault::Torn, Fault::Locked] {
        let state = tempfile::tempdir().unwrap();
        let path = hide_kit::layout::desk_bots_store(state.path());
        let desk = hide_kit::layout::desk_store(state.path());
        let mut stored = crate::desk::Stored::default();
        stored.settings.default_agent = claude;
        let mut bots = crate::desk::bots::BotList::of(&stored);
        bots.bots[0].model = Some("the chosen one".into());
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, crate::desk::bots::encode_for_test(&bots)).unwrap();
        std::fs::write(&desk, crate::desk::encode_for_test(&stored)).unwrap();
        let Some(mut faulty) = Faulty::plant(&desk, fault) else {
            continue;
        };
        drop(core(state.path()));
        faulty.release();
        drop(core(state.path()));
        let saved: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(saved["bots"][0]["agent"], "claude", "{fault:?}");
        assert_eq!(saved["bots"][0]["model"], "the chosen one", "{fault:?}");
    }
}
