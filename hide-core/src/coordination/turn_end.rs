//! How a delegated child's turn ended, recorded once on its registration
//! by the store (`AgentRecord::end`): the one fact its parent is told from
//! (`runtime::child_ends`; docs/delivery/notices-persistence-watch.md, A
//! child that ends without a word).
//!
//! The core sees the end (a row at rest on nothing, or a pane that went
//! mid-turn) and hands it to the store (`Runtime::delivery_child_ends`),
//! which records it with whether the child spoke during that turn: whether
//! it sent its parent a ringing letter since the turn began, which the store
//! wrote on the registration with the letter itself (`AgentRecord::said_at`,
//! [`note_said`]), so neither how long the turn ran nor how long the ledger
//! keeps the letter changes the answer.

use serde::{Deserialize, Serialize};

use crate::delivery::ledger::{Ledger, Letter};
use crate::model::SessionEnd;

/// The last turn end of a registration, as its store recorded it.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct TurnEnd {
    /// When the turn began (the session's request, which a restart reads the
    /// same): with the registration, which end this is.
    pub turn: u64,
    pub end: SessionEnd,
    /// When it ended, as far as Hide knows.
    pub at: u64,
    /// It sent its parent a ringing letter during the turn: its parent is
    /// told nothing of it.
    pub spoke: bool,
}

/// `letter`, just written, is its sender's word to its parent when it rings
/// and goes from a registration to that registration's parent: the sender's
/// record keeps when ([`AgentRecord::said_at`](super::AgentRecord)).
pub(crate) fn note_said(ledger: &mut Ledger, letter: &Letter) {
    let (Some(from), Some(to)) = (letter.from.as_deref(), letter.to.as_deref()) else {
        return;
    };
    if !letter.rings() {
        return;
    }
    if let Some(record) = ledger
        .agents
        .iter_mut()
        .find(|record| record.id == from && record.parent.as_deref() == Some(to))
    {
        record.said_at = record.said_at.max(Some(letter.created_at_unix_ms));
    }
}

/// Records on each registration `ends` names the end the core saw, unless
/// its record holds that turn's end or a later one already, or it has no
/// parent to tell. Returns the ends it recorded.
pub(crate) fn record(
    ledger: &mut Ledger,
    ends: &std::collections::BTreeMap<String, TurnEnd>,
) -> Vec<(String, TurnEnd)> {
    let mut recorded = Vec::new();
    for (id, seen) in ends {
        if !unrecorded(ledger, id, seen) {
            continue;
        }
        let Some(record) = ledger.agents.iter_mut().find(|record| &record.id == id) else {
            continue;
        };
        let end = TurnEnd {
            spoke: record.said_at.is_some_and(|said| said >= seen.turn),
            ..*seen
        };
        record.end = Some(end);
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

    fn said_at(ledger: &Ledger, id: &str) -> Option<u64> {
        ledger.agents.iter().find(|record| record.id == id)?.said_at
    }

    /// S1: whether a turn spoke is the registration's own record of its
    /// word, kept with the letter, so a report the ledger let go of (a day
    /// after it finished, or for room) and a turn that ran past a day both
    /// read as they were.
    #[test]
    fn a_report_reads_as_spoken_however_long_the_turn_ran_or_the_letter_stayed() {
        let (mut ledger, parent, child, id) = family();
        let turn = 1_000;
        let later = turn + 3 * crate::delivery::RETENTION_MS;
        report(&mut ledger, &child, &parent, later - 10);
        assert_eq!(said_at(&ledger, &id), Some(later - 10));
        ledger.letters.clear();
        let ends = BTreeMap::from([(id.clone(), seen(turn))]);
        let recorded = record(&mut ledger, &ends);
        assert!(recorded[0].1.spoke, "its report is its word");
        assert!(record(&mut ledger, &ends).is_empty(), "recorded once");
    }

    /// A progress letter is no word; a letter to anyone but its parent is
    /// not one to its parent; a turn after the word is silent.
    #[test]
    fn only_a_ringing_letter_to_its_parent_since_the_turn_began_is_a_word() {
        let (mut ledger, parent, child, id) = family();
        crate::delivery::mailbox::apply(
            &mut ledger,
            &child,
            Some(&parent),
            &crate::delivery::mailbox::Command::Send {
                target: crate::coordination::PARENT.into(),
                intent: "progress".into(),
                body: "half way".into(),
                kind: "progress".into(),
                now: false,
                force: false,
            },
            500,
        )
        .expect("sent");
        assert_eq!(said_at(&ledger, &id), None, "progress");
        report(&mut ledger, &child, &parent, 900);
        let first = BTreeMap::from([(id.clone(), seen(1_000))]);
        assert!(
            !record(&mut ledger, &first)[0].1.spoke,
            "said before the turn"
        );
        report(&mut ledger, &child, &parent, 2_002);
        let second = BTreeMap::from([(id.clone(), seen(2_000))]);
        assert!(unrecorded(&ledger, &id, &seen(2_000)));
        assert!(record(&mut ledger, &second)[0].1.spoke);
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
        assert!(record(&mut ledger, &ends).is_empty());
    }
}
