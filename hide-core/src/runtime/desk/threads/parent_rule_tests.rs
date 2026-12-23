//! A Hide Bot thread's dot and its Needs You line, read as a session whose
//! parent is its bot (final.html 9, rows 1 to 8): the bot at work breathes,
//! the bot at rest while a session it started works stands still, nothing at
//! work is the faint ring, and a question leaves Needs You once read.

use serde_json::json;

use super::super::jobs::tests::{desk, session_row, thread_row};
use super::super::parent::tests::{Bot, ended};
use super::super::seat::{SeatReport, TurnOutcome};
use super::super::tests::{event, opened, send, sent};
use super::super::thread_call::tests::{call, started};
use crate::agent_state::RowMark;
use crate::desk::AdapterId;
use crate::model::{AgentSleepSnapshot, DeskThreadAskKind, DeskThreadState};
use crate::runtime::Runtime;
use crate::workspace_control::desk_caller_id;

/// What thread `thread`'s row draws: its state and its mark.
fn dot(runtime: &Runtime, thread: u64) -> (DeskThreadState, RowMark) {
    let row = thread_row(runtime, thread);
    (row.state, row.mark)
}

/// The threads Needs You lists.
fn needs_you(runtime: &Runtime) -> Vec<u64> {
    runtime
        .snapshot
        .desk_threads
        .as_deref()
        .map(|section| section.asks.iter().map(|ask| ask.thread).collect())
        .unwrap_or_default()
}

/// A Desk whose thread started session `b0` in pane `p0`, its row `row`.
fn with_session(root: &std::path::Path, row: crate::model::SidebarAgentSnapshot) -> (Runtime, u64) {
    let mut runtime = desk(root, &["b0"]);
    runtime.start_test_desk();
    let thread = runtime.test_thread();
    runtime.desk_thread_spawned(thread, "intent-b0");
    runtime.snapshot.navigator.agents = vec![row];
    runtime.refresh_desk_jobs();
    (runtime, thread)
}

/// Row 1: a post sent waits while its seat opens the agent, and while every
/// seat is taken, in its place in the line: the still dot, no one called.
#[test]
fn row_1_a_sent_post_waits_while_its_seat_opens_and_in_the_seat_line() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, received) = started(root.path());
    runtime.test_desk_stored().settings.threads_cap = Some(1);
    call(&mut runtime, json!({"send": {"text": "먼저"}})).unwrap();
    sent(&received);
    let first = runtime.test_thread();
    assert_eq!(
        dot(&runtime, first),
        (DeskThreadState::Waiting, RowMark::Waiting)
    );

    opened(&mut runtime, AdapterId::CLAUDE);
    call(&mut runtime, json!({"send": {"text": "다음"}})).unwrap();
    let second = runtime.test_thread();
    assert_ne!(first, second);
    let row = thread_row(&runtime, second);
    assert_eq!(
        (row.state, row.mark, row.wait),
        (DeskThreadState::Waiting, RowMark::Waiting, Some(1))
    );
    assert!(needs_you(&runtime).is_empty());
}

/// Row 2: the bot thinking and writing its answer breathes.
#[test]
fn row_2_its_bot_at_work_breathes() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, received) = started(root.path());
    call(&mut runtime, json!({"send": {"text": "먼저"}})).unwrap();
    sent(&received);
    opened(&mut runtime, AdapterId::CLAUDE);
    let thread = runtime.test_thread();
    assert_eq!(
        dot(&runtime, thread),
        (DeskThreadState::Thinking, RowMark::Going)
    );
}

/// Row 3: the bot ended its answer and a session it started works, on its
/// own turn or, that turn over, on the children it runs: the still dot of a
/// parent waiting on its child, not the breathing one.
#[test]
fn row_3_a_session_at_work_under_its_bot_at_rest_stands_still() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, thread) = with_session(root.path(), session_row("p0", "s-b0", false, true));
    assert_eq!(
        dot(&runtime, thread),
        (DeskThreadState::Working, RowMark::Waiting)
    );

    let mut resting = session_row("p0", "s-b0", false, false);
    resting.children_moving = true;
    runtime.snapshot.navigator.agents = vec![resting];
    runtime.refresh_desk_jobs();
    assert_eq!(
        dot(&runtime, thread),
        (DeskThreadState::Working, RowMark::Waiting)
    );
    assert!(needs_you(&runtime).is_empty());
}

/// The thread items of the notice list as a window gets it, after Desk
/// publishes its sections: a reply to read and a thread at work.
fn thread_kinds(runtime: &mut Runtime) -> Vec<crate::agent_state::notice_table::NoticeKind> {
    use crate::agent_state::notice_table::NoticeKind;
    runtime.compose_desk_sections();
    runtime.snapshot_delta_payload(0);
    crate::agent_state::notices::Memo::default()
        .compose(&runtime.snapshot)
        .items
        .iter()
        .map(|item| item.kind)
        .filter(|kind| {
            matches!(
                kind,
                NoticeKind::BotThreadUnreadReply | NoticeKind::BotThreadWorking
            )
        })
        .collect()
}

/// Hide Bot on, the bot's turn under way in the thread's seat, as tag 1,
/// says a word and ends as `outcome` says while the session it started works.
fn turn_ends(outcome: TurnOutcome) -> (tempfile::TempDir, Runtime, u64) {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, thread) = with_session(root.path(), session_row("p0", "s-b0", false, true));
    runtime.test_desk_stored().settings.enabled = true;
    runtime.test_turn_start();
    assert!(runtime.test_seat_report(SeatReport::Text {
        tag: 1,
        text: "세션을 띄웠어요".into(),
    }));
    if matches!(outcome, TurnOutcome::Cancelled) {
        call(&mut runtime, json!({"stop": {"thread": thread}})).unwrap();
    }
    runtime.test_seat_report(SeatReport::TurnEnded { tag: 1, outcome });
    (root, runtime, thread)
}

/// Row 3 with its reply not read (with-hide/hide#3821): the bot's turn ends
/// while the session it started works, its reply not read. A reply it
/// finished stands green over that work, as a session's finished turn stands
/// over its children, and the thread is a line to read rather than one at
/// work, as the bot's tile says; read, it waits on its session again. A reply
/// the operator stopped (■) is no finished turn: it waits on the session, as
/// a session's stop does.
#[test]
fn row_3_a_finished_reply_not_read_stands_over_its_session_at_work_until_read() {
    use crate::agent_state::notice_table::NoticeKind;
    let (_root, mut runtime, thread) = turn_ends(TurnOutcome::Done);
    let row = thread_row(&runtime, thread);
    assert_eq!(
        (row.state, row.mark, row.unread),
        (DeskThreadState::Working, RowMark::Done, true)
    );
    assert_eq!(
        thread_kinds(&mut runtime),
        vec![NoticeKind::BotThreadUnreadReply]
    );
    assert!(event(
        &mut runtime,
        "desk_thread_seen",
        json!({"thread": thread})
    ));
    assert_eq!(
        dot(&runtime, thread),
        (DeskThreadState::Working, RowMark::Waiting)
    );
    assert_eq!(
        thread_kinds(&mut runtime),
        vec![NoticeKind::BotThreadWorking]
    );
    assert!(needs_you(&runtime).is_empty());

    let (_root, mut runtime, thread) = turn_ends(TurnOutcome::Cancelled);
    let row = thread_row(&runtime, thread);
    assert_eq!(
        (row.state, row.mark, row.unread),
        (DeskThreadState::Working, RowMark::Waiting, true)
    );
    assert_eq!(
        thread_kinds(&mut runtime),
        vec![NoticeKind::BotThreadWorking]
    );
}

/// A thread whose session works is the one item at work that stands in the
/// 태스크 list's and the phone's 작업 중 for it (operator decision
/// 2026-12-11); Hide Bot switched off gives the session back to the operator,
/// on its own row, so the thread stands there no more.
#[test]
fn a_thread_at_work_stands_for_its_sessions_only_while_hide_bot_is_on() {
    use crate::agent_state::notice_table::NoticeKind;
    let (_root, mut runtime, _thread) = turn_ends(TurnOutcome::Cancelled);
    assert_eq!(
        thread_kinds(&mut runtime),
        vec![NoticeKind::BotThreadWorking]
    );
    assert!(event(
        &mut runtime,
        "desk_settings_set",
        json!({"enabled": false})
    ));
    assert_eq!(thread_kinds(&mut runtime), Vec::<NoticeKind>::new());
}

/// Row 4: a session that asks its bot wakes the bot, which takes it up;
/// the operator is not called.
#[test]
fn row_4_a_session_asking_its_bot_wakes_the_bot_and_calls_no_one() {
    let root = tempfile::tempdir().unwrap();
    let mut bot = Bot::new(root.path());
    bot.letter("request", "merge now?");
    assert_eq!(bot.sends().len(), 1, "the letter woke the bot");
    assert_eq!(
        dot(&bot.runtime, 1),
        (DeskThreadState::Thinking, RowMark::Going)
    );
    assert!(bot.asks().is_empty());
}

/// Row 5: the work done and its result left, the thread rests unread with a
/// session's finished turn to read as its one mark, and a result is not a
/// question, so no one is called.
#[test]
fn row_5_a_result_left_rests_unread() {
    let root = tempfile::tempdir().unwrap();
    let mut runtime = desk(root.path(), &[]);
    runtime.start_test_desk();
    let thread = runtime.test_thread();
    runtime.test_thread_reply(thread, 1);
    let row = thread_row(&runtime, thread);
    assert_eq!(
        (row.state, row.mark, row.unread),
        (DeskThreadState::Done, RowMark::Done, true)
    );
    assert!(needs_you(&runtime).is_empty());
}

/// Row 6: the bot asks the operator; read, the question leaves Needs You
/// and stays the thread's, its mark drawn hollow, as a session's question
/// does; answered, it is gone and the answer goes as row 1's post does.
#[test]
fn row_6_a_question_read_leaves_needs_you_and_its_answer_ends_it() {
    let root = tempfile::tempdir().unwrap();
    let mut bot = Bot::new(root.path());
    assert!(send(
        &mut bot.runtime,
        Some(1),
        json!({"text": "merge when green"})
    ));
    let (tag, _) = bot.sends().pop().expect("the turn went");
    let node = bot.runtime.node.as_str().to_owned();
    bot.runtime
        .desk_thread_ask_command(
            &node,
            &desk_caller_id(bot.grant),
            "Merge the fix?",
            &["Merge".to_owned()],
            None,
        )
        .unwrap();
    ended(&mut bot.runtime, 0, tag);
    let question = DeskThreadAskKind::Bot {
        line: "Merge the fix?".into(),
    };
    let read = |bot: &Bot| {
        let row = thread_row(&bot.runtime, 1);
        (
            row.state,
            row.mark,
            row.mark_read,
            bot.asks(),
            bot.resting(),
        )
    };
    assert_eq!(
        read(&bot),
        (
            DeskThreadState::Asking,
            RowMark::Turn,
            false,
            vec![question.clone()],
            vec![]
        )
    );

    assert!(event(
        &mut bot.runtime,
        "desk_thread_seen",
        json!({"thread": 1})
    ));
    assert_eq!(
        read(&bot),
        (
            DeskThreadState::Asking,
            RowMark::Turn,
            true,
            vec![],
            vec![question]
        )
    );

    assert!(send(&mut bot.runtime, Some(1), json!({"text": "Merge"})));
    assert_eq!(bot.sends().len(), 1, "the answer went to the bot");
    // Its seat is open, so the bot takes the answer at once.
    assert_eq!(
        read(&bot),
        (
            DeskThreadState::Thinking,
            RowMark::Going,
            false,
            vec![],
            vec![]
        )
    );
}

/// Row 7: a session merely open works nothing: the thread rests on the
/// faint ring. A session that holds its place without a row to read (a
/// device's while the device is not connected) keeps its thread, and still
/// works nothing the thread can see.
#[test]
fn row_7_a_session_merely_open_rests_its_thread() {
    let root = tempfile::tempdir().unwrap();
    let (runtime, thread) = with_session(root.path(), session_row("p0", "s-b0", false, false));
    assert_eq!(
        dot(&runtime, thread),
        (DeskThreadState::Done, RowMark::Quiet)
    );

    let line = runtime.desk.threads.line(thread).expect("its line");
    let held = super::Facts {
        spawned_open: true,
        ..super::Facts::default()
    };
    assert!(super::has_work(line, &held), "its place keeps the thread");
    assert_eq!(super::desk_thread_state(line, &held), DeskThreadState::Done);
}

/// with-hide/hide#3838, a pane parent's handoff's rule: a session the thread
/// started that is not its work (one it handed off, a Conductor, the
/// operator's own root from the start) asks on its own row; the thread rests
/// and shows no question for it, so its dot never asks what it cannot show.
#[test]
fn a_session_it_does_not_keep_asks_on_its_own_row_and_its_thread_rests() {
    let root = tempfile::tempdir().unwrap();
    let (runtime, thread) = with_session(root.path(), session_row("p0", "s-b0", true, false));
    assert_eq!(
        dot(&runtime, thread),
        (DeskThreadState::Done, RowMark::Quiet)
    );
    assert!(needs_you(&runtime).is_empty());
    let read = crate::model::DeskThreadRead {
        thread: Some(thread),
        ..Default::default()
    };
    let page = runtime
        .desk_thread_page(&read, crate::model::DESK_THREAD_PAGE_BYTES)
        .expect("its page");
    assert_eq!(page.question, None);
}

/// Row 8: a long rest leaves the thread as it was: its session asleep and
/// its bot's process let go, it rests and nothing reads it as stopped.
#[test]
fn row_8_a_long_rest_leaves_the_thread_resting() {
    let root = tempfile::tempdir().unwrap();
    let mut asleep = session_row("p0", "s-b0", false, false);
    asleep.sleep = Some(AgentSleepSnapshot {
        state: crate::model::SleepState::Sleeping,
        reason: None,
        since_unix_ms: 1,
        progress: None,
        cause: None,
        wait: None,
    });
    let (mut runtime, thread) = with_session(root.path(), asleep);
    assert_eq!(
        dot(&runtime, thread),
        (DeskThreadState::Done, RowMark::Quiet)
    );

    runtime.close_test_desk();
    runtime.compose_desk_threads();
    assert_eq!(
        dot(&runtime, thread),
        (DeskThreadState::Done, RowMark::Quiet)
    );
}

/// final.html 3: a turn the operator interrupted ends the bot's turn, not
/// the thread: it rests on the faint ring and is never read as stopped,
/// which only its process ending under it, a sign-in or a failure is.
#[test]
fn an_interrupted_turn_rests_its_thread_and_never_stops_it() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, received) = started(root.path());
    call(&mut runtime, json!({"send": {"text": "먼저"}})).unwrap();
    let tag = sent(&received).tag;
    opened(&mut runtime, AdapterId::CLAUDE);
    runtime.test_seat_report(SeatReport::TurnEnded {
        tag,
        outcome: TurnOutcome::Cancelled,
    });
    let thread = runtime.test_thread();
    assert_eq!(
        dot(&runtime, thread),
        (DeskThreadState::Done, RowMark::Quiet)
    );
}
