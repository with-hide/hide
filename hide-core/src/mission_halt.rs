//! The operator's stop of a whole mission in one press (hide-private
//! docs/missions-stop.md): its Conductor, every worker and
//! checker of its nodes and the agents those started rest until the operator
//! goes on.
//!
//! The stop is one state of the mission's record ([`Halt`], none while the
//! mission goes on), so it stands through a restart and an update; who it
//! holds and what each source of a wake reads of it is
//! `runtime/mission_halt.rs`. A build from before it ignores the field and
//! drops it, so a downgrade loses the stop.

use serde::{Deserialize, Serialize};

#[cfg(test)]
use schemars::JsonSchema;

use crate::missions::{Answer, AnswerFailure};

/// The most characters of what the operator changes as the mission goes on.
pub const WORDS_LIMIT: usize = 2_000;

/// `text` as the operator's words to go on with: none for a blank box, its
/// lines joined into the one line the doorbell types, or refused past
/// [`WORDS_LIMIT`].
pub fn words(text: &str) -> Result<Option<String>, &'static str> {
    let line = text
        .split(|letter: char| letter.is_control() || letter.is_whitespace())
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    if line.chars().count() > WORDS_LIMIT {
        return Err("mission_words_too_long");
    }
    Ok((!line.is_empty()).then_some(line))
}

/// A mission the operator stopped, until it goes on.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Halt {
    /// Names this stop: drawn from the mission's question count
    /// (`Mission::question_seq`), so the words it goes on with share the
    /// answers' delivery and never an answer's key.
    pub key: u64,
    pub since_unix_ms: u64,
    pub stage: HaltStage,
    /// Why the words of the last `다시 시작` did not reach the Conductor.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failed: Option<AnswerFailure>,
    /// Words of the operator's no turn of the Conductor's took: they could
    /// not be handed over, or the operator stopped the mission again or
    /// ended it first. The box starts with them, in every window.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unsent: Option<String>,
    /// Every agent of the mission the stop met, each once.
    #[serde(default)]
    pub agents: Vec<HaltedAgent>,
}

/// How far a stopped mission is on its way to going on.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "at", rename_all = "snake_case")]
pub enum HaltStage {
    /// Everyone rests; the box asks what to change.
    Stopped,
    /// The operator went on with words, which are on their way to the
    /// Conductor until a turn of its is seen to have taken them. Everyone
    /// still rests.
    Telling {
        words: Answer,
        /// The engine typed them into the Conductor's pane and answered so:
        /// the turn it begins next is theirs.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        typed: bool,
    },
    /// The Conductor has the words, or was asked to end the mission, and
    /// changes the plan; everyone else still rests until its turn ended
    /// normally with nothing asked.
    Planning {
        since_unix_ms: u64,
        /// The words went into a turn that ran: the agent takes them in it
        /// after one of its tools, or keeps them for a turn of their own.
        /// Nothing tells the core which, so that turn is owed until
        /// `QUEUED_WAIT_MS` passed.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        queued: bool,
    },
}

impl Halt {
    /// Whether the stop holds the Conductor (`conductor`) or another agent
    /// of the mission: nothing of Hide's reaches it. Only the Conductor is
    /// let go before the rest, once the operator's words go to it.
    pub(crate) fn holds(&self, conductor: bool) -> bool {
        !conductor || self.stage == HaltStage::Stopped
    }

    /// The words on their way to the Conductor.
    pub(crate) fn telling(&self) -> Option<&Answer> {
        match &self.stage {
            HaltStage::Telling { words, .. } => Some(words),
            _ => None,
        }
    }

    /// The operator's words no turn took yet, which a stop or an end that
    /// comes first keeps.
    pub(crate) fn untaken(&self) -> Option<String> {
        self.telling()
            .map(|words| words.text.clone())
            .or_else(|| self.unsent.clone())
    }

    /// The agent `id` as the stop knows it.
    pub(crate) fn agent(&self, id: &str) -> Option<&HaltedAgent> {
        self.agents.iter().find(|agent| agent.id == id)
    }
}

/// Why no agent starts in a mission stopped as `halt` says, with when one
/// may again.
pub(crate) fn start_refusal(halt: &Halt) -> String {
    let when = match halt.stage {
        HaltStage::Stopped => {
            "the operator stopped the mission; a start works again once they press go on"
        }
        HaltStage::Telling { .. } | HaltStage::Planning { .. } => {
            "the mission goes on once you changed the plan: end this turn with nothing asked and Hide tells you to go on, then start what the plan holds"
        }
    };
    crate::coordination::refusal("mission_stopped", when)
}

/// Why an agent whose start was under way at the stop has not its brief,
/// with what gives it: one that runs already (`started`) rests without it,
/// and one its start would carry it to was not started.
pub(crate) fn brief_refusal(halt: &Halt, started: bool) -> String {
    let when = match halt.stage {
        HaltStage::Stopped => "once the operator presses go on",
        HaltStage::Telling { .. } | HaltStage::Planning { .. } => {
            "once you changed the plan and Hide tells you to go on"
        }
    };
    let detail = if started {
        format!(
            "the agent started and rests without its brief, since the operator stopped the mission; run the same command again {when}, and it types the brief"
        )
    } else {
        format!(
            "no agent was started, since the operator stopped the mission; run the same command again {when}, and it starts the agent"
        )
    };
    crate::coordination::refusal("mission_stopped", &detail)
}

/// One agent of a stopped mission.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct HaltedAgent {
    /// Its registration in the delivery ledger.
    pub id: String,
    pub state: HaltedState,
    /// Its turn was cut by the stop, so it is told to go on with its work
    /// when the mission does; an agent that rested is only let go.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub cut: bool,
    /// The stop paused the operator's own words waiting for it, which go on
    /// waiting for its rest when the mission goes on.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub line_paused: bool,
}

/// What became of stopping one agent.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "is", rename_all = "snake_case")]
pub enum HaltedState {
    /// Its own interrupt was pressed, or its turn cannot be read yet; Hide
    /// waits to see it rest.
    Stopping { since_unix_ms: u64, presses: u8 },
    /// Hide saw it at rest under the stop.
    Resting,
    /// It could not be stopped, and why. Pressing again tries it again.
    Failed { why: HaltFailure },
}

/// Why an agent of a stopped mission is not at rest, in the operator's words
/// on the screens.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, schemars(rename = "MissionHaltFailure"))]
pub enum HaltFailure {
    /// The device it runs on is not connected.
    DeviceDisconnected,
    /// Its definition names no key that interrupts a turn.
    Unsupported,
    /// Its interrupt was pressed and Hide did not see its turn end.
    Unconfirmed,
}

/// How long Hide waits to see an agent rest after its interrupt was
/// pressed, before it is pressed again or named as not stopped: an agent
/// writes its turn's end within a second or two of the key, and the screen
/// is read within one more.
pub(crate) const SETTLE_MS: u64 = 6_000;
/// How long the turn the operator's words are owed (`Planning::queued`) may
/// take to begin after the one they went into ended: the agent's own Stop
/// hooks run in between. Past it the ended turn took them after all. Late is
/// fine for the others and early is not, so it is long.
pub(crate) const QUEUED_WAIT_MS: u64 = 60_000;
/// How many times one press of the operator interrupts an agent: the first
/// key of an agent with messages of its own waiting takes those back into
/// its input and leaves the turn running, and the second ends it.
pub(crate) const PRESSES: u8 = 2;

/// What Hide sees an agent of a stopped mission do.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Seen {
    /// A turn of its runs.
    Working,
    /// Nothing of it goes on, or it asks the operator: no key is owed.
    Resting,
    /// Its turn is over and work it started in the background still runs,
    /// which no key of its stops.
    Background,
    /// Its turn cannot be read now.
    Unread,
    /// Its machine is not connected.
    Away,
}

/// What the stop does about an agent next.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Step {
    /// As it stands.
    Keep,
    /// Its own interrupt, as the press numbered here.
    Press(u8),
    /// This is what is known of it now.
    Now(Next),
}

/// A state a step moves an agent to, without its clock.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Next {
    Stopping,
    Resting,
    Failed(HaltFailure),
}

/// What the stop does about an agent that stands at `state` (none before
/// the stop met it) and is seen as `seen` at `now`. An agent that works
/// again after Hide saw it rest was moved by the operator's own hand or by
/// itself, and is left alone: the screens say it works.
pub(crate) fn step(state: Option<&HaltedState>, seen: Seen, now: u64) -> Step {
    match (state, seen) {
        (Some(HaltedState::Resting), _) => Step::Keep,
        (_, Seen::Resting | Seen::Background) => Step::Now(Next::Resting),
        (Some(HaltedState::Failed { .. }), _) => Step::Keep,
        (_, Seen::Away) => Step::Now(Next::Failed(HaltFailure::DeviceDisconnected)),
        (None, Seen::Working) => Step::Press(1),
        (None, Seen::Unread) => Step::Now(Next::Stopping),
        (
            Some(HaltedState::Stopping {
                since_unix_ms,
                presses,
            }),
            seen,
        ) => {
            if seen == Seen::Working && *presses == 0 {
                Step::Press(1)
            } else if now.saturating_sub(*since_unix_ms) < SETTLE_MS {
                Step::Keep
            } else if seen == Seen::Working && *presses < PRESSES {
                Step::Press(presses + 1)
            } else {
                Step::Now(Next::Failed(HaltFailure::Unconfirmed))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_agent_at_rest_needs_no_key_and_one_at_work_is_pressed_again_once_then_named() {
        assert_eq!(step(None, Seen::Resting, 0), Step::Now(Next::Resting));
        assert_eq!(step(None, Seen::Background, 0), Step::Now(Next::Resting));
        assert_eq!(step(None, Seen::Working, 0), Step::Press(1));
        let pressed = |presses| HaltedState::Stopping {
            since_unix_ms: 1_000,
            presses,
        };
        assert_eq!(
            step(Some(&pressed(1)), Seen::Working, 1_000 + SETTLE_MS - 1),
            Step::Keep
        );
        assert_eq!(
            step(Some(&pressed(1)), Seen::Working, 1_000 + SETTLE_MS),
            Step::Press(2)
        );
        assert_eq!(
            step(Some(&pressed(2)), Seen::Working, 1_000 + SETTLE_MS),
            Step::Now(Next::Failed(HaltFailure::Unconfirmed))
        );
        assert_eq!(
            step(Some(&pressed(2)), Seen::Resting, 1_001),
            Step::Now(Next::Resting)
        );
    }

    #[test]
    fn an_agent_away_is_named_at_once_and_one_moved_by_hand_is_left_alone() {
        assert_eq!(
            step(None, Seen::Away, 0),
            Step::Now(Next::Failed(HaltFailure::DeviceDisconnected))
        );
        assert_eq!(
            step(Some(&HaltedState::Resting), Seen::Working, u64::MAX),
            Step::Keep
        );
    }

    #[test]
    fn the_words_are_one_line_and_a_blank_box_is_none() {
        assert_eq!(words(" \n\t "), Ok(None));
        assert_eq!(
            words("로그인 화면은\n내가 할게."),
            Ok(Some("로그인 화면은 내가 할게.".into()))
        );
        assert_eq!(
            words(&"가".repeat(WORDS_LIMIT + 1)),
            Err("mission_words_too_long")
        );
    }
}
