//! A thread whose bot runs several automations (with-hide/hide#4305): each
//! turn is one run's, so what its agent reports, how it ends and what of it
//! still waits are that run's, whatever order things come in (ADR 0070, A
//! run's turn).

use std::path::Path;
use std::sync::mpsc::Receiver;

use serde_json::{Value, json};

use super::automation_posts::{ROOM, automations, core, later, records, show};
use super::seat::{SeatOrder, Send, TurnOutcome};
use super::tests::{event, opened_in, stop};
use super::thread_call::tests::call as thread_call;
use super::worker::Order;
use super::{OpenError, Report, SeatReport};
use crate::automations::Outcome;
use crate::runtime::Runtime;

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
    fn new(root: &Path) -> (Self, Send) {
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

    /// The next prompt that went to the thread's agent, none when none did;
    /// the main bot's own prompts pass by.
    fn sent(&mut self) -> Option<Send> {
        while let Ok(order) = self.received.try_recv() {
            if let Order::Seat(_, SeatOrder::Send(send)) = order
                && send.thread != ROOM
            {
                return Some(*send);
            }
        }
        None
    }

    fn seat(&self) -> usize {
        self.runtime.desk.seats.of(self.thread).expect("its seat")
    }

    fn open(&mut self, send: &Send) -> u64 {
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

    /// Turn `send` says `words` and ends `outcome`.
    fn end(&mut self, send: &Send, words: &str, outcome: TurnOutcome) {
        let seat = self.seat();
        for report in [
            SeatReport::Text {
                tag: send.tag,
                text: words.into(),
            },
            SeatReport::TurnEnded {
                tag: send.tag,
                outcome,
            },
        ] {
            self.runtime.desk_report(Report::Seat(seat, report));
        }
        self.runtime.snapshot_delta_payload(0);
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

    /// The clock follows every run once more.
    fn tick(&mut self) {
        self.now += 2_000;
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
fn both_wait(root: &Path) -> (Work, [String; 2], Send) {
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
