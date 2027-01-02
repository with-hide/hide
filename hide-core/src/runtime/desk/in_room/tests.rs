//! What the operator reads and the bots are told when a bot is called with
//! `@` from a room (ADR 0071, Called from the room).

use std::path::Path;
use std::sync::mpsc::Receiver;

use serde_json::{Value, json};

use super::super::Report;
use super::super::seat::{SeatOrder, SeatReport, Send, TurnOutcome};
use super::super::talk::tests::{bots, caller_in, said};
use super::super::tests::{opened_in, sent};
use super::super::thread_call::tests::call;
use super::super::worker::Order;
use crate::desk::AdapterId;
use crate::desk::thread_store::in_room::MAX_ROOM_ANSWERS;
use crate::model::{DESK_QUEUED_MAX, DeskItem, DeskThreadInRoom, DeskThreadRow};
use crate::runtime::Runtime;

const ROOM: u64 = hide_kit::layout::DESK_CONVERSATION_BASE;

/// The operator's `@마케팅` in Hide's room: the thread it leads, its turn and
/// its seat.
fn called(runtime: &mut Runtime, received: &Receiver<Order>, text: &str) -> (u64, Send, usize) {
    let post = json!({"send": {"bot": "hide", "text": text, "intent": text, "to": ["b1"]}});
    let thread = call(runtime, post).unwrap()["thread"].as_u64().unwrap();
    let turn = sent(received);
    assert_eq!(turn.thread, thread);
    let seat = runtime.desk.seats.of(thread).unwrap();
    opened_in(runtime, seat, AdapterId::CLAUDE);
    (thread, turn, seat)
}

fn say(runtime: &mut Runtime, received: &Receiver<Order>, thread: Option<u64>, text: &str) -> Send {
    let send = match thread {
        Some(thread) => json!({"thread": thread, "text": text}),
        None => json!({"text": text, "source": "conversation"}),
    };
    call(runtime, json!({ "send": send })).unwrap();
    sent(received)
}

/// Seat `seat`'s agent begins turn `tag` by itself, as its work reports.
fn wakes(runtime: &mut Runtime, seat: usize, tag: u64) {
    let grant = runtime.desk.seats.get(seat).unwrap().grant.unwrap();
    runtime.desk_report(Report::Seat(
        seat,
        SeatReport::OwnTurn {
            grant,
            tag,
            adapter: AdapterId::CLAUDE,
            line: 1,
        },
    ));
}

/// The operator presses ■ on turn `tag` of thread `thread`, and it ends.
fn stopped(runtime: &mut Runtime, thread: u64, tag: u64) {
    let seat = runtime.desk.seats.of(thread).unwrap();
    runtime.desk_stop(thread, true);
    runtime.desk_report(Report::Seat(
        seat,
        SeatReport::TurnEnded {
            tag,
            outcome: TurnOutcome::Cancelled,
        },
    ));
}

/// `text` of every answer a called bot left in the room, with its bot and
/// the thread it came from.
fn answers(runtime: &Runtime) -> Vec<(String, u64, String)> {
    runtime
        .desk
        .threads
        .body(ROOM)
        .into_iter()
        .flat_map(|body| &body.conversation.items)
        .filter(|item| item.called_answer())
        .map(|item| match item {
            DeskItem::Reply {
                bot: Some(bot),
                text,
                told_threads,
                ..
            } => (bot.clone(), told_threads[0], text.clone()),
            _ => unreachable!("a called bot's answer is a reply"),
        })
        .collect()
}

fn row(runtime: &mut Runtime, thread: u64) -> DeskThreadRow {
    runtime.compose_desk();
    let section = runtime.snapshot.desk_threads.clone().unwrap();
    let mut rows = section.rows.iter().chain(&section.live_rows);
    rows.find(|row| row.number == thread).unwrap().clone()
}

/// No turn was ordered: nobody was woken.
fn nobody_goes(received: &Receiver<Order>) {
    let went: Vec<u64> = received
        .try_iter()
        .filter_map(|order| match order {
            Order::Seat(_, SeatOrder::Send(send)) => Some(send.thread),
            _ => None,
        })
        .collect();
    assert_eq!(went, [0; 0]);
}

/// D2, D3, D7, D8: the answer stands at the end of the room under the called
/// bot's name, wakes no one, and the room's bot reads it with the operator's
/// next message, once, and never as a change of the thread as well.
#[test]
fn a_called_bot_s_answer_stands_in_the_room_and_its_bot_reads_it_with_the_next_message() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, received) = bots(root.path());
    let first = say(&mut runtime, &received, None, "안녕");
    let room = runtime.desk.seats.of(ROOM).unwrap();
    opened_in(&mut runtime, room, AdapterId::CLAUDE);
    said(&mut runtime, room, first.tag, "안녕하세요.");

    let (thread, turn, seat) = called(&mut runtime, &received, "@마케팅 초안 두 가지 써 줘");
    assert_eq!(
        row(&mut runtime, thread).in_room,
        Some(DeskThreadInRoom::default()),
        "called, with no answer yet"
    );
    said(
        &mut runtime,
        seat,
        turn.tag,
        "① 두 배 빨라요. ② 봇끼리 일해요.",
    );
    assert_eq!(
        answers(&runtime),
        [(
            "b1".into(),
            thread,
            "① 두 배 빨라요. ② 봇끼리 일해요.".into()
        )]
    );
    let items = runtime.test_thread_items(ROOM).unwrap();
    assert!(items.last().unwrap().called_answer(), "it came last");
    let shown = row(&mut runtime, thread).in_room.unwrap();
    let item = items.last().unwrap().id();
    assert_eq!(shown.answers.last().unwrap().item, item);
    assert!(shown.current);
    // At rest it is settled, with no second copy, no letter and no turn.
    assert!(runtime.tick_desk_results(u64::MAX));
    assert!(!runtime.tick_desk_results(u64::MAX));
    assert_eq!(answers(&runtime).len(), 1);
    nobody_goes(&received);

    let next = say(&mut runtime, &received, None, "첫 번째로 가자");
    assert_eq!(next.thread, ROOM);
    assert!(next.text.ends_with("첫 번째로 가자"), "{}", next.text);
    assert_eq!(next.text.matches("① 두 배 빨라요.").count(), 1);
    assert!(next.text.contains("마케팅 answered in thread #1"));
    assert!(!next.text.contains("Thread changes"), "{}", next.text);
    assert!(!next.text.contains("[Result #"), "{}", next.text);
    said(&mut runtime, room, next.tag, "①로 할게요.");
    let items = runtime.test_thread_items(ROOM).unwrap();
    assert!(
        matches!(items.last(), Some(DeskItem::Reply { told_threads, .. }) if told_threads.is_empty()),
        "what it read heads no reply of its own"
    );
    let after = say(&mut runtime, &received, None, "고마워");
    assert!(!after.text.contains("① 두 배"), "{}", after.text);

    // The next bot called knows the whole talk, the answer among it.
    let (_, other, _) = {
        said(&mut runtime, room, after.tag, "네.");
        let post = json!({"send": {"bot": "hide", "text": "@개발 첫 번째로 배포해 줘",
            "intent": "deploy", "to": ["b2"]}});
        call(&mut runtime, post).unwrap();
        let turn = sent(&received);
        (turn.thread, turn, ())
    };
    let handed = other.carried.expect("the talk before it");
    assert!(handed.contains("b1: ① 두 배 빨라요."), "{handed}");
    assert!(handed.contains("①로 할게요."), "{handed}");
}

/// D4: an answer comes at once while its work goes on, the finished result
/// comes after it, and what the operator said in the thread stays there.
#[test]
fn the_first_answer_and_the_finished_result_come_and_the_thread_s_own_talk_stays() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, received) = bots(root.path());
    let (thread, turn, seat) = called(&mut runtime, &received, "@마케팅 로그인 버그 고쳐 줘");
    // Another message waits in the thread already as the first answer comes.
    call(
        &mut runtime,
        json!({"send": {"thread": thread, "text": "급한 거 아니야"}}),
    )
    .unwrap();
    said(&mut runtime, seat, turn.tag, "원인을 찾아 고칠게요.");
    let texts = |runtime: &Runtime| -> Vec<String> {
        answers(runtime)
            .into_iter()
            .map(|(.., text)| text)
            .collect()
    };
    assert_eq!(texts(&runtime), ["원인을 찾아 고칠게요."]);
    let typed = sent(&received);
    said(&mut runtime, seat, typed.tag, "천천히 볼게요.");
    assert_eq!(texts(&runtime).len(), 1, "said in the thread");
    let shown = row(&mut runtime, thread).in_room.unwrap();
    assert!(!shown.current, "the thread said something newer");
    // Its own work wakes it before the thread came to rest.
    wakes(&mut runtime, seat, 900);
    assert!(!runtime.tick_desk_results(u64::MAX));
    said(&mut runtime, seat, 900, "고쳐서 합쳤어요.");
    assert_eq!(texts(&runtime).len(), 1, "a step until the work rests");
    assert!(runtime.tick_desk_results(u64::MAX));
    assert_eq!(
        texts(&runtime),
        ["원인을 찾아 고칠게요.", "고쳐서 합쳤어요."]
    );
    nobody_goes(&received);

    // At rest, its ask is over: what is said and done there stays there.
    let more = say(&mut runtime, &received, Some(thread), "테스트도 추가해 줘");
    said(&mut runtime, seat, more.tag, "추가했어요.");
    wakes(&mut runtime, seat, 901);
    said(&mut runtime, seat, 901, "테스트가 통과했어요.");
    runtime.tick_desk_results(u64::MAX);
    assert_eq!(texts(&runtime).len(), 2);
    nobody_goes(&received);
}

/// The seat's record says `count` commands its agent left running run now.
fn runs_behind(runtime: &mut Runtime, seat: usize, count: u32) {
    let grant = runtime.desk.seats.get(seat).unwrap().grant.unwrap();
    runtime.desk_report(Report::Seat(
        seat,
        SeatReport::Running {
            grant,
            work: crate::model::DeskRunningWork {
                background: count,
                background_rows: (0..count)
                    .map(|n| crate::model::SubagentRowSnapshot {
                        id: format!("bg:{n}"),
                        ..Default::default()
                    })
                    .collect(),
                ..Default::default()
            },
            idle: false,
        },
    ));
}

/// D4, found with a real agent: a command left running outlives its turn, so
/// the thread is judged at rest long before the command ends, and ends with no
/// turn for a moment. Its agent's own turn then tells the finished result,
/// which comes to the room, and the work after that does not.
#[test]
fn the_result_of_a_command_left_running_comes_after_the_first_answer() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, received) = bots(root.path());
    let (_, turn, seat) = called(&mut runtime, &received, "@개발 시험 돌려 줘");
    said(&mut runtime, seat, turn.tag, "시작했어요.");
    runs_behind(&mut runtime, seat, 1);
    assert!(runtime.tick_desk_results(u64::MAX));
    assert!(!runtime.tick_desk_results(u64::MAX), "judged once");
    assert_eq!(answers(&runtime).len(), 1);
    runs_behind(&mut runtime, seat, 0);
    runtime.tick_desk_results(u64::MAX);
    wakes(&mut runtime, seat, 900);
    said(&mut runtime, seat, 900, "모두 통과했어요.");
    assert!(runtime.tick_desk_results(u64::MAX));
    let said_there = answers(&runtime);
    assert_eq!(said_there.len(), 2);
    assert_eq!(said_there[1].2, "모두 통과했어요.");
    wakes(&mut runtime, seat, 901);
    said(&mut runtime, seat, 901, "하나 더 봤어요.");
    runtime.tick_desk_results(u64::MAX);
    assert_eq!(answers(&runtime).len(), 2, "the ask is over");
    nobody_goes(&received);
}

/// What the agent says between while another command of it still runs is a
/// step: it stays in the thread, also in the moment between that command's
/// end and the turn that tells it. One Hide AI reads as the end comes, since
/// what runs then is left up for good.
#[test]
fn a_step_while_other_work_runs_stays_in_the_thread_unless_it_reads_as_the_end() {
    use crate::labels::analysis::LabelEnd;
    for left_up in [false, true] {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = bots(root.path());
        let (thread, turn, seat) = called(&mut runtime, &received, "@개발 둘 다 돌려 줘");
        runs_behind(&mut runtime, seat, 2);
        said(&mut runtime, seat, turn.tag, "둘 다 시작했어요.");
        assert!(runtime.tick_desk_results(u64::MAX));
        runs_behind(&mut runtime, seat, 1);
        wakes(&mut runtime, seat, 900);
        said(&mut runtime, seat, 900, "첫 번째는 끝났어요.");
        runtime.tick_desk_results(u64::MAX);
        assert_eq!(answers(&runtime).len(), 1, "a step");
        if left_up {
            runtime.test_thread_judged(thread, LabelEnd::Done);
            assert_eq!(answers(&runtime).last().unwrap().2, "첫 번째는 끝났어요.");
        } else {
            runtime.test_thread_judged(thread, LabelEnd::Waiting);
            runs_behind(&mut runtime, seat, 0);
            runtime.tick_desk_results(u64::MAX);
            assert_eq!(answers(&runtime).len(), 1, "its turn is still to come");
            wakes(&mut runtime, seat, 901);
            said(&mut runtime, seat, 901, "둘 다 끝났어요.");
            assert!(runtime.tick_desk_results(u64::MAX));
            assert_eq!(answers(&runtime).last().unwrap().2, "둘 다 끝났어요.");
        }
        assert_eq!(answers(&runtime).len(), 2, "left up: {left_up}");
        runtime.tick_desk_results(u64::MAX);
        assert_eq!(answers(&runtime).len(), 2);
        nobody_goes(&received);
    }
}

/// D10: the answer is the thread's one reply to read, and no reply of the
/// room's own; the open room reads it in the thread too, once, so a thread
/// marked unread after that stays unread beside the room.
#[test]
fn an_answer_counts_once_and_showing_the_room_reads_the_thread() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, received) = bots(root.path());
    let (thread, turn, seat) = called(&mut runtime, &received, "@마케팅 한 줄 써 줘");
    said(&mut runtime, seat, turn.tag, "한 줄이에요.");
    let section = runtime.snapshot.desk_threads.clone().unwrap();
    assert_eq!(section.reads, [thread], "the room has no reply of its own");
    let item = row(&mut runtime, thread).in_room.unwrap().answers[0].item;
    assert!(!runtime.desk_thread_seen(ROOM, item - 1) || row(&mut runtime, thread).unread);
    assert!(runtime.desk_thread_seen(ROOM, item));
    assert!(!row(&mut runtime, thread).unread);
    assert!(runtime.desk_thread_unseen(thread));
    runtime.desk_thread_seen(ROOM, item);
    assert!(row(&mut runtime, thread).unread, "read there once");
}

/// A stopped or failed turn leaves no answer in the room, and the message
/// sent again is the room's still.
#[test]
fn a_stopped_answer_stays_in_the_thread_and_the_message_sent_again_answers_in_the_room() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, received) = bots(root.path());
    let (thread, turn, seat) = called(&mut runtime, &received, "@마케팅 한 줄 써 줘");
    runtime.desk_report(Report::Seat(
        seat,
        SeatReport::Text {
            tag: turn.tag,
            text: "쓰다가".into(),
        },
    ));
    stopped(&mut runtime, thread, turn.tag);
    assert!(!runtime.tick_desk_results(u64::MAX));
    assert!(answers(&runtime).is_empty());
    call(&mut runtime, json!({"retry": {"thread": thread}})).unwrap();
    let again = sent(&received);
    said(&mut runtime, seat, again.tag, "한 줄이에요.");
    assert_eq!(answers(&runtime).len(), 1);
}

/// A turn that only asked left no answer: the question stands on its card,
/// and what follows the operator's answer, given in the room or in the
/// thread, answers what was asked in the room.
#[test]
fn a_question_is_no_answer_and_what_follows_it_is() {
    for from_room in [true, false] {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = bots(root.path());
        let (thread, turn, seat) = called(&mut runtime, &received, "@마케팅 한 줄 써 줘");
        let caller = caller_in(&mut runtime, seat);
        let device = runtime.node.as_str().to_owned();
        runtime
            .desk_thread_ask_in(
                &device,
                &caller,
                ("누구 보라고 쓸까요?", &["모두".into()]),
                None,
                None,
                true,
            )
            .unwrap();
        said(&mut runtime, seat, turn.tag, "여쭤볼게요.");
        runtime.tick_desk_results(u64::MAX);
        assert!(answers(&runtime).is_empty());
        let mut send = json!({"thread": thread, "text": "모두"});
        if from_room {
            send["from_conversation"] = json!(true);
        }
        call(&mut runtime, json!({ "send": send })).unwrap();
        let next = sent(&received);
        said(&mut runtime, seat, next.tag, "한 줄이에요.");
        assert_eq!(answers(&runtime).len(), 1, "from the room: {from_room}");
    }
}

/// D12 and a stop of Hide: the copy is placed once whatever of the two files
/// was written, a thread from before keeps its result's return, and the
/// answer waits for the room's next turn across the start.
#[test]
fn a_restart_keeps_one_answer_and_a_thread_from_before_returns_its_result() {
    let root = tempfile::tempdir().unwrap();
    let again = |runtime: Runtime| {
        drop(runtime);
        bots_again(root.path())
    };
    let (mut runtime, received) = bots(root.path());
    let (thread, turn, seat) = called(&mut runtime, &received, "@마케팅 한 줄 써 줘");
    said(&mut runtime, seat, turn.tag, "한 줄이에요.");
    // The index was not written after the room was.
    let line = runtime.desk.threads.line_mut(thread).unwrap();
    line.in_room.as_mut().unwrap().answers.clear();
    runtime.desk.threads.line_changed(thread);
    let (mut runtime, received) = again(runtime);
    runtime.compose_desk();
    runtime.tick_desk_results(u64::MAX);
    assert_eq!(answers(&runtime).len(), 1);
    assert_eq!(row(&mut runtime, thread).in_room.unwrap().answers.len(), 1);
    let next = say(&mut runtime, &received, None, "그걸로 가자");
    assert_eq!(next.thread, ROOM);

    let root = tempfile::tempdir().unwrap();
    let (mut runtime, received) = bots(root.path());
    let (thread, turn, seat) = called(&mut runtime, &received, "@마케팅 한 줄 써 줘");
    runtime.desk.threads.line_mut(thread).unwrap().in_room = None;
    said(&mut runtime, seat, turn.tag, "한 줄이에요.");
    assert!(runtime.tick_desk_results(u64::MAX));
    let back = sent(&received);
    assert_eq!(back.thread, ROOM);
    assert!(back.text.contains("[Result #1] 한 줄이에요."));
    assert!(answers(&runtime).is_empty());
    assert_eq!(row(&mut runtime, thread).in_room, None);
}

/// The next start of the folder [`bots`] filled.
fn bots_again(root: &Path) -> (Runtime, Receiver<Order>) {
    let (mut runtime, received) = super::super::thread_call::tests::started(root);
    runtime.desk.stored.settings.threads_cap = None;
    (runtime, received)
}

/// A new topic carries nothing said before it, and a deleted thread leaves
/// its answer where the operator read it, with nothing more to tell of it.
#[test]
fn a_new_topic_hands_no_answer_from_before_and_a_deleted_thread_leaves_its_words() {
    for topic in [true, false] {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = bots(root.path());
        let first = say(&mut runtime, &received, None, "안녕");
        let room = runtime.desk.seats.of(ROOM).unwrap();
        opened_in(&mut runtime, room, AdapterId::CLAUDE);
        said(&mut runtime, room, first.tag, "안녕하세요.");
        let (thread, turn, seat) = called(&mut runtime, &received, "@마케팅 한 줄 써 줘");
        said(&mut runtime, seat, turn.tag, "한 줄이에요.");
        if topic {
            runtime.desk_new_topic(ROOM).unwrap();
        } else {
            call(&mut runtime, json!({"delete": {"thread": thread}})).unwrap();
        }
        let next = say(&mut runtime, &received, None, "다른 얘기 하자");
        assert!(!next.text.contains("한 줄이에요."), "{}", next.text);
        assert_eq!(answers(&runtime).len(), 1);
        let items = runtime.test_thread_items(ROOM).unwrap();
        let answer = items.iter().find(|item| item.called_answer()).unwrap();
        let start = json!({"send": {"text": "이걸로 시작하자", "intent": "start",
            "start": {"conversation": ROOM, "item": answer.id()}}});
        let started = call(&mut runtime, start).unwrap();
        let page = call(&mut runtime, json!({ "read": started })).unwrap();
        assert_eq!(page["start"]["author"]["name"], "마케팅", "who wrote it");
    }
}

/// While the room's bot answers something else, the answer comes before its
/// reply and is no end of its turn: the message it works on is answered by
/// its own reply, and a question card it put up before stays its turn's.
#[test]
fn an_answer_during_the_room_s_own_turn_ends_nothing_of_it() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, received) = bots(root.path());
    let (_, turn, seat) = called(&mut runtime, &received, "@마케팅 한 줄 써 줘");
    let quick = say(&mut runtime, &received, None, "오늘 일정 알려 줘");
    let room = runtime.desk.seats.of(ROOM).unwrap();
    opened_in(&mut runtime, room, AdapterId::CLAUDE);
    said(&mut runtime, seat, turn.tag, "한 줄이에요.");
    let line = runtime.desk.threads.line(ROOM).unwrap();
    assert_eq!(line.last_reply, None, "the room said nothing of its own");
    assert!(line.turn.is_some());
    said(&mut runtime, room, quick.tag, "3시에 회의가 있어요.");
    let items = runtime.test_thread_items(ROOM).unwrap();
    let said: Vec<bool> = items
        .iter()
        .filter(|item| matches!(item, DeskItem::Reply { .. }))
        .map(DeskItem::called_answer)
        .collect();
    assert_eq!(said, [true, false]);
    let next = say(&mut runtime, &received, None, "그 줄로 가자");
    assert_eq!(next.text.matches("한 줄이에요.").count(), 1);
}

/// The room's own turn, stopped after an answer of a called bot came, is
/// still to answer: `다시 시도` sends its message again.
#[test]
fn a_stopped_turn_of_the_room_is_sent_again_past_an_answer() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, received) = bots(root.path());
    let (_, turn, seat) = called(&mut runtime, &received, "@마케팅 한 줄 써 줘");
    let own = say(&mut runtime, &received, None, "오늘 일정 알려 줘");
    let room = runtime.desk.seats.of(ROOM).unwrap();
    opened_in(&mut runtime, room, AdapterId::CLAUDE);
    said(&mut runtime, seat, turn.tag, "한 줄이에요.");
    stopped(&mut runtime, ROOM, own.tag);
    call(&mut runtime, json!({"retry": {"thread": ROOM}})).unwrap();
    let again = sent(&received);
    assert_eq!(again.thread, ROOM);
    assert!(again.text.contains("오늘 일정 알려 줘"), "{}", again.text);
}

/// `지금 전달` while the room's turn runs: the message takes the answers that
/// came since that turn began, never one it was handed as it began.
#[test]
fn a_message_given_to_the_running_turn_hands_only_the_answers_that_came_since() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, received) = bots(root.path());
    let first = say(&mut runtime, &received, None, "안녕");
    let room = runtime.desk.seats.of(ROOM).unwrap();
    let grant = opened_in(&mut runtime, room, AdapterId::CLAUDE);
    said(&mut runtime, room, first.tag, "안녕하세요.");
    runtime.desk.seats.get_mut(room).unwrap().steers = true;
    let (_, turn, seat) = called(&mut runtime, &received, "@마케팅 한 줄 써 줘");
    said(&mut runtime, seat, turn.tag, "첫 답이에요.");
    let running = say(&mut runtime, &received, None, "첫 번째로 가자");
    assert_eq!(running.text.matches("첫 답이에요.").count(), 1);
    let give = |runtime: &mut Runtime, text: &str| -> String {
        call(
            runtime,
            json!({"send": {"text": text, "source": "conversation"}}),
        )
        .unwrap();
        let queued = &runtime.desk.threads.body(ROOM).unwrap().queued;
        let message = queued.last().unwrap().id;
        call(runtime, json!({"deliver": {"thread": ROOM, "id": message}})).unwrap();
        let hand = received
            .try_iter()
            .find_map(|order| match order {
                Order::Seat(_, SeatOrder::Hand(hand)) => Some(hand),
                _ => None,
            })
            .expect("it goes to the running turn");
        let taken = SeatReport::Handed {
            grant,
            message,
            steered: hide_desk::session::Steered::Taken,
        };
        runtime.desk_report(Report::Seat(room, taken));
        hand.text
    };
    let nothing_new = give(&mut runtime, "짧게 해 줘");
    assert!(!nothing_new.contains("첫 답이에요."), "{nothing_new}");
    assert!(!nothing_new.contains(super::ANSWERED_HERE), "{nothing_new}");
    let (_, turn, seat) = called(&mut runtime, &received, "@마케팅 하나 더");
    said(&mut runtime, seat, turn.tag, "둘째 답이에요.");
    let newer = give(&mut runtime, "새로 온 것도 봐 줘");
    assert_eq!(newer.matches("둘째 답이에요.").count(), 1, "{newer}");
    assert!(!newer.contains("첫 답이에요."), "{newer}");
    let last = give(&mut runtime, "끝");
    assert!(!last.contains("답이에요."), "{last}");
    said(&mut runtime, room, running.tag, "네.");
    let next = say(&mut runtime, &received, None, "고마워");
    assert!(!next.text.contains("답이에요."), "{}", next.text);
}

/// A room used only to call bots keeps for its own bot no more words than
/// one prompt hands: the newest answers whole, the rest by their threads.
#[test]
fn a_room_that_only_calls_keeps_one_prompt_of_answers_and_names_the_rest() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, received) = bots(root.path());
    let first = say(&mut runtime, &received, None, "안녕");
    let room = runtime.desk.seats.of(ROOM).unwrap();
    opened_in(&mut runtime, room, AdapterId::CLAUDE);
    said(&mut runtime, room, first.tag, "안녕하세요.");
    let calls = crate::desk::MAX_CARRIED_BYTES / super::ANSWER_BYTES + super::NAMED_THREADS + 2;
    let mut threads = Vec::new();
    for n in 0..calls {
        let (thread, turn, seat) = called(&mut runtime, &received, &format!("@마케팅 {n}번째"));
        let long = format!("답 {n}. {}", "가".repeat(super::ANSWER_BYTES));
        said(&mut runtime, seat, turn.tag, &long);
        threads.push(thread);
    }
    let held: usize = runtime
        .desk
        .threads
        .body(ROOM)
        .unwrap()
        .conversation
        .results
        .iter()
        .filter_map(|one| one.text.as_ref())
        .map(String::len)
        .sum();
    assert!(held <= crate::desk::MAX_CARRIED_BYTES, "{held}");
    assert_eq!(answers(&runtime).len(), calls, "the room keeps them all");
    let next = say(&mut runtime, &received, None, "마지막 걸로 가자");
    assert!(next.text.contains(&format!("답 {}. ", calls - 1)));
    assert!(!next.text.contains("답 0. "));
    let note = next
        .text
        .lines()
        .find(|line| line.contains("earlier threads answered here as well"))
        .expect("the rest are named");
    assert!(note.contains("hide thread read"), "{note}");
    assert_eq!(note.matches('#').count(), super::NAMED_THREADS, "{note}");
    assert!(!note.contains(&format!("#{},", threads[0])), "{note}");
    assert!(
        !next.text.lines().any(|line| line.starts_with('#')),
        "no thread the answers name is named again as one that changed: {}",
        next.text
    );
    said(&mut runtime, room, next.tag, "네.");
    let after = say(&mut runtime, &received, None, "고마워");
    assert!(!after.text.contains("answered here"), "{}", after.text);
}

/// What the operator says to the thread from the room's box is answered in
/// the room, past the answers its line names too; a full queue of such words
/// behind a running turn loses none of them.
#[test]
fn words_said_from_the_room_are_answered_there_past_every_cap() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, received) = bots(root.path());
    let (thread, mut turn, seat) = called(&mut runtime, &received, "@마케팅 한 줄 써 줘");
    let mut asked = 0;
    while asked < MAX_ROOM_ANSWERS {
        for _ in 0..DESK_QUEUED_MAX {
            asked += 1;
            call(
                &mut runtime,
                json!({"send": {"thread": thread, "text": format!("{asked}번째"), "from_conversation": true}}),
            )
            .unwrap();
        }
        for _ in 0..DESK_QUEUED_MAX {
            said(&mut runtime, seat, turn.tag, "답이에요.");
            turn = sent(&received);
        }
    }
    said(&mut runtime, seat, turn.tag, "마지막 답이에요.");
    let said_there = answers(&runtime);
    assert_eq!(said_there.len(), asked + 1, "each once");
    assert_eq!(said_there.last().unwrap().2, "마지막 답이에요.");
    runtime.tick_desk_results(u64::MAX);
    assert_eq!(answers(&runtime).len(), asked + 1);
    let shown = row(&mut runtime, thread).in_room.unwrap();
    assert_eq!(shown.answers.len(), MAX_ROOM_ANSWERS);
    let newest = runtime
        .test_thread_items(ROOM)
        .unwrap()
        .last()
        .unwrap()
        .id();
    assert_eq!(shown.answers.last().unwrap().item, newest);
    assert!(shown.current);
}

/// Words typed in the thread while the work asked for in the room goes on
/// are answered there alone, also as the thread comes to rest on them.
#[test]
fn a_thread_at_rest_on_its_own_talk_brings_none_of_it_to_the_room() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, received) = bots(root.path());
    let (thread, turn, seat) = called(&mut runtime, &received, "@마케팅 한 줄 써 줘");
    call(
        &mut runtime,
        json!({"send": {"thread": thread, "text": "급한 거 아니야"}}),
    )
    .unwrap();
    said(&mut runtime, seat, turn.tag, "한 줄이에요.");
    let typed = sent(&received);
    said(&mut runtime, seat, typed.tag, "천천히 볼게요.");
    assert!(runtime.tick_desk_results(u64::MAX), "it rests");
    let there: Vec<String> = answers(&runtime).into_iter().map(|one| one.2).collect();
    assert_eq!(there, ["한 줄이에요."]);
    nobody_goes(&received);
}

/// A topic's first turn that was stopped leaves the next one on the session
/// it opened, which is handed nothing said before the divider either.
#[test]
fn a_topic_whose_first_turn_was_stopped_still_hands_nothing_from_before() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, received) = bots(root.path());
    let first = say(&mut runtime, &received, None, "안녕");
    let room = runtime.desk.seats.of(ROOM).unwrap();
    opened_in(&mut runtime, room, AdapterId::CLAUDE);
    said(&mut runtime, room, first.tag, "안녕하세요.");
    let (_, turn, seat) = called(&mut runtime, &received, "@마케팅 한 줄 써 줘");
    said(&mut runtime, seat, turn.tag, "한 줄이에요.");
    runtime.desk_new_topic(ROOM).unwrap();
    let opening = say(&mut runtime, &received, None, "다른 얘기 하자");
    let room = runtime.desk.seats.of(ROOM).unwrap();
    opened_in(&mut runtime, room, AdapterId::CLAUDE);
    stopped(&mut runtime, ROOM, opening.tag);
    let next = say(&mut runtime, &received, None, "이어서 하자");
    assert!(!next.text.contains("한 줄이에요."), "{}", next.text);
}

/// The called bot is deleted: what it said stays in the room, and the thread,
/// its room's bot's now, answers in the thread.
#[test]
fn a_deleted_bot_s_thread_answers_in_the_room_no_more() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, received) = bots(root.path());
    let (thread, turn, seat) = called(&mut runtime, &received, "@마케팅 한 줄 써 줘");
    said(&mut runtime, seat, turn.tag, "한 줄이에요.");
    call(&mut runtime, json!({"bot_delete": {"id": "b1"}})).unwrap();
    assert_eq!(row(&mut runtime, thread).in_room, None);
    assert!(!runtime.tick_desk_results(u64::MAX));
    nobody_goes(&received);
    let next = say(&mut runtime, &received, Some(thread), "하나 더 써 줘");
    let seat = runtime.desk.seats.of(thread).unwrap();
    opened_in(&mut runtime, seat, AdapterId::CLAUDE);
    said(&mut runtime, seat, next.tag, "두 줄이에요.");
    runtime.tick_desk_results(u64::MAX);
    assert_eq!(answers(&runtime).len(), 1);
}

/// An answer the room showed to nobody is unread once the computer is left,
/// and read again as the operator comes back to the room.
#[test]
fn an_answer_shown_to_an_empty_chair_is_unread_until_someone_is_back() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, received) = bots(root.path());
    let (thread, turn, seat) = called(&mut runtime, &received, "@마케팅 한 줄 써 줘");
    runtime.set_shown_threads(vec![ROOM]);
    said(&mut runtime, seat, turn.tag, "한 줄이에요.");
    assert!(!row(&mut runtime, thread).unread, "the room shows it");
    runtime.set_computer_use(false, Some(0));
    assert!(row(&mut runtime, thread).unread, "nobody saw it");
    runtime.set_computer_use(true, None);
    assert!(!row(&mut runtime, thread).unread, "back at the room");
}

/// A search over the bot's threads lists the answer once, in its thread,
/// while the room's own find reaches it where the operator reads it.
#[test]
fn a_search_over_threads_finds_an_answer_once() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, received) = bots(root.path());
    let (thread, turn, seat) = called(&mut runtime, &received, "@마케팅 한 줄 써 줘");
    said(&mut runtime, seat, turn.tag, "봇끼리 주고받아요.");
    let search = json!({"search": {"words": "주고받아요", "bot": "hide"}});
    let found = runtime
        .desk_thread_command("pane", &serde_json::from_value(search).unwrap())
        .unwrap();
    let hits: Vec<&Value> = found["hits"].as_array().unwrap().iter().collect();
    assert_eq!(hits.len(), 1, "{found}");
    assert_eq!(hits[0]["thread"], thread);
}

/// An answer past the cap is handed cut, and says so with the command that
/// reads the rest, so the room's bot can go on from a draft it was not given.
#[test]
fn an_answer_past_the_cap_says_it_was_cut_and_the_command_it_names_reads_the_rest() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, received) = bots(root.path());
    let first = say(&mut runtime, &received, None, "안녕");
    let room = runtime.desk.seats.of(ROOM).unwrap();
    opened_in(&mut runtime, room, AdapterId::CLAUDE);
    said(&mut runtime, room, first.tag, "안녕하세요.");
    let (thread, turn, seat) = called(&mut runtime, &received, "@마케팅 두 가지로 길게 써 줘");
    // Two drafts of a usual length go whole.
    let usual = format!("① {} ② 짧은 두 번째 초안", "가".repeat(2_000));
    said(&mut runtime, seat, turn.tag, &usual);
    let next = say(&mut runtime, &received, None, "두 번째로 가자");
    assert!(next.text.contains("② 짧은 두 번째 초안"));
    said(&mut runtime, room, next.tag, "네.");

    let (long_thread, turn, seat) = called(&mut runtime, &received, "@마케팅 더 길게 써 줘");
    assert_ne!(long_thread, thread);
    let long = format!("① {} ② 두 번째 초안", "가".repeat(super::ANSWER_BYTES));
    said(&mut runtime, seat, turn.tag, &long);
    assert_eq!(answers(&runtime)[1].2, long, "the operator reads all of it");
    let next = say(&mut runtime, &received, None, "두 번째로 가자");
    assert!(!next.text.contains("② 두 번째 초안"));
    assert!(next.text.contains("This answer was cut here"));
    let read = format!("hide thread read {long_thread}");
    assert!(next.text.contains(&read), "it names the command");
    let caller = caller_in(&mut runtime, room);
    let command = serde_json::from_value(json!({"read": {"thread": long_thread}})).unwrap();
    let page = runtime.desk_thread_command(&caller, &command).unwrap();
    assert!(page.to_string().contains("② 두 번째 초안"));
}
