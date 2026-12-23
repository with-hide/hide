//! The rooms an earlier hided left (docs/adr/0073, The takeover): which of
//! them a start takes over, asked before any mark of a turn under way is
//! settled (`thread_store::restore`), and what a room's note says of the
//! agent in it.
//!
//! A room is taken over when it lives, this Hide could connect to it, and the
//! bot of the thread its note names is at work, by the rule that keeps a
//! daemon up (`Runtime::desk_at_work`): a turn is under way, or its agent runs
//! on work a finished turn left, as the note says. The thread's mark says the
//! first, never the room: a turn whose end nobody read yet is under way. A
//! room whose bot rests is closed. Every room not taken over is ended once
//! Hide Bot's worker runs.

use std::collections::BTreeMap;
use std::path::Path;

use hide_desk::AdapterId;
use hide_desk::context::Windows;
use hide_desk::host::Joined;
use hide_holder_protocol::room::RoomRecord;
use hide_kit::panes::rooms::Rooms;
use serde::{Deserialize, Serialize};
use serde_json::json;

use super::DeskCredential;
use super::thread_store::ThreadLine;
use crate::model::DeskRunningWork;

/// What a hided notes of the agent it starts in a room, for the one that
/// finds the room: whose it is, the identity it acts under, and what its
/// session said as it opened.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct RoomNote {
    /// The thread whose session runs in it; none for one its bot's box
    /// opened, until a post's thread takes it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thread: Option<u64>,
    /// The identity its `hide` acts under (`hide:desk:<grant>`), and the
    /// nonce that names its reference file, which its environment holds.
    pub grant: u64,
    pub nonce: String,
    pub adapter: AdapterId,
    pub profile: hide_agent_adapter::ProfileId,
    /// The account it runs in, where its session's record is written.
    pub account: hide_agent_adapter::AccountKey,
    /// The made bot whose folder it opened in; none for the default bot.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub made: Option<String>,
    /// Its session, once it opened.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
    /// Its agent takes a message into the turn it runs.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub steers: bool,
    /// Its agent loads a session again, so its thread needs this process no
    /// longer than its work.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub loads: bool,
    /// The context window of each model its session listed, for an agent that
    /// tells its context in a prompt's answer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub windows: Option<Windows>,
    /// The work it runs in the background, each piece named by its start.
    #[serde(default, skip_serializing_if = "DeskRunningWork::is_empty")]
    pub running: DeskRunningWork,
    /// The line of the room the last turn that ended did with, written before
    /// the thread's mark of it goes: a hided that finds the bot at rest over
    /// work it runs reads what came after it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub over: Option<u64>,
}

impl RoomNote {
    /// Whether its bot is at work, by the rule that keeps a daemon up
    /// (`Runtime::desk_at_work`): a `turn` is under way, or its agent runs on
    /// work a finished one left.
    pub(crate) fn works(&self, turn: bool) -> bool {
        turn || self.running.named()
    }

    pub(crate) fn written(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }

    /// The note of a room of a seat; none for any other, which a read of an
    /// agent's commands leaves, and for one this build cannot read.
    pub(crate) fn read(note: &str) -> Option<Self> {
        serde_json::from_str(note).ok()
    }
}

/// A room this Hide holds, whose thread's bot works on.
pub(crate) struct TakenRoom {
    /// No turn of its thread is under way: its agent runs on work a finished
    /// turn left.
    pub rests: bool,
    pub note: RoomNote,
    pub joined: Joined,
    /// The identity its agent acts under, given again
    /// (`Runtime::desk_identities_again`).
    pub credential: Option<DeskCredential>,
}

/// The rooms an earlier hided left, as a start finds them.
#[derive(Default)]
pub(crate) struct LeftRooms {
    rooms: Option<Rooms>,
    /// The newest living room of each thread, until its thread is looked at.
    living: BTreeMap<u64, (RoomRecord, RoomNote)>,
    taken: BTreeMap<u64, TakenRoom>,
    /// The highest grant any of them acts under, which no new one takes.
    grant: u64,
}

impl LeftRooms {
    /// Finds the rooms of `state_dir`. With Hide Bot off (`on` false) none is
    /// taken over.
    pub(crate) fn find(state_dir: &Path, on: bool) -> Self {
        // Nothing starts here, so the holder's version folders are not read.
        let found = Rooms::open(state_dir, state_dir, crate::diagnostics::emit)
            .and_then(|rooms| rooms.find().map(|found| (rooms, found)));
        let (rooms, found) = match found {
            Ok(found) => found,
            Err(error) => {
                crate::diagnostic!(json!({
                    "component": "desk",
                    "kind": "desk.rooms_unfound",
                    "error": error,
                }));
                return Self::default();
            }
        };
        let mut left = Self {
            rooms: Some(rooms),
            ..Self::default()
        };
        // The oldest first, so the newest of a thread's stays.
        for found in found {
            let Some(note) = RoomNote::read(&found.record.note) else {
                continue;
            };
            left.grant = left.grant.max(note.grant);
            if let Some(thread) = note.thread.filter(|_| on && found.lives) {
                left.living.insert(thread, (found.record, note));
            }
        }
        left
    }

    /// Takes over the room of thread `line` if its bot is at work.
    pub(crate) fn take_over(&mut self, line: &ThreadLine) {
        let (Some(rooms), Some((record, note))) = (&self.rooms, self.living.remove(&line.number))
        else {
            return;
        };
        let rests = line.turn.is_none();
        let cut = line.turn.is_some_and(|turn| turn.cut.is_some());
        if cut || !note.works(!rests) || rests && note.session.is_none() {
            return;
        }
        let room = record.room.clone();
        let joined = Joined::join(rooms, record);
        let told = joined.as_ref().map(|joined| &joined.welcome);
        crate::diagnostic!(json!({
            "component": "desk",
            "kind": "desk.room_taken_over",
            "thread": line.number,
            "room": room,
            "grant": note.grant,
            "rests": rests,
            "turn": told.as_ref().ok().map(|welcome| welcome.turn),
            "from": told.as_ref().ok().map(|welcome| welcome.from),
            "next": told.as_ref().ok().map(|welcome| welcome.next),
            "refused": told.as_ref().err(),
        }));
        if let Ok(joined) = joined {
            let taken = TakenRoom {
                rests,
                note,
                joined,
                credential: None,
            };
            self.taken.insert(line.number, taken);
        }
    }

    /// Whether the room of thread `number` was taken over.
    pub(crate) fn holds(&self, number: u64) -> bool {
        self.taken.contains_key(&number)
    }

    /// The rooms taken over whose thread is still as it was found, its turn
    /// under way or at rest; any other is let go, and is ended with the rest.
    pub(crate) fn at_work<'a>(
        self,
        line: impl Fn(u64) -> Option<&'a ThreadLine>,
    ) -> (Vec<TakenRoom>, u64) {
        let taken = self
            .taken
            .into_iter()
            .filter(|(number, taken)| {
                line(*number).is_some_and(|line| match line.turn {
                    Some(turn) => turn.cut.is_none() && !taken.rests,
                    None => taken.rests,
                })
            })
            .map(|(_, taken)| taken)
            .collect();
        (taken, self.grant)
    }
}
