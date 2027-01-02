//! A turn an end of Hide cut (ADR 0074): Hide asks the
//! person once, as the thread's one question, whether its bot goes on with
//! it, and never goes on by itself. It is the question about lost work of a
//! bot of another device (`away.rs`), with the same two answers.

use serde_json::json;

use super::super::Runtime;
use super::ask::{AskOf, mark_replaced};
use super::away::{asks_room, lost_words};
use crate::desk::thread_store::away::is_away;
use crate::desk::thread_store::turn::{ThreadTurn, cut_id};
use crate::desk::thread_store::{RunTurnEnd, ThreadAsk, ThreadLine};
use crate::model::{DeskItem, DeskQueuedMessage};

/// How a bot goes on with work a stop took: nothing it did outside twice.
pub(super) const LOOK_FIRST: &str = "look at how far it got before you do anything over, and do \
                                     nothing that reached outside a second time (a mail, a push, \
                                     a payment).";

/// What an end of this Hide did to a turn.
pub(super) const CUT_HERE: &str =
    "Hide stopped in the middle of your last turn here, and that turn was cut.";

/// `had`, some of which the turn that was cut had been given already
/// (`ThreadBody::given`), as it is given again: its end is marked, since what
/// follows it is new.
pub(super) fn given_again(had: &str) -> String {
    format!(
        "[{CUT_HERE} It had what comes below, so part of it may be done: {LOOK_FIRST}]\n{}\n\
         [What that turn had ends here.]",
        had.trim_end()
    )
}

/// Whether `ask` is Hide's question about a turn cut on this machine.
pub(super) fn asks_of_cut(ask: &ThreadAsk) -> bool {
    ask.lost.is_some() && !ask.by.as_deref().is_some_and(is_away)
}

impl Runtime {
    /// The line whose seat `ask` of thread `line` is about: its guest's, or
    /// its own. None for a guest that takes no part any more.
    fn desk_cut_line(line: &ThreadLine, by: Option<&str>) -> Option<u64> {
        match by {
            None => Some(line.number),
            Some(by) => line.guest_of(by)?.seat_line(),
        }
    }

    /// Whether the turn question `ask` of thread `line` is about is still cut.
    pub(super) fn desk_still_cut(&self, line: &ThreadLine, ask: &ThreadAsk) -> bool {
        Self::desk_cut_line(line, ask.by.as_deref())
            .and_then(|seat| self.desk.threads.line(seat)?.cut_turn())
            .is_some_and(|(_, cut)| Some(cut) == ask.lost)
    }

    /// Lets go of the cut turns nobody is asked about. One of a run that
    /// goes, as the automations' book says, fails the run, whose report tells
    /// its end; a turn after its run was told is the thread's own. One that
    /// was `woken` is given again.
    fn desk_cut_runs(&mut self) -> bool {
        let over: Vec<(u64, bool)> = self
            .desk
            .threads
            .lines()
            .filter_map(|line| {
                let turn = line.turn.filter(|turn| turn.cut.is_some())?;
                let run = line
                    .run
                    .as_ref()
                    .is_some_and(|run| self.automation_run_at(line.number, run.item).is_some());
                (run || turn.woken).then_some((line.number, run))
            })
            .collect();
        for &(thread, run) in &over {
            if let Some(line) = self.desk.threads.line_mut(thread) {
                match run {
                    true => line.turn_ends(RunTurnEnd::Failed),
                    false => line.turn = None,
                }
            }
            self.desk.threads.line_changed(thread);
        }
        !over.is_empty()
    }

    /// Stands the question of each cut turn that has none, and takes down
    /// one whose turn is no longer cut (its bot left the thread). A guest's
    /// stands in the thread it takes part in, under its name. Whether any
    /// moved.
    pub(super) fn desk_cut_asks(&mut self) -> bool {
        let over_already = self.desk_cut_runs();
        let threads = &self.desk.threads;
        let over: Vec<(u64, u64)> = threads
            .lines()
            .filter(|line| threads.body(line.number).is_some())
            .flat_map(|line| {
                line.waiting_asks()
                    .filter(|ask| asks_of_cut(ask) && !self.desk_still_cut(line, ask))
                    .map(|ask| (line.number, ask.item))
            })
            .collect();
        let cut: Vec<u64> = threads
            .lines()
            .filter(|line| line.cut_turn().is_some() && threads.body(line.number).is_some())
            .map(|line| line.number)
            .collect();
        let mut changed = over_already || !over.is_empty();
        for (thread, item) in over {
            if let Some((line, body)) = self.desk.threads.parts_mut(thread) {
                line.drop_ask(item);
                mark_replaced(body, item);
            }
            self.desk.threads.changed(thread);
        }
        for seat in cut {
            changed |= self.desk_cut_ask(seat);
        }
        changed
    }

    fn desk_cut_ask(&mut self, seat: u64) -> bool {
        let Some(line) = self.desk.threads.line(seat) else {
            return false;
        };
        let Some((turn, cut)) = line.cut_turn() else {
            return false;
        };
        let by = line.host_here().and(line.lead.clone());
        let thread = line.host_here().unwrap_or(seat);
        let Some((host, _)) = self.desk.threads.parts(thread) else {
            return false;
        };
        if host
            .waiting_asks()
            .any(|ask| asks_of_cut(ask) && ask.by == by)
        {
            return false;
        }
        // A question of its own from that turn still waits: the answer goes
        // on with the work, as with a bot of another device.
        let own = host.open_asks().any(|ask| {
            ask.by == by
                && ask.lost.is_none()
                && ask.call.is_none()
                && ask.screen.is_none()
                && ask.at_ms >= turn.at_ms
        });
        if own {
            if let Some(line) = self.desk.threads.line_mut(seat) {
                line.turn = None;
            }
            self.desk.threads.line_changed(seat);
            return true;
        }
        // The main conversation holds several questions, a thread one.
        if !host.is_conversation() && !asks_room(host) {
            return false;
        }
        let asker = by
            .clone()
            .unwrap_or_else(|| self.desk.bots.owner(host.seat_bot()).to_owned());
        let name = self.desk_talk_name(Some(host), &asker);
        let (question, choices) = lost_words(self.interface_language(), &name);
        let of = AskOf {
            by,
            lost: Some(cut),
            ..AskOf::default()
        };
        let asked = self.desk_place_ask(thread, &question, &choices, None, None, of);
        crate::diagnostic!(json!({
            "component": "desk",
            "kind": "desk.turn_cut",
            "thread": thread,
            "seat_line": seat,
            "refused": asked.as_ref().err(),
        }));
        asked.is_ok()
    }

    /// The person answered, as item `item` of thread `thread`, Hide's
    /// question about the turn of bot `bot` that was cut: `choice` 0 has it
    /// go on, ahead of what waits; 1 leaves it, and nothing is sent; words
    /// of their own go in its place.
    pub(super) fn desk_cut_answered(
        &mut self,
        thread: u64,
        bot: &str,
        item: u64,
        choice: Option<u32>,
    ) -> Result<(), &'static str> {
        let host = self.desk.threads.line(thread).ok_or("thread_not_found")?;
        let guest = Self::desk_cut_line(host, Some(bot));
        let seat = guest.unwrap_or(thread);
        let Some((turn, cut)) = self.desk.threads.line(seat).and_then(ThreadLine::cut_turn) else {
            return Ok(());
        };
        // A guest that may never have got its message has not read what the
        // thread said before it either.
        if guest.is_some()
            && !turn.prompted
            && let Some(line) = self.desk.threads.line_mut(thread)
            && let Some(guest) = line.guest_of_mut(bot)
        {
            guest.read = 0;
        }
        if guest.is_none()
            && let Some(line) = self.desk.threads.line_mut(thread)
        {
            // Left, it is told of nothing.
            line.unheard = line
                .unheard
                .or(turn.message.filter(|_| !turn.prompted))
                .filter(|_| choice != Some(1));
        }
        let next = match choice {
            Some(0) => self
                .desk_cut_message(thread, guest, turn)
                .or_else(|| self.desk_cut_words(thread, guest, item)),
            Some(_) => None,
            // What the bot may never have been told goes before the words that
            // go in its place.
            None => self.desk_cut_words(thread, guest, item).map(|mut words| {
                let told = (guest.is_none() && !turn.prompted)
                    .then(|| self.desk_told_again(thread, turn.message?))
                    .flatten()
                    .and_then(|told| told.to_agent);
                if let Some(told) = told {
                    let own = words.to_agent.unwrap_or_default();
                    words.to_agent = Some(format!("{told}\n\n{own}"));
                }
                words
            }),
        };
        if choice.is_none_or(|choice| choice == 0) && next.is_none() {
            return Err("item_not_found");
        }
        let (line, body) = self
            .desk
            .threads
            .parts_mut(seat)
            .ok_or("thread_not_found")?;
        body.hear(&cut_id(cut), Some(item));
        line.turn = None;
        match next {
            Some(message) => {
                let once = line.paused;
                body.queued.insert(0, DeskQueuedMessage { once, ..message });
            }
            // As ■ does: nothing of it is owed to the conversation.
            None => line.reporting = false,
        }
        let agent = line.runs_next().0;
        if guest.is_some()
            && let Some(guest) = self
                .desk
                .threads
                .line_mut(thread)
                .and_then(|line| line.guest_of_mut(bot))
        {
            guest.read = guest.read.max(item);
        }
        self.desk.threads.changed(seat);
        self.desk.threads.changed(thread);
        // The lead left its work, and with it what its calls were for.
        let calls = self.desk.threads.line(thread);
        let calls = calls.and_then(|line| line.talk.as_ref()?.round.as_ref());
        if guest.is_none() && choice == Some(1) && calls.is_some() {
            self.desk_talk_stopped(thread);
        }
        if let Some(agent) = agent.filter(|_| choice != Some(1)) {
            self.desk_fetch_adapter(seat, agent);
        }
        crate::diagnostic!(json!({
            "component": "desk",
            "kind": "desk.cut_answered",
            "thread": thread,
            "seat_line": seat,
            "choice": choice,
        }));
        self.desk_changed();
        Ok(())
    }

    /// The message cut turn `turn` answered, handed again as it was, with
    /// what became of it: a bot's call, so its reply still ends the talk of
    /// thread `thread`, and any message its agent may never have got. `guest`
    /// is the line of the guest whose turn it was, which holds a copy of what
    /// the thread says. None for a message its agent has, which is not sent
    /// twice.
    fn desk_cut_message(
        &self,
        thread: u64,
        guest: Option<u64>,
        turn: ThreadTurn,
    ) -> Option<DeskQueuedMessage> {
        let message = turn.message?;
        if guest.is_none()
            && let Some(told) = self.desk_told_again(thread, message)
        {
            return Some(told);
        }
        let items = &self
            .desk
            .threads
            .body(guest.unwrap_or(thread))?
            .conversation
            .items;
        let own = items.iter().find(|one| one.id() == message)?.clone();
        let DeskItem::User { call: called, .. } = &own else {
            return None;
        };
        if called.is_none() && turn.prompted {
            return None;
        }
        let there = match guest {
            None => message,
            Some(_) => self.desk_handed_item(thread, &own)?,
        };
        // What reached the agent in place of its words, the window it was
        // asked over among it, is kept with the turn: the item does not say.
        let as_it_went = self
            .desk
            .threads
            .body(guest.unwrap_or(thread))
            .and_then(|body| body.kept_of(&turn))
            .and_then(|kept| kept.message.clone())
            .filter(|kept| kept.id == message && called.is_none());
        let (worded, hotkey) = as_it_went.map_or((None, None), |kept| (kept.to_agent, kept.hotkey));
        let prompt = match worded {
            Some(worded) => worded,
            None => self.desk_worded_after_cut(thread, there, guest, true)?,
        };
        let DeskItem::User {
            id,
            text,
            mentions,
            attachments,
            author,
            intent,
            spoken,
            call,
            ..
        } = own
        else {
            return None;
        };
        Some(DeskQueuedMessage {
            id,
            text,
            at_ms: crate::links::now_ms(),
            mentions,
            attachments,
            once: false,
            to_agent: Some(prompt),
            author,
            intent,
            hotkey,
            turn: None,
            spoken,
            call,
            placed: true,
            handing: false,
        })
    }

    /// `sent`, which goes to the agent of thread `thread` with `message` in
    /// a session that goes on, with the messages before it that the session
    /// may never have got (`ThreadLine::unheard`): a new one is handed the
    /// conversation, which holds them.
    pub(super) fn desk_with_unheard(
        &self,
        thread: u64,
        sent: String,
        goes_on: bool,
        message: Option<&DeskQueuedMessage>,
    ) -> String {
        let first = self.desk.threads.line(thread).and_then(|line| line.unheard);
        let (Some(first), Some(body), true) = (first, self.desk.threads.body(thread), goes_on)
        else {
            return sent;
        };
        let next = message.map(|message| message.id).filter(|id| *id != 0);
        let missed: Vec<String> = body
            .conversation
            .items
            .iter()
            .skip_while(|item| item.id() != first)
            .take_while(|item| Some(item.id()) != next)
            .filter_map(|item| match item {
                DeskItem::User {
                    id,
                    text,
                    attachments,
                    call,
                    ..
                } if (*id == first || call.is_none())
                    && !matches!(self.desk_lost_answer(thread, *id), Some(Some(_))) =>
                {
                    let files: Vec<String> =
                        attachments.iter().map(|file| file.path.clone()).collect();
                    let kind = hide_desk::commands::Kind::Message;
                    Some(super::sent_with_files(kind, text.clone(), &files))
                }
                _ => None,
            })
            .collect();
        if missed.is_empty() {
            return sent;
        }
        format!(
            "[This was written to you before, and Hide stopped before you may have got it:]\n{}\n\
             [What was written before ends here.]\n\n{sent}",
            missed.join("\n\n")
        )
    }

    /// The person's answer `item` of thread `thread`, worded for the bot
    /// whose turn was cut: the thread's own reads it where it stands, a
    /// guest on its own line.
    fn desk_cut_words(
        &self,
        thread: u64,
        guest: Option<u64>,
        item: u64,
    ) -> Option<DeskQueuedMessage> {
        let prompt = self.desk_worded_after_cut(thread, item, guest, false)?;
        let items = &self.desk.threads.body(thread)?.conversation.items;
        items.iter().find_map(|one| match one {
            DeskItem::User {
                id,
                text,
                mentions,
                attachments,
                author,
                spoken,
                ..
            } if *id == item => Some(DeskQueuedMessage {
                id: guest.map_or(item, |_| 0),
                text: text.clone(),
                at_ms: crate::links::now_ms(),
                mentions: mentions.clone(),
                attachments: attachments.clone(),
                once: false,
                to_agent: Some(prompt.clone()),
                author: author.clone(),
                intent: None,
                hotkey: None,
                turn: None,
                spoken: *spoken,
                call: None,
                placed: guest.is_none(),
                handing: false,
            }),
            _ => None,
        })
    }
}

#[cfg(test)]
mod tests;
