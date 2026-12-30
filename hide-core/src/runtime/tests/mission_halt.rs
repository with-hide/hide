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
use crate::mission_halt::{HaltStage, QUEUED_WAIT_MS, SETTLE_MS};
use crate::missions::{Mission, NodeStatus};
use crate::runtime::mission_halt::{HaltMoving, HaltPlan, HaltStageView, HaltView};
use crate::runtime::missions::{AnswerHold, AnswerState, NodeWork};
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

/// Lets the clock the core reads move on, so what happens next is later than
/// what happened.
fn next_millisecond() {
    let now = crate::runtime::memory::now_ms();
    while crate::runtime::memory::now_ms() <= now {
        std::hint::spin_loop();
    }
}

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
    /// The pane that runs Pi, an agent no bell rings; Claude Code runs in
    /// every other.
    unrung: Option<&'static str>,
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
            unrung: None,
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
                    "id": pane, "pane_id": pane, "agent_status": status,
                    "agent": if self.unrung == Some(*pane) { "pi" } else { "claude" },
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
        next.unrung = self.unrung;
        next.show();
        next.runtime.missions.book = crate::missions::decode(&saved).unwrap().book;
        next.runtime.delivery_ledger = Ok(ledger);
        next
    }

    /// Changes the row of `pane` as the core shows it.
    fn row(&mut self, pane: &str, change: impl FnOnce(&mut crate::model::SidebarAgentSnapshot)) {
        change(
            self.runtime
                .snapshot
                .navigator
                .agents
                .iter_mut()
                .find(|row| row.pane_id == pane)
                .unwrap(),
        );
    }

    fn halt(&self) -> &crate::mission_halt::Halt {
        self.mission().halt.as_ref().unwrap()
    }

    /// The Conductor's own session records `line` as a message of the
    /// operator's.
    fn conductor_records(&mut self, line: String) {
        let at = crate::runtime::memory::now_ms();
        self.row(CONDUCTOR, |row| {
            row.row_facts = Some(crate::request_view::RowFacts {
                operator_request: Some(crate::labels::facts::Request {
                    text: line,
                    offset: None,
                    cut: false,
                    images: 0,
                    at_unix_ms: at,
                    requester: crate::labels::facts::Requester::Operator,
                    first: false,
                }),
                ..Default::default()
            });
        });
    }

    /// The lines typed into any pane, in order.
    fn typed(&self) -> Vec<String> {
        self.engine
            .calls_of("prompt_agent")
            .iter()
            .map(|call| call["text"].as_str().unwrap().to_owned())
            .collect()
    }

    /// The doorbell typed the operator's words into the Conductor, and the
    /// engine answered so.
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
    next_millisecond(); // the typing comes in a later millisecond than the last turn
    let line = team.words_typed();
    assert!(
        line.ends_with("] The sign-in screen is mine. Only finish the token table."),
        "{line}"
    );
    assert!(team.runtime.mission_answers_due().is_empty(), "typed once");
    team.tick(0);
    assert!(
        matches!(team.view().unwrap().stage, HaltStageView::Telling { .. }),
        "no turn took them yet"
    );
    // A restart neither loses nor types them again.
    let mut team = team.restart();
    assert!(matches!(
        team.view().unwrap().stage,
        HaltStageView::Telling { .. }
    ));
    assert!(team.runtime.mission_answers_due().is_empty());
    next_millisecond(); // the turn begins in a later millisecond than the typing

    let waits = |team: &Team| match team.view().unwrap().stage {
        HaltStageView::Planning { waits_on } => waits_on,
        stage => panic!("{stage:?}"),
    };
    team.becomes(CONDUCTOR, "working");
    team.tick(0);
    assert_eq!(waits(&team), HaltPlan::Conductor);
    let mut team = team.restart();
    assert_eq!(waits(&team), HaltPlan::Conductor, "a restart keeps it");
    assert!(team.runtime.mission_answers_due().is_empty());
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
    next_millisecond(); // the next turn begins in a later millisecond than the answer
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
        (view.stage, view.failed, view.unsent.as_deref()),
        (
            HaltStageView::Stopped,
            Some(crate::missions::AnswerFailure::ConductorGone),
            Some("Only the token table")
        )
    );
    assert!(matches!(
        team.mission().halt.as_ref().unwrap().stage,
        HaltStage::Stopped
    ));
}

/// Words that may not have reached the Conductor are taken only on its own
/// record of them: a turn it begins for something else is no proof, and only
/// the operator sends them again.
#[test]
fn words_that_may_not_have_arrived_are_not_taken_by_another_turn() {
    let mut team = Team::new(["idle"; 4]);
    team.stop();
    assert!(team.go_on("Only the token table"));
    let due = team.runtime.mission_answers_due();
    let (key, line) = (due[0].key, due[0].line.clone());
    team.runtime.mission_answer_typing(MISSION, key);
    // Hide stops before the engine answered.
    let mut team = team.restart();
    let unconfirmed = |team: &Team| {
        matches!(
            team.view().unwrap().stage,
            HaltStageView::Telling {
                state: Some(AnswerState::Unconfirmed),
                ..
            }
        )
    };
    assert!(unconfirmed(&team));
    next_millisecond(); // the turn begins in a later millisecond than the typing
    team.becomes(CONDUCTOR, "working");
    team.tick(0);
    team.becomes(CONDUCTOR, "done");
    team.tick(0);
    assert!(unconfirmed(&team), "another turn took nothing of them");
    assert_eq!(team.bell(TABLE), Err(Hold::Halted));
    assert!(team.runtime.mission_answers_due().is_empty());
    team.conductor_records(line);
    team.tick(0);
    assert!(matches!(team.halt().stage, HaltStage::Planning { .. }));
}

/// A question the Conductor left open before the stop still leads its row,
/// and holds nobody once the turn that took the words asked nothing; one
/// that turn asked does.
#[test]
fn only_a_question_of_the_turn_that_took_the_words_holds_the_rest() {
    use crate::model::{AskSubject, OpenAskSnapshot, OpenAsksSnapshot};
    for (asked_since, holds) in [(false, false), (true, true)] {
        let mut team = Team::new(["idle"; 4]);
        team.stop();
        team.go_on("Only the token table");
        next_millisecond(); // the typing comes later than the last turn
        team.words_typed();
        next_millisecond(); // the turn begins later than the typing
        team.becomes(CONDUCTOR, "working");
        team.tick(0);
        let HaltStage::Planning { since_unix_ms, .. } = team.halt().stage else {
            panic!("the turn took the words");
        };
        team.becomes(CONDUCTOR, "done");
        team.row(CONDUCTOR, |row| {
            let at_unix_ms = if asked_since {
                since_unix_ms + 1
            } else {
                since_unix_ms - 1
            };
            row.demand = "question".into();
            row.ask_subject = Some(AskSubject::OpenAsk {
                id: "ask-1".into(),
                line: "Which key?".into(),
                quote: None,
            });
            row.open_asks = Some(OpenAsksSnapshot {
                session: serde_json::from_value(json!({
                    "device_id": crate::node::TEST_NODE, "agent": "claude", "session_id": "s"
                }))
                .unwrap(),
                items: vec![OpenAskSnapshot {
                    id: "ask-1".into(),
                    first_id: None,
                    text: "Which key?".into(),
                    at_unix_ms,
                    quote: None,
                    quoted_at_unix_ms: None,
                    operator_only: None,
                }],
                waiting: Vec::new(),
            });
        });
        team.tick(0);
        assert_eq!(
            team.view().map(|view| view.stage),
            holds.then_some(HaltStageView::Planning {
                waits_on: HaltPlan::Question
            }),
            "asked since: {asked_since}"
        );
    }
}

/// Typed words no turn took in time are not confirmed either, and the
/// operator's second send types them once more.
#[test]
fn typed_words_no_turn_takes_go_again_on_the_operators_press() {
    let mut team = Team::new(["idle"; 4]);
    team.stop();
    team.go_on("Only the token table");
    next_millisecond(); // the typing comes in a later millisecond than the last turn
    team.words_typed();
    team.tick(crate::delivery::typed::RECORD_WAIT_MS + 1_000);
    assert!(team.halt().telling().unwrap().unconfirmed);
    assert!(team.runtime.mission_answers_due().is_empty());
    assert!(team.go_on("Only the token table"));
    assert_eq!(team.runtime.mission_answers_due().len(), 1);
    // Stopped again first, they come back to the box.
    team.stop();
    let view = team.view().unwrap();
    assert_eq!(
        (view.stage, view.unsent.as_deref()),
        (HaltStageView::Stopped, Some("Only the token table"))
    );
    assert_eq!(team.restart().view().unwrap().unsent, view.unsent);
}

/// Words `지금 보내기` put into a turn of the Conductor's are not called
/// unconfirmed while that turn runs, and are the Conductor's once its own
/// prompt hook or its record says it has them. The rest go on when the turn that took them
/// ends: the turn they wait for in the agent's own queue, however late its
/// Stop hooks let it begin, or that one, once no other began for a minute.
#[test]
fn words_typed_into_a_running_turn_hold_the_rest_until_a_turn_took_them() {
    use crate::delivery::typed::RECORD_WAIT_MS;
    let turn = |team: &mut Team, status: &'static str| {
        next_millisecond(); // each move comes later than the one before
        team.becomes(CONDUCTOR, status);
        let now = crate::runtime::memory::now_ms();
        let observation = team.runtime.delivery_observations.get_mut(CONDUCTOR);
        observation.unwrap().turn_moved(now);
        team.tick(0);
    };
    let digest = |text: &str| hide_agent_hooks::delivery::prompt_digest(text);
    let conductor = actor(CONDUCTOR);
    for (proof, begins) in [
        (None, false),
        (Some("hook"), true),
        (Some("hook"), false),
        (Some("hook at rest"), true),
        (Some("record"), false),
    ] {
        let case = format!("shown by {proof:?}, begins {begins}");
        // The turn may end between the typing and what shows the words.
        let ends_first = proof == Some("hook at rest");
        let mut team = Team::new(["idle"; 4]);
        team.stop();
        turn(&mut team, "working");
        team.go_on("Only the token table");
        next_millisecond(); // the typing comes later than the turn's start
        let line = team.words_typed();
        team.tick(10 * RECORD_WAIT_MS);
        let words = team.halt().telling().expect("still on their way");
        assert!(!words.unconfirmed, "its turn runs");
        if ends_first {
            turn(&mut team, "done");
        }
        if proof == Some("record") {
            team.conductor_records(line);
            team.tick(0);
            assert!(team.halt().telling().is_none(), "{case}");
        } else if proof.is_some() {
            for (agent, prompt) in [
                (&conductor, "Only the token table"),
                (&actor(TABLE), line.as_str()),
            ] {
                team.runtime.halt_words_prompted(agent, &digest(prompt));
                assert!(team.halt().telling().is_some(), "{prompt}");
            }
            team.runtime.halt_words_prompted(&conductor, &digest(&line));
            assert!(team.halt().telling().is_none(), "{case}");
        }
        if ends_first {
            team.tick(0);
        } else {
            turn(&mut team, "done");
        }
        if proof.is_none() {
            team.tick(RECORD_WAIT_MS + 1_000);
            assert!(team.halt().telling().unwrap().unconfirmed);
            continue;
        }
        team.tick(QUEUED_WAIT_MS - 10_000);
        assert!(team.mission().halt.is_some(), "a slow Stop hook: {case}");
        if begins {
            turn(&mut team, "working");
            team.tick(10 * QUEUED_WAIT_MS);
            assert!(team.mission().halt.is_some(), "it changes the plan");
            turn(&mut team, "done");
        } else {
            team.tick(QUEUED_WAIT_MS + 1_000);
        }
        assert!(team.mission().halt.is_none(), "{case}");
    }
}

/// A Conductor whose command was starting an agent as the stop cut it is
/// told to go on, and finds the node with no agent.
#[test]
fn a_conductor_cut_while_it_started_an_agent_goes_on_and_finds_the_node_without_one() {
    let mut team = Team::new(["working", "idle", "idle", "idle"]);
    team.stop();
    team.all_rest();
    assert!(team.runtime.brief_clear(&actor(CONDUCTOR), false).is_err());
    assert!(team.go_on(""));
    assert_eq!(team.told(), ["agent-1"]);
    let view = team.runtime.mission_view_of(MISSION).unwrap();
    let mail = view.nodes.iter().find(|node| node.key == "mail").unwrap();
    assert_eq!((mail.status, &mail.agent_id), (NodeStatus::Planned, &None));
    assert!(team.runtime.brief_clear(&actor(CONDUCTOR), false).is_ok());
}

#[test]
fn ending_the_mission_keeps_words_no_turn_took() {
    let mut team = Team::new(["idle"; 4]);
    team.stop();
    team.go_on("Only the token table");
    assert!(team.runtime.mission_end_event(MISSION));
    assert_eq!(
        team.view().unwrap().unsent.as_deref(),
        Some("Only the token table")
    );
    team.stop();
    assert_eq!(
        team.view().unwrap().unsent.as_deref(),
        Some("Only the token table"),
        "the box starts with them"
    );
}

/// A stop pressed after a bell's verdict and before its line is typed holds
/// every kind of line, and so does one pressed while an agent starts.
#[test]
fn a_stop_pressed_right_before_a_line_holds_it() {
    let mut team = Team::new(["idle"; 4]);
    assert_eq!(team.bell(SCREEN), Ok(()));
    let observed = team.runtime.delivery_observations[SCREEN].clone();
    let letter = letter_from(&mut team.runtime, CONDUCTOR, SCREEN, "request");
    assert!(team.runtime.brief_clear(&actor(CONDUCTOR), true).is_ok());
    team.stop();
    assert_eq!(
        team.runtime
            .delivery_bell_current(&letter, &observed, None)
            .err(),
        Some(Hold::Halted)
    );
    for pane in PANES {
        assert_eq!(
            team.runtime.line_clear(&actor(pane)).err(),
            Some(Hold::Halted),
            "{pane}"
        );
    }
    for (started, says) in [
        (true, "rests without its brief"),
        (false, "no agent was started"),
    ] {
        let refused = team
            .runtime
            .brief_clear(&actor(CONDUCTOR), started)
            .unwrap_err();
        let (code, detail) = crate::coordination::split_refusal(&refused);
        assert_eq!(code, "mission_stopped");
        let detail = detail.unwrap();
        assert!(
            detail.contains(says) && detail.contains("run the same command again"),
            "{detail}"
        );
    }
    // An agent outside the mission is none of it.
    let outside = Actor {
        session: crate::engine::tokens::session_digest("outside"),
        ..actor("w-order:t9:p")
    };
    assert!(team.runtime.brief_clear(&outside, true).is_ok());
}

/// An answer to a decision waits while everyone rests, and behind the words
/// the operator goes on with.
#[test]
fn an_answer_waits_for_the_stop_and_behind_the_words() {
    let mut team = Team::new(["idle"; 4]);
    let now = crate::runtime::memory::now_ms();
    team.runtime
        .decide_mission(
            MISSION,
            Some("Which base?".into()),
            (None, vec![], None, None, vec![]),
            None,
            now,
        )
        .unwrap();
    let question = team.mission().question.as_ref().unwrap().key;
    team.runtime
        .answer_mission(MISSION, question, None, Some("main".into()), false)
        .unwrap();
    let due = team.runtime.mission_answers_due();
    assert_eq!(due.len(), 1);
    let observed = team.runtime.delivery_observations[CONDUCTOR].clone();
    // What the screens say of the answer.
    let said = |team: &Team| {
        let answer = team.runtime.mission_view_of(MISSION).unwrap().answer;
        answer.and_then(|answer| answer.state.zip(Some(answer.hold)))
    };
    let waits = Some((AnswerState::Waiting, Some(AnswerHold::Halted)));
    assert_eq!(said(&team), Some((AnswerState::Sending, None)));
    team.stop();
    assert!(team.runtime.mission_answers_due().is_empty());
    assert_eq!(said(&team), waits, "nobody reads it yet");
    assert_eq!(
        team.runtime
            .mission_answer_current(&due[0], &observed)
            .err(),
        Some(Hold::Halted),
        "one judged right before the stop is not typed"
    );
    assert!(team.go_on("Only the token table"));
    let words = team.runtime.mission_answers_due();
    assert_eq!(words.len(), 1);
    assert!(words[0].line.ends_with("] Only the token table"));
    assert_eq!(said(&team), waits, "the words go first");
    team.stop();
    assert!(team.go_on(""));
    assert_eq!(said(&team), Some((AnswerState::Sending, None)));
}

/// The operator's own words waiting for an agent's turn to end wait for the
/// mission too, and go after it goes on.
#[test]
fn the_operators_waiting_line_goes_after_the_mission_goes_on() {
    let mut team = Team::new(["idle"; 4]);
    let own_work = |row: &mut crate::model::SidebarAgentSnapshot| {
        row.turn.phase = crate::model::TurnPhase::Waiting;
        row.turn.waits_on = Some(crate::model::TurnWait::Background);
    };
    team.becomes(TABLE, "working");
    team.runtime
        .queue_input(TABLE, "Then the docs".into(), Vec::new(), 0, String::new())
        .unwrap();
    // Its turn is over and a task of its own runs, so the stop has no key to
    // press there and its line is not paused by one.
    team.becomes(TABLE, "idle");
    team.row(TABLE, own_work);
    team.stop();
    assert!(team.interrupted().is_empty());
    let later = crate::runtime::memory::now_ms() + 60_000;
    team.runtime.send_queued_lines(later);
    assert!(team.typed().is_empty(), "its line waits");
    let held = |team: &Team| team.runtime.input_queue_snapshot(TABLE).unwrap().halted;
    assert!(held(&team), "and says for what");
    assert!(team.go_on(""));
    assert!(!held(&team));
    team.runtime.send_queued_lines(later + 60_000);
    assert_eq!(team.typed(), ["Then the docs"]);
}

/// An agent no bell rings is typed the line to go on before the operator's
/// own that waited there. A line the stop paused goes after it, for every
/// kind; one the operator had paused before the stop stays paused.
#[test]
fn a_cut_agent_goes_on_before_the_line_the_stop_paused() {
    for (unrung, waits, paused_before) in [
        (true, false, false),
        (true, true, false),
        (true, true, true),
        (false, true, false),
        (false, true, true),
    ] {
        let case = format!("no bell {unrung}, waits {waits}, paused before {paused_before}");
        let mut team = Team::new(["idle", "idle", "working", "idle"]);
        if unrung {
            team.unrung = Some(TABLE);
            let mut ledger = (*team.runtime.delivery_state().unwrap()).clone();
            ledger.agents[2].actor.kind = "pi".into();
            team.runtime.delivery_ledger = Ok(Arc::new(ledger));
            team.show();
        }
        if waits {
            team.runtime
                .queue_input(TABLE, "Then the docs".into(), Vec::new(), 0, String::new())
                .unwrap();
        }
        if paused_before {
            assert!(team.runtime.pause_input_queue_for_test(TABLE));
        }
        team.stop();
        assert_eq!(team.interrupted(), [TABLE], "{case}");
        team.becomes(TABLE, "idle");
        team.tick(0);
        assert!(team.go_on(""), "{case}");
        // Two rests of the agent, each after a turn a line began.
        for _ in 0..2 {
            team.runtime
                .send_queued_lines(crate::runtime::memory::now_ms() + 60_000);
            team.becomes(TABLE, "working");
            team.becomes(TABLE, "idle");
        }
        let (mut lines, mut told) = (Vec::new(), vec!["agent-3"]);
        if unrung {
            let language = team.runtime.interface_language();
            lines.push(crate::runtime::heal_letters::go_on_line(language));
            told.clear();
        }
        if waits && !paused_before {
            lines.push("Then the docs");
        }
        assert_eq!(team.typed(), lines, "{case}");
        assert_eq!(team.told(), told, "{case}");
        assert_eq!(
            team.runtime.input_queue_panes().contains(TABLE),
            paused_before,
            "{case}"
        );
    }
}

/// A worker whose own work still runs is not at rest on its node either.
#[test]
fn a_worker_with_work_of_its_own_left_is_not_drawn_stopped() {
    use crate::model::{TurnPhase, TurnWait};
    let mut team = Team::new(["idle"; 4]);
    team.stop();
    for (left, work, moving) in [
        (TurnWait::Background, true, true),
        (TurnWait::Subagents, true, true),
        (TurnWait::Children, false, false),
    ] {
        team.row(SCREEN, |row| {
            row.turn.phase = TurnPhase::Waiting;
            row.turn.waits_on = Some(left);
        });
        assert_eq!(
            team.work("screen") == Some(NodeWork::Working),
            work,
            "{left:?}"
        );
        assert_eq!(
            team.view()
                .unwrap()
                .moving
                .iter()
                .any(|agent| agent.why == HaltMoving::Background),
            moving,
            "{left:?}"
        );
        let running = team.runtime.mission_view_of(MISSION).unwrap().running;
        assert_eq!(running, u32::from(moving), "{left:?}");
    }
}

/// The turn a stop cut is no end the agent that started the other is told.
#[test]
fn a_helper_the_stop_cut_is_not_reported_as_ended() {
    use crate::model::{SessionEnd, TurnEnd};
    let mut team = Team::new(["idle", "idle", "idle", "working"]);
    team.stop();
    team.becomes(HELPER, "idle");
    team.row(HELPER, |row| {
        row.turn.ended = Some(TurnEnd::Interrupted);
        row.turn.number = 7;
        row.turn.rested_start_unix_ms = Some(1);
    });
    let now = crate::runtime::memory::now_ms() + 60_000;
    team.runtime.drive_child_ends(now);
    let seen = team.runtime.delivery_child_ends();
    let end = seen.get("agent-4").expect("the end is recorded");
    assert_eq!((end.end, end.cut), (SessionEnd::Interrupted, true));
    let mut ledger = (*team.runtime.delivery_state().unwrap()).clone();
    crate::coordination::turn_end::record(&mut ledger, &seen);
    team.runtime.delivery_ledger = Ok(Arc::new(ledger));
    assert!(team.go_on(""));
    team.runtime.drive_child_ends(now + 1_000);
    let told = team
        .runtime
        .take_status(crate::node::TEST_NODE, SCREEN, None, false)
        .unwrap_or_default();
    assert!(
        told.iter().all(|cell| !cell.subject.starts_with("end:")),
        "{told:?}"
    );
}

/// None of a stopped mission's agents is put to sleep, neither for its long
/// rest nor as a dropped node's worker, as each is while the mission runs.
#[test]
fn a_stop_puts_nobody_to_sleep() {
    let later = crate::runtime::memory::now_ms() + 48 * 60 * 60_000;
    for (dropped, stopped) in [(false, false), (false, true), (true, false), (true, true)] {
        let mut team = Team::new(["idle"; 4]);
        if stopped {
            team.stop();
        }
        if dropped {
            team.runtime.missions.book.missions[0].nodes[0].status = NodeStatus::Dropped;
            team.runtime.save_missions();
            team.runtime.sleep_finished_mission_agents(later);
        } else {
            team.runtime.tick_agent_sleep(later);
        }
        let slept = PANES
            .iter()
            .any(|pane| phase(&team.runtime, pane).is_some());
        assert_eq!(slept, !stopped, "a dropped node {dropped}");
    }
}

/// A status cell wakes no sleeper under the stop.
#[test]
fn a_cell_wakes_nobody_until_the_mission_goes_on() {
    let mut team = Team::new(["idle"; 4]);
    team.stop();
    team.runtime.missions.book.missions[0].wakes.push(
        serde_json::from_value(json!({
            "node": "table", "pr": 7, "to": "agent-3", "seq": 9, "event": "merged"
        }))
        .unwrap(),
    );
    let unseen = |team: &mut Team| {
        team.runtime
            .worker_cells_unseen()
            .iter()
            .any(|(agent, ..)| agent == "agent-3")
    };
    assert!(!unseen(&mut team));
    assert!(team.go_on(""));
    assert!(unseen(&mut team), "it wakes once the mission goes on");
}

/// A worker's prompt does not raise a stopped mission.
#[test]
fn a_workers_prompt_raises_no_stopped_mission() {
    let mut team = Team::new(["idle"; 4]);
    let raise = |team: &mut Team| {
        team.row(SCREEN, |row| {
            row.escalation = Some(crate::agent_state::escalation::Escalation {
                cause: crate::agent_state::escalation::Cause::Draft,
                letter_id: None,
                since_unix_ms: Some(1),
            });
        });
        team.runtime.mission_view_of(MISSION).unwrap().asks.len()
    };
    let before = raise(&mut team);
    team.stop();
    assert!(before > 0, "it does while the mission runs");
    assert_eq!(raise(&mut team), 0);
}

/// Neither the quiet watch over a stopped worker nor a waiting node's
/// deadline counts the time the mission stands stopped.
#[test]
fn a_stop_stands_the_watch_and_a_waiting_nodes_deadline_still() {
    let mut team = Team::new(["idle"; 4]);
    let mut ledger = (*team.runtime.delivery_state().unwrap()).clone();
    crate::delivery::watch::start(
        &mut ledger,
        &actor(CONDUCTOR),
        &actor(SCREEN),
        crate::runtime::memory::now_ms(),
    )
    .unwrap();
    team.runtime.delivery_ledger = Ok(Arc::new(ledger));
    let held = |team: &mut Team| {
        team.runtime
            .delivery_watch_work()
            .iter()
            .any(|work| work.held)
    };
    assert!(!held(&mut team));
    {
        let plan = &mut team.runtime.missions.book.missions[0].blueprint.nodes[2];
        plan.kind = crate::missions::NodeKind::Wait;
        plan.wait_until_unix_ms = Some(10_000_000);
    }
    team.stop();
    assert!(held(&mut team));
    team.runtime.missions.book.missions[0]
        .halt
        .as_mut()
        .unwrap()
        .since_unix_ms = crate::runtime::memory::now_ms() - 3_600_000;
    assert!(team.go_on(""));
    let until = team.mission().blueprint.nodes[2]
        .wait_until_unix_ms
        .unwrap();
    assert!((13_600_000..13_660_000).contains(&until), "{until}");
}

/// An agent whose registration another took over is still the one the stop
/// cut, so the new one is told to go on.
#[test]
fn a_successor_of_a_stopped_agent_keeps_what_it_is_owed() {
    let mut team = Team::new(["idle", "working", "idle", "idle"]);
    team.stop();
    assert!(team.halt().agent("agent-2").unwrap().cut);
    assert!(team.runtime.halt_follow_successor("agent-2", "agent-8"));
    assert!(team.halt().agent("agent-8").unwrap().cut);
    assert!(team.halt().agent("agent-2").is_none());
}

/// Nothing of Hide's starts an agent a stopped mission holds, a move to
/// another account by itself included: it goes on there once the mission does.
#[test]
fn a_stopped_missions_agent_at_its_limit_stays_in_its_account() {
    let mut team = Team::new(["idle"; 4]);
    super::mission_worker_sleep::list_spare_profile(
        &mut team.runtime,
        hide_node_link::profiles::ProfileLogin::SignedIn,
        &[],
    );
    let settings = &mut team.runtime.snapshot.ui_state.auto_switch;
    settings.agents.insert("claude-code".into());
    let moves = |team: &mut Team| {
        team.row(SCREEN, |row| row.at_limit = true);
        let row = team.runtime.agent_row(SCREEN).unwrap();
        let stop = team.runtime.limit_stop(row).expect("a limit holds it");
        stop.moving.is_some()
    };
    assert!(moves(&mut team));
    team.stop();
    assert!(!moves(&mut team));
}
