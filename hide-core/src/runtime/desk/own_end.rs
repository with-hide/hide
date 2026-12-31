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

/// The record's reading of [`OwnTurn`].
#[derive(Debug)]
pub(super) struct Reading {
    turn: OwnTurn,
    newest: Option<Newest>,
    /// The last read left it to one more: the record writes behind what the
    /// adapter tells, or holds an end the adapter has yet to tell.
    settling: bool,
}

impl Reading {
    pub(super) fn new(turn: OwnTurn) -> Self {
        Self {
            turn,
            newest: None,
            settling: false,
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
        self.newest = Some(newest);
    }

    /// Once a read was taken: how the turn ended, when that is known. A
    /// turn's last record is its words or its cut, so anything else is a
    /// record still being written, read once more; one more read later it
    /// ended as its adapter told. A cut the adapter told no end of ends the
    /// turn by the next read, past what the adapter may still be telling.
    pub(super) fn over(&mut self) -> Option<Option<Cut>> {
        let cut = match self.newest {
            Some(Newest::Cut(cut)) => Some(cut),
            _ => None,
        };
        let waited = std::mem::replace(&mut self.settling, self.turn.ended || cut.is_some());
        let known = cut.is_some() || self.newest == Some(Newest::Words);
        match self.turn.ended {
            true => (known || waited).then_some(cut),
            false => (cut.is_some() && waited).then_some(cut),
        }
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

    /// The adapter tells no end of it: the record's cut ends it, a read
    /// later, and a turn at work goes on however often it is read.
    #[test]
    fn a_cut_ends_a_turn_its_adapter_tells_no_end_of() {
        let mut reading = Reading::new(turn(false));
        reading.take(&words(110), true);
        assert_eq!((reading.over(), reading.over()), (None, None));
        reading.take(&cut("error", 120), true);
        assert_eq!(reading.over(), None);
        assert_eq!(reading.over(), Some(Some(Cut::Error)));
    }
}
