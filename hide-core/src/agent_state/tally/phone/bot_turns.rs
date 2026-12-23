//! What each Hide Bot turn does now, as a phone is sent it (issue 3697): the
//! desktop's `desk_live` without a word of the turn, so a thread's line on
//! the phone says the step the desktop's says and counts from the same time.
//! It is a frame of its own beside `bots`, since a step moves with every tool
//! call and the rows are many.

use std::collections::BTreeMap;

use serde::Serialize;

use crate::model::{DeskLiveSnapshot, DeskStepKind};

/// Each running turn by its thread's number; none while nothing runs.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct PhoneBotTurns {
    pub threads: BTreeMap<u64, PhoneBotTurn>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PhoneBotTurn {
    /// What its newest tool call does; none while it runs none.
    pub step: Option<DeskStepKind>,
    /// It has written words of its answer.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub writing: bool,
    /// Its seat's process still opens.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub loading: bool,
    /// When the message it answers was sent.
    pub since_unix_ms: u64,
}

impl PhoneBotTurns {
    pub fn project(live: &DeskLiveSnapshot) -> Self {
        let threads = live
            .threads
            .iter()
            .map(|(thread, turn)| {
                let turn = PhoneBotTurn {
                    step: turn.step,
                    writing: !turn.text.is_empty(),
                    loading: turn.loading,
                    since_unix_ms: turn.sent_at_ms,
                };
                (*thread, turn)
            })
            .collect();
        Self { threads }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use serde_json::json;

    use super::*;
    use crate::model::DeskLiveTurn;

    fn turn(text: &str) -> DeskLiveTurn {
        DeskLiveTurn {
            text: text.to_owned(),
            started_at_ms: 20,
            sent_at_ms: 10,
            loading: false,
            step: Some(DeskStepKind::Other),
            lines: Arc::default(),
            lines_cut: 0,
            compactions: Vec::new(),
            mentions: Vec::new(),
            missions: Vec::new(),
            automations: Vec::new(),
            context: None,
        }
    }

    fn live(text: &str) -> DeskLiveSnapshot {
        DeskLiveSnapshot {
            threads: [(12, turn(text))].into(),
            ..DeskLiveSnapshot::default()
        }
    }

    #[test]
    fn a_phone_is_told_a_turns_step_and_start_and_none_of_its_words() {
        let written = PhoneBotTurns::project(&live("the secret answer"));
        assert_eq!(
            serde_json::to_value(&written).unwrap(),
            json!({"threads": {"12": {"step": "other", "writing": true, "since_unix_ms": 10}}})
        );
        // More words alone move nothing the phone is sent.
        assert_eq!(
            written,
            PhoneBotTurns::project(&live("the secret answer goes on"))
        );
    }
}
