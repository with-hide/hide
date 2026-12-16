//! Letters held for something their senders cannot clear, and what Hide
//! tells about each.
//!
//! Two holds would last until the letter expires with nothing on the
//! sender's side to say so:
//!
//! - The recipient's session cannot be read. The doorbell holds a letter to
//!   an agent whose read reports turns until a read settles what its turn
//!   waits for (`session_unread`); when the read refused for a reason
//!   reading again cannot clear (`Observation::unreadable`, the reader's
//!   code), the sender's cell says why and what it can do, and a `--force`
//!   letter is typed without waiting for a read.
//! - The recipient's input box. The doorbell published the letter held for
//!   text there that may be someone's unsent words (`draft`) or for no input
//!   box on the screen to read (`composer_unreadable`), the holds a pane's
//!   waiting mark shows (`held::held_for`), and it has waited the two minutes
//!   that mark rests (`WAITING_MARK_REST_MS`), so a hold a pass or two clears
//!   tells no one. The sender's cell says which, and so does a cell for the
//!   Conductor when the recipient works or checks a node of an open mission,
//!   since the mission waits on that worker (with-hide/hide#4054).
//!
//! Each cell stands while the letter is held so (`runtime::status_cells`),
//! and goes once it is not: the hold ended, or the letter was delivered or
//! ended. The letter stays pending and rings as usual once the hold ends.

use std::collections::BTreeMap;
use std::sync::Arc;

use serde_json::json;

use super::Runtime;
use crate::delivery::Actor;
use crate::delivery::doorbell::{Turn, WAITING_MARK_REST_MS};
use crate::delivery::held::{HeldFor, held_for};
use crate::delivery::ledger::{Letter, State};

/// The Hide role that tells a sender its letter waits on a session Hide
/// cannot read.
pub(crate) const DELIVERY_ROLE: &str = "delivery";

#[derive(Default)]
pub(in crate::runtime) struct HeldLetterNotes {
    /// A published ledger, the doorbell's published holds or a pane's
    /// unreadable reason moved; the tick looks only then, or at `due`.
    dirty: bool,
    /// When the next letter held by its recipient's input box has waited
    /// `WAITING_MARK_REST_MS`, so a tick then looks with nothing else moved.
    due: Option<u64>,
    /// Letters whose cells say they are held, now, and why.
    noted: BTreeMap<String, Why>,
}

impl HeldLetterNotes {
    pub(in crate::runtime) fn touch(&mut self) {
        self.dirty = true;
    }
}

/// Why a letter's cells say it waits.
#[derive(Clone, Debug, Eq, PartialEq)]
enum Why {
    /// The recipient's session cannot be read, for the reader's code.
    Session(String),
    /// The recipient's input box holds text someone may have typed and not
    /// sent ([`HeldFor::Draft`]).
    Draft,
    /// No input box shows on the recipient's screen to read
    /// ([`HeldFor::Unreadable`]).
    NoInputBox,
}

impl Runtime {
    /// The recipient's reason its session cannot be read, when `recipient`
    /// is the agent observed in its pane and its turn is unread for it.
    pub(crate) fn delivery_unreadable(&self, recipient: &Actor) -> Option<&str> {
        self.delivery_observations
            .get(&recipient.pane_id)
            .filter(|observation| observation.actor.same_identity(recipient))
            .filter(|observation| observation.turn == Turn::Unread)
            .and_then(|observation| observation.unreadable.as_deref())
    }

    /// Why `letter` waits on something its sender cannot clear at `now`,
    /// and otherwise when a hold of its recipient's input box comes of age.
    fn letter_held_for(&self, letter: &Letter, now: u64) -> Result<Why, Option<u64>> {
        if let Some(reason) = self.delivery_unreadable(&letter.recipient) {
            return Ok(Why::Session(reason.to_owned()));
        }
        let held = self
            .delivery_holds
            .letters
            .get(&letter.id)
            .copied()
            .and_then(held_for);
        let why = match held {
            Some(HeldFor::Draft) => Why::Draft,
            Some(HeldFor::Unreadable) => Why::NoInputBox,
            Some(HeldFor::Approval) | None => return Err(None),
        };
        let due = letter
            .created_at_unix_ms
            .saturating_add(WAITING_MARK_REST_MS);
        if now < due {
            return Err(Some(due));
        }
        Ok(why)
    }

    /// Keeps the cells of each pending letter held on something its sender
    /// cannot clear, standing while it is held so, and takes them back once
    /// it is not. Run by the coordinator's tick; a tick with nothing moved
    /// and no hold coming of age is two tests.
    pub(crate) fn drive_held_letters(&mut self, now: u64) {
        let notes = &self.held_letters;
        if !notes.dirty && notes.due.is_none_or(|due| now < due) {
            return;
        }
        let Ok(ledger) = self.delivery_ledger.as_ref().map(Arc::clone) else {
            return;
        };
        self.held_letters.dirty = false;
        self.held_letters.due = None;
        let mut held = BTreeMap::new();
        let mut posts = Vec::new();
        for letter in &ledger.letters {
            // A forced letter is typed without waiting for a read, or goes
            // back to waiting as an ordinary one.
            if letter.state != State::Pending || letter.forced {
                continue;
            }
            let why = match self.letter_held_for(letter, now) {
                Ok(why) => why,
                Err(due) => {
                    if let Some(due) = due {
                        let next = &mut self.held_letters.due;
                        *next = Some(next.map_or(due, |earlier| earlier.min(due)));
                    }
                    continue;
                }
            };
            let told = self.held_letter_receivers(&ledger, letter, &why);
            if told.is_empty() {
                continue;
            }
            if self.held_letters.noted.get(&letter.id) != Some(&why) {
                crate::diagnostic!(json!({
                    "component": "delivery", "kind": "delivery.held_letter_noted",
                    "letter_id": letter.id, "pane_id": letter.recipient.pane_id,
                    "reason": why.code(), "receivers": told.len(),
                }));
            }
            for (receiver, line) in told {
                // The held letter is the fact: its revision is the letter's.
                posts.push((receiver, letter.id.clone(), line, letter.created_at_unix_ms));
            }
            held.insert(letter.id.clone(), why);
        }
        // A letter no longer held, or held for another reason (whose cells
        // go to other receivers), loses its standing cells first.
        let moved: Vec<String> = self
            .held_letters
            .noted
            .iter()
            .filter(|(id, why)| held.get(*id) != Some(*why))
            .map(|(id, _)| id.clone())
            .collect();
        for id in moved {
            self.retract_standing_status(&super::status_cells::letter_subject(&id));
        }
        self.held_letters.noted = held;
        for (receiver, id, line, revision) in posts {
            // Refused for room: the next pass tries again.
            if self
                .post_status(
                    &receiver,
                    super::status_cells::letter_subject(&id),
                    line,
                    false,
                    revision,
                )
                .is_err()
            {
                self.held_letters.dirty = true;
            }
        }
    }

    /// Who is told that `letter` is held for `why`, each with the line it
    /// reads: its sender, which Hide's own roles and the operator are not,
    /// as the agent its pane shows now; and for a hold of the input box, the
    /// Conductor of the open mission whose node the registration the letter
    /// is addressed to works or checks, unless it sent the letter.
    fn held_letter_receivers(
        &self,
        ledger: &crate::delivery::ledger::Ledger,
        letter: &Letter,
        why: &Why,
    ) -> Vec<(Actor, String)> {
        let mut told = Vec::new();
        if !letter.sender.code_owned() {
            match self
                .delivery_observations
                .get(&letter.sender.pane_id)
                .filter(|observation| observation.actor.same_identity(&letter.sender))
            {
                Some(observation) => {
                    told.push((observation.actor.clone(), note_body(letter, why, None)));
                }
                None => {
                    if !self.held_letters.noted.contains_key(&letter.id) {
                        crate::diagnostic!(json!({
                            "component": "delivery", "kind": "delivery.held_letter_note_unsent",
                            "letter_id": letter.id, "code": "sender_unavailable",
                        }));
                    }
                }
            }
        }
        if matches!(why, Why::Draft | Why::NoInputBox)
            && let Some(to) = letter.to.as_deref()
            && let Some(conductor) = self.missions.book.open_node_conductor(ledger, to)
            && !conductor.actor.same_identity(&letter.sender)
            && !conductor.actor.same_identity(&letter.recipient)
        {
            told.push((
                conductor.actor.clone(),
                note_body(letter, why, Some(letter.sender.name.as_str())),
            ));
        }
        told
    }
}

impl Why {
    fn code(&self) -> &'static str {
        match self {
            Self::Session(_) => "session_unreadable",
            Self::Draft => "draft",
            Self::NoInputBox => "composer_unreadable",
        }
    }
}

/// What Hide tells about a held letter: whose letter to whom, why it waits,
/// that it still waits, and what can move it. `sender` names the sender for
/// a receiver that did not send it, a mission's Conductor; `None` speaks to
/// the sender.
fn note_body(letter: &Letter, why: &Why, sender: Option<&str>) -> String {
    let (kind, id, recipient) = (&letter.kind, &letter.id, &letter.recipient.name);
    let whose = sender.map_or_else(|| "Your".to_owned(), |sender| format!("{sender}'s"));
    match why {
        Why::Session(reason) => format!(
            "{whose} {kind} letter {id} to {recipient} is not delivered: Hide cannot read {recipient}'s session ({reason}), so it cannot tell when the letter would not interrupt.\nThe letter stays pending and is delivered once the session can be read. To type it in now, send it again with `hide letter send {recipient} --force`."
        ),
        Why::NoInputBox => format!(
            "{whose} {kind} letter {id} to {recipient} is not delivered: Hide cannot see {recipient}'s input box, because its pane is too narrow or something covers it.\nThe letter stays pending and is delivered once the input box shows again; only the operator can widen the pane or close what covers it."
        ),
        Why::Draft => format!(
            "{whose} {kind} letter {id} to {recipient} is not delivered: {recipient}'s input box holds text someone may have typed and not sent, and Hide never types over it.\nThe letter stays pending and is delivered once that text is sent or cleared, which only the operator does; tell them if it cannot wait."
        ),
    }
}

#[cfg(test)]
impl Runtime {
    pub(in crate::runtime) fn held_letters_noted(&self) -> Vec<String> {
        self.held_letters.noted.keys().cloned().collect()
    }
}
