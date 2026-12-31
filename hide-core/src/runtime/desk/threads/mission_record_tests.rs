//! A thread represents only the missions it conducts. A chip records
//! earlier work without keeping a call, seat or permission after takeover.
use super::super::jobs::tests::{desk, session_row, thread_row};
use crate::runtime::tests::ps::mission;

fn conducting(runtime: &mut crate::runtime::Runtime, thread: u64) {
    for view in &mut runtime.snapshot.missions.items {
        view.conductor.thread = Some(crate::model::BotThreadRef { thread, bot: None });
        let mut m = crate::missions::tests::planned_mission();
        m.id = view.id.clone();
        m.conductor.actor = crate::delivery::Actor::desk_thread(thread, crate::node::TEST_NODE);
        m.status = view.status;
        runtime.missions.book.missions.push(m);
    }
}

#[test]
fn a_thread_keeps_the_mission_its_session_led_after_another_session_takes_it_over() {
    let root = tempfile::tempdir().unwrap();
    let mut runtime = desk(root.path(), &["b0"]);
    runtime.start_test_desk();
    let thread = runtime.test_thread();
    runtime.desk_thread_spawned(thread, "intent-b0");
    runtime.snapshot.navigator.agents = vec![session_row("p0", "s0", false, true)];
    runtime.snapshot.missions.items = vec![mission("m-1", "p0", true, "agent-2")];
    conducting(&mut runtime, thread);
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
    runtime.missions.book.missions.clear();
    runtime.snapshot.missions.items = vec![asking("m-1", "elsewhere", 100)];
    runtime.refresh_desk_mission_calls();
    assert!(runtime.desk_thread_called_missions().is_empty());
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
    conducting(&mut runtime, thread);
    // Its bot tells of the question in words Hide AI reads as one too, which
    // is no third thing to answer (verify round 1, O1).
    let line = runtime.desk.threads.line_mut(thread).unwrap();
    line.last_reply = Some(900);
    line.verdict = Some(crate::desk::thread_store::ThreadVerdict {
        reply: 900,
        line: "m-old?".into(),
        question: true,
        end: None,
        ids: Vec::new(),
    });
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
    let over = &runtime.snapshot.desk_threads.as_deref().unwrap().bots[0].checks;
    let missions: Vec<_> = over
        .iter()
        .map(|check| match &check.what {
            crate::model::DeskCheckKind::Mission { mission, line, .. } => {
                (mission.as_str(), line.as_deref(), check.folds)
            }
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(
        missions,
        [
            ("m-old", Some("m-old?"), false),
            ("m-new", Some("m-new?"), false)
        ],
        "each stands over the main box, to be answered on it"
    );
    let called = runtime.desk_thread_called_missions();
    assert!(
        called.contains("m-old") && called.contains("m-new"),
        "both call as the thread: {called:?}"
    );
}

/// Verify round 1, O1: the reply of the turn a mission asked in is no
/// question of its own, also once the mission's is answered, and a reply of
/// a later turn is.
#[test]
fn a_reply_beside_its_missions_question_never_stands_as_one_itself() {
    let root = tempfile::tempdir().unwrap();
    let mut runtime = desk(root.path(), &["b0"]);
    runtime.start_test_desk();
    let thread = runtime.test_thread();
    runtime.test_thread_mission(thread, "m-1");
    runtime.snapshot.missions.items = vec![asking("m-1", "elsewhere", 10)];
    conducting(&mut runtime, thread);
    let read = |runtime: &mut crate::runtime::Runtime, reply: u64, began_ms: u64| {
        runtime.desk_label_carded(thread, reply, false, began_ms);
        // Answered before Hide AI has read the reply.
        runtime.snapshot.missions.items.clear();
        runtime.desk.threads.line_mut(thread).unwrap().last_reply = Some(reply);
        runtime.desk_thread_labels(vec![crate::labels::worker::ThreadLabel {
            number: thread,
            title: None,
            working_line: None,
            reply: Some((reply, crate::labels::analysis::LabelEnd::Question)),
            line: Some("Which one?".into()),
            relayed: Vec::new(),
            ..Default::default()
        }]);
        let line = runtime.desk.threads.line(thread).unwrap();
        line.verdict.as_ref().unwrap().question
    };
    assert!(!read(&mut runtime, 900, 5));
    assert!(read(&mut runtime, 901, 20), "a turn no mission asked in");
}

/// mission-147 (operator decision 2026-12-11): while a mission its line
/// records plans or runs, the thread stands at work (작업 중) whatever its
/// Conductor's own turn does, its mark held still, and its row wears the
/// mission's chip; once the mission closes the thread is a line to read
/// (읽을 것) wearing the finished mission's chip, until a window shows the
/// thread and its end card.
#[test]
fn a_thread_works_while_its_mission_runs_and_is_to_read_once_it_closes() {
    use crate::agent_state::RowMark;
    use crate::missions::MissionStatus;
    use crate::model::DeskThreadState;
    let root = tempfile::tempdir().unwrap();
    let mut runtime = desk(root.path(), &["b0"]);
    runtime.start_test_desk();
    let thread = runtime.test_thread();
    runtime.test_thread_mission(thread, "m-1");
    runtime.snapshot.missions.items = vec![mission("m-1", "elsewhere", true, "agent-2")];
    conducting(&mut runtime, thread);
    runtime.refresh_desk_jobs();
    runtime.compose_desk_threads();
    let row = thread_row(&runtime, thread);
    assert_eq!(row.state, DeskThreadState::Working, "the mission works");
    assert_eq!(
        row.mark,
        RowMark::Waiting,
        "held still: only the mission works"
    );
    assert_eq!(row.row_missions, ["m-1"]);
    let section = runtime.snapshot.desk_threads.clone().unwrap();
    assert_eq!(section.active, [thread], "작업 중");
    assert!(section.reads.is_empty());

    runtime.snapshot.missions.items[0].status = MissionStatus::Done;
    runtime.missions.book.missions[0].status = MissionStatus::Done;
    runtime.snapshot.missions.items[0].closed_at_unix_ms = Some(4_000_000_000_000);
    runtime.desk_note_mission_ended("m-1");
    runtime.refresh_desk_jobs();
    let row = thread_row(&runtime, thread);
    assert_eq!(row.state, DeskThreadState::Done);
    assert_eq!(
        row.ended_at_unix_ms,
        Some(4_000_000_000_000),
        "its line to read stands by when the mission closed"
    );
    assert!(row.unread, "its end is the thread's to read");
    assert_eq!(row.mark, RowMark::Done, "a finished mission reads green");
    assert_eq!(row.row_missions, ["m-1"], "it still wears the chip");
    let section = runtime.snapshot.desk_threads.clone().unwrap();
    assert_eq!(section.reads, [thread], "읽을 것");
    assert!(section.active.is_empty());

    // A window shows the thread, its end card with it.
    assert!(runtime.desk_read_through_newest([thread]));
    runtime.compose_desk_threads();
    let row = thread_row(&runtime, thread);
    assert!(!row.unread);
    assert_eq!(row.mark, RowMark::Quiet);
    assert!(row.row_missions.is_empty());
    assert!(
        runtime
            .snapshot
            .desk_threads
            .as_deref()
            .unwrap()
            .reads
            .is_empty()
    );
}

/// mission-147: a cancelled mission's end is read as a stop, the plain dot,
/// and with Hide Bot off a mission's end makes no thread a line to read, the
/// mission being the operator's own row then (D-35).
#[test]
fn a_cancelled_mission_reads_as_a_stop_and_none_is_noted_with_hide_bot_off() {
    use crate::agent_state::RowMark;
    use crate::missions::MissionStatus;
    let root = tempfile::tempdir().unwrap();
    let mut runtime = desk(root.path(), &["b0"]);
    runtime.start_test_desk();
    let thread = runtime.test_thread();
    runtime.test_thread_mission(thread, "m-1");
    runtime.snapshot.missions.items = vec![mission("m-1", "elsewhere", true, "agent-2")];
    conducting(&mut runtime, thread);
    runtime.snapshot.missions.items[0].status = MissionStatus::Cancelled;
    runtime.missions.book.missions[0].status = MissionStatus::Cancelled;

    runtime.test_desk_stored().settings.enabled = false;
    runtime.desk_note_mission_ended("m-1");
    assert!(
        runtime
            .desk
            .threads
            .line(thread)
            .unwrap()
            .ended_missions
            .is_empty(),
        "Hide Bot is off"
    );

    runtime.test_desk_stored().settings.enabled = true;
    runtime.desk_note_mission_ended("m-1");
    runtime.compose_desk_threads();
    let row = thread_row(&runtime, thread);
    assert!(row.unread);
    assert_eq!(row.mark, RowMark::Unread, "a cancel is a stop's plain dot");
}

/// mission-147, review round 1 S3: the thread's own agent stopped (its
/// queue paused, or its process ended under it) leaves the mission it
/// records running, so the thread stays at work in 작업 중, its row standing
/// for the mission.
#[test]
fn a_stopped_thread_stays_at_work_while_its_mission_runs() {
    use crate::model::DeskThreadState;
    let root = tempfile::tempdir().unwrap();
    let mut runtime = desk(root.path(), &["b0"]);
    runtime.start_test_desk();
    let thread = runtime.test_thread();
    runtime.test_thread_mission(thread, "m-1");
    runtime.snapshot.missions.items = vec![mission("m-1", "elsewhere", true, "agent-2")];
    conducting(&mut runtime, thread);
    runtime.desk.threads.line_mut(thread).unwrap().paused = true;
    runtime.refresh_desk_jobs();
    runtime.compose_desk_threads();
    assert_eq!(thread_row(&runtime, thread).state, DeskThreadState::Working);
    assert_eq!(
        runtime.snapshot.desk_threads.as_deref().unwrap().active,
        [thread]
    );
    runtime.snapshot.missions.items[0].status = crate::missions::MissionStatus::Done;
    runtime.missions.book.missions[0].status = crate::missions::MissionStatus::Done;
    runtime.refresh_desk_jobs();
    runtime.compose_desk_threads();
    assert_eq!(
        thread_row(&runtime, thread).state,
        DeskThreadState::Stopped,
        "its own stop shows once the mission closed"
    );
}
