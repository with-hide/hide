//! Words left in a pane's terminal input, as the one strip above every
//! conversation box shows them: the desktop's session conversation (Desk
//! beside, a pane's conversation mode) and a phone's detail
//! (`docs/delivery.md`, Words left in the terminal's input).
//!
//! Hide never erases, moves or edits those words. It reads them by the
//! composer reader letters use (`crate::delivery::composer::left`) at two
//! moments only: right before the operator's words are typed
//! (`operator_input::Typed::Words`, which types nothing over them), and once
//! when a turn stopped by a key (■ or the terminal's own) rests
//! (`Runtime::leftover_reads_due`, read on the doorbell's thread). A strip
//! holds the agent's state sequence and the pane's input generation it was
//! read at, and goes once either moves: the turn the words begin, a question,
//! or a key typed into the terminal. The next send reads again, so the strip
//! never shows words the terminal does not hold.

use super::*;

/// What one pane's terminal input was last read to hold.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Read {
    /// The engine's state sequence the read was made at.
    seq: Option<u64>,
    /// The pane's input generation then: a key typed since lets the words go.
    input_generation: u64,
    /// The words, while the terminal holds them as read; `None` once read
    /// empty or let go.
    words: Option<String>,
    /// A send was refused for them.
    refused: bool,
}

/// A read the doorbell owes a pane whose stopped turn rests.
pub(crate) struct Due {
    pub pane_id: String,
    pub raw_pane_id: String,
    pub device_id: String,
    pub kind: String,
    pub seq: Option<u64>,
}

/// Each pane's last read, bounded by the observed panes: one whose
/// observation is gone is let go ([`Runtime::follow_leftovers`]).
pub(crate) type Leftovers = HashMap<String, Read>;

impl Runtime {
    /// What the strip above `pane`'s conversation box shows: the words its
    /// terminal input holds, and whether a send was refused for them.
    pub(crate) fn leftover_snapshot(&self, pane: &str) -> Option<crate::model::ThreadLeftover> {
        let read = self.leftovers.get(pane)?;
        Some(crate::model::ThreadLeftover {
            text: read.words.clone()?,
            refused: read.refused,
        })
    }

    /// `pane`'s terminal input read now to hold `words` (`None`: empty, or
    /// not read), at the agent's state and input generation of this moment;
    /// `refused` when a send was refused for them.
    pub(crate) fn note_leftover(&mut self, pane: &str, words: Option<String>, refused: bool) {
        let Some(observation) = self.delivery_observations.get(pane) else {
            return;
        };
        let read = Read {
            seq: observation.state_change_seq,
            input_generation: observation.input_generation,
            refused: refused && words.is_some(),
            words,
        };
        if self.leftovers.get(pane) != Some(&read) {
            self.leftovers.insert(pane.to_owned(), read);
            self.leftover_changed(pane);
        }
    }

    /// The panes whose turn a key stopped and that rest now, each read once
    /// for that state (`TurnProjection::interrupted`, the core's one turn
    /// answer, from the agent's hook or its record, whoever stopped it).
    pub(crate) fn leftover_reads_due(&self) -> Vec<Due> {
        self.delivery_observations
            .iter()
            .filter(|(pane, observation)| {
                observation.projected_turn().is_some_and(|projected| {
                    projected.turn.interrupted
                        && projected.phase == crate::model::TurnPhase::Resting
                }) && self
                    .leftovers
                    .get(*pane)
                    .is_none_or(|read| read.seq != observation.state_change_seq)
            })
            .map(|(pane, observation)| Due {
                pane_id: pane.clone(),
                raw_pane_id: observation.raw_pane_id.clone(),
                device_id: observation.actor.device_id.clone(),
                kind: observation.actor.kind.clone(),
                seq: observation.state_change_seq,
            })
            .collect()
    }

    /// The read `due` asked for came back: kept only while the pane is still
    /// at the state it was read for. A failed read keeps nothing to show and
    /// is not made again for that state.
    pub(crate) fn note_leftover_read(&mut self, due: &Due, words: Result<Option<String>, &str>) {
        if self
            .delivery_observations
            .get(&due.pane_id)
            .is_none_or(|observation| observation.state_change_seq != due.seq)
        {
            return;
        }
        if let Err(reason) = words {
            crate::diagnostic!(serde_json::json!({
                "component": "leftover", "kind": "leftover.not_read",
                "pane_id": due.pane_id, "agent": due.kind, "reason": reason,
            }));
        }
        self.note_leftover(&due.pane_id, words.unwrap_or(None), false);
    }

    /// Lets go of what the terminal may no longer hold as read: a pane gone,
    /// its agent's state moved, or a key typed into it. Run on the
    /// doorbell's pass, before the reads it owes.
    pub(crate) fn follow_leftovers(&mut self) {
        let mut changed = Vec::new();
        let observations = &self.delivery_observations;
        self.leftovers.retain(|pane, read| {
            let Some(observation) = observations.get(pane) else {
                changed.push(pane.clone());
                return false;
            };
            if observation.state_change_seq != read.seq {
                if read.words.is_some() {
                    changed.push(pane.clone());
                }
                return false;
            }
            if observation.input_generation != read.input_generation && read.words.is_some() {
                read.words = None;
                read.refused = false;
                changed.push(pane.clone());
            }
            true
        });
        for pane in changed {
            self.leftover_changed(&pane);
        }
    }

    /// The strip of `pane` changed: the open conversation's is redrawn; a
    /// phone's detail reads it on its next look (`Core::leftover`).
    fn leftover_changed(&mut self, pane: &str) {
        if self.session_thread_pane() == Some(pane) {
            let snapshot = self.leftover_snapshot(pane);
            self.set_session_thread(|thread| thread.leftover = snapshot);
        }
    }
}
