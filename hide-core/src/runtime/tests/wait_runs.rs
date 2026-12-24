//! mission-151: a wait on a command line through the runtime: a run is met
//! by exit code 0 alone, a non-zero code, a timeout and a run that could
//! not start keep it waiting with its last result shown, one wait has one
//! run in flight, a machine at most four, oldest due first, a restart runs
//! every wait again at once and drops what it forgot, and a wait that can
//! never run is refused at both entry points.

use super::missions::{PROJECT, command, conducting, node_view};
use super::*;
use crate::missions::{NodeStatus, WakeEvent};
use crate::runtime::wait_runs::{RUN_ANSWER_GRACE_MS, RunAnswer, RunJob, RunOwner, STOP_RETRY_MS};
use crate::waits::{RunResult, WaitOutcome};
use hide_node_link::run::StopAnswer;
use serde_json::{Value, json};

const MINUTE_MS: u64 = 60_000;

/// The fixture's sender and recipient registered as agents, and their
/// checkout read as a Git checkout on this machine.
fn ready(runtime: &mut Runtime) {
    let mut ledger = (*runtime.delivery_state().unwrap()).clone();
    for (id, pane) in [("agent-1", "sender"), ("agent-2", "recipient")] {
        let actor = runtime.delivery_observations[pane].actor.clone();
        ledger.agents.push(crate::coordination::AgentRecord {
            id: id.into(),
            name: Some(format!("{pane}-agent")),
            machine: crate::node::TEST_NODE.into(),
            host_scope: "scope".into(),
            native_machine: "fixture-machine".into(),
            session: format!("{pane}-session"),
            instance: format!("terminal-{pane}"),
            pane: pane.into(),
            parent: None,
            origin: None,
            project: None,
            actor,
            ended: false,
            ended_explicitly: false,
            terminal_id: None,
            forked: false,
            successor: None,
            end: None,
            said_at: None,
            child_turn: None,
        });
    }
    ledger.next_id = 10;
    runtime.delivery_ledger = Ok(Arc::new(ledger));
    readable(runtime);
}

fn readable(runtime: &mut Runtime) {
    runtime.catalog_paths = path_read(PROJECT, Some(hide_project::ProjectKind::Git));
}

fn wait(runtime: &mut Runtime, pane: &str, wait: Value) -> Result<(Value, bool), String> {
    command(runtime, pane, json!({"op": "wait", "wait": wait}))
}

fn take(runtime: &mut Runtime, at: u64) -> Vec<RunJob> {
    runtime.take_wait_runs(None, at).start
}

fn now() -> u64 {
    crate::runtime::unix_milliseconds()
}

fn tick(runtime: &mut Runtime, at: u64) {
    runtime.missions.waits_next_tick_unix_ms = 0;
    runtime.tick_waits(at);
}

fn outcome_of(runtime: &Runtime, id: &str) -> Option<WaitOutcome> {
    runtime
        .snapshot
        .ui_state
        .waits
        .waits
        .iter()
        .find(|wait| wait.id == id)
        .and_then(|wait| wait.ended.as_ref())
        .map(|ended| ended.outcome.clone())
}

fn listed_words(runtime: &mut Runtime, pane: &str) -> String {
    let (listed, _) = command(runtime, pane, json!({"op": "wait_list"})).unwrap();
    listed["waits"][0]["words"]
        .as_str()
        .unwrap_or_default()
        .to_owned()
}

/// The answer that makes a run wait has its command whole; the list names it
/// on one short line, in its words and its target (operator decision d1).
#[test]
fn a_listed_run_wait_names_its_command_on_one_short_line() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    ready(&mut runtime);
    let long = format!("test -f missing # {}", "long-command ".repeat(18));
    let (made, _) = wait(&mut runtime, "recipient", json!({"run": long})).unwrap();
    assert_eq!(made["target"]["run"]["command"], json!(long));
    let (listed, _) = command(&mut runtime, "recipient", json!({"op": "wait_list"})).unwrap();
    let short = crate::waits::RunAsk::read(&long, None, None)
        .unwrap()
        .short();
    assert!(short.ends_with('…') && short.len() < long.len(), "{short}");
    assert_eq!(listed["waits"][0]["target"]["run"]["command"], json!(short));
    assert_eq!(listed["waits"][0]["command_cut"], json!(true));
    let words = listed["waits"][0]["words"].as_str().unwrap();
    assert!(words.contains(&short) && !words.contains(&long), "{words}");
}

/// Contract 4, 6: an agent's run wait runs at once in its pane's checkout,
/// one run at a time; exit 1, a timeout and a run that could not start keep
/// it waiting, each shown as its last result, and the next run comes
/// `every` after the last ended; exit 0 ends it with one notice, and an
/// answer for a run its wait no longer holds is dropped.
#[test]
fn a_run_wait_is_met_by_exit_zero_alone_and_shows_its_last_run() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    ready(&mut runtime);
    let (made, changed) = wait(
        &mut runtime,
        "recipient",
        json!({"run": "test -f done && echo ok", "every": "30s", "timeout": "5m", "for": "2h"}),
    )
    .unwrap();
    assert!(changed);
    assert_eq!(
        made["target"],
        json!({"run": {"command": "test -f done && echo ok", "every_secs": 30, "timeout_secs": 300}})
    );
    assert!(
        made["words"]
            .as_str()
            .unwrap()
            .starts_with("command `test -f done && echo ok` every 30s, timeout 5m (not run yet)"),
        "{made}"
    );

    // Due at once, in the pane's checkout, with its timeout; one at a time.
    let start = crate::runtime::unix_milliseconds();
    let jobs = take(&mut runtime, start);
    assert_eq!(jobs.len(), 1, "{jobs:?}");
    let job = jobs[0].clone();
    assert_eq!(
        (
            job.line.as_str(),
            job.folder.as_str(),
            job.timeout_ms,
            job.subject.as_str()
        ),
        ("test -f done && echo ok", PROJECT, 300_000, "wait-1")
    );
    assert!(take(&mut runtime, start + MINUTE_MS).is_empty());

    let mut job = job;
    let mut at = start;
    for (result, words) in [
        (RunResult::Exited { code: Some(1) }, "exit 1"),
        (RunResult::TimedOut, "timed out (5m)"),
        (RunResult::NotRun, "could not run"),
    ] {
        assert!(runtime.ingest_wait_run(&job.owner, job.token, result, at));
        assert_eq!(outcome_of(&runtime, "wait-1"), None);
        let said = listed_words(&mut runtime, "recipient");
        assert!(
            said.ends_with(&format!("(last run just now · {words})")),
            "{said}"
        );
        let agent = runtime.snapshot.ui_state.waits.waits[0]
            .agent()
            .unwrap()
            .to_owned();
        assert_eq!(
            runtime
                .wait_line_of(&agent)
                .unwrap()
                .last_run
                .unwrap()
                .result,
            result
        );
        // The next run is due `every` after this one ended, not before.
        assert!(take(&mut runtime, at + 29_000).is_empty());
        at += 30_000;
        job = take(&mut runtime, at)
            .pop()
            .expect("a run 30s after the last ended");
    }
    assert!(runtime.ingest_wait_run(
        &job.owner,
        job.token,
        RunResult::Exited { code: Some(0) },
        at
    ));
    assert_eq!(
        outcome_of(&runtime, "wait-1"),
        Some(WaitOutcome::RunSucceeded)
    );
    let ledger = runtime.delivery_ledger.as_ref().ok().cloned();
    let cells = runtime.wait_cells(ledger.as_deref());
    assert_eq!(cells.len(), 1);
    assert!(
        cells[0]
            .cell
            .line
            .starts_with("command `test -f done && echo ok` exited 0 (wait-1)"),
        "{}",
        cells[0].cell.line
    );
    // Ended, it runs no more, and a late answer of its run is dropped.
    assert!(take(&mut runtime, at + 10 * MINUTE_MS).is_empty());
    assert!(!runtime.ingest_wait_run(
        &job.owner,
        job.token,
        RunResult::Exited { code: Some(0) },
        at
    ));
}

/// Contract 3, 6: a mission's run wait node runs on the mission's machine in
/// its checkout once the nodes before it are done, shows its last run on its
/// card, and turns done on exit 0, waking its Conductor.
#[test]
fn a_run_wait_node_turns_done_on_exit_zero_and_wakes_its_conductor() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    ready(&mut runtime);
    let start = crate::runtime::unix_milliseconds();
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Ship"}),
    )
    .unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "plan", "plan": {"nodes": [
            {"key": "build", "title": "Build", "kind": "general", "criteria": ["it builds"]},
            {"key": "ready", "title": "Ready", "kind": "wait",
             "wait": {"run": "test -f build/done"}, "depends_on": ["build"]},
        ]}}),
    )
    .unwrap();
    command(&mut runtime, "sender", json!({"op": "start"})).unwrap();
    tick(&mut runtime, start);
    // Its dependency not met, it does not run.
    assert_eq!(node_view(&runtime, "ready").status, NodeStatus::Planned);
    assert!(take(&mut runtime, start).is_empty());
    let mission = runtime.missions.book.get_mut("mission-1").unwrap();
    let at = mission
        .nodes
        .iter()
        .position(|node| node.key == "build")
        .unwrap();
    mission.nodes[at].status = NodeStatus::Done;
    mission.nodes[at].finished_at_unix_ms = Some(start);
    runtime.save_missions();
    assert_eq!(node_view(&runtime, "ready").status, NodeStatus::Working);
    // Due from the save that started it.
    let start = crate::runtime::unix_milliseconds();
    let job = take(&mut runtime, start)
        .pop()
        .expect("its first run, at once");
    assert_eq!(
        (job.folder.as_str(), job.subject.as_str()),
        (PROJECT, "mission-1/ready")
    );
    assert_eq!(
        job.owner,
        RunOwner::Node {
            mission: "mission-1".into(),
            node: "ready".into()
        }
    );
    assert!(runtime.ingest_wait_run(
        &job.owner,
        job.token,
        RunResult::Exited { code: Some(2) },
        start
    ));
    let view = node_view(&runtime, "ready");
    assert_eq!(view.status, NodeStatus::Working);
    assert_eq!(
        view.wait_last_run.unwrap().result,
        RunResult::Exited { code: Some(2) }
    );

    let job = take(&mut runtime, start + MINUTE_MS)
        .pop()
        .expect("a minute later");
    assert!(runtime.ingest_wait_run(
        &job.owner,
        job.token,
        RunResult::Exited { code: Some(0) },
        start + MINUTE_MS
    ));
    assert_eq!(node_view(&runtime, "ready").status, NodeStatus::Done);
    let wakes = &runtime.missions.book.get("mission-1").unwrap().wakes;
    assert_eq!(
        wakes.last().map(|wake| wake.event),
        Some(WakeEvent::OutsideDone)
    );
    assert!(take(&mut runtime, start + 10 * MINUTE_MS).is_empty());
}

/// Contract 5: a machine runs at most four waits at once; a run due past
/// them starts when one ends, the one due longest first, and one wait never
/// has two runs in flight.
#[test]
fn a_machine_runs_at_most_four_waits_at_once_oldest_due_first() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    ready(&mut runtime);
    let start = crate::runtime::unix_milliseconds();
    for index in 0..6 {
        let pane = if index < 4 { "sender" } else { "recipient" };
        wait(
            &mut runtime,
            pane,
            json!({"run": format!("test -f {index}")}),
        )
        .unwrap();
    }
    // Each was due at once; their due times are when each was made.
    let first = take(&mut runtime, start + MINUTE_MS);
    assert_eq!(first.len(), hide_node_link::run::RUN_LANE);
    assert_eq!(hide_node_link::run::RUN_LANE, 4);
    assert!(
        take(&mut runtime, start + MINUTE_MS).is_empty(),
        "the machine is full"
    );
    let done = &first[0];
    assert!(runtime.ingest_wait_run(
        &done.owner,
        done.token,
        RunResult::Exited { code: Some(1) },
        start + MINUTE_MS
    ));
    let next = take(&mut runtime, start + MINUTE_MS);
    assert_eq!(next.len(), 1);
    // The run that waited is one not in flight before, never the one that
    // just ended (its next run is a minute away).
    assert!(first.iter().all(|job| job.owner != next[0].owner));
    // A device's runs are counted on their own machine.
    assert!(
        runtime
            .take_wait_runs(Some("device-x"), start + MINUTE_MS)
            .start
            .is_empty()
    );
}

/// Contract 2, 3: a command that is not one line of at most 4 KiB, a span
/// out of its bounds, and a folder Hide does not read on the machine are
/// refused when the wait is made, by `hide wait` and by a plan, each with
/// its own code; nothing is stored or run.
#[test]
fn a_run_wait_that_could_never_run_is_refused_at_both_entry_points() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    ready(&mut runtime);
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Ship"}),
    )
    .unwrap();
    let plan = |wait: Value| {
        json!({"op": "plan", "plan": {"nodes": [
            {"key": "w", "title": "W", "kind": "wait", "wait": wait},
        ]}})
    };
    for bad in [
        json!({"run": ""}),
        json!({"run": "a\nb"}),
        json!({"run": "x".repeat(4097)}),
        json!({"run": "x", "every": "5s"}),
        json!({"run": "x", "every": "2h"}),
        json!({"run": "x", "timeout": "0s"}),
        json!({"run": "x", "timeout": "61m"}),
        // A span ending in a character of more than one byte is refused,
        // not a panic under the lock.
        json!({"run": "x", "every": "5分"}),
        json!({"run": "x", "timeout": "1é"}),
        json!({"pr": 1, "every": "1m"}),
    ] {
        let refused = wait(&mut runtime, "recipient", bad.clone()).unwrap_err();
        assert!(refused.contains("wait_run_invalid"), "{bad}: {refused}");
        let refused = command(&mut runtime, "sender", plan(bad.clone())).unwrap_err();
        assert!(
            refused.contains("mission_wait_run_invalid"),
            "{bad}: {refused}"
        );
    }
    // A checkout Hide has not read on this machine.
    runtime.catalog_paths = Default::default();
    let refused = wait(&mut runtime, "recipient", json!({"run": "true"})).unwrap_err();
    assert!(refused.contains("wait_run_folder_unknown"), "{refused}");
    let refused = command(&mut runtime, "sender", plan(json!({"run": "true"}))).unwrap_err();
    assert!(
        refused.contains("mission_wait_run_folder_unknown"),
        "{refused}"
    );
    assert!(runtime.snapshot.ui_state.waits.waits.is_empty());
    assert!(take(&mut runtime, crate::runtime::unix_milliseconds()).is_empty());
    // Read, the same wait is taken.
    readable(&mut runtime);
    wait(&mut runtime, "recipient", json!({"run": "true"})).unwrap();
    command(&mut runtime, "sender", plan(json!({"run": "true"}))).unwrap();
}

/// Contract 5: the runs' state is memory only. A restart forgets every run
/// in flight and every last result: an answer that comes after it is
/// dropped, and every open run wait, an agent's and a node's, runs again at
/// once. A run with no answer past its timeout and the grace is taken as not
/// run, and the wait goes on.
#[test]
fn a_restart_runs_every_wait_again_at_once_and_drops_what_it_forgot() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    ready(&mut runtime);
    wait(
        &mut runtime,
        "recipient",
        json!({"run": "test -f a", "timeout": "10s"}),
    )
    .unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Ship"}),
    )
    .unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "plan", "plan": {"nodes": [
            {"key": "w", "title": "W", "kind": "wait", "wait": {"run": "test -f b"}},
        ]}}),
    )
    .unwrap();
    command(&mut runtime, "sender", json!({"op": "start"})).unwrap();
    let start = crate::runtime::unix_milliseconds();
    let before = take(&mut runtime, start);
    assert_eq!(before.len(), 2, "{before:?}");

    // The restart: the store and the book stay, the runs' state is gone.
    runtime.missions.wait_runs = Default::default();
    for job in &before {
        assert!(!runtime.ingest_wait_run(
            &job.owner,
            job.token,
            RunResult::Exited { code: Some(0) },
            start
        ));
    }
    assert_eq!(outcome_of(&runtime, "wait-1"), None);
    tick(&mut runtime, start + 1);
    let after = take(&mut runtime, start + 1);
    assert_eq!(after.len(), 2, "both run again at once: {after:?}");
    assert!(node_view(&runtime, "w").wait_last_run.is_none());
    // No name of the earlier core's runs comes back, so a stop of one never
    // reaches a run of this core.
    for job in &after {
        assert!(
            before.iter().all(|earlier| earlier.run != job.run),
            "{job:?}"
        );
    }

    // No answer past the agent's 10s timeout and the grace: not run.
    let late = start + 1 + 10_000 + RUN_ANSWER_GRACE_MS;
    tick(&mut runtime, late);
    let agent = runtime.snapshot.ui_state.waits.waits[0]
        .agent()
        .unwrap()
        .to_owned();
    assert_eq!(
        runtime
            .wait_line_of(&agent)
            .unwrap()
            .last_run
            .unwrap()
            .result,
        RunResult::NotRun
    );
    assert_eq!(outcome_of(&runtime, "wait-1"), None);
    // Time alone frees nothing: the unanswered run may still wait in the
    // node's queue, so it is stopped, and its wait's next run waits until the
    // node answers that stop, asked again while it does not.
    let lost = after
        .iter()
        .find(|job| matches!(job.owner, RunOwner::Wait(_)))
        .unwrap();
    let work = runtime.take_wait_runs(None, late);
    assert_eq!(work.stop, [(lost.token, lost.run.clone())]);
    let next = late + 2 * MINUTE_MS;
    let work = runtime.take_wait_runs(None, next);
    assert!(
        work.start.iter().all(|job| job.owner != lost.owner),
        "{work:?}"
    );
    assert_eq!(work.stop, [(lost.token, lost.run.clone())], "asked again");
    runtime.ingest_wait_run_stop(lost.token, None, next);
    assert!(
        take(&mut runtime, next + 1).is_empty(),
        "an unanswered stop frees nothing"
    );
    runtime.ingest_wait_run_stop(lost.token, Some(StopAnswer::Going), next + 1);
    assert!(
        take(&mut runtime, next + 1).is_empty(),
        "a run still going frees nothing"
    );
    runtime.ingest_wait_run_stop(lost.token, Some(StopAnswer::Absent), next + 1);
    let again = take(&mut runtime, next + 2);
    assert_eq!(again.len(), 1, "{again:?}");
    assert_eq!(again[0].owner, lost.owner);
}

/// A cancelled wait starts no run: not its first one, taken before the wait
/// clock's next pass, nor one queued for a slot. A run it has going is asked
/// to stop on its node, once, and holds its machine's slot until its answer
/// says it ended; that answer is dropped.
#[test]
fn a_cancelled_run_wait_starts_no_run_and_stops_the_one_going() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    ready(&mut runtime);
    let cancel = |runtime: &mut Runtime, pane: &str, id: &str| {
        command(runtime, pane, json!({"op": "wait_cancel", "id": id})).unwrap();
    };
    wait(&mut runtime, "recipient", json!({"run": "test -f first"})).unwrap();
    cancel(&mut runtime, "recipient", "wait-1");
    let work = runtime.take_wait_runs(None, now() + MINUTE_MS);
    assert!(work.start.is_empty() && work.stop.is_empty(), "{work:?}");

    for index in 0..4 {
        wait(
            &mut runtime,
            "sender",
            json!({"run": format!("test -f {index}")}),
        )
        .unwrap();
    }
    let going = take(&mut runtime, now());
    assert_eq!(going.len(), 4);
    wait(&mut runtime, "recipient", json!({"run": "test -f queued"})).unwrap();
    assert!(take(&mut runtime, now()).is_empty(), "the machine is full");
    cancel(&mut runtime, "recipient", "wait-6");

    let stopped = &going[0];
    let RunOwner::Wait(id) = &stopped.owner else {
        panic!("{stopped:?}");
    };
    cancel(&mut runtime, "sender", id);
    let work = runtime.take_wait_runs(None, now());
    assert_eq!(work.stop, [(stopped.token, stopped.run.clone())]);
    assert!(
        work.start.is_empty(),
        "the stopped run still holds its slot"
    );
    assert!(
        runtime.take_wait_runs(None, now()).stop.is_empty(),
        "asked once"
    );
    // While its own call can still answer, nothing but that answer frees
    // its slot: not the node's going, nor a settled stop answer.
    wait(&mut runtime, "recipient", json!({"run": "test -f next"})).unwrap();
    runtime.ingest_wait_run_stop(stopped.token, Some(StopAnswer::Going), now());
    assert!(take(&mut runtime, now()).is_empty(), "held while going");
    runtime.ingest_wait_run_stop(stopped.token, Some(StopAnswer::Absent), now());
    assert!(
        take(&mut runtime, now()).is_empty(),
        "held until its own answer"
    );
    // Its own answer frees the slot and is dropped; the queued wait was
    // cancelled, so the new one takes the slot.
    assert!(!runtime.ingest_wait_run(&stopped.owner, stopped.token, RunResult::NotRun, now()));
    let next = take(&mut runtime, now());
    assert_eq!(next.len(), 1);
    assert_eq!(next[0].line, "test -f next");
}

/// A waiting node replanned to another command stops the run of the old
/// one, and runs the new one only once the node said the old one is not
/// going: the two never overlap.
#[test]
fn a_run_node_replanned_stops_its_old_command() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    ready(&mut runtime);
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Ship"}),
    )
    .unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "plan", "plan": {"nodes": [
            {"key": "ready", "title": "Ready", "kind": "wait", "wait": {"run": "test -f a"}},
        ]}}),
    )
    .unwrap();
    command(&mut runtime, "sender", json!({"op": "start"})).unwrap();
    let old = take(&mut runtime, now()).pop().expect("its first run");
    assert_eq!(old.line, "test -f a");
    let mission = runtime.missions.book.get_mut("mission-1").unwrap();
    let at = mission
        .nodes
        .iter()
        .position(|node| node.key == "ready")
        .unwrap();
    mission.blueprint.nodes[at].wait_target = Some(crate::waits::WaitTarget::Run(
        crate::waits::RunAsk::read("test -f b", None, None).unwrap(),
    ));
    runtime.save_missions();
    let work = runtime.take_wait_runs(None, now());
    assert_eq!(work.stop, [(old.token, old.run.clone())]);
    assert!(
        work.start.is_empty(),
        "the old and the new command never overlap"
    );
    runtime.ingest_wait_run_stop(old.token, Some(StopAnswer::Going), now());
    assert!(
        take(&mut runtime, now()).is_empty(),
        "the old command still going"
    );
    assert!(!runtime.ingest_wait_run(
        &old.owner,
        old.token,
        RunResult::Exited { code: Some(0) },
        now()
    ));
    assert_ne!(
        node_view(&runtime, "ready").status,
        NodeStatus::Done,
        "the old command's answer meets nothing"
    );
    let work = runtime.take_wait_runs(None, now());
    assert_eq!(
        work.start
            .iter()
            .map(|job| job.line.as_str())
            .collect::<Vec<_>>(),
        ["test -f b"]
    );
}

/// A run whose call ended with no known end (the link failed, the call
/// timed out) shows as not run, but holds its slot and its wait's next run:
/// it is stopped, asked again while the node does not answer or says it is
/// going, and freed only by the node's answer that it is neither going nor
/// able to start.
#[test]
fn a_run_whose_call_ended_unknown_is_stopped_before_its_next() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    ready(&mut runtime);
    wait(
        &mut runtime,
        "recipient",
        json!({"run": "test -f x", "every": "10s"}),
    )
    .unwrap();
    let start = now();
    let job = take(&mut runtime, start).pop().unwrap();
    assert!(runtime.ingest_wait_run(&job.owner, job.token, RunAnswer::Unknown, start));
    let words = listed_words(&mut runtime, "recipient");
    assert!(words.contains("not run"), "it shows as not run: {words}");
    let due = start + 11_000;
    let work = runtime.take_wait_runs(None, due);
    assert!(work.start.is_empty(), "its next waits for it: {work:?}");
    assert_eq!(work.stop, [(job.token, job.run.clone())]);
    runtime.ingest_wait_run_stop(job.token, None, due);
    runtime.ingest_wait_run_stop(job.token, Some(StopAnswer::Going), due);
    // A late answer of no known end changes nothing.
    assert!(!runtime.ingest_wait_run(&job.owner, job.token, RunAnswer::Unknown, due));
    let work = runtime.take_wait_runs(None, due + STOP_RETRY_MS);
    assert!(work.start.is_empty());
    assert_eq!(work.stop, [(job.token, job.run.clone())], "asked again");
    runtime.ingest_wait_run_stop(job.token, Some(StopAnswer::Stopped), due + STOP_RETRY_MS);
    let next = take(&mut runtime, due + STOP_RETRY_MS);
    assert_eq!(next.len(), 1);
    assert_ne!(next[0].run, job.run);
}
