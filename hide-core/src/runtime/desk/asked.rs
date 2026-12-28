//! A bot of this machine at work for a thread of another device (PRD
//! bot-other-device, ADR 0072): the working core's half. The thread, its
//! words and its count are the calling core's (`runtime/desk/away.rs` there);
//! here are the bots it may call, the hidden seat one works in and how each
//! message it was handed ended.
//!
//! The seat is a guest's seat of this machine in every way but whose thread
//! it is for: a line of its own on no list, in its bot's folder, with its
//! Memory and agent, under the same seat caps (ADR 0068, ADR 0071).

use hide_desk::permission::ChoiceKind;
use hide_peer_protocol::bots::{self, Bot, SeatNow, SeatState};
use hide_peer_protocol::core::CoreMessage;
use serde_json::json;

use super::Order;
use crate::desk::thread_store::ThreadLine;
use crate::desk::thread_store::away::{AskedEnd, AskedSeat, ELSEWHERE};
use crate::latest_file::Written;
use crate::model::{
    DeskAgentState, DeskApprovalState, DeskCardKind, DeskItem, DeskOption, DeskReplyState,
    DeskThreadOpener, DeskTurnLine,
};
use crate::peer_machines::{PeerMachine, PeerOpenedBy};
use crate::runtime::Runtime;
use crate::workspace_control::Caller;

/// The hidden seats kept for the threads of other devices, together. Past it
/// the one that rested longest goes; with every one at work a new one is
/// refused `desk_posts_full`.
pub(super) const ASKED_SEATS_MAX: usize = crate::desk::thread_store::MAX_THREADS;

/// Why another device refused something, as the code it named: a peer's own
/// words are neither shown, handed to an agent nor logged.
fn told_code(code: &str) -> &str {
    if bots::valid_code(code) {
        code
    } else {
        "invalid_response"
    }
}

/// This machine's Hide started a moment ago and has not read yet what the
/// message needs: whether Hide Bot runs, or whether its bot's agent can.
const STARTING: &str = "desk_starting";
/// The bots of this machine could not be read, which says nothing of one.
const BOTS_UNREADABLE: &str = "desk_bots_unreadable";
/// A card or a question no longer waits: it was answered, or its turn ended.
pub(super) const NOT_WAITING: &str = "desk_ask_not_waiting";

/// A failure of this machine's own store, a start that has not read it all
/// yet, or a stop on its way to the seat, which says nothing of a message: it
/// is not answered, and comes again.
pub(crate) fn passes(code: &str) -> bool {
    matches!(
        code,
        "desk_thread_unavailable"
            | "desk_threads_unreadable"
            | "desk_thread_unsaved"
            | STARTING
            | BOTS_UNREADABLE
            | super::away::STOPPING
    )
}

/// What a hidden seat was last told to do, as the calling core was told it.
#[derive(Clone, Debug)]
pub(super) struct SeatTold {
    /// Which doing it is since this start ([`bots::seat_now_id`]).
    n: u64,
    now: SeatNow,
    taken: bool,
}

/// What the devices that open this one are told of its bots, as last
/// composed: the bots, and each hidden seat's doing by its line.
#[derive(Default)]
pub(super) struct Asked {
    /// When this start told the first, which names its doings apart from
    /// another start's.
    start: u64,
    bots: Vec<Bot>,
    seats: std::collections::BTreeMap<u64, SeatTold>,
}

/// The id of the card or the question that came at `at_ms` as item `item` of
/// a hidden seat, as its calling core names it: the time keeps it apart from
/// one a stop lost before its item was on disk.
fn ask_id(item: u64, at_ms: u64) -> String {
    format!("{item}.{at_ms}")
}

/// The longest a card crosses with: half of what a seat's telling holds
/// ([`SeatNow::valid`]), so the words before it and a question always fit
/// beside it.
const CROSSING_CARD_BYTES: usize = hide_peer_protocol::frame::MAX_MESSAGE / 4;

/// An approval as it crosses to the thread its seat works for, whole: none
/// for one a message cannot carry whole, since a person allows only what
/// they can read.
pub(super) fn crossing_card(
    id: String,
    (kind, command): (DeskCardKind, &str),
    (folder, reason): (Option<&str>, Option<&str>),
    (runs, plan_runs): (&[String], &[String]),
    options: &[DeskOption],
) -> Option<bots::Card> {
    let whole = |text: &str| {
        let text = text.replace("\r\n", "\n");
        (bots::words(&text, bots::MAX_CARD_TEXT_BYTES) == text).then_some(text)
    };
    let part = |text: Option<&str>| match text {
        Some(text) => whole(text).map(Some),
        None => Some(None),
    };
    let lines = |lines: &[String]| lines.iter().map(|line| whole(line)).collect::<Option<_>>();
    let card = bots::Card {
        id,
        kind: match kind {
            DeskCardKind::Command => bots::CardKind::Command,
            DeskCardKind::Edit => bots::CardKind::Edit,
            DeskCardKind::Read => bots::CardKind::Read,
            DeskCardKind::Other => bots::CardKind::Other,
        },
        command: whole(command)?,
        folder: part(folder)?,
        reason: part(reason)?,
        runs: lines(runs)?,
        plan_runs: lines(plan_runs)?,
        options: options
            .iter()
            .map(|option| bots::Choice {
                id: option.id.clone(),
                kind: match option.kind {
                    ChoiceKind::AllowOnce => bots::ChoiceKind::AllowOnce,
                    ChoiceKind::AllowAlways => bots::ChoiceKind::AllowAlways,
                    ChoiceKind::RejectOnce => bots::ChoiceKind::RejectOnce,
                    ChoiceKind::RejectAlways => bots::ChoiceKind::RejectAlways,
                    ChoiceKind::Other => bots::ChoiceKind::Other,
                },
                name: bots::label(&option.name, bots::MAX_NAME_CHARS),
            })
            .collect(),
    };
    let whole = card.valid()
        && serde_json::to_vec(&card).is_ok_and(|bytes| bytes.len() <= CROSSING_CARD_BYTES);
    whole.then_some(card)
}

/// Whether `doing` says nothing `told` did not: the words on the way to a
/// card go with it, and what the turn writes while it waits is told by its
/// reply.
fn tells_the_same(told: &SeatNow, doing: &SeatNow) -> bool {
    (told.state, &told.agent, &told.model, &told.effort)
        == (doing.state, &doing.agent, &doing.model, &doing.effort)
        && told.cards == doing.cards
        && told.question == doing.question
}

/// What turn `turn` wrote on its way to what it asks a person: its words
/// since the call before the one that asks.
fn words_before(turn: &super::Turn) -> Option<String> {
    let text = turn.answer.text();
    let since = |at: usize| text.get(at..).map_or("", str::trim);
    let start = turn
        .lines
        .lines
        .iter()
        .filter(|line| matches!(line, DeskTurnLine::Tool { .. }))
        .map(DeskTurnLine::at)
        .filter(|at| !since(*at).is_empty())
        .max()
        .unwrap_or(0);
    Some(since(start))
        .filter(|words| !words.is_empty())
        .map(|words| bots::words(words, bots::MAX_LIVE_BYTES))
}

/// Whether hidden seat `asked` holds a reply its calling core does not have,
/// which is read from the seat's words.
pub(super) fn owes(asked: &AskedSeat) -> bool {
    asked
        .said
        .iter()
        .any(|said| matches!(said.end, Some(AskedEnd::Reply { .. })))
}

/// What the bot of a hidden seat asks of the calling core with `hide thread
/// call`: run off the core's lock.
pub struct AskedCall {
    link: std::sync::Arc<dyn crate::core_calls::CoreLink>,
    key: String,
    call: bots::Call,
}

/// A call that found no seat in time, as a guest's of this machine
/// (PRD bot-to-bot-talk 5).
const SEATS_FULL: &str = "seats_full";

/// How long the calling core has to count a call and keep it.
const CALL_WITHIN: std::time::Duration = std::time::Duration::from_secs(15);

impl AskedCall {
    pub fn run(self) -> Result<serde_json::Value, String> {
        let call = serde_json::to_value(&self.call).map_err(|_| "invalid_request".to_owned())?;
        self.link
            .bot_call(&self.key, call, CALL_WITHIN)
            .map_err(|code| match code.as_str() {
                // The call may have been counted: the same intent answers it.
                "delivery_timeout" => "machine_unavailable".to_owned(),
                code => told_code(code).to_owned(),
            })
    }
}

impl Runtime {
    /// Device `key`, when it may call the bots of this machine: it holds an
    /// active grant to open this one, connected with a build that talks with
    /// them.
    fn desk_calling_device(&self, key: &str) -> Result<&PeerMachine, String> {
        let machine = self.peer_keyed(key)?;
        crate::access::bots_admit(machine)?;
        if !machine.bot_talk {
            return Err("update_needed".into());
        }
        Ok(machine)
    }

    /// The bots of this machine as device `key` is told them, whole: none
    /// while Hide Bot is off, and no list at all for a device that may not
    /// open this one or cannot read it. Never a bot's instructions, Memory
    /// or project.
    pub(crate) fn desk_bots_told(&self, key: &str) -> Option<Vec<Bot>> {
        self.desk_calling_device(key).ok()?;
        match self.desk_posts() {
            // Told once it stands: an empty list says Hide Bot is off. And
            // once a message for them is taken, since the list is the other
            // machine's word to send at once what waits (`desk_bots_ready`).
            super::DeskPosts::Waking => None,
            super::DeskPosts::On if self.desk_bots_starting() => None,
            super::DeskPosts::On if self.desk.bots.unreadable.is_none() => {
                Some(self.desk_own_bots())
            }
            super::DeskPosts::On | super::DeskPosts::Off => Some(Vec::new()),
        }
    }

    fn desk_own_bots(&self) -> Vec<Bot> {
        let word =
            |value: serde_json::Result<serde_json::Value>| value.ok()?.as_str().map(str::to_owned);
        self.desk
            .bots
            .list
            .live()
            .take(bots::MAX_BOTS)
            .map(|bot| Bot {
                id: bot.id.clone(),
                name: bots::label(&bot.name, bots::MAX_NAME_CHARS),
                look: (!bot.is_default()).then(|| bot.face()).and_then(|face| {
                    Some(bots::Look {
                        animal: word(serde_json::to_value(face.animal))?,
                        color: word(serde_json::to_value(face.color))?,
                    })
                }),
                role: bot
                    .role()
                    .map(|role| bots::label(&role, bots::MAX_ROLE_CHARS)),
            })
            .collect()
    }

    /// The bots of this machine, or a hidden seat's doing, moved: the daemon
    /// is told, so each device that waits for either hears of it. Run at the
    /// end of each compose.
    pub(super) fn desk_asked_moved(&mut self) {
        let told = if self.desk.stored.settings.enabled {
            self.desk_own_bots()
        } else {
            Vec::new()
        };
        let mut moved = self.desk.asked.bots != told;
        self.desk.asked.bots = told;
        self.desk_asked_behind();
        let mut now = Vec::new();
        for line in self.desk.threads.lines() {
            if let Some(asked) = &line.asked {
                now.push((line.number, self.desk_asked_now(line, asked)));
            }
        }
        self.desk
            .asked
            .seats
            .retain(|number, _| now.iter().any(|(line, _)| line == number));
        if self.desk.asked.start == 0 {
            self.desk.asked.start = crate::links::now_ms();
        }
        for (number, doing) in now {
            // The first of a start is told whatever it is, a seat at rest
            // too: that it came to rest, or that a card went with its turn,
            // may not have been taken before the stop, and the calling
            // thread would read at work, or hold the card, for good. Once a
            // start for each of at most `ASKED_SEATS_MAX` seats.
            let n = match self.desk.asked.seats.get(&number) {
                Some(told) if tells_the_same(&told.now, &doing) => continue,
                Some(told) => told.n + 1,
                None => 1,
            };
            self.desk.asked.seats.insert(
                number,
                SeatTold {
                    n,
                    now: doing,
                    taken: false,
                },
            );
            moved = true;
        }
        if moved {
            self.desk_peers_wake();
        }
    }

    /// Keeps on each hidden seat's line whether work of its last message goes
    /// on after its turn, as its agent's record says it left some running
    /// (`SeatReport::Running`); written when it moves alone. A turn its agent
    /// began by itself is the line's own (`ThreadLine::turn`).
    fn desk_asked_behind(&mut self) {
        let moved: Vec<(u64, bool)> = self
            .desk
            .threads
            .lines()
            .filter_map(|line| {
                let asked = line.asked.as_ref()?;
                let behind = asked.said.iter().all(|said| said.end.is_some())
                    && self
                        .desk
                        .seats
                        .of(line.number)
                        .and_then(|seat| self.desk.seats.get(seat))
                        .is_some_and(|seat| seat.running.named());
                (behind != asked.behind).then_some((line.number, behind))
            })
            .collect();
        for (line, behind) in moved {
            if let Some(asked) = self
                .desk
                .threads
                .line_mut(line)
                .and_then(|line| line.asked.as_mut())
            {
                asked.behind = behind;
            }
            self.desk.threads.line_changed(line);
        }
    }

    /// What hidden seat `line` does now, as its calling core is told it.
    fn desk_asked_now(&self, line: &ThreadLine, asked: &AskedSeat) -> SeatNow {
        let works = asked.said.iter().any(|said| said.end.is_none());
        let seat = self
            .desk
            .seats
            .of(line.number)
            .and_then(|seat| self.desk.seats.get(seat));
        let writes = seat.is_some_and(|seat| seat.turn.is_some() && seat.host.open);
        let no_result = |item: u64| {
            let body = self.desk.threads.body(line.number);
            body.is_some_and(|body| {
                let mut items = body.conversation.items.iter();
                items.any(
                    |one| matches!(one, DeskItem::Ask { id, no_result: true, .. } if *id == item),
                )
            })
        };
        let question = line.ask.as_ref().map(|ask| bots::Question {
            no_result: no_result(ask.item),
            id: ask_id(ask.item, ask.at_ms),
            text: bots::words(&ask.question, bots::MAX_CARD_TEXT_BYTES),
            choices: ask
                .choices
                .iter()
                .take(bots::MAX_OPTIONS)
                .map(|choice| bots::label(choice, bots::MAX_NAME_CHARS))
                .collect(),
        });
        let approvals = seat.map_or(&[][..], |seat| seat.approvals.as_slice());
        let asks = question.is_some() || !approvals.is_empty();
        let state = match (works, writes) {
            _ if asks => SeatState::Asking,
            (_, true) => SeatState::Thinking,
            (true, false) => SeatState::Waiting,
            (false, false) if asked.behind => SeatState::Waiting,
            (false, false) => SeatState::Resting,
        };
        let label = |value: &Option<String>| {
            value
                .as_deref()
                .map(|value| bots::label(value, bots::MAX_NAME_CHARS))
        };
        let mut now = SeatNow {
            state,
            agent: line.agent.map(|agent| agent.as_str().to_owned()),
            model: label(&line.model),
            effort: label(&line.effort),
            words: seat
                .and_then(|seat| seat.turn.as_ref())
                .filter(|_| asks)
                .and_then(words_before),
            cards: Vec::new(),
            question,
        };
        // The oldest that fit one message; the next goes as one is settled.
        for approval in approvals {
            let Some(card) = self.desk_asked_card(line.number, approval) else {
                continue;
            };
            now.cards.push(card);
            if !now.valid() {
                now.cards.pop();
                break;
            }
        }
        now
    }

    /// Card `approval` of hidden seat `line` as its calling core is told it.
    fn desk_asked_card(&self, line: u64, approval: &super::Approval) -> Option<bots::Card> {
        let items = &self.desk.threads.body(line)?.conversation.items;
        let DeskItem::Approval {
            card,
            command,
            folder,
            reason,
            runs,
            plan_runs,
            options,
            ..
        } = items.iter().find(|item| item.id() == approval.item)?
        else {
            return None;
        };
        crossing_card(
            ask_id(approval.item, approval.since_ms),
            (*card, command),
            (folder.as_deref(), reason.as_deref()),
            (runs, plan_runs),
            options,
        )
    }

    /// Whether what a bot here asks a person reaches them in the thread of
    /// device `key`: not while it is connected with a build that would show
    /// none of it. One that is away hears of it once it is back.
    pub(super) fn desk_asks_cross(&self, key: &str) -> bool {
        self.peer_keyed(key)
            .map_or(true, |machine| !machine.connected || machine.bot_asks)
    }

    /// Whether a message to one of this machine's bots would still be refused
    /// as [`STARTING`]: its Hide has just started and reads their agents.
    /// It ends: the kit's first check answers, and the worker's first look
    /// tells a state for every agent, none of them `Checking`, and for one it
    /// was installing then, once that install ends (`worker::check`, `look`).
    fn desk_bots_starting(&self) -> bool {
        self.desk
            .bots
            .list
            .live()
            .any(|bot| self.desk_bot_starting(None, &bot.id))
    }

    /// The machines that call this one's bots are told them once a message
    /// for them is taken (`desk_bots_told`), which they read as the word to
    /// send at once what this machine did not take while it started: wakes
    /// the daemon to tell them, run wherever an agent's check ends. A list
    /// they were told already is not told again, so a wake that finds it
    /// unchanged sends nothing.
    pub(in crate::runtime) fn desk_bots_ready(&self) {
        if !self.desk_bots_starting() {
            self.desk_peers_wake();
        }
    }

    /// Whether what a message to bot `bot` rests on is still being read,
    /// this machine's Hide having just started: its agent's check, in seat
    /// `line` or in the one the message is to open.
    pub(super) fn desk_bot_starting(&self, line: Option<&ThreadLine>, bot: &str) -> bool {
        let reads = |agent| {
            !self.kit_states.contains_key(self.node.as_str())
                || self.desk_agent_state(agent) == DeskAgentState::Checking
        };
        let agent = match line {
            Some(line) => line.runs_next().0,
            None => self.desk_post_selection(bot, None).agent,
        };
        match agent {
            Some(agent) => reads(agent),
            // It takes the first that can, which none is known to yet.
            None => crate::desk::AdapterId::all().any(reads),
        }
    }

    /// The thread line of the hidden seat device `key` names `seat`.
    pub(crate) fn desk_asked_thread(&self, key: &str, seat: &str) -> Option<u64> {
        self.desk.threads.lines().find_map(|line| {
            line.asked
                .as_ref()
                .is_some_and(|asked| asked.key == key && asked.seat == seat)
                .then_some(line.number)
        })
    }

    /// Device `key` hands a bot of this machine message `id` (`BotSaid`): it
    /// waits in its hidden seat's line, made by the first one, as a message to
    /// a guest does. The same message again changes nothing. The writes to
    /// wait for before it is answered, or the code it is refused with.
    /// `granted` is what this machine's own record says of the device's grant
    /// as the message comes ([`Self::desk_bot_message`]).
    pub(super) fn desk_asked_said(
        &mut self,
        key: &str,
        granted: bool,
        id: &str,
        seat: &str,
        said: &bots::Said,
    ) -> Result<Vec<Written>, String> {
        if !granted {
            return Err(crate::access::MACHINE_NOT_PERMITTED.into());
        }
        if !bots::valid_id(id) || !bots::valid_id(seat) || !said.valid() {
            return Err("invalid_request".into());
        }
        let known = self.desk_asked_thread(key, seat);
        if let Some(line) = known.and_then(|number| self.desk.threads.line(number))
            && line
                .asked
                .as_ref()
                .is_some_and(|asked| asked.taken(id).is_some())
        {
            // Kept before; the answer to it was lost, or its write failed.
            return Ok(known
                .and_then(|line| self.desk.threads.changed_written(line))
                .into_iter()
                .collect());
        }
        match self.desk_posts() {
            super::DeskPosts::Off => return Err("desk_off".into()),
            super::DeskPosts::Waking => return Err(STARTING.into()),
            super::DeskPosts::On => {}
        }
        if self.desk.bots.unreadable.is_some() {
            return Err(BOTS_UNREADABLE.into());
        }
        let bot = self.desk.bots.live(Some(&said.bot))?.id.clone();
        // Its words stand in the seat's file, and a stop came before the
        // index said so: it is known again, and never placed twice.
        if let Some(line) = known
            && let Some(item) = self
                .desk
                .threads
                .body(line)
                .and_then(|body| body.sent_with(&writer_of(said), id))
            && let Some(asked) = self
                .desk
                .threads
                .line_mut(line)
                .and_then(|line| line.asked.as_mut())
        {
            if !asked.keep(id.to_owned(), item) {
                return Err("desk_queued_full".into());
            }
            // A turn of it that stop cut is gone.
            self.desk.threads.settle_asked(line, item);
            self.desk_changed();
            return Ok(self
                .desk
                .threads
                .changed_written(line)
                .into_iter()
                .collect());
        }
        if self.desk_bot_starting(known.and_then(|line| self.desk.threads.line(line)), &bot) {
            return Err(STARTING.into());
        }
        let line = match known {
            Some(line) => {
                let runs = self
                    .desk
                    .threads
                    .line(line)
                    .ok_or("desk_thread_unavailable")?;
                if self.desk.bots.owner(runs.seat_bot()) != bot {
                    return Err("invalid_request".into());
                }
                if self.desk.threads.body(line).is_none() {
                    return Err("desk_thread_unavailable".into());
                }
                line
            }
            None => self.desk_asked_open(key, seat, &bot, said.thread)?,
        };
        let sent = self.desk_asked_place(line, id, said);
        if let (Err(_), None) = (&sent, known) {
            // A seat made for a message it could not take holds nothing.
            let _ = self.desk_threads_leave(&[line], super::seats::Close::ThreadDeleted);
        }
        sent?;
        crate::diagnostic!(json!({
            "component": "desk",
            "kind": "desk.asked_said",
            "peer": key.get(..16).unwrap_or(key),
            "seat": seat,
            "seat_line": line,
            "bot": bot,
            "message": id,
        }));
        self.desk_changed();
        Ok(self
            .desk
            .threads
            .changed_written(line)
            .into_iter()
            .collect())
    }

    fn desk_asked_place(
        &mut self,
        line: u64,
        id: &str,
        said: &bots::Said,
    ) -> Result<(), &'static str> {
        let crosses = self
            .desk
            .threads
            .line(line)
            .and_then(|line| line.asked.as_ref())
            .is_some_and(|asked| self.desk_asks_cross(&asked.key));
        // A turn that failed or whose process ended waits for no press here:
        // the calling side was told how it ended and writes again.
        if let Some(held) = self.desk.threads.line_mut(line) {
            held.stopped = held
                .stopped
                .filter(|stop| *stop == crate::desk::thread_store::ThreadStopped::SignIn);
            held.paused = false;
        }
        let item = self.desk_thread_reply(
            line,
            &said.text,
            Vec::new(),
            Vec::new(),
            None,
            super::Answering {
                ask: None,
                way: None,
                from_conversation: false,
                surface: None,
                author: writer_of(said),
                // Kept with its words, in one write.
                intent: Some(id.to_owned()),
                context: None,
                pick: None,
                spoken: false,
                call: said.call.map(|n| crate::model::DeskCall {
                    to: said.bot.clone(),
                    n,
                }),
                prompt: Some(if crosses {
                    said.prompt.clone()
                } else {
                    format!("{}\n\n{NO_APPROVAL}", said.prompt)
                }),
                placed: None,
            },
        )?;
        if self
            .desk
            .threads
            .line(line)
            .is_some_and(|line| line.stopped.is_some())
        {
            self.desk_asked_take_back(line, item);
            return Err("agent_not_ready");
        }
        let kept = self
            .desk
            .threads
            .line_mut(line)
            .and_then(|line| line.asked.as_mut())
            .is_some_and(|asked| asked.keep(id.to_owned(), item));
        if !kept {
            self.desk_asked_take_back(line, item);
            return Err("desk_queued_full");
        }
        Ok(())
    }

    /// Message `item` leaves hidden seat `line`'s waiting line: it never went
    /// to its agent.
    fn desk_asked_take_back(&mut self, line: u64, item: u64) {
        if let Some(body) = self.desk.threads.body_mut(line) {
            body.queued.retain(|message| message.id != item);
        }
        self.desk.threads.changed(line);
    }

    /// A hidden seat for thread `thread` of device `key`, run as bot `bot`.
    fn desk_asked_open(
        &mut self,
        key: &str,
        seat: &str,
        bot: &str,
        thread: u64,
    ) -> Result<u64, &'static str> {
        self.desk_asked_room()?;
        let selection = self.desk_post_selection(bot, None);
        let agent = selection.agent.ok_or("no_agent")?;
        let stopped = self.desk_message_agent(agent, selection.profile.as_deref(), true, false)?;
        if stopped.is_some() {
            return Err("agent_not_ready");
        }
        let at_ms = crate::links::now_ms();
        let profile_name = selection
            .profile
            .as_deref()
            .map(|id| self.desk_profile_name(agent, id));
        let named = (bot != crate::desk::bots::DEFAULT_BOT).then(|| bot.to_owned());
        let line = ThreadLine {
            bot: named.clone(),
            host: Some(ELSEWHERE),
            asked: Some(AskedSeat {
                key: key.to_owned(),
                seat: seat.to_owned(),
                thread,
                said: Vec::new(),
                stopped: None,
                behind: false,
            }),
            model: selection.model,
            effort: selection.effort,
            profile: selection.profile,
            profile_name,
            ..ThreadLine::new(at_ms, Some(agent), "", &[])
        };
        let body = crate::desk::thread_store::ThreadBody {
            number: 0,
            bot: named,
            head: crate::desk::thread_store::ThreadHead {
                item: 0,
                text: String::new(),
                mentions: Vec::new(),
                attachments: Vec::new(),
                at_ms,
            },
            conversation: crate::desk::Conversation::default(),
            queued: Vec::new(),
            settled_ask: 0,
            heard: Vec::new(),
            turn: None,
            given: Default::default(),
        };
        let number = self.desk.threads.create(line, body);
        self.desk_fetch_adapter(number, agent);
        Ok(number)
    }

    /// Room for one more hidden seat: past [`ASKED_SEATS_MAX`] the one that
    /// rested longest, whose every message its calling core has the end of,
    /// goes. Its thread's next message opens a new one.
    fn desk_asked_room(&mut self) -> Result<(), &'static str> {
        let held: Vec<&ThreadLine> = self
            .desk
            .threads
            .lines()
            .filter(|line| line.asked.is_some())
            .collect();
        if held.len() < ASKED_SEATS_MAX {
            return Ok(());
        }
        let oldest = held
            .iter()
            .filter(|line| {
                line.ask.is_none()
                    && line.turn.is_none()
                    && line.asked.as_ref().is_some_and(|asked| {
                        !asked.behind
                            && asked
                                .said
                                .iter()
                                .all(|said| said.end == Some(AskedEnd::Told))
                    })
            })
            .min_by_key(|line| line.last_at_ms)
            .map(|line| line.number)
            .ok_or("desk_posts_full")?;
        crate::diagnostic!(json!({
            "component": "desk",
            "kind": "desk.asked_seat_dropped",
            "seat_line": oldest,
            "kept": ASKED_SEATS_MAX,
        }));
        let _ = self.desk_threads_leave(&[oldest], super::seats::Close::ThreadDeleted);
        Ok(())
    }

    /// Stop `id` of device `key` for its hidden seat `seat`: the turn under
    /// way and what waits behind it; with `gone` the seat goes, its thread
    /// being gone there. A seat this machine does not have is stopped already,
    /// and a stop applied before stops nothing that came after it.
    pub(super) fn desk_asked_stop(
        &mut self,
        key: &str,
        id: &str,
        seat: &str,
        gone: bool,
    ) -> Result<Vec<Written>, String> {
        // Its own seats a device may stop however it stands now.
        let Some(line) = self.desk_asked_thread(key, seat) else {
            return Ok(Vec::new());
        };
        let applied = self
            .desk
            .threads
            .line(line)
            .and_then(|line| line.asked.as_ref())
            .is_some_and(|asked| asked.stopped.as_deref() == Some(id));
        if applied && !gone {
            return Ok(self.desk.threads.save_index_written().into_iter().collect());
        }
        let written = if gone {
            self.desk_threads_leave(&[line], super::seats::Close::ThreadDeleted)
                .unwrap_or_default()
        } else {
            if !self.desk_asked_halt(line) {
                return Err("desk_thread_unavailable".into());
            }
            if let Some(asked) = self
                .desk
                .threads
                .line_mut(line)
                .and_then(|line| line.asked.as_mut())
            {
                asked.stopped = Some(id.to_owned());
            }
            self.desk
                .threads
                .changed_written(line)
                .into_iter()
                .collect()
        };
        self.desk_changed();
        Ok(written)
    }

    /// Hidden seat `line` works on nothing any more: what has not started
    /// ends unanswered, and the turn under way ends as its agent stops.
    /// `false` while its words are away.
    fn desk_asked_halt(&mut self, line: u64) -> bool {
        let waiting: Vec<u64> = match self.desk.threads.body_mut(line) {
            Some(body) => std::mem::take(&mut body.queued)
                .into_iter()
                .map(|message| message.id)
                .collect(),
            None => return false,
        };
        for item in waiting {
            self.desk_asked_ended(line, item, |id| AskedEnd::Reply {
                id,
                item: None,
                reason: None,
                cut: true,
            });
        }
        self.desk_stop(line, false);
        if let Some(held) = self.desk.threads.line_mut(line) {
            held.paused = false;
        }
        self.desk.threads.changed(line);
        true
    }

    /// The paired devices, their grants or their builds moved: a device
    /// whose pairing or grant here ended keeps no hidden seat, one whose
    /// grant is paused has its work stopped, and what waits for a person of
    /// one connected with a build that shows none of it is refused.
    /// `before` is what stood until now, none at a start: a device a message
    /// came from before this core was told that it may open this machine is
    /// no device that ended. Whether any seat moved.
    pub(super) fn desk_asked_peers_moved(&mut self, before: Option<&[PeerMachine]>) -> bool {
        let stood = |key: &str| {
            before.is_none_or(|before| {
                before
                    .iter()
                    .any(|machine| machine.key == key && machine.opened_by.is_some())
            })
        };
        let mut over = Vec::new();
        let mut paused = Vec::new();
        let mut unasked = Vec::new();
        for line in self.desk.threads.lines() {
            let Some(asked) = &line.asked else {
                continue;
            };
            let opened_by = self
                .peer_keyed(&asked.key)
                .ok()
                .and_then(|machine| machine.opened_by);
            match opened_by {
                Some(PeerOpenedBy::Active) => {
                    if !self.desk_asks_cross(&asked.key) {
                        unasked.push(line.number);
                    }
                }
                Some(PeerOpenedBy::Paused) => paused.push(line.number),
                None if stood(&asked.key) => over.push(line.number),
                None => {}
            }
        }
        let moved = !(over.is_empty() && paused.is_empty() && unasked.is_empty());
        if !over.is_empty() {
            crate::diagnostic!(json!({
                "component": "desk",
                "kind": "desk.asked_seats_over",
                "seats": over.len(),
            }));
            let _ = self.desk_threads_leave(&over, super::seats::Close::ThreadDeleted);
        }
        for line in paused {
            let works = self
                .desk
                .threads
                .line(line)
                .and_then(|line| line.asked.as_ref())
                .is_some_and(|asked| asked.said.iter().any(|said| said.end.is_none()));
            // What works has its words in memory.
            if works {
                self.desk_asked_halt(line);
            }
            if let Some(seat) = self.desk.seats.of(line) {
                self.desk_seat_close(seat, super::seats::Close::GrantPaused);
            }
            self.desk.threads.close_ask(line);
        }
        for line in unasked {
            self.desk_asked_unasked(line);
        }
        moved
    }

    /// What hidden seat `line` waits on a person for is refused and closed:
    /// no one is shown it.
    fn desk_asked_unasked(&mut self, line: u64) {
        if let Some(seat) = self.desk.seats.of(line)
            && let Some(held) = self.desk.seats.get_mut(seat)
        {
            for approval in std::mem::take(&mut held.approvals) {
                self.order(Order::Seat(
                    seat,
                    super::SeatOrder::Answer {
                        outcome: super::outcome(refusing(&approval.options)),
                        rpc_id: approval.rpc_id,
                    },
                ));
                self.set_approval(line, approval.item, DeskApprovalState::Closed, None, None);
            }
        }
        self.desk.threads.close_ask(line);
    }

    /// The person's answer to a card or a question of hidden seat `seat` of
    /// device `key`: checked and applied here, once. The same one again
    /// changes nothing and is answered the same way, and one for a card
    /// settled since is refused.
    pub(super) fn desk_asked_answer(
        &mut self,
        key: &str,
        granted: bool,
        seat: &str,
        answer: &bots::Answer,
    ) -> Result<Vec<Written>, String> {
        if !granted {
            return Err(crate::access::MACHINE_NOT_PERMITTED.into());
        }
        if !answer.valid() {
            return Err("invalid_request".into());
        }
        let line = self.desk_asked_thread(key, seat).ok_or(NOT_WAITING)?;
        let asks = self
            .desk
            .threads
            .line(line)
            .and_then(|line| line.ask.as_ref())
            .is_some_and(|ask| ask_id(ask.item, ask.at_ms) == answer.to);
        let waits = self
            .desk
            .seats
            .of(line)
            .and_then(|seat| self.desk.seats.get(seat))
            .and_then(|seat| {
                seat.approvals
                    .iter()
                    .find(|approval| ask_id(approval.item, approval.since_ms) == answer.to)
            })
            .map(|approval| approval.item);
        if asks {
            self.desk.threads.close_ask(line);
        } else if let Some(item) = waits {
            self.desk_answer(
                line,
                super::ApprovalPayload {
                    thread: Some(line),
                    id: item,
                    option: answer.option.clone(),
                    text: answer.text.clone(),
                },
            )?;
        } else if !self.desk_asked_answered(line, answer) {
            return Err(NOT_WAITING.into());
        }
        crate::diagnostic!(json!({
            "component": "desk",
            "kind": "desk.asked_answered",
            "peer": key.get(..16).unwrap_or(key),
            "seat": seat,
            "seat_line": line,
            "card": waits,
        }));
        let written = self
            .desk
            .threads
            .changed_written(line)
            .into_iter()
            .collect();
        self.desk_changed();
        Ok(written)
    }

    /// Whether `answer` is the one a card of hidden seat `line` was settled
    /// with: it came again, its answer lost on the way.
    fn desk_asked_answered(&self, line: u64, answer: &bots::Answer) -> bool {
        let Some(body) = self.desk.threads.body(line) else {
            return false;
        };
        let item = answer
            .to
            .split_once('.')
            .and_then(|(item, _)| item.parse::<u64>().ok());
        body.conversation.items.iter().any(|one| match one {
            DeskItem::Approval {
                id,
                state: DeskApprovalState::Allowed | DeskApprovalState::Rejected,
                options,
                answer: pressed,
                ..
            } if Some(*id) == item => {
                let named = answer.option.as_ref().and_then(|option| {
                    options
                        .iter()
                        .find(|offered| offered.id == *option)
                        .map(|offered| offered.name.clone())
                });
                *pressed == named
            }
            _ => false,
        })
    }

    /// The message hidden seat `line` holds as `item` ended as `end` says of
    /// the id its end is sent under.
    fn desk_asked_ended(&mut self, line: u64, item: u64, end: impl FnOnce(String) -> AskedEnd) {
        if let Some(said) = self
            .desk
            .threads
            .line_mut(line)
            .and_then(|line| line.asked.as_mut())
            .and_then(|asked| {
                asked
                    .said
                    .iter_mut()
                    .find(|said| said.item == item && said.end.is_none())
            })
        {
            said.end = Some(end(bots::end_id(&said.id)));
        }
        self.desk.threads.line_changed(line);
        // What it ended with goes now: a seat whose doing did not move, as
        // one whose question still stands, tells nothing else that would.
        self.desk_peers_wake();
    }

    /// The turn of hidden seat `line` ended with item `reply`; `done` when
    /// it finished. It ends the message it answered; a turn its agent began
    /// by itself answered none, and its reply goes as the seat's own words,
    /// as a guest's of this machine joins its thread.
    pub(super) fn desk_asked_turn_ended(&mut self, line: u64, reply: Option<u64>, done: bool) {
        let Some((held, body)) = self.desk.threads.parts_mut(line) else {
            return;
        };
        let Some(asked) = held.asked.as_mut() else {
            return;
        };
        if let Some(item) = asked.under_way(body).map(|said| said.item) {
            self.desk_asked_ended(line, item, |id| AskedEnd::Reply {
                id,
                item: reply,
                reason: None,
                cut: !done,
            });
        } else if let Some(reply) = reply {
            if !asked.wrote(reply, !done) {
                crate::diagnostic!(json!({
                    "component": "desk",
                    "kind": "desk.asked_words_dropped",
                    "seat_line": line,
                    "reply": reply,
                }));
            }
            self.desk.threads.line_changed(line);
            self.desk_peers_wake();
        }
    }

    /// The message, by its item, whose turn hidden seat `line` runs.
    pub(super) fn desk_asked_under_way(&self, line: u64) -> Option<u64> {
        let (line, body) = self.desk.threads.parts(line)?;
        Some(line.asked.as_ref()?.under_way(body)?.item)
    }

    /// The turn of hidden seat `line` that just ended is told a refusal
    /// next, in a turn that goes on with message `item`, so that is not over.
    pub(super) fn desk_asked_goes_on(&mut self, line: u64, item: u64) {
        if let Some(said) = self
            .desk
            .threads
            .line_mut(line)
            .and_then(|line| line.asked.as_mut())
            .and_then(|asked| {
                asked.said.iter_mut().find(|said| {
                    said.item == item && matches!(said.end, Some(AskedEnd::Reply { .. }))
                })
            })
        {
            said.end = None;
            self.desk.threads.line_changed(line);
        }
    }

    /// The turn of hidden seat `line` that ended last failed for `reason`.
    pub(super) fn desk_asked_failed(&mut self, line: u64, why: Option<&str>) {
        let Some(asked) = self
            .desk
            .threads
            .line_mut(line)
            .and_then(|line| line.asked.as_mut())
        else {
            return;
        };
        if let Some(AskedEnd::Reply { reason, .. }) = asked
            .said
            .iter_mut()
            .rev()
            .find_map(|said| said.end.as_mut())
        {
            *reason = Some(bots::words(
                why.unwrap_or("turn_failed"),
                bots::MAX_CARD_TEXT_BYTES,
            ));
        }
        self.desk.threads.line_changed(line);
    }

    /// Ends each message a hidden seat cannot take to its agent: one that
    /// waited for a seat longer than a call may (`SEAT_WAIT_MS`), and one
    /// whose agent refused its sign-in or cannot run, which only a person at
    /// this machine puts right. Whether any did.
    pub(super) fn desk_asked_settle(&mut self, now: u64) -> bool {
        let mut ends: Vec<(u64, &'static str)> = Vec::new();
        for line in self.desk.threads.lines() {
            if line.asked.is_none() || line.queued == 0 {
                continue;
            }
            if !self.desk.stored.settings.enabled {
                ends.push((line.number, "desk_off"));
            } else if self.desk_thread_blocked(line).is_some() || line.held() {
                ends.push((line.number, "agent_not_ready"));
            } else if line.line_since_ms.is_some_and(|since| {
                now.saturating_sub(since) >= crate::runtime::automations::SEAT_WAIT_MS
            }) {
                ends.push((line.number, SEATS_FULL));
            }
        }
        let mut changed = false;
        for (line, code) in ends {
            // Its words are read in first (`parent::desk_load_owed_bodies`).
            let Some(body) = self.desk.threads.body_mut(line) else {
                continue;
            };
            // Only a bot's call goes back for want of a seat, as a guest's of
            // this machine does; a person's message waits its turn.
            let (over, stays): (Vec<_>, Vec<_>) = std::mem::take(&mut body.queued)
                .into_iter()
                .partition(|message| code != SEATS_FULL || message.call.is_some());
            body.queued = stays;
            if over.is_empty() {
                continue;
            }
            for item in over.into_iter().map(|message| message.id) {
                self.desk_asked_ended(line, item, |_| AskedEnd::Refused {
                    reason: code.to_owned(),
                });
            }
            if code != SEATS_FULL
                && let Some(held) = self.desk.threads.line_mut(line)
            {
                held.stopped = None;
            }
            self.desk.threads.changed(line);
            crate::diagnostic!(json!({
                "component": "desk",
                "kind": "desk.asked_refused",
                "seat_line": line,
                "code": code,
            }));
            changed = true;
        }
        changed
    }

    /// The agent of hidden seat `seat` asks for an approval, whose card goes
    /// to the thread it works for. One no person can be shown there is
    /// refused at once with the agent's own refusing option, so no turn waits
    /// on it: the calling device runs a Hide that shows none (the bot is told
    /// so in every prompt, [`NO_APPROVAL`]), or the card does not cross
    /// whole.
    pub(super) fn desk_asked_refuses(
        &mut self,
        seat: usize,
        thread: u64,
        rpc_id: &serde_json::Value,
        (kind, card): (DeskCardKind, &hide_desk::permission::Card),
        options: &[DeskOption],
    ) -> bool {
        let Some(asked) = self
            .desk
            .threads
            .line(thread)
            .and_then(|line| line.asked.as_ref())
        else {
            return false;
        };
        let why = if !self.desk_asks_cross(&asked.key) {
            "update_needed"
        } else if crossing_card(
            "0".to_owned(),
            (kind, &card.command),
            (card.folder.as_deref(), card.reason.as_deref()),
            (&card.runs, &card.plan_runs),
            options,
        )
        .is_none()
        {
            "too_long"
        } else {
            return false;
        };
        self.order(Order::Seat(
            seat,
            super::SeatOrder::Answer {
                rpc_id: rpc_id.clone(),
                outcome: super::outcome(refusing(options)),
            },
        ));
        crate::diagnostic!(json!({
            "component": "desk",
            "kind": "desk.asked_approval_refused",
            "seat_line": thread,
            "reason": why,
        }));
        true
    }

    /// `hide thread call` from the hidden seat `caller` runs in: the call as
    /// its calling core is asked it, that core owning the thread and its
    /// count. None for any other caller. `device` names the calling device or
    /// this one; a third is refused, since nothing is passed on through this
    /// machine.
    pub(crate) fn desk_asked_call(
        &self,
        device: &str,
        caller: &str,
        command: &crate::model::DeskThreadCommand,
    ) -> Option<Result<AskedCall, String>> {
        let Caller::Desk { grant } = Caller::parse(caller) else {
            return None;
        };
        let seat = self.desk.seats.granted(grant)?;
        let turn = self.desk.seats.get(seat)?.turn.as_ref()?;
        let line = self.desk.threads.line(turn.thread)?;
        let asked = line.asked.as_ref()?;
        let crate::model::DeskThreadCommand::Call {
            device: named,
            bot,
            body,
            intent,
            thread,
            expect,
        } = command
        else {
            return None;
        };
        Some((|| {
            self.desk_authority(device, grant)?;
            if !command.valid() {
                return Err("invalid_request".into());
            }
            if thread.is_some_and(|thread| thread != asked.thread) {
                return Err("thread_not_found".into());
            }
            let machine = self.desk_calling_device(&asked.key)?;
            let there = match named.as_deref() {
                Some(named) if named == machine.device_id => false,
                None => true,
                Some(named) if self.node == named => true,
                Some(_) => return Err("desk_call_third_device".into()),
            };
            // A turn its agent began by itself answers no message, and calls
            // no one, as a guest's of this machine.
            let said = self
                .desk_asked_under_way(line.number)
                .and_then(|item| asked.said.iter().find(|said| said.item == item))
                .ok_or("desk_talk_none")?;
            if !machine.connected {
                return Err("machine_unavailable".into());
            }
            Ok(AskedCall {
                link: self.core_link().ok_or("machine_unavailable")?,
                key: asked.key.clone(),
                call: bots::Call {
                    seat: asked.seat.clone(),
                    said: said.id.clone(),
                    bot: bot.clone(),
                    there,
                    body: bots::words(body, bots::MAX_WORDS_BYTES),
                    intent: intent.clone(),
                    expect: expect
                        .as_deref()
                        .map(|expect| expect.chars().take(bots::MAX_ROLE_CHARS).collect()),
                },
            })
        })())
    }

    /// The ends of the messages device `key` handed the bots here, and what
    /// each of its hidden seats does now, that it does not have yet.
    pub(super) fn desk_asked_outbox(&self, key: &str) -> Vec<CoreMessage> {
        let mut out = Vec::new();
        let asks = self.desk_asks_cross(key);
        for line in self.desk.threads.lines() {
            let Some(asked) = line.asked.as_ref().filter(|asked| asked.key == key) else {
                continue;
            };
            // The seat's doing after the ends, so a card of its next turn
            // stands under the reply of the turn before it; but before the
            // end of the turn that asked its question, which says whether
            // that reply concludes the talk (`desk_talk_kept_open`).
            let told = self
                .desk
                .asked
                .seats
                .get(&line.number)
                .filter(|told| !told.taken)
                .map(|told| CoreMessage::BotSeat {
                    id: self.desk_seat_told_id(asked, told),
                    seat: asked.seat.clone(),
                    now: told.now.clone(),
                });
            let asked_first = line.ask.as_ref().is_some_and(|ask| {
                asked.said.iter().any(|said| {
                    matches!(&said.end, Some(AskedEnd::Reply { item, .. })
                        if item.is_none_or(|item| item > ask.item))
                })
            });
            let (first, last) = if asked_first {
                (told, None)
            } else {
                (None, told)
            };
            out.extend(first);
            for said in &asked.said {
                match &said.end {
                    None | Some(AskedEnd::Told) => {}
                    // One that could not ask the person takes it as told and
                    // asks no one: it waits for the device's next Hide.
                    Some(AskedEnd::Lost { .. }) if !asks => {}
                    Some(AskedEnd::Lost { id }) => out.push(CoreMessage::BotLost {
                        id: id.clone(),
                        seat: asked.seat.clone(),
                        said: said.id.clone(),
                    }),
                    Some(AskedEnd::Refused { reason, .. }) => out.push(CoreMessage::BotRefused {
                        id: said.id.clone(),
                        reason: reason.clone(),
                    }),
                    Some(AskedEnd::Reply {
                        id,
                        item,
                        reason,
                        cut,
                    }) => {
                        if let Some(reply) = self.desk_asked_reply(line, *item, reason, *cut) {
                            out.push(CoreMessage::BotReply {
                                id: id.clone(),
                                seat: asked.seat.clone(),
                                said: said.id.clone(),
                                reply,
                            });
                        }
                    }
                }
            }
            out.extend(last);
        }
        out
    }

    /// The id `told` goes under, of hidden seat `asked`.
    fn desk_seat_told_id(&self, asked: &AskedSeat, told: &SeatTold) -> String {
        bots::seat_now_id(&asked.seat, self.desk.asked.start, told.n)
    }

    /// Item `item` of hidden seat `line` as a reply crosses; none while the
    /// seat's words are away, which a pass reads in first (`talk::owes`).
    fn desk_asked_reply(
        &self,
        line: &ThreadLine,
        item: Option<u64>,
        reason: &Option<String>,
        cut: bool,
    ) -> Option<bots::Reply> {
        let body = self.desk.threads.body(line.number)?;
        let found =
            item.and_then(|item| body.conversation.items.iter().find(|one| one.id() == item));
        let (agent, text, stopped, worked_ms) = match found {
            Some(DeskItem::Reply {
                agent,
                text,
                state,
                end,
                ..
            }) => (
                Some(*agent),
                text.as_str(),
                *state == DeskReplyState::Stopped,
                end.map(|end| end.worked_ms),
            ),
            _ => (line.agent, "", false, None),
        };
        Some(bots::Reply {
            agent: agent?.as_str().to_owned(),
            text: bots::words(text, bots::MAX_REPLY_BYTES),
            state: if cut || stopped {
                bots::ReplyState::Stopped
            } else {
                bots::ReplyState::Done
            },
            worked_ms,
            reason: reason.clone(),
        })
    }

    /// Device `key` has message `id` of this core's hidden seats; one it
    /// refused as of no seat it knows lets that seat go. Whether it was one.
    pub(super) fn desk_asked_acked(&mut self, key: &str, id: &str, refused: Option<&str>) -> bool {
        let found = self.desk.threads.lines().find_map(|line| {
            let asked = line.asked.as_ref().filter(|asked| asked.key == key)?;
            let seat = self
                .desk
                .asked
                .seats
                .get(&line.number)
                .is_some_and(|told| self.desk_seat_told_id(asked, told) == id);
            let said = asked.said.iter().position(|said| match &said.end {
                Some(AskedEnd::Reply { id: end, .. } | AskedEnd::Lost { id: end }) => end == id,
                // A refusal is sent under the message's own id.
                Some(AskedEnd::Refused { .. }) => said.id == id,
                None | Some(AskedEnd::Told) => false,
            });
            (seat || said.is_some()).then_some((line.number, said))
        });
        let Some((line, said)) = found else {
            return false;
        };
        if refused == Some(super::away::SEAT_UNKNOWN) {
            let _ = self.desk_threads_leave(&[line], super::seats::Close::ThreadDeleted);
            self.desk_changed();
            return true;
        }
        match said {
            Some(at) => {
                if let Some(said) = self
                    .desk
                    .threads
                    .line_mut(line)
                    .and_then(|line| line.asked.as_mut())
                    .and_then(|asked| asked.said.get_mut(at))
                {
                    said.end = Some(AskedEnd::Told);
                }
                self.desk.threads.line_changed(line);
                let _ = self.desk.threads.save_index_written();
            }
            None => {
                if let Some(told) = self.desk.asked.seats.get_mut(&line) {
                    told.taken = true;
                }
            }
        }
        true
    }

    /// One bot message of device `key`, taken in: the writes to wait for
    /// before it is answered, or the code it is refused with. None for one
    /// that takes no answer.
    ///
    /// The two daemons and their cores hear of a pairing at different
    /// moments, so nothing here is judged by the paired machines' list, which
    /// may say a device is registered, opened or connected after its first
    /// message came: a refusal is final, and one made too early loses the
    /// message. `granted`, whether the device holds an active grant to open
    /// this machine, is read by the daemon from the record itself; what a
    /// seat answers is taken by the seat.
    pub(crate) fn desk_bot_message(
        &mut self,
        key: &str,
        granted: bool,
        message: &CoreMessage,
    ) -> Option<Result<Vec<Written>, String>> {
        if message
            .bot_message_id()
            .is_some_and(|id| !bots::valid_id(id))
        {
            // Nothing of it is kept, answered or logged: its id is its
            // sender's own words.
            crate::diagnostic!(json!({
                "component": "desk",
                "kind": "desk.bot_message_unnamed",
                "peer": key.get(..16).unwrap_or(key),
            }));
            return None;
        }
        if self.desk.threads.unreadable() && message.bot_message_id().is_some() {
            // Whose seat it names cannot be told, so nothing is refused.
            return Some(Err("desk_threads_unreadable".into()));
        }
        Some(match message {
            CoreMessage::BotTaken { id } => {
                self.desk_bot_acked(key, id, None);
                return None;
            }
            CoreMessage::BotRefused { id, reason } => {
                self.desk_bot_acked(key, id, Some(told_code(reason)));
                // A message this side took and could not start is refused
                // later, under the same id, and wants its answer.
                Ok(self.desk.threads.save_index_written().into_iter().collect())
            }
            CoreMessage::Bots { bots } => {
                self.desk_peer_bots_told(key, bots.clone());
                return None;
            }
            CoreMessage::BotSaid { id, seat, said } => {
                self.desk_asked_said(key, granted, id, seat, said)
            }
            CoreMessage::BotStop { id, seat, gone } => self.desk_asked_stop(key, id, seat, *gone),
            CoreMessage::BotReply {
                id,
                seat,
                said,
                reply,
            } => self
                .desk_away_replied(key, id, (seat, said), reply)
                .map(|()| self.desk.threads.save_index_written().into_iter().collect()),
            CoreMessage::BotSeat { id, seat, now } => self
                .desk_away_seat_told(key, id, seat, now)
                .map(|()| self.desk.threads.save_index_written().into_iter().collect()),
            CoreMessage::BotLost { id, seat, said } => self
                .desk_away_lost(key, id, (seat, said))
                .map(|()| self.desk.threads.save_index_written().into_iter().collect()),
            CoreMessage::BotAnswer { seat, answer, .. } => {
                self.desk_asked_answer(key, granted, seat, answer)
            }
            _ => return None,
        })
    }

    fn desk_bot_acked(&mut self, key: &str, id: &str, refused: Option<&str>) {
        // A refusal is answered as every message is, and that answer has no
        // one waiting for it.
        if !self.desk_away_acked(key, id, refused)
            && !self.desk_asked_acked(key, id, refused)
            && refused.is_some()
        {
            // Answered before, or of a thread that left since.
            crate::diagnostic!(json!({
                "component": "desk",
                "kind": "desk.bot_answer_unmatched",
                "peer": key.get(..16).unwrap_or(key),
                "message": id,
                "refused": refused,
            }));
        }
    }

    /// The thread whose words `message` needs in memory before it is taken.
    pub(crate) fn desk_bot_message_thread(&self, key: &str, message: &CoreMessage) -> Option<u64> {
        match message {
            CoreMessage::BotSaid { seat, .. }
            | CoreMessage::BotStop { seat, .. }
            | CoreMessage::BotAnswer { seat, .. } => self.desk_asked_thread(key, seat),
            CoreMessage::BotReply { seat, .. } | CoreMessage::BotLost { seat, .. } => {
                self.desk_away_thread(key, seat).map(|(thread, _)| thread)
            }
            // A seat's doing is read against the thread's words only where a
            // card or a question stands in one of them.
            CoreMessage::BotSeat { seat, now, .. } => {
                let (thread, bot) = self.desk_away_thread(key, seat)?;
                let stands = self
                    .desk
                    .threads
                    .line(thread)
                    .and_then(|line| line.away_seat(&bot))
                    .is_some_and(|seat| !seat.cards.is_empty());
                (stands || !now.cards.is_empty() || now.question.is_some()).then_some(thread)
            }
            CoreMessage::BotRefused { id, .. } => self.desk.threads.lines().find_map(|line| {
                line.away
                    .iter()
                    .filter_map(|bot| bot.seat.as_ref())
                    .any(|seat| seat.key == key && seat.sent(id))
                    .then_some(line.number)
            }),
            _ => None,
        }
    }

    /// Everything about bots that waits to go to device `key`: its list of
    /// this machine's bots, whole, and the messages not answered yet.
    /// Nothing a bot did here goes to a device that may not open this
    /// machine now (`granted`, as [`Self::desk_bot_message`] takes it).
    pub(crate) fn desk_bot_outbox(&self, key: &str, granted: bool) -> crate::core_calls::BotOutbox {
        let messages = if self
            .peer_keyed(key)
            .is_ok_and(|machine| machine.connected && machine.bot_talk)
        {
            let mut messages = self.desk_away_outbox(key);
            if granted {
                messages.extend(self.desk_asked_outbox(key));
            }
            messages
        } else {
            Vec::new()
        };
        crate::core_calls::BotOutbox {
            bots: self.desk_bots_told(key),
            messages,
        }
    }
}

/// What a prompt of a hidden seat ends with while the calling device runs a
/// Hide that shows no approval of another device.
const NO_APPROVAL: &str = "[You work here for a conversation on another of the operator's devices. A \
command that needs the operator's approval is refused at once here, and `hide thread ask` cannot \
reach them: say in your reply what you could not do and what you need.]";

/// Who wrote `said`, as a message of this machine names its writer.
fn writer_of(said: &bots::Said) -> DeskThreadOpener {
    match &said.from {
        Some(from) => DeskThreadOpener::Bot {
            id: from.id.clone(),
            name: from.name.clone(),
        },
        None => DeskThreadOpener::default(),
    }
}

/// The option that refuses this one request, as the agent offers it.
fn refusing(options: &[DeskOption]) -> Option<&str> {
    options
        .iter()
        .find(|option| option.kind == ChoiceKind::RejectOnce)
        .map(|option| option.id.as_str())
}
