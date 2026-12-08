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

    // A mission Hide no longer holds is no chip.
    runtime.snapshot.missions.items.clear();
    runtime.refresh_desk_jobs();
    assert!(thread_row(&runtime, thread).made.missions.is_empty());
}
