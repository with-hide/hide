use std::path::Path;
use std::sync::mpsc::Receiver;

use hide_desk::AdapterId;
use hide_desk::session::Steered;
use serde_json::{Value, json};

use crate::runtime::Runtime;
use crate::runtime::desk::seat::{EndCause, Hand, SeatOrder, SeatReport, TurnEnd, TurnOutcome};
use crate::runtime::desk::tests::{event, opened, sent};
use crate::runtime::desk::thread_call::tests::{call, started};
use crate::runtime::desk::{Order, seat};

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
    assert_eq!(page["queued_paused"], true);
    let went = std::iter::from_fn(|| received.try_recv().ok())
        .any(|order| matches!(order, Order::Seat(_, SeatOrder::Send(_))));
    assert!(!went, "the message was sent again");

    let other = tempfile::tempdir().unwrap();
    let mut ended = bot(other.path(), true);
    ended.deliver().unwrap();
    let (grant, tag) = (ended.grant, ended.turn.tag);
    ended.runtime.test_seat_report(SeatReport::Ended {
        cause: EndCause::Crashed,
        detail: Some("exit 1".into()),
        turn: Some(TurnEnd {
            tag,
            outcome: TurnOutcome::Ended,
        }),
        grant,
    });
    event(&mut ended.runtime, "desk_restart", json!({"thread": 1}));
    assert_eq!(ended.page()["queued"][0]["failure"], "uncertain");
    assert!(ended.prompts().is_empty());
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
        let page = bot.page();
        let users: Vec<&Value> = page["items"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|item| item["kind"] == "user")
            .map(|item| &item["text"])
            .collect();
        if worked {
            assert_eq!(stopped["back"], Value::Null);
            assert_eq!(users, ["둘째", "셋째"]);
        } else {
            assert_eq!(stopped["back"]["text"], "둘째\n셋째");
            assert!(users.is_empty(), "{users:?}");
        }
    }
}
