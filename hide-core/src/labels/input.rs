//! When the operator submitted something to a pane through Hide (PRD
//! overview-request-view D-19).
//!
//! The engine's input calls carry no sender, so who wrote a person's message in a
//! conversation is decided from what Hide itself saw: the desktop's and a
//! device pane's keyboard (the node's input report) and the phone's reply
//! (`pane_input_submitted`). Only the moment of a submit is kept, never what
//! was typed. The runtime records under its own lock; the label workers read
//! from their coordinator threads; this record has its own small lock, taken
//! after the runtime's and never around it.
//!
//! Memory only and bounded: a restart starts empty, and a message written
//! before this process saw the pane is judged by its envelope and lineage
//! alone (B51).

use std::collections::{HashMap, VecDeque};
use std::sync::Mutex;

/// Submits kept per pane, newest last.
pub(crate) const SUBMITS_PER_PANE: usize = 32;
/// Panes kept; the pane submitted to longest ago goes first.
pub(crate) const PANES: usize = 512;

/// One submit: when, and whether the agent was running then (a prompt it
/// queues is written to its conversation only when it takes it up).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Submit {
    /// Increases with every submit this process records.
    pub(crate) seq: u64,
    pub(crate) at_unix_ms: u64,
    pub(crate) while_working: bool,
}

/// A bell line Hide typed into a pane: when, its exact words, the name the
/// line shows its writer by and the letter it rang for (PRD
/// session-record-goal-flow D-19). The words are Hide's own line, never the
/// operator's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Bell {
    pub(crate) at_unix_ms: u64,
    pub(crate) line: String,
    /// The name a person knows the writer by, which the line shows: its
    /// registered name, else its pane's title, which moves with its task
    /// (`delivery::doorbell::bell_sender`). Never compared with a lineage.
    pub(crate) sender: String,
    pub(crate) letter: Letter,
}

/// Who wrote a letter and what kind it is, as the delivery ledger names
/// them: `from` is the writer's wire name (`coordination::wire_name`), the
/// one a delegated session's lineage names its parent by, so whether a
/// letter came from the parent is a comparison of one name with itself
/// (docs/status-model.md, A question still waiting).
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct Letter {
    pub(crate) from: String,
    pub(crate) kind: String,
    /// The operator wrote it, from Hide's screen (`Actor::operator_owned`):
    /// a person's turn done (`hide agent ask-human`), which is their own
    /// answer.
    #[serde(default)]
    pub(crate) operator: bool,
    /// The doorbell rang it as the answer its recipient waited on from its
    /// writer (`delivery::ledger::Ledger::awaited`), whatever its kind.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) answer: bool,
}

impl Letter {
    /// Whether the letter can answer what its recipient asked: a reply or a
    /// request does, and so does any letter rung as the answer its
    /// recipient waited on from its writer; another progress, report, block
    /// or watch letter does not (B12).
    pub(crate) fn answers(&self) -> bool {
        self.answer || matches!(self.kind.as_str(), "request" | "reply")
    }
}

/// Bells kept per pane, newest last.
pub(crate) const BELLS_PER_PANE: usize = 16;

#[derive(Default)]
struct Record {
    panes: HashMap<(String, String), VecDeque<Submit>>,
    bells: HashMap<(String, String), VecDeque<Bell>>,
    /// Pane keys by their last bell, oldest first.
    bell_order: VecDeque<(String, String)>,
    /// Pane keys by their last submit, oldest first.
    order: VecDeque<(String, String)>,
    next_seq: u64,
}

pub(crate) struct OperatorInput {
    /// The label target of the core's own engine: its node id.
    node: String,
    record: Mutex<Record>,
}

impl OperatorInput {
    pub(crate) fn new(node: &str) -> Self {
        Self {
            node: node.to_owned(),
            record: Mutex::default(),
        }
    }

    /// Records a submit to `pane_id` as the runtime names it: a device's pane
    /// is `remote:<device>:pane:<id>`, which a label worker knows as `<id>`
    /// under the target `device:<device>`.
    pub(crate) fn record(&self, pane_id: &str, at_unix_ms: u64, while_working: bool) {
        let key = label_key(&self.node, pane_id);
        let Ok(mut record) = self.record.lock() else {
            return;
        };
        record.next_seq += 1;
        let submit = Submit {
            seq: record.next_seq,
            at_unix_ms,
            while_working,
        };
        if let Some(position) = record.order.iter().position(|known| *known == key) {
            record.order.remove(position);
        } else if record.order.len() >= PANES
            && let Some(oldest) = record.order.pop_front()
        {
            record.panes.remove(&oldest);
        }
        record.order.push_back(key.clone());
        let submits = record.panes.entry(key).or_default();
        if submits.len() >= SUBMITS_PER_PANE {
            submits.pop_front();
        }
        submits.push_back(submit);
    }

    /// Records a bell line typed into `pane_id`, named as `record` names it:
    /// `sender` is the name the line shows, `letter` the letter it rang for.
    pub(crate) fn record_bell(
        &self,
        pane_id: &str,
        at_unix_ms: u64,
        line: &str,
        sender: &str,
        letter: Letter,
    ) {
        let key = label_key(&self.node, pane_id);
        let Ok(mut record) = self.record.lock() else {
            return;
        };
        if let Some(position) = record.bell_order.iter().position(|known| *known == key) {
            record.bell_order.remove(position);
        } else if record.bell_order.len() >= PANES
            && let Some(oldest) = record.bell_order.pop_front()
        {
            record.bells.remove(&oldest);
        }
        record.bell_order.push_back(key.clone());
        let bells = record.bells.entry(key).or_default();
        if bells.len() >= BELLS_PER_PANE {
            bells.pop_front();
        }
        bells.push_back(Bell {
            at_unix_ms,
            line: line.to_owned(),
            sender: sender.to_owned(),
            letter,
        });
    }

    /// The bells recorded for a worker's pane, oldest first.
    pub(crate) fn bells(&self, target: &str, pane_id: &str) -> Vec<Bell> {
        let Ok(record) = self.record.lock() else {
            return Vec::new();
        };
        record
            .bells
            .get(&(target.to_owned(), pane_id.to_owned()))
            .map(|bells| bells.iter().cloned().collect())
            .unwrap_or_default()
    }

    /// The submits recorded for a worker's pane, oldest first.
    pub(crate) fn submits(&self, target: &str, pane_id: &str) -> Vec<Submit> {
        let Ok(record) = self.record.lock() else {
            return Vec::new();
        };
        record
            .panes
            .get(&(target.to_owned(), pane_id.to_owned()))
            .map(|submits| submits.iter().copied().collect())
            .unwrap_or_default()
    }
}

fn label_key(node: &str, pane_id: &str) -> (String, String) {
    match crate::address::PaneAddress::parse(pane_id) {
        Ok(crate::address::PaneAddress::Device { device, pane }) => {
            (super::device_target(device), pane.to_owned())
        }
        _ => (node.to_owned(), pane_id.to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::labels::store::LOCAL_TARGET;

    #[test]
    fn a_device_pane_is_kept_under_its_worker_and_every_bound_holds() {
        let input = OperatorInput::new(LOCAL_TARGET);
        input.record("remote:mini:pane:w1-2", 10, false);
        input.record("p1", 20, true);
        assert_eq!(input.submits("device:mini", "w1-2")[0].at_unix_ms, 10);
        assert!(input.submits(LOCAL_TARGET, "w1-2").is_empty());
        assert!(input.submits(LOCAL_TARGET, "p1")[0].while_working);

        for at in 0..(SUBMITS_PER_PANE as u64 + 5) {
            input.record("p1", 100 + at, false);
        }
        let kept = input.submits(LOCAL_TARGET, "p1");
        assert_eq!(kept.len(), SUBMITS_PER_PANE);
        assert!(kept.windows(2).all(|pair| pair[0].seq < pair[1].seq));

        for pane in 0..PANES {
            input.record(&format!("many-{pane}"), 1, false);
        }
        assert!(
            input.submits("device:mini", "w1-2").is_empty(),
            "oldest pane goes first"
        );
        assert!(!input.submits(LOCAL_TARGET, "many-0").is_empty());
    }
}
