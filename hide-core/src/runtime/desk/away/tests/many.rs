//! A thread whose lead has several bots at work, some of them of another
//! device (mission-194): its calls end and it is told of them once, whichever
//! device each bot, or the lead, is on.

use super::*;

/// A thread Hide leads on the MacBook, whose turn on `text` called 빌드 on the
/// Mac mini and the MacBook's own 마케팅, and ended: the thread, and the turn
/// of each.
fn two_called(pair: &Pair) -> (u64, Send, Send) {
    let text = json!({"send": {"bot": "hide", "text": "1.6 준비 어때?"}});
    pair.mac.call(text).unwrap();
    let post = pair.mac.sent();
    let (seat, lead) = pair.mac.opened(&post);
    for call in [
        calling(Some(MINI), "b1", "빌드 봐 줘", "build"),
        calling(None, "b1", "공지 봐 줘", "note"),
    ] {
        pair.mac.runs(&lead, &call).unwrap();
    }
    pair.mac.ends(seat, &post, "", TurnOutcome::Done);
    pair.carry();
    (post.thread, pair.mini.sent(), pair.mac.sent())
}

/// A question of a called bot there is its lead's to ask (M4): it stands as
/// the bot's words, not as a card, waits at its seat no more, and the lead is
/// told it with the bot's answer and the other bot's.
#[test]
fn a_called_bot_s_question_there_goes_to_the_lead_with_its_answer() {
    let pair = Pair::start();
    let (thread, build_turn, note) = two_called(&pair);
    assert!(
        build_turn.text.contains("who leads this thread"),
        "{}",
        build_turn.text
    );
    let (seat, caller) = pair.mini.opened(&build_turn);
    pair.carry();
    pair.mini
        .asks_person(&caller, "어느 폴더를 지울까요?", &["11월", "12월"], None)
        .unwrap();
    pair.carry();
    let items = pair.mac.items(thread);
    assert_eq!(questions(&items), [], "no card of its own");
    assert_eq!(
        replies(&items).last().unwrap(),
        &(
            Some(build()),
            "어느 폴더를 지울까요?\n- 11월\n- 12월".to_owned(),
            DeskReplyState::Done
        )
    );
    assert!(
        pair.mini.hidden()[0].ask.is_none(),
        "it waits there no more"
    );
    pair.mini.ends(seat, &build_turn, "", TurnOutcome::Done);
    pair.carry();
    assert_eq!(pair.mac.turns(), 0, "the other still works");
    let (seat, _) = pair.mac.opened(&note);
    pair.mac.ends(seat, &note, "공지 끝.", TurnOutcome::Done);
    let told = pair.mac.sent();
    assert_eq!(told.thread, thread);
    for part in ["어느 폴더를 지울까요?", "공지 끝.", "b1 --device mac-mini"] {
        assert!(told.text.contains(part), "{part}: {}", told.text);
    }
    assert_eq!(pair.mac.turns(), 0, "once");
    let (seat, _) = pair.mac.opened(&told);
    pair.mac
        .ends(seat, &told, "지울 폴더만 정하면 돼요.", TurnOutcome::Done);
    assert!(pair.mac.line(thread).talk.unwrap().ended.is_some());
    assert_eq!(pair.carry(), []);
}

/// A called bot whose device goes away holds no one up past five minutes,
/// whether it had begun or its message never went: the lead is told without
/// it, the work there is stopped once the two meet again, and a shorter gap
/// changes nothing.
#[test]
fn a_device_away_for_five_minutes_ends_its_call() {
    use crate::runtime::automations::SEAT_WAIT_MS;
    for begun in [true, false] {
        let pair = Pair::start();
        let text = json!({"send": {"bot": "hide", "text": "1.6 준비 어때?"}});
        pair.mac.call(text).unwrap();
        let post = pair.mac.sent();
        let (seat, lead) = pair.mac.opened(&post);
        let called = calling(Some(MINI), "b1", "빌드 봐 줘", "build");
        pair.mac.runs(&lead, &called).unwrap();
        pair.mac.ends(seat, &post, "", TurnOutcome::Done);
        let there = begun.then(|| {
            pair.carry();
            let turn = pair.mini.sent();
            let (seat, _) = pair.mini.opened(&turn);
            pair.carry();
            (seat, turn)
        });
        let tick = |now: u64| pair.mac.with(|runtime| runtime.tick_desk_results(now));
        pair.paired(true, false, true);
        tick(1_000);
        pair.paired(true, true, true);
        tick(2_000);
        pair.paired(true, false, true);
        tick(3_000);
        tick(1_000 + SEAT_WAIT_MS);
        assert_eq!(pair.mac.turns(), 0, "begun: {begun}: a shorter gap");
        tick(3_000 + SEAT_WAIT_MS);
        let told = pair.mac.sent();
        assert!(told.text.contains("machine_unavailable"), "{}", told.text);
        let used = pair.mac.line(post.thread).talk.unwrap().used;
        assert_eq!(used, u32::from(begun), "what reached no one costs nothing");
        let (seat, _) = pair.mac.opened(&told);
        pair.mac
            .ends(seat, &told, "빌드는 확인 못 했어요.", TurnOutcome::Done);
        assert!(pair.mac.line(post.thread).talk.unwrap().ended.is_some());

        pair.paired(true, true, true);
        pair.carry();
        if let Some((seat, turn)) = there {
            assert!(pair.mini.answers().1, "told to stop");
            pair.mini.ends(seat, &turn, "", TurnOutcome::Cancelled);
            pair.carry();
        }
        assert_eq!(pair.mini.turns(), 0);
        assert_eq!(pair.mac.turns(), 0, "begun: {begun}: told once");
        assert_eq!(pair.mac.row(post.thread).state, DeskThreadState::Done);
    }
}

/// A bot of another device that leads a thread is told of its calls the same
/// way, in one message across the two, and its turn is the conclusion.
#[test]
fn a_lead_of_another_device_is_told_of_its_calls_once() {
    let pair = Pair::start();
    pair.mini
        .call(json!({"bot_create": {"name": "시험"}}))
        .unwrap();
    pair.carry();
    let (thread, turn, seat, lead) = pair.at_work("내보내도 돼?");
    let hide = calling(Some(MAC), "hide", "공지 됐어?", "note");
    pair.mini.runs(&lead, &hide).unwrap();
    let test = calling(None, "b2", "시험 돌려 줘", "test");
    assert_eq!(pair.mini.runs(&lead, &test).unwrap()["waiting"], 2);
    pair.mini.ends(seat, &turn, "", TurnOutcome::Done);
    pair.carry();
    let (note, test) = (pair.mac.sent(), pair.mini.sent());
    let (at, _) = pair.mac.opened(&note);
    pair.mac.ends(at, &note, "공지 끝.", TurnOutcome::Done);
    pair.carry();
    assert_eq!(pair.mini.turns(), 0, "the other still works");
    let (at, _) = pair.mini.opened(&test);
    pair.mini.ends(at, &test, "시험 통과.", TurnOutcome::Done);
    pair.carry();
    let told = pair.mini.sent();
    for part in ["공지 끝.", "시험 통과.", "only the conclusion, short"] {
        assert!(told.text.contains(part), "{part}: {}", told.text);
    }
    assert_eq!(pair.mini.turns(), 0, "once");
    pair.mini
        .ends(seat, &told, "내보내도 돼요.", TurnOutcome::Done);
    pair.carry();
    let line = pair.mac.line(thread);
    assert!(line.talk.unwrap().ended.is_some());
    assert_eq!(line.in_room.unwrap().answers.len(), 1);
}

/// `@빌드 @마케팅` in Hide's room, one of another device: its own bot leads,
/// and is told to call each as it is called from here.
#[test]
fn bots_of_two_devices_named_together_are_the_room_bot_s_to_hand_out() {
    let pair = Pair::start();
    let both = json!({"send": {"bot": "hide", "text": "준비 어때?", "to": [build(), "b1"]}});
    pair.mac.call(both).unwrap();
    let post = pair.mac.sent();
    assert_eq!(pair.mac.line(post.thread).lead, None);
    for part in ["빌드 (`b1 --device mac-mini`)", "마케팅 (`b1`)"] {
        assert!(post.text.contains(part), "{part}: {}", post.text);
    }
    assert_eq!(pair.carry(), [], "nothing goes before the lead calls");
    pair.paired(true, false, true);
    let refused = pair
        .mac
        .call(json!({"send": {"bot": "hide", "text": "준비 어때?", "to": [build(), "b1"]}}));
    assert_eq!(refused, Err("machine_unavailable".into()));
}

/// What Hide AI reads as a question in a called bot's answer from there is
/// its lead's to ask on (M4), so the thread asks the operator nothing by it.
#[test]
fn a_called_bot_s_words_from_there_ask_the_operator_nothing() {
    let pair = Pair::start();
    let (thread, build_turn, _) = two_called(&pair);
    let (seat, _) = pair.mini.opened(&build_turn);
    let words = "빌드는 됐어요. 어느 폴더를 지울까요?";
    pair.mini.ends(seat, &build_turn, words, TurnOutcome::Done);
    pair.carry();
    let question = crate::labels::analysis::LabelEnd::Question;
    pair.mac
        .with(|runtime| runtime.test_thread_judged(thread, question));
    assert!(!pair.mac.line(thread).asks());
}
