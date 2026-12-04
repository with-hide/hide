//! A delegated child that ends its turn without a word to its parent
//! (docs/delivery/notices-persistence-watch.md, A child that ends without a
//! word; operator decision 2026-12-03): the store records the end on its
//! registration, judged once (`coordination::turn_end`), and an agent in a
//! pane gets one Hide cell about it, which its doorbell rings and a restart
//! neither repeats nor loses; a mission's own, a parentless session and a
//! child still at work or asking give none. The Hide Bot thread's side is in
//! `runtime/desk/parent.rs`.

use std::collections::BTreeMap;
use std::sync::Arc;

use serde_json::json;

use super::*;
use crate::coordination::started::tests::{Child, pane_on, register, spawn};
use crate::delivery::Actor;
use crate::delivery::ledger::Ledger;
use crate::model::SessionEnd;
use crate::model::{SidebarAgentSnapshot, TurnEnd};

const NODE: &str = crate::node::TEST_NODE;
const PARENT: &str = "w1:p1";
const CHILD: &str = "w1:p2";
const GRAND: &str = "w1:p3";
const SUBJECT: &str = "end:w1:p2";
/// The store's clock in these tests.
const NOW: u64 = 1_000;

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
        self.runtime
            .snapshot
            .navigator
            .agents
            .retain(|row| row.pane_id != CHILD);
        self.runtime.snapshot.navigator.agents.push(row);
        self.settle();
    }

    /// A pass; the store records the ends it saw and ends the registrations
    /// whose pane went, as its worker does; then the pass that tells.
    fn settle(&mut self) {
        self.runtime.drive_child_ends(NOW);
        let seen = self.runtime.delivery_child_ends();
        let gone = self.runtime.delivery_registrations_gone();
        let recorded = crate::coordination::turn_end::record(&mut self.ledger, &seen);
        let ended = crate::coordination::end_gone(&mut self.ledger, &gone, NOW);
        if !recorded.is_empty() || !ended.is_empty() {
            self.install();
        }
        self.runtime.drive_child_ends(NOW);
    }

    /// The child's pane goes while its row, as `doing` leaves it, worked on
    /// a turn that began at 30; then the store and the pass.
    fn pane_goes(&mut self, doing: impl FnOnce(&mut SidebarAgentSnapshot)) {
        let mut working = row(CHILD, &self.child, None, 30);
        doing(&mut working);
        self.leaves(working);
        self.settle();
    }

    /// The child's pane goes while its row is `last`: the read before lists
    /// it, the read after does not, and its row goes with it.
    fn leaves(&mut self, last: SidebarAgentSnapshot) {
        let rows = &mut self.runtime.snapshot.navigator.agents;
        rows.retain(|row| row.pane_id != CHILD);
        rows.push(last);
        let read = |panes: &[&str]| -> crate::sidebar::SessionSnapshotPayload {
            serde_json::from_value(json!({
                "agents": [],
                "panes": panes.iter().map(|pane| json!({"pane_id": pane})).collect::<Vec<_>>(),
            }))
            .unwrap()
        };
        let _ = self
            .runtime
            .observe_delivery(NODE, &read(&[PARENT, CHILD, GRAND]), None, None);
        let _ = self
            .runtime
            .observe_delivery(NODE, &read(&[PARENT, GRAND]), None, None);
        self.runtime
            .snapshot
            .navigator
            .agents
            .retain(|row| row.pane_id != CHILD);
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
pub(super) fn row(
    pane: &str,
    actor: &Actor,
    end: Option<TurnEnd>,
    turn: u64,
) -> SidebarAgentSnapshot {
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
    row.turn.number = turn;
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
/// turn is a new cell; its next turn takes the cell back, and gives none
/// when it reports.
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
    family.runtime.drive_child_ends(NOW);
    assert!(family.told().is_empty(), "given once");

    family.child_row(Some(TurnEnd::Interrupted), 40, |_| {});
    let told = family.told();
    assert_eq!(told.len(), 1);
    assert!(
        told[0].starts_with("■ fix-login (interrupted)"),
        "{}",
        told[0]
    );

    family.child_row(None, 55, |_| {});
    assert!(!family.stands(), "at work again, the cell goes");
    family.letter("report", 60);
    family.child_row(Some(TurnEnd::Done), 55, |_| {});
    assert!(!family.stands(), "its report that turn is its word");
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
        row.demand = "question".into();
        row.turn.phase = crate::model::TurnPhase::Asking;
        row.user_turn = Some(hide_session::turns::UserTurnFact {
            kind: hide_session::turns::UserTurnKind::Question,
            content: None,
        });
    });
    assert!(!family.stands(), "it asks with its own prompt");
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
    family.runtime.drive_child_ends(NOW);
    let ledger = family.runtime.delivery_ledger.clone().ok();
    assert!(
        family.runtime.status_cells(ledger.as_deref()).is_empty(),
        "the operator's own session tells no one"
    );
}

/// mission-130 child-rewake: a question Hide read from the words of a turn
/// that ended (Hide AI judged the end a question, or the core laid a
/// question of the session's record on the resting row) is what that turn
/// said, not a prompt: a child that wrote its parent in the turn gives no
/// cell for it, and one that did not is told by its end once, whether the
/// reading came before the end was seen or after. A plan review the core
/// lays is its own question and still holds the turn.
#[test]
fn a_question_read_from_a_childs_words_is_told_with_its_turns_end_once() {
    let judged: fn(&mut SidebarAgentSnapshot) = |row| row.demand = "question".into();
    let laid: fn(&mut SidebarAgentSnapshot) = |row| {
        row.demand = "question".into();
        row.user_turn = Some(hide_session::turns::UserTurnFact {
            kind: hide_session::turns::UserTurnKind::Question,
            content: None,
        });
        row.ask_subject = Some(crate::model::AskSubject::OpenAsk {
            id: "m1".into(),
            line: "Move the flaky issues to the private repository?".into(),
            quote: None,
        });
    };
    for (name, reading) in [("judged", judged), ("laid", laid)] {
        let mut family = Family::new();
        family.letter("report", 25);
        family.child_row(Some(TurnEnd::Done), 20, reading);
        assert!(!family.stands(), "{name}: its report was its word");

        let mut family = Family::new();
        family.child_row(Some(TurnEnd::Done), 20, reading);
        let told = family.told();
        assert_eq!(told.len(), 1, "{name}: read before the end: {told:?}");
        assert!(
            told[0].contains("ended its turn without a report"),
            "{name}"
        );

        let mut family = Family::new();
        family.child_row(Some(TurnEnd::Done), 20, |_| {});
        assert_eq!(family.told().len(), 1, "{name}");
        family.child_row(Some(TurnEnd::Done), 20, reading);
        assert!(family.told().is_empty(), "{name}: read after the end");
    }

    let mut family = Family::new();
    family.child_row(Some(TurnEnd::Done), 20, |row| {
        row.demand = "question".into();
        row.user_turn = Some(hide_session::turns::UserTurnFact {
            kind: hide_session::turns::UserTurnKind::Question,
            content: None,
        });
        row.ask_subject = Some(crate::model::AskSubject::PlanReview { steps: 3 });
    });
    assert!(!family.stands(), "a plan review waits");
}

/// c3: what the parent saw is the ledger's (`status_seen`), and the end is
/// the ledger's too, so a core started again reads the same end again and
/// gives nothing, even when it reads the turn's start as the session's
/// earlier request; a core whose ledger never kept it being seen gives it.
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
    family.child_row(Some(TurnEnd::Done), 20, |row| {
        row.turn.rested_start_unix_ms = Some(18);
    });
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

/// c2, c3, review round 1 (S5): a child whose pane goes while its turn works
/// and asks nothing has its exit recorded by the store and its parent told
/// from it, once nothing it delegated still works; a ledger without the
/// record (an older build's) tells nothing, nor does a child that wrote its
/// parent that turn or asked as its pane went.
#[test]
fn a_child_whose_pane_went_mid_turn_is_told_once_what_it_started_rests() {
    let mut family = Family::new();
    let at = Child {
        machine: NODE,
        pane: GRAND,
        session: "grand-session",
    };
    let child = family.child.clone();
    let child_id = family.child_id.clone();
    spawn(&mut family.ledger, &child, &child_id, true, None, "sub", at).unwrap();
    family.install();
    let grand = pane_on(NODE, GRAND, "grand-session");
    family
        .runtime
        .snapshot
        .navigator
        .agents
        .push(row(GRAND, &grand, None, 25));
    family.pane_goes(|_| {});
    let end = family
        .ledger
        .agents
        .iter()
        .find(|record| record.id == family.child_id)
        .and_then(|record| record.end);
    assert!(
        end.is_some_and(|end| end.end == SessionEnd::Exited && end.turn == 30 && !end.spoke),
        "{end:?}"
    );
    assert!(!family.stands(), "what it delegated still works");

    family.runtime.snapshot.navigator.agents = vec![row(GRAND, &grand, Some(TurnEnd::Done), 25)];
    family.settle();
    let told = family.told();
    assert_eq!(told.len(), 1, "{told:?}");
    assert!(
        told[0].lines().next().unwrap().ends_with("(exited)"),
        "{}",
        told[0]
    );

    // The same ledger as a build before the record wrote it.
    let mut older = family.ledger.clone();
    for record in &mut older.agents {
        let mut encoded = serde_json::to_value(&*record).unwrap();
        encoded.as_object_mut().unwrap().remove("end");
        *record = serde_json::from_value(encoded).unwrap();
    }
    family.ledger = older;
    family.runtime = runtime();
    family.install();
    family.settle();
    let ledger = family.runtime.delivery_ledger.clone().ok();
    assert!(family.runtime.status_cells(ledger.as_deref()).is_empty());

    let mut family = Family::new();
    family.letter("report", 40);
    family.pane_goes(|_| {});
    assert!(!family.stands(), "its report that turn was its word");

    let mut family = Family::new();
    family.pane_goes(|row| row.demand = "approval".into());
    assert!(
        family.runtime.delivery_child_ends().is_empty(),
        "it asked as its pane went"
    );
    assert!(!family.stands());
}

/// The pane read that finds a working child's pane gone hands the store its
/// exit, from the rows as they stood before the read; one at rest hands
/// none.
#[test]
fn a_pane_that_goes_mid_turn_hands_the_store_its_exit() {
    for (working, expected) in [(true, Some(30)), (false, None)] {
        let mut family = Family::new();
        let end = (!working).then_some(TurnEnd::Done);
        family.leaves(row(CHILD, &family.child, end, 30));
        let exit = family
            .runtime
            .delivery_child_ends()
            .get(&family.child_id)
            .filter(|end| end.end == SessionEnd::Exited)
            .map(|end| end.turn);
        assert_eq!(exit, expected, "working {working}");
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
    family.runtime.drive_child_ends(NOW);
    family.runtime.drive_child_ends(NOW);
    assert!(!family.stands(), "still full");

    family.runtime.retract_standing_status("filler:0");
    family.runtime.drive_child_ends(NOW);
    assert!(family.stands(), "posted once a cell went");
    assert_eq!(family.told().len(), 1);
}

/// Review round 2: the pass reads the rows the core applies, not the last
/// snapshot a window took, so an end is seen with no window open.
#[test]
fn an_end_is_seen_while_no_window_takes_the_rows() {
    let mut family = Family::new();
    family.child_row(None, 20, |_| {});
    family.runtime.snapshot_delta_payload(0);
    family.runtime.drive_child_ends(NOW);
    family.child_row(Some(TurnEnd::Done), 20, |_| {});
    assert_eq!(family.told().len(), 1, "no snapshot taken since");
}

/// Review round 2 (S5): an end waits while anything below the child in the
/// lineage works or asks, a grandchild's child included, or sits on a
/// machine out of reach, so nothing says it rests.
#[test]
fn an_end_waits_while_work_below_it_goes_on_anywhere_in_the_lineage() {
    let mut family = Family::new();
    let grand = pane_on(NODE, GRAND, "grand-session");
    let deeper = pane_on(NODE, "w1:p4", "deeper-session");
    let (child, child_id) = (family.child.clone(), family.child_id.clone());
    let at = |pane, session| Child {
        machine: NODE,
        pane,
        session,
    };
    spawn(
        &mut family.ledger,
        &child,
        &child_id,
        true,
        None,
        "sub",
        at(GRAND, "grand-session"),
    )
    .unwrap();
    let grand_id = family
        .ledger
        .agents
        .iter()
        .find(|record| record.actor.same_identity(&grand))
        .unwrap()
        .id
        .clone();
    spawn(
        &mut family.ledger,
        &grand,
        &grand_id,
        true,
        None,
        "deeper",
        at("w1:p4", "deeper-session"),
    )
    .unwrap();
    family.install();
    let rows = |deeper_end| {
        vec![
            row(GRAND, &grand, Some(TurnEnd::Done), 15),
            row("w1:p4", &deeper, deeper_end, 16),
        ]
    };
    family.runtime.snapshot.navigator.agents = rows(None);
    family.child_row(Some(TurnEnd::Done), 20, |_| {});
    assert!(!family.stands(), "its grandchild's child still works");
    family.runtime.snapshot.navigator.agents = rows(Some(TurnEnd::Done));
    family.child_row(Some(TurnEnd::Done), 20, |_| {});
    assert!(family.stands(), "everything below rests");

    // A child on a machine out of reach shows no row: nothing says it rests.
    let mut family = Family::new();
    let away = pane_on("device-away", "w2:p1", "away-session");
    let at = Child {
        machine: "device-away",
        pane: "w2:p1",
        session: "away-session",
    };
    let (child, child_id) = (family.child.clone(), family.child_id.clone());
    spawn(
        &mut family.ledger,
        &child,
        &child_id,
        true,
        None,
        "away",
        at,
    )
    .unwrap();
    assert!(
        family
            .ledger
            .agents
            .iter()
            .any(|record| record.actor.same_identity(&away))
    );
    family.install();
    family.child_row(Some(TurnEnd::Done), 20, |_| {});
    assert!(!family.stands(), "work out of reach may still go on");
}

/// The panes of this machine's engine read once: `panes`, and the agents
/// `agents` names in theirs, by pane and session.
fn read_panes(family: &mut Family, panes: &[&str], agents: &[(&str, &str)]) {
    let _ = family
        .runtime
        .observe_delivery(NODE, &foreground_read(panes, agents, &[]), None, None);
}

fn foreground_read(
    panes: &[&str],
    agents: &[(&str, &str)],
    shells: &[&str],
) -> crate::sidebar::SessionSnapshotPayload {
    let agents: Vec<_> = agents
        .iter()
        .map(|(pane, session)| {
            let mut agent = super::agent_sleep::delivery_agent(pane, pane, "claude", session);
            if session.is_empty() {
                agent.as_object_mut().unwrap().remove("lineage_session");
            }
            agent
        })
        .collect();
    let mut read: crate::sidebar::SessionSnapshotPayload = serde_json::from_value(json!({
        "agents": agents,
        "panes": panes.iter().map(|pane| json!({"pane_id": pane})).collect::<Vec<_>>(),
    }))
    .unwrap();
    for pane in &mut read.panes {
        pane.shell_foreground = shells.contains(&pane.pane_id.as_str());
    }
    read
}

/// Review round 3 (S1): a turn is judged while its row still rests on it,
/// so a word the child sends after it, its next turn's, does not make the
/// silent turn spoken however late the store records it.
#[test]
fn a_turn_is_judged_silent_before_a_later_word_lands() {
    let mut family = Family::new();
    let resting = row(CHILD, &family.child, Some(TurnEnd::Done), 20);
    family.runtime.snapshot.navigator.agents.push(resting);
    family.runtime.drive_child_ends(NOW);
    family.letter("report", 45);
    family.settle();
    let end = family
        .ledger
        .agents
        .iter()
        .find(|record| record.id == family.child_id)
        .and_then(|record| record.end)
        .expect("recorded");
    assert_eq!((end.turn, end.spoke), (20, false));
    assert_eq!(family.told().len(), 1);
}

/// Verify round 3 (Codex CLI, twice): an agent can show its last turn's end for
/// a moment after Hide sent its brief and before it set to work. A rest
/// while input Hide sent waits for the child's own record of it ends no
/// turn; once its record took the brief, its turn's end is told.
#[test]
fn a_rest_before_the_child_took_its_brief_ends_no_turn() {
    use crate::delivery::typed::{SendRoute, TypedInput};
    let mut family = Family::new();
    let child_id = family.child_id.clone();
    let brief = |ledger: &mut Ledger| {
        ledger
            .spawns
            .iter_mut()
            .find(|spawn| spawn.child.as_deref() == Some(child_id.as_str()))
            .expect("the child's spawn")
            .brief_input
            .get_or_insert_with(Default::default)
            .clone_from(&TypedInput {
                attempts: 1,
                typed_at_unix_ms: 15,
                route: SendRoute::Launch,
                ..Default::default()
            });
    };
    brief(&mut family.ledger);
    family.install();
    family.child_row(Some(TurnEnd::Done), 15, |_| {});
    assert!(
        family.told().is_empty() && !family.stands(),
        "not taken yet"
    );

    let spawn = family
        .ledger
        .spawns
        .iter_mut()
        .find(|spawn| spawn.child.as_deref() == Some(child_id.as_str()))
        .unwrap();
    spawn.brief_input.as_mut().unwrap().confirmed_at_unix_ms = Some(16);
    family.install();
    family.child_row(None, 16, |_| {});
    family.child_row(Some(TurnEnd::Done), 16, |_| {});
    assert_eq!(family.told().len(), 1, "the turn on the brief ended");
}

/// Review rounds 3 and 4 (S5): a registration with no row holds its
/// parent's end until a read of its machine's panes no longer lists its
/// pane: before any read, while a read lists the pane without its session's
/// row, and on a machine never read; the read that drops it moves the pass.
#[test]
fn a_registration_with_no_row_holds_the_end_until_its_pane_is_read_gone() {
    let mut family = Family::new();
    let (child, child_id) = (family.child.clone(), family.child_id.clone());
    let here = Child {
        machine: NODE,
        pane: GRAND,
        session: "grand-session",
    };
    spawn(
        &mut family.ledger,
        &child,
        &child_id,
        true,
        None,
        "sub",
        here,
    )
    .unwrap();
    family.install();
    family.child_row(Some(TurnEnd::Done), 20, |_| {});
    assert!(!family.stands(), "this machine's panes not read yet");
    read_panes(&mut family, &[PARENT, CHILD, GRAND], &[]);
    family.settle();
    assert!(!family.stands(), "a listed pane with no agent seen yet");
    read_panes(&mut family, &[PARENT, CHILD], &[]);
    family.settle();
    assert!(family.stands(), "the pane was read gone");

    // In a pane that stays, a shell proves departure only after the
    // registration's own session was seen there.
    let mut family = Family::new();
    let (child, child_id) = (family.child.clone(), family.child_id.clone());
    spawn(
        &mut family.ledger,
        &child,
        &child_id,
        true,
        None,
        "sub",
        Child {
            machine: NODE,
            pane: GRAND,
            session: "grand-session",
        },
    )
    .unwrap();
    family.install();
    family.child_row(Some(TurnEnd::Done), 20, |_| {});
    read_panes(
        &mut family,
        &[PARENT, CHILD, GRAND],
        &[(GRAND, "grand-session")],
    );
    family.settle();
    assert!(
        !family.stands(),
        "its agent is in its pane, its row not yet"
    );
    read_panes(&mut family, &[PARENT, CHILD, GRAND], &[(GRAND, "")]);
    family.settle();
    assert!(!family.stands(), "the pane's agent has no proven identity");
    read_panes(&mut family, &[PARENT, CHILD, GRAND], &[]);
    family.settle();
    assert!(
        !family.stands(),
        "a pane newly listed without foreground facts"
    );
    let _ = family.runtime.observe_delivery(
        NODE,
        &foreground_read(&[PARENT, CHILD, GRAND], &[], &[GRAND]),
        None,
        None,
    );
    family.settle();
    assert!(family.stands(), "a shell is left in its pane");

    let mut family = Family::new();
    let (child, child_id) = (family.child.clone(), family.child_id.clone());
    let far = Child {
        machine: "device-b",
        pane: "w2:p1",
        session: "far-session",
    };
    spawn(
        &mut family.ledger,
        &child,
        &child_id,
        true,
        None,
        "far",
        Child { ..far },
    )
    .unwrap();
    let registration = family
        .ledger
        .agents
        .iter_mut()
        .find(|record| record.machine == far.machine)
        .unwrap();
    registration.actor.pane_id = registration.pane_on(NODE);
    family.install();
    read_panes(&mut family, &[PARENT, CHILD], &[]);
    family.child_row(Some(TurnEnd::Done), 20, |_| {});
    assert!(!family.stands(), "a machine never read");

    family
        .runtime
        .snapshot
        .ui_state
        .device_registrations
        .push(crate::model::DeviceRegistration {
            id: far.machine.into(),
            label: "Test device".into(),
            origin: crate::model::LinkOrigin::Inbound,
            host_consent: None,
        });
    family
        .runtime
        .snapshot
        .status
        .remote
        .push(crate::model::RemoteStatusSnapshot {
            target_id: far.machine.into(),
            state: "connected".into(),
            message: None,
            files: crate::model::RemoteFileListSnapshot::idle(),
            catalog: Default::default(),
            session: None,
            unreachable_since_unix_ms: None,
        });
    let read = |family: &mut Family, agents: &[(&str, &str)], shells: &[&str]| {
        let _ = family.runtime.observe_delivery(
            far.machine,
            &foreground_read(&[far.pane], agents, shells),
            None,
            None,
        );
        family.settle();
    };
    read(&mut family, &[(far.pane, far.session)], &[]);
    assert!(!family.stands(), "the core saw this device's session");
    family.runtime.ingest_remote_session(
        far.machine,
        Err(crate::live::SessionFetchError::Unreachable(
            "connection ended".into(),
        )),
    );
    family.settle();
    assert!(!family.stands(), "a dropped connection proves no departure");
    family
        .runtime
        .ingest_remote_session(far.machine, Ok(super::device_catalog::session(Vec::new())));
    family.runtime.begin_delivery_pane_read(far.machine);
    read(&mut family, &[], &[]);
    assert!(!family.stands(), "the new connection knows only the pane");
    read(&mut family, &[], &[far.pane]);
    assert_eq!(family.told().len(), 1, "the new connection read the shell");
    read(&mut family, &[], &[far.pane]);
    assert!(
        family.told().is_empty(),
        "the parent's end was already told"
    );
}
