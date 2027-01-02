use std::sync::mpsc::Receiver;

use serde_json::{Value, json};

use super::super::Report;
use super::super::seat::{SeatOrder, SeatReport, Send, TurnOutcome};
use super::super::talk::tests::{bots, caller_in, calling, room_turn, run, said, talk};
use super::super::tests::{claude_options, event, opened_in, permission_with, sent, stop};
use super::super::thread_call::tests::{call, started};
use super::super::worker::Order;
use crate::desk::AdapterId;
use crate::desk::thread_store::talk::{CallEnd, THREAD_BOTS_MAX};
use crate::model::{DeskItem, DeskNotice, DeskReplyState, DeskThreadState};
use crate::runtime::Runtime;

/// A thread Hide leads, whose turn on `text` called `to` and ended with no
/// call answered yet: the thread, the lead's process, and each called bot's
/// turn.
struct Out {
    thread: u64,
    lead: String,
    works: Vec<Send>,
}

fn seat_of(runtime: &Runtime, thread: u64) -> usize {
    runtime.desk.seats.of(thread).expect("its seat")
}

fn called(runtime: &mut Runtime, received: &Receiver<Order>, to: &[&str]) -> Out {
    let text = json!({"send": {"text": "1.6 준비 어때?"}});
    call(runtime, text).unwrap();
    calls(runtime, received, to)
}

/// The turn of the post that waits calls `to`.
fn calls(runtime: &mut Runtime, received: &Receiver<Order>, to: &[&str]) -> Out {
    let post = sent(received);
    let seat = seat_of(runtime, post.thread);
    let lead = caller_in(runtime, seat);
    for bot in to {
        let body = format!("{bot}이 볼 것");
        run(runtime, &lead, &calling(bot, &body, bot, None)).unwrap();
    }
    said(runtime, seat, post.tag, "물어볼게요.");
    Out {
        thread: post.thread,
        lead,
        works: to.iter().map(|_| sent(received)).collect(),
    }
}

/// The turn of `work` says `text` and ends done.
fn answers(runtime: &mut Runtime, work: &Send, text: &str) {
    let seat = seat_of(runtime, work.thread);
    said(runtime, seat, work.tag, text);
}

fn ends(runtime: &mut Runtime, work: &Send, outcome: TurnOutcome) {
    let seat = seat_of(runtime, work.thread);
    let tag = work.tag;
    runtime.desk_report(Report::Seat(seat, SeatReport::TurnEnded { tag, outcome }));
}

/// The prompts that went out since.
fn sends(received: &Receiver<Order>) -> Vec<Send> {
    let sends = received.try_iter().filter_map(|order| match order {
        Order::Seat(_, SeatOrder::Send(send)) => Some(*send),
        _ => None,
    });
    sends.collect()
}

fn state(runtime: &Runtime, thread: u64) -> DeskThreadState {
    runtime.desk_thread_state_of(thread).expect("its state")
}

fn page(runtime: &mut Runtime, thread: u64) -> Value {
    call(runtime, json!({"read": {"thread": thread}})).unwrap()
}

fn words(runtime: &Runtime, thread: u64) -> Vec<String> {
    let items = runtime.test_thread_items(thread).unwrap();
    let replies = items.iter().filter_map(|item| match item {
        DeskItem::Reply { text, .. } => Some(text.clone()),
        _ => None,
    });
    replies.collect()
}

/// M3: the first bot to finish ends nothing and wakes no one; once the last
/// has, the lead is told of both in one message, which says to conclude
/// briefly, and its turn that calls no one is the conclusion.
#[test]
fn the_lead_is_told_once_with_every_answer_and_concludes() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, received) = bots(root.path());
    let out = called(&mut runtime, &received, &["b1", "b2"]);
    let [notes, dev] = &out.works[..] else {
        panic!("both work at the same time");
    };
    answers(&mut runtime, notes, "공지는 다 됐어요.");
    assert!(talk(&runtime, out.thread).ended.is_none());
    assert!(sends(&received).is_empty(), "the lead waits for the other");
    assert_eq!(state(&runtime, out.thread), DeskThreadState::Thinking);
    answers(&mut runtime, dev, "서명 인증서만 바꾸면 돼요.");
    let [told] = &sends(&received)[..] else {
        panic!("told once");
    };
    assert_eq!(told.thread, out.thread);
    for part in [
        "every bot you called is done",
        "마케팅 (b1), call 1:\n공지는 다 됐어요.",
        "개발 (b2), call 2:\n서명 인증서만 바꾸면 돼요.",
        "only the conclusion, short",
        "do not repeat it at length",
    ] {
        assert!(told.text.contains(part), "{part}: {}", told.text);
    }
    assert!(talk(&runtime, out.thread).ended.is_none());
    answers(&mut runtime, told, "인증서만 바꾸면 내보낼 수 있어요.");
    let over = talk(&runtime, out.thread);
    assert!(over.ended.is_some() && over.round.is_none());
    assert_eq!(
        (over.used, state(&runtime, out.thread)),
        (2, DeskThreadState::Done)
    );
    assert!(sends(&received).is_empty());
}

/// M4: what Hide AI reads as a question at the end of a called bot's answer is
/// its lead's to ask on, so it stands on no list of the operator's; asked by
/// the operator with `@`, the same bot's question is theirs.
#[test]
fn a_called_bot_s_words_ask_the_operator_nothing() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, received) = bots(root.path());
    let out = called(&mut runtime, &received, &["b1"]);
    let seat = out.works[0].thread;
    let question = crate::labels::analysis::LabelEnd::Question;
    answers(&mut runtime, &out.works[0], "초안이 없어요. 언제 낼까요?");
    runtime.test_thread_judged(seat, question);
    assert!(!runtime.desk.threads.line(seat).unwrap().asks());
    let told = sent(&received);
    answers(&mut runtime, &told, "출시일부터 정해야 해요.");
    runtime.test_thread_judged(seat, question);
    assert!(
        !runtime.desk.threads.line(seat).unwrap().asks(),
        "read late"
    );
    assert_eq!(state(&runtime, out.thread), DeskThreadState::Done);

    let to_guest = json!({"send": {"thread": out.thread, "text": "초안 써 줘", "to": ["b1"]}});
    call(&mut runtime, to_guest).unwrap();
    runtime.desk_dispatch();
    let work = sent(&received);
    answers(&mut runtime, &work, "썼어요. 어느 걸로 낼까요?");
    runtime.test_thread_judged(seat, question);
    assert!(runtime.desk.threads.line(seat).unwrap().asks());
    assert_eq!(state(&runtime, out.thread), DeskThreadState::Asking);
}

/// Answers that come while the lead still runs its calling turn wait for
/// its end, since it may call again; so does the one it calls last.
#[test]
fn a_lead_still_at_work_is_told_after_its_turn() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, received) = bots(root.path());
    call(&mut runtime, json!({"send": {"text": "1.6 준비 어때?"}})).unwrap();
    let post = sent(&received);
    let seat = seat_of(&runtime, post.thread);
    let lead = caller_in(&mut runtime, seat);
    run(&mut runtime, &lead, &calling("b1", "공지", "b1", None)).unwrap();
    let notes = sent(&received);
    answers(&mut runtime, &notes, "다 됐어요.");
    assert!(sends(&received).is_empty());
    run(&mut runtime, &lead, &calling("b2", "점검", "b2", None)).unwrap();
    let dev = sent(&received);
    said(&mut runtime, seat, post.tag, "");
    assert!(sends(&received).is_empty());
    answers(&mut runtime, &dev, "돼요.");
    let [told] = &sends(&received)[..] else {
        panic!("told once");
    };
    assert!(told.text.contains("다 됐어요.") && told.text.contains("돼요."));
}

/// A called bot that calls the lead back has answered with that: the lead
/// hears it with the others, and calls it again in the next round. The bot
/// calls no other bot and asks the operator nothing (M4).
#[test]
fn a_called_bot_asks_its_lead_alone_and_is_heard_with_the_others() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, received) = bots(root.path());
    let out = called(&mut runtime, &received, &["b1", "b2"]);
    let [notes, dev] = &out.works[..] else {
        panic!("two");
    };
    assert!(
        notes.text.contains("who leads this thread"),
        "{}",
        notes.text
    );
    let guest = seat_of(&runtime, notes.thread);
    let guest = caller_in(&mut runtime, guest);
    let refused = run(
        &mut runtime,
        &guest,
        &calling("b2", "이거 봐 줘", "x", None),
    );
    assert_eq!(refused, Err("desk_call_not_lead".into()));
    let device = runtime.node.as_str().to_owned();
    let asked = ("누구 보라고 쓸까요?", &[] as &[String]);
    let asked = runtime.desk_thread_ask_in(&device, &guest, asked, None, None, false);
    assert_eq!(
        asked.map(|(value, _)| value),
        Err("desk_ask_not_lead".into())
    );
    let back = calling("hide", "누구 보라고 쓰는 공지예요?", "back", None);
    let back = run(&mut runtime, &guest, &back).unwrap();
    assert_eq!(back["call"], 3, "it counts");
    answers(&mut runtime, notes, "");
    assert!(sends(&received).is_empty());
    answers(&mut runtime, dev, "점검 끝.");
    let [told] = &sends(&received)[..] else {
        panic!("told once");
    };
    assert!(
        told.text.contains("누구 보라고 쓰는 공지예요?"),
        "{}",
        told.text
    );
    assert!(told.text.contains("점검 끝."), "{}", told.text);
    let again = calling("b1", "기존 사용자요", "again", None);
    let again = run(&mut runtime, &out.lead, &again).unwrap();
    assert_eq!((&again["call"], &again["waiting"]), (&json!(4), &json!(1)));
    answers(&mut runtime, told, "");
    let [work] = &sends(&received)[..] else {
        panic!("the next round");
    };
    assert_eq!(work.thread, notes.thread, "the seat it has");
    answers(&mut runtime, work, "한 줄 썼어요.");
    let [told] = &sends(&received)[..] else {
        panic!("told of the next round");
    };
    assert!(told.text.contains("한 줄 썼어요."), "{}", told.text);
    assert!(!told.text.contains("점검 끝."), "told once: {}", told.text);
}

/// Five bots take part at most, the lead among them: a sixth is refused
/// before anything is placed or counted, called by the lead or named by the
/// person, and a bot that leaves gives its place up (M1).
#[test]
fn a_sixth_bot_is_refused_until_one_leaves() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, received) = bots(root.path());
    for name in ["글", "영상", "운영"] {
        call(&mut runtime, json!({"bot_create": {"name": name}})).unwrap();
    }
    call(&mut runtime, json!({"send": {"text": "1.6 준비 어때?"}})).unwrap();
    let post = sent(&received);
    let thread = post.thread;
    let seat = seat_of(&runtime, thread);
    let lead = caller_in(&mut runtime, seat);
    for bot in ["b1", "b2", "b3", "b4"] {
        run(&mut runtime, &lead, &calling(bot, "봐 줘", bot, None)).unwrap();
    }
    assert_eq!(sends(&received).len(), 4, "all at the same time");
    let items = runtime.test_thread_items(thread).unwrap().len();
    let sixth = run(&mut runtime, &lead, &calling("b5", "봐 줘", "b5", None));
    assert_eq!(sixth, Err("desk_thread_bots_full".into()));
    let named = |to: Value| json!({"send": {"thread": thread, "text": "봐 줘", "to": to}});
    for to in [json!(["b5"]), json!(["b1", "b5"])] {
        let refused = call(&mut runtime, named(to));
        assert_eq!(refused, Err("desk_thread_bots_full".into()));
    }
    assert_eq!(talk(&runtime, thread).used, 4);
    assert_eq!(runtime.test_thread_items(thread).unwrap().len(), items);
    let line = runtime.desk.threads.line(thread).unwrap();
    assert_eq!(line.bots_in(), THREAD_BOTS_MAX);
    runtime.compose_desk_threads();
    let section = runtime.snapshot.desk_threads.as_deref().unwrap();
    let row = section.rows.iter().find(|row| row.number == thread);
    let states = row.unwrap().participants.iter().map(|one| one.state);
    let opens = DeskThreadState::Waiting;
    let states: Vec<_> = states.collect();
    assert_eq!(
        states,
        [DeskThreadState::Thinking, opens, opens, opens, opens]
    );

    call(&mut runtime, json!({"bot_delete": {"id": "b1"}})).unwrap();
    run(&mut runtime, &lead, &calling("b5", "봐 줘", "b5", None)).unwrap();
}

/// ■ stops every bot of the thread, takes back the call of one that waits
/// for a seat, and wakes no one; the person's next words begin anew.
#[test]
fn a_stop_ends_every_call_and_wakes_no_one() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, received) = bots(root.path());
    runtime.desk.stored.settings.threads_cap = Some(2);
    call(&mut runtime, json!({"send": {"text": "1.6 준비 어때?"}})).unwrap();
    let post = sent(&received);
    let thread = post.thread;
    let seat = seat_of(&runtime, thread);
    let lead = caller_in(&mut runtime, seat);
    for bot in ["b1", "b2"] {
        run(&mut runtime, &lead, &calling(bot, "봐 줘", bot, None)).unwrap();
    }
    let [notes] = &sends(&received)[..] else {
        panic!("one seat is left");
    };
    let waits = runtime.desk.threads.line(thread).unwrap();
    let waits = waits.guest_of("b2").unwrap().line;
    // ■ stands from the call on, whatever its bots wait for.
    assert_eq!(page(&mut runtime, thread)["row"]["answering"], true);
    stop(&mut runtime, Some(thread));
    ends(&mut runtime, &post, TurnOutcome::Cancelled);
    // The one at work had just said its last word as it was stopped.
    answers(&mut runtime, notes, "공지 끝.");
    assert!(sends(&received).is_empty(), "no one is woken, no call goes");
    assert!(
        page(&mut runtime, thread)["row"].get("answering").is_none(),
        "nothing is left to stop"
    );
    let over = talk(&runtime, thread);
    assert!(over.round.is_none() && over.ended.is_none());
    assert_eq!(runtime.desk.threads.line(waits).unwrap().queued, 0);
    runtime.tick_desk_results(u64::MAX);
    assert!(sends(&received).is_empty(), "nothing goes to the room");

    let next = json!({"send": {"thread": thread, "text": "공지만 봐 줘"}});
    call(&mut runtime, next).unwrap();
    let next = sent(&received);
    answers(&mut runtime, &next, "네.");
    assert_eq!(talk(&runtime, thread).used, 0);
    assert!(!runtime.desk.threads.line(thread).unwrap().in_room.is_some());
}

/// A failed turn of a called bot is no answer, and the lead says what comes
/// of it: it is told why, and that stop holds the thread up no more.
#[test]
fn a_bot_that_fails_is_told_to_the_lead_and_the_thread_still_concludes() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, received) = bots(root.path());
    let out = called(&mut runtime, &received, &["b1", "b2"]);
    let why = TurnOutcome::Failed(Some("API Error: 529".into()));
    ends(&mut runtime, &out.works[0], why);
    assert!(sends(&received).is_empty());
    answers(&mut runtime, &out.works[1], "점검 끝.");
    let [told] = &sends(&received)[..] else {
        panic!("told once");
    };
    let failed = "마케팅 (b1), call 1:\n(No answer: its turn failed";
    assert!(told.text.contains(failed), "{}", told.text);
    answers(&mut runtime, told, "점검은 끝났고 공지는 아직이에요.");
    assert!(talk(&runtime, out.thread).ended.is_some());
    assert_eq!(state(&runtime, out.thread), DeskThreadState::Done);
    runtime.tick_desk_results(u64::MAX);
    let back = sent(&received);
    assert!(back.text.contains("공지는 아직이에요."), "{}", back.text);
}

/// A call whose bot finds no seat for five minutes is taken back with its
/// count, and the lead hears of it with the answer that did come.
#[test]
fn a_call_with_no_seat_for_five_minutes_ends_and_the_others_answer_stands() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, received) = bots(root.path());
    runtime.desk.stored.settings.threads_cap = Some(2);
    call(&mut runtime, json!({"send": {"text": "1.6 준비 어때?"}})).unwrap();
    let post = sent(&received);
    let thread = post.thread;
    let seat = seat_of(&runtime, thread);
    let lead = caller_in(&mut runtime, seat);
    for bot in ["b1", "b2"] {
        run(&mut runtime, &lead, &calling(bot, "봐 줘", bot, None)).unwrap();
    }
    let notes = sent(&received);
    assert!(runtime.tick_desk_results(u64::MAX));
    assert_eq!(talk(&runtime, thread).used, 1);
    let items = runtime.test_thread_items(thread).unwrap();
    assert!(items.iter().any(|item| matches!(item,
        DeskItem::Notice { notice: DeskNotice::SeatsFull, detail: Some(bot), .. } if bot == "b2")));
    said(&mut runtime, seat, post.tag, "");
    assert!(sends(&received).is_empty(), "the other still works");
    answers(&mut runtime, &notes, "공지 끝.");
    let [told] = &sends(&received)[..] else {
        panic!("told once");
    };
    assert!(told.text.contains("seats_full"), "{}", told.text);
    assert!(told.text.contains("공지 끝."), "{}", told.text);
}

/// A bot deleted while the lead waits for it ends its call; a lead deleted
/// hands its thread and its round to the room's bot, which is told and
/// concludes, and a room's bot that called that lead is told it left.
#[test]
fn a_deleted_bot_leaves_no_one_waiting() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, received) = bots(root.path());
    let out = called(&mut runtime, &received, &["b1", "b2"]);
    call(&mut runtime, json!({"bot_delete": {"id": "b1"}})).unwrap();
    answers(&mut runtime, &out.works[1], "점검 끝.");
    let [told] = &sends(&received)[..] else {
        panic!("told once");
    };
    assert!(told.text.contains("the bot was deleted"), "{}", told.text);

    let led = json!({"send": {"bot": "hide", "start": "new", "text": "@개발 1.6 봐 줘", "intent": "led", "to": ["b2"]}});
    call(&mut runtime, json!({"bot_create": {"name": "글"}})).unwrap();
    call(&mut runtime, led).unwrap();
    let out = calls(&mut runtime, &received, &["b3"]);
    call(&mut runtime, json!({"bot_delete": {"id": "b2"}})).unwrap();
    assert!(sends(&received).is_empty());
    answers(&mut runtime, &out.works[0], "글은 됐어요.");
    let [told] = &sends(&received)[..] else {
        panic!("the room's bot is told");
    };
    assert_eq!(told.thread, out.thread);
    assert!(told.text.contains("글은 됐어요."), "{}", told.text);
    answers(&mut runtime, told, "글까지 끝났어요.");
    assert!(talk(&runtime, out.thread).ended.is_some());
}

#[test]
fn a_room_s_bot_is_told_that_the_bot_it_called_was_deleted() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, received) = bots(root.path());
    let room = json!({"send": {"text": "공지 맞춰 줘", "source": "conversation"}});
    call(&mut runtime, room).unwrap();
    let room = sent(&received);
    let seat = seat_of(&runtime, room.thread);
    let caller = caller_in(&mut runtime, seat);
    let opened = run(&mut runtime, &caller, &calling("b1", "한 줄", "a", None)).unwrap();
    said(&mut runtime, seat, room.tag, "");
    let work = sent(&received);
    assert_eq!(opened["thread"], work.thread);
    call(&mut runtime, json!({"bot_delete": {"id": "b1"}})).unwrap();
    runtime.tick_desk_results(u64::MAX);
    let [told] = &sends(&received)[..] else {
        panic!("told once");
    };
    assert_eq!(told.thread, room.thread);
    assert!(
        told.text.contains("b1, which led it, was deleted"),
        "{}",
        told.text
    );
    answers(&mut runtime, told, "마케팅이 없어 제가 쓸게요.");
    assert!(talk(&runtime, work.thread).ended.is_some());
}

/// The person writes in the thread while its bots work: the count starts
/// again, and the calls still out go on in the new talk, whose conclusion
/// answers what was asked first as well.
#[test]
fn words_written_meanwhile_leave_the_calls_out_and_are_answered_with_them() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, received) = bots(root.path());
    let named = json!({"send": {"bot": "hide", "start": "new", "text": "@마케팅 @개발 1.6 준비 어때?", "intent": "a", "to": ["b1", "b2"]}});
    call(&mut runtime, named).unwrap();
    let out = calls(&mut runtime, &received, &["b1", "b2"]);
    let more = json!({"send": {"thread": out.thread, "text": "출시일도 알려 줘"}});
    call(&mut runtime, more).unwrap();
    let words_turn = sent(&received);
    answers(&mut runtime, &words_turn, "금요일이에요.");
    let on = talk(&runtime, out.thread);
    assert!(on.ended.is_none() && on.waits());
    assert_eq!((on.used, on.total), (2, 6), "those still out");
    let room = |runtime: &Runtime| {
        let line = runtime.desk.threads.line(out.thread).unwrap();
        line.in_room.as_ref().unwrap().answers.len()
    };
    assert_eq!(room(&runtime), 0, "it answers what was typed in the thread");
    answers(&mut runtime, &out.works[0], "공지 끝.");
    answers(&mut runtime, &out.works[1], "점검 끝.");
    let [told] = &sends(&received)[..] else {
        panic!("told once");
    };
    answers(&mut runtime, told, "금요일에 내보내면 돼요.");
    assert!(talk(&runtime, out.thread).ended.is_some());
    assert_eq!(room(&runtime), 1, "and the room is answered");
}

/// The count runs out while bots work: the call that could not go is held,
/// and only when the others are done does the lead get its last turn, with
/// what they said; `3번 더` sends the held call in a round of its own.
#[test]
fn a_used_up_count_waits_for_the_calls_still_out() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, received) = bots(root.path());
    runtime.desk.bots.list.bots[0].talk_limit = Some(1);
    call(&mut runtime, json!({"send": {"text": "1.6 준비 어때?"}})).unwrap();
    let post = sent(&received);
    let thread = post.thread;
    let seat = seat_of(&runtime, thread);
    let lead = caller_in(&mut runtime, seat);
    run(&mut runtime, &lead, &calling("b1", "공지", "b1", None)).unwrap();
    let refused = run(&mut runtime, &lead, &calling("b2", "점검해 줘", "b2", None));
    assert_eq!(refused, Err("desk_talk_used_up".into()));
    said(&mut runtime, seat, post.tag, "");
    let [notes] = &sends(&received)[..] else {
        panic!("only the call that went");
    };
    runtime.compose_desk_threads();
    let out = |runtime: &Runtime| {
        let section = runtime.snapshot.desk_threads.as_deref().unwrap();
        let row = section.rows.iter().find(|row| row.number == thread);
        row.unwrap().talk.as_ref().unwrap().out
    };
    assert!(!out(&runtime), "its answer may yet end the talk");
    answers(&mut runtime, notes, "공지 끝.");
    let [last] = &sends(&received)[..] else {
        panic!("one last turn");
    };
    for part in ["공지 끝.", "used its 1 calls", "One call could not go"] {
        assert!(last.text.contains(part), "{part}: {}", last.text);
    }
    assert!(out(&runtime));
    let device = runtime.node.as_str().to_owned();
    let asked = ("점검도 맡길까요?", &["네".into(), "아니요".into()][..]);
    runtime
        .desk_thread_ask_in(&device, &lead, asked, None, None, false)
        .unwrap();
    answers(&mut runtime, last, "");
    assert!(talk(&runtime, thread).ended.is_none());
    call(&mut runtime, json!({"talk_more": {"thread": thread}})).unwrap();
    let [dev] = &sends(&received)[..] else {
        panic!("the held call goes");
    };
    assert!(dev.text.contains("점검해 줘"), "{}", dev.text);
    answers(&mut runtime, dev, "점검 끝.");
    let [told] = &sends(&received)[..] else {
        panic!("told of it");
    };
    assert!(told.text.contains("점검 끝."), "{}", told.text);
    answers(&mut runtime, told, "다 됐어요.");
    assert!(talk(&runtime, thread).ended.is_some());
}

/// A lead whose count ran out and that answers instead of asking has
/// answered: the talk ends with that turn.
#[test]
fn a_last_turn_that_asks_nothing_concludes() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, received) = bots(root.path());
    runtime.desk.bots.list.bots[0].talk_limit = Some(1);
    let out = called(&mut runtime, &received, &["b1"]);
    let guest = seat_of(&runtime, out.works[0].thread);
    let guest = caller_in(&mut runtime, guest);
    let back = run(&mut runtime, &guest, &calling("hide", "톤은요?", "x", None));
    assert_eq!(back, Err("desk_talk_used_up".into()));
    answers(&mut runtime, &out.works[0], "");
    let [last] = &sends(&received)[..] else {
        panic!("one last turn");
    };
    assert!(last.text.contains("톤은요?"), "{}", last.text);
    answers(&mut runtime, last, "짧은 톤으로 갈게요.");
    assert!(talk(&runtime, out.thread).ended.is_some());
}

/// A start keeps the calls out as they were. A bot whose turn it cut goes on
/// when the person says so and answers that call; one whose message a stop
/// between the two files lost is handed it again; the lead is told once.
#[test]
fn a_start_keeps_the_calls_that_are_out_until_each_is_answered() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, received) = bots(root.path());
    let out = called(&mut runtime, &received, &["b1", "b2"]);
    answers(&mut runtime, &out.works[1], "점검 끝.");
    let before = talk(&runtime, out.thread).round;
    drop((runtime, received));
    let (mut runtime, received) = started(root.path());
    assert_eq!(talk(&runtime, out.thread).round, before);
    let items = runtime.test_thread_items(out.thread).unwrap();
    let card = items.iter().find_map(|item| match item {
        DeskItem::Ask {
            id,
            choices,
            lost: Some(_),
            ..
        } => Some((*id, choices[0].clone())),
        _ => None,
    });
    let (card, go_on) = card.expect("asked about the cut turn");
    let press = json!({"thread": out.thread, "text": go_on, "ask": card, "way": "choice"});
    call(&mut runtime, json!({ "send": press })).unwrap();
    let again = sent(&received);
    assert_eq!(again.thread, out.works[0].thread);
    answers(&mut runtime, &again, "공지 끝.");
    let [told] = &sends(&received)[..] else {
        panic!("told once");
    };
    assert!(told.text.contains("공지 끝.") && told.text.contains("점검 끝."));

    // Cut itself, it is told the same again.
    drop((runtime, received));
    let (mut runtime, received) = started(root.path());
    let items = runtime.test_thread_items(out.thread).unwrap();
    let card = items.iter().rev().find_map(|item| match item {
        DeskItem::Ask {
            id,
            lost: Some(_),
            answer: None,
            ..
        } => Some(*id),
        _ => None,
    });
    let card = card.expect("asked about the lead's cut turn");
    let press = json!({"thread": out.thread, "text": go_on, "ask": card, "way": "choice"});
    call(&mut runtime, json!({ "send": press })).unwrap();
    let again = sent(&received);
    assert_eq!(again.thread, out.thread);
    assert!(again.text.contains("공지 끝."), "{}", again.text);
    answers(&mut runtime, &again, "둘 다 끝났어요.");
    assert!(talk(&runtime, out.thread).ended.is_some());
}

#[test]
fn a_call_lost_between_the_two_files_is_handed_again_at_a_start() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, received) = bots(root.path());
    runtime.desk.stored.settings.threads_cap = Some(1);
    call(&mut runtime, json!({"send": {"text": "1.6 준비 어때?"}})).unwrap();
    let post = sent(&received);
    let seat = seat_of(&runtime, post.thread);
    let lead = caller_in(&mut runtime, seat);
    run(&mut runtime, &lead, &calling("b1", "공지", "b1", None)).unwrap();
    said(&mut runtime, seat, post.tag, "");
    let _ = sends(&received);
    let guest = runtime.desk.threads.line(post.thread).unwrap();
    let guest = guest.guest_of("b1").unwrap().line;
    // What the guest's file never got.
    runtime.desk.threads.body_mut(guest).unwrap().queued.clear();
    if let Some(line) = runtime.desk.threads.line_mut(guest) {
        line.turn = None;
    }
    runtime.desk_talk_settle_start();
    let owed = runtime.desk.threads.line(post.thread).unwrap();
    assert_eq!(owed.guest_of("b1").unwrap().owed.len(), 1);
}

/// The operator refuses a called bot's card with words: that turn stops and
/// the next one goes on with them, so the call is answered by that one.
#[test]
fn a_refused_card_leaves_the_call_out_for_the_turn_that_goes_on() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, received) = bots(root.path());
    let out = called(&mut runtime, &received, &["b1"]);
    let work = &out.works[0];
    let seat = seat_of(&runtime, work.thread);
    super::super::tests::ask_permission(&mut runtime);
    let grant = opened_in(&mut runtime, seat, AdapterId::CLAUDE);
    let card = permission_with(grant, "touch notes.md", claude_options());
    runtime.desk_report(Report::Seat(seat, card));
    let items = runtime.test_thread_items(out.thread).unwrap();
    let card = items.iter().find_map(|item| match item {
        DeskItem::Approval { id, .. } => Some(*id),
        _ => None,
    });
    let press = json!({"thread": out.thread, "id": card, "option": "reject-once", "text": "파일 말고 답으로"});
    assert!(event(&mut runtime, "desk_approval", press));
    ends(&mut runtime, work, TurnOutcome::Cancelled);
    let [goes_on] = &sends(&received)[..] else {
        panic!("the turn that goes on, and no one told");
    };
    assert_eq!(goes_on.thread, work.thread);
    answers(&mut runtime, goes_on, "답으로 드려요.");
    let [told] = &sends(&received)[..] else {
        panic!("told once");
    };
    assert!(told.text.contains("답으로 드려요."), "{}", told.text);
}

/// A called bot signed out keeps its call for when it is signed in, for as
/// long as one waits for a seat; past that the lead goes on without it.
#[test]
fn a_signed_out_bot_s_call_waits_five_minutes_and_ends() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, received) = bots(root.path());
    let out = called(&mut runtime, &received, &["b1"]);
    let work = &out.works[0];
    let seat = seat_of(&runtime, work.thread);
    runtime.desk_report(Report::Seat(
        seat,
        SeatReport::OpenFailed {
            // Another account than its lead's, which can still run.
            adapter: AdapterId::CODEX,
            error: hide_desk::session::OpenError::Login,
            turn: work.tag,
        },
    ));
    let line = runtime.desk.threads.line(work.thread).unwrap();
    assert!(line.held() && line.queued == 1);
    let body = runtime.desk.threads.body(work.thread).unwrap();
    assert!(body.queued[0].call.is_some(), "still the lead's call");
    assert!(!runtime.tick_desk_results(1_000));
    assert!(!runtime.tick_desk_results(2_000));
    assert!(sends(&received).is_empty());
    assert!(runtime.tick_desk_results(1_000 + crate::runtime::automations::SEAT_WAIT_MS));
    let [told] = &sends(&received)[..] else {
        panic!("told once");
    };
    assert!(told.text.contains("agent_unavailable"), "{}", told.text);
    let items = runtime.test_thread_items(out.thread).unwrap();
    assert!(items.iter().any(|item| matches!(item,
        DeskItem::Notice { notice: DeskNotice::BotHeld, detail: Some(bot), .. } if bot == "b1")));
    answers(&mut runtime, told, "마케팅은 로그인이 필요해요.");
    assert!(talk(&runtime, out.thread).ended.is_some());
}

/// A thread Hide leads in which b1 answered a call, and its seat's number.
fn rested(runtime: &mut Runtime, received: &Receiver<Order>) -> (u64, u64) {
    let out = called(runtime, received, &["b1"]);
    answers(runtime, &out.works[0], "공지 끝.");
    let told = sent(received);
    answers(runtime, &told, "다 됐어요.");
    (out.thread, out.works[0].thread)
}

/// The operator writes on in thread `thread`, whose lead calls b1 again.
fn calls_again(runtime: &mut Runtime, received: &Receiver<Order>, thread: u64) {
    let again = json!({"send": {"thread": thread, "text": "한 번 더 봐 줘"}});
    call(runtime, again).unwrap();
    let post = sent(received);
    assert_eq!(post.thread, thread);
    let seat = seat_of(runtime, thread);
    let lead = caller_in(runtime, seat);
    run(runtime, &lead, &calling("b1", "봐 주세요", "again", None)).unwrap();
    said(runtime, seat, post.tag, "");
}

/// A called bot that failed and is tried again is waited for once more: the
/// other's answer wakes no one until it has said its own, and the lead is told
/// of both, once.
#[test]
fn a_bot_tried_again_is_waited_for_and_heard() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, received) = bots(root.path());
    let out = called(&mut runtime, &received, &["b1", "b2"]);
    let why = TurnOutcome::Failed(Some("API Error: 529".into()));
    ends(&mut runtime, &out.works[0], why);
    call(&mut runtime, json!({"retry": {"thread": out.thread}})).unwrap();
    runtime.desk_dispatch();
    let again = sent(&received);
    assert_eq!(again.thread, out.works[0].thread);
    answers(&mut runtime, &out.works[1], "점검 끝.");
    assert!(sends(&received).is_empty(), "the lead waits for it");
    answers(&mut runtime, &again, "공지 끝.");
    let [told] = &sends(&received)[..] else {
        panic!("told once");
    };
    assert!(!told.text.contains("No answer"), "{}", told.text);
    for answer in ["공지 끝.", "점검 끝."] {
        assert_eq!(told.text.matches(answer).count(), 1, "{}", told.text);
    }
    answers(&mut runtime, told, "둘 다 끝났어요.");
    assert!(talk(&runtime, out.thread).ended.is_some());
}

/// So is one tried again after its lead went on without it: the talk goes on
/// for it, and what the lead says then is the newest conclusion.
#[test]
fn a_bot_tried_again_after_the_conclusion_is_heard_too() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, received) = bots(root.path());
    let out = called(&mut runtime, &received, &["b1"]);
    let why = TurnOutcome::Failed(Some("API Error: 529".into()));
    ends(&mut runtime, &out.works[0], why);
    let told = sent(&received);
    answers(&mut runtime, &told, "마케팅은 답이 없어요.");
    let first = talk(&runtime, out.thread).ended;
    assert!(first.is_some());
    runtime
        .desk_thread_retry(out.works[0].thread, None, None)
        .unwrap();
    runtime.desk_dispatch();
    let again = sent(&received);
    assert_eq!(state(&runtime, out.thread), DeskThreadState::Thinking);
    let goes_on = talk(&runtime, out.thread);
    assert!(goes_on.ended.is_none(), "no conclusion stands meanwhile");
    answers(&mut runtime, &again, "공지 끝.");
    let [told] = &sends(&received)[..] else {
        panic!("told once");
    };
    assert!(told.text.contains("공지 끝."), "{}", told.text);
    answers(&mut runtime, told, "공지도 끝났어요.");
    let over = talk(&runtime, out.thread);
    assert!(over.ended > first && over.round.is_none());
}

/// A bot that called its lead back answered with that call: the words its turn
/// ends on after it stand in the thread and wake the lead no second time.
#[test]
fn a_bot_that_called_its_lead_back_is_heard_once() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, received) = bots(root.path());
    let out = called(&mut runtime, &received, &["b1"]);
    let guest = seat_of(&runtime, out.works[0].thread);
    let guest = caller_in(&mut runtime, guest);
    run(&mut runtime, &guest, &calling("hide", "톤은요?", "x", None)).unwrap();
    let asked = sent(&received);
    assert!(asked.text.contains("톤은요?"), "{}", asked.text);
    answers(&mut runtime, &out.works[0], "톤을 물어봤어요.");
    answers(&mut runtime, &asked, "짧은 톤으로 갈게요.");
    assert!(sends(&received).is_empty(), "heard once");
    assert!(talk(&runtime, out.thread).ended.is_some());
}

/// A Hide from before rounds wrote a talk that goes on and not that its lead
/// waits. The start after the update makes that so for a bot still on its
/// call, and for none that rests; the lead hears its answer and concludes.
#[test]
fn a_call_a_hide_from_before_rounds_left_out_is_told_the_lead() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, received) = bots(root.path());
    let out = called(&mut runtime, &received, &["b1"]);
    let before = |runtime: &mut Runtime| {
        let line = runtime.desk.threads.line_mut(out.thread).unwrap();
        line.talk.as_mut().unwrap().round = None;
        runtime.desk.threads.line_changed(out.thread);
        runtime.desk.threads.test_saved();
    };
    before(&mut runtime);
    runtime.desk_talk_settle_start();
    assert!(talk(&runtime, out.thread).waits());
    // One that answers with no start between is heard all the same.
    before(&mut runtime);
    answers(&mut runtime, &out.works[0], "공지 끝.");
    let [told] = &sends(&received)[..] else {
        panic!("told once");
    };
    assert!(told.text.contains("공지 끝."), "{}", told.text);
    ends(
        &mut runtime,
        told,
        TurnOutcome::Failed(Some("API Error: 529".into())),
    );
    before(&mut runtime);
    runtime.desk_talk_settle_start();
    assert!(
        talk(&runtime, out.thread).round.is_none(),
        "a bot at rest is waited for by no one"
    );
}

/// ■ stands on a thread whose lead rests while a bot it called waits for a
/// seat another thread holds, and its press takes the call back.
#[test]
fn a_thread_whose_called_bot_waits_for_a_seat_can_be_stopped() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, received) = bots(root.path());
    runtime.desk.stored.settings.threads_cap = Some(1);
    for text in ["1.6 준비 어때?", "다른 일"] {
        call(&mut runtime, json!({"send": {"text": text}})).unwrap();
    }
    let post = sent(&received);
    let seat = seat_of(&runtime, post.thread);
    let lead = caller_in(&mut runtime, seat);
    run(&mut runtime, &lead, &calling("b1", "봐 줘", "1", None)).unwrap();
    said(&mut runtime, seat, post.tag, "물어볼게요.");
    let other = sent(&received);
    assert_ne!(other.thread, post.thread);
    assert_eq!(page(&mut runtime, post.thread)["row"]["answering"], true);
    stop(&mut runtime, Some(post.thread));
    let row = page(&mut runtime, post.thread)["row"].clone();
    assert!(row.get("answering").is_none(), "{row}");
    answers(&mut runtime, &other, "끝.");
    assert!(
        sends(&received)
            .iter()
            .all(|send| send.thread != post.thread)
    );
}

/// A lead that is held with as many messages waiting as its line takes is told
/// once there is room, and nothing of the telling is kept until then.
#[test]
fn a_lead_whose_line_is_full_is_told_once_it_has_room() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, received) = bots(root.path());
    let out = called(&mut runtime, &received, &["b1"]);
    let held = |runtime: &mut Runtime, waiting: usize| {
        let (line, body) = runtime.desk.threads.parts_mut(out.thread).unwrap();
        line.stopped = Some(crate::desk::thread_store::ThreadStopped::Process);
        body.queued = (0..waiting as u64)
            .map(|n| {
                serde_json::from_value(
                    json!({"id": 1_000 + n, "text": "또", "at_ms": 1, "mentions": []}),
                )
                .unwrap()
            })
            .collect();
        runtime.desk.threads.changed(out.thread);
        runtime.desk_dispatch();
    };
    held(&mut runtime, crate::model::DESK_QUEUED_MAX);
    answers(&mut runtime, &out.works[0], "공지 끝.");
    assert!(sends(&received).is_empty());
    let round = talk(&runtime, out.thread).round.unwrap();
    assert!(round.told.is_none() && !round.waits());
    held(&mut runtime, 1);
    let told = talk(&runtime, out.thread).round.unwrap().told;
    let body = runtime.desk.threads.body(out.thread).unwrap();
    assert_eq!(told, body.queued.last().map(|message| message.id));
}

/// A call stands in the thread already, so the box lists it among what waits
/// only while ■ holds the line and the operator may let it go.
#[test]
fn a_call_that_waits_in_the_lead_s_line_stands_in_the_thread_alone() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, received) = bots(root.path());
    let (_, _, room) = room_turn(&mut runtime, &received, "공지 맞춰 줘");
    let opened = run(&mut runtime, &room, &calling("b1", "공지 한 줄", "1", None)).unwrap();
    let thread = opened["thread"].as_u64().unwrap();
    let work = sent(&received);
    assert_eq!(work.thread, thread);
    let more = calling("b1", "영문도", "2", Some(thread));
    run(&mut runtime, &room, &more).unwrap();
    let now = page(&mut runtime, thread);
    assert_eq!(now["queued"], json!([]));
    assert!(now["items"].to_string().contains("영문도"));
    stop(&mut runtime, Some(thread));
    ends(&mut runtime, &work, TurnOutcome::Cancelled);
    let held = page(&mut runtime, thread);
    assert_eq!(held["queued"].as_array().map(Vec::len), Some(1), "{held}");
}

/// A bot's words leave memory while it rests, as at a start, and with an end
/// of Hide so do those of the thread it is owed a call from. It is handed that
/// call once both are read in, whichever comes first, and the thread waits
/// meanwhile.
#[test]
fn a_bot_called_after_a_start_is_handed_its_call_once_its_words_are_read() {
    use std::sync::{Arc, Mutex, mpsc};
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, received) = bots(root.path());
    let (thread, seat) = rested(&mut runtime, &received);
    drop((runtime, received));
    let (mut runtime, received) = started(root.path());
    assert!(runtime.desk.threads.body(seat).is_none());
    calls_again(&mut runtime, &received, thread);
    runtime.desk.threads.test_saved();
    drop((runtime, received));
    let (mut runtime, received) = started(root.path());
    for number in [thread, seat] {
        runtime.desk.threads.drop_body(number);
    }
    let (tell, read) = mpsc::channel();
    let notifier = crate::handle::ChangeNotifier::announcing(move || {
        let _ = tell.send(());
    });
    let core = Arc::new(Mutex::new(runtime));
    let lock = || core.lock().unwrap();
    lock().hand_test_desk(Arc::downgrade(&core), notifier);
    lock().desk_dispatch();
    // Two reads are all it takes. Were one let go again for the other, each
    // read would ask for the next without end.
    let work = (0..20).find_map(|_| {
        // The room hears of the result from before too.
        let sent = sends(&received).into_iter();
        let work = sent.rev().find(|send| send.thread == seat);
        if work.is_none() {
            assert_ne!(state(&lock(), thread), DeskThreadState::Done);
            read.recv_timeout(std::time::Duration::from_secs(5))
                .expect("its words read in");
        }
        work
    });
    let work = work.expect("both read in, and neither let go for the other");
    assert!(work.text.contains("봐 주세요"), "{}", work.text);
}

/// Where a called bot's words cannot be read, its call ends as one of a bot
/// whose agent cannot run.
#[test]
fn a_bot_whose_words_cannot_be_read_holds_no_one_up() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, received) = bots(root.path());
    let (thread, seat) = rested(&mut runtime, &received);
    runtime.desk.threads.test_saved();
    runtime.desk.threads.drop_body(seat);
    calls_again(&mut runtime, &received, thread);
    assert_eq!(page(&mut runtime, thread)["row"]["answering"], true);
    runtime.desk_owed_body_read(seat, Err("is broken".into()));
    assert!(sends(&received).is_empty());
    runtime.tick_desk_results(1_000);
    runtime.tick_desk_results(1_000 + crate::runtime::automations::SEAT_WAIT_MS);
    let told = sends(&received)
        .into_iter()
        .find(|send| send.thread == thread);
    let told = told.expect("the lead goes on without it");
    assert!(told.text.contains("agent_unavailable"), "{}", told.text);
}

/// `다시 시도` on a lead that failed on what it was told tells it again.
#[test]
fn a_lead_that_failed_on_the_answers_is_told_them_again() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, received) = bots(root.path());
    let out = called(&mut runtime, &received, &["b1", "b2"]);
    answers(&mut runtime, &out.works[0], "공지 끝.");
    answers(&mut runtime, &out.works[1], "점검 끝.");
    let told = sent(&received);
    let why = TurnOutcome::Failed(Some("API Error: 529".into()));
    ends(&mut runtime, &told, why);
    assert!(sends(&received).is_empty());
    call(&mut runtime, json!({"retry": {"thread": out.thread}})).unwrap();
    let [again] = &sends(&received)[..] else {
        panic!("told again");
    };
    assert_eq!(again.text, told.text);
    answers(&mut runtime, again, "둘 다 끝났어요.");
    assert!(talk(&runtime, out.thread).ended.is_some());
}

/// M2: `@마케팅 @개발` in a room opens one thread the room's own bot leads,
/// told whom to hand the work to; what it says while they work stays there,
/// and its conclusion is the one answer in the room, under its own name.
#[test]
fn several_bots_named_in_a_room_are_the_room_bot_s_to_hand_out_and_answer_for() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, received) = bots(root.path());
    runtime.desk.bots.list.bots[0].talk_limit = Some(0);
    for to in [json!(["b1", "b2"]), json!(["hide", "b2", "b1", "b2"])] {
        let named = json!({"send": {"bot": "hide", "start": "new", "text": "@마케팅 @개발 1.6 준비 어때?", "intent": to.to_string(), "to": to}});
        call(&mut runtime, named).unwrap();
        let out = calls(&mut runtime, &received, &["b1", "b2"]);
        let line = runtime.desk.threads.line(out.thread).unwrap();
        assert_eq!((line.lead.as_deref(), line.caller()), (None, None));
        let room = line.origin.unwrap().conversation;
        runtime.tick_desk_results(u64::MAX);
        let copies = |runtime: &Runtime| {
            let items = runtime.test_thread_items(room).unwrap();
            let copies = items.into_iter().filter_map(|item| match item {
                DeskItem::Reply {
                    bot,
                    text,
                    told_threads,
                    state: DeskReplyState::Done,
                    ..
                } if told_threads == [out.thread] => Some((bot, text)),
                _ => None,
            });
            copies.collect::<Vec<_>>()
        };
        assert_eq!(copies(&runtime), [], "its first words are a step");
        answers(&mut runtime, &out.works[0], "공지 끝.");
        answers(&mut runtime, &out.works[1], "점검 끝.");
        let told = sent(&received);
        answers(&mut runtime, &told, "내보낼 수 있어요.");
        let answer = (Some("hide".to_owned()), "내보낼 수 있어요.".to_owned());
        assert_eq!(copies(&runtime), std::slice::from_ref(&answer));
        runtime.tick_desk_results(u64::MAX);
        assert_eq!(copies(&runtime), [answer], "once");
        assert!(
            sends(&received).is_empty(),
            "the room's bot is woken by none"
        );
        assert_eq!(words(&runtime, out.thread).len(), 4);
    }
}

/// The person's message that names several bots in a thread goes to its lead
/// alone, with whom to hand it to; one that names one bot goes to that bot.
#[test]
fn several_bots_named_in_a_thread_are_its_lead_s_to_hand_out() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, received) = bots(root.path());
    call(&mut runtime, json!({"send": {"text": "1.6 정리해 줘"}})).unwrap();
    let post = sent(&received);
    let thread = post.thread;
    answers(&mut runtime, &post, "정리했어요.");
    let both =
        json!({"send": {"thread": thread, "text": "@마케팅 @개발 봐 줘", "to": ["b1", "b2"]}});
    call(&mut runtime, both).unwrap();
    let [lead] = &sends(&received)[..] else {
        panic!("the lead alone");
    };
    assert_eq!(lead.thread, thread);
    for part in [
        "@마케팅 @개발 봐 줘",
        "마케팅 (`b1`) and 개발 (`b2`)",
        "hide thread call <id>",
    ] {
        assert!(lead.text.contains(part), "{part}: {}", lead.text);
    }
    assert_eq!(
        runtime.desk.threads.line(thread).unwrap().guests().count(),
        0
    );
    answers(&mut runtime, lead, "");
    let one = json!({"send": {"thread": thread, "text": "@개발 봐 줘", "to": ["b2"]}});
    call(&mut runtime, one).unwrap();
    let dev = sent(&received);
    assert_ne!(dev.thread, thread);
    answers(&mut runtime, &dev, "봤어요.");
    assert!(
        sends(&received).is_empty(),
        "it answers the person, not the lead"
    );
}

/// What ends a call is said once, whatever comes after: its bot's later
/// words join the thread and change nothing of the round.
#[test]
fn a_call_ends_once() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, received) = bots(root.path());
    let out = called(&mut runtime, &received, &["b1", "b2"]);
    answers(&mut runtime, &out.works[0], "공지 끝.");
    let round = || talk(&runtime, out.thread).round.unwrap();
    let ended = round().calls[0].clone();
    assert!(matches!(ended.end, Some(CallEnd::Said { .. })));
    let item = ended.item;
    let why = CallEnd::Nothing {
        why: "failed".into(),
    };
    assert!(!runtime.desk_call_ends(out.thread, item, Some(why.clone())));
    assert!(!runtime.desk_call_over(out.thread, "b1", why));
    assert_eq!(talk(&runtime, out.thread).round.unwrap().calls[0], ended);
}
