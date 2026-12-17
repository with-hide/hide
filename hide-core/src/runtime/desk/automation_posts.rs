//! PRD bot-automation through the runtime: a bot automation's times write
//! posts in its bot's room (B8-B19, D-13, D-14, D-17, D-28, D-30), on the
//! Desk test core whose worker is a channel the test reads.

use std::path::Path;
use std::sync::Arc;

use serde_json::{Value, json};

use super::tests::{opened, sent};
use super::thread_call::tests::{call as thread_call, rows, started};
use super::{OpenError, SeatReport};
use crate::desk::AdapterId;
use crate::product_analytics::{
    AutomationOutcome, AutomationRunner, AutomationSchedule, AutomationStart, AutomationTrigger,
    DeskBotKind, Event, ThreadOpener,
};
use crate::runtime::Runtime;
use crate::runtime::tests::{RecordedStatistics, wait_for};

const MINUTE_MS: u64 = 60_000;
const DAY_MS: u64 = 24 * 60 * MINUTE_MS;

const TASK: &str = "Sort the new issues by priority";

/// The Desk test core with an empty automations book, read in UTC.
fn core(root: &Path) -> (Runtime, std::sync::mpsc::Receiver<super::worker::Order>) {
    let (mut runtime, received) = started(root);
    book(&mut runtime, root, crate::automations::Stored::default());
    (runtime, received)
}

/// Installs `stored` as the book, kept in a file of its own.
fn book(runtime: &mut Runtime, root: &Path, stored: crate::automations::Stored) {
    runtime.live = Some(crate::engine::fake::FakeEngine::absent().live());
    let file = root.join(format!("automations-{}.json", stored.automations.len()));
    let (store, _, _) = crate::runtime::automations::restore(file);
    runtime.install_automations_store(store, stored, jiff::tz::TimeZone::UTC);
    runtime.hold_automation_zone();
}

fn automations(runtime: &mut Runtime, call: Value) -> Result<Value, String> {
    runtime
        .automation_call(serde_json::from_value(call).expect("a call"))
        .0
}

/// The time twelve hours from now, so no time comes unless a tick is handed it.
fn later() -> String {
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

fn show(runtime: &mut Runtime, id: &str) -> Value {
    automations(runtime, json!({"call": "show", "id": id})).expect("shown")
}

fn records(runtime: &mut Runtime, id: &str) -> Vec<Value> {
    show(runtime, id)["records"].as_array().unwrap().clone()
}

/// Ticks past the drive interval until every run's post is on disk and the
/// run ended (`settle_bot_run`), as the clock does each second.
fn settle(runtime: &mut Runtime, from: u64) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    let mut at = from;
    while runtime
        .automation_book()
        .iter()
        .any(|automation| automation.active_run().is_some())
    {
        assert!(
            std::time::Instant::now() < deadline,
            "the posts never reached the disk"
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

/// B8, B9, B13, D-16, D-19, D-28: a time writes one post in the bot's room,
/// whose words are the task and whose author is the automation with its
/// name and day; the agent is handed the task with the automation's lines
/// after it, the second run naming the first's thread; the run ends at
/// post time, keeps the thread's number and reads its mark from the
/// thread's state, and no run waits in Needs You.
#[test]
fn each_time_writes_one_post_in_the_bot_s_room_and_the_run_ends_with_its_thread() {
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
        (&json!("succeeded"), &json!("scheduled"), &json!(1)),
        "{first}"
    );
    assert!(
        !first["thread"]["state"].is_null(),
        "the thread's state now: {first}"
    );
    let rows = room(&mut runtime);
    assert_eq!(rows.len(), 1);
    let day = crate::automations::local_day(due, &jiff::tz::TimeZone::UTC);
    assert_eq!(
        rows[0]["opener"],
        json!({"kind": "automation", "id": id, "name": "Issues", "day": day})
    );
    assert_eq!(rows[0]["title"], json!(format!("Issues · {day}")));
    let send = sent(&received);
    assert!(send.text.starts_with(TASK), "the task first: {}", send.text);
    assert!(
        send.text.len() > TASK.len(),
        "the automation's lines after it"
    );
    let posted = runtime
        .desk
        .threads
        .body(1)
        .map(|body| body.head.text.clone());
    assert_eq!(
        posted.as_deref(),
        Some(TASK),
        "the post's words are the task alone"
    );

    // Run now writes a second post, which names the first's thread.
    opened(&mut runtime, AdapterId::CLAUDE);
    let ran = automations(&mut runtime, json!({"call": "run", "id": id})).unwrap();
    assert_eq!(ran["run"], 2);
    settle(&mut runtime, due);
    assert_eq!(records(&mut runtime, &id)[0]["thread"]["number"], 2);
    assert_eq!(room(&mut runtime).len(), 2);

    runtime.snapshot_delta_payload(0);
    let scope = &runtime.snapshot.navigator.agent_scope;
    assert!(scope.automation_asks.is_empty(), "nothing waits in 내 차례");
    let section = runtime.snapshot.automations.clone().unwrap();
    assert_eq!(section.items[0].unseen, 0, "no run to look at (D-18)");
    assert!(!section.items[0].running);
}

/// letter-55999 1: a core that stops after a time's post and starts again
/// on a book written before it reads the time as missed, and the missed
/// time posts nothing more: the same time is one post.
#[test]
fn a_time_missed_across_a_restart_after_its_post_posts_once() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, _received) = core(root.path());
    let (id, due) = add_bot(&mut runtime, json!({"id": "hide"}));
    let before = runtime.automation_book().clone();
    assert!(runtime.tick_automations(due));
    settle(&mut runtime, due);
    assert_eq!(room(&mut runtime).len(), 1);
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
    assert_eq!(room(&mut runtime).len(), 1, "one post for the one time");
}

/// letter-56062 1: a stop that saved the book before the post's files leaves
/// an open run; after the restart it posts under its own key, so a room the
/// stop left without the post gets it once, and a room that has it gets
/// nothing more; either way the run ends with that thread.
#[test]
fn a_run_saved_before_its_post_reached_the_disk_posts_once_after_a_restart() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, _received) = core(root.path());
    let (id, due) = add_bot(&mut runtime, json!({"id": "hide"}));
    assert!(runtime.tick_automations(due));
    settle(&mut runtime, due);
    // The book as a stop before the post's files were written leaves it.
    let mut cut = runtime.automation_book();
    for record in &mut cut[0].records {
        if let crate::automations::Entry::Run(run) = record {
            run.state = crate::automations::RunState::Starting;
            run.ended_at_unix_ms = None;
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
            (&json!("succeeded"), &json!(1), &json!("hide")),
            "{posts}: {run}"
        );
        assert_eq!(
            room(&mut runtime).len(),
            1,
            "{posts}: one post for the one time"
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
        json!({"number": 1, "bot": "hide", "state": records(&mut runtime, &id)[0]["thread"]["state"]}),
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
    assert_eq!(show(&mut runtime, &id)["paused"]["reason"], "login_expired");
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
            json!({"call": "edit", "id": id, "bot": pick("opencode")})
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

/// D-25, D-27: a bot automation is counted with its runner, its run with
/// its runner, and its post as a thread an automation opened, with no
/// surface.
#[test]
fn a_bot_automation_and_its_post_are_counted_with_their_runner_and_opener() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, _received) = core(root.path());
    let statistics = Arc::new(RecordedStatistics::default());
    runtime.install_product_analytics(statistics.clone());
    statistics.take();
    let (id, _) = add_bot(&mut runtime, json!({"id": "hide"}));
    automations(&mut runtime, json!({"call": "run", "id": id})).unwrap();
    settle(&mut runtime, super::super::unix_milliseconds());
    drop(runtime);
    let seen = std::cell::RefCell::new(Vec::new());
    wait_for("the counts", || {
        seen.borrow_mut().extend(
            statistics
                .take()
                .into_iter()
                .filter(|event| !matches!(event, Event::Active { .. })),
        );
        seen.borrow().len() >= 3
    });
    let seen = seen.into_inner();
    for expected in [
        Event::AutomationCreated {
            start: AutomationStart::Own,
            schedule: AutomationSchedule::Repeat,
            runner: AutomationRunner::Bot,
        },
        Event::AutomationRunEnded {
            outcome: AutomationOutcome::Succeeded,
            trigger: AutomationTrigger::Manual,
            runner: AutomationRunner::Bot,
        },
        Event::DeskThreadStarted {
            bot: DeskBotKind::Hide,
            opener: ThreadOpener::Automation,
            surface: None,
        },
    ] {
        assert!(seen.contains(&expected), "{expected:?} in {seen:?}");
    }
}
