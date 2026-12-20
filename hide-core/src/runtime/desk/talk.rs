//! Bots talking in a thread (PRD bot-to-bot-talk): who takes part, how a
//! talk counts, and what every screen reads of both. The store's half, a
//! talk's count and its file, is `desk::thread_store::talk`; this half
//! decides from the runtime's facts, each decision in one function.

use std::collections::BTreeMap;

use super::threads::{Facts, desk_thread_state};
use crate::desk::thread_store::ThreadLine;
use crate::desk::thread_store::talk::ThreadTalk;
use crate::model::{
    DeskParticipantRole, DeskThreadParticipant, DeskThreadState, DeskThreadTalk,
};
use crate::runtime::Runtime;

/// The states of a thread's bots while two take part, kept apart from the
/// thread's own state, which is the two together (PRD 5, 둘이 동시에 일함).
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct BotStates {
    /// Its lead's, from its own seat alone.
    pub(super) lead: Option<DeskThreadState>,
    /// Its guest's, from the guest's seat.
    pub(super) guest: Option<DeskThreadState>,
    /// The calling room bot's, from its conversation.
    pub(super) caller: Option<DeskThreadState>,
}

impl Runtime {
    /// Joins each guest's seat into the thread it takes part in, so the
    /// thread works, thinks or asks while either bot does, and keeps each
    /// bot's own state for its participant line (PRD 5). The one place a
    /// guest's seat counts for its host.
    pub(super) fn desk_join_participants(&self, facts: &mut BTreeMap<u64, Facts>) {
        let mut joins = Vec::new();
        for line in self.desk.threads.lines() {
            let caller = line.caller().is_some();
            let guest = line
                .guest
                .as_ref()
                .and_then(|guest| self.desk.threads.line(guest.line));
            if line.lead.is_none() && guest.is_none() {
                continue;
            }
            let own = facts.get(&line.number).copied().unwrap_or_default();
            let mut states = BotStates {
                lead: Some(desk_thread_state(line, &own)),
                ..BotStates::default()
            };
            let mut joined = own;
            if let Some(seat) = guest {
                let theirs = facts.get(&seat.number).copied().unwrap_or_default();
                states.guest = Some(desk_thread_state(seat, &theirs));
                joined.join(&theirs);
            }
            if caller
                && let Some(room) = line
                    .origin
                    .and_then(|origin| self.desk.threads.line(origin.conversation))
            {
                let theirs = facts.get(&room.number).copied().unwrap_or_default();
                states.caller = Some(desk_thread_state(room, &theirs));
            }
            joined.bots = states;
            joins.push((line.number, joined));
        }
        facts.extend(joins);
    }

    /// The bots taking part in thread `line` as its row names them: its
    /// lead first, then its guest or the room bot that called it; none
    /// while its room's bot alone takes part (PRD 3).
    pub(super) fn desk_thread_participants(
        &self,
        line: &ThreadLine,
        facts: &Facts,
        state: DeskThreadState,
    ) -> Vec<DeskThreadParticipant> {
        let guest = line.guest.as_ref();
        let caller = line.caller();
        if line.lead.is_none() && guest.is_none() {
            return Vec::new();
        }
        let owner = |bot: Option<&str>| self.desk.bots.owner(bot).to_owned();
        let mut participants = vec![DeskThreadParticipant {
            bot: owner(line.seat_bot()),
            role: DeskParticipantRole::Lead,
            state: facts.bots.lead.unwrap_or(state),
        }];
        if let Some(guest) = guest {
            participants.push(DeskThreadParticipant {
                bot: owner(Some(&guest.bot)),
                role: DeskParticipantRole::Guest,
                state: facts.bots.guest.unwrap_or(DeskThreadState::Done),
            });
        } else if let Some(caller) = caller {
            participants.push(DeskThreadParticipant {
                bot: owner(Some(caller)),
                role: DeskParticipantRole::Caller,
                state: facts.bots.caller.unwrap_or(DeskThreadState::Done),
            });
        }
        participants
    }

    /// The count a talk that starts in bot `room`'s room may use: that
    /// bot's setting (PRD 3, 봇 설정), the default for a bot the book no
    /// longer holds.
    pub(super) fn desk_talk_total(&self, room: Option<&str>) -> u32 {
        let id = self.desk.bots.owner(room);
        u32::from(
            self.desk
                .bots
                .list
                .get(id)
                .map_or(crate::desk::thread_store::talk::TALK_LIMIT_DEFAULT, |bot| {
                    bot.talk_limit()
                }),
        )
    }
}

/// A talk as every screen draws it (PRD 3, 4): its count, what ends it,
/// whether it ran out, whether `3번 더` stands on its question, and its
/// conclusion. None while bots never called each other in it.
pub(super) fn row_talk(line: &ThreadLine) -> Option<DeskThreadTalk> {
    let talk: &ThreadTalk = line.talk.as_ref()?;
    if talk.used == 0 && talk.held.is_none() && talk.ended.is_none() {
        return None;
    }
    Some(DeskThreadTalk {
        used: talk.used,
        total: talk.total,
        expect: talk.expect.clone(),
        out: talk.out() && talk.ended.is_none(),
        more: more_stands(line),
        ended: talk.ended,
    })
}

/// Whether `3번 더` stands on thread `line`'s question: its talk ran out
/// with a call held and its last turn's question still waits (PRD 4). The
/// one answer the row, the ask line and the press read.
pub(super) fn more_stands(line: &ThreadLine) -> bool {
    line.talk
        .as_ref()
        .is_some_and(|talk| talk.out() && talk.held.is_some() && talk.last_turn)
        && line.ask.is_some()
}

impl Facts {
    /// Takes in what a guest's seat does for the thread it takes part in.
    fn join(&mut self, guest: &Facts) {
        self.seated |= guest.seated;
        self.turn |= guest.turn;
        self.loading |= guest.loading && !self.turn;
        self.approval |= guest.approval;
        self.owed |= guest.owed;
        self.spawned_open |= guest.spawned_open;
        self.spawned_working |= guest.spawned_working;
        self.sessions_owed |= guest.sessions_owed;
        self.owes |= guest.owes;
        self.asks |= guest.asks;
        self.running = self.running.saturating_add(guest.running);
        self.wait = match (self.wait, guest.wait) {
            (Some(own), Some(theirs)) => Some(own.min(theirs)),
            (own, theirs) => own.or(theirs),
        };
    }
}

impl Runtime {
    /// `3번 더` on thread `thread`'s question (PRD bot-to-bot-talk 4):
    /// refused `desk_talk_not_out` unless its talk ran out with a call held
    /// and its last question waits.
    pub(super) fn desk_talk_more(&mut self, thread: u64) -> Result<u64, &'static str> {
        let line = self.desk.threads.line(thread).ok_or("thread_not_found")?;
        if !more_stands(line) {
            return Err("desk_talk_not_out");
        }
        Err("desk_talk_not_out")
    }
}
