//! `모두 멈추기` and `다시 시작` through the runtime (hide-private
//! docs/missions-stop.md): one press rests a Conductor, two
//! workers and the agent one of them started, nothing of Hide's starts any of
//! them until the mission goes on, and the operator's words reach the
//! Conductor once and before anyone else moves. The engine is a double that
//! takes interrupts and lines; what an agent does next is a session the test
//! shows, as the engine would.

use super::mission_worker_sleep::{actor, letter_from, native, phase, registration};
use super::*;
use crate::agent_sleep::SleepPhase;
use crate::delivery::Actor;
use crate::delivery::doorbell::{Hold, Patience};
use crate::delivery::ledger::Ledger;
use crate::engine::fake::FakeEngine;
use crate::mission_halt::{HaltStage, SETTLE_MS};
use crate::missions::{Mission, NodeStatus};
use crate::runtime::mission_halt::{HaltMoving, HaltPlan, HaltStageView, HaltView};
use crate::runtime::missions::NodeWork;
use serde_json::{Value, json};

const CHECKOUT: &str = "/private/tmp/hide-mission-halt";
const TABS: [&str; 4] = ["w-order:t1", "w-order:t2", "w-order:t3", "w-order:t4"];
const CONDUCTOR: &str = "w-order:t1:p";
const SCREEN: &str = "w-order:t2:p";
const TABLE: &str = "w-order:t3:p";
/// The agent the `screen` node's worker started for itself.
const HELPER: &str = "w-order:t4:p";
const PANES: [&str; 4] = [CONDUCTOR, SCREEN, TABLE, HELPER];
const MISSION: &str = "mission-1";

/// A node's terminals that let every key in.
struct Open;

impl hide_node_link::terminal::TerminalNode for Open {
    fn control(&self, _: hide_node_link::terminal::TerminalControl) {}
    fn type_into(
        &self,
        _: hide_node_link::terminal::KeyTarget,
        _: hide_node_link::terminal::ScreenInput,
        _: u64,
    ) {
        unreachable!("an interrupt never types through a screen's path");
    }
    fn view(&self, _: &str, _: hide_node_link::terminal::GridSize, _: bool) {}
    fn redraw(&self, _: &str) {}
    fn input_permit(&self, _: &str, _: usize, reply: hide_node_link::terminal::InputPermitReply) {
        reply(Ok(()));
    }
}

impl hide_node_link::terminal::TerminalRoutes for Open {
    fn install_device(&self, _: &str, _: Arc<dyn hide_node_link::terminal::TerminalNode>) {}
    fn remove_device(&self, _: &str) {}
    fn terminals_unstarted(&self, _: &str, _: &str) {}
    fn keyboard_moved(&self) {}
    fn typed_since_move(&self, _: &str) -> bool {
        true
    }
}

struct Team {
    runtime: Runtime,
    engine: Arc<FakeEngine<'static>>,
    /// Each pane's status and the engine's sequence for it.
    now: Vec<(&'static str, &'static str, u64)>,
}

impl Team {
    /// A running mission: its Conductor, the `screen` worker with a helper
    /// of its own, and the `table` worker; `mail` waits for `table`.
    fn new(statuses: [&'static str; 4]) -> Self {
        let engine = FakeEngine::start(|method, _| {
            assert!(
                matches!(method, "interrupt_agent" | "prompt_agent"),
                "{method}"
            );
            crate::engine::fake::reply(())
        });
        let (mut runtime, _) = live_tab_order_runtime(CHECKOUT);
        crate::runtime::delivery::tests::set_live(&mut runtime, Some(&engine));
        runtime.set_terminals(Arc::new(Open) as _);
        runtime.snapshot.ui_state.agent_sleep_after_hours = Some(24);
        let mut team = Self {
            runtime,
            engine,
            now: PANES
                .into_iter()
                .zip(statuses)
                .map(|(pane, status)| (pane, status, 1))
                .collect(),
        };
        team.show();
        let mut ledger = Ledger::default();
        for (id, pane, parent) in [
            ("agent-1", CONDUCTOR, None),
            ("agent-2", SCREEN, Some("agent-1")),
            ("agent-3", TABLE, Some("agent-1")),
            ("agent-4", HELPER, Some("agent-2")),
        ] {
            ledger.agents.push(registration(id, pane, parent));
        }
        ledger.next_id = 5;
        team.runtime.delivery_ledger = Ok(Arc::new(ledger));
        let mission: Mission = serde_json::from_value(json!({
            "id": MISSION, "title": "Sign in by email", "project": CHECKOUT,
            "device_id": crate::node::TEST_NODE,
            "conductor": {"actor": actor(CONDUCTOR), "agent_id": "agent-1"},
            "status": "running", "scope": "pr", "cap": 4,
            "created_at_unix_ms": 1, "updated_at_unix_ms": 1, "started_at_unix_ms": 1,
            "nodes": [
                {"key": "screen", "title": "Sign-in screen", "kind": "change",
                    "status": "working", "agent_id": "agent-2"},
                {"key": "table", "title": "Token table", "kind": "change",
                    "status": "working", "agent_id": "agent-3"},
                {"key": "mail", "title": "Mail template", "kind": "change",
                    "status": "planned", "depends_on": ["table"]}
            ]
        }))
        .unwrap();
        team.runtime.missions.book.missions.push(mission);
        team.runtime.save_missions();
        team
    }

    /// Shows the runtime what the engine reports now, each session read
    /// settled with nothing waiting for the operator.
    fn show(&mut self) {
        let mut payload = tab_order_payload(CHECKOUT, &TABS, &TABS, TABS[0]);
        let agents: Vec<Value> = self
            .now
            .iter()
            .map(|(pane, status, seq)| {
                json!({
                    "id": pane, "pane_id": pane, "agent": "claude", "agent_status": status,
                    "state_change_seq": seq, "cwd": CHECKOUT,
                    "agent_session": {"kind": "id", "value": native(pane)},
                    "lineage_session": crate::engine::tokens::session_digest(&native(pane)),
                })
            })
            .collect();
        let owned: SessionSnapshotPayload =
            crate::sidebar::owned_label_fixture(json!({ "agents": agents })).unwrap();
        payload.agents.extend(owned.agents);
        self.runtime.ingest_session(Ok(payload.clone()));
        self.runtime
            .observe_delivery_laid(crate::node::TEST_NODE, &payload, Some("scope"), None);
        for (pane, ..) in &self.now {
            if let Some(observation) = self.runtime.delivery_observations.get_mut(*pane) {
                crate::runtime::delivery::tests::read_nothing_waits(observation);
            }
        }
    }

    /// The engine reports `pane` at `status` from now on.
    fn becomes(&mut self, pane: &str, status: &'static str) {
        let one = self.now.iter_mut().find(|one| one.0 == pane).unwrap();
        one.1 = status;
        one.2 += 1;
        self.show();
    }

    fn stop(&mut self) {
        assert!(self.runtime.mission_halt_event(MISSION));
    }

    /// Everyone the stop interrupted came to rest, and Hide saw it.
    fn all_rest(&mut self) {
        for pane in PANES {
            self.becomes(pane, "idle");
        }
        self.tick(0);
    }

    fn tick(&mut self, later: u64) {
        let now = crate::runtime::memory::now_ms() + later;
        self.runtime.drive_mission_halts(now);
    }

    fn go_on(&mut self, text: &str) -> bool {
        let key = self.key();
        self.runtime.mission_go_on_event(MISSION, key, text)
    }

    fn key(&self) -> u64 {
        self.mission().halt.as_ref().unwrap().key
    }

    fn mission(&self) -> &Mission {
        self.runtime.missions.book.get(MISSION).unwrap()
    }

    fn view(&self) -> Option<HaltView> {
        self.runtime.mission_view_of(MISSION).unwrap().halt
    }

    fn work(&self, node: &str) -> Option<NodeWork> {
        let view = self.runtime.mission_view_of(MISSION).unwrap();
        view.nodes
            .into_iter()
            .find(|one| one.key == node)
            .unwrap()
            .work
    }

    fn interrupted(&self) -> Vec<String> {
        let mut panes: Vec<String> = self
            .engine
            .calls_of("interrupt_agent")
            .iter()
            .map(|call| call["target"].as_str().unwrap().to_owned())
            .collect();
        panes.sort();
        panes
    }

    /// What the doorbell says of a bell to `pane` for a letter sent with
    /// `--now`, a minute after anything moved there.
    fn bell(&self, pane: &str) -> Result<(), Hold> {
        let now = crate::runtime::memory::now_ms() + 60_000;
        let patience = Patience {
            arrived_at_unix_ms: now,
            now: true,
            forced: false,
            answers: false,
        };
        self.runtime
            .delivery_bell_verdict(&actor(pane), patience, now)
            .map(|_| ())
    }

    /// The agents owed the line to go on.
    fn told(&self) -> Vec<String> {
        self.runtime
            .heal_letters_owed()
            .into_iter()
            .map(|letter| {
                let (key, _) = letter.rsplit_once(':').unwrap();
                key.trim_start_matches("go-on:").to_owned()
            })
            .collect()
    }

    /// The core stops and starts again on the mission file and the ledger it
    /// saved, with the panes as they were.
    fn restart(self) -> Self {
        let saved = crate::missions::encode_mission(self.mission()).unwrap();
        let ledger = self.runtime.delivery_ledger.clone().unwrap();
        let mut next = Self::new(["idle"; 4]);
        next.now = self.now.clone();
        next.show();
        next.runtime.missions.book = crate::missions::decode(&saved).unwrap().book;
        next.runtime.delivery_ledger = Ok(ledger);
        next
    }

    /// The doorbell typed the operator's words into the Conductor.
    fn words_typed(&mut self) -> String {
        let due = self.runtime.mission_answers_due();
        assert_eq!(due.len(), 1, "one line to type");
        let (key, line) = (due[0].key, due[0].line.clone());
        self.runtime.mission_answer_typing(MISSION, key);
        self.runtime.mission_answer_sent(MISSION, key, Ok(()));
        line
    }
}

#[test]
fn one_press_rests_everyone_and_no_letter_wakes_them_until_the_mission_goes_on() {
    let mut team = Team::new(["working", "working", "idle", "working"]);
    team.stop();
    assert_eq!(
        team.interrupted(),
        [CONDUCTOR, SCREEN, HELPER],
        "the agents at work, the helper a worker started among them, and no key for one at rest"
    );
    assert_eq!(
        team.work("screen"),
        Some(NodeWork::Working),
        "not drawn stopped before Hide sees it rest"
    );
    // A second press, or another window's, finds the same stop.
    let key = team.key();
    team.runtime.mission_halt_event(MISSION);
    assert_eq!((team.key(), team.interrupted().len()), (key, 3));

    team.all_rest();
    let view = team.view().unwrap();
    assert_eq!(view.stage, HaltStageView::Stopped);
    assert_eq!(view.moving, [], "everyone rests");
    assert!(matches!(
        team.work("screen"),
        Some(NodeWork::Stopped { cause: None, .. })
    ));

    let letter = letter_from(&mut team.runtime, CONDUCTOR, SCREEN, "request");
    for pane in PANES {
        assert_eq!(team.bell(pane), Err(Hold::Halted), "{pane}");
    }
    // The stop is the mission's record: a restart keeps it, and the letter.
    let mut team = team.restart();
    assert_eq!(team.view().unwrap().stage, HaltStageView::Stopped);
    for pane in PANES {
        assert_eq!(team.bell(pane), Err(Hold::Halted), "{pane} after a restart");
    }
    assert!(team.told().is_empty());

    assert!(team.go_on("  \n "), "an empty box goes on");
    assert_eq!(team.view(), None);
    assert_eq!(team.bell(SCREEN), Ok(()));
    let ledger = team.runtime.delivery_state().unwrap();
    let kept = ledger.letters.iter().find(|one| one.id == letter).unwrap();
    assert_eq!(
        (kept.state, kept.attempts()),
        (crate::delivery::ledger::State::Pending, 0),
        "the letter waited unspent"
    );
    assert_eq!(
        team.told(),
        ["agent-1", "agent-2", "agent-4"],
        "each agent the stop cut goes on where it was, and one that rested is only let go"
    );
    assert!(!team.runtime.mission_go_on_event(MISSION, key, ""));
}

#[test]
fn the_operators_words_reach_the_conductor_once_and_the_rest_go_on_after_its_plan() {
    let mut team = Team::new(["working", "working", "working", "idle"]);
    team.stop();
    team.all_rest();
    assert!(team.go_on("The sign-in screen is mine.\nOnly finish the token table."));
    assert!(!team.go_on("Something else"), "another window's words");
    assert!(matches!(
        team.view().unwrap().stage,
        HaltStageView::Telling { .. }
    ));
    assert_eq!(
        team.bell(CONDUCTOR),
        Err(Hold::Halted),
        "a letter waits behind the operator's words"
    );
    let line = team.words_typed();
    assert!(
        line.ends_with("] The sign-in screen is mine. Only finish the token table."),
        "{line}"
    );
    assert!(team.runtime.mission_answers_due().is_empty(), "typed once");

    let waits = |team: &Team| match team.view().unwrap().stage {
        HaltStageView::Planning { waits_on } => waits_on,
        stage => panic!("{stage:?}"),
    };
    team.becomes(CONDUCTOR, "working");
    team.tick(0);
    assert_eq!(waits(&team), HaltPlan::Conductor);
    assert_ne!(team.bell(CONDUCTOR), Err(Hold::Halted));
    assert_eq!(team.bell(TABLE), Err(Hold::Halted));
    // It changes the plan while the others rest; only a start is refused.
    team.runtime.missions.book.missions[0].nodes[0].status = NodeStatus::Dropped;
    team.runtime.save_missions();
    let refused = team
        .runtime
        .mission_spawn_admission(&actor(CONDUCTOR), None, "mission-1:mail", true)
        .unwrap_err();
    assert_eq!(
        crate::coordination::split_refusal(&refused).0,
        "mission_stopped"
    );
    assert!(refused.contains("end this turn"), "{refused}");

    // Its turn ends on a question to the operator: the plan is not settled.
    let now = crate::runtime::memory::now_ms();
    team.runtime
        .decide_mission(
            MISSION,
            Some("Drop the mail template too?".into()),
            (None, vec![], None, None, vec![]),
            None,
            now,
        )
        .unwrap();
    team.becomes(CONDUCTOR, "idle");
    team.tick(0);
    assert_eq!(waits(&team), HaltPlan::Question);
    assert_eq!(team.bell(TABLE), Err(Hold::Halted));

    // The answer begins another turn, and the end of that one lets go.
    let question = team.mission().question.as_ref().unwrap().key;
    assert_eq!(
        team.runtime
            .answer_mission(MISSION, question, None, Some("Keep it".into()), false),
        Ok(true)
    );
    team.words_typed();
    team.tick(0);
    assert_eq!(
        waits(&team),
        HaltPlan::Conductor,
        "the turn that asked is not the one that plans"
    );
    std::thread::sleep(Duration::from_millis(2)); // wait-ok: the next turn begins in a later millisecond than the answer
    team.becomes(CONDUCTOR, "working");
    team.tick(0);
    team.becomes(CONDUCTOR, "idle");
    team.tick(0);
    assert_eq!(
        waits(&team),
        HaltPlan::Interrupted,
        "at rest with nothing that shows its turn finished"
    );
    assert_eq!(team.bell(TABLE), Err(Hold::Halted));
    team.becomes(CONDUCTOR, "working");
    team.becomes(CONDUCTOR, "done");
    team.tick(0);
    assert_eq!(team.view(), None);
    assert_ne!(team.bell(TABLE), Err(Hold::Halted));
    assert_eq!(
        team.told(),
        ["agent-3"],
        "the dropped node's worker is not told to go on, and nothing new could start"
    );
}

#[test]
fn an_agent_that_could_not_be_stopped_is_named_and_tried_again() {
    let mut team = Team::new(["idle", "working", "working", "idle"]);
    // The `screen` worker runs on a device that is not connected.
    let mut ledger = (*team.runtime.delivery_state().unwrap()).clone();
    let away = &mut ledger.agents[1];
    away.machine = "mini".into();
    away.actor.device_id = "mini".into();
    team.runtime.delivery_ledger = Ok(Arc::new(ledger));
    team.stop();
    assert_eq!(team.interrupted(), [TABLE]);
    let named = |team: &Team| -> Vec<(String, HaltMoving)> {
        let view = team.view().unwrap();
        view.moving
            .into_iter()
            .map(|agent| (agent.name, agent.why))
            .collect()
    };
    let screen = ("Sign-in screen".to_owned(), HaltMoving::DeviceDisconnected);
    assert_eq!(named(&team), std::slice::from_ref(&screen));
    // The table worker's turn does not end: pressed once more, then named.
    team.tick(SETTLE_MS);
    assert_eq!(team.interrupted().len(), 2);
    team.tick(2 * SETTLE_MS + 1_000);
    assert_eq!(team.interrupted().len(), 2);
    assert_eq!(
        named(&team),
        [screen, ("Token table".to_owned(), HaltMoving::Unconfirmed)]
    );
    assert_eq!(team.work("table"), Some(NodeWork::Working));
    // `다시 멈추기` tries both again.
    team.stop();
    assert_eq!(team.interrupted().len(), 3);
    assert_eq!(team.view().unwrap().stage, HaltStageView::Stopped);
}

#[test]
fn a_sleeping_worker_sleeps_through_the_stop_and_its_letter_wakes_it_after() {
    let mut team = Team::new(["idle"; 4]);
    team.runtime.snapshot.ui_state.agent_sleep.records.insert(
        SCREEN.into(),
        serde_json::from_value(json!({
            "phase": "sleeping", "kind": "claude", "session_id": native(SCREEN),
            "identity_label": SCREEN, "last_activity": "0", "workspace_label": "Fixture",
            "since_unix_ms": 1_000, "cwd": CHECKOUT,
        }))
        .unwrap(),
    );
    team.stop();
    letter_from(&mut team.runtime, CONDUCTOR, SCREEN, "request");
    team.runtime.drive_letter_wakes();
    assert_eq!(phase(&team.runtime, SCREEN), Some(SleepPhase::Sleeping));
    assert!(team.interrupted().is_empty(), "nothing was under way");
    assert!(team.go_on(""));
    assert!(team.told().is_empty(), "nobody was cut");
    team.runtime.drive_letter_wakes();
    assert_eq!(phase(&team.runtime, SCREEN), Some(SleepPhase::Waking));
}

#[test]
fn a_stopped_mission_is_judged_again_only_once_it_goes_on() {
    let mut team = Team::new(["idle"; 4]);
    let hour = 60 * 60_000;
    let now = crate::runtime::memory::now_ms();
    team.runtime.missions.book.missions[0].nodes[1].status = NodeStatus::Done;
    team.stop();
    for at in [now, now + hour, now + 2 * hour] {
        team.runtime.drive_mission_health(at);
        team.runtime.warn_missions(at);
        team.runtime.stall_missions(at);
    }
    let mission = team.mission();
    assert!(
        mission
            .nodes
            .iter()
            .all(|node| node.warnings.is_empty() && node.attention.is_none()),
        "no stop, stall or raise is judged under the operator's stop"
    );
    let view = team.runtime.mission_view_of(MISSION).unwrap();
    assert!(view.safety_net.is_none());
    assert_eq!(view.asks, [], "the operator did this themselves");
    // Going on, the node that could start is timed from now, not from before.
    assert!(team.go_on(""));
    team.runtime.stall_missions(now + 2 * hour);
    assert!(team.mission().nodes[2].attention.is_none());
}

#[test]
fn a_prompt_the_operator_types_moves_that_agent_alone() {
    let mut team = Team::new(["idle"; 4]);
    team.stop();
    team.runtime
        .post_status(&actor(SCREEN), "child:x".into(), "a child".into(), false, 1)
        .unwrap();
    assert_eq!(
        team.runtime
            .take_status(crate::node::TEST_NODE, SCREEN, Some(4_096), false),
        None,
        "its prompt hook is handed nothing of what waits"
    );
    assert_eq!(
        team.runtime
            .take_status(crate::node::TEST_NODE, SCREEN, None, false)
            .map(|cells| cells.len()),
        Some(1),
        "`hide inbox` still reads"
    );
    team.becomes(SCREEN, "working");
    team.tick(SETTLE_MS);
    assert!(
        team.interrupted().is_empty(),
        "the operator's own turn runs"
    );
    assert_eq!(team.view().unwrap().moving[0].why, HaltMoving::Working);
    assert_eq!(team.bell(TABLE), Err(Hold::Halted), "the rest stay stopped");
}

#[test]
fn ending_a_stopped_mission_lets_its_conductor_alone_go() {
    let mut team = Team::new(["idle"; 4]);
    team.stop();
    assert!(team.runtime.mission_end_event(MISSION));
    team.tick(0);
    assert_eq!(
        team.view().unwrap().stage,
        HaltStageView::Planning {
            waits_on: HaltPlan::End
        }
    );
    assert_ne!(team.bell(CONDUCTOR), Err(Hold::Halted));
    assert_eq!(team.bell(TABLE), Err(Hold::Halted));
    let now = crate::runtime::memory::now_ms();
    team.runtime
        .close_mission(
            MISSION,
            crate::missions::MissionEnd::Cancelled,
            None,
            "conductor",
            now,
        )
        .unwrap();
    assert!(team.mission().halt.is_none());
}

/// The words of a stop whose Conductor left before they were typed come back
/// to the box with the reason, and a second stop asks under its own key.
#[test]
fn words_no_conductor_is_there_for_come_back_with_the_reason() {
    let mut team = Team::new(["idle"; 4]);
    team.stop();
    team.runtime.missions.book.missions[0].conductor.actor = Actor {
        session: crate::engine::tokens::session_digest("gone"),
        ..actor(CONDUCTOR)
    };
    team.runtime.missions.book.missions[0].conductor.agent_id = None;
    assert!(team.go_on("Only the token table"));
    let view = team.view().unwrap();
    assert_eq!(
        (view.stage, view.failed),
        (
            HaltStageView::Stopped,
            Some(crate::missions::AnswerFailure::ConductorGone)
        )
    );
    assert!(matches!(
        team.mission().halt.as_ref().unwrap().stage,
        HaltStage::Stopped
    ));
}
