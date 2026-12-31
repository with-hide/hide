//! A Conductor's mission (PRD software-factory-conductor): the record its
//! `hide mission` commands keep, a plan that opens nothing, the spawns its plan
//! admits, the session that takes it over, the wakes its pull requests send
//! and the record going with an archived session.

use super::*;
use crate::delivery::{Actor, worker::Worker};
use crate::handle::ChangeNotifier;
use crate::mission_criteria::CriterionState;
use crate::missions::{
    AnswerFailure, MissionCommand, MissionStatus, Node, NodeState, NodeStatus, Strength, WaitingOn,
    WakeEvent,
};
use crate::model::{
    DetailItem, GithubProjectSnapshot, GithubSnapshot, PullRequestBadge, PullRequestChecks,
    PullRequestSnapshot, ReviewDecision,
};
use crate::runtime::delivery::tests::{authority, fixture};
use crate::runtime::missions::AnswerHold;
use crate::sidebar::SessionSnapshotPayload;
use serde_json::{Value, json};

#[path = "stills_tests.rs"]
mod still_owners;

#[path = "thread_conductor_tests.rs"]
mod thread_conductor;

pub(super) const PROJECT: &str = "/checkouts/fixture";

pub(super) struct Fixture {
    _root: tempfile::TempDir,
    pub(super) runtime: Arc<Mutex<Runtime>>,
    pub(super) conductor: Actor,
    _worker: Worker,
}

/// The machine a worker's folder is on, as a record asks it for the commit
/// the folder has out and which revisions hold it: `head`, and for each
/// commit in `held` the only revisions that do. Every other commit is held
/// by whatever is asked, as the work of a pull request on its way to main
/// is, and any other call is this machine's own.
pub(super) struct WorkFolder {
    head: Option<String>,
    held: Vec<(String, Vec<String>)>,
}

impl WorkFolder {
    pub(super) fn on(head: &str, held: &[(&str, &[&str])]) -> Self {
        Self {
            head: Some(head.into()),
            held: held
                .iter()
                .map(|(commit, by)| {
                    (
                        (*commit).to_owned(),
                        by.iter().map(|name| (*name).to_owned()).collect(),
                    )
                })
                .collect(),
        }
    }

    /// A folder whose machine cannot read it.
    fn unread() -> Self {
        Self {
            head: None,
            held: Vec::new(),
        }
    }
}

impl crate::node_access::NodeLink for WorkFolder {
    fn call(
        &self,
        call: hide_node_link::protocol::Call,
        timeout: Duration,
    ) -> Result<crate::node_access::LinkAnswer, crate::node_access::LinkError> {
        use hide_node_link::{git::GitCommand, protocol::Call};
        let answer = match &call {
            Call::Git {
                command: GitCommand::RefCommit { name },
                ..
            } => match name.as_str() {
                "HEAD" => self.head.clone(),
                // A branch stands for itself in `held`.
                branch => Some(branch.to_owned()),
            },
            Call::Git {
                command: GitCommand::CountCommits { base, head },
                ..
            } => {
                let apart = self
                    .held
                    .iter()
                    .any(|(commit, by)| commit == head && !by.contains(base));
                Some(if apart { "2" } else { "0" }.to_owned())
            }
            _ => {
                return crate::node_access::NodeLink::call(
                    &hide_node::Local::of_process(),
                    call,
                    timeout,
                );
            }
        };
        answer
            .map(|answer| crate::node_access::LinkAnswer::Parsed(json!(answer)))
            .ok_or_else(|| {
                crate::node_access::LinkError::NotConnected("the folder does not read".into())
            })
    }
}

/// The fixture's `sender` pane conducts in the project `/checkouts/fixture`.
pub(super) fn conducting() -> Fixture {
    let root = tempfile::tempdir().unwrap();
    let (runtime, conductor, _, path) = fixture(root.path());
    let (worker, client) =
        Worker::spawn(Arc::downgrade(&runtime), ChangeNotifier::noop(), path).unwrap();
    {
        let mut guard = runtime.lock().unwrap();
        guard.install_delivery_client(client);
        guard.use_own_node(Arc::new(WorkFolder::on(HEAD, &[])));
        guard
            .worktree_catalog
            .projects
            .push(crate::model::ProjectWorktreesSnapshot {
                root_path: PROJECT.into(),
                ..Default::default()
            });
    }
    Fixture {
        _root: root,
        runtime,
        conductor,
        _worker: worker,
    }
}

pub(super) fn command(
    runtime: &mut Runtime,
    pane: &str,
    command: Value,
) -> Result<(Value, bool), String> {
    let actor = Actor {
        pane_id: pane.into(),
        name: pane.into(),
        kind: "codex".into(),
        device_id: crate::node::TEST_NODE.into(),
        session: None,
    };
    let command: MissionCommand = serde_json::from_value(command).unwrap();
    let answer = runtime.mission_command(
        crate::node::TEST_NODE,
        pane,
        &authority(&actor).context,
        command,
    );
    // Whatever the command changed, each mission's blueprint copy reads back
    // from its file as the core keeps it (ADR 0067): only a plan writes a
    // line's definition, so a run's lines never drift from it.
    for mission in &runtime.missions.book.missions {
        let bytes = crate::missions::encode_mission(mission).unwrap();
        let read = crate::missions::decode(&bytes)
            .unwrap()
            .book
            .missions
            .remove(0);
        assert_eq!(read.blueprint, mission.blueprint, "{}", mission.id);
    }
    answer
}

fn plan() -> Value {
    json!({"op": "plan", "plan": {"nodes": [
        {"key": "cause", "title": "Find the cause", "kind": "research", "criteria": ["it works"]},
        {"key": "fix", "title": "Fix it", "kind": "change", "criteria": ["it works"], "delivery": "pr", "depends_on": ["cause"]},
    ]}})
}

/// The mission as one made before node criteria (D-19): for a test of
/// another rule, whose nodes and close the criteria gate does not hold.
fn without_gate(runtime: &mut Runtime) {
    for mission in &mut runtime.missions.book.missions {
        mission.exempt = true;
    }
}

fn spawn(machine: Option<&str>, intent: &str, brief: Option<&str>) -> crate::delivery::Command {
    crate::delivery::Command::Agents {
        command: crate::coordination::Command::Spawn {
            pick: None,
            parent: Some("here".into()),
            machine: machine.map(str::to_owned),
            name: "worker".into(),
            intent: intent.into(),
            kind: "codex".into(),
            repo: Some(PROJECT.into()),
            branch: Some("cause".into()),
            path: None,
            args: Vec::new(),
            launch: Default::default(),
            task: None,
            brief: brief.map(str::to_owned),
            mission: None,
            plan_node: None,
            plan: None,
            beside: false,
            group: None,
            profile: None,
        },
    }
}

/// The node `cause`'s worker, started on its brief.
fn prepare_spawn(
    runtime: &mut Runtime,
    conductor: &Actor,
    machine: Option<&str>,
) -> Result<(), String> {
    prepare_spawn_of(
        runtime,
        conductor,
        machine,
        "mission-1:cause",
        Some("Find the cause."),
    )
}

fn prepare_spawn_of(
    runtime: &mut Runtime,
    conductor: &Actor,
    machine: Option<&str>,
    intent: &str,
    brief: Option<&str>,
) -> Result<(), String> {
    runtime
        .prepare_delivery(
            crate::node::TEST_NODE,
            &conductor.pane_id,
            &authority(conductor).context,
            None,
            spawn(machine, intent, brief),
        )
        .map(drop)
}

/// A mission node's worker starts on its brief, or it would stand at an
/// empty prompt until a person typed, because a letter cannot wake a
/// session before its first turn: a spawn under a node's intent without a
/// brief is refused, while a worker under another intent (a reviewer) and a
/// spawn outside any mission are taken as before.
#[test]
fn a_mission_nodes_worker_is_refused_without_its_brief() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    let conductor = fixture.conductor.clone();
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Fix the bug", "cap": 3}),
    )
    .unwrap();
    command(&mut runtime, "sender", plan()).unwrap();
    command(&mut runtime, "sender", json!({"op": "start"})).unwrap();
    assert_eq!(
        prepare_spawn_of(&mut runtime, &conductor, None, "mission-1:cause", None).unwrap_err(),
        "mission_brief_missing"
    );
    assert_eq!(
        prepare_spawn_of(&mut runtime, &conductor, None, "mission-1:fix", None).unwrap_err(),
        "mission_brief_missing"
    );
    prepare_spawn_of(
        &mut runtime,
        &conductor,
        None,
        "mission-1:cause",
        Some("Find it."),
    )
    .unwrap();
    // Not a node of the plan: a reviewer the Conductor names its own way.
    prepare_spawn_of(&mut runtime, &conductor, None, "mission-1:review-fix", None).unwrap();
    prepare_spawn_of(&mut runtime, &conductor, None, "plain", None).unwrap();
}

/// A Conductor's spawn while its mission is open is the mission's worker or
/// checker, the Conductor's own child: one with no parent stood in the
/// operator's list as work they had started (a verifier spawned without
/// `--parent` showed as a loose Working row), so it is refused with what to
/// do, and the same spawn with its parent is taken.
#[test]
fn a_conductors_spawn_without_a_parent_is_refused_while_its_mission_is_open() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    let conductor = fixture.conductor.clone();
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Fix the bug", "cap": 3}),
    )
    .unwrap();
    command(&mut runtime, "sender", plan()).unwrap();
    command(&mut runtime, "sender", json!({"op": "start"})).unwrap();
    for intent in ["mission-1:cause", "mission-1:cause:verify"] {
        let mut parentless = spawn(None, intent, Some("Check it."));
        if let crate::delivery::Command::Agents {
            command: crate::coordination::Command::Spawn { parent, .. },
        } = &mut parentless
        {
            *parent = None;
        }
        let refused = runtime
            .prepare_delivery(
                crate::node::TEST_NODE,
                &conductor.pane_id,
                &authority(&conductor).context,
                None,
                parentless,
            )
            .map(drop)
            .unwrap_err();
        assert_eq!(refused, "mission_spawn_parent_required", "{intent}");
    }
    prepare_spawn_of(
        &mut runtime,
        &conductor,
        None,
        "mission-1:cause:verify",
        Some("Check it."),
    )
    .unwrap();
}

/// A mission's view counts a start whose run holds the start line as its
/// admission counts it, from the moment the run names it to the moment it
/// lets the line go, and then by the wait it handed over to.
#[test]
fn a_missions_view_counts_a_running_start_as_its_admission_does() {
    let _turn = crate::coordination::SPAWN_TURN
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    let (created, _) = command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Fix the bug"}),
    )
    .unwrap();
    let mission = created["mission"]["id"].as_str().unwrap().to_owned();
    let mut start = crate::coordination::room::tests::spawn(9, 1, None);
    start.mission = Some(mission.clone());
    let mut ledger = (*runtime.delivery_state().unwrap()).clone();
    ledger.spawns.push(start.clone());
    let publish = |runtime: &mut Runtime, ledger: &crate::delivery::ledger::Ledger| {
        runtime.delivery_ledger = Ok(std::sync::Arc::new(ledger.clone()));
    };
    let counts = |runtime: &mut Runtime| {
        runtime.refresh_missions();
        let view = runtime.snapshot.missions.items[0].running;
        let admission = crate::coordination::mission_workers(
            &runtime.delivery_state().unwrap(),
            &mission,
            &[],
            crate::coordination::running().as_deref(),
        );
        (view, admission)
    };
    publish(&mut runtime, &ledger);
    assert_eq!(
        counts(&mut runtime),
        (0, 0),
        "a start no run holds and nothing owes"
    );
    let line = crate::coordination::executor::hold_start_line(&start.id);
    assert_eq!(counts(&mut runtime), (1, 1), "the run that holds the line");
    ledger
        .identity_waits
        .push(crate::coordination::identity_wait::IdentityWait {
            id: "wait-1".into(),
            machine: crate::node::TEST_NODE.into(),
            pane: "w1:p9".into(),
            name: start.name.clone(),
            kind: start.kind.clone(),
            owed: crate::coordination::identity_wait::Owed::Spawn {
                spawn: start.id.clone(),
            },
        });
    publish(&mut runtime, &ledger);
    drop(line);
    assert_eq!(counts(&mut runtime), (1, 1), "the wait it handed over to");
    ledger.identity_waits.clear();
    publish(&mut runtime, &ledger);
    assert_eq!(counts(&mut runtime), (0, 0), "a start that failed");
}

#[test]
fn the_first_plan_and_a_replan_open_nothing_in_the_lane() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    let (created, changed) = command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Fix the bug"}),
    )
    .unwrap();
    assert!(changed);
    assert_eq!(created["mission"]["status"], "planning");
    assert_eq!(
        created["mission"]["cap"], 4,
        "the settings' concurrency is the default cap"
    );
    let views = |runtime: &Runtime| {
        runtime.workspace_views.as_ref().map_or(0, |store| {
            store
                .views
                .workspaces
                .iter()
                .map(|view| view.view_count())
                .sum::<usize>()
        })
    };
    assert_eq!(views(&runtime), 0, "an empty mission opens nothing");

    // The first plan shows on the Conductor pane's chip, which the shell
    // draws; no card opens on any desk (mission-pane-chip B11).
    let (planned, _) = command(&mut runtime, "sender", plan()).unwrap();
    assert_eq!(planned["mission"]["nodes"].as_array().unwrap().len(), 2);
    assert_eq!(views(&runtime), 0);

    command(&mut runtime, "sender", plan()).unwrap();
    assert_eq!(views(&runtime), 0);

    runtime.refresh_missions();
    let view = &runtime.snapshot.missions.items[0];
    assert!(view.conductor.present);
    assert_eq!(view.nodes[1].depends_on, vec!["cause".into()]);
    assert_eq!(
        view.nodes[0].stage, None,
        "a research node has no four-step bar"
    );
}

#[test]
fn a_conductors_spawn_is_refused_before_the_plan_is_approved_and_on_another_machine() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    let conductor = fixture.conductor.clone();
    // A pane that conducts nothing spawns as it always did.
    assert!(
        runtime
            .mission_spawn_admission(&conductor, None, "plain", false)
            .unwrap()
            .is_none()
    );

    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Fix the bug", "cap": 2}),
    )
    .unwrap();
    command(&mut runtime, "sender", plan()).unwrap();
    assert_eq!(
        prepare_spawn(&mut runtime, &conductor, None).unwrap_err(),
        "mission_not_started"
    );

    command(&mut runtime, "sender", json!({"op": "start"})).unwrap();
    assert_eq!(
        crate::coordination::split_refusal(
            &prepare_spawn(&mut runtime, &conductor, Some("mini")).unwrap_err()
        ),
        ("mission_machine_node_refused", Some("cause")),
        "a research node's worker runs only on the machine the project is on"
    );
    let admission = runtime
        .mission_spawn_admission(&conductor, None, "plain", false)
        .unwrap()
        .expect("a running mission's spawn is one of its workers");
    assert_eq!(
        (admission.mission.as_str(), admission.cap),
        ("mission-1", 2)
    );
    assert!(prepare_spawn(&mut runtime, &conductor, None).is_ok());

    // A closed mission no longer holds its Conductor's spawns.
    without_gate(&mut runtime);
    command(
        &mut runtime,
        "sender",
        json!({"op": "close", "end": "done"}),
    )
    .unwrap();
    assert!(
        runtime
            .mission_spawn_admission(&conductor, None, "plain", false)
            .unwrap()
            .is_none()
    );
}

#[test]
fn only_the_conductor_changes_its_mission() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Fix the bug"}),
    )
    .unwrap();
    // The refusal names the open mission (PRD bot-thread-conductor D-21).
    assert_eq!(
        command(
            &mut runtime,
            "sender",
            json!({"op": "create", "title": "Another"})
        )
        .unwrap_err(),
        crate::coordination::refusal("mission_already_conducting", "mission-1 (planning)")
    );
    assert_eq!(
        command(
            &mut runtime,
            "recipient",
            json!({"op": "plan", "mission": "mission-1", "plan": {"nodes": []}})
        )
        .unwrap_err(),
        "mission_not_conductor"
    );
    assert_eq!(
        command(&mut runtime, "recipient", json!({"op": "show"})).unwrap_err(),
        "mission_none"
    );
    let (shown, changed) = command(
        &mut runtime,
        "recipient",
        json!({"op": "show", "mission": "mission-1"}),
    )
    .unwrap();
    assert!(!changed);
    assert_eq!(shown["mission"]["title"], "Fix the bug");
}

#[test]
fn a_mission_is_taken_over_only_once_its_conductor_is_gone() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Fix the bug"}),
    )
    .unwrap();
    let refused = command(
        &mut runtime,
        "recipient",
        json!({"op": "take", "mission": "mission-1"}),
    )
    .unwrap_err();
    assert_eq!(
        crate::coordination::split_refusal(&refused),
        ("mission_conducted", Some("sender")),
        "the refusal names who holds it (B45)"
    );

    // The Conductor's pane closed.
    runtime.delivery_observations.remove("sender");
    runtime.refresh_missions();
    assert!(!runtime.snapshot.missions.items[0].conductor.present);
    let (taken, changed) = command(
        &mut runtime,
        "recipient",
        json!({"op": "take", "mission": "mission-1"}),
    )
    .unwrap();
    assert!(changed);
    assert_eq!(taken["mission"]["conductor"]["name"], "recipient");
    assert!(taken["mission"]["conductor"]["present"].as_bool().unwrap());
    // Taking it again is the same answer.
    assert!(
        !command(
            &mut runtime,
            "recipient",
            json!({"op": "take", "mission": "mission-1"})
        )
        .unwrap()
        .1
    );
}

/// 이어받기 resumes the gone Conductor's conversation in a new pane (PRD
/// mission-tool D-11, B14): once that pane is seen running the same
/// session, it conducts the mission without a `take`, and a pane running
/// another session is not mistaken for it.
#[test]
fn a_conductors_conversation_resumed_in_another_pane_conducts_its_mission() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    runtime.snapshot.navigator.agents = vec![conductor_row()];
    // The Conductor's session started with a profile, as its pane's record
    // keeps it (PRD agent-profiles D-27).
    let work = crate::launch::LaunchProfile {
        id: hide_agent_adapter::ProfileId("p-work".into()),
        name: "work".into(),
        account: hide_agent_adapter::AccountKey::Folder("/accounts/work".into()),
    };
    runtime.record_pane_launch(
        "sender",
        "codex",
        "sender",
        &Default::default(),
        Some(&work),
        None,
    );
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Fix the bug"}),
    )
    .unwrap();
    assert_eq!(
        runtime.missions.book.missions[0].conductor.profile,
        Some(work.clone())
    );

    // The Conductor's pane closed.
    runtime.delivery_observations.remove("sender");
    runtime.snapshot.navigator.agents.clear();
    runtime.refresh_missions();
    assert!(!runtime.snapshot.missions.items[0].conductor.present);

    let seen = |runtime: &mut Runtime, pane: &str, session: &str| {
        let mut row = conductor_row();
        row.pane_id = pane.into();
        row.session_id = Some(session.into());
        runtime.snapshot.navigator.agents = vec![row];
        let payload: SessionSnapshotPayload = serde_json::from_value(json!({"agents":[
            {"id": pane, "pane_id": pane, "agent": "codex", "agent_status": "idle",
             "state_change_seq": 1, "lineage_session": format!("{pane}-lineage")},
        ]}))
        .unwrap();
        runtime.observe_delivery_laid(crate::node::TEST_NODE, &payload, None, None);
        runtime.refresh_missions();
    };
    seen(&mut runtime, "stranger", "another-session");
    assert!(!runtime.snapshot.missions.items[0].conductor.present);
    assert!(runtime.missions.book.missions[0].wakes.is_empty());

    seen(&mut runtime, "resumed", "sender-session");
    let conductor = &runtime.snapshot.missions.items[0].conductor;
    assert!(conductor.present);
    assert_eq!(conductor.pane_id, "resumed");
    // The pane it came back in keeps no record of its own yet: the record
    // keeps the profile the conversation started with, through a save and
    // a read back as a restart makes.
    assert_eq!(
        runtime.missions.book.missions[0].conductor.profile,
        Some(work.clone())
    );
    let saved = serde_json::to_value(&runtime.missions.book).unwrap();
    let read: crate::missions::MissionBook = serde_json::from_value(saved).unwrap();
    assert_eq!(read.missions[0].conductor.profile, Some(work.clone()));
    // A resumed conversation gets no prompt of its own: one letter waits
    // to tell it to go on, and seeing the pane again adds none.
    let events = |runtime: &Runtime| -> Vec<crate::missions::WakeEvent> {
        runtime.missions.book.missions[0]
            .wakes
            .iter()
            .map(|wake| wake.event)
            .collect()
    };
    assert_eq!(events(&runtime), [crate::missions::WakeEvent::Resumed]);
    seen(&mut runtime, "resumed", "sender-session");
    assert_eq!(events(&runtime), [crate::missions::WakeEvent::Resumed]);
}

/// A mission whose Conductor, the pane `sender`, registered at its first
/// start and has a worker of its own, then whose pane closed, with the
/// delivery store running over the ledger; `seen` shows the conversation in
/// the pane `recipient`, which has no registration (B43, with-hide/hide#2588:
/// `hide agent end` from it was refused `parent_authority_required`).
struct Resumed {
    fixture: Fixture,
    client: crate::delivery::worker::Client,
    kind: &'static str,
    conductor: Actor,
    former: String,
    worker: String,
    /// The pane the conversation shows in now: `recipient`, until `move_to`.
    at: std::cell::RefCell<String>,
}

/// Each pane's lineage is its session's digest, as the store checks of a
/// registration; the pane the conversation comes back in has the same.
fn resumed_agent(pane: &str, kind: &str, session: &str) -> Value {
    json!({"id": pane, "pane_id": pane, "agent": kind, "agent_status": "idle",
           "state_change_seq": 1,
           "lineage_session": crate::engine::tokens::session_digest(session),
           "agent_session": {"kind": "id", "value": session}})
}

impl Resumed {
    /// `before` registers the Conductor before it makes the mission, so the
    /// mission names that registration; a Conductor registers at its first
    /// start, after `hide mission create`, so it usually does not.
    fn new(kind: &'static str, before: bool) -> Self {
        Self::with(kind, before, |_| {})
    }

    /// As `new`, with `asleep` run while the Conductor's pane still shows,
    /// before it closes.
    fn with(kind: &'static str, before: bool, asleep: impl FnOnce(&mut Runtime)) -> Self {
        let fixture = conducting();
        let row = || {
            let mut row = conductor_row();
            row.agent_kind = kind.into();
            row
        };
        let (client, conductor) = {
            let mut runtime = fixture.runtime.lock().unwrap();
            let payload: SessionSnapshotPayload = serde_json::from_value(json!({"agents": [
                resumed_agent("sender", kind, "sender-session"),
            ]}))
            .unwrap();
            runtime.observe_delivery_laid(crate::node::TEST_NODE, &payload, Some("scope"), None);
            runtime.snapshot.navigator.agents = vec![row()];
            (
                runtime.delivery_client.clone().unwrap(),
                runtime.delivery_observations["sender"].actor.clone(),
            )
        };
        let create = |fixture: &Fixture| {
            let mut runtime = fixture.runtime.lock().unwrap();
            command(
                &mut runtime,
                "sender",
                json!({"op": "create", "title": "Fix the bug"}),
            )
            .unwrap();
        };
        if !before {
            create(&fixture);
        }
        let mut resumed = Self {
            client,
            kind,
            conductor: conductor.clone(),
            former: String::new(),
            worker: String::new(),
            at: std::cell::RefCell::new("recipient".into()),
            fixture,
        };
        resumed.former = resumed.register(&conductor, "sender-session", None);
        let worker = Actor {
            pane_id: "worker".into(),
            name: "worker".into(),
            kind: kind.into(),
            device_id: crate::node::TEST_NODE.into(),
            session: crate::engine::tokens::session_digest("worker-session"),
        };
        resumed.worker = resumed.register(&worker, "worker-session", Some(resumed.former.clone()));
        if before {
            create(&resumed.fixture);
        }
        let mut runtime = resumed.fixture.runtime.lock().unwrap();
        assert_eq!(
            runtime.missions.book.missions[0].conductor.agent_id,
            before.then(|| resumed.former.clone())
        );
        asleep(&mut runtime);
        // The Conductor's pane closed.
        runtime.delivery_observations.remove("sender");
        runtime.snapshot.navigator.agents.clear();
        runtime.refresh_missions();
        drop(runtime);
        resumed
    }

    fn submit(
        &self,
        actor: &Actor,
        mutation: crate::coordination::Mutation,
    ) -> Result<Value, String> {
        self.client.submit(
            crate::delivery::worker::Effect::Agents {
                authority: authority(actor),
                actor: actor.clone(),
                mutation: Box::new(mutation),
            },
            Duration::from_secs(10),
        )
    }

    /// A registration of `actor`, the Conductor's own or, with `parent`,
    /// one it registers as its child; the terminal its pane runs is `t-<pane>`.
    fn register(&self, actor: &Actor, session: &str, parent: Option<String>) -> String {
        let by = if parent.is_some() {
            &self.conductor
        } else {
            actor
        };
        let record = crate::coordination::AgentRecord {
            id: String::new(),
            name: Some(actor.name.clone()),
            machine: crate::node::TEST_NODE.into(),
            host_scope: "scope".into(),
            native_machine: crate::node::TEST_NODE.into(),
            session: session.into(),
            instance: actor.pane_id.clone(),
            pane: actor.pane_id.clone(),
            parent,
            origin: None,
            project: Some(PROJECT.into()),
            actor: actor.clone(),
            ended: false,
            ended_explicitly: false,
            terminal_id: Some(format!("t-{}", actor.pane_id)),
            forked: false,
            successor: None,
            end: None,
            said_at: None,
            child_turn: None,
        };
        self.submit(
            by,
            crate::coordination::Mutation::Register {
                record,
                check: false,
            },
        )
        .unwrap()["id"]
            .as_str()
            .unwrap()
            .to_owned()
    }

    /// The pane the conversation is shown in closes, and it comes back in
    /// `pane`, a pane of the fixture's tab beside it.
    fn move_to(&self, pane: &str) {
        let mut runtime = self.fixture.runtime.lock().unwrap();
        let left = self.at.replace(pane.into());
        runtime.delivery_observations.remove(&left);
        let tab = &mut runtime.snapshot.navigator.workspaces[0].checkouts[0].tabs[0];
        if !tab.panes.iter().any(|known| known.id == pane) {
            let mut beside = tab.panes[0].clone();
            beside.id = pane.into();
            tab.panes.push(beside);
        }
    }

    /// A pass that shows the conversation in its pane (`at`), its row proven
    /// (`proven`, which a wake's confirmation waits for) and its pane on
    /// the terminal `terminal`; what the pass logged on this thread.
    fn seen(&self, proven: bool, terminal: Option<&str>) -> Vec<Value> {
        let mut runtime = self.fixture.runtime.lock().unwrap();
        let mut row = conductor_row();
        row.agent_kind = self.kind.into();
        let at = self.at.borrow().clone();
        row.pane_id = at.clone();
        if proven {
            row.row_facts.get_or_insert_with(Default::default);
        } else {
            row.row_facts = None;
        }
        runtime.snapshot.navigator.agents = vec![row];
        let panes: Vec<Value> = terminal
            .map(|terminal| json!({"pane_id": at, "terminal_id": terminal}))
            .into_iter()
            .collect();
        let payload: SessionSnapshotPayload = serde_json::from_value(json!({
            "agents": [resumed_agent(&at, self.kind, "sender-session")],
            "panes": panes,
        }))
        .unwrap();
        let ((), logged) = crate::diagnostics::capture(|| {
            runtime.observe_delivery_laid(crate::node::TEST_NODE, &payload, Some("scope"), None);
            runtime.refresh_missions();
        });
        logged
    }

    /// Whatever the passes so far asked of the store has landed.
    fn flush(&self) {
        self.client
            .submit(
                crate::delivery::worker::Effect::HumanClaim,
                Duration::from_secs(10),
            )
            .unwrap();
    }

    fn heir(&self) -> Actor {
        self.fixture.runtime.lock().unwrap().delivery_observations[self.at.borrow().as_str()]
            .actor
            .clone()
    }

    /// The live registration of the pane the conversation came back in.
    fn pane_registration(&self) -> crate::coordination::AgentRecord {
        let heir = self.heir();
        self.fixture
            .runtime
            .lock()
            .unwrap()
            .delivery_state()
            .unwrap()
            .agents
            .iter()
            .find(|record| !record.ended && record.actor.same_identity(&heir))
            .cloned()
            .expect("the pane the conversation came back in is registered")
    }

    /// Ending the worker from the pane the conversation came back in is its
    /// parent's own end; the worker's record names that pane's registration.
    fn ends_the_worker_from_the_pane(&self) {
        let ended = self.submit(
            &self.heir(),
            crate::coordination::Mutation::End {
                id: self.worker.clone(),
                actor: None,
            },
        );
        assert!(ended.is_ok(), "{ended:?}");
        let pane = self.pane_registration();
        let runtime = self.fixture.runtime.lock().unwrap();
        let ledger = runtime.delivery_state().unwrap();
        let child = ledger
            .agents
            .iter()
            .find(|record| record.id == self.worker)
            .unwrap();
        assert_eq!(child.parent.as_deref(), Some(pane.id.as_str()));
        assert!(child.ended);
        let conductor = &runtime.missions.book.missions[0].conductor.actor;
        assert!(
            ledger
                .agents
                .iter()
                .any(|record| record.id == pane.id && record.actor.same_identity(conductor)),
            "the mission's Conductor conducts under the pane's registration"
        );
    }
}

/// The outcome of the hand-over the pass logged, if it logged one.
fn handed(logged: &[Value], kind: &str) -> Option<String> {
    logged
        .iter()
        .find(|record| record["kind"] == kind)
        .and_then(|record| record["outcome"].as_str())
        .map(str::to_owned)
}

fn waited(logged: &[Value]) -> bool {
    handed(logged, "mission.handover").as_deref() == Some("waits")
}

impl Resumed {
    /// No hand-over waits for a carry any more.
    fn none_waits(&self) {
        assert!(
            self.fixture
                .runtime
                .lock()
                .unwrap()
                .missions
                .waiting_handovers
                .is_empty()
        );
    }
}

/// PRD letters-missions-simplify B2: a new conversation started in the
/// Conductor's pane takes its registration over, and with it the mission it
/// conducts and the worker it started; the next read of the pane, still the
/// same conversation, hands nothing over again.
#[test]
fn a_new_conversation_in_the_conductors_pane_takes_its_mission_over() {
    let fixture = conducting();
    let observe = |runtime: &mut Runtime, session: &str| {
        let payload: SessionSnapshotPayload = serde_json::from_value(json!({"agents": [
            resumed_agent("sender", "codex", session),
        ]}))
        .unwrap();
        runtime.observe_delivery_laid(crate::node::TEST_NODE, &payload, Some("scope"), None);
    };
    let (client, conductor) = {
        let mut runtime = fixture.runtime.lock().unwrap();
        observe(&mut runtime, "sender-session");
        runtime.snapshot.navigator.agents = vec![conductor_row()];
        command(
            &mut runtime,
            "sender",
            json!({"op": "create", "title": "Fix the bug"}),
        )
        .unwrap();
        (
            runtime.delivery_client.clone().unwrap(),
            runtime.delivery_observations["sender"].actor.clone(),
        )
    };
    let register = |actor: &Actor, by: &Actor, session: &str, parent: Option<String>| {
        let record = crate::coordination::AgentRecord {
            id: String::new(),
            name: Some(actor.name.clone()),
            machine: crate::node::TEST_NODE.into(),
            host_scope: "scope".into(),
            native_machine: crate::node::TEST_NODE.into(),
            session: session.into(),
            instance: actor.pane_id.clone(),
            pane: actor.pane_id.clone(),
            parent,
            origin: None,
            project: Some(PROJECT.into()),
            actor: actor.clone(),
            ended: false,
            ended_explicitly: false,
            terminal_id: None,
            forked: false,
            successor: None,
            end: None,
            said_at: None,
            child_turn: None,
        };
        client
            .submit(
                crate::delivery::worker::Effect::Agents {
                    authority: authority(by),
                    actor: by.clone(),
                    mutation: Box::new(crate::coordination::Mutation::Register {
                        record,
                        check: false,
                    }),
                },
                Duration::from_secs(10),
            )
            .unwrap()["id"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    let former = register(&conductor, &conductor, "sender-session", None);
    let worker = Actor {
        pane_id: "worker".into(),
        name: "worker".into(),
        kind: "codex".into(),
        device_id: crate::node::TEST_NODE.into(),
        session: crate::engine::tokens::session_digest("worker-session"),
    };
    let worker = register(&worker, &conductor, "worker-session", Some(former.clone()));
    {
        let mut runtime = fixture.runtime.lock().unwrap();
        // The pane's row shows the next conversation, as the engine reads it.
        runtime.snapshot.navigator.agents[0].session_id = Some("next-session".into());
        observe(&mut runtime, "next-session");
        assert!(runtime.delivery_successions().contains_key(&former));
        runtime.take_republish_request();
    }
    // The store's next batch hands the registration over.
    client
        .submit(
            crate::delivery::worker::Effect::HumanClaim,
            Duration::from_secs(10),
        )
        .unwrap();
    let mut runtime = fixture.runtime.lock().unwrap();
    // The machine's session is read again, so the lineage writer writes the
    // pane's tokens for the successor (PRD letters-missions-simplify D-24).
    assert!(
        runtime.take_republish_request(),
        "the handover asks for a read"
    );
    let ledger = runtime.delivery_state().unwrap();
    let old = ledger
        .agents
        .iter()
        .find(|record| record.id == former)
        .unwrap();
    let successor = old.successor.clone().expect("taken over");
    assert!(old.ended);
    let next = ledger
        .agents
        .iter()
        .find(|record| record.id == successor)
        .unwrap();
    assert_eq!(
        next.actor.session,
        crate::engine::tokens::session_digest("next-session")
    );
    let child = ledger
        .agents
        .iter()
        .find(|record| record.id == worker)
        .unwrap();
    assert_eq!(child.parent.as_ref(), Some(&successor));
    let mission = &runtime.missions.book.missions[0];
    assert_eq!(mission.conductor.agent_id.as_ref(), Some(&successor));
    assert!(mission.conductor.actor.same_identity(&next.actor));
    assert!(runtime.delivery_successions().is_empty());
    assert_eq!(
        child.parent.as_ref(),
        Some(&successor),
        "it takes the children"
    );
    assert_eq!(next.parent, None, "and, as the Conductor was, a root");
    drop(runtime);

    // A stop after the ledger kept the takeover and before the mission book
    // did: the book the next start reads names the former registration as
    // the Conductor, a node's worker and a line's checker, and the first
    // ledger that start gets moves each to the agent after it.
    let mut runtime = fixture.runtime.lock().unwrap();
    command(&mut runtime, "sender", plan()).unwrap();
    let stored = runtime.delivery_state().unwrap();
    {
        let mission = &mut runtime.missions.book.missions[0];
        mission.conductor.agent_id = Some(former.clone());
        let node = &mut mission.nodes[0];
        node.agent_id = Some(former.clone());
        node.criteria[0].checkers.push(
            serde_json::from_value(json!({"worker": {"agent": "codex"}, "agent_id": former}))
                .unwrap(),
        );
    }
    runtime.delivery_ledger = Err("delivery_unavailable".into());
    runtime.publish_delivery(stored, true);
    let mission = &runtime.missions.book.missions[0];
    assert_eq!(mission.conductor.agent_id.as_ref(), Some(&successor));
    assert_eq!(mission.nodes[0].agent_id.as_ref(), Some(&successor));
    assert_eq!(
        mission.nodes[0].criteria[0].checkers[0].agent_id.as_ref(),
        Some(&successor)
    );
}

/// The pane the conversation came back in is registered as the mission
/// moves, before it starts any worker, and its first `hide agent end` of
/// the former registration's worker holds; a later registration of the same
/// pane, a take's or a first start's (`Command::RegisterSelf`), is that one.
#[test]
fn a_conductors_conversation_resumed_in_a_pane_with_no_registration_takes_its_workers() {
    for (kind, before) in [("codex", false), ("codex", true), ("agy", false)] {
        let resumed = Resumed::new(kind, before);
        let logged = resumed.seen(true, None);
        assert_eq!(
            resumed
                .fixture
                .runtime
                .lock()
                .unwrap()
                .snapshot
                .missions
                .items[0]
                .conductor
                .pane_id,
            "recipient"
        );
        resumed.ends_the_worker_from_the_pane();
        assert_eq!(
            handed(&logged, "mission.handover").as_deref(),
            Some("registered"),
            "{kind}: nothing carries the registration"
        );
        let pane = resumed.pane_registration();
        assert_ne!(pane.id, resumed.former, "{kind}");
        assert_eq!(pane.parent, None, "{kind}");

        let heir = resumed.heir();
        let again = crate::coordination::run(
            resumed.client.clone(),
            authority(&heir),
            heir,
            crate::coordination::Command::RegisterSelf {
                project: Some(PROJECT.into()),
            },
        )
        .unwrap();
        assert_eq!(again["id"], pane.id.as_str(), "{kind}");
    }
}

/// A move the store has still to make of the former registration onto the
/// pane (its terminal now shows there): the move waits for it, and the
/// carried registration keeps the pane and its worker.
#[test]
fn a_resumed_conductors_pane_keeps_its_registration_the_store_moves_there() {
    let resumed = Resumed::new("codex", false);
    let logged = resumed.seen(true, Some("t-sender"));
    assert!(waited(&logged), "{logged:?}");
    assert_eq!(
        resumed
            .fixture
            .runtime
            .lock()
            .unwrap()
            .delivery_registration_rebinds()[&resumed.former]
            .to
            .pane_id,
        "recipient"
    );
    resumed.flush();
    let mut settled = None;
    for _ in 0..2 {
        settled = settled.or(handed(
            &resumed.seen(true, Some("t-sender")),
            "mission.handover_settled",
        ));
        resumed.flush();
    }
    assert_eq!(settled.as_deref(), Some("carried"));
    resumed.ends_the_worker_from_the_pane();
    assert_eq!(resumed.pane_registration().id, resumed.former);
    resumed.none_waits();
}

/// A wake that opened the pane carries the former registration there once
/// the pane's row is proven: the move, made on a pass before that, waits,
/// and the pane keeps the carried registration and its worker. A wake whose
/// tab is another pane does not hold the move back.
#[test]
fn a_resumed_conductors_pane_keeps_the_registration_its_wake_carries() {
    for (target, carried) in [("recipient", true), ("elsewhere", false)] {
        let resumed = Resumed::with("codex", false, |runtime| {
            runtime
                .snapshot
                .navigator
                .agents
                .iter_mut()
                .for_each(|agent| {
                    agent.row_facts.get_or_insert_with(Default::default);
                });
            // The engine's order of the fixture's tab, which a sleep's
            // context names.
            runtime
                .engine_workspace_tab_order
                .insert("w1".into(), vec!["tab".into()]);
            let agent = runtime.snapshot.navigator.agents[0].clone();
            let (tab, owner) = runtime.sleep_place("sender").unwrap();
            let context = runtime.close_context(tab).unwrap();
            let native_session_id = agent.session_id.clone().unwrap();
            // The registration a sleep that closes the pane saves for its wake.
            let registration = runtime.delivery_registration_of("sender");
            assert!(registration.is_some());
            runtime
                .snapshot
                .ui_state
                .agent_sleep
                .admit_dormant(crate::agent_sleep::DormantRecord {
                    source_reference: None,
                    phase: crate::agent_sleep::DormantPhase::Starting,
                    revision: 1,
                    node_id: runtime.node.as_str().into(),
                    connection_generation: runtime.live_generation,
                    old_pane_id: "sender".into(),
                    old_state_change_seq: agent.state_change_seq,
                    label_owner: hide_session::label_reference_token(
                        "codex",
                        "id",
                        &native_session_id,
                    )
                    .unwrap(),
                    kind: "codex".into(),
                    native_session_id,
                    identity_label: agent.identity_label,
                    cwd: context.checkout_path.clone(),
                    context,
                    close_key: None,
                    // Its pane closed, and its wake opened `target`.
                    closed: true,
                    wake_pane_id: Some(target.into()),
                    wake_tab_id: None,
                    factory: None,
                    since_unix_ms: 1,
                    transition_started_unix_ms: 1,
                    reason: None,
                    registration,
                    launch: Default::default(),
                    owner: Some(owner),
                    profile: None,
                    cause: None,
                })
                .unwrap();
        });
        let logged = resumed.seen(false, None);
        assert_eq!(waited(&logged), carried, "{target}: {logged:?}");
        resumed.flush();
        resumed.seen(true, None);
        resumed.flush();
        resumed.seen(true, None);
        resumed.flush();
        resumed.ends_the_worker_from_the_pane();
        assert_eq!(
            resumed.pane_registration().id == resumed.former,
            carried,
            "{target}"
        );
        resumed.none_waits();
    }
}

impl Resumed {
    /// The pass's payload as `seen` shows it.
    fn payload(&self) -> SessionSnapshotPayload {
        let at = self.at.borrow().clone();
        serde_json::from_value(json!({
            "agents": [resumed_agent(&at, self.kind, "sender-session")],
        }))
        .unwrap()
    }

    /// The conversation's archive resume, its member at `resume` (the
    /// saved shape of `session_archive::Resume`), holding the former
    /// registration.
    fn archive_resume(&self, resume: Value) {
        let record: crate::session_archive::ArchiveRecord = serde_json::from_value(json!({
            "phase": "archived", "revision": 1, "archived_at_unix_ms": 1,
            "project_root": PROJECT, "project_label": "fixture",
            "members": [{
                "machine": crate::node::TEST_NODE, "pane_id": "sender", "kind": "codex",
                "native_session_id": "sender-session", "checkout_path": PROJECT,
                "title": "Conductor", "depth": 0, "closed": true,
                "registration": {"id": self.former, "actor": self.conductor},
                "resume": resume,
            }],
        }))
        .unwrap();
        self.fixture
            .runtime
            .lock()
            .unwrap()
            .snapshot
            .ui_state
            .session_archive
            .records
            .insert(crate::session_archive::ArchiveId::new().unwrap(), record);
    }

    /// Reopen closed resumed the conversation in `pane`: the reopen's own
    /// step holds the former registration for that pane.
    fn reopened_in(&self, pane: &str) {
        use crate::recent_closed::{
            ClosedAgent, ClosedContext, ClosedItem, ClosedPane, ClosedSplitDirection, PanePlacement,
        };
        let registration = crate::agent_sleep::DormantRegistration {
            id: self.former.clone(),
            actor: self.conductor.clone(),
        };
        let context: ClosedContext = serde_json::from_value(json!({
            "workspace_id": "workspace", "workspace_label": "Fixture",
            "workspace_ids_before_close": [], "tab_ids_before_close": [],
            "pane_ids_before_close": [], "checkout_id": "checkout",
            "checkout_path": PROJECT, "tab_id": "w1:t1", "tab_label": "Fixture",
            "tab_index": 0, "agent_area": null,
        }))
        .unwrap();
        let item = ClosedItem::Pane {
            key: "closed-1".into(),
            context,
            pane: ClosedPane {
                pane_id: "sender".into(),
                label: None,
                cwd: PROJECT.into(),
                agent: Some(ClosedAgent {
                    kind: "codex".into(),
                    session_id: Some("sender-session".into()),
                    registration: Some(Box::new(registration.clone())),
                    ..Default::default()
                }),
            },
            placement: PanePlacement {
                neighbor_pane_id: None,
                parent_path: Vec::new(),
                direction: ClosedSplitDirection::Right,
                ratio: 0.5,
                target_was_first: true,
            },
        };
        self.fixture
            .runtime
            .lock()
            .unwrap()
            .continue_reopened_registrations(
                &item,
                &[crate::recent_closed::reopen::ReopenedAgent {
                    pane_id: pane.into(),
                    kind: "codex".into(),
                    name: pane.into(),
                    launch: Default::default(),
                    profile: None,
                    session_id: Some("sender-session".into()),
                    registration: Some(registration),
                }],
            );
    }

    /// The move did not wait: the pane was registered at once and takes the
    /// worker, apart from the former registration.
    fn registered_at_once(&self, logged: &[Value]) {
        assert_eq!(
            handed(logged, "mission.handover").as_deref(),
            Some("registered"),
            "{logged:?}"
        );
        self.flush();
        self.ends_the_worker_from_the_pane();
        assert_ne!(self.pane_registration().id, self.former);
        self.none_waits();
    }
}

/// Reopen closed resumes the conversation in the pane and carries the
/// former registration there once it sees it: the move waits, and the pane
/// keeps the carried registration and its worker.
#[test]
fn a_resumed_conductors_pane_keeps_the_registration_its_reopen_carries() {
    let resumed = Resumed::new("codex", false);
    resumed.reopened_in("recipient");
    let logged = resumed.seen(true, None);
    assert!(waited(&logged), "{logged:?}");
    for _ in 0..2 {
        resumed.flush();
        resumed.fixture.runtime.lock().unwrap().advance_reopens();
        resumed.seen(true, None);
    }
    resumed.flush();
    resumed.ends_the_worker_from_the_pane();
    assert_eq!(resumed.pane_registration().id, resumed.former);
    resumed.none_waits();
}

/// An archive resume still on its way: it takes its member over in the pane
/// that shows the conversation, so the move waits for it, and the pane keeps
/// the carried registration and its worker.
#[test]
fn a_resumed_conductors_pane_keeps_the_registration_its_archive_resume_carries() {
    let resumed = Resumed::new("codex", false);
    resumed
        .archive_resume(json!({"state": "confirming", "pane_id": "recipient", "since_unix_ms": 1}));
    let logged = resumed.seen(true, None);
    assert!(waited(&logged), "{logged:?}");
    // The archive confirms its member resumed in the pane and carries the
    // registration there.
    let mut settled = None;
    for _ in 0..3 {
        resumed.flush();
        resumed
            .fixture
            .runtime
            .lock()
            .unwrap()
            .advance_session_archive();
        resumed.flush();
        settled = settled.or(handed(
            &resumed.seen(true, None),
            "mission.handover_settled",
        ));
    }
    assert_eq!(settled.as_deref(), Some("carried"));
    resumed.ends_the_worker_from_the_pane();
    assert_eq!(resumed.pane_registration().id, resumed.former);
    resumed.none_waits();
}

/// A carry aimed at another pane than the one the conversation came back
/// in does not hold the move back, for a store move, Reopen closed and an
/// archive resume alike (the wake's is in its own test).
#[test]
fn a_carry_to_another_pane_does_not_hold_a_resumed_conductors_pane_back() {
    let resumed = Resumed::new("codex", false);
    let elsewhere = Actor {
        pane_id: "elsewhere".into(),
        ..resumed.conductor.clone()
    };
    resumed
        .fixture
        .runtime
        .lock()
        .unwrap()
        .registration_rebinds
        .insert(
            resumed.former.clone(),
            crate::coordination::Rebind {
                from: resumed.conductor.clone(),
                to: elsewhere,
                pane: "elsewhere".into(),
                terminal_id: None,
                session: None,
            },
        );
    resumed.registered_at_once(&resumed.seen(true, None));

    let resumed = Resumed::new("codex", false);
    resumed.reopened_in("elsewhere");
    resumed.registered_at_once(&resumed.seen(true, None));

    let resumed = Resumed::new("codex", false);
    resumed
        .archive_resume(json!({"state": "confirming", "pane_id": "elsewhere", "since_unix_ms": 1}));
    resumed.registered_at_once(&resumed.seen(true, None));
}

/// A carry that ends without bringing the registration to the pane: the
/// archive resume the move waited for fails. The next pass registers the
/// pane and hands it the worker, rather than leaving the worker with the
/// former registration, also when the mission closed while it waited.
#[test]
fn a_resumed_conductors_pane_takes_its_workers_when_the_carry_it_waited_for_fails() {
    for close in [false, true] {
        let resumed = Resumed::new("codex", false);
        resumed.archive_resume(
            json!({"state": "confirming", "pane_id": "recipient", "since_unix_ms": 1}),
        );
        assert!(waited(&resumed.seen(true, None)));
        resumed.flush();
        if close {
            let mut runtime = resumed.fixture.runtime.lock().unwrap();
            command(
                &mut runtime,
                "recipient",
                json!({"op": "close", "end": "cancelled"}),
            )
            .unwrap();
            assert!(!runtime.missions.book.missions[0].status.open());
        }
        // The resume fails: the archive no longer carries the registration.
        for record in resumed
            .fixture
            .runtime
            .lock()
            .unwrap()
            .snapshot
            .ui_state
            .session_archive
            .records
            .values_mut()
        {
            record.members[0].resume = crate::session_archive::Resume::Failed {
                reason: "the start did not resume the conversation".into(),
                pane_id: Some("recipient".into()),
            };
        }
        let logged = resumed.seen(true, None);
        assert_eq!(
            handed(&logged, "mission.handover_settled").as_deref(),
            Some("registered"),
            "close {close}"
        );
        resumed.flush();
        resumed.ends_the_worker_from_the_pane();
        assert_ne!(resumed.pane_registration().id, resumed.former);
        resumed.none_waits();
    }
}

/// A carry that stays on its way, as a wake left unknown does: past the
/// hour a hand-over waits, the pane is registered and takes the worker,
/// with the pass's clock moved rather than waited.
#[test]
fn a_resumed_conductors_pane_takes_its_workers_when_its_carry_never_lands() {
    let resumed = Resumed::new("codex", false);
    resumed
        .archive_resume(json!({"state": "confirming", "pane_id": "recipient", "since_unix_ms": 1}));
    assert!(waited(&resumed.seen(true, None)));
    let since = resumed
        .fixture
        .runtime
        .lock()
        .unwrap()
        .missions
        .waiting_handovers["mission-1"]
        .since_unix_ms;
    let settle = |now: u64| {
        let payload = resumed.payload();
        let mut runtime = resumed.fixture.runtime.lock().unwrap();
        let ((), logged) = crate::diagnostics::capture(|| {
            runtime.settle_waiting_handovers(crate::node::TEST_NODE, &payload, now);
        });
        logged
    };
    let limit = crate::runtime::missions::HANDOVER_WAIT_LIMIT_MS;
    assert_eq!(
        handed(&settle(since + limit - 1), "mission.handover_settled"),
        None,
        "it still waits within the hour"
    );
    let logged = settle(since + limit);
    let settled = logged
        .iter()
        .find(|record| record["kind"] == "mission.handover_settled")
        .unwrap();
    assert_eq!(settled["reason"], "timed_out");
    assert_eq!(settled["outcome"], "registered");
    resumed.flush();
    resumed.ends_the_worker_from_the_pane();
    assert_ne!(resumed.pane_registration().id, resumed.former);
    resumed.none_waits();
}

/// The conversation moves on to a third pane while the hand-over to the
/// second still waits for its carry: the second pane was never registered,
/// so the new move hands over the waiting former registration.
#[test]
fn a_resumed_conductors_second_pane_takes_the_workers_its_first_waited_for() {
    let resumed = Resumed::new("codex", false);
    resumed
        .archive_resume(json!({"state": "confirming", "pane_id": "recipient", "since_unix_ms": 1}));
    assert!(waited(&resumed.seen(true, None)));
    resumed.move_to("third");
    let logged = resumed.seen(true, None);
    assert!(
        logged
            .iter()
            .any(|record| record["kind"] == "mission.handover_dropped"
                && record["reason"] == "moved"),
        "{logged:?}"
    );
    resumed.registered_at_once(&logged);
}

/// `hide mission take` from another pane hands it the former Conductor's
/// children, a worker it registered without a start included, also when
/// the mission does not name the former registration (made before it).
#[test]
fn a_take_hands_over_the_children_of_a_registration_the_mission_does_not_name() {
    let resumed = Resumed::new("codex", false);
    // The take's pane registers before it asks, as `hide mission take` does.
    {
        let mut runtime = resumed.fixture.runtime.lock().unwrap();
        let payload: SessionSnapshotPayload = serde_json::from_value(json!({"agents": [
            resumed_agent("recipient", "codex", "recipient-session"),
        ]}))
        .unwrap();
        runtime.observe_delivery_laid(crate::node::TEST_NODE, &payload, Some("scope"), None);
    }
    let taker = resumed.heir();
    let taker_id = resumed.register(&taker, "recipient-session", None);
    {
        let mut runtime = resumed.fixture.runtime.lock().unwrap();
        command(
            &mut runtime,
            "recipient",
            json!({"op": "take", "mission": "mission-1"}),
        )
        .unwrap();
    }
    resumed.flush();
    let ended = resumed.submit(
        &taker,
        crate::coordination::Mutation::End {
            id: resumed.worker.clone(),
            actor: None,
        },
    );
    assert!(ended.is_ok(), "{ended:?}");
    let runtime = resumed.fixture.runtime.lock().unwrap();
    let ledger = runtime.delivery_state().unwrap();
    let child = ledger
        .agents
        .iter()
        .find(|record| record.id == resumed.worker)
        .unwrap();
    assert_eq!(child.parent.as_deref(), Some(taker_id.as_str()));
}

/// 미션 종료 from the map (UI_BEHAVIOR, A mission's map): a Conductor that
/// holds the mission is asked once, by a letter, and keeps it open to ask
/// about its pull requests; once no Conductor holds it, the same press
/// cancels it at once, and a closed mission takes no more.
#[test]
fn the_operators_end_asks_a_present_conductor_once_and_cancels_a_mission_none_holds() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Fix the bug"}),
    )
    .unwrap();
    let wakes = |runtime: &Runtime| -> Vec<crate::missions::WakeEvent> {
        runtime.missions.book.missions[0]
            .wakes
            .iter()
            .map(|wake| wake.event)
            .collect()
    };

    assert!(runtime.mission_end_event("mission-1"));
    runtime.refresh_missions();
    let view = &runtime.snapshot.missions.items[0];
    assert!(view.status.open(), "the Conductor closes it, not the press");
    assert!(view.end_asked);
    assert_eq!(wakes(&runtime), [crate::missions::WakeEvent::EndAsked]);
    // A second press asks nothing more.
    assert!(!runtime.mission_end_event("mission-1"));
    assert_eq!(wakes(&runtime), [crate::missions::WakeEvent::EndAsked]);

    // The Conductor's pane closed before it ended the mission.
    runtime.delivery_observations.remove("sender");
    runtime.refresh_missions();
    assert!(runtime.mission_end_event("mission-1"));
    runtime.refresh_missions();
    let view = &runtime.snapshot.missions.items[0];
    assert_eq!(view.status, MissionStatus::Cancelled);
    assert!(!view.end_asked);
    assert!(view.closed_at_unix_ms.is_some());
    assert!(
        wakes(&runtime).is_empty(),
        "a cancelled mission wakes no one"
    );
    assert_eq!(
        runtime.missions.events["mission-1"]
            .events
            .last()
            .map(|event| event.kind),
        Some(crate::mission_events::EventKind::Cancelled)
    );
    // Closed, it takes no more presses.
    assert!(!runtime.mission_end_event("mission-1"));
}

/// A mission counts when its plan starts, with its size, and when it first
/// closes: a mission cancelled before it started, and a reopened one that
/// closes again, send nothing more.
#[test]
fn a_mission_counts_its_start_and_its_first_close() {
    use crate::product_analytics::{Event, MissionOutcome, MissionSize};
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    let statistics = Arc::new(RecordedStatistics::default());
    runtime.install_product_analytics(statistics.clone());
    let create = |runtime: &mut Runtime, title: &str| {
        command(runtime, "sender", json!({"op": "create", "title": title})).unwrap();
    };
    create(&mut runtime, "Never started");
    command(
        &mut runtime,
        "sender",
        json!({"op": "close", "end": "cancelled"}),
    )
    .unwrap();
    assert_eq!(statistics.take(), []);

    create(&mut runtime, "Fix the bug");
    command(&mut runtime, "sender", plan()).unwrap();
    command(&mut runtime, "sender", json!({"op": "start"})).unwrap();
    assert_eq!(
        statistics.take(),
        [Event::MissionStarted {
            nodes: MissionSize::TwoToThree,
            from: crate::product_analytics::MissionFrom::Other,
        }]
    );
    without_gate(&mut runtime);
    let close = json!({"op": "close", "end": "done"});
    command(&mut runtime, "sender", close.clone()).unwrap();
    assert_eq!(
        statistics.take(),
        [Event::MissionEnded {
            outcome: MissionOutcome::Done
        }]
    );
    command(&mut runtime, "sender", json!({"op": "reopen"})).unwrap();
    command(&mut runtime, "sender", close).unwrap();
    assert_eq!(statistics.take(), []);
}

#[test]
fn a_cancelled_mission_is_over() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Fix the bug"}),
    )
    .unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "close", "end": "cancelled"}),
    )
    .unwrap();
    for refused in [
        json!({"op": "reopen", "mission": "mission-1"}),
        json!({"op": "plan", "mission": "mission-1", "plan": {"nodes": []}}),
        json!({"op": "start", "mission": "mission-1"}),
    ] {
        assert_eq!(
            command(&mut runtime, "sender", refused).unwrap_err(),
            "mission_cancelled"
        );
    }
    // Unnamed, a command no longer finds it as the mission it conducts.
    assert_eq!(
        command(&mut runtime, "sender", json!({"op": "start"})).unwrap_err(),
        "mission_none"
    );
    // A cancelled mission no longer counts as conducted: a new one may start.
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Next"}),
    )
    .unwrap();
}

pub(super) fn pull(
    number: u32,
    head: &str,
    badge: PullRequestBadge,
    review: Option<ReviewDecision>,
) -> PullRequestSnapshot {
    PullRequestSnapshot {
        reference: None,
        closing_issues: Vec::new(),
        title: format!("PR {number}"),
        checks: PullRequestChecks::Passing,
        number,
        head_branch: "fix".into(),
        base_branch: "main".into(),
        url: format!("https://github.com/acme/project/pull/{number}"),
        badge,
        review,
        is_draft: false,
        merged_at_unix_ms: None,
        updated_at_unix_ms: Some(1),
        created_at_unix_ms: None,
        closed_at_unix_ms: None,
        head_oid: Some(head.into()),
        cross_repository: false,
        work: Default::default(),
    }
}

pub(super) fn github(pulls: Vec<PullRequestSnapshot>, stale: bool) -> GithubSnapshot {
    let mut project = GithubProjectSnapshot {
        pull_requests_read: true,
        root_path: PROJECT.into(),
        pull_requests: pulls,
        ..Default::default()
    };
    project.status.stale = stale;
    GithubSnapshot {
        projects: vec![project],
    }
}

#[test]
fn a_missions_pull_request_wakes_its_conductor_once_per_change() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Fix the bug"}),
    )
    .unwrap();
    command(&mut runtime, "sender", plan()).unwrap();
    command(&mut runtime, "sender", json!({"op": "start"})).unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "fix", "patch": {"pr": 7}}),
    )
    .unwrap();
    let node = crate::node::TEST_NODE;

    // The first answer about the pull request is where its merge and
    // review wakes start; the CI result it already has is told.
    let open = checked(7, "a1", PullRequestChecks::Failed, &[]);
    assert_eq!(
        runtime.note_mission_pulls(node, &open),
        vec!["mission:mission-1:ci:fix:7:a1:failed:sender"]
    );
    assert!(
        runtime.note_mission_pulls(node, &open).is_empty(),
        "the same answer wakes nothing"
    );

    let pushed = checked(7, "b2", PullRequestChecks::Failed, &[]);
    assert!(
        runtime
            .note_mission_pulls(
                node,
                &github(vec![pull(7, "b2", PullRequestBadge::Open, None)], true)
            )
            .is_empty(),
        "a stale read wakes nothing"
    );
    assert_eq!(
        runtime.note_mission_pulls(node, &pushed),
        vec!["mission:mission-1:ci:fix:7:b2:failed:sender"],
        "its CI's result on the new commit"
    );
    assert!(runtime.note_mission_pulls(node, &pushed).is_empty());

    let reviewed = github(
        vec![pull(
            7,
            "b2",
            PullRequestBadge::Open,
            Some(ReviewDecision::ChangesRequested),
        )],
        false,
    );
    assert_eq!(
        runtime.note_mission_pulls(node, &reviewed),
        vec!["mission:mission-1:changes_requested:fix:7:b2:1:sender"]
    );

    // A CI that fails on a done mission's pull request opens it again; a
    // pass does not.
    without_gate(&mut runtime);
    command(
        &mut runtime,
        "sender",
        json!({"op": "close", "end": "done"}),
    )
    .unwrap();
    let status = |runtime: &Runtime, id: &str| runtime.missions.book.get(id).unwrap().status;
    // A pass is no news, so it opens nothing.
    let pushed_again = github(vec![pull(7, "c3", PullRequestBadge::Open, None)], false);
    assert!(runtime.note_mission_pulls(node, &pushed_again).is_empty());
    assert_eq!(status(&runtime, "mission-1"), MissionStatus::Done);

    // A run ending again on that commit with a failure opens it.
    assert_eq!(
        runtime.note_mission_pulls(node, &checked(7, "c3", PullRequestChecks::Failed, &[])),
        vec!["mission:mission-1:ci:fix:7:c3:failed:sender"]
    );
    assert_eq!(status(&runtime, "mission-1"), MissionStatus::Running);

    // Its merge is the end it was waiting for: no wake, and it stays done.
    command(
        &mut runtime,
        "sender",
        json!({"op": "close", "end": "done"}),
    )
    .unwrap();
    let merged = github(vec![pull(7, "c3", PullRequestBadge::Merged, None)], false);
    assert!(runtime.note_mission_pulls(node, &merged).is_empty());
    assert_eq!(status(&runtime, "mission-1"), MissionStatus::Done);
}

/// The pull request `number` at `head` with its checks at `checks`, the
/// failed ones named `failed`.
pub(super) fn checked(
    number: u32,
    head: &str,
    checks: PullRequestChecks,
    failed: &[&str],
) -> GithubSnapshot {
    let mut pull = pull(number, head, PullRequestBadge::Open, None);
    pull.checks = checks;
    pull.work.failed_checks = failed
        .iter()
        .map(|name| crate::model::PrFailedCheck {
            name: Some((*name).to_owned()),
            url: None,
        })
        .collect();
    github(vec![pull], false)
}

/// A node's pull request tells its Conductor when its CI ends on a commit,
/// not when the commit arrives, and one result on one commit is one
/// letter: a rerun that fails again, or a read that cannot say, sends
/// nothing new.
#[test]
fn a_missions_pull_request_tells_its_conductor_each_ci_result_once_per_commit() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Fix the bug"}),
    )
    .unwrap();
    command(&mut runtime, "sender", plan()).unwrap();
    command(&mut runtime, "sender", json!({"op": "start"})).unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "fix", "patch": {"pr": 7}}),
    )
    .unwrap();
    let node = crate::node::TEST_NODE;
    let mut read = |answer: GithubSnapshot| runtime.note_mission_pulls(node, &answer);

    assert!(read(checked(7, "a1", PullRequestChecks::Pending, &[])).is_empty());
    assert!(
        read(checked(7, "b2", PullRequestChecks::Pending, &[])).is_empty(),
        "a new commit is no letter"
    );
    let failed = checked(
        7,
        "b2",
        PullRequestChecks::Failed,
        &["verify / rust", "verify / journey"],
    );
    assert_eq!(
        read(failed.clone()),
        vec!["mission:mission-1:ci:fix:7:b2:failed:sender"]
    );
    assert!(read(failed.clone()).is_empty(), "the same read again");
    assert!(read(checked(7, "b2", PullRequestChecks::Pending, &[])).is_empty());
    assert!(read(checked(7, "b2", PullRequestChecks::Unknown, &[])).is_empty());
    assert!(
        read(failed).is_empty(),
        "a rerun failing again on the same commit"
    );
    assert!(
        read(checked(7, "b2", PullRequestChecks::Passing, &[])).is_empty(),
        "a pass is no letter: the node's readiness is"
    );
    // A commit whose CI ended between two reads is still told.
    assert_eq!(
        read(checked(7, "c3", PullRequestChecks::Failed, &[])),
        vec!["mission:mission-1:ci:fix:7:c3:failed:sender"]
    );
    // A review asking for changes still tells, with no CI result of its own.
    let mut asked = pull(
        7,
        "c3",
        PullRequestBadge::Open,
        Some(ReviewDecision::ChangesRequested),
    );
    asked.checks = PullRequestChecks::Passing;
    assert_eq!(
        read(github(vec![asked], false)),
        vec!["mission:mission-1:changes_requested:fix:7:c3:1:sender"]
    );
}

/// A CI letter's first line names the commit and the result, and a
/// failure names the checks that failed, counting those past the first
/// eight; a cancellation no run replaced is told apart from a failure.
#[test]
fn a_ci_letter_names_the_commit_the_result_and_the_failed_checks() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Fix the bug"}),
    )
    .unwrap();
    command(&mut runtime, "sender", plan()).unwrap();
    command(&mut runtime, "sender", json!({"op": "start"})).unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "fix", "patch": {"pr": 7}}),
    )
    .unwrap();
    let node = crate::node::TEST_NODE;
    let names: Vec<String> = (0..10).map(|index| format!("job {index}")).collect();
    let mut failed: Vec<&str> = names.iter().map(String::as_str).collect();
    failed.push("job 0");
    runtime.note_mission_pulls(node, &checked(7, "a1", PullRequestChecks::Pending, &[]));
    // Each result updates the node's one cell; the Conductor reads each.
    let mut told: Vec<String> = Vec::new();
    let read = |runtime: &mut Runtime, told: &mut Vec<String>| {
        for cell in runtime.take_conductor_cells("mission-1") {
            told.push(cell.line.lines().next().unwrap().to_owned());
        }
    };
    runtime.note_mission_pulls(
        node,
        &checked(7, "1234567890ab", PullRequestChecks::Failed, &failed),
    );
    read(&mut runtime, &mut told);
    let mut cancelled = pull(7, "abcdef123456", PullRequestBadge::Open, None);
    cancelled.checks = PullRequestChecks::Failed;
    cancelled.work.checks_cancelled = true;
    cancelled.work.failed_checks = vec![crate::model::PrFailedCheck {
        name: Some("verify".into()),
        url: None,
    }];
    runtime.note_mission_pulls(node, &github(vec![cancelled], false));
    read(&mut runtime, &mut told);
    // A pass is no letter of its own.
    runtime.note_mission_pulls(node, &checked(7, "fedcba", PullRequestChecks::Passing, &[]));
    read(&mut runtime, &mut told);

    let at = r#"(mission mission-1 "Fix the bug", node fix)."#;
    assert_eq!(
        told,
        [
            format!(
                "PR #7: CI failed on commit 1234567: job 0, job 1, job 2, job 3, job 4, job 5, job 6, job 7 and 2 more {at}"
            ),
            format!("PR #7: CI was cancelled on commit abcdef1 and no run replaced it {at}"),
        ]
    );
}

/// Mission `mission-1`, started, whose node `fix` holds pull request 7.
fn fixing_seven(runtime: &mut Runtime) {
    command(
        runtime,
        "sender",
        json!({"op": "create", "title": "Fix the bug"}),
    )
    .unwrap();
    command(runtime, "sender", plan()).unwrap();
    command(runtime, "sender", json!({"op": "start"})).unwrap();
    command(
        runtime,
        "sender",
        json!({"op": "node", "node": "fix", "patch": {"pr": 7}}),
    )
    .unwrap();
}

/// The pull request 7 at `head` whose checks failed while a workflow still
/// runs, or not, the failed ones named `failed`.
fn failed_running(head: &str, running: bool, failed: &[&str]) -> GithubSnapshot {
    let mut answer = checked(7, head, PullRequestChecks::Failed, failed);
    answer.projects[0].pull_requests[0].work.checks_running = running;
    answer
}

/// A failure ranks first among a head's checks, so one workflow failing
/// while another still runs is not the CI's end: the letter waits for it
/// and names every check that failed (with-hide/hide#2089 review 1).
#[test]
fn a_ci_letter_waits_for_every_workflow_on_the_head_to_end() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    fixing_seven(&mut runtime);
    let node = crate::node::TEST_NODE;
    runtime.note_mission_pulls(node, &checked(7, "b2", PullRequestChecks::Pending, &[]));
    assert!(
        runtime
            .note_mission_pulls(node, &failed_running("b2", true, &["static-design"]))
            .is_empty(),
        "verify still runs"
    );
    assert_eq!(
        runtime.note_mission_pulls(
            node,
            &failed_running("b2", false, &["static-design", "rust workspace"])
        ),
        vec!["mission:mission-1:ci:fix:7:b2:failed:sender"]
    );
    let mission = runtime.missions.book.get("mission-1").unwrap();
    let body = crate::runtime::missions::wake_body(mission, mission.wakes.last().unwrap());
    assert!(
        body.starts_with("PR #7: CI failed on commit b2: static-design, rust workspace "),
        "{body}"
    );
}

/// One rule decides a head's CI end for the finish line and the letter
/// alike: a failed check while another still runs leaves the ci line open,
/// spends no rerun and sends no letter; the end closes both together.
#[test]
fn a_failure_beside_a_running_check_keeps_the_ci_line_open_like_the_letter() {
    use crate::mission_criteria::{CriterionKind, CriterionState};
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    fixing_seven(&mut runtime);
    let node = crate::node::TEST_NODE;
    let ci = |runtime: &Runtime| {
        let mission = runtime.missions.book.get("mission-1").unwrap();
        let fix = mission.nodes().find(|node| node.key == "fix").unwrap();
        let line = fix
            .criteria
            .iter()
            .find(|line| line.kind == CriterionKind::Ci)
            .unwrap()
            .clone();
        (line.state, line.reruns)
    };
    runtime.note_mission_pulls(node, &checked(7, "b2", PullRequestChecks::Pending, &[]));
    assert!(
        runtime
            .note_mission_pulls(node, &failed_running("b2", true, &["static-design"]))
            .is_empty()
    );
    assert_eq!(ci(&runtime), (CriterionState::Open, 0), "verify still runs");
    assert_eq!(
        runtime
            .note_mission_pulls(node, &failed_running("b2", false, &["static-design"]))
            .len(),
        1
    );
    assert_eq!(ci(&runtime), (CriterionState::Fail, 0));
}

/// A CI letter the Conductor's full queue refuses is not told: the next
/// read after the queue has room tells it, once.
#[test]
fn a_ci_result_refused_by_a_full_queue_is_told_once_there_is_room() {
    use crate::missions::{PENDING_WAKE_LIMIT, PendingWake, WakeEvent};
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    fixing_seven(&mut runtime);
    let node = crate::node::TEST_NODE;
    runtime.note_mission_pulls(node, &checked(7, "b2", PullRequestChecks::Pending, &[]));
    let mission = runtime.missions.book.get_mut("mission-1").unwrap();
    mission.wakes = (0..PENDING_WAKE_LIMIT)
        .map(|at| PendingWake {
            seq: at as u64 + 1,
            node: format!("docs-{at}"),
            pr: None,
            repo: None,
            event: WakeEvent::NewHead,
            head: None,
            to: None,
            reason: None,
            why: None,
            action: None,
            warning: None,
            ci: None,
            line: None,
            key: Some(format!("filler:{at}")),
            since_unix_ms: None,
            notified: false,
            opened_seq: None,
            round: None,
            owed: Vec::new(),
            handed_back: None,
        })
        .collect();
    let failed = checked(7, "b2", PullRequestChecks::Failed, &["verify"]);
    assert!(
        runtime.note_mission_pulls(node, &failed).is_empty(),
        "the queue is full"
    );
    runtime
        .missions
        .book
        .get_mut("mission-1")
        .unwrap()
        .wakes
        .clear();
    assert_eq!(
        runtime.note_mission_pulls(node, &failed),
        vec!["mission:mission-1:ci:fix:7:b2:failed:sender"],
        "told once there is room"
    );
    assert!(
        runtime.note_mission_pulls(node, &failed).is_empty(),
        "told once"
    );
}

/// A pull request whose CI already ended when Hide first reads it, as when
/// it was named before the list held it, is told: only a merge or a review
/// starts from the first answer (with-hide/hide#2089 review 2).
#[test]
fn a_ci_result_hide_reads_first_is_told() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    fixing_seven(&mut runtime);
    let node = crate::node::TEST_NODE;
    assert_eq!(
        runtime.note_mission_pulls(
            node,
            &checked(7, "b2", PullRequestChecks::Failed, &["verify"])
        ),
        vec!["mission:mission-1:ci:fix:7:b2:failed:sender"]
    );
    assert!(
        runtime
            .note_mission_pulls(
                node,
                &checked(7, "b2", PullRequestChecks::Failed, &["verify"])
            )
            .is_empty()
    );
}

/// One result on one commit is told once for good: the mission remembers
/// it, so a failure, a pass and the same failure again send no third
/// letter, after the first letters left the record and with no letter to
/// match it against (with-hide/hide#2089 review 3). The same reads keep the
/// node's last push (with-hide/hide-private#552): results on one commit move
/// it not, a new commit does.
#[test]
fn a_result_told_on_a_commit_is_never_told_again() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    fixing_seven(&mut runtime);
    let node = crate::node::TEST_NODE;
    let pushed = |runtime: &Runtime| {
        let mission = runtime.missions.book.get("mission-1").unwrap();
        let fix = mission.nodes().find(|node| node.key == "fix").unwrap();
        fix.pushed_at_unix_ms
    };
    let failed = checked(7, "b2", PullRequestChecks::Failed, &["verify"]);
    let passed = checked(7, "b2", PullRequestChecks::Passing, &[]);
    runtime.note_mission_pulls(node, &checked(7, "b2", PullRequestChecks::Pending, &[]));
    let first = pushed(&runtime);
    assert!(first.is_some(), "the first head read starts the push clock");
    assert_eq!(runtime.note_mission_pulls(node, &failed).len(), 1);
    assert!(
        runtime.note_mission_pulls(node, &passed).is_empty(),
        "a pass is no letter"
    );
    // The pass resolved the failure's cell and is no news of its own.
    let cells = runtime.take_conductor_cells("mission-1");
    assert!(cells.is_empty(), "{cells:?}");
    let stored: crate::missions::MissionBook =
        serde_json::from_value(serde_json::to_value(&runtime.missions.book).unwrap()).unwrap();
    runtime.missions.book = stored;
    assert!(runtime.note_mission_pulls(node, &failed).is_empty());
    assert!(runtime.note_mission_pulls(node, &passed).is_empty());
    assert!(
        runtime
            .missions
            .book
            .get("mission-1")
            .unwrap()
            .wakes
            .is_empty()
    );
    assert_eq!(pushed(&runtime), first, "results on one commit are no push");
    let fix = |runtime: &mut Runtime| {
        let mission = runtime.missions.book.get_mut("mission-1").unwrap();
        mission
            .nodes
            .iter_mut()
            .find(|node| node.key == "fix")
            .unwrap()
            .pushed_at_unix_ms = Some(1);
    };
    fix(&mut runtime);
    // A new commit is a push, and its results are news again.
    assert_eq!(
        runtime.note_mission_pulls(
            node,
            &checked(7, "c3", PullRequestChecks::Failed, &["verify"])
        ),
        vec!["mission:mission-1:ci:fix:7:c3:failed:sender"]
    );
    assert!(
        pushed(&runtime) > Some(1),
        "a new commit moves the push clock"
    );
}

/// A mission whose project is on another device shows that device's pull
/// request, as GitHub answered for that device's project, never this
/// machine's read of the same path, and its map is stale only while the
/// device does not answer.
#[test]
fn a_mission_on_another_device_shows_that_devices_pull_request() {
    const DEVICE: &str = "mbp";
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Fix the bug"}),
    )
    .unwrap();
    command(&mut runtime, "sender", plan()).unwrap();
    command(&mut runtime, "sender", json!({"op": "start"})).unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "fix", "patch": {"pr": 7}}),
    )
    .unwrap();
    runtime.missions.book.missions[0].device_id = DEVICE.into();
    runtime.github = github(vec![pull(7, "a1", PullRequestBadge::Open, None)], false);
    let mut on_device = pull(7, "b2", PullRequestBadge::Merged, None);
    on_device.url = "https://github.com/acme/device/pull/7".into();
    runtime
        .device_github
        .insert(DEVICE.into(), github(vec![on_device], false));
    let fix = |runtime: &Runtime| {
        let view = runtime.mission_view_of("mission-1").unwrap();
        let node = view
            .nodes
            .into_iter()
            .find(|node| node.key == "fix")
            .unwrap();
        (node.pr_url, view.stale)
    };

    assert_eq!(
        fix(&runtime),
        (
            Some("https://github.com/acme/device/pull/7".to_owned()),
            true
        ),
        "the device's read, stale while the device does not answer"
    );
    runtime
        .snapshot
        .status
        .remote
        .push(crate::model::RemoteStatusSnapshot {
            target_id: DEVICE.into(),
            state: "connected".into(),
            message: None,
            session: None,
            files: crate::model::RemoteFileListSnapshot::idle(),
            catalog: Default::default(),
            unreachable_since_unix_ms: None,
        });
    assert_eq!(
        fix(&runtime),
        (
            Some("https://github.com/acme/device/pull/7".to_owned()),
            false
        )
    );
}

/// A Conductor conducts one open mission, which its commands and starts
/// mean when they name none: a change to a done one while it conducts
/// another tells it, and neither that change nor `reopen` opens a second.
#[test]
fn a_done_mission_does_not_open_beside_its_conductors_open_one() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "First"}),
    )
    .unwrap();
    command(&mut runtime, "sender", plan()).unwrap();
    command(&mut runtime, "sender", json!({"op": "start"})).unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "fix", "patch": {"pr": 7}}),
    )
    .unwrap();
    let node = crate::node::TEST_NODE;
    runtime.note_mission_pulls(
        node,
        &github(vec![pull(7, "a1", PullRequestBadge::Open, None)], false),
    );
    without_gate(&mut runtime);
    command(
        &mut runtime,
        "sender",
        json!({"op": "close", "end": "done"}),
    )
    .unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Second"}),
    )
    .unwrap();

    let pushed = checked(7, "b2", PullRequestChecks::Failed, &[]);
    assert_eq!(
        runtime.note_mission_pulls(node, &pushed),
        vec!["mission:mission-1:ci:fix:7:b2:failed:sender"],
        "the Conductor is still told"
    );
    let status = |runtime: &Runtime, id: &str| runtime.missions.book.get(id).unwrap().status;
    assert_eq!(status(&runtime, "mission-1"), MissionStatus::Done);
    assert_eq!(
        command(
            &mut runtime,
            "sender",
            json!({"op": "reopen", "mission": "mission-1"})
        )
        .unwrap_err(),
        "mission_already_conducting"
    );
    assert_eq!(status(&runtime, "mission-1"), MissionStatus::Done);
    // What names no mission still means the open one.
    let (shown, _) = command(&mut runtime, "sender", json!({"op": "show"})).unwrap();
    assert_eq!(shown["mission"]["id"], "mission-2");
}

/// A wake is kept in the record until its letter is in the Conductor's
/// inbox: with no sending here, each change is still waiting, a restart
/// reads them back, and only a delivered one leaves. The same change asked
/// for twice on one head is two wakes, not one swallowed by the first's
/// letter.
#[test]
fn a_missions_wake_waits_in_the_record_until_its_letter_is_delivered() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Fix the bug"}),
    )
    .unwrap();
    command(&mut runtime, "sender", plan()).unwrap();
    command(&mut runtime, "sender", json!({"op": "start"})).unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "fix", "patch": {"pr": 7}}),
    )
    .unwrap();
    let node = crate::node::TEST_NODE;
    // CI that runs on: these wakes are the review's alone.
    let open = checked(7, "a1", PullRequestChecks::Pending, &[]);
    let mut asked = pull(
        7,
        "a1",
        PullRequestBadge::Open,
        Some(ReviewDecision::ChangesRequested),
    );
    asked.checks = PullRequestChecks::Pending;
    let asked = github(vec![asked], false);
    // A second ask on the same head is news again: GitHub's time of the
    // pull request moved with it.
    let mut asked_again = pull(
        7,
        "a1",
        PullRequestBadge::Open,
        Some(ReviewDecision::ChangesRequested),
    );
    asked_again.updated_at_unix_ms = Some(2);
    asked_again.checks = PullRequestChecks::Pending;
    let asked_again = github(vec![asked_again], false);
    runtime.note_mission_pulls(node, &open);
    let first = runtime.note_mission_pulls(node, &asked);
    runtime.note_mission_pulls(node, &open);
    let second = runtime.note_mission_pulls(node, &asked_again);
    assert_eq!(first.len(), 1);
    assert_eq!(second.len(), 1);
    assert_ne!(first, second, "a second ask is its own letter");

    let waiting = |runtime: &Runtime| {
        runtime
            .missions
            .book
            .get("mission-1")
            .unwrap()
            .wakes
            .iter()
            .map(|wake| wake.seq)
            .collect::<Vec<_>>()
    };
    // The second ask updates the node's one cell rather than adding one.
    assert_eq!(waiting(&runtime), [2]);
    let stored: crate::missions::MissionBook =
        serde_json::from_value(serde_json::to_value(&runtime.missions.book).unwrap()).unwrap();
    assert_eq!(
        stored.get("mission-1").unwrap().wakes.len(),
        1,
        "a restart reads it back"
    );
    // Read, a standing cell stays until its cause goes, but is not given
    // again unchanged.
    assert_eq!(runtime.take_conductor_cells("mission-1").len(), 1);
    assert!(runtime.take_conductor_cells("mission-1").is_empty());
    assert_eq!(waiting(&runtime), [2]);

    // A Conductor that takes the mission over is the recipient its wakes
    // name, so none is taken for a letter its predecessor was sent.
    runtime.delivery_observations.remove("sender");
    command(
        &mut runtime,
        "recipient",
        json!({"op": "take", "mission": "mission-1"}),
    )
    .unwrap();
    runtime.note_mission_pulls(node, &open);
    let after = runtime.note_mission_pulls(node, &asked);
    assert_eq!(after.len(), 1);
    assert!(after[0].ends_with(":recipient"), "{after:?}");
}

#[test]
fn a_cancelled_missions_pull_request_wakes_no_one() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Fix the bug"}),
    )
    .unwrap();
    command(&mut runtime, "sender", plan()).unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "fix", "patch": {"pr": 7, "status": "working"}}),
    )
    .unwrap();
    let node = crate::node::TEST_NODE;
    runtime.note_mission_pulls(
        node,
        &github(vec![pull(7, "a1", PullRequestBadge::Open, None)], false),
    );
    command(
        &mut runtime,
        "sender",
        json!({"op": "close", "end": "cancelled"}),
    )
    .unwrap();
    assert!(
        runtime
            .note_mission_pulls(
                node,
                &github(vec![pull(7, "b2", PullRequestBadge::Merged, None)], false)
            )
            .is_empty()
    );
    let mission = runtime.missions.book.get("mission-1").unwrap();
    assert_eq!(mission.status, MissionStatus::Cancelled);
    assert_eq!(mission.nodes[1].status, NodeStatus::Working);
}

#[test]
fn a_mission_goes_with_its_conductors_deleted_session() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Fix the bug"}),
    )
    .unwrap();
    command(&mut runtime, "sender", plan()).unwrap();
    // The pane's row has no session id here; the Conductor's own native
    // identity names the session the mission goes with.
    let native = runtime.delivery_observations["sender"]
        .actor
        .session
        .clone()
        .unwrap();
    assert_eq!(
        runtime.missions.book.missions[0]
            .conductor
            .session
            .as_ref()
            .map(|session| session.session_id.as_str()),
        Some(native.as_str())
    );
    // The operator's mission screen shows it.
    let id = runtime.missions.book.missions[0].id.clone();
    assert!(
        runtime
            .mission_shown(super::super::mission_events::MissionShownPayload { mission: Some(id) })
    );

    assert!(!runtime.drop_missions_of(&[(crate::node::TEST_NODE.into(), "another".into())]));
    assert!(runtime.drop_missions_of(&[(crate::node::TEST_NODE.into(), native)]));
    assert!(runtime.missions.book.missions.is_empty());
    assert_eq!(
        runtime.missions.shown, None,
        "the screen's detail of a deleted mission sends nothing"
    );
}

#[test]
fn conductor_settings_out_of_range_are_not_kept() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    let mut settings = runtime.snapshot.ui_state.conductor_settings.clone();
    settings.concurrency = 0;
    assert!(runtime.set_conductor_settings(settings.clone()));
    assert_eq!(runtime.snapshot.ui_state.conductor_settings.concurrency, 4);
    settings.concurrency = 6;
    assert!(runtime.set_conductor_settings(settings.clone()));
    assert_eq!(runtime.snapshot.ui_state.conductor_settings.concurrency, 6);
    assert!(
        !runtime.set_conductor_settings(settings),
        "the same settings change nothing"
    );
}

/// Each edit in Settings › Mission sends only what it changes, so a second
/// edit sent before the first one's echo keeps the first.
#[test]
fn conductor_settings_change_only_what_an_edit_sends() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    let event = |payload: Value| {
        serde_json::to_vec(
            &json!({"schema_version": 2, "kind": "conductor_settings_set", "payload": payload}),
        )
        .unwrap()
    };
    assert!(runtime.dispatch_json(&event(json!({"concurrency": 6}))));
    assert!(runtime.dispatch_json(&event(json!({"default_scope": "merge"}))));
    assert!(runtime.dispatch_json(&event(json!({"default_strength": "thorough"}))));
    assert!(runtime.snapshot.ui_state.conductor_settings.clean_merged);
    assert!(runtime.dispatch_json(&event(json!({"clean_merged": false}))));
    assert!(runtime.dispatch_json(&event(json!({"map_flow": "across"}))));
    let settings = &runtime.snapshot.ui_state.conductor_settings;
    assert_eq!(settings.concurrency, 6);
    assert_eq!(settings.default_scope, crate::missions::MissionScope::Merge);
    assert_eq!(settings.default_strength, Strength::Thorough);
    assert!(!settings.clean_merged);
    assert_eq!(settings.map_flow, crate::missions::MapFlow::Across);
}

/// A mission whose node `fix` is done with pull request 7, which GitHub
/// answers with `badge` on a fresh list unless `github` says otherwise.
fn done_with_pull(runtime: &mut Runtime) {
    command(runtime, "sender", json!({"op": "create", "title": "Fix"})).unwrap();
    command(
        runtime,
        "sender",
        json!({"op": "plan", "plan": {"nodes": [
            {"key": "fix", "title": "Fix it", "kind": "change", "criteria": ["it works"], "delivery": "pr"},
        ]}}),
    )
    .unwrap();
    command(runtime, "sender", json!({"op": "start"})).unwrap();
    without_gate(runtime);
    command(
        runtime,
        "sender",
        json!({"op": "node", "node": "fix", "patch": {"pr": 7, "status": "done"}}),
    )
    .unwrap();
}

fn merged_fix() -> crate::runtime::mission_cleanup::Target {
    crate::runtime::mission_cleanup::Target {
        mission: "mission-1".into(),
        node: "fix".into(),
        machine: crate::node::TEST_NODE.into(),
        root: PROJECT.into(),
        branch: "fix".into(),
    }
}

/// Review S12 (PRD mission-multi-repo D-12, D-13): on a device that holds
/// two clones of the node's repository, cleanup retires the merged branch
/// in the clone its worker ran in, never the first one listed, and none
/// when Hide cannot tell which.
#[test]
fn a_merged_branch_is_retired_in_the_device_clone_its_worker_ran_in() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    done_with_pull(&mut runtime);
    let mut read = repository_read(PROJECT, Some("R_1"));
    read.projects[0].pull_requests = vec![pull(7, "a1", PullRequestBadge::Merged, None)];
    runtime.github = read;
    runtime
        .snapshot
        .status
        .remote
        .push(device_status("connected", Vec::new()));
    let (first, second) = ("/Users/example/fixture", "/Users/example/fixture-2");
    let mut clones = repository_read(first, Some("R_1"));
    clones
        .projects
        .extend(repository_read(second, Some("R_1")).projects);
    runtime.device_github.insert(DEVICE.into(), clones);
    let mut listed = crate::device_catalog::DeviceWorktrees::default();
    for root in [first, second] {
        listed.projects.insert(
            root.into(),
            crate::model::ProjectWorktreesSnapshot {
                root_path: root.into(),
                worktrees: vec![crate::model::WorktreeSnapshot {
                    path: format!("{root}.worktrees/fix"),
                    ..Default::default()
                }],
                ..Default::default()
            },
        );
    }
    runtime.device_worktrees.insert(DEVICE.into(), listed);
    let worker = |runtime: &mut Runtime, project: Option<String>| {
        let (_, mut record) = far_agent("agent-9", "far");
        record.project = project;
        let mut ledger = (*runtime.delivery_state().unwrap()).clone();
        ledger.agents.retain(|row| row.id != "agent-9");
        ledger.agents.push(record);
        runtime.delivery_ledger = Ok(Arc::new(ledger));
        runtime.missions.book.missions[0].nodes[0].agent_id = Some("agent-9".into());
    };
    let on_device = |runtime: &Runtime| -> Vec<String> {
        runtime
            .mission_cleanup_targets()
            .into_iter()
            .filter(|target| target.machine == DEVICE)
            .map(|target| target.root)
            .collect()
    };
    worker(&mut runtime, Some(format!("{second}.worktrees/fix")));
    assert_eq!(on_device(&runtime), [second]);
    worker(&mut runtime, None);
    assert!(
        on_device(&runtime).is_empty(),
        "two clones and no registration: none guessed"
    );
    // The worker's clone gone from the device's list: the other clone is
    // never taken in its place.
    worker(&mut runtime, Some(format!("{second}.worktrees/fix")));
    runtime
        .device_worktrees
        .get_mut(DEVICE)
        .unwrap()
        .projects
        .remove(second);
    runtime
        .device_github
        .insert(DEVICE.into(), repository_read(first, Some("R_1")));
    assert!(on_device(&runtime).is_empty(), "{:?}", on_device(&runtime));
}

/// Operator decision 2026-11-02: with the switch on, a done node's merged
/// branch is retired, and only on GitHub's fresh answer holding every pull
/// request the node names merged or closed; off, missions retire nothing.
#[test]
fn a_done_nodes_merged_worktree_is_retired_only_on_githubs_answer_and_with_the_switch_on() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    done_with_pull(&mut runtime);
    let targets = |runtime: &mut Runtime, github: GithubSnapshot| {
        runtime.github = github;
        runtime.mission_cleanup_targets()
    };
    let merged = || vec![pull(7, "a1", PullRequestBadge::Merged, None)];

    assert_eq!(
        targets(&mut runtime, github(merged(), false)),
        [merged_fix()]
    );
    // GitHub's answer is missing: never read, stale, or without the PR.
    assert!(targets(&mut runtime, GithubSnapshot::default()).is_empty());
    assert!(targets(&mut runtime, github(merged(), true)).is_empty());
    let mut unread = github(merged(), false);
    unread.projects[0].pull_requests_read = false;
    assert!(targets(&mut runtime, unread).is_empty());
    assert!(targets(&mut runtime, github(Vec::new(), false)).is_empty());
    // Not merged yet: open, or closed without its merge.
    let open = vec![pull(7, "a1", PullRequestBadge::Open, None)];
    assert!(targets(&mut runtime, github(open, false)).is_empty());
    let closed = vec![pull(7, "a1", PullRequestBadge::Closed, None)];
    assert!(targets(&mut runtime, github(closed, false)).is_empty());
    // Another open pull request on the same branch holds it.
    let follow_up = pull(8, "b1", PullRequestBadge::Open, None);
    assert!(
        targets(
            &mut runtime,
            github(vec![merged().remove(0), follow_up], false)
        )
        .is_empty()
    );

    runtime.snapshot.ui_state.conductor_settings.clean_merged = false;
    assert!(targets(&mut runtime, github(merged(), false)).is_empty());
    runtime.snapshot.ui_state.conductor_settings.clean_merged = true;
    // A node back at work is not retired.
    runtime.missions.book.get_mut("mission-1").unwrap().nodes[0].status = NodeStatus::Working;
    assert!(targets(&mut runtime, github(merged(), false)).is_empty());
}

/// A mission whose node `fix` is a done direct change on branch `fix`,
/// read in the destination at `HEAD` when `landed`.
fn done_direct(runtime: &mut Runtime, landed: bool) {
    command(runtime, "sender", json!({"op": "create", "title": "Fix"})).unwrap();
    command(
        runtime,
        "sender",
        json!({"op": "plan", "plan": {"nodes": [
            {"key": "fix", "title": "Fix it", "kind": "change", "criteria": ["it works"], "delivery": "direct"},
        ]}}),
    )
    .unwrap();
    command(runtime, "sender", json!({"op": "start"})).unwrap();
    without_gate(runtime);
    command(
        runtime,
        "sender",
        json!({"op": "node", "node": "fix", "patch": {"status": "done", "branch": "fix"}}),
    )
    .unwrap();
    if landed {
        let node = &mut runtime.missions.book.get_mut("mission-1").unwrap().nodes[0];
        node.in_main = Some(crate::missions::Landed {
            branch: "fix".into(),
            commit: HEAD.into(),
        });
    }
}

/// The fixture mission's first node.
fn first_node(runtime: &mut Runtime) -> &mut NodeState {
    &mut runtime.missions.book.get_mut("mission-1").unwrap().nodes[0]
}

/// PRD mission-destination D-48, B51: with the switch on, a done direct
/// change's worktree is retired once Hide read its branch in the
/// destination, with no GitHub answer needed; not before, not for a branch
/// it no longer names, not while it works again, and nothing while the
/// switch is off.
#[test]
fn a_direct_changes_worktree_is_retired_once_its_branch_is_read_in_the_destination() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    done_direct(&mut runtime, false);
    assert!(
        runtime.github.projects.is_empty(),
        "no GitHub answer at all"
    );
    assert!(
        runtime.mission_cleanup_targets().is_empty(),
        "not read in yet"
    );

    first_node(&mut runtime).in_main = Some(crate::missions::Landed {
        branch: "fix".into(),
        commit: HEAD.into(),
    });
    assert_eq!(runtime.mission_cleanup_targets(), [merged_fix()]);

    // A branch the node no longer names was read for another.
    first_node(&mut runtime).branch = Some("fix-2".into());
    assert!(runtime.mission_cleanup_targets().is_empty());
    first_node(&mut runtime).branch = Some("fix".into());

    runtime.snapshot.ui_state.conductor_settings.clean_merged = false;
    assert!(runtime.mission_cleanup_targets().is_empty(), "switched off");
    runtime.snapshot.ui_state.conductor_settings.clean_merged = true;

    first_node(&mut runtime).status = NodeStatus::Working;
    assert!(runtime.mission_cleanup_targets().is_empty(), "back at work");
}

/// B51: a direct change's worktree that holds changes stays for the run;
/// one an agent or a program is in stays and is tried again.
#[test]
fn a_direct_changes_worktree_in_use_is_tried_again_and_one_with_changes_is_kept() {
    use crate::runtime::worktree_retire::{Kept, Outcome, Retirement};
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    done_direct(&mut runtime, true);
    for (outcome, again) in [
        (Outcome::Kept(Kept::AgentInside), true),
        (Outcome::Kept(Kept::ProgramRunning), true),
        (Outcome::Kept(Kept::Uncommitted), false),
    ] {
        let retirement = Retirement {
            path: Some(format!("{PROJECT}-fix")),
            outcome: outcome.clone(),
        };
        runtime.note_mission_cleanup(vec![(merged_fix(), retirement)], false);
        assert_eq!(
            runtime.mission_cleanup_targets() == [merged_fix()],
            again,
            "{outcome:?}"
        );
    }
}

/// The project's node as a close's pull meets it: the fetch, the
/// checkout's read and the catch-up answer as for a checkout two commits
/// behind `origin/feat/login`; every one is recorded, and the first waits
/// until the test lets it go.
struct PullNode {
    calls: Mutex<Vec<&'static str>>,
    gate: Mutex<Option<std::sync::mpsc::Receiver<()>>>,
    /// How far the checkout reads behind its destination.
    behind: Mutex<u32>,
}

impl PullNode {
    fn held() -> (Arc<Self>, std::sync::mpsc::Sender<()>) {
        let (release, gate) = std::sync::mpsc::channel();
        let node = Arc::new(Self {
            calls: Mutex::new(Vec::new()),
            gate: Mutex::new(Some(gate)),
            behind: Mutex::new(2),
        });
        (node, release)
    }

    fn calls(&self) -> Vec<&'static str> {
        self.calls.lock().unwrap().clone()
    }
}

impl crate::node_access::NodeLink for PullNode {
    fn call(
        &self,
        call: hide_node_link::protocol::Call,
        _timeout: Duration,
    ) -> Result<crate::node_access::LinkAnswer, crate::node_access::LinkError> {
        use hide_node_link::protocol::Call;
        // The mission's other readers (its branches, read off the lock too)
        // are not the pull's: they find no node.
        if !matches!(
            call,
            Call::FetchRemote { .. } | Call::CheckoutGit { .. } | Call::BranchCatchUp { .. }
        ) {
            return Err(crate::node_access::LinkError::NotConnected(
                "not the pull's call".into(),
            ));
        }
        let gate = self.gate.lock().unwrap().take();
        if let Some(gate) = gate {
            gate.recv().unwrap();
        }
        let (name, answer) = match call {
            Call::FetchRemote { .. } => ("fetch", json!({"outcome": "fetched"})),
            Call::CheckoutGit { .. } => (
                "read",
                serde_json::to_value(hide_node_link::worktrees::CheckoutGit {
                    head_sha: Some(HEAD.into()),
                    branch: Some("feat/login".into()),
                    upstream: Some("origin/feat/login".into()),
                    upstream_state: "tracked".into(),
                    ahead: Some(0),
                    behind: Some(*self.behind.lock().unwrap()),
                    ..Default::default()
                })
                .unwrap(),
            ),
            Call::BranchCatchUp { .. } => (
                "catch_up",
                json!({"outcome": "updated", "commit": "b".repeat(40)}),
            ),
            other => panic!("the pull asked {other:?}"),
        };
        self.calls.lock().unwrap().push(name);
        Ok(crate::node_access::LinkAnswer::Parsed(answer))
    }
}

/// The fixture's project with its checkout on `feat/login`, the branch a
/// mission made there sends its results to.
fn on_feat_login(runtime: &mut Runtime) {
    let project = &mut runtime.worktree_catalog.projects[0];
    project.base_branch = Some("main".into());
    project.worktrees = vec![crate::model::WorktreeSnapshot {
        path: PROJECT.into(),
        branch: Some("feat/login".into()),
        ..Default::default()
    }];
}

/// PRD mission-destination B34, B38, D-43: a mission waiting on its direct
/// change closes as done once Hide reads the branch in the destination, and
/// that close hands the pull of the operator's checkout to a worker: the
/// close is made and the runtime is free while the pull waits on its node,
/// the pull fetches, reads and catches up in that order, and its line ends
/// the report. The earlier `merge_wait` close, with nothing in the
/// destination yet, asked the node nothing (D-47).
#[test]
fn a_close_hands_the_pull_to_a_worker_off_the_lock_and_its_line_ends_the_report() {
    use crate::runtime::mission_outside::Found;
    let fixture = conducting();
    let (node, release) = PullNode::held();
    let mut runtime = fixture.runtime.lock().unwrap();
    runtime.use_own_node(node.clone());
    runtime.install_worker_context(Arc::downgrade(&fixture.runtime), ChangeNotifier::noop());
    on_feat_login(&mut runtime);
    done_direct(&mut runtime, false);
    assert_eq!(
        runtime
            .missions
            .book
            .get("mission-1")
            .unwrap()
            .blueprint
            .destination
            .as_deref(),
        Some("feat/login")
    );
    command(
        &mut runtime,
        "sender",
        json!({"op": "close", "end": "merge_wait", "report": "Done."}),
    )
    .unwrap();
    land(&mut runtime, "fix", Found::InMain(Some(HEAD.into())));
    let status = |runtime: &Runtime| runtime.missions.book.get("mission-1").unwrap().status;
    assert_eq!(status(&runtime), MissionStatus::Done);
    drop(runtime);

    // The pull's first call waits on the gate: the close was made without
    // it, and the runtime can be taken while it waits.
    wait_for("the pull's worker to reach the node", || {
        node.gate.lock().unwrap().is_none()
    });
    let runtime = fixture.runtime.lock().unwrap();
    assert_eq!(status(&runtime), MissionStatus::Done);
    assert_eq!(
        runtime
            .missions
            .book
            .get("mission-1")
            .unwrap()
            .report
            .as_deref(),
        Some("Done.")
    );
    drop(runtime);

    release.send(()).unwrap();
    let report = || {
        fixture
            .runtime
            .lock()
            .unwrap()
            .missions
            .book
            .get("mission-1")
            .unwrap()
            .report
            .clone()
    };
    wait_for("the pull's line in the report", || {
        report().is_some_and(|report| report != "Done.")
    });
    assert_eq!(
        report().as_deref(),
        Some("Done.\n\nYour folder is up to date too (pulled 2 commits)")
    );
    assert_eq!(node.calls(), ["fetch", "read", "catch_up"]);
}

/// A mission Hide closed as done, pulling the checkout forward, and that
/// its Conductor then closes again with its final report: the second pull
/// finds the checkout current and the report keeps the one line that says
/// what the first took, after the Conductor's new words.
#[test]
fn a_second_close_that_finds_the_checkout_current_keeps_the_pulled_line() {
    use crate::runtime::mission_outside::Found;
    let fixture = conducting();
    let (node, release) = PullNode::held();
    release.send(()).unwrap();
    let mut runtime = fixture.runtime.lock().unwrap();
    runtime.use_own_node(node.clone());
    runtime.install_worker_context(Arc::downgrade(&fixture.runtime), ChangeNotifier::noop());
    on_feat_login(&mut runtime);
    done_direct(&mut runtime, false);
    command(
        &mut runtime,
        "sender",
        json!({"op": "close", "end": "merge_wait", "report": "Done."}),
    )
    .unwrap();
    land(&mut runtime, "fix", Found::InMain(Some(HEAD.into())));
    drop(runtime);
    let read = || {
        let runtime = fixture.runtime.lock().unwrap();
        let report = runtime
            .missions
            .book
            .get("mission-1")
            .unwrap()
            .report
            .clone();
        (runtime.missions.pulls.idle(), report)
    };
    wait_for("the first pull", || node.calls().len() == 3 && read().0);
    assert_eq!(
        read().1.as_deref(),
        Some("Done.\n\nYour folder is up to date too (pulled 2 commits)")
    );

    *node.behind.lock().unwrap() = 0;
    let mut runtime = fixture.runtime.lock().unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "close", "end": "done", "report": "Final."}),
    )
    .unwrap();
    drop(runtime);
    wait_for("the second pull", || node.calls().len() == 5 && read().0);
    assert_eq!(node.calls(), ["fetch", "read", "catch_up", "fetch", "read"]);
    assert_eq!(
        read().1.as_deref(),
        Some("Final.\n\nYour folder is up to date too (pulled 2 commits)")
    );
}

/// PRD mission-destination B38, D-43, D-47, D-28: a cancel pulls nothing, a
/// close with no change in the destination asks the node nothing, and
/// neither does one whose project is on a connected device.
#[test]
fn a_cancel_a_close_with_nothing_landed_and_a_device_checkout_ask_the_node_nothing() {
    let fixture = conducting();
    let (node, _release) = PullNode::held();
    let mut runtime = fixture.runtime.lock().unwrap();
    runtime.use_own_node(node.clone());
    runtime.install_worker_context(Arc::downgrade(&fixture.runtime), ChangeNotifier::noop());
    on_feat_login(&mut runtime);
    done_direct(&mut runtime, true);
    command(
        &mut runtime,
        "sender",
        json!({"op": "close", "end": "cancelled"}),
    )
    .unwrap();
    let idle =
        |runtime: &Runtime| runtime.missions.pulls.idle() && node.gate.lock().unwrap().is_some();
    assert!(idle(&runtime), "a cancel owes no pull");

    // A mission of research alone has nothing in its destination.
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Look"}),
    )
    .unwrap();
    let id = runtime
        .missions
        .book
        .missions
        .iter()
        .find(|mission| mission.blueprint.title == "Look")
        .unwrap()
        .id
        .clone();
    command(
        &mut runtime,
        "sender",
        json!({"op": "plan", "plan": {"nodes": [
            {"key": "look", "title": "Look", "kind": "research", "criteria": ["it is named"]},
        ]}}),
    )
    .unwrap();
    command(&mut runtime, "sender", json!({"op": "start"})).unwrap();
    without_gate(&mut runtime);
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "look", "patch": {"status": "done"}}),
    )
    .unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "close", "end": "done", "report": "Found."}),
    )
    .unwrap();
    assert_eq!(
        runtime.missions.book.get(&id).unwrap().status,
        MissionStatus::Done
    );
    assert!(idle(&runtime), "nothing landed, nothing asked");
    assert_eq!(
        runtime.missions.book.get(&id).unwrap().report.as_deref(),
        Some("Found.")
    );

    // A landed change of a mission on a connected device.
    let mission = runtime.missions.book.get_mut(&id).unwrap();
    mission.device_id = "device-elsewhere".into();
    mission.blueprint.nodes[0].kind = crate::missions::NodeKind::Change;
    mission.blueprint.nodes[0].delivery = Some(crate::missions::Delivery::Direct);
    mission.nodes[0].branch = Some("fix".into());
    mission.nodes[0].in_main = Some(crate::missions::Landed {
        branch: "fix".into(),
        commit: HEAD.into(),
    });
    runtime.owe_folder_pull(&id);
    assert!(idle(&runtime), "a device's checkout is not pulled");
    assert!(node.calls().is_empty());
}

/// A worktree kept for what the operator settles (changes) is not tried
/// again this run; one kept for an agent or a program, or refused, is
/// tried again on the next pass.
#[test]
fn a_kept_worktree_is_tried_again_only_when_what_keeps_it_may_leave() {
    use crate::runtime::worktree_retire::{Kept, Outcome, Retirement};
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    done_with_pull(&mut runtime);
    runtime.github = github(vec![pull(7, "a1", PullRequestBadge::Merged, None)], false);
    for (outcome, again) in [
        (Outcome::Kept(Kept::AgentInside), true),
        (Outcome::Kept(Kept::ProgramRunning), true),
        (Outcome::Failed("agent.list is malformed".into()), true),
        (Outcome::Kept(Kept::Uncommitted), false),
    ] {
        let retirement = Retirement {
            path: Some(format!("{PROJECT}-fix")),
            outcome: outcome.clone(),
        };
        runtime.note_mission_cleanup(vec![(merged_fix(), retirement)], false);
        assert_eq!(
            runtime.mission_cleanup_targets() == [merged_fix()],
            again,
            "{outcome:?}"
        );
    }
}

/// A mission takes Settings › Mission's verification strength when it is
/// created; its plan changes the strength before or during the mission, each
/// change one event with its reason, and a plan that names none, or a later
/// settings edit, keeps it.
#[test]
fn a_mission_keeps_the_strength_it_was_created_with_until_its_plan_changes_it() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    let settings = &mut runtime.snapshot.ui_state.conductor_settings;
    settings.default_strength = Strength::Fast;
    let (created, _) = command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Fix the bug"}),
    )
    .unwrap();
    assert_eq!(created["mission"]["strength"], "fast");
    let settings = &mut runtime.snapshot.ui_state.conductor_settings;
    settings.default_strength = Strength::Normal;
    let mut proposed = plan();
    proposed["plan"]["strength"] = json!("thorough");
    proposed["plan"]["strength_why"] = json!("the stored format changes");
    command(&mut runtime, "sender", proposed).unwrap();
    command(&mut runtime, "sender", json!({"op": "start"})).unwrap();
    command(&mut runtime, "sender", plan()).unwrap();
    let mut lighter = plan();
    lighter["plan"]["strength"] = json!("normal");
    command(&mut runtime, "sender", lighter.clone()).unwrap();
    let (shown, _) = command(&mut runtime, "sender", lighter).unwrap();
    assert_eq!(shown["mission"]["strength"], "normal");
    assert_eq!(kinds(&runtime), ["planned", "strength", "strength"]);
    let log = &runtime.missions.events["mission-1"];
    assert_eq!(
        (log.events[1].strength, log.events[1].line.as_deref()),
        (Some(Strength::Thorough), Some("the stored format changes"))
    );
    assert_eq!(
        (log.events[2].strength, log.events[2].line.as_deref()),
        (Some(Strength::Normal), None)
    );
}

#[test]
fn a_mission_asked_for_before_the_projects_are_read_says_so_rather_than_unknown() {
    let fixture = conducting();
    let mut guard = fixture.runtime.lock().unwrap();
    guard.worktree_catalog.projects.clear();
    guard.snapshot.git_worktrees_loading = true;
    let create = json!({"op": "create", "title": "Early"});
    assert_eq!(
        command(&mut guard, &fixture.conductor.pane_id, create.clone()).unwrap_err(),
        "mission_projects_loading"
    );
    guard.snapshot.git_worktrees_loading = false;
    assert_eq!(
        command(&mut guard, &fixture.conductor.pane_id, create).unwrap_err(),
        "mission_project_unknown"
    );
}

/// A project row that is not Git is a plain folder only on its machine's
/// own answer: a checkout whose Project its node could not read (a `.git`
/// link to a missing repository) or has not answered for yet is refused as
/// before, never made a plain-folder mission (review of #2494).
#[test]
fn a_checkout_its_machine_could_not_read_makes_no_plain_folder_mission() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    runtime.worktree_catalog.projects.clear();
    runtime.snapshot.git_worktrees_loading = false;
    let create = json!({"op": "create", "title": "Broken"});
    for read in [None, Some(path_read(PROJECT, None))] {
        runtime.catalog_paths = read.unwrap_or_default();
        assert_eq!(
            command(&mut runtime, "sender", create.clone()).unwrap_err(),
            "mission_project_unknown"
        );
    }
    runtime.snapshot.git_worktrees_loading = true;
    assert_eq!(
        command(&mut runtime, "sender", create).unwrap_err(),
        "mission_projects_loading"
    );
    assert!(runtime.missions.book.get("mission-1").is_none());
}

/// with-hide/hide#2478: a registered project that is a plain folder, not a
/// Git repository, is a mission's project: a mission of general nodes,
/// every preset, is created, planned, started, recorded and closed there,
/// finished by its lines, its checkers and a gate with no branch, pull
/// request or commit; a code or waiting node, or a destination, is refused
/// as needing Git, and the mission is listed as this project's.
#[test]
fn a_plain_folder_project_runs_a_mission_of_general_nodes_and_refuses_code_nodes() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    // The fixture's project row is a folder its machine read and found
    // outside every Git repository, so no worktree catalog holds it.
    runtime.worktree_catalog.projects.clear();
    runtime.catalog_paths = path_read(PROJECT, Some(hide_project::ProjectKind::Folder));
    let (created, _) = command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "단편 영화 사전 제작"}),
    )
    .unwrap();
    assert_eq!(created["mission"]["project"], PROJECT);
    let mission = runtime.missions.book.get("mission-1").unwrap();
    assert!(mission.plain_folder);
    assert_eq!(mission.blueprint.destination, None);
    let (listed, _) = command(&mut runtime, "sender", json!({"op": "list"})).unwrap();
    assert_eq!(listed["items"][0]["project"], PROJECT);

    for (node, key) in [
        (
            json!({"key": "fix", "title": "Fix it", "kind": "change", "delivery": "direct", "criteria": ["it works"]}),
            "fix",
        ),
        (
            json!({"key": "wait", "title": "Wait", "kind": "external", "external": {"pr": 7}}),
            "wait",
        ),
    ] {
        let refused = command(
            &mut runtime,
            "sender",
            json!({"op": "plan", "plan": {"nodes": [node]}}),
        )
        .unwrap_err();
        assert_eq!(
            crate::coordination::split_refusal(&refused),
            ("mission_needs_git", Some(key))
        );
    }
    let general = |key: &str, preset: Value, extra: Value| {
        let mut node = json!({"key": key, "title": key, "kind": "general",
            "criteria": [format!("{key} is in the folder")]});
        if !preset.is_null() {
            node["preset"] = preset;
        }
        for (field, value) in extra.as_object().unwrap() {
            node[field] = value.clone();
        }
        node
    };
    let plan = json!({"op": "plan", "plan": {"nodes": [
        general("script", json!("research"), json!({})),
        general("storyboard", Value::Null, json!({"depends_on": ["script"],
            "checks": [{"as": "review", "by": [{"agent": "codex", "model": "gpt-6-astra"}]}],
            "gate": "the storyboard"})),
        general("check", json!("verify"), json!({"depends_on": ["storyboard"]})),
        general("share", json!("deploy"), json!({"depends_on": ["check"], "gate": null})),
    ]}});
    let mut aimed = plan.clone();
    aimed["plan"]["destination"] = json!("main");
    assert_eq!(
        command(&mut runtime, "sender", aimed).unwrap_err(),
        "mission_needs_git"
    );
    assert!(crate::missions::next_action("mission_needs_git").contains("general nodes"));
    command(&mut runtime, "sender", plan).unwrap();
    command(&mut runtime, "sender", json!({"op": "start"})).unwrap();
    with_worker_and_reviewer(&mut runtime);
    for key in ["script", "storyboard", "check", "share"] {
        let mut patch = json!({"status": "working", "agent_id": "agent-2"});
        if key == "storyboard" {
            patch["reviewer"] = json!("agent-3");
        }
        command(
            &mut runtime,
            "sender",
            json!({"op": "node", "node": key, "patch": patch}),
        )
        .unwrap();
        command(&mut runtime, "recipient", record_of(key, "c1", json!({}))).unwrap();
        if key == "storyboard" {
            command(
                &mut runtime,
                "reviewer",
                record_of(key, "review", json!({})),
            )
            .unwrap();
            runtime.drive_mission_health(crate::runtime::unix_milliseconds());
            command(
                &mut runtime,
                "sender",
                json!({"op": "gate", "node": key, "pass": true, "said": "좋아요"}),
            )
            .unwrap();
        }
        let mut done = json!({"status": "done"});
        if key == "check" {
            done["verdict"] = json!("pass");
            done["checks"] = json!({"passed": 1, "total": 1});
        }
        command(
            &mut runtime,
            "sender",
            json!({"op": "node", "node": key, "patch": done}),
        )
        .unwrap_or_else(|refused| panic!("{key} done: {refused}"));
    }
    command(
        &mut runtime,
        "sender",
        json!({"op": "close", "end": "done", "report": "대본, 콘티, 점검과 공유를 폴더에 남겼어요."}),
    )
    .unwrap();
    assert_eq!(
        runtime.missions.book.get("mission-1").unwrap().status,
        MissionStatus::Done
    );
}

/// A plain-folder mission's general node whose worker was started in a Git
/// project (`hide agent spawn --repo`) opens its pull request there: the
/// mission reads that pull request and its CI from that project's GitHub
/// read rather than leaving it unread for its Conductor to skip. Workers in
/// two Git projects leave the mission's own folder, which reads nothing.
#[test]
fn a_plain_folder_missions_pull_request_is_read_from_its_workers_project() {
    const APP: &str = "/checkouts/app";
    const WORKTREE: &str = "/worktrees/app/deploy";
    const OTHER: &str = "/checkouts/other";
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    runtime.worktree_catalog.projects.clear();
    runtime.catalog_paths = path_read(PROJECT, Some(hide_project::ProjectKind::Folder));
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "배포"}),
    )
    .unwrap();
    assert!(runtime.missions.book.get("mission-1").unwrap().plain_folder);
    let general = |key: &str| {
        json!({"key": key, "title": key, "kind": "general", "preset": "deploy",
            "criteria": [format!("{key} is deployed")], "gate": null})
    };
    command(
        &mut runtime,
        "sender",
        json!({"op": "plan", "plan": {"nodes": [general("deploy"), general("docs")]}}),
    )
    .unwrap();
    command(&mut runtime, "sender", json!({"op": "start"})).unwrap();
    with_worker_and_reviewer(&mut runtime);
    // The worker was started in a worktree of the Git project `APP`, and the
    // reviewer in the Git project `OTHER`.
    let mut ledger = (*runtime.delivery_state().unwrap()).clone();
    for row in &mut ledger.agents {
        match row.id.as_str() {
            "agent-2" => row.project = Some(WORKTREE.into()),
            "agent-3" => row.project = Some(OTHER.into()),
            _ => {}
        }
    }
    runtime.delivery_ledger = Ok(Arc::new(ledger));
    for (root, worktree) in [(APP, Some(WORKTREE)), (OTHER, None)] {
        runtime
            .worktree_catalog
            .projects
            .push(crate::model::ProjectWorktreesSnapshot {
                root_path: root.into(),
                worktrees: worktree
                    .map(|path| crate::model::WorktreeSnapshot {
                        path: path.into(),
                        ..Default::default()
                    })
                    .into_iter()
                    .collect(),
                ..Default::default()
            });
    }
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "deploy", "patch": {"status": "working", "agent_id": "agent-2", "pr": 17}}),
    )
    .unwrap();
    let head = "a1b2c3d4e5f60718293a4b5c6d7e8f9012345678";
    let mut read = github(vec![pull(17, head, PullRequestBadge::Open, None)], false);
    read.projects[0].root_path = APP.into();
    let mut other = github(vec![pull(4, head, PullRequestBadge::Open, None)], false);
    other.projects[0].root_path = OTHER.into();
    read.projects.extend(other.projects);
    // The read is noted before the runtime keeps it, as a GitHub answer is.
    runtime.note_mission_pulls(crate::node::TEST_NODE, &read);
    runtime.github = read.clone();

    let deploy = |runtime: &Runtime| {
        let view = runtime.mission_view_of("mission-1").unwrap();
        let node = view
            .nodes
            .into_iter()
            .find(|node| node.key == "deploy")
            .unwrap();
        let ci = node
            .criteria
            .iter()
            .find(|line| line.kind == crate::mission_criteria::CriterionKind::Ci)
            .map(|line| line.state);
        (node.pr_url, ci)
    };
    assert_eq!(
        deploy(&runtime),
        (
            Some("https://github.com/acme/project/pull/17".to_owned()),
            Some(CriterionState::Pass)
        ),
        "the pull request and its CI are read from the worker's project"
    );

    // A second node's worker in another Git project has its node read from
    // that project, and the first node keeps its own (PRD
    // mission-multi-repo D-19, P-3).
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "docs", "patch": {"status": "working", "agent_id": "agent-3", "pr": 4}}),
    )
    .unwrap();
    runtime.note_mission_pulls(crate::node::TEST_NODE, &read);
    let url = |runtime: &Runtime, key: &str| {
        let view = runtime.mission_view_of("mission-1").unwrap();
        view.nodes
            .into_iter()
            .find(|node| node.key == key)
            .and_then(|node| node.pr_url)
    };
    assert!(deploy(&runtime).0.is_some());
    assert!(url(&runtime, "docs").is_some());
    let mission = runtime.missions.book.get("mission-1").unwrap();
    assert_eq!(
        mission
            .nodes()
            .map(|node| node.plan.repos.clone())
            .collect::<Vec<_>>(),
        [vec!["app".to_owned()], vec!["other".to_owned()]]
    );
}

#[test]
fn a_mission_book_that_cannot_be_read_is_never_written_over() {
    let fixture = conducting();
    let path = fixture._root.path().join("missions.json");
    std::fs::write(&path, b"not a mission book").unwrap();
    {
        let mut guard = fixture.runtime.lock().unwrap();
        let store = crate::mission_store::MissionStore::new(fixture._root.path());
        let restored = store.restore();
        guard.install_mission_store(store, restored);
        assert_eq!(
            command(
                &mut guard,
                &fixture.conductor.pane_id,
                json!({"op": "create", "title": "Lost"})
            )
            .unwrap_err(),
            "mission_unavailable"
        );
        // An archive delete and a pull request read both save the book when it changes.
        guard.drop_missions_of(&[(crate::node::TEST_NODE.to_owned(), "session".to_owned())]);
        guard.save_missions();
        // Dropping the store waits for any save it queued.
        drop(guard.missions.store.take());
    }
    assert_eq!(std::fs::read(&path).unwrap(), b"not a mission book");
}

/// A device's catalog never answers an empty model list as if it read one:
/// each agent that takes a model says its list is unread, and an unknown or
/// disconnected machine is refused (PRD software-factory-conductor B10).
#[test]
fn a_devices_catalog_says_why_it_has_no_models_rather_than_listing_none() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    let node = crate::node::TEST_NODE;
    assert_eq!(
        runtime
            .agent_catalog(node, Some("mini"), false)
            .unwrap_err(),
        "machine_unknown"
    );
    let remote = |state: &str| crate::model::RemoteStatusSnapshot {
        target_id: "mini".into(),
        state: state.into(),
        message: None,
        session: None,
        files: crate::model::RemoteFileListSnapshot::idle(),
        catalog: Default::default(),
        unreachable_since_unix_ms: None,
    };
    runtime.snapshot.status.remote.push(remote("disconnected"));
    assert_eq!(
        runtime
            .agent_catalog(node, Some("mini"), false)
            .unwrap_err(),
        "machine_unavailable"
    );
    runtime.snapshot.status.remote[0] = remote("connected");
    let catalog = runtime.agent_catalog(node, Some("mini"), false).unwrap();
    assert_eq!(catalog["machine"], "mini");
    let items = catalog["items"].as_array().unwrap();
    assert!(!items.is_empty());
    for item in items {
        if item["takes_model"] == true {
            assert!(item["models"].is_null(), "{item}");
            // Hide AI reads no list of an agent it does not run, on any machine.
            let row = hide_agent_adapter::adapter(item["id"].as_str().unwrap()).unwrap();
            let reason = match row.ai.is_some() {
                true => "models_unread",
                false => "models_not_read_by_hide_ai",
            };
            assert_eq!(item["models_unavailable_reason"], reason, "{item}");
        }
    }
    assert!(items.iter().any(|item| item["takes_model"] == true));
}

/// The core reads each model list once with no screen open, and the catalog
/// says that read is pending; once every list was read it names the models
/// and reads no more, and a caller whose wait is over gets
/// `models_read_timeout`, with no default model named that nobody read
/// (with-hide/hide#3846).
#[test]
fn every_model_list_is_read_once_with_no_screen_open_and_a_wait_for_it_times_out() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    let node = crate::node::TEST_NODE;
    assert!(
        runtime.ai_request().observing,
        "no list was read yet, and no screen has to ask"
    );

    let catalog = runtime.agent_catalog(node, None, false).unwrap();
    assert_eq!(catalog["machine"], node);
    assert_eq!(catalog["models_read_pending"], true);
    let item = |catalog: &Value, id: &str| {
        catalog["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|item| item["id"] == id)
            .cloned()
            .unwrap_or_else(|| panic!("no {id} in {catalog}"))
    };
    let claude = item(&catalog, "claude-code");
    assert_eq!(claude["takes_model"], true);
    assert!(claude["models"].is_null());
    assert_eq!(claude["models_unavailable_reason"], "models_unread");
    assert!(claude["cli_default_model"].is_null());

    // The caller's wait is over: an unread list says so.
    let late = runtime.agent_catalog(node, None, true).unwrap();
    assert_eq!(late["models_read_pending"], false);
    assert_eq!(
        item(&late, "claude-code")["models_unavailable_reason"],
        "models_read_timeout"
    );
    assert!(item(&late, "claude-code")["cli_default_model"].is_null());

    // A read that asked only whether the agents are signed in read no list.
    let mut signed_in = super::agents_settings_remote::ready_read(&["claude", "codex"]);
    for row in &mut signed_in.providers {
        row.models.clear();
        row.models_unavailable_reason = Some(crate::ai::NOT_OBSERVED.to_owned());
    }
    runtime.ingest_background_ai(signed_in);
    let still = runtime.agent_catalog(node, None, false).unwrap();
    assert_eq!(
        item(&still, "claude-code")["models_unavailable_reason"],
        "models_unread"
    );

    // Two lists land: their models are named, and the others are still owed.
    runtime.ingest_background_ai(super::agents_settings_remote::ready_read(&[
        "claude", "codex",
    ]));
    assert!(runtime.ai_request().observing);
    let read = runtime.agent_catalog(node, None, false).unwrap();
    assert_eq!(
        read["models_read_pending"], true,
        "grok and the others are still unread"
    );
    assert_eq!(item(&read, "claude-code")["models"], json!(["m-1", "m-2"]));
    assert!(item(&read, "claude-code")["models_unavailable_reason"].is_null());
    assert_eq!(item(&read, "codex")["models"], json!(["m-1", "m-2"]));
    // Every list was read: an idle Hide asks no more.
    runtime.ingest_background_ai(super::agents_settings_remote::ready_read(
        &hide_ai::PROVIDERS
            .iter()
            .map(|provider| provider.as_str())
            .collect::<Vec<_>>(),
    ));
    let all = runtime.agent_catalog(node, None, false).unwrap();
    assert_eq!(all["models_read_pending"], false);
    assert!(!runtime.ai_request().observing);
}

/// A plan names the model of every worker that takes one: refused
/// `mission_model_missing` otherwise, while an agent that takes no model
/// keeps `null` (mission fixes (b)).
#[test]
fn a_plan_names_the_model_of_every_worker_that_takes_one() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Fix the bug"}),
    )
    .unwrap();
    let plan_with = |worker: Value, kind: &str| {
        let mut node = json!({"key": "one", "title": "One", "kind": kind, "worker": worker, "criteria": ["it works"]});
        if kind == "change" {
            node["delivery"] = json!("pr");
        }
        json!({"op": "plan", "plan": {"nodes": [node]}})
    };
    for kind in ["change", "research", "verify"] {
        assert_eq!(
            command(
                &mut runtime,
                "sender",
                plan_with(json!({"agent": "claude"}), kind)
            )
            .unwrap_err(),
            "mission_model_missing",
            "{kind}"
        );
        assert_eq!(
            command(
                &mut runtime,
                "sender",
                plan_with(json!({"agent": "codex", "effort": "high"}), kind)
            )
            .unwrap_err(),
            "mission_model_missing",
            "{kind}"
        );
    }
    assert!(crate::missions::next_action("mission_model_missing").contains("cli_default_model"));
    let (planned, _) = command(
        &mut runtime,
        "sender",
        plan_with(
            json!({"agent": "claude", "model": "opus", "effort": "high"}),
            "change",
        ),
    )
    .unwrap();
    assert_eq!(planned["mission"]["nodes"][0]["worker"]["model"], "opus");
    // A node with no worker yet is still planned.
    command(&mut runtime, "sender", plan()).unwrap();
}

/// A mission left waiting on the operator's merges closes itself once its
/// whole stack is merged, with no Conductor there (B41); a stack still part
/// open keeps it waiting.
#[test]
fn a_merge_wait_mission_closes_when_its_whole_stack_is_merged() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Stack"}),
    )
    .unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "plan", "plan": {"nodes": [
            {"key": "api", "title": "API", "kind": "change", "criteria": ["it works"], "delivery": "pr"},
            {"key": "screen", "title": "Screen", "kind": "change", "criteria": ["it works"], "delivery": "pr", "depends_on": ["api"]},
        ]}}),
    )
    .unwrap();
    command(&mut runtime, "sender", json!({"op": "start"})).unwrap();
    for (node, pr) in [("api", 7), ("screen", 8)] {
        without_gate(&mut runtime);
        command(
            &mut runtime,
            "sender",
            json!({"op": "node", "node": node, "patch": {"pr": pr, "status": "done"}}),
        )
        .unwrap();
    }
    let node = crate::node::TEST_NODE;
    let open = |badge_api, badge_screen| {
        github(
            vec![
                pull(7, "a1", badge_api, None),
                pull(8, "b1", badge_screen, None),
            ],
            false,
        )
    };
    runtime.note_mission_pulls(node, &open(PullRequestBadge::Open, PullRequestBadge::Open));
    command(
        &mut runtime,
        "sender",
        json!({"op": "close", "end": "merge_wait"}),
    )
    .unwrap();
    // The Conductor is gone.
    let present = runtime.delivery_observations.remove("sender").unwrap();
    let status = |runtime: &Runtime| runtime.missions.book.get("mission-1").unwrap().status;

    runtime.note_mission_pulls(
        node,
        &open(PullRequestBadge::Merged, PullRequestBadge::Open),
    );
    assert_eq!(status(&runtime), MissionStatus::MergeWait);
    runtime.note_mission_pulls(
        node,
        &open(PullRequestBadge::Merged, PullRequestBadge::Merged),
    );
    assert_eq!(status(&runtime), MissionStatus::Done);

    // A stack already merged when the Conductor says it waits has nothing
    // to wait on: the close is done at once.
    runtime.missions.book.get_mut("mission-1").unwrap().status = MissionStatus::Running;
    runtime
        .delivery_observations
        .insert("sender".into(), present);
    let (closed, _) = command(
        &mut runtime,
        "sender",
        json!({"op": "close", "end": "merge_wait"}),
    )
    .unwrap();
    assert_eq!(closed["mission"]["status"], "done");
    assert!(
        runtime
            .missions
            .book
            .get("mission-1")
            .unwrap()
            .closed_at_unix_ms
            .is_some()
    );
}

/// A waiting mission stands only behind the pull requests still in its
/// stack: a dropped node is out of it, a pull request closed without
/// its merge leaves nothing to wait on, and a mission with none closes at
/// once.
#[test]
fn a_merge_wait_mission_waits_only_on_the_pull_requests_left_in_its_stack() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Stack"}),
    )
    .unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "plan", "plan": {"nodes": [
            {"key": "api", "title": "API", "kind": "change", "criteria": ["it works"], "delivery": "pr"},
            {"key": "screen", "title": "Screen", "kind": "change", "criteria": ["it works"], "delivery": "pr"},
            {"key": "docs", "title": "Docs", "kind": "change", "criteria": ["it works"], "delivery": "pr"},
        ]}}),
    )
    .unwrap();
    command(&mut runtime, "sender", json!({"op": "start"})).unwrap();
    for (node, pr, status) in [
        ("api", 7, "done"),
        ("screen", 8, "dropped"),
        ("docs", 9, "done"),
    ] {
        without_gate(&mut runtime);
        command(
            &mut runtime,
            "sender",
            json!({"op": "node", "node": node, "patch": {"pr": pr, "status": status}}),
        )
        .unwrap();
    }
    let node = crate::node::TEST_NODE;
    let answer = |api, docs| {
        github(
            vec![
                pull(7, "a1", api, None),
                pull(8, "b1", PullRequestBadge::Open, None),
                pull(9, "c1", docs, None),
            ],
            false,
        )
    };
    runtime.note_mission_pulls(
        node,
        &answer(PullRequestBadge::Open, PullRequestBadge::Open),
    );
    command(
        &mut runtime,
        "sender",
        json!({"op": "close", "end": "merge_wait"}),
    )
    .unwrap();
    let status = |runtime: &Runtime, id: &str| runtime.missions.book.get(id).unwrap().status;
    runtime.note_mission_pulls(
        node,
        &answer(PullRequestBadge::Merged, PullRequestBadge::Open),
    );
    assert_eq!(status(&runtime, "mission-1"), MissionStatus::MergeWait);
    runtime.note_mission_pulls(
        node,
        &answer(PullRequestBadge::Merged, PullRequestBadge::Closed),
    );
    assert_eq!(
        status(&runtime, "mission-1"),
        MissionStatus::Done,
        "the dropped node's open pull request is not waited on"
    );

    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Research"}),
    )
    .unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "plan", "plan": {"nodes": [
            {"key": "cause", "title": "Find the cause", "kind": "research", "criteria": ["it works"]},
        ]}}),
    )
    .unwrap();
    command(&mut runtime, "sender", json!({"op": "start"})).unwrap();
    without_gate(&mut runtime);
    let (closed, _) = command(
        &mut runtime,
        "sender",
        json!({"op": "close", "end": "merge_wait"}),
    )
    .unwrap();
    assert_eq!(closed["mission"]["status"], "done");
}

/// The operator's agent list is what a Conductor chooses from, not a limit:
/// a worker that is none of its rows is planned and started.
#[test]
fn a_conductors_worker_outside_the_agent_list_is_planned_and_started() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    let conductor = fixture.conductor.clone();
    runtime.snapshot.ui_state.conductor_settings.candidates = vec![candidate_of("claude")];
    running(&mut runtime);
    command(&mut runtime, "sender", plan_fix_by("codex")).expect("planned");
    prepare_spawn(&mut runtime, &conductor, None).expect("started");
}

/// A list row of `agent` that fixes no profile, model or effort.
fn candidate_of(agent: &str) -> crate::missions::Candidate {
    crate::missions::Candidate {
        agent: agent.into(),
        profile: None,
        model: None,
        effort: None,
        purpose: String::new(),
    }
}

/// `plan()` with its node `fix`, not started, worked by `agent` on a model
/// it takes.
fn plan_fix_by(agent: &str) -> Value {
    let model = "gpt-5.6-luna";
    json!({"op": "plan", "plan": {"nodes": [
        {"key": "cause", "title": "Find the cause", "kind": "research", "criteria": ["it works"]},
        {"key": "fix", "title": "Fix it", "kind": "change", "criteria": ["it works"], "delivery": "pr",
         "depends_on": ["cause"], "worker": {"agent": agent, "model": model}},
    ]}})
}

/// The fixture's own machine lists Codex's profile `team` (`p-team`), and
/// the Conductor's pane (`sender`, a Codex session) records that it runs
/// with it.
fn conductor_runs_team(runtime: &mut Runtime) {
    let node = runtime.node.to_string();
    let mut kit = runtime.kit_state(&node);
    kit.profiles = Some(crate::model::ProfilesSnapshot {
        state: crate::model::ProfilesState::Listed,
        version: 1,
        profiles: vec![crate::model::ProfileSnapshot {
            id: "p-team".into(),
            kind: "codex".into(),
            name: "team".into(),
            account: Some("/accounts/team".into()),
            program: None,
            env_keys: Vec::new(),
            empty_env_keys: Vec::new(),
            version: 1,
            program_words: false,
            shares: false,
            install: None,
            folder: None,
            hook: None,
            skill: None,
            login: None,
            wrapper_folder: false,
            startable: true,
            account_key: Some(hide_agent_adapter::AccountKey::Folder(
                "/accounts/team".into(),
            )),
            account_variables: Vec::new(),
        }],
        defaults: Default::default(),
        who: Default::default(),
    });
    runtime.kit_states.insert(node, kit);
    runtime.snapshot.ui_state.pane_launches.insert(
        "sender".into(),
        crate::model::PaneLaunch {
            pending: false,
            start: 0,
            kind: "codex".into(),
            name: "sender".into(),
            choice: Default::default(),
            session: Some("sender-session".into()),
            profile: Some(crate::launch::LaunchProfile {
                id: hide_agent_adapter::ProfileId("p-team".into()),
                name: "team".into(),
                account: hide_agent_adapter::AccountKey::Folder("/accounts/team".into()),
            }),
        },
    );
}

/// `hide mission settings` names each candidate as the agent item it
/// starts and the `--profile` value that starts it (PRD
/// agent-profiles-phase2 B11, B14, B15): a row kept with its agent alone is
/// the built-in default, a row of a listed profile is named by that
/// profile's name now, and a row whose profile this machine no longer lists
/// says so and names none.
#[test]
fn mission_settings_name_each_candidates_item() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    conductor_runs_team(&mut runtime);
    runtime.snapshot.ui_state.conductor_settings.candidates = vec![
        serde_json::from_value(json!({"agent": "codex", "purpose": "changes"})).unwrap(),
        serde_json::from_value(json!({"agent": "codex", "profile": "p-team", "model": "gpt-x"}))
            .unwrap(),
        serde_json::from_value(json!({"agent": "codex", "profile": "p-gone"})).unwrap(),
    ];
    let (answer, _) = command(&mut runtime, "sender", json!({"op": "settings"})).unwrap();
    let rows = answer["settings"]["candidates"].as_array().unwrap().clone();
    let named = |row: &Value| {
        (
            row["item"].clone(),
            row["profile"].clone(),
            row.get("profile_gone").cloned(),
        )
    };
    assert_eq!(named(&rows[0]), (json!("Codex"), json!("default"), None));
    assert_eq!(
        named(&rows[1]),
        (json!("Codex · team"), json!("team"), None)
    );
    assert_eq!(
        named(&rows[2]),
        (Value::Null, Value::Null, Some(json!(true)))
    );
    assert_eq!(
        (rows[0]["purpose"].clone(), rows[1]["model"].clone()),
        (json!("changes"), json!("gpt-x"))
    );
    // Any agent that chooses whom to start reads the same rows in the
    // catalog, with no mission of its own.
    let node = runtime.node.to_string();
    let catalog = runtime.agent_catalog(&node, None, true).unwrap();
    assert_eq!(catalog["candidates"], answer["settings"]["candidates"]);
    // A mission's creation answers the same rows, not the kept ids.
    let (created, _) = command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Fix the bug"}),
    )
    .unwrap();
    assert_eq!(created["settings"], answer["settings"]);
}

/// A created, planned and started mission conducted by `sender`.
fn running(runtime: &mut Runtime) {
    command(
        runtime,
        "sender",
        json!({"op": "create", "title": "Fix the bug"}),
    )
    .unwrap();
    command(runtime, "sender", plan()).unwrap();
    command(runtime, "sender", json!({"op": "start"})).unwrap();
}

fn kinds(runtime: &Runtime) -> Vec<String> {
    runtime.missions.events["mission-1"]
        .events
        .iter()
        .map(|event| {
            serde_json::to_value(event.kind)
                .unwrap()
                .as_str()
                .unwrap()
                .to_owned()
        })
        .collect()
}

#[test]
fn a_decision_carries_its_reason_choices_recommendation_and_node_and_refuses_what_is_not_one() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    running(&mut runtime);
    for (asked, code) in [
        (
            json!({"line": "Q", "options": ["a", "b"], "recommend": 3}),
            "mission_recommend_invalid",
        ),
        (
            json!({"line": "Q", "options": ["1", "2", "3", "4", "5", "6"]}),
            "mission_options_too_many",
        ),
        (
            json!({"line": "Q", "node": "nowhere"}),
            "mission_node_unknown",
        ),
        (
            json!({"line": null, "options": ["a"]}),
            "mission_question_without_line",
        ),
        (
            json!({"line": "Q", "options": ["two\nlines"]}),
            "mission_option_invalid",
        ),
    ] {
        let mut request = json!({"op": "decide"});
        request
            .as_object_mut()
            .unwrap()
            .extend(asked.as_object().unwrap().clone());
        assert_eq!(command(&mut runtime, "sender", request).unwrap_err(), code);
    }
    let ask = json!({"op": "decide", "line": "Which base?", "why": "Two PRs touch it",
        "options": ["main", "#1503"], "recommend": 2, "node": "fix"});
    let (answer, changed) = command(&mut runtime, "sender", ask.clone()).unwrap();
    assert!(changed);
    let question = &answer["mission"]["question"];
    assert_eq!(
        (
            question["key"].clone(),
            question["options"].clone(),
            question["recommend"].clone(),
            question["node"].clone()
        ),
        (json!(1), json!(["main", "#1503"]), json!(2), json!("fix"))
    );
    // The same question again changes nothing and keeps its key.
    assert!(!command(&mut runtime, "sender", ask).unwrap().1);
    // `--line` alone still asks, under a new key.
    let (answer, _) = command(
        &mut runtime,
        "sender",
        json!({"op": "decide", "line": "Ship it?"}),
    )
    .unwrap();
    assert_eq!(answer["mission"]["question"]["key"], 2);
    assert_eq!(answer["mission"]["question"]["options"], json!(null));
}

/// The phone's missions are read from the record the core publishes, so the
/// field names of `MissionView` and of the phone's whitelist cannot drift
/// apart without this failing.
#[test]
fn the_phone_reads_the_mission_the_core_published_with_its_decision_and_steps() {
    use crate::agent_state::phone::{PhoneMissions, project};
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    running(&mut runtime);
    let ask = json!({"op": "decide", "line": "Which base?", "why": "Two PRs touch it",
        "options": ["main", "#1503"], "recommend": 2, "node": "fix"});
    command(&mut runtime, "sender", ask).unwrap();
    runtime.refresh_missions();
    let rest = json!({
        "navigator": {"agents": []},
        "missions": serde_json::to_value(&runtime.snapshot.missions).unwrap(),
    });
    let phone = PhoneMissions::project(
        &rest,
        crate::node::TEST_NODE,
        &project(&rest, crate::node::TEST_NODE),
    );
    assert!(!phone.failed);
    let mission = phone.find("mission-1").expect("the mission is listed");
    assert_eq!(mission.title, "Fix the bug");
    assert_eq!(mission.decision.as_deref(), Some("Which base?"));
    let question = mission.question.as_ref().expect("its question");
    assert_eq!(
        (question.options.clone(), question.recommend),
        (vec!["main".to_owned(), "#1503".to_owned()], Some(2))
    );
    assert_eq!(
        mission
            .nodes
            .iter()
            .map(|node| node.key.as_str())
            .collect::<Vec<_>>(),
        runtime.snapshot.missions.items[0]
            .nodes
            .iter()
            .map(|node| node.key.as_str())
            .collect::<Vec<_>>(),
    );
    assert!(mission.conductor.takes_answers || !mission.conductor.present);
}

#[test]
fn a_commit_is_a_direct_changes_and_a_verdict_a_verify_nodes() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Fix the bug"}),
    )
    .unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "plan", "plan": {"nodes": [
            {"key": "fix", "title": "Fix it", "kind": "change", "criteria": ["it works"], "delivery": "direct"},
            {"key": "pr", "title": "Open it", "kind": "change", "criteria": ["it works"], "delivery": "pr"},
            {"key": "check", "title": "Check it", "kind": "verify", "criteria": ["it works"]},
        ]}}),
    )
    .unwrap();
    let node = |key: &str, patch: Value| json!({"op": "node", "node": key, "patch": patch});
    for (key, patch, code) in [
        (
            "pr",
            json!({"commit": "abc1234"}),
            "mission_field_kind_invalid",
        ),
        (
            "fix",
            json!({"verdict": "pass"}),
            "mission_field_kind_invalid",
        ),
        (
            "check",
            json!({"commit": "abc1234"}),
            "mission_field_kind_invalid",
        ),
        (
            "fix",
            json!({"commit": "not-a-sha"}),
            "mission_commit_invalid",
        ),
        (
            "check",
            json!({"checks": {"passed": 7, "total": 6}}),
            "mission_checks_invalid",
        ),
    ] {
        assert_eq!(
            command(&mut runtime, "sender", node(key, patch)).unwrap_err(),
            code,
            "{key}"
        );
    }
    command(
        &mut runtime,
        "sender",
        node("fix", json!({"commit": "abc1234def"})),
    )
    .unwrap();
    let (answer, _) = command(
        &mut runtime,
        "sender",
        node(
            "check",
            json!({"verdict": "fail", "checks": {"passed": 4, "total": 6}}),
        ),
    )
    .unwrap();
    let nodes = &answer["mission"]["nodes"];
    assert_eq!(nodes[0]["commit"], "abc1234def");
    assert_eq!(
        (nodes[2]["verdict"].clone(), nodes[2]["checks"].clone()),
        (json!("fail"), json!({"passed": 4, "total": 6}))
    );
}

#[test]
fn each_change_is_one_event_and_the_same_change_again_is_none() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    running(&mut runtime);
    let node = |patch: Value| json!({"op": "node", "node": "fix", "patch": patch});
    command(&mut runtime, "sender", node(json!({"status": "working"}))).unwrap();
    command(&mut runtime, "sender", node(json!({"status": "working"}))).unwrap();
    command(&mut runtime, "sender", node(json!({"pr": 1503}))).unwrap();
    command(
        &mut runtime,
        "sender",
        node(json!({"status": "dropped", "line": "CI failed"})),
    )
    .unwrap();
    command(
        &mut runtime,
        "sender",
        node(json!({"status": "working", "attempts": 2})),
    )
    .unwrap();
    // A replan that changes one node says so; the same plan again says nothing.
    let mut replan = plan();
    replan["plan"]["nodes"][0]["title"] = json!("Find the real cause");
    replan["plan"]["nodes"][0]["change"] = json!("The first read was wrong");
    command(&mut runtime, "sender", replan.clone()).unwrap();
    command(&mut runtime, "sender", replan).unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "close", "end": "cancelled", "report": "Stopped.\nNothing merged."}),
    )
    .unwrap();
    assert_eq!(
        kinds(&runtime),
        [
            "planned",
            "node",
            "pr_opened",
            "node",
            "retried",
            "node",
            "replanned",
            "reported",
            "cancelled"
        ]
    );
    let log = &runtime.missions.events["mission-1"];
    assert_eq!(log.events[3].line.as_deref(), Some("CI failed"));
    assert_eq!(
        (log.events[6].count, log.events[6].line.as_deref()),
        (Some(1), Some("The first read was wrong"))
    );
    assert_eq!(log.events[7].line.as_deref(), Some("Stopped."));
}

#[test]
fn a_banner_answer_waits_for_its_question_and_is_kept_once() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    running(&mut runtime);
    command(
        &mut runtime,
        "sender",
        json!({"op": "decide", "line": "Which base?", "options": ["main", "#1503"]}),
    )
    .unwrap();
    // An answer to a question the Conductor no longer asks is refused and shows nothing.
    assert!(!runtime.mission_answer_event("mission-1", 9, Some(1), None, false));
    assert!(runtime.missions.book.missions[0].answer.is_none());
    assert!(runtime.mission_answer_event("mission-1", 1, Some(2), None, false));
    // The same question answered again keeps the first answer.
    assert!(!runtime.mission_answer_event("mission-1", 1, None, Some("main".into()), false));
    runtime.refresh_missions();
    let view = runtime.snapshot.missions.items[0].answer.clone().unwrap();
    assert_eq!(
        (view.text.as_str(), view.state),
        (
            "#1503",
            Some(crate::runtime::missions::AnswerState::Sending)
        )
    );
    let due = runtime.mission_answers_due();
    assert_eq!(due.len(), 1);
    assert!(due[0].line.contains("Which base?") && due[0].line.ends_with("#1503"));
    runtime.mission_answer_held("mission-1", AnswerHold::Other);
    runtime.refresh_missions();
    assert_eq!(
        runtime.snapshot.missions.items[0]
            .answer
            .as_ref()
            .unwrap()
            .state,
        Some(crate::runtime::missions::AnswerState::Waiting)
    );
    runtime.mission_answer_typing("mission-1", 1);
    runtime.mission_answer_sent("mission-1", 1, Ok(()));
    assert!(
        runtime.mission_answers_due().is_empty(),
        "a typed answer is typed once"
    );
    // Clearing the question after the banner's answer adds no second answer.
    command(
        &mut runtime,
        "sender",
        json!({"op": "decide", "line": null}),
    )
    .unwrap();
    assert_eq!(kinds(&runtime)[1..], ["asked", "answered"]);
    assert_eq!(
        runtime.missions.events["mission-1"].events[2].source,
        Some(crate::mission_events::AnswerSource::Banner)
    );
}

/// A held answer shows what it waits for, and `지금 보내기` forces it once: the
/// doorbell then judges it as a forced letter, and only an answer the
/// doorbell holds can be pressed.
#[test]
fn a_held_answer_shows_its_reason_and_is_forced_once() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    running(&mut runtime);
    command(
        &mut runtime,
        "sender",
        json!({"op": "decide", "line": "Which base?", "options": ["main", "#1503"]}),
    )
    .unwrap();
    let now = |runtime: &mut Runtime| runtime.mission_answer_now("mission-1", 1);
    assert!(!now(&mut runtime), "nothing to press before an answer");
    assert!(runtime.mission_answer_event("mission-1", 1, Some(2), None, false));
    assert!(!now(&mut runtime), "an answer the doorbell has not held");
    assert!(!runtime.mission_answers_due()[0].forced);
    assert!(runtime.mission_answer_held("mission-1", AnswerHold::Working));
    assert!(
        !runtime.mission_answer_held("mission-1", AnswerHold::Working),
        "the same reason changes nothing"
    );
    assert!(runtime.mission_answer_held("mission-1", AnswerHold::Typing));
    runtime.refresh_missions();
    let hold = |runtime: &Runtime| {
        runtime.snapshot.missions.items[0]
            .answer
            .as_ref()
            .unwrap()
            .hold
    };
    assert_eq!(hold(&runtime), Some(AnswerHold::Typing));
    assert!(
        !runtime.mission_answer_now("mission-1", 9),
        "another question"
    );
    assert!(now(&mut runtime));
    assert!(!now(&mut runtime), "a second press finds it forced");
    runtime.refresh_missions();
    assert_eq!(hold(&runtime), Some(AnswerHold::Forced));
    assert!(runtime.mission_answers_due()[0].forced);
    // Text in the input sends it back to its reason, as a forced letter goes
    // back to an ordinary one.
    runtime.mission_answer_unforced("mission-1");
    runtime.refresh_missions();
    assert_eq!(hold(&runtime), Some(AnswerHold::Typing));
    assert!(!runtime.mission_answers_due()[0].forced);
    // A typed answer leaves nothing forced behind.
    assert!(now(&mut runtime));
    runtime.mission_answer_typing("mission-1", 1);
    runtime.mission_answer_sent("mission-1", 1, Ok(()));
    assert!(runtime.mission_answers_due().is_empty());
    assert!(runtime.missions.answers_forced.is_empty());
}

/// An answer held on a Conductor's session Hide cannot read says why on the
/// banner for as long as the read refuses, and nothing once a read lands.
#[test]
fn an_answer_held_on_an_unreadable_conductor_session_says_why() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    running(&mut runtime);
    command(
        &mut runtime,
        "sender",
        json!({"op": "decide", "line": "Which base?", "options": ["main", "#1503"]}),
    )
    .unwrap();
    assert!(runtime.mission_answer_event("mission-1", 1, Some(2), None, false));
    let observe = |runtime: &mut Runtime, refused: bool| {
        let payload: SessionSnapshotPayload = serde_json::from_value(json!({"agents":[
            {"id":"sender","pane_id":"sender","agent":"codex","agent_status":"idle",
             "state_change_seq":2,"lineage_session":"sender-session",
             "agent_session":{"kind":"id","value":"sender-native"}},
        ]}))
        .unwrap();
        let labels =
            crate::labels::overlay::LabelOverlay::default().with_refusals(refused.then(|| {
                (
                    "sender".to_owned(),
                    hide_session::label_reference_token("codex", "id", "sender-native"),
                    "session_capacity:line_bytes:262144".to_owned(),
                )
            }));
        runtime.observe_delivery_laid(crate::node::TEST_NODE, &payload, None, Some(&labels));
        runtime.refresh_missions();
        runtime.snapshot.missions.items[0].answer_failed
    };
    runtime.mission_answer_held("mission-1", AnswerHold::Other);
    assert_eq!(
        observe(&mut runtime, true),
        Some(AnswerFailure::SessionUnreadable)
    );
    assert_eq!(observe(&mut runtime, false), None, "a read that lands");
    assert!(
        runtime.missions.book.missions[0].answer_failed.is_none(),
        "the reason is shown, never kept"
    );
}

#[test]
fn an_answer_whose_conductor_left_or_whose_question_changed_is_not_delivered() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    running(&mut runtime);
    command(
        &mut runtime,
        "sender",
        json!({"op": "decide", "line": "Which base?"}),
    )
    .unwrap();
    assert!(runtime.mission_answer_event("mission-1", 1, None, Some("main, please".into()), false));
    // The Conductor changed its question before the answer was typed.
    command(
        &mut runtime,
        "sender",
        json!({"op": "decide", "line": "Merge now?"}),
    )
    .unwrap();
    assert!(runtime.missions.book.missions[0].answer.is_none());
    assert!(runtime.mission_answer_event("mission-1", 2, None, Some("yes".into()), false));
    // Its pane closed before the answer reached it (D-30): a short absence
    // only waits, as after a restart before the panes are read again.
    let observed = runtime.delivery_observations.remove("sender").unwrap();
    assert!(runtime.mission_answers_due().is_empty());
    assert!(runtime.missions.book.missions[0].answer.is_some());
    runtime
        .delivery_observations
        .insert("sender".into(), observed);
    assert_eq!(runtime.mission_answers_due().len(), 1);
    assert!(runtime.missions.answer_absent_since.is_empty());
    runtime.delivery_observations.remove("sender");
    assert!(runtime.mission_answers_due().is_empty());
    *runtime
        .missions
        .answer_absent_since
        .get_mut("mission-1")
        .unwrap() -= 30_000;
    assert!(runtime.mission_answers_due().is_empty());
    let mission = &runtime.missions.book.missions[0];
    assert_eq!(
        (mission.answer.is_none(), mission.answer_failed),
        (true, Some(AnswerFailure::ConductorGone))
    );
    assert_eq!(
        kinds(&runtime)[1..],
        ["asked", "answer_undelivered", "asked", "answer_undelivered"]
    );
    // With no Conductor there, the banner's answer is refused with its reason.
    assert!(runtime.mission_answer_event("mission-1", 2, None, Some("yes".into()), false));
    assert_eq!(
        runtime.missions.book.missions[0].answer_failed,
        Some(AnswerFailure::ConductorGone)
    );
    runtime.refresh_missions();
    assert_eq!(
        runtime.snapshot.missions.items[0].answer_failed,
        Some(AnswerFailure::ConductorGone)
    );
    // A question cleared with no banner answer was answered in the conversation.
    command(
        &mut runtime,
        "recipient",
        json!({"op": "take", "mission": "mission-1"}),
    )
    .unwrap();
    // The reason holds only while no Conductor is there (B39).
    runtime.refresh_missions();
    assert_eq!(runtime.snapshot.missions.items[0].answer_failed, None);
    command(
        &mut runtime,
        "recipient",
        json!({"op": "decide", "line": null}),
    )
    .unwrap();
    assert_eq!(
        runtime.missions.events["mission-1"]
            .events
            .last()
            .unwrap()
            .source,
        Some(crate::mission_events::AnswerSource::Conversation)
    );
}

#[test]
fn closing_a_mission_ends_its_decision_and_records_an_answer_never_typed() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    running(&mut runtime);
    command(
        &mut runtime,
        "sender",
        json!({"op": "decide", "line": "Which base?"}),
    )
    .unwrap();
    assert!(runtime.mission_answer_event("mission-1", 1, None, Some("main".into()), false));
    runtime.mission_answer_held("mission-1", AnswerHold::Other);
    command(
        &mut runtime,
        "sender",
        json!({"op": "close", "end": "cancelled"}),
    )
    .unwrap();
    let mission = &runtime.missions.book.missions[0];
    assert_eq!(
        (
            mission.decision.is_none(),
            mission.question.is_none(),
            mission.answer.is_none(),
            mission.answer_failed
        ),
        (true, true, true, None)
    );
    assert!(runtime.missions.answers_held.is_empty());
    assert!(runtime.mission_answers_due().is_empty());
    assert_eq!(
        kinds(&runtime)
            .iter()
            .filter(|kind| *kind == "answer_undelivered")
            .count(),
        1
    );
}

#[test]
fn an_answer_the_engine_may_have_typed_is_typed_again_only_when_the_operator_sends_it_again() {
    use crate::runtime::mission_events::SendFailure;
    use crate::runtime::missions::AnswerState;
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    running(&mut runtime);
    command(
        &mut runtime,
        "sender",
        json!({"op": "decide", "line": "Which base?"}),
    )
    .unwrap();
    assert!(runtime.mission_answer_event("mission-1", 1, None, Some("main".into()), false));
    // Sending again is refused while the answer is still to be typed.
    assert!(!runtime.mission_answer_event("mission-1", 1, None, None, true));
    assert_eq!(runtime.mission_answers_due().len(), 1);
    // The prompt is asked: the answer reads as sending, and the book already
    // holds it as unconfirmed, so a stop before the engine's reply never types it
    // again after a restart.
    runtime.mission_answer_typing("mission-1", 1);
    runtime.refresh_missions();
    assert_eq!(
        runtime.snapshot.missions.items[0]
            .answer
            .as_ref()
            .unwrap()
            .state,
        Some(AnswerState::Sending)
    );
    assert!(
        runtime.missions.book.missions[0]
            .answer
            .as_ref()
            .unwrap()
            .unconfirmed
    );
    assert!(runtime.mission_answers_due().is_empty());
    // A press of 다시 보내기 from a stale screen while the prompt is in flight adds nothing.
    assert!(!runtime.mission_answer_event("mission-1", 1, None, None, true));
    assert!(
        runtime.missions.book.missions[0]
            .answer
            .as_ref()
            .unwrap()
            .unconfirmed
    );
    // The engine's reply to the prompt timed out: the answer may be in the conversation.
    runtime.mission_answer_sent(
        "mission-1",
        1,
        Err(SendFailure::MaybeTyped("engine_call_failed")),
    );
    assert!(
        runtime.mission_answers_due().is_empty(),
        "nothing types it again on its own"
    );
    runtime.refresh_missions();
    let view = &runtime.snapshot.missions.items[0];
    assert_eq!(
        (view.answer.as_ref().unwrap().state, view.answer_failed),
        (Some(AnswerState::Unconfirmed), None)
    );
    // Another answer to the same question is still the first one.
    assert!(!runtime.mission_answer_event("mission-1", 1, None, Some("other".into()), false));
    // The operator sends it again: typed once more, and a second press adds nothing.
    assert!(runtime.mission_answer_event("mission-1", 1, None, None, true));
    assert!(!runtime.mission_answer_event("mission-1", 1, None, None, true));
    let due = runtime.mission_answers_due();
    assert_eq!(due.len(), 1);
    assert!(due[0].line.ends_with("main"));
    runtime.mission_answer_typing("mission-1", 1);
    runtime.mission_answer_sent("mission-1", 1, Ok(()));
    // A late second report for the same prompt changes nothing.
    runtime.mission_answer_sent(
        "mission-1",
        1,
        Err(SendFailure::MaybeTyped("engine_format")),
    );
    // Typed, the answer takes the decision away; the Conductor need not clear it.
    let mission = &runtime.missions.book.missions[0];
    assert_eq!(
        (
            mission.decision.as_deref(),
            mission.question.is_none(),
            mission.answer.is_none()
        ),
        (None, true, true)
    );
    assert!(runtime.mission_answers_due().is_empty());
    // The Conductor clearing it as well adds no answer of its own.
    command(
        &mut runtime,
        "sender",
        json!({"op": "decide", "line": null}),
    )
    .unwrap();
    assert_eq!(
        kinds(&runtime)[1..],
        ["asked", "answer_unconfirmed", "answered"]
    );
    // A failure before the prompt was asked gives the question back to answer again.
    command(
        &mut runtime,
        "sender",
        json!({"op": "decide", "line": "Merge now?"}),
    )
    .unwrap();
    assert!(runtime.mission_answer_event("mission-1", 2, None, Some("yes".into()), false));
    runtime.mission_answer_sent(
        "mission-1",
        2,
        Err(SendFailure::NotTyped("engine_parameters")),
    );
    let mission = &runtime.missions.book.missions[0];
    assert_eq!(
        (mission.answer.is_none(), mission.answer_failed),
        (true, Some(AnswerFailure::SendFailed))
    );
}

/// A book written while a typed answer stayed until the Conductor cleared
/// its decision is settled when it is read: the banner does not wait on
/// that Conductor, and the answer is never typed a second time (B29).
#[test]
fn a_book_holding_a_typed_answer_settles_its_decision_when_read() {
    let fixture = conducting();
    // Its own folder: the fixture's store saves its book in the background.
    let older = fixture._root.path().join("older");
    std::fs::create_dir(&older).unwrap();
    let path = older.join("missions.json");
    let mut guard = fixture.runtime.lock().unwrap();
    running(&mut guard);
    command(
        &mut guard,
        "sender",
        json!({"op": "decide", "line": "Which base?"}),
    )
    .unwrap();
    assert!(guard.mission_answer_event("mission-1", 1, None, Some("main".into()), false));
    let encoded = crate::missions::encode_mission(&guard.missions.book.missions[0]).unwrap();
    let mut written: Value = serde_json::from_slice(&encoded).unwrap();
    assert!(
        written["missions"][0]["answer"].get("delivered").is_none(),
        "the book no longer writes it"
    );
    written["missions"][0]["answer"]["delivered"] = json!(true);
    std::fs::write(&path, serde_json::to_vec(&written).unwrap()).unwrap();
    let store = crate::mission_store::MissionStore::new(&older);
    let restored = store.restore();
    assert!(matches!(
        restored,
        crate::mission_store::Restored::Moving(_)
    ));
    guard.install_mission_store(store, restored);
    let mission = &guard.missions.book.missions[0];
    assert_eq!(
        (
            mission.decision.as_deref(),
            mission.question.is_none(),
            mission.answer.is_none()
        ),
        (None, true, true)
    );
    assert!(guard.mission_answers_due().is_empty());
    drop(guard.missions.store.take());
}

#[test]
fn the_open_missions_published_events_share_the_cores_list() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    running(&mut runtime);
    runtime.mission_shown(super::super::mission_events::MissionShownPayload {
        mission: Some("mission-1".into()),
    });
    runtime.refresh_mission_events();
    let held = &runtime.missions.events["mission-1"].events;
    assert!(std::sync::Arc::ptr_eq(
        held,
        &runtime.snapshot.mission_events.events
    ));
    // A new event leaves the published list as it was until the next refresh.
    let published = std::sync::Arc::clone(&runtime.snapshot.mission_events.events);
    command(
        &mut runtime,
        "sender",
        json!({"op": "decide", "line": "Which base?"}),
    )
    .unwrap();
    assert_eq!(
        published.len() + 1,
        runtime.missions.events["mission-1"].events.len()
    );
    // The event itself is shared too, not copied.
    assert!(std::sync::Arc::ptr_eq(
        &published[0],
        &runtime.missions.events["mission-1"].events[0]
    ));
    runtime.refresh_mission_events();
    assert_eq!(
        runtime.snapshot.mission_events.events.len(),
        published.len() + 1
    );
}

/// A mission saved while an agent Hide no longer supports (Goose) ran its
/// Conductor and a node's worker reads back whole, its Conductor taking no
/// banner answer as any agent the doorbell does not ring, and its node's
/// worker kept as written for the Conductor to replan.
#[test]
fn a_mission_saved_with_an_agent_hide_no_longer_supports_reads_back() {
    let fixture = conducting();
    let mut guard = fixture.runtime.lock().unwrap();
    running(&mut guard);
    command(
        &mut guard,
        "sender",
        json!({"op": "decide", "line": "Which base?", "options": ["main", "#1503"]}),
    )
    .unwrap();
    let encoded = crate::missions::encode_mission(&guard.missions.book.missions[0]).unwrap();
    let mut written: Value = serde_json::from_slice(&encoded).unwrap();
    written["missions"][0]["conductor"]["actor"]["kind"] = json!("goose");
    written["missions"][0]["nodes"][0]["worker"]["agent"] = json!("goose");
    let saved = fixture._root.path().join("saved");
    std::fs::create_dir(&saved).unwrap();
    std::fs::write(
        saved.join("missions.json"),
        serde_json::to_vec(&written).unwrap(),
    )
    .unwrap();
    let store = crate::mission_store::MissionStore::new(&saved);
    let restored = store.restore();
    assert!(matches!(
        restored,
        crate::mission_store::Restored::Moving(_)
    ));
    guard.install_mission_store(store, restored);
    let mission = &guard.missions.book.missions[0];
    assert_eq!(mission.conductor.actor.kind, "goose");
    assert_eq!(
        mission.blueprint.nodes[0].worker.as_ref().unwrap().agent,
        "goose"
    );
    guard.refresh_missions();
    assert!(!guard.snapshot.missions.items[0].conductor.takes_answers);
    assert_eq!(
        guard
            .answer_mission("mission-1", 1, Some(1), None, false)
            .unwrap_err(),
        "mission_answer_unsupported"
    );
}

#[test]
fn a_conductor_whose_agent_the_doorbell_does_not_ring_takes_no_banner_answer() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    running(&mut runtime);
    command(
        &mut runtime,
        "sender",
        json!({"op": "decide", "line": "Which base?", "options": ["main", "#1503"]}),
    )
    .unwrap();
    runtime.refresh_missions();
    assert!(runtime.snapshot.missions.items[0].conductor.takes_answers);
    runtime.missions.book.missions[0].conductor.actor.kind = "cursor".into();
    runtime.missions.book_edit += 1;
    runtime.refresh_missions();
    assert!(!runtime.snapshot.missions.items[0].conductor.takes_answers);
    assert_eq!(
        runtime
            .answer_mission("mission-1", 1, Some(1), None, false)
            .unwrap_err(),
        "mission_answer_unsupported"
    );
    assert!(!runtime.mission_answer_event("mission-1", 1, Some(1), None, false));
    let mission = &runtime.missions.book.missions[0];
    assert_eq!(
        (mission.answer.is_none(), mission.answer_failed),
        (true, None)
    );
}

#[test]
fn only_the_mission_the_screen_shows_sends_its_events() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    running(&mut runtime);
    runtime.refresh_mission_events();
    assert_eq!(runtime.snapshot.mission_events.mission, None);
    assert!(runtime.snapshot.mission_events.events.is_empty());
    assert!(
        runtime.mission_shown(super::super::mission_events::MissionShownPayload {
            mission: Some("mission-1".into()),
        })
    );
    runtime.refresh_mission_events();
    assert_eq!(
        runtime.snapshot.mission_events.mission.as_deref(),
        Some("mission-1")
    );
    assert_eq!(runtime.snapshot.mission_events.events.len(), 1);
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "cause", "patch": {"status": "working"}}),
    )
    .unwrap();
    runtime.refresh_mission_events();
    assert_eq!(runtime.snapshot.mission_events.events.len(), 2);
    // The detail closed: no mission's events are sent; the same answer again changes nothing.
    let shown = |mission: Option<&str>| super::super::mission_events::MissionShownPayload {
        mission: mission.map(str::to_owned),
    };
    // The typed event carries it from the page; a mission the book does not hold reads as none.
    let event = |mission: Value| explorer_event("mission_shown", json!({ "mission": mission }));
    assert!(runtime.dispatch_json(&event(json!("mission-404"))));
    assert_eq!(runtime.missions.shown, None);
    assert!(runtime.dispatch_json(&event(json!("mission-1"))));
    assert_eq!(runtime.missions.shown.as_deref(), Some("mission-1"));
    assert!(runtime.dispatch_json(&event(Value::Null)));
    // A payload with a field the event does not know is refused and changes nothing.
    runtime.dispatch_json(&explorer_event(
        "mission_shown",
        json!({ "mission": "mission-1", "pane": "p1" }),
    ));
    assert_eq!(
        runtime
            .snapshot()
            .status
            .last_error
            .as_ref()
            .map(|e| e.kind.as_str()),
        Some("event.invalid_payload")
    );
    assert_eq!(runtime.missions.shown, None);
    assert!(!runtime.mission_shown(shown(None)));
    runtime.refresh_mission_events();
    assert_eq!(runtime.snapshot.mission_events.mission, None);
    assert!(runtime.snapshot.mission_events.events.is_empty());
    assert!(runtime.mission_shown(shown(Some("mission-1"))));
    // The events go with their mission's deleted session (D-22).
    let session = runtime.missions.book.missions[0]
        .conductor
        .session
        .clone()
        .unwrap();
    assert!(runtime.drop_missions_of(&[(session.device_id, session.session_id)]));
    assert!(!runtime.missions.events.contains_key("mission-1"));
    runtime.refresh_mission_events();
    assert!(runtime.snapshot.mission_events.events.is_empty());
}

/// The fixture's checkout in front, as the operator chose it.
fn fixture_in_front(runtime: &mut Runtime) -> crate::runtime::workspace_view::WorkspaceKey {
    runtime.snapshot.navigator.focused_workspace_id = Some("workspace".into());
    runtime.snapshot.navigator.focused_checkout_id = Some("checkout".into());
    runtime.sync_workspace_view();
    runtime
        .front_workspace_key()
        .expect("the fixture's checkout")
}

/// PRD lane-desk-pair-view D-13, conductor decision 3: a mission's card in
/// front of the desk the front Workspace draws sends its events; a lane
/// closed over it sends nothing; the mission screen's detail, when the page
/// names one, wins; another card in front sends no mission's; and the card
/// keeps its tab when its mission goes, with no events to send.
#[test]
fn the_mission_card_in_front_sends_its_events_and_keeps_its_tab_when_its_mission_goes() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    running(&mut runtime);
    let key = fixture_in_front(&mut runtime);
    let map = DetailItem::Mission {
        mission: "mission-1".into(),
    };
    assert!(runtime.open_card_in_front(map.clone()));
    runtime.refresh_mission_events();
    assert_eq!(
        runtime.snapshot.mission_events.mission.as_deref(),
        Some("mission-1")
    );
    assert_eq!(runtime.snapshot.mission_events.events.len(), 1);
    // A lane closed over the desk sends nothing; opened again, it does.
    let lane = |runtime: &mut Runtime, open: bool| {
        let store = runtime.workspace_views.as_mut().unwrap();
        store.views.entry(&key.0, &key.1).open = open;
    };
    lane(&mut runtime, false);
    runtime.refresh_mission_events();
    assert_eq!(runtime.snapshot.mission_events.mission, None);
    lane(&mut runtime, true);
    // The mission screen's detail wins over the card while the page names it.
    runtime.missions.shown = Some("mission-404".into());
    runtime.refresh_mission_events();
    assert_eq!(
        runtime.snapshot.mission_events.mission.as_deref(),
        Some("mission-404")
    );
    runtime.missions.shown = None;
    runtime.refresh_mission_events();
    assert_eq!(
        runtime.snapshot.mission_events.mission.as_deref(),
        Some("mission-1")
    );
    // Another card in front sends no mission's events; pressing the
    // mission's card again brings its own tab forward, not a second one.
    runtime.open_card_in_front(DetailItem::Cost {
        workspace_id: "w".into(),
    });
    runtime.refresh_mission_events();
    assert_eq!(runtime.snapshot.mission_events.mission, None);
    runtime.open_card_in_front(map.clone());
    runtime.refresh_mission_events();
    assert_eq!(
        runtime.snapshot.mission_events.mission.as_deref(),
        Some("mission-1")
    );
    let cards = |runtime: &Runtime| {
        runtime
            .front_tray_layout(&key)
            .unwrap()
            .displays()
            .filter_map(|display| display.card.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(cards(&runtime).len(), 2);
    // The mission deleted with its Conductor's session leaves its tab.
    let session = runtime.missions.book.missions[0]
        .conductor
        .session
        .clone()
        .unwrap();
    assert!(runtime.drop_missions_of(&[(session.device_id, session.session_id)]));
    assert!(
        cards(&runtime).contains(&map),
        "a gone subject keeps its tab"
    );
    runtime.refresh_mission_events();
    assert!(runtime.snapshot.mission_events.events.is_empty());
}

/// Operator decision 2026-11-09, PRD lane-desk-pair-view B6: a mission's row
/// opens its map on the desk of its Conductor's tab, the Conductor's pane
/// coming forward with it, and leaves the focus where it was while no
/// Conductor holds it.
#[test]
fn a_mission_opens_in_its_conductors_slot() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    running(&mut runtime);
    runtime.refresh_missions();
    let open = |runtime: &mut Runtime| {
        assert!(runtime.dispatch_json(&explorer_event(
            "detail_open",
            json!({"item": {"kind": "mission", "mission": "mission-1"}, "at": "owner"}),
        )));
    };
    let map = DetailItem::Mission {
        mission: "mission-1".into(),
    };
    let key = fixture_in_front(&mut runtime);
    assert!(runtime.dispatch_json(&operator_focus_event("recipient")));
    open(&mut runtime);
    assert_eq!(runtime.snapshot.focused.pane_id.as_deref(), Some("sender"));
    let shows_map = |runtime: &Runtime| {
        runtime.front_tray_layout(&key).is_some_and(|layout| {
            layout
                .displays()
                .any(|display| display.card.as_ref() == Some(&map))
        })
    };
    assert!(shows_map(&runtime), "on the desk of the Conductor's tab");

    // Its Conductor's pane is gone: the pane in front stays.
    runtime.missions.book.missions[0].conductor.actor.pane_id = "gone".into();
    runtime.refresh_missions();
    assert!(!runtime.snapshot.missions.items[0].conductor.present);
    let front = runtime.snapshot.focused.pane_id.clone();
    open(&mut runtime);
    assert_eq!(runtime.snapshot.focused.pane_id, front);
    assert_eq!(runtime.snapshot.status.last_error, None);
}

/// The fixture's `recipient` pane as the node's worker and a third pane,
/// `reviewer`, as another agent, each registered in the ledger.
pub(super) fn with_worker_and_reviewer(runtime: &mut Runtime) {
    let payload: SessionSnapshotPayload = serde_json::from_value(json!({"agents":[
        {"id":"sender","pane_id":"sender","agent":"codex","agent_status":"working","state_change_seq":1,"lineage_session":"sender-session"},
        {"id":"recipient","pane_id":"recipient","agent":"codex","agent_status":"working","state_change_seq":1,"lineage_session":"recipient-session"},
        {"id":"reviewer","pane_id":"reviewer","agent":"codex","agent_status":"working","state_change_seq":1,"lineage_session":"reviewer-session"},
    ]}))
    .unwrap();
    runtime.observe_delivery_laid(crate::node::TEST_NODE, &payload, None, None);
    let panes = &mut runtime.snapshot.navigator.workspaces[0].checkouts[0].tabs[0].panes;
    let mut reviewer = panes[1].clone();
    reviewer.id = "reviewer".into();
    panes.push(reviewer);
    let mut ledger = crate::delivery::ledger::Ledger::default();
    for (id, pane) in [
        ("agent-1", "sender"),
        ("agent-2", "recipient"),
        ("agent-3", "reviewer"),
    ] {
        ledger.agents.push(crate::coordination::AgentRecord {
            id: id.into(),
            name: Some(pane.into()),
            machine: crate::node::TEST_NODE.into(),
            host_scope: "scope".into(),
            native_machine: "fixture-machine".into(),
            session: format!("{pane}-session"),
            instance: pane.into(),
            pane: pane.into(),
            parent: (id != "agent-1").then(|| "agent-1".into()),
            origin: None,
            project: None,
            actor: runtime.delivery_observations[pane].actor.clone(),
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
    runtime.delivery_ledger = Ok(Arc::new(ledger));
}

fn criteria_plan() -> Value {
    json!({"op": "plan", "plan": {"check": "cargo test", "nodes": [
        {"key": "fix", "title": "Fix it", "kind": "change", "delivery": "pr",
         "criteria": ["the parser keeps v1 files"],
         "checks": [{"as": "review", "by": [{"agent": "codex", "model": "gpt-6-astra"}]}]},
        {"key": "docs", "title": "Docs", "kind": "research", "criteria": ["the guide says it"]},
    ]}})
}

const HEAD: &str = "a1b2c3d4e5f60718293a4b5c6d7e8f9012345678";

/// The fixture checkout, where the `recipient` worker's pane is, at `head`.
fn checkout_at(runtime: &mut Runtime, head: &str) {
    let checkout = &mut runtime.snapshot.navigator.workspaces[0].checkouts[0];
    checkout.head_oid = Some(head.into());
    if let Some(worktree) = checkout.worktree.as_mut() {
        worktree.head_sha = Some(head.into());
    }
}

/// One `record` of `line` on `node` as passed, with `extra`'s fields and an
/// evidence line unless `extra` gives its own.
fn record_of(node: &str, line: &str, extra: Value) -> Value {
    let mut command =
        json!({"op": "record", "node": node, "line": line, "pass": true, "evidence": "it ran"});
    for (key, value) in extra.as_object().unwrap() {
        command[key] = value.clone();
    }
    command
}

/// A checker whose registration ended (the app restarted mid-review and its
/// pane's session changed, so its record is refused) never answers again:
/// the Conductor binds a fresh checker of the same agent in its place with
/// the ordinary `reviewer` patch, and the line waits for that one's answer.
/// While the first checker lives the slot is not free, so a second
/// registration is refused as before.
#[test]
fn a_fresh_reviewer_takes_the_place_of_one_whose_registration_ended() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Fix the bug"}),
    )
    .unwrap();
    command(&mut runtime, "sender", criteria_plan()).unwrap();
    command(&mut runtime, "sender", json!({"op": "start"})).unwrap();
    with_worker_and_reviewer(&mut runtime);
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "fix", "patch": {"status": "working", "agent_id": "agent-2", "pr": 7, "reviewer": "agent-3"}}),
    )
    .unwrap();
    let mut ledger = (*runtime.delivery_state().unwrap()).clone();
    let mut fresh = ledger
        .agents
        .iter()
        .find(|record| record.id == "agent-3")
        .unwrap()
        .clone();
    fresh.id = "agent-4".into();
    fresh.session = "reviewer-session-2".into();
    ledger.agents.push(fresh);
    runtime.delivery_ledger = Ok(Arc::new(ledger.clone()));
    let bind = json!({"op": "node", "node": "fix", "patch": {"reviewer": "agent-4"}});
    let reviewers = |runtime: &Runtime| -> Vec<Option<String>> {
        runtime.missions.book.get("mission-1").unwrap().nodes[0]
            .criteria
            .iter()
            .find(|line| line.kind == crate::mission_criteria::CriterionKind::Review)
            .unwrap()
            .checkers
            .iter()
            .map(|checker| checker.agent_id.clone())
            .collect()
    };
    // #2667: the refusal says which of its causes held, and what to do.
    let refused = command(&mut runtime, "sender", bind.clone()).unwrap_err();
    let (code, why) = crate::coordination::split_refusal(&refused);
    assert_eq!(code, "mission_checker_unknown");
    assert!(
        why.is_some_and(|why| why.ends_with("place is held by a live checker: agent-3")),
        "{refused}"
    );
    assert!(crate::missions::next_action(code).contains("hide agent end <id>"));
    assert_eq!(reviewers(&runtime), [Some("agent-3".to_owned())]);
    for record in &mut ledger.agents {
        if record.id == "agent-3" {
            record.ended = true;
        }
    }
    runtime.delivery_ledger = Ok(Arc::new(ledger));
    command(&mut runtime, "sender", bind).unwrap();
    assert_eq!(reviewers(&runtime), [Some("agent-4".to_owned())]);
}

/// with-hide/hide#2433: a refused record says which check failed, a
/// registration that is not the line's, no registration of the pane's
/// session, or a ledger Hide could not read, and leaves exactly one
/// diagnostic line with the ids the judgment read and none of the record's
/// text; the Conductor is judged by its identity, never by a registration.
#[test]
fn a_refused_record_names_its_cause_and_logs_the_ids_it_read() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Fix the bug"}),
    )
    .unwrap();
    command(&mut runtime, "sender", criteria_plan()).unwrap();
    command(&mut runtime, "sender", json!({"op": "start"})).unwrap();
    with_worker_and_reviewer(&mut runtime);
    checkout_at(&mut runtime, HEAD);
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "fix", "patch": {"status": "working", "agent_id": "agent-2", "pr": 7, "reviewer": "agent-3"}}),
    )
    .unwrap();
    let review = || {
        record_of(
            "fix",
            "review",
            json!({"commit": HEAD, "evidence": "read the private diff"}),
        )
    };
    // Each refusal answers its reason and writes one line, without the
    // record's evidence.
    let refused = |runtime: &mut Runtime, pane: &str, record: Value| -> (String, Value) {
        let (answer, logged) = crate::diagnostics::capture(|| command(runtime, pane, record));
        let mut lines: Vec<Value> = logged
            .into_iter()
            .filter(|line| line["kind"] == "mission.record_refused")
            .collect();
        assert_eq!(lines.len(), 1, "{lines:?}");
        let line = lines.remove(0);
        assert!(!line.to_string().contains("private diff"));
        let reason = answer.unwrap_err();
        assert_eq!(line["reason"], json!(reason));
        (reason, line)
    };
    let bound = json!([{"mission": "mission-1", "worker": "agent-2", "checkers": ["agent-3"]}]);
    let session_of =
        |runtime: &Runtime, pane: &str| json!(runtime.delivery_observations[pane].actor.session);
    // A registration that is not the line's checker: the line is not its own.
    let (reason, line) = refused(&mut runtime, "recipient", review());
    assert_eq!(reason, "mission_criterion_not_yours");
    assert_eq!(
        (
            &line["node"],
            &line["line"],
            &line["pane"],
            &line["session"],
            &line["registrations"],
            &line["pane_registrations"],
            &line["bound"],
        ),
        (
            &json!("fix"),
            &json!("review"),
            &json!("recipient"),
            &session_of(&runtime, "recipient"),
            &json!(["agent-2"]),
            &json!(["agent-2"]),
            &bound,
        )
    );
    // Hide records the CI, whoever asks, and logs that refusal too.
    let mission = runtime.missions.book.get_mut("mission-1").unwrap();
    mission.nodes[0].ensure_ci_line(mission.blueprint.nodes[0].kind);
    let (reason, line) = refused(&mut runtime, "recipient", record_of("fix", "ci", json!({})));
    assert_eq!(
        (reason.as_str(), &line["line"]),
        ("mission_criterion_not_yours", &json!("ci"))
    );
    // The checker's pane now runs another agent session than the one it
    // registered: the record says so, and the line shows the new session
    // beside the pane's registration of the old one.
    let moved: SessionSnapshotPayload = serde_json::from_value(json!({"agents":[
        {"id":"sender","pane_id":"sender","agent":"codex","agent_status":"working","state_change_seq":2,"lineage_session":"sender-session"},
        {"id":"recipient","pane_id":"recipient","agent":"codex","agent_status":"working","state_change_seq":2,"lineage_session":"recipient-session"},
        {"id":"reviewer","pane_id":"reviewer","agent":"codex","agent_status":"working","state_change_seq":2,"lineage_session":"reviewer-session-2"},
    ]}))
    .unwrap();
    runtime.observe_delivery_laid(crate::node::TEST_NODE, &moved, None, None);
    let (reason, line) = refused(&mut runtime, "reviewer", review());
    assert_eq!(reason, "participant_session_changed");
    assert_eq!(
        (
            &line["session"],
            &line["registrations"],
            &line["pane_registrations"],
            &line["bound"]
        ),
        (
            &session_of(&runtime, "reviewer"),
            &json!([]),
            &json!(["agent-3"]),
            &bound
        )
    );
    // No registration on the pane at all; the Conductor, whose registration
    // is gone too, is still told a checker's line is not its own.
    let mut ledger = (*runtime.delivery_state().unwrap()).clone();
    ledger
        .agents
        .retain(|record| record.id != "agent-3" && record.id != "agent-1");
    runtime.delivery_ledger = Ok(Arc::new(ledger));
    let (reason, line) = refused(&mut runtime, "reviewer", review());
    assert_eq!(
        (reason.as_str(), &line["pane_registrations"]),
        ("participant_unavailable", &json!([]))
    );
    let (reason, _) = refused(&mut runtime, "sender", review());
    assert_eq!(reason, "mission_criterion_not_yours");
    // A ledger Hide could not read is never read as someone else's line,
    // for a worker or a checker alike.
    runtime.invalidate_delivery();
    let (reason, line) = refused(&mut runtime, "recipient", record_of("fix", "c1", json!({})));
    assert_eq!(
        (reason.as_str(), &line["pane_registrations"]),
        ("ledger_unavailable", &Value::Null)
    );
    let (reason, _) = refused(&mut runtime, "reviewer", review());
    assert_eq!(reason, "ledger_unavailable");
    // The Conductor's record on a node never worked rests on its identity
    // alone, so it needs no ledger.
    assert!(
        command(&mut runtime, "sender", record_of("docs", "c1", json!({})))
            .unwrap()
            .1
    );
}

/// PRD mission-map-git-criteria B1-B10: a node is done only once every
/// line is met, each line is recorded by its owner alone, the node's worker
/// is never its reviewer, and the mission closes only with every node done
/// or dropped.
#[test]
fn a_node_is_done_only_once_its_owners_met_every_line() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Fix the bug"}),
    )
    .unwrap();
    let (planned, _) = command(&mut runtime, "sender", criteria_plan()).unwrap();
    let keys: Vec<&str> = planned["mission"]["nodes"][0]["criteria"]
        .as_array()
        .unwrap()
        .iter()
        .map(|line| line["key"].as_str().unwrap())
        .collect();
    assert_eq!(keys, ["c1", "check", "review"]);
    // The check command is a change node's line only.
    assert_eq!(
        planned["mission"]["nodes"][1]["criteria"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    command(&mut runtime, "sender", json!({"op": "start"})).unwrap();
    with_worker_and_reviewer(&mut runtime);
    checkout_at(&mut runtime, HEAD);
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "fix", "patch": {"status": "working", "agent_id": "agent-2", "pr": 7}}),
    )
    .unwrap();
    let done = json!({"op": "node", "node": "fix", "patch": {"status": "done"}});
    // A pull request GitHub has not read yet is not known to pass its CI.
    let refused = command(&mut runtime, "sender", done.clone()).unwrap_err();
    assert_eq!(
        crate::coordination::split_refusal(&refused),
        ("mission_criteria_unmet", Some("fix: c1, check, ci, review"))
    );
    let record = |line: &str, extra: Value| record_of("fix", line, extra);
    // Only the worker records its own lines and the check command.
    assert_eq!(
        command(&mut runtime, "reviewer", record("c1", json!({}))).unwrap_err(),
        "mission_criterion_not_yours"
    );
    assert_eq!(
        command(&mut runtime, "sender", record("c1", json!({}))).unwrap_err(),
        "mission_criterion_not_yours"
    );
    // Every record carries the line it rests on, a worker's and a
    // checker's alike (B5).
    for evidence in [json!({"evidence": "  "}), json!({"evidence": null})] {
        let mut blank = record("c1", json!({}));
        blank["evidence"] = evidence["evidence"].clone();
        if blank["evidence"].is_null() {
            blank.as_object_mut().unwrap().remove("evidence");
        }
        assert_eq!(
            command(&mut runtime, "recipient", blank).unwrap_err(),
            "mission_evidence_missing"
        );
    }
    assert!(
        command(
            &mut runtime,
            "recipient",
            record("c1", json!({"evidence": "test added"}))
        )
        .unwrap()
        .1
    );
    assert_eq!(
        command(&mut runtime, "recipient", record("check", json!({}))).unwrap_err(),
        "mission_commit_required"
    );
    command(
        &mut runtime,
        "recipient",
        record("check", json!({"commit": &HEAD[..7]})),
    )
    .unwrap();
    // The worker never reviews its own node, nor certifies the review.
    assert_eq!(
        command(&mut runtime, "recipient", record("review", json!({}))).unwrap_err(),
        "mission_criterion_not_yours"
    );
    let bind = |id: &str| json!({"op": "node", "node": "fix", "patch": {"reviewer": id}});
    assert_eq!(
        crate::coordination::split_refusal(
            &command(&mut runtime, "sender", bind("agent-2")).unwrap_err()
        )
        .0,
        "mission_checker_is_worker"
    );
    assert_eq!(
        command(&mut runtime, "reviewer", record("review", json!({}))).unwrap_err(),
        "mission_criterion_not_yours"
    );
    command(&mut runtime, "sender", bind("agent-3")).unwrap();
    // A bound reviewer is never made the node's worker.
    assert_eq!(
        crate::coordination::split_refusal(
            &command(
                &mut runtime,
                "sender",
                json!({"op": "node", "node": "fix", "patch": {"agent_id": "agent-3"}})
            )
            .unwrap_err()
        )
        .0,
        "mission_checker_is_worker"
    );
    // The bound checker is shown where it works (B29).
    let view = runtime.mission_view_of("mission-1").unwrap();
    let review = view.nodes[0]
        .criteria
        .iter()
        .find(|line| line.key == "review")
        .unwrap();
    assert_eq!(
        (
            review.checkers[0].pane_id.as_deref(),
            review.checkers[0].machine.as_deref()
        ),
        (Some("reviewer"), Some(crate::node::TEST_NODE))
    );
    assert_eq!(
        command(
            &mut runtime,
            "reviewer",
            record("review", json!({"evidence": " "}))
        )
        .unwrap_err(),
        "mission_evidence_missing"
    );
    // A summary is one short line the map shows whole; a second line or a
    // paragraph is refused with its way on, and a blank one is none.
    for summary in ["첫 줄\n둘째 줄", &"가".repeat(161)] {
        assert_eq!(
            command(
                &mut runtime,
                "reviewer",
                record("review", json!({"summary": summary}))
            )
            .unwrap_err(),
            "mission_summary_invalid"
        );
    }
    // The node has a pull request, so the review names the commit it read.
    assert_eq!(
        command(
            &mut runtime,
            "reviewer",
            record("review", json!({"summary": "문제 없음"}))
        )
        .unwrap_err(),
        "mission_commit_required"
    );
    let (shown, _) = command(
        &mut runtime,
        "reviewer",
        record(
            "review",
            json!({"summary": "  문제 없음  ", "commit": HEAD}),
        ),
    )
    .unwrap();
    let review = shown["mission"]["nodes"][0]["criteria"]
        .as_array()
        .unwrap()
        .iter()
        .find(|line| line["key"] == "review")
        .unwrap();
    assert_eq!(review["checkers"][0]["summary"], "문제 없음");
    assert_eq!(review["checkers"][0]["evidence"], "it ran");
    // GitHub reads the pull request with its CI passing on that head.
    let read = github(vec![pull(7, HEAD, PullRequestBadge::Open, None)], false);
    runtime.github = read.clone();
    runtime.note_mission_pulls(crate::node::TEST_NODE, &read);
    let (shown, _) = command(&mut runtime, "sender", done.clone()).unwrap();
    let node = &shown["mission"]["nodes"][0];
    assert_eq!(node["status"], "done");
    assert_eq!(node["criteria_met"], 4);
    let by: Vec<&str> = node["criteria"]
        .as_array()
        .unwrap()
        .iter()
        .map(|line| line["by"]["role"].as_str().unwrap())
        .collect();
    assert_eq!(by, ["worker", "worker", "hide", "checker"]);

    // A commit after the check passed opens the line again once the pull
    // request has it (B7).
    let next = "f".repeat(40);
    checkout_at(&mut runtime, &next);
    let pushed = github(vec![pull(7, &next, PullRequestBadge::Open, None)], false);
    runtime.github = pushed.clone();
    runtime.note_mission_pulls(crate::node::TEST_NODE, &pushed);
    let view = runtime.mission_view_of("mission-1").unwrap();
    let check = view.nodes[0]
        .criteria
        .iter()
        .find(|line| line.key == "check")
        .unwrap();
    assert_eq!(check.state, crate::mission_criteria::CriterionState::Open);

    // The mission closes as done only once every node is done or dropped,
    // and every line of a node already done is still met.
    let close = json!({"op": "close", "end": "done"});
    assert_eq!(
        crate::coordination::split_refusal(
            &command(&mut runtime, "sender", close.clone()).unwrap_err()
        ),
        ("mission_nodes_unfinished", Some("docs"))
    );
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "docs", "patch": {"status": "dropped"}}),
    )
    .unwrap();
    assert_eq!(
        crate::coordination::split_refusal(
            &command(&mut runtime, "sender", close.clone()).unwrap_err()
        ),
        ("mission_criteria_unmet", Some("fix: check"))
    );
    command(
        &mut runtime,
        "recipient",
        record("check", json!({"commit": next})),
    )
    .unwrap();
    command(&mut runtime, "sender", close).unwrap();
}

/// B11, B21: the Conductor goes past a line only with a reason, and a later
/// node's defect opens the node again with the defect as a line. Which line
/// it skips on its own and which needs the operator's answer is
/// `the_conductor_skips_a_line_alone_unless_its_ci_failed`.
#[test]
fn a_skip_needs_its_reason_and_a_defect_opens_the_node_again() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Fix the bug"}),
    )
    .unwrap();
    command(&mut runtime, "sender", criteria_plan()).unwrap();
    command(&mut runtime, "sender", json!({"op": "start"})).unwrap();
    with_worker_and_reviewer(&mut runtime);
    let skip = |line: &str, reason: &str, decision: Option<u64>| {
        let mut command = json!({"op": "skip", "node": "fix", "line": line, "reason": reason});
        if let Some(decision) = decision {
            command["decision"] = json!(decision);
        }
        command
    };
    assert_eq!(
        command(&mut runtime, "sender", skip("review", " ", None)).unwrap_err(),
        "mission_skip_reason_missing"
    );
    assert_eq!(
        command(
            &mut runtime,
            "recipient",
            skip("review", "small change", None)
        )
        .unwrap_err(),
        "mission_criterion_not_yours"
    );
    assert!(
        command(&mut runtime, "sender", skip("review", "small change", None))
            .unwrap()
            .1
    );
    // The same skip again changes nothing.
    assert!(
        !command(&mut runtime, "sender", skip("review", "small change", None))
            .unwrap()
            .1
    );
    // A defect the docs node found opens the fix again.
    let defect =
        json!({"op": "defect", "node": "fix", "found_by": "docs", "line": "drops a v1 node"});
    let (shown, changed) = command(&mut runtime, "sender", defect.clone()).unwrap();
    assert!(changed);
    let node = &shown["mission"]["nodes"][0];
    assert_eq!(
        (&node["status"], &node["reopened"]),
        (&json!("working"), &json!(1))
    );
    let last = node["criteria"].as_array().unwrap().last().unwrap();
    assert_eq!(
        (&last["key"], &last["found_by"], &last["state"]),
        (&json!("d1"), &json!("docs"), &json!("open"))
    );
    assert!(!command(&mut runtime, "sender", defect).unwrap().1);
}

/// D-19, B23: a mission made before criteria is planned, finished and
/// closed as before.
#[test]
fn a_mission_made_before_criteria_is_not_gated() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Fix the bug"}),
    )
    .unwrap();
    let bare = json!({"op": "plan", "plan": {"nodes": [
        {"key": "fix", "title": "Fix it", "kind": "change", "delivery": "pr"},
    ]}});
    assert_eq!(
        crate::coordination::split_refusal(
            &command(&mut runtime, "sender", bare.clone()).unwrap_err()
        ),
        ("mission_criteria_missing", Some("fix"))
    );
    without_gate(&mut runtime);
    command(&mut runtime, "sender", bare).unwrap();
    command(&mut runtime, "sender", json!({"op": "start"})).unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "fix", "patch": {"status": "done", "pr": 7}}),
    )
    .unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "close", "end": "done"}),
    )
    .unwrap();
    assert!(runtime.mission_view_of("mission-1").unwrap().exempt);
}

/// A node's planned steps ride its view from the plan on, and the brief its
/// worker was spawned on is kept by the node when the worker is bound, so it
/// stays after the ledger lets the spawn and its letter go; only its size
/// rides the map, and the text is read when the panel's folded box opens.
#[test]
fn a_nodes_steps_show_from_the_plan_and_its_brief_is_kept_when_the_worker_binds() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Fix the bug"}),
    )
    .unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "plan", "plan": {"nodes": [
            {"key": "fix", "title": "Fix it", "kind": "change", "delivery": "pr",
             "criteria": ["it works"], "steps": ["Find the cause", "Fix it", "Open the PR"]},
            {"key": "docs", "title": "Docs", "kind": "research", "criteria": ["it is said"]},
        ]}}),
    )
    .unwrap();
    assert_eq!(
        node_view(&runtime, "fix").steps,
        ["Find the cause", "Fix it", "Open the PR"]
    );
    assert!(node_view(&runtime, "docs").steps.is_empty());
    // A step too long is refused with its reason and its next action.
    let refused = command(
        &mut runtime,
        "sender",
        json!({"op": "plan", "plan": {"nodes": [
            {"key": "fix", "title": "Fix it", "kind": "change", "delivery": "pr",
             "criteria": ["it works"], "steps": ["x".repeat(crate::missions::STEP_CHARS + 1)]},
        ]}}),
    )
    .unwrap_err();
    assert_eq!(
        crate::coordination::split_refusal(&refused),
        ("mission_steps_invalid", Some("fix"))
    );
    assert!(crate::missions::next_action("mission_steps_invalid").contains("80 characters"));

    command(&mut runtime, "sender", json!({"op": "start"})).unwrap();
    with_worker_and_reviewer(&mut runtime);
    assert_eq!(node_view(&runtime, "fix").brief_bytes, None);
    let mut ledger = (*runtime.delivery_state().unwrap()).clone();
    let mut record: crate::coordination::SpawnRecord = serde_json::from_value(json!({
        "id": "spawn-1", "parent": "agent-1", "intent": "mission-1:fix", "name": "worker",
        "kind": "codex", "repo": "/checkouts/fixture", "branch": "fix", "requested_path": null,
        "args": [], "path": null, "pane": null, "child": "agent-2",
    }))
    .unwrap();
    record.brief = Some("Node fix: find the cause, then fix it.".into());
    record.briefed = true;
    ledger.spawns.push(record);
    runtime.publish_delivery(Arc::new(ledger), true);
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "fix", "patch": {"status": "working", "agent_id": "agent-2"}}),
    )
    .unwrap();
    assert_eq!(node_view(&runtime, "fix").brief_bytes, Some(38));
    // The text is not in the map's view; the folded box asks for it.
    assert!(runtime.snapshot.mission_brief.text.is_none());
    assert!(
        runtime.mission_brief_read(super::super::mission_brief::BriefReadPayload {
            mission: "mission-1".into(),
            node: "fix".into(),
        })
    );
    assert_eq!(
        runtime.snapshot.mission_brief.text.as_deref(),
        Some("Node fix: find the cause, then fix it.")
    );
    // The ledger forgetting the spawn and its letter leaves the node's copy.
    let mut ledger = (*runtime.delivery_state().unwrap()).clone();
    ledger.spawns.clear();
    runtime.publish_delivery(Arc::new(ledger), true);
    assert_eq!(node_view(&runtime, "fix").brief_bytes, Some(38));
    // A node with no brief reads as none, never an empty box.
    assert!(
        runtime.mission_brief_read(super::super::mission_brief::BriefReadPayload {
            mission: "mission-1".into(),
            node: "docs".into(),
        })
    );
    assert_eq!(runtime.snapshot.mission_brief.text, None);
}

fn outside_plan() -> Value {
    json!({"op": "plan", "plan": {"nodes": [
        {"key": "parser", "title": "The parser PR", "kind": "wait", "wait": {"pr": 1232}},
        {"key": "lib", "title": "The library branch", "kind": "wait", "wait": {"branch": "feat/lib"}},
        {"key": "fix", "title": "Fix it", "kind": "change", "delivery": "pr",
         "criteria": ["it works"], "depends_on": ["parser", "lib"]},
    ]}})
}

pub(super) fn node_view(runtime: &Runtime, key: &str) -> crate::runtime::missions::NodeView {
    runtime
        .mission_view_of("mission-1")
        .unwrap()
        .nodes
        .into_iter()
        .find(|node| node.key == key)
        .unwrap()
}

/// The commit the view publishes as the node's proof of being in main.
fn in_main(view: &crate::runtime::missions::NodeView) -> Option<String> {
    match &view.landing {
        Some(crate::runtime::mission_landing::NodeLanding::Landed {
            proof: crate::runtime::mission_landing::LandingProof::InMain { commit },
        }) => Some(commit.clone()),
        _ => None,
    }
}

/// PRD mission-map-git-criteria B19, B20: an outside pull request is
/// followed to main from the project's list, an outside branch from its
/// read, and one Hide cannot read waits and says so; the Conductor cannot
/// finish either, and their arrival in main wakes it.
#[test]
fn an_outside_node_is_done_once_its_pull_request_or_branch_is_in_main() {
    use crate::missions::WakeEvent;
    use crate::runtime::mission_outside::{Ask, Found, Owner, Watch};
    use crate::waits::WaitTarget;
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Fix the bug"}),
    )
    .unwrap();
    command(&mut runtime, "sender", outside_plan()).unwrap();
    command(&mut runtime, "sender", json!({"op": "start"})).unwrap();
    let node = crate::node::TEST_NODE;

    runtime.note_mission_pulls(
        node,
        &github(vec![pull(1232, "a1", PullRequestBadge::Open, None)], false),
    );
    assert_eq!(node_view(&runtime, "parser").status, NodeStatus::Working);
    let refused = command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "parser", "patch": {"status": "done"}}),
    )
    .unwrap_err();
    assert!(refused.contains("mission_wait_invalid"), "{refused}");

    runtime.note_mission_pulls(
        node,
        &github(
            vec![pull(1232, "a1", PullRequestBadge::Merged, None)],
            false,
        ),
    );
    assert_eq!(node_view(&runtime, "parser").status, NodeStatus::Done);
    let last = runtime.missions.book.missions[0]
        .wakes
        .last()
        .cloned()
        .unwrap();
    assert_eq!(
        (last.node.as_str(), last.pr, last.event),
        ("parser", Some(1232), WakeEvent::OutsideDone)
    );

    let place = (node.to_owned(), PROJECT.to_owned());
    let round = runtime
        .missions
        .book
        .get("mission-1")
        .unwrap()
        .node("lib")
        .unwrap()
        .outside_round;
    let lib = || Ask {
        owner: Owner::node("mission-1", "lib"),
        watch: Watch::Outside {
            target: WaitTarget::Branch("feat/lib".into()),
            ahead: None,
            reopens: 0,
            round,
        },
    };
    runtime.ingest_outside(
        &place,
        vec![(
            lib(),
            Found::Unread("The branch feat/lib is not in this repository".into()),
        )],
    );
    let read = node_view(&runtime, "lib");
    assert_eq!((read.status, read.unread), (NodeStatus::Working, true));
    runtime.ingest_outside(&place, vec![(lib(), Found::InMain(Some(HEAD.into())))]);
    let read = node_view(&runtime, "lib");
    assert_eq!((read.status, read.unread), (NodeStatus::Done, false));
    let last = runtime.missions.book.missions[0]
        .wakes
        .last()
        .cloned()
        .unwrap();
    assert_eq!(
        (last.node.as_str(), last.pr, last.event),
        ("lib", None, WakeEvent::OutsideDone)
    );
}

/// PRD mission-node-simple D-15: an outside pull request closed without a
/// merge keeps its node in progress with the Conductor asked to look, and
/// the mission cannot close as done until the node is dropped.
#[test]
fn an_outside_pull_request_closed_without_a_merge_asks_the_conductor() {
    use crate::missions::WakeEvent;
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Fix the bug"}),
    )
    .unwrap();
    command(&mut runtime, "sender", outside_plan()).unwrap();
    command(&mut runtime, "sender", json!({"op": "start"})).unwrap();
    runtime.note_mission_pulls(
        crate::node::TEST_NODE,
        &github(
            vec![pull(1232, "a1", PullRequestBadge::Closed, None)],
            false,
        ),
    );
    let parser = node_view(&runtime, "parser");
    assert_eq!(parser.status, NodeStatus::Working);
    let attention = parser.attention.expect("the closed pull request is raised");
    assert_eq!(
        (attention.reason, attention.pr),
        (crate::missions::AttentionReason::PrClosed, Some(1232))
    );
    assert_eq!(node_view(&runtime, "fix").blocked, None);
    let last = runtime.missions.book.missions[0]
        .wakes
        .last()
        .cloned()
        .unwrap();
    assert_eq!(last.event, WakeEvent::Attention);
    let refused = command(
        &mut runtime,
        "sender",
        json!({"op": "close", "end": "done"}),
    )
    .unwrap_err();
    assert!(refused.contains("mission_nodes_unfinished"), "{refused}");
}

fn criteria_plan_checked_by(check: &str) -> Value {
    let mut plan = criteria_plan();
    plan["plan"]["check"] = json!(check);
    plan
}

fn running_criteria_mission(runtime: &mut Runtime) {
    command(
        runtime,
        "sender",
        json!({"op": "create", "title": "Fix the bug"}),
    )
    .unwrap();
    command(runtime, "sender", criteria_plan()).unwrap();
    command(runtime, "sender", json!({"op": "start"})).unwrap();
    with_worker_and_reviewer(runtime);
    checkout_at(runtime, HEAD);
}

/// The fix node of `running_criteria_mission` with its pull request 7 at
/// `HEAD`, every line recorded by its owner and GitHub's CI passing.
fn met_fix(runtime: &mut Runtime) {
    command(
        runtime,
        "sender",
        json!({"op": "node", "node": "fix", "patch": {"status": "working", "agent_id": "agent-2", "pr": 7, "reviewer": "agent-3"}}),
    )
    .unwrap();
    command(runtime, "recipient", record_of("fix", "c1", json!({}))).unwrap();
    command(
        runtime,
        "recipient",
        record_of("fix", "check", json!({"commit": HEAD})),
    )
    .unwrap();
    command(
        runtime,
        "reviewer",
        record_of("fix", "review", json!({"commit": HEAD})),
    )
    .unwrap();
    let read = github(vec![pull(7, HEAD, PullRequestBadge::Open, None)], false);
    runtime.github = read.clone();
    runtime.note_mission_pulls(crate::node::TEST_NODE, &read);
}

fn line_state(runtime: &Runtime, key: &str) -> crate::mission_criteria::CriterionState {
    node_view(runtime, "fix")
        .criteria
        .into_iter()
        .find(|line| line.key == key)
        .unwrap()
        .state
}

/// Review findings 1 and 2: one change that brings a failing pull request
/// along with done is gated as the node it would leave, and a mission
/// waiting on its merges closes itself only while every done node still
/// meets its lines.
#[test]
fn a_waiting_mission_closes_itself_only_while_its_done_nodes_meet_every_line() {
    use crate::mission_criteria::CriterionState;
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    running_criteria_mission(&mut runtime);
    met_fix(&mut runtime);
    let mut failing = pull(8, HEAD, PullRequestBadge::Open, None);
    failing.checks = PullRequestChecks::Failed;
    let read = github(
        vec![pull(7, HEAD, PullRequestBadge::Open, None), failing],
        false,
    );
    runtime.github = read.clone();
    runtime.note_mission_pulls(crate::node::TEST_NODE, &read);
    let refused = command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "fix", "patch": {"status": "done", "pr": 8}}),
    )
    .unwrap_err();
    assert_eq!(
        crate::coordination::split_refusal(&refused),
        ("mission_criteria_unmet", Some("fix: ci"))
    );
    assert_eq!(node_view(&runtime, "fix").pr, Some(7));
    for (node, status) in [("fix", "done"), ("docs", "dropped")] {
        command(
            &mut runtime,
            "sender",
            json!({"op": "node", "node": node, "patch": {"status": status}}),
        )
        .unwrap();
    }
    command(
        &mut runtime,
        "sender",
        json!({"op": "close", "end": "merge_wait"}),
    )
    .unwrap();
    let status = |runtime: &Runtime| runtime.missions.book.get("mission-1").unwrap().status;
    assert_eq!(status(&runtime), MissionStatus::MergeWait);

    // The pull request is merged with a commit no check ran on and GitHub
    // reports no checks for: nothing proved that commit, so the earlier
    // check does not stand for it.
    let late = "e".repeat(40);
    let mut unchecked = pull(7, &late, PullRequestBadge::Merged, None);
    unchecked.checks = PullRequestChecks::None;
    let merged = github(vec![unchecked], false);
    runtime.github = merged.clone();
    runtime.note_mission_pulls(crate::node::TEST_NODE, &merged);
    assert_eq!(line_state(&runtime, "check"), CriterionState::Open);
    assert_eq!(status(&runtime), MissionStatus::MergeWait);

    // The worker runs the check on the merged commit, and the next read
    // closes the mission.
    command(
        &mut runtime,
        "recipient",
        record_of("fix", "check", json!({"commit": late})),
    )
    .unwrap();
    runtime.note_mission_pulls(crate::node::TEST_NODE, &merged);
    assert_eq!(status(&runtime), MissionStatus::Done);
}

/// Review findings 3 and 4: a passed check holds only while Hide reads the
/// folder it ran in at that commit, whoever works there, and a replan
/// that changes the check command asks for it again on the same commit.
#[test]
fn a_check_holds_only_on_its_folders_current_commit_and_its_command() {
    use crate::mission_criteria::CriterionState;
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    running_criteria_mission(&mut runtime);
    met_fix(&mut runtime);
    assert_eq!(line_state(&runtime, "check"), CriterionState::Pass);

    // The same command again keeps the line; another one opens it.
    command(&mut runtime, "sender", criteria_plan()).unwrap();
    assert_eq!(line_state(&runtime, "check"), CriterionState::Pass);
    command(
        &mut runtime,
        "sender",
        criteria_plan_checked_by("cargo test --workspace"),
    )
    .unwrap();
    assert_eq!(line_state(&runtime, "check"), CriterionState::Open);
    command(
        &mut runtime,
        "recipient",
        record_of("fix", "check", json!({"commit": HEAD})),
    )
    .unwrap();
    assert_eq!(line_state(&runtime, "check"), CriterionState::Pass);

    // The worker ending leaves the folder, and its head, known.
    let mut ledger = (**runtime.delivery_ledger.as_ref().unwrap()).clone();
    ledger
        .agents
        .iter_mut()
        .find(|agent| agent.id == "agent-2")
        .unwrap()
        .ended = true;
    runtime.delivery_ledger = Ok(Arc::new(ledger));
    assert_eq!(line_state(&runtime, "check"), CriterionState::Pass);

    // A folder Hide no longer reads has no head; the check still stands for
    // the head of the node's pull request (with-hide/hide#4469), and no
    // longer once that moves on.
    let mission = runtime.missions.book.get_mut("mission-1").unwrap();
    mission.nodes[0].folder = Some("/checkouts/fixture-removed".into());
    assert_eq!(line_state(&runtime, "check"), CriterionState::Pass);
    let pushed = github(
        vec![pull(7, OTHER_HEAD, PullRequestBadge::Open, None)],
        false,
    );
    runtime.github = pushed.clone();
    runtime.note_mission_pulls(crate::node::TEST_NODE, &pushed);
    assert_eq!(line_state(&runtime, "check"), CriterionState::Open);
    let refused = command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "fix", "patch": {"status": "done"}}),
    )
    .unwrap_err();
    assert_eq!(
        crate::coordination::split_refusal(&refused),
        ("mission_criteria_unmet", Some("fix: check"))
    );
}

/// with-hide/hide#2080 review: a ci verdict holds only for the head it was
/// read on. A push moves the pull request to a new head whose runs Hide
/// could not read: the line is open, not the old head's pass, and keeps the
/// node from done.
#[test]
fn a_ci_pass_does_not_hold_after_a_push_whose_checks_are_not_known() {
    use crate::mission_criteria::CriterionState;
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    running_criteria_mission(&mut runtime);
    met_fix(&mut runtime);
    let read = |runtime: &mut Runtime, head: &str, checks| {
        let mut pull = pull(7, head, PullRequestBadge::Open, None);
        pull.checks = checks;
        let read = github(vec![pull], false);
        runtime.github = read.clone();
        runtime.note_mission_pulls(crate::node::TEST_NODE, &read);
    };
    read(&mut runtime, HEAD, PullRequestChecks::Passing);
    assert_eq!(line_state(&runtime, "ci"), CriterionState::Pass);
    let pushed = "f".repeat(40);
    read(&mut runtime, &pushed, PullRequestChecks::Unknown);
    assert_eq!(line_state(&runtime, "ci"), CriterionState::Open);
    let mission = runtime.missions.book.missions[0].clone();
    let fix = mission.node("fix").unwrap();
    let mut done = fix.state.clone();
    done.status = NodeStatus::Done;
    assert!(
        runtime
            .node_unmet(&mission, Node::new(fix.plan, &done))
            .contains(&"ci".to_owned())
    );
}

/// with-hide/hide#2463: GitHub cannot be read while a node holds a pull
/// request. The node still shows its `ci` line, open, so the Conductor can
/// skip it and finish the node; the skip was for the head the read then names
/// and stands, and a push after it opens the line again.
#[test]
fn a_node_with_a_pull_request_holds_an_open_ci_line_while_github_cannot_be_read() {
    use crate::mission_criteria::CriterionState;
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    running_criteria_mission(&mut runtime);
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "fix", "patch": {"status": "working", "agent_id": "agent-2", "pr": 7, "reviewer": "agent-3"}}),
    )
    .unwrap();
    command(&mut runtime, "recipient", record_of("fix", "c1", json!({}))).unwrap();
    command(
        &mut runtime,
        "recipient",
        record_of("fix", "check", json!({"commit": HEAD})),
    )
    .unwrap();
    command(
        &mut runtime,
        "reviewer",
        record_of("fix", "review", json!({"commit": HEAD})),
    )
    .unwrap();
    // No read of GitHub has come: the line is there, open, and holds the node;
    // nothing runs that Hide knows of, so the Conductor is the one it waits on.
    assert_eq!(line_state(&runtime, "ci"), CriterionState::Open);
    assert_eq!(
        node_view(&runtime, "fix").waiting_on,
        Some(crate::missions::WaitingOn::Conductor)
    );
    let done = json!({"op": "node", "node": "fix", "patch": {"status": "done"}});
    let refused = command(&mut runtime, "sender", done.clone()).unwrap_err();
    assert_eq!(
        crate::coordination::split_refusal(&refused),
        ("mission_criteria_unmet", Some("fix: ci"))
    );
    // The Conductor skips it with its reason, and the node is done.
    command(
        &mut runtime,
        "sender",
        json!({"op": "skip", "node": "fix", "line": "ci",
               "reason": "GitHub could not be read; CI passed in gh pr checks"}),
    )
    .unwrap();
    assert_eq!(line_state(&runtime, "ci"), CriterionState::Skipped);
    command(&mut runtime, "sender", done).unwrap();
    assert_eq!(node_view(&runtime, "fix").status, NodeStatus::Done);
    // GitHub is read afterwards: the skip made blind stands for that head.
    ci_read(&mut runtime, PullRequestChecks::Passing, &[]);
    assert_eq!(line_state(&runtime, "ci"), CriterionState::Skipped);
    assert_eq!(node_view(&runtime, "fix").status, NodeStatus::Done);
    // A push is a head nobody skipped for.
    let pushed = "f".repeat(40);
    let mut pushed_pull = pull(7, &pushed, PullRequestBadge::Open, None);
    pushed_pull.checks = PullRequestChecks::Unknown;
    let read = github(vec![pushed_pull], false);
    runtime.github = read.clone();
    runtime.note_mission_pulls(crate::node::TEST_NODE, &read);
    assert_eq!(line_state(&runtime, "ci"), CriterionState::Open);
}

/// with-hide/hide#2463: a mission an earlier build saved holds a node with a
/// pull request and no ci line. While GitHub has not answered for it the
/// node is still held by `ci`, and the Conductor's skip makes the line it
/// goes past, so the node can be done.
#[test]
fn a_node_saved_without_a_ci_line_is_held_by_ci_until_the_conductors_skip_makes_the_line() {
    use crate::mission_criteria::{CriterionKind, CriterionState};
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    running_criteria_mission(&mut runtime);
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "fix", "patch": {"status": "working", "agent_id": "agent-2", "pr": 7, "reviewer": "agent-3"}}),
    )
    .unwrap();
    command(&mut runtime, "recipient", record_of("fix", "c1", json!({}))).unwrap();
    command(
        &mut runtime,
        "recipient",
        record_of("fix", "check", json!({"commit": HEAD})),
    )
    .unwrap();
    command(
        &mut runtime,
        "reviewer",
        record_of("fix", "review", json!({"commit": HEAD})),
    )
    .unwrap();
    // The book as an earlier build saved it: no ci line.
    let mission = runtime.missions.book.get_mut("mission-1").unwrap();
    mission.nodes[0]
        .criteria
        .retain(|line| line.kind != CriterionKind::Ci);
    let done = json!({"op": "node", "node": "fix", "patch": {"status": "done"}});
    let refused = command(&mut runtime, "sender", done.clone()).unwrap_err();
    assert_eq!(
        crate::coordination::split_refusal(&refused),
        ("mission_criteria_unmet", Some("fix: ci"))
    );
    command(
        &mut runtime,
        "sender",
        json!({"op": "skip", "node": "fix", "line": "ci",
               "reason": "GitHub could not be read; CI passed in gh pr checks"}),
    )
    .unwrap();
    assert_eq!(line_state(&runtime, "ci"), CriterionState::Skipped);
    command(&mut runtime, "sender", done).unwrap();
    assert_eq!(node_view(&runtime, "fix").status, NodeStatus::Done);
}

/// The unread line is no longer wanted once GitHub says what the pull
/// request's checks are: none, or, on a merged pull request, nothing to
/// read any more; and it follows them where there are some.
#[test]
fn an_open_ci_line_goes_when_its_pull_request_has_no_checks_and_follows_them_when_it_has() {
    use crate::mission_criteria::CriterionState;
    let has_ci = |runtime: &Runtime| {
        node_view(runtime, "fix")
            .criteria
            .iter()
            .any(|line| line.key == "ci")
    };
    let attach = |runtime: &mut Runtime| {
        command(
            runtime,
            "sender",
            json!({"op": "node", "node": "fix", "patch": {"status": "working", "agent_id": "agent-2", "pr": 7}}),
        )
        .unwrap();
    };
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    running_criteria_mission(&mut runtime);
    attach(&mut runtime);
    assert!(has_ci(&runtime));
    ci_read(&mut runtime, PullRequestChecks::None, &[]);
    assert!(!has_ci(&runtime));
    // Checks that start running put it back.
    ci_read(&mut runtime, PullRequestChecks::Pending, &[]);
    assert_eq!(line_state(&runtime, "ci"), CriterionState::Open);
    ci_read(&mut runtime, PullRequestChecks::Passing, &[]);
    assert_eq!(line_state(&runtime, "ci"), CriterionState::Pass);

    // A merged pull request whose checks cannot be read holds no line that
    // never read them.
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    running_criteria_mission(&mut runtime);
    attach(&mut runtime);
    assert!(has_ci(&runtime));
    let mut merged = pull(7, HEAD, PullRequestBadge::Merged, None);
    merged.checks = PullRequestChecks::Unknown;
    let read = github(vec![merged], false);
    runtime.github = read.clone();
    runtime.note_mission_pulls(crate::node::TEST_NODE, &read);
    assert!(!has_ci(&runtime));
}

/// Review finding 5, D-15: a pull request's CI gets one rerun per head
/// however many runs GitHub reports, and the line still follows the run that
/// finished last on that head; the node stays in progress throughout.
#[test]
fn a_ci_line_follows_the_last_run_on_its_head_after_its_rerun() {
    use crate::mission_criteria::CriterionState;
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    running_criteria_mission(&mut runtime);
    met_fix(&mut runtime);
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "fix", "patch": {"status": "working"}}),
    )
    .unwrap();
    let read = |runtime: &mut Runtime, checks| {
        let mut pull = pull(7, HEAD, PullRequestBadge::Open, None);
        pull.checks = checks;
        let read = github(vec![pull], false);
        runtime.github = read.clone();
        runtime.note_mission_pulls(crate::node::TEST_NODE, &read);
    };
    read(&mut runtime, PullRequestChecks::Failed);
    assert_eq!(line_state(&runtime, "ci"), CriterionState::Fail);
    assert_eq!(node_view(&runtime, "fix").status, NodeStatus::Working);
    // The rerun runs and passes: the line passes with its rerun counted.
    read(&mut runtime, PullRequestChecks::Pending);
    read(&mut runtime, PullRequestChecks::Passing);
    assert_eq!(line_state(&runtime, "ci"), CriterionState::Pass);
    assert_eq!(node_view(&runtime, "fix").status, NodeStatus::Working);
    // Another run on the same head fails: there is no second rerun.
    read(&mut runtime, PullRequestChecks::Pending);
    read(&mut runtime, PullRequestChecks::Failed);
    assert_eq!(line_state(&runtime, "ci"), CriterionState::Fail);
    assert_eq!(node_view(&runtime, "fix").status, NodeStatus::Working);
    // Someone runs it again on that head and it passes: the line passes.
    read(&mut runtime, PullRequestChecks::Passing);
    assert_eq!(line_state(&runtime, "ci"), CriterionState::Pass);
}

/// Review finding 6: a mission whose change reaches main as its branch,
/// with no GitHub, waits after its close until Hide reads that branch in
/// main, and then closes itself with the commit it found.
#[test]
fn a_branch_mission_waits_for_its_branch_to_reach_main_then_closes() {
    use crate::runtime::mission_outside::Found;
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Fix the bug"}),
    )
    .unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "plan", "plan": {"nodes": [
            {"key": "fix", "title": "Fix it", "kind": "change", "delivery": "direct", "criteria": ["it works"]},
        ]}}),
    )
    .unwrap();
    command(&mut runtime, "sender", json!({"op": "start"})).unwrap();
    without_gate(&mut runtime);
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "fix", "patch": {"status": "done", "branch": "feat/fix"}}),
    )
    .unwrap();
    let (closed, _) = command(
        &mut runtime,
        "sender",
        json!({"op": "close", "end": "merge_wait"}),
    )
    .unwrap();
    assert_eq!(closed["mission"]["status"], "merge_wait");
    let status = |runtime: &Runtime| runtime.missions.book.get("mission-1").unwrap().status;
    land(&mut runtime, "fix", Found::Open);
    assert_eq!(status(&runtime), MissionStatus::MergeWait);
    land(&mut runtime, "fix", Found::InMain(Some(HEAD.into())));
    assert_eq!(status(&runtime), MissionStatus::Done);
    assert_eq!(in_main(&node_view(&runtime, "fix")).as_deref(), Some(HEAD));
}

/// The branch read Hide asks for `node` of the waiting mission now.
fn landing_ask(runtime: &Runtime, node: &str) -> crate::runtime::mission_outside::Ask {
    use crate::runtime::mission_outside::{Ask, Owner, Watch};
    let mission = runtime.missions.book.get("mission-1").unwrap();
    let row = mission.node(node).unwrap();
    Ask {
        owner: Owner::node("mission-1", node),
        watch: Watch::Landing {
            branch: row.branch.clone(),
            base: mission.blueprint.destination.clone(),
            reopens: runtime.missions.outside.reopens_of("mission-1"),
            done: row.finished_at_unix_ms,
        },
    }
}

/// `found` as the answer of a branch read for `node` asked now.
fn land(runtime: &mut Runtime, node: &str, found: crate::runtime::mission_outside::Found) {
    let ask = landing_ask(runtime, node);
    answer(runtime, ask, found);
}

fn answer(
    runtime: &mut Runtime,
    ask: crate::runtime::mission_outside::Ask,
    found: crate::runtime::mission_outside::Found,
) {
    let place = (crate::node::TEST_NODE.to_owned(), PROJECT.to_owned());
    runtime.ingest_outside(&place, vec![(ask, found)]);
}

/// A running mission of two direct changes, `a` on `feat/a` worked by
/// `recipient` and `b` on `feat/b` worked by `reviewer`, each done with its
/// line met and waiting on its branch.
fn waiting_on_branches(runtime: &mut Runtime) {
    two_done_branches(runtime);
    let (closed, _) = command(
        runtime,
        "sender",
        json!({"op": "close", "end": "merge_wait"}),
    )
    .unwrap();
    assert_eq!(closed["mission"]["status"], "merge_wait");
}

/// The same mission still running, each change done with its line met.
fn two_done_branches(runtime: &mut Runtime) {
    command(
        runtime,
        "sender",
        json!({"op": "create", "title": "Two branches"}),
    )
    .unwrap();
    command(
        runtime,
        "sender",
        json!({"op": "plan", "plan": {"nodes": [
            {"key": "a", "title": "A", "kind": "change", "delivery": "direct", "criteria": ["a works"]},
            {"key": "b", "title": "B", "kind": "change", "delivery": "direct", "criteria": ["b works"]},
        ]}}),
    )
    .unwrap();
    command(runtime, "sender", json!({"op": "start"})).unwrap();
    with_worker_and_reviewer(runtime);
    for (node, agent, pane) in [("a", "agent-2", "recipient"), ("b", "agent-3", "reviewer")] {
        command(
            runtime,
            "sender",
            json!({"op": "node", "node": node, "patch": {"status": "working", "agent_id": agent, "branch": format!("feat/{node}")}}),
        )
        .unwrap();
        command(runtime, pane, record_of(node, "c1", json!({}))).unwrap();
        command(
            runtime,
            "sender",
            json!({"op": "node", "node": node, "patch": {"status": "done"}}),
        )
        .unwrap();
    }
}

fn mission_status(runtime: &Runtime) -> MissionStatus {
    runtime.missions.book.get("mission-1").unwrap().status
}

/// Re-review finding 1: a waiting mission closes by itself, on its pull
/// request merged, only by the rule the Conductor's close is held to: a
/// node a defect sent back to work, or a node failed, keeps it waiting.
#[test]
fn a_mission_waiting_on_its_pull_requests_keeps_waiting_while_a_node_is_back_at_work_or_failed() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    running_criteria_mission(&mut runtime);
    met_fix(&mut runtime);
    for (node, status) in [("fix", "done"), ("docs", "dropped")] {
        command(
            &mut runtime,
            "sender",
            json!({"op": "node", "node": node, "patch": {"status": status}}),
        )
        .unwrap();
    }
    command(
        &mut runtime,
        "sender",
        json!({"op": "close", "end": "merge_wait"}),
    )
    .unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "defect", "node": "fix", "found_by": "docs", "line": "drops a v1 node"}),
    )
    .unwrap();
    assert_eq!(node_view(&runtime, "fix").status, NodeStatus::Working);
    let merged = github(vec![pull(7, HEAD, PullRequestBadge::Merged, None)], false);
    runtime.github = merged.clone();
    runtime.note_mission_pulls(crate::node::TEST_NODE, &merged);
    assert_eq!(mission_status(&runtime), MissionStatus::MergeWait);
}

/// Re-review finding 1: the same rule holds the close a waiting mission
/// makes on its branches in main.
#[test]
fn a_mission_waiting_on_its_branches_keeps_waiting_while_a_node_is_back_at_work() {
    use crate::runtime::mission_outside::Found;
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    waiting_on_branches(&mut runtime);
    command(
        &mut runtime,
        "sender",
        json!({"op": "defect", "node": "b", "found_by": "a", "line": "b drops a field"}),
    )
    .unwrap();
    land(&mut runtime, "a", Found::InMain(Some(HEAD.into())));
    assert_eq!(mission_status(&runtime), MissionStatus::MergeWait);
}

/// Re-review finding 2: a branch read in main proves that branch, at that
/// node's finish, in that wait: a node moved to another branch, a branch
/// that moved on, a reopened mission and an answer asked before any of
/// them prove nothing.
#[test]
fn a_branch_read_in_main_proves_only_that_branch_while_its_node_and_wait_stand() {
    use crate::runtime::mission_outside::Found;
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    waiting_on_branches(&mut runtime);
    let (a1, b1, c1) = ("a".repeat(40), "b".repeat(40), "c".repeat(40));
    land(&mut runtime, "a", Found::InMain(Some(a1.clone())));
    assert_eq!(in_main(&node_view(&runtime, "a")), Some(a1.clone()));
    let before_move = landing_ask(&runtime, "a");

    // The Conductor moves `a` to another branch: what was read of the old
    // one proves nothing, then or when its late answer comes.
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "a", "patch": {"branch": "feat/c"}}),
    )
    .unwrap();
    assert_eq!(in_main(&node_view(&runtime, "a")), None);
    answer(&mut runtime, before_move, Found::InMain(Some(a1)));
    land(&mut runtime, "b", Found::InMain(Some(b1.clone())));
    assert_eq!(mission_status(&runtime), MissionStatus::MergeWait);
    assert_eq!(in_main(&node_view(&runtime, "a")), None);

    // A branch that moved on past main is no longer in it.
    land(&mut runtime, "b", Found::Open);
    assert_eq!(in_main(&node_view(&runtime, "b")), None);
    land(&mut runtime, "b", Found::InMain(Some(b1.clone())));
    land(&mut runtime, "a", Found::InMain(Some(c1.clone())));
    assert_eq!(mission_status(&runtime), MissionStatus::Done);

    // Reopened, the same branches are read again before it closes, and an
    // answer asked in the earlier wait proves nothing in the next.
    let earlier = landing_ask(&runtime, "a");
    command(&mut runtime, "sender", json!({"op": "reopen"})).unwrap();
    assert_eq!(
        (
            in_main(&node_view(&runtime, "a")),
            in_main(&node_view(&runtime, "b"))
        ),
        (None, None)
    );
    let (closed, _) = command(
        &mut runtime,
        "sender",
        json!({"op": "close", "end": "merge_wait"}),
    )
    .unwrap();
    assert_eq!(closed["mission"]["status"], "merge_wait");
    land(&mut runtime, "b", Found::InMain(Some(b1)));
    answer(&mut runtime, earlier, Found::InMain(Some(c1.clone())));
    assert_eq!(mission_status(&runtime), MissionStatus::MergeWait);
    assert_eq!(in_main(&node_view(&runtime, "a")), None);
    land(&mut runtime, "a", Found::InMain(Some(c1)));
    assert_eq!(mission_status(&runtime), MissionStatus::Done);
}

/// Third re-review finding 1: a branch read that could not answer proves
/// nothing, as the branch may have moved past main unseen, so what an
/// earlier read found in main closes the mission neither by itself nor by
/// the Conductor's close; the node shows unread until a read finds it in
/// main again.
#[test]
fn a_branch_that_could_not_be_read_again_keeps_its_mission_waiting_until_read_in_main() {
    use crate::runtime::mission_outside::Found;
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    waiting_on_branches(&mut runtime);
    let (a1, b1) = ("a".repeat(40), "b".repeat(40));
    land(&mut runtime, "a", Found::InMain(Some(a1.clone())));
    assert_eq!(in_main(&node_view(&runtime, "a")), Some(a1.clone()));

    // The next read cannot see `a` while `b` reaches main.
    land(
        &mut runtime,
        "a",
        Found::Unread("The branch feat/a is not in this repository or its last fetch".into()),
    );
    land(&mut runtime, "b", Found::InMain(Some(b1)));
    assert_eq!(mission_status(&runtime), MissionStatus::MergeWait);
    let a = node_view(&runtime, "a");
    assert_eq!((in_main(&a), a.unread), (None, true));
    let (closed, _) = command(
        &mut runtime,
        "sender",
        json!({"op": "close", "end": "merge_wait"}),
    )
    .unwrap();
    assert_eq!(closed["mission"]["status"], "merge_wait");

    land(&mut runtime, "a", Found::InMain(Some(a1.clone())));
    assert_eq!(mission_status(&runtime), MissionStatus::Done);
    let a = node_view(&runtime, "a");
    assert_eq!((in_main(&a), a.unread), (Some(a1), false));
}

/// This machine's host answering a node's calls, as the core's link to it
/// does.
struct Host(hide_host::serve::Env);

impl crate::node_access::NodeLink for Host {
    fn call(
        &self,
        call: hide_node_link::protocol::Call,
        _: Duration,
    ) -> Result<crate::node_access::LinkAnswer, crate::node_access::LinkError> {
        hide_host::serve::handle_in(call, &self.0)
            .map(crate::node_access::LinkAnswer::Parsed)
            .map_err(crate::node_access::LinkError::Refused)
    }
}

fn git_in(root: &std::path::Path, args: &[&str]) -> String {
    let output = std::process::Command::new("git")
        .arg("-C")
        .arg(root)
        .args(args)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap().trim().to_owned()
}

/// Review finding 14: in a repository with no remote, a git mission's main
/// is the branch the repository's main worktree has out. An outside branch
/// whose own commit Hide read is done once merged there, a waiting
/// mission's own branch keeps it waiting until it is merged too, and the
/// commit found is the one in main.
#[test]
fn a_git_mission_in_a_repository_with_no_remote_follows_its_branches_into_main() {
    use crate::missions::WakeEvent;
    let folder = tempfile::tempdir().unwrap();
    let repo = hide_platform::fs::identity::canonical(folder.path()).unwrap();
    for args in [
        &["init", "-q", "-b", "trunk"][..],
        &["config", "user.name", "Fixture"],
        &["config", "user.email", "fixture@example.invalid"],
        &["config", "commit.gpgsign", "false"],
        &["commit", "-q", "--allow-empty", "-m", "seed"],
        &["branch", "feat/lib"],
        &["branch", "feat/fix"],
    ] {
        git_in(&repo, args);
    }
    for branch in ["feat/lib", "feat/fix"] {
        git_in(&repo, &["checkout", "-q", branch]);
        git_in(&repo, &["commit", "-q", "--allow-empty", "-m", branch]);
    }
    git_in(&repo, &["checkout", "-q", "trunk"]);
    let listed = hide_host::worktrees::read(
        &repo,
        &Default::default(),
        None,
        None,
        &hide_host::worktrees::Measured::default(),
        hide_host::worktrees::Remeasure::Every,
    )
    .unwrap();
    assert_eq!(listed.base_branch.as_deref(), Some("trunk"));
    let root = hide_platform::path::to_wire(&repo).unwrap();

    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Fix the bug"}),
    )
    .unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "plan", "plan": {"nodes": [
            {"key": "lib", "title": "The library branch", "kind": "wait", "wait": {"branch": "feat/lib"}},
            {"key": "fix", "title": "Fix it", "kind": "change", "delivery": "direct",
             "criteria": ["it works"], "depends_on": ["lib"]},
        ]}}),
    )
    .unwrap();
    command(&mut runtime, "sender", json!({"op": "start"})).unwrap();
    without_gate(&mut runtime);
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "fix", "patch": {"status": "done", "branch": "feat/fix"}}),
    )
    .unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "close", "end": "merge_wait"}),
    )
    .unwrap();
    // The mission's project is the repository on disk.
    runtime.missions.book.missions[0].project = root.clone();
    runtime
        .worktree_catalog
        .projects
        .push(crate::model::ProjectWorktreesSnapshot {
            root_path: root.clone(),
            base_branch: listed.base_branch.clone(),
            ..Default::default()
        });
    let host = Host(hide_host::serve::Env::standalone(Some(repo.clone())));
    let device = crate::node::TEST_NODE;
    let status = |runtime: &Runtime| runtime.missions.book.get("mission-1").unwrap().status;

    // Hide reads the library branch's own commit before main takes it.
    runtime.read_outside_through(device, &root, &host);
    let lib = node_view(&runtime, "lib");
    assert_eq!((lib.status, lib.unread), (NodeStatus::Working, false));
    git_in(&repo, &["merge", "-q", "--no-ff", "-m", "lib", "feat/lib"]);
    runtime.read_outside_through(device, &root, &host);
    let lib = node_view(&runtime, "lib");
    assert_eq!((lib.status, lib.unread), (NodeStatus::Done, false));
    let last = runtime.missions.book.missions[0]
        .wakes
        .last()
        .cloned()
        .unwrap();
    assert_eq!(
        (last.node.as_str(), last.event),
        ("lib", WakeEvent::OutsideDone)
    );
    assert_eq!(status(&runtime), MissionStatus::MergeWait);
    assert_eq!(runtime.missions.book.missions[0].nodes[1].in_main, None);

    git_in(&repo, &["merge", "-q", "--no-ff", "-m", "fix", "feat/fix"]);
    runtime.read_outside_through(device, &root, &host);
    assert_eq!(status(&runtime), MissionStatus::Done);
    // The commit found in main is what `hide mission show` and the
    // snapshot give the map for `→ main <sha7>`, beside a commit the
    // Conductor never recorded.
    let landed = git_in(&repo, &["rev-parse", "feat/fix"]);
    let (shown, _) = command(
        &mut runtime,
        "sender",
        json!({"op": "show", "mission": "mission-1"}),
    )
    .unwrap();
    let fix = &shown["mission"]["nodes"][1];
    assert_eq!(
        (&fix["landing"]["proof"]["commit"], &fix["commit"]),
        (&json!(landed), &Value::Null)
    );
    runtime.refresh_missions();
    let snapshot = serde_json::to_value(&runtime.snapshot.missions).unwrap();
    let published = snapshot["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|mission| mission["id"] == "mission-1")
        .unwrap();
    assert_eq!(
        published["nodes"][1]["landing"]["proof"]["commit"],
        json!(landed)
    );
}

/// GitHub's answer for the project at `root`: one pull request it merged
/// into `trunk` from the branch at `head`.
fn merged_into_trunk(root: &str, head: &str) -> GithubSnapshot {
    let mut merged = pull(9, head, PullRequestBadge::Merged, None);
    merged.base_branch = "trunk".into();
    GithubSnapshot {
        projects: vec![GithubProjectSnapshot {
            pull_requests_read: true,
            root_path: root.into(),
            pull_requests: vec![merged],
            ..Default::default()
        }],
    }
}

/// mission-23: an outside branch is in main once work of its own reached
/// main, never because it was cut from main. In a repository with no
/// remote, a branch with no commit of its own waits, and keeps waiting
/// while main moves on; once Hide read a commit of its own on it, that
/// commit reaching main by a fast-forward makes it done, across a restart
/// between the two. A branch GitHub squash-merged is done though main never
/// holds its commits; one merged before the mission named it, with no pull
/// request to show for it, waits and says how to finish it, as does one
/// whose commits Hide saw were replaced by a force push.
#[test]
fn an_outside_branch_is_in_main_only_once_its_own_work_reached_main() {
    let folder = tempfile::tempdir().unwrap();
    let repo = hide_platform::fs::identity::canonical(folder.path()).unwrap();
    for args in [
        &["init", "-q", "-b", "trunk"][..],
        &["config", "user.name", "Fixture"],
        &["config", "user.email", "fixture@example.invalid"],
        &["config", "commit.gpgsign", "false"],
        &["commit", "-q", "--allow-empty", "-m", "seed"],
        &["branch", "feat/cut"],
        &["branch", "feat/old"],
        &["branch", "feat/squashed"],
        &["branch", "feat/forced"],
    ] {
        git_in(&repo, args);
    }
    for branch in ["feat/old", "feat/squashed", "feat/forced"] {
        git_in(&repo, &["checkout", "-q", branch]);
        git_in(&repo, &["commit", "-q", "--allow-empty", "-m", branch]);
    }
    git_in(&repo, &["checkout", "-q", "trunk"]);
    // Merged for real before the mission names it, with no pull request.
    git_in(&repo, &["merge", "-q", "--no-ff", "-m", "old", "feat/old"]);
    let root = hide_platform::path::to_wire(&repo).unwrap();

    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Fix the bug"}),
    )
    .unwrap();
    let outside = |key: &str, branch: &str| json!({"key": key, "title": key, "kind": "wait", "wait": {"branch": branch}});
    command(
        &mut runtime,
        "sender",
        json!({"op": "plan", "plan": {"nodes": [
            outside("cut", "feat/cut"),
            outside("old", "feat/old"),
            outside("squashed", "feat/squashed"),
            outside("forced", "feat/forced"),
        ]}}),
    )
    .unwrap();
    command(&mut runtime, "sender", json!({"op": "start"})).unwrap();
    runtime.missions.book.missions[0].project = root.clone();
    runtime
        .worktree_catalog
        .projects
        .push(crate::model::ProjectWorktreesSnapshot {
            root_path: root.clone(),
            base_branch: Some("trunk".into()),
            ..Default::default()
        });
    let squashed = git_in(&repo, &["rev-parse", "feat/squashed"]);
    runtime.github = merged_into_trunk(&root, &squashed);
    let host = Host(hide_host::serve::Env::standalone(Some(repo.clone())));
    let device = crate::node::TEST_NODE;
    let status = |runtime: &Runtime, key: &str| {
        let read = node_view(runtime, key);
        assert!(!read.unread, "{key} was read");
        read.status
    };
    let line = |runtime: &Runtime, key: &str| node_view(runtime, key).line.unwrap_or_default();

    runtime.read_outside_through(device, &root, &host);
    assert_eq!(status(&runtime, "cut"), NodeStatus::Working);
    // The Conductor reads why it waits, and what finishes it, in the line.
    assert!(line(&runtime, "cut").contains("has not seen a commit of its own"));
    assert_eq!(status(&runtime, "old"), NodeStatus::Working);
    assert!(line(&runtime, "old").contains("name its pull request instead, or drop the node"));
    assert_eq!(status(&runtime, "squashed"), NodeStatus::Done);
    assert_eq!(status(&runtime, "forced"), NodeStatus::Working);
    assert!(line(&runtime, "forced").contains("commits main does not have"));

    // Main moving on leaves the cut branch behind it, still with nothing
    // of its own.
    git_in(&repo, &["commit", "-q", "--allow-empty", "-m", "elsewhere"]);
    runtime.read_outside_through(device, &root, &host);
    assert_eq!(status(&runtime, "cut"), NodeStatus::Working);

    git_in(&repo, &["checkout", "-q", "feat/cut"]);
    git_in(&repo, &["rebase", "-q", "trunk"]);
    git_in(&repo, &["commit", "-q", "--allow-empty", "-m", "the work"]);
    // The forced branch's commit is thrown away for main's head.
    git_in(&repo, &["branch", "-f", "feat/forced", "trunk"]);
    runtime.read_outside_through(device, &root, &host);
    assert_eq!(status(&runtime, "cut"), NodeStatus::Working);
    assert!(line(&runtime, "cut").contains("commits main does not have"));
    assert_eq!(status(&runtime, "forced"), NodeStatus::Working);
    assert!(line(&runtime, "forced").contains("were replaced"));

    // A restart reads the book back and forgets every read.
    let stored: crate::missions::MissionBook =
        serde_json::from_value(serde_json::to_value(&runtime.missions.book).unwrap()).unwrap();
    runtime.missions.book = stored;
    runtime.missions.outside = Default::default();
    git_in(&repo, &["checkout", "-q", "trunk"]);
    git_in(&repo, &["merge", "-q", "--ff-only", "feat/cut"]);
    runtime.read_outside_through(device, &root, &host);
    assert_eq!(status(&runtime, "cut"), NodeStatus::Done);
    assert!(line(&runtime, "cut").contains("In main"));
}

/// Review of #1961: what Hide saw of an outside branch belongs to one
/// round of its node. An answer asked before the node named another branch
/// and then the first again is dropped, so it cannot bring back what the
/// replan dropped; a node put back to work after it was done starts with
/// nothing seen, and so does a reopened mission's.
#[test]
fn an_outside_branch_answer_from_an_earlier_round_proves_nothing() {
    use crate::runtime::mission_outside::{Ask, Found, Owner, Watch};
    use crate::waits::WaitTarget;
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Fix the bug"}),
    )
    .unwrap();
    let plan = |branch: &str| {
        json!({"op": "plan", "plan": {"nodes": [
            {"key": "lib", "title": "lib", "kind": "wait", "wait": {"branch": branch}},
        ]}})
    };
    command(&mut runtime, "sender", plan("feat/a")).unwrap();
    command(&mut runtime, "sender", json!({"op": "start"})).unwrap();
    let place = (crate::node::TEST_NODE.to_owned(), PROJECT.to_owned());
    let ask = |runtime: &Runtime| Ask {
        owner: Owner::node("mission-1", "lib"),
        watch: Watch::Outside {
            target: WaitTarget::Branch("feat/a".into()),
            ahead: None,
            reopens: runtime.missions.outside.reopens_of("mission-1"),
            round: runtime.missions.book.missions[0].nodes[0].outside_round,
        },
    };
    let seen = |runtime: &Runtime| {
        runtime.missions.book.missions[0].nodes[0]
            .branch_ahead
            .clone()
    };
    let late = ask(&runtime);

    command(&mut runtime, "sender", plan("feat/b")).unwrap();
    command(&mut runtime, "sender", plan("feat/a")).unwrap();
    // A node taken out of the plan and put back gets a round never given.
    let before = runtime.missions.book.missions[0].nodes[0].outside_round;
    command(
        &mut runtime,
        "sender",
        json!({"op": "plan", "plan": {"nodes": [
            {"key": "other", "title": "other", "kind": "wait", "wait": {"branch": "feat/a"}},
        ]}}),
    )
    .unwrap();
    command(&mut runtime, "sender", plan("feat/a")).unwrap();
    assert!(runtime.missions.book.missions[0].nodes[0].outside_round > before);
    runtime.ingest_outside(&place, vec![(late, Found::Ahead("a".repeat(40)))]);
    assert_eq!(seen(&runtime), None);
    assert_eq!(node_view(&runtime, "lib").line, None);

    // An answer of this round is taken.
    let current = ask(&runtime);
    runtime.ingest_outside(&place, vec![(current, Found::Ahead("b".repeat(40)))]);
    assert_eq!(seen(&runtime), Some("b".repeat(40)));
    let current = ask(&runtime);
    runtime.ingest_outside(&place, vec![(current, Found::InMain(Some("b".repeat(40))))]);
    assert_eq!(node_view(&runtime, "lib").status, NodeStatus::Done);

    // Back to work after it was done: a new round, nothing seen, and an
    // answer asked before it is dropped.
    let late = ask(&runtime);
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "lib", "patch": {"status": "working"}}),
    )
    .unwrap();
    assert_eq!(seen(&runtime), None);
    runtime.ingest_outside(&place, vec![(late, Found::Ahead("c".repeat(40)))]);
    assert_eq!(seen(&runtime), None);

    let current = ask(&runtime);

    runtime.ingest_outside(&place, vec![(current, Found::Ahead("d".repeat(40)))]);
    assert_eq!(seen(&runtime), Some("d".repeat(40)));
    let late = ask(&runtime);
    let current = ask(&runtime);
    runtime.ingest_outside(&place, vec![(current, Found::InMain(Some("d".repeat(40))))]);
    command(
        &mut runtime,
        "sender",
        json!({"op": "close", "end": "merge_wait"}),
    )
    .unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "reopen", "mission": "mission-1"}),
    )
    .unwrap();
    assert_eq!(seen(&runtime), None);
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "lib", "patch": {"status": "working"}}),
    )
    .unwrap();
    runtime.ingest_outside(&place, vec![(late, Found::Ahead("e".repeat(40)))]);
    assert_eq!(seen(&runtime), None);
}

/// This machine's node, which on its first resolve of `trunk` moves main
/// on and cuts `topic` again at the new tip before it answers, as another
/// session can between two git calls of one read.
struct MovesMain {
    repo: std::path::PathBuf,
    host: Host,
    moved: std::sync::atomic::AtomicBool,
}

impl crate::node_access::NodeLink for MovesMain {
    fn call(
        &self,
        call: hide_node_link::protocol::Call,
        timeout: Duration,
    ) -> Result<crate::node_access::LinkAnswer, crate::node_access::LinkError> {
        let resolves_main = matches!(
            &call,
            hide_node_link::protocol::Call::Git {
                command: hide_node_link::git::GitCommand::RefCommit { name },
                ..
            } if name == "trunk"
        );
        let answer = crate::node_access::NodeLink::call(&self.host, call, timeout);
        if resolves_main && !self.moved.swap(true, std::sync::atomic::Ordering::SeqCst) {
            git_in(
                &self.repo,
                &["commit", "-q", "--allow-empty", "-m", "main moves on"],
            );
            git_in(&self.repo, &["branch", "-f", "topic", "trunk"]);
        }
        answer
    }
}

/// Review of #1961, round 2: main moving on, and the outside branch being
/// cut again at its new tip, between the git calls of one read never reads
/// the branch ahead, so a later read cannot find that head in main and call
/// the node done; the branch still has no commit of its own.
#[test]
fn a_branch_cut_from_a_main_that_moved_during_the_read_has_no_work_of_its_own() {
    let folder = tempfile::tempdir().unwrap();
    let repo = hide_platform::fs::identity::canonical(folder.path()).unwrap();
    for args in [
        &["init", "-q", "-b", "trunk"][..],
        &["config", "user.name", "Fixture"],
        &["config", "user.email", "fixture@example.invalid"],
        &["config", "commit.gpgsign", "false"],
        &["commit", "-q", "--allow-empty", "-m", "seed"],
        &["branch", "topic"],
    ] {
        git_in(&repo, args);
    }
    let root = hide_platform::path::to_wire(&repo).unwrap();
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Fix the bug"}),
    )
    .unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "plan", "plan": {"nodes": [
            {"key": "topic", "title": "topic", "kind": "wait", "wait": {"branch": "topic"}},
        ]}}),
    )
    .unwrap();
    command(&mut runtime, "sender", json!({"op": "start"})).unwrap();
    runtime.missions.book.missions[0].project = root.clone();
    runtime
        .worktree_catalog
        .projects
        .push(crate::model::ProjectWorktreesSnapshot {
            root_path: root.clone(),
            base_branch: Some("trunk".into()),
            ..Default::default()
        });
    let node = MovesMain {
        repo: repo.clone(),
        host: Host(hide_host::serve::Env::standalone(Some(repo.clone()))),
        moved: Default::default(),
    };
    let device = crate::node::TEST_NODE;

    for _ in 0..2 {
        runtime.read_outside_through(device, &root, &node);
        let read = node_view(&runtime, "topic");
        assert_eq!((read.status, read.unread), (NodeStatus::Working, false));
        assert!(
            read.line
                .unwrap_or_default()
                .contains("has not seen a commit of its own")
        );
    }
    assert!(node.moved.load(std::sync::atomic::Ordering::SeqCst));
    assert_eq!(
        runtime.missions.book.missions[0].nodes[0].branch_ahead,
        None
    );
}

/// verify-screen's finding on #1729: a direct change already in main is
/// read there as soon as its node is done, while the mission still runs, so
/// the map shows `→ main` and not `합치기 남음`; the node turning done starts
/// the read through the worker and this machine's node with no other
/// trigger, a running mission does not close on it, and a close as
/// `merge_wait` after it is done at once.
#[test]
fn a_direct_change_already_in_main_is_read_there_when_it_is_done_while_its_mission_runs() {
    use std::sync::mpsc;
    use std::time::Instant;
    let folder = tempfile::tempdir().unwrap();
    let repo = hide_platform::fs::identity::canonical(folder.path()).unwrap();
    for args in [
        &["init", "-q", "-b", "trunk"][..],
        &["config", "user.name", "Fixture"],
        &["config", "user.email", "fixture@example.invalid"],
        &["config", "commit.gpgsign", "false"],
        &["commit", "-q", "--allow-empty", "-m", "seed"],
        &["checkout", "-q", "-b", "land-a"],
        &["commit", "-q", "--allow-empty", "-m", "land-a"],
        &["checkout", "-q", "trunk"],
        &["merge", "-q", "--no-ff", "-m", "land-a", "land-a"],
    ] {
        git_in(&repo, args);
    }
    let landed = git_in(&repo, &["rev-parse", "land-a"]);
    let root = hide_platform::path::to_wire(&repo).unwrap();

    let fixture = conducting();
    let (changed, changes) = mpsc::channel();
    {
        let mut runtime = fixture.runtime.lock().unwrap();
        runtime.install_worker_context(
            Arc::downgrade(&fixture.runtime),
            ChangeNotifier::announcing(move || {
                let _ = changed.send(());
            }),
        );
        runtime.own_node = Arc::new(hide_node::Local::new(Some(repo.clone())));
        runtime
            .worktree_catalog
            .projects
            .push(crate::model::ProjectWorktreesSnapshot {
                root_path: root.clone(),
                base_branch: Some("trunk".into()),
                ..Default::default()
            });
        command(
            &mut runtime,
            "sender",
            json!({"op": "create", "title": "Land a"}),
        )
        .unwrap();
        runtime.missions.book.missions[0].project = root.clone();
        command(
            &mut runtime,
            "sender",
            json!({"op": "plan", "plan": {"nodes": [
                {"key": "a", "title": "A", "kind": "change", "delivery": "direct", "criteria": ["a works"]},
            ]}}),
        )
        .unwrap();
        command(&mut runtime, "sender", json!({"op": "start"})).unwrap();
        with_worker_and_reviewer(&mut runtime);
        command(
            &mut runtime,
            "sender",
            json!({"op": "node", "node": "a", "patch": {"status": "working", "agent_id": "agent-2", "branch": "land-a"}}),
        )
        .unwrap();
        command(&mut runtime, "recipient", record_of("a", "c1", json!({}))).unwrap();
        assert_eq!(in_main(&node_view(&runtime, "a")), None);
        command(
            &mut runtime,
            "sender",
            json!({"op": "node", "node": "a", "patch": {"status": "done"}}),
        )
        .unwrap();
    }
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        {
            let runtime = fixture.runtime.lock().unwrap();
            if in_main(&node_view(&runtime, "a")).is_some() {
                break;
            }
        }
        changes
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .expect("the done branch was read before the deadline");
    }
    let mut runtime = fixture.runtime.lock().unwrap();
    let (shown, _) = command(
        &mut runtime,
        "sender",
        json!({"op": "show", "mission": "mission-1"}),
    )
    .unwrap();
    assert_eq!(
        shown["mission"]["nodes"][0]["landing"]["proof"]["commit"],
        json!(landed)
    );
    assert_eq!(mission_status(&runtime), MissionStatus::Running);
    let (closed, _) = command(
        &mut runtime,
        "sender",
        json!({"op": "close", "end": "merge_wait"}),
    )
    .unwrap();
    assert_eq!(closed["mission"]["status"], "done");
}

/// Review finding 7 on the live path, as verify-core ran it: a plan of 32
/// branches Hide cannot find and one in main is read when the plan is
/// admitted, through the read worker and this machine's node, and the pass
/// goes on at once past the first 32 read, so the 33rd is done with no
/// GitHub read, fetch or catalog change to start it.
#[test]
fn a_plan_of_more_outside_branches_than_one_read_takes_is_read_whole_when_admitted() {
    use std::sync::mpsc;
    use std::time::Instant;
    let folder = tempfile::tempdir().unwrap();
    let repo = hide_platform::fs::identity::canonical(folder.path()).unwrap();
    for args in [
        &["init", "-q", "-b", "trunk"][..],
        &["config", "user.name", "Fixture"],
        &["config", "user.email", "fixture@example.invalid"],
        &["config", "commit.gpgsign", "false"],
        &["commit", "-q", "--allow-empty", "-m", "seed"],
        // A branch whose own work is in main through a pull request.
        &["checkout", "-q", "-b", "landed"],
        &["commit", "-q", "--allow-empty", "-m", "landed"],
        &["checkout", "-q", "trunk"],
        &["merge", "-q", "--no-ff", "-m", "landed", "landed"],
    ] {
        git_in(&repo, args);
    }
    let listed = hide_host::worktrees::read(
        &repo,
        &Default::default(),
        None,
        None,
        &hide_host::worktrees::Measured::default(),
        hide_host::worktrees::Remeasure::Every,
    )
    .unwrap();
    let root = hide_platform::path::to_wire(&repo).unwrap();

    let fixture = conducting();
    let (changed, changes) = mpsc::channel();
    {
        let mut runtime = fixture.runtime.lock().unwrap();
        runtime.install_worker_context(
            Arc::downgrade(&fixture.runtime),
            ChangeNotifier::announcing(move || {
                let _ = changed.send(());
            }),
        );
        runtime.own_node = Arc::new(hide_node::Local::new(Some(repo.clone())));
        command(
            &mut runtime,
            "sender",
            json!({"op": "create", "title": "Many outside branches"}),
        )
        .unwrap();
        runtime.missions.book.missions[0].project = root.clone();
        // GitHub merged the landed branch's pull request: its own work is
        // in main however Hide first reads it.
        runtime.github = merged_into_trunk(&root, &git_in(&repo, &["rev-parse", "landed"]));
        runtime
            .worktree_catalog
            .projects
            .push(crate::model::ProjectWorktreesSnapshot {
                root_path: root.clone(),
                base_branch: listed.base_branch.clone(),
                ..Default::default()
            });
        let mut nodes: Vec<Value> = (0..32)
            .map(|index| {
                json!({"key": format!("e{index}"), "title": format!("outside {index}"),
                       "kind": "wait", "wait": {"branch": format!("absent-{index}")}})
            })
            .collect();
        nodes.push(json!({"key": "last", "title": "In main", "kind": "wait",
                          "wait": {"branch": "landed"}}));
        command(
            &mut runtime,
            "sender",
            json!({"op": "plan", "plan": {"nodes": nodes}}),
        )
        .unwrap();
    }
    // Each answer the worker brings back announces itself; the deadline is
    // only how long a broken read is waited for.
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        {
            let runtime = fixture.runtime.lock().unwrap();
            if node_view(&runtime, "last").status == NodeStatus::Done {
                for index in 0..32 {
                    let node = node_view(&runtime, &format!("e{index}"));
                    assert_eq!((node.status, node.unread), (NodeStatus::Working, true));
                }
                assert!(
                    runtime
                        .missions
                        .outside
                        .idle_for_test(crate::node::TEST_NODE, &root)
                );
                break;
            }
        }
        changes
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .expect("the outside reads answered before the deadline");
    }
}

/// This machine's node, holding every call while it is shut and telling
/// `entered` when the first one arrives.
struct Held {
    node: hide_node::Local,
    open: std::sync::Mutex<bool>,
    opened: std::sync::Condvar,
    entered: std::sync::Mutex<Option<std::sync::mpsc::Sender<()>>>,
}

impl Held {
    fn open(&self) {
        *self.open.lock().unwrap() = true;
        self.opened.notify_all();
    }
}

impl crate::node_access::NodeLink for Held {
    fn call(
        &self,
        call: hide_node_link::protocol::Call,
        timeout: Duration,
    ) -> Result<crate::node_access::LinkAnswer, crate::node_access::LinkError> {
        if let Some(entered) = self.entered.lock().unwrap().take() {
            let _ = entered.send(());
        }
        let mut open = self.open.lock().unwrap();
        while !*open {
            open = self.opened.wait(open).unwrap();
        }
        drop(open);
        crate::node_access::NodeLink::call(&self.node, call, timeout)
    }
}

/// Third re-review finding 2: a plan admitted while the project's read is
/// out is read once that read is answered, with no GitHub read, fetch or
/// worktree change after it; the first read's own unread answer starts no
/// read of its own.
#[test]
fn a_node_followed_while_a_read_is_out_is_read_once_that_read_answers() {
    use std::sync::mpsc;
    use std::time::Instant;
    let folder = tempfile::tempdir().unwrap();
    let repo = hide_platform::fs::identity::canonical(folder.path()).unwrap();
    for args in [
        &["init", "-q", "-b", "trunk"][..],
        &["config", "user.name", "Fixture"],
        &["config", "user.email", "fixture@example.invalid"],
        &["config", "commit.gpgsign", "false"],
        &["commit", "-q", "--allow-empty", "-m", "seed"],
        // A branch whose own work is in main through a pull request.
        &["checkout", "-q", "-b", "landed"],
        &["commit", "-q", "--allow-empty", "-m", "landed"],
        &["checkout", "-q", "trunk"],
        &["merge", "-q", "--no-ff", "-m", "landed", "landed"],
    ] {
        git_in(&repo, args);
    }
    let root = hide_platform::path::to_wire(&repo).unwrap();
    let (entered, first_call) = mpsc::channel();
    let held = Arc::new(Held {
        node: hide_node::Local::new(Some(repo.clone())),
        open: std::sync::Mutex::new(false),
        opened: std::sync::Condvar::new(),
        entered: std::sync::Mutex::new(Some(entered)),
    });

    let fixture = conducting();
    let (changed, changes) = mpsc::channel();
    let outside = |key: &str, branch: &str| json!({"key": key, "title": key, "kind": "wait", "wait": {"branch": branch}});
    {
        let mut runtime = fixture.runtime.lock().unwrap();
        runtime.install_worker_context(
            Arc::downgrade(&fixture.runtime),
            ChangeNotifier::announcing(move || {
                let _ = changed.send(());
            }),
        );
        runtime.own_node = held.clone();
        command(
            &mut runtime,
            "sender",
            json!({"op": "create", "title": "Followed while reading"}),
        )
        .unwrap();
        runtime.missions.book.missions[0].project = root.clone();
        // GitHub merged the landed branch's pull request: its own work is
        // in main however Hide first reads it.
        runtime.github = merged_into_trunk(&root, &git_in(&repo, &["rev-parse", "landed"]));
        runtime
            .worktree_catalog
            .projects
            .push(crate::model::ProjectWorktreesSnapshot {
                root_path: root.clone(),
                base_branch: Some("trunk".into()),
                ..Default::default()
            });
        command(
            &mut runtime,
            "sender",
            json!({"op": "plan", "plan": {"nodes": [outside("first", "absent")]}}),
        )
        .unwrap();
    }
    first_call
        .recv_timeout(Duration::from_secs(60))
        .expect("the plan's read reached the node");
    {
        let mut runtime = fixture.runtime.lock().unwrap();
        command(
            &mut runtime,
            "sender",
            json!({"op": "plan", "plan": {"nodes": [outside("first", "absent"), outside("last", "landed")]}}),
        )
        .unwrap();
        assert_eq!(node_view(&runtime, "last").status, NodeStatus::Planned);
    }
    held.open();

    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        {
            let runtime = fixture.runtime.lock().unwrap();
            if node_view(&runtime, "last").status == NodeStatus::Done {
                let first = node_view(&runtime, "first");
                assert_eq!((first.status, first.unread), (NodeStatus::Working, true));
                assert!(
                    runtime
                        .missions
                        .outside
                        .idle_for_test(crate::node::TEST_NODE, &root)
                );
                break;
            }
        }
        changes
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .expect("the node planned during the read was read before the deadline");
    }
}

/// The `sender` pane's row at rest, a Codex session `sender-session`.
fn conductor_row() -> crate::model::SidebarAgentSnapshot {
    let payload: SessionSnapshotPayload = serde_json::from_value(json!({"agents": [
        {"pane_id": "sender", "workspace_id": "w1", "tab_id": "w1:t1", "terminal_id": "t-sender",
         "revision": 1, "focused": false, "agent_status": "idle", "agent": "codex",
         "name": "sender", "cwd": PROJECT, "state_change_seq": 1},
    ]}))
    .unwrap();
    let mut row = crate::sidebar::project_agents(payload).agents.remove(0);
    row.session_id = Some("sender-session".into());
    row
}

fn conductor_shown(runtime: &mut Runtime) -> crate::model::SidebarAgentSnapshot {
    runtime.snapshot_delta_payload(0);
    runtime.snapshot.navigator.agents[0].clone()
}

/// The mission ids this device's Needs You counts as their own row, and
/// what the mission `mission-1` asks, by kind, the first asked first.
fn mission_turn(
    runtime: &mut Runtime,
) -> (
    Vec<String>,
    Vec<crate::runtime::mission_asks::MissionAskKind>,
) {
    runtime.snapshot_delta_payload(0);
    let device = runtime
        .snapshot
        .navigator
        .devices
        .iter()
        .find(|device| device.id == crate::node::TEST_NODE)
        .map(|device| device.agent_scope.mission_asks.clone())
        .unwrap_or_default();
    let kinds = runtime
        .snapshot
        .missions
        .items
        .iter()
        .find(|mission| mission.id == "mission-1")
        .map(|mission| mission.asks.iter().map(|ask| ask.kind).collect())
        .unwrap_or_default();
    (device, kinds)
}

/// Mission-126 A1: a node worker raised past its Conductor, for a block or
/// a person's turn it declared, is its mission's ask: it gathers on the
/// mission's one row with the mission's other asks, the first asked leading,
/// and the Conductor's row carries none of it.
#[test]
fn a_workers_block_and_person_turn_gather_on_its_missions_row_first_asked_first() {
    use crate::agent_state::escalation::{Cause, Escalation};
    use crate::runtime::mission_asks::MissionAskKind;
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    running(&mut runtime);
    with_worker_and_reviewer(&mut runtime);
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "fix", "patch": {"status": "working", "agent_id": "agent-2"}}),
    )
    .unwrap();
    assert_eq!(
        runtime.mission_worker_panes(runtime.delivery_ledger.as_ref().ok().map(AsRef::as_ref)),
        ["recipient".to_owned()].into()
    );
    let worker = |cause: Cause, since: u64| {
        let mut row = conductor_row();
        row.pane_id = "recipient".into();
        row.delegated = true;
        row.lineage_parent_pane_id = Some("sender".into());
        row.escalation = Some(Escalation {
            cause,
            letter_id: None,
            since_unix_ms: Some(since),
        });
        if cause == Cause::HumanTurn {
            row.declared_human_turn = Some(crate::model::DeclaredHumanTurn {
                id: "human-1".into(),
                kind: crate::coordination::human_turn::HumanKind::Auth,
                place: "GitHub".into(),
                device: None,
                since_unix_ms: since,
            });
        }
        row
    };
    let now = crate::runtime::unix_milliseconds();
    runtime.snapshot.navigator.agents = vec![conductor_row(), worker(Cause::ChildBlocked, now - 5)];
    assert_eq!(
        mission_turn(&mut runtime),
        (
            vec!["mission-1".to_owned()],
            vec![MissionAskKind::WorkerBlocked]
        )
    );
    let ask = runtime.snapshot.missions.items[0].asks[0].clone();
    assert_eq!(
        (ask.node.as_deref(), ask.cause, ask.since_unix_ms),
        (Some("fix"), Some(Cause::ChildBlocked), now - 5)
    );

    // A raise later than the block counts behind it; the Conductor's row
    // carries neither.
    raise_on(&mut runtime, "cause", now);
    assert_eq!(
        mission_turn(&mut runtime),
        (
            vec!["mission-1".to_owned()],
            vec![MissionAskKind::WorkerBlocked, MissionAskKind::Attention]
        )
    );
    let conductor = conductor_shown(&mut runtime);
    assert_eq!((conductor.ask_subject, conductor.raised.len()), (None, 0));

    // A person's turn the worker declared before the raise leads it.
    runtime.snapshot.navigator.agents = vec![conductor_row(), worker(Cause::HumanTurn, now - 10)];
    assert_eq!(
        mission_turn(&mut runtime).1,
        [MissionAskKind::HumanTurn, MissionAskKind::Attention]
    );
    let human = runtime.snapshot.missions.items[0].asks[0]
        .human
        .clone()
        .unwrap();
    assert_eq!(human.place, "GitHub");

    // A worker no longer at work on its node asks through the mission no
    // more, and is no longer held out of the lift (one rule,
    // `NodeStatus::asks_for_its_worker`).
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "fix", "patch": {"status": "dropped"}}),
    )
    .unwrap();
    assert_eq!(mission_turn(&mut runtime).1, [MissionAskKind::Attention]);
    assert!(
        runtime
            .mission_worker_panes(runtime.delivery_ledger.as_ref().ok().map(AsRef::as_ref))
            .is_empty()
    );
}

/// Mission-126 A1: a running mission no Conductor holds asks the operator to
/// take it over on its one row until a Conductor is back.
#[test]
fn a_running_mission_with_no_conductor_asks_to_be_taken_over_until_one_is_back() {
    use crate::runtime::mission_asks::MissionAskKind;
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    running(&mut runtime);
    assert_eq!(mission_turn(&mut runtime), (vec![], vec![]));
    let present = runtime.delivery_observations.remove("sender").unwrap();
    assert_eq!(
        mission_turn(&mut runtime),
        (vec!["mission-1".to_owned()], vec![MissionAskKind::Takeover])
    );
    runtime
        .delivery_observations
        .insert("sender".into(), present);
    assert_eq!(mission_turn(&mut runtime), (vec![], vec![]));
}

/// Mission-126 A1, review R3: with its Conductor gone, a working worker
/// stands as its own root; its declared person's turn and its block past
/// the grace still stand on its mission's one row, read by the projection
/// from the row itself, and its own row leaves Needs You, so the device
/// counts the mission once and the worker not at all.
#[test]
fn an_orphaned_workers_own_step_and_block_stay_on_its_missions_row_and_count_once() {
    use crate::runtime::mission_asks::MissionAskKind;
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    running(&mut runtime);
    with_worker_and_reviewer(&mut runtime);
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "fix", "patch": {"status": "working", "agent_id": "agent-2"}}),
    )
    .unwrap();
    // The Conductor's pane is gone: no row, no presence.
    runtime.delivery_observations.remove("sender").unwrap();
    let now = crate::runtime::unix_milliseconds();
    let mut worker = conductor_row();
    worker.pane_id = "recipient".into();
    worker.session_id = Some("recipient-session".into());
    worker.lineage_session = Some("recipient-session".into());
    worker.declared_human_turn = Some(crate::model::DeclaredHumanTurn {
        id: "human-1".into(),
        kind: crate::coordination::human_turn::HumanKind::Auth,
        place: "GitHub".into(),
        device: None,
        since_unix_ms: now - 5,
    });
    runtime.snapshot.navigator.agents = vec![worker.clone()];
    runtime.sync_session_state();
    let worker_shown = |runtime: &mut Runtime| {
        runtime.snapshot_delta_payload(0);
        runtime.snapshot.navigator.agents[0].clone()
    };
    let (asks, kinds) = mission_turn(&mut runtime);
    assert_eq!(asks, ["mission-1"]);
    assert!(kinds.contains(&MissionAskKind::Takeover), "{kinds:?}");
    assert!(kinds.contains(&MissionAskKind::HumanTurn), "{kinds:?}");
    let shown = worker_shown(&mut runtime);
    assert_eq!(
        (shown.delegated, shown.mission_carried, shown.group.as_str()),
        (false, true, "seen")
    );
    assert_eq!(device_needs_you(&runtime), 1);

    // Its block, once the grace a parent would have had is over.
    worker.declared_human_turn = None;
    worker.blocked = true;
    runtime.snapshot.navigator.agents = vec![worker];
    runtime.sync_session_state();
    // During the grace the block is no one's yet: the row stays out of
    // Needs You, and the mission asks to be taken over alone.
    let blocked = worker_shown(&mut runtime);
    assert_eq!(
        (blocked.mission_carried, blocked.group == "needs_you"),
        (true, false)
    );
    let (asks, kinds) = mission_turn(&mut runtime);
    assert_eq!(
        (asks, kinds),
        (vec!["mission-1".to_owned()], vec![MissionAskKind::Takeover])
    );
    assert_eq!(device_needs_you(&runtime), 1);
    // The grace a parent would have had ends on the session window's clock.
    let after = blocked.blocked_since_unix_ms.unwrap() + escalation_grace();
    assert!(runtime.tick_session_window(after));
    let (asks, kinds) = mission_turn(&mut runtime);
    assert_eq!(asks, ["mission-1"]);
    assert!(kinds.contains(&MissionAskKind::WorkerBlocked), "{kinds:?}");
    let shown = worker_shown(&mut runtime);
    assert_eq!(
        (shown.mission_carried, shown.group == "needs_you"),
        (true, false)
    );
    // One demand, one row: the device's Needs You counts the mission alone.
    assert_eq!(device_needs_you(&runtime), 1);
}

/// This device's Needs You number, the mission rows counted in.
fn device_needs_you(runtime: &Runtime) -> usize {
    runtime
        .snapshot
        .navigator
        .devices
        .iter()
        .find(|device| device.id == crate::node::TEST_NODE)
        .unwrap()
        .agent_scope
        .groups
        .needs_you
}

fn escalation_grace() -> u64 {
    crate::agent_state::escalation::CHILD_BLOCKED_GRACE_MS
}

/// Mission-126 A1 and C1: a mission's open decision stands on the mission's
/// own 내 차례 row at once, whether its Conductor works or rests, and never
/// on the Conductor's row; a new decision replaces it, and it leaves the row
/// when the operator answers it (the answer on its way), when the Conductor
/// clears it and when the mission closes.
#[test]
fn a_missions_open_decision_stands_on_its_own_row_while_its_conductor_works_or_rests() {
    use crate::runtime::mission_asks::MissionAskKind;
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    runtime.snapshot.navigator.agents = vec![conductor_row()];
    running(&mut runtime);
    let resting = conductor_shown(&mut runtime);
    assert_ne!(resting.group, "needs_you");
    assert_eq!(mission_turn(&mut runtime), (vec![], vec![]));
    let mission = || vec!["mission-1".to_owned()];

    // Asked while the Conductor works, it is on the mission's row at once.
    let mut working = conductor_row();
    working.set_activity("working");
    runtime.snapshot.navigator.agents = vec![working];
    command(
        &mut runtime,
        "sender",
        json!({"op": "decide", "line": "Skip the check line?"}),
    )
    .unwrap();
    assert_eq!(
        mission_turn(&mut runtime),
        (mission(), vec![MissionAskKind::Decision])
    );
    let conductor = conductor_shown(&mut runtime);
    assert_eq!(conductor.ask_subject, None);
    assert_ne!(conductor.group, "needs_you");

    // The Conductor rests: still the mission's, never its row's too.
    runtime.snapshot.navigator.agents = vec![conductor_row()];
    let conductor = conductor_shown(&mut runtime);
    assert_eq!(
        (conductor.ask_subject, conductor.group),
        (None, resting.group.clone())
    );
    assert_eq!(
        mission_turn(&mut runtime),
        (mission(), vec![MissionAskKind::Decision])
    );

    // A new decision replaces it: one ask, asked when the new one was.
    command(
        &mut runtime,
        "sender",
        json!({"op": "decide", "line": "Which base?"}),
    )
    .unwrap();
    assert_eq!(
        mission_turn(&mut runtime),
        (mission(), vec![MissionAskKind::Decision])
    );
    let asked = runtime.missions.book.missions[0]
        .question
        .as_ref()
        .unwrap()
        .asked_at_unix_ms;
    assert_eq!(
        runtime.snapshot.missions.items[0].asks[0].since_unix_ms,
        asked
    );

    // Answered from the map, it leaves the row at once, while the answer
    // is still on its way to the Conductor.
    let key = runtime.missions.book.missions[0]
        .question
        .as_ref()
        .unwrap()
        .key;
    assert!(
        runtime
            .answer_mission("mission-1", key, None, Some("main".into()), false)
            .unwrap()
    );
    assert_eq!(mission_turn(&mut runtime), (vec![], vec![]));

    // Asked again, then cleared by the Conductor, it leaves at once.
    command(
        &mut runtime,
        "sender",
        json!({"op": "decide", "line": "Rebase on main first?"}),
    )
    .unwrap();
    assert_eq!(
        mission_turn(&mut runtime),
        (mission(), vec![MissionAskKind::Decision])
    );
    command(
        &mut runtime,
        "sender",
        json!({"op": "decide", "line": null}),
    )
    .unwrap();
    assert_eq!(mission_turn(&mut runtime), (vec![], vec![]));

    // A closed mission asks nothing.
    command(
        &mut runtime,
        "sender",
        json!({"op": "decide", "line": "Ship it?"}),
    )
    .unwrap();
    without_gate(&mut runtime);
    command(
        &mut runtime,
        "sender",
        json!({"op": "close", "end": "cancelled"}),
    )
    .unwrap();
    assert_eq!(mission_turn(&mut runtime), (vec![], vec![]));
    assert_eq!(conductor_shown(&mut runtime).ask_subject, None);
}

/// One landing case: what the record holds, and what the core answers.
struct LandingCase {
    name: &'static str,
    status: MissionStatus,
    /// Sets the nodes `pr` (a pull request), `direct` (a branch), `first`
    /// (a pull request the merge order puts first) and `research` as the
    /// case needs, after each was made done.
    set: fn(&mut crate::missions::Mission),
    /// The branch read answered unread for `direct` (`확인 못 함`).
    direct_unread: bool,
    /// (node, landing as the view publishes it), for every node.
    landing: [(&'static str, Value); 4],
    order: &'static [&'static str],
    /// The stacked pull requests still waiting (`pr` is based on `first`'s).
    stack: u32,
    /// Whether a mission waiting on its merges closed itself as done.
    closes: bool,
    /// A mission from before criteria, which no gate holds (D-19).
    exempt: bool,
    /// What the Conductor's `close --as merge_wait` of the case, run while
    /// the mission runs, leaves.
    explicit: Option<MissionStatus>,
}

const SHA: &str = "4f1c9a27be03aa00bb11cc22dd33ee44ff556677";

/// What GitHub last answered of `node`'s current pull request.
fn see(node: &mut NodeState, merged: bool, closed: bool) {
    let number = node.current_pr().expect("the node holds a pull request");
    node.pr_seen.retain(|seen| seen.number != number);
    node.pr_seen.push(crate::missions::PrSeen {
        number,
        head: Some("head".into()),
        merged,
        closed,
        changes_requested: false,
        ci_told: Vec::new(),
        ready_owed: None,
        idle_told: false,
    });
}

fn node_mut<'a>(mission: &'a mut crate::missions::Mission, key: &str) -> &'a mut NodeState {
    mission
        .nodes
        .iter_mut()
        .find(|node| node.key == key)
        .unwrap()
}

/// `direct`'s branch read in main at `SHA`.
fn direct_in_main(mission: &mut crate::missions::Mission) {
    node_mut(mission, "direct").in_main = Some(crate::missions::Landed {
        branch: "feat/direct".into(),
        commit: SHA.into(),
    });
}

/// Both pull requests merged and the branch in main: nothing waits.
fn all_landed(mission: &mut crate::missions::Mission) {
    see(node_mut(mission, "pr"), true, false);
    see(node_mut(mission, "first"), true, false);
    direct_in_main(mission);
}

/// A fresh runtime holding `case`'s mission at `status`: four done nodes,
/// every line met, `pr` stacked on `first`, then the case's own changes.
fn landing_case(case: &LandingCase, status: MissionStatus) -> Fixture {
    let fixture = conducting();
    {
        let mut runtime = fixture.runtime.lock().unwrap();
        command(
            &mut runtime,
            "sender",
            json!({"op": "create", "title": "Landing"}),
        )
        .unwrap();
        command(
            &mut runtime,
            "sender",
            json!({"op": "plan", "plan": {"nodes": [
                {"key": "research", "title": "Research", "kind": "research", "criteria": ["it works"]},
                {"key": "pr", "title": "PR", "kind": "change", "delivery": "pr", "criteria": ["it works"], "depends_on": ["research"]},
                {"key": "direct", "title": "Direct", "kind": "change", "delivery": "direct", "criteria": ["it works"], "depends_on": ["research"]},
                {"key": "first", "title": "First", "kind": "change", "delivery": "pr", "criteria": ["it works"]},
            ], "merge_order": ["first"]}}),
        )
        .unwrap();
        command(&mut runtime, "sender", json!({"op": "start"})).unwrap();
        let mission = runtime.missions.book.get_mut("mission-1").unwrap();
        // Every line met, so only the landing, a node's state and whether
        // the mission is gated decide the close.
        for (node, plan) in mission
            .nodes
            .iter_mut()
            .zip(mission.blueprint.nodes.iter_mut())
        {
            // The plan holds no lines of its own then, as a plan that
            // named none would.
            plan.criteria.clear();
            plan.checks.clear();
            plan.gate = None;
            node.criteria = if plan.delivery == Some(crate::missions::Delivery::Pr) {
                vec![
                    serde_json::from_value(json!({"key": "ci", "kind": "ci", "state": "pass"}))
                        .unwrap(),
                ]
            } else {
                Vec::new()
            };
            node.status = NodeStatus::Done;
            node.finished_at_unix_ms = Some(1);
        }
        node_mut(mission, "pr").prs = vec![11];
        node_mut(mission, "pr").base_pr = Some(10);
        node_mut(mission, "first").prs = vec![10];
        node_mut(mission, "direct").branch = Some("feat/direct".into());
        mission.exempt = case.exempt;
        mission.status = status;
        (case.set)(mission);
    }
    fixture
}

/// mission-23 c2: one matrix of the cases a mission's landing is decided
/// in, asserting both the close Hide makes itself and what the view
/// publishes for the map: each node's landing, and the order of what is
/// left (`mission_landing`).
#[test]
fn a_missions_landing_decides_its_close_and_its_published_actions_from_one_rule() {
    let landed_merged = json!({"state": "landed", "proof": {"by": "merged"}});
    let landed_main = json!({"state": "landed", "proof": {"by": "in_main", "commit": SHA}});
    let left_merge = json!({"state": "left", "action": "merge"});
    let left_join = json!({"state": "left", "action": "join"});
    let unread_merge = json!({"state": "unread", "action": "merge"});
    let unread_join = json!({"state": "unread", "action": "join"});
    let none = Value::Null;
    let cases = vec![
        LandingCase {
            name: "merge_wait, everything in main",
            status: MissionStatus::MergeWait,
            set: all_landed,
            direct_unread: false,
            landing: [
                ("pr", landed_merged.clone()),
                ("direct", landed_main.clone()),
                ("first", landed_merged.clone()),
                ("research", none.clone()),
            ],
            order: &[],
            stack: 0,
            closes: true,
            exempt: false,
            explicit: None,
        },
        LandingCase {
            name: "merge_wait, pull requests open and the branch not in main, by merge order",
            status: MissionStatus::MergeWait,
            set: |mission| {
                see(node_mut(mission, "pr"), false, false);
                see(node_mut(mission, "first"), false, false);
            },
            direct_unread: false,
            landing: [
                ("pr", left_merge.clone()),
                ("direct", left_join.clone()),
                ("first", left_merge.clone()),
                ("research", none.clone()),
            ],
            order: &["first", "pr", "direct"],
            stack: 1,
            closes: false,
            exempt: false,
            explicit: None,
        },
        LandingCase {
            name: "merge_wait, a pull request closed unmerged waits on nothing",
            status: MissionStatus::MergeWait,
            set: |mission| {
                all_landed(mission);
                see(node_mut(mission, "pr"), false, true);
            },
            direct_unread: false,
            landing: [
                ("pr", none.clone()),
                ("direct", landed_main.clone()),
                ("first", landed_merged.clone()),
                ("research", none.clone()),
            ],
            order: &[],
            stack: 0,
            closes: true,
            exempt: false,
            explicit: None,
        },
        LandingCase {
            name: "merge_wait, a pull request GitHub never answered for waits unread",
            status: MissionStatus::MergeWait,
            set: |mission| {
                all_landed(mission);
                node_mut(mission, "pr").pr_seen.clear();
            },
            direct_unread: false,
            landing: [
                ("pr", unread_merge.clone()),
                ("direct", landed_main.clone()),
                ("first", landed_merged.clone()),
                ("research", none.clone()),
            ],
            order: &[],
            stack: 1,
            closes: false,
            exempt: false,
            explicit: None,
        },
        LandingCase {
            name: "merge_wait, a branch read could not answer",
            status: MissionStatus::MergeWait,
            set: |mission| {
                all_landed(mission);
                node_mut(mission, "direct").in_main = None;
            },
            direct_unread: true,
            landing: [
                ("pr", landed_merged.clone()),
                ("direct", unread_join.clone()),
                ("first", landed_merged.clone()),
                ("research", none.clone()),
            ],
            order: &[],
            stack: 0,
            closes: false,
            exempt: false,
            explicit: None,
        },
        LandingCase {
            name: "merge_wait, a stale proof read for the branch the node named before",
            status: MissionStatus::MergeWait,
            set: |mission| {
                all_landed(mission);
                node_mut(mission, "direct").in_main = Some(crate::missions::Landed {
                    branch: "feat/old".into(),
                    commit: SHA.into(),
                });
            },
            direct_unread: false,
            landing: [
                ("pr", landed_merged.clone()),
                ("direct", left_join.clone()),
                ("first", landed_merged.clone()),
                ("research", none.clone()),
            ],
            order: &["direct"],
            stack: 0,
            closes: false,
            exempt: false,
            explicit: None,
        },
        LandingCase {
            name: "merge_wait, a commit the Conductor recorded is no proof",
            status: MissionStatus::MergeWait,
            set: |mission| {
                all_landed(mission);
                let direct = node_mut(mission, "direct");
                direct.in_main = None;
                direct.commit = Some(SHA.into());
            },
            direct_unread: false,
            landing: [
                ("pr", landed_merged.clone()),
                ("direct", left_join.clone()),
                ("first", landed_merged.clone()),
                ("research", none.clone()),
            ],
            order: &["direct"],
            stack: 0,
            closes: false,
            exempt: false,
            explicit: None,
        },
        LandingCase {
            name: "merge_wait, a direct change that names no branch waits unread",
            status: MissionStatus::MergeWait,
            set: |mission| {
                all_landed(mission);
                let direct = node_mut(mission, "direct");
                direct.in_main = None;
                direct.branch = None;
            },
            direct_unread: false,
            landing: [
                ("pr", landed_merged.clone()),
                ("direct", unread_join.clone()),
                ("first", landed_merged.clone()),
                ("research", none.clone()),
            ],
            order: &[],
            stack: 0,
            closes: false,
            exempt: false,
            explicit: None,
        },
        LandingCase {
            name: "merge_wait, a node back at work keeps it waiting and has no landing",
            status: MissionStatus::MergeWait,
            set: |mission| {
                all_landed(mission);
                node_mut(mission, "direct").status = NodeStatus::Working;
            },
            direct_unread: false,
            landing: [
                ("pr", landed_merged.clone()),
                ("direct", none.clone()),
                ("first", landed_merged.clone()),
                ("research", none.clone()),
            ],
            order: &[],
            stack: 0,
            closes: false,
            exempt: false,
            explicit: None,
        },
        LandingCase {
            name: "merge_wait, a dropped node's open pull request waits on nothing",
            status: MissionStatus::MergeWait,
            set: |mission| {
                all_landed(mission);
                let pr = node_mut(mission, "pr");
                pr.status = NodeStatus::Dropped;
                see(pr, false, false);
            },
            direct_unread: false,
            landing: [
                ("pr", none.clone()),
                ("direct", landed_main.clone()),
                ("first", landed_merged.clone()),
                ("research", none.clone()),
            ],
            order: &[],
            stack: 0,
            closes: true,
            exempt: false,
            explicit: None,
        },
        LandingCase {
            name: "running, what is left shows while the mission runs and nothing closes",
            status: MissionStatus::Running,
            set: |mission| {
                all_landed(mission);
                see(node_mut(mission, "pr"), false, false);
                node_mut(mission, "direct").in_main = None;
            },
            direct_unread: false,
            landing: [
                ("pr", left_merge.clone()),
                ("direct", left_join.clone()),
                ("first", landed_merged.clone()),
                ("research", none.clone()),
            ],
            order: &["pr", "direct"],
            stack: 1,
            closes: false,
            exempt: false,
            explicit: None,
        },
        LandingCase {
            name: "cancelled, nothing is left and what landed stays proven",
            status: MissionStatus::Cancelled,
            set: |mission| {
                see(node_mut(mission, "pr"), false, false);
                see(node_mut(mission, "first"), true, false);
            },
            direct_unread: false,
            landing: [
                ("pr", none.clone()),
                ("direct", none.clone()),
                ("first", landed_merged.clone()),
                ("research", none.clone()),
            ],
            order: &[],
            stack: 1,
            closes: false,
            exempt: false,
            explicit: None,
        },
        LandingCase {
            name: "done, an open pull request is still left and a branch no longer read",
            status: MissionStatus::Done,
            set: |mission| see(node_mut(mission, "pr"), false, false),
            direct_unread: false,
            landing: [
                ("pr", left_merge.clone()),
                ("direct", none.clone()),
                ("first", unread_merge.clone()),
                ("research", none.clone()),
            ],
            order: &["pr"],
            stack: 1,
            closes: false,
            exempt: false,
            explicit: None,
        },
        LandingCase {
            name: "exempt merge_wait, an open pull request at work keeps it waiting (#1939 review 1)",
            status: MissionStatus::MergeWait,
            set: |mission| {
                all_landed(mission);
                let pr = node_mut(mission, "pr");
                pr.status = NodeStatus::Working;
                see(pr, false, false);
            },
            direct_unread: false,
            landing: [
                ("pr", none.clone()),
                ("direct", landed_main.clone()),
                ("first", landed_merged.clone()),
                ("research", none.clone()),
            ],
            order: &[],
            stack: 1,
            closes: false,
            exempt: true,
            explicit: Some(MissionStatus::MergeWait),
        },
        LandingCase {
            name: "exempt merge_wait, an unread pull request at work keeps it waiting",
            status: MissionStatus::MergeWait,
            set: |mission| {
                all_landed(mission);
                let pr = node_mut(mission, "pr");
                pr.status = NodeStatus::Working;
                pr.pr_seen.clear();
            },
            direct_unread: false,
            landing: [
                ("pr", none.clone()),
                ("direct", landed_main.clone()),
                ("first", landed_merged.clone()),
                ("research", none.clone()),
            ],
            order: &[],
            stack: 1,
            closes: false,
            exempt: true,
            explicit: Some(MissionStatus::MergeWait),
        },
        LandingCase {
            name: "exempt merge_wait, a direct change at work whose branch is not in main keeps it waiting",
            status: MissionStatus::MergeWait,
            set: |mission| {
                all_landed(mission);
                let direct = node_mut(mission, "direct");
                direct.status = NodeStatus::Working;
                direct.in_main = None;
            },
            direct_unread: false,
            landing: [
                ("pr", landed_merged.clone()),
                ("direct", none.clone()),
                ("first", landed_merged.clone()),
                ("research", none.clone()),
            ],
            order: &[],
            stack: 0,
            closes: false,
            exempt: true,
            explicit: Some(MissionStatus::MergeWait),
        },
        LandingCase {
            name: "exempt merge_wait, a pull request at work already merged waits on nothing",
            status: MissionStatus::MergeWait,
            set: |mission| {
                all_landed(mission);
                node_mut(mission, "pr").status = NodeStatus::Working;
            },
            direct_unread: false,
            landing: [
                ("pr", none.clone()),
                ("direct", landed_main.clone()),
                ("first", landed_merged.clone()),
                ("research", none.clone()),
            ],
            order: &[],
            stack: 0,
            closes: true,
            exempt: true,
            explicit: Some(MissionStatus::Done),
        },
    ];

    for case in cases {
        let fixture = landing_case(&case, case.status);
        let mut runtime = fixture.runtime.lock().unwrap();
        if case.direct_unread {
            land(
                &mut runtime,
                "direct",
                crate::runtime::mission_outside::Found::Unread("not in this repository".into()),
            );
        }
        let closed = runtime.close_if_landed("mission-1", 2);
        assert_eq!(closed, case.closes, "{}: close", case.name);
        if case.closes {
            assert_eq!(
                mission_status(&runtime),
                MissionStatus::Done,
                "{}",
                case.name
            );
        }
        let view = serde_json::to_value(runtime.mission_view_of("mission-1").unwrap()).unwrap();
        for (key, expected) in &case.landing {
            let node = view["nodes"]
                .as_array()
                .unwrap()
                .iter()
                .find(|node| node["key"] == *key)
                .unwrap();
            assert_eq!(&node["landing"], expected, "{}: {key}", case.name);
        }
        assert_eq!(
            view["landing_order"],
            json!(case.order),
            "{}: order",
            case.name
        );
        // No list was ever read here, so a pull request's state is only
        // what GitHub last answered (`pr_seen`): a merge it remembers counts
        // as merged though no list holds it (#1939 review 2).
        assert_eq!(
            view["stack_waiting"],
            json!(case.stack),
            "{}: stack",
            case.name
        );
        drop(runtime);
        if let Some(expected) = case.explicit {
            let fixture = landing_case(&case, MissionStatus::Running);
            let mut runtime = fixture.runtime.lock().unwrap();
            command(
                &mut runtime,
                "sender",
                json!({"op": "close", "end": "merge_wait"}),
            )
            .unwrap();
            assert_eq!(
                mission_status(&runtime),
                expected,
                "{}: explicit close",
                case.name
            );
        }
    }
}

/// PRD mission-node-simple B6, B18: a pull request merged with every line
/// met finishes its node with Hide's mark, and the last node finished
/// closes the mission with the Conductor told.
#[test]
fn hide_finishes_a_merged_node_and_closes_the_mission_after_its_last_node() {
    use crate::missions::{HideAction, WakeEvent};
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    running_criteria_mission(&mut runtime);
    met_fix(&mut runtime);
    // Its approval still asked for, so the scope `pr` node waits.
    let open = github(
        vec![pull(
            7,
            HEAD,
            PullRequestBadge::Open,
            Some(ReviewDecision::ReviewRequired),
        )],
        false,
    );
    runtime.github = open.clone();
    runtime.note_mission_pulls(crate::node::TEST_NODE, &open);
    let now = crate::runtime::unix_milliseconds();
    runtime.drive_mission_health(now);
    assert_eq!(node_view(&runtime, "fix").status, NodeStatus::Working);

    let merged = github(vec![pull(7, HEAD, PullRequestBadge::Merged, None)], false);
    runtime.github = merged.clone();
    runtime.note_mission_pulls(crate::node::TEST_NODE, &merged);
    runtime.drive_mission_health(now);
    let fix = node_view(&runtime, "fix");
    assert_eq!(fix.status, NodeStatus::Done);
    assert_eq!(fix.hide.map(|mark| mark.action), Some(HideAction::Done));
    assert_eq!(
        mission_status(&runtime),
        MissionStatus::Running,
        "docs is open"
    );

    // GitHub's answer goes stale before the last node finishes: the close
    // waits, raising nothing and refusing nothing, until a read comes back.
    let stale = github(vec![pull(7, HEAD, PullRequestBadge::Merged, None)], true);
    runtime.github = stale.clone();
    runtime.note_mission_pulls(crate::node::TEST_NODE, &stale);
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "docs", "patch": {"status": "dropped"}}),
    )
    .unwrap();
    runtime.drive_mission_health(now);
    runtime.drive_mission_health(now);
    assert_eq!(mission_status(&runtime), MissionStatus::Running);
    let mission = runtime.missions.book.get("mission-1").unwrap();
    assert!(
        mission.nodes().all(|node| node.attention.is_none()),
        "{:?}",
        mission
            .nodes()
            .map(|node| &node.state.attention)
            .collect::<Vec<_>>()
    );
    runtime.github = merged.clone();
    runtime.note_mission_pulls(crate::node::TEST_NODE, &merged);
    runtime.drive_mission_health(now);
    assert_ne!(mission_status(&runtime), MissionStatus::Running);
    let mission = runtime.missions.book.get("mission-1").unwrap();
    assert!(
        mission
            .wakes
            .iter()
            .any(|wake| wake.event == WakeEvent::Closed),
        "{:?}",
        mission.wakes
    );
}

/// A merge of main moves the head after the check passed (mission-49: seven
/// nodes raised to the operator for it). Once the pull request lands with
/// its CI passed on the merged head the earlier check stands and Hide
/// finishes the node; landed on a head whose CI failed, the check is open
/// and the node is raised as before.
#[test]
fn a_check_passed_before_the_head_moved_stands_once_the_pull_request_lands_with_its_ci() {
    use crate::mission_criteria::CriterionState;
    let merged_at = |runtime: &mut Runtime, badge, checks| {
        let mut moved = pull(7, OTHER_HEAD, badge, None);
        moved.checks = checks;
        let read = github(vec![moved], false);
        runtime.github = read.clone();
        runtime.note_mission_pulls(crate::node::TEST_NODE, &read);
        runtime.drive_mission_health(crate::runtime::unix_milliseconds());
    };

    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    running_criteria_mission(&mut runtime);
    met_fix(&mut runtime);
    // The worker merges main: its folder and the pull request move on, and
    // while the pull request is open the check asks for another run.
    checkout_at(&mut runtime, OTHER_HEAD);
    merged_at(
        &mut runtime,
        PullRequestBadge::Open,
        PullRequestChecks::Passing,
    );
    assert_eq!(line_state(&runtime, "check"), CriterionState::Open);
    assert_eq!(line_state(&runtime, "ci"), CriterionState::Pass);
    merged_at(
        &mut runtime,
        PullRequestBadge::Merged,
        PullRequestChecks::Passing,
    );
    let fix = node_view(&runtime, "fix");
    assert_eq!(line_state(&runtime, "check"), CriterionState::Pass);
    assert_eq!((fix.status, fix.attention), (NodeStatus::Done, None));
    drop(runtime);

    // The same merge with the moved head's CI failed.
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    running_criteria_mission(&mut runtime);
    met_fix(&mut runtime);
    checkout_at(&mut runtime, OTHER_HEAD);
    merged_at(
        &mut runtime,
        PullRequestBadge::Merged,
        PullRequestChecks::Failed,
    );
    let fix = node_view(&runtime, "fix");
    assert_eq!(line_state(&runtime, "check"), CriterionState::Open);
    assert_eq!(fix.status, NodeStatus::Working);
    assert!(fix.attention.is_some());
}

/// The head of the work the worker went on to after its last pull request.
const NEXT_HEAD: &str = "9f8e7d6c5b4a39281706f5e4d3c2b1a098765432";

/// The code host's answer, read into the missions and judged.
fn read_pulls(runtime: &mut Runtime, pulls: Vec<PullRequestSnapshot>) {
    let read = github(pulls, false);
    runtime.github = read.clone();
    runtime.note_mission_pulls(crate::node::TEST_NODE, &read);
    runtime.drive_mission_health(crate::runtime::unix_milliseconds());
}

/// `running_criteria_mission` as #4467 found it: the node holds three merged
/// pull requests with its check, CI and review met at the last one's head,
/// its own line is still open, and every other node is dropped.
fn three_merged(runtime: &mut Runtime) {
    running_criteria_mission(runtime);
    command(
        runtime,
        "sender",
        json!({"op": "node", "node": "docs", "patch": {"status": "dropped"}}),
    )
    .unwrap();
    for number in [5, 6] {
        command(
            runtime,
            "sender",
            json!({"op": "node", "node": "fix", "patch": {"status": "working", "agent_id": "agent-2", "pr": number}}),
        )
        .unwrap();
    }
    met_fix(runtime);
    command(
        runtime,
        "recipient",
        json!({"op": "record", "node": "fix", "line": "c1", "pass": false, "evidence": "one part is left"}),
    )
    .unwrap();
    read_pulls(runtime, merged_three());
    assert_eq!(node_view(runtime, "fix").status, NodeStatus::Working);
    // The Conductor was told of the line open at the merge, and read it.
    assert_eq!(raised_letters(runtime).len(), 1);
    let mission = runtime.missions.book.get_mut("mission-1").unwrap();
    mission.wakes.clear();
}

/// The letters waiting for the Conductor about the mission's raises.
fn raised_letters(runtime: &Runtime) -> Vec<String> {
    let mission = runtime.missions.book.get("mission-1").unwrap();
    mission
        .wakes
        .iter()
        .filter(|wake| wake.event == WakeEvent::Attention)
        .map(|wake| crate::runtime::missions::wake_body(mission, wake))
        .collect()
}

fn merged_three() -> Vec<PullRequestSnapshot> {
    vec![
        pull(5, &"5".repeat(40), PullRequestBadge::Merged, None),
        pull(6, &"6".repeat(40), PullRequestBadge::Merged, None),
        pull(7, HEAD, PullRequestBadge::Merged, None),
    ]
}

/// The worker's folder on `NEXT_HEAD`, held only by the branch of the pull
/// request to come.
fn on_next_work(runtime: &mut Runtime) {
    checkout_at(runtime, NEXT_HEAD);
    runtime.use_own_node(Arc::new(WorkFolder::on(NEXT_HEAD, &[(NEXT_HEAD, &[])])));
}

/// with-hide/hide#4467: the worker went on to its next pull request, which
/// the node does not hold yet, and recorded the node's last line there. The
/// three merged pull requests do not finish the node on it: the worker is
/// told, the Conductor reads why, and once the node holds that pull request
/// its merge finishes the node with nothing recorded again.
#[test]
fn a_line_recorded_on_work_no_pull_request_of_the_node_holds_does_not_finish_it() {
    use crate::missions::AttentionReason;
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    three_merged(&mut runtime);
    on_next_work(&mut runtime);
    let (answer, _) =
        command(&mut runtime, "recipient", record_of("fix", "c1", json!({}))).unwrap();
    let mut draft = pull(8, NEXT_HEAD, PullRequestBadge::Open, None);
    draft.is_draft = true;
    draft.head_branch = "feat/next".into();
    let mut listed = merged_three();
    listed.push(draft.clone());
    read_pulls(&mut runtime, listed.clone());
    read_pulls(&mut runtime, listed.clone());
    let fix = node_view(&runtime, "fix");
    assert_eq!(fix.status, NodeStatus::Working);
    assert_eq!(mission_status(&runtime), MissionStatus::Running);
    assert_eq!(
        fix.attention.map(|attention| attention.reason),
        Some(AttentionReason::WorkUnlinked)
    );
    // What the worker does next leads an answer its shell may cut.
    assert!(answer.to_string().starts_with(r#"{"not_counted":"#));
    assert_eq!(answer["not_counted"]["line"], "c1");
    assert_eq!(answer["not_counted"]["commit"], NEXT_HEAD);
    assert_eq!(answer["not_counted"]["judged_by"], HEAD);
    assert!(
        answer["not_counted"]["next_action"]
            .as_str()
            .unwrap()
            .contains("hide mission node fix --pr")
    );
    // Two evaluations after the record, one new letter.
    let letters = raised_letters(&runtime);
    let [letter] = letters.as_slice() else {
        panic!("{letters:?}");
    };
    assert!(
        letter.contains(&format!("c1 at {}", &NEXT_HEAD[..10])) && letter.contains("--pr <n>"),
        "{letter}"
    );
    // A restart keeps what the line was recorded on.
    let mission = runtime.missions.book.get("mission-1").unwrap();
    let bytes = crate::missions::encode_mission(mission).unwrap();
    let read = crate::missions::decode(&bytes)
        .unwrap()
        .book
        .missions
        .remove(0);
    assert_eq!(read.nodes, mission.nodes);

    // The worker links it: nothing is recorded again, and it finishes once
    // it merges, as any pull request of the node does.
    command(
        &mut runtime,
        "recipient",
        json!({"op": "node", "node": "fix", "patch": {"pr": 8}}),
    )
    .unwrap();
    read_pulls(&mut runtime, listed);
    let fix = node_view(&runtime, "fix");
    assert_eq!((fix.status, fix.attention), (NodeStatus::Working, None));
    let mut landed = merged_three();
    draft.is_draft = false;
    draft.badge = PullRequestBadge::Merged;
    landed.push(draft);
    read_pulls(&mut runtime, landed.clone());
    assert_eq!(node_view(&runtime, "fix").status, NodeStatus::Done);
    read_pulls(&mut runtime, landed);
    assert_eq!(mission_status(&runtime), MissionStatus::Done);
}

/// The same record keeps nothing from its Conductor, whose word finishes the
/// node, and a worker that goes back to the merged work finishes it by
/// recording the line there, the same evidence included.
#[test]
fn a_line_recorded_on_other_work_leaves_the_conductors_word_and_a_record_on_the_merged_work() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    three_merged(&mut runtime);
    on_next_work(&mut runtime);
    command(&mut runtime, "recipient", record_of("fix", "c1", json!({}))).unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "fix", "patch": {"status": "done"}}),
    )
    .unwrap();
    assert_eq!(node_view(&runtime, "fix").status, NodeStatus::Done);
    drop(runtime);

    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    three_merged(&mut runtime);
    on_next_work(&mut runtime);
    command(&mut runtime, "recipient", record_of("fix", "c1", json!({}))).unwrap();
    // The folder moved on to main after the merge, which holds its commit.
    runtime.use_own_node(Arc::new(WorkFolder::on(
        OTHER_HEAD,
        &[(OTHER_HEAD, &["origin/main"])],
    )));
    let (answer, changed) =
        command(&mut runtime, "recipient", record_of("fix", "c1", json!({}))).unwrap();
    assert!(changed && answer["not_counted"].is_null(), "{answer}");
    read_pulls(&mut runtime, merged_three());
    assert_eq!(node_view(&runtime, "fix").status, NodeStatus::Done);
}

/// A folder Hide cannot read proves no work, so the node waits for its
/// Conductor, who is told that is why; a commit the record names is judged
/// by itself, wherever the folder is.
#[test]
fn a_line_recorded_from_a_folder_hide_cannot_read_does_not_finish_the_node() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    three_merged(&mut runtime);
    runtime.use_own_node(Arc::new(WorkFolder::unread()));
    let (answer, _) =
        command(&mut runtime, "recipient", record_of("fix", "c1", json!({}))).unwrap();
    read_pulls(&mut runtime, merged_three());
    let fix = node_view(&runtime, "fix");
    assert_eq!(fix.status, NodeStatus::Working);
    assert_eq!(
        fix.attention.map(|attention| attention.reason),
        Some(crate::missions::AttentionReason::WorkUnread)
    );
    assert_eq!(answer["not_counted"]["line"], "c1");
    assert!(answer["not_counted"]["commit"].is_null());
    let letters = raised_letters(&runtime);
    assert!(
        letters.len() == 1 && letters[0].contains("c1 at a commit Hide could not read"),
        "{letters:?}"
    );

    command(
        &mut runtime,
        "recipient",
        record_of("fix", "c1", json!({"commit": HEAD})),
    )
    .unwrap();
    read_pulls(&mut runtime, merged_three());
    assert_eq!(node_view(&runtime, "fix").status, NodeStatus::Done);
}

/// A node whose pull request the operator merges is finished once that is
/// ready, before its merge: a line recorded on other work keeps it, and its
/// Conductor is told rather than left with a node that waits on no one.
#[test]
fn a_ready_node_the_operator_merges_is_raised_for_a_line_recorded_on_other_work() {
    use crate::missions::AttentionReason;
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    running_criteria_mission(&mut runtime);
    met_fix(&mut runtime);
    on_next_work(&mut runtime);
    command(
        &mut runtime,
        "recipient",
        record_of("fix", "c1", json!({"evidence": "the next part"})),
    )
    .unwrap();
    read_pulls(
        &mut runtime,
        vec![pull(7, HEAD, PullRequestBadge::Open, None)],
    );
    let fix = node_view(&runtime, "fix");
    assert_eq!(fix.status, NodeStatus::Working);
    assert_eq!(
        fix.attention.map(|attention| attention.reason),
        Some(AttentionReason::WorkUnlinked)
    );
    let letters = raised_letters(&runtime);
    assert!(
        letters.len() == 1 && letters[0].contains("is ready, but its worker recorded"),
        "{letters:?}"
    );
}

/// A line recorded on the work of a pull request the node holds is not for
/// the others: closed without its merge, that work reached nothing, and the
/// ones merged before it do not finish the node.
#[test]
fn a_line_recorded_for_a_pull_request_closed_unmerged_does_not_finish_the_node() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    three_merged(&mut runtime);
    command(
        &mut runtime,
        "recipient",
        json!({"op": "node", "node": "fix", "patch": {"pr": 8}}),
    )
    .unwrap();
    let mut next = pull(8, NEXT_HEAD, PullRequestBadge::Open, None);
    let mut listed = merged_three();
    listed.push(next.clone());
    read_pulls(&mut runtime, listed);
    checkout_at(&mut runtime, NEXT_HEAD);
    runtime.use_own_node(Arc::new(WorkFolder::on(
        NEXT_HEAD,
        &[(NEXT_HEAD, &[NEXT_HEAD])],
    )));
    for (line, extra) in [("c1", json!({})), ("check", json!({"commit": NEXT_HEAD}))] {
        let (answer, _) =
            command(&mut runtime, "recipient", record_of("fix", line, extra)).unwrap();
        assert!(answer["not_counted"].is_null(), "{answer}");
    }
    next.badge = PullRequestBadge::Closed;
    let mut closed = merged_three();
    closed.push(next);
    read_pulls(&mut runtime, closed);
    assert_eq!(node_view(&runtime, "fix").status, NodeStatus::Working);
}

/// with-hide/hide#4469: the branch is checked out in a second worktree, so
/// the pane's folder stays on another commit. A check recorded for the head
/// of the node's pull request counts; one the code host's answer has not
/// reached yet says so, and counts by itself once it does.
#[test]
fn a_check_for_the_pull_requests_head_counts_wherever_the_folder_is() {
    use crate::mission_criteria::CriterionState;
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    running_criteria_mission(&mut runtime);
    met_fix(&mut runtime);
    checkout_at(&mut runtime, OTHER_HEAD);
    let (answer, _) = command(
        &mut runtime,
        "recipient",
        record_of("fix", "check", json!({"commit": HEAD, "evidence": "again"})),
    )
    .unwrap();
    assert_eq!(line_state(&runtime, "check"), CriterionState::Pass);
    assert!(answer["not_counted"].is_null(), "{answer}");

    let (answer, _) = command(
        &mut runtime,
        "recipient",
        record_of("fix", "check", json!({"commit": NEXT_HEAD})),
    )
    .unwrap();
    assert_eq!(line_state(&runtime, "check"), CriterionState::Open);
    assert_eq!(answer["not_counted"]["commit"], NEXT_HEAD);
    assert_eq!(answer["not_counted"]["judged_by"], HEAD);
    assert!(
        answer["not_counted"]["next_action"]
            .as_str()
            .unwrap()
            .contains("nothing has to be recorded again")
    );
    read_pulls(
        &mut runtime,
        vec![pull(7, NEXT_HEAD, PullRequestBadge::Open, None)],
    );
    assert_eq!(line_state(&runtime, "check"), CriterionState::Pass);
}

/// PRD mission-node-simple B6, B13, B14: a merge with a line unmet is
/// raised to the Conductor once, with its letter waiting, and is not raised
/// again after the Conductor settles it.
#[test]
fn a_merge_with_a_line_unmet_is_raised_to_the_conductor_once() {
    use crate::missions::{AttentionReason, WakeEvent};
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    running_criteria_mission(&mut runtime);
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "fix", "patch": {"status": "working", "agent_id": "agent-2", "pr": 7}}),
    )
    .unwrap();
    let merged = github(vec![pull(7, HEAD, PullRequestBadge::Merged, None)], false);
    runtime.github = merged.clone();
    runtime.note_mission_pulls(crate::node::TEST_NODE, &merged);
    let now = crate::runtime::unix_milliseconds();
    runtime.drive_mission_health(now);
    let fix = node_view(&runtime, "fix");
    assert_eq!(fix.status, NodeStatus::Working);
    let attention = fix.attention.expect("the merge is raised");
    assert_eq!(
        (attention.reason, attention.pr, attention.to),
        (
            AttentionReason::MergedUnproven,
            Some(7),
            crate::missions::AttentionTo::Conductor
        )
    );
    let raised = |runtime: &Runtime| {
        runtime.missions.events["mission-1"]
            .events
            .iter()
            .filter(|event| event.kind == crate::mission_events::EventKind::Raised)
            .count()
    };
    assert_eq!(raised(&runtime), 1);
    let letters = &runtime.missions.book.get("mission-1").unwrap().wakes;
    assert!(
        letters
            .iter()
            .any(|wake| wake.event == WakeEvent::Attention)
    );
    // The Conductor drops the node: the mark goes and nothing is raised again.
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "fix", "patch": {"status": "dropped"}}),
    )
    .unwrap();
    runtime.drive_mission_health(now);
    assert!(node_view(&runtime, "fix").attention.is_none());
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "fix", "patch": {"status": "working"}}),
    )
    .unwrap();
    runtime.drive_mission_health(now);
    assert!(node_view(&runtime, "fix").attention.is_none());
    assert_eq!(raised(&runtime), 1);
}

/// One decision about several nodes is the operator's one card for them:
/// the question names them all, and while it is open the safety net stays
/// down however long their raises stood (mission-49 showed one question and
/// seven cards); once it is answered the safety net holds them, one card.
#[test]
fn a_decision_about_several_nodes_is_the_operators_one_card_for_their_raises() {
    use crate::missions::{AttentionReason, AttentionTo};
    const MINUTE: u64 = 60_000;
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    runtime.snapshot.navigator.agents = vec![conductor_row()];
    running(&mut runtime);
    let now = crate::runtime::unix_milliseconds();
    let then = now - 25 * MINUTE;
    // The Conductor has been there since before the raises.
    runtime.drive_mission_health(then);
    let mission = runtime.missions.book.get_mut("mission-1").unwrap();
    for key in ["cause", "fix"] {
        assert!(
            !crate::runtime::mission_health::raise(
                mission,
                key,
                AttentionReason::PrClosed,
                Some(7),
                then
            )
            .is_empty()
        );
    }
    runtime.save_missions();
    let refused = command(
        &mut runtime,
        "sender",
        json!({"op": "decide", "line": "Skip the check lines?", "nodes": ["fix"]}),
    )
    .unwrap_err();
    assert!(
        refused.contains("mission_question_nodes_invalid"),
        "{refused}"
    );
    let (answer, _) = command(
        &mut runtime,
        "sender",
        json!({"op": "decide", "line": "Skip the check lines?", "node": "cause", "nodes": ["fix"]}),
    )
    .unwrap();
    assert_eq!(answer["mission"]["question"]["nodes"], json!(["fix"]));
    let shown = |runtime: &Runtime| {
        let view = runtime.mission_view_of("mission-1").unwrap();
        let to: Vec<AttentionTo> = view
            .nodes
            .iter()
            .filter_map(|node| node.attention.as_ref().map(|attention| attention.to))
            .collect();
        let held = view.safety_net.map(|net| {
            net.nodes
                .into_iter()
                .map(|node| node.key)
                .collect::<Vec<_>>()
        });
        (to, held)
    };
    assert_eq!(
        shown(&runtime),
        (vec![AttentionTo::Conductor, AttentionTo::Conductor], None)
    );
    command(
        &mut runtime,
        "sender",
        json!({"op": "decide", "line": null}),
    )
    .unwrap();
    assert_eq!(
        shown(&runtime),
        (
            vec![AttentionTo::Conductor, AttentionTo::Conductor],
            Some(vec!["cause".to_owned(), "fix".to_owned()])
        )
    );
}

/// PRD mission-node-simple B14, letter 19419, mission-126 A1: a mission
/// whose node waits on the operator is counted once in its device's Needs
/// You number, the one the Overview, the device rail and the sidebar read,
/// and named on that scope, whether or not its Conductor's row is shown; the
/// Conductor's row never carries it as well.
#[test]
fn a_mission_raise_is_counted_once_in_its_devices_needs_you_and_never_on_its_conductor() {
    use crate::missions::AttentionReason;
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    runtime.snapshot.navigator.agents = vec![conductor_row()];
    running(&mut runtime);
    let now = crate::runtime::unix_milliseconds();
    let mission = runtime.missions.book.get_mut("mission-1").unwrap();
    assert!(
        !crate::runtime::mission_health::raise(
            mission,
            "fix",
            AttentionReason::ConductorFailed,
            None,
            now
        )
        .is_empty()
    );
    runtime.save_missions();
    let device = runtime
        .snapshot
        .missions
        .items
        .first()
        .map(|mission| mission.device_id.clone())
        .unwrap_or_else(|| crate::node::TEST_NODE.to_owned());
    let counted = |runtime: &mut Runtime| {
        runtime.snapshot_delta_payload(0);
        let scope = &runtime.snapshot.navigator.agent_scope;
        let device = runtime
            .snapshot
            .navigator
            .devices
            .iter()
            .find(|row| row.id == device)
            .map(|row| {
                (
                    row.agent_scope.mission_asks.clone(),
                    row.agent_scope.overview_needs_you,
                    row.agent_scope.groups.needs_you,
                )
            });
        (
            scope.mission_asks.clone(),
            scope.overview_needs_you,
            scope.groups.needs_you,
            device,
        )
    };
    let (asks, overview, needs_you, on_device) = counted(&mut runtime);
    assert_eq!(asks, ["mission-1"], "the mission's own row carries it");
    let conductor = &runtime.snapshot.navigator.agents[0];
    assert_eq!(conductor.ask_subject, None);
    assert_ne!(
        conductor.group, "needs_you",
        "the Conductor's row says it not again"
    );
    runtime.delivery_observations.remove("sender");
    runtime.snapshot.navigator.agents.clear();
    let (asks, after_overview, after_needs_you, after_device) = counted(&mut runtime);
    assert_eq!(asks, ["mission-1"]);
    // One item either way: the mission's, never the Conductor's row too.
    assert_eq!((overview, needs_you), (1, 1));
    assert_eq!((after_overview, after_needs_you), (1, 1));
    let (before, after) = (on_device.unwrap(), after_device.unwrap());
    assert_eq!(before, (vec!["mission-1".to_owned()], 1, 1));
    assert_eq!(after, (vec!["mission-1".to_owned()], 1, 1));
    // Counted once however often it is published.
    assert_eq!(counted(&mut runtime).1, after_overview);

    // Review 5 P2-3: cancelled, the mission keeps its record and asks
    // nothing: the count and the list are both empty, and stay so after a
    // restart reads the same book.
    assert!(runtime.mission_end_event("mission-1"));
    assert_eq!(mission_status(&runtime), MissionStatus::Cancelled);
    let kept = &runtime.missions.book.get("mission-1").unwrap().nodes;
    assert!(kept.iter().any(|node| node.attention.is_some()));
    let (asks, overview, needs_you, on_device) = counted(&mut runtime);
    assert!(asks.is_empty(), "{asks:?}");
    assert_eq!((overview, needs_you), (0, 0));
    assert_eq!(on_device.unwrap(), (Vec::<String>::new(), 0, 0));
    assert!(runtime.snapshot.missions.items[0].asks.is_empty());
    let book = runtime.missions.book.clone();
    drop(runtime);
    let restarted = conducting();
    let mut runtime = restarted.runtime.lock().unwrap();
    runtime.missions.book = book;
    let (asks, overview, _, _) = counted(&mut runtime);
    assert!(asks.is_empty(), "{asks:?}");
    assert_eq!(overview, 0);
}

/// PRD mission-node-simple B14, mission-126 A1: a raise that reached the
/// operator stands on its mission's own row whatever carries the mission:
/// a resting Conductor's row, a working one, a worker's registration with no
/// row shown or none at all. No agent row ever carries it.
#[test]
fn a_raise_stands_on_its_missions_row_whatever_its_conductor_does() {
    use crate::missions::AttentionReason;
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    runtime.snapshot.navigator.agents = vec![conductor_row()];
    running(&mut runtime);
    let now = crate::runtime::unix_milliseconds();
    let mission = runtime.missions.book.get_mut("mission-1").unwrap();
    assert!(
        !crate::runtime::mission_health::raise(
            mission,
            "fix",
            AttentionReason::ConductorFailed,
            None,
            now
        )
        .is_empty()
    );
    runtime.save_missions();
    let shown = |runtime: &mut Runtime| {
        runtime.snapshot_delta_payload(0);
        let on_row = runtime
            .snapshot
            .navigator
            .agents
            .iter()
            .any(|row| row.ask_subject.is_some());
        let device = runtime
            .snapshot
            .navigator
            .devices
            .iter()
            .find(|device| device.id == crate::node::TEST_NODE)
            .unwrap();
        (on_row, device.agent_scope.mission_asks.clone())
    };

    // A resting Conductor's row carries nothing of it.
    assert_eq!(shown(&mut runtime), (false, vec!["mission-1".to_owned()]));

    // A working Conductor's row shows its work and carries nothing.
    let mut working = vec![conductor_row()];
    working[0].set_activity("working");
    runtime.lay_plan_reviews(crate::node::TEST_NODE, &mut working);
    runtime.snapshot.navigator.agents = working;
    assert_eq!(shown(&mut runtime), (false, vec!["mission-1".to_owned()]));

    // The Conductor gone, a worker whose registration stands with no row
    // shown carries nothing either.
    let mut actor = runtime.delivery_observations["sender"].actor.clone();
    actor.pane_id = "recipient".into();
    runtime.delivery_observations.remove("sender");
    runtime.snapshot.navigator.agents.clear();
    let mut ledger = crate::delivery::ledger::Ledger::default();
    ledger.agents.push(crate::coordination::AgentRecord {
        id: "agent-2".into(),
        name: Some("recipient".into()),
        machine: crate::node::TEST_NODE.into(),
        host_scope: "scope".into(),
        native_machine: "fixture-machine".into(),
        session: "recipient-session".into(),
        instance: "recipient".into(),
        pane: "recipient".into(),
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
    runtime.delivery_ledger = Ok(Arc::new(ledger));
    let mission = runtime.missions.book.get_mut("mission-1").unwrap();
    mission
        .nodes
        .iter_mut()
        .find(|node| node.key == "fix")
        .unwrap()
        .agent_id = Some("agent-2".into());
    runtime.save_missions();
    assert_eq!(shown(&mut runtime), (false, vec!["mission-1".to_owned()]));

    // With no registration either, it stays the mission's own item.
    runtime.delivery_ledger = Ok(Arc::new(crate::delivery::ledger::Ledger::default()));
    assert_eq!(shown(&mut runtime), (false, vec!["mission-1".to_owned()]));
}

/// The Conductor's row at `seq`, working or resting (`idle`) or finished
/// (`done`), as the engine sends it, with the worker it started working
/// under it when `workers`; laid, its lineage built and read, as a session
/// arriving is (`Runtime::apply_session`).
fn conductor_turn(runtime: &mut Runtime, status: &str, seq: u64, workers: bool) {
    conductor_turn_asking(runtime, status, seq, workers, None);
}

/// [`conductor_turn`], with Hide AI's reading of a stopped turn as a
/// question whose reply is `asking`.
fn conductor_turn_asking(
    runtime: &mut Runtime,
    status: &str,
    seq: u64,
    workers: bool,
    asking: Option<&str>,
) {
    let mut row = match asking {
        None => conductor_row(),
        Some(line) => {
            let payload: SessionSnapshotPayload = serde_json::from_value(json!({"agents": [
                {"pane_id": "sender", "workspace_id": "w1", "tab_id": "w1:t1", "terminal_id": "t-sender",
                 "revision": 1, "focused": false, "agent_status": "idle", "agent": "codex",
                 "name": "sender", "cwd": PROJECT, "state_change_seq": seq,
                 "label": {"question": true, "expected_reply": line}},
            ]}))
            .unwrap();
            let mut row = crate::sidebar::project_agents(payload).agents.remove(0);
            row.session_id = Some("sender-session".into());
            row
        }
    };
    row.set_activity(if status == "working" {
        "working"
    } else {
        "stopped"
    });
    row.completed = status == "done";
    row.state_change_seq = Some(seq);
    // The session its worker declares as its parent's.
    row.lineage_session = Some("sender-lineage".into());
    let mut rows = vec![row];
    if workers {
        let payload: SessionSnapshotPayload = serde_json::from_value(json!({"agents": [
            {"pane_id": "worker", "workspace_id": "w1", "tab_id": "w1:t2", "terminal_id": "t-worker",
             "revision": 1, "focused": false, "agent_status": "working", "agent": "codex",
             "name": "worker", "cwd": PROJECT, "state_change_seq": 1,
             "spawned_from_pane_id": "sender", "declared_parent_session": "sender-lineage"},
        ]}))
        .unwrap();
        rows.extend(crate::sidebar::project_agents(payload).agents);
    }
    runtime.lay_plan_reviews(crate::node::TEST_NODE, &mut rows);
    crate::agent_state::apply_lineage(&mut rows, &[], &[]);
    runtime.snapshot.navigator.agents = rows;
    runtime.refresh_pane_read_state();
}

/// What the next published snapshot shows of the Conductor's row, and the
/// notices it sends.
fn conductor_announced(
    runtime: &mut Runtime,
    transitions: &mut crate::agent_state::push::Rings,
) -> (
    crate::model::SidebarAgentSnapshot,
    Vec<crate::agent_state::push::Notice>,
) {
    runtime.snapshot_delta_payload(0);
    let row = runtime
        .snapshot
        .navigator
        .agents
        .iter()
        .find(|row| row.pane_id == "sender")
        .unwrap()
        .clone();
    let rest = json!({"navigator": {"agents": [serde_json::to_value(&row).unwrap()]}});
    let (notices, _) = transitions.observe(&crate::agent_state::phone::project(
        &rest,
        crate::labels::store::LOCAL_TARGET,
    ));
    (row, notices)
}

/// A raise only the operator settles on node `node`.
fn raise_on(runtime: &mut Runtime, node: &str, now: u64) {
    let mission = runtime.missions.book.get_mut("mission-1").unwrap();
    let reason = crate::missions::AttentionReason::ConductorFailed;
    assert!(!crate::runtime::mission_health::raise(mission, node, reason, None, now).is_empty());
    runtime.save_missions();
}

/// Mission-126 A1: a raise only the operator settles is its mission's ask
/// and never rides on its Conductor's row, whether the Conductor rests on its
/// worker, works or finishes, so the row is never in 내 차례 or announced for
/// it; the Conductor's own question stands on its row alone, with nothing of
/// the mission counted behind it.
#[test]
fn a_raise_never_rides_on_its_conductors_row_and_its_own_question_stays_there() {
    use crate::agent_state::push::NoticeState;
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    let mut transitions = crate::agent_state::push::Rings::default();
    running(&mut runtime);
    conductor_turn(&mut runtime, "idle", 1, true);
    conductor_announced(&mut runtime, &mut transitions);
    raise_on(&mut runtime, "fix", crate::runtime::unix_milliseconds());
    for (status, seq) in [("idle", 2), ("working", 3), ("done", 4)] {
        conductor_turn(&mut runtime, status, seq, true);
        let (row, notices) = conductor_announced(&mut runtime, &mut transitions);
        assert_eq!(
            (row.ask_subject.clone(), row.laid_asks.len()),
            (None, 0),
            "{status}"
        );
        assert_ne!(row.group, "needs_you", "{status}");
        assert!(
            notices
                .iter()
                .all(|notice| notice.state != NoticeState::NeedsYou),
            "{status}: {notices:?}"
        );
        assert_eq!(mission_turn(&mut runtime).0, ["mission-1"], "{status}");
    }

    conductor_turn_asking(&mut runtime, "idle", 5, true, Some("배포 순서 정하기"));
    let (asking, notices) = conductor_announced(&mut runtime, &mut transitions);
    assert_eq!(
        (
            asking.group.as_str(),
            asking.demand.as_str(),
            asking.asks_behind,
            asking.state.ask.as_ref().map(|ask| ask.more)
        ),
        ("needs_you", "question", 0, Some(0))
    );
    assert_eq!(notices.len(), 1, "its own question is announced");
    assert_eq!(mission_turn(&mut runtime).0, ["mission-1"]);
}

/// The fix node of `running_criteria_mission`, its pull request 7 merged
/// with no line recorded: raised to the Conductor as `merged_unproven`.
fn merged_unproven(runtime: &mut Runtime, now: u64) {
    running_criteria_mission(runtime);
    command(
        runtime,
        "sender",
        json!({"op": "node", "node": "fix", "patch": {"status": "working", "agent_id": "agent-2", "pr": 7}}),
    )
    .unwrap();
    let merged = github(vec![pull(7, HEAD, PullRequestBadge::Merged, None)], false);
    runtime.github = merged.clone();
    runtime.note_mission_pulls(crate::node::TEST_NODE, &merged);
    runtime.drive_mission_health(now);
    assert!(node_view(runtime, "fix").attention.is_some());
}

/// The operator's `action` on `node`, made on the raise the map shows now.
fn operator_chose(runtime: &mut Runtime, node: &str, action: &str) {
    let since = node_view(runtime, node)
        .attention
        .map(|attention| attention.since_unix_ms);
    let payload = serde_json::from_value(
        json!({"mission": "mission-1", "node": node, "action": action, "since_unix_ms": since}),
    )
    .unwrap();
    runtime.mission_attention_event(payload);
}

/// PRD mission-node-simple B16, B17, D-15: the operator's `끝으로` finishes
/// the node past each open line as the operator's own decision, and the
/// Conductor is told what was settled instead of the raise.
#[test]
fn the_operators_done_skips_the_open_lines_as_their_decision_and_tells_the_conductor() {
    use crate::mission_criteria::{CriterionState, Role};
    use crate::missions::{AttentionReason, OperatorAction, WakeEvent};
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    let now = crate::runtime::unix_milliseconds();
    merged_unproven(&mut runtime, now);
    // A choice made on a raise that is not the one standing is refused.
    let stale = serde_json::from_value(
        json!({"mission": "mission-1", "node": "fix", "action": "drop", "since_unix_ms": 1}),
    )
    .unwrap();
    runtime.mission_attention_event(stale);
    assert_eq!(node_view(&runtime, "fix").status, NodeStatus::Working);
    // The view offers this raise's choices, and one it does not offer is
    // refused on the standing raise too (with-hide/hide#2227).
    let present = runtime.conductor_present(
        &runtime
            .missions
            .book
            .get("mission-1")
            .unwrap()
            .conductor
            .actor,
    );
    assert_eq!(
        node_view(&runtime, "fix").attention.unwrap().choices,
        AttentionReason::MergedUnproven.choices(present)
    );
    operator_chose(&mut runtime, "fix", "attach");
    assert_eq!(node_view(&runtime, "fix").status, NodeStatus::Working);
    assert!(node_view(&runtime, "fix").attention.is_some());
    operator_chose(&mut runtime, "fix", "done");
    let fix = node_view(&runtime, "fix");
    assert_eq!(fix.status, NodeStatus::Done);
    assert!(fix.attention.is_none());
    let skipped: Vec<_> = fix
        .criteria
        .iter()
        .filter(|line| line.state == CriterionState::Skipped)
        .collect();
    assert!(!skipped.is_empty());
    assert!(
        skipped
            .iter()
            .all(|line| { line.by.as_ref().is_some_and(|by| by.role == Role::Operator) })
    );
    let wakes = &runtime.missions.book.get("mission-1").unwrap().wakes;
    assert!(
        !wakes.iter().any(|wake| wake.event == WakeEvent::Attention),
        "the raise's own letter is withdrawn: {wakes:?}"
    );
    assert!(
        wakes
            .iter()
            .any(|wake| wake.event == WakeEvent::Resolved
                && wake.action == Some(OperatorAction::Done)),
        "{wakes:?}"
    );
}

/// PRD mission-node-simple B16, B18: `다시 진행` on a node of a mission Hide
/// closed opens the mission again with the node at work; a mission whose
/// Conductor already conducts another open one is refused with both left
/// as they were.
#[test]
fn the_operators_resume_reopens_a_closed_mission_or_changes_nothing() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    running(&mut runtime);
    for node in ["cause", "fix"] {
        command(
            &mut runtime,
            "sender",
            json!({"op": "node", "node": node, "patch": {"status": "dropped"}}),
        )
        .unwrap();
    }
    without_gate(&mut runtime);
    command(
        &mut runtime,
        "sender",
        json!({"op": "close", "end": "done", "report": "Done."}),
    )
    .unwrap();
    assert_eq!(mission_status(&runtime), MissionStatus::Done);

    // The same Conductor opens another mission: the first cannot reopen.
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Next"}),
    )
    .unwrap();
    operator_chose(&mut runtime, "fix", "resume");
    assert_eq!(mission_status(&runtime), MissionStatus::Done);
    assert_eq!(node_view(&runtime, "fix").status, NodeStatus::Dropped);

    command(
        &mut runtime,
        "sender",
        json!({"op": "close", "end": "cancelled"}),
    )
    .unwrap();
    operator_chose(&mut runtime, "fix", "resume");
    assert_eq!(mission_status(&runtime), MissionStatus::Running);
    assert_eq!(node_view(&runtime, "fix").status, NodeStatus::Working);
}

/// A node the Conductor takes back to work is not finished again on the
/// pull request it held, and is once the follow-up it names in the same
/// command merges.
#[test]
fn a_node_taken_back_to_work_is_finished_again_only_on_its_next_pull_request() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    let now = crate::runtime::unix_milliseconds();
    running_criteria_mission(&mut runtime);
    met_fix(&mut runtime);
    let merged = |runtime: &mut Runtime, pulls: Vec<PullRequestSnapshot>| {
        let read = github(pulls, false);
        runtime.github = read.clone();
        runtime.note_mission_pulls(crate::node::TEST_NODE, &read);
        runtime.drive_mission_health(now);
    };
    merged(
        &mut runtime,
        vec![pull(7, HEAD, PullRequestBadge::Merged, None)],
    );
    assert_eq!(node_view(&runtime, "fix").status, NodeStatus::Done);

    // Back to work with its follow-up named in the same command.
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "fix", "patch": {"status": "working", "pr": 8}}),
    )
    .unwrap();
    // Its approval still asked for, so the scope `pr` node waits on it.
    merged(
        &mut runtime,
        vec![
            pull(7, HEAD, PullRequestBadge::Merged, None),
            pull(
                8,
                HEAD,
                PullRequestBadge::Open,
                Some(ReviewDecision::ReviewRequired),
            ),
        ],
    );
    assert_eq!(node_view(&runtime, "fix").status, NodeStatus::Working);
    merged(
        &mut runtime,
        vec![
            pull(7, HEAD, PullRequestBadge::Merged, None),
            pull(8, HEAD, PullRequestBadge::Merged, None),
        ],
    );
    assert_eq!(node_view(&runtime, "fix").status, NodeStatus::Done);
}

/// PRD mission-node-simple B15, narrowed by the principle of 2026-11-11: a
/// Conductor still there may be taken over with the operator's handover only
/// while its mission's safety net holds (a raise of its own unsettled 20
/// minutes), and not before or for a raise that is the operator's anyway.
/// The new Conductor is told the raise and its own 20 minutes start.
#[test]
fn a_present_conductor_is_taken_over_once_with_the_operators_handover() {
    use crate::missions::{Attention, AttentionReason, WakeEvent};
    const MINUTE: u64 = 60_000;
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    // The Conductor rests, so a raise it leaves comes to the safety net.
    runtime.snapshot.navigator.agents = vec![conductor_row()];
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Fix the bug"}),
    )
    .unwrap();
    command(&mut runtime, "sender", criteria_plan()).unwrap();
    let now = crate::runtime::unix_milliseconds();
    // The Conductor has been there, resting, 21 minutes.
    runtime.drive_mission_health(now - 21 * MINUTE);
    let raise = |runtime: &mut Runtime, reason, since_unix_ms| {
        runtime.missions.book.get_mut("mission-1").unwrap().nodes[0].attention = Some(Attention {
            reason,
            pr: None,
            repo: None,
            agent: None,
            key: 1,
            since_unix_ms,
            notified: false,
        });
    };
    let take = |runtime: &mut Runtime, pane: &str, token: Option<&str>| {
        let mut asked = json!({"op": "take", "mission": "mission-1"});
        if let Some(token) = token {
            asked["handover"] = json!(token);
        }
        command(runtime, pane, asked)
    };
    let refused = |answer: Result<(Value, bool), String>| {
        crate::coordination::split_refusal(&answer.unwrap_err())
            .0
            .to_owned()
    };
    let token = "0f8e2b9c-4c1d-4b7a-9e3f-5a6b7c8d9e0f";
    // A raise of the Conductor's under 20 minutes: no handover is made, and a
    // take is refused while the Conductor is there.
    raise(&mut runtime, AttentionReason::WorkerEnded, now - 5 * MINUTE);
    assert!(!runtime.mission_handover_event("mission-1", token));
    assert_eq!(
        refused(take(&mut runtime, "recipient", Some(token))),
        "mission_conducted"
    );
    // One the operator settles is no reason either, however old.
    raise(
        &mut runtime,
        AttentionReason::ConductorFailed,
        now - 30 * MINUTE,
    );
    assert!(!runtime.mission_handover_event("mission-1", token));
    // Unsettled 20 minutes, the safety net holds, but a take without the
    // operator's handover is still refused (B15).
    raise(
        &mut runtime,
        AttentionReason::WorkerEnded,
        now - 20 * MINUTE - 1_000,
    );
    assert_eq!(
        refused(take(&mut runtime, "recipient", None)),
        "mission_conducted"
    );
    assert!(runtime.mission_handover_event("mission-1", token));
    assert_eq!(
        refused(take(&mut runtime, "recipient", Some("not-the-token-made"))),
        "mission_conducted"
    );
    let (taken, changed) = take(&mut runtime, "recipient", Some(token)).unwrap();
    assert!(changed);
    assert_eq!(taken["mission"]["conductor"]["name"], "recipient");
    // The handover is spent; the new Conductor is told the raise, which
    // keeps when it was raised, and its own 20 minutes start now, so the
    // safety net is down.
    let mission = runtime.missions.book.get("mission-1").unwrap();
    assert!(mission.handover.is_none());
    let attention = mission.nodes[0].attention.clone().unwrap();
    assert_eq!(attention.since_unix_ms, now - 20 * MINUTE - 1_000);
    assert!(
        mission
            .wakes
            .iter()
            .any(|wake| wake.event == WakeEvent::Attention)
    );
    assert_eq!(
        runtime.mission_view_of("mission-1").unwrap().safety_net,
        None
    );
    assert!(!runtime.mission_handover_event("mission-1", token));
    assert_eq!(
        refused(take(&mut runtime, "sender", Some(token))),
        "mission_conducted"
    );
}

/// PRD mission-node-simple B18: the operator opens a closed mission again
/// from the map and its Conductor is told; an open one does not move.
#[test]
fn the_operator_opens_a_closed_mission_again_from_the_map() {
    use crate::missions::WakeEvent;
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Fix the bug"}),
    )
    .unwrap();
    command(&mut runtime, "sender", criteria_plan()).unwrap();
    let closed = runtime.missions.book.get_mut("mission-1").unwrap();
    closed.status = MissionStatus::Done;
    for node in closed.nodes.iter_mut() {
        node.status = NodeStatus::Dropped;
    }
    assert!(runtime.mission_reopen_event("mission-1"));
    assert_eq!(mission_status(&runtime), MissionStatus::Running);
    // Every node is still finished, and the reopen holds: Hide does not
    // close it again until a node moves.
    runtime.drive_mission_health(crate::runtime::unix_milliseconds());
    assert_eq!(mission_status(&runtime), MissionStatus::Running);
    assert!(
        runtime
            .missions
            .book
            .get("mission-1")
            .unwrap()
            .nodes
            .iter()
            .all(|node| node.attention.is_none())
    );
    let wakes = &runtime.missions.book.get("mission-1").unwrap().wakes;
    assert!(
        wakes.iter().any(|wake| wake.event == WakeEvent::Reopened),
        "{wakes:?}"
    );
    assert!(!runtime.mission_reopen_event("mission-1"));
}

/// PRD mission-node-simple B18: a reopen holds the mission open until a node
/// moves, and a node that went back to work and finished again has moved,
/// though it looks as it did, so Hide closes the mission again.
#[test]
fn a_reopened_mission_whose_node_worked_and_finished_again_closes_again() {
    use crate::missions::OperatorAction;
    use crate::runtime::mission_health::MissionAttentionPayload;
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Fix the bug"}),
    )
    .unwrap();
    command(&mut runtime, "sender", criteria_plan()).unwrap();
    let closed = runtime.missions.book.get_mut("mission-1").unwrap();
    closed.status = MissionStatus::Done;
    for node in closed.nodes.iter_mut() {
        node.status = NodeStatus::Dropped;
    }
    // The operator sets a dropped node to work again: the mission opens.
    assert!(runtime.mission_attention_event(MissionAttentionPayload {
        mission: "mission-1".into(),
        node: "docs".into(),
        action: OperatorAction::Resume,
        since_unix_ms: None,
    }));
    assert_eq!(mission_status(&runtime), MissionStatus::Running);
    assert_eq!(
        runtime.missions.book.get("mission-1").unwrap().reopened_on,
        None
    );
    // Its Conductor drops it again: every node looks as the reopen found
    // it, and the mission closes.
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "docs", "patch": {"status": "dropped"}}),
    )
    .unwrap();
    runtime.drive_mission_health(crate::runtime::unix_milliseconds());
    assert_ne!(mission_status(&runtime), MissionStatus::Running);
}

/// PRD mission-node-simple B28: a node keeps one cell, so the same node's
/// news replaces its last; with a cell standing for every slot a new
/// subject is refused and those standing keep their place.
#[test]
fn a_full_wake_queue_keeps_what_waits() {
    use crate::missions::{PENDING_WAKE_LIMIT, WakeEvent};
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Fix the bug"}),
    )
    .unwrap();
    let mission = runtime.missions.book.get_mut("mission-1").unwrap();
    for at in 0..PENDING_WAKE_LIMIT {
        assert!(
            crate::runtime::missions::record_wake(
                mission,
                format!("a{at}"),
                None,
                WakeEvent::Merged,
                None,
                None
            )
            .is_some()
        );
    }
    assert!(
        crate::runtime::missions::record_wake(
            mission,
            "a0".into(),
            None,
            WakeEvent::Closed,
            None,
            None
        )
        .is_some(),
        "a known subject updates its cell"
    );
    assert_eq!(mission.wakes.len(), PENDING_WAKE_LIMIT);
    assert!(
        crate::runtime::missions::record_wake(
            mission,
            "b".into(),
            None,
            WakeEvent::Closed,
            None,
            None
        )
        .is_none()
    );
    assert_eq!(mission.wakes.len(), PENDING_WAKE_LIMIT);
    assert_eq!(
        mission.wakes[0].seq, 2,
        "the first subject's oldest went for its update"
    );
    // A worker's wake is capped apart, so the Conductor's letters never
    // starve it.
    let worker = crate::missions::PendingWake {
        seq: 99,
        node: "a".into(),
        pr: Some(7),
        repo: None,
        event: WakeEvent::Fix,
        head: None,
        to: Some("agent-2".into()),
        reason: None,
        why: None,
        action: None,
        warning: None,
        ci: None,
        line: None,
        key: None,
        since_unix_ms: None,
        notified: false,
        opened_seq: None,
        round: None,
        owed: Vec::new(),
        handed_back: None,
    };
    assert!(crate::runtime::missions::push_wake(mission, worker).is_some());
}

/// PRD mission-node-simple B27: an act Hide's evaluation makes is keyed by
/// the facts it stands on, so the same facts evaluated again, as after a
/// restart that lost the book's last save, write one history event and make
/// the same letter, whatever was saved first.
#[test]
fn the_same_facts_evaluated_twice_write_one_event_and_one_letter() {
    use crate::mission_events::EventKind;
    use crate::missions::AttentionReason;
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Fix the bug"}),
    )
    .unwrap();
    command(&mut runtime, "sender", criteria_plan()).unwrap();
    let lost = runtime.missions.book.clone();
    let raise = |runtime: &mut Runtime, now: u64| {
        let mission = runtime.missions.book.get_mut("mission-1").unwrap();
        let events = crate::runtime::mission_health::raise(
            mission,
            "fix",
            AttentionReason::WorkerEnded,
            None,
            now,
        );
        let wake = mission.wakes.last().cloned().unwrap();
        let intent = crate::runtime::missions::wake_intent(mission, &wake);
        runtime.record_mission_events("mission-1", events);
        intent
    };
    let first = raise(&mut runtime, 5);
    // The save is lost: the book is as it was before the raise, the history
    // and the letter are not.
    runtime.missions.book = lost;
    let second = raise(&mut runtime, 9);
    assert_eq!(first, second);
    let raised = runtime.missions.events["mission-1"]
        .events
        .iter()
        .filter(|event| event.kind == EventKind::Raised)
        .count();
    assert_eq!(raised, 1);
}

/// PRD mission-node-simple B27, review 4 P2-1: a raise, written by the
/// missions' one writer to real files, is in the
/// history once across a restart whichever save failed: a book that failed
/// after its history is made again under the same keys, and a history that
/// failed holds the book back, so no restart reads a change its history
/// lost.
#[test]
fn a_raise_is_in_the_history_once_whichever_save_failed_before_a_restart() {
    use crate::mission_events::{EventKind, MissionEventStore};
    use crate::mission_store::{MissionFiles, MissionStore, Restored};
    use crate::missions::AttentionReason;
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    running(&mut runtime);
    let before = runtime.missions.book.clone();
    let dir = tempfile::tempdir().unwrap();
    let history = dir.path().join("mission-events");
    let state = dir.path().join("state");
    let book = state.join("missions");
    let start = |runtime: &mut Runtime| {
        let store =
            MissionEventStore::with_book(history.clone(), MissionFiles::new(book.clone(), None));
        let logs = store.restore(["mission-1"].into_iter());
        runtime.install_mission_events(store, logs);
    };
    // One evaluation: the Conductor is asked.
    let evaluate = |runtime: &mut Runtime, now: u64| {
        let mission = runtime.missions.book.get_mut("mission-1").unwrap();
        let events = crate::runtime::mission_health::raise(
            mission,
            "fix",
            AttentionReason::PrClosed,
            Some(7),
            now,
        );
        runtime.record_mission_events("mission-1", events);
    };
    let stop = |runtime: &mut Runtime| drop(runtime.missions.event_store.take());
    let written = || {
        let log = MissionEventStore::new(history.clone()).restore(["mission-1"].into_iter());
        let count = |kind: EventKind| {
            log.get("mission-1").map_or(0, |log| {
                log.events.iter().filter(|event| event.kind == kind).count()
            })
        };
        (count(EventKind::Raised), count(EventKind::RaisedToOperator))
    };
    let saved_book = || match MissionStore::new(&state).restore() {
        Restored::Read(book) => Some(book),
        _ => None,
    };

    // The book cannot be written (a file stands where its folder goes);
    // the history is written first and stays.
    std::fs::write(dir.path().join("state"), "a file").unwrap();
    start(&mut runtime);
    evaluate(&mut runtime, 1_000);
    stop(&mut runtime);
    assert_eq!(written(), (1, 0));
    assert!(saved_book().is_none());
    // A restart reads the book from before the raise and makes it again,
    // later: the history keeps one of each, and the book is written now.
    std::fs::remove_file(dir.path().join("state")).unwrap();
    runtime.missions.book = before.clone();
    start(&mut runtime);
    evaluate(&mut runtime, 5_000);
    stop(&mut runtime);
    assert_eq!(written(), (1, 0));
    let saved = saved_book().expect("the book is written once its folder can be");
    let attention = saved
        .get("mission-1")
        .unwrap()
        .nodes
        .iter()
        .find(|node| node.key == "fix")
        .and_then(|node| node.attention.clone());
    assert!(attention.is_some_and(|attention| attention.reason == AttentionReason::PrClosed));

    // The other order: the history cannot be written, so the book waits
    // and the restart finds neither.
    std::fs::remove_dir_all(&history).unwrap();
    std::fs::remove_dir_all(&book).unwrap();
    std::fs::write(&history, "a file").unwrap();
    runtime.missions.book = before.clone();
    runtime.missions.events.clear();
    start(&mut runtime);
    evaluate(&mut runtime, 9_000);
    stop(&mut runtime);
    assert!(saved_book().is_none(), "the book waits for its history");
    std::fs::remove_file(&history).unwrap();
    runtime.missions.book = before;
    runtime.missions.events.clear();
    start(&mut runtime);
    evaluate(&mut runtime, 12_000);
    stop(&mut runtime);
    assert_eq!(written(), (1, 0));
    assert!(saved_book().is_some());
}

/// PRD mission-node-simple B27: a node that cannot remember a new cause
/// does not raise it either, so nothing is raised that would come again
/// once settled; what it already remembers stays.
#[test]
fn a_node_that_cannot_remember_a_cause_does_not_raise_it() {
    use crate::missions::{AttentionReason, HANDLED_LIMIT};
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Fix the bug"}),
    )
    .unwrap();
    command(&mut runtime, "sender", criteria_plan()).unwrap();
    let mission = runtime.missions.book.get_mut("mission-1").unwrap();
    for index in 0..HANDLED_LIMIT {
        assert!(mission.nodes[0].note_handled(format!("cause:{index}")));
    }
    let wakes = mission.wakes.len();
    let raised = crate::runtime::mission_health::raise(
        mission,
        "fix",
        AttentionReason::WorkerEnded,
        None,
        5,
    );
    assert!(raised.is_empty());
    assert!(mission.nodes[0].attention.is_none());
    assert_eq!(mission.wakes.len(), wakes);
    assert_eq!(mission.attention_seq, 0);
    assert_eq!(mission.nodes[0].handled.len(), HANDLED_LIMIT);
}

pub(super) const DEVICE: &str = "mini";
pub(super) const DEVICE_ROOT: &str = "/Users/example/fixture";

/// `DEVICE`'s link in `state`, its engine session showing `workspaces`.
pub(super) fn device_status(
    state: &str,
    workspaces: Vec<WorkspaceSnapshot>,
) -> crate::model::RemoteStatusSnapshot {
    crate::model::RemoteStatusSnapshot {
        target_id: DEVICE.into(),
        state: state.into(),
        message: None,
        session: Some(crate::model::RemoteSessionSnapshot {
            workspaces,
            agents: Vec::new(),
            active_tab_ids: Default::default(),
            focused_workspace_id: None,
            focused_checkout_id: None,
            focused_tab_id: None,
            focused_pane_id: None,
            pane_layouts: Vec::new(),
            pane_hook_tokens: Default::default(),
            issue_tokens: Default::default(),
            issue_links: Default::default(),
        }),
        files: crate::model::RemoteFileListSnapshot::idle(),
        catalog: Default::default(),
        unreachable_since_unix_ms: None,
    }
}

/// GitHub's answer for the project at `root`, of the repository GitHub
/// gives the id `id`, or of none it has read.
pub(super) fn repository_read(root: &str, id: Option<&str>) -> GithubSnapshot {
    let mut project = GithubProjectSnapshot {
        pull_requests_read: true,
        root_path: root.into(),
        ..Default::default()
    };
    project.repository = Some(crate::model::RepositoryIdentity {
        id: id.map(str::to_owned),
        ..crate::code_host::CodeHosts::STANDARD
            .repository("acme/project")
            .map(|(host, repository)| {
                crate::model::RepositoryIdentity::named(host.unit(), repository)
            })
            .unwrap()
    });
    GithubSnapshot {
        projects: vec![project],
    }
}

/// An agent registered from a pane on `DEVICE`.
fn far_agent(id: &str, pane: &str) -> (Actor, crate::coordination::AgentRecord) {
    let actor = Actor {
        pane_id: format!("remote:{DEVICE}:pane:{pane}"),
        name: pane.into(),
        kind: "codex".into(),
        device_id: DEVICE.into(),
        session: crate::engine::tokens::session_digest(&format!("{pane}-session")),
    };
    let record = crate::coordination::AgentRecord {
        id: id.into(),
        name: Some(pane.into()),
        machine: DEVICE.into(),
        host_scope: DEVICE.into(),
        native_machine: "machine-mini".into(),
        session: format!("{pane}-session"),
        instance: pane.into(),
        pane: pane.into(),
        parent: Some("agent-1".into()),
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
    };
    (actor, record)
}

fn register(runtime: &mut Runtime, record: crate::coordination::AgentRecord) {
    let mut ledger = runtime
        .delivery_ledger
        .as_ref()
        .map(|ledger| (**ledger).clone())
        .unwrap_or_default();
    ledger.agents.push(record);
    runtime.delivery_ledger = Ok(Arc::new(ledger));
}

/// A Conductor's worker on another machine than the project's starts only
/// for a pull-request change node, on a connected machine that holds a
/// project of the mission's GitHub repository, known by the id GitHub gives
/// it; each other case is refused with its own reason. A checker, whose
/// intent names no node, is admitted on the same machine facts.
#[test]
fn a_worker_on_another_machine_starts_only_for_a_pull_request_change_of_the_same_repository() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    let conductor = fixture.conductor.clone();
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Fix the bug", "cap": 4}),
    )
    .unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "plan", "plan": {"nodes": [
            {"key": "cause", "title": "Find the cause", "kind": "research", "criteria": ["it is found"]},
            {"key": "fix", "title": "Fix it", "kind": "change", "criteria": ["it works"], "delivery": "pr"},
            {"key": "land", "title": "Land it", "kind": "change", "criteria": ["it works"], "delivery": "direct"},
        ]}}),
    )
    .unwrap();
    command(&mut runtime, "sender", json!({"op": "start"})).unwrap();
    runtime.github = repository_read(PROJECT, Some("R_1"));
    let admit = |runtime: &Runtime, machine: Option<&str>, intent: &str| {
        runtime
            .mission_spawn_admission(&conductor, machine, intent, true)
            .map(|admission| admission.map(|admission| admission.mission))
    };
    let refused =
        |runtime: &Runtime, intent: &str| admit(runtime, Some(DEVICE), intent).unwrap_err();

    // A direct change's branch would stay there, and a research node
    // answers on the project's machine.
    for node in ["land", "cause"] {
        assert_eq!(
            crate::coordination::split_refusal(&refused(&runtime, &format!("mission-1:{node}"))),
            ("mission_machine_node_refused", Some(node))
        );
    }
    assert_eq!(
        refused(&runtime, "mission-1:fix"),
        "mission_machine_unavailable"
    );
    runtime
        .snapshot
        .status
        .remote
        .push(device_status("disconnected", Vec::new()));
    assert_eq!(
        refused(&runtime, "mission-1:fix"),
        "mission_machine_unavailable"
    );
    runtime.snapshot.status.remote[0] = device_status("connected", Vec::new());
    assert_eq!(
        refused(&runtime, "mission-1:fix"),
        "mission_projects_loading"
    );
    runtime
        .device_worktrees
        .insert(DEVICE.into(), Default::default());
    assert_eq!(
        refused(&runtime, "mission-1:fix"),
        "mission_machine_no_repository"
    );
    runtime
        .device_github
        .insert(DEVICE.into(), repository_read(DEVICE_ROOT, Some("R_2")));
    assert_eq!(
        refused(&runtime, "mission-1:fix"),
        "mission_machine_no_repository",
        "another repository on that machine is not the mission's"
    );
    runtime
        .device_github
        .insert(DEVICE.into(), repository_read(DEVICE_ROOT, Some("R_1")));
    let mission = Some("mission-1".to_owned());
    assert_eq!(
        admit(&runtime, Some(DEVICE), "mission-1:fix").unwrap(),
        mission
    );
    assert_eq!(
        admit(&runtime, Some(DEVICE), "mission-1:review-fix").unwrap(),
        mission,
        "a checker names its node only when it is bound"
    );
    // The same id on a machine whose server is not known could be another
    // server's repository's: it proves no match, though its facts stand.
    let known = |runtime: &mut Runtime, known: bool| {
        let project = &mut runtime.device_github.get_mut(DEVICE).unwrap().projects[0];
        project.repository.as_mut().unwrap().repository = known.then(|| {
            crate::code_host::CodeHosts::STANDARD
                .repository("acme/project")
                .unwrap()
                .1
        });
    };
    known(&mut runtime, false);
    assert_eq!(
        refused(&runtime, "mission-1:fix"),
        "mission_machine_no_repository"
    );
    known(&mut runtime, true);
    assert_eq!(
        admit(&runtime, Some(DEVICE), "mission-1:fix").unwrap(),
        mission
    );
    // A mission whose own repository GitHub has not named proves no match.
    runtime.github = repository_read(PROJECT, None);
    assert_eq!(
        refused(&runtime, "mission-1:fix"),
        "mission_machine_no_repository"
    );
    // A read that failed names what to fix, here a gh too old for Hide.
    runtime.github.projects[0].status.failure_category =
        Some(hide_node_link::gh::GithubFailureCategory::Outdated);
    assert_eq!(
        crate::coordination::split_refusal(&refused(&runtime, "mission-1:fix")),
        (
            "mission_machine_no_repository",
            Some("GitHub is not read: gh on the core's machine is older than 2.72.0; update it")
        )
    );
    // The project's own machine runs every node's worker as before.
    assert_eq!(admit(&runtime, None, "mission-1:land").unwrap(), mission);
}

/// `DEVICE` connected with `workspaces` in its session, its project list
/// read, and GitHub naming the mission's repository `R_1` for the mission's
/// project and for `DEVICE_ROOT` there.
fn connect_with_repository(runtime: &mut Runtime, workspaces: Vec<WorkspaceSnapshot>) {
    runtime.github = repository_read(PROJECT, Some("R_1"));
    runtime
        .snapshot
        .status
        .remote
        .retain(|remote| remote.target_id != DEVICE);
    runtime
        .snapshot
        .status
        .remote
        .push(device_status("connected", workspaces));
    runtime
        .device_worktrees
        .insert(DEVICE.into(), Default::default());
    runtime
        .device_github
        .insert(DEVICE.into(), repository_read(DEVICE_ROOT, Some("R_1")));
}

/// An agent registered on another machine is bound to a node, as its worker
/// or its checker, only where a spawn for that node would start it there:
/// a pull-request change, on a connected machine holding the mission's
/// repository. An agent the node holds stays through a time its machine is
/// away, and a replan is refused only for making its node one the
/// project's machine runs.
#[test]
fn an_agent_on_another_machine_is_bound_only_where_a_spawn_there_is_admitted() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Fix the bug"}),
    )
    .unwrap();
    let plan = |delivery: &str, title: &str| {
        let review = json!([{"as": "review", "by": [{"agent": "codex", "model": "gpt-6-astra"}]}]);
        json!({"op": "plan", "plan": {"check": "cargo test", "nodes": [
            {"key": "fix", "title": title, "kind": "change", "delivery": delivery,
             "criteria": ["the parser keeps v1 files"], "checks": review},
            {"key": "land", "title": "Land it", "kind": "change", "delivery": "direct",
             "criteria": ["it is in main"], "checks": review},
        ]}})
    };
    command(&mut runtime, "sender", plan("pr", "Fix it")).unwrap();
    command(&mut runtime, "sender", json!({"op": "start"})).unwrap();
    with_worker_and_reviewer(&mut runtime);
    register(&mut runtime, far_agent("agent-9", "w2:p0").1);
    let bind = |node: &str, patch: Value| json!({"op": "node", "node": node, "patch": patch});
    let refused = |runtime: &mut Runtime, command_json: Value| {
        let refusal = command(runtime, "sender", command_json).unwrap_err();
        let (code, detail) = crate::coordination::split_refusal(&refusal);
        (code.to_owned(), detail.map(str::to_owned))
    };
    let code = |code: &str, detail: Option<&str>| (code.to_owned(), detail.map(str::to_owned));

    for patch in [
        json!({"agent_id": "agent-9"}),
        json!({"reviewer": "agent-9"}),
    ] {
        assert_eq!(
            refused(&mut runtime, bind("land", patch.clone())),
            code("mission_machine_node_refused", Some("land"))
        );
        assert_eq!(
            refused(&mut runtime, bind("fix", patch)),
            code("mission_machine_unavailable", None),
            "an agent from outside the mission is held to the spawn's rule"
        );
    }
    connect_with_repository(&mut runtime, Vec::new());
    command(
        &mut runtime,
        "sender",
        bind("fix", json!({"agent_id": "agent-9", "status": "working"})),
    )
    .unwrap();
    // An agent on the project's machine binds to either node.
    command(
        &mut runtime,
        "sender",
        bind(
            "land",
            json!({"agent_id": "agent-2", "reviewer": "agent-3"}),
        ),
    )
    .unwrap();

    // Its machine away for a while, the agent the node holds stays.
    runtime.snapshot.status.remote[0] = device_status("disconnected", Vec::new());
    command(
        &mut runtime,
        "sender",
        bind("fix", json!({"agent_id": "agent-9"})),
    )
    .unwrap();
    command(&mut runtime, "sender", plan("pr", "Fix the parser")).unwrap();
    assert_eq!(
        refused(&mut runtime, plan("direct", "Fix the parser")),
        code("mission_machine_node_refused", Some("fix"))
    );
    assert_eq!(
        node_view(&runtime, "fix").delivery,
        Some(crate::missions::Delivery::Pr)
    );
}

/// The workspace of `DEVICE`'s session with `far`'s checkout at `path`,
/// at `head`.
fn far_checkout(far: &Actor, path: &str, head: &str) -> WorkspaceSnapshot {
    let mut checkout = checkout(
        "remote:mini:workspace:w2",
        "remote:mini:checkout:w2",
        path,
        Some(pane(&far.pane_id, path)),
    );
    checkout.head_oid = Some(head.into());
    let mut workspace = workspace(
        "remote:mini:workspace:w2",
        "fixture",
        DEVICE_ROOT,
        vec![checkout],
    );
    workspace.device_id = DEVICE.into();
    workspace.remote_target_id = Some(DEVICE.into());
    workspace
}

/// The fix node worked by `agent-9` on `DEVICE`, in a checkout there at the
/// same path as the project's machine's, which has recorded its check at
/// `HEAD`; answers that agent and the path.
fn record_far_check(runtime: &mut Runtime) -> (Actor, String) {
    running_criteria_mission(runtime);
    let path = runtime.snapshot.navigator.workspaces[0].checkouts[0]
        .path
        .clone();
    let (far, record) = far_agent("agent-9", "w2:p0");
    register(runtime, record);
    connect_with_repository(runtime, vec![far_checkout(&far, &path, HEAD)]);
    command(
        runtime,
        "sender",
        json!({"op": "node", "node": "fix", "patch": {"status": "working", "agent_id": "agent-9"}}),
    )
    .unwrap();
    let (_, changed) = runtime
        .record_criterion(
            &far,
            None,
            "fix",
            "check",
            (
                true,
                "cargo test passed".into(),
                None,
                Some(HEAD.into()),
                false,
            ),
            None,
            1,
        )
        .unwrap();
    assert!(changed);
    (far, path)
}

const OTHER_HEAD: &str = "0123456789abcdef0123456789abcdef01234567";

/// A worker on another machine records its check from its checkout there,
/// and the line holds against that machine's checkout while the machine
/// answers: the project's machine's checkout at the same path says nothing
/// of it, a machine away proves nothing, and a new commit there asks for
/// the check again.
#[test]
fn a_check_recorded_on_another_machine_holds_against_that_machines_checkout() {
    use crate::mission_criteria::CriterionState;
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    let (far, path) = record_far_check(&mut runtime);
    assert_eq!(line_state(&runtime, "check"), CriterionState::Pass);
    let node = &runtime.missions.book.get("mission-1").unwrap().nodes[0];
    assert_eq!(
        node.check_folder(crate::node::TEST_NODE),
        Some((DEVICE, path.as_str()))
    );
    checkout_at(&mut runtime, OTHER_HEAD);
    assert_eq!(
        line_state(&runtime, "check"),
        CriterionState::Pass,
        "the same path on the project's machine is another checkout"
    );

    runtime.snapshot.status.remote[0] =
        device_status("disconnected", vec![far_checkout(&far, &path, HEAD)]);
    assert_eq!(
        line_state(&runtime, "check"),
        CriterionState::Open,
        "the last session of a machine away proves no head"
    );
    runtime.snapshot.status.remote[0].state = "connected".into();
    assert_eq!(line_state(&runtime, "check"), CriterionState::Pass);
    runtime.snapshot.status.remote[0] =
        device_status("connected", vec![far_checkout(&far, &path, OTHER_HEAD)]);
    assert_eq!(
        line_state(&runtime, "check"),
        CriterionState::Open,
        "a new commit on that machine's checkout asks for the check again"
    );
}

/// A check on the mission's machine is written in `folder` alone, as builds
/// from before workers ran elsewhere wrote and read it; one on another
/// machine only in `remote_folder`, a field such a build does not know: it
/// reads that check as open, and once it saved the book without the field
/// this build reads it open too, never the device's path as a checkout on
/// the mission's machine.
#[test]
fn a_check_folder_is_read_the_same_by_a_build_that_predates_devices() {
    use crate::mission_criteria::CriterionState;
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    let (_, path) = record_far_check(&mut runtime);
    let saved_by_old_build = |runtime: &mut Runtime| {
        let mission = runtime.missions.book.get_mut("mission-1").unwrap();
        let mut records: Vec<Value> = (0..mission.nodes.len())
            .map(|at| mission.node_record(at))
            .collect();
        records[0].as_object_mut().unwrap().remove("remote_folder");
        let written = records[0].clone();
        mission.set_node_records(records);
        written
    };
    assert_eq!(
        runtime
            .missions
            .book
            .get("mission-1")
            .unwrap()
            .node_record(0)["remote_folder"],
        json!([DEVICE, path])
    );
    let written = saved_by_old_build(&mut runtime);
    assert!(written.get("folder").is_none(), "{written}");
    assert_eq!(line_state(&runtime, "check"), CriterionState::Open);

    // Another worker on the project's machine records it there.
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "fix", "patch": {"agent_id": "agent-2"}}),
    )
    .unwrap();
    command(
        &mut runtime,
        "recipient",
        record_of("fix", "check", json!({"commit": HEAD})),
    )
    .unwrap();
    let written = saved_by_old_build(&mut runtime);
    assert_eq!(written["folder"], json!(path));
    assert_eq!(line_state(&runtime, "check"), CriterionState::Pass);
}

/// The `fix` node's warnings and the warning letters waiting for its
/// Conductor.
fn warnings_of(runtime: &Runtime) -> (Vec<crate::missions::WarningKind>, Vec<String>) {
    let mission = runtime.missions.book.get("mission-1").unwrap();
    let node = mission.nodes().find(|node| node.key == "fix").unwrap();
    let kinds = node.warnings.iter().map(|warning| warning.kind).collect();
    let letters = mission
        .wakes
        .iter()
        .filter(|wake| wake.event == crate::missions::WakeEvent::Warning)
        .map(|wake| {
            assert_eq!(wake.to, None, "a warning is the Conductor's");
            super::super::missions::wake_intent(mission, wake)
        })
        .collect();
    (kinds, letters)
}

/// `hide mission show` prints what the core decided a node waits on: a
/// planned node the nodes before it, then nothing, a working one its first
/// line not met with a failed line its worker's, then its pull request's
/// merge, and a decision that stopped it before any of those.
#[test]
fn a_node_waits_on_what_the_core_decides_from_its_lines_and_its_decision() {
    use crate::missions::WaitingOn;
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Fix the bug"}),
    )
    .unwrap();
    let mut plan = criteria_plan();
    plan["plan"]["nodes"][1]["depends_on"] = json!(["fix"]);
    command(&mut runtime, "sender", plan).unwrap();
    command(&mut runtime, "sender", json!({"op": "start"})).unwrap();
    with_worker_and_reviewer(&mut runtime);
    checkout_at(&mut runtime, HEAD);
    let waits = |runtime: &Runtime, key: &str| node_view(runtime, key).waiting_on;
    assert_eq!(waits(&runtime, "fix"), Some(WaitingOn::Start));
    assert_eq!(
        waits(&runtime, "docs"),
        Some(WaitingOn::Nodes {
            keys: vec!["fix".into()]
        })
    );
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "fix", "patch": {"status": "working", "agent_id": "agent-2", "reviewer": "agent-3"}}),
    )
    .unwrap();
    assert_eq!(waits(&runtime, "fix"), Some(WaitingOn::Worker));
    command(&mut runtime, "recipient", record_of("fix", "c1", json!({}))).unwrap();
    command(
        &mut runtime,
        "recipient",
        record_of("fix", "check", json!({"commit": HEAD})),
    )
    .unwrap();
    assert_eq!(waits(&runtime, "fix"), Some(WaitingOn::Review));
    let mut failed = record_of("fix", "review", json!({}));
    failed["pass"] = json!(false);
    command(&mut runtime, "reviewer", failed).unwrap();
    assert_eq!(waits(&runtime, "fix"), Some(WaitingOn::Worker));
    met_fix(&mut runtime);
    assert_eq!(waits(&runtime, "fix"), Some(WaitingOn::Merge));
    command(
        &mut runtime,
        "sender",
        json!({"op": "decide", "line": "Ship it?", "node": "fix"}),
    )
    .unwrap();
    assert_eq!(waits(&runtime, "fix"), Some(WaitingOn::Decision));
    assert_eq!(
        waits(&runtime, "docs"),
        Some(WaitingOn::Nodes {
            keys: vec!["fix".into()]
        })
    );
}

/// mission-82 c2: a node records when its worker's lines first all stood
/// met, the record that met the last of them, and keeps that time through
/// a later record; its view says when it could have started, the
/// mission's start for a node with no dependency and its dependency's
/// finish for one with, so `hide mission show` and the map split its time.
/// A node of a book from before the stamp reads with none.
#[test]
fn a_node_records_when_its_own_lines_first_all_stood_met_and_when_it_could_start() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Fix the bug"}),
    )
    .unwrap();
    let mut plan = criteria_plan();
    plan["plan"]["nodes"][1]["depends_on"] = json!(["fix"]);
    command(&mut runtime, "sender", plan).unwrap();
    command(&mut runtime, "sender", json!({"op": "start"})).unwrap();
    with_worker_and_reviewer(&mut runtime);
    checkout_at(&mut runtime, HEAD);
    let started = runtime
        .missions
        .book
        .get("mission-1")
        .unwrap()
        .started_at_unix_ms;
    assert!(started.is_some());
    assert_eq!(node_view(&runtime, "fix").ready_at_unix_ms, started);
    assert_eq!(node_view(&runtime, "docs").ready_at_unix_ms, None);
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "fix", "patch": {"status": "working", "agent_id": "agent-2", "reviewer": "agent-3"}}),
    )
    .unwrap();
    command(&mut runtime, "recipient", record_of("fix", "c1", json!({}))).unwrap();
    assert_eq!(
        node_view(&runtime, "fix").own_met_at_unix_ms,
        None,
        "check is open"
    );
    let before = crate::runtime::unix_milliseconds();
    command(
        &mut runtime,
        "recipient",
        record_of("fix", "check", json!({"commit": HEAD})),
    )
    .unwrap();
    let met = node_view(&runtime, "fix")
        .own_met_at_unix_ms
        .expect("stamped");
    assert!(met >= before, "the record that met the last line");
    // A later record of a line already met leaves the first time.
    command(
        &mut runtime,
        "recipient",
        record_of("fix", "c1", json!({"evidence": "ran it again"})),
    )
    .unwrap();
    assert_eq!(node_view(&runtime, "fix").own_met_at_unix_ms, Some(met));
    let done = met + 60_000;
    let fix = &mut runtime.missions.book.get_mut("mission-1").unwrap().nodes[0];
    fix.status = crate::missions::NodeStatus::Done;
    fix.finished_at_unix_ms = Some(done);
    assert_eq!(node_view(&runtime, "docs").ready_at_unix_ms, Some(done));
    // A node of a book from before the stamp reads with none.
    let mut read = runtime.missions.book.get("mission-1").unwrap().clone();
    let mut records: Vec<Value> = (0..read.nodes.len())
        .map(|at| read.node_record(at))
        .collect();
    records[0]
        .as_object_mut()
        .unwrap()
        .remove("own_met_at_unix_ms");
    read.set_node_records(records);
    assert_eq!(read.nodes[0].own_met_at_unix_ms, None);
}

/// mission-82 c1: Hide counts a node's review rounds as the heads its
/// checker answered, and the round at the mission's limit (`normal`, 3)
/// failing warns the Conductor with one letter that says the limit is
/// reached and how to settle it, and marks the node; the rounds before it
/// warn nothing, nothing reaches the operator, a round past the limit sends
/// nothing more, and the review passing takes the warning, and a letter not
/// sent yet, away.
#[test]
fn the_review_round_at_the_limit_failing_tells_the_conductor_once_how_to_settle_it() {
    use crate::missions::WarningKind;
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Fix the bug"}),
    )
    .unwrap();
    command(&mut runtime, "sender", criteria_plan()).unwrap();
    command(&mut runtime, "sender", json!({"op": "start"})).unwrap();
    with_worker_and_reviewer(&mut runtime);
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "fix", "patch": {"status": "working", "agent_id": "agent-2", "reviewer": "agent-3"}}),
    )
    .unwrap();
    let now = crate::runtime::unix_milliseconds();
    let review = |runtime: &mut Runtime, pass: bool, head: &str| {
        let mut record = record_of(
            "fix",
            "review",
            json!({"evidence": format!("on {head}"), "commit": head}),
        );
        record["pass"] = json!(pass);
        command(runtime, "reviewer", record).unwrap();
        runtime.drive_mission_health(now);
    };
    let rounds = |runtime: &Runtime| {
        let shown = runtime.mission_view_of("mission-1").unwrap();
        shown.nodes[0]
            .review_rounds
            .as_ref()
            .map(|rounds| (rounds.line.clone(), rounds.rounds, rounds.limit))
    };
    assert_eq!(rounds(&runtime), None);
    review(&mut runtime, false, "a1b2c3d4e5f6");
    // A second answer on the same head is the same round.
    review(&mut runtime, true, "a1b2c3d4e5f6");
    review(&mut runtime, false, "a1b2c3d4e5f6");
    assert_eq!(rounds(&runtime), Some(("review".into(), 1, 3)));
    review(&mut runtime, false, "b2c3d4e5f6a1");
    assert_eq!(warnings_of(&runtime), (vec![], vec![]));
    review(&mut runtime, false, "c3d4e5f6a1b2");
    assert_eq!(rounds(&runtime), Some(("review".into(), 3, 3)));
    let (kinds, letters) = warnings_of(&runtime);
    assert_eq!(kinds, [WarningKind::ReviewFails]);
    assert_eq!(letters.len(), 1, "{letters:?}");
    let mission = runtime.missions.book.get("mission-1").unwrap();
    let wake = mission
        .wakes
        .iter()
        .find(|wake| wake.event == crate::missions::WakeEvent::Warning)
        .unwrap();
    let body = super::super::missions::wake_body(mission, wake);
    assert!(body.len() <= 700, "one cell shows it whole: {body}");
    // The longest node key, a long title and an earlier worker's rounds
    // still fit the cell (mission-112 review O3).
    let mut long = mission.clone();
    long.blueprint.title = "t".repeat(160);
    let key = "k".repeat(40);
    long.nodes[0].key.clone_from(&key);
    for line in long.nodes[0]
        .criteria
        .iter_mut()
        .filter(|line| line.key == "review")
    {
        line.rounds = 103;
        line.budget_from = 100;
    }
    let mut far = wake.clone();
    far.node.clone_from(&key);
    let longest = super::super::missions::wake_body(&long, &far);
    assert!(
        longest.len() <= 700 && longest.contains("(2) a serious one back in the same area"),
        "{} bytes: {longest}",
        longest.len()
    );
    for words in [
        "hit its review round limit",
        "review failed round 3 of 3",
        "no checker wakes until you choose",
        "without the operator",
        "fixes just the serious ones here",
        "the rest become a follow-up node",
        "hide mission skip fix review --follow-up <node>",
        "fresh worker on another model",
        "a handover and a do-not-retry list",
        "(3) a fresh worker failing here too: `hide mission decide`",
    ] {
        assert!(body.contains(words), "{words:?} in {body}");
    }
    let shown = runtime.mission_view_of("mission-1").unwrap();
    assert_eq!(shown.nodes[0].warnings.len(), 1);
    // It is no attention: the operator is never asked by it.
    assert!(shown.nodes[0].attention.is_none());
    assert_eq!(shown.safety_net, None);
    // The same plan applied again keeps the review line, so the rounds and
    // the warning stand, with no second letter.
    command(&mut runtime, "sender", criteria_plan()).unwrap();
    runtime.drive_mission_health(now);
    assert_eq!(
        warnings_of(&runtime),
        (vec![WarningKind::ReviewFails], letters.clone()),
        "a replan keeps the warning"
    );
    review(&mut runtime, false, "d4e5f6a1b2c3");
    assert_eq!(rounds(&runtime), Some(("review".into(), 4, 3)));
    assert_eq!(
        warnings_of(&runtime).1,
        letters,
        "the same warning, one letter"
    );
    review(&mut runtime, true, "d4e5f6a1b2c3");
    assert_eq!(warnings_of(&runtime), (vec![], vec![]));
}

/// A second `codex` reviewer, `reviewer2` (`agent-4`), beside the pair
/// `with_worker_and_reviewer` registers.
fn with_second_reviewer(runtime: &mut Runtime) {
    let panes = &mut runtime.snapshot.navigator.workspaces[0].checkouts[0].tabs[0].panes;
    let mut pane = panes
        .iter()
        .find(|pane| pane.id == "reviewer")
        .unwrap()
        .clone();
    pane.id = "reviewer2".into();
    panes.push(pane);
    let payload: SessionSnapshotPayload = serde_json::from_value(json!({"agents":[
        {"id":"sender","pane_id":"sender","agent":"codex","agent_status":"working","state_change_seq":2,"lineage_session":"sender-session"},
        {"id":"recipient","pane_id":"recipient","agent":"codex","agent_status":"working","state_change_seq":2,"lineage_session":"recipient-session"},
        {"id":"reviewer","pane_id":"reviewer","agent":"codex","agent_status":"working","state_change_seq":2,"lineage_session":"reviewer-session"},
        {"id":"reviewer2","pane_id":"reviewer2","agent":"codex","agent_status":"working","state_change_seq":1,"lineage_session":"reviewer2-session"},
    ]}))
    .unwrap();
    runtime.observe_delivery_laid(crate::node::TEST_NODE, &payload, None, None);
    let mut ledger = (**runtime.delivery_ledger.as_ref().unwrap()).clone();
    let mut second = ledger
        .agents
        .iter()
        .find(|record| record.id == "agent-3")
        .unwrap()
        .clone();
    second.id = "agent-4".into();
    second.name = Some("reviewer2".into());
    second.session = "reviewer2-session".into();
    second.instance = "reviewer2".into();
    second.pane = "reviewer2".into();
    second.actor.pane_id = "reviewer2".into();
    second.actor.name = "reviewer2".into();
    second.actor.session = Some("reviewer2-session".into());
    ledger.agents.push(second);
    runtime.delivery_ledger = Ok(Arc::new(ledger));
}

/// A mission whose node `fix` is worked by `agent-2` and whose review line
/// asks three `codex` checkers by rule `all`, with `reviewer` (`agent-3`)
/// bound to the first slot and, when `second`, `reviewer2` (`agent-4`) to
/// the next; the third slot is never taken, as in mission-35.
fn three_slot_review(second: bool) -> Fixture {
    let fixture = conducting();
    {
        let mut runtime = fixture.runtime.lock().unwrap();
        command(
            &mut runtime,
            "sender",
            json!({"op": "create", "title": "Fix the bug"}),
        )
        .unwrap();
        let slot = json!({"agent": "codex", "model": "gpt-6-astra"});
        let by = json!([slot, slot, slot]);
        command(
            &mut runtime,
            "sender",
            json!({"op": "plan", "plan": {"nodes": [
                {"key": "fix", "title": "Fix it", "kind": "change", "delivery": "pr",
                 "criteria": ["the parser keeps v1 files"],
                 "checks": [{"as": "review", "rule": "all", "by": by}]},
            ]}}),
        )
        .unwrap();
        command(&mut runtime, "sender", json!({"op": "start"})).unwrap();
        with_worker_and_reviewer(&mut runtime);
        with_second_reviewer(&mut runtime);
        command(
            &mut runtime,
            "sender",
            json!({"op": "node", "node": "fix", "patch": {"status": "working", "agent_id": "agent-2", "reviewer": "agent-3"}}),
        )
        .unwrap();
        if second {
            command(
                &mut runtime,
                "sender",
                json!({"op": "node", "node": "fix", "patch": {"reviewer": "agent-4"}}),
            )
            .unwrap();
        }
    }
    fixture
}

/// The state of node `fix`'s review line.
fn review_state(runtime: &Runtime) -> CriterionState {
    runtime.missions.book.missions[0].nodes[0]
        .criteria
        .iter()
        .find(|line| line.key == "review")
        .unwrap()
        .state
}

/// with-hide/hide-private#655 c1: a review line asking three checkers by
/// rule `all`, with one bound, is decided by that one; the slots nobody took
/// do not hold the line open, and the line opens no sooner than a checker is
/// bound.
#[test]
fn a_review_line_is_decided_by_the_checkers_bound_not_the_empty_slots() {
    let fixture = three_slot_review(false);
    let mut runtime = fixture.runtime.lock().unwrap();
    assert_eq!(review_state(&runtime), CriterionState::Open);
    command(
        &mut runtime,
        "reviewer",
        record_of("fix", "review", json!({"commit": HEAD})),
    )
    .unwrap();
    assert_eq!(review_state(&runtime), CriterionState::Pass);
    // The same slot failing is a failure of the line, not an open one.
    let mut fail = record_of(
        "fix",
        "review",
        json!({"commit": HEAD, "evidence": "broken"}),
    );
    fail["pass"] = json!(false);
    command(&mut runtime, "reviewer", fail).unwrap();
    assert_eq!(review_state(&runtime), CriterionState::Fail);
}

/// with-hide/hide-private#655 c2: a first review failing a head and a second
/// reviewer passing the next head leaves the line passed, whichever slot
/// each took; a second answer on the same head leaves the failure standing.
#[test]
fn a_pass_on_a_new_head_replaces_the_failure_of_an_older_head() {
    let fixture = three_slot_review(true);
    let mut runtime = fixture.runtime.lock().unwrap();
    let newer = "b2c3d4e5f60718293a4b5c6d7e8f9012345678a1";
    let mut fail = record_of(
        "fix",
        "review",
        json!({"commit": HEAD, "evidence": "broken"}),
    );
    fail["pass"] = json!(false);
    command(&mut runtime, "reviewer", fail).unwrap();
    assert_eq!(review_state(&runtime), CriterionState::Fail);
    // Another reviewer passing the same head cannot clear the failure.
    command(
        &mut runtime,
        "reviewer2",
        record_of("fix", "review", json!({"commit": HEAD})),
    )
    .unwrap();
    assert_eq!(review_state(&runtime), CriterionState::Fail);
    // The worker pushes; the second reviewer reads the new head and passes
    // it. The first reviewer's failure is of the head before.
    command(
        &mut runtime,
        "reviewer2",
        record_of(
            "fix",
            "review",
            json!({"commit": newer, "evidence": "fixed"}),
        ),
    )
    .unwrap();
    assert_eq!(review_state(&runtime), CriterionState::Pass);
    assert_eq!(
        runtime.missions.book.missions[0].nodes[0]
            .criteria
            .iter()
            .find(|line| line.key == "review")
            .unwrap()
            .rounds,
        2,
        "each head the reviewers answered is a round"
    );
}

/// with-hide/hide-private#655 review: a checker's answer is for the head it
/// names, never one guessed from the pull request when it is recorded, so a
/// review of a node with a pull request is refused without `--commit`, and one
/// of a node without a pull request needs none.
#[test]
fn a_review_of_a_node_with_a_pull_request_names_its_commit() {
    let fixture = three_slot_review(false);
    let mut runtime = fixture.runtime.lock().unwrap();
    let plain = record_of("fix", "review", json!({}));
    command(&mut runtime, "reviewer", plain.clone()).unwrap();
    assert_eq!(review_state(&runtime), CriterionState::Pass);
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "fix", "patch": {"pr": 7}}),
    )
    .unwrap();
    let mut fail = record_of("fix", "review", json!({"evidence": "broken"}));
    fail["pass"] = json!(false);
    assert_eq!(
        command(&mut runtime, "reviewer", fail).unwrap_err(),
        "mission_commit_required"
    );
    assert_eq!(
        review_state(&runtime),
        CriterionState::Pass,
        "a refused answer changes nothing"
    );
    let mut fail = record_of(
        "fix",
        "review",
        json!({"commit": HEAD, "evidence": "broken"}),
    );
    fail["pass"] = json!(false);
    command(&mut runtime, "reviewer", fail).unwrap();
    assert_eq!(review_state(&runtime), CriterionState::Fail);
}

/// with-hide/hide-private#655 review: a checker the Conductor binds after the
/// line passed opens it again, and the node is not done until that checker
/// answers.
#[test]
fn a_checker_bound_after_the_review_passed_keeps_the_node_from_done() {
    let fixture = three_slot_review(false);
    let mut runtime = fixture.runtime.lock().unwrap();
    command(
        &mut runtime,
        "reviewer",
        record_of("fix", "review", json!({})),
    )
    .unwrap();
    assert_eq!(review_state(&runtime), CriterionState::Pass);
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "fix", "patch": {"reviewer": "agent-4"}}),
    )
    .unwrap();
    assert_eq!(review_state(&runtime), CriterionState::Open);
    let shown = runtime.mission_view_of("mission-1").unwrap();
    let line = shown.nodes[0]
        .criteria
        .iter()
        .find(|line| line.key == "review")
        .unwrap();
    assert_eq!(
        line.tally.map(|tally| (tally.passed, tally.total)),
        Some((1, 2))
    );
}

/// with-hide/hide-private#552 review: a warning raised while the
/// Conductor's letters are full stands untold, and the evaluation after the
/// queue has room tells it, once.
#[test]
fn a_warning_raised_while_the_letters_are_full_is_told_once_there_is_room() {
    use crate::missions::{PENDING_WAKE_LIMIT, PendingWake, WakeEvent, WarningKind};
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Fix the bug"}),
    )
    .unwrap();
    command(&mut runtime, "sender", criteria_plan()).unwrap();
    command(&mut runtime, "sender", json!({"op": "start"})).unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "fix", "patch": {"status": "working"}}),
    )
    .unwrap();
    let minute = 60_000;
    let worked = crate::runtime::unix_milliseconds() - 120 * minute;
    let mission = runtime.missions.book.get_mut("mission-1").unwrap();
    mission.nodes[0].worked_at_unix_ms = Some(worked);
    // Its review failed at the round limit.
    let review = mission.nodes[0]
        .criteria
        .iter_mut()
        .find(|line| line.key == "review")
        .unwrap();
    review.rounds = 3;
    review.state = crate::mission_criteria::CriterionState::Fail;
    mission.wakes = (0..PENDING_WAKE_LIMIT)
        .map(|at| PendingWake {
            seq: at as u64 + 1,
            node: format!("docs-{at}"),
            pr: None,
            repo: None,
            event: WakeEvent::NewHead,
            head: None,
            to: None,
            reason: None,
            why: None,
            action: None,
            warning: None,
            ci: None,
            line: None,
            key: Some(format!("filler:{at}")),
            since_unix_ms: None,
            notified: false,
            opened_seq: None,
            round: None,
            owed: Vec::new(),
            handed_back: None,
        })
        .collect();
    runtime.warn_missions(worked + 90 * minute);
    assert_eq!(
        warnings_of(&runtime),
        (vec![WarningKind::ReviewFails], vec![])
    );
    let fix = |runtime: &Runtime| runtime.missions.book.get("mission-1").unwrap().nodes[0].clone();
    assert_eq!(fix(&runtime).warnings[0].told_unix_ms, None);
    runtime
        .missions
        .book
        .get_mut("mission-1")
        .unwrap()
        .wakes
        .clear();
    assert!(runtime.warn_missions(worked + 91 * minute));
    let (_, letters) = warnings_of(&runtime);
    assert_eq!(letters.len(), 1, "told once there is room");
    assert_eq!(
        fix(&runtime).warnings[0].told_unix_ms,
        Some(worked + 91 * minute)
    );
    assert!(!runtime.warn_missions(worked + 92 * minute));
    runtime
        .missions
        .book
        .get_mut("mission-1")
        .unwrap()
        .wakes
        .clear();
    assert!(!runtime.warn_missions(worked + 93 * minute));
    assert_eq!(warnings_of(&runtime).1, Vec::<String>::new(), "told once");
}

/// PRD letters-missions-simplify D-32, B32: a change at work that GitHub
/// shows no push of for hours warns its Conductor nothing, and its letters
/// say nothing of pushes.
#[test]
fn a_change_without_a_push_for_hours_warns_nothing() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    running_criteria_mission(&mut runtime);
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "fix", "patch": {"status": "working"}}),
    )
    .unwrap();
    let minute = 60_000;
    let worked = crate::runtime::unix_milliseconds() - 600 * minute;
    runtime.missions.book.get_mut("mission-1").unwrap().nodes[0].worked_at_unix_ms = Some(worked);
    runtime.warn_missions(worked);
    runtime.warn_missions(worked + 90 * minute);
    runtime.warn_missions(worked + 600 * minute);
    assert_eq!(warnings_of(&runtime), (vec![], vec![]));
}

/// with-hide/hide-private#552 c1: `show <node>` answers that node's view
/// alone with its worker's newest letters, newest first, and refuses a node
/// the plan does not have; without a node it answers the whole mission as
/// before.
#[test]
fn show_of_a_node_answers_its_view_and_its_workers_newest_letters() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Fix the bug"}),
    )
    .unwrap();
    command(&mut runtime, "sender", criteria_plan()).unwrap();
    command(&mut runtime, "sender", json!({"op": "start"})).unwrap();
    with_worker_and_reviewer(&mut runtime);
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "fix", "patch": {"status": "working", "agent_id": "agent-2"}}),
    )
    .unwrap();
    let actor = |pane: &str| runtime.delivery_observations[pane].actor.clone();
    let (conductor, worker, reviewer) = (actor("sender"), actor("recipient"), actor("reviewer"));
    let mut ledger = (*runtime.delivery_state().unwrap()).clone();
    for (n, (from, to)) in [
        (&conductor, &worker),
        (&worker, &conductor),
        (&conductor, &reviewer),
        (&worker, &conductor),
        (&conductor, &worker),
        (&worker, &conductor),
        (&conductor, &worker),
    ]
    .into_iter()
    .enumerate()
    {
        crate::delivery::mailbox::send(
            &mut ledger,
            from,
            to,
            &format!("letter-{n}"),
            &format!("letter {n}\nmore of it"),
            "progress",
            None,
            1_000 + n as u64,
        )
        .unwrap();
    }
    runtime.publish_delivery(Arc::new(ledger), true);

    let (whole, _) = command(&mut runtime, "sender", json!({"op": "show"})).unwrap();
    assert_eq!(whole["mission"]["nodes"].as_array().unwrap().len(), 2);
    let (shown, changed) =
        command(&mut runtime, "sender", json!({"op": "show", "node": "fix"})).unwrap();
    assert!(!changed);
    assert_eq!(shown["mission_id"], "mission-1");
    assert_eq!(shown["node"]["key"], "fix");
    assert_eq!(shown["node"], whole["mission"]["nodes"][0]);
    let lines: Vec<&str> = shown["letters"]
        .as_array()
        .unwrap()
        .iter()
        .map(|letter| letter["line"].as_str().unwrap())
        .collect();
    // The reviewer's letter is not the worker's; five at most, newest first.
    assert_eq!(
        lines,
        ["letter 6", "letter 5", "letter 4", "letter 3", "letter 1"]
    );
    assert_eq!(shown["letters"][0]["from"], "sender");
    assert_eq!(
        command(
            &mut runtime,
            "sender",
            json!({"op": "show", "node": "nope"})
        )
        .unwrap_err(),
        "mission_node_unknown"
    );
}

/// with-hide/hide-private#552: a node a book from before push times kept,
/// whose pull request GitHub shows at the head Hide already read, starts its
/// push clock on the first read rather than counting its quiet from when it
/// started work.
#[test]
fn a_node_from_before_push_times_starts_its_clock_on_the_next_read() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Fix the bug"}),
    )
    .unwrap();
    command(&mut runtime, "sender", criteria_plan()).unwrap();
    command(&mut runtime, "sender", json!({"op": "start"})).unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "fix", "patch": {"status": "working", "pr": 7}}),
    )
    .unwrap();
    let open = github(vec![pull(7, "a1", PullRequestBadge::Open, None)], false);
    runtime.note_mission_pulls(crate::node::TEST_NODE, &open);
    fn node(runtime: &mut Runtime) -> &mut NodeState {
        &mut runtime.missions.book.get_mut("mission-1").unwrap().nodes[0]
    }
    assert!(node(&mut runtime).pushed_at_unix_ms.is_some());
    // As a book written before the field reads.
    node(&mut runtime).pushed_at_unix_ms = None;
    let before = crate::runtime::unix_milliseconds();
    runtime.note_mission_pulls(crate::node::TEST_NODE, &open);
    assert!(
        node(&mut runtime)
            .pushed_at_unix_ms
            .is_some_and(|at| at >= before)
    );
}

/// The `pane` agent row Hide shows, `status` as the engine reports it, under
/// the screen's name `shown` (a device's pane under its full address).
fn shown_row(pane: &str, shown: &str, status: &str) -> crate::model::SidebarAgentSnapshot {
    let payload: SessionSnapshotPayload = serde_json::from_value(json!({"agents": [
        {"pane_id": pane, "workspace_id": "w1", "tab_id": "w1:t1", "terminal_id": format!("t-{pane}"),
         "revision": 1, "focused": false, "agent_status": status, "agent": "codex",
         "name": pane, "cwd": PROJECT, "state_change_seq": 1},
    ]}))
    .unwrap();
    let mut row = crate::sidebar::project_agents(payload).agents.remove(0);
    row.pane_id = shown.into();
    row
}

/// with-hide/hide-private#679: a node worked, or checked, from a device
/// names its pane by the full address its agent row has, which the map's
/// 터미널 button finds and opens; the same node worked here keeps the
/// engine's own id.
#[test]
fn a_device_workers_node_names_the_pane_its_agent_row_has() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    running_criteria_mission(&mut runtime);
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "fix", "patch": {"status": "working", "agent_id": "agent-2"}}),
    )
    .unwrap();
    assert_eq!(
        node_view(&runtime, "fix").pane_id.as_deref(),
        Some("recipient")
    );

    let (far, record) = far_agent("agent-9", "w2:p0");
    register(&mut runtime, record);
    let (checker, record) = far_agent("agent-10", "w2:p1");
    register(&mut runtime, record);
    connect_with_repository(&mut runtime, Vec::new());
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "fix", "patch": {"status": "working", "agent_id": "agent-9", "reviewer": "agent-10"}}),
    )
    .unwrap();
    runtime.snapshot.status.remote[0]
        .session
        .as_mut()
        .unwrap()
        .agents = vec![
        shown_row("w2:p0", &far.pane_id, "working"),
        shown_row("w2:p1", &checker.pane_id, "working"),
    ];
    let view = node_view(&runtime, "fix");
    assert_eq!(view.pane_id.as_deref(), Some("remote:mini:pane:w2:p0"));
    assert_eq!(view.machine.as_deref(), Some(DEVICE));
    assert_eq!(
        runtime
            .agent_row(view.pane_id.as_deref().unwrap())
            .map(|row| row.pane_id.as_str()),
        Some(far.pane_id.as_str()),
        "the address finds the worker's row"
    );
    let reviewer = view
        .criteria
        .iter()
        .flat_map(|line| &line.checkers)
        .find(|checker| checker.agent_id.as_deref() == Some("agent-10"))
        .unwrap();
    assert_eq!(reviewer.pane_id.as_deref(), Some("remote:mini:pane:w2:p1"));
    assert_eq!(
        view.work,
        Some(crate::runtime::missions::NodeWork::Working),
        "a device worker's work is read from its row there"
    );
    // A device that dropped keeps its last rows; they no longer say what its
    // worker does, so the card says nothing rather than the last word.
    runtime.snapshot.status.remote[0].state = "not_connected".into();
    let view = node_view(&runtime, "fix");
    assert_eq!(view.work, None, "a worker on a device that does not answer");
    assert_eq!(view.pane_id.as_deref(), Some("remote:mini:pane:w2:p0"));
}

/// with-hide/hide-private#680: a node in progress says whether its worker
/// works now: working while its row works, waiting on what the node waits
/// on while the row rests, no worker once its registration ended or with
/// none bound, and nothing at all while Hide cannot see its row; a node not
/// in progress says nothing.
#[test]
fn a_node_in_progress_says_whether_its_worker_works_waits_or_is_gone() {
    use crate::missions::WaitingOn;
    use crate::runtime::missions::NodeWork;
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    running_criteria_mission(&mut runtime);
    assert_eq!(node_view(&runtime, "fix").work, None, "a planned node");
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "fix", "patch": {"status": "working"}}),
    )
    .unwrap();
    assert_eq!(
        node_view(&runtime, "fix").work,
        Some(NodeWork::NoWorker {
            since_unix_ms: None
        }),
        "no warning judgment has seen it yet"
    );
    runtime.warn_missions(STOPPED_SINCE);
    runtime.warn_missions(STOPPED_SINCE + 3 * MINUTE);
    assert_eq!(
        node_view(&runtime, "fix").work,
        Some(NodeWork::NoWorker {
            since_unix_ms: Some(STOPPED_SINCE)
        }),
        "timed from the first judgment that saw it, not the latest"
    );
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "fix", "patch": {"status": "working", "agent_id": "agent-2", "reviewer": "agent-3"}}),
    )
    .unwrap();
    assert_eq!(node_view(&runtime, "fix").work, None, "no row to read");

    runtime.snapshot.navigator.agents = vec![shown_row("recipient", "recipient", "working")];
    assert_eq!(node_view(&runtime, "fix").work, Some(NodeWork::Working));

    runtime.snapshot.navigator.agents = vec![shown_row("recipient", "recipient", "idle")];
    assert_eq!(
        node_view(&runtime, "fix").work,
        Some(NodeWork::Waiting {
            on: WaitingOn::Worker
        })
    );
    command(&mut runtime, "recipient", record_of("fix", "c1", json!({}))).unwrap();
    command(
        &mut runtime,
        "recipient",
        record_of("fix", "check", json!({"commit": HEAD})),
    )
    .unwrap();
    assert_eq!(
        node_view(&runtime, "fix").work,
        Some(NodeWork::Waiting {
            on: WaitingOn::Review
        }),
        "a resting worker whose node waits on its review"
    );

    let mut ledger = (*runtime.delivery_state().unwrap()).clone();
    ledger
        .agents
        .iter_mut()
        .find(|record| record.id == "agent-2")
        .unwrap()
        .ended = true;
    runtime.delivery_ledger = Ok(Arc::new(ledger));
    runtime.warn_missions(STOPPED_SINCE + 10 * MINUTE);
    assert_eq!(
        node_view(&runtime, "fix").work,
        Some(NodeWork::NoWorker {
            since_unix_ms: Some(STOPPED_SINCE + 10 * MINUTE)
        }),
        "a worker that ended is timed from the judgment that saw it gone"
    );
}

/// hide-private docs/missions.md, A stopped worker: a worker an API error
/// stopped is sent on its way by Hide, through the doorbell's status ring,
/// 30 s after the refusal and 90 s after the next, its cell gone once it
/// works again; a third refusal in the window is its Conductor's stop,
/// warned at five minutes as any stop. A usage limit is never resumed.
#[test]
fn a_worker_an_api_error_stopped_is_sent_on_twice_before_its_stop_is_its_conductors() {
    use crate::agent_hooks::facts::TurnRefused;
    use crate::missions::{StopCause, WarningKind};
    use hide_node_link::panes::{HookRefusal, RefusalKind};
    const LINE: &str = "API Error: The response stopped arriving";
    const GO_ON: &str = "Carry on with the work that was cut off.";
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    running_criteria_mission(&mut runtime);
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "fix", "patch": {"status": "working", "agent_id": "agent-2"}}),
    )
    .unwrap();
    let session = runtime.delivery_observations["recipient"]
        .actor
        .session
        .clone();
    let row = |refused: Option<(RefusalKind, u64)>| {
        let mut row = shown_row("recipient", "recipient", "idle");
        row.lineage_session = session.clone();
        row.changed_at_unix_ms = Some(STOPPED_SINCE);
        row.refused = refused.map(|(kind, at_unix_ms)| TurnRefused {
            refusal: HookRefusal {
                kind,
                line: LINE.into(),
            },
            at_unix_ms,
        });
        row
    };
    let mut working = row(None);
    working.set_activity("working");
    working.turn.phase = crate::model::TurnPhase::Working;
    // What the doorbell would ring the worker for now, each marked rung as
    // the bell marks it, so only a new episode rings again.
    let rings = |runtime: &mut Runtime| -> Vec<String> {
        let due: Vec<_> = runtime
            .status_rings_due()
            .into_iter()
            .filter(|ring| ring.recipient == "agent-2")
            .collect();
        for ring in &due {
            runtime.status_rung(ring);
        }
        due.into_iter().map(|ring| ring.line).collect()
    };

    let first = STOPPED_SINCE;
    runtime.snapshot.navigator.agents = vec![row(Some((RefusalKind::Error, first)))];
    runtime.warn_missions(first);
    runtime.warn_missions(first + 29_000);
    assert!(rings(&mut runtime).is_empty(), "not before 30 s");
    runtime.warn_missions(first + 30_000);
    assert_eq!(rings(&mut runtime), [GO_ON]);
    runtime.warn_missions(first + 31_000);
    assert!(rings(&mut runtime).is_empty(), "rung once per refusal");

    runtime.snapshot.navigator.agents = vec![working.clone()];
    runtime.warn_missions(first + 40_000);
    let second = first + MINUTE;
    runtime.snapshot.navigator.agents = vec![row(Some((RefusalKind::Error, second)))];
    runtime.warn_missions(second + 89_000);
    assert!(rings(&mut runtime).is_empty(), "the second waits 90 s");
    runtime.warn_missions(second + 90_000);
    assert_eq!(rings(&mut runtime), [GO_ON], "a new refusal rings again");

    // A third refusal in the window is the Conductor's, as any stop is.
    runtime.snapshot.navigator.agents = vec![working];
    runtime.warn_missions(second + 100_000);
    let third = second + 2 * MINUTE;
    runtime.snapshot.navigator.agents = vec![row(Some((RefusalKind::Error, third)))];
    runtime.warn_missions(third);
    runtime.warn_missions(third + 4 * MINUTE);
    assert!(rings(&mut runtime).is_empty(), "two resumes at most");
    assert!(warnings_of(&runtime).0.is_empty());
    runtime.warn_missions(third + 5 * MINUTE);
    let mission = runtime.missions.book.get("mission-1").unwrap();
    let warning = &mission
        .nodes()
        .find(|node| node.key == "fix")
        .unwrap()
        .warnings;
    assert_eq!(
        warning
            .iter()
            .map(|warning| (warning.kind, warning.cause.clone()))
            .collect::<Vec<_>>(),
        [(
            WarningKind::Stopped,
            Some(StopCause::Error { line: LINE.into() })
        )]
    );

    // A usage limit waits for its reset or its Conductor, never a resume.
    let limit = third + 30 * MINUTE;
    runtime.snapshot.navigator.agents = vec![row(Some((RefusalKind::Limit, limit)))];
    runtime.warn_missions(limit);
    runtime.warn_missions(limit + 2 * MINUTE);
    assert!(rings(&mut runtime).is_empty(), "a limit is not resumed");
}

/// When the `fix` node's worker (`agent-2`, the `recipient` pane) rests in
/// `stopped_case`: the start of the fixtures' clock, so every time is after
/// the node went to work.
const STOPPED_SINCE: u64 = 4_000_000_000_000;
const MINUTE: u64 = 60_000;

/// The `fix` node at work with `agent-2` for 100 minutes with no push,
/// whose own row rests since `STOPPED_SINCE` as `shape` leaves it, after
/// `setup`; with `stood_first`, the plain stop is warned at five minutes
/// before `shape` and `setup` change it. What the node carries once the
/// minute decision ran `after` later: its warnings with their letters'
/// bodies, its `work` on the map, and whether the worker's watch reads it
/// as waiting.
struct StoppedCase {
    warnings: Vec<crate::missions::NodeWarning>,
    letters: Vec<String>,
    /// The Conductor's cells about the node: one at most (D-24).
    cells: usize,
    work: Option<crate::runtime::missions::NodeWork>,
    watch_waits: bool,
}

fn stopped_case(
    shape: impl FnOnce(&mut crate::model::SidebarAgentSnapshot),
    setup: impl FnOnce(&mut Runtime),
    after: u64,
    stood_first: bool,
) -> StoppedCase {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    running_criteria_mission(&mut runtime);
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "fix", "patch": {"status": "working", "agent_id": "agent-2"}}),
    )
    .unwrap();
    // At work with no push long enough that the quiet would warn too.
    runtime.missions.book.get_mut("mission-1").unwrap().nodes[0].worked_at_unix_ms =
        Some(STOPPED_SINCE - 100 * MINUTE);
    let worker = runtime.delivery_observations["recipient"].actor.clone();
    let mut row = shown_row("recipient", "recipient", "idle");
    row.lineage_session = worker.session.clone();
    row.changed_at_unix_ms = Some(STOPPED_SINCE);
    // A warning judgment sees the stop as it lands, as the minute decision
    // after it does.
    runtime.snapshot.navigator.agents = vec![row.clone()];
    runtime.warn_missions(STOPPED_SINCE);
    if stood_first {
        runtime.warn_missions(STOPPED_SINCE + 5 * MINUTE);
        assert_eq!(
            warnings_of(&runtime).0,
            [crate::missions::WarningKind::Stopped],
            "the plain stop warns first"
        );
    }
    shape(&mut row);
    runtime.snapshot.navigator.agents = vec![row];
    setup(&mut runtime);
    runtime.warn_missions(STOPPED_SINCE + after);
    let mission = runtime.missions.book.get("mission-1").unwrap();
    let node = mission.nodes().find(|node| node.key == "fix").unwrap();
    StoppedCase {
        warnings: node.warnings.clone(),
        letters: mission
            .wakes
            .iter()
            .filter(|wake| wake.event == crate::missions::WakeEvent::Warning)
            .map(|wake| super::super::missions::wake_body(mission, wake))
            .collect(),
        cells: mission
            .wakes
            .iter()
            .filter(|wake| wake.node == "fix" && wake.standing())
            .count(),
        work: node_view(&runtime, "fix").work,
        watch_waits: runtime.mission_worker_waits(&worker),
    }
}

/// A letter from the worker (`recipient`) to the Conductor of `kind`, or
/// from the Conductor to the worker with `to_worker`, written `at`.
fn worker_letter(runtime: &mut Runtime, kind: &str, to_worker: bool, at: u64) {
    let conductor = runtime
        .missions
        .book
        .get("mission-1")
        .unwrap()
        .conductor
        .actor
        .clone();
    let worker = runtime.delivery_observations["recipient"].actor.clone();
    let (from, to) = if to_worker {
        (conductor, worker)
    } else {
        (worker, conductor)
    };
    let mut ledger = (*runtime.delivery_state().unwrap()).clone();
    let intent = format!("{kind}-{}", ledger.next_id);
    crate::delivery::mailbox::send(&mut ledger, &from, &to, &intent, "words", kind, None, at)
        .unwrap();
    runtime.delivery_ledger = Ok(Arc::new(ledger));
}

/// hide-private docs/missions.md, A stopped worker (mission-56 c1): a node
/// at work whose worker's program runs, whose turn ended and which waits on
/// nothing warns its Conductor once, five minutes on, with why the turn
/// ended when the agent's hook said, and the map draws it stopped with that
/// cause and since when; every wait such a worker can be in stays unwarned
/// and keeps the node's work as it was. Each row is judged twice: as the
/// worker first stands so, and as a stop already warned turns into it,
/// where a wait takes the warning and its unsent letter away and a stop
/// keeps its one warning.
#[test]
fn a_worker_stopped_with_nothing_to_wait_on_warns_its_conductor_once_with_why() {
    use crate::agent_hooks::facts::TurnRefused;
    use crate::missions::{StopCause, WarningKind};
    use crate::model::AgentWait;
    use crate::runtime::missions::NodeWork;
    use hide_node_link::panes::{HookRefusal, RefusalKind};
    type Shape = Box<dyn Fn(&mut crate::model::SidebarAgentSnapshot)>;
    type Setup = Box<dyn Fn(&mut Runtime)>;
    let refused = |kind: RefusalKind, line: &str| {
        let line = line.to_owned();
        Box::new(move |row: &mut crate::model::SidebarAgentSnapshot| {
            // The turn ended when the hook said; the engine last moved
            // before it, as a screen waiting for a limit's reset does.
            row.changed_at_unix_ms = Some(STOPPED_SINCE - 30 * MINUTE);
            row.refused = Some(TurnRefused {
                refusal: HookRefusal {
                    kind,
                    line: line.clone(),
                },
                at_unix_ms: STOPPED_SINCE,
            });
        }) as Shape
    };
    let same: Shape = Box::new(|_| {});
    let nothing: Setup = Box::new(|_| {});
    let limit = "You've hit your limit · resets 4pm (Asia/Seoul)";
    let error = "API Error: 500 Internal server error";
    // What each row stands in, and the cause it warns with (`None` for a
    // row that warns nothing).
    let stopped = |cause| Some(cause);
    let rows: Vec<(&str, Shape, Setup, Option<Option<StopCause>>)> = vec![
        (
            "a turn that ended with no report",
            same,
            nothing,
            stopped(None),
        ),
        (
            "a turn a usage limit refused",
            refused(RefusalKind::Limit, limit),
            Box::new(|_| {}),
            stopped(Some(StopCause::Limit { line: limit.into() })),
        ),
        (
            "a turn an API error refused",
            refused(RefusalKind::Error, error),
            Box::new(|_| {}),
            stopped(Some(StopCause::Error { line: error.into() })),
        ),
        (
            "a report its Conductor answered with more work",
            Box::new(|_| {}),
            Box::new(|runtime| {
                worker_letter(runtime, "report", false, STOPPED_SINCE - 2 * MINUTE);
                worker_letter(runtime, "request", true, STOPPED_SINCE - MINUTE);
            }),
            stopped(None),
        ),
        (
            "a pull request whose CI failed",
            Box::new(|_| {}),
            Box::new(|runtime| {
                command(
                    runtime,
                    "sender",
                    json!({"op": "node", "node": "fix", "patch": {"pr": 7}}),
                )
                .unwrap();
                let answer = checked(7, "c3", PullRequestChecks::Failed, &["verify"]);
                runtime.note_mission_pulls(crate::node::TEST_NODE, &answer);
                runtime.github = answer;
            }),
            stopped(None),
        ),
        (
            // The Conductor's move still owed on the stop, not a wait.
            "the raise its own warning became",
            Box::new(|_| {}),
            Box::new(|runtime| {
                let mission = runtime.missions.book.get_mut("mission-1").unwrap();
                mission.nodes[0].attention = Some(crate::missions::Attention {
                    reason: crate::missions::AttentionReason::WarningStood,
                    pr: None,
                    repo: None,
                    agent: None,
                    key: 1,
                    since_unix_ms: STOPPED_SINCE + 35 * MINUTE,
                    notified: false,
                });
            }),
            stopped(None),
        ),
        (
            "an agent at work",
            Box::new(|row| {
                row.set_activity("working");
                row.turn.phase = crate::model::TurnPhase::Working;
            }),
            Box::new(|_| {}),
            None,
        ),
        (
            "a question to the operator",
            Box::new(|row| row.demand = "question".into()),
            Box::new(|_| {}),
            None,
        ),
        (
            "an approval the engine holds",
            Box::new(|row| {
                row.demand = "approval".into();
                row.blocked = true;
            }),
            Box::new(|_| {}),
            None,
        ),
        (
            "a child at work",
            Box::new(|row| row.wait = Some(AgentWait::Children)),
            Box::new(|_| {}),
            None,
        ),
        (
            "a background task",
            Box::new(|row| row.wait = Some(AgentWait::Background)),
            Box::new(|_| {}),
            None,
        ),
        (
            "a reply not made yet",
            Box::new(|row| row.wait = Some(AgentWait::Reply)),
            Box::new(|_| {}),
            None,
        ),
        (
            "checks it printed",
            Box::new(|row| row.wait = Some(AgentWait::Checks)),
            Box::new(|_| {}),
            None,
        ),
        (
            "the person's turn it declared",
            Box::new(|row| {
                row.declared_human_turn = Some(crate::model::DeclaredHumanTurn {
                    id: "human-1".into(),
                    kind: crate::coordination::human_turn::HumanKind::Auth,
                    place: "GitHub".into(),
                    device: None,
                    since_unix_ms: STOPPED_SINCE,
                });
            }),
            Box::new(|_| {}),
            None,
        ),
        (
            "another session in its pane",
            Box::new(|row| row.lineage_session = Some("another-session".into())),
            Box::new(|_| {}),
            None,
        ),
        (
            "a letter it waits an answer to",
            Box::new(|_| {}),
            Box::new(|runtime| worker_letter(runtime, "request", false, STOPPED_SINCE)),
            None,
        ),
        (
            "its report to its Conductor",
            Box::new(|_| {}),
            Box::new(|runtime| worker_letter(runtime, "report", false, STOPPED_SINCE)),
            None,
        ),
        (
            "a pull request waiting on CI",
            Box::new(|_| {}),
            Box::new(|runtime| {
                command(
                    runtime,
                    "sender",
                    json!({"op": "node", "node": "fix", "patch": {"pr": 7}}),
                )
                .unwrap();
                let answer = checked(7, "c3", PullRequestChecks::Pending, &[]);
                runtime.note_mission_pulls(crate::node::TEST_NODE, &answer);
                runtime.github = answer;
            }),
            None,
        ),
        (
            "the Conductor's question about the node",
            Box::new(|_| {}),
            Box::new(|runtime| {
                command(
                    runtime,
                    "sender",
                    json!({"op": "decide", "line": "Ship it?", "node": "fix"}),
                )
                .unwrap();
            }),
            None,
        ),
        (
            "a delay on the mission",
            Box::new(|_| {}),
            Box::new(|runtime| {
                command(
                    runtime,
                    "sender",
                    json!({"op": "delay", "line": "limit", "for_minutes": 30}),
                )
                .unwrap();
            }),
            None,
        ),
        (
            "a raise on the node",
            Box::new(|_| {}),
            Box::new(|runtime| {
                let mission = runtime.missions.book.get_mut("mission-1").unwrap();
                mission.nodes[0].attention = Some(crate::missions::Attention {
                    reason: crate::missions::AttentionReason::WorkerEnded,
                    pr: None,
                    repo: None,
                    agent: None,
                    key: 1,
                    since_unix_ms: STOPPED_SINCE,
                    notified: false,
                });
            }),
            None,
        ),
    ];
    // Every row is judged before the test fails, so a rule taken out shows
    // each row it was holding.
    let mut wrong = Vec::new();
    for (name, shape, setup, expected) in &rows {
        // Already warned, then turned into the row: a stop keeps its one
        // warning, and the node's one cell tells it or a newer fact (a
        // failed CI); a wait takes both away.
        let case = stopped_case(shape, setup, 6 * MINUTE, true);
        let kinds: Vec<_> = case.warnings.iter().map(|warning| warning.kind).collect();
        let stop_letters = case
            .letters
            .iter()
            .filter(|letter| letter.contains("has a worker that has stood stopped"))
            .count();
        let holds = match expected {
            Some(_) => {
                kinds == [WarningKind::Stopped]
                    && case.cells == 1
                    && case.letters.len() <= 1
                    && matches!(case.work, Some(NodeWork::Stopped { .. }))
            }
            None => !kinds.contains(&WarningKind::Stopped) && stop_letters == 0,
        };
        if !holds {
            wrong.push(format!(
                "{name}, warned first: {kinds:?} {:?} {:?}",
                case.work, case.letters
            ));
        }
    }
    for (name, shape, setup, expected) in rows {
        let case = stopped_case(shape, setup, 5 * MINUTE, false);
        let kinds: Vec<_> = case.warnings.iter().map(|warning| warning.kind).collect();
        let holds = match expected {
            Some(cause) => {
                let why = match &cause {
                    Some(StopCause::Limit { line }) => format!("on a usage limit: \"{line}\""),
                    Some(StopCause::Error { line }) => format!("on an API error: \"{line}\""),
                    None => "with no report and no error".to_owned(),
                };
                // The quiet of 100 minutes warns nothing beside it.
                kinds == [WarningKind::Stopped]
                    && case.warnings[0].from_unix_ms == STOPPED_SINCE
                    && case.warnings[0].cause == cause
                    && case.letters.len() == 1
                    && case.letters[0].contains("stood stopped 5 minutes")
                    && case.letters[0].contains(&why)
                    && case.work
                        == Some(NodeWork::Stopped {
                            cause,
                            since_unix_ms: STOPPED_SINCE,
                        })
                    // Its watch sends no second letter.
                    && case.watch_waits
            }
            None => {
                !kinds.contains(&WarningKind::Stopped)
                    && !matches!(case.work, Some(NodeWork::Stopped { .. }))
            }
        };
        if !holds {
            wrong.push(format!(
                "{name}: {kinds:?} {:?} {:?}",
                case.work, case.letters
            ));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
    let early = stopped_case(|_| {}, |_| {}, 5 * MINUTE - 1, false);
    assert!(
        early
            .warnings
            .iter()
            .all(|warning| warning.kind != WarningKind::Stopped),
        "not before five minutes"
    );
    assert!(
        matches!(early.work, Some(NodeWork::Stopped { .. })),
        "the map draws it stopped at once"
    );
}

/// mission-56 c1: the stopped warning is told once while the worker stands
/// stopped and goes once the worker is at work again, so the next stop is a
/// new one.
#[test]
fn a_stopped_workers_warning_is_told_once_and_goes_when_it_works_again() {
    use crate::missions::WarningKind;
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    running_criteria_mission(&mut runtime);
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "fix", "patch": {"status": "working", "agent_id": "agent-2"}}),
    )
    .unwrap();
    runtime.missions.book.get_mut("mission-1").unwrap().nodes[0].worked_at_unix_ms =
        Some(STOPPED_SINCE - MINUTE);
    let worker = runtime.delivery_observations["recipient"].actor.clone();
    let mut row = shown_row("recipient", "recipient", "idle");
    row.lineage_session = worker.session.clone();
    row.changed_at_unix_ms = Some(STOPPED_SINCE);
    runtime.snapshot.navigator.agents = vec![row.clone()];
    // The first sight of a stop warns nothing yet but redraws the map.
    assert!(runtime.warn_missions(STOPPED_SINCE));
    assert_eq!(warnings_of(&runtime), (vec![], vec![]));
    assert!(!runtime.warn_missions(STOPPED_SINCE + 4 * MINUTE));
    assert!(runtime.warn_missions(STOPPED_SINCE + 5 * MINUTE));
    assert!(!runtime.warn_missions(STOPPED_SINCE + 40 * MINUTE));
    let (kinds, letters) = warnings_of(&runtime);
    assert_eq!(kinds, [WarningKind::Stopped]);
    assert_eq!(letters.len(), 1, "told once");
    row.set_activity("working");
    row.turn.phase = crate::model::TurnPhase::Working;
    runtime.snapshot.navigator.agents = vec![row.clone()];
    assert!(runtime.warn_missions(STOPPED_SINCE + 41 * MINUTE));
    assert_eq!(warnings_of(&runtime), (vec![], vec![]), "back at work");
    assert!(!runtime.mission_worker_waits(&worker));
    row.set_activity("stopped");
    row.turn.phase = crate::model::TurnPhase::Resting;
    row.changed_at_unix_ms = Some(STOPPED_SINCE + 42 * MINUTE);
    runtime.snapshot.navigator.agents = vec![row];
    assert!(runtime.warn_missions(STOPPED_SINCE + 42 * MINUTE));
    assert_eq!(warnings_of(&runtime), (vec![], vec![]));
    assert!(!runtime.warn_missions(STOPPED_SINCE + 46 * MINUTE));
    assert!(runtime.warn_missions(STOPPED_SINCE + 47 * MINUTE));
    assert_eq!(
        warnings_of(&runtime).0,
        [WarningKind::Stopped],
        "a new stop"
    );
}

/// PRD letters-missions-simplify D-07, B22: a delay its Conductor sets
/// takes a stopped worker's warning away and none rises while it holds,
/// however long the worker stands stopped; once the delay ends, the stop is
/// timed again from then and warns five minutes on, once.
#[test]
fn a_delay_takes_a_stop_warning_away_and_the_stop_counts_again_from_its_end() {
    use crate::missions::WarningKind;
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    running_criteria_mission(&mut runtime);
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "fix", "patch": {"status": "working", "agent_id": "agent-2"}}),
    )
    .unwrap();
    let worker = runtime.delivery_observations["recipient"].actor.clone();
    let mut row = shown_row("recipient", "recipient", "idle");
    row.lineage_session = worker.session.clone();
    row.changed_at_unix_ms = Some(STOPPED_SINCE);
    runtime.snapshot.navigator.agents = vec![row];
    runtime.warn_missions(STOPPED_SINCE);
    assert!(runtime.warn_missions(STOPPED_SINCE + 5 * MINUTE));
    assert_eq!(warnings_of(&runtime).0, [WarningKind::Stopped]);

    command(
        &mut runtime,
        "sender",
        json!({"op": "delay", "line": "usage", "for_minutes": 60}),
    )
    .unwrap();
    // The delay takes the standing warning off at once, before any
    // judgment (review of with-hide/hide#2750, S2).
    assert_eq!(
        warnings_of(&runtime),
        (vec![], vec![]),
        "taken off when set"
    );
    // Its end on the stop's clock, as a delay set then would have it.
    let until = STOPPED_SINCE + 60 * MINUTE;
    runtime
        .missions
        .book
        .get_mut("mission-1")
        .unwrap()
        .delay_until_unix_ms = Some(until);
    assert!(!runtime.warn_missions(STOPPED_SINCE + 6 * MINUTE));
    assert_eq!(warnings_of(&runtime), (vec![], vec![]), "none rises");
    runtime.warn_missions(until - MINUTE);
    assert_eq!(warnings_of(&runtime).0, []);

    assert!(runtime.stall_missions(until));
    runtime.warn_missions(until);
    runtime.warn_missions(until + 5 * MINUTE - 1);
    assert_eq!(
        warnings_of(&runtime).0,
        [],
        "timed from the end of the wait"
    );
    assert!(runtime.warn_missions(until + 5 * MINUTE));
    let (kinds, letters) = warnings_of(&runtime);
    assert_eq!(kinds, [WarningKind::Stopped]);
    assert_eq!(letters.len(), 1, "{letters:?}");
}

/// Review of with-hide/hide#2750 (S2): a delay set and cleared between two
/// warning judgments still counts a worker's stop again from then: the
/// stop seen before it is not reused, so it warns five minutes after the
/// second judgment, not at once.
#[test]
fn a_delay_set_and_cleared_between_judgments_counts_the_stop_again() {
    use crate::missions::WarningKind;
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    running_criteria_mission(&mut runtime);
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "fix", "patch": {"status": "working", "agent_id": "agent-2"}}),
    )
    .unwrap();
    let worker = runtime.delivery_observations["recipient"].actor.clone();
    let mut row = shown_row("recipient", "recipient", "idle");
    row.lineage_session = worker.session.clone();
    row.changed_at_unix_ms = Some(STOPPED_SINCE);
    runtime.snapshot.navigator.agents = vec![row];
    runtime.warn_missions(STOPPED_SINCE);
    for line in [
        json!({"op": "delay", "line": "usage", "for_minutes": 60}),
        json!({"op": "delay", "line": null}),
    ] {
        command(&mut runtime, "sender", line).unwrap();
    }
    runtime.warn_missions(STOPPED_SINCE + 2 * MINUTE);
    runtime.warn_missions(STOPPED_SINCE + 5 * MINUTE);
    assert_eq!(
        warnings_of(&runtime).0,
        [],
        "not timed from before the wait"
    );
    assert!(runtime.warn_missions(STOPPED_SINCE + 7 * MINUTE));
    assert_eq!(warnings_of(&runtime).0, [WarningKind::Stopped]);
}

/// Review of with-hide/hide#2750 (S2): a hold set and lifted on another
/// node leaves a worker's stop where it was: only the held node's clocks
/// start again, so the stop still warns five minutes after it was seen.
#[test]
fn a_hold_on_another_node_keeps_a_workers_stop_time() {
    use crate::missions::WarningKind;
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    running_criteria_mission(&mut runtime);
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "fix", "patch": {"status": "working", "agent_id": "agent-2"}}),
    )
    .unwrap();
    let worker = runtime.delivery_observations["recipient"].actor.clone();
    let mut row = shown_row("recipient", "recipient", "idle");
    row.lineage_session = worker.session.clone();
    row.changed_at_unix_ms = Some(STOPPED_SINCE);
    runtime.snapshot.navigator.agents = vec![row];
    runtime.warn_missions(STOPPED_SINCE);
    for patch in [
        json!({"hold": {"why": "tonight", "for_minutes": 30}}),
        json!({"hold": null}),
    ] {
        command(
            &mut runtime,
            "sender",
            json!({"op": "node", "node": "docs", "patch": patch}),
        )
        .unwrap();
    }
    assert!(runtime.warn_missions(STOPPED_SINCE + 5 * MINUTE));
    assert_eq!(warnings_of(&runtime).0, [WarningKind::Stopped]);
}

/// Operator decision 2026-12-24: a hold on a node at work holds its merge
/// alone, so its worker's stop keeps its time and is warned of all the same.
#[test]
fn a_hold_on_a_node_at_work_still_warns_that_its_worker_stopped() {
    use crate::missions::WarningKind;
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    running_criteria_mission(&mut runtime);
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "fix", "patch": {"status": "working", "agent_id": "agent-2"}}),
    )
    .unwrap();
    runtime.snapshot.navigator.agents = vec![resting_row(&runtime, "recipient")];
    runtime.warn_missions(STOPPED_SINCE);
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "fix", "patch": {"hold": {"why": "after the release", "for_minutes": 1440}}}),
    )
    .unwrap();
    assert!(runtime.warn_missions(STOPPED_SINCE + 5 * MINUTE));
    assert_eq!(warnings_of(&runtime).0, [WarningKind::Stopped]);
}

/// The row of `pane`'s registered agent at rest with nothing of its own left.
fn resting_row(runtime: &Runtime, pane: &str) -> crate::model::SidebarAgentSnapshot {
    let mut row = shown_row(pane, pane, "idle");
    row.lineage_session = runtime.delivery_observations[pane].actor.session.clone();
    row.changed_at_unix_ms = Some(STOPPED_SINCE);
    row
}

/// PRD letters-missions-simplify D-07, B21: a mission's delay and a node's
/// hold read as one wait on each node they hold, why and until when: the
/// delay on every node not done or dropped, a node's own hold before it;
/// a closed mission's nodes wait on nothing.
#[test]
fn a_delay_and_a_hold_read_as_one_wait_on_each_node_they_hold() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Fix the bug"}),
    )
    .unwrap();
    command(&mut runtime, "sender", criteria_plan()).unwrap();
    command(&mut runtime, "sender", json!({"op": "start"})).unwrap();
    let wait = |runtime: &Runtime, key: &str| {
        node_view(runtime, key)
            .wait
            .map(|wait| (wait.why, wait.until_unix_ms, wait.mission))
    };
    assert_eq!(
        (wait(&runtime, "fix"), wait(&runtime, "docs")),
        (None, None)
    );
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "docs", "patch": {"hold": {"why": "tonight", "for_minutes": 30}}}),
    )
    .unwrap();
    let held = runtime.missions.book.get("mission-1").unwrap().nodes[1]
        .hold
        .clone()
        .unwrap()
        .until_unix_ms;
    assert_eq!(wait(&runtime, "fix"), None);
    assert_eq!(
        wait(&runtime, "docs"),
        Some(("tonight".into(), held, false))
    );
    command(
        &mut runtime,
        "sender",
        json!({"op": "delay", "line": "disk", "for_minutes": 60}),
    )
    .unwrap();
    let until = runtime
        .missions
        .book
        .get("mission-1")
        .unwrap()
        .delay_until_unix_ms
        .unwrap();
    assert_eq!(wait(&runtime, "fix"), Some(("disk".into(), until, true)));
    assert_eq!(
        wait(&runtime, "docs"),
        Some(("tonight".into(), held, false)),
        "its own hold says why it waits"
    );
    runtime.missions.book.get_mut("mission-1").unwrap().nodes[0].status =
        crate::missions::NodeStatus::Done;
    assert_eq!(wait(&runtime, "fix"), None, "a done node waits on nothing");
    runtime.missions.book.get_mut("mission-1").unwrap().status =
        crate::missions::MissionStatus::Cancelled;
    assert_eq!(wait(&runtime, "docs"), None);
}

/// mission-60: a stop is timed from the first judgment that saw it, never
/// from its row's last change. A long turn's end lands while the row still
/// holds the turn's start, and a Conductor's request ends the excuse its
/// worker's report gave while the row holds the time before the report;
/// both were warned at once, as "ended 62 minutes ago" and "11 minutes ago".
/// Each is warned five minutes after it was first seen, and the judgment
/// that first sees it announces it, so the map draws it from then.
#[test]
fn a_stop_is_warned_five_minutes_after_a_judgment_first_saw_it() {
    use crate::missions::WarningKind;
    use crate::runtime::missions::NodeWork;
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    running_criteria_mission(&mut runtime);
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "fix", "patch": {"status": "working", "agent_id": "agent-2"}}),
    )
    .unwrap();
    runtime.missions.book.get_mut("mission-1").unwrap().nodes[0].worked_at_unix_ms =
        Some(STOPPED_SINCE - MINUTE);
    let worker = runtime.delivery_observations["recipient"].actor.clone();
    let from = |runtime: &Runtime| {
        let mission = runtime.missions.book.get("mission-1").unwrap();
        mission.nodes[0]
            .warnings
            .iter()
            .map(|warning| (warning.kind, warning.from_unix_ms))
            .collect::<Vec<_>>()
    };

    // An hour's turn ends; its row last changed as the turn started.
    let mut row = shown_row("recipient", "recipient", "idle");
    row.lineage_session = worker.session.clone();
    row.changed_at_unix_ms = Some(STOPPED_SINCE - 60 * MINUTE);
    runtime.snapshot.navigator.agents = vec![row.clone()];
    assert!(
        runtime.warn_missions(STOPPED_SINCE),
        "the first sight of the stop redraws the map"
    );
    assert_eq!(from(&runtime), [], "no warning as the turn ends");
    assert!(matches!(
        node_view(&runtime, "fix").work,
        Some(NodeWork::Stopped {
            since_unix_ms: STOPPED_SINCE,
            ..
        })
    ));
    assert!(!runtime.warn_missions(STOPPED_SINCE + 4 * MINUTE));
    assert!(runtime.warn_missions(STOPPED_SINCE + 5 * MINUTE));
    assert_eq!(from(&runtime), [(WarningKind::Stopped, STOPPED_SINCE)]);

    // It works, reports and rests; the Conductor answers with a request.
    row.set_activity("working");
    row.turn.phase = crate::model::TurnPhase::Working;
    runtime.snapshot.navigator.agents = vec![row.clone()];
    assert!(runtime.warn_missions(STOPPED_SINCE + 10 * MINUTE));
    assert_eq!(from(&runtime), [], "back at work");
    row.set_activity("stopped");
    row.turn.phase = crate::model::TurnPhase::Resting;
    row.changed_at_unix_ms = Some(STOPPED_SINCE + 11 * MINUTE);
    runtime.snapshot.navigator.agents = vec![row];
    worker_letter(&mut runtime, "report", false, STOPPED_SINCE + 11 * MINUTE);
    assert!(!runtime.warn_missions(STOPPED_SINCE + 11 * MINUTE));
    let asked = STOPPED_SINCE + 30 * MINUTE;
    worker_letter(&mut runtime, "request", true, asked);
    assert!(runtime.warn_missions(asked), "the request's stop is seen");
    assert_eq!(from(&runtime), [], "no warning as the request lands");
    assert!(!runtime.warn_missions(asked + 4 * MINUTE));
    assert!(runtime.warn_missions(asked + 5 * MINUTE));
    assert_eq!(from(&runtime), [(WarningKind::Stopped, asked)]);
}

/// The missions are drawn again when a row they read moves, and only then:
/// an agent outside every mission changing its turn leaves the digest the
/// views are kept by as it was, while the worker's row, or its device
/// dropping, changes it (review of with-hide/hide#2211).
#[test]
fn only_a_missions_own_rows_redraw_its_views() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    running_criteria_mission(&mut runtime);
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "fix", "patch": {"status": "working", "agent_id": "agent-2"}}),
    )
    .unwrap();
    let digest = |runtime: &Runtime| {
        let ledger = runtime.delivery_state().unwrap();
        runtime.rows_and_holds_digest(Some(&ledger))
    };
    runtime.snapshot.navigator.agents = vec![
        shown_row("recipient", "recipient", "working"),
        shown_row("elsewhere", "elsewhere", "working"),
    ];
    let before = digest(&runtime);
    runtime.snapshot.navigator.agents[1] = shown_row("elsewhere", "elsewhere", "idle");
    assert_eq!(digest(&runtime), before, "a row no mission holds");
    runtime.snapshot.navigator.agents[0] = shown_row("recipient", "recipient", "idle");
    assert_ne!(digest(&runtime), before, "the worker's own row");
}

/// `runtime`'s letter from the `recipient` pane to the Conductor, written
/// `ago` before now; its id.
fn conductor_letter(runtime: &mut Runtime, ago: u64) -> String {
    let conductor = runtime
        .missions
        .book
        .get("mission-1")
        .unwrap()
        .conductor
        .actor
        .clone();
    let from = runtime.delivery_observations["recipient"].actor.clone();
    let mut ledger = (*runtime.delivery_state().unwrap()).clone();
    let intent = format!("report-{}", ledger.next_id);
    let letter = crate::delivery::mailbox::send(
        &mut ledger,
        &from,
        &conductor,
        &intent,
        "Done with the fix",
        "report",
        None,
        crate::delivery::worker::now() - ago,
    )
    .unwrap();
    runtime.delivery_ledger = Ok(Arc::new(ledger));
    letter.id
}

/// with-hide/hide-private#678: letters to a running mission's Conductor
/// that the doorbell holds for something only the operator can lift, for
/// two minutes or more, are counted on the mission with what to do (an
/// approval named first); a hold that ends on its own, a pane Hide cannot
/// reach (PRD letters-missions-simplify B14) and a letter held for less
/// than two minutes are not, a delivered letter leaves the count, the line
/// going with the last, and one that ended with no recipient never joins.
#[test]
fn a_conductors_held_letters_show_on_its_mission_until_they_are_delivered() {
    use crate::delivery::doorbell::Hold;
    use crate::delivery::held::HeldFor;
    const MINUTE: u64 = 60_000;
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    running_criteria_mission(&mut runtime);
    let held = |runtime: &Runtime| {
        runtime
            .mission_view_of("mission-1")
            .unwrap()
            .conductor_letters
            .map(|held| (held.count, held.reason))
    };
    let draft = conductor_letter(&mut runtime, 5 * MINUTE);
    let quiet = conductor_letter(&mut runtime, 5 * MINUTE);
    let fresh = conductor_letter(&mut runtime, MINUTE);
    runtime.delivery_holds.letters = [
        (draft.clone(), Hold::Draft),
        (quiet, Hold::Quiet),
        (fresh.clone(), Hold::Absent),
    ]
    .into();
    let view = runtime.mission_view_of("mission-1").unwrap();
    assert_eq!(
        view.conductor_letters.map(|held| (held.count, held.reason)),
        Some((1, HeldFor::Draft))
    );
    // Mission-126 A1: the held letters are the mission's ask, on its one
    // row, and a worker raised only because its own letter is held there is
    // said by them, not again.
    use crate::runtime::mission_asks::MissionAskKind;
    assert_eq!(
        mission_turn(&mut runtime),
        (vec!["mission-1".to_owned()], vec![MissionAskKind::Letters])
    );
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "fix", "patch": {"status": "working", "agent_id": "agent-2"}}),
    )
    .unwrap();
    let mut worker = conductor_row();
    worker.pane_id = "recipient".into();
    worker.escalation = Some(crate::agent_state::escalation::Escalation {
        cause: crate::agent_state::escalation::Cause::Draft,
        letter_id: Some(draft.clone()),
        since_unix_ms: Some(1),
    });
    runtime.snapshot.navigator.agents = vec![conductor_row(), worker];
    assert_eq!(mission_turn(&mut runtime).1, [MissionAskKind::Letters]);
    runtime.snapshot.navigator.agents.clear();

    let unreachable = conductor_letter(&mut runtime, 3 * MINUTE);
    runtime
        .delivery_holds
        .letters
        .insert(unreachable, Hold::Absent);
    assert_eq!(
        held(&runtime),
        Some((1, HeldFor::Draft)),
        "a pane Hide cannot reach is Hide's to settle"
    );
    let gone = conductor_letter(&mut runtime, 3 * MINUTE);
    runtime
        .delivery_holds
        .letters
        .insert(gone.clone(), Hold::Blocked);
    let shown = runtime
        .mission_view_of("mission-1")
        .unwrap()
        .conductor_letters
        .unwrap();
    assert_eq!(
        (shown.count, shown.reason),
        (2, HeldFor::Approval),
        "an approval is named before a draft"
    );
    assert!(shown.since_unix_ms <= crate::delivery::worker::now() - 5 * MINUTE);

    let mut ledger = (*runtime.delivery_state().unwrap()).clone();
    for letter in &mut ledger.letters {
        if letter.id == gone || letter.id == draft {
            letter.state = crate::delivery::ledger::State::Acknowledged;
        }
    }
    runtime.delivery_ledger = Ok(Arc::new(ledger));
    assert_eq!(held(&runtime), None, "delivered letters leave");
    assert!(runtime.delivery_holds.letters.contains_key(&fresh));
    assert_eq!(
        mission_turn(&mut runtime),
        (vec![], vec![]),
        "and so does the ask"
    );

    // A letter that ended with no recipient asks nothing of the operator:
    // it went to a Conductor that is gone, and only its sender sees it
    // (D-05).
    let lost = conductor_letter(&mut runtime, 0);
    let mut ledger = (*runtime.delivery_state().unwrap()).clone();
    ledger
        .letters
        .iter_mut()
        .find(|letter| letter.id == lost)
        .unwrap()
        .state = crate::delivery::ledger::State::NoRecipient;
    runtime.delivery_ledger = Ok(Arc::new(ledger));
    assert_eq!(held(&runtime), None);
}

/// Operator decision 2026-11-14: an agent's letter to an open mission's
/// Conductor goes as `--now` with no flag from its sender, so the Conductor
/// takes it at its next tool call while it works; the same letter to an
/// agent that conducts nothing waits its five minutes of work.
#[test]
fn letters_and_replies_to_an_open_missions_conductor_go_now() {
    let fixture = conducting();
    let run = |pane: &str, command: crate::delivery::Command| {
        let mut guard = fixture.runtime.lock().unwrap();
        let context = authority(&guard.delivery_observations[pane].actor).context;
        let prepared = guard
            .prepare_delivery(crate::node::TEST_NODE, pane, &context, None, command)
            .unwrap();
        drop(guard);
        prepared.run(std::time::Duration::from_secs(10)).unwrap()
    };
    let send = |target: &str, intent: &str, kind: &str| crate::delivery::Command::Send {
        target: target.into(),
        intent: intent.into(),
        body: "Done with the fix".into(),
        kind: kind.into(),
        now: false,
        force: false,
    };
    // The worker's report, and its reply to the Conductor's question.
    let report = |intent: &str| run("recipient", send("sender", intent, "report"));
    let reply = |intent: &str| {
        let asked = run(
            "sender",
            send("recipient", &format!("{intent}-ask"), "request"),
        );
        run(
            "recipient",
            crate::delivery::Command::Reply {
                id: asked["id"].as_str().unwrap().into(),
                intent: intent.into(),
                body: "Yes".into(),
                now: false,
            },
        )
    };
    assert_eq!(report("before")["immediate"], false, "no mission yet");
    assert_eq!(reply("before-reply")["immediate"], false, "no mission yet");
    command(
        &mut fixture.runtime.lock().unwrap(),
        "sender",
        json!({"op": "create", "title": "Fix the bug"}),
    )
    .unwrap();
    assert_eq!(report("during")["immediate"], true);
    assert_eq!(reply("during-reply")["immediate"], true);
}

/// A mission of one direct change (no pull request) whose worker recorded
/// both lines at `HEAD` and finished it there.
fn finished_direct_node(runtime: &mut Runtime) {
    command(
        runtime,
        "sender",
        json!({"op": "create", "title": "Fix the bug"}),
    )
    .unwrap();
    command(
        runtime,
        "sender",
        json!({"op": "plan", "plan": {"check": "cargo test", "nodes": [
            {"key": "fix", "title": "Fix it", "kind": "change", "delivery": "direct",
             "criteria": ["it works"]},
        ]}}),
    )
    .unwrap();
    command(runtime, "sender", json!({"op": "start"})).unwrap();
    with_worker_and_reviewer(runtime);
    checkout_at(runtime, HEAD);
    command(
        runtime,
        "sender",
        json!({"op": "node", "node": "fix", "patch": {"status": "working", "agent_id": "agent-2"}}),
    )
    .unwrap();
    command(runtime, "recipient", record_of("fix", "c1", json!({}))).unwrap();
    command(
        runtime,
        "recipient",
        record_of("fix", "check", json!({"commit": HEAD})),
    )
    .unwrap();
    command(
        runtime,
        "sender",
        json!({"op": "node", "node": "fix", "patch": {"status": "done"}}),
    )
    .unwrap();
}

/// A finished direct node keeps the proof its check gave: the worker then
/// merges into main and the folder moves on, and the mission still closes
/// with no raise, since the node was judged on the commit it finished on.
#[test]
fn a_finished_direct_nodes_check_survives_its_folder_moving() {
    use crate::mission_criteria::CriterionState;
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    finished_direct_node(&mut runtime);
    checkout_at(&mut runtime, OTHER_HEAD);
    assert_eq!(line_state(&runtime, "check"), CriterionState::Pass);
    let now = crate::runtime::unix_milliseconds();
    runtime.drive_mission_health(now);
    let mission = runtime.missions.book.get("mission-1").unwrap();
    assert_ne!(mission.status, MissionStatus::Running);
    assert!(
        mission.nodes().all(|node| node.attention.is_none()),
        "{:?}",
        mission.nodes[0].attention
    );
}

/// The proof frozen at a finish goes with it: a node set working again is
/// judged against its folder, so a check from before asks to be run again.
#[test]
fn a_direct_node_set_working_again_needs_a_fresh_check() {
    use crate::mission_criteria::CriterionState;
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    finished_direct_node(&mut runtime);
    let done_head = |runtime: &Runtime| {
        runtime.missions.book.get("mission-1").unwrap().nodes[0]
            .done_head
            .clone()
    };
    assert_eq!(done_head(&runtime).as_deref(), Some(HEAD));
    checkout_at(&mut runtime, OTHER_HEAD);
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "fix", "patch": {"status": "working"}}),
    )
    .unwrap();
    assert_eq!(done_head(&runtime), None);
    assert_eq!(line_state(&runtime, "check"), CriterionState::Open);
    let refused = command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "fix", "patch": {"status": "done"}}),
    )
    .unwrap_err();
    assert_eq!(
        crate::coordination::split_refusal(&refused),
        ("mission_criteria_unmet", Some("fix: check"))
    );
    // A fresh check on the new commit finishes it again, on that commit.
    command(
        &mut runtime,
        "recipient",
        record_of("fix", "check", json!({"commit": OTHER_HEAD})),
    )
    .unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "fix", "patch": {"status": "done"}}),
    )
    .unwrap();
    assert_eq!(done_head(&runtime).as_deref(), Some(OTHER_HEAD));
}

/// A node finished before the commit was kept has none and is judged
/// against its folder as before; the mission's close is then refused, and
/// the operator's 완료로 닫기 passes the empty line as their own decision
/// and closes it. Drop is not offered, since the work is finished.
#[test]
fn the_operator_closes_a_refused_mission_as_done_passing_the_empty_lines() {
    use crate::mission_criteria::CriterionState;
    use crate::missions::{AttentionReason, OperatorAction};
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    finished_direct_node(&mut runtime);
    runtime.missions.book.get_mut("mission-1").unwrap().nodes[0].done_head = None;
    checkout_at(&mut runtime, OTHER_HEAD);
    assert_eq!(line_state(&runtime, "check"), CriterionState::Open);
    let now = crate::runtime::unix_milliseconds();
    runtime.drive_mission_health(now);
    let node = node_view(&runtime, "fix");
    let attention = node.attention.expect("the refused close is raised");
    assert_eq!(attention.reason, AttentionReason::CloseRefused);
    assert_eq!(attention.unmet_nodes, 1);
    assert!(attention.choices.contains(&OperatorAction::Done));
    assert!(!attention.choices.contains(&OperatorAction::Drop));
    let payload = |action| crate::runtime::mission_health::MissionAttentionPayload {
        mission: "mission-1".into(),
        node: "fix".into(),
        action,
        since_unix_ms: Some(attention.since_unix_ms),
    };
    assert_eq!(
        runtime
            .mission_attention_act(&payload(OperatorAction::Drop), now)
            .unwrap_err(),
        "mission_attention_choice_refused"
    );
    assert!(
        runtime
            .mission_attention_act(&payload(OperatorAction::Done), now)
            .unwrap()
    );
    assert_ne!(mission_status(&runtime), MissionStatus::Running);
    let mission = runtime.missions.book.get("mission-1").unwrap();
    assert!(mission.nodes[0].attention.is_none());
    let check = mission.nodes[0]
        .criteria
        .iter()
        .find(|line| line.key == "check")
        .unwrap();
    assert_eq!(check.state, CriterionState::Skipped);
    assert_eq!(
        check.skip.as_ref().map(|skip| skip.reason.as_str()),
        Some("your decision")
    );
    assert_eq!(
        check.by.as_ref().map(|by| by.role),
        Some(crate::mission_criteria::Role::Operator)
    );
}

/// The same passing check sent again after the folder moved on changes
/// nothing: the proof the node finished on stays, so the line stays passed.
#[test]
fn a_check_sent_again_unchanged_keeps_the_proof_a_node_finished_on() {
    use crate::mission_criteria::CriterionState;
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    finished_direct_node(&mut runtime);
    checkout_at(&mut runtime, OTHER_HEAD);
    command(
        &mut runtime,
        "recipient",
        record_of("fix", "check", json!({"commit": HEAD})),
    )
    .unwrap();
    assert_eq!(line_state(&runtime, "check"), CriterionState::Pass);
    let done_head = runtime.missions.book.get("mission-1").unwrap().nodes[0]
        .done_head
        .clone();
    assert_eq!(done_head.as_deref(), Some(HEAD));
}

/// 완료로 닫기 answers a question about a mission whose every node was
/// finished: once another node works again it is refused and passes nothing,
/// and the next evaluation takes the question and its choices away.
#[test]
fn a_refused_close_is_not_closed_by_the_operator_once_a_node_works_again() {
    use crate::missions::{AttentionReason, NodeStatus, OperatorAction};
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    finished_direct_node(&mut runtime);
    {
        let mission = runtime.missions.book.get_mut("mission-1").unwrap();
        let mut second = mission.nodes[0].clone();
        second.key = "second".into();
        mission.nodes.push(second);
        let mut plan = mission.blueprint.nodes[0].clone();
        plan.key = "second".into();
        mission.blueprint.nodes.push(plan);
        mission.nodes[0].done_head = None;
    }
    checkout_at(&mut runtime, OTHER_HEAD);
    let now = crate::runtime::unix_milliseconds();
    runtime.drive_mission_health(now);
    let attention = node_view(&runtime, "fix").attention.unwrap();
    assert_eq!(attention.reason, AttentionReason::CloseRefused);
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "second", "patch": {"status": "working"}}),
    )
    .unwrap();
    let payload = crate::runtime::mission_health::MissionAttentionPayload {
        mission: "mission-1".into(),
        node: "fix".into(),
        action: OperatorAction::Done,
        since_unix_ms: Some(attention.since_unix_ms),
    };
    assert_eq!(
        runtime.mission_attention_act(&payload, now + 1),
        Err("mission_attention_moved".into())
    );
    let mission = runtime.missions.book.get("mission-1").unwrap();
    assert_eq!(mission.nodes[1].status, NodeStatus::Working);
    assert!(
        mission.nodes[0]
            .criteria
            .iter()
            .all(|line| line.skip.is_none())
    );
    runtime.drive_mission_health(now + 2);
    assert!(node_view(&runtime, "fix").attention.is_none());
}

/// A refused close the evaluation took away because another node worked
/// again is not held back as handled: once that node finishes again and the
/// close is refused again, the question comes back with its own history
/// entry, so the mission is never left running with nothing to answer.
#[test]
fn a_refused_close_is_asked_again_after_a_node_resumed_and_finished() {
    use crate::mission_criteria::CriterionState;
    use crate::missions::AttentionReason;
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    finished_direct_node(&mut runtime);
    {
        let mission = runtime.missions.book.get_mut("mission-1").unwrap();
        let mut second = mission.nodes[0].clone();
        second.key = "second".into();
        mission.nodes.push(second);
        let mut plan = mission.blueprint.nodes[0].clone();
        plan.key = "second".into();
        mission.blueprint.nodes.push(plan);
        mission.nodes[0].done_head = None;
    }
    checkout_at(&mut runtime, OTHER_HEAD);
    let now = crate::runtime::unix_milliseconds();
    runtime.drive_mission_health(now);
    assert_eq!(
        node_view(&runtime, "fix").attention.unwrap().reason,
        AttentionReason::CloseRefused
    );
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "second", "patch": {"status": "working"}}),
    )
    .unwrap();
    runtime.drive_mission_health(now + 1);
    assert!(node_view(&runtime, "fix").attention.is_none());
    command(
        &mut runtime,
        "recipient",
        record_of("second", "check", json!({"commit": OTHER_HEAD})),
    )
    .unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "second", "patch": {"status": "done"}}),
    )
    .unwrap();
    runtime.drive_mission_health(now + 2);
    assert_eq!(mission_status(&runtime), MissionStatus::Running);
    assert_eq!(line_state(&runtime, "check"), CriterionState::Open);
    assert_eq!(
        node_view(&runtime, "fix")
            .attention
            .map(|raise| raise.reason),
        Some(AttentionReason::CloseRefused),
        "the close was refused again, so the choice to close is reachable again"
    );
    let raised = runtime.missions.events["mission-1"]
        .events
        .iter()
        .filter(|event| event.reason == Some(AttentionReason::CloseRefused))
        .filter_map(|event| event.id.clone())
        .collect::<std::collections::BTreeSet<_>>();
    assert_eq!(
        raised.len(),
        2,
        "each question has its own entry: {raised:?}"
    );
}

/// A mission whose one direct node finished on `HEAD` and whose close Hide
/// then tried and was refused, the folder having moved on with the node's
/// `check` line open, as with-hide/hide#2518 began.
fn refused_close(runtime: &mut Runtime, now: u64) {
    finished_direct_node(runtime);
    runtime.missions.book.get_mut("mission-1").unwrap().nodes[0].done_head = None;
    checkout_at(runtime, OTHER_HEAD);
    runtime.drive_mission_health(now);
    assert_eq!(
        node_view(runtime, "fix")
            .attention
            .map(|raise| raise.reason),
        Some(crate::missions::AttentionReason::CloseRefused)
    );
}

/// with-hide/hide#2618: a health pass runs whenever any of its inputs
/// moves, a busy delivery ledger about once a second, and each one logged
/// the refused close again. The close is still judged on every pass, so a
/// fact outside the book and GitHub's answer, the checkout's head, closes
/// it; the refusal is logged once, with its raise.
#[test]
fn a_refused_close_is_logged_once_and_closes_when_its_checkout_head_comes_back() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    let now = crate::runtime::unix_milliseconds();
    let refusals = |logged: &[serde_json::Value]| {
        logged
            .iter()
            .filter(|record| record["kind"] == "mission.hide_close_refused")
            .count()
    };
    let ((), logged) = crate::diagnostics::capture(|| refused_close(&mut runtime, now));
    assert_eq!(refusals(&logged), 1);
    for at in 1..=3 {
        // Another input of the pass moved, as a new delivery ledger does.
        runtime.missions.health_made = Default::default();
        let ((), logged) = crate::diagnostics::capture(|| {
            runtime.drive_mission_health(now + at);
        });
        assert_eq!(refusals(&logged), 0, "pass {at}");
        assert_eq!(mission_status(&runtime), MissionStatus::Running);
    }
    let edits = (runtime.missions.book_edit, runtime.missions.github_edit);
    checkout_at(&mut runtime, HEAD);
    assert_eq!(
        (runtime.missions.book_edit, runtime.missions.github_edit),
        edits,
        "only the checkout moved"
    );
    runtime.missions.health_made = Default::default();
    runtime.drive_mission_health(now + 4);
    assert_ne!(mission_status(&runtime), MissionStatus::Running);
}

/// with-hide/hide#2518: the Conductor skips the line Hide's close was
/// refused on and closes the mission as done itself. The close that passes
/// answers the refused close, whoever makes it, so nothing of it is left on
/// the closed mission: no raise on the node, no safety net, no notice to
/// the operator and no letter still to go to the Conductor.
#[test]
fn the_conductors_close_settles_the_close_hide_was_refused() {
    use crate::missions::WakeEvent;
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    let now = crate::runtime::unix_milliseconds();
    refused_close(&mut runtime, now);
    command(
        &mut runtime,
        "sender",
        json!({"op": "skip", "node": "fix", "line": "check",
               "reason": "checked on the merged head"}),
    )
    .unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "close", "end": "done"}),
    )
    .unwrap();
    assert_eq!(mission_status(&runtime), MissionStatus::Done);
    assert!(node_view(&runtime, "fix").attention.is_none());
    assert_eq!(
        runtime.mission_view_of("mission-1").unwrap().safety_net,
        None
    );
    let mission = runtime.missions.book.get("mission-1").unwrap();
    assert!(
        mission
            .wakes
            .iter()
            .all(|wake| wake.event != WakeEvent::Attention),
        "{:?}",
        mission.wakes
    );
}

/// A book an earlier build saved after its Conductor closed over a refused
/// close (with-hide/hide#2518, 1.2.8) holds the raise on the done mission,
/// where no close or evaluation would take it off again: it reads settled,
/// with no safety net.
#[test]
fn a_refused_close_an_earlier_build_left_on_a_closed_mission_reads_settled() {
    use crate::mission_store::{MissionFiles, MissionStore, Restored};
    let fixture = conducting();
    let state = fixture._root.path().join("earlier-book");
    let mut runtime = fixture.runtime.lock().unwrap();
    let now = crate::runtime::unix_milliseconds();
    refused_close(&mut runtime, now);
    let raised = runtime.missions.book.get("mission-1").unwrap().nodes[0]
        .attention
        .clone();
    command(
        &mut runtime,
        "sender",
        json!({"op": "skip", "node": "fix", "line": "check",
               "reason": "checked on the merged head"}),
    )
    .unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "close", "end": "done"}),
    )
    .unwrap();
    let mut earlier = runtime.missions.book.clone();
    earlier.get_mut("mission-1").unwrap().nodes[0].attention = raised;
    let store = MissionStore::new(&state);
    MissionFiles::new(store.dir().to_owned(), None)
        .write(&earlier, &mut Vec::new())
        .unwrap();
    let Restored::Read(book) = store.restore() else {
        panic!("the folder loads")
    };
    assert!(
        book.get("mission-1").unwrap().nodes[0].attention.is_some(),
        "the folder holds the raise as the earlier build saved it"
    );
    runtime.install_mission_store(store, Restored::Read(book));
    assert_eq!(mission_status(&runtime), MissionStatus::Done);
    assert!(node_view(&runtime, "fix").attention.is_none());
    assert_eq!(
        runtime.mission_view_of("mission-1").unwrap().safety_net,
        None
    );
    drop(runtime.missions.store.take());
}

/// A close that passed ended that closing: once the mission is opened
/// again and its close is refused again, the question is asked again
/// rather than held back as one already answered.
#[test]
fn a_refused_close_is_asked_again_after_its_closed_mission_reopened() {
    use crate::missions::AttentionReason;
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    let now = crate::runtime::unix_milliseconds();
    refused_close(&mut runtime, now);
    command(
        &mut runtime,
        "recipient",
        record_of("fix", "check", json!({"commit": OTHER_HEAD})),
    )
    .unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "close", "end": "done"}),
    )
    .unwrap();
    command(&mut runtime, "sender", json!({"op": "reopen"})).unwrap();
    for status in ["working", "done"] {
        command(
            &mut runtime,
            "sender",
            json!({"op": "node", "node": "fix", "patch": {"status": status}}),
        )
        .unwrap();
    }
    runtime.missions.book.get_mut("mission-1").unwrap().nodes[0].done_head = None;
    checkout_at(&mut runtime, HEAD);
    runtime.drive_mission_health(now + 1);
    assert_eq!(mission_status(&runtime), MissionStatus::Running);
    assert_eq!(
        node_view(&runtime, "fix")
            .attention
            .map(|raise| raise.reason),
        Some(AttentionReason::CloseRefused)
    );
}

/// with-hide/hide#2301, #2302: `show <mission id>` reads that mission, as
/// Hide's own letters tell a Conductor to run it; a node's worker and its
/// checker read their mission without naming it, and the worker sets its
/// own node's pull request, branch and line; anything else, and any other
/// node, stays the Conductor's.
#[test]
fn a_nodes_worker_and_checker_use_the_mission_commands_of_their_own_node() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Fix the bug"}),
    )
    .unwrap();
    command(&mut runtime, "sender", criteria_plan()).unwrap();
    command(&mut runtime, "sender", json!({"op": "start"})).unwrap();
    with_worker_and_reviewer(&mut runtime);
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "fix", "patch": {"status": "working", "agent_id": "agent-2"}}),
    )
    .unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "fix", "patch": {"reviewer": "agent-3"}}),
    )
    .unwrap();

    for pane in ["sender", "recipient", "reviewer"] {
        let (whole, changed) = command(
            &mut runtime,
            pane,
            json!({"op": "show", "node": "mission-1"}),
        )
        .unwrap();
        assert!(!changed);
        assert_eq!(whole["mission"]["id"], "mission-1", "{pane}");
        assert!(whole.get("node").is_none(), "{pane}");
    }
    for pane in ["recipient", "reviewer"] {
        let (mission, _) = command(&mut runtime, pane, json!({"op": "show"})).unwrap();
        assert_eq!(mission["mission"]["id"], "mission-1", "{pane}");
        let (node, _) = command(&mut runtime, pane, json!({"op": "show", "node": "fix"})).unwrap();
        assert_eq!(node["node"]["key"], "fix", "{pane}");
    }

    let (attached, changed) = command(
        &mut runtime,
        "recipient",
        json!({"op": "node", "node": "fix", "patch": {"pr": 9, "branch": "fix/parser", "line": "PR #9 열림"}}),
    )
    .unwrap();
    assert!(changed);
    let fix = &attached["mission"]["nodes"][0];
    assert_eq!(fix["key"], "fix");
    assert_eq!(fix["prs"][0]["number"], 9);
    assert_eq!(fix["branch"], "fix/parser");
    assert_eq!(fix["line"], "PR #9 열림");
    for (pane, node, patch) in [
        ("recipient", "fix", json!({"status": "done"})),
        ("recipient", "fix", json!({"base_pr": 8})),
        ("recipient", "fix", json!({"reviewer": "agent-3"})),
        ("recipient", "docs", json!({"pr": 10})),
        ("reviewer", "fix", json!({"pr": 11})),
    ] {
        assert_eq!(
            command(
                &mut runtime,
                pane,
                json!({"op": "node", "node": node, "patch": patch})
            )
            .unwrap_err(),
            "mission_not_conductor",
            "{pane} {node} {patch}"
        );
    }
    let fix = runtime
        .missions
        .book
        .get("mission-1")
        .unwrap()
        .node("fix")
        .unwrap();
    assert_eq!(fix.prs, [9]);
    assert_eq!(fix.status, NodeStatus::Working);
}

/// A command that names no mission means the open mission the caller
/// conducts, else the one open mission whose node it works or checks: a
/// worker of two open missions is told to name one, and a Conductor whose
/// own mission ended reads the open mission it now works in.
#[test]
fn a_caller_in_two_open_missions_names_the_one_it_means() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    with_worker_and_reviewer(&mut runtime);
    for (conductor, worker) in [("sender", "agent-2"), ("reviewer", "agent-2")] {
        command(
            &mut runtime,
            conductor,
            json!({"op": "create", "title": "Fix the bug"}),
        )
        .unwrap();
        command(&mut runtime, conductor, criteria_plan()).unwrap();
        command(&mut runtime, conductor, json!({"op": "start"})).unwrap();
        command(
            &mut runtime,
            conductor,
            json!({"op": "node", "node": "fix", "patch": {"status": "working", "agent_id": worker}}),
        )
        .unwrap();
    }

    for unnamed in [
        json!({"op": "show"}),
        json!({"op": "show", "node": "fix"}),
        json!({"op": "node", "node": "fix", "patch": {"pr": 9}}),
        record_of("fix", "c1", json!({})),
    ] {
        assert_eq!(
            command(&mut runtime, "recipient", unnamed.clone()).unwrap_err(),
            "mission_ambiguous",
            "{unnamed}"
        );
    }
    let (named, _) = command(
        &mut runtime,
        "recipient",
        json!({"op": "node", "mission": "mission-2", "node": "fix", "patch": {"pr": 9}}),
    )
    .unwrap();
    assert_eq!(named["mission"]["id"], "mission-2");
    assert_eq!(named["mission"]["nodes"][0]["prs"][0]["number"], 9);
    let (shown, _) = command(
        &mut runtime,
        "recipient",
        json!({"op": "show", "mission": "mission-1"}),
    )
    .unwrap();
    assert_eq!(shown["mission"]["id"], "mission-1");
    let (lettered, _) = command(
        &mut runtime,
        "recipient",
        json!({"op": "show", "node": "mission-2"}),
    )
    .unwrap();
    assert_eq!(lettered["mission"]["id"], "mission-2");

    command(
        &mut runtime,
        "reviewer",
        json!({"op": "node", "node": "docs", "patch": {"status": "working", "agent_id": "agent-1"}}),
    )
    .unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "close", "end": "cancelled"}),
    )
    .unwrap();
    let (taken, _) = command(&mut runtime, "sender", json!({"op": "show"})).unwrap();
    assert_eq!(taken["mission"]["id"], "mission-2");
    let (docs, _) = command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "docs", "patch": {"line": "가이드 작성 중"}}),
    )
    .unwrap();
    assert_eq!(docs["mission"]["id"], "mission-2");
    let (worker, _) = command(&mut runtime, "recipient", json!({"op": "show"})).unwrap();
    assert_eq!(worker["mission"]["id"], "mission-2");
}

/// with-hide/hide#2300: a worker's watch reads it as busy while its node
/// waits on someone else, by the rule its quiet warning reads: a pull
/// request merged or waiting on CI, a review or the merge, or the
/// Conductor's question to the operator about the node; a failed CI is the
/// worker's to run again.
#[test]
fn a_mission_workers_watch_is_quiet_while_its_node_waits_on_the_operator() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    fixing_seven(&mut runtime);
    with_worker_and_reviewer(&mut runtime);
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "fix", "patch": {"status": "working", "agent_id": "agent-2"}}),
    )
    .unwrap();
    let worker = runtime.delivery_observations["recipient"].actor.clone();
    let node = crate::node::TEST_NODE;
    let read = |runtime: &mut Runtime, answer: GithubSnapshot| {
        runtime.note_mission_pulls(node, &answer);
        runtime.github = answer;
    };
    read(
        &mut runtime,
        checked(7, "c3", PullRequestChecks::Pending, &[]),
    );
    assert!(runtime.mission_worker_waits(&worker), "CI runs");
    read(
        &mut runtime,
        checked(7, "c3", PullRequestChecks::Failed, &["verify"]),
    );
    assert!(
        !runtime.mission_worker_waits(&worker),
        "a failed CI is the worker's"
    );
    command(
        &mut runtime,
        "sender",
        json!({"op": "decide", "line": "첫 줄 캡처가 괜찮나요?", "why": "화면이 바뀜", "options": ["OK", "고침"], "node": "fix"}),
    )
    .unwrap();
    assert!(
        runtime.mission_worker_waits(&worker),
        "the operator is asked"
    );
    command(
        &mut runtime,
        "sender",
        json!({"op": "decide", "line": null}),
    )
    .unwrap();
    assert!(!runtime.mission_worker_waits(&worker));
    read(
        &mut runtime,
        github(vec![pull(7, "c3", PullRequestBadge::Merged, None)], false),
    );
    assert!(runtime.mission_worker_waits(&worker), "merged");
}

/// A File View opened in the project's checkout, by its id.
fn project_view(runtime: &mut Runtime, path: &str) -> String {
    let key = (crate::node::TEST_NODE.to_owned(), PROJECT.to_owned());
    view_in(runtime, &key, path)
}

/// A File View opened in the checkout `key` names, by its id.
fn view_in(
    runtime: &mut Runtime,
    key: &crate::runtime::workspace_view::WorkspaceKey,
    path: &str,
) -> String {
    runtime
        .change_front_layout(key, |layout, stamp| {
            let display =
                layout.new_display(path, crate::view_layout::DisplayKind::File, None, false);
            let id = display.id.clone();
            let area = layout.active_area().id.clone();
            layout.insert(&area, display, stamp)?;
            Ok((id, true))
        })
        .unwrap()
}

/// What the mission's decision card lists: each View's id and who linked it.
fn decision_views(runtime: &mut Runtime) -> Vec<(String, &'static str)> {
    runtime.refresh_missions();
    runtime.snapshot.missions.items[0]
        .decision_views
        .iter()
        .map(|view| {
            let by = match view.by {
                super::mission_views::LinkedViewBy::Conductor => "conductor",
                super::mission_views::LinkedViewBy::Worker => "worker",
            };
            (view.display_id.clone(), by)
        })
        .collect()
}

/// A decision's closed View opens again from what its link kept, in its
/// checkout, as the View of the agent that had it open, so it is listed in
/// that agent's 볼 것 again and is not raised as new: a page and a diff land
/// at once, and one open already is only brought forward, never a second. A
/// press that names a question that changed, a link recorded before links
/// kept anything, a checkout that is gone, or a file that cannot be read
/// opens nothing, and the row of a press that waits says so rather than
/// leaving it waiting (PRD mission-human-gate D-20).
#[test]
fn a_decisions_closed_view_opens_again_as_its_agents_and_a_press_ends_on_what_opened() {
    use crate::view_layout::{Display, DisplayKind};
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    let dir = tempfile::tempdir().unwrap();
    runtime.workspace_views =
        Some(WorkspaceViewStore::open(dir.path().join("views.json"), Default::default()).0);
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Screens"}),
    )
    .unwrap();
    without_gate(&mut runtime);
    command(&mut runtime, "sender", plan()).unwrap();
    command(&mut runtime, "sender", json!({"op": "start"})).unwrap();
    let key = (crate::node::TEST_NODE.to_owned(), PROJECT.to_owned());
    let agent = crate::view_feedback::Opener {
        device_id: crate::node::TEST_NODE.into(),
        terminal_id: "terminal-7".into(),
        session: Some("session-7".into()),
        resume: None,
        resume_path: None,
        provider: "codex".into(),
        name: "worker".into(),
        profile: None,
        thread: None,
        proved_terminal: None,
    };
    let url = "https://example.test/screens";
    let page = runtime
        .change_front_layout(&key, |layout, stamp| {
            let display = layout.new_browser_display(url, 1);
            let id = display.id.clone();
            let area = layout.active_area().id.clone();
            layout.insert(&area, display, stamp)?;
            Ok((id, true))
        })
        .unwrap();
    let diff_path = "/checkouts/fixture/src/main.rs";
    let diff = runtime
        .change_front_layout(&key, |layout, stamp| {
            let display = layout.new_display(diff_path, DisplayKind::Diff, Some(false), false);
            let id = display.id.clone();
            let area = layout.active_area().id.clone();
            layout.insert(&area, display, stamp)?;
            Ok((id, true))
        })
        .unwrap();
    let file = project_view(&mut runtime, "/checkouts/fixture/missing.md");
    for view in [&page, &diff, &file] {
        runtime.stamp_view_opener(&key, view, Some(agent.clone()));
    }
    command(
        &mut runtime,
        "sender",
        json!({"op": "decide", "line": "Merge the screens?", "show": [page, diff, file]}),
    )
    .unwrap();
    let question = runtime.missions.book.missions[0]
        .question
        .as_ref()
        .unwrap()
        .key;
    let rows = |runtime: &mut Runtime| {
        runtime.refresh_missions();
        runtime.snapshot.missions.items[0].decision_views.clone()
    };
    let row_of = |runtime: &mut Runtime, kind: DisplayKind| {
        rows(runtime).into_iter().find(|row| row.kind == kind)
    };
    let close = |runtime: &mut Runtime, view: &str| {
        runtime
            .change_front_layout(&key, |layout, _| Ok(((), layout.remove(view).is_some())))
            .unwrap();
    };
    let press = |runtime: &mut Runtime, key: u64, view: &str, request: &str| {
        runtime.mission_view_reopen_event(super::events::MissionViewReopenPayload {
            mission: "mission-1".into(),
            key: Some(key),
            node: None,
            view: view.into(),
            request_id: Some(request.into()),
            thread: None,
        });
    };
    let shown = |runtime: &Runtime, kind: DisplayKind, address: &str| -> Vec<Display> {
        runtime
            .front_tray_layout(&key)
            .map(|layout| {
                layout
                    .displays()
                    .filter(|display| {
                        display.kind == kind
                            && (display.url.as_deref() == Some(address) || display.path == address)
                    })
                    .cloned()
                    .collect()
            })
            .unwrap_or_default()
    };
    let token = |runtime: &mut Runtime, kind: DisplayKind| row_of(runtime, kind).unwrap().view;
    let (page_view, diff_view, file_view) = (
        token(&mut runtime, DisplayKind::Browser),
        token(&mut runtime, DisplayKind::Diff),
        token(&mut runtime, DisplayKind::File),
    );
    for view in [&page, &diff, &file] {
        close(&mut runtime, view);
    }
    assert!(rows(&mut runtime).iter().all(|row| row.closed));

    // A closed page opens again in its checkout as the agent's, not new.
    press(&mut runtime, question, &page_view, "r1");
    let opened = shown(&runtime, DisplayKind::Browser, url);
    assert_eq!(opened.len(), 1);
    assert_eq!(opened[0].opener.as_ref(), Some(&agent));
    assert!(opened[0].openers.contains(&agent));
    assert!(!opened[0].operator);
    assert_eq!(opened[0].unseen, None);
    let row = row_of(&mut runtime, DisplayKind::Browser).unwrap();
    assert!(!row.closed);
    assert_eq!(
        row.reopens,
        [super::mission_views::ViewReopen {
            request_id: "r1".into(),
            refused: false
        }]
    );
    // Pressed again, the open page is only brought forward.
    press(&mut runtime, question, &page_view, "r2");
    assert_eq!(shown(&runtime, DisplayKind::Browser, url).len(), 1);

    // A closed diff opens again in its checkout, brought forward.
    press(&mut runtime, question, &diff_view, "r3");
    let opened = shown(&runtime, DisplayKind::Diff, diff_path);
    assert_eq!(opened.len(), 1);
    assert_eq!(opened[0].opener.as_ref(), Some(&agent));
    assert_eq!(runtime.front_workspace_key(), Some(key.clone()));
    assert!(!row_of(&mut runtime, DisplayKind::Diff).unwrap().closed);

    // A file that cannot be read opens nothing, and two phones pressing it
    // at once each find their own press refused on the row.
    let refused = |request: &str| super::mission_views::ViewReopen {
        request_id: request.into(),
        refused: true,
    };
    press(&mut runtime, question, &file_view, "r4");
    press(&mut runtime, question, &file_view, "r4b");
    let row = row_of(&mut runtime, DisplayKind::File).unwrap();
    assert!(row.closed);
    assert_eq!(row.reopens, [refused("r4"), refused("r4b")]);
    // A press whose View never comes ends refused once its wait is over.
    runtime.hold_reopen("r4c", "mission-1", question, &file_view);
    let waiting = super::mission_views::ViewReopen {
        request_id: "r4c".into(),
        refused: false,
    };
    assert_eq!(
        row_of(&mut runtime, DisplayKind::File)
            .unwrap()
            .reopens
            .last(),
        Some(&waiting)
    );
    let later = crate::runtime::memory::now_ms() + super::mission_views::REOPEN_WAIT_MS + 1;
    assert!(runtime.expire_mission_view_reopens(later));
    assert_eq!(
        row_of(&mut runtime, DisplayKind::File)
            .unwrap()
            .reopens
            .last(),
        Some(&refused("r4c"))
    );

    // A question that changed, a link that kept nothing, and a checkout that
    // is gone open nothing.
    let open_diff = shown(&runtime, DisplayKind::Diff, diff_path)[0].id.clone();
    close(&mut runtime, &open_diff);
    press(&mut runtime, question + 1, &diff_view, "r5");
    assert!(shown(&runtime, DisplayKind::Diff, diff_path).is_empty());
    let open_page = shown(&runtime, DisplayKind::Browser, url)[0].id.clone();
    close(&mut runtime, &open_page);
    runtime.missions.book.missions[0]
        .question
        .as_mut()
        .unwrap()
        .views
        .iter_mut()
        .for_each(|link| {
            if link
                .kept
                .as_ref()
                .is_some_and(|kept| kept.kind == DisplayKind::Browser)
            {
                link.kept = None;
            }
        });
    assert!(row_of(&mut runtime, DisplayKind::Browser).is_none());
    press(&mut runtime, question, &page_view, "r6");
    assert!(shown(&runtime, DisplayKind::Browser, url).is_empty());
    runtime.missions.book.missions[0]
        .question
        .as_mut()
        .unwrap()
        .views
        .iter_mut()
        .filter(|link| {
            link.kept
                .as_ref()
                .is_some_and(|kept| kept.kind == DisplayKind::Diff)
        })
        .for_each(|link| link.checkout_path = "/checkouts/removed".into());
    let gone_view = token(&mut runtime, DisplayKind::Diff);
    press(&mut runtime, question, &gone_view, "r7");
    assert!(shown(&runtime, DisplayKind::Diff, diff_path).is_empty());
    assert_eq!(
        row_of(&mut runtime, DisplayKind::Diff)
            .unwrap()
            .reopens
            .last(),
        Some(&refused("r7"))
    );
}

/// A View linked to a mission's question, pressed in the Hide Bot thread
/// (`mission_view_reopen` naming it), opens on that thread's desk, open or
/// closed, and the checkout in front does not move; the same press outside a
/// thread still opens it in its checkout (operator decision 2026-12-09).
#[test]
fn a_linked_view_pressed_in_a_thread_opens_on_that_threads_desk_open_or_closed() {
    use crate::view_layout::DisplayKind;
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    let dir = tempfile::tempdir().unwrap();
    runtime.workspace_views =
        Some(WorkspaceViewStore::open(dir.path().join("views.json"), Default::default()).0);
    runtime.start_test_desk();
    let thread = runtime.test_thread();
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Screens"}),
    )
    .unwrap();
    without_gate(&mut runtime);
    command(&mut runtime, "sender", plan()).unwrap();
    command(&mut runtime, "sender", json!({"op": "start"})).unwrap();
    let key = (crate::node::TEST_NODE.to_owned(), PROJECT.to_owned());
    let url = "https://example.test/screens";
    let page = runtime
        .change_front_layout(&key, |layout, stamp| {
            let display = layout.new_browser_display(url, 1);
            let id = display.id.clone();
            let area = layout.active_area().id.clone();
            layout.insert(&area, display, stamp)?;
            Ok((id, true))
        })
        .unwrap();
    let report = project_view(&mut runtime, "/checkouts/fixture/report.html");
    command(
        &mut runtime,
        "sender",
        json!({"op": "decide", "line": "Merge the screens?", "show": [page, report]}),
    )
    .unwrap();
    let question = runtime.missions.book.missions[0]
        .question
        .as_ref()
        .unwrap()
        .key;
    runtime.refresh_missions();
    let token = |runtime: &Runtime, kind: DisplayKind| {
        runtime.snapshot.missions.items[0]
            .decision_views
            .iter()
            .find(|row| row.kind == kind)
            .unwrap()
            .view
            .clone()
    };
    let (page_view, report_view) = (
        token(&runtime, DisplayKind::Browser),
        token(&runtime, DisplayKind::File),
    );
    let front = runtime.front_workspace_key();
    let press = |runtime: &mut Runtime, view: &str, thread: Option<u64>| {
        runtime.dispatch_json(&explorer_event(
            "mission_view_reopen",
            json!({"mission": "mission-1", "key": question, "view": view, "thread": thread}),
        ));
    };
    let desk_pages = |runtime: &Runtime| -> Vec<String> {
        runtime
            .desk_views()
            .map(|layout| {
                layout
                    .displays()
                    .filter_map(|display| display.url.clone())
                    .collect()
            })
            .unwrap_or_default()
    };
    let checkout_pages = |runtime: &Runtime| {
        runtime
            .front_tray_layout(&key)
            .map(|layout| {
                layout
                    .displays()
                    .filter(|display| display.url.as_deref() == Some(url))
                    .count()
            })
            .unwrap_or_default()
    };
    let close = |runtime: &mut Runtime, view: &str| {
        runtime
            .change_front_layout(&key, |layout, _| Ok(((), layout.remove(view).is_some())))
            .unwrap();
    };
    let report_page = hide_platform::path::to_file_url("/checkouts/fixture/report.html", "");

    // The open HTML file opens on the thread's desk as its page.
    press(&mut runtime, &report_view, Some(thread));
    assert_eq!(
        runtime.front_desk_key(),
        runtime.desk_key(crate::desk::DeskSlot::Thread(thread))
    );
    assert_eq!(desk_pages(&runtime), std::slice::from_ref(&report_page));

    // The closed page opens there from what its link kept, not in its checkout.
    close(&mut runtime, &page);
    press(&mut runtime, &page_view, Some(thread));
    assert_eq!(desk_pages(&runtime), [report_page.clone(), url.to_owned()]);
    assert_eq!(checkout_pages(&runtime), 0);
    // The closed file does too, and pressed again its page is not doubled.
    close(&mut runtime, &report);
    press(&mut runtime, &report_view, Some(thread));
    assert_eq!(desk_pages(&runtime), [report_page, url.to_owned()]);
    assert_eq!(runtime.front_workspace_key(), front);

    // Outside a thread, the press opens it again in its checkout as before.
    press(&mut runtime, &page_view, None);
    assert_eq!(checkout_pages(&runtime), 1);
}

/// A View is linked to a decision only by what was recorded when it was
/// named or opened (operator decision 2026-11-09, after mission-42's card
/// asked the operator to look at captures it did not link): the Views
/// `--show` names, the ones the Conductor opened since its question before
/// that are still open when it asks, and the ones the stopped node's worker
/// or an agent under it opened in the node's current attempt. What the
/// Conductor opens after asking waits for its next question; a seen View
/// stays listed, and a closed one stays too, marked closed under the name
/// it had, until the question changes (PRD mission-human-gate D-20).
#[test]
fn a_decision_lists_the_views_named_or_opened_for_it_and_nothing_else() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    let dir = tempfile::tempdir().unwrap();
    runtime.workspace_views =
        Some(WorkspaceViewStore::open(dir.path().join("views.json"), Default::default()).0);
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Screens"}),
    )
    .unwrap();
    without_gate(&mut runtime);
    command(&mut runtime, "sender", plan()).unwrap();
    command(&mut runtime, "sender", json!({"op": "start"})).unwrap();
    // The node's worker started a helper in the `recipient` pane.
    let helper = crate::runtime::delivery::tests::observed(&runtime, "recipient").actor;
    let record = |id: &str, actor: Actor, parent: Option<&str>| crate::coordination::AgentRecord {
        id: id.into(),
        name: Some(id.into()),
        machine: crate::node::TEST_NODE.into(),
        host_scope: crate::node::TEST_NODE.into(),
        native_machine: crate::node::TEST_NODE.into(),
        session: format!("{id}-session"),
        instance: actor.pane_id.clone(),
        pane: actor.pane_id.clone(),
        parent: parent.map(str::to_owned),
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
    };
    let worker = Actor {
        pane_id: "worker".into(),
        name: "worker".into(),
        kind: "codex".into(),
        device_id: crate::node::TEST_NODE.into(),
        session: None,
    };
    register(&mut runtime, record("agent-2", worker, Some("agent-1")));
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "fix", "patch": {"status": "working", "agent_id": "agent-2"}}),
    )
    .unwrap();
    register(&mut runtime, record("agent-9", helper, Some("agent-2")));
    let key = (crate::node::TEST_NODE.to_owned(), PROJECT.to_owned());
    let close = |runtime: &mut Runtime, view: &str| {
        runtime
            .change_front_layout(&key, |layout, _| Ok(((), layout.remove(view).is_some())))
            .unwrap();
    };

    // Before it asks, the Conductor opens the page it will ask about, and
    // one it closes again; linking marks nothing seen or unseen.
    let page = project_view(&mut runtime, "/checkouts/fixture/screens.html");
    runtime.link_mission_view(&key, &page, "sender", 10);
    let unseen = |runtime: &Runtime, view: &str| {
        runtime
            .front_tray_layout(&key)
            .and_then(|layout| layout.display(view))
            .map(|display| display.unseen.is_some())
    };
    assert_eq!(unseen(&runtime, &page), Some(false));
    let gone = project_view(&mut runtime, "/checkouts/fixture/gone.md");
    runtime.link_mission_view(&key, &gone, "sender", 20);
    close(&mut runtime, &gone);
    // The worker's helper opens its notes in this attempt.
    let notes = project_view(&mut runtime, "/checkouts/fixture/notes.md");
    runtime.link_mission_view(&key, &notes, "recipient", 30);
    let named = project_view(&mut runtime, "/checkouts/fixture/report.md");
    command(
        &mut runtime,
        "sender",
        json!({"op": "decide", "line": "Merge the screens?", "node": "fix", "show": [named]}),
    )
    .unwrap();
    // The named one leads, then the opened ones newest first.
    assert_eq!(
        decision_views(&mut runtime),
        [
            (named.clone(), "conductor"),
            (notes.clone(), "worker"),
            (page.clone(), "conductor")
        ]
    );

    // The list was made when it asked: what the Conductor or the worker
    // opens after that waits for the next question.
    let after = project_view(&mut runtime, "/checkouts/fixture/after.md");
    runtime.link_mission_view(&key, &after, "sender", 40);
    let late = project_view(&mut runtime, "/checkouts/fixture/late.md");
    runtime.link_mission_view(&key, &late, "recipient", 50);
    let listed = decision_views(&mut runtime);
    assert!(!listed.iter().any(|(id, _)| *id == after || *id == late));

    // A seen View stays; a closed one stays too, marked closed under the
    // name it had, and opened again it is the open row once more.
    runtime.mark_view_unseen(&key, &page);
    assert!(runtime.mark_view_seen(&key, &page));
    assert!(decision_views(&mut runtime).contains(&(page.clone(), "conductor")));
    close(&mut runtime, &page);
    let row = |runtime: &mut Runtime, label: &str| {
        runtime.refresh_missions();
        runtime.snapshot.missions.items[0]
            .decision_views
            .iter()
            .find(|view| view.label == label)
            .map(|view| (view.display_id.clone(), view.closed))
    };
    assert_eq!(
        decision_views(&mut runtime),
        [
            (named.clone(), "conductor"),
            (notes.clone(), "worker"),
            (page.clone(), "conductor")
        ]
    );
    assert_eq!(
        row(&mut runtime, "screens.html"),
        Some((page.clone(), true))
    );
    let again = project_view(&mut runtime, "/checkouts/fixture/screens.html");
    assert_eq!(
        row(&mut runtime, "screens.html"),
        Some((again.clone(), false))
    );

    // The next question takes what the Conductor opened since this one and
    // what the worker opened in the node's attempt now, not the one before.
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "fix", "patch": {"attempts": 2}}),
    )
    .unwrap();
    let retried = project_view(&mut runtime, "/checkouts/fixture/retried.md");
    runtime.link_mission_view(&key, &retried, "recipient", 60);
    command(
        &mut runtime,
        "sender",
        json!({"op": "decide", "line": "Merge them now?", "node": "fix"}),
    )
    .unwrap();
    assert_eq!(
        decision_views(&mut runtime),
        [(retried.clone(), "worker"), (after.clone(), "conductor")]
    );

    // A View id no View of the checkout has is refused.
    assert_eq!(
        command(
            &mut runtime,
            "sender",
            json!({"op": "decide", "line": "Merge them later?", "show": ["d999"]}),
        )
        .unwrap_err(),
        "mission_show_unknown"
    );
    // A clear shows nothing, as it asks nothing.
    assert_eq!(
        command(
            &mut runtime,
            "sender",
            json!({"op": "decide", "line": null, "show": [retried]}),
        )
        .unwrap_err(),
        "mission_question_without_line"
    );
}

/// A done node lists the documents its worker and the agents under it
/// opened in its current attempt, open or closed, as its `결과`
/// (with-hide/hide#2637): a node still working lists none, a closed one is
/// listed under the name it had and a press naming the node opens it again
/// from what its link kept, and a press naming neither a question nor a
/// node, or both, opens nothing.
#[test]
fn a_done_nodes_views_list_what_its_worker_opened_and_open_a_closed_one_again() {
    use crate::view_layout::DisplayKind;
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    let dir = tempfile::tempdir().unwrap();
    runtime.workspace_views =
        Some(WorkspaceViewStore::open(dir.path().join("views.json"), Default::default()).0);
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Spike"}),
    )
    .unwrap();
    without_gate(&mut runtime);
    command(&mut runtime, "sender", plan()).unwrap();
    command(&mut runtime, "sender", json!({"op": "start"})).unwrap();
    // The node's worker started a helper in the `recipient` pane.
    let helper = crate::runtime::delivery::tests::observed(&runtime, "recipient").actor;
    let record = |id: &str, actor: Actor, parent: Option<&str>| crate::coordination::AgentRecord {
        id: id.into(),
        name: Some(id.into()),
        machine: crate::node::TEST_NODE.into(),
        host_scope: crate::node::TEST_NODE.into(),
        native_machine: crate::node::TEST_NODE.into(),
        session: format!("{id}-session"),
        instance: actor.pane_id.clone(),
        pane: actor.pane_id.clone(),
        parent: parent.map(str::to_owned),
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
    };
    let worker = Actor {
        pane_id: "worker".into(),
        name: "worker".into(),
        kind: "codex".into(),
        device_id: crate::node::TEST_NODE.into(),
        session: None,
    };
    register(&mut runtime, record("agent-2", worker, Some("agent-1")));
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "cause", "patch": {"status": "working", "agent_id": "agent-2"}}),
    )
    .unwrap();
    register(&mut runtime, record("agent-9", helper, Some("agent-2")));
    let key = (crate::node::TEST_NODE.to_owned(), PROJECT.to_owned());
    let results = project_view(&mut runtime, "/checkouts/fixture/results.md");
    runtime.link_mission_view(&key, &results, "recipient", 10);
    let url = "https://example.test/spec";
    let spec = runtime
        .change_front_layout(&key, |layout, stamp| {
            let display = layout.new_browser_display(url, 1);
            let id = display.id.clone();
            let area = layout.active_area().id.clone();
            layout.insert(&area, display, stamp)?;
            Ok((id, true))
        })
        .unwrap();
    runtime.link_mission_view(&key, &spec, "recipient", 20);
    // The Conductor's own open is not the node's.
    let own = project_view(&mut runtime, "/checkouts/fixture/plan.md");
    runtime.link_mission_view(&key, &own, "sender", 30);
    let rows = |runtime: &mut Runtime| {
        runtime.refresh_missions();
        let node = runtime.snapshot.missions.items[0]
            .nodes
            .iter()
            .find(|node| node.key == "cause")
            .unwrap();
        node.views
            .iter()
            .map(|row| (row.label.clone(), row.closed, row.view.clone()))
            .collect::<Vec<_>>()
    };
    assert!(rows(&mut runtime).is_empty(), "a node at work lists none");
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "cause", "patch": {"status": "done"}}),
    )
    .unwrap();
    // Its worker's documents in the order they were opened, the
    // Conductor's own not among them.
    let listed = rows(&mut runtime);
    assert_eq!(listed.len(), 2);
    assert_eq!((listed[0].0.as_str(), listed[0].1), ("results.md", false));
    assert!(!listed[1].1);
    let page = listed[1].2.clone();
    let label = listed[1].0.clone();

    // Closed, the page stays listed under the name it had.
    runtime
        .change_front_layout(&key, |layout, _| Ok(((), layout.remove(&spec).is_some())))
        .unwrap();
    assert_eq!(rows(&mut runtime)[1], (label.clone(), true, page.clone()));
    let press = |runtime: &mut Runtime, key: Option<u64>, node: Option<&str>| {
        runtime.mission_view_reopen_event(super::events::MissionViewReopenPayload {
            mission: "mission-1".into(),
            key,
            node: node.map(str::to_owned),
            view: page.clone(),
            request_id: None,
            thread: None,
        })
    };
    let pages = |runtime: &Runtime| {
        runtime
            .front_tray_layout(&key)
            .map(|layout| {
                layout
                    .displays()
                    .filter(|display| {
                        display.kind == DisplayKind::Browser && display.url.as_deref() == Some(url)
                    })
                    .count()
            })
            .unwrap_or_default()
    };
    // A press naming no owner, or both, opens nothing.
    assert!(!press(&mut runtime, None, None));
    assert!(!press(&mut runtime, Some(1), Some("cause")));
    // A press naming another node finds no such row.
    assert!(!press(&mut runtime, None, Some("fix")));
    assert_eq!(pages(&runtime), 0);
    // Named by its node, it opens again from what its link kept.
    assert!(press(&mut runtime, None, Some("cause")));
    assert_eq!(pages(&runtime), 1);
    assert_eq!(rows(&mut runtime)[1], (label, false, page.clone()));
}

/// A page a node's worker opened is pictured each time it draws (mission-136):
/// a load owes a picture, asked the first moment its window reports it loaded
/// and shown by a slot (an agent's page loads off screen first), once; a
/// report that changes nothing asks none, a reload asks again, and a file
/// asks none. The
/// row carries the newest picture's name, which replaces the earlier one,
/// still after the page closed; the kept names are the links' alone.
#[test]
fn a_node_page_is_pictured_each_time_it_draws_and_keeps_its_newest_picture_after_it_closes() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    let dir = tempfile::tempdir().unwrap();
    runtime.workspace_views =
        Some(WorkspaceViewStore::open(dir.path().join("views.json"), Default::default()).0);
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Spike"}),
    )
    .unwrap();
    without_gate(&mut runtime);
    command(&mut runtime, "sender", plan()).unwrap();
    command(&mut runtime, "sender", json!({"op": "start"})).unwrap();
    let worker = crate::runtime::delivery::tests::observed(&runtime, "recipient").actor;
    register(
        &mut runtime,
        crate::coordination::AgentRecord {
            id: "agent-2".into(),
            name: Some("agent-2".into()),
            machine: crate::node::TEST_NODE.into(),
            host_scope: crate::node::TEST_NODE.into(),
            native_machine: crate::node::TEST_NODE.into(),
            session: "agent-2-session".into(),
            instance: worker.pane_id.clone(),
            pane: worker.pane_id.clone(),
            parent: Some("agent-1".into()),
            origin: None,
            project: None,
            actor: worker,
            ended: false,
            ended_explicitly: false,
            terminal_id: None,
            forked: false,
            successor: None,
            end: None,
            said_at: None,
            child_turn: None,
        },
    );
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "cause", "patch": {"status": "working", "agent_id": "agent-2"}}),
    )
    .unwrap();
    let key = (crate::node::TEST_NODE.to_owned(), PROJECT.to_owned());
    let page = runtime
        .change_front_layout(&key, |layout, stamp| {
            let display = layout.new_browser_display("https://example.test/made", 7);
            let id = display.id.clone();
            let area = layout.active_area().id.clone();
            layout.insert(&area, display, stamp)?;
            Ok((id, true))
        })
        .unwrap();
    runtime.link_mission_view(&key, &page, "recipient", 10);
    let notes = project_view(&mut runtime, "/checkouts/fixture/notes.md");
    runtime.link_mission_view(&key, &notes, "recipient", 20);
    let report = |runtime: &mut Runtime, loading: bool, failure: Option<&str>, shown: bool| {
        let payload = serde_json::from_value(json!({
            "workspace": {"device_id": crate::node::TEST_NODE, "path": PROJECT},
            "display_id": page, "url": "https://example.test/made", "title": "Made",
            "load": 7, "loading": loading, "failure": failure, "shown": shown,
        }))
        .unwrap();
        runtime.record_browser_state(payload)
    };
    let asks = |runtime: &mut Runtime| runtime.take_still_work(None).asks;
    // Not drawn yet: a page still loading or failed asks nothing.
    report(&mut runtime, true, None, true);
    report(&mut runtime, false, Some("refused"), true);
    assert!(asks(&mut runtime).is_empty());
    // An agent's page loads off screen: loaded but shown by no slot, it asks
    // nothing, and the first moment a slot shows it, one picture is asked,
    // which the report announces.
    report(&mut runtime, true, None, false);
    report(&mut runtime, false, None, false);
    assert!(asks(&mut runtime).is_empty());
    assert!(report(&mut runtime, false, None, true));
    let first = asks(&mut runtime);
    assert_eq!(first.len(), 1);
    assert_eq!(
        (first[0].node.as_str(), first[0].display_id.as_str()),
        ("cause", page.as_str())
    );
    // The same shown page reported again asks nothing.
    report(&mut runtime, false, None, true);
    assert!(asks(&mut runtime).is_empty());
    runtime
        .keep_page_still(&first[0], "a0000000000000000000000000000001", 100)
        .unwrap();
    // Hidden and shown again with no new load, it owes no picture.
    report(&mut runtime, false, None, false);
    report(&mut runtime, false, None, true);
    assert!(asks(&mut runtime).is_empty());
    // A reload while shown draws it again: another picture, which replaces
    // the first.
    report(&mut runtime, true, None, true);
    report(&mut runtime, false, None, true);
    let second = asks(&mut runtime);
    assert_eq!(second.len(), 1);
    runtime
        .keep_page_still(&second[0], "a0000000000000000000000000000002", 200)
        .unwrap();
    // A reload faster than its window's report says only that it started one
    // more load: it owes a picture too.
    let state = |runtime: &mut Runtime, loading: bool, shown: bool, loads: u64| {
        let payload = serde_json::from_value(json!({
            "workspace": {"device_id": crate::node::TEST_NODE, "path": PROJECT},
            "display_id": page, "url": "https://example.test/made", "title": "Made",
            "load": 7, "loading": loading, "shown": shown, "loads": loads,
        }))
        .unwrap();
        runtime.record_browser_state(payload);
    };
    let counted =
        |runtime: &mut Runtime, loading: bool, loads: u64| state(runtime, loading, true, loads);
    let fast = |runtime: &mut Runtime, loads: u64| counted(runtime, false, loads);
    fast(&mut runtime, 3);
    let third = asks(&mut runtime);
    assert_eq!(third.len(), 1);
    runtime
        .keep_page_still(&third[0], "a0000000000000000000000000000003", 250)
        .unwrap();
    fast(&mut runtime, 3);
    assert!(asks(&mut runtime).is_empty());
    fast(&mut runtime, 4);
    let fourth = asks(&mut runtime);
    assert_eq!(fourth.len(), 1);
    runtime
        .keep_page_still(&fourth[0], "a0000000000000000000000000000002", 260)
        .unwrap();
    // A picture of an earlier load, kept after the page started another,
    // pays nothing of the newer one, which is asked once it settles.
    fast(&mut runtime, 5);
    let earlier = asks(&mut runtime);
    assert_eq!(earlier.len(), 1);
    counted(&mut runtime, true, 6);
    runtime
        .keep_page_still(&earlier[0], "a0000000000000000000000000000004", 270)
        .unwrap();
    counted(&mut runtime, false, 6);
    let newer = asks(&mut runtime);
    assert_eq!(
        newer.len(),
        1,
        "the reload after the picture taken is asked"
    );
    runtime
        .keep_page_still(&newer[0], "a0000000000000000000000000000005", 280)
        .unwrap();
    fast(&mut runtime, 6);
    assert!(asks(&mut runtime).is_empty());
    // A reload that starts and ends between two reports while a picture is
    // being taken is asked too, and only its own picture pays it.
    fast(&mut runtime, 7);
    let taking = asks(&mut runtime);
    fast(&mut runtime, 8);
    let after = asks(&mut runtime);
    assert_eq!((taking.len(), after.len()), (1, 1));
    runtime
        .keep_page_still(&taking[0], "a0000000000000000000000000000006", 290)
        .unwrap();
    fast(&mut runtime, 8);
    assert!(asks(&mut runtime).is_empty(), "its ask is already taken");
    runtime
        .keep_page_still(&after[0], "a0000000000000000000000000000002", 300)
        .unwrap();
    // The older picture finishing again after the newer was kept (its take
    // outlived its deadline) is refused, never kept over the newer one.
    assert_eq!(
        runtime.keep_page_still(&taking[0], "a0000000000000000000000000000007", 310),
        Err("still_superseded")
    );
    // Hidden and shown again, nothing is owed: the last picture paid it.
    state(&mut runtime, false, false, 8);
    fast(&mut runtime, 8);
    assert!(asks(&mut runtime).is_empty());
    // The worker opening the same drawn page again pictures it at once.
    runtime.link_mission_view(&key, &page, "recipient", 30);
    assert_eq!(asks(&mut runtime).len(), 1);
    assert_eq!(
        runtime.keep_page_still(&second[0], "../outside", 300),
        Err("still_name_invalid")
    );
    // Until the book is read no name is known, so a sweep deletes nothing.
    assert_eq!(runtime.take_still_work(None).names, None);
    runtime.missions.store = Some(crate::mission_store::MissionStore::new(dir.path()));
    let kept = runtime.take_still_work(None).names.unwrap();
    assert_eq!(
        kept.into_iter().collect::<Vec<_>>(),
        ["a0000000000000000000000000000002"]
    );

    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "cause", "patch": {"status": "done"}}),
    )
    .unwrap();
    let rows = |runtime: &mut Runtime| {
        runtime.refresh_missions();
        runtime.snapshot.missions.items[0]
            .nodes
            .iter()
            .find(|node| node.key == "cause")
            .unwrap()
            .views
            .iter()
            .map(|row| (row.kind, row.closed, row.still.clone()))
            .collect::<Vec<_>>()
    };
    let picture = Some("a0000000000000000000000000000002".to_owned());
    // Opened again, the page is its node's newest document and keeps its
    // picture.
    assert_eq!(
        rows(&mut runtime),
        [
            (crate::view_layout::DisplayKind::File, false, None),
            (
                crate::view_layout::DisplayKind::Browser,
                false,
                picture.clone()
            ),
        ]
    );
    // A reload whose picture is still being taken when the page closes.
    counted(&mut runtime, true, 20);
    fast(&mut runtime, 20);
    let closing = asks(&mut runtime);
    assert_eq!(closing.len(), 1);
    // Closed, the page's row keeps its picture.
    runtime
        .change_front_layout(&key, |layout, _| Ok(((), layout.remove(&page).is_some())))
        .unwrap();
    assert_eq!(
        rows(&mut runtime)[1],
        (crate::view_layout::DisplayKind::Browser, true, picture)
    );
    // Opened again as another View, which draws: the ask names the same
    // link, later than the closed View's, so its picture is kept and the
    // closed View's late one is refused rather than kept over it.
    let reopened = runtime
        .change_front_layout(&key, |layout, stamp| {
            let display = layout.new_browser_display("https://example.test/made", 8);
            let id = display.id.clone();
            let area = layout.active_area().id.clone();
            layout.insert(&area, display, stamp)?;
            Ok((id, true))
        })
        .unwrap();
    runtime.record_browser_state(
        serde_json::from_value(json!({
            "workspace": {"device_id": crate::node::TEST_NODE, "path": PROJECT},
            "display_id": reopened, "url": "https://example.test/made", "title": "Made",
            "load": 8, "loading": false, "shown": true, "loads": 1,
        }))
        .unwrap(),
    );
    let again = asks(&mut runtime);
    assert_eq!(again.len(), 1);
    assert_eq!(
        (
            again[0].display_id.as_str(),
            again[0].link_display_id.as_str()
        ),
        (reopened.as_str(), closing[0].link_display_id.as_str())
    );
    assert!(again[0].turn > closing[0].turn);
    runtime
        .keep_page_still(&again[0], "e0000000000000000000000000000001", 400)
        .unwrap();
    assert_eq!(
        runtime.keep_page_still(&closing[0], "e0000000000000000000000000000002", 410),
        Err("still_superseded")
    );
    assert_eq!(
        rows(&mut runtime)[1].2.as_deref(),
        Some("e0000000000000000000000000000001")
    );
    // A page of a device this core runs, drawn by this machine's window, is
    // pictured the same way: its View and its report name the device.
    let device = ("ubuntu".to_owned(), "/home/me/repo".to_owned());
    let remote = runtime
        .change_front_layout(&device, |layout, stamp| {
            let display = layout.new_browser_display("https://example.test/there", 3);
            let id = display.id.clone();
            let area = layout.active_area().id.clone();
            layout.insert(&area, display, stamp)?;
            Ok((id, true))
        })
        .unwrap();
    let node = runtime.missions.book.missions[0]
        .nodes
        .iter_mut()
        .find(|node| node.key == "cause")
        .unwrap();
    let attempt = node.attempts;
    node.views.push(crate::missions::ViewLink {
        device_id: device.0.clone(),
        checkout_path: device.1.clone(),
        display_id: remote.clone(),
        attempt,
        at_unix_ms: 40,
        worker: false,
        kept: None,
        still: None,
    });
    for loading in [true, false] {
        runtime.record_browser_state(
            serde_json::from_value(json!({
                "workspace": {"device_id": device.0, "path": device.1},
                "display_id": remote, "url": "https://example.test/there", "title": "There",
                "load": 3, "loading": loading, "shown": true,
            }))
            .unwrap(),
        );
    }
    let there = asks(&mut runtime);
    assert_eq!(there.len(), 1);
    assert_eq!(
        (there[0].device_id.as_str(), there[0].display_id.as_str()),
        ("ubuntu", remote.as_str())
    );
    // A mission gone takes its pictures' names with it, which the worker's
    // sweep then deletes.
    runtime.missions.book.missions.clear();
    runtime.save_missions();
    assert_eq!(
        runtime.take_still_work(None).names,
        Some(Default::default())
    );
    // Until its files on disk let go of a picture, the worker keeps it too,
    // so a restart before the save lands finds the picture its file names.
    let files = tempfile::tempdir().unwrap();
    let mut on_disk = crate::missions::MissionBook::default();
    let mut mission = crate::missions::tests::planned_mission();
    mission.nodes[0].views = vec![crate::missions::ViewLink {
        device_id: crate::node::TEST_NODE.into(),
        checkout_path: PROJECT.into(),
        display_id: "d1".into(),
        attempt: 0,
        at_unix_ms: 0,
        worker: true,
        kept: None,
        still: Some(crate::missions::PageStill {
            name: "c0000000000000000000000000000003".into(),
            at_unix_ms: 1,
        }),
    }];
    on_disk.missions.push(mission);
    runtime.install_mission_events(
        crate::mission_events::MissionEventStore::with_book(
            files.path().join("histories"),
            crate::mission_store::MissionFiles::new(files.path().join("missions"), Some(&on_disk)),
        ),
        Default::default(),
    );
    assert_eq!(
        runtime.take_still_work(None).names,
        Some(["c0000000000000000000000000000003".to_owned()].into())
    );
    drop(runtime.missions.event_store.take());
    drop(runtime.missions.store.take());
}

/// A decision with nothing linked asks the Conductor for something to look
/// at once per question (`자료 요청`): a second press, or a press on a
/// question the Conductor has since changed, sends nothing.
#[test]
fn asking_for_material_wakes_the_conductor_once_per_question() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Screens"}),
    )
    .unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "decide", "line": "Merge the screens?"}),
    )
    .unwrap();
    let key = runtime.missions.book.missions[0]
        .question
        .as_ref()
        .unwrap()
        .key;
    let asked = |runtime: &Runtime| {
        runtime.missions.book.missions[0]
            .wakes
            .iter()
            .filter(|wake| wake.event == crate::missions::WakeEvent::MaterialAsked)
            .count()
    };
    runtime.refresh_missions();
    assert!(runtime.snapshot.missions.items[0].decision_views.is_empty());

    assert!(runtime.mission_material_event("mission-1", key));
    assert_eq!(asked(&runtime), 1);
    runtime.refresh_missions();
    assert!(
        runtime.snapshot.missions.items[0]
            .question
            .as_ref()
            .unwrap()
            .material_asked
    );
    assert!(!runtime.mission_material_event("mission-1", key));
    assert!(!runtime.mission_material_event("mission-1", key + 1));
    assert_eq!(asked(&runtime), 1);
}

/// A store of Views in a temporary folder, as the app keeps one.
fn with_views(runtime: &mut Runtime) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    runtime.workspace_views =
        Some(WorkspaceViewStore::open(dir.path().join("views.json"), Default::default()).0);
    dir
}

/// A mission's first question takes what its Conductor opened since the
/// mission began, newest first and at most `VIEW_LINK_LIMIT`, so the Views
/// it opened long before, the likeliest to have nothing to do with the
/// question, fall to the end and then out.
#[test]
fn a_first_decision_lists_the_newest_views_since_the_mission_began_up_to_the_cap() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    let _views = with_views(&mut runtime);
    without_gate(&mut runtime);
    running(&mut runtime);
    let key = (crate::node::TEST_NODE.to_owned(), PROJECT.to_owned());
    let mut opened = Vec::new();
    for n in 1..=20u64 {
        let id = project_view(&mut runtime, &format!("/checkouts/fixture/{n}.md"));
        runtime.link_mission_view(&key, &id, "sender", n * 10);
        opened.push(id);
    }
    command(
        &mut runtime,
        "sender",
        json!({"op": "decide", "line": "Ship it?"}),
    )
    .unwrap();
    let listed: Vec<String> = decision_views(&mut runtime)
        .into_iter()
        .map(|(id, _)| id)
        .collect();
    let newest: Vec<String> = opened
        .iter()
        .rev()
        .take(crate::missions::VIEW_LINK_LIMIT)
        .cloned()
        .collect();
    assert_eq!(listed, newest);
}

/// A decision's Views moving tells the operator nothing new: a View the
/// Conductor opens after asking, or a linked one closing, leaves the
/// mission's ask as it was (asked when it was asked, the one Needs You item
/// it was), so no notice goes and the count stays; only the card's count of
/// open Views follows.
#[test]
fn a_decisions_views_moving_tell_the_operator_nothing_new() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    let _views = with_views(&mut runtime);
    runtime.snapshot.navigator.agents = vec![conductor_row()];
    running(&mut runtime);
    let key = (crate::node::TEST_NODE.to_owned(), PROJECT.to_owned());
    let page = project_view(&mut runtime, "/checkouts/fixture/page.md");
    runtime.link_mission_view(&key, &page, "sender", 10);
    command(
        &mut runtime,
        "sender",
        json!({"op": "decide", "line": "Ship it?"}),
    )
    .unwrap();
    let told = |runtime: &mut Runtime| {
        let turn = mission_turn(runtime);
        let mission = &runtime.snapshot.missions.items[0];
        let open = mission
            .decision_views
            .iter()
            .filter(|view| !view.closed)
            .count();
        (turn, mission.asks.clone(), open)
    };
    let (asked_turn, asked, open) = told(&mut runtime);
    assert_eq!(asked_turn.0, ["mission-1"]);
    assert_eq!(open, 1);

    let later = project_view(&mut runtime, "/checkouts/fixture/later.md");
    runtime.link_mission_view(&key, &later, "sender", 20);
    runtime
        .change_front_layout(&key, |layout, _| Ok(((), layout.remove(&page).is_some())))
        .unwrap();
    let (moved_turn, moved, open) = told(&mut runtime);
    assert_eq!((moved_turn, moved), (asked_turn, asked));
    assert_eq!(open, 0);
}

/// What the Conductor opened belongs to the mission, not to one agent: a
/// Conductor that takes the mission over asks with the Views its
/// predecessor opened since the question before.
#[test]
fn a_taken_missions_next_decision_keeps_what_its_last_conductor_opened() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    let _views = with_views(&mut runtime);
    without_gate(&mut runtime);
    running(&mut runtime);
    let key = (crate::node::TEST_NODE.to_owned(), PROJECT.to_owned());
    let page = project_view(&mut runtime, "/checkouts/fixture/page.md");
    runtime.link_mission_view(&key, &page, "sender", 10);

    runtime.delivery_observations.remove("sender");
    runtime.refresh_missions();
    command(
        &mut runtime,
        "recipient",
        json!({"op": "take", "mission": "mission-1"}),
    )
    .unwrap();
    command(
        &mut runtime,
        "recipient",
        json!({"op": "decide", "line": "Ship it?"}),
    )
    .unwrap();
    assert_eq!(decision_views(&mut runtime), [(page, "conductor")]);
}

/// A device's worker opening a View in that device's checkout is found as a
/// mission command from that device finds its agent, and the View is
/// linked by the device and its own View id, which the card opens there.
#[test]
fn a_device_workers_view_is_linked_by_that_devices_own_view_id() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    let _views = with_views(&mut runtime);
    running_criteria_mission(&mut runtime);
    let (far, record) = far_agent("agent-9", "w2:p0");
    register(&mut runtime, record);
    connect_with_repository(&mut runtime, Vec::new());
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "fix", "patch": {"status": "working", "agent_id": "agent-9"}}),
    )
    .unwrap();
    let mut seen = crate::runtime::delivery::tests::observed(&runtime, "recipient");
    seen.actor = far.clone();
    runtime
        .delivery_observations
        .insert(far.pane_id.clone(), seen);

    let key = (DEVICE.to_owned(), DEVICE_ROOT.to_owned());
    let page = view_in(&mut runtime, &key, "/Users/example/fixture/screens.html");
    runtime.link_mission_view(&key, &page, "w2:p0", 10);
    command(
        &mut runtime,
        "sender",
        json!({"op": "decide", "line": "Merge the screens?", "node": "fix"}),
    )
    .unwrap();
    runtime.refresh_missions();
    let listed: Vec<_> = runtime.snapshot.missions.items[0]
        .decision_views
        .iter()
        .map(|view| {
            (
                view.device_id.clone(),
                view.checkout_path.clone(),
                view.display_id.clone(),
            )
        })
        .collect();
    assert_eq!(listed, [(DEVICE.to_owned(), DEVICE_ROOT.to_owned(), page)]);
}

/// `criteria_plan` with the operator's look on the fix node (PRD
/// mission-human-gate D-01).
fn gated_plan() -> Value {
    let mut plan = criteria_plan();
    plan["plan"]["nodes"][0]["gate"] = json!("the parser on a v1 file");
    plan
}

/// A running mission whose fix node has a gate and every other line met,
/// evaluated once, so its gate asks the operator.
fn reached_gate(runtime: &mut Runtime) -> u64 {
    command(
        runtime,
        "sender",
        json!({"op": "create", "title": "Fix the bug"}),
    )
    .unwrap();
    command(runtime, "sender", gated_plan()).unwrap();
    command(runtime, "sender", json!({"op": "start"})).unwrap();
    with_worker_and_reviewer(runtime);
    checkout_at(runtime, HEAD);
    // Not reached while its other lines are open: no fix to relay yet.
    assert_eq!(
        crate::coordination::split_refusal(
            &command(
                runtime,
                "sender",
                json!({"op": "gate", "node": "fix", "pass": false, "said": "고쳐 줘"}),
            )
            .unwrap_err()
        )
        .0,
        "mission_gate_not_open"
    );
    met_fix(runtime);
    runtime.drive_mission_health(crate::runtime::unix_milliseconds());
    runtime
        .missions
        .book
        .get("mission-1")
        .unwrap()
        .question
        .as_ref()
        .expect("a reached gate asks the operator")
        .key
}

/// PRD mission-human-gate D-02, D-04, D-10, D-12, B4-B6, B8: a node whose
/// other lines are met is not done while its gate is open, the core asks
/// the operator with the two fixed choices, the Conductor neither skips,
/// records nor clears it, and the card's `계속 진행` passes it with where it
/// came from and the words, after which the node may be done and the
/// Conductor is told. The node without a gate finishes as before.
#[test]
fn a_gated_node_is_done_only_after_the_operator_passes_its_gate() {
    use crate::mission_criteria::GateVia;
    use crate::missions::WakeEvent;
    use crate::runtime::mission_gates::GateState;
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    let key = reached_gate(&mut runtime);
    let mission = runtime.missions.book.get("mission-1").unwrap();
    let question = mission.question.as_ref().unwrap();
    assert_eq!(
        (
            mission.decision.as_deref(),
            question.node.as_deref(),
            question.options.as_slice()
        ),
        (
            Some("Check the parser on a v1 file and tell me"),
            Some("fix"),
            ["Go on".to_owned(), "Something to fix".to_owned()].as_slice()
        )
    );
    let gate = node_view(&runtime, "fix").gate.unwrap();
    assert_eq!((gate.state, gate.ask), (GateState::Open, Some(key)));
    assert_eq!(
        gate.long_wait_at_unix_ms,
        gate.since_unix_ms
            .map(|since| since + crate::runtime::mission_gates::LONG_WAIT_MS)
    );
    assert_eq!(
        node_view(&runtime, "fix").waiting_on,
        Some(crate::missions::WaitingOn::Decision)
    );

    let refusal = |runtime: &mut Runtime, value: Value| {
        crate::coordination::split_refusal(&command(runtime, "sender", value).unwrap_err())
            .0
            .to_owned()
    };
    assert_eq!(
        refusal(
            &mut runtime,
            json!({"op": "node", "node": "fix", "patch": {"status": "done"}})
        ),
        "mission_criteria_unmet"
    );
    assert_eq!(
        refusal(
            &mut runtime,
            json!({"op": "skip", "node": "fix", "line": "human", "reason": "looks fine", "decision": key})
        ),
        "mission_gate_operator_only"
    );
    assert_eq!(
        refusal(&mut runtime, json!({"op": "decide", "line": null})),
        "mission_gate_operator_only"
    );
    assert_eq!(
        crate::coordination::split_refusal(
            &command(
                &mut runtime,
                "recipient",
                record_of("fix", "human", json!({}))
            )
            .unwrap_err()
        )
        .0,
        "mission_gate_operator_only"
    );

    // The node without a gate finishes on its line as before.
    command(&mut runtime, "sender", json!({"op": "node", "node": "docs", "patch": {"status": "working", "agent_id": "agent-2"}})).unwrap();
    command(
        &mut runtime,
        "recipient",
        record_of("docs", "c1", json!({})),
    )
    .unwrap();
    runtime.drive_mission_health(crate::runtime::unix_milliseconds());
    assert_eq!(node_view(&runtime, "docs").status, NodeStatus::Done);
    assert!(node_view(&runtime, "docs").gate.is_none());

    assert!(runtime.mission_answer_event("mission-1", key, Some(1), None, false));
    let gate = node_view(&runtime, "fix").gate.unwrap();
    assert_eq!(
        (gate.state, gate.via, gate.said.as_deref()),
        (GateState::Passed, Some(GateVia::Card), Some("Go on"))
    );
    let mission = runtime.missions.book.get("mission-1").unwrap();
    assert!(mission.decision.is_none() && mission.question.is_none());
    assert!(
        mission
            .wakes
            .iter()
            .any(|wake| wake.event == WakeEvent::GatePassed && wake.to.is_none())
    );
    assert!(
        command(
            &mut runtime,
            "sender",
            json!({"op": "node", "node": "fix", "patch": {"status": "done"}})
        )
        .unwrap()
        .1
    );
}

/// The operator's OK on screens the Conductor showed while the node still
/// works, relayed from the Conductor's pane before the gate asks, passes
/// the gate with their words; the node still waits on its other lines, and
/// once they are met the gate asks nothing and the node may be done. A fix
/// relayed that early is still refused: it goes to the worker as a letter.
#[test]
fn an_ok_relayed_before_the_gate_asks_passes_it_and_the_node_still_waits_on_its_lines() {
    use crate::mission_criteria::GateVia;
    use crate::runtime::mission_gates::GateState;
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Fix the bug"}),
    )
    .unwrap();
    command(&mut runtime, "sender", gated_plan()).unwrap();
    command(&mut runtime, "sender", json!({"op": "start"})).unwrap();
    with_worker_and_reviewer(&mut runtime);
    checkout_at(&mut runtime, HEAD);
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "fix", "patch": {"status": "working", "agent_id": "agent-2"}}),
    )
    .unwrap();
    let refusal = |runtime: &mut Runtime, value: Value| {
        crate::coordination::split_refusal(&command(runtime, "sender", value).unwrap_err())
            .0
            .to_owned()
    };
    assert_eq!(
        refusal(
            &mut runtime,
            json!({"op": "gate", "node": "fix", "pass": false, "said": "고쳐 줘"})
        ),
        "mission_gate_not_open"
    );

    command(
        &mut runtime,
        "sender",
        json!({"op": "gate", "node": "fix", "pass": true, "said": "카드 OK"}),
    )
    .unwrap();
    let gate = node_view(&runtime, "fix").gate.unwrap();
    assert_eq!(
        (gate.state, gate.via, gate.said.as_deref()),
        (GateState::Passed, Some(GateVia::Pane), Some("카드 OK"))
    );
    assert_eq!(
        refusal(
            &mut runtime,
            json!({"op": "node", "node": "fix", "patch": {"status": "done"}})
        ),
        "mission_criteria_unmet"
    );

    met_fix(&mut runtime);
    runtime.drive_mission_health(crate::runtime::unix_milliseconds());
    assert!(
        runtime
            .missions
            .book
            .get("mission-1")
            .unwrap()
            .question
            .is_none(),
        "a gate the operator passed early asks nothing once the lines are met"
    );
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "fix", "patch": {"status": "done"}}),
    )
    .unwrap();
    assert_eq!(node_view(&runtime, "fix").status, NodeStatus::Done);
}

/// A gated node whose worker met the lines it answers for (its own and the
/// check command) asks the operator while its review and CI still run
/// (operator decision 2026-11-14): a look after the review sent the review
/// round again. Passing it does not finish the node before those are met.
#[test]
fn a_gate_asks_once_the_workers_own_lines_pass_before_its_checks() {
    use crate::runtime::mission_gates::GateState;
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Fix the bug"}),
    )
    .unwrap();
    command(&mut runtime, "sender", gated_plan()).unwrap();
    command(&mut runtime, "sender", json!({"op": "start"})).unwrap();
    with_worker_and_reviewer(&mut runtime);
    checkout_at(&mut runtime, HEAD);
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "fix", "patch": {"status": "working", "agent_id": "agent-2", "pr": 7, "reviewer": "agent-3"}}),
    )
    .unwrap();
    let asked = |runtime: &mut Runtime| {
        runtime.drive_mission_health(crate::runtime::unix_milliseconds());
        runtime
            .missions
            .book
            .get("mission-1")
            .unwrap()
            .question
            .as_ref()
            .map(|question| (question.key, question.node.clone()))
    };
    command(&mut runtime, "recipient", record_of("fix", "c1", json!({}))).unwrap();
    assert_eq!(
        asked(&mut runtime),
        None,
        "its check command has not passed"
    );
    assert_eq!(
        node_view(&runtime, "fix").gate.unwrap().state,
        GateState::Ahead
    );
    command(
        &mut runtime,
        "recipient",
        record_of("fix", "check", json!({"commit": HEAD})),
    )
    .unwrap();
    let (key, node) = asked(&mut runtime).expect("it asks before its review and CI");
    assert_eq!(node.as_deref(), Some("fix"));
    assert_eq!(
        node_view(&runtime, "fix").gate.unwrap().state,
        GateState::Open
    );

    assert!(runtime.mission_answer_event("mission-1", key, Some(1), None, false));
    assert_eq!(
        node_view(&runtime, "fix").gate.unwrap().state,
        GateState::Passed
    );
    assert_eq!(
        crate::coordination::split_refusal(
            &command(
                &mut runtime,
                "sender",
                json!({"op": "node", "node": "fix", "patch": {"status": "done"}})
            )
            .unwrap_err()
        )
        .0,
        "mission_criteria_unmet",
        "its review still holds it"
    );
    met_fix(&mut runtime);
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "fix", "patch": {"status": "done"}}),
    )
    .unwrap();
    assert_eq!(node_view(&runtime, "fix").status, NodeStatus::Done);
}

/// `hide mission gate <node> --show` while the node still works, before any
/// line is met: the gate asks on the map at once with the View shown, a
/// second showing joins the same question, and a fix answer spends the
/// showing, so the gate waits for the next one or for the fix's line. Only
/// the Conductor shows, and only a node that has a gate.
#[test]
fn a_gate_the_conductor_shows_asks_at_once_with_its_views() {
    use crate::runtime::mission_gates::GateState;
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Fix the bug"}),
    )
    .unwrap();
    command(&mut runtime, "sender", gated_plan()).unwrap();
    command(&mut runtime, "sender", json!({"op": "start"})).unwrap();
    with_worker_and_reviewer(&mut runtime);
    checkout_at(&mut runtime, HEAD);
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "fix", "patch": {"status": "working", "agent_id": "agent-2"}}),
    )
    .unwrap();
    let question = |runtime: &Runtime| {
        runtime
            .missions
            .book
            .get("mission-1")
            .unwrap()
            .question
            .as_ref()
            .map(|question| (question.key, question.node.clone()))
    };
    runtime.drive_mission_health(crate::runtime::unix_milliseconds());
    assert_eq!(question(&runtime), None);

    let screen = project_view(&mut runtime, "/checkouts/fixture/screens.html");
    command(
        &mut runtime,
        "sender",
        json!({"op": "gate_show", "node": "fix", "show": [screen]}),
    )
    .unwrap();
    let (key, node) = question(&runtime).expect("a shown gate asks at once");
    assert_eq!(node.as_deref(), Some("fix"));
    assert_eq!(
        node_view(&runtime, "fix").gate.unwrap().state,
        GateState::Open
    );
    assert_eq!(
        decision_views(&mut runtime),
        [(screen.clone(), "conductor")]
    );
    let second = project_view(&mut runtime, "/checkouts/fixture/second.html");
    command(
        &mut runtime,
        "sender",
        json!({"op": "gate_show", "node": "fix", "show": [second]}),
    )
    .unwrap();
    assert_eq!(question(&runtime).map(|(key, _)| key), Some(key));
    let views: Vec<_> = decision_views(&mut runtime)
        .into_iter()
        .map(|(id, _)| id)
        .collect();
    assert!(
        views.contains(&screen) && views.contains(&second),
        "{views:?}"
    );

    let refusal = |runtime: &mut Runtime, pane: &str, value: Value| {
        crate::coordination::split_refusal(&command(runtime, pane, value).unwrap_err())
            .0
            .to_owned()
    };
    assert_eq!(
        refusal(
            &mut runtime,
            "recipient",
            json!({"op": "gate_show", "mission": "mission-1", "node": "fix", "show": [screen]})
        ),
        "mission_not_conductor"
    );
    // `hide mission gate --show <path>` opens the path from the Conductor's
    // pane first, which links it as the Conductor's View: a refused showing
    // leaves it for no question (review O1).
    let place = (crate::node::TEST_NODE.to_owned(), PROJECT.to_owned());
    let conductor_views = |runtime: &Runtime| {
        runtime
            .missions
            .book
            .get("mission-1")
            .unwrap()
            .conductor_views
            .len()
    };
    let refused = project_view(&mut runtime, "/checkouts/fixture/refused.html");
    runtime.link_mission_view(
        &place,
        &refused,
        "sender",
        crate::runtime::unix_milliseconds(),
    );
    assert_eq!(conductor_views(&runtime), 1);
    assert_eq!(
        refusal(
            &mut runtime,
            "sender",
            json!({"op": "gate_show", "node": "docs", "show": [refused]})
        ),
        "mission_gate_none"
    );
    assert_eq!(
        conductor_views(&runtime),
        0,
        "a refused showing links nothing"
    );

    command(
        &mut runtime,
        "sender",
        json!({"op": "gate", "node": "fix", "pass": false, "said": "버튼 색을 바꿔 줘"}),
    )
    .unwrap();
    runtime.drive_mission_health(crate::runtime::unix_milliseconds());
    assert_eq!(question(&runtime), None, "the answered showing is spent");
    assert_eq!(
        node_view(&runtime, "fix").gate.unwrap().state,
        GateState::Ahead
    );
    command(
        &mut runtime,
        "sender",
        json!({"op": "gate_show", "node": "fix", "show": [second]}),
    )
    .unwrap();
    assert!(question(&runtime).is_some(), "the fixed screens ask again");

    command(
        &mut runtime,
        "sender",
        json!({"op": "gate", "node": "fix", "pass": true, "said": "좋아"}),
    )
    .unwrap();
    let late = project_view(&mut runtime, "/checkouts/fixture/late.html");
    runtime.link_mission_view(&place, &late, "sender", crate::runtime::unix_milliseconds());
    assert_eq!(
        refusal(
            &mut runtime,
            "sender",
            json!({"op": "gate_show", "node": "fix", "show": [late]})
        ),
        "mission_gate_passed",
        "screens shown for a gate that passed would reach no one"
    );
    assert_eq!(conductor_views(&runtime), 0);
}

/// Review of with-hide/hide#2584 (S1): a gate that asks before its node's
/// checks waits on the operator for the look alone, so a worker that stops
/// with its own lines still owed and nothing to wait on warns its Conductor
/// as it would with no gate; the gate's question holds no stall of the
/// mission while its node owes other work.
#[test]
fn a_gate_asking_before_its_checks_still_warns_of_a_stopped_worker() {
    use crate::missions::WarningKind;
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Fix the bug"}),
    )
    .unwrap();
    command(&mut runtime, "sender", gated_plan()).unwrap();
    command(&mut runtime, "sender", json!({"op": "start"})).unwrap();
    with_worker_and_reviewer(&mut runtime);
    checkout_at(&mut runtime, HEAD);
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "fix", "patch": {"status": "working", "agent_id": "agent-2"}}),
    )
    .unwrap();
    runtime.missions.book.get_mut("mission-1").unwrap().nodes[0].worked_at_unix_ms =
        Some(STOPPED_SINCE - MINUTE);
    let screen = project_view(&mut runtime, "/checkouts/fixture/screens.html");
    command(
        &mut runtime,
        "sender",
        json!({"op": "gate_show", "node": "fix", "show": [screen]}),
    )
    .unwrap();
    let mission = runtime.missions.book.get("mission-1").unwrap();
    assert_eq!(
        mission
            .question
            .as_ref()
            .and_then(|question| question.node.as_deref()),
        Some("fix"),
        "the gate asks"
    );
    let worker = runtime.delivery_observations["recipient"].actor.clone();
    let mut row = shown_row("recipient", "recipient", "idle");
    row.lineage_session = worker.session.clone();
    row.changed_at_unix_ms = Some(STOPPED_SINCE);
    runtime.snapshot.navigator.agents = vec![row];
    runtime.warn_missions(STOPPED_SINCE);
    assert!(
        !runtime.mission_worker_waits(&worker),
        "the gate's question leaves the node's own lines to its worker"
    );
    runtime.warn_missions(STOPPED_SINCE + 5 * MINUTE);
    assert_eq!(
        warnings_of(&runtime).0,
        [WarningKind::Stopped],
        "the look waits on the operator, the node's own lines on its worker"
    );
}

/// Screens shown for two gates while the Conductor's own question holds
/// the decision stay with their own gate, though opening them linked them
/// as the Conductor's Views (review F1): once that question goes, each gate
/// asks with only what was shown for it. A node dropped and taken up again,
/// with no health pass between, has neither the question nor the showing
/// of its dropped work (review F2): its gate waits for a new showing, or
/// for its own lines.
#[test]
fn a_shown_gate_keeps_its_own_screens_and_new_work_needs_a_new_showing() {
    use crate::runtime::mission_gates::GateState;
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Fix the bug"}),
    )
    .unwrap();
    command(
        &mut runtime,
        "sender",
        two_gates(json!("the parser"), json!("the guide")),
    )
    .unwrap();
    command(&mut runtime, "sender", json!({"op": "start"})).unwrap();
    with_worker_and_reviewer(&mut runtime);
    checkout_at(&mut runtime, HEAD);
    for node in ["fix", "docs"] {
        command(
            &mut runtime,
            "sender",
            json!({"op": "node", "node": node, "patch": {"status": "working", "agent_id": "agent-2"}}),
        )
        .unwrap();
    }
    command(
        &mut runtime,
        "sender",
        json!({"op": "decide", "line": "Merge them later?"}),
    )
    .unwrap();
    let parser = project_view(&mut runtime, "/checkouts/fixture/parser.html");
    let guide = project_view(&mut runtime, "/checkouts/fixture/guide.html");
    let place = (crate::node::TEST_NODE.to_owned(), PROJECT.to_owned());
    for (node, view) in [("fix", &parser), ("docs", &guide)] {
        // `hide mission gate --show <path>` opens the path from the
        // Conductor's pane first, which links it as the Conductor's View.
        runtime.link_mission_view(&place, view, "sender", crate::runtime::unix_milliseconds());
        command(
            &mut runtime,
            "sender",
            json!({"op": "gate_show", "node": node, "show": [view]}),
        )
        .unwrap();
    }
    let asked = |runtime: &mut Runtime| {
        runtime.drive_mission_health(crate::runtime::unix_milliseconds());
        let question = runtime
            .missions
            .book
            .get("mission-1")
            .unwrap()
            .question
            .clone();
        question.map(|question| (question.key, question.node))
    };
    assert_eq!(
        asked(&mut runtime).unwrap().1,
        None,
        "the Conductor's question stands"
    );
    assert_eq!(
        node_view(&runtime, "fix").waiting_on,
        Some(crate::missions::WaitingOn::Decision),
        "a shown gate waits on the operator behind the Conductor's question"
    );
    command(
        &mut runtime,
        "sender",
        json!({"op": "decide", "line": null}),
    )
    .unwrap();
    let (key, node) = asked(&mut runtime).expect("a shown gate asks once the decision is free");
    assert_eq!(node.as_deref(), Some("fix"));
    assert_eq!(
        decision_views(&mut runtime),
        [(parser.clone(), "conductor")]
    );
    assert!(runtime.mission_answer_event("mission-1", key, Some(1), None, false));
    let (_, node) = asked(&mut runtime).expect("the next shown gate asks");
    assert_eq!(node.as_deref(), Some("docs"));
    assert_eq!(decision_views(&mut runtime), [(guide.clone(), "conductor")]);

    // Dropped, its question goes; taken up again, the node's gate waits for
    // a new showing.
    let patch = |runtime: &mut Runtime, status: &str| {
        command(
            runtime,
            "sender",
            json!({"op": "node", "node": "docs", "patch": {"status": status}}),
        )
        .unwrap();
    };
    // Dropped and taken up again before any health pass, the question of
    // the dropped work goes with the drop.
    patch(&mut runtime, "dropped");
    patch(&mut runtime, "working");
    assert_eq!(asked(&mut runtime), None);
    assert_eq!(
        node_view(&runtime, "docs").gate.unwrap().state,
        GateState::Ahead
    );
    command(
        &mut runtime,
        "sender",
        json!({"op": "gate_show", "node": "docs", "show": [guide]}),
    )
    .unwrap();
    assert_eq!(asked(&mut runtime).unwrap().1.as_deref(), Some("docs"));
}

/// PRD mission-human-gate D-11, B7, B21: an answer that is not `계속 진행`,
/// here written on the phone, leaves the gate open and sends its words to
/// the node's worker as a defect with where they came from; the node works
/// again and its gate asks anew once that line is met.
#[test]
fn a_fix_answer_goes_back_to_the_worker_and_the_gate_asks_again() {
    use crate::mission_criteria::{CriterionKind, GateVia, Role};
    use crate::missions::WakeEvent;
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    let key = reached_gate(&mut runtime);
    assert!(runtime.mission_answer_event_from(
        "mission-1",
        key,
        (
            None,
            Some("the error banner overlaps the map".into()),
            false
        ),
        GateVia::Phone,
    ));
    let mission = runtime.missions.book.get("mission-1").unwrap();
    assert!(mission.question.is_none());
    let fix = mission.node("fix").unwrap();
    let defect = fix.criteria.last().unwrap();
    assert_eq!(
        (
            defect.kind,
            defect.text.as_deref(),
            defect.found_by.as_deref(),
            defect.via,
            defect.by.as_ref().map(|by| by.role)
        ),
        (
            CriterionKind::Defect,
            Some("the error banner overlaps the map"),
            None,
            Some(GateVia::Phone),
            Some(Role::Operator)
        )
    );
    assert_eq!((fix.status, fix.reopened), (NodeStatus::Working, 1));
    let human = crate::mission_criteria::gate(&fix.criteria).unwrap();
    assert_eq!((human.state, human.asked), (CriterionState::Open, None));
    let fixes: Vec<Option<&str>> = mission
        .wakes
        .iter()
        .filter(|wake| wake.event == WakeEvent::GateFix)
        .map(|wake| wake.to.as_deref())
        .collect();
    assert_eq!(fixes, [None, Some("agent-2")]);
    let letter = crate::runtime::missions::wake_body(
        mission,
        mission
            .wakes
            .iter()
            .find(|wake| wake.event == WakeEvent::GateFix && wake.to.is_some())
            .unwrap(),
    );
    assert!(letter.contains("the error banner overlaps the map") && letter.contains(&defect.key));
    let line = defect.key.clone();

    // Not reached while the defect is open, asked again once it is met.
    runtime.drive_mission_health(crate::runtime::unix_milliseconds());
    assert!(
        runtime
            .missions
            .book
            .get("mission-1")
            .unwrap()
            .question
            .is_none()
    );
    command(
        &mut runtime,
        "recipient",
        record_of("fix", &line, json!({})),
    )
    .unwrap();
    runtime.drive_mission_health(crate::runtime::unix_milliseconds());
    let again = runtime
        .missions
        .book
        .get("mission-1")
        .unwrap()
        .question
        .as_ref()
        .unwrap()
        .key;
    assert!(again > key);
}

/// PRD mission-human-gate D-12, D-21, B8, B21: the Conductor relays the
/// operator's answer from its pane only with their words quoted; the pass
/// is recorded as given in the pane, and the same relay again changes
/// nothing.
#[test]
fn the_conductor_relays_a_gate_only_with_the_operators_words() {
    use crate::mission_criteria::GateVia;
    use crate::runtime::mission_gates::GateState;
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    reached_gate(&mut runtime);
    let relay = |said: &str| json!({"op": "gate", "node": "fix", "pass": true, "said": said});
    assert_eq!(
        command(&mut runtime, "sender", relay("  ")).unwrap_err(),
        "mission_gate_words_missing"
    );
    assert_eq!(
        command(&mut runtime, "recipient", relay("ㄱㄱ")).unwrap_err(),
        "mission_none"
    );
    let (shown, changed) = command(&mut runtime, "sender", relay("ㄱㄱ")).unwrap();
    assert!(changed);
    assert_eq!(shown["mission"]["nodes"][0]["gate"]["via"], "pane");
    let gate = node_view(&runtime, "fix").gate.unwrap();
    assert_eq!(
        (gate.state, gate.via, gate.said.as_deref()),
        (GateState::Passed, Some(GateVia::Pane), Some("ㄱㄱ"))
    );
    assert!(
        runtime
            .missions
            .book
            .get("mission-1")
            .unwrap()
            .decision
            .is_none()
    );
    assert!(!command(&mut runtime, "sender", relay("ㄱㄱ")).unwrap().1);
}

/// PRD mission-human-gate D-22, D-23, B11, B23: with no Conductor a gate
/// that waits is the mission's own raise to the operator, which offers no
/// way past it but the card, and a Conductor coming back takes it off,
/// since the decision on its row says it; a cancelled mission's gate asks
/// nothing.
#[test]
fn a_gate_with_no_conductor_is_raised_to_the_operator_until_one_comes_back() {
    use crate::missions::{AttentionReason, MissionEnd};
    use crate::runtime::mission_gates::GateState;
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    reached_gate(&mut runtime);
    let present = runtime.delivery_observations.remove("sender").unwrap();
    runtime.drive_mission_health(crate::runtime::unix_milliseconds());
    let view = node_view(&runtime, "fix");
    let attention = view.attention.as_ref().expect("raised to the operator");
    assert_eq!(attention.reason, AttentionReason::HumanGate);
    assert_eq!(attention.to, crate::missions::AttentionTo::Operator);
    assert!(attention.choices.is_empty());
    assert_eq!(view.gate.unwrap().state, GateState::Open);

    runtime
        .delivery_observations
        .insert("sender".into(), present);
    runtime.drive_mission_health(crate::runtime::unix_milliseconds());
    assert!(node_view(&runtime, "fix").attention.is_none());

    runtime
        .close_mission("mission-1", MissionEnd::Cancelled, None, "operator", 5)
        .unwrap();
    let view = node_view(&runtime, "fix");
    assert_eq!(view.gate.unwrap().state, GateState::Ahead);
    assert_eq!(mission_turn(&mut runtime), (vec![], vec![]));
}

/// A running mission whose deploy node `ship`, with its start gate, waits on
/// the change node `fix`, with a worker and a reviewer registered.
fn deploy_after_fix(runtime: &mut Runtime) {
    command(
        runtime,
        "sender",
        json!({"op": "create", "title": "Ship the site"}),
    )
    .unwrap();
    command(
        runtime,
        "sender",
        json!({"op": "plan", "plan": {"nodes": [
            {"key": "fix", "title": "Fix it", "kind": "change", "delivery": "pr",
             "criteria": ["the parser keeps v1 files"]},
            {"key": "ship", "title": "Deploy", "kind": "general", "preset": "deploy",
             "depends_on": ["fix"], "criteria": ["the site serves the fix"]},
        ]}}),
    )
    .unwrap();
    command(runtime, "sender", json!({"op": "start"})).unwrap();
    with_worker_and_reviewer(runtime);
}

/// The Conductor binding a worker to `deploy_after_fix`'s `ship`, or the
/// reason it is refused.
fn bind_deploy(runtime: &mut Runtime) -> Result<(), String> {
    command(
        runtime,
        "sender",
        json!({"op": "node", "node": "ship", "patch": {"agent_id": "agent-2", "status": "working"}}),
    )
    .map(|_| ())
    .map_err(|refused| crate::coordination::split_refusal(&refused).0.to_owned())
}

/// PRD node-presets D-06, D-09, B3: a deploy node's start gate waits ahead
/// while the node it depends on works and asks the operator once it is
/// done, through the gate's decision card, with the node waiting on that
/// decision; until the operator passes it no worker is bound or spawned
/// under the node (`mission_gate_before_start`), a fix answer leaves the
/// node planned with the words a line and no decision held, the gate asking
/// again once the Conductor recorded that line, and the pass lets the
/// Conductor start the node.
#[test]
fn a_start_gate_asks_once_its_node_could_start_and_holds_its_worker_until_passed() {
    use crate::mission_criteria::{CriterionKind, GateVia};
    use crate::missions::{GateWhen, WaitingOn};
    use crate::runtime::mission_gates::GateState;
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    deploy_after_fix(&mut runtime);
    let bind = bind_deploy;
    let gate = |runtime: &Runtime| {
        let view = node_view(runtime, "ship");
        let gate = view.gate.unwrap();
        (gate.state, gate.when, view.waiting_on)
    };
    runtime.drive_mission_health(crate::runtime::unix_milliseconds());
    assert_eq!(
        gate(&runtime),
        (
            GateState::Ahead,
            GateWhen::Start,
            Some(WaitingOn::Nodes {
                keys: vec!["fix".into()]
            })
        )
    );
    assert_eq!(asked_gate(&runtime), None);
    assert_eq!(bind(&mut runtime), Err("mission_gate_before_start".into()));
    // The early OK is an end gate's: a start gate takes no pass before it asks.
    assert_eq!(
        crate::coordination::split_refusal(
            &command(
                &mut runtime,
                "sender",
                json!({"op": "gate", "node": "ship", "pass": true, "said": "ㄱㄱ"}),
            )
            .unwrap_err()
        )
        .0,
        "mission_gate_not_open"
    );
    // Nor is it shown early: it asks by itself once its node could start.
    let mockup = project_view(&mut runtime, "/checkouts/fixture/mockup.html");
    assert_eq!(
        crate::coordination::split_refusal(
            &command(
                &mut runtime,
                "sender",
                json!({"op": "gate_show", "node": "ship", "show": [mockup]}),
            )
            .unwrap_err()
        )
        .0,
        "mission_gate_not_open"
    );
    runtime.missions.book.get_mut("mission-1").unwrap().nodes[0].status = NodeStatus::Done;
    runtime.missions.book_edit += 1;
    runtime.drive_mission_health(crate::runtime::unix_milliseconds());
    let (line, asked) = asked_gate(&runtime).expect("a start gate reached asks");
    assert!(line.contains("whether to deploy"), "{line}");
    assert_eq!(asked.as_deref(), Some("ship"));
    assert_eq!(
        gate(&runtime),
        (GateState::Open, GateWhen::Start, Some(WaitingOn::Decision))
    );
    assert_eq!(bind(&mut runtime), Err("mission_gate_before_start".into()));
    let refused = runtime
        .mission_intent_refusal("mission-1", "mission-1:ship")
        .unwrap();
    assert_eq!(
        crate::coordination::split_refusal(&refused),
        ("mission_gate_before_start", Some("ship"))
    );
    // The operator's fix keeps the node planned, the words a line, and the
    // gate quiet until the Conductor made the fix and recorded it.
    let key = runtime
        .missions
        .book
        .get("mission-1")
        .unwrap()
        .question
        .as_ref()
        .unwrap()
        .key;
    assert!(runtime.mission_answer_event_from(
        "mission-1",
        key,
        (None, Some("버전 번호를 1.2.8로".into()), false),
        GateVia::Card,
    ));
    runtime.drive_mission_health(crate::runtime::unix_milliseconds());
    let ship = runtime
        .missions
        .book
        .get("mission-1")
        .unwrap()
        .node("ship")
        .unwrap()
        .state
        .clone();
    assert_eq!(
        (ship.status, ship.reopened, ship.agent_id.as_deref()),
        (NodeStatus::Planned, 0, None)
    );
    let defect = ship.criteria.last().unwrap();
    assert_eq!(
        (defect.kind, defect.text.as_deref()),
        (CriterionKind::Defect, Some("버전 번호를 1.2.8로"))
    );
    assert_eq!(asked_gate(&runtime), None, "no decision held for the fix");
    assert_ne!(gate(&runtime).0, GateState::Open);
    assert_eq!(bind(&mut runtime), Err("mission_gate_before_start".into()));
    let defect = defect.key.clone();
    command(
        &mut runtime,
        "sender",
        record_of("ship", &defect, json!({})),
    )
    .unwrap();
    runtime.drive_mission_health(crate::runtime::unix_milliseconds());
    assert!(asked_gate(&runtime).is_some(), "the start gate asks again");
    assert_eq!(gate(&runtime).0, GateState::Open);
    assert_eq!(bind(&mut runtime), Err("mission_gate_before_start".into()));
    // The pass lets the Conductor start it.
    let key = runtime
        .missions
        .book
        .get("mission-1")
        .unwrap()
        .question
        .as_ref()
        .unwrap()
        .key;
    assert!(runtime.mission_answer_event_from(
        "mission-1",
        key,
        (Some(1), None, false),
        GateVia::Card
    ));
    assert_eq!(gate(&runtime).0, GateState::Passed);
    assert_eq!(
        runtime.mission_intent_refusal("mission-1", "mission-1:ship"),
        None
    );
    assert_eq!(bind(&mut runtime), Ok(()));
    assert_eq!(asked_gate(&runtime), None);
}

/// PRD node-presets B3 with mission-human-gate D-12, D-21: once a start
/// gate is open the Conductor relays the operator's OK from its pane as the
/// card takes it: the pass keeps their words as given in the pane, the
/// gate's question goes, and the node can start; before the node it depends
/// on is done the same relay is refused and passes nothing, and relaying it
/// again after the pass changes nothing.
#[test]
fn an_open_start_gate_takes_the_operators_ok_relayed_from_the_pane() {
    use crate::mission_criteria::GateVia;
    use crate::runtime::mission_gates::GateState;
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    deploy_after_fix(&mut runtime);
    let relay = json!({"op": "gate", "node": "ship", "pass": true, "said": "배포해도 돼"});
    runtime.drive_mission_health(crate::runtime::unix_milliseconds());
    assert_eq!(
        crate::coordination::split_refusal(
            &command(&mut runtime, "sender", relay.clone()).unwrap_err()
        )
        .0,
        "mission_gate_not_open"
    );
    assert_eq!(
        node_view(&runtime, "ship").gate.unwrap().state,
        GateState::Ahead
    );

    runtime.missions.book.get_mut("mission-1").unwrap().nodes[0].status = NodeStatus::Done;
    runtime.missions.book_edit += 1;
    runtime.drive_mission_health(crate::runtime::unix_milliseconds());
    assert_eq!(
        asked_gate(&runtime).and_then(|(_, node)| node).as_deref(),
        Some("ship")
    );
    assert_eq!(
        bind_deploy(&mut runtime),
        Err("mission_gate_before_start".into())
    );

    let (shown, changed) = command(&mut runtime, "sender", relay.clone()).unwrap();
    assert!(changed);
    assert_eq!(shown["mission"]["nodes"][1]["gate"]["via"], "pane");
    let gate = node_view(&runtime, "ship").gate.unwrap();
    assert_eq!(
        (gate.state, gate.via, gate.said.as_deref()),
        (GateState::Passed, Some(GateVia::Pane), Some("배포해도 돼"))
    );
    assert_eq!(asked_gate(&runtime), None);
    assert!(
        runtime
            .missions
            .book
            .get("mission-1")
            .unwrap()
            .question
            .is_none()
    );
    assert_eq!(bind_deploy(&mut runtime), Ok(()));
    assert!(!command(&mut runtime, "sender", relay).unwrap().1);
}

/// PRD node-presets D-06 (review F1): a dropped node behind a start gate
/// goes back to work only past that gate: the Conductor's set is refused,
/// and the operator's own Resume goes past it as their word, so no node
/// works behind a start gate that can no longer ask.
#[test]
fn a_dropped_node_behind_a_start_gate_works_again_only_past_it() {
    use crate::missions::OperatorAction;
    use crate::runtime::mission_gates::GateState;
    use crate::runtime::mission_health::MissionAttentionPayload;
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Ship the site"}),
    )
    .unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "plan", "plan": {"nodes": [
            {"key": "fix", "title": "Fix it", "kind": "change", "delivery": "pr",
             "criteria": ["the parser keeps v1 files"]},
            {"key": "ship", "title": "Deploy", "kind": "general", "preset": "deploy",
             "criteria": ["the site serves the fix"]},
        ]}}),
    )
    .unwrap();
    command(&mut runtime, "sender", json!({"op": "start"})).unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "ship", "patch": {"status": "dropped"}}),
    )
    .unwrap();
    let refused = command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "ship", "patch": {"status": "working"}}),
    )
    .unwrap_err();
    assert_eq!(
        crate::coordination::split_refusal(&refused).0,
        "mission_gate_before_start"
    );
    assert!(runtime.mission_attention_event(MissionAttentionPayload {
        mission: "mission-1".into(),
        node: "ship".into(),
        action: OperatorAction::Resume,
        since_unix_ms: None,
    }));
    let ship = runtime
        .missions
        .book
        .get("mission-1")
        .unwrap()
        .node("ship")
        .unwrap()
        .state
        .clone();
    assert_eq!(ship.status, NodeStatus::Working);
    assert!(!ship.waits_to_start());
    assert_eq!(
        node_view(&runtime, "ship").gate.unwrap().state,
        GateState::Passed
    );
}

fn two_gates(fix: Value, docs: Value) -> Value {
    let mut plan = criteria_plan();
    plan["plan"]["nodes"][0]["gate"] = fix;
    plan["plan"]["nodes"][1]["gate"] = docs;
    plan
}

/// The look the mission's open decision asks about, and its node.
fn asked_gate(runtime: &Runtime) -> Option<(String, Option<String>)> {
    let mission = runtime.missions.book.get("mission-1").unwrap();
    mission
        .question
        .as_ref()
        .zip(mission.decision.clone())
        .map(|(question, line)| (line, question.node.clone()))
}

/// PRD bot-thread-conductor D-19, B21 (PRD mission-human-gate D-15, B14,
/// B24): a gate that asks the operator, or that they passed, is theirs
/// whoever conducts. A plan that takes it away, or changes one they passed,
/// is refused `mission_gate_operator_only` and its question stays, while the
/// plan's other changes to the same node go through; a gate that asks may
/// be reworded and asks again in its new words; a gate still ahead is the
/// plan's as before; and a question of the Conductor's own stays through a
/// replan of a gate.
#[test]
fn a_gate_that_asks_or_passed_stays_through_a_replan() {
    use crate::runtime::mission_gates::GateState;
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Fix the bug"}),
    )
    .unwrap();
    command(
        &mut runtime,
        "sender",
        two_gates(json!("the parser on a v1 file"), json!("the guide page")),
    )
    .unwrap();
    command(&mut runtime, "sender", json!({"op": "start"})).unwrap();
    // Ahead, before its node works: the plan's to change.
    command(
        &mut runtime,
        "sender",
        two_gates(
            json!("the parser on a v1 file"),
            json!("the guide's first page"),
        ),
    )
    .unwrap();
    // The worker's own lines met and its review still open: the gate asks,
    // and its pass leaves the node at work.
    with_worker_and_reviewer(&mut runtime);
    checkout_at(&mut runtime, HEAD);
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "fix", "patch": {"status": "working", "agent_id": "agent-2", "pr": 7, "reviewer": "agent-3"}}),
    )
    .unwrap();
    command(&mut runtime, "recipient", record_of("fix", "c1", json!({}))).unwrap();
    command(
        &mut runtime,
        "recipient",
        record_of("fix", "check", json!({"commit": HEAD})),
    )
    .unwrap();
    runtime.drive_mission_health(crate::runtime::unix_milliseconds());
    let fix_asks = Some((
        "Check the parser on a v1 file and tell me".to_owned(),
        Some("fix".to_owned()),
    ));
    assert_eq!(asked_gate(&runtime), fix_asks);
    let refused = |runtime: &mut Runtime, plan: Value| {
        let refused = command(runtime, "sender", plan).unwrap_err();
        let (code, node) = crate::coordination::split_refusal(&refused);
        (code.to_owned(), node.map(str::to_owned))
    };
    let gate_refusal = (
        "mission_gate_operator_only".to_owned(),
        Some("fix".to_owned()),
    );

    // Taken away while it asks, or moved before the start of a node already
    // at work (which the plan's own rule refuses too): refused as the
    // operator's, and its question stays.
    assert_eq!(
        refused(
            &mut runtime,
            two_gates(Value::Null, json!("the guide's first page"))
        ),
        gate_refusal
    );
    assert_eq!(
        refused(
            &mut runtime,
            two_gates(
                json!({"look": "the parser on a v1 file", "when": "start"}),
                json!("the guide's first page")
            )
        ),
        gate_refusal
    );
    assert_eq!(asked_gate(&runtime), fix_asks);

    // The plan's other change to the node goes through with the gate as it
    // stands, which still asks.
    let mut retitled = two_gates(
        json!("the parser on a v1 file"),
        json!("the guide's first page"),
    );
    retitled["plan"]["nodes"][0]["title"] = json!("Fix the parser");
    command(&mut runtime, "sender", retitled).unwrap();
    assert_eq!(node_view(&runtime, "fix").title, "Fix the parser");
    assert_eq!(asked_gate(&runtime), fix_asks);

    // Reworded while it asks: still the node's gate, asking again in its
    // new words.
    let mut reworded = two_gates(
        json!("the parser on a v2 file"),
        json!("the guide's first page"),
    );
    reworded["plan"]["nodes"][0]["title"] = json!("Fix the parser");
    command(&mut runtime, "sender", reworded).unwrap();
    assert!(asked_gate(&runtime).is_none());
    runtime.drive_mission_health(crate::runtime::unix_milliseconds());
    assert_eq!(
        asked_gate(&runtime),
        Some((
            "Check the parser on a v2 file and tell me".into(),
            Some("fix".into())
        ))
    );

    // Passed on the card: the operator's pass stands through any replan.
    let key = runtime
        .missions
        .book
        .get("mission-1")
        .unwrap()
        .question
        .as_ref()
        .unwrap()
        .key;
    assert!(runtime.mission_answer_event("mission-1", key, Some(1), None, false));
    for plan in [
        two_gates(Value::Null, json!("the guide's first page")),
        two_gates(
            json!("the parser on a v3 file"),
            json!("the guide's first page"),
        ),
    ] {
        let mut plan = plan;
        plan["plan"]["nodes"][0]["title"] = json!("Fix the parser");
        assert_eq!(refused(&mut runtime, plan), gate_refusal);
        let gate = node_view(&runtime, "fix").gate.unwrap();
        assert_eq!(
            (gate.state, gate.look.as_str()),
            (GateState::Passed, "the parser on a v2 file")
        );
    }

    assert_eq!(node_view(&runtime, "fix").status, NodeStatus::Working);

    // The Conductor's own question stays through a replan of a gate still
    // ahead.
    command(
        &mut runtime,
        "sender",
        json!({"op": "decide", "line": "Which name should the guide use?"}),
    )
    .unwrap();
    let mut later = two_gates(
        json!("the parser on a v2 file"),
        json!("the guide's last page"),
    );
    later["plan"]["nodes"][0]["title"] = json!("Fix the parser");
    command(&mut runtime, "sender", later).unwrap();
    runtime.drive_mission_health(crate::runtime::unix_milliseconds());
    assert_eq!(
        asked_gate(&runtime),
        Some(("Which name should the guide use?".into(), None))
    );
}

/// PRD bot-thread-conductor D-19, B21: a gate that asks or that passed is
/// not swapped by a replan that changes its node's preset (which would give
/// the node the new preset's gate), nor taken out with its node, whoever
/// conducts; a retitle of the node goes through. Giving the node's work up is
/// `--status dropped`, which leaves its gate unanswered, never passed.
#[test]
fn a_replan_neither_swaps_nor_drops_a_gate_that_asks_or_passed() {
    use crate::mission_criteria::{CriterionKind, CriterionState};
    use crate::runtime::mission_gates::GateState;
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    let gated = |key: &str, preset: &str, title: &str| {
        json!({"key": key, "title": title, "kind": "general", "preset": preset,
               "criteria": ["it is live"]})
    };
    let plan = |nodes: Vec<Value>| json!({"op": "plan", "plan": {"nodes": nodes}});
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Ship the site"}),
    )
    .unwrap();
    command(
        &mut runtime,
        "sender",
        plan(vec![
            gated("deploy", "deploy", "Deploy"),
            gated("release", "deploy", "Release"),
        ]),
    )
    .unwrap();
    command(&mut runtime, "sender", json!({"op": "start"})).unwrap();
    runtime.drive_mission_health(crate::runtime::unix_milliseconds());
    let asked = |runtime: &Runtime| asked_gate(runtime).and_then(|(_, node)| node);
    assert_eq!(asked(&runtime).as_deref(), Some("deploy"));
    let refusal = |runtime: &mut Runtime, nodes: Vec<Value>| {
        let refused = command(runtime, "sender", plan(nodes)).unwrap_err();
        let (code, node) = crate::coordination::split_refusal(&refused);
        (code.to_owned(), node.map(str::to_owned))
    };
    let operator_only = |node: &str| {
        (
            "mission_gate_operator_only".to_owned(),
            Some(node.to_owned()),
        )
    };
    // The asking gate swapped for the research preset's (none), and the
    // waiting one left out with its node.
    assert_eq!(
        refusal(
            &mut runtime,
            vec![
                gated("deploy", "research", "Deploy"),
                gated("release", "deploy", "Release")
            ]
        ),
        operator_only("deploy")
    );
    assert_eq!(
        refusal(&mut runtime, vec![gated("deploy", "deploy", "Deploy")]),
        operator_only("release")
    );
    // The same gate named on other work (another preset) is no reword: the
    // operator would look at something else.
    let look = node_view(&runtime, "deploy").gate.unwrap().look;
    let mut same_gate = gated("deploy", "research", "Deploy");
    same_gate["gate"] = json!({"look": look, "when": "start"});
    assert_eq!(
        refusal(
            &mut runtime,
            vec![same_gate, gated("release", "deploy", "Release")]
        ),
        operator_only("deploy")
    );
    assert_eq!(asked(&runtime).as_deref(), Some("deploy"));
    command(
        &mut runtime,
        "sender",
        plan(vec![
            gated("deploy", "deploy", "Deploy the site"),
            gated("release", "deploy", "Release"),
        ]),
    )
    .unwrap();
    assert_eq!(node_view(&runtime, "deploy").title, "Deploy the site");
    assert_eq!(asked(&runtime).as_deref(), Some("deploy"));

    // Passed on the card: a preset change is refused as well.
    let key = runtime
        .missions
        .book
        .get("mission-1")
        .unwrap()
        .question
        .as_ref()
        .unwrap()
        .key;
    assert!(runtime.mission_answer_event("mission-1", key, Some(1), None, false));
    assert_eq!(
        node_view(&runtime, "deploy").gate.unwrap().state,
        GateState::Passed
    );
    assert_eq!(
        refusal(
            &mut runtime,
            vec![
                gated("deploy", "research", "Deploy the site"),
                gated("release", "deploy", "Release")
            ]
        ),
        operator_only("deploy")
    );

    // Dropped, the waiting gate's node gives its work up and the gate stays
    // unanswered.
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "release", "patch": {"status": "dropped"}}),
    )
    .unwrap();
    let mission = runtime.missions.book.get("mission-1").unwrap();
    let release = mission.node("release").unwrap();
    assert_eq!(release.status, NodeStatus::Dropped);
    assert_eq!(
        release
            .criteria
            .iter()
            .find(|line| line.kind == CriterionKind::Human)
            .map(|line| line.state),
        Some(CriterionState::Open)
    );
    assert!(
        mission
            .question
            .as_ref()
            .is_none_or(|question| question.node.as_deref() != Some("release"))
    );
}

/// PRD mission-human-gate D-21, mission-node-simple D-15 (review F2): the
/// operator's `끝으로` on a raise goes past the node's open lines and passes
/// its gate through the gate's one entry, as their answer from the card
/// with its words, and the Conductor is told the gate passed.
#[test]
fn the_operators_done_passes_a_gate_through_its_one_entry() {
    use crate::mission_criteria::{CriterionState, GateVia};
    use crate::missions::WakeEvent;
    use crate::runtime::mission_gates::GateState;
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    let now = crate::runtime::unix_milliseconds();
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Fix the bug"}),
    )
    .unwrap();
    command(&mut runtime, "sender", gated_plan()).unwrap();
    command(&mut runtime, "sender", json!({"op": "start"})).unwrap();
    with_worker_and_reviewer(&mut runtime);
    checkout_at(&mut runtime, HEAD);
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "fix", "patch": {"status": "working", "agent_id": "agent-2", "pr": 7}}),
    )
    .unwrap();
    let merged = github(vec![pull(7, HEAD, PullRequestBadge::Merged, None)], false);
    runtime.github = merged.clone();
    runtime.note_mission_pulls(crate::node::TEST_NODE, &merged);
    runtime.drive_mission_health(now);
    assert!(node_view(&runtime, "fix").attention.is_some());

    operator_chose(&mut runtime, "fix", "done");
    let fix = node_view(&runtime, "fix");
    assert_eq!(fix.status, NodeStatus::Done);
    let gate = fix.gate.unwrap();
    assert_eq!(
        (gate.state, gate.via, gate.said.as_deref()),
        (
            GateState::Passed,
            Some(GateVia::Card),
            Some("your decision")
        )
    );
    assert!(
        fix.criteria
            .iter()
            .filter(|line| line.key != "human")
            .all(|line| line.state != CriterionState::Open)
    );
    let mission = runtime.missions.book.get("mission-1").unwrap();
    assert!(
        mission
            .wakes
            .iter()
            .any(|wake| wake.event == WakeEvent::GatePassed && wake.node == "fix")
    );
}

/// A delay ends by itself: one set with `--for` at its end, and one a build
/// before that end kept is given a day from the first judgment.
#[test]
fn a_mission_delay_ends_by_itself() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Fix the bug"}),
    )
    .unwrap();
    command(&mut runtime, "sender", criteria_plan()).unwrap();
    command(&mut runtime, "sender", json!({"op": "start"})).unwrap();
    let minute = 60_000;
    let now = crate::runtime::unix_milliseconds();
    command(
        &mut runtime,
        "sender",
        json!({"op": "delay", "line": "disk", "for_minutes": 30}),
    )
    .unwrap();
    let delay = |runtime: &Runtime| {
        let mission = runtime.missions.book.get("mission-1").unwrap();
        (mission.delay.clone(), mission.delay_until_unix_ms)
    };
    let until = delay(&runtime).1.expect("a delay has an end");
    assert!(until >= now + 30 * minute);
    runtime.stall_missions(until - 1);
    assert_eq!(delay(&runtime).0.as_deref(), Some("disk"));
    assert!(runtime.stall_missions(until));
    assert_eq!(delay(&runtime), (None, None));
    // A delay a build before its end kept is given a day when the book is
    // read, so its nodes wait from the first judgment: a review failed at
    // its limit warns nothing (review of with-hide/hide#2750, S3).
    let mut book = runtime.missions.book.clone();
    let kept = &mut book.missions[0];
    kept.delay = Some("usage".into());
    kept.delay_until_unix_ms = None;
    kept.nodes[0].status = crate::missions::NodeStatus::Working;
    let review = kept.nodes[0]
        .criteria
        .iter_mut()
        .find(|line| line.key == "review")
        .unwrap();
    review.rounds = 3;
    review.state = crate::mission_criteria::CriterionState::Fail;
    super::super::missions::settle_endless_delays(&mut book, until);
    let kept = &book.missions[0];
    assert_eq!(kept.delay_until_unix_ms, Some(until + 24 * 60 * minute));
    assert!(kept.wait_of(kept.node_at(0)).is_some());
    assert!(crate::mission_health::warn_acts(kept, None, &[], &[], until).is_empty());
    // A delay with no end is refused.
    assert!(
        command(
            &mut runtime,
            "sender",
            json!({"op": "delay", "line": "disk"})
        )
        .is_err()
    );
}

/// A node that could start and was not is raised to its Conductor twenty
/// minutes after the minute decision first saw it, not a moment before, and
/// a delay set meanwhile starts that clock again once it is lifted.
#[test]
fn a_node_not_started_is_raised_twenty_minutes_after_it_was_first_seen() {
    use crate::missions::AttentionReason;
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Fix the bug"}),
    )
    .unwrap();
    command(&mut runtime, "sender", criteria_plan()).unwrap();
    command(&mut runtime, "sender", json!({"op": "start"})).unwrap();
    let minute = 60_000;
    let raised = |runtime: &Runtime| {
        runtime.missions.book.get("mission-1").unwrap().nodes[0]
            .attention
            .as_ref()
            .map(|attention| attention.reason)
    };
    let t0 = crate::runtime::unix_milliseconds();
    runtime.stall_missions(t0);
    // A delay holds it for a while: no clock runs, and lifting it starts one.
    runtime.stall_missions(t0 + 10 * minute);
    command(
        &mut runtime,
        "sender",
        json!({"op": "delay", "line": "disk", "for_minutes": 30}),
    )
    .unwrap();
    runtime.stall_missions(t0 + 15 * minute);
    command(&mut runtime, "sender", json!({"op": "delay", "line": null})).unwrap();
    let lifted = t0 + 16 * minute;
    runtime.stall_missions(lifted);
    runtime.stall_missions(lifted + 20 * minute - 1);
    assert_eq!(raised(&runtime), None);
    assert!(runtime.stall_missions(lifted + 20 * minute));
    assert_eq!(raised(&runtime), Some(AttentionReason::NotStarted));
    let letters = |runtime: &Runtime| {
        let mission = runtime.missions.book.get("mission-1").unwrap();
        mission
            .wakes
            .iter()
            .filter(|wake| {
                wake.event == crate::missions::WakeEvent::Attention && wake.node == "fix"
            })
            .map(|wake| super::super::missions::wake_intent(mission, wake))
            .collect::<Vec<_>>()
    };
    let first = letters(&runtime);
    assert_eq!(first.len(), 1, "one letter to the Conductor");
    // Held, the stall goes; standing again after, it is a new one with a
    // letter of its own.
    let held = lifted + 21 * minute;
    command(
        &mut runtime,
        "sender",
        json!({"op": "delay", "line": "disk", "for_minutes": 30}),
    )
    .unwrap();
    runtime.drive_mission_health(held);
    assert_eq!(raised(&runtime), None);
    command(&mut runtime, "sender", json!({"op": "delay", "line": null})).unwrap();
    runtime.drive_mission_health(held + minute);
    runtime.stall_missions(held + minute);
    assert!(runtime.stall_missions(held + 21 * minute));
    assert_eq!(raised(&runtime), Some(AttentionReason::NotStarted));
    let again = letters(&runtime);
    assert!(
        again.iter().any(|letter| !first.contains(letter)),
        "{first:?} then {again:?}"
    );
    // A full cap takes it off with its waiting letter; once a place is
    // free it stands again from then, as a new one.
    let full = held + 22 * minute;
    let mission = runtime.missions.book.get_mut("mission-1").unwrap();
    assert!(super::super::mission_health::lower_not_started(
        mission, full
    ));
    assert_eq!(raised(&runtime), None);
    assert!(letters(&runtime).is_empty(), "its letter went with it");
    runtime.stall_missions(full + minute);
    runtime.stall_missions(full + 21 * minute - 1);
    assert_eq!(raised(&runtime), None);
    assert!(runtime.stall_missions(full + 21 * minute));
    assert_eq!(raised(&runtime), Some(AttentionReason::NotStarted));
    let third = letters(&runtime);
    assert!(
        third.iter().all(|letter| !again.contains(letter)),
        "{again:?} then {third:?}"
    );
}

/// A node not yet started is held for a while: it raises no stall, it
/// cannot start, and its hold ends by itself; a node at work is not held.
#[test]
fn a_held_node_raises_no_stall_cannot_start_and_ends_by_itself() {
    use crate::missions::AttentionReason;
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Fix the bug"}),
    )
    .unwrap();
    command(&mut runtime, "sender", criteria_plan()).unwrap();
    command(&mut runtime, "sender", json!({"op": "start"})).unwrap();
    let minute = 60_000;
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "fix", "patch": {"hold": {"why": "tonight", "for_minutes": 30}}}),
    )
    .unwrap();
    let node = |runtime: &Runtime| runtime.missions.book.get("mission-1").unwrap().nodes[0].clone();
    let until = node(&runtime).hold.expect("held").until_unix_ms;
    let refused = command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "fix", "patch": {"status": "working"}}),
    )
    .unwrap_err();
    assert!(refused.contains("mission_node_held"), "{refused}");
    // Held, it raises nothing however long it waits.
    runtime.stall_missions(until - 25 * minute);
    runtime.stall_missions(until - 1);
    assert_eq!(node(&runtime).attention, None);
    // Its end lifts it, and it is counted from then.
    assert!(runtime.stall_missions(until));
    assert_eq!(node(&runtime).hold, None);
    runtime.stall_missions(until + 20 * minute - 1);
    assert_eq!(node(&runtime).attention, None);
    runtime.stall_missions(until + 20 * minute);
    assert_eq!(
        node(&runtime).attention.map(|attention| attention.reason),
        Some(AttentionReason::NotStarted)
    );
}

/// Operator decision 2026-12-24, replacing the 2026-11-10 one that held only
/// a node not started: a node at work says why its merge waits and until
/// when, which its card and `hide mission show` read, and goes on taking its
/// Conductor's changes; a node done or dropped has nothing left to hold.
#[test]
fn a_node_at_work_says_why_its_merge_waits() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    running_criteria_mission(&mut runtime);
    let hold = json!({"op": "node", "node": "fix", "patch": {"hold": {"why": "after the release", "for_minutes": 30}}});
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "fix", "patch": {"status": "working", "agent_id": "agent-2"}}),
    )
    .unwrap();
    command(&mut runtime, "sender", hold.clone()).unwrap();
    let wait = node_view(&runtime, "fix").wait.expect("the merge is held");
    assert_eq!(
        (wait.why.as_str(), wait.mission),
        ("after the release", false)
    );
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "fix", "patch": {"line": "the paired docs go first"}}),
    )
    .unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "fix", "patch": {"hold": null}}),
    )
    .unwrap();
    assert!(node_view(&runtime, "fix").wait.is_none());
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "fix", "patch": {"status": "dropped"}}),
    )
    .unwrap();
    let refused = command(&mut runtime, "sender", hold).unwrap_err();
    assert!(refused.contains("mission_node_finished"), "{refused}");
}

/// Desk's mission card marks the operator's turn and a delay as every
/// mission chip does: a decision while the mission is open, its delay, and
/// nothing of either once it closed.
#[test]
fn a_desk_mission_card_says_the_operators_turn_and_the_delay() {
    use crate::model::DeskMissionTurn;
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Fix the bug"}),
    )
    .unwrap();
    command(&mut runtime, "sender", criteria_plan()).unwrap();
    command(&mut runtime, "sender", json!({"op": "start"})).unwrap();
    let card = |runtime: &Runtime| {
        crate::runtime::desk::jobs::desk_job_mission(&runtime.mission_view_of("mission-1").unwrap())
    };
    assert_eq!((card(&runtime).turn, card(&runtime).delay), (None, None));
    command(
        &mut runtime,
        "sender",
        json!({"op": "decide", "line": "Which base?", "options": ["main", "#1503"]}),
    )
    .unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "delay", "line": "disk", "for_minutes": 30}),
    )
    .unwrap();
    assert_eq!(
        (card(&runtime).turn, card(&runtime).delay),
        (Some(DeskMissionTurn::Decision), Some("disk".to_owned()))
    );
}

/// A hold, on a node or the whole mission, set and lifted between two
/// judgments still counts the stall again from then: the clock that stood
/// before it is not reused.
#[test]
fn a_hold_set_and_lifted_between_judgments_counts_the_stall_again() {
    use crate::missions::AttentionReason;
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Fix the bug"}),
    )
    .unwrap();
    command(&mut runtime, "sender", criteria_plan()).unwrap();
    command(&mut runtime, "sender", json!({"op": "start"})).unwrap();
    let minute = 60_000;
    let raised = |runtime: &Runtime| {
        runtime.missions.book.get("mission-1").unwrap().nodes[0]
            .attention
            .as_ref()
            .map(|attention| attention.reason)
    };
    let t0 = crate::runtime::unix_milliseconds();
    runtime.stall_missions(t0);
    command(
        &mut runtime,
        "sender",
        json!({"op": "delay", "line": "disk", "for_minutes": 30}),
    )
    .unwrap();
    command(&mut runtime, "sender", json!({"op": "delay", "line": null})).unwrap();
    runtime.stall_missions(t0 + 20 * minute);
    assert_eq!(raised(&runtime), None);
    for patch in [
        json!({"hold": {"why": "tonight", "for_minutes": 30}}),
        json!({"hold": null}),
    ] {
        command(
            &mut runtime,
            "sender",
            json!({"op": "node", "node": "fix", "patch": patch}),
        )
        .unwrap();
    }
    runtime.stall_missions(t0 + 39 * minute);
    runtime.stall_missions(t0 + 58 * minute);
    assert_eq!(raised(&runtime), None);
    runtime.stall_missions(t0 + 59 * minute);
    assert_eq!(raised(&runtime), Some(AttentionReason::NotStarted));
}

/// A held node's worker is not spawned, and outside work is never held:
/// a hold on an outside node is refused, and replanning a held node as
/// outside work drops its hold.
#[test]
fn a_held_node_is_not_spawned_and_outside_work_is_never_held() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    let conductor = fixture.conductor.clone();
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Fix the bug", "cap": 3}),
    )
    .unwrap();
    command(&mut runtime, "sender", criteria_plan()).unwrap();
    command(&mut runtime, "sender", json!({"op": "start"})).unwrap();
    let hold = json!({"hold": {"why": "tonight", "for_minutes": 30}});
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "docs", "patch": hold}),
    )
    .unwrap();
    let refused = prepare_spawn_of(
        &mut runtime,
        &conductor,
        None,
        "mission-1:docs",
        Some("Write it."),
    )
    .unwrap_err();
    assert!(refused.contains("mission_node_held"), "{refused}");
    // The same rule stops it again where its place is reserved.
    assert!(
        runtime
            .mission_intent_refusal("mission-1", "mission-1:docs")
            .is_some()
    );
    assert!(
        runtime
            .mission_intent_refusal("mission-1", "mission-1:fix")
            .is_none()
    );
    command(
        &mut runtime,
        "sender",
        json!({"op": "plan", "plan": {"check": "cargo test", "nodes": [
            {"key": "fix", "title": "Fix it", "kind": "change", "delivery": "pr",
             "criteria": ["the parser keeps v1 files"],
             "checks": [{"as": "review", "by": [{"agent": "codex", "model": "gpt-6-astra"}]}]},
            {"key": "docs", "title": "Docs", "kind": "wait", "wait": {"branch": "feat/docs"}},
        ]}}),
    )
    .unwrap();
    let docs = runtime.missions.book.get("mission-1").unwrap().nodes[1].clone();
    assert_eq!((docs.key.as_str(), docs.hold), ("docs", None));
    let refused = command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "docs", "patch": hold}),
    )
    .unwrap_err();
    assert!(refused.contains("mission_wait_invalid"), "{refused}");
}

/// Mission-55 c1 and the shelving contract: creating mission 129 succeeds,
/// older closed missions stay findable, show reads without loading a cache,
/// and reopening keeps its original history and Conductor checks.
#[test]
fn a_129th_mission_is_created_and_a_shelved_mission_is_found_shown_and_reopened() {
    use crate::mission_events::{EventKind, MissionEventStore};
    use crate::mission_store::{MissionFiles, MissionStore, Restored};
    let fixture = conducting();
    let state = fixture._root.path().join("mission-state");
    let store = MissionStore::new(&state);
    let files = MissionFiles::new(store.dir().to_owned(), None);
    {
        let mut runtime = fixture.runtime.lock().unwrap();
        runtime.install_mission_store(store, Restored::Fresh);
        runtime.install_mission_events(
            MissionEventStore::with_book(hide_kit::layout::mission_histories(&state), files),
            Default::default(),
        );
        for n in 1..=129 {
            let (created, _) = command(
                &mut runtime,
                "sender",
                json!({"op": "create", "title": format!("Work {n}")}),
            )
            .unwrap();
            assert_eq!(created["mission"]["id"], format!("mission-{n}"));
            command(&mut runtime, "sender", plan()).unwrap();
            command(&mut runtime, "sender", json!({"op": "start"})).unwrap();
            without_gate(&mut runtime);
            command(
                &mut runtime,
                "sender",
                json!({"op": "close", "end": "done", "report": "The work is finished."}),
            )
            .unwrap();
        }
        let (list, _) = command(&mut runtime, "sender", json!({"op": "list"})).unwrap();
        assert_eq!(list["items"].as_array().unwrap().len(), 129);
        assert_eq!(list["items"][0]["id"], "mission-1");
        assert_eq!(list["items"][0]["title"], "Work 1");
        assert_eq!(list["items"][0]["project"], PROJECT);
        assert_eq!(list["items"][0]["shelved"], true);
        runtime.refresh_missions();
        assert_eq!(runtime.snapshot.missions.items.len(), 128);
        assert!(
            !runtime
                .snapshot
                .missions
                .items
                .iter()
                .any(|mission| mission.id == "mission-1")
        );
    }
    let execute = |pane: &str, value: Value| {
        let command: MissionCommand = serde_json::from_value(value).unwrap();
        let read = fixture.runtime.lock().unwrap().shelved_files(&command);
        let read = read.map(|read| read.read());
        let actor = Actor {
            pane_id: pane.into(),
            name: pane.into(),
            kind: "codex".into(),
            device_id: crate::node::TEST_NODE.into(),
            session: None,
        };
        fixture.runtime.lock().unwrap().mission_command_with(
            crate::node::TEST_NODE,
            pane,
            &authority(&actor).context,
            command,
            read,
        )
    };
    let (shown, _) = execute("sender", json!({"op": "show", "mission": "mission-1"})).unwrap();
    assert_eq!(shown["mission"]["title"], "Work 1");
    let (positional, _) = execute("sender", json!({"op": "show", "node": "mission-1"})).unwrap();
    assert_eq!(positional["mission"]["id"], "mission-1");
    assert_eq!(positional["mission"]["title"], "Work 1");
    assert!(
        fixture
            .runtime
            .lock()
            .unwrap()
            .missions
            .book
            .get("mission-1")
            .is_none()
    );
    assert_eq!(
        execute("recipient", json!({"op": "reopen", "mission": "mission-1"})).unwrap_err(),
        "mission_not_conductor"
    );
    {
        let mut runtime = fixture.runtime.lock().unwrap();
        command(
            &mut runtime,
            "sender",
            json!({"op": "create", "title": "Another"}),
        )
        .unwrap();
    }
    assert_eq!(
        execute("sender", json!({"op": "reopen", "mission": "mission-1"})).unwrap_err(),
        "mission_already_conducting"
    );
    command(
        &mut fixture.runtime.lock().unwrap(),
        "sender",
        json!({"op": "close", "end": "cancelled"}),
    )
    .unwrap();
    let (reopened, _) = execute("sender", json!({"op": "reopen", "mission": "mission-1"})).unwrap();
    assert!(
        reopened["mission"]["status"]
            .as_str()
            .is_some_and(|status| status == "running")
    );
    let mut runtime = fixture.runtime.lock().unwrap();
    assert!(runtime.missions.book.shelf("mission-1").is_none());
    assert!(
        runtime.missions.events["mission-1"]
            .events
            .iter()
            .any(|event| event.kind == EventKind::Reported)
    );
    drop(runtime.missions.event_store.take());
    let restored = MissionStore::new(&state).restore();
    let Restored::Read(book) = restored else {
        panic!("the folder loads")
    };
    assert_eq!(
        book.get("mission-1").unwrap().status,
        MissionStatus::Running
    );
    assert_eq!(book.next, 130);
}

/// A saved fixture with closed records uses the real folder reader and writer.
fn saved_closed_missions(fixture: &Fixture, state: &std::path::Path, count: u64) {
    use crate::mission_events::MissionEventStore;
    use crate::mission_store::{MissionFiles, MissionStore, Restored};
    let store = MissionStore::new(state);
    let mut files = MissionFiles::new(store.dir().to_owned(), None);
    let mut runtime = fixture.runtime.lock().unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op":"create","title":"Saved work"}),
    )
    .unwrap();
    let template = runtime.missions.book.missions[0].clone();
    runtime.missions.book.missions = (1..=count)
        .map(|n| {
            let mut mission = template.clone();
            mission.id = format!("mission-{n}");
            mission.status = MissionStatus::Done;
            mission.closed_at_unix_ms = Some(n);
            mission
        })
        .collect();
    runtime.missions.book.next = count;
    files
        .write(&runtime.missions.book, &mut Vec::new())
        .unwrap();
    let Restored::Read(book) = store.restore() else {
        panic!("saved fixture reads")
    };
    let files = MissionFiles::new(store.dir().to_owned(), Some(&book));
    runtime.install_mission_store(store, Restored::Read(book));
    runtime.install_mission_events(
        MissionEventStore::with_book(hide_kit::layout::mission_histories(state), files),
        Default::default(),
    );
}

/// A fixed storage failure must bound pending bodies without losing them;
/// the caller can retry creation once the same writer saves them all.
#[test]
fn a_failed_store_refuses_new_work_at_32_pending_shelves_and_recovers_without_loss() {
    use crate::mission_events::{EventKind, read_log};
    use crate::mission_store::{MissionStore, Restored};
    let fixture = conducting();
    let state = fixture._root.path().join("pending-store");
    saved_closed_missions(&fixture, &state, 128);
    let history = hide_kit::layout::mission_histories(&state);
    std::fs::write(&history, b"storage stays blocked").unwrap();
    let barrier = {
        let mut runtime = fixture.runtime.lock().unwrap();
        for n in 129..=160 {
            let (created, _) = command(
                &mut runtime,
                "sender",
                json!({"op":"create","title":"New work"}),
            )
            .unwrap();
            assert_eq!(created["mission"]["id"], format!("mission-{n}"));
            command(
                &mut runtime,
                "sender",
                json!({"op":"close","end":"cancelled"}),
            )
            .unwrap();
        }
        assert_eq!(runtime.missions.book.missions.len(), 128);
        assert_eq!(runtime.missions.book.shelved.len(), 32);
        assert_eq!(
            runtime
                .missions
                .event_store
                .as_ref()
                .unwrap()
                .unsaved_shelved()
                .len(),
            32
        );
        let failure = command(
            &mut runtime,
            "sender",
            json!({"op":"create","title":"Refused until saved"}),
        )
        .unwrap_err();
        assert!(failure.contains("mission_save_pending"), "{failure}");
        assert_eq!(runtime.missions.book.next, 160);
        runtime
            .missions
            .event_store
            .as_ref()
            .unwrap()
            .read_barrier()
    };
    assert!(barrier.wait().is_err());
    std::fs::remove_file(&history).unwrap();
    let barrier = fixture
        .runtime
        .lock()
        .unwrap()
        .missions
        .event_store
        .as_ref()
        .unwrap()
        .read_barrier();
    barrier.wait().unwrap();
    let Restored::Read(book) = MissionStore::new(&state).restore() else {
        panic!("recovery saved the book")
    };
    assert_eq!(book.next, 160);
    assert_eq!(book.missions.len() + book.shelved.len(), 160);
    for n in 129..=160 {
        assert!(
            read_log(&history, &format!("mission-{n}"))
                .unwrap()
                .unwrap()
                .events
                .iter()
                .any(|event| event.kind == EventKind::Cancelled)
        );
    }
    let mut runtime = fixture.runtime.lock().unwrap();
    assert!(
        runtime
            .missions
            .event_store
            .as_ref()
            .unwrap()
            .unsaved_shelved()
            .is_empty()
    );
    let (created, _) = command(
        &mut runtime,
        "sender",
        json!({"op":"create","title":"Storage recovered"}),
    )
    .unwrap();
    assert_eq!(created["mission"]["id"], "mission-161");
}

/// At the shelf cap, ordinary create/close keeps accepting work and deletes
/// only the oldest finished body's row and history after the index commits.
#[test]
fn a_full_shelf_discards_the_oldest_finished_files_and_accepts_new_work() {
    let fixture = conducting();
    let state = fixture._root.path().join("full-shelf");
    saved_closed_missions(&fixture, &state, 2176);
    let history = hide_kit::layout::mission_histories(&state);
    std::fs::create_dir_all(&history).unwrap();
    let oldest =
        hide_kit::layout::mission_history(&hide_kit::layout::missions_dir(&state), "mission-1");
    std::fs::write(&oldest, br#"{"schema_version":1,"events":[]}"#).unwrap();
    let barrier = {
        let mut runtime = fixture.runtime.lock().unwrap();
        let (created, _) = command(
            &mut runtime,
            "sender",
            json!({"op":"create","title":"After the cap"}),
        )
        .unwrap();
        assert_eq!(created["mission"]["id"], "mission-2177");
        command(
            &mut runtime,
            "sender",
            json!({"op":"close","end":"cancelled"}),
        )
        .unwrap();
        assert_eq!(runtime.missions.book.shelved.len(), 2048);
        assert!(runtime.missions.book.shelf("mission-1").is_none());
        assert!(runtime.missions.book.shelf("mission-2").is_some());
        runtime
            .missions
            .event_store
            .as_ref()
            .unwrap()
            .read_barrier()
    };
    barrier.wait().unwrap();
    let dir = hide_kit::layout::missions_dir(&state);
    assert!(!hide_kit::layout::mission_file(&dir, "mission-1").exists());
    assert!(!oldest.exists());
    assert!(hide_kit::layout::mission_file(&dir, "mission-2").exists());
    let mut runtime = fixture.runtime.lock().unwrap();
    let (created, _) = command(
        &mut runtime,
        "sender",
        json!({"op":"create","title":"Still accepted"}),
    )
    .unwrap();
    assert_eq!(created["mission"]["id"], "mission-2178");
}

/// R7: an interrupted reopen errs toward reading a possibly open body.
/// Before that body saves, Done wins; after it saves, Running survives
/// restart, admission and the next oldest-finished eviction.
#[test]
fn an_interrupted_shelved_reopen_restores_its_body_before_the_next_shelf_eviction() {
    use crate::mission_events::MissionEventStore;
    use crate::mission_store::{MissionFiles, MissionStore, Restored};
    for body_saved in [false, true] {
        let fixture = conducting();
        let state = fixture._root.path().join("interrupted-reopen");
        saved_closed_missions(&fixture, &state, 2176);
        let dir = hide_kit::layout::missions_dir(&state);
        let histories = hide_kit::layout::mission_histories(&state);
        std::fs::create_dir_all(&histories).unwrap();
        let history = hide_kit::layout::mission_history(&dir, "mission-1");
        let history_bytes = br#"{"schema_version":1,"events":[{"at_unix_ms":1,"kind":"reported","line":"Completed work before reopen"}]}"#;
        std::fs::write(&history, history_bytes).unwrap();
        let body = hide_kit::layout::mission_file(&dir, "mission-1");
        let before_body = std::fs::read(&body).unwrap();
        let index = hide_kit::layout::mission_index(&dir);
        let mut runtime = fixture.runtime.lock().unwrap();
        drop(runtime.missions.event_store.take());
        let mut files = MissionFiles::new(dir.clone(), Some(&runtime.missions.book));
        let visiting =
            crate::mission_store::read_shelved(&dir, Some(&histories), "mission-1").unwrap();
        let actor = runtime.delivery_observations["sender"].actor.clone();
        runtime
            .mission_command_with(
                crate::node::TEST_NODE,
                "sender",
                &authority(&actor).context,
                serde_json::from_value(json!({"op":"reopen","mission":"mission-1"})).unwrap(),
                Some(Ok(visiting)),
            )
            .unwrap();
        // Fail the body replacement with a real filesystem obstruction.
        // The preceding index replacement must already expose it as open.
        std::fs::remove_file(&body).unwrap();
        std::fs::create_dir(&body).unwrap();
        std::fs::write(body.join("block"), b"").unwrap();
        let failure = files
            .write(&runtime.missions.book, &mut Vec::new())
            .unwrap_err();
        assert!(failure.contains("mission-1.json"), "{failure}");
        let open_index = std::fs::read(&index).unwrap();
        let saved: Value = serde_json::from_slice(&open_index).unwrap();
        assert_eq!(saved["missions"][0]["status"], "running");
        std::fs::remove_dir_all(&body).unwrap();
        std::fs::write(&body, &before_body).unwrap();
        if body_saved {
            // Retry with only the final index replacement blocked. The
            // actual writer saves Running, then fails to replace the index.
            std::fs::remove_file(&index).unwrap();
            std::fs::create_dir(&index).unwrap();
            std::fs::write(index.join("block"), b"").unwrap();
            let failure = files
                .write(&runtime.missions.book, &mut Vec::new())
                .unwrap_err();
            assert!(failure.contains("index.json"), "{failure}");
            std::fs::remove_dir_all(&index).unwrap();
            std::fs::write(&index, &open_index).unwrap();
        }
        drop(files);
        let store = MissionStore::new(&state);
        let Restored::Read(book) = store.restore() else {
            panic!("the interrupted folder restores");
        };
        let expected = if body_saved {
            MissionStatus::Running
        } else {
            MissionStatus::Done
        };
        let saved: Value = serde_json::from_slice(&std::fs::read(&index).unwrap()).unwrap();
        assert_eq!(
            saved["missions"][0]["status"],
            if body_saved { "running" } else { "done" }
        );
        assert_eq!(book.missions.len(), if body_saved { 129 } else { 128 });
        let files = MissionFiles::new(dir.clone(), Some(&book));
        runtime.install_mission_store(store, Restored::Read(book));
        runtime.install_mission_events(
            MissionEventStore::with_book(histories, files),
            Default::default(),
        );
        runtime.refresh_missions();
        assert_eq!(
            runtime
                .snapshot
                .missions
                .items
                .iter()
                .any(|mission| mission.id == "mission-1"),
            body_saved
        );
        let (list, _) = command(&mut runtime, "sender", json!({"op":"list"})).unwrap();
        let row = list["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["id"] == "mission-1")
            .unwrap();
        assert_eq!(row["status"], if body_saved { "running" } else { "done" });
        assert_eq!(row["shelved"].as_bool().unwrap_or(false), !body_saved);
        assert_eq!(
            crate::mission_store::read_mission(&dir, "mission-1")
                .unwrap()
                .unwrap()
                .status,
            expected
        );
        let pane = if body_saved {
            let failure = command(
                &mut runtime,
                "sender",
                json!({"op":"create","title":"Cannot open twice"}),
            )
            .unwrap_err();
            assert_eq!(
                crate::coordination::split_refusal(&failure).0,
                "mission_already_conducting"
            );
            "recipient"
        } else {
            "sender"
        };
        for _ in 0..if body_saved { 2 } else { 1 } {
            command(
                &mut runtime,
                pane,
                json!({"op":"create","title":"Next work"}),
            )
            .unwrap();
            command(&mut runtime, pane, json!({"op":"close","end":"cancelled"})).unwrap();
        }
        assert_eq!(runtime.missions.book.shelved.len(), 2048);
        let barrier = runtime
            .missions
            .event_store
            .as_ref()
            .unwrap()
            .read_barrier();
        drop(runtime);
        barrier.wait().unwrap();
        assert_eq!(body.exists(), body_saved);
        assert_eq!(history.exists(), body_saved);
        if body_saved {
            assert_eq!(std::fs::read(history).unwrap(), history_bytes);
            assert_eq!(
                crate::mission_store::read_mission(&dir, "mission-1")
                    .unwrap()
                    .unwrap()
                    .status,
                MissionStatus::Running
            );
            assert!(!hide_kit::layout::mission_file(&dir, "mission-2").exists());
        }
    }
}

/// A take and close can share one writer batch. If the taken body's write
/// fails, restart must keep its former owner in list, reopen and deletion.
#[test]
fn a_failed_taken_body_keeps_one_owner_after_a_close_shelves_it() {
    use crate::mission_store::{MissionFiles, MissionStore, Restored};
    let fixture = conducting();
    let state = fixture._root.path().join("taken-store");
    let dir = hide_kit::layout::missions_dir(&state);
    let mut files = MissionFiles::new(dir.clone(), None);
    let changed;
    {
        let mut runtime = fixture.runtime.lock().unwrap();
        command(
            &mut runtime,
            "sender",
            json!({"op":"create","title":"Original"}),
        )
        .unwrap();
        let template = runtime.missions.book.missions[0].clone();
        runtime.missions.book.missions = (1..=129)
            .map(|n| {
                let mut mission = template.clone();
                mission.id = format!("mission-{n}");
                mission.status = MissionStatus::Done;
                mission.closed_at_unix_ms = Some(n);
                mission
            })
            .collect();
        runtime.missions.book.next = 129;
        runtime.missions.book.missions[128].status = MissionStatus::Planning;
        runtime.missions.book.missions[128].closed_at_unix_ms = None;
        files
            .write(&runtime.missions.book, &mut Vec::new())
            .unwrap();
        let former = runtime.delivery_observations.remove("sender").unwrap();
        command(
            &mut runtime,
            "recipient",
            json!({"op":"take","mission":"mission-1"}),
        )
        .unwrap();
        changed = runtime.missions.book.get("mission-1").unwrap().clone();
        runtime
            .delivery_observations
            .insert("sender".into(), former);
        command(
            &mut runtime,
            "sender",
            json!({"op":"close","mission":"mission-129","end":"cancelled"}),
        )
        .unwrap();
        assert!(runtime.missions.book.shelf("mission-1").is_some());
        let body = hide_kit::layout::mission_file(&dir, "mission-1");
        let saved = std::fs::read(&body).unwrap();
        std::fs::remove_file(&body).unwrap();
        std::fs::create_dir(&body).unwrap();
        std::fs::write(body.join("block"), b"").unwrap();
        assert!(
            files
                .write(&runtime.missions.book, &mut vec![changed])
                .is_err()
        );
        std::fs::remove_dir_all(&body).unwrap();
        std::fs::write(&body, saved).unwrap();
        let store = MissionStore::new(&state);
        let Restored::Read(book) = store.restore() else {
            panic!("restart reads the folder")
        };
        runtime.install_mission_store(store, Restored::Read(book));
        // The unchanged index still calls mission 129 open, so all 128
        // earlier closed missions, including this one, load whole again.
        let mission = runtime.missions.book.get("mission-1").unwrap();
        assert_eq!(mission.conductor.actor.pane_id, "sender");
        let (list, _) = command(&mut runtime, "recipient", json!({"op":"list"})).unwrap();
        let row = list["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["id"] == "mission-1")
            .unwrap();
        assert_eq!(row["conductor"], "sender");
        let other = runtime.delivery_observations["recipient"]
            .actor
            .session
            .clone()
            .unwrap();
        assert!(!runtime.drop_missions_of(&[(crate::node::TEST_NODE.into(), other)]));
    }
    let visiting = || {
        Some(Ok(crate::mission_store::read_shelved(
            &dir,
            None,
            "mission-1",
        )
        .unwrap()))
    };
    let mut runtime = fixture.runtime.lock().unwrap();
    // The interrupted close left the caller's other mission open in the
    // old index too. Finish that close before testing its right to reopen.
    command(
        &mut runtime,
        "sender",
        json!({"op":"close","mission":"mission-129","end":"cancelled"}),
    )
    .unwrap();
    let reopen: MissionCommand =
        serde_json::from_value(json!({"op":"reopen","mission":"mission-1"})).unwrap();
    for (pane, expected) in [
        ("recipient", Some("mission_not_conductor")),
        ("sender", None),
    ] {
        let actor = runtime.delivery_observations[pane].actor.clone();
        let answer = runtime.mission_command_with(
            crate::node::TEST_NODE,
            pane,
            &authority(&actor).context,
            reopen.clone(),
            visiting(),
        );
        if let Some(expected) = expected {
            assert_eq!(answer.unwrap_err(), expected);
        } else {
            assert_eq!(answer.unwrap().0["mission"]["status"], "running");
        }
    }
    let former = runtime.delivery_observations["sender"]
        .actor
        .session
        .clone()
        .unwrap();
    assert!(runtime.drop_missions_of(&[(crate::node::TEST_NODE.into(), former)]));
    assert!(runtime.missions.book.get("mission-1").is_none());
}

/// The plan of five change nodes, none waiting on another, each with a
/// line of its own: one cause can raise all five at once.
fn five_nodes_plan() -> Value {
    let nodes: Vec<Value> = (1..=5)
        .map(|at| {
            json!({"key": format!("n{at}"), "title": format!("Node {at}"), "kind": "change",
                   "delivery": "pr", "criteria": ["it works"]})
        })
        .collect();
    json!({"op": "plan", "plan": {"nodes": nodes}})
}

/// What the operator's turn holds of one mission (hide-private
/// docs/missions.md, the principle of 2026-11-11): the node cards (a raise
/// whose view says it waits on the operator), the rows carrying a raised
/// node's question, the safety net's held nodes, and whether the mission is
/// its device's own Needs You item.
#[derive(Debug, Eq, PartialEq)]
struct OperatorTurn {
    node_cards: usize,
    row_asks: usize,
    safety_net: Option<usize>,
    mission_item: bool,
}

fn operator_turn(runtime: &mut Runtime) -> OperatorTurn {
    runtime.snapshot_delta_payload(0);
    let view = runtime.mission_view_of("mission-1").unwrap();
    let node_cards = view
        .nodes
        .iter()
        .filter_map(|node| node.attention.as_ref())
        .filter(|attention| attention.to == crate::missions::AttentionTo::Operator)
        .count();
    let row_asks = runtime
        .snapshot
        .navigator
        .agents
        .iter()
        .filter(|row| {
            matches!(
                row.ask_subject,
                Some(crate::model::AskSubject::MissionAttention { .. })
            )
        })
        .count();
    let mission_item = runtime
        .snapshot
        .navigator
        .devices
        .iter()
        .find(|device| device.id == crate::node::TEST_NODE)
        .is_some_and(|device| {
            device
                .agent_scope
                .mission_asks
                .contains(&"mission-1".to_owned())
        });
    OperatorTurn {
        node_cards,
        row_asks,
        safety_net: view.safety_net.map(|net| net.nodes.len()),
        mission_item,
    }
}

/// What the principle answers for one cause raised on five nodes: the
/// operator's turn with no Conductor at once, and with a Conductor 19 and
/// 20 minutes after the raise.
struct Expected {
    absent: OperatorTurn,
    present_19: OperatorTurn,
    present_20: OperatorTurn,
}

/// A raise of the Conductor's: never a card per node; the mission's one
/// safety net holds all five, at once with no Conductor and at 20 minutes
/// with one.
fn conductors_raise() -> Expected {
    let net = OperatorTurn {
        node_cards: 0,
        row_asks: 0,
        safety_net: Some(5),
        mission_item: true,
    };
    Expected {
        absent: OperatorTurn { ..net },
        present_19: OperatorTurn {
            safety_net: None,
            mission_item: false,
            ..net
        },
        present_20: net,
    }
}

/// A raise only the operator settles (`operator_first`): its own path, one
/// card per node as before, all on the mission's one 내 차례 row (`외 N건`)
/// whether or not a Conductor is there, never on the Conductor's row
/// (mission-126 A1); never in the safety net.
fn operators_raise() -> Expected {
    let item = OperatorTurn {
        node_cards: 5,
        row_asks: 0,
        safety_net: None,
        mission_item: true,
    };
    Expected {
        absent: OperatorTurn { ..item },
        present_19: OperatorTurn { ..item },
        present_20: item,
    }
}

/// The table every raise reason joins (hide-private docs/missions.md, the
/// principle of 2026-11-11, question 2): an `AttentionReason` added without
/// a row here fails to compile, and the contract's list of reasons is what
/// the test walks.
fn expected_for(reason: crate::missions::AttentionReason) -> Expected {
    use crate::missions::AttentionReason;
    match reason {
        AttentionReason::MergedUnproven => conductors_raise(),
        AttentionReason::WorkerEnded => conductors_raise(),
        AttentionReason::PrClosed => conductors_raise(),
        AttentionReason::UnplannedPr => conductors_raise(),
        AttentionReason::WakeRefused => conductors_raise(),
        AttentionReason::CloseRefused => conductors_raise(),
        AttentionReason::NotStarted => conductors_raise(),
        AttentionReason::WarningStood => conductors_raise(),
        AttentionReason::WaitStood => conductors_raise(),
        // A wait that failed or passed its deadline (PRD core-wait D-07).
        AttentionReason::CiFailed => conductors_raise(),
        AttentionReason::MissionCancelled => conductors_raise(),
        AttentionReason::NodeDropped => conductors_raise(),
        AttentionReason::WaitExpired => conductors_raise(),
        // Lines recorded on other work (with-hide/hide#4467).
        AttentionReason::WorkUnlinked => conductors_raise(),
        AttentionReason::WorkUnread => conductors_raise(),
        // A planned gate is the operator's own card (PRD mission-human-gate).
        AttentionReason::HumanGate => operators_raise(),
        // Only on a record from before schema 3.
        AttentionReason::ConductorFailed => operators_raise(),
    }
}

/// A running five-node mission whose Conductor rests on its row (or is
/// gone), each node raised for `reason` by one cause at `since`.
fn five_raised(
    runtime: &mut Runtime,
    reason: crate::missions::AttentionReason,
    present: bool,
    since: u64,
) {
    runtime.snapshot.navigator.agents = vec![conductor_row()];
    command(
        runtime,
        "sender",
        json!({"op": "create", "title": "Five nodes"}),
    )
    .unwrap();
    command(runtime, "sender", five_nodes_plan()).unwrap();
    command(runtime, "sender", json!({"op": "start"})).unwrap();
    if !present {
        runtime.delivery_observations.remove("sender");
        runtime.snapshot.navigator.agents.clear();
    }
    // The health pass notes since when the Conductor is there.
    runtime.drive_mission_health(since);
    let mission = runtime.missions.book.get_mut("mission-1").unwrap();
    for at in 1..=5 {
        let raised = crate::runtime::mission_health::raise(
            mission,
            &format!("n{at}"),
            reason,
            Some(7),
            since,
        );
        assert!(!raised.is_empty(), "{reason:?} on n{at}");
    }
    runtime.save_missions();
}

/// The principle's count (hide-private docs/missions.md, question 2): one
/// cause raised on five nodes shows the operator no card per node for a
/// raise of the Conductor's, and one safety net for the mission: at once
/// with no Conductor, and with one only once the raise stood 20 minutes. A
/// raise only the operator settles keeps its own path.
#[test]
fn one_cause_on_five_nodes_shows_the_operator_one_card_at_most() {
    use crate::missions::AttentionReason;
    const MINUTE: u64 = 60_000;
    let reasons = crate::schema::words("MissionAttentionReason");
    assert!(!reasons.is_empty());
    // Every row is judged before the test answers, so a defect shows each
    // row it breaks.
    let mut wrong = Vec::new();
    for name in reasons {
        let reason: AttentionReason = serde_json::from_value(name.clone()).unwrap();
        let expected = expected_for(reason);
        let now = crate::runtime::unix_milliseconds();
        for (present, since, want) in [
            (false, now - MINUTE, &expected.absent),
            (true, now - 19 * MINUTE, &expected.present_19),
            (true, now - 20 * MINUTE - 5_000, &expected.present_20),
        ] {
            let fixture = conducting();
            let mut runtime = fixture.runtime.lock().unwrap();
            five_raised(&mut runtime, reason, present, since);
            let shown = operator_turn(&mut runtime);
            if &shown != want {
                wrong.push(format!(
                    "{reason:?}, Conductor present {present}, raised {} min ago: {shown:?}, expected {want:?}",
                    (now - since) / MINUTE
                ));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The operator's 치우기 on a mission's 내 차례 row (operator decision
/// 2026-11-20): the mission leaves its device's Needs You, stays out while
/// the same raises stand, and comes back once a node is raised after it.
#[test]
fn a_put_away_mission_row_comes_back_only_for_a_newer_raise() {
    use crate::missions::AttentionReason;
    const MINUTE: u64 = 60_000;
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    let now = crate::runtime::unix_milliseconds();
    five_raised(
        &mut runtime,
        AttentionReason::WorkerEnded,
        false,
        now - MINUTE,
    );
    assert!(operator_turn(&mut runtime).mission_item);

    assert!(runtime.mission_put_away_event("mission-1"));
    let turn = operator_turn(&mut runtime);
    assert_eq!(
        (turn.mission_item, turn.safety_net),
        (false, Some(5)),
        "the map keeps its safety net"
    );
    // The same raises, read again, keep it away.
    runtime.drive_mission_health(now);
    assert!(!operator_turn(&mut runtime).mission_item);

    // A node raised after the put-away asks the operator again. Its cell
    // starts on the clock, so the raise waits for the clock to pass the
    // put-away's millisecond (#2760).
    let put_away = runtime
        .missions
        .book
        .get("mission-1")
        .unwrap()
        .put_away_unix_ms
        .unwrap();
    while crate::runtime::unix_milliseconds() <= put_away {
        std::hint::spin_loop();
    }
    let mission = runtime.missions.book.get_mut("mission-1").unwrap();
    mission
        .nodes
        .iter_mut()
        .find(|node| node.key == "n1")
        .unwrap()
        .attention = None;
    let later = crate::runtime::unix_milliseconds() + MINUTE;
    let raised = crate::runtime::mission_health::raise(
        mission,
        "n1",
        AttentionReason::PrClosed,
        Some(8),
        later,
    );
    assert!(!raised.is_empty());
    runtime.save_missions();
    assert!(operator_turn(&mut runtime).mission_item);

    assert!(!runtime.mission_put_away_event("mission-unknown"));
}

/// A mission's merges due to the operator are one ask on its one row,
/// which shows the oldest (#3512). A row the operator put away stays away
/// while no merge is newly due, and comes back when a newer node's merge
/// becomes due while the older one is still open.
#[test]
fn a_put_away_mission_row_comes_back_when_a_newer_merge_becomes_due() {
    use crate::runtime::mission_asks::MissionAskKind;
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Fix the bug", "scope": "merge"}),
    )
    .unwrap();
    let mut plan = criteria_plan();
    let nodes = plan["plan"]["nodes"].as_array_mut().unwrap();
    nodes[0]["operator_merge"] = json!("DB 변경");
    let mut docs = nodes[0].clone();
    docs["key"] = json!("docs");
    docs["title"] = json!("Docs");
    nodes[1] = docs;
    // Open, so the mission keeps running after both merges are due.
    nodes.push(
        json!({"key": "more", "title": "More", "kind": "research", "criteria": ["it is known"]}),
    );
    command(&mut runtime, "sender", plan).unwrap();
    command(&mut runtime, "sender", json!({"op": "start"})).unwrap();
    with_worker_and_reviewer(&mut runtime);
    checkout_at(&mut runtime, HEAD);
    let meet = |runtime: &mut Runtime, key: &str, pr: u32| {
        command(
            runtime,
            "sender",
            json!({"op": "node", "node": key, "patch": {"status": "working", "agent_id": "agent-2", "pr": pr, "reviewer": "agent-3"}}),
        )
        .unwrap();
        command(runtime, "recipient", record_of(key, "c1", json!({}))).unwrap();
        for (by, line) in [("recipient", "check"), ("reviewer", "review")] {
            command(runtime, by, record_of(key, line, json!({"commit": HEAD}))).unwrap();
        }
    };
    let approved = |runtime: &mut Runtime, prs: &[u32]| {
        let read = github(
            prs.iter()
                .map(|pr| {
                    pull(
                        *pr,
                        HEAD,
                        PullRequestBadge::Open,
                        Some(ReviewDecision::Approved),
                    )
                })
                .collect(),
            false,
        );
        runtime.github = read.clone();
        runtime.note_mission_pulls(crate::node::TEST_NODE, &read);
        runtime.drive_mission_health(crate::runtime::unix_milliseconds());
    };
    let merge_ask = |runtime: &Runtime| {
        let view = runtime.mission_view_of("mission-1").unwrap();
        view.asks
            .into_iter()
            .find(|ask| ask.kind == MissionAskKind::Merge)
            .map(|ask| (ask.nodes, ask.since_unix_ms))
    };

    // The fix's merge is due: the row asks.
    meet(&mut runtime, "fix", 7);
    approved(&mut runtime, &[7]);
    let fix_done = node_view(&runtime, "fix").finished_at_unix_ms.unwrap();
    assert_eq!(
        merge_ask(&runtime),
        Some((vec!["fix".to_owned()], fix_done))
    );
    assert!(mission_asked(&mut runtime));

    // Put away, and nothing new due: it stays away.
    assert!(runtime.mission_put_away_event("mission-1"));
    assert!(!mission_asked(&mut runtime));
    approved(&mut runtime, &[7]);
    assert!(!mission_asked(&mut runtime), "the same merge keeps it away");

    // The docs' merge becomes due after the put-away while the fix's is
    // still open: the row is back, still showing the oldest.
    let put_away = runtime
        .missions
        .book
        .get("mission-1")
        .unwrap()
        .put_away_unix_ms
        .unwrap();
    while crate::runtime::unix_milliseconds() <= put_away {
        std::hint::spin_loop();
    }
    meet(&mut runtime, "docs", 8);
    approved(&mut runtime, &[7, 8]);
    assert!(node_view(&runtime, "docs").finished_at_unix_ms.unwrap() > put_away);
    assert_eq!(
        merge_ask(&runtime),
        Some((vec!["fix".to_owned(), "docs".to_owned()], fix_done))
    );
    assert!(mission_asked(&mut runtime), "a newer merge asks again");
}

/// The safety net is excused exactly where a stall is (`stall_excused`): a
/// decision waiting on the operator, a delay, a node's hold, and a node whose
/// gate waits on the operator's answer, which is the operator's own turn
/// already; what is excused on one node leaves the others held.
#[test]
fn the_safety_net_is_held_off_where_a_stall_is_excused() {
    use crate::missions::AttentionReason;
    const MINUTE: u64 = 60_000;
    let now = crate::runtime::unix_milliseconds();
    let held = |excuse: &dyn Fn(&mut Runtime)| {
        let fixture = conducting();
        let mut runtime = fixture.runtime.lock().unwrap();
        five_raised(
            &mut runtime,
            AttentionReason::WorkerEnded,
            true,
            now - 30 * MINUTE,
        );
        excuse(&mut runtime);
        runtime
            .mission_view_of("mission-1")
            .unwrap()
            .safety_net
            .map(|net| {
                net.nodes
                    .into_iter()
                    .map(|node| node.key)
                    .collect::<Vec<_>>()
            })
    };
    let all: Vec<String> = (1..=5).map(|at| format!("n{at}")).collect();
    assert_eq!(held(&|_| {}), Some(all.clone()), "nothing excuses it");
    assert_eq!(
        held(&|runtime| {
            command(
                runtime,
                "sender",
                json!({"op": "decide", "line": "Drop the five?", "node": "n1"}),
            )
            .unwrap();
        }),
        None,
        "a decision open"
    );
    assert_eq!(
        held(&|runtime| {
            command(
                runtime,
                "sender",
                json!({"op": "delay", "line": "usage near its limit", "for_minutes": 30}),
            )
            .unwrap();
        }),
        None,
        "a delay"
    );
    assert_eq!(
        held(&|runtime| {
            let mission = runtime.missions.book.get_mut("mission-1").unwrap();
            mission.nodes[0].hold = Some(crate::missions::NodeHold {
                why: "on the phone in the morning".into(),
                until_unix_ms: now + 60 * MINUTE,
            });
        }),
        Some(all[1..].to_vec()),
        "a node's hold"
    );
}

/// A node whose only wait is its gate is the operator's own turn: a mission
/// with one gate asking and no other raise shows the gate's card and no
/// safety net, with a Conductor and without one (the human gate letter of
/// mission-53).
#[test]
fn a_gate_asking_shows_its_card_and_no_safety_net() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    runtime.snapshot.navigator.agents = vec![conductor_row()];
    reached_gate(&mut runtime);
    let view = runtime.mission_view_of("mission-1").unwrap();
    assert!(
        view.decision.is_some(),
        "the gate asks on the decision card"
    );
    assert_eq!(view.safety_net, None);
    // The Conductor gone: the gate is the mission's own raise to the
    // operator, and still no safety net.
    runtime.delivery_observations.remove("sender");
    runtime.snapshot.navigator.agents.clear();
    runtime.drive_mission_health(crate::runtime::unix_milliseconds());
    let view = runtime.mission_view_of("mission-1").unwrap();
    let gate = view.nodes[0].attention.as_ref();
    assert_eq!(
        gate.map(|attention| (attention.reason, attention.to)),
        Some((
            crate::missions::AttentionReason::HumanGate,
            crate::missions::AttentionTo::Operator
        ))
    );
    assert_eq!(view.safety_net, None);
}

/// A mission saved by the build before, with raises its ten minutes had
/// handed to the operator (`operator_at_unix_ms`), restores with them at the
/// Conductor: no card per node; with the Conductor there its 20 minutes
/// start when this daemon first sees it, so nothing is the operator's at
/// once; with none, the safety net holds them.
#[test]
fn a_mission_saved_with_raises_at_the_operator_restores_them_at_the_conductor() {
    use crate::mission_store::{MissionFiles, MissionStore, Restored};
    use crate::missions::{AttentionReason, AttentionTo};
    const MINUTE: u64 = 60_000;
    let now = crate::runtime::unix_milliseconds();
    let saved = {
        let fixture = conducting();
        let dir = hide_kit::layout::missions_dir(fixture._root.path());
        let path = hide_kit::layout::mission_file(&dir, "mission-1");
        let mut runtime = fixture.runtime.lock().unwrap();
        let store = crate::mission_events::MissionEventStore::with_book(
            hide_kit::layout::mission_histories(fixture._root.path()),
            MissionFiles::new(dir, None),
        );
        runtime.install_mission_events(store, Default::default());
        // Closed pull requests GitHub has not been read for since the restart: the
        // raise stands through the health pass after it.
        five_raised(
            &mut runtime,
            AttentionReason::PrClosed,
            true,
            now - 2 * 60 * MINUTE,
        );
        // Dropping the one writer waits for the save it queued.
        drop(runtime.missions.event_store.take());
        let mut book: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        book["next"] = json!(runtime.missions.book.next);
        // As the build before wrote them: each raise reached the operator.
        let nodes = book["missions"][0]["nodes"].as_array_mut().unwrap();
        assert_eq!(nodes.len(), 5);
        for node in nodes {
            node["attention"]["operator_at_unix_ms"] = json!(now - 110 * MINUTE);
        }
        book
    };
    for present in [true, false] {
        let fixture = conducting();
        let path = fixture._root.path().join("missions.json");
        std::fs::write(&path, serde_json::to_vec(&saved).unwrap()).unwrap();
        let mut runtime = fixture.runtime.lock().unwrap();
        let store = MissionStore::new(fixture._root.path());
        let restored = store.restore();
        assert!(
            matches!(restored, Restored::Moving(_)),
            "the old book reads"
        );
        runtime.install_mission_store(store, restored);
        runtime.snapshot.navigator.agents = vec![conductor_row()];
        if !present {
            runtime.delivery_observations.remove("sender");
            runtime.snapshot.navigator.agents.clear();
        }
        runtime.drive_mission_health(now);
        let view = runtime.mission_view_of("mission-1").unwrap();
        assert!(
            view.nodes
                .iter()
                .filter_map(|node| node.attention.as_ref())
                .all(|attention| attention.to == AttentionTo::Conductor),
            "present {present}"
        );
        assert_eq!(
            view.nodes
                .iter()
                .filter(|node| node.attention.is_some())
                .count(),
            5
        );
        assert_eq!(
            view.safety_net.map(|net| net.nodes.len()),
            (!present).then_some(5),
            "present {present}"
        );
        assert_eq!(
            operator_turn(&mut runtime).node_cards,
            0,
            "present {present}"
        );
    }
}

/// The operator's own actions on a raised node stay reachable from its
/// panel for a raise its Conductor holds: `drop` and `leave` settle it and
/// tell the Conductor (B15-B17).
#[test]
fn the_operator_settles_a_raise_the_conductor_holds_from_the_map() {
    use crate::missions::{AttentionReason, AttentionTo, WakeEvent};
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    let now = crate::runtime::unix_milliseconds();
    five_raised(&mut runtime, AttentionReason::WorkerEnded, true, now);
    let attention = node_view(&runtime, "n1").attention.unwrap();
    assert_eq!(attention.to, AttentionTo::Conductor);
    assert!(
        attention
            .choices
            .contains(&crate::missions::OperatorAction::Drop)
    );
    let answer = |runtime: &mut Runtime, node: &str, action: &str, since: u64| {
        let payload: crate::runtime::mission_health::MissionAttentionPayload =
            serde_json::from_value(json!({"mission": "mission-1", "node": node,
                "action": action, "since_unix_ms": since}))
            .unwrap();
        runtime.mission_attention_act(&payload, now + 1)
    };
    assert_eq!(
        answer(&mut runtime, "n1", "drop", now - 1).unwrap_err(),
        "mission_attention_moved"
    );
    assert!(answer(&mut runtime, "n1", "drop", now).unwrap());
    assert!(answer(&mut runtime, "n2", "leave", now).unwrap());
    assert_eq!(node_view(&runtime, "n1").status, NodeStatus::Dropped);
    assert!(node_view(&runtime, "n2").attention.is_none());
    let mission = runtime.missions.book.get("mission-1").unwrap();
    assert_eq!(
        mission
            .wakes
            .iter()
            .filter(|wake| wake.event == WakeEvent::Resolved)
            .count(),
        2
    );
}

/// One line of the skip table: what the line's kind and state are, and
/// whether the Conductor's skip with a reason alone passes.
struct SkipRow {
    line: &'static str,
    state: &'static str,
    /// Brings the fix node's line to `state`.
    setup: fn(&mut Runtime),
    alone: Result<(), &'static str>,
}

fn ci_read(runtime: &mut Runtime, checks: PullRequestChecks, failed: &[&str]) {
    let read = checked(7, HEAD, checks, failed);
    runtime.github = read.clone();
    runtime.note_mission_pulls(crate::node::TEST_NODE, &read);
}

/// The principle of 2026-11-11 (hide-private docs/missions.md): the
/// Conductor skips the `check` line and a `ci` line that has not failed
/// with its reason and no decision; only a failed `ci` waits on the
/// operator's answer (`mission_criteria_protected`), and a gate is never the
/// Conductor's. Every line it skipped on its own is in the mission's view
/// and in Hide's close report with its reason, who and when; a skip on the
/// operator's answer is not.
#[test]
fn the_conductor_skips_a_line_alone_unless_its_ci_failed() {
    use crate::mission_criteria::{CriterionKind, CriterionState};
    let rows = [
        SkipRow {
            line: "c1",
            state: "open",
            setup: |_| {},
            alone: Ok(()),
        },
        SkipRow {
            line: "review",
            state: "open",
            setup: |_| {},
            alone: Ok(()),
        },
        SkipRow {
            line: "check",
            state: "open",
            setup: |_| {},
            alone: Ok(()),
        },
        SkipRow {
            line: "check",
            state: "fail",
            setup: |runtime| {
                command(
                    runtime,
                    "recipient",
                    record_of("fix", "check", json!({"commit": HEAD, "pass": false})),
                )
                .unwrap();
            },
            alone: Ok(()),
        },
        SkipRow {
            line: "ci",
            state: "open",
            setup: |runtime| ci_read(runtime, PullRequestChecks::Pending, &[]),
            alone: Ok(()),
        },
        SkipRow {
            line: "ci",
            state: "pass",
            setup: |runtime| ci_read(runtime, PullRequestChecks::Passing, &[]),
            alone: Ok(()),
        },
        SkipRow {
            line: "ci",
            state: "fail",
            setup: |runtime| ci_read(runtime, PullRequestChecks::Failed, &["verify"]),
            alone: Err("mission_criteria_protected"),
        },
    ];
    let skip = |line: &str, decision: Option<u64>| {
        let mut asked = json!({"op": "skip", "node": "fix", "line": line,
                               "reason": "main merged, CI proved it"});
        if let Some(decision) = decision {
            asked["decision"] = json!(decision);
        }
        asked
    };
    for row in rows {
        let fixture = conducting();
        let mut runtime = fixture.runtime.lock().unwrap();
        running_criteria_mission(&mut runtime);
        command(
            &mut runtime,
            "sender",
            json!({"op": "node", "node": "fix", "patch": {"status": "working", "agent_id": "agent-2", "pr": 7}}),
        )
        .unwrap();
        (row.setup)(&mut runtime);
        let named = format!("{} {}", row.line, row.state);
        let state = line_state(&runtime, row.line);
        let expected_state = match row.state {
            "open" => CriterionState::Open,
            "pass" => CriterionState::Pass,
            _ => CriterionState::Fail,
        };
        assert_eq!(
            state, expected_state,
            "{named}: the row's line stands as named"
        );
        let answer = command(&mut runtime, "sender", skip(row.line, None));
        let view = runtime.mission_view_of("mission-1").unwrap();
        match row.alone {
            Ok(()) => {
                assert!(answer.is_ok(), "{named}: {answer:?}");
                assert_eq!(
                    line_state(&runtime, row.line),
                    CriterionState::Skipped,
                    "{named}"
                );
                let listed: Vec<(String, String, String, String)> = view
                    .skipped_alone
                    .iter()
                    .map(|skip| {
                        (
                            skip.node.clone(),
                            skip.line.clone(),
                            skip.reason.clone(),
                            skip.by.clone(),
                        )
                    })
                    .collect();
                assert_eq!(
                    listed,
                    [(
                        "fix".to_owned(),
                        row.line.to_owned(),
                        "main merged, CI proved it".to_owned(),
                        "sender".to_owned()
                    )],
                    "{named}"
                );
                assert!(view.skipped_alone[0].at_unix_ms > 0);
                let mission = runtime.missions.book.get("mission-1").unwrap();
                let report = crate::runtime::mission_health::closing_report(mission);
                assert!(
                    report.contains(&format!(
                        "Fix it (fix) · {}: main merged, CI proved it · sender · at {} Unix ms",
                        row.line, view.skipped_alone[0].at_unix_ms
                    )),
                    "{named}: {report}"
                );
            }
            Err(code) => {
                let refused = answer.unwrap_err();
                assert_eq!(
                    crate::coordination::split_refusal(&refused).0,
                    code,
                    "{named}"
                );
                assert!(view.skipped_alone.is_empty(), "{named}");
                // Once the operator answered a question about the node, the
                // skip names it and is the operator's decision, not the
                // Conductor's own.
                command(
                    &mut runtime,
                    "sender",
                    json!({"op": "decide", "line": "Skip the failed CI?", "node": "fix"}),
                )
                .unwrap();
                command(
                    &mut runtime,
                    "sender",
                    json!({"op": "decide", "line": null}),
                )
                .unwrap();
                let (shown, _) = command(&mut runtime, "sender", skip(row.line, Some(1))).unwrap();
                let line = shown["mission"]["nodes"][0]["criteria"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|line| line["key"] == row.line)
                    .unwrap()
                    .clone();
                assert_eq!(
                    (&line["state"], &line["skip"]["decision"]),
                    (&json!("skipped"), &json!(1)),
                    "{named}"
                );
                let view = runtime.mission_view_of("mission-1").unwrap();
                assert!(view.skipped_alone.is_empty(), "{named}");
                assert_eq!(
                    view.nodes[0]
                        .criteria
                        .iter()
                        .find(|line| line.key == row.line)
                        .map(|line| line.kind),
                    Some(CriterionKind::Ci)
                );
            }
        }
    }
    // A gate is the operator's own: the Conductor never skips it.
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    reached_gate(&mut runtime);
    let refused = command(&mut runtime, "sender", skip("human", None)).unwrap_err();
    assert_eq!(
        crate::coordination::split_refusal(&refused).0,
        "mission_gate_operator_only"
    );
}

/// A full delivery ledger keeps an open mission's ended worker and may drop
/// it once the mission is closed (`coordination::room`): the closed
/// mission's map still draws, the node keeping its worker's id with no
/// registration behind it, as a node never bound reads.
#[test]
fn a_closed_missions_map_draws_after_its_ended_workers_registration_was_dropped() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    running(&mut runtime);
    let mut actor = runtime.delivery_observations["sender"].actor.clone();
    actor.pane_id = "worker".into();
    let mut ledger = crate::delivery::ledger::Ledger::default();
    ledger.agents.push(crate::coordination::AgentRecord {
        id: "agent-2".into(),
        name: Some("worker".into()),
        machine: crate::node::TEST_NODE.into(),
        host_scope: "scope".into(),
        native_machine: "fixture-machine".into(),
        session: "worker-session".into(),
        instance: "worker".into(),
        pane: "worker".into(),
        parent: None,
        origin: None,
        project: None,
        actor,
        ended: true,
        ended_explicitly: false,
        terminal_id: None,
        forked: false,
        successor: None,
        end: None,
        said_at: None,
        child_turn: None,
    });
    runtime.delivery_ledger = Ok(Arc::new(ledger));
    // Until the book is read, even a registration with no mission spawn
    // can be its Conductor or a directly bound worker.
    assert!(runtime.missions.store.is_none());
    assert!(runtime.delivery_held().unwrap().agents.contains("agent-2"));
    let mission = runtime.missions.book.get_mut("mission-1").unwrap();
    mission
        .nodes
        .iter_mut()
        .find(|node| node.key == "fix")
        .unwrap()
        .agent_id = Some("agent-2".into());
    // Read from the book itself once it is installed, as a core reads it
    // at launch.
    runtime.missions.store = Some(crate::mission_store::MissionStore::new(
        fixture._root.path(),
    ));
    assert!(runtime.delivery_held().unwrap().agents.contains("agent-2"));
    runtime.missions.book.get_mut("mission-1").unwrap().status = MissionStatus::Done;
    assert!(!runtime.delivery_held().unwrap().agents.contains("agent-2"));
    runtime.missions.unreadable = Some("read_failed".into());
    assert!(runtime.delivery_held().unwrap().agents.contains("agent-2"));
    runtime.missions.unreadable = None;
    runtime.delivery_ledger = Ok(Arc::new(crate::delivery::ledger::Ledger::default()));
    let view = runtime
        .mission_view_of("mission-1")
        .expect("the closed mission's map draws");
    let fix = view.nodes.iter().find(|node| node.key == "fix").unwrap();
    assert_eq!(
        (
            fix.agent_id.as_deref(),
            fix.agent_runtime,
            fix.pane_id.as_deref()
        ),
        (Some("agent-2"), None, None)
    );
}

#[test]
fn an_open_mission_holds_its_conductor_worker_reviewer_and_verifier() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    running(&mut runtime);
    runtime.missions.store = Some(crate::mission_store::MissionStore::new(
        fixture._root.path(),
    ));
    let mission = runtime.missions.book.get_mut("mission-1").unwrap();
    mission.conductor.agent_id = Some("agent-conductor".into());
    let node = mission
        .nodes
        .iter_mut()
        .find(|node| node.key == "fix")
        .unwrap();
    node.agent_id = Some("agent-worker".into());
    for (kind, agent) in [("review", "agent-reviewer"), ("verify", "agent-verifier")] {
        node.criteria.push(
            serde_json::from_value(json!({
                "key": kind, "kind": kind, "text": kind,
                "checkers": [{"worker": {"agent": "codex"}, "agent_id": agent}],
            }))
            .unwrap(),
        );
    }
    assert_eq!(
        runtime.delivery_held().unwrap().agents,
        [
            "agent-conductor",
            "agent-worker",
            "agent-reviewer",
            "agent-verifier"
        ]
        .map(str::to_owned)
        .into(),
    );
    runtime.missions.book.get_mut("mission-1").unwrap().status = MissionStatus::Done;
    assert!(runtime.delivery_held().unwrap().agents.is_empty());
}

/// A candidate can end a registration before the runtime publishes it.
/// A binding admitted from the published live registration during the
/// durable write must retain both its registration and spawn receipt.
fn binding_during_a_full_ledger_save(register: bool) {
    use crate::coordination::{AGENT_LIMIT, Mutation, SPAWN_LIMIT};
    use crate::delivery::{store, worker::Effect};
    use std::sync::mpsc;
    use std::time::Duration;

    let fixture = conducting();
    drop(fixture._worker);
    let path = fixture._root.path().join("delivery.sqlite3");
    let effect = {
        let mut runtime = fixture.runtime.lock().unwrap();
        with_worker_and_reviewer(&mut runtime);
        runtime.missions.store = Some(crate::mission_store::MissionStore::new(
            fixture._root.path(),
        ));
        let mut ledger = (*runtime.delivery_state().unwrap()).clone();
        for record in &mut ledger.agents {
            record.actor.session = crate::engine::tokens::session_digest(&record.session);
        }
        let conductor = ledger.agents[0].actor.clone();
        runtime
            .delivery_observations
            .get_mut("sender")
            .unwrap()
            .actor = conductor.clone();
        let mut record = ledger.agents[2].clone();
        ledger.agents[2].ended = true;
        for n in 4..=AGENT_LIMIT {
            record.id = format!("agent-{n}");
            record.name = Some(format!("old-{n}"));
            record.session = format!("session-{n}");
            record.instance = format!("pane-{n}");
            record.pane.clone_from(&record.instance);
            record.actor.pane_id.clone_from(&record.pane);
            record.actor.name = format!("old-{n}");
            record.actor.session = crate::engine::tokens::session_digest(&record.session);
            record.parent = None;
            record.ended = true;
            ledger.agents.push(record.clone());
        }
        ledger.spawns = (0..SPAWN_LIMIT)
            .map(|n| {
                serde_json::from_value(json!({
                    "id": format!("spawn-{}", n + 3000),
                    "parent": if n == 0 { "agent-1" } else { "agent-3" },
                    "intent": format!("old-{n}"), "name": "worker", "kind": "codex",
                    "repo": PROJECT, "branch": "old", "requested_path": null, "args": [],
                    "path": null, "pane": if n == 0 { Some("recipient") } else { None },
                    "child": if n == 0 { Some("agent-2") } else { None },
                }))
                .unwrap()
            })
            .collect();
        ledger.next_id = 100_000;
        ledger.check().unwrap();
        runtime.delivery_ledger = Ok(Arc::new(ledger));
        running(&mut runtime);
        // The owner has observed the pane gone; the store has not yet
        // published the corresponding ended registration.
        runtime
            .registrations_gone
            .insert("agent-2".into(), crate::coordination::PaneGone::Absent);
        let mutation = if register {
            record.id.clear();
            record.name = Some("new-child".into());
            record.session = "new-child-session".into();
            record.instance = "new-child".into();
            record.pane = "new-child".into();
            record.actor.pane_id = "new-child".into();
            record.actor.name = "new-child".into();
            record.actor.session = crate::engine::tokens::session_digest(&record.session);
            record.ended = false;
            record.parent = Some("agent-1".into());
            Mutation::Register {
                record,
                check: false,
            }
        } else {
            let crate::delivery::Command::Agents { command } = spawn(None, "new-full-spawn", None)
            else {
                unreachable!()
            };
            Mutation::Reserve {
                parent: "agent-1".into(),
                command,
            }
        };
        Effect::Agents {
            authority: authority(&conductor),
            actor: conductor,
            mutation: Box::new(mutation),
        }
    };
    let (saving, at_save) = mpsc::sync_channel(1);
    let (resume, resumed) = mpsc::sync_channel(1);
    let first = std::sync::atomic::AtomicBool::new(true);
    let (_worker, answer) = Worker::store_queued(
        Arc::downgrade(&fixture.runtime),
        path.clone(),
        effect,
        move |file, changes| {
            if first.swap(false, std::sync::atomic::Ordering::SeqCst) {
                saving.send(()).unwrap();
                // Only a test failure can leave the store paused; keep its
                // owner bounded on that path too.
                resumed.recv_timeout(Duration::from_secs(5)).unwrap();
            }
            file.apply(changes)
        },
    );
    at_save.recv_timeout(Duration::from_secs(5)).unwrap();
    let bound = {
        let mut runtime = fixture.runtime.lock().unwrap();
        assert!(!runtime.delivery_state().unwrap().agents[1].ended);
        command(
            &mut runtime,
            "sender",
            json!({"op": "node", "node": "fix", "patch": {"agent_id": "agent-2"}}),
        )
    };
    resume.send(()).unwrap();
    let result = answer.recv_timeout(Duration::from_secs(5)).unwrap();
    assert!(bound.is_ok(), "{bound:?}");
    assert!(result.is_ok(), "{result:?}");
    let saved = store::load(&path).unwrap();
    let child = saved
        .agents
        .iter()
        .find(|record| record.id == "agent-2")
        .expect("the live binding retains its registration");
    assert!(child.ended);
    assert!(
        saved.spawns.iter().any(|spawn| spawn.id == "spawn-3000"),
        "the live binding retains its spawn receipt"
    );
    assert!(
        saved
            .agents
            .iter()
            .any(|record| record.id == "agent-1" && !record.ended)
    );
    if register {
        assert_eq!(saved.agents.len(), AGENT_LIMIT);
        assert!(!saved.agents.iter().any(|record| record.id == "agent-3"));
    } else {
        assert_eq!(saved.spawns.len(), SPAWN_LIMIT);
        assert!(!saved.spawns.iter().any(|spawn| spawn.id == "spawn-3001"));
    }
    let published = fixture.runtime.lock().unwrap().delivery_state().unwrap();
    published.check().unwrap();
    assert_eq!(published.agents.len(), saved.agents.len());
    assert_eq!(published.spawns.len(), saved.spawns.len());
    assert!(
        published
            .agents
            .iter()
            .any(|record| record.id == "agent-2" && record.ended)
    );
    assert!(
        published
            .spawns
            .iter()
            .any(|spawn| spawn.id == "spawn-3000")
    );
}

#[test]
fn a_live_binding_during_registration_save_keeps_the_newly_ended_registration_and_spawn() {
    binding_during_a_full_ledger_save(true);
}

#[test]
fn a_live_binding_during_spawn_save_keeps_the_newly_finished_spawn_and_registration() {
    binding_during_a_full_ledger_save(false);
}

#[test]
fn ended_registrations_cannot_be_new_workers_reviewers_or_verifiers_but_bound_ids_retry() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Fix the bug"}),
    )
    .unwrap();
    let mut plan = criteria_plan();
    plan["plan"]["nodes"][0]["checks"]
        .as_array_mut()
        .unwrap()
        .push(json!({
            "as": "verify", "by": [{"agent": "codex", "model": "gpt-6-astra"}]
        }));
    command(&mut runtime, "sender", plan).unwrap();
    command(&mut runtime, "sender", json!({"op": "start"})).unwrap();
    with_worker_and_reviewer(&mut runtime);
    let mut ledger = (*runtime.delivery_state().unwrap()).clone();
    ledger.agents[2].ended = true;
    runtime.delivery_ledger = Ok(Arc::new(ledger.clone()));
    for role in ["agent_id", "reviewer", "verifier"] {
        let patch = json!({role: "agent-3"});
        assert_eq!(
            command(
                &mut runtime,
                "sender",
                json!({"op": "node", "node": "fix", "patch": patch})
            )
            .unwrap_err(),
            "agent_ended",
            "{role}"
        );
    }
    for role in ["agent_id", "reviewer", "verifier"] {
        ledger.agents[2].ended = false;
        runtime.delivery_ledger = Ok(Arc::new(ledger.clone()));
        // Each role gets a fresh node binding, then the same identity is
        // replayed after ending, as an idempotent caller may do.
        let node = runtime
            .missions
            .book
            .get_mut("mission-1")
            .unwrap()
            .nodes
            .iter_mut()
            .find(|node| node.key == "fix")
            .unwrap();
        node.agent_id = None;
        for line in &mut node.criteria {
            for checker in &mut line.checkers {
                checker.agent_id = None;
            }
        }
        let bind = json!({"op": "node", "node": "fix", "patch": {role: "agent-3"}});
        command(&mut runtime, "sender", bind.clone()).unwrap();
        ledger.agents[2].ended = true;
        runtime.delivery_ledger = Ok(Arc::new(ledger.clone()));
        command(&mut runtime, "sender", bind).unwrap();
    }
}

#[test]
fn a_reopened_mission_reads_missing_worker_and_checker_history_after_eviction() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    running_criteria_mission(&mut runtime);
    command(&mut runtime, "sender", json!({"op": "node", "node": "fix", "patch": {"agent_id": "agent-2", "reviewer": "agent-3"}})).unwrap();
    without_gate(&mut runtime);
    command(
        &mut runtime,
        "sender",
        json!({"op": "close", "end": "done"}),
    )
    .unwrap();
    let mut ledger = (*runtime.delivery_state().unwrap()).clone();
    ledger.agents.retain(|record| record.id == "agent-1");
    ledger.next_id = 4;
    ledger.spawns.clear();
    ledger.agents[0].actor.session =
        crate::engine::tokens::session_digest(&ledger.agents[0].session);
    let actor = ledger.agents[0].actor.clone();
    runtime
        .delivery_observations
        .get_mut("sender")
        .unwrap()
        .actor = actor.clone();
    runtime
        .missions
        .book
        .get_mut("mission-1")
        .unwrap()
        .conductor
        .actor = actor;
    ledger.check().unwrap();
    runtime.delivery_ledger = Ok(Arc::new(ledger));
    command(
        &mut runtime,
        "sender",
        json!({"op": "reopen", "mission": "mission-1"}),
    )
    .unwrap();
    let (shown, _) = command(
        &mut runtime,
        "sender",
        json!({"op": "show", "mission": "mission-1", "node": "fix"}),
    )
    .unwrap();
    assert_eq!(shown["node"]["agent_id"], "agent-2");
    assert!(shown["node"]["agent_runtime"].is_null());
    assert!(shown["node"]["pane_id"].is_null());
    assert_eq!(shown["checker_letters"], json!([]));
    assert!(runtime.mission_view_of("mission-1").is_some());
}

/// A replan carries existing bindings forward; only a new binding requires
/// a live registration. Finished or evicted history cannot block unrelated
/// plan edits or retries (the accepted reopened-history policy).
#[test]
fn replanning_keeps_existing_ended_or_missing_workers_and_checkers() {
    for (worker_ended, checker_ended, missing) in [
        (true, false, false),
        (false, true, false),
        (false, false, true),
    ] {
        let fixture = conducting();
        let mut runtime = fixture.runtime.lock().unwrap();
        command(
            &mut runtime,
            "sender",
            json!({"op": "create", "title": "Fix the bug"}),
        )
        .unwrap();
        let mut planned = criteria_plan();
        planned["plan"]["nodes"][0]["delivery"] = json!("direct");
        command(&mut runtime, "sender", planned.clone()).unwrap();
        command(&mut runtime, "sender", json!({"op": "start"})).unwrap();
        with_worker_and_reviewer(&mut runtime);
        command(&mut runtime, "sender", json!({"op": "node", "node": "fix", "patch": {"agent_id": "agent-2", "reviewer": "agent-3"}})).unwrap();
        let mut ledger = (*runtime.delivery_state().unwrap()).clone();
        ledger.agents[1].ended = worker_ended;
        ledger.agents[2].ended = checker_ended;
        if missing {
            ledger.agents.retain(|record| record.id == "agent-1");
        }
        runtime.delivery_ledger = Ok(Arc::new(ledger));
        // Both the identical retry and an unrelated node edit succeed.
        command(&mut runtime, "sender", planned.clone()).unwrap();
        planned["plan"]["nodes"][1]["title"] = json!("Update the guide");
        planned["plan"]["nodes"][1]["change"] = json!("Clarify the documentation task");
        command(&mut runtime, "sender", planned.clone()).unwrap();
        command(&mut runtime, "sender", planned).unwrap();
        let (shown, _) = command(
            &mut runtime,
            "sender",
            json!({"op": "show", "mission": "mission-1", "node": "fix"}),
        )
        .unwrap();
        assert_eq!(shown["node"]["agent_id"], "agent-2");
        let fix = runtime
            .missions
            .book
            .get("mission-1")
            .unwrap()
            .node("fix")
            .unwrap();
        assert!(
            fix.criteria
                .iter()
                .flat_map(|line| &line.checkers)
                .any(|checker| checker.agent_id.as_deref() == Some("agent-3"))
        );
    }
}

// PRD mission-destination: the branch a mission's results go to.

/// The fixture's checkout as the worktree catalog read it: on `branch`
/// (none when detached), in a project whose default branch is `default`.
fn checkout_on(runtime: &mut Runtime, branch: Option<&str>, default: Option<&str>) {
    let project = runtime
        .worktree_catalog
        .projects
        .iter_mut()
        .find(|project| project.root_path == PROJECT)
        .unwrap();
    project.base_branch = default.map(str::to_owned);
    project.worktrees = vec![crate::model::WorktreeSnapshot {
        path: PROJECT.into(),
        branch: branch.map(str::to_owned),
        is_main: true,
        ..Default::default()
    }];
}

/// B1, B3, B15: a mission records the branch its checkout is on when it is
/// made, the project's default branch when that checkout is detached, and
/// nothing while the project's branches were never read; `hide mission
/// show` and the view name it, and a mission that records none publishes
/// none, as one written before destinations does.
#[test]
fn a_mission_records_the_branch_its_checkout_is_on_as_its_destination() {
    for (branch, default, expected) in [
        (Some("feat/login"), Some("main"), Some("feat/login")),
        (None, Some("main"), Some("main")),
        (None, None, None),
    ] {
        let fixture = conducting();
        let mut runtime = fixture.runtime.lock().unwrap();
        if branch.is_some() || default.is_some() {
            checkout_on(&mut runtime, branch, default);
        }
        let (created, _) = command(
            &mut runtime,
            "sender",
            json!({"op": "create", "title": "Fix the bug"}),
        )
        .unwrap();
        assert_eq!(
            created["mission"].get("destination"),
            expected.map(|name| json!(name)).as_ref(),
            "{branch:?} {default:?}"
        );
        let view = runtime.mission_view_of("mission-1").unwrap();
        assert_eq!(view.destination.as_deref(), expected);
        let (shown, _) = command(
            &mut runtime,
            "sender",
            json!({"op": "show", "mission": "mission-1"}),
        )
        .unwrap();
        assert_eq!(
            shown["mission"].get("destination"),
            expected.map(|name| json!(name)).as_ref()
        );
        // The record keeps it, and one without it keeps no key for it.
        let record = serde_json::to_value(&runtime.missions.book.missions[0]).unwrap();
        assert_eq!(
            record.get("destination"),
            expected.map(|name| json!(name)).as_ref()
        );
    }
}

/// B17 and the parent's letter-35602: a mission that records no
/// destination, as one written before destinations, is drawn with the
/// branch the core judges it against, its project's default branch, on the
/// map and the phone alike, here another branch than `main`; its record and
/// `hide mission show` keep saying it records none, and while that branch is
/// unread neither screen names one.
#[test]
fn a_mission_that_records_no_destination_is_drawn_with_the_default_branch_it_is_judged_against() {
    use crate::agent_state::phone::{PhoneMissions, project};
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    running(&mut runtime);
    assert_eq!(
        runtime.missions.book.missions[0].blueprint.destination,
        None
    );
    let drawn = |runtime: &mut Runtime| {
        runtime.refresh_missions();
        let rest = json!({
            "navigator": {"agents": []},
            "missions": serde_json::to_value(&runtime.snapshot.missions).unwrap(),
        });
        let phone = PhoneMissions::project(
            &rest,
            crate::node::TEST_NODE,
            &project(&rest, crate::node::TEST_NODE),
        );
        let on_phone = phone.find("mission-1").expect("the mission is listed");
        (
            runtime.snapshot.missions.items[0].destination.clone(),
            on_phone.destination.clone(),
        )
    };
    assert_eq!(drawn(&mut runtime), (None, None));
    // The project's settings name `develop` its default branch.
    checkout_on(&mut runtime, None, Some("develop"));
    assert_eq!(
        drawn(&mut runtime),
        (Some("develop".to_owned()), Some("develop".to_owned()))
    );
    let (shown, _) = command(
        &mut runtime,
        "sender",
        json!({"op": "show", "mission": "mission-1"}),
    )
    .unwrap();
    assert_eq!(shown["mission"].get("destination"), None);
    let record = serde_json::to_value(&runtime.missions.book.missions[0]).unwrap();
    assert_eq!(record.get("destination"), None);
    // One that records a destination is drawn with it, whatever the default.
    runtime.missions.book.missions[0].blueprint.destination = Some("release/1.2".into());
    runtime.missions.book_edit += 1;
    assert_eq!(
        drawn(&mut runtime),
        (
            Some("release/1.2".to_owned()),
            Some("release/1.2".to_owned())
        )
    );
}

/// PRD mission-destination D-14, B26: an outside node's view says where its
/// work goes, the end of its branch line: an outside pull request's base and state
/// as GitHub answers them, open, merged or closed, and an outside branch the
/// project's default branch it is judged against, which moves the published
/// map with the catalog however the mission's own destination stands. Neither
/// is named before it is read, and no other node carries it.
#[test]
fn an_outside_nodes_view_says_where_its_work_goes() {
    use crate::model::PrState;
    use crate::runtime::missions::OutsideView;
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Fix the bug"}),
    )
    .unwrap();
    command(&mut runtime, "sender", outside_plan()).unwrap();
    command(&mut runtime, "sender", json!({"op": "start"})).unwrap();
    runtime.missions.book.missions[0].blueprint.destination = Some("release/target".into());
    runtime.missions.book_edit += 1;
    let published = |runtime: &mut Runtime| {
        runtime.refresh_missions();
        ["parser", "lib", "fix"].map(|key| {
            runtime.snapshot.missions.items[0]
                .nodes
                .iter()
                .find(|node| node.key == key)
                .unwrap()
                .outside
                .clone()
        })
    };
    let unread = OutsideView {
        base: None,
        state: None,
        reference: None,
    };
    assert_eq!(
        published(&mut runtime),
        [Some(unread.clone()), Some(unread.clone()), None]
    );
    // The catalog names `develop` the project's default branch: the outside branch goes there, not to the mission's
    // destination, with nothing else moving.
    checkout_on(&mut runtime, Some("main"), Some("develop"));
    let develop = Some(OutsideView {
        base: Some("develop".into()),
        state: None,
        reference: None,
    });
    assert_eq!(
        published(&mut runtime),
        [Some(unread), develop.clone(), None]
    );
    for (badge, checks, state) in [
        (
            PullRequestBadge::Open,
            PullRequestChecks::Pending,
            PrState::Pending,
        ),
        (
            PullRequestBadge::Merged,
            PullRequestChecks::Passing,
            PrState::Merged,
        ),
        (
            PullRequestBadge::Closed,
            PullRequestChecks::Passing,
            PrState::Closed,
        ),
    ] {
        let mut outside = pull(1232, "a1", badge, None);
        outside.base_branch = "release/1.2".into();
        outside.checks = checks;
        runtime.github = github(vec![outside], false);
        runtime.missions.github_edit += 1;
        assert_eq!(
            published(&mut runtime),
            [
                Some(OutsideView {
                    base: Some("release/1.2".into()),
                    state: Some(state),
                    reference: None,
                }),
                develop.clone(),
                None
            ],
            "{state:?}"
        );
    }
}

/// B5: a worker of the mission starts its worktree from the destination,
/// which its admission carries off the lock with the mission's project, the
/// repository the spawn judges its own against there (with-hide/hide#2634);
/// a mission that records none names
/// neither, so its worktree starts as it always did.
#[test]
fn a_missions_worker_is_admitted_with_the_destination_its_worktree_starts_from() {
    for (branch, expected) in [(Some("feat/login"), Some("feat/login")), (None, None)] {
        let fixture = conducting();
        let mut runtime = fixture.runtime.lock().unwrap();
        if branch.is_some() {
            checkout_on(&mut runtime, branch, Some("main"));
        }
        command(
            &mut runtime,
            "sender",
            json!({"op": "create", "title": "Fix the bug"}),
        )
        .unwrap();
        command(&mut runtime, "sender", plan()).unwrap();
        command(&mut runtime, "sender", json!({"op": "start"})).unwrap();
        let admitted = |runtime: &Runtime, intent: &str| {
            runtime
                .mission_spawn_admission(&fixture.conductor, None, intent, true)
                .unwrap()
                .unwrap()
        };
        let project = expected.map(|_| PROJECT.to_owned());
        let admission = admitted(&runtime, "plain");
        assert_eq!(admission.destination.as_deref(), expected);
        assert_eq!(admission.project, project);
        assert!(!admission.node_worker);
        // A node's worker is marked so, since it works in the project only.
        assert!(admitted(&runtime, "mission-1:cause").node_worker);
    }
}

/// A running mission of one direct change, `fix` on `feat/fix`, done.
fn done_direct_change(runtime: &mut Runtime) {
    command(
        runtime,
        "sender",
        json!({"op": "create", "title": "Fix the bug"}),
    )
    .unwrap();
    command(runtime, "sender", direct_plan(None)).unwrap();
    command(runtime, "sender", json!({"op": "start"})).unwrap();
    without_gate(runtime);
    command(
        runtime,
        "sender",
        json!({"op": "node", "node": "fix", "patch": {"status": "done", "branch": "feat/fix"}}),
    )
    .unwrap();
}

fn direct_plan(destination: Option<&str>) -> Value {
    let mut plan = json!({"op": "plan", "plan": {"nodes": [
        {"key": "fix", "title": "Fix it", "kind": "change", "delivery": "direct", "criteria": ["it works"]},
    ]}});
    if let Some(destination) = destination {
        plan["plan"]["destination"] = json!(destination);
    }
    plan
}

/// B2, D-03: the plan names another destination; what Hide read against
/// the one before proves nothing for it, an answer asked before the change
/// is dropped when it comes back, and a name Git would not take as one
/// branch is refused with the destination kept.
#[test]
fn a_plan_names_another_destination_and_drops_what_was_read_against_the_one_before() {
    use crate::runtime::mission_outside::Found;
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    checkout_on(&mut runtime, Some("main"), Some("main"));
    done_direct_change(&mut runtime);
    land(&mut runtime, "fix", Found::InMain(Some(HEAD.into())));
    assert_eq!(in_main(&node_view(&runtime, "fix")).as_deref(), Some(HEAD));
    let asked_before = landing_ask(&runtime, "fix");

    for name in [
        "-b",
        "release 1.3",
        "main..next",
        "HEAD",
        " ",
        "origin/feat/x",
    ] {
        assert_eq!(
            command(&mut runtime, "sender", direct_plan(Some(name))).unwrap_err(),
            "mission_destination_invalid",
            "{name:?}"
        );
    }
    // The same destination again changes nothing it read.
    command(&mut runtime, "sender", direct_plan(Some("main"))).unwrap();
    assert_eq!(in_main(&node_view(&runtime, "fix")).as_deref(), Some(HEAD));

    let (planned, _) = command(&mut runtime, "sender", direct_plan(Some("release/1.3"))).unwrap();
    assert_eq!(planned["mission"]["destination"], "release/1.3");
    let fix = node_view(&runtime, "fix");
    assert_eq!((fix.status, in_main(&fix)), (NodeStatus::Done, None));
    answer(&mut runtime, asked_before, Found::InMain(Some(HEAD.into())));
    assert_eq!(in_main(&node_view(&runtime, "fix")), None);
    // A plan that names none keeps the one it has.
    let (planned, _) = command(&mut runtime, "sender", direct_plan(None)).unwrap();
    assert_eq!(planned["mission"]["destination"], "release/1.3");
    land(&mut runtime, "fix", Found::InMain(Some(HEAD.into())));
    assert_eq!(in_main(&node_view(&runtime, "fix")).as_deref(), Some(HEAD));
}

/// A link that counts the refs each read resolves.
struct Counting {
    host: Host,
    resolved: Mutex<Vec<String>>,
}

impl Counting {
    /// How often the last reads resolved `name`, since the count was taken.
    fn take(&self, name: &str) -> usize {
        let mut resolved = self.resolved.lock().unwrap();
        let count = resolved.iter().filter(|seen| *seen == name).count();
        resolved.retain(|seen| seen != name);
        count
    }
}

impl crate::node_access::NodeLink for Counting {
    fn call(
        &self,
        call: hide_node_link::protocol::Call,
        timeout: Duration,
    ) -> Result<crate::node_access::LinkAnswer, crate::node_access::LinkError> {
        if let hide_node_link::protocol::Call::Git {
            command: hide_node_link::git::GitCommand::RefCommit { name },
            ..
        } = &call
        {
            self.resolved.lock().unwrap().push(name.clone());
        }
        self.host.call(call, timeout)
    }
}

/// A repository whose default branch is `trunk`, with `branches` cut from
/// it, each but `trunk` holding one commit of its own, and `trunk` out.
fn repository(branches: &[&str]) -> (tempfile::TempDir, std::path::PathBuf, String) {
    let folder = tempfile::tempdir().unwrap();
    let repo = hide_platform::fs::identity::canonical(folder.path()).unwrap();
    for args in [
        &["init", "-q", "-b", "trunk"][..],
        &["config", "user.name", "Fixture"],
        &["config", "user.email", "fixture@example.invalid"],
        &["config", "commit.gpgsign", "false"],
        &["commit", "-q", "--allow-empty", "-m", "seed"],
    ] {
        git_in(&repo, args);
    }
    for branch in branches {
        git_in(&repo, &["checkout", "-q", "-b", branch, "trunk"]);
        git_in(&repo, &["commit", "-q", "--allow-empty", "-m", branch]);
    }
    git_in(&repo, &["checkout", "-q", "trunk"]);
    let root = hide_platform::path::to_wire(&repo).unwrap();
    (folder, repo, root)
}

/// Merges `branch` into `into` and leaves `trunk` out again.
fn merge_into(repo: &std::path::Path, into: &str, branch: &str) {
    git_in(repo, &["checkout", "-q", into]);
    git_in(repo, &["merge", "-q", "--no-ff", "-m", branch, branch]);
    git_in(repo, &["checkout", "-q", "trunk"]);
}

/// Makes the repository at `root`, whose default branch is `trunk`, the
/// project of the fixture's mission.
fn in_repository(runtime: &mut Runtime, root: &str) {
    runtime.missions.book.missions[0].project = root.to_owned();
    runtime
        .worktree_catalog
        .projects
        .push(crate::model::ProjectWorktreesSnapshot {
            root_path: root.to_owned(),
            base_branch: Some("trunk".into()),
            ..Default::default()
        });
}

/// B7, B9, B10, B43: with a destination other than the default branch, a
/// direct change is in once its branch is in the destination, never
/// because it is in the default branch; an outside branch is still judged
/// against the default branch; a done node stays done through every read;
/// the mission closes as waiting while a branch is not in the destination
/// and is done by itself once the last one is. Each base is resolved once a
/// read, however many nodes are judged against it.
#[test]
fn a_mission_with_another_destination_lands_its_changes_there_and_outside_branches_in_the_default_branch()
 {
    let (_folder, repo, root) = repository(&["feat/x", "feat/a", "feat/b", "feat/lib"]);
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Fix the bug"}),
    )
    .unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "plan", "plan": {"destination": "feat/x", "nodes": [
            {"key": "lib", "title": "The library branch", "kind": "wait", "wait": {"branch": "feat/lib"}},
            {"key": "a", "title": "A", "kind": "change", "delivery": "direct", "criteria": ["a works"]},
            {"key": "b", "title": "B", "kind": "change", "delivery": "direct", "criteria": ["b works"]},
        ]}}),
    )
    .unwrap();
    command(&mut runtime, "sender", json!({"op": "start"})).unwrap();
    without_gate(&mut runtime);
    for node in ["a", "b"] {
        command(
            &mut runtime,
            "sender",
            json!({"op": "node", "node": node, "patch": {"status": "done", "branch": format!("feat/{node}")}}),
        )
        .unwrap();
    }
    in_repository(&mut runtime, &root);
    let link = Counting {
        host: Host(hide_host::serve::Env::standalone(Some(repo.clone()))),
        resolved: Mutex::default(),
    };
    let device = crate::node::TEST_NODE;
    let read = |runtime: &mut Runtime| {
        runtime.read_outside_through(device, &root, &link);
        // Two changes are judged against the destination, and the outside
        // branch against the default branch until it is done: each base is
        // resolved once.
        for base in ["feat/x", "origin/feat/x"] {
            assert_eq!(link.take(base), 1, "{base}");
        }
        let outside = usize::from(node_view(runtime, "lib").status != NodeStatus::Done);
        for base in ["trunk", "origin/trunk"] {
            assert!(link.take(base) <= outside.max(1), "{base}");
        }
        let landed = |key: &str| {
            let node = node_view(runtime, key);
            assert_eq!(node.status, NodeStatus::Done, "{key} stays done");
            in_main(&node)
        };
        (
            landed("a"),
            landed("b"),
            node_view(runtime, "lib").status,
            mission_status(runtime),
        )
    };
    let head = |branch: &str| git_in(&repo, &["rev-parse", branch]);
    let (running, working) = (MissionStatus::Running, NodeStatus::Working);

    assert_eq!(read(&mut runtime), (None, None, working, running));
    // In the default branch is not in the destination.
    merge_into(&repo, "trunk", "feat/a");
    assert_eq!(read(&mut runtime), (None, None, working, running));
    // An outside branch in the destination is not in the default branch.
    merge_into(&repo, "feat/x", "feat/lib");
    assert_eq!(read(&mut runtime), (None, None, working, running));
    merge_into(&repo, "feat/x", "feat/a");
    let a = Some(head("feat/a"));
    assert_eq!(read(&mut runtime), (a.clone(), None, working, running));
    merge_into(&repo, "trunk", "feat/lib");
    assert_eq!(
        read(&mut runtime),
        (a.clone(), None, NodeStatus::Done, running)
    );

    // `b` is not in the destination yet, so the close waits on it alone.
    let (closed, _) = command(
        &mut runtime,
        "sender",
        json!({"op": "close", "end": "merge_wait"}),
    )
    .unwrap();
    assert_eq!(closed["mission"]["status"], "merge_wait");
    assert_eq!(closed["mission"]["landing_order"], json!(["b"]));
    // The destination moving on takes nothing back.
    git_in(&repo, &["checkout", "-q", "feat/x"]);
    git_in(&repo, &["commit", "-q", "--allow-empty", "-m", "more"]);
    git_in(&repo, &["checkout", "-q", "trunk"]);
    assert_eq!(
        read(&mut runtime),
        (a.clone(), None, NodeStatus::Done, MissionStatus::MergeWait)
    );
    merge_into(&repo, "feat/x", "feat/b");
    runtime.read_outside_through(device, &root, &link);
    assert_eq!(mission_status(&runtime), MissionStatus::Done);
    assert_eq!(
        (
            in_main(&node_view(&runtime, "a")),
            in_main(&node_view(&runtime, "b"))
        ),
        (a, Some(head("feat/b")))
    );
}

/// B8: a branch squashed into the destination is in by the head of the
/// pull request GitHub merged into that branch; the same head merged into
/// the default branch proves nothing for another destination.
#[test]
fn a_pull_request_squashed_into_the_destination_proves_its_branch_there() {
    let (_folder, repo, root) = repository(&["feat/x", "feat/fix"]);
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    done_direct_change(&mut runtime);
    command(&mut runtime, "sender", direct_plan(Some("feat/x"))).unwrap();
    in_repository(&mut runtime, &root);
    let host = Host(hide_host::serve::Env::standalone(Some(repo.clone())));
    let device = crate::node::TEST_NODE;
    let head = git_in(&repo, &["rev-parse", "feat/fix"]);
    let merged_into = |runtime: &mut Runtime, base: &str| {
        let mut merged = pull(7, &head, PullRequestBadge::Merged, None);
        merged.base_branch = base.into();
        runtime.github = GithubSnapshot {
            projects: vec![GithubProjectSnapshot {
                pull_requests_read: true,
                root_path: root.clone(),
                pull_requests: vec![merged],
                ..Default::default()
            }],
        };
        runtime.read_outside_through(device, &root, &host);
        in_main(&node_view(runtime, "fix"))
    };
    assert_eq!(merged_into(&mut runtime, "trunk"), None);
    assert_eq!(merged_into(&mut runtime, "feat/x"), Some(head.clone()));
}

/// B11: a destination Hide cannot find, locally or as last fetched, lands
/// nothing: the node reads unread, with the reason naming the branch in the
/// log, what was read before is not kept as proof, and Hide does not close
/// the mission by itself, though every node is done. Once a read finds the
/// destination again the mission closes as it would have.
#[test]
fn a_destination_hide_cannot_find_lands_nothing_and_holds_the_missions_own_close() {
    let (_folder, repo, root) = repository(&["feat/x", "feat/a", "feat/b"]);
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    two_done_branches(&mut runtime);
    command(
        &mut runtime,
        "sender",
        json!({"op": "plan", "plan": {"destination": "feat/x", "nodes": [
            {"key": "a", "title": "A", "kind": "change", "delivery": "direct", "criteria": ["a works"]},
            {"key": "b", "title": "B", "kind": "change", "delivery": "direct", "criteria": ["b works"]},
        ]}}),
    )
    .unwrap();
    in_repository(&mut runtime, &root);
    let host = Host(hide_host::serve::Env::standalone(Some(repo.clone())));
    let device = crate::node::TEST_NODE;
    for branch in ["feat/a", "feat/b"] {
        merge_into(&repo, "feat/x", branch);
    }
    runtime.read_outside_through(device, &root, &host);
    assert!(in_main(&node_view(&runtime, "a")).is_some());

    // The destination is deleted (merged into the default branch first, or
    // not): the next read finds neither it nor its last fetched copy.
    git_in(&repo, &["branch", "-q", "-D", "feat/x"]);
    let ((), records) = crate::diagnostics::capture(|| {
        runtime.read_outside_through(device, &root, &host);
    });
    let reason = records
        .iter()
        .find(|record| record["kind"] == "mission.outside_unread")
        .and_then(|record| record["reason"].as_str())
        .unwrap_or_default()
        .to_owned();
    assert!(reason.contains("feat/x"), "{reason}");
    for key in ["a", "b"] {
        let node = node_view(&runtime, key);
        assert_eq!(
            (node.status, node.unread, in_main(&node)),
            (NodeStatus::Done, true, None),
            "{key}"
        );
    }
    // `hide mission show <node>` says why, where the Conductor reads it.
    let (shown, _) = command(&mut runtime, "sender", json!({"op": "show", "node": "a"})).unwrap();
    assert_eq!(shown["unread_reason"], json!(reason));
    let now = crate::runtime::unix_milliseconds();
    runtime.drive_mission_health(now);
    assert_eq!(mission_status(&runtime), MissionStatus::Running);

    // The plan names a destination that holds the work: nothing is lost.
    git_in(&repo, &["branch", "-q", "release", "feat/a"]);
    merge_into(&repo, "release", "feat/b");
    command(
        &mut runtime,
        "sender",
        json!({"op": "plan", "plan": {"destination": "release", "nodes": [
            {"key": "a", "title": "A", "kind": "change", "delivery": "direct", "criteria": ["a works"]},
            {"key": "b", "title": "B", "kind": "change", "delivery": "direct", "criteria": ["b works"]},
        ]}}),
    )
    .unwrap();
    runtime.read_outside_through(device, &root, &host);
    runtime.drive_mission_health(now);
    assert_eq!(mission_status(&runtime), MissionStatus::Done);
}

/// PRD mission-multi-repo D-6, review S11: a mission whose nodes land in
/// two repositories holds its own close while either repository's
/// destination is lost; the other repository's answer finding its own
/// destination does not let it go.
#[test]
fn a_lost_destination_of_one_repository_holds_the_close_whatever_the_other_answers() {
    let (_home_folder, home_repo, home) = repository(&["feat/x", "feat/a"]);
    let (lib_folder, lib_repo, lib) = repository(&["feat/y", "feat/b"]);
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    runtime.own_node = Arc::new(hide_node::Local::new(Some(lib_folder.path().to_owned())));
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Two repositories"}),
    )
    .unwrap();
    in_repository(&mut runtime, &home);
    command(
        &mut runtime,
        "sender",
        json!({"op": "plan", "plan": {"destination": "feat/x",
            "repos": {"lib": {"path": lib, "destination": "feat/y"}},
            "nodes": [
                {"key": "a", "title": "A", "kind": "change", "delivery": "direct", "criteria": ["a works"]},
                {"key": "b", "title": "B", "kind": "change", "delivery": "direct", "repos": ["lib"],
                 "criteria": ["b works"]},
            ]}}),
    )
    .unwrap();
    command(&mut runtime, "sender", json!({"op": "start"})).unwrap();
    with_worker_and_reviewer(&mut runtime);
    for (node, agent, pane) in [("a", "agent-2", "recipient"), ("b", "agent-3", "reviewer")] {
        command(
            &mut runtime,
            "sender",
            json!({"op": "node", "node": node, "patch": {"status": "working", "agent_id": agent, "branch": format!("feat/{node}")}}),
        )
        .unwrap();
        command(&mut runtime, pane, record_of(node, "c1", json!({}))).unwrap();
        command(
            &mut runtime,
            "sender",
            json!({"op": "node", "node": node, "patch": {"status": "done"}}),
        )
        .unwrap();
    }
    let device = crate::node::TEST_NODE;
    let home_host = Host(hide_host::serve::Env::standalone(Some(home_repo.clone())));
    let lib_host = Host(hide_host::serve::Env::standalone(Some(lib_repo.clone())));
    merge_into(&home_repo, "feat/x", "feat/a");
    merge_into(&lib_repo, "feat/y", "feat/b");
    // Home's destination is gone; lib's answers and finds its own.
    git_in(&home_repo, &["branch", "-q", "-D", "feat/x"]);
    runtime.read_outside_through(device, &home, &home_host);
    runtime.read_outside_through(device, &lib, &lib_host);
    assert!(runtime.missions.outside.destination_lost("mission-1"));
    runtime.drive_mission_health(crate::runtime::unix_milliseconds());
    assert_eq!(mission_status(&runtime), MissionStatus::Running);
    // Home's found again: nothing holds the close.
    git_in(&home_repo, &["branch", "-q", "feat/x", "feat/a"]);
    runtime.read_outside_through(device, &home, &home_host);
    runtime.read_outside_through(device, &lib, &lib_host);
    assert!(!runtime.missions.outside.destination_lost("mission-1"));
}

/// A published mission cut to what its record alone decides, as
/// `scripts/release_state/scenario.py` (`published_mission`) cut what the
/// release itself published.
fn published(mission: &Value) -> Value {
    let field = |value: &Value, name: &str| value.get(name).cloned().unwrap_or(Value::Null);
    let mut cut = serde_json::Map::new();
    for name in [
        "id",
        "title",
        "status",
        "scope",
        "decision",
        "landing_order",
        "stack_waiting",
        "report",
    ] {
        cut.insert(name.into(), field(mission, name));
    }
    let nodes: Vec<Value> = mission["nodes"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|node| {
            let mut row = serde_json::Map::new();
            for name in [
                "key",
                "kind",
                "preset",
                "delivery",
                "status",
                "depends_on",
                "branch",
                "base_pr",
                "commit",
                "verdict",
                "checks",
                "landing",
                "external",
                "line",
            ] {
                row.insert(name.into(), field(node, name));
            }
            let list = |name: &str| node[name].as_array().cloned().unwrap_or_default();
            // As `published_mission` cuts it: by repository and number once
            // the mission works in two or more, by number otherwise.
            let named = mission["repos"].as_array().map_or(0, |repos| {
                repos.iter().filter(|repo| repo["worked"] == true).count()
            }) > 1;
            row.insert(
                "prs".into(),
                list("prs")
                    .iter()
                    .map(|pull| {
                        if named {
                            json!([pull["repo"], pull["number"]])
                        } else {
                            pull["number"].clone()
                        }
                    })
                    .collect(),
            );
            row.insert(
                "criteria".into(),
                list("criteria")
                    .iter()
                    .map(|line| json!([line["key"], line["kind"], line["state"]]))
                    .collect(),
            );
            row.insert("gate".into(), field(&node["gate"], "state"));
            // A release before one wait state published a node's own hold
            // as `hold`; this build's `wait` that is not the mission's.
            let own_wait = node["wait"]
                .as_object()
                .filter(|wait| wait.get("mission") == Some(&json!(false)))
                .map(|_| &node["wait"]);
            row.insert(
                "hold".into(),
                field(own_wait.unwrap_or(&node["hold"]), "why"),
            );
            Value::Object(row)
        })
        .collect();
    cut.insert("nodes".into(), Value::Array(nodes));
    Value::Object(cut)
}

/// PRD mission-destination B15, B42: the missions a released build stored
/// (closed done, waiting for a branch, and running with nodes at work,
/// stacked on a pull request, behind a gate asked and a gate passed,
/// waiting on an outside branch, verified, and worked on a device) are read
/// by this build as that build published them: the same state, landing,
/// lines, gates and results. Each keeps the destination its release stored:
/// a release before destinations (1.2.7 and older) stored none and none is
/// written one, and a later release's recorded branch is read unchanged.
/// The first evaluation after the upgrade reopens, closes or moves nothing.
#[test]
fn a_released_builds_missions_read_as_that_build_published_them() {
    use crate::node_migration::upgrade_tests::{fixtures, started};
    let by_id = |missions: Vec<Value>| -> std::collections::BTreeMap<String, Value> {
        missions
            .into_iter()
            .map(|mission| (mission["id"].as_str().unwrap().to_owned(), mission))
            .collect()
    };
    let mut compared = Vec::new();
    for folder in fixtures() {
        let tag = folder.file_name().unwrap().to_string_lossy().into_owned();
        // Each mission's destination as the release itself wrote it, read
        // from the release folder rather than through this build's reader:
        // the folder book (`missions/<id>.json`) from 1.2.8, the single
        // `missions.json` before it.
        let stored_destinations: std::collections::BTreeMap<String, Value> = {
            let book = folder.join("missions");
            let files: Vec<std::path::PathBuf> = if book.is_dir() {
                std::fs::read_dir(&book)
                    .unwrap()
                    .map(|entry| entry.unwrap().path())
                    .filter(|path| {
                        path.file_name()
                            .and_then(|name| name.to_str())
                            .is_some_and(|name| {
                                name.starts_with("mission-") && name.ends_with(".json")
                            })
                    })
                    .collect()
            } else {
                vec![folder.join("missions.json")]
                    .into_iter()
                    .filter(|path| path.is_file())
                    .collect()
            };
            files
                .iter()
                .flat_map(|path| {
                    let file: Value =
                        serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
                    file["missions"].as_array().cloned().unwrap_or_default()
                })
                .map(|mission| {
                    let id = mission["id"].as_str().unwrap().to_owned();
                    (
                        id,
                        mission.get("destination").cloned().unwrap_or(Value::Null),
                    )
                })
                .collect()
        };
        let state = started(&folder);
        let store = crate::mission_store::MissionStore::new(state.path());
        let restored = store.restore();
        let root = tempfile::tempdir().unwrap();
        let (runtime, ..) = fixture(root.path());
        let mut runtime = runtime.lock().unwrap();
        runtime.install_mission_store(store, restored);
        assert_eq!(runtime.missions.unreadable, None, "{tag}");
        for mission in &runtime.missions.book.missions {
            let stored = stored_destinations
                .get(&mission.id)
                .cloned()
                .unwrap_or(Value::Null);
            assert_eq!(
                json!(mission.blueprint.destination),
                stored,
                "{tag} {}",
                mission.id
            );
            let record = serde_json::to_value(mission).unwrap();
            assert_eq!(
                record.get("destination").cloned().unwrap_or(Value::Null),
                stored,
                "{tag} {}",
                mission.id
            );
        }
        let read = |runtime: &Runtime| {
            let ids: Vec<String> = runtime
                .missions
                .book
                .missions
                .iter()
                .map(|mission| mission.id.clone())
                .collect();
            by_id(
                ids.iter()
                    .map(|id| published(&json!(runtime.mission_view_of(id).unwrap())))
                    .collect(),
            )
        };
        // Not `with_extension`: a tag's dots are not an extension.
        let report = folder.parent().unwrap().join(format!("{tag}.json"));
        let report: Value = serde_json::from_slice(&std::fs::read(report).unwrap()).unwrap();
        // A folder made before the release's own view was kept names none.
        // A release before general nodes published a research or verify
        // node's kind as such: this build reads it as a general node with
        // that preset (PRD node-presets D-05, B7), and every other node with
        // none. A release before waits published a waiting node's kind as
        // `external`: this build reads it as `wait` (PRD core-wait D-18).
        let expected = by_id(
            report["missions"]
                .as_array()
                .cloned()
                .unwrap_or_default()
                .into_iter()
                .map(|mut mission| {
                    for node in mission["nodes"].as_array_mut().into_iter().flatten() {
                        let preset = match node["kind"].as_str() {
                            Some(old @ ("research" | "verify")) => {
                                let old = json!(old);
                                node["kind"] = json!("general");
                                old
                            }
                            _ => node.get("preset").cloned().unwrap_or(Value::Null),
                        };
                        node["preset"] = preset;
                        if node["kind"] == "external" {
                            node["kind"] = json!("wait");
                        }
                    }
                    mission
                })
                .collect(),
        );
        let now = read(&runtime);
        if !expected.is_empty() {
            assert_eq!(now, expected, "{tag}");
            compared.push((tag.clone(), expected.len()));
        }
        runtime.drive_mission_health(crate::runtime::unix_milliseconds());
        assert_eq!(
            read(&runtime),
            now,
            "{tag}: the first evaluation moved a mission"
        );
    }
    assert!(
        compared.iter().any(|(_, missions)| *missions >= 4),
        "no release folder holds the missions in each state: {compared:?}"
    );
}

/// A criteria mission of `scope` whose fix node the plan gives the operator
/// to merge when `operator_merge` names why, with every line of fix met and
/// its pull request 7 open, not yet approved.
fn merge_owner_mission(runtime: &mut Runtime, scope: &str, operator_merge: Option<&str>) {
    command(
        runtime,
        "sender",
        json!({"op": "create", "title": "Fix the bug", "scope": scope}),
    )
    .unwrap();
    let mut plan = criteria_plan();
    if let Some(why) = operator_merge {
        plan["plan"]["nodes"][0]["operator_merge"] = json!(why);
    }
    command(runtime, "sender", plan).unwrap();
    command(runtime, "sender", json!({"op": "start"})).unwrap();
    with_worker_and_reviewer(runtime);
    checkout_at(runtime, HEAD);
    met_fix(runtime);
}

/// GitHub answers pull request 7 of the fixture at `HEAD` as `badge` with
/// `review`, and Hide reads the mission on it.
fn github_answers(runtime: &mut Runtime, badge: PullRequestBadge, review: Option<ReviewDecision>) {
    let read = github(vec![pull(7, HEAD, badge, review)], false);
    runtime.github = read.clone();
    runtime.note_mission_pulls(crate::node::TEST_NODE, &read);
    runtime.drive_mission_health(crate::runtime::unix_milliseconds());
}

/// The fix node's merge as the map reads it: who, why, where it stands.
fn fix_merge(
    runtime: &Runtime,
) -> Option<(
    crate::runtime::mission_landing::MergeBy,
    Option<String>,
    crate::runtime::mission_landing::MergeStep,
)> {
    node_view(runtime, "fix")
        .merge
        .map(|merge| (merge.by, merge.why, merge.state))
}

/// Whether the device's Needs You lists mission-1 as its own item, the
/// number the sidebar, the Overview and the device rail read.
fn mission_asked(runtime: &mut Runtime) -> bool {
    runtime.snapshot_delta_payload(0);
    runtime
        .snapshot
        .navigator
        .devices
        .iter()
        .find(|device| device.id == crate::node::TEST_NODE)
        .is_some_and(|device| {
            device
                .agent_scope
                .mission_asks
                .contains(&"mission-1".to_owned())
        })
}

/// PRD mission-destination B18, B19, B21-B23, D-10, D-11: a node the plan
/// gives the operator to merge, in a mission that goes through the merge,
/// is no turn while its pull request is not ready; once it is green and
/// approved the node is done with its merge left (`left` to merge), and
/// the operator's turn and Needs You item rise on it. Nothing else
/// finished first, so the mission closes waiting on that merge with a
/// report naming the node and its pull request, and the operator's merge
/// on GitHub alone settles it: the next read finds it merged and the
/// mission done.
#[test]
fn a_node_the_operator_merges_is_done_when_ready_and_its_merge_waits_for_them() {
    use crate::runtime::mission_landing::NodeLanding;
    use crate::runtime::mission_landing::{LandingAction, LandingProof, MergeBy, MergeStep};
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    let why = "DB 변경은 직접 보고 머지하시도록";
    merge_owner_mission(&mut runtime, "merge", Some(why));
    let mine = || Some((MergeBy::Operator, Some(why.to_owned()), MergeStep::Ahead));

    // Green but its approval still asked for: planned for the operator,
    // nothing asked yet.
    github_answers(
        &mut runtime,
        PullRequestBadge::Open,
        Some(ReviewDecision::ReviewRequired),
    );
    assert_eq!(node_view(&runtime, "fix").status, NodeStatus::Working);
    assert_eq!(fix_merge(&runtime), mine());
    assert!(
        !mission_asked(&mut runtime),
        "no turn before the pull request is ready"
    );

    // Ready: the node is done without its merge, and the merge is the operator's now.
    github_answers(
        &mut runtime,
        PullRequestBadge::Open,
        Some(ReviewDecision::Approved),
    );
    let fix = node_view(&runtime, "fix");
    assert_eq!(fix.status, NodeStatus::Done);
    assert_eq!(
        fix.landing,
        Some(NodeLanding::Left {
            action: LandingAction::Merge
        })
    );
    assert_eq!(
        fix_merge(&runtime),
        Some((MergeBy::Operator, Some(why.to_owned()), MergeStep::Due))
    );
    assert_eq!(
        mission_status(&runtime),
        MissionStatus::Running,
        "docs is open"
    );
    assert!(
        mission_asked(&mut runtime),
        "the operator's turn rises on it"
    );
    assert_eq!(
        runtime.mission_view_of("mission-1").unwrap().landing_order,
        vec!["fix".to_owned()]
    );

    // A review asking for changes takes the turn back down until it is ready again.
    github_answers(
        &mut runtime,
        PullRequestBadge::Open,
        Some(ReviewDecision::ChangesRequested),
    );
    assert_eq!(fix_merge(&runtime), mine());
    assert!(!mission_asked(&mut runtime));
    github_answers(
        &mut runtime,
        PullRequestBadge::Open,
        Some(ReviewDecision::Approved),
    );

    // The rest finishes first: the mission waits on the operator's merge and says which.
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "docs", "patch": {"status": "dropped"}}),
    )
    .unwrap();
    runtime.drive_mission_health(crate::runtime::unix_milliseconds());
    assert_eq!(mission_status(&runtime), MissionStatus::MergeWait);
    let report = runtime
        .missions
        .book
        .get("mission-1")
        .unwrap()
        .report
        .clone()
        .unwrap();
    assert!(
        report.contains("Left for the operator to merge (1):\n- Fix it (fix) · PR #7 · DB 변경은"),
        "{report}"
    );
    assert!(
        mission_asked(&mut runtime),
        "still theirs while the mission waits"
    );

    // The operator merges on GitHub; Hide's next read settles it with nothing pressed.
    github_answers(
        &mut runtime,
        PullRequestBadge::Merged,
        Some(ReviewDecision::Approved),
    );
    let fix = node_view(&runtime, "fix");
    assert_eq!(
        fix.landing,
        Some(NodeLanding::Landed {
            proof: LandingProof::Merged
        })
    );
    assert_eq!(
        fix_merge(&runtime),
        Some((MergeBy::Operator, Some(why.to_owned()), MergeStep::Merged))
    );
    assert_eq!(mission_status(&runtime), MissionStatus::Done);
    assert!(!mission_asked(&mut runtime));
}

/// PRD mission-destination B20, D-35: in a mission whose scope ends at
/// ready pull requests every one is the operator's to merge, but a ready
/// one raises no turn and no Needs You item; the mission closes waiting on
/// the merges as before, its report naming what to merge, and their merge
/// settles it.
#[test]
fn a_ready_pull_request_of_a_scope_pr_mission_asks_the_operator_nothing() {
    use crate::runtime::mission_landing::{MergeBy, MergeStep};
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    merge_owner_mission(&mut runtime, "pr", None);
    let theirs = |state| Some((MergeBy::Operator, None, state));
    github_answers(
        &mut runtime,
        PullRequestBadge::Open,
        Some(ReviewDecision::ReviewRequired),
    );
    assert_eq!(fix_merge(&runtime), theirs(MergeStep::Ahead));

    github_answers(
        &mut runtime,
        PullRequestBadge::Open,
        Some(ReviewDecision::Approved),
    );
    assert_eq!(node_view(&runtime, "fix").status, NodeStatus::Done);
    assert_eq!(fix_merge(&runtime), theirs(MergeStep::Ahead), "never due");
    assert!(!mission_asked(&mut runtime));

    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "docs", "patch": {"status": "dropped"}}),
    )
    .unwrap();
    runtime.drive_mission_health(crate::runtime::unix_milliseconds());
    assert_eq!(mission_status(&runtime), MissionStatus::MergeWait);
    let report = runtime
        .missions
        .book
        .get("mission-1")
        .unwrap()
        .report
        .clone()
        .unwrap();
    assert!(
        report.ends_with("Left for the operator to merge (1):\n- Fix it (fix) · PR #7"),
        "{report}"
    );
    assert_eq!(fix_merge(&runtime), theirs(MergeStep::Ahead));
    assert!(
        !mission_asked(&mut runtime),
        "a waiting mission's merges ask nothing new"
    );

    github_answers(
        &mut runtime,
        PullRequestBadge::Merged,
        Some(ReviewDecision::Approved),
    );
    assert_eq!(fix_merge(&runtime), theirs(MergeStep::Merged));
    assert_eq!(mission_status(&runtime), MissionStatus::Done);
}

/// PRD mission-destination B49: a node left to the scope in a mission that
/// goes through the merge is the Conductor's to merge, as before: ready
/// and approved it still works until GitHub says merged, and nothing waits
/// on the operator.
#[test]
fn a_node_the_conductor_merges_waits_for_the_merge_as_before() {
    use crate::runtime::mission_landing::{MergeBy, MergeStep};
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    merge_owner_mission(&mut runtime, "merge", None);
    github_answers(
        &mut runtime,
        PullRequestBadge::Open,
        Some(ReviewDecision::Approved),
    );
    assert_eq!(node_view(&runtime, "fix").status, NodeStatus::Working);
    assert_eq!(
        fix_merge(&runtime),
        Some((MergeBy::Conductor, None, MergeStep::Ahead))
    );
    assert!(!mission_asked(&mut runtime));
    github_answers(
        &mut runtime,
        PullRequestBadge::Merged,
        Some(ReviewDecision::Approved),
    );
    assert_eq!(node_view(&runtime, "fix").status, NodeStatus::Done);
    assert_eq!(
        fix_merge(&runtime),
        Some((MergeBy::Conductor, None, MergeStep::Merged))
    );
    // Work that merges nothing of the mission's has no merge at all.
    assert_eq!(node_view(&runtime, "docs").merge, None);
}

/// PRD mission-destination D-10: only a change delivered by pull request in
/// a mission that goes through the merge takes the operator's merge, with
/// why in one line; a replan that leaves it out keeps it, `null` gives the
/// node back to the scope, and a scope `pr` plan cannot keep one.
#[test]
fn a_plan_gives_the_operator_a_merge_only_where_the_scope_would_not() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Fix the bug", "scope": "merge"}),
    )
    .unwrap();
    let plan = |fix: Value, docs: Value, scope: &str| {
        let mut plan = criteria_plan();
        plan["plan"]["scope"] = json!(scope);
        for (at, extra) in [(0, fix), (1, docs)] {
            for (key, value) in extra.as_object().unwrap() {
                plan["plan"]["nodes"][at][key] = value.clone();
            }
        }
        plan
    };
    let refused = |runtime: &mut Runtime, plan: Value| {
        let refusal = command(runtime, "sender", plan).unwrap_err();
        refusal.split('\u{1f}').next().unwrap().to_owned()
    };
    let invalid = "mission_operator_merge_invalid".to_owned();
    for (fix, docs) in [
        (json!({}), json!({"operator_merge": "보고 싶어서"})),
        (
            json!({"delivery": "direct", "operator_merge": "보고 싶어서"}),
            json!({}),
        ),
        (json!({"operator_merge": "  "}), json!({})),
        (json!({"operator_merge": "가".repeat(81)}), json!({})),
        (json!({"operator_merge": "두 줄\n이유"}), json!({})),
    ] {
        assert_eq!(refused(&mut runtime, plan(fix, docs, "merge")), invalid);
    }
    assert_eq!(
        refused(
            &mut runtime,
            plan(json!({"operator_merge": "보고 싶어서"}), json!({}), "pr")
        ),
        invalid,
        "with scope pr it is the operator's already"
    );
    let why = |runtime: &Runtime| {
        runtime
            .missions
            .book
            .get("mission-1")
            .unwrap()
            .blueprint
            .nodes[0]
            .operator_merge
            .clone()
    };
    command(
        &mut runtime,
        "sender",
        plan(
            json!({"operator_merge": " 가".repeat(26)}),
            json!({}),
            "merge",
        ),
    )
    .unwrap();
    assert_eq!(why(&runtime), Some(" 가".repeat(26).trim().to_owned()));
    command(&mut runtime, "sender", plan(json!({}), json!({}), "merge")).unwrap();
    assert!(
        why(&runtime).is_some(),
        "a replan that leaves it out keeps it"
    );
    assert_eq!(
        refused(&mut runtime, plan(json!({}), json!({}), "pr")),
        invalid,
        "a scope pr plan cannot keep it"
    );
    command(
        &mut runtime,
        "sender",
        plan(json!({"operator_merge": null}), json!({}), "pr"),
    )
    .unwrap();
    assert_eq!(why(&runtime), None);
}

/// A node can hold several PRs. Its report must name every still-open
/// one, even when the most recently held PR has already settled (F1).
#[test]
fn an_operator_merge_report_names_all_open_held_pull_requests() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    merge_owner_mission(&mut runtime, "merge", Some("DB review"));
    let mission = runtime.missions.book.get_mut("mission-1").unwrap();
    for (merged, closed, expected) in [
        (false, false, "PR #31 #37"),
        (true, false, "PR #31"),
        (false, true, "PR #31"),
    ] {
        let node = mission
            .nodes
            .iter_mut()
            .find(|node| node.key == "fix")
            .unwrap();
        node.status = NodeStatus::Done;
        node.prs = vec![31, 37];
        node.pr_seen.clear();
        for number in [31, 37] {
            node.pr_seen.push(crate::missions::PrSeen {
                number,
                head: Some(HEAD.into()),
                merged: number == 37 && merged,
                closed: number == 37 && closed,
                changes_requested: false,
                ci_told: vec![],
                ready_owed: None,
                idle_told: false,
            });
        }
        let projected =
            crate::runtime::mission_landing::node_merge(mission, mission.node_at(0), true).unwrap();
        assert_eq!(
            projected.prs,
            if merged || closed {
                vec![31]
            } else {
                vec![31, 37]
            }
        );
        let report = crate::runtime::mission_health::closing_report(mission);
        let (_, left) = report
            .split_once("Left for the operator to merge (1):\n")
            .unwrap();
        assert_eq!(left, format!("- Fix it (fix) · {expected} · DB review"));
    }
}

/// A stall's letter asks its Conductor for a move and says when the operator
/// is shown it, and a failed review's warning promises no stall (operator
/// decision 2026-11-12): on mission-60 a `warning_stood` letter said
/// "nothing unless the operator asks", the Conductor did nothing, and the
/// operator's safety net rose 20 minutes later with nothing for them to do.
#[test]
fn a_stall_letter_asks_for_a_move_and_a_failed_review_promises_no_stall() {
    use crate::missions::{AttentionReason, PendingWake, WakeEvent, WarningKind};
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Fix the bug"}),
    )
    .unwrap();
    command(&mut runtime, "sender", criteria_plan()).unwrap();
    let mission = runtime.missions.book.get("mission-1").unwrap();
    let body = |event, reason, warning| {
        crate::runtime::missions::wake_body(
            mission,
            &PendingWake {
                seq: 1,
                node: "fix".into(),
                pr: None,
                repo: None,
                event,
                head: None,
                to: None,
                reason,
                why: None,
                action: None,
                warning,
                ci: None,
                line: None,
                key: None,
                since_unix_ms: None,
                notified: false,
                opened_seq: None,
                round: None,
                owed: Vec::new(),
                handed_back: None,
            },
        )
    };
    let stood = body(
        WakeEvent::Attention,
        Some(AttentionReason::WarningStood),
        None,
    );
    assert!(
        !stood.contains("nothing unless the operator asks"),
        "{stood}"
    );
    assert!(stood.contains("shown it in 20 minutes"), "{stood}");
    let review = body(WakeEvent::Warning, None, Some(WarningKind::ReviewFails));
    assert!(!review.contains("raised on the node"), "{review}");
    let stop = body(WakeEvent::Warning, None, Some(WarningKind::Stopped));
    assert!(
        stop.contains("still stands in 30 minutes it is raised on the node"),
        "{stop}"
    );
}

/// A two-node mission whose `host` waits on finish line `c1` of `core`, the
/// contract it needs, rather than on `core`'s merge; `core`'s worker
/// (`recipient`) works on branch `m82/core` with pull request 11.
fn stacked_on_a_line(runtime: &mut Runtime) {
    command(
        runtime,
        "sender",
        json!({"op": "create", "title": "Contract first"}),
    )
    .unwrap();
    command(
        runtime,
        "sender",
        json!({"op": "plan", "plan": {"nodes": [
            {"key": "core", "title": "Core", "kind": "change", "delivery": "pr",
             "criteria": ["the wire is fixed", "the core works"]},
            {"key": "host", "title": "Host", "kind": "change", "delivery": "pr",
             "depends_on": ["core:c1"], "criteria": ["the host reads the wire"]},
        ]}}),
    )
    .unwrap();
    command(runtime, "sender", json!({"op": "start"})).unwrap();
    with_worker_and_reviewer(runtime);
    command(
        runtime,
        "sender",
        json!({"op": "node", "node": "core", "patch": {"agent_id": "agent-2", "branch": "m82/core", "pr": 11}}),
    )
    .unwrap();
}

fn line_wakes(runtime: &Runtime, event: WakeEvent) -> Vec<crate::missions::PendingWake> {
    runtime
        .missions
        .book
        .get("mission-1")
        .unwrap()
        .wakes
        .iter()
        .filter(|wake| wake.event == event)
        .cloned()
        .collect()
}

/// mission-82 c1: a node that waits on a finish line of another starts once
/// that line passes, before the other merges; Hide tells the Conductor once,
/// naming the branch to stack on; the started node takes the lower pull
/// request as its base, waits on that merge before its own, and stands on
/// its own once the lower one merged.
#[test]
fn a_node_waiting_on_a_line_starts_when_it_passes_stacked_on_that_branch_and_merges_after_it() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    stacked_on_a_line(&mut runtime);
    let now = crate::runtime::unix_milliseconds();
    runtime.drive_mission_health(now);
    assert_eq!(
        node_view(&runtime, "host").waiting_on,
        Some(WaitingOn::Nodes {
            keys: vec!["core:c1".into()]
        })
    );
    assert!(line_wakes(&runtime, WakeEvent::LineMet).is_empty());

    command(
        &mut runtime,
        "recipient",
        record_of("core", "c1", json!({})),
    )
    .unwrap();
    runtime.drive_mission_health(now + 1);
    let host = node_view(&runtime, "host");
    assert_eq!(host.waiting_on, Some(WaitingOn::Start));
    let stack = host.stack.expect("host stacks on core");
    assert_eq!(
        (stack.on.as_str(), stack.branch.as_deref(), stack.pr),
        ("core", Some("m82/core"), Some(11))
    );
    let told = line_wakes(&runtime, WakeEvent::LineMet);
    assert_eq!(told.len(), 1, "one letter for one pass");
    assert_eq!(
        (
            told[0].node.as_str(),
            told[0].line.as_ref().map(ToString::to_string)
        ),
        ("host", Some("core:c1".to_owned()))
    );
    let mission = runtime.missions.book.get("mission-1").unwrap();
    let body = crate::runtime::missions::wake_body(mission, &told[0]);
    assert!(
        body.contains("line core:c1 is met") && body.contains("gh pr create --base m82/core"),
        "{body}"
    );
    // The same facts judged again tell nothing more.
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "core", "patch": {"line": "wire fixed"}}),
    )
    .unwrap();
    runtime.drive_mission_health(now + 2);
    assert_eq!(line_wakes(&runtime, WakeEvent::LineMet).len(), 1);

    // Started on its pull request 12, it is based on core's 11.
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "host", "patch": {"agent_id": "agent-3", "pr": 12}}),
    )
    .unwrap();
    runtime.drive_mission_health(now + 3);
    assert_eq!(node_view(&runtime, "host").base_pr, Some(11));
    assert_eq!(
        runtime.mission_view_of("mission-1").unwrap().stack_waiting,
        1
    );

    // Its own lines met, it waits on core's merge before its own.
    command(&mut runtime, "reviewer", record_of("host", "c1", json!({}))).unwrap();
    let open = github(
        vec![
            pull(11, HEAD, PullRequestBadge::Open, None),
            pull(12, HEAD, PullRequestBadge::Open, None),
        ],
        false,
    );
    runtime.github = open.clone();
    runtime.note_mission_pulls(crate::node::TEST_NODE, &open);
    assert_eq!(
        node_view(&runtime, "host").waiting_on,
        Some(WaitingOn::Below {
            node: "core".into()
        })
    );

    // Once core's pull request merged, the stack is gone and host's merge is next.
    let merged = github(
        vec![
            pull(11, HEAD, PullRequestBadge::Merged, None),
            pull(12, HEAD, PullRequestBadge::Open, None),
        ],
        false,
    );
    runtime.github = merged.clone();
    runtime.note_mission_pulls(crate::node::TEST_NODE, &merged);
    let host = node_view(&runtime, "host");
    assert_eq!(host.stack, None);
    assert_eq!(host.waiting_on, Some(WaitingOn::Merge));
}

/// A check line passed on one commit is met only while the work folder is
/// on it, as the map shows it: once core's folder moves on, the node that
/// started on `core:check` is told the line opened again, and a node that
/// had not started waits on it again.
#[test]
fn a_check_line_passed_on_a_commit_the_folder_left_opens_again_for_the_nodes_waiting_on_it() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Contract first"}),
    )
    .unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "plan", "plan": {"check": "cargo test", "nodes": [
            {"key": "core", "title": "Core", "kind": "change", "delivery": "pr",
             "criteria": ["the wire is fixed"]},
            {"key": "host", "title": "Host", "kind": "change", "delivery": "pr",
             "depends_on": ["core:check"], "criteria": ["the host reads the wire"]},
            {"key": "desk", "title": "Desk", "kind": "change", "delivery": "pr",
             "depends_on": ["core:check"], "criteria": ["the desk reads the wire"]},
        ]}}),
    )
    .unwrap();
    command(&mut runtime, "sender", json!({"op": "start"})).unwrap();
    with_worker_and_reviewer(&mut runtime);
    checkout_at(&mut runtime, HEAD);
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "core", "patch": {"agent_id": "agent-2", "branch": "m82/core", "pr": 11}}),
    )
    .unwrap();
    command(
        &mut runtime,
        "recipient",
        record_of("core", "check", json!({"commit": &HEAD[..7]})),
    )
    .unwrap();
    let now = crate::runtime::unix_milliseconds();
    runtime.drive_mission_health(now);
    assert_eq!(
        node_view(&runtime, "desk").waiting_on,
        Some(WaitingOn::Start)
    );
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "host", "patch": {"agent_id": "agent-3"}}),
    )
    .unwrap();
    runtime.drive_mission_health(now + 1);
    assert!(line_wakes(&runtime, WakeEvent::LineReopened).is_empty());

    checkout_at(&mut runtime, &"f".repeat(40));
    runtime.drive_mission_health(now + 2);
    runtime.drive_mission_health(now + 3);
    let told = line_wakes(&runtime, WakeEvent::LineReopened);
    assert_eq!(told.len(), 1, "one letter for one opening");
    let mission = runtime.missions.book.get("mission-1").unwrap();
    let body = crate::runtime::missions::wake_body(mission, &told[0]);
    assert!(
        body.contains("Line core:check opened again") && body.contains("(host)"),
        "{body}"
    );
    assert_eq!(node_view(&runtime, "host").status, NodeStatus::Working);
    assert_eq!(
        node_view(&runtime, "desk").waiting_on,
        Some(WaitingOn::Nodes {
            keys: vec!["core:check".into()]
        })
    );
}

/// Two lines of one node that open again in one evaluation are two letters,
/// and a held node whose line passes is not told it can start: its hold
/// keeps any worker off it.
#[test]
fn each_line_that_opens_again_updates_its_nodes_cell_and_a_held_node_is_not_told_to_start() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Contract first"}),
    )
    .unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "plan", "plan": {"nodes": [
            {"key": "core", "title": "Core", "kind": "change", "delivery": "pr",
             "criteria": ["the wire is fixed", "the schema is fixed"]},
            {"key": "host", "title": "Host", "kind": "change", "delivery": "pr",
             "depends_on": ["core:c1", "core:c2"], "criteria": ["the host reads the wire"]},
        ]}}),
    )
    .unwrap();
    command(&mut runtime, "sender", json!({"op": "start"})).unwrap();
    with_worker_and_reviewer(&mut runtime);
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "core", "patch": {"agent_id": "agent-2", "branch": "m82/core"}}),
    )
    .unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "host", "patch": {"hold": {"why": "tonight", "for_minutes": 30}}}),
    )
    .unwrap();
    for line in ["c1", "c2"] {
        command(
            &mut runtime,
            "recipient",
            record_of("core", line, json!({})),
        )
        .unwrap();
    }
    let now = crate::runtime::unix_milliseconds();
    runtime.drive_mission_health(now);
    assert!(line_wakes(&runtime, WakeEvent::LineMet).is_empty(), "held");

    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "host", "patch": {"hold": null, "agent_id": "agent-3"}}),
    )
    .unwrap();
    runtime.drive_mission_health(now + 1);
    for line in ["c1", "c2"] {
        command(
            &mut runtime,
            "recipient",
            record_of("core", line, json!({"pass": false, "evidence": "moved"})),
        )
        .unwrap();
    }
    runtime.drive_mission_health(now + 2);
    let told: Vec<String> = line_wakes(&runtime, WakeEvent::LineReopened)
        .iter()
        .filter_map(|wake| wake.line.as_ref().map(ToString::to_string))
        .collect();
    // Both openings are facts about node core: its one cell tells the
    // newest (PRD letters-missions-simplify D-24).
    assert_eq!(told, ["core:c2"]);
}

/// mission-82 c2: a line that opens again after the nodes waiting on it
/// started is told to the Conductor once per opening, naming them, and they
/// keep working; a node not started yet only waits on the line again.
#[test]
fn a_line_that_opens_again_after_its_dependents_started_is_told_once_and_stops_nothing() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    stacked_on_a_line(&mut runtime);
    let now = crate::runtime::unix_milliseconds();
    // Before host starts, a line that passes and fails again is only waited on.
    command(
        &mut runtime,
        "recipient",
        record_of("core", "c1", json!({})),
    )
    .unwrap();
    runtime.drive_mission_health(now);
    command(
        &mut runtime,
        "recipient",
        record_of(
            "core",
            "c1",
            json!({"pass": false, "evidence": "the wire moved"}),
        ),
    )
    .unwrap();
    runtime.drive_mission_health(now + 1);
    assert!(line_wakes(&runtime, WakeEvent::LineReopened).is_empty());
    assert_eq!(
        node_view(&runtime, "host").waiting_on,
        Some(WaitingOn::Nodes {
            keys: vec!["core:c1".into()]
        })
    );

    command(
        &mut runtime,
        "recipient",
        record_of("core", "c1", json!({})),
    )
    .unwrap();
    runtime.drive_mission_health(now + 2);
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "host", "patch": {"agent_id": "agent-3"}}),
    )
    .unwrap();
    runtime.drive_mission_health(now + 3);
    command(
        &mut runtime,
        "recipient",
        record_of(
            "core",
            "c1",
            json!({"pass": false, "evidence": "the wire moved"}),
        ),
    )
    .unwrap();
    runtime.drive_mission_health(now + 4);
    runtime.drive_mission_health(now + 5);
    let told = line_wakes(&runtime, WakeEvent::LineReopened);
    assert_eq!(told.len(), 1, "one letter for one opening");
    assert_eq!(
        (
            told[0].node.as_str(),
            told[0].line.as_ref().map(ToString::to_string)
        ),
        ("core", Some("core:c1".to_owned()))
    );
    let mission = runtime.missions.book.get("mission-1").unwrap();
    let body = crate::runtime::missions::wake_body(mission, &told[0]);
    assert!(
        body.contains("Line core:c1 opened again") && body.contains("(host)"),
        "{body}"
    );
    assert_eq!(node_view(&runtime, "host").status, NodeStatus::Working);

    // Passing and opening once more is a second opening, which updates the
    // node's one cell.
    let first_seq = told[0].seq;
    command(
        &mut runtime,
        "recipient",
        record_of("core", "c1", json!({})),
    )
    .unwrap();
    runtime.drive_mission_health(now + 6);
    command(
        &mut runtime,
        "recipient",
        record_of(
            "core",
            "c1",
            json!({"pass": false, "evidence": "moved again"}),
        ),
    )
    .unwrap();
    runtime.drive_mission_health(now + 7);
    let again = line_wakes(&runtime, WakeEvent::LineReopened);
    assert_eq!(again.len(), 1, "one cell per node");
    assert!(again[0].seq > first_seq, "the second opening is a new fact");
    assert_eq!(node_view(&runtime, "host").status, NodeStatus::Working);
}

/// The letters Hide itself wrote to anyone: none, now that its notices are
/// status cells (PRD letters-missions-simplify B8).
fn hide_letters(runtime: &Runtime) -> usize {
    runtime.delivery_state().map_or(0, |ledger| {
        ledger
            .letters
            .iter()
            .filter(|letter| letter.sender.hide_owned())
            .count()
    })
}

/// A pull request's news is the Conductor's one cell about the node, never
/// a letter, and a new fact about the node updates that cell (B8, B9, B10):
/// a failure stands, a failure on the next commit replaces it, and a pass
/// resolves it with no news of its own (B11): the node's readiness is the
/// news.
#[test]
fn a_nodes_ci_is_one_cell_that_a_new_fact_updates_and_a_pass_resolves() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    fixing_seven(&mut runtime);
    let node = crate::node::TEST_NODE;
    let wakes = |runtime: &Runtime| {
        runtime
            .missions
            .book
            .get("mission-1")
            .unwrap()
            .wakes
            .clone()
    };
    runtime.note_mission_pulls(node, &checked(7, "a1", PullRequestChecks::Pending, &[]));
    runtime.note_mission_pulls(
        node,
        &checked(7, "a1", PullRequestChecks::Failed, &["verify"]),
    );
    let first = runtime.take_conductor_cells("mission-1");
    assert_eq!(first.len(), 1, "{first:?}");
    assert_eq!(first[0].subject, "node:mission-1:fix");
    assert!(!first[0].news, "a failed CI stands until it passes");
    assert!(
        first[0].line.contains("CI failed on commit a1"),
        "{first:?}"
    );

    runtime.note_mission_pulls(
        node,
        &checked(7, "b2", PullRequestChecks::Failed, &["verify"]),
    );
    assert_eq!(wakes(&runtime).len(), 1, "one cell per node");
    let second = runtime.take_conductor_cells("mission-1");
    assert_eq!(second.len(), 1, "the update is the one change: {second:?}");
    assert!(second[0].line.contains("commit b2"), "{second:?}");
    assert!(second[0].revision > first[0].revision);

    runtime.note_mission_pulls(node, &checked(7, "b2", PullRequestChecks::Passing, &[]));
    let passed = runtime.take_conductor_cells("mission-1");
    assert!(passed.is_empty(), "a pass is no news: {passed:?}");
    assert!(wakes(&runtime).is_empty(), "the failure went with the pass");
    assert!(runtime.take_conductor_cells("mission-1").is_empty());
    assert_eq!(hide_letters(&runtime), 0, "Hide wrote no letter");
}

/// What only the node's work answers (its CI, a review) is no longer the
/// Conductor's once it starts the node again or names another worker (B10).
#[test]
fn a_node_the_conductor_starts_again_drops_the_cells_its_work_answered() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    fixing_seven(&mut runtime);
    without_gate(&mut runtime);
    with_worker_and_reviewer(&mut runtime);
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "fix", "patch": {"agent_id": "agent-2"}}),
    )
    .unwrap();
    let node = crate::node::TEST_NODE;
    runtime.note_mission_pulls(node, &checked(7, "a1", PullRequestChecks::Pending, &[]));
    runtime.note_mission_pulls(
        node,
        &checked(7, "a1", PullRequestChecks::Failed, &["verify"]),
    );
    let standing = |runtime: &Runtime| {
        runtime
            .missions
            .book
            .get("mission-1")
            .unwrap()
            .wakes
            .iter()
            .filter(|wake| wake.to.is_none())
            .count()
    };
    assert_eq!(standing(&runtime), 1);
    // A change that starts nothing keeps the cell: nothing answered it yet.
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "fix", "patch": {"branch": "m83/fix"}}),
    )
    .unwrap();
    assert_eq!(standing(&runtime), 1);
    // Another worker takes the node.
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "fix", "patch": {"agent_id": "agent-3"}}),
    )
    .unwrap();
    assert_eq!(standing(&runtime), 0, "the Conductor's move answered it");
    assert!(runtime.take_conductor_cells("mission-1").is_empty());
}

/// The Conductor reads only what changed since it last looked: a standing
/// cell it read is not given again until it changes, and news is gone once
/// read (B11, B12).
#[test]
fn the_conductor_is_given_only_the_cells_that_changed_since_it_looked() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    fixing_seven(&mut runtime);
    let node = crate::node::TEST_NODE;
    runtime.note_mission_pulls(node, &checked(7, "a1", PullRequestChecks::Pending, &[]));
    runtime.note_mission_pulls(
        node,
        &checked(7, "a1", PullRequestChecks::Failed, &["verify"]),
    );
    assert_eq!(runtime.take_conductor_cells("mission-1").len(), 1);
    assert!(
        runtime.take_conductor_cells("mission-1").is_empty(),
        "unchanged"
    );
    // Read again from the book after a restart, it is still the one seen.
    let stored: crate::missions::MissionBook =
        serde_json::from_value(serde_json::to_value(&runtime.missions.book).unwrap()).unwrap();
    runtime.missions.book = stored;
    assert!(
        runtime.take_conductor_cells("mission-1").is_empty(),
        "after a restart"
    );
    let mut asked = pull(
        7,
        "a1",
        PullRequestBadge::Open,
        Some(ReviewDecision::ChangesRequested),
    );
    asked.checks = PullRequestChecks::Failed;
    runtime.note_mission_pulls(node, &github(vec![asked], false));
    let changed = runtime.take_conductor_cells("mission-1");
    assert_eq!(changed.len(), 1, "{changed:?}");
    assert!(
        changed[0].line.contains("review asking for changes"),
        "{changed:?}"
    );
}

/// with-hide/hide-private 11-20 (`intent_conflict` 268 times): a wake
/// whose text is built again from the live mission was refused under its
/// fixed intent and sent again at every flush. One cause is now one cell,
/// however often it is evaluated and however the mission's words move, and
/// nothing is sent (B30).
#[test]
fn one_cause_is_one_cell_and_no_send_however_often_it_is_evaluated() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    fixing_seven(&mut runtime);
    let node = crate::node::TEST_NODE;
    runtime.note_mission_pulls(node, &checked(7, "a1", PullRequestChecks::Pending, &[]));
    let failed = checked(7, "a1", PullRequestChecks::Failed, &["verify"]);
    for round in 0..20 {
        runtime
            .missions
            .book
            .get_mut("mission-1")
            .unwrap()
            .blueprint
            .title = format!("Fix the bug {round}");
        runtime.note_mission_pulls(node, &failed);
    }
    let mission = runtime.missions.book.get("mission-1").unwrap();
    assert_eq!(mission.wakes.len(), 1, "{:?}", mission.wakes);
    let cells = runtime.take_conductor_cells("mission-1");
    assert_eq!(cells.len(), 1, "{cells:?}");
    assert!(
        cells[0].line.contains("Fix the bug 19"),
        "read from the mission as it is now"
    );
    assert!(runtime.take_conductor_cells("mission-1").is_empty());
    assert_eq!(hide_letters(&runtime), 0, "nothing was sent");
}

/// Hide warns that `node`'s worker stopped at `since`, as the warning rule
/// does: the warning stands on the node and its cell goes to the Conductor,
/// `cell_since` set as a wake recorded then would be, or none to take the
/// node's standing cell's start as an update does.
fn warn_stopped(runtime: &mut Runtime, node: &str, since: u64, cell_since: Option<u64>) {
    use crate::missions::{NodeWarning, PendingWake, WarningKind};
    let mission = runtime.missions.book.get_mut("mission-1").unwrap();
    mission
        .nodes
        .iter_mut()
        .find(|known| known.key == node)
        .unwrap()
        .warnings
        .push(NodeWarning {
            kind: WarningKind::Stopped,
            from_unix_ms: since,
            since_unix_ms: since,
            told_unix_ms: Some(since),
            cause: None,
        });
    mission.wake_seq += 1;
    let wake = PendingWake {
        seq: mission.wake_seq,
        node: node.into(),
        pr: None,
        repo: None,
        event: WakeEvent::Warning,
        head: None,
        to: None,
        reason: None,
        why: None,
        action: None,
        warning: Some(WarningKind::Stopped),
        ci: None,
        line: None,
        key: None,
        since_unix_ms: cell_since,
        notified: false,
        opened_seq: None,
        round: None,
        owed: Vec::new(),
        handed_back: None,
    };
    crate::runtime::missions::push_wake(mission, wake).unwrap();
    runtime.save_missions();
}

/// B15 (D-23, D-25): the safety net counts what only the Conductor moves.
/// Two nodes held 20 minutes are one card for the mission, its rows each
/// node's typed fact (which the screen words in the operator's language),
/// oldest first, and a settled one leaves the card. A failed CI is its
/// worker's to answer and no row however long it stands; the worker stopping
/// on it is, counted from the stop, not from the failure.
#[test]
fn the_safety_net_is_one_card_whose_rows_are_what_only_the_conductor_moves() {
    use crate::mission_health::{CellReason, HeldReason};
    use crate::missions::{AttentionReason, WarningKind};
    const MINUTE: u64 = 60_000;
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    runtime.snapshot.navigator.agents = vec![conductor_row()];
    running(&mut runtime);
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "fix", "patch": {"pr": 7}}),
    )
    .unwrap();
    let now = crate::runtime::unix_milliseconds();
    let then = now - 40 * MINUTE;
    // The Conductor has been there since before the cells.
    runtime.drive_mission_health(then);
    let mission = runtime.missions.book.get_mut("mission-1").unwrap();
    assert!(
        !crate::runtime::mission_health::raise(
            mission,
            "cause",
            AttentionReason::PrClosed,
            None,
            then
        )
        .is_empty()
    );
    runtime.save_missions();
    let node = crate::node::TEST_NODE;
    runtime.note_mission_pulls(node, &checked(7, "a1", PullRequestChecks::Pending, &[]));
    runtime.note_mission_pulls(
        node,
        &checked(7, "a1", PullRequestChecks::Failed, &["verify"]),
    );
    // The failure stood since then.
    {
        let mission = runtime.missions.book.get_mut("mission-1").unwrap();
        let wake = mission
            .wakes
            .iter_mut()
            .find(|wake| wake.node == "fix" && wake.standing())
            .unwrap();
        wake.since_unix_ms = Some(then + MINUTE);
    }
    let rows = |runtime: &Runtime| {
        runtime
            .mission_view_of("mission-1")
            .unwrap()
            .safety_net
            .map(|net| {
                net.nodes
                    .into_iter()
                    .map(|node| (node.key, node.reason, node.since_unix_ms))
                    .collect::<Vec<_>>()
            })
    };
    let cause = (
        "cause".to_owned(),
        HeldReason::Raise(AttentionReason::PrClosed),
        then,
    );
    assert_eq!(
        rows(&runtime),
        Some(vec![cause.clone()]),
        "the failed CI is its worker's, not a row"
    );
    // The Conductor is still told of both cells.
    assert_eq!(runtime.take_conductor_cells("mission-1").len(), 2);
    // The worker stops on the failure: the stop is the Conductor's to move,
    // counted from the warning while the cell keeps when it began.
    let stopped = then + 5 * MINUTE;
    warn_stopped(&mut runtime, "fix", stopped, None);
    assert_eq!(
        rows(&runtime),
        Some(vec![
            cause.clone(),
            (
                "fix".to_owned(),
                HeldReason::Cell(CellReason::WarningStopped),
                stopped
            ),
        ]),
        "one card, its rows the unresolved cells, oldest first"
    );
    // The worker at work again takes the warning off: its row goes, the
    // raise's stays.
    runtime
        .missions
        .book
        .get_mut("mission-1")
        .unwrap()
        .nodes
        .iter_mut()
        .find(|node| node.key == "fix")
        .unwrap()
        .warnings
        .retain(|warning| warning.kind != WarningKind::Stopped);
    runtime.save_missions();
    assert_eq!(rows(&runtime), Some(vec![cause]));
    let mission = runtime.missions.book.get_mut("mission-1").unwrap();
    mission
        .nodes
        .iter_mut()
        .find(|node| node.key == "cause")
        .unwrap()
        .attention = None;
    crate::runtime::mission_health::prune_attention_wakes(mission);
    runtime.save_missions();
    assert_eq!(rows(&runtime), None, "nothing stands, no card");
}

/// B15: a failed CI, however long it stands, holds no card while its worker
/// answers it; once its worker is warned stopped, the card comes 20 minutes
/// after the warning, as a raise's does.
#[test]
fn a_stopped_worker_holds_the_safety_net_only_after_twenty_minutes() {
    const MINUTE: u64 = 60_000;
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    runtime.snapshot.navigator.agents = vec![conductor_row()];
    running(&mut runtime);
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "fix", "patch": {"pr": 7}}),
    )
    .unwrap();
    let now = crate::runtime::unix_milliseconds();
    runtime.drive_mission_health(now - 120 * MINUTE);
    let node = crate::node::TEST_NODE;
    runtime.note_mission_pulls(node, &checked(7, "a1", PullRequestChecks::Pending, &[]));
    runtime.note_mission_pulls(
        node,
        &checked(7, "a1", PullRequestChecks::Failed, &["verify"]),
    );
    let net = |runtime: &Runtime| runtime.mission_view_of("mission-1").unwrap().safety_net;
    for wake in &mut runtime.missions.book.get_mut("mission-1").unwrap().wakes {
        if wake.standing() {
            wake.since_unix_ms = Some(now - 90 * MINUTE);
        }
    }
    assert_eq!(net(&runtime), None, "a failed CI alone is no card");
    warn_stopped(&mut runtime, "fix", now - 19 * MINUTE, None);
    assert_eq!(net(&runtime), None, "19 minutes after the stop");
    let mission = runtime.missions.book.get_mut("mission-1").unwrap();
    let fix = mission
        .nodes
        .iter_mut()
        .find(|node| node.key == "fix")
        .unwrap();
    for warning in &mut fix.warnings {
        warning.since_unix_ms = now - 21 * MINUTE;
    }
    assert_eq!(
        net(&runtime).map(|net| (net.since_unix_ms, net.nodes.len())),
        Some((now - 21 * MINUTE, 1)),
        "21 minutes after the stop, counted from it"
    );
}

/// B2 (mission-124, 2026-12-03): a worker stopped, Hide queued its notice
/// for the Conductor, and the ring that types it waited behind text in the
/// Conductor's input. The mission's row counts that notice beside the
/// letters, the safety net says the Conductor has not heard rather than not
/// settled, and `hide mission show` says "told" only once the Conductor took
/// the node's cell: queued is not told, and held says why. A notice held for
/// something that ends on its own (work) asks nothing of the operator.
#[test]
fn a_conductors_held_notice_is_counted_and_never_read_as_told() {
    use crate::delivery::doorbell::Hold;
    use crate::delivery::held::{HeldFor, HeldLetters, NoticeHold};
    const MINUTE: u64 = 60_000;
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    runtime.snapshot.navigator.agents = vec![conductor_row()];
    running(&mut runtime);
    let now = crate::runtime::unix_milliseconds();
    runtime.drive_mission_health(now - 120 * MINUTE);
    warn_stopped(
        &mut runtime,
        "fix",
        now - 25 * MINUTE,
        Some(now - 25 * MINUTE),
    );
    let notice = |runtime: &mut Runtime| {
        let (shown, _) = command(runtime, "sender", json!({"op": "show", "node": "fix"})).unwrap();
        shown["node"]["conductor_notice"].clone()
    };
    let view = |runtime: &Runtime| {
        let view = runtime.mission_view_of("mission-1").unwrap();
        (
            view.conductor_letters,
            view.safety_net.expect("held 25 minutes").notice_held,
        )
    };
    assert_eq!(notice(&mut runtime), json!({"state": "untold"}), "queued");
    assert_eq!(view(&runtime), (None, None));

    // The doorbell holds the ring on a draft, as its pass publishes it.
    let ring = runtime
        .status_rings_due()
        .into_iter()
        .find(|ring| {
            ring.subjects
                .iter()
                .any(|subject| subject == "node:mission-1:fix")
        })
        .expect("the Conductor is due a ring about the node");
    let since = now - 22 * MINUTE;
    let hold = |hold| NoticeHold {
        actor: ring.actor.clone(),
        hold,
        since_unix_ms: since,
        subjects: ring
            .subjects
            .iter()
            .cloned()
            .zip(ring.episodes.iter().copied())
            .collect(),
    };
    runtime
        .delivery_holds
        .notices
        .insert(ring.recipient.clone(), hold(Hold::Draft));
    assert_eq!(
        notice(&mut runtime),
        json!({"state": "held", "reason": "draft", "since_unix_ms": since})
    );
    assert_eq!(
        view(&runtime),
        (
            Some(HeldLetters {
                count: 0,
                notices: 1,
                reason: HeldFor::Draft,
                since_unix_ms: since,
            }),
            Some(HeldFor::Draft)
        )
    );

    runtime
        .delivery_holds
        .notices
        .insert(ring.recipient.clone(), hold(Hold::Working));
    assert_eq!(notice(&mut runtime), json!({"state": "untold"}));
    assert_eq!(view(&runtime), (None, None), "work ends on its own");

    // The Conductor takes the cell at a turn: the held notice leaves the
    // published holds at once, so the CLI, the card and the count agree
    // right after the take, before the doorbell's next pass.
    runtime
        .delivery_holds
        .notices
        .insert(ring.recipient.clone(), hold(Hold::Draft));
    assert!(!runtime.take_conductor_cells("mission-1").is_empty());
    assert_eq!(notice(&mut runtime), json!({"state": "told"}));
    assert_eq!(view(&runtime), (None, None), "the card and the count too");
    assert!(runtime.delivery_holds.notices.is_empty());
    // A doorbell pass that read its rings before the take publishes after
    // it: the taken notice does not come back.
    let stale = crate::delivery::held::Holds {
        letters: Default::default(),
        notices: [(ring.recipient.clone(), hold(Hold::Draft))].into(),
    };
    runtime.publish_delivery_holds(stale.clone().into(), now);
    assert!(runtime.delivery_holds.notices.is_empty());
    assert_eq!(notice(&mut runtime), json!({"state": "told"}));
    assert_eq!(view(&runtime), (None, None));

    // The warning comes back (a new episode of the node's cell): the hold
    // cached for the episode the Conductor took holds nothing of it, and a
    // ring held for the new episode does.
    {
        let mission = runtime.missions.book.get_mut("mission-1").unwrap();
        mission.wakes.retain(|wake| wake.node != "fix");
        mission
            .nodes
            .iter_mut()
            .find(|node| node.key == "fix")
            .unwrap()
            .warnings
            .clear();
    }
    warn_stopped(
        &mut runtime,
        "fix",
        now - 24 * MINUTE,
        Some(now - 24 * MINUTE),
    );
    runtime.delivery_holds = stale;
    assert_eq!(
        notice(&mut runtime),
        json!({"state": "untold"}),
        "a recurrence"
    );
    assert_eq!(view(&runtime).1, None);
    let again = runtime
        .status_rings_due()
        .into_iter()
        .find(|due| due.recipient == ring.recipient)
        .expect("the recurrence is due a ring");
    assert_ne!(again.episodes, ring.episodes);
    runtime.delivery_holds.notices.insert(
        ring.recipient.clone(),
        NoticeHold {
            subjects: again
                .subjects
                .iter()
                .cloned()
                .zip(again.episodes.iter().copied())
                .collect(),
            ..hold(Hold::Blocked)
        },
    );
    assert_eq!(
        notice(&mut runtime),
        json!({"state": "held", "reason": "approval", "since_unix_ms": since})
    );
    assert_eq!(view(&runtime).1, Some(HeldFor::Approval));

    // A cancelled mission tells no one: its cells go, and a warning left on
    // the node was never received, so it never reads as told.
    runtime
        .missions
        .book
        .get_mut("mission-1")
        .unwrap()
        .wakes
        .clear();
    runtime.delivery_holds = Default::default();
    assert_eq!(notice(&mut runtime), json!({"state": "untold"}));
}

/// A notice the Conductor takes leaves the held counts at the take, read
/// from the cells it was given: a one-shot news cell, whose receipt memory
/// goes with it, as much as a standing one. Its untaken sibling stays held,
/// and a doorbell pass that read its rings before the take and publishes
/// after it never brings the taken cell back (the pane's mark, its Deliver
/// now and the mission's 내 차례 row alike).
#[test]
fn a_taken_news_notice_leaves_the_held_counts_at_the_take_and_a_stale_pass_never_restores_it() {
    use crate::delivery::doorbell::Hold;
    use crate::delivery::held::{HeldFor, Holds, NoticeHold, Waiting};
    const MINUTE: u64 = 60_000;
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    runtime.snapshot.navigator.agents = vec![conductor_row()];
    running(&mut runtime);
    let now = crate::runtime::unix_milliseconds();
    warn_stopped(&mut runtime, "fix", now - MINUTE, Some(now - MINUTE));
    let actor = runtime
        .status_rings_due()
        .into_iter()
        .next()
        .expect("the Conductor is due a ring")
        .actor;
    // The Conductor's pane, shown and long at rest, its composer unreadable.
    runtime.delivery_observations.insert(
        actor.pane_id.clone(),
        crate::runtime::agent_sleep::letters::asleep_observation(actor.clone()),
    );
    let news = "a one-shot word for the Conductor";
    let post_news = |runtime: &mut Runtime, revision: u64| {
        runtime
            .post_status(&actor, "heal:news".into(), news.into(), true, revision)
            .unwrap();
    };
    // What the doorbell holds for the Conductor's ring of every cell due.
    let pass = |runtime: &mut Runtime| {
        let ring = runtime
            .status_rings_due()
            .into_iter()
            .next()
            .expect("a ring is due");
        Holds {
            letters: Default::default(),
            notices: [(
                ring.recipient.clone(),
                NoticeHold {
                    actor: ring.actor.clone(),
                    hold: Hold::ComposerUnreadable,
                    since_unix_ms: now - 3 * MINUTE,
                    subjects: ring
                        .subjects
                        .iter()
                        .cloned()
                        .zip(ring.episodes.iter().copied())
                        .collect(),
                },
            )]
            .into(),
        }
    };
    let held_subjects = |runtime: &Runtime| -> Vec<String> {
        runtime
            .delivery_holds
            .notices
            .values()
            .flat_map(|notice| notice.subjects.iter().map(|(subject, _)| subject.clone()))
            .collect()
    };
    let mark = |runtime: &Runtime| runtime.letters_waiting.get(&actor.pane_id).copied();
    let row = |runtime: &mut Runtime| {
        runtime.refresh_missions_at(now);
        runtime.snapshot.missions.items[0]
            .conductor_letters
            .as_ref()
            .map(|held| (held.count, held.notices))
    };
    let shown = Waiting {
        letters: 0,
        notices: 1,
        reason: HeldFor::Unreadable,
    };

    // Two cells in one ring: the node's standing warning and a news cell.
    post_news(&mut runtime, 1_000_000);
    let stale = pass(&mut runtime);
    runtime.publish_delivery_holds(stale.clone().into(), now);
    let node = "node:mission-1:fix";
    assert_eq!(held_subjects(&runtime), ["heal:news", node]);
    assert_eq!(mark(&runtime), Some(shown), "one bundle, one notice");
    assert_eq!(row(&mut runtime), Some((0, 1)));

    // The Conductor's prompt has room for the news only.
    let room = crate::runtime::status_cells::HEADING.len() + news.len() + 4;
    let recipient = stale.notices.keys().next().unwrap().clone();
    let take = |runtime: &mut Runtime, room: Option<usize>| {
        let ledger = runtime.delivery_ledger.clone().ok();
        runtime.take_status_of(&recipient, ledger.as_deref(), room)
    };
    let given = take(&mut runtime, Some(room));
    assert_eq!(
        given
            .iter()
            .map(|cell| cell.subject.as_str())
            .collect::<Vec<_>>(),
        ["heal:news"]
    );
    assert_eq!(held_subjects(&runtime), [node], "the sibling stays");
    assert_eq!(mark(&runtime), Some(shown));
    assert_eq!(row(&mut runtime), Some((0, 1)));
    // The pass that read both cells before the take publishes after it.
    runtime.publish_delivery_holds(stale.into(), now);
    assert_eq!(held_subjects(&runtime), [node], "never restored");

    // A ring of the news alone: the take clears both counts and the mark.
    take(&mut runtime, None);
    post_news(&mut runtime, 2_000_000);
    let stale = pass(&mut runtime);
    assert_eq!(stale.notices[&recipient].subjects.len(), 1);
    runtime.publish_delivery_holds(stale.clone().into(), now);
    assert_eq!(mark(&runtime), Some(shown));
    assert_eq!(row(&mut runtime), Some((0, 1)));
    let given = take(&mut runtime, None);
    assert_eq!(given.len(), 1);
    assert!(held_subjects(&runtime).is_empty());
    assert_eq!(mark(&runtime), None, "no Deliver now is left");
    assert_eq!(row(&mut runtime), None);
    runtime.publish_delivery_holds(stale.into(), now);
    assert!(
        held_subjects(&runtime).is_empty(),
        "a stale pass leaves them clear"
    );
    assert_eq!(mark(&runtime), None);
    assert_eq!(row(&mut runtime), None);
}
/// B2 review, finding 3: an idle Mission screen hears of a Conductor's held
/// notice when the doorbell publishes it, once more when it comes of age two
/// minutes after it first waited, through the runtime's own tick and only
/// once per due time, and when it goes; an unchanged pass announces nothing.
/// The screen pulls from a revision it already holds, so the row arrives as
/// an incremental change of the missions section, not in a first snapshot.
#[test]
fn an_idle_mission_screen_hears_of_a_held_notice_at_its_mark_and_when_it_goes() {
    use crate::delivery::doorbell::{Hold, WAITING_MARK_REST_MS};
    use crate::delivery::held::{Holds, NoticeHold};
    use std::sync::atomic::{AtomicUsize, Ordering};
    const MINUTE: u64 = 60_000;
    let fixture = conducting();
    let announced = Arc::new(AtomicUsize::new(0));
    let mut runtime = fixture.runtime.lock().unwrap();
    runtime.worker_context = Some(crate::runtime::RuntimeWorkerContext {
        runtime: Arc::downgrade(&fixture.runtime),
        notifier: ChangeNotifier::announcing({
            let announced = Arc::clone(&announced);
            move || {
                announced.fetch_add(1, Ordering::SeqCst);
            }
        }),
    });
    runtime.snapshot.navigator.agents = vec![conductor_row()];
    running(&mut runtime);
    let now = crate::runtime::unix_milliseconds();
    warn_stopped(&mut runtime, "fix", now - MINUTE, Some(now - MINUTE));
    let ring = runtime
        .status_rings_due()
        .into_iter()
        .next()
        .expect("the Conductor is due a ring");
    let row = |runtime: &Runtime| {
        runtime.snapshot.missions.items[0]
            .conductor_letters
            .as_ref()
            .map(|held| (held.count, held.notices))
    };
    // What the waiting screen pulls on an announcement: the missions
    // section rides the delta only when it moved since the screen's `have`.
    let pulled = |runtime: &mut Runtime, have: u64| {
        let wire: serde_json::Value = serde_json::from_slice(
            &crate::runtime::serialize_snapshot_delta(&runtime.snapshot_delta_payload(have))
                .unwrap(),
        )
        .unwrap();
        assert!(
            wire["rest"]["missions"].is_object(),
            "the missions section is sent"
        );
        (
            wire["revision"].as_u64().unwrap(),
            wire["rest"]["missions"]["items"][0]["conductor_letters"].clone(),
        )
    };
    runtime.refresh_missions_at(now);
    assert_eq!(row(&runtime), None);
    // The screen is already subscribed: it holds this revision, with no row.
    let (have, shown) = pulled(&mut runtime, 0);
    assert_eq!(shown, serde_json::Value::Null, "no row before any hold");

    // The mark came due a minute ago, after the screen's last read.
    let since = now - WAITING_MARK_REST_MS - MINUTE;
    let due = since + WAITING_MARK_REST_MS;
    let held = Holds {
        letters: Default::default(),
        notices: [(
            ring.recipient.clone(),
            NoticeHold {
                actor: ring.actor.clone(),
                hold: Hold::Blocked,
                since_unix_ms: since,
                subjects: ring
                    .subjects
                    .iter()
                    .cloned()
                    .zip(ring.episodes.iter().copied())
                    .collect(),
            },
        )]
        .into(),
    };
    let before = announced.load(Ordering::SeqCst);
    runtime.publish_delivery_holds(held.into(), due - 2);
    assert_eq!(
        announced.load(Ordering::SeqCst),
        before + 1,
        "an approval marks no pane, and still announces"
    );
    runtime.refresh_missions_at(due - 2);
    assert_eq!(row(&runtime), None, "not two minutes old at that read");

    let before = announced.load(Ordering::SeqCst);
    runtime.publish_delivery_holds(Default::default(), due - 1);
    assert_eq!(
        announced.load(Ordering::SeqCst),
        before,
        "an unchanged pass announces nothing"
    );
    // The coordinator's own tick, as the session-sync thread runs it.
    assert!(!runtime.tick_async_operations(due - 1));
    assert!(runtime.tick_async_operations(due), "the due time announces");
    assert!(
        !runtime.tick_async_operations(due + 1),
        "once, until a snapshot read rebuilds the view"
    );
    // The screen pulls on that announcement from the revision it holds.
    assert!(have > 0, "the screen holds an established revision");
    let (have, shown) = pulled(&mut runtime, have);
    assert_eq!(
        (&shown["count"], &shown["notices"], &shown["reason"]),
        (&json!(0), &json!(1), &json!("approval")),
        "the row comes at its mark, as a change since the held revision: {shown}"
    );
    assert!(
        !runtime.tick_async_operations(due + 2),
        "nothing else is due"
    );

    let before = announced.load(Ordering::SeqCst);
    runtime.publish_delivery_holds(Holds::default().into(), due + 3);
    assert_eq!(announced.load(Ordering::SeqCst), before + 1, "its removal");
    assert_eq!(
        pulled(&mut runtime, have).1,
        serde_json::Value::Null,
        "the row goes in the next delta"
    );
}

/// What a registered Conductor saw outlives the core: the delivery store
/// keeps it (`Ledger::status_seen`), a core started again on the same store
/// reads it back and gives nothing that did not change, and the next fact
/// is given once (B11, B12).
#[test]
fn what_a_registered_conductor_saw_outlives_a_restart_of_the_core() {
    let root = tempfile::tempdir().unwrap();
    let (runtime, _, _, path) = fixture(root.path());
    const SESSION: &str = "conductor-native-session";
    let actor = {
        let mut guard = runtime.lock().unwrap();
        let digest = crate::engine::tokens::session_digest(SESSION).unwrap();
        let payload: SessionSnapshotPayload = serde_json::from_value(json!({"agents":[
            {"id":"sender","pane_id":"sender","agent":"codex","agent_status":"idle","state_change_seq":1,"lineage_session":digest},
        ]}))
        .unwrap();
        guard.observe_delivery_laid(crate::node::TEST_NODE, &payload, None, None);
        guard.delivery_observations["sender"].actor.clone()
    };
    let record = crate::coordination::AgentRecord {
        id: String::new(),
        name: Some("conductor".into()),
        machine: crate::node::TEST_NODE.into(),
        host_scope: "scope".into(),
        native_machine: "fixture-machine".into(),
        session: SESSION.into(),
        instance: "terminal-sender".into(),
        pane: actor.pane_id.clone(),
        parent: None,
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
    };
    let (_worker, client) =
        Worker::spawn(Arc::downgrade(&runtime), ChangeNotifier::noop(), path).unwrap();
    {
        let mut guard = runtime.lock().unwrap();
        guard.install_delivery_client(client.clone());
        guard
            .worktree_catalog
            .projects
            .push(crate::model::ProjectWorktreesSnapshot {
                root_path: PROJECT.into(),
                ..Default::default()
            });
    }
    let registered = client
        .submit(
            crate::delivery::worker::Effect::Agents {
                authority: authority(&actor),
                actor: actor.clone(),
                mutation: Box::new(crate::coordination::Mutation::Register {
                    record,
                    check: false,
                }),
            },
            std::time::Duration::from_secs(5),
        )
        .unwrap();
    let agent = registered["id"].as_str().unwrap().to_owned();
    super::wait_for("the store published its registration", || {
        runtime
            .lock()
            .unwrap()
            .delivery_state()
            .is_ok_and(|ledger| ledger.agents.iter().any(|record| record.id == agent))
    });
    let node = crate::node::TEST_NODE;
    {
        let mut guard = runtime.lock().unwrap();
        fixing_seven(&mut guard);
        guard
            .missions
            .book
            .get_mut("mission-1")
            .unwrap()
            .conductor
            .agent_id = Some("agent-1".into());
        guard.note_mission_pulls(node, &checked(7, "a1", PullRequestChecks::Pending, &[]));
        guard.note_mission_pulls(
            node,
            &checked(7, "a1", PullRequestChecks::Failed, &["verify"]),
        );
        assert_eq!(guard.take_conductor_cells("mission-1").len(), 1);
    }
    super::wait_for("the store kept what the Conductor saw", || {
        runtime
            .lock()
            .unwrap()
            .delivery_state()
            .is_ok_and(|ledger| ledger.status_seen.contains_key(&agent))
    });
    // The core stops: its store, then its memory, with the book on disk.
    let encoded = {
        let guard = runtime.lock().unwrap();
        crate::missions::encode_mission(&guard.missions.book.missions[0]).unwrap()
    };
    drop(_worker);
    drop(runtime);
    // A core started again on the same state folder reads the ledger the
    // store saved, and the book from its file.
    let (fresh, _, _, path) = fixture(root.path());
    let (_worker, client) =
        Worker::spawn(Arc::downgrade(&fresh), ChangeNotifier::noop(), path).unwrap();
    let older = root.path().join("older");
    std::fs::create_dir(&older).unwrap();
    std::fs::write(older.join("missions.json"), &encoded).unwrap();
    let store = crate::mission_store::MissionStore::new(&older);
    let restored = store.restore();
    let mut guard = fresh.lock().unwrap();
    guard.install_delivery_client(client);
    let digest = crate::engine::tokens::session_digest(SESSION).unwrap();
    let payload: SessionSnapshotPayload = serde_json::from_value(json!({"agents":[
        {"id":"sender","pane_id":"sender","agent":"codex","agent_status":"idle","state_change_seq":1,"lineage_session":digest},
    ]}))
    .unwrap();
    guard.observe_delivery_laid(crate::node::TEST_NODE, &payload, None, None);
    guard.install_mission_store(store, restored);
    assert!(
        guard
            .delivery_state()
            .is_ok_and(|ledger| ledger.status_seen.contains_key(&agent)),
        "the ledger read from disk keeps what it saw"
    );
    assert!(
        guard.take_conductor_cells("mission-1").is_empty(),
        "what it saw is read back"
    );
    guard.note_mission_pulls(
        node,
        &checked(7, "b2", PullRequestChecks::Failed, &["verify"]),
    );
    assert_eq!(
        guard.take_conductor_cells("mission-1").len(),
        1,
        "the next fact"
    );
    drop(guard.missions.store.take());
}

/// B15: a warning that stood and then became a raise is one unresolved
/// cell: the card it held at 20 minutes stays when the raise takes over at
/// 30, counted from the warning's start.
#[test]
fn a_warning_that_becomes_a_raise_keeps_its_safety_net_clock() {
    use crate::missions::AttentionReason;
    const MINUTE: u64 = 60_000;
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    runtime.snapshot.navigator.agents = vec![conductor_row()];
    running(&mut runtime);
    let now = crate::runtime::unix_milliseconds();
    let start = now - 30 * MINUTE;
    runtime.drive_mission_health(start - MINUTE);
    warn_stopped(&mut runtime, "fix", start, Some(start));
    let held = |runtime: &Runtime| {
        runtime
            .mission_view_of("mission-1")
            .unwrap()
            .safety_net
            .map(|net| (net.since_unix_ms, net.nodes.len()))
    };
    assert_eq!(
        held(&runtime),
        Some((start, 1)),
        "the warning holds the card"
    );
    // The warning stood: it becomes a raise on the same node.
    let mission = runtime.missions.book.get_mut("mission-1").unwrap();
    assert!(
        !crate::runtime::mission_health::raise(
            mission,
            "fix",
            AttentionReason::WarningStood,
            None,
            now
        )
        .is_empty()
    );
    runtime.save_missions();
    assert_eq!(
        held(&runtime),
        Some((start, 1)),
        "the card stays, counted from the warning's start"
    );
}

/// B15: a raise on a node whose failed CI its worker was answering counts
/// its 20 minutes from the raise, not from the failure: the failure was
/// never the Conductor's to move.
#[test]
fn a_raise_after_a_failed_ci_counts_from_the_raise() {
    use crate::missions::AttentionReason;
    const MINUTE: u64 = 60_000;
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    runtime.snapshot.navigator.agents = vec![conductor_row()];
    running(&mut runtime);
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "fix", "patch": {"pr": 7}}),
    )
    .unwrap();
    let now = crate::runtime::unix_milliseconds();
    runtime.drive_mission_health(now - 120 * MINUTE);
    let node = crate::node::TEST_NODE;
    runtime.note_mission_pulls(node, &checked(7, "a1", PullRequestChecks::Pending, &[]));
    runtime.note_mission_pulls(
        node,
        &checked(7, "a1", PullRequestChecks::Failed, &["verify"]),
    );
    for wake in &mut runtime.missions.book.get_mut("mission-1").unwrap().wakes {
        if wake.standing() {
            wake.since_unix_ms = Some(now - 90 * MINUTE);
        }
    }
    let raised = now - 10 * MINUTE;
    let mission = runtime.missions.book.get_mut("mission-1").unwrap();
    assert!(
        !crate::runtime::mission_health::raise(
            mission,
            "fix",
            AttentionReason::WorkerEnded,
            Some(7),
            raised
        )
        .is_empty()
    );
    runtime.save_missions();
    let net = |runtime: &Runtime| runtime.mission_view_of("mission-1").unwrap().safety_net;
    assert_eq!(net(&runtime), None, "10 minutes after the raise");
    runtime
        .missions
        .book
        .get_mut("mission-1")
        .unwrap()
        .nodes
        .iter_mut()
        .find(|node| node.key == "fix")
        .unwrap()
        .attention
        .as_mut()
        .unwrap()
        .since_unix_ms = now - 21 * MINUTE;
    assert_eq!(
        net(&runtime).map(|net| net.since_unix_ms),
        Some(now - 21 * MINUTE),
        "21 minutes after the raise, counted from it"
    );
}

/// The safety net asks the operator only once the Conductor itself rests
/// (operator decision 2026-11-23): a raise standing for an hour holds no
/// card while the Conductor's turn runs, while it waits on a task of its
/// own, or while its own row asks the operator; its workers at work are not
/// its move; and the card comes 20 minutes after Hide first saw it rest.
#[test]
fn the_safety_net_waits_for_its_conductor_to_rest_twenty_minutes() {
    use crate::missions::AttentionReason;
    use crate::model::AgentWait;
    const MINUTE: u64 = 60_000;
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    runtime.snapshot.navigator.agents = vec![conductor_row()];
    running(&mut runtime);
    let now = crate::runtime::unix_milliseconds();
    let mission = runtime.missions.book.get_mut("mission-1").unwrap();
    assert!(
        !crate::runtime::mission_health::raise(
            mission,
            "cause",
            AttentionReason::PrClosed,
            None,
            now - 60 * MINUTE
        )
        .is_empty()
    );
    runtime.save_missions();
    let row = |runtime: &mut Runtime, activity: &str, wait: Option<AgentWait>, demand: &str| {
        use crate::model::TurnPhase;
        let conductor = &mut runtime.snapshot.navigator.agents[0];
        conductor.set_activity(activity);
        conductor.turn.phase = match (activity, wait) {
            ("working", _) => TurnPhase::Working,
            (_, Some(_)) => TurnPhase::Waiting,
            _ => TurnPhase::Resting,
        };
        conductor.wait = wait;
        conductor.demand = demand.into();
    };
    let net = |runtime: &Runtime| {
        runtime
            .mission_view_of("mission-1")
            .unwrap()
            .safety_net
            .map(|net| net.since_unix_ms)
    };
    row(&mut runtime, "working", None, "none");
    runtime.drive_mission_health(now - 90 * MINUTE);
    assert_eq!(net(&runtime), None, "its turn runs");
    row(&mut runtime, "stopped", Some(AgentWait::Background), "none");
    runtime.drive_mission_health(now - 80 * MINUTE);
    assert_eq!(net(&runtime), None, "it waits on a task of its own");
    row(&mut runtime, "stopped", None, "approval");
    runtime.drive_mission_health(now - 70 * MINUTE);
    assert_eq!(net(&runtime), None, "its own row asks the operator");
    row(&mut runtime, "stopped", Some(AgentWait::Children), "none");
    runtime.drive_mission_health(now - 19 * MINUTE);
    assert_eq!(net(&runtime), None, "19 minutes after it came to rest");
    // At work again, and at rest from 21 minutes ago.
    row(&mut runtime, "working", None, "none");
    runtime.drive_mission_health(now - 21 * MINUTE);
    row(&mut runtime, "stopped", Some(AgentWait::Children), "none");
    runtime.drive_mission_health(now - 21 * MINUTE);
    assert_eq!(
        net(&runtime),
        Some(now - 21 * MINUTE),
        "21 minutes after it came to rest, counted from the rest"
    );
}

/// A blocked child's cell its parent read is not handed again by a core
/// started after a restart while the child stays blocked: the cell's
/// revision is the block's own date, which the restart keeps, never the
/// moment it was posted. The child moving and blocking again is a new fact,
/// given once (B10, B12).
#[test]
fn a_blocked_childs_cell_the_parent_read_is_not_handed_again_after_a_restart() {
    const SESSION: &str = "parent-native-session";
    const CHILD_SESSION: &str = "child-native-session";
    const STOPPED: u64 = 1_700_000_000_000;
    // The session as the engine reports it: the parent, and its delegated
    // child in `child_status` since `child_changed`.
    let rows = |runtime: &mut Runtime, child_status: &str, child_changed: u64| {
        let digest = crate::engine::tokens::session_digest(SESSION).unwrap();
        let agent = |pane: &str, status: &str, changed: u64| {
            json!({"id": format!("agent-{pane}"), "pane_id": pane, "agent": "claude",
                "agent_status": status, "state_change_seq": 1, "cwd": "/fixture",
                "workspace_label": "hide", "tokens": {"task": format!("Task {pane}")},
                "changed_at_unix_ms": changed})
        };
        let mut parent = agent("w1:p1", "idle", STOPPED);
        parent["lineage_session"] = json!(digest);
        let mut child = agent("w1:p2", child_status, child_changed);
        child["declared_parent_session"] = json!(digest);
        child["spawned_from_pane_id"] = json!("w1:p1");
        let layout = |index: usize, pane: &str| {
            json!({"workspace_id":"w1","tab_id":format!("t{index}"),"zoomed":false,
                "area":{"x":0,"y":0,"width":120,"height":40},"focused_pane_id":pane,
                "panes":[{"pane_id":pane,"rect":{"x":0,"y":0,"width":120,"height":40}}],
                "splits":[]})
        };
        // The panes' agents are observed before the session lays them, as a
        // running core has them.
        let child_digest = crate::engine::tokens::session_digest(CHILD_SESSION).unwrap();
        let observed: SessionSnapshotPayload = serde_json::from_value(json!({"agents":[
            {"id":"agent-w1:p1","pane_id":"w1:p1","agent":"claude","agent_status":"idle","state_change_seq":1,"lineage_session":digest},
            {"id":"agent-w1:p2","pane_id":"w1:p2","agent":"claude","agent_status":child_status,"state_change_seq":1,"lineage_session":child_digest},
        ]}))
        .unwrap();
        runtime.observe_delivery_laid(crate::node::TEST_NODE, &observed, None, None);
        let mut laid: SessionSnapshotPayload = crate::sidebar::owned_label_fixture(json!({
            "agents": [parent, child],
            "panes": [{"pane_id":"w1:p1","cwd":"/fixture"},{"pane_id":"w1:p2","cwd":"/fixture"}],
            "tabs": [{"workspace_id":"w1","tab_id":"t0","label":""},{"workspace_id":"w1","tab_id":"t1","label":""}],
            "layouts": [layout(0, "w1:p1"), layout(1, "w1:p2")],
        }))
        .unwrap();
        // The label record keeps where the child stood beside since when.
        laid.agents[1].stood = Some(match child_status {
            "blocked" => crate::model::TurnPhase::Asking,
            _ => crate::model::TurnPhase::Working,
        });
        runtime.ingest_session(Ok(laid));
        let child_digest = crate::engine::tokens::session_digest(CHILD_SESSION).unwrap();
        let observed: SessionSnapshotPayload = serde_json::from_value(json!({"agents":[
            {"id":"agent-w1:p1","pane_id":"w1:p1","agent":"claude","agent_status":"idle","state_change_seq":1,"lineage_session":digest},
            {"id":"agent-w1:p2","pane_id":"w1:p2","agent":"claude","agent_status":child_status,"state_change_seq":1,"lineage_session":child_digest},
        ]}))
        .unwrap();
        runtime.observe_delivery_laid(crate::node::TEST_NODE, &observed, None, None);
        (
            runtime.delivery_observations["w1:p1"].actor.clone(),
            runtime.delivery_observations["w1:p2"].actor.clone(),
        )
    };
    let root = tempfile::tempdir().unwrap();
    let (runtime, _, _, path) = fixture(root.path());
    let (actor, _) = rows(&mut runtime.lock().unwrap(), "blocked", STOPPED + 5);
    let (worker, client) =
        Worker::spawn(Arc::downgrade(&runtime), ChangeNotifier::noop(), path).unwrap();
    runtime
        .lock()
        .unwrap()
        .install_delivery_client(client.clone());
    // The parent registers from its own pane, in the tab the session laid.
    let register = |actor: &Actor, session: &str| {
        let context = runtime
            .lock()
            .unwrap()
            .workspace_control_query(
                &actor.device_id,
                &actor.pane_id,
                crate::workspace_control::Query::Info,
            )
            .unwrap()
            .context;
        let record = crate::coordination::AgentRecord {
            id: String::new(),
            name: None,
            machine: crate::node::TEST_NODE.into(),
            host_scope: "scope".into(),
            native_machine: "fixture-machine".into(),
            session: session.into(),
            instance: format!("terminal-{}", actor.pane_id),
            pane: actor.pane_id.clone(),
            parent: None,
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
        };
        let registered = client
            .submit(
                crate::delivery::worker::Effect::Agents {
                    authority: crate::delivery::worker::Authority {
                        context,
                        ..authority(actor)
                    },
                    actor: actor.clone(),
                    mutation: Box::new(crate::coordination::Mutation::Register {
                        record,
                        check: false,
                    }),
                },
                std::time::Duration::from_secs(5),
            )
            .unwrap();
        let id = registered["id"].as_str().unwrap().to_owned();
        super::wait_for("the store published the registration", || {
            runtime
                .lock()
                .unwrap()
                .delivery_state()
                .is_ok_and(|ledger| ledger.agents.iter().any(|record| record.id == id))
        });
        id
    };
    let agent = register(&actor, SESSION);
    rows(&mut runtime.lock().unwrap(), "blocked", STOPPED + 5);
    let take = |runtime: &mut Runtime| {
        runtime.drive_blocked_notes();
        let ledger = runtime.delivery_state().ok();
        runtime
            .take_status_of(&agent, ledger.as_deref(), None)
            .into_iter()
            .map(|cell| cell.subject)
            .collect::<Vec<_>>()
    };
    assert_eq!(
        take(&mut runtime.lock().unwrap()),
        ["child:w1:p2"],
        "the parent reads it"
    );
    super::wait_for("the store kept what the parent saw", || {
        runtime
            .lock()
            .unwrap()
            .delivery_state()
            .is_ok_and(|ledger| ledger.status_seen.contains_key(&agent))
    });
    drop(worker);
    drop(runtime);

    // The core starts again on the same store; the child is still blocked.
    let (fresh, _, _, path) = fixture(root.path());
    let (_worker, client) =
        Worker::spawn(Arc::downgrade(&fresh), ChangeNotifier::noop(), path).unwrap();
    let mut guard = fresh.lock().unwrap();
    guard.install_delivery_client(client);
    rows(&mut guard, "blocked", STOPPED + 5);
    assert!(
        guard
            .delivery_state()
            .is_ok_and(|ledger| ledger.status_seen.contains_key(&agent)),
        "the ledger read from disk keeps what it saw"
    );
    assert!(take(&mut guard).is_empty(), "the same block, read before");
    assert!(take(&mut guard).is_empty());

    // The child works, then blocks again: a new fact, given once.
    rows(&mut guard, "working", STOPPED + 20_000);
    assert!(take(&mut guard).is_empty(), "moving takes the cell back");
    rows(&mut guard, "blocked", STOPPED + 40_000);
    assert_eq!(take(&mut guard), ["child:w1:p2"], "the new block");
    assert!(take(&mut guard).is_empty());
}

const HEAD_2: &str = "f0e1d2c3b4a5968778695a4b3c2d1e0f98765432";

/// `running_criteria_mission`'s fix node at work under `recipient`
/// (agent-2) with pull request 7, reviewed by `reviewer` (agent-3).
fn reviewed_fix(runtime: &mut Runtime) {
    running_criteria_mission(runtime);
    command(
        runtime,
        "sender",
        json!({"op": "node", "node": "fix", "patch": {"agent_id": "agent-2", "pr": 7, "reviewer": "agent-3"}}),
    )
    .unwrap();
}

/// The lines of the cells standing for `recipient`, taken as read.
fn read_cells(runtime: &mut Runtime, recipient: &str) -> Vec<String> {
    let ledger = runtime.delivery_ledger.clone().ok();
    runtime
        .take_status_of(recipient, ledger.as_deref(), None)
        .into_iter()
        .map(|cell| cell.line)
        .collect()
}

/// PRD mission-speed-2 B1, B3, B4, B8, B9, B16, B17: the worker's check
/// wakes the node's own reviewer; a push alone or the same check again
/// wakes no one; a failure goes to the worker; the next check asks the same
/// reviewer for what changed; a pass tells the worker nothing; the
/// Conductor is told no result. The wake rides `new_head`, which an older
/// build reads, and a later kind reads as unknown.
#[test]
fn a_check_wakes_the_nodes_reviewer_and_its_failure_goes_to_the_worker() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    reviewed_fix(&mut runtime);
    command(&mut runtime, "recipient", record_of("fix", "c1", json!({}))).unwrap();
    assert!(
        read_cells(&mut runtime, "agent-3").is_empty(),
        "no check yet"
    );
    let check = record_of("fix", "check", json!({"commit": HEAD}));
    command(&mut runtime, "recipient", check.clone()).unwrap();
    let wake = runtime
        .missions
        .book
        .get("mission-1")
        .unwrap()
        .wakes
        .last()
        .unwrap()
        .clone();
    let stored = serde_json::to_value(&wake).unwrap();
    assert_eq!(
        (&stored["event"], &stored["round"]),
        (&json!("new_head"), &json!("check_asked"))
    );
    let mut later = stored;
    later["round"] = json!("a_kind_from_a_later_build");
    let later: crate::missions::PendingWake = serde_json::from_value(later).unwrap();
    assert_eq!(later.round, Some(crate::missions::RoundWake::Unknown));
    let asked = read_cells(&mut runtime, "agent-3");
    assert!(
        asked.len() == 1
            && asked[0]
                .contains("ready for your review: its worker recorded its check on commit a1b2c3d"),
        "{asked:?}"
    );
    assert!(!command(&mut runtime, "recipient", check).unwrap().1);
    assert!(
        read_cells(&mut runtime, "agent-3").is_empty(),
        "the same check wakes no one"
    );
    let fail = json!({"commit": HEAD, "pass": false, "evidence": "parser drops v1"});
    command(&mut runtime, "reviewer", record_of("fix", "review", fail)).unwrap();
    let told = read_cells(&mut runtime, "agent-2");
    assert!(
        told.len() == 1
            && told[0].contains("review FAIL · round 1 of 3")
            && told[0].contains("Confirm your plan"),
        "{told:?}"
    );
    checkout_at(&mut runtime, HEAD_2);
    command(
        &mut runtime,
        "recipient",
        record_of("fix", "check", json!({"commit": HEAD_2})),
    )
    .unwrap();
    let again = read_cells(&mut runtime, "agent-3");
    assert!(
        again.len() == 1 && again[0].contains("again: you last checked commit a1b2c3d"),
        "{again:?}"
    );
    command(
        &mut runtime,
        "reviewer",
        record_of("fix", "review", json!({"commit": HEAD_2})),
    )
    .unwrap();
    assert!(
        read_cells(&mut runtime, "agent-2").is_empty(),
        "a passed round tells nothing"
    );
    assert!(
        runtime
            .take_conductor_cells("mission-1")
            .iter()
            .all(|cell| !cell.line.contains("review FAIL") && !cell.line.contains("ready for")),
    );
}

/// Heads of the worker's later rounds, after `HEAD` and `HEAD_2`.
const HEADS_LATER: [&str; 6] = [
    "c3d4e5f6a1b2c3d4e5f6a1b2c3d4e5f6a1b2c3d4",
    "d4e5f6a1b2c3d4e5f6a1b2c3d4e5f6a1b2c3d4e5",
    "e5f6a1b2c3d4e5f6a1b2c3d4e5f6a1b2c3d4e5f6",
    "f6a1b2c3d4e5f6a1b2c3d4e5f6a1b2c3d4e5f6a1",
    "0a1b2c3d4e5f6a1b2c3d4e5f6a1b2c3d4e5f6a1b",
    "1b2c3d4e5f6a1b2c3d4e5f6a1b2c3d4e5f6a1b2c",
];

/// The Conductor's cells about `fix`'s round limit, taken as read.
fn limit_letters(runtime: &mut Runtime) -> Vec<String> {
    runtime
        .take_conductor_cells("mission-1")
        .into_iter()
        .map(|cell| cell.line)
        .filter(|line| line.contains("review round limit"))
        .collect()
}

/// One round of `fix`'s review: `worker` (in pane `pane`) records its check
/// on `head`, which asks the reviewer `agent-3`, and the reviewer fails it.
fn failed_round(runtime: &mut Runtime, pane: &str, head: &str) {
    checkout_at(runtime, head);
    command(
        runtime,
        pane,
        record_of("fix", "check", json!({"commit": head})),
    )
    .unwrap();
    let asked = read_cells(runtime, "agent-3");
    assert!(
        asked.len() == 1 && asked[0].contains("ready for your review"),
        "{asked:?}"
    );
    let fail =
        json!({"commit": head, "pass": false, "evidence": format!("serious: drops v1 on {head}")});
    command(runtime, "reviewer", record_of("fix", "review", fail)).unwrap();
}

/// `fix`'s review rounds as `hide mission show` counts them.
fn fix_rounds(runtime: &Runtime) -> Option<(u32, u32)> {
    let shown = runtime.mission_view_of("mission-1").unwrap();
    shown.nodes[0]
        .review_rounds
        .as_ref()
        .map(|rounds| (rounds.rounds, rounds.limit))
}

/// mission-112 c1 (operator decision 2026-11-28): the review round at the
/// strength's limit failing holds the node: its worker is told to wait for
/// its Conductor, the Conductor gets one letter naming the node and its two
/// choices, the worker's next check wakes no checker and no second letter,
/// and no round opens before the Conductor chose. Binding a fresh worker is
/// one choice: its checkers count a fresh budget, its check opens round 1
/// of it, and its own limit failing tells the Conductor that the fresh
/// worker failed too, so the operator decides.
#[test]
fn the_review_round_at_the_limit_failing_holds_the_node_until_the_conductor_chooses() {
    use crate::missions::WarningKind;
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    reviewed_fix(&mut runtime);
    command(&mut runtime, "recipient", record_of("fix", "c1", json!({}))).unwrap();
    let now = crate::runtime::unix_milliseconds();
    for (at, head) in [HEAD, HEAD_2, HEADS_LATER[0]].into_iter().enumerate() {
        failed_round(&mut runtime, "recipient", head);
        let told = read_cells(&mut runtime, "agent-2");
        assert_eq!(
            told.len() == 1 && told[0].contains("wait for its letter"),
            at == 2,
            "round {}: {told:?}",
            at + 1
        );
        runtime.drive_mission_health(now);
    }
    assert_eq!(fix_rounds(&runtime), Some((3, 3)));
    let letters = limit_letters(&mut runtime);
    assert!(
        letters.len() == 1
            && letters[0].contains("Node fix of mission mission-1 hit its review round limit")
            && letters[0].contains("(1) only ordinary or minor findings left")
            && letters[0].contains("(2) a serious one back in the same area")
            && !letters[0].contains("earlier worker")
            && !letters[0].ends_with('…'),
        "{letters:?}"
    );
    // The worker checks its fix: no round opens and nothing more is said.
    checkout_at(&mut runtime, HEADS_LATER[1]);
    assert!(
        command(
            &mut runtime,
            "recipient",
            record_of("fix", "check", json!({"commit": HEADS_LATER[1]})),
        )
        .unwrap()
        .1
    );
    runtime.drive_mission_health(now);
    assert!(
        read_cells(&mut runtime, "agent-3").is_empty(),
        "no round opens"
    );
    assert!(limit_letters(&mut runtime).is_empty(), "one letter");
    assert!(
        runtime
            .take_conductor_cells("mission-1")
            .iter()
            .all(|cell| !cell.line.contains("ready for")),
        "nor a checker asked of the Conductor"
    );
    assert_eq!(fix_rounds(&runtime), Some((3, 3)));
    // The Conductor hands the node to a fresh worker: a fresh budget.
    with_second_reviewer(&mut runtime);
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "fix", "patch": {"agent_id": "agent-4", "attempts": 2}}),
    )
    .unwrap();
    runtime.drive_mission_health(now);
    assert_eq!(fix_rounds(&runtime), None, "a fresh budget");
    assert_eq!(warnings_of(&runtime).0, Vec::<WarningKind>::new());
    for head in &HEADS_LATER[2..5] {
        failed_round(&mut runtime, "reviewer2", head);
        runtime.drive_mission_health(now);
    }
    assert_eq!(fix_rounds(&runtime), Some((3, 3)));
    let again = limit_letters(&mut runtime);
    assert!(
        again.len() == 1
            && again[0].contains("if its earlier worker (3 rounds) was handed over here, ask the operator with `hide mission decide`")
            && again[0].contains("(2) a serious one back in the same area")
            && !again[0].ends_with('…'),
        "{again:?}"
    );
}

/// mission-112 (Conductor's decision on review-cap): a fresh checker bound
/// in an ended checker's place at the limit carries that slot's rounds, so
/// the node stays stopped: the worker's check wakes neither checker, the
/// rounds stay at the limit and the warning stands. The re-look the
/// Conductor asks of that checker by letter is its record on the fixed
/// commit: a pass passes the line, which ends the stop and the warning.
#[test]
fn a_fresh_checker_bound_at_the_round_limit_keeps_the_node_stopped_until_a_re_look_passes() {
    use crate::missions::WarningKind;
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    reviewed_fix(&mut runtime);
    command(&mut runtime, "recipient", record_of("fix", "c1", json!({}))).unwrap();
    let now = crate::runtime::unix_milliseconds();
    for head in [HEAD, HEAD_2, HEADS_LATER[0]] {
        failed_round(&mut runtime, "recipient", head);
        read_cells(&mut runtime, "agent-2");
    }
    runtime.drive_mission_health(now);
    assert_eq!(warnings_of(&runtime).0, [WarningKind::ReviewFails]);
    // The reviewer ends; the Conductor binds a fresh one in its place.
    with_second_reviewer(&mut runtime);
    let mut ledger = (**runtime.delivery_ledger.as_ref().unwrap()).clone();
    for record in ledger
        .agents
        .iter_mut()
        .filter(|record| record.id == "agent-3")
    {
        record.ended = true;
    }
    runtime.delivery_ledger = Ok(Arc::new(ledger));
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "fix", "patch": {"reviewer": "agent-4"}}),
    )
    .unwrap();
    let line = runtime.missions.book.get("mission-1").unwrap().nodes[0]
        .criteria
        .iter()
        .find(|line| line.key == "review")
        .unwrap()
        .clone();
    assert_eq!(
        (
            line.checkers[0].agent_id.as_deref(),
            line.checkers[0].rounds
        ),
        (Some("agent-4"), 3),
        "the fresh checker carries the slot's rounds"
    );
    checkout_at(&mut runtime, HEADS_LATER[1]);
    command(
        &mut runtime,
        "recipient",
        record_of("fix", "check", json!({"commit": HEADS_LATER[1]})),
    )
    .unwrap();
    runtime.drive_mission_health(now);
    assert!(
        read_cells(&mut runtime, "agent-4").is_empty(),
        "still stopped"
    );
    assert_eq!(fix_rounds(&runtime), Some((3, 3)));
    assert_eq!(warnings_of(&runtime).0, [WarningKind::ReviewFails]);
    limit_letters(&mut runtime);
    // A re-look that fails leaves the node stopped, with no second letter.
    let fail =
        json!({"commit": HEADS_LATER[1], "pass": false, "evidence": "serious: still drops v1"});
    command(&mut runtime, "reviewer2", record_of("fix", "review", fail)).unwrap();
    runtime.drive_mission_health(now);
    assert_eq!(warnings_of(&runtime).0, [WarningKind::ReviewFails]);
    assert!(limit_letters(&mut runtime).is_empty(), "one letter");
    assert!(
        read_cells(&mut runtime, "agent-4").is_empty(),
        "no round asked"
    );
    // The re-look the Conductor asked for by letter passes the line.
    command(
        &mut runtime,
        "reviewer2",
        record_of("fix", "review", json!({"commit": HEADS_LATER[1]})),
    )
    .unwrap();
    runtime.drive_mission_health(now);
    assert_eq!(warnings_of(&runtime).0, Vec::<WarningKind>::new());
    let shown = runtime.mission_view_of("mission-1").unwrap();
    let review = shown.nodes[0]
        .criteria
        .iter()
        .find(|line| line.key == "review")
        .unwrap();
    assert_eq!(review.state, crate::mission_criteria::CriterionState::Pass);
    assert!(
        read_cells(&mut runtime, "agent-4").is_empty(),
        "the re-look answered the held check itself"
    );
}

/// with-hide/hide#3295: the re-look is allowed once in a worker's rounds.
/// The node stops at its limit, the Conductor's re-look passes the line, the
/// worker's next check opens a round past the limit that fails, and the node
/// stops again: a second re-look is refused, the line stays failed and the
/// node stays stopped, so only a skip naming a follow-up node, a fresh worker
/// or the operator's decision ends it.
#[test]
fn a_second_re_look_at_the_round_limit_is_refused_and_the_node_stays_stopped() {
    use crate::missions::WarningKind;
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    reviewed_fix(&mut runtime);
    command(&mut runtime, "recipient", record_of("fix", "c1", json!({}))).unwrap();
    let now = crate::runtime::unix_milliseconds();
    for head in [HEAD, HEAD_2, HEADS_LATER[0]] {
        failed_round(&mut runtime, "recipient", head);
        read_cells(&mut runtime, "agent-2");
    }
    assert_eq!(fix_rounds(&runtime), Some((3, 3)));
    // The re-look of the fixed commit the Conductor asked for passes.
    checkout_at(&mut runtime, HEADS_LATER[1]);
    command(
        &mut runtime,
        "reviewer",
        record_of("fix", "review", json!({"commit": HEADS_LATER[1]})),
    )
    .unwrap();
    assert_eq!(fix_rounds(&runtime), Some((4, 3)));
    // A defect fixed afterwards: the worker's next check opens a round past
    // the limit, which fails and stops the node again.
    failed_round(&mut runtime, "recipient", HEADS_LATER[2]);
    read_cells(&mut runtime, "agent-2");
    assert_eq!(fix_rounds(&runtime), Some((5, 3)));
    runtime.drive_mission_health(now);
    assert_eq!(warnings_of(&runtime).0, [WarningKind::ReviewFails]);
    // The re-look chosen a second time is refused.
    checkout_at(&mut runtime, HEADS_LATER[3]);
    let refused = command(
        &mut runtime,
        "reviewer",
        record_of("fix", "review", json!({"commit": HEADS_LATER[3]})),
    )
    .unwrap_err();
    assert!(refused.contains("mission_relook_spent"), "{refused}");
    assert_eq!(fix_rounds(&runtime), Some((5, 3)), "no round opened");
    let mission = runtime.missions.book.get("mission-1").unwrap();
    let held = mission.nodes[0]
        .round_hold(crate::mission_health::review_limit(mission))
        .map(|line| (line.key.as_str(), line.state));
    assert_eq!(
        held,
        Some(("review", crate::mission_criteria::CriterionState::Fail)),
        "the node stays stopped"
    );
    runtime.drive_mission_health(now);
    assert_eq!(warnings_of(&runtime).0, [WarningKind::ReviewFails]);
}

/// The agent in `pane`, registered as `chain[0]`, runs another
/// conversation once per further id of `chain`, as a Codex checker's did in
/// with-hide/hide#2811: each registration ended for the next, and the last is
/// the live registration of the pane's session now. The ledger holds the
/// handovers; the mission book is left as it was, for the caller to follow.
fn moved_on(runtime: &mut Runtime, pane: &str, chain: &[&str]) {
    let agents: Vec<Value> = ["sender", "recipient", "reviewer"]
        .into_iter()
        .map(|id| {
            let session = if id == pane {
                format!("{pane}-moved-session")
            } else {
                format!("{id}-session")
            };
            json!({"id": id, "pane_id": id, "agent": "codex", "agent_status": "working",
                   "state_change_seq": 3, "lineage_session": session})
        })
        .collect();
    let payload: SessionSnapshotPayload =
        serde_json::from_value(json!({ "agents": agents })).unwrap();
    runtime.observe_delivery_laid(crate::node::TEST_NODE, &payload, None, None);
    let mut ledger = (**runtime.delivery_ledger.as_ref().unwrap()).clone();
    let first = ledger
        .agents
        .iter()
        .find(|record| record.id == chain[0])
        .unwrap()
        .clone();
    for (at, id) in chain.iter().enumerate() {
        let last = at + 1 == chain.len();
        let mut record = first.clone();
        record.id = (*id).into();
        record.ended = !last;
        record.successor = chain.get(at + 1).map(|next| (*next).into());
        if last {
            record.session = format!("{pane}-moved-session");
            record.actor = runtime.delivery_observations[pane].actor.clone();
        } else if at > 0 {
            record.session = format!("{pane}-between-session-{at}");
            record.actor.session = Some(record.session.clone());
        }
        match ledger.agents.iter_mut().find(|kept| kept.id == *id) {
            Some(kept) => *kept = record,
            None => ledger.agents.push(record),
        }
    }
    runtime.delivery_ledger = Ok(Arc::new(ledger));
}

/// `moved_on` for the reviewer `agent-3`: `agent-5`, then `agent-6`.
fn reviewer_moved_twice(runtime: &mut Runtime) {
    moved_on(runtime, "reviewer", &["agent-3", "agent-5", "agent-6"]);
}

/// A worker unbound from its node, whose id then moves on in its pane, is
/// bound again by its first id: the book followed it to `agent-7`, the lines
/// it recorded included, so the binding is the same worker and its review
/// rounds keep counting rather than starting a fresh worker's budget.
#[test]
fn a_worker_bound_again_after_its_id_moved_keeps_its_round_budget() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    reviewed_fix(&mut runtime);
    command(&mut runtime, "recipient", record_of("fix", "c1", json!({}))).unwrap();
    failed_round(&mut runtime, "recipient", HEAD);
    assert_eq!(fix_rounds(&runtime), Some((1, 3)));
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "fix", "patch": {"agent_id": null}}),
    )
    .unwrap();
    moved_on(&mut runtime, "recipient", &["agent-2", "agent-7"]);
    runtime.follow_successors();
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "fix", "patch": {"agent_id": "agent-2"}}),
    )
    .unwrap();
    let node = &runtime.missions.book.get("mission-1").unwrap().nodes[0];
    assert_eq!(node.agent_id.as_deref(), Some("agent-7"));
    assert_eq!(fix_rounds(&runtime), Some((1, 3)), "no fresh budget");
}

/// with-hide/hide#2811: the Conductor binds a checker by the id it was
/// started with after that agent's id changed twice in its pane; the binding
/// is the live registration in its place, found by the lookup that hands
/// roles on (`coordination::live_successor`), never an ended id or a refusal.
#[test]
fn a_checker_bound_by_an_id_that_moved_twice_is_bound_to_its_live_successor() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    running_criteria_mission(&mut runtime);
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "fix", "patch": {"agent_id": "agent-2", "pr": 7}}),
    )
    .unwrap();
    reviewer_moved_twice(&mut runtime);
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "fix", "patch": {"reviewer": "agent-3"}}),
    )
    .unwrap();
    let node = &runtime.missions.book.get("mission-1").unwrap().nodes[0];
    assert_eq!(node.checker_agents().collect::<Vec<_>>(), ["agent-6"]);
}

/// with-hide/hide#2433 (one way it happens): a closed mission keeps the
/// registrations that ran it, and its checker's id moves on in its pane while
/// it is closed. Reopened, the mission follows the checker to the agent
/// running now (`Runtime::follow_successors`), so that agent's record is its
/// own and its place is not read as ended and given away.
#[test]
fn a_reopened_mission_follows_a_checker_whose_id_moved_while_it_was_closed() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    reviewed_fix(&mut runtime);
    command(&mut runtime, "recipient", record_of("fix", "c1", json!({}))).unwrap();
    command(
        &mut runtime,
        "recipient",
        record_of("fix", "check", json!({"commit": HEAD})),
    )
    .unwrap();
    {
        let mission = runtime.missions.book.get_mut("mission-1").unwrap();
        mission.status = crate::missions::MissionStatus::Done;
        mission.closed_at_unix_ms = Some(1);
    }
    reviewer_moved_twice(&mut runtime);
    runtime.follow_successors();
    let node = &runtime.missions.book.get("mission-1").unwrap().nodes[0];
    assert_eq!(
        node.checker_agents().collect::<Vec<_>>(),
        ["agent-3"],
        "a closed mission keeps who ran it"
    );
    command(&mut runtime, "sender", json!({"op": "reopen"})).unwrap();
    let node = &runtime.missions.book.get("mission-1").unwrap().nodes[0];
    assert_eq!(node.checker_agents().collect::<Vec<_>>(), ["agent-6"]);
    let fail = json!({"commit": HEAD, "pass": false, "evidence": "serious: drops v1"});
    command(&mut runtime, "reviewer", record_of("fix", "review", fail)).unwrap();
    let line = runtime.missions.book.get("mission-1").unwrap().nodes[0]
        .criteria
        .iter()
        .find(|line| line.key == "review")
        .unwrap()
        .clone();
    assert_eq!(
        (line.checkers[0].agent_id.as_deref(), line.checkers[0].state),
        (
            Some("agent-6"),
            crate::mission_criteria::CriterionState::Fail
        )
    );
}

/// mission-112 c2: a review or verification that spent its round budget is
/// skipped only naming a follow-up node of the same mission that is not
/// done or dropped; an issue number alone is refused with what to do, the
/// node itself, one not in the mission and a dropped one are refused too,
/// and the skip that names one keeps it, is the same skip when sent again,
/// and lets the check the hold kept reach the node's other checker, the
/// verifier, which had not answered it (by its answer, not the clock).
#[test]
fn a_skip_at_the_round_limit_names_a_follow_up_node_of_the_mission() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Fix the bug"}),
    )
    .unwrap();
    let by = json!([{"agent": "codex", "model": "gpt-6-astra"}]);
    command(
        &mut runtime,
        "sender",
        json!({"op": "plan", "plan": {"check": "cargo test", "nodes": [
            {"key": "fix", "title": "Fix it", "kind": "change", "delivery": "pr",
             "criteria": ["the parser keeps v1 files"],
             "checks": [{"as": "review", "by": by}, {"as": "verify", "by": by}]},
            {"key": "fix-rest", "title": "The review's minor findings", "kind": "change", "delivery": "pr",
             "criteria": ["each finding fixed"], "depends_on": ["fix"]},
            {"key": "docs", "title": "Docs", "kind": "research", "criteria": ["the guide says it"]},
        ]}}),
    )
    .unwrap();
    command(&mut runtime, "sender", json!({"op": "start"})).unwrap();
    with_worker_and_reviewer(&mut runtime);
    with_second_reviewer(&mut runtime);
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "fix", "patch": {"agent_id": "agent-2", "pr": 7, "reviewer": "agent-3", "verifier": "agent-4"}}),
    )
    .unwrap();
    command(&mut runtime, "recipient", record_of("fix", "c1", json!({}))).unwrap();
    for head in [HEAD, HEAD_2, HEADS_LATER[0]] {
        read_cells(&mut runtime, "agent-4");
        failed_round(&mut runtime, "recipient", head);
        command(
            &mut runtime,
            "reviewer2",
            record_of("fix", "verify", json!({"commit": head})),
        )
        .unwrap();
    }
    read_cells(&mut runtime, "agent-4");
    checkout_at(&mut runtime, HEADS_LATER[1]);
    command(
        &mut runtime,
        "recipient",
        record_of("fix", "check", json!({"commit": HEADS_LATER[1]})),
    )
    .unwrap();
    assert!(read_cells(&mut runtime, "agent-4").is_empty(), "held");
    let skip = |runtime: &mut Runtime, line: &str, follow_up: Option<&str>| {
        let mut skip = json!({"op": "skip", "node": "fix", "line": line, "reason": "minor findings left: issue 12"});
        if let Some(follow_up) = follow_up {
            skip["follow_up"] = json!(follow_up);
        }
        command(runtime, "sender", skip)
    };
    let refused = skip(&mut runtime, "review", None).unwrap_err();
    assert!(
        refused.starts_with("mission_skip_follow_up_required"),
        "{refused}"
    );
    let next = crate::missions::next_action(crate::coordination::split_refusal(&refused).0);
    assert!(
        next.contains("follow-up node of this mission (not an issue)")
            && next.contains("--follow-up <node>")
            && next.contains("an issue number alone is not accepted"),
        "{next}"
    );
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "docs", "patch": {"status": "dropped"}}),
    )
    .unwrap();
    for wrong in ["fix", "nowhere", "docs"] {
        let refused = skip(&mut runtime, "review", Some(wrong)).unwrap_err();
        assert!(
            refused.starts_with("mission_follow_up_invalid"),
            "{wrong}: {refused}"
        );
    }
    assert!(read_cells(&mut runtime, "agent-4").is_empty(), "still held");
    skip(&mut runtime, "review", Some("fix-rest")).unwrap();
    let line = runtime.missions.book.get("mission-1").unwrap().nodes[0]
        .criteria
        .iter()
        .find(|line| line.key == "review")
        .unwrap()
        .clone();
    assert_eq!(
        line.skip.and_then(|skip| skip.follow_up).as_deref(),
        Some("fix-rest")
    );
    let asked = read_cells(&mut runtime, "agent-4");
    assert!(
        asked.len() == 1 && asked[0].contains("ready for your verify again"),
        "the held check reaches the verifier: {asked:?}"
    );
    assert!(
        read_cells(&mut runtime, "agent-3").is_empty(),
        "the skipped review asks no one"
    );
    // The same skip again is the skip it was.
    assert!(!skip(&mut runtime, "review", Some("fix-rest")).unwrap().1);
}

/// A checker's `hide mission record` of its line is its report: Hide ends
/// its parent's watch on it and marks it to sleep at its next rest, as a
/// confirmed `report` letter from it does, so a checker that never writes
/// its Conductor (mission-104's two reviewers, whose watches warned every
/// 20 minutes between rounds) is not watched past its answer. Its findings
/// stay whole in the record the worker reads, the next round's ask is a
/// cell that wakes it asleep, a worker's own record does neither, and a
/// report letter the checker still sends changes nothing more.
#[test]
fn a_checkers_record_ends_its_parents_watch_and_sleeps_it_until_the_next_round() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    // Each pane's lineage is its session's digest and each registration
    // holds that session, so the delivery store keeps the ledger this test
    // hands it (`resumed_agent`), as `with_worker_and_reviewer`'s is not.
    let payload: SessionSnapshotPayload = serde_json::from_value(json!({"agents": [
        resumed_agent("sender", "codex", "sender-session"),
        resumed_agent("recipient", "codex", "recipient-session"),
        resumed_agent("reviewer", "codex", "reviewer-session"),
    ]}))
    .unwrap();
    runtime.observe_delivery_laid(crate::node::TEST_NODE, &payload, Some("scope"), None);
    let panes = &mut runtime.snapshot.navigator.workspaces[0].checkouts[0].tabs[0].panes;
    let mut reviewer = panes[1].clone();
    reviewer.id = "reviewer".into();
    panes.push(reviewer);
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Fix the bug"}),
    )
    .unwrap();
    command(&mut runtime, "sender", criteria_plan()).unwrap();
    command(&mut runtime, "sender", json!({"op": "start"})).unwrap();
    let actor = |runtime: &Runtime, pane: &str| runtime.delivery_observations[pane].actor.clone();
    let conductor = actor(&runtime, "sender");
    let mut ledger = crate::delivery::ledger::Ledger::default();
    for (id, pane) in [
        ("agent-1", "sender"),
        ("agent-2", "recipient"),
        ("agent-3", "reviewer"),
    ] {
        ledger.agents.push(crate::coordination::AgentRecord {
            id: id.into(),
            name: Some(pane.into()),
            machine: crate::node::TEST_NODE.into(),
            host_scope: "scope".into(),
            native_machine: "fixture-machine".into(),
            session: format!("{pane}-session"),
            instance: pane.into(),
            pane: pane.into(),
            parent: (id != "agent-1").then(|| "agent-1".into()),
            origin: None,
            project: None,
            actor: actor(&runtime, pane),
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
    ledger.next_id = 4;
    // The Conductor watches its worker and its reviewer.
    for pane in ["recipient", "reviewer"] {
        crate::delivery::watch::start(&mut ledger, &conductor, &actor(&runtime, pane), 1).unwrap();
    }
    ledger.validate().unwrap();
    runtime.delivery_ledger = Ok(Arc::new(ledger));
    checkout_at(&mut runtime, HEAD);
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "fix", "patch": {"agent_id": "agent-2", "pr": 7, "reviewer": "agent-3"}}),
    )
    .unwrap();
    let client = runtime.delivery_client.clone().unwrap();
    // Whatever the commands so far asked of the store has landed.
    let flush = || {
        client
            .submit(
                crate::delivery::worker::Effect::HumanClaim,
                Duration::from_secs(10),
            )
            .unwrap();
    };
    let marks = |runtime: &Runtime| {
        runtime
            .missions
            .sleep_marks
            .iter()
            .map(|mark| (mark.agent_id.clone(), mark.origin.trigger()))
            .collect::<Vec<_>>()
    };
    let watched = |runtime: &Runtime| {
        runtime
            .delivery_state()
            .unwrap()
            .watches
            .iter()
            .map(|watch| watch.target.pane_id.clone())
            .collect::<Vec<_>>()
    };

    // The worker's own records mark nothing.
    command(&mut runtime, "recipient", record_of("fix", "c1", json!({}))).unwrap();
    command(
        &mut runtime,
        "recipient",
        record_of("fix", "check", json!({"commit": HEAD})),
    )
    .unwrap();
    assert!(marks(&runtime).is_empty());
    let asked = read_cells(&mut runtime, "agent-3");
    assert!(
        asked.len() == 1
            && asked[0].contains(
                "Record every finding, graded, in `--evidence`; your record is your answer, send your Conductor no letter about it."
            ),
        "{asked:?}"
    );

    // The reviewer records every finding: the record is its report.
    // Past the 600 bytes a record's evidence was held to before.
    let findings = format!(
        "S1 serious: the parser drops v1 files at parse.rs:40\n{}",
        (1..=12)
            .map(|n| format!("M{n} minor: a stale comment about the v1 reader at parse.rs:{n}"))
            .collect::<Vec<_>>()
            .join("\n")
    );
    assert!(findings.len() > 600);
    command(
        &mut runtime,
        "reviewer",
        record_of(
            "fix",
            "review",
            json!({"commit": HEAD, "pass": false, "evidence": findings}),
        ),
    )
    .unwrap();
    assert_eq!(marks(&runtime), [("agent-3".to_owned(), "record")]);
    let review = runtime
        .missions
        .book
        .get("mission-1")
        .unwrap()
        .node("fix")
        .unwrap()
        .criteria
        .iter()
        .find(|line| line.key == "review")
        .unwrap()
        .checkers[0]
        .evidence
        .clone();
    assert_eq!(
        review.as_deref(),
        Some(findings.as_str()),
        "the findings stay whole"
    );
    drop(runtime);
    flush();
    let mut runtime = fixture.runtime.lock().unwrap();
    assert_eq!(
        watched(&runtime),
        ["recipient"],
        "the reviewer's watch ended, the worker's stands"
    );

    // A report letter the reviewer still sends out of habit changes nothing.
    let mut ledger = (*runtime.delivery_state().unwrap()).clone();
    crate::delivery::mailbox::send(
        &mut ledger,
        &actor(&runtime, "reviewer"),
        &conductor,
        "fix-review-report",
        "Review FAIL: S1",
        "report",
        None,
        unix_milliseconds(),
    )
    .unwrap();
    runtime.publish_delivery(Arc::new(ledger), true);
    assert_eq!(marks(&runtime), [("agent-3".to_owned(), "record")]);

    // A letter that would wake it drops the mark, as it drops a report's,
    // and the same answer recorded again marks it again.
    let mut ledger = (*runtime.delivery_state().unwrap()).clone();
    crate::delivery::mailbox::send(
        &mut ledger,
        &actor(&runtime, "recipient"),
        &actor(&runtime, "reviewer"),
        "fix-plan-s1",
        "Plan for S1: keep v1 files in the reader",
        "request",
        None,
        unix_milliseconds(),
    )
    .unwrap();
    runtime.publish_delivery(Arc::new(ledger), true);
    assert!(marks(&runtime).is_empty());
    let (_, changed) = command(
        &mut runtime,
        "reviewer",
        record_of(
            "fix",
            "review",
            json!({"commit": HEAD, "pass": false, "evidence": findings}),
        ),
    )
    .unwrap();
    assert!(!changed, "the same answer changes no line");
    assert_eq!(marks(&runtime), [("agent-3".to_owned(), "record")]);

    // The worker's next check asks the reviewer again, by a cell that
    // wakes it asleep.
    checkout_at(&mut runtime, HEAD_2);
    command(
        &mut runtime,
        "recipient",
        record_of("fix", "check", json!({"commit": HEAD_2})),
    )
    .unwrap();
    assert!(
        runtime
            .worker_cells_unseen()
            .iter()
            .any(|(agent, ..)| agent == "agent-3"),
        "the next round's ask is a cell that wakes the reviewer"
    );
    let again = read_cells(&mut runtime, "agent-3");
    assert!(
        again.len() == 1
            && again[0].contains("again: you last checked commit a1b2c3d")
            && again[0].contains("send your Conductor no letter about it"),
        "{again:?}"
    );
}

/// A record's evidence, a checker's findings included, is bounded by a
/// letter body's cap: at the cap it is taken, one byte past it is refused
/// with the reason and the size, and nothing is recorded.
#[test]
fn a_records_evidence_past_a_letters_cap_is_refused() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    reviewed_fix(&mut runtime);
    let record = |evidence: String| {
        record_of(
            "fix",
            "review",
            json!({"commit": HEAD, "pass": false, "evidence": evidence}),
        )
    };
    let limit = crate::delivery::BODY_LIMIT;
    let refused = command(&mut runtime, "reviewer", record("x".repeat(limit + 1))).unwrap_err();
    let (code, detail) = crate::coordination::split_refusal(&refused);
    assert_eq!(code, "mission_evidence_too_long");
    assert_eq!(
        detail,
        Some(format!("{} bytes, at most {limit}", limit + 1).as_str())
    );
    assert!(
        runtime.missions.sleep_marks.is_empty(),
        "a refused record reports nothing"
    );
    assert_eq!(line_state(&runtime, "review"), CriterionState::Open);
    assert!(
        command(&mut runtime, "reviewer", record("x".repeat(limit)))
            .unwrap()
            .1
    );
    assert_eq!(line_state(&runtime, "review"), CriterionState::Fail);
}

/// A checker's findings read whole in the answer `hide mission show`
/// draws (`mission_view_for`), while the snapshot's missions section,
/// compared on every read and sent whole on any mission's change, carries
/// at most the 600 bytes a record's evidence was held to before, cut on a
/// character boundary and ending in "…".
#[test]
fn a_long_evidence_reads_whole_in_show_and_cut_in_the_snapshot() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    reviewed_fix(&mut runtime);
    let findings = format!("S1: {}", "가".repeat(700));
    let (answer, _) = command(
        &mut runtime,
        "reviewer",
        record_of(
            "fix",
            "review",
            json!({"commit": HEAD, "pass": false, "evidence": findings}),
        ),
    )
    .unwrap();
    let shown = answer["mission"]["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|node| node["key"] == "fix")
        .unwrap()["criteria"]
        .as_array()
        .unwrap()
        .iter()
        .find(|line| line["key"] == "review")
        .unwrap()["checkers"][0]["evidence"]
        .clone();
    assert_eq!(shown, json!(findings), "show reads it whole");
    runtime.refresh_missions();
    let carried = runtime.snapshot.missions.items[0]
        .nodes
        .iter()
        .find(|node| node.key == "fix")
        .unwrap()
        .criteria
        .iter()
        .find(|line| line.key == "review")
        .unwrap()
        .checkers[0]
        .evidence
        .clone()
        .unwrap();
    assert!(
        carried.len() <= 600 && carried.len() > 590 && carried.ends_with('…'),
        "{} bytes",
        carried.len()
    );
    assert!(findings.starts_with(carried.trim_end_matches('…')));
}

/// PRD mission-speed-2 B5: a check while the node's reviewer ended asks
/// the Conductor for a fresh one, naming the node and the line.
#[test]
fn a_check_with_its_reviewer_ended_asks_the_conductor_for_one() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    reviewed_fix(&mut runtime);
    let mut ledger = (*runtime.delivery_state().unwrap()).clone();
    for record in ledger
        .agents
        .iter_mut()
        .filter(|record| record.id == "agent-3")
    {
        record.ended = true;
    }
    runtime.delivery_ledger = Ok(Arc::new(ledger));
    command(
        &mut runtime,
        "recipient",
        record_of("fix", "check", json!({"commit": HEAD})),
    )
    .unwrap();
    assert!(runtime.cells_of("agent-3").is_empty());
    let asked: Vec<String> = runtime
        .take_conductor_cells("mission-1")
        .into_iter()
        .map(|cell| cell.line)
        .filter(|line| line.starts_with("Node fix is ready for its review, and no live checker"))
        .collect();
    assert!(
        asked.len() == 1 && asked[0].contains("hide mission node fix --reviewer <agent-id>"),
        "{asked:?}"
    );
}

/// A commit that only merges the destination opens no round (`hide mission
/// help`, While it runs), and the guide leans on four facts for it: on the
/// new head only the `check` line opens again while a review that passed
/// stands; the Conductor's skip of that `check` wakes no checker; the skip
/// holds on the heads after it; and the worker's next `check`, on a change
/// of its own, takes the skip off and asks the same reviewer again.
#[test]
fn a_skipped_check_holds_through_later_heads_until_the_workers_next_check_opens_a_round() {
    use crate::mission_criteria::CriterionState;
    const HEAD_3: &str = "0123456789abcdef0123456789abcdef01234567";
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    reviewed_fix(&mut runtime);
    command(&mut runtime, "recipient", record_of("fix", "c1", json!({}))).unwrap();
    command(
        &mut runtime,
        "recipient",
        record_of("fix", "check", json!({"commit": HEAD})),
    )
    .unwrap();
    command(
        &mut runtime,
        "reviewer",
        record_of("fix", "review", json!({"commit": HEAD})),
    )
    .unwrap();
    read_cells(&mut runtime, "agent-3");

    // The worker merges the destination and pushes: a new head, no check.
    checkout_at(&mut runtime, HEAD_2);
    assert_eq!(line_state(&runtime, "check"), CriterionState::Open);
    assert_eq!(
        line_state(&runtime, "review"),
        CriterionState::Pass,
        "the review that passed stands on the new head"
    );
    assert_eq!(
        node_view(&runtime, "fix").waiting_on,
        Some(crate::missions::WaitingOn::Worker),
        "the open check reads as the worker's move, which the skip takes off"
    );
    command(
        &mut runtime,
        "sender",
        json!({"op": "skip", "node": "fix", "line": "check", "reason": "a merge of main, proved by CI"}),
    )
    .unwrap();
    assert_eq!(line_state(&runtime, "check"), CriterionState::Skipped);
    assert_ne!(
        node_view(&runtime, "fix").waiting_on,
        Some(crate::missions::WaitingOn::Worker)
    );
    assert!(
        read_cells(&mut runtime, "agent-3").is_empty(),
        "a skip wakes no checker"
    );

    // A second merge moves the head again: the skip holds.
    checkout_at(&mut runtime, HEAD_3);
    assert_eq!(line_state(&runtime, "check"), CriterionState::Skipped);
    assert_eq!(line_state(&runtime, "review"), CriterionState::Pass);
    assert!(read_cells(&mut runtime, "agent-3").is_empty());

    // The worker's own change: its check takes the skip off and opens a round.
    command(
        &mut runtime,
        "recipient",
        record_of("fix", "check", json!({"commit": HEAD_3})),
    )
    .unwrap();
    assert_eq!(line_state(&runtime, "check"), CriterionState::Pass);
    let asked = read_cells(&mut runtime, "agent-3");
    assert!(
        asked.len() == 1 && asked[0].contains("again: you last checked commit a1b2c3d"),
        "{asked:?}"
    );
}

/// PRD mission-speed-2 B2, B6, B7: on a node with no check command every
/// line of the worker's passed is the signal, and recording them again is
/// the next; the first failure says start fixing while the other runs, the
/// second what to do with both; a worker's or checker's cell rings mid-turn.
#[test]
fn a_general_nodes_lines_wake_its_checkers_and_each_result_reaches_the_worker() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Research"}),
    )
    .unwrap();
    let by = json!([{"agent": "codex", "model": "gpt-6-astra"}]);
    command(
        &mut runtime,
        "sender",
        json!({"op": "plan", "plan": {"nodes": [
            {"key": "docs", "title": "Docs", "kind": "research", "criteria": ["the guide says it"],
             "checks": [{"as": "review", "by": by}, {"as": "verify", "by": by}]},
        ]}}),
    )
    .unwrap();
    command(&mut runtime, "sender", json!({"op": "start"})).unwrap();
    with_worker_and_reviewer(&mut runtime);
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "docs", "patch": {"agent_id": "agent-2", "reviewer": "agent-3", "verifier": "agent-1"}}),
    )
    .unwrap();
    command(
        &mut runtime,
        "recipient",
        record_of("docs", "c1", json!({})),
    )
    .unwrap();
    assert!(
        runtime
            .status_rings_due()
            .iter()
            .any(|ring| ring.recipient == "agent-3" && ring.mid_turn)
    );
    let asked = read_cells(&mut runtime, "agent-3");
    assert!(
        asked[0].contains("its worker recorded every one of its lines passed"),
        "{asked:?}"
    );
    read_cells(&mut runtime, "agent-1");
    let fail = json!({"pass": false, "evidence": "a step is missing"});
    command(&mut runtime, "reviewer", record_of("docs", "review", fail)).unwrap();
    let first = read_cells(&mut runtime, "agent-2");
    assert!(
        first.len() == 1
            && first[0].contains("review FAIL · verify running")
            && first[0].contains("Start fixing now"),
        "{first:?}"
    );
    command(
        &mut runtime,
        "sender",
        record_of("docs", "verify", json!({})),
    )
    .unwrap();
    let second = read_cells(&mut runtime, "agent-2");
    assert!(
        second.len() == 1
            && second[0].contains("review FAIL · verify PASS")
            && second[0].contains("Confirm your plan"),
        "{second:?}"
    );
    command(
        &mut runtime,
        "recipient",
        record_of("docs", "c1", json!({"evidence": "the step is in"})),
    )
    .unwrap();
    let again = read_cells(&mut runtime, "agent-3");
    assert!(
        again.len() == 1 && again[0].contains("again: after your last answer"),
        "{again:?}"
    );
}

/// PRD mission-speed-2 B14: a pull-request change the plan makes wait for
/// the whole of another gets its Conductor one suggestion of a line key;
/// the same plan again, or a line key, gets none.
#[test]
fn a_plan_that_waits_for_a_whole_change_node_suggests_its_line() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Stack"}),
    )
    .unwrap();
    let plan = |depends: &str| {
        json!({"op": "plan", "plan": {"nodes": [
            {"key": "core", "title": "Core", "kind": "change", "delivery": "pr", "criteria": ["the API holds"]},
            {"key": "screen", "title": "Screen", "kind": "change", "delivery": "pr", "criteria": ["it shows"], "depends_on": [depends]},
            {"key": "notes", "title": "Notes", "kind": "research", "criteria": ["written"], "depends_on": ["core"]},
        ]}})
    };
    let hints = |runtime: &mut Runtime| -> Vec<String> {
        runtime
            .take_conductor_cells("mission-1")
            .into_iter()
            .map(|cell| cell.line)
            .filter(|line| line.contains("waits for the whole"))
            .collect()
    };
    command(&mut runtime, "sender", plan("core")).unwrap();
    let first = hints(&mut runtime);
    assert!(
        first.len() == 1
            && first[0].starts_with("Node screen waits for the whole of node core")
            && first[0].contains("`\"core:c1\"`"),
        "{first:?}"
    );
    command(&mut runtime, "sender", plan("core")).unwrap();
    command(&mut runtime, "sender", plan("core:c1")).unwrap();
    assert!(hints(&mut runtime).is_empty());
}

/// PRD mission-speed-2 B15: a node worker's brief ends with what starts its
/// checkers and the four things it checks itself before its first `check`,
/// each with the document that owns it (operator decision 2026-11-28), the
/// same each time it is asked; a node without checkers and another intent
/// keep the brief as written.
#[test]
fn a_node_workers_brief_ends_with_what_starts_its_checkers_and_its_self_check() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    let conductor = fixture.conductor.clone();
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Fix the bug", "cap": 3}),
    )
    .unwrap();
    command(&mut runtime, "sender", criteria_plan()).unwrap();
    command(&mut runtime, "sender", json!({"op": "start"})).unwrap();
    let brief = |runtime: &mut Runtime, intent: &str| {
        runtime
            .prepare_delivery(
                crate::node::TEST_NODE,
                &conductor.pane_id,
                &authority(&conductor).context,
                None,
                spawn(None, intent, Some("Fix it.")),
            )
            .unwrap()
            .spawn_brief()
            .map(str::to_owned)
            .unwrap()
    };
    let first = brief(&mut runtime, "mission-1:fix");
    assert!(
        first.starts_with("Fix it.\n\n") && first.contains("recording `check` starts"),
        "{first}"
    );
    let end = first.rsplit("\n\n").next().unwrap();
    // Each item and its document, which `hide mission help worker` section 9
    // lists the same (mission-112 review m4).
    let help = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../hided/assets/mission/worker.md"
    ))
    .unwrap();
    let nine = help.split("## 9. ").nth(1).unwrap();
    assert!(end.contains("Before your first `check`"), "{end}");
    for words in [
        "where it has one",
        "tests: every behaviour you add or change has a test at the right layer that fails without your change (its testing guide, such as `docs/TESTING.md`)",
        "docs: the guide that owns the behaviour and its references change with it (its docs index, such as `docs/README.md`)",
        "every OS and every agent: nothing assumes one operating system or one agent runtime (its agent instructions, such as `AGENTS.md`)",
        "the pull request body: its pull or merge request template filled from the diff, not from intent (such as `.github/pull_request_template.md`)",
    ] {
        assert!(end.contains(words), "{words:?} in {end}");
        assert!(nine.contains(words), "{words:?} in worker.md section 9");
    }
    assert_eq!(brief(&mut runtime, "mission-1:fix"), first);
    assert_eq!(brief(&mut runtime, "mission-1:docs"), "Fix it.");
    assert_eq!(brief(&mut runtime, "mission-1:review-fix"), "Fix it.");
}

/// mission-112 verify F2: every accepted brief of a node with checkers ends
/// with the whole line and its self-check, right up to the letter limit: a
/// brief with no room for it is refused `mission_brief_too_long`, naming
/// the bytes over, and one exactly that much shorter is accepted at the
/// limit with the line whole.
#[test]
fn a_brief_with_no_room_for_the_self_check_is_refused_and_one_that_fits_keeps_it() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    let conductor = fixture.conductor.clone();
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Fix the bug", "cap": 3}),
    )
    .unwrap();
    command(&mut runtime, "sender", criteria_plan()).unwrap();
    command(&mut runtime, "sender", json!({"op": "start"})).unwrap();
    let brief = |runtime: &mut Runtime, text: &str| {
        runtime
            .prepare_delivery(
                crate::node::TEST_NODE,
                &conductor.pane_id,
                &authority(&conductor).context,
                None,
                spawn(None, "mission-1:fix", Some(text)),
            )
            .map(|prepared| prepared.spawn_brief().map(str::to_owned).unwrap())
    };
    let near = "x".repeat(crate::delivery::BODY_LIMIT - 200);
    let refused = brief(&mut runtime, &near).unwrap_err();
    let (code, detail) = crate::coordination::split_refusal(&refused);
    assert_eq!(code, "mission_brief_too_long", "{refused}");
    let over: usize = detail
        .and_then(|detail| detail.strip_suffix(" bytes over"))
        .and_then(|bytes| bytes.parse().ok())
        .unwrap();
    assert!(
        brief(&mut runtime, &"x".repeat(near.len() - over + 1))
            .unwrap_err()
            .starts_with("mission_brief_too_long")
    );
    let fits = "x".repeat(near.len() - over);
    let sent = brief(&mut runtime, &fits).unwrap();
    assert_eq!(sent.len(), crate::delivery::BODY_LIMIT);
    let end = sent.rsplit("\n\n").next().unwrap();
    assert!(
        sent.starts_with(&fits)
            && end.starts_with("Before you record your `check` line")
            && end.contains("Before your first `check`")
            && end.contains("(such as `.github/pull_request_template.md`)."),
        "{end}"
    );
}

/// PRD mission-speed-2 D-03: an agent that takes letters at its tools takes
/// a mission cell waiting for it at its next tool use, and a tool use with
/// nothing waiting for it takes nothing; an agent Hide rings mid-turn
/// instead (Codex) takes nothing at a tool use.
#[test]
fn a_tool_use_hands_a_waiting_mission_cell_to_an_agent_that_takes_letters_there() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    reviewed_fix(&mut runtime);
    let observed: SessionSnapshotPayload = serde_json::from_value(json!({"agents":[
        {"id":"sender","pane_id":"sender","agent":"codex","agent_status":"working","state_change_seq":1,"lineage_session":"sender-session"},
        {"id":"recipient","pane_id":"recipient","agent":"codex","agent_status":"working","state_change_seq":1,"lineage_session":"recipient-session"},
        {"id":"reviewer","pane_id":"reviewer","agent":"pi","agent_status":"working","state_change_seq":2,"lineage_session":"reviewer-session"},
    ]}))
    .unwrap();
    runtime.observe_delivery_laid(crate::node::TEST_NODE, &observed, None, None);
    let actor = runtime.delivery_observations["reviewer"].actor.clone();
    let mut ledger = (*runtime.delivery_state().unwrap()).clone();
    for record in ledger
        .agents
        .iter_mut()
        .filter(|record| record.id == "agent-3")
    {
        record.actor = actor.clone();
    }
    runtime.delivery_ledger = Ok(Arc::new(ledger));
    let node = crate::node::TEST_NODE;
    let tool =
        |runtime: &mut Runtime, pane: &str| runtime.take_status(node, pane, Some(4_096), true);
    assert!(tool(&mut runtime, "reviewer").is_none_or(|cells| cells.is_empty()));
    command(
        &mut runtime,
        "recipient",
        record_of("fix", "check", json!({"commit": HEAD})),
    )
    .unwrap();
    assert!(
        tool(&mut runtime, "recipient").is_none(),
        "Codex is rung instead"
    );
    let given = tool(&mut runtime, "reviewer").unwrap();
    assert!(
        given.len() == 1 && given[0].line.contains("ready for your review"),
        "{given:?}"
    );
    assert!(
        tool(&mut runtime, "reviewer").is_none_or(|cells| cells.is_empty()),
        "taken once"
    );
}

/// PRD mission-speed-2 B11, B12: a conflict told to a worker at work says
/// its CI waits and what to do, and a round failure that comes before the
/// worker read it joins the same cell instead of replacing it.
#[test]
fn a_workers_unread_conflict_cell_keeps_its_round_failure_too() {
    use crate::missions::{FixReason, Woken};
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    reviewed_fix(&mut runtime);
    command(
        &mut runtime,
        "recipient",
        record_of("fix", "check", json!({"commit": HEAD})),
    )
    .unwrap();
    let mission = runtime.missions.book.get_mut("mission-1").unwrap();
    let mut wake = crate::runtime::missions::wake_about(
        "fix".into(),
        Some(7),
        WakeEvent::Fix,
        Some(HEAD.into()),
        Some("wake:7:conflict".into()),
    );
    wake.to = Some("agent-2".into());
    wake.why = Some(FixReason::Conflict);
    crate::runtime::missions::record(mission, wake).unwrap();
    let node = mission
        .nodes
        .iter_mut()
        .find(|node| node.key == "fix")
        .unwrap();
    node.woken.push(Woken {
        pr: 7,
        repo: None,
        why: FixReason::Conflict,
        head: Some(HEAD.into()),
    });
    let fail = json!({"commit": HEAD, "pass": false, "evidence": "parser drops v1"});
    command(&mut runtime, "reviewer", record_of("fix", "review", fail)).unwrap();
    let cells = runtime.cells_of("agent-2");
    assert_eq!(cells.len(), 1, "{cells:?}");
    assert!(cells[0].mid_turn);
    assert!(
        cells[0]
            .line
            .contains("Its CI does not run until the conflict is gone")
            && cells[0].line.contains("Its review round: review FAIL"),
        "{}",
        cells[0].line
    );
}

const MACBOOK_KEY: &str = "a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1";

/// A core whose agent in the pane `worker` was started for an agent of
/// another machine: its registration names, as its origin, the identity
/// the MacBook's core stands as here for that agent, as a start the
/// MacBook asked for leaves it, and the MacBook opened this machine.
fn started_for_another_machine() -> super::access_letters::Fixture {
    use super::access_letters::Fixture;
    use crate::address::{CoreAddress, CoreItem};
    use crate::delivery::store;
    // The ledger a start left, with the origin written between two starts.
    let root = Fixture::start().stop();
    let path = hide_kit::layout::delivery_store(&root.path().join("state"));
    let mut ledger = store::load(&path).unwrap();
    let asker = Actor::core(
        CoreAddress::new("macbook", CoreItem::Agent, "agent-7"),
        MACBOOK_KEY,
        "MacBook",
        "planner",
        crate::node::TEST_NODE,
    );
    let id = format!("agent-{}", ledger.next_id);
    ledger.next_id += 1;
    let worker = ledger
        .agents
        .iter_mut()
        .find(|record| record.pane == "worker")
        .unwrap();
    // The stand-in's record, as `coordination::register_code_owned` makes it.
    let stand_in = crate::coordination::AgentRecord {
        id: id.clone(),
        name: Some(asker.name.clone()),
        host_scope: asker.kind.clone(),
        native_machine: asker.kind.clone(),
        session: Actor::core_caller(MACBOOK_KEY, &asker.pane_id),
        instance: asker.pane_id.clone(),
        pane: asker.pane_id.clone(),
        terminal_id: None,
        actor: asker,
        ..worker.clone()
    };
    worker.origin = Some(id);
    ledger.agents.push(stand_in);
    store::save(&path, &ledger).unwrap();
    let fixture = with_a_project(Fixture::start_in(root));
    macbook(&mut fixture.runtime.lock().unwrap(), true);
    fixture
}

/// A core whose agent in the pane `worker` was started with no parent by
/// the agent in the pane `other` of the same machine: its registration
/// names that agent's as its origin, as a handed-off start leaves it.
fn started_by_an_agent_here() -> super::access_letters::Fixture {
    use super::access_letters::Fixture;
    use crate::delivery::store;
    let root = Fixture::start().stop();
    let path = hide_kit::layout::delivery_store(&root.path().join("state"));
    let mut ledger = store::load(&path).unwrap();
    let of = |ledger: &crate::delivery::ledger::Ledger, pane: &str| {
        ledger
            .agents
            .iter()
            .position(|record| record.pane == pane)
            .unwrap()
    };
    let asker = ledger.agents[of(&ledger, "other")].id.clone();
    let worker = of(&ledger, "worker");
    ledger.agents[worker].origin = Some(asker);
    store::save(&path, &ledger).unwrap();
    with_a_project(Fixture::start_in(root))
}

/// `fixture` with the thread a report is sent on and the project a mission
/// is created in.
fn with_a_project(fixture: super::access_letters::Fixture) -> super::access_letters::Fixture {
    {
        let mut guard = fixture.runtime.lock().unwrap();
        guard.install_worker_context(Arc::downgrade(&fixture.runtime), ChangeNotifier::noop());
        guard
            .worktree_catalog
            .projects
            .push(crate::model::ProjectWorktreesSnapshot {
                root_path: PROJECT.into(),
                ..Default::default()
            });
    }
    fixture
}

/// Tells the core its pairing with the MacBook, as the daemon does: opened
/// by it and connected, or paired with it no longer.
fn macbook(runtime: &mut Runtime, paired: bool) {
    let keys: &[&str] = if paired { &[MACBOOK_KEY] } else { &[] };
    saying_macbook(runtime, keys);
}

/// Tells the core the connections it is paired on, each a machine that
/// opens it, is connected and says it is the device `macbook`.
fn saying_macbook(runtime: &mut Runtime, keys: &[&str]) {
    let machines: Vec<Value> = keys
        .iter()
        .map(|key| {
            json!({
                "key": key, "device_id": "macbook", "name": "MacBook",
                "opens": null, "opened_by": "active",
                "connected": true, "path": "direct", "reason": null, "update": null,
            })
        })
        .collect();
    let event = serde_json::to_vec(&json!({
        "schema_version": SCHEMA_VERSION,
        "kind": "peer_machines",
        "payload": { "machines": machines },
    }))
    .unwrap();
    assert!(runtime.dispatch_json(&event));
}

/// The worker creates a mission and closes it as cancelled; its id.
fn closed_by_the_worker(runtime: &mut Runtime) -> String {
    let (created, _) = command(
        runtime,
        "worker",
        json!({"op": "create", "title": "Fix the bug"}),
    )
    .unwrap();
    command(
        runtime,
        "worker",
        json!({"op": "close", "end": "cancelled"}),
    )
    .unwrap();
    created["mission"]["id"].as_str().unwrap().to_owned()
}

fn origin_report(
    fixture: &super::access_letters::Fixture,
    id: &str,
) -> Option<crate::missions::OriginReport> {
    let runtime = fixture.runtime.lock().unwrap();
    runtime.missions.book.get(id).unwrap().origin_report.clone()
}

fn report_letters(
    fixture: &super::access_letters::Fixture,
) -> Vec<crate::delivery::ledger::Letter> {
    let runtime = fixture.runtime.lock().unwrap();
    let ledger = runtime.delivery_state().unwrap();
    ledger
        .letters
        .iter()
        .filter(|letter| letter.kind == "report")
        .cloned()
        .collect()
}

/// PRD device-connect-iroh B65: the report a close owes the agent of
/// another machine that asked for the mission is part of the mission's
/// record from the close on, so a core that ends between the close and the
/// letter owes it again at its next start. A store that could not keep the
/// letter leaves the debt, which is tried again later and settled only by
/// the letter being kept, once.
#[test]
fn a_closes_report_is_owed_from_the_close_through_a_restart_and_a_failed_save_until_its_letter_is_kept()
 {
    use crate::mission_store::{MissionFiles, MissionStore, Restored};
    use crate::missions::OriginReport;
    let closed = started_for_another_machine();
    let (book, id) = {
        let mut runtime = closed.runtime.lock().unwrap();
        let id = closed_by_the_worker(&mut runtime);
        // The close and its debt are one record.
        let mission = runtime.missions.book.get(&id).unwrap();
        assert_eq!(mission.status, MissionStatus::Cancelled);
        assert_eq!(mission.origin_report, Some(OriginReport::Owed));
        (runtime.missions.book.clone(), id)
    };
    drop(closed);

    // The core ended before any letter was written: the next start reads
    // the debt from the stored mission.
    let fixture = started_for_another_machine();
    let folder = tempfile::tempdir().unwrap();
    let now = crate::runtime::unix_milliseconds();
    {
        let mut runtime = fixture.runtime.lock().unwrap();
        let store = MissionStore::new(folder.path());
        MissionFiles::new(store.dir().to_owned(), None)
            .write(&book, &mut Vec::new())
            .unwrap();
        let Restored::Read(book) = store.restore() else {
            panic!("the folder loads")
        };
        runtime.install_mission_store(store, Restored::Read(book));
        assert_eq!(runtime.missions.reports_owed, std::slice::from_ref(&id));

        // The store could not keep the letter: nothing is settled, and the
        // report waits for its next try.
        let close = runtime.missions.book.get(&id).unwrap().closed_at_unix_ms;
        runtime.settle_mission_report(&id, close, Err("ledger_unavailable".into()), now);
        assert_eq!(runtime.missions.reports_owed, std::slice::from_ref(&id));
        runtime.drive_mission_reports(now + 1);
        assert!(!runtime.missions.reporting, "not before its next try");
    }
    assert_eq!(origin_report(&fixture, &id), Some(OriginReport::Owed));
    assert!(report_letters(&fixture).is_empty());

    fixture
        .runtime
        .lock()
        .unwrap()
        .drive_mission_reports(now + 60_000);
    wait_for("the report's letter to be kept", || {
        matches!(
            origin_report(&fixture, &id),
            Some(OriginReport::Sent { .. })
        )
    });
    let letters = report_letters(&fixture);
    assert_eq!(letters.len(), 1);
    assert_eq!(
        letters[0].body,
        format!("Mission {id} \"Fix the bug\" closed as cancelled, with no report.")
    );
    assert_eq!(letters[0].from.as_ref(), Some(&fixture.ids["worker"]));
    assert!(letters[0].recipient.core_of(MACBOOK_KEY));
    assert_eq!(
        origin_report(&fixture, &id),
        Some(OriginReport::Sent {
            letter: letters[0].id.clone()
        })
    );
    wait_for("the sending thread to end", || {
        !fixture.runtime.lock().unwrap().missions.reporting
    });

    // A core that ended after the letter was kept and before the mission
    // said so owes it again, and writes the same letter, not a second.
    {
        let mut runtime = fixture.runtime.lock().unwrap();
        assert!(runtime.missions.reports_owed.is_empty());
        runtime.missions.book.get_mut(&id).unwrap().origin_report = Some(OriginReport::Owed);
        runtime.owe_mission_report(&id);
        runtime.drive_mission_reports(now + 120_000);
    }
    wait_for("the same letter to settle the debt", || {
        matches!(
            origin_report(&fixture, &id),
            Some(OriginReport::Sent { .. })
        )
    });
    assert_eq!(report_letters(&fixture), letters);
}

/// PRD device-connect-iroh B65: a report no letter can be written for ends
/// as refused on the mission, with why, and its Conductor is told once, so
/// it can still write the letter itself; a mission nobody on another
/// machine asked for owes none.
#[test]
fn a_report_that_cannot_be_written_ends_refused_and_its_conductor_is_told() {
    use crate::missions::OriginReport;
    let fixture = started_for_another_machine();
    let now = crate::runtime::unix_milliseconds();
    let id = {
        let mut runtime = fixture.runtime.lock().unwrap();
        // The two machines are paired no longer when the mission closes.
        macbook(&mut runtime, false);
        let id = closed_by_the_worker(&mut runtime);
        assert_eq!(runtime.missions.reports_owed, std::slice::from_ref(&id));
        runtime.drive_mission_reports(now);
        assert!(runtime.missions.reports_owed.is_empty());
        let cells = runtime.cells_of(&fixture.ids["worker"]);
        assert_eq!(cells.len(), 1, "{cells:?}");
        assert_eq!(cells[0].subject, format!("mission-report:{id}"));
        assert!(
            cells[0].line.contains("machine_not_permitted"),
            "{}",
            cells[0].line
        );
        id
    };
    assert_eq!(
        origin_report(&fixture, &id),
        Some(OriginReport::Refused {
            reason: "machine_not_permitted".into()
        })
    );
    assert!(report_letters(&fixture).is_empty());

    // A Conductor the operator typed owes no one a report.
    let local = conducting();
    let mut runtime = local.runtime.lock().unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Fix the bug"}),
    )
    .unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "close", "end": "cancelled"}),
    )
    .unwrap();
    assert_eq!(
        runtime
            .missions
            .book
            .get("mission-1")
            .unwrap()
            .origin_report,
        None
    );
    assert!(runtime.missions.reports_owed.is_empty());
}

/// PRD device-connect-iroh D-72: the agent that asked for a mission hears
/// its close the same on the Conductor's own machine as on another: one
/// `report` letter of the Conductor's, kept for the asker's registration.
#[test]
fn a_closes_report_goes_to_the_agent_of_this_machine_that_asked_for_the_mission() {
    use crate::missions::OriginReport;
    let fixture = started_by_an_agent_here();
    let now = crate::runtime::unix_milliseconds();
    let id = {
        let mut runtime = fixture.runtime.lock().unwrap();
        let id = closed_by_the_worker(&mut runtime);
        runtime.drive_mission_reports(now);
        id
    };
    wait_for("the report's letter to be kept", || {
        matches!(
            origin_report(&fixture, &id),
            Some(OriginReport::Sent { .. })
        )
    });
    let letters = report_letters(&fixture);
    assert_eq!(letters.len(), 1);
    assert_eq!(letters[0].from.as_ref(), Some(&fixture.ids["worker"]));
    assert_eq!(letters[0].to.as_ref(), Some(&fixture.ids["other"]));
    assert_eq!(
        letters[0].body,
        format!("Mission {id} \"Fix the bug\" closed as cancelled, with no report.")
    );
    wait_for("the sending thread to end", || {
        !fixture.runtime.lock().unwrap().missions.reporting
    });
}

/// A core that starts again owing the report of a mission closed before it
/// ended, paired on `connections`, each a machine that says it is the
/// device `macbook`: the fixture, the mission store's folder and the
/// mission's id.
fn restarted_owing_a_report(
    connections: &[&str],
) -> (super::access_letters::Fixture, tempfile::TempDir, String) {
    use crate::mission_store::{MissionFiles, MissionStore, Restored};
    use crate::missions::OriginReport;
    let closed = started_for_another_machine();
    let (book, id) = {
        let mut runtime = closed.runtime.lock().unwrap();
        let id = closed_by_the_worker(&mut runtime);
        (runtime.missions.book.clone(), id)
    };
    assert_eq!(
        book.get(&id).unwrap().origin_report,
        Some(OriginReport::Owed)
    );
    drop(closed);
    let fixture = started_for_another_machine();
    let folder = tempfile::tempdir().unwrap();
    {
        let mut runtime = fixture.runtime.lock().unwrap();
        saying_macbook(&mut runtime, connections);
        let store = MissionStore::new(folder.path());
        MissionFiles::new(store.dir().to_owned(), None)
            .write(&book, &mut Vec::new())
            .unwrap();
        let Restored::Read(book) = store.restore() else {
            panic!("the folder loads")
        };
        runtime.install_mission_store(store, Restored::Read(book));
        assert_eq!(runtime.missions.reports_owed, std::slice::from_ref(&id));
    }
    (fixture, folder, id)
}

/// The report goes to the agent that asked on the connection its machine
/// proved when it asked, read from the registration kept of it and never
/// from its device id again, for a report a restart read back as owed too.
/// A second paired connection that says the same device id neither makes
/// the report's target ambiguous nor takes it, and once the asker's own
/// connection is paired no longer the report is refused rather than handed
/// to the one that says its id now.
#[test]
fn a_report_owed_across_a_restart_goes_only_to_the_connection_its_asker_was_registered_on() {
    use crate::missions::OriginReport;
    const OTHER_KEY: &str = "b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2";
    let now = crate::runtime::unix_milliseconds();
    let waiting = |fixture: &super::access_letters::Fixture, key: &str| {
        fixture
            .runtime
            .lock()
            .unwrap()
            .core_outbox(key)
            .letters
            .len()
    };

    let (fixture, _folder, id) = restarted_owing_a_report(&[OTHER_KEY, MACBOOK_KEY]);
    fixture.runtime.lock().unwrap().drive_mission_reports(now);
    wait_for("the report's letter to be kept", || {
        matches!(
            origin_report(&fixture, &id),
            Some(OriginReport::Sent { .. })
        )
    });
    let letters = report_letters(&fixture);
    assert_eq!(letters.len(), 1);
    assert!(letters[0].recipient.core_of(MACBOOK_KEY));
    assert_eq!(
        (waiting(&fixture, MACBOOK_KEY), waiting(&fixture, OTHER_KEY)),
        (1, 0)
    );
    wait_for("the sending thread to end", || {
        !fixture.runtime.lock().unwrap().missions.reporting
    });
    drop(fixture);

    let (fixture, _folder, id) = restarted_owing_a_report(&[OTHER_KEY]);
    fixture.runtime.lock().unwrap().drive_mission_reports(now);
    assert_eq!(
        origin_report(&fixture, &id),
        Some(OriginReport::Refused {
            reason: "machine_not_permitted".into()
        })
    );
    assert!(report_letters(&fixture).is_empty());
    assert_eq!(waiting(&fixture, OTHER_KEY), 0);
}

/// PRD device-connect-iroh B65 over the state folders released builds
/// wrote: a close that owes its report, saved by this build beside the
/// missions the release left, is read at the next start with every mission
/// the release had, and is still owed.
#[test]
fn a_report_owed_over_a_released_state_folder_is_still_owed_at_the_next_start() {
    use crate::mission_store::{MissionFiles, MissionStore, Restored};
    use crate::missions::OriginReport;
    use crate::node_migration::upgrade_tests::{fixtures, second_start, started};
    let folders = fixtures();
    assert!(!folders.is_empty(), "no released state folder was found");
    for folder in folders {
        let tag = folder.file_name().unwrap().to_string_lossy().into_owned();
        let state = started(&folder);
        let store = MissionStore::new(state.path());
        // A release before the folder book left one file, which the first
        // save moves into the folder.
        let restored = store.restore();
        let (released, read) = match &restored {
            Restored::Read(book) => (book.clone(), Some(book.clone())),
            Restored::Moving(book) => (book.clone(), None),
            Restored::Fresh => (Default::default(), None),
            Restored::Unreadable(reason) => panic!("{tag}: {reason}"),
        };
        let fixture = started_for_another_machine();
        let (book, id) = {
            let mut runtime = fixture.runtime.lock().unwrap();
            runtime.install_mission_store(MissionStore::new(state.path()), restored);
            let id = closed_by_the_worker(&mut runtime);
            (runtime.missions.book.clone(), id)
        };
        drop(fixture);
        assert!(released.get(&id).is_none(), "{tag}: a mission of its own");
        MissionFiles::new(store.dir().to_owned(), read.as_ref())
            .write(&book, &mut Vec::new())
            .unwrap_or_else(|refusal| panic!("{tag}: {refusal}"));

        assert_eq!(second_start(state.path()), Vec::<String>::new(), "{tag}");
        let Restored::Read(next) = store.restore() else {
            panic!("{tag}: the folder loads")
        };
        assert_eq!(
            next.get(&id)
                .and_then(|mission| mission.origin_report.clone()),
            Some(OriginReport::Owed),
            "{tag}"
        );
        for mission in &released.missions {
            assert!(next.get(&mission.id).is_some(), "{tag}: {}", mission.id);
        }
        let fixture = started_for_another_machine();
        let mut runtime = fixture.runtime.lock().unwrap();
        runtime.install_mission_store(MissionStore::new(state.path()), Restored::Read(next));
        assert_eq!(runtime.missions.reports_owed, [id], "{tag}");
    }
}

/// The project's repository read as `stored`'s, as its host answered it.
pub(super) fn read_as(stored: &str) -> GithubSnapshot {
    let mut project = GithubProjectSnapshot {
        pull_requests_read: true,
        root_path: PROJECT.into(),
        ..Default::default()
    };
    project.repository = crate::code_host::CodeHosts::STANDARD
        .repository(stored)
        .map(|(host, repository)| crate::model::RepositoryIdentity::named(host.unit(), repository));
    GithubSnapshot {
        projects: vec![project],
    }
}

/// A node's `--pr` or `--base-pr` written with another host's label, or as
/// an address of another host or repository, attaches nothing and says
/// which project's change request it expected, never what was written; the
/// project's own forms and a bare number attach, as does an event from an
/// older `hide` that sends the number alone.
#[test]
fn a_nodes_change_request_of_another_host_or_repository_is_refused_and_attaches_nothing() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Fix the bug"}),
    )
    .unwrap();
    command(&mut runtime, "sender", plan()).unwrap();
    command(&mut runtime, "sender", json!({"op": "start"})).unwrap();
    let held = |runtime: &Runtime| {
        let node = runtime
            .missions
            .book
            .get("mission-1")
            .unwrap()
            .nodes
            .iter()
            .find(|node| node.key == "fix")
            .unwrap();
        (node.prs.clone(), node.base_pr)
    };
    let node = |runtime: &mut Runtime, patch: Value| {
        command(
            runtime,
            "sender",
            json!({"op": "node", "node": "fix", "patch": patch}),
        )
        .map(|_| ())
        .map_err(|refusal| {
            let (code, detail) = crate::coordination::split_refusal(&refusal);
            (code.to_owned(), detail.map(str::to_owned))
        })
    };
    // While the project's repository is not read, only a bare number.
    assert_eq!(
        node(
            &mut runtime,
            json!({"pr": 12, "pr_place": {"host": "github"}})
        ),
        Err(("change_request_project_unknown".to_owned(), None))
    );
    node(&mut runtime, json!({"pr": 3})).unwrap();

    runtime.github = read_as("acme/app");
    for (patch, code, detail) in [
        (
            json!({"pr": 12, "pr_place": {"host": "gitlab"}}),
            "change_request_other_host",
            "GitHub",
        ),
        (
            json!({"pr": 12, "pr_place": {"host": "gitlab", "repository": "gitlab.com/acme/app"}}),
            "change_request_other_host",
            "GitHub",
        ),
        (
            json!({"pr": 12, "pr_place": {"host": "github", "repository": "github.com/acme/other"}}),
            "change_request_other_repository",
            "acme/app",
        ),
        (
            json!({"pr": 12, "base_pr": 2, "base_pr_place": {"host": "gitlab"}}),
            "change_request_other_host",
            "GitHub",
        ),
        // An Enterprise server's `acme/app` is another repository.
        (
            json!({"pr": 12, "pr_place": {"host": "github", "repository": "ghe.example/acme/app"}}),
            "change_request_other_repository",
            "acme/app",
        ),
        (
            json!({"pr": 12, "base_pr": 2, "base_pr_place": {"host": "github", "repository": "ghe.example/acme/app"}}),
            "change_request_other_repository",
            "acme/app",
        ),
    ] {
        assert_eq!(
            node(&mut runtime, patch.clone()),
            Err((code.to_owned(), Some(detail.to_owned()))),
            "{patch}"
        );
        assert_eq!(held(&runtime), (vec![3], None), "{patch}");
    }
    for patch in [
        json!({"pr": 12}),
        json!({"pr": 13, "pr_place": {"host": "github"}}),
        json!({"pr": 14, "pr_place": {"host": "github", "repository": "github.com/acme/app"}, "base_pr": 2}),
    ] {
        node(&mut runtime, patch.clone()).unwrap();
    }
    assert_eq!(held(&runtime).1, Some(2));
    assert!(
        held(&runtime).0.ends_with(&[12, 13, 14]),
        "{:?}",
        held(&runtime)
    );

    // On an Enterprise project github.com's `acme/app` is another
    // repository, and the server's own address is the project's.
    runtime.github = read_as("ghe.example/acme/app");
    for (field, place) in [("pr_place", "pr"), ("base_pr_place", "base_pr")] {
        assert_eq!(
            node(
                &mut runtime,
                json!({(place): 20, (field): {"host": "github", "repository": "github.com/acme/app"}})
            ),
            Err((
                "change_request_other_repository".to_owned(),
                Some("ghe.example/acme/app".to_owned())
            )),
            "{field}"
        );
        node(
            &mut runtime,
            json!({(place): 21, (field): {"host": "github", "repository": "ghe.example/acme/app"}}),
        )
        .unwrap();
    }

    // On a gitlab.com project `#12` is GitHub's label and `!12` its own.
    runtime.github = read_as("gitlab.com/acme/app");
    assert_eq!(
        node(
            &mut runtime,
            json!({"pr": 15, "pr_place": {"host": "github"}})
        ),
        Err((
            "change_request_other_host".to_owned(),
            Some("GitLab".to_owned())
        ))
    );
    node(
        &mut runtime,
        json!({"pr": 15, "pr_place": {"host": "gitlab"}}),
    )
    .unwrap();
    node(
        &mut runtime,
        json!({"pr": 16, "pr_place": {"host": "gitlab", "repository": "gitlab.com/acme/app"}}),
    )
    .unwrap();
}

/// Every change request a mission's node names reaches the screen with the
/// reference its project's host's unit makes, so a gitlab.com project's map
/// writes `!n` and a GitHub project's `#n`: the node's own, held in the
/// project's list or not, the one it is stacked on, an outside one and an
/// unplanned one its raise is about. The list's own reference wins while it
/// holds the change request. While the project's repository is not read none
/// is made, which a screen reads as `#n`.
#[test]
fn a_missions_change_requests_carry_their_hosts_reference() {
    use crate::missions::{Attention, AttentionReason};
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Fix the bug"}),
    )
    .unwrap();
    command(&mut runtime, "sender", outside_plan()).unwrap();
    command(&mut runtime, "sender", json!({"op": "start"})).unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "fix", "patch": {"pr": 45, "base_pr": 40}}),
    )
    .unwrap();
    let fix = runtime.missions.book.missions[0]
        .nodes
        .iter()
        .position(|node| node.key == "fix")
        .unwrap();
    runtime.missions.book.missions[0].nodes[fix].attention = Some(Attention {
        reason: AttentionReason::UnplannedPr,
        pr: Some(50),
        repo: None,
        agent: None,
        key: 1,
        since_unix_ms: 1,
        notified: false,
    });
    runtime.missions.book_edit += 1;
    let labels = |runtime: &mut Runtime| {
        runtime.missions.github_edit += 1;
        runtime.refresh_missions();
        let (fix, parser) = (node_view(runtime, "fix"), node_view(runtime, "parser"));
        let label =
            |reference: Option<crate::code_host::ChangeRequestRef>| reference.map(|one| one.label);
        [
            label(fix.pr_reference),
            label(fix.prs.last().and_then(|pr| pr.reference.clone())),
            label(fix.base_reference),
            label(parser.outside.and_then(|outside| outside.reference)),
            label(fix.attention.and_then(|attention| attention.reference)),
        ]
    };
    assert_eq!(labels(&mut runtime), [None, None, None, None, None]);
    let some = |label: &str| Some(label.to_owned());
    for (stored, expected, page) in [
        (
            "gitlab.com/acme/app",
            ["!45", "!45", "!40", "!1232", "!50"],
            "https://gitlab.com/acme/app/-/merge_requests/45",
        ),
        (
            "acme/app",
            ["#45", "#45", "#40", "#1232", "#50"],
            "https://github.com/acme/app/pull/45",
        ),
    ] {
        runtime.github = read_as(stored);
        assert_eq!(labels(&mut runtime), expected.map(some), "{stored}");
        assert_eq!(
            node_view(&runtime, "fix").pr_reference.map(|one| one.url),
            Some(page.to_owned()),
            "{stored}"
        );
        // The list's own reference is the one carried while it holds the
        // change request, whatever the unit would make.
        let mut held = pull(45, "a1", PullRequestBadge::Open, None);
        let mut listed = node_view(&runtime, "fix").pr_reference.unwrap();
        listed.url = "https://example.invalid/listed/45".into();
        held.reference = Some(listed);
        runtime.github.projects[0].pull_requests = vec![held];
        assert_eq!(labels(&mut runtime), expected.map(some), "{stored}");
        assert_eq!(
            node_view(&runtime, "fix").pr_reference.map(|one| one.url),
            Some("https://example.invalid/listed/45".to_owned()),
            "{stored}"
        );
    }
}

/// The Conductor's cells, taken as read, that tell a node is ready for its
/// merge (`crate::missions::RoundWake::Ready`).
fn ready_lines(runtime: &mut Runtime) -> Vec<String> {
    runtime
        .take_conductor_cells("mission-1")
        .into_iter()
        .map(|cell| cell.line)
        .filter(|line| line.contains(" is ready on commit "))
        .collect()
}

/// A node whose every line is met while GitHub reads its pull request
/// mergeable with no review decision, as this repository's pull requests
/// have, tells its Conductor once per head to merge it: the same head read
/// again, after a restart too, tells nothing, and a new head whose lines
/// pass again is told again.
#[test]
fn a_ready_node_with_no_review_decision_tells_its_conductor_to_merge_it_once_per_head() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    merge_owner_mission(&mut runtime, "merge", None);
    let node = crate::node::TEST_NODE;
    let now = crate::runtime::unix_milliseconds();
    runtime.drive_mission_health(now);
    let ready = ready_lines(&mut runtime);
    assert_eq!(ready.len(), 1, "{ready:?}");
    assert!(
        ready[0].starts_with(
            "PR #7 is ready on commit a1b2c3d: every line is met and nothing fails on it (mission mission-1"
        ) && ready[0].ends_with("act on it: merge it."),
        "{ready:?}"
    );
    let wake = runtime
        .missions
        .book
        .get("mission-1")
        .unwrap()
        .wakes
        .clone();
    assert!(
        wake.iter()
            .all(|wake| wake.round != Some(crate::missions::RoundWake::Ready)),
        "the news went with its reading: {wake:?}"
    );

    let stored: crate::missions::MissionBook =
        serde_json::from_value(serde_json::to_value(&runtime.missions.book).unwrap()).unwrap();
    runtime.missions.book = stored;
    let read = github(vec![pull(7, HEAD, PullRequestBadge::Open, None)], false);
    runtime.note_mission_pulls(node, &read);
    runtime.drive_mission_health(now + 1);
    assert!(ready_lines(&mut runtime).is_empty(), "told once per head");

    checkout_at(&mut runtime, HEAD_2);
    command(
        &mut runtime,
        "recipient",
        record_of("fix", "check", json!({"commit": HEAD_2})),
    )
    .unwrap();
    command(
        &mut runtime,
        "reviewer",
        record_of("fix", "review", json!({"commit": HEAD_2})),
    )
    .unwrap();
    let read = github(vec![pull(7, HEAD_2, PullRequestBadge::Open, None)], false);
    runtime.github = read.clone();
    runtime.note_mission_pulls(node, &read);
    runtime.drive_mission_health(now + 2);
    let again = ready_lines(&mut runtime);
    assert!(
        again.len() == 1 && again[0].starts_with("PR #7 is ready on commit f0e1d2c"),
        "{again:?}"
    );
}

/// The lines a Conductor reads that say nobody moves a pull request
/// (`crate::missions::RoundWake::Idle`).
fn idle_lines(runtime: &mut Runtime) -> Vec<String> {
    runtime
        .take_conductor_cells("mission-1")
        .into_iter()
        .map(|cell| cell.line)
        .filter(|line| line.contains("Nobody moves "))
        .collect()
}

/// A mission whose one pull request is ready and in no queue, with its
/// Conductor, its worker and its reviewer at rest since `now` and the ready
/// news already read.
fn standing_still(runtime: &mut Runtime, now: u64) {
    merge_owner_mission(runtime, "merge", None);
    let mut open = pull(7, HEAD, PullRequestBadge::Open, None);
    open.work.queue = crate::model::MergeQueuePlace::NotQueued;
    let read = github(vec![open], false);
    runtime.github = read.clone();
    runtime.note_mission_pulls(crate::node::TEST_NODE, &read);
    runtime.snapshot.navigator.agents = vec![
        conductor_row(),
        resting_row(runtime, "recipient"),
        resting_row(runtime, "reviewer"),
    ];
    runtime.drive_mission_health(now);
    assert_eq!(ready_lines(runtime).len(), 1, "told once that it is ready");
}

/// The operator's report of 2026-12-24: a Conductor told its pull request
/// was ready said it would hold the merge and ended its turn, with nobody at
/// work and nothing recorded, and Hide said nothing more for an hour. Ten
/// minutes after everyone came to rest it is told once what to do about it,
/// and that news asks nothing of the operator.
#[test]
fn a_merge_nobody_moves_is_told_once_to_its_resting_conductor() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    let now = crate::runtime::unix_milliseconds();
    standing_still(&mut runtime, now);
    runtime.stall_missions(now);
    assert!(!runtime.stall_missions(now + 10 * MINUTE - 1));
    assert!(idle_lines(&mut runtime).is_empty());
    assert!(runtime.stall_missions(now + 10 * MINUTE));
    let told = idle_lines(&mut runtime);
    assert!(
        told.len() == 1
            && told[0].starts_with("Nobody moves PR #7 on commit a1b2c3d")
            && told[0].contains("merge it, or take the step it still needs")
            && told[0].contains("`hide mission node fix --hold <why> --for <30m|2h>`"),
        "{told:?}"
    );
    let node = &runtime.missions.book.get("mission-1").unwrap().nodes[0];
    assert_eq!(node.attention, None, "it is no raise");
    runtime.stall_missions(now + 11 * MINUTE);
    runtime.stall_missions(now + 40 * MINUTE);
    assert!(idle_lines(&mut runtime).is_empty(), "told once per head");
}

/// A pull request list that could not be read is no move: GitHub's limit had
/// 68 of 252 reads of one project fail within hours on 2026-12-24, and each
/// started the wait again. A wait is counted on the kept answer from its
/// start, nothing is told or raised on it, and the first current one is.
#[test]
fn a_failed_read_keeps_the_time_a_merge_has_stood() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    let now = crate::runtime::unix_milliseconds();
    standing_still(&mut runtime, now);
    let stale = |runtime: &mut Runtime, stale: bool| {
        for project in &mut runtime.github.projects {
            project.status.stale = stale;
        }
    };
    stale(&mut runtime, true);
    for minute in [0, 5, 10, 11] {
        assert!(!runtime.stall_missions(now + minute * MINUTE));
    }
    assert!(
        idle_lines(&mut runtime).is_empty(),
        "nothing current says it"
    );
    stale(&mut runtime, false);
    assert!(runtime.stall_missions(now + 12 * MINUTE));
    assert_eq!(idle_lines(&mut runtime).len(), 1);

    let raised = |runtime: &Runtime| runtime.missions.book.missions[0].nodes[0].attention.clone();
    stale(&mut runtime, true);
    runtime.stall_missions(now + 61 * MINUTE);
    assert_eq!(raised(&runtime), None);
    stale(&mut runtime, false);
    runtime.stall_missions(now + 62 * MINUTE);
    assert_eq!(
        raised(&runtime).map(|attention| attention.reason),
        Some(crate::missions::AttentionReason::WaitStood)
    );
}

/// Someone at work is someone moving: while the Conductor, the worker or the
/// reviewer works nothing is told, and the ten minutes start again once the
/// last of them rests. An agent asleep or ended moves nothing.
#[test]
fn an_agent_at_work_keeps_a_merge_from_standing_idle() {
    for busy in ["sender", "recipient", "reviewer"] {
        let fixture = conducting();
        let mut runtime = fixture.runtime.lock().unwrap();
        let now = crate::runtime::unix_milliseconds();
        standing_still(&mut runtime, now);
        runtime.stall_missions(now);
        let rested = runtime.snapshot.navigator.agents.clone();
        for row in &mut runtime.snapshot.navigator.agents {
            if row.pane_id == busy {
                let working = shown_row(busy, busy, "working");
                row.turn = working.turn;
                row.activity = working.activity;
            }
        }
        runtime.drive_mission_health(now + 9 * MINUTE);
        runtime.stall_missions(now + 10 * MINUTE);
        assert!(idle_lines(&mut runtime).is_empty(), "{busy} works");
        runtime.snapshot.navigator.agents = rested;
        runtime.drive_mission_health(now + 20 * MINUTE);
        runtime.stall_missions(now + 20 * MINUTE);
        runtime.stall_missions(now + 29 * MINUTE);
        assert!(
            idle_lines(&mut runtime).is_empty(),
            "{busy} rested just now"
        );
        runtime.stall_missions(now + 30 * MINUTE);
        assert_eq!(idle_lines(&mut runtime).len(), 1, "{busy} rests");
    }
}

/// A merge its Conductor holds with a reason is told of nothing while the
/// hold lasts, the hour's stall included, and once it ends the ten minutes
/// start and it is told, though it had been told before the hold.
#[test]
fn a_held_merge_is_quiet_until_its_hold_ends() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    let now = crate::runtime::unix_milliseconds();
    standing_still(&mut runtime, now);
    runtime.stall_missions(now);
    runtime.stall_missions(now + 10 * MINUTE);
    assert_eq!(idle_lines(&mut runtime).len(), 1);
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "fix", "patch": {"hold": {"why": "after the release", "for_minutes": 120}}}),
    )
    .unwrap();
    let node = |runtime: &Runtime| runtime.missions.book.get("mission-1").unwrap().nodes[0].clone();
    let until = node(&runtime).hold.expect("held").until_unix_ms;
    for at in [until - 100 * MINUTE, until - MINUTE] {
        runtime.stall_missions(at);
    }
    assert!(idle_lines(&mut runtime).is_empty());
    assert_eq!(node(&runtime).attention, None);
    assert!(runtime.stall_missions(until));
    runtime.stall_missions(until + 10 * MINUTE - 1);
    assert!(idle_lines(&mut runtime).is_empty());
    runtime.stall_missions(until + 10 * MINUTE);
    assert_eq!(idle_lines(&mut runtime).len(), 1);
}

/// A check recorded on a node with no live checker rings the Conductor, who
/// binds one, even when it already saw an earlier cell of the node that
/// still stands.
#[test]
fn a_check_with_no_checker_rings_a_conductor_that_saw_an_earlier_cell_of_the_node() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    running_criteria_mission(&mut runtime);
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "fix", "patch": {"agent_id": "agent-2", "pr": 7}}),
    )
    .unwrap();
    let now = crate::runtime::unix_milliseconds();
    warn_stopped(&mut runtime, "fix", now, Some(now));
    runtime.take_conductor_cells("mission-1");
    assert!(runtime.status_rings_due().is_empty());
    command(&mut runtime, "recipient", record_of("fix", "c1", json!({}))).unwrap();
    command(
        &mut runtime,
        "recipient",
        record_of("fix", "check", json!({"commit": HEAD})),
    )
    .unwrap();
    let rings = runtime.status_rings_due();
    assert!(
        rings
            .iter()
            .any(|ring| ring.line.contains("no live checker holds it")),
        "{:?}",
        rings.iter().map(|ring| &ring.line).collect::<Vec<_>>()
    );
}

/// mission-177: a node ready for its merge rings its resting Conductor even
/// when the Conductor already saw an earlier cell of the node that still
/// stands, since the merge is its move now; the same head rings once.
#[test]
fn a_ready_node_rings_a_conductor_that_saw_an_earlier_cell_of_it() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    merge_owner_mission(&mut runtime, "merge", None);
    let now = crate::runtime::unix_milliseconds();
    warn_stopped(&mut runtime, "fix", now, Some(now));
    assert_eq!(runtime.take_conductor_cells("mission-1").len(), 1);
    let rings = |runtime: &mut Runtime| {
        runtime
            .status_rings_due()
            .into_iter()
            .filter(|ring| ring.line.contains(" is ready on commit "))
            .count()
    };
    assert_eq!(rings(&mut runtime), 0);
    runtime.drive_mission_health(now + 1);
    assert_eq!(rings(&mut runtime), 1);
    assert_eq!(ready_lines(&mut runtime).len(), 1);
    runtime.drive_mission_health(now + 2);
    assert_eq!(rings(&mut runtime), 0, "told once per head");
}

/// A CI that passes after a failure is recorded for its effects, no news
/// of its own: the failure's standing cell goes, the pass counts as told on
/// its head, and the Conductor is rung for nothing (no letter, no cell).
#[test]
fn a_ci_pass_after_a_failure_clears_the_failed_cell_and_rings_nothing() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    fixing_seven(&mut runtime);
    let node = crate::node::TEST_NODE;
    runtime.note_mission_pulls(node, &checked(7, "a1", PullRequestChecks::Pending, &[]));
    let failed = checked(7, "a1", PullRequestChecks::Failed, &["verify"]);
    assert_eq!(runtime.note_mission_pulls(node, &failed).len(), 1);
    let standing = runtime.take_conductor_cells("mission-1");
    assert!(
        standing.len() == 1 && !standing[0].news,
        "a failed CI stands: {standing:?}"
    );

    let passed = checked(7, "a1", PullRequestChecks::Passing, &[]);
    assert!(
        runtime.note_mission_pulls(node, &passed).is_empty(),
        "a pass writes no letter"
    );
    let mission = runtime.missions.book.get("mission-1").unwrap();
    assert!(
        mission.wakes.is_empty(),
        "the failure went with the pass: {:?}",
        mission.wakes
    );
    let fix = mission.node("fix").unwrap();
    assert_eq!(
        fix.seen(7).unwrap().ci_told,
        [
            crate::missions::CiResult::Failed,
            crate::missions::CiResult::Passed
        ],
        "the pass counts as told"
    );
    assert!(runtime.take_conductor_cells("mission-1").is_empty());
    assert!(runtime.note_mission_pulls(node, &failed).is_empty());
    assert!(runtime.note_mission_pulls(node, &passed).is_empty());
    assert_eq!(hide_letters(&runtime), 0, "Hide wrote no letter");
}

/// A node with checkers whose review passes after its CI is told ready on
/// the review's record, and in a mission that goes up to ready pull
/// requests the merge is the operator's: the Conductor starts what waits
/// on it. No review decision, where no rule asks for one, counts as
/// approved, so Hide sets the node done on the same pass.
#[test]
fn a_review_passing_after_ci_tells_the_node_ready_for_the_operators_merge() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    reviewed_fix(&mut runtime);
    command(&mut runtime, "recipient", record_of("fix", "c1", json!({}))).unwrap();
    command(
        &mut runtime,
        "recipient",
        record_of("fix", "check", json!({"commit": HEAD})),
    )
    .unwrap();
    let read = github(vec![pull(7, HEAD, PullRequestBadge::Open, None)], false);
    runtime.github = read.clone();
    runtime.note_mission_pulls(crate::node::TEST_NODE, &read);
    let now = crate::runtime::unix_milliseconds();
    runtime.drive_mission_health(now);
    assert!(
        ready_lines(&mut runtime).is_empty(),
        "CI passed with the review open: not ready"
    );

    command(
        &mut runtime,
        "reviewer",
        record_of("fix", "review", json!({"commit": HEAD})),
    )
    .unwrap();
    runtime.drive_mission_health(now + 1);
    let ready = ready_lines(&mut runtime);
    assert!(
        ready.len() == 1
            && ready[0].starts_with("PR #7 is ready on commit a1b2c3d")
            && ready[0].ends_with(
                "act on it: it is the operator's to merge, so merge nothing: start what waits on it, and report once every node is ready."
            ),
        "{ready:?}"
    );
    assert_eq!(
        node_view(&runtime, "fix").status,
        NodeStatus::Done,
        "an empty review decision counts as approved (readiness)"
    );
}

/// A node whose human gate waits on the operator is not ready, however
/// green its pull request; it is once the operator passes the gate.
#[test]
fn a_node_whose_gate_waits_is_not_ready_until_the_gate_passes() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    reached_gate(&mut runtime);
    assert!(ready_lines(&mut runtime).is_empty(), "the gate is open");
    command(
        &mut runtime,
        "sender",
        json!({"op": "gate", "node": "fix", "pass": true, "said": "OK"}),
    )
    .unwrap();
    runtime.drive_mission_health(crate::runtime::unix_milliseconds() + 1);
    assert_eq!(ready_lines(&mut runtime).len(), 1);
}

/// A book holding a `ready` round loads, carried as the event `new_head`
/// every build reads; a build that does not know the kind reads it as
/// `unknown` and words it as news to read the mission by.
#[test]
fn a_book_holding_a_ready_round_loads_and_an_unknown_kind_reads_as_news() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    merge_owner_mission(&mut runtime, "merge", None);
    runtime.drive_mission_health(crate::runtime::unix_milliseconds());
    let stored = serde_json::to_value(&runtime.missions.book).unwrap();
    let book: crate::missions::MissionBook = serde_json::from_value(stored).unwrap();
    let mission = book.get("mission-1").unwrap();
    let wake = mission
        .wakes
        .iter()
        .find(|wake| wake.round == Some(crate::missions::RoundWake::Ready))
        .expect("the ready wake is in the book")
        .clone();
    let value = serde_json::to_value(&wake).unwrap();
    assert_eq!(
        (&value["event"], &value["round"]),
        (&json!("new_head"), &json!("ready"))
    );
    let mut later = value;
    later["round"] = json!("a_kind_this_build_does_not_know");
    let later: crate::missions::PendingWake = serde_json::from_value(later).unwrap();
    assert_eq!(later.round, Some(crate::missions::RoundWake::Unknown));
    let body = crate::runtime::missions::wake_body(mission, &later);
    assert!(body.starts_with("Node fix moved"), "{body}");
}

/// A pull request that conflicts with its base is not ready, however green
/// its checks on the head it still shows: the conflict is its worker's.
/// Once the merge that resolves it has a new head whose lines and CI pass,
/// the node is ready on that head.
#[test]
fn a_conflicting_pull_request_is_not_ready_until_its_merge_commit_passes() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    merge_owner_mission(&mut runtime, "merge", None);
    let node = crate::node::TEST_NODE;
    let mut dirty = pull(7, HEAD, PullRequestBadge::Open, None);
    dirty.work.merge_state = crate::model::MergeState::Dirty;
    let read = github(vec![dirty], false);
    runtime.github = read.clone();
    runtime.note_mission_pulls(node, &read);
    let now = crate::runtime::unix_milliseconds();
    runtime.drive_mission_health(now);
    assert!(
        ready_lines(&mut runtime).is_empty(),
        "lines met and checks passing, but it conflicts"
    );

    checkout_at(&mut runtime, HEAD_2);
    command(
        &mut runtime,
        "recipient",
        record_of("fix", "check", json!({"commit": HEAD_2})),
    )
    .unwrap();
    command(
        &mut runtime,
        "reviewer",
        record_of("fix", "review", json!({"commit": HEAD_2})),
    )
    .unwrap();
    let read = github(vec![pull(7, HEAD_2, PullRequestBadge::Open, None)], false);
    runtime.github = read.clone();
    runtime.note_mission_pulls(node, &read);
    runtime.drive_mission_health(now + 1);
    let ready = ready_lines(&mut runtime);
    assert!(
        ready.len() == 1 && ready[0].starts_with("PR #7 is ready on commit f0e1d2c"),
        "{ready:?}"
    );
}

/// GitHub's read of pull request 7 at `HEAD` as `shape` makes it, noted
/// and judged.
fn read_seven(runtime: &mut Runtime, now: u64, shape: impl FnOnce(&mut PullRequestSnapshot)) {
    let mut seven = pull(7, HEAD, PullRequestBadge::Open, None);
    shape(&mut seven);
    let read = github(vec![seven], false);
    runtime.github = read.clone();
    runtime.note_mission_pulls(crate::node::TEST_NODE, &read);
    runtime.drive_mission_health(now);
}

/// A pull request whose branch rule still asks for an approval is ready
/// but for it: the Conductor of a merging mission is told to ask the
/// operator for it, and once the approval comes on the same head it is
/// told again, to merge it.
#[test]
fn a_ready_node_waiting_on_a_required_approval_tells_its_conductor_to_ask_for_it() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    merge_owner_mission(&mut runtime, "merge", None);
    let now = crate::runtime::unix_milliseconds();
    read_seven(&mut runtime, now, |pull| {
        pull.review = Some(ReviewDecision::ReviewRequired);
    });
    let ready = ready_lines(&mut runtime);
    assert!(
        ready.len() == 1
            && ready[0].starts_with(
                "PR #7 is ready on commit a1b2c3d: every line is met and nothing fails on it, but its branch rule still asks for an approval (mission mission-1"
            )
            && ready[0].ends_with("act on it: ask the operator for the approval; then merge it."),
        "{ready:?}"
    );
    read_seven(&mut runtime, now + 1, |pull| {
        pull.review = Some(ReviewDecision::ReviewRequired);
    });
    assert!(ready_lines(&mut runtime).is_empty(), "told once");

    read_seven(&mut runtime, now + 2, |pull| {
        pull.review = Some(ReviewDecision::Approved);
    });
    let approved = ready_lines(&mut runtime);
    assert!(
        approved.len() == 1
            && approved[0].contains("every line is met and nothing fails on it (mission")
            && approved[0].ends_with("act on it: merge it."),
        "{approved:?}"
    );
}

/// A draft is ready but for leaving draft: the Conductor is told to take
/// it out of draft, then merge it.
#[test]
fn a_ready_node_whose_pull_request_is_a_draft_tells_its_conductor_to_take_it_out() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    merge_owner_mission(&mut runtime, "merge", None);
    read_seven(&mut runtime, crate::runtime::unix_milliseconds(), |pull| {
        pull.is_draft = true;
    });
    let ready = ready_lines(&mut runtime);
    assert!(
        ready.len() == 1
            && ready[0].contains("nothing fails on it, but it is still a draft (mission")
            && ready[0].ends_with("act on it: take it out of draft; then merge it."),
        "{ready:?}"
    );
}

/// A project with no CI is ready on its lines alone: no checks on the
/// head is nothing failing on it.
#[test]
fn a_ready_node_of_a_project_with_no_ci_is_ready_on_its_lines() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    merge_owner_mission(&mut runtime, "merge", None);
    read_seven(&mut runtime, crate::runtime::unix_milliseconds(), |pull| {
        pull.checks = PullRequestChecks::None;
    });
    let ready = ready_lines(&mut runtime);
    assert!(
        ready.len() == 1 && ready[0].ends_with("act on it: merge it."),
        "{ready:?}"
    );
}

/// A node the operator merges in a mission that merges the rest is the
/// operator's to merge, and the Conductor goes on with the others: no
/// report owed, which is scope `pr`'s.
#[test]
fn a_ready_node_the_operator_merges_in_a_merging_mission_asks_for_no_report() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    merge_owner_mission(&mut runtime, "merge", Some("DB 변경"));
    runtime.drive_mission_health(crate::runtime::unix_milliseconds());
    let ready = ready_lines(&mut runtime);
    assert!(
        ready.len() == 1
            && ready[0].ends_with(
                "act on it: it is the operator's to merge, so merge nothing: start what waits on it."
            ),
        "{ready:?}"
    );
}

/// In a mission that goes up to ready pull requests, a node whose branch
/// rule still asks for an approval is not done, and its Conductor is told
/// it is ready but for the approval, to ask the operator for it.
#[test]
fn a_scope_pr_node_waiting_on_a_required_approval_is_not_done_but_told_ready() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    merge_owner_mission(&mut runtime, "pr", None);
    read_seven(&mut runtime, crate::runtime::unix_milliseconds(), |pull| {
        pull.review = Some(ReviewDecision::ReviewRequired);
    });
    assert_eq!(node_view(&runtime, "fix").status, NodeStatus::Working);
    let ready = ready_lines(&mut runtime);
    assert!(
        ready.len() == 1
            && ready[0].contains("but its branch rule still asks for an approval (mission")
            && ready[0].ends_with(
                "act on it: ask the operator for the approval; then it is the operator's to merge, so merge nothing: start what waits on it, and report once every node is ready."
            ),
        "{ready:?}"
    );
}

/// Who first hears of a mission's safety net (mission-144 D1): the seat that
/// started the Conductor, as the coordination ledger records it.
#[derive(Clone, Copy, Debug)]
enum Starter {
    /// The operator started it in a pane: no parent, no origin.
    Operator,
    /// A pane agent spawned it with `--parent`.
    Parent,
    /// A pane agent started it with `--beside`: no parent, the agent its
    /// origin.
    Beside,
    /// A Hide Bot thread handed it off: no parent, the thread its origin.
    Thread,
    /// Its parent's registration ended with no agent after it.
    Ended,
    /// A pane agent spawned it with `--parent`, and a Hide Bot thread is its
    /// origin too: the parent hears first.
    Both,
    /// A fork of a pane agent's session: its origin is the source it was
    /// forked from, which asked nothing.
    Fork,
}

use crate::missions::OperatorAction;

const NET_MINUTE: u64 = 60_000;

/// A registration of `actor` under `id`.
fn net_registration(id: &str, actor: &Actor) -> crate::coordination::AgentRecord {
    crate::coordination::AgentRecord {
        id: id.into(),
        name: Some(actor.name.clone()),
        machine: crate::node::TEST_NODE.into(),
        host_scope: crate::node::TEST_NODE.into(),
        native_machine: crate::node::TEST_NODE.into(),
        session: id.into(),
        instance: "i".into(),
        terminal_id: None,
        pane: actor.pane_id.clone(),
        parent: None,
        origin: None,
        project: None,
        actor: actor.clone(),
        ended: false,
        ended_explicitly: false,
        forked: false,
        successor: None,
        end: None,
        said_at: None,
        child_turn: None,
    }
}

/// mission-1 running, its Conductor at rest since 40 minutes ago with the
/// node `cause` raised as long, and the Conductor's registration started by
/// `starter`; the seat's registration id when it has one.
fn net_standing(runtime: &mut Runtime, starter: Starter) -> Option<String> {
    use crate::missions::AttentionReason;
    runtime.snapshot.navigator.agents = vec![conductor_row()];
    running(runtime);
    let now = crate::runtime::unix_milliseconds();
    let then = now - 40 * NET_MINUTE;
    runtime.drive_mission_health(then);
    let mission = runtime.missions.book.get_mut("mission-1").unwrap();
    assert!(
        !crate::runtime::mission_health::raise(
            mission,
            "cause",
            AttentionReason::PrClosed,
            None,
            then
        )
        .is_empty()
    );
    runtime.save_missions();
    let mut conductor = net_registration(
        "agent-1",
        &runtime
            .missions
            .book
            .get("mission-1")
            .unwrap()
            .conductor
            .actor,
    );
    let recipient = runtime.delivery_observations["recipient"].actor.clone();
    let mut agents = Vec::new();
    let seat = match starter {
        Starter::Operator => None,
        Starter::Parent | Starter::Beside | Starter::Ended | Starter::Fork => {
            let mut parent = net_registration("agent-2", &recipient);
            parent.ended = matches!(starter, Starter::Ended);
            agents.push(parent);
            Some("agent-2".to_owned())
        }
        Starter::Both => {
            agents.push(net_registration("agent-2", &recipient));
            runtime.start_test_desk();
            let thread = runtime.test_new_thread();
            agents.push(net_registration(
                "agent-3",
                &Actor::desk_thread(thread, crate::node::TEST_NODE),
            ));
            conductor.origin = Some("agent-3".into());
            Some("agent-2".to_owned())
        }
        Starter::Thread => {
            runtime.start_test_desk();
            let thread = runtime.test_new_thread();
            agents.push(net_registration(
                "agent-3",
                &Actor::desk_thread(thread, crate::node::TEST_NODE),
            ));
            Some("agent-3".to_owned())
        }
    };
    match starter {
        Starter::Parent | Starter::Ended | Starter::Both => conductor.parent = seat.clone(),
        Starter::Beside | Starter::Thread => conductor.origin = seat.clone(),
        Starter::Fork => {
            conductor.origin = seat.clone();
            conductor.forked = true;
        }
        Starter::Operator => {}
    }
    agents.insert(0, conductor);
    let ledger = crate::delivery::ledger::Ledger {
        version: 1,
        next_id: 4,
        agents,
        ..Default::default()
    };
    runtime.hide_started = crate::coordination::started::hide_started(&ledger);
    runtime.delivery_ledger = Ok(Arc::new(ledger));
    seat.filter(|_| !matches!(starter, Starter::Ended | Starter::Fork))
}

fn net_view(runtime: &Runtime) -> Option<crate::runtime::missions::SafetyNetView> {
    runtime.mission_view_of("mission-1").unwrap().safety_net
}

fn net_asks(runtime: &Runtime) -> bool {
    runtime
        .mission_view_of("mission-1")
        .unwrap()
        .asks
        .iter()
        .any(|ask| ask.kind == crate::runtime::mission_asks::MissionAskKind::SafetyNet)
}

fn net_parent(runtime: &Runtime) -> Option<crate::missions::NetParent> {
    runtime
        .missions
        .book
        .get("mission-1")
        .unwrap()
        .net_parent
        .clone()
}

/// Moves the parent's notice `minutes` back: when it was owed, and when
/// its letter was kept if it was.
fn told_minutes_ago(runtime: &mut Runtime, minutes: u64) {
    let then = crate::runtime::unix_milliseconds() - minutes * NET_MINUTE;
    let told = runtime
        .missions
        .book
        .get_mut("mission-1")
        .unwrap()
        .net_parent
        .as_mut()
        .unwrap();
    told.told_at_unix_ms = then;
    if let crate::missions::NetLetter::Sent { at_unix_ms, .. } = &mut told.letter {
        *at_unix_ms = then;
    }
}

/// The mission's Conductor present and at rest since `minutes` ago, as the
/// health pass that first saw it would have kept it.
fn rested_minutes_ago(runtime: &mut Runtime, minutes: u64) {
    let rested = crate::runtime::unix_milliseconds() - minutes * NET_MINUTE;
    runtime
        .missions
        .conductor_seen
        .insert("mission-1".into(), rested);
    runtime
        .missions
        .conductor_rest_seen
        .insert("mission-1".into(), rested);
}

/// mission-144 D1, D2, D3: once the net stands, a Conductor's `--parent`
/// agent, the pane agent that started it `--beside`, and the Hide Bot
/// thread that handed it off each get one notice and the operator no card
/// (a parent before an origin, when the registration names both);
/// the operator's card stands once the net still stands 20 minutes after
/// that notice, naming the parent told first, and the parent is not told
/// again in the episode.
#[test]
fn a_conductors_parent_hears_of_its_safety_net_first_and_the_operator_twenty_minutes_later() {
    for starter in [
        Starter::Parent,
        Starter::Beside,
        Starter::Thread,
        Starter::Both,
    ] {
        let fixture = conducting();
        let mut runtime = fixture.runtime.lock().unwrap();
        let seat = net_standing(&mut runtime, starter).unwrap();
        let now = crate::runtime::unix_milliseconds();
        assert_eq!(net_view(&runtime), None, "{starter:?}: the parent's turn");
        assert!(!net_asks(&runtime), "{starter:?}");
        assert!(runtime.drive_safety_net_parents(now), "{starter:?}");
        let told = net_parent(&runtime).expect("the parent is told");
        assert_eq!(
            (told.agent_id.as_str(), told.told_at_unix_ms, &told.letter),
            (seat.as_str(), now, &crate::missions::NetLetter::Owed),
            "{starter:?}"
        );
        assert_eq!(told.thread.is_some(), matches!(starter, Starter::Thread));
        assert!(
            !runtime.drive_safety_net_parents(now + NET_MINUTE),
            "{starter:?}: told once"
        );
        assert!(runtime.settle_net_letter("mission-1", now, Ok("letter-9".into()), now));
        assert_eq!(net_view(&runtime), None, "{starter:?}: 0 minutes after");
        told_minutes_ago(&mut runtime, 19);
        assert_eq!(net_view(&runtime), None, "{starter:?}: 19 minutes after");
        told_minutes_ago(&mut runtime, 21);
        let card = net_view(&runtime).expect("the operator's card");
        let parent = card.parent_told.expect("the parent told first");
        assert_eq!(parent.agent_id, seat, "{starter:?}");
        assert_eq!(card.choices, [OperatorAction::HandBack]);
        assert!(net_asks(&runtime), "{starter:?}");
        let told = net_parent(&runtime).unwrap().told_at_unix_ms;
        assert!(!runtime.drive_safety_net_parents(now));
        assert_eq!(net_parent(&runtime).unwrap().told_at_unix_ms, told);
    }
}

/// mission-144 D1: a Conductor the operator started, one whose parent
/// ended, a fork (whose origin is the session it was forked from) and one
/// whose parent's letter was refused reach the operator at 20 minutes as
/// before, with no parent named.
#[test]
fn a_conductor_with_no_parent_or_an_unreachable_one_reaches_the_operator_at_twenty_minutes() {
    for starter in [Starter::Operator, Starter::Ended, Starter::Fork] {
        let fixture = conducting();
        let mut runtime = fixture.runtime.lock().unwrap();
        assert_eq!(net_standing(&mut runtime, starter), None);
        let now = crate::runtime::unix_milliseconds();
        let card = net_view(&runtime).expect("the operator's card at once");
        assert_eq!(card.parent_told, None, "{starter:?}");
        assert!(net_asks(&runtime));
        assert!(!runtime.drive_safety_net_parents(now), "{starter:?}");
        assert_eq!(net_parent(&runtime), None, "{starter:?}");
    }
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    net_standing(&mut runtime, Starter::Parent);
    let now = crate::runtime::unix_milliseconds();
    runtime.drive_safety_net_parents(now);
    assert_eq!(net_view(&runtime), None);
    runtime.settle_net_letter("mission-1", now, Err("target_unavailable".into()), now);
    let card = net_view(&runtime).expect("a refused letter asks the operator at once");
    assert_eq!(card.parent_told, None);
}

/// mission-144 D2, D4: the operator's hand-back keeps every raise, tells the
/// Conductor in one cell of its own episode which nodes and which parent
/// was told first, and starts the net's 20 minutes again, so the card
/// leaves at once; a stale press is refused; after the Conductor rests 20
/// minutes more the card is the operator's again, the parent not told twice.
#[test]
fn a_hand_back_keeps_the_raises_and_the_card_comes_back_after_another_rest() {
    use crate::runtime::mission_health::MissionAttentionPayload;
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    net_standing(&mut runtime, Starter::Parent);
    let now = crate::runtime::unix_milliseconds();
    runtime.drive_safety_net_parents(now);
    runtime.settle_net_letter("mission-1", now, Ok("letter-9".into()), now);
    told_minutes_ago(&mut runtime, 21);
    let card = net_view(&runtime).unwrap();
    let back = |since| MissionAttentionPayload {
        mission: "mission-1".into(),
        node: String::new(),
        action: OperatorAction::HandBack,
        since_unix_ms: Some(since),
    };
    assert_eq!(
        runtime
            .mission_attention_act(&back(card.since_unix_ms - 1), now)
            .unwrap_err(),
        "mission_attention_moved"
    );
    let seq = runtime.missions.book.get("mission-1").unwrap().wake_seq;
    assert!(
        runtime
            .mission_attention_act(&back(card.since_unix_ms), now)
            .unwrap()
    );
    let mission = runtime.missions.book.get("mission-1").unwrap();
    assert!(
        mission.node("cause").unwrap().attention.is_some(),
        "every raise stands"
    );
    let wake = mission
        .wakes
        .iter()
        .find(|wake| wake.action == Some(OperatorAction::HandBack))
        .expect("the Conductor is told");
    assert_eq!(wake.seq, seq + 1);
    assert_eq!(wake.opened_seq, Some(wake.seq), "its own episode rings");
    let handed = wake.handed_back.clone().unwrap();
    assert_eq!(handed.nodes, ["cause"]);
    assert_eq!(handed.parent.as_deref(), Some("recipient"));
    let unit = runtime.mission_unit(mission);
    let words = crate::runtime::missions::wake_words(mission, wake, &|_| unit);
    assert!(words.contains("node cause") && words.contains("recipient was told first"));
    assert_eq!(net_view(&runtime), None, "the card leaves at once");
    assert_eq!(
        runtime
            .mission_attention_act(&back(card.since_unix_ms), now)
            .unwrap_err(),
        "mission_attention_moved",
        "a second press on the card that left"
    );
    // The Conductor rests 21 minutes with the raise still standing.
    let rested = now - 21 * NET_MINUTE;
    runtime
        .missions
        .conductor_seen
        .insert("mission-1".into(), rested);
    runtime
        .missions
        .conductor_rest_seen
        .insert("mission-1".into(), rested);
    let card = net_view(&runtime).expect("the operator's again");
    assert_eq!(card.since_unix_ms, rested);
    assert!(card.parent_told.is_some());
    assert!(!runtime.drive_safety_net_parents(now), "told once");
}

/// mission-144 D4: `다시 진행` and `이 단계 빼기` on the card's rows clear a
/// node in one press, on a raise and on a held cell alike, and the
/// Conductor is told; a stopped worker's cell is lifted with its warning,
/// a round limit's with a fresh round budget; a row that moved is refused.
#[test]
fn the_cards_row_choices_clear_a_raise_and_a_held_cell_in_one_press() {
    use crate::mission_health::{CellReason, HeldReason};
    use crate::missions::{NodeStatus, WarningKind};
    use crate::runtime::mission_health::MissionAttentionPayload;
    let press = |runtime: &mut Runtime, node: &str, action, since| {
        let now = crate::runtime::unix_milliseconds();
        runtime.mission_attention_act(
            &MissionAttentionPayload {
                mission: "mission-1".into(),
                node: node.into(),
                action,
                since_unix_ms: Some(since),
            },
            now,
        )
    };
    let rows = |runtime: &Runtime| {
        net_view(runtime)
            .map(|net| {
                net.nodes
                    .into_iter()
                    .map(|node| (node.key, node.reason, node.since_unix_ms, node.choices))
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default()
    };
    let resolved = |runtime: &Runtime, node: &str| {
        runtime
            .missions
            .book
            .get("mission-1")
            .unwrap()
            .wakes
            .iter()
            .filter(|wake| wake.node == node && wake.event == WakeEvent::Resolved)
            .count()
    };
    for action in [OperatorAction::Resume, OperatorAction::Drop] {
        let fixture = conducting();
        let mut runtime = fixture.runtime.lock().unwrap();
        net_standing(&mut runtime, Starter::Operator);
        let now = crate::runtime::unix_milliseconds();
        let stopped = now - 30 * NET_MINUTE;
        warn_stopped(&mut runtime, "fix", stopped, Some(stopped));
        let held = rows(&runtime);
        assert_eq!(held.len(), 2, "{held:?}");
        let (_, reason, since, choices) = held[1].clone();
        assert_eq!(
            (reason, since),
            (HeldReason::Cell(CellReason::WarningStopped), stopped)
        );
        assert_eq!(choices, [OperatorAction::Resume, OperatorAction::Drop]);
        assert_eq!(
            press(&mut runtime, "fix", action, since - 1).unwrap_err(),
            "mission_attention_moved"
        );
        assert!(press(&mut runtime, "fix", action, since).unwrap());
        assert_eq!(rows(&runtime).len(), 1, "{action:?}: one press clears it");
        assert_eq!(resolved(&runtime, "fix"), 1, "{action:?}");
        let fix = runtime
            .missions
            .book
            .get("mission-1")
            .unwrap()
            .node("fix")
            .unwrap();
        match action {
            OperatorAction::Resume => assert!(
                fix.warnings
                    .iter()
                    .all(|warning| warning.kind != WarningKind::Stopped)
            ),
            _ => assert_eq!(fix.status, NodeStatus::Dropped),
        }
        assert_eq!(
            press(&mut runtime, "fix", action, since).unwrap_err(),
            "mission_attention_moved",
            "{action:?}: the row left"
        );
        // The raise's row, by its held time.
        let (_, _, since, choices) = rows(&runtime)[0].clone();
        assert!(choices.contains(&action));
        assert!(press(&mut runtime, "cause", action, since).unwrap());
        assert!(rows(&runtime).is_empty(), "{action:?}");
        assert_eq!(resolved(&runtime, "cause"), 1);
    }
    // A round limit's cell: 다시 진행 gives a fresh budget.
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    net_standing(&mut runtime, Starter::Operator);
    let now = crate::runtime::unix_milliseconds();
    let since = now - 30 * NET_MINUTE;
    {
        let mission = runtime.missions.book.get_mut("mission-1").unwrap();
        let limit = crate::mission_health::review_limit(mission);
        let fix = mission
            .nodes
            .iter_mut()
            .find(|node| node.key == "fix")
            .unwrap();
        fix.status = NodeStatus::Working;
        let review = crate::mission_criteria::Criterion {
            state: crate::mission_criteria::CriterionState::Fail,
            rounds: limit,
            ..crate::mission_criteria::Criterion::new(
                "review",
                crate::mission_criteria::CriterionKind::Review,
            )
        };
        fix.criteria.push(review);
        fix.warnings.push(crate::missions::NodeWarning {
            kind: WarningKind::ReviewFails,
            from_unix_ms: since,
            since_unix_ms: since,
            told_unix_ms: Some(since),
            cause: None,
        });
    }
    runtime.save_missions();
    let held = rows(&runtime);
    let (_, reason, since, _) = held
        .iter()
        .find(|row| row.0 == "fix")
        .cloned()
        .expect("held at its round limit");
    assert_eq!(reason, HeldReason::Cell(CellReason::WarningReviewFails));
    assert!(press(&mut runtime, "fix", OperatorAction::Resume, since).unwrap());
    let mission = runtime.missions.book.get("mission-1").unwrap();
    let fix = mission.node("fix").unwrap();
    assert_eq!(
        fix.round_hold(crate::mission_health::review_limit(mission)),
        None,
        "a fresh round budget"
    );
    assert!(rows(&runtime).iter().all(|row| row.0 != "fix"));
}

/// mission-144 D3: the parent's notice is one `report` letter in the ledger
/// itself, from Hide's `hide:safety-net` identity to the agent that spawned
/// the Conductor, naming the mission, the Conductor and how to wake it; the
/// notice is kept as sent, and a second drive sends nothing.
#[test]
fn the_parents_notice_is_one_report_letter_in_the_ledger_from_hide() {
    use crate::delivery::store;
    let root = tempfile::tempdir().unwrap();
    let (runtime, _, _, path) = fixture(root.path());
    let (conductor_id, parent_id) = {
        let mut guard = runtime.lock().unwrap();
        guard
            .worktree_catalog
            .projects
            .push(crate::model::ProjectWorktreesSnapshot {
                root_path: PROJECT.into(),
                ..Default::default()
            });
        // Both panes as their hooks name them: by their native sessions.
        let digest = |native: &str| crate::engine::tokens::session_digest(native).unwrap();
        let observed: SessionSnapshotPayload = serde_json::from_value(json!({"agents":[
            {"id":"sender","pane_id":"sender","agent":"codex","agent_status":"idle","state_change_seq":2,"lineage_session":digest("sender-native")},
            {"id":"recipient","pane_id":"recipient","agent":"codex","agent_status":"idle","state_change_seq":2,"lineage_session":digest("recipient-native")},
        ]}))
        .unwrap();
        guard.observe_delivery_laid(crate::node::TEST_NODE, &observed, None, None);
        let sender = guard.delivery_observations["sender"].actor.clone();
        let recipient = guard.delivery_observations["recipient"].actor.clone();
        let mut state = crate::delivery::ledger::Ledger {
            version: 1,
            next_id: 1,
            ..Default::default()
        };
        let mut register = |actor: &Actor, parent: Option<&str>| {
            crate::coordination::apply(
                &mut state,
                &recipient,
                &crate::coordination::Mutation::Register {
                    record: crate::coordination::AgentRecord {
                        id: String::new(),
                        session: format!("{}-native", actor.pane_id),
                        parent: parent.map(str::to_owned),
                        ..net_registration("", actor)
                    },
                    check: false,
                },
                1,
            )
            .unwrap()["id"]
                .as_str()
                .unwrap()
                .to_owned()
        };
        let parent_id = register(&recipient, None);
        let conductor_id = register(&sender, Some(&parent_id));
        store::save(&path, &state).unwrap();
        guard.publish_delivery(Arc::new(store::load(&path).unwrap()), false);
        (conductor_id, parent_id)
    };
    let (_worker, client) = Worker::spawn(
        Arc::downgrade(&runtime),
        ChangeNotifier::noop(),
        path.clone(),
    )
    .unwrap();
    let now = {
        let mut guard = runtime.lock().unwrap();
        guard.install_delivery_client(client);
        guard.install_worker_context(Arc::downgrade(&runtime), ChangeNotifier::noop());
        let ledger = guard.delivery_state().unwrap();
        net_standing(&mut guard, Starter::Operator);
        guard.delivery_ledger = Ok(ledger);
        guard.hide_started =
            crate::coordination::started::hide_started(&guard.delivery_state().unwrap());
        guard
            .missions
            .book
            .get_mut("mission-1")
            .unwrap()
            .conductor
            .agent_id = Some(conductor_id.clone());
        let now = crate::runtime::unix_milliseconds();
        assert!(guard.drive_safety_net_parents(now));
        assert_eq!(net_parent(&guard).unwrap().agent_id, parent_id);
        now
    };
    super::wait_for("the letter to the parent is settled", || {
        net_parent(&runtime.lock().unwrap()).unwrap().letter != crate::missions::NetLetter::Owed
    });
    let letter = net_parent(&runtime.lock().unwrap()).unwrap().letter;
    let crate::missions::NetLetter::Sent { letter, .. } = letter else {
        panic!("sent, not {letter:?}");
    };
    let ledger = store::load(&path).unwrap();
    let from_hide: Vec<_> = ledger
        .letters
        .iter()
        .filter(|kept| kept.sender.pane_id == "hide:safety-net")
        .collect();
    assert_eq!(from_hide.len(), 1);
    let kept = from_hide[0];
    assert_eq!(kept.id, letter);
    assert_eq!(kept.kind, "report");
    assert_eq!(kept.intent, format!("safety-net:mission-1:{now}"));
    assert_eq!(kept.recipient.pane_id, "recipient");
    // A report rings an awake recipient, wakes a sleeping one and owes no
    // answer.
    assert!(kept.rings() && !kept.waiting_answer && kept.wakes_a_sleeper());
    assert!(
        kept.body
            .contains(&format!("hide letter send {conductor_id} --kind request")),
        "{}",
        kept.body
    );
    assert!(kept.body.contains("mission-1") && kept.body.contains("node cause"));
    // The core stopped after the ledger kept the letter and before the
    // notice was saved as sent, and the held facts moved since: the resend
    // carries the words and the recipient the notice was written for, and
    // converges on the same letter.
    {
        let mut guard = runtime.lock().unwrap();
        assert!(!guard.drive_safety_net_parents(now + 60_000));
        guard
            .missions
            .book
            .get_mut("mission-1")
            .unwrap()
            .net_parent
            .as_mut()
            .unwrap()
            .letter = crate::missions::NetLetter::Owed;
        let mission = guard.missions.book.get_mut("mission-1").unwrap();
        assert!(
            !crate::runtime::mission_health::raise(
                mission,
                "fix",
                crate::missions::AttentionReason::PrClosed,
                None,
                now
            )
            .is_empty()
        );
        net_restart(&mut guard);
        rested_minutes_ago(&mut guard, 40);
        guard.drive_safety_net_parents(now + 120_000);
    }
    super::wait_for("the resend is settled", || {
        net_parent(&runtime.lock().unwrap()).unwrap().letter != crate::missions::NetLetter::Owed
    });
    assert!(
        matches!(
            net_parent(&runtime.lock().unwrap()).unwrap().letter,
            crate::missions::NetLetter::Sent { letter: ref again, .. } if *again == letter
        ),
        "the same letter"
    );
    let ledger = store::load(&path).unwrap();
    assert_eq!(
        ledger
            .letters
            .iter()
            .filter(|kept| kept.sender.pane_id == "hide:safety-net")
            .count(),
        1,
        "one letter however often it is sent"
    );
}

/// mission-144 D2: the episode's notice ends with the mission's close and
/// with the operator's put-away, and a parent that ended after it was told
/// strands nothing: the operator's card comes 20 minutes after the notice.
#[test]
fn the_parents_notice_ends_with_the_close_or_a_put_away_and_an_ended_parent_strands_nothing() {
    for end in ["close", "put_away", "parent_ended"] {
        let fixture = conducting();
        let mut runtime = fixture.runtime.lock().unwrap();
        net_standing(&mut runtime, Starter::Parent);
        let now = crate::runtime::unix_milliseconds();
        runtime.drive_safety_net_parents(now);
        runtime.settle_net_letter("mission-1", now, Ok("letter-9".into()), now);
        assert!(net_parent(&runtime).is_some(), "{end}");
        match end {
            "close" => {
                command(
                    &mut runtime,
                    "sender",
                    json!({"op": "close", "end": "cancelled"}),
                )
                .unwrap();
                runtime.drive_safety_net_parents(now);
                assert_eq!(net_parent(&runtime), None, "{end}");
            }
            "put_away" => {
                told_minutes_ago(&mut runtime, 21);
                runtime.snapshot_delta_payload(0);
                assert!(runtime.mission_put_away_event("mission-1"), "{end}");
                assert_eq!(net_parent(&runtime), None, "{end}");
                // What was put away tells the parent nothing again, after a
                // restart too.
                assert!(!runtime.drive_safety_net_parents(now + 60_000));
                net_restart(&mut runtime);
                rested_minutes_ago(&mut runtime, 40);
                assert!(!runtime.drive_safety_net_parents(now + 120_000));
                assert_eq!(net_parent(&runtime), None, "{end}: after a restart");
                // A raise after the put-away begins the next episode.
                let later = crate::runtime::unix_milliseconds() + 1;
                let mission = runtime.missions.book.get_mut("mission-1").unwrap();
                assert!(
                    !crate::runtime::mission_health::raise(
                        mission,
                        "fix",
                        crate::missions::AttentionReason::PrClosed,
                        None,
                        later
                    )
                    .is_empty()
                );
                runtime.save_missions();
                assert!(runtime.drive_safety_net_parents(later));
                assert_eq!(net_parent(&runtime).unwrap().told_at_unix_ms, later);
            }
            _ => {
                let mut ledger = (*runtime.delivery_state().unwrap()).clone();
                ledger
                    .agents
                    .iter_mut()
                    .find(|record| record.id == "agent-2")
                    .unwrap()
                    .ended = true;
                runtime.delivery_ledger = Ok(Arc::new(ledger));
                assert_eq!(net_view(&runtime), None, "{end}: still the parent's time");
                told_minutes_ago(&mut runtime, 21);
                let card = net_view(&runtime).expect("the operator's card");
                assert_eq!(card.parent_told.unwrap().agent_id, "agent-2");
            }
        }
    }
}

/// The core started again over the same book: every mission read back from
/// its saved encoding, and what the runtime keeps in memory only (when the
/// Conductor was seen arrive and rest, a send on its way) gone, as at a
/// start, so the net's own 20 minutes count again from the health pass
/// that sees the Conductor again.
fn net_restart(runtime: &mut Runtime) {
    for mission in &mut runtime.missions.book.missions {
        let bytes = crate::missions::encode_mission(mission).unwrap();
        *mission = crate::missions::decode(&bytes)
            .unwrap()
            .book
            .missions
            .remove(0);
    }
    runtime.missions.net_sending = false;
    runtime.missions.conductor_seen.clear();
    runtime.missions.conductor_rest_seen.clear();
}

/// mission-144 D2 (once per episode, review rounds 1 and 2): a notice kept
/// as sent and read back after a restart tells the parent nothing more. A
/// start forgets when the Conductor was seen arrive and rest, so the net's
/// own 20 minutes count again from the pass that sees it again (the core's
/// standing policy for every clock of the net), and the operator's card
/// stands once both those 20 minutes and 20 minutes since the letter was
/// kept have passed.
#[test]
fn a_sent_notice_read_back_after_a_restart_tells_the_parent_once_and_the_card_waits_for_both_clocks()
 {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    net_standing(&mut runtime, Starter::Parent);
    let now = crate::runtime::unix_milliseconds();
    runtime.drive_safety_net_parents(now);
    runtime.settle_net_letter("mission-1", now, Ok("letter-9".into()), now);
    told_minutes_ago(&mut runtime, 15);
    let told = net_parent(&runtime).unwrap();
    net_restart(&mut runtime);
    assert_eq!(
        net_parent(&runtime),
        Some(told.clone()),
        "read back as kept"
    );
    // The pass after the start sees the Conductor again, at rest.
    runtime.drive_mission_health(now);
    assert!(!runtime.drive_safety_net_parents(now), "told once");
    assert_eq!(net_view(&runtime), None, "the net counts again from now");
    told_minutes_ago(&mut runtime, 30);
    assert_eq!(
        net_view(&runtime),
        None,
        "30 minutes after the letter, but not 20 since the start"
    );
    rested_minutes_ago(&mut runtime, 21);
    let card = net_view(&runtime).expect("both clocks passed");
    assert_eq!(card.parent_told.unwrap().agent_id, told.agent_id);
    assert!(net_asks(&runtime));
    assert!(!runtime.drive_safety_net_parents(now), "still told once");
}

/// mission-144 D2 (review round 2): the operator's 20 minutes count from
/// when the parent's letter was kept, never from when it was owed: an owed
/// letter is no notice, so a slow or stuck send holds the card back, and
/// one still owed 20 minutes after it was owed counts as refused, so the
/// card stands then with no parent named and nothing strands.
#[test]
fn the_cards_twenty_minutes_count_from_the_letter_kept_and_an_owed_one_counts_as_refused() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    net_standing(&mut runtime, Starter::Parent);
    let now = crate::runtime::unix_milliseconds();
    // Owed 19 minutes ago and not sent: no card yet.
    runtime.drive_safety_net_parents(now - 19 * NET_MINUTE);
    assert!(matches!(
        net_parent(&runtime).unwrap().letter,
        crate::missions::NetLetter::Owed
    ));
    assert_eq!(net_view(&runtime), None, "owed 19 minutes");
    told_minutes_ago(&mut runtime, 21);
    let card = net_view(&runtime).expect("still owed 21 minutes: refused");
    assert_eq!(card.parent_told, None, "no parent was told");
    // The same letter kept 10 minutes ago, 25 minutes after it was owed:
    // 20 minutes count from the kept letter.
    told_minutes_ago(&mut runtime, 25);
    let owed = net_parent(&runtime).unwrap().told_at_unix_ms;
    assert!(runtime.settle_net_letter(
        "mission-1",
        owed,
        Ok("letter-9".into()),
        now - 10 * NET_MINUTE
    ));
    assert_eq!(net_view(&runtime), None, "10 minutes after the letter");
    assert_eq!(
        runtime.mission_view_of("mission-1").unwrap().safety_net,
        None
    );
    let mission = runtime.missions.book.get_mut("mission-1").unwrap();
    if let Some(crate::missions::NetParent {
        letter: crate::missions::NetLetter::Sent { at_unix_ms, .. },
        ..
    }) = &mut mission.net_parent
    {
        *at_unix_ms = now - 21 * NET_MINUTE;
    }
    let card = net_view(&runtime).expect("20 minutes after the letter");
    assert_eq!(
        card.parent_told.unwrap().told_at_unix_ms,
        now - 21 * NET_MINUTE,
        "the card says when the letter was kept"
    );
}

/// mission-144 D2 (review round 3), in time order: a notice owed 21
/// minutes has put the card up with no parent named; its letter kept only
/// then leaves the notice refused and the card standing, after a restart
/// too; and a pass that finds a notice owed that long settles it refused
/// rather than sending it late.
#[test]
fn a_notice_owed_twenty_minutes_stays_refused_and_a_late_letter_never_takes_the_card_back() {
    use crate::missions::{NetLetter, NetParent};
    let now = crate::runtime::unix_milliseconds();
    let owed = now - 21 * NET_MINUTE;
    // A notice owed 21 minutes ago whose send is still on its way.
    let owing = |runtime: &mut Runtime| {
        runtime
            .missions
            .book
            .get_mut("mission-1")
            .unwrap()
            .net_parent = Some(NetParent {
            agent_id: "agent-2".into(),
            name: "recipient".into(),
            thread: None,
            told_at_unix_ms: owed,
            body: "The Conductor you started has rested.".into(),
            letter: NetLetter::Owed,
        });
    };
    let expired = |runtime: &Runtime| {
        matches!(
            net_parent(runtime).unwrap().letter,
            NetLetter::Refused { ref reason } if reason == "expired"
        )
    };
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    net_standing(&mut runtime, Starter::Parent);
    owing(&mut runtime);
    runtime.missions.net_sending = true;
    let card = net_view(&runtime).expect("owed 21 minutes: the operator's");
    assert_eq!(card.parent_told, None);
    // Its letter is kept only now.
    assert!(runtime.settle_net_letter("mission-1", owed, Ok("letter-9".into()), now));
    assert!(expired(&runtime), "a late letter leaves the notice refused");
    assert!(net_view(&runtime).is_some(), "the card stays");
    net_restart(&mut runtime);
    rested_minutes_ago(&mut runtime, 40);
    assert!(net_view(&runtime).is_some(), "after a restart too");
    assert!(!runtime.drive_safety_net_parents(now), "no second notice");
    assert!(expired(&runtime));

    // A pass that finds one owed that long settles it, sending nothing.
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    net_standing(&mut runtime, Starter::Parent);
    owing(&mut runtime);
    runtime.drive_safety_net_parents(now);
    assert!(expired(&runtime), "settled refused by the pass");
    assert!(net_view(&runtime).is_some());
}

/// mission-144 D4 and the Conductor's ruling of review round 1: a raise row
/// on the net's card names its raise by the raise's own time, as the node's
/// panel does, so after a hand-back its `resume` stands on the unchanged
/// raise; a `drop` that raise does not offer is refused; a press naming a
/// time no raise has (a wrong one, or one settled and raised again) is
/// refused `mission_attention_moved` and tells the Conductor nothing.
#[test]
fn a_raise_row_shares_the_node_panels_rule_after_the_card_left() {
    use crate::missions::AttentionReason;
    use crate::runtime::mission_health::MissionAttentionPayload;
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    net_standing(&mut runtime, Starter::Operator);
    let now = crate::runtime::unix_milliseconds();
    let then = now - 30 * NET_MINUTE;
    let mission = runtime.missions.book.get_mut("mission-1").unwrap();
    assert!(
        !crate::runtime::mission_health::raise(
            mission,
            "fix",
            AttentionReason::UnplannedPr,
            Some(9),
            then
        )
        .is_empty()
    );
    runtime.save_missions();
    let press = |runtime: &mut Runtime, node: &str, action, since| {
        runtime.mission_attention_act(
            &MissionAttentionPayload {
                mission: "mission-1".into(),
                node: node.into(),
                action,
                since_unix_ms: Some(since),
            },
            now,
        )
    };
    let card = net_view(&runtime).expect("the operator's card");
    assert!(
        press(
            &mut runtime,
            "",
            OperatorAction::HandBack,
            card.since_unix_ms
        )
        .unwrap()
    );
    assert_eq!(net_view(&runtime), None, "the card left");
    let wakes = |runtime: &Runtime| runtime.missions.book.get("mission-1").unwrap().wake_seq;
    let raised = |runtime: &Runtime, node: &str| {
        runtime
            .missions
            .book
            .get("mission-1")
            .unwrap()
            .node(node)
            .unwrap()
            .attention
            .clone()
            .unwrap()
    };
    let fix = raised(&runtime, "fix").since_unix_ms;
    let before = wakes(&runtime);
    assert_eq!(
        press(&mut runtime, "fix", OperatorAction::Drop, fix).unwrap_err(),
        "mission_attention_choice_refused",
        "an unplanned pull request's raise offers no drop"
    );
    let cause = raised(&runtime, "cause").since_unix_ms;
    assert_eq!(
        press(&mut runtime, "cause", OperatorAction::Resume, cause - 1).unwrap_err(),
        "mission_attention_moved"
    );
    assert_eq!(wakes(&runtime), before, "a refused press tells no one");
    assert!(press(&mut runtime, "cause", OperatorAction::Resume, cause).unwrap());
    assert_eq!(wakes(&runtime), before + 1, "the Conductor is told once");
    // Raised again: the old row's time names a raise that is gone.
    let mission = runtime.missions.book.get_mut("mission-1").unwrap();
    assert!(
        !crate::runtime::mission_health::raise(
            mission,
            "cause",
            AttentionReason::WorkerEnded,
            None,
            now
        )
        .is_empty()
    );
    let before = wakes(&runtime);
    assert_eq!(
        press(&mut runtime, "cause", OperatorAction::Resume, cause).unwrap_err(),
        "mission_attention_moved"
    );
    assert_eq!(wakes(&runtime), before);
}

/// mission-144 D5 (the card's lower line): the parent is named as the
/// operator's screens title it, its row's label when the notice is owed,
/// and by its registration name when it has no label; a thread by `#<n>`.
#[test]
fn the_parent_told_is_named_by_its_rows_title_else_its_registration() {
    for labelled in [true, false] {
        let fixture = conducting();
        let mut runtime = fixture.runtime.lock().unwrap();
        net_standing(&mut runtime, Starter::Parent);
        if labelled {
            let payload: SessionSnapshotPayload = serde_json::from_value(json!({"agents": [
                {"pane_id": "recipient", "workspace_id": "w1", "tab_id": "w1:t2", "terminal_id": "t-recipient",
                 "revision": 1, "focused": false, "agent_status": "idle", "agent": "codex",
                 "name": "recipient", "cwd": PROJECT, "state_change_seq": 1},
            ]}))
            .unwrap();
            let mut row = crate::sidebar::project_agents(payload).agents.remove(0);
            row.identity_label = "Fix the login flow".into();
            runtime.snapshot.navigator.agents.push(row);
        }
        let now = crate::runtime::unix_milliseconds();
        runtime.drive_safety_net_parents(now);
        let told = net_parent(&runtime).unwrap();
        let name = if labelled {
            "Fix the login flow".to_owned()
        } else {
            runtime.delivery_observations["recipient"]
                .actor
                .name
                .clone()
        };
        assert_eq!(told.name, name, "labelled: {labelled}");
        runtime.settle_net_letter("mission-1", now, Ok("letter-9".into()), now);
        told_minutes_ago(&mut runtime, 21);
        assert_eq!(net_view(&runtime).unwrap().parent_told.unwrap().name, name);
    }
}

#[test]
fn a_closed_mission_keeps_its_lines_and_pull_state_without_a_checkout_or_host_read() {
    use crate::mission_criteria::CriterionState;
    use crate::model::PrState;
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    running_criteria_mission(&mut runtime);
    met_fix(&mut runtime);
    for (node, status) in [("fix", "done"), ("docs", "dropped")] {
        command(
            &mut runtime,
            "sender",
            json!({"op": "node", "node": node, "patch": {"status": status}}),
        )
        .unwrap();
    }
    command(
        &mut runtime,
        "sender",
        json!({"op": "close", "end": "merge_wait"}),
    )
    .unwrap();
    assert_eq!(mission_status(&runtime), MissionStatus::MergeWait);
    // The merged head passed CI after a merge of main moved the checked head.
    let merged = github(
        vec![pull(7, OTHER_HEAD, PullRequestBadge::Merged, None)],
        false,
    );
    runtime.github = merged.clone();
    runtime.note_mission_pulls(crate::node::TEST_NODE, &merged);
    assert_eq!(mission_status(&runtime), MissionStatus::Done);
    let before = node_view(&runtime, "fix");
    assert_eq!(before.criteria_met, 4);
    assert_eq!(before.pr_state, Some(PrState::Merged));

    let saved = crate::missions::encode_mission(&runtime.missions.book.missions[0]).unwrap();
    runtime.missions.book = crate::missions::decode(&saved).unwrap().book;
    runtime.github = Default::default();
    runtime.snapshot.navigator.workspaces.clear();
    runtime.catalog_paths = Default::default();
    let after = node_view(&runtime, "fix");
    assert_eq!(line_state(&runtime, "check"), CriterionState::Pass);
    assert_eq!(after.criteria_met, before.criteria_met);
    assert_eq!(after.pr_state, before.pr_state);
    assert_eq!(after.prs[0].state, Some(PrState::Merged));

    // A later list can still carry the merge but no longer its checks.
    let mut listed = merged;
    listed.projects[0].pull_requests[0].checks = PullRequestChecks::None;
    runtime.github = listed.clone();
    runtime.note_mission_pulls(crate::node::TEST_NODE, &listed);
    assert_eq!(node_view(&runtime, "fix").criteria_met, before.criteria_met);
}

#[test]
fn a_closed_mission_keeps_the_ci_it_finished_with_when_the_pull_closed_unmerged() {
    for (checks, count) in [
        (PullRequestChecks::None, 3),
        (PullRequestChecks::Passing, 4),
    ] {
        let fixture = conducting();
        let mut runtime = fixture.runtime.lock().unwrap();
        running_criteria_mission(&mut runtime);
        met_fix(&mut runtime);
        for (node, status) in [("fix", "done"), ("docs", "dropped")] {
            command(
                &mut runtime,
                "sender",
                json!({"op": "node", "node": node, "patch": {"status": status}}),
            )
            .unwrap();
        }
        command(
            &mut runtime,
            "sender",
            json!({"op": "close", "end": "merge_wait"}),
        )
        .unwrap();
        assert_eq!(mission_status(&runtime), MissionStatus::MergeWait);
        let publish = |runtime: &mut Runtime, pulls| {
            let read = github(pulls, false);
            runtime.github = read.clone();
            runtime.note_mission_pulls(crate::node::TEST_NODE, &read);
        };
        let mut closed = pull(7, HEAD, PullRequestBadge::Closed, None);
        closed.checks = checks;
        publish(&mut runtime, vec![closed.clone()]);
        assert_eq!(mission_status(&runtime), MissionStatus::Done);
        assert_eq!(node_view(&runtime, "fix").criteria_met, count);
        closed.checks = PullRequestChecks::None;
        for later in [vec![], vec![closed]] {
            publish(&mut runtime, later);
            let view = node_view(&runtime, "fix");
            assert_eq!(view.criteria.len(), count as usize);
            assert_eq!(view.criteria_met, count);
            assert_eq!(view.pr_state, Some(crate::model::PrState::Closed));
        }
        let mut reopened = pull(7, OTHER_HEAD, PullRequestBadge::Open, None);
        reopened.checks = PullRequestChecks::Failed;
        publish(&mut runtime, vec![reopened]);
        assert_eq!(line_state(&runtime, "ci"), CriterionState::Fail);
    }
}
