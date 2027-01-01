//! PRD bot-automation and its stage 3 (round-3) through the runtime: a bot
//! automation's times wake its one thread in its bot's room (B8-B19, D-13,
//! D-14, D-17, D-30; ADR 0070), on the Desk test core whose worker is a
//! channel the test reads.

use std::path::Path;
use std::sync::Arc;

use serde_json::{Value, json};

use super::tests::{event, opened, opened_in, sent};
use super::thread_call::tests::{call as thread_call, rows, started};
use super::{OpenError, SeatReport};
use crate::desk::AdapterId;
use crate::product_analytics::{DeskBotKind, Event, ThreadOpener};
use crate::runtime::Runtime;
use crate::runtime::tests::{RecordedStatistics, wait_for};

const MINUTE_MS: u64 = 60_000;
const DAY_MS: u64 = 24 * 60 * MINUTE_MS;

const TASK: &str = "Sort the new issues by priority";

/// The Desk test core with an empty automations book, read in UTC.
pub(super) fn core(root: &Path) -> (Runtime, std::sync::mpsc::Receiver<super::worker::Order>) {
    let (mut runtime, received) = started(root);
    book(&mut runtime, root, crate::automations::Stored::default());
    (runtime, received)
}

/// Installs `stored` as the book, kept in a file of its own.
pub(super) fn book(runtime: &mut Runtime, root: &Path, stored: crate::automations::Stored) {
    runtime.live = Some(crate::engine::fake::FakeEngine::absent().live());
    let file = root.join(format!("automations-{}.json", stored.automations.len()));
    let (store, _, _) = crate::runtime::automations::restore(file);
    runtime.install_automations_store(store, stored, jiff::tz::TimeZone::UTC);
    runtime.hold_automation_zone();
}

pub(super) fn automations(runtime: &mut Runtime, call: Value) -> Result<Value, String> {
    runtime
        .automation_call(serde_json::from_value(call).expect("a call"))
        .0
}

/// The time twelve hours from now, so no time comes unless a tick is handed it.
pub(super) fn later() -> String {
    let at = jiff::Timestamp::now() + jiff::SignedDuration::from_hours(12);
    at.to_zoned(jiff::tz::TimeZone::UTC)
        .strftime("%H:%M")
        .to_string()
}

/// A daily automation that writes to `bot`: its id and its next time.
fn add_bot(runtime: &mut Runtime, bot: Value) -> (String, u64) {
    let added = automations(
        runtime,
        json!({
            "call": "add", "name": "Issues", "task": TASK,
            "schedule": {"kind": "daily", "time": later()}, "bot": bot,
        }),
    )
    .expect("the automation is made");
    assert!(
        added.get("folder").is_none(),
        "a bot automation has no folder: {added}"
    );
    (
        added["id"].as_str().unwrap().to_owned(),
        added["next_run_at_unix_ms"].as_u64().unwrap(),
    )
}

pub(super) fn show(runtime: &mut Runtime, id: &str) -> Value {
    automations(runtime, json!({"call": "show", "id": id})).expect("shown")
}

pub(super) fn records(runtime: &mut Runtime, id: &str) -> Vec<Value> {
    show(runtime, id)["records"].as_array().unwrap().clone()
}

/// Ticks past the drive interval until every run has queued its message
/// in its thread (`wake_bot_run`), as the clock does each second.
pub(super) fn settle(runtime: &mut Runtime, from: u64) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    let mut at = from;
    while runtime.automation_book().iter().any(|automation| {
        automation
            .active_run()
            .is_some_and(|run| run.state == crate::automations::RunState::Starting)
    }) {
        assert!(
            std::time::Instant::now() < deadline,
            "the runs never woke their threads"
        );
        runtime.desk.threads.test_saved();
        at += 2_000;
        runtime.tick_automations(at);
    }
}

/// The room's rows now, newest first.
fn room(runtime: &mut Runtime) -> Vec<Value> {
    runtime.snapshot_delta_payload(0);
    rows(runtime)
}

/// The bot's conversation, the main one of the default bot.
pub(super) const ROOM: u64 = hide_kit::layout::DESK_CONVERSATION_BASE;

/// The run's turn in its thread: the session opens, the agent reports
/// `report` from the thread's seat, says `words` and ends; then the clock
/// follows the run to its end. The caller's id the report came from.
pub(super) fn answer(
    runtime: &mut Runtime,
    received: &std::sync::mpsc::Receiver<super::worker::Order>,
    report: Option<crate::automations::Outcome>,
    at: u64,
) -> super::seat::Send {
    let send = sent(received);
    answer_to(runtime, (0, &send), report, at);
    send
}

/// The turn of run message `send` in its thread, in seat `seat`, as
/// `answer` takes it.
fn answer_to(
    runtime: &mut Runtime,
    (seat, send): (usize, &super::seat::Send),
    report: Option<crate::automations::Outcome>,
    at: u64,
) {
    reports_to(runtime, (seat, send), report.as_slice(), at);
}

/// `answer_to` with each of `reports` made in turn.
fn reports_to(
    runtime: &mut Runtime,
    (seat, send): (usize, &super::seat::Send),
    reports: &[crate::automations::Outcome],
    at: u64,
) {
    let grant = opened_in(runtime, seat, send.adapter);
    for outcome in reports {
        let caller = crate::workspace_control::desk_caller_id(grant);
        runtime
            .automation_call_by(
                crate::automations::Call::Report {
                    outcome: *outcome,
                    note: Some("미답변 0개".into()),
                },
                Some(&caller),
            )
            .0
            .expect("the run's report is taken");
    }
    runtime.desk_report(super::Report::Seat(
        seat,
        SeatReport::Text {
            tag: send.tag,
            text: "Two questions wait for an answer.".into(),
        },
    ));
    runtime.desk_report(super::Report::Seat(
        seat,
        SeatReport::TurnEnded {
            tag: send.tag,
            outcome: super::seat::TurnOutcome::Done,
        },
    ));
    runtime.snapshot_delta_payload(0);
    runtime.desk.threads.test_saved();
    // The lists are made again once the turn's file is on disk, which lets
    // go of every body nothing holds, before the clock follows the run.
    runtime.compose_desk_threads();
    runtime.tick_automations(at);
}

/// A usage event as it goes out: its name and its properties.
pub(super) type Sent = (&'static str, Vec<(&'static str, &'static str)>);

/// The statistics of `runtime` from here on.
pub(super) fn statistics_of(runtime: &mut Runtime) -> Arc<RecordedStatistics> {
    let statistics = Arc::new(RecordedStatistics::default());
    runtime.install_product_analytics(statistics.clone());
    statistics
}

/// The Privacy switch, as a window sets it.
fn share_statistics(runtime: &mut Runtime, enabled: bool) {
    let switch = json!({
        "schema_version": crate::model::SCHEMA_VERSION, "kind": "product_analytics_set",
        "payload": {"enabled": enabled},
    });
    assert!(runtime.dispatch_json(&serde_json::to_vec(&switch).unwrap()));
}

/// What went out about automations since the last read, as it goes out.
pub(super) fn counted(statistics: &RecordedStatistics) -> Vec<Sent> {
    statistics
        .take()
        .into_iter()
        .map(|event| (event.name(), event.properties()))
        .filter(|(name, _)| name.starts_with("hide_automation_"))
        .collect()
}

/// A bot run that ended `outcome`, by `trigger`.
pub(super) fn ended(outcome: &'static str, trigger: &'static str) -> Sent {
    (
        "hide_automation_run_ended",
        vec![
            ("outcome", outcome),
            ("trigger", trigger),
            ("runner", "bot"),
        ],
    )
}

/// The result of a bot run, by `trigger`, of an automation that wakes by
/// `wake` and notifies `notify`.
pub(super) fn result(
    result: &'static str,
    trigger: &'static str,
    wake: &'static str,
    notify: &'static str,
) -> Sent {
    (
        "hide_automation_run_result",
        vec![
            ("result", result),
            ("trigger", trigger),
            ("wake", wake),
            ("notify", notify),
        ],
    )
}

/// The 스레드 tab's rows for `read`, by number, and its count.
fn listed(runtime: &mut Runtime, read: Value) -> (Vec<u64>, Value) {
    let page = thread_call(runtime, json!({"threads": read})).unwrap();
    let numbers = page["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["number"].as_u64().unwrap())
        .collect();
    (numbers, page["total"].clone())
}

/// Round-3 decisions 2, 3, 4, 11, 12, A12: a bot automation's first time
/// makes its one thread with no post up front in the bot's conversation,
/// handing the agent the task and the automation's lines; every later run
/// wakes that same thread with a new conversation. A run that reports
/// nothing keeps no record, is counted and does not return to the main bot;
/// one that reports nothing at all counts as found and returns through the
/// thread result return; no run waits in Needs You.
#[test]
fn each_time_wakes_the_automation_s_one_thread_with_a_new_conversation() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, received) = core(root.path());
    let (id, due) = add_bot(&mut runtime, json!({"id": "hide"}));

    assert!(runtime.tick_automations(due));
    settle(&mut runtime, due);
    let first = &records(&mut runtime, &id)[0];
    assert_eq!(
        (
            &first["state"],
            &first["trigger"],
            &first["thread"]["number"]
        ),
        (&json!("running"), &json!("scheduled"), &json!(1)),
        "{first}"
    );
    assert_eq!(show(&mut runtime, &id)["thread"]["number"], 1);
    assert!(
        runtime
            .desk
            .threads
            .body(ROOM)
            .is_none_or(|body| body.conversation.items.is_empty()),
        "no run is posted up front in the bot's conversation"
    );
    let line = runtime.desk.threads.line(1).unwrap();
    assert!(line.origin.is_none() && line.reporting, "found runs return");
    let quiet = answer(
        &mut runtime,
        &received,
        Some(crate::automations::Outcome::Nothing),
        due + 2_000,
    );
    assert!(
        quiet.text.starts_with(TASK),
        "the task first: {}",
        quiet.text
    );
    assert!(
        quiet.text.contains("[Automation \"Issues\" · run 1]")
            && quiet.text.contains("hide automation report"),
        "the automation's lines after it: {}",
        quiet.text
    );
    let shown = show(&mut runtime, &id);
    assert_eq!(shown["outcomes"]["quiet"], 1, "{shown}");
    assert!(
        shown["records"].as_array().unwrap().is_empty(),
        "a quiet run keeps no record: {shown}"
    );
    assert!(!runtime.desk.threads.line(1).unwrap().reporting);
    runtime.tick_desk_results(u64::MAX);
    assert!(
        runtime
            .desk
            .threads
            .body(ROOM)
            .is_none_or(|body| body.conversation.items.is_empty()),
        "a quiet run reaches nothing else"
    );

    // Run now wakes the same thread with a new conversation.
    let ran = automations(&mut runtime, json!({"call": "run", "id": id})).unwrap();
    assert_eq!(ran["run"], 2);
    settle(&mut runtime, due);
    assert!(runtime.desk.threads.line(2).is_none(), "one thread");
    assert!(
        runtime.desk.threads.line(1).unwrap().session.is_none(),
        "each run is a new conversation"
    );
    let found = answer(&mut runtime, &received, None, due + 4_000);
    assert!(
        found.text.contains("run 2")
            && found
                .text
                .contains("Quiet runs since one last found something: 1"),
        "{}",
        found.text
    );
    let run = &records(&mut runtime, &id)[0];
    assert_eq!(
        (&run["state"], &run["thread"]["number"], run.get("outcome")),
        (&json!("succeeded"), &json!(1), None),
        "{run}"
    );
    assert!(show(&mut runtime, &id)["outcomes"]["found_at_unix_ms"].is_u64());
    runtime.tick_desk_results(u64::MAX);
    let told = runtime.desk.threads.body(ROOM).is_some_and(|body| {
        body.conversation.items.iter().any(|item| {
            matches!(
                item,
                crate::model::DeskItem::Letter {
                    thread: Some(1),
                    ..
                }
            )
        })
    });
    assert!(told, "a found run returns to the main bot with its thread");

    runtime.snapshot_delta_payload(0);
    let scope = &runtime.snapshot.navigator.agent_scope;
    assert!(scope.automation_asks.is_empty(), "nothing waits in 내 차례");
    let section = runtime.snapshot.automations.clone().unwrap();
    assert_eq!(section.items[0].unseen, 0, "no run to look at (D-18)");
    assert!(!section.items[0].running);
}

/// A daily automation of the default bot named `name` at `time`: its id and
/// its next time.
fn add_named(runtime: &mut Runtime, name: &str, time: &str) -> (String, u64) {
    let added = automations(
        runtime,
        json!({
            "call": "add", "name": name, "task": TASK,
            "schedule": {"kind": "daily", "time": time}, "bot": {"id": "hide"},
        }),
    )
    .expect("the automation is made");
    (
        added["id"].as_str().unwrap().to_owned(),
        added["next_run_at_unix_ms"].as_u64().unwrap(),
    )
}

/// The results the main bot was handed in its turn `send`, by thread.
fn results_in(send: &super::seat::Send) -> Vec<u64> {
    send.text
        .lines()
        .filter_map(|line| line.strip_prefix("[Result #"))
        .filter_map(|rest| rest.split(']').next()?.parse().ok())
        .collect()
}

/// The main bot's turn ends.
fn room_turn_ends(runtime: &mut Runtime, send: &super::seat::Send) {
    let seat = runtime.desk.seats.of(ROOM).unwrap();
    runtime.desk_report(super::Report::Seat(
        seat,
        SeatReport::TurnEnded {
            tag: send.tag,
            outcome: super::seat::TurnOutcome::Done,
        },
    ));
}

/// Three automations of the default bot at one time, each run's message
/// sent in its thread, with a seat for each and the conversation: the run
/// turns, in the order they were sent.
fn three_at_once(
    runtime: &mut Runtime,
    received: &std::sync::mpsc::Receiver<super::worker::Order>,
) -> (u64, [(usize, super::seat::Send); 3]) {
    runtime.desk.stored.settings.threads_cap = Some(4);
    let time = later();
    let (_, due) = add_named(runtime, "Questions", &time);
    add_named(runtime, "Ads", &time);
    add_named(runtime, "Comments", &time);
    assert!(runtime.tick_automations(due));
    settle(runtime, due);
    let next = || loop {
        match received.try_recv().expect("no Send order") {
            super::worker::Order::Seat(seat, super::seat::SeatOrder::Send(send)) => {
                return (seat, *send);
            }
            _ => continue,
        }
    };
    (due, [(); 3].map(|()| next()))
}

/// The automation whose runs wake thread `thread`.
fn id_of(runtime: &Runtime, thread: u64) -> String {
    runtime
        .automation_book()
        .into_iter()
        .find(|automation| automation.bot_run.thread == Some(thread))
        .expect("an automation wakes the thread")
        .id
}

/// When run `send`'s reply came, which its result is told from.
fn replied_at(runtime: &Runtime, send: &super::seat::Send) -> u64 {
    runtime
        .desk
        .threads
        .line(send.thread)
        .unwrap()
        .last_reply_at_ms
        .unwrap()
}

/// Round-3 decision 9 (아침 묶음, S16 가; manage c1): runs of one bot that
/// started for the same time and found something within ten minutes of the
/// first one's result are told by the main bot once; a quiet one is not
/// waited for and not in it (decision 16). The clock is the one handed to
/// each tick.
#[test]
fn runs_that_started_together_are_told_once_within_ten_minutes_of_the_first_result() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, received) = core(root.path());
    let (due, [(one, found), (two, quiet), (three, last)]) = three_at_once(&mut runtime, &received);
    answer_to(&mut runtime, (one, &found), None, due + 10_000);
    let first = replied_at(&runtime, &found);
    assert!(
        !runtime.tick_desk_results(first + 60_000),
        "the others of its time still run"
    );
    assert!(
        runtime.desk_take_results(ROOM).text.is_empty(),
        "a turn of the bot for something else leaves the held result"
    );
    answer_to(
        &mut runtime,
        (two, &quiet),
        Some(crate::automations::Outcome::Nothing),
        due + 20_000,
    );
    assert!(!runtime.tick_desk_results(first + 6 * MINUTE_MS));
    answer_to(&mut runtime, (three, &last), None, due + 30_000);
    assert!(runtime.tick_desk_results(first + 8 * MINUTE_MS));
    let told = sent(&received);
    assert_eq!(told.thread, ROOM);
    let mut both = vec![found.thread, last.thread];
    both.sort_unstable();
    let mut results = results_in(&told);
    results.sort_unstable();
    assert_eq!(
        results, both,
        "once, and not the quiet run #{}",
        quiet.thread
    );
    room_turn_ends(&mut runtime, &told);
    assert!(!runtime.tick_desk_results(u64::MAX), "told once");
}

/// Round-3 decision 13 (scenario S6, S16): the main bot's reply that tells
/// the runs' results names their threads on the wire, so a screen draws
/// each one's thread line under it; a reply of the main bot to anything
/// else names none, and the field is left out.
#[test]
fn a_main_bot_reply_that_tells_runs_names_their_threads() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, received) = core(root.path());
    let (due, [(one, found), (two, quiet), (three, last)]) = three_at_once(&mut runtime, &received);
    answer_to(&mut runtime, (one, &found), None, due + 10_000);
    answer_to(
        &mut runtime,
        (two, &quiet),
        Some(crate::automations::Outcome::Nothing),
        due + 20_000,
    );
    answer_to(&mut runtime, (three, &last), None, due + 30_000);
    assert!(runtime.tick_desk_results(u64::MAX));
    let next = || loop {
        match received.try_recv().expect("no Send order") {
            super::worker::Order::Seat(seat, super::seat::SeatOrder::Send(send)) => {
                return (seat, *send);
            }
            _ => continue,
        }
    };
    let (seat, told) = next();
    assert_eq!(told.thread, ROOM);
    for report in [
        SeatReport::Text {
            tag: told.tag,
            text: "Two new questions and one ad report.".into(),
        },
        SeatReport::TurnEnded {
            tag: told.tag,
            outcome: super::seat::TurnOutcome::Done,
        },
    ] {
        runtime.desk_report(super::Report::Seat(seat, report));
    }
    let reply = |runtime: &Runtime| {
        runtime
            .desk
            .threads
            .body(ROOM)
            .unwrap()
            .conversation
            .items
            .iter()
            .rev()
            .find(|item| matches!(item, crate::model::DeskItem::Reply { .. }))
            .map(|item| serde_json::to_value(item).unwrap())
            .expect("the main bot replied")
    };
    let wire = reply(&runtime);
    let threads: Vec<u64> = serde_json::from_value(wire["automation_threads"].clone())
        .unwrap_or_else(|_| panic!("{wire}"));
    // In the order Hide took their results in.
    let taken: Vec<u64> = runtime
        .desk
        .threads
        .body(ROOM)
        .unwrap()
        .conversation
        .results
        .iter()
        .map(|receipt| receipt.thread)
        .filter(|thread| [found.thread, last.thread].contains(thread))
        .collect();
    assert_eq!(taken.len(), 2, "{taken:?}");
    assert_eq!(threads, taken, "not the quiet run #{}", quiet.thread);
    // The runs' threads started in no message of the conversation, and
    // their rows come with the page that holds the reply.
    let page = thread_call(
        &mut runtime,
        json!({"read": {"thread": ROOM, "before": null}}),
    )
    .unwrap();
    let rows: Vec<u64> = page["threads"]
        .as_array()
        .unwrap_or_else(|| panic!("{page}"))
        .iter()
        .map(|row| row["number"].as_u64().unwrap())
        .collect();
    for thread in &taken {
        assert!(rows.contains(thread), "#{thread} in {rows:?}");
    }
    assert!(!rows.contains(&quiet.thread), "{rows:?}");

    thread_call(
        &mut runtime,
        json!({"send": {"thread": ROOM, "text": "anything else?"}}),
    )
    .unwrap();
    let (seat, asked) = next();
    assert_eq!(asked.thread, ROOM);
    for report in [
        SeatReport::Text {
            tag: asked.tag,
            text: "Nothing else.".into(),
        },
        SeatReport::TurnEnded {
            tag: asked.tag,
            outcome: super::seat::TurnOutcome::Done,
        },
    ] {
        runtime.desk_report(super::Report::Seat(seat, report));
    }
    let wire = reply(&runtime);
    assert_eq!(wire["text"], "Nothing else.", "{wire}");
    assert!(wire.get("automation_threads").is_none(), "{wire}");
}

/// Round-3 decision 9: the first result of a time waits ten minutes at
/// most, and a run of that time that ends after them comes on its own.
#[test]
fn a_run_that_ends_past_ten_minutes_of_the_first_result_comes_on_its_own() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, received) = core(root.path());
    let (due, [(one, early), (two, quiet), (three, late)]) = three_at_once(&mut runtime, &received);
    answer_to(&mut runtime, (one, &early), None, due + 10_000);
    let first = replied_at(&runtime, &early);
    let bundle = super::results::BUNDLE_MS;
    assert!(!runtime.tick_desk_results(first + bundle - 1));
    assert!(runtime.tick_desk_results(first + bundle));
    let told = sent(&received);
    assert_eq!(results_in(&told), [early.thread]);
    room_turn_ends(&mut runtime, &told);
    answer_to(
        &mut runtime,
        (two, &quiet),
        Some(crate::automations::Outcome::Nothing),
        due + 20_000,
    );
    answer_to(&mut runtime, (three, &late), None, due + 30_000);
    assert!(runtime.tick_desk_results(u64::MAX));
    let told = sent(&received);
    assert_eq!(results_in(&told), [late.thread], "on its own");
}

/// Round-3 decision 9 with `정리 묻기`: a quiet run that returns because its
/// automation found nothing for long joins its time's bundle.
#[test]
fn a_long_quiet_run_returns_with_the_others_of_its_time() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, received) = core(root.path());
    let (due, [(one, found), (two, quiet), (three, last)]) = three_at_once(&mut runtime, &received);
    {
        let automation = runtime.test_automation_mut(&id_of(&runtime, quiet.thread));
        automation.created_at_unix_ms = due - 20 * DAY_MS;
        automation.bot_run.outcomes.quiet = crate::automations::QUIET_ASK_RUNS - 1;
    }
    answer_to(&mut runtime, (one, &found), None, due + 10_000);
    let first = replied_at(&runtime, &found);
    answer_to(
        &mut runtime,
        (two, &quiet),
        Some(crate::automations::Outcome::Nothing),
        due + 20_000,
    );
    assert!(!runtime.tick_desk_results(first + 60_000), "one still runs");
    answer_to(&mut runtime, (three, &last), None, due + 30_000);
    assert!(runtime.tick_desk_results(first + 2 * MINUTE_MS));
    let told = sent(&received);
    let mut all = vec![found.thread, quiet.thread, last.thread];
    all.sort_unstable();
    let mut results = results_in(&told);
    results.sort_unstable();
    assert_eq!(results, all, "{}", told.text);
    assert_eq!(told.text.matches("has found nothing since").count(), 1);
}

/// Round-3 decision 9: a result held for its time's others returns before
/// the next run of its own automation wakes the thread, which would
/// otherwise replace it.
#[test]
fn a_held_result_returns_before_its_automation_s_next_run_wakes_the_thread() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, received) = core(root.path());
    let (due, [(one, found), ..]) = three_at_once(&mut runtime, &received);
    answer_to(&mut runtime, (one, &found), None, due + 10_000);
    let first = replied_at(&runtime, &found);
    assert!(!runtime.tick_desk_results(first + 60_000), "held");
    let id = id_of(&runtime, found.thread);
    automations(&mut runtime, json!({"call": "run", "id": id})).unwrap();
    settle(&mut runtime, due + 40_000);
    let returned = runtime.desk.threads.body(ROOM).is_some_and(|body| {
        body.conversation.items.iter().any(|item| {
            matches!(item, crate::model::DeskItem::Letter { thread: Some(n), .. } if *n == found.thread)
        })
    });
    assert!(
        returned,
        "the held result returned before the run's message"
    );
}

/// ADR 0070 `RunMark`: the first run, whose message is the head of the
/// thread it made, marks the head's author with how it ended, so the thread
/// folds a quiet first run as it folds a later one.
#[test]
fn a_quiet_first_run_marks_the_head_of_the_thread_it_made() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, received) = core(root.path());
    let (id, due) = add_bot(&mut runtime, json!({"id": "hide"}));
    assert!(runtime.tick_automations(due));
    settle(&mut runtime, due);
    let send = answer(
        &mut runtime,
        &received,
        Some(crate::automations::Outcome::Nothing),
        due + 10_000,
    );
    assert_eq!(show(&mut runtime, &id)["outcomes"]["quiet"], 1);
    let page = thread_call(&mut runtime, json!({"read": {"thread": send.thread}})).unwrap();
    let run = &page["head"]["author"]["run"];
    assert_eq!(
        (&run["number"], &run["outcome"]),
        (&json!(1), &json!("nothing")),
        "{}",
        page["head"]
    );
}

/// Round-3 `정리 묻기` (S16 다): the quiet run that makes an automation one
/// that found nothing for two weeks over ten quiet runs returns to the main
/// bot with what Hide knows of it, once; the next quiet run reaches nothing.
#[test]
fn a_long_quiet_automation_is_told_to_its_main_bot_once() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, received) = core(root.path());
    let (id, due) = add_bot(&mut runtime, json!({"id": "hide"}));
    {
        let automation = runtime.test_automation_mut(&id);
        automation.created_at_unix_ms = due - 20 * DAY_MS;
        automation.bot_run.outcomes.quiet = crate::automations::QUIET_ASK_RUNS - 1;
    }
    for round in 1..=2u64 {
        automations(&mut runtime, json!({"call": "run", "id": id})).unwrap();
        settle(&mut runtime, due);
        answer(
            &mut runtime,
            &received,
            Some(crate::automations::Outcome::Nothing),
            due + round * 10_000,
        );
        let told = runtime.tick_desk_results(u64::MAX);
        if round == 1 {
            assert!(told, "the run that turns it long quiet returns");
            let summary = sent(&received);
            assert!(
                summary.text.contains(&format!(
                    "[Automation {id} \"Issues\" has found nothing since"
                )) && summary.text.contains("10 quiet runs in a row"),
                "{}",
                summary.text
            );
            room_turn_ends(&mut runtime, &summary);
        } else {
            assert!(!told, "once in a quiet stretch");
        }
    }
    let shown = show(&mut runtime, &id);
    assert_eq!(shown["outcomes"]["quiet"], 11, "{shown}");
    assert_eq!(shown["outcomes"]["last"]["outcome"], "nothing");
    assert_eq!(shown["outcomes"]["quiet_told"], true);
}

/// Round-3 `건너뜀 · 앞 회차 진행 중`: a time that comes while the run
/// before still works in the thread is skipped, the skips in a row one line
/// with their count.
#[test]
fn a_time_while_its_run_still_works_is_skipped_and_counted() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, _received) = core(root.path());
    let (id, due) = add_bot(&mut runtime, json!({"id": "hide"}));
    assert!(runtime.tick_automations(due));
    settle(&mut runtime, due);
    assert!(runtime.tick_automations(due + DAY_MS));
    assert!(runtime.tick_automations(due + 2 * DAY_MS));
    let records = records(&mut runtime, &id);
    assert_eq!(
        (
            &records[0]["kind"],
            &records[0]["reason"]["kind"],
            &records[0]["count"]
        ),
        (&json!("skipped"), &json!("previous_running"), &json!(2)),
        "{records:?}"
    );
    assert_eq!(records[1]["state"], "running");
}

/// Two bot automations at the same time with one seat for Hide Bot's
/// threads: the one whose run holds the seat, the one whose run's message
/// waits in the seat line, that run's thread, and the time.
fn two_at_one_seat(
    runtime: &mut Runtime,
    received: &std::sync::mpsc::Receiver<super::worker::Order>,
) -> (String, String, u64, u64) {
    runtime.desk.stored.settings.threads_cap = Some(1);
    let time = later();
    let mut add = |name: &str| {
        let added = automations(
            runtime,
            json!({
                "call": "add", "name": name, "task": TASK,
                "schedule": {"kind": "daily", "time": time}, "bot": {"id": "hide"},
            }),
        )
        .expect("the automation is made");
        (
            added["id"].as_str().unwrap().to_owned(),
            added["next_run_at_unix_ms"].as_u64().unwrap(),
        )
    };
    let (first, due) = add("Issues");
    let (second, _) = add("Releases");
    assert!(runtime.tick_automations(due));
    settle(runtime, due);
    let working = sent(received);
    let thread_of =
        |runtime: &mut Runtime, id: &str| show(runtime, id)["thread"]["number"].as_u64().unwrap();
    let (seated, waiting) = if working.thread == thread_of(runtime, &first) {
        (first, second)
    } else {
        (second, first)
    };
    let thread = thread_of(runtime, &waiting);
    (seated, waiting, thread, due)
}

/// Round-3 decisions 8, 17: a run whose message waits for a seat at the
/// bot's cap longer than five minutes is taken back unsent and the time is
/// skipped, while the run holding the seat goes on.
#[test]
fn a_run_left_waiting_for_a_seat_is_taken_back_and_its_time_skipped() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, received) = core(root.path());
    let (seated, waiting, thread, due) = two_at_one_seat(&mut runtime, &received);
    runtime.tick_automations(due + 4 * MINUTE_MS);
    assert_eq!(records(&mut runtime, &waiting)[0]["state"], "running");
    runtime.tick_automations(due + 6 * MINUTE_MS);
    let skipped = records(&mut runtime, &waiting);
    assert_eq!(
        (&skipped[0]["kind"], &skipped[0]["reason"]["kind"]),
        (&json!("skipped"), &json!("seats_full")),
        "{skipped:?}"
    );
    assert!(
        runtime
            .desk
            .threads
            .body(thread)
            .is_some_and(|body| body.queued.is_empty()),
        "its message is taken back unsent"
    );
    assert_eq!(records(&mut runtime, &seated)[0]["state"], "running");
    assert!(
        std::iter::from_fn(|| received.try_recv().ok()).all(|order| !matches!(
            order,
            super::worker::Order::Seat(_, super::seat::SeatOrder::Send(_))
        )),
        "the message taken back never reaches an agent"
    );
}

/// Review S2: a run whose message the operator takes out of the line ends
/// stopped, by a person's hand, rather than wait for a turn that never
/// comes; the automation goes on.
#[test]
fn a_run_whose_message_the_operator_takes_out_ends_stopped() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, received) = core(root.path());
    let (_, waiting, thread, due) = two_at_one_seat(&mut runtime, &received);
    let item = runtime
        .desk
        .threads
        .body(thread)
        .and_then(|body| body.queued.first().map(|message| message.id))
        .expect("its message waits");
    assert!(event(
        &mut runtime,
        "desk_queued_remove",
        json!({"thread": thread, "id": item})
    ));
    runtime.snapshot_delta_payload(0);
    runtime.tick_automations(due + 10_000);
    let shown = show(&mut runtime, &waiting);
    assert_eq!(shown["records"][0]["state"], "stopped", "{shown}");
    assert!(shown["paused"].is_null(), "{shown}");
}

/// Round-3 decisions 7, 22: deleting the automation's thread stops it, a run
/// going there ending stopped, with its own line and no ring; turned on
/// again, its next run makes a new thread.
#[test]
fn deleting_its_thread_stops_it_quietly_and_on_again_it_makes_a_new_thread() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, _received) = core(root.path());
    let (id, due) = add_bot(&mut runtime, json!({"id": "hide"}));
    assert!(runtime.tick_automations(due));
    settle(&mut runtime, due);
    thread_call(&mut runtime, json!({"delete": {"thread": 1}})).unwrap();
    let shown = show(&mut runtime, &id);
    assert_eq!(shown["paused"]["reason"], "thread_deleted", "{shown}");
    assert!(shown.get("thread").is_none());
    assert_eq!(shown["records"][0]["state"], "stopped");
    runtime.snapshot_delta_payload(0);
    assert!(
        runtime
            .snapshot
            .navigator
            .agent_scope
            .automation_asks
            .is_empty(),
        "the operator's own delete rings nothing"
    );
    automations(&mut runtime, json!({"call": "resume", "id": id})).unwrap();
    automations(&mut runtime, json!({"call": "run", "id": id})).unwrap();
    settle(&mut runtime, due);
    assert_eq!(records(&mut runtime, &id)[0]["thread"]["number"], 2);
    assert_eq!(show(&mut runtime, &id)["thread"]["number"], 2);
    // The run names its own message in the thread, which a press on it opens
    // (the operator's 자동화 ⇄ 스레드 mockup, 9).
    let item = records(&mut runtime, &id)[0]["thread"]["item"]
        .as_u64()
        .expect("the run's message");
    assert!(
        runtime.desk.threads.body(2).is_some_and(|body| body
            .conversation
            .items
            .iter()
            .any(|one| one.id() == item)),
        "its message stands in its thread"
    );
}

/// Round-3 `놓치지 않기`: three runs in a row that could not check stop the
/// automation, which rings in 내 차례.
#[test]
fn three_runs_that_could_not_check_stop_it_for_the_operator() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, received) = core(root.path());
    let (id, due) = add_bot(&mut runtime, json!({"id": "hide"}));
    for round in 1..=3u64 {
        automations(&mut runtime, json!({"call": "run", "id": id})).unwrap();
        settle(&mut runtime, due);
        answer(
            &mut runtime,
            &received,
            Some(crate::automations::Outcome::Unchecked),
            due + round * 10_000,
        );
    }
    let shown = show(&mut runtime, &id);
    assert_eq!(shown["paused"]["reason"], "unchecked", "{shown}");
    assert_eq!(shown["outcomes"]["unchecked"], 3);
    runtime.snapshot_delta_payload(0);
    assert_eq!(
        runtime.snapshot.navigator.agent_scope.automation_asks,
        std::slice::from_ref(&id)
    );
    // It stands over the bot's main box too, until put away or on again.
    let standing = |runtime: &Runtime| {
        runtime.snapshot.desk_threads.as_deref().unwrap().bots[0]
            .checks
            .clone()
    };
    let [stop] = standing(&runtime).try_into().expect("the stop alone");
    assert!(
        matches!(&stop.what, crate::model::DeskCheckKind::AutomationStopped {
            id: stopped, reason: crate::automations::PauseReason::Unchecked, ..
        } if *stopped == id),
        "{stop:?}"
    );
    for (status, left) in [("dismissed", 0), ("open", 1)] {
        let fold = json!({"ids": [stop.id], "status": status});
        assert!(event(&mut runtime, "desk_ask_fold", fold));
        assert_eq!(standing(&runtime).len(), left, "{status}");
    }
    // Turned on again, its count starts again: one more run that could not
    // check does not stop it.
    automations(&mut runtime, json!({"call": "resume", "id": id})).unwrap();
    assert!(
        show(&mut runtime, &id)["outcomes"]
            .get("unchecked")
            .is_none()
    );
    runtime.snapshot_delta_payload(0);
    assert!(standing(&runtime).is_empty(), "on again");
    automations(&mut runtime, json!({"call": "run", "id": id})).unwrap();
    settle(&mut runtime, due);
    answer(
        &mut runtime,
        &received,
        Some(crate::automations::Outcome::Unchecked),
        due + 40_000,
    );
    let shown = show(&mut runtime, &id);
    assert!(shown["paused"].is_null(), "{shown}");
    assert_eq!(shown["outcomes"]["unchecked"], 1);
}

/// Round-3 decision 4: only the run a thread was woken for reports, and
/// `done` only for an automation that runs until done.
#[test]
fn a_report_is_taken_only_from_a_thread_its_run_woke() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, received) = core(root.path());
    thread_call(
        &mut runtime,
        json!({"send": {"text": "look at the issues", "intent": "own"}}),
    )
    .unwrap();
    let send = sent(&received);
    let grant = opened(&mut runtime, send.adapter);
    let caller = crate::workspace_control::desk_caller_id(grant);
    let report = |outcome| crate::automations::Call::Report {
        outcome,
        note: None,
    };
    assert_eq!(
        runtime
            .automation_call_by(report(crate::automations::Outcome::Found), Some(&caller))
            .0,
        Err("automation_report_no_run".to_owned())
    );
    assert_eq!(
        runtime
            .automation_call_by(report(crate::automations::Outcome::Found), None)
            .0,
        Err("automation_report_no_run".to_owned())
    );
    runtime.test_seat_report(SeatReport::TurnEnded {
        tag: send.tag,
        outcome: super::seat::TurnOutcome::Done,
    });

    let (id, due) = add_bot(&mut runtime, json!({"id": "hide"}));
    assert!(runtime.tick_automations(due));
    settle(&mut runtime, due);
    let send = sent(&received);
    let grant = opened(&mut runtime, send.adapter);
    let caller = crate::workspace_control::desk_caller_id(grant);
    assert_eq!(
        runtime
            .automation_call_by(report(crate::automations::Outcome::Done), Some(&caller))
            .0,
        Err("automation_report_not_until_done".to_owned())
    );
    automations(
        &mut runtime,
        json!({"call": "edit", "id": id, "until": {"done": "the issues are sorted"}}),
    )
    .unwrap();
    let taken = runtime
        .automation_call_by(report(crate::automations::Outcome::Done), Some(&caller))
        .0
        .unwrap();
    assert_eq!(taken["outcome"], "done");
    // The run's message in its thread carries how it ended, which the thread
    // folds a quiet run by.
    let thread = show(&mut runtime, &id)["thread"]["number"]
        .as_u64()
        .unwrap();
    let mark = runtime.desk.threads.body(thread).and_then(|body| {
        body.conversation
            .items
            .iter()
            .find_map(|placed| match placed {
                crate::model::DeskItem::User {
                    author: crate::model::DeskThreadOpener::Automation { run, .. },
                    ..
                } => run.clone(),
                _ => None,
            })
    });
    assert_eq!(
        mark,
        Some(crate::automations::RunMark {
            number: 1,
            outcome: Some(crate::automations::Outcome::Done),
            note: None,
        })
    );
}

/// Round-3 decisions 2, 13: an automation made from a work thread's seat
/// wakes that thread; one made from the bot's conversation gets a thread of
/// its own that starts from the reply under way, which holds its card.
#[test]
fn an_automation_follows_its_work_thread_or_starts_from_the_reply_that_made_it() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, received) = core(root.path());
    let add = |runtime: &mut Runtime, caller: &str, name: &str| {
        let draft = serde_json::from_value(json!({
            "name": name, "task": TASK, "schedule": {"kind": "daily", "time": later()},
            "bot": {"id": "hide"},
        }))
        .unwrap();
        runtime
            .automation_call_by(crate::automations::Call::Add(draft), Some(caller))
            .0
            .expect("made")["id"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    thread_call(
        &mut runtime,
        json!({"send": {"text": "watch EP03 tonight", "intent": "work"}}),
    )
    .unwrap();
    let send = sent(&received);
    let grant = opened(&mut runtime, send.adapter);
    let follow = add(
        &mut runtime,
        &crate::workspace_control::desk_caller_id(grant),
        "EP03",
    );
    assert_eq!(show(&mut runtime, &follow)["thread"]["number"], send.thread);
    runtime.test_seat_report(SeatReport::TurnEnded {
        tag: send.tag,
        outcome: super::seat::TurnOutcome::Done,
    });
    // Resting, the work thread it follows up is not over: it stands in 진행
    // 중, opened in the room, never in `자동화가`, which holds what an
    // automation opened (round-3 S17, 정한 것 28).
    runtime.snapshot_delta_payload(0);
    let going = json!({"bot": "hide", "place": "all", "ongoing": true});
    assert!(listed(&mut runtime, going).0.contains(&send.thread));
    let over = json!({"bot": "hide", "place": "all", "ongoing": false});
    assert!(!listed(&mut runtime, over).0.contains(&send.thread));
    let automated = json!({"bot": "hide", "place": "all", "opened": {"kind": "automation"}});
    assert!(listed(&mut runtime, automated).0.is_empty());

    thread_call(
        &mut runtime,
        json!({"send": {"text": "remind me every morning", "source": "conversation"}}),
    )
    .unwrap();
    let send = sent(&received);
    assert_eq!(send.thread, ROOM);
    let seat = runtime
        .desk
        .seats
        .of(ROOM)
        .expect("the conversation's seat");
    let grant = opened_in(&mut runtime, seat, send.adapter);
    let own = add(
        &mut runtime,
        &crate::workspace_control::desk_caller_id(grant),
        "Morning",
    );
    assert!(show(&mut runtime, &own).get("thread").is_none());
    automations(&mut runtime, json!({"call": "run", "id": own})).unwrap();
    settle(&mut runtime, super::super::unix_milliseconds());
    let thread = show(&mut runtime, &own)["thread"]["number"]
        .as_u64()
        .unwrap();
    let origin = runtime.desk.threads.line(thread).unwrap().origin.unwrap();
    assert_eq!(origin.conversation, ROOM);
    assert_eq!(
        origin.opened_by,
        crate::model::DeskThreadOpenedBy::Automation
    );
    let anchor = runtime
        .desk
        .threads
        .body(ROOM)
        .and_then(|body| {
            body.conversation
                .items
                .iter()
                .rev()
                .find(|item| matches!(item, crate::model::DeskItem::Reply { .. }))
                .map(crate::model::DeskItem::id)
        })
        .expect("the reply under way");
    assert_eq!(
        origin.item, anchor,
        "the thread starts from the card's reply"
    );
}

/// Round-3 정한 것 3 (S3): a change the bot makes in its conversation turn
/// gives that turn's reply the automation's card, as it is now, and nothing
/// else does: a turn that only names it, or a change from a work thread.
#[test]
fn a_change_in_the_bot_s_conversation_turn_gives_its_reply_the_card() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, received) = core(root.path());
    let call = |runtime: &mut Runtime, caller: &str, call: Value| {
        runtime
            .automation_call_by(serde_json::from_value(call).unwrap(), Some(caller))
            .0
            .expect("taken")
    };
    let last_reply = |runtime: &Runtime| {
        runtime
            .desk
            .threads
            .body(ROOM)
            .and_then(|body| {
                body.conversation
                    .items
                    .iter()
                    .rev()
                    .find_map(|item| match item {
                        crate::model::DeskItem::Reply {
                            id,
                            changed_automations,
                            ..
                        } => Some((*id, changed_automations.clone())),
                        _ => None,
                    })
            })
            .expect("a reply")
    };
    let turn = |runtime: &mut Runtime, text: &str| {
        thread_call(
            runtime,
            json!({"send": {"text": text, "source": "conversation"}}),
        )
        .unwrap();
        let send = sent(&received);
        let seat = runtime
            .desk
            .seats
            .of(ROOM)
            .expect("the conversation's seat");
        let grant = opened_in(runtime, seat, send.adapter);
        (send, crate::workspace_control::desk_caller_id(grant))
    };
    let (send, caller) = turn(&mut runtime, "remind me every morning");
    let id = call(
        &mut runtime,
        &caller,
        json!({"call": "add", "name": "Morning", "task": TASK, "schedule": {"kind": "daily", "time": later()}, "bot": {"id": "hide"}}),
    )["id"]
        .as_str()
        .unwrap()
        .to_owned();
    runtime.test_seat_report(SeatReport::TurnEnded {
        tag: send.tag,
        outcome: super::seat::TurnOutcome::Done,
    });
    let (made, changed) = last_reply(&runtime);
    assert!(changed.is_empty(), "an add's card is its origin's");

    let (send, caller) = turn(&mut runtime, "collect them instead");
    call(
        &mut runtime,
        &caller,
        json!({"call": "edit", "id": "Morning", "notify": "collect"}),
    );
    runtime.test_seat_report(SeatReport::TurnEnded {
        tag: send.tag,
        outcome: super::seat::TurnOutcome::Done,
    });
    let (edited, changed) = last_reply(&runtime);
    assert!(edited > made);
    assert_eq!(
        changed,
        vec![id.clone()],
        "named by id, though edited by its name"
    );
    let wire = serde_json::to_value(
        runtime
            .desk
            .threads
            .body(ROOM)
            .unwrap()
            .conversation
            .items
            .iter()
            .find(|item| item.id() == edited)
            .unwrap(),
    )
    .unwrap();
    assert_eq!(wire["changed_automations"], json!([id]));

    // A turn that edits nothing leaves its reply without one, and a reply
    // without one writes no field an older reader would meet.
    let (send, _) = turn(&mut runtime, "how is Morning doing?");
    runtime.test_seat_report(SeatReport::TurnEnded {
        tag: send.tag,
        outcome: super::seat::TurnOutcome::Done,
    });
    if let Some(reply) = runtime
        .desk
        .threads
        .body(ROOM)
        .unwrap()
        .conversation
        .items
        .iter()
        .rev()
        .find(|item| matches!(item, crate::model::DeskItem::Reply { .. }) && item.id() > edited)
    {
        assert!(
            serde_json::to_value(reply)
                .unwrap()
                .get("changed_automations")
                .is_none()
        );
    }

    // A change handed to a work thread the bot opened from the conversation
    // rides its reply, then the result's receipt, to the main bot's reply
    // that tells it, though the thread's body has left memory by then.
    thread_call(
        &mut runtime,
        json!({"send": {"text": "watch EP03 tonight", "intent": "work"}}),
    )
    .unwrap();
    let send = sent(&received);
    {
        let line = runtime.desk.threads.line_mut(send.thread).unwrap();
        line.origin = Some(crate::model::DeskThreadOrigin {
            conversation: ROOM,
            item: 1,
            opened_by: crate::model::DeskThreadOpenedBy::Bot,
            asked_in: crate::model::DeskThreadAskedIn::Conversation,
        });
        line.reporting = true;
    }
    let seat = runtime
        .desk
        .seats
        .of(send.thread)
        .expect("the work thread's seat");
    let grant = opened_in(&mut runtime, seat, send.adapter);
    call(
        &mut runtime,
        &crate::workspace_control::desk_caller_id(grant),
        json!({"call": "edit", "id": id, "notify": "found"}),
    );
    runtime.desk_report(super::Report::Seat(
        seat,
        SeatReport::Text {
            tag: send.tag,
            text: "Morning tells what it finds now.".into(),
        },
    ));
    runtime.desk_report(super::Report::Seat(
        seat,
        SeatReport::TurnEnded {
            tag: send.tag,
            outcome: super::seat::TurnOutcome::Done,
        },
    ));
    let work_reply = runtime
        .desk
        .threads
        .body(send.thread)
        .expect("the work thread")
        .conversation
        .items
        .iter()
        .rev()
        .find_map(|item| match item {
            crate::model::DeskItem::Reply {
                changed_automations,
                ..
            } => Some(changed_automations.clone()),
            _ => None,
        })
        .expect("the work thread's reply");
    assert_eq!(work_reply, vec![id.clone()]);
    runtime.desk_collect_results(
        super::results::Collect::Room(ROOM),
        super::super::unix_milliseconds(),
    );
    let receipt = runtime
        .desk
        .threads
        .body(ROOM)
        .unwrap()
        .conversation
        .results
        .iter()
        .find(|receipt| receipt.thread == send.thread)
        .cloned()
        .expect("the work thread's result");
    assert_eq!(receipt.changed, vec![id.clone()]);
    // Its body leaves memory before the main bot's turn ends.
    runtime
        .desk
        .threads
        .line_mut(send.thread)
        .unwrap()
        .reporting = false;
    runtime.desk.threads.test_saved();
    runtime.desk.threads.evict(|number| number != send.thread);
    assert!(runtime.desk.threads.body(send.thread).is_none());
    assert_eq!(
        runtime.desk_told_changed_automations(ROOM, &[receipt.item]),
        vec![id.clone()]
    );
    assert!(runtime.desk_told_changed_automations(ROOM, &[]).is_empty());
}

/// Review round 1 (S2, S6, S19): a run settling its automation's check
/// method in the automation's own thread is no change the operator asked
/// for: neither its reply nor its result carries the automation's card.
#[test]
fn a_run_settling_its_own_method_gives_no_card() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, received) = core(root.path());
    let (id, due) = add_bot(&mut runtime, json!({"id": "hide"}));
    assert!(runtime.tick_automations(due));
    settle(&mut runtime, due);
    let send = sent(&received);
    let grant = opened_in(&mut runtime, 0, send.adapter);
    let caller = crate::workspace_control::desk_caller_id(grant);
    runtime
        .automation_call_by(
            serde_json::from_value(
                json!({"call": "edit", "id": id, "method": {"line": "Reads the board"}}),
            )
            .unwrap(),
            Some(&caller),
        )
        .0
        .expect("the run settles its method");
    answer_to(
        &mut runtime,
        (0, &send),
        Some(crate::automations::Outcome::Found),
        due + 2_000,
    );
    let thread = show(&mut runtime, &id)["thread"]["number"]
        .as_u64()
        .unwrap();
    let carried = |runtime: &Runtime, number: u64| {
        runtime.desk.threads.body(number).is_some_and(|body| {
            body.conversation.items.iter().any(|item| {
                matches!(item, crate::model::DeskItem::Reply { changed_automations, .. } if !changed_automations.is_empty())
            })
        })
    };
    assert!(!carried(&runtime, thread));
    assert!(!carried(&runtime, ROOM));
    assert!(
        runtime
            .desk
            .threads
            .body(ROOM)
            .unwrap()
            .conversation
            .results
            .iter()
            .all(|receipt| receipt.changed.is_empty())
    );
}

/// Review S1 (round-3 decision 21, `놓치지 않기`): a run's reply is no line
/// to read, yet a question Hide AI reads in it after the run ended still
/// stands in 내 차례, not among the read ones, and the automation's next
/// time is skipped while it does.
#[test]
fn a_question_hide_ai_reads_in_a_run_s_reply_stands_for_the_operator() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, received) = core(root.path());
    let (id, due) = add_bot(&mut runtime, json!({"id": "hide"}));
    assert!(runtime.tick_automations(due));
    settle(&mut runtime, due);
    answer(
        &mut runtime,
        &received,
        Some(crate::automations::Outcome::Nothing),
        due + 2_000,
    );
    runtime.compose_desk_threads();
    let section = runtime.snapshot.desk_threads.clone().unwrap();
    assert!(!section.reads.contains(&1), "{:?}", section.reads);
    let reply = runtime.desk.threads.line(1).unwrap().last_reply.unwrap();
    assert!(
        runtime.desk_thread_labels(vec![crate::labels::worker::ThreadLabel {
            number: 1,
            reply: Some((reply, crate::labels::analysis::LabelEnd::Question)),
            line: Some("Which board first?".into()),
            ..Default::default()
        }])
    );
    let section = runtime.snapshot.desk_threads.clone().unwrap();
    assert!(section.asking.contains(&1), "{:?}", section.asking);
    assert!(section.resting.is_empty(), "{:?}", section.resting);
    assert!(runtime.tick_automations(due + DAY_MS));
    assert_eq!(
        records(&mut runtime, &id)[0]["reason"]["kind"],
        "previous_running"
    );
}

/// A run's reply is no line to read before the run ends, over a question of
/// the thread the operator read too: the thread rests with that question, as
/// its mark and its bot's dot say.
#[test]
fn a_read_question_rests_over_the_reply_of_a_run_that_goes_on() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, _received) = core(root.path());
    let (_, due) = add_bot(&mut runtime, json!({"id": "hide"}));
    assert!(runtime.tick_automations(due));
    settle(&mut runtime, due);
    runtime
        .desk_place_ask(1, "Which board first?", &[], None, None, Default::default())
        .unwrap();
    assert!(event(
        &mut runtime,
        "desk_thread_seen",
        json!({"thread": 1})
    ));
    let card = runtime.desk.threads.line(1).unwrap().seen;
    runtime.test_thread_reply(1, card + 1);
    assert!(runtime.automation_wakes(1), "the run goes on");
    let section = runtime.snapshot.desk_threads.as_deref().unwrap();
    assert!(section.reads.is_empty() && !section.bots[0].unread);
    assert_eq!(section.resting.len(), 1);
    let row = section.rows.iter().find(|row| row.number == 1).unwrap();
    assert_eq!(
        (row.mark, row.mark_read),
        (crate::agent_state::RowMark::Turn, true)
    );
}

/// The same reply over a session the run handed its work to: the run goes on
/// until that session ends, so the thread stands in 작업 중 as its mark says,
/// never green on no list.
#[test]
fn a_run_that_waits_on_its_session_stands_among_the_working() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, received) = core(root.path());
    let (_, due) = add_bot(&mut runtime, json!({"id": "hide"}));
    assert!(runtime.tick_automations(due));
    settle(&mut runtime, due);
    let turn = sent(&received);
    opened(&mut runtime, turn.adapter);
    runtime.test_seat_report(SeatReport::Text {
        tag: turn.tag,
        text: "맡겼어요".into(),
    });
    runtime.test_seat_report(SeatReport::TurnEnded {
        tag: turn.tag,
        outcome: super::seat::TurnOutcome::Done,
    });
    let working = super::threads::SpawnedFacts {
        working: true,
        ..Default::default()
    };
    runtime.desk.threads.read_spawned([(1, working)].into());
    runtime.compose_desk_threads();
    assert!(runtime.automation_wakes(1), "the run goes on");
    let section = runtime.snapshot.desk_threads.as_deref().unwrap();
    let row = section.rows.iter().find(|row| row.number == 1).unwrap();
    assert_eq!(
        (row.state, row.mark, row.unread),
        (
            crate::model::DeskThreadState::Working,
            crate::agent_state::RowMark::Waiting,
            false
        )
    );
    assert_eq!(
        (&section.active[..], &section.reads[..]),
        (&[1][..], &[][..])
    );
    assert!(!section.bots[0].unread);
}

/// A run whose turn failed leaves its cut reply to read as soon as the run
/// ends, with nothing of Hide Bot's happening after it: the operator hears
/// of a failed wake on every list.
#[test]
fn a_failed_run_s_reply_is_one_to_read_once_the_run_ends() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, received) = core(root.path());
    let (_, due) = add_bot(&mut runtime, json!({"id": "hide"}));
    assert!(runtime.tick_automations(due));
    settle(&mut runtime, due);
    let turn = sent(&received);
    opened(&mut runtime, turn.adapter);
    runtime.test_seat_report(SeatReport::Text {
        tag: turn.tag,
        text: "보는 중".into(),
    });
    runtime.test_seat_report(SeatReport::TurnEnded {
        tag: turn.tag,
        outcome: super::seat::TurnOutcome::Failed(None),
    });
    assert!(runtime.tick_automations(due + 60_000));
    assert!(!runtime.automation_wakes(1), "the run ended");
    runtime.snapshot_delta_payload(0);
    let section = runtime.snapshot.desk_threads.as_deref().unwrap();
    assert_eq!(section.reads, [1]);
    assert!(section.bots[0].unread);
    let row = section.rows.iter().find(|row| row.number == 1).unwrap();
    assert_eq!(row.mark, crate::agent_state::RowMark::Unread);
}

/// Round-3 decisions 15, 16: a thread a live automation wakes stays out of
/// the main bot's thread changes, which still tell another thread's, and
/// the sweep at the thread cap keeps it, however old, while its automation
/// lives.
#[test]
fn a_live_automation_thread_stays_out_of_the_changes_and_outlives_the_sweep() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, received) = core(root.path());
    let (_, due) = add_bot(&mut runtime, json!({"id": "hide"}));
    assert!(runtime.tick_automations(due));
    settle(&mut runtime, due);
    answer(
        &mut runtime,
        &received,
        Some(crate::automations::Outcome::Nothing),
        due + 2_000,
    );
    thread_call(
        &mut runtime,
        json!({"send": {"text": "watch EP03 tonight", "intent": "work"}}),
    )
    .unwrap();
    let work = sent(&received);
    opened(&mut runtime, work.adapter);
    runtime.test_seat_report(SeatReport::TurnEnded {
        tag: work.tag,
        outcome: super::seat::TurnOutcome::Done,
    });
    let changes = runtime.desk_with_changes(ROOM, "hi".into(), true);
    assert!(changes.contains(&format!("#{} ", work.thread)), "{changes}");
    assert!(!changes.contains("#1 "), "{changes}");

    let before = runtime.desk.threads.lines().count();
    for _ in 0..crate::desk::thread_store::MAX_THREADS {
        let line = crate::desk::thread_store::ThreadLine::new(0, None, "other work", &[]);
        let mut body = crate::desk::thread_store::ThreadBody::centre(&line);
        body.head.text.clone_from(&line.text);
        let number = runtime.desk.threads.insert(line, body);
        runtime.desk.threads.save_body(number);
    }
    runtime.desk_threads_sweep();
    assert!(
        runtime.desk.threads.lines().count() < before + crate::desk::thread_store::MAX_THREADS,
        "the sweep let older threads go"
    );
    assert!(
        runtime.desk.threads.line(1).is_some(),
        "the automation's thread stays"
    );
}

/// Round-3, scenarios 정한 것 28 and 41: a thread a live automation wakes
/// rests between its runs, so the 스레드 tab's 끝남 leaves it out, with its
/// count, while `자동화가` lists it; once the automation ends it is over.
#[test]
fn a_resting_automation_thread_is_not_over_until_its_automation_ends() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, received) = core(root.path());
    let (id, due) = add_bot(&mut runtime, json!({"id": "hide"}));
    assert!(runtime.tick_automations(due));
    settle(&mut runtime, due);
    answer(
        &mut runtime,
        &received,
        Some(crate::automations::Outcome::Nothing),
        due + 2_000,
    );
    runtime.tick_desk_results(u64::MAX);
    runtime.snapshot_delta_payload(0);
    let list = listed;
    let going = json!({"bot": "hide", "place": "all", "ongoing": true});
    assert_eq!(list(&mut runtime, going), (vec![], json!(0)), "it rests");
    let over = json!({"bot": "hide", "place": "all", "ongoing": false});
    assert_eq!(list(&mut runtime, over.clone()), (vec![], json!(0)));
    assert_eq!(
        list(
            &mut runtime,
            json!({"bot": "hide", "place": "all", "ongoing": false, "opened": {"kind": "automation"}})
        ),
        (vec![1], json!(1))
    );
    automations(
        &mut runtime,
        json!({"call": "edit", "id": id, "until": {"done": "the issues are sorted"}}),
    )
    .unwrap();
    automations(&mut runtime, json!({"call": "run", "id": id})).unwrap();
    settle(&mut runtime, due);
    let send = sent(&received);
    let grant = opened(&mut runtime, send.adapter);
    runtime
        .automation_call_by(
            crate::automations::Call::Report {
                outcome: crate::automations::Outcome::Done,
                note: None,
            },
            Some(&crate::workspace_control::desk_caller_id(grant)),
        )
        .0
        .unwrap();
    runtime.test_seat_report(SeatReport::TurnEnded {
        tag: send.tag,
        outcome: super::seat::TurnOutcome::Done,
    });
    runtime.snapshot_delta_payload(0);
    runtime.desk.threads.test_saved();
    runtime.tick_automations(due + 10_000);
    runtime.tick_desk_results(u64::MAX);
    runtime.snapshot_delta_payload(0);
    assert_eq!(show(&mut runtime, &id)["done"], true);
    assert_eq!(list(&mut runtime, over), (vec![1], json!(1)));
}

/// Round-3 카드: a bot puts a draft on the reply it writes, 언제 left
/// blank, and nothing is made; one press registers it with the blank
/// filled, its thread starting from that reply, and the same card pressed
/// again answers the same automation.
#[test]
fn a_draft_on_a_reply_is_registered_once_and_its_thread_starts_there() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, received) = core(root.path());
    let draft = |extra: Value| -> crate::automations::Draft {
        let mut base = json!({
            "name": "인프런 질문 확인", "task": TASK, "bot": {"id": "hide"},
            "method": {"line": "질문 게시판의 미답변을 봐요", "steps": ["로그인 화면이면 못 봄"]},
            "notify": "collect", "until": {"done": "미답변이 0개"},
        });
        base.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        serde_json::from_value(base).unwrap()
    };
    assert_eq!(
        runtime
            .automation_call_by(
                crate::automations::Call::Add(draft(json!({"draft": true}))),
                None
            )
            .0,
        Err("automation_draft_no_turn".to_owned())
    );
    thread_call(
        &mut runtime,
        json!({"send": {"text": "인프런 질문 매일 알려줘", "source": "conversation"}}),
    )
    .unwrap();
    let send = sent(&received);
    let seat = runtime
        .desk
        .seats
        .of(ROOM)
        .expect("the conversation's seat");
    let grant = opened_in(&mut runtime, seat, send.adapter);
    let caller = crate::workspace_control::desk_caller_id(grant);
    let put = runtime
        .automation_call_by(
            crate::automations::Call::Add(draft(json!({"draft": true}))),
            Some(&caller),
        )
        .0
        .expect("the draft is put on the reply");
    let card = &put["draft"];
    assert_eq!((&card["thread"], &card["index"]), (&json!(ROOM), &json!(0)));
    assert!(
        runtime.automation_book().is_empty(),
        "a draft makes nothing"
    );
    runtime.desk_report(super::Report::Seat(
        seat,
        SeatReport::TurnEnded {
            tag: send.tag,
            outcome: super::seat::TurnOutcome::Done,
        },
    ));
    let item = card["item"].as_u64().unwrap();
    let drafted = runtime
        .desk
        .threads
        .body(ROOM)
        .and_then(|body| {
            body.conversation
                .items
                .iter()
                .find_map(|placed| match placed {
                    crate::model::DeskItem::Reply {
                        id,
                        automation_drafts,
                        ..
                    } if *id == item => automation_drafts.first().cloned(),
                    _ => None,
                })
        })
        .expect("the reply carries the draft");
    assert_eq!(drafted.schedule, None, "언제 is the blank");
    assert_eq!(drafted.bot.id, "hide");

    let register = |runtime: &mut Runtime| {
        automations(
            runtime,
            json!({
                "call": "add", "name": drafted.name, "task": drafted.task, "bot": {"id": "hide"},
                "schedule": {"kind": "daily", "time": later()}, "method": drafted.method,
                "run_now": true, "card": {"thread": ROOM, "item": item, "draft": 0},
            }),
        )
        .expect("registered")["id"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    // The phone sends only what the operator picked; the rest is the card's.
    // Picked back to the defaults, its notify and end are the operator's.
    let picked = automations(
        &mut runtime,
        json!({
            "call": "add", "schedule": {"kind": "daily", "time": later()},
            "card": {"thread": ROOM, "item": item, "draft": 0},
            "notify": "found", "until": null,
        }),
    )
    .expect("registered from the phone");
    let id = picked["id"].as_str().unwrap().to_owned();
    let made = show(&mut runtime, &id);
    assert!(
        made.get("until").is_none() && made.get("notify").is_none_or(|n| n == "found"),
        "{made}"
    );
    assert_eq!(
        (&made["name"], &made["task"], &made["method"]["line"]),
        (
            &json!("인프런 질문 확인"),
            &json!(TASK),
            &json!("질문 게시판의 미답변을 봐요")
        ),
        "{made}"
    );
    assert_eq!(
        register(&mut runtime),
        id,
        "the same card answers the same one"
    );
    assert_eq!(runtime.automation_book().len(), 1);
    let shown = show(&mut runtime, &id);
    assert_eq!(
        shown["origin"],
        json!({"thread": ROOM, "item": item, "draft": 0}),
        "{shown}"
    );
    automations(&mut runtime, json!({"call": "run", "id": id})).unwrap();
    settle(&mut runtime, super::super::unix_milliseconds());
    let thread = show(&mut runtime, &id)["thread"]["number"]
        .as_u64()
        .unwrap();
    let origin = runtime.desk.threads.line(thread).unwrap().origin.unwrap();
    assert_eq!((origin.conversation, origin.item), (ROOM, item));
}

/// Round-3 불러 주기: a calling automation's run ends with Hide's own
/// question in its thread, which the section names whole; `30분 뒤에 다시`
/// is Hide's to act on, waking no agent, and calls once more 30 minutes on.
/// The run goes on until `했어`, so a time of its own meanwhile is skipped
/// (review S4).
#[test]
fn a_call_stands_in_its_thread_and_again_later_wakes_no_agent() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, received) = core(root.path());
    let statistics = statistics_of(&mut runtime);
    let added = automations(
        &mut runtime,
        json!({
            "call": "add", "name": "Papers", "task": TASK, "bot": {"id": "hide"},
            "schedule": {"kind": "daily", "time": later()}, "notify": "call",
        }),
    )
    .unwrap();
    let id = added["id"].as_str().unwrap().to_owned();
    automations(&mut runtime, json!({"call": "run", "id": id})).unwrap();
    let now = super::super::unix_milliseconds();
    settle(&mut runtime, now);
    answer(&mut runtime, &received, None, now + 2_000);
    assert!(
        !runtime.desk.threads.line(1).unwrap().reporting,
        "a call is its own notice"
    );
    runtime.snapshot_delta_payload(0);
    let shown = show(&mut runtime, &id);
    let ask = &shown["thread"]["ask"];
    assert_eq!(ask["call"], true, "{shown}");
    assert_eq!(ask["choices"], json!(["Done", "Again in 30 minutes"]));
    thread_call(
        &mut runtime,
        json!({"send": {"thread": 1, "text": "Again in 30 minutes", "ask": ask["item"], "way": "choice",
            "from_conversation": true}}),
    )
    .unwrap();
    assert!(
        received.try_iter().all(|order| !matches!(
            order,
            super::worker::Order::Seat(_, super::seat::SeatOrder::Send(_))
        )),
        "no agent wakes"
    );
    assert!(
        !runtime.desk.threads.line(1).unwrap().reporting,
        "answered over the main box, its own setting still keeps it quiet there"
    );
    let again = show(&mut runtime, &id)["again_at_unix_ms"]
        .as_u64()
        .unwrap();
    assert!(again >= now + 29 * MINUTE_MS, "{again}");
    assert!(show(&mut runtime, &id)["thread"].get("ask").is_none());
    assert_eq!(records(&mut runtime, &id)[0]["state"], "running");

    runtime.tick_automations(again + 1_000);
    runtime.tick_automations(again + 2_000);
    runtime.snapshot_delta_payload(0);
    let ask = show(&mut runtime, &id)["thread"]["ask"].clone();
    assert_eq!(ask["call"], true, "the call stands again");
    assert!(
        received.try_iter().all(|order| !matches!(
            order,
            super::worker::Order::Seat(_, super::seat::SeatOrder::Send(_))
        )),
        "calling again wakes no agent"
    );
    assert!(
        counted(&statistics)
            .iter()
            .all(|(name, _)| *name == "hide_automation_created"),
        "a run whose call stands has no result yet"
    );
    let due = added["next_run_at_unix_ms"].as_u64().unwrap();
    assert!(runtime.tick_automations(due));
    assert_eq!(
        records(&mut runtime, &id)[0]["reason"]["kind"],
        "previous_running"
    );
    thread_call(
        &mut runtime,
        json!({"send": {"thread": 1, "text": "Done", "ask": ask["item"], "way": "choice"}}),
    )
    .unwrap();
    runtime.snapshot_delta_payload(0);
    let shown = show(&mut runtime, &id);
    let run = shown["records"]
        .as_array()
        .unwrap()
        .iter()
        .find(|record| record["kind"] == "run")
        .cloned()
        .unwrap();
    assert_eq!(run["state"], "succeeded", "{shown}");
    assert!(shown["thread"].get("ask").is_none(), "{shown}");
    runtime.tick_automations(due + 2_000);
    assert_eq!(
        counted(&statistics),
        [
            ended("succeeded", "manual"),
            result("unreported", "manual", "time", "call")
        ]
    );
}

/// Round-3 불러 주기 in a Korean interface (scenario S7): the call's two
/// answers read `했어` and `30분 뒤에 다시`, and `했어` ends the run as
/// Hide's own answer.
#[test]
fn a_call_words_its_answers_in_the_interface_language() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, received) = core(root.path());
    runtime.set_system_language(Some(crate::model::InterfaceLanguage::Korean));
    let added = automations(
        &mut runtime,
        json!({
            "call": "add", "name": "Papers", "task": TASK, "bot": {"id": "hide"},
            "schedule": {"kind": "daily", "time": later()}, "notify": "call",
        }),
    )
    .unwrap();
    let id = added["id"].as_str().unwrap().to_owned();
    automations(&mut runtime, json!({"call": "run", "id": id})).unwrap();
    let now = super::super::unix_milliseconds();
    settle(&mut runtime, now);
    answer(&mut runtime, &received, None, now + 2_000);
    runtime.snapshot_delta_payload(0);
    let ask = show(&mut runtime, &id)["thread"]["ask"].clone();
    assert_eq!(ask["choices"], json!(["했어", "30분 뒤에 다시"]), "{ask}");
    thread_call(
        &mut runtime,
        json!({"send": {"thread": 1, "text": "했어", "ask": ask["item"], "way": "choice"}}),
    )
    .unwrap();
    assert!(
        received.try_iter().all(|order| !matches!(
            order,
            super::worker::Order::Seat(_, super::seat::SeatOrder::Send(_))
        )),
        "no agent wakes"
    );
    let shown = show(&mut runtime, &id);
    assert!(shown["thread"].get("ask").is_none(), "{shown}");
    assert_eq!(
        records(&mut runtime, &id)[0]["state"],
        "succeeded",
        "{shown}"
    );
}

/// Review S4, rounds 2 and 3: folding a call (×) ends its run as `했어`
/// would, and no call stands or rings again over the folded one; the next
/// run's call is its own and rings.
#[test]
fn a_folded_call_ends_its_run_and_rings_no_more() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, received) = core(root.path());
    let statistics = statistics_of(&mut runtime);
    let added = automations(
        &mut runtime,
        json!({
            "call": "add", "name": "Papers", "task": TASK, "bot": {"id": "hide"},
            "schedule": {"kind": "daily", "time": later()}, "notify": "call",
        }),
    )
    .unwrap();
    let id = added["id"].as_str().unwrap().to_owned();
    automations(&mut runtime, json!({"call": "run", "id": id})).unwrap();
    let now = super::super::unix_milliseconds();
    settle(&mut runtime, now);
    answer(&mut runtime, &received, None, now + 2_000);
    runtime.compose_desk_threads();
    let asked = runtime
        .snapshot
        .desk_threads
        .as_deref()
        .and_then(|section| section.asks.iter().find(|ask| ask.thread == 1))
        .map(|ask| ask.id.clone())
        .expect("the call stands in 내 차례");
    let over = &runtime.snapshot.desk_threads.as_deref().unwrap().bots[0].checks;
    let [call] = over.as_slice() else {
        panic!("{over:?}");
    };
    assert_eq!((call.id.as_str(), call.automation), (asked.as_str(), true));
    // Its two answers are Hide's own, so words of the operator's are none.
    assert!(
        matches!(&call.what, crate::model::DeskCheckKind::Question { choices, writes: false, .. } if choices.len() == 2),
        "{call:?}"
    );
    assert!(event(
        &mut runtime,
        "desk_ask_fold",
        json!({"ids": [asked], "status": "dismissed"}),
    ));
    runtime.snapshot_delta_payload(0);
    runtime.tick_automations(now + 10_000);
    runtime.tick_automations(now + 20_000);
    runtime.compose_desk_threads();
    let section = runtime.snapshot.desk_threads.clone().unwrap();
    assert!(
        section.asks.iter().all(|ask| ask.thread != 1),
        "no call rings again: {:?}",
        section.asks
    );
    let run = &records(&mut runtime, &id)[0];
    assert_eq!(run["state"], "succeeded", "{run}");
    assert_eq!(
        counted(&statistics)[1..],
        [
            ended("succeeded", "manual"),
            result("unreported", "manual", "time", "call")
        ],
        "the folded call's run is counted once, whatever the clock reads after"
    );

    automations(&mut runtime, json!({"call": "run", "id": id})).unwrap();
    settle(&mut runtime, now + 30_000);
    answer(&mut runtime, &received, None, now + 40_000);
    runtime.compose_desk_threads();
    let section = runtime.snapshot.desk_threads.clone().unwrap();
    assert!(
        section.asks.iter().any(|ask| ask.thread == 1),
        "the next run's call rings: {:?}",
        section.asks
    );
}

/// What waits over the default bot's main box, by its id and whether it is
/// Hide's own call with its two answers.
pub(super) fn over_the_box(runtime: &mut Runtime) -> Vec<(String, bool)> {
    use crate::model::DeskCheckKind;
    runtime.compose_desk_threads();
    let section = runtime.snapshot.desk_threads.as_deref().unwrap();
    let calls = |what: &DeskCheckKind| matches!(what, DeskCheckKind::Question { choices, writes: false, .. } if choices.len() == 2);
    let checks = section.bots[0].checks.iter();
    checks
        .map(|check| (check.id.clone(), calls(&check.what)))
        .collect()
}

/// mission-181: an automation's call stands over the main box until it is
/// answered, though another run of the same thread goes meanwhile, and its
/// button there still calls again 30 minutes on.
#[test]
fn a_call_stands_over_the_main_box_while_another_run_of_its_thread_goes() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, received) = core(root.path());
    runtime.desk.stored.settings.threads_cap = Some(2);
    thread_call(
        &mut runtime,
        json!({"send": {"text": "watch the two pull requests", "intent": "work"}}),
    )
    .unwrap();
    let first = sent(&received);
    let seat = runtime.desk.seats.of(1).unwrap();
    let grant = opened_in(&mut runtime, seat, first.adapter);
    let caller = crate::workspace_control::desk_caller_id(grant);
    let [calls, quiet] = [("Stretch", "call"), ("Merges", "found")].map(|(name, notify)| {
        let draft = serde_json::from_value(json!({
            "name": name, "task": TASK, "bot": {"id": "hide"}, "notify": notify,
            "schedule": {"kind": "daily", "time": later()},
        }));
        let made = runtime
            .automation_call_by(crate::automations::Call::Add(draft.unwrap()), Some(&caller))
            .0
            .expect("made");
        made["id"].as_str().unwrap().to_owned()
    });
    for id in [&calls, &quiet] {
        automations(&mut runtime, json!({"call": "run", "id": id})).unwrap();
    }
    let now = super::super::unix_milliseconds();
    answer_to(&mut runtime, (seat, &first), None, now + 1_000);
    let one = sent(&received);
    answer_to(&mut runtime, (seat, &one), None, now + 2_000);
    // The next run's message waited behind it, and goes while the call rings.
    let two = sent(&received);
    assert_eq!((one.thread, two.thread), (1, 1));
    answer_to(&mut runtime, (seat, &two), None, now + 4_000);
    for later in [6_000, 8_000] {
        runtime.snapshot_delta_payload(0);
        runtime.tick_automations(now + later);
    }
    let ask = show(&mut runtime, &calls)["thread"]["ask"].clone();
    assert_eq!(ask["call"], true, "{ask}");
    let id = ask["id"].as_str().unwrap().to_owned();
    assert_eq!(over_the_box(&mut runtime), [(id, true)]);
    thread_call(
        &mut runtime,
        json!({"send": {"thread": 1, "text": ask["choices"][1], "ask": ask["item"], "way": "choice"}}),
    )
    .unwrap();
    assert!(over_the_box(&mut runtime).is_empty());
    assert!(show(&mut runtime, &calls)["again_at_unix_ms"].is_u64());
}

/// mission-181: the same over a start of Hide while the call rings.
#[test]
fn a_call_still_stands_over_the_main_box_after_hide_starts_again() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, received) = core(root.path());
    let added = automations(
        &mut runtime,
        json!({
            "call": "add", "name": "Papers", "task": TASK, "bot": {"id": "hide"},
            "schedule": {"kind": "daily", "time": later()}, "notify": "call",
        }),
    )
    .unwrap();
    let id = added["id"].as_str().unwrap().to_owned();
    automations(&mut runtime, json!({"call": "run", "id": id})).unwrap();
    let now = super::super::unix_milliseconds();
    settle(&mut runtime, now);
    answer(&mut runtime, &received, None, now + 2_000);
    let rang = over_the_box(&mut runtime);
    assert!(matches!(rang.as_slice(), [(_, true)]), "{rang:?}");
    runtime.desk.threads.test_saved();
    let stored = runtime.automation_book().clone();
    drop((runtime, received));

    let (mut runtime, _received) = started(root.path());
    book(
        &mut runtime,
        root.path(),
        crate::automations::Stored {
            automations: stored,
            ..Default::default()
        },
    );
    for later in [10_000, 12_000] {
        runtime.snapshot_delta_payload(0);
        runtime.tick_automations(now + later);
    }
    assert_eq!(over_the_box(&mut runtime), rang);
    let ask = show(&mut runtime, &id)["thread"]["ask"].clone();
    thread_call(
        &mut runtime,
        json!({"send": {"thread": 1, "text": ask["choices"][1], "ask": ask["item"], "way": "choice"}}),
    )
    .unwrap();
    assert!(over_the_box(&mut runtime).is_empty());
    assert!(show(&mut runtime, &id)["again_at_unix_ms"].is_u64());
}

/// Round-3 S20: a bot automation from before one thread per automation
/// keeps its runs' own threads as records, and its next run makes its one
/// thread.
#[test]
fn a_bot_automation_from_before_keeps_its_runs_threads_and_makes_its_one() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, _received) = core(root.path());
    thread_call(
        &mut runtime,
        json!({"send": {"text": "an old run's post", "intent": "old"}}),
    )
    .unwrap();
    let (id, due) = add_bot(&mut runtime, json!({"id": "hide"}));
    let mut old = runtime.automation_book();
    let number = old[0].new_run(crate::automations::Trigger::Scheduled, Some(1), 1);
    let run = old[0].run_mut(number).unwrap();
    run.state = crate::automations::RunState::Succeeded;
    run.ended_at_unix_ms = Some(2);
    run.thread = Some(crate::automations::RunPost {
        number: 1,
        bot: "hide".into(),
        item: None,
    });
    book(
        &mut runtime,
        root.path(),
        crate::automations::Stored {
            automations: old,
            ..Default::default()
        },
    );
    assert!(runtime.tick_automations(due));
    settle(&mut runtime, due);
    let records = records(&mut runtime, &id);
    assert_eq!(
        (
            &records[0]["thread"]["number"],
            &records[1]["thread"]["number"]
        ),
        (&json!(2), &json!(1))
    );
    assert_eq!(show(&mut runtime, &id)["thread"]["number"], 2);
}

/// letter-55999 1: a core that stops after a time's run made its thread and
/// starts again on a book written before it reads the time as missed, and
/// the missed time finds that thread: the same time is one thread.
#[test]
fn a_time_missed_across_a_restart_after_its_post_posts_once() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, _received) = core(root.path());
    let (id, due) = add_bot(&mut runtime, json!({"id": "hide"}));
    let before = runtime.automation_book().clone();
    assert!(runtime.tick_automations(due));
    settle(&mut runtime, due);
    assert!(runtime.desk.threads.line(1).is_some());
    drop(runtime);

    let (mut runtime, _received) = started(root.path());
    book(
        &mut runtime,
        root.path(),
        crate::automations::Stored {
            automations: before,
            ..Default::default()
        },
    );
    assert!(runtime.tick_automations(due + 5 * MINUTE_MS));
    settle(&mut runtime, due + 5 * MINUTE_MS);
    let records = records(&mut runtime, &id);
    let run = records
        .iter()
        .find(|record| record["kind"] == "run")
        .expect("the missed time's run");
    assert_eq!(
        (&run["trigger"], &run["thread"]["number"]),
        (&json!("missed"), &json!(1))
    );
    assert!(
        runtime.desk.threads.line(2).is_none(),
        "one thread for the one time"
    );
}

/// letter-56062 1: a stop that saved the book before its thread's files
/// leaves an open run with no thread; after the restart it posts under its
/// own key, so a room the stop left without the thread gets it once, and a
/// room that has it gets nothing more; either way the run goes on there.
#[test]
fn a_run_saved_before_its_post_reached_the_disk_posts_once_after_a_restart() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, _received) = core(root.path());
    let (id, due) = add_bot(&mut runtime, json!({"id": "hide"}));
    assert!(runtime.tick_automations(due));
    settle(&mut runtime, due);
    // The book as a stop before the thread's files were written leaves it.
    let mut cut = runtime.automation_book();
    cut[0].bot_run.thread = None;
    for record in &mut cut[0].records {
        if let crate::automations::Entry::Run(run) = record {
            run.state = crate::automations::RunState::Starting;
            run.thread = None;
        }
    }
    drop(runtime);

    for (room_left, posts) in [
        (tempfile::tempdir().unwrap(), "a room with no post"),
        (root, "a room with the post"),
    ] {
        let (mut runtime, _received) = started(room_left.path());
        book(
            &mut runtime,
            room_left.path(),
            crate::automations::Stored {
                automations: cut.clone(),
                ..Default::default()
            },
        );
        settle(&mut runtime, due + MINUTE_MS);
        let run = &records(&mut runtime, &id)[0];
        assert_eq!(
            (
                &run["state"],
                &run["thread"]["number"],
                &run["thread"]["bot"]
            ),
            (&json!("running"), &json!(1), &json!("hide")),
            "{posts}: {run}"
        );
        assert!(
            runtime.desk.threads.line(2).is_none(),
            "{posts}: one thread for the one time"
        );
    }
}

/// letter-56062 2: a run keeps the bot its post went to, and a late sign-in
/// refusal of that post stops the automation only while it still writes to
/// that bot with that agent.
#[test]
fn an_old_post_s_sign_in_refusal_leaves_an_automation_moved_to_another_bot() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, received) = core(root.path());
    let (id, due) = add_bot(&mut runtime, json!({"id": "hide"}));
    assert!(runtime.tick_automations(due));
    settle(&mut runtime, due);
    let send = sent(&received);
    thread_call(
        &mut runtime,
        json!({"bot_create": {"name": "Triage", "agent": "claude"}}),
    )
    .unwrap();
    automations(
        &mut runtime,
        json!({"call": "edit", "id": id, "bot": {"id": "b1"}}),
    )
    .unwrap();

    runtime.test_seat_report(SeatReport::OpenFailed {
        adapter: AdapterId::CLAUDE,
        error: OpenError::Login,
        turn: send.tag,
    });
    let shown = show(&mut runtime, &id);
    assert!(shown["paused"].is_null(), "{shown}");
    assert_eq!(
        records(&mut runtime, &id)[0]["thread"],
        json!({"number": 1, "bot": "hide", "state": records(&mut runtime, &id)[0]["thread"]["state"], "item": records(&mut runtime, &id)[0]["thread"]["item"]}),
        "the old run opens the room its post is in"
    );
}

/// letter-55999 3: a post the room cannot take for its full line ends the
/// run failed with that code and no thread, never a skip.
#[test]
fn a_post_the_full_line_refuses_is_a_failed_run_with_no_thread() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, _received) = core(root.path());
    let (id, _) = add_bot(&mut runtime, json!({"id": "hide"}));
    for at in 0.. {
        let post = thread_call(
            &mut runtime,
            json!({"send": {"text": format!("post {at}"), "intent": format!("p{at}")}}),
        );
        if post == Err("desk_posts_full".to_owned()) {
            break;
        }
        assert!(post.is_ok(), "{post:?}");
        assert!(at < 32, "the line fills");
    }
    automations(&mut runtime, json!({"call": "run", "id": id})).unwrap();
    let run = &records(&mut runtime, &id)[0];
    assert_eq!(
        (
            &run["kind"],
            &run["state"],
            &run["reason"],
            run.get("thread")
        ),
        (
            &json!("run"),
            &json!("failed"),
            &json!("desk_posts_full"),
            None
        ),
        "{run}"
    );
}

/// D-17: while Hide Bot is off a time is a skipped line, consecutive ones
/// folded, nothing in Needs You, and run now is refused; turned on again,
/// the next time posts.
#[test]
fn times_while_hide_bot_is_off_are_skipped_and_the_next_after_it_is_on_posts() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, _received) = core(root.path());
    let (id, due) = add_bot(&mut runtime, json!({"id": "hide"}));
    runtime.desk.stored.settings.enabled = false;

    assert!(runtime.tick_automations(due));
    assert!(runtime.tick_automations(due + DAY_MS));
    assert_eq!(
        records(&mut runtime, &id),
        [json!({
            "kind": "skipped", "at_unix_ms": due, "last_unix_ms": due + DAY_MS, "count": 2,
            "reason": {"kind": "bot_off"},
        })]
    );
    assert_eq!(
        automations(&mut runtime, json!({"call": "run", "id": id})),
        Err("automation_bot_off".to_owned())
    );
    runtime.snapshot_delta_payload(0);
    assert!(
        runtime
            .snapshot
            .navigator
            .agent_scope
            .automation_asks
            .is_empty()
    );
    assert!(show(&mut runtime, &id)["paused"].is_null());

    runtime.desk.stored.settings.enabled = true;
    assert!(runtime.tick_automations(due + 2 * DAY_MS));
    assert_eq!(records(&mut runtime, &id)[0]["thread"]["number"], 1);
}

/// A once bot automation, its one time twelve hours from now on a minute.
fn add_once_bot(runtime: &mut Runtime) -> (String, u64) {
    let at = (jiff::Timestamp::now() + jiff::SignedDuration::from_hours(12))
        .to_zoned(jiff::tz::TimeZone::UTC);
    let added = automations(
        runtime,
        json!({
            "call": "add", "name": "Once", "task": TASK, "bot": {"id": "hide"},
            "schedule": {
                "kind": "once",
                "date": at.strftime("%Y-%m-%d").to_string(),
                "time": at.strftime("%H:%M").to_string(),
            },
        }),
    )
    .expect("the automation is made");
    (
        added["id"].as_str().unwrap().to_owned(),
        added["next_run_at_unix_ms"].as_u64().unwrap(),
    )
}

/// D-17, D-23: a once bot automation's one time while Hide Bot is off is
/// kept, with one line saying why it waits however many ticks pass, and
/// posts as a missed time once Hide Bot is on.
#[test]
fn a_once_time_while_hide_bot_is_off_waits_and_posts_once_it_is_on() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, _received) = core(root.path());
    let (id, due) = add_once_bot(&mut runtime);
    runtime.desk.stored.settings.enabled = false;

    assert!(runtime.tick_automations(due));
    runtime.tick_automations(due + MINUTE_MS);
    runtime.tick_automations(due + 2 * MINUTE_MS);
    let held = show(&mut runtime, &id);
    let lines = held["records"].as_array().unwrap();
    assert_eq!(lines.len(), 1, "one line while it waits: {lines:?}");
    assert_eq!(
        (&lines[0]["kind"], &lines[0]["reason"]["kind"]),
        (&json!("skipped"), &json!("bot_off"))
    );
    assert_eq!(held["next_run_at_unix_ms"], due, "its time is kept");
    assert_eq!(held["done"], false);

    runtime.desk.stored.settings.enabled = true;
    assert!(runtime.tick_automations(due + 60 * MINUTE_MS));
    let run = records(&mut runtime, &id)[0].clone();
    assert_eq!(
        (&run["trigger"], &run["thread"]["number"]),
        (&json!("missed"), &json!(1))
    );
}

/// ADR 0031: while Hide Bot's worker starts, a time makes its run, which
/// waits for it; a worker that never starts fails the run once the start
/// deadline passes, and a run that placed no post left nothing in the bot,
/// so it waits for the operator as an agent run does.
#[test]
fn a_run_waits_for_hide_bot_s_worker_and_a_run_with_no_post_is_left_to_open() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, _received) = core(root.path());
    let (id, due) = add_once_bot(&mut runtime);
    let _worker = runtime.desk.worker.take();

    assert!(runtime.tick_automations(due));
    let run = records(&mut runtime, &id)[0].clone();
    assert_eq!(
        (&run["state"], &run["thread"]),
        (&json!("starting"), &Value::Null)
    );
    runtime.tick_automations(due + MINUTE_MS);
    assert_eq!(records(&mut runtime, &id)[0]["state"], "starting");

    assert!(runtime.tick_automations(due + 4 * MINUTE_MS));
    let shown = show(&mut runtime, &id);
    assert_eq!(
        (
            &shown["records"][0]["state"],
            &shown["records"][0]["reason"]
        ),
        (&json!("failed"), &json!("desk_not_started"))
    );
    assert_eq!(shown["unseen"], 1);
    runtime.snapshot_delta_payload(0);
    assert_eq!(
        runtime.snapshot.navigator.agent_scope.automation_looks,
        std::slice::from_ref(&id)
    );
}

/// The core as a launch leaves it: this machine's kit queued and busy, no
/// check answered yet. Returns what the check had found before, to answer it
/// with.
fn launch(runtime: &mut Runtime) -> crate::model::KitSnapshot {
    let node = runtime.node.as_str().to_owned();
    let checked = runtime
        .kit_states
        .remove(&node)
        .expect("the agents were read");
    runtime.queue_local_kit_launch();
    checked
}

/// A time that comes while this machine's agents are first checked writes its
/// post, which waits in the seat line for the check, and stops nothing for
/// a person; an agent the check has switched off still stops it.
#[test]
fn a_time_before_the_agents_are_first_checked_posts_and_waits_for_the_check() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, _received) = core(root.path());
    let (id, due) = add_bot(&mut runtime, json!({"id": "hide"}));
    let mut checked = launch(&mut runtime);

    assert!(runtime.tick_automations(due + 5 * MINUTE_MS));
    let shown = show(&mut runtime, &id);
    assert!(shown["paused"].is_null(), "nothing stops: {shown}");
    let run = &shown["records"][0];
    assert_eq!(
        (&run["trigger"], &run["thread"]["number"]),
        (&json!("missed"), &json!(1))
    );

    settle(&mut runtime, due + 5 * MINUTE_MS);
    for agent in &mut checked.agents {
        agent.enabled = false;
    }
    let node = runtime.node.as_str().to_owned();
    runtime.set_kit_state(&node, checked);
    // Its run waits in the thread; the operator deleting the thread ends it,
    // and the next run, made in a new thread, meets the switched-off agent.
    thread_call(&mut runtime, json!({"delete": {"thread": 1}})).unwrap();
    automations(&mut runtime, json!({"call": "resume", "id": id})).unwrap();
    assert_eq!(
        automations(&mut runtime, json!({"call": "run", "id": id})).expect("the run is made")["paused"],
        "automation_agent_missing"
    );
}

/// B19: on a machine whose agents cannot be checked, because the kit does not
/// run there or its pass refused, there are no agent rows either; the time
/// stops the automation for a person and writes no post that would wait with
/// no end.
#[test]
fn a_time_on_a_machine_whose_kit_cannot_check_agents_stops_for_a_person() {
    type Answer = fn(&mut Runtime);
    let answers: [(&str, Answer); 2] = [
        ("unavailable", |runtime| {
            runtime.set_local_kit_unavailable(
                crate::model::KitUnavailable::Standalone,
                "a daemon outside the app",
            );
        }),
        ("refused", |runtime| {
            let node = runtime.node.as_str().to_owned();
            let refusal = hide_kit::KitRefusal {
                cause: hide_kit::RefusalCause::Busy,
                path: None,
                variable: None,
                stop: None,
                detail: "another Hide holds the lock".to_owned(),
            };
            runtime.ingest_kit_report(&node, &hide_kit::KitReport::refused(refusal));
        }),
    ];
    for (name, answer) in answers {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, _received) = core(root.path());
        let (id, due) = add_bot(&mut runtime, json!({"id": "hide"}));
        launch(&mut runtime);
        answer(&mut runtime);

        assert!(runtime.tick_automations(due));
        let shown = show(&mut runtime, &id);
        assert_eq!(
            shown["paused"]["reason"], "agent_missing",
            "{name}: {shown}"
        );
        assert!(room(&mut runtime).is_empty(), "{name}: no post waits");
    }
}

/// D-14: deleting the bot stops its automations for the operator; resume
/// is refused until another bot is chosen.
#[test]
fn deleting_its_bot_stops_the_automation_until_another_bot_is_chosen() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, _received) = core(root.path());
    let made = thread_call(
        &mut runtime,
        json!({"bot_create": {"name": "Triage", "agent": "claude"}}),
    );
    assert_eq!(made, Ok(json!({"bot": "b1"})));
    let (id, _) = add_bot(&mut runtime, json!({"id": "Triage"}));
    assert_eq!(
        show(&mut runtime, &id)["bot"]["id"],
        "b1",
        "a name is kept as the bot's id"
    );

    thread_call(&mut runtime, json!({"bot_delete": {"id": "b1"}})).unwrap();
    assert_eq!(show(&mut runtime, &id)["paused"]["reason"], "bot_deleted");
    runtime.snapshot_delta_payload(0);
    assert_eq!(
        runtime.snapshot.navigator.agent_scope.automation_asks,
        std::slice::from_ref(&id)
    );
    assert_eq!(
        automations(&mut runtime, json!({"call": "resume", "id": id})),
        Err("automation_bot_unknown".to_owned())
    );
    automations(
        &mut runtime,
        json!({"call": "edit", "id": id, "bot": {"id": "hide"}}),
    )
    .unwrap();
    automations(&mut runtime, json!({"call": "resume", "id": id})).unwrap();
    assert!(show(&mut runtime, &id)["paused"].is_null());
}

/// B15, D-30: an account at its usage limit skips no bot time, and a post
/// its agent refused for the sign-in stops the automation for the operator.
#[test]
fn a_usage_limit_skips_nothing_and_a_sign_in_refused_stops_it() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, received) = core(root.path());
    let (id, due) = add_bot(&mut runtime, json!({"id": "hide"}));
    runtime.ingest_usage(vec![crate::usage::model::AgentUsage {
        agent: "claude".into(),
        limits: crate::usage::model::Cell::Unavailable {
            cause: crate::usage::model::Cause::SignedOut,
            last_checked_at_ms: None,
        },
        consumption: crate::usage::model::Cell::Unsupported,
        profiles: Vec::new(),
    }]);

    assert!(runtime.tick_automations(due));
    settle(&mut runtime, due);
    assert_eq!(records(&mut runtime, &id)[0]["thread"]["number"], 1);
    let send = sent(&received);
    runtime.test_seat_report(SeatReport::OpenFailed {
        adapter: AdapterId::CLAUDE,
        error: OpenError::Login,
        turn: send.tag,
    });
    // The run reads its thread's refusal when the clock follows it, the
    // one place that does, after the lists took the thread's new state.
    runtime.snapshot_delta_payload(0);
    runtime.tick_automations(due + 10_000);
    let line = runtime
        .desk
        .threads
        .line(1)
        .map(|line| (line.stopped, line.agent, line.profile.clone()));
    assert_eq!(
        show(&mut runtime, &id)["paused"]["reason"],
        "login_expired",
        "{line:?} {:?}",
        records(&mut runtime, &id)
    );
    let run = &records(&mut runtime, &id)[0];
    assert_eq!(
        (&run["state"], &run["reason"]),
        (&json!("failed"), &json!("automation_login_expired")),
        "{run}"
    );
}

#[test]
fn the_automation_card_names_the_profile_that_supplies_its_model() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, _received) = core(root.path());
    add_bot(
        &mut runtime,
        json!({
            "id": "hide", "agent": {"agent": "claude", "profile": "work", "model": "team"}
        }),
    );
    runtime.snapshot_delta_payload(0);
    let agent = &runtime.snapshot.automations.as_ref().unwrap().items[0].agent;
    assert_eq!(agent.profile.as_deref(), Some("work"));
    assert_eq!(agent.model.as_deref(), Some("team"));
}

/// An agent, a folder or a worktree beside a bot names a second runner,
/// refused, and so is a project this machine does not have; a bot
/// automation's agent fields cannot change on their own (B3, B4).
#[test]
fn a_bot_automation_takes_no_agent_or_folder_of_its_own() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, _received) = core(root.path());
    let refused = automations(
        &mut runtime,
        json!({
            "call": "add", "name": "Both", "task": TASK, "schedule": {"kind": "daily", "time": later()},
            "bot": {"id": "hide"}, "agent": {"kind": "claude"},
        }),
    );
    assert_eq!(refused, Err("automation_runs_bot".to_owned()));
    let unknown_project = automations(
        &mut runtime,
        json!({
            "call": "add", "name": "Elsewhere", "task": TASK, "schedule": {"kind": "daily", "time": later()},
            "bot": {"id": "hide", "project": "/no/such/project"},
        }),
    );
    assert_eq!(
        unknown_project,
        Err("automation_project_unknown".to_owned())
    );
    let (id, _) = add_bot(&mut runtime, json!({"id": "hide"}));
    assert_eq!(
        automations(
            &mut runtime,
            json!({"call": "edit", "id": id, "agent": {"kind": "codex"}})
        ),
        Err("automation_runs_bot".to_owned())
    );
}

/// mission-164: a bot automation's posts take any agent Hide Bot talks to,
/// one a definition file adds among them (`hide automation add --bot
/// <bot> --kind <id>`, and the form), and no kind it does not: which those
/// are is the core's to say, since the command line knows only a kind's
/// shape.
#[test]
fn a_bot_automation_takes_an_agent_a_definition_file_adds_and_no_kind_hide_bot_does_not_talk_to() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, _received) = core(root.path());
    let pick =
        |kind: &str| json!({"id": "hide", "agent": {"agent": kind, "model": null, "effort": null}});
    // The built-in `hermes.toml` names `[acp]`.
    let (id, _) = add_bot(&mut runtime, pick("hermes"));
    assert_eq!(show(&mut runtime, &id)["bot"]["agent"]["agent"], "hermes");
    let unknown = automations(
        &mut runtime,
        json!({
            "call": "add", "name": "Elsewhere", "task": TASK, "schedule": {"kind": "daily", "time": later()},
            "bot": pick("no-such-agent"),
        }),
    );
    assert_eq!(unknown, Err("automation_agent_unknown".to_owned()));
    assert_eq!(
        automations(
            &mut runtime,
            json!({"call": "edit", "id": id, "bot": pick("goose")})
        ),
        Err("automation_agent_unknown".to_owned())
    );
    assert_eq!(show(&mut runtime, &id)["bot"]["agent"]["agent"], "hermes");
}

/// B7: a bot automation's project is kept by its id and shown as its
/// folder, as `hide automation show` prints an agent automation's folder,
/// whether `--repo` named the folder or the form named the id; once no
/// project has the id, the id it keeps is what is shown.
#[test]
fn a_bot_automation_s_project_is_shown_as_its_folder() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, _received) = core(root.path());
    runtime.snapshot.navigator.workspaces = vec![crate::runtime::tests::workspace(
        "w-shop",
        "shop",
        "/srv/shop",
        Vec::new(),
    )];
    let (by_folder, _) = add_bot(&mut runtime, json!({"id": "hide", "project": "/srv/shop"}));
    assert_eq!(
        show(&mut runtime, &by_folder)["bot"]["project"],
        "/srv/shop"
    );
    let kept = runtime
        .automation_book()
        .iter()
        .find(|automation| automation.id == by_folder)
        .and_then(|automation| automation.bot().cloned())
        .and_then(|bot| bot.project);
    assert_eq!(kept.as_deref(), Some("w-shop"));
    let by_id = automations(
        &mut runtime,
        json!({
            "call": "add", "name": "By id", "task": TASK, "schedule": {"kind": "daily", "time": later()},
            "bot": {"id": "hide", "project": "w-shop"},
        }),
    )
    .expect("the automation is made");
    let by_id = by_id["id"].as_str().unwrap().to_owned();
    assert_eq!(show(&mut runtime, &by_id)["bot"]["project"], "/srv/shop");
    runtime.snapshot.navigator.workspaces.clear();
    assert_eq!(show(&mut runtime, &by_folder)["bot"]["project"], "w-shop");
}

/// D-25, D-27: a bot automation is counted with its runner, what wakes it
/// and how it notifies, and nothing of its name, task or note; its post is
/// counted as a thread an automation opened, with no surface.
#[test]
fn a_bot_automation_and_its_post_are_counted_with_their_runner_and_opener() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, received) = core(root.path());
    let statistics = statistics_of(&mut runtime);
    for (name, notify) in [
        ("Finds", "found"),
        ("Collects", "collect"),
        ("Calls", "call"),
    ] {
        automations(
            &mut runtime,
            json!({
                "call": "add", "name": name, "task": TASK, "bot": {"id": "hide"},
                "schedule": {"kind": "daily", "time": later()}, "notify": notify,
            }),
        )
        .unwrap();
        assert_eq!(
            counted(&statistics),
            [(
                "hide_automation_created",
                vec![
                    ("start", "own"),
                    ("schedule", "repeat"),
                    ("runner", "bot"),
                    ("wake", "time"),
                    ("notify", notify),
                ]
            )]
        );
    }
    let (id, _) = add_bot(&mut runtime, json!({"id": "hide"}));
    automations(&mut runtime, json!({"call": "run", "id": id})).unwrap();
    let now = super::super::unix_milliseconds();
    settle(&mut runtime, now);
    answer(&mut runtime, &received, None, now + 2_000);
    drop(runtime);
    // The thread is counted once its file is on disk.
    let thread = Event::DeskThreadStarted {
        bot: DeskBotKind::Hide,
        opener: ThreadOpener::Automation,
        surface: None,
    };
    wait_for("the thread's count", || statistics.take().contains(&thread));
}

/// Each run its agent concluded sends one result beside its end: what it
/// reported last, or that it ended without reporting, which the automation
/// itself still counts as found. The result reads the automation as it
/// stands then, and a restart sends nothing again.
#[test]
fn a_concluded_run_sends_the_result_it_reported_last_once() {
    use crate::automations::Outcome::{Done, Found, Nothing, Unchecked};
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, received) = core(root.path());
    let (id, _) = add_bot(&mut runtime, json!({"id": "hide"}));
    let now = super::super::unix_milliseconds();
    automations(
        &mut runtime,
        json!({"call": "edit", "id": id, "until": {"done": "the issues are sorted"}, "notify": "collect"}),
    )
    .unwrap();
    let statistics = statistics_of(&mut runtime);
    let mut at = now;
    for (reports, sent_as) in [
        (&[Found][..], "found"),
        (&[Unchecked], "unchecked"),
        (&[Nothing], "nothing"),
        (&[Found, Unchecked, Nothing], "nothing"),
        (&[], "unreported"),
        (&[Nothing, Done], "done"),
    ] {
        automations(&mut runtime, json!({"call": "run", "id": id})).unwrap();
        settle(&mut runtime, at);
        let send = sent(&received);
        reports_to(&mut runtime, (0, &send), reports, at + 10_000);
        runtime.tick_automations(at + 12_000);
        assert_eq!(
            counted(&statistics),
            [
                ended("succeeded", "manual"),
                result(sent_as, "manual", "time", "collect")
            ],
            "{reports:?}"
        );
        at += 20_000;
    }
    let kept = runtime.automation_book();
    drop(runtime);
    let (mut runtime, _received) = started(root.path());
    book(
        &mut runtime,
        root.path(),
        crate::automations::Stored {
            automations: kept,
            ..Default::default()
        },
    );
    let statistics = statistics_of(&mut runtime);
    runtime.tick_automations(at);
    runtime.tick_automations(at + 2_000);
    assert_eq!(counted(&statistics), []);
}

/// A run nobody concluded has an end and no result, whatever it reported
/// before: one the operator stopped, and one whose thread they deleted.
#[test]
fn a_run_that_was_never_concluded_sends_no_result() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, received) = core(root.path());
    let (id, _) = add_bot(&mut runtime, json!({"id": "hide"}));
    let now = super::super::unix_milliseconds();
    let statistics = statistics_of(&mut runtime);
    automations(&mut runtime, json!({"call": "run", "id": id})).unwrap();
    settle(&mut runtime, now);
    let send = sent(&received);
    let grant = opened(&mut runtime, send.adapter);
    let caller = crate::workspace_control::desk_caller_id(grant);
    runtime
        .automation_call_by(
            crate::automations::Call::Report {
                outcome: crate::automations::Outcome::Found,
                note: None,
            },
            Some(&caller),
        )
        .0
        .unwrap();
    automations(
        &mut runtime,
        json!({"call": "run_stop", "id": id, "run": 1}),
    )
    .unwrap();
    runtime.tick_automations(now + 10_000);
    assert_eq!(counted(&statistics), [ended("stopped", "manual")]);

    let (other, _) = add_named(&mut runtime, "Papers", &later());
    counted(&statistics);
    automations(&mut runtime, json!({"call": "run", "id": other})).unwrap();
    settle(&mut runtime, now + 20_000);
    let thread = show(&mut runtime, &other)["thread"]["number"]
        .as_u64()
        .unwrap();
    runtime.automations_thread_deleted(thread);
    runtime.tick_automations(now + 30_000);
    assert_eq!(counted(&statistics), [ended("stopped", "manual")]);
}

/// With the statistics turned off a make, an end and a result send nothing,
/// then or once they are on again.
#[test]
fn a_bot_automation_sends_nothing_while_statistics_are_off() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, received) = core(root.path());
    let statistics = statistics_of(&mut runtime);
    share_statistics(&mut runtime, false);
    let (id, _) = add_bot(&mut runtime, json!({"id": "hide"}));
    let now = super::super::unix_milliseconds();
    let found = Some(crate::automations::Outcome::Found);
    automations(&mut runtime, json!({"call": "run", "id": id})).unwrap();
    settle(&mut runtime, now);
    answer(&mut runtime, &received, found, now + 10_000);
    assert_eq!(records(&mut runtime, &id)[0]["state"], "succeeded");
    share_statistics(&mut runtime, true);
    assert_eq!(counted(&statistics), []);

    automations(&mut runtime, json!({"call": "run", "id": id})).unwrap();
    settle(&mut runtime, now + 20_000);
    answer(&mut runtime, &received, found, now + 30_000);
    assert_eq!(
        counted(&statistics),
        [
            ended("succeeded", "manual"),
            result("found", "manual", "time", "found")
        ]
    );
}
