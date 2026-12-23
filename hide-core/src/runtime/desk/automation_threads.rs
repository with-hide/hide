//! A bot automation's thread on Hide Bot's side (round-3, one automation =
//! one thread): where an automation's thread starts, the message each run
//! queues in it, how far a run's turn has come, taking back a run's message
//! that waited for a seat too long, whether its last reply returns to the
//! main bot, and the question it puts to the operator. The automations' own
//! decisions (when a run goes, what its report means) are
//! `runtime/automations.rs`'s; this file only reads and moves the thread.

use super::{AutomationPost, DeskPosts};
use crate::desk::thread_store::ThreadStopped;
use crate::model::{DeskItem, DeskQueuedMessage, DeskThreadState};
use crate::runtime::Runtime;

/// How far a run's turn in its thread has come.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::runtime) enum AutomationTurn {
    /// Its message waits for a seat, since then.
    Waiting { since_ms: u64 },
    /// Its message waits or its turn is under way.
    Working,
    /// The thread puts a question to the operator.
    Asking,
    /// Its turn ended with a reply after its message.
    Answered,
    /// Its message left the thread unsent: the operator took it out of the
    /// line.
    Withdrawn,
    /// The thread stopped (its process ended, its agent refused the
    /// sign-in, a turn failed, or ■ stopped its line).
    Stopped(Option<ThreadStopped>),
}

impl Runtime {
    /// The thread a new automation of `bot` made by the seat of `thread`
    /// wakes, and the reply under way there, which will hold its card
    /// (round-3 decisions 2, 13): the bot's conversation makes it a thread
    /// of its own that starts from that reply; a work thread of the same
    /// bot makes it a follow-up that wakes that thread; another bot's
    /// thread, or a hotkey conversation, a thread of its own with no card.
    pub(in crate::runtime) fn desk_automation_target(
        &mut self,
        thread: u64,
        bot: &str,
    ) -> (Option<u64>, Option<crate::automations::Origin>) {
        let Some(line) = self.desk.threads.line(thread) else {
            return (None, None);
        };
        if self.desk.bots.owner(line.bot.as_deref()) != bot
            || (line.lasting() && !line.is_conversation())
        {
            return (None, None);
        }
        let follows = !line.is_conversation();
        let origin = self
            .desk_work_anchor(thread)
            .ok()
            .map(|item| crate::automations::Origin {
                thread,
                item,
                draft: None,
            });
        (follows.then_some(thread), origin)
    }

    /// The thread an automation registered from draft card `card` wakes,
    /// as one the bot made from that reply's thread would
    /// (`desk_automation_target`): refused for a card of no thread of
    /// `bot`'s.
    pub(in crate::runtime) fn desk_automation_card(
        &self,
        card: crate::automations::Origin,
        bot: &str,
    ) -> Result<(Option<u64>, Option<crate::automations::Origin>), &'static str> {
        let line = self
            .desk
            .threads
            .line(card.thread)
            .filter(|line| self.desk.bots.owner(line.bot.as_deref()) == bot)
            .ok_or("automation_card_unknown")?;
        Ok(((!line.lasting()).then_some(card.thread), Some(card)))
    }

    /// Draft `index` on reply `item` of thread `thread`, as the bot put it
    /// there; none once the reply or the body that holds it is gone.
    pub(in crate::runtime) fn desk_automation_draft_card(
        &self,
        thread: u64,
        item: u64,
        index: u32,
    ) -> Option<crate::automations::DraftCard> {
        let body = self.desk.threads.body(thread)?;
        body.conversation
            .items
            .iter()
            .find_map(|placed| match placed {
                DeskItem::Reply {
                    id,
                    automation_drafts,
                    ..
                } if *id == item => automation_drafts.get(usize::try_from(index).ok()?).cloned(),
                _ => None,
            })
    }

    /// Bot `bot`'s conversation's number, where an automation's thread
    /// starts from its card.
    pub(in crate::runtime) fn desk_conversation_number(&self, bot: &str) -> Option<u64> {
        let named = (bot != crate::desk::bots::DEFAULT_BOT).then_some(bot);
        super::conversation::number(named).ok()
    }

    /// Notes on the reply under way in thread `thread`'s seat that its agent
    /// changed automation `id` (round-3 정한 것 3), when the thread is the
    /// conversation of the bot it writes to, or a work thread the bot opened
    /// from that conversation, the change handed to it: the conversation's
    /// reply carries the card as it is now and the older card of it folds,
    /// and a work thread's reply carries it to the main bot's reply that
    /// tells its result (`desk_told_changed_automations`). A change made
    /// anywhere else carries none: an automation's own thread settling its
    /// check method, another bot's room, a hotkey conversation, a pane.
    pub(in crate::runtime) fn desk_automation_changed(&mut self, thread: u64, id: &str) {
        let Some(line) = self.desk.threads.line(thread) else {
            return;
        };
        let owner = self.desk.bots.owner(line.bot.as_deref());
        let handed = !line.lasting()
            && line.origin.as_ref().is_some_and(|origin| {
                origin.opened_by == crate::model::DeskThreadOpenedBy::Bot
                    && self
                        .desk
                        .threads
                        .line(origin.conversation)
                        .is_some_and(|room| room.is_conversation())
            });
        let room = line.is_conversation() || (handed && !self.automation_owns_thread(thread));
        if !room || !self.automation_writes_to(id, owner) {
            return;
        }
        // The turn's end makes its reply from what it changed (`finish_turn`).
        let Some(turn) = self
            .desk
            .seats
            .of(thread)
            .and_then(|seat| self.desk.seats.get_mut(seat))
            .and_then(|seat| seat.turn.as_mut())
        else {
            return;
        };
        if !turn.changed.iter().any(|one| one == id) {
            turn.changed.push(id.to_owned());
        }
    }

    /// Puts draft `card` on the reply under way in thread `thread`'s seat
    /// (round-3 카드), at most `REPLY_DRAFTS` a reply: the reply's item and
    /// the draft's place among its drafts.
    pub(in crate::runtime) fn desk_automation_draft(
        &mut self,
        thread: u64,
        card: crate::automations::DraftCard,
    ) -> Result<(u64, u32), &'static str> {
        let item = self
            .desk_work_anchor(thread)
            .map_err(|_| "automation_draft_no_turn")?;
        let seat = self
            .desk
            .seats
            .of(thread)
            .ok_or("automation_draft_no_turn")?;
        let turn = self
            .desk
            .seats
            .get_mut(seat)
            .and_then(|seat| seat.turn.as_mut())
            .ok_or("automation_draft_no_turn")?;
        if turn.drafts.len() >= crate::automations::REPLY_DRAFTS {
            return Err("automation_drafts_full");
        }
        turn.drafts.push(card);
        let index = u32::try_from(turn.drafts.len() - 1).unwrap_or(u32::MAX);
        Ok((item, index))
    }

    /// Queues run `post` in its automation's thread, making the thread on
    /// its first run: the thread and the run's message, or none while the
    /// thread's body is read in, which the next try finds. The same key,
    /// after a stop too, answers the message it queued.
    pub(in crate::runtime) fn desk_automation_run(
        &mut self,
        post: AutomationPost,
    ) -> Result<Option<(u64, u64)>, &'static str> {
        if self.desk_posts() != DeskPosts::On {
            return Err("desk_off");
        }
        // A run that found something returns to the bot's conversation,
        // which a bot never talked to has not made yet.
        let named = self.desk.bots.live(Some(post.bot.as_str()))?.id.clone();
        let named = (named != crate::desk::bots::DEFAULT_BOT).then_some(named);
        self.desk_room_made(named, crate::links::now_ms())?;
        let Some(thread) = post.thread else {
            let thread = self.desk_automation_post(post)?;
            let item = self
                .desk
                .threads
                .line(thread)
                .and_then(|line| line.head_item)
                .ok_or("thread_not_found")?;
            return Ok(Some((thread, item)));
        };
        let line = self.desk.threads.line(thread).ok_or("desk_thread_gone")?;
        if self.desk.bots.owner(line.bot.as_deref()) != post.bot {
            return Err("desk_thread_gone");
        }
        if self.desk.threads.body(thread).is_none() {
            self.desk_load_owed_bodies();
            return Ok(None);
        }
        if let Some(item) = self.desk_automation_message(thread, &post.intent) {
            return Ok(Some((thread, item)));
        }
        // The run before's result, held for its time's others, returns
        // now, before this run's message moves the line (round-3 decision 9).
        if line.reporting {
            self.desk_collect_results(
                super::results::Collect::Thread(thread),
                crate::links::now_ms(),
            );
        }
        let (_, selection) = self.desk_automation_runner(&post)?;
        let agent = selection.agent.ok_or("desk_agent_missing")?;
        let stopped = self.desk_message_agent(agent, selection.profile.as_deref(), true, true)?;
        let profile_name = selection
            .profile
            .as_deref()
            .map(|id| self.desk_profile_name(agent, id));
        let Some((line, body)) = self.desk.threads.parts_mut(thread) else {
            return Err("desk_thread_gone");
        };
        if !body.reply_room(line) {
            return Err("desk_queued_full");
        }
        // Each run is a new conversation of the agent the automation runs
        // on, which the thread's words before reach as its handover
        // (decision 3); a line its process or sign-in held goes on.
        line.agent = Some(agent);
        line.model = selection.model;
        line.effort = selection.effort;
        line.profile = selection.profile;
        line.profile_name = profile_name;
        line.switch = None;
        line.session = None;
        line.stopped = stopped;
        line.reporting = post.reporting;
        let id = body.conversation.next_id();
        body.queued.push(DeskQueuedMessage {
            id,
            text: post.task,
            at_ms: crate::links::now_ms(),
            mentions: post.project.into_iter().collect(),
            attachments: Vec::new(),
            once: line.paused,
            to_agent: Some(post.to_agent),
            author: post.opener,
            intent: Some(post.intent),
            hotkey: None,
            turn: None,
            spoken: false,
            call: None,
            placed: false,
            handing: false,
        });
        self.desk.threads.unbind_choice(thread);
        self.desk.threads.changed(thread);
        self.desk_fetch_adapter(thread, agent);
        self.desk_changed();
        Ok(Some((thread, id)))
    }

    /// The message keyed `intent` in thread `thread`, waiting or placed.
    fn desk_automation_message(&self, thread: u64, intent: &str) -> Option<u64> {
        let body = self.desk.threads.body(thread)?;
        body.queued
            .iter()
            .find(|message| message.intent.as_deref() == Some(intent))
            .map(|message| message.id)
            .or_else(|| {
                body.conversation.items.iter().find_map(|item| match item {
                    DeskItem::User {
                        id,
                        intent: Some(key),
                        ..
                    } if key == intent => Some(*id),
                    _ => None,
                })
            })
    }

    /// How far the run whose message is `item` has come in thread
    /// `thread`; none once the thread is gone.
    pub(in crate::runtime) fn desk_automation_turn(
        &self,
        thread: u64,
        item: u64,
    ) -> Option<AutomationTurn> {
        let line = self.desk.threads.line(thread)?;
        // Its turn ended: a reply after its message, or its message placed
        // in the conversation (a turn that ended with no words leaves no
        // reply), no longer waiting. The body is kept while a run goes
        // (`automation_wakes`); until it is read in, the run waits.
        let (queued, placed) = self
            .desk
            .threads
            .body(thread)
            .map_or((true, false), |body| {
                (
                    body.queued.iter().any(|message| message.id == item),
                    body.conversation
                        .items
                        .iter()
                        .any(|placed| placed.id() == item),
                )
            });
        let answered = (placed && !queued) || line.last_reply.is_some_and(|reply| reply > item);
        // A line its process or its sign-in holds goes nowhere until the
        // operator acts, whatever the lists read last.
        if line.held() {
            return Some(AutomationTurn::Stopped(line.stopped));
        }
        Some(match self.desk_thread_state_of(thread) {
            Some(DeskThreadState::Asking) => AutomationTurn::Asking,
            Some(DeskThreadState::Stopped) => AutomationTurn::Stopped(line.stopped),
            Some(DeskThreadState::Done) if answered => AutomationTurn::Answered,
            Some(DeskThreadState::Done) if !queued && !placed => AutomationTurn::Withdrawn,
            _ => match line.line_since_ms.filter(|_| !answered) {
                Some(since_ms) => AutomationTurn::Waiting { since_ms },
                None => AutomationTurn::Working,
            },
        })
    }

    /// Takes run message `item` back from thread `thread`'s line, where it
    /// waited for a seat too long (round-3 decision 17): it never goes.
    pub(in crate::runtime) fn desk_automation_withdraw(&mut self, thread: u64, item: u64) {
        if self.desk_queued_remove(thread, item) {
            if let Some(line) = self.desk.threads.line_mut(thread) {
                line.reporting = false;
            }
            self.desk_changed();
        }
    }

    /// The agent and the profile thread `thread` runs on, which a run's
    /// message set (`desk_automation_run`).
    pub(in crate::runtime) fn desk_automation_ran_on(
        &self,
        thread: u64,
    ) -> Option<(Option<crate::desk::AdapterId>, Option<String>)> {
        let line = self.desk.threads.line(thread)?;
        Some((line.agent, line.profile.clone()))
    }

    /// Whether thread `thread` holds automation `id`'s call for the run
    /// whose message is `item`, open or folded (불러 주기): its line keeps
    /// the call until it is answered, and a call belongs to the run that
    /// placed it, after that run's message.
    pub(in crate::runtime) fn desk_automation_call_stands(
        &self,
        thread: u64,
        item: u64,
        id: &str,
    ) -> bool {
        self.desk
            .threads
            .line(thread)
            .and_then(|line| line.ask.as_ref())
            .is_some_and(|ask| ask.call.as_deref() == Some(id) && ask.item > item)
    }

    /// Whether thread `thread` puts a question to the operator: its
    /// agent's, Hide AI's read of its last reply, or an automation's call;
    /// a time comes to nothing while one stands (round-3 decision 8).
    pub(in crate::runtime) fn desk_automation_asks(&self, thread: u64) -> bool {
        self.desk_thread_state_of(thread) == Some(DeskThreadState::Asking)
    }

    /// A run's turn in thread `thread` ended: its reply is no line of 읽을
    /// 것, since the main bot tells what a run found and a quiet run reaches
    /// nothing (round-3 decision 21). The operator's own read (`seen`) is
    /// left alone, so a question Hide AI reads in the reply later still
    /// stands in 내 차례.
    pub(in crate::runtime) fn desk_automation_read(&mut self, thread: u64) {
        let Some(line) = self.desk.threads.line_mut(thread) else {
            return;
        };
        let through = line.last_reply_to_read.max(line.last_reply).unwrap_or(0);
        if through > line.run_read {
            line.run_read = through;
            self.desk.threads.changed(thread);
            // The lists the thread stood on as one to read are made again.
            self.desk_changed();
        }
    }

    /// Run message `item` of thread `thread` carries how its run ended
    /// (`RunMark`), which the thread folds a quiet run by: a message in its
    /// conversation, or the thread's head, whose author is the line's
    /// opener, for the first run, which made the thread. The turn under way
    /// holds the thread's body.
    pub(in crate::runtime) fn desk_automation_mark(
        &mut self,
        thread: u64,
        item: u64,
        mark: crate::automations::RunMark,
    ) {
        let marked = self
            .desk
            .threads
            .parts_mut(thread)
            .and_then(|(line, body)| {
                let head = line.head_item == Some(item)
                    && match &mut line.opener {
                        crate::model::DeskThreadOpener::Automation { run, .. } => {
                            *run = Some(mark.clone());
                            true
                        }
                        _ => false,
                    };
                let placed = body
                    .conversation
                    .items
                    .iter_mut()
                    .find_map(|placed| match placed {
                        DeskItem::User {
                            id,
                            author: crate::model::DeskThreadOpener::Automation { run, .. },
                            ..
                        } if *id == item => {
                            *run = Some(mark.clone());
                            Some(())
                        }
                        _ => None,
                    });
                (head || placed.is_some()).then_some(())
            });
        match marked {
            Some(()) => self.desk.threads.changed(thread),
            None => crate::diagnostic!(serde_json::json!({
                "component": "automations", "kind": "automation.mark_unplaced",
                "thread": thread, "item": item,
            })),
        }
    }

    /// Whether thread `thread`'s last reply returns to its main bot when its
    /// turn ends (`Notify::speaks`, the result return of `results.rs`). The
    /// lists are made again, which arm a finished thread's return.
    pub(in crate::runtime) fn desk_automation_speaks(&mut self, thread: u64, speaks: bool) {
        if let Some(line) = self.desk.threads.line_mut(thread)
            && line.reporting != speaks
        {
            line.reporting = speaks;
            self.desk.threads.changed(thread);
            self.desk_changed();
        }
    }

    /// Thread `thread`'s bot and the question it puts to the operator now,
    /// whole: its agent's card, or a reply Hide AI read as one; none once
    /// the thread is gone. Read from the line alone, which memory always
    /// holds.
    pub(in crate::runtime) fn desk_automation_ask(
        &self,
        thread: u64,
    ) -> Option<(String, Option<crate::automations::AutomationQuestion>)> {
        let line = self.desk.threads.line(thread)?;
        let bot = self.desk.bots.owner(line.bot.as_deref()).to_owned();
        let ask = match (line.open_ask(), line.open_verdict()) {
            (Some(card), _) => Some(crate::automations::AutomationQuestion {
                id: card
                    .screen
                    .is_none()
                    .then(|| super::threads::ask_id(thread, card.item)),
                item: Some(card.item),
                question: card.question.clone(),
                choices: card.choices.clone(),
                at_ms: card.at_ms,
                call: card.call.is_some(),
            }),
            (None, Some(verdict)) => Some(crate::automations::AutomationQuestion {
                id: Some(super::threads::ask_id(thread, verdict.reply)),
                item: None,
                question: verdict.line.clone(),
                choices: Vec::new(),
                at_ms: line.last_reply_at_ms.unwrap_or(line.last_at_ms),
                call: false,
            }),
            (None, None) => None,
        };
        Some((bot, ask))
    }

    /// An automation's call (불러 주기, round-3 decision 6): its run's turn
    /// ended, and Hide puts its own question in the thread, which stands in
    /// 내 차례, the desktop notice, the phone and at the bottom of the bot's
    /// conversation as every thread question does: the run's last words,
    /// else the automation's name, with `했어` and `30분 뒤에 다시`, whose
    /// answers are Hide's (`desk_call_answer`). Whether it stands.
    pub(in crate::runtime) fn desk_automation_call(
        &mut self,
        thread: u64,
        (id, name): (String, String),
    ) -> bool {
        let question = self
            .desk
            .threads
            .parts(thread)
            .and_then(|(line, body)| {
                let reply = line.last_reply?;
                body.conversation.items.iter().find_map(|item| match item {
                    DeskItem::Reply { id, text, .. } if *id == reply => {
                        crate::automations::answer_paragraph(text)
                    }
                    _ => None,
                })
            })
            .unwrap_or(name);
        let (done, again) = call_words(self.interface_language());
        let choices = [done.to_owned(), again.to_owned()];
        match self.desk_place_ask(
            thread,
            &question,
            &choices,
            None,
            None,
            super::ask::AskOf {
                call: Some(id.clone()),
                ..Default::default()
            },
        ) {
            Ok(_) => true,
            Err(code) => {
                crate::diagnostic!(serde_json::json!({
                    "component": "automations", "kind": "automation.call_refused",
                    "automation": id, "thread": thread, "code": code,
                }));
                false
            }
        }
    }

    /// The automation whose call `text` answers in thread `thread`, and
    /// whether it asks to be called again: only one of the call's own two
    /// answers is Hide's; any other words go to the thread's agent as a
    /// reply does.
    pub(super) fn desk_call_answer(
        &self,
        thread: u64,
        card: u64,
        text: &str,
    ) -> Option<(String, bool)> {
        let ask = self.desk.threads.line(thread)?.waiting_ask(card)?;
        let automation = ask.call.clone()?;
        let at = ask.choices.iter().position(|choice| choice == text)?;
        Some((automation, at == 1))
    }
}

/// The call's two answers, in the operator's language: done, and call
/// again in 30 minutes.
fn call_words(language: crate::model::InterfaceLanguage) -> (&'static str, &'static str) {
    use crate::model::InterfaceLanguage::{English, Japanese, Korean, SimplifiedChinese};
    match language {
        English => ("Done", "Again in 30 minutes"),
        Korean => ("했어", "30분 뒤에 다시"),
        Japanese => ("やった", "30分後にもう一度"),
        SimplifiedChinese => ("做好了", "30 分钟后再提醒"),
    }
}
