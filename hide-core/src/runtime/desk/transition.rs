//! Node `screen` deletes this file: it keeps the room before threads working
//! on `main` between the core's threads and the screen that draws them.
//!
//! The old room is one conversation: the newest thread's (PRD
//! hide-bot-threads, structure 4.3). Its box's `desk_send` is a reply to the
//! newest thread, or a new thread when there is none or the box chose
//! another agent than the newest runs (D-10); its model and effort are the
//! newest thread's when it runs the box's agent; `desk.conversation`,
//! `desk.host` and `desk.approvals_waiting` are that thread's, and the old
//! `desk_live` fields are its running turn's.

use super::super::Runtime;
use super::{DESK_QUEUED_MAX, DeskLiveTurn, SelectPayload, SendPayload, refused};
use crate::desk::thread_store::ThreadLine;
use crate::model::{DeskConversationSnapshot, DeskHostSnapshot, DeskHostState};

impl Runtime {
    /// The old box's message.
    pub(super) fn desk_transition_send(&mut self, payload: SendPayload) -> bool {
        let text = payload.text.trim();
        let agent = self.desk.stored.selection.agent;
        let newest = self.desk.threads.newest().filter(|thread| {
            self.desk.threads.body(*thread).is_some()
                && self
                    .desk
                    .threads
                    .line(*thread)
                    .is_some_and(|line| line.agent.is_none() || line.agent == agent)
        });
        let answer = match newest {
            Some(thread) => {
                self.desk_thread_reply(thread, text, payload.mentions, payload.files, payload.again)
            }
            None => self
                .desk_thread_post(text, payload.mentions, payload.files)
                .map(|_| ()),
        };
        match answer {
            Ok(()) => true,
            Err(code) => refused(code),
        }
    }

    /// The old box's choice: the next post's, and the newest thread's
    /// model and effort when it runs the box's agent.
    pub(super) fn desk_transition_select(&mut self, payload: SelectPayload) -> bool {
        let (model, effort) = (payload.model.clone(), payload.effort.clone());
        let changed = self.desk_select_next(payload);
        let agent = self.desk.stored.selection.agent;
        let Some(thread) = self.desk.threads.newest().filter(|thread| {
            self.desk.threads.body(*thread).is_some()
                && self
                    .desk
                    .threads
                    .line(*thread)
                    .is_some_and(|line| line.agent.is_some() && line.agent == agent)
        }) else {
            return changed;
        };
        let followed = (model.is_some() || effort.is_some())
            && self.desk_select(SelectPayload {
                thread: Some(thread),
                agent: None,
                model,
                effort,
            });
        changed || followed
    }

    /// The newest thread's body stays in memory while the old room shows it.
    pub(super) fn desk_transition_keeps(&self, thread: u64) -> bool {
        self.desk.threads.newest() == Some(thread)
    }

    /// The old room's host, conversation and waiting cards: the newest
    /// thread's, with the gone chips' pairs a refresh already read.
    pub(super) fn desk_transition_room(
        &self,
        moved: Option<&[(String, String)]>,
    ) -> (DeskHostSnapshot, DeskConversationSnapshot, usize) {
        let thread = self.desk.threads.newest();
        let seat = thread
            .and_then(|thread| self.desk.seats.of(thread))
            .and_then(|seat| self.desk.seats.get(seat));
        let host = DeskHostSnapshot {
            state: seat
                .and_then(|seat| seat.host.state)
                .unwrap_or(DeskHostState::Idle),
            detail: seat.and_then(|seat| seat.host.detail.clone()),
        };
        let body = thread.and_then(|thread| self.desk.threads.body(thread));
        let line = thread.and_then(|thread| self.desk.threads.line(thread));
        let cleared = thread.and_then(|thread| self.desk.cleared.get(&thread));
        let queued = body.map(|body| body.queued.clone()).unwrap_or_default();
        let conversation = DeskConversationSnapshot {
            generation: body.map_or(0, |body| body.conversation.generation),
            items: body
                .map(|body| {
                    let mut items = body.conversation.items.clone();
                    self.desk_fill_chips(&mut items, moved);
                    items
                })
                .unwrap_or_default(),
            dropped: body.map_or(0, |body| body.conversation.dropped),
            queued_max: DESK_QUEUED_MAX,
            queued_full: queued.len() >= DESK_QUEUED_MAX,
            queued_held: line.is_some_and(ThreadLine::held) && !queued.is_empty(),
            queued_paused: line.is_some_and(|line| line.paused) && !queued.is_empty(),
            queued_cleared: cleared.map(|cleared| crate::model::InputQueueCleared {
                count: cleared.messages.len(),
                until_unix_ms: cleared.until,
                refused: cleared.refused,
            }),
            queued,
        };
        (
            host,
            conversation,
            seat.map_or(0, |seat| seat.approvals.len()),
        )
    }

    /// The old `desk_live` fields: the newest thread's running turn.
    pub(super) fn desk_transition_live(&self) -> Option<DeskLiveTurn> {
        let thread = self.desk.threads.newest()?;
        let seat = self.desk.seats.get(self.desk.seats.of(thread)?)?;
        seat.turn
            .as_ref()
            .filter(|turn| turn.thread == thread)
            .map(super::live_turn)
    }
}

/// The newest thread's body is read at the start, before the lock, so the
/// old room shows its conversation.
pub(crate) fn desk_transition_restore(
    dir: &std::path::Path,
    restored: &mut crate::desk::thread_store::ThreadsRestored,
) {
    let Some(newest) = restored.index.lines.last().map(|line| line.number) else {
        return;
    };
    if restored.unreadable.is_some() || restored.bodies.contains_key(&newest) {
        return;
    }
    match crate::desk::thread_store::read_body(dir, newest) {
        Ok(Some(body)) => {
            restored.bodies.insert(newest, body);
        }
        Ok(None) => {
            if let Some(line) = restored.index.lines.last_mut() {
                let body = crate::desk::thread_store::ThreadBody::lost(line);
                restored.bodies.insert(newest, body);
                restored.rebuilt.push(newest);
            }
        }
        Err(error) => crate::diagnostic!(serde_json::json!({
            "component": "desk",
            "kind": "desk.thread_unreadable",
            "thread": newest,
            "error": error,
        })),
    }
}
