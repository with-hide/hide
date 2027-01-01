//! `지금 전달` (with-hide/hide#4185): a waiting message given to the turn that
//! runs, which reads it without ending. What waits stays the thread's line
//! (`ThreadBody::queued`); the message leaves it only once the agent said it
//! took it, and stands in the conversation where it came in that turn.
//!
//! Whether an agent can is what its session's `initialize` said
//! (`Seat::steers`), never its name. While the answer is on its way the seat
//! holds the message ([`Handing`]) and the message its own mark on disk
//! (`DeskQueuedMessage::handing`), so a process or a Hide that ends meanwhile
//! leaves a message marked and held by no seat: one nobody can say was
//! taken, which stops the line and goes again only by the operator's press.

use hide_desk::commands::Kind;
use hide_desk::session::Steered;

use super::checks::takes_checks;
use super::seat::{Hand, SeatOrder};
use super::{Delivered, Order, sent_with_files};
use crate::desk::thread_store::ThreadLine;
use crate::input_queue::Failure;
use crate::model::{DeskItem, DeskQueuedMessage, DeskWaitingMessage};
use crate::runtime::Runtime;

/// A waiting message on its way to a running turn (`Seat::handing`).
pub(super) struct Handing {
    thread: u64,
    message: u64,
    /// The process asked. Once the seat's is another or none, no answer
    /// comes any more ([`Runtime::desk_handing_settle`]).
    grant: u64,
    /// ■ was pressed on the turn meanwhile.
    pub(super) stopped: bool,
    /// The receipts of called bots' answers that go with it
    /// (`Runtime::desk_with_answers`), the turn's once the agent took it.
    answers: Vec<u64>,
}

impl Handing {
    /// Message `message` of thread `thread`, which an earlier Hide gave to the
    /// turn of the process `grant`.
    pub(super) fn again(thread: u64, message: u64, grant: u64) -> Self {
        Self {
            thread,
            message,
            grant,
            stopped: false,
            // Not known any more, so the next turn is given them again.
            answers: Vec::new(),
        }
    }
}

impl Runtime {
    /// The message of thread `thread` on its way to the running turn.
    pub(super) fn desk_handing(&self, thread: u64) -> Option<u64> {
        let held = self.desk.seats.get(self.desk.seats.of(thread)?)?;
        let handing = held.handing.as_ref()?;
        (held.grant == Some(handing.grant)).then_some(handing.message)
    }

    /// Lets go of every message whose agent's process went before it
    /// answered, however it went: nobody can say whether the agent took it,
    /// so its line stops at it. The one place that decides so, read before
    /// anything else goes.
    pub(super) fn desk_handing_settle(&mut self) -> bool {
        let gone: Vec<u64> = self
            .desk
            .seats
            .iter_mut()
            .filter_map(|(_, held)| {
                let grant = held.grant;
                held.handing.take_if(|handing| grant != Some(handing.grant))
            })
            .map(|handing| handing.thread)
            .collect();
        for thread in &gone {
            if let Some(line) = self.desk.threads.line_mut(*thread) {
                line.paused = true;
            }
            self.desk.threads.changed(*thread);
        }
        !gone.is_empty()
    }

    /// The seat whose running turn takes a message of thread `line` now: its
    /// agent takes one mid-turn, the turn answers a message rather than a
    /// command or work the agent began itself, ■ was not pressed on it, and
    /// the line neither is stopped nor moves to another agent. A bot of
    /// another device runs in no seat of this machine.
    fn desk_takes_now(&self, line: &ThreadLine) -> Option<usize> {
        if line.paused || line.switch.is_some() {
            return None;
        }
        let seat = self.desk.seats.of(line.number)?;
        let held = self.desk.seats.get(seat)?;
        let turn = held.turn.as_ref()?;
        (held.host.open
            && held.steers
            && held.handing.is_none()
            && !turn.own
            && !turn.stopping
            && turn.kind == Kind::Message)
            .then_some(seat)
    }

    /// Whether `message` is one `지금 전달` gives: words of the operator's
    /// that wait. A command of the agent's runs only as a prompt of its own,
    /// and a hotkey message moves its conversation at its own turn. One that
    /// stands in the conversation already would stand there twice, and one
    /// nobody can say was taken goes only by `보내기`.
    fn desk_deliverable(&self, line: &ThreadLine, message: &DeskQueuedMessage) -> bool {
        let Some(agent) = line.agent else {
            return false;
        };
        message.author.is_operator()
            && message.hotkey.is_none()
            && !message.placed
            && !message.handing
            && (message.to_agent.is_some()
                || hide_desk::commands::kind(agent, self.agent_commands_of(agent), &message.text)
                    == Kind::Message)
    }

    /// A waiting message as its thread's page shows it, without what only
    /// the agent reads of it (review S11).
    pub(super) fn desk_waiting_message(
        &self,
        line: &ThreadLine,
        message: &DeskQueuedMessage,
    ) -> DeskWaitingMessage {
        let delivering = self.desk_handing(line.number) == Some(message.id);
        DeskWaitingMessage {
            deliverable: self.desk_takes_now(line).is_some()
                && self.desk_deliverable(line, message),
            delivering,
            failure: (message.handing && !delivering).then_some(Failure::Uncertain),
            message: DeskQueuedMessage {
                to_agent: None,
                hotkey: None,
                turn: None,
                handing: false,
                ..message.clone()
            },
        }
    }

    /// `지금 전달` on message `id` of thread `thread`. A refusal leaves it
    /// waiting, as it was.
    pub(super) fn desk_deliver(&mut self, thread: u64, id: u64) -> Result<(), &'static str> {
        let line = self.desk.threads.line(thread).ok_or("thread_not_found")?;
        let seat = self.desk_takes_now(line).ok_or("desk_not_deliverable")?;
        let message = self
            .desk
            .threads
            .body(thread)
            .and_then(|body| body.queued.iter().find(|message| message.id == id))
            .filter(|message| self.desk_deliverable(line, message))
            .ok_or("desk_not_deliverable")?;
        let files: Vec<String> = message
            .attachments
            .iter()
            .map(|file| file.path.clone())
            .collect();
        let words = message.to_agent.as_ref().unwrap_or(&message.text).clone();
        let mut text = sent_with_files(Kind::Message, words, &files);
        let mut answers = Vec::new();
        if line.is_conversation() {
            let said = takes_checks(&message.author, message.to_agent.as_deref()).then_some(id);
            text = self.desk_with_checks(thread, text, said);
            (text, answers) = self.desk_with_answers(thread, text, true);
            // Those the turn was given as it began are its own already.
            if let Some(turn) = self
                .desk
                .seats
                .get(seat)
                .and_then(|held| held.turn.as_ref())
            {
                answers.retain(|item| !turn.kept.read.results.contains(item));
            }
        }
        let node = self.own_node();
        let held = self
            .desk
            .seats
            .get_mut(seat)
            .ok_or("desk_not_deliverable")?;
        let grant = held.grant.ok_or("desk_not_deliverable")?;
        held.handing = Some(Handing {
            thread,
            message: id,
            grant,
            stopped: false,
            answers,
        });
        if let Some(body) = self.desk.threads.body_mut(thread)
            && let Some(message) = body.queued.iter_mut().find(|message| message.id == id)
        {
            message.handing = true;
        }
        let receipt = self.desk.threads.changed_written(thread);
        self.order(Order::Seat(
            seat,
            SeatOrder::Hand(Box::new(Hand {
                message: id,
                grant,
                text,
                files,
                node,
                receipt,
            })),
        ));
        self.desk_changed();
        Ok(())
    }

    /// The agent's word on message `id`, given to the turn of `seat`: taken,
    /// it stands in the conversation where it came in that turn, as any
    /// message of the operator's; not taken, it waits as before and goes
    /// when the turn ends; with no word, the line stops at it. A turn ■
    /// ended meanwhile reads it no more, whatever the agent said: it waits
    /// in the line ■ stopped.
    pub(super) fn desk_handed(&mut self, seat: usize, id: u64, steered: Steered) -> bool {
        let Some(held) = self.desk.seats.get_mut(seat) else {
            return false;
        };
        let Some(Handing {
            thread,
            stopped,
            answers,
            ..
        }) = held.handing.take_if(|handing| handing.message == id)
        else {
            return false;
        };
        crate::diagnostic!(serde_json::json!({
            "component": "desk",
            "kind": "desk.message_steered",
            "seat": seat,
            "thread": thread,
            "outcome": match steered {
                Steered::Taken => "taken",
                Steered::NotTaken => "not_taken",
                Steered::Unknown => "unknown",
            },
        }));
        let Some((line, body)) = self.desk.threads.parts_mut(thread) else {
            return false;
        };
        let Some(at) = body.queued.iter().position(|message| message.id == id) else {
            return false;
        };
        match steered {
            Steered::NotTaken => body.queued[at].handing = false,
            Steered::Taken if stopped => body.queued[at].handing = false,
            Steered::Unknown => line.paused = true,
            Steered::Taken => {
                let message = body.queued.remove(at);
                if message.author.is_operator() {
                    line.operator_said(&message.text);
                }
                body.conversation.push(DeskItem::User {
                    id,
                    text: message.text,
                    at_ms: crate::links::now_ms(),
                    mentions: message.mentions,
                    attachments: message.attachments,
                    author: message.author,
                    intent: message.intent,
                    spoken: message.spoken,
                    call: None,
                });
                let to_agent = message.to_agent;
                if let Some(turn) = held.turn.as_mut() {
                    let after = turn.done();
                    turn.delivered.push(Delivered {
                        message: id,
                        to_agent: to_agent.clone(),
                        after,
                    });
                }
                self.desk_turn_keep(thread, |kept| {
                    kept.delivered.push((id, to_agent));
                    kept.read.results.extend(answers);
                });
                self.desk_mark_item(thread, id);
            }
        }
        self.desk.threads.changed(thread);
        true
    }
}

#[cfg(test)]
mod tests;
