//! A thread whose bot the operator called with `@` from a room's
//! conversation ([`InRoom`]): which of its messages were said there, and
//! which of its replies stand there as that bot's answers.

use serde::{Deserialize, Serialize};

use crate::desk::Conversation;
use crate::model::DeskItem;

/// The messages said in the room the line names, past which the oldest goes:
/// only the turn under way and those behind it are still to answer.
const MAX_ROOM_ASKS: usize = crate::model::DESK_QUEUED_MAX + 1;

/// The answers the line names, past which the oldest goes: its copy stays in
/// the room, and only a press on it no longer finds the reply it is of.
pub(crate) const MAX_ROOM_ANSWERS: usize = 16;

/// What a thread's line keeps while its bot answers in the room's
/// conversation. An older Hide reads past it and returns the thread's result
/// as any thread's.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct InRoom {
    /// The operator's messages the bot answers there, by their items in the
    /// thread, oldest first: the post, what they answered in the room, and
    /// one of those sent again.
    pub asks: Vec<u64>,
    /// Its replies that stand there, the newest last.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub answers: Vec<RoomAnswer>,
    /// The last reply judged with the thread at rest, whether it went there or
    /// not. What comes after it is owed only while the line still reports
    /// (`ThreadLine::reporting`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub settled: Option<u64>,
}

/// Reply `reply` of a thread as item `item` of its room's conversation.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct RoomAnswer {
    pub reply: u64,
    pub item: u64,
    /// A window showed it in the room, which read it in the thread once: a
    /// thread marked unread after that stays so beside the open room.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub shown: bool,
}

impl InRoom {
    pub(crate) fn asked(&mut self, item: u64) {
        if !self.asks.contains(&item) {
            let over = (self.asks.len() + 1).saturating_sub(MAX_ROOM_ASKS);
            self.asks.drain(..over);
            self.asks.push(item);
        }
    }

    pub(crate) fn answered(&mut self, reply: u64, item: u64) {
        let over = (self.answers.len() + 1).saturating_sub(MAX_ROOM_ANSWERS);
        self.answers.drain(..over);
        self.answers.push(RoomAnswer {
            reply,
            item,
            shown: false,
        });
    }

    /// Whether reply `reply` stands in the room.
    pub(crate) fn holds(&self, reply: u64) -> bool {
        self.answers.iter().any(|answer| answer.reply == reply)
    }

    /// The answers in the room through item `through` are shown there; the
    /// newest reply among those that were not before.
    pub(crate) fn show(&mut self, through: Option<u64>) -> Option<u64> {
        let mut newest = None;
        for answer in &mut self.answers {
            if !answer.shown && through.is_none_or(|through| answer.item <= through) {
                answer.shown = true;
                newest = newest.max(Some(answer.reply));
            }
        }
        newest
    }

    /// Nobody saw what was read past reply `seen`.
    pub(crate) fn unshown_past(&mut self, seen: u64) {
        for answer in &mut self.answers {
            answer.shown &= answer.reply <= seen;
        }
    }
}

impl Conversation {
    /// The messages reply `reply` answers: those its turn began with and was
    /// given, a card it waited on between its words left out. None for a
    /// reply that answers no message of the operator's (`wake`).
    pub(crate) fn answered_by(&self, reply: u64) -> Option<Vec<u64>> {
        let mut before = self
            .items
            .iter()
            .rev()
            .skip_while(|item| item.id() != reply);
        if !matches!(before.next(), Some(DeskItem::Reply { wake: false, .. })) {
            return None;
        }
        let mut messages = Vec::new();
        for item in before {
            match item {
                DeskItem::User { id, .. } => messages.push(*id),
                DeskItem::Reply { .. } if !messages.is_empty() => break,
                _ => {}
            }
        }
        Some(messages)
    }
}
