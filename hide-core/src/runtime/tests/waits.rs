//! PRD core-wait through the runtime: a waiting node met, failed or past
//! its deadline by each target, the refusals a plan and `hide wait` meet,
//! an agent's own wait from asking to its notice, and a wait kept across a
//! restart.

use super::missions::{PROJECT, checked, command, conducting, github, node_view, pull};
use super::*;
use crate::missions::{AttentionReason, MissionStatus, NodeStatus, WakeEvent};
use crate::model::{PullRequestBadge, PullRequestChecks};
use crate::runtime::mission_outside::Found;
use crate::waits::{WaitOutcome, WaitTarget};
use serde_json::{Value, json};

const HOUR_MS: u64 = 60 * 60 * 1000;
/// Longer than the wait clock's period, so the next tick runs.
const TICK_MS: u64 = 60 * 1000;

/// The project's read coming back with `found` for every ask it holds: the
/// node `key` of mission-1 waiting on `target`, and the agents' waits.
fn read_back(runtime: &mut Runtime, found: crate::runtime::mission_outside::Found) {
    use crate::runtime::mission_outside::{Ask, Owner, Watch};
    let mut asks = Vec::new();
    if let Some(mission) = runtime.missions.book.get("mission-1") {
        for node in mission.nodes() {
            if let Some(target) = node.plan.wait_target.clone() {
                asks.push(Ask {
                    owner: Owner::node("mission-1", &node.key),
                    watch: Watch::Outside {
                        target,
                        ahead: None,
                        reopens: runtime.missions.outside.reopens_of("mission-1"),
                        round: node.outside_round,
                    },
                });
            }
        }
    }
    for wait in runtime.snapshot.ui_state.waits.open() {
        asks.push(Ask {
            owner: Owner::Agent(wait.id.clone()),
            watch: Watch::Agent {
                target: wait.target.clone(),
                ahead: None,
                passed_head: wait.passed_head.clone(),
            },
        });
    }
    let place = (crate::node::TEST_NODE.to_owned(), PROJECT.to_owned());
    let answers = asks.into_iter().map(|ask| (ask, found.clone())).collect();
    runtime.ingest_outside(&place, answers);
}

/// `sender` conducts mission-1, which waits on `wait` before `fix`.
fn waiting_on(runtime: &mut Runtime, wait: Value) {
    if runtime.missions.book.missions.is_empty() {
        command(
            runtime,
            "sender",
            json!({"op": "create", "title": "Fix the bug"}),
        )
        .unwrap();
    }
    command(
        runtime,
        "sender",
        json!({"op": "plan", "plan": {"nodes": [
            {"key": "wait", "title": "Wait", "kind": "wait", "wait": wait},
            {"key": "fix", "title": "Fix it", "kind": "change", "delivery": "pr",
             "criteria": ["it works"], "depends_on": ["wait"]},
        ]}}),
    )
    .unwrap();
    command(runtime, "sender", json!({"op": "start"})).unwrap();
}

/// `sender` creates mission-1 with one general node, so a second mission
/// can be copied from a whole record.
fn created(runtime: &mut Runtime) {
    command(
        runtime,
        "sender",
        json!({"op": "create", "title": "Fix the bug"}),
    )
    .unwrap();
    command(
        runtime,
        "sender",
        json!({"op": "plan", "plan": {"nodes": [
            {"key": "first", "title": "First", "kind": "general", "criteria": ["it is done"]},
        ]}}),
    )
    .unwrap();
}

/// A second mission on this machine, `id`, with one node `n`, as another
/// Conductor's would be: copied from mission-1 so its record is whole.
fn other_mission(runtime: &mut Runtime, id: &str) {
    let mut other = runtime.missions.book.missions[0].clone();
    other.id = id.into();
    other.conductor.agent_id = Some("agent-other".into());
    other.nodes.truncate(1);
    other.nodes[0].key = "n".into();
    other.blueprint.nodes.truncate(1);
    other.blueprint.nodes[0].key = "n".into();
    other.blueprint.nodes[0].kind = crate::missions::NodeKind::General;
    other.blueprint.nodes[0].wait_target = None;
    other.blueprint.nodes[0].wait_until_unix_ms = None;
    other.nodes[0].status = NodeStatus::Working;
    other.status = MissionStatus::Running;
    runtime.missions.book.missions.push(other);
    runtime.save_missions();
}

fn set_other(runtime: &mut Runtime, id: &str, change: impl FnOnce(&mut crate::missions::Mission)) {
    change(runtime.missions.book.get_mut(id).unwrap());
    runtime.save_missions();
}

fn reason(runtime: &Runtime, key: &str) -> Option<AttentionReason> {
    node_view(runtime, key)
        .attention
        .map(|attention| attention.reason)
}

fn last_wake(runtime: &Runtime) -> Option<WakeEvent> {
    runtime
        .missions
        .book
        .get("mission-1")
        .unwrap()
        .wakes
        .last()
        .map(|wake| wake.event)
}

/// B6 (D-03): a mission target is met only by a `done` close; `merge_wait`
/// keeps it waiting and a cancel raises it to the Conductor. The progress
/// line follows the target mission at once.
#[test]
fn a_mission_target_is_met_by_done_kept_by_merge_wait_and_failed_by_cancel() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    // The target is made first so the plan names a mission this book holds.
    created(&mut runtime);
    other_mission(&mut runtime, "mission-7");
    command(
        &mut runtime,
        "sender",
        json!({"op": "plan", "plan": {"nodes": [
            {"key": "wait", "title": "Wait", "kind": "wait", "wait": {"mission": "mission-7"}},
        ]}}),
    )
    .unwrap();
    command(&mut runtime, "sender", json!({"op": "start"})).unwrap();
    let view = node_view(&runtime, "wait");
    assert_eq!(view.status, NodeStatus::Working);
    assert_eq!(
        view.wait_progress
            .map(|progress| (progress.done, progress.total)),
        Some((0, 1))
    );

    set_other(&mut runtime, "mission-7", |mission| {
        mission.nodes[0].status = NodeStatus::Done;
        mission.status = MissionStatus::MergeWait;
    });
    let view = node_view(&runtime, "wait");
    assert_eq!(view.status, NodeStatus::Working, "merge_wait keeps waiting");
    assert_eq!(
        view.wait_progress
            .map(|progress| (progress.done, progress.total)),
        Some((1, 1))
    );

    set_other(&mut runtime, "mission-7", |mission| {
        mission.status = MissionStatus::Cancelled;
    });
    let view = node_view(&runtime, "wait");
    assert_eq!(view.status, NodeStatus::Working);
    assert_eq!(
        view.wait_outcome,
        Some(crate::waits::WaitFailure::MissionCancelled)
    );
    assert_eq!(
        reason(&runtime, "wait"),
        Some(AttentionReason::MissionCancelled)
    );

    // Planned again on a mission that then closes done, it is met.
    other_mission(&mut runtime, "mission-8");
    command(
        &mut runtime,
        "sender",
        json!({"op": "plan", "plan": {"nodes": [
            {"key": "wait", "title": "Wait", "kind": "wait", "wait": {"mission": "mission-8"}},
        ]}}),
    )
    .unwrap();
    assert_eq!(node_view(&runtime, "wait").wait_outcome, None);
    runtime.drive_mission_health(crate::runtime::unix_milliseconds());
    assert_eq!(reason(&runtime, "wait"), None);
    set_other(&mut runtime, "mission-8", |mission| {
        mission.status = MissionStatus::Done;
    });
    assert_eq!(node_view(&runtime, "wait").status, NodeStatus::Done);
    assert_eq!(last_wake(&runtime), Some(WakeEvent::OutsideDone));
}

/// B7 (D-04): a node target is met when that node is done, a code node's
/// included before it reaches main, and raised when it is dropped.
#[test]
fn a_node_target_is_met_when_the_node_is_done_and_failed_when_it_is_dropped() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    created(&mut runtime);
    other_mission(&mut runtime, "mission-7");
    command(
        &mut runtime,
        "sender",
        json!({"op": "plan", "plan": {"nodes": [
            {"key": "a", "title": "A", "kind": "wait", "wait": {"mission": "mission-7", "node": "n"}},
        ]}}),
    )
    .unwrap();
    command(&mut runtime, "sender", json!({"op": "start"})).unwrap();
    assert_eq!(node_view(&runtime, "a").status, NodeStatus::Working);

    set_other(&mut runtime, "mission-7", |mission| {
        mission.blueprint.nodes[0].kind = crate::missions::NodeKind::Change;
        mission.nodes[0].status = NodeStatus::Done;
    });
    assert_eq!(node_view(&runtime, "a").status, NodeStatus::Done);

    other_mission(&mut runtime, "mission-8");
    command(
        &mut runtime,
        "sender",
        json!({"op": "plan", "plan": {"nodes": [
            {"key": "a", "title": "A", "kind": "wait", "wait": {"mission": "mission-7", "node": "n"}},
            {"key": "b", "title": "B", "kind": "wait", "wait": {"mission": "mission-8", "node": "n"}},
        ]}}),
    )
    .unwrap();
    set_other(&mut runtime, "mission-8", |mission| {
        mission.nodes[0].status = NodeStatus::Dropped;
    });
    assert_eq!(node_view(&runtime, "b").status, NodeStatus::Working);
    assert_eq!(
        node_view(&runtime, "b").wait_outcome,
        Some(crate::waits::WaitFailure::NodeDropped)
    );
    assert_eq!(reason(&runtime, "b"), Some(AttentionReason::NodeDropped));
}

/// D-02 (with-hide/hide#3337): an open waiting node waits on its target,
/// never on its Conductor, which cannot move it; once its wait fails it
/// waits on the raise that says why.
#[test]
fn an_open_waiting_node_waits_on_its_target_and_a_failed_one_on_its_raise() {
    use crate::missions::{AttentionTo, WaitingOn};
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    created(&mut runtime);
    other_mission(&mut runtime, "mission-7");
    command(
        &mut runtime,
        "sender",
        json!({"op": "plan", "plan": {"nodes": [
            {"key": "a", "title": "A", "kind": "wait", "wait": {"mission": "mission-7", "node": "n"}},
        ]}}),
    )
    .unwrap();
    command(&mut runtime, "sender", json!({"op": "start"})).unwrap();
    assert_eq!(
        node_view(&runtime, "a").waiting_on,
        Some(WaitingOn::Target {
            target: WaitTarget::Node {
                mission: "mission-7".into(),
                node: "n".into(),
            },
        })
    );

    set_other(&mut runtime, "mission-7", |mission| {
        mission.nodes[0].status = NodeStatus::Dropped;
    });
    assert_eq!(
        node_view(&runtime, "a").waiting_on,
        Some(WaitingOn::Attention {
            to: AttentionTo::Conductor,
            reason: AttentionReason::NodeDropped,
        })
    );
}

/// B5 (D-05, D-06): a CI target waits while the newest commit's checks run,
/// is raised with the failed checks when one fails, waits again on a new
/// push, and is done when every check passes.
#[test]
fn a_ci_target_follows_the_checks_on_the_newest_commit() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    waiting_on(&mut runtime, json!({"pr": 1232, "ci": true}));
    let node = crate::node::TEST_NODE;

    runtime.note_mission_pulls(node, &checked(1232, "a1", PullRequestChecks::Pending, &[]));
    assert_eq!(node_view(&runtime, "wait").status, NodeStatus::Working);
    assert_eq!(reason(&runtime, "wait"), None);

    runtime.note_mission_pulls(
        node,
        &checked(1232, "a1", PullRequestChecks::Failed, &["lint", "test"]),
    );
    let view = node_view(&runtime, "wait");
    assert_eq!(view.status, NodeStatus::Working);
    assert_eq!(view.wait_outcome, Some(crate::waits::WaitFailure::CiFailed));
    assert!(
        view.line.as_deref().unwrap_or("").contains("lint"),
        "{:?}",
        view.line
    );
    assert_eq!(reason(&runtime, "wait"), Some(AttentionReason::CiFailed));

    runtime.note_mission_pulls(node, &checked(1232, "b2", PullRequestChecks::Pending, &[]));
    assert_eq!(
        node_view(&runtime, "wait").wait_outcome,
        None,
        "a new push waits again"
    );
    runtime.drive_mission_health(crate::runtime::unix_milliseconds());
    assert_eq!(reason(&runtime, "wait"), None);

    runtime.note_mission_pulls(node, &checked(1232, "b2", PullRequestChecks::Passing, &[]));
    assert_eq!(node_view(&runtime, "wait").status, NodeStatus::Done);
    assert_eq!(last_wake(&runtime), Some(WakeEvent::OutsideDone));
}

/// B4: a pull request closed without a merge keeps the node working and
/// raises it; the outcome says why.
#[test]
fn a_pull_request_closed_without_a_merge_is_raised_with_its_reason() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    waiting_on(&mut runtime, json!({"pr": 1232}));
    runtime.note_mission_pulls(
        crate::node::TEST_NODE,
        &github(
            vec![pull(1232, "a1", PullRequestBadge::Closed, None)],
            false,
        ),
    );
    let view = node_view(&runtime, "wait");
    assert_eq!(view.status, NodeStatus::Working);
    assert_eq!(
        view.wait_outcome,
        Some(crate::waits::WaitFailure::ClosedUnmerged)
    );
    assert_eq!(reason(&runtime, "wait"), Some(AttentionReason::PrClosed));
}

/// B8, B11 (D-07): every waiting node has a deadline, 7 days unless `for`
/// says otherwise, between 1h and 30d; past it the node is raised and a
/// replan with a new deadline starts it over.
#[test]
fn a_waiting_node_past_its_deadline_is_raised_until_planned_again() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Fix the bug"}),
    )
    .unwrap();
    for span in ["5m", "31d", "3x"] {
        let refused = command(
            &mut runtime,
            "sender",
            json!({"op": "plan", "plan": {"nodes": [
                {"key": "wait", "title": "Wait", "kind": "wait", "wait": {"branch": "feat/x", "for": span}},
            ]}}),
        )
        .unwrap_err();
        assert!(
            refused.contains("mission_wait_deadline_invalid"),
            "{span}: {refused}"
        );
    }
    waiting_on(&mut runtime, json!({"branch": "feat/x", "for": "2h"}));
    let until = node_view(&runtime, "wait").wait_until_unix_ms.unwrap();
    let now = crate::runtime::unix_milliseconds();
    assert!(
        until > now + HOUR_MS && until <= now + 2 * HOUR_MS + 1000,
        "{until}"
    );

    // The deadline asks one last read first, and fails the wait only once
    // that read came back with it still open.
    runtime.tick_waits(until + 1);
    assert_eq!(node_view(&runtime, "wait").wait_outcome, None);
    runtime.tick_waits(until + 1 + TICK_MS);
    assert_eq!(node_view(&runtime, "wait").wait_outcome, None);
    read_back(&mut runtime, Found::NoOwnWork { replaced: false });
    assert!(runtime.tick_waits(until + 1 + 2 * TICK_MS));
    let view = node_view(&runtime, "wait");
    assert_eq!(view.status, NodeStatus::Working);
    assert_eq!(view.wait_outcome, Some(crate::waits::WaitFailure::Expired));
    assert_eq!(reason(&runtime, "wait"), Some(AttentionReason::WaitExpired));

    command(
        &mut runtime,
        "sender",
        json!({"op": "plan", "plan": {"nodes": [
            {"key": "wait", "title": "Wait", "kind": "wait", "wait": {"branch": "feat/x", "for": "3d"}},
            {"key": "fix", "title": "Fix it", "kind": "change", "delivery": "pr",
             "criteria": ["it works"], "depends_on": ["wait"]},
        ]}}),
    )
    .unwrap();
    let view = node_view(&runtime, "wait");
    assert_eq!(view.wait_outcome, None);
    assert!(view.wait_until_unix_ms.unwrap() > until);
    runtime.drive_mission_health(crate::runtime::unix_milliseconds());
    assert_eq!(reason(&runtime, "wait"), None);
}

/// A plan whose change node, not started yet, changes code a node of another
/// mission of the project is changing now is refused, naming that mission and
/// node, until the node depends on a waiting node on that node's pull request.
#[test]
fn a_plan_on_code_another_mission_is_changing_waits_for_its_pull_request() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    created(&mut runtime);
    other_mission(&mut runtime, "mission-7");
    set_other(&mut runtime, "mission-7", |mission| {
        let plan = &mut mission.blueprint.nodes[0];
        plan.kind = crate::missions::NodeKind::Change;
        plan.paths = vec!["web/src".into()];
        mission.nodes[0].prs = vec![1232];
    });
    let fix = json!({"key": "fix", "title": "Fix it", "kind": "change", "delivery": "pr",
                     "criteria": ["it works"], "paths": ["web/src/App.tsx"]});
    let refused = command(
        &mut runtime,
        "sender",
        json!({"op": "plan", "plan": {"nodes": [fix.clone()]}}),
    )
    .unwrap_err();
    assert!(
        refused.contains("mission_paths_in_other_mission")
            && refused.contains("fix changes web/src/App.tsx that mission-7 node n"),
        "{refused}"
    );
    assert!(
        runtime
            .missions
            .book
            .get("mission-1")
            .unwrap()
            .node("fix")
            .is_none()
    );
    let mut after = fix;
    after["depends_on"] = json!(["wait"]);
    command(
        &mut runtime,
        "sender",
        json!({"op": "plan", "plan": {"nodes": [
            {"key": "wait", "title": "Wait", "kind": "wait", "wait": {"pr": 1232}},
            after,
        ]}}),
    )
    .unwrap();
}

/// B10 (D-10, D-22): a plan may not wait on its own mission, on one that
/// waits on it, or on a mission or node this machine does not hold.
#[test]
fn a_plan_that_waits_on_itself_a_loop_or_nothing_is_refused() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    created(&mut runtime);
    other_mission(&mut runtime, "mission-7");
    let plan = |wait: Value| {
        json!({"op": "plan", "plan": {"nodes": [
            {"key": "wait", "title": "Wait", "kind": "wait", "wait": wait},
        ]}})
    };
    for (wait, code) in [
        (json!({"mission": "mission-1"}), "mission_wait_self"),
        (json!({"mission": "mission-99"}), "mission_wait_unknown"),
        (
            json!({"mission": "mission-7", "node": "nope"}),
            "mission_wait_unknown",
        ),
    ] {
        let refused = command(&mut runtime, "sender", plan(wait.clone())).unwrap_err();
        assert!(refused.contains(code), "{wait}: {refused}");
    }
    // mission-7 waits on mission-1, so mission-1 may not wait on mission-7.
    set_other(&mut runtime, "mission-7", |mission| {
        let plan = &mut mission.blueprint.nodes[0];
        plan.kind = crate::missions::NodeKind::Wait;
        plan.wait_target = Some(WaitTarget::Mission("mission-1".into()));
        plan.wait_until_unix_ms = Some(u64::MAX);
    });
    let refused = command(
        &mut runtime,
        "sender",
        plan(json!({"mission": "mission-7"})),
    )
    .unwrap_err();
    assert!(refused.contains("mission_wait_self"), "{refused}");
}

/// B2, B19 (D-18, D-19): a book saved before waits reads its `external`
/// node as a waiting node, given seven days from the first read.
#[test]
fn an_old_books_outside_node_reads_as_a_waiting_node_with_seven_days() {
    let mission = {
        let fixture = conducting();
        let mut runtime = fixture.runtime.lock().unwrap();
        waiting_on(&mut runtime, json!({"pr": 1232}));
        runtime.missions.book.missions[0].clone()
    };
    let mut saved: Value =
        serde_json::from_slice(&crate::missions::encode_mission(&mission).unwrap()).unwrap();
    saved["schema_version"] = json!(4);
    let node = &mut saved["missions"][0]["nodes"][0];
    node["kind"] = json!("external");
    let fields = node.as_object_mut().unwrap();
    fields.remove("wait_until_unix_ms");
    let target = fields.remove("wait_target").unwrap();
    fields.insert("external".into(), target);
    let mut read = crate::missions::decode(&serde_json::to_vec(&saved).unwrap())
        .unwrap()
        .book;
    let node = &read.missions[0].blueprint.nodes[0];
    assert_eq!(node.kind, crate::missions::NodeKind::Wait);
    assert_eq!(node.wait_target, Some(WaitTarget::Pr(1232)));
    assert_eq!(node.wait_until_unix_ms, None);
    let now = 1_000;
    assert!(crate::runtime::waits::settle_wait_deadlines(&mut read, now));
    assert_eq!(
        read.missions[0].blueprint.nodes[0].wait_until_unix_ms,
        Some(now + 7 * 24 * HOUR_MS)
    );
}

/// The fixture's sender and recipient registered as `agent-1` and
/// `agent-2`: a wait is a registration's (D-22).
fn registered(runtime: &mut Runtime) {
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
}

fn wait(runtime: &mut Runtime, pane: &str, wait: Value) -> Result<(Value, bool), String> {
    command(runtime, pane, json!({"op": "wait", "wait": wait}))
}

/// B14, B15, B19 (D-13, D-21): an agent's wait answers its id, target and
/// deadline; asked again it answers the same one; `list` and `cancel`
/// are the agent's own, and an agent holds at most eight.
#[test]
fn an_agents_wait_is_made_once_listed_cancelled_and_capped() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    registered(&mut runtime);
    let (first, changed) = wait(
        &mut runtime,
        "sender",
        json!({"branch": "feat/a", "for": "3d"}),
    )
    .unwrap();
    assert!(changed);
    assert_eq!(first["id"], "wait-1");
    assert_eq!(first["target"], json!({"branch": "feat/a"}));
    let (again, changed) = wait(&mut runtime, "sender", json!({"branch": "feat/a"})).unwrap();
    assert!(!changed);
    assert_eq!(
        (again["id"].clone(), again["existing"].clone()),
        (json!("wait-1"), json!(true))
    );

    let refused = command(
        &mut runtime,
        "recipient",
        json!({"op": "wait_cancel", "id": "wait-1"}),
    )
    .unwrap_err();
    assert!(refused.contains("wait_not_yours"), "{refused}");

    for index in 2..=8 {
        wait(
            &mut runtime,
            "sender",
            json!({"branch": format!("feat/{index}")}),
        )
        .unwrap();
    }
    let refused = wait(&mut runtime, "sender", json!({"branch": "feat/9"})).unwrap_err();
    assert!(refused.contains("wait_agent_full"), "{refused}");
    let (listed, _) = command(&mut runtime, "sender", json!({"op": "wait_list"})).unwrap();
    assert_eq!(listed["waits"].as_array().unwrap().len(), 8);

    command(
        &mut runtime,
        "sender",
        json!({"op": "wait_cancel", "id": "wait-1"}),
    )
    .unwrap();
    wait(&mut runtime, "sender", json!({"branch": "feat/9"})).unwrap();
    for (target, code) in [
        (json!({"pr": 1, "branch": "x"}), "wait_target_invalid"),
        (
            json!({"branch": "x", "for": "40d"}),
            "wait_deadline_invalid",
        ),
        (json!({"mission": "mission-99"}), "wait_mission_unknown"),
    ] {
        let refused = wait(&mut runtime, "recipient", target.clone()).unwrap_err();
        assert!(refused.contains(code), "{target}: {refused}");
    }
}

/// B9, B16, B17 (D-09): an agent waiting on a mission is marked to sleep,
/// and when the mission closes done the wait ends with one Hide notice
/// for that agent, which no longer holds a sleep mark for it.
#[test]
fn an_agents_wait_ends_with_one_notice_when_its_target_is_met() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    registered(&mut runtime);
    created(&mut runtime);
    other_mission(&mut runtime, "mission-7");
    wait(&mut runtime, "recipient", json!({"mission": "mission-7"})).unwrap();
    let agent = runtime.snapshot.ui_state.waits.waits[0]
        .agent()
        .unwrap()
        .to_owned();
    let marked = |runtime: &Runtime| {
        runtime.missions.sleep_marks.iter().any(|mark| {
            mark.agent_id == agent
                && matches!(
                    &mark.origin,
                    crate::runtime::agent_sleep::missions::Origin::Wait { .. }
                )
        })
    };
    assert!(marked(&runtime));
    let ledger = runtime.delivery_ledger.as_ref().ok().cloned();
    assert!(runtime.wait_cells(ledger.as_deref()).is_empty());

    set_other(&mut runtime, "mission-7", |mission| {
        mission.status = MissionStatus::Done
    });
    let ended = runtime.snapshot.ui_state.waits.waits[0]
        .ended
        .clone()
        .unwrap();
    assert_eq!(ended.outcome, WaitOutcome::MissionDone);
    assert!(!marked(&runtime));
    let cells = runtime.wait_cells(ledger.as_deref());
    assert_eq!(cells.len(), 1);
    assert_eq!(cells[0].recipient, agent);
    assert!(cells[0].cell.news);
    assert!(
        cells[0].cell.line.contains("closed as done"),
        "{}",
        cells[0].cell.line
    );
    // Ended, it no longer counts: the agent may wait on the same again.
    let (open, _) = command(&mut runtime, "recipient", json!({"op": "wait_list"})).unwrap();
    assert_eq!(open["waits"], json!([]));
}

/// B26: an agent's wait is kept in the core's state file, and one whose
/// deadline passed while Hide was off ends as expired at the first tick.
#[test]
fn an_agents_wait_outlives_a_restart_and_expires_at_the_first_tick() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    registered(&mut runtime);
    let (made, _) = wait(
        &mut runtime,
        "sender",
        json!({"branch": "feat/a", "for": "1h"}),
    )
    .unwrap();
    let until = made["until_unix_ms"].as_u64().unwrap();
    let (stored, _, _) = crate::persistence::load(&runtime.state_path);
    assert_eq!(stored.waits, runtime.snapshot.ui_state.waits);
    assert!(stored.waits.open().any(|wait| wait.id == "wait-1"));

    // What a restart reads, then its first tick after the deadline.
    runtime.snapshot.ui_state.waits = Default::default();
    runtime.snapshot.ui_state.waits = stored.waits;
    runtime.missions.waits_next_tick_unix_ms = 0;
    runtime.tick_waits(until + 1);
    assert!(runtime.snapshot.ui_state.waits.waits[0].ended.is_none());
    read_back(&mut runtime, Found::NoOwnWork { replaced: false });
    assert!(runtime.tick_waits(until + 1 + TICK_MS));
    let ended = runtime.snapshot.ui_state.waits.waits[0]
        .ended
        .clone()
        .unwrap();
    assert_eq!(ended.outcome, WaitOutcome::Expired);
    let (stored, _, _) = crate::persistence::load(&runtime.state_path);
    assert!(stored.waits.open().next().is_none());
}

/// O2 of the review (D-09): an agent holding two waits sleeps for the second
/// after the first ended, so the wait clock marks it again; one asleep is
/// left alone.
#[test]
fn an_agent_with_another_open_wait_is_marked_again_once_one_ends() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    registered(&mut runtime);
    created(&mut runtime);
    other_mission(&mut runtime, "mission-7");
    other_mission(&mut runtime, "mission-8");
    wait(&mut runtime, "recipient", json!({"mission": "mission-7"})).unwrap();
    wait(&mut runtime, "recipient", json!({"mission": "mission-8"})).unwrap();
    let agent = runtime.snapshot.ui_state.waits.waits[0]
        .agent()
        .unwrap()
        .to_owned();
    let marked_for = |runtime: &Runtime| {
        runtime
            .missions
            .sleep_marks
            .iter()
            .filter(|mark| mark.agent_id == agent)
            .find_map(|mark| match &mark.origin {
                crate::runtime::agent_sleep::missions::Origin::Wait { wait } => Some(wait.clone()),
                _ => None,
            })
    };
    assert_eq!(marked_for(&runtime).as_deref(), Some("wait-1"));

    set_other(&mut runtime, "mission-7", |mission| {
        mission.status = MissionStatus::Done
    });
    assert_eq!(marked_for(&runtime), None);
    runtime.missions.waits_next_tick_unix_ms = 0;
    runtime.tick_waits(crate::runtime::unix_milliseconds());
    assert_eq!(marked_for(&runtime).as_deref(), Some("wait-2"));
}

/// O1 of the review (D-07): an agent's wait on a branch past its deadline
/// is read once more before it fails, so a target met in the last look's
/// gap is met, and no read back (one held at the host's rate floor) keeps
/// it open.
#[test]
fn a_code_host_wait_past_its_deadline_fails_only_after_one_more_read() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    registered(&mut runtime);
    let (made, _) = wait(
        &mut runtime,
        "sender",
        json!({"branch": "feat/a", "for": "1h"}),
    )
    .unwrap();
    let until = made["until_unix_ms"].as_u64().unwrap();
    assert!(runtime.snapshot.ui_state.waits.waits[0].project.is_some());

    let outcome = |runtime: &Runtime, at: usize| {
        runtime.snapshot.ui_state.waits.waits[at]
            .ended
            .as_ref()
            .map(|ended| ended.outcome.clone())
    };
    runtime.missions.waits_next_tick_unix_ms = 0;
    runtime.tick_waits(until + 1);
    runtime.tick_waits(until + 1 + TICK_MS);
    assert_eq!(outcome(&runtime, 0), None, "no read came back yet");
    read_back(&mut runtime, Found::NoOwnWork { replaced: false });
    assert!(runtime.tick_waits(until + 1 + 2 * TICK_MS));
    assert_eq!(outcome(&runtime, 0), Some(WaitOutcome::Expired));

    // The read the deadline asks finds the branch in main: met, not expired.
    let (made, _) = wait(
        &mut runtime,
        "sender",
        json!({"branch": "feat/b", "for": "1h"}),
    )
    .unwrap();
    let until = made["until_unix_ms"].as_u64().unwrap();
    runtime.missions.waits_next_tick_unix_ms = 0;
    runtime.tick_waits(until + 1);
    read_back(&mut runtime, Found::InMain(None));
    assert_eq!(outcome(&runtime, 1), Some(WaitOutcome::Merged));

    // A read that never comes back (a device away) holds the deadline for
    // half an hour, no longer.
    let (made, _) = wait(
        &mut runtime,
        "sender",
        json!({"branch": "feat/c", "for": "1h"}),
    )
    .unwrap();
    let until = made["until_unix_ms"].as_u64().unwrap();
    runtime.missions.waits_next_tick_unix_ms = 0;
    runtime.tick_waits(until + 1);
    runtime.tick_waits(until + 29 * 60_000);
    assert_eq!(outcome(&runtime, 2), None);
    runtime.tick_waits(until + 30 * 60_000);
    assert_eq!(outcome(&runtime, 2), Some(WaitOutcome::Expired));
}

/// N1 of the review and with-hide/hide#2254 (D-05): a read that cannot say
/// how a CI wait's checks ended (they could not be read, or the host reads
/// none by number) is unread: a failure stands through it with its raise,
/// and the wait carries the unread mark instead of reading as open.
#[test]
fn a_ci_failure_stands_through_a_read_that_does_not_see_the_checks() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    waiting_on(&mut runtime, json!({"pr": 1232, "ci": true}));
    read_back(
        &mut runtime,
        Found::Ended(
            WaitOutcome::CiFailed {
                checks: vec!["lint".into()],
            },
            None,
        ),
    );
    assert_eq!(
        node_view(&runtime, "wait").wait_outcome,
        Some(crate::waits::WaitFailure::CiFailed)
    );
    read_back(
        &mut runtime,
        Found::Unread("The change request's checks could not be read or judged".into()),
    );
    let view = node_view(&runtime, "wait");
    assert_eq!(view.wait_outcome, Some(crate::waits::WaitFailure::CiFailed));
    assert_eq!(reason(&runtime, "wait"), Some(AttentionReason::CiFailed));
    assert!(runtime.missions.outside.unread("mission-1", "wait"));
}

/// M2 of the review: a store whose waits all went is still kept, so the
/// next wait after a restart takes a new id and its notice a new revision,
/// which a seen record of the earlier one cannot hide.
#[test]
fn a_new_wait_after_a_restart_never_takes_an_ended_waits_id() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    registered(&mut runtime);
    wait(&mut runtime, "sender", json!({"branch": "feat/a"})).unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "wait_cancel", "id": "wait-1"}),
    )
    .unwrap();
    let (stored, _, _) = crate::persistence::load(&runtime.state_path);
    assert!(stored.waits.open().next().is_none());

    runtime.snapshot.ui_state.waits = stored.waits;
    let (made, _) = wait(&mut runtime, "sender", json!({"branch": "feat/b"})).unwrap();
    assert_eq!(made["id"], "wait-2");
}

/// R1 of the review (D-07, D-13): a host resting at its rate floor holds a
/// pull request wait's last read back, and its deadline with it, until half
/// an hour after the rest ends.
#[test]
fn a_rest_at_the_rate_floor_holds_a_pull_request_deadline_until_it_ends() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    registered(&mut runtime);
    let (made, _) = wait(&mut runtime, "sender", json!({"pr": 1232, "for": "1h"})).unwrap();
    let until = made["until_unix_ms"].as_u64().unwrap();
    let key = runtime
        .github_place(None, PROJECT)
        .unwrap()
        .host()
        .unit()
        .key()
        .to_owned();
    let rest_ends = until + 2 * HOUR_MS;
    runtime.missions.hosts_resting.insert(key, rest_ends / 1000);
    let ended = |runtime: &Runtime| runtime.snapshot.ui_state.waits.waits[0].ended.is_some();
    runtime.missions.waits_next_tick_unix_ms = 0;
    runtime.tick_waits(until + 1);
    runtime.tick_waits(until + 31 * 60_000);
    assert!(!ended(&runtime), "the rest holds the deadline");
    // Once the rest ends the half hour still counts from its end.
    runtime.missions.hosts_resting.clear();
    runtime.tick_waits(rest_ends + 10 * 60_000);
    assert!(!ended(&runtime), "the half hour counts from the rest's end");
    runtime.tick_waits(rest_ends + 30 * 60_000);
    assert!(ended(&runtime));
}

/// This machine's memory pressure as its coordinator hands it in, read at
/// `at`: a level, or a failed read with its reason.
fn memory(
    runtime: &mut Runtime,
    level: Result<hide_node_link::memory::MemoryPressure, &str>,
    at: u64,
) -> bool {
    use hide_node_link::memory::{PressureAnswer, PressureSource};
    runtime.ingest_memory_pressure(
        None,
        crate::memory_pressure::PressureReading {
            answer: level
                .map(|level| PressureAnswer::level(level, PressureSource::System))
                .map_err(str::to_owned),
            read_at_unix_ms: at,
        },
    )
}

/// The wait clock run at `at`, whenever it last ran.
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

/// mission-151 (contract 4, 5): a wait on free memory is met only by a fresh
/// normal reading of its machine; warning, critical, a stale normal reading
/// and a read that fails keep it waiting, and a failed read shows as unread
/// where the wait is named. Met, it ends with one notice saying so.
#[test]
fn a_memory_wait_is_met_only_by_a_fresh_normal_reading() {
    use hide_node_link::memory::MemoryPressure;
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    registered(&mut runtime);
    let start = crate::runtime::unix_milliseconds();
    memory(&mut runtime, Ok(MemoryPressure::Warning), start);
    let (made, changed) = wait(
        &mut runtime,
        "recipient",
        json!({"memory": true, "for": "2h"}),
    )
    .unwrap();
    assert!(changed);
    assert_eq!(made["target"], json!({"memory": true}));
    assert_eq!(made["words"], "free memory");
    assert!(made.get("ended").is_none(), "{made}");

    memory(&mut runtime, Ok(MemoryPressure::Critical), start + TICK_MS);
    tick(&mut runtime, start + TICK_MS);
    assert_eq!(outcome_of(&runtime, "wait-1"), None);

    // A read that fails keeps it waiting and says so on its list and row.
    memory(
        &mut runtime,
        Err("no pressure stall information"),
        start + 2 * TICK_MS,
    );
    tick(&mut runtime, start + 2 * TICK_MS);
    assert_eq!(outcome_of(&runtime, "wait-1"), None);
    let (listed, _) = command(&mut runtime, "recipient", json!({"op": "wait_list"})).unwrap();
    assert_eq!(listed["waits"][0]["unread"], "level", "{listed}");
    let agent = runtime.snapshot.ui_state.waits.waits[0]
        .agent()
        .unwrap()
        .to_owned();
    assert_eq!(
        runtime.wait_line_of(&agent).unwrap().unread,
        Some(crate::waits::MemoryValue::Level)
    );

    // A normal reading too old to stand for now meets nothing.
    memory(
        &mut runtime,
        Ok(MemoryPressure::Normal),
        start + 3 * TICK_MS,
    );
    tick(&mut runtime, start + 5 * TICK_MS);
    assert_eq!(outcome_of(&runtime, "wait-1"), None);
    assert_eq!(runtime.wait_line_of(&agent).unwrap().unread, None);

    memory(
        &mut runtime,
        Ok(MemoryPressure::Normal),
        start + 6 * TICK_MS,
    );
    tick(&mut runtime, start + 6 * TICK_MS);
    assert_eq!(
        outcome_of(&runtime, "wait-1"),
        Some(WaitOutcome::MemoryFree)
    );
    let ledger = runtime.delivery_ledger.as_ref().ok().cloned();
    let cells = runtime.wait_cells(ledger.as_deref());
    assert_eq!(cells.len(), 1);
    assert!(
        cells[0]
            .cell
            .line
            .starts_with("memory is free on this machine (wait-1)"),
        "{}",
        cells[0].cell.line
    );
}

/// mission-151 (contract 5): a machine whose memory cannot be read refuses a
/// new memory wait and a plan with a memory wait node, each with its own
/// code, as one not read yet does, and a waiting node on memory starts
/// waiting only once the nodes it depends on are done.
#[test]
fn a_memory_wait_is_refused_where_memory_cannot_be_read() {
    use hide_node_link::memory::MemoryPressure;
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    registered(&mut runtime);
    runtime.missions.memory_released_floor = Some(0);
    let start = crate::runtime::unix_milliseconds();
    memory(&mut runtime, Err("no pressure stall information"), start);
    let refused = wait(&mut runtime, "recipient", json!({"memory": true})).unwrap_err();
    assert!(refused.contains("wait_memory_unread"), "{refused}");
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Build"}),
    )
    .unwrap();
    let plan = json!({"op": "plan", "plan": {"nodes": [
        {"key": "build", "title": "Build", "kind": "general", "criteria": ["it builds"]},
        {"key": "room", "title": "Room", "kind": "wait", "wait": {"memory": true},
         "depends_on": ["build"]},
        {"key": "test", "title": "Test", "kind": "general", "criteria": ["it passes"],
         "depends_on": ["room"]},
    ]}});
    let refused = command(&mut runtime, "sender", plan.clone()).unwrap_err();
    assert!(refused.contains("mission_wait_memory_unread"), "{refused}");

    // Read now, and free: the plan is taken, and its memory node waits on
    // the node before it, not on the memory.
    memory(&mut runtime, Ok(MemoryPressure::Normal), start);
    command(&mut runtime, "sender", plan).unwrap();
    command(&mut runtime, "sender", json!({"op": "start"})).unwrap();
    tick(&mut runtime, start);
    assert_eq!(node_view(&runtime, "room").status, NodeStatus::Planned);
    set_other(&mut runtime, "mission-1", |mission| {
        let at = mission
            .nodes
            .iter()
            .position(|node| node.key == "build")
            .unwrap();
        mission.nodes[at].status = NodeStatus::Done;
        mission.nodes[at].finished_at_unix_ms = Some(start);
    });
    tick(&mut runtime, start + 1);
    assert_eq!(node_view(&runtime, "room").status, NodeStatus::Done);
    assert_eq!(last_wake(&runtime), Some(WakeEvent::OutsideDone));
}

/// mission-151, operator decision D1: the memory waits of one machine, the
/// agents' and the waiting nodes' in one line, are let go one at a time,
/// oldest first, at most one a minute, and the next only while the memory
/// still reads free; the first waiter is met at once on free memory when
/// none went in the last minute. A met waiting node wakes its Conductor.
#[test]
fn memory_waits_on_one_machine_go_one_a_minute_oldest_first() {
    use hide_node_link::memory::MemoryPressure;
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    registered(&mut runtime);
    // A core that has run for a while: its first release may come at once.
    runtime.missions.memory_released_floor = Some(0);
    let start = crate::runtime::unix_milliseconds();
    memory(&mut runtime, Ok(MemoryPressure::Warning), start);
    wait(&mut runtime, "recipient", json!({"memory": true})).unwrap();
    waiting_on(&mut runtime, json!({"memory": true}));
    wait(&mut runtime, "sender", json!({"memory": true})).unwrap();
    assert_eq!(node_view(&runtime, "wait").status, NodeStatus::Working);
    // When each started, oldest first: the recipient, the node, the sender.
    runtime.snapshot.ui_state.waits.waits[0].created_at_unix_ms = start - 3_000;
    runtime.missions.book.get_mut("mission-1").unwrap().nodes[0].started_at_unix_ms =
        Some(start - 2_000);
    runtime.snapshot.ui_state.waits.waits[1].created_at_unix_ms = start - 1_000;

    let free = start + TICK_MS;
    memory(&mut runtime, Ok(MemoryPressure::Normal), free);
    tick(&mut runtime, free);
    assert_eq!(
        outcome_of(&runtime, "wait-1"),
        Some(WaitOutcome::MemoryFree)
    );
    assert_eq!(node_view(&runtime, "wait").status, NodeStatus::Working);
    assert_eq!(outcome_of(&runtime, "wait-2"), None);

    // Half a minute on, still free: nobody else yet.
    memory(&mut runtime, Ok(MemoryPressure::Normal), free + 30_000);
    tick(&mut runtime, free + 30_000);
    assert_eq!(node_view(&runtime, "wait").status, NodeStatus::Working);

    memory(&mut runtime, Ok(MemoryPressure::Normal), free + 60_000);
    tick(&mut runtime, free + 60_000);
    assert_eq!(node_view(&runtime, "wait").status, NodeStatus::Done);
    assert_eq!(last_wake(&runtime), Some(WakeEvent::OutsideDone));
    assert_eq!(outcome_of(&runtime, "wait-2"), None);

    // A minute on the memory presses again: the last waits.
    memory(&mut runtime, Ok(MemoryPressure::Warning), free + 120_000);
    tick(&mut runtime, free + 120_000);
    assert_eq!(outcome_of(&runtime, "wait-2"), None);
    memory(&mut runtime, Ok(MemoryPressure::Normal), free + 130_000);
    tick(&mut runtime, free + 130_000);
    assert_eq!(
        outcome_of(&runtime, "wait-2"),
        Some(WaitOutcome::MemoryFree)
    );

    // Nobody went in the last minute and the memory is free: a new wait is
    // met at once, and its answer says so.
    runtime.missions.memory_released.clear();
    runtime.missions.memory_released_floor = Some(0);
    let (again, _) = wait(&mut runtime, "recipient", json!({"memory": true})).unwrap();
    assert_eq!(again["ended"], "memory_free", "{again}");
}

/// This machine's reading with its available memory in GB, read at `at`,
/// on a machine of 16 GB.
fn memory_sized(
    runtime: &mut Runtime,
    level: hide_node_link::memory::MemoryPressure,
    available_gb: Option<u64>,
    at: u64,
) -> bool {
    use hide_node_link::memory::{PressureAnswer, PressureSource};
    runtime.ingest_memory_pressure(
        None,
        crate::memory_pressure::PressureReading {
            answer: Ok(PressureAnswer {
                available_bytes: available_gb.map(|gb| gb << 30),
                total_bytes: Some(16 << 30),
                ..PressureAnswer::level(level, PressureSource::System)
            }),
            read_at_unix_ms: at,
        },
    )
}

/// mission-151 (contract 2): a sized wait is met by normal pressure with the
/// size available; a node that answers no available memory refuses it and,
/// during a wait, shows it cannot read it; a size above the machine's memory
/// is refused at once, for an agent and for a plan. A reading of another
/// shape is announced, the same shape again is not.
#[test]
fn a_sized_memory_wait_needs_normal_pressure_and_the_size_available() {
    use hide_node_link::memory::MemoryPressure;
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    registered(&mut runtime);
    let start = crate::runtime::unix_milliseconds();
    // No reading yet is unread: both forms are refused, for an agent and
    // for a plan, and so is a size against a reading that gives the memory
    // available but not the machine's.
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Build"}),
    )
    .unwrap();
    let plan = |size: Value| {
        json!({"op": "plan", "plan": {"nodes": [
            {"key": "room", "title": "Room", "kind": "wait", "wait": {"memory": size}},
        ]}})
    };
    let no_total = |runtime: &mut Runtime| {
        runtime.ingest_memory_pressure(
            None,
            crate::memory_pressure::PressureReading {
                answer: Ok(hide_node_link::memory::PressureAnswer {
                    available_bytes: Some(8 << 30),
                    ..hide_node_link::memory::PressureAnswer::level(
                        MemoryPressure::Normal,
                        hide_node_link::memory::PressureSource::System,
                    )
                }),
                read_at_unix_ms: start,
            },
        );
    };
    for (memory, reading) in [
        (json!(true), false),
        (json!("4GB"), false),
        (json!("4GB"), true),
    ] {
        if reading {
            no_total(&mut runtime);
        }
        let refused = wait(&mut runtime, "recipient", json!({"memory": memory})).unwrap_err();
        assert!(
            refused.contains("wait_memory_unread"),
            "{memory}: {refused}"
        );
        let refused = command(&mut runtime, "sender", plan(memory.clone())).unwrap_err();
        assert!(
            refused.contains("mission_wait_memory_unread"),
            "{memory}: {refused}"
        );
    }
    // A node before sizes answers the level alone.
    memory(&mut runtime, Ok(MemoryPressure::Normal), start);
    let refused = wait(&mut runtime, "recipient", json!({"memory": "4GB"})).unwrap_err();
    assert!(refused.contains("wait_memory_unread"), "{refused}");
    memory_sized(&mut runtime, MemoryPressure::Normal, Some(8), start);
    let refused = wait(&mut runtime, "recipient", json!({"memory": "32GB"})).unwrap_err();
    assert!(refused.contains("wait_memory_above_total"), "{refused}");
    assert!(refused.contains("this machine has 16GB"), "{refused}");
    let refused = command(
        &mut runtime,
        "sender",
        json!({"op": "plan", "plan": {"nodes": [
            {"key": "room", "title": "Room", "kind": "wait", "wait": {"memory": "17GB"}},
        ]}}),
    )
    .unwrap_err();
    assert!(
        refused.contains("mission_wait_memory_above_total"),
        "{refused}"
    );
    assert!(refused.contains("room: this machine has 16GB"), "{refused}");

    memory_sized(&mut runtime, MemoryPressure::Normal, Some(3), start);
    let (made, _) = wait(&mut runtime, "recipient", json!({"memory": "4GB"})).unwrap();
    assert_eq!(made["target"], json!({"memory": "4GB"}));
    assert_eq!(made["words"], "free memory · 4GB available");
    assert!(made.get("ended").is_none(), "{made}");
    // The size is there, the pressure is not normal: still waiting.
    memory_sized(
        &mut runtime,
        MemoryPressure::Warning,
        Some(6),
        start + TICK_MS,
    );
    tick(&mut runtime, start + TICK_MS);
    assert_eq!(outcome_of(&runtime, "wait-1"), None);
    // The same shape again moves nothing on screen; the size stops coming:
    // announced, still waiting, and the list says it cannot read it.
    assert!(!memory_sized(
        &mut runtime,
        MemoryPressure::Warning,
        Some(6),
        start + TICK_MS
    ));
    assert!(memory(
        &mut runtime,
        Ok(MemoryPressure::Normal),
        start + 2 * TICK_MS
    ));
    tick(&mut runtime, start + 2 * TICK_MS);
    assert_eq!(outcome_of(&runtime, "wait-1"), None);
    let (listed, _) = command(&mut runtime, "recipient", json!({"op": "wait_list"})).unwrap();
    assert_eq!(listed["waits"][0]["unread"], "available", "{listed}");
    memory_sized(
        &mut runtime,
        MemoryPressure::Normal,
        Some(4),
        start + 3 * TICK_MS,
    );
    tick(&mut runtime, start + 3 * TICK_MS);
    assert_eq!(
        outcome_of(&runtime, "wait-1"),
        Some(WaitOutcome::MemoryFree)
    );
    let ledger = runtime.delivery_ledger.as_ref().ok().cloned();
    let cells = runtime.wait_cells(ledger.as_deref());
    assert!(
        cells[0]
            .cell
            .line
            .starts_with("memory is free on this machine, 4GB available (wait-1)"),
        "{}",
        cells[0].cell.line
    );
}

/// mission-151 (contract 6, D1 refined): the minute's release goes to the
/// oldest waiter whose own ask holds, so an older one asking for more memory
/// holds no younger one back, and still waits a minute after it.
#[test]
fn an_older_memory_wait_whose_size_is_not_there_holds_no_younger_one_back() {
    use hide_node_link::memory::MemoryPressure;
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    registered(&mut runtime);
    runtime.missions.memory_released_floor = Some(0);
    let start = crate::runtime::unix_milliseconds();
    memory_sized(&mut runtime, MemoryPressure::Warning, Some(2), start);
    wait(&mut runtime, "recipient", json!({"memory": "8GB"})).unwrap();
    wait(&mut runtime, "sender", json!({"memory": true})).unwrap();
    runtime.snapshot.ui_state.waits.waits[0].created_at_unix_ms = start - 2_000;
    runtime.snapshot.ui_state.waits.waits[1].created_at_unix_ms = start - 1_000;

    let free = start + TICK_MS;
    memory_sized(&mut runtime, MemoryPressure::Normal, Some(4), free);
    tick(&mut runtime, free);
    assert_eq!(outcome_of(&runtime, "wait-1"), None);
    assert_eq!(
        outcome_of(&runtime, "wait-2"),
        Some(WaitOutcome::MemoryFree)
    );
    memory_sized(
        &mut runtime,
        MemoryPressure::Normal,
        Some(10),
        free + 30_000,
    );
    tick(&mut runtime, free + 30_000);
    assert_eq!(outcome_of(&runtime, "wait-1"), None);
    memory_sized(
        &mut runtime,
        MemoryPressure::Normal,
        Some(10),
        free + 60_000,
    );
    tick(&mut runtime, free + 60_000);
    assert_eq!(
        outcome_of(&runtime, "wait-1"),
        Some(WaitOutcome::MemoryFree)
    );
}

/// mission-151 (D1, review R2): the minute between two releases on one
/// machine holds across a restart, which forgets the last release: the first
/// release after it waits a minute from the restarted core's first pass, for
/// an agent's wait and a waiting node in one line alike.
#[test]
fn the_minute_between_memory_releases_holds_across_a_restart() {
    use hide_node_link::memory::MemoryPressure;
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    registered(&mut runtime);
    runtime.missions.memory_released_floor = Some(0);
    let start = crate::runtime::unix_milliseconds();
    memory(&mut runtime, Ok(MemoryPressure::Warning), start);
    wait(&mut runtime, "recipient", json!({"memory": true})).unwrap();
    waiting_on(&mut runtime, json!({"memory": true}));
    runtime.snapshot.ui_state.waits.waits[0].created_at_unix_ms = start - 2_000;
    runtime.missions.book.get_mut("mission-1").unwrap().nodes[0].started_at_unix_ms =
        Some(start - 1_000);

    let free = start + TICK_MS;
    memory(&mut runtime, Ok(MemoryPressure::Normal), free);
    tick(&mut runtime, free);
    assert_eq!(
        outcome_of(&runtime, "wait-1"),
        Some(WaitOutcome::MemoryFree)
    );
    // The core restarts ten seconds later: its release clock is gone, and its
    // first pass is then.
    runtime.missions.memory_released.clear();
    runtime.missions.memory_released_floor = None;
    let restarted = free + 10_000;
    memory(&mut runtime, Ok(MemoryPressure::Normal), restarted);
    tick(&mut runtime, restarted);
    assert_eq!(runtime.missions.memory_released_floor, Some(restarted));
    assert_eq!(node_view(&runtime, "wait").status, NodeStatus::Working);
    memory(&mut runtime, Ok(MemoryPressure::Normal), free + 60_000);
    tick(&mut runtime, free + 60_000);
    assert_eq!(node_view(&runtime, "wait").status, NodeStatus::Working);
    memory(&mut runtime, Ok(MemoryPressure::Normal), restarted + 60_000);
    tick(&mut runtime, restarted + 60_000);
    assert_eq!(node_view(&runtime, "wait").status, NodeStatus::Done);
    // A finished memory node in its still open mission is no wait: the
    // release pass ends at its guard (review round 2, R5).
    assert!(!runtime.has_memory_waits());
}

/// The machine's waits stop at `MACHINE_WAIT_LIMIT`, as before missions
/// worked in more than one repository (PRD mission-multi-repo, verification
/// row of the wait cap): a plan that adds a waiting node past it is refused
/// `mission_wait_full` and keeps the plan it had; one wait fewer and it is
/// taken.
#[test]
fn a_plan_past_the_machines_wait_limit_is_refused_and_one_under_it_is_taken() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    created(&mut runtime);
    for n in 0..crate::waits::MACHINE_WAIT_LIMIT {
        other_mission(&mut runtime, &format!("mission-{}", n + 2));
        let other = runtime.missions.book.missions.last_mut().unwrap();
        other.blueprint.nodes[0].kind = crate::missions::NodeKind::Wait;
    }
    assert_eq!(runtime.open_wait_count(), crate::waits::MACHINE_WAIT_LIMIT);
    let plan = json!({"op": "plan", "plan": {"nodes": [
        {"key": "first", "title": "First", "kind": "general", "criteria": ["it is done"]},
        {"key": "wait", "title": "Wait", "kind": "wait", "wait": {"mission": "mission-2"}},
    ]}});
    let refused = command(&mut runtime, "sender", plan.clone()).unwrap_err();
    assert!(refused.starts_with("mission_wait_full"), "{refused}");
    assert_eq!(runtime.missions.book.missions[0].blueprint.nodes.len(), 1);
    runtime.missions.book.missions.pop();
    command(&mut runtime, "sender", plan).unwrap();
    assert_eq!(runtime.missions.book.missions[0].blueprint.nodes.len(), 2);
}

/// mission-169 (round-3 구조 결정 1, decision 24): a wait an automation holds
/// is judged as an agent's is, by the book and by the code host, outlives
/// every agent's registration and has no deadline; its end tells no agent,
/// leaves nothing in the store and goes to its automation, with the head a
/// CI end was read on. A repeating CI wait passes over the head whose end
/// already woke it and is met by a newer push's.
#[test]
fn an_automations_wait_is_judged_as_an_agents_and_its_end_goes_to_the_automation() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    waiting_on(&mut runtime, json!({"pr": 1232}));
    let node = crate::node::TEST_NODE;
    let now = crate::runtime::unix_milliseconds();
    let done = WaitTarget::Node {
        mission: "mission-1".into(),
        node: "wait".into(),
    };
    let place = runtime.automation_wait_place(&done, None, None).unwrap();
    runtime
        .hold_automation_wait("auto-node", &done, place, None, now)
        .unwrap();
    let ci = WaitTarget::Ci(77);
    assert_eq!(
        runtime.automation_wait_place(&ci, None, None),
        Err("wait_project_unknown"),
        "a code host target is read in a project"
    );
    let place = runtime
        .automation_wait_place(&ci, Some(PROJECT), None)
        .unwrap();
    runtime
        .hold_automation_wait("auto-ci", &ci, place, Some("a1".into()), now)
        .unwrap();
    // Held once: asking again answers the one it holds.
    let again = runtime
        .automation_wait_place(&ci, Some(PROJECT), None)
        .unwrap();
    let held = runtime
        .snapshot
        .ui_state
        .waits
        .of_automation("auto-ci")
        .unwrap()
        .id
        .clone();
    assert_eq!(
        runtime.hold_automation_wait("auto-ci", &ci, again, None, now),
        Ok(held)
    );

    // No agent registered them, which ends no automation's wait, and they
    // have no deadline of their own.
    runtime.tick_waits(now + TICK_MS);
    for automation in ["auto-node", "auto-ci"] {
        let wait = runtime.snapshot.ui_state.waits.of_automation(automation);
        assert_eq!(
            wait.map(|wait| wait.until_unix_ms),
            Some(crate::waits::NO_DEADLINE),
            "{automation}"
        );
    }

    runtime.note_mission_pulls(node, &checked(77, "a1", PullRequestChecks::Passing, &[]));
    assert!(
        runtime
            .snapshot
            .ui_state
            .waits
            .of_automation("auto-ci")
            .is_some(),
        "the head whose CI end already woke it is passed over"
    );
    runtime.note_mission_pulls(
        node,
        &checked(77, "b2", PullRequestChecks::Failed, &["lint"]),
    );
    assert!(
        runtime
            .snapshot
            .ui_state
            .waits
            .of_automation("auto-ci")
            .is_none()
    );

    runtime.note_mission_pulls(
        node,
        &github(
            vec![pull(1232, "a1", PullRequestBadge::Merged, None)],
            false,
        ),
    );
    assert_eq!(node_view(&runtime, "wait").status, NodeStatus::Done);
    assert!(
        runtime
            .snapshot
            .ui_state
            .waits
            .of_automation("auto-node")
            .is_none()
    );

    let met: Vec<(String, &str, Option<String>)> = runtime
        .automation_waits_met()
        .iter()
        .map(|(id, woke)| (id.clone(), woke.outcome.key(), woke.head.clone()))
        .collect();
    assert_eq!(
        met,
        [
            ("auto-ci".to_owned(), "ci_failed", Some("b2".to_owned())),
            ("auto-node".to_owned(), "node_done", None),
        ]
    );
    assert!(
        runtime.snapshot.ui_state.waits.waits.is_empty(),
        "an automation's ended wait is not kept for a notice"
    );
    assert!(runtime.wait_cells(None).is_empty(), "no agent is told");
}
