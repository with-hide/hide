//! A Hide Bot thread keeps the missions its sessions conduct
//! (with-hide/hide#3802): once a session it started leads a mission, the
//! thread's line records it, so the thread's head chip, its question card
//! and its completion card stay the thread's when another session takes
//! the mission over or the Conductor's pane closes.

use super::super::jobs::tests::{desk, session_row, thread_row};
use crate::runtime::tests::ps::mission;

#[test]
fn a_thread_keeps_the_mission_its_session_led_after_another_session_takes_it_over() {
    let root = tempfile::tempdir().unwrap();
    let mut runtime = desk(root.path(), &["b0"]);
    runtime.start_test_desk();
    let thread = runtime.test_thread();
    runtime.desk_thread_spawned(thread, "intent-b0");
    runtime.snapshot.navigator.agents = vec![session_row("p0", "s0", false, true)];
    runtime.snapshot.missions.items = vec![mission("m-1", "p0", true, "agent-2")];
    runtime.refresh_desk_jobs();
    assert_eq!(thread_row(&runtime, thread).made.missions, ["m-1"]);
    assert_eq!(
        runtime
            .desk
            .threads
            .line(thread)
            .map(|line| line.missions.clone()),
        Some(vec!["m-1".to_owned()]),
        "the line records it, so the index written keeps it"
    );

    // Another session takes the mission over: no card of the thread's
    // sessions names it any more.
    runtime.snapshot.missions.items = vec![mission("m-1", "elsewhere", true, "agent-2")];
    runtime.refresh_desk_jobs();
    assert_eq!(
        thread_row(&runtime, thread).made.missions,
        ["m-1"],
        "the thread still names the mission it started"
    );
    assert_eq!(
        thread_row(&runtime, thread).missions,
        ["m-1"],
        "its row lists what its line records"
    );

    // A mission Hide no longer holds is no chip.
    runtime.snapshot.missions.items.clear();
    runtime.refresh_desk_jobs();
    assert!(thread_row(&runtime, thread).made.missions.is_empty());
}

/// A mission asking, by when it asked first.
fn asking(id: &str, conductor: &str, since: u64) -> crate::runtime::missions::MissionView {
    use crate::runtime::mission_asks::{MissionAskKind, MissionAskView};
    let mut view = mission(id, conductor, true, "agent-2");
    view.asks = vec![MissionAskView {
        kind: MissionAskKind::Decision,
        node: None,
        nodes: Vec::new(),
        cause: None,
        line: None,
        human: None,
        since_unix_ms: since,
    }];
    view.decision = Some(format!("{id}?"));
    view
}

/// Review round 1, R1: of two missions a thread records that ask, the one
/// that asked first is the choice its row, its 내 차례 line and its card read,
/// whatever the row's chips keep, and while the thread calls neither
/// mission stands as its own line.
#[test]
fn a_thread_whose_two_missions_ask_names_the_first_asked_and_calls_for_both() {
    let root = tempfile::tempdir().unwrap();
    let mut runtime = desk(root.path(), &["b0"]);
    runtime.start_test_desk();
    let thread = runtime.test_thread();
    runtime.desk_thread_spawned(thread, "intent-b0");
    runtime.snapshot.navigator.agents = vec![session_row("p0", "s0", false, true)];
    runtime.test_thread_mission(thread, "m-new");
    runtime.test_thread_mission(thread, "m-old");
    runtime.snapshot.missions.items = vec![
        asking("m-new", "elsewhere", 20),
        asking("m-old", "elsewhere", 10),
    ];
    runtime.refresh_desk_mission_calls();
    runtime.refresh_desk_jobs();
    runtime.compose_desk_threads();
    let row = thread_row(&runtime, thread);
    assert_eq!(
        row.asking_missions,
        ["m-old", "m-new"],
        "the one that asked first first"
    );
    let ask = runtime
        .snapshot
        .desk_threads
        .as_deref()
        .and_then(|section| section.asks.iter().find(|ask| ask.thread == thread))
        .map(|ask| ask.ask.clone());
    assert!(
        matches!(ask, Some(crate::model::DeskThreadAskKind::Mission { ref mission, .. }) if mission == "m-old"),
        "its line names the first asked: {ask:?}"
    );
    let called = runtime.desk_thread_called_missions();
    assert!(
        called.contains("m-old") && called.contains("m-new"),
        "both call as the thread: {called:?}"
    );
}
