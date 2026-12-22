//! `지금 전달` (with-hide/hide#4185): a waiting message given to the turn that
//! runs, which reads it without ending. What waits stays the thread's line
//! (`ThreadBody::queued`); the message leaves it only once the agent said it
//! took it, and stands in the conversation where it came in that turn.
//!
//! Whether an agent can is what its session's `initialize` said
//! (`Seat::steers`), never its name. While the answer is on its way the seat
//! holds the message (`Seat::handing`) and the message its own mark on disk
//! (`DeskQueuedMessage::handing`), so a process or a Hide that ends meanwhile
//! leaves a message marked and held by no seat: one nobody can say was
//! taken, which stops the line and goes again only by the operator's press.

use hide_desk::commands::Kind;
use hide_desk::session::Steered;

use super::seat::{Hand, SeatOrder};
use super::{Order, sent_with_files};
use crate::desk::thread_store::ThreadLine;
use crate::model::{DeskItem, DeskQueuedMessage, DeskWaitingMessage};
use crate::runtime::Runtime;

impl Runtime {
    /// The message of thread `thread` on its way to the running turn.
    pub(super) fn desk_handing(&self, thread: u64) -> Option<u64> {
        let seat = self.desk.seats.of(thread)?;
        self.desk.seats.get(seat)?.handing
    }

    /// The seat whose running turn takes a message of thread `line` now: its
    /// agent takes one mid-turn, the turn answers a prompt of Hide's and is
    /// not being stopped, and the line neither stopped nor moves to another
    /// agent. A bot of another device runs in no seat of this machine.
    fn desk_takes_now(&self, line: &ThreadLine) -> Option<usize> {
        if line.paused || line.held() || line.switch.is_some() {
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
    /// and a hotkey message moves its conversation at its own turn.
    fn desk_deliverable(&self, line: &ThreadLine, message: &DeskQueuedMessage) -> bool {
        let Some(agent) = line.agent else {
            return false;
        };
        message.author.is_operator()
            && message.hotkey.is_none()
            && message.call.is_none()
            && !message.placed
            && !message.once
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
            failure: (message.handing && !delivering).then_some("uncertain"),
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
        if !self.desk.stored.settings.enabled {
            return Err("desk_off");
        }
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
        let text = sent_with_files(Kind::Message, words, &files);
        let node = self.own_node();
        let held = self
            .desk
            .seats
            .get_mut(seat)
            .ok_or("desk_not_deliverable")?;
        let grant = held.grant.ok_or("desk_not_deliverable")?;
        held.handing = Some(id);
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
    /// when the turn ends; with no word, the line stops at it.
    pub(super) fn desk_handed(&mut self, seat: usize, id: u64, steered: Steered) -> bool {
        let Some(held) = self.desk.seats.get_mut(seat) else {
            return false;
        };
        if held.handing != Some(id) {
            return false;
        }
        held.handing = None;
        let Some(thread) = held.thread else {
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
            Steered::Unknown => line.paused = true,
            Steered::Taken => {
                let message = body.queued.remove(at);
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
                // A turn ■ is ending keeps it as something it was given: the
                // words are not in the box, so they stay in the conversation.
                if let Some(turn) = held.turn.as_mut().filter(|turn| !turn.stopping) {
                    turn.delivered.push((id, message.to_agent));
                }
                self.desk_mark_item(thread, id);
            }
        }
        self.desk.threads.changed(thread);
        true
    }
}

#[cfg(test)]
mod tests;
