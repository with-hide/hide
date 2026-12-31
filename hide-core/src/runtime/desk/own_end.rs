//! How a turn a bot's agent started on its own ended, read from its record.
//!
//! ACP answers no prompt for such a turn, and the one message its adapter
//! ends it with ([`hide_desk::adapter::OwnTurnEnd`]) is the same for a turn
//! the provider refused, whose error comes as the reply's words
//! (claude-agent-acp 0.99.1); after a prompt that failed before the model
//! said anything it does not come at all. The agent's record says both, by
//! the reading a session's conversation is drawn by
//! (`_meta.hide.turn_end`, `hide_session::thread`), so while such a turn runs
//! its record is read on, and its end waits for what the record says.

use serde_json::Value;

/// A turn the agent started on its own, as its seat knows it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct OwnTurn {
    pub tag: u64,
    /// When the turn before it ended: what the record wrote until then is
    /// none of its.
    pub after_ms: u64,
    /// Its adapter told its end.
    pub ended: bool,
}

/// Why the provider ended a turn before the agent did.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Cut {
    Error,
    /// The account it runs on has no usage left.
    Limit,
}

/// What the record wrote last of the turn.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Newest {
    Words,
    Work,
    Cut(Cut),
}

/// The reads a cut stands through, a minute at the record's interval, before
/// it ends a turn whose adapter tells no end of it. Claude Code went on by
/// itself 6 and 31 seconds after two of five such refusals.
const UNTOLD_READS: u8 = 20;

/// The record's reading of [`OwnTurn`].
#[derive(Debug)]
pub(super) struct Reading {
    turn: OwnTurn,
    newest: Option<Newest>,
    /// The reads what is newest stood through.
    stood: u8,
}

impl Reading {
    pub(super) fn new(turn: OwnTurn) -> Self {
        Self {
            turn,
            newest: None,
            stood: 0,
        }
    }

    pub(super) fn tag(&self) -> u64 {
        self.turn.tag
    }

    /// The seat's newest word of the turn.
    pub(super) fn told(&mut self, turn: OwnTurn) {
        self.turn = turn;
    }

    /// Takes one update of the record, read in its order. One with no time
    /// counts only when read `forward`, after what was read before.
    pub(super) fn take(&mut self, update: &Value, forward: bool) {
        let hide = update.pointer("/_meta/hide");
        let of_it = match hide.and_then(|hide| hide["at_ms"].as_u64()) {
            Some(at) => at >= self.turn.after_ms,
            None => forward,
        };
        if !of_it {
            return;
        }
        let cut = hide.and_then(|hide| hide["turn_end"]["reason"].as_str());
        let newest = match (cut, update["sessionUpdate"].as_str()) {
            (Some("error"), _) => Newest::Cut(Cut::Error),
            (Some("limit"), _) => Newest::Cut(Cut::Limit),
            (None, Some("agent_message_chunk")) => Newest::Words,
            (
                _,
                Some(
                    "tool_call" | "tool_call_update" | "agent_thought_chunk" | "user_message_chunk",
                ),
            ) => Newest::Work,
            _ => return,
        };
        if self.newest.replace(newest) != Some(newest) {
            self.stood = 0;
        }
    }

    /// Once a read was taken: how the turn ended, when that is known. A
    /// turn's last record is its words or its cut, so anything else is a
    /// record still being written, read once more; one more read later it
    /// ended as its adapter told. A cut the adapter told no end of ends the
    /// turn once it stood through [`UNTOLD_READS`].
    pub(super) fn over(&mut self) -> Option<Option<Cut>> {
        let cut = match self.newest {
            Some(Newest::Cut(cut)) => Some(cut),
            _ => None,
        };
        let known = cut.is_some() || self.newest == Some(Newest::Words);
        let over = match self.turn.ended {
            true => known || self.stood > 0,
            false => cut.is_some() && self.stood >= UNTOLD_READS,
        };
        self.stood = match self.turn.ended || cut.is_some() {
            true => self.stood.saturating_add(1),
            false => 0,
        };
        over.then_some(cut)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn turn(ended: bool) -> OwnTurn {
        OwnTurn {
            tag: 4,
            after_ms: 100,
            ended,
        }
    }

    fn words(at: u64) -> Value {
        json!({"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": "Done."}, "_meta": {"hide": {"at_ms": at}}})
    }

    fn call(at: u64) -> Value {
        json!({"sessionUpdate": "tool_call", "toolCallId": "t1", "title": "Bash", "_meta": {"hide": {"at_ms": at}}})
    }

    fn cut(reason: &str, at: u64) -> Value {
        json!({"sessionUpdate": "tool_call_update", "toolCallId": "turn_end:r1", "_meta": {"hide": {"at_ms": at, "turn_end": {"reason": reason}}}})
    }

    /// The adapter told the end; the record says how it came.
    #[test]
    fn an_ended_turn_is_what_its_record_wrote_last() {
        for (wrote, ended) in [
            (vec![call(110), words(120)], None),
            (vec![call(110), cut("error", 120)], Some(Cut::Error)),
            (vec![cut("limit", 120)], Some(Cut::Limit)),
            // The turn before it failed; this one answered.
            (vec![cut("error", 90), words(120)], None),
        ] {
            let mut reading = Reading::new(turn(true));
            for update in &wrote {
                reading.take(update, true);
            }
            assert_eq!(reading.over(), Some(ended), "{wrote:?}");
        }
    }

    /// The record writes behind the adapter's message: an end it does not
    /// show yet, or only the failure of the turn before, waits one read.
    #[test]
    fn an_end_the_record_does_not_show_yet_waits_one_more_read() {
        let mut reading = Reading::new(turn(true));
        reading.take(&cut("error", 90), true);
        assert_eq!(reading.over(), None);
        reading.take(&cut("error", 120), true);
        assert_eq!(reading.over(), Some(Some(Cut::Error)));

        let mut reading = Reading::new(turn(true));
        reading.take(&call(110), true);
        assert_eq!(reading.over(), None);
        assert_eq!(reading.over(), Some(None), "it ended as its adapter told");
    }

    /// The adapter tells no end of it: the record's cut ends it once it stood
    /// a minute, a turn at work goes on however often it is read, and so does
    /// one that writes again after its cut.
    #[test]
    fn a_cut_ends_a_turn_its_adapter_tells_no_end_of() {
        let mut reading = Reading::new(turn(false));
        reading.take(&words(110), true);
        assert_eq!((reading.over(), reading.over()), (None, None));
        let stands = |reading: &mut Reading| (0..UNTOLD_READS).all(|_| reading.over().is_none());
        reading.take(&cut("error", 120), true);
        assert!(stands(&mut reading));
        reading.take(&words(130), true);
        assert_eq!(reading.over(), None, "it went on by itself");
        reading.take(&cut("error", 140), true);
        assert!(stands(&mut reading));
        assert_eq!(reading.over(), Some(Some(Cut::Error)));
    }
}
