//! The one mark that a turn runs in a thread ([`ThreadTurn`]), kept on its
//! line from before its prompt goes to the agent until the turn ended, and
//! what a start makes of one it finds (ADR 0074).

use serde::{Deserialize, Serialize};

use super::{RunTurnEnd, ThreadBody, ThreadLine};
use crate::model::{DeskApprovalState, DeskItem, DeskLostWork, DeskReplyState};

/// A turn under way. What a later Hide keeps of it is an optional field, so
/// this one reads past it, as an older Hide reads past the whole mark.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct ThreadTurn {
    /// The message it answers; none for one its agent began by itself, and
    /// one Hide started without a message.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<u64>,
    /// Hide started it on what its sessions and its bot's threads owe it.
    /// Nothing took that until the turn is done, so once cut it is given
    /// again, with a word that part of it may be done already, and the
    /// person is asked nothing.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub woken: bool,
    /// The first number an item of its own can have, so a reply from there
    /// on is this turn's end and none before it is.
    #[serde(default)]
    pub from: u64,
    /// When it started.
    #[serde(default)]
    pub at_ms: u64,
    /// Its prompt went into the agent's session. Until then, and while that
    /// is not on disk yet, the agent may never have got its message.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub prompted: bool,
    /// The operator stopped it, and its agent has not said so yet: an end of
    /// Hide before that cut nothing they still want.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub stopped: bool,
    /// Hide ended under it, as a start found: it runs no more. The person
    /// says whether its bot goes on, but for one that was `woken`, whose mark
    /// stays until the thread's next turn.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cut: Option<DeskLostWork>,
}

impl ThreadLine {
    /// The turn an end of Hide cut that the person has not decided on.
    pub(crate) fn cut_turn(&self) -> Option<(ThreadTurn, DeskLostWork)> {
        let turn = self.turn.filter(|turn| !turn.woken)?;
        Some((turn, turn.cut?))
    }

    /// Whether an end of Hide cut the turn that had what it is given again.
    pub(crate) fn given_again(&self) -> bool {
        self.turn
            .is_some_and(|turn| turn.woken && turn.cut.is_some())
    }

    /// How the run it works for ended; none while a turn of it is under way,
    /// to come, or cut with its run not told yet (`cut.rs`). A run whose turn
    /// failed or was stopped is over, whatever comes after.
    pub(crate) fn run_end(&self) -> Option<RunTurnEnd> {
        let ended = self.run.as_ref()?.ended?;
        (ended != RunTurnEnd::Done || self.turn.is_none()).then_some(ended)
    }

    /// The agent never took message `item`, which began the turn under way:
    /// there was none, and the thread works for no run if that was the run's
    /// own, which begins again with it.
    pub(crate) fn turn_untaken(&mut self, item: u64) {
        self.turn = None;
        if self.run.take_if(|run| run.item == item).is_some() {
            self.reporting = false;
        }
    }

    /// The turn under way ended, as `ended` for the run it is of.
    pub(crate) fn turn_ends(&mut self, ended: RunTurnEnd) {
        if self.turn.take().is_some()
            && let Some(run) = &mut self.run
            && matches!(run.ended, None | Some(RunTurnEnd::Done))
        {
            run.ended = Some(ended);
        }
    }

    /// No turn runs at a start: a run's first that did went with Hide and
    /// failed, as its report says, or was stopped before. An older Hide marked every one by an end
    /// not written. A later one is its run's only while that run goes, which
    /// the automations' book says (`Runtime::desk_cut_asks`).
    pub(super) fn settle_run(&mut self) {
        if self.run.as_ref().is_some_and(|run| run.ended.is_none()) {
            let stopped = self.turn.get_or_insert_default().stopped;
            self.turn_ends(match stopped {
                true => RunTurnEnd::Stopped,
                false => RunTurnEnd::Failed,
            });
        }
    }

    /// Settles with its words `body`, as a start reads them, what a stop of
    /// Hide cut short: its turn, its cards, its questions and what it holds of
    /// a bot of another device. Whether the line or the words changed. The
    /// one step a thread and a conversation both take.
    pub(super) fn settle_start(&mut self, body: &mut ThreadBody) -> bool {
        // A hidden seat's turn is told to the device it works for.
        let asked = self.settle_asked(body, None);
        self.settle_turn(body)
            | asked
            | body.close_cards()
            | self.settle_ask(body)
            | self.settle_away(body)
    }

    /// What became of the turn a stop of Hide found under way, as the words
    /// `body` say: one whose message still waits never began, one whose
    /// reply stands there ended with it, one the operator stopped is over,
    /// what woke one is given again, and any other is cut. Whether the line or the words changed.
    fn settle_turn(&mut self, body: &mut ThreadBody) -> bool {
        // A stop came between the two files as it began: its message left
        // the line in the words alone, and no agent has it.
        if self.turn.is_none()
            && self.asked.is_none()
            && self.queued as usize > body.queued.len()
            && let Some(message) = body.unanswered()
        {
            self.turn = Some(ThreadTurn {
                message: Some(message),
                from: body.conversation.next_id + 1,
                ..ThreadTurn::default()
            });
            self.summarize(body);
        }
        let Some(turn) = self.turn else {
            return false;
        };
        let decided = turn.cut.is_some_and(|cut| body.heard(&cut_id(cut)));
        if let Some(item) = turn.message
            && !decided
            && body.queued.iter().any(|message| message.id == item)
        {
            self.turn_untaken(item);
        } else if decided || body.ended_since(turn.from) {
            self.turn = None;
            self.summarize(body);
        } else if turn.stopped {
            self.turn_ends(RunTurnEnd::Stopped);
            self.summarize(body);
        } else if turn.cut.is_none() {
            // A result a turn had been told rides an ordinary one alone.
            for result in &mut body.conversation.results {
                result.attempted &= !turn.woken;
            }
            self.turn = Some(ThreadTurn {
                cut: Some(DeskLostWork {
                    at_unix_ms: crate::links::now_ms(),
                }),
                ..turn
            });
        } else {
            return false;
        }
        true
    }
}

/// What the person decided on turn `cut` is heard by ([`ThreadBody::hear`]):
/// written with the message that goes on with it, before the index lets the
/// turn go, so a stop between the two files neither asks nor sends again.
pub(crate) fn cut_id(cut: DeskLostWork) -> String {
    format!("cut/{}", cut.at_unix_ms)
}

impl ThreadBody {
    /// Whether a turn whose items are numbered from `from` on left its reply
    /// here. A guest's reply is no turn of this thread's seat, and the empty
    /// one a turn holds a place with (`desk_work_anchor`) is no end.
    fn ended_since(&self, from: u64) -> bool {
        self.conversation.items.iter().any(|item| match item {
            DeskItem::Reply {
                id,
                bot: None,
                state,
                end,
                text,
                lines,
                ..
            } => {
                *id >= from
                    && (*state == DeskReplyState::Done
                        || end.is_some()
                        || !text.is_empty()
                        || !lines.is_empty())
            }
            _ => false,
        })
    }

    /// Closes the cards no process waits on any more, as a start finds them;
    /// one of a bot of another device is that device's to settle. Whether
    /// there was one.
    fn close_cards(&mut self) -> bool {
        let mut closed = false;
        for item in &mut self.conversation.items {
            if let DeskItem::Approval {
                state: state @ DeskApprovalState::Waiting,
                bot: None,
                ..
            } = item
            {
                *state = DeskApprovalState::Closed;
                closed = true;
            }
        }
        closed
    }

    /// The last message, when nothing came of it: no reply and no notice of
    /// why there is none. An automation's run tells its own end.
    fn unanswered(&self) -> Option<u64> {
        self.conversation
            .items
            .iter()
            .rev()
            .find_map(|item| match item {
                DeskItem::User { id, author, .. } => Some(author.run().is_none().then_some(*id)),
                DeskItem::Reply { .. } | DeskItem::Notice { .. } => Some(None),
                _ => None,
            })
            .flatten()
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::desk::thread_store::ThreadRun;

    /// What a start makes of a turn it finds under way: one whose reply
    /// reached the words alone ended with it, one whose message still waits
    /// never began, one the person decided on stays decided, one that was
    /// woken is given again, an automation's run failed, and any other is
    /// cut. A guest's reply and the place a turn holds are no end of it.
    #[test]
    fn a_start_reads_what_became_of_a_turn_from_the_thread_s_words() {
        let user = json!({"kind": "user", "id": 1, "text": "일", "at_ms": 1, "mentions": []});
        let reply = |more: serde_json::Value| {
            let mut reply = json!({"kind": "reply", "id": 5, "agent": "claude", "text": "답",
                "at_ms": 1, "state": "done"});
            let fields = reply.as_object_mut().unwrap();
            fields.extend(more.as_object().unwrap().clone());
            reply
        };
        let turn = ThreadTurn {
            message: Some(1),
            from: 5,
            ..ThreadTurn::default()
        };
        let at = DeskLostWork { at_unix_ms: 9 };
        let cut = ThreadTurn {
            cut: Some(at),
            ..turn
        };
        let settled = |turn: ThreadTurn, items: &[serde_json::Value], waits: bool, heard: bool| {
            let mut line = ThreadLine::new(1, None, "", &[]);
            let mut body = ThreadBody::lost(&mut line);
            body.conversation.items = items
                .iter()
                .map(|item| serde_json::from_value(item.clone()).unwrap())
                .collect();
            if waits {
                let message = json!({"id": 1, "text": "일", "at_ms": 1, "mentions": []});
                body.queued = vec![serde_json::from_value(message).unwrap()];
            }
            if heard {
                body.hear(&cut_id(at), Some(7));
            }
            line.turn = Some(turn);
            line.settle_turn(&mut body);
            line
        };
        let asked = |line: &ThreadLine| line.cut_turn().is_some() && line.held();

        assert!(asked(&settled(
            turn,
            std::slice::from_ref(&user),
            false,
            false
        )));
        let stopped = reply(json!({"text": "", "state": "stopped",
            "end": {"reason": "interrupted", "worked_ms": 1}}));
        for ended in [reply(json!({})), stopped] {
            let line = settled(turn, &[user.clone(), ended], false, false);
            assert_eq!(line.turn, None);
        }
        let held_place = reply(json!({"text": "", "state": "stopped"}));
        for other in [
            held_place,
            reply(json!({"bot": "b1"})),
            reply(json!({"id": 4})),
        ] {
            assert!(asked(&settled(turn, &[user.clone(), other], false, false)));
        }
        assert_eq!(settled(turn, &[], true, false).turn, None);
        let stopped = ThreadTurn {
            stopped: true,
            ..turn
        };
        let line = settled(stopped, std::slice::from_ref(&user), false, false);
        assert_eq!(line.turn, None, "the operator stopped it");
        assert_eq!(
            settled(cut, std::slice::from_ref(&user), false, true).turn,
            None
        );
        assert_eq!(
            settled(cut, std::slice::from_ref(&user), false, false).turn,
            Some(cut),
            "found cut before, it is the same cut"
        );
        let woken = ThreadTurn {
            message: None,
            woken: true,
            ..turn
        };
        let line = settled(woken, &[user], false, false);
        assert!(line.given_again() && !line.held() && line.cut_turn().is_none());
    }

    /// The message of a turn a stop kept off the index left the line in the
    /// words alone: no agent has it, and it is asked about rather than gone.
    #[test]
    fn a_message_a_stop_left_between_the_two_files_is_asked_about() {
        let settled = |items: serde_json::Value| {
            let mut line = ThreadLine::new(1, None, "", &[]);
            let mut body = ThreadBody::lost(&mut line);
            body.conversation.items = serde_json::from_value(items).unwrap();
            line.queued = 1;
            line.settle_turn(&mut body);
            (line.cut_turn().is_some(), line.queued)
        };
        let user = json!({"kind": "user", "id": 1, "text": "일", "at_ms": 1, "mentions": []});
        let reply = json!({"kind": "reply", "id": 2, "agent": "claude", "text": "답",
            "at_ms": 1, "state": "done"});
        assert_eq!(settled(json!([user])), (true, 0));
        assert_eq!(settled(json!([user, reply])), (false, 1));
    }

    /// The one mark says that a run's turn is under way: while it stands the
    /// run has no end, however its turn before ended. A start fails the run
    /// its first turn was cut in, one an older Hide wrote included, which
    /// said so by an end not written, and reads one the operator stopped as
    /// that. Whose a later turn is, the automations' book says.
    #[test]
    fn a_run_s_turn_is_under_way_while_the_mark_stands_and_fails_at_a_start() {
        let line = |ended: Option<RunTurnEnd>, turn: Option<ThreadTurn>| {
            let mut line = ThreadLine::new(1, None, "", &[]);
            line.run = Some(ThreadRun {
                automation: "a1".into(),
                item: 1,
                ended,
            });
            line.turn = turn;
            line
        };
        let on = Some(ThreadTurn::default());
        assert_eq!(line(Some(RunTurnEnd::Done), on).run_end(), None);
        assert_eq!(
            line(Some(RunTurnEnd::Done), None).run_end(),
            Some(RunTurnEnd::Done)
        );
        let stopped = Some(ThreadTurn {
            stopped: true,
            ..ThreadTurn::default()
        });
        for (turn, end) in [
            (on, RunTurnEnd::Failed),
            (None, RunTurnEnd::Failed),
            (stopped, RunTurnEnd::Stopped),
        ] {
            let mut line = line(None, turn);
            line.settle_run();
            assert_eq!(line.run_end(), Some(end));
            assert_eq!(line.turn, None, "its report tells it, and nothing asks");
        }
        let mut rests = line(Some(RunTurnEnd::Done), None);
        rests.settle_run();
        assert_eq!(rests.run_end(), Some(RunTurnEnd::Done));
        for ended in [RunTurnEnd::Failed, RunTurnEnd::Done] {
            let mut later = line(Some(ended), on);
            later.settle_run();
            assert_eq!(later.turn, on);
        }
    }
}
