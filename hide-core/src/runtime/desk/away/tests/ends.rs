//! What ends the work a thread asked of another device: its grant paused or
//! taken back, the pairing ended, Hide Bot off, the bot or the thread
//! deleted. It stops where it runs, nothing of it crosses after, and the
//! thread keeps its history.

use super::*;

/// The notices of a thread, as (notice, code, bot).
fn notices(items: &[DeskItem]) -> Vec<(DeskNotice, Option<String>, Option<String>)> {
    items
        .iter()
        .filter_map(|item| match item {
            DeskItem::Notice {
                notice,
                detail,
                bot,
                ..
            } => Some((*notice, detail.clone(), bot.clone())),
            _ => None,
        })
        .collect()
}

fn refused(code: &str) -> (DeskNotice, Option<String>, Option<String>) {
    (DeskNotice::BotRefused, Some(code.to_owned()), Some(build()))
}

fn left() -> (DeskNotice, Option<String>, Option<String>) {
    (DeskNotice::GuestLeft, Some(build()), None)
}

/// The Mac mini pauses the MacBook's grant with work under way: the work and
/// what it left running stop there, its answer does not cross though the two
/// stay connected, and the thread says why. Given again, the bot goes on in
/// the same seat with the next message.
#[test]
fn a_paused_grant_stops_the_work_and_its_answer_does_not_cross() {
    let pair = Pair::start();
    let (thread, turn, seat, caller) = pair.at_work("오래 걸리는 일");
    pair.mini.asks(seat, 1, "make");
    pair.mini
        .asks_person(&caller, "크기도?", &["네"], None)
        .unwrap();
    pair.carry();
    pair.mac
        .call(json!({"send": {"thread": thread, "text": "@빌드 그리고 이것도", "to": [build()]}}))
        .unwrap();
    pair.carry();
    pair.mini.answers();

    pair.paired(false, true, true);
    let (answered, stopped) = pair.mini.answers();
    assert!(stopped, "its turn stops");
    assert_eq!(answered.len(), 1, "its card is answered as cancelled");
    assert!(
        pair.mini
            .with(|runtime| runtime.desk.seats.of(pair_line(runtime)).is_none()),
        "and the process with what it left running"
    );
    assert_eq!(pair.mini.outbox(&mac_key()).messages, []);
    pair.mini
        .ends(seat, &turn, "비밀 결과", TurnOutcome::Cancelled);
    assert_eq!(pair.mini.outbox(&mac_key()).messages, []);
    let items = pair.mac.items(thread);
    assert_eq!(
        notices(&items),
        [
            refused("machine_not_permitted"),
            refused("machine_not_permitted")
        ]
    );
    assert_eq!(approvals(&items)[0].2, DeskApprovalState::Closed);
    assert_eq!(questions(&items), []);
    assert_eq!(pair.mac.lines_asking(), []);
    assert_eq!(pair.mac.row(thread).state, DeskThreadState::Done);
    assert_eq!(
        pair.mac
            .call(json!({"send": {"thread": thread, "text": "아직이야?"}})),
        Err("machine_not_permitted".into())
    );

    pair.paired(true, true, true);
    pair.carry();
    assert_eq!(replies(&pair.mac.items(thread)), [], "nothing of it after");
    pair.mac
        .call(json!({"send": {"thread": thread, "text": "다시 해 줘"}}))
        .unwrap();
    pair.carry();
    let next = pair.mini.sent();
    assert!(next.text.contains("다시 해 줘"), "{}", next.text);
    assert_eq!(pair.mini.hidden().len(), 1);
}

fn pair_line(runtime: &Runtime) -> u64 {
    runtime
        .desk
        .threads
        .lines()
        .find(|line| line.asked.is_some())
        .expect("the hidden seat")
        .number
}

/// A reply that had not crossed when the grant was paused does not either,
/// whatever the list of paired machines says yet: the daemon reads the grant
/// from its own record as it sends.
#[test]
fn an_answer_waiting_when_the_grant_ends_is_not_sent() {
    let pair = Pair::start();
    let (_, turn, seat, _) = pair.at_work("돌려 줘");
    pair.mini.ends(seat, &turn, "했어요.", TurnOutcome::Done);
    assert!(!pair.mini.outbox(&mac_key()).messages.is_empty());
    pair.mini.granted.set(false);
    assert_eq!(pair.mini.outbox(&mac_key()).messages, []);
}

/// The pairing ended, from either side and also while a Hide was off: the
/// hidden seat, what waited and the told bots go on both sides, and the
/// thread stays with its history, its room's bot taking the next message.
#[test]
fn an_ended_pairing_leaves_the_thread_and_nothing_else() {
    for off in [false, true] {
        let mut pair = Pair::start();
        let (thread, turn, seat, _) = pair.at_work("하나");
        pair.mini.ends(seat, &turn, "했어요.", TurnOutcome::Done);
        pair.carry();
        pair.mac
            .call(json!({"send": {"thread": thread, "text": "둘"}}))
            .unwrap();
        pair.carry();
        let other = pair.asked_build("지울 스레드");
        pair.carry();
        pair.mac.call(json!({"delete": {"thread": other}})).unwrap();
        assert_eq!(
            pair.mac
                .with(|runtime| runtime.desk.stored.seats_gone.len()),
            1
        );
        if off {
            pair.mac.restart();
            pair.mini.restart();
        }
        // Another device is still paired, as a list that names one says.
        let stays = |key: &str| {
            vec![standing(
                json!({"key": key.repeat(32), "device_id": "pc", "name": "PC",
                    "opens": "active", "opened_by": "active"}),
                false,
                true,
            )]
        };
        pair.mini.granted.set(false);
        pair.mac.told(stays("c3"));
        pair.mini.told(stays("d4"));
        assert_eq!(pair.mini.hidden(), [], "off: {off}");
        pair.mac.with(|runtime| {
            assert_eq!(runtime.desk.stored.peer_bots, []);
            assert_eq!(runtime.desk.stored.seats_gone, []);
        });
        let line = pair.mac.line(thread);
        assert_eq!(line.lead, None);
        assert!(line.away.iter().all(|bot| bot.seat.is_none()));
        let items = pair.mac.items(thread);
        assert_eq!(replies(&items)[0].1, "했어요.");
        assert_eq!(
            notices(&items),
            [refused("machine_not_permitted"), left()],
            "off: {off}"
        );
        assert_eq!(pair.mac.row(thread).device_bots[0].name, "빌드");
        pair.mac
            .call(json!({"send": {"thread": thread, "text": "이제 네가 해 줘"}}))
            .unwrap();
        // The first answer goes back to the room as well, since the follow-up
        // came before it had: its turn may start first.
        let next = std::iter::repeat_with(|| pair.mac.sent()).find(|turn| turn.thread == thread);
        assert!(next.unwrap().text.contains("이제 네가 해 줘"));
    }
}

/// A device whose message came before this core was told of it is none that
/// ended: a list that does not name it yet lets its seat work on.
#[test]
fn a_list_without_a_device_not_told_yet_ends_nothing_of_it() {
    let pair = Pair::start();
    pair.asked_build("돌려 줘");
    let waiting = pair.mac.outbox(&mini_key()).messages;
    let other = |name: &str| {
        vec![standing(
            json!({"key": "c3".repeat(32), "device_id": "pc", "name": name,
                "opens": null, "opened_by": "active"}),
            true,
            true,
        )]
    };
    pair.mini.told(Vec::new());
    Pair::hand(&pair.mini, &mac_key(), &waiting[0]);
    pair.mini.told(other("PC"));
    pair.mini.told(other("새 이름"));
    assert_eq!(pair.mini.hidden().len(), 1);
    assert!(!pair.mini.answers().1);
}

/// Hide Bot off there: the turn under way ends as cut and what waited is
/// refused with why, while the bot stays in the thread for when it is on
/// again. Off here: the other device is told to stop.
#[test]
fn hide_bot_off_on_either_side_stops_the_work_and_no_bot_leaves() {
    let pair = Pair::start();
    let (thread, _, _, _) = pair.at_work("하나");
    pair.mac
        .call(json!({"send": {"thread": thread, "text": "둘"}}))
        .unwrap();
    pair.carry();
    pair.mini.with(|runtime| {
        runtime.set_desk_enabled(false);
    });
    pair.carry();
    let items = pair.mac.items(thread);
    assert_eq!(notices(&items), [refused("desk_off")]);
    assert_eq!(replies(&items)[0].2, DeskReplyState::Stopped);
    assert_eq!(pair.mac.line(thread).lead, Some(build()));
    assert_eq!(pair.mac.row(thread).state, DeskThreadState::Done);
    pair.mini.with(|runtime| {
        runtime.set_desk_enabled(true);
    });
    pair.carry();
    pair.mini.answers();
    pair.mac
        .call(json!({"send": {"thread": thread, "text": "다시"}}))
        .unwrap();
    pair.carry();
    let turn = pair.mini.sent();
    let (seat, _) = pair.mini.opened(&turn);

    pair.mac.with(|runtime| {
        runtime.set_desk_enabled(false);
    });
    pair.carry();
    assert!(pair.mini.answers().1, "told to stop");
    pair.mini.ends(seat, &turn, "", TurnOutcome::Cancelled);
    pair.carry();
    assert_eq!(pair.carry(), []);
}

/// The bot deleted there in the middle of its work: its seat goes with it,
/// the thread says it left, and what it wrote stays its own; the next
/// message goes to the room's bot. One added there changes nothing here.
#[test]
fn a_bot_deleted_there_leaves_the_threads_here_and_its_words_stay() {
    let pair = Pair::start();
    let (thread, turn, seat, _) = pair.at_work("하나");
    pair.mini.ends(seat, &turn, "했어요.", TurnOutcome::Done);
    pair.carry();
    pair.mac
        .call(json!({"send": {"thread": thread, "text": "둘"}}))
        .unwrap();
    pair.carry();
    pair.mini.sent();
    pair.mini
        .call(json!({"bot_create": {"name": "시험"}}))
        .unwrap();
    pair.carry();
    assert_eq!(pair.mac.line(thread).lead, Some(build()));
    pair.mini.answers();
    pair.mini.call(json!({"bot_delete": {"id": "b1"}})).unwrap();
    pair.mini.with(|runtime| {
        runtime.desk_bot_drop_threads("b1");
    });
    assert!(pair.mini.answers().1, "its turn stops");
    assert_eq!(pair.mini.hidden(), []);
    pair.carry();
    let items = pair.mac.items(thread);
    assert_eq!(notices(&items), [refused("desk_bot_unknown"), left()]);
    assert_eq!(replies(&items)[0].0, Some(build()));
    assert_eq!(pair.mac.line(thread).lead, None);
    assert_eq!(pair.mac.row(thread).state, DeskThreadState::Done);
    pair.mac
        .call(json!({"send": {"thread": thread, "text": "남은 건 네가"}}))
        .unwrap();
    assert!(pair.mac.sent().text.contains("남은 건 네가"));
    assert_eq!(pair.carry(), []);
}

/// A thread at rest has no words in memory: they are read in first, and the
/// line that says the bot left stands in them.
#[test]
fn a_thread_at_rest_says_its_bot_left_once_its_words_are_read() {
    let pair = Pair::start();
    let (thread, turn, seat, _) = pair.at_work("하나");
    pair.mini.ends(seat, &turn, "했어요.", TurnOutcome::Done);
    pair.carry();
    let (told, read) = std::sync::mpsc::channel();
    pair.mac.with(|runtime| {
        runtime.desk.threads.drop_body(thread);
        runtime.desk.handle = Some(super::super::super::jobs::DeskHandle {
            runtime: Arc::downgrade(&pair.mac.runtime),
            notifier: crate::handle::ChangeNotifier::announcing(move || {
                let _ = told.send(());
            }),
        });
    });
    pair.mini.call(json!({"bot_delete": {"id": "b1"}})).unwrap();
    pair.carry();
    while pair.mac.line(thread).lead.is_some() {
        read.recv_timeout(WITHIN).expect("its words read in");
    }
    let items = pair.mac.items(thread);
    assert_eq!(notices(&items), [left()]);
    assert_eq!(replies(&items)[0].1, "했어요.");
}

/// A guest of another device leaves the same way, taking no line of this
/// machine with it: its seat stands on its own device.
#[test]
fn a_guest_of_another_device_leaves_no_line_of_this_machine_behind() {
    let pair = Pair::start();
    let thread = pair
        .mac
        .call(json!({"send": {"bot": "hide", "text": "공지 써 줘"}}))
        .unwrap()["thread"]
        .as_u64()
        .unwrap();
    pair.mac.sent();
    pair.mac
        .call(json!({"send": {"thread": thread, "text": "봐 줘", "to": [build()]}}))
        .unwrap();
    pair.carry();
    let lines = |pair: &Pair| {
        pair.mac
            .with(|runtime| runtime.desk.threads.lines().count())
    };
    let before = lines(&pair);
    pair.mini.call(json!({"bot_delete": {"id": "b1"}})).unwrap();
    pair.carry();
    assert_eq!(pair.mac.line(thread).guest, None);
    assert_eq!(lines(&pair), before);
    assert!(notices(&pair.mac.items(thread)).contains(&left()));
}

/// ■ and a delete with a card standing: the card closes here at once and is
/// cancelled there; the deleted thread's seat goes, once connected.
#[test]
fn a_stop_and_a_delete_take_the_card_that_stands() {
    let pair = Pair::start();
    let (thread, turn, seat, _) = pair.at_work("지워 줘");
    pair.mini.asks(seat, 1, "rm -rf a");
    pair.carry();
    pair.mini.answers();
    pair.mac.call(json!({"stop": {"thread": thread}})).unwrap();
    assert_eq!(
        approvals(&pair.mac.items(thread))[0].2,
        DeskApprovalState::Closed
    );
    assert_eq!(pair.mac.lines_asking(), []);
    pair.carry();
    let (answered, stopped) = pair.mini.answers();
    assert!(stopped);
    assert_eq!(
        answered,
        [(json!(1), json!({"outcome": {"outcome": "cancelled"}}))]
    );
    pair.mini.ends(seat, &turn, "", TurnOutcome::Cancelled);
    pair.carry();
    assert_eq!(approvals(&pair.mac.items(thread)).len(), 1);

    let (thread, _, seat, _) = pair.at_work("하나 더 지워 줘");
    pair.mini.asks(seat, 2, "rm -rf b");
    pair.carry();
    pair.mini.answers();
    pair.paired(true, false, true);
    pair.mac
        .call(json!({"delete": {"thread": thread}}))
        .unwrap();
    assert_eq!(pair.mac.lines_asking(), []);
    assert_eq!(pair.mini.hidden().len(), 2);
    pair.paired(true, true, true);
    pair.carry();
    assert_eq!(pair.mini.hidden().len(), 1);
    assert!(pair.mini.answers().1);
    assert_eq!(pair.carry(), []);
}

/// What the bot writes and asks by itself after the stop was applied there,
/// read here before the stop's own answer: none of it is what the stop ended,
/// so its words stand once and its card once the stop is answered.
#[test]
fn what_comes_after_a_stop_stands_though_the_stop_is_not_answered_yet() {
    let pair = Pair::start();
    let (thread, turn, seat, _) = pair.at_work("오래 걸리는 일");
    pair.mac.call(json!({"stop": {"thread": thread}})).unwrap();
    let waiting = pair.mac.outbox(&mini_key()).messages;
    let [stop @ CoreMessage::BotStop { .. }] = waiting.as_slice() else {
        panic!("the stop: {waiting:?}");
    };
    Pair::hand(&pair.mini, &mac_key(), stop);
    pair.mini.ends(seat, &turn, "", TurnOutcome::Cancelled);
    pair.mini.wakes(seat, 9_003);
    pair.mini
        .ends_tag(seat, 9_003, "하던 빌드는 끝났어요.", TurnOutcome::Done);
    pair.mini.wakes(seat, 9_004);
    pair.mini.asks(seat, 4, "open report.html");
    for (message, answer) in Pair::pass(&pair.mini, &pair.mac, &mac_key(), &mini_key()) {
        let seat_told = matches!(message, CoreMessage::BotSeat { .. });
        assert!(!seat_told || answer.is_none(), "it comes again: {answer:?}");
    }
    assert_eq!(approvals(&pair.mac.items(thread)), []);
    pair.carry();
    let items = pair.mac.items(thread);
    let cards = approvals(&items);
    assert_eq!(cards.len(), 1);
    assert_eq!(cards[0].2, DeskApprovalState::Waiting);
    let own = replies(&items)
        .into_iter()
        .filter(|(_, text, _)| text == "하던 빌드는 끝났어요.");
    assert_eq!(own.count(), 1);
}
