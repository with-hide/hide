//! A thread and a bot of another device (PRD bot-other-device, ADR 0072).
//!
//! The thread, its words and its count live in the core a person or a bot
//! called from; the called bot works on its own device, in a hidden seat
//! there. Each core keeps its half on a thread line of its own:
//!
//! - the calling one, on the thread's line, the bots of other devices that
//!   took part ([`AwayBot`]) and, while one does, the seat it works in there
//!   with the messages not answered yet ([`AwaySeat`]);
//! - the working one, on the hidden seat's line, whose thread it is for and
//!   how each message it was handed ended ([`AskedSeat`]), until the calling
//!   core has it on its disk.
//!
//! Every field is written only where used, so an older Hide reads both as it
//! reads any line: the thread as its room bot's, and the hidden seat as a
//! guest's seat of no thread it has (`ThreadLine::host` is [`ELSEWHERE`]),
//! which it lists nowhere.

use hide_peer_protocol::bots::SeatState;
use serde::{Deserialize, Serialize};

use crate::model::{DeskBotLook, DeskDeviceBot, DeskItem, DeskLostWork, DeskReplyState};

/// The host a hidden seat for another device's thread names: no thread of
/// this machine has the number 0.
pub(crate) const ELSEWHERE: u64 = 0;

/// The messages an [`AskedSeat`] remembers, so one that comes again is known:
/// a sender has at most [`AWAY_SAID_MAX`] not answered, so past this the
/// oldest whose end the calling core has goes.
pub(crate) const ASKED_KEPT: usize = 64;

/// The messages a thread holds for one bot of another device that have not
/// ended yet: one more is refused `desk_queued_full`, as a thread's own line
/// refuses it.
pub(crate) const AWAY_SAID_MAX: usize = crate::model::DESK_QUEUED_MAX;

const CORE: &str = "core:";
const BOT: &str = ":bot:";

/// The id a bot of another device goes by in this core, wherever a bot's id
/// stands (a thread's lead or guest, a call's two ends, a reply's writer, a
/// send's `to`): `core:<device>:bot:<id>`, spelled as an agent of another
/// core is (`crate::address::CoreAddress`). It is never one of this
/// machine's own, so an older Hide that reads it finds no bot and falls back
/// to the room's.
pub(crate) fn away_id(device: &str, bot: &str) -> String {
    format!("{CORE}{device}{BOT}{bot}")
}

/// The device and the bot's own id there, when `id` names a bot of another
/// device.
pub(crate) fn away_parts(id: &str) -> Option<(&str, &str)> {
    let (device, bot) = id.strip_prefix(CORE)?.split_once(BOT)?;
    (!device.is_empty() && !device.contains(':') && !bot.is_empty() && !bot.contains(':'))
        .then_some((device, bot))
}

pub(crate) fn is_away(id: &str) -> bool {
    away_parts(id).is_some()
}

/// A bot of another device that takes or took part in the thread: the name
/// and face it had last, so what it wrote stays its own once it left, was
/// renamed there or its device was let go.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct AwayBot {
    /// `core:<device>:bot:<id>` ([`away_id`]).
    pub id: String,
    /// Its device's name.
    pub device: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub look: Option<DeskBotLook>,
    /// The seat it works in there while it takes part; none once it left.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seat: Option<AwaySeat>,
}

impl AwayBot {
    /// It as a screen reads it, with why it cannot be reached now.
    pub(crate) fn shown(
        &self,
        unreachable: Option<crate::model::DeskBotUnreachable>,
    ) -> DeskDeviceBot {
        DeskDeviceBot {
            id: self.id.clone(),
            device_id: away_parts(&self.id)
                .map(|(device, _)| device.to_owned())
                .unwrap_or_default(),
            device: self.device.clone(),
            name: self.name.clone(),
            look: self.look,
            role: None,
            unreachable,
        }
    }
}

/// The hidden seat a bot of another device works in for this thread, as the
/// calling core keeps it.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct AwaySeat {
    /// The connection it is reached on, which a device id alone does not
    /// say: two devices may name themselves alike.
    pub key: String,
    /// Its name there, made here and used once.
    pub seat: String,
    /// The newest item of this thread it was handed: the next message
    /// carries the items after it (`ThreadGuest::read`).
    #[serde(default)]
    pub read: u64,
    /// How many messages it was handed, which numbers each one's id.
    #[serde(default)]
    pub handed: u64,
    /// The messages handed to it that have not ended, oldest first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub said: Vec<AwaySaid>,
    /// What it last told it does.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state: Option<SeatState>,
    /// The agent, model and effort it told it runs on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
    /// The cards and the question of it that stand in this thread, each by
    /// its id there and the item it is here.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cards: Vec<AwayCard>,
    /// A stop still to tell it, by its message id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stop: Option<String>,
    /// The start of its machine's Hide and the number of the doing it told
    /// last ([`hide_peer_protocol::bots::seat_now_order`]). Two machines that
    /// open each other hold two streams, each read on its own, so an earlier
    /// doing can come after a later one. In memory only: no stream outlives
    /// this Hide.
    #[serde(skip)]
    pub told: Option<(u64, u64)>,
}

impl AwaySeat {
    /// Whether a message of it is on its way or under way there: every one
    /// but those whose work went, which wait for the person.
    pub(crate) fn works(&self) -> bool {
        self.said.iter().any(|said| !said.gone())
    }

    /// Whether it told that its agent has a turn under way, one its agent
    /// began by itself included.
    pub(crate) fn runs(&self) -> bool {
        matches!(self.state, Some(SeatState::Thinking | SeatState::Asking))
    }

    /// Whether work its last turn left running goes on there: it tells that
    /// it waits, with no message of this thread to wait on.
    pub(crate) fn behind(&self) -> bool {
        self.state == Some(SeatState::Waiting) && !self.works()
    }

    /// Whether message `id` of this machine waits for the seat's answer.
    pub(crate) fn sent(&self, id: &str) -> bool {
        self.stop.as_deref() == Some(id)
            || self.said.iter().any(|said| said.id == id)
            || self
                .cards
                .iter()
                .any(|card| card.answer.as_ref().is_some_and(|(answer, _)| answer == id))
    }

    /// Hands it `said` under an id of its own, which this answers.
    pub(crate) fn hand(&mut self, said: AwaySaid) -> String {
        self.handed += 1;
        let id = format!("{}/{}", self.seat, self.handed);
        self.read = self.read.max(said.item);
        self.said.push(AwaySaid {
            id: id.clone(),
            ..said
        });
        id
    }

    /// The id the answer to its card that is item `item` here goes under.
    pub(crate) fn answer_id(&self, item: u64) -> String {
        format!("{}/answer/{item}", self.seat)
    }

    /// Its question that is item `item` waits here no more: its device is to
    /// be told, with the choice and the words it was answered with, if it
    /// was. Whether it had one.
    pub(crate) fn question_left(&mut self, item: u64, answer: Option<(Option<u32>, &str)>) -> bool {
        use hide_peer_protocol::bots;
        let id = self.answer_id(item);
        let Some(card) = self.cards.iter_mut().find(|card| card.item == item) else {
            return false;
        };
        card.answer = Some((
            id,
            bots::Answer {
                to: card.id.clone(),
                option: answer
                    .and_then(|(choice, _)| choice)
                    .map(|choice| choice.to_string()),
                text: answer.map(|(_, words)| bots::words(words, bots::MAX_ANSWER_BYTES)),
            },
        ));
        true
    }
}

/// The item of an [`AwaySaid`] that is no message ([`AwaySaid::left_running`]).
pub(crate) const LEFT_RUNNING: u64 = 0;

/// One message to a bot of another device, not ended yet.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct AwaySaid {
    /// The message's id on the wire, the same each time it is sent.
    pub id: String,
    /// The item of this thread it is.
    pub item: u64,
    /// The item the bot had read through before it: what it is handed is the
    /// thread's words after that.
    #[serde(default)]
    pub since: u64,
    /// Its device has it on its disk: it is not sent again.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub taken: bool,
    /// The turn answering it called a bot, so its reply concludes nothing
    /// (`desk_talk_kept_open`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub called: bool,
    /// Its work went with a stop of its device, heard then: the person is
    /// asked about it, and once they said to go on it is on its way again,
    /// under an id of its own, until its device has it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lost: Option<DeskLostWork>,
}

impl AwaySaid {
    /// Its work went, and no one said yet whether to go on.
    pub(crate) fn gone(&self) -> bool {
        self.taken && self.lost.is_some()
    }

    /// Whether it is work the turn that answered a message had left running,
    /// which no message of the thread names, and which went.
    pub(crate) fn left_running(&self) -> bool {
        self.gone() && self.item == LEFT_RUNNING
    }
}

/// A card or a question of an [`AwaySeat`] that stands in this thread: one
/// the seat told last, until it tells that it is over.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct AwayCard {
    /// Its id there.
    pub id: String,
    /// The item it is here.
    pub item: u64,
    /// When it came here.
    #[serde(default)]
    pub since_ms: u64,
    /// The answer pressed here and not taken there yet, by its message id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answer: Option<(String, hide_peer_protocol::bots::Answer)>,
}

/// Whose thread a hidden seat works for, on the seat's own line in the
/// working core.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct AskedSeat {
    /// The connection of the calling core.
    pub key: String,
    /// The seat's name, which the calling core made.
    pub seat: String,
    /// The thread there.
    pub thread: u64,
    /// The messages it was handed, oldest first, at most [`ASKED_KEPT`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub said: Vec<AskedSaid>,
    /// The stop applied last, by its message id: the same one read again
    /// stops nothing that came after it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stopped: Option<String>,
    /// Work its agent left running after the last message's turn goes on. A
    /// start of this machine that finds it set tells that it went, as it
    /// does of a turn the agent had begun by itself (`ThreadLine::turn`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub behind: bool,
}

/// What a bot of another device told that a thread's words hold the end of
/// already: a reply, a card answered, lost work the person decided on.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct HeardReply {
    /// The message it answers, by its id on the wire, or the card's or the
    /// lost work's own.
    pub said: String,
    /// The item it is; none for a turn that wrote nothing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item: Option<u64>,
}

/// One message a hidden seat was handed.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct AskedSaid {
    /// Its id on the wire.
    pub id: String,
    /// The message of the seat's own line it became.
    pub item: u64,
    /// How it ended; none while its turn is to come or under way.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end: Option<AskedEnd>,
}

/// How a message to a hidden seat ended, sent under `id` until the calling
/// core has it.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "how", rename_all = "snake_case")]
pub(crate) enum AskedEnd {
    /// Its turn ended with the seat's item `item`, its reply; none for a turn
    /// that wrote nothing.
    Reply {
        id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        item: Option<u64>,
        /// The agent's own reason for a turn that failed.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reason: Option<String>,
        /// The turn did not finish: a stop, a failure or its process's end.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        cut: bool,
    },
    /// Its work went with a stop of this machine.
    Lost { id: String },
    /// It never started, and why (`seats_full`), told under the message's
    /// own id.
    Refused { reason: String },
    /// The calling core has its end.
    Told,
}

impl AskedSeat {
    /// Message `id`, when the seat was handed it before.
    pub(crate) fn taken(&self, id: &str) -> Option<&AskedSaid> {
        self.said.iter().find(|said| said.id == id)
    }

    /// The message whose turn is under way: the one with no end that waits
    /// no more in `body`'s line. A turn that goes on after a refusal is
    /// still its turn.
    pub(crate) fn under_way(&self, body: &super::ThreadBody) -> Option<&AskedSaid> {
        self.said.iter().find(|said| {
            said.end.is_none() && !body.queued.iter().any(|message| message.id == said.item)
        })
    }

    /// Item `item`, a reply the seat's agent wrote by itself after its turn,
    /// waits to be told as the last message's. `false` with no message to
    /// tell it by, or none of the [`ASKED_KEPT`] told yet.
    pub(crate) fn wrote(&mut self, item: u64, cut: bool) -> bool {
        self.after_end(item, |said| AskedEnd::Reply {
            id: format!("{said}/own/{item}"),
            item: Some(item),
            reason: None,
            cut,
        })
    }

    /// Keeps `end`, told of the last message that ended already, as what
    /// became of the seat's work since; `item` is the seat's item it is, if
    /// any.
    fn after_end(&mut self, item: u64, end: impl FnOnce(&str) -> AskedEnd) -> bool {
        let Some(said) = self
            .said
            .iter()
            .rfind(|said| said.end.is_some())
            .map(|said| said.id.clone())
        else {
            return false;
        };
        let end = end(&said);
        if !self.keep(said, item) {
            return false;
        }
        if let Some(own) = self.said.last_mut() {
            own.end = Some(end);
        }
        true
    }

    /// Ends the message `item` a stop of this machine cut, as the seat's
    /// words `body` say: with the reply that stands in them already, its end
    /// lost between the two writes, and as lost with none. `asks` is a
    /// question of the seat that still waits, whose answer goes on with the
    /// work. Nothing for one that still waits its turn.
    fn settle(&mut self, body: &super::ThreadBody, item: u64, asks: bool) {
        if body.queued.iter().any(|message| message.id == item) {
            return;
        }
        let items = body.placed_after(item).unwrap_or_default();
        let next = items
            .iter()
            .position(|one| self.said.iter().any(|said| said.item == one.id()))
            .unwrap_or(items.len());
        let done = items[..next].iter().find_map(|one| match one {
            DeskItem::Reply {
                id,
                state: DeskReplyState::Done,
                ..
            } => Some(*id),
            _ => None,
        });
        for said in self.said.iter_mut().filter(|said| said.item == item) {
            if said.end.is_none() {
                let id = hide_peer_protocol::bots::end_id(&said.id);
                said.end = Some(if done.is_some() || asks {
                    AskedEnd::Reply {
                        id,
                        item: done,
                        reason: None,
                        cut: done.is_none(),
                    }
                } else {
                    AskedEnd::Lost { id }
                });
            }
        }
    }

    /// Keeps message `id`, which became the seat's message `item`; past
    /// [`ASKED_KEPT`] the oldest the calling core has the end of goes.
    /// `false` when none of them has ended, so it is not kept.
    pub(crate) fn keep(&mut self, id: String, item: u64) -> bool {
        if self.said.len() >= ASKED_KEPT {
            let Some(at) = self
                .said
                .iter()
                .position(|said| said.end == Some(AskedEnd::Told))
            else {
                return false;
            };
            self.said.remove(at);
        }
        self.said.push(AskedSaid {
            id,
            item,
            end: None,
        });
        true
    }
}

impl super::ThreadLine {
    /// Puts back on the line what the words `body` say became of a question
    /// of a bot of another device, where a stop came between the two: its
    /// device is told that it waits no more, and the message that answered
    /// it goes there. Whether there was one.
    pub(crate) fn settle_away(&mut self, body: &super::ThreadBody) -> bool {
        let waits: Vec<u64> = self.waiting_asks().map(|ask| ask.item).collect();
        let mut moved = false;
        for seat in self.away.iter_mut().filter_map(|bot| bot.seat.as_mut()) {
            let left: Vec<_> = seat
                .cards
                .iter()
                .filter(|card| card.answer.is_none() && !waits.contains(&card.item))
                .filter_map(|card| {
                    body.conversation.items.iter().find_map(|one| match one {
                        DeskItem::Ask { id, answer, .. } if *id == card.item => {
                            Some((*id, answer.as_ref()))
                        }
                        _ => None,
                    })
                })
                .collect();
            for (item, answer) in left {
                seat.question_left(
                    item,
                    answer.map(|answer| (answer.choice, answer.text.as_str())),
                );
                if let Some(answer) = answer.filter(|answer| answer.message > seat.read) {
                    seat.hand(AwaySaid {
                        id: String::new(),
                        item: answer.message,
                        since: seat.read,
                        taken: false,
                        called: false,
                        lost: None,
                    });
                }
                moved = true;
            }
        }
        moved
    }

    /// Ends the messages of a hidden seat a stop cut the turn of: message
    /// `item`, or each with no end at a start, before any turn runs.
    /// Whether it had one.
    pub(crate) fn settle_asked(&mut self, body: &super::ThreadBody, item: Option<u64>) -> bool {
        let asks = self.ask.is_some();
        let Some(asked) = self.asked.as_mut() else {
            return false;
        };
        let before = asked.clone();
        // What went on after the last turn had ended went too, a turn its
        // agent had begun by itself with it; a question of the seat that
        // still waits goes on with it by its answer.
        let ran = item.is_none() && self.turn.take().is_some();
        let own = ran && asked.said.iter().all(|said| said.end.is_some());
        if item.is_none() && std::mem::take(&mut asked.behind) | own && !asks {
            let at = crate::links::now_ms();
            asked.after_end(0, |said| AskedEnd::Lost {
                id: format!("{said}/behind/{at}"),
            });
        }
        let cut: Vec<u64> = asked
            .said
            .iter()
            .filter(|said| said.end.is_none() && item.is_none_or(|item| item == said.item))
            .map(|said| said.item)
            .collect();
        for item in cut {
            asked.settle(body, item, asks);
        }
        ran || *asked != before
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bot_of_another_device_is_named_by_its_device_and_id_and_no_own_bot_reads_as_one() {
        assert_eq!(away_id("mini", "b3"), "core:mini:bot:b3");
        assert_eq!(away_parts("core:mini:bot:b3"), Some(("mini", "b3")));
        for own in [
            "hide",
            "b3",
            "core:mini:agent:b3",
            "core::bot:b3",
            "core:mini:bot:",
            "core:mini:bot:b3:pane:w1",
            "remote:mini:bot:b3",
        ] {
            assert_eq!(away_parts(own), None, "{own}");
        }
    }

    #[test]
    fn a_seat_knows_the_messages_it_took_and_lets_only_told_ones_go() {
        let mut seat = AskedSeat {
            key: "a1".into(),
            seat: "s1".into(),
            thread: 151,
            said: Vec::new(),
            stopped: None,
            behind: false,
        };
        for n in 0..ASKED_KEPT {
            assert!(seat.keep(format!("m{n}"), n as u64));
        }
        assert!(!seat.keep("late".into(), 99), "none of them has ended");
        seat.said[1].end = Some(AskedEnd::Told);
        assert!(seat.keep("late".into(), 99));
        assert_eq!(seat.said.len(), ASKED_KEPT);
        assert!(seat.taken("m0").is_some() && seat.taken("m1").is_none());
        assert_eq!(seat.taken("late").map(|said| said.item), Some(99));
    }

    /// What a start finds of a hidden seat's turns: one its agent never took
    /// waits on, one whose reply reached the seat's words alone ended with
    /// it, one a stop cut is lost, and so is what a turn had left running;
    /// none is where a question of the seat still waits, whose answer the
    /// work goes on with.
    #[test]
    fn a_start_finds_what_went_with_the_stop_and_what_had_ended() {
        use super::super::{ThreadBody, ThreadLine};
        use crate::model::DeskItem;
        let user = |id: u64| DeskItem::User {
            id,
            text: "일".into(),
            at_ms: 1,
            mentions: Vec::new(),
            attachments: Vec::new(),
            author: crate::model::DeskThreadOpener::default(),
            intent: None,
            spoken: false,
            call: None,
        };
        let reply = |id: u64, state: &str| -> DeskItem {
            serde_json::from_value(serde_json::json!({"kind": "reply", "id": id,
                "agent": "claude", "text": "답", "at_ms": 1, "state": state}))
            .unwrap()
        };
        let ended = |items: Vec<DeskItem>, behind: bool, asks: bool| {
            let mut line = ThreadLine::new(1, None, "", &[]);
            let mut body = ThreadBody::lost(&mut line);
            body.conversation.items = items;
            line.asked = Some(AskedSeat {
                key: "a1".into(),
                seat: "s".into(),
                thread: 1,
                said: vec![AskedSaid {
                    id: "s/1".into(),
                    item: 1,
                    end: behind.then_some(AskedEnd::Told),
                }],
                stopped: None,
                behind,
            });
            if asks {
                line.ask = super::super::ThreadAsk::of(&DeskItem::Ask {
                    id: 9,
                    question: "?".into(),
                    choices: Vec::new(),
                    session: None,
                    at_ms: 1,
                    answer: None,
                    replaced: false,
                    screen: None,
                    bot: None,
                    lost: None,
                    no_result: false,
                });
            }
            let moved = line.settle_asked(&body, None);
            let asked = line.asked.unwrap();
            assert!(!asked.behind);
            (moved, asked.said.last().unwrap().end.clone())
        };
        let end = |item: Option<u64>| {
            Some(AskedEnd::Reply {
                id: "s/1/end".into(),
                item,
                reason: None,
                cut: item.is_none(),
            })
        };
        let lost = Some(AskedEnd::Lost {
            id: "s/1/end".into(),
        });
        assert_eq!(
            ended(vec![user(1), reply(2, "done")], false, false),
            (true, end(Some(2)))
        );
        assert_eq!(ended(vec![user(1)], false, false), (true, lost.clone()));
        // A turn a refusal cut goes on in the next, which went too.
        assert_eq!(
            ended(vec![user(1), reply(2, "stopped")], false, false),
            (true, lost)
        );
        assert_eq!(ended(vec![user(1)], false, true), (true, end(None)));
        assert!(matches!(
            ended(vec![user(1), reply(2, "done")], true, false),
            (true, Some(AskedEnd::Lost { id })) if id.starts_with("s/1/behind/")
        ));
        assert_eq!(
            ended(vec![user(1), reply(2, "done")], true, true),
            (true, Some(AskedEnd::Told))
        );
    }
}
