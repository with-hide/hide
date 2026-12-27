//! What the operator can do about letters and Hide's notices the doorbell
//! holds: a reading of the holds the doorbell publishes
//! (`Runtime::publish_delivery_holds`), never a verdict of its own, so a
//! pane's mark, a mission's map and 내 차례 say why its Conductor's letters
//! and notices wait and how to let them through (with-hide/hide-private#678).
//! The doorbell decides each hold and its clocks; this only names the
//! operator's part in one. Letters and notices are read as one list
//! (`Holds::items`), so neither is counted by a rule of its own.

#[cfg(test)]
use schemars::JsonSchema;
use std::collections::BTreeMap;

use serde::Serialize;

use super::Actor;
use super::doorbell::{Hold, WAITING_MARK_REST_MS};
use super::ledger::{BELLS, Ledger, State};

/// What the doorbell holds after a pass, as it publishes it: each pending
/// letter's last reason, by id, and each status ring's (Hide's notice to a
/// receiver about the cells it has not seen), by receiver. Memory only,
/// bounded by the open letters and the receivers a ring is due for.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct Holds {
    pub letters: BTreeMap<String, Hold>,
    pub notices: BTreeMap<String, NoticeHold>,
}

/// What one doorbell pass hands the runtime: each part only when it moved
/// since the pass before, so a pass that moved letters alone leaves the
/// runtime's notices, already cut by what their receivers took, as they are.
#[derive(Debug, Default)]
pub(crate) struct HoldsMoved {
    pub letters: Option<BTreeMap<String, Hold>>,
    pub notices: Option<BTreeMap<String, NoticeHold>>,
}

/// A whole pass in a test: both parts handed over.
#[cfg(test)]
impl From<Holds> for HoldsMoved {
    fn from(holds: Holds) -> Self {
        Self {
            letters: Some(holds.letters),
            notices: Some(holds.notices),
        }
    }
}

/// Why one receiver's status ring waits, and since when.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct NoticeHold {
    /// The identity the ring would ring.
    pub actor: Actor,
    pub hold: Hold,
    /// When the ring first waited, kept while it waits for any reason and
    /// gone once it rings or is no longer due.
    pub since_unix_ms: u64,
    /// The cells the ring is for, by subject, each with the episode it is
    /// for (`StatusRing::subjects`, `StatusRing::episodes`).
    pub subjects: Vec<(String, u64)>,
}

/// One thing the doorbell holds for a recipient, a letter or a notice, as
/// every reading of the holds counts it.
pub(crate) struct Item<'a> {
    pub recipient: &'a Actor,
    pub hold: Hold,
    /// When it began to wait: a letter's arrival, a notice's first hold.
    pub since_unix_ms: u64,
    pub notice: bool,
    /// Whether a bell can still ring for it: a letter with bells left that
    /// no hook handed over; a notice always, while its ring is due.
    pub ringable: bool,
}

#[cfg(test)]
impl From<BTreeMap<String, Hold>> for Holds {
    /// Only these letters' holds, no notice.
    fn from(letters: BTreeMap<String, Hold>) -> Self {
        Self {
            letters,
            notices: BTreeMap::new(),
        }
    }
}

impl Holds {
    /// The pending letters with a published hold, then the held notices.
    pub(crate) fn items<'a>(&'a self, ledger: &'a Ledger) -> impl Iterator<Item = Item<'a>> {
        let letters = ledger.letters.iter().filter_map(|letter| {
            if letter.state != State::Pending {
                return None;
            }
            Some(Item {
                recipient: &letter.recipient,
                hold: *self.letters.get(&letter.id)?,
                since_unix_ms: letter.created_at_unix_ms,
                notice: false,
                ringable: letter.attempts() < BELLS,
            })
        });
        let notices = self.notices.values().map(|notice| Item {
            recipient: &notice.actor,
            hold: notice.hold,
            since_unix_ms: notice.since_unix_ms,
            notice: true,
            ringable: true,
        });
        letters.chain(notices)
    }

    /// The operator's part in why `recipient`'s notice about `subject`'s
    /// episode `episode` waits, and since when, none while it is not held,
    /// held for another episode (a recurrence starts its own), or held for
    /// a reason that ends on its own.
    pub(crate) fn notice_held(
        &self,
        recipient: &str,
        subject: &str,
        episode: u64,
    ) -> Option<(HeldFor, u64)> {
        let notice = self.notices.get(recipient)?;
        if !notice
            .subjects
            .iter()
            .any(|(held, at)| held == subject && *at == episode)
        {
            return None;
        }
        Some((held_for(notice.hold)?, notice.since_unix_ms))
    }

    /// Drops from `recipient`'s notice the cells it was just given
    /// (`taken`: each subject with the episode given), an earlier episode of
    /// a subject with it, and the notice when none is left; the cells it did
    /// not take stay held. Read from the cells given, not from what the
    /// receiver's seen memory keeps after, which forgets a news cell at
    /// once. Whether any went.
    pub(crate) fn drop_taken<'a>(
        &mut self,
        recipient: &str,
        taken: impl IntoIterator<Item = (&'a str, u64)>,
    ) -> bool {
        let taken: Vec<(&str, u64)> = taken.into_iter().collect();
        retain_notices(&mut self.notices, |to, subject, episode| {
            to != recipient
                || !taken
                    .iter()
                    .any(|(given, at)| *given == subject && episode <= *at)
        })
    }

    /// Whether any hold is one a pane's mark shows (`doorbell::letters_waiting`):
    /// with none, the mark is read no further.
    pub(crate) fn any_shown(&self) -> bool {
        let shown = |hold: &Hold| matches!(hold, Hold::Draft | Hold::ComposerUnreadable);
        self.letters.values().any(shown) || self.notices.values().any(|notice| shown(&notice.hold))
    }

    /// The part of the holds the operator's mission views read: each letter
    /// and notice held for a reason the operator lifts, with a notice's age
    /// and cells. The one decision both the mission views' input digest and
    /// a publish's announcement read, so a hold that changes nothing the
    /// operator sees rebuilds and announces nothing.
    pub(crate) fn hash_operator_part(&self, hasher: &mut impl std::hash::Hasher) {
        use std::hash::Hash;
        for (letter, hold) in &self.letters {
            if let Some(reason) = held_for(*hold) {
                (letter, reason).hash(hasher);
            }
        }
        for (recipient, notice) in &self.notices {
            if let Some(reason) = held_for(notice.hold) {
                (recipient, reason, notice.since_unix_ms, &notice.subjects).hash(hasher);
            }
        }
    }

    /// `hash_operator_part` on its own.
    pub(crate) fn operator_digest(&self) -> u64 {
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        self.hash_operator_part(&mut hasher);
        std::hash::Hasher::finish(&hasher)
    }
}

/// Keeps each notice's cells `keep` answers true for (its recipient,
/// subject and episode), and a notice only while one is left. Whether
/// any went.
pub(crate) fn retain_notices(
    notices: &mut BTreeMap<String, NoticeHold>,
    mut keep: impl FnMut(&str, &str, u64) -> bool,
) -> bool {
    let mut dropped = false;
    notices.retain(|recipient, notice| {
        let before = notice.subjects.len();
        notice
            .subjects
            .retain(|(subject, episode)| keep(recipient, subject, *episode));
        dropped |= notice.subjects.len() != before;
        !notice.subjects.is_empty()
    });
    dropped
}

/// What the operator does to let held letters through, for the holds only
/// the operator ends, in the order one is named when a recipient's letters
/// wait for more than one (PRD letters-missions-simplify D-05, B14). A pane
/// Hide cannot reach, another conversation in it, or bells the agent did
/// not take are Hide's to settle (the agent's end hands its letters on, a
/// wake or a later turn takes them), never the operator's.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, schemars(rename = "MissionLettersHeldFor"))]
pub enum HeldFor {
    /// The agent waits for the operator's approval on a menu or a plan.
    Approval,
    /// Text that may be the operator's stands unsent in its input.
    Draft,
    /// The screen shows no input to read: the pane is too narrow for the
    /// agent to draw it, or something covers it. Widening the pane, or
    /// closing what covers the input, lets the letters through.
    Unreadable,
}

/// The letters and notices a pane's mark shows waiting
/// (`doorbell::letters_waiting`): how many of each, and what the operator
/// does, a draft or an input no read finds.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Waiting {
    pub letters: u32,
    pub notices: u32,
    pub reason: HeldFor,
}

/// The operator's part in `hold`, none for a hold that ends on its own
/// (work, the quiet period, a launch, a moved state, an agent that left its
/// pane, bells not taken, a progress letter riding the next handover) or
/// that only another build would end (a kind that takes no bell). Every hold is named, so a hold the doorbell adds is
/// placed here before it builds.
pub(crate) fn held_for(hold: Hold) -> Option<HeldFor> {
    match hold {
        Hold::Blocked | Hold::AwaitingOperator => Some(HeldFor::Approval),
        Hold::Draft => Some(HeldFor::Draft),
        Hold::ComposerUnreadable => Some(HeldFor::Unreadable),
        Hold::Absent
        | Hold::Halted
        | Hold::Session
        | Hold::Exhausted
        | Hold::Kind
        | Hold::CoverUntold
        | Hold::Working
        | Hold::SessionUnread
        | Hold::Status
        | Hold::Quiet
        | Hold::NotReady
        | Hold::Unprojected
        | Hold::Announced
        | Hold::InBellTurn
        | Hold::Launching
        | Hold::Identity
        | Hold::Moved
        | Hold::Input
        | Hold::Letter
        | Hold::ComposerUnread
        | Hold::Rides
        | Hold::Queued
        | Hold::Background
        | Hold::OwedConfirmations => None,
    }
}

/// The letters and notices waiting for one recipient that only the
/// operator can let through: how many letters, how many notices, what the
/// operator does (the first `HeldFor` among them) and when the oldest began
/// to wait.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema), schemars(rename = "MissionHeldLetters"))]
pub struct HeldLetters {
    pub count: u32,
    /// Hide's own notices held with them; absent with none, and from a core
    /// before them, which a screen reads as none.
    #[serde(skip_serializing_if = "is_zero")]
    pub notices: u32,
    pub reason: HeldFor,
    pub since_unix_ms: u64,
}

fn is_zero(count: &u32) -> bool {
    *count == 0
}

/// What `recipient` has not got that only the operator can let through:
/// each pending letter and held notice whose last published hold is the
/// operator's to lift and that began to wait `WAITING_MARK_REST_MS` or more
/// before `now`, the two minutes a pane's waiting mark rests, so a hold a
/// pass or two clears never shows. Also when the next one comes of that
/// age, so a view made before then is made again. Memory only, bounded by
/// the ledger and the due rings.
pub(crate) fn letters_held(
    ledger: &Ledger,
    holds: &Holds,
    recipient: &Actor,
    now: u64,
) -> (Option<HeldLetters>, Option<u64>) {
    let mut held: Option<HeldLetters> = None;
    let mut next = None::<u64>;
    for item in holds.items(ledger) {
        if !item.recipient.same_identity(recipient) {
            continue;
        }
        let Some(reason) = held_for(item.hold) else {
            continue;
        };
        let due = item.since_unix_ms.saturating_add(WAITING_MARK_REST_MS);
        if now < due {
            next = Some(next.map_or(due, |next: u64| next.min(due)));
            continue;
        }
        let shown = held.get_or_insert(HeldLetters {
            count: 0,
            notices: 0,
            reason,
            since_unix_ms: item.since_unix_ms,
        });
        if item.notice {
            shown.notices += 1;
        } else {
            shown.count += 1;
        }
        shown.reason = shown.reason.min(reason);
        shown.since_unix_ms = shown.since_unix_ms.min(item.since_unix_ms);
    }
    (held, next)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::delivery::mailbox;

    /// mission-108: letters to a Conductor whose pane is too narrow, or
    /// covered, for its input to be read reach the operator's 내 차례 as a
    /// draft's do, once the first is two minutes old, and say why. A read
    /// that failed is Hide's to retry and counts nothing; a draft beside
    /// them is named first, since sending or clearing it comes first.
    #[test]
    fn letters_held_on_an_unreadable_input_count_for_the_operator_with_their_reason() {
        let root = tempfile::tempdir().unwrap();
        let (_runtime, sender, recipient, _) =
            crate::runtime::delivery::tests::fixture(root.path());
        let mut ledger = Ledger::default();
        let mut send = |intent: &str| {
            mailbox::send(
                &mut ledger,
                &sender,
                &recipient.actor,
                intent,
                "body",
                "report",
                None,
                1,
            )
            .unwrap()
            .id
        };
        let first = send("first");
        let second = send("second");
        let since = ledger.letters[0].created_at_unix_ms;
        let due = since + WAITING_MARK_REST_MS;
        let holds = |first_hold, second_hold| Holds {
            letters: BTreeMap::from([(first.clone(), first_hold), (second.clone(), second_hold)]),
            notices: BTreeMap::new(),
        };
        let unreadable = holds(Hold::ComposerUnreadable, Hold::ComposerUnreadable);

        assert_eq!(
            letters_held(&ledger, &unreadable, &recipient.actor, due),
            (
                Some(HeldLetters {
                    count: 2,
                    notices: 0,
                    reason: HeldFor::Unreadable,
                    since_unix_ms: since,
                }),
                None
            )
        );
        assert_eq!(
            letters_held(&ledger, &unreadable, &recipient.actor, due - 1),
            (None, Some(due)),
            "shown when the first comes of age, not before"
        );
        let failed = holds(Hold::ComposerUnread, Hold::ComposerUnread);
        assert_eq!(
            letters_held(&ledger, &failed, &recipient.actor, due).0,
            None
        );
        let mixed = holds(Hold::ComposerUnreadable, Hold::Draft);
        assert_eq!(
            letters_held(&ledger, &mixed, &recipient.actor, due)
                .0
                .map(|held| (held.count, held.reason)),
            Some((2, HeldFor::Draft))
        );
    }

    /// mission-124, 2026-12-03: Hide's notice to a Conductor waits behind
    /// text the operator left in its input. It is counted for the operator
    /// beside the letters, by the same reasons and the same two minutes
    /// from when it first waited, and a notice held for a reason that ends
    /// on its own counts nothing.
    #[test]
    fn a_held_notice_counts_for_the_operator_beside_the_letters() {
        let root = tempfile::tempdir().unwrap();
        let (_runtime, sender, recipient, _) =
            crate::runtime::delivery::tests::fixture(root.path());
        let mut ledger = Ledger::default();
        let letter = mailbox::send(
            &mut ledger,
            &sender,
            &recipient.actor,
            "first",
            "body",
            "report",
            None,
            1,
        )
        .unwrap()
        .id;
        let arrived = ledger.letters[0].created_at_unix_ms;
        let held_since = arrived + 60_000;
        let notice = |hold| NoticeHold {
            actor: recipient.actor.clone(),
            hold,
            since_unix_ms: held_since,
            subjects: vec![("node:mission-1:bots".into(), 3)],
        };
        let only_notice = Holds {
            letters: BTreeMap::new(),
            notices: BTreeMap::from([("agent-1".to_owned(), notice(Hold::Draft))]),
        };
        let due = held_since + WAITING_MARK_REST_MS;
        assert_eq!(
            letters_held(&ledger, &only_notice, &recipient.actor, due - 1),
            (None, Some(due)),
            "two minutes from when the notice first waited"
        );
        assert_eq!(
            letters_held(&ledger, &only_notice, &recipient.actor, due).0,
            Some(HeldLetters {
                count: 0,
                notices: 1,
                reason: HeldFor::Draft,
                since_unix_ms: held_since,
            })
        );
        let both = Holds {
            letters: BTreeMap::from([(letter, Hold::Blocked)]),
            ..only_notice.clone()
        };
        assert_eq!(
            letters_held(&ledger, &both, &recipient.actor, due).0,
            Some(HeldLetters {
                count: 1,
                notices: 1,
                reason: HeldFor::Approval,
                since_unix_ms: arrived,
            })
        );
        let working = Holds {
            letters: BTreeMap::new(),
            notices: BTreeMap::from([("agent-1".to_owned(), notice(Hold::Working))]),
        };
        assert_eq!(
            letters_held(&ledger, &working, &recipient.actor, due),
            (None, None)
        );
        assert_eq!(
            only_notice.notice_held("agent-1", "node:mission-1:bots", 3),
            Some((HeldFor::Draft, held_since))
        );
        assert_eq!(
            only_notice.notice_held("agent-1", "node:mission-1:bots", 4),
            None,
            "a recurrence is held only by a ring for its own episode"
        );
        assert_eq!(
            only_notice.notice_held("agent-1", "node:mission-1:other", 3),
            None
        );
        assert_eq!(
            working.notice_held("agent-1", "node:mission-1:bots", 3),
            None
        );

        // What the receiver took leaves the notice; the cells it did not
        // take stay held, and a notice with none left goes.
        let mut bundle = Holds {
            letters: BTreeMap::new(),
            notices: BTreeMap::from([(
                "agent-1".to_owned(),
                NoticeHold {
                    subjects: vec![
                        ("node:mission-1:bots".into(), 3),
                        ("node:mission-1:docs".into(), 5),
                    ],
                    ..notice(Hold::Draft)
                },
            )]),
        };
        assert!(!bundle.drop_taken("agent-1", [("node:mission-1:bots", 2)]));
        assert!(!bundle.drop_taken("agent-2", [("node:mission-1:bots", 3)]));
        assert!(bundle.drop_taken("agent-1", [("node:mission-1:bots", 3)]));
        assert_eq!(
            bundle.notices["agent-1"].subjects,
            [("node:mission-1:docs".to_owned(), 5)]
        );
        assert!(bundle.drop_taken("agent-1", [("node:mission-1:docs", 6)]));
        assert!(bundle.notices.is_empty());
    }
}
