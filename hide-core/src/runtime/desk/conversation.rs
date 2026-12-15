//! A room is a source thread. Its stable number also keeps old hosts
//! allocating their own post numbers when they reopen the same store.
use crate::desk::{AdapterId, bots};
use crate::model::{
    DeskAgentState, DeskItem, DeskThreadBlocked, DeskThreadSend, DeskThreadSent, DeskThreadSource,
};
use crate::runtime::Runtime;

pub(super) fn number(bot: Option<&str>) -> u64 {
    let id = match bot {
        None | Some(bots::DEFAULT_BOT) => 0,
        Some(id) => bots::made_number(id).expect("a live made bot has a number"),
    };
    hide_kit::layout::DESK_CONVERSATION_BASE + id
}

impl Runtime {
    /// Switching a blocked room reuses the queue, including the message the
    /// previous process could not take. A seat cannot speak for both agents.
    pub(super) fn desk_continue_conversation(
        &mut self,
        send: &DeskThreadSend,
        agent: AdapterId,
    ) -> Result<Option<DeskThreadSent>, &'static str> {
        if send.source != Some(DeskThreadSource::Conversation)
            || send.ask.is_some()
            || send.again.is_some()
        {
            return Err("invalid_request");
        }
        let thread = send.thread.ok_or("thread_not_found")?;
        let (line, body) = self.desk.threads.parts(thread).ok_or("thread_not_found")?;
        if !line.is_conversation()
            || !matches!(
                self.desk_thread_blocked(line),
                Some(
                    DeskThreadBlocked::AgentOff
                        | DeskThreadBlocked::NotInstalled
                        | DeskThreadBlocked::SignedOut
                )
            )
            || line.agent == Some(agent)
            || self.desk_agent_state(agent) != DeskAgentState::Ready
            || self.desk.sign_in_refused.contains(&(agent, None))
        {
            return Err("agent_not_ready");
        }
        let seat = self.desk.seats.of(thread);
        if seat
            .and_then(|at| self.desk.seats.get(at))
            .is_some_and(|held| held.busy())
        {
            return Err("desk_thread_taken");
        }
        let waiting = body.queued.first().map(|message| message.id);
        let resume = send.text.trim().is_empty()
            && send.files.is_empty()
            && send.kept.is_empty()
            && send.staged == 0;
        if resume && waiting.is_none() {
            return Err("message_size");
        }
        if !resume {
            self.desk_thread_admits(
                Some(thread),
                (send.bot.as_deref(), send.source),
                send.text.trim(),
                &send.mentions,
                send.files.len() + send.staged + send.kept.len(),
                Some(agent),
            )?;
        }
        if send.check {
            return Ok(Some(DeskThreadSent {
                thread: 0,
                item: None,
            }));
        }
        if let Some(at) = seat {
            self.desk_seat_close(at, super::seats::Close::Changed);
        }
        let (line, body) = self
            .desk
            .threads
            .parts_mut(thread)
            .ok_or("thread_not_found")?;
        line.agent = Some(agent);
        line.model = None;
        line.effort = None;
        line.profile = None;
        line.profile_name = None;
        line.session = None;
        line.stopped = None;
        if resume {
            line.continued = send.intent.clone().zip(waiting);
        }
        let id = body.conversation.next_id();
        body.conversation.push(DeskItem::Profile {
            id,
            name: None,
            agent: Some(agent),
        });
        self.desk.threads.unbind_choice(thread);
        self.desk.threads.changed(thread);
        if resume {
            self.desk_changed();
            return Ok(Some(DeskThreadSent {
                thread,
                item: waiting,
            }));
        }
        Ok(None)
    }
}
