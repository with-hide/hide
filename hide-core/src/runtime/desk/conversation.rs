//! A room is a source thread. Its stable number also keeps old hosts
//! allocating their own post numbers when they reopen the same store.
use crate::desk::{
    AdapterId, Initial,
    thread_store::{ThreadBody, ThreadLine, in_room::InRoom},
};
use crate::model::{
    DeskAgentState, DeskItem, DeskStartingMessage, DeskThreadAskedIn, DeskThreadCall,
    DeskThreadOpenedBy, DeskThreadOpener, DeskThreadOrigin, DeskThreadRow, DeskThreadSend,
    DeskThreadSent, DeskThreadSource, DeskThreadStart,
};
use crate::runtime::Runtime;

/// Thread `line` goes on with `pick` from its next turn, the messages that
/// wait included: a hotkey message's own pick (`DeskHotkeyAsk::pick`) is
/// what the small window showed when it was sent, so the explicit choice
/// replaces it in each, or the old agent's pick would take the turn back
/// (mission-163).
pub(super) fn go_on_with(
    line: &mut ThreadLine,
    body: &mut ThreadBody,
    pick: crate::model::DeskSelection,
) {
    for message in &mut body.queued {
        if let Some(ask) = &mut message.hotkey
            && ask.pick.is_some()
        {
            ask.pick = Some(pick.clone());
        }
    }
    // Back to the line's own agent there is nothing to wait for.
    if line.agent != pick.agent {
        line.switch = Some(pick);
    }
}

pub(super) fn number(bot: Option<&str>) -> Result<u64, &'static str> {
    crate::desk::bots::checked_conversation_number(bot).ok_or("desk_bot_unknown")
}

impl Runtime {
    /// Whether a message to `agent`'s account in `profile` waits for its
    /// sign-in: the agent itself refused one for it (`Desk::sign_in`), or,
    /// for a profile, the profile list its machine reads from the profile's
    /// own folder says it is signed out. Hide AI's read of the built-in
    /// account holds nothing: it asks the agent's sign-in command in hided's
    /// own environment, which can say signed out while the agent, run in the
    /// account's environment, answers. A signed-out agent is so started once
    /// and its refusal holds the rest, every thread of that account.
    pub(super) fn desk_login_blocked(&self, agent: AdapterId, profile: Option<&str>) -> bool {
        self.desk_sign_in_word(agent, profile) == Some(false)
            || profile.is_some()
                && self.desk_profile_refusal(agent, profile)
                    == Some(crate::model::DeskProfileRefusal::SignedOut)
    }

    /// What the agent itself last said of this account's sign-in, if it said
    /// anything this run (`Desk::sign_in`).
    pub(super) fn desk_sign_in_word(
        &self,
        agent: AdapterId,
        profile: Option<&str>,
    ) -> Option<bool> {
        self.desk
            .sign_in
            .get(&(agent, profile.map(str::to_owned)))
            .copied()
    }

    /// Both the admission check before committing attachments and the send
    /// itself keep a blocked box writable. No process starts for a hold, nor
    /// while this machine still looks for its agents, its Hide just started:
    /// the message waits in the seat line for that, as an automation's does.
    pub(super) fn desk_message_agent(
        &self,
        agent: AdapterId,
        profile: Option<&str>,
        waits: bool,
        automation: bool,
    ) -> Result<Option<crate::desk::thread_store::ThreadStopped>, &'static str> {
        let state = self.desk_agent_state(agent);
        if !automation
            && !Self::desk_takes_message(state)
            && !(waits
                && matches!(
                    state,
                    DeskAgentState::Off | DeskAgentState::CliMissing | DeskAgentState::Checking
                ))
        {
            return Err("agent_not_ready");
        }
        if let Some(refusal) = self.desk_profile_refusal(agent, profile)
            && !(waits && refusal == crate::model::DeskProfileRefusal::SignedOut)
        {
            return Err(refusal.code());
        }
        Ok((waits && self.desk_login_blocked(agent, profile))
            .then_some(crate::desk::thread_store::ThreadStopped::SignIn))
    }

    /// A positive sign-in change releases only that account's waiting
    /// messages. An unrelated catalog refresh or an open session is no proof.
    pub(super) fn desk_resume_accounts(&mut self, catalog: &[super::CatalogAgent]) -> bool {
        let confirmed: Vec<_> = catalog
            .iter()
            .flat_map(super::CatalogAgent::signed_in_accounts)
            .filter(|account| {
                !self
                    .desk
                    .catalog
                    .iter()
                    .flat_map(super::CatalogAgent::signed_in_accounts)
                    .any(|old| old == *account)
            })
            .collect();
        for &(agent, profile) in &confirmed {
            self.desk_signed_in(agent, profile);
        }
        !confirmed.is_empty()
    }

    /// Another agent chosen for a thread, in the room and in a work thread,
    /// at any time (mission-163 switch): the choice waits on its line
    /// ([`ThreadLine::switch`]) while the thread's agent, session, stop and
    /// waiting messages stay as they are, and its next turn, after the one
    /// under way ends, opens the new agent's session with the handover
    /// (`desk_switch_opened` moves the thread once it opened). The same
    /// agent again drops a choice still waiting. Refused for an agent that
    /// cannot take a message now; whether the line changed.
    pub(super) fn desk_switch_choose(
        &mut self,
        thread: u64,
        pick: crate::model::DeskSelection,
    ) -> Result<bool, &'static str> {
        let agent = pick.agent.ok_or("agent_not_ready")?;
        if self.desk_away_leads(thread) {
            // Its agent is its bot's, on that device.
            return Err("agent_not_ready");
        }
        let line = self.desk.threads.line(thread).ok_or("thread_not_found")?;
        if line.agent == Some(agent) {
            let Some(line) = self.desk.threads.line_mut(thread) else {
                return Err("thread_not_found");
            };
            let dropped = line.switch.take().is_some();
            if dropped {
                self.desk.threads.changed(thread);
            }
            return Ok(dropped);
        }
        if self.desk_agent_state(agent) != DeskAgentState::Ready
            || self.desk_login_blocked(agent, pick.profile.as_deref())
        {
            return Err("agent_not_ready");
        }
        if let Some(refusal) = self.desk_profile_refusal(agent, pick.profile.as_deref()) {
            return Err(refusal.code());
        }
        let Some(line) = self.desk.threads.line_mut(thread) else {
            return Err("thread_not_found");
        };
        if line.switch.as_ref() == Some(&pick) {
            return Ok(false);
        }
        crate::diagnostic!(serde_json::json!({
            "component": "desk",
            "kind": "desk.switch_chosen",
            "thread": thread,
            "agent": agent.as_str(),
            "from": line.agent.as_ref().map(AdapterId::as_str),
        }));
        line.switch = Some(pick);
        self.desk.threads.changed(thread);
        Ok(true)
    }

    /// The session of the agent chosen for thread `thread` opened: the
    /// thread runs on it from now, the old session goes, and the
    /// conversation says so once (`여기부터`, W5). Nothing moved before
    /// this, so an open that failed left the old agent and session.
    pub(super) fn desk_switch_opened(&mut self, thread: u64) {
        let Some(line) = self.desk.threads.line(thread) else {
            return;
        };
        let Some(switch) = line.switch.clone() else {
            return;
        };
        let Some(agent) = switch.agent else {
            return;
        };
        let other = line.agent != Some(agent);
        let name = switch
            .profile
            .as_deref()
            .map(|id| self.desk_profile_name(agent, id));
        let Some((line, body)) = self.desk.threads.parts_mut(thread) else {
            return;
        };
        line.agent = Some(agent);
        line.model = switch.model;
        line.effort = switch.effort;
        line.profile = switch.profile;
        line.profile_name.clone_from(&name);
        line.session = None;
        line.stopped = None;
        line.switch = None;
        let id = body.conversation.next_id();
        body.conversation.push(DeskItem::Profile {
            id,
            name,
            agent: other.then_some(agent),
        });
        crate::diagnostic!(serde_json::json!({
            "component": "desk",
            "kind": "desk.switch_opened",
            "thread": thread,
            "agent": agent.as_str(),
        }));
        self.desk.threads.unbind_choice(thread);
        self.desk.threads.changed(thread);
    }

    /// The open of the agent chosen for thread `thread` failed: the choice
    /// goes and the thread stays on its agent and session, its message
    /// back first in line (W6), held until the operator tries again or
    /// goes on where it was. Whether it was that open.
    pub(super) fn desk_switch_failed(&mut self, thread: u64, agent: AdapterId) -> bool {
        let Some((line, body)) = self.desk.threads.parts_mut(thread) else {
            return false;
        };
        if line
            .switch
            .as_ref()
            .is_none_or(|switch| switch.agent != Some(agent))
        {
            return false;
        }
        line.switch = None;
        if line.stopped.is_none() {
            line.stopped = Some(crate::desk::thread_store::ThreadStopped::Process);
        }
        // A hotkey message that picked the agent that failed goes on where
        // the conversation is, so `다시 시작` resumes its session rather
        // than try that agent again (review S5); a new pick tries again.
        for message in &mut body.queued {
            if let Some(ask) = &mut message.hotkey
                && ask
                    .pick
                    .as_ref()
                    .is_some_and(|pick| pick.agent == Some(agent))
            {
                ask.pick = None;
            }
        }
        crate::diagnostic!(serde_json::json!({
            "component": "desk",
            "kind": "desk.switch_failed",
            "thread": thread,
            "agent": agent.as_str(),
        }));
        self.desk.threads.changed(thread);
        true
    }

    /// `다른 에이전트로 이어 가기` on a thread or the room, blocked or not
    /// (`continue_with`): the choice waits as the bar's does
    /// (`desk_switch_choose`), and an empty send goes on with the message
    /// that waits, once by its intent (W6), or, on a thread stopped at its
    /// agent's limit, with the message that turn was cut in.
    pub(super) fn desk_continue_thread(
        &mut self,
        send: &DeskThreadSend,
        agent: AdapterId,
        surface: Option<crate::product_analytics::ActiveSurface>,
    ) -> Result<Option<DeskThreadSent>, &'static str> {
        if send
            .source
            .is_some_and(|source| source != DeskThreadSource::Conversation)
            || send.ask.is_some()
            || send.again.is_some()
        {
            return Err("invalid_request");
        }
        let thread = send.thread.ok_or("thread_not_found")?;
        let (line, body) = self.desk.threads.parts(thread).ok_or("thread_not_found")?;
        // The agent the next turn already runs on is no other; the line's own
        // one, while another waits, is a way back (review S3).
        if line.runs_next().0 == Some(agent)
            || self.desk_agent_state(agent) != DeskAgentState::Ready
            || self.desk_login_blocked(agent, None)
        {
            return Err("agent_not_ready");
        }
        let waiting = body
            .queued
            .first()
            .map(|message| message.id)
            .or_else(|| self.desk_pending_result(line));
        let resume = send.text.trim().is_empty()
            && send.files.is_empty()
            && send.kept.is_empty()
            && send.staged == 0;
        // Stopped at its agent's limit, the message it was cut in goes on
        // ahead of what waits.
        let cut = resume && line.stopped_limit().is_some();
        if resume && waiting.is_none() && !cut {
            return Err("message_size");
        }
        if !resume {
            self.desk_thread_admits(
                Some(thread),
                (send.bot.as_deref(), send.source),
                send.text.trim(),
                &send.mentions,
                send.files.len() + send.staged + send.kept.len(),
                Some(&crate::model::DeskSelection {
                    agent: Some(agent),
                    ..Default::default()
                }),
            )?;
        }
        if send.check {
            return Ok(Some(DeskThreadSent {
                thread: 0,
                item: None,
            }));
        }
        let pick = crate::model::DeskSelection {
            agent: Some(agent),
            ..Default::default()
        };
        self.desk_switch_choose(thread, pick.clone())?;
        if let Some((line, body)) = self.desk.threads.parts_mut(thread) {
            go_on_with(line, body, pick);
            if resume {
                line.continued = send.intent.clone().zip(waiting);
            }
        }
        self.desk.threads.changed(thread);
        if cut {
            self.desk_thread_retry(thread, None, surface)
                .map_err(|code| match code.as_str() {
                    "desk_queued_full" => "desk_queued_full",
                    "thread_not_found" => "thread_not_found",
                    _ => "invalid_request",
                })?;
            let last = self.desk.threads.body(thread).map(|body| {
                let sent = body
                    .conversation
                    .items
                    .iter()
                    .rev()
                    .find_map(|item| match item {
                        DeskItem::User { id, .. } => Some(*id),
                        _ => None,
                    });
                let waits = body.queued.first().map(|message| message.id);
                waits.or(sent).unwrap_or(body.head.item)
            });
            if let Some(line) = self.desk.threads.line_mut(thread) {
                line.continued = send.intent.clone().zip(last);
                self.desk.threads.line_changed(thread);
            }
            return Ok(Some(DeskThreadSent {
                thread,
                item: last.filter(|_| send.source.is_some()),
            }));
        }
        if resume {
            self.desk_changed();
            return Ok(Some(DeskThreadSent {
                thread,
                item: waiting.filter(|_| send.source.is_some()),
            }));
        }
        Ok(None)
    }

    /// `새 주제로 시작` in bot room `room` (mission-163), from the room's
    /// more menu on a computer or a phone: the operator's alone, since the
    /// agent has no command for it (operator decision 2026-12-17). While a turn runs the divider waits for it
    /// to end ([`ThreadLine::topic_due`]), so it stands after that reply and
    /// before the messages waiting behind it; asked again before it stands,
    /// or with nothing said since the last one, it changes nothing. Only
    /// the room has a new topic: a work thread is one job.
    pub(super) fn desk_new_topic(&mut self, room: u64) -> Result<bool, &'static str> {
        let line = self.desk.threads.line(room).ok_or("thread_not_found")?;
        if line.source != Some(DeskThreadSource::Conversation) {
            return Err("desk_conversation_only");
        }
        if line.topic_due {
            return Ok(false);
        }
        let running = self
            .desk
            .seats
            .of(room)
            .and_then(|at| self.desk.seats.get(at))
            .is_some_and(|held| held.turn.is_some());
        if !running {
            return Ok(self.desk_place_topic(room));
        }
        let Some(line) = self.desk.threads.line_mut(room) else {
            return Err("thread_not_found");
        };
        line.topic_due = true;
        self.desk.threads.changed(room);
        Ok(true)
    }

    /// Places room `room`'s divider (`DeskItem::Topic`), the one boundary
    /// carry, the summary and the screen read: its session ends, so its
    /// next message opens a new one on the same agent, model, effort and
    /// profile that is carried nothing from before it; its record, Memory,
    /// threads and their results stay. Whether one was placed.
    pub(super) fn desk_place_topic(&mut self, room: u64) -> bool {
        let Some((line, body)) = self.desk.threads.parts_mut(room) else {
            return false;
        };
        let due = std::mem::take(&mut line.topic_due);
        // The operator moved on from a turn an end of Hide cut, whose
        // question goes with it (`cut.rs`).
        if line.cut_turn().is_some() {
            line.turn = None;
            line.unheard = None;
        }
        // Nothing said since the last divider, a model line or a notice
        // aside, is the topic already begun.
        let begun = match body.conversation.items.iter().rev().find(|item| {
            matches!(
                item,
                DeskItem::Topic { .. } | DeskItem::User { .. } | DeskItem::Reply { .. }
            )
        }) {
            Some(DeskItem::Topic { .. }) => true,
            Some(_) => false,
            None => body.conversation.archive.empty(),
        };
        if begun {
            if due {
                self.desk.threads.changed(room);
            }
            return false;
        }
        let id = body.conversation.next_id();
        body.conversation.push(DeskItem::Topic {
            id,
            at_ms: crate::links::now_ms(),
        });
        line.session = None;
        self.desk_answers_passed(room);
        crate::diagnostic!(serde_json::json!({
            "component": "desk",
            "kind": "desk.topic_placed",
            "thread": room,
            "item": id,
        }));
        self.desk.threads.unbind_choice(room);
        self.desk.threads.set_context(room, None);
        self.desk.threads.changed(room);
        // The room's process ends with its session, so nothing of the topic
        // before (an answer of its own, a choice sent to it, its grant)
        // stands past the divider; its turn, if any, has already ended.
        if let Some(seat) = self.desk.seats.of(room)
            && self
                .desk
                .seats
                .get(seat)
                .is_some_and(|held| held.turn.is_none())
        {
            self.desk_seat_close(seat, super::seats::Close::Changed);
        }
        true
    }

    /// A divider asked for while thread `thread`'s turn ran stands now that
    /// it ended.
    pub(super) fn desk_place_due_topic(&mut self, thread: u64) {
        if self
            .desk
            .threads
            .line(thread)
            .is_some_and(|line| line.topic_due)
        {
            self.desk_place_topic(thread);
        }
    }

    /// Capture the tail while the owner holds it. Even a draft started far
    /// back reads the location map and the older parts off the runtime lock.
    pub(crate) fn desk_initial(
        &self,
        call: &DeskThreadCall,
    ) -> Option<impl FnOnce() -> Result<Initial, String> + use<>> {
        let DeskThreadCall::Send(send) = call else {
            return None;
        };
        if send.thread.is_some() || send.source.is_some() || self.desk_sent_before(send).is_some() {
            return None;
        }
        let bot = self.desk.bots.live(send.bot.as_deref()).ok()?;
        let room = self
            .desk
            .threads
            .by_source(&bot.id, DeskThreadSource::Conversation);
        let (item, valid) = match send.start {
            Some(DeskThreadStart::Message { conversation, item }) => {
                (Some(item), room == Some(conversation))
            }
            _ => (None, true),
        };
        let dir = self.desk.threads.dir();
        let prepared = room
            .and_then(|n| self.desk.threads.body(n))
            .map(|body| body.initial(item, send.check));
        Some(move || {
            if !valid {
                return Err("thread_not_found".into());
            }
            match prepared {
                Some(load) => load(dir.as_deref()),
                None if room.is_none() => Ok(Initial::default()),
                None => Err("desk_conversation_unreadable".into()),
            }
        })
    }

    /// Bot `named`'s conversation, made empty at `at_ms` when it has none
    /// yet: a post placed there and a result returned there need one. Its
    /// number.
    pub(super) fn desk_room_made(
        &mut self,
        named: Option<String>,
        at_ms: u64,
    ) -> Result<u64, &'static str> {
        let room = number(named.as_deref())?;
        if self.desk.threads.line(room).is_none() {
            let bot = self.desk.bots.owner(named.as_deref()).to_owned();
            let name = self.desk_bot_name(&bot).ok_or("desk_bot_unknown")?;
            let own = self.desk_post_selection(&bot, None);
            let mut centre = ThreadLine::centre(named, &name, own, at_ms);
            centre.number = room;
            centre.profile_name = centre
                .agent
                .zip(centre.profile.as_deref())
                .map(|(agent, id)| self.desk_profile_name(agent, id));
            let empty = ThreadBody::centre(&centre);
            self.desk.threads.insert(centre, empty);
        }
        Ok(room)
    }

    /// A direct post is visible in the room but never enters its prompt
    /// queue. A draft instead points back to the exact item already there.
    pub(super) fn desk_place_post(
        &mut self,
        line: &mut ThreadLine,
        body: &mut ThreadBody,
        initial: Initial,
        hands_out: bool,
    ) -> Result<(), &'static str> {
        let room = number(line.bot.as_deref())?;
        let automation = line.opener.automation().is_some();
        let (item, asked_in) = if let Some(item) = initial.start {
            if matches!(line.opener, DeskThreadOpener::Bot { .. }) {
                (
                    self.desk_work_anchor(room)?,
                    DeskThreadAskedIn::Conversation,
                )
            } else {
                (item, DeskThreadAskedIn::Thread)
            }
        } else {
            self.desk_room_made(line.bot.clone(), body.head.at_ms)?;
            if self.desk.threads.retry_full_history(room) {
                return Err("desk_thread_unsaved");
            }
            let centre = self
                .desk
                .threads
                .body_mut(room)
                .ok_or("desk_conversation_unreadable")?;
            let item = centre.place(&body.head, line);
            self.desk.threads.save_body(room);
            (
                item,
                if automation {
                    DeskThreadAskedIn::Thread
                } else {
                    DeskThreadAskedIn::Conversation
                },
            )
        };
        line.reporting = asked_in == DeskThreadAskedIn::Conversation;
        line.origin = Some(DeskThreadOrigin {
            conversation: room,
            item,
            asked_in,
            opened_by: if matches!(line.opener, DeskThreadOpener::Bot { .. }) {
                DeskThreadOpenedBy::Bot
            } else if automation {
                DeskThreadOpenedBy::Automation
            } else {
                DeskThreadOpenedBy::Operator
            },
        });
        line.in_room = match line.origin {
            Some(DeskThreadOrigin {
                asked_in: DeskThreadAskedIn::Conversation,
                opened_by: DeskThreadOpenedBy::Operator,
                ..
            }) if line.lead.is_some() || hands_out => Some(InRoom {
                asks: line.head_item.into_iter().collect(),
                ..InRoom::default()
            }),
            _ => None,
        };
        line.head_is_start = initial.start.is_none();
        body.conversation.initial = initial.carried;
        Ok(())
    }

    pub(super) fn desk_page_threads(
        &self,
        line: &ThreadLine,
        items: &[DeskItem],
        budget: usize,
    ) -> (Vec<DeskThreadRow>, bool) {
        if !line.is_conversation() {
            return (Vec::new(), false);
        }
        let ids: std::collections::HashSet<_> = items.iter().map(DeskItem::id).collect();
        // A reply of the main bot that tells threads' results is headed by
        // their names, and a thread's start may be on an older page or in
        // no message: their rows come with the page that holds the reply.
        let named: std::collections::HashSet<u64> = items
            .iter()
            .filter_map(|item| match item {
                DeskItem::Reply { told_threads, .. } => Some(told_threads.iter().copied()),
                _ => None,
            })
            .flatten()
            .collect();
        let mut left = budget.saturating_sub(items.iter().map(DeskItem::text_bytes).sum());
        let mut rows = Vec::new();
        let facts = self.desk_all_thread_facts();
        for child in self.desk.threads.listed().filter(|child| {
            child
                .origin
                .is_some_and(|o| o.conversation == line.number && ids.contains(&o.item))
                || (named.contains(&child.number) && child.bot == line.bot)
        }) {
            let row = self.desk_thread_row_of(
                child,
                facts
                    .get(&child.number)
                    .unwrap_or(&super::threads::Facts::default()),
            );
            let len = serde_json::to_vec(&row).map_or(usize::MAX, |v| v.len());
            if len > left || rows.len() == crate::model::DESK_THREAD_PAGE_ITEMS {
                return (rows, true);
            }
            rows.push(row);
            left -= len;
        }
        (rows, false)
    }

    /// The origin is the only address. Keep it independent of any copy
    /// of the first request an older host may have rewritten.
    pub(super) fn desk_starting_message(
        &self,
        line: &ThreadLine,
    ) -> Option<impl FnOnce() -> Option<DeskStartingMessage> + use<>> {
        let origin = line.origin?;
        let room = self.desk.threads.body(origin.conversation)?;
        let id = self.desk.bots.owner(line.bot.as_deref());
        if room.bot != line.bot
            || !self
                .desk
                .threads
                .line(origin.conversation)?
                .is_conversation()
        {
            return None;
        }
        let named = |id: &str, name: String| DeskThreadOpener::Bot {
            id: id.to_owned(),
            name,
        };
        let mut bots = vec![named(id, self.desk_bot_name(id)?)];
        bots.extend(
            self.desk
                .bots
                .list
                .live()
                .map(|bot| named(&bot.id, bot.name.clone())),
        );
        let away = self.snapshot.desk.iter().flat_map(|desk| &desk.device_bots);
        bots.extend(away.map(|bot| named(&bot.id, bot.name.clone())));
        let live = room
            .conversation
            .items
            .iter()
            .any(|item| item.id() == origin.item);
        let recent = live.then(|| room.starting_message(None, origin.item, &bots));
        let older = (!live).then(|| room.parts_only());
        let dir = self.desk.threads.dir();
        Some(move || {
            recent.unwrap_or_else(|| older?.starting_message(dir.as_deref(), origin.item, &bots))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::seat::{SeatReport, TurnOutcome};
    use super::super::tests::{event, listed, opened, sent};
    use super::super::thread_call::tests::{call, started};
    use crate::desk::AdapterId;
    use crate::model::DeskItem;
    use crate::runtime::Runtime;
    use serde_json::json;

    /// Mission-163, review S2, M1: a new topic in an idle room ends the
    /// room's process with its session, so nothing of the earlier topic can
    /// answer past the divider; asked again with only a model line since, it
    /// places no second divider.
    #[test]
    fn a_new_topic_ends_the_room_s_process_and_a_model_line_begins_no_second_one() {
        use super::super::Order;
        use super::super::seat::SeatOrder;
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = started(root.path());
        call(
            &mut runtime,
            json!({"send":{"text":"pay by card","source":"conversation","intent":"pay"}}),
        )
        .unwrap();
        let first = sent(&received);
        let room = first.thread;
        opened(&mut runtime, AdapterId::CLAUDE);
        runtime.test_seat_report(SeatReport::TurnEnded {
            tag: first.tag,
            outcome: TurnOutcome::Done,
        });
        assert!(runtime.desk.seats.of(room).is_some());
        call(&mut runtime, json!({"topic":{}})).unwrap();
        assert!(
            received
                .try_iter()
                .any(|order| matches!(order, Order::Seat(_, SeatOrder::End))),
            "the room's process ends"
        );
        assert!(runtime.desk.seats.of(room).is_none());
        let topics = |runtime: &crate::runtime::Runtime| {
            runtime
                .desk
                .threads
                .body(room)
                .unwrap()
                .conversation
                .items
                .iter()
                .filter(|item| matches!(item, DeskItem::Topic { .. }))
                .count()
        };
        assert_eq!(topics(&runtime), 1);
        assert!(event(
            &mut runtime,
            "desk_select",
            json!({"thread": room, "model": "opus"})
        ));
        call(&mut runtime, json!({"topic":{}})).unwrap();
        assert_eq!(topics(&runtime), 1);
    }

    /// Mission-163, G5, N3: in the room a command its agent listed that its
    /// definition names as starting the session over stays in the record
    /// with a notice pointing to `새 주제로 시작` and starts no turn; the same
    /// words quoted in a sentence, a restart the agent does not list, a
    /// `left_out` command as before, and the same command in a work thread
    /// each go as they did.
    #[test]
    fn a_restart_command_in_the_room_points_to_a_new_topic_and_goes_anywhere_else() {
        use super::super::Order;
        use super::super::seat::SeatOrder;
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = started(root.path());
        runtime.test_restarts(&["clear", "new"]);
        listed(&mut runtime, AdapterId::CLAUDE, &["clear", "compact"]);
        let room = |text: &str| json!({"send":{"text":text,"source":"conversation","intent":text}});
        call(&mut runtime, room("hello")).unwrap();
        let first = sent(&received);
        let number = first.thread;
        opened(&mut runtime, AdapterId::CLAUDE);
        runtime.test_seat_report(SeatReport::TurnEnded {
            tag: first.tag,
            outcome: TurnOutcome::Done,
        });
        call(&mut runtime, room("/clear")).unwrap();
        assert!(
            received
                .try_iter()
                .all(|order| !matches!(order, Order::Seat(_, SeatOrder::Send(_)))),
            "the restart starts no turn"
        );
        let items = &runtime
            .desk
            .threads
            .body(number)
            .unwrap()
            .conversation
            .items;
        assert!(
            items
                .iter()
                .any(|item| matches!(item, DeskItem::User { text, .. } if text == "/clear"))
        );
        assert!(items.iter().any(|item| matches!(
            item,
            DeskItem::Notice {
                notice: crate::model::DeskNotice::RestartInRoom,
                ..
            }
        )));
        assert!(runtime.desk.threads.body(number).unwrap().queued.is_empty());
        for words in ["what does /clear do?", "/new"] {
            call(&mut runtime, room(words)).unwrap();
            let went = sent(&received);
            assert_eq!(went.text, words, "{words} goes");
            runtime.test_seat_report(SeatReport::TurnEnded {
                tag: went.tag,
                outcome: TurnOutcome::Done,
            });
        }
        // A work thread is one job: its agent's command waits to go there
        // as any message does.
        let work = call(&mut runtime, json!({"send":{"text":"work"}})).unwrap()["thread"]
            .as_u64()
            .unwrap();
        call(
            &mut runtime,
            json!({"send":{"thread":work,"text":"/clear","intent":"c"}}),
        )
        .unwrap();
        let body = runtime.desk.threads.body(work).unwrap();
        assert!(body.queued.iter().any(|message| message.text == "/clear"));
        assert!(!body.conversation.items.iter().any(|item| matches!(
            item,
            DeskItem::Notice {
                notice: crate::model::DeskNotice::RestartInRoom,
                ..
            }
        )));
    }

    /// Mission-163, N1: `새 주제로 시작` pressed while the room answers
    /// stands after that answer and before the message that waited behind
    /// it; the room's next session opens on the same agent carried nothing
    /// from before it, and a second press with nothing said since places no
    /// second divider. Only the operator starts a new topic: the agent has
    /// no command for it (operator decision 2026-12-17).
    #[test]
    fn a_new_topic_pressed_while_the_room_answers_stands_after_the_answer_and_carries_nothing() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, rx) = started(root.path());
        call(
            &mut runtime,
            json!({"send":{"text":"pay by card, never send the invoice","source":"conversation"}}),
        )
        .unwrap();
        let first = sent(&rx);
        let room = first.thread;
        opened(&mut runtime, first.adapter);
        let topics = |runtime: &crate::runtime::Runtime| {
            runtime
                .desk
                .threads
                .body(room)
                .unwrap()
                .conversation
                .items
                .iter()
                .filter(|item| matches!(item, DeskItem::Topic { .. }))
                .count()
        };
        for _ in 0..2 {
            assert_eq!(
                call(&mut runtime, json!({"topic":{}})).unwrap(),
                json!({"thread": room})
            );
        }
        assert_eq!(topics(&runtime), 0, "it waits for the answer to end");
        call(
            &mut runtime,
            json!({"send":{"text":"plan a trip","source":"conversation","intent":"trip"}}),
        )
        .unwrap();
        runtime.test_seat_report(SeatReport::TurnEnded {
            tag: first.tag,
            outcome: TurnOutcome::Done,
        });
        let next = sent(&rx);
        assert_eq!(
            (next.adapter, next.text.as_str()),
            (first.adapter, "plan a trip")
        );
        assert!(next.resume.is_none(), "a new session");
        assert!(
            next.fresh_words(&runtime)
                .is_none_or(|words| !words.contains("pay by card")),
            "nothing of the earlier topic is carried"
        );
        assert!(next.recent.threads.is_empty());
        let items = &runtime.desk.threads.body(room).unwrap().conversation.items;
        let at = |find: &dyn Fn(&DeskItem) -> bool| items.iter().position(find);
        let paid = at(
            &|item| matches!(item, DeskItem::User { text, .. } if text.starts_with("pay by card")),
        );
        let divider = at(&|item| matches!(item, DeskItem::Topic { .. }));
        let trip = at(&|item| matches!(item, DeskItem::User { text, .. } if text == "plan a trip"));
        let reply = at(&|item| matches!(item, DeskItem::Reply { .. }));
        assert!(
            paid < divider && divider < trip && reply.is_none_or(|reply| Some(reply) < divider),
            "{paid:?} {reply:?} {divider:?} {trip:?}"
        );
        assert_eq!(topics(&runtime), 1);
        assert!(!runtime.desk.threads.line(room).unwrap().topic_due);
        // Pressed again with nothing said since: still one divider.
        assert_eq!(
            call(&mut runtime, json!({"topic":{}})).unwrap(),
            json!({"thread": room})
        );
        assert_eq!(topics(&runtime), 1);
    }

    /// Mission-163: a divider asked for while the room answered and a
    /// restart before that answer ended still stands before the next
    /// message; after it, a restart and a change of agent carry nothing
    /// from before it, while a thread opened from a message before it still
    /// knows the conversation up to that message.
    #[test]
    fn a_new_topic_holds_across_a_restart_and_a_change_of_agent_and_an_earlier_message_still_branches()
     {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = started(root.path());
        call(
            &mut runtime,
            json!({"send":{"text":"pay by card, never send the invoice","source":"conversation","intent":"pay"}}),
        )
        .unwrap();
        let first = sent(&received);
        let room = first.thread;
        opened(&mut runtime, AdapterId::CLAUDE);
        assert_eq!(
            call(&mut runtime, json!({"topic":{}})).unwrap(),
            json!({"thread": room})
        );
        assert!(runtime.desk.threads.line(room).unwrap().topic_due);
        runtime.desk.threads.test_saved();
        drop(runtime);
        // Hide starts again before that answer ended.
        let (mut runtime, received) = started(root.path());
        assert!(runtime.desk.threads.line(room).unwrap().topic_due);
        let paid = runtime
            .desk
            .threads
            .body(room)
            .unwrap()
            .conversation
            .items
            .iter()
            .find(|item| matches!(item, DeskItem::User { text, .. } if text.starts_with("pay by card")))
            .map(DeskItem::id)
            .unwrap();
        // Another agent for the room, then the next message.
        assert!(event(
            &mut runtime,
            "desk_select",
            json!({"thread": room, "agent": "pi"})
        ));
        call(
            &mut runtime,
            json!({"send":{"text":"plan a trip","source":"conversation","intent":"trip"}}),
        )
        .unwrap();
        let trip = sent(&received);
        assert_eq!(
            (trip.adapter, trip.text.as_str()),
            (AdapterId::PI, "plan a trip")
        );
        assert_eq!(trip.place, hide_desk::Place::Conversation);
        assert!(
            trip.fresh_words(&runtime)
                .is_none_or(|words| !words.contains("pay by card")),
            "nothing before the divider is carried"
        );
        let items = &runtime.desk.threads.body(room).unwrap().conversation.items;
        let divider = items
            .iter()
            .position(|item| matches!(item, DeskItem::Topic { .. }))
            .expect("the divider stands");
        let asked = items
            .iter()
            .position(|item| matches!(item, DeskItem::User { text, .. } if text == "plan a trip"))
            .unwrap();
        assert!(divider < asked);
        opened(&mut runtime, AdapterId::PI);
        runtime.test_seat_report(SeatReport::TurnEnded {
            tag: trip.tag,
            outcome: TurnOutcome::Done,
        });
        assert_eq!(
            runtime.desk.threads.line(room).unwrap().agent,
            Some(AdapterId::PI)
        );
        // A thread from the message before the divider knows it, and only
        // up to it.
        call(
            &mut runtime,
            json!({"send":{"text":"which card?","start":{"conversation":room,"item":paid},"intent":"branch"}}),
        )
        .unwrap();
        let branch = sent(&received);
        assert_eq!(branch.place, hide_desk::Place::Thread(branch.thread));
        let carried = branch.carried.expect("the branch's start");
        assert!(carried.contains("pay by card") && !carried.contains("plan a trip"));
    }

    /// Mission-163 fix ①: a post made beside the room is a work thread and
    /// its turn says so, carrying the room's words as the room's; after a
    /// restart the thread's next turn still says it is that work thread.
    #[test]
    fn a_post_from_the_room_answers_as_its_work_thread_before_and_after_a_restart() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = started(root.path());
        call(
            &mut runtime,
            json!({"send":{"text":"never send the invoice","source":"conversation","intent":"room"}}),
        )
        .unwrap();
        let room = sent(&received);
        assert_eq!(room.place, hide_desk::Place::Conversation);
        opened(&mut runtime, room.adapter);
        runtime.test_seat_report(SeatReport::TurnEnded {
            tag: room.tag,
            outcome: TurnOutcome::Done,
        });
        let post = call(
            &mut runtime,
            json!({"send":{"text":"add a line to the notes","intent":"post"}}),
        )
        .unwrap()["thread"]
            .as_u64()
            .unwrap();
        let posted = sent(&received);
        assert_eq!(
            (posted.thread, posted.place),
            (post, hide_desk::Place::Thread(post))
        );
        assert!(
            posted
                .carried
                .as_deref()
                .is_some_and(|words| words.contains("never send the invoice")),
            "the room's words, which the seat tells as the room's"
        );
        let seat = runtime.desk.seats.of(post).expect("the post's seat");
        super::super::tests::opened_in(&mut runtime, seat, posted.adapter);
        runtime.desk_report(super::super::Report::Seat(
            seat,
            SeatReport::TurnEnded {
                tag: posted.tag,
                outcome: TurnOutcome::Done,
            },
        ));
        runtime.desk.threads.test_saved();
        drop(runtime);
        let (mut runtime, received) = started(root.path());
        call(
            &mut runtime,
            json!({"send":{"thread":post,"text":"and one more","intent":"more"}}),
        )
        .unwrap();
        let again = sent(&received);
        assert_eq!(
            (again.thread, again.place),
            (post, hide_desk::Place::Thread(post))
        );
    }

    #[test]
    fn a_damaged_conversation_refuses_new_work_but_keeps_its_threads_writable() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = started(root.path());
        let first = call(&mut runtime, json!({"send":{"text":"earlier"}})).unwrap();
        sent(&received);
        let thread = first["thread"].as_u64().unwrap();
        let room = hide_kit::layout::DESK_CONVERSATION_BASE;
        let path = hide_kit::layout::desk_thread_file(&runtime.desk.threads.dir().unwrap(), room);
        drop(runtime);
        let original = std::fs::read(&path).unwrap();
        std::fs::write(&path, b"{").unwrap();
        for turn in 1..=2 {
            let (mut runtime, _received) = started(root.path());
            assert_eq!(
                call(&mut runtime, json!({"read":{"thread":room}})),
                Err("desk_conversation_unreadable".into())
            );
            for send in [
                json!({"text":"here","source":"conversation"}),
                json!({"text":"direct","start":"new"}),
                json!({"text":"older","intent":"draft","start":{"conversation":room,"item":1}}),
                json!({"text":"reply","thread":room}),
            ] {
                assert_eq!(
                    call(&mut runtime, json!({"send":send})),
                    Err("desk_conversation_unreadable".into())
                );
            }
            let page = call(&mut runtime, json!({"read":{"thread":thread}})).unwrap();
            assert_eq!(page["head"]["text"], "earlier");
            call(
                &mut runtime,
                json!({"send":{"thread":thread,"text":format!("answer {turn}")}}),
            )
            .unwrap();
            drop(runtime);
            assert_eq!(std::fs::read(&path).unwrap(), b"{");
        }
        std::fs::write(&path, original).unwrap();
        let (mut runtime, _received) = started(root.path());
        let page = call(&mut runtime, json!({"read":{"thread":room}})).unwrap();
        assert_eq!(page["items"][0]["text"], "earlier");
        assert_eq!(page["threads"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn a_rooms_dot_and_settings_follow_its_bot() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, rx) = started(root.path());
        call(
            &mut runtime,
            json!({"send":{"source":"conversation","text":"hello"}}),
        )
        .unwrap();
        let first = sent(&rx);
        let room = first.thread;
        opened(&mut runtime, first.adapter);
        assert!(runtime.test_seat_report(SeatReport::Text {
            tag: first.tag,
            text: "hi".into(),
        }));
        runtime.test_seat_report(SeatReport::TurnEnded {
            tag: first.tag,
            outcome: TurnOutcome::Done,
        });
        let agent = runtime.desk.threads.line(room).unwrap().agent;
        runtime.compose_desk_threads();
        let bot = &runtime.snapshot.desk_threads.as_ref().unwrap().bots[0];
        assert!(bot.unread);
        assert_eq!(bot.counts.active, 0);
        assert!(runtime.desk_bot_seen("hide"));
        assert!(!runtime.snapshot.desk_threads.as_ref().unwrap().bots[0].unread);
        runtime
            .desk_bot_edit(
                serde_json::from_value(
                    json!({"id":"hide","name":"Inbox","agent":agent,"model":"new"}),
                )
                .unwrap(),
            )
            .unwrap();
        let line = runtime.desk.threads.line(room).unwrap();
        assert_eq!(line.agent, agent);
        assert_eq!(line.text, "Inbox");
        assert_eq!(line.model.as_deref(), Some("new"));
    }

    /// mission-181: a conversation already open is told a changed answer
    /// style with its next message, once.
    #[test]
    fn an_open_conversation_follows_a_changed_answer_style_on_its_next_turn() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, rx) = started(root.path());
        let turn = |runtime: &mut Runtime, text: &str| {
            call(
                runtime,
                json!({"send":{"source":"conversation","text":text}}),
            )
            .unwrap();
            let send = sent(&rx);
            opened(runtime, send.adapter);
            runtime.test_seat_report(SeatReport::TurnEnded {
                tag: send.tag,
                outcome: TurnOutcome::Done,
            });
            (send.retell, send.bot.brief.answer_style)
        };
        turn(&mut runtime, "hello");
        assert_eq!(turn(&mut runtime, "again"), (false, String::new()));
        for (style, retell) in [
            ("Speak casually.", true),
            ("Speak casually.", false),
            ("", true),
        ] {
            call(
                &mut runtime,
                json!({"bot_edit":{"id":"hide","answer_style":style}}),
            )
            .unwrap();
            assert_eq!(turn(&mut runtime, "next"), (retell, style.to_owned()));
        }
    }

    /// Operator 2026-12-18: the room's conversation is its bot's own work.
    /// Talked to there, the bot is at work as a thread at work is: the one
    /// item of the notice list that breathes its tile stands the
    /// conversation in 작업 중; its answer, come while no window showed the
    /// room, is a line to read in 읽을 것, as a thread's finished reply is.
    #[test]
    fn the_room_at_work_breathes_its_bot_and_its_unread_answer_is_a_line_to_read() {
        use crate::agent_state::notice_table::NoticeKind;
        use crate::agent_state::notices::{Memo, NoticePlace};
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, rx) = started(root.path());
        call(
            &mut runtime,
            json!({"send":{"source":"conversation","text":"hello"}}),
        )
        .unwrap();
        let first = sent(&rx);
        let room = first.thread;
        opened(&mut runtime, first.adapter);
        let notices = |runtime: &mut super::Runtime| -> Vec<NoticeKind> {
            runtime.compose_desk_sections();
            runtime.snapshot_delta_payload(0);
            Memo::default()
                .compose(&runtime.snapshot)
                .items
                .iter()
                .filter(
                    |item| matches!(item.place, NoticePlace::Bot { thread, .. } if thread == room),
                )
                .map(|item| item.kind)
                .collect()
        };
        let lists = |runtime: &super::Runtime| {
            let section = runtime.snapshot.desk_threads.as_deref().unwrap();
            (section.active.clone(), section.reads.clone())
        };
        assert_eq!(notices(&mut runtime), vec![NoticeKind::BotThreadWorking]);
        assert_eq!(lists(&runtime), (vec![room], vec![]));

        assert!(runtime.test_seat_report(SeatReport::Text {
            tag: first.tag,
            text: "hi".into(),
        }));
        runtime.test_seat_report(SeatReport::TurnEnded {
            tag: first.tag,
            outcome: TurnOutcome::Done,
        });
        assert_eq!(
            notices(&mut runtime),
            vec![NoticeKind::BotThreadUnreadReply]
        );
        assert_eq!(lists(&runtime), (vec![], vec![room]));
    }

    #[test]
    fn editing_words_during_an_answer_refreshes_the_same_session_once() {
        use super::super::seat::{SeatReport, TurnOutcome};
        use super::super::tests::opened;
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, rx) = started(root.path());
        let send = |runtime: &mut super::Runtime, text| {
            call(
                runtime,
                json!({"send":{"source":"conversation","text":text}}),
            )
            .unwrap();
            sent(&rx)
        };
        let first = send(&mut runtime, "first");
        opened(&mut runtime, first.adapter);
        call(
            &mut runtime,
            json!({"bot_edit":{"id":"hide","words":"use short answers"}}),
        )
        .unwrap();
        let finish = |runtime: &mut super::Runtime, tag| {
            runtime.test_seat_report(SeatReport::TurnEnded {
                tag,
                outcome: TurnOutcome::Done,
            });
        };
        finish(&mut runtime, first.tag);
        let next = send(&mut runtime, "next");
        assert_eq!(next.thread, first.thread);
        assert_eq!(next.resume.as_deref(), Some("claude-session"));
        assert!(next.retell);
        assert_eq!(next.bot.brief.words, "use short answers");
        finish(&mut runtime, next.tag);
        assert!(!send(&mut runtime, "third").retell);
    }

    #[test]
    fn cancelling_a_bot_draft_removes_its_line_without_returning_its_words() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, rx) = started(root.path());
        call(&mut runtime, json!({"send":{"text":"busy"}})).unwrap();
        sent(&rx);
        let room = super::number(None).unwrap();
        let send = |text: &str| json!({"send":{"text":text,"start":{"conversation":room,"item":1},"intent":text}});
        call(&mut runtime, send("bot words")).unwrap();
        runtime
            .desk
            .threads
            .line_mut(2)
            .unwrap()
            .origin
            .as_mut()
            .unwrap()
            .opened_by = crate::model::DeskThreadOpenedBy::Bot;
        call(&mut runtime, send("other")).unwrap();
        let before = runtime.desk.threads.rev(room);
        let got = call(&mut runtime, json!({"cancel":{"thread":2}})).unwrap();
        assert_eq!(got, json!({"text":"","mentions":[],"kept":[]}));
        assert!(runtime.desk.threads.rev(room) > before);
        let page = call(&mut runtime, json!({"read":{"thread":room}})).unwrap();
        assert_eq!(page["items"].as_array().unwrap().len(), 1);
        assert_eq!(page["threads"].as_array().unwrap().len(), 2);
        assert_eq!(page["items"][0]["text"], "busy");
    }

    #[test]
    fn the_shortcut_posts_once_and_an_older_draft_takes_only_its_prefix() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, rx) = started(root.path());
        runtime.desk.stored.settings.threads_cap = Some(4);
        let post = json!({"send":{"text":"start here","start":"new","intent":"fast"}});
        let first = call(&mut runtime, post.clone()).unwrap();
        assert_eq!(first, call(&mut runtime, post).unwrap());
        let work = sent(&rx);
        assert_eq!(work.thread, first["thread"]);
        let page = call(&mut runtime, json!({"read":first})).unwrap();
        let origin = &page["row"]["origin"];
        assert_eq!(origin["asked_in"], "conversation");
        assert_eq!(page["head"]["is_start"], true);
        let schema: serde_json::Value =
            serde_json::from_str(include_str!("../../../../contracts/hided-ws.schema.json"))
                .unwrap();
        let defs = &schema["$defs"];
        let keys = |object: &serde_json::Value| {
            object
                .as_object()
                .unwrap()
                .keys()
                .cloned()
                .collect::<std::collections::BTreeSet<_>>()
        };
        let required = |object: &serde_json::Value| {
            serde_json::from_value::<std::collections::BTreeSet<String>>(object["required"].clone())
                .unwrap()
        };
        let links = &defs["deskThreadPageLinks"]["properties"];
        assert_eq!(
            keys(links),
            keys(&json!({"start":null,"threads":[],"threads_more":true}))
        );
        assert_eq!(keys(&page["start"]), required(&links["start"]));
        assert_eq!(keys(origin), required(&defs["deskThreadOrigin"]));
        assert_eq!(
            page["head"]["is_start"],
            defs["deskThreadHeadFlags"]["properties"]["is_start"]["const"]
        );
        use crate::model::DeskThreadSource::*;
        assert_eq!(
            defs["deskThreadPlace"]["enum"],
            json!([Conversation, Hotkey, Connection, Program, Terminal])
        );
        assert!(
            defs["deskThreadOpener"]["oneOf"]
                .as_array()
                .unwrap()
                .iter()
                .any(|shape| shape["properties"]["kind"]["const"] == "bot")
        );
        let room = origin["conversation"].as_u64().unwrap();
        assert!(runtime.desk.seats.of(room).is_none());
        let item = origin["item"].as_u64().unwrap();
        call(
            &mut runtime,
            json!({"send":{"text":"later","start":"new","intent":"second"}}),
        )
        .unwrap();
        let _later = sent(&rx);
        let draft = json!({"send":{"text":"details","start":{"conversation":room,"item":item},"intent":"draft"}});
        let second = call(&mut runtime, draft.clone()).unwrap();
        assert_eq!(second, call(&mut runtime, draft).unwrap());
        let draft = sent(&rx);
        assert!(runtime.desk_recent_threads(draft.thread).threads.is_empty());
        let carry = draft.carried.unwrap();
        assert!(carry.contains("start here") && !carry.contains("Earlier messages"));
        assert!(!carry.contains("later"));
        let page = call(&mut runtime, json!({"read":second})).unwrap();
        assert_eq!(page["start"]["text"], "start here");
        assert_eq!(page["row"]["origin"]["asked_in"], "thread");
        assert_eq!(page["head"]["text"], "details");
        assert!(page["head"]["is_start"].is_null());
        let centre = call(&mut runtime, json!({"read":{"thread":room,"through":item}})).unwrap();
        assert_eq!(centre["items"].as_array().unwrap().len(), 2);
        assert_eq!(centre["threads"].as_array().unwrap().len(), 3);
        assert_eq!(
            call(
                &mut runtime,
                json!({"send":{"text":"nested","start":{"conversation":work.thread,"item":1},"intent":"nested"}})
            ),
            Err("thread_not_found".into())
        );
    }
}
