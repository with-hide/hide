//! A gap in the connection, and a start of either Hide: what goes on goes on
//! by itself, and a person is asked only about work that went.

use hide_holder_protocol::room;

use super::super::super::take_over::tests::{Beside, answers, asks, ended, room_at_work, words};
use super::*;

/// The messages waiting to go to the Mac mini's bots.
fn said_out(pair: &Pair) -> Vec<(String, String)> {
    pair.mac
        .outbox(&mini_key())
        .messages
        .into_iter()
        .filter_map(|message| match message {
            CoreMessage::BotSaid { id, said, .. } => Some((id, said.prompt)),
            _ => None,
        })
        .collect()
}

fn lost_out(pair: &Pair) -> Vec<CoreMessage> {
    pair.mini
        .outbox(&mac_key())
        .messages
        .into_iter()
        .filter(|message| matches!(message, CoreMessage::BotLost { .. }))
        .collect()
}

/// The person presses answer `at` of the one question that waits.
fn presses(pair: &Pair, thread: u64, at: usize) -> Result<Value, String> {
    let cards = questions(&pair.mac.items(thread));
    let [(card, _, choices)] = cards.as_slice() else {
        panic!("one question: {cards:?}");
    };
    pair.mac.call(
        json!({"send": {"thread": thread, "text": choices[at], "ask": card,
        "way": "choice"}}),
    )
}

/// The Mac mini's Hide starts again, and the two are connected once its core
/// is told so.
fn mini_restarts(pair: &mut Pair) {
    pair.paired(true, false, true);
    pair.mini.restart();
    pair.paired(true, true, true);
}

/// PRD 화면 4: the thread says which device it waits for and nothing else.
/// A card, a question and a reply that came meanwhile wait there and stand
/// here once connected; a card that stands takes no answer until then, and a
/// message written meanwhile goes by itself, once.
#[test]
fn what_came_while_the_two_were_apart_stands_once_they_are_connected() {
    let pair = Pair::start();
    let (thread, turn, seat, caller) = pair.at_work("1.6 빌드 다시 돌려 줘");
    pair.mini.asks(seat, 1, "rm -rf a");
    pair.carry();
    pair.paired(true, false, true);
    let row = pair.mac.row(thread);
    assert_eq!(row.reconnecting.as_ref().unwrap().device, "맥미니");
    let items = pair.mac.items(thread);
    let card = approvals(&items)[0].0;
    assert_eq!(
        pair.mac
            .call(json!({"approval": {"thread": thread, "id": card, "option": "allow-once"}})),
        Err("machine_unavailable".into())
    );
    pair.mini.asks(seat, 2, "rm -rf b");
    pair.mini
        .asks_person(&caller, "크기도 볼까요?", &["네"], None)
        .unwrap();
    assert_eq!(pair.carry(), []);
    assert_eq!(pair.mac.items(thread), items, "nothing of the gap itself");

    pair.paired(true, true, true);
    assert_eq!(pair.mac.row(thread).reconnecting, None);
    pair.carry();
    let stand = approvals(&pair.mac.items(thread));
    assert_eq!(
        stand
            .iter()
            .map(|(_, command, state)| (command.as_str(), *state))
            .collect::<Vec<_>>(),
        [
            ("rm -rf a", DeskApprovalState::Waiting),
            ("rm -rf b", DeskApprovalState::Waiting)
        ]
    );
    assert_eq!(questions(&pair.mac.items(thread))[0].1, "크기도 볼까요?");

    // Its turn ends while apart, and the person writes meanwhile.
    pair.paired(true, false, true);
    pair.mini.ends(seat, &turn, "다 됐어요.", TurnOutcome::Done);
    pair.mac
        .call(json!({"send": {"thread": thread, "text": "@빌드 고마워", "to": [build()]}}))
        .unwrap();
    assert!(pair.mac.row(thread).reconnecting.is_some());
    assert_eq!(pair.mini.turns(), 0);
    pair.paired(true, true, true);
    pair.carry();
    assert_eq!(
        replies(&pair.mac.items(thread)).last().unwrap().1,
        "다 됐어요."
    );
    assert_eq!(pair.mini.turns(), 1, "the message, once");
    assert_eq!(pair.carry(), []);
}

/// PRD 화면 5: the Mac mini stopped in the middle of a turn. The person is
/// asked once in the caller's 내 차례; nothing starts by itself; and
/// `이어서 시키기` hands the same message again, once, saying what became of
/// it, so a call keeps its place in its talk. What waited there behind it
/// goes on silently.
#[test]
fn work_that_went_with_a_restart_is_asked_about_once_and_goes_on_when_told() {
    let mut pair = Pair::start();
    pair.mac
        .call(json!({"send": {"text": "빌드 알아봐 줘", "source": "conversation"}}))
        .unwrap();
    let room = pair.mac.sent();
    let (room_seat, caller) = pair.mac.opened(&room);
    let thread = pair
        .mac
        .runs(&caller, &calling(Some(MINI), "b1", "1.6 돌려 줘", "run"))
        .unwrap()["thread"]
        .as_u64()
        .unwrap();
    pair.mac.ends(room_seat, &room, "", TurnOutcome::Done);
    pair.carry();
    let turn = pair.mini.sent();
    let (seat, _) = pair.mini.opened(&turn);
    pair.mini.asks(seat, 1, "make release");
    pair.carry();

    mini_restarts(&mut pair);
    let lost = lost_out(&pair);
    assert_eq!(lost.len(), 1);
    pair.carry();
    assert_eq!(
        Pair::hand(&pair.mac, &mini_key(), &lost[0]).unwrap(),
        CoreMessage::BotTaken {
            id: lost[0].bot_message_id().unwrap().into()
        }
    );
    let items = pair.mac.items(thread);
    assert_eq!(
        approvals(&items)[0].2,
        DeskApprovalState::Closed,
        "its card went with the turn"
    );
    let cards = questions(&items);
    assert_eq!(cards.len(), 1);
    assert_eq!(cards[0].2.len(), 2);
    assert!(items.iter().any(|item| matches!(
        item, DeskItem::Ask { bot, lost: Some(_), .. } if *bot == Some(build())
    )));
    let asks = pair.mac.lines_asking();
    assert_eq!(asks.len(), 1);
    assert!(asks[0].lost.is_some() && !asks[0].more);
    assert_eq!(asks[0].device_bot.as_ref().unwrap().id, build());
    assert_eq!(pair.mini.turns(), 0, "nothing starts by itself");
    assert_eq!(pair.carry(), []);

    presses(&pair, thread, 0).unwrap();
    let card = cards[0].0;
    assert_eq!(
        pair.mac.call(
            json!({"send": {"thread": thread, "text": cards[0].2[0], "ask": card, "way": "choice"}})
        ),
        Err("desk_ask_not_waiting".into())
    );
    let again = said_out(&pair);
    assert_eq!(again.len(), 1);
    assert!(
        again[0].1.contains("This machine stopped while you worked")
            && again[0].1.contains("1.6 돌려 줘"),
        "{}",
        again[0].1
    );
    pair.carry();
    let turn = pair.mini.sent();
    assert_eq!(pair.mini.turns(), 0);
    let (seat, _) = pair.mini.opened(&turn);
    pair.mini.ends(seat, &turn, "다 됐어요.", TurnOutcome::Done);
    pair.carry();
    let talk = pair.mac.line(thread).talk.unwrap();
    assert_eq!(talk.used, 1, "the call it was");
    assert!(talk.ended.is_some(), "and its answer ends the talk");
    assert_eq!(pair.mac.row(thread).state, DeskThreadState::Done);
    assert_eq!(pair.carry(), []);
}

/// The Mac mini's Hide stopped with the message on its disk and before its
/// answer to it crossed, so the MacBook sends it again: that the work went
/// reaches it first, and that the message is there after it. The question
/// about that work stands, and either answer to it ends the wait, whatever
/// is told late again.
#[test]
fn lost_work_is_asked_about_when_the_answer_to_its_message_comes_after_it() {
    for go_on in [true, false] {
        let mut pair = Pair::start();
        let thread = pair.asked_build("1.6 빌드 다시 돌려 줘");
        let said = pair.mac.outbox(&mini_key()).messages;
        assert_eq!(said.len(), 1);
        Pair::hand(&pair.mini, &mac_key(), &said[0]);
        let turn = pair.mini.sent();
        pair.mini.opened(&turn);
        mini_restarts(&mut pair);
        let taken = Pair::hand(&pair.mini, &mac_key(), &said[0]).unwrap();
        assert!(matches!(taken, CoreMessage::BotTaken { .. }));
        let lost = lost_out(&pair);
        assert_eq!(lost.len(), 1);
        Pair::hand(&pair.mac, &mini_key(), &lost[0]);
        Pair::hand(&pair.mac, &mini_key(), &taken);
        assert!(pair.mac.lines_asking()[0].lost.is_some());

        presses(&pair, thread, usize::from(!go_on)).unwrap();
        Pair::hand(&pair.mac, &mini_key(), &lost[0]);
        Pair::hand(&pair.mac, &mini_key(), &taken);
        pair.carry();
        if go_on {
            let turn = pair.mini.sent();
            assert!(
                turn.text.contains("This machine stopped while you worked"),
                "{}",
                turn.text
            );
            let (seat, _) = pair.mini.opened(&turn);
            pair.mini.ends(seat, &turn, "다 됐어요.", TurnOutcome::Done);
            pair.carry();
            assert_eq!(
                replies(&pair.mac.items(thread)).last().unwrap().1,
                "다 됐어요."
            );
        }
        assert_eq!(pair.mini.turns(), 0, "once, or not at all");
        assert_eq!(pair.mac.lines_asking(), []);
        assert_eq!(pair.mac.row(thread).state, DeskThreadState::Done);
        assert_eq!(pair.carry(), []);
    }
}

/// Work told to go on is on its way until its device has it, and is then
/// work as any other: nothing is asked while it runs, a second restart asks
/// about it again, and its reply ends the wait.
#[test]
fn work_that_goes_on_again_is_asked_about_again_only_when_it_went_again() {
    let mut pair = Pair::start();
    let (thread, _, _, _) = pair.at_work("1.6 빌드 다시 돌려 줘");
    let mut works = None;
    for _ in 0..2 {
        mini_restarts(&mut pair);
        pair.carry();
        assert_eq!(pair.mac.lines_asking().len(), 1);
        presses(&pair, thread, 0).unwrap();
        pair.carry();
        assert_eq!(pair.mac.lines_asking(), [], "its device has it");
        let turn = pair.mini.sent();
        let (seat, _) = pair.mini.opened(&turn);
        pair.carry();
        works = Some((seat, turn));
    }
    let (seat, turn) = works.unwrap();
    pair.mini.ends(seat, &turn, "다 됐어요.", TurnOutcome::Done);
    pair.carry();
    assert_eq!(
        replies(&pair.mac.items(thread)).last().unwrap().1,
        "다 됐어요."
    );
    assert_eq!(pair.mac.row(thread).state, DeskThreadState::Done);
    assert_eq!(pair.carry(), []);
}

/// `그만하기` leaves it, and words of the person's own go in its place with
/// what became of the work before them. A message that only waited there goes
/// on by itself, with no question.
#[test]
fn work_that_went_is_left_when_told_and_a_message_that_waited_goes_on() {
    let mut pair = Pair::start();
    let (thread, _, _, _) = pair.at_work("하나");
    pair.mac
        .call(json!({"send": {"thread": thread, "text": "둘"}}))
        .unwrap();
    pair.carry();
    mini_restarts(&mut pair);
    let next = pair.mini.sent();
    assert!(next.text.contains("둘"), "it goes on: {}", next.text);
    pair.carry();
    presses(&pair, thread, 1).unwrap();
    pair.carry();
    assert_eq!(pair.mini.turns(), 0, "그만하기 hands nothing");
    let (seat, _) = pair.mini.opened(&next);
    pair.mini.ends(seat, &next, "둘 했어요.", TurnOutcome::Done);
    pair.carry();
    assert_eq!(pair.mac.row(thread).state, DeskThreadState::Done);

    pair.mac
        .call(json!({"send": {"thread": thread, "text": "셋"}}))
        .unwrap();
    pair.carry();
    let turn = pair.mini.sent();
    pair.mini.opened(&turn);
    mini_restarts(&mut pair);
    pair.carry();
    pair.mac
        .call(json!({"send": {"thread": thread, "text": "처음부터 다시 해 줘"}}))
        .unwrap();
    assert_eq!(questions(&pair.mac.items(thread)), []);
    pair.carry();
    let turn = pair.mini.sent();
    assert!(
        turn.text.contains("This machine stopped while you worked")
            && turn.text.contains("처음부터 다시 해 줘"),
        "{}",
        turn.text
    );
    assert_eq!(pair.mini.turns(), 0);

    // Those words are the message a second loss hands again.
    pair.mini.opened(&turn);
    mini_restarts(&mut pair);
    pair.carry();
    presses(&pair, thread, 0).unwrap();
    pair.carry();
    let turn = pair.mini.sent();
    assert!(
        turn.text.contains("worked on the message below")
            && turn.text.contains("처음부터 다시 해 줘"),
        "{}",
        turn.text
    );
}

/// PRD 화면 4, 5 as they are drawn: the bot answered, and what it left
/// running goes on. The thread is at work with it, waits for the device
/// while it is away, and asks once when a restart took the work; work that
/// ended before the stop, or in it, asks nothing.
#[test]
fn work_left_running_after_the_answer_is_asked_about_only_when_a_restart_took_it() {
    let mut pair = Pair::start();
    let (thread, turn, seat, _) = pair.at_work("1.6 빌드 다시 돌려 줘");
    pair.mini
        .ends(seat, &turn, "시작했어요. 20분쯤 걸려요.", TurnOutcome::Done);
    pair.mini.runs_behind(seat, 1);
    pair.carry();
    assert_eq!(pair.mac.row(thread).state, DeskThreadState::Working);
    pair.paired(true, false, true);
    assert!(pair.mac.row(thread).reconnecting.is_some());
    pair.paired(true, true, true);

    // It ended, and nothing is left to ask about.
    pair.mini.runs_behind(seat, 0);
    pair.carry();
    assert_eq!(pair.mac.row(thread).state, DeskThreadState::Done);
    mini_restarts(&mut pair);
    pair.carry();
    assert_eq!(questions(&pair.mac.items(thread)), []);

    pair.mac
        .call(json!({"send": {"thread": thread, "text": "한 번 더"}}))
        .unwrap();
    pair.carry();
    let turn = pair.mini.sent();
    let (seat, _) = pair.mini.opened(&turn);
    pair.mini
        .ends(seat, &turn, "다시 시작했어요.", TurnOutcome::Done);
    pair.mini.runs_behind(seat, 1);
    pair.carry();
    mini_restarts(&mut pair);
    let lost = lost_out(&pair);
    assert_eq!(lost.len(), 1);
    pair.carry();
    Pair::hand(&pair.mac, &mini_key(), &lost[0]);
    assert_eq!(questions(&pair.mac.items(thread)).len(), 1);
    presses(&pair, thread, 0).unwrap();
    // The same loss read again after its answer asks nothing.
    Pair::hand(&pair.mac, &mini_key(), &lost[0]);
    assert_eq!(questions(&pair.mac.items(thread)), []);
    pair.carry();
    let turn = pair.mini.sent();
    assert!(
        turn.text
            .contains("This machine stopped while work you had left running"),
        "{}",
        turn.text
    );
    assert_eq!(pair.mini.turns(), 0);
    // A second start before anything else has nothing more to tell.
    let (seat, _) = pair.mini.opened(&turn);
    pair.mini.ends(seat, &turn, "끝났어요.", TurnOutcome::Done);
    pair.carry();
    mini_restarts(&mut pair);
    pair.carry();
    assert_eq!(questions(&pair.mac.items(thread)), []);
    assert_eq!(pair.mac.row(thread).state, DeskThreadState::Done);
}

/// The MacBook's Hide stopped between the thread's two files as the person
/// answered: the words have the answer and the line still the question. The
/// next start sends both, so the question waits there no more and the bot
/// hears the answer, once.
#[test]
fn an_answer_a_stop_kept_off_the_line_still_reaches_the_bot() {
    let mut pair = Pair::start();
    let (thread, turn, seat, caller) = pair.at_work("정리해 줘");
    pair.mini
        .asks_person(&caller, "어느 폴더를 지울까요?", &["11월", "12월"], None)
        .unwrap();
    pair.mini.ends(seat, &turn, "", TurnOutcome::Done);
    pair.carry();
    let before = pair.mac.index_now();
    presses(&pair, thread, 1).unwrap();
    pair.mac.index_now();
    pair.mac
        .restart_over(|index| std::fs::write(index, before).unwrap());
    pair.paired(true, true, true);
    pair.carry();
    let next = pair.mini.sent();
    assert!(
        next.text.contains("어느 폴더를 지울까요?") && next.text.contains("12월"),
        "{}",
        next.text
    );
    assert_eq!(pair.mini.turns(), 0, "once");
    assert!(pair.mini.hidden()[0].ask.is_none(), "it waits no more");
    pair.mini
        .ends(seat, &next, "12월 것을 지웠어요.", TurnOutcome::Done);
    pair.carry();
    assert_eq!(pair.mac.row(thread).state, DeskThreadState::Done);
    assert_eq!(questions(&pair.mac.items(thread)), []);
    assert_eq!(pair.carry(), []);
}

/// The MacBook's Hide stopped between the thread's two files as it heard of
/// lost work, so its line does not hold it: told again, it asks, for a
/// message's work and for what a turn left running alike; and once the
/// person decided, told again it asks nothing.
#[test]
fn lost_work_a_stop_kept_off_the_line_is_asked_about_when_told_again() {
    for left_running in [false, true] {
        let mut pair = Pair::start();
        let (thread, turn, seat, _) = pair.at_work("1.6 빌드 다시 돌려 줘");
        if left_running {
            pair.mini
                .ends(seat, &turn, "시작했어요.", TurnOutcome::Done);
            pair.mini.runs_behind(seat, 1);
            pair.carry();
        }
        mini_restarts(&mut pair);
        let lost = lost_out(&pair);
        let before = pair.mac.line(thread).away;
        Pair::hand(&pair.mac, &mini_key(), &lost[0]);
        pair.mac.with(|runtime| {
            let line = runtime.desk.threads.line_mut(thread).unwrap();
            line.away = before;
            line.ask = None;
        });
        assert_eq!(pair.mac.lines_asking(), []);
        let again = Pair::hand(&pair.mac, &mini_key(), &lost[0]);
        assert!(matches!(again, Some(CoreMessage::BotTaken { .. })));
        let lines = pair.mac.lines_asking();
        assert_eq!(lines.len(), 1, "left running: {left_running}");
        assert!(lines[0].lost.is_some());
        pair.mac
            .call(json!({"send": {"thread": thread, "text": "처음부터 해 줘"}}))
            .unwrap();
        Pair::hand(&pair.mac, &mini_key(), &lost[0]);
        assert_eq!(pair.mac.lines_asking(), [], "it is decided");
    }
}

/// A device that tells of lost work over and over under new ids: a seat
/// leaves work running once at a time, so the thread keeps one and asks
/// once, however many came.
#[test]
fn a_device_that_tells_of_lost_work_over_and_over_is_asked_about_once() {
    let pair = Pair::start();
    let (thread, turn, seat, _) = pair.at_work("하나");
    pair.mini.ends(seat, &turn, "했어요.", TurnOutcome::Done);
    pair.carry();
    let name = pair
        .mac
        .line(thread)
        .away_seat(&build())
        .unwrap()
        .seat
        .clone();
    for n in 0..100 {
        let lost = CoreMessage::BotLost {
            id: format!("{name}/1/behind/{n}"),
            seat: name.clone(),
            said: format!("{name}/1"),
        };
        assert!(matches!(
            Pair::hand(&pair.mac, &mini_key(), &lost),
            Some(CoreMessage::BotTaken { .. })
        ));
    }
    assert_eq!(
        pair.mac
            .line(thread)
            .away_seat(&build())
            .unwrap()
            .said
            .len(),
        1
    );
    presses(&pair, thread, 1).unwrap();
    assert_eq!(pair.mac.lines_asking(), []);
    assert_eq!(pair.carry(), []);
}

/// The room's bot hears the answer of the bot it called at once, whatever
/// that left running; what it writes later joins the thread alone.
#[test]
fn an_answer_returns_to_its_room_while_what_it_left_running_goes_on() {
    let pair = Pair::start();
    pair.mac
        .call(json!({"send": {"text": "빌드 알아봐 줘", "source": "conversation"}}))
        .unwrap();
    let room = pair.mac.sent();
    let (room_seat, caller) = pair.mac.opened(&room);
    let thread = pair
        .mac
        .runs(&caller, &calling(Some(MINI), "b1", "돌려 줘", "run"))
        .unwrap()["thread"]
        .as_u64()
        .unwrap();
    pair.mac.ends(room_seat, &room, "", TurnOutcome::Done);
    pair.carry();
    let turn = pair.mini.sent();
    let (seat, _) = pair.mini.opened(&turn);
    pair.mini
        .ends(seat, &turn, "시작했어요.", TurnOutcome::Done);
    pair.mini.runs_behind(seat, 1);
    pair.carry();
    assert_eq!(pair.mac.row(thread).state, DeskThreadState::Working);
    assert!(pair.mac.line(thread).reporting);
    pair.mac.with(|runtime| {
        runtime.tick_desk_results(crate::links::now_ms() + 60 * 60 * 1_000);
    });
    assert!(!pair.mac.line(thread).reporting, "its answer returned");
    assert!(pair.mac.sent().text.contains("시작했어요."));
}

/// ■ and then a restart of the device before it heard the stop: the person
/// stopped that work, so no one is asked about it.
#[test]
fn work_stopped_here_is_asked_about_no_more() {
    let mut pair = Pair::start();
    let (thread, _, _, _) = pair.at_work("오래 걸리는 일");
    pair.mac.call(json!({"stop": {"thread": thread}})).unwrap();
    pair.mini.restart();
    // Its loss reaches the thread before the stop reaches it.
    pair.mini_told(json!("active"), true, true);
    let lost = lost_out(&pair);
    assert_eq!(lost.len(), 1);
    Pair::hand(&pair.mac, &mini_key(), &lost[0]);
    pair.carry();
    assert_eq!(questions(&pair.mac.items(thread)), []);
    assert_eq!(pair.mac.row(thread).state, DeskThreadState::Done);
    assert_eq!(pair.carry(), []);
}

/// A thread holds one question, so one of the bot's own that still waits is
/// answered first, and Hide asks about the lost work after it.
#[test]
fn lost_work_waits_for_the_question_that_stands_first() {
    let mut pair = Pair::start();
    let (thread, _, _, _) = pair.at_work("하나");
    pair.mac.with(|runtime| {
        runtime
            .desk_place_ask(
                thread,
                "먼저 볼까요?",
                &["네".to_owned()],
                None,
                None,
                super::super::super::ask::AskOf::default(),
            )
            .unwrap();
    });
    mini_restarts(&mut pair);
    pair.carry();
    let cards = questions(&pair.mac.items(thread));
    assert_eq!(cards.len(), 1);
    assert_eq!(cards[0].1, "먼저 볼까요?");
    presses(&pair, thread, 0).unwrap();
    assert!(pair.mac.lines_asking()[0].lost.is_some());
    // One that takes its place puts it off again, and no more.
    pair.mac.with(|runtime| {
        runtime
            .desk_place_ask(
                thread,
                "이것부터요?",
                &["네".to_owned()],
                None,
                None,
                super::super::super::ask::AskOf::default(),
            )
            .unwrap();
    });
    assert_eq!(questions(&pair.mac.items(thread))[0].1, "이것부터요?");
    presses(&pair, thread, 0).unwrap();
    assert!(pair.mac.lines_asking()[0].lost.is_some());
}

/// A question the person put away waits for no one, so it does not hold off
/// the one about lost work.
#[test]
fn a_question_put_away_holds_off_no_question_about_lost_work() {
    let mut pair = Pair::start();
    let (thread, _, _, _) = pair.at_work("하나");
    pair.mac.with(|runtime| {
        runtime
            .desk_place_ask(
                thread,
                "크기도 볼까요?",
                &["네".to_owned()],
                None,
                None,
                super::super::super::ask::AskOf::default(),
            )
            .unwrap();
    });
    let id = pair.mac.lines_asking()[0].id.clone();
    pair.mac.with(|runtime| {
        assert!(super::super::super::tests::event(
            runtime,
            "desk_ask_fold",
            json!({"ids": [id], "status": "dismissed"}),
        ));
    });
    assert_eq!(pair.mac.lines_asking(), []);
    assert_eq!(pair.mac.row(thread).state, DeskThreadState::Thinking);
    mini_restarts(&mut pair);
    pair.carry();
    let lines = pair.mac.lines_asking();
    assert_eq!(lines.len(), 1);
    assert!(lines[0].lost.is_some());
    presses(&pair, thread, 0).unwrap();
    pair.carry();
    assert!(pair.mini.sent().text.contains("하나"));
}

/// The Mac mini's Hide starts again beside the room its agent works on in, and
/// then the MacBook's does: no work was lost, so nothing is asked; the card
/// that waited stands as the one ask it was, its answer reaches the agent,
/// and the whole reply comes back once.
#[test]
fn work_in_a_room_goes_on_through_a_restart_of_either_side() {
    let mut pair = Pair::start();
    let (thread, turn, seat, _) = pair.at_work("1.6 돌려 줘");
    let state = pair.mini.root.path().join("state");
    let at = ("r1", turn.thread);
    let (played, prompt) = pair
        .mini
        .with(|runtime| room_at_work(runtime, &state, at, &[], &turn.text));
    played.say(room::Side::Program, &words("보는 중이에요. "));
    played.say(room::Side::Program, &asks(1, "make release"));
    pair.mini.asks(seat, 1, "make release");
    pair.carry();
    let card = approvals(&pair.mac.items(thread));
    assert_eq!(card.len(), 1);

    pair.paired(true, false, true);
    pair.mini.restart();
    let beside = Beside::start(&pair.mini.runtime, &state);
    // Told while the room may still be read.
    pair.paired(true, true, true);
    pair.carry();
    beside.read(&pair.mini.orders);
    pair.carry();
    assert_eq!(approvals(&pair.mac.items(thread)), card);
    pair.mac.restart();
    pair.paired(true, true, true);
    pair.carry();
    let items = pair.mac.items(thread);
    assert_eq!(approvals(&items), card);
    assert_eq!(questions(&items), []);

    let press = json!({"approval": {"thread": thread, "id": card[0].0, "option": "allow-once"}});
    pair.mac.call(press).unwrap();
    pair.carry();
    beside.pump(&pair.mini.orders);
    assert_eq!(played.wait_heard(None, 1), [answers(1, "allow-once")]);
    played.say(room::Side::Program, &words("다 됐어요."));
    played.say(room::Side::Program, &ended(prompt));
    beside.wait(&pair.mini.orders, "the turn to end", |runtime| {
        let line = runtime.desk.threads.line(turn.thread).unwrap();
        line.turn.is_none()
    });
    pair.carry();
    let items = pair.mac.items(thread);
    let whole = "보는 중이에요. 다 됐어요.".to_owned();
    assert_eq!(
        replies(&items),
        [(Some(build()), whole, DeskReplyState::Done)]
    );
    assert_eq!(questions(&items), []);
    assert_eq!(played.heard(Some("session/prompt")).len(), 1);
}

/// The MacBook's own Hide starts again: a card that stood stands, a press
/// that waited goes, and the question about lost work still waits.
#[test]
fn a_restart_here_keeps_the_card_its_press_and_the_question() {
    let mut pair = Pair::start();
    let (thread, _, seat, _) = pair.at_work("지워 줘");
    pair.mini.asks(seat, 1, "rm -rf a");
    pair.mini.asks(seat, 2, "rm -rf b");
    pair.carry();
    pair.mac.restart();
    pair.paired(true, true, true);
    let cards = approvals(&pair.mac.items(thread));
    assert_eq!(cards.len(), 2);
    assert_eq!(pair.mac.lines_asking().len(), 1);
    pair.mac
        .call(json!({"approval": {"thread": thread, "id": cards[0].0, "option": "allow-once"}}))
        .unwrap();
    pair.mac.restart();
    pair.paired(true, true, true);
    pair.mini.answers();
    pair.carry();
    assert_eq!(pair.mini.answers().0.len(), 1);
    let cards = approvals(&pair.mac.items(thread));
    assert_eq!(
        cards.iter().map(|card| card.2).collect::<Vec<_>>(),
        [DeskApprovalState::Allowed, DeskApprovalState::Waiting]
    );
    mini_restarts(&mut pair);
    pair.carry();
    pair.mac.restart();
    pair.paired(true, true, true);
    pair.carry();
    assert_eq!(questions(&pair.mac.items(thread)).len(), 1);
    presses(&pair, thread, 0).unwrap();
    assert_eq!(said_out(&pair).len(), 1);
}

/// ■ while the device is away ends the thread's work here at once, however
/// long the device stays away; it is told once it is back, and what it did
/// meanwhile is no answer any more.
#[test]
fn a_stop_while_the_device_is_away_ends_here_and_reaches_it_later() {
    let pair = Pair::start();
    let (thread, turn, seat, _) = pair.at_work("오래 걸리는 일");
    pair.mini.asks(seat, 1, "make");
    pair.carry();
    pair.paired(true, false, true);
    pair.mac.call(json!({"stop": {"thread": thread}})).unwrap();
    let row = pair.mac.row(thread);
    assert_eq!(row.state, DeskThreadState::Done);
    assert_eq!(row.reconnecting, None);
    assert_eq!(pair.mac.lines_asking(), []);
    let last = replies(&pair.mac.items(thread)).pop().unwrap();
    assert_eq!((last.1.as_str(), last.2), ("", DeskReplyState::Stopped));
    pair.mini.asks(seat, 2, "make install");
    pair.mini.answers();
    pair.paired(true, true, true);
    pair.carry();
    let (answered, stopped) = pair.mini.answers();
    assert!(stopped && answered.len() == 2, "{answered:?}");
    pair.mini
        .ends(seat, &turn, "여기까지요.", TurnOutcome::Cancelled);
    pair.carry();
    let items = pair.mac.items(thread);
    assert_eq!(replies(&items).len(), 1);
    assert_eq!(approvals(&items).len(), 1);
    assert_eq!(pair.mac.lines_asking(), []);
    assert_eq!(pair.carry(), []);
}

/// #4281's verification, 3 of 3: a message written while the other Hide was
/// off reaches it as it starts, its agents still being looked at. That is no
/// refusal: it comes again and starts once the agent is known to run. An
/// agent switched off still refuses it with why.
#[test]
fn a_message_that_comes_while_the_other_hide_starts_waits_for_its_agent() {
    let pair = Pair::start();
    let agent_is = |state: crate::model::DeskAgentState| {
        pair.mini.with(|runtime| {
            runtime.desk_report(Report::Availability(vec![(AdapterId::CLAUDE, state, None)]));
        });
    };
    agent_is(crate::model::DeskAgentState::Checking);
    let thread = pair.asked_build("끝나면 크기도 알려 줘");
    let first = pair.mac.outbox(&mini_key()).messages;
    assert_eq!(Pair::hand(&pair.mini, &mac_key(), &first[0]), None);
    assert_eq!(pair.mini.hidden(), []);
    // Its first agent of several is not known either.
    pair.mini.with(|runtime| {
        for agent in AdapterId::all() {
            runtime
                .desk
                .agents
                .insert(agent, (crate::model::DeskAgentState::Checking, None));
        }
    });
    assert_eq!(Pair::hand(&pair.mini, &mac_key(), &first[0]), None);
    agent_is(crate::model::DeskAgentState::Ready);
    pair.carry();
    let turn = pair.mini.sent();
    assert!(turn.text.contains("끝나면 크기도 알려 줘"));
    let (seat, _) = pair.mini.opened(&turn);
    pair.mini.ends(seat, &turn, "41GB예요.", TurnOutcome::Done);
    pair.carry();
    assert_eq!(replies(&pair.mac.items(thread))[0].1, "41GB예요.");

    // The next to a seat that stands, the same way; then for good.
    agent_is(crate::model::DeskAgentState::Checking);
    pair.mac
        .call(json!({"send": {"thread": thread, "text": "고마워"}}))
        .unwrap();
    let next = pair.mac.outbox(&mini_key()).messages;
    assert_eq!(Pair::hand(&pair.mini, &mac_key(), &next[0]), None);
    agent_is(crate::model::DeskAgentState::CliMissing);
    pair.carry();
    pair.mini.with(|runtime| {
        runtime.tick_desk_results(crate::links::now_ms());
    });
    pair.carry();
    assert!(pair.mac.items(thread).iter().any(|item| matches!(
        item, DeskItem::Notice { notice: DeskNotice::BotRefused, detail: Some(code), .. }
            if code == "agent_not_ready"
    )));
}

/// A Hide that has only started tells its bots only once it takes a message
/// for them: the list is the other machine's word to send at once what this
/// one did not take meanwhile (hided's `peer_core`), and not 30 seconds on.
#[test]
fn a_hide_that_starts_tells_its_bots_once_it_takes_a_message_for_them() {
    let pair = Pair::start();
    let agent_is = |state: crate::model::DeskAgentState| {
        pair.mini.with(|runtime| {
            runtime.desk_report(Report::Availability(vec![(AdapterId::CLAUDE, state, None)]));
        });
    };
    let told = || pair.mini.outbox(&mac_key()).bots;
    agent_is(crate::model::DeskAgentState::Checking);
    assert_eq!(told(), None);
    pair.asked_build("끝나면 크기도 알려 줘");
    let first = pair.mac.outbox(&mini_key()).messages;
    assert_eq!(
        Pair::hand(&pair.mini, &mac_key(), &first[0]),
        None,
        "not taken yet"
    );
    agent_is(crate::model::DeskAgentState::Ready);
    assert!(told().is_some_and(|bots| bots.iter().any(|bot| bot.name == "빌드")));
    // Sent again on each telling of the list, it is the same message: taken
    // once, its turn started once.
    for _ in 0..2 {
        assert!(matches!(
            Pair::hand(&pair.mini, &mac_key(), &first[0]),
            Some(CoreMessage::BotTaken { .. })
        ));
    }
    pair.carry();
    assert!(pair.mini.sent().text.contains("끝나면 크기도 알려 줘"));
    assert_eq!(pair.mini.turns(), 0, "one turn");
}

/// The MacBook's Hide has only started: a call the bot at work there makes
/// for a bot here whose agent is still being looked at is refused as an away
/// device does and costs no count, and words this machine's own guest is
/// owed wait for its agent.
#[test]
fn a_call_that_comes_while_this_hide_starts_costs_nothing() {
    let pair = Pair::start();
    pair.mac
        .call(json!({"send": {"text": "빌드 알아봐 줘", "source": "conversation"}}))
        .unwrap();
    let room = pair.mac.sent();
    let (room_seat, caller) = pair.mac.opened(&room);
    let thread = pair
        .mac
        .runs(&caller, &calling(Some(MINI), "b1", "돌려 줘", "run"))
        .unwrap()["thread"]
        .as_u64()
        .unwrap();
    pair.mac.ends(room_seat, &room, "", TurnOutcome::Done);
    // A person's thread the other bot leads, with a guest of this machine.
    let led = pair.asked_build("같이 봐 줘");
    pair.carry();
    pair.mini.sent();
    let turn = pair.mini.sent();
    let (_, build_caller) = pair.mini.opened(&turn);
    let agent_is = |state: crate::model::DeskAgentState| {
        pair.mac.with(|runtime| {
            runtime.desk_report(Report::Availability(vec![(AdapterId::CLAUDE, state, None)]));
        });
    };
    agent_is(crate::model::DeskAgentState::Checking);
    let back = calling(Some(MAC), "b1", "문구 봐 줘", "copy");
    assert_eq!(
        pair.mini.runs(&build_caller, &back),
        Err("machine_unavailable".into())
    );
    let used = |pair: &Pair, thread: u64| pair.mac.line(thread).talk.map_or(0, |talk| talk.used);
    assert_eq!((used(&pair, led), used(&pair, thread)), (0, 1));
    agent_is(crate::model::DeskAgentState::Ready);
    pair.mini.runs(&build_caller, &back).unwrap();
    assert_eq!(used(&pair, led), 1);
    assert!(pair.mac.sent().text.contains("문구 봐 줘"));

    agent_is(crate::model::DeskAgentState::Checking);
    let guest = pair.mac.line(led).guests().next().unwrap().clone();
    pair.mac.with(|runtime| {
        let line = runtime.desk.threads.line_mut(led).unwrap();
        line.guest_of_mut(&guest.bot).unwrap().owed = vec![guest.read];
        runtime.desk_talk_hand_owed();
    });
    assert_eq!(
        pair.mac.line(led).guests().next().unwrap().clone().owed,
        [guest.read]
    );
}

/// Hide Bot's worker, and what could not be read, are no refusal either, and
/// a Hide that has only started tells no empty list, which would say its Hide
/// Bot is off.
#[test]
fn a_hide_that_has_only_started_refuses_nothing_and_tells_no_empty_list() {
    let pair = Pair::start();
    let (thread, turn, seat, _) = pair.at_work("돌려 줘");
    let worker = pair
        .mini
        .with(|runtime| runtime.desk.worker.take())
        .expect("its worker");
    pair.mac
        .call(json!({"send": {"thread": thread, "text": "크기도"}}))
        .unwrap();
    let waiting = pair.mac.outbox(&mini_key()).messages;
    assert_eq!(Pair::hand(&pair.mini, &mac_key(), &waiting[0]), None);
    assert_eq!(pair.mini.outbox(&mac_key()).bots, None);
    pair.mini.with(|runtime| runtime.desk.worker = Some(worker));
    assert_eq!(pair.mini.outbox(&mac_key()).bots.unwrap().len(), 2);
    pair.carry();

    // The MacBook cannot read its threads: whose seat it is is not known, so
    // nothing of it is let go there.
    pair.mini.ends(seat, &turn, "했어요.", TurnOutcome::Done);
    let ends = pair.mini.outbox(&mac_key()).messages;
    pair.mac.with(|runtime| {
        runtime.desk.threads.set_unreadable(Some("newer".into()));
    });
    for message in &ends {
        assert_eq!(Pair::hand(&pair.mac, &mini_key(), message), None);
    }
    pair.mac
        .with(|runtime| runtime.desk.threads.set_unreadable(None));
    pair.carry();
    assert_eq!(replies(&pair.mac.items(thread))[0].1, "했어요.");
}
