//! The calls a thread's lead has out (mission-194, M3): how each ends, and
//! the one message the lead is told them all in. What is out is one state,
//! [`Round`] on the thread's talk; this half ends each call where its bot's
//! turn, its seat, its device or the operator ends it, and tells the lead
//! once every one has, in [`Runtime::desk_talk_tell`] alone. The lead's turn
//! that calls nobody then is the talk's conclusion
//! ([`Runtime::desk_lead_turn_ended`]).

use std::fmt::Write as _;

use serde_json::json;

use super::talk::{Hand, Handed, Route};
use crate::desk::thread_store::ThreadLine;
use crate::desk::thread_store::away::AwaySaid;
use crate::desk::thread_store::talk::{CallEnd, Round, RoundCall};
use crate::desk::{MAX_CARRIED_BYTES, cut_text};
use crate::model::{DeskItem, DeskNotice, DeskQueuedMessage, DeskReplyState, DeskThreadOpener};
use crate::runtime::Runtime;

/// Why a call of the lead's has no answer, as [`CallEnd::Nothing`] keeps it;
/// beside these, the code a seat or a device gave it back with.
const SILENT: &str = "silent";
const FAILED: &str = "failed";
pub(super) const STOPPED: &str = "stopped";
const LEFT: &str = "left";
const IN_ROOM: &str = "in_room";
/// Its bot's agent cannot run: signed out, switched off or not installed, or
/// with words that cannot be read.
const HELD: &str = "agent_unavailable";
const AWAY: &str = "machine_unavailable";
const NO_SEAT: &str = "seats_full";

/// `why` as the lead reads it.
fn no_answer(why: &str) -> String {
    match why {
        SILENT => "(It ended its turn without a word.)".into(),
        FAILED => "(No answer: its turn failed or was cut short.)".into(),
        STOPPED => "(No answer: the operator stopped it.)".into(),
        LEFT => "(No answer: the bot was deleted and left this thread.)".into(),
        IN_ROOM => "(It answered the operator in its own conversation.)".into(),
        NO_SEAT => "(No answer: it had no free seat for 5 minutes (seats_full). The call was \
                    taken back and its count returned.)"
            .into(),
        HELD => "(No answer: its agent could not run for 5 minutes (agent_unavailable). The call \
                 was taken back and its count returned.)"
            .into(),
        AWAY => {
            "(No answer: its device was not connected for 5 minutes (machine_unavailable).)".into()
        }
        code => format!("(No answer: the call never reached it ({code}). Its count returned.)"),
    }
}

/// A call of a lead's, by its place in its talk and its item in the thread.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct SeatCall {
    n: u32,
    item: u64,
}

fn round(line: &ThreadLine) -> Option<&Round> {
    line.talk.as_ref()?.round.as_ref()
}

impl Runtime {
    /// The bot that leads thread `line` and owns what it says.
    pub(super) fn desk_lead<'a>(&'a self, line: &'a ThreadLine) -> &'a str {
        self.desk.bots.owner(line.seat_bot())
    }

    /// How many of the lead's calls to bot `bot` in thread `line` still wait
    /// for a turn of it: not handed yet, or in its line.
    fn desk_calls_waiting(&self, line: &ThreadLine, bot: &str) -> usize {
        let Some(round) = round(line) else {
            return 0;
        };
        let ours = |item: &u64| round.calls.iter().any(|call| call.item == *item);
        if let Some(seat) = line.away_seat(bot) {
            let untaken = seat.said.iter().filter(|said| !said.taken);
            return untaken.filter(|said| ours(&said.item)).count();
        }
        if let Some(guest) = line.guest_of(bot) {
            let body = self.desk.threads.body(guest.line);
            let queued = body.map_or(0, |body| {
                body.queued.iter().filter(|one| one.call.is_some()).count()
            });
            return guest.owed.iter().filter(|item| ours(item)).count() + queued;
        }
        let to_hand = line.talk.iter().flat_map(|talk| &talk.for_room);
        let room = line
            .origin
            .and_then(|origin| self.desk.threads.body(origin.conversation));
        let untaken = room.map_or(0, |room| {
            room.conversation
                .results
                .iter()
                .filter(|one| one.call && one.thread == line.number)
                .filter(|one| one.text.is_some() && !one.attempted && ours(&one.reply))
                .count()
        });
        to_hand.filter(|item| ours(item)).count() + untaken
    }

    /// The lead's call that bot `bot` is on in thread `thread`, by its item:
    /// a bot takes its calls in order, so the oldest still out, unless all of
    /// them wait for a turn of it.
    pub(super) fn desk_call_on(&self, thread: u64, bot: &str) -> Option<u64> {
        let line = self.desk.threads.line(thread)?;
        let out = || {
            let calls = round(line).into_iter().flat_map(|round| &round.calls);
            calls.filter(|call| call.end.is_none() && call.to == bot)
        };
        (out().count() > self.desk_calls_waiting(line, bot))
            .then(|| out().next().map(|call| call.item))
            .flatten()
    }

    /// The lead's call the turn in guest seat `seat_line` is on: its thread
    /// and its item there.
    pub(super) fn desk_guest_call(&self, seat_line: u64) -> Option<(u64, u64)> {
        let line = self.desk.threads.line(seat_line)?;
        let host = line.host_here()?;
        Some((host, self.desk_call_on(host, line.lead.as_deref()?)?))
    }

    /// The lead's call `item` of thread `thread` ended as `end`, or is out
    /// again with none (its bot goes on with it). Whether there was one; the
    /// lead is told with the next pass that finds every call ended.
    pub(super) fn desk_call_ends(&mut self, thread: u64, item: u64, end: Option<CallEnd>) -> bool {
        let Some(call) = self
            .desk
            .threads
            .line_mut(thread)
            .and_then(|line| line.talk.as_mut()?.round.as_mut())
            .filter(|round| round.told.is_none())
            .and_then(|round| {
                let mut calls = round.calls.iter_mut();
                calls.find(|call| call.item == item && call.end.is_none() != end.is_none())
            })
        else {
            return false;
        };
        call.end = end;
        call.stuck_ms = None;
        crate::diagnostic!(json!({
            "component": "desk",
            "kind": "desk.talk_call_ended",
            "thread": thread,
            "to": call.to,
            "call": call.n,
            "how": match &call.end {
                Some(CallEnd::Said { .. }) => "said",
                Some(CallEnd::Nothing { why }) => why,
                None => "goes_on",
            },
        }));
        self.desk.threads.line_changed(thread);
        true
    }

    /// Bot `bot` ended the lead's call it is on in thread `thread`. Whether
    /// it was on one.
    pub(super) fn desk_call_over(&mut self, thread: u64, bot: &str, end: CallEnd) -> bool {
        self.desk_call_on(thread, bot)
            .is_some_and(|item| self.desk_call_ends(thread, item, Some(end)))
    }

    /// Every call of thread `thread`'s lead to bot `bot` ends with no answer:
    /// the bot takes part no more.
    pub(super) fn desk_calls_left(&mut self, thread: u64, bot: &str) {
        let line = self.desk.threads.line(thread);
        let out: Vec<u64> = line
            .and_then(round)
            .into_iter()
            .flat_map(|round| &round.calls)
            .filter(|call| call.to == bot)
            .map(|call| call.item)
            .collect();
        for item in out {
            self.desk_call_ends(thread, item, Some(CallEnd::Nothing { why: LEFT.into() }));
        }
    }

    /// The turn of guest `bot` of thread `thread` ended, with its reply as
    /// item `reply` there: the answer to the call it was on, if any. `on` is
    /// the call its message was, where it did not call the lead back. An
    /// answer to one that is out no more, since its lead went on without it,
    /// is told the lead all the same: no answer of a called bot is dropped.
    pub(super) fn desk_guest_turn_ended(
        &mut self,
        thread: u64,
        bot: &str,
        said: Option<u64>,
        on: Option<SeatCall>,
        reply: Option<u64>,
        done: bool,
    ) {
        let end = match reply {
            Some(item) if done => CallEnd::Said { item },
            _ => CallEnd::Nothing {
                why: if done { SILENT } else { FAILED }.into(),
            },
        };
        let ended = match said {
            // One that called the lead back in that turn ended its call then.
            Some(item) if self.desk_round_holds(thread, item) => {
                self.desk_call_ends(thread, item, Some(end.clone()))
            }
            _ => self.desk_call_over(thread, bot, end.clone()),
        };
        if let (false, Some(call), CallEnd::Said { .. }) = (ended, on, &end) {
            self.desk_call_out_again(thread, bot, call);
            self.desk_call_ends(thread, call.item, Some(end));
        }
    }

    /// The lead's call that message `item` of guest seat `seat_line` is, and
    /// the thread it stands in.
    fn desk_seat_call(&self, seat_line: u64, item: u64) -> Option<(u64, SeatCall)> {
        let (line, body) = self.desk.threads.parts(seat_line)?;
        let host = line.host_here()?;
        let items = &body.conversation.items;
        let copy = items.iter().find(|one| one.id() == item)?;
        let DeskItem::User {
            call: Some(call), ..
        } = copy
        else {
            return None;
        };
        let counted = || {
            let calls = &self.desk.threads.line(host)?.talk.as_ref()?.calls;
            let own = calls
                .iter()
                .find(|one| one.n == call.n && one.to == call.to)?;
            own.item
        };
        let item = self.desk_handed_item(host, copy).or_else(counted)?;
        Some((host, SeatCall { n: call.n, item }))
    }

    /// The lead's call the turn that just ended in guest seat `seat_line`,
    /// with reply `reply` there, answered: the newest message it was handed,
    /// unless that was the operator's own words.
    pub(super) fn desk_turn_call(&self, seat_line: u64, reply: Option<u64>) -> Option<SeatCall> {
        let items = &self.desk.threads.body(seat_line)?.conversation.items;
        let message = items
            .iter()
            .rev()
            .filter(|item| Some(item.id()) != reply)
            .take_while(|item| {
                !matches!(
                    item,
                    DeskItem::Reply {
                        state: DeskReplyState::Done,
                        ..
                    }
                )
            })
            .find(|item| matches!(item, DeskItem::User { .. }))?;
        Some(self.desk_seat_call(seat_line, message.id())?.1)
    }

    /// The lead's call that message `said` of bot `bot` of another device is,
    /// unless the bot called the lead back in its turn or is being stopped.
    pub(super) fn desk_away_call(
        &self,
        thread: u64,
        bot: &str,
        said: &AwaySaid,
    ) -> Option<SeatCall> {
        let (line, body) = self.desk.threads.parts(thread)?;
        let seat = line.away_seat(bot)?;
        if said.called || seat.stop.is_some() {
            return None;
        }
        let mut items = body.conversation.items.iter();
        items.find_map(|item| match item {
            DeskItem::User {
                id,
                call: Some(call),
                ..
            } if *id == said.item => Some(SeatCall {
                n: call.n,
                item: *id,
            }),
            _ => None,
        })
    }

    /// `다시 시도` hands message `item` of guest seat `seat_line` to its bot
    /// again. Where it is the lead's call, the lead waits for it again too,
    /// whatever it was told of it meanwhile.
    pub(super) fn desk_call_again(&mut self, seat_line: u64, item: u64) {
        let Some((thread, call)) = self.desk_seat_call(seat_line, item) else {
            return;
        };
        let bot = self.desk.threads.line(seat_line);
        if let Some(bot) = bot.and_then(|line| line.lead.clone()) {
            self.desk_call_out_again(thread, &bot, call);
        }
    }

    fn desk_call_out_again(&mut self, thread: u64, bot: &str, call: SeatCall) {
        if let Some(talk) = self
            .desk
            .threads
            .line_mut(thread)
            .and_then(|line| line.talk.as_mut())
        {
            talk.goes_out(bot, call.n, call.item);
            self.desk.threads.line_changed(thread);
        }
    }

    /// The calls that are out in threads whose file says so in no round,
    /// since a Hide from before rounds wrote it: the newest of a talk that
    /// goes on, while its bot is on it or has yet to be.
    fn desk_calls_of_before(&self) -> Vec<(u64, String, SeatCall)> {
        let out = |line: &ThreadLine| {
            let talk = line.talk.as_ref()?;
            if talk.round.is_some() || !talk.open() || talk.last_turn {
                return None;
            }
            let call = talk.calls.iter().rev().find(|call| call.item.is_some())?;
            let item = call.item?;
            let guest = line.guest_of(&call.to)?;
            let on = match guest.seat_line() {
                Some(seat) => {
                    let own = self.desk.threads.line(seat);
                    guest.owed.contains(&item)
                        || own.is_some_and(|own| own.queued > 0 || own.turn.is_some())
                        || self.desk_left_at_work(seat)
                }
                None => {
                    let seat = line.away_seat(&call.to)?;
                    seat.said.iter().any(|said| said.item == item)
                }
            };
            on.then(|| (line.number, call.to.clone(), SeatCall { n: call.n, item }))
        };
        self.desk.threads.lines().filter_map(out).collect()
    }

    fn desk_round_holds(&self, thread: u64, item: u64) -> bool {
        self.desk
            .threads
            .line(thread)
            .and_then(round)
            .is_some_and(|round| round.calls.iter().any(|call| call.item == item))
    }

    /// The turn of thread `thread`'s lead ended with reply `reply`. Done and
    /// with nothing of its round still to come to it, a turn that called no
    /// one is the talk's conclusion; one that did, or that asked the operator
    /// once the count was used up (`called`), leaves the talk open. One that
    /// did not end done leaves what it was told for `다시 시도`.
    pub(super) fn desk_lead_turn_ended(
        &mut self,
        thread: u64,
        reply: Option<u64>,
        done: bool,
        called: bool,
    ) {
        if !done {
            return;
        }
        if !self.desk_talk_goes(thread) {
            if called {
                self.desk_round_over(thread);
            } else {
                self.desk_talk_conclude(thread, reply.unwrap_or_default());
            }
        }
        self.desk_room_answered(thread);
    }

    pub(super) fn desk_round_over(&mut self, thread: u64) {
        if let Some(talk) = self
            .desk
            .threads
            .line_mut(thread)
            .and_then(|line| line.talk.as_mut())
        {
            talk.round = None;
            self.desk.threads.line_changed(thread);
        }
    }

    /// Whether something of thread `thread`'s round is still to come to its
    /// lead: a call is out, the lead is to be told, or the message that tells
    /// it waits or is under way.
    pub(super) fn desk_talk_goes(&self, thread: u64) -> bool {
        let Some(line) = self.desk.threads.line(thread) else {
            return false;
        };
        let Some(round) = round(line) else {
            return false;
        };
        let Some(told) = round.told else {
            return true;
        };
        let waits = self
            .desk
            .threads
            .body(thread)
            .is_some_and(|body| body.queued.iter().any(|message| message.id == told));
        waits
            || line.turn.is_some_and(|turn| turn.message == Some(told))
            || line
                .away_seat(self.desk_lead(line))
                .is_some_and(|seat| seat.said.iter().any(|said| said.item == told))
    }

    /// Tells each lead of its round once every call of it has ended and no
    /// turn of it runs, which could still call: one message, under the newest
    /// item of the round, which stands in the thread already. The one place a
    /// lead is told. Refused now (its line is full, its agent is off), a
    /// later pass tells it, and nothing is written for it; the thread's row
    /// says what holds it.
    pub(super) fn desk_talk_tell(&mut self) -> bool {
        let due: Vec<(u64, String, u64)> = self
            .desk
            .threads
            .lines()
            .filter_map(|line| {
                let item = round(line)?.to_tell()?;
                let lead = self.desk_lead(line);
                let body = self.desk.threads.body(line.number)?;
                (body.reply_room(line) && !self.desk_lead_at_work(line, lead))
                    .then(|| (line.number, lead.to_owned(), item))
            })
            .collect();
        let mut told = false;
        for (thread, lead, item) in due {
            self.desk_round_told(thread, Some(item));
            if self
                .desk_talk_hand(thread, Route::Lead, &lead, item)
                .is_err()
            {
                self.desk_round_told(thread, None);
                continue;
            }
            self.desk.threads.line_changed(thread);
            told = true;
            self.desk_stops_told(thread);
            crate::diagnostic!(json!({
                "component": "desk",
                "kind": "desk.talk_told",
                "thread": thread,
                "lead": lead,
                "item": item,
            }));
        }
        told
    }

    fn desk_round_told(&mut self, thread: u64, item: Option<u64>) {
        if let Some(round) = self
            .desk
            .threads
            .line_mut(thread)
            .and_then(|line| line.talk.as_mut()?.round.as_mut())
        {
            round.told = item;
        }
    }

    /// A turn of the lead runs or is on its way, one after a refused card
    /// among them: it may still call.
    fn desk_lead_at_work(&self, line: &ThreadLine, lead: &str) -> bool {
        let seat = self.desk.seats.of(line.number);
        seat.and_then(|seat| self.desk.seats.get(seat))
            .is_some_and(|seat| seat.turn.is_some() || seat.refusal.is_some())
            || line.turn.is_some_and(|turn| turn.cut.is_none())
            || line.away_seat(lead).is_some_and(|seat| seat.works())
    }

    /// The lead of thread `thread` heard that a guest's turn failed, so that
    /// stop holds nothing up any more: what comes of it is the lead's to say.
    fn desk_stops_told(&mut self, thread: u64) {
        use crate::desk::thread_store::ThreadStopped::{Failed, Process};
        let guests: Vec<u64> = self
            .desk
            .threads
            .line(thread)
            .into_iter()
            .flat_map(ThreadLine::guests)
            .map(|guest| guest.line)
            .collect();
        for guest in guests {
            if let Some(line) = self.desk.threads.line_mut(guest)
                && line.queued == 0
                && matches!(line.stopped, Some(Failed | Process))
            {
                line.stopped = None;
                self.desk.threads.line_changed(guest);
            }
        }
    }

    /// `다시 시도` on thread `thread`, whose lead's turn failed on what it was
    /// told of its round: it is told again. Whether that was it.
    pub(super) fn desk_talk_retold(&mut self, thread: u64) -> bool {
        let line = self.desk.threads.line(thread);
        let told = line
            .and_then(round)
            .is_some_and(|round| round.told.is_some());
        if !told || self.desk_talk_goes(thread) {
            return false;
        }
        self.desk_round_told(thread, None);
        self.desk.threads.line_changed(thread);
        true
    }

    /// The message that told the lead of thread `thread` of its round, item
    /// `item`, as it is handed again after an end of Hide cut its turn.
    pub(super) fn desk_told_again(&self, thread: u64, item: u64) -> Option<DeskQueuedMessage> {
        let line = self.desk.threads.line(thread)?;
        if !line.talk.as_ref()?.told(item) {
            return None;
        }
        let hand = Hand {
            route: Route::Lead,
            away: None,
            again: true,
        };
        let handed = self.talk_handed(thread, item, hand)?;
        Some(DeskQueuedMessage {
            id: item,
            text: handed.text,
            at_ms: crate::links::now_ms(),
            mentions: Vec::new(),
            attachments: Vec::new(),
            once: false,
            to_agent: Some(handed.prompt),
            author: handed.author,
            intent: handed.intent,
            hotkey: None,
            turn: None,
            spoken: false,
            call: handed.call,
            placed: true,
            handing: false,
        })
    }

    /// What the lead of thread `line` is told under item `item`, for a bot of
    /// this machine or, with `away`, of another device: each call with what
    /// its bot said from that call on, or why no answer comes. None for a
    /// round of one call that its bot answered by calling back, which is
    /// handed as the call it is.
    pub(super) fn talk_told(
        &self,
        line: &ThreadLine,
        items: &[DeskItem],
        item: u64,
        away: bool,
    ) -> Option<Handed> {
        let talk = line.talk.as_ref().filter(|talk| talk.told(item))?;
        let calls = &talk.round.as_ref()?.calls;
        if let [only] = &calls[..]
            && only.end == Some(CallEnd::Said { item })
            && items
                .iter()
                .any(|one| one.id() == item && matches!(one, DeskItem::User { .. }))
        {
            return None;
        }
        let thread = line.number;
        let most = MAX_CARRIED_BYTES / calls.len().max(1);
        let mut said = String::new();
        let mut names: Vec<String> = Vec::new();
        for (at, call) in calls.iter().enumerate() {
            let name = self.desk_talk_name(Some(line), &call.to);
            // Its words since the call, and since its call before this one.
            let before = calls[..at].iter().filter(|one| one.to == call.to);
            let from = before.filter_map(said_at).fold(call.item, u64::max);
            let to = said_at(call).unwrap_or(u64::MAX);
            let words: Vec<&str> = items
                .iter()
                .filter(|one| one.id() > from && one.id() <= to)
                .filter_map(|one| words_of(one, &call.to))
                .collect();
            let words = words.join("\n\n");
            let _ = write!(
                said,
                "\n{name} ({}), call {}:\n",
                self.desk_named_for(&call.to, away),
                call.n
            );
            if !words.is_empty() {
                let _ = writeln!(said, "{}", cut_text(&words, most));
                if words.len() > most {
                    said.push_str(if away {
                        "(Cut here.)\n"
                    } else {
                        "(Cut here: the whole of it stands in this thread, `hide thread read`.)\n"
                    });
                }
            }
            if let Some(CallEnd::Nothing { why }) = &call.end
                && (words.is_empty() || why != SILENT)
            {
                let _ = writeln!(said, "{}", no_answer(why));
            }
            if !names.contains(&name) {
                names.push(name);
            }
        }
        let head = match &names[..] {
            [one] => format!("[Thread #{thread}: {one} is done with your call]"),
            _ => format!("[Thread #{thread}: every bot you called is done]"),
        };
        let last = calls.last()?;
        Some(Handed {
            author: DeskThreadOpener::Bot {
                id: last.to.clone(),
                name: self.desk_talk_name(Some(line), &last.to),
            },
            text: names.join(", "),
            call: None,
            intent: None,
            prompt: format!("{head}\n{said}\n{YOURS}"),
        })
    }

    /// Takes back each call of a lead's whose bot could not go on with it for
    /// as long as an automation run's message may wait (`SEAT_WAIT_MS`, 5
    /// minutes): no seat came, its agent is held, or its device is away. The
    /// count of one that reached no one goes back and the thread says so
    /// (PRD bot-to-bot-talk 5, 손님 봇의 자리가 꽉 참). Whether anything moved.
    pub(super) fn desk_talk_stuck(&mut self, now: u64) -> bool {
        let mut moved = false;
        for (thread, call) in self.desk_calls_out() {
            let why = self.desk_call_stuck(thread, &call);
            let since = match &why {
                None => None,
                Some((_, since)) => since.or(call.stuck_ms).or(Some(now)),
            };
            if let (Some((why, _)), Some(since)) = (why, since)
                && now.saturating_sub(since) >= crate::runtime::automations::SEAT_WAIT_MS
            {
                moved |= self.desk_call_taken_back(thread, &call, why);
                continue;
            }
            let kept = since.filter(|_| why.is_some_and(|(_, own)| own.is_none()));
            if kept != call.stuck_ms {
                self.desk_call_stuck_since(thread, call.item, kept);
            }
        }
        moved
    }

    fn desk_call_stuck_since(&mut self, thread: u64, item: u64, since: Option<u64>) {
        if let Some(call) = self
            .desk
            .threads
            .line_mut(thread)
            .and_then(|line| line.talk.as_mut()?.round.as_mut())
            .and_then(|round| round.calls.iter_mut().find(|call| call.item == item))
        {
            call.stuck_ms = since;
            self.desk.threads.line_changed(thread);
        }
    }

    /// The calls of every lead that are out, each with its thread.
    fn desk_calls_out(&self) -> Vec<(u64, RoundCall)> {
        let lines = self.desk.threads.lines();
        lines
            .flat_map(|line| {
                let calls = round(line).into_iter().flat_map(|round| &round.calls);
                calls
                    .filter(|call| call.end.is_none())
                    .map(move |call| (line.number, call.clone()))
            })
            .collect()
    }

    /// Why the bot of call `call` of thread `thread` cannot go on with it
    /// now, and since when where its seat's line says: its device is away, or
    /// none of its calls is under way and its line waits for a seat or cannot
    /// go. Work that went with an end of Hide, here or there, waits for the
    /// person, who is asked.
    fn desk_call_stuck(
        &self,
        thread: u64,
        call: &RoundCall,
    ) -> Option<(&'static str, Option<u64>)> {
        let line = self.desk.threads.line(thread)?;
        let bot = call.to.as_str();
        if let Some(seat) = line.away_seat(bot) {
            let asked = |said: &AwaySaid| said.item == call.item && said.gone();
            let reach = self.desk_away_reach(bot, Some(&seat.key)).err();
            return (reach == Some(crate::model::DeskBotUnreachable::NotConnected)
                && !seat.said.iter().any(asked))
            .then_some((AWAY, None));
        }
        let seat = match line.guest_of(bot) {
            Some(guest) => guest.line,
            None => line.origin?.conversation,
        };
        let seat_line = self.desk.threads.line(seat)?;
        let runs = self
            .desk
            .seats
            .of(seat)
            .and_then(|seat| self.desk.seats.get(seat))
            .is_some_and(|seat| seat.turn.is_some());
        if runs || seat_line.turn.is_some() || self.desk_calls_waiting(line, bot) == 0 {
            return None;
        }
        if let Some(since) = seat_line.line_since_ms {
            return Some((NO_SEAT, Some(since)));
        }
        let held = seat_line.held()
            || self.desk_thread_blocked(seat_line).is_some()
            || self.desk_words_unreadable(seat);
        held.then_some((HELD, None))
    }

    /// Call `call` of thread `thread` leaves its bot's line with no answer,
    /// and why. One its device had already begun is stopped there once the
    /// two are connected, and keeps its count.
    fn desk_call_taken_back(&mut self, thread: u64, call: &RoundCall, why: &str) -> bool {
        let mut reached = false;
        let guest = self
            .desk
            .threads
            .line(thread)
            .and_then(|line| line.guest_of(&call.to)?.seat_line());
        if let Some(line) = self.desk.threads.line_mut(thread) {
            if let Some(seat) = line.away_seat_mut(&call.to) {
                let said = seat.said.iter().position(|said| said.item == call.item);
                if let Some(said) = said.map(|at| seat.said.remove(at)) {
                    reached = said.taken;
                    seat.read = seat.read.min(said.since);
                }
                if reached && seat.stop.is_none() {
                    seat.stop = Some(format!("{}/stop/{}", seat.seat, crate::links::now_ms()));
                    seat.state = None;
                }
            }
            if let Some(guest) = line.guest_of_mut(&call.to) {
                guest.owed.retain(|item| *item != call.item);
            }
            if let Some(talk) = &mut line.talk {
                talk.for_room.retain(|item| *item != call.item);
            }
        }
        self.desk_room_call_gone(thread, &[call.item]);
        if let Some(guest) = guest
            && let Some(body) = self.desk.threads.body_mut(guest)
            && let Some(at) = body
                .queued
                .iter()
                .position(|one| one.call.as_ref().is_some_and(|own| own.n == call.n))
        {
            body.queued.remove(at);
            self.desk.threads.changed(guest);
        }
        if !reached
            && let Some(talk) = self
                .desk
                .threads
                .line_mut(thread)
                .and_then(|line| line.talk.as_mut())
        {
            talk.give_back_item(call.item);
        }
        match why {
            NO_SEAT => self.push_notice(thread, DeskNotice::SeatsFull, None, Some(call.to.clone())),
            HELD => self.push_notice(thread, DeskNotice::BotHeld, None, Some(call.to.clone())),
            _ => self.push_bot_refused(thread, &call.to, why),
        }
        self.desk_call_ends(
            thread,
            call.item,
            Some(CallEnd::Nothing { why: why.into() }),
        )
    }

    /// The calls `items` of thread `thread` to its room's bot that its
    /// conversation has not taken go to it no more.
    fn desk_room_call_gone(&mut self, thread: u64, items: &[u64]) {
        let Some(room) = self
            .desk
            .threads
            .line(thread)
            .and_then(|line| line.origin)
            .map(|origin| origin.conversation)
        else {
            return;
        };
        let Some(body) = self.desk.threads.body_mut(room) else {
            return;
        };
        let results = &mut body.conversation.results;
        let before = results.len();
        results.retain(|one| {
            !(one.call
                && one.thread == thread
                && one.text.is_some()
                && !one.attempted
                && items.contains(&one.reply))
        });
        if results.len() != before {
            self.desk.threads.save_body(room);
        }
    }

    /// ■ on thread `thread`, for every bot of it but its lead: the round goes
    /// with no one told, its calls that wait leave, and each bot's turn
    /// stops. Whether anything was at work or to come.
    pub(super) fn desk_talk_stopped(&mut self, thread: u64) -> bool {
        let mut stopped = self.desk_talk_goes(thread);
        let Some(line) = self.desk.threads.line_mut(thread) else {
            return false;
        };
        let round = line.talk.as_mut().and_then(|talk| talk.round.take());
        let calls: Vec<u64> = round
            .iter()
            .flat_map(|round| &round.calls)
            .map(|call| call.item)
            .collect();
        let told = round.as_ref().and_then(|round| round.told);
        if stopped {
            // Nothing of it is owed to the room any more, as when the lead's
            // own turn is stopped.
            line.reporting = false;
        }
        if let Some(talk) = &mut line.talk {
            talk.for_room.retain(|item| !calls.contains(item));
        }
        let guests: Vec<(String, u64)> = line
            .guests()
            .map(|guest| (guest.bot.clone(), guest.line))
            .collect();
        for (bot, _) in &guests {
            if let Some(guest) = line.guest_of_mut(bot) {
                stopped |= !std::mem::take(&mut guest.owed).is_empty();
            }
        }
        if let Some(body) = self.desk.threads.body_mut(thread) {
            body.queued.retain(|message| Some(message.id) != told);
        }
        self.desk_room_call_gone(thread, &calls);
        for (_, guest) in guests {
            if let Some(body) = self.desk.threads.body_mut(guest) {
                body.queued.retain(|message| message.call.is_none());
                self.desk.threads.changed(guest);
            }
            stopped |= self.desk_stop_seat(guest, false).is_some();
        }
        stopped |= self.desk_away_stop(thread);
        self.desk.threads.changed(thread);
        stopped
    }

    /// The turn of the room's bot that took the lead's call `item` of thread
    /// `thread` ended without a call in that thread: it answered the operator
    /// in its own conversation. Alone in its round that ends the talk there;
    /// beside others it is that call's end.
    pub(super) fn desk_room_left_call(&mut self, thread: u64, item: u64) {
        let beside = self
            .desk
            .threads
            .line(thread)
            .and_then(round)
            .is_some_and(|round| round.calls.len() > 1);
        if beside {
            let why = IN_ROOM.into();
            self.desk_call_ends(thread, item, Some(CallEnd::Nothing { why }));
        } else if self
            .desk
            .threads
            .line(thread)
            .and_then(|line| line.talk.as_ref())
            .is_some_and(|talk| !talk.last_turn)
        {
            self.desk_talk_conclude(thread, item);
        }
    }

    /// The calls that are out as a start finds them: those a Hide from before
    /// rounds left are its lead's round, and one that nothing holds any more,
    /// since a stop of Hide came between its thread's file and its guest's,
    /// is owed the guest again. Asked once, as a start has its rooms.
    pub(super) fn desk_talk_settle_start(&mut self) {
        for (thread, bot, call) in self.desk_calls_of_before() {
            self.desk_call_out_again(thread, &bot, call);
        }
        for (thread, call) in self.desk_calls_out() {
            let Some(line) = self.desk.threads.line(thread) else {
                continue;
            };
            let seat = line.guest_of(&call.to).and_then(|guest| guest.seat_line());
            let Some(seat) = seat.and_then(|seat| self.desk.threads.line(seat)) else {
                continue;
            };
            if seat.turn.is_none()
                && !self.desk_left_at_work(seat.number)
                && self.desk_call_on(thread, &call.to) == Some(call.item)
                && let Some(guest) = self
                    .desk
                    .threads
                    .line_mut(thread)
                    .and_then(|line| line.guest_of_mut(&call.to))
            {
                guest.owed.insert(0, call.item);
                self.desk.threads.line_changed(thread);
            }
        }
    }
}

/// What a lead told of its round does next.
const YOURS: &str = "You lead this thread, and the operator reads your reply as its one answer: \
     give only the conclusion, short, in your own words, so that it can be understood read alone. \
     What the bots said stands right above it in the thread: do not repeat it at length. \
     To go on with a bot instead, run `hide thread call <bot> --body <text> --intent <key>` for \
     each you need, all in this turn, and end your turn. Only you ask the operator here, with \
     `hide thread ask`.";

/// Where call `call`'s bot said its last word on it.
fn said_at(call: &RoundCall) -> Option<u64> {
    match call.end {
        Some(CallEnd::Said { item }) => Some(item),
        _ => None,
    }
}

/// What bot `bot` said as item `item` of a thread: a reply, or a call of its
/// own.
fn words_of<'a>(item: &'a DeskItem, bot: &str) -> Option<&'a str> {
    let words = match item {
        DeskItem::Reply {
            bot: Some(writer),
            text,
            ..
        } if writer == bot => text,
        DeskItem::User {
            author: DeskThreadOpener::Bot { id, .. },
            text,
            ..
        } if id == bot => text,
        _ => return None,
    };
    Some(words.as_str()).filter(|words| !words.trim().is_empty())
}

#[cfg(test)]
mod tests;
