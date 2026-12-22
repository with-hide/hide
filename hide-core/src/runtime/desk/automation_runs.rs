//! A thread whose bot runs several automations (with-hide/hide#4305): each
//! turn is one run's, so what its agent reports, how it ends and what of it
//! still waits are that run's, whatever order things come in (ADR 0070, A
//! run's turn).

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::mpsc::Receiver;

use hide_desk::session::Steered;
use serde_json::{Value, json};

use super::automation_posts::{ROOM, automations, book, core, later, records, show};
use super::seat::{EndCause, SeatOrder, TurnEnd, TurnOutcome};
use super::tests::{event, opened_in, runtime, stop};
use super::thread_call::tests::call as thread_call;
use super::worker::Order;
use super::{OpenError, Report, SeatReport};
use crate::automations::{Outcome, RunState};
use crate::desk::AdapterId;
use crate::runtime::Runtime;

/// A message that went to the thread's agent, which began a turn.
#[derive(Clone, Debug)]
struct Prompt {
    tag: u64,
    thread: u64,
    adapter: AdapterId,
    text: String,
}

/// A work thread of the default bot, its first turn under way in a seat,
/// and the automations its bot made there, which wake it.
struct Work {
    runtime: Runtime,
    received: Receiver<Order>,
    thread: u64,
    /// The clock each step hands on.
    now: u64,
}

impl Work {
    fn new(root: &Path) -> (Self, Prompt) {
        let (mut runtime, received) = core(root);
        // A seat for the bot's conversation beside the thread's.
        runtime.desk.stored.settings.threads_cap = Some(2);
        thread_call(
            &mut runtime,
            json!({"send": {"text": "watch the two pull requests", "intent": "work"}}),
        )
        .unwrap();
        let mut work = Self {
            runtime,
            received,
            thread: 1,
            now: crate::runtime::unix_milliseconds(),
        };
        let first = work.sent().expect("the post's turn");
        assert_eq!(first.thread, work.thread);
        (work, first)
    }

    /// An automation the bot makes from the turn under way in the thread.
    fn add(&mut self, grant: u64, name: &str) -> String {
        let draft = serde_json::from_value(json!({
            "name": name, "task": format!("look at {name}"), "bot": {"id": "hide"},
            "schedule": {"kind": "daily", "time": later()},
        }))
        .unwrap();
        self.runtime
            .automation_call_by(
                crate::automations::Call::Add(draft),
                Some(&crate::workspace_control::desk_caller_id(grant)),
            )
            .0
            .expect("made")["id"]
            .as_str()
            .unwrap()
            .to_owned()
    }

    /// Hide starts again: it reads the threads and then the automations'
    /// book, and only then starts what sends messages (`handle.rs`).
    fn start_again(&mut self, root: &Path) {
        let automations = self.runtime.automation_book();
        self.runtime.desk.threads.test_saved();
        let (mut runtime, received) = runtime(root);
        let mut desk = crate::desk::restore(&root.join("state"));
        desk.stored.settings.enabled = true;
        desk.stored.settings.threads_cap = Some(2);
        runtime.install_desk_store(desk);
        let stored = crate::automations::Stored {
            automations,
            ..Default::default()
        };
        book(&mut runtime, root, stored);
        event(&mut runtime, "desk_select", json!({"agent": "claude"}));
        runtime.snapshot_delta_payload(0);
        self.runtime = runtime;
        self.received = received;
    }

    /// The next prompt that went to the thread's agent, none when none did;
    /// the main bot's own prompts pass by.
    fn sent(&mut self) -> Option<Prompt> {
        while let Ok(order) = self.received.try_recv() {
            if let Order::Seat(_, SeatOrder::Send(send)) = order
                && send.thread != ROOM
            {
                return Some(Prompt {
                    tag: send.tag,
                    thread: send.thread,
                    adapter: send.adapter,
                    text: send.text,
                });
            }
        }
        None
    }

    fn seat(&self) -> usize {
        self.runtime.desk.seats.of(self.thread).expect("its seat")
    }

    fn open(&mut self, send: &Prompt) -> u64 {
        let seat = self.seat();
        opened_in(&mut self.runtime, seat, send.adapter)
    }

    /// The agent of process `grant` reports how the run it works on ended.
    fn report(&mut self, grant: u64, outcome: Outcome, note: &str) -> Result<Value, String> {
        self.runtime
            .automation_call_by(
                crate::automations::Call::Report {
                    outcome,
                    note: Some(note.into()),
                },
                Some(&crate::workspace_control::desk_caller_id(grant)),
            )
            .0
    }

    /// Turn `send` says `words`, if any, and ends `outcome`.
    fn end(&mut self, send: &Prompt, words: &str, outcome: TurnOutcome) {
        let seat = self.seat();
        let said = (!words.is_empty()).then(|| SeatReport::Text {
            tag: send.tag,
            text: words.into(),
        });
        let ended = SeatReport::TurnEnded {
            tag: send.tag,
            outcome,
        };
        for report in said.into_iter().chain([ended]) {
            self.runtime.desk_report(Report::Seat(seat, report));
        }
        self.runtime.snapshot_delta_payload(0);
    }

    /// The process `grant` of turn `send` dies under it.
    fn crash(&mut self, send: &Prompt, grant: u64) {
        let ended = SeatReport::Ended {
            cause: EndCause::Crashed,
            detail: None,
            turn: Some(TurnEnd {
                tag: send.tag,
                outcome: TurnOutcome::Ended,
            }),
            grant,
        };
        let seat = self.seat();
        self.runtime.desk_report(Report::Seat(seat, ended));
        self.runtime.snapshot_delta_payload(0);
    }

    /// `지금 전달` on waiting message `id`, whose agent, the process `grant`,
    /// takes messages mid-turn and says `steered` of it.
    fn deliver(&mut self, grant: u64, id: u64, steered: Steered) -> Result<Value, String> {
        let seat = self.seat();
        self.runtime.desk.seats.get_mut(seat).unwrap().steers = true;
        let thread = self.thread;
        let deliver = json!({"deliver": {"thread": thread, "id": id}});
        let pressed = thread_call(&mut self.runtime, deliver)?;
        let handed = SeatReport::Handed {
            grant,
            message: id,
            steered,
        };
        self.runtime.desk_report(Report::Seat(seat, handed));
        Ok(pressed)
    }

    /// The thread's waiting messages, each with whether it is a run's.
    fn waiting(&self) -> Vec<(u64, bool)> {
        let body = self.runtime.desk.threads.body(self.thread);
        body.into_iter()
            .flat_map(|body| &body.queued)
            .map(|message| (message.id, message.author.run().is_some()))
            .collect()
    }

    fn write(&mut self, text: &str) {
        let thread = self.thread;
        thread_call(
            &mut self.runtime,
            json!({"send": {"thread": thread, "text": text}}),
        )
        .unwrap();
    }

    fn run(&mut self, id: &str) -> u64 {
        automations(&mut self.runtime, json!({"call": "run", "id": id})).unwrap()["run"]
            .as_u64()
            .unwrap()
    }

    /// The clock follows every run once more. The words of a thread nothing
    /// held were let go, and are read again for its run, which Hide does off
    /// the lock (`desk_load_owed_bodies`).
    fn tick(&mut self) {
        self.now += 2_000;
        if self.runtime.automation_wakes(self.thread)
            && self.runtime.desk.threads.body(self.thread).is_none()
        {
            let dir = self.runtime.desk.threads.dir().expect("its folder");
            let body = crate::desk::thread_store::read_body(&dir, self.thread);
            self.runtime.desk_owed_body_read(self.thread, body);
        }
        self.runtime.snapshot_delta_payload(0);
        self.runtime.tick_automations(self.now);
    }

    fn state(&mut self, id: &str) -> Value {
        records(&mut self.runtime, id)[0]["state"].clone()
    }

    /// The replies of the thread its main bot was handed, in order.
    fn told(&self) -> Vec<String> {
        self.runtime
            .desk
            .threads
            .body(ROOM)
            .map(|body| {
                body.conversation
                    .items
                    .iter()
                    .filter_map(|item| match item {
                        crate::model::DeskItem::Letter {
                            thread: Some(_),
                            body,
                            ..
                        } => Some(body.clone()),
                        _ => None,
                    })
                    .collect()
            })
            .unwrap_or_default()
    }
}

/// Two automations that wake one thread, both runs' messages waiting behind
/// the turn that made them, which ends now: their ids and the first one's
/// turn.
fn both_wait(root: &Path) -> (Work, [String; 2], Prompt) {
    let (mut work, first) = Work::new(root);
    let grant = work.open(&first);
    let ids = ["#1", "#2"].map(|name| work.add(grant, name));
    for id in &ids {
        work.run(id);
    }
    work.end(&first, "watching", TurnOutcome::Done);
    let send = work.sent().expect("the first run's turn");
    assert!(send.text.starts_with("look at #1"), "{}", send.text);
    (work, ids, send)
}

/// with-hide/hide#4305: with two runs going in one thread, each report is
/// the run's whose message the bot is answering, and so is the run without
/// one.
#[test]
fn a_report_is_the_run_s_whose_turn_makes_it() {
    let root = tempfile::tempdir().unwrap();
    let (mut work, [one, two], first) = both_wait(root.path());
    let grant = work.open(&first);
    work.report(grant, Outcome::Unchecked, "one").unwrap();
    work.end(&first, "could not look", TurnOutcome::Done);
    let second = work.sent().expect("the second run's turn");
    assert!(second.text.starts_with("look at #2"), "{}", second.text);
    let grant = work.open(&second);
    work.report(grant, Outcome::Found, "two").unwrap();
    work.end(&second, "it is merged", TurnOutcome::Done);
    work.tick();
    for (id, outcome, note) in [(&one, "unchecked", "one"), (&two, "found", "two")] {
        let run = &records(&mut work.runtime, id)[0];
        assert_eq!(
            (&run["state"], &run["outcome"], &run["note"]),
            (&json!("succeeded"), &json!(outcome), &json!(note)),
            "{run}"
        );
    }
}

/// The same for what the main bot is told: a found run's reply reaches it
/// though the run after it is quiet, and a quiet run's does not though the
/// run after it found something.
#[test]
fn the_main_bot_is_told_the_found_run_and_not_the_quiet_one_beside_it() {
    for (quiet, words) in [(0, "found by #2"), (1, "found by #1")] {
        let root = tempfile::tempdir().unwrap();
        let (mut work, _, first) = both_wait(root.path());
        let mut send = first;
        for at in 0..2 {
            let grant = work.open(&send);
            if at == quiet {
                work.report(grant, Outcome::Nothing, "quiet").unwrap();
            }
            work.end(&send, &format!("found by #{}", at + 1), TurnOutcome::Done);
            if at == 0 {
                send = work.sent().expect("the second run's turn");
            }
        }
        work.tick();
        work.runtime.tick_desk_results(u64::MAX);
        assert_eq!(work.told(), [words], "the quiet run was #{}", quiet + 1);
    }
}

/// A run that ends with no words has no result: the reply before it is a
/// quiet run's, which nobody is told.
#[test]
fn a_run_that_said_nothing_does_not_return_the_quiet_run_s_reply_before_it() {
    let root = tempfile::tempdir().unwrap();
    let (mut work, [_, two], first) = both_wait(root.path());
    let grant = work.open(&first);
    work.report(grant, Outcome::Nothing, "quiet").unwrap();
    work.end(&first, "nothing new", TurnOutcome::Done);
    let second = work.sent().expect("the second run's turn");
    work.open(&second);
    work.end(&second, "", TurnOutcome::Done);
    work.tick();
    assert_eq!(work.state(&two), "succeeded");
    work.runtime.tick_desk_results(u64::MAX);
    assert_eq!(work.told(), Vec::<String>::new());
}

/// A run that calls the operator goes until they answer and calls once more
/// when they put it off, with its own words, or its automation's name where
/// it left none, however the turn of the next run behind it ends.
#[test]
fn a_run_that_calls_goes_until_it_is_answered_with_the_next_run_behind_it() {
    for (said, asked, behind) in [
        ("time to stretch", "time to stretch", "done"),
        ("", "#1", "done"),
        ("time to stretch", "time to stretch", "failed"),
        ("time to stretch", "time to stretch", "stopped"),
        ("time to stretch", "time to stretch", "crashed"),
    ] {
        let root = tempfile::tempdir().unwrap();
        let (mut work, [one, _], first) = both_wait(root.path());
        let edit = json!({"call": "edit", "id": one, "notify": "call"});
        automations(&mut work.runtime, edit).unwrap();
        work.open(&first);
        work.end(&first, said, TurnOutcome::Done);
        let second = work.sent().expect("the second run's turn");
        let grant = work.open(&second);
        work.tick();
        match behind {
            "failed" => work.end(&second, "it is merged", TurnOutcome::Failed(None)),
            "stopped" => {
                stop(&mut work.runtime, Some(1));
                work.end(&second, "it is merged", TurnOutcome::Cancelled);
            }
            "crashed" => work.crash(&second, grant),
            _ => work.end(&second, "it is merged", TurnOutcome::Done),
        }
        for choice in [1, 0] {
            for _ in 0..3 {
                work.tick();
            }
            let ask = show(&mut work.runtime, &one)["thread"]["ask"].clone();
            assert_eq!(
                (&ask["call"], &ask["question"]),
                (&json!(true), &json!(asked)),
                "{behind}: {ask}"
            );
            assert_eq!(work.state(&one), "running", "{behind}");
            let answer = json!({"send": {
                "thread": 1, "text": ask["choices"][choice], "ask": ask["item"], "way": "choice",
            }});
            thread_call(&mut work.runtime, answer).unwrap();
            if choice == 1 {
                let again = show(&mut work.runtime, &one)["again_at_unix_ms"].clone();
                assert_eq!(work.state(&one), "running", "{behind}");
                work.now = again.as_u64().expect("it calls again then");
            }
        }
        work.tick();
        assert_eq!(work.state(&one), "succeeded", "{behind}");
        assert!(work.sent().is_none(), "no answer wakes an agent");
    }
}

/// The answer to a call whose run was stopped says nothing of the run that
/// goes now: that one ends by its own turn and its own call.
#[test]
fn an_old_call_s_answer_leaves_the_next_run_going() {
    for choice in [0, 1] {
        let root = tempfile::tempdir().unwrap();
        let (mut work, first) = Work::new(root.path());
        let grant = work.open(&first);
        let id = work.add(grant, "#1");
        let edit = json!({"call": "edit", "id": id, "notify": "call"});
        automations(&mut work.runtime, edit).unwrap();
        let run = work.run(&id);
        work.end(&first, "watching", TurnOutcome::Done);
        let called = work.sent().expect("the run's turn");
        work.open(&called);
        work.end(&called, "time to stretch", TurnOutcome::Done);
        work.tick();
        let ask = show(&mut work.runtime, &id)["thread"]["ask"].clone();
        assert_eq!(ask["call"], true, "{ask}");
        let stop = json!({"call": "run_stop", "id": id, "run": run});
        automations(&mut work.runtime, stop).unwrap();
        work.run(&id);
        let next = work.sent().expect("the next run's turn");
        work.open(&next);
        let answer = json!({"send": {
            "thread": 1, "text": ask["choices"][choice], "ask": ask["item"], "way": "choice",
        }});
        thread_call(&mut work.runtime, answer).unwrap();
        work.tick();
        let shown = show(&mut work.runtime, &id);
        assert_eq!(shown["records"][0]["state"], "running", "{shown}");
        assert!(shown["again_at_unix_ms"].is_null(), "{shown}");
        work.end(&next, "stretch again", TurnOutcome::Done);
        work.tick();
        let ask = show(&mut work.runtime, &id)["thread"]["ask"].clone();
        assert_eq!(ask["question"], "stretch again", "its own call: {ask}");
    }
}

/// The operator's words given to a run's turn (`지금 전달`) leave the turn that
/// run's; the next run's message is given to no turn but its own.
#[test]
fn words_given_to_a_run_s_turn_stay_in_it_and_a_run_s_message_is_given_to_none() {
    let root = tempfile::tempdir().unwrap();
    let (mut work, [one, two], first) = both_wait(root.path());
    let grant = work.open(&first);
    work.write("only the open ones");
    let [(run, true), (mine, false)] = work.waiting()[..] else {
        panic!("{:?}", work.waiting());
    };
    assert_eq!(
        work.deliver(grant, run, Steered::Taken),
        Err("desk_not_deliverable".to_owned())
    );
    work.deliver(grant, mine, Steered::Taken).unwrap();
    assert_eq!(work.waiting(), [(run, true)]);
    work.report(grant, Outcome::Found, "one").unwrap();
    work.end(&first, "two are open", TurnOutcome::Done);
    let second = work.sent().expect("the second run's turn");
    let grant = work.open(&second);
    work.report(grant, Outcome::Found, "two").unwrap();
    work.end(&second, "it is merged", TurnOutcome::Done);
    work.tick();
    for (id, note) in [(&one, "one"), (&two, "two")] {
        let run = &records(&mut work.runtime, id)[0];
        assert_eq!(
            (&run["state"], &run["note"]),
            (&json!("succeeded"), &json!(note)),
            "{run}"
        );
    }
}

/// The quiet run that makes its automation one that found nothing for long is
/// told as that automation's, and the found run beside it is not told as such.
#[test]
fn a_long_quiet_automation_is_named_with_its_own_result_alone() {
    let root = tempfile::tempdir().unwrap();
    let (mut work, [one, _], first) = both_wait(root.path());
    let since = work.now - 20 * 24 * 60 * 60 * 1000;
    let automation = work.runtime.test_automation_mut(&one);
    automation.created_at_unix_ms = since;
    automation.bot_run.outcomes.quiet = crate::automations::QUIET_ASK_RUNS - 1;
    let grant = work.open(&first);
    work.report(grant, Outcome::Nothing, "quiet").unwrap();
    work.end(&first, "nothing new", TurnOutcome::Done);
    let second = work.sent().expect("the second run's turn");
    work.open(&second);
    work.end(&second, "it is merged", TurnOutcome::Done);
    work.tick();
    work.runtime.tick_desk_results(u64::MAX);
    let told = std::iter::from_fn(|| work.received.try_recv().ok())
        .find_map(|order| match order {
            Order::Seat(_, SeatOrder::Send(send)) if send.thread == ROOM => Some(send.text),
            _ => None,
        })
        .expect("the main bot is told");
    assert!(
        told.contains(&format!(
            "[Result #1] [Automation {one} \"#1\" has found nothing since"
        )),
        "{told}"
    );
    assert!(told.contains("[Result #1] it is merged"), "{told}");
}

/// A stop of Hide that saved a run's turn as begun and not that its message
/// left the line leaves the message to begin the run, once.
#[test]
fn a_run_whose_message_still_waits_after_a_stop_of_hide_begins_once() {
    let root = tempfile::tempdir().unwrap();
    let (mut work, first) = Work::new(root.path());
    let grant = work.open(&first);
    let id = work.add(grant, "#1");
    work.run(&id);
    let threads = &mut work.runtime.desk.threads;
    let item = threads.body(1).unwrap().queued[0].id;
    threads.line_mut(1).unwrap().run = Some(crate::desk::thread_store::ThreadRun {
        automation: id.clone(),
        item,
        ended: None,
    });
    threads.changed(1);
    work.start_again(root.path());
    work.tick();
    let run = work.sent().expect("the run's turn");
    let grant = work.open(&run);
    work.report(grant, Outcome::Found, "once").unwrap();
    work.end(&run, "it is merged", TurnOutcome::Done);
    work.tick();
    assert_eq!(work.state(&id), "succeeded");
    assert!(work.sent().is_none(), "its message goes once");
}

/// A run stopped or removed while its message waits behind another turn
/// never runs, not even when the operator brings a cleared line back.
#[test]
fn a_run_ended_while_its_message_waits_never_runs() {
    for how in ["stopped", "removed", "cleared and brought back"] {
        let root = tempfile::tempdir().unwrap();
        let (mut work, first) = Work::new(root.path());
        let grant = work.open(&first);
        let id = work.add(grant, "#1");
        let run = work.run(&id);
        let thread = json!({"thread": work.thread});
        match how {
            "stopped" => {
                automations(
                    &mut work.runtime,
                    json!({"call": "run_stop", "id": id, "run": run}),
                )
                .unwrap();
            }
            "removed" => {
                automations(&mut work.runtime, json!({"call": "remove", "id": id})).unwrap();
            }
            _ => {
                assert!(event(
                    &mut work.runtime,
                    "desk_queued_clear",
                    thread.clone()
                ));
                work.tick();
                assert_eq!(work.state(&id), "stopped");
                assert!(event(
                    &mut work.runtime,
                    "desk_queued_restore",
                    thread.clone()
                ));
                event(&mut work.runtime, "desk_queued_resume", thread);
            }
        }
        work.end(&first, "watching", TurnOutcome::Done);
        assert!(work.sent().is_none(), "{how}: its message went");
        assert!(
            work.runtime
                .desk
                .threads
                .body(1)
                .is_none_or(|body| body.queued.is_empty()),
            "{how}: its message still waits"
        );
    }
}

/// A run whose turn failed or was stopped ended so, though the operator's
/// message that waited behind it is answered before the clock looks.
#[test]
fn a_run_whose_turn_did_not_finish_never_ends_as_one_that_found_something() {
    let failed = || TurnOutcome::Failed(Some("overloaded".into()));
    for (outcome, pressed, state) in [
        (failed(), false, "failed"),
        (TurnOutcome::Cancelled, true, "stopped"),
    ] {
        let root = tempfile::tempdir().unwrap();
        let (mut work, first) = Work::new(root.path());
        let grant = work.open(&first);
        let id = work.add(grant, "#1");
        work.run(&id);
        work.write("and the build?");
        work.end(&first, "watching", TurnOutcome::Done);
        let run = work.sent().expect("the run's turn");
        work.open(&run);
        if pressed {
            stop(&mut work.runtime, Some(1));
            event(
                &mut work.runtime,
                "desk_queued_resume",
                json!({"thread": 1}),
            );
        }
        work.end(&run, "looking", outcome);
        let mine = work.sent().expect("the operator's message goes on");
        assert_eq!(mine.text, "and the build?");
        let grant = work.open(&mine);
        assert_eq!(
            work.report(grant, Outcome::Found, "not a run's turn"),
            Err("automation_report_no_run".to_owned())
        );
        work.end(&mine, "the build is green", TurnOutcome::Done);
        work.tick();
        assert_eq!(work.state(&id), state);
        let shown = show(&mut work.runtime, &id);
        assert!(
            shown["outcomes"].get("found_at_unix_ms").is_none(),
            "{shown}"
        );
    }
}

/// The same with the next run of the thread behind it, whose turn is its
/// own: the one that failed stays failed and the next one's result counts.
#[test]
fn a_run_that_failed_stays_failed_beside_the_next_run_that_finished() {
    let root = tempfile::tempdir().unwrap();
    let (mut work, [one, two], first) = both_wait(root.path());
    work.open(&first);
    work.end(&first, "looking", TurnOutcome::Failed(None));
    let second = work.sent().expect("the second run's turn");
    work.open(&second);
    work.end(&second, "it is merged", TurnOutcome::Done);
    work.tick();
    assert_eq!(work.state(&one), "failed");
    assert_eq!(work.state(&two), "succeeded");
}

/// A run whose message its agent refused for the sign-in stops its
/// automation, and signing in again sends nothing of the run that ended.
#[test]
fn a_run_refused_for_the_sign_in_does_not_go_once_signed_in_again() {
    let root = tempfile::tempdir().unwrap();
    let (mut work, first) = Work::new(root.path());
    let grant = work.open(&first);
    let id = work.add(grant, "#1");
    work.run(&id);
    work.end(&first, "watching", TurnOutcome::Done);
    let run = work.sent().expect("the run's turn");
    let seat = work.seat();
    work.runtime.desk_report(Report::Seat(
        seat,
        SeatReport::OpenFailed {
            adapter: run.adapter,
            error: OpenError::Login,
            turn: run.tag,
        },
    ));
    work.tick();
    assert_eq!(
        show(&mut work.runtime, &id)["paused"]["reason"],
        "login_expired"
    );
    event(&mut work.runtime, "desk_restart", json!({"thread": 1}));
    assert!(work.sent().is_none(), "the ended run's message went");
}

/// A run, by its automation's id and its number.
type Key = (String, u64);

/// How a run's last turn ended, as the test saw it end.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Ended {
    Done,
    Stopped,
    Failed,
}

/// The seeds the order test takes and the steps of each: fixed, so a run of
/// it is the same everywhere and costs the same.
const SEEDS: std::ops::Range<u64> = 0..30;
const STEPS: usize = 60;

/// Two automations of one work thread, driven in any order beside the
/// operator, and what the test knows of their runs from outside: which run
/// each turn is, how it ended and what it reported.
struct Machine<'a> {
    work: Work,
    root: &'a Path,
    /// splitmix64: a seed names one order for good.
    random: u64,
    /// The turn under way, and whether its process opened.
    turn: Option<(Prompt, bool)>,
    /// The process of the thread's seat, whose id its agent's reports carry.
    grant: u64,
    /// The run whose message last began a turn, and how its last turn ended.
    at_work: Option<Key>,
    ended: BTreeMap<Key, Option<Ended>>,
    notes: BTreeMap<Key, String>,
    /// What the turns of each run said.
    words: BTreeMap<Key, Vec<String>>,
    outcomes: BTreeMap<Key, Outcome>,
    /// The automation whose runs call the operator, on every other seed, and
    /// the runs whose call they answered done.
    calling: Option<String>,
    answered: Vec<Key>,
    said: u32,
}

impl Machine<'_> {
    fn pick(&mut self, count: usize) -> usize {
        self.random = self.random.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.random;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        usize::try_from((z ^ (z >> 31)) % count as u64).unwrap()
    }

    /// The runs the book holds, each with its state and its note.
    fn runs(&self) -> BTreeMap<Key, (RunState, Option<String>)> {
        self.work
            .runtime
            .automation_book()
            .iter()
            .flat_map(|automation| {
                automation.runs().map(move |run| {
                    (
                        (automation.id.clone(), run.number),
                        (run.state, run.note.clone()),
                    )
                })
            })
            .collect()
    }

    fn going(&self) -> Vec<Key> {
        let runs = self.runs().into_iter();
        runs.filter(|(_, (state, _))| state.active())
            .map(|(key, _)| key)
            .collect()
    }

    fn opened(&mut self) {
        if let Some((send, opened @ false)) = &mut self.turn {
            *opened = true;
            let send = send.clone();
            self.grant = self.work.open(&send);
        }
    }

    /// The run the turn under way is, by the rule the ADR states.
    fn turn_s_run(&self) -> Option<Key> {
        let run = self.at_work.clone()?;
        (self.turn.is_some() && self.ended[&run].is_none() && self.going().contains(&run))
            .then_some(run)
    }

    fn turn_ends(&mut self, ended: Ended) {
        self.turn = None;
        if let Some(run) = &self.at_work
            && let Some(last @ None) = self.ended.get_mut(run)
        {
            *last = Some(ended);
        }
    }

    /// One step, picked by the seed; what does not apply now passes.
    fn step(&mut self) {
        // The clock looks every second, so it comes oftenest of all.
        let at = self.pick(28);
        let thread = json!({"thread": self.work.thread});
        let (turn, going) = (self.turn_s_run(), self.going());
        crate::diagnostic!(json!({
            "component": "test", "kind": "order.step", "step": at,
            "turn": self.turn.is_some(), "of": turn, "going": going,
        }));
        match at {
            0..=3 => {
                let ids = self.ids();
                if !ids.is_empty() {
                    let id = ids[self.pick(ids.len())].clone();
                    let _ = automations(&mut self.work.runtime, json!({"call": "run", "id": id}));
                }
            }
            4 => {
                let _ = thread_call(
                    &mut self.work.runtime,
                    json!({"send": {"thread": self.work.thread, "text": "and the build?"}}),
                );
            }
            5..=8 => self.end(TurnOutcome::Done),
            9 => self.end(TurnOutcome::Failed(None)),
            10 => {
                self.opened();
                if self.turn.is_some() {
                    stop(&mut self.work.runtime, Some(self.work.thread));
                    self.end(TurnOutcome::Cancelled);
                }
            }
            11 | 12 => {
                self.opened();
                self.report();
            }
            13 => {
                let going = self.going();
                if !going.is_empty() {
                    let (id, run) = going[self.pick(going.len())].clone();
                    automations(
                        &mut self.work.runtime,
                        json!({"call": "run_stop", "id": id, "run": run}),
                    )
                    .unwrap();
                }
            }
            14 => {
                let ids = self.ids();
                if ids.len() < 2 && self.turn.is_some() {
                    self.opened();
                    self.said += 1;
                    let name = format!("#{}", self.said);
                    self.work.add(self.grant, &name);
                } else if !ids.is_empty() {
                    let id = ids[self.pick(ids.len())].clone();
                    automations(&mut self.work.runtime, json!({"call": "remove", "id": id}))
                        .unwrap();
                    // One made in the same millisecond may take its id again.
                    self.calling.take_if(|calling| *calling == id);
                }
            }
            15 => {
                event(&mut self.work.runtime, "desk_queued_clear", thread);
            }
            16 => {
                event(&mut self.work.runtime, "desk_queued_restore", thread);
            }
            17 => self.goes_on(),
            18 => self.breaks(),
            19 => {
                let again = self.pick(2) == 0;
                self.answers_call(again);
            }
            20 => self.gives(),
            _ => self.work.tick(),
        }
    }

    /// The operator gives a waiting message to the turn under way: their own
    /// words join it, and a run's message never does.
    fn gives(&mut self) {
        self.opened();
        let waiting = self.work.waiting();
        if self.turn.is_none() || waiting.is_empty() {
            return;
        }
        let (id, of_a_run) = waiting[self.pick(waiting.len())];
        let steered = match self.pick(3) {
            0 => Steered::NotTaken,
            1 => Steered::Unknown,
            _ => Steered::Taken,
        };
        let given = self.work.deliver(self.grant, id, steered);
        assert!(!of_a_run || given.is_err(), "a run's message joined a turn");
    }

    /// The operator answers the call that stands, if one does.
    fn answers_call(&mut self, again: bool) {
        let line = self.work.runtime.desk.threads.line(self.work.thread);
        let Some((id, item, text)) = line.and_then(|line| line.open_ask()).and_then(|ask| {
            let text = ask.choices.get(usize::from(again))?.clone();
            Some((ask.call.clone()?, ask.item, text))
        }) else {
            return;
        };
        // The call is the run's whose message it came after.
        let book = self.work.runtime.automation_book();
        let run = book.iter().find(|one| one.id == id).and_then(|one| {
            let run = one.active_run()?;
            (run.thread.as_ref()?.item? < item).then_some((id, run.number))
        });
        thread_call(
            &mut self.work.runtime,
            json!({"send": {
                "thread": self.work.thread, "text": text, "ask": item, "way": "choice",
            }}),
        )
        .unwrap();
        self.answered.extend(run.filter(|_| !again));
    }

    fn ids(&self) -> Vec<String> {
        let book = self.work.runtime.automation_book();
        book.into_iter().map(|one| one.id).collect()
    }

    /// The turn under way ends `outcome`, with words of its own.
    fn end(&mut self, outcome: TurnOutcome) {
        self.opened();
        let Some((send, _)) = self.turn.clone() else {
            return;
        };
        let run = self.turn_s_run();
        self.said += 1;
        // One turn in four says nothing.
        let words = match self.pick(4) {
            0 => String::new(),
            _ => format!("reply {}", self.said),
        };
        self.turn_ends(match outcome {
            TurnOutcome::Done => Ended::Done,
            TurnOutcome::Cancelled => Ended::Stopped,
            _ => Ended::Failed,
        });
        if let Some(run) = run.filter(|_| !words.is_empty()) {
            self.words.entry(run).or_default().push(words.clone());
        }
        self.work.end(&send, &words, outcome);
    }

    /// The agent reports, and the report is the run's whose turn it is.
    fn report(&mut self) {
        if self.turn.is_none() {
            return;
        }
        let run = self.turn_s_run();
        let outcome = [Outcome::Found, Outcome::Nothing][self.pick(2)];
        self.said += 1;
        let note = format!("note {}", self.said);
        let taken = self.work.report(self.grant, outcome, &note);
        let named = taken.ok().map(|one| {
            (
                one["id"].as_str().unwrap().to_owned(),
                one["run"].as_u64().unwrap(),
            )
        });
        assert_eq!(named, run, "whose report it is");
        if let Some(run) = run {
            self.notes.insert(run.clone(), note);
            self.outcomes.insert(run, outcome);
        }
    }

    /// The operator puts right what holds the thread: `다시 시작` for a
    /// stopped one, `이어 보내기` for a stopped line.
    fn goes_on(&mut self) {
        let thread = json!({"thread": self.work.thread});
        if self.turn.is_none() {
            event(&mut self.work.runtime, "desk_restart", thread.clone());
        }
        event(&mut self.work.runtime, "desk_queued_resume", thread);
    }

    /// What ends a turn with no word of the agent's: a sign-in refused, a
    /// process that cannot open or dies, and Hide itself starting again.
    fn breaks(&mut self) {
        let how = self.pick(4);
        crate::diagnostic!(json!({"component": "test", "kind": "order.breaks", "how": how}));
        if how == 3 {
            return self.hide_starts_again();
        }
        let Some((send, opened)) = self.turn.clone() else {
            return;
        };
        if opened {
            self.turn_ends(Ended::Failed);
            return self.work.crash(&send, self.grant);
        }
        // Its agent never took the message, which waits again.
        self.turn = None;
        if let Some(run) = self.at_work.clone() {
            if self.began(&run) {
                self.at_work = None;
            } else if let Some(last @ None) = self.ended.get_mut(&run) {
                *last = Some(Ended::Done);
            }
        }
        let report = SeatReport::OpenFailed {
            adapter: send.adapter,
            error: if how == 0 {
                OpenError::Login
            } else {
                OpenError::Failed("no process".into())
            },
            turn: send.tag,
        };
        let seat = self.work.seat();
        self.work.runtime.desk_report(Report::Seat(seat, report));
        self.work.runtime.snapshot_delta_payload(0);
    }

    fn hide_starts_again(&mut self) {
        self.turn_ends(Ended::Failed);
        self.work.start_again(self.root);
    }

    /// The run whose own message began the turn under way.
    fn message_s_run(&self) -> Option<Key> {
        let runtime = &self.work.runtime;
        let turn = runtime.desk.seats.get(self.work.seat())?.turn.as_ref()?;
        let items = &runtime
            .desk
            .threads
            .body(self.work.thread)?
            .conversation
            .items;
        items.iter().find_map(|item| match item {
            crate::model::DeskItem::User { id, author, .. } if Some(*id) == turn.message => {
                author.run().map(|(id, number)| (id.to_owned(), number))
            }
            _ => None,
        })
    }

    fn began(&self, run: &Key) -> bool {
        self.message_s_run().as_ref() == Some(run)
    }

    /// What holds after every step, whatever its order.
    fn holds(&mut self) {
        if let Some(send) = self.work.sent() {
            assert!(self.turn.is_none(), "one turn at a time");
            self.turn = Some((send, false));
            if let Some(run) = self.message_s_run() {
                assert!(
                    self.going().contains(&run),
                    "a message went for {run:?}, which had ended"
                );
                self.ended.insert(run.clone(), None);
                self.at_work = Some(run);
            } else if let Some(run) = self.at_work.clone()
                && self.ended[&run] == Some(Ended::Done)
                && self.going().contains(&run)
            {
                // The operator's words, or what the agent goes on with, are
                // the run's while it goes.
                self.ended.insert(run, None);
            }
        }
        assert!(self.work.sent().is_none(), "one turn at a time");
        let going = self.going();
        if let Some(body) = self.work.runtime.desk.threads.body(self.work.thread) {
            for message in &body.queued {
                if let Some((id, number)) = message.author.run() {
                    let run = (id.to_owned(), number);
                    assert!(going.contains(&run), "{run:?} ended and its message waits");
                }
            }
        }
        for (run, (state, note)) in self.runs() {
            assert_eq!(note.as_ref(), self.notes.get(&run), "{run:?}'s report");
            let ended = self.ended.get(&run).copied().flatten();
            if state == RunState::Succeeded {
                // A call stands once its run's turn ended done, and is
                // answered though the operator's next words are at work.
                if self.calling.as_ref() == Some(&run.0) {
                    let answered = self.answered.contains(&run);
                    assert!(answered, "{run:?} ended before its call was answered");
                } else {
                    assert_eq!(ended, Some(Ended::Done), "{run:?} succeeded");
                }
            }
        }
        let told = self.work.told();
        for (run, words) in &self.words {
            if self.outcomes.get(run) == Some(&Outcome::Nothing) && !going.contains(run) {
                let told = words.iter().find(|word| told.contains(word));
                assert_eq!(told, None, "the main bot was told quiet {run:?}");
            }
        }
    }
}

/// With two automations waking one thread, a report is its turn's run's, a
/// message waits only for a run that goes, a run succeeds only by a turn
/// that finished and, where it calls, once its call is answered, a quiet one
/// is never told, and every run ends, whatever
/// order runs, the operator, failures and starts of Hide come in.
#[test]
fn runs_that_share_a_thread_keep_apart_in_any_order() {
    for seed in SEEDS {
        crate::diagnostic!(json!({"component": "test", "kind": "order.seed", "seed": seed}));
        let root = tempfile::tempdir().unwrap();
        let (mut work, first) = Work::new(root.path());
        let grant = work.open(&first);
        let [called, _] = ["#a", "#b"].map(|name| work.add(grant, name));
        let calling = (seed % 2 == 1).then_some(called);
        if let Some(id) = &calling {
            let edit = json!({"call": "edit", "id": id, "notify": "call"});
            automations(&mut work.runtime, edit).unwrap();
        }
        let mut machine = Machine {
            work,
            root: root.path(),
            random: seed,
            turn: Some((first, true)),
            grant,
            at_work: None,
            ended: BTreeMap::new(),
            notes: BTreeMap::new(),
            words: BTreeMap::new(),
            outcomes: BTreeMap::new(),
            calling,
            answered: Vec::new(),
            said: 0,
        };
        for _ in 0..STEPS {
            machine.step();
            machine.holds();
        }
        // Left to itself, with the operator putting right what holds it, the
        // thread comes to rest with no run going, a call put off included.
        machine.work.now += 31 * 60 * 1000;
        for _ in 0..STEPS {
            // A call may stand over many looks of the clock before that.
            if machine.pick(3) == 0 {
                machine.answers_call(false);
                machine.holds();
            }
            machine.end(TurnOutcome::Done);
            machine.holds();
            machine.goes_on();
            machine.holds();
            machine.work.tick();
            machine.holds();
        }
        let going = machine.going();
        assert!(going.is_empty(), "every run ends, not {going:?}");
    }
}
