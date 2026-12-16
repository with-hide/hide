//! A room is a source thread. Its stable number also keeps old hosts
//! allocating their own post numbers when they reopen the same store.
use crate::desk::{
    AdapterId, Initial,
    thread_store::{ThreadBody, ThreadLine},
};
use crate::model::{
    DeskAgentState, DeskItem, DeskStartingMessage, DeskThreadAskedIn, DeskThreadBlocked,
    DeskThreadCall, DeskThreadOpenedBy, DeskThreadOpener, DeskThreadOrigin, DeskThreadRow,
    DeskThreadSend, DeskThreadSent, DeskThreadSource, DeskThreadStart,
};
use crate::runtime::Runtime;

pub(super) fn number(bot: Option<&str>) -> Result<u64, &'static str> {
    crate::desk::bots::checked_conversation_number(bot).ok_or("desk_bot_unknown")
}

impl Runtime {
    /// Whether a message to `agent`'s account in `profile` waits for its
    /// sign-in: the agent's own last word on it (`Desk::sign_in`), else the
    /// read of its login, the profile list's for a profile and Hide AI's for
    /// the built-in account.
    pub(super) fn desk_login_blocked(&self, agent: AdapterId, profile: Option<&str>) -> bool {
        if let Some(signed_in) = self.desk_sign_in_word(agent, profile) {
            return !signed_in;
        }
        match profile {
            Some(_) => {
                self.desk_profile_refusal(agent, profile)
                    == Some(crate::model::DeskProfileRefusal::SignedOut)
            }
            None => {
                self.catalog_provider(agent.catalog().id)
                    .and_then(super::signed_in)
                    == Some(false)
            }
        }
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
    /// itself keep a blocked box writable. No process starts for a hold.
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
            && !(waits && matches!(state, DeskAgentState::Off | DeskAgentState::CliMissing))
        {
            return Err("agent_not_ready");
        }
        // A profile read signed out is the agent's word to outrank too: one
        // whose message turn was answered takes the message.
        if let Some(refusal) = self.desk_profile_refusal(agent, profile)
            && !(refusal == crate::model::DeskProfileRefusal::SignedOut
                && (waits || self.desk_sign_in_word(agent, profile) == Some(true)))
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

    /// Switching a blocked thread reuses the queue, including the message the
    /// previous process could not take. A seat cannot speak for both agents.
    pub(super) fn desk_continue_thread(
        &mut self,
        send: &DeskThreadSend,
        agent: AdapterId,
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
        if !matches!(
            self.desk_thread_blocked(line),
            Some(
                DeskThreadBlocked::AgentOff
                    | DeskThreadBlocked::NotInstalled
                    | DeskThreadBlocked::SignedOut
            )
        ) || line.agent == Some(agent)
            || self.desk_agent_state(agent) != DeskAgentState::Ready
            || self.desk_login_blocked(agent, None)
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
        let waiting = body
            .queued
            .first()
            .map(|message| message.id)
            .or_else(|| self.desk_pending_result(line));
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
                item: waiting.filter(|_| send.source.is_some()),
            }));
        }
        Ok(None)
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

    /// A direct post is visible in the room but never enters its prompt
    /// queue. A draft instead points back to the exact item already there.
    pub(super) fn desk_place_post(
        &mut self,
        line: &mut ThreadLine,
        body: &mut ThreadBody,
        initial: Initial,
    ) -> Result<(), &'static str> {
        let bot = self.desk.bots.owner(line.bot.as_deref()).to_owned();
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
            if self.desk.threads.line(room).is_none() {
                let name = self.desk_bot_name(&bot).ok_or("desk_bot_unknown")?;
                let own = self.desk_post_selection(&bot, None);
                let mut centre = ThreadLine::centre(line.bot.clone(), &name, own, body.head.at_ms);
                centre.number = room;
                centre.profile_name = centre
                    .agent
                    .zip(centre.profile.as_deref())
                    .map(|(agent, id)| self.desk_profile_name(agent, id));
                let empty = ThreadBody::centre(&centre);
                self.desk.threads.insert(centre, empty);
            }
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
        let mut left = budget.saturating_sub(items.iter().map(DeskItem::text_bytes).sum());
        let mut rows = Vec::new();
        let facts = self.desk_all_thread_facts();
        for child in self.desk.threads.lines().filter(|child| {
            child
                .origin
                .is_some_and(|o| o.conversation == line.number && ids.contains(&o.item))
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
        let author = DeskThreadOpener::Bot {
            id: id.to_owned(),
            name: self.desk_bot_name(id)?,
        };
        let live = room
            .conversation
            .items
            .iter()
            .any(|item| item.id() == origin.item);
        let recent = live.then(|| room.starting_message(None, origin.item, author.clone()));
        let older = (!live).then(|| room.parts_only());
        let dir = self.desk.threads.dir();
        Some(move || {
            recent.unwrap_or_else(|| older?.starting_message(dir.as_deref(), origin.item, author))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::sent;
    use super::super::thread_call::tests::{call, started};
    use serde_json::json;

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
        let room = sent(&rx).thread;
        let line = runtime.desk.threads.line_mut(room).unwrap();
        line.last_reply = Some(9);
        line.last_reply_to_read = Some(9);
        line.seen = 0;
        let agent = line.agent;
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
