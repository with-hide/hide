//! mission-169 through the runtime: a bot automation whose 언제 is a wait
//! (`Schedule::Wait`, round-3 구조 결정 1, decisions 14 and 24) holds one of
//! Hide's waits while it should wait, and the wait's end wakes its one
//! thread as a time does (ADR 0030, Waits; ADR 0070).

use serde_json::{Value, json};

use super::automation_posts::{
    answer, automations, core, counted, ended, records, result, settle, show, statistics_of,
};
use crate::automations::Outcome;
use crate::runtime::Runtime;
use crate::waits::RunResult;

const MINUTE_MS: u64 = 60_000;

/// A check command run every minute for at most ten seconds.
fn check(repeat: bool) -> Value {
    json!({
        "kind": "wait",
        "target": {"run": {"command": "test -f done", "every_secs": 60, "timeout_secs": 10}},
        "repeat": repeat,
    })
}

/// A bot automation of Hide Bot's default bot whose 언제 is `schedule`, and
/// the test's clock from then on: the make holds its wait on the core's own
/// clock, read inside the call, so every time the test hands in starts at a
/// reading taken after it, and a check held then is due by it.
fn add_wait(runtime: &mut Runtime, schedule: Value) -> (String, u64) {
    let added = automations(
        runtime,
        json!({"call": "add", "name": "Check", "task": "Look at the board", "schedule": schedule, "bot": {"id": "hide"}}),
    )
    .expect("the automation is made");
    assert_eq!(
        added["next_run_at_unix_ms"],
        Value::Null,
        "a wait has no time"
    );
    (
        added["id"].as_str().unwrap().to_owned(),
        crate::runtime::unix_milliseconds(),
    )
}

/// Whether automation `id` holds an open wait now.
fn waits(runtime: &Runtime, id: &str) -> bool {
    runtime.snapshot.ui_state.waits.of_automation(id).is_some()
}

/// The one check due on this machine at `at` ends with exit `code`.
fn check_ends(runtime: &mut Runtime, at: u64, code: i32) {
    let work = runtime.take_wait_runs(None, at);
    assert_eq!(work.start.len(), 1, "one check is due: {work:?}");
    let job = &work.start[0];
    assert_eq!(job.line, "test -f done");
    runtime.ingest_wait_run(
        &job.owner,
        job.token,
        RunResult::Exited { code: Some(code) },
        at,
    );
}

/// S11, decisions 14 and 19: a check command runs in the folder the
/// automation's thread works in (the bot's, with no project), and only an
/// exit 0 wakes the thread, as a time would, told what the wait saw. While
/// the run goes nothing waits; a repeating check rests a period from its
/// wake, so a command still exiting 0 (or a restart that runs every check
/// at once) wakes it at most once a period, and it never ends by itself.
#[test]
fn a_check_command_wakes_its_thread_on_exit_zero_and_checks_again_a_period_later() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, received) = core(root.path());
    let (id, now) = add_wait(&mut runtime, check(true));
    runtime.tick_automations(now);
    let held = runtime.snapshot.ui_state.waits.of_automation(&id).cloned();
    let held = held.expect("it waits once made");
    assert_eq!(held.folder, runtime.desk_bot_work_path("hide"));
    assert!(held.folder.is_some());

    check_ends(&mut runtime, now, 1);
    runtime.tick_automations(now + 2_000);
    assert!(
        waits(&runtime, &id),
        "an exit other than 0 keeps it waiting"
    );
    assert!(records(&mut runtime, &id).is_empty());

    let at = now + MINUTE_MS + 1_000;
    check_ends(&mut runtime, at, 0);
    assert!(!waits(&runtime, &id), "met, the wait goes");
    assert!(runtime.tick_automations(at));
    settle(&mut runtime, at);
    let run = &records(&mut runtime, &id)[0];
    assert_eq!(
        (&run["trigger"], &run["state"]),
        (&json!("scheduled"), &json!("running")),
        "{run}"
    );
    assert_eq!(show(&mut runtime, &id)["woke"]["outcome"], "run_succeeded");
    runtime.tick_automations(at + 4_000);
    assert!(!waits(&runtime, &id), "nothing waits while its run goes");

    let sent = answer(&mut runtime, &received, Some(Outcome::Nothing), at + 6_000);
    assert!(
        sent.text.contains("command `test -f done` exited 0"),
        "{}",
        sent.text
    );
    runtime.tick_automations(at + 30_000);
    assert!(!waits(&runtime, &id), "it rests a period from its wake");
    runtime.tick_automations(at + MINUTE_MS + 2_000);
    assert!(waits(&runtime, &id), "and waits again after it");
    assert_eq!(show(&mut runtime, &id)["ended_at_unix_ms"], Value::Null);

    // Deleting its thread stops it, which lets go of its wait (decision 24).
    let thread = show(&mut runtime, &id)["thread"]["number"]
        .as_u64()
        .unwrap();
    runtime.automations_thread_deleted(thread);
    runtime.tick_automations(at + 2 * MINUTE_MS);
    assert!(!waits(&runtime, &id));
    assert_eq!(
        show(&mut runtime, &id)["paused"]["reason"],
        "thread_deleted"
    );
}

/// S10: a wait that wakes once ends its automation with that run; nothing
/// waits after it. The usage statistics name the kind of its wait and
/// nothing of its command.
#[test]
fn a_wait_that_wakes_once_ends_the_automation_with_its_run() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, received) = core(root.path());
    let statistics = statistics_of(&mut runtime);
    let (id, now) = add_wait(&mut runtime, check(false));
    runtime.tick_automations(now);
    check_ends(&mut runtime, now, 0);
    assert!(runtime.tick_automations(now + 2_000));
    settle(&mut runtime, now + 2_000);
    answer(&mut runtime, &received, Some(Outcome::Found), now + 6_000);
    let shown = show(&mut runtime, &id);
    assert!(shown["ended_at_unix_ms"].is_u64(), "{shown}");
    assert_eq!(shown["done"], true);
    runtime.tick_automations(now + 10 * MINUTE_MS);
    assert!(!waits(&runtime, &id));
    assert!(
        runtime
            .take_wait_runs(None, now + 10 * MINUTE_MS)
            .start
            .is_empty()
    );
    assert_eq!(
        counted(&statistics),
        [
            (
                "hide_automation_created",
                vec![
                    ("start", "own"),
                    ("schedule", "repeat"),
                    ("runner", "bot"),
                    ("wake", "command"),
                    ("notify", "found"),
                ]
            ),
            ended("succeeded", "scheduled"),
            result("found", "scheduled", "command", "found"),
        ]
    );
}

/// Decision 24: turning it off lets go of its wait and turning it on holds
/// one again; removing it lets go of it for good, its check stopped.
#[test]
fn turning_it_off_or_removing_it_lets_go_of_its_wait() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, _received) = core(root.path());
    let (id, now) = add_wait(&mut runtime, check(true));
    runtime.tick_automations(now);
    assert!(waits(&runtime, &id));
    automations(&mut runtime, json!({"call": "pause", "id": id})).unwrap();
    runtime.tick_automations(now + 2_000);
    assert!(!waits(&runtime, &id));
    automations(&mut runtime, json!({"call": "resume", "id": id})).unwrap();
    runtime.tick_automations(now + 4_000);
    assert!(waits(&runtime, &id));
    automations(&mut runtime, json!({"call": "remove", "id": id})).unwrap();
    runtime.tick_automations(now + 6_000);
    assert!(runtime.snapshot.ui_state.waits.waits.is_empty());
    assert!(runtime.take_wait_runs(None, now + 6_000).start.is_empty());
}

/// What a make refuses: a wait for an agent automation, `repeat` on a wait
/// that happens once, free memory, a code host target with no project to
/// read it in, a mission this machine does not keep.
#[test]
fn a_wait_it_cannot_hold_is_refused_when_made() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, _received) = core(root.path());
    let make = |runtime: &mut Runtime, schedule: Value, runner: Value| {
        let mut call = json!({"call": "add", "name": "W", "task": "t", "schedule": schedule});
        call.as_object_mut()
            .unwrap()
            .extend(runner.as_object().unwrap().clone());
        automations(runtime, call).unwrap_err()
    };
    let bot = json!({"bot": {"id": "hide"}});
    assert_eq!(
        make(
            &mut runtime,
            check(false),
            json!({"agent": {"kind": "claude"}})
        ),
        "automation_wait_bot_only"
    );
    for (schedule, code) in [
        (
            json!({"kind": "wait", "target": {"pr": 12}, "repeat": true}),
            "automation_wait_once",
        ),
        (
            json!({"kind": "wait", "target": {"memory": true}}),
            "automation_wait_memory",
        ),
        (
            json!({"kind": "wait", "target": {"ci": 12}}),
            "wait_project_unknown",
        ),
        (
            json!({"kind": "wait", "target": {"mission": "mission-9"}}),
            "wait_mission_unknown",
        ),
    ] {
        assert_eq!(make(&mut runtime, schedule, bot.clone()), code);
    }
}

/// Review round 1, finding 1: a wait that wakes once is spent by its wake,
/// however its run ends; one stopped by the operator ends the automation
/// rather than hold the same met wait and wake it again and again.
#[test]
fn a_once_wait_whose_run_is_stopped_ends_and_never_wakes_again() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, _received) = core(root.path());
    let (id, now) = add_wait(&mut runtime, check(false));
    runtime.tick_automations(now);
    check_ends(&mut runtime, now, 0);
    assert!(runtime.tick_automations(now + 2_000));
    settle(&mut runtime, now + 2_000);
    let run = records(&mut runtime, &id)[0]["number"].as_u64().unwrap();
    automations(
        &mut runtime,
        json!({"call": "run_stop", "id": id, "run": run}),
    )
    .unwrap();
    for at in [now + 4_000, now + 6_000, now + 8_000] {
        runtime.tick_automations(at);
        assert!(!waits(&runtime, &id), "a spent wait is not held again");
    }
    let shown = show(&mut runtime, &id);
    assert!(shown["ended_at_unix_ms"].is_u64(), "{shown}");
    assert_eq!(shown["running"], false);
    let runs = records(&mut runtime, &id)
        .iter()
        .filter(|record| record["kind"] == "run")
        .count();
    assert_eq!(runs, 1, "woken once");
}

/// Review round 1, findings 2 and 4: a wait that ended and has not yet
/// woken its thread is not held again by a call that comes between, and a
/// wake its time skips (a run by hand going) keeps what the last wake saw.
#[test]
fn a_met_wait_is_not_held_twice_and_a_skipped_wake_keeps_the_last_one() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, _received) = core(root.path());
    let (id, now) = add_wait(&mut runtime, check(true));
    runtime.tick_automations(now);
    check_ends(&mut runtime, now, 0);
    automations(&mut runtime, json!({"call": "seen", "id": id})).unwrap();
    assert!(
        !waits(&runtime, &id),
        "the end waits for the clock to wake it"
    );
    assert!(runtime.take_wait_runs(None, now + 1_000).start.is_empty());

    // A run by hand goes before the clock wakes the thread: the wake is a
    // time skipped, and `woke` stays as it was.
    automations(&mut runtime, json!({"call": "run", "id": id})).unwrap();
    runtime.tick_automations(now + 2_000);
    let shown = show(&mut runtime, &id);
    assert_eq!(shown["woke"], Value::Null, "{shown}");
    assert!(
        records(&mut runtime, &id)
            .iter()
            .any(|record| record["kind"] == "skipped"
                && record["reason"]["kind"] == "previous_running"),
        "{shown}"
    );
}

/// Review round 1, finding 3: a check command of an automation registered
/// with a project runs there or nowhere; once the project is gone it is
/// refused, which stops the automation for a person, and it never falls
/// back to the bot's own folder, which only a project-less one takes.
#[test]
fn a_check_whose_project_is_gone_runs_nowhere_else() {
    let root = tempfile::tempdir().unwrap();
    let (runtime, _received) = core(root.path());
    let target = crate::waits::WaitTarget::Run(
        crate::waits::RunAsk::read("test -f done", None, None).unwrap(),
    );
    let bot = |project: Option<&str>| crate::automations::BotRun {
        id: "hide".into(),
        agent: None,
        project: project.map(str::to_owned),
    };
    assert_eq!(
        runtime.automation_place(&target, &bot(Some("/gone/project"))),
        Err("wait_run_folder_unknown")
    );
    assert_eq!(
        runtime.automation_place(&target, &bot(None)),
        Ok((None, runtime.desk_bot_work_path("hide")))
    );
    let ci = crate::waits::WaitTarget::Ci(12);
    assert_eq!(
        runtime.automation_place(&ci, &bot(Some("/gone/project"))),
        Err("wait_project_unknown")
    );
}
