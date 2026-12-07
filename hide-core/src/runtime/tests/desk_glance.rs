//! 한눈에 at Desk's right: the sessions Desk's store keeps (the ones Desk
//! started and the ones the operator opened beside Desk) and the files read
//! from the Views those sessions and Desk's own agent opened, each with the
//! View's own seen record. Each test drives the runtime's own opens and
//! events and reads the `desk_jobs` section it publishes.

use super::desk_own_desk::{agent_open, desk_runtime_with_other, desk_views};
use super::unseen_views::{CHECKOUT, fixture, keyboard, open};
use super::*;
use crate::model::DeskGlanceSnapshot;
use serde_json::json;

fn glance(runtime: &mut Runtime) -> DeskGlanceSnapshot {
    runtime.compose_desk_jobs();
    runtime
        .snapshot
        .desk_jobs
        .as_ref()
        .expect("Desk's cards are published")
        .glance
        .clone()
}

fn open_beside(runtime: &mut Runtime, pane: &str) {
    assert!(
        runtime.open_session_thread(crate::runtime::session_thread::ThreadOpenPayload {
            pane_id: pane.into(),
            pane_conversation: false,
        })
    );
}

fn files(glance: &DeskGlanceSnapshot) -> Vec<(String, Option<String>, bool)> {
    glance
        .files
        .iter()
        .map(|file| {
            (
                file.output.label.clone(),
                file.pane_id.clone(),
                file.output.seen,
            )
        })
        .collect()
}

fn seen_on_desk(runtime: &mut Runtime, device: &str, checkout: &str, view: &str) {
    runtime.dispatch_json(&explorer_event(
        "desk_output_seen",
        json!({"device_id": device, "checkout": checkout, "id": view}),
    ));
}

#[test]
fn a_session_opened_beside_desk_is_listed_newest_first_with_the_views_it_opened() {
    let (_root, runtime) = fixture(false);
    let mut guard = runtime.lock().unwrap();
    guard.start_test_desk();
    keyboard(&mut guard, None);
    let notes = open(&mut guard, "recipient", "notes.md");
    let report = open(&mut guard, "sender", "report.md");
    // Source code is no 결과물, so 한눈에 lists it no more than `뷰 N` does.
    open(&mut guard, "recipient", "src/main.rs");
    assert_eq!(glance(&mut guard), DeskGlanceSnapshot::default());

    open_beside(&mut guard, "recipient");
    let listed = glance(&mut guard);
    assert_eq!(listed.sessions, ["recipient"]);
    assert_eq!(
        files(&listed),
        [("notes.md".into(), Some("recipient".into()), false)],
        "only the listed session's Views, the other session's report not among them"
    );
    let named = &guard.snapshot.desk_jobs.as_ref().unwrap().named;
    assert!(
        named
            .iter()
            .any(|card| card.pane_id.as_deref() == Some("recipient")),
        "the row reads the session's card"
    );
    assert_eq!(
        guard.desk_stored_for_test().glance[0].pane_id,
        "recipient",
        "Desk's store keeps it"
    );

    // Closing the thread keeps it listed; the next one opened is the newest.
    assert!(guard.close_session_thread());
    open_beside(&mut guard, "sender");
    let listed = glance(&mut guard);
    assert_eq!(listed.sessions, ["sender", "recipient"]);
    // Not looked at first, then the newest first; a look moves it down.
    seen_on_desk(&mut guard, crate::node::TEST_NODE, CHECKOUT, &report);
    let listed = glance(&mut guard);
    assert_eq!(
        files(&listed),
        [
            ("notes.md".into(), Some("recipient".into()), false),
            ("report.md".into(), Some("sender".into()), true),
        ]
    );
    assert_eq!(listed.files[0].output.id, notes);
    assert_eq!(
        listed.files[0].thread, None,
        "a session's file is no thread's"
    );
    assert!(
        listed
            .files
            .iter()
            .all(|file| file.opened_at_unix_ms.is_some()),
        "each says when its agent opened it (PRD Hide Bot 2 B51)"
    );
    assert!(listed.bot_files_more.is_empty());
}

#[test]
fn glance_is_read_back_after_a_restart_through_desks_store() {
    let (_root, runtime) = fixture(false);
    let mut guard = runtime.lock().unwrap();
    guard.start_test_desk();
    open_beside(&mut guard, "recipient");
    let saved = crate::desk::encode_for_test(guard.desk_stored_for_test());

    let restored = crate::desk::decode_for_test(&saved).unwrap();
    assert_eq!(
        restored
            .glance
            .iter()
            .map(|kept| kept.pane_id.as_str())
            .collect::<Vec<_>>(),
        ["recipient"]
    );
}

#[test]
fn a_file_desks_agent_opens_is_listed_as_desks_to_look_at_until_seen_on_its_desk() {
    let (mut runtime, other, _) = desk_runtime_with_other("glance-desk-agent");
    let file = other.join("plan.md");
    std::fs::write(&file, "plan\n").expect("fixture");
    agent_open(&mut runtime, "r-1", &file).expect("Desk opens a file of a project");

    let listed = glance(&mut runtime);
    assert_eq!(files(&listed), [("plan.md".into(), None, false)]);
    // The thread whose seat opened it, and its bot, are the file's, so the
    // thread's chip strip and its bot's 개요 list it (PRD Hide Bot 2 B47,
    // B51); a session's file names neither.
    let thread = runtime.test_thread();
    assert_eq!(listed.files[0].thread, Some(thread));
    assert_eq!(listed.files[0].bot.as_deref(), Some("hide"));
    let view = desk_views(&mut runtime)[0].id.clone();
    assert_eq!(listed.files[0].output.id, view);
    let desk = format!("hide:desk/thread/{thread}");
    assert_eq!(
        listed.files[0].output.checkout.as_deref(),
        Some(desk.as_str()),
        "the row opens it where it is, on its thread's desk"
    );

    let node = runtime.node.as_str().to_owned();
    // Pressed in its thread, the row brings that tab in front where it is
    // and marks it seen; no second tab opens.
    runtime.dispatch_json(&explorer_event(
        "desk_view_open",
        json!({"kind": "output", "thread": thread, "device_id": node, "checkout": desk, "id": view}),
    ));
    assert_eq!(desk_views(&mut runtime).len(), 1);
    assert_eq!(
        files(&glance(&mut runtime)),
        [("plan.md".into(), None, true)]
    );
    agent_open(&mut runtime, "r-2", &file).expect("Desk opens it again");
    assert_eq!(
        files(&glance(&mut runtime)),
        [("plan.md".into(), None, false)]
    );
    // A window holding the keyboard with Desk's desk drawn has it in
    // front of the operator, as a Workspace window has its tray's tab.
    runtime.dispatch_json(&explorer_event(
        "window_focus",
        json!({"focused": true, "screen": "desk"}),
    ));
    assert_eq!(
        files(&glance(&mut runtime)),
        [("plan.md".into(), None, true)]
    );
    // Opened again while that window looks at it, it is seen at once.
    agent_open(&mut runtime, "r-3", &file).expect("Desk opens it a third time");
    assert_eq!(
        files(&glance(&mut runtime)),
        [("plan.md".into(), None, true)]
    );
    // With another thread's desk in front, a file the seat opens on its own
    // thread's desk waits to be looked at (operator decision 2026-12-04).
    let elsewhere = runtime.test_new_thread();
    runtime.dispatch_json(&explorer_event(
        "desk_front",
        json!({"bot": "hide", "thread": elsewhere}),
    ));
    let notes = other.join("notes.md");
    std::fs::write(&notes, "notes\n").expect("fixture");
    agent_open(&mut runtime, "r-4", &notes).expect("Desk opens another file");
    assert_eq!(
        files(&glance(&mut runtime)),
        [
            ("notes.md".into(), None, false),
            ("plan.md".into(), None, true)
        ]
    );
}

/// The core reads a file no tab holds yet on a worker (`handle.rs` installs
/// the worker context), so Desk's agent's open is placed from what its host
/// already read, in the same event: each file it opens is the View marked
/// as its own, never the tab in front when the open came.
#[test]
fn every_file_desks_agent_opens_under_the_cores_worker_is_its_own_to_look_at() {
    use std::sync::{Arc, Mutex};
    let (runtime, other, _) = desk_runtime_with_other("glance-worker");
    let first = other.join("first.md");
    let second = other.join("second.md");
    std::fs::write(&first, "first\n").expect("fixture");
    std::fs::write(&second, "second\n").expect("fixture");
    let runtime = Arc::new(Mutex::new(runtime));
    let mut guard = runtime.lock().unwrap();
    guard.install_worker_context(
        Arc::downgrade(&runtime),
        crate::handle::ChangeNotifier::noop(),
    );

    agent_open(&mut guard, "r-1", &first).expect("Desk opens first.md");
    assert_eq!(
        files(&glance(&mut guard)),
        [("first.md".into(), None, false)]
    );
    agent_open(&mut guard, "r-2", &second).expect("Desk opens second.md");
    assert_eq!(
        files(&glance(&mut guard)),
        [
            ("second.md".into(), None, false),
            ("first.md".into(), None, false),
        ]
    );
    let views = desk_views(&mut guard);
    assert_eq!(views.len(), 2);
    assert!(
        views.iter().all(|view| view.opener.is_none()),
        "Desk's agent is no pane to go to, so its tab names no opener"
    );
}

#[test]
fn a_session_read_from_its_record_alone_takes_no_place_in_glance() {
    let (_root, runtime) = fixture(false);
    let mut guard = runtime.lock().unwrap();
    guard.start_test_desk();
    guard.open_session_thread(crate::runtime::session_thread::ThreadOpenPayload {
        pane_id: "gone".into(),
        pane_conversation: false,
    });
    assert!(guard.desk_stored_for_test().glance.is_empty());
}

/// What thread `thread`'s row says its sessions and its bot made: each
/// View's name and whether it was looked at.
fn thread_made(runtime: &mut Runtime, thread: u64) -> Vec<(String, bool)> {
    runtime.compose_desk_jobs();
    runtime.compose_desk_threads();
    let section = runtime.snapshot.desk_threads.as_deref().expect("threads");
    let row = section
        .rows
        .iter()
        .find(|row| row.number == thread)
        .expect("the thread's row");
    row.made
        .outputs
        .iter()
        .map(|one| (one.output.label.clone(), one.output.seen))
        .collect()
}

/// mission-135: a file a thread's bot opens is part of what the thread made,
/// on its row, which every screen's thread head reads, and in its 볼 것 list
/// on the phone; looking at it moves both, and another thread made nothing.
#[test]
fn a_file_a_threads_bot_opens_is_what_the_thread_made_on_its_row_and_its_phone_list() {
    let (mut runtime, other, _) = desk_runtime_with_other("glance-thread-made");
    let file = other.join("plan.md");
    std::fs::write(&file, "plan\n").expect("fixture");
    agent_open(&mut runtime, "r-1", &file).expect("Desk opens a file of a project");
    let thread = runtime.test_thread();
    assert_eq!(
        thread_made(&mut runtime, thread),
        [("plan.md".into(), false)]
    );
    let looks = runtime
        .thread_looks(thread)
        .expect("a thread Hide Bot holds");
    let listed: Vec<(&str, bool)> = looks
        .views
        .iter()
        .map(|view| (view.label.as_str(), view.unseen))
        .collect();
    assert_eq!(listed, [("plan.md", true)]);

    let view = desk_views(&mut runtime)[0].id.clone();
    let node = runtime.node.as_str().to_owned();
    let desk = format!("hide:desk/thread/{thread}");
    runtime.dispatch_json(&explorer_event(
        "desk_view_open",
        json!({"kind": "output", "thread": thread, "device_id": node, "checkout": desk, "id": view}),
    ));
    assert_eq!(
        thread_made(&mut runtime, thread),
        [("plan.md".into(), true)]
    );
    assert!(!runtime.thread_looks(thread).unwrap().views[0].unseen);

    let elsewhere = runtime.test_new_thread();
    assert_eq!(thread_made(&mut runtime, elsewhere), []);
    assert_eq!(runtime.thread_looks(elsewhere).unwrap().views, []);
    assert!(runtime.thread_looks(elsewhere + 100).is_none());
}
