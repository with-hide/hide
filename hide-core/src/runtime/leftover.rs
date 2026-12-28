//! Words left in a pane's terminal input, as the one strip above every
//! conversation box shows them: the desktop's session conversation (Desk
//! beside, a pane's conversation mode) and a phone's detail
//! (`docs/delivery.md`, Words left in the terminal's input).
//!
//! Hide never erases, moves or edits those words. It reads them by the
//! composer reader letters use (`crate::delivery::composer::left`), and only
//! for an agent version that reader trusts or a pane whose keys say a draft may
//! stand there ([`Runtime::composer_kind`]), at
//! two moments only: right before the operator's words are typed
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
    /// The pane's input generation when the read was asked: a key typed
    /// while the screen was read makes the read stale.
    pub input_generation: u64,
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

    /// The agent kind whose terminal input Hide reads in `pane` before it
    /// types there: one whose definition declares its composer and whose
    /// version passed the check letters ask before they trust that read
    /// (`composer_release_due`), or, on a version not proven yet, one whose
    /// pane took keys nothing submitted since (`Observation::unsent_draft`).
    /// There the keys and the screen together say that words stand in it,
    /// and an agent that updates daily is rarely proven when they do. With
    /// neither, its words are typed as before, since a misread would refuse
    /// every send with nothing in the terminal to fix; the log says which.
    /// The empty kind is "not read".
    pub(crate) fn composer_kind(&self, pane: &str) -> String {
        match self.composer_trusted(pane) {
            Ok(kind) => kind,
            Err(reason) => {
                let drafted = self
                    .delivery_observations
                    .get(pane)
                    .filter(|observation| reason != "kind_undeclared" && observation.unsent_draft())
                    .map(|observation| observation.actor.kind.clone());
                if reason != "kind_undeclared" && reason != "pane_unobserved" {
                    crate::diagnostic!(serde_json::json!({
                        "component": "leftover", "kind": "leftover.composer_untrusted",
                        "pane_id": pane, "reason": reason, "read": drafted.is_some(),
                    }));
                }
                drafted.unwrap_or_default()
            }
        }
    }

    /// `pane`'s terminal input read now to hold `words` (`None`: empty, or
    /// not read), at the agent's state and input generation of this moment;
    /// `refused` when a send was refused for them. Whether the open
    /// conversation's strip changed, for its caller to announce.
    pub(crate) fn note_leftover(
        &mut self,
        pane: &str,
        words: Option<String>,
        refused: bool,
    ) -> bool {
        let Some(observation) = self.delivery_observations.get(pane) else {
            return false;
        };
        let read = Read {
            seq: observation.state_change_seq,
            input_generation: observation.input_generation,
            refused: refused && words.is_some(),
            words,
        };
        if self.leftovers.get(pane) == Some(&read) {
            return false;
        }
        self.leftovers.insert(pane.to_owned(), read);
        self.leftover_changed(pane)
    }

    /// The panes whose turn a key stopped and that rest now, each read once
    /// for that state (`TurnProjection::interrupted`, the core's one turn
    /// answer, from the agent's hook or its record, whoever stopped it), and
    /// only where Hide trusts its agent version's read.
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
            .filter_map(|(pane, observation)| {
                Some(Due {
                    pane_id: pane.clone(),
                    raw_pane_id: observation.raw_pane_id.clone(),
                    device_id: observation.actor.device_id.clone(),
                    kind: self.composer_trusted(pane).ok()?,
                    seq: observation.state_change_seq,
                    input_generation: observation.input_generation,
                })
            })
            .collect()
    }

    /// The read `due` asked for came back: kept only while the pane is still
    /// at the state and the input generation it was read for. A failed read keeps nothing to show and
    /// is not made again for that state. The read's verdict is logged, never
    /// its words, so a live run tells a read that found nothing from none.
    pub(crate) fn note_leftover_read(&mut self, due: &Due, words: Result<Option<String>, &str>) {
        if self
            .delivery_observations
            .get(&due.pane_id)
            .is_none_or(|observation| {
                observation.state_change_seq != due.seq
                    || observation.input_generation != due.input_generation
            })
        {
            return;
        }
        let verdict = match &words {
            Ok(Some(_)) => "holds",
            Ok(None) => "empty",
            Err(reason) => reason,
        };
        crate::diagnostic!(serde_json::json!({
            "component": "leftover", "kind": "leftover.read",
            "pane_id": due.pane_id, "agent": due.kind, "seq": due.seq, "verdict": verdict,
        }));
        if self.note_leftover(&due.pane_id, words.unwrap_or(None), false) {
            self.announce_leftover();
        }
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
        // Answers that stopped at those words say so no longer.
        let mut shown = !changed.is_empty() && self.relay_open_asks();
        for pane in changed {
            shown |= self.leftover_changed(&pane);
        }
        if shown {
            self.announce_leftover();
        }
    }

    /// The strip of `pane` changed: the open conversation's is redrawn, and
    /// whether it was is returned for the caller to announce; a phone's
    /// detail reads it on its next look (`Core::leftover`).
    fn leftover_changed(&mut self, pane: &str) -> bool {
        if self.session_thread_pane() != Some(pane) {
            return false;
        }
        let snapshot = self.leftover_snapshot(pane);
        self.set_session_thread(|thread| thread.leftover = snapshot)
    }

    /// A strip moved on the doorbell's pass, which no event answers for: the
    /// shell pulls a snapshot only when the notifier announces.
    fn announce_leftover(&self) {
        if let Some(context) = &self.worker_context {
            context.notifier.notify();
        }
    }
}
