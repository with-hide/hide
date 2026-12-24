//! A thread whose bot runs several automations (with-hide/hide#4305): each
//! turn is one run's, so what its agent reports, how it ends and what of it
//! still waits are that run's, whatever order things come in (ADR 0070, A
//! run's turn).

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex, MutexGuard};

use hide_desk::session::Steered;
use hide_holder_protocol::room::Side;
use serde_json::{Value, json};

use super::automation_posts::{ROOM, automations, book, core, later, over_the_box, records, show};
use super::seat::{EndCause, SeatOrder, TurnEnd, TurnOutcome};
use super::take_over::tests::{Beside, ended, room_at_work, words};
use super::test_room::state_folder;
use super::tests::{event, opened_in, runtime, stop};
use super::thread_call::tests::call as thread_call;
use super::worker::Order;
use super::{DeskAgentState, OpenError, Report, SeatReport};
use crate::automations::{Outcome, RunState};
use crate::desk::AdapterId;
use crate::runtime::Runtime;
use crate::runtime::tests::wait_for;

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
    /// Shared as the core shares it, with the workers that read a thread's
    /// words back in off the lock.
    core: Arc<Mutex<Runtime>>,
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
            core: shared(runtime),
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
        self.core()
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

    fn core(&self) -> MutexGuard<'_, Runtime> {
        self.core.lock().unwrap()
    }

    /// Hide starts again: it reads the threads and then the automations'
    /// book, and only then starts what sends messages, whose first word is
    /// which agents are there (`handle.rs`, `install_desk`).
    /// What it does with the room the thread's agent works on in, if there is
    /// one, is answered.
    fn start_again(&mut self, root: &Path) -> Option<Beside> {
        self.start_after(root, || {})
    }

    /// [`Self::start_again`] once `meanwhile` did its harm to the files the
    /// stop left, which nothing writes again before the start.
    fn start_after(&mut self, root: &Path, meanwhile: impl FnOnce()) -> Option<Beside> {
        let automations = self.core().automation_book();
        self.core().desk.threads.test_saved();
        meanwhile();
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
        let left = !runtime.desk.taken.0.is_empty();
        self.core = shared(runtime);
        self.received = received;
        let beside = left.then(|| Beside::start(&self.core, &root.join("state")));
        let there = vec![(AdapterId::CLAUDE, DeskAgentState::Ready, None)];
        self.core().desk_report(Report::Availability(there));
        self.read_in();
        beside
    }

    /// Waits for the words of every thread the core asked its reader for.
    fn read_in(&self) {
        wait_for("the thread's words", || !self.core().desk_reads_a_body());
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
        self.core().desk.seats.of(self.thread).expect("its seat")
    }

    fn open(&mut self, send: &Prompt) -> u64 {
        let seat = self.seat();
        opened_in(&mut self.core(), seat, send.adapter)
    }

    /// The agent of process `grant` reports how the run it works on ended.
    fn report(&mut self, grant: u64, outcome: Outcome, note: &str) -> Result<Value, String> {
        self.core()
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
            self.core().desk_report(Report::Seat(seat, report));
        }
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
        self.core().desk_report(Report::Seat(seat, ended));
    }

    /// `지금 전달` on waiting message `id`, whose agent, the process `grant`,
    /// takes messages mid-turn and says `steered` of it.
    fn deliver(&mut self, grant: u64, id: u64, steered: Steered) -> Result<Value, String> {
        let seat = self.seat();
        self.core().desk.seats.get_mut(seat).unwrap().steers = true;
        let thread = self.thread;
        let deliver = json!({"deliver": {"thread": thread, "id": id}});
        let pressed = thread_call(&mut self.core(), deliver)?;
        let handed = SeatReport::Handed {
            grant,
            message: id,
            steered,
        };
        self.core().desk_report(Report::Seat(seat, handed));
        Ok(pressed)
    }

    /// The thread's waiting messages, each with whether it is a run's.
    fn waiting(&self) -> Vec<(u64, bool)> {
        let core = self.core();
        let body = core.desk.threads.body(self.thread);
        body.into_iter()
            .flat_map(|body| &body.queued)
            .map(|message| (message.id, message.author.run().is_some()))
            .collect()
    }

    /// The agent of turn `send` refuses it before it took the message.
    fn refuse(&mut self, send: &Prompt, error: OpenError) {
        let seat = self.seat();
        let refused = SeatReport::OpenFailed {
            adapter: send.adapter,
            error,
            turn: send.tag,
        };
        self.core().desk_report(Report::Seat(seat, refused));
    }

    /// The operator answers the call automation `id` puts up with its choice
    /// `at`: 0 done, 1 again later.
    fn answer(&mut self, id: &str, at: usize) {
        let ask = show(&mut self.core(), id)["thread"]["ask"].clone();
        assert_eq!(ask["call"], true, "a call stands: {ask}");
        let thread = self.thread;
        let answer = json!({"send": {
            "thread": thread, "text": ask["choices"][at], "ask": ask["item"], "way": "choice",
        }});
        thread_call(&mut self.core(), answer).unwrap();
    }

    /// The thread automation `id` wakes, as its book keeps it.
    fn wakes(&self, id: &str) -> Option<u64> {
        let book = self.core().automation_book();
        let found = book.iter().find(|automation| automation.id == id);
        found.unwrap().bot_run.thread
    }

    /// The operator presses `다시 시도` where the thread's stop stands;
    /// whether one did.
    fn try_again(&mut self) -> bool {
        let since = self
            .core()
            .desk
            .threads
            .line(self.thread)
            .unwrap()
            .stop_since();
        if let Some(since) = since {
            let press = json!({"retry": {"thread": self.thread, "since": since}});
            let _ = thread_call(&mut self.core(), press);
        }
        since.is_some()
    }

    /// When automation `id` calls again.
    fn again(&mut self, id: &str) -> Option<u64> {
        show(&mut self.core(), id)["again_at_unix_ms"].as_u64()
    }

    fn write(&mut self, text: &str) {
        let thread = self.thread;
        thread_call(
            &mut self.core(),
            json!({"send": {"thread": thread, "text": text}}),
        )
        .unwrap();
    }

    fn run(&mut self, id: &str) -> u64 {
        automations(&mut self.core(), json!({"call": "run", "id": id})).unwrap()["run"]
            .as_u64()
            .unwrap()
    }

    /// The clock looks once more, as the coordinator's tick does each second.
    fn tick(&mut self) {
        self.now += 2_000;
        let now = self.now;
        self.core().tick_desk_results(now);
        self.core().tick_automations(now);
        self.read_in();
    }

    fn state(&mut self, id: &str) -> Value {
        records(&mut self.core(), id)[0]["state"].clone()
    }

    /// The replies of the thread its main bot was handed, in order.
    fn told(&self) -> Vec<String> {
        self.core()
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

/// `runtime` as the core holds it, its workers able to reach it.
fn shared(runtime: Runtime) -> Arc<Mutex<Runtime>> {
    let core = Arc::new(Mutex::new(runtime));
    core.lock().unwrap().hand_test_desk(
        Arc::downgrade(&core),
        crate::handle::ChangeNotifier::announcing(|| {}),
    );
    core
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
        let run = &records(&mut work.core(), id)[0];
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
        work.core().tick_desk_results(u64::MAX);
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
    work.core().tick_desk_results(u64::MAX);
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
        automations(&mut work.core(), edit).unwrap();
        work.open(&first);
        work.end(&first, said, TurnOutcome::Done);
        let second = work.sent().expect("the second run's turn");
        let grant = work.open(&second);
        work.tick();
        match behind {
            "failed" => work.end(&second, "it is merged", TurnOutcome::Failed(None)),
            "stopped" => {
                stop(&mut work.core(), Some(1));
                work.end(&second, "it is merged", TurnOutcome::Cancelled);
            }
            "crashed" => work.crash(&second, grant),
            _ => work.end(&second, "it is merged", TurnOutcome::Done),
        }
        for choice in [1, 0] {
            for _ in 0..3 {
                work.tick();
            }
            let ask = show(&mut work.core(), &one)["thread"]["ask"].clone();
            assert_eq!(
                (&ask["call"], &ask["question"]),
                (&json!(true), &json!(asked)),
                "{behind}: {ask}"
            );
            assert_eq!(work.state(&one), "running", "{behind}");
            let answer = json!({"send": {
                "thread": 1, "text": ask["choices"][choice], "ask": ask["item"], "way": "choice",
            }});
            thread_call(&mut work.core(), answer).unwrap();
            if choice == 1 {
                let again = show(&mut work.core(), &one)["again_at_unix_ms"].clone();
                assert_eq!(work.state(&one), "running", "{behind}");
                work.now = again.as_u64().expect("it calls again then");
            }
        }
        work.tick();
        assert_eq!(work.state(&one), "succeeded", "{behind}");
        assert!(work.sent().is_none(), "no answer wakes an agent");
    }
}

/// The one automation "#1" whose run calls the operator, and the run of "#2"
/// behind it where one is, both at rest with the call put off for half an
/// hour.
fn put_off(root: &Path, behind: bool) -> (Work, [String; 2]) {
    let (mut work, first) = Work::new(root);
    let grant = work.open(&first);
    let ids = ["#1", "#2"].map(|name| work.add(grant, name));
    let edit = json!({"call": "edit", "id": ids[0], "notify": "call"});
    automations(&mut work.core(), edit).unwrap();
    work.run(&ids[0]);
    if behind {
        work.run(&ids[1]);
    }
    work.end(&first, "watching", TurnOutcome::Done);
    for words in ["time to stretch", "it is merged"] {
        if let Some(send) = work.sent() {
            work.open(&send);
            work.end(&send, words, TurnOutcome::Done);
        }
    }
    work.tick();
    work.answer(&ids[0], 1);
    work.now = work.again(&ids[0]).expect("it calls again then") - 60_000;
    work.tick();
    (work, ids)
}

/// A call put off rings at its time with its run's words, over the main box
/// too, and ends by the answer though Hide started again meanwhile, with nothing in memory of its
/// thread, alone or with another run's turn after its own; the automation
/// runs again only then.
#[test]
fn a_call_put_off_rings_at_its_time_after_hide_starts_again() {
    for behind in [false, true] {
        let root = tempfile::tempdir().unwrap();
        let (mut work, [id, _]) = put_off(root.path(), behind);
        let run = json!({"call": "run", "id": id});
        assert_eq!(
            automations(&mut work.core(), run.clone()),
            Err("automation_running".to_owned())
        );
        work.start_again(root.path());
        work.now += 60_000;
        for _ in 0..3 {
            work.tick();
        }
        let ask = show(&mut work.core(), &id)["thread"]["ask"].clone();
        assert_eq!(ask["question"], "time to stretch", "behind {behind}: {ask}");
        assert_eq!(work.state(&id), "running");
        let rang = [(ask["id"].as_str().unwrap().to_owned(), true)];
        assert_eq!(over_the_box(&mut work.core()), rang);
        // A call that stands lasts over a start too.
        work.start_again(root.path());
        work.tick();
        assert_eq!(over_the_box(&mut work.core()), rang);
        work.answer(&id, 0);
        assert!(over_the_box(&mut work.core()).is_empty());
        work.tick();
        assert_eq!(work.state(&id), "succeeded", "behind {behind}");
        automations(&mut work.core(), run).unwrap();
    }
}

/// What automation `id`'s row says its run waits on the operator for.
fn row_asks(work: &Work, id: &str) -> Option<String> {
    let ask = show(&mut work.core(), id)["thread"]["ask"].clone();
    ask["question"].as_str().map(str::to_owned)
}

/// with-hide/hide#4436: two automations wake one thread and one's run calls
/// the operator: its row alone says so, while the other rests and while its
/// run works behind the call.
#[test]
fn a_call_is_on_the_row_of_the_automation_whose_run_calls_alone() {
    let root = tempfile::tempdir().unwrap();
    let (mut work, [called, other]) = put_off(root.path(), true);
    work.now += 60_000;
    for _ in 0..3 {
        work.tick();
    }
    let words = Some("time to stretch".to_owned());
    assert_eq!(row_asks(&work, &called), words);
    assert_eq!(row_asks(&work, &other), None, "it waits on nothing");
    work.run(&other);
    let behind = work.sent().expect("the other's turn");
    work.open(&behind);
    assert_eq!(row_asks(&work, &called), words);
    assert_eq!(row_asks(&work, &other), None, "it works");
}

/// The same for what a run's agent asks in its turn, which stands while the
/// other automation's run, waiting behind it, has its own turn and after a
/// start of Hide.
#[test]
fn a_runs_question_stays_on_its_own_automations_row() {
    let root = tempfile::tempdir().unwrap();
    let (mut work, first) = Work::new(root.path());
    let grant = work.open(&first);
    let [asks, other] = ["#1", "#2"].map(|name| work.add(grant, name));
    work.run(&asks);
    work.run(&other);
    work.end(&first, "watching", TurnOutcome::Done);
    let turn = work.sent().expect("the first run's turn");
    let caller = crate::workspace_control::desk_caller_id(work.open(&turn));
    let node = work.core().node.as_str().to_owned();
    work.core()
        .desk_thread_ask_command(&node, &caller, "merge it?", &["now".to_owned()], None)
        .unwrap();
    let words = Some("merge it?".to_owned());
    assert_eq!(row_asks(&work, &asks), words);
    assert_eq!(row_asks(&work, &other), None, "its message waits");
    work.end(&turn, "I asked", TurnOutcome::Done);
    let behind = work.sent().expect("the other run's turn");
    work.open(&behind);
    assert_eq!(row_asks(&work, &asks), words);
    assert_eq!(row_asks(&work, &other), None, "it works");
    work.end(&behind, "it is merged", TurnOutcome::Done);
    work.start_again(root.path());
    work.tick();
    assert_eq!(row_asks(&work, &asks), words, "after a start of Hide");
    assert_eq!(row_asks(&work, &other), None, "after a start of Hide");
}

/// A run whose thread's words cannot be read ends failed and says so, the one
/// that goes there and the one about to begin, and is not read for again.
#[test]
fn a_run_whose_thread_cannot_be_read_ends_failed() {
    let root = tempfile::tempdir().unwrap();
    let (mut work, [called, next]) = put_off(root.path(), true);
    let dir = work.core().desk.threads.dir().unwrap();
    let words = hide_kit::layout::desk_thread_file(&dir, 1);
    work.start_after(root.path(), || std::fs::write(words, b"{").unwrap());
    work.run(&next);
    for _ in 0..3 {
        work.tick();
    }
    for id in [&called, &next] {
        let run = &records(&mut work.core(), id)[0];
        assert_eq!(
            (&run["state"], &run["reason"]),
            (&json!("failed"), &json!("desk_thread_unreadable")),
            "{run}"
        );
    }
}

/// A run keeps to the thread it began in though its automation writes to
/// another bot since: its call rings there after a start, and the thread's
/// deletion ends it.
#[test]
fn a_run_ends_with_its_own_thread_after_its_automation_moved_to_another_bot() {
    let root = tempfile::tempdir().unwrap();
    let (mut work, [id, _]) = put_off(root.path(), false);
    let bot = json!({"bot_create": {"name": "Triage", "agent": "claude"}});
    thread_call(&mut work.core(), bot).unwrap();
    let edit = json!({"call": "edit", "id": id, "bot": {"id": "b1"}});
    automations(&mut work.core(), edit).unwrap();
    work.start_again(root.path());
    work.now += 60_000;
    for _ in 0..3 {
        work.tick();
    }
    let ask = show(&mut work.core(), &id)["records"][0].clone();
    assert_eq!(ask["state"], "running", "{ask}");
    assert!(
        work.core()
            .desk
            .threads
            .line(1)
            .unwrap()
            .open_ask()
            .is_some(),
        "its call stands in its thread"
    );
    thread_call(&mut work.core(), json!({"delete": {"thread": 1}})).unwrap();
    work.tick();
    assert_eq!(work.state(&id), "stopped");
    let shown = show(&mut work.core(), &id);
    assert!(
        shown["paused"].is_null(),
        "it writes elsewhere now: {shown}"
    );
}

/// An index of threads that cannot be read says nothing of a run's thread:
/// the run waits and its automation keeps its thread, for the start that can
/// read it.
#[test]
fn threads_that_cannot_be_read_are_no_deleted_ones_to_a_run() {
    let root = tempfile::tempdir().unwrap();
    let (mut work, [id, _]) = put_off(root.path(), false);
    let index = hide_kit::layout::desk_threads_index(&work.core().desk.threads.dir().unwrap());
    let mut kept = Vec::new();
    work.start_after(root.path(), || {
        kept = std::fs::read(&index).unwrap();
        std::fs::write(&index, b"{").unwrap();
    });
    assert!(work.core().desk.threads.unreadable());
    work.now += 60_000;
    work.tick();
    work.tick();
    assert_eq!(work.state(&id), "running");
    assert_eq!(show(&mut work.core(), &id)["paused"], Value::Null);
    assert_eq!(work.wakes(&id), Some(1), "it keeps its thread");
    work.start_after(root.path(), || std::fs::write(&index, kept).unwrap());
    work.tick();
    work.tick();
    let ask = show(&mut work.core(), &id)["thread"]["ask"].clone();
    assert_eq!(ask["question"], "time to stretch", "{ask}");
}

/// A time that comes while the threads or the bots cannot be read fails and
/// names it, and its automation keeps its thread and stays on.
#[test]
fn a_run_begun_while_a_list_cannot_be_read_fails_and_its_automation_stays() {
    for bots in [false, true] {
        let root = tempfile::tempdir().unwrap();
        let (mut work, [_, id]) = put_off(root.path(), true);
        work.core().desk_bots_save();
        work.core().desk.threads.test_saved();
        let (file, code) = if bots {
            let store = hide_kit::layout::desk_bots_store(&root.path().join("state"));
            (store, "desk_bots_unreadable")
        } else {
            let dir = work.core().desk.threads.dir().unwrap();
            let index = hide_kit::layout::desk_threads_index(&dir);
            (index, "desk_threads_unreadable")
        };
        work.start_after(root.path(), || {
            assert!(file.exists(), "{file:?}");
            std::fs::write(&file, b"{").unwrap();
        });
        work.run(&id);
        work.tick();
        let shown = show(&mut work.core(), &id);
        let run = &shown["records"][0];
        assert_eq!(
            (&run["state"], &run["reason"], &shown["paused"]),
            (&json!("failed"), &json!(code), &Value::Null),
            "{shown}"
        );
        assert_eq!(work.wakes(&id), Some(1), "it keeps its thread");
    }
}

/// The operator's answer to a run's question, refused for the agent's
/// sign-in, waits with the thread: the run did not finish, and its automation
/// stops for the sign-in, as a run refused at its start does.
#[test]
fn a_run_whose_answer_is_refused_for_the_sign_in_does_not_succeed() {
    let root = tempfile::tempdir().unwrap();
    let (mut work, first) = Work::new(root.path());
    let grant = work.open(&first);
    let id = work.add(grant, "#1");
    work.run(&id);
    work.end(&first, "watching", TurnOutcome::Done);
    let run = work.sent().expect("the run's turn");
    work.open(&run);
    work.core()
        .desk_place_ask(1, "Which board?", &[], None, None, Default::default())
        .unwrap();
    work.end(&run, "I asked", TurnOutcome::Done);
    work.tick();
    assert_eq!(work.state(&id), "running", "it waits for the answer");
    work.write("the second");
    let answer = work.sent().expect("the answer goes to its agent");
    work.refuse(&answer, OpenError::Login);
    work.tick();
    assert_eq!(work.state(&id), "failed");
    let shown = show(&mut work.core(), &id);
    assert_eq!(shown["paused"]["reason"], "login_expired", "{shown}");
}

/// Turning the automation off lets a run going finish, a call put off
/// included; one whose run was stopped keeps nothing of the next run back.
#[test]
fn a_call_put_off_is_its_run_s_alone() {
    let root = tempfile::tempdir().unwrap();
    let (mut work, [id, _]) = put_off(root.path(), false);
    automations(&mut work.core(), json!({"call": "pause", "id": id})).unwrap();
    work.now += 60_000;
    work.tick();
    work.tick();
    let ask = show(&mut work.core(), &id)["thread"]["ask"].clone();
    assert_eq!(ask["call"], true, "off, it still rings: {ask}");

    let root = tempfile::tempdir().unwrap();
    let (mut work, [id, _]) = put_off(root.path(), false);
    let stop = json!({"call": "run_stop", "id": id, "run": 1});
    automations(&mut work.core(), stop).unwrap();
    assert_eq!(work.again(&id), None, "nothing is put off any more");
    work.run(&id);
    let next = work.sent().expect("the next run's turn");
    work.open(&next);
    work.end(&next, "stretch again", TurnOutcome::Done);
    work.tick();
    let ask = show(&mut work.core(), &id)["thread"]["ask"].clone();
    assert_eq!(ask["question"], "stretch again", "at once: {ask}");
}

/// Hide Bot turned off ends the turn under way, whose run failed; the run
/// that waits behind it goes once it is on again.
#[test]
fn turning_hide_bot_off_fails_the_run_at_work_and_keeps_the_one_that_waits() {
    let root = tempfile::tempdir().unwrap();
    let (mut work, [one, two], first) = both_wait(root.path());
    work.open(&first);
    assert!(work.core().set_desk_enabled(false));
    work.tick();
    assert_eq!(work.state(&one), "failed");
    assert_eq!(work.state(&two), "running");
    assert!(work.core().set_desk_enabled(true));
    work.tick();
    let second = work.sent().expect("the second run's turn");
    assert!(second.text.starts_with("look at #2"), "{}", second.text);
    work.open(&second);
    work.end(&second, "it is merged", TurnOutcome::Done);
    work.tick();
    assert_eq!(work.state(&two), "succeeded");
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
        automations(&mut work.core(), edit).unwrap();
        let run = work.run(&id);
        work.end(&first, "watching", TurnOutcome::Done);
        let called = work.sent().expect("the run's turn");
        work.open(&called);
        work.end(&called, "time to stretch", TurnOutcome::Done);
        work.tick();
        let ask = show(&mut work.core(), &id)["thread"]["ask"].clone();
        assert_eq!(ask["call"], true, "{ask}");
        let stop = json!({"call": "run_stop", "id": id, "run": run});
        automations(&mut work.core(), stop).unwrap();
        work.run(&id);
        let next = work.sent().expect("the next run's turn");
        work.open(&next);
        let answer = json!({"send": {
            "thread": 1, "text": ask["choices"][choice], "ask": ask["item"], "way": "choice",
        }});
        thread_call(&mut work.core(), answer).unwrap();
        work.tick();
        let shown = show(&mut work.core(), &id);
        assert_eq!(shown["records"][0]["state"], "running", "{shown}");
        assert!(shown["again_at_unix_ms"].is_null(), "{shown}");
        work.end(&next, "stretch again", TurnOutcome::Done);
        work.tick();
        let ask = show(&mut work.core(), &id)["thread"]["ask"].clone();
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
        let run = &records(&mut work.core(), id)[0];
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
    {
        let mut core = work.core();
        let automation = core.test_automation_mut(&one);
        automation.created_at_unix_ms = since;
        automation.bot_run.outcomes.quiet = crate::automations::QUIET_ASK_RUNS - 1;
    }
    let grant = work.open(&first);
    work.report(grant, Outcome::Nothing, "quiet").unwrap();
    work.end(&first, "nothing new", TurnOutcome::Done);
    let second = work.sent().expect("the second run's turn");
    work.open(&second);
    work.end(&second, "it is merged", TurnOutcome::Done);
    // The clock returns results before it looks at the runs: the run that
    // ends at one look returns at the next.
    work.tick();
    work.tick();
    let core = work.core();
    let handed = &core.desk.threads.body(ROOM).unwrap().conversation.results;
    let handed: Vec<&str> = handed
        .iter()
        .filter_map(|one| one.text.as_deref())
        .collect();
    let [quiet, found] = handed[..] else {
        panic!("{handed:?}");
    };
    let named = format!("[Automation {one} \"#1\" has found nothing since");
    assert!(quiet.starts_with(&named), "{quiet}");
    assert!(quiet.ends_with("nothing new"), "{quiet}");
    assert_eq!(found, "it is merged");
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
    let mut core = work.core();
    let threads = &mut core.desk.threads;
    let item = threads.body(1).unwrap().queued[0].id;
    threads.line_mut(1).unwrap().run = Some(crate::desk::thread_store::ThreadRun {
        automation: id.clone(),
        item,
        ended: None,
    });
    threads.changed(1);
    drop(core);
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

/// A run whose turn an end of Hide cut failed, as its report tells, and Hide
/// asks no question about it.
#[test]
fn a_run_cut_by_an_end_of_hide_failed_and_is_asked_nothing_about() {
    let root = tempfile::tempdir().unwrap();
    let (mut work, first) = Work::new(root.path());
    let grant = work.open(&first);
    let id = work.add(grant, "#1");
    work.run(&id);
    work.end(&first, "watching", TurnOutcome::Done);
    let run = work.sent().expect("the run's turn");
    work.open(&run);
    work.start_again(root.path());
    work.tick();
    assert_eq!(work.state(&id), "failed");
    let line = work.core().desk.threads.line(1).cloned().unwrap();
    assert!(line.cut_turn().is_none() && line.waiting_asks().next().is_none());
}

/// A run whose agent works on in its room did not fail with the Hide that
/// ended: the next one hears its end, and what its agent reported stands.
#[test]
fn a_run_whose_room_lives_goes_on_and_ends_as_itself() {
    let root = state_folder();
    let (mut work, first) = Work::new(root.path());
    let grant = work.open(&first);
    let id = work.add(grant, "#1");
    work.run(&id);
    work.end(&first, "watching", TurnOutcome::Done);
    let run = work.sent().expect("the run's turn");
    let grant = work.open(&run);
    let state = root.path().join("state");
    let at = ("r1", run.thread);
    let (room, prompt) = room_at_work(&work.core(), &state, at, &[], &run.text);
    room.say(Side::Program, &words("Looking. "));
    let beside = work.start_again(root.path()).expect("its room");
    beside.read(&work.received);
    work.tick();
    assert_eq!(work.state(&id), "running");
    work.report(grant, Outcome::Found, "it is merged").unwrap();
    room.say(Side::Program, &words("It is merged."));
    room.say(Side::Program, &ended(prompt));
    beside.wait(&work.received, "the run's turn to end", |runtime| {
        runtime.desk.threads.line(1).unwrap().turn.is_none()
    });
    work.tick();
    assert_eq!(work.state(&id), "succeeded");
    assert_eq!(cut_asks(&work), []);
    assert_eq!(room.heard(Some("session/prompt")).len(), 1);
}

/// Hide's questions about cut work that stand in the thread, each with its
/// two answers.
fn cut_asks(work: &Work) -> Vec<(u64, Vec<String>)> {
    let core = work.core();
    let Some((line, body)) = core.desk.threads.parts(1) else {
        return Vec::new();
    };
    let standing: Vec<u64> = line
        .waiting_asks()
        .filter(|ask| ask.lost.is_some())
        .map(|ask| ask.item)
        .collect();
    let items = body.conversation.items.iter();
    items
        .filter_map(|item| match item {
            crate::model::DeskItem::Ask { id, choices, .. } if standing.contains(id) => {
                Some((*id, choices.clone()))
            }
            _ => None,
        })
        .collect()
}

/// A turn in an automation's thread is the run's only while the run goes:
/// the operator's own turn after a run that ended is asked about as any
/// thread's is, and one a run that still goes waits for fails it, asking
/// nothing.
#[test]
fn a_cut_turn_is_the_run_s_only_while_its_run_goes() {
    for goes in [false, true] {
        let root = tempfile::tempdir().unwrap();
        let (mut work, first) = Work::new(root.path());
        let grant = work.open(&first);
        let id = work.add(grant, "#1");
        work.run(&id);
        work.end(&first, "watching", TurnOutcome::Done);
        let run = work.sent().expect("the run's turn");
        let grant = work.open(&run);
        if goes {
            let caller = crate::workspace_control::desk_caller_id(grant);
            let node = work.core().node.as_str().to_owned();
            let choices = ["now".to_owned(), "later".to_owned()];
            work.core()
                .desk_thread_ask_command(&node, &caller, "merge it?", &choices, None)
                .unwrap();
            work.end(&run, "I asked", TurnOutcome::Done);
        } else {
            work.report(grant, Outcome::Found, "once").unwrap();
            work.end(&run, "it is merged", TurnOutcome::Done);
        }
        work.tick();
        let before = work.state(&id);
        assert_eq!(before == "succeeded", !goes, "{before}");
        work.write("now");
        let own = work.sent().expect("the operator's turn");
        work.open(&own);
        work.start_again(root.path());
        work.tick();
        assert!(work.sent().is_none());
        assert_eq!(cut_asks(&work).len(), usize::from(!goes));
        assert_eq!(work.state(&id), if goes { "failed" } else { "succeeded" });
    }
}

/// A run whose turn the operator stopped as Hide ended was stopped, not
/// failed.
#[test]
fn a_run_stopped_as_hide_ended_was_stopped() {
    let root = tempfile::tempdir().unwrap();
    let (mut work, first) = Work::new(root.path());
    let grant = work.open(&first);
    let id = work.add(grant, "#1");
    work.run(&id);
    work.end(&first, "watching", TurnOutcome::Done);
    let run = work.sent().expect("the run's turn");
    work.open(&run);
    stop(&mut work.core(), Some(1));
    work.start_again(root.path());
    // The first look asks for the thread's words, which nothing else reads.
    work.tick();
    work.tick();
    assert_eq!(work.state(&id), "stopped");
    assert_eq!(cut_asks(&work), []);
}

/// A run whose message waits behind a turn an end of Hide cut goes on
/// waiting while Hide asks about that turn, and runs after the answer.
#[test]
fn a_run_behind_a_cut_turn_waits_for_the_answer_and_runs() {
    let root = tempfile::tempdir().unwrap();
    let (mut work, first) = Work::new(root.path());
    let grant = work.open(&first);
    let id = work.add(grant, "#1");
    work.run(&id);
    work.tick();
    let waits = work.state(&id);
    work.start_again(root.path());
    work.tick();
    assert_eq!(work.state(&id), waits);
    assert!(work.sent().is_none());
    let asks = cut_asks(&work);
    let [(ask, choices)] = &asks[..] else {
        panic!("one question: {asks:?}");
    };
    let press = json!({"send": {"thread": 1, "text": choices[1], "ask": ask, "way": "choice"}});
    thread_call(&mut work.core(), press).unwrap();
    let run = work.sent().expect("the run's turn");
    let grant = work.open(&run);
    work.report(grant, Outcome::Found, "once").unwrap();
    work.end(&run, "it is merged", TurnOutcome::Done);
    work.tick();
    assert_eq!(work.state(&id), "succeeded");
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
                    &mut work.core(),
                    json!({"call": "run_stop", "id": id, "run": run}),
                )
                .unwrap();
            }
            "removed" => {
                automations(&mut work.core(), json!({"call": "remove", "id": id})).unwrap();
            }
            _ => {
                assert!(event(&mut work.core(), "desk_queued_clear", thread.clone()));
                work.tick();
                assert_eq!(work.state(&id), "stopped");
                assert!(event(
                    &mut work.core(),
                    "desk_queued_restore",
                    thread.clone()
                ));
                event(&mut work.core(), "desk_queued_resume", thread);
            }
        }
        work.end(&first, "watching", TurnOutcome::Done);
        assert!(work.sent().is_none(), "{how}: its message went");
        assert!(
            work.core()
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
            stop(&mut work.core(), Some(1));
            event(&mut work.core(), "desk_queued_resume", json!({"thread": 1}));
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
        let shown = show(&mut work.core(), &id);
        assert!(
            shown["outcomes"].get("found_at_unix_ms").is_none(),
            "{shown}"
        );
    }
}

/// `다시 시도` on a run whose turn failed begins a new run; the one that
/// failed stays so.
#[test]
fn a_failed_run_tried_again_is_a_new_run() {
    let root = tempfile::tempdir().unwrap();
    let (mut work, first) = Work::new(root.path());
    let grant = work.open(&first);
    let id = work.add(grant, "#1");
    work.run(&id);
    work.end(&first, "watching", TurnOutcome::Done);
    let run = work.sent().expect("the run's turn");
    work.open(&run);
    work.end(&run, "", TurnOutcome::Failed(None));
    work.tick();
    assert_eq!(work.state(&id), "failed");
    assert!(work.try_again(), "its stop stands with the press");
    let again = work.sent().expect("the new run's turn");
    work.open(&again);
    work.end(&again, "it is merged", TurnOutcome::Done);
    work.tick();
    let runs = records(&mut work.core(), &id);
    let states: Vec<&Value> = runs.iter().map(|run| &run["state"]).collect();
    assert_eq!(states, [&json!("succeeded"), &json!("failed")]);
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
    work.core().desk_report(Report::Seat(
        seat,
        SeatReport::OpenFailed {
            adapter: run.adapter,
            error: OpenError::Login,
            turn: run.tag,
        },
    ));
    work.tick();
    assert_eq!(
        show(&mut work.core(), &id)["paused"]["reason"],
        "login_expired"
    );
    event(&mut work.core(), "desk_restart", json!({"thread": 1}));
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
    /// The automations whose runs call the operator, none, one or both by the
    /// seed, and the runs whose call they answered done or put away.
    calling: Vec<String>,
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
            .core()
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
        let at = self.pick(32);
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
                    let _ = automations(&mut self.work.core(), json!({"call": "run", "id": id}));
                }
            }
            4 => {
                let _ = thread_call(
                    &mut self.work.core(),
                    json!({"send": {"thread": self.work.thread, "text": "and the build?"}}),
                );
            }
            5..=8 => self.end(TurnOutcome::Done),
            9 => self.end(TurnOutcome::Failed(None)),
            10 => {
                self.opened();
                if self.turn.is_some() {
                    stop(&mut self.work.core(), Some(self.work.thread));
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
                        &mut self.work.core(),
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
                    automations(&mut self.work.core(), json!({"call": "remove", "id": id}))
                        .unwrap();
                    // One made in the same millisecond may take its id again.
                    self.calling.retain(|calling| *calling != id);
                }
            }
            15 => {
                event(&mut self.work.core(), "desk_queued_clear", thread);
            }
            16 => {
                event(&mut self.work.core(), "desk_queued_restore", thread);
            }
            17 => self.goes_on(),
            18 => self.breaks(),
            19 => {
                let again = self.pick(2) == 0;
                self.answers_call(again);
            }
            20 => self.gives(),
            21 => self.puts_away(),
            22 => {
                let ids = self.ids();
                if !ids.is_empty() {
                    let id = ids[self.pick(ids.len())].clone();
                    let call = ["pause", "resume"][self.pick(2)];
                    let _ = automations(&mut self.work.core(), json!({"call": call, "id": id}));
                }
            }
            23 => {
                self.work.now += 31 * 60 * 1000;
                self.work.tick();
            }
            24 => self.hide_starts_again(),
            25 => {
                self.work.try_again();
            }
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

    /// The run whose call stands open, and its question's item and choices:
    /// the call is the run's whose message it came after.
    fn call(&self) -> Option<(Option<Key>, u64, Vec<String>)> {
        let core = self.work.core();
        let ask = core.desk.threads.line(self.work.thread)?.open_ask()?;
        let id = ask.call.as_ref()?;
        let book = core.automation_book();
        let run = book.iter().find(|one| one.id == *id).and_then(|one| {
            let run = one.active_run()?;
            (run.thread.as_ref()?.item? < ask.item).then(|| (id.clone(), run.number))
        });
        Some((run, ask.item, ask.choices.clone()))
    }

    /// The operator puts the call that stands away (×), which ends its run as
    /// its answer would.
    fn puts_away(&mut self) {
        let Some((run, item, _)) = self.call() else {
            return;
        };
        let id = super::threads::ask_id(self.work.thread, item);
        let fold = json!({"ids": [id], "status": "dismissed"});
        event(&mut self.work.core(), "desk_ask_fold", fold);
        self.answered.extend(run);
    }

    /// The operator answers the call that stands, if one does.
    fn answers_call(&mut self, again: bool) {
        let Some((run, item, choices)) = self.call() else {
            return;
        };
        let answer = json!({"send": {
            "thread": self.work.thread, "text": choices[usize::from(again)],
            "ask": item, "way": "choice",
        }});
        thread_call(&mut self.work.core(), answer).unwrap();
        self.answered.extend(run.filter(|_| !again));
    }

    fn ids(&self) -> Vec<String> {
        let book = self.work.core().automation_book();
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
    /// stopped one, `이어 보내기` for a stopped line, and an answer to
    /// Hide's question about a cut turn.
    fn goes_on(&mut self) {
        let thread = json!({"thread": self.work.thread});
        if self.turn.is_none() {
            event(&mut self.work.core(), "desk_restart", thread.clone());
        }
        event(&mut self.work.core(), "desk_queued_resume", thread);
        if let Some((ask, choices)) = cut_asks(&self.work).pop() {
            let text = &choices[self.pick(2)];
            let press = json!({"thread": 1, "text": text, "ask": ask, "way": "choice"});
            thread_call(&mut self.work.core(), json!({"send": press})).unwrap();
        }
    }

    /// What ends a turn with no word of the agent's: a sign-in refused, a
    /// process that cannot open or dies, and Hide itself starting again.
    fn breaks(&mut self) {
        let how = self.pick(3);
        crate::diagnostic!(json!({"component": "test", "kind": "order.breaks", "how": how}));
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
        let error = match how {
            0 => OpenError::Login,
            _ => OpenError::Failed("no process".into()),
        };
        self.work.refuse(&send, error);
    }

    fn hide_starts_again(&mut self) {
        self.turn_ends(Ended::Failed);
        self.work.start_again(self.root);
    }

    /// The run whose own message began the turn under way.
    fn message_s_run(&self) -> Option<Key> {
        let seat = self.work.seat();
        let runtime = self.work.core();
        let turn = runtime.desk.seats.get(seat)?.turn.as_ref()?;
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
        if let Some(body) = self.work.core().desk.threads.body(self.work.thread) {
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
                if self.calling.contains(&run.0) {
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
        let ids = ["#a", "#b"].map(|name| work.add(grant, name));
        let calls = ids.into_iter().zip([seed & 1 != 0, seed & 2 != 0]);
        let calling: Vec<String> = calls
            .filter(|(_, calls)| *calls)
            .map(|(id, _)| id)
            .collect();
        for id in &calling {
            let edit = json!({"call": "edit", "id": id, "notify": "call"});
            automations(&mut work.core(), edit).unwrap();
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
