//! How a delegated child's turn ended, judged once, in the store's upkeep,
//! and kept on its registration (`AgentRecord::end`): the one fact its
//! parent is told from (`runtime::child_ends`; docs/delivery/
//! notices-persistence-watch.md, A child that ends without a word).
//!
//! The core sees the end (a row at rest on nothing, or a pane that went
//! mid-turn) and hands it to the store (`Runtime::delivery_child_ends`); the
//! store judges it in the same ledger change that records it, against the
//! letters the child sent its parent during that turn, while they are
//! still there: a finished letter leaves the ledger a day after it finished
//! (`delivery::RETENTION_MS`), so a turn judged later could read as silent.
//! A turn that began longer ago than that, which only a core that was off
//! for that long sees, counts as spoken: nothing proves it silent, and its
//! parent is never told an end Hide cannot judge.

use serde::{Deserialize, Serialize};

use crate::delivery::RETENTION_MS;
use crate::delivery::ledger::Ledger;
use crate::model::SessionEnd;

/// The last turn end of a registration, as its store judged it.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct TurnEnd {
    /// When the turn began (the session's request, which a restart reads the
    /// same): with the registration, which end this is.
    pub turn: u64,
    pub end: SessionEnd,
    /// When it ended, as far as Hide knows.
    pub at: u64,
    /// It sent its parent a ringing letter (`Letter::rings`) during the
    /// turn, or the turn began too long ago to know: its parent is told
    /// nothing of it.
    pub spoke: bool,
}

/// Records on each registration `ends` names the end the core saw, unless
/// its record holds that turn's end or a later one already, or it has no
/// parent to tell. Returns the ends it recorded.
pub(crate) fn record(
    ledger: &mut Ledger,
    ends: &std::collections::BTreeMap<String, TurnEnd>,
    now: u64,
) -> Vec<(String, TurnEnd)> {
    let mut recorded = Vec::new();
    for (id, seen) in ends {
        let Some(at) = ledger.agents.iter().position(|record| &record.id == id) else {
            continue;
        };
        let record = &ledger.agents[at];
        if record.end.is_some_and(|end| end.turn >= seen.turn) {
            continue;
        }
        let Some(parent) = record
            .parent
            .as_deref()
            .and_then(|parent| ledger.agents.iter().find(|record| record.id == parent))
        else {
            continue;
        };
        let child = &record.actor;
        let spoke = now.saturating_sub(seen.turn) >= RETENTION_MS
            || ledger.letters.iter().any(|letter| {
                letter.created_at_unix_ms >= seen.turn
                    && letter.rings()
                    && letter.sender.same_identity(child)
                    && letter.recipient.same_identity(&parent.actor)
            });
        let end = TurnEnd { spoke, ..*seen };
        ledger.agents[at].end = Some(end);
        recorded.push((id.clone(), end));
    }
    recorded
}

/// Whether the store has still to record `seen` on registration `id`: the
/// registration and its parent are there, and its record holds no end of
/// that turn or a later one ([`record`]'s own reading).
pub(crate) fn unrecorded(ledger: &Ledger, id: &str, seen: &TurnEnd) -> bool {
    ledger.agents.iter().any(|record| {
        record.id == id
            && record.end.is_none_or(|end| end.turn < seen.turn)
            && record
                .parent
                .as_deref()
                .is_some_and(|parent| ledger.agents.iter().any(|record| record.id == parent))
    })
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use crate::coordination::started::tests::{Child, pane_on, register, spawn};

    const NODE: &str = crate::node::TEST_NODE;

    fn family() -> (
        Ledger,
        crate::delivery::Actor,
        crate::delivery::Actor,
        String,
    ) {
        let mut ledger = Ledger {
            version: 1,
            next_id: 1,
            ..Default::default()
        };
        let parent = pane_on(NODE, "w1:p1", "parent-session");
        let parent_id = register(&mut ledger, &parent);
        let at = Child {
            machine: NODE,
            pane: "w1:p2",
            session: "child-session",
        };
        spawn(&mut ledger, &parent, &parent_id, true, None, "fix", at).unwrap();
        let child = pane_on(NODE, "w1:p2", "child-session");
        let child_id = ledger
            .agents
            .iter()
            .find(|record| record.actor.same_identity(&child))
            .unwrap()
            .id
            .clone();
        (ledger, parent, child, child_id)
    }

    fn seen(turn: u64) -> TurnEnd {
        TurnEnd {
            turn,
            end: SessionEnd::Done,
            at: turn + 5,
            spoke: false,
        }
    }

    fn report(
        ledger: &mut Ledger,
        child: &crate::delivery::Actor,
        parent: &crate::delivery::Actor,
        at: u64,
    ) {
        crate::delivery::mailbox::apply(
            ledger,
            child,
            Some(parent),
            &crate::delivery::mailbox::Command::Send {
                target: crate::coordination::PARENT.into(),
                intent: format!("report-{at}"),
                body: "done".into(),
                kind: "report".into(),
                now: false,
                force: false,
            },
            at,
        )
        .expect("sent");
    }

    /// S1: the judgment is made once, when the end is seen, so a report the
    /// ledger lets go of a day later never turns the end silent.
    #[test]
    fn a_report_judged_at_the_end_stays_spoken_after_its_letter_leaves_the_ledger() {
        let (mut ledger, parent, child, id) = family();
        let turn = 1_000;
        report(&mut ledger, &child, &parent, turn + 2);
        let ends = BTreeMap::from([(id.clone(), seen(turn))]);
        let recorded = record(&mut ledger, &ends, turn + 10);
        assert_eq!(recorded.len(), 1);
        assert!(recorded[0].1.spoke, "its report is its word");

        // A day after it finished, the ledger lets it go (`Ledger::cleanup`).
        ledger.letters.clear();
        let later = turn + RETENTION_MS / 2;
        assert!(record(&mut ledger, &ends, later).is_empty(), "judged once");
        let end = ledger
            .agents
            .iter()
            .find(|record| record.id == id)
            .unwrap()
            .end;
        assert!(end.is_some_and(|end| end.spoke));
    }

    #[test]
    fn a_silent_turn_is_recorded_silent_and_a_later_turn_replaces_it() {
        let (mut ledger, parent, child, id) = family();
        let first = BTreeMap::from([(id.clone(), seen(1_000))]);
        assert!(!record(&mut ledger, &first, 1_010)[0].1.spoke);
        assert!(!unrecorded(&ledger, &id, &seen(1_000)));
        assert!(
            record(&mut ledger, &first, 1_020).is_empty(),
            "the same end once"
        );

        report(&mut ledger, &child, &parent, 2_002);
        let second = BTreeMap::from([(id.clone(), seen(2_000))]);
        assert!(unrecorded(&ledger, &id, &seen(2_000)));
        assert!(record(&mut ledger, &second, 2_010)[0].1.spoke);
    }

    /// A turn that began longer ago than letters are kept is never judged
    /// silent: its letters may be gone.
    #[test]
    fn a_turn_seen_after_its_letters_may_have_left_counts_as_spoken() {
        let (mut ledger, _, _, id) = family();
        let ends = BTreeMap::from([(id, seen(1_000))]);
        assert!(record(&mut ledger, &ends, 1_000 + RETENTION_MS)[0].1.spoke);
    }

    #[test]
    fn a_registration_with_no_parent_records_nothing() {
        let (mut ledger, parent, _, _) = family();
        let parent_id = ledger
            .agents
            .iter()
            .find(|record| record.actor.same_identity(&parent))
            .unwrap()
            .id
            .clone();
        let ends = BTreeMap::from([(parent_id.clone(), seen(1_000))]);
        assert!(!unrecorded(&ledger, &parent_id, &seen(1_000)));
        assert!(record(&mut ledger, &ends, 1_010).is_empty());
    }
}
