//! What a Hide Bot thread's row says its missions and the sessions it
//! started do now (`DeskThreadRow::child_work`, operator decision
//! 2026-12-10, child-working-9 B): the lines under its reply bar, which
//! move while its bot rests and its sessions or missions work.

use super::super::jobs::tests::{desk, session_row, thread_row};
use super::super::parent::tests::{Bot, CHILD_PANE, ended};
use crate::agent_state::RowMark;
use crate::model::{DeskAskKind, DeskThreadState, SidebarAgentSnapshot};
use crate::runtime::tests::ps::mission;

/// The sessions it started that work are listed newest started first; one
/// at rest is not, nor one that asks only its bot, which its thread has not
/// called the operator about, and the list is gone once every one rests.
#[test]
fn a_thread_lists_its_sessions_at_work_newest_first_and_not_one_asking_only_its_bot() {
    let root = tempfile::tempdir().unwrap();
    let mut runtime = desk(root.path(), &["b0", "b1", "b2", "b3"]);
    runtime.start_test_desk();
    let thread = runtime.test_thread();
    for intent in ["intent-b0", "intent-b1", "intent-b2", "intent-b3"] {
        runtime.desk_thread_spawned(thread, intent);
    }
    // Started one after another, b0 first.
    for (at, spawned) in runtime
        .desk
        .threads
        .line_mut(thread)
        .unwrap()
        .spawned
        .iter_mut()
        .enumerate()
    {
        spawned.at_ms = 10 * (at as u64 + 1);
    }
    runtime.snapshot.navigator.agents = vec![
        session_row("p0", "s-b0", false, true),
        session_row("p1", "s-b1", true, false),
        session_row("p2", "s-b2", false, true),
        session_row("p3", "s-b3", false, false),
    ];
    runtime.refresh_desk_jobs();
    let row = thread_row(&runtime, thread);
    let listed: Vec<(Option<&str>, Option<DeskAskKind>, u64)> = row
        .child_work
        .sessions
        .iter()
        .map(|one| (one.pane_id.as_deref(), one.ask, one.started_at_unix_ms))
        .collect();
    assert_ne!(row.state, DeskThreadState::Asking, "no one called");
    assert_eq!(listed, [(Some("p2"), None, 30), (Some("p0"), None, 10)]);
    assert!(row.child_work.missions.is_empty());

    runtime.snapshot.navigator.agents = ["p0", "p1", "p2", "p3"]
        .iter()
        .map(|pane| session_row(pane, &format!("s-b{}", &pane[1..]), false, false))
        .collect();
    runtime.refresh_desk_jobs();
    assert!(
        thread_row(&runtime, thread).child_work.is_empty(),
        "nothing works or asks"
    );
}

/// A session that conducts a mission is its mission's line, never its own:
/// the open mission is listed at once, before the thread's line records
/// it, and goes once it ends.
#[test]
fn the_threads_own_mission_is_listed_only_while_open() {
    let root = tempfile::tempdir().unwrap();
    let mut runtime = desk(root.path(), &["b0"]);
    runtime.start_test_desk();
    let thread = runtime.test_thread();
    runtime.snapshot.missions.items = vec![mission("m-1", "p0", true, "agent-2")];
    runtime.snapshot.missions.items[0].conductor.thread =
        Some(crate::model::BotThreadRef { thread, bot: None });
    runtime.refresh_desk_jobs();
    let row = thread_row(&runtime, thread);
    assert_eq!(row.child_work.missions, ["m-1"]);
    assert!(row.child_work.sessions.is_empty());

    runtime.snapshot.missions.items[0].status = crate::missions::MissionStatus::Done;
    runtime.refresh_desk_jobs();
    assert!(
        thread_row(&runtime, thread).child_work.missions.is_empty(),
        "an ended mission is no line"
    );
}

/// Of the open missions a thread records, the one that asks the operator
/// comes first, then the newest.
#[test]
fn a_thread_lists_its_asking_mission_before_its_newest() {
    let root = tempfile::tempdir().unwrap();
    let mut runtime = desk(root.path(), &["b0"]);
    runtime.start_test_desk();
    let thread = runtime.test_thread();
    runtime.desk_thread_spawned(thread, "intent-b0");
    runtime.snapshot.navigator.agents = vec![session_row("p0", "s0", false, false)];
    for id in ["m-old", "m-asks", "m-new"] {
        runtime.test_thread_mission(thread, id);
    }
    let mut asks = mission("m-asks", "elsewhere", true, "agent-2");
    asks.asks = vec![crate::runtime::mission_asks::MissionAskView {
        kind: crate::runtime::mission_asks::MissionAskKind::Decision,
        node: None,
        nodes: Vec::new(),
        cause: None,
        line: None,
        human: None,
        since_unix_ms: 10,
    }];
    runtime.snapshot.missions.items = vec![
        mission("m-old", "elsewhere", true, "agent-2"),
        asks,
        mission("m-new", "elsewhere", true, "agent-2"),
    ];
    for view in &mut runtime.snapshot.missions.items {
        view.conductor.thread = Some(crate::model::BotThreadRef { thread, bot: None });
    }
    runtime.refresh_desk_jobs();
    assert_eq!(
        thread_row(&runtime, thread).child_work.missions,
        ["m-asks", "m-new", "m-old"]
    );
}

/// A session's prompt the thread's turn left open: once the thread calls the
/// operator about it, its row's dot is the operator's turn and its sessions
/// line names that session first with what it asks; while it asks only its
/// bot, which a session's ask wakes, it is not listed (operator 2026-12-10:
/// the row's two lines say one thing).
#[test]
fn a_session_waits_on_the_operator_in_its_thread_s_row_only_while_its_thread_calls_them() {
    let asking = |row: &mut SidebarAgentSnapshot| {
        row.set_activity("stopped");
        row.demand = "approval".into();
        row.blocked = true;
        row.state.asking = true;
        row.status_code = crate::model::AgentStatusCode::Approval;
    };
    let root = tempfile::tempdir().unwrap();
    let mut bot = Bot::new(root.path());
    bot.runtime.desk_thread_spawned(1, "intent-fix");
    bot.row(asking);
    bot.runtime.refresh_desk_jobs();
    let row = thread_row(&bot.runtime, 1);
    assert_ne!(row.state, DeskThreadState::Asking, "its bot takes it up");
    assert!(row.child_work.sessions.is_empty(), "{:?}", row.child_work);

    let (tag, _) = bot.sends().pop().expect("the ask woke the bot");
    ended(&mut bot.runtime, 0, tag);
    bot.runtime.refresh_desk_jobs();
    let row = thread_row(&bot.runtime, 1);
    assert_eq!(
        (row.state, row.mark),
        (DeskThreadState::Asking, RowMark::Turn)
    );
    let listed: Vec<(Option<&str>, Option<DeskAskKind>)> = row
        .child_work
        .sessions
        .iter()
        .map(|one| (one.pane_id.as_deref(), one.ask))
        .collect();
    assert_eq!(listed, [(Some(CHILD_PANE), Some(DeskAskKind::Approval))]);
}
