//! What a bot of another device asks a person: its agent's approvals and its
//! own questions stand in the thread that called it, and the answer is
//! applied where it works, once.

use super::*;
use hide_peer_protocol::bots::{Answer, MAX_CARD_TEXT_BYTES, MAX_CARDS, SeatNow};

fn selected(option: &str) -> Value {
    json!({"outcome": {"outcome": "selected", "optionId": option}})
}

/// The answers waiting to go to the Mac mini.
fn answers_out(pair: &Pair) -> Vec<CoreMessage> {
    pair.mac
        .outbox(&mini_key())
        .messages
        .into_iter()
        .filter(|message| matches!(message, CoreMessage::BotAnswer { .. }))
        .collect()
}

/// PRD 화면 3: the card stands in the caller's thread under what the bot
/// wrote on its way to it, and in the caller's 내 차례 alone, with the
/// agent's own options. The phone's press and the window's are one: the
/// second changes nothing, nor does the answer read there twice, and what
/// `항상 허용` covers goes to the agent as the option it offered.
#[test]
fn a_card_stands_in_the_calling_thread_and_its_answer_is_applied_there_once() {
    let pair = Pair::start();
    let (thread, turn, seat, _) = pair.at_work("오래된 빌드 지워 줘");
    pair.mini.with(|runtime| {
        runtime.desk_report(Report::Seat(
            seat,
            SeatReport::Text {
                tag: turn.tag,
                text: "네, 먼저 오래된 폴더부터 지울게요.".into(),
            },
        ));
    });
    pair.mini.asks(seat, 7, "rm -rf build-12-10");
    assert_eq!(pair.mini.answers().0, [], "nothing answers for the person");
    pair.carry();

    let items = pair.mac.items(thread);
    assert_eq!(
        replies(&items),
        [(
            Some(build()),
            "네, 먼저 오래된 폴더부터 지울게요.".to_owned(),
            DeskReplyState::Done
        )]
    );
    let Some(DeskItem::Approval {
        id: card,
        command,
        folder,
        options,
        state,
        bot,
        ..
    }) = items.last()
    else {
        panic!("the card stands last: {items:?}");
    };
    assert_eq!(command, "rm -rf build-12-10");
    assert_eq!(folder.as_deref(), Some("~/nightly"));
    assert_eq!(*options, claude_options());
    assert_eq!(*state, DeskApprovalState::Waiting);
    assert_eq!(*bot, Some(build()));
    let row = pair.mac.row(thread);
    assert_eq!(row.state, DeskThreadState::Asking);
    assert_eq!(row.participants[0].state, DeskThreadState::Asking);
    let asks = pair.mac.lines_asking();
    let [ask] = asks.as_slice() else {
        panic!("one line: {asks:?}");
    };
    assert_eq!((ask.thread, ask.asker.clone()), (thread, Some(build())));
    assert!(matches!(
        ask.ask,
        crate::model::DeskThreadAskKind::Approval { .. }
    ));
    assert_eq!(ask.device_bot.as_ref().unwrap().device, "맥미니");
    assert_eq!(pair.mini.lines_asking(), [], "nothing there");

    let press = |option: &str| {
        pair.mac
            .call(json!({"approval": {"thread": thread, "id": card, "option": option}}))
    };
    assert_eq!(press("no-such"), Err("approval_option".into()));
    pair.mac.with(|runtime| {
        assert!(super::super::super::tests::event(
            runtime,
            "desk_approval",
            json!({"thread": thread, "id": card, "option": "allow-always"}),
        ));
    });
    assert_eq!(press("reject-once"), Err("approval_unknown".into()));
    assert_eq!(
        approvals(&pair.mac.items(thread))[0].2,
        DeskApprovalState::Allowed
    );
    assert_eq!(pair.mac.lines_asking(), []);
    let sent = answers_out(&pair);
    assert_eq!(sent.len(), 1);
    pair.carry();
    assert_eq!(
        pair.mini.answers().0,
        [(json!(7), selected("allow-always"))]
    );
    // Its answer lost on the way, the same one comes again.
    let again = Pair::hand(&pair.mini, &mac_key(), &sent[0]);
    assert!(
        matches!(again, Some(CoreMessage::BotTaken { .. })),
        "{again:?}"
    );
    // A press that never was here, of a card settled there.
    let CoreMessage::BotAnswer {
        seat: name, answer, ..
    } = &sent[0]
    else {
        unreachable!()
    };
    let late = CoreMessage::BotAnswer {
        id: "late".into(),
        seat: name.clone(),
        answer: Answer {
            option: Some("reject-once".into()),
            ..answer.clone()
        },
    };
    assert!(matches!(
        Pair::hand(&pair.mini, &mac_key(), &late),
        Some(CoreMessage::BotRefused { reason, .. }) if reason == "desk_ask_not_waiting"
    ));
    assert_eq!(pair.mini.answers(), (Vec::new(), false));

    pair.mini.ends(seat, &turn, "지웠어요.", TurnOutcome::Done);
    pair.carry();
    let items = pair.mac.items(thread);
    assert_eq!(replies(&items).len(), 2, "its words once, then its reply");
    assert_eq!(approvals(&items).len(), 1);
    assert_eq!(pair.mac.row(thread).state, DeskThreadState::Done);
    assert_eq!(pair.carry(), []);
}

/// `거절…` with a line: the agent hears the refusal, its turn stops and the
/// line reaches it as its next, whose reply is the answer the thread waits
/// for.
#[test]
fn a_refusal_s_line_reaches_the_agent_and_the_reply_after_it_answers_the_message() {
    let pair = Pair::start();
    let (thread, turn, seat, _) = pair.at_work("정리해 줘");
    pair.mini.asks(seat, 7, "rm -rf ~/nightly");
    pair.carry();
    let card = approvals(&pair.mac.items(thread))[0].0;
    pair.mac
        .call(
            json!({"approval": {"thread": thread, "id": card, "option": "reject-once",
            "text": "그 폴더 말고 build-12-10만"}}),
        )
        .unwrap();
    pair.carry();
    assert_eq!(
        pair.mini.answers(),
        (vec![(json!(7), selected("reject-once"))], true)
    );
    pair.mini.ends(seat, &turn, "", TurnOutcome::Cancelled);
    let next = pair.mini.sent();
    assert!(
        next.text.contains("그 폴더 말고 build-12-10만"),
        "{}",
        next.text
    );
    pair.carry();
    assert_eq!(replies(&pair.mac.items(thread)), [], "it is not over");
    assert_eq!(pair.mac.row(thread).state, DeskThreadState::Thinking);
    pair.mini
        .ends(seat, &next, "그것만 지웠어요.", TurnOutcome::Done);
    pair.carry();
    assert_eq!(
        replies(&pair.mac.items(thread)),
        [(
            Some(build()),
            "그것만 지웠어요.".to_owned(),
            DeskReplyState::Done
        )]
    );
    assert_eq!(pair.mac.row(thread).state, DeskThreadState::Done);
}

/// A card settled there goes from here: its turn ended without the answer,
/// and a press on its way then changes nothing there and closes here.
#[test]
fn a_card_settled_where_it_was_asked_goes_here_and_a_late_press_changes_nothing() {
    let pair = Pair::start();
    let (thread, turn, seat, _) = pair.at_work("정리해 줘");
    pair.mini.asks(seat, 7, "rm -rf a");
    pair.carry();
    pair.mini.ends(seat, &turn, "", TurnOutcome::Cancelled);
    pair.carry();
    let cards = approvals(&pair.mac.items(thread));
    assert_eq!(cards[0].2, DeskApprovalState::Closed);
    assert_eq!(pair.mac.lines_asking(), []);
    assert_eq!(
        pair.mac.call(
            json!({"approval": {"thread": thread, "id": cards[0].0, "option": "allow-once"}})
        ),
        Err("approval_unknown".into())
    );

    // Pressed here before its end was heard.
    let (thread, turn, seat, _) = pair.at_work("하나 더");
    pair.mini.asks(seat, 8, "rm -rf b");
    pair.carry();
    let card = approvals(&pair.mac.items(thread))[0].0;
    pair.mac
        .call(json!({"approval": {"thread": thread, "id": card, "option": "allow-once"}}))
        .unwrap();
    pair.mini.answers();
    pair.mini.ends(seat, &turn, "", TurnOutcome::Cancelled);
    // Its end is read here while the press is still on its way.
    Pair::pass(&pair.mini, &pair.mac, &mac_key(), &mini_key());
    pair.carry();
    assert_eq!(pair.mini.answers().0, []);
    assert_eq!(
        approvals(&pair.mac.items(thread))[0].2,
        DeskApprovalState::Closed,
        "it was never allowed"
    );
    assert_eq!(pair.carry(), []);
}

/// One seat tells at most eight cards at once; the ninth comes as one of them
/// is settled. A card a message cannot carry whole is refused at once, since
/// a person allows only what they can read.
#[test]
fn past_eight_cards_the_next_waits_and_one_too_long_to_read_is_refused() {
    let pair = Pair::start();
    let (thread, _, seat, _) = pair.at_work("다 지워 줘");
    for n in 0..=MAX_CARDS {
        pair.mini.asks(seat, n as u64, &format!("rm -rf {n}"));
    }
    pair.carry();
    let stand = |pair: &Pair| -> Vec<String> {
        approvals(&pair.mac.items(thread))
            .into_iter()
            .filter(|(_, _, state)| *state == DeskApprovalState::Waiting)
            .map(|(_, command, _)| command)
            .collect()
    };
    assert_eq!(stand(&pair).len(), MAX_CARDS);
    assert!(!stand(&pair).contains(&"rm -rf 8".to_owned()));
    let first = approvals(&pair.mac.items(thread))[0].0;
    pair.mac
        .call(json!({"approval": {"thread": thread, "id": first, "option": "allow-once"}}))
        .unwrap();
    pair.carry();
    assert_eq!(stand(&pair).len(), MAX_CARDS);
    assert!(stand(&pair).contains(&"rm -rf 8".to_owned()));

    pair.mini.answers();
    pair.mini
        .asks(seat, 90, &"a".repeat(MAX_CARD_TEXT_BYTES + 1));
    pair.mini.asks(seat, 91, "printf '\u{1b}[2K'");
    pair.carry();
    assert_eq!(
        pair.mini.answers().0,
        [
            (json!(90), selected("reject-once")),
            (json!(91), selected("reject-once"))
        ]
    );
    assert_eq!(stand(&pair).len(), MAX_CARDS);
}

/// `hide thread ask` of a bot at work there: its question stands in the
/// thread that called it with its own answers, one press reaches it as its
/// next message, and it waits nowhere after.
#[test]
fn a_question_stands_in_the_calling_thread_and_its_answer_wakes_the_bot_there() {
    let pair = Pair::start();
    let (thread, turn, seat, caller) = pair.at_work("정리해 줘");
    assert_eq!(
        pair.mini
            .asks_person(&caller, "어느 폴더?", &["a"], Some(thread + 1)),
        Err("thread_not_found".into())
    );
    let asked = pair
        .mini
        .asks_person(&caller, "어느 폴더를 지울까요?", &["11월", "12월"], None)
        .unwrap();
    assert_eq!(asked["thread"], json!(thread), "the thread it works for");
    pair.mini.ends(seat, &turn, "", TurnOutcome::Done);
    pair.carry();
    let cards = questions(&pair.mac.items(thread));
    let [(card, question, choices)] = cards.as_slice() else {
        panic!("one card: {cards:?}");
    };
    assert_eq!(question, "어느 폴더를 지울까요?");
    assert_eq!(choices, &["11월", "12월"]);
    assert!(pair.mac.items(thread).iter().any(
        |item| matches!(item, DeskItem::Ask { bot, lost: None, .. } if *bot == Some(build()))
    ));
    assert_eq!(pair.mac.row(thread).state, DeskThreadState::Asking);
    let asks = pair.mac.lines_asking();
    assert_eq!(asks[0].device_bot.as_ref().unwrap().id, build());
    assert_eq!(pair.mini.lines_asking(), []);

    let press = || {
        pair.mac.call(
            json!({"send": {"thread": thread, "text": "12월", "ask": card,
            "way": "choice"}}),
        )
    };
    press().unwrap();
    assert_eq!(press(), Err("desk_ask_not_waiting".into()));
    assert_eq!(answers_out(&pair).len(), 1);
    pair.carry();
    let next = pair.mini.sent();
    assert!(
        next.text.contains("어느 폴더를 지울까요?") && next.text.contains("12월"),
        "{}",
        next.text
    );
    assert_eq!(pair.mini.turns(), 0, "one turn for one press");
    assert!(
        pair.mini.hidden()[0].ask.is_none(),
        "it waits there no more"
    );
    pair.mini
        .ends(seat, &next, "12월 것을 지웠어요.", TurnOutcome::Done);
    pair.carry();
    assert_eq!(pair.mac.row(thread).state, DeskThreadState::Done);
    assert_eq!(replies(&pair.mac.items(thread)).len(), 1);
    assert_eq!(pair.carry(), []);
}

/// The bot writes on after its question crossed, so what its seat does
/// moves no more: the turn's end still wakes the daemon, and its words stand
/// under the question before the person answers it, not with their answer.
#[test]
fn what_a_bot_writes_after_its_question_crossed_goes_before_the_answer() {
    let pair = Pair::start();
    let (thread, turn, seat, caller) = pair.at_work("정리해 줘");
    pair.mini
        .asks_person(&caller, "어느 폴더를 지울까요?", &["11월", "12월"], None)
        .unwrap();
    pair.carry();
    assert_eq!(questions(&pair.mac.items(thread)).len(), 1);
    pair.mini.woke();
    pair.mini
        .ends(seat, &turn, "질문을 올렸어요.", TurnOutcome::Done);
    assert!(pair.mini.woke(), "the turn's end wakes the daemon");
    pair.carry();
    let items = pair.mac.items(thread);
    assert_eq!(replies(&items).last().unwrap().1, "질문을 올렸어요.");
    assert_eq!(questions(&items).len(), 1, "still asked");
}

/// A bot at work there says as it asks that its turn finished nothing: here
/// too that turn's words return to no conversation, and what it finishes once
/// answered does.
#[test]
fn a_question_that_says_its_turn_finished_nothing_returns_no_result_here() {
    for no_result in [true, false] {
        let pair = Pair::start();
        pair.mac
            .call(json!({"send": {"text": "빌드 알아봐 줘", "source": "conversation"}}))
            .unwrap();
        let room = pair.mac.sent();
        let (room_seat, caller) = pair.mac.opened(&room);
        let called = calling(Some(MINI), "b1", "정리해 줘", "run");
        let thread = pair.mac.runs(&caller, &called).unwrap()["thread"]
            .as_u64()
            .unwrap();
        pair.mac.ends(room_seat, &room, "", TurnOutcome::Done);
        pair.carry();
        let turn = pair.mini.sent();
        let (seat, caller) = pair.mini.opened(&turn);
        pair.mini
            .asks_person_with(&caller, "어느 폴더?", &["11월"], None, no_result)
            .unwrap();
        pair.mini
            .ends(seat, &turn, "여쭤봤어요.", TurnOutcome::Done);
        pair.carry();
        pair.mac.with(|runtime| runtime.tick_desk_results(u64::MAX));
        if !no_result {
            let told = pair.mac.sent();
            assert!(told.text.contains("여쭤봤어요."), "{}", told.text);
            continue;
        }
        assert_eq!(pair.mac.turns(), 0, "nothing goes to the room's bot");
        let (card, ..) = questions(&pair.mac.items(thread))[0].clone();
        let press = json!({"thread": thread, "text": "11월", "ask": card, "way": "choice"});
        pair.mac.call(json!({ "send": press })).unwrap();
        pair.carry();
        let next = pair.mini.sent();
        pair.mini.ends(seat, &next, "지웠어요.", TurnOutcome::Done);
        pair.carry();
        pair.mac.with(|runtime| runtime.tick_desk_results(u64::MAX));
        let told = pair.mac.sent();
        assert!(told.text.contains("지웠어요."), "{}", told.text);
    }
}

/// A bot at work there that finished something and asked by a card asks by it
/// alone: what Hide AI reads as a question in its words, before the answer or
/// after, stands no second time once the card is answered, and the result that
/// comes after is told as answered. Read with no card, the question is over
/// once the person writes back.
#[test]
fn what_hide_ai_reads_beside_a_card_there_is_over_with_its_answer() {
    for carded in [true, false] {
        let pair = Pair::start();
        let (thread, turn, seat, caller) = pair.at_work("정리해 줘");
        if carded {
            pair.mini
                .asks_person(&caller, "어느 폴더?", &["11월"], None)
                .unwrap();
        }
        let words = "빌드는 고쳤어요. 어느 폴더를 지울까요?";
        pair.mini.ends(seat, &turn, words, TurnOutcome::Done);
        pair.carry();
        let label = |runtime: &mut Runtime| {
            let reply = runtime.desk.threads.line(thread).unwrap().last_reply;
            let read = crate::labels::worker::ThreadLabel {
                number: thread,
                title: None,
                working_line: None,
                reply: reply.map(|reply| (reply, crate::labels::analysis::LabelEnd::Question)),
                line: Some("어느 폴더를 지울까요?".into()),
                relayed: Vec::new(),
                ..Default::default()
            };
            runtime.desk_thread_labels(vec![read]);
        };
        let reads_a_question =
            |side: &Side| side.with(|runtime| runtime.desk.threads.line(thread).unwrap().asks());
        pair.mac.with(label);
        assert_eq!(reads_a_question(&pair.mac), !carded);
        let mut press = json!({"thread": thread, "text": "11월"});
        if carded {
            let (card, ..) = questions(&pair.mac.items(thread))[0].clone();
            press["ask"] = json!(card);
            press["way"] = json!("choice");
        }
        pair.mac.call(json!({ "send": press })).unwrap();
        assert!(!reads_a_question(&pair.mac), "{carded}: answered");
        if carded {
            pair.mac.with(label);
            assert!(!reads_a_question(&pair.mac), "read late");
        }
        pair.carry();
        let next = pair.mini.sent();
        pair.mini.ends(seat, &next, "지웠어요.", TurnOutcome::Done);
        pair.carry();
        let asked = pair.mac.with(|runtime| {
            let line = runtime.desk.threads.line(thread).unwrap();
            line.asks() || line.open_ask().is_some()
        });
        assert!(!asked, "{carded}: nothing waits");
    }
}

/// A bot's next question takes the place of the one it asked before, on both
/// sides; and one answered with `3번 더` waits there no more either.
#[test]
fn a_question_that_gives_way_waits_on_neither_side() {
    let pair = Pair::start();
    let (thread, _, _, caller) = pair.at_work("정리해 줘");
    pair.mini
        .asks_person(&caller, "11월?", &["네"], None)
        .unwrap();
    pair.carry();
    pair.mini
        .asks_person(&caller, "12월?", &["네"], None)
        .unwrap();
    pair.carry();
    let cards = questions(&pair.mac.items(thread));
    assert_eq!(cards.len(), 1);
    assert_eq!(cards[0].1, "12월?");
    // A question of this machine's bot in the same thread takes its place.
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
    pair.carry();
    assert!(pair.mini.hidden()[0].ask.is_none());
    assert_eq!(questions(&pair.mac.items(thread))[0].1, "먼저 볼까요?");
    assert_eq!(pair.carry(), []);
}

/// A MacBook on a build from before `bot_asks` would take a card as told and
/// show nothing: its approvals are refused at once, `hide thread ask` says
/// why, the bot is told both, and nothing it cannot show is sent to it.
#[test]
fn an_older_hide_is_asked_nothing_and_the_bot_is_told_so() {
    let mut pair = Pair::start();
    pair.older();
    let (_, turn, seat, caller) = pair.at_work("지워 줘");
    assert!(
        turn.text
            .contains("needs the operator's approval is refused at once here"),
        "{}",
        turn.text
    );
    pair.mini.asks(seat, 7, "rm -rf build");
    assert_eq!(pair.mini.answers().0, [(json!(7), selected("reject-once"))]);
    assert_eq!(
        pair.mini.asks_person(&caller, "지울까요?", &["네"], None),
        Err("desk_ask_other_device".into())
    );

    // Away, it may come back as a build that shows them, so a card waits;
    // back as it was, the card is refused then.
    pair.paired(true, false, true);
    pair.mini.asks(seat, 8, "rm -rf b");
    pair.mini
        .asks_person(&caller, "지울까요?", &["네"], None)
        .unwrap();
    assert_eq!(pair.mini.answers().0, []);
    pair.older();
    assert_eq!(pair.mini.answers().0, [(json!(8), selected("reject-once"))]);
    assert!(pair.mini.hidden()[0].ask.is_none());
    // Nor is it told of work that went, which it would ask no one about.
    pair.mini.restart();
    pair.older();
    for (message, _) in pair.carry() {
        match message {
            CoreMessage::BotSeat { now, .. } => {
                assert!(now.cards.is_empty() && now.question.is_none());
            }
            CoreMessage::BotLost { .. } => panic!("lost work told to an older Hide"),
            _ => {}
        }
    }
    // Updated, it hears of it and asks.
    pair.paired(true, true, true);
    let told = pair.carry();
    assert!(
        told.iter()
            .any(|(message, _)| matches!(message, CoreMessage::BotLost { .. }))
    );
}

/// Two machines that open each other hold two streams, and what a seat does
/// can be read on them in either order (`PeerCore::out` moves to its own
/// once that opens): the later one stands, and what a start there tells is
/// not measured against the start before, whatever its clock says.
#[test]
fn a_seat_s_doing_read_late_takes_back_no_card() {
    let pair = Pair::start();
    let (thread, _, seat, _) = pair.at_work("정리해 줘");
    let doing = |pair: &Pair| {
        pair.mini
            .outbox(&mac_key())
            .messages
            .into_iter()
            .find(|message| matches!(message, CoreMessage::BotSeat { .. }))
            .expect("its doing")
    };
    pair.mini.asks(seat, 1, "rm -rf a");
    let first = doing(&pair);
    pair.mini.asks(seat, 2, "rm -rf b");
    let second = doing(&pair);
    for message in [&second, &first, &second] {
        assert!(matches!(
            Pair::hand(&pair.mac, &mini_key(), message),
            Some(CoreMessage::BotTaken { .. })
        ));
    }
    let cards = approvals(&pair.mac.items(thread));
    assert_eq!(cards.len(), 2, "each once: {cards:?}");
    assert!(
        cards
            .iter()
            .all(|(_, _, state)| *state == DeskApprovalState::Waiting)
    );
    // Another start of the Mac mini, its clock behind.
    let CoreMessage::BotSeat { seat: name, .. } = &first else {
        unreachable!()
    };
    let rests = CoreMessage::BotSeat {
        id: hide_peer_protocol::bots::seat_now_id(name, 5, 1),
        seat: name.clone(),
        now: SeatNow {
            state: SeatState::Resting,
            agent: None,
            model: None,
            effort: None,
            words: None,
            cards: Vec::new(),
            question: None,
        },
    };
    Pair::hand(&pair.mac, &mini_key(), &rests);
    assert!(
        approvals(&pair.mac.items(thread))
            .iter()
            .all(|(_, _, state)| *state == DeskApprovalState::Closed)
    );
}

/// A doing that still names a card, read on the other stream only after the
/// card's answer was taken, puts it up no more; and an answer kept on the
/// line alone by a stop here stands in the words once its device took it.
#[test]
fn a_card_answered_here_comes_back_by_neither_a_late_doing_nor_a_stop() {
    let pair = Pair::start();
    let (thread, _, seat, _) = pair.at_work("정리해 줘");
    pair.mini.asks(seat, 1, "rm -rf a");
    pair.carry();
    pair.mini.answers();
    pair.mini.asks(seat, 2, "rm -rf b");
    let late = pair.mini.outbox(&mac_key()).messages;
    let [late @ CoreMessage::BotSeat { .. }] = late.as_slice() else {
        panic!("its doing: {late:?}");
    };
    let card = approvals(&pair.mac.items(thread))[0].0;
    pair.mac
        .call(json!({"approval": {"thread": thread, "id": card, "option": "allow-once"}}))
        .unwrap();
    let waiting = |pair: &Pair| {
        pair.mac.with(|runtime| {
            runtime.set_approval(thread, card, DeskApprovalState::Waiting, None, None);
        });
    };
    waiting(&pair);
    Pair::pass(&pair.mac, &pair.mini, &mini_key(), &mac_key());
    assert_eq!(pair.mini.answers().0, [(json!(1), selected("allow-once"))]);
    assert_eq!(
        approvals(&pair.mac.items(thread))[0].2,
        DeskApprovalState::Allowed
    );
    Pair::hand(&pair.mac, &mini_key(), late);
    let cards = approvals(&pair.mac.items(thread));
    let commands: Vec<&str> = cards
        .iter()
        .map(|(_, command, _)| command.as_str())
        .collect();
    assert_eq!(commands, ["rm -rf a", "rm -rf b"], "each once");
}

/// A bot whose agent goes on by itself after its turn, as when work it left
/// running ended: its reply joins the thread once and ends no talk, as a
/// guest's of this machine does, and what it asks a person crosses too.
#[test]
fn what_a_bot_writes_by_itself_after_its_turn_joins_the_thread_once() {
    let pair = Pair::start();
    let (thread, turn, seat, _) = pair.at_work("1.6 빌드 다시 돌려 줘");
    pair.mini
        .ends(seat, &turn, "시작했어요. 20분쯤 걸려요.", TurnOutcome::Done);
    pair.carry();
    pair.mini.wakes(seat, 9_001);
    pair.carry();
    assert_eq!(pair.mac.row(thread).state, DeskThreadState::Thinking);
    pair.mini.asks(seat, 3, "open report.html");
    pair.carry();
    let card = approvals(&pair.mac.items(thread))[0].0;
    pair.mac
        .call(json!({"approval": {"thread": thread, "id": card, "option": "allow-once"}}))
        .unwrap();
    pair.carry();
    assert_eq!(pair.mini.answers().0, [(json!(3), selected("allow-once"))]);
    pair.mini
        .ends_tag(seat, 9_001, "빌드가 끝났어요.", TurnOutcome::Done);
    let sent: Vec<CoreMessage> = pair
        .mini
        .outbox(&mac_key())
        .messages
        .into_iter()
        .filter(|message| matches!(message, CoreMessage::BotReply { .. }))
        .collect();
    pair.carry();
    // Its answer lost, the same reply comes again.
    Pair::hand(&pair.mac, &mini_key(), &sent[0]);
    let said: Vec<String> = replies(&pair.mac.items(thread))
        .into_iter()
        .map(|(_, text, _)| text)
        .collect();
    assert_eq!(said, ["시작했어요. 20분쯤 걸려요.", "빌드가 끝났어요."]);
    assert_eq!(pair.mac.row(thread).state, DeskThreadState::Done);
    assert_eq!(pair.carry(), []);
}

/// A called bot's own words after its answer conclude nothing more: the talk
/// ended with the answer, and its count is as it was.
#[test]
fn a_bot_s_own_words_after_its_answer_end_no_talk_again() {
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
    pair.carry();
    let talk = pair.mac.line(thread).talk.unwrap();
    assert!(talk.ended.is_some());
    pair.mini.wakes(seat, 9_002);
    pair.mini
        .ends_tag(seat, 9_002, "끝났어요.", TurnOutcome::Done);
    pair.carry();
    let after = pair.mac.line(thread).talk.unwrap();
    assert_eq!((after.ended, after.used), (talk.ended, talk.used));
    assert_eq!(replies(&pair.mac.items(thread)).len(), 2);
}

/// PRD 4: the last call of a count used up, and the bot asks the person at
/// once. That turn concludes nothing, whether its question and its end cross
/// apart or together after a gap: the question carries `3번 더`, and the
/// press reaches the bot that asked.
#[test]
fn a_question_past_a_used_up_count_carries_three_more_across_a_gap_too() {
    for gap in [false, true] {
        let pair = Pair::start();
        pair.mac
            .with(|runtime| runtime.desk.bots.list.bots[0].talk_limit = Some(1));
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
        let (seat, caller) = pair.mini.opened(&turn);
        pair.carry();
        pair.mini
            .asks_person(&caller, "어느 안으로 할까요?", &["A안"], None)
            .unwrap();
        if !gap {
            pair.carry();
        }
        pair.mini
            .ends(seat, &turn, "여쭤볼게요.", TurnOutcome::Done);
        pair.carry();
        assert_eq!(questions(&pair.mac.items(thread)).len(), 1);
        let talk = pair.mac.line(thread).talk.unwrap();
        assert!(talk.ended.is_none(), "gap: {gap}");
        pair.mac
            .call(json!({"talk_more": {"thread": thread}}))
            .unwrap();
        pair.carry();
        let pressed = pair.mini.sent();
        assert!(
            pressed.text.contains("pressed `3번 더`"),
            "{}",
            pressed.text
        );
    }
}
