//! The heal after a cut (PRD letters-missions-simplify D-06, D-18, D-19,
//! B16 to B20), as the core decides it: which resumed agents are owed the
//! one line, in which words, what each parent hears, and which nodes it
//! keeps from warning while the heal runs. The engine's half, that every cut agent is resumed and
//! answered as healed once, is `engine/own` `a_reboot_resumes_every_cut_agent_*`
//! and `typed_agent_goes_on_after_a_restart` (this machine and a device).

use std::sync::Arc;

use super::*;
use crate::agent_hooks::facts::HookFacts;
use crate::coordination::AgentRecord;
use crate::delivery::Actor;

const DEVICE: &str = "mini";

/// The agent in `pane` on `device`, running `session`.
fn actor(device: &str, pane: &str, session: &str) -> Actor {
    Actor {
        pane_id: pane.into(),
        name: format!("agent {pane}"),
        kind: "claude".into(),
        device_id: device.into(),
        session: Some(session.into()),
    }
}

fn record(id: &str, actor: &Actor, parent: Option<&str>) -> AgentRecord {
    AgentRecord {
        id: id.into(),
        name: Some(actor.name.clone()),
        machine: actor.device_id.clone(),
        host_scope: "scope".into(),
        native_machine: "fixture-machine".into(),
        session: actor.session.clone().unwrap_or_default(),
        instance: actor.pane_id.clone(),
        pane: actor.pane_id.clone(),
        parent: parent.map(Into::into),
        origin: None,
        project: None,
        actor: actor.clone(),
        ended: false,
        ended_explicitly: false,
        terminal_id: None,
        forked: false,
        successor: None,
        end: None,
        said_at: None,
        child_turn: None,
    }
}

/// The facts the core reads at its start: each of this machine's panes
/// with the session that reported last, at work or not.
fn started_with(runtime: &mut Runtime, root: &std::path::Path, panes: &[(&str, &str, bool)]) {
    let panes: serde_json::Map<String, serde_json::Value> = panes
        .iter()
        .map(|(pane, session, busy)| {
            (
                (*pane).to_owned(),
                serde_json::json!({"seen_agent": true, "sessions": [{
                    "runtime": "claude-code", "version": hide_agent_hooks::HOOK_VERSION,
                    "session": session, "busy": busy,
                }]}),
            )
        })
        .collect();
    let path = root.join("hook-facts.json");
    std::fs::write(
        &path,
        serde_json::to_vec(&serde_json::json!({"schema_version": 1, "panes": panes})).unwrap(),
    )
    .unwrap();
    *runtime.hook_facts.lock().unwrap() = HookFacts::restore(path, Vec::new);
}

/// `record` with its pane named by `pane`, the id its own machine gives it.
fn record_in(id: &str, actor: &Actor, pane: &str, parent: Option<&str>) -> AgentRecord {
    AgentRecord {
        pane: pane.into(),
        ..record(id, actor, parent)
    }
}

/// Registers `records` with the core.
fn registered(runtime: &mut Runtime, records: Vec<AgentRecord>) {
    runtime.delivery_ledger = Ok(Arc::new(crate::delivery::ledger::Ledger {
        agents: records,
        ..Default::default()
    }));
}

/// The engine on `device` resumes the agents saved in `panes` and says so,
/// and names those panes healing.
fn heal(runtime: &mut Runtime, device: &str, panes: &[String], now: u64) {
    let resumed: Vec<crate::engine::ResumedPane> = panes
        .iter()
        .map(|pane| crate::engine::ResumedPane {
            pane: pane.clone(),
            saved: pane.clone(),
        })
        .collect();
    runtime.heal_resumed(device, &resumed, now);
    runtime.note_healing(device, panes, now);
}

/// Shows `actor` in its pane.
fn observe(runtime: &mut Runtime, actor: &Actor) {
    runtime.delivery_observations.insert(
        actor.pane_id.clone(),
        super::super::agent_sleep::letters::asleep_observation(actor.clone()),
    );
}

/// Who each note due goes to and what it says, with nothing admitted.
fn due(runtime: &mut Runtime) -> Vec<(String, String)> {
    runtime
        .heal_notes_due()
        .into_iter()
        .map(|note| (note.target.actor.pane_id, note.body))
        .collect()
}

/// The ledger admits every note due, and answers what they were.
fn admit(runtime: &mut Runtime) -> Vec<(String, String)> {
    let notes = runtime.heal_notes_due();
    let keys: Vec<String> = notes.iter().map(|note| note.letter.clone()).collect();
    runtime.heal_lines_admitted(&keys);
    notes
        .into_iter()
        .map(|note| (note.target.actor.pane_id, note.body))
        .collect()
}

/// `pane` on `device` reported a turn at work, then its device's link ended.
fn cut_on_device(runtime: &Runtime, device: &str, pane: &str, session: &str) {
    let mut facts = runtime.hook_facts.lock().unwrap();
    let working = hide_node_link::panes::HookStatusReport {
        runtime: "claude-code".into(),
        version: hide_agent_hooks::HOOK_VERSION,
        session: Some(session.into()),
        turn: Some(hide_node_link::panes::HookTurn::Working),
        counts: None,
        subagents: None,
        session_start: false,
        waiting: None,
        account: None,
        refused: None,
        asked: None,
        background: None,
        tells_cover: None,
    };
    let scoped = crate::address::scoped_pane_id(device, pane);
    facts.record(&scoped, &working, 1).unwrap();
    facts.engine_ended(|pane| crate::address::is_pane_of(pane, device));
}

/// A mission running with one node, whose worker is `worker`.
fn mission_with_worker(worker: &str) -> crate::missions::Mission {
    let mut mission = crate::missions::apply_plan(
        &crate::missions::tests::mission(),
        &crate::missions::tests::plan(vec![crate::missions::tests::node(
            "a",
            crate::missions::NodeKind::Change,
            &[],
        )]),
        2,
        crate::model::InterfaceLanguage::Korean,
    )
    .unwrap();
    mission.nodes[0].agent_id = Some(worker.into());
    mission
}

/// B16, B17, B18, B20: when the engine starts healing after a restart, the
/// registrations that were at work and are a child or a mission's Conductor
/// are each owed the one line, on this machine and on a device whose link
/// ended, before any of them reports: in the operator's language and the
/// same whatever cut them. The operator's own agent and one at rest are
/// typed nothing. A line waits for its agent in its pane and is sent again
/// until the ledger admits it; once the heal settles each parent hears once
/// how many of its children came back.
#[test]
fn a_healed_agent_at_work_is_told_to_go_on_only_when_it_is_a_child_or_a_participant() {
    let root = tempfile::tempdir().unwrap();
    let mut runtime = runtime();
    let node = runtime.node().as_str().to_owned();
    runtime.snapshot.ui_state.interface_language = Some(serde_json::json!("ko"));
    started_with(
        &mut runtime,
        root.path(),
        &[
            ("w1:p1", "s-1", true),  // a child at work
            ("w1:p2", "s-2", true),  // the operator's own, at work
            ("w1:p3", "s-3", true),  // a mission's Conductor, at work
            ("w1:p4", "s-4", false), // a child at rest
            ("w1:p6", "s-6", true),  // a child its holder kept
        ],
    );
    cut_on_device(&runtime, DEVICE, "w1:p5", "s-5");
    let device_pane = crate::address::scoped_pane_id(DEVICE, "w1:p5");

    let parent = actor(&node, "w1:p9", "s-9");
    let child = actor(&node, "w1:p1", "s-1");
    let own = actor(&node, "w1:p2", "s-2");
    let conductor = actor(&node, "w1:p3", "s-3");
    let resting = actor(&node, "w1:p4", "s-4");
    let kept = actor(&node, "w1:p6", "s-6");
    let device_child = actor(DEVICE, &device_pane, "s-5");
    registered(
        &mut runtime,
        vec![
            record("agent-9", &parent, None),
            record("agent-1", &child, Some("agent-9")),
            record("agent-2", &own, None),
            record("agent-3", &conductor, None),
            record("agent-4", &resting, Some("agent-9")),
            record("agent-6", &kept, Some("agent-9")),
            record_in("agent-5", &device_child, "w1:p5", Some("agent-3")),
        ],
    );
    let mut mission = crate::missions::tests::mission();
    mission.status = crate::missions::MissionStatus::Running;
    mission.conductor.actor = conductor.clone();
    mission.conductor.agent_id = Some("agent-3".into());
    runtime.missions.book.missions.push(mission);

    let healing: Vec<String> = ["w1:p1", "w1:p2", "w1:p3", "w1:p4"]
        .map(str::to_owned)
        .to_vec();
    heal(&mut runtime, &node, &healing, 1_000);
    heal(&mut runtime, DEVICE, &["w1:p5".to_owned()], 1_000);
    // The holder kept its agent: it reports with no heal behind it.
    runtime.hook_after_heal(&node, "w1:p6", false);
    assert_eq!(
        runtime.heal_letters_owed(),
        [
            "go-on:agent-1:1000",
            "go-on:agent-3:1000",
            "go-on:agent-5:1000"
        ],
        "owed at the heal's start, before any agent reported"
    );
    {
        let facts = runtime.hook_facts.lock().unwrap();
        assert!(
            !facts.cut_pending("w1:p2"),
            "the operator's own cut is spent"
        );
        assert!(
            !facts.cut_pending("w1:p6"),
            "a report with no heal ends the cut"
        );
    }
    assert!(
        due(&mut runtime).is_empty(),
        "no agent is back in its pane yet"
    );

    for actor in [&child, &own, &parent] {
        observe(&mut runtime, actor);
    }
    let line = "끊겼던 일을 이어서 하세요.".to_owned();
    assert_eq!(due(&mut runtime), [("w1:p1".to_owned(), line.clone())]);
    assert_eq!(
        due(&mut runtime),
        [("w1:p1".to_owned(), line.clone())],
        "a line the ledger did not admit is due again"
    );
    assert_eq!(admit(&mut runtime), [("w1:p1".to_owned(), line.clone())]);

    for actor in [&conductor, &device_child] {
        observe(&mut runtime, actor);
    }
    // The Conductor's one child reported after its resume, so its count
    // goes too; the child at rest is still healing, so its parent's waits.
    runtime.hook_after_heal(DEVICE, "w1:p5", true);
    assert_eq!(
        admit(&mut runtime),
        [
            (
                "w1:p3".to_owned(),
                format!("되살림: 1명 · agent {device_pane}")
            ),
            ("w1:p3".to_owned(), line.clone()),
            (device_pane.clone(), line),
        ]
    );
    assert!(runtime.heal_letters_owed().is_empty());
    runtime.note_healing(&node, &[], 2_000);
    assert_eq!(
        admit(&mut runtime),
        [(
            "w1:p9".to_owned(),
            "되살림: 2명 · agent w1:p1, agent w1:p4".to_owned()
        )]
    );
    assert!(admit(&mut runtime).is_empty(), "once per heal");
}

/// B17: a second cut of the same conversation is a new line, not the first
/// one again.
#[test]
fn a_second_cut_of_the_same_conversation_is_told_again() {
    let root = tempfile::tempdir().unwrap();
    let mut runtime = runtime();
    let node = runtime.node().as_str().to_owned();
    let child = actor(&node, "w1:p1", "s-1");
    registered(
        &mut runtime,
        vec![record("agent-1", &child, Some("agent-9"))],
    );
    observe(&mut runtime, &child);

    started_with(&mut runtime, root.path(), &[("w1:p1", "s-1", true)]);
    heal(&mut runtime, &node, &["w1:p1".to_owned()], 1_000);
    assert_eq!(runtime.heal_letters_owed(), ["go-on:agent-1:1000"]);
    admit(&mut runtime);
    runtime.note_healing(&node, &[], 2_000);

    started_with(&mut runtime, root.path(), &[("w1:p1", "s-1", true)]);
    heal(&mut runtime, &node, &["w1:p1".to_owned()], 50_000);
    assert_eq!(runtime.heal_letters_owed(), ["go-on:agent-1:50000"]);
}

/// B17, B20: two devices each bring back more agents at work than one
/// machine's holders, and every one is owed its line: the bound is each
/// machine's, never one for the whole core.
#[test]
fn every_device_owes_its_own_agents_their_line() {
    let mut runtime = runtime();
    let mut records = Vec::new();
    let panes = hide_kit::panes::HOLDER_CAP + 2;
    for device in ["mini", "studio"] {
        for at in 0..panes {
            let pane = format!("w1:p{at}");
            cut_on_device(&runtime, device, &pane, "s");
            let scoped = crate::address::scoped_pane_id(device, &pane);
            let actor = actor(device, &scoped, "s");
            records.push(record_in(
                &format!("{device}-{at}"),
                &actor,
                &pane,
                Some("agent-9"),
            ));
        }
    }
    registered(&mut runtime, records);
    for device in ["mini", "studio"] {
        let healing: Vec<String> = (0..panes).map(|at| format!("w1:p{at}")).collect();
        heal(&mut runtime, device, &healing, 1_000);
    }
    assert_eq!(runtime.heal_letters_owed().len(), 2 * panes);
}

/// B17, B18: a line is owed to a registration, not to a pane. When the
/// child ends before its line could go and the operator's own agent takes
/// its pane, the new agent is typed nothing and the parent hears the child
/// could not be told.
#[test]
fn a_line_never_goes_to_another_agent_that_took_the_pane() {
    let root = tempfile::tempdir().unwrap();
    let mut runtime = runtime();
    let node = runtime.node().as_str().to_owned();
    let parent = actor(&node, "w1:p9", "s-9");
    let child = actor(&node, "w1:p1", "s-1");
    let taker = actor(&node, "w1:p1", "s-7");
    registered(
        &mut runtime,
        vec![
            record("agent-9", &parent, None),
            record("agent-1", &child, Some("agent-9")),
        ],
    );
    observe(&mut runtime, &parent);
    started_with(&mut runtime, root.path(), &[("w1:p1", "s-1", true)]);
    heal(&mut runtime, &node, &["w1:p1".to_owned()], 1_000);

    // The child's registration ends; the operator's own agent takes the pane.
    let mut ended = record("agent-1", &child, Some("agent-9"));
    ended.ended = true;
    registered(
        &mut runtime,
        vec![
            record("agent-9", &parent, None),
            ended,
            record("agent-7", &taker, None),
        ],
    );
    observe(&mut runtime, &taker);
    runtime.note_healing(&node, &[], 2_000);
    assert_eq!(
        admit(&mut runtime),
        [(
            "w1:p9".to_owned(),
            "Could not tell agent w1:p1 to carry on".to_owned()
        )]
    );
    assert!(runtime.heal_letters_owed().is_empty());
}

/// B18: a child its engine could not bring back is said to its parent by
/// name and left out of the count, unless it is a mission's worker, whose
/// Conductor is raised `worker_ended` already; a line to a parent not
/// reachable yet stays owed, whatever time passes.
#[test]
fn a_parent_hears_of_a_child_the_heal_could_not_bring_back() {
    let mut runtime = runtime();
    let node = runtime.node().as_str().to_owned();
    let parent = actor(&node, "w1:p9", "s-9");
    let child = actor(&node, "w1:p1", "s-1");
    let lost = actor(&node, "w1:p2", "s-2");
    let worker = actor(&node, "w1:p3", "s-3");
    registered(
        &mut runtime,
        vec![
            record("agent-9", &parent, None),
            record("agent-1", &child, Some("agent-9")),
            record("agent-2", &lost, Some("agent-9")),
            record("agent-3", &worker, Some("agent-9")),
        ],
    );
    runtime
        .missions
        .book
        .missions
        .push(mission_with_worker("agent-3"));
    let healing: Vec<String> = ["w1:p1", "w1:p2", "w1:p3"].map(str::to_owned).to_vec();
    heal(&mut runtime, &node, &healing, 1_000);
    runtime.heal_not_woken(&["agent-2".to_owned(), "agent-3".to_owned()]);
    observe(&mut runtime, &child);

    // The parent is not in its pane: nothing goes, nothing is dropped.
    runtime.note_healing(&node, &[], 2_000);
    assert!(admit(&mut runtime).is_empty());
    runtime.drive_heal_letters(1_000 + 24 * 60 * 60 * 1000);
    // One entry for the parent, with the child that came back and the one
    // that could not; the worker is its Conductor's `worker_ended`.
    let owed = runtime.heal_letters_owed();
    assert_eq!(owed.len(), 1, "{owed:?}");
    assert!(owed[0].starts_with("children:agent-9:") && owed[0].ends_with(":2"));
    observe(&mut runtime, &parent);
    assert_eq!(
        admit(&mut runtime),
        [(
            "w1:p9".to_owned(),
            "Resumed: 1 · agent w1:p1\nCould not wake agent w1:p2".to_owned()
        )]
    );
}

/// B2, B17, B18, PRD letters-missions-simplify D-24: the agent that took a
/// mission worker's or checker's pane over answers to the Conductor the one
/// before it answered to (`coordination::succeed` gives it the parent): the
/// worker at work is told to go on and is counted back in the Conductor's
/// one cell, and a checker its engine could not bring back is named there.
#[test]
fn a_mission_participants_successor_is_healed_as_its_conductors_child() {
    let root = tempfile::tempdir().unwrap();
    let mut runtime = runtime();
    let node = runtime.node().as_str().to_owned();
    started_with(
        &mut runtime,
        root.path(),
        &[("w1:p1", "s-18", true), ("w1:p7", "s-7", true)],
    );
    let conductor = actor(&node, "w1:p3", "s-3");
    let worker = actor(&node, "w1:p1", "s-18");
    let checker = actor(&node, "w1:p7", "s-7");
    // A worker and a checker the Conductor started, each followed in its
    // pane by a new conversation the Conductor never started.
    let mut ledger = crate::delivery::ledger::Ledger {
        next_id: 18,
        agents: vec![
            record("agent-3", &conductor, None),
            record("agent-1", &actor(&node, "w1:p1", "s-1"), Some("agent-3")),
            record("agent-5", &actor(&node, "w1:p7", "s-5"), Some("agent-3")),
        ],
        ..Default::default()
    };
    let successions = std::collections::BTreeMap::from([
        (
            "agent-1".to_owned(),
            crate::coordination::Succession {
                successor: record("", &worker, None),
            },
        ),
        (
            "agent-5".to_owned(),
            crate::coordination::Succession {
                successor: record("", &checker, None),
            },
        ),
    ]);
    assert_eq!(
        crate::coordination::succeed(
            &mut ledger,
            &successions,
            1,
            &crate::coordination::Held::default()
        ),
        [
            ("agent-1".to_owned(), "agent-18".to_owned()),
            ("agent-5".to_owned(), "agent-19".to_owned())
        ]
    );
    runtime.delivery_ledger = Ok(Arc::new(ledger));
    let mut mission = mission_with_worker("agent-18");
    mission.conductor.actor = conductor.clone();
    mission.conductor.agent_id = Some("agent-3".into());
    mission.nodes[0].criteria[0].checkers.push(
        serde_json::from_value(
            serde_json::json!({"worker": {"agent": "codex"}, "agent_id": "agent-19"}),
        )
        .unwrap(),
    );
    runtime.missions.book.missions.push(mission);

    let healing: Vec<String> = ["w1:p1", "w1:p7"].map(str::to_owned).to_vec();
    heal(&mut runtime, &node, &healing, 1_000);
    assert_eq!(
        runtime.heal_letters_owed(),
        ["go-on:agent-18:1000", "go-on:agent-19:1000"]
    );
    runtime.heal_not_woken(&["agent-19".to_owned()]);
    for actor in [&conductor, &worker] {
        observe(&mut runtime, actor);
    }
    runtime.hook_after_heal(&node, "w1:p1", true);
    assert_eq!(
        admit(&mut runtime),
        [
            (
                "w1:p3".to_owned(),
                "Resumed: 1 · agent w1:p1\nCould not wake agent w1:p7".to_owned()
            ),
            (
                "w1:p1".to_owned(),
                "Carry on with the work that was cut off.".to_owned()
            ),
        ]
    );
    assert!(runtime.heal_letters_owed().is_empty());
}

/// B17, B18: the resumed agent's reports can reach the core before its
/// session pass does: whoever comes first takes the engine's resume and
/// settles it in the same step, so the reports, the second of which says no
/// heal is behind it, and the pass after them leave the line and the
/// parent's count owed, once.
#[test]
fn a_resumed_agent_reporting_before_the_session_pass_is_still_told_once() {
    let root = tempfile::tempdir().unwrap();
    let mut runtime = runtime();
    let node = runtime.node().as_str().to_owned();
    let parent = actor(&node, "w1:p9", "s-9");
    let child = actor(&node, "w1:p1", "s-1");
    registered(
        &mut runtime,
        vec![
            record("agent-9", &parent, None),
            record("agent-1", &child, Some("agent-9")),
        ],
    );
    started_with(&mut runtime, root.path(), &[("w1:p1", "s-1", true)]);
    let fake = crate::engine::fake::FakeEngine::absent();
    let engine = fake.engine();
    fake.resumed("w1:p1");
    // Its two reports, as the hook route runs them.
    runtime.take_heal(&node, engine.as_ref(), 1_000);
    runtime.hook_after_heal(&node, "w1:p1", true);
    runtime.take_heal(&node, engine.as_ref(), 2_000);
    runtime.hook_after_heal(&node, "w1:p1", false);
    // The session pass, after both, reads nothing healing.
    runtime.take_heal(&node, engine.as_ref(), 3_000);
    runtime.note_healing(&node, &[], 3_000);
    observe(&mut runtime, &child);
    observe(&mut runtime, &parent);
    assert_eq!(
        admit(&mut runtime),
        [
            ("w1:p9".to_owned(), "Resumed: 1 · agent w1:p1".to_owned()),
            (
                "w1:p1".to_owned(),
                "Carry on with the work that was cut off.".to_owned()
            ),
        ]
    );
    assert!(admit(&mut runtime).is_empty(), "owed once");
}

/// B18: a parent's count waits for every child's outcome, not for the
/// child to show in its pane: one child reports after its resume, the
/// other shows in its pane and then its resume fails; the parent gets one
/// letter, the first counted back and the second not woken.
#[test]
fn a_parent_hears_once_every_child_has_an_outcome() {
    let mut runtime = runtime();
    let node = runtime.node().as_str().to_owned();
    let parent = actor(&node, "w1:p9", "s-9");
    let back = actor(&node, "w1:p1", "s-1");
    let failed = actor(&node, "w1:p2", "s-2");
    registered(
        &mut runtime,
        vec![
            record("agent-9", &parent, None),
            record("agent-1", &back, Some("agent-9")),
            record("agent-2", &failed, Some("agent-9")),
        ],
    );
    observe(&mut runtime, &parent);
    // The restore says both resumes, and the pass reads both healing.
    let fake = crate::engine::fake::FakeEngine::absent();
    let engine = fake.engine();
    fake.resumed("w1:p1");
    fake.resumed("w1:p2");
    runtime.take_heal(&node, engine.as_ref(), 1_000);
    let both = ["w1:p1".to_owned(), "w1:p2".to_owned()];
    runtime.note_healing(&node, &both, 1_000);
    // One reports; the other only shows in its pane, its resume not done.
    runtime.hook_after_heal(&node, "w1:p1", true);
    observe(&mut runtime, &back);
    observe(&mut runtime, &failed);
    runtime.note_healing(&node, &["w1:p2".to_owned()], 2_000);
    assert!(due(&mut runtime).is_empty(), "one child has no outcome yet");

    // Its resume fails: the pass ends its registration and the engine
    // names it healing no more.
    runtime.heal_not_woken(&["agent-2".to_owned()]);
    runtime.note_healing(&node, &[], 120_000);
    assert_eq!(
        admit(&mut runtime),
        [(
            "w1:p9".to_owned(),
            "Resumed: 1 · agent w1:p1\nCould not wake agent w1:p2".to_owned()
        )]
    );
    assert!(admit(&mut runtime).is_empty(), "once");
}

/// B17: a registration is owed one line to go on at a time. A second heal
/// while the first heal's line is still owed stays pending, its cut kept
/// even through a report with no heal behind it, and is owed, and goes,
/// once the first line is admitted.
#[test]
fn a_second_heal_waits_until_the_first_line_is_admitted() {
    let root = tempfile::tempdir().unwrap();
    let mut runtime = runtime();
    let node = runtime.node().as_str().to_owned();
    let parent = actor(&node, "w1:p9", "s-9");
    let child = actor(&node, "w1:p1", "s-1");
    let worker = record("agent-1", &child, Some("agent-9"));
    registered(
        &mut runtime,
        vec![record("agent-9", &parent, None), worker.clone()],
    );
    started_with(&mut runtime, root.path(), &[("w1:p1", "s-1", true)]);
    heal(&mut runtime, &node, &["w1:p1".to_owned()], 1_000);
    assert_eq!(runtime.heal_letters_owed(), ["go-on:agent-1:1000"]);

    // Cut again before its line went.
    started_with(&mut runtime, root.path(), &[("w1:p1", "s-1", true)]);
    heal(&mut runtime, &node, &["w1:p1".to_owned()], 5_000);
    runtime.hook_after_heal(&node, "w1:p1", false);
    assert_eq!(runtime.heal_pending(), ["w1:p1"]);
    assert_eq!(runtime.heal_letters_owed(), ["go-on:agent-1:1000"]);
    assert!(
        runtime.hook_facts.lock().unwrap().cut_pending("w1:p1"),
        "the cut is kept for the pending heal"
    );
    assert!(runtime.healing(&worker));

    observe(&mut runtime, &child);
    runtime.note_healing(&node, &[], 6_000);
    let line = (
        "w1:p1".to_owned(),
        "Carry on with the work that was cut off.".to_owned(),
    );
    assert_eq!(admit(&mut runtime), std::slice::from_ref(&line));
    assert_eq!(admit(&mut runtime), [line]);
    assert!(runtime.heal_pending().is_empty());
    assert!(!runtime.hook_facts.lock().unwrap().cut_pending("w1:p1"));
    // The parent, away, is still owed its count.
    let owed = runtime.heal_letters_owed();
    assert_eq!(owed.len(), 1, "{owed:?}");
    assert!(owed[0].starts_with("children:agent-9:") && owed[0].ends_with(":1"));
}

/// B17, B18: a pending heal is about the agent it was cut for. When that
/// agent ends and another takes the pane before the line could be owed,
/// the newcomer gets nothing and the parent hears the cut one could not be
/// told, once.
#[test]
fn a_pending_heal_never_tells_the_agent_that_took_the_pane_next() {
    let root = tempfile::tempdir().unwrap();
    let mut runtime = runtime();
    let node = runtime.node().as_str().to_owned();
    let parent = actor(&node, "w1:p9", "s-9");
    let cut = actor(&node, "w1:p1", "s-1");
    let next = actor(&node, "w1:p1", "s-2");
    registered(
        &mut runtime,
        vec![
            record("agent-9", &parent, None),
            record("agent-1", &cut, Some("agent-9")),
        ],
    );
    started_with(&mut runtime, root.path(), &[("w1:p1", "s-1", true)]);
    heal(&mut runtime, &node, &["w1:p1".to_owned()], 1_000);
    started_with(&mut runtime, root.path(), &[("w1:p1", "s-1", true)]);
    heal(&mut runtime, &node, &["w1:p1".to_owned()], 5_000);
    assert!(due(&mut runtime).is_empty());
    assert_eq!(runtime.heal_pending(), ["w1:p1"]);

    // The cut agent ends; another child registers in its pane.
    let mut ended = record("agent-1", &cut, Some("agent-9"));
    ended.ended = true;
    registered(
        &mut runtime,
        vec![
            record("agent-9", &parent, None),
            ended,
            record("agent-2", &next, Some("agent-9")),
        ],
    );
    observe(&mut runtime, &next);
    observe(&mut runtime, &parent);
    runtime.note_healing(&node, &[], 6_000);
    assert_eq!(
        admit(&mut runtime),
        [(
            "w1:p9".to_owned(),
            "Could not tell agent w1:p1 to carry on".to_owned()
        )]
    );
    assert!(runtime.heal_pending().is_empty());
    assert!(runtime.heal_letters_owed().is_empty());
    assert!(!runtime.hook_facts.lock().unwrap().cut_pending("w1:p1"));
}

/// B18: what a parent hears of its lost children is one entry for that
/// parent, however many fail while it cannot be reached, naming the first
/// and counting the rest; it ends with the parent.
#[test]
fn a_parent_away_owes_one_entry_for_all_its_lost_children() {
    let mut runtime = runtime();
    let node = runtime.node().as_str().to_owned();
    let parent = actor(&node, "w1:p9", "s-9");
    let children: Vec<AgentRecord> = (0..50)
        .map(|n| {
            let pane = format!("w2:p{n}");
            record(
                &format!("agent-{}", 100 + n),
                &actor(&node, &pane, &format!("s-{n}")),
                Some("agent-9"),
            )
        })
        .collect();
    let ids: Vec<String> = children.iter().map(|record| record.id.clone()).collect();
    let mut records = vec![record("agent-9", &parent, None)];
    records.extend(children);
    registered(&mut runtime, records.clone());
    runtime.heal_not_woken(&ids);
    assert!(due(&mut runtime).is_empty(), "the parent is away");
    let owed = runtime.heal_letters_owed();
    assert_eq!(owed.len(), 1, "{owed:?}");
    assert!(owed[0].starts_with("children:agent-9:") && owed[0].ends_with(":50"));

    observe(&mut runtime, &parent);
    let said = admit(&mut runtime);
    assert_eq!(said.len(), 1);
    assert!(
        said[0]
            .1
            .starts_with("Could not wake agent w2:p0, agent w2:p1")
    );
    assert!(said[0].1.ends_with("\nand 18 more"), "{:?}", said[0].1);
    assert!(runtime.heal_letters_owed().is_empty());

    // Owed again, then the parent ends: the entry goes with it.
    runtime.heal_not_woken(&ids[..2]);
    records[0].ended = true;
    registered(&mut runtime, records);
    assert!(due(&mut runtime).is_empty());
    assert!(runtime.heal_letters_owed().is_empty());
}

/// B19: a node's worker is healing while its engine names its pane so and
/// while its line is owed, and not after; a pane its engine still names
/// after the bound, its answer lost, is healing no more.
#[test]
fn a_worker_heals_while_its_engine_names_it_and_while_its_line_is_owed() {
    let root = tempfile::tempdir().unwrap();
    let mut runtime = runtime();
    let node = runtime.node().as_str().to_owned();
    let worker = record("agent-1", &actor(&node, "w1:p1", "s-1"), Some("agent-9"));
    let device_worker = record("agent-2", &actor(DEVICE, "w1:p1", "s-1"), Some("agent-9"));
    assert!(!runtime.healing(&worker));

    runtime.note_healing(&node, &["w1:p1".to_owned()], 0);
    assert!(runtime.healing(&worker));
    assert!(!runtime.healing(&device_worker), "another machine's pane");
    runtime.note_healing(DEVICE, &["w1:p1".to_owned()], 0);
    assert!(runtime.healing(&device_worker));
    runtime.note_healing(DEVICE, &["w1:p1".to_owned()], 10 * 60 * 1000);
    assert!(
        runtime.healing(&device_worker),
        "the clock runs from the first read"
    );
    runtime.drive_heal_letters(10 * 60 * 1000 + 1);
    assert!(!runtime.healing(&device_worker));
    runtime.note_healing(DEVICE, &["w1:p1".to_owned()], 10 * 60 * 1000 + 2);
    assert!(
        !runtime.healing(&device_worker),
        "the same naming is not new"
    );

    // Its heal is over, but it is still owed its line.
    runtime.note_healing(&node, &[], 1);
    registered(&mut runtime, vec![worker.clone()]);
    started_with(&mut runtime, root.path(), &[("w1:p1", "s-1", true)]);
    heal(&mut runtime, &node, &["w1:p1".to_owned()], 2);
    runtime.note_healing(&node, &[], 3);
    assert!(runtime.healing(&worker));
    observe(&mut runtime, &worker.actor);
    assert_eq!(admit(&mut runtime).len(), 1);
    assert!(!runtime.healing(&worker));
}

/// B17, B30: the line is a news cell of the resumed agent's registration.
/// One refused for room stays owed and lands once there is room, under the
/// same subject and revision; once posted it is settled and never posted
/// again.
#[test]
fn a_line_stays_owed_until_its_cell_is_posted() {
    let root = tempfile::tempdir().unwrap();
    let node = crate::node::TEST_NODE;
    let registered_as = |id: &str, pane: &str, session: &str, parent: Option<&str>| {
        let mut actor = actor(node, pane, session);
        actor.name = id.to_owned();
        actor.session = crate::engine::tokens::session_digest(session);
        AgentRecord {
            session: session.into(),
            name: Some(id.into()),
            ..record(id, &actor, parent)
        }
    };
    let ledger = crate::delivery::ledger::Ledger {
        agents: vec![
            registered_as("agent-9", "w1:p9", "s-9", None),
            registered_as("agent-1", "w1:p1", "s-1", Some("agent-9")),
        ],
        next_id: 10,
        ..Default::default()
    };
    let go_on = |runtime: &Runtime| -> Vec<String> {
        let mut owed = runtime.heal_letters_owed();
        owed.retain(|key| key.starts_with("go-on:"));
        owed
    };
    let mut runtime = super::runtime();
    runtime.publish_delivery(Arc::new(ledger), true);
    // The child is back in its pane, as the session sync sees it.
    let observed: crate::sidebar::SessionSnapshotPayload =
        serde_json::from_value(serde_json::json!({"agents":[
            {"id":"agent-1","pane_id":"w1:p1","agent":"claude","agent_status":"idle",
             "state_change_seq":1,
             "lineage_session":crate::engine::tokens::session_digest("s-1")},
        ]}))
        .unwrap();
    runtime.observe_delivery_laid(node, &observed, None, None);
    let child = runtime.delivery_observations["w1:p1"].actor.clone();
    started_with(&mut runtime, root.path(), &[("w1:p1", "s-1", true)]);
    heal(&mut runtime, node, &["w1:p1".to_owned()], 1_000);
    assert_eq!(go_on(&runtime), ["go-on:agent-1:1000"]);
    // No room for one more cell: the line stays owed.
    let mut filled = 0;
    while runtime
        .post_status(&child, format!("letter:{filled}"), "ended".into(), true, 1)
        .is_ok()
    {
        filled += 1;
        assert!(filled <= 4_096, "the cells are capped");
    }
    runtime.drive_heal_letters(1_500);
    assert_eq!(go_on(&runtime), ["go-on:agent-1:1000"], "refused for room");
    runtime.retract_status("letter:0");
    runtime.drive_heal_letters(2_000);
    assert!(go_on(&runtime).is_empty(), "posted, it is settled");
    let ledger = runtime.delivery_state().ok();
    let heal_cells = |runtime: &mut Runtime| -> Vec<(String, u64)> {
        runtime
            .take_status_of("agent-1", ledger.as_deref(), None)
            .into_iter()
            .filter(|cell| cell.subject.starts_with("heal:"))
            .map(|cell| (cell.subject, cell.revision))
            .collect()
    };
    let mut given = Vec::new();
    for _ in 0..(filled / 64 + 2) {
        given.extend(heal_cells(&mut runtime));
    }
    assert_eq!(given, [("heal:go-on:agent-1".to_owned(), 1_000)]);
    runtime.drive_heal_letters(3_000);
    assert!(heal_cells(&mut runtime).is_empty(), "posted once");
}

/// B18, B30: each batch of a parent's lost children is a news cell of its
/// own for the parent: once the first was posted, the next children lost
/// make another, and the parent is given both.
#[test]
fn a_parent_hears_each_batch_of_lost_children_as_a_cell() {
    let node = crate::node::TEST_NODE;
    let registered_as = |id: &str, pane: &str, session: &str, parent: Option<&str>| {
        let mut actor = actor(node, pane, session);
        actor.name = id.to_owned();
        actor.session = crate::engine::tokens::session_digest(session);
        AgentRecord {
            session: session.into(),
            name: Some(id.into()),
            ..record(id, &actor, parent)
        }
    };
    let ledger = crate::delivery::ledger::Ledger {
        agents: vec![
            registered_as("agent-9", "w1:p9", "s-9", None),
            registered_as("agent-1", "w1:p1", "s-1", Some("agent-9")),
            registered_as("agent-2", "w1:p2", "s-2", Some("agent-9")),
        ],
        next_id: 10,
        ..Default::default()
    };
    let mut runtime = super::runtime();
    runtime.publish_delivery(Arc::new(ledger), true);
    // The parent is in its pane.
    let observed: crate::sidebar::SessionSnapshotPayload =
        serde_json::from_value(serde_json::json!({"agents":[
            {"id":"agent-9","pane_id":"w1:p9","agent":"claude","agent_status":"idle",
             "state_change_seq":1,
             "lineage_session":crate::engine::tokens::session_digest("s-9")},
        ]}))
        .unwrap();
    runtime.observe_delivery_laid(node, &observed, None, None);
    for (n, child) in ["agent-1", "agent-2"].into_iter().enumerate() {
        runtime.heal_not_woken(&[child.to_owned()]);
        runtime.drive_heal_letters(1_000 * (n as u64 + 1));
        assert!(runtime.heal_letters_owed().is_empty(), "batch {n} posted");
    }
    let ledger = runtime.delivery_state().ok();
    let given = runtime.take_status_of("agent-9", ledger.as_deref(), None);
    assert_eq!(given.len(), 2, "{given:?}");
    assert_ne!(
        given[0].subject, given[1].subject,
        "a new batch is a new cell"
    );
    let mut lines = given
        .iter()
        .map(|cell| cell.line.as_str())
        .collect::<Vec<_>>();
    lines.sort_unstable();
    assert_eq!(lines, ["Could not wake agent-1", "Could not wake agent-2"]);
}

/// Review of #4140 (S2): a device's publish whose engine says two resumes
/// and whose read names one of those agents not resumed settles the resumes
/// into their parent's count before the read ends that registration, as this
/// machine's publish does: the parent hears one count, the child that came
/// back and the one that could not be woken. Settled the other way round,
/// the one not woken was told alone and then joined the count as said, which
/// never settled again.
#[test]
fn a_device_child_not_resumed_in_its_resumes_publish_is_counted_with_its_parent() {
    let mut runtime = runtime();
    let node = runtime.node().as_str().to_owned();
    runtime.snapshot.ui_state.device_registrations = vec![crate::model::DeviceRegistration {
        id: DEVICE.into(),
        label: "Mini".into(),
        origin: crate::model::LinkOrigin::Dialed {
            ssh_alias: DEVICE.into(),
            naming: crate::model::DeviceNaming::Named,
        },
        host_consent: None,
    }];
    let parent = actor(&node, "w1:p9", "s-9");
    let lost = actor(
        DEVICE,
        &crate::address::scoped_pane_id(DEVICE, "w1:p5"),
        "s-5",
    );
    let back = actor(
        DEVICE,
        &crate::address::scoped_pane_id(DEVICE, "w1:p6"),
        "s-6",
    );
    registered(
        &mut runtime,
        vec![
            record("agent-9", &parent, None),
            record_in("agent-5", &lost, "w1:p5", Some("agent-9")),
            record_in("agent-6", &back, "w1:p6", Some("agent-9")),
        ],
    );
    observe(&mut runtime, &parent);
    let fake = crate::engine::fake::FakeEngine::absent();
    let engine = fake.engine();
    fake.resumed("w1:p5");
    fake.resumed("w1:p6");
    let mut read: crate::sidebar::SessionSnapshotPayload =
        serde_json::from_value(serde_json::json!({
            "panes": [{"pane_id": "w1:p5"}, {"pane_id": "w1:p6"}], "agents": [],
        }))
        .unwrap();
    read.panes[0].no_agent = Some(crate::session_sync::NoAgent::NotResumed(
        crate::session_sync::NotResumed {
            pane_id: "w1:p5".into(),
            agent: "claude-code".into(),
            session: None,
            why: "its resume could not be typed (fixture)".into(),
        },
    ));
    let healing = ["w1:p6".to_owned()];
    let _ = runtime.device_session_pass(
        DEVICE,
        engine.as_ref(),
        &mut read,
        None,
        &healing,
        None,
        1_000,
    );
    assert_eq!(
        runtime
            .delivery_registrations_gone()
            .into_iter()
            .map(|(id, reason)| (id, reason.reason()))
            .collect::<Vec<_>>(),
        [("agent-5".to_owned(), "agent_not_resumed")]
    );
    assert!(due(&mut runtime).is_empty(), "one child has no outcome yet");
    // The other comes back.
    runtime.hook_after_heal(DEVICE, "w1:p6", true);
    observe(&mut runtime, &back);
    runtime.note_healing(DEVICE, &[], 120_000);
    let told = admit(&mut runtime);
    assert_eq!(told.len(), 1, "one count: {told:?}");
    assert_eq!(told[0].0, "w1:p9");
    assert!(
        told[0].1.starts_with("Resumed: 1") && told[0].1.contains("Could not wake"),
        "{}",
        told[0].1
    );
}

/// with-hide/hide#4435: a child whose shell ended before it rested, its pane
/// holding it for a Retry, reads closed and its parent is told once that it
/// could not be woken. Retry says one more resume of the same registration:
/// the parent hears it came back, and the child gets the one line to go on it
/// was owed since the cut.
#[test]
fn a_child_its_pane_holds_is_told_not_woken_once_and_back_after_retry() {
    let root = tempfile::tempdir().unwrap();
    let mut runtime = runtime();
    let node = runtime.node().as_str().to_owned();
    let parent = actor(&node, "w1:p9", "s-9");
    let child = actor(&node, "w1:p1", "s-1");
    registered(
        &mut runtime,
        vec![
            record("agent-9", &parent, None),
            record("agent-1", &child, Some("agent-9")),
        ],
    );
    started_with(&mut runtime, root.path(), &[("w1:p1", "s-1", true)]);
    heal(&mut runtime, &node, &["w1:p1".to_owned()], 1_000);
    let read = |held: bool, other: &str| {
        let mut read: crate::sidebar::SessionSnapshotPayload =
            serde_json::from_value(serde_json::json!({
                "panes": [{"pane_id": "w1:p1"}, {"pane_id": "w1:p9"}, {"pane_id": other}],
                "agents": [{"id": "w1:p9", "pane_id": "w1:p9", "agent": "claude",
                    "agent_status": "idle", "state_change_seq": 1, "lineage_session": "s-9"}],
            }))
            .unwrap();
        read.panes[0].no_agent = held.then(|| {
            crate::session_sync::NoAgent::Kept(crate::session_sync::NotResumed {
                pane_id: "w1:p1".into(),
                agent: "claude-code".into(),
                session: None,
                why: "the pane's shell ended (fixture)".into(),
            })
        });
        read
    };
    let life = |runtime: &Runtime| super::closed_registrations::life_of(runtime, "agent-1");
    // The shell ends; a read of another pane's change after it says nothing new.
    for other in ["w1:p2", "w1:p3"] {
        runtime.note_healing(&node, &[], 2_000);
        runtime.observe_delivery_laid(&node, &read(true, other), Some("scope"), None);
        assert!(runtime.delivery_registrations_gone().is_empty());
        assert_eq!(life(&runtime), crate::delivery::answer::Runtime::Closed);
        // What a mission's and a plan's cap leave out, and a mission reads as
        // no worker, as for an agent closed for Reopen closed.
        assert!(runtime.closed_registration_ids().contains("agent-1"));
        let told = admit(&mut runtime);
        if other == "w1:p2" {
            assert_eq!(told.len(), 1, "{told:?}");
            assert_eq!(told[0].0, "w1:p9");
            assert!(told[0].1.starts_with("Could not wake"), "{}", told[0].1);
        } else {
            assert!(told.is_empty(), "told once: {told:?}");
        }
    }

    heal(&mut runtime, &node, &["w1:p1".to_owned()], 3_000);
    runtime.observe_delivery_laid(&node, &read(false, "w1:p3"), Some("scope"), None);
    assert_eq!(life(&runtime), crate::delivery::answer::Runtime::Running);
    assert!(runtime.closed_registration_ids().is_empty());
    runtime.hook_after_heal(&node, "w1:p1", true);
    observe(&mut runtime, &child);
    let mut told = admit(&mut runtime);
    told.sort();
    assert_eq!(told.len(), 2, "{told:?}");
    assert_eq!(
        told[0],
        (
            "w1:p1".to_owned(),
            "Carry on with the work that was cut off.".to_owned()
        )
    );
    assert!(told[1].1.starts_with("Resumed: 1"), "{}", told[1].1);
}

/// A core on the state folder `state`: a parent and its children, registered
/// on this machine as `agent-9` and `agent-1`, `agent-2`, in the ledger that
/// folder keeps.
struct Core {
    runtime: Arc<std::sync::Mutex<Runtime>>,
    store: Option<crate::delivery::worker::Worker>,
}

impl Core {
    /// Starts one, as a daemon started on that folder does.
    fn start(state: &std::path::Path) -> Self {
        let mut core = Self::start_without_its_store(state);
        let (worker, client) = crate::delivery::worker::Worker::spawn(
            Arc::downgrade(&core.runtime),
            crate::handle::ChangeNotifier::noop(),
            hide_kit::layout::delivery_store(state),
        )
        .unwrap();
        core.now().install_delivery_client(client);
        core.store = Some(worker);
        core
    }

    /// One that reads the ledger and never writes it.
    fn start_without_its_store(state: &std::path::Path) -> Self {
        let registered_as = |id: &str, pane: &str, session: &str, parent: Option<&str>| {
            let mut actor = actor(crate::node::TEST_NODE, pane, session);
            actor.name = id.to_owned();
            actor.session = crate::engine::tokens::session_digest(session);
            AgentRecord {
                session: session.into(),
                name: Some(id.into()),
                ..record(id, &actor, parent)
            }
        };
        change_ledger(state, |ledger| {
            if ledger.agents.is_empty() {
                ledger.agents = vec![
                    registered_as("agent-9", "w1:p9", "s-9", None),
                    registered_as("agent-1", "w1:p1", "s-1", Some("agent-9")),
                    registered_as("agent-2", "w1:p2", "s-2", Some("agent-9")),
                ];
                ledger.next_id = 10;
            }
        });
        let mut runtime = super::agent_sleep::restarted_on(&state.join("core-state.json"));
        let listed = |id: &str, pane: &str, session: &str| {
            serde_json::json!({"id": id, "pane_id": pane, "agent": "claude",
                "agent_status": "idle", "state_change_seq": 1,
                "lineage_session": crate::engine::tokens::session_digest(session)})
        };
        let observed: crate::sidebar::SessionSnapshotPayload =
            serde_json::from_value(serde_json::json!({"agents": [
                listed("agent-9", "w1:p9", "s-9"),
                listed("agent-1", "w1:p1", "s-1"),
                listed("agent-2", "w1:p2", "s-2"),
            ]}))
            .unwrap();
        runtime.observe_delivery_laid(crate::node::TEST_NODE, &observed, None, None);
        Self {
            runtime: Arc::new(std::sync::Mutex::new(runtime)),
            store: None,
        }
    }

    fn now(&self) -> std::sync::MutexGuard<'_, Runtime> {
        self.runtime.lock().unwrap()
    }

    /// The coordinator's tick, for what is owed.
    fn tick(&self, now: u64) {
        let mut runtime = self.now();
        runtime.drive_heal_letters(now);
        runtime.save_owed_notices();
    }

    /// What `recipient` is given at its next turn.
    fn given(&self, recipient: &str) -> Vec<String> {
        let mut runtime = self.now();
        let ledger = runtime.delivery_state().ok();
        runtime
            .take_status_of(recipient, ledger.as_deref(), None)
            .into_iter()
            .map(|cell| cell.line)
            .collect()
    }

    /// Stops the core once its ledger holds what it owes.
    fn stop(self) {
        super::wait_for("the ledger keeps what is owed", || {
            let runtime = self.now();
            runtime
                .delivery_state()
                .is_ok_and(|ledger| ledger.owed_notices == runtime.owed_notices(&ledger))
        });
        drop(self.store);
    }
}

/// A state folder only this account reads, as the ledger asks of it.
fn state_folder(root: &std::path::Path) -> std::path::PathBuf {
    let state = root.join("state");
    hide_platform::fs::private::create_dir_all(&state).unwrap();
    state
}

/// Changes the ledger of the state folder `state` with no core on it.
fn change_ledger(
    state: &std::path::Path,
    change: impl FnOnce(&mut crate::delivery::ledger::Ledger),
) {
    let path = hide_kit::layout::delivery_store(state);
    let (mut store, held, _) = crate::delivery::store::LedgerStore::open(&path).unwrap();
    let mut changed = held.clone();
    change(&mut changed);
    store.write(&held, &changed).unwrap();
}

const REFUSED_REPORT: &str = "Hide could not send mission mission-1's result report";

/// Posts the news of a mission's refused report to `agent-9`.
fn post_refused_report(core: &Core) {
    let mut runtime = core.now();
    let conductor = runtime.delivery_observations["w1:p9"].actor.clone();
    let subject = "mission-report:mission-1".into();
    runtime
        .post_status(&conductor, subject, REFUSED_REPORT.into(), true, 7)
        .unwrap();
}

/// with-hide/hide#4380: Hide restarts again before the healed agent's next
/// turn. The line that tells it to go on is still given, once: without it the
/// agent sits at its prompt with its work cut off.
#[test]
fn a_line_to_go_on_outlives_a_second_restart_and_is_given_once() {
    let root = tempfile::tempdir().unwrap();
    let state = state_folder(root.path());
    let core = Core::start(&state);
    started_with(&mut core.now(), &state, &[("w1:p1", "s-1", true)]);
    let node = crate::node::TEST_NODE;
    heal(&mut core.now(), node, &["w1:p1".to_owned()], 1_000);
    core.tick(1_500);
    core.stop();

    let core = Core::start(&state);
    core.tick(2_000);
    let lines = core.given("agent-1");
    assert_eq!(lines, ["Carry on with the work that was cut off."]);
    core.tick(2_500);
    core.stop();

    let core = Core::start(&state);
    core.tick(3_000);
    assert!(core.given("agent-1").is_empty(), "given once");
}

/// The same for a parent whose count still waits: one child could not be
/// brought back and the other is on its way as Hide restarts again. The
/// parent hears of both once the engine was read, and not before, since only
/// the engine knows whether the other is still being brought back.
#[test]
fn a_parents_count_outlives_a_second_restart() {
    let root = tempfile::tempdir().unwrap();
    let state = state_folder(root.path());
    let node = crate::node::TEST_NODE;
    let core = Core::start(&state);
    let panes = ["w1:p1".to_owned(), "w1:p2".to_owned()];
    heal(&mut core.now(), node, &panes, 1_000);
    core.now().heal_not_woken(&["agent-1".to_owned()]);
    core.tick(1_500);
    assert!(core.given("agent-9").is_empty(), "one is on its way");
    core.stop();

    let core = Core::start(&state);
    core.tick(2_000);
    assert!(core.given("agent-9").is_empty(), "the engine is not read");
    core.now().note_healing(node, &["w1:p2".to_owned()], 2_500);
    core.tick(2_500);
    assert!(core.given("agent-9").is_empty(), "still on its way");
    core.now().note_healing(node, &[], 3_000);
    core.tick(3_000);
    let lines = core.given("agent-9");
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(lines[0].contains("Resumed: 1 · agent-2"), "{lines:?}");
    assert!(lines[0].contains("Could not wake agent-1"), "{lines:?}");
}

/// A parent that ends while its count waits on a machine that does not
/// connect again leaves no count behind: nobody is left to hear it.
#[test]
fn a_count_goes_with_the_parent_that_ended() {
    let root = tempfile::tempdir().unwrap();
    let state = state_folder(root.path());
    let core = Core::start(&state);
    heal(
        &mut core.now(),
        crate::node::TEST_NODE,
        &["w1:p1".to_owned()],
        1_000,
    );
    core.tick(1_500);
    core.stop();
    change_ledger(&state, |ledger| {
        assert!(ledger.owed_notices.counts.contains_key("agent-9"));
        let parent = ledger
            .agents
            .iter_mut()
            .find(|record| record.id == "agent-9");
        parent.expect("the parent").ended = true;
    });

    let core = Core::start(&state);
    core.tick(2_000);
    core.stop();
    change_ledger(&state, |ledger| {
        assert!(ledger.owed_notices.counts.is_empty());
    });
}

/// News Hide posted once for a fact it does not judge again, such as a
/// mission's report it could not send, is kept until its receiver has it. A
/// core that dies before it could write that the receiver has it gives it
/// once more, rather than lose it.
#[test]
fn news_not_given_yet_outlives_a_restart() {
    let root = tempfile::tempdir().unwrap();
    let state = state_folder(root.path());
    let core = Core::start(&state);
    post_refused_report(&core);
    core.tick(1_500);
    core.stop();

    let core = Core::start_without_its_store(&state);
    assert_eq!(core.given("agent-9"), [REFUSED_REPORT]);
    drop(core);

    let core = Core::start(&state);
    assert_eq!(core.given("agent-9"), [REFUSED_REPORT]);
    core.stop();

    let core = Core::start(&state);
    assert!(core.given("agent-9").is_empty(), "given and kept as given");
}

/// A build that does not know the owed notices leaves them in the ledger's
/// row until it writes that row. The ones whose receiver ended under it are
/// dropped when they are read back, from the ledger too.
#[test]
fn news_an_older_build_left_goes_with_the_agent_that_ended_meanwhile() {
    let root = tempfile::tempdir().unwrap();
    let state = state_folder(root.path());
    let core = Core::start(&state);
    post_refused_report(&core);
    core.tick(1_500);
    core.stop();
    change_ledger(&state, |ledger| {
        assert!(ledger.owed_notices.news.contains_key("agent-9"));
        let receiver = ledger
            .agents
            .iter_mut()
            .find(|record| record.id == "agent-9");
        receiver.expect("the receiver").ended = true;
    });

    let core = Core::start(&state);
    assert!(core.given("agent-9").is_empty());
    core.tick(2_000);
    core.stop();
    change_ledger(&state, |ledger| {
        assert!(ledger.owed_notices.is_empty(), "{:?}", ledger.owed_notices);
    });
}
