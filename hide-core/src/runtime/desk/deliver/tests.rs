use std::path::Path;
use std::sync::mpsc::Receiver;

use hide_desk::AdapterId;
use hide_desk::session::Steered;
use serde_json::{Value, json};

use crate::model::{DeskHotkeyAsk, DeskQueuedMessage, DeskThreadOpener};
use crate::runtime::Runtime;
use crate::runtime::desk::seat::{EndCause, Hand, SeatOrder, SeatReport, TurnEnd, TurnOutcome};
use crate::runtime::desk::tests::{event, opened, sent};
use crate::runtime::desk::thread_call::tests::{call, started};
use crate::runtime::desk::{OpenError, Order, seat};

/// Thread 1 with one turn under way on an agent that takes a message
/// mid-turn, or not, and "둘째" waiting behind it.
struct Bot {
    runtime: Runtime,
    received: Receiver<Order>,
    turn: seat::Send,
    grant: u64,
    waiting: u64,
}

fn bot(root: &Path, steers: bool) -> Bot {
    let (mut runtime, received) = started(root);
    call(&mut runtime, json!({"send": {"text": "먼저"}})).unwrap();
    let turn = sent(&received);
    let grant = opened(&mut runtime, AdapterId::CLAUDE);
    runtime.desk.test_seat_mut().steers = steers;
    let waiting = waits(&mut runtime, "둘째");
    Bot {
        runtime,
        received,
        turn,
        grant,
        waiting,
    }
}

/// `text` sent to thread 1 while its turn runs; the waiting message's id.
fn waits(runtime: &mut Runtime, text: &str) -> u64 {
    call(runtime, json!({"send": {"thread": 1, "text": text}})).unwrap();
    let body = runtime.desk.threads.body(1).unwrap();
    body.queued.last().expect("it waits").id
}

impl Bot {
    fn page(&mut self) -> Value {
        call(&mut self.runtime, json!({"read": {"thread": 1}})).unwrap()
    }

    fn deliver(&mut self) -> Result<Value, String> {
        let deliver = json!({"deliver": {"thread": 1, "id": self.waiting}});
        call(&mut self.runtime, deliver)
    }

    /// What the runner was given for the running turn.
    fn hand(&self) -> Hand {
        loop {
            match self.received.try_recv().expect("no Hand order") {
                Order::Seat(_, SeatOrder::Hand(hand)) => return *hand,
                _ => continue,
            }
        }
    }

    fn answered(&mut self, steered: Steered) {
        self.runtime.test_seat_report(SeatReport::Handed {
            grant: self.grant,
            message: self.waiting,
            steered,
        });
    }

    fn says(&mut self, text: &str) {
        self.runtime.test_seat_report(SeatReport::Text {
            tag: self.turn.tag,
            text: text.into(),
        });
    }

    fn ends(&mut self, outcome: TurnOutcome) {
        self.runtime.test_seat_report(SeatReport::TurnEnded {
            tag: self.turn.tag,
            outcome,
        });
    }

    /// The operator's messages that stand in the conversation.
    fn users(&mut self) -> Vec<String> {
        let page = self.page();
        let items = page["items"].as_array().unwrap().iter();
        items
            .filter(|item| item["kind"] == "user")
            .map(|item| item["text"].as_str().unwrap().to_owned())
            .collect()
    }

    /// The texts of the messages that went as prompts of their own.
    fn prompts(&self) -> Vec<String> {
        std::iter::from_fn(|| self.received.try_recv().ok())
            .filter_map(|order| match order {
                Order::Seat(_, SeatOrder::Send(send)) => Some(send.text),
                _ => None,
            })
            .collect()
    }
}

/// with-hide/hide#4185: the running turn reads the message without ending:
/// it leaves the line for the conversation, inside the one reply where it
/// came, and is never a prompt of its own.
#[test]
fn a_message_the_running_turn_took_stands_inside_its_one_reply() {
    let root = tempfile::tempdir().unwrap();
    let mut bot = bot(root.path(), true);
    bot.says("전부 돌릴게요.");
    assert_eq!(bot.page()["queued"][0]["deliverable"], true);
    bot.deliver().unwrap();
    assert_eq!(bot.hand().text, "둘째");
    let on_its_way = bot.page()["queued"][0].clone();
    assert_eq!(on_its_way["delivering"], true);
    assert_eq!(
        bot.deliver(),
        Err("desk_not_deliverable".into()),
        "a second press gives nothing twice"
    );

    bot.answered(Steered::Taken);
    let page = bot.page();
    assert_eq!(page["queued"], json!([]));
    assert_eq!(page["row"]["state"], "thinking", "the turn goes on");
    bot.says("\n\n폰만 돌릴게요.");
    bot.ends(TurnOutcome::Done);
    let page = bot.page();
    let items = page["items"].as_array().unwrap();
    let kinds: Vec<&Value> = items.iter().map(|item| &item["kind"]).collect();
    assert_eq!(kinds, ["user", "reply"], "{items:?}");
    assert_eq!(items[0]["text"], "둘째");
    let place = items[1]["lines"][0].clone();
    assert_eq!(
        (&place["kind"], &place["id"]),
        (&json!("item"), &items[0]["id"])
    );
    assert_eq!(place["at"], "전부 돌릴게요.".len());
    assert!(bot.prompts().is_empty(), "it went once");
}

/// The turn ended before the agent read it: Hide still holds the message and
/// sends it as any waiting one.
#[test]
fn a_message_the_turn_never_took_goes_as_the_next_turn() {
    let root = tempfile::tempdir().unwrap();
    let mut bot = bot(root.path(), true);
    bot.deliver().unwrap();
    bot.ends(TurnOutcome::Done);
    assert!(
        bot.prompts().is_empty(),
        "nothing goes while the agent has not answered"
    );
    bot.answered(Steered::NotTaken);
    assert_eq!(bot.prompts(), ["둘째"]);
}

/// With no word from the agent the message may be in its session already: it
/// stays, says so, and goes again only by the operator's `보내기`.
#[test]
fn a_message_nobody_can_say_was_taken_stops_the_line_until_the_operator_sends_it() {
    let root = tempfile::tempdir().unwrap();
    let mut bot = bot(root.path(), true);
    bot.deliver().unwrap();
    bot.answered(Steered::Unknown);
    bot.ends(TurnOutcome::Done);
    let page = bot.page();
    assert_eq!(page["queued"][0]["failure"], "uncertain");
    assert_eq!(page["queued_paused"], true);
    assert!(bot.prompts().is_empty());
    let send = json!({"thread": 1, "id": bot.waiting});
    event(&mut bot.runtime, "desk_queued_send", send);
    assert_eq!(bot.prompts(), ["둘째"]);
}

/// A process or a Hide that ended before the answer came leaves the same
/// doubt, so neither sends the message on its own.
#[test]
fn a_message_on_its_way_when_the_process_or_hide_ends_is_never_sent_again_by_itself() {
    let root = tempfile::tempdir().unwrap();
    let mut crashed = bot(root.path(), true);
    crashed.deliver().unwrap();
    // The runner waits for the mark to be on disk before it asks the agent.
    if let Some(written) = crashed.hand().receipt {
        written.wait(std::time::Duration::from_secs(30)).unwrap();
    }
    let (runtime, received) = (crashed.runtime, crashed.received);
    drop((runtime, received));

    let (mut runtime, received) = started(root.path());
    event(&mut runtime, "desk_restart", json!({"thread": 1}));
    let page = call(&mut runtime, json!({"read": {"thread": 1}})).unwrap();
    assert_eq!(page["queued"][0]["failure"], "uncertain");
    // Its turn was cut, which the operator leaves (`desk/cut.rs`).
    let items = page["items"].as_array().unwrap();
    let asked = items.iter().find(|item| item["kind"] == "ask").unwrap();
    let leaves =
        json!({"thread": 1, "text": asked["choices"][1], "ask": asked["id"], "way": "choice"});
    call(&mut runtime, json!({"send": leaves})).unwrap();
    let page = call(&mut runtime, json!({"read": {"thread": 1}})).unwrap();
    assert_eq!(page["queued"][0]["failure"], "uncertain");
    assert_eq!(page["queued_paused"], true);
    let went = std::iter::from_fn(|| received.try_recv().ok())
        .any(|order| matches!(order, Order::Seat(_, SeatOrder::Send(_))));
    assert!(!went, "the message was sent again");
}

/// However its process goes while a message is on its way, the thread is not
/// left waiting for an answer that cannot come: the message says nobody
/// knows, and goes on `보내기`.
#[test]
fn a_process_that_goes_while_a_message_is_on_its_way_frees_the_thread() {
    for restarted in [false, true] {
        let root = tempfile::tempdir().unwrap();
        let mut bot = bot(root.path(), true);
        bot.deliver().unwrap();
        if restarted {
            event(&mut bot.runtime, "desk_restart", json!({"thread": 1}));
        } else {
            bot.runtime.test_seat_report(SeatReport::Ended {
                cause: EndCause::Crashed,
                detail: Some("exit 1".into()),
                turn: Some(TurnEnd {
                    tag: bot.turn.tag,
                    outcome: TurnOutcome::Ended,
                }),
                grant: bot.grant,
            });
        }
        let page = bot.page();
        assert_eq!(page["queued"][0]["failure"], "uncertain", "{restarted}");
        assert_eq!(page["queued_paused"], true);
        assert!(bot.prompts().is_empty(), "it was sent again by itself");
        bot.answered(Steered::Taken);
        assert_eq!(bot.page()["queued"][0]["failure"], "uncertain", "too late");
        let send = json!({"thread": 1, "id": bot.waiting});
        event(&mut bot.runtime, "desk_queued_send", send);
        assert_eq!(bot.prompts(), ["둘째"], "{restarted}");
    }
}

/// Where the agent never said it takes one mid-turn, and once ■ was pressed,
/// nothing offers it and the message waits as it always did.
#[test]
fn a_turn_that_takes_no_message_offers_none() {
    let root = tempfile::tempdir().unwrap();
    let mut silent = bot(root.path(), false);
    assert!(silent.page()["queued"][0].get("deliverable").is_none());
    assert_eq!(silent.deliver(), Err("desk_not_deliverable".into()));
    silent.ends(TurnOutcome::Done);
    assert_eq!(silent.prompts(), ["둘째"]);

    let root = tempfile::tempdir().unwrap();
    let mut stopped = bot(root.path(), true);
    stopped.says("답");
    call(&mut stopped.runtime, json!({"stop": {"thread": 1}})).unwrap();
    event(
        &mut stopped.runtime,
        "desk_queued_resume",
        json!({"thread": 1}),
    );
    assert_eq!(stopped.deliver(), Err("desk_not_deliverable".into()));

    // Work the agent began itself, a command's turn, and a stopped line.
    let refuses: [fn(&mut Runtime); 3] = [
        |runtime| runtime.desk.test_seat_mut().turn.as_mut().unwrap().own = true,
        |runtime| {
            let turn = runtime.desk.test_seat_mut().turn.as_mut().unwrap();
            turn.kind = hide_desk::commands::Kind::Command;
        },
        |runtime| runtime.desk.threads.line_mut(1).unwrap().paused = true,
    ];
    for (at, refuse) in refuses.into_iter().enumerate() {
        let root = tempfile::tempdir().unwrap();
        let mut bot = bot(root.path(), true);
        assert_eq!(bot.page()["queued"][0]["deliverable"], true);
        refuse(&mut bot.runtime);
        assert!(bot.page()["queued"][0].get("deliverable").is_none(), "{at}");
        assert_eq!(bot.deliver(), Err("desk_not_deliverable".into()), "{at}");
    }
}

/// ■ before the agent did anything takes back what it was given too, in the
/// order it was sent; once it did something, all of it stays.
#[test]
fn a_stop_takes_the_delivered_message_back_with_the_one_that_began_the_turn() {
    for worked in [false, true] {
        let root = tempfile::tempdir().unwrap();
        let mut bot = bot(root.path(), true);
        bot.says("답");
        bot.ends(TurnOutcome::Done);
        bot.turn = sent(&bot.received);
        bot.waiting = waits(&mut bot.runtime, "셋째");
        bot.deliver().unwrap();
        bot.answered(Steered::Taken);
        if worked {
            bot.says("시작");
        }
        let stopped = call(&mut bot.runtime, json!({"stop": {"thread": 1}})).unwrap();
        if !worked {
            let taken = json!({"stop_taken": {"thread": 1, "item": stopped["item"]}});
            call(&mut bot.runtime, taken).unwrap();
        }
        bot.ends(TurnOutcome::Cancelled);
        let users = bot.users();
        if worked {
            assert_eq!(stopped["back"], Value::Null);
            assert_eq!(users, ["둘째", "셋째"]);
        } else {
            assert_eq!(stopped["back"]["text"], "둘째\n셋째");
            assert!(users.is_empty(), "{users:?}");
        }
    }
}

/// A message still on its way when ■ is pressed is read by no turn, whatever
/// the agent answers: it waits in the stopped line, and only what began the
/// turn goes back to the box.
#[test]
fn a_stop_before_the_answer_leaves_the_message_waiting_in_the_stopped_line() {
    for (answer, failure) in [
        (Steered::Taken, Value::Null),
        (Steered::NotTaken, Value::Null),
        (Steered::Unknown, json!("uncertain")),
    ] {
        let root = tempfile::tempdir().unwrap();
        let mut bot = bot(root.path(), true);
        bot.says("답");
        bot.deliver().unwrap();
        let stopped = call(&mut bot.runtime, json!({"stop": {"thread": 1}})).unwrap();
        assert_eq!(stopped["back"], Value::Null, "the turn had written");
        bot.answered(answer);
        bot.ends(TurnOutcome::Cancelled);
        let page = bot.page();
        assert_eq!(page["queued"][0]["id"], bot.waiting, "{answer:?}");
        assert_eq!(page["queued"][0]["failure"], failure, "{answer:?}");
        assert_eq!(page["queued_paused"], true);
        assert!(bot.users().is_empty(), "it stands in one place");
        assert!(bot.prompts().is_empty());
        event(&mut bot.runtime, "desk_queued_resume", json!({"thread": 1}));
        assert_eq!(bot.prompts(), ["둘째"], "once, {answer:?}");
    }
}

/// ■ after the bot took a message and did nothing with it yet gives that one
/// back; what it did before stays. A window that never says it holds the
/// words leaves them in the conversation.
#[test]
fn a_stop_right_after_a_delivery_gives_back_the_delivered_message_alone() {
    for held in [true, false] {
        let root = tempfile::tempdir().unwrap();
        let mut bot = bot(root.path(), true);
        bot.runtime
            .test_seat_report(SeatReport::Prompted { tag: bot.turn.tag });
        bot.says("전부 돌릴게요.");
        bot.deliver().unwrap();
        bot.answered(Steered::Taken);
        let stopped = call(&mut bot.runtime, json!({"stop": {"thread": 1}})).unwrap();
        assert_eq!(stopped["back"]["text"], "둘째");
        assert_eq!(stopped["thread_leaves"], json!(null));
        assert_eq!(
            call(&mut bot.runtime, json!({"stop": {"thread": 1}})).unwrap()["back"],
            Value::Null,
            "a second ■ gives nothing twice"
        );
        if held {
            let taken = json!({"stop_taken": {"thread": 1, "item": stopped["item"]}});
            call(&mut bot.runtime, taken).unwrap();
        }
        bot.ends(TurnOutcome::Cancelled);
        let page = bot.page();
        assert_eq!(page["queued"], json!([]));
        let reply = page["items"].as_array().unwrap().last().unwrap();
        assert_eq!(reply["text"], "전부 돌릴게요.");
        assert_eq!(reply["end"]["reason"], "interrupted");
        let kept: &[&str] = if held { &[] } else { &["둘째"] };
        assert_eq!(bot.users(), kept);
        assert!(bot.prompts().is_empty());
        // The agent is told which one went, not "the last": the message that
        // began the turn still stands.
        let go_on = json!({"send": {"thread": 1, "text": "계속해"}});
        call(&mut bot.runtime, go_on).unwrap();
        let next = bot.prompts().remove(0);
        assert_eq!(next.contains("\"둘째\""), held, "{next}");
        assert!(!next.contains("먼저") && next.ends_with("계속해"), "{next}");
    }
}

/// `✕` and `모두 지우기` leave alone a message the agent may have by now, and
/// a line cleared after ■ goes on with the next message.
#[test]
fn a_message_on_its_way_can_not_be_taken_out_and_a_cleared_line_goes_on() {
    let root = tempfile::tempdir().unwrap();
    let mut bot = bot(root.path(), true);
    waits(&mut bot.runtime, "셋째");
    bot.deliver().unwrap();
    let remove = json!({"thread": 1, "id": bot.waiting});
    event(&mut bot.runtime, "desk_queued_remove", remove);
    event(&mut bot.runtime, "desk_queued_clear", json!({"thread": 1}));
    let queued = bot.page()["queued"].clone();
    assert_eq!(queued.as_array().unwrap().len(), 1);
    assert_eq!(queued[0]["id"], bot.waiting);
    bot.answered(Steered::Taken);
    assert_eq!(bot.users(), ["둘째"]);

    waits(&mut bot.runtime, "넷째");
    call(&mut bot.runtime, json!({"stop": {"thread": 1}})).unwrap();
    bot.ends(TurnOutcome::Cancelled);
    event(&mut bot.runtime, "desk_queued_clear", json!({"thread": 1}));
    call(
        &mut bot.runtime,
        json!({"send": {"thread": 1, "text": "다섯째"}}),
    )
    .unwrap();
    assert_eq!(bot.prompts(), ["다섯째"]);
}

/// Only the operator's own words go into a running turn: an automation's and
/// another bot's wait, and so do the operator's that need a turn of their
/// own or stand somewhere already.
#[test]
fn only_words_of_the_operators_own_are_offered() {
    let root = tempfile::tempdir().unwrap();
    let mut bot = bot(root.path(), true);
    bot.runtime.agent_commands.lists.insert(
        AdapterId::CLAUDE,
        vec![hide_desk::commands::Command {
            name: "/compact".into(),
            description: String::new(),
            hint: None,
        }],
    );
    let authors = [
        DeskThreadOpener::Automation {
            id: "a".into(),
            name: "아침".into(),
            day: "12-22".into(),
            run: None,
        },
        DeskThreadOpener::Bot {
            id: "b".into(),
            name: "다른 봇".into(),
        },
    ];
    for author in authors {
        let body = bot.runtime.desk.threads.body_mut(1).unwrap();
        body.queued[0].author = author;
        assert!(bot.page()["queued"][0].get("deliverable").is_none());
        assert_eq!(bot.deliver(), Err("desk_not_deliverable".into()));
    }
    let body = bot.runtime.desk.threads.body_mut(1).unwrap();
    body.queued[0].author = DeskThreadOpener::default();
    let plain = body.queued[0].clone();
    assert_eq!(bot.page()["queued"][0]["deliverable"], true);
    // A command, words of the small ask window's, ones that stand in the
    // conversation already, and ones nobody can say were taken.
    let kept: [fn(&mut DeskQueuedMessage); 4] = [
        |message| message.text = "/compact".into(),
        |message| {
            message.hotkey = Some(DeskHotkeyAsk {
                picked: None,
                pick: None,
            })
        },
        |message| message.placed = true,
        |message| message.handing = true,
    ];
    for (at, keep) in kept.into_iter().enumerate() {
        let body = bot.runtime.desk.threads.body_mut(1).unwrap();
        body.queued[0] = plain.clone();
        keep(&mut body.queued[0]);
        assert!(bot.page()["queued"][0].get("deliverable").is_none(), "{at}");
        assert_eq!(bot.deliver(), Err("desk_not_deliverable".into()), "{at}");
    }
}

/// An agent that asks for a sign-in took nothing of its turn: what the turn
/// was given waits again behind the message that began it.
#[test]
fn a_refused_sign_in_puts_a_delivered_message_back_in_the_line() {
    let root = tempfile::tempdir().unwrap();
    let mut bot = bot(root.path(), true);
    bot.says("답");
    bot.ends(TurnOutcome::Done);
    bot.turn = sent(&bot.received);
    bot.waiting = waits(&mut bot.runtime, "셋째");
    bot.deliver().unwrap();
    bot.answered(Steered::Taken);
    bot.runtime.test_seat_report(SeatReport::OpenFailed {
        adapter: AdapterId::CLAUDE,
        error: OpenError::Login,
        turn: bot.turn.tag,
    });
    let page = bot.page();
    let queued = page["queued"].as_array().unwrap();
    let texts: Vec<&Value> = queued.iter().map(|message| &message["text"]).collect();
    assert_eq!(texts, ["둘째", "셋째"]);
    assert!(bot.users().is_empty());
}

/// Of several messages a turn did nothing with, one that picked a bot with
/// `@` stays in the conversation, as one that began a turn does, and the rest
/// go back.
#[test]
fn a_stop_leaves_a_delivered_message_that_picked_a_bot_and_gives_back_the_others() {
    let root = tempfile::tempdir().unwrap();
    let mut bot = bot(root.path(), true);
    bot.says("전부 돌릴게요.");
    let line = bot.runtime.desk.threads.line_mut(1).unwrap();
    line.named.push(bot.waiting);
    bot.deliver().unwrap();
    bot.answered(Steered::Taken);
    for text in ["셋째", "넷째"] {
        bot.waiting = waits(&mut bot.runtime, text);
        bot.deliver().unwrap();
        bot.answered(Steered::Taken);
    }
    let stopped = call(&mut bot.runtime, json!({"stop": {"thread": 1}})).unwrap();
    assert_eq!(stopped["back"]["text"], "셋째\n넷째");
    let taken = json!({"stop_taken": {"thread": 1, "item": stopped["item"]}});
    call(&mut bot.runtime, taken).unwrap();
    bot.ends(TurnOutcome::Cancelled);
    assert_eq!(bot.users(), ["둘째"]);
}
