//! The calls on Hide Bot's threads (ADR 0066, PRD hide-bot-threads D-02,
//! D-05, D-18, B15, B24, B46): a window's `desk_thread_call` and an agent's
//! `hide thread list|read`, answered here under the lock. A body the call
//! needs and memory does not hold was read off the lock first
//! (`Core::desk_thread_call`), so nothing here reads a file.

mod moved;
pub(super) use moved::Finds;

use std::collections::{BTreeSet, HashSet};

use serde_json::{Value, json};

use super::super::Runtime;
use super::jobs::item_panes;
use super::threads::Facts;
use super::{DeskCleared, refused};
use crate::desk::thread_store::{ThreadBody, ThreadLine, archive::Window};
use crate::model::{
    DESK_KEPT_MAX, DESK_KEPT_MS, DESK_QUEUED_MAX, DESK_THREAD_LIST_DEFAULT, DESK_THREAD_PAGE_BYTES,
    DESK_THREAD_READ_BYTES, DESK_THREAD_ROWS, DeskAttachment, DeskItem, DeskMentionKind,
    DeskThreadCall, DeskThreadCancelled, DeskThreadCommand, DeskThreadHeadSnapshot,
    DeskThreadListCall, DeskThreadListPage, DeskThreadNewest, DeskThreadPage, DeskThreadRead,
    DeskThreadSend, DeskThreadSent, DeskThreadSource, DeskThreadSpawnedSnapshot, DeskThreadStopped,
};
use crate::product_analytics::ActiveSurface;

/// The files of a cancelled post, held for the box that took it back.
pub(super) struct Kept {
    until: u64,
    files: Vec<DeskAttachment>,
}

/// The threads `text` names as `@thread(<n> <title>)`, as a reply's words
/// write them for the screen to draw as chips (`textMentions` in
/// `web/src/desk.ts`): the number that opens the brackets, ended by a space
/// or the closing bracket.
fn named_threads(text: &str) -> Vec<u64> {
    text.split("@thread(")
        .skip(1)
        .filter_map(|after| {
            let digits = after.find(|c: char| !c.is_ascii_digit())?;
            if digits == 0 || !matches!(after.as_bytes()[digits], b' ' | b')') {
                return None;
            }
            after[..digits].parse().ok()
        })
        .collect()
}
type Prepared = Option<Result<Window, String>>;

impl Runtime {
    /// Capture only the bounded live tail and shared pending parts. The owner
    /// executes the returned read after releasing the runtime.
    pub(crate) fn desk_history(
        &self,
        thread: Option<u64>,
        read: &DeskThreadRead,
        budget: usize,
    ) -> Option<impl FnOnce() -> Result<Window, String> + use<>> {
        let thread = thread?;
        let body = self.desk.threads.body(thread)?;
        let start = self.desk_starting_message(self.desk.threads.line(thread)?);
        if body.conversation.archive.empty() && start.is_none() {
            return None;
        }
        let dir = self.desk.threads.dir();
        let body = body.clone();
        let read = read.clone();
        Some(move || {
            let mut window = body.window(dir.as_deref(), &read, budget)?;
            window.start = start.and_then(|load| load());
            Ok(window)
        })
    }

    pub(crate) fn desk_command_history(
        &self,
        caller: &str,
        command: &DeskThreadCommand,
    ) -> Option<impl FnOnce() -> Result<Window, String> + use<>> {
        let DeskThreadCommand::Read {
            thread,
            before,
            after,
            wait,
            ..
        } = command
        else {
            return None;
        };
        if !command.valid() {
            return None;
        }
        if let Some(talker) = self.desk_talker(caller).ok()? {
            self.desk_talk_thread(&talker, *thread).ok()?;
        }
        // Most pending waits name the live turn. An unrelated notification
        // need not copy its body or build a page. Reserved cards occupy an
        // earlier position, so they still need the archive's placement.
        if *wait
            && after.is_none_or(|id| {
                self.desk.threads.body(*thread).is_some_and(|body| {
                    !body.conversation.archive.reserved(id) && body.placed_after(id).is_some()
                })
            })
            && self
                .desk_wait_end_with_history(*thread, *after, None)
                .is_none()
        {
            return None;
        }
        let read = DeskThreadRead {
            thread: Some(*thread),
            before: *before,
            after: *after,
            ..Default::default()
        };
        self.desk_history(Some(*thread), &read, DESK_THREAD_READ_BYTES)
    }

    #[cfg(test)]
    pub(crate) fn desk_thread_call(
        &mut self,
        call: DeskThreadCall,
        surface: ActiveSurface,
    ) -> Result<(Value, bool, Vec<crate::latest_file::Written>), String> {
        let window = if let DeskThreadCall::Read(read) = &call {
            self.desk_history(
                self.desk_thread_call_target(&call),
                read,
                DESK_THREAD_PAGE_BYTES,
            )
            .map(|load| load())
        } else {
            None
        };
        let initial = self.desk_initial(&call).map(|load| load());
        self.desk_thread_call_prepared(call, surface, window, initial)
    }

    /// Use the owner's body lifetime in both command and window tests.
    /// A completed save can leave a resting thread on disk alone.
    #[cfg(test)]
    pub(super) fn load_for_call(&mut self, thread: Option<u64>) -> Option<u64> {
        let read =
            self.desk_thread_begin_call(thread)
                .map(|(thread, dir)| crate::runtime::DeskBodyRead {
                    thread,
                    body: crate::desk::thread_store::read_body(&dir, thread),
                });
        self.desk_thread_read_in(read)
    }

    #[cfg(test)]
    pub(crate) fn desk_thread_command(
        &mut self,
        caller: &str,
        command: &DeskThreadCommand,
    ) -> Result<Value, String> {
        if matches!(command, DeskThreadCommand::Search { .. }) {
            return self
                .desk_thread_search(self.node.as_str(), caller, command)?
                .settle();
        }
        let loaded = self.load_for_call(Self::desk_thread_command_target(command));
        let window = self
            .desk_command_history(caller, command)
            .map(|load| load());
        let answer = self.desk_thread_command_prepared(caller, command, window);
        self.desk_thread_end_call(loaded);
        answer
    }

    #[cfg(test)]
    pub(crate) fn desk_thread_page(
        &self,
        read: &DeskThreadRead,
        budget: usize,
    ) -> Result<DeskThreadPage, String> {
        let window = self
            .desk_history(read.thread, read, budget)
            .map(|load| load());
        self.desk_thread_page_prepared(read, budget, window)
    }

    /// The thread a call names, when it names one, so its body is read off
    /// the lock before the call runs.
    pub(crate) fn desk_thread_call_target(&self, call: &DeskThreadCall) -> Option<u64> {
        match call {
            // A source message names no thread: its bot's conversation
            // from that place is read in as a reply's thread is (review S2).
            // A Hide & Peek message asking for a new conversation has none yet.
            DeskThreadCall::Send(send) => send.thread.or_else(|| {
                let source = send
                    .source
                    .unwrap_or(crate::model::DeskThreadSource::Conversation);
                if send.new_conversation {
                    return None;
                }
                let bot = self.desk.bots.live(send.bot.as_deref()).ok()?;
                self.desk.threads.by_source(&bot.id, source)
            }),
            DeskThreadCall::Read(read) => read.thread.or_else(|| {
                read.pane
                    .as_deref()
                    .and_then(|pane| self.desk_pane_thread(pane))
            }),
            DeskThreadCall::Cancel(cancel) => Some(cancel.thread),
            DeskThreadCall::Stop(stop) => Some(stop.thread),
            DeskThreadCall::Topic(topic) => {
                let bot = self.desk.bots.live(topic.bot.as_deref()).ok()?;
                self.desk
                    .threads
                    .by_source(&bot.id, crate::model::DeskThreadSource::Conversation)
            }
            DeskThreadCall::Delete(_)
            | DeskThreadCall::Open(_)
            | DeskThreadCall::Gone(_)
            | DeskThreadCall::List(_)
            | DeskThreadCall::Threads(_)
            | DeskThreadCall::Find(_)
            | DeskThreadCall::ThreadsStop(_)
            | DeskThreadCall::BotCreate(_)
            | DeskThreadCall::BotEdit(_)
            | DeskThreadCall::BotDelete(_) => None,
            DeskThreadCall::StopTaken(taken) => Some(taken.thread),
            DeskThreadCall::TalkMore(more) => Some(more.thread),
            DeskThreadCall::Retry(retry) => Some(retry.thread),
            DeskThreadCall::Deliver(deliver) => Some(deliver.thread),
            DeskThreadCall::Approval(answer) => Some(answer.thread),
        }
    }

    /// Answers a call made from `surface`: its value, whether the screen
    /// changed, and the writes its answer must see on disk first (a taken
    /// message's, a thread delete's), which the caller waits for off the
    /// owner thread (`DeskThreadAnswer::settle`).
    pub(crate) fn desk_thread_call_prepared(
        &mut self,
        call: DeskThreadCall,
        surface: ActiveSurface,
        window: Prepared,
        initial: Option<Result<crate::desk::Initial, String>>,
    ) -> Result<(Value, bool, Vec<crate::latest_file::Written>), String> {
        if self.desk.worker.is_none() {
            return Err("desk_unavailable".into());
        }
        let encode = |value: Result<Value, serde_json::Error>| {
            value.map_err(|error| format!("desk_thread_encode: {error}"))
        };
        match call {
            DeskThreadCall::Send(mut send) => {
                send.initial = initial.transpose()?.map(Box::new);
                let check = send.check;
                // Only a window's box sends one, after hided's check; an
                // outside connection's post is no sign of the operator.
                if !check && send.author.is_operator() {
                    self.note_operator_active(surface);
                }
                let thread = send.thread;
                let sent = self.desk_thread_send(send, Some(surface)).map_err(|code| {
                    match thread {
                        Some(thread) => crate::diagnostic!(json!({
                            "component": "desk",
                            "kind": "desk.reply_refused",
                            "thread": thread,
                            "code": code,
                        })),
                        None => crate::diagnostic!(json!({
                            "component": "desk",
                            "kind": "desk.post_refused",
                            "code": code,
                        })),
                    }
                    code.to_owned()
                })?;
                let saving = (!check).then(|| self.desk.threads.unsaved()).flatten();
                Ok((
                    encode(serde_json::to_value(sent))?,
                    !check,
                    saving.into_iter().collect(),
                ))
            }
            DeskThreadCall::Read(read) => {
                let page = self.desk_thread_page_prepared(&read, DESK_THREAD_PAGE_BYTES, window)?;
                Ok((encode(serde_json::to_value(page))?, false, Vec::new()))
            }
            DeskThreadCall::List(list) => {
                let page = self.desk_thread_list(&list);
                Ok((encode(serde_json::to_value(page))?, false, Vec::new()))
            }
            // Answered by `Core::desk_thread_call`, whose caller's thread
            // reads the records a find needs.
            DeskThreadCall::Threads(_) | DeskThreadCall::Find(_) => Err("invalid_request".into()),
            DeskThreadCall::ThreadsStop(stop) => {
                self.desk.threads.finds.stop(&stop);
                Ok((json!({}), false, Vec::new()))
            }
            // A bot's settings window, answered to it alone with the
            // refusal's code (PRD Hide Bot 2 B4, B28, B29).
            DeskThreadCall::BotCreate(edit) => {
                let check = edit.check;
                let saved = self.desk_bot_create(edit).map_err(str::to_owned)?;
                Ok((encode(serde_json::to_value(saved))?, !check, Vec::new()))
            }
            DeskThreadCall::BotEdit(edit) => {
                let saved = self.desk_bot_edit(edit).map_err(str::to_owned)?;
                Ok((encode(serde_json::to_value(saved))?, true, Vec::new()))
            }
            // `3번 더` on a talk's last question (PRD bot-to-bot-talk 4).
            DeskThreadCall::TalkMore(more) => {
                let thread = self.desk_talk_more(more.thread).map_err(str::to_owned)?;
                Ok((json!({ "thread": thread }), true, Vec::new()))
            }
            // `지금 전달` on a waiting message (with-hide/hide#4185).
            DeskThreadCall::Deliver(deliver) => {
                self.desk_deliver(deliver.thread, deliver.id)
                    .map_err(str::to_owned)?;
                Ok((json!({ "thread": deliver.thread }), true, Vec::new()))
            }
            // `다시 시도` on a thread that stopped (`확인할 것`).
            DeskThreadCall::Retry(retry) => {
                self.note_operator_active(surface);
                let thread = self.desk_thread_retry(retry.thread, retry.since, Some(surface))?;
                Ok((json!({ "thread": thread }), true, Vec::new()))
            }
            // A phone's answer to an approval card (PRD bot-other-device 6).
            DeskThreadCall::Approval(answer) => {
                let thread = self.desk_answer_card(answer).map_err(str::to_owned)?;
                Ok((json!({ "thread": thread }), true, Vec::new()))
            }
            DeskThreadCall::BotDelete(delete) => {
                let deleted = self.desk_bot_delete(delete).map_err(str::to_owned)?;
                Ok((deleted, true, Vec::new()))
            }
            DeskThreadCall::Cancel(cancel) => {
                let cancelled = self.desk_thread_cancel(cancel.thread)?;
                Ok((encode(serde_json::to_value(cancelled))?, true, Vec::new()))
            }
            DeskThreadCall::Stop(stop) => {
                let stopped = self.desk_thread_stop(stop.thread)?;
                let changed = stopped.is_some();
                let stopped = stopped.unwrap_or_default();
                Ok((encode(serde_json::to_value(stopped))?, changed, Vec::new()))
            }
            DeskThreadCall::StopTaken(taken) => {
                let changed = self.desk_stop_taken(taken.thread, taken.item);
                Ok((json!({"thread": taken.thread}), changed, Vec::new()))
            }
            DeskThreadCall::Gone(gone) => {
                let gone = self.desk_threads_gone(&gone.threads)?;
                Ok((json!({"gone": gone}), false, Vec::new()))
            }
            DeskThreadCall::Open(open) => {
                let changed = self.desk_thread_open(open.thread)?;
                Ok((json!({"thread": open.thread}), changed, Vec::new()))
            }
            DeskThreadCall::Topic(topic) => {
                let bot = self
                    .desk
                    .bots
                    .live(topic.bot.as_deref())
                    .map_err(str::to_owned)?
                    .id
                    .clone();
                let room = self
                    .desk
                    .threads
                    .by_source(&bot, crate::model::DeskThreadSource::Conversation)
                    .ok_or("thread_not_found")?;
                let changed = self.desk_new_topic(room)?;
                // The room's row moves, so every window reads its page again.
                if changed {
                    self.desk_changed();
                }
                Ok((json!({"thread": room}), changed, Vec::new()))
            }
            DeskThreadCall::Delete(delete) => {
                let saving = self
                    .desk_thread_delete(delete.thread, delete.end_sessions)
                    .map_err(str::to_owned)?;
                Ok((json!({"thread": delete.thread}), true, saving))
            }
        }
    }

    /// A thread named to open with nothing sent (mission-156): one that left
    /// is refused, and its bot's kept side moves to it, the conversation the
    /// bot opens on next (E4); whether the side moved.
    fn desk_thread_open(&mut self, thread: u64) -> Result<bool, &'static str> {
        let line = self.desk.threads.line(thread).ok_or("thread_not_found")?;
        if self.desk.bots.leaving(line.bot.as_deref()) {
            return Err("thread_not_found");
        }
        let bot = self.desk.bots.owner(line.bot.as_deref()).to_owned();
        let before = self.desk.stored.lane.bot_sides.get(&bot).cloned();
        self.desk.stored.lane.change_side(bot.clone(), |side| {
            side.stand(Some(thread), None, None, crate::model::PanelTab::default());
        });
        if self.desk.stored.lane.bot_sides.get(&bot) == before.as_ref() {
            return Ok(false);
        }
        self.save_desk();
        self.compose_desk();
        Ok(true)
    }

    /// A post or a reply. `check` admits it and changes nothing, so hided
    /// commits the box's files only for a message that will go.
    pub(super) fn desk_thread_send(
        &mut self,
        mut send: DeskThreadSend,
        surface: Option<ActiveSurface>,
    ) -> Result<DeskThreadSent, &'static str> {
        if !self.desk.stored.settings.enabled {
            return Err("desk_off");
        }
        if send
            .context
            .as_ref()
            .is_some_and(|context| context.len() > crate::model::DESK_CONTEXT_BYTES)
        {
            return Err("message_size");
        }
        if send.picked.as_ref().is_some_and(|picked| !picked.fits()) {
            return Err("message_size");
        }
        // A source message joins its bot's one conversation from there,
        // which the first one makes (mission-156, E2); it names no thread.
        let source = send.source;
        if send.start.is_some() && (source.is_some() || send.thread.is_some() || surface.is_none())
            || matches!(
                send.start,
                Some(crate::model::DeskThreadStart::Message { .. })
            ) && send.intent.as_deref().is_none_or(str::is_empty)
        {
            return Err("invalid_request");
        }
        let hotkey = source == Some(crate::model::DeskThreadSource::Hotkey);
        if source == Some(crate::model::DeskThreadSource::Conversation)
            && (send.picked.is_some() || send.context.is_some())
            || surface.is_some()
                && source.is_some()
                && !hotkey
                && source != Some(crate::model::DeskThreadSource::Conversation)
        {
            return Err("invalid_request");
        }
        if send.new_conversation && (!hotkey || send.thread.is_some()) {
            return Err("invalid_request");
        }
        // A person's `@` of bots comes from a window's box (PRD
        // bot-to-bot-talk 3): one takes the message, several are the lead's
        // to hand the work to; an outside program speaks to one bot.
        if !send.to.is_empty() && (source.is_some() || surface.is_none()) {
            return Err("invalid_request");
        }
        if let Some(source) = source {
            let bot = self.desk.bots.live(send.bot.as_deref())?.id.clone();
            match send.thread {
                // A bot keeps many Hide & Peek conversations (operator
                // decision 2026-12-17, Doop page `Hide & Peek 작은 창 ·
                // 이어지는 흐름`): a send naming one continues it, one asking
                // for a new conversation starts one, and one naming none
                // joins the one that moved last.
                Some(thread) => {
                    if !hotkey
                        || !self.desk.threads.line(thread).is_some_and(|line| {
                            line.source == Some(source)
                                && self.desk.threads.recorded_bot(thread) == Some(bot.as_str())
                        })
                    {
                        return Err("invalid_request");
                    }
                }
                None if send.new_conversation => {}
                None => send.thread = self.desk.threads.by_source(&bot, source),
            }
            send.bot = Some(bot);
        }
        // A deleted bot's thread is leaving and takes no message (B28).
        if let Some(thread) = send.thread
            && self
                .desk
                .threads
                .line(thread)
                .is_some_and(|line| self.desk.bots.leaving(line.bot.as_deref()))
        {
            return Err("thread_not_found");
        }
        if send
            .intent
            .as_ref()
            .is_some_and(|intent| intent.len() > crate::model::DESK_BOT_VALUE_BYTES)
        {
            return Err("invalid_request");
        }
        // A post or a reply sent again answers what the first one made,
        // before or after a restart, and changes nothing (B52; PRD
        // external-connections B10).
        if let Some(mut sent) = self.desk_sent_before(&send) {
            // Only a connection reads on from its message (`hide bot read
            // --after`) and a source send from its window; a window's
            // post answers its thread alone.
            if surface.is_some() && source.is_none() {
                sent.item = None;
            }
            return Ok(sent);
        }
        if send.known {
            return Err("not_known");
        }
        if let Some(thread) = send.thread
            && self
                .desk
                .threads
                .line(thread)
                .is_some_and(ThreadLine::is_conversation)
            && self.desk.threads.body(thread).is_none()
        {
            return Err("desk_conversation_unreadable");
        }
        if let Some(thread) = send.thread
            && self.desk.threads.retry_full_history(thread)
        {
            return Err("desk_thread_unsaved");
        }
        let text = send.text.trim().to_owned();
        // Read from their hold, and taken out of it only once the message
        // is taken, so a refusal leaves them for the box (review round 2,
        // S4).
        let kept = self.desk_kept_files(&send.kept, true)?;
        if send.continue_with.is_some()
            && send
                .files
                .iter()
                .chain(&kept)
                .any(|file| file.path.contains('"'))
        {
            return Err("attachments");
        }
        if let Some(agent) = send.continue_with
            && let Some(sent) = self.desk_continue_thread(&send, agent, surface)?
        {
            return Ok(sent);
        }
        let named = match send.thread {
            _ if send.to.len() < 2 => Vec::new(),
            Some(thread) => self.desk_thread_named(thread, &send.to)?,
            None => {
                let room = self.desk.bots.live(send.bot.as_deref())?.id.clone();
                self.desk_talk_named(&room, &send.to, 1, |_| false)?
            }
        };
        let mut files = send.files;
        files.extend(kept);
        // A hotkey message goes on the agent, profile, model and effort its
        // small window showed at Enter (`DeskThreadSend::pick`), kept with
        // the message until its own turn (`desk_hotkey_switch`); a window
        // that had not read the conversation yet sends none, and it goes on
        // what its bar would have shown: the conversation's own choice, or
        // the bot's for its first.
        // The new conversation shows the bot box's pick until its first
        // send. Use that same pick for admission, the post and its preload.
        // An existing conversation and other sources keep their own picks.
        let first_room = surface.is_some()
            && source == Some(DeskThreadSource::Conversation)
            && send.thread.is_none();
        let pick = send
            .pick
            .take()
            .map(|pick| *pick)
            .or_else(|| {
                send.thread
                    .and_then(|thread| self.desk.threads.line(thread)?.next.clone())
            })
            .filter(|pick| hotkey && pick.agent.is_some())
            .or_else(|| {
                let bot = send.bot.as_deref().filter(|_| first_room)?;
                let shown = self.desk_selection(bot);
                shown.agent.map(|_| shown.clone())
            });
        // A message for a bot of another device runs on no agent of this
        // machine: that bot is reached, or the message waits for it.
        let away = match send.thread {
            Some(thread) if send.to.is_empty() => self.desk_away_leads(thread),
            _ => send
                .to
                .iter()
                .any(|to| crate::desk::thread_store::away::is_away(to)),
        };
        if send.check && away {
            let line = send
                .thread
                .and_then(|thread| self.desk.threads.line(thread));
            for to in &send.to {
                match line.filter(|line| line.away_seat(to).is_some()) {
                    Some(line) => self.desk_away_takes(line, to)?,
                    None => {
                        self.desk_callable(to)?;
                    }
                }
            }
            if let (true, Some(line)) = (send.to.is_empty(), line) {
                self.desk_away_led_to(line, send.ask)?;
            }
            if (text.is_empty() && files.len() + send.staged == 0)
                || text.len() > crate::desk::MAX_MESSAGE_BYTES
            {
                return Err("message_size");
            }
            if let Some(code) = Self::desk_mentions_refusal(&send.mentions) {
                return Err(code);
            }
            return Ok(DeskThreadSent {
                thread: send.thread.unwrap_or(0),
                item: None,
            });
        }
        if send.check {
            let again = match (send.thread, send.again) {
                (Some(thread), Some(again)) if files.is_empty() => self
                    .desk
                    .threads
                    .body(thread)
                    .map_or(0, |body| body.conversation.attachments_of(again).len()),
                _ => 0,
            };
            self.desk_thread_admits(
                send.thread,
                (send.bot.as_deref(), source),
                &text,
                &send.mentions,
                files.len() + send.staged + again,
                pick.as_ref(),
            )?;
            // A source message's thread is found again on its send, so a
            // check names none: a check naming a thread answers a post sent
            // again (hided's `run`).
            return Ok(DeskThreadSent {
                thread: send.thread.filter(|_| source.is_none()).unwrap_or(0),
                item: None,
            });
        }
        let person = send.author.is_operator();
        let (thread, item) = match send.thread {
            Some(thread) => {
                let answering = super::Answering {
                    ask: send.ask,
                    way: send.way,
                    surface,
                    author: send.author,
                    intent: send.intent,
                    context: send.context,
                    pick: pick.clone(),
                    spoken: send.spoken,
                    call: None,
                    prompt: None,
                    placed: None,
                };
                // An answer to a bot's question goes on in its talk; only a
                // work thread, which holds one, has one another bot asked.
                // Hide's own about lost work goes on in it too.
                let asked_by_bot = self
                    .desk
                    .threads
                    .line(thread)
                    .and_then(|line| line.ask.as_ref())
                    .is_some_and(|ask| ask.by.is_some() || ask.lost.is_some());
                let asking = self
                    .desk
                    .threads
                    .line(thread)
                    .is_some_and(|line| line.ask.is_some());
                let follows = person
                    .then(|| self.desk_result_follows(thread, send.from_conversation))
                    .flatten();
                let item = if self.desk_away_leads(thread) && send.to.is_empty() {
                    self.desk_away_led_reply(thread, &text, (send.mentions, files), answering)
                } else if send.to.is_empty() {
                    self.desk_thread_reply(
                        thread,
                        &text,
                        send.mentions,
                        files,
                        send.again,
                        answering,
                    )
                } else {
                    let words = super::talk::PersonWords {
                        text: &text,
                        mentions: send.mentions,
                        files,
                        again: send.again,
                    };
                    self.desk_talk_person(thread, words, answering, &send.to)
                };
                let answered_ask = asking
                    && self
                        .desk
                        .threads
                        .line(thread)
                        .is_some_and(|line| line.ask.is_none());
                // Words that were refused said nothing.
                if item.is_err()
                    && let Some((told, was)) = follows
                    && let Some(line) = self.desk.threads.line_mut(told)
                {
                    line.reporting = was;
                }
                let item = item?;
                if person {
                    self.desk_room_said(thread, item, send.from_conversation, answered_ask);
                }
                if let Some(again) = send.again {
                    self.desk_room_asked_again(thread, again, item);
                }
                // A person's word starts the thread's talk anew (PRD 4), but
                // for the answer to a bot's question, which goes on in it.
                let answered_bot = asked_by_bot
                    && self
                        .desk
                        .threads
                        .line(thread)
                        .is_none_or(|line| line.ask.is_none());
                if person && (!answered_bot || !named.is_empty()) {
                    self.desk_talk_spoke(thread, item, !send.to.is_empty());
                }
                if !named.is_empty() {
                    self.desk_talk_hands_out(thread, item, named);
                }
                (thread, Some(item))
            }
            None => {
                let thread = self.desk_thread_post(
                    send.bot.as_deref(),
                    &text,
                    send.mentions,
                    files,
                    send.intent,
                    super::PostFrom {
                        initial: send.initial,
                        source: if surface.is_none() {
                            Some(match &send.author {
                                crate::model::DeskThreadOpener::Connection { .. } => {
                                    DeskThreadSource::Connection
                                }
                                crate::model::DeskThreadOpener::Operator { from: Some(_) } => {
                                    DeskThreadSource::Program
                                }
                                _ => DeskThreadSource::Terminal,
                            })
                        } else {
                            source
                        },
                        opener: send.author,
                        surface,
                        context: send.context.as_deref(),
                        pick: pick.clone(),
                        spoken: send.spoken,
                        lead: send.to.first().filter(|_| send.to.len() == 1).cloned(),
                        named,
                    },
                )?;
                let item = self
                    .desk
                    .threads
                    .line(thread)
                    .and_then(|line| line.head_item);
                (thread, item)
            }
        };
        if !send.to.is_empty()
            && let (Some(item), Some(line)) = (item, self.desk.threads.line_mut(thread))
        {
            // At most the line's cap of messages waits behind the one at work.
            let over = line.named.len().saturating_sub(DESK_QUEUED_MAX);
            line.named.drain(..over);
            line.named.push(item);
            self.desk.threads.line_changed(thread);
        }
        // A message spoken in talk mode, from a window or a phone, is voice
        // used; a dictation that only filled a box is counted by the daemon.
        if send.spoken {
            self.note_feature_used(crate::product_analytics::Feature::Voice);
        }
        // A source message carries the window it was asked over, or none,
        // in its thread's line: that becomes its conversation's for
        // `hide app` when the message's turn starts, never while it waits
        // behind a turn under way (mission-156 round 2, A2, review N1, N3).
        // The message just taken stands in the line (no turn starts before
        // `desk_dispatch` below), last but for one that goes in a cut turn's
        // place; a reply that did not join the line (a command left out)
        // carries nothing.
        if hotkey
            && let Some(body) = self.desk.threads.body_mut(thread)
            && let Some(message) = body
                .queued
                .iter_mut()
                .rfind(|one| send.thread.is_none() || item == Some(one.id))
        {
            message.hotkey = Some(crate::model::DeskHotkeyAsk {
                picked: send.picked.take(),
                pick,
            });
        }
        // The box it was written in is sent from: the seat it opened ahead
        // is the message's now (mission-132).
        let from = match send.thread {
            Some(thread) => super::preload::DeskBox::Thread(thread),
            None => {
                let bot = self
                    .desk
                    .threads
                    .line(thread)
                    .map(|line| self.desk.bots.owner(line.bot.as_deref()).to_owned())
                    .ok_or("thread_not_found")?;
                super::preload::DeskBox::Post(bot)
            }
        };
        // Only the box that was written in hands over its seat. A first
        // conversation uses the post box and a hotkey reply uses its thread.
        // Other sources leave the post box ready for its next message.
        if surface.is_some()
            && (source.is_none() || first_room || (hotkey && send.thread.is_some()))
        {
            self.desk_preload_sent(from, thread);
        }
        self.desk_kept_files(&send.kept, false)?;
        // Only an explicit request to open the hotkey conversation moves
        // the side the operator left in the room.
        if hotkey
            && send.open
            && let Some(bot) = send.bot.clone()
        {
            self.desk.stored.lane.change_side(bot, |side| {
                side.stand(Some(thread), None, None, crate::model::PanelTab::default());
            });
        }
        // A question taken from Hide & Peek's small window is that
        // feature's use; its check and its retry returned above.
        if hotkey && surface.is_some() {
            self.note_feature_used(crate::product_analytics::Feature::HidePeek);
        }
        self.desk_changed();
        // A window learns the message a source send made, which the small
        // window draws its conversation from (review S7).
        Ok(DeskThreadSent {
            thread,
            item: item.filter(|_| surface.is_none() || source.is_some()),
        })
    }

    /// What a post or a reply sent again with its author's `intent` made
    /// the first time: the thread, and the message by its item id now. A
    /// post's key is its author's: a connection's never answers with a
    /// thread the operator's window or another connection made.
    pub(super) fn desk_sent_before(&self, send: &DeskThreadSend) -> Option<DeskThreadSent> {
        let intent = send.intent.as_deref()?;
        match send.thread {
            None => {
                let thread = self.desk.threads.by_intent(intent, Some(&send.author))?;
                // From the index line, which is always in memory: the thread's
                // body may have left it, and a retry reads none under the lock.
                let item = self.desk.threads.line(thread)?.head_item;
                Some(DeskThreadSent { thread, item })
            }
            Some(thread) => {
                if let Some((key, item)) = self.desk.threads.line(thread)?.continued.as_ref()
                    && key == intent
                    && send.continue_with.is_some()
                {
                    return Some(DeskThreadSent {
                        thread,
                        item: Some(*item),
                    });
                }
                // A source message's first one made its thread: sent again,
                // it finds the thread by its source and answers its head.
                if let Some(line) = self.desk.threads.line(thread)
                    && line.intent.as_deref() == Some(intent)
                    && line.opener.same_writer(&send.author)
                {
                    return Some(DeskThreadSent {
                        thread,
                        item: line.head_item,
                    });
                }
                let item = self
                    .desk
                    .threads
                    .body(thread)?
                    .sent_with(&send.author, intent)?;
                Some(DeskThreadSent {
                    thread,
                    item: Some(item),
                })
            }
        }
    }

    /// What follows a change a call made: what goes next, and the room.
    pub(in crate::runtime) fn desk_changed(&mut self) {
        self.desk_dispatch();
        self.save_desk();
        self.compose_desk();
        self.compose_desk_jobs();
    }

    /// Whether a message would be taken now, with nothing changed: the
    /// checks a post or a reply makes before it changes anything.
    pub(super) fn desk_thread_admits(
        &self,
        thread: Option<u64>,
        (bot, source): (Option<&str>, Option<crate::model::DeskThreadSource>),
        text: &str,
        mentions: &[crate::model::DeskMention],
        files: usize,
        on: Option<&crate::model::DeskSelection>,
    ) -> Result<(), &'static str> {
        if self.desk.threads.unreadable() {
            return Err("desk_threads_unreadable");
        }
        if (text.is_empty() && files == 0) || text.len() > crate::desk::MAX_MESSAGE_BYTES {
            return Err("message_size");
        }
        // The files are counted, not named, so only the chips are read
        // here; a message of files alone has no words (review round 2, S4).
        if let Some(code) = Self::desk_mentions_refusal(mentions) {
            return Err(code);
        }
        let parts = match thread {
            Some(thread) => Some((
                self.desk.threads.line(thread).ok_or("thread_not_found")?,
                self.desk.threads.body(thread).ok_or("thread_not_found")?,
            )),
            None => None,
        };
        // A reply goes on its thread's agent (thread 1 moved from a
        // `desk.json` that named none, on the default bot's pick); a post on
        // its bot's pick.
        // A hotkey message, the first or a later one, goes on the pick its
        // small window sent with it (`DeskThreadSend::pick`).
        // A thread switched to another agent, or a hotkey message's pick
        // (`DeskThreadSend::pick`), names the agent and profile it runs on.
        let (agent, profile) = match parts {
            _ if let Some(on) = on.filter(|on| on.agent.is_some()) => {
                (on.agent, super::profiles::kept(on.profile.clone()))
            }
            // The agent the next turn runs on: one chosen for it waits
            // there (mission-163 review S4).
            Some((line, _)) => (
                line.runs_next().0.or(self.desk.stored.selection.agent),
                line.runs_next().1.map(str::to_owned),
            ),
            None => {
                let bot = &self.desk.bots.live(bot)?.id;
                // A source conversation runs on the bot's own settings, never
                // the room box's pick for its next post (review S3).
                let selection = if source.is_some() {
                    self.desk_post_selection(bot, None)
                } else {
                    self.desk_box_selection(bot)
                };
                (selection.agent, selection.profile.clone())
            }
        };
        let agent = agent.ok_or("no_agent")?;
        self.desk_message_agent(
            agent,
            profile.as_deref(),
            thread.is_some() || source == Some(DeskThreadSource::Conversation),
            false,
        )?;
        let left_out = hide_desk::commands::kind(agent, self.agent_commands_of(agent), text)
            == hide_desk::commands::Kind::LeftOut;
        let restart = thread.is_some_and(|thread| self.desk_room_restart(thread, agent, text));
        // The reply's own rule ([`ThreadBody::reply_room`]), as it is
        // admitted for real: a command kept from the agent, or a restart
        // the room keeps, never waits.
        if let Some((line, body)) = parts
            && !left_out
            && !restart
            && !body.reply_room(line)
        {
            return Err("desk_queued_full");
        }
        if thread.is_none() {
            if left_out {
                return Err("desk_command_left_out");
            }
            if source != Some(crate::model::DeskThreadSource::Conversation) {
                self.desk.threads.admit_post(false)?;
            }
        }
        Ok(())
    }

    /// The held files a send names, taken from their hold unless it only
    /// checks; a path no hold has is refused.
    fn desk_kept_files(
        &mut self,
        paths: &[String],
        check: bool,
    ) -> Result<Vec<DeskAttachment>, &'static str> {
        let now = crate::links::now_ms();
        self.desk.kept.retain(|kept| now < kept.until);
        let mut files = Vec::new();
        for path in paths {
            let file = self
                .desk
                .kept
                .iter()
                .flat_map(|kept| kept.files.iter())
                .find(|file| &file.path == path)
                .cloned()
                .ok_or("attachments")?;
            files.push(file);
        }
        if !check {
            for kept in &mut self.desk.kept {
                kept.files.retain(|file| !paths.contains(&file.path));
            }
            self.desk.kept.retain(|kept| !kept.files.is_empty());
        }
        Ok(files)
    }

    /// The files cancelled posts hold for the box, which hided's keep of
    /// Desk's folder never removes.
    pub(super) fn desk_kept_in_use(&self) -> impl Iterator<Item = &DeskAttachment> {
        let now = crate::links::now_ms();
        self.desk
            .kept
            .iter()
            .filter(move |kept| now < kept.until)
            .flat_map(|kept| kept.files.iter())
    }

    /// The thread whose line holds the session a pane runs (B15), the
    /// session found as its tab finds it, however old its spawn.
    pub(super) fn desk_pane_thread(&self, pane: &str) -> Option<u64> {
        let index = self.desk_card_index();
        let cards = self.desk_thread_cards(
            &index,
            self.desk.threads.lines().flat_map(|line| &line.spawned),
        );
        let (intent, _) = cards.iter().find(|(_, found)| {
            found.card.pane_id.as_deref() == Some(pane)
                || found.row.is_some_and(|row| row.pane_id == pane)
        })?;
        index.threads.get(intent.as_str()).copied()
    }

    /// The thread `hide thread read` names, so its body is read off the
    /// lock first.
    pub(crate) fn desk_thread_command_target(command: &DeskThreadCommand) -> Option<u64> {
        match command {
            DeskThreadCommand::Stop { thread }
            | DeskThreadCommand::Read { thread, .. }
            | DeskThreadCommand::Reply { thread, .. }
            | DeskThreadCommand::Answer { thread, .. } => Some(*thread),
            DeskThreadCommand::List { .. }
            | DeskThreadCommand::Search { .. }
            | DeskThreadCommand::Bots {}
            | DeskThreadCommand::Send { .. }
            | DeskThreadCommand::Open { .. }
            | DeskThreadCommand::Call { .. }
            | DeskThreadCommand::Ask { .. } => None,
        }
    }

    /// `hide thread list|read` and `hide bot list|read`: the same rows and
    /// pages a window reads, the newest threads first and a 64 KiB budget
    /// that keeps one larger item whole. Hide Bot switched off still answers a pane with
    /// the threads it left (D-05, B42). An outside connection (`caller`)
    /// reads what its kind lets it (PRD external-connections B8, B9): a bot
    /// connection its own bot's threads alone, and either kind nothing while
    /// Hide Bot is off (B25).
    pub(crate) fn desk_thread_command_prepared(
        &self,
        caller: &str,
        command: &DeskThreadCommand,
        window: Prepared,
    ) -> Result<Value, String> {
        if !command.valid() {
            return Err("invalid_request".into());
        }
        let talker = self.desk_talker(caller)?;
        if talker.is_some() && self.desk_posts() == super::DeskPosts::Off {
            return Err(crate::access::BOT_OFF.into());
        }
        if let DeskThreadCommand::Bots {} = command {
            return self.desk_talk_bots(talker.as_ref());
        }
        if self.desk.threads.unreadable() {
            return Err("desk_threads_unreadable".into());
        }
        if let DeskThreadCommand::Read {
            device: Some(device),
            ..
        } = command
            && device != self.node.as_str()
        {
            return Err("thread_on_another_device".into());
        }
        let value = match command {
            DeskThreadCommand::List { limit, bot } => {
                let limit = limit.unwrap_or(DESK_THREAD_LIST_DEFAULT) as usize;
                let bot = self.desk_talk_bot(talker.as_ref(), bot.as_deref())?;
                let facts = self.desk_all_thread_facts();
                let none = Facts::default();
                let lines: Vec<&ThreadLine> = self
                    .desk
                    .threads
                    .listed()
                    .filter(|line| {
                        bot.as_deref()
                            .is_none_or(|bot| self.desk.bots.owner(line.bot.as_deref()) == bot)
                    })
                    .collect();
                serde_json::to_value(DeskThreadNewest {
                    threads: lines
                        .iter()
                        .rev()
                        .take(limit)
                        .map(|line| {
                            self.desk_thread_row_of(line, facts.get(&line.number).unwrap_or(&none))
                        })
                        .collect(),
                    more: lines.len() > limit,
                })
            }
            DeskThreadCommand::Read {
                thread,
                before,
                after,
                wait,
                ..
            } => {
                if let Some(talker) = &talker {
                    self.desk_talk_thread(talker, *thread)?;
                }
                let read = DeskThreadRead {
                    thread: Some(*thread),
                    before: *before,
                    after: *after,
                    ..Default::default()
                };
                // An item the thread does not hold is refused, and a wait on
                // one never starts (letter-59046).
                let window = window.transpose()?;
                if let Some(after) = after
                    && window.is_none()
                    && self
                        .desk
                        .threads
                        .body(*thread)
                        .is_some_and(|body| body.placed_after(*after).is_none())
                {
                    return Err("item_not_found".into());
                }
                // A wait is asked again as Hide moves: until it ends, its
                // answer is that it waits, and no page is made (D-31).
                let ended = if *wait {
                    let ended = self.desk_wait_end_with_history(
                        *thread,
                        *after,
                        window.as_ref().map(|w| w.has_reply),
                    );
                    if ended.is_none() {
                        self.desk.threads.line(*thread).ok_or("thread_not_found")?;
                        return Ok(json!({"waiting": true}));
                    }
                    ended
                } else {
                    None
                };
                let mut page =
                    self.desk_thread_page_prepared(&read, DESK_THREAD_READ_BYTES, window.map(Ok))?;
                page.ended = ended;
                serde_json::to_value(page)
            }
            // Changes, run by `Core::desk_thread_ask` and
            // `Core::desk_thread_talk` with their caller.
            DeskThreadCommand::Search { .. }
            | DeskThreadCommand::Open { .. }
            | DeskThreadCommand::Call { .. }
            | DeskThreadCommand::Stop { .. }
            | DeskThreadCommand::Ask { .. }
            | DeskThreadCommand::Answer { .. }
            | DeskThreadCommand::Send { .. }
            | DeskThreadCommand::Reply { .. }
            | DeskThreadCommand::Bots {} => return Err("invalid_request".into()),
        };
        value.map_err(|error| format!("desk_thread_encode: {error}"))
    }

    /// One page of a thread, its items' text within `budget` bytes.
    fn desk_thread_page_prepared(
        &self,
        read: &DeskThreadRead,
        budget: usize,
        window: Prepared,
    ) -> Result<DeskThreadPage, String> {
        let thread = read
            .thread
            .or_else(|| {
                read.pane
                    .as_deref()
                    .and_then(|pane| self.desk_pane_thread(pane))
            })
            .ok_or("thread_not_found")?;
        let line = self.desk.threads.line(thread).ok_or("thread_not_found")?;
        let body = self
            .desk
            .threads
            .body(thread)
            .ok_or(if line.is_conversation() {
                "desk_conversation_unreadable"
            } else {
                "thread_not_found"
            })?;
        let facts = self.desk_thread_facts_of(thread);
        let Window {
            start,
            items: mut page_items,
            more,
            newer,
            ..
        } = match window {
            Some(result) => result?,
            None if body.conversation.archive.empty() => body.window(None, read, budget)?,
            None => return Err("thread_not_found".into()),
        };
        self.desk_fill_chips(&mut page_items);
        let folded_asks: Vec<u64> = page_items
            .iter()
            .filter_map(|item| match item {
                DeskItem::Ask { id, .. } if line.folds(*id) => Some(*id),
                _ => None,
            })
            .collect();
        let index = self.desk_card_index();
        let mut cards = self.desk_thread_cards(&index, &line.spawned);
        let spawned = line
            .spawned
            .iter()
            .map(|spawned| {
                let card = cards.remove(&spawned.intent).map(|found| found.card);
                DeskThreadSpawnedSnapshot {
                    job_id: spawned.intent.clone(),
                    pane_id: card.as_ref().and_then(|card| card.pane_id.clone()),
                    card,
                }
            })
            .collect();
        // The sessions every chip the page draws names, newest first: its
        // waiting replies', its items' and its first post's.
        let session_panes = |mentions: &'_ [crate::model::DeskMention]| -> Vec<String> {
            mentions
                .iter()
                .filter(|mention| mention.kind == crate::model::DeskMentionKind::Session)
                .map(|mention| mention.id.clone())
                .collect()
        };
        let drawn: Vec<String> = body
            .queued
            .iter()
            .rev()
            .flat_map(|message| session_panes(&message.mentions))
            .chain(
                page_items
                    .iter()
                    .rev()
                    .flat_map(item_panes)
                    .map(str::to_owned),
            )
            .chain(session_panes(&body.head.mentions))
            .collect();
        let mut seen = HashSet::new();
        let named = drawn
            .iter()
            .filter(|pane| seen.insert(pane.as_str()))
            .filter_map(|pane| index.rows.get(pane.as_str()))
            .map(|row| self.desk_row_card(row, &index))
            .collect();
        let named_panes: HashSet<&str> = drawn.iter().map(String::as_str).collect();
        let records = self
            .snapshot
            .desk_jobs
            .as_deref()
            .map(|jobs| {
                jobs.records
                    .iter()
                    .filter(|record| named_panes.contains(record.pane_id.as_str()))
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();
        // Every chip the page draws: the first post's, its items' and its
        // waiting replies', and the threads a reply's words name
        // (`@thread(<n> <title>)`, mission-132), each gone thread once.
        let gone_threads: BTreeSet<u64> = body
            .head
            .mentions
            .iter()
            .chain(
                page_items
                    .iter()
                    .filter_map(|item| match item {
                        DeskItem::User { mentions, .. } => Some(mentions),
                        _ => None,
                    })
                    .flatten(),
            )
            .chain(body.queued.iter().flat_map(|message| &message.mentions))
            .filter(|mention| mention.kind == DeskMentionKind::Thread)
            .filter_map(|mention| mention.id.parse::<u64>().ok())
            .chain(page_items.iter().flat_map(|item| match item {
                DeskItem::Reply { text, .. } => named_threads(text),
                _ => Vec::new(),
            }))
            .filter(|number| self.desk.threads.line(*number).is_none())
            .collect();
        let cleared = self.desk.cleared.get(&thread);
        let asked = self.desk_thread_page_question(line, &facts);
        let (threads, threads_more) = self.desk_page_threads(line, &page_items, budget);
        // Led by a bot of another device, it runs on what its seat there
        // told (PRD bot-other-device).
        let (away_agent, away_model, away_effort) = self.desk_away_runs(line).unwrap_or_default();
        Ok(DeskThreadPage {
            start,
            threads,
            threads_more,
            row: self.desk_thread_row_of(line, &facts),
            agent: line.agent.or(away_agent),
            model: line.model.clone().or(away_model),
            effort: line.effort.clone().or(away_effort),
            profile: line.profile.clone(),
            next: line.next.clone(),
            switch: line.switch.clone(),
            topic_due: line.topic_due,
            choice: crate::model::ThreadChoice::of(
                &hide_agent_adapter::LaunchChoice {
                    model: line.model.clone(),
                    effort: line.effort.clone(),
                },
                self.desk.threads.choice(thread),
            ),
            head: DeskThreadHeadSnapshot {
                author: line.opener.clone(),
                is_start: line.head_is_start,
                item: body.head.item,
                text: body.head.text.clone(),
                mentions: body.head.mentions.clone(),
                attachments: body.head.attachments.clone(),
                at_unix_ms: body.head.at_ms,
            },
            items: page_items,
            more,
            // What only the agent reads of a waiting message (an answer's
            // question, a source message's context) stays in the thread's
            // file and the seat, never in a read (review S11). One that
            // stands in the conversation already (a bot's call, what its lead
            // is told) is listed only while the operator has to let it go.
            queued: body
                .queued
                .iter()
                .filter(|message| message.id != body.head.item)
                .filter(|message| !message.placed || line.paused || line.held())
                .map(|message| self.desk_waiting_message(line, message))
                .collect(),
            queued_max: DESK_QUEUED_MAX,
            queued_paused: line.paused && !body.queued.is_empty(),
            queued_held: line.held() && !body.queued.is_empty(),
            queued_cleared: cleared.map(|cleared: &DeskCleared| crate::model::InputQueueCleared {
                count: cleared.messages.len(),
                until_unix_ms: cleared.until,
                refused: cleared.refused,
            }),
            spawned,
            cards: named,
            records,
            gone_threads: gone_threads.into_iter().collect(),
            question: asked.question,
            question_folds: asked.folds,
            held_question: asked.held,
            folded_asks,
            context: self.desk.threads.context(thread).map(Into::into),
            newer,
            ended: None,
        })
    }

    /// The threads older than `before`, oldest first.
    /// Rows older than `before`, of bot `bot`'s threads alone when it names
    /// one (PRD Hide Bot 2: a room reads its own past the section's newest).
    pub(crate) fn desk_thread_list(&self, list: &DeskThreadListCall) -> DeskThreadListPage {
        let older: Vec<&ThreadLine> = self
            .desk
            .threads
            .listed()
            // The center list's pages hold no source conversation (E3).
            .filter(|line| line.number < list.before && !line.lasting())
            .filter(|line| {
                list.bot
                    .as_deref()
                    .is_none_or(|bot| self.desk.bots.owner(line.bot.as_deref()) == bot)
            })
            .filter(|line| {
                list.since
                    .is_none_or(|rev| self.desk.threads.rev(line.number) > rev)
            })
            .collect();
        if older.is_empty() {
            return DeskThreadListPage {
                rows: Vec::new(),
                more: false,
            };
        }
        let bound = older.len().saturating_sub(DESK_THREAD_ROWS);
        // A find's hit before the page's bound widens it back to that post.
        let from = list.through.map_or(bound, |through| {
            bound.min(older.partition_point(|line| line.number < through))
        });
        let none = Facts::default();
        let facts = self.desk_all_thread_facts();
        DeskThreadListPage {
            rows: older[from..]
                .iter()
                .map(|line| self.desk_thread_row_of(line, facts.get(&line.number).unwrap_or(&none)))
                .collect(),
            more: from > 0,
        }
    }

    /// Files held for the box's next message once (B24): a taken-back
    /// post's, or a send's that hided committed and the core then refused
    /// (review O5); past [`DESK_KEPT_MAX`] holds the oldest goes.
    pub(crate) fn desk_hold_files(&mut self, files: Vec<DeskAttachment>) {
        if files.is_empty() {
            return;
        }
        if self.desk.kept.len() >= DESK_KEPT_MAX {
            self.desk.kept.pop_front();
        }
        self.desk.kept.push_back(Kept {
            until: crate::links::now_ms() + DESK_KEPT_MS,
            files,
        });
    }

    /// A thread deleted for good from its row's right-click: its seat and
    /// its conversation go at once, a turn under way stopped, as a bot's
    /// delete takes its threads (`desk_threads_leave`); the sessions it
    /// started run on as the operator's own, or with `end_sessions` end in
    /// the same event as `hide agent end` ends each (`thread_end.rs`,
    /// with-hide/hide#3784), a mission stays as it is either way, and
    /// its bot and that bot's Memory stay. The answer waits for the index
    /// without its line and the removal of its file (review round 1, C1),
    /// and the same delete asked again, after a write failed or took too
    /// long, writes both again: a thread with no line left is deleted.
    pub(super) fn desk_thread_delete(
        &mut self,
        thread: u64,
        end_sessions: bool,
    ) -> Result<Vec<crate::latest_file::Written>, &'static str> {
        if self.desk.threads.unreadable() {
            return Err("desk_threads_unreadable");
        }
        let listed = match self.desk.threads.line(thread) {
            // A deleted bot's thread is already leaving with it (B28).
            Some(line) if self.desk.bots.leaving(line.bot.as_deref()) => {
                return Err("thread_not_found");
            }
            Some(line) if line.is_conversation() => return Err("invalid_request"),
            listed => listed.is_some(),
        };
        // A number no thread ever took is refused before anything is
        // queued, so no removal waits on a path a later post saves its body
        // to (review round 2, C1).
        if !listed && (thread == 0 || thread >= self.desk.threads.next_number()) {
            return Err("thread_not_found");
        }
        // `세션도 끝내기`: the sessions its row listed, read before the thread
        // leaves, end in this same event (with-hide/hide#3784); asked again
        // once it left, the ones that did not end are ended again, and
        // `스레드만 지우기` then leaves them running.
        let ending = if end_sessions {
            self.desk_thread_session_ids(thread, listed)
        } else {
            self.desk_thread_keep_unended(thread);
            Vec::new()
        };
        // The line is gone from every list now; its file follows its index
        // line as a swept thread's does.
        let saving = self
            .desk_threads_leave(&[thread], super::seats::Close::ThreadDeleted)
            .unwrap_or_default();
        if listed {
            crate::diagnostic!(json!({
                "component": "desk", "kind": "desk.thread_deleted", "thread": thread,
                "end_sessions": end_sessions,
            }));
            // An automation that wakes it stops (round-3 decision 7).
            self.automations_thread_deleted(thread);
            self.compose_desk_sections();
        }
        self.desk_thread_end_sessions(thread, ending);
        Ok(saving)
    }

    /// Which of `threads` are gone, each once, as a page names its chips'
    /// (`gone_threads`): no line in the index. At most
    /// [`crate::model::DESK_THREAD_GONE_MAX`] a call, so a window holding more
    /// asks again for the rest.
    fn desk_threads_gone(&self, threads: &[u64]) -> Result<Vec<u64>, &'static str> {
        if threads.len() > crate::model::DESK_THREAD_GONE_MAX {
            return Err("invalid_request");
        }
        if self.desk.threads.unreadable() {
            return Err("desk_threads_unreadable");
        }
        let gone: BTreeSet<u64> = threads
            .iter()
            .copied()
            .filter(|number| self.desk.threads.line(*number).is_none())
            .collect();
        Ok(gone.into_iter().collect())
    }

    /// ■ in thread `thread`'s box (`desk_stop`): refused while Hide Bot is
    /// off, as every other press but its switch is (D-76); None when no turn
    /// was under way.
    fn desk_thread_stop(&mut self, thread: u64) -> Result<Option<DeskThreadStopped>, String> {
        if !self.desk.stored.settings.enabled {
            return Err("desk_off".into());
        }
        // A guest's seat and a leaving bot's thread stand on no screen, so no
        // box of a window or a phone stops them.
        let shown = self
            .desk
            .threads
            .line(thread)
            .is_some_and(|line| line.listed() && !self.desk.bots.leaving(line.bot.as_deref()));
        if !shown || self.desk.threads.body(thread).is_none() {
            return Err("thread_not_found".into());
        }
        let stopped = self.desk_stop(thread, true);
        if stopped.is_some() {
            self.save_desk();
            self.compose_desk();
        }
        Ok(stopped)
    }

    pub(super) fn desk_thread_cancel(
        &mut self,
        thread: u64,
    ) -> Result<DeskThreadCancelled, String> {
        let waits = !self
            .desk
            .threads
            .line(thread)
            .is_some_and(ThreadLine::is_conversation)
            && self.desk.seats.of(thread).is_none()
            && self.desk.threads.body(thread).is_some_and(|body| {
                body.conversation.items.is_empty()
                    && body
                        .queued
                        .first()
                        .is_some_and(|message| message.id == body.head.item)
            });
        if self.desk.threads.line(thread).is_none() {
            return Err("thread_not_found".into());
        }
        if !waits {
            refused("desk_thread_taken");
            return Err("desk_thread_taken".into());
        }
        let by_bot = self
            .desk
            .threads
            .line(thread)
            .and_then(|line| line.origin)
            .is_some_and(|origin| origin.opened_by == crate::model::DeskThreadOpenedBy::Bot);
        let body = self.desk.threads.remove(thread).ok_or("thread_not_found")?;
        let mut head = body.head;
        if by_bot {
            head.text.clear();
            head.mentions.clear();
            head.attachments.clear();
        }
        self.desk_hold_files(head.attachments.clone());
        self.desk.cleared.remove(&thread);
        self.drop_left_thread_desks();
        self.compose_desk();
        Ok(DeskThreadCancelled {
            text: head.text,
            mentions: head.mentions,
            kept: head.attachments,
        })
    }
}

/// What a find over a Hide Bot conversation reads
/// (`runtime::session_thread::find`): the hits taken under the lock from
/// what memory holds, or the files to read off it.
pub(in crate::runtime) enum DeskFindRecord {
    Hits(Vec<u64>),
    File {
        held: Option<Box<ThreadBody>>,
        thread: u64,
        dir: std::path::PathBuf,
    },
    /// A room some of whose posts are longer than their row holds and whose
    /// body memory does not hold: newest first, each a hit or a thread whose
    /// first post its file says in full.
    Posts {
        posts: Vec<RoomPost>,
        dir: std::path::PathBuf,
    },
    /// No such thread or room on this core.
    Missing,
}

/// A room's post in a find over the room: a hit, or one whose first post is
/// read whole from its thread's file.
pub(in crate::runtime) enum RoomPost {
    Hit(u64),
    Read(u64),
}

impl Runtime {
    /// The project filter a room's find searches under; none for a thread.
    pub(in crate::runtime) fn desk_find_filter(
        &self,
        place: &crate::model::BotConversation,
    ) -> Option<crate::model::DeskBotFilter> {
        match place {
            crate::model::BotConversation::Room(bot) => {
                self.desk.stored.lane.bot_filters.get(bot).cloned()
            }
            crate::model::BotConversation::Thread(_) => None,
        }
    }

    /// The record a find over `place` searches for `needle` (lowercase):
    /// a room's posts whole, of its bot's threads its project filter lists,
    /// newest first, by the text its rows hold, and a post longer than
    /// [`crate::desk::thread_store::LINE_TEXT_BYTES`] by its thread's first
    /// post, read from its file when memory does not hold it; a thread's
    /// replies and first post from its body, read the same way.
    pub(in crate::runtime) fn desk_find_record(
        &self,
        place: &crate::model::BotConversation,
        needle: &str,
    ) -> DeskFindRecord {
        match place {
            crate::model::BotConversation::Room(bot) => {
                if self.desk.bots.live(Some(bot)).is_err() {
                    return DeskFindRecord::Missing;
                }
                let filter = self.desk.stored.lane.bot_filters.get(bot);
                let found = |text: &str| text.to_lowercase().contains(needle);
                let posts: Vec<RoomPost> = self
                    .desk
                    .threads
                    .listed()
                    .rev()
                    .filter(|line| self.desk.bots.owner(line.bot.as_deref()) == bot)
                    // The room's find holds what its list holds (review S6).
                    .filter(|line| !line.lasting())
                    .filter(|line| passes_filter(line, filter))
                    .filter_map(|line| {
                        let whole = if line.text_cut {
                            self.desk
                                .threads
                                .body(line.number)
                                .map(|body| body.head.text.as_str())
                        } else {
                            Some(line.text.as_str())
                        };
                        match whole {
                            Some(text) => found(text).then_some(RoomPost::Hit(line.number)),
                            None => Some(RoomPost::Read(line.number)),
                        }
                    })
                    .collect();
                let held: Option<Vec<u64>> = posts
                    .iter()
                    .map(|post| match post {
                        RoomPost::Hit(number) => Some(*number),
                        RoomPost::Read(_) => None,
                    })
                    .collect();
                if let Some(hits) = held {
                    return DeskFindRecord::Hits(hits);
                }
                self.desk
                    .threads
                    .dir()
                    .map_or(DeskFindRecord::Missing, |dir| DeskFindRecord::Posts {
                        posts,
                        dir,
                    })
            }
            crate::model::BotConversation::Thread(thread) => {
                if self.desk.threads.line(*thread).is_none() {
                    return DeskFindRecord::Missing;
                }
                let held = self.desk.threads.body(*thread);
                self.desk
                    .threads
                    .dir()
                    .map_or(DeskFindRecord::Missing, |dir| DeskFindRecord::File {
                        held: held.cloned().map(Box::new),
                        thread: *thread,
                        dir,
                    })
            }
        }
    }
}

/// Whether the room's project filter lists `line`, as the 스레드 tab
/// draws it (`passesFilter` in `web/src/deskBots.ts`); where it was opened
/// is [`opened_in`]'s.
fn passes_filter(line: &ThreadLine, filter: Option<&crate::model::DeskBotFilter>) -> bool {
    match filter {
        None => true,
        Some(crate::model::DeskBotFilter::NoProject) => line.projects.is_empty(),
        Some(crate::model::DeskBotFilter::Project { id }) => {
            line.projects.iter().any(|project| &project.id == id)
        }
    }
}

/// Whether `line`, one of a bot's threads other than its lasting
/// conversation, was opened as `opened` says (`거르기 › 어디서 연 스레드`);
/// none takes every one. A place outside is named as `DeskOutsidePlace`
/// names it: a connection by its id, a program by its name.
fn opened_in(line: &ThreadLine, opened: Option<&crate::model::DeskThreadsOpened>) -> bool {
    use crate::model::{DeskThreadOpener, DeskThreadsOpened};
    let automation = matches!(line.opener, DeskThreadOpener::Automation { .. });
    match opened {
        None => true,
        Some(DeskThreadsOpened::Room) => line.source.is_none() && !automation,
        Some(DeskThreadsOpened::Automation) => line.source.is_none() && automation,
        Some(DeskThreadsOpened::Outside) => line.source.is_some(),
        Some(DeskThreadsOpened::Place { place, id, name }) => {
            line.source == Some(*place)
                && match (&line.opener, place) {
                    (
                        DeskThreadOpener::Connection { id: own, .. },
                        crate::model::DeskThreadSource::Connection,
                    ) => id.as_ref() == Some(own),
                    (_, crate::model::DeskThreadSource::Connection) => false,
                    (
                        DeskThreadOpener::Operator { from },
                        crate::model::DeskThreadSource::Program,
                    ) => from == name,
                    (_, crate::model::DeskThreadSource::Program) => false,
                    _ => true,
                }
        }
    }
}

/// The items of a thread whose words hold `needle` (lowercase), newest
/// first and its first post last: the operator's words and the bot's, as
/// the replies draw them; a letter, a card, a notice and what a turn did
/// besides its words are not searched, as a session's find searches none.
pub(in crate::runtime) fn desk_body_hits(
    body: &ThreadBody,
    dir: &std::path::Path,
    needle: &str,
    limit: usize,
    cancel: &std::sync::atomic::AtomicBool,
) -> (Vec<u64>, bool) {
    let found = |text: &str| text.to_lowercase().contains(needle);
    let mut incomplete = false;
    let mut hits = Vec::new();
    for number in (1..=body.conversation.archive.parts + 1).rev() {
        if cancel.load(std::sync::atomic::Ordering::SeqCst) {
            return (hits, incomplete);
        }
        let part = body.history_part(Some(dir), number);
        for item in part.iter().rev() {
            if matches!(
                item,
                DeskItem::Notice {
                    notice: crate::model::DeskNotice::HistoryGap,
                    ..
                }
            ) {
                incomplete = true;
            }
            if item.id() != body.head.item
                && matches!(item,DeskItem::User{text,..} | DeskItem::Reply{text,..} if found(text))
            {
                hits.push(item.id());
                if hits.len() == limit {
                    return (hits, incomplete);
                }
            }
        }
    }
    if found(&body.head.text) {
        hits.push(body.head.item);
    }
    (hits, incomplete)
}

#[cfg(test)]
pub(super) mod tests {
    use super::super::threads;
    use std::path::Path;
    use std::sync::mpsc::Receiver;

    use serde_json::{Value, json};

    use super::super::seat::{EndCause, SeatOrder, SeatReport, TurnOutcome};
    use super::super::tests::{event, opened, opened_in, sent, stop};
    use super::super::worker::{Order, Report};
    use crate::desk::AdapterId;
    use crate::model::{DESK_KEPT_MAX, DESK_QUEUED_MAX, DeskThreadCommand};
    use crate::runtime::Runtime;
    use hide_kit::layout;

    /// A Desk on Claude whose store lives under `root`, read as a start
    /// reads it, so a second call is the next start of the same folder.
    pub(in crate::runtime::desk) fn started(root: &Path) -> (Runtime, Receiver<Order>) {
        started_on(root, "test-node")
    }

    /// [`started`] on the machine whose own node is `node`.
    pub(in crate::runtime::desk) fn started_on(
        root: &Path,
        node: &str,
    ) -> (Runtime, Receiver<Order>) {
        let (mut runtime, received) = super::super::tests::runtime_on(root, node);
        let state = root.join("state");
        let mut desk = crate::desk::restore(&state);
        desk.stored.settings.enabled = true;
        // One seat, so a thread waits in the seat line behind another; the
        // seats' tests below run several (`tests::seats`, `desk/seats.rs`).
        desk.stored.settings.threads_cap = Some(1);
        runtime.install_desk_store(desk);
        // A later start reads the choice the first one kept.
        event(&mut runtime, "desk_select", json!({"agent": "claude"}));
        (runtime, received)
    }

    /// A call as a window writes it, through the path `Core::desk_thread_call`
    /// takes: a body the threads let go once it was on disk is read first,
    /// so a call never depends on whether the save landed before it
    /// (issue #3401).
    pub(in crate::runtime::desk) fn call(
        runtime: &mut Runtime,
        call: Value,
    ) -> Result<Value, String> {
        let call: crate::model::DeskThreadCall = serde_json::from_value(call).expect("a call");
        if let crate::model::DeskThreadCall::Threads(read) = &call {
            return crate::DeskThreadAnswer::finding(runtime.desk_threads_read(read)?).settle();
        }
        let loaded = runtime.load_for_call(runtime.desk_thread_call_target(&call));
        let message = matches!(&call, crate::model::DeskThreadCall::Send(_));
        let answered =
            runtime.desk_thread_call(call, crate::product_analytics::ActiveSurface::Desktop);
        runtime.desk_thread_end_call(loaded);
        // As hided does, off the lock: the answer once its files are on disk.
        let ending = runtime.desk_take_sessions_end();
        answered.and_then(|(value, _, saving)| {
            crate::DeskThreadAnswer::new(value, saving, ending)
                .of_message(message)
                .settle()
        })
    }

    pub(in crate::runtime::desk) fn rows(runtime: &Runtime) -> Vec<Value> {
        let section = runtime.snapshot.desk_threads.as_deref().expect("threads");
        serde_json::to_value(&section.rows)
            .unwrap()
            .as_array()
            .unwrap()
            .clone()
    }

    /// `스레드 지우기…`: a thread deleted from its row leaves every list at
    /// once with its seat and its conversation, a chip that names it reads
    /// as gone, the session it started runs on as the operator's own (its
    /// row said it still ran), a mission it took stays as it is, and its bot
    /// stays; a second delete answers as the first did (review round 1, C1).
    #[test]
    fn a_deleted_thread_leaves_every_list_and_its_sessions_run_on_as_the_operator_s() {
        let root = tempfile::tempdir().unwrap();
        let mut fixture = super::super::parent::tests::Bot::new(root.path());
        let child = fixture.ledger.agents.last().unwrap().id.clone();
        let runtime = &mut fixture.runtime;
        assert_eq!(runtime.bot_work_kept().len(), 1);
        runtime.compose_desk_sections();
        let row = |runtime: &Runtime, number: u64| {
            rows(runtime)
                .into_iter()
                .find(|row| row["number"] == number)
        };
        assert_eq!(row(runtime, 1).unwrap()["running"], 1, "its session runs");
        let mut mission = crate::missions::tests::mission();
        mission.conductor.agent_id = Some(child);
        runtime.missions.book.missions.push(mission.clone());
        let chip = json!([{"kind": "thread", "id": "1", "name": "fix"}]);
        let naming = call(
            runtime,
            json!({"send": {"text": "@fix 이어서", "mentions": chip}}),
        )
        .unwrap()["thread"]
            .as_u64()
            .unwrap();
        assert!(runtime.desk.seats.of(1).is_some(), "it rests in its seat");

        assert_eq!(
            call(runtime, json!({"delete": {"thread": 1}})),
            Ok(json!({"thread": 1}))
        );
        assert!(row(runtime, 1).is_none(), "it left the room at once");
        assert!(runtime.desk.seats.of(1).is_none(), "its seat closed");
        assert!(
            runtime.bot_work_kept().is_empty(),
            "its session is the operator's"
        );
        assert_eq!(
            runtime.missions.book.missions,
            [mission],
            "the mission stays"
        );
        let page = call(runtime, json!({"read": {"thread": naming}})).unwrap();
        assert_eq!(page["gone_threads"], json!([1]), "a chip naming it is gone");
        let desk = runtime.snapshot.desk.as_deref().unwrap();
        assert!(
            desk.bots.iter().any(|bot| bot.id == "hide"),
            "its bot stays"
        );
        assert_eq!(
            call(runtime, json!({"delete": {"thread": 1}})),
            Ok(json!({"thread": 1}))
        );
    }

    /// Operator decision 2026-12-04: a thread's desk is that thread's, so a
    /// deleted thread takes it along, and the room's desk is in front where
    /// it was; another thread's desk stays.
    #[test]
    fn a_deleted_thread_takes_its_desk_along() {
        use crate::desk::{DeskSlot, ThreadDesk};
        use crate::view_layout::{DisplayKind, Layout, ViewOrigin};
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, _received) = started(root.path());
        call(&mut runtime, json!({"send": {"text": "지울 글"}})).unwrap();
        call(&mut runtime, json!({"send": {"text": "남을 글"}})).unwrap();
        let desk = |thread: u64| {
            let mut views = Layout::default();
            let area = views.active_area().id.clone();
            let mut file = views.new_display("/p/a.md", DisplayKind::File, None, false);
            file.origin = Some(ViewOrigin {
                device_id: "d".into(),
                path: "/p".into(),
            });
            views.append(&area, file).unwrap();
            ThreadDesk {
                thread,
                used_ms: 1,
                views,
            }
        };
        runtime.desk.stored.thread_views = vec![desk(1), desk(2)];
        runtime.desk.front = DeskSlot::Thread(1);

        assert_eq!(
            call(&mut runtime, json!({"delete": {"thread": 1}})),
            Ok(json!({"thread": 1}))
        );

        let kept: Vec<u64> = runtime
            .desk
            .stored
            .thread_views
            .iter()
            .map(|desk| desk.thread)
            .collect();
        assert_eq!(kept, [2]);
        assert_eq!(runtime.desk.front, DeskSlot::Room);
    }

    /// Each thread's desk is saved in `desk.json` beside the room's, and a
    /// start installs it with the thread index (operator decision
    /// 2026-12-04): the desk of a thread that is still there comes back, and
    /// one whose thread left while Hide was stopped does not.
    #[test]
    fn a_threads_desk_comes_back_on_the_next_start_and_one_whose_thread_left_does_not() {
        use crate::desk::{DeskSlot, ThreadDesk};
        use crate::view_layout::{DisplayKind, Layout, ViewOrigin};
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = started(root.path());
        call(&mut runtime, json!({"send": {"text": "남을 글"}})).unwrap();
        let desk = |thread: u64| {
            let mut views = Layout::default();
            let area = views.active_area().id.clone();
            let mut file = views.new_display("/p/a.md", DisplayKind::File, None, false);
            file.origin = Some(ViewOrigin {
                device_id: "d".into(),
                path: "/p".into(),
            });
            views.append(&area, file).unwrap();
            ThreadDesk {
                thread,
                used_ms: 1,
                views,
            }
        };
        // No thread 7 was ever made here: its desk is one whose thread left.
        runtime.desk.stored.thread_views = vec![desk(1), desk(7)];
        runtime
            .save_desk_written()
            .expect("a store")
            .wait(std::time::Duration::from_secs(5))
            .expect("written");
        drop((runtime, received));

        let (mut runtime, _received) = started(root.path());
        let kept: Vec<u64> = runtime
            .desk
            .stored
            .thread_views
            .iter()
            .map(|desk| desk.thread)
            .collect();
        assert_eq!(kept, [1]);
        assert!(event(
            &mut runtime,
            "desk_front",
            json!({"bot": "hide", "thread": 1})
        ));
        assert_eq!(runtime.desk.front, DeskSlot::Thread(1));
        let paths: Vec<String> = runtime.desk.stored.thread_views[0]
            .views
            .displays()
            .map(|display| display.path.clone())
            .collect();
        assert_eq!(paths, ["/p/a.md"]);
    }

    /// Review round 1, C1: a thread delete answers once its file is gone
    /// from the disk; a removal that fails answers `desk_thread_unsaved`,
    /// and the same delete asked again removes the file and answers as the
    /// first would have.
    #[test]
    fn a_thread_delete_whose_file_stays_is_refused_and_done_when_asked_again() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, _received) = started(root.path());
        call(&mut runtime, json!({"send": {"text": "지울 글"}})).unwrap();
        let file =
            layout::desk_thread_file(&layout::desk_threads_dir(&root.path().join("state")), 1);
        // The index is written after the file it names.
        let index = runtime.desk.threads.changed_written(1).expect("a store");
        assert_eq!(index.wait(crate::latest_file::DISK_WAIT), Ok(()));
        assert!(file.exists(), "its file is written");
        // A folder where its file was: no removal takes it.
        std::fs::remove_file(&file).unwrap();
        std::fs::create_dir(&file).unwrap();
        std::fs::write(file.join("kept"), b"").unwrap();

        assert_eq!(
            call(&mut runtime, json!({"delete": {"thread": 1}})),
            Err("desk_thread_unsaved".into())
        );
        assert!(rows(&runtime).is_empty(), "it left the room at once");
        std::fs::remove_dir_all(&file).unwrap();
        std::fs::write(&file, b"{}").unwrap();
        assert_eq!(
            call(&mut runtime, json!({"delete": {"thread": 1}})),
            Ok(json!({"thread": 1}))
        );
        assert!(!file.exists(), "the delete asked again removed it");
    }

    /// Review round 2, C1: a number no thread took, 0 or the next one, is
    /// refused and queues nothing, so the post that takes that number next
    /// keeps its file.
    #[test]
    fn a_delete_of_a_number_no_thread_took_is_refused_and_leaves_its_path_alone() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, _received) = started(root.path());
        call(&mut runtime, json!({"send": {"text": "첫 글"}})).unwrap();
        for number in [0, 2] {
            assert_eq!(
                call(&mut runtime, json!({"delete": {"thread": number}})),
                Err("thread_not_found".into()),
                "{number}"
            );
        }
        assert_eq!(
            call(&mut runtime, json!({"send": {"text": "둘째 글"}})),
            Ok(json!({"thread": 2}))
        );
        let index = runtime.desk.threads.changed_written(2).expect("a store");
        assert_eq!(index.wait(crate::latest_file::DISK_WAIT), Ok(()));
        let threads = layout::desk_threads_dir(&root.path().join("state"));
        assert!(
            layout::desk_thread_file(&threads, 2).exists(),
            "its file stays"
        );
    }

    /// Review round 3, C3: `gone` names which of the numbers asked have no
    /// thread now, each once, so a window checks chips its pages no longer
    /// reach; past a hundred numbers a call is refused.
    #[test]
    fn a_gone_call_names_the_threads_asked_that_are_gone_each_once() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, _received) = started(root.path());
        call(&mut runtime, json!({"send": {"text": "첫 글"}})).unwrap();
        call(&mut runtime, json!({"send": {"text": "둘째 글"}})).unwrap();
        call(&mut runtime, json!({"delete": {"thread": 1}})).unwrap();
        assert_eq!(
            call(&mut runtime, json!({"gone": {"threads": [2, 1, 9, 1]}})),
            Ok(json!({"gone": [1, 9]}))
        );
        let many: Vec<u64> = (1..=101).collect();
        assert_eq!(
            call(&mut runtime, json!({"gone": {"threads": many}})),
            Err("invalid_request".into())
        );
    }

    /// A thread deleted while its agent answers stops that turn before its
    /// seat closes, as a deleted bot's thread does.
    #[test]
    fn a_thread_deleted_while_it_answers_stops_its_turn() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = started(root.path());
        call(&mut runtime, json!({"send": {"text": "길게 봐 줘"}})).unwrap();
        sent(&received);
        opened(&mut runtime, AdapterId::CLAUDE);
        assert_eq!(rows(&runtime)[0]["state"], "thinking");
        while received.try_recv().is_ok() {}

        assert_eq!(
            call(&mut runtime, json!({"delete": {"thread": 1}})),
            Ok(json!({"thread": 1}))
        );
        assert!(
            received
                .try_iter()
                .any(|order| matches!(order, Order::Seat(0, SeatOrder::Cancel))),
            "its turn is stopped"
        );
        assert!(rows(&runtime).is_empty());
    }

    /// B3, B17, B21: a post is a thread of its own, its page reads its
    /// conversation, and its reply stays unread across a start until the
    /// operator reads it, which also holds across a start.
    #[test]
    fn a_post_makes_a_thread_whose_reply_stays_unread_across_a_start_until_read() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = started(root.path());
        assert_eq!(
            call(&mut runtime, json!({"send": {"text": "첫 글\n둘째 줄"}})),
            Ok(json!({"thread": 1}))
        );
        let send = sent(&received);
        assert_eq!((send.thread, send.text.as_str()), (1, "첫 글\n둘째 줄"));
        opened(&mut runtime, AdapterId::CLAUDE);
        runtime.test_seat_report(SeatReport::Text {
            tag: send.tag,
            text: "답이에요".into(),
        });
        runtime.test_seat_report(SeatReport::TurnEnded {
            tag: send.tag,
            outcome: TurnOutcome::Done,
        });

        let page = call(&mut runtime, json!({"read": {"thread": 1}})).unwrap();
        assert_eq!(page["head"]["text"], "첫 글\n둘째 줄");
        let head = page["head"]["item"].as_u64().expect("the head's item");
        assert!(
            page["items"]
                .as_array()
                .unwrap()
                .iter()
                .all(|item| item["id"] != head)
        );
        // The first post is the head, never one of the items.
        assert_eq!(page["items"].as_array().unwrap().len(), 1);
        assert_eq!(page["items"][0]["kind"], "reply");
        assert_eq!(page["more"], false);
        assert_eq!(page["row"]["title"], "첫 글");
        assert_eq!(page["row"]["state"], "done");
        assert_eq!(page["row"]["unread"], true);
        let through = page["items"][0]["id"].as_u64().unwrap();
        assert_eq!(
            call(&mut runtime, json!({"list": {"before": 2}})).unwrap()["rows"][0]["number"],
            1
        );
        drop((runtime, received));

        let (mut runtime, received) = started(root.path());
        let row = &rows(&runtime)[0];
        assert_eq!(
            (row["number"].clone(), row["unread"].clone()),
            (json!(1), json!(true))
        );
        assert!(event(
            &mut runtime,
            "desk_thread_seen",
            json!({"thread": 1, "through": (1_u64 << 53) - 3})
        ));
        assert_eq!(runtime.desk.threads.line(1).unwrap().seen, through);
        assert_eq!(rows(&runtime)[0]["unread"], false);
        drop((runtime, received));

        let (runtime, _received) = started(root.path());
        assert_eq!(rows(&runtime)[0]["unread"], false);
    }

    /// `인용해 말하기` (mission-135): a new post that quotes another thread's
    /// reply starts a thread whose agent reads the quoted line with the
    /// words, whose first post keeps the quote for the window to draw, and
    /// whose row is titled by the post's own words.
    #[test]
    fn a_post_quoting_a_thread_hands_its_agent_the_quote_and_is_titled_by_its_words() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = started(root.path());
        let text = "> [Hide · 20:41](#thread-3-item-7)\n> 둘 다 아직 열려 있어요.\n\n그럼 3580부터 고쳐 줘";
        assert_eq!(
            call(&mut runtime, json!({"send": {"text": text}})),
            Ok(json!({"thread": 1}))
        );
        assert_eq!(sent(&received).text, text);
        let page = call(&mut runtime, json!({"read": {"thread": 1}})).unwrap();
        assert_eq!(page["head"]["text"], text);
        assert_eq!(page["row"]["title"], "그럼 3580부터 고쳐 줘");
        assert_eq!(rows(&runtime)[0]["text"], text);
    }

    #[test]
    fn a_phone_room_refresh_lists_only_rows_changed_since_its_page() {
        let root = tempfile::tempdir().unwrap();
        let mut bot = super::super::parent::tests::Bot::new(root.path());
        let runtime = &mut bot.runtime;
        let rows = call(runtime, json!({"list": {"before": 2}})).unwrap();
        let rev = rows["rows"][0]["rev"].as_u64().unwrap();
        let list = json!({"list": {"before": 2, "since": rev}});
        assert_eq!(call(runtime, list.clone()).unwrap()["rows"], json!([]));
        runtime.desk.threads.moved(1);
        let changed = call(runtime, list).unwrap();
        assert_eq!(changed["rows"][0]["number"], 1);
        assert!(changed["rows"][0]["rev"].as_u64().unwrap() > rev);
        assert_eq!(changed["more"], false);
    }

    /// B34, B35, D-11: why a thread stopped is the thread's, on its line:
    /// another thread taking the seat, and a start, leave it stopped until
    /// it runs again.
    #[test]
    fn a_stopped_thread_stays_stopped_when_another_takes_its_seat_and_across_a_start() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = started(root.path());
        call(&mut runtime, json!({"send": {"text": "먼저"}})).unwrap();
        let send = sent(&received);
        opened(&mut runtime, AdapterId::CLAUDE);
        runtime.test_seat_report(SeatReport::TurnEnded {
            tag: send.tag,
            outcome: TurnOutcome::Failed(Some("quota".into())),
        });
        assert_eq!(rows(&runtime)[0]["state"], "stopped");

        call(&mut runtime, json!({"send": {"text": "다음"}})).unwrap();
        assert_eq!(sent(&received).thread, 2, "the second post took the seat");
        let states: Vec<Value> = rows(&runtime)
            .iter()
            .map(|row| row["state"].clone())
            .collect();
        // The seat opens the second thread's session before its agent takes
        // the post, so it waits (final.html 9, row 1).
        assert_eq!(states, [json!("stopped"), json!("waiting")]);
        drop((runtime, received));

        let (runtime, _received) = started(root.path());
        assert_eq!(rows(&runtime)[0]["state"], "stopped");
    }

    /// B24: a post that waits for the one seat is taken back whole, its
    /// files held for the box's next message once and no more; a post that
    /// runs is not.
    #[test]
    fn a_waiting_post_is_taken_back_with_its_files_held_for_one_next_message() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = started(root.path());
        call(&mut runtime, json!({"send": {"text": "먼저"}})).unwrap();
        sent(&received);
        let file = json!({"name": "a.png", "bytes": 1, "path": "/desk/a.png"});
        assert_eq!(
            call(
                &mut runtime,
                json!({"send": {"text": "다음", "files": [file]}})
            ),
            Ok(json!({"thread": 2}))
        );
        let waiting = &rows(&runtime)[1];
        assert_eq!(
            (waiting["state"].clone(), waiting["wait"].clone()),
            (json!("waiting"), json!(1))
        );

        assert_eq!(
            call(&mut runtime, json!({"cancel": {"thread": 2}})),
            Ok(json!({"text": "다음", "mentions": [], "kept": [file]}))
        );
        assert_eq!(rows(&runtime).len(), 1);
        assert!(
            runtime
                .desk_files_in_use()
                .contains(&"/desk/a.png".to_owned())
        );
        assert_eq!(
            call(&mut runtime, json!({"cancel": {"thread": 1}})),
            Err("desk_thread_taken".into())
        );

        let kept = json!({"send": {"text": "다시", "kept": ["/desk/a.png"]}});
        assert_eq!(call(&mut runtime, kept.clone()), Ok(json!({"thread": 3})));
        let page = call(&mut runtime, json!({"read": {"thread": 3}})).unwrap();
        assert_eq!(page["head"]["attachments"], json!([file]));
        assert_eq!(call(&mut runtime, kept), Err("attachments".into()));
    }

    /// The operator's rule of 2026-12-22: ■ before the agent did anything
    /// but think gives the message back to the box, words, chips and files,
    /// the files held for the box's next message as a taken-back post's. It
    /// leaves the thread only once the box says it holds it and the turn
    /// ended with nothing done, in either order; a thread that held nothing
    /// else leaves with it, its copy in the bot's conversation too.
    #[test]
    fn a_lone_first_post_leaves_with_its_thread_once_the_box_holds_it_and_the_turn_ended() {
        for taken_first in [true, false] {
            let root = tempfile::tempdir().unwrap();
            let (mut runtime, received) = started(root.path());
            let file = json!({"name": "a.png", "bytes": 1, "path": "/desk/a.png"});
            let mention = json!({"kind": "thread", "id": "7", "name": "지난 일"});
            let post = json!({"send": {"text": "@thread(7 지난 일) 고쳐 줘", "mentions": [mention], "files": [file], "start": "new", "intent": "one"}});
            let thread = call(&mut runtime, post).unwrap()["thread"].clone();
            let first = sent(&received);
            opened(&mut runtime, AdapterId::CLAUDE);
            let origin = page(&mut runtime, 1)["row"]["origin"].clone();
            let room = origin["conversation"].as_u64().unwrap();
            let holds = |runtime: &mut Runtime| {
                let read = page(runtime, room);
                let items = read["items"].as_array().cloned().unwrap_or_default();
                items.iter().any(|item| item["id"] == origin["item"])
            };

            let stopped = call(&mut runtime, json!({"stop": {"thread": thread}})).unwrap();
            let back = json!({"text": "@thread(7 지난 일) 고쳐 줘", "mentions": [mention], "kept": [file]});
            assert_eq!(
                stopped,
                json!({"back": back, "item": stopped["item"], "thread_leaves": true})
            );
            if taken_first {
                taken(&mut runtime, 1, &stopped);
            } else {
                end(&mut runtime, first.tag, TurnOutcome::Cancelled);
            }
            assert_eq!(page(&mut runtime, 1)["head"]["text"], back["text"]);
            assert!(holds(&mut runtime), "one of the two alone removes nothing");
            if taken_first {
                end(&mut runtime, first.tag, TurnOutcome::Cancelled);
            } else {
                taken(&mut runtime, 1, &stopped);
            }
            assert!(!holds(&mut runtime), "its copy left the conversation");
            assert_eq!(
                call(&mut runtime, json!({"read": {"thread": thread}})),
                Err("thread_not_found".into())
            );
            taken(&mut runtime, 1, &stopped);

            let again = json!({"send": {"text": "다시", "kept": ["/desk/a.png"]}});
            call(&mut runtime, again.clone()).unwrap();
            assert_eq!(call(&mut runtime, again), Err("attachments".into()));
        }
    }

    /// A box that is sent no running turn draws ■ by the row alone: from the
    /// send, its seat still opening, to the turn's end. A guest's seat, which
    /// stands on no screen, is stopped by none.
    #[test]
    fn a_row_says_its_turn_runs_from_the_send_to_the_end_and_a_hidden_seat_takes_no_stop() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = started(root.path());
        call(&mut runtime, json!({"send": {"text": "먼저"}})).unwrap();
        let first = sent(&received);
        assert_eq!(page(&mut runtime, 1)["row"]["answering"], true);
        opened(&mut runtime, AdapterId::CLAUDE);
        assert_eq!(page(&mut runtime, 1)["row"]["answering"], true);
        let host = &mut runtime.desk.threads.line_mut(1).unwrap().host;
        *host = Some(2);
        assert_eq!(
            call(&mut runtime, json!({"stop": {"thread": 1}})),
            Err("thread_not_found".into())
        );
        runtime.desk.threads.line_mut(1).unwrap().host = None;
        end(&mut runtime, first.tag, TurnOutcome::Done);
        assert!(page(&mut runtime, 1)["row"].get("answering").is_none());
    }

    /// The answer to ■ can be lost on its way (the window reloaded, Hide
    /// restarted): with no word that a box holds them, the words stay in the
    /// conversation with `중단됨` under them, in a thread of their own too.
    #[test]
    fn a_message_no_box_said_it_holds_stays_with_its_end_line() {
        for lone in [false, true] {
            let root = tempfile::tempdir().unwrap();
            let (mut runtime, received) = started(root.path());
            let turn = if lone {
                call(&mut runtime, json!({"send": {"text": "보낸 말"}})).unwrap();
                let turn = sent(&received);
                opened(&mut runtime, AdapterId::CLAUDE);
                turn
            } else {
                answered_first(&mut runtime, &received);
                reply(&mut runtime, "보낸 말");
                sent(&received)
            };
            let stopped = call(&mut runtime, json!({"stop": {"thread": 1}})).unwrap();
            assert_eq!(stopped["back"]["text"], "보낸 말");
            end(&mut runtime, turn.tag, TurnOutcome::Cancelled);
            drop((runtime, received));

            let (mut runtime, _received) = started(root.path());
            let read = page(&mut runtime, 1);
            let last = read["items"].as_array().unwrap().last().unwrap().clone();
            assert_eq!(last["end"]["reason"], "interrupted", "{read}");
            let texts = said(&mut runtime);
            assert!(texts.contains(&"보낸 말".to_owned()) || read["head"]["text"] == "보낸 말");
            // Too late: nothing waits for that word any more.
            taken(&mut runtime, 1, &stopped);
            assert_eq!(page(&mut runtime, 1)["items"], read["items"]);
        }
    }

    /// A message in a thread that holds more leaves the thread alone, its
    /// end line with it when that came first, whether the agent did nothing
    /// or only thought; words that crossed the stop go with it. The agent is
    /// told once, since its session holds the message.
    #[test]
    fn a_message_the_box_holds_leaves_after_thoughts_alone_and_the_agent_is_told_once() {
        for taken_first in [true, false] {
            let root = tempfile::tempdir().unwrap();
            let (mut runtime, received) = started(root.path());
            answered_first(&mut runtime, &received);
            let before = said(&mut runtime);

            reply(&mut runtime, "잘못 보냄");
            let wrong = sent(&received);
            runtime.test_seat_report(SeatReport::Prompted { tag: wrong.tag });
            runtime.test_seat_report(SeatReport::Thought {
                tag: wrong.tag,
                text: "생각 중".into(),
            });
            let stopped = call(&mut runtime, json!({"stop": {"thread": 1}})).unwrap();
            assert_eq!(stopped["back"]["text"], "잘못 보냄");
            assert!(stopped.get("thread_leaves").is_none());
            assert_eq!(
                call(&mut runtime, json!({"stop": {"thread": 1}})),
                Ok(json!({"back": null})),
                "a second ■ gives nothing more"
            );
            if taken_first {
                taken(&mut runtime, 1, &stopped);
            }
            runtime.test_seat_report(SeatReport::Text {
                tag: wrong.tag,
                text: "늦은 답".into(),
            });
            end(&mut runtime, wrong.tag, TurnOutcome::Cancelled);
            if !taken_first {
                assert_eq!(said(&mut runtime).last().unwrap(), "늦은 답");
                taken(&mut runtime, 1, &stopped);
            }
            assert_eq!(said(&mut runtime), before);
            assert!(!runtime.test_thread_unread(1), "nothing is left to read");

            for (text, told) in [("고친 말", true), ("그다음 말", false)] {
                reply(&mut runtime, text);
                let next = sent(&received);
                assert_eq!(next.text != text, told, "{}", next.text);
                assert!(next.text.ends_with(text));
                end(&mut runtime, next.tag, TurnOutcome::Done);
            }
        }
    }

    /// Only the session that holds the message is told it was taken back:
    /// the same one loaded after a restart is, a new one is not, nor is one
    /// whose prompt never went out.
    #[test]
    fn only_the_session_that_holds_a_message_taken_back_is_told() {
        for (prompted, same_session, told) in [
            (true, true, true),
            (true, false, false),
            (false, true, false),
        ] {
            let root = tempfile::tempdir().unwrap();
            let (mut runtime, received) = started(root.path());
            answered_first(&mut runtime, &received);
            reply(&mut runtime, "잘못 보냄");
            let wrong = sent(&received);
            if prompted {
                runtime.test_seat_report(SeatReport::Prompted { tag: wrong.tag });
            }
            let stopped = call(&mut runtime, json!({"stop": {"thread": 1}})).unwrap();
            taken(&mut runtime, 1, &stopped);
            end(&mut runtime, wrong.tag, TurnOutcome::Cancelled);
            drop((runtime, received));

            let (mut runtime, received) = started(root.path());
            if !same_session {
                runtime.desk.threads.line_mut(1).unwrap().session = None;
            }
            reply(&mut runtime, "고친 말");
            // The room is told the thread's first answer in a turn of its own.
            let next = std::iter::repeat_with(|| sent(&received))
                .find(|send| send.thread == 1)
                .unwrap();
            assert_eq!(next.resume.is_some(), same_session);
            assert_eq!(next.text != "고친 말", told, "{}", next.text);
        }
    }

    /// A call that crossed the stop may have changed something: the message
    /// stays where it is with the call and `중단됨` under it, though a box
    /// holds its words, and so does the thread it is alone in.
    #[test]
    fn a_call_that_crossed_the_stop_keeps_the_message_and_its_thread() {
        for lone in [false, true] {
            let root = tempfile::tempdir().unwrap();
            let (mut runtime, received) = started(root.path());
            let turn = if lone {
                call(&mut runtime, json!({"send": {"text": "배포해 줘"}})).unwrap();
                let turn = sent(&received);
                opened(&mut runtime, AdapterId::CLAUDE);
                turn
            } else {
                answered_first(&mut runtime, &received);
                reply(&mut runtime, "배포해 줘");
                sent(&received)
            };
            let stopped = call(&mut runtime, json!({"stop": {"thread": 1}})).unwrap();
            taken(&mut runtime, 1, &stopped);
            let tool = crate::desk::kept_call(
                &json!({"toolCallId": "t1", "title": "deploy", "kind": "execute", "status": "in_progress"}),
                1,
            );
            assert!(runtime.test_seat_report(SeatReport::Call {
                tag: turn.tag,
                call: tool
            }));
            end(&mut runtime, turn.tag, TurnOutcome::Cancelled);
            taken(&mut runtime, 1, &stopped);
            let read = page(&mut runtime, 1);
            let ended = read["items"].as_array().unwrap().last().unwrap();
            assert_eq!(ended["end"]["reason"], "interrupted");
            assert_eq!(ended["lines"].as_array().unwrap().len(), 1);
            assert!(
                read["head"]["text"] == "배포해 줘"
                    || said(&mut runtime).contains(&"배포해 줘".to_owned())
            );
        }
    }

    /// The card of a question holds the answer given to it, so that message
    /// stays.
    #[test]
    fn a_stopped_message_that_answered_a_card_stays() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = started(root.path());
        answered_first(&mut runtime, &received);
        reply(&mut runtime, "답한 말");
        let turn = sent(&received);
        let body = runtime.desk.threads.body_mut(1).unwrap();
        let answered = body.conversation.items.last().unwrap().id();
        let id = body.conversation.next_id();
        body.conversation.push(crate::model::DeskItem::Ask {
            id,
            question: "할까요?".into(),
            choices: Vec::new(),
            session: None,
            at_ms: 1,
            answer: Some(crate::model::DeskAskAnswer {
                choice: None,
                text: "답한 말".into(),
                at_ms: 1,
                message: answered,
                author: Default::default(),
            }),
            replaced: false,
            screen: None,
            bot: None,
            lost: None,
            no_result: false,
        });
        assert_eq!(
            call(&mut runtime, json!({"stop": {"thread": 1}})),
            Ok(json!({"back": null}))
        );
        end(&mut runtime, turn.tag, TurnOutcome::Cancelled);
    }

    /// An agent can answer a stop with an error. Whichever comes first, that
    /// or the box's word, the message leaves and no failure stands where the
    /// person only stopped; a failure nobody stopped is said as ever.
    #[test]
    fn a_failure_after_a_stop_reads_as_the_stop_and_any_other_is_said() {
        let failed = || TurnOutcome::Failed(Some("aborted".into()));
        for taken_first in [true, false] {
            let root = tempfile::tempdir().unwrap();
            let (mut runtime, received) = started(root.path());
            answered_first(&mut runtime, &received);
            reply(&mut runtime, "다음");
            let next = sent(&received);
            end(&mut runtime, next.tag, TurnOutcome::Done);
            let before = page(&mut runtime, 1)["items"].clone();

            reply(&mut runtime, "잘못 보냄");
            let wrong = sent(&received);
            let stopped = call(&mut runtime, json!({"stop": {"thread": 1}})).unwrap();
            if taken_first {
                taken(&mut runtime, 1, &stopped);
                end(&mut runtime, wrong.tag, failed());
            } else {
                end(&mut runtime, wrong.tag, failed());
                taken(&mut runtime, 1, &stopped);
            }
            let read = page(&mut runtime, 1);
            assert_eq!(read["items"], before, "taken first: {taken_first}");
            assert_ne!(read["row"]["state"], "stopped");

            reply(&mut runtime, "진짜 실패");
            let real = sent(&received);
            end(&mut runtime, real.tag, failed());
            let read = page(&mut runtime, 1);
            let last = read["items"].as_array().unwrap().last().unwrap().clone();
            assert_eq!(last["notice"], "turn_failed", "{last}");
            assert_eq!(read["row"]["state"], "stopped");
        }
    }

    /// A first post with a message waiting behind it names the thread that
    /// message is in: it stays with `중단됨` under it and nothing goes back.
    #[test]
    fn a_stopped_first_post_with_messages_behind_it_stays_with_its_end_line() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = started(root.path());
        call(&mut runtime, json!({"send": {"text": "먼저"}})).unwrap();
        let first = sent(&received);
        opened(&mut runtime, AdapterId::CLAUDE);
        call(&mut runtime, json!({"send": {"thread": 1, "text": "둘째"}})).unwrap();
        assert_eq!(
            call(&mut runtime, json!({"stop": {"thread": 1}})),
            Ok(json!({"back": null}))
        );
        end(&mut runtime, first.tag, TurnOutcome::Cancelled);
        let read = page(&mut runtime, 1);
        assert_eq!(read["head"]["text"], "먼저");
        assert_eq!(read["queued"][0]["text"], "둘째");
        let last = read["items"].as_array().unwrap().last().unwrap().clone();
        assert_eq!(
            (&last["kind"], &last["text"], &last["end"]["reason"]),
            (&json!("reply"), &json!(""), &json!("interrupted"))
        );
        assert!(!runtime.test_thread_unread(1), "it is no reply to read");
    }

    /// An outside connection's words have no box here: the message stays as
    /// sent, with the end line under it (with-hide/hide#3820).
    #[test]
    fn a_stopped_message_that_is_not_the_operator_s_stays_with_its_end_line() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = started(root.path());
        answered_first(&mut runtime, &received);
        call(
            &mut runtime,
            json!({"send": {"thread": 1, "text": "밖에서"}}),
        )
        .unwrap();
        let turn = sent(&received);
        let body = runtime.desk.threads.body_mut(1).unwrap();
        for item in &mut body.conversation.items {
            if let crate::model::DeskItem::User { text, author, .. } = item
                && text == "밖에서"
            {
                *author = crate::model::DeskThreadOpener::Connection {
                    id: "c1".into(),
                    name: "메신저".into(),
                };
            }
        }
        assert_eq!(
            call(&mut runtime, json!({"stop": {"thread": 1}})),
            Ok(json!({"back": null}))
        );
        end(&mut runtime, turn.tag, TurnOutcome::Cancelled);
        let read = page(&mut runtime, 1);
        let items = read["items"].as_array().unwrap();
        let [.., message, reply] = items.as_slice() else {
            panic!("{items:?}");
        };
        assert_eq!(message["text"], "밖에서");
        assert_eq!(reply["end"]["reason"], "interrupted");
    }

    fn end(runtime: &mut Runtime, tag: u64, outcome: TurnOutcome) {
        runtime.test_seat_report(SeatReport::TurnEnded { tag, outcome });
    }

    /// The window's box holds what the answer `stopped` to ■ gave it.
    fn taken(runtime: &mut Runtime, thread: u64, stopped: &Value) {
        let call_ = json!({"stop_taken": {"thread": thread, "item": stopped["item"]}});
        assert_eq!(call(runtime, call_), Ok(json!({"thread": thread})));
    }

    fn reply(runtime: &mut Runtime, text: &str) {
        call(runtime, json!({"send": {"thread": 1, "text": text}})).unwrap();
    }

    /// The words thread 1's messages and replies hold.
    fn said(runtime: &mut Runtime) -> Vec<String> {
        let read = page(runtime, 1);
        let items = read["items"].as_array().unwrap().clone();
        let words = |item: &Value| item["kind"] == "user" || item["kind"] == "reply";
        let text = |item: Value| item["text"].as_str().unwrap_or_default().to_owned();
        items.into_iter().filter(words).map(text).collect()
    }

    /// Thread 1 with one post its agent answered.
    fn answered_first(runtime: &mut Runtime, received: &Receiver<Order>) {
        call(runtime, json!({"send": {"text": "먼저"}})).unwrap();
        let first = sent(received);
        opened(runtime, AdapterId::CLAUDE);
        runtime.test_seat_report(SeatReport::Text {
            tag: first.tag,
            text: "답".into(),
        });
        end(runtime, first.tag, TurnOutcome::Done);
    }

    /// Mission-135: ■ gives a message back, and
    /// gives nothing once the agent wrote a word or made a call, or when no
    /// turn runs.
    #[test]
    fn a_stop_gives_nothing_back_once_the_agent_wrote_or_called() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = started(root.path());
        call(&mut runtime, json!({"send": {"text": "먼저"}})).unwrap();
        let first = sent(&received);
        opened(&mut runtime, AdapterId::CLAUDE);
        runtime.test_seat_report(SeatReport::Text {
            tag: first.tag,
            text: "보는 중".into(),
        });
        assert_eq!(
            call(&mut runtime, json!({"stop": {"thread": 1}})),
            Ok(json!({"back": null}))
        );
        runtime.test_seat_report(SeatReport::TurnEnded {
            tag: first.tag,
            outcome: TurnOutcome::Cancelled,
        });
        assert_eq!(
            call(&mut runtime, json!({"stop": {"thread": 1}})),
            Ok(json!({"back": null}))
        );

        call(&mut runtime, json!({"send": {"thread": 1, "text": "다음"}})).unwrap();
        let reply = sent(&received);
        let stopped = call(&mut runtime, json!({"stop": {"thread": 1}})).unwrap();
        assert_eq!(
            stopped["back"],
            json!({"text": "다음", "mentions": [], "kept": []})
        );
        runtime.test_seat_report(SeatReport::TurnEnded {
            tag: reply.tag,
            outcome: TurnOutcome::Cancelled,
        });

        call(&mut runtime, json!({"send": {"thread": 1, "text": "셋째"}})).unwrap();
        let third = sent(&received);
        let tool = crate::desk::kept_call(
            &json!({"toolCallId": "t1", "title": "Read", "kind": "read", "status": "in_progress"}),
            1,
        );
        assert!(runtime.test_seat_report(SeatReport::Call {
            tag: third.tag,
            call: tool
        }));
        assert_eq!(
            call(&mut runtime, json!({"stop": {"thread": 1}})),
            Ok(json!({"back": null}))
        );
    }

    /// What of a thread leaves this Mac for an outside bot connection
    /// (mission-157): its page and its list, read from the core's own
    /// answers, name no folder of this Mac, neither a post's file nor a
    /// project a chip names nor a file the bot's tool read.
    #[test]
    fn a_page_and_a_list_sent_outside_name_no_folder_of_this_mac() {
        use crate::agent_state::phone::{PhoneThreadList, PhoneThreadPage};
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = started(root.path());
        call(
            &mut runtime,
            json!({"send": {
                "text": "check @project(/srv/owner/secret-app secret-app)",
                "mentions": [
                    {"kind": "project", "id": "/srv/owner/secret-app", "name": "secret-app"}
                ],
                "files": [
                    {"name": "notes.md", "bytes": 12, "path": "/srv/owner/.hide/desk/notes.md"}
                ],
            }}),
        )
        .unwrap();
        let turn = sent(&received);
        opened(&mut runtime, AdapterId::CLAUDE);
        let tool = crate::desk::kept_call(
            &json!({"toolCallId": "t1", "title": "Read /srv/owner/secret-app/a.md",
                "kind": "read", "status": "completed"}),
            1,
        );
        assert!(runtime.test_seat_report(SeatReport::Call {
            tag: turn.tag,
            call: tool
        }));
        runtime.test_seat_report(SeatReport::Text {
            tag: turn.tag,
            text: "@project(/srv/owner/secret-app secret-app) 모두 초록입니다".into(),
        });
        runtime.test_seat_report(SeatReport::TurnEnded {
            tag: turn.tag,
            outcome: TurnOutcome::Done,
        });

        // One posted on the command line, whose chip came with no list.
        call(
            &mut runtime,
            json!({"send": {"text": "and @project(/srv/owner/other other)"}}),
        )
        .unwrap();

        let read = |thread| DeskThreadCommand::Read {
            thread,
            before: None,
            device: None,
            after: None,
            wait: false,
        };
        let typed = runtime.desk_thread_command("", &read(2)).unwrap();
        let sent_typed = serde_json::to_string(&PhoneThreadPage::of_wire(typed).unwrap()).unwrap();
        assert!(
            sent_typed.contains("and @project(other other)"),
            "{sent_typed}"
        );
        assert!(!sent_typed.contains("/srv/owner"), "{sent_typed}");
        // Force the earlier thread out of memory, as can happen when
        // its save finishes before the seat moves to the second thread.
        runtime.desk.threads.test_saved();
        runtime.desk.threads.drop_body(1);
        assert!(runtime.desk.threads.body(1).is_none());
        let page = runtime.desk_thread_command("", &read(1)).unwrap();
        let row = page["row"].to_string();
        assert!(
            row.contains("/srv/owner"),
            "the core's row names them: {row}"
        );
        let sent_page = serde_json::to_string(&PhoneThreadPage::of_wire(page).unwrap()).unwrap();
        for kept in ["check @secret-app", "notes.md", "모두 초록입니다"] {
            assert!(sent_page.contains(kept), "{kept}: {sent_page}");
        }
        assert!(!sent_page.contains("/srv/owner"), "{sent_page}");

        let list = runtime
            .desk_thread_command(
                "",
                &DeskThreadCommand::List {
                    limit: None,
                    bot: None,
                },
            )
            .unwrap();
        assert!(list.to_string().contains("/srv/owner"));
        let sent_list = serde_json::to_string(&PhoneThreadList::of_wire(list).unwrap()).unwrap();
        assert!(sent_list.contains("secret-app"), "{sent_list}");
        assert!(!sent_list.contains("/srv/owner"), "{sent_list}");
    }

    /// D-05, B40: `hide thread list|read` refuses a limit past its range and
    /// thread 0 as `hide session` refuses its own, and never shortens one.
    #[test]
    fn a_thread_command_past_its_range_is_refused_not_shortened() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, _received) = started(root.path());
        call(&mut runtime, json!({"send": {"text": "하나"}})).unwrap();
        for wrong in [
            DeskThreadCommand::List {
                limit: Some(0),
                bot: None,
            },
            DeskThreadCommand::List {
                limit: Some(crate::model::DESK_THREAD_LIST_MAX + 1),
                bot: None,
            },
            DeskThreadCommand::Read {
                thread: 0,
                before: None,
                device: None,
                after: None,
                wait: false,
            },
        ] {
            assert_eq!(
                runtime.desk_thread_command("", &wrong),
                Err("invalid_request".into()),
                "{wrong:?}"
            );
        }
        let most = DeskThreadCommand::List {
            limit: Some(crate::model::DESK_THREAD_LIST_MAX),
            bot: None,
        };
        assert_eq!(
            runtime.desk_thread_command("", &most).unwrap()["threads"][1]["number"],
            1
        );
    }

    /// Mission-132 heads, review: a thread's copied reference names the machine whose core keeps it. Read on another
    /// machine, which may keep a thread of the same number, it is refused, never answered with that other thread.
    #[test]
    fn a_read_naming_another_machine_is_refused_and_one_naming_this_machine_reads() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, _received) = started(root.path());
        call(&mut runtime, json!({"send": {"text": "하나"}})).unwrap();
        let read = |device: Option<&str>| DeskThreadCommand::Read {
            thread: 1,
            before: None,
            device: device.map(str::to_owned),
            after: None,
            wait: false,
        };
        assert_eq!(
            runtime.desk_thread_command("", &read(Some("another-machine"))),
            Err("thread_on_another_device".into())
        );
        let own = runtime.node.as_str().to_owned();
        for named in [Some(own.as_str()), None] {
            let page = runtime.desk_thread_command("", &read(named)).unwrap();
            assert_eq!(page["head"]["text"], "하나", "{named:?}");
        }
    }

    fn no_send(received: &Receiver<Order>) {
        assert!(
            !received
                .try_iter()
                .any(|order| matches!(order, Order::Seat(_, SeatOrder::Send(_)))),
            "a message went"
        );
    }

    fn page(runtime: &mut Runtime, thread: u64) -> Value {
        call(runtime, json!({"read": {"thread": thread}})).unwrap()
    }

    /// Review S1, PRD desk-queue B16: while another thread holds the one
    /// seat, a reply in a stopped thread, or `보내기` on one of its stopped
    /// messages, goes ahead of its line alone once the seat is free; a full
    /// stopped line refuses neither, the check admits what the send does,
    /// and the rest stay stopped.
    #[test]
    fn a_stopped_thread_without_the_seat_sends_one_message_ahead_of_its_line() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = started(root.path());
        call(&mut runtime, json!({"send": {"text": "A"}})).unwrap();
        let a = sent(&received);
        opened(&mut runtime, AdapterId::CLAUDE);
        for at in 0..DESK_QUEUED_MAX {
            let reply = json!({"send": {"thread": 1, "text": format!("a{at}")}});
            call(&mut runtime, reply).unwrap();
        }
        assert_eq!(
            call(&mut runtime, json!({"send": {"thread": 1, "text": "more"}})),
            Err("desk_queued_full".into())
        );
        stop(&mut runtime, Some(1));
        runtime.test_seat_report(SeatReport::TurnEnded {
            tag: a.tag,
            outcome: TurnOutcome::Cancelled,
        });
        no_send(&received);

        call(&mut runtime, json!({"send": {"text": "B"}})).unwrap();
        let b = sent(&received);
        assert_eq!(b.thread, 2, "the second post took the seat");
        opened(&mut runtime, AdapterId::CLAUDE);

        // a) A reply in A waits for the seat, ahead of A's stopped line.
        let check = json!({"send": {"thread": 1, "text": "now", "check": true}});
        assert_eq!(call(&mut runtime, check), Ok(json!({"thread": 1})));
        let reply = json!({"send": {"thread": 1, "text": "now"}});
        assert_eq!(call(&mut runtime, reply), Ok(json!({"thread": 1})));
        no_send(&received);
        assert_eq!(page(&mut runtime, 1)["row"]["state"], "waiting");
        runtime.test_seat_report(SeatReport::TurnEnded {
            tag: b.tag,
            outcome: TurnOutcome::Done,
        });
        let now = sent(&received);
        assert_eq!((now.thread, now.text.as_str()), (1, "now"));
        opened(&mut runtime, AdapterId::CLAUDE);
        runtime.test_seat_report(SeatReport::TurnEnded {
            tag: now.tag,
            outcome: TurnOutcome::Done,
        });
        no_send(&received);
        let stopped = page(&mut runtime, 1);
        assert_eq!(stopped["queued"].as_array().unwrap().len(), DESK_QUEUED_MAX);
        assert_eq!(stopped["queued_paused"], true);
        assert_eq!(stopped["row"]["state"], "stopped");

        // b) `보내기` on one stopped message while B holds the seat again.
        call(
            &mut runtime,
            json!({"send": {"thread": 2, "text": "B again"}}),
        )
        .unwrap();
        let again = sent(&received);
        assert_eq!(again.thread, 2);
        opened(&mut runtime, AdapterId::CLAUDE);
        let second = stopped["queued"][1]["id"].as_u64().unwrap();
        assert!(event(
            &mut runtime,
            "desk_queued_send",
            json!({"thread": 1, "id": second})
        ));
        no_send(&received);
        runtime.test_seat_report(SeatReport::TurnEnded {
            tag: again.tag,
            outcome: TurnOutcome::Done,
        });
        let one = sent(&received);
        assert_eq!((one.thread, one.text.as_str()), (1, "a1"));
        opened(&mut runtime, AdapterId::CLAUDE);
        runtime.test_seat_report(SeatReport::TurnEnded {
            tag: one.tag,
            outcome: TurnOutcome::Done,
        });
        no_send(&received);
        let left = page(&mut runtime, 1);
        assert_eq!(
            left["queued"].as_array().unwrap().len(),
            DESK_QUEUED_MAX - 1
        );
        assert_eq!(left["row"]["state"], "stopped");
    }

    /// Mission-156 round 2, A2 and review N1: a hotkey message's window
    /// becomes its conversation's when that message's turn starts: one that
    /// waits behind a turn under way changes nothing for that turn, an
    /// ordinary reply never names one, and a field past its cap is refused.
    #[test]
    fn a_hotkey_message_s_window_is_its_conversation_s_from_its_own_turn() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = started(root.path());
        let picked =
            |window: &str| json!({"app": "Slack", "pid": 42, "window_id": window, "title": "DM"});
        let ask = |text: &str, window: &str| json!({"send": {"text": text, "source": "hotkey", "picked": picked(window)}});
        let kept = |runtime: &Runtime, thread: u64| {
            runtime
                .desk
                .picked
                .iter()
                .find(|(kept, _)| *kept == thread)
                .map(|(_, picked)| picked.window_id.clone())
        };
        assert_eq!(call(&mut runtime, ask("써줘", "w-1")).unwrap()["thread"], 1);
        let first = sent(&received);
        assert_eq!(kept(&runtime, 1).as_deref(), Some("w-1"));
        // Asked over another window while the first turn runs: it waits, and the turn under way keeps acting on w-1.
        call(&mut runtime, ask("이것도 봐줘", "w-2")).unwrap();
        assert_eq!(
            kept(&runtime, 1).as_deref(),
            Some("w-1"),
            "a waiting message moves no turn's window"
        );
        call(
            &mut runtime,
            json!({"send": {"thread": 1, "text": "그리고", "picked": picked("w-9")}}),
        )
        .unwrap();
        opened(&mut runtime, AdapterId::CLAUDE);
        runtime.test_seat_report(SeatReport::TurnEnded {
            tag: first.tag,
            outcome: TurnOutcome::Done,
        });
        // The waiting hotkey message's turn starts: its window is the conversation's now.
        let second = sent(&received);
        assert_eq!(kept(&runtime, 1).as_deref(), Some("w-2"));
        runtime.test_seat_report(SeatReport::TurnEnded {
            tag: second.tag,
            outcome: TurnOutcome::Done,
        });
        assert_eq!(
            kept(&runtime, 1).as_deref(),
            Some("w-2"),
            "only a hotkey message names the window"
        );
        let long = "x".repeat(crate::model::DESK_PICKED_BYTES + 1);
        assert_eq!(
            call(&mut runtime, ask("길어", &long)).unwrap_err(),
            "message_size"
        );
        assert_eq!(kept(&runtime, 1).as_deref(), Some("w-2"));
        // A hotkey message sent without a window: from its turn on, the
        // conversation has none, never an earlier message's (review N3).
        call(
            &mut runtime,
            json!({"send": {"text": "칩 없이", "source": "hotkey"}}),
        )
        .unwrap();
        // It waits behind the plain reply's turn, which keeps w-2.
        let reply = sent(&received);
        assert_eq!(kept(&runtime, 1).as_deref(), Some("w-2"));
        runtime.test_seat_report(SeatReport::TurnEnded {
            tag: reply.tag,
            outcome: TurnOutcome::Done,
        });
        let third = sent(&received);
        assert!(third.text.contains("칩 없이"), "{}", third.text);
        assert_eq!(kept(&runtime, 1), None);
    }

    /// Review N3: a hotkey message its agent never took (a refused sign-in)
    /// goes back in line with its window, so its next start acts on the
    /// window it was asked over, never an earlier one.
    #[test]
    fn a_hotkey_message_put_back_in_line_keeps_its_window() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = started(root.path());
        let picked = json!({"app": "Slack", "pid": 42, "window_id": "w-1", "title": "DM"});
        call(
            &mut runtime,
            json!({"send": {"text": "써줘", "source": "hotkey", "picked": picked}}),
        )
        .unwrap();
        let send = sent(&received);
        opened(&mut runtime, AdapterId::CLAUDE);
        runtime.test_seat_report(SeatReport::OpenFailed {
            adapter: AdapterId::CLAUDE,
            error: hide_desk::session::OpenError::Login,
            turn: send.tag,
        });
        let queued = &runtime.desk.threads.body(1).expect("the thread").queued;
        assert_eq!(queued.len(), 1, "the message went back in line");
        assert_eq!(
            queued[0]
                .hotkey
                .as_ref()
                .and_then(|ask| ask.picked.as_ref())
                .map(|picked| picked.window_id.as_str()),
            Some("w-1")
        );
    }

    /// Mission-156 round 2: `hide app` binds its reads and its write lock
    /// to the turn its caller's seat runs, by the order turns started: a
    /// message that waits starts none, and one picked from a stopped line
    /// ahead of an earlier one starts before it, so the earlier message's
    /// turn, when it goes, is the later turn.
    #[test]
    fn a_seat_caller_s_turn_counts_turns_in_the_order_they_started() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = started(root.path());
        call(
            &mut runtime,
            json!({"send": {"text": "써줘", "source": "hotkey"}}),
        )
        .unwrap();
        let first = sent(&received);
        let grant = opened(&mut runtime, AdapterId::CLAUDE);
        let caller = crate::workspace_control::desk_caller_id(grant);
        let one = runtime.desk_caller_turn(&caller).expect("the first turn");
        assert_eq!(
            runtime.desk_caller_turn("h1:p1"),
            None,
            "a pane has no turn"
        );
        for text in ["다음", "그다음"] {
            call(&mut runtime, json!({"send": {"thread": 1, "text": text}})).unwrap();
        }
        assert_eq!(
            runtime.desk_caller_turn(&caller),
            Some(one),
            "a waiting message starts no turn"
        );
        let waiting: Vec<u64> = runtime
            .desk
            .threads
            .body(1)
            .expect("the thread")
            .queued
            .iter()
            .map(|message| message.id)
            .collect();
        stop(&mut runtime, Some(1));
        runtime.test_seat_report(SeatReport::TurnEnded {
            tag: first.tag,
            outcome: TurnOutcome::Cancelled,
        });
        // The later message first, then the earlier one.
        let mut turns = vec![one];
        for id in [waiting[1], waiting[0]] {
            assert!(event(
                &mut runtime,
                "desk_queued_send",
                json!({"thread": 1, "id": id})
            ));
            let turn = sent(&received);
            turns.push(runtime.desk_caller_turn(&caller).expect("its turn"));
            runtime.test_seat_report(SeatReport::TurnEnded {
                tag: turn.tag,
                outcome: TurnOutcome::Done,
            });
        }
        assert!(turns.is_sorted_by(|a, b| a < b), "{turns:?}");
    }

    /// A message its agent never took (a refused sign-in) goes back in line
    /// with its turn, so its next start is the same turn and the lock and
    /// reads bound to it stand.
    #[test]
    fn a_message_put_back_in_line_starts_the_same_turn_again() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = started(root.path());
        call(
            &mut runtime,
            json!({"send": {"text": "써줘", "source": "hotkey"}}),
        )
        .unwrap();
        let send = sent(&received);
        let grant = opened(&mut runtime, AdapterId::CLAUDE);
        let turn = runtime
            .desk_caller_turn(&crate::workspace_control::desk_caller_id(grant))
            .expect("its turn");
        runtime.test_seat_report(SeatReport::OpenFailed {
            adapter: AdapterId::CLAUDE,
            error: hide_desk::session::OpenError::Login,
            turn: send.tag,
        });
        // The next message waits behind the refused turn until restart.
        call(&mut runtime, json!({"send": {"thread": 1, "text": "다시"}})).unwrap();
        assert!(
            received
                .try_iter()
                .all(|order| !matches!(order, Order::Seat(_, SeatOrder::Send(_))))
        );
        assert!(event(&mut runtime, "desk_restart", json!({"thread": 1})));
        assert!(sent(&received).text.contains("써줘"));
        let grant = opened(&mut runtime, AdapterId::CLAUDE);
        assert_eq!(
            runtime.desk_caller_turn(&crate::workspace_control::desk_caller_id(grant)),
            Some(turn),
            "its next start is the same turn"
        );
    }

    #[test]
    fn a_blocked_thread_hands_over_to_a_ready_agent_once_without_changing_its_room() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = started(root.path());
        call(&mut runtime, json!({"send":{"text":"initial"}})).unwrap();
        let first = sent(&received);
        opened(&mut runtime, AdapterId::CLAUDE);
        runtime.test_seat_report(SeatReport::TurnEnded {
            tag: first.tag,
            outcome: TurnOutcome::Done,
        });
        let choose = json!({"send":{"thread":1,"continue_with":"pi","intent":"choice","text":""}});
        // Nothing waits to go on with yet (mission-163: a choice is taken
        // blocked or not).
        assert_eq!(
            call(&mut runtime, choose.clone()),
            Err("message_size".into())
        );
        let room = layout::DESK_CONVERSATION_BASE;
        let reply = json!({"send":{"thread":1,"text":"waiting","intent":"held"}});
        call(&mut runtime, reply).unwrap();
        let sent_before = sent(&received);
        runtime.test_seat_report(SeatReport::OpenFailed {
            adapter: AdapterId::CLAUDE,
            error: hide_desk::session::OpenError::Login,
            turn: sent_before.tag,
        });
        let blocked = runtime.snapshot.desk_threads.as_ref().unwrap().asks.clone();
        assert_eq!(blocked.len(), 1);
        assert_eq!(blocked[0].thread, 1);
        let after = json!({"send":{"thread":1,"text":"after","intent":"after"}});
        let mut check = after.clone();
        check["send"]["check"] = json!(true);
        assert!(call(&mut runtime, check).is_ok());
        call(&mut runtime, after.clone()).unwrap();
        call(&mut runtime, after).unwrap();
        assert_eq!(
            runtime.snapshot.desk_threads.as_ref().unwrap().asks[0].id,
            blocked[0].id
        );
        assert!(
            received
                .try_iter()
                .all(|order| !matches!(order, Order::Seat(_, SeatOrder::Send(_))))
        );
        assert_eq!(call(&mut runtime, choose.clone()), Ok(json!({"thread":1})));
        let resumed = sent(&received);
        assert!(
            runtime
                .snapshot
                .desk_threads
                .as_ref()
                .unwrap()
                .asks
                .is_empty()
        );
        assert_eq!(
            (resumed.adapter, resumed.text.as_str()),
            (AdapterId::PI, "waiting")
        );
        assert!(resumed.fresh_words(&runtime).unwrap().contains("initial"));
        assert_eq!(call(&mut runtime, choose), Ok(json!({"thread":1})));
        opened(&mut runtime, AdapterId::PI);
        runtime.test_seat_report(SeatReport::TurnEnded {
            tag: resumed.tag,
            outcome: TurnOutcome::Done,
        });
        let next = sent(&received);
        assert_eq!((next.adapter, next.text.as_str()), (AdapterId::PI, "after"));
        let page = call(&mut runtime, json!({"read":{"thread":1}})).unwrap();
        assert_eq!(
            page["items"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|item| item["agent"] == "pi" && item["kind"] == "profile")
                .count(),
            1
        );
        assert_eq!(
            runtime.desk.threads.line(room).unwrap().agent,
            Some(AdapterId::CLAUDE)
        );
        assert_eq!(runtime.desk.stored.selection.agent, Some(AdapterId::CLAUDE));
        assert!(page["queued"].as_array().unwrap().is_empty());
    }

    /// Talk mode's 🎤 (docs/ui-behavior/voice-input.md, Talk mode) is the
    /// post's: a spoken message keeps it while it waits in the line and on
    /// its post once its turn starts, and a typed one, as a post an older
    /// Hide wrote, has none.
    #[test]
    fn a_spoken_message_keeps_its_mark_from_the_line_to_its_post_and_a_typed_one_has_none() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = started(root.path());
        let first = json!({"send":{"text":"오늘 미션 어디까지 왔어","source":"conversation","intent":"a","spoken":true}});
        let room = call(&mut runtime, first).unwrap()["thread"]
            .as_u64()
            .unwrap();
        let taken = sent(&received);
        opened(&mut runtime, AdapterId::CLAUDE);
        call(
            &mut runtime,
            json!({"send":{"thread":room,"text":"PR은?","intent":"b","spoken":true}}),
        )
        .unwrap();
        call(
            &mut runtime,
            json!({"send":{"thread":room,"text":"typed","intent":"c"}}),
        )
        .unwrap();
        let page = call(&mut runtime, json!({"read":{"thread":room}})).unwrap();
        assert_eq!(page["items"][0]["spoken"], true, "{page}");
        assert_eq!(page["queued"][0]["spoken"], true, "{page}");
        assert!(page["queued"][1].get("spoken").is_none(), "{page}");
        runtime.test_seat_report(SeatReport::TurnEnded {
            tag: taken.tag,
            outcome: TurnOutcome::Done,
        });
        assert_eq!(sent(&received).text, "PR은?");
        let page = call(&mut runtime, json!({"read":{"thread":room}})).unwrap();
        let posts: Vec<_> = page["items"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|item| item["kind"] == "user")
            .map(|item| (item["text"].clone(), item.get("spoken").cloned()))
            .collect();
        assert_eq!(
            posts,
            [
                (json!("오늘 미션 어디까지 왔어"), Some(json!(true))),
                (json!("PR은?"), Some(json!(true)))
            ]
        );
        // A post kept before the field, or by an older Hide, reads as typed.
        let older: crate::model::DeskItem = serde_json::from_value(
            json!({"kind":"user","id":1,"text":"x","at_ms":0,"mentions":[]}),
        )
        .unwrap();
        assert!(matches!(
            older,
            crate::model::DeskItem::User { spoken: false, .. }
        ));
        assert!(
            runtime
                .snapshot
                .desk
                .as_ref()
                .is_some_and(|desk| desk.spoken_posts)
        );
    }

    /// A message spoken in talk mode counts `voice` once a UTC day, with
    /// nothing of its words; a typed one counts nothing.
    #[test]
    fn a_spoken_message_counts_voice_once_a_day_and_a_typed_one_does_not() {
        use crate::product_analytics::{Event, Feature};
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, _received) = started(root.path());
        let statistics = std::sync::Arc::new(crate::runtime::tests::RecordedStatistics::default());
        runtime.install_product_analytics(statistics.clone());
        let counted = || -> Vec<Event> {
            statistics
                .take()
                .into_iter()
                .filter(|event| matches!(event, Event::FeatureUsed { .. }))
                .collect()
        };
        counted();
        let room = call(
            &mut runtime,
            json!({"send":{"text":"typed","source":"conversation","intent":"a"}}),
        )
        .unwrap()["thread"]
            .as_u64()
            .unwrap();
        assert!(counted().is_empty(), "a typed message is no voice");
        call(
            &mut runtime,
            json!({"send":{"thread":room,"text":"PR은?","intent":"b","spoken":true}}),
        )
        .unwrap();
        assert_eq!(
            counted(),
            [Event::FeatureUsed {
                feature: Feature::Voice
            }]
        );
        call(
            &mut runtime,
            json!({"send":{"thread":room,"text":"그리고?","intent":"c","spoken":true}}),
        )
        .unwrap();
        assert!(counted().is_empty(), "once a day");
    }

    #[test]
    fn only_an_explicit_choice_after_a_login_failure_requeues_the_waiting_room_message_once() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = started(root.path());
        let send = call(
            &mut runtime,
            json!({"send":{"text":"waiting","source":"conversation","intent":"first"}}),
        )
        .unwrap();
        let first = sent(&received);
        opened(&mut runtime, AdapterId::CLAUDE);
        runtime.test_seat_report(SeatReport::OpenFailed {
            adapter: AdapterId::CLAUDE,
            error: hide_desk::session::OpenError::Login,
            turn: first.tag,
        });
        let choose = json!({"send":{"source":"conversation","continue_with":"pi","intent":"choice","text":""}});
        let mut check = choose.clone();
        check["send"]["check"] = json!(true);
        assert_eq!(call(&mut runtime, check).unwrap()["thread"], 0);
        assert_eq!(
            runtime.desk.threads.line(first.thread).unwrap().agent,
            Some(AdapterId::CLAUDE)
        );
        assert_eq!(call(&mut runtime, choose.clone()).unwrap(), send);
        let retry = sent(&received);
        assert_eq!(retry.adapter, AdapterId::PI);
        assert_eq!(retry.text, "waiting");
        assert_eq!(call(&mut runtime, choose).unwrap(), send);
        opened(&mut runtime, AdapterId::PI);
        let page = call(&mut runtime, json!({"read":{"thread":first.thread}})).unwrap();
        let items = page["items"].as_array().unwrap();
        assert_eq!(
            items
                .iter()
                .filter(|item| item["text"] == "waiting")
                .count(),
            1
        );
        assert!(
            items
                .iter()
                .any(|item| item["kind"] == "profile" && item["agent"] == "pi")
        );
        assert!(page["queued"].as_array().unwrap().is_empty());
    }

    /// Mission-186: a phone that lost an answer asks whether its message was
    /// taken (`DeskThreadSend::known`), to a bot's conversation, a new thread
    /// or a reply. One that was answers its thread, a restart later too; one
    /// that was not is `not_known`, and the question posts nothing, though
    /// it carries words that a send would post.
    #[test]
    fn a_question_about_a_message_answers_by_its_key_and_never_posts() {
        fn ask(runtime: &mut Runtime, mut send: Value, text: &str) -> Result<Value, String> {
            send["text"] = json!(text);
            let mut send: crate::model::DeskThreadSend =
                serde_json::from_value(send).expect("a send");
            send.known = true;
            let known = crate::model::DeskThreadCall::Send(send);
            let loaded = runtime.load_for_call(runtime.desk_thread_call_target(&known));
            let answer =
                runtime.desk_thread_call(known, crate::product_analytics::ActiveSurface::Phone);
            runtime.desk_thread_end_call(loaded);
            answer.map(|(value, ..)| value["thread"].clone())
        }
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, _received) = started(root.path());
        let talk = json!({"source": "conversation", "intent": "talk"});
        let post = json!({"bot": "hide", "start": "new", "intent": "post"});
        let reply = json!({"thread": 1, "intent": "reply"});
        for text in ["", "네"] {
            for send in [&talk, &post, &reply] {
                let answer = ask(&mut runtime, send.clone(), text);
                assert!(answer.is_err(), "{send}: {answer:?}");
            }
            assert!(rows(&runtime).is_empty(), "a question makes no thread");
        }
        assert_eq!(
            ask(&mut runtime, talk.clone(), "네"),
            Err("not_known".into())
        );
        let sends = [(&talk, "첫 말"), (&post, "새 글"), (&reply, "답글")];
        let threads = sends.map(|(send, text)| {
            let mut sent = send.clone();
            sent["text"] = json!(text);
            call(&mut runtime, json!({ "send": sent })).unwrap()["thread"].clone()
        });
        let held = |runtime: &mut Runtime| {
            threads
                .each_ref()
                .map(|thread| call(runtime, json!({"read": {"thread": thread}})).unwrap())
        };
        let before = held(&mut runtime);
        for ((send, _), thread) in sends.iter().zip(&threads) {
            assert_eq!(ask(&mut runtime, (*send).clone(), "네"), Ok(thread.clone()));
        }
        let other = json!({"thread": 1, "intent": "other"});
        assert_eq!(ask(&mut runtime, other, "네"), Err("not_known".into()));
        assert_eq!(held(&mut runtime), before, "nothing was posted");
    }

    /// Mission-163, W11, W6, W12, G4: another agent picked while a turn
    /// runs moves nothing until that turn ended and the new agent's session
    /// opened; the message that waited goes once, to the new agent, with
    /// the conversation handed over, and the room keeps its own agent.
    #[test]
    fn another_agent_picked_while_a_turn_runs_opens_after_it_with_the_waiting_message_once() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = started(root.path());
        call(
            &mut runtime,
            json!({"send":{"text":"draft only, never send it"}}),
        )
        .unwrap();
        let first = sent(&received);
        opened(&mut runtime, AdapterId::CLAUDE);
        assert!(event(
            &mut runtime,
            "desk_select",
            json!({"thread": 1, "agent": "pi"})
        ));
        let next = json!({"send":{"thread":1,"text":"next","intent":"next"}});
        let answer = call(&mut runtime, next.clone()).unwrap();
        assert_eq!(
            call(&mut runtime, next).unwrap(),
            answer,
            "one message by its intent"
        );
        assert!(
            received
                .try_iter()
                .all(|order| !matches!(order, Order::Seat(_, SeatOrder::Send(_)))),
            "the answer under way goes on"
        );
        let line = runtime.desk.threads.line(1).unwrap();
        assert_eq!(
            (line.agent, line.session.as_deref()),
            (Some(AdapterId::CLAUDE), Some("claude-session"))
        );
        runtime.test_seat_report(SeatReport::TurnEnded {
            tag: first.tag,
            outcome: TurnOutcome::Done,
        });
        let second = sent(&received);
        assert_eq!(
            (second.adapter, second.text.as_str()),
            (AdapterId::PI, "next")
        );
        assert!(second.resume.is_none());
        assert!(
            second
                .fresh_words(&runtime)
                .unwrap()
                .contains("draft only, never send it")
        );
        assert_eq!(
            runtime.desk.threads.line(1).unwrap().agent,
            Some(AdapterId::CLAUDE),
            "nothing moves before the new session opened"
        );
        opened(&mut runtime, AdapterId::PI);
        let line = runtime.desk.threads.line(1).unwrap();
        assert_eq!(
            (line.agent, line.session.as_deref(), line.switch.is_none()),
            (Some(AdapterId::PI), Some("pi-session"), true)
        );
        let page = page(&mut runtime, 1);
        let items = page["items"].as_array().unwrap();
        assert_eq!(
            items
                .iter()
                .filter(|item| item["kind"] == "profile" && item["agent"] == "pi")
                .count(),
            1
        );
        assert_eq!(
            items.iter().filter(|item| item["text"] == "next").count(),
            1
        );
        assert!(page["queued"].as_array().unwrap().is_empty());
        assert_eq!(runtime.desk.stored.selection.agent, Some(AdapterId::CLAUDE));
    }

    /// Mission-163, review S3: a sign-in refusal of the agent chosen for the
    /// next turn holds the message for that agent, never the line's own:
    /// the line's agent stays signed in, the box reads the chosen agent's
    /// hold, and going on with the line's own agent sends it once.
    #[test]
    fn a_waiting_choice_s_sign_in_hold_is_not_the_line_s() {
        use crate::model::DeskThreadBlocked;
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = started(root.path());
        call(&mut runtime, json!({"send":{"text":"first"}})).unwrap();
        let first = sent(&received);
        opened(&mut runtime, AdapterId::CLAUDE);
        runtime.test_seat_report(SeatReport::TurnEnded {
            tag: first.tag,
            outcome: TurnOutcome::Done,
        });
        assert!(event(
            &mut runtime,
            "desk_select",
            json!({"thread": 1, "agent": "pi"})
        ));
        // Pi's account refused a sign-in elsewhere after it was chosen.
        runtime.desk.sign_in.insert((AdapterId::PI, None), false);
        let next = json!({"send":{"thread":1,"text":"next","intent":"next"}});
        call(&mut runtime, next).unwrap();
        assert!(
            received
                .try_iter()
                .all(|order| !matches!(order, Order::Seat(_, SeatOrder::Send(_)))),
            "held for Pi's sign-in"
        );
        let line = runtime.desk.threads.line(1).unwrap();
        assert_eq!(line.stopped, None, "Claude's line is not stopped");
        assert_eq!(
            runtime.desk_thread_blocked(line),
            Some(DeskThreadBlocked::SignedOut)
        );
        // Back to Claude: the waiting message goes once, on its session.
        let back = json!({"send":{"thread":1,"continue_with":"claude","intent":"back","text":""}});
        let answer = call(&mut runtime, back.clone()).unwrap();
        assert_eq!(answer["thread"], 1);
        let went = sent(&received);
        assert_eq!(
            (went.adapter, went.resume.as_deref(), went.text.as_str()),
            (AdapterId::CLAUDE, Some("claude-session"), "next")
        );
        assert_eq!(
            call(&mut runtime, back).unwrap(),
            answer,
            "once by its intent"
        );
        let line = runtime.desk.threads.line(1).unwrap();
        assert_eq!(
            (line.agent, line.switch.is_none()),
            (Some(AdapterId::CLAUDE), true)
        );
    }

    /// Mission-186 c1: a message that comes while this machine, its Hide
    /// just started, still looks for its agents is taken, in a thread and in
    /// the bot's conversation; it waits and goes once its agent is found.
    #[test]
    fn a_message_before_the_agents_are_first_checked_waits_and_goes_once() {
        use crate::model::DeskAgentState;
        for send in [
            json!({"thread": 1, "text": "second", "intent": "i-2"}),
            json!({"source": "conversation", "text": "second", "intent": "i-2"}),
        ] {
            let root = tempfile::tempdir().unwrap();
            let (mut runtime, received) = started(root.path());
            call(&mut runtime, json!({"send": {"text": "first"}})).unwrap();
            let first = sent(&received);
            opened(&mut runtime, AdapterId::CLAUDE);
            runtime.test_seat_report(SeatReport::TurnEnded {
                tag: first.tag,
                outcome: TurnOutcome::Done,
            });
            let is = |runtime: &mut Runtime, state| {
                runtime.desk_report(Report::Availability(vec![(AdapterId::CLAUDE, state, None)]));
            };
            is(&mut runtime, DeskAgentState::Checking);
            let answered = call(&mut runtime, json!({"send": send.clone()}));
            assert!(answered.is_ok(), "{send}: {answered:?}");
            let goes = |received: &Receiver<Order>| -> Vec<String> {
                received
                    .try_iter()
                    .filter_map(|order| match order {
                        Order::Seat(_, SeatOrder::Send(prompt)) => Some(prompt.text),
                        _ => None,
                    })
                    .collect()
            };
            assert_eq!(goes(&received), Vec::<String>::new(), "{send}");
            is(&mut runtime, DeskAgentState::Ready);
            assert_eq!(goes(&received), ["second"], "{send}");
        }
    }

    /// Mission-163, review S4: a message with files, checked before its
    /// files are kept, is admitted on the agent the next turn runs on: the
    /// thread's own agent refusing its profile does not refuse a send to the
    /// ready agent chosen for it, and it is refused while none is chosen.
    #[test]
    fn a_message_with_files_is_admitted_on_the_agent_chosen_for_the_next_turn() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = started(root.path());
        call(&mut runtime, json!({"send":{"text":"first"}})).unwrap();
        let first = sent(&received);
        opened(&mut runtime, AdapterId::CLAUDE);
        runtime.test_seat_report(SeatReport::TurnEnded {
            tag: first.tag,
            outcome: TurnOutcome::Done,
        });
        // The profile its thread runs in is gone from this machine.
        super::super::profiles::tests::listed(&mut runtime, Vec::new());
        runtime.desk.threads.line_mut(1).unwrap().profile = Some("p-gone".into());
        let staged =
            json!({"send": {"thread": 1, "text": "see the file", "staged": 1, "check": true}});
        assert_eq!(
            call(&mut runtime, staged.clone()),
            Err("profile_gone".into())
        );
        assert!(event(
            &mut runtime,
            "desk_select",
            json!({"thread": 1, "agent": "pi"})
        ));
        assert_eq!(call(&mut runtime, staged), Ok(json!({"thread": 1})));
    }

    /// Mission-163, review S1: a choice dropped while its agent opened
    /// leaves that agent running the turn under the line's old one; its
    /// request is judged by its own 권한, never by the line's agent's Full.
    #[test]
    fn a_running_agent_s_request_is_judged_by_its_own_permission() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = started(root.path());
        // Claude Code keeps the default full 권한; Pi asks.
        let ask = json!({"schema_version": crate::SCHEMA_VERSION, "kind": "agent_permission_set",
            "payload": {"device_id": crate::node::TEST_NODE, "agent": "pi", "mode": "ask"}});
        runtime.dispatch_json(ask.to_string().as_bytes());
        assert_eq!(
            runtime.agent_permission(crate::node::TEST_NODE, "pi"),
            crate::agent_permission::AgentPermission::Ask
        );
        assert_eq!(
            runtime.agent_permission(crate::node::TEST_NODE, "claude-code"),
            crate::agent_permission::AgentPermission::Full
        );
        call(&mut runtime, json!({"send":{"text":"first"}})).unwrap();
        let first = sent(&received);
        opened(&mut runtime, AdapterId::CLAUDE);
        runtime.test_seat_report(SeatReport::TurnEnded {
            tag: first.tag,
            outcome: TurnOutcome::Done,
        });
        assert!(event(
            &mut runtime,
            "desk_select",
            json!({"thread": 1, "agent": "pi"})
        ));
        call(
            &mut runtime,
            json!({"send":{"thread":1,"text":"next","intent":"next"}}),
        )
        .unwrap();
        assert_eq!(sent(&received).adapter, AdapterId::PI);
        // Picked back while Pi opens: the line stays on Claude, the turn on Pi.
        assert!(event(
            &mut runtime,
            "desk_select",
            json!({"thread": 1, "agent": "claude"})
        ));
        let grant = opened(&mut runtime, AdapterId::PI);
        assert_eq!(
            runtime.desk.threads.line(1).unwrap().agent,
            Some(AdapterId::CLAUDE)
        );
        runtime.test_seat_report(super::super::tests::permission_with(
            grant,
            "touch notes.md",
            super::super::tests::claude_options(),
        ));
        assert!(
            received
                .try_iter()
                .all(|order| !matches!(order, Order::Seat(_, SeatOrder::Answer { .. }))),
            "nothing answers Pi's request for it"
        );
        assert!(
            runtime
                .desk
                .threads
                .body(1)
                .unwrap()
                .conversation
                .items
                .iter()
                .any(|item| matches!(item, crate::model::DeskItem::Approval { .. })),
            "the operator is asked"
        );
    }

    /// Mission-163, W7, G4: an agent picked whose session cannot open leaves
    /// the thread on its agent and its session, its message back first in
    /// line once and held; `다시 시작` goes on where it was, loading the old
    /// session again, and another pick tries again.
    #[test]
    fn a_switch_whose_session_cannot_open_leaves_the_thread_where_it_was() {
        use crate::desk::thread_store::ThreadStopped;
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = started(root.path());
        call(&mut runtime, json!({"send":{"text":"first"}})).unwrap();
        let first = sent(&received);
        opened(&mut runtime, AdapterId::CLAUDE);
        runtime.test_seat_report(SeatReport::TurnEnded {
            tag: first.tag,
            outcome: TurnOutcome::Done,
        });
        assert!(event(
            &mut runtime,
            "desk_select",
            json!({"thread": 1, "agent": "pi"})
        ));
        call(
            &mut runtime,
            json!({"send":{"thread":1,"text":"next","intent":"next"}}),
        )
        .unwrap();
        let second = sent(&received);
        assert_eq!(second.adapter, AdapterId::PI);
        runtime.test_seat_report(SeatReport::OpenFailed {
            adapter: AdapterId::PI,
            error: hide_desk::session::OpenError::Failed("pi could not start".into()),
            turn: second.tag,
        });
        let line = runtime.desk.threads.line(1).unwrap();
        assert_eq!(
            (
                line.agent,
                line.session.as_deref(),
                line.switch.is_none(),
                line.stopped
            ),
            (
                Some(AdapterId::CLAUDE),
                Some("claude-session"),
                true,
                Some(ThreadStopped::Process)
            )
        );
        let page = page(&mut runtime, 1);
        let queued = page["queued"].as_array().unwrap();
        assert_eq!(queued.len(), 1);
        assert_eq!(queued[0]["text"], "next");
        assert!(
            page["items"]
                .as_array()
                .unwrap()
                .iter()
                .all(|item| item["kind"] != "profile"),
            "no line says it moved"
        );
        // The notice says the pick could not open, not that the thread's agent stopped.
        let notices: Vec<&str> = page["items"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|item| item["kind"] == "notice")
            .map(|item| item["notice"].as_str().unwrap())
            .collect();
        assert_eq!(notices, ["switch_failed"]);
        assert_eq!(
            page["items"]
                .as_array()
                .unwrap()
                .iter()
                .find(|item| item["kind"] == "notice")
                .unwrap()["agent"],
            "pi"
        );
        assert!(
            received
                .try_iter()
                .all(|order| !matches!(order, Order::Seat(_, SeatOrder::Send(_)))),
            "held until the operator acts"
        );
        // It is a line to read, and `다시 시작` answers it.
        let notice_item = page["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|item| item["notice"] == "switch_failed")
            .unwrap()["id"]
            .as_u64();
        assert_eq!(
            Some(runtime.desk.threads.line(1).unwrap().marked),
            notice_item
        );
        assert!(event(&mut runtime, "desk_restart", json!({"thread": 1})));
        let after = call(&mut runtime, json!({"read":{"thread":1}})).unwrap();
        assert!(
            after["items"]
                .as_array()
                .unwrap()
                .iter()
                .all(|item| item["notice"] != "switch_failed"),
            "the answered notice leaves"
        );
        let stay = sent(&received);
        assert_eq!(
            (stay.adapter, stay.resume.as_deref(), stay.text.as_str()),
            (AdapterId::CLAUDE, Some("claude-session"), "next")
        );
    }

    /// Mission-163 after #4091: an agent a definition file adds (the
    /// built-in `hermes.toml`'s) is picked, fails to open and is picked
    /// again as one of the catalog's is: the thread stays on its agent and
    /// session until the added agent's session opens, then moves to it.
    #[test]
    fn an_added_agent_is_picked_fails_and_takes_the_thread_once_it_opens() {
        use crate::model::DeskAgentState;
        let hermes = AdapterId::named("hermes").unwrap();
        assert!(hermes.added().is_some(), "the built-in file adds it");
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = started(root.path());
        runtime
            .desk
            .agents
            .insert(hermes, (DeskAgentState::Ready, None));
        call(&mut runtime, json!({"send":{"text":"first"}})).unwrap();
        let first = sent(&received);
        opened(&mut runtime, AdapterId::CLAUDE);
        runtime.test_seat_report(SeatReport::TurnEnded {
            tag: first.tag,
            outcome: TurnOutcome::Done,
        });
        assert!(event(
            &mut runtime,
            "desk_select",
            json!({"thread": 1, "agent": "hermes"})
        ));
        call(&mut runtime, json!({"send":{"thread":1,"text":"next"}})).unwrap();
        let second = sent(&received);
        assert_eq!(second.adapter, hermes);
        runtime.test_seat_report(SeatReport::OpenFailed {
            adapter: hermes,
            error: hide_desk::session::OpenError::Failed("hermes could not start".into()),
            turn: second.tag,
        });
        let line = runtime.desk.threads.line(1).unwrap();
        assert_eq!(
            (line.agent, line.session.as_deref(), line.switch.is_none()),
            (Some(AdapterId::CLAUDE), Some("claude-session"), true)
        );
        // Picked again, its session opens and the thread moves to it.
        assert!(event(
            &mut runtime,
            "desk_select",
            json!({"thread": 1, "agent": "hermes"})
        ));
        // The held message goes with the new pick at once: a stop of the
        // old agent does not hold a line another agent is chosen for.
        let again = sent(&received);
        assert_eq!((again.adapter, again.text.as_str()), (hermes, "next"));
        let seat = runtime.desk.seats.of(1).expect("the thread's seat");
        super::super::tests::opened_in(&mut runtime, seat, hermes);
        let line = runtime.desk.threads.line(1).unwrap();
        assert_eq!(
            (line.agent, line.session.as_deref(), line.switch.is_none()),
            (Some(hermes), Some("hermes-session"), true)
        );
    }

    #[test]
    fn a_question_in_ordinary_words_does_not_call_from_the_room_and_edits_leave_its_agent() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = started(root.path());
        call(
            &mut runtime,
            json!({"send":{"text":"go","source":"conversation"}}),
        )
        .unwrap();
        let first = sent(&received);
        let line = runtime.desk.threads.line_mut(first.thread).unwrap();
        line.verdict = Some(crate::desk::thread_store::ThreadVerdict {
            question: true,
            end: None,
            reply: 2,
            line: "more?".into(),
            ids: Vec::new(),
        });
        assert!(!line.asks() && line.open_question().is_none());
        call(&mut runtime, json!({"bot_edit":{"id":"hide","agent":"pi"}})).unwrap();
        assert_eq!(
            runtime.desk.threads.line(first.thread).unwrap().agent,
            Some(AdapterId::CLAUDE)
        );
    }

    #[test]
    fn a_room_keeps_its_conversation_outside_the_full_thread_line() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = started(root.path());
        call(&mut runtime, json!({"send":{"text":"busy"}})).unwrap();
        let busy = sent(&received);
        let centre =
            |words: &str| json!({"send":{"text":words,"source":"conversation","intent":words}});
        let first = call(&mut runtime, centre("first")).unwrap();
        let room = first["thread"].as_u64().unwrap();
        assert_ne!(room, busy.thread);
        let taken = sent(&received);
        assert_eq!(taken.thread, room);
        assert_eq!(taken.text, "first");
        assert_eq!(call(&mut runtime, centre("first")).unwrap(), first);
        assert_eq!(
            call(&mut runtime, centre("second")).unwrap()["thread"],
            room
        );
        let section = runtime.snapshot.desk_threads.as_ref().unwrap();
        assert_eq!(section.rows.len(), 1);
        assert!(section.sources.is_empty());
        // The room answering is its bot's own work and stands in 작업 중
        // beside the thread at work (operator 2026-12-18).
        assert_eq!(section.active, [busy.thread, room]);
        let row = section.bots[0].conversation.as_ref().unwrap();
        assert_eq!(row.title, "Hide");
        assert_eq!(row.number, room);
        let page = call(&mut runtime, json!({"read":{"thread":room}})).unwrap();
        assert_eq!(page["items"][0]["text"], "busy");
        assert_eq!(page["items"][1]["text"], "first");
        assert_eq!(
            call(&mut runtime, json!({"delete":{"thread":room}})),
            Err("invalid_request".into())
        );
        assert!(runtime.desk.threads.line(room).is_some());
        // Another agent for the room waits for its next turn; the room
        // keeps its agent until that session opened (mission-163).
        assert!(
            call(
                &mut runtime,
                json!({"send":{"text":"x","source":"conversation","continue_with":"codex"}})
            )
            .is_ok()
        );
        let line = runtime.desk.threads.line(room).unwrap();
        assert_eq!(line.agent, Some(AdapterId::CLAUDE));
        assert_eq!(
            line.switch.as_ref().and_then(|switch| switch.agent),
            Some(AdapterId::CODEX)
        );
    }

    /// Mission-156, E2 to E4: every hotkey message to a bot joins its one
    /// source conversation, made by the first; its agent reads where it was
    /// asked after the words, which the conversation alone shows; the
    /// thread stays off the center list and its pages, riding in
    /// `sources`. Only asking to open it moves the kept side.
    #[test]
    fn hotkey_messages_join_one_source_conversation_off_the_center_list() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = started(root.path());
        let ask = |text: &str| json!({"send": {"text": text, "source": "hotkey", "context": "Slack · #general\nmessage \"배포 몇 시?\""}});
        assert_eq!(call(&mut runtime, ask("이거 뭐야?")).unwrap()["thread"], 1);
        let first = sent(&received);
        assert!(first.text.starts_with("이거 뭐야?"), "{}", first.text);
        assert!(
            first.text.contains("배포 몇 시?"),
            "the agent reads the context"
        );
        let page = call(&mut runtime, json!({"read": {"thread": 1}})).unwrap();
        assert_eq!(
            page["head"]["text"], "이거 뭐야?",
            "the conversation shows the words alone"
        );
        assert_eq!(
            call(&mut runtime, ask("이어서")).unwrap()["thread"],
            1,
            "it joins the same thread"
        );
        assert_eq!(
            call(&mut runtime, json!({"send": {"text": "보통 글"}})),
            Ok(json!({"thread": 2}))
        );

        let section = runtime.snapshot.desk_threads.as_deref().unwrap();
        let listed: Vec<u64> = section.rows.iter().map(|row| row.number).collect();
        assert_eq!(
            listed,
            [2],
            "the center list holds the person's thread alone"
        );
        assert!(section.live_rows.iter().all(|row| row.number != 1));
        let sources: Vec<(u64, &str)> = section
            .sources
            .iter()
            .map(|row| (row.number, row.bot.as_str()))
            .collect();
        assert_eq!(sources, [(1, "hide")]);
        assert_eq!(
            section.sources[0].source,
            Some(crate::model::DeskThreadSource::Hotkey)
        );
        let page = call(&mut runtime, json!({"list": {"before": 100}})).unwrap();
        let paged: Vec<u64> = page["rows"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| row["number"].as_u64().unwrap())
            .collect();
        assert_eq!(paged, [2], "no list page holds it either");
        let side = runtime
            .desk
            .stored
            .lane
            .bot_sides
            .get("hide")
            .cloned()
            .unwrap_or_default();
        assert_eq!(
            side.thread, None,
            "a send without open leaves the side alone"
        );
        call(
            &mut runtime,
            json!({"send":{"text":"open", "source":"hotkey", "open":true}}),
        )
        .unwrap();
        assert_eq!(runtime.desk.stored.lane.bot_sides["hide"].thread, Some(1));
    }

    /// Mission-156 and Hide & Peek's history (2026-12-17): a hotkey message
    /// naming none joins the conversation that moved last, one naming its
    /// conversation continues it and one asking for a new conversation
    /// starts one, never another thread; its check names none, so hided
    /// sends it; sent again with its key it answers the message the first
    /// made and adds nothing.
    #[test]
    fn a_hotkey_message_continues_a_conversation_or_starts_one_and_its_retry_converges() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, _received) = started(root.path());
        let ask = json!({"send": {"text": "처음", "source": "hotkey", "intent": "k1"}});
        let first = call(&mut runtime, ask.clone()).unwrap();
        assert_eq!(first["thread"], 1);
        // A window learns the message it made, which the small window draws from (review S7).
        assert!(first["item"].is_u64(), "{first}");
        let check = json!({"send": {"text": "둘째", "source": "hotkey", "intent": "k2", "check": true, "staged": 1}});
        assert_eq!(
            call(&mut runtime, check),
            Ok(json!({"thread": 0})),
            "a check names no thread"
        );
        assert_eq!(
            call(&mut runtime, ask).unwrap(),
            first,
            "sent again it answers the same message"
        );
        let page = call(&mut runtime, json!({"read": {"thread": 1}})).unwrap();
        assert_eq!(page["row"]["replies"], 0, "the retry added nothing");
        // A later message waiting in the line answers its own item again too.
        let later = json!({"send": {"text": "둘째", "source": "hotkey", "intent": "k3"}});
        let queued = call(&mut runtime, later.clone()).unwrap();
        assert_eq!(queued["thread"], 1);
        assert!(queued["item"].as_u64() > first["item"].as_u64());
        assert_eq!(call(&mut runtime, later).unwrap(), queued);
        let named = json!({"send": {"thread": 1, "text": "이 대화에", "source": "hotkey"}});
        assert_eq!(
            call(&mut runtime, named).unwrap()["thread"],
            1,
            "naming its conversation continues it"
        );
        let fresh = json!({"send": {"text": "새 대화", "source": "hotkey", "new_conversation": true, "intent": "k4"}});
        let made = call(&mut runtime, fresh.clone()).unwrap();
        assert_eq!(
            made["thread"], 2,
            "a new conversation is a thread of its own"
        );
        assert_eq!(
            call(&mut runtime, fresh).unwrap(),
            made,
            "sent again it makes nothing twice"
        );
        let next = json!({"send": {"text": "다음", "source": "hotkey"}});
        assert_eq!(
            call(&mut runtime, next).unwrap()["thread"],
            2,
            "naming none joins the one that moved last"
        );
        assert_eq!(
            call(&mut runtime, json!({"send": {"text": "보통 글"}})),
            Ok(json!({"thread": 3}))
        );
        for refused in [
            json!({"send": {"thread": 3, "text": "x", "source": "hotkey"}}),
            json!({"send": {"thread": 1, "text": "x", "source": "hotkey", "new_conversation": true}}),
            json!({"send": {"text": "x", "new_conversation": true}}),
        ] {
            assert_eq!(
                call(&mut runtime, refused.clone()),
                Err("invalid_request".into()),
                "{refused}"
            );
        }
        let long = "가".repeat(crate::model::DESK_CONTEXT_BYTES);
        let past = json!({"send": {"text": "x", "source": "hotkey", "context": long}});
        assert_eq!(call(&mut runtime, past), Err("message_size".into()));
    }

    /// A question taken from Hide & Peek's small window counts `hide_peek`
    /// once a UTC day; its check, its retry and a room post count nothing.
    #[test]
    fn a_hide_peek_question_counts_hide_peek_once_a_day() {
        use crate::product_analytics::{Event, Feature};
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, _received) = started(root.path());
        let statistics = std::sync::Arc::new(crate::runtime::tests::RecordedStatistics::default());
        runtime.install_product_analytics(statistics.clone());
        let counted = || -> Vec<Event> {
            statistics
                .take()
                .into_iter()
                .filter(|event| matches!(event, Event::FeatureUsed { .. }))
                .collect()
        };
        counted();
        call(&mut runtime, json!({"send": {"text": "보통 글"}})).unwrap();
        let check =
            json!({"send": {"text": "질문", "source": "hotkey", "intent": "p1", "check": true}});
        call(&mut runtime, check).unwrap();
        assert!(
            counted().is_empty(),
            "a room post and a check count nothing"
        );
        let ask = json!({"send": {"text": "질문", "source": "hotkey", "intent": "p1"}});
        call(&mut runtime, ask.clone()).unwrap();
        assert_eq!(
            counted(),
            [Event::FeatureUsed {
                feature: Feature::HidePeek
            }]
        );
        call(&mut runtime, ask).unwrap();
        let next = json!({"send": {"text": "하나 더", "source": "hotkey", "intent": "p2"}});
        call(&mut runtime, next).unwrap();
        assert!(counted().is_empty(), "once a day");
    }

    /// Mission-156 review S2: a hotkey message after another thread, with
    /// its conversation's body let go (as after a restart), reads that
    /// conversation in and joins it, never the newest thread.
    #[test]
    fn a_hotkey_message_reads_its_conversation_in_after_its_body_left() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, _received) = started(root.path());
        let ask = json!({"send": {"text": "첫 질문", "source": "hotkey"}});
        assert_eq!(call(&mut runtime, ask).unwrap()["thread"], 1);
        assert_eq!(
            call(&mut runtime, json!({"send": {"text": "보통 글"}})),
            Ok(json!({"thread": 2}))
        );
        runtime.desk.threads.test_saved();
        runtime.desk.threads.drop_body(1);
        assert!(
            runtime.desk.threads.body(1).is_none(),
            "its body left memory"
        );
        let again = json!({"send": {"text": "이어서", "source": "hotkey"}});
        assert_eq!(call(&mut runtime, again).unwrap()["thread"], 1);
    }

    /// Mission-156 review S3: the hotkey conversation takes the bot's own
    /// settings, not the room box's pick for its next post, which stays.
    #[test]
    fn a_hotkey_conversation_takes_the_bot_s_settings_and_leaves_the_box_s_pick() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, _received) = started(root.path());
        let own = json!({"bot_edit": {"id": "hide", "agent": "claude", "model": "bot-model"}});
        call(&mut runtime, own).unwrap();
        event(
            &mut runtime,
            "desk_select",
            json!({"agent": "claude", "model": "box-model"}),
        );
        let ask = json!({"send": {"text": "질문", "source": "hotkey"}});
        assert_eq!(call(&mut runtime, ask).unwrap()["thread"], 1);
        assert_eq!(
            runtime.desk.threads.line(1).unwrap().model.as_deref(),
            Some("bot-model")
        );
        assert_eq!(
            runtime.desk.stored.selection.model.as_deref(),
            Some("box-model"),
            "the box keeps its pick"
        );
    }

    /// Mission-156 review S5, S6, S11: the hotkey conversation counts in its
    /// bot's dot while the list leaves it out, the room's find skips its
    /// post, and a read never shows what only its agent reads.
    #[test]
    fn a_hotkey_conversation_counts_in_its_bot_and_hides_its_context_from_reads() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = started(root.path());
        call(&mut runtime, json!({"send": {"text": "다른 글"}})).unwrap();
        let other = sent(&received);
        let ask = json!({"send": {"text": "고유한낱말 질문", "source": "hotkey", "context": "screen secret"}});
        assert_eq!(call(&mut runtime, ask).unwrap()["thread"], 2);
        // The context waits in the line behind the other thread's turn, where a read would show it.
        let page = call(&mut runtime, json!({"read": {"thread": 2}})).unwrap();
        assert!(!page.to_string().contains("screen secret"), "{page}");
        let answers = |runtime: &mut Runtime, turn: super::super::seat::Send| {
            let seat = runtime.desk.seats.of(turn.thread).unwrap();
            opened_in(runtime, seat, turn.adapter);
            let tag = turn.tag;
            let text = "봤어요".into();
            let outcome = TurnOutcome::Done;
            runtime.desk_report(Report::Seat(seat, SeatReport::Text { tag, text }));
            runtime.desk_report(Report::Seat(seat, SeatReport::TurnEnded { tag, outcome }));
            runtime.desk_dispatch();
        };
        answers(&mut runtime, other);
        event(&mut runtime, "desk_thread_seen", json!({"thread": 1}));
        let asked = sent(&received);
        assert_eq!(asked.thread, 2);
        answers(&mut runtime, asked);
        runtime.compose_desk_threads();
        let section = runtime.snapshot.desk_threads.as_deref().unwrap();
        assert_eq!(section.reads, [2]);
        let hide = section.bots.iter().find(|bot| bot.bot == "hide").unwrap();
        assert!(hide.unread, "its bot's dot says the unread answer");
        let place = crate::model::BotConversation::Room("hide".into());
        assert!(
            matches!(runtime.desk_find_record(&place, "고유한낱말"), super::DeskFindRecord::Hits(hits) if hits.is_empty()),
            "the room's find holds no hotkey post"
        );
        assert!(
            matches!(runtime.desk_find_record(&place, "다른"), super::DeskFindRecord::Hits(hits) if hits == [1])
        );
    }

    /// Mission-156 review S13: a thread named to open moves its bot's kept
    /// side to it, so a window made after the call lands there; a gone one
    /// is refused and moves nothing.
    #[test]
    fn a_thread_named_to_open_becomes_its_bot_s_side() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, _received) = started(root.path());
        let ask = json!({"send": {"text": "질문", "source": "hotkey"}});
        assert_eq!(call(&mut runtime, ask).unwrap()["thread"], 1);
        call(&mut runtime, json!({"send": {"text": "보통 글"}})).unwrap();
        let side = |runtime: &Runtime| {
            runtime
                .desk
                .stored
                .lane
                .bot_sides
                .get("hide")
                .and_then(|side| side.thread)
        };
        assert_eq!(
            call(&mut runtime, json!({"open": {"thread": 2}})),
            Ok(json!({"thread": 2}))
        );
        assert_eq!(side(&runtime), Some(2));
        assert_eq!(
            call(&mut runtime, json!({"open": {"thread": 1}})),
            Ok(json!({"thread": 1}))
        );
        assert_eq!(side(&runtime), Some(1));
        assert_eq!(
            call(&mut runtime, json!({"open": {"thread": 99}})),
            Err("thread_not_found".into())
        );
        assert_eq!(side(&runtime), Some(1));

        // mission-168 review: a room left on 파일 or 자동화 opens on the
        // thread named, its tab let go, both by name and by the hotkey's
        // `open`, so the window never finds a thread with a tab that hides it.
        let left_on = |runtime: &mut Runtime, tab: crate::model::PanelTab| {
            runtime
                .desk
                .stored
                .lane
                .change_side("hide".to_owned(), |side| {
                    side.stand(None, None, None, tab);
                });
        };
        let kept = |runtime: &Runtime| runtime.desk.stored.lane.bot_sides.get("hide").cloned();
        left_on(&mut runtime, crate::model::PanelTab::Files);
        call(&mut runtime, json!({"open": {"thread": 2}})).unwrap();
        assert_eq!(
            kept(&runtime),
            Some(crate::model::DeskBotSide {
                thread: Some(2),
                ..Default::default()
            })
        );
        left_on(&mut runtime, crate::model::PanelTab::Automations);
        let again =
            json!({"send": {"text": "또 질문", "source": "hotkey", "bot": "hide", "open": true}});
        assert_eq!(call(&mut runtime, again).unwrap()["thread"], 1);
        assert_eq!(
            kept(&runtime),
            Some(crate::model::DeskBotSide {
                thread: Some(1),
                ..Default::default()
            })
        );
    }

    /// Mission-156 round 2 A5: a hotkey message's agent prompt includes short,
    /// agent-neutral `hide app` guidance covering commands, read-after-act,
    /// write vs send (`써줘`/`보내줘`/`submit`), `needs_physical`, and asking
    /// when unsure.
    #[test]
    fn hotkey_prompt_carries_agent_neutral_app_act_guidance() {
        let prompt =
            crate::runtime::desk::with_context("답장 써줘", "Slack · Self DM\nfield @s1:e2");
        for phrase in [
            "hide app read",
            "hide app fill",
            "hide app click",
            "hide app screenshot",
            "hide app click --xy",
            "Use refs first",
            "hide app scroll",
            "never call `agent-desktop`",
            "re-read",
            "써줘",
            "보내줘",
            "needs_physical",
            "ask the operator",
            "send_by_user",
            "a command or a connection for this app or tab",
            "never made again another way",
            "--replace",
            "--append",
        ] {
            assert!(prompt.contains(phrase), "missing {phrase:?} in:\n{prompt}");
        }
    }

    /// Review O6, B23: past eight new posts waiting for the one seat the
    /// next is refused `desk_posts_full`, by the check as by the send; a
    /// reply to a waiting thread is no new post.
    #[test]
    fn past_eight_posts_waiting_for_the_seat_the_next_is_refused() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = started(root.path());
        call(&mut runtime, json!({"send": {"text": "runs"}})).unwrap();
        sent(&received);
        for at in 0..threads::POSTS_WAITING_MAX as u64 {
            let post = json!({"send": {"text": format!("p{at}")}});
            assert_eq!(call(&mut runtime, post), Ok(json!({"thread": at + 2})));
        }
        for check in [true, false] {
            let post = json!({"send": {"text": "one more", "check": check}});
            assert_eq!(call(&mut runtime, post), Err("desk_posts_full".into()));
        }
        assert_eq!(rows(&runtime).len(), threads::POSTS_WAITING_MAX + 1);
        let reply = json!({"send": {"thread": 2, "text": "and this"}});
        assert_eq!(call(&mut runtime, reply), Ok(json!({"thread": 2})));
    }

    /// Review O6, B24: the box holds the files of at most eight taken-back
    /// posts; the next lets the oldest go.
    #[test]
    fn the_box_holds_the_files_of_at_most_eight_taken_back_posts() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = started(root.path());
        call(&mut runtime, json!({"send": {"text": "runs"}})).unwrap();
        sent(&received);
        for at in 0..=DESK_KEPT_MAX {
            let file =
                json!({"name": format!("{at}.png"), "bytes": 1, "path": format!("/desk/{at}.png")});
            let post = json!({"send": {"text": "글", "files": [file]}});
            let thread = call(&mut runtime, post).unwrap()["thread"].clone();
            call(&mut runtime, json!({"cancel": {"thread": thread}})).unwrap();
        }
        let held: Vec<String> = runtime
            .desk_kept_in_use()
            .map(|file| file.path.clone())
            .collect();
        assert_eq!(held.len(), DESK_KEPT_MAX);
        assert!(!held.contains(&"/desk/0.png".to_owned()), "{held:?}");
        assert!(held.contains(&format!("/desk/{DESK_KEPT_MAX}.png")));
    }

    /// Review O6, D-16: past the newest rows, at most [`DESK_LIVE_ROWS`]
    /// older rows ride along; past them the oldest that only read unread
    /// leave first and are counted, and a row with work never leaves.
    #[test]
    fn past_the_live_rows_cap_the_oldest_unread_rows_leave_and_one_with_work_stays() {
        use crate::desk::thread_store::ThreadStopped;
        use crate::model::{DESK_LIVE_ROWS, DESK_THREAD_ROWS};
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, _received) = started(root.path());
        let past = 3;
        for _ in 0..DESK_THREAD_ROWS + DESK_LIVE_ROWS + past {
            let number = replied(&mut runtime);
            if number == 1 {
                let line = runtime.desk.threads.line_mut(number).unwrap();
                line.stopped = Some(ThreadStopped::Failed);
            }
        }
        runtime.compose_desk_threads();
        let section = runtime.snapshot.desk_threads.as_deref().unwrap();
        assert_eq!(section.rows.len(), DESK_THREAD_ROWS);
        assert_eq!(section.live_rows.len(), DESK_LIVE_ROWS);
        assert_eq!(section.live_more, past as u32);
        let live: Vec<u64> = section.live_rows.iter().map(|row| row.number).collect();
        assert_eq!(live[0], 1, "the oldest has work and stays");
        assert_eq!(live[1], 2 + past as u64, "the oldest unread ones left");
    }

    /// A thread made whole, its first post item 1 and a reply, item 2, not
    /// read yet.
    fn replied(runtime: &mut Runtime) -> u64 {
        use crate::desk::Conversation;
        use crate::desk::thread_store::{ThreadBody, ThreadHead, ThreadLine};
        let body = ThreadBody {
            number: 0,
            bot: None,
            head: ThreadHead {
                item: 1,
                text: "글".into(),
                mentions: Vec::new(),
                attachments: Vec::new(),
                at_ms: 0,
            },
            conversation: Conversation::default(),
            queued: Vec::new(),
            settled_ask: 0,
            heard: Vec::new(),
            turn: None,
            given: Default::default(),
        };
        let number = runtime
            .desk
            .threads
            .create(ThreadLine::new(0, Some(AdapterId::CLAUDE), "글", &[]), body);
        runtime.desk.threads.line_mut(number).unwrap().last_reply = Some(2);
        number
    }

    /// Review round 2, O4: the section reads unread while any thread has a
    /// reply not read, a row the live rows' cap left out included.
    #[test]
    fn a_reply_not_read_in_a_row_the_cap_left_out_still_reads_unread() {
        use crate::desk::thread_store::ThreadStopped;
        use crate::model::{DESK_LIVE_ROWS, DESK_THREAD_ROWS};
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, _received) = started(root.path());
        for _ in 0..DESK_THREAD_ROWS + DESK_LIVE_ROWS + 1 {
            let number = replied(&mut runtime);
            let line = runtime.desk.threads.line_mut(number).unwrap();
            if number > 1 {
                line.seen = 2;
            }
            if (2..=DESK_LIVE_ROWS as u64 + 1).contains(&number) {
                line.stopped = Some(ThreadStopped::Failed);
            }
        }
        runtime.compose_desk_threads();
        let section = runtime.snapshot.desk_threads.as_deref().unwrap();
        assert_eq!(section.live_more, 1);
        assert!(section.unread);
    }

    /// Review round 2, O4 (D-11, D-30): a verdict that comes after the
    /// operator answered the question with a reply waiting for the seat asks
    /// nothing, and the thread waits rather than asks; its line is still the
    /// reply's summary.
    #[test]
    fn a_verdict_after_a_reply_waits_for_the_seat_asks_nothing() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = started(root.path());
        call(&mut runtime, json!({"send": {"text": "A"}})).unwrap();
        let a = sent(&received);
        opened(&mut runtime, AdapterId::CLAUDE);
        runtime.test_seat_report(SeatReport::Text {
            tag: a.tag,
            text: "A와 B 중 어느 쪽?".into(),
        });
        runtime.test_seat_report(SeatReport::TurnEnded {
            tag: a.tag,
            outcome: TurnOutcome::Done,
        });
        let reply = runtime.desk.threads.line(1).unwrap().last_reply.unwrap();
        call(&mut runtime, json!({"send": {"text": "B"}})).unwrap();
        sent(&received);
        call(&mut runtime, json!({"send": {"thread": 1, "text": "A로"}})).unwrap();

        assert!(
            runtime.desk_thread_labels(vec![crate::labels::worker::ThreadLabel {
                number: 1,
                reply: Some((reply, crate::labels::analysis::LabelEnd::Question)),
                line: Some("A와 B 중 고르기".into()),
                ..Default::default()
            }])
        );
        let row = &page(&mut runtime, 1)["row"];
        assert_eq!(row["state"], "waiting");
        assert_eq!(
            row["summary"], "A와 B 중 고르기",
            "the line stays the reply's summary"
        );
    }

    /// Review O1: a thread whose file is gone (the process ended between
    /// the index's write and its body's) reads again at the next start with
    /// its first post and nothing waiting, rather than `thread_not_found`.
    #[test]
    fn a_thread_whose_file_is_gone_reads_again_with_its_first_post_at_a_start() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = started(root.path());
        call(&mut runtime, json!({"send": {"text": "먼저"}})).unwrap();
        sent(&received);
        call(&mut runtime, json!({"send": {"text": "다음"}})).unwrap();
        drop((runtime, received));
        let dir = layout::desk_threads_dir(&root.path().join("state"));
        std::fs::remove_file(layout::desk_thread_file(&dir, 2)).unwrap();

        let (mut runtime, _received) = started(root.path());
        let lost = page(&mut runtime, 2);
        assert_eq!(lost["head"]["text"], "다음");
        assert_eq!(lost["queued"], json!([]));
        assert_eq!(lost["row"]["state"], "done");
        let reply = json!({"send": {"thread": 2, "text": "다시"}});
        assert_eq!(call(&mut runtime, reply), Ok(json!({"thread": 2})));
    }

    /// Review round 2, S1 (D-04, B18): a thread that takes the seat from
    /// another starts its session new and is told of the others, and the
    /// end the last thread's process reports late stops nothing of the
    /// thread in the seat now.
    #[test]
    fn a_thread_that_takes_the_seat_starts_new_and_a_late_end_of_the_last_stops_nothing() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = started(root.path());
        runtime.desk.stored.settings.threads_cap = Some(1);
        call(&mut runtime, json!({"send": {"text": "A"}})).unwrap();
        let a = sent(&received);
        let first = opened(&mut runtime, AdapterId::CLAUDE);
        runtime.test_seat_report(SeatReport::TurnEnded {
            tag: a.tag,
            outcome: TurnOutcome::Done,
        });

        call(&mut runtime, json!({"send": {"text": "B"}})).unwrap();
        let b = sent(&received);
        assert_eq!(b.thread, 2);
        let told: Vec<u64> = b.recent.threads.iter().map(|told| told.number).collect();
        assert_eq!(
            told,
            vec![hide_kit::layout::DESK_CONVERSATION_BASE, 1],
            "a new session is told of the others"
        );
        opened(&mut runtime, AdapterId::CLAUDE);
        runtime.test_seat_report(SeatReport::Ended {
            grant: first,
            cause: EndCause::Crashed,
            detail: Some("exit 1".into()),
            turn: None,
        });
        assert_eq!(page(&mut runtime, 2)["row"]["state"], "thinking");
        runtime.test_seat_report(SeatReport::TurnEnded {
            tag: b.tag,
            outcome: TurnOutcome::Done,
        });
        assert_eq!(page(&mut runtime, 2)["row"]["state"], "done");
    }

    /// Review round 2, S4 (B24): files held from a taken-back post stay
    /// held when the send that names them is refused, and the next send
    /// takes them; `다시 시도` with no words of its own is checked with the
    /// files of the message it sends again.
    #[test]
    fn a_refused_send_leaves_its_held_files_for_the_next() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = started(root.path());
        let file = json!({"name": "a.png", "bytes": 1, "path": "/desk/a.png"});
        call(
            &mut runtime,
            json!({"send": {"text": "runs", "files": [file]}}),
        )
        .unwrap();
        let runs = sent(&received);
        let taken = call(
            &mut runtime,
            json!({"send": {"text": "글", "files": [file]}}),
        );
        let taken = taken.unwrap()["thread"].clone();
        call(&mut runtime, json!({"cancel": {"thread": taken}})).unwrap();
        for at in 0..threads::POSTS_WAITING_MAX {
            call(&mut runtime, json!({"send": {"text": format!("p{at}")}})).unwrap();
        }

        let kept = json!({"send": {"text": "다시", "kept": ["/desk/a.png"]}});
        assert_eq!(
            call(&mut runtime, kept.clone()),
            Err("desk_posts_full".into())
        );
        assert!(
            runtime
                .desk_kept_in_use()
                .any(|held| held.path == "/desk/a.png")
        );
        let newest = rows(&runtime)
            .iter()
            .filter_map(|row| row["number"].as_u64())
            .max();
        call(&mut runtime, json!({"cancel": {"thread": newest}})).unwrap();
        let thread = call(&mut runtime, kept).unwrap()["thread"].clone();
        assert_eq!(
            page(&mut runtime, thread.as_u64().unwrap())["head"]["attachments"],
            json!([file])
        );

        runtime.test_seat_report(SeatReport::TurnEnded {
            tag: runs.tag,
            outcome: TurnOutcome::Failed(None),
        });
        let first = page(&mut runtime, 1)["head"]["item"].clone();
        let again = json!({"send": {"thread": 1, "text": "", "again": first, "check": true}});
        assert_eq!(call(&mut runtime, again), Ok(json!({"thread": 1})));
        let staged = json!({"send": {"thread": 1, "text": "", "staged": 1, "check": true}});
        assert_eq!(call(&mut runtime, staged), Ok(json!({"thread": 1})));
    }

    #[test]
    fn a_stalled_archive_refuses_a_new_message_until_the_writer_catches_up() {
        use crate::model::DeskItem;
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = started(root.path());
        call(&mut runtime, json!({"send":{"text":"opening post"}})).unwrap();
        sent(&received);
        let body = runtime.desk.threads.body_mut(1).unwrap();
        let first = body.conversation.next_id();
        // Stage a backlog without starting the writer. The first post and
        // these 3,600 records put 32 batches in front of the live tail.
        body.conversation
            .items
            .extend((first..first + 3600).map(|id| DeskItem::User {
                id,
                text: "kept".into(),
                at_ms: id,
                mentions: Vec::new(),
                attachments: Vec::new(),
                author: Default::default(),
                intent: None,
                spoken: false,
                call: None,
            }));
        body.conversation.next_id = first + 3599;
        body.conversation.trim();
        assert!(body.conversation.items.len() <= 500);
        assert_eq!(
            call(&mut runtime, json!({"send":{"thread":1,"text":"retry"}})),
            Err("desk_thread_unsaved".into())
        );
        let body = runtime.desk.threads.body(1).unwrap();
        assert!(body.queued.is_empty());
        assert_eq!(body.conversation.next_id, first + 3599);
        runtime
            .desk
            .threads
            .changed_written(1)
            .unwrap()
            .wait(std::time::Duration::from_secs(10))
            .unwrap();
        assert!(!runtime.desk.threads.history_full(1));
        let first_page = call(&mut runtime, json!({"read":{"thread":1,"through":first}})).unwrap();
        assert_eq!(first_page["items"][0]["text"], "kept");
    }

    /// Review round 2, S7 and O6 (D-05): the page is cut over the replies
    /// after the first post, so a page that reaches the first reply says
    /// nothing more is left, however long the first post, and `before`
    /// reads the ones older than the item it names.
    #[test]
    fn a_page_that_reaches_the_first_reply_says_nothing_more_is_left() {
        use crate::model::{DeskItem, DeskThreadRead};
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = started(root.path());
        call(
            &mut runtime,
            json!({"send": {"text": "긴 글 ".repeat(100)}}),
        )
        .unwrap();
        sent(&received);
        let body = runtime.desk.threads.body_mut(1).unwrap();
        let mut ids = Vec::new();
        for text in ["하나", "둘"] {
            let id = body.conversation.next_id();
            body.conversation.push(DeskItem::User {
                id,
                text: text.repeat(30),
                at_ms: 0,
                mentions: Vec::new(),
                attachments: Vec::new(),
                author: Default::default(),
                intent: None,
                spoken: false,
                call: None,
            });
            ids.push(id);
        }
        let read = |before: Option<u64>| DeskThreadRead {
            thread: Some(1),
            before,
            ..Default::default()
        };
        let page = runtime.desk_thread_page(&read(None), 400).unwrap();
        let listed: Vec<u64> = page.items.iter().map(DeskItem::id).collect();
        assert_eq!((listed, page.more), (ids.clone(), false));
        let page = runtime.desk_thread_page(&read(None), 100).unwrap();
        let listed: Vec<u64> = page.items.iter().map(DeskItem::id).collect();
        assert_eq!((listed, page.more), (vec![ids[1]], true));
        let page = runtime.desk_thread_page(&read(Some(ids[1])), 100).unwrap();
        let listed: Vec<u64> = page.items.iter().map(DeskItem::id).collect();
        assert_eq!((listed, page.more), (vec![ids[0]], false));
    }

    /// A window's `session_thread_find`, as hided hands it to the core.
    fn find_event(runtime: &mut Runtime, payload: Value) {
        let frame = json!({"schema_version": 2, "kind": "session_thread_find", "payload": payload});
        runtime.dispatch_json(frame.to_string().as_bytes());
        assert!(
            runtime.snapshot.status.last_error.is_none(),
            "{:?}",
            runtime.snapshot.status.last_error
        );
    }

    fn save_long_thread(runtime: &mut Runtime, number: u64) -> (u64, Vec<u64>) {
        use crate::model::{DESK_THREAD_PAGE_ITEMS, DeskItem};
        use std::time::Duration;
        let body = runtime.desk.threads.body_mut(number).unwrap();
        let mut ids = Vec::new();
        for at in 0..DESK_THREAD_PAGE_ITEMS * 12 + 20 {
            let id = body.conversation.next_id();
            let text = if at == 0 {
                "예전 port 8080 이야기".to_owned()
            } else {
                format!("다른 말 {at}")
            };
            body.conversation.push(DeskItem::User {
                id,
                text,
                at_ms: 0,
                mentions: Vec::new(),
                attachments: Vec::new(),
                author: Default::default(),
                intent: None,
                spoken: false,
                call: None,
            });
            ids.push(id);
        }
        let head = body.head.item;
        runtime
            .desk
            .threads
            .changed_written(number)
            .expect("a store keeps the thread")
            .wait(Duration::from_secs(10))
            .unwrap();
        (head, ids)
    }

    /// A phone steps through the hits itself: the search reads the parts a
    /// long thread was cut into, and stands on no window's screen.
    #[test]
    fn a_phones_find_answers_a_threads_hits_newest_first_and_moves_no_windows_find() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = started(root.path());
        call(
            &mut runtime,
            json!({"send": {"text": "Port 8080이 왜 막혀?", "start": "new"}}),
        )
        .unwrap();
        sent(&received);
        let n = hide_kit::layout::DESK_CONVERSATION_BASE;
        let (_, ids) = save_long_thread(&mut runtime, n);
        let found =
            |term: &str| serde_json::to_value(runtime.desk_find_words(n, term)().unwrap()).unwrap();
        let hits = found("PORT")["hits"].as_array().unwrap().clone();
        assert!(hits.contains(&json!(ids[0])), "{hits:?}");
        assert!(hits.windows(2).all(|two| two[0].as_u64() > two[1].as_u64()));
        assert_eq!(found(" ")["hits"], json!([]));
        assert_eq!(
            serde_json::to_value(runtime.desk_find_words(9_999, "port")().unwrap()).unwrap(),
            json!({"hits": [], "truncated": false, "unavailable": "unavailable"})
        );
        assert!(runtime.snapshot.session_thread_find.is_none());
    }

    #[test]
    fn a_starting_message_in_a_room_part_is_searchable_linked_and_recoverable() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = started(root.path());
        let first = call(
            &mut runtime,
            json!({"send":{"text":"anchor word","start":"new"}}),
        )
        .unwrap();
        sent(&received);
        let n = hide_kit::layout::DESK_CONVERSATION_BASE;
        save_long_thread(&mut runtime, n);
        let dir = runtime.desk.threads.dir().unwrap();
        let body = crate::desk::thread_store::read_body(&dir, n)
            .unwrap()
            .unwrap();
        assert!(!body.conversation.archive.empty());
        let (hits, incomplete) =
            super::desk_body_hits(&body, &dir, "anchor word", 5, &Default::default());
        assert!(!incomplete);
        assert_eq!(hits, [1]);
        let read = json!({"read":{"thread":n,"through":1}});
        let page = call(&mut runtime, read.clone()).unwrap();
        assert_eq!(page["threads"][0]["number"], first["thread"]);
        assert_eq!(page["items"][0]["text"], "anchor word");
        let next = call(
            &mut runtime,
            json!({"send":{"text":"draft","intent":"draft","start":{"conversation":n,"item":1}}}),
        )
        .unwrap();
        // An older host re-saves known body fields only when replying.
        // The quotation must still be the origin in the first part.
        let draft = next["thread"].as_u64().unwrap();
        runtime
            .desk
            .threads
            .body_mut(draft)
            .unwrap()
            .conversation
            .initial = None;
        let reopened = call(&mut runtime, json!({"read":next})).unwrap();
        assert_eq!(reopened["start"]["text"], "anchor word");
        assert!(reopened["head"]["is_start"].is_null());
        drop(runtime);
        std::fs::remove_file(hide_kit::layout::desk_thread_file(&dir, n)).unwrap();
        let (mut runtime, _received) = started(root.path());
        let page = call(&mut runtime, read).unwrap();
        assert_eq!(page["items"][0]["text"], "anchor word");
        assert_eq!(page["threads"].as_array().unwrap().len(), 2);
    }

    /// Force both ways a report can release a saved body, first after
    /// the owner's residency check and then during the unlocked part read.
    #[test]
    fn a_report_cannot_evict_a_thread_mid_page_but_deleting_it_still_wins() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = started(root.path());
        call(&mut runtime, json!({"send": {"text": "첫 글"}})).unwrap();
        sent(&received);
        let (head, ids) = save_long_thread(&mut runtime, 1);
        let command = DeskThreadCommand::Read {
            thread: 1,
            before: None,
            after: Some(head),
            wait: false,
            device: None,
        };
        assert!(runtime.desk_thread_begin_call(Some(1)).is_none());
        runtime.desk.threads.evict(|_| false);
        let load = runtime.desk_command_history("", &command).unwrap();
        runtime.desk.threads.drop_body(1);
        let page = runtime
            .desk_thread_command_prepared("", &command, Some(load()))
            .unwrap();
        runtime.desk_thread_end_call(None);
        assert_eq!(page["items"][0]["id"], ids[0]);
        runtime.desk.threads.evict(|_| false);
        let (thread, dir) = runtime
            .desk_thread_begin_call(Some(1))
            .expect("evictable again");
        let loaded = runtime.desk_thread_read_in(Some(crate::runtime::DeskBodyRead {
            thread,
            body: crate::desk::thread_store::read_body(&dir, thread),
        }));
        let read = crate::model::DeskThreadRead {
            thread: Some(thread),
            through: Some(ids[0]),
            ..Default::default()
        };
        let budget = crate::model::DESK_THREAD_PAGE_BYTES;
        let load = runtime.desk_history(Some(thread), &read, budget).unwrap();
        runtime.desk.threads.evict(|_| false);
        let page = runtime
            .desk_thread_page_prepared(&read, budget, Some(load()))
            .unwrap();
        assert_eq!(page.items[0].id(), ids[0]);
        let window = runtime.desk_history(Some(thread), &read, budget).unwrap()();
        runtime.desk.threads.remove(thread).unwrap();
        assert!(matches!(
            runtime.desk_thread_page_prepared(&read, budget, Some(window)),
            Err(reason) if reason == "thread_not_found"
        ));
        runtime.desk_thread_end_call(loaded);
        assert!(runtime.desk.threads.body(thread).is_none());
    }

    #[test]
    fn a_seat_search_reads_the_room_and_work_in_placement_order_and_reports_gaps() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = started(root.path());
        call(
            &mut runtime,
            json!({"send":{"text":"port 질문","source":"conversation"}}),
        )
        .unwrap();
        let send = sent(&received);
        let caller = crate::workspace_control::desk_caller_id(opened(&mut runtime, send.adapter));
        call(&mut runtime, json!({"send":{"text":"회의"}})).unwrap();
        let (_, ids) = save_long_thread(&mut runtime, 1);
        runtime.desk.threads.drop_body(1);
        let dir = runtime.desk.threads.dir().unwrap();
        std::fs::remove_file(dir.join("1.parts").join("2.json")).unwrap();
        let run = |runtime: &mut Runtime, caller: &str, search: Value| {
            runtime.desk_thread_command(
                caller,
                &serde_json::from_value(json!({"search":search})).unwrap(),
            )
        };
        let page = run(&mut runtime, &caller, json!({"words":"PORT"})).unwrap();
        assert_eq!(page["unreadable"], json!([1]));
        let hits = page["hits"].as_array().unwrap();
        assert!(
            hits.iter()
                .any(|hit| hit["thread"] == send.thread && hit["text"] == "port 질문")
        );
        assert!(
            hits.iter()
                .any(|hit| hit["thread"] == 1 && hit["item"] == ids[0])
        );
        assert!(run(&mut runtime, "pane", json!({"words":"port"})).is_err());
        assert!(
            run(
                &mut runtime,
                "hide:desk:999999",
                json!({"words":"port","bot":"hide"})
            )
            .is_err()
        );
        call(
            &mut runtime,
            json!({"bot_create":{"name":"other","agent":"claude"}}),
        )
        .unwrap();
        let foreign = call(
            &mut runtime,
            json!({"send":{"text":"port other","bot":"b1"}}),
        )
        .unwrap();
        let other = foreign["thread"].as_u64().unwrap();
        assert_eq!(
            run(&mut runtime, &caller, json!({"words":"port"})).unwrap(),
            page
        );
        assert_eq!(
            run(&mut runtime, &caller, json!({"words":"port","bot":"other"})).unwrap_err(),
            "desk_search_bot"
        );
        let read = serde_json::from_value(json!({"read":{"thread":other}})).unwrap();
        assert_eq!(
            runtime.desk_thread_command(&caller, &read).unwrap()["head"]["text"],
            "port other"
        );
        let search = serde_json::from_value(json!({"search":{"words":"port"}})).unwrap();
        assert!(
            matches!(runtime.desk_thread_search("elsewhere",&caller,&search),Err(reason) if reason=="thread_on_another_device")
        );
        runtime.desk.threads.line_mut(send.thread).unwrap().bot = Some("gone".into());
        assert_eq!(
            run(&mut runtime, &caller, json!({"words":"port"})).unwrap_err(),
            "desk_search_bot"
        );
    }

    #[test]
    fn a_find_keeps_hits_and_reports_an_unreadable_part() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = started(root.path());
        call(&mut runtime, json!({"send": {"text": "PORT 점검"}})).unwrap();
        sent(&received);
        let (_, ids) = save_long_thread(&mut runtime, 1);
        runtime.desk.threads.drop_body(1);
        let dir = runtime.desk.threads.dir().unwrap();
        std::fs::remove_file(dir.join("1.parts").join("2.json")).unwrap();
        find_event(
            &mut runtime,
            json!({"generation": 0, "term": "port", "bot": {"thread": 1}}),
        );
        let found = runtime.snapshot.session_thread_find.as_ref().unwrap();
        assert_eq!((found.total, found.item), (2, Some(ids[0])));
        assert_eq!(
            found.unavailable_reason,
            Some(crate::model::FindUnavailable::Unavailable)
        );
    }

    /// The find a session's conversation has reads a Hide Bot thread's
    /// whole saved record in its place (mission-132 `find`): with the body
    /// out of memory it is read from its file, the operator's words matched
    /// in any case, newest first and the first post last; each step goes
    /// older, round from the oldest; and the hit on a reply past the newest
    /// page comes in one read that reaches back to it (`through`).
    #[test]
    fn a_find_over_a_bot_thread_searches_its_whole_saved_record_and_a_read_through_a_hit_brings_it_in()
     {
        use crate::model::{BotConversation, DESK_THREAD_PAGE_ITEMS};
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = started(root.path());
        call(&mut runtime, json!({"send": {"text": "배포 PORT 점검"}})).unwrap();
        sent(&received);
        let (head, ids) = save_long_thread(&mut runtime, 1);
        runtime.desk.threads.drop_body(1);
        assert!(
            runtime.desk.threads.body(1).is_none(),
            "the body is on disk alone"
        );
        let newest = call(&mut runtime, json!({"read": {"thread": 1}})).unwrap();
        let shown: Vec<u64> = newest["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|item| item["id"].as_u64().unwrap())
            .collect();
        assert!(
            !shown.contains(&ids[0]),
            "the old reply is past the newest page"
        );

        let find = |runtime: &mut Runtime, step: i8| {
            find_event(
                runtime,
                json!({"generation": 0, "term": "Port", "step": step, "bot": {"thread": 1}}),
            );
            crate::model::SessionThreadFindSnapshot::clone(
                runtime.snapshot.session_thread_find.as_ref().unwrap(),
            )
        };
        let found = find(&mut runtime, 0);
        assert_eq!(found.bot, Some(BotConversation::Thread(1)));
        assert_eq!((found.index, found.total, found.searching), (1, 2, false));
        assert_eq!(found.item, Some(ids[0]), "the newest hit is the old reply");
        let found = find(&mut runtime, 1);
        assert_eq!(
            (found.index, found.item),
            (2, Some(head)),
            "older is the first post"
        );
        let found = find(&mut runtime, 1);
        assert_eq!(
            (found.index, found.item),
            (1, Some(ids[0])),
            "round from the oldest"
        );

        let through = call(
            &mut runtime,
            json!({"read": {"thread": 1, "through": ids[0]}}),
        )
        .unwrap();
        let first = through["items"][0]["id"].as_u64();
        assert_eq!(first, Some(ids[0]), "the page reaches back to the hit");
        assert_eq!(
            through["items"].as_array().unwrap().len(),
            DESK_THREAD_PAGE_ITEMS
        );
        assert_eq!(through["newer"], true);
        let mut read_back = shown;
        while read_back.len() < ids.len() {
            let page = call(
                &mut runtime,
                json!({"read":{"thread":1,"before":read_back[0]}}),
            )
            .unwrap();
            let older = page["items"].as_array().unwrap();
            assert!(!older.is_empty() && older.len() <= DESK_THREAD_PAGE_ITEMS);
            read_back.splice(0..0, older.iter().map(|item| item["id"].as_u64().unwrap()));
        }
        assert_eq!(read_back, ids);
        let mut after = head;
        let mut read_back = Vec::new();
        let loaded = runtime.desk_thread_read_in(Some(crate::runtime::DeskBodyRead {
            thread: 1,
            body: crate::desk::thread_store::read_body(&runtime.desk.threads.dir().unwrap(), 1),
        }));
        loop {
            let command = DeskThreadCommand::Read {
                thread: 1,
                before: None,
                after: Some(after),
                wait: false,
                device: None,
            };
            let page = runtime.desk_thread_command("", &command).unwrap();
            let items = page["items"].as_array().unwrap();
            assert!(!items.is_empty() && items.len() <= DESK_THREAD_PAGE_ITEMS);
            read_back.extend(items.iter().map(|item| item["id"].as_u64().unwrap()));
            after = *read_back.last().unwrap();
            if page["newer"] != true {
                break;
            }
        }
        assert_eq!(read_back, ids);
        let wait = DeskThreadCommand::Read {
            thread: 1,
            before: None,
            after: Some(after),
            wait: true,
            device: None,
        };
        assert!(runtime.desk_command_history("", &wait).is_none());
        assert_eq!(
            runtime.desk_thread_command("", &wait).unwrap(),
            json!({"waiting":true})
        );
        runtime.desk_thread_let_go(loaded);

        // An empty term ends it, and a session's section shows again.
        find_event(
            &mut runtime,
            json!({"generation": 0, "term": "", "bot": {"thread": 1}}),
        );
        let ended = runtime.snapshot.session_thread_find.as_ref().unwrap();
        assert_eq!((ended.bot.as_ref(), ended.term.as_str()), (None, ""));
    }

    /// A room's find searches its bot's posts as the room lists them, its
    /// project filter too, newest first, and a list read through its hit
    /// reaches back to that post past the page's bound.
    #[test]
    fn a_find_over_a_room_searches_its_bots_posts_whole_under_its_filter_and_a_list_through_a_hit_reaches_it()
     {
        use crate::desk::thread_store::{LINE_TEXT_BYTES, ThreadProject};
        use crate::model::{BotConversation, DESK_THREAD_ROWS};
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = started(root.path());
        call(&mut runtime, json!({"send": {"text": "처음 Deploy 글"}})).unwrap();
        sent(&received);
        let line = runtime.desk.threads.line(1).unwrap().clone();
        let body = runtime.desk.threads.body(1).unwrap().clone();
        // Two posts whose term stands past what their rows hold: one whose body memory holds, one on disk alone.
        let long = |runtime: &mut Runtime| {
            let text = format!("{} deploy", "x".repeat(LINE_TEXT_BYTES));
            let mut line = line.clone();
            line.text = text[..LINE_TEXT_BYTES].to_owned();
            line.text_cut = true;
            let mut body = body.clone();
            body.head.text = text;
            runtime.desk.threads.create(line, body)
        };
        let on_disk = long(&mut runtime);
        runtime
            .desk
            .threads
            .changed_written(on_disk)
            .expect("a store keeps the thread")
            .wait(std::time::Duration::from_secs(10))
            .unwrap();
        runtime.desk.threads.drop_body(on_disk);
        assert!(
            runtime.desk.threads.body(on_disk).is_none(),
            "the body is on disk alone"
        );
        long(&mut runtime);
        let mut numbers = vec![1];
        for at in 0..DESK_THREAD_ROWS + 5 {
            let mut line = line.clone();
            line.text = if at == 0 {
                "deploy 다시".to_owned()
            } else {
                format!("글 {at}")
            };
            line.projects = if at == 0 {
                vec![ThreadProject {
                    id: "/work/app".into(),
                    label: "app".into(),
                }]
            } else {
                Vec::new()
            };
            numbers.push(runtime.desk.threads.create(line, body.clone()));
        }
        let find = |runtime: &mut Runtime| {
            find_event(
                runtime,
                json!({"generation": 0, "term": "DEPLOY", "bot": {"room": "hide"}}),
            );
            crate::model::SessionThreadFindSnapshot::clone(
                runtime.snapshot.session_thread_find.as_ref().unwrap(),
            )
        };
        let found = find(&mut runtime);
        assert_eq!(found.bot, Some(BotConversation::Room("hide".into())));
        assert_eq!(
            (found.total, found.item, found.truncated),
            (4, Some(numbers[1]), false)
        );

        // Filtered to a project, the post outside it is not searched.
        runtime.desk.stored.lane.bot_filters.insert(
            "hide".into(),
            crate::model::DeskBotFilter::Project {
                id: "/work/app".into(),
            },
        );
        let found = find(&mut runtime);
        assert_eq!((found.total, found.item), (1, Some(numbers[1])));
        runtime.desk.stored.lane.bot_filters.clear();

        let before = numbers.last().unwrap() + 1;
        let bounded = call(
            &mut runtime,
            json!({"list": {"before": before, "bot": "hide"}}),
        )
        .unwrap();
        assert_ne!(
            bounded["rows"][0]["number"].as_u64(),
            Some(1),
            "past the page's bound"
        );
        let reached = call(
            &mut runtime,
            json!({"list": {"before": before, "bot": "hide", "through": 1}}),
        )
        .unwrap();
        assert_eq!(reached["rows"][0]["number"].as_u64(), Some(1));
        assert_eq!(reached["more"], false);
    }

    /// Review O6, D-10, mission-163: another agent picked in a thread's bar
    /// waits for its next turn and the thread keeps its agent until then;
    /// its own agent picked again drops the wait. Its model and effort are
    /// the thread's own and leave the next post's as they were.
    #[test]
    fn a_thread_keeps_its_agent_and_takes_a_model_of_its_own() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = started(root.path());
        call(&mut runtime, json!({"send": {"text": "A"}})).unwrap();
        sent(&received);
        let other = json!({"thread": 1, "agent": "pi"});
        assert!(event(&mut runtime, "desk_select", other.clone()));
        assert!(
            !event(&mut runtime, "desk_select", other),
            "the same pick again changes nothing"
        );
        assert_eq!(page(&mut runtime, 1)["agent"], "claude");
        assert_eq!(page(&mut runtime, 1)["switch"]["agent"], "pi");
        assert!(event(
            &mut runtime,
            "desk_select",
            json!({"thread": 1, "agent": "claude"})
        ));
        assert!(page(&mut runtime, 1).get("switch").is_none());
        let model = json!({"thread": 1, "model": "opus"});
        assert!(event(&mut runtime, "desk_select", model));
        assert_eq!(page(&mut runtime, 1)["model"], "opus");
        assert_eq!(runtime.desk.stored.selection.model, None);
    }

    /// Review O6, B35: `다시 시작` on a thread its agent's sign-in stopped
    /// lets every thread that sign-in stopped on the same agent go again,
    /// and none on another agent.
    #[test]
    fn a_restart_frees_every_thread_the_same_sign_in_stopped() {
        use crate::desk::thread_store::ThreadStopped;
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = started(root.path());
        for text in ["A", "B", "C"] {
            call(&mut runtime, json!({"send": {"text": text}})).unwrap();
        }
        sent(&received);
        for number in 1..=3 {
            let line = runtime.desk.threads.line_mut(number).unwrap();
            line.stopped = Some(ThreadStopped::SignIn);
            if number == 3 {
                line.agent = Some(AdapterId::CODEX);
            }
        }
        assert!(event(&mut runtime, "desk_restart", json!({"thread": 1})));
        let stopped: Vec<Option<ThreadStopped>> = (1..=3)
            .map(|number| runtime.desk.threads.line(number).unwrap().stopped)
            .collect();
        assert_eq!(stopped, vec![None, None, Some(ThreadStopped::SignIn)]);
    }

    /// Screen review round 1, B20: a thread chip that names a thread gone
    /// since is reported wherever the page draws it, the first post and a
    /// waiting reply included, each gone thread once.
    #[test]
    fn a_gone_thread_named_in_a_first_post_or_a_waiting_reply_is_reported_once() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = started(root.path());
        call(&mut runtime, json!({"send": {"text": "A"}})).unwrap();
        sent(&received);
        call(&mut runtime, json!({"send": {"text": "B"}})).unwrap();
        let chip = json!([{"kind": "thread", "id": "2", "name": "B"}]);
        let post = json!({"send": {"text": "@B 이어서", "mentions": chip}});
        assert_eq!(call(&mut runtime, post), Ok(json!({"thread": 3})));
        for text in ["@B 하나", "@B 둘"] {
            let reply = json!({"send": {"thread": 1, "text": text, "mentions": chip}});
            call(&mut runtime, reply).unwrap();
        }
        call(&mut runtime, json!({"cancel": {"thread": 2}})).unwrap();

        assert_eq!(
            page(&mut runtime, 3)["gone_threads"],
            json!([2]),
            "the first post"
        );
        assert_eq!(
            page(&mut runtime, 1)["gone_threads"],
            json!([2]),
            "waiting replies"
        );
    }

    /// Mission-132 thread-chips: a reply's words that name a thread
    /// (`@thread(<n> <title>)`) draw its chip, so a thread gone since is
    /// reported for them too, and words that only look like one are not.
    #[test]
    fn a_gone_thread_a_reply_names_in_its_words_is_reported() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = started(root.path());
        call(&mut runtime, json!({"send": {"text": "A"}})).unwrap();
        sent(&received);
        call(&mut runtime, json!({"send": {"text": "B"}})).unwrap();
        let conversation = &mut runtime.desk.threads.body_mut(1).unwrap().conversation;
        let id = conversation.next_id();
        conversation.push(crate::model::DeskItem::Reply {
            end: None,
            id,
            agent: hide_desk::AdapterId::CLAUDE,
            text: "@thread(2 B) 이어서, @thread(1 A), @thread(x 7), @thread(27".into(),
            at_ms: 0,
            state: crate::model::DeskReplyState::Done,
            thought_ms: None,
            lines: Vec::new(),
            lines_cut: 0,
            compactions: Vec::new(),
            wake: false,
            steps: crate::model::OldSteps,
            mentions: Vec::new(),
            missions: Vec::new(),
            automations: Vec::new(),
            files: Vec::new(),
            automation_drafts: Vec::new(),
            told_threads: Vec::new(),
            changed_automations: Vec::new(),
            bot: None,
        });
        assert_eq!(page(&mut runtime, 1)["gone_threads"], json!([]));
        call(&mut runtime, json!({"cancel": {"thread": 2}})).unwrap();

        assert_eq!(page(&mut runtime, 1)["gone_threads"], json!([2]));
    }

    /// PRD hide-bot-threads D-06..D-09, D-19: each thread that answers sits
    /// in a seat of its own, its own process, up to the cap and under the
    /// memory every seat holds together.
    mod seats {
        use super::super::super::seat::{self, TurnEnd};
        use super::super::super::tests::{claude_options, opened_in, permission_with};
        use super::*;
        use crate::delivery::{Actor, HIDE_DESK_ROLE};
        use crate::workspace_control::desk_caller_id;

        const GIB: u64 = 1024 * 1024 * 1024;

        /// `started` with `cap` seats.
        fn seated(root: &Path, cap: u8) -> (Runtime, Receiver<Order>) {
            let (mut runtime, received) = started(root);
            runtime.desk.stored.settings.threads_cap = Some(cap.into());
            (runtime, received)
        }

        /// A new post; its thread.
        fn post(runtime: &mut Runtime, text: &str) -> u64 {
            let sent = call(runtime, json!({"send": {"text": text}})).expect("posted");
            sent["thread"].as_u64().expect("its thread")
        }

        fn reply(runtime: &mut Runtime, thread: u64, text: &str) {
            call(runtime, json!({"send": {"thread": thread, "text": text}})).expect("replied");
        }

        /// The orders to the seats since the last read, in order.
        fn orders(received: &Receiver<Order>) -> Vec<(usize, SeatOrder)> {
            received
                .try_iter()
                .filter_map(|order| match order {
                    Order::Seat(seat, order) => Some((seat, order)),
                    _ => None,
                })
                .collect()
        }

        /// The messages sent since the last read, each with its seat.
        fn sends(received: &Receiver<Order>) -> Vec<(usize, seat::Send)> {
            orders(received)
                .into_iter()
                .filter_map(|(seat, order)| match order {
                    SeatOrder::Send(send) => Some((seat, *send)),
                    _ => None,
                })
                .collect()
        }

        /// The seats told to end their process since the last read.
        fn ended(received: &Receiver<Order>) -> Vec<usize> {
            orders(received)
                .into_iter()
                .filter_map(|(seat, order)| matches!(order, SeatOrder::End).then_some(seat))
                .collect()
        }

        fn report(runtime: &mut Runtime, seat: usize, report: SeatReport) {
            runtime.desk_report(Report::Seat(seat, report));
        }

        /// A hotkey message runs on the pick the small window showed when it
        /// was sent, and its conversation moves there only at that
        /// message's own turn: one sent before the pick changed still goes
        /// to the agent it was sent to, the answer under way is not cut,
        /// the new session carries the conversation and one line says so;
        /// a thread posted in the room keeps the agent it was posted with
        /// (D-10).
        #[test]
        fn a_hotkey_message_runs_on_the_pick_it_was_sent_with_from_its_own_turn() {
            let root = tempfile::tempdir().unwrap();
            let (mut runtime, received) = seated(root.path(), 2);
            let ask = |text: &str| json!({"send": {"text": text, "source": "hotkey"}});
            let room = post(&mut runtime, "방에서");
            let (room_seat, room_send) = sends(&received).pop().expect("the post went");
            opened_in(&mut runtime, room_seat, AdapterId::CLAUDE);
            done(&mut runtime, room_seat, room_send.tag);
            let sent = call(&mut runtime, ask("첫째")).unwrap();
            let hotkey = sent["thread"].as_u64().unwrap();
            let (seat, first) = sends(&received).pop().expect("the first went");
            assert_eq!(first.adapter, AdapterId::CLAUDE);
            opened_in(&mut runtime, seat, AdapterId::CLAUDE);
            call(&mut runtime, ask("둘째")).unwrap();
            // The small window's bar chooses for the conversation itself;
            // nothing of the bot or its room moves.
            assert!(event(
                &mut runtime,
                "desk_select",
                json!({"thread": hotkey, "agent": "codex"})
            ));
            assert_eq!(page(&mut runtime, hotkey)["next"]["agent"], "codex");
            call(&mut runtime, ask("셋째")).unwrap();
            let lines = |runtime: &mut Runtime| -> Vec<Value> {
                page(runtime, hotkey)["items"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .filter(|item| item["kind"] == "profile")
                    .cloned()
                    .collect()
            };
            assert_eq!(
                page(&mut runtime, hotkey)["agent"],
                "claude",
                "nothing moves while they wait"
            );
            assert!(lines(&mut runtime).is_empty());
            assert!(sends(&received).is_empty(), "the answer under way goes on");
            done(&mut runtime, seat, first.tag);
            let (seat, second) = sends(&received).pop().expect("the second went");
            assert_eq!(
                second.adapter,
                AdapterId::CLAUDE,
                "sent before the pick changed"
            );
            assert!(lines(&mut runtime).is_empty());
            done(&mut runtime, seat, second.tag);
            let (seat, third) = sends(&received).pop().expect("the third went");
            assert_eq!(third.adapter, AdapterId::CODEX);
            assert!(third.resume.is_none());
            assert_eq!(
                third.fresh_words(&runtime).as_deref(),
                Some("Operator: 첫째\nOperator: 둘째"),
                "the first prompt carries both earlier turns once, in order"
            );
            assert_eq!(third.text, "셋째");
            // Nothing moves until the new agent's session opened (mission-163).
            assert!(lines(&mut runtime).is_empty());
            assert_eq!(page(&mut runtime, hotkey)["agent"], "claude");
            assert_eq!(page(&mut runtime, hotkey)["switch"]["agent"], "codex");
            opened_in(&mut runtime, seat, AdapterId::CODEX);
            let moved = lines(&mut runtime);
            assert_eq!(moved.len(), 1, "one line says it moved");
            assert_eq!(moved[0]["agent"], "codex");
            assert_eq!(page(&mut runtime, hotkey)["agent"], "codex");
            assert!(page(&mut runtime, hotkey).get("switch").is_none());
            assert_eq!(
                page(&mut runtime, room)["agent"],
                "claude",
                "a room thread keeps its agent"
            );
            assert_eq!(
                runtime.desk.stored.selection.agent,
                Some(AdapterId::CLAUDE),
                "the room box's pick stays"
            );
            // The choice stays: the next message carries it and moves nothing more.
            call(&mut runtime, ask("넷째")).unwrap();
            done(&mut runtime, seat, third.tag);
            let (_, fourth) = sends(&received).pop().expect("the fourth went");
            assert_eq!(fourth.adapter, AdapterId::CODEX);
            assert_eq!(fourth.resume.as_deref(), Some("codex-session"));
            assert_eq!(fourth.text, "넷째");
            assert_eq!(lines(&mut runtime).len(), 1);
        }

        /// Another model or effort of the same agent runs from the turn of
        /// the message sent with it, in the session it has, and that turn
        /// leaves what the bar chose since alone; no model is the agent's
        /// own default, which only a new session starts on; and a model
        /// changed in the conversation's own box in Hide's window runs at
        /// once and is what the bar shows from then.
        #[test]
        fn a_hotkey_message_s_model_and_effort_run_from_its_own_turn_and_leave_a_later_choice() {
            let root = tempfile::tempdir().unwrap();
            let (mut runtime, received) = seated(root.path(), 2);
            let pick = |model: Option<&str>, effort: Option<&str>| json!({"agent": "claude", "model": model, "effort": effort, "profile": null});
            let ask = |text: &str, pick: Value| json!({"send": {"text": text, "source": "hotkey", "pick": pick}});
            let choose = |runtime: &mut Runtime, thread: u64, mut pick: Value| {
                pick["thread"] = json!(thread);
                event(runtime, "desk_select", pick)
            };
            let shown = |runtime: &mut Runtime, thread: u64| {
                let page = page(runtime, thread);
                (
                    page["model"].clone(),
                    page["effort"].clone(),
                    page["next"]["model"].clone(),
                )
            };
            let sent = call(&mut runtime, ask("첫째", pick(Some("one"), None))).unwrap();
            let thread = sent["thread"].as_u64().unwrap();
            let (seat, first) = sends(&received).pop().expect("the first went");
            assert_eq!(first.model.as_deref(), Some("one"));
            opened_in(&mut runtime, seat, AdapterId::CLAUDE);

            // Sent with another model behind the answer under way, then the
            // bar moves on to a third.
            assert!(choose(&mut runtime, thread, pick(Some("two"), None)));
            call(&mut runtime, ask("둘째", pick(Some("two"), None))).unwrap();
            assert!(choose(
                &mut runtime,
                thread,
                pick(Some("three"), Some("high"))
            ));
            assert_eq!(
                shown(&mut runtime, thread),
                (json!("one"), Value::Null, json!("three")),
                "nothing runs on a choice before its message's turn"
            );
            done(&mut runtime, seat, first.tag);
            let (seat, second) = sends(&received).pop().expect("the second went");
            assert_eq!(second.model.as_deref(), Some("two"));
            assert_eq!(second.resume.as_deref(), Some("claude-session"));
            assert_eq!(second.text, "둘째");
            assert_eq!(
                shown(&mut runtime, thread),
                (json!("two"), Value::Null, json!("three")),
                "the later choice stays"
            );

            // The effort alone.
            call(&mut runtime, ask("셋째", pick(Some("two"), Some("high")))).unwrap();
            done(&mut runtime, seat, second.tag);
            let (seat, third) = sends(&received).pop().expect("the third went");
            assert_eq!(
                (third.model.as_deref(), third.effort.as_deref()),
                (Some("two"), Some("high"))
            );

            // Back to the agent's own default.
            call(&mut runtime, ask("넷째", pick(None, None))).unwrap();
            done(&mut runtime, seat, third.tag);
            let (seat, fourth) = sends(&received).pop().expect("the fourth went");
            assert_eq!(
                (fourth.model.as_deref(), fourth.effort.as_deref()),
                (None, None)
            );
            assert!(fourth.resume.is_none(), "a new session starts on it");
            assert_eq!(
                fourth.fresh_words(&runtime).as_deref(),
                Some("Operator: 첫째\nOperator: 둘째\nOperator: 셋째"),
                "returning to the default carries each previous turn once"
            );
            assert_eq!(fourth.text, "넷째");
            opened_in(&mut runtime, seat, AdapterId::CLAUDE);

            // The conversation's own box names no agent.
            assert!(event(
                &mut runtime,
                "desk_select",
                json!({"thread": thread, "model": "five"})
            ));
            assert_eq!(
                shown(&mut runtime, thread),
                (json!("five"), Value::Null, Value::Null),
                "it runs at once, and the bar shows it"
            );
        }

        fn done(runtime: &mut Runtime, seat: usize, tag: u64) {
            report(
                runtime,
                seat,
                SeatReport::TurnEnded {
                    tag,
                    outcome: TurnOutcome::Done,
                },
            );
        }

        fn row(runtime: &Runtime, thread: u64) -> Value {
            rows(runtime)
                .into_iter()
                .find(|row| row["number"] == thread)
                .unwrap_or_else(|| panic!("no row of thread {thread}"))
        }

        /// Threads posted in order, each sent to its own seat and open there;
        /// each with its seat, its grant and its turn's tag.
        fn answering(
            runtime: &mut Runtime,
            received: &Receiver<Order>,
            texts: &[&str],
        ) -> Vec<(u64, usize, u64, u64)> {
            let threads: Vec<u64> = texts.iter().map(|text| post(runtime, text)).collect();
            let sent = sends(received);
            assert_eq!(sent.len(), threads.len(), "each post went at once");
            threads
                .into_iter()
                .zip(sent)
                .map(|(thread, (seat, send))| {
                    assert_eq!(send.thread, thread);
                    let grant = opened_in(runtime, seat, AdapterId::CLAUDE);
                    (thread, seat, grant, send.tag)
                })
                .collect()
        }

        /// B23: under the cap each thread's message goes to a seat of its
        /// own at once, and what each seat's agent writes, interleaved,
        /// lands in its own thread.
        #[test]
        fn each_thread_answers_in_a_seat_of_its_own_at_the_same_time() {
            let root = tempfile::tempdir().unwrap();
            let (mut runtime, received) = seated(root.path(), 8);
            let seats = answering(&mut runtime, &received, &["a", "b", "c"]);
            let used: std::collections::BTreeSet<usize> =
                seats.iter().map(|(_, seat, _, _)| *seat).collect();
            assert_eq!(used.len(), 3, "three seats: {seats:?}");

            for (step, (_, seat, _, tag)) in [1, 0, 2, 1].map(|at| (at, seats[at])) {
                report(
                    &mut runtime,
                    seat,
                    SeatReport::Text {
                        tag,
                        text: format!("{step}"),
                    },
                );
            }
            for (_, seat, _, tag) in &seats {
                done(&mut runtime, *seat, *tag);
            }
            for (at, (thread, ..)) in seats.iter().enumerate() {
                let page = page(&mut runtime, *thread);
                let want = if at == 1 { "11" } else { &format!("{at}") };
                assert_eq!(page["items"][0]["text"], want, "thread {thread}");
                assert_eq!(page["row"]["state"], "done");
            }
        }

        /// What a seat's agent tells of its session's context reaches its
        /// own thread's reply box: the live turn carries it while the turn
        /// runs and the page after, each report replacing the one before;
        /// the other thread shows none, a seat answers for no process but
        /// its own, and a session that could not be resumed starts with none.
        #[test]
        fn a_seat_s_context_usage_reaches_only_its_own_thread() {
            use crate::model::DeskContextUsage;
            use hide_desk::context::Usage;
            let root = tempfile::tempdir().unwrap();
            let (mut runtime, received) = seated(root.path(), 8);
            let seats = answering(&mut runtime, &received, &["a", "b"]);
            let (a, a_seat, a_grant, a_tag) = seats[0];
            let (b, b_seat, _, b_tag) = seats[1];
            let usage = |grant, thread, used| SeatReport::Usage {
                grant,
                thread,
                usage: Usage {
                    used,
                    size: 1_000_000,
                },
            };
            let live = |runtime: &Runtime, thread: u64| {
                let live = runtime.snapshot.desk_live.as_ref()?;
                live.threads.get(&thread)?.context
            };

            report(&mut runtime, a_seat, usage(a_grant, a, 45_000));
            report(&mut runtime, a_seat, usage(a_grant, a, 52_000));
            let told = DeskContextUsage {
                used: 52_000,
                size: 1_000_000,
            };
            assert_eq!(live(&runtime, a), Some(told), "the newest report");
            assert_eq!(live(&runtime, b), None);
            report(&mut runtime, b_seat, usage(a_grant, b, 9));
            assert_eq!(live(&runtime, b), None, "b's seat runs another process");

            done(&mut runtime, a_seat, a_tag);
            done(&mut runtime, b_seat, b_tag);
            assert_eq!(
                page(&mut runtime, a)["context"],
                json!({"used": 52_000, "size": 1_000_000})
            );
            assert_eq!(page(&mut runtime, b).get("context"), None);
            // Told once the turn ended, it moves the row, so a window holding
            // the thread reads its page again.
            let rev = row(&runtime, a)["rev"].as_u64().unwrap();
            report(&mut runtime, a_seat, usage(a_grant, a, 60_000));
            assert!(row(&runtime, a)["rev"].as_u64().unwrap() > rev);
            assert_eq!(page(&mut runtime, a)["context"]["used"], 60_000);

            reply(&mut runtime, a, "again");
            let (seat, send) = sends(&received).pop().expect("a's reply went");
            assert_eq!(seat, a_seat);
            report(
                &mut runtime,
                seat,
                SeatReport::Opened {
                    tag: send.tag,
                    adapter: AdapterId::CLAUDE,
                    session_id: "claude-new-session".into(),
                    resume_failed: true,
                    choices: hide_desk::session::Choices::default(),
                    steers: false,
                    grant: a_grant + 100,
                },
            );
            assert_eq!(page(&mut runtime, a).get("context"), None);
        }

        /// What a thread's session ran with, as its record says (with-hide/hide#3823):
        /// what its records name, from where (a reply proved it or not),
        /// reaches its own page, the one rule a pane's bar shows by; a pick
        /// from the box stands over it, a seat answers for no process but
        /// its own, and the same session opened again in a new process
        /// starts over from that process's record (review round 1, 3).
        #[test]
        fn a_thread_s_bar_shows_what_its_session_ran_with() {
            use super::super::super::tests::session_choice;
            let root = tempfile::tempdir().unwrap();
            let (mut runtime, received) = seated(root.path(), 8);
            let seats = answering(&mut runtime, &received, &["a", "b"]);
            let (a, a_seat, a_grant, a_tag) = seats[0];
            let (b, b_seat, _, b_tag) = seats[1];
            done(&mut runtime, a_seat, a_tag);
            done(&mut runtime, b_seat, b_tag);
            let told = |grant, thread, choice| SeatReport::Choice {
                grant,
                thread,
                choice,
            };

            let rev = row(&runtime, a)["rev"].as_u64().unwrap();
            report(
                &mut runtime,
                a_seat,
                told(
                    a_grant,
                    a,
                    session_choice(
                        json!({"model": "claude-opus-5-5", "effort": "xhigh"}),
                        json!({"model": {"after": true}}),
                    ),
                ),
            );
            assert!(
                row(&runtime, a)["rev"].as_u64().unwrap() > rev,
                "a window reads it again"
            );
            assert_eq!(
                page(&mut runtime, a)["choice"],
                json!({
                    "model": {"value": "claude-opus-5-5", "from": "replied"},
                    "effort": {"value": "xhigh", "from": "recorded"},
                })
            );
            assert_eq!(page(&mut runtime, b).get("choice"), None);
            report(
                &mut runtime,
                b_seat,
                told(
                    a_grant,
                    b,
                    session_choice(json!({"model": "x"}), json!({"model": {"after": true}})),
                ),
            );
            assert_eq!(
                page(&mut runtime, b).get("choice"),
                None,
                "b's seat runs another process"
            );

            assert!(event(
                &mut runtime,
                "desk_select",
                json!({"thread": a, "effort": "high"})
            ));
            assert_eq!(
                page(&mut runtime, a)["choice"],
                json!({
                    "model": {"value": "claude-opus-5-5", "from": "replied"},
                    "effort": {"value": "high", "from": "picked"},
                })
            );

            // The same session opened again in a new process: what the last
            // process read goes, and the new one's first read, which says
            // the model is unknown, leaves the default.
            reply(&mut runtime, a, "again");
            let (seat, send) = sends(&received).pop().expect("a's reply went");
            let grant = a_grant + 100;
            report(
                &mut runtime,
                seat,
                SeatReport::Opened {
                    tag: send.tag,
                    adapter: AdapterId::CLAUDE,
                    session_id: "claude-session".into(),
                    resume_failed: false,
                    choices: hide_desk::session::Choices::default(),
                    steers: false,
                    grant,
                },
            );
            assert_eq!(
                page(&mut runtime, a)["choice"],
                json!({"effort": {"value": "high", "from": "picked"}}),
                "a new process proves nothing yet"
            );
            report(
                &mut runtime,
                seat,
                told(
                    a_grant,
                    a,
                    session_choice(json!({"model": "late"}), json!({"model": {"after": true}})),
                ),
            );
            assert_eq!(
                page(&mut runtime, a)["choice"]["model"],
                Value::Null,
                "the last process's late read is no one's"
            );
            report(
                &mut runtime,
                seat,
                told(
                    grant,
                    a,
                    session_choice(json!({"model": "claude-sonnet-5-5"}), json!({})),
                ),
            );
            assert_eq!(
                page(&mut runtime, a)["choice"]["model"],
                json!({"value": "claude-sonnet-5-5", "from": "recorded"})
            );
        }

        /// B25, B26: past the cap a post waits its place in the seat line
        /// (`대기 중 · n번째`) and starts by itself once a seat goes quiet:
        /// the quiet seat is given up at once, its process ending first.
        #[test]
        fn past_the_cap_a_post_waits_its_place_and_takes_the_first_seat_to_go_quiet() {
            let root = tempfile::tempdir().unwrap();
            let (mut runtime, received) = seated(root.path(), 2);
            let seats = answering(&mut runtime, &received, &["a", "b"]);
            let c = post(&mut runtime, "c");
            let d = post(&mut runtime, "d");
            assert!(sends(&received).is_empty(), "past the cap nothing goes");
            assert_eq!(row(&runtime, c)["state"], "waiting");
            assert_eq!(row(&runtime, c)["wait"], 1);
            assert_eq!(row(&runtime, d)["wait"], 2);
            // The room's reply bar counts its working line from the wait's start.
            assert!(row(&runtime, c)["waiting_since_unix_ms"].as_u64().is_some());

            let (a, seat, _, tag) = seats[0];
            done(&mut runtime, seat, tag);
            let orders = orders(&received);
            let at = |want: &dyn Fn(&SeatOrder) -> bool| {
                orders
                    .iter()
                    .position(|(at, order)| *at == seat && want(order))
            };
            let end = at(&|order| matches!(order, SeatOrder::End)).expect("a's process ends");
            let send = at(&|order| matches!(order, SeatOrder::Send(send) if send.thread == c))
                .expect("c went in a's seat");
            assert!(end < send, "c went before a's process ended");
            assert_eq!(
                row(&runtime, a)["state"],
                "done",
                "a gave its seat up, not stopped"
            );
            assert_eq!(row(&runtime, c)["wait"], Value::Null);
            assert_eq!(row(&runtime, c)["waiting_since_unix_ms"], Value::Null);
            assert_eq!(row(&runtime, d)["wait"], 1);
        }

        /// B27: a seat whose card waits is never given up, and a lowered cap
        /// closes the quiet seat at once and a busy one only after its work.
        #[test]
        fn a_seat_with_a_card_waiting_is_kept_and_a_lowered_cap_closes_after_the_work() {
            let root = tempfile::tempdir().unwrap();
            let (mut runtime, received) = seated(root.path(), 2);
            crate::runtime::desk::tests::ask_permission(&mut runtime);
            let seats = answering(&mut runtime, &received, &["a", "b"]);
            let (a, a_seat, a_grant, a_tag) = seats[0];
            let (_, b_seat, _, b_tag) = seats[1];
            report(
                &mut runtime,
                a_seat,
                permission_with(a_grant, "rm -rf /tmp/x", claude_options()),
            );
            done(&mut runtime, b_seat, b_tag);
            assert_eq!(row(&runtime, a)["state"], "asking");

            // c takes b's quiet seat, never a's with its card.
            let c = post(&mut runtime, "c");
            let sent = sends(&received);
            assert_eq!(sent.len(), 1);
            assert_eq!((sent[0].0, sent[0].1.thread), (b_seat, c));
            let c_tag = sent[0].1.tag;
            opened_in(&mut runtime, b_seat, AdapterId::CLAUDE);

            // Both seats are busy: one seat now, closing after the work.
            assert!(event(
                &mut runtime,
                "desk_settings_set",
                json!({"threads_cap": 1})
            ));
            assert!(ended(&received).is_empty(), "a busy seat closed");
            done(&mut runtime, b_seat, c_tag);
            assert_eq!(ended(&received), [b_seat], "c's seat closes after its work");
            assert_eq!(runtime.desk.seats.of(c), None);
            assert_eq!(row(&runtime, c)["state"], "done");

            // a's card is still there to answer; its turn goes on.
            let card = page(&mut runtime, a)["items"]
                .as_array()
                .unwrap()
                .iter()
                .find(|item| item["kind"] == "approval")
                .expect("a's card")["id"]
                .clone();
            assert!(event(
                &mut runtime,
                "desk_approval",
                json!({"thread": a, "id": card, "option": "allow-once"})
            ));
            done(&mut runtime, a_seat, a_tag);
            assert!(ended(&received).is_empty(), "one seat under a cap of one");
            assert_eq!(runtime.desk.seats.of(a), Some(a_seat));
        }

        /// B28, D-08: past the memory every seat may hold together the seat
        /// that rested longest closes, and its thread loads its session on
        /// its next reply.
        #[test]
        fn past_the_memory_total_the_quietest_seat_closes_and_its_thread_reopens_its_session() {
            let root = tempfile::tempdir().unwrap();
            let (mut runtime, received) = seated(root.path(), 8);
            let seats = answering(&mut runtime, &received, &["a", "b", "c"]);
            for (_, seat, _, tag) in &seats {
                done(&mut runtime, *seat, *tag);
            }
            // b rested longest.
            for ((_, seat, ..), quiet) in seats.iter().zip([3, 1, 2]) {
                runtime.desk.seats.get_mut(*seat).unwrap().quiet_since_ms = quiet;
            }
            orders(&received);
            for (_, seat, grant, _) in &seats {
                report(
                    &mut runtime,
                    *seat,
                    SeatReport::Measured {
                        grant: *grant,
                        rss_bytes: 3 * GIB,
                    },
                );
            }
            let (b, b_seat, ..) = seats[1];
            assert_eq!(ended(&received), [b_seat], "only b's seat, the quietest");
            assert_eq!(
                runtime
                    .desk
                    .seats
                    .rss_total(|n| runtime.desk.threads.exempt(n)),
                6 * GIB
            );
            assert_eq!(runtime.desk.seats.of(b), None);
            assert_eq!(row(&runtime, b)["state"], "done");

            reply(&mut runtime, b, "again");
            let sent = sends(&received);
            assert_eq!(sent.len(), 1);
            assert_eq!(sent[0].1.thread, b);
            assert_eq!(sent[0].1.resume.as_deref(), Some("claude-session"));
        }

        /// D-19: Hide Bot off ends every seat's process and keeps every
        /// thread's waiting messages and place; on starts them again.
        #[test]
        fn turning_hide_bot_off_ends_every_seat_and_on_starts_the_kept_lines_again() {
            let root = tempfile::tempdir().unwrap();
            let (mut runtime, received) = seated(root.path(), 2);
            let seats = answering(&mut runtime, &received, &["a", "b"]);
            let (a, ..) = seats[0];
            reply(&mut runtime, a, "a2");
            let c = post(&mut runtime, "c");
            assert_eq!(row(&runtime, c)["wait"], 1);

            assert!(runtime.set_desk_enabled(false));
            let mut closed = ended(&received);
            closed.sort_unstable();
            assert_eq!(closed, [seats[0].1, seats[1].1]);
            assert_eq!(runtime.desk.seats.occupied(), 0);
            for (_, _, grant, _) in &seats {
                assert!(runtime.desk_grant_thread(*grant).is_none());
            }
            assert_eq!(page(&mut runtime, a)["queued"][0]["text"], "a2");

            assert!(runtime.set_desk_enabled(true));
            let mut went: Vec<(u64, String)> = sends(&received)
                .into_iter()
                .map(|(_, send)| (send.thread, send.text))
                .collect();
            went.sort();
            assert_eq!(went, [(a, "a2".to_owned()), (c, "c".to_owned())]);
        }

        /// B33, B34: ■ in one thread stops only its seat's turn, and one
        /// seat's process dying stops only its thread.
        #[test]
        fn a_stop_and_a_crash_in_one_seat_leave_the_other_seats_turns_running() {
            let root = tempfile::tempdir().unwrap();
            let (mut runtime, received) = seated(root.path(), 8);
            let seats = answering(&mut runtime, &received, &["a", "b", "c"]);
            let (a, a_seat, a_grant, a_tag) = seats[0];
            let (_, b_seat, ..) = seats[1];
            let (c, c_seat, c_grant, c_tag) = seats[2];

            let words = SeatReport::Text {
                tag: seats[1].3,
                text: "begun".into(),
            };
            report(&mut runtime, b_seat, words);
            stop(&mut runtime, Some(seats[1].0));
            let cancelled: Vec<usize> = orders(&received)
                .into_iter()
                .filter_map(|(seat, order)| matches!(order, SeatOrder::Cancel).then_some(seat))
                .collect();
            assert_eq!(cancelled, [b_seat]);

            report(
                &mut runtime,
                a_seat,
                SeatReport::Ended {
                    cause: EndCause::Crashed,
                    detail: None,
                    turn: Some(TurnEnd {
                        tag: a_tag,
                        outcome: TurnOutcome::Ended,
                    }),
                    grant: a_grant,
                },
            );
            assert_eq!(row(&runtime, a)["state"], "stopped");
            assert!(runtime.desk_grant_thread(a_grant).is_none());

            report(
                &mut runtime,
                c_seat,
                SeatReport::Text {
                    tag: c_tag,
                    text: "still here".into(),
                },
            );
            done(&mut runtime, c_seat, c_tag);
            assert_eq!(page(&mut runtime, c)["items"][0]["text"], "still here");
            assert_eq!(row(&runtime, c)["state"], "done");
            assert_eq!(runtime.desk_grant_thread(c_grant), Some(c));
        }

        /// B29, D-06, PRD Hide Bot 2 D-33: `hide:desk:<grant>` acts as the
        /// thread in the seat whose process holds the grant, the parent seat
        /// of what that thread starts, and is refused once another thread
        /// took the seat, once the process ended, and after Hide Bot off; a
        /// grant is never handed out again.
        #[test]
        fn a_seat_s_identity_holds_only_while_its_process_is_open_for_its_thread() {
            let root = tempfile::tempdir().unwrap();
            let (mut runtime, received) = seated(root.path(), 1);
            let node = runtime.node.as_str().to_owned();
            let desk = Actor::hide(HIDE_DESK_ROLE, &node);
            // A command checked again where it applies holds only while its
            // seat holds it too, as the thread sitting in it.
            let refused = |runtime: &Runtime, grant: u64, thread: u64| {
                runtime.desk_authority(&node, grant).err().as_deref() == Some("desk_not_running")
                    && runtime.desk_caller_thread(&desk_caller_id(grant)).is_none()
                    && !runtime.code_owned_authority_current(
                        &desk_caller_id(grant),
                        &Actor::desk_thread(thread, &node),
                    )
            };
            let seats = answering(&mut runtime, &received, &["a"]);
            let (a, seat, a_grant, a_tag) = seats[0];
            assert_eq!(
                runtime.desk_caller_thread(&desk_caller_id(a_grant)),
                Some(a)
            );
            let (_, actor) = runtime.desk_authority(&node, a_grant).expect("a's process");
            assert_eq!(actor, Actor::desk_thread(a, &node));
            assert_eq!(
                actor.pane_id,
                format!("hide:thread:{a}"),
                "the ledger counts under the thread"
            );
            assert!(actor.desk_owned());
            assert!(runtime.desk_authority("another-device", a_grant).is_err());
            assert!(runtime.code_owned_authority_current(&desk_caller_id(a_grant), &actor));
            // Neither Hide Bot's shared identity nor another of Hide's own
            // is the seat's.
            assert!(!runtime.code_owned_authority_current(&desk_caller_id(a_grant), &desk));
            assert!(!runtime.code_owned_authority_current(
                &desk_caller_id(a_grant),
                &Actor::hide(crate::delivery::HIDE_MEMORY_ROLE, &node)
            ));
            // The core's own start of a spawn Hide Bot's queue held acts as
            // the thread's identity itself, with no seat, and as `hide:desk`
            // for one from before threads were parents.
            assert!(runtime.code_owned_authority_current(&actor.pane_id, &actor));
            assert!(runtime.code_owned_authority_current("hide:desk", &desk));
            assert!(refused(&runtime, a_grant + 1_000, a));

            // Another thread takes the seat.
            done(&mut runtime, seat, a_tag);
            let b = post(&mut runtime, "b");
            let send = sends(&received).pop().expect("b went").1;
            assert!(
                refused(&runtime, a_grant, a),
                "a's grant after b took the seat"
            );
            let b_grant = opened_in(&mut runtime, seat, AdapterId::CLAUDE);
            assert_eq!(
                runtime.desk_caller_thread(&desk_caller_id(b_grant)),
                Some(b)
            );

            // The process ends.
            report(
                &mut runtime,
                seat,
                SeatReport::Ended {
                    cause: EndCause::Crashed,
                    detail: None,
                    turn: Some(TurnEnd {
                        tag: send.tag,
                        outcome: TurnOutcome::Ended,
                    }),
                    grant: b_grant,
                },
            );
            assert!(
                refused(&runtime, b_grant, b),
                "b's grant after its process ended"
            );

            // Hide Bot off, then on: the grant stays refused.
            reply(&mut runtime, b, "again");
            let again = opened_in(&mut runtime, seat, AdapterId::CLAUDE);
            assert_eq!(runtime.desk_caller_thread(&desk_caller_id(again)), Some(b));
            assert!(runtime.set_desk_enabled(false));
            assert!(refused(&runtime, again, b), "after Hide Bot off");
            assert!(runtime.set_desk_enabled(true));
            assert!(refused(&runtime, again, b), "after Hide Bot on again");
        }

        /// B29: two seats open at once, each process's spawn is its own
        /// thread's.
        #[test]
        fn each_seat_s_spawn_is_recorded_on_its_own_thread() {
            let root = tempfile::tempdir().unwrap();
            let (mut runtime, received) = seated(root.path(), 2);
            let node = runtime.node.as_str().to_owned();
            let seats = answering(&mut runtime, &received, &["a", "b"]);
            for (thread, _, grant, _) in &seats {
                let branch = format!("from-{thread}");
                let _ = runtime.prepare_delivery(
                    &node,
                    &desk_caller_id(*grant),
                    &crate::desk::desk_context(&node),
                    None,
                    crate::delivery::Command::Agents {
                        command: super::super::super::jobs::tests::spawn_command(&branch, None),
                    },
                );
                assert_eq!(
                    runtime.desk_intent_thread(&format!("intent-{branch}")),
                    Some(*thread)
                );
            }
        }

        /// A report of a turn or a process its seat let go changes nothing:
        /// the late start, open, question, measure and refusal of a process
        /// opened for a turn the seat gave up (Hide Bot off) before the next
        /// thread took the seat. Only the next open's report holds.
        #[test]
        fn a_report_of_a_turn_or_process_its_seat_let_go_changes_nothing() {
            let root = tempfile::tempdir().unwrap();
            let (mut runtime, received) = seated(root.path(), 1);
            let a = post(&mut runtime, "a");
            let (seat, gave_up) = sends(&received).pop().expect("a went");
            assert!(runtime.set_desk_enabled(false));
            assert_eq!(ended(&received), [seat]);
            assert!(runtime.set_desk_enabled(true));
            let b = post(&mut runtime, "b");
            let (_, next) = sends(&received)
                .into_iter()
                .find(|(_, send)| send.thread == b)
                .expect("b took the seat");
            let late = 9_000;
            let before = (
                row(&runtime, a),
                row(&runtime, b),
                runtime.desk.seats.get(seat).unwrap().host.state,
                page(&mut runtime, b),
            );
            report(
                &mut runtime,
                seat,
                SeatReport::Starting { tag: gave_up.tag },
            );
            report(
                &mut runtime,
                seat,
                SeatReport::Opened {
                    tag: gave_up.tag,
                    adapter: AdapterId::CLAUDE,
                    session_id: "a-late".into(),
                    resume_failed: false,
                    choices: hide_desk::session::Choices::default(),
                    steers: false,
                    grant: late,
                },
            );
            report(
                &mut runtime,
                seat,
                permission_with(late, "rm -rf /tmp/x", claude_options()),
            );
            crate::runtime::desk::tests::ask_permission(&mut runtime);
            report(
                &mut runtime,
                seat,
                permission_with(late, "rm -rf /tmp/x", claude_options()),
            );
            report(
                &mut runtime,
                seat,
                SeatReport::Measured {
                    grant: late,
                    rss_bytes: 9 * GIB,
                },
            );
            report(
                &mut runtime,
                seat,
                SeatReport::OpenFailed {
                    adapter: AdapterId::CLAUDE,
                    error: hide_desk::session::OpenError::Login,
                    turn: gave_up.tag,
                },
            );
            assert!(orders(&received).is_empty(), "a late report was answered");
            let held = runtime.desk.seats.get(seat).unwrap();
            assert_eq!((held.grant, held.rss_bytes), (None, None));
            assert_eq!(
                (
                    row(&runtime, a),
                    row(&runtime, b),
                    held.host.state,
                    page(&mut runtime, b)
                ),
                before
            );
            assert!(
                runtime
                    .desk_authority(&runtime.node.to_string(), late)
                    .is_err()
            );

            let grant = opened_in(&mut runtime, seat, AdapterId::CLAUDE);
            assert_eq!(runtime.desk_grant_thread(grant), Some(b));
            assert_eq!(runtime.desk_turn_tag(seat), Some(next.tag));
        }

        /// Answers every message that goes as a signed-out claude-agent-acp
        /// does: its session opens, the prompt is refused for the sign-in
        /// and the process ends, which the worker reports in that order.
        /// Each answer can send more, so it answers until nothing goes, at
        /// most eight rounds; the threads whose message went, in order.
        fn answer_signed_out(runtime: &mut Runtime, received: &Receiver<Order>) -> Vec<u64> {
            let mut went = Vec::new();
            for _ in 0..8 {
                let sent = sends(received);
                if sent.is_empty() {
                    break;
                }
                for (seat, send) in sent {
                    went.push(send.thread);
                    let grant = opened_in(runtime, seat, AdapterId::CLAUDE);
                    report(
                        runtime,
                        seat,
                        SeatReport::OpenFailed {
                            adapter: AdapterId::CLAUDE,
                            error: hide_desk::session::OpenError::Login,
                            turn: send.tag,
                        },
                    );
                    report(
                        runtime,
                        seat,
                        SeatReport::Ended {
                            grant,
                            cause: EndCause::Asked,
                            detail: None,
                            turn: None,
                        },
                    );
                }
            }
            went
        }

        /// How many `notice` items of kind `notice` thread `thread` shows.
        fn notices(runtime: &mut Runtime, thread: u64, notice: &str) -> usize {
            page(runtime, thread)["items"]
                .as_array()
                .expect("items")
                .iter()
                .filter(|item| item["kind"] == "notice" && item["notice"] == notice)
                .count()
        }

        /// mission-130 login-loop (mission-128's verifier, F3): with Claude
        /// signed out, a thread shows the sign-in notice once and waits. A
        /// post in another thread opens a session there, as Claude opens one
        /// signed out and refuses only the prompt, and that frees no thread
        /// the sign-in held; once a turn of Claude is answered, each held
        /// thread's message goes once.
        #[test]
        fn a_signed_out_thread_shows_the_sign_in_notice_once_until_a_turn_is_answered() {
            let root = tempfile::tempdir().unwrap();
            let (mut runtime, received) = seated(root.path(), 8);
            let first = post(&mut runtime, "first");
            assert_eq!(answer_signed_out(&mut runtime, &received), vec![first]);
            assert_eq!(notices(&mut runtime, first, "login_needed"), 1);

            let second = post(&mut runtime, "second");
            assert_eq!(
                answer_signed_out(&mut runtime, &received),
                vec![second],
                "only the new post went"
            );
            for thread in [first, second] {
                assert_eq!(
                    notices(&mut runtime, thread, "login_needed"),
                    1,
                    "thread {thread}"
                );
                assert_eq!(notices(&mut runtime, thread, "resume_failed"), 0);
                assert_eq!(row(&runtime, thread)["state"], "asking");
            }

            // The operator signs in and posts again: that answered turn says
            // Claude is signed in, and each held message goes once.
            let third = post(&mut runtime, "third");
            let (seat, send) = sends(&received).pop().expect("the new post went");
            assert_eq!(send.thread, third);
            opened_in(&mut runtime, seat, AdapterId::CLAUDE);
            assert!(sends(&received).is_empty(), "an open proves no sign-in");
            done(&mut runtime, seat, send.tag);
            let mut went: Vec<u64> = sends(&received)
                .into_iter()
                .map(|(_, send)| send.thread)
                .collect();
            went.sort_unstable();
            assert_eq!(went, vec![first, second]);
        }

        /// A post to `agent` whose sign-in the agent refuses: at the open
        /// (`opens` false, as codex-acp logged out refuses `session/new`) or
        /// at the prompt after its session opened (as claude-agent-acp does);
        /// its thread.
        fn refused_for_the_sign_in(
            runtime: &mut Runtime,
            received: &Receiver<Order>,
            agent: AdapterId,
            opens: bool,
        ) -> u64 {
            // Whether it changed the box's agent: not for the one chosen.
            event(runtime, "desk_select", json!({"agent": agent.as_str()}));
            let thread = post(runtime, "hello");
            let (seat, send) = sends(received).pop().expect("the post went");
            assert_eq!((send.thread, send.adapter), (thread, agent));
            let grant = opens.then(|| opened_in(runtime, seat, agent));
            report(
                runtime,
                seat,
                SeatReport::OpenFailed {
                    adapter: agent,
                    error: hide_desk::session::OpenError::Login,
                    turn: send.tag,
                },
            );
            if let Some(grant) = grant {
                report(
                    runtime,
                    seat,
                    SeatReport::Ended {
                        grant,
                        cause: EndCause::Asked,
                        detail: None,
                        turn: None,
                    },
                );
            }
            thread
        }

        /// A post to `agent` that the agent answers; the threads whose
        /// message went once the answer came.
        fn answered(
            runtime: &mut Runtime,
            received: &Receiver<Order>,
            agent: AdapterId,
        ) -> Vec<u64> {
            // Whether it changed the box's agent: not for the one chosen.
            event(runtime, "desk_select", json!({"agent": agent.as_str()}));
            let thread = post(runtime, "hello");
            let (seat, send) = sends(received).pop().expect("the post went");
            assert_eq!((send.thread, send.adapter), (thread, agent));
            opened_in(runtime, seat, agent);
            done(runtime, seat, send.tag);
            let mut went: Vec<u64> = sends(received)
                .into_iter()
                .map(|(_, send)| send.thread)
                .collect();
            went.sort_unstable();
            went
        }

        /// mission-130 login-loop, c2: every agent a bot runs on holds and
        /// frees its threads by the one path, whether it refuses the open or
        /// opens and refuses the prompt: each refused thread shows the
        /// sign-in notice once and waits, the agent reads signed out, and
        /// neither another of its threads opening nor another agent's
        /// answered turn frees them; a message turn of the agent itself
        /// answered sends each one's message once.
        #[test]
        fn every_bot_agent_s_sign_in_holds_its_threads_until_a_turn_of_it_is_answered() {
            for agent in AdapterId::all() {
                let other = AdapterId::all()
                    .find(|other| *other != agent)
                    .expect("a second agent");
                let root = tempfile::tempdir().unwrap();
                let (mut runtime, received) = seated(root.path(), 8);
                let at_open = refused_for_the_sign_in(&mut runtime, &received, agent, false);
                let at_prompt = refused_for_the_sign_in(&mut runtime, &received, agent, true);
                assert!(sends(&received).is_empty(), "{agent:?}: nothing went again");
                for thread in [at_open, at_prompt] {
                    assert_eq!(
                        notices(&mut runtime, thread, "login_needed"),
                        1,
                        "{agent:?}, thread {thread}"
                    );
                    assert_eq!(row(&runtime, thread)["state"], "asking");
                    assert_eq!(row(&runtime, thread)["blocked"], "signed_out", "{agent:?}");
                }

                assert!(
                    answered(&mut runtime, &received, other).is_empty(),
                    "{agent:?}: {other:?}'s answer freed a thread"
                );
                assert_eq!(
                    answered(&mut runtime, &received, agent),
                    vec![at_open, at_prompt],
                    "{agent:?}"
                );
                assert_eq!(row(&runtime, at_open)["blocked"], Value::Null, "{agent:?}");
            }
        }
    }
}
