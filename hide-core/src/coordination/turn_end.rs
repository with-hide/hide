//! How a delegated child's turn ended, recorded once on its registration
//! by the store (`AgentRecord::end`): the one fact its parent is told from
//! (`runtime::child_ends`; docs/delivery/notices-persistence-watch.md, A
//! child that ends without a word).
//!
//! The core sees the end (a row at rest on nothing, or a pane that went
//! mid-turn), judges whether the child spoke during the turn
//! (its last ringing letter to its parent, `AgentRecord::said_at`, is no
//! older than the turn), and hands it to the store
//! (`Runtime::delivery_child_ends`), which records it. The store writes
//! `said_at` in the same change as each such letter ([`note_said`]) and
//! publishes the ledger before the send returns, so a report sent before
//! the turn ended is always read, and a later turn's cannot be: the turn is
//! judged while its row still rests on it. Neither how long the turn ran nor
//! how long the ledger keeps the letter changes the answer.

use serde::{Deserialize, Serialize};

use crate::delivery::ledger::{Ledger, Letter};
use crate::model::SessionEnd;

/// The last turn end of a registration, as its store recorded it.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct TurnEnd {
    /// The number assigned by the core's turn reader, with the registration
    /// identifying one end.
    pub turn: u64,
    /// The earliest report that counts, normally the turn's start.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub began_at: Option<u64>,
    pub end: SessionEnd,
    /// When it ended, as far as Hide knows.
    pub at: u64,
    /// It sent its parent a ringing letter during the turn: its parent is
    /// told nothing of it.
    pub spoke: bool,
    /// The operator's stop of its mission interrupted it: its parent, which
    /// that stop held too, is told nothing of it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub cut: bool,
}

/// `letter`, just written, is its sender's word to its parent when it rings
/// (`Ledger::rings`) and goes from a registration to that registration's
/// parent: the sender's record keeps when
/// ([`AgentRecord::said_at`](super::AgentRecord)). A parent is no delegated
/// child of its own child, so no turn of it is read here.
pub(crate) fn note_said(ledger: &mut Ledger, letter: &Letter) {
    let (Some(from), Some(to)) = (letter.from.as_deref(), letter.to.as_deref()) else {
        return;
    };
    if !ledger.rings(letter, |_| false) {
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

/// Whether registration `record` spoke to its parent during the turn that
/// began at `began_at`.
pub(crate) fn spoke(record: &super::AgentRecord, began_at: Option<u64>) -> bool {
    began_at
        .zip(record.said_at)
        .is_some_and(|(began, said)| said >= began)
}

/// Reads `said_at` again from the letters the ledger holds for each
/// registration `ids` names: a ledger written before `said_at` (filled once
/// when it loads, so a report already sent this turn still counts), and a
/// child a hand-over gave a new parent (what it said to the old one was not
/// said to this one, unless the letter was handed on with it).
pub(crate) fn said_from_letters(ledger: &mut Ledger, ids: &std::collections::BTreeSet<String>) {
    if ids.is_empty() {
        return;
    }
    let mut last: std::collections::HashMap<(&str, &str), u64> = std::collections::HashMap::new();
    for letter in ledger
        .letters
        .iter()
        .filter(|letter| ledger.rings(letter, |_| false))
    {
        if let (Some(from), Some(to)) = (letter.from.as_deref(), letter.to.as_deref()) {
            let at = last.entry((from, to)).or_default();
            *at = (*at).max(letter.created_at_unix_ms);
        }
    }
    let said: Vec<(usize, Option<u64>)> = ledger
        .agents
        .iter()
        .enumerate()
        .filter(|(_, record)| ids.contains(&record.id))
        .map(|(at, record)| {
            let parent = record.parent.as_deref().unwrap_or_default();
            (at, last.get(&(record.id.as_str(), parent)).copied())
        })
        .collect();
    for (at, said) in said {
        ledger.agents[at].said_at = said;
    }
}

/// Saves the changed turns on their registrations in the end upkeep transaction.
pub(crate) fn checkpoint(
    ledger: &mut Ledger,
    turns: &std::collections::BTreeMap<String, crate::agent_state::agent_turn::TurnCheckpoint>,
) -> bool {
    let mut changed = false;
    for agent in &mut ledger.agents {
        if let Some(&turn) = turns.get(&agent.id)
            && !agent.ended
            && agent.child_turn != Some(turn)
        {
            agent.child_turn = Some(turn);
            changed = true;
        }
    }
    changed
}

/// Records on each registration `ends` names the end the core saw, as the
/// core judged it, unless its record holds that turn's end or a later one
/// already, or it has no parent to tell. A turn the core judged spoken is
/// silent when the registration's word no longer says so: a hand-over in
/// the same upkeep gave it a parent its word did not reach. Returns the ends
/// it recorded.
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
            spoke: seen.spoke && spoke(record, seen.began_at),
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
            began_at: Some(turn),
            end: SessionEnd::Done,
            at: turn + 5,
            spoke: false,
            cut: false,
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
        assert!(
            spoke(of(&ledger, &id), Some(turn)),
            "its report is its word"
        );
        let ends = BTreeMap::from([(id.clone(), seen(turn))]);
        assert_eq!(record(&mut ledger, &ends).len(), 1);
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
        assert!(
            !spoke(of(&ledger, &id), Some(1_000)),
            "said before the turn"
        );
        report(&mut ledger, &child, &parent, 2_002);
        assert!(spoke(of(&ledger, &id), Some(2_000)));
    }

    /// Review round 3 (S1): a ledger an earlier build wrote has no record of
    /// a child's word; the store reads it from its letters when it opens the
    /// file (`LedgerStore::open`, for each registration with a parent and
    /// none), so a report already sent this turn still counts, and a child
    /// that said nothing stays silent.
    #[test]
    fn a_ledger_from_before_the_word_was_kept_reads_it_from_its_letters() {
        let (mut ledger, parent, child, id) = family();
        report(&mut ledger, &child, &parent, 1_500);
        ledger
            .agents
            .iter_mut()
            .for_each(|record| record.said_at = None);
        let unsaid = ledger
            .agents
            .iter()
            .filter(|record| record.parent.is_some())
            .map(|record| record.id.clone())
            .collect();
        said_from_letters(&mut ledger, &unsaid);
        assert_eq!(said_at(&ledger, &id), Some(1_500));
        assert!(spoke(of(&ledger, &id), Some(1_000)));
        ledger.letters.clear();
        said_from_letters(&mut ledger, &unsaid);
        assert_eq!(said_at(&ledger, &id), None, "no letter, no word");
    }

    fn of<'a>(ledger: &'a Ledger, id: &str) -> &'a crate::coordination::AgentRecord {
        ledger.agents.iter().find(|record| record.id == id).unwrap()
    }

    /// Review round 4 (S1): a turn the core judged spoken is recorded
    /// silent when a hand-over in the same upkeep gave the child a parent its
    /// word did not reach (`said_at` read again for the new parent).
    #[test]
    fn a_turn_judged_spoken_is_silent_once_its_word_no_longer_reaches_the_parent() {
        let (mut ledger, _, _, id) = family();
        let judged = TurnEnd {
            spoke: true,
            cut: false,
            ..seen(1_000)
        };
        let recorded = record(&mut ledger, &BTreeMap::from([(id.clone(), judged)]));
        assert!(!recorded[0].1.spoke, "no word on the record");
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
