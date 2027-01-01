//! The one mark that a turn runs in a thread ([`ThreadTurn`]), kept on its
//! line from before its prompt goes to the agent until the turn ended, and
//! what a start makes of one it finds (ADR 0074).

use serde::{Deserialize, Serialize};

use super::{RunTurnEnd, ThreadBody, ThreadLine};
use crate::desk::left_rooms::LeftRooms;
use crate::model::{
    DeskApprovalState, DeskItem, DeskLostWork, DeskQueuedMessage, DeskReplyFile, DeskReplyState,
};
use crate::runtime::MissionInput;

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
    /// When it started. Its prompt's request to the agent has this number, so
    /// whether the agent got it is read from its room (docs/adr/0073).
    #[serde(default)]
    pub at_ms: u64,
    /// Its agent began it by itself, with this line of its room.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub own: Option<u64>,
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
    /// goes once its run, if it was one's, is told (`Runtime::desk_cut_asks`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cut: Option<DeskLostWork>,
}

/// What only Hide knows of the turn under way: what its agent's room does not
/// hold and the thread's words do not say. It is kept with the thread's words
/// (`ThreadBody::turn`) and not in the index, which is written whole for
/// every thread and held under one cap, since a message can be long.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct TurnKept {
    /// Which turn it is of ([`ThreadTurn::at_ms`]): of another it says
    /// nothing.
    pub at_ms: u64,
    /// The message that began it, as it left the line.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<DeskQueuedMessage>,
    /// It runs one of the agent's own commands.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub command: bool,
    /// The instructions its prompt was given. An edit while it runs belongs
    /// to the next turn, even if this one finishes successfully.
    #[serde(default)]
    pub guide: String,
    /// The letters and end lines of its sessions it was handed, its thread's
    /// own once it ends done (`runtime::desk::parent`).
    #[serde(default, skip_serializing_if = "TurnRead::is_empty")]
    pub read: TurnRead,
    /// The files it opened for the operator, which its reply carries.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<DeskReplyFile>,
    /// The automation drafts its agent put on its reply (`hide automation
    /// draft`, round-3 카드), which its reply carries.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub drafts: Vec<crate::automations::DraftCard>,
    /// The bot automations its agent changed (`hide automation edit` from
    /// its seat, round-3 정한 것 3), whose cards its reply carries.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub changed: Vec<String>,
    /// The threads it called a bot in (`hide thread call`), or asked the
    /// person in once their talk's count was used up: its reply is no
    /// conclusion of those talks (`talk::desk_talk_kept_open`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub called: Vec<u64>,
    /// The waiting messages its agent took while it ran (`desk/deliver.rs`),
    /// each with what reached the agent in place of its words.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub delivered: Vec<(u64, Option<String>)>,
    /// The conversation's items that came while it ran, oldest first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub items: Vec<TurnItem>,
    /// The cards its agent's requests stand on, answered ones too, oldest
    /// first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cards: Vec<TurnCard>,
}

/// The card one request of the agent stands on.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct TurnCard {
    pub item: u64,
    /// When it came, which names the ask to everyone told of it.
    pub since_ms: u64,
    /// The agent's own id of the request.
    pub request: serde_json::Value,
}

/// Where an item of the conversation came in a turn: after so many bytes of
/// its words and so many lines of what it did.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct TurnItem {
    pub id: u64,
    pub words: usize,
    pub lines: usize,
}

/// The items a turn's record keeps the places of, as many as the turn keeps
/// lines; past it the oldest goes, and stands before the reply.
const MAX_TURN_ITEMS: usize = crate::desk::MAX_TURN_LINES;

impl TurnKept {
    pub(crate) fn item(&mut self, item: TurnItem) {
        if self.items.len() == MAX_TURN_ITEMS {
            self.items.remove(0);
        }
        self.items.push(item);
    }

    /// Past the cap the card asked first goes: it is answered, since an agent
    /// asks one after another.
    pub(crate) fn card(&mut self, card: TurnCard) {
        if self.cards.len() == MAX_TURN_ITEMS {
            self.cards.remove(0);
        }
        self.cards.push(card);
    }
}

/// What a turn was handed of its thread's sessions, threads and missions.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct TurnRead {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub results: Vec<u64>,
    /// It was told that the thread of one of those results asks something.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub results_asking: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub letters: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ends: Vec<(String, u64)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub asks: Vec<(String, u64)>,
    /// What the missions the thread conducts owed it (D-03, D-18).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub missions: Vec<MissionInput>,
}

impl TurnRead {
    /// Whether any of it is among `other`.
    pub(crate) fn meets(&self, other: &Self) -> bool {
        fn any<T: PartialEq>(one: &[T], other: &[T]) -> bool {
            one.iter().any(|one| other.contains(one))
        }
        any(&self.results, &other.results)
            || any(&self.letters, &other.letters)
            || any(&self.ends, &other.ends)
            || any(&self.asks, &other.asks)
            || any(&self.missions, &other.missions)
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.results.is_empty()
            && self.letters.is_empty()
            && self.ends.is_empty()
            && self.asks.is_empty()
            && self.missions.is_empty()
    }
}

impl ThreadLine {
    /// Whether the turn under way goes on in a room this Hide took over.
    fn goes_on(&self, left: &LeftRooms) -> bool {
        self.turn.is_some_and(|turn| turn.cut.is_none()) && left.holds(self.number)
    }

    /// The turn an end of Hide cut that the person has not decided on.
    pub(crate) fn cut_turn(&self) -> Option<(ThreadTurn, DeskLostWork)> {
        let turn = self.turn.filter(|turn| !turn.woken)?;
        Some((turn, turn.cut?))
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

    /// A run's first turn that runs in no room went with Hide and failed, as
    /// its report says, or was stopped before. An older Hide marked every one
    /// by an end not written. A later one is its run's only while that run
    /// goes, which the automations' book says (`Runtime::desk_cut_asks`).
    pub(super) fn settle_run(&mut self, left: &LeftRooms) {
        if !self.goes_on(left) && self.run.as_ref().is_some_and(|run| run.ended.is_none()) {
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
    /// one step a thread and a conversation both take. A turn that goes on in
    /// a room of `left` is no such turn, and its cards wait.
    pub(crate) fn settle_start(&mut self, body: &mut ThreadBody, left: &LeftRooms) -> bool {
        let goes_on = self.goes_on(left);
        let guest_goes_on = self
            .guest
            .as_ref()
            .is_some_and(|guest| left.holds(guest.line));
        // A hidden seat's turn, and work it left running, is told to the
        // device it works for.
        let asked = !left.holds(self.number) && self.settle_asked(body, None);
        self.settle_turn(body, goes_on)
            | asked
            | (!goes_on && !guest_goes_on && body.close_cards())
            | self.settle_ask(body)
            | self.settle_away(body)
    }

    /// [`Self::settle_start`] for a thread at rest, whose words a start does
    /// not read: once they are read, only a turn that never reached the index
    /// can be found in them.
    pub(crate) fn settle_read(&mut self, body: &mut ThreadBody) -> bool {
        self.turn.is_none() && self.settle_turn(body, false)
    }

    /// What became of the turn a stop of Hide found under way, as the words
    /// `body` say: one whose message still waits never began, one whose
    /// reply stands there ended with it, one the operator stopped is over,
    /// what woke one is given again, one that `goes_on` in its room stays under
    /// way, and any other is cut. Whether the line or the words changed.
    fn settle_turn(&mut self, body: &mut ThreadBody, goes_on: bool) -> bool {
        // A stop came between the two files as it began: its message left
        // the line in the words alone, or came and left it with the index
        // knowing nothing of it, and no agent has it.
        if self.turn.is_none()
            && self.asked.is_none()
            && let Some((message, at_ms)) = body.unanswered()
            && (self.queued as usize > body.queued.len()
                || self.last_at_ms < at_ms && body.began(message))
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
        } else if goes_on {
            return false;
        } else if turn.stopped {
            self.turn_ends(RunTurnEnd::Stopped);
            self.summarize(body);
        } else if turn.cut.is_none() {
            // A result a turn had been told rides an ordinary one alone.
            for result in &mut body.conversation.results {
                result.attempted &= !turn.woken;
            }
            // What its agent never got is nothing it may have done.
            if turn.prompted
                && let Some(kept) = body.kept_of(&turn)
            {
                body.given = kept.read.clone();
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

    /// Whether message `message` began the last turn that began here.
    fn began(&self, message: u64) -> bool {
        let began = self.turn.as_ref().and_then(|turn| turn.message.as_ref());
        began.is_some_and(|one| one.id == message)
    }

    /// The last message and when it came, when nothing came of it: no reply
    /// and no notice of why there is none. An automation's run tells its own end.
    fn unanswered(&self) -> Option<(u64, u64)> {
        self.conversation
            .items
            .iter()
            .rev()
            .find_map(|item| match item {
                DeskItem::User {
                    id, author, at_ms, ..
                } => Some(author.run().is_none().then_some((*id, *at_ms))),
                // A bot called here answered its own thread's message.
                DeskItem::Reply { .. } if item.called_answer() => None,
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
            line.settle_turn(&mut body, false);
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
        assert!(!line.held() && line.cut_turn().is_none());
    }

    /// An answer of a bot called in the room comes while another turn of the
    /// room runs: it answers no message of that turn, and a question card
    /// that turn put up before it stays the turn's.
    #[test]
    fn a_called_bot_s_answer_is_no_end_of_the_room_s_own_turn() {
        let mut line = ThreadLine::new(1, None, "", &[]);
        let mut body = ThreadBody::lost(&mut line);
        let items = json!([
            {"kind": "user", "id": 1, "text": "일", "at_ms": 4, "mentions": []},
            {"kind": "ask", "id": 2, "question": "할까요?", "choices": [], "session": null,
                "at_ms": 5, "answer": null, "no_result": true},
            {"kind": "reply", "id": 3, "agent": "claude", "text": "답", "at_ms": 6,
                "state": "done", "bot": "b1", "automation_threads": [7]},
        ]);
        body.conversation.items = serde_json::from_value(items).unwrap();
        assert!(body.conversation.items[2].called_answer());
        assert_eq!(body.unanswered(), Some((1, 4)));
        assert!(body.conversation.carded());
        body.conversation.spend_no_result();
        let spent = &body.conversation.items[1];
        assert!(
            matches!(
                spent,
                DeskItem::Ask {
                    no_result: false,
                    ..
                }
            ),
            "{spent:?}"
        );
    }

    /// Only what a cut turn's agent got is told as given before: a turn that
    /// never reached it left nothing half done.
    #[test]
    fn a_cut_turn_leaves_what_it_was_given_only_when_its_agent_got_it() {
        let read = |letter: &str| TurnRead {
            letters: vec![letter.into()],
            ..TurnRead::default()
        };
        for prompted in [true, false] {
            let mut line = ThreadLine::new(1, None, "", &[]);
            let mut body = ThreadBody::lost(&mut line);
            let turn = ThreadTurn {
                woken: true,
                at_ms: 3,
                prompted,
                ..ThreadTurn::default()
            };
            line.turn = Some(turn);
            body.turn = Some(Box::new(TurnKept {
                at_ms: 3,
                read: read("a"),
                ..TurnKept::default()
            }));
            line.settle_turn(&mut body, false);
            assert_eq!(body.given.meets(&read("a")), prompted);
            assert!(!body.given.meets(&read("b")), "a later letter is new");
        }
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
            line.settle_turn(&mut body, false);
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
            line.settle_run(&LeftRooms::default());
            assert_eq!(line.run_end(), Some(end));
            assert_eq!(line.turn, None, "its report tells it, and nothing asks");
        }
        let mut rests = line(Some(RunTurnEnd::Done), None);
        rests.settle_run(&LeftRooms::default());
        assert_eq!(rests.run_end(), Some(RunTurnEnd::Done));
        for ended in [RunTurnEnd::Failed, RunTurnEnd::Done] {
            let mut later = line(Some(ended), on);
            later.settle_run(&LeftRooms::default());
            assert_eq!(later.turn, on);
        }
    }
}
