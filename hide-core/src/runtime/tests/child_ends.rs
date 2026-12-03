//! A delegated child that ends its turn without a word to its parent
//! (docs/delivery/notices-persistence-watch.md, A child that ends without a
//! word; operator decision 2026-12-03): an agent in a pane gets one Hide cell
//! about it at once, which its doorbell rings and a restart neither repeats
//! nor loses; a mission's own, a parentless session and a child still at
//! work or asking give none. The Hide Bot thread's side is in
//! `runtime/desk/parent.rs`.

use std::collections::BTreeMap;
use std::sync::Arc;

use serde_json::json;

use super::*;
use crate::coordination::started::tests::{Child, pane_on, register, spawn};
use crate::delivery::Actor;
use crate::delivery::ledger::Ledger;
use crate::model::{SidebarAgentSnapshot, TurnEnd};

const NODE: &str = crate::node::TEST_NODE;
const PARENT: &str = "w1:p1";
const CHILD: &str = "w1:p2";
const SUBJECT: &str = "end:w1:p2";

/// A parent in `w1:p1` that delegated a child in `w1:p2`, as the ledger
/// keeps them.
struct Family {
    runtime: Runtime,
    ledger: Ledger,
    parent: Actor,
    parent_id: String,
    child: Actor,
    child_id: String,
}

impl Family {
    fn new() -> Self {
        let mut ledger = Ledger {
            version: 1,
            next_id: 1,
            ..Default::default()
        };
        let parent = pane_on(NODE, PARENT, "parent-session");
        let parent_id = register(&mut ledger, &parent);
        let at = Child {
            machine: NODE,
            pane: CHILD,
            session: "child-session",
        };
        spawn(&mut ledger, &parent, &parent_id, true, None, "fix", at).unwrap();
        let child = pane_on(NODE, CHILD, "child-session");
        let child_id = ledger
            .agents
            .iter()
            .find(|record| record.actor.same_identity(&child))
            .expect("the child registered")
            .id
            .clone();
        let mut family = Self {
            runtime: runtime(),
            ledger,
            parent,
            parent_id,
            child,
            child_id,
        };
        family.install();
        family
    }

    /// The ledger as the core installs it.
    fn install(&mut self) {
        let ledger = Arc::new(self.ledger.clone());
        self.runtime.hide_started = crate::coordination::started::hide_started(&ledger);
        self.runtime.delivery_ledger = Ok(ledger);
    }

    /// The child's row: at rest after a turn that began at `turn` and ended
    /// `end`, or still at work; then the pass that tells parents.
    fn child_row(
        &mut self,
        end: Option<TurnEnd>,
        turn: u64,
        doing: impl FnOnce(&mut SidebarAgentSnapshot),
    ) {
        let mut row = row(CHILD, &self.child, end, turn);
        doing(&mut row);
        self.runtime.snapshot.navigator.agents = vec![row];
        self.runtime.drive_child_ends();
    }

    /// The child writes its parent a letter of `kind` at `at`.
    fn letter(&mut self, kind: &str, at: u64) {
        crate::delivery::mailbox::apply(
            &mut self.ledger,
            &self.child,
            Some(&self.parent),
            &crate::delivery::mailbox::Command::Send {
                target: crate::coordination::PARENT.into(),
                intent: format!("{kind}-{at}"),
                body: "here it is".into(),
                kind: kind.into(),
                now: false,
                force: false,
            },
            at,
        )
        .expect("sent");
        self.install();
    }

    /// The parent's cells about its child's end that changed since it last
    /// looked, marked seen.
    fn told(&mut self) -> Vec<String> {
        let ledger = self.runtime.delivery_ledger.clone().ok();
        self.runtime
            .take_status_of(&self.parent_id, ledger.as_deref(), None)
            .into_iter()
            .filter(|cell| cell.subject == SUBJECT)
            .map(|cell| cell.line)
            .collect()
    }

    /// Whether the parent's cell about the child stands now.
    fn stands(&self) -> bool {
        let ledger = self.runtime.delivery_ledger.clone().ok();
        self.runtime
            .status_cells(ledger.as_deref())
            .iter()
            .any(|addressed| addressed.cell.subject == SUBJECT)
    }
}

/// An agent row in `pane` running `actor`'s session: at rest after a turn
/// that began at `turn` and ended `end`, or at work in it.
fn row(pane: &str, actor: &Actor, end: Option<TurnEnd>, turn: u64) -> SidebarAgentSnapshot {
    let mut row = crate::sidebar::project_agents(
        serde_json::from_value(json!({"agents": [{
            "pane_id": pane, "agent": "claude", "agent_status": "idle", "state_change_seq": 1,
        }]}))
        .unwrap(),
    )
    .agents
    .remove(0);
    row.identity_label = "fix-login".into();
    row.lineage_session = actor.session.clone();
    row.changed_at_unix_ms = Some(turn + 5);
    match end {
        Some(end) => {
            row.set_activity("stopped");
            row.turn.ended = Some(end);
            row.turn.rested_start_unix_ms = Some(turn);
        }
        None => {
            row.set_activity("working");
            row.turn.started_at_unix_ms = Some(turn);
        }
    }
    row
}

/// c2: a child that ends its turn without a word gives its parent one cell
/// at once, which rings the resting parent and is given once; its first line
/// is the shape the conversation draws as the end's line. A stop of its next
/// turn is a new cell, and a report afterwards takes the cell back.
#[test]
fn a_pane_parent_is_told_once_when_its_child_ends_without_a_word() {
    let mut family = Family::new();
    family.child_row(Some(TurnEnd::Done), 20, |_| {});
    let rings = family.runtime.status_rings_due();
    assert!(
        rings.iter().any(|ring| ring.recipient == family.parent_id
            && ring.subjects.iter().any(|subject| subject == SUBJECT)),
        "the parent's doorbell rings for it: {rings:?}"
    );
    let told = family.told();
    assert_eq!(told.len(), 1, "{told:?}");
    assert!(
        told[0].starts_with("✓ fix-login\nfix-login ended its turn without a report"),
        "{}",
        told[0]
    );
    assert_eq!(
        hide_session::bell_line::end_notice_of(told[0].lines().next().unwrap())
            .map(|end| (end.stopped, end.name)),
        Some((false, "fix-login"))
    );
    family.runtime.drive_child_ends();
    assert!(family.told().is_empty(), "given once");

    family.child_row(Some(TurnEnd::Interrupted), 40, |_| {});
    let told = family.told();
    assert_eq!(told.len(), 1);
    assert!(
        told[0].starts_with("■ fix-login (interrupted)"),
        "{}",
        told[0]
    );

    family.letter("report", 60);
    family.runtime.drive_child_ends();
    assert!(!family.stands(), "its report is its word");
}

/// c2: no cell for a child that wrote its parent this turn (a report, a
/// question or a block), still works or waits on work it started, asks, or
/// is a mission's worker or checker; a progress letter is no word, and a
/// session with no parent tells no one.
#[test]
fn no_cell_for_a_child_that_spoke_works_asks_or_takes_part_in_a_mission() {
    for kind in ["report", "request", "block"] {
        let mut family = Family::new();
        family.letter(kind, 25);
        family.child_row(Some(TurnEnd::Done), 20, |_| {});
        assert!(!family.stands(), "{kind}");
    }
    let mut family = Family::new();
    family.letter("progress", 25);
    family.child_row(None, 20, |_| {});
    assert!(!family.stands(), "at work");
    family.child_row(Some(TurnEnd::Done), 20, |row| row.children_moving = true);
    assert!(!family.stands(), "its own children still work");
    family.child_row(Some(TurnEnd::Done), 20, |row| {
        row.demand = "question".into()
    });
    assert!(!family.stands(), "it asks");
    family.child_row(Some(TurnEnd::Done), 20, |_| {});
    assert!(family.stands(), "a progress letter is no report");

    for (worker, checker) in [(true, false), (false, true)] {
        let mut family = Family::new();
        let id = family.child_id.clone();
        let mission: crate::missions::Mission = serde_json::from_value(json!({
            "id": "mission-1", "title": "Fix", "project": "/repo", "device_id": NODE,
            "conductor": {"actor": family.parent, "agent_id": family.parent_id},
            "status": "running", "scope": "pr", "cap": 4,
            "created_at_unix_ms": 1, "updated_at_unix_ms": 1,
            "nodes": [{
                "key": "fix", "title": "Fix it", "kind": "change", "status": "working",
                "agent_id": if worker { json!(id) } else { json!(null) },
                "criteria": [{"key": "review", "kind": "review", "checkers": [
                    {"worker": {"agent": "codex"}, "agent_id": if checker { json!(id) } else { json!(null) }}
                ]}]
            }]
        }))
        .unwrap();
        family.runtime.missions.book.missions.push(mission);
        family.child_row(Some(TurnEnd::Done), 20, |_| {});
        assert!(!family.stands(), "worker {worker}, checker {checker}");
    }

    let mut family = Family::new();
    let root = pane_on(NODE, "w1:p3", "root-session");
    register(&mut family.ledger, &root);
    family.install();
    family.runtime.snapshot.navigator.agents = vec![row("w1:p3", &root, Some(TurnEnd::Done), 20)];
    family.runtime.drive_child_ends();
    let ledger = family.runtime.delivery_ledger.clone().ok();
    assert!(
        family.runtime.status_cells(ledger.as_deref()).is_empty(),
        "the operator's own session tells no one"
    );
}

/// c3: what the parent saw is the ledger's (`status_seen`), so a core
/// started again reads the same end again and gives nothing, even when it
/// reads the turn's start as the session's earlier request; a core whose
/// ledger never kept it being seen gives it.
#[test]
fn a_restart_neither_repeats_a_told_end_nor_loses_one_owed() {
    let mut family = Family::new();
    family.child_row(Some(TurnEnd::Done), 20, |_| {});
    assert_eq!(family.told().len(), 1);

    let mut seen = BTreeMap::new();
    seen.insert(SUBJECT.to_owned(), 20);
    family
        .ledger
        .status_seen
        .insert(family.parent_id.clone(), seen);
    family.runtime = runtime();
    family.install();
    family.child_row(Some(TurnEnd::Done), 18, |_| {});
    assert!(family.stands(), "the end is still owed");
    assert!(family.told().is_empty(), "and was seen before the restart");
    assert!(
        family.runtime.status_rings_due().is_empty(),
        "nothing rings again"
    );

    family.ledger.status_seen.clear();
    family.runtime = runtime();
    family.install();
    family.child_row(Some(TurnEnd::Done), 20, |_| {});
    assert_eq!(family.told().len(), 1, "an end never seen is given");
}

/// c2, c3 (Conductor's condition): a child whose pane went while its turn
/// worked is marked so in the ledger (`AgentRecord::left`) and told as
/// exited from it, after a restart too; an ended child an older ledger kept
/// without the mark, or one that wrote its parent that turn, tells nothing.
#[test]
fn a_child_whose_pane_went_mid_turn_is_told_from_the_ledger_and_an_older_ledger_tells_nothing() {
    let mut family = Family::new();
    let gone = [(
        family.child_id.clone(),
        crate::coordination::PaneGone::Left {
            working_since: Some(30),
        },
    )]
    .into();
    assert_eq!(
        crate::coordination::end_gone(&mut family.ledger, &gone, 50).len(),
        1
    );
    family.install();
    family.runtime.snapshot.navigator.agents.clear();
    family.runtime.drive_child_ends();
    let told = family.told();
    assert_eq!(told.len(), 1, "{told:?}");
    assert!(told[0].starts_with("■ "), "{}", told[0]);
    assert!(
        told[0].lines().next().unwrap().ends_with("(exited)"),
        "{}",
        told[0]
    );

    // The same ledger as a build before the mark wrote it: no mark.
    let mut older = family.ledger.clone();
    for record in &mut older.agents {
        let mut encoded = serde_json::to_value(&*record).unwrap();
        encoded.as_object_mut().unwrap().remove("left");
        *record = serde_json::from_value(encoded).unwrap();
    }
    assert!(older.agents.iter().all(|record| record.left.is_none()));
    family.ledger = older;
    family.runtime = runtime();
    family.install();
    family.runtime.drive_child_ends();
    let ledger = family.runtime.delivery_ledger.clone().ok();
    assert!(family.runtime.status_cells(ledger.as_deref()).is_empty());

    let mut family = Family::new();
    family.letter("report", 40);
    let gone = [(
        family.child_id.clone(),
        crate::coordination::PaneGone::Left {
            working_since: Some(30),
        },
    )]
    .into();
    crate::coordination::end_gone(&mut family.ledger, &gone, 50);
    family.install();
    family.runtime.drive_child_ends();
    assert!(!family.stands(), "its report that turn was its word");
}

/// The pane read that finds a working child's pane gone names when its turn
/// began, from the rows as they stood before the read; one at rest names none.
#[test]
fn a_pane_that_goes_mid_turn_carries_its_turns_start_to_the_ledger() {
    for (working, expected) in [(true, Some(30)), (false, None)] {
        let mut family = Family::new();
        let end = (!working).then_some(TurnEnd::Done);
        family.runtime.snapshot.navigator.agents = vec![row(CHILD, &family.child, end, 30)];
        let both: crate::sidebar::SessionSnapshotPayload = serde_json::from_value(json!({
            "agents": [], "panes": [{"pane_id": PARENT}, {"pane_id": CHILD}],
        }))
        .unwrap();
        let one: crate::sidebar::SessionSnapshotPayload = serde_json::from_value(json!({
            "agents": [], "panes": [{"pane_id": PARENT}],
        }))
        .unwrap();
        let _ = family.runtime.observe_delivery(NODE, &both, None, None);
        let _ = family.runtime.observe_delivery(NODE, &one, None, None);
        assert_eq!(
            family
                .runtime
                .delivery_registrations_gone()
                .get(&family.child_id),
            Some(&crate::coordination::PaneGone::Left {
                working_since: expected
            }),
            "working {working}"
        );
    }
}

/// A full set of cells refuses the end's cell; it is posted, alone, on the
/// first pass after a cell is taken back, with no other change to read it
/// again (engineering #15).
#[test]
fn an_end_a_full_set_of_cells_refused_is_posted_once_a_cell_is_taken_back() {
    let mut family = Family::new();
    for n in 0..crate::runtime::status_cells::POSTED_LIMIT {
        family
            .runtime
            .post_status(&family.parent, format!("filler:{n}"), "x".into(), false, 1)
            .expect("room");
    }
    family.child_row(Some(TurnEnd::Done), 20, |_| {});
    assert!(!family.stands(), "refused for room");
    family.runtime.snapshot_delta_payload(0);
    family.runtime.drive_child_ends();
    family.runtime.drive_child_ends();
    assert!(!family.stands(), "still full");

    family.runtime.retract_standing_status("filler:0");
    family.runtime.drive_child_ends();
    assert!(family.stands(), "posted once a cell went");
    assert_eq!(family.told().len(), 1);
}
