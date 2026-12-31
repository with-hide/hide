//! What an outside connection does in Hide Bot's threads (PRD
//! external-connections B6-B18): it lists its bots and their threads, reads
//! a thread, posts and replies as itself, each post and reply naming it as
//! its author (D-29). A bot connection talks with its own bot alone (D-10,
//! D-19, D-26), a card only the operator answers stays theirs (D-28), and a
//! connection has at most [`DESK_CONNECTION_IN_FLIGHT`] posts going at once
//! (D-30). hided judged the connection's kind at the command boundary; the
//! core holds it here again to what the command names.

use serde_json::{Value, json};

use super::super::Runtime;
use super::DeskPosts;
use super::threads::{Facts, desk_thread_state};
use crate::access::{APPROVAL_OPERATOR_ONLY, BOT_OFF, BOT_TALK_ONLY, IN_FLIGHT};
use crate::model::{
    DESK_CONNECTION_IN_FLIGHT, DeskItem, DeskThreadOpener, DeskThreadSend, DeskThreadState,
    DeskWaitEnd,
};
use crate::workspace_control::Caller;

/// An outside connection running a thread command: its id, its name now,
/// and the bot a bot connection talks with.
pub(crate) struct Talker {
    id: String,
    name: String,
    bot: Option<String>,
}

impl Runtime {
    /// The connection `caller` is, when an outside connection runs the
    /// command; refused with why it ended when it no longer stands.
    pub(super) fn desk_talker(&self, caller: &str) -> Result<Option<Talker>, String> {
        let Caller::Access { connection, .. } = Caller::parse(caller) else {
            return Ok(None);
        };
        if crate::access::is_local(connection) {
            let name = self
                .converted_key(connection)
                .map(|key| key.name.clone())
                .unwrap_or_default();
            return Ok(Some(Talker {
                id: connection.into(),
                name,
                bot: None,
            }));
        }
        let (name, bot) = self
            .access_talker(connection)
            .ok_or_else(|| self.access_gone(connection).to_owned())?;
        Ok(Some(Talker {
            id: connection.to_owned(),
            name,
            bot: Some(bot),
        }))
    }

    /// The bot a command names (`key`, its id or name), held to a bot
    /// connection's own: none names every bot for anyone else, and the bot
    /// connection's own bot for it (B9).
    pub(super) fn desk_talk_bot(
        &self,
        talker: Option<&Talker>,
        key: Option<&str>,
    ) -> Result<Option<String>, String> {
        let named = key
            .map(|key| self.desk_bot_named(key).ok_or(crate::access::BOT_UNKNOWN))
            .transpose()?;
        match talker.and_then(|talker| talker.bot.as_ref()) {
            Some(own) if named.as_ref().is_some_and(|named| named != own) => {
                Err(BOT_TALK_ONLY.into())
            }
            Some(own) => Ok(Some(own.clone())),
            None => Ok(named),
        }
    }

    /// The read boundary is the bot. Writes also check who opened the
    /// thread in `desk_thread_talk`.
    pub(super) fn desk_talk_thread(&self, talker: &Talker, thread: u64) -> Result<(), String> {
        let Some(own) = &talker.bot else {
            return Ok(());
        };
        let line = self.desk.threads.line(thread).ok_or("thread_not_found")?;
        if self.desk.bots.owner(line.bot.as_deref()) == own {
            Ok(())
        } else {
            Err(BOT_TALK_ONLY.into())
        }
    }

    /// The bots a caller may talk with, the default first (B9): a bot
    /// connection's own alone.
    pub(super) fn desk_talk_bots(&self, talker: Option<&Talker>) -> Result<Value, String> {
        let own = talker.and_then(|talker| talker.bot.as_deref());
        let bots: Vec<Value> = self
            .desk
            .bots
            .list
            .live()
            .filter(|bot| own.is_none_or(|own| bot.id == own))
            .map(|bot| json!({"id": bot.id, "name": bot.name, "agent": bot.agent}))
            .collect();
        let mut answer = json!({"bots": bots});
        // A caller of this machine calls the bots of the devices it opens
        // too; an outside connection talks with its own bot alone.
        let on_devices = match talker {
            None => self.desk_device_bots(),
            Some(_) => Vec::new(),
        };
        if !on_devices.is_empty() {
            answer["device_bots"] = on_devices
                .iter()
                .map(|bot| {
                    json!({
                        "id": crate::desk::thread_store::away::away_parts(&bot.id)
                            .map(|(_, id)| id),
                        "device_id": bot.device_id, "device": bot.device,
                        "name": bot.name, "role": bot.role,
                        "unreachable": bot.unreachable,
                    })
                })
                .collect();
        }
        Ok(answer)
    }

    /// Why a wait on thread `thread`, read through item `after`, ends now
    /// (D-31, B8, B13), the thread's own reasons and Hide Bot switched off;
    /// none while it should wait on.
    #[cfg(test)]
    pub(super) fn desk_wait_end(&self, thread: u64, after: Option<u64>) -> Option<DeskWaitEnd> {
        self.desk_wait_end_with_history(thread, after, None)
    }

    pub(super) fn desk_wait_end_with_history(
        &self,
        thread: u64,
        after: Option<u64>,
        has_reply: Option<bool>,
    ) -> Option<DeskWaitEnd> {
        if self.desk_posts() == DeskPosts::Off {
            return Some(DeskWaitEnd::HideBotOff);
        }
        let line = self.desk.threads.line(thread)?;
        if self.desk.bots.leaving(line.bot.as_deref()) {
            return Some(DeskWaitEnd::BotDeleted);
        }
        let facts = self.desk_thread_facts_of(thread);
        if facts.approval {
            return Some(DeskWaitEnd::Approval);
        }
        if line.open_ask().is_some() {
            return Some(DeskWaitEnd::Question);
        }
        // A reply placed after the item read through ends it whenever no
        // turn of the thread is under way and none of its messages waits
        // for the seat, read off the facts themselves and not off the
        // state, which puts a question first: a reply Hide AI reads as a
        // question, or a session the thread started that asks, is still the
        // answer the wait was for (B8, review round 1 S1). Placed after, not
        // numbered past: an item still waiting in the line has no reply
        // after it yet, whatever an earlier turn answers meanwhile (verify
        // round 5, F4; `ThreadBody::placed_after`).
        let newer = match after {
            None => line.last_reply.is_some(),
            Some(_) if has_reply.is_some() => has_reply == Some(true),
            Some(after) => self
                .desk
                .threads
                .body(thread)
                .and_then(|body| body.placed_after(after))
                .is_some_and(|placed| {
                    placed.iter().any(|item| {
                        matches!(item, DeskItem::Reply { .. }) && !item.holds_only_its_end()
                    })
                }),
        };
        let moving = Facts {
            asks: false,
            ..facts
        };
        match desk_thread_state(line, &moving) {
            DeskThreadState::Stopped => Some(DeskWaitEnd::Stopped),
            DeskThreadState::Thinking | DeskThreadState::Waiting => None,
            DeskThreadState::Asking | DeskThreadState::Working | DeskThreadState::Done => {
                newer.then_some(DeskWaitEnd::Replied)
            }
        }
    }

    /// The posts and replies connection `id` has going: waiting in a
    /// thread's line, or with their turn under way. A thread with either
    /// keeps its body in memory, so every one is counted.
    fn desk_in_flight(&self, id: &str) -> usize {
        let by = |author: &DeskThreadOpener| {
            if crate::access::is_local(id) {
                author.is_operator()
            } else {
                author.connection() == Some(id)
            }
        };
        let waiting = self
            .desk
            .threads
            .bodies()
            .flat_map(|body| &body.queued)
            .filter(|message| by(&message.author))
            .count();
        let running = self
            .desk
            .seats
            .iter()
            .filter_map(|(_, seat)| seat.turn.as_ref())
            .filter_map(|turn| Some((turn.thread, turn.message?)))
            .filter(|(thread, message)| {
                self.desk.threads.body(*thread).is_some_and(|body| {
                    body.conversation.items.iter().any(|item| {
                        matches!(item, DeskItem::User { id, author, .. }
                            if id == message && by(author))
                    })
                })
            })
            .count();
        waiting + running
    }

    /// `hide bot send|reply` from connection `caller` (B6, B7, B10-B14,
    /// B17): its post or reply goes as a window's does, with the connection
    /// as its author; hided's check and commit of its files run through
    /// here as a window's through `desk_thread_call`. A post or a reply
    /// sent again with its key answers what the first made. The writes its
    /// answer must see on disk first are a window's too.
    pub(crate) fn desk_thread_talk(
        &mut self,
        caller: &str,
        mut send: DeskThreadSend,
    ) -> Result<(Value, bool, Vec<crate::latest_file::Written>), String> {
        let talker = self.desk_talker(caller)?.ok_or("invalid_request")?;
        let local = crate::access::is_local(&talker.id);
        let DeskThreadOpener::Operator { from } = send.author else {
            return Err("invalid_request".into());
        };
        if from
            .as_deref()
            .is_some_and(|name| !crate::access::reservable_name(name))
        {
            return Err("invalid_request".into());
        }
        send.author = if local {
            DeskThreadOpener::Operator {
                from: from.or_else(|| (!talker.name.is_empty()).then(|| talker.name.clone())),
            }
        } else {
            if from.is_some() {
                return Err(BOT_TALK_ONLY.into());
            }
            DeskThreadOpener::Connection {
                id: talker.id.clone(),
                name: talker.name.clone(),
            }
        };
        // A window's own fields are no connection's.
        if !send.mentions.is_empty()
            || !send.kept.is_empty()
            || send.again.is_some()
            || send.ask.is_some()
            || send.way.is_some()
            || send.start.is_some()
            || send.source.is_some()
            || send.continue_with.is_some()
            || send.open
            || send.context.is_some()
            || send.picked.is_some()
        {
            return Err("invalid_request".into());
        }
        match send.thread {
            Some(thread) => {
                self.desk_talk_thread(&talker, thread)?;
                let line = self.desk.threads.line(thread).ok_or("thread_not_found")?;
                if line.is_conversation()
                    || (!local && line.opener.connection() != Some(talker.id.as_str()))
                {
                    return Err(BOT_TALK_ONLY.into());
                }
            }
            None => {
                send.bot = Some(
                    match self.desk_talk_bot(Some(&talker), send.bot.as_deref())? {
                        Some(bot) => bot,
                        None => self.desk.bots.live(None).map_err(str::to_owned)?.id.clone(),
                    },
                );
            }
        }
        if self.desk_posts() == DeskPosts::Off {
            return Err(BOT_OFF.into());
        }
        // An answer lost immediately before the upgrade still belongs to
        // this key. Never attribute a new message to a former connection.
        if let Some(old) = self.converted_key(&talker.id)
            && matches!(&send.author,DeskThreadOpener::Operator{from:Some(name)} if name==&old.name)
        {
            let writer = std::mem::replace(
                &mut send.author,
                DeskThreadOpener::Connection {
                    id: old.id.clone(),
                    name: old.name.clone(),
                },
            );
            let previous = self.desk_sent_before(&send);
            send.author = writer;
            if let Some(sent) = previous {
                return Ok((
                    serde_json::to_value(sent).map_err(|e| e.to_string())?,
                    false,
                    self.desk.threads.unsaved().into_iter().collect(),
                ));
            }
        }
        let again = self.desk_sent_before(&send).is_some();
        if !again {
            if send
                .thread
                .is_some_and(|thread| self.desk_thread_facts_of(thread).approval)
            {
                return Err(APPROVAL_OPERATOR_ONLY.into());
            }
            if self.desk_in_flight(&talker.id) >= DESK_CONNECTION_IN_FLIGHT {
                return Err(IN_FLIGHT.into());
            }
        }
        let check = send.check;
        let sent = self.desk_thread_send(send, None)?;
        if !check && !again {
            if local {
                // A program on this computer ran `hide` as the operator.
                self.note_feature_used(crate::product_analytics::Feature::LocalHide);
            } else {
                self.access_posted(&talker.id);
            }
        }
        Ok((
            serde_json::to_value(sent).map_err(|e| e.to_string())?,
            !check,
            self.desk.threads.unsaved().into_iter().collect(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::super::parent::tests::{Bot, ended};
    use super::super::tests::{claude_options, permission_with, send};
    use super::super::thread_call::tests::{call, started};
    use crate::access::{
        APPROVAL_OPERATOR_ONLY, BOT_OFF, BOT_TALK_ONLY, Call, IN_FLIGHT, KeyRoad, Mode, key_hash,
    };
    use crate::model::{DESK_CONNECTION_IN_FLIGHT, DeskItem, DeskThreadOpener, DeskWaitEnd};
    use crate::runtime::Runtime;
    use crate::workspace_control::access_caller_id;

    /// Join a real bot code.
    fn connect(runtime: &mut Runtime, id: &str, name: &str, mode: Mode) -> String {
        let code = "EREREREREREREREREREREQ".to_owned();
        runtime
            .access_call(Call::Invite {
                id: id.into(),
                name: name.into(),
                code: code.clone(),
                mode,
            })
            .0
            .unwrap();
        runtime
            .access_call(Call::Join {
                code,
                key_sha256: key_hash(&format!("key-of-{id}")),
                road: KeyRoad::Local,
                program: None,
            })
            .0
            .unwrap();
        access_caller_id(id, None)
    }

    /// A second bot connection, to `bot`.
    fn bot_connection_named(runtime: &mut Runtime, bot: &str) -> String {
        connect(
            runtime,
            "00000000000000b2",
            "Nightly",
            Mode::Bot { bot: bot.into() },
        )
    }

    fn bot_connection(runtime: &mut Runtime, bot: &str) -> String {
        connect(
            runtime,
            "00000000000000b1",
            "Hermes",
            Mode::Bot { bot: bot.into() },
        )
    }

    fn talk(runtime: &mut Runtime, caller: &str, send: Value) -> Result<Value, String> {
        talk_from(runtime, caller, send, None)
    }

    fn talk_from(
        runtime: &mut Runtime,
        caller: &str,
        send: Value,
        from: Option<&str>,
    ) -> Result<Value, String> {
        let mut send: crate::model::DeskThreadSend = serde_json::from_value(send).expect("a send");
        send.author = DeskThreadOpener::Operator {
            from: from.map(str::to_owned),
        };
        let (value, _, saving) = runtime.desk_thread_talk(caller, send)?;
        crate::DeskThreadAnswer::new(value, saving, None)
            .of_message(true)
            .settle()
    }

    fn command(runtime: &mut Runtime, caller: &str, command: Value) -> Result<Value, String> {
        runtime.desk_thread_command(caller, &serde_json::from_value(command).expect("a command"))
    }

    fn numbers(listed: &Value) -> Vec<u64> {
        listed["threads"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| row["number"].as_u64().unwrap())
            .collect()
    }

    /// A reply placed last in thread `thread`, as a turn's answer lands:
    /// the item placed before it, which a wait read through, and the
    /// reply's own number.
    fn place_reply(runtime: &mut Runtime, thread: u64) -> (u64, u64) {
        let body = runtime.desk.threads.body_mut(thread).unwrap();
        let before = body
            .conversation
            .items
            .last()
            .map(DeskItem::id)
            .expect("an item");
        let id = body.conversation.next_id();
        body.conversation.push(
            serde_json::from_value(json!({"kind": "reply", "id": id, "agent": "claude",
                "text": "merged", "at_ms": id, "state": "done", "thought_ms": null,
                "steps": {"sessions": 0, "files": 0, "letters": 0, "starts": 0, "other": 0},
                "mentions": [], "missions": []}))
            .unwrap(),
        );
        runtime.desk.threads.line_mut(thread).unwrap().last_reply = Some(id);
        (before, id)
    }

    fn owner_of_first(runtime: &mut Runtime) -> String {
        let tool = bot_connection(runtime, "hide");
        let line = runtime.desk.threads.line_mut(1).unwrap();
        line.opener = hermes(tool.trim_start_matches("access:"));
        line.source = Some(crate::model::DeskThreadSource::Connection);
        line.origin = None;
        tool
    }

    fn hermes(id: &str) -> DeskThreadOpener {
        DeskThreadOpener::Connection {
            id: id.into(),
            name: "Hermes".into(),
        }
    }

    /// B6-B9, D-19, D-26: a bot connection lists, reads, posts to and
    /// replies in its own posts, reads the operator's too, and is
    /// refused another bot's with one code; the operator talks with
    /// every bot.
    #[test]
    fn a_bot_connection_talks_with_its_own_bot_alone_and_the_operator_with_every_bot() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, _received) = started(root.path());
        let made = call(&mut runtime, json!({"bot_create": {"name": "Writer"}})).unwrap();
        let writer = made["bot"].as_str().unwrap().to_owned();
        call(&mut runtime, json!({"send": {"text": "operator's"}})).unwrap();
        call(
            &mut runtime,
            json!({"send": {"text": "writer's", "bot": writer}}),
        )
        .unwrap();
        let tool = bot_connection(&mut runtime, "hide");

        let listed = command(&mut runtime, &tool, json!({"list": {"limit": null}})).unwrap();
        assert_eq!(
            numbers(&listed),
            [hide_kit::layout::DESK_CONVERSATION_BASE, 1],
            "its own bot's threads alone"
        );
        let bots = command(&mut runtime, &tool, json!({"bots": {}})).unwrap();
        assert_eq!(bots["bots"].as_array().unwrap().len(), 1);
        assert_eq!(bots["bots"][0]["id"], "hide");
        assert!(
            command(
                &mut runtime,
                &tool,
                json!({"read": {"thread": 1, "before": null}})
            )
            .is_ok()
        );
        for refused in [
            command(
                &mut runtime,
                &tool,
                json!({"list": {"limit": null, "bot": "Writer"}}),
            ),
            command(
                &mut runtime,
                &tool,
                json!({"read": {"thread": 2, "before": null}}),
            ),
            talk(&mut runtime, &tool, json!({"text": "hi", "bot": writer})),
            talk(&mut runtime, &tool, json!({"text": "hi", "thread": 2})),
        ] {
            assert_eq!(refused, Err(BOT_TALK_ONLY.into()));
        }
        let room = hide_kit::layout::DESK_CONVERSATION_BASE;
        for number in [room, 1] {
            assert!(command(&mut runtime, &tool, json!({"read":{"thread": number}})).is_ok());
            assert_eq!(
                talk(&mut runtime, &tool, json!({"text":"more","thread":number})),
                Err(BOT_TALK_ONLY.into())
            );
        }
        let posted = talk(&mut runtime, &tool, json!({"text": "new"})).unwrap();
        assert_eq!(posted["thread"], 3);
        let id = tool.trim_start_matches("access:").to_owned();
        let line = runtime.desk.threads.line(3).unwrap();
        assert_eq!(line.opener, hermes(&id));
        assert_eq!(runtime.desk.bots.owner(line.bot.as_deref()), "hide");
        assert_eq!(
            line.source,
            Some(crate::model::DeskThreadSource::Connection)
        );
        let replied = talk(&mut runtime, &tool, json!({"text": "more", "thread": 3})).unwrap();
        let queued = &runtime.desk.threads.body(3).unwrap().queued;
        let reply = queued
            .iter()
            .find(|message| Some(message.id) == replied["item"].as_u64())
            .expect("the reply waits");
        assert_eq!(reply.author, hermes(&id));
        assert_eq!(
            runtime.access_talker(&id).map(|(name, _)| name),
            Some("Hermes".into())
        );

        let local = access_caller_id(crate::access::LOCAL, None);
        let listed = command(&mut runtime, &local, json!({"list": {"limit": null}})).unwrap();
        assert_eq!(numbers(&listed), [room + 1, room, 3, 2, 1]);
        assert_eq!(
            talk(&mut runtime, &local, json!({"text":"more","thread":room})),
            Err(BOT_TALK_ONLY.into())
        );
        assert!(talk(&mut runtime, &local, json!({"text": "hi", "bot": "Writer"})).is_ok());
    }

    /// Verify round 1 F3, PRD external-connections B14, D-29: a
    /// connection's post and its reply carry the files hided kept for them
    /// through `desk_thread_talk`, under the connection's name.
    #[test]
    fn a_connections_post_and_reply_carry_their_files_under_its_name() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, _received) = started(root.path());
        let tool = bot_connection(&mut runtime, "hide");
        let id = tool.trim_start_matches("access:").to_owned();
        let file =
            |name: &str| json!({"name": name, "bytes": 3, "path": format!("/hide/desk/{name}")});
        let posted = talk(
            &mut runtime,
            &tool,
            json!({"text": "see the plan", "files": [file("plan.md")]}),
        )
        .unwrap();
        let thread = posted["thread"].as_u64().expect("its thread");
        let names = |files: &[crate::model::DeskAttachment]| -> Vec<String> {
            files.iter().map(|file| file.name.clone()).collect()
        };
        let body = runtime.desk.threads.body(thread).unwrap();
        assert_eq!(names(&body.head.attachments), ["plan.md"]);
        assert_eq!(body.head.attachments[0].path, "/hide/desk/plan.md");
        assert_eq!(
            runtime.desk.threads.line(thread).unwrap().opener,
            hermes(&id)
        );

        let replied = talk(
            &mut runtime,
            &tool,
            json!({"text": "and the notes", "thread": thread, "files": [file("notes.md")]}),
        )
        .unwrap();
        let body = runtime.desk.threads.body(thread).unwrap();
        let reply = body
            .queued
            .iter()
            .find(|message| Some(message.id) == replied["item"].as_u64())
            .expect("the reply waits behind the post");
        assert_eq!(names(&reply.attachments), ["notes.md"]);
        assert_eq!(reply.author, hermes(&id));
    }

    /// B29, review round 1 m9: a bot deleted while Hide stopped before the
    /// connection list was saved after it ends its connections when the
    /// list is read at the next start, as its delete would have.
    #[test]
    fn a_bot_gone_at_start_ends_its_connections_as_deleted() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, _received) = started(root.path());
        let made = call(&mut runtime, json!({"bot_create": {"name": "Writer"}})).unwrap();
        let writer = made["bot"].as_str().unwrap().to_owned();
        let tool = bot_connection(&mut runtime, &writer);
        let id = tool.trim_start_matches("access:").to_owned();
        let other = bot_connection_named(&mut runtime, "hide");
        let saved = root.path().join("access-before.json");
        std::fs::write(
            &saved,
            crate::access::encode(&runtime.test_access_stored()).unwrap(),
        )
        .unwrap();
        // The bot's delete saved, the list's not: the next start reads both.
        runtime.desk.bots.list.bots.retain(|bot| bot.id != writer);
        let (store, stored) = crate::runtime::access::restore(saved);
        runtime.install_access_store(store, stored);
        assert!(runtime.access_talker(&id).is_none());
        assert_eq!(
            runtime.access_gone(&id),
            crate::access::Ended::BotDeleted.reason()
        );
        let other = other.trim_start_matches("access:");
        assert!(
            runtime.access_talker(other).is_some(),
            "the default bot's stays"
        );
    }

    /// B10, D-31: a post or a reply sent again with its key answers what the
    /// first made and adds nothing; another connection's same key is its
    /// own.
    #[test]
    fn a_post_or_reply_sent_again_with_its_key_lands_once() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, _received) = started(root.path());
        let tool = bot_connection(&mut runtime, "hide");
        let first = talk(&mut runtime, &tool, json!({"text": "post", "intent": "k1"})).unwrap();
        let again = talk(&mut runtime, &tool, json!({"text": "post", "intent": "k1"})).unwrap();
        // The same thread and the same message, by the id it has now: it
        // left the line for the conversation in between.
        let thread = first["thread"].as_u64().unwrap();
        assert_eq!(again["thread"], thread);
        let head = runtime.desk.threads.body(thread).unwrap().head.item;
        assert_eq!(again["item"], head);
        assert!(again["item"].as_u64() >= first["item"].as_u64());
        let reply = json!({"text": "reply", "thread": thread, "intent": "r1"});
        let replied = talk(&mut runtime, &tool, reply.clone()).unwrap();
        assert_eq!(talk(&mut runtime, &tool, reply).unwrap(), replied);
        // The post took the seat; the reply waits behind it, once.
        assert_eq!(runtime.desk.threads.body(thread).unwrap().queued.len(), 1);
        assert_eq!(runtime.desk.threads.lines().count(), 1);

        let other = access_caller_id(crate::access::LOCAL, None);
        let theirs = talk(
            &mut runtime,
            &other,
            json!({"text": "post", "intent": "k1"}),
        )
        .unwrap();
        assert_ne!(theirs["thread"], first["thread"]);
    }

    #[test]
    fn a_local_program_shares_the_operator_limit_and_retries_under_its_own_name() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, _received) = started(root.path());
        let local = access_caller_id(crate::access::LOCAL, None);
        let bot = bot_connection(&mut runtime, "hide");
        let post = json!({"text":"hello", "intent":"i"});
        assert_eq!(
            talk_from(&mut runtime, &bot, post.clone(), Some("Muse")),
            Err(BOT_TALK_ONLY.into())
        );
        // A window post counts toward the operator's eight. At the limit
        // only a program waits, the window itself can still send.
        call(&mut runtime, json!({"send":{"text":"window"}})).unwrap();
        for n in 0..DESK_CONNECTION_IN_FLIGHT - 1 {
            let name = format!("Source{n}");
            let from = (n > 0).then_some(name.as_str());
            for _ in 0..2 {
                let sent = talk_from(&mut runtime, &local, post.clone(), from).unwrap();
                let thread = (n + 2) as u64;
                assert_eq!(sent["thread"], thread);
                assert_eq!(
                    runtime.desk.threads.line(thread).unwrap().opener,
                    DeskThreadOpener::Operator {
                        from: from.map(str::to_owned)
                    }
                );
            }
        }
        assert_eq!(
            talk_from(&mut runtime, &local, post, Some("Another")),
            Err(IN_FLIGHT.into())
        );
        call(
            &mut runtime,
            json!({"send":{"text":"still from the window"}}),
        )
        .unwrap();
    }

    /// A program on this computer that runs `hide bot send` or `hide bot
    /// reply` as the operator is counted as `local_hide` once a day, its
    /// name never sent; a bot connection's post is counted as its own event.
    #[test]
    fn a_local_programs_post_counts_local_hide_once_a_day() {
        use crate::product_analytics::{Event, Feature};
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, _received) = started(root.path());
        let statistics = std::sync::Arc::new(crate::runtime::tests::RecordedStatistics::default());
        runtime.install_product_analytics(statistics.clone());
        let counted = || -> Vec<Event> {
            statistics
                .take()
                .into_iter()
                // Only the feature notes: a thread's own events can land a moment later.
                .filter(|event| matches!(event, Event::FeatureUsed { .. }))
                .collect()
        };
        counted();
        let local = access_caller_id(crate::access::LOCAL, None);
        let sent = talk_from(
            &mut runtime,
            &local,
            json!({"text": "this week's news", "intent": "news-1"}),
            Some("Codex"),
        )
        .unwrap();
        assert_eq!(
            counted(),
            [Event::FeatureUsed {
                feature: Feature::LocalHide
            }]
        );
        let thread = sent["thread"].as_u64().expect("its thread");
        talk_from(
            &mut runtime,
            &local,
            json!({"text": "and tomorrow's", "thread": thread, "intent": "news-2"}),
            Some("Claude"),
        )
        .unwrap();
        assert!(counted().is_empty(), "once a day");

        let tool = bot_connection(&mut runtime, "hide");
        talk(
            &mut runtime,
            &tool,
            json!({"text": "from the relay", "intent": "r-1"}),
        )
        .unwrap();
        assert!(
            !counted().contains(&Event::FeatureUsed {
                feature: Feature::LocalHide
            }),
            "a bot connection is no local program"
        );
    }

    /// ⌘K's 이어서 lists by the operator's own last word: a message in the
    /// room is the conversation's, a post placed there with ⌘↵ its
    /// thread's alone, and a connected program's message moves nothing.
    #[test]
    fn a_threads_operator_time_moves_with_the_operators_own_words_alone() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, _received) = started(root.path());
        call(
            &mut runtime,
            json!({"send":{"source":"conversation","text":"in the room"}}),
        )
        .unwrap();
        let room = super::super::conversation::number(None).unwrap();
        let at = |runtime: &mut Runtime, thread: u64| {
            runtime.compose_desk_threads();
            let line = runtime.desk.threads.line(thread).unwrap();
            runtime
                .desk_thread_row_of(line, &Default::default())
                .operator_at_unix_ms
        };
        let past = |runtime: &mut Runtime, thread: u64| {
            runtime
                .desk
                .threads
                .line_mut(thread)
                .unwrap()
                .operator_at_ms = Some(1);
        };
        assert!(at(&mut runtime, room) > Some(1));
        past(&mut runtime, room);

        let post = json!({"send":{"text":"a new thread","start":"new","intent":"post"}});
        let thread = call(&mut runtime, post).unwrap()["thread"]
            .as_u64()
            .unwrap();
        assert!(at(&mut runtime, thread) > Some(1));
        assert_eq!(at(&mut runtime, room), Some(1));

        let tool = bot_connection(&mut runtime, "hide");
        let posted = talk(&mut runtime, &tool, json!({"text":"a program's post"})).unwrap();
        let thread = posted["thread"].as_u64().unwrap();
        assert_eq!(at(&mut runtime, thread), None);
        call(
            &mut runtime,
            json!({"send":{"thread":thread,"text":"my words"}}),
        )
        .unwrap();
        assert!(at(&mut runtime, thread) > Some(1));
        past(&mut runtime, thread);
        talk(
            &mut runtime,
            &tool,
            json!({"text":"more of the program's","thread":thread}),
        )
        .unwrap();
        assert_eq!(at(&mut runtime, thread), Some(1));
    }

    #[test]
    fn converted_retries_find_the_old_post_and_reply_without_changing_either_writer() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, _received) = started(root.path());
        let old = bot_connection(&mut runtime, "hide");
        let id = old.trim_start_matches("access:");
        let post = json!({"text":"post", "intent":"k1"});
        let reply = json!({"text":"reply", "thread":1,"intent":"r1"});
        let posted = talk(&mut runtime, &old, post.clone()).unwrap();
        let replied = talk(&mut runtime, &old, reply.clone()).unwrap();
        let path = root.path().join("old.json");
        let key_sha256 = key_hash("former");
        std::fs::write(&path, json!({"schema_version":3,"connections":[{"id":id,"name":"Hermes","key_sha256":key_sha256,"mode":{"kind":"full"}}]}).to_string()).unwrap();
        let (store, stored) = crate::runtime::access::restore(path);
        runtime.install_access_store(store, stored);
        let proven = runtime
            .access_call(Call::Prove {
                key_sha256,
                road: KeyRoad::Local,
            })
            .0
            .unwrap();
        let local = access_caller_id(proven["id"].as_str().unwrap(), None);
        assert_eq!(
            talk(&mut runtime, &local, post).unwrap()["thread"],
            posted["thread"]
        );
        assert_eq!(talk(&mut runtime, &local, reply).unwrap(), replied);
        assert_eq!(runtime.desk.threads.line(1).unwrap().opener, hermes(id));
        for from in [None, Some("Muse")] {
            talk_from(
                &mut runtime,
                &local,
                json!({"text":"more","thread":1,"intent":"r2"}),
                from,
            )
            .unwrap();
        }
        let queued = &runtime.desk.threads.body(1).unwrap().queued;
        assert_eq!(queued.len(), 3);
        assert_eq!(queued[0].author, hermes(id));
        for (n, name) in [(1, "Hermes"), (2, "Muse")] {
            assert_eq!(
                queued[n].author,
                DeskThreadOpener::Operator {
                    from: Some(name.into())
                }
            );
        }
    }

    /// B10: a post sent again with its key answers the same thread and the
    /// same item after its thread's body left memory, as it did before.
    #[test]
    fn a_post_sent_again_after_its_body_left_memory_answers_the_same_item() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, _received) = started(root.path());
        let tool = bot_connection(&mut runtime, "hide");
        let post = json!({"text": "post", "intent": "k1"});
        let first = talk(&mut runtime, &tool, post.clone()).unwrap();
        let thread = first["thread"].as_u64().unwrap();
        runtime.desk.threads.test_saved();
        runtime.desk.threads.drop_body(thread);
        assert!(runtime.desk.threads.body(thread).is_none());
        let again = talk(&mut runtime, &tool, post).unwrap();
        assert_eq!(again["thread"], first["thread"]);
        assert_eq!(again["item"], first["item"]);
        assert!(
            runtime.desk.threads.body(thread).is_none(),
            "a retry reads no body"
        );
    }

    /// D-30, B17: a connection's posts past its cap are refused, a retry of
    /// one it made still answers, and one taken back makes room again.
    #[test]
    fn a_connections_posts_past_its_cap_are_refused_until_one_ends() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, _received) = started(root.path());
        let tool = bot_connection(&mut runtime, "hide");
        for n in 0..DESK_CONNECTION_IN_FLIGHT {
            talk(
                &mut runtime,
                &tool,
                json!({"text": format!("post {n}"), "intent": format!("k{n}")}),
            )
            .unwrap();
        }
        let over = json!({"text": "one more", "intent": "over"});
        assert_eq!(
            talk(&mut runtime, &tool, over.clone()),
            Err(IN_FLIGHT.into())
        );
        assert!(
            talk(
                &mut runtime,
                &tool,
                json!({"text": "post 0", "intent": "k0"})
            )
            .is_ok()
        );
        // The operator's own posts are not the connection's to count; one
        // of its posts still waiting for a seat, taken back, is no more.
        call(&mut runtime, json!({"send": {"text": "operator's"}})).unwrap();
        assert_eq!(
            talk(&mut runtime, &tool, over.clone()),
            Err(IN_FLIGHT.into())
        );
        call(&mut runtime, json!({"cancel": {"thread": 2}})).unwrap();
        assert!(talk(&mut runtime, &tool, over).is_ok());
    }

    /// D-28, B12, B13: a connection's reply answers the thread's waiting
    /// question card, named on it as who answered; while a card waits that
    /// only the operator answers, its reply is refused and its wait ends.
    #[test]
    fn a_reply_answers_a_question_card_and_is_refused_while_an_approval_waits() {
        for from in [None, Some("Muse")] {
            let root = tempfile::tempdir().unwrap();
            let mut bot = Bot::new(root.path());
            let tool = if from.is_some() {
                access_caller_id(crate::access::LOCAL, None)
            } else {
                owner_of_first(&mut bot.runtime)
            };
            let id = tool.trim_start_matches("access:").to_owned();
            assert!(send(&mut bot.runtime, Some(1), json!({"text": "merge?"})));
            let (tag, _) = bot.sends().pop().expect("the turn went");
            let node = bot.runtime.node.as_str().to_owned();
            let caller = crate::workspace_control::desk_caller_id(bot.grant);
            bot.runtime
                .desk_thread_ask_command(&node, &caller, "Merge?", &["Yes".into()], None)
                .unwrap();
            ended(&mut bot.runtime, 0, tag);
            assert_eq!(
                bot.runtime.desk_wait_end(1, None),
                Some(DeskWaitEnd::Question)
            );
            talk_from(
                &mut bot.runtime,
                &tool,
                json!({"text": "Yes", "thread": 1}),
                from,
            )
            .unwrap();
            let answer = bot
                .items()
                .into_iter()
                .find_map(|item| match item {
                    DeskItem::Ask { answer, .. } => answer,
                    _ => None,
                })
                .expect("the card is answered");
            assert_eq!(
                answer.author,
                match from {
                    Some(name) => DeskThreadOpener::Operator {
                        from: Some(name.into())
                    },
                    None => hermes(&id),
                }
            );

            assert!(!bot.sends().is_empty(), "the answer went");
            crate::runtime::desk::tests::ask_permission(&mut bot.runtime);
            let grant = bot.runtime.desk.test_seat().grant.expect("the seat");
            bot.runtime
                .test_seat_report(permission_with(grant, "rm -rf build", claude_options()));
            assert_eq!(
                talk(
                    &mut bot.runtime,
                    &tool,
                    json!({"text": "go on", "thread": 1})
                ),
                Err(APPROVAL_OPERATOR_ONLY.into())
            );
            assert_eq!(
                bot.runtime.desk_wait_end(1, None),
                Some(DeskWaitEnd::Approval)
            );
        }
    }

    /// B8, review round 1 S1: a newer reply Hide AI reads as a question
    /// leaves the thread asking with no card, and still ends the wait as
    /// replied; read through it, the wait goes on.
    #[test]
    fn a_wait_ends_on_a_newer_reply_that_reads_as_a_question() {
        use crate::desk::thread_store::ThreadVerdict;
        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::new(root.path());
        let runtime = &mut bot.runtime;
        let (before, reply) = place_reply(runtime, 1);
        let line = runtime.desk.threads.line_mut(1).unwrap();
        line.verdict = Some(ThreadVerdict {
            reply,
            line: "Merge it now?".into(),
            question: true,
            end: None,
            ids: Vec::new(),
        });
        assert_eq!(
            runtime
                .desk_thread_row_of(
                    runtime.desk.threads.line(1).unwrap(),
                    &runtime.desk_thread_facts_of(1)
                )
                .state,
            crate::model::DeskThreadState::Asking
        );
        assert_eq!(
            runtime.desk_wait_end(1, Some(before)),
            Some(DeskWaitEnd::Replied)
        );
        assert_eq!(runtime.desk_wait_end(1, Some(reply)), None);
    }

    /// B8, review round 1 S1: while the thread's turn runs, or a message
    /// waits in its line, a session the thread started that asks the
    /// operator does not end the wait on a reply newer than what it read;
    /// the reply to the last message does.
    #[test]
    fn a_wait_goes_on_while_its_thread_works_though_a_session_it_started_asks() {
        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::new(root.path());
        let tool = owner_of_first(&mut bot.runtime);
        talk(
            &mut bot.runtime,
            &tool,
            json!({"text": "go on", "thread": 1}),
        )
        .unwrap();
        let (first, _) = bot.sends().pop().expect("the reply took the seat");
        let waiting = talk(
            &mut bot.runtime,
            &tool,
            json!({"text": "and this", "thread": 1}),
        )
        .unwrap();
        let after = waiting["item"].as_u64().expect("its item");
        // A session the thread started waits on a sign-in meanwhile, the
        // operator's at once (B17).
        bot.row(|row| {
            row.set_activity("working");
            row.human_turn = Some(crate::model::HumanTurnLead {
                id: "h1".into(),
                kind: crate::coordination::human_turn::HumanKind::Auth,
                place: "github.com/login".into(),
                pane_id: row.pane_id.clone(),
                title: "child-fix".into(),
                device_id: None,
                since_unix_ms: Some(3),
                own: true,
            });
        });
        assert_eq!(bot.state(), crate::model::DeskThreadState::Asking);
        // An earlier message's reply took an id past what the wait read.
        bot.runtime.desk.threads.line_mut(1).unwrap().last_reply = Some(after + 1);
        assert_eq!(bot.runtime.desk_wait_end(1, Some(after)), None);

        ended(&mut bot.runtime, 0, first);
        let (second, _) = bot.sends().pop().expect("the line's message went");
        assert_eq!(bot.runtime.desk_wait_end(1, Some(after)), None);
        bot.runtime
            .test_seat_report(super::super::seat::SeatReport::Text {
                tag: second,
                text: "done".into(),
            });
        ended(&mut bot.runtime, 0, second);
        assert_eq!(
            bot.runtime.desk_wait_end(1, Some(after)),
            Some(DeskWaitEnd::Replied)
        );
    }

    /// letter-58958, PRD external-connections B10, D-31: a message keeps
    /// the number its connection was answered with from the moment it is
    /// taken: a reply waiting behind a turn, and a post waiting for its
    /// seat, are that number in the conversation once they go, a retry with
    /// the same intent answers it before and after, and a read on from it
    /// carries what came after it and not the message itself.
    #[test]
    fn a_waiting_message_keeps_the_number_its_connection_was_answered_with() {
        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::new(root.path());
        let tool = owner_of_first(&mut bot.runtime);
        let user_ids = |runtime: &Runtime, thread: u64, text: &str| -> Vec<u64> {
            runtime
                .desk
                .threads
                .body(thread)
                .unwrap()
                .conversation
                .items
                .iter()
                .filter_map(|item| match item {
                    DeskItem::User { id, text: said, .. } if said == text => Some(*id),
                    _ => None,
                })
                .collect()
        };
        talk(
            &mut bot.runtime,
            &tool,
            json!({"text": "go on", "thread": 1}),
        )
        .unwrap();
        let (first, _) = bot.sends().pop().expect("the reply took the seat");
        let reply = json!({"text": "and this", "thread": 1, "intent": "and-this"});
        let item = talk(&mut bot.runtime, &tool, reply.clone()).unwrap()["item"]
            .as_u64()
            .expect("its number");
        let post = json!({"text": "new work", "bot": "hide", "intent": "new-work"});
        let posted = talk(&mut bot.runtime, &tool, post.clone()).unwrap();
        let thread = posted["thread"].as_u64().expect("its thread");
        let head = posted["item"].as_u64().expect("the post's number");
        // The turn under way says more while the reply waits.
        bot.runtime
            .test_seat_report(super::super::seat::SeatReport::Text {
                tag: first,
                text: "working".into(),
            });
        assert_eq!(
            talk(&mut bot.runtime, &tool, reply.clone()).unwrap()["item"],
            item
        );

        ended(&mut bot.runtime, 0, first);
        let (second, sent) = bot.sends().pop().expect("the waiting reply went");
        assert!(sent.contains("and this"), "{sent}");
        assert_eq!(user_ids(&bot.runtime, 1, "and this"), [item]);
        assert_eq!(talk(&mut bot.runtime, &tool, reply).unwrap()["item"], item);
        bot.runtime
            .test_seat_report(super::super::seat::SeatReport::Text {
                tag: second,
                text: "done".into(),
            });
        ended(&mut bot.runtime, 0, second);
        let read = |runtime: &mut Runtime, thread: u64, after: u64| -> Vec<String> {
            let page = command(
                runtime,
                &tool,
                json!({"read": {"thread": thread, "before": null, "after": after, "wait": false}}),
            )
            .unwrap();
            page["items"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(|item| item["text"].as_str().map(str::to_owned))
                .collect()
        };
        // What is placed after it: its own turn's reply, not the words the
        // turn it waited behind said meanwhile, which stand before it.
        assert_eq!(read(&mut bot.runtime, 1, item), ["done"]);

        // The post went to its own seat, or waits for one; either way it is
        // the number it was answered with, and so is its retry.
        let body = bot.runtime.desk.threads.body(thread).unwrap();
        assert_eq!(body.head.item, head);
        let waiting: Vec<u64> = body.queued.iter().map(|message| message.id).collect();
        let went = user_ids(&bot.runtime, thread, "new work");
        assert!(waiting == [head] || went == [head], "{waiting:?} {went:?}");
        assert_eq!(talk(&mut bot.runtime, &tool, post).unwrap()["item"], head);
    }

    /// Verify round 5 F4, letter-59046, PRD external-connections B8, D-31:
    /// a thread whose waiting message stands after a reply numbered past it
    /// is read on, page by page from the last item each page gave, by where
    /// items stand, to its end with every item once, whatever a page's
    /// bytes cut; read on from a message still waiting in the line, it has
    /// nothing after it yet, and a wait on it does not end on a reply placed
    /// before it; an item the thread does not hold is refused.
    #[test]
    fn reading_on_page_by_page_misses_no_message_that_waited() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, _received) = started(root.path());
        let tool = bot_connection(&mut runtime, "hide");
        let thread = runtime.test_new_thread();
        let item = |value: Value| -> DeskItem { serde_json::from_value(value).unwrap() };
        let user = |id: u64, text: String| {
            item(json!({"kind": "user", "id": id, "text": text, "at_ms": id, "mentions": []}))
        };
        let reply = |id: u64, text: String| {
            item(
                json!({"kind": "reply", "id": id, "agent": "claude", "text": text,
                "at_ms": id, "state": "done", "thought_ms": null,
                "steps": {"sessions": 0, "files": 0, "letters": 0, "starts": 0, "other": 0},
                "mentions": [], "missions": []}),
            )
        };
        let body = runtime.desk.threads.body_mut(thread).unwrap();
        // Message 2 waited behind the turn whose reply took 3, and went
        // after it; the reply alone fills a page.
        for placed in [
            user(1, "first".into()),
            reply(3, "r".repeat(60_000)),
            user(2, "u".repeat(10_007)),
            reply(4, "last".into()),
        ] {
            body.conversation.push(placed);
        }
        let mut read: Vec<u64> = Vec::new();
        let mut after = 1;
        loop {
            let page = command(
                &mut runtime,
                &tool,
                json!({"read": {"thread": thread, "before": null, "after": after, "wait": false}}),
            )
            .unwrap();
            let numbers: Vec<u64> = page["items"]
                .as_array()
                .unwrap()
                .iter()
                .map(|item| item["id"].as_u64().unwrap())
                .collect();
            assert!(!numbers.is_empty(), "{page}");
            read.extend(numbers.iter().copied());
            after = *numbers.last().unwrap();
            if page["newer"] != true {
                break;
            }
        }
        assert_eq!(read, [3, 2, 4]);

        // Message 5 waits in the line; reply 6 is an earlier turn's.
        let body = runtime.desk.threads.body_mut(thread).unwrap();
        body.queued.push(
            serde_json::from_value(json!({"id": 5, "text": "later", "at_ms": 5,
            "mentions": []}))
            .unwrap(),
        );
        body.conversation.push(reply(6, "an earlier turn's".into()));
        runtime.desk.threads.line_mut(thread).unwrap().last_reply = Some(6);
        let page = command(
            &mut runtime,
            &tool,
            json!({"read": {"thread": thread, "before": null, "after": 5, "wait": false}}),
        )
        .unwrap();
        assert_eq!(page["items"], json!([]), "{page}");
        assert_ne!(page["newer"], true, "{page}");
        assert_eq!(runtime.desk_wait_end(thread, Some(5)), None);
        assert_eq!(
            runtime.desk_wait_end(thread, Some(4)),
            Some(DeskWaitEnd::Replied)
        );
        for gone in [7, 0] {
            for wait in [false, true] {
                assert_eq!(
                    command(
                        &mut runtime,
                        &tool,
                        json!({"read": {"thread": thread, "before": null, "after": gone, "wait": wait}}),
                    ),
                    Err("item_not_found".into())
                );
            }
        }
    }

    /// Review of cli, m6: a bot this machine has not is refused with the
    /// same code on every command that names
    /// it.
    #[test]
    fn a_bot_this_machine_has_not_is_refused_with_one_code_on_every_path() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, _received) = started(root.path());
        let (requested, _) = runtime.access_call(Call::Invite {
            name: "Nightly".into(),
            code: "EREREREREREREREREREREQ".into(),
            id: "00000000000000b3".into(),
            mode: Mode::Bot { bot: "nope".into() },
        });
        assert_eq!(requested.unwrap_err(), crate::access::BOT_UNKNOWN);
        let local = access_caller_id(crate::access::LOCAL, None);
        assert_eq!(
            command(
                &mut runtime,
                &local,
                json!({"list": {"limit": null, "bot": "nope"}})
            )
            .unwrap_err(),
            crate::access::BOT_UNKNOWN
        );
        assert_eq!(
            talk(&mut runtime, &local, json!({"text": "hi", "bot": "nope"})).unwrap_err(),
            crate::access::BOT_UNKNOWN
        );
    }

    /// D-31, B8: a wait ends when its thread stops, whatever it read
    /// through, and when its bot is being deleted.
    #[test]
    fn a_wait_ends_when_its_thread_stops_and_when_its_bot_is_being_deleted() {
        use crate::desk::thread_store::ThreadStopped;
        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::new(root.path());
        let (_, reply) = place_reply(&mut bot.runtime, 1);
        assert_eq!(bot.runtime.desk_wait_end(1, Some(reply)), None);
        bot.runtime.desk.threads.line_mut(1).unwrap().stopped = Some(ThreadStopped::Failed);
        assert_eq!(
            bot.runtime.desk_wait_end(1, Some(reply)),
            Some(DeskWaitEnd::Stopped)
        );

        let made = call(&mut bot.runtime, json!({"bot_create": {"name": "Writer"}})).unwrap();
        let writer = made["bot"].as_str().unwrap().to_owned();
        let posted = call(
            &mut bot.runtime,
            json!({"send": {"text": "writer's", "bot": writer}}),
        )
        .unwrap();
        let thread = posted["thread"].as_u64().expect("its thread");
        assert_eq!(bot.runtime.desk_wait_end(thread, None), None);
        bot.runtime.test_bot_leaving(&writer);
        assert_eq!(
            bot.runtime.desk_wait_end(thread, None),
            Some(DeskWaitEnd::BotDeleted)
        );
    }

    /// D-31: a wait ends on the reply that came after the item it read
    /// through, and on Hide Bot switched off; a connection's posts are
    /// refused while it is off.
    #[test]
    fn a_wait_ends_on_a_newer_reply_and_on_hide_bot_switched_off() {
        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::new(root.path());
        let tool = owner_of_first(&mut bot.runtime);
        let (_, reply) = place_reply(&mut bot.runtime, 1);
        let last = Some(reply);
        assert_eq!(
            bot.runtime.desk_wait_end(1, None),
            Some(DeskWaitEnd::Replied)
        );
        assert_eq!(bot.runtime.desk_wait_end(1, last), None, "nothing newer");
        let waiting = command(
            &mut bot.runtime,
            &tool,
            json!({"read": {"thread": 1, "before": null, "after": last, "wait": true}}),
        )
        .unwrap();
        assert_eq!(waiting, json!({"waiting": true}));

        super::super::tests::event(
            &mut bot.runtime,
            "desk_settings_set",
            json!({"enabled": false}),
        );
        assert_eq!(
            bot.runtime.desk_wait_end(1, last),
            Some(DeskWaitEnd::HideBotOff)
        );
        assert_eq!(
            talk(&mut bot.runtime, &tool, json!({"text": "hi", "thread": 1})),
            Err(BOT_OFF.into())
        );
        // Hide Bot must be on for either caller to read threads.
        let local = access_caller_id(crate::access::LOCAL, None);
        for (caller, command_) in [
            (&local, json!({"list": {"limit": null}})),
            (&local, json!({"read": {"thread": 1, "before": null}})),
            (&local, json!({"bots": {}})),
            (&tool, json!({"list": {"limit": null}})),
        ] {
            assert_eq!(
                command(&mut bot.runtime, caller, command_),
                Err(BOT_OFF.into())
            );
        }
        let pane = crate::workspace_control::checkout_caller_id("checkout", "/work/app");
        assert!(
            command(&mut bot.runtime, &pane, json!({"list": {"limit": null}})).is_ok(),
            "an agent in a pane still reads the threads Hide Bot left"
        );
    }
}
