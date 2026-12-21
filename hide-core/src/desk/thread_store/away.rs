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

use crate::model::{DeskBotLook, DeskDeviceBot};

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
}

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
}

/// A card or a question of an [`AwaySeat`] that stands in this thread.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct AwayCard {
    /// Its id there.
    pub id: String,
    /// The item it is here.
    pub item: u64,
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
}

/// The reply of a bot of another device a thread's words hold already.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct HeardReply {
    /// The message it answers, by its id on the wire.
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
    /// It never started, and why (`seats_full`).
    Refused { id: String, reason: String },
    /// The calling core has its end.
    Told,
}

impl AskedSeat {
    /// Message `id`, when the seat was handed it before.
    pub(crate) fn taken(&self, id: &str) -> Option<&AskedSaid> {
        self.said.iter().find(|said| said.id == id)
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
}
