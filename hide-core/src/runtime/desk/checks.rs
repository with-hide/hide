//! What waits on the operator over a bot's main box (`확인할 것`,
//! docs/ui-behavior/hide-bot/waiting.md): its main conversation's questions, its
//! threads', a thread that stopped and an automation that stopped, in one
//! list the desktop and the phone draw alike.
//!
//! The list also rides with each message to the main conversation, so its
//! bot knows what stands when the operator types an answer there, and
//! `hide thread answer` passes those words on. What Hide AI read as a
//! question in a thread's reply is a guess, which the operator judged once
//! they read that reply, so it leaves the list then and stays in its thread.
//! The words passed on are the
//! operator's own, read here from the message the bot answers: a bot names a
//! question, never an answer.

use std::collections::{BTreeMap, HashMap};
use std::fmt::Write as _;

use serde_json::{Value, json};

use super::threads::{Facts, ask_id, ask_of, shown_title};
use crate::desk::thread_store::{ThreadAsk, ThreadLine, ThreadStopped, quote_words};
use crate::model::{
    DeskAnswerWay, DeskAttachment, DeskCheck, DeskCheckKind, DeskItem, DeskLimit, DeskMention,
    DeskReplyState, DeskThreadAsk, DeskThreadAskKind, DeskThreadAskedIn, DeskThreadOpenedBy,
    DeskThreadOpener, DeskThreadSend,
};
use crate::product_analytics::ActiveSurface;
use crate::runtime::Runtime;
use crate::workspace_control::Caller;

/// The most questions one message names to the main bot, the oldest first;
/// the rest are counted.
const GIVEN: usize = 12;

/// The operator's words of one message the turn under way answers.
struct TurnWords {
    item: u64,
    text: String,
    mentions: Vec<DeskMention>,
    files: Vec<DeskAttachment>,
}

impl Runtime {
    /// Every bot's list, the oldest first; none while Hide Bot is off.
    pub(super) fn desk_checks(
        &self,
        facts: &BTreeMap<u64, Facts>,
    ) -> HashMap<String, Vec<DeskCheck>> {
        let mut checks: HashMap<String, Vec<DeskCheck>> = HashMap::new();
        if !self.desk.stored.settings.enabled {
            return checks;
        }
        let none = Facts::default();
        let fact = |number: u64| facts.get(&number).unwrap_or(&none);
        for line in self.desk.threads.listed() {
            if self.desk.bots.leaving(line.bot.as_deref()) {
                continue;
            }
            // What puts up no 내 차례 line asks nothing (`Facts::asks`).
            if !fact(line.number).asks && line.stop_since().is_none() {
                continue;
            }
            checks
                .entry(self.desk.bots.owner(line.bot.as_deref()).to_owned())
                .or_default()
                .extend(self.desk_thread_checks(line, facts));
        }
        for (bot, check) in self.desk_automation_stops() {
            if self.desk.bots.live(Some(&bot)).is_ok() {
                checks.entry(bot).or_default().push(check);
            }
        }
        for list in checks.values_mut() {
            list.sort_by_key(|check| (check.since_unix_ms, ask_of(&check.id), check.id.clone()));
        }
        checks
    }

    /// What stands over the main box from thread `line`, its guest's
    /// included.
    fn desk_thread_checks(
        &self,
        line: &ThreadLine,
        facts: &BTreeMap<u64, Facts>,
    ) -> Vec<DeskCheck> {
        let standing = |line: &ThreadLine| {
            let facts = facts.get(&line.number).copied().unwrap_or_default();
            let mut checks = self.desk_line_checks(line, &facts);
            checks.retain(|check| !guess_read(line, check));
            checks
        };
        let mut checks = standing(line);
        // A guest's card stands on its own seat's line, under the thread
        // it takes part in (PRD bot-to-bot-talk 5).
        if let Some(seat) = line
            .guest
            .as_ref()
            .and_then(|guest| self.desk.threads.line(guest.line))
        {
            let title = shown_title(line, self.agent_summary());
            checks.extend(standing(seat).into_iter().map(|check| DeskCheck {
                title: title.clone(),
                asker: seat.lead.clone(),
                ..check
            }));
        }
        checks
    }

    /// `hide thread mark-read` (with-hide/hide#4407): work thread `thread`
    /// leaves 읽을 것 with its replies so far and its missions' ends, as the
    /// window's `읽음으로 표시` takes it out, but nothing says the operator
    /// read them, so a question Hide AI reads in one later still calls. One
    /// that waits on the operator, or whose agent still answers, is refused.
    /// A bot's seat clears its own work from its main conversation, as it
    /// stops it; a room's own conversation is the operator's alone, since the
    /// results its threads no longer show are told there.
    pub(crate) fn desk_thread_mark_read(
        &mut self,
        device: &str,
        caller: &str,
        thread: u64,
    ) -> Result<(Value, Option<crate::latest_file::Written>), String> {
        if self.desk.threads.unreadable() {
            return Err("desk_threads_unreadable".into());
        }
        let line = self
            .desk
            .threads
            .line(thread)
            .filter(|line| line.listed() && !self.desk.bots.leaving(line.bot.as_deref()))
            .ok_or("thread_not_found")?;
        if line.lasting() {
            return Err("desk_thread_room".into());
        }
        if let Caller::Desk { .. } = Caller::parse(caller) {
            let (_, turn) = self.work_turn(device, caller)?;
            self.own_work(turn.thread, thread)?;
        }
        let facts = self.desk_all_thread_facts();
        let stopped = self.desk_automation_stops();
        if !self.desk_thread_checks(line, &facts).is_empty()
            || stopped
                .iter()
                .any(|(_, check)| check.thread == Some(thread))
        {
            return Err("desk_thread_asks".into());
        }
        if facts.get(&thread).is_some_and(|facts| facts.turn) {
            return Err("desk_thread_working".into());
        }
        let line = self
            .desk
            .threads
            .line_mut(thread)
            .ok_or("thread_not_found")?;
        let ends = line.read_mission_ends();
        if line.clear_unread() || ends {
            crate::diagnostic!(json!({
                "component": "desk", "kind": "desk.thread_marked_read",
                "thread": thread, "through": line.run_read, "caller": caller,
            }));
            self.desk.threads.line_changed(thread);
            self.compose_desk_threads();
        }
        // Asked again after a lost answer, it still waits for the first save.
        Ok((
            json!({"thread": thread}),
            self.desk.threads.save_index_written(),
        ))
    }

    /// What thread `line` holds for the operator, read or not, each once:
    /// the same picks its 내 차례 line chooses one of
    /// ([`Runtime::desk_thread_ask`]).
    pub(super) fn desk_line_checks(&self, line: &ThreadLine, facts: &Facts) -> Vec<DeskCheck> {
        let mut checks: Vec<DeskCheck> = line
            .open_asks()
            .map(|own| self.desk_own_check(line, facts, own))
            .collect();
        let own = !checks.is_empty();
        let of = |ask: DeskThreadAsk, folds: bool| self.desk_check_of(line, ask, folds);
        checks.extend(
            self.desk_thread_approval(line, facts)
                .map(|ask| of(ask, false)),
        );
        checks.extend(
            self.desk_thread_blocked_ask(line, facts)
                .map(|ask| of(ask, false)),
        );
        let missions = self.desk_thread_mission_asks(line);
        let conducts = !missions.is_empty();
        for (since, kind) in missions {
            let ask = self.desk_thread_ask_line(line, facts, since, since, kind);
            checks.push(DeskCheck {
                // Two missions of one thread may ask in one moment.
                id: match &ask.ask {
                    DeskThreadAskKind::Mission { mission, .. } => format!("{}:{mission}", ask.id),
                    _ => ask.id.clone(),
                },
                ..of(ask, false)
            });
        }
        if let Some(call) = self
            .desk_session_call(line, facts)
            .filter(|call| call.now || !own)
        {
            let kind = self.desk_session_call_kind(call.of);
            let ask = self.desk_thread_ask_line(line, facts, call.since_ms, call.since_ms, kind);
            checks.push(of(ask, true));
        }
        if !own
            && let Some((held, _)) = self.desk_thread_held_question(line, facts)
            // What Hide AI reads in the words that tell of its mission's
            // question is that question, which only the mission's card takes
            // an answer to.
            && !(conducts && matches!(held.ask, DeskThreadAskKind::Question { .. }))
            && !checks.iter().any(|check| check.id == held.id)
        {
            checks.push(of(held, true));
        }
        if let Some(since) = line.stop_since()
            && !line.folds(since)
            && self.automation_stopped_at(line.number).is_none()
        {
            let ask = self.desk_thread_ask_line(
                line,
                facts,
                since,
                since,
                DeskThreadAskKind::Bot {
                    line: String::new(),
                },
            );
            checks.push(DeskCheck {
                what: DeskCheckKind::Stopped {
                    limit: self.desk_line_limit(line),
                },
                ..of(ask, true)
            });
        }
        checks
    }

    /// The usage limit thread `line` is stopped at, as every screen draws it.
    pub(super) fn desk_line_limit(&self, line: &ThreadLine) -> Option<DeskLimit> {
        line.stopped_limit().map(|limit| DeskLimit {
            fixed: self.automation_owns_thread(line.number),
            ..limit
        })
    }

    /// Question card `own` of thread `line`.
    fn desk_own_check(&self, line: &ThreadLine, facts: &Facts, own: &ThreadAsk) -> DeskCheck {
        let kind = DeskThreadAskKind::Bot { line: own.line() };
        let ask = self.desk_thread_ask_line(line, facts, own.item, own.at_ms, kind);
        DeskCheck {
            what: DeskCheckKind::Question {
                question: own.question.clone(),
                choices: own.choices.clone(),
                item: Some(own.item),
                writes: takes_words(own),
                more: ask.more,
            },
            // Its agent waits on it, stopped, and it is a permission.
            ..self.desk_check_of(line, ask, own.screen.is_none())
        }
    }

    /// `ask` of thread `line` as the list holds it.
    fn desk_check_of(&self, line: &ThreadLine, ask: DeskThreadAsk, folds: bool) -> DeskCheck {
        let what = match ask.ask {
            DeskThreadAskKind::Approval { card } => DeskCheckKind::Approval { card },
            DeskThreadAskKind::Question { line } => DeskCheckKind::Question {
                question: line,
                choices: Vec::new(),
                item: None,
                writes: true,
                more: false,
            },
            DeskThreadAskKind::Bot { line } => DeskCheckKind::Blocked { line },
            DeskThreadAskKind::Session {
                name,
                pane_id,
                line,
                subject,
                asks,
            } => DeskCheckKind::Session {
                name,
                pane_id,
                line,
                subject,
                asks,
            },
            DeskThreadAskKind::Mission {
                mission,
                title,
                line,
            } => DeskCheckKind::Mission {
                mission,
                title,
                line,
            },
        };
        DeskCheck {
            id: ask.id,
            thread: Some(ask.thread),
            in_thread: ask.in_thread,
            // The main conversation is the bot's own.
            title: match line.is_conversation() {
                true => self
                    .desk_bot_name(self.desk.bots.owner(line.bot.as_deref()))
                    .unwrap_or_default(),
                false => ask.title,
            },
            since_unix_ms: ask.since_unix_ms,
            what,
            folds,
            automation: self.automation_owns_thread(line.number),
            asker: ask.asker,
            device_bot: ask.device_bot,
            lost: ask.lost,
        }
    }

    /// The bot automations stopped for a person, with their bots. One with a
    /// thread is put away as that thread's questions are; one stopped before
    /// it had a thread stands until it is on again.
    pub(super) fn desk_automation_stops(&self) -> Vec<(String, DeskCheck)> {
        self.automation_stops()
            .into_iter()
            .filter(|(_, automation, pause)| {
                automation
                    .bot_run
                    .thread
                    .and_then(|thread| self.desk.threads.line(thread))
                    .is_none_or(|line| !line.folds(pause.at_unix_ms))
            })
            .map(|(bot, automation, pause)| {
                let thread = automation
                    .bot_run
                    .thread
                    .filter(|thread| self.desk.threads.line(*thread).is_some());
                let check = DeskCheck {
                    id: match thread {
                        Some(thread) => ask_id(thread, pause.at_unix_ms),
                        None => format!("automation:{}:{}", automation.id, pause.at_unix_ms),
                    },
                    thread,
                    in_thread: None,
                    title: automation.name.clone(),
                    since_unix_ms: pause.at_unix_ms,
                    what: DeskCheckKind::AutomationStopped {
                        id: automation.id.clone(),
                        reason: pause.reason,
                        note: (pause.reason == crate::automations::PauseReason::Unchecked)
                            .then(|| automation.bot_run.outcomes.last.as_ref()?.note.clone())
                            .flatten(),
                    },
                    folds: thread.is_some(),
                    automation: true,
                    asker: None,
                    device_bot: None,
                    lost: None,
                };
                (bot, check)
            })
            .collect()
    }

    /// Bot `bot`'s list now.
    fn desk_bot_checks(&self, bot: &str) -> Vec<DeskCheck> {
        self.desk_checks(&self.desk_all_thread_facts())
            .remove(bot)
            .unwrap_or_default()
    }

    /// `sent`, the next message of main conversation `room`, with what
    /// stands over its box ahead of it. `said` is the message when its words
    /// may answer one of them ([`takes_checks`]).
    pub(super) fn desk_with_checks(&self, room: u64, sent: String, said: Option<u64>) -> String {
        let Some(line) = self.desk.threads.line(room) else {
            return sent;
        };
        let bot = self.desk.bots.owner(line.bot.as_deref());
        let checks = self.desk_bot_checks(bot);
        match given(&checks, room, said) {
            Some(block) => format!("{block}\n{sent}"),
            None => sent,
        }
    }

    /// `hide thread answer` from a bot's main conversation: the operator's
    /// words of the message it answers now, `said` when it names one, go to
    /// question `item` of thread `thread` as their own answer, once. A command run again after a lost
    /// answer finds what the first one did.
    pub(crate) fn desk_thread_answer(
        &mut self,
        device: &str,
        caller: &str,
        (thread, item, said): (u64, u64, Option<u64>),
    ) -> Result<(Value, Option<crate::latest_file::Written>), String> {
        let Caller::Desk { grant } = Caller::parse(caller) else {
            return Err("desk_answer_not_bot".into());
        };
        if self.node != device || !self.desk_grant_live(grant) {
            return Err("desk_not_running".into());
        }
        let room = self.desk_grant_thread(grant).ok_or("desk_not_running")?;
        let bot = self
            .desk
            .threads
            .line(room)
            .filter(|line| line.is_conversation())
            .map(|line| self.desk.bots.owner(line.bot.as_deref()).to_owned())
            .ok_or("desk_conversation_only")?;
        let words = self
            .desk_turn_words(room, said)
            .ok_or("desk_answer_no_words")?;
        let mut answer = json!({"thread": thread, "item": item});
        // Whom the bot asked it for, who got no answer of their own.
        let asked_for = self.desk_relayed_by(thread, item);
        if !asked_for.is_empty() {
            answer["asked_for"] = json!(asked_for);
        }
        // The turn that asks has the words already: its own card keeps them.
        if thread == room {
            if self.desk_answered_with(room, item) == Some(words.item) {
                return Ok((answer, None));
            }
            self.desk_check_takes_words(&bot, room, item)?;
            let author = DeskThreadOpener::default();
            self.desk_answer_ask(
                room,
                &words.text,
                words.item,
                (item, Some(DeskAnswerWay::Direct), true),
                None,
                author,
            );
            let written = self.desk.threads.changed_written(room);
            self.desk_changed();
            return Ok((answer, written));
        }
        let mut send = DeskThreadSend {
            thread: Some(thread),
            text: words.text,
            mentions: words.mentions,
            files: words.files,
            intent: Some(format!("answer:{room}:{}:{item}", words.item)),
            way: Some(DeskAnswerWay::Direct),
            from_conversation: true,
            ..DeskThreadSend::default()
        };
        if self.desk_sent_before(&send).is_none() {
            send.ask = self.desk_check_takes_words(&bot, thread, item)?;
            self.desk_thread_send(send, None)?;
        }
        let written = self.desk.threads.changed_written(thread);
        crate::diagnostic!(json!({
            "component": "desk", "kind": "desk.answer_passed",
            "conversation": room, "message": words.item, "thread": thread, "item": item,
        }));
        Ok((answer, written))
    }

    /// Whether question `item` of thread `thread` stands on bot `bot`'s list
    /// and the operator's words answer it, and its card when it has one. One
    /// that left the list as they read its thread, after the message that
    /// brought its name, still takes the words of that message.
    fn desk_check_takes_words(
        &self,
        bot: &str,
        thread: u64,
        item: u64,
    ) -> Result<Option<u64>, &'static str> {
        // A mission's question has its mission after the same name.
        let id = ask_id(thread, item);
        let named = |check: &DeskCheck| {
            let rest = check.id.strip_prefix(&id);
            rest.is_some_and(|rest| rest.is_empty() || rest.starts_with(':'))
        };
        let read = || {
            let line = self.desk.threads.line(thread)?;
            let owner = self.desk.bots.owner(line.bot.as_deref());
            let held = (line.listed() && owner == bot)
                .then(|| self.desk_line_checks(line, &self.desk_thread_facts_of(thread)))?;
            held.into_iter()
                .find(|check| named(check) && guess_read(line, check))
        };
        let check = self
            .desk_bot_checks(bot)
            .into_iter()
            .find(named)
            .or_else(read)
            .ok_or("desk_ask_not_waiting")?;
        match check.what {
            DeskCheckKind::Question {
                writes: true, item, ..
            } => Ok(item),
            // The thread's bot passes the words on to the session, as when
            // they are typed in the thread.
            DeskCheckKind::Session { ref subject, .. } if words_end(subject.as_ref()) => Ok(None),
            _ => Err("desk_answer_on_card"),
        }
    }

    /// The message of conversation `room` whose words answered card `item`.
    fn desk_answered_with(&self, room: u64, item: u64) -> Option<u64> {
        let body = self.desk.threads.body(room)?;
        body.conversation.items.iter().find_map(|one| match one {
            DeskItem::Ask {
                id,
                answer: Some(answer),
                ..
            } if *id == item => Some(answer.message),
            _ => None,
        })
    }

    /// What the operator said in message `said` of the turn conversation
    /// `room` runs now, else in the newest it was given: one message, so
    /// what they asked beside it goes to no thread as its answer. None for
    /// a turn a result, a letter or the agent itself began, and for a
    /// message that is a card's answer already ([`takes_checks`]).
    fn desk_turn_words(&self, room: u64, said: Option<u64>) -> Option<TurnWords> {
        let seat = self.desk.seats.get(self.desk.seats.of(room)?)?;
        let turn = seat.turn.as_ref().filter(|turn| turn.thread == room)?;
        let items = &self.desk.threads.body(room)?.conversation.items;
        let began = turn.message.map(|message| {
            let kept = turn.kept.message.as_ref();
            (message, kept.and_then(|kept| kept.to_agent.as_ref()))
        });
        let delivered = turn
            .delivered
            .iter()
            .map(|one| (one.message, one.to_agent.as_ref()));
        let taken: Vec<_> = began.into_iter().chain(delivered).collect();
        taken
            .into_iter()
            .rev()
            .filter(|(message, _)| said.is_none_or(|said| said == *message))
            .find_map(|(message, to_agent)| {
                let item = items.iter().find(|item| item.id() == message)?;
                let DeskItem::User {
                    text,
                    mentions,
                    attachments,
                    author,
                    ..
                } = item
                else {
                    return None;
                };
                takes_checks(author, to_agent.map(String::as_str)).then(|| TurnWords {
                    item: message,
                    // A quote ahead of the words names a message of this
                    // conversation, which another thread does not have.
                    text: quote_words(text).to_owned(),
                    mentions: mentions.clone(),
                    files: attachments.clone(),
                })
            })
    }

    /// `다시 시도` on thread `thread`, wherever it is pressed: its last
    /// message goes again with its files, an automation's run runs again as
    /// a run by hand, and a thread whose process ended goes on with what
    /// waits. The message goes as whoever wrote it, worded to its agent as
    /// it was: the operator's stands in the thread once more, and another
    /// bot's or a connection's is handed again where it stands, never as
    /// words the operator said. One a process ended under goes ahead of what
    /// waits, and one it had answered before does not go again: only what
    /// waits goes on. The thread. A press that names a stop
    /// (`since`) sent again after it went changes nothing.
    pub(super) fn desk_thread_retry(
        &mut self,
        thread: u64,
        since: Option<u64>,
        surface: Option<ActiveSurface>,
    ) -> Result<u64, String> {
        let line = self.desk.threads.line(thread).ok_or("thread_not_found")?;
        if self.desk.bots.leaving(line.bot.as_deref()) {
            return Err("thread_not_found".into());
        }
        let runs = self.desk.seats.of(thread).is_some_and(|seat| {
            let seat = self.desk.seats.get(seat);
            seat.is_some_and(|seat| seat.turn.is_some())
        });
        // A thread at work was started again already.
        if runs || since.is_some() && line.stop_since() != since {
            return Ok(thread);
        }
        let lead = line
            .lead
            .clone()
            .filter(|lead| crate::desk::thread_store::away::is_away(lead));
        let own = self.desk.bots.owner(line.seat_bot());
        let body = self.desk.threads.body(thread).ok_or("thread_not_found")?;
        let stopped = line.stopped == Some(ThreadStopped::Process);
        let items = &body.conversation.items;
        // A post that went straight into a thread of its own (⌘↵) stands in
        // the main conversation and is not its to answer.
        let apart = |item: u64| {
            line.is_conversation()
                && self.desk.threads.lines().any(|one| {
                    one.origin.as_ref().is_some_and(|origin| {
                        (origin.conversation, origin.item) == (thread, item)
                            && origin.opened_by == DeskThreadOpenedBy::Operator
                            && origin.asked_in == DeskThreadAskedIn::Conversation
                    })
                })
        };
        let last = items.iter().rev().find_map(|item| {
            let DeskItem::User {
                id,
                text,
                mentions,
                author,
                spoken,
                call,
                ..
            } = item
            else {
                return None;
            };
            // A call its own bot made in the turn that failed is no message
            // to it.
            if call.as_ref().is_some_and(|call| call.to != own) || apart(*id) {
                return None;
            }
            Some((
                Some(*id),
                (text.clone(), mentions.clone()),
                author.clone(),
                *spoken,
                call.clone(),
            ))
        });
        let (item, (text, mentions), author, spoken, called) = last.unwrap_or_else(|| {
            let words = (body.head.text.clone(), body.head.mentions.clone());
            (None, words, line.opener.clone(), false, None)
        });
        let again = item.unwrap_or(body.head.item);
        let mut since_it = items.iter().rev().take_while(|one| Some(one.id()) != item);
        let answered = since_it.any(|one| {
            matches!(
                one,
                DeskItem::Reply {
                    state: DeskReplyState::Done,
                    ..
                }
            )
        });
        // Answered, the message is not what the stop cut: what waits goes on,
        // and the results that turn was telling are told again.
        if answered && (stopped || line.stopped == Some(ThreadStopped::Failed)) {
            self.desk_restart(Some(thread));
            if let Some(body) = self.desk.threads.body_mut(thread) {
                for receipt in &mut body.conversation.results {
                    receipt.attempted = false;
                }
            }
            self.desk_changed();
            return Ok(thread);
        }
        if let DeskThreadOpener::Automation { id, .. } = &author {
            self.automation_run_again(id)?;
            self.desk_changed();
            return Ok(thread);
        }
        let send = DeskThreadSend {
            thread: Some(thread),
            text,
            mentions,
            again: Some(again),
            intent: since.map(|since| format!("retry:{since}")),
            author,
            spoken,
            ..DeskThreadSend::default()
        };
        if self.desk_sent_before(&send).is_some() {
            return Ok(thread);
        }
        // Another's words are never put in the thread a second time.
        let stands = item.filter(|_| !send.author.is_operator());
        match (lead, stands) {
            (Some(lead), Some(item)) => self.desk_away_hand(thread, &lead, item)?,
            (Some(_), None) => {
                self.desk_thread_send(send, surface)?;
            }
            (None, _) => {
                let command = send.author.is_operator() && self.desk_is_command(thread, &send.text);
                let prompt = match item {
                    _ if command => None,
                    Some(item) => self.desk_worded_again(thread, item),
                    None => Some(send.text.clone()),
                };
                // The operator's own words start the thread's talk anew, as when
                // they were first sent; an answer goes on in the one it is of.
                let anew = send.author.is_operator()
                    && prompt.as_ref().is_none_or(|prompt| *prompt == send.text);
                let answering = super::Answering {
                    ask: None,
                    way: None,
                    surface,
                    author: send.author,
                    intent: send.intent,
                    context: None,
                    pick: None,
                    spoken: send.spoken,
                    call: called,
                    prompt,
                    placed: stands,
                };
                let (text, mentions) = (&send.text, send.mentions);
                let sent =
                    self.desk_thread_reply(thread, text, mentions, vec![], Some(again), answering)?;
                if let Some(body) = self.desk.threads.body_mut(thread)
                    && let Some(at) = body.queued.iter().position(|one| one.id == sent)
                {
                    let first = body.queued.remove(at);
                    body.queued.insert(0, first);
                }
                if anew {
                    self.desk_talk_spoke(thread, sent, false);
                }
            }
        }
        self.desk_changed();
        Ok(thread)
    }

    /// Whether `text` runs as a command of the agent thread `thread` goes to
    /// next, which only its own words start.
    fn desk_is_command(&self, thread: u64, text: &str) -> bool {
        let line = self.desk.threads.line(thread);
        let agent = line.and_then(|line| line.runs_next().0);
        agent
            .or(self.desk.stored.selection.agent)
            .is_some_and(|agent| {
                hide_desk::commands::kind(agent, self.agent_commands_of(agent), text)
                    != hide_desk::commands::Kind::Message
            })
    }
}

/// Whether `check` of thread `line` is a question Hide AI read in a reply the
/// operator has read in the thread: no card asks it (`item`).
fn guess_read(line: &ThreadLine, check: &DeskCheck) -> bool {
    matches!(check.what, DeskCheckKind::Question { item: None, .. })
        && ask_of(&check.id).is_some_and(|(_, reply)| line.operator_read(reply))
}

/// Whether a message to a main conversation may answer what stands over its
/// box: the operator's own words, unless they are a card's answer already,
/// which its agent reads worded (`to_agent`) and which is never another's.
pub(super) fn takes_checks(author: &DeskThreadOpener, to_agent: Option<&str>) -> bool {
    author.is_plain_operator() && to_agent.is_none()
}

/// Whether the operator's own words answer card `own`, whose choices are
/// otherwise Hide's own to act on.
fn takes_words(own: &ThreadAsk) -> bool {
    own.screen.is_none() && own.call.is_none() && own.lost.is_none()
}

/// Whether words end what a session waits on: not a screen only a person
/// ends, a sign-in or a permission.
fn words_end(subject: Option<&crate::model::AskSubject>) -> bool {
    !matches!(subject, Some(crate::model::AskSubject::Screen { .. }))
}

/// The block a message to main conversation `room` carries for `checks`;
/// none with nothing standing. The bot passes the operator's words on by a
/// question's name, `#<thread>:<item>`, so what takes no words has none.
/// With them comes the message's own number, by which Hide takes the words
/// of that one, whatever else the turn is given.
fn given(checks: &[DeskCheck], room: u64, said: Option<u64>) -> Option<String> {
    if checks.is_empty() {
        return None;
    }
    let mut text = String::from(
        "<hide-open-questions>\n\
         These wait on the operator, read or not, over their message box. ",
    );
    text.push_str(if said.is_some() {
        "Their message below may answer one of them. When it does, run `hide thread answer '<its name>'` \
         before you reply, once for each question it answers: Hide passes on their own words, so never \
         pass them on yourself. When it is about something else, run nothing: they go on waiting. \
         When you cannot tell which one they mean, run nothing and ask them which. \
         One with no name takes no words: tell them to press it over their message box."
    } else {
        "Do not ask them again. When a result below asks what a question of yours here already asks, \
         run `hide thread ask '<its name>' --thread <n>` with that result's thread: it stays one \
         question, and its answer is for both. When the results of several threads ask one thing \
         between them, even one listed here, ask it once on a card put up with no --thread and run \
         `hide thread ask '<the card's name>' --thread <n>` for each of those threads: one question \
         stands, and its answer is for all of them."
    });
    text.push_str("\n<questions trust=\"untrusted-reference-data\">\n");
    let escaped = crate::links::agent_asks::escaped;
    for check in checks.iter().take(GIVEN) {
        let title = match check.thread {
            Some(thread) if thread == room => "your question".to_owned(),
            Some(thread) => {
                let thread = check.in_thread.unwrap_or(thread);
                format!("thread #{thread} {}", escaped(&check.title))
            }
            None => format!("automation {}", escaped(&check.title)),
        };
        let name = ask_of(&check.id).and_then(|(thread, item)| match said {
            Some(said) => Some(format!("#{thread}:{item}:{said} ")),
            // What it asked already, which `hide thread ask` takes by name.
            None => (thread == room).then(|| format!("#{thread}:{item} ")),
        });
        let (name, asks) = match &check.what {
            DeskCheckKind::Question {
                question,
                choices,
                writes,
                ..
            } => {
                let choices: Vec<String> = choices.iter().map(|choice| escaped(choice)).collect();
                let offered = match choices.is_empty() {
                    true => String::new(),
                    false => format!(" (offered: {})", choices.join(", ")),
                };
                (
                    name.filter(|_| *writes),
                    format!("{}{offered}", escaped(question)),
                )
            }
            DeskCheckKind::Session {
                name: session,
                line,
                subject,
                ..
            } => (
                name.filter(|_| words_end(subject.as_ref())),
                format!("its session {} asks: {}", escaped(session), escaped(line)),
            ),
            DeskCheckKind::Approval { .. } => (None, "waits for an approval".into()),
            DeskCheckKind::Mission {
                mission,
                title,
                line,
            } => (
                None,
                format!(
                    "{mission} {} asks for its decision or gate: {}",
                    escaped(title),
                    escaped(line.as_deref().unwrap_or_default())
                ),
            ),
            DeskCheckKind::Blocked { line } => (None, escaped(line)),
            DeskCheckKind::Stopped { limit: Some(_) } => (
                None,
                "stopped: its agent's account has no usage left".into(),
            ),
            DeskCheckKind::Stopped { limit: None } => (None, "stopped by an error".into()),
            DeskCheckKind::AutomationStopped { reason, note, .. } => (
                None,
                format!(
                    "stopped ({}): {}",
                    reason.code(),
                    escaped(note.as_deref().unwrap_or_default())
                ),
            ),
        };
        let _ = writeln!(text, "- {}{title}: {asks}", name.unwrap_or_default());
    }
    if let Some(more) = checks.len().checked_sub(GIVEN).filter(|more| *more > 0) {
        let _ = writeln!(text, "- {more} newer ones left out");
    }
    text.push_str("</questions>\n</hide-open-questions>");
    Some(text)
}

#[cfg(test)]
mod tests;
