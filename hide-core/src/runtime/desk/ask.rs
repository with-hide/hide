//! A Hide Bot thread's question to the operator (PRD Hide Bot 2 D-22, B18,
//! B46): `hide thread ask` puts its card in the thread and one bot line in
//! Needs You, both kept on the thread's line until the operator answers.
//! The operator answers with a reply, from the card's choices, its
//! `직접 답하기` or the box: the reply goes to the agent as the thread's next
//! message, naming the question, and the agent passes it on to its session.

use std::fmt::Write as _;

use serde_json::{Value, json};

use crate::agent_state::tally::phone::pathless;
use crate::desk::thread_store::{ReplyCard, ThreadAsk, ThreadBody, WAITING_ASKS};
use crate::links::agent_asks::ThreadQuestion;
use crate::model::{
    DeskAskAnswer, DeskAskSession, DeskItem, DeskThreadAskKind, ScreenAsk, ScreenConfirm,
};
use crate::runtime::Runtime;
use crate::workspace_control::Caller;

impl Runtime {
    /// The question the thread sitting in the seat that holds `grant`
    /// holds for the operator, read or not, the one its `확인할 것` shows
    /// (`desk_thread_question`): what that seat's prompt hook gives it as its
    /// open question (ADR 0068), as a pane's agent is given its own.
    pub(in crate::runtime) fn desk_seat_question(&self, grant: u64) -> Option<ThreadQuestion> {
        if !self.desk_grant_live(grant) {
            return None;
        }
        let thread = self.desk_grant_thread(grant)?;
        let line = self.desk.threads.line(thread)?;
        // A main conversation is told of its own and its threads' with each
        // message (`desk_with_checks`).
        if line.is_conversation() {
            return None;
        }
        let facts = self.desk_thread_facts_of(thread);
        let question = self.desk_thread_question(line, &facts)?;
        Some(match question.ask {
            DeskThreadAskKind::Bot { .. } => ThreadQuestion::Own(line.open_ask()?.question.clone()),
            DeskThreadAskKind::Question { .. } => ThreadQuestion::Reply(
                line.open_questions()
                    .map(|question| (question.line, question.ids))
                    .collect(),
            ),
            DeskThreadAskKind::Session {
                name,
                line,
                subject,
                ..
            } => ThreadQuestion::Session {
                name,
                // A stop on a screen only a person ends is named by its
                // word, the agent reading English.
                line: match subject {
                    Some(crate::model::AskSubject::Screen { asks }) => {
                        format!(
                            "it stopped on a screen only a person ends ({})",
                            asks.name()
                        )
                    }
                    _ => line,
                },
            },
            // A mission's question is answered on the mission, from the
            // thread's card, never as the thread's reply.
            DeskThreadAskKind::Approval { .. } | DeskThreadAskKind::Mission { .. } => return None,
        })
    }

    /// `hide thread ask`, its sizes already admitted
    /// (`DeskThreadCommand::valid`): only a Hide Bot thread's agent, in the
    /// seat it sits in now, asks; a session it names is one of its own
    /// (D-34). A work thread holds one question: a new one takes the place
    /// of one still waiting, whose card says so, since the agent asks what
    /// it needs now. The main conversation's each stand until answered.
    /// With the answer comes the wait for the index holding the question to
    /// reach the disk: the agent is told it asked only once it did, so a
    /// question a stop cut before its index is one the agent knows it must
    /// ask again (review round 2, S3).
    #[cfg(test)]
    pub(crate) fn desk_thread_ask_command(
        &mut self,
        device: &str,
        caller: &str,
        question: &str,
        choices: &[String],
        session: Option<&str>,
    ) -> Result<(Value, Option<crate::latest_file::Written>), String> {
        self.desk_thread_ask_in(device, caller, (question, choices), session, None, false)
    }

    /// `hide thread ask` with the thread it stands in (PRD bot-to-bot-talk
    /// 4): a thread's lead asks in it, and the room's bot, on a talk's last
    /// turn, in the thread it opened (`thread`); the answer goes back to the
    /// bot that asked. `no_result`
    /// says that the turn that asks finished nothing.
    pub(crate) fn desk_thread_ask_in(
        &mut self,
        device: &str,
        caller: &str,
        (question, choices): (&str, &[String]),
        session: Option<&str>,
        thread: Option<u64>,
        no_result: bool,
    ) -> Result<(Value, Option<crate::latest_file::Written>), String> {
        let place = AskPlace {
            thread,
            screen: None,
            no_result,
        };
        self.desk_thread_ask_with(device, caller, question.trim(), choices, session, place)
    }

    /// Hide's question for using the screen (mission-156 takeover, T1):
    /// the agent's `hide app` step came back `needs_physical`, and the
    /// desktop host holds request `id` until the operator answers. It is
    /// the caller's thread's question as `hide thread ask` puts one, so it
    /// stands in Needs You and on the phone as any question does, with the
    /// two answers the host's mini offers too: either answer settles both.
    /// `line` is what the step will do, in the operator's language. With
    /// `confirm` the step is one that is hard to undo: its card asks about
    /// the act itself, holds everything that goes with it and offers the
    /// act's own word in place of the allow, through the same answer path.
    pub(crate) fn desk_thread_screen_ask_command(
        &mut self,
        device: &str,
        caller: &str,
        (id, host): (&str, &str),
        ask: &ScreenAsk,
    ) -> Result<(Value, Option<crate::latest_file::Written>), String> {
        let id = id.trim();
        let confirm = ask.confirm.as_ref();
        let line = ask.line.split_whitespace().collect::<Vec<_>>().join(" ");
        if id.is_empty()
            || id.len() > SCREEN_ID_MAX
            || host.is_empty()
            || host.len() > SCREEN_ID_MAX
            || line.chars().count() > SCREEN_LINE_MAX
            || confirm.is_some_and(|confirm| line.is_empty() || !confirm.valid())
        {
            return Err("invalid_request".into());
        }
        let language = ask.language.unwrap_or_else(|| self.interface_language());
        let (title, allow, myself) = screen_ask_words(language);
        if let Some(confirm) = confirm {
            let choices = [confirm.yes.trim().to_owned(), myself.to_owned()];
            let mut confirm = confirm.clone();
            // A phone, and an outside connection, read a project's token
            // without its path (`pathless`): where the words hold one, every
            // screen says so, and the operator looks at this computer.
            if pathless(&confirm.text) != confirm.text || pathless(&line) != line {
                let hidden = screen_path_note(language);
                confirm.note = format!("{} {hidden}", confirm.note.trim())
                    .trim()
                    .to_owned();
            }
            let question = confirm.question(&line);
            let place = AskPlace {
                thread: None,
                screen: Some((id, host)),
                no_result: false,
            };
            return self.desk_thread_ask_with(device, caller, &question, &choices, None, place);
        }
        let question = if line.is_empty() {
            title.to_owned()
        } else {
            format!("{title} {line}")
        };
        let choices = [allow.to_owned(), myself.to_owned()];
        let place = AskPlace {
            thread: None,
            screen: Some((id, host)),
            no_result: false,
        };
        self.desk_thread_ask_with(device, caller, &question, &choices, None, place)
    }

    fn desk_thread_ask_with(
        &mut self,
        device: &str,
        caller: &str,
        question: &str,
        choices: &[String],
        session: Option<&str>,
        AskPlace {
            thread: named,
            screen,
            no_result,
        }: AskPlace<'_>,
    ) -> Result<(Value, Option<crate::latest_file::Written>), String> {
        let Caller::Desk { grant } = Caller::parse(caller) else {
            return Err("desk_ask_not_bot".into());
        };
        if self.node != device || !self.desk_grant_live(grant) {
            return Err("desk_not_running".into());
        }
        let seat_thread = self.desk_grant_thread(grant).ok_or("desk_not_running")?;
        if let Some(name) = named_question(question) {
            // The card named has its own choices and session.
            if !choices.is_empty() || session.is_some() || screen.is_some() || no_result {
                return Err("invalid_request".into());
            }
            let of = named.ok_or("invalid_request")?;
            return self.desk_ask_stands_for(seat_thread, name, of);
        }
        // A main conversation returns no result to say it of.
        if no_result && self.desk.threads.exempt(seat_thread) {
            return Err("invalid_request".into());
        }
        let (thread, asker) = self.desk_ask_place(seat_thread, named, screen.is_some())?;
        // Told a thread's result while the thread asks, the room's bot takes
        // no place of that question: its answer goes back to who asked it.
        if self.desk.threads.exempt(seat_thread)
            && let Some(line) = self.desk.threads.line(thread)
            && !line.is_conversation()
            && let Some(ask) = line.ask.as_ref().filter(|ask| ask.by != asker)
        {
            // The operator put it away, or it waits on their list.
            let away = line.folds(ask.item);
            return Err(if away {
                "desk_ask_put_away"
            } else {
                "desk_ask_stands"
            }
            .into());
        }
        if self.desk.threads.retry_full_history(thread) {
            return Err("desk_ask_unsaved".into());
        }
        let session = match session {
            Some(pane) => {
                let work = self
                    .desk_thread_work_in(thread, device, pane)
                    .ok_or(crate::access::DESK_NOT_OWN_PANE)?;
                let pane_id = work.pane(self.node.as_str());
                let agent_id = work.agent_id.clone();
                let name = self
                    .agent_rows()
                    .find(|row| row.pane_id == pane_id)
                    .map_or_else(|| pane_id.clone(), |row| row.identity_label.clone());
                Some(DeskAskSession {
                    agent_id,
                    pane_id,
                    name,
                })
            }
            None => None,
        };
        let of = AskOf {
            by: asker,
            no_result,
            ..AskOf::default()
        };
        // A card put up while telling one thread's result asks what it asks;
        // one about a session, or for the screen, asks what no result does.
        let told = self.desk_told_results(thread);
        let relays = session.is_none()
            && screen.is_none()
            && told.len() == 1
            && self.desk_tells_results(thread);
        let (id, mut written) =
            self.desk_place_ask(thread, question, choices, session, screen, of)?;
        if relays {
            self.desk_relay_results(&told, id);
            written = self.desk.threads.changed_written(thread);
            self.desk_changed();
        }
        self.desk_talk_asked(grant, thread);
        // A hidden seat's thread is the calling device's, by its number there.
        let there = self
            .desk
            .threads
            .line(thread)
            .and_then(|line| line.asked.as_ref())
            .map_or(thread, |asked| asked.thread);
        Ok((json!({"thread": there, "item": id}), written))
    }

    /// Whether conversation `room`'s turn only tells its threads' results, so
    /// a card it puts up is about them: a message of the operator's that it
    /// answers too may be what the card is about. Told that the thread asks
    /// already, it asks something else, and the thread's question stands.
    fn desk_tells_results(&self, room: u64) -> bool {
        self.desk
            .seats
            .of(room)
            .and_then(|seat| self.desk.seats.get(seat)?.turn.as_ref())
            .is_some_and(|turn| {
                turn.thread == room
                    && turn.message.is_none()
                    && turn.delivered.is_empty()
                    && !turn.kept.read.results_asking
            })
    }

    /// The threads' results the turn of conversation `room` was handed, each
    /// thread with the reply that is its result.
    fn desk_told_results(&self, room: u64) -> Vec<(u64, u64)> {
        let turn = self
            .desk
            .seats
            .of(room)
            .and_then(|seat| self.desk.seats.get(seat)?.turn.as_ref())
            .filter(|turn| turn.thread == room);
        let Some((turn, body)) = turn.zip(self.desk.threads.body(room)) else {
            return Vec::new();
        };
        let results = body.conversation.results.iter();
        results
            .filter(|receipt| receipt.is_result() && turn.kept.read.results.contains(&receipt.item))
            .map(|receipt| (receipt.thread, receipt.reply))
            .collect()
    }

    /// The bot says that its question `name`, which waits already, asks what
    /// the result of thread `of` asks, one it was told now or before. No
    /// second card stands, and the answer is for both, so one this bot put up
    /// in thread `of` itself gives its place to it.
    fn desk_ask_stands_for(
        &mut self,
        room: u64,
        (named, item): (u64, u64),
        of: u64,
    ) -> Result<(Value, Option<crate::latest_file::Written>), String> {
        let line = self.desk.threads.line(room).ok_or("desk_not_running")?;
        if named != room || !line.is_conversation() {
            return Err("invalid_request".into());
        }
        if !line.open_asks().any(|ask| ask.item == item) {
            return Err("desk_ask_not_waiting".into());
        }
        let bot = self.desk.bots.owner(line.seat_bot()).to_owned();
        let reply = self
            .desk
            .threads
            .body(room)
            .into_iter()
            .flat_map(|body| &body.conversation.results)
            .filter(|receipt| receipt.thread == of && receipt.is_result() && receipt.attempted)
            .map(|receipt| receipt.reply)
            .max()
            .ok_or("invalid_request")?;
        // Its words are read in before the command (`Core::desk_thread_ask`).
        let (line, body) = self.desk.threads.parts_mut(of).ok_or("thread_not_found")?;
        if let Some(put) = line.ask.as_ref()
            && put.by.as_ref() == Some(&bot)
            // One about a session or for the screen asks what no result does.
            && put.session.is_none()
            && put.screen.is_none()
            && let item = put.item
            && let Some(put) = line.drop_ask(item)
        {
            mark_replaced(body, put.item);
            self.desk_away_ask_left(of, &put, None);
        }
        self.desk_relay_results(&[(of, reply)], item);
        let written = self.desk.threads.changed_written(room);
        self.desk_changed();
        Ok((json!({"thread": room, "item": item}), written))
    }

    /// Card `card` of the main conversation asks what the `told` results ask,
    /// so each of those replies asks nothing by itself
    /// ([`ThreadLine::relayed`]): one asking, one line.
    ///
    /// [`ThreadLine::relayed`]: crate::desk::thread_store::ThreadLine::relayed
    fn desk_relay_results(&mut self, told: &[(u64, u64)], card: u64) {
        for &(thread, reply) in told {
            if let Some(line) = self.desk.threads.line_mut(thread) {
                line.relayed = Some(ReplyCard { reply, card });
                self.desk.threads.line_changed(thread);
            }
        }
    }

    /// The threads whose results card `card` of conversation `room` asks for.
    pub(super) fn desk_relayed_by(&self, room: u64, card: u64) -> Vec<u64> {
        let bot = self
            .desk
            .threads
            .line(room)
            .filter(|line| line.is_conversation())
            .map(|line| self.desk.bots.owner(line.bot.as_deref()));
        self.desk
            .threads
            .listed()
            .filter(|line| line.relayed.is_some_and(|relayed| relayed.card == card))
            .filter(|line| Some(self.desk.bots.owner(line.bot.as_deref())) == bot)
            .map(|line| line.number)
            .collect()
    }

    /// Thread `thread`'s question card, placed: it waits on the thread's
    /// line (`ThreadLine::waiting_asks`), a card it takes the place of
    /// saying so. Its item, and the wait for the index holding it.
    pub(super) fn desk_place_ask(
        &mut self,
        thread: u64,
        question: &str,
        choices: &[String],
        session: Option<DeskAskSession>,
        screen: Option<(&str, &str)>,
        AskOf {
            call,
            by,
            lost,
            no_result,
        }: AskOf,
    ) -> Result<(u64, Option<crate::latest_file::Written>), String> {
        let Some((line, body)) = self.desk.threads.parts_mut(thread) else {
            return Err("thread_not_found".into());
        };
        // A work thread keeps one question, whose card says it was replaced;
        // the main conversation's requests are apart, so each of its stands,
        // up to [`WAITING_ASKS`].
        let waiting = if line.is_conversation() {
            // Asked again word for word while it waits (its agent missed the
            // answer to the command) it is the same question.
            let pane = session.as_ref().map(|session| session.pane_id.as_str());
            let again = line.open_asks().find(|ask| {
                screen.is_none()
                    && ask.screen.is_none()
                    && (&ask.question, &ask.call, &ask.by) == (&question.to_owned(), &call, &by)
                    && ask.pane() == pane
                    && ask
                        .choices
                        .iter()
                        .eq(choices.iter().map(|choice| choice.trim()))
            });
            if let Some(item) = again.map(|ask| ask.item) {
                return Ok((item, self.desk.threads.changed_written(thread)));
            }
            if line.waiting_asks().count() < WAITING_ASKS {
                None
            } else {
                let away = line.waiting_asks().find(|ask| line.folds(ask.item));
                let away = away.map(|ask| ask.item).ok_or("desk_ask_full")?;
                line.take_ask(body, away)
            }
        } else {
            let one = line.ask.as_ref().map(|ask| ask.item);
            one.and_then(|item| line.drop_ask(item))
        };
        // A screen question the new one takes the place of is answered no
        // (the agent asks something else first), so its step never runs.
        let replaced_screen = waiting.as_ref().and_then(|waiting| waiting.screen.clone());
        if let Some(waiting) = &waiting {
            mark_replaced(body, waiting.item);
        }
        let id = body.conversation.next_id();
        let card = DeskItem::Ask {
            id,
            question: question.to_owned(),
            choices: choices
                .iter()
                .map(|choice| choice.trim().to_owned())
                .collect(),
            session,
            at_ms: crate::links::now_ms(),
            answer: None,
            replaced: false,
            screen: screen.map(|(id, _)| id.to_owned()),
            bot: by.clone(),
            lost,
            no_result,
        };
        if let Some(ask) = ThreadAsk::of(&card) {
            line.hold_ask(ThreadAsk {
                screen_host: screen.map(|(_, host)| host.to_owned()),
                call,
                by,
                ..ask
            });
        }
        body.conversation.push(card);
        self.desk_mark_item(thread, id);
        if let Some(id) = replaced_screen {
            self.desk_screen_settled(crate::model::ScreenAnswer {
                id,
                thread,
                allow: false,
                how: "replaced",
            });
        }
        if let Some(waiting) = &waiting {
            self.desk_away_ask_left(thread, waiting, None);
        }
        let written = self.desk.threads.changed_written(thread);
        self.desk_changed();
        Ok((id, written))
    }

    /// A reply to thread `thread` answers its waiting question `item`: the
    /// bot line leaves, the card (when the body still holds it) keeps what
    /// was answered, and the reply, queued as `message`, goes to the agent
    /// as the returned words: the question and its session first, from the
    /// line's record, so the agent knows which ask it answers and whom to
    /// pass it on to. None when that question waits no more.
    pub(super) fn desk_answer_ask(
        &mut self,
        thread: u64,
        text: &str,
        message: u64,
        (item, answered_way, on_card): (u64, Option<crate::model::DeskAnswerWay>, bool),
        surface: Option<crate::product_analytics::ActiveSurface>,
        author: crate::model::DeskThreadOpener,
    ) -> Option<String> {
        let relayed = self.desk_relayed_by(thread, item);
        let (line, body) = self.desk.threads.parts_mut(thread)?;
        // Written with the answer, before the index lets the question go.
        let ask = line.take_ask(body, item)?;
        let bot = line.bot.clone();
        let card = body
            .conversation
            .items
            .iter_mut()
            .find(|item| item.id() == ask.item);
        let mut named = None;
        let mut chose = false;
        let mut chosen = None;
        if let Some(DeskItem::Ask {
            choices,
            answer,
            session,
            ..
        }) = card
        {
            named = session.as_ref().map(|session| session.name.clone());
            // Words of the operator's own stay theirs, even when they spell
            // a choice; a window that does not say is read by the words.
            let choice = (answered_way != Some(crate::model::DeskAnswerWay::Direct))
                .then(|| choices.iter().position(|choice| choice == text))
                .flatten()
                .and_then(|at| u32::try_from(at).ok());
            chose = choice.is_some();
            chosen = choice;
            *answer = Some(DeskAskAnswer {
                choice,
                // The words alone: the quote names this very question.
                text: crate::desk::thread_store::quote_words(text).to_owned(),
                at_ms: crate::links::now_ms(),
                message,
                author: author.clone(),
            });
        }
        self.desk_away_ask_left(thread, &ask, Some((chosen, text)));
        // Counted once the index that let the question go is on disk, so
        // an answer a stop lost and the operator gave again counts once
        // (B52); a connection's answer, from no surface, is counted as its
        // post.
        let way = if chose {
            crate::product_analytics::AnswerWay::Choice
        } else {
            crate::product_analytics::AnswerWay::Direct
        };
        if let Some(surface) = surface
            && let Some(sink) = self.product_analytics.clone()
        {
            let event = crate::product_analytics::Event::DeskAskAnswered {
                bot: self.desk_bot_kind(bot.as_deref()),
                way,
                surface,
            };
            self.desk
                .threads
                .after_next_index(Box::new(move || sink.capture(event)));
        }
        // Hide's own screen question: the desktop host holding the request
        // runs its step only on `허락` pressed on this card (its number and a
        // choice, from the card, Needs You, the phone or the mini); a reply
        // in the box, an outside connection's reply or the operator's own
        // words, whatever they spell, decline it (mission-156 takeover).
        if let Some(id) = ask.screen.clone() {
            let pressed = on_card
                && answered_way == Some(crate::model::DeskAnswerWay::Choice)
                && matches!(author, crate::model::DeskThreadOpener::Operator { .. });
            self.desk_screen_settled(crate::model::ScreenAnswer {
                id,
                thread,
                allow: pressed && chosen == Some(0),
                how: if pressed { "choice" } else { "words" },
            });
        }
        let about = ask
            .pane()
            .map(str::to_owned)
            .map_or_else(String::new, |pane| {
                let name = self
                    .agent_rows()
                    .find(|row| row.pane_id == pane)
                    .map(|row| row.identity_label.clone())
                    .or(named)
                    .unwrap_or_else(|| pane.clone());
                format!(" about {name} (pane {pane})")
            });
        // The agent hears who answered: the operator, or the outside
        // connection whose reply came first (PRD external-connections B12).
        let who = match &author {
            crate::model::DeskThreadOpener::Connection { name, .. } => {
                format!("{name}, an outside connection,")
            }
            _ => "The operator".to_owned(),
        };
        let mut words = format!(
            "{who} answered your question{about}: \"{}\"\nTheir answer:\n{text}",
            ask.line()
        );
        // The threads it was asked for got no answer of their own.
        if !relayed.is_empty() {
            let threads: Vec<String> = relayed.iter().map(|one| format!("#{one}")).collect();
            let _ = write!(
                words,
                "\n\n(You asked it for the result of thread {}. When work there goes on with this \
                 answer, send it there: `hide letter send hide:thread:<n> --kind request`.)",
                threads.join(", ")
            );
        }
        Some(words)
    }
}

/// Card `item` says that another took its place.
pub(super) fn mark_replaced(body: &mut ThreadBody, item: u64) {
    let mut items = body.conversation.items.iter_mut();
    if let Some(DeskItem::Ask { replaced, .. }) = items.find(|card| card.id() == item) {
        *replaced = true;
    }
}

/// `question` as the name of a question that waits, `#<thread>:<item>`, with
/// the message it was listed with after it or not.
fn named_question(question: &str) -> Option<(u64, u64)> {
    let mut parts = question.strip_prefix('#')?.split(':').map(str::parse);
    let name = (parts.next()?.ok()?, parts.next()?.ok()?);
    let said: Option<Result<u64, _>> = parts.next();
    (said.is_none_or(|said| said.is_ok()) && parts.next().is_none()).then_some(name)
}

/// Whose question a card is, when it is not the thread's own agent's.
#[derive(Default)]
pub(super) struct AskOf {
    /// The automation whose call it is, whose answers are Hide's (round-3
    /// 불러 주기).
    pub(super) call: Option<String>,
    /// The bot that asks when it is not the thread's lead, or one of another
    /// device ([`ThreadAsk::by`]).
    pub(super) by: Option<String>,
    /// Hide asks it about work of `by` that went ([`ThreadAsk::lost`]).
    pub(super) lost: Option<crate::model::DeskLostWork>,
    /// The turn that asks finished nothing (`DeskItem::Ask::no_result`).
    pub(super) no_result: bool,
}

/// Where `hide thread ask` puts its question besides the caller's own
/// thread: a talk's thread named from a room (PRD bot-to-bot-talk 4), Hide's
/// own screen request it is about (mission-156), and that its turn finished
/// nothing.
struct AskPlace<'a> {
    thread: Option<u64>,
    screen: Option<(&'a str, &'a str)>,
    no_result: bool,
}

impl Runtime {
    /// The thread a seat's question stands in and the bot that asks when it
    /// is not that thread's lead (PRD bot-to-bot-talk 3, 4): the room's bot
    /// in a thread it opened that it names, and a guest, for using the screen
    /// alone, in the thread it takes part in; any other seat in its own. Any
    /// other question of a guest's is its lead's to ask, which hears it with
    /// the guest's reply (`desk_ask_not_lead`). A hidden seat's question
    /// waits on its own line, from which it crosses to the thread it works
    /// for on another device (PRD bot-other-device): refused where that
    /// device's Hide would show none, and for using the screen (`screen`),
    /// which is this machine's to be asked at.
    fn desk_ask_place(
        &self,
        seat_thread: u64,
        named: Option<u64>,
        screen: bool,
    ) -> Result<(u64, Option<String>), String> {
        let line = self
            .desk
            .threads
            .line(seat_thread)
            .ok_or("desk_not_running")?;
        if let Some(asked) = &line.asked {
            if screen || !self.desk_asks_cross(&asked.key) {
                return Err("desk_ask_other_device".into());
            }
            if named.is_some_and(|named| named != asked.thread) {
                return Err("thread_not_found".into());
            }
            return Ok((seat_thread, None));
        }
        let asker = || self.desk.bots.owner(line.seat_bot()).to_owned();
        match (line.host, named) {
            (Some(host), _) if screen => Ok((host, Some(asker()))),
            (Some(_), _) => Err("desk_ask_not_lead".into()),
            (None, Some(thread)) if line.is_conversation() => {
                self.own_work(seat_thread, thread)?;
                Ok((thread, Some(asker())))
            }
            (None, Some(_)) => Err("invalid_request".into()),
            (None, None) => Ok((seat_thread, None)),
        }
    }

    /// `3번 더` answered thread `thread`'s question (PRD bot-to-bot-talk 4):
    /// its card keeps the press as its answer and its line leaves 내 차례 and
    /// the phone's notices, as an answer does. `message` is the press as
    /// the bot that asked was handed it, 0 when the press sent a held call
    /// and woke no one for itself.
    pub(super) fn desk_ask_settled_by_more(&mut self, thread: u64, message: u64) {
        let words = more_words(self.interface_language()).to_owned();
        let Some((line, body)) = self.desk.threads.parts_mut(thread) else {
            return;
        };
        let Some(ask) = line
            .ask
            .as_ref()
            .map(|ask| ask.item)
            .and_then(|item| line.take_ask(body, item))
        else {
            return;
        };
        if let Some(DeskItem::Ask { answer, .. }) = body
            .conversation
            .items
            .iter_mut()
            .find(|item| item.id() == ask.item)
        {
            *answer = Some(DeskAskAnswer {
                choice: None,
                text: words,
                at_ms: crate::links::now_ms(),
                message,
                author: crate::model::DeskThreadOpener::default(),
            });
        }
        self.desk_away_ask_left(thread, &ask, None);
        self.desk.threads.changed(thread);
    }

    /// Tells the desktop host how screen request `answer.id` settled, once
    /// the index holding the answer is on disk; nothing when no host listens.
    pub(super) fn desk_screen_settled(&self, answer: crate::model::ScreenAnswer) {
        if let Some(sink) = self.screen_answers.clone() {
            self.desk
                .threads
                .after_next_index(Box::new(move || sink(answer)));
        }
    }

    /// Takes down the screen questions still waiting whose requests no
    /// desktop host instance in `live` (`hided`'s marks) holds
    /// (`Core::desk_withdraw_screen_asks`): their host quit or crashed, so an
    /// answer could run nothing.
    /// Each card waits no more, as one a newer question replaced does. How
    /// many went.
    pub(crate) fn desk_withdraw_screen_asks(&mut self, live: &[String], before_ms: u64) -> usize {
        // A question stays while the host instance that holds its request
        // still runs here (`screen_host`), so a host that went takes down
        // only its own questions, never a running one's, and a new host on
        // a reused process id none of an old one's; only a question asked
        // before `live` was read can go, so a host that registered after
        // keeps its own (review S7).
        self.desk_withdraw_screens(|ask| {
            ask.at_ms < before_ms
                && !ask
                    .screen_host
                    .as_ref()
                    .is_some_and(|host| live.contains(host))
        })
    }

    /// Takes down screen request `id`'s question while it waits: the
    /// desktop host no longer holds that request (it ended it, or never
    /// heard of it), so an answer could run nothing (review S5, S6).
    pub(crate) fn desk_withdraw_screen_ask(&mut self, id: &str) -> usize {
        self.desk_withdraw_screens(|ask| ask.screen.as_deref() == Some(id))
    }

    /// Takes down each screen question that waits and `gone` names.
    fn desk_withdraw_screens(&mut self, gone: impl Fn(&ThreadAsk) -> bool) -> usize {
        let waiting: Vec<(u64, u64)> = self
            .desk
            .threads
            .lines()
            .flat_map(|line| {
                line.waiting_asks()
                    .filter(|ask| ask.screen.is_some() && gone(ask))
                    .map(|ask| (line.number, ask.item))
            })
            .collect();
        for &(thread, item) in &waiting {
            if let Some(line) = self.desk.threads.line_mut(thread) {
                line.drop_ask(item);
            }
            self.desk.threads.changed(thread);
        }
        if !waiting.is_empty() {
            crate::diagnostic!(json!({
                "component": "desk",
                "kind": "desk.screen_asks_withdrawn",
                "count": waiting.len(),
            }));
            self.desk_changed();
        }
        waiting.len()
    }

    /// Where a settled screen question goes (`Core::on_screen_answer`).
    pub(crate) fn set_screen_answers(
        &mut self,
        sink: Option<std::sync::Arc<dyn Fn(crate::model::ScreenAnswer) + Send + Sync>>,
    ) {
        self.screen_answers = sink;
    }
}

impl ScreenConfirm {
    fn valid(&self) -> bool {
        let yes = self.yes.trim();
        !yes.is_empty()
            && yes.chars().count() <= SCREEN_YES_MAX
            && self.note.chars().count() <= SCREEN_LINE_MAX
            && !self.note.contains('\n')
            && self.text.chars().count() <= SCREEN_TEXT_MAX
    }

    /// The card's question: the line and the note first, then, after one
    /// empty line, the words as they are, which every screen draws apart
    /// (`askedParts`, `web/src/components/desk/bot-ask-card.tsx`).
    fn question(&self, line: &str) -> String {
        let mut question = line.to_owned();
        if !self.note.trim().is_empty() {
            question.push('\n');
            question.push_str(self.note.trim());
        }
        if !self.text.is_empty() {
            question.push_str("\n\n");
            question.push_str(&self.text);
        }
        question
    }
}

/// The longest word of a confirmation's button, in characters.
const SCREEN_YES_MAX: usize = 40;
/// The most characters of the words a confirmation card holds: the desktop
/// host cuts them at 16,000 and says so (`FINAL_TEXT_MAX`), the boxes' names
/// beside them.
const SCREEN_TEXT_MAX: usize = 20_000;
/// The longest screen request id the desktop host hands in.
const SCREEN_ID_MAX: usize = 64;
/// The longest line of what a screen step will do, in characters.
const SCREEN_LINE_MAX: usize = 200;

/// The screen question's title and its two answers (Doop ③): allow, or the
/// operator does the step themselves.
fn screen_ask_words(
    language: crate::model::InterfaceLanguage,
) -> (&'static str, &'static str, &'static str) {
    use crate::model::InterfaceLanguage::{English, Japanese, Korean, SimplifiedChinese};
    match language {
        Korean => ("화면 잠깐 써도 될까요?", "허락", "직접 할게요"),
        Japanese => ("画面を少し使ってもいいですか？", "許可", "自分でやります"),
        SimplifiedChinese => ("可以借用一下屏幕吗？", "允许", "我自己来"),
        English => (
            "May Hide use your screen for a moment?",
            "Allow",
            "I'll do it",
        ),
    }
}

/// What a confirmation card says when its words hold a project's token,
/// whose path a phone is never sent.
fn screen_path_note(language: crate::model::InterfaceLanguage) -> &'static str {
    use crate::model::InterfaceLanguage::{English, Japanese, Korean, SimplifiedChinese};
    match language {
        Korean => {
            "폰에서는 글 속 @project 표시의 경로를 가리고 보여 줘요. 이 컴퓨터에서 확인해 주세요."
        }
        Japanese => {
            "スマートフォンでは文中の@projectのパスを隠して表示します。このパソコンで確認してください。"
        }
        SimplifiedChinese => "手机上会隐藏文中 @project 的路径。请在这台电脑上确认。",
        English => {
            "A phone shows the @project in this text without its path. Check it on this computer."
        }
    }
}

/// The words `3번 더` stands as on the card it answered, in the core's
/// interface language.
pub(super) fn more_words(language: crate::model::InterfaceLanguage) -> &'static str {
    use crate::model::InterfaceLanguage::{English, Japanese, Korean, SimplifiedChinese};
    match language {
        English => "3 more exchanges",
        Korean => "3번 더 주고받기",
        Japanese => "あと3回やりとり",
        SimplifiedChinese => "再交流3次",
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::super::parent::tests::{Bot, CHILD_PANE, ended};
    use super::super::seat::{SeatReport, TurnOutcome};
    use super::super::tests::{event, listed, opened, send, sent};
    use super::super::thread_call::tests::{call, rows, started};
    use crate::desk::AdapterId;
    use crate::model::{DeskItem, DeskThreadAskKind, DeskThreadState, ScreenAsk};
    use crate::runtime::Runtime;
    use crate::workspace_control::desk_caller_id;

    const QUESTION: &str = "Merge the fix?";

    /// `hide thread ask` from `caller` on this machine.
    fn ask_as(
        runtime: &mut Runtime,
        caller: &str,
        options: &[&str],
        pane: Option<&str>,
    ) -> Result<Value, String> {
        let node = runtime.node.as_str().to_owned();
        let options: Vec<String> = options.iter().map(|option| (*option).to_owned()).collect();
        runtime
            .desk_thread_ask_command(&node, caller, QUESTION, &options, pane)
            .map(|(asked, _)| asked)
    }

    fn the_ask(items: &[DeskItem]) -> DeskItem {
        items
            .iter()
            .find(|item| matches!(item, DeskItem::Ask { .. }))
            .cloned()
            .expect("the card")
    }

    /// Mission-163, C6: another agent chosen for a thread leaves its bot's
    /// question where it is, on the thread's number: the card waits, the
    /// thread still asks, and its answer goes as the thread's next message.
    #[test]
    fn a_bots_question_stays_its_threads_across_a_switch_of_agent() {
        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::new(root.path());
        assert!(send(
            &mut bot.runtime,
            Some(1),
            json!({"text": "merge when green"})
        ));
        let (tag, _) = bot.sends().pop().expect("the turn went");
        let caller = desk_caller_id(bot.grant);
        ask_as(
            &mut bot.runtime,
            &caller,
            &["Merge", "Not yet"],
            Some(CHILD_PANE),
        )
        .unwrap();
        ended(&mut bot.runtime, 0, tag);
        let before = bot.asks();
        assert!(!before.is_empty());
        bot.runtime.test_thread_switch(1, AdapterId::PI);
        assert_eq!(bot.asks(), before, "the card waits on the thread");
        assert_eq!(bot.state(), DeskThreadState::Asking);
    }

    /// B18, B46: the bot's question is a card in its thread and one bot
    /// line in Needs You until the operator answers; a choice pressed goes
    /// to the bot as its next message, with the question and its session.
    #[test]
    fn a_bots_question_waits_as_its_card_and_line_and_the_answer_reaches_it_with_the_question() {
        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::new(root.path());
        assert!(send(
            &mut bot.runtime,
            Some(1),
            json!({"text": "merge when green"})
        ));
        let (tag, _) = bot.sends().pop().expect("the turn went");
        let caller = desk_caller_id(bot.grant);
        let asked = ask_as(
            &mut bot.runtime,
            &caller,
            &["Merge", "Not yet"],
            Some(CHILD_PANE),
        );
        assert_eq!(asked.map(|value| value["thread"].clone()), Ok(json!(1)));
        ended(&mut bot.runtime, 0, tag);
        assert_eq!(
            bot.asks(),
            [DeskThreadAskKind::Bot {
                line: QUESTION.into()
            }]
        );
        assert_eq!(bot.state(), DeskThreadState::Asking);
        let DeskItem::Ask {
            choices, session, ..
        } = the_ask(&bot.items())
        else {
            unreachable!()
        };
        assert_eq!(choices, ["Merge", "Not yet"]);
        assert!(session.is_some_and(|session| session.pane_id.ends_with(CHILD_PANE)));

        assert!(send(&mut bot.runtime, Some(1), json!({"text": "Merge"})));
        let sends = bot.sends();
        assert_eq!(sends.len(), 1, "the answer woke the bot: {sends:?}");
        let text = &sends[0].1;
        assert!(
            text.contains(&format!("\"{QUESTION}\""))
                && text.contains(CHILD_PANE)
                && text.ends_with("Merge"),
            "{text}"
        );
        assert!(bot.asks().is_empty(), "the bot line left with the answer");
        let DeskItem::Ask { answer, .. } = the_ask(&bot.items()) else {
            unreachable!()
        };
        assert_eq!(answer.map(|answer| answer.choice), Some(Some(0)));
    }

    /// Mission-156 takeover T1: Hide's screen question stands as the
    /// thread's question, in the operator's language, with the request the
    /// desktop's mini binds to; the choice pressed anywhere reaches the
    /// agent as its next message, and a bad request is refused.
    #[test]
    fn a_screen_question_waits_as_the_threads_question_with_its_request() {
        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::new(root.path());
        bot.runtime.snapshot.ui_state.interface_language = None;
        bot.runtime
            .set_system_language(Some(crate::model::InterfaceLanguage::English));
        assert!(send(
            &mut bot.runtime,
            Some(1),
            json!({"text": "검색 눌러줘"})
        ));
        let (tag, _) = bot.sends().pop().expect("the turn went");
        let caller = desk_caller_id(bot.grant);
        let node = bot.runtime.node.as_str().to_owned();
        for (id, line) in [("", "x"), (&"p".repeat(65)[..], "x")] {
            assert_eq!(
                bot.runtime
                    .desk_thread_screen_ask_command(
                        &node,
                        &caller,
                        (id, "41.1"),
                        &ScreenAsk {
                            line: line.into(),
                            ..Default::default()
                        }
                    )
                    .map(|_| ()),
                Err("invalid_request".into())
            );
        }
        let asked = bot
            .runtime
            .desk_thread_screen_ask_command(
                &node,
                &caller,
                ("p-1", "41.1"),
                &ScreenAsk {
                    line: "카카오톡 '검색'을 직접 눌러야 해요".into(),
                    language: Some(crate::model::InterfaceLanguage::Korean),
                    confirm: None,
                },
            )
            .map(|(asked, _)| asked["thread"].clone());
        assert_eq!(asked, Ok(json!(1)));
        ended(&mut bot.runtime, 0, tag);
        let DeskItem::Ask {
            question,
            choices,
            screen,
            ..
        } = the_ask(&bot.items())
        else {
            unreachable!()
        };
        assert_eq!(
            question,
            "화면 잠깐 써도 될까요? 카카오톡 '검색'을 직접 눌러야 해요"
        );
        assert_eq!(choices, ["허락", "직접 할게요"]);
        assert_eq!(screen.as_deref(), Some("p-1"));
        assert_eq!(bot.state(), DeskThreadState::Asking);

        assert!(send(&mut bot.runtime, Some(1), json!({"text": "허락"})));
        let sends = bot.sends();
        assert_eq!(sends.len(), 1, "the answer woke the bot: {sends:?}");
        assert!(sends[0].1.ends_with("허락"), "{}", sends[0].1);
        let DeskItem::Ask { answer, screen, .. } = the_ask(&bot.items()) else {
            unreachable!()
        };
        assert_eq!(answer.map(|answer| answer.choice), Some(Some(0)));
        assert_eq!(
            screen.as_deref(),
            Some("p-1"),
            "the answered card keeps its request"
        );
    }

    /// A step that is hard to undo stands as the thread's question with
    /// everything that goes with it exactly as it is, offers the act's own
    /// word and the operator doing it themselves, shows Needs You its line
    /// alone, and only that word pressed on the card allows it.
    #[test]
    fn a_hard_to_undo_step_is_asked_with_its_whole_text_and_its_own_word() {
        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::new(root.path());
        // With no explicit choice the desktop and daemon can resolve different locales.
        bot.runtime.snapshot.ui_state.interface_language = None;
        bot.runtime
            .set_system_language(Some(crate::model::InterfaceLanguage::English));
        let heard = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let into = heard.clone();
        bot.runtime
            .set_screen_answers(Some(std::sync::Arc::new(move |answer| {
                into.lock().unwrap().push(answer);
            })));
        let caller = desk_caller_id(bot.grant);
        let node = bot.runtime.node.as_str().to_owned();
        let confirm: crate::model::ScreenConfirm = serde_json::from_value(json!({
            "text": "첫 줄\n\n  둘째 줄 ",
            "note": "글을 전부 읽지 못했어요.",
            "yes": "보내기",
        }))
        .unwrap();
        let line = "카카오톡 ‘나와의 채팅’에 이 글을 보낼까요?";
        let ask = |runtime: &mut Runtime, line: &str, confirm: &crate::model::ScreenConfirm| {
            runtime
                .desk_thread_screen_ask_command(
                    &node,
                    &caller,
                    ("s-1-a", "41.1"),
                    &ScreenAsk {
                        line: line.into(),
                        language: Some(crate::model::InterfaceLanguage::Korean),
                        confirm: Some(confirm.clone()),
                    },
                )
                .map(|_| ())
        };
        for bad in [
            crate::model::ScreenConfirm {
                yes: " ".into(),
                ..confirm.clone()
            },
            crate::model::ScreenConfirm {
                text: "가".repeat(super::SCREEN_TEXT_MAX + 1),
                ..confirm.clone()
            },
        ] {
            assert_eq!(
                ask(&mut bot.runtime, line, &bad),
                Err("invalid_request".into())
            );
        }
        assert_eq!(
            ask(&mut bot.runtime, "", &confirm),
            Err("invalid_request".into())
        );
        ask(&mut bot.runtime, line, &confirm).unwrap();
        let DeskItem::Ask {
            id: card,
            question,
            choices,
            ..
        } = the_ask(&bot.items())
        else {
            unreachable!()
        };
        assert_eq!(
            question,
            format!("{line}\n글을 전부 읽지 못했어요.\n\n첫 줄\n\n  둘째 줄 ")
        );
        assert_eq!(choices, ["보내기", "직접 할게요"]);
        assert_eq!(bot.asks(), [DeskThreadAskKind::Bot { line: line.into() }]);
        assert!(send(
            &mut bot.runtime,
            Some(1),
            json!({"text": "보내기", "ask": card, "way": "choice"})
        ));
        assert!(send(
            &mut bot.runtime,
            Some(1),
            json!({"text": "and then?"})
        ));
        assert_eq!(
            heard
                .lock()
                .unwrap()
                .iter()
                .map(|answer| answer.allow)
                .collect::<Vec<_>>(),
            [true]
        );
    }

    /// Words that hold a project's token reach a phone without its path, so
    /// the card itself says that what a phone shows is not all of it.
    #[test]
    fn a_card_whose_words_a_phone_shows_otherwise_says_so() {
        for (text, told) in [
            ("경로는 @project(/a/b b) 예요", true),
            ("닫지 않은 @project(/a/b", true),
            ("그냥 글", false),
        ] {
            let root = tempfile::tempdir().unwrap();
            let mut bot = Bot::new(root.path());
            bot.runtime.snapshot.ui_state.interface_language = Some(json!("ko"));
            let caller = desk_caller_id(bot.grant);
            let node = bot.runtime.node.as_str().to_owned();
            let confirm = crate::model::ScreenConfirm {
                text: text.into(),
                note: String::new(),
                yes: "보내기".into(),
            };
            bot.runtime
                .desk_thread_screen_ask_command(
                    &node,
                    &caller,
                    ("s-1-a", "41.1"),
                    &ScreenAsk {
                        line: "보낼까요?".into(),
                        language: None,
                        confirm: Some(confirm),
                    },
                )
                .unwrap();
            let DeskItem::Ask { question, .. } = the_ask(&bot.items()) else {
                unreachable!()
            };
            assert_eq!(question.contains("경로를 가리고"), told, "{question}");
            assert!(question.ends_with(text), "this computer shows it as it is");
        }
    }

    /// What every agent is told about a step that is hard to undo: Hide
    /// confirms its own, `--final` adds one, and through an app's own
    /// command the agent asks once itself.
    #[test]
    fn the_hotkey_prompt_says_how_a_hard_to_undo_step_goes() {
        let prompt = crate::runtime::desk::with_context("보내줘", "field @s1:e2");
        for phrase in [
            "simply press its button",
            "needs_confirm",
            "`--final`",
            "saying `done` once Hide pressed it",
            "through a command or a connection ask the operator once",
            "Do only the steps the operator asked for",
            "never press send, start a new chat",
        ] {
            assert!(prompt.contains(phrase), "missing {phrase:?} in:\n{prompt}");
        }
    }

    /// Mission-156 takeover review O3: the desktop host learns how its
    /// screen request settled from the core, once: 허락 allows, any other
    /// answer (the other choice or the operator's own words) declines, and
    /// the agent asking something else first declines it too.
    #[test]
    fn a_screen_question_tells_the_host_how_it_settled() {
        use crate::model::ScreenAnswer;
        let settled = |id: &str, allow, how| ScreenAnswer {
            id: id.into(),
            thread: 1,
            allow,
            how,
        };
        // Review S1 (astra): only 허락 pressed on this card allows; the same
        // words typed in the box decline.
        for (answer, pressed, expected) in [
            ("허락", true, settled("p-1", true, "choice")),
            ("직접 할게요", true, settled("p-1", false, "choice")),
            ("허락", false, settled("p-1", false, "words")),
            ("잠깐만", false, settled("p-1", false, "words")),
        ] {
            let root = tempfile::tempdir().unwrap();
            let mut bot = Bot::new(root.path());
            bot.runtime.snapshot.ui_state.interface_language = Some(json!("ko"));
            let heard = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
            let into = heard.clone();
            bot.runtime
                .set_screen_answers(Some(std::sync::Arc::new(move |answer| {
                    into.lock().unwrap().push(answer);
                })));
            let caller = desk_caller_id(bot.grant);
            let node = bot.runtime.node.as_str().to_owned();
            bot.runtime
                .desk_thread_screen_ask_command(
                    &node,
                    &caller,
                    ("p-1", "41.1"),
                    &ScreenAsk::default(),
                )
                .unwrap();
            assert!(
                heard.lock().unwrap().is_empty(),
                "nothing settles before an answer"
            );
            let DeskItem::Ask { id: card, .. } = the_ask(&bot.items()) else {
                unreachable!()
            };
            let reply = if pressed {
                json!({"text": answer, "ask": card, "way": "choice"})
            } else {
                json!({"text": answer})
            };
            assert!(send(&mut bot.runtime, Some(1), reply));
            assert!(send(
                &mut bot.runtime,
                Some(1),
                json!({"text": "and then?"})
            ));
            assert_eq!(*heard.lock().unwrap(), [expected], "{answer} {pressed}");
        }

        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::new(root.path());
        let heard = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let into = heard.clone();
        bot.runtime
            .set_screen_answers(Some(std::sync::Arc::new(move |answer| {
                into.lock().unwrap().push(answer);
            })));
        let caller = desk_caller_id(bot.grant);
        let node = bot.runtime.node.as_str().to_owned();
        bot.runtime
            .desk_thread_screen_ask_command(&node, &caller, ("p-2", "41.1"), &ScreenAsk::default())
            .unwrap();
        ask_as(&mut bot.runtime, &caller, &["Merge"], None).unwrap();
        assert!(send(&mut bot.runtime, Some(1), json!({"text": "Merge"})));
        assert_eq!(*heard.lock().unwrap(), [settled("p-2", false, "replaced")]);
    }

    /// Mission-156 takeover review O3: once the desktop host that held a
    /// screen request quit or started again, its question waits no more,
    /// so Needs You and the phone keep no question an answer could not run;
    /// the agent's own question stays.
    #[test]
    fn a_screen_question_goes_when_its_host_went() {
        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::new(root.path());
        let caller = desk_caller_id(bot.grant);
        let node = bot.runtime.node.as_str().to_owned();
        bot.runtime
            .desk_thread_screen_ask_command(
                &node,
                &caller,
                ("s-41-a", "41.1"),
                &ScreenAsk::default(),
            )
            .unwrap();
        assert_eq!(bot.state(), DeskThreadState::Asking);
        // Verify O-V5: read, it stays a turn until answered, as a call does.
        let DeskItem::Ask { id: card, .. } = the_ask(&bot.items()) else {
            unreachable!()
        };
        assert!(event(
            &mut bot.runtime,
            "desk_thread_seen",
            json!({"thread": 1, "through": card})
        ));
        assert_eq!(
            (bot.asks().len(), bot.resting().len()),
            (1, 0),
            "read, Hide's screen question stays in 내 차례"
        );
        // Review S7 (astra): while its host runs, another host's coming or
        // going takes nothing of its question.
        let live = |hosts: &[&str]| {
            hosts
                .iter()
                .map(|host| (*host).to_owned())
                .collect::<Vec<_>>()
        };
        assert_eq!(
            bot.runtime
                .desk_withdraw_screen_asks(&live(&["41.1", "4.1"]), u64::MAX),
            0
        );
        // A question asked after the hosts were read stays: its host may
        // have registered since.
        assert_eq!(bot.runtime.desk_withdraw_screen_asks(&[], 0), 0);
        // A new host on the same process id is another instance.
        assert_eq!(
            bot.runtime
                .desk_withdraw_screen_asks(&live(&["41.2", "4.1"]), u64::MAX),
            1
        );
        assert!(bot.asks().is_empty());
        assert_eq!(bot.runtime.desk_withdraw_screen_asks(&[], u64::MAX), 0);

        ask_as(&mut bot.runtime, &caller, &["Merge"], None).unwrap();
        assert_eq!(bot.runtime.desk_withdraw_screen_asks(&[], u64::MAX), 0);
        assert_eq!(bot.asks().len(), 1, "the agent's own question stays");

        // Review S5, S6: a request its running host no longer holds takes
        // its question down by its id, and no other.
        bot.runtime
            .desk_thread_screen_ask_command(
                &node,
                &caller,
                ("s-41-b", "41.1"),
                &ScreenAsk::default(),
            )
            .unwrap();
        assert_eq!(bot.runtime.desk_withdraw_screen_ask("s-41-x"), 0);
        assert_eq!(bot.runtime.desk_withdraw_screen_ask("s-41-b"), 1);
        assert!(bot.asks().is_empty());
    }

    /// PRD Hide Bot 2 B52: a bot's question card answered counts once, by
    /// a choice or by words of the operator's own, and a second reply to
    /// the thread answers no card and counts nothing.
    #[test]
    fn an_answered_card_counts_once_by_its_way() {
        use crate::product_analytics::{ActiveSurface, AnswerWay, DeskBotKind, Event};
        let answered = |way| Event::DeskAskAnswered {
            bot: DeskBotKind::Hide,
            way,
            surface: ActiveSurface::Desktop,
        };
        for (answer, way) in [
            ("Merge", AnswerWay::Choice),
            ("wait for CI", AnswerWay::Direct),
        ] {
            let root = tempfile::tempdir().unwrap();
            let mut bot = Bot::new(root.path());
            let statistics =
                std::sync::Arc::new(crate::runtime::tests::RecordedStatistics::default());
            bot.runtime.install_product_analytics(statistics.clone());
            let caller = desk_caller_id(bot.grant);
            ask_as(&mut bot.runtime, &caller, &["Merge", "Not yet"], None).unwrap();
            statistics.take();
            assert!(send(&mut bot.runtime, Some(1), json!({"text": answer})));
            assert!(send(
                &mut bot.runtime,
                Some(1),
                json!({"text": "and then?"})
            ));
            let counted: Vec<Event> = statistics
                .take()
                .into_iter()
                .filter(|event| matches!(event, Event::DeskAskAnswered { .. }))
                .collect();
            assert_eq!(counted, [answered(way)], "{answer}");
        }
    }

    /// B18: the thread holds one question, the one its agent needs now: a
    /// new one takes the place of one still waiting, whose card waits no
    /// more, and the answer then answers the new one.
    /// Only the whole name of a question is one: words that start with a
    /// pull request's number are a question.
    #[test]
    fn a_question_is_named_by_its_name_alone() {
        assert_eq!(super::named_question("#1:5"), Some((1, 5)));
        assert_eq!(super::named_question("#1:5:12"), Some((1, 5)));
        for words in [
            "#4398: merge it?",
            "#1:5 merge it?",
            "#1",
            "1:5",
            "#1:5:",
            "#1:5:2:3",
        ] {
            assert_eq!(super::named_question(words), None, "{words}");
        }
    }

    #[test]
    fn a_new_question_takes_the_place_of_one_still_waiting() {
        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::new(root.path());
        assert!(send(&mut bot.runtime, Some(1), json!({"text": "go on"})));
        let (tag, _) = bot.sends().pop().expect("the turn went");
        let caller = desk_caller_id(bot.grant);
        ask_as(&mut bot.runtime, &caller, &["Trust it"], None).unwrap();
        let node = bot.runtime.node.as_str().to_owned();
        bot.runtime
            .desk_thread_ask_command(&node, &caller, "Which greeting?", &[], Some(CHILD_PANE))
            .unwrap();
        ended(&mut bot.runtime, 0, tag);
        assert_eq!(
            bot.asks(),
            [DeskThreadAskKind::Bot {
                line: "Which greeting?".into()
            }]
        );
        let cards: Vec<(String, bool)> = bot
            .items()
            .into_iter()
            .filter_map(|item| match item {
                DeskItem::Ask {
                    question, replaced, ..
                } => Some((question, replaced)),
                _ => None,
            })
            .collect();
        assert_eq!(
            cards,
            [(QUESTION.into(), true), ("Which greeting?".into(), false)]
        );

        assert!(send(&mut bot.runtime, Some(1), json!({"text": "Hello"})));
        let text = bot.sends().pop().expect("the answer went").1;
        assert!(
            text.contains("\"Which greeting?\"") && text.ends_with("Hello"),
            "{text}"
        );
        let answered: Vec<bool> = bot
            .items()
            .into_iter()
            .filter_map(|item| match item {
                DeskItem::Ask { answer, .. } => Some(answer.is_some()),
                _ => None,
            })
            .collect();
        assert_eq!(
            answered,
            [false, true],
            "the replaced card stays unanswered"
        );
    }

    /// B46: words of the operator's own answer the card as a choice does.
    #[test]
    fn the_operators_own_words_answer_the_card_as_a_choice_does() {
        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::new(root.path());
        assert!(send(
            &mut bot.runtime,
            Some(1),
            json!({"text": "merge when green"})
        ));
        let (tag, _) = bot.sends().pop().expect("the turn went");
        ask_as(
            &mut bot.runtime,
            &desk_caller_id(bot.grant),
            &["Merge"],
            None,
        )
        .unwrap();
        ended(&mut bot.runtime, 0, tag);

        assert!(send(
            &mut bot.runtime,
            Some(1),
            json!({"text": "Wait for Monday"})
        ));
        let text = bot.sends().pop().expect("the answer went").1;
        assert!(
            text.contains(QUESTION) && text.ends_with("Wait for Monday"),
            "{text}"
        );
        let DeskItem::Ask { answer, .. } = the_ask(&bot.items()) else {
            unreachable!()
        };
        let answer = answer.expect("answered");
        assert_eq!(
            (answer.choice, answer.text.as_str()),
            (None, "Wait for Monday")
        );
    }

    /// B18, D-34: only a Hide Bot thread's agent in its seat asks, and only
    /// about a session it started; a refused ask leaves nothing.
    #[test]
    fn only_a_bot_in_its_seat_asks_and_only_about_its_own_sessions() {
        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::new(root.path());
        assert_eq!(
            ask_as(&mut bot.runtime, "w1:p9", &[], None),
            Err("desk_ask_not_bot".into())
        );
        assert_eq!(
            ask_as(&mut bot.runtime, &desk_caller_id(bot.grant + 99), &[], None),
            Err("desk_not_running".into())
        );
        assert_eq!(
            ask_as(
                &mut bot.runtime,
                &desk_caller_id(bot.grant),
                &[],
                Some("w1:p9")
            ),
            Err(crate::access::DESK_NOT_OWN_PANE.into())
        );
        assert!(bot.asks().is_empty());
        assert!(
            !bot.items()
                .iter()
                .any(|item| matches!(item, DeskItem::Ask { .. }))
        );
    }

    /// B18: the card and the bot line stay across a start until answered.
    #[test]
    fn a_waiting_question_stays_across_a_start_until_answered() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = started(root.path());
        call(&mut runtime, json!({"send": {"text": "deploy?"}})).unwrap();
        let tag = sent(&received).tag;
        let grant = opened(&mut runtime, AdapterId::CLAUDE);
        ask_as(&mut runtime, &desk_caller_id(grant), &["Deploy"], None).unwrap();
        runtime.test_seat_report(SeatReport::TurnEnded {
            tag,
            outcome: TurnOutcome::Done,
        });
        drop((runtime, received));

        let (mut runtime, received) = started(root.path());
        assert_eq!(rows(&runtime)[0]["state"], "asking");
        let asks = &runtime
            .snapshot
            .desk_threads
            .as_deref()
            .expect("threads")
            .asks;
        assert_eq!(
            asks.iter().map(|ask| ask.ask.clone()).collect::<Vec<_>>(),
            [DeskThreadAskKind::Bot {
                line: QUESTION.into()
            }]
        );
        call(
            &mut runtime,
            json!({"send": {"thread": 1, "text": "Deploy"}}),
        )
        .unwrap();
        assert!(sent(&received).text.contains(QUESTION));
        assert_ne!(rows(&runtime)[0]["state"], "asking");
    }

    /// The id of the card that asks `question`.
    fn card_of(items: &[DeskItem], question: &str) -> u64 {
        items
            .iter()
            .find_map(|item| match item {
                DeskItem::Ask {
                    id,
                    question: asked,
                    ..
                } if asked == question => Some(*id),
                _ => None,
            })
            .expect("the card")
    }

    /// Review round 1, S2 (B18, B46): a choice pressed on a card a newer
    /// question replaced, or on one already answered from another screen,
    /// answers nothing and queues nothing; the card that waits takes it,
    /// once.
    #[test]
    fn a_choice_on_a_card_that_no_longer_waits_answers_nothing() {
        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::new(root.path());
        assert!(send(&mut bot.runtime, Some(1), json!({"text": "go on"})));
        let (tag, _) = bot.sends().pop().expect("the turn went");
        let caller = desk_caller_id(bot.grant);
        ask_as(&mut bot.runtime, &caller, &["Merge"], None).unwrap();
        let node = bot.runtime.node.as_str().to_owned();
        bot.runtime
            .desk_thread_ask_command(&node, &caller, "Which greeting?", &[], None)
            .unwrap();
        ended(&mut bot.runtime, 0, tag);
        let old = card_of(&bot.items(), QUESTION);
        let new = card_of(&bot.items(), "Which greeting?");

        assert!(!send(
            &mut bot.runtime,
            Some(1),
            json!({"text": "Merge", "ask": old})
        ));
        assert!(bot.sends().is_empty(), "nothing went");
        assert_eq!(
            bot.asks(),
            [DeskThreadAskKind::Bot {
                line: "Which greeting?".into()
            }]
        );
        assert!(send(
            &mut bot.runtime,
            Some(1),
            json!({"text": "Hello", "ask": new})
        ));
        let text = bot.sends().pop().expect("the answer went").1;
        assert!(text.contains("\"Which greeting?\""), "{text}");
        assert!(
            !send(
                &mut bot.runtime,
                Some(1),
                json!({"text": "Hello", "ask": new})
            ),
            "a second press on the answered card is refused"
        );
    }

    /// Review round 1, S2 and Claude m2 (B18): words pressed on the card
    /// are its answer whatever they look like, while an agent command typed
    /// in the box while a card waits still runs as a command and leaves the
    /// card waiting.
    #[test]
    fn a_command_typed_while_a_card_waits_stays_a_command_and_a_card_press_is_words() {
        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::new(root.path());
        listed(&mut bot.runtime, AdapterId::CLAUDE, &["compact"]);
        assert!(send(&mut bot.runtime, Some(1), json!({"text": "go on"})));
        let (tag, _) = bot.sends().pop().expect("the turn went");
        ask_as(&mut bot.runtime, &desk_caller_id(bot.grant), &[], None).unwrap();
        ended(&mut bot.runtime, 0, tag);
        let card = card_of(&bot.items(), QUESTION);

        assert!(send(&mut bot.runtime, Some(1), json!({"text": "/compact"})));
        let (tag, text) = bot.sends().pop().expect("the command went");
        assert_eq!(text, "/compact");
        assert_eq!(
            bot.asks(),
            [DeskThreadAskKind::Bot {
                line: QUESTION.into()
            }],
            "the card still waits"
        );
        ended(&mut bot.runtime, 0, tag);

        assert!(send(
            &mut bot.runtime,
            Some(1),
            json!({"text": "/compact", "ask": card})
        ));
        let text = bot.sends().pop().expect("the answer went").1;
        assert!(
            text.contains(&format!("\"{QUESTION}\"")) && text.ends_with("/compact"),
            "{text}"
        );
        assert!(bot.asks().is_empty());
    }

    /// Review round 1, S3 (B18): the waiting card outlives the
    /// conversation's cap, and an answer carries its question to the agent
    /// from the line's record even once its card is gone.
    #[test]
    fn the_waiting_card_outlives_the_cap_and_the_answer_keeps_its_question_without_it() {
        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::new(root.path());
        assert!(send(&mut bot.runtime, Some(1), json!({"text": "go on"})));
        let (tag, _) = bot.sends().pop().expect("the turn went");
        ask_as(
            &mut bot.runtime,
            &desk_caller_id(bot.grant),
            &["Merge"],
            Some(CHILD_PANE),
        )
        .unwrap();
        ended(&mut bot.runtime, 0, tag);
        let card = card_of(&bot.items(), QUESTION);
        let body = bot.runtime.desk.threads.body_mut(1).unwrap();
        for _ in 0..crate::desk::MAX_ITEMS + 3 {
            let id = body.conversation.next_id();
            body.conversation.push(DeskItem::Notice {
                id,
                notice: crate::model::DeskNotice::CommandLeftOut,
                agent: None,
                detail: None,
                bot: None,
                limit: None,
            });
        }
        assert_eq!(card_of(&bot.items(), QUESTION), card, "the card stayed");

        // The card goes (a body whose file was lost): the line's record
        // still answers with the question and its session.
        let body = bot.runtime.desk.threads.body_mut(1).unwrap();
        body.conversation
            .items
            .retain(|item| !matches!(item, DeskItem::Ask { .. }));
        assert!(send(&mut bot.runtime, Some(1), json!({"text": "Merge"})));
        let text = bot.sends().pop().expect("the answer went").1;
        assert!(
            text.contains(&format!("\"{QUESTION}\""))
                && text.contains(CHILD_PANE)
                && text.ends_with("Merge"),
            "{text}"
        );
    }

    /// Review round 2, S3 (B18, B46): an answer is written in the body before
    /// the index lets its question go; when a stop cut the index's write, the
    /// body read again settles it, so Needs You drops the question, the
    /// answer reaches the agent once, and a second press on the card is
    /// refused.
    #[test]
    fn an_answer_whose_index_a_stop_cut_is_taken_once() {
        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::new(root.path());
        assert!(send(&mut bot.runtime, Some(1), json!({"text": "go on"})));
        let (tag, _) = bot.sends().pop().expect("the turn went");
        ask_as(
            &mut bot.runtime,
            &desk_caller_id(bot.grant),
            &["Merge"],
            None,
        )
        .unwrap();
        ended(&mut bot.runtime, 0, tag);
        let stale = bot.runtime.desk.threads.line(1).unwrap().ask.clone();
        let card = stale.as_ref().expect("its question waits").item;
        assert!(send(
            &mut bot.runtime,
            Some(1),
            json!({"text": "Merge", "ask": card})
        ));
        let answered = bot.sends();
        assert_eq!(answered.len(), 1, "the answer went once");

        // The index as the stop left it, naming the question, and the body
        // that holds the answer read again.
        let body = bot.runtime.desk.threads.body(1).unwrap().clone();
        assert_eq!(body.settled_ask, card);
        bot.runtime.desk.threads.drop_body(1);
        bot.runtime.desk.threads.line_mut(1).unwrap().ask = stale;
        bot.runtime.desk.threads.install_body(body);
        assert!(bot.runtime.desk.threads.line(1).unwrap().ask.is_none());
        assert!(bot.asks().is_empty(), "Needs You no longer asks");
        assert!(
            !send(
                &mut bot.runtime,
                Some(1),
                json!({"text": "Merge", "ask": card})
            ),
            "a second press on the answered card is refused"
        );
        assert!(bot.sends().is_empty(), "nothing went again");
    }

    /// The thread's open question as its seat's prompt hook adds it, by the
    /// path a pane agent's open questions take (ADR 0068).
    fn given(bot: &Bot) -> Option<String> {
        let node = bot.runtime.node.as_str().to_owned();
        bot.runtime
            .asks_give_scope(&node, &desk_caller_id(bot.grant), "seat-session")
            .and_then(|scope| scope.context())
    }

    /// Thread 1's bot asked [`QUESTION`] in a turn that ended; its line's id.
    fn asked(bot: &mut Bot) -> String {
        assert!(send(&mut bot.runtime, Some(1), json!({"text": "merge?"})));
        let (tag, _) = bot.sends().pop().expect("the turn went");
        ask_as(
            &mut bot.runtime,
            &desk_caller_id(bot.grant),
            &["Merge"],
            None,
        )
        .unwrap();
        ended(&mut bot.runtime, 0, tag);
        assert!(
            !bot.runtime.desk_conductor_rests(1),
            "an open operator question holds off the safety net"
        );
        let section = bot
            .runtime
            .snapshot
            .desk_threads
            .as_deref()
            .expect("threads");
        section.asks[0].id.clone()
    }

    fn fold(bot: &mut Bot, id: &str, status: &str) -> bool {
        super::super::tests::event(
            &mut bot.runtime,
            "desk_ask_fold",
            json!({"ids": [id], "status": status}),
        )
    }

    /// final.html 4, rows 2: the bot's question read leaves Needs You and
    /// stays the thread's, over its input box and in the list its bot reads
    /// at each prompt; marked unread it comes back. Folded with x it is off
    /// both and the thread rests; opened again it is the thread's question
    /// again; answered it is gone. A fold names the question the thread
    /// holds, and an open one it folded.
    #[test]
    fn a_read_question_stays_the_threads_and_its_bots_until_answered_or_folded() {
        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::new(root.path());
        let id = asked(&mut bot);
        let question = DeskThreadAskKind::Bot {
            line: QUESTION.into(),
        };
        let line = format!("your question: \"{QUESTION}\"");
        assert!(given(&bot).is_some_and(|text| text.contains(&line)));

        let seen = |bot: &mut Bot, payload: Value| {
            assert!(super::super::tests::event(
                &mut bot.runtime,
                "desk_thread_seen",
                payload
            ));
        };
        seen(&mut bot, json!({"thread": 1}));
        assert_eq!(
            (bot.asks(), bot.resting()),
            (vec![], vec![question.clone()])
        );
        assert!(given(&bot).is_some_and(|text| text.contains(&line)));
        // Its page names it for the tray over the reply box, where `×`
        // folds it.
        let page = super::super::tests::page(&bot.runtime);
        assert_eq!(page.question.map(|ask| ask.id), Some(id.clone()));
        assert!(page.question_folds);
        seen(&mut bot, json!({"thread": 1, "unread": true}));
        assert_eq!(
            (bot.asks(), bot.resting()),
            (vec![question.clone()], vec![])
        );
        seen(&mut bot, json!({"thread": 1}));

        assert!(fold(&mut bot, &id, "dismissed"));
        assert_eq!((bot.asks(), bot.resting()), (vec![], vec![]));
        assert_eq!(bot.state(), DeskThreadState::Done);
        assert_eq!(given(&bot), None);
        // Its card draws folded in every window and on the phone, from the
        // page: the fold is the core's, not a window's.
        let card: u64 = id.rsplit(':').next().unwrap().parse().unwrap();
        let page = super::super::tests::page(&bot.runtime);
        assert_eq!((page.question, page.folded_asks), (None, vec![card]));
        assert!(!fold(&mut bot, &id, "dismissed"), "it is folded already");

        assert!(fold(&mut bot, &id, "open"));
        assert!(
            super::super::tests::page(&bot.runtime)
                .folded_asks
                .is_empty()
        );
        assert_eq!((bot.asks(), bot.resting()), (vec![], vec![question]));
        assert_eq!(bot.state(), DeskThreadState::Asking);
        assert!(!fold(&mut bot, &id, "open"), "it is open already");
        assert!(
            !fold(&mut bot, "desk:1:999", "dismissed"),
            "not its question"
        );

        assert!(send(&mut bot.runtime, Some(1), json!({"text": "Merge"})));
        assert_eq!((bot.asks(), bot.resting()), (vec![], vec![]));
        assert_eq!(given(&bot), None);
    }

    /// Operator report 2026-12-22: a reply that came after the question the
    /// operator read lit the bot's green dot while no list held a line to
    /// read, and opening the bot's room left it lit. The thread is one to
    /// read until that reply is read, there alone, and then its question
    /// rests again; the dot, the counts and the lists say the same at each
    /// step, whichever way it is read.
    #[test]
    fn a_reply_after_a_read_question_is_a_line_to_read_as_its_bots_dot_says() {
        use crate::agent_state::RowMark;
        let stands = |bot: &Bot| {
            let section = bot.runtime.snapshot.desk_threads.as_deref().unwrap();
            let own = &section.bots[0];
            let row = &section.rows[0];
            assert_eq!(
                own.unread,
                !section.reads.is_empty(),
                "the dot and the list"
            );
            assert_eq!(section.unread, own.unread);
            assert_eq!(own.counts, section.counts);
            assert_eq!(own.counts.reads as usize, section.reads.len());
            (section.reads.clone(), row.mark, row.mark_read)
        };
        for read in [json!({"thread": 1}), json!({"bot": "hide"})] {
            let root = tempfile::tempdir().unwrap();
            let mut bot = Bot::new(root.path());
            asked(&mut bot);
            let question = DeskThreadAskKind::Bot {
                line: QUESTION.into(),
            };
            assert_eq!(stands(&bot), (vec![], RowMark::Turn, false));
            assert!(event(&mut bot.runtime, "desk_thread_seen", read.clone()));
            assert_eq!(bot.resting(), std::slice::from_ref(&question));
            assert_eq!(stands(&bot), (vec![], RowMark::Turn, true));

            // Its session's letter wakes it: at work it is no line to read,
            // its new reply is.
            bot.letter("report", "The tests pass.");
            let (tag, _) = bot.sends().pop().expect("the letter woke it");
            bot.runtime.test_seat_report(SeatReport::Text {
                tag,
                text: "The tests pass; the merge still waits on you.".into(),
            });
            bot.runtime.compose_desk_threads();
            assert_eq!(stands(&bot).0, Vec::<u64>::new());
            ended(&mut bot.runtime, 0, tag);
            assert_eq!(stands(&bot), (vec![1], RowMark::Unread, false));
            bot.runtime
                .test_thread_judged(1, crate::labels::analysis::LabelEnd::Done);
            assert_eq!(stands(&bot), (vec![1], RowMark::Done, false));
            assert_eq!((bot.asks(), bot.resting()), (vec![], vec![]));
            assert_eq!(bot.state(), DeskThreadState::Asking, "it still waits");
            // Off, no list takes it, and its question is drawn read.
            bot.runtime.test_desk_stored().settings.enabled = false;
            bot.runtime.compose_desk_threads();
            assert_eq!(stands(&bot), (vec![], RowMark::Turn, true));
            bot.runtime.test_desk_stored().settings.enabled = true;
            bot.runtime.compose_desk_threads();

            assert!(event(&mut bot.runtime, "desk_thread_seen", read));
            assert_eq!(stands(&bot), (vec![], RowMark::Turn, true));
            assert_eq!((bot.asks(), bot.resting()), (vec![], vec![question]));
        }
    }

    /// final.html 4, row 3: a card that waits stays in Needs You, read or
    /// not, until allowed or refused; it is no question to fold, and not on
    /// the list its bot reads.
    #[test]
    fn an_approval_stays_in_needs_you_read_or_not_until_allowed() {
        use super::super::tests::{claude_options, permission_with};
        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::new(root.path());
        assert!(send(&mut bot.runtime, Some(1), json!({"text": "clean up"})));
        bot.sends();
        crate::runtime::desk::tests::ask_permission(&mut bot.runtime);
        bot.runtime.test_seat_report(permission_with(
            bot.grant,
            "rm -rf /tmp/x",
            claude_options(),
        ));
        let card = bot
            .items()
            .iter()
            .find_map(|item| match item {
                DeskItem::Approval { id, .. } => Some(*id),
                _ => None,
            })
            .expect("the card");
        let approval = DeskThreadAskKind::Approval {
            card: crate::model::DeskCardKind::Command,
        };
        assert_eq!(bot.asks(), std::slice::from_ref(&approval));

        assert!(event(
            &mut bot.runtime,
            "desk_thread_seen",
            json!({"thread": 1, "through": card})
        ));
        assert_eq!(bot.asks(), [approval]);
        assert!(!fold(&mut bot, &format!("desk:1:{card}"), "dismissed"));
        assert_eq!(given(&bot), None);

        assert!(event(
            &mut bot.runtime,
            "desk_approval",
            json!({"id": card, "option": "allow-once"})
        ));
        assert!(bot.asks().is_empty());
    }

    /// A sign-in the thread's session waits on, a person's step (B17).
    fn sign_in(row: &mut crate::model::SidebarAgentSnapshot) {
        row.set_activity("working");
        row.human_turn = Some(crate::model::HumanTurnLead {
            id: "h1".into(),
            kind: crate::coordination::human_turn::HumanKind::Auth,
            place: "github.com/login".into(),
            pane_id: CHILD_PANE.into(),
            title: "child-fix".into(),
            device_id: None,
            since_unix_ms: Some(3_000),
            own: true,
        });
    }

    fn signing_in(bot: &Bot) -> bool {
        matches!(
            bot.asks().as_slice(),
            [DeskThreadAskKind::Session { line, .. }] if line == "github.com/login"
        )
    }

    /// The operator reads thread 1 through its newest item.
    fn seen(bot: &mut Bot) {
        super::super::tests::event(&mut bot.runtime, "desk_thread_seen", json!({"thread": 1}));
        let line = bot.runtime.desk.threads.line(1).unwrap();
        let newest = line.newest_read();
        assert!(
            newest.is_none() || line.question_read(newest),
            "read through"
        );
    }

    /// Review round 1, S1: neither a question of the bot's own the operator
    /// read nor one they folded hides what its session waits on a person
    /// for: the sign-in stands in 내 차례 and first in the tray, the read
    /// question under it (with-hide/hide#3838), and under a folded one a
    /// reply Hide AI reads as a question comes too.
    #[test]
    fn a_read_or_folded_own_question_never_hides_a_step_its_session_waits_on() {
        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::new(root.path());
        let id = asked(&mut bot);
        seen(&mut bot);
        bot.row(sign_in);
        assert!(signing_in(&bot), "{:?}", bot.asks());
        assert_eq!(bot.state(), DeskThreadState::Asking);
        let page = super::super::tests::page(&bot.runtime);
        let first = page.question.map(|ask| ask.ask);
        assert_eq!(first, bot.asks().first().cloned(), "the sign-in first");
        assert!(page.question_folds);
        assert_eq!(page.held_question.map(|ask| ask.id), Some(id.clone()));

        assert!(fold(&mut bot, &id, "dismissed"));
        assert!(signing_in(&bot), "{:?}", bot.asks());
        let page = super::super::tests::page(&bot.runtime);
        assert_eq!(
            page.question.map(|ask| ask.ask),
            bot.asks().first().cloned()
        );
        assert_eq!(page.held_question, None, "folded");

        bot.row(|_| {});
        assert!(bot.asks().is_empty());
        bot.runtime.test_thread_reply(1, 50);
        bot.runtime.desk.threads.line_mut(1).unwrap().verdict =
            Some(crate::desk::thread_store::ThreadVerdict {
                reply: 50,
                line: "Ship it?".into(),
                question: true,
                end: None,
                ids: Vec::new(),
            });
        bot.runtime.compose_desk_threads();
        let verdict = DeskThreadAskKind::Question {
            line: "Ship it?".into(),
        };
        assert!(
            bot.asks().contains(&verdict) || bot.resting().contains(&verdict),
            "{:?} {:?}",
            bot.asks(),
            bot.resting()
        );
        assert_eq!(bot.state(), DeskThreadState::Asking);
    }

    /// What a session waits on a person for stays in 내 차례 and in the tray
    /// when read (with-hide/hide#3838), is not on the bot's list, and folds
    /// with `×` (`dismissed`) until brought back with `되돌리기` (`open`).
    #[test]
    fn a_step_its_session_waits_on_stays_until_folded_and_reopens() {
        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::new(root.path());
        bot.row(sign_in);
        assert!(signing_in(&bot));
        seen(&mut bot);
        assert!(signing_in(&bot), "read, it stays");
        let page = super::super::tests::page(&bot.runtime);
        assert_eq!(
            page.question.map(|ask| ask.id).as_deref(),
            Some("desk:1:3000")
        );
        assert!(page.question_folds);
        assert_eq!(given(&bot), None);

        assert!(fold(&mut bot, "desk:1:3000", "dismissed"));
        assert!(bot.asks().is_empty());
        assert!(bot.resting().is_empty());
        assert_eq!(super::super::tests::page(&bot.runtime).question, None);

        assert!(fold(&mut bot, "desk:1:3000", "open"));
        assert!(signing_in(&bot));
        assert_eq!(
            super::super::tests::page(&bot.runtime)
                .question
                .map(|ask| ask.id)
                .as_deref(),
            Some("desk:1:3000")
        );
    }

    /// `답하기` quotes the question over the operator's words: the agent is
    /// handed both, and the card keeps the words alone.
    #[test]
    fn an_answer_that_quotes_its_question_is_kept_on_the_card_as_its_words() {
        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::new(root.path());
        asked(&mut bot);
        let card = card_of(&bot.items(), QUESTION);
        assert!(send(
            &mut bot.runtime,
            Some(1),
            json!({"text": format!("> [Replied to a question](#item-{card})\n> {QUESTION}\n\nMerge it")})
        ));
        let text = bot.sends().pop().expect("the answer went").1;
        assert!(text.contains("answered your question"), "{text}");
        assert!(text.contains("Merge it"), "{text}");
        let kept = bot
            .items()
            .into_iter()
            .find_map(|item| match item {
                DeskItem::Ask { id, answer, .. } if id == card => answer,
                _ => None,
            })
            .expect("the card is answered");
        assert_eq!(kept.text, "Merge it");
    }

    /// Review round 1 (`desk_answer_ask`), decided: a folded question is
    /// put away, not answered: a message from the box goes as it is and
    /// leaves it folded, and a press on its card still answers it, its fold
    /// going with it.
    #[test]
    fn a_folded_question_is_answered_from_its_card_only() {
        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::new(root.path());
        let id = asked(&mut bot);
        assert!(fold(&mut bot, &id, "dismissed"));
        assert!(send(
            &mut bot.runtime,
            Some(1),
            json!({"text": "Something else"})
        ));
        let (tag, text) = bot.sends().pop().expect("it went");
        assert!(!text.contains("answered your question"), "{text}");
        ended(&mut bot.runtime, 0, tag);
        let card = card_of(&bot.items(), QUESTION);
        assert!(bot.runtime.desk.threads.line(1).unwrap().folds(card));

        assert!(send(
            &mut bot.runtime,
            Some(1),
            json!({"text": "Merge", "ask": card})
        ));
        let text = bot.sends().pop().expect("the answer went").1;
        assert!(text.contains("answered your question"), "{text}");
        let line = bot.runtime.desk.threads.line(1).unwrap();
        assert!(line.ask.is_none() && !line.folds(card));
    }
}
