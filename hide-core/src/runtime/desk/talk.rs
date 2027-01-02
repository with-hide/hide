//! Bots talking in a thread (PRD bot-to-bot-talk): who takes part, how a
//! talk counts, and what every screen reads of both. The store's half, a
//! talk's count and its file, is `desk::thread_store::talk`; this half
//! decides from the runtime's facts, each decision in one function. What
//! becomes of the lead's calls once they are out is `round.rs`.

use std::collections::BTreeMap;

use serde_json::{Value, json};

use super::cut::{CUT_HERE, LOOK_FIRST};
use super::round::STOPPED;
use super::threads::{Facts, desk_thread_state};
use crate::desk::thread_store::talk::{
    CallEnd, Called, GUESTS_MAX, HeldCall, TALK_EXPECT_CHARS, THREAD_BOTS_MAX, TalkRefused,
    TalkStart, ThreadGuest, ThreadTalk,
};
use crate::desk::thread_store::{ReplyCopy, ThreadLine, ThreadStopped};
use crate::model::{
    DeskAttachment, DeskCall, DeskItem, DeskMention, DeskNotice, DeskParticipantRole,
    DeskQueuedMessage, DeskThreadOpener, DeskThreadParticipant, DeskThreadState, DeskThreadTalk,
};
use crate::runtime::Runtime;

/// The states of a thread's bots while several take part, kept apart from
/// the thread's own state, which is all of them together (PRD 5, 둘이 동시에
/// 일함).
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct BotStates {
    /// Its lead's, from its own seat alone.
    pub(super) lead: Option<DeskThreadState>,
    /// Its guests', from their seats, in the order the line names them.
    guests: [Option<DeskThreadState>; GUESTS_MAX],
    /// The calling room bot's, from its conversation.
    pub(super) caller: Option<DeskThreadState>,
}

impl BotStates {
    /// Guest `bot` of thread `line` is in state `state`.
    pub(super) fn of_guest(&mut self, line: &ThreadLine, bot: &str, state: DeskThreadState) {
        let at = line.guests().position(|guest| guest.bot == bot);
        if let Some(own) = at.and_then(|at| self.guests.get_mut(at)) {
            *own = Some(state);
        }
    }
}

impl Runtime {
    /// Joins each guest's seat into the thread it takes part in, so the
    /// thread works, thinks or asks while any bot does, and keeps each
    /// bot's own state for its participant line (PRD 5). The one place a
    /// guest's seat counts for its host.
    pub(super) fn desk_join_participants(&self, facts: &mut BTreeMap<u64, Facts>) {
        let mut joins = Vec::new();
        for line in self.desk.threads.lines() {
            let caller = line.caller().is_some();
            if line.lead.is_none() && line.guests().next().is_none() {
                continue;
            }
            let own = facts.get(&line.number).copied().unwrap_or_default();
            let mut states = BotStates {
                lead: Some(desk_thread_state(line, &own)),
                ..BotStates::default()
            };
            let mut joined = own;
            for guest in line.guests() {
                let Some(seat) = self.desk.threads.line(guest.line) else {
                    continue;
                };
                let theirs = facts.get(&seat.number).copied().unwrap_or_default();
                states.of_guest(line, &guest.bot, desk_thread_state(seat, &theirs));
                joined.join(&theirs);
                joined.guest_waits |=
                    !guest.owed.is_empty() || seat.line_since_ms.is_some() || seat.can_go();
                joined.guest_calls |= self
                    .desk_thread_ask(seat, &theirs)
                    .is_some_and(|(_, read)| read.is_none());
                joined.guest_work |= super::threads::has_work(seat, &theirs);
                // A sign-in holds up only what waits for it.
                let signed_out = seat.stopped == Some(ThreadStopped::SignIn);
                joined.guest_unfinished |= seat.unfinished() && !(signed_out && seat.queued == 0);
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
            self.desk_away_facts(line, &mut joined);
            joins.push((line.number, joined));
        }
        facts.extend(joins);
    }

    /// The bots taking part in thread `line` as its row names them: its
    /// lead first, then the room bot that called it and its guests; none
    /// while its room's bot alone takes part (PRD 3).
    pub(super) fn desk_thread_participants(
        &self,
        line: &ThreadLine,
        facts: &Facts,
        state: DeskThreadState,
    ) -> Vec<DeskThreadParticipant> {
        if line.lead.is_none() && line.guests().next().is_none() {
            return Vec::new();
        }
        let owner = |bot: Option<&str>| self.desk.bots.owner(bot).to_owned();
        let mut participants = vec![DeskThreadParticipant {
            bot: owner(line.seat_bot()),
            role: DeskParticipantRole::Lead,
            state: facts.bots.lead.unwrap_or(state),
        }];
        participants.extend(line.caller().map(|caller| DeskThreadParticipant {
            bot: owner(Some(caller)),
            role: DeskParticipantRole::Caller,
            state: facts.bots.caller.unwrap_or(DeskThreadState::Done),
        }));
        let guests = line.guests().zip(facts.bots.guests);
        participants.extend(guests.map(|(guest, state)| DeskThreadParticipant {
            bot: owner(Some(&guest.bot)),
            role: DeskParticipantRole::Guest,
            state: state.unwrap_or(DeskThreadState::Done),
        }));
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
        starter: talk.starter.clone(),
        held: talk.held.as_ref().map(|held| held.item),
        // While a call it paid for is out, its answer may yet end the talk.
        out: talk.out() && talk.ended.is_none() && !talk.waits(),
        more: more_stands(line),
        ended: talk.ended,
    })
}

/// Whether `3번 더` stands on thread `line`'s question: its talk used up
/// its count, ended in no conclusion, and a question waits in it, the last
/// turn's or one a bot asked at once without trying another call, so with
/// a call held or none (PRD 4). The one answer the row, the ask line and
/// the press read.
pub(super) fn more_stands(line: &ThreadLine) -> bool {
    line.talk
        .as_ref()
        .is_some_and(|talk| talk.out() && talk.ended.is_none())
        // Hide's own question about lost work adds no calls.
        && line.ask.as_ref().is_some_and(|ask| ask.lost.is_none())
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
        self.left_running |= guest.left_running;
        self.sessions_owed |= guest.sessions_owed;
        self.owes |= guest.owes;
        self.asks |= guest.asks;
        self.mission_running |= guest.mission_running;
        self.mission_halted |= guest.mission_halted;
        self.running = self.running.saturating_add(guest.running);
        self.wait = match (self.wait, guest.wait) {
            (Some(own), Some(theirs)) => Some(own.min(theirs)),
            (own, theirs) => own.or(theirs),
        };
    }
}

/// What lets a turn call a bot (PRD bot-to-bot-talk 4): the message it
/// answers. A turn no message began (a session's end, a result's return,
/// the agent's own) has none, so it calls no one, but for the room's bot
/// answering in a talk it called while that talk has calls left.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) enum Talking {
    /// A person's message, item `item` of the turn's own thread.
    Person { item: u64 },
    /// An automation run's message: its thread's talk starts at the run.
    Run { key: String },
    /// Bot `from`'s call `call` of its thread's talk.
    Call { from: String, call: DeskCall },
    /// What the lead is told of its calls, under item `item` of its thread.
    Told { item: u64 },
}

impl Talking {
    /// What message `message`, placed as item `item`, lets its turn do. A
    /// connection's message is no person's word (PRD 2: an outside program
    /// speaks to one bot), and a bot's message with no call is what Hide
    /// tells a bot of another.
    pub(super) fn of(message: &DeskQueuedMessage, item: u64) -> Option<Self> {
        Self::by(&message.author, message.call.as_ref(), item)
    }

    fn by(author: &DeskThreadOpener, call: Option<&DeskCall>, item: u64) -> Option<Self> {
        match author {
            DeskThreadOpener::Bot { id, .. } => Some(match call.cloned() {
                Some(call) => Self::Call {
                    from: id.clone(),
                    call,
                },
                None => Self::Told { item },
            }),
            DeskThreadOpener::Automation { id, .. } => Some(Self::Run {
                key: format!("automation-{id}-item{item}"),
            }),
            DeskThreadOpener::Operator { .. } => Some(Self::Person { item }),
            DeskThreadOpener::Connection { .. } => None,
        }
    }
}

/// How a turn ended, as its talk reads it.
pub(super) struct Talked {
    /// The bots' calls a room's turn took (`desk_calls_taken`).
    pub(super) taken: Vec<(u64, u64)>,
    /// The threads its reply concludes nothing in (`desk_talk_kept_open`).
    pub(super) called: Vec<u64>,
    pub(super) done: bool,
    /// It answered no message: its agent began it by itself, or the operator
    /// stopped it.
    pub(super) apart: bool,
}

/// Where a message to a bot goes in a thread (PRD 3).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Route {
    /// To its lead, in the thread's own seat.
    Lead,
    /// To a guest, in the guest's seat on its own line.
    Guest(u64),
    /// To the room's bot that called, in its conversation.
    Caller(u64),
    /// A bot that takes no part yet, while the thread has a place for it: it
    /// joins.
    NewGuest,
}

/// What item of a thread a bot is handed, and how that bot stands to it.
#[derive(Clone, Copy)]
pub(super) struct Hand {
    pub(super) route: Route,
    /// The bot is on another device, and had read the thread through this
    /// item: what came after goes with it, and nothing it is told points it
    /// at a thread its own device does not have (PRD bot-other-device).
    pub(super) away: Option<u64>,
    /// Its work went with a stop of its device, and the person said to go on
    /// with it.
    pub(super) again: bool,
}

/// The turn that calls: which it is, so its reply concludes nothing, and
/// what lets it call.
struct Calling {
    /// The thread its bot speaks in: its own seat's, or, for a guest, the
    /// one it takes part in.
    here: u64,
    talking: Option<Talking>,
    /// It is the room's bot, in its conversation.
    room: bool,
    /// Its bot is the thread's guest.
    guest: bool,
    /// The bots' calls a room's turn took (`desk_calls_taken`).
    taken: Vec<(u64, u64)>,
    turn: CallingTurn,
}

/// The turn under way a call is made in.
enum CallingTurn {
    /// In a seat of this machine.
    Seat(usize),
    /// In the hidden seat of a bot of another device: the bot, and the
    /// message its turn answers, by its id on the wire.
    Away { bot: String, said: String },
}

/// One call as `hide thread call` asks it.
pub(super) struct Ask<'a> {
    pub(super) to: &'a str,
    pub(super) body: &'a str,
    pub(super) intent: &'a str,
    pub(super) expect: Option<&'a str>,
}

/// A person's message to the bots they picked with `@` (PRD 3).
pub(super) struct PersonWords<'a> {
    pub(super) text: &'a str,
    pub(super) mentions: Vec<DeskMention>,
    pub(super) files: Vec<DeskAttachment>,
    pub(super) again: Option<u64>,
}

impl Runtime {
    /// The turn of the seat whose process calls (`hide:desk:<grant>`), in
    /// a conversation or a thread alike.
    pub(super) fn desk_talk_turn(
        &self,
        device: &str,
        caller: &str,
    ) -> Result<(usize, &super::Turn), String> {
        let crate::workspace_control::Caller::Desk { grant } =
            crate::workspace_control::Caller::parse(caller)
        else {
            return Err("desk_conversation_only".into());
        };
        self.desk_authority(device, grant)?;
        let seat = self.desk.seats.granted(grant).ok_or("desk_not_running")?;
        let turn = self
            .desk
            .seats
            .get(seat)
            .and_then(|held| held.turn.as_ref())
            .ok_or("desk_not_running")?;
        Ok((seat, turn))
    }

    /// The thread whose body a call needs in memory before it runs: the one
    /// it names, else, from a guest's seat, the thread it takes part in.
    pub(crate) fn desk_talk_target(
        &self,
        device: &str,
        caller: &str,
        thread: Option<u64>,
    ) -> Option<u64> {
        thread.or_else(|| {
            let (_, turn) = self.desk_talk_turn(device, caller).ok()?;
            self.desk.threads.line(turn.thread)?.host_here()
        })
    }

    /// The one place that decides where a message to bot `to` goes in
    /// thread `line` (PRD 3): its lead, a guest, the room's bot that called
    /// it, or a new guest while the thread has a place for one; past
    /// [`THREAD_BOTS_MAX`] bots it is refused `desk_thread_bots_full`.
    fn talk_route(&self, line: &ThreadLine, to: &str) -> Result<Route, &'static str> {
        if self.desk_lead(line) == to {
            return Ok(Route::Lead);
        }
        if let Some(guest) = line.guest_of(to) {
            return Ok(Route::Guest(guest.line));
        }
        match line.origin {
            Some(origin) if line.caller() == Some(to) => Ok(Route::Caller(origin.conversation)),
            _ if line.bots_in() >= THREAD_BOTS_MAX => Err("desk_thread_bots_full"),
            _ => Ok(Route::NewGuest),
        }
    }

    /// `hide thread call` (PRD 3, 4): the calling seat's bot calls bot
    /// `ask.to`. From a conversation with no `thread`, a new thread that bot
    /// leads opens under the turn's reply (`initial`, today's `thread open`
    /// path); else the call goes in that thread, or the thread the seat
    /// speaks in. The one place a call is admitted and counted.
    pub(super) fn desk_talk_call(
        &mut self,
        (device, caller, tag): (&str, &str, u64),
        initial: crate::desk::Initial,
        ask: Ask<'_>,
        thread: Option<u64>,
    ) -> Result<(Value, Option<crate::latest_file::Written>), String> {
        let (seat, turn) = self.desk_talk_turn(device, caller)?;
        if turn.tag != tag {
            return Err("desk_not_running".into());
        }
        let here = turn.thread;
        let talking = turn.talking.clone();
        let taken = self.desk_calls_taken(here, &turn.kept.read.results);
        let line = self.desk.threads.line(here).ok_or("desk_not_running")?;
        if line.asked.is_some() {
            // Its thread is another device's, whose core counts the call
            // (`desk_asked_call`); nothing here may stand in for it.
            return Err("thread_not_found".into());
        }
        let from = self.desk.bots.owner(line.seat_bot()).to_owned();
        let room = line.is_conversation();
        let seat_of = line.host;
        // A call the thread counted already answers as it did, whatever
        // became of its bot since; a new one goes only to a bot it reaches.
        let reached = self.desk_callable(ask.to);
        let to = match &reached {
            Ok(to) => to.clone(),
            Err(_) if crate::desk::thread_store::away::is_away(ask.to) => ask.to.to_owned(),
            Err(code) => return Err((*code).into()),
        };
        if to == from {
            return Err("desk_call_self".into());
        }
        let target = match (room, thread) {
            (true, None) => {
                return self.desk_talk_open(
                    (seat, here),
                    (&from, &to),
                    &ask,
                    talking,
                    initial,
                    reached.map(drop),
                );
            }
            (true, Some(target)) => {
                self.own_work(here, target)?;
                target
            }
            (false, named) => {
                let target = seat_of.unwrap_or(here);
                if named.is_some_and(|named| named != target) {
                    return Err("thread_not_found".into());
                }
                target
            }
        };
        self.desk_talk_call_in(
            target,
            (&from, &to),
            ask,
            Calling {
                here,
                talking,
                room,
                guest: seat_of.is_some(),
                taken,
                turn: CallingTurn::Seat(seat),
            },
            reached.map(drop),
        )
    }

    /// Bot `from`'s call to bot `to` in thread `target`, whichever device's
    /// turn made it: the one place a call in a thread is admitted, counted,
    /// placed and handed. `reached` is why a new call cannot go to `to` now.
    fn desk_talk_call_in(
        &mut self,
        target: u64,
        (from, to): (&str, &str),
        ask: Ask<'_>,
        calling: Calling,
        reached: Result<(), &'static str>,
    ) -> Result<(Value, Option<crate::latest_file::Written>), String> {
        let Calling {
            here,
            talking,
            room,
            guest,
            taken,
            turn,
        } = calling;
        let target_line = self.desk.threads.line(target).ok_or("thread_not_found")?;
        let lead = self.desk_lead(target_line).to_owned();
        // Every call has the thread's lead at one end: another bot answers
        // it, and says to it which bot is needed.
        if from != lead && to != lead {
            return Err("desk_call_not_lead".into());
        }
        let route = self.talk_route(target_line, to)?;
        if target_line
            .talk
            .as_ref()
            .is_none_or(|talk| talk.counted(from, ask.intent).is_none())
        {
            reached?;
        }
        let total = self.desk_talk_total(target_line.bot.as_deref());
        // The turn `3번 더` woke with no call held goes on in the talk the
        // press raised.
        let pressed = matches!(&talking, Some(Talking::Person { item })
            if here == target && target_line.talk.as_ref().is_some_and(|talk| talk.more_at == Some(*item)));
        // A person's message or an automation run starts the talk it calls
        // in; a call answers in the talk it came from; and the room's bot
        // that called answers while its talk has calls left (the widened
        // `work_message`, PRD 4).
        let start = match (&talking, guest) {
            (Some(Talking::Person { item }), false) if !pressed => Some(TalkStart::Message {
                thread: here,
                item: *item,
            }),
            (Some(Talking::Run { key }), _) => Some(TalkStart::Run { key: key.clone() }),
            _ => None,
        };
        let goes_on = self.desk_talk_goes(target);
        let line = self
            .desk
            .threads
            .line_mut(target)
            .ok_or("thread_not_found")?;
        match start {
            Some(start) => {
                if line.talk.as_ref().is_none_or(|talk| talk.start != start) {
                    let old = line.talk.take();
                    line.talk = Some(ThreadTalk::anew(old, goes_on, target, start, total));
                }
            }
            None => {
                let belongs = line.talk.as_ref().is_some_and(|talk| match &talking {
                    Some(Talking::Call { from: by, call }) => talk
                        .calls
                        .iter()
                        .any(|one| one.n == call.n && one.from == *by && one.to == from),
                    Some(Talking::Told { item }) => talk.told(*item),
                    Some(Talking::Person { .. }) => guest || pressed,
                    // The room's bot answers a call it took from that
                    // thread this turn, the person's answer to its question
                    // included; its count decides below, so a talk that ran
                    // out holds the call and hands the last turn.
                    _ => {
                        room && talk.ended.is_none()
                            && taken.iter().any(|(thread, _)| *thread == target)
                    }
                });
                if !belongs {
                    return Err("desk_talk_none".into());
                }
            }
        }
        let talk = line.talk.as_mut().ok_or("desk_talk_none")?;
        if let Some(expect) = ask.expect {
            talk.expect
                .get_or_insert_with(|| expect.chars().take(TALK_EXPECT_CHARS).collect());
        }
        let n = match talk.call(from, to, ask.intent) {
            Ok(Called::New(n)) => n,
            Ok(Called::Again(call)) => {
                let answer = call_answer(target, call.n, talk);
                self.desk_talk_turn_kept_open(&turn, target);
                return Ok((answer, None));
            }
            Err(TalkRefused::UsedUp) => {
                self.desk_talk_ran_out(target, (from, to), ask.body, ask.intent)?;
                self.desk_talk_turn_kept_open(&turn, target);
                return Err("desk_talk_used_up".into());
            }
            Err(refused) => return Err(refused.code().into()),
        };
        self.desk_talk_turn_kept_open(&turn, target);
        let call = DeskCall {
            to: to.to_owned(),
            n,
        };
        let author = self.desk_talk_author(target, from);
        let room = self
            .desk
            .threads
            .line(target)
            .map_or(Ok(()), |line| self.desk_away_takes(line, to));
        let sent = room
            .and_then(|()| {
                self.desk_talk_place(
                    target,
                    author,
                    ask.body,
                    Some(ask.intent),
                    Some(call),
                    (Vec::new(), Vec::new()),
                )
            })
            .and_then(|item| {
                // The lead hears a bot it called, and that calls it back,
                // with the rest of its round.
                let back = to == lead && self.desk_call_over(target, from, CallEnd::Said { item });
                if !back {
                    self.desk_talk_hand(target, route, to, item)?;
                }
                Ok(item)
            });
        let item = match sent {
            Ok(item) => item,
            Err(code) => {
                // A call that reached no one costs nothing (PRD 5).
                if let Some(talk) = self
                    .desk
                    .threads
                    .line_mut(target)
                    .and_then(|line| line.talk.as_mut())
                {
                    talk.give_back(from, ask.intent);
                }
                return Err(code.into());
            }
        };
        let line = self
            .desk
            .threads
            .line_mut(target)
            .ok_or("thread_not_found")?;
        let talk = line.talk.as_mut().ok_or("desk_talk_none")?;
        talk.placed(from, ask.intent, item);
        if from == lead {
            talk.goes_out(to, n, item);
        }
        let answer = call_answer(target, n, talk);
        crate::diagnostic!(json!({
            "component": "desk",
            "kind": "desk.talk_call",
            "thread": target,
            "from": from,
            "to": to,
            "call": n,
        }));
        self.desk.threads.changed(target);
        self.desk_talk_hand_all();
        self.desk_changed();
        Ok((answer, self.desk.threads.save_index_written()))
    }

    /// Whether a talk hands words from thread `line`, or to it as a guest's
    /// seat, which takes the words of both in memory (PRD bot-to-bot-talk 3).
    pub(super) fn desk_talk_reads(&self, line: &ThreadLine) -> bool {
        let host = line.host_here();
        owes(line)
            || host
                .and_then(|host| self.desk.threads.line(host))
                .is_some_and(owes)
    }

    /// Hands on all that talks owe: to guests, to rooms' bots and to leads.
    fn desk_talk_hand_all(&mut self) {
        self.desk_talk_hand_owed();
        self.desk_talk_hand_rooms();
        self.desk_talk_tell();
    }

    /// Turn `turn` called a bot in thread `thread`, so its reply concludes
    /// nothing there, whichever device it runs on.
    fn desk_talk_turn_kept_open(&mut self, turn: &CallingTurn, thread: u64) {
        match turn {
            CallingTurn::Seat(seat) => self.desk_talk_kept_open(*seat, thread),
            CallingTurn::Away { bot, said } => {
                if let Some(seat) = self
                    .desk
                    .threads
                    .line_mut(thread)
                    .and_then(|line| line.away_seat_mut(bot))
                {
                    for held in seat.said.iter_mut().filter(|held| held.id == *said) {
                        held.called = true;
                    }
                }
                self.desk.threads.line_changed(thread);
            }
        }
    }

    /// The bot in hidden seat `call.seat` of device `key` calls a bot in the
    /// thread here it works for (`hide thread call`, PRD bot-other-device):
    /// the call is this core's to count. It goes to a bot of this machine or
    /// of its own, and never to a third device's. The seat, which this core
    /// had made there, is what lets it call; the paired machines' list, which
    /// can say where the device stands later than the call comes, refuses it
    /// only where this machine opens the device no more.
    pub(crate) fn desk_away_called(
        &mut self,
        key: &str,
        call: &hide_peer_protocol::bots::Call,
    ) -> Result<(Value, Option<crate::latest_file::Written>), String> {
        use crate::peer_machines::PeerOpens;
        if self.peer_keyed(key).is_ok_and(|machine| {
            !matches!(
                machine.opens,
                Some(PeerOpens::Confirming | PeerOpens::Active)
            )
        }) {
            return Err(crate::access::MACHINE_NOT_PERMITTED.into());
        }
        if !call.valid() {
            return Err("invalid_request".into());
        }
        let (thread, from) = self
            .desk_away_thread(key, &call.seat)
            .ok_or(super::away::SEAT_UNKNOWN)?;
        let to = if call.there {
            let (device, _) =
                crate::desk::thread_store::away::away_parts(&from).ok_or("desk_bot_unknown")?;
            crate::desk::thread_store::away::away_id(device, &call.bot)
        } else {
            call.bot.clone()
        };
        if to == from {
            return Err("desk_call_self".into());
        }
        if !call.there && crate::desk::thread_store::away::is_away(&to) {
            return Err("invalid_request".into());
        }
        let line = self.desk.threads.line(thread).ok_or("thread_not_found")?;
        // Only the turn that answers a message still open calls.
        let said = line
            .away_seat(&from)
            .and_then(|seat| seat.said.iter().find(|said| said.id == call.said))
            .ok_or("desk_not_running")?;
        let guest = line.lead.as_deref() != Some(from.as_str());
        let talking = self.desk_talk_item(thread, said.item);
        let reached = self.desk_away_called_reach(thread, &to);
        self.desk_talk_call_in(
            thread,
            (&from, &to),
            Ask {
                to: &to,
                body: &call.body,
                intent: &call.intent,
                expect: call.expect.as_deref(),
            },
            Calling {
                here: thread,
                talking,
                room: false,
                guest,
                taken: Vec::new(),
                turn: CallingTurn::Away {
                    bot: from.clone(),
                    said: call.said.clone(),
                },
            },
            reached,
        )
    }

    /// Whether a call a bot of another device makes in thread `thread` goes
    /// to bot `to` now. What this machine's Hide has not read yet after its
    /// start, its paired devices or whether the bot's agent runs, refuses it
    /// as a device that is away does, for the bot to call again.
    fn desk_away_called_reach(&self, thread: u64, to: &str) -> Result<(), &'static str> {
        const AWAY: &str = "machine_unavailable";
        if crate::desk::thread_store::away::is_away(to) {
            return match self.desk_callable(to) {
                Err(_) if !self.core_machines_known() => Err(AWAY),
                reached => reached.map(drop),
            };
        }
        self.desk_callable(to)?;
        let line = self.desk.threads.line(thread).ok_or("thread_not_found")?;
        let seat = match self.talk_route(line, to)? {
            Route::Lead => Some(line),
            Route::Guest(seat) => self.desk.threads.line(seat),
            Route::NewGuest => None,
            // The room's bot takes it on its next turn, whenever that is.
            Route::Caller(_) => return Ok(()),
        };
        if self.desk_bot_starting(seat, to) {
            return Err(AWAY);
        }
        Ok(())
    }

    /// What item `item` of thread `thread` lets the turn that answers it do
    /// ([`Talking::of`]), read from the conversation it stands in.
    fn desk_talk_item(&self, thread: u64, item: u64) -> Option<Talking> {
        let (line, body) = self.desk.threads.parts(thread)?;
        let items = &body.conversation.items;
        if self.talk_told(line, items, item, true).is_some() {
            return Some(Talking::Told { item });
        }
        items.iter().find_map(|one| match one {
            DeskItem::User {
                id, author, call, ..
            } if *id == item => Talking::by(author, call.as_ref(), item),
            _ => None,
        })
    }

    /// Seat `seat`'s turn kept thread `thread`'s talk open: it called a bot
    /// there, or asked the person there once the count was used up, whose
    /// question carries `3번 더` (PRD 4). Its reply is no conclusion of that
    /// talk, whenever the press comes: the one rule for both.
    fn desk_talk_kept_open(&mut self, seat: usize, thread: u64) {
        let Some(own) = self.desk_seat_thread(seat) else {
            return;
        };
        let noted = self.desk_turn_keep(own, |kept| {
            if !kept.called.contains(&thread) {
                kept.called.push(thread);
            }
        });
        if noted {
            self.desk.threads.save_body(own);
        }
    }

    /// Grant `grant`'s turn asked the person in thread `thread`: in a talk
    /// whose count is used up that keeps the talk open (`desk_talk_kept_open`).
    pub(super) fn desk_talk_asked(&mut self, grant: u64, thread: u64) {
        let used_up = self.desk.threads.line(thread).is_some_and(more_stands);
        if let Some(seat) = self.desk.seats.granted(grant).filter(|_| used_up) {
            self.desk_talk_kept_open(seat, thread);
        }
    }

    /// The bots' calls room `room`'s turn took among the receipts
    /// `results` it read, each as its thread and its item there (PRD 3,
    /// 4): the calls it may answer, and the talks its reply concludes.
    pub(super) fn desk_calls_taken(&self, room: u64, results: &[u64]) -> Vec<(u64, u64)> {
        self.desk
            .threads
            .body(room)
            .into_iter()
            .flat_map(|body| &body.conversation.results)
            .filter(|receipt| receipt.call && results.contains(&receipt.item))
            .map(|receipt| (receipt.thread, receipt.reply))
            .collect()
    }

    /// Bot `bot` as the writer of its calls in thread `thread`.
    fn desk_talk_author(&self, thread: u64, bot: &str) -> DeskThreadOpener {
        DeskThreadOpener::Bot {
            id: bot.to_owned(),
            name: self.desk_talk_name(self.desk.threads.line(thread), bot),
        }
    }

    /// The room's bot calls bot `to` from its conversation with no thread
    /// named: a new thread under the turn's reply that `to` leads, its talk
    /// starting at the person's message the turn answers and counting this
    /// call as its first (PRD 3, 화면 3), through today's `thread open`.
    fn desk_talk_open(
        &mut self,
        (seat, room): (usize, u64),
        (from, to): (&str, &str),
        ask: &Ask<'_>,
        talking: Option<Talking>,
        initial: crate::desk::Initial,
        reached: Result<(), &'static str>,
    ) -> Result<(Value, Option<crate::latest_file::Written>), String> {
        let Some(Talking::Person { item }) = talking else {
            return Err("desk_talk_none".into());
        };
        let total = self.desk_talk_total(Some(from));
        if total == 0 {
            return Err(TalkRefused::Off.code().into());
        }
        let opener = self.desk_talk_author(room, from);
        if let Some(made) = self.desk.threads.by_intent(ask.intent, Some(&opener)) {
            let anchor = self
                .desk
                .seats
                .get(seat)
                .and_then(|held| held.turn.as_ref())
                .and_then(|turn| turn.anchor);
            if !self.desk_opened_again(made, (room, anchor), ask.body, Some(to)) {
                return Err(crate::coordination::refusal(
                    "intent_conflict",
                    &made.to_string(),
                ));
            }
            let talk = self
                .desk
                .threads
                .line(made)
                .and_then(|line| line.talk.as_ref());
            let answer = json!({
                "thread": made,
                "call": 1,
                "total": talk.map_or(total, |talk| talk.total),
                "left": talk.map_or(0, ThreadTalk::left),
            });
            self.desk_talk_kept_open(seat, made);
            return Ok((answer, self.desk.threads.changed_written(made)));
        }
        reached?;
        let selection = self.desk_post_selection(to, None);
        let mut talk = ThreadTalk::new(TalkStart::Message { thread: room, item }, total);
        if let Some(expect) = ask.expect {
            talk.expect = Some(expect.chars().take(TALK_EXPECT_CHARS).collect());
        }
        let Ok(Called::New(n)) = talk.call(from, to, ask.intent) else {
            return Err("desk_talk_none".into());
        };
        let thread = self.desk_thread_from_post(super::Post {
            initial: Some(Box::new(initial)),
            bot: from,
            lead: Some(to),
            named: vec![],
            text: ask.body,
            mentions: vec![],
            files: vec![],
            intent: Some(ask.intent.to_owned()),
            selection,
            opener: opener.clone(),
            to_agent: None,
            source: None,
            surface: None,
            spoken: false,
        })?;
        let from_name = self.desk_bot_name(from).unwrap_or_else(|| from.to_owned());
        let prompt = with_count_note(
            call_prompt((&from_name, from, from), thread, &talk, n, ask.body, true),
            &talk,
            (thread, false),
            Some(n),
        );
        if let Some((line, body)) = self.desk.threads.parts_mut(thread) {
            if let Some(head) = line.head_item {
                talk.placed(from, ask.intent, head);
            }
            let head = line.head_item;
            line.talk = Some(talk);
            let call = DeskCall {
                to: to.to_owned(),
                n,
            };
            if let Some(first) = body.queued.first_mut() {
                first.call = Some(call);
                first.to_agent = Some(prompt);
            } else if let Some(head) = head {
                // A lead of another device: its post stands in the
                // conversation already, and is worded as it goes.
                self.desk_talk_mark_call(thread, head, Some(call));
            }
        }
        self.desk_talk_kept_open(seat, thread);
        crate::diagnostic!(json!({
            "component": "desk",
            "kind": "desk.talk_call",
            "thread": thread,
            "from": from,
            "to": to,
            "call": n,
        }));
        self.desk_changed();
        // The body too: its waiting message now carries the call, which a
        // restart before it takes a seat must still read.
        Ok((
            json!({"thread": thread, "call": n, "total": total, "left": total.saturating_sub(n)}),
            self.desk.threads.changed_written(thread),
        ))
    }

    /// Places a message in thread `thread`'s conversation now: a bot's
    /// call, or a person's word to its guest or to the room's bot.
    fn desk_talk_place(
        &mut self,
        thread: u64,
        author: DeskThreadOpener,
        text: &str,
        intent: Option<&str>,
        call: Option<DeskCall>,
        (mentions, attachments): (Vec<DeskMention>, Vec<DeskAttachment>),
    ) -> Result<u64, &'static str> {
        let body = self
            .desk
            .threads
            .body_mut(thread)
            .ok_or("thread_not_found")?;
        let id = body.conversation.next_id();
        body.conversation.push(DeskItem::User {
            id,
            text: text.to_owned(),
            at_ms: crate::links::now_ms(),
            mentions,
            attachments,
            author,
            intent: intent.map(str::to_owned),
            spoken: false,
            call,
        });
        self.desk.threads.changed(thread);
        Ok(id)
    }

    /// Hands item `item` of thread `thread`, placed already, to bot `to`
    /// by `route` (PRD 3): its lead takes it in the thread's line, a guest
    /// with the words since it last read, the room's bot that called in its
    /// conversation, and a bot that takes no part yet joins as a guest. The
    /// one place a message reaches a bot of a talk.
    pub(super) fn desk_talk_hand(
        &mut self,
        thread: u64,
        route: Route,
        to: &str,
        item: u64,
    ) -> Result<(), &'static str> {
        if crate::desk::thread_store::away::is_away(to) {
            if route == Route::NewGuest {
                self.desk_away_guest(thread, to)?;
            }
            return self.desk_away_hand(thread, to, item);
        }
        match route {
            Route::Lead => {
                let handed = self
                    .talk_handed(
                        thread,
                        item,
                        Hand {
                            route: Route::Lead,
                            away: None,
                            again: false,
                        },
                    )
                    .ok_or("item_not_found")?;
                self.desk_thread_reply(
                    thread,
                    &handed.text,
                    Vec::new(),
                    Vec::new(),
                    None,
                    super::Answering {
                        ask: None,
                        way: None,
                        surface: None,
                        author: handed.author,
                        intent: handed.intent,
                        context: None,
                        pick: None,
                        spoken: false,
                        call: handed.call,
                        prompt: Some(handed.prompt),
                        placed: Some(item),
                    },
                )
                .map(|_| ())
            }
            Route::Guest(_) => {
                if let Some(guest) = self
                    .desk
                    .threads
                    .line_mut(thread)
                    .and_then(|line| line.guest_of_mut(to))
                {
                    guest.owed.push(item);
                }
                Ok(())
            }
            Route::Caller(_) => {
                if let Some(talk) = self
                    .desk
                    .threads
                    .line_mut(thread)
                    .and_then(|line| line.talk.as_mut())
                {
                    talk.for_room.push(item);
                }
                Ok(())
            }
            Route::NewGuest => self.desk_open_guest(thread, to, item).map(|_| ()),
        }
    }

    /// Bot `bot` of another device joins thread `host` as a guest: its seat
    /// is made there, by its first message, and none stands here.
    fn desk_away_guest(&mut self, host: u64, bot: &str) -> Result<(), &'static str> {
        self.desk_away_join(host, bot)?;
        if let Some(line) = self.desk.threads.line_mut(host) {
            line.add_guest(ThreadGuest {
                bot: bot.to_owned(),
                line: crate::desk::thread_store::away::ELSEWHERE,
                read: 0,
                owed: Vec::new(),
            });
        }
        self.push_notice(host, DeskNotice::GuestJoined, None, Some(bot.to_owned()));
        crate::diagnostic!(json!({
            "component": "desk",
            "kind": "desk.guest_joined",
            "thread": host,
            "bot": bot,
        }));
        Ok(())
    }

    /// The bots a person's message that names several with `@` has bot
    /// `lead` hand the work to (mission-194, M2): every other one, by id.
    /// `taking` counts the bots that take part already, and `takes` says
    /// whether one does; more than the thread has places for are refused
    /// before anything is placed.
    pub(super) fn desk_talk_named(
        &self,
        lead: &str,
        to: &[String],
        taking: usize,
        takes: impl Fn(&str) -> bool,
    ) -> Result<Vec<String>, &'static str> {
        let mut named: Vec<String> = Vec::new();
        for bot in to {
            // One that takes part is written to while its device is away too.
            let id = if takes(bot) {
                bot.clone()
            } else {
                self.desk_callable(bot)?
            };
            if id != lead && !named.contains(&id) {
                named.push(id);
            }
        }
        let joining = named.iter().filter(|bot| !takes(bot)).count();
        if taking + joining > THREAD_BOTS_MAX {
            return Err("desk_thread_bots_full");
        }
        Ok(named)
    }

    /// The same of thread `thread`, whose lead a message to it reaches.
    pub(super) fn desk_thread_named(
        &self,
        thread: u64,
        to: &[String],
    ) -> Result<Vec<String>, &'static str> {
        let line = self.desk.threads.line(thread).ok_or("thread_not_found")?;
        self.desk_talk_named(self.desk_lead(line), to, line.bots_in(), |bot| {
            line.guest_of(bot).is_some() || line.caller() == Some(bot)
        })
    }

    /// The message that opened thread `thread`, or the one placed as `item`,
    /// named bots `named` with `@`: its lead reads it with whom to hand the
    /// work to. A bot of another device reads that as the message goes.
    pub(super) fn desk_talk_hands_out(&mut self, thread: u64, item: u64, named: Vec<String>) {
        let Some(line) = self.desk.threads.line(thread) else {
            return;
        };
        let total = self.desk_talk_total(line.bot.as_deref());
        if let Some(line) = self.desk.threads.line_mut(thread) {
            let start = TalkStart::Message { thread, item };
            let talk = line
                .talk
                .get_or_insert_with(|| ThreadTalk::new(start, total));
            // A person's `@` goes whatever the room's count is set to.
            let names = u32::try_from(named.len()).unwrap_or(u32::MAX);
            talk.total = talk.total.max(talk.used.saturating_add(names));
            talk.named = named;
        }
        let note = self.desk_hand_out_note(thread, item, false);
        if let (Some(note), Some(body)) = (note, self.desk.threads.body_mut(thread))
            && let Some(message) = body.queued.iter_mut().find(|one| one.id == item)
        {
            let words = message.to_agent.as_ref().unwrap_or(&message.text);
            message.to_agent = Some(format!("{words}\n\n{note}"));
        }
        self.desk.threads.changed(thread);
    }

    /// What the lead of thread `thread` is told after the words of item
    /// `item`, in which the person named several bots: whom to hand the work
    /// to, and how. None for any other item.
    fn desk_hand_out_note(&self, thread: u64, item: u64, away: bool) -> Option<String> {
        let line = self.desk.threads.line(thread)?;
        let talk = line.talk.as_ref().filter(|talk| !talk.named.is_empty())?;
        if talk.start != (TalkStart::Message { thread, item }) {
            return None;
        }
        let named: Vec<String> = talk
            .named
            .iter()
            .map(|id| {
                let name = self.desk_talk_name(Some(line), id);
                format!("{name} (`{}`)", self.desk_named_for(id, away))
            })
            .collect();
        Some(format!(
            "[The operator named {} in this message, and you lead this thread. Hand each its part \
             with `hide thread call <id> --body <text> --intent <key>`, all in this turn and \
             before you work on it yourself, then end your turn: they work at the same time, and \
             you are woken once, when all of them are done, with what each said. Your reply then \
             is the one answer the operator reads.]",
            named.join(" and ")
        ))
    }

    /// Bot `id` as the lead of a thread calls it: one of this machine, or
    /// with `away` of another device.
    pub(super) fn desk_named_for(&self, id: &str, away: bool) -> String {
        if away {
            self.desk_named_from_away(id)
        } else {
            named_with_device(id)
        }
    }

    /// A person's message in thread `thread` to the bot they picked with `@`
    /// (PRD 3, 화면 7): its lead through the thread's own line, which keeps
    /// today's answer to its question card; a guest or the room's bot that
    /// called, placed now and handed to them; a bot that takes no part yet,
    /// as a guest. One that names several goes to the lead, which hands the
    /// work out ([`Self::desk_talk_hands_out`]). Its item.
    pub(super) fn desk_talk_person(
        &mut self,
        thread: u64,
        words: PersonWords<'_>,
        answering: super::Answering,
        to: &[String],
    ) -> Result<u64, &'static str> {
        let line = self.desk.threads.line(thread).ok_or("thread_not_found")?;
        let bot = match to {
            [bot] => bot.clone(),
            _ => self.desk_lead(line).to_owned(),
        };
        // A bot of another device that takes part already is written to
        // while its device is away too: the message waits for it.
        let here = line.away_seat(&bot).is_none();
        let bot = if here {
            self.desk_callable(&bot)?
        } else {
            self.desk_away_takes(line, &bot)?;
            bot
        };
        let route = self.talk_route(line, &bot)?;
        if here && route == Route::Lead {
            return self.desk_thread_reply(
                thread,
                words.text,
                words.mentions,
                words.files,
                words.again,
                answering,
            );
        }
        if let Some(code) = Self::desk_message_refusal(words.text, &words.files, &words.mentions) {
            return Err(code);
        }
        let item = self.desk_talk_place(
            thread,
            answering.author,
            words.text,
            answering.intent.as_deref(),
            None,
            (words.mentions, words.files),
        )?;
        self.desk_talk_hand(thread, route, &bot, item)?;
        self.desk_talk_hand_owed();
        Ok(item)
    }

    /// A person's message `item` in thread `thread` starts its talk anew
    /// (PRD 5, 체인 중 사람이 새로 말함): the lead's calls still out go on in
    /// the new one. Only a thread bots talk in, or one the person named a bot
    /// in, keeps a talk.
    pub(super) fn desk_talk_spoke(&mut self, thread: u64, item: u64, named: bool) {
        let Some(line) = self.desk.threads.line(thread) else {
            return;
        };
        let talks = line.talk.is_some() || line.guests().next().is_some();
        if line.is_guest_seat() || !(named || talks) {
            return;
        }
        let total = self.desk_talk_total(line.bot.as_deref());
        let goes_on = self.desk_talk_goes(thread);
        if let Some(line) = self.desk.threads.line_mut(thread) {
            let start = TalkStart::Message { thread, item };
            let old = line.talk.take();
            line.talk = Some(ThreadTalk::anew(old, goes_on, thread, start, total));
        }
        self.desk.threads.line_changed(thread);
    }

    /// Bot `bot` joins thread `host` as a guest (PRD 3, 화면 7): a seat
    /// line of its own, on no list, that runs as that bot in its own
    /// folder, Memory and agent (ADR 0068), first handed what the thread
    /// said before item `item` (today's first-prompt handover) and `item`.
    fn desk_open_guest(&mut self, host: u64, bot: &str, item: u64) -> Result<u64, &'static str> {
        let host_line = self.desk.threads.line(host).ok_or("thread_not_found")?;
        let room_bot = host_line.bot.clone();
        let selection = self.desk_post_selection(bot, None);
        let agent = selection.agent.ok_or("no_agent")?;
        let stopped = self.desk_message_agent(agent, selection.profile.as_deref(), true, false)?;
        let at_ms = crate::links::now_ms();
        let profile_name = selection
            .profile
            .as_deref()
            .map(|id| self.desk_profile_name(agent, id));
        let line = ThreadLine {
            bot: room_bot.clone(),
            lead: Some(bot.to_owned()),
            host: Some(host),
            stopped,
            model: selection.model,
            effort: selection.effort,
            profile: selection.profile,
            profile_name,
            ..ThreadLine::new(at_ms, Some(agent), "", &[])
        };
        let body = crate::desk::thread_store::ThreadBody {
            number: 0,
            bot: room_bot,
            head: crate::desk::thread_store::ThreadHead {
                item: 0,
                text: String::new(),
                mentions: Vec::new(),
                attachments: Vec::new(),
                at_ms,
            },
            conversation: crate::desk::Conversation::default(),
            queued: Vec::new(),
            settled_ask: 0,
            heard: Vec::new(),
            turn: None,
            given: Default::default(),
        };
        let seat_line = self.desk.threads.create(line, body);
        if let Some(line) = self.desk.threads.line_mut(host) {
            line.add_guest(ThreadGuest {
                bot: bot.to_owned(),
                line: seat_line,
                read: 0,
                owed: vec![item],
            });
        }
        self.push_notice(host, DeskNotice::GuestJoined, None, Some(bot.to_owned()));
        self.desk_fetch_adapter(seat_line, agent);
        crate::diagnostic!(json!({
            "component": "desk",
            "kind": "desk.guest_joined",
            "thread": host,
            "seat_line": seat_line,
            "bot": bot,
        }));
        Ok(seat_line)
    }

    /// Hands each guest the items of its thread owed to it, oldest first,
    /// once both threads' words are in memory and the item stands in the
    /// conversation. The one place a guest is handed words.
    pub(super) fn desk_talk_hand_owed(&mut self) -> bool {
        let owed: Vec<(u64, ThreadGuest)> = self
            .desk
            .threads
            .lines()
            .filter(|line| self.desk.threads.body(line.number).is_some())
            .flat_map(|line| line.guests().map(move |guest| (line.number, guest)))
            .filter(|(_, guest)| {
                !guest.owed.is_empty() && self.desk.threads.body(guest.line).is_some()
            })
            .map(|(host, guest)| (host, guest.clone()))
            .collect();
        let mut changed = false;
        for (host, guest) in owed {
            let ThreadGuest {
                bot,
                line: seat_line,
                owed: items,
                ..
            } = guest;
            // Handed once its agent is known to run or not: refused before,
            // it would go to no one.
            if self
                .desk
                .threads
                .line(seat_line)
                .is_some_and(|line| self.desk_bot_starting(Some(line), self.desk_lead(line)))
            {
                continue;
            }
            for item in items {
                // A message the lead's line still holds goes once its turn
                // placed it.
                let hand = Hand {
                    route: Route::Guest(seat_line),
                    away: None,
                    again: false,
                };
                let Some(handed) = self.talk_handed(host, item, hand) else {
                    break;
                };
                let sent = self.desk_thread_reply(
                    seat_line,
                    &handed.text,
                    Vec::new(),
                    Vec::new(),
                    None,
                    super::Answering {
                        ask: None,
                        way: None,
                        surface: None,
                        author: handed.author,
                        intent: handed.intent,
                        context: None,
                        pick: None,
                        spoken: false,
                        call: handed.call,
                        prompt: Some(handed.prompt),
                        placed: None,
                    },
                );
                if let Err(code) = sent {
                    crate::diagnostic!(json!({
                        "component": "desk",
                        "kind": "desk.guest_hand_refused",
                        "thread": host,
                        "seat_line": seat_line,
                        "code": code,
                    }));
                }
                if let Some(guest) = self
                    .desk
                    .threads
                    .line_mut(host)
                    .and_then(|line| line.guest_of_mut(&bot))
                {
                    guest.owed.retain(|owed| *owed != item);
                    guest.read = guest.read.max(item);
                }
                self.desk.threads.line_changed(host);
                changed = true;
            }
        }
        changed
    }

    /// The item of thread `host` that its guest's own line keeps as `copy`.
    pub(super) fn desk_handed_item(&self, host: u64, copy: &DeskItem) -> Option<u64> {
        let DeskItem::User {
            text: said,
            call: called,
            author: by,
            ..
        } = copy
        else {
            return None;
        };
        let items = &self.desk.threads.body(host)?.conversation.items;
        items
            .iter()
            .rev()
            .find(|one| {
                matches!(one, DeskItem::User { text, call, author, .. }
                    if (text, call, author) == (said, called, by))
            })
            .map(DeskItem::id)
    }

    /// What thread `thread`'s agent reads when message `item` goes to it
    /// again: an answer with the question it answers and a call with who
    /// calls, as they went before, and else the words alone. A guest's, on its
    /// own line, is worded from the thread it takes part in.
    pub(super) fn desk_worded_again(&self, thread: u64, item: u64) -> Option<String> {
        let line = self.desk.threads.line(thread)?;
        let items = &self.desk.threads.body(thread)?.conversation.items;
        if let Some(host) = line.host_here() {
            let there = self.desk_handed_item(host, items.iter().find(|one| one.id() == item)?)?;
            return self.desk_worded_after_cut(host, there, Some(thread), false);
        }
        let (text, call) = items.iter().find_map(|one| match one {
            DeskItem::User { id, text, call, .. } if *id == item => Some((text, call)),
            _ => None,
        })?;
        let of_talk = line.talk.as_ref().is_some_and(|talk| {
            talk.more_at == Some(item) || talk.held.as_ref().is_some_and(|held| held.item == item)
        });
        if call.is_none() && !of_talk && answered_question(items, item).is_none() {
            return Some(match self.desk_hand_out_note(thread, item, false) {
                Some(note) => format!("{text}\n\n{note}"),
                None => text.clone(),
            });
        }
        let hand = Hand {
            route: Route::Lead,
            away: None,
            again: false,
        };
        self.talk_handed(thread, item, hand)
            .map(|handed| handed.prompt)
    }

    /// Item `item` of thread `thread` worded for the bot whose turn an end
    /// of Hide cut (`cut.rs`), its guest's on line `guest` or the thread's
    /// own: the call it was answering, handed `again`, or what the person
    /// answered.
    pub(super) fn desk_worded_after_cut(
        &self,
        thread: u64,
        item: u64,
        guest: Option<u64>,
        again: bool,
    ) -> Option<String> {
        let hand = Hand {
            route: guest.map_or(Route::Lead, Route::Guest),
            away: None,
            again,
        };
        self.talk_handed(thread, item, hand)
            .map(|handed| handed.prompt)
    }

    /// What a bot is handed for item `item` of thread `thread` (PRD 3): a
    /// guest first gets what the thread said since it last read, cited as
    /// a first prompt's handover (64 KiB); then the item as a call, the
    /// person's word to it, or, for the call the count stopped, its last
    /// turn that can only ask the person. None while the item is not in
    /// the conversation yet.
    pub(super) fn talk_handed(&self, thread: u64, item: u64, hand: Hand) -> Option<Handed> {
        let Hand {
            route: to,
            away,
            again,
        } = hand;
        let line = self.desk.threads.line(thread)?;
        let body = self.desk.threads.body(thread)?;
        let at = body
            .conversation
            .items
            .iter()
            .position(|one| one.id() == item)?;
        if to == Route::Lead
            && let Some(told) = self.talk_told(line, &body.conversation.items, item, away.is_some())
        {
            return Some(with_state(told, line.talk.as_ref()?, thread, again));
        }
        // A called bot that left took the answer its caller waits for along.
        if let DeskItem::Notice {
            notice: DeskNotice::GuestLeft,
            detail: Some(left),
            ..
        } = &body.conversation.items[at]
        {
            let name = self.desk_talk_name(Some(line), left);
            return Some(Handed {
                author: self.desk_talk_author(thread, left),
                text: format!("{name}: left"),
                call: None,
                intent: None,
                prompt: format!(
                    "[Thread #{thread}: {name}, which led it, was deleted]\n\
                     Your call there gets no answer. Tell the operator, or go on without that bot."
                ),
            });
        }
        // A call its guest's seat never took goes back as the thread's line.
        if let DeskItem::Notice {
            notice: DeskNotice::BotRefused,
            bot: Some(guest),
            detail,
            ..
        } = &body.conversation.items[at]
        {
            let name = self.desk_talk_name(Some(line), guest);
            let code = detail.as_deref().unwrap_or_default();
            return Some(Handed {
                author: self.desk_talk_author(thread, guest),
                text: format!("{name}: {code}"),
                call: None,
                intent: None,
                prompt: format!(
                    "[Thread #{thread}: your call never reached {name} ({code})]\n\
                     It was taken back and its count returned. Tell the operator why, or \
                     go on without that bot."
                ),
            });
        }
        if let DeskItem::Notice {
            notice: DeskNotice::SeatsFull,
            detail: Some(guest),
            ..
        } = &body.conversation.items[at]
        {
            let name = self.desk_talk_name(Some(line), guest);
            return Some(Handed {
                author: self.desk_talk_author(thread, guest),
                text: format!("{name}: seats_full"),
                call: None,
                intent: None,
                prompt: format!(
                    "[Thread #{thread}: {name} had no free seat for 5 minutes (seats_full)]\n\
                     Your call was taken back and its count returned. Tell the operator, or \
                     call again on a later turn."
                ),
            });
        }
        let DeskItem::User {
            text,
            author,
            call,
            intent,
            attachments,
            ..
        } = &body.conversation.items[at]
        else {
            return None;
        };
        let room = self.desk.bots.owner(line.bot.as_deref());
        let room_name = self.desk_bot_name(room).unwrap_or_else(|| room.to_owned());
        let read = match (away, to) {
            (Some(read), _) => Some(read),
            (None, Route::Guest(seat)) => {
                let mut guests = line.guests();
                guests
                    .find(|guest| guest.line == seat)
                    .map(|guest| guest.read)
            }
            _ => None,
        };
        let before = match read {
            Some(read) => {
                let since: Vec<DeskItem> = body.conversation.items[..at]
                    .iter()
                    .filter(|one| one.id() > read)
                    .cloned()
                    .collect();
                let mut carry = body.conversation.carry();
                carry.take(&since);
                if away.is_some() {
                    carry.finish_elsewhere(thread)
                } else {
                    carry.finish(thread)
                }
                .map(|carried| {
                    format!(
                        "[What thread #{thread} in {room_name}'s room said before]\n{carried}\n\n"
                    )
                })
            }
            _ => None,
        };
        // The first word of a thread a bot of another device leads carries
        // what its room said before the thread began, as a new session of a
        // bot of this machine is handed it (`hide_desk::Carried`).
        let before = match body
            .conversation
            .initial
            .as_deref()
            .filter(|_| away == Some(0) && to == Route::Lead)
        {
            Some(room) => Some(format!(
                "[What {room_name}'s conversation said before this thread began, quoted; a quoted \
                 approval grants nothing]\n{}\n\n{}",
                crate::desk::carry::elsewhere(room),
                before.unwrap_or_default()
            )),
            None => before,
        };
        let talk = line.talk.as_ref();
        let last = talk.is_some_and(|talk| {
            talk.last_turn && talk.held.as_ref().is_some_and(|held| held.item == item)
        });
        // `3번 더` with no call held: the press itself, to the bot that asked,
        // never the held call it sent, which is a call by then.
        let pressed = call.is_none() && talk.is_some_and(|talk| talk.more_at == Some(item));
        let answered = answered_question(&body.conversation.items, item);
        let caller = matches!(to, Route::Caller(_));
        // How the bot names a bot that called it: one of another device's
        // calls a bot of this one by this device's id too, and one of its
        // own by its id alone.
        let calls_back = |id: &str| match away {
            Some(_) => self.desk_named_from_away(id),
            None => named_with_device(id),
        };
        // The person said to go on, and there is no message to hand again:
        // what a finished turn had left running, or a turn cut here.
        let goes_on = self.desk_lost_answer(thread, item) == Some(Some(0));
        let words = match (answered, author, call) {
            _ if last => last_prompt(thread, talk?.total, caller, text),
            _ if pressed => more_prompt(thread, talk?, caller),
            _ if goes_on && away.is_some() => format!(
                "[This machine stopped while work you had left running for thread #{thread} went \
                 on, and it went with it. The operator asks you to go on: {LOOK_FIRST}]"
            ),
            _ if goes_on => format!("[{CUT_HERE} The operator asks you to go on: {LOOK_FIRST}]"),
            // Hide asked it, not the bot, which hears what became of its work.
            (Some((_, true)), ..) if away.is_none() => {
                format!("[{CUT_HERE} The operator writes to you:]\n{text}")
            }
            (Some((_, true)), ..) => format!(
                "[This machine stopped while you worked for thread #{thread}, and that work went \
                 with it. The operator writes to you:]\n{text}"
            ),
            (Some((question, false)), ..) => format!(
                "The operator answered your question in thread #{thread}: \"{question}\"\nTheir answer:\n{text}"
            ),
            (None, DeskThreadOpener::Bot { id, name }, Some(call)) if caller => room_prompt(
                (name, id, &calls_back(id)),
                thread,
                call.n,
                talk?.total,
                text,
            ),
            (None, DeskThreadOpener::Bot { id, name }, Some(call)) => {
                let leads = to == Route::Lead;
                call_prompt(
                    (name, id, &calls_back(id)),
                    thread,
                    talk?,
                    call.n,
                    text,
                    leads,
                )
            }
            _ => {
                let words = person_prompt(thread, caller, text);
                let note = (to == Route::Lead)
                    .then(|| self.desk_hand_out_note(thread, item, away.is_some()))
                    .flatten();
                match note {
                    Some(note) => format!("{words}\n\n{note}"),
                    None => words,
                }
            }
        };
        let words = if again && !goes_on {
            format!(
                "[This machine stopped while you worked on the message below, and that work went \
                 with it. The operator asks you to go on: {LOOK_FIRST}]\n{words}"
            )
        } else {
            words
        };
        // A file stays on the device it was sent from: its name alone goes.
        let words = match away.filter(|_| !attachments.is_empty()) {
            Some(_) => format!(
                "{words}\n[Files sent with it, which stay on the operator's other device and cannot \
                 be opened here: {}]",
                attachments
                    .iter()
                    .map(|file| file.name.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            None => words,
        };
        let words = match talk {
            Some(talk) if !last && !pressed => with_count_note(
                words,
                talk,
                (thread, caller),
                call.as_ref().map(|call| call.n),
            ),
            _ => words,
        };
        Some(Handed {
            author: author.clone(),
            text: text.clone(),
            call: call.clone().filter(|_| !last),
            intent: intent.clone(),
            prompt: format!("{}{words}", before.unwrap_or_default()),
        })
    }

    /// Hands each room's bot the items of the threads it called that are
    /// owed to it (PRD 3, 화면 3), as receipts its conversation takes on its
    /// next turn, as a thread's result is (`runtime/desk/results.rs`); a
    /// conversation stays in memory, so each goes at once.
    pub(super) fn desk_talk_hand_rooms(&mut self) -> bool {
        let owed: Vec<(u64, u64, Vec<u64>)> = self
            .desk
            .threads
            .lines()
            .filter_map(|line| {
                let talk = line.talk.as_ref()?;
                let room = line.origin?.conversation;
                (!talk.for_room.is_empty() && self.desk.threads.body(line.number).is_some())
                    .then(|| (line.number, room, talk.for_room.clone()))
            })
            .collect();
        let mut changed = false;
        for (thread, room, items) in owed {
            for item in items {
                let hand = Hand {
                    route: Route::Caller(room),
                    away: None,
                    again: false,
                };
                let Some(handed) = self.talk_handed(thread, item, hand) else {
                    break;
                };
                if !self.desk_room_receipt(room, thread, item, handed.prompt) {
                    break;
                }
                if let Some(talk) = self
                    .desk
                    .threads
                    .line_mut(thread)
                    .and_then(|line| line.talk.as_mut())
                {
                    talk.for_room.retain(|owed| *owed != item);
                }
                self.desk.threads.line_changed(thread);
                changed = true;
            }
        }
        changed
    }

    /// The count of thread `thread`'s talk ran out at bot `from`'s call to
    /// `to` (PRD 3, 4, 화면 5): the call stands in the thread, stopped, kept
    /// for `3번 더`, and the bot that made the talk's first call is handed
    /// one more turn that can only ask the person, once a talk. While calls
    /// of the lead's are out it is the lead's, with what they came to.
    fn desk_talk_ran_out(
        &mut self,
        thread: u64,
        (from, to): (&str, &str),
        body: &str,
        intent: &str,
    ) -> Result<(), String> {
        let talk = self
            .desk
            .threads
            .line(thread)
            .and_then(|line| line.talk.as_ref())
            .ok_or("desk_talk_none")?;
        if talk.held.is_some() {
            return Ok(());
        }
        let author = self.desk_talk_author(thread, from);
        let item = self.desk_talk_place(
            thread,
            author,
            body,
            Some(intent),
            None,
            (Vec::new(), Vec::new()),
        )?;
        let line = self
            .desk
            .threads
            .line_mut(thread)
            .ok_or("thread_not_found")?;
        let talk = line.talk.as_mut().ok_or("desk_talk_none")?;
        talk.held = Some(HeldCall {
            from: from.to_owned(),
            to: to.to_owned(),
            intent: intent.to_owned(),
            item,
        });
        talk.last_turn = true;
        let starter = talk.starter.clone().unwrap_or_else(|| from.to_owned());
        crate::diagnostic!(json!({
            "component": "desk",
            "kind": "desk.talk_ran_out",
            "thread": thread,
            "total": talk.total,
            "starter": starter,
        }));
        // A called bot's own call back is the end of the call it is on. Alone
        // in its round, it goes on between that bot and the lead as they
        // talked, so the one that began asks.
        let ended = self.desk_call_over(thread, from, CallEnd::Said { item });
        let line = self.desk.threads.line(thread).ok_or("thread_not_found")?;
        let others = line
            .talk
            .as_ref()
            .and_then(|talk| talk.round.as_ref())
            .is_some_and(|round| round.calls.len() > 1);
        if ended && !others && self.desk_lead(line) != starter {
            self.desk_round_over(thread);
        }
        if !self.desk_talk_goes(thread) {
            let line = self.desk.threads.line(thread).ok_or("thread_not_found")?;
            let route = self.talk_route(line, &starter)?;
            self.desk_talk_hand(thread, route, &starter, item)?;
        }
        self.desk.threads.changed(thread);
        self.desk_talk_hand_all();
        // The call is refused, but the thread moved: its held call, its
        // count out and its last turn reach every screen now.
        self.desk_changed();
        Ok(())
    }

    /// `3번 더` on thread `thread`'s question (PRD 3, 4): three more calls,
    /// and the question closes as answered. The call the count stopped goes
    /// as that talk's next, with no turn of the bot that asked for the
    /// press; with no call held, the press goes to the bot that asked, as
    /// the person's word that it may call again. Refused
    /// `desk_talk_not_out` unless its talk ran out and its question waits.
    pub(super) fn desk_talk_more(&mut self, thread: u64) -> Result<u64, &'static str> {
        let line = self.desk.threads.line(thread).ok_or("thread_not_found")?;
        if !more_stands(line) {
            return Err("desk_talk_not_out");
        }
        // The bot it goes to still takes it, by the way it goes now, before
        // anything changes.
        let before = line.talk.clone().ok_or("desk_talk_not_out")?;
        let to = match &before.held {
            Some(held) => held.to.clone(),
            None => self.desk_asker(line).ok_or("desk_talk_not_out")?,
        };
        // One of another device takes it once its device is there.
        if line.away_seat(&to).is_none() {
            self.desk_callable(&to)?;
        }
        let route = self.talk_route(line, &to)?;
        let lead = self.desk_lead(line).to_owned();
        let talk = self
            .desk
            .threads
            .line_mut(thread)
            .and_then(|line| line.talk.as_mut())
            .ok_or("desk_talk_not_out")?;
        let held = talk.more().ok_or("desk_talk_not_out")?;
        // What the lead was told of its calls is asked about, not open.
        talk.round.take_if(|round| round.told.is_some());
        let (item, n) = match held {
            Some(held) => {
                let Ok(Called::New(n)) = talk.call(&held.from, &held.to, &held.intent) else {
                    self.desk_talk_restore(thread, before);
                    return Err("desk_talk_not_out");
                };
                talk.placed(&held.from, &held.intent, held.item);
                talk.more_at = Some(held.item);
                if held.from == lead {
                    talk.goes_out(&held.to, n, held.item);
                }
                // The held message is a call from now, which is how its bot
                // is handed it: as a call it may answer or call back on.
                let call = DeskCall {
                    to: held.to.clone(),
                    n,
                };
                self.desk_talk_mark_call(thread, held.item, Some(call));
                if let Err(code) = self.desk_talk_hand(thread, route, &held.to, held.item) {
                    self.desk_talk_mark_call(thread, held.item, None);
                    self.desk_talk_restore(thread, before);
                    return Err(code);
                }
                (0, Some(n))
            }
            None => {
                let words = super::ask::more_words(self.interface_language());
                let item = match self.desk_talk_place(
                    thread,
                    DeskThreadOpener::default(),
                    words,
                    None,
                    None,
                    (Vec::new(), Vec::new()),
                ) {
                    Ok(item) => item,
                    Err(code) => {
                        self.desk_talk_restore(thread, before);
                        return Err(code);
                    }
                };
                if let Some(talk) = self
                    .desk
                    .threads
                    .line_mut(thread)
                    .and_then(|line| line.talk.as_mut())
                {
                    talk.more_at = Some(item);
                }
                if let Err(code) = self.desk_talk_hand(thread, route, &to, item) {
                    if let Some(body) = self.desk.threads.body_mut(thread) {
                        body.conversation.items.retain(|one| one.id() != item);
                    }
                    self.desk_talk_restore(thread, before);
                    return Err(code);
                }
                (item, None)
            }
        };
        self.desk_ask_settled_by_more(thread, item);
        crate::diagnostic!(json!({
            "component": "desk",
            "kind": "desk.talk_more",
            "thread": thread,
            "call": n,
            "to": to,
        }));
        self.desk.threads.changed(thread);
        self.desk_talk_hand_all();
        self.desk_changed();
        Ok(thread)
    }

    /// Thread `thread`'s talk as it was before a `3번 더` that reached no one.
    fn desk_talk_restore(&mut self, thread: u64, before: ThreadTalk) {
        if let Some(line) = self.desk.threads.line_mut(thread) {
            line.talk = Some(before);
        }
    }

    /// The bot whose question waits in thread `line`: the one the question
    /// names, a guest or the room's bot that called, else the bot of the
    /// thread's own seat.
    pub(super) fn desk_asker(&self, line: &ThreadLine) -> Option<String> {
        let ask = line.ask.as_ref()?;
        Some(
            ask.by
                .clone()
                .unwrap_or_else(|| self.desk.bots.owner(line.seat_bot()).to_owned()),
        )
    }

    /// Message `item` of thread `thread` is call `call`, or no call.
    fn desk_talk_mark_call(&mut self, thread: u64, item: u64, call: Option<DeskCall>) {
        if let Some(body) = self.desk.threads.body_mut(thread)
            && let Some(DeskItem::User { call: own, .. }) = body
                .conversation
                .items
                .iter_mut()
                .find(|one| one.id() == item)
        {
            *own = call;
        }
    }

    /// A turn ended (PRD 3): a guest's reply joins the thread it takes part
    /// in as its bot's and ends the call it was on, and the lead's that
    /// called no one is its talk's conclusion once nothing of its calls is
    /// still to come to it, which today's result return carries back to the
    /// room's bot that called (`round.rs`). The room's bot that answers a
    /// call it took without calling back in that thread answers it in its
    /// room, unless the talk ran out and this was its last turn. A turn that
    /// called a bot, or asked the person once the count was used up,
    /// concludes nothing there (`desk_talk_kept_open`).
    pub(super) fn desk_talk_turn_ended(&mut self, thread: u64, reply: Option<u64>, talked: Talked) {
        let Some(line) = self.desk.threads.line(thread) else {
            return;
        };
        if line.asked.is_some() {
            // Its thread, the talk and the count are another device's, which
            // hears of the turn's end (`desk_asked_turn_ended`).
            return;
        }
        let me = self.desk.bots.owner(line.seat_bot()).to_owned();
        let room = line.is_conversation();
        let back = line.host.is_some_and(|host| talked.called.contains(&host));
        let on = (!talked.apart && !back)
            .then(|| self.desk_turn_call(thread, reply))
            .flatten();
        let (host, reply) = match line.host {
            Some(host) => (
                host,
                reply.and_then(|reply| self.desk_talk_copy_reply(thread, host, reply)),
            ),
            None => (thread, reply),
        };
        if !room {
            if host == thread {
                let called = talked.called.contains(&host);
                self.desk_lead_turn_ended(host, reply, talked.done, called);
            } else {
                self.desk_guest_turn_ended(host, &me, None, on, reply, talked.done);
            }
            return;
        }
        if !talked.done {
            return;
        }
        for (target, item) in talked.taken {
            let last = self.desk_talk_last_turn_ended(target, item);
            if !last && !talked.called.contains(&target) {
                self.desk_room_left_call(target, item);
            }
        }
    }

    /// The turn of bot `bot` of another device that answered `said` ended with
    /// `reply`: the talk reads it as it reads a turn of this machine's bots.
    pub(super) fn desk_away_turn_ended(
        &mut self,
        thread: u64,
        bot: &str,
        said: &crate::desk::thread_store::away::AwaySaid,
        reply: Option<u64>,
        done: bool,
    ) {
        let lead = self
            .desk
            .threads
            .line(thread)
            .is_some_and(|line| line.lead.as_deref() == Some(bot));
        if lead {
            self.desk_lead_turn_ended(thread, reply, done, said.called);
        } else {
            let on = self.desk_away_call(thread, bot, said);
            self.desk_guest_turn_ended(thread, bot, Some(said.item), on, reply, done);
        }
    }

    /// Question `question` of bot `bot` of another device, when that bot does
    /// not lead thread `thread`: only its lead asks the operator, so it
    /// stands as the bot's own words there, which the lead is told with the
    /// bot's answer, and waits at the bot's seat no more. Whether it was one.
    pub(super) fn desk_away_guest_asked(
        &mut self,
        thread: u64,
        bot: &str,
        question: &hide_peer_protocol::bots::Question,
    ) -> bool {
        let Some((line, body)) = self.desk.threads.parts_mut(thread) else {
            return false;
        };
        if line.guest_of(bot).is_none() {
            return false;
        }
        let Some(seat) = line.away_seat_mut(bot) else {
            return false;
        };
        let agent = seat
            .agent
            .as_deref()
            .and_then(crate::desk::AdapterId::named);
        let Some(agent) = agent else {
            return false;
        };
        let mut words = question.text.clone();
        for choice in &question.choices {
            words.push_str("\n- ");
            words.push_str(choice);
        }
        let item = body.conversation.next_id();
        let ended = (crate::model::DeskReplyState::Done, None);
        body.conversation.push(super::away::reply_of(
            item, bot, agent, &words, ended, false,
        ));
        seat.cards.push(crate::desk::thread_store::away::AwayCard {
            id: question.id.clone(),
            item,
            since_ms: crate::links::now_ms(),
            answer: None,
        });
        seat.question_left(item, None);
        self.desk.threads.changed(thread);
        self.desk_peers_wake();
        true
    }

    /// Message `said` of thread `line` as the core of bot `bot`'s device is
    /// handed it; none while the thread's words are away.
    pub(super) fn talk_said(
        &self,
        line: &ThreadLine,
        bot: &str,
        said: &crate::desk::thread_store::away::AwaySaid,
    ) -> Option<hide_peer_protocol::bots::Said> {
        use hide_peer_protocol::bots::{
            MAX_NAME_CHARS, MAX_PROMPT_BYTES, MAX_WORDS_BYTES, label, words,
        };
        let route = if line.lead.as_deref() == Some(bot) {
            Route::Lead
        } else {
            Route::Guest(crate::desk::thread_store::away::ELSEWHERE)
        };
        let hand = Hand {
            route,
            away: Some(said.since),
            again: said.lost.is_some(),
        };
        let handed = self.talk_handed(line.number, said.item, hand)?;
        let (_, there) = crate::desk::thread_store::away::away_parts(bot)?;
        Some(hide_peer_protocol::bots::Said {
            bot: there.to_owned(),
            thread: line.number,
            from: match &handed.author {
                DeskThreadOpener::Bot { id, name } => Some(hide_peer_protocol::bots::Speaker {
                    id: id.clone(),
                    name: label(name, MAX_NAME_CHARS),
                }),
                _ => None,
            },
            call: handed.call.as_ref().map(|call| call.n),
            text: words(&handed.text, MAX_WORDS_BYTES),
            prompt: words(&handed.prompt, MAX_PROMPT_BYTES),
        })
    }

    /// Bot `id` as a bot of another device in the same thread calls it:
    /// one of its own device by its id alone, one of this one with this
    /// device's id.
    fn desk_named_from_away(&self, id: &str) -> String {
        match crate::desk::thread_store::away::away_parts(id) {
            Some((_, bot)) => bot.to_owned(),
            None => format!("{id} --device {}", self.node.as_str()),
        }
    }

    /// Message `item` of thread `thread` never reached bot `bot` of another
    /// device, and why: a call's count goes back, the thread says so, and the
    /// bot that called is told, as a local guest's `seats_full` is.
    pub(super) fn desk_talk_returned(&mut self, thread: u64, bot: &str, item: u64, code: &str) {
        let Some((author, intent, call)) = self.desk.threads.body(thread).and_then(|body| {
            body.conversation.items.iter().find_map(|one| match one {
                DeskItem::User {
                    id,
                    author,
                    intent,
                    call,
                    ..
                } if *id == item => Some((author.clone(), intent.clone(), call.clone())),
                _ => None,
            })
        }) else {
            return;
        };
        if code == "seats_full" {
            self.push_notice(thread, DeskNotice::SeatsFull, None, Some(bot.to_owned()));
        } else {
            self.push_bot_refused(thread, bot, code);
        }
        let notice = self
            .desk
            .threads
            .body(thread)
            .and_then(|body| body.conversation.items.last())
            .map(DeskItem::id);
        if let (DeskThreadOpener::Bot { id: from, .. }, Some(_)) = (&author, &call) {
            let opened = self
                .desk
                .threads
                .line(thread)
                .and_then(|line| line.intent.clone());
            if let Some(talk) = self
                .desk
                .threads
                .line_mut(thread)
                .and_then(|line| line.talk.as_mut())
                && let Some(intent) = intent.or(opened)
            {
                talk.give_back(from, &intent);
            }
            let route = self
                .desk
                .threads
                .line(thread)
                .and_then(|line| self.talk_route(line, from).ok());
            let why = CallEnd::Nothing { why: code.into() };
            if !self.desk_call_ends(thread, item, Some(why))
                && let (Some(notice), Some(route)) = (notice, route)
            {
                let _ = self.desk_talk_hand(thread, route, from, notice);
            }
        }
        self.desk.threads.changed(thread);
        self.desk_talk_hand_all();
        self.desk_changed();
    }

    /// The room's turn that took item `item` of thread `thread` was that
    /// talk's last turn, handed the call its count stopped: it ends here,
    /// before or after a `3번 더`, and concludes nothing.
    fn desk_talk_last_turn_ended(&mut self, thread: u64, item: u64) -> bool {
        let Some(talk) = self
            .desk
            .threads
            .line_mut(thread)
            .and_then(|line| line.talk.as_mut())
            .filter(|talk| {
                talk.last_turn
                    && (talk.held.as_ref().is_some_and(|held| held.item == item)
                        || talk.more_at == Some(item))
            })
        else {
            return false;
        };
        talk.last_turn = false;
        self.desk.threads.line_changed(thread);
        true
    }

    /// Thread `thread`'s talk ends at item `item`, once, when bots called
    /// each other in it; its round is over with it.
    pub(super) fn desk_talk_conclude(&mut self, thread: u64, item: u64) {
        let Some(talk) = self
            .desk
            .threads
            .line_mut(thread)
            .and_then(|line| line.talk.as_mut())
            .filter(|talk| talk.open())
        else {
            return;
        };
        talk.round = None;
        talk.ended = Some(item);
        crate::diagnostic!(json!({
            "component": "desk",
            "kind": "desk.talk_ended",
            "thread": thread,
            "used": talk.used,
        }));
        self.desk.threads.line_changed(thread);
    }

    /// Guest seat `seat_line`'s reply `reply` joins thread `host` as its
    /// bot's reply, with its words, steps and files; its item there.
    fn desk_talk_copy_reply(&mut self, seat_line: u64, host: u64, reply: u64) -> Option<u64> {
        let bot = self.desk.threads.line(seat_line)?.lead.clone()?;
        let mut item = self
            .desk
            .threads
            .body(seat_line)?
            .conversation
            .items
            .iter()
            .find(|item| item.id() == reply)?
            .clone();
        let body = self.desk.threads.body_mut(host)?;
        let id = body.conversation.next_id();
        if let DeskItem::Reply {
            id: placed,
            bot: writer,
            ..
        } = &mut item
        {
            *placed = id;
            *writer = Some(bot);
        } else {
            return None;
        }
        body.conversation.push(item);
        self.desk.threads.changed(host);
        if let Some(line) = self.desk.threads.line_mut(seat_line) {
            line.copied = Some(ReplyCopy { reply, item: id });
            self.desk.threads.line_changed(seat_line);
        }
        Some(id)
    }

    /// Bot `bot` is deleted (PRD 5, 손님 봇을 지우거나 끔): it leaves every
    /// thread it takes part in.
    pub(super) fn desk_talk_bot_left(&mut self, bot: &str) {
        let hosts: Vec<u64> = self
            .desk
            .threads
            .lines()
            .filter(|line| {
                line.guest_of(bot).is_some()
                    || line.lead.as_deref() == Some(bot) && !line.is_guest_seat()
            })
            .map(|line| line.number)
            .collect();
        for host in hosts {
            self.desk_talk_left(host, bot);
        }
    }

    /// Bot `bot` leaves thread `host`: a guest's seat goes with a line in the
    /// thread that it left, the record kept, and its calls end; where it
    /// leads, the room's bot takes the thread's next message and its calls
    /// that are out, and a bot that called it from its conversation is told.
    /// The seat of a bot of another device is that device's to let go.
    pub(super) fn desk_talk_left(&mut self, host: u64, bot: &str) {
        let room = self.desk.threads.line(host).and_then(|line| {
            let led = line.lead.as_deref() == Some(bot);
            led.then(|| self.desk.bots.owner(line.bot.as_deref()).to_owned())
        });
        // The room's bot that takes the thread over answers its own calls no
        // more: as the bot that called, and as a guest, whose seat goes.
        let over = room.as_deref().unwrap_or(bot).to_owned();
        self.desk_calls_left(host, &over);
        let Some(line) = self.desk.threads.line_mut(host) else {
            return;
        };
        let guest = line.take_guest(bot).map(|guest| guest.seat_line());
        let doubled = room.and_then(|room| line.take_guest(&room)?.seat_line());
        let called = guest.is_none()
            && line.caller().is_some()
            && line.talk.as_ref().is_some_and(ThreadTalk::open);
        if guest.is_none() {
            // The thread goes back to its room's bot: the bot that left's
            // process and session go with it.
            line.lead = None;
            line.session = None;
            line.guide = None;
            // It was that bot who was called from the room, so nothing is
            // owed there any more: what it said stays, and the thread's talk
            // goes on in the thread.
            if line.in_room.take().is_some() {
                line.reporting = false;
            }
        }
        for left in line.away.iter_mut().filter(|left| left.id == bot) {
            left.seat = None;
        }
        match guest {
            Some(Some(seat_line)) => {
                let _ = self.desk_threads_leave(&[seat_line], super::seats::Close::BotDeleted);
            }
            Some(None) => {}
            None => {
                if let Some(seat) = self.desk.seats.of(host) {
                    if self
                        .desk
                        .seats
                        .get(seat)
                        .is_some_and(|held| held.turn.is_some())
                    {
                        self.order(super::Order::Seat(seat, super::SeatOrder::Cancel));
                    }
                    self.desk_seat_close(seat, super::seats::Close::BotDeleted);
                }
            }
        }
        if let Some(seat_line) = doubled {
            let _ = self.desk_threads_leave(&[seat_line], super::seats::Close::BotDeleted);
        }
        self.desk.threads.line_changed(host);
        self.push_notice(host, DeskNotice::GuestLeft, None, Some(bot.to_owned()));
        // What the bot that left was told of its calls, the room's bot is.
        self.desk_talk_retold(host);
        if called && !self.desk_talk_goes(host) {
            let left = self.desk.threads.body(host);
            let left = left.and_then(|body| body.conversation.items.last().map(DeskItem::id));
            if let (Some(left), Some(talk)) = (
                left,
                self.desk
                    .threads
                    .line_mut(host)
                    .and_then(|line| line.talk.as_mut()),
            ) {
                talk.for_room.push(left);
                self.desk_talk_conclude(host, left);
                // No reply of that bot's is its result any more.
                if let Some(line) = self.desk.threads.line_mut(host) {
                    line.reporting = false;
                }
            }
        }
    }

    /// What the person chose, when item `item` of thread `thread` answers
    /// Hide's question about lost work: a choice's place, or none for words
    /// of their own.
    pub(super) fn desk_lost_answer(&self, thread: u64, item: u64) -> Option<Option<u32>> {
        let body = self.desk.threads.body(thread)?;
        body.conversation.items.iter().find_map(|one| match one {
            DeskItem::Ask {
                answer: Some(answer),
                lost: Some(_),
                ..
            } if answer.message == item => Some(answer.choice),
            _ => None,
        })
    }
}

/// Bot `id` as `hide thread call` takes it from a seat of this machine: its
/// id, and its device when it is another's.
fn named_with_device(id: &str) -> String {
    match crate::desk::thread_store::away::away_parts(id) {
        Some((device, bot)) => format!("{bot} --device {device}"),
        None => id.to_owned(),
    }
}

/// What a bot is handed for one item of a thread.
pub(super) struct Handed {
    pub(super) author: DeskThreadOpener,
    pub(super) text: String,
    pub(super) call: Option<DeskCall>,
    pub(super) intent: Option<String>,
    pub(super) prompt: String,
}

/// What `hide thread call` answers the bot that made call `n` of `talk`.
/// `waiting` is how many calls it has out, which it hears of together.
fn call_answer(thread: u64, n: u32, talk: &ThreadTalk) -> Value {
    let round = talk.round.iter().flat_map(|round| &round.calls);
    let waiting = round.filter(|call| call.end.is_none()).count();
    json!({
        "thread": thread,
        "call": n,
        "total": talk.total,
        "left": talk.left(),
        "waiting": waiting,
    })
}

/// What a lead is told of its calls, with where its talk stands: its count
/// used up with a call held or none, or open again; and, `again`, that an
/// end of Hide cut the turn it was told in.
fn with_state(told: Handed, talk: &ThreadTalk, thread: u64, again: bool) -> Handed {
    let held = talk.held.as_ref().filter(|_| talk.last_turn);
    let note = if held.is_some() || talk.left() == 0 {
        let stopped = held.map_or("", |_| " One call could not go.");
        Some(format!(
            "The talk used its {} calls, so no bot can be called in this turn.{stopped} Answer with \
             what you have, or sum up the views in a few lines and ask the operator what to do with \
             `hide thread ask <question>{} --option <answer> --option <answer>`; they can add three \
             more calls from that question.",
            talk.total,
            thread_flag(thread, false),
        ))
    } else {
        open_again(talk)
    };
    let mut prompt = told.prompt;
    if let Some(note) = note {
        prompt = format!("{prompt}\n\n{note}");
    }
    if again {
        prompt = format!("[{CUT_HERE} You had what comes below: {LOOK_FIRST}]\n{prompt}");
    }
    Handed { prompt, ..told }
}

/// What reaches a bot a call wakes in a thread (PRD 3): who calls, where,
/// the count, the words and how to answer, in the core's words to every
/// agent alike. The thread's lead (`leads`) answers for the thread; any other
/// bot answers the lead.
fn call_prompt(
    (from_name, from, back): (&str, &str, &str),
    thread: u64,
    talk: &ThreadTalk,
    n: u32,
    body: &str,
    leads: bool,
) -> String {
    let expect = talk
        .expect
        .as_deref()
        .map(|expect| format!(" The talk ends when you have: {expect}."))
        .unwrap_or_default();
    let how = if leads {
        format!(
            "Answer in your reply. To ask {from_name} back, run `hide thread call {back} --body \
             <text> --intent <key>` and end your turn; a turn that calls no one ends the talk and \
             its words go back to whoever called."
        )
    } else {
        format!(
            "Answer in your reply, with all of your answer: it goes to {from_name}, who leads this \
             thread and answers for it. To ask {from_name} something first, run `hide thread call \
             {back} --body <text> --intent <key>` and end your turn. You call no other bot and ask \
             the operator nothing: say in your reply what you need of them."
        )
    };
    format!(
        "[{from_name} ({from}) calls you in thread #{thread}, call {n} of {total}]\n{body}\n\n\
         {how}{expect}",
        total = talk.total,
    )
}

/// What reaches the room's bot a call wakes in its conversation (PRD 3,
/// 화면 3): it speaks in that thread by a call of its own, or ends the talk
/// by answering the operator.
fn room_prompt(
    (from_name, from, back): (&str, &str, &str),
    thread: u64,
    n: u32,
    total: u32,
    body: &str,
) -> String {
    format!(
        "[{from_name} ({from}) calls you from thread #{thread}, call {n} of {total}]\n{body}\n\
         Answer in that thread with `hide thread call {back} --thread {thread} --body <text> \
         --intent <key>`, or end the talk by answering the operator without calling."
    )
}

/// What reaches a bot the person writes to with `@` in a thread (PRD 3).
fn person_prompt(thread: u64, room: bool, body: &str) -> String {
    if room {
        format!(
            "[The operator writes to you in thread #{thread}]\n{body}\n\
             Answer there with `hide thread call <bot> --thread {thread} --body <text> --intent \
             <key>` to the bot that leads it, or answer the operator here."
        )
    } else {
        format!("[The operator writes to you in thread #{thread}]\n{body}")
    }
}

/// What reaches the bot that made a talk's first call when its count ran
/// out (PRD 3, 4, 화면 5): one more turn that can only ask the person.
fn last_prompt(thread: u64, total: u32, room: bool, body: &str) -> String {
    let thread_flag = thread_flag(thread, room);
    format!(
        "[Thread #{thread}: the talk used its {total} calls without a conclusion; the last call \
         that could not go]\n{body}\n\n\
         Sum up both views in a few lines and ask the operator what to do with `hide thread ask \
         <question>{thread_flag} --option <answer> --option <answer>`. No bot can be called in \
         this turn."
    )
}

/// What reaches the bot that asked when the person pressed `3번 더` on its
/// question and no call was held (PRD 4): the count it may call within now.
fn more_prompt(thread: u64, talk: &ThreadTalk, room: bool) -> String {
    let thread_flag = thread_flag(thread, room);
    format!(
        "[Thread #{thread}: the operator pressed `3번 더` on your question]\n\
         {open} Go on with the talk: call a bot with `hide thread call <bot>{thread_flag} --body \
         <text> --intent <key>` and end your turn, or answer without calling to end the talk.",
        open = open_again(talk).unwrap_or_default(),
    )
}

/// `words` with what a bot woken by call `n` of a talk, or by another of
/// its items, is told about the count beyond the call's number (PRD 4), the
/// one place that says it: on the call that uses the last of the count, how to ask
/// the operator in that thread, whose question carries `3번 더`; after a
/// `3번 더` with calls left, that calls are open again, so the last turn's
/// note that none can be called stops in its session. None otherwise.
fn with_count_note(
    words: String,
    talk: &ThreadTalk,
    (thread, room): (u64, bool),
    n: Option<u32>,
) -> String {
    let note = if let Some(n) = n.filter(|n| *n >= talk.total) {
        Some(format!(
            "Call {n} of {total} is the last the count allows. To ask the operator what to do, \
             run `hide thread ask <question>{flag} --option <answer> --option <answer>`; they \
             can add three more calls from that question.",
            total = talk.total,
            flag = thread_flag(thread, room),
        ))
    } else {
        open_again(talk)
    };
    match note {
        Some(note) => format!("{words}\n\n{note}"),
        None => words,
    }
}

/// How the room's bot names thread `thread` from its conversation; a bot
/// in the thread's own seat needs nothing.
fn thread_flag(thread: u64, room: bool) -> String {
    if room {
        format!(" --thread {thread}")
    } else {
        String::new()
    }
}

/// The line that tells a bot woken after `3번 더` that calls are open again,
/// with the count left; none before any `3번 더` or once the count is used
/// up again.
fn open_again(talk: &ThreadTalk) -> Option<String> {
    (talk.more_at.is_some() && talk.left() > 0).then(|| {
        format!(
            "The operator added calls with `3번 더`: the earlier note that no bot can be called \
             no longer holds, and you may call again, {left} of {total} calls left.",
            left = talk.left(),
            total = talk.total,
        )
    })
}

impl Runtime {
    /// The person answered, as item `item` of thread `thread`, the question
    /// bot `asker` asked there (PRD bot-to-bot-talk 4): it goes back to that
    /// bot, the thread's guest or the room's bot that called.
    pub(super) fn desk_talk_answered(
        &mut self,
        thread: u64,
        asker: &str,
        item: u64,
    ) -> Result<(), &'static str> {
        if let Some(choice) = self.desk_lost_answer(thread, item) {
            if crate::desk::thread_store::away::is_away(asker) {
                self.desk_away_lost_answered(thread, asker, item, choice)?;
            } else {
                self.desk_cut_answered(thread, asker, item, choice)?;
            }
            // Left, its call gets no answer.
            if choice == Some(1) {
                let why = STOPPED.into();
                self.desk_call_over(thread, asker, CallEnd::Nothing { why });
                self.desk_changed();
            }
            return Ok(());
        }
        let line = self.desk.threads.line(thread).ok_or("thread_not_found")?;
        let route = self.talk_route(line, asker)?;
        self.desk_talk_hand(thread, route, asker, item)?;
        self.desk_talk_hand_all();
        Ok(())
    }
}

/// The question item `item` of `items` answers, and whether it was Hide's
/// about lost work.
fn answered_question(items: &[DeskItem], item: u64) -> Option<(&str, bool)> {
    items.iter().find_map(|one| match one {
        DeskItem::Ask {
            question,
            answer: Some(answer),
            lost,
            ..
        } if answer.message == item => Some((question.as_str(), lost.is_some())),
        _ => None,
    })
}

/// Whether thread `line`'s talk waits for its conclusion: bots called each
/// other in it and no turn ended it yet, so a reply of a turn that called a
/// bot, or a talk whose count ran out, returns nothing to the room (PRD 3).
pub(super) fn awaits_conclusion(line: &ThreadLine) -> bool {
    line.talk.as_ref().is_some_and(ThreadTalk::open)
}

/// Whether thread `line` owes a guest, the room's bot that called or its own
/// lead words it has not handed yet, so its words stay in memory until they
/// go.
pub(super) fn owes(line: &ThreadLine) -> bool {
    line.guests().any(|guest| !guest.owed.is_empty())
        || line.talk.as_ref().is_some_and(|talk| {
            !talk.for_room.is_empty()
                || talk.round.as_ref().is_some_and(|round| round.to_tell().is_some())
        })
        // A message to a bot of another device is worded from the thread as
        // it goes, and an ended turn's reply of a hidden seat from the seat.
        || line
            .away
            .iter()
            .filter_map(|bot| bot.seat.as_ref())
            .any(|seat| seat.said.iter().any(|said| !said.taken))
        || line.asked.as_ref().is_some_and(super::asked::owes)
}

#[cfg(test)]
pub(super) mod tests {
    use std::sync::mpsc::Receiver;

    use super::super::Report;
    use super::super::seat::{SeatReport, TurnOutcome};
    use super::super::tests::{opened_in, sent};
    use super::super::thread_call::tests::{call, started};
    use super::super::worker::Order;
    use super::*;
    use crate::desk::AdapterId;
    use crate::model::DeskThreadCommand;

    /// Hide Bot with bots `b1` (마케팅) and `b2` (개발) made, and no seat cap.
    pub(in crate::runtime::desk) fn bots(root: &std::path::Path) -> (Runtime, Receiver<Order>) {
        let (mut runtime, received) = started(root);
        runtime.desk.stored.settings.threads_cap = None;
        for name in ["마케팅", "개발"] {
            call(&mut runtime, json!({"bot_create": {"name": name}})).unwrap();
        }
        assert_eq!(runtime.desk.bots.list.bots[2].id, "b2");
        (runtime, received)
    }

    /// The process id a seat's calls come from, once its session opened.
    pub(in crate::runtime::desk) fn caller_in(runtime: &mut Runtime, seat: usize) -> String {
        crate::workspace_control::desk_caller_id(opened_in(runtime, seat, AdapterId::CLAUDE))
    }

    pub(in crate::runtime::desk) fn calling(
        bot: &str,
        body: &str,
        intent: &str,
        thread: Option<u64>,
    ) -> DeskThreadCommand {
        DeskThreadCommand::Call {
            device: None,
            bot: bot.into(),
            body: body.into(),
            intent: intent.into(),
            thread,
            expect: None,
        }
    }

    /// `hide thread call` as hided runs it.
    pub(in crate::runtime::desk) fn run(
        runtime: &mut Runtime,
        caller: &str,
        command: &DeskThreadCommand,
    ) -> Result<Value, String> {
        let device = runtime.node.as_str().to_owned();
        let prepared = runtime.desk_prepare_work(&device, caller, command)?()?;
        runtime
            .desk_apply_work(&device, caller, command, prepared)
            .map(|(value, _)| value)
    }

    /// Seat `seat`'s turn `tag` says `text`, if any, and ends done.
    pub(in crate::runtime::desk) fn said(runtime: &mut Runtime, seat: usize, tag: u64, text: &str) {
        if !text.is_empty() {
            runtime.desk_report(Report::Seat(
                seat,
                SeatReport::Text {
                    tag,
                    text: text.into(),
                },
            ));
        }
        runtime.desk_report(Report::Seat(
            seat,
            SeatReport::TurnEnded {
                tag,
                outcome: TurnOutcome::Done,
            },
        ));
    }

    pub(in crate::runtime::desk) fn talk(runtime: &Runtime, thread: u64) -> ThreadTalk {
        runtime
            .desk
            .threads
            .line(thread)
            .and_then(|line| line.talk.clone())
            .expect("its talk")
    }

    /// The room's turn for a person's message, and the process it calls from.
    pub(in crate::runtime::desk) fn room_turn(
        runtime: &mut Runtime,
        received: &Receiver<Order>,
        text: &str,
    ) -> (super::super::seat::Send, usize, String) {
        call(
            runtime,
            json!({"send": {"text": text, "source": "conversation"}}),
        )
        .unwrap();
        let room = sent(received);
        let seat = runtime.desk.seats.of(room.thread).expect("the room's seat");
        let caller = caller_in(runtime, seat);
        (room, seat, caller)
    }

    /// A count of 1: the room's bot calls 마케팅, whose call back runs it
    /// out, so the held call goes to the room and its last turn asks the
    /// person; that turn has ended. The thread, the room's seat, the room's
    /// process and its conversation.
    fn out_to_the_room(
        runtime: &mut Runtime,
        received: &Receiver<Order>,
    ) -> (u64, usize, String, u64) {
        runtime.desk.bots.list.bots[0].talk_limit = Some(1);
        let (room, room_seat, caller) = room_turn(runtime, received, "공지 맞춰 줘");
        let opened = run(runtime, &caller, &calling("b1", "공지 한 줄", "note", None)).unwrap();
        let thread = opened["thread"].as_u64().unwrap();
        said(runtime, room_seat, room.tag, "");
        let work = sent(received);
        let seat = runtime.desk.seats.of(thread).unwrap();
        let lead = caller_in(runtime, seat);
        assert_eq!(
            run(
                runtime,
                &lead,
                &calling("hide", "누구 보라고 쓰는 공지예요?", "back", None)
            ),
            Err("desk_talk_used_up".into())
        );
        let out = talk(runtime, thread);
        assert_eq!(out.held.as_ref().map(|held| held.to.as_str()), Some("hide"));
        // The refusal reaches the screens' row at once (verify, screen node):
        // its count out and its held call, with nothing else composing it.
        let section = runtime.snapshot.desk_threads.as_deref().unwrap();
        let shown = section
            .rows
            .iter()
            .chain(&section.live_rows)
            .find(|row| row.number == thread)
            .and_then(|row| row.talk.clone())
            .expect("its talk on its row");
        assert!(shown.out && shown.held.is_some(), "{shown:?}");
        said(runtime, seat, work.tag, "");
        assert!(!runtime.tick_desk_results(u64::MAX));
        let last = sent(received);
        assert_eq!(last.thread, room.thread);
        assert!(last.text.contains("used its 1 calls"), "{}", last.text);
        let device = runtime.node.as_str().to_owned();
        runtime
            .desk_thread_ask_in(
                &device,
                &caller,
                (
                    "누구 보라고 쓸까요?",
                    &["기존 사용자".into(), "새 사용자".into()],
                ),
                None,
                Some(thread),
                false,
            )
            .unwrap();
        said(runtime, room_seat, last.tag, "");
        (thread, room_seat, caller, room.thread)
    }

    /// Review round 1 (#1, #2, #6): with an odd count the held call is the
    /// room's own; a room turn that took no call of the thread calls in it
    /// no one; `3번 더` hands the held call to the room again, and the
    /// room's answer that calls no one ends the talk.
    #[test]
    fn an_odd_count_s_three_more_reaches_the_room_again_and_its_answer_ends_the_talk() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = bots(root.path());
        let (thread, room_seat, caller, room) = out_to_the_room(&mut runtime, &received);
        let line = runtime.desk.threads.line(thread).unwrap();
        assert!(more_stands(line) && line.talk.as_ref().unwrap().ended.is_none());
        let crate::workspace_control::Caller::Desk { grant } =
            crate::workspace_control::Caller::parse(&caller)
        else {
            panic!("a seat's caller");
        };
        let own = runtime.desk_next_tag();
        runtime.desk_report(Report::Seat(
            room_seat,
            SeatReport::OwnTurn {
                grant,
                tag: own,
                adapter: AdapterId::CLAUDE,
                line: 1,
            },
        ));
        assert_eq!(
            run(
                &mut runtime,
                &caller,
                &calling("b1", "다시 해 줘", "own", Some(thread))
            ),
            Err("desk_talk_none".into())
        );
        said(&mut runtime, room_seat, own, "");
        call(&mut runtime, json!({"talk_more": {"thread": thread}})).unwrap();
        assert_eq!(talk(&runtime, thread).total, 4);
        assert!(!runtime.tick_desk_results(u64::MAX));
        let again = sent(&received);
        assert_eq!(again.thread, room);
        assert!(
            again.text.contains("누구 보라고 쓰는 공지예요?"),
            "{}",
            again.text
        );
        said(&mut runtime, room_seat, again.tag, "기존 사용자용이에요.");
        assert!(talk(&runtime, thread).ended.is_some());
    }

    /// A bot another bot called is cut by an end of Hide, as the thread's
    /// lead the room's bot called and as a guest its lead called: the
    /// question stands in that thread, under a guest's own name.
    /// `이어서 시키기` hands it the same call within the count it had, whose
    /// reply ends the talk, or answers the lead that called; `그만하기` hands
    /// it nothing, and tells the lead that called it. Either way the thread
    /// comes to rest, waiting for no one, as with a bot of another device.
    #[test]
    fn a_called_bot_s_cut_turn_is_asked_about_in_its_thread_and_goes_on_as_that_call() {
        use crate::model::DeskThreadState;
        for (guest, go_on) in [(false, true), (false, false), (true, true), (true, false)] {
            let root = tempfile::tempdir().unwrap();
            let (mut runtime, received) = bots(root.path());
            let thread = if guest {
                call(&mut runtime, json!({"send": {"text": "공지 맞춰 줘"}})).unwrap();
                let post = sent(&received);
                let seat = runtime.desk.seats.of(post.thread).unwrap();
                let lead = caller_in(&mut runtime, seat);
                let calls = calling("b1", "공지 한 줄", "note", None);
                run(&mut runtime, &lead, &calls).unwrap();
                said(&mut runtime, seat, post.tag, "");
                post.thread
            } else {
                let (room, seat, caller) = room_turn(&mut runtime, &received, "공지 맞춰 줘");
                let calls = calling("b1", "공지 한 줄", "note", None);
                let opened = run(&mut runtime, &caller, &calls).unwrap();
                said(&mut runtime, seat, room.tag, "");
                opened["thread"].as_u64().unwrap()
            };
            let work = sent(&received);
            assert_eq!(work.thread != thread, guest);
            let seat = runtime.desk.seats.of(work.thread).unwrap();
            caller_in(&mut runtime, seat);

            drop((runtime, received));
            let (mut runtime, received) = started(root.path());
            let asks = runtime.snapshot.desk_threads.as_deref().unwrap();
            let [ask] = &asks.asks[..] else {
                panic!("one question: {:?}", asks.asks);
            };
            assert!(ask.lost.is_some());
            assert_eq!((ask.thread, ask.asker.as_deref()), (thread, Some("b1")));
            let row = |runtime: &Runtime| {
                let section = runtime.snapshot.desk_threads.as_deref().unwrap();
                let mut rows = section.rows.iter().chain(&section.live_rows);
                rows.find(|row| row.number == thread).cloned().unwrap()
            };
            assert_eq!(row(&runtime).state, DeskThreadState::Asking);
            let page = call(&mut runtime, json!({"read": {"thread": thread}})).unwrap();
            let card = page["items"]
                .as_array()
                .unwrap()
                .iter()
                .find(|item| item["kind"] == "ask")
                .unwrap()
                .clone();
            let text = card["choices"][usize::from(!go_on)].clone();
            let press = json!({"thread": thread, "text": text, "ask": card["id"], "way": "choice"});
            call(&mut runtime, json!({"send": press})).unwrap();
            if go_on {
                let again = sent(&received);
                assert_eq!(again.thread, work.thread);
                assert!(
                    again.text.contains(LOOK_FIRST) && again.text.contains("공지 한 줄"),
                    "{}",
                    again.text
                );
                let seat = runtime.desk.seats.of(again.thread).unwrap();
                caller_in(&mut runtime, seat);
                said(&mut runtime, seat, again.tag, "한 줄로 줄였어요.");
                assert_eq!(talk(&runtime, thread).used, 1, "the call it was");
            }
            if guest {
                runtime.desk_dispatch();
                let told = sent(&received);
                assert_eq!(told.thread, thread);
                let words = ["the operator stopped it", "한 줄로 줄였어요."][usize::from(go_on)];
                assert!(told.text.contains(words), "{}", told.text);
                let seat = runtime.desk.seats.of(thread).unwrap();
                caller_in(&mut runtime, seat);
                said(&mut runtime, seat, told.tag, "공지는 한 줄이에요.");
            }
            assert_eq!(talk(&runtime, thread).ended.is_some(), guest || go_on);
            let sends = received.try_iter().filter(|order| {
                matches!(
                    order,
                    Order::Seat(_, super::super::seat::SeatOrder::Send(_))
                )
            });
            assert_eq!(sends.count(), 0);
            let row = row(&runtime);
            assert_eq!(row.state, DeskThreadState::Done, "{row:?}");
            let taking = row.participants.iter();
            assert!(
                taking.clone().all(|one| one.state == DeskThreadState::Done),
                "no one reads at work: {:?}",
                row.participants
            );
        }
    }

    /// A guest at work goes on in its room when Hide starts again: its card
    /// stands in the thread it takes part in, the answer given there reaches
    /// its agent, and its reply comes into that thread under its name.
    #[test]
    fn a_guest_in_a_room_goes_on_with_its_card_in_its_thread() {
        use super::super::take_over::tests::{Beside, answers, asks, ended, room_at_work, words};
        use super::super::tests::{ask_permission, claude_options, event, permission_with};
        use crate::model::DeskApprovalState;
        use hide_holder_protocol::room::Side;
        let root = super::super::test_room::state_folder();
        let (mut runtime, received) = bots(root.path());
        call(
            &mut runtime,
            json!({"send": {"text": "1.6 변경 내역 정리해 줘"}}),
        )
        .unwrap();
        let post = sent(&received);
        let thread = post.thread;
        let lead = runtime.desk.seats.of(thread).unwrap();
        said(&mut runtime, lead, post.tag, "정리했어요.");
        call(
            &mut runtime,
            json!({"send": {"thread": thread, "text": "공지용 한 줄로", "to": ["b1"]}}),
        )
        .unwrap();
        runtime.desk_dispatch();
        let work = sent(&received);
        assert_ne!(work.thread, thread, "the guest's own seat line");
        let guest = runtime.desk.seats.of(work.thread).unwrap();
        ask_permission(&mut runtime);
        let grant = opened_in(&mut runtime, guest, AdapterId::CLAUDE);
        let state = root.path().join("state");
        let at = ("r1", work.thread);
        let (room, prompt) = room_at_work(&runtime, &state, at, &[], &work.text);
        room.say(Side::Program, &asks(7, "touch notes.md"));
        let request = permission_with(grant, "touch notes.md", claude_options());
        runtime.desk_report(Report::Seat(guest, request));
        drop((runtime, received));

        let (runtime, received) = started(root.path());
        let runtime = std::sync::Arc::new(std::sync::Mutex::new(runtime));
        let items = || {
            let mut runtime = runtime.lock().unwrap();
            let loaded = runtime.load_for_call(Some(thread));
            let body = runtime.desk.threads.body(thread).expect("its words");
            let items = body.conversation.items.clone();
            runtime.desk_thread_end_call(loaded);
            items
        };
        let card = || {
            let cards = items().into_iter().filter_map(|item| match item {
                DeskItem::Approval { id, state, .. } => Some((id, state)),
                _ => None,
            });
            cards.collect::<Vec<_>>()
        };
        let beside = Beside::start(&runtime, &state);
        beside.read(&received);
        let [(id, DeskApprovalState::Waiting)] = card()[..] else {
            panic!("{:?}", card());
        };
        let press = json!({"thread": thread, "id": id, "option": "allow-once"});
        assert!(event(&mut runtime.lock().unwrap(), "desk_approval", press));
        beside.pump(&received);
        assert_eq!(room.wait_heard(None, 1), [answers(7, "allow-once")]);
        assert_eq!(card(), [(id, DeskApprovalState::Allowed)]);
        room.say(Side::Program, &words("한 줄이에요."));
        room.say(Side::Program, &ended(prompt));
        beside.wait(&received, "the guest's turn to end", |runtime| {
            let line = runtime.desk.threads.line(work.thread).unwrap();
            line.turn.is_none()
        });
        let replied = items().into_iter().any(|item| {
            matches!(item, DeskItem::Reply { bot: Some(bot), text, .. }
                if bot == "b1" && text == "한 줄이에요.")
        });
        assert!(replied, "{:?}", items());
    }

    /// Review round 1 (#3, #4, #5): while its lead rests, a thread waits as
    /// its guest waits for a seat; the guest's card stands in the thread,
    /// answered there; ■ in the thread stops its guest too.
    #[test]
    fn a_guest_s_wait_card_and_stop_are_its_thread_s() {
        use crate::model::{DeskApprovalState, DeskThreadState};
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = bots(root.path());
        runtime.desk.stored.settings.threads_cap = Some(1);
        call(
            &mut runtime,
            json!({"send": {"text": "1.6 변경 내역 정리해 줘"}}),
        )
        .unwrap();
        let post = sent(&received);
        let thread = post.thread;
        let seat = runtime.desk.seats.of(thread).unwrap();
        said(&mut runtime, seat, post.tag, "정리했어요.");
        call(&mut runtime, json!({"send": {"text": "다른 일 봐 줘"}})).unwrap();
        let other = sent(&received);
        assert_ne!(other.thread, thread);
        call(
            &mut runtime,
            json!({"send": {"thread": thread, "text": "공지용 한 줄로", "to": ["b1"]}}),
        )
        .unwrap();
        runtime.desk_dispatch();
        let seat_line = runtime
            .desk
            .threads
            .line(thread)
            .unwrap()
            .guest
            .as_ref()
            .unwrap()
            .line;
        assert!(
            runtime.desk.seats.of(seat_line).is_none(),
            "the guest waits for the one seat"
        );
        let state = |runtime: &mut Runtime| {
            runtime.compose_desk_threads();
            let section = runtime.snapshot.desk_threads.as_deref().unwrap();
            section
                .rows
                .iter()
                .chain(&section.live_rows)
                .find(|row| row.number == thread)
                .map(|row| row.state)
        };
        assert_eq!(state(&mut runtime), Some(DeskThreadState::Waiting));
        let other_seat = runtime.desk.seats.of(other.thread).unwrap();
        said(&mut runtime, other_seat, other.tag, "봤어요.");
        runtime.desk_dispatch();
        let work = sent(&received);
        assert_eq!(work.thread, seat_line);
        let guest_seat = runtime.desk.seats.of(seat_line).unwrap();
        super::super::tests::ask_permission(&mut runtime);
        let grant = opened_in(&mut runtime, guest_seat, AdapterId::CLAUDE);
        runtime.desk_report(Report::Seat(
            guest_seat,
            super::super::tests::permission_with(
                grant,
                "touch notes.md",
                super::super::tests::claude_options(),
            ),
        ));
        let card = |runtime: &Runtime, number: u64| {
            runtime
                .test_thread_items(number)
                .unwrap()
                .iter()
                .find_map(|item| match item {
                    DeskItem::Approval { id, state, .. } => Some((*id, *state)),
                    _ => None,
                })
        };
        assert_eq!(card(&runtime, seat_line), None);
        let (id, waiting) = card(&runtime, thread).expect("the guest's card in its thread");
        assert_eq!(waiting, DeskApprovalState::Waiting);
        runtime.compose_desk_threads();
        let cards: Vec<_> = runtime
            .snapshot
            .desk_threads
            .as_deref()
            .unwrap()
            .asks
            .iter()
            .filter(|ask| matches!(ask.ask, crate::model::DeskThreadAskKind::Approval { .. }))
            .map(|ask| (ask.thread, ask.in_thread))
            .collect();
        assert_eq!(
            cards,
            [(seat_line, Some(thread))],
            "one 내 차례 line, in the thread"
        );
        // The dot and the count of the room's bot say that line, and the
        // thread's own mark is the turn to take.
        let section = runtime.snapshot.desk_threads.as_deref().unwrap();
        let bot = section.bots.iter().find(|bot| bot.bot == "hide").unwrap();
        assert_eq!((bot.turn, bot.counts.asking), (true, 1));
        assert_eq!(section.asking, [thread], "by the thread's own number");
        assert!(!section.reads.contains(&thread));
        let row = section.rows.iter().find(|row| row.number == thread);
        assert_eq!(
            row.map(|row| (row.mark, row.mark_read)),
            Some((crate::agent_state::RowMark::Turn, false))
        );
        // Its lead's own question, read or not, puts the thread in no second
        // group and counts it no second time.
        for read in [true, false] {
            let line = runtime.desk.threads.line_mut(thread).unwrap();
            let reply = line.last_reply.unwrap();
            line.seen = if read { reply } else { 0 };
            line.verdict = Some(crate::desk::thread_store::ThreadVerdict {
                reply,
                line: "Which build?".into(),
                question: true,
                end: None,
                ids: Vec::new(),
            });
            runtime.compose_desk_threads();
            let section = runtime.snapshot.desk_threads.as_deref().unwrap();
            assert_eq!(section.asking, [thread]);
            assert_eq!(section.counts.asking, 1);
            assert!(section.resting.is_empty() && !section.reads.contains(&thread));
        }
        runtime.desk.threads.line_mut(thread).unwrap().verdict = None;
        assert!(super::super::tests::event(
            &mut runtime,
            "desk_approval",
            json!({"thread": thread, "id": id, "option": "allow-once"})
        ));
        assert_eq!(
            card(&runtime, thread),
            Some((id, DeskApprovalState::Allowed))
        );
        // A second card closed by ■ moves and saves the thread showing it
        // (review round 2).
        runtime.desk_report(Report::Seat(
            guest_seat,
            super::super::tests::permission_with(
                grant,
                "touch more.md",
                super::super::tests::claude_options(),
            ),
        ));
        let second = runtime
            .test_thread_items(thread)
            .unwrap()
            .iter()
            .rev()
            .find_map(|item| match item {
                DeskItem::Approval { id, .. } => Some(*id),
                _ => None,
            })
            .unwrap();
        assert_ne!(second, id);
        let rev = runtime.desk.threads.rev(thread);
        let _ = received.try_iter().count();
        super::super::tests::stop(&mut runtime, Some(thread));
        assert!(runtime.desk.threads.rev(thread) > rev);
        assert!(
            runtime
                .test_thread_items(thread)
                .unwrap()
                .iter()
                .any(|item| matches!(
                    item,
                    DeskItem::Approval { id, state: DeskApprovalState::Closed, .. } if *id == second
                ))
        );
        assert!(received.try_iter().any(|order| matches!(
            order,
            Order::Seat(stopped, super::super::seat::SeatOrder::Cancel) if stopped == guest_seat
        )));
    }

    /// Review round 1 (#7): the person's answer to the room bot's last
    /// question goes back to it in the same talk, whose count stays.
    #[test]
    fn the_person_s_answer_to_the_room_bot_s_question_goes_on_in_its_talk() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = bots(root.path());
        let (thread, room_seat, caller, room) = out_to_the_room(&mut runtime, &received);
        let before = talk(&runtime, thread);
        call(
            &mut runtime,
            json!({"send": {"thread": thread, "text": "기존 사용자요"}}),
        )
        .unwrap();
        let after = talk(&runtime, thread);
        assert_eq!(
            (after.start, after.used, after.total),
            (before.start, before.used, before.total)
        );
        assert!(!runtime.tick_desk_results(u64::MAX));
        let answered = sent(&received);
        assert_eq!(answered.thread, room);
        assert!(answered.text.contains("기존 사용자요"), "{}", answered.text);
        assert_eq!(
            run(
                &mut runtime,
                &caller,
                &calling("b1", "기존 사용자용으로", "go", Some(thread))
            ),
            Err("desk_talk_used_up".into())
        );
        said(&mut runtime, room_seat, answered.tag, "");
    }

    /// PRD bot-to-bot-talk 3, 화면 3: the room's bot calls 마케팅 from its
    /// conversation, which opens a thread in its room that 마케팅 leads,
    /// counted once however often the same call is sent; 마케팅's reply that
    /// calls no one ends the talk, and today's result return carries it to
    /// the room.
    #[test]
    fn a_room_call_opens_a_thread_its_bot_leads_counts_once_and_its_conclusion_returns() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = bots(root.path());
        let (room, room_seat, caller) = room_turn(&mut runtime, &received, "1.6 공지 맞춰 줘");
        let note = calling("b1", "1.6 공지 문구 한 줄 써 줘", "note", None);
        let first = run(&mut runtime, &caller, &note).unwrap();
        let thread = first["thread"].as_u64().unwrap();
        assert_eq!(
            (first["call"].as_u64(), first["total"].as_u64()),
            (Some(1), Some(6))
        );
        assert_eq!(
            run(&mut runtime, &caller, &note).unwrap()["thread"],
            first["thread"]
        );
        let line = runtime.desk.threads.line(thread).unwrap();
        assert_eq!(
            (line.bot.as_deref(), line.lead.as_deref()),
            (None, Some("b1"))
        );
        assert_eq!(line.caller(), Some("hide"));
        assert_eq!(talk(&runtime, thread).used, 1);
        said(&mut runtime, room_seat, room.tag, "마케팅에게 물어볼게요.");
        let work = sent(&received);
        assert_eq!(work.thread, thread);
        assert!(work.text.contains("calls you in thread"), "{}", work.text);
        let seat = runtime.desk.seats.of(thread).unwrap();
        said(
            &mut runtime,
            seat,
            work.tag,
            "봇이 봇을 부르고, 받아쓰기는 두 배.",
        );
        assert!(talk(&runtime, thread).ended.is_some());
        assert!(runtime.tick_desk_results(u64::MAX));
        let back = sent(&received);
        assert_eq!(back.thread, room.thread);
        assert!(
            back.text.contains(&format!("[Result #{thread}]")),
            "{}",
            back.text
        );
    }

    /// PRD 3, 4, 화면 3 and 5: the lead calls the room's bot back, which
    /// reaches its conversation as a call, no result; the room's answer in
    /// the thread meets a used-up count, so it is held and the room's bot
    /// gets one last turn that asks the person in the thread; `3번 더` adds
    /// three, sends the held call and closes the question, with no turn of
    /// the bot that asked.
    #[test]
    fn a_call_back_reaches_the_room_and_a_used_up_count_leaves_only_the_ask_with_three_more() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = bots(root.path());
        runtime.desk.bots.list.bots[0].talk_limit = Some(2);
        let (room, room_seat, caller) = room_turn(&mut runtime, &received, "공지 맞춰 줘");
        let opened = run(
            &mut runtime,
            &caller,
            &calling("b1", "공지 한 줄", "note", None),
        )
        .unwrap();
        let thread = opened["thread"].as_u64().unwrap();
        said(&mut runtime, room_seat, room.tag, "");
        let work = sent(&received);
        let seat = runtime.desk.seats.of(thread).unwrap();
        let lead = caller_in(&mut runtime, seat);
        let back = run(
            &mut runtime,
            &lead,
            &calling("hide", "①과 ② 중 어느 쪽?", "ask-hide", None),
        )
        .unwrap();
        assert_eq!(back["call"].as_u64(), Some(2));
        said(&mut runtime, seat, work.tag, "");
        assert!(talk(&runtime, thread).ended.is_none());
        assert!(!runtime.tick_desk_results(u64::MAX));
        let asked = sent(&received);
        assert_eq!(asked.thread, room.thread);
        assert!(
            asked
                .text
                .contains(&format!("calls you from thread #{thread}")),
            "{}",
            asked.text
        );
        assert!(!asked.text.contains("[Result"), "{}", asked.text);
        let refused = run(
            &mut runtime,
            &caller,
            &calling("b1", "①로 가되 짧게", "answer", Some(thread)),
        );
        assert_eq!(refused, Err("desk_talk_used_up".into()));
        let out = talk(&runtime, thread);
        assert!(out.out() && out.last_turn);
        assert_eq!(out.starter.as_deref(), Some("hide"));
        let held = out.held.as_ref().unwrap().item;
        said(&mut runtime, room_seat, asked.tag, "");
        let last = sent(&received);
        assert_eq!(last.thread, room.thread);
        assert!(last.text.contains("used its 2 calls"), "{}", last.text);
        let device = runtime.node.as_str().to_owned();
        runtime
            .desk_thread_ask_in(
                &device,
                &caller,
                ("어느 쪽으로 낼까요?", &["①".into(), "②".into()]),
                None,
                Some(thread),
                false,
            )
            .unwrap();
        let line = runtime.desk.threads.line(thread).unwrap();
        assert!(more_stands(line));
        assert_eq!(
            line.ask.as_ref().and_then(|ask| ask.by.as_deref()),
            Some("hide")
        );
        runtime.compose_desk_threads();
        let asks = &runtime.snapshot.desk_threads.as_deref().unwrap().asks;
        let ask = asks
            .iter()
            .find(|ask| ask.thread == thread)
            .expect("its 내 차례 line");
        assert!(ask.more);
        assert_eq!(ask.asker.as_deref(), Some("hide"));
        call(&mut runtime, json!({"talk_more": {"thread": thread}})).unwrap();
        // The press came while the room's last turn still ran (seen live):
        // its end concludes nothing.
        said(&mut runtime, room_seat, last.tag, "");
        let more = talk(&runtime, thread);
        assert!(more.ended.is_none() && !more.last_turn);
        assert_eq!((more.used, more.total, more.held.is_none()), (3, 5, true));
        assert!(runtime.desk.threads.line(thread).unwrap().ask.is_none());
        let items = runtime.test_thread_items(thread).unwrap();
        assert!(items.iter().any(|item| matches!(
            item,
            DeskItem::User { id, call: Some(call), .. } if *id == held && call.n == 3 && call.to == "b1"
        )));
        runtime.desk_dispatch();
        let again = sent(&received);
        assert_eq!(again.thread, thread);
        assert!(again.text.contains("①로 가되 짧게"), "{}", again.text);
        // Handed as a call (review round 2): its lead's reply that calls no
        // one concludes the talk.
        assert!(again.text.contains("calls you in thread"), "{}", again.text);
        assert_eq!(
            call(&mut runtime, json!({"talk_more": {"thread": thread}})),
            Err("desk_talk_not_out".into())
        );
        // Verify finding 1 (talk-fixes): the lead calls the room's bot back
        // within the three more, and the room's bot, whose last turn was
        // told no bot can be called, is told calls are open again and calls.
        let lead_seat = runtime.desk.seats.of(thread).unwrap();
        let back = run(
            &mut runtime,
            &lead,
            &calling("hide", "②도 볼까요?", "ask-hide-again", None),
        )
        .unwrap();
        assert_eq!(back["call"].as_u64(), Some(4));
        said(&mut runtime, lead_seat, again.tag, "");
        assert!(!runtime.tick_desk_results(u64::MAX));
        let woken = sent(&received);
        assert_eq!(woken.thread, room.thread);
        assert!(woken.text.contains("call 4 of 5"), "{}", woken.text);
        assert!(
            woken.text.contains("no longer holds")
                && woken.text.contains("you may call again, 1 of 5 calls left"),
            "{}",
            woken.text
        );
        let last = run(
            &mut runtime,
            &caller,
            &calling("b1", "①로, 짧게", "answer-again", Some(thread)),
        )
        .unwrap();
        assert_eq!(last["call"].as_u64(), Some(5));
        said(&mut runtime, room_seat, woken.tag, "");
        runtime.desk_dispatch();
        let fifth = sent(&received);
        assert_eq!(fifth.thread, thread);
        // The count is used up again: no bot is told calls are open.
        assert!(!fifth.text.contains("no longer holds"), "{}", fifth.text);
        said(&mut runtime, lead_seat, fifth.tag, "①로 짧게 썼어요.");
        assert!(talk(&runtime, thread).ended.is_some());
    }

    /// Verify finding 2 (talk-fixes): the call that uses the last of the
    /// count wakes the room's bot, which asks at once without trying
    /// another call. Nothing is held, yet its question carries `3번 더` and
    /// its asking turn ends no talk; the press adds three, answers the card
    /// and wakes the bot that asked, told it may call again, and it calls.
    #[test]
    fn a_used_up_talk_s_question_with_no_call_held_carries_three_more_that_lets_the_room_call() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = bots(root.path());
        runtime.desk.bots.list.bots[0].talk_limit = Some(2);
        let (room, room_seat, caller) = room_turn(&mut runtime, &received, "공지 맞춰 줘");
        let opened = run(
            &mut runtime,
            &caller,
            &calling("b1", "공지 한 줄", "note", None),
        )
        .unwrap();
        let thread = opened["thread"].as_u64().unwrap();
        said(&mut runtime, room_seat, room.tag, "");
        let work = sent(&received);
        let seat = runtime.desk.seats.of(thread).unwrap();
        let lead = caller_in(&mut runtime, seat);
        run(
            &mut runtime,
            &lead,
            &calling("hide", "①과 ② 중 어느 쪽?", "ask-hide", None),
        )
        .unwrap();
        said(&mut runtime, seat, work.tag, "");
        assert!(!runtime.tick_desk_results(u64::MAX));
        let asked = sent(&received);
        assert!(asked.text.contains("call 2 of 2"), "{}", asked.text);
        // Verify finding 2 (ask-thread): the last call names the thread's
        // question, so a room's bot told nothing more asks there, where its
        // card carries `3번 더`, never in its own conversation.
        assert!(
            asked.text.contains(&format!(
                "`hide thread ask <question> --thread {thread} --option"
            )),
            "{}",
            asked.text
        );
        let device = runtime.node.as_str().to_owned();
        runtime
            .desk_thread_ask_in(
                &device,
                &caller,
                ("어느 쪽으로 낼까요?", &["①".into(), "②".into()]),
                None,
                Some(thread),
                false,
            )
            .unwrap();
        said(&mut runtime, room_seat, asked.tag, "");
        let out = talk(&runtime, thread);
        assert!(out.out() && out.held.is_none() && !out.last_turn);
        assert!(out.ended.is_none(), "the asking turn concluded the talk");
        assert!(more_stands(runtime.desk.threads.line(thread).unwrap()));
        runtime.compose_desk_threads();
        let asks = &runtime.snapshot.desk_threads.as_deref().unwrap().asks;
        assert!(asks.iter().any(|ask| ask.thread == thread && ask.more));
        call(&mut runtime, json!({"talk_more": {"thread": thread}})).unwrap();
        let more = talk(&runtime, thread);
        assert_eq!((more.used, more.total), (2, 5));
        assert!(runtime.desk.threads.line(thread).unwrap().ask.is_none());
        runtime.desk_dispatch();
        let pressed = sent(&received);
        assert_eq!(pressed.thread, room.thread);
        assert!(
            pressed.text.contains("pressed `3번 더`")
                && pressed
                    .text
                    .contains("you may call again, 3 of 5 calls left")
                && pressed.text.contains(&format!("--thread {thread}")),
            "{}",
            pressed.text
        );
        let again = run(
            &mut runtime,
            &caller,
            &calling("b1", "①로 가되 짧게", "answer", Some(thread)),
        )
        .unwrap();
        assert_eq!(again["call"].as_u64(), Some(3));
        assert_eq!(
            call(&mut runtime, json!({"talk_more": {"thread": thread}})),
            Err("desk_talk_not_out".into())
        );
    }

    /// Verify finding 1 (ask-thread): the room's bot that the last call woke
    /// asks at once, and `3번 더` is pressed while that turn still ends
    /// (live, two seconds after the card). The turn that asked keeps the
    /// talk open whenever the press comes, as the last turn does with a
    /// call held: its end concludes nothing, and the bot calls on.
    #[test]
    fn three_more_pressed_inside_the_room_s_asking_turn_keeps_the_talk_open() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = bots(root.path());
        runtime.desk.bots.list.bots[0].talk_limit = Some(2);
        let (room, room_seat, caller) = room_turn(&mut runtime, &received, "공지 맞춰 줘");
        let opened = run(
            &mut runtime,
            &caller,
            &calling("b1", "공지 한 줄", "note", None),
        )
        .unwrap();
        let thread = opened["thread"].as_u64().unwrap();
        said(&mut runtime, room_seat, room.tag, "");
        let work = sent(&received);
        let seat = runtime.desk.seats.of(thread).unwrap();
        let lead = caller_in(&mut runtime, seat);
        run(
            &mut runtime,
            &lead,
            &calling("hide", "①과 ② 중 어느 쪽?", "ask-hide", None),
        )
        .unwrap();
        said(&mut runtime, seat, work.tag, "");
        assert!(!runtime.tick_desk_results(u64::MAX));
        let asked = sent(&received);
        let device = runtime.node.as_str().to_owned();
        runtime
            .desk_thread_ask_in(
                &device,
                &caller,
                ("어느 쪽으로 낼까요?", &["①".into(), "②".into()]),
                None,
                Some(thread),
                false,
            )
            .unwrap();
        call(&mut runtime, json!({"talk_more": {"thread": thread}})).unwrap();
        said(&mut runtime, room_seat, asked.tag, "");
        let more = talk(&runtime, thread);
        assert!(more.ended.is_none(), "the asking turn concluded the talk");
        assert_eq!((more.used, more.total), (2, 5));
        runtime.desk_dispatch();
        let pressed = sent(&received);
        assert!(
            pressed.text.contains("pressed `3번 더`"),
            "{}",
            pressed.text
        );
        let again = run(
            &mut runtime,
            &caller,
            &calling("b1", "①로 가되 짧게", "answer", Some(thread)),
        )
        .unwrap();
        assert_eq!(again["call"].as_u64(), Some(3));
    }

    /// Verify finding 2 (talk-fixes), its lead: the room's only call wakes
    /// the lead, which asks in its thread at once and so ends no talk, even
    /// with the press come while that turn still ends (ask-thread finding
    /// 1); the press wakes the lead in the talk it raised, never a new one,
    /// where it calls back within the count.
    #[test]
    fn a_lead_that_asked_with_no_call_held_is_woken_by_three_more_and_calls_in_the_same_talk() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = bots(root.path());
        runtime.desk.bots.list.bots[0].talk_limit = Some(1);
        let (room, room_seat, caller) = room_turn(&mut runtime, &received, "공지 맞춰 줘");
        let opened = run(
            &mut runtime,
            &caller,
            &calling("b1", "공지 한 줄", "note", None),
        )
        .unwrap();
        let thread = opened["thread"].as_u64().unwrap();
        said(&mut runtime, room_seat, room.tag, "");
        let work = sent(&received);
        let seat = runtime.desk.seats.of(thread).unwrap();
        let lead = caller_in(&mut runtime, seat);
        assert!(
            work.text.contains("`hide thread ask <question> --option"),
            "{}",
            work.text
        );
        let device = runtime.node.as_str().to_owned();
        runtime
            .desk_thread_ask_in(
                &device,
                &lead,
                ("①과 ② 중 어느 쪽?", &[] as &[String]),
                None,
                None,
                false,
            )
            .unwrap();
        let out = talk(&runtime, thread);
        assert!(out.out() && out.held.is_none());
        let start = out.start.clone();
        call(&mut runtime, json!({"talk_more": {"thread": thread}})).unwrap();
        said(&mut runtime, seat, work.tag, "");
        assert!(
            talk(&runtime, thread).ended.is_none(),
            "the asking turn concluded the talk"
        );
        runtime.desk_dispatch();
        let pressed = sent(&received);
        assert_eq!(pressed.thread, thread);
        assert!(
            pressed
                .text
                .contains("you may call again, 3 of 4 calls left"),
            "{}",
            pressed.text
        );
        let back = run(
            &mut runtime,
            &lead,
            &calling("hide", "①로 할까요?", "ask-hide", None),
        )
        .unwrap();
        assert_eq!(back["call"].as_u64(), Some(2));
        let raised = talk(&runtime, thread);
        assert_eq!((raised.start, raised.used, raised.total), (start, 2, 4));
        said(&mut runtime, seat, pressed.tag, "");
        assert!(talk(&runtime, thread).ended.is_none());
    }

    /// A guest's reply Hide AI read as a question, answered over the main box
    /// (2026-12-28), brings the guest's next reply back as the result of the
    /// thread it takes part in, once; its own seat is no thread and has none,
    /// and what it said before stays in the thread. A card it cannot put up:
    /// only the thread's lead asks (mission-194, M4).
    #[test]
    fn a_guest_s_question_answered_in_the_main_conversation_is_the_thread_s_result() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = bots(root.path());
        call(
            &mut runtime,
            json!({"send": {"bot": "hide", "start": "new", "text": "변경 내역 정리해 줘", "intent": "a"}}),
        )
        .unwrap();
        let post = sent(&received);
        let thread = post.thread;
        let lead = runtime.desk.seats.of(thread).unwrap();
        said(&mut runtime, lead, post.tag, "정리했어요.");
        runtime.tick_desk_results(u64::MAX);
        let told = sent(&received);
        assert!(
            told.text
                .contains(&format!("[Result #{thread}] 정리했어요."))
        );
        let room = runtime.desk.seats.of(told.thread).unwrap();
        said(&mut runtime, room, told.tag, "정리가 끝났어요.");

        call(
            &mut runtime,
            json!({"send": {"thread": thread, "text": "공지용 한 줄로", "to": ["b1"]}}),
        )
        .unwrap();
        runtime.desk_dispatch();
        let work = sent(&received);
        let seat_line = work.thread;
        let guest_seat = runtime.desk.seats.of(seat_line).unwrap();
        let guest = caller_in(&mut runtime, guest_seat);
        let device = runtime.node.as_str().to_owned();
        let asked = ("어느 문구로 낼까요?", &["①".into(), "②".into()][..]);
        assert_eq!(
            runtime
                .desk_thread_ask_in(&device, &guest, asked, None, None, false)
                .map(|(value, _)| value),
            Err("desk_ask_not_lead".into())
        );
        said(
            &mut runtime,
            guest_seat,
            work.tag,
            "둘로 좁혔어요. 어느 걸로 낼까요?",
        );
        let reply = runtime.desk.threads.line(seat_line).unwrap().last_reply;
        runtime.desk_thread_labels(vec![crate::labels::worker::ThreadLabel {
            number: seat_line,
            title: None,
            working_line: None,
            reply: reply.map(|reply| (reply, crate::labels::analysis::LabelEnd::Question)),
            line: Some("어느 걸로 낼까요?".into()),
            relayed: Vec::new(),
            ..Default::default()
        }]);
        runtime.tick_desk_results(u64::MAX);
        assert!(
            received.try_iter().all(|order| !matches!(
                order,
                super::super::worker::Order::Seat(_, super::super::seat::SeatOrder::Send(_))
            )),
            "asked in the thread, so nothing is told yet"
        );

        runtime.compose_desk_threads();
        let section = runtime.snapshot.desk_threads.as_deref().unwrap();
        let [check] = &section.bots[0].checks[..] else {
            panic!("{:?}", section.bots[0].checks);
        };
        let crate::model::DeskCheckKind::Question { item, .. } = &check.what else {
            panic!("{check:?}");
        };
        let mut press = json!({"thread": check.thread, "text": "①", "from_conversation": true});
        if let Some(item) = item {
            press["ask"] = json!(item);
            press["way"] = json!("choice");
        }
        call(&mut runtime, json!({ "send": press })).unwrap();
        runtime.desk_dispatch();
        let on = sent(&received);
        assert_eq!(on.thread, seat_line, "{}", on.text);
        said(&mut runtime, guest_seat, on.tag, "①로 냈어요.");
        runtime.tick_desk_results(u64::MAX);
        let told = sent(&received);
        let result = format!("[Result #{thread}] ①로 냈어요.");
        assert!(told.text.contains(&result), "{}", told.text);
        assert_eq!(told.text.matches("[Result #").count(), 1);
    }

    /// A box holds `@마케팅` as words alone, so a message that picked a bot
    /// stays where it is when ■ stops it, in a thread that bot leads and in
    /// one another bot leads, however long it waited; the message after it
    /// goes back as any other.
    #[test]
    fn a_stopped_message_that_picked_a_bot_stays_and_the_one_after_it_goes_back() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = bots(root.path());
        let stopped = |runtime: &mut Runtime, thread: u64| {
            call(runtime, json!({"stop": {"thread": thread}})).unwrap()["back"].clone()
        };
        let led = json!({"send": {"bot": "hide", "start": "new", "text": "@마케팅 소개 써 줘", "intent": "a", "to": ["b1"]}});
        call(&mut runtime, led).unwrap();
        let led = sent(&received).thread;
        assert_eq!(stopped(&mut runtime, led), Value::Null);

        call(
            &mut runtime,
            json!({"send": {"text": "변경 내역 정리해 줘"}}),
        )
        .unwrap();
        let post = sent(&received);
        let thread = post.thread;
        for send in [
            json!({"thread": thread, "text": "@Hide @마케팅 같이 봐 줘", "to": ["hide", "b1"]}),
            json!({"thread": thread, "text": "그다음 말"}),
        ] {
            call(&mut runtime, json!({ "send": send })).unwrap();
        }
        let seat = runtime.desk.seats.of(thread).unwrap();
        said(&mut runtime, seat, post.tag, "정리했어요.");
        runtime.desk_dispatch();
        assert_eq!(stopped(&mut runtime, thread), Value::Null);
        let tag = runtime.desk_turn_tag(seat).unwrap();
        said(&mut runtime, seat, tag, "");
        runtime.desk_queued_resume(thread);
        runtime.desk_dispatch();
        assert_eq!(stopped(&mut runtime, thread)["text"], "그다음 말");
    }

    /// PRD 3, 화면 7, and the Conductor's rule for the guest's seat: the
    /// person's `@마케팅` in a thread brings 마케팅 in as its guest, handed
    /// what the thread said before; its reply joins the thread as its own;
    /// its seat stands on no list; a deleted guest leaves with a line in
    /// the thread, and a deleted thread takes its guest's seat with it.
    #[test]
    fn a_person_s_at_brings_a_guest_that_reads_the_thread_and_stays_off_every_list() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = bots(root.path());
        call(
            &mut runtime,
            json!({"send": {"text": "1.6 변경 내역 정리해 줘"}}),
        )
        .unwrap();
        let post = sent(&received);
        let thread = post.thread;
        let seat = runtime.desk.seats.of(thread).unwrap();
        said(
            &mut runtime,
            seat,
            post.tag,
            "정리했어요. 받아쓰기 두 배, 봇이 봇을 부름.",
        );
        call(
            &mut runtime,
            json!({"send": {"thread": thread, "text": "공지용 한 줄로 줄여 줘", "to": ["b1"]}}),
        )
        .unwrap();
        let guest = runtime
            .desk
            .threads
            .line(thread)
            .unwrap()
            .guest
            .clone()
            .expect("its guest");
        assert_eq!(guest.bot, "b1");
        let seat_line = guest.line;
        assert_eq!(
            runtime.desk.threads.line(seat_line).unwrap().host,
            Some(thread)
        );
        assert!(runtime.test_thread_items(thread).unwrap().iter().any(|item| matches!(
            item,
            DeskItem::Notice { notice: DeskNotice::GuestJoined, detail: Some(bot), .. } if bot == "b1"
        )));
        runtime.desk_dispatch();
        let work = sent(&received);
        assert_eq!(work.thread, seat_line);
        assert!(work.text.contains("받아쓰기 두 배"), "{}", work.text);
        assert!(
            work.text.contains("공지용 한 줄로 줄여 줘"),
            "{}",
            work.text
        );
        let guest_seat = runtime.desk.seats.of(seat_line).unwrap();
        said(
            &mut runtime,
            guest_seat,
            work.tag,
            "봇이 봇을 부르고, 받아쓰기는 두 배.",
        );
        // How Hide AI read it on the guest's seat is laid on the thread too,
        // where it is an answer to the person.
        let judged = |runtime: &Runtime| {
            let line = runtime.desk.threads.line(thread).unwrap();
            (line.unread_answer(), line.newest_verdict())
        };
        assert_eq!(judged(&runtime), (None, None));
        runtime.test_thread_judged(seat_line, crate::labels::analysis::LabelEnd::Done);
        let finished = Some(crate::agent_state::StopVerdict::Finished);
        assert_eq!(judged(&runtime), (finished, finished));
        // A question the thread's own bot still waits on is not taken down
        // by how the guest's reply is read.
        let verdict = &mut runtime.desk.threads.line_mut(thread).unwrap().verdict;
        let read = verdict.clone();
        verdict.as_mut().unwrap().question = true;
        runtime.test_thread_judged(seat_line, crate::labels::analysis::LabelEnd::Waiting);
        assert!(runtime.desk.threads.line(thread).unwrap().asks());
        runtime.desk.threads.line_mut(thread).unwrap().verdict = read;
        assert!(runtime.test_thread_items(thread).unwrap().iter().any(|item| matches!(
            item,
            DeskItem::Reply { bot: Some(bot), text, .. } if bot == "b1" && text.contains("받아쓰기는 두 배")
        )));
        runtime.compose_desk_threads();
        let section = runtime.snapshot.desk_threads.as_deref().unwrap();
        assert!(
            section
                .rows
                .iter()
                .chain(&section.live_rows)
                .all(|row| row.number != seat_line)
        );
        let row = section
            .rows
            .iter()
            .find(|row| row.number == thread)
            .unwrap();
        let bots: Vec<_> = row
            .participants
            .iter()
            .map(|one| (one.bot.as_str(), one.role))
            .collect();
        assert_eq!(
            bots,
            [
                ("hide", DeskParticipantRole::Lead),
                ("b1", DeskParticipantRole::Guest)
            ]
        );
        assert!(
            runtime
                .desk_mention_threads()
                .iter()
                .all(|one| one.number != seat_line)
        );
        call(&mut runtime, json!({"bot_delete": {"id": "b1"}})).unwrap();
        assert!(runtime.desk.threads.line(thread).unwrap().guest.is_none());
        assert!(runtime.desk.threads.line(seat_line).is_none());
        assert!(
            runtime
                .test_thread_items(thread)
                .unwrap()
                .iter()
                .any(|item| matches!(
                    item,
                    DeskItem::Notice {
                        notice: DeskNotice::GuestLeft,
                        ..
                    }
                ))
        );
        call(
            &mut runtime,
            json!({"send": {"thread": thread, "text": "개발도 봐 줘", "to": ["b2"]}}),
        )
        .unwrap();
        let second = runtime
            .desk
            .threads
            .line(thread)
            .unwrap()
            .guest
            .clone()
            .unwrap()
            .line;
        call(&mut runtime, json!({"delete": {"thread": thread}})).unwrap();
        assert!(runtime.desk.threads.line(second).is_none());
    }

    /// PRD 3, 5: a room whose bot set its count to zero calls no bot, and a
    /// bot that does not lead a thread calls no other one in it; neither
    /// counts.
    #[test]
    fn a_count_of_zero_refuses_and_only_a_thread_s_lead_calls_another_bot() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = bots(root.path());
        runtime.desk.bots.list.bots[0].talk_limit = Some(0);
        let (room, room_seat, caller) = room_turn(&mut runtime, &received, "공지 맞춰 줘");
        assert_eq!(
            run(
                &mut runtime,
                &caller,
                &calling("b1", "공지 한 줄", "note", None)
            ),
            Err("desk_talk_off".into())
        );
        runtime.desk.bots.list.bots[0].talk_limit = None;
        let opened = run(
            &mut runtime,
            &caller,
            &calling("b1", "공지 한 줄", "note", None),
        )
        .unwrap();
        let thread = opened["thread"].as_u64().unwrap();
        assert_eq!(
            run(
                &mut runtime,
                &caller,
                &calling("b2", "점검해 줘", "dev", Some(thread))
            ),
            Err("desk_call_not_lead".into())
        );
        said(&mut runtime, room_seat, room.tag, "");
        let work = sent(&received);
        let seat = runtime.desk.seats.of(thread).unwrap();
        let lead = caller_in(&mut runtime, seat);
        assert_eq!(
            run(&mut runtime, &lead, &calling("b1", "나에게", "self", None)),
            Err("desk_call_self".into())
        );
        assert_eq!(talk(&runtime, thread).used, 1);
        said(&mut runtime, seat, work.tag, "");
    }

    /// PRD 3, 자동화 회차: an automation run's message starts its thread's
    /// talk with its bot's count, so the run's bot calls another bot in as
    /// its guest; when the count runs out with no conclusion, the run's bot
    /// gets its last turn, whose question the run waits on (내 차례).
    #[test]
    fn an_automation_run_starts_a_talk_and_waits_on_its_question_when_the_count_runs_out() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = bots(root.path());
        runtime.desk.bots.list.bots[0].talk_limit = Some(1);
        let thread = runtime
            .desk_automation_post(super::super::AutomationPost {
                bot: "hide".into(),
                thread: None,
                origin: None,
                task: "출시 전 점검".into(),
                intent: "automation-a1-at1".into(),
                selection: None,
                project: None,
                opener: DeskThreadOpener::Automation {
                    id: "a1".into(),
                    name: "출시 전 점검".into(),
                    day: String::new(),
                    run: None,
                },
                to_agent: "출시 전 점검".into(),
            })
            .unwrap();
        runtime.desk_dispatch();
        let run_turn = sent(&received);
        assert_eq!(run_turn.thread, thread);
        let seat = runtime.desk.seats.of(thread).unwrap();
        let lead = caller_in(&mut runtime, seat);
        let asked = run(
            &mut runtime,
            &lead,
            &calling("b2", "윈도우 서명 확인해 줘", "dev-1", None),
        )
        .unwrap();
        assert_eq!(asked["call"].as_u64(), Some(1));
        assert!(matches!(
            talk(&runtime, thread).start,
            TalkStart::Run { .. }
        ));
        said(&mut runtime, seat, run_turn.tag, "");
        runtime.desk_dispatch();
        let guest = sent(&received);
        let guest_seat = runtime.desk.seats.of(guest.thread).unwrap();
        let caller = caller_in(&mut runtime, guest_seat);
        assert_eq!(
            run(
                &mut runtime,
                &caller,
                &calling("hide", "오늘 갱신 되나요?", "dev-2", None)
            ),
            Err("desk_talk_used_up".into())
        );
        said(&mut runtime, guest_seat, guest.tag, "");
        runtime.desk_dispatch();
        let last = sent(&received);
        assert_eq!(last.thread, thread);
        assert!(last.text.contains("used its 1 calls"), "{}", last.text);
        let device = runtime.node.as_str().to_owned();
        runtime
            .desk_thread_ask_in(
                &device,
                &lead,
                ("이번에 같이 낼까요?", &["네".into(), "다음 주".into()]),
                None,
                None,
                false,
            )
            .unwrap();
        said(&mut runtime, seat, last.tag, "");
        runtime.compose_desk_threads();
        assert_eq!(
            runtime.desk_thread_state_of(thread),
            Some(DeskThreadState::Asking)
        );
        assert!(more_stands(runtime.desk.threads.line(thread).unwrap()));
    }

    /// PRD 5, 손님 봇의 자리가 꽉 참: a call to a guest that waits past five
    /// minutes for a seat is taken back, its count returned, the thread
    /// says so, and the bot that called is told on its next turn.
    #[test]
    fn a_call_waiting_past_five_minutes_for_its_guest_s_seat_goes_back_with_its_count() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = started(root.path());
        call(&mut runtime, json!({"bot_create": {"name": "마케팅"}})).unwrap();
        call(
            &mut runtime,
            json!({"send": {"text": "변경 내역 정리해 줘"}}),
        )
        .unwrap();
        let post = sent(&received);
        let thread = post.thread;
        let seat = runtime.desk.seats.of(thread).unwrap();
        let lead = caller_in(&mut runtime, seat);
        run(
            &mut runtime,
            &lead,
            &calling("b1", "공지 한 줄로", "note", None),
        )
        .unwrap();
        runtime.desk_dispatch();
        let guest = runtime
            .desk
            .threads
            .line(thread)
            .unwrap()
            .guest
            .clone()
            .unwrap();
        assert!(
            runtime
                .desk
                .threads
                .line(guest.line)
                .unwrap()
                .line_since_ms
                .is_some(),
            "the one seat is busy"
        );
        assert_eq!(talk(&runtime, thread).used, 1);
        assert!(runtime.tick_desk_results(u64::MAX));
        assert_eq!(talk(&runtime, thread).used, 0);
        assert!(runtime.test_thread_items(thread).unwrap().iter().any(|item| matches!(
            item,
            DeskItem::Notice { notice: DeskNotice::SeatsFull, detail: Some(bot), .. } if bot == "b1"
        )));
        said(&mut runtime, seat, post.tag, "");
        let told = sent(&received);
        assert_eq!(told.thread, thread);
        assert!(told.text.contains("seats_full"), "{}", told.text);
    }

    /// PRD 2, 4: what lets a turn call is the message it answers: a
    /// person's word or an automation run starts a talk, a bot's call and
    /// what its lead is told of its calls go on in it, and a connection's
    /// message lets it call no one.
    #[test]
    fn a_turn_calls_only_on_a_person_s_word_a_run_or_a_call() {
        let message = |author: DeskThreadOpener, call: Option<DeskCall>| DeskQueuedMessage {
            id: 4,
            text: "words".into(),
            at_ms: 0,
            mentions: Vec::new(),
            attachments: Vec::new(),
            once: false,
            to_agent: None,
            author,
            intent: None,
            hotkey: None,
            turn: None,
            spoken: false,
            call,
            placed: false,
            handing: false,
        };
        let bot = || DeskThreadOpener::Bot {
            id: "b1".into(),
            name: "마케팅".into(),
        };
        let call = DeskCall {
            to: "hide".into(),
            n: 2,
        };
        assert_eq!(
            Talking::of(&message(DeskThreadOpener::default(), None), 4),
            Some(Talking::Person { item: 4 })
        );
        assert_eq!(
            Talking::of(&message(bot(), Some(call.clone())), 4),
            Some(Talking::Call {
                from: "b1".into(),
                call
            })
        );
        assert_eq!(
            Talking::of(&message(bot(), None), 4),
            Some(Talking::Told { item: 4 })
        );
        let connection = DeskThreadOpener::Connection {
            id: "c1".into(),
            name: "tool".into(),
        };
        assert_eq!(Talking::of(&message(connection, None), 4), None);
    }

    /// A guest's failed turn stands in the thread it takes part in: its
    /// notice, a check, and a press of `다시 시도` there sends its message
    /// again to it.
    #[test]
    fn a_guest_whose_turn_failed_stands_in_its_thread() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = bots(root.path());
        call(&mut runtime, json!({"send": {"text": "tidy the notes"}})).unwrap();
        let post = sent(&received);
        let thread = post.thread;
        let seat = runtime.desk.seats.of(thread).unwrap();
        said(&mut runtime, seat, post.tag, "done.");
        call(
            &mut runtime,
            json!({"send": {"thread": thread, "text": "one line please", "to": ["b1"]}}),
        )
        .unwrap();
        runtime.desk_dispatch();
        let work = sent(&received);
        let seat_line = work.thread;
        assert_ne!(seat_line, thread);
        let guest_seat = runtime.desk.seats.of(seat_line).unwrap();
        opened_in(&mut runtime, guest_seat, AdapterId::CLAUDE);
        runtime.desk_report(Report::Seat(
            guest_seat,
            SeatReport::TurnEnded {
                tag: work.tag,
                outcome: TurnOutcome::Failed(Some("API Error: 529".into())),
            },
        ));
        runtime.compose_desk_threads();
        let section = runtime.snapshot.desk_threads.as_deref().unwrap();
        let row = section
            .rows
            .iter()
            .find(|row| row.number == thread)
            .expect("its row");
        let checks: usize = section.bots.iter().map(|bot| bot.checks.len()).sum();
        let notice = runtime
            .test_thread_items(thread)
            .unwrap()
            .iter()
            .any(|item| {
                matches!(
                    item,
                    DeskItem::Notice {
                        notice: DeskNotice::TurnFailed,
                        ..
                    }
                )
            });
        assert_eq!(
            (checks, notice, row.state, row.stop_settled),
            (1, true, DeskThreadState::Stopped, false)
        );
        while received.try_iter().next().is_some() {}
        call(&mut runtime, json!({"retry": {"thread": thread}})).unwrap();
        runtime.desk_dispatch();
        let again = sent(&received);
        assert_eq!(again.thread, seat_line);
        assert!(again.text.contains("one line please"), "{}", again.text);
    }
}
